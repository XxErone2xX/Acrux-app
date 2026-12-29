//! Deterministic, spawn-relative shortcuts for an already validated path.
//! Only the plan dispatched for this walk changes. No game pixels or labels
//! participate in choosing a shorter path.
use super::{Input, Segment, MAX_LEGS, ONE, UNITS_PER_US};
use serde::{Deserialize, Serialize};

type Point = (i64, i64);
const CORNER: i64 = 2 * ONE;
const MIN_NEW_NS: u64 = 90_000_000; // Also usable for the Android joystick's initial stroke.

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shortcut {
    pub backtracks: usize,
    pub corners: usize,
    pub saved_ms: u32,
}

#[derive(Clone, Copy)]
struct Span {
    from: Point,
    to: Point,
    input: Input,
    ns: u64,
}

impl Span {
    fn walking(self) -> bool {
        self.input.moving() && !self.input.jump
    }

    fn straight(from: Point, to: Point, percent: f64) -> Option<Self> {
        let (x, y) = (to.0 - from.0, to.1 - from.1);
        if x != 0 && y != 0 && (x.abs() - y.abs()).abs() > 2 {
            return None;
        }
        let input = Input {
            x: x.signum() as i8,
            y: y.signum() as i8,
            jump: false,
        };
        let length_us = (x as f64).hypot(y as f64) / UNITS_PER_US;
        let ns = (length_us * (percent / 100.) * 1000.).round() as u64;
        (ns >= MIN_NEW_NS).then_some(Self {
            from,
            to,
            input,
            ns,
        })
    }

    fn reversed_by(self, next: Self) -> bool {
        self.walking()
            && next.walking()
            && self.input.x == -next.input.x
            && self.input.y == -next.input.y
    }

    // Trim both sides equally. If a residual stroke would be too short,
    // leave the turn alone rather than shifting the destination.
    fn cut(
        self,
        turn: Option<Self>,
        right: Self,
        percent: f64,
    ) -> Option<(Option<Self>, Self, Option<Self>)> {
        let axis = |s: Self| s.walking() && (s.input.x == 0 || s.input.y == 0);
        if !axis(self) || !axis(right) || (self.input.x == 0) == (right.input.x == 0) {
            return None;
        }
        // A player turning from W to D often holds W+D briefly. Extend that
        // same diagonal within the cap, never a jump or a detour the other way.
        if let Some(mid) = turn {
            if !mid.walking()
                || mid.input.x != self.input.x + right.input.x
                || mid.input.y != self.input.y + right.input.y
            {
                return None;
            }
        }
        let used = (right.from.0 - self.to.0)
            .abs()
            .max((right.from.1 - self.to.1).abs());
        let len = |s: Self| (s.to.0 - s.from.0).abs() + (s.to.1 - s.from.1).abs();
        let d = (CORNER - used).min(len(self)).min(len(right));
        if d <= 0 {
            return None;
        }
        let (x, y) = self.to;
        let a = (
            x - d * i64::from(self.input.x),
            y - d * i64::from(self.input.y),
        );
        let b = (
            right.from.0 + d * i64::from(right.input.x),
            right.from.1 + d * i64::from(right.input.y),
        );
        let before = if a == self.from {
            None
        } else {
            Some(Self::straight(self.from, a, percent)?)
        };
        let diagonal = Self::straight(a, b, percent)?;
        let after = if b == right.to {
            None
        } else {
            Some(Self::straight(b, right.to, percent)?)
        };
        let shorter = before.map_or(0, |s| s.ns) + diagonal.ns + after.map_or(0, |s| s.ns);
        let original = self.ns + turn.map_or(0, |s| s.ns) + right.ns;
        (shorter < original).then_some((before, diagonal, after))
    }
}

pub(crate) fn shorten(plan: &[Segment], percent: f64) -> Option<(Vec<Segment>, Shortcut)> {
    if plan.len() < 2 || !(50.0..=150.0).contains(&percent) {
        return None;
    }
    let mut stats = Shortcut::default();
    let mut reduced: Vec<Span> = Vec::with_capacity(plan.len());
    let (mut point, mut at) = ((0, 0), 0);
    // A stack also handles nested retracing (e.g. north, east, west, south).
    'legs: for seg in plan {
        let mut step = Span {
            from: point,
            to: (seg.x, seg.y),
            input: seg.input,
            ns: u64::from(seg.end_us.checked_sub(at)?) * 1000,
        };
        point = step.to;
        at = seg.end_us;
        while let Some(prev) = reduced.last().copied().filter(|p| p.reversed_by(step)) {
            if prev.from == step.to {
                reduced.pop();
                stats.backtracks += 1;
                continue 'legs;
            }
            let Some(net) = Span::straight(prev.from, step.to, percent) else {
                break;
            };
            if net.ns >= prev.ns + step.ns {
                break;
            }
            reduced.pop();
            stats.backtracks += 1;
            step = net;
        }
        reduced.push(step);
    }
    // Do not turn an intentional round trip into an empty walk or leave a
    // stationary dwell dangling at the start/end of a path.
    if !reduced.iter().any(|s| s.input.moving())
        || reduced.first()?.input == Input::default()
        || reduced.last()?.input == Input::default()
    {
        return None;
    }
    let mut budget = MAX_LEGS.checked_sub(reduced.len())?;
    let mut turns: Vec<Span> = Vec::with_capacity(reduced.len());
    let mut rest = reduced.into_iter().peekable();
    while let Some(next) = rest.next() {
        let turn = (next.input.x != 0 && next.input.y != 0).then_some(next);
        let right = if turn.is_some() {
            rest.peek().copied()
        } else {
            Some(next)
        };
        let cut = turns
            .last()
            .and_then(|left| left.cut(turn, right?, percent));
        if let Some((before, diagonal, after)) = cut {
            let available = budget + 2 + usize::from(turn.is_some());
            let count = 1 + usize::from(before.is_some()) + usize::from(after.is_some());
            if count <= available {
                budget = available - count;
                if turn.is_some() {
                    rest.next();
                }
                turns.pop();
                turns.extend(before);
                turns.push(diagonal);
                turns.extend(after);
                stats.corners += 1;
                continue;
            }
        }
        turns.push(next);
    }
    if stats.backtracks + stats.corners == 0 {
        return None;
    }
    // Preserve fractional microseconds across adjacent diagonals. Original
    // jump and wait lengths are integral microseconds, so they stay exact.
    let mut elapsed_ns = 0u64;
    let mut result = Vec::with_capacity(turns.len());
    for span in turns {
        elapsed_ns += span.ns;
        result.push(Segment {
            x: span.to.0,
            y: span.to.1,
            input: span.input,
            end_us: ((elapsed_ns + 500) / 1000) as u32,
        });
    }
    stats.saved_ms = at.checked_sub(result.last()?.end_us)? / 1000;
    (stats.saved_ms > 0).then_some((result, stats))
}

#[cfg(test)]
mod tests;
