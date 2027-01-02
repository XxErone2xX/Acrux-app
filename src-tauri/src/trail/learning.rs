//! Advisory timing with fixed gains and explicitly pinned references.
mod collection;
mod detail;
mod phase;
mod screen;
mod tiles;
use super::shortcut::Shortcut;
use super::terrain::{Tile, BLOCKED, MAX_HINTS};
use super::Segment;
use crate::vision::Frame;
use collection::{
    Stream::{Details, Results, Tiles},
    Ticket,
};
#[cfg(desktop)]
pub(crate) use detail::Stop;
use screen::Sample;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    io::Write,
    path::PathBuf,
    sync::Arc,
};

const HISTORY: usize = 64;
const TRACE_LIMIT: usize = 512;
const MIN_INTERVAL_MS: u32 = 150;
const STORE: &str = "route-learning-v1.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Goal {
    Fish,
    Shop,
    Place(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ResultKind {
    Unknown,
    Cast,
    Dialog,
    Success,
    Failure,
    Interrupted,
    Cancelled,
}
impl ResultKind {
    fn label(self) -> Option<bool> {
        match self {
            Self::Cast | Self::Dialog | Self::Success => Some(true),
            Self::Failure => Some(false),
            _ => None,
        }
    }
}

// A shared model estimates confidence. It never changes the controller gain.
const FIXED_GAIN: f32 = 0.5;
const MAX_ADJUSTMENT_MS: i32 = 100;
const REFERENCES: usize = 8;

#[derive(Clone, Serialize, Deserialize)]
struct Reference {
    id: i64,
    key: String,
    goal: Goal,
    size: (usize, usize),
    trace: Vec<Sample>,
    #[serde(default)]
    automatic: bool,
}

impl Reference {
    fn matches(&self, goal: Goal, key: &str, size: (usize, usize)) -> bool {
        self.goal == goal && self.key == key && self.size == size
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Metrics {
    direction_sum: i32,
    error_ms_sum: u32,
    confidence_milli_sum: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Rejection {
    NoReference,
    NeedFrames,
    Stale,
    NeedPairs,
    WeakMatch,
    Ambiguous,
    LocalChange,
    BelowThreshold,
    Inconsistent,
}

// Only counted for walks that started with a result-sharing ticket. Never
// include frame times, scene signatures, leg numbers or route identifiers.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Timing {
    checked_legs: u32,
    attempts: u32,
    rejected: BTreeMap<Rejection, u32>,
}

#[derive(Default)]
struct LegChecks {
    index: usize,
    samples: usize,
    attempts: u8,
    done: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Record {
    id: i64,
    key: String,
    goal: Goal,
    size: (usize, usize),
    legs: usize,
    planned_ms: u32,
    elapsed_ms: u32,
    result: ResultKind,
    samples: usize,
    changes: u32,
    delta_us: i32,
    #[serde(default)]
    metrics: Metrics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timing: Option<Timing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ticket: Option<Ticket>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shortcut: Option<Shortcut>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tiles: Vec<Tile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tile_ticket: Option<String>,
    trace: Vec<Sample>,
    #[serde(default)]
    collected: bool,
}

impl Record {
    // A return to the takeoff scene is a possible obstruction only on
    // a labelled failed walk. It never establishes that a jump is impossible.
    fn labelled_tiles(&self) -> impl Iterator<Item = &Tile> {
        self.tiles
            .iter()
            .filter(|t| self.result.label() == Some(t.height != BLOCKED))
    }
}

struct Walk {
    record: Record,
    plan: Arc<[Segment]>,
    reference: Vec<Sample>,
    start: Option<f64>,
    #[cfg(any(target_os = "android", test))]
    capture_origin_ns: Option<i64>,
    shift: i32,
    windows: Vec<(u32, u32)>,
    consecutive: u32,
    checks: LegChecks,
    tracking: Option<detail::Tracking>,
}
impl Walk {
    fn elapsed(&self, now: f64) -> u32 {
        ((now - self.start.unwrap_or(now)) * 1000.).round().max(0.) as u32
    }
    fn position(&self, now: f64) -> u32 {
        (self.elapsed(now) as i64 - i64::from(self.shift / 1000)).max(0) as u32
    }

    fn estimate(&self, begin: u32, end: u32, now: f64) -> Result<(f32, f32), Rejection> {
        if self.reference.is_empty() {
            return Err(Rejection::NoReference);
        }
        let [.., prev, last] = self.record.trace.as_slice() else {
            return Err(Rejection::NeedFrames);
        };
        if self.consecutive < 2 || prev.ms < begin {
            return Err(Rejection::NeedFrames);
        }
        if self.position(now).saturating_sub(last.ms) > MIN_INTERVAL_MS + 75
            || last.ms.saturating_sub(prev.ms) > MIN_INTERVAL_MS * 2
            || last.ms <= prev.ms
        {
            return Err(Rejection::Stale);
        }
        prev.lag(*last, &self.reference, begin, end)
    }

    fn adjustment(&mut self, index: usize, now: f64) -> Option<i32> {
        let seg = *self.plan.get(index)?;
        if index < self.checks.index {
            return None;
        }
        let begin = if index == 0 {
            0
        } else {
            self.plan[index - 1].end_us
        };
        let duration = seg.end_us - begin;
        if seg.input.jump || !seg.input.moving() || duration < 600_000 {
            return None;
        }
        if index != self.checks.index {
            self.checks = LegChecks {
                index,
                ..Default::default()
            };
        }
        // The 220 ms window can include at most two fresh 150 ms samples
        // after the first check. Polling the same evidence costs no attempt.
        let samples = self.record.trace.len();
        if self.checks.done
            || self.checks.attempts >= 3
            || (self.checks.attempts > 0 && self.checks.samples == samples)
        {
            return None;
        }
        self.checks.attempts += 1;
        self.checks.samples = samples;
        let estimate = self.estimate(begin / 1000, seg.end_us / 1000, now);
        if let Some(stats) = &mut self.record.timing {
            stats.checked_legs += u32::from(self.checks.attempts == 1);
            stats.attempts += 1;
            if let Err(reason) = estimate {
                *stats.rejected.entry(reason).or_default() += 1;
            }
        }
        // The reference is fixed at departure. Only new live evidence can change.
        self.checks.done = estimate.is_ok() || self.reference.is_empty();
        if let Err(reason) = estimate {
            let ms = self.position(now);
            if let Some(t) = &mut self.tracking {
                t.checks.push((index + 1, ms, Some(reason), 0));
            }
        }
        let (lag, confidence) = estimate.ok()?;
        // The scheduler asks before the end of the leg. Even a fully
        // confident prediction can only move its deadline by 8% or 100 ms.
        let limit = (duration as i32 / 100 * 8).min(MAX_ADJUSTMENT_MS * 1000);
        let change = (lag * 1000. * FIXED_GAIN * confidence)
            .round()
            .clamp(-(limit as f32), limit as f32) as i32;
        let ms = self.position(now);
        if let Some(t) = &mut self.tracking {
            t.checks.push((index + 1, ms, None, change));
        }
        self.shift += change;
        self.record.delta_us = self.shift;
        self.record.changes += 1;
        self.record.metrics.direction_sum += lag.signum() as i32;
        self.record.metrics.error_ms_sum += lag.abs().round() as u32;
        self.record.metrics.confidence_milli_sum += (confidence * 1000.).round() as u32;
        Some(change)
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Data {
    vision_off: bool,
    #[serde(default)]
    shortcuts_off: bool,
    runs: VecDeque<Record>,
    #[serde(default)]
    references: VecDeque<Reference>,
    // Separate from legacy choices. An old opt-in never covers a trace.
    #[serde(default)]
    detail_consent: Option<bool>,
    #[serde(default)]
    sharing: bool,
    #[serde(default)]
    share_tiles: bool,
    // #117 only saved the two permissions. A refusal must survive restarts too.
    #[serde(default)]
    sharing_decided: bool,
    #[serde(default, skip_serializing_if = "collection::Outbox::empty")]
    outbox: collection::Outbox,
}

impl Data {
    fn details_enabled(&self) -> bool {
        self.detail_consent == Some(true) && self.sharing && self.share_tiles
    }

    fn select_reference(&mut self, id: i64) -> bool {
        let Some(run) = self.runs.iter().find(|r| r.id == id) else {
            return false;
        };
        if run.result.label() != Some(true) || run.trace.len() < 3 {
            return false;
        }
        let same = |r: &Reference| r.matches(run.goal, &run.key, run.size);
        self.references.retain(|r| !same(r));
        if self.references.len() >= REFERENCES {
            self.references.pop_front();
        }
        self.references.push_back(Reference {
            id,
            goal: run.goal,
            key: run.key.clone(),
            size: run.size,
            trace: run.trace.clone(),
            automatic: false,
        });
        true
    }
}

#[derive(Default)]
pub(crate) struct Learning {
    data: Data,
    path: Option<PathBuf>,
    walk: Option<Walk>,
    waiting: Option<(i64, f64)>,
    problem: bool,
    unreadable: bool,
    delivery: Option<std::sync::mpsc::SyncSender<()>>,
    upload: [collection::Upload; 3],
}

impl Learning {
    pub fn load(&mut self, profile: &std::path::Path) {
        let path = profile.with_file_name(STORE);
        self.path = Some(path.clone());
        if !path.exists() {
            return;
        }
        let read = || -> Option<Data> {
            // 64 queued detail packets (<=96 KiB each) plus the old 2 MB budget.
            if path.metadata().ok()?.len() > 9_000_000 {
                return None;
            }
            let data: Data = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            let invalid_trace = |trace: &[Sample]| {
                trace.len() > TRACE_LIMIT
                    || trace
                        .windows(2)
                        .any(|p| p[1].ms.saturating_sub(p[0].ms) < MIN_INTERVAL_MS)
                    || trace.iter().any(|p| p.ms > 451_000)
            };
            if !data
                .outbox
                .valid(data.sharing, data.share_tiles, data.details_enabled())
                || data.references.len() > REFERENCES
                || data
                    .references
                    .iter()
                    .any(|r| r.trace.len() < 3 || invalid_trace(&r.trace))
                || data.runs.len() > HISTORY
                || data.runs.iter().any(|r| {
                    r.id <= 0
                        || r.id > 9_000_000_000_000_000
                        || invalid_trace(&r.trace)
                        || r.changes > 4096
                        || r.metrics.direction_sum.unsigned_abs() > r.changes
                        || r.metrics.error_ms_sum > r.changes * 680
                        || r.metrics.confidence_milli_sum > r.changes * 1000
                        || r.tiles.len() > MAX_HINTS
                        || r.tiles.iter().any(|t| !t.valid())
                        || r.tiles
                            .windows(2)
                            .any(|v| (v[0].from, v[0].to) >= (v[1].from, v[1].to))
                        || r.tile_ticket
                            .as_ref()
                            .is_some_and(|id| !data.share_tiles || !collection::valid_id(id))
                        || r.ticket
                            .as_ref()
                            .is_some_and(|ticket| !data.sharing || !ticket.valid())
                })
            {
                return None;
            }
            Some(data)
        };
        match read() {
            Some(mut data) => {
                let migrated = data.references.iter().any(|r| r.automatic);
                data.references.retain(|r| !r.automatic);
                data.queue_confirmed();
                self.data = data;
                if migrated {
                    self.save();
                }
            }
            None => {
                self.problem = true;
                self.unreadable = true;
                self.data.vision_off = true;
            }
        }
    }
    fn save(&mut self) -> bool {
        // A future version or a damaged file must not be silently replaced.
        if self.unreadable {
            return false;
        }
        self.data.queue_confirmed();
        let Some(path) = self.path.as_ref() else {
            return true;
        };
        let write = || -> std::io::Result<()> {
            let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            {
                // Batch the many small JSON writes for up to 24 saved traces.
                let mut writer = std::io::BufWriter::new(&mut file);
                serde_json::to_writer(&mut writer, &self.data)?;
                writer.flush()?;
            }
            file.persist(path)?;
            Ok(())
        };
        self.problem = write().is_err();
        if !self.problem {
            self.notify_collection();
        }
        !self.problem
    }

    pub fn shortcuts_enabled(&self) -> bool {
        !self.data.shortcuts_off && !self.unreadable
    }

    pub fn begin(
        &mut self,
        goal: Goal,
        plan: Arc<[Segment]>,
        size: (usize, usize),
        shortcut: Option<Shortcut>,
    ) {
        self.waiting = None;
        let Some(last) = plan.last() else { return };
        let mut hash = Sha256::new();
        // Sample short windows around jumps for terrain review. Only walking
        // windows contribute to timing adjustments.
        let mut windows: Vec<(u32, u32)> = Vec::new();
        let mut from = 0u32;
        let mut jumping = false;
        for seg in plan.iter() {
            let window = if seg.input.moving() && seg.input.jump && !jumping {
                Some((
                    (from / 1000u32).saturating_sub(300),
                    (from / 1000 + 900).min(last.end_us / 1000),
                ))
            } else if seg.input.moving() && !seg.input.jump && seg.end_us - from >= 600_000 {
                let end = seg.end_us / 1000;
                Some(((from / 1000).max(end.saturating_sub(2_000)), end))
            } else {
                None
            };
            jumping = seg.input.jump;
            if let Some((begin, end)) = window {
                match windows.last_mut() {
                    Some(previous) if begin <= previous.1 + 500 => {
                        previous.0 = previous.0.min(begin);
                        previous.1 = previous.1.max(end);
                    }
                    _ => windows.push((begin, end)),
                }
            }
            from = seg.end_us;
            hash.update(seg.x.to_le_bytes());
            hash.update(seg.y.to_le_bytes());
            hash.update(seg.end_us.to_le_bytes());
            hash.update([u8::from(seg.input.jump)]);
        }
        let key = format!("{:x}", hash.finalize())[..24].to_owned();
        let reference = self
            .data
            .references
            .iter()
            .find(|r| r.matches(goal, &key, size));
        let ticket = (self.data.sharing && self.data.outbox.count(Results) < HISTORY)
            .then(|| Ticket::new(!self.data.vision_off, reference.is_some()));
        let id = chrono::Utc::now()
            .timestamp_millis()
            .max(self.data.runs.back().map_or(1, |r| r.id + 1));
        let planned_ms = last.end_us / 1000;
        let collected = self.data.details_enabled();
        let track = collected && ticket.is_some() && self.data.outbox.count(Details) < HISTORY;
        let record = Record {
            collected,
            id,
            key,
            goal,
            size,
            legs: plan.len(),
            planned_ms,
            elapsed_ms: 0,
            result: ResultKind::Unknown,
            samples: 0,
            changes: 0,
            delta_us: 0,
            metrics: Metrics::default(),
            timing: ticket.as_ref().map(|_| Timing::default()),
            ticket,
            shortcut,
            tiles: Vec::new(),
            tile_ticket: (self.data.share_tiles
                && !self.data.vision_off
                && self.data.outbox.count(Tiles) < HISTORY)
                .then(|| uuid::Uuid::new_v4().simple().to_string()),
            trace: Vec::new(),
        };
        self.walk = Some(Walk {
            record,
            plan,
            reference: reference.map(|r| r.trace.clone()).unwrap_or_default(),
            start: None,
            #[cfg(any(target_os = "android", test))]
            capture_origin_ns: None,
            shift: 0,
            checks: LegChecks::default(),
            tracking: track.then(detail::Tracking::default),
            consecutive: 0,
            windows,
        });
    }
    pub fn step(&mut self, leg: usize) {
        if let Some(w) = &mut self.walk {
            if let Some(t) = &mut w.tracking {
                if leg <= w.plan.len() {
                    t.leg = leg;
                }
            }
        }
    }

    #[cfg(desktop)]
    pub fn interrupted(&mut self, reason: Stop) {
        if let Some(t) = self.walk.as_mut().and_then(|w| w.tracking.as_mut()) {
            t.stop = Some(reason);
        }
    }

    pub fn start(&mut self, now: f64) {
        if let Some(w) = &mut self.walk {
            w.start.get_or_insert(now);
        }
    }
    #[cfg(any(target_os = "android", test))]
    pub fn start_capture(&mut self, now: f64, origin_ns: i64) {
        self.start(now);
        if let Some(w) = &mut self.walk {
            w.capture_origin_ns.get_or_insert(origin_ns);
        }
    }
    // Align the two monotonic clocks once, at departure. Recomputing the
    // offset on every callback would reintroduce delivery jitter.
    #[cfg(any(target_os = "android", test))]
    fn captured_at(&self, ns: i64, now: f64) -> Option<f64> {
        let w = self.walk.as_ref()?;
        let elapsed_ns = ns.checked_sub(w.capture_origin_ns?)?;
        // Round before converting to seconds so two half-ms timestamps
        // exactly 150 ms apart cannot end up 149 ms apart by cancellation.
        let elapsed_ms = elapsed_ns.checked_add(500_000)? / 1_000_000;
        let at = w.start? + elapsed_ms as f64 / 1000.;
        (ns > 0 && elapsed_ns >= 0 && at <= now + 0.005).then_some(at)
    }
    #[cfg(any(target_os = "android", test))]
    pub fn capture_id(&self, ns: i64, now: f64) -> i64 {
        // Zero requests surface warm-up only. An early image must not start
        // the 150 ms throttle before the sampling window actually opens.
        let ready = if ns == 0 {
            self.sample_wait_ms(now).is_some_and(|ms| ms <= 100)
        } else {
            self.captured_at(ns, now)
                .and_then(|at| self.sample_wait_ms(at))
                == Some(0)
        };
        if ready {
            self.sample_id()
        } else {
            0
        }
    }
    #[cfg(any(target_os = "android", test))]
    pub fn sample_captured(&mut self, id: i64, ns: i64, now: f64, frame: &Frame<'_>) {
        if let Some(at) = self.captured_at(ns, now) {
            self.sample(id, at, frame);
        }
    }
    pub fn sample_id(&self) -> i64 {
        self.walk
            .as_ref()
            .filter(|w| {
                w.start.is_some()
                    && !w.windows.is_empty()
                    && !self.data.vision_off
                    && w.record.trace.len() < TRACE_LIMIT
            })
            .map_or(0, |w| w.record.id)
    }
    pub fn sample_wait_ms(&self, now: f64) -> Option<u32> {
        let w = self.walk.as_ref()?;
        let ms = w.position(now);
        let i = w.windows.partition_point(|&(_, end)| end < ms);
        Some(w.windows.get(i)?.0.saturating_sub(ms))
    }
    pub fn sample(&mut self, id: i64, now: f64, frame: &Frame<'_>) {
        if id == 0 || self.sample_id() != id || self.sample_wait_ms(now) != Some(0) {
            return;
        }
        let Some(w) = &mut self.walk else { return };
        let ms = w.position(now);
        if w.record.size != (frame.width, frame.height) {
            if let Some(t) = &mut w.tracking {
                t.resized = t.resized.saturating_add(1);
            }
            w.consecutive = 0;
            return;
        }
        if ms > w.record.planned_ms
            || w.record
                .trace
                .last()
                .is_some_and(|p| ms < p.ms + MIN_INTERVAL_MS)
        {
            return;
        }
        if let Some(s) = Sample::read(frame, ms) {
            w.record.trace.push(s);
            w.consecutive += 1;
        } else {
            if let Some(t) = &mut w.tracking {
                t.dim = t.dim.saturating_add(1);
            }
            w.consecutive = 0;
        }
    }
    pub fn adjust(&mut self, index: usize, now: f64) -> i32 {
        if self.data.vision_off {
            return 0;
        }
        self.walk
            .as_mut()
            .and_then(|w| w.adjustment(index, now))
            .unwrap_or(0)
    }
    pub fn finish(&mut self, kind: ResultKind, now: f64) -> Option<String> {
        let w = self.walk.take()?;
        let elapsed = w.elapsed(now);
        let mut r = w.record;
        r.elapsed_ms = elapsed;
        r.result = kind;
        r.samples = r.trace.len();
        if let (Some(t), Some(ticket)) = (w.tracking, r.ticket.as_ref()) {
            self.data
                .outbox
                .details
                .push_back(detail::Detail::new(ticket.clone(), &r, &w.plan, t));
        }
        if kind == ResultKind::Unknown {
            r.tiles = tiles::candidates(&w.plan, &r.trace);
            // Only a summary and unlabelled candidates are needed for later
            // feedback. No second copy of the uploaded probe sequence.
            if r.collected {
                r.trace.clear();
                r.key.clear();
                r.size = (0, 0);
            }
            self.waiting = Some((r.id, now + 45.));
        } else {
            r.trace.clear();
            r.ticket = None;
            r.tile_ticket = None;
        }
        let reason = match kind {
            ResultKind::Unknown => "도착 미확인",
            ResultKind::Interrupted => "입력 중단",
            _ => "취소",
        };
        let mut log = format!(
            "길 실행 · {reason} · 화면 표본 {}개 · 보정 {}회 ({:+}ms)",
            r.samples,
            r.changes,
            r.delta_us / 1000
        );
        if !r.collected || (kind == ResultKind::Unknown && self.data.details_enabled()) {
            self.data.runs.push_back(r);
        }
        if self.data.runs.len() > HISTORY {
            self.data.runs.pop_front();
        }
        // Candidate scenes expire independently of saved references.
        for success in [true, false] {
            for entry in self
                .data
                .runs
                .iter_mut()
                .rev()
                .filter(|r| !r.trace.is_empty() && (r.result.label() == Some(true)) == success)
                .skip(8)
            {
                entry.trace.clear();
            }
        }
        if !self.save() {
            log.push_str(" · 저장 실패");
        }
        Some(log)
    }

    pub fn cancel(&mut self, now: f64) -> Option<String> {
        self.waiting = None;
        self.finish(ResultKind::Cancelled, now)
    }
    pub fn confirm(&mut self, goal: Goal, now: f64) -> Option<String> {
        let (id, until) = self.waiting?;
        if now > until {
            self.waiting = None;
            return None;
        }
        let run = self.data.runs.back_mut()?;
        if run.id != id || run.result != ResultKind::Unknown || run.goal != goal {
            return None;
        }
        let (result, evidence) = match goal {
            Goal::Fish => (ResultKind::Cast, "투척 반응"),
            Goal::Shop => (ResultKind::Dialog, "판매 대화창"),
            _ => return None,
        };
        run.result = result;
        self.waiting = None;
        let status = if self.save() { "" } else { " · 저장 실패" };
        Some(format!("길 도착 성공 · {evidence} 확인{status}"))
    }
    fn set_sharing(&mut self, results: bool, tiles: bool) {
        self.data.sharing_decided = true;
        self.data.sharing = results;
        self.data.share_tiles = tiles;
        let details = self.data.details_enabled();
        for (stream, allowed) in [(Results, results), (Tiles, tiles), (Details, details)] {
            if !allowed {
                self.data.outbox.clear(stream);
                self.upload[stream as usize] = collection::Upload::default();
            }
        }
        if !details {
            if let Some(w) = &mut self.walk {
                w.tracking = None;
            }
            // Neither earlier details nor their outstanding labels may be
            // revived after withdrawal.
            self.data.runs.retain(|r| !r.collected);
        }
        // Only departure can create a ticket. A new choice may revoke an
        // existing ticket but never adds one to a previous or current walk.
        for run in self
            .data
            .runs
            .iter_mut()
            .chain(self.walk.iter_mut().map(|w| &mut w.record))
        {
            if !results {
                run.ticket = None;
                run.timing = None;
            }
            if !tiles {
                run.tile_ticket = None;
            }
        }
    }

    pub fn command(&mut self, action: &str, id: Option<i64>) -> Result<serde_json::Value, String> {
        if action == "needsConsent" {
            return Ok(serde_json::Value::Bool(self.data.detail_consent.is_none()));
        }
        if action == "online" {
            if !self.data.outbox.empty() && (!self.problem || self.save()) {
                self.network_restored();
            }
            return Ok(serde_json::Value::Null);
        }
        if action != "status" {
            let before = (self.data.clone(), self.waiting, self.unreadable);
            match action {
                "success" | "failure" => {
                    let run = self
                        .data
                        .runs
                        .iter_mut()
                        .find(|r| Some(r.id) == id && r.result == ResultKind::Unknown)
                        .ok_or("이미 처리했거나 만료된 기록입니다.")?;
                    run.result = if action == "success" {
                        ResultKind::Success
                    } else {
                        ResultKind::Failure
                    };
                    if run.result == ResultKind::Failure {
                        run.trace.clear();
                    }
                    if self.waiting.is_some_and(|(i, _)| i == run.id) {
                        self.waiting = None;
                    }
                }
                "acceptSharing" => self.set_sharing(true, true),
                "acceptDetails" | "declineSharing" => {
                    let yes = action == "acceptDetails";
                    self.data.detail_consent = Some(yes);
                    self.set_sharing(yes, yes);
                }
                "share" | "withdraw" => self.set_sharing(action == "share", self.data.share_tiles),
                "shareTiles" | "withdrawTiles" => {
                    self.set_sharing(self.data.sharing, action == "shareTiles")
                }
                "clear" | "on" | "off" | "reference" | "unpin" | "shortcutsOn" | "shortcutsOff"
                    if self.walk.is_some() =>
                {
                    return Err("이동 후 다시 시도하세요.".into())
                }
                "reference" => {
                    if !id.is_some_and(|id| self.data.select_reference(id)) {
                        return Err("화면 표본이 남아 있는 성공 기록을 선택하세요.".into());
                    }
                }
                "unpin" => self.data.references.retain(|r| Some(r.id) != id),
                "clear" => {
                    self.data.runs.clear();
                    self.data.outbox = collection::Outbox::default();
                    self.upload = Default::default();
                    self.data.references.clear();
                    self.waiting = None;
                    self.unreadable = false;
                }
                "on" | "off" => self.data.vision_off = action == "off",
                "shortcutsOn" | "shortcutsOff" => {
                    self.data.shortcuts_off = action == "shortcutsOff"
                }
                _ => return Err("알 수 없는 이동 기록 요청입니다.".into()),
            }
            if !self.save() {
                // Even a failed disk write must stop future sends in this process.
                if !matches!(action, "declineSharing" | "withdraw" | "withdrawTiles") {
                    (self.data, self.waiting, self.unreadable) = before;
                }
                return Err("이동 기록 또는 설정을 저장하지 못했습니다.".into());
            }
        }
        let runs: Vec<_> = self
            .data
            .runs
            .iter()
            .rev()
            .map(|r| {
                let reference = self
                    .data
                    .references
                    .iter()
                    .find(|v| v.matches(r.goal, &r.key, r.size));
                serde_json::json!({
                    "id":r.id,"goal":r.goal,"result":r.result,"legs":r.legs,"ms":r.elapsed_ms,
                    "samples":r.samples,"changes":r.changes,"delta":r.delta_us/1000,
                    "shortcut":r.shortcut,
                    "tiles":r.labelled_tiles().collect::<Vec<_>>(),
                    "canPin":r.result.label()==Some(true) && r.trace.len()>=3,
                    "referenceId":reference.map(|v|v.id)
                })
            })
            .collect();
        Ok(
            serde_json::json!({"enabled":!self.data.vision_off,"problem":self.problem,"runs":runs,
            "shareTiles":self.data.share_tiles,"pendingTiles":self.data.outbox.count(Tiles),
            "details":self.data.details_enabled(),"pendingDetails":self.data.outbox.count(Details),
            "reviewedTiles":super::terrain::reviewed_count(),
            "sharing":self.data.sharing,"pending":self.data.outbox.count(Results),"shortcuts":self.shortcuts_enabled()}),
        )
    }
}

#[cfg(test)]
mod replay;
#[cfg(test)]
mod tests;
