//! A snapshot of one replay. Only the fixed contrast probes already used by
//! the controller enter this queue. No frame buffers or user-defined labels.
use super::collection::{Destination, Ticket};
use super::{Record, Rejection, ResultKind, Segment, MIN_INTERVAL_MS, TRACE_LIMIT};
use serde::{Deserialize, Serialize};

const MAX_PATH: usize = 512;
const MAX_CHECKS: usize = 128;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Stop {
    Target,
    Input,
    Deadline,
    Stall,
}

#[derive(Default)]
pub(super) struct Tracking {
    pub leg: usize,
    pub stop: Option<Stop>,
    pub dim: u32,
    pub resized: u32,
    pub checks: Vec<Check>,
}

// One-based leg, scheduled route time (ms), rejection or applied shift (µs).
type Check = (usize, u32, Option<Rejection>, i32);
// One-based leg, absolute deadline (µs), planned endpoint in millionths of a
// minor tile from spawn, two input axes, jump. Never an observed avatar pose.
type Point = (usize, u32, i64, i64, i8, i8, bool);
// Low words first, so all fields are lossless even in JavaScript.
type Probe = (u32, [u32; 4], [u32; 4]);

fn words(bits: u128) -> [u32; 4] {
    std::array::from_fn(|i| (bits >> (32 * i)) as u32)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Detail {
    #[serde(flatten)]
    pub ticket: Ticket,
    goal: Destination,
    end: ResultKind,
    elapsed_ms: u32,
    planned_ms: u32,
    size: (usize, usize),
    legs: usize,
    started_leg: usize,
    stop: Option<Stop>,
    low_contrast: u32,
    size_changed: u32,
    path: Vec<Point>,
    frames: Vec<Probe>,
    attempts: usize,
    checks: Vec<Check>,
}

fn evenly<T>(items: &[T], limit: usize) -> impl Iterator<Item = (usize, &T)> {
    let n = items.len().min(limit);
    (0..n).map(move |i| {
        let index = i * (items.len() - 1) / n.saturating_sub(1).max(1);
        (index, &items[index])
    })
}

impl Detail {
    pub fn new(ticket: Ticket, r: &Record, plan: &[Segment], t: Tracking) -> Self {
        // Keep both ends and the exact last dispatched leg even for long routes.
        let mut path: Vec<_> = evenly(plan, MAX_PATH).map(|(i, s)| point(i, s)).collect();
        if t.leg > 0 {
            if let Err(i) = path.binary_search_by_key(&t.leg, |p| p.0) {
                let replace = i.min(path.len() - 2);
                path[replace] = point(t.leg - 1, &plan[t.leg - 1]);
            }
        }
        Self {
            ticket,
            goal: r.goal.into(),
            end: r.result,
            elapsed_ms: r.elapsed_ms.min(600_000),
            planned_ms: r.planned_ms,
            size: r.size,
            legs: r.legs,
            started_leg: t.leg,
            stop: t.stop,
            low_contrast: t.dim,
            size_changed: t.resized,
            path,
            frames: r
                .trace
                .iter()
                .map(|s| (s.ms, words(s.signs), words(s.mask)))
                .collect(),
            attempts: t.checks.len(),
            checks: evenly(&t.checks, MAX_CHECKS).map(|(_, c)| *c).collect(),
        }
    }

    pub fn valid(&self) -> bool {
        self.ticket.valid()
            && (1..=4096).contains(&self.legs)
            && self.started_leg <= self.legs
            && self.path.len() == self.legs.min(MAX_PATH)
            && self.frames.len() <= TRACE_LIMIT
            && self
                .frames
                .windows(2)
                .all(|w| w[1].0.saturating_sub(w[0].0) >= MIN_INTERVAL_MS)
            && self.attempts <= 3 * self.legs
            && self.checks.len() == self.attempts.min(MAX_CHECKS)
            && self.size.0 <= 65535
            && self.size.1 <= 65535
            && self.path.iter().all(|&(i, us, x, y, dx, dy, _)| {
                (1..=self.legs).contains(&i)
                    && us <= 450_000_000
                    && x.unsigned_abs() <= 2_400_000_000
                    && y.unsigned_abs() <= 2_400_000_000
                    && dx.unsigned_abs() <= 1
                    && dy.unsigned_abs() <= 1
            })
    }
}

fn point(index: usize, s: &Segment) -> Point {
    (
        index + 1,
        s.end_us,
        s.x,
        s.y,
        s.input.x,
        s.input.y,
        s.input.jump,
    )
}
