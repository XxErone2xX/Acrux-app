//! Opt-in collection of route data. A ticket belongs to one walk,
//! never to an installation, person, map, or game session.
use super::{
    detail::Detail, Data, Goal, Learning, Record, ResultKind, Shortcut, Tile, HISTORY, MAX_HINTS,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const URL: &str = "https://acruxmacro.com/api/route-results";
const TILE_URL: &str = "https://acruxmacro.com/api/tile-candidates";
const BATCH: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Stream {
    Results,
    Tiles,
    Details,
}
use Stream::*;
const STREAMS: [Stream; 3] = [Results, Tiles, Details];

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Visual {
    Off,
    NoReference,
    Reference,
}

// Pending summaries must retain the estimator used when the walk started.
#[derive(Clone, Default, Serialize, Deserialize)]
enum Policy {
    #[default]
    #[serde(rename = "fixed-v1")]
    Single,
    #[serde(rename = "fixed-v2")]
    Paired,
    #[serde(rename = "phase-v1")]
    Phase,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Ticket {
    id: String,
    build: u32,
    visual: Visual,
    #[serde(default)]
    policy: Policy,
}

impl Ticket {
    pub(super) fn new(enabled: bool, reference: bool) -> Self {
        Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            policy: Policy::Phase,
            build: option_env!("GITHUB_RUN_NUMBER")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
            visual: if !enabled {
                Visual::Off
            } else if reference {
                Visual::Reference
            } else {
                Visual::NoReference
            },
        }
    }
    pub(super) fn valid(&self) -> bool {
        valid_id(&self.id)
    }
}
pub(super) fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && uuid::Uuid::parse_str(id)
            .is_ok_and(|u| u.get_version_num() == 4 && u.get_variant() == uuid::Variant::RFC4122)
}

// Only the last 64 runs appear in history. Persist confirmed, unacknowledged
// summaries separately so a new run cannot displace an outstanding receipt.
// The disk format is typed: no raw JSON from a profile is forwarded.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Destination {
    Fish,
    Shop,
    Place,
}

impl From<Goal> for Destination {
    fn from(goal: Goal) -> Self {
        match goal {
            Goal::Fish => Self::Fish,
            Goal::Shop => Self::Shop,
            Goal::Place(_) => Self::Place,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Outcome {
    #[serde(flatten)]
    ticket: Ticket,
    goal: Destination,
    result: ResultKind,
    legs: usize,
    planned_ms: u32,
    elapsed_ms: u32,
    samples: usize,
    changes: u32,
    delta_ms: i32,
    direction_milli: i32,
    error_ms: u32,
    confidence_milli: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timing: Option<super::Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shortcut: Option<Shortcut>,
}

impl Outcome {
    fn new(ticket: Ticket, r: &Record) -> Self {
        let n = r.changes.max(1);
        Self {
            ticket,
            goal: r.goal.into(),
            result: r.result,
            legs: r.legs,
            planned_ms: r.planned_ms,
            elapsed_ms: r.elapsed_ms,
            samples: r.samples,
            changes: r.changes,
            delta_ms: r.delta_us / 1000,
            direction_milli: r.metrics.direction_sum * 1000 / n as i32,
            error_ms: r.metrics.error_ms_sum / n,
            confidence_milli: r.metrics.confidence_milli_sum / n,
            timing: r.timing.clone(),
            shortcut: r.shortcut,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Candidates {
    id: String,
    tiles: Vec<Tile>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Outbox {
    results: VecDeque<Outcome>,
    tiles: VecDeque<Candidates>,
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    pub details: VecDeque<Detail>,
}

impl Outbox {
    pub(super) fn empty(&self) -> bool {
        STREAMS.iter().all(|&stream| self.count(stream) == 0)
    }

    pub(super) fn clear(&mut self, stream: Stream) {
        match stream {
            Results => self.results.clear(),
            Tiles => self.tiles.clear(),
            Details => self.details.clear(),
        }
    }

    pub(super) fn count(&self, stream: Stream) -> usize {
        match stream {
            Results => self.results.len(),
            Tiles => self.tiles.len(),
            Details => self.details.len(),
        }
    }

    pub(super) fn valid(&self, sharing: bool, share_tiles: bool, details: bool) -> bool {
        (sharing || self.results.is_empty())
            && (share_tiles || self.tiles.is_empty())
            && (details || self.details.is_empty())
            && self.details.len() <= HISTORY
            && self.details.iter().all(Detail::valid)
            && self.results.len() <= HISTORY
            && self.tiles.len() <= HISTORY
            && self
                .results
                .iter()
                .all(|r| r.ticket.valid() && r.result.label().is_some())
            && self.tiles.iter().all(|r| {
                valid_id(&r.id)
                    && (1..=MAX_HINTS).contains(&r.tiles.len())
                    && r.tiles.iter().all(Tile::valid)
                    && r.tiles
                        .windows(2)
                        .all(|v| (v[0].from, v[0].to) < (v[1].from, v[1].to))
            })
    }
}

impl Data {
    // Includes #117 files with tickets still attached to the run. A ticket
    // can only be minted at departure, never by loading, labelling or retrying.
    pub(super) fn queue_confirmed(&mut self) {
        self.runs.retain_mut(|r| {
            if r.result.label().is_none() {
                return true;
            }
            if self.sharing && self.outbox.results.len() < HISTORY {
                if let Some(ticket) = r.ticket.take() {
                    self.outbox.results.push_back(Outcome::new(ticket, r));
                }
            }
            if self.share_tiles && self.outbox.tiles.len() < HISTORY {
                if let Some(id) = r.tile_ticket.take() {
                    let tiles: Vec<_> = r.labelled_tiles().copied().collect();
                    if !tiles.is_empty() {
                        self.outbox.tiles.push_back(Candidates { id, tiles });
                    }
                }
            }
            // Keep a single copy of shared records, in the durable queues.
            // Never drop a pending label when the queue fills during review.
            !r.collected || r.ticket.is_some() || r.tile_ticket.is_some()
        });
    }
}

impl Learning {
    pub(super) fn detail_batch(&self) -> Vec<Value> {
        if !self.data.details_enabled() || self.walk.is_some() || self.problem {
            return vec![];
        }
        self.data
            .outbox
            .details
            .front()
            .map(|r| {
                let mut event = json!(r);
                event["os"] = json!(std::env::consts::OS);
                vec![event]
            })
            .unwrap_or_default()
    }

    pub(super) fn tile_batch(&self) -> Vec<Value> {
        if !self.data.share_tiles || self.walk.is_some() || self.problem {
            return Vec::new();
        }
        self.data
            .outbox
            .tiles
            .iter()
            .take(BATCH)
            .map(|r| json!(r))
            .collect()
    }

    pub(super) fn batch(&self) -> Vec<Value> {
        if !self.data.sharing || self.walk.is_some() || self.problem {
            return vec![];
        }
        self.data
            .outbox
            .results
            .iter()
            .take(BATCH)
            .map(|r| {
                let mut event = json!(r);
                event["os"] = json!(std::env::consts::OS);
                event
            })
            .collect()
    }

    pub(super) fn acknowledge(&mut self, batch: &[Value], stream: Stream) {
        let unsent = |id: &str| !batch.iter().any(|v| v["id"] == id);
        let queue = &mut self.data.outbox;
        let before = queue.count(stream);
        match stream {
            Tiles => queue.tiles.retain(|r| unsent(&r.id)),
            Results => queue.results.retain(|r| unsent(&r.ticket.id)),
            Details => queue.details.retain(|r| unsent(&r.ticket.id)),
        }
        // The active replay is separate from the durable data. A late receipt
        // can be flushed immediately without saving a partial replay.
        if before != queue.count(stream) {
            self.save();
        }
    }

    pub(super) fn notify_collection(&self) {
        if let Some(tx) = &self.delivery {
            if self.walk.is_none() && !self.data.outbox.empty() {
                let _ = tx.try_send(());
            }
        }
    }

    pub(crate) fn connect_collection(&mut self) {
        if (!self.data.sharing && !self.data.share_tiles) || self.delivery.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        if thread::Builder::new()
            .name("acrux-route-results".into())
            .spawn(move || deliver(rx, send))
            .is_ok()
        {
            self.delivery = Some(tx);
            self.notify_collection();
        }
    }

    pub(super) fn network_restored(&mut self) {
        for state in &mut self.upload {
            state.next = None;
        }
        self.notify_collection();
    }

    pub(super) fn start_batch(&mut self, stream: Stream, now: Instant) -> Vec<Value> {
        let state = &self.upload[stream as usize];
        if state.sending || state.next.is_some_and(|at| at > now) {
            return vec![];
        }
        let batch = match stream {
            Tiles => self.tile_batch(),
            Results => self.batch(),
            Details => self.detail_batch(),
        };
        self.upload[stream as usize].sending = !batch.is_empty();
        batch
    }

    pub(super) fn finish_batch(
        &mut self,
        batch: &[Value],
        stream: Stream,
        accepted: bool,
        now: Instant,
    ) {
        let state = &mut self.upload[stream as usize];
        // A withdrawal or clear while HTTP was in flight invalidated this batch.
        if !state.sending {
            return;
        }
        state.sending = false;
        if accepted || self.data.outbox.count(stream) == 0 {
            *state = Upload::default();
            if accepted {
                self.acknowledge(batch, stream);
            }
        } else {
            state.delay = (state.delay * 2).clamp(30, 900);
            state.next = Some(now + Duration::from_secs(state.delay));
        }
    }

    pub(super) fn next_retry(&self) -> Option<Instant> {
        if self.walk.is_some() || self.problem {
            return None;
        }
        STREAMS
            .into_iter()
            .filter(|&stream| self.data.outbox.count(stream) != 0)
            .filter_map(|stream| self.upload[stream as usize].next)
            .min()
    }
}

#[derive(Default)]
pub(super) struct Upload {
    sending: bool,
    delay: u64,
    next: Option<Instant>,
}

#[derive(Deserialize)]
struct Receipt {
    accepted: usize,
    ids: Vec<String>,
    schema: usize,
}

impl Receipt {
    fn matches(&self, schema: usize, batch: &[Value]) -> bool {
        self.schema == schema
            && self.accepted == batch.len()
            && self.ids.len() == batch.len()
            && self
                .ids
                .iter()
                .zip(batch)
                .all(|(id, event)| event["id"] == *id)
    }
}

pub(super) fn send(url: &str, batch: &[Value]) -> bool {
    let schema = if batch.first().is_some_and(|r| r.get("frames").is_some()) {
        2
    } else {
        1
    };
    crate::biome::client()
        .ok()
        .and_then(|client| {
            let reply = client
                .post(url)
                .json(&json!({"schema":schema,"results":batch}))
                .send()
                .ok()?;
            if !reply.status().is_success() {
                return None;
            }
            reply.json::<Receipt>().ok()
        })
        .is_some_and(|r| r.matches(schema, batch))
}

pub(super) fn deliver(rx: mpsc::Receiver<()>, mut send_batch: impl FnMut(&str, &[Value]) -> bool) {
    // Network recovery wakes the worker. Routine profile saves do not
    // bypass any queue's backoff or hold the runtime during HTTP.
    loop {
        let deadline = crate::runtime().learning.next_retry();
        match deadline {
            Some(at) => {
                if let Err(mpsc::RecvTimeoutError::Disconnected) =
                    rx.recv_timeout(at.saturating_duration_since(Instant::now()))
                {
                    return;
                }
            }
            None => {
                if rx.recv().is_err() {
                    return;
                }
            }
        }
        for stream in STREAMS {
            let url = if stream == Tiles { TILE_URL } else { URL };
            let batch = crate::runtime()
                .learning
                .start_batch(stream, Instant::now());
            if batch.is_empty() {
                continue;
            }
            let accepted = send_batch(url, &batch);
            crate::runtime()
                .learning
                .finish_batch(&batch, stream, accepted, Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_count_or_an_unrelated_receipt_does_not_confirm_this_transfer() {
        let batch = [json!({"id":"this"})];
        assert!(serde_json::from_value::<Receipt>(json!({"accepted":1})).is_err());
        for (id, schema, accepted, expected) in [
            ("this", 2, 1, true),
            ("other", 2, 1, false),
            ("this", 1, 1, false),
            ("this", 2, 0, false),
        ] {
            let receipt = Receipt {
                ids: vec![id.to_owned()],
                accepted,
                schema,
            };
            assert_eq!(receipt.matches(2, &batch), expected);
        }
    }
}
