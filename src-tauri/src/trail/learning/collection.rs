//! Opt-in collection of labelled route outcomes. A ticket belongs to one walk,
//! never to an installation, person, map, or game session.
use super::{Goal, Learning, Record};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{sync::mpsc, thread, time::Duration};

const URL: &str = "https://acruxmacro.com/api/route-results";
const TILE_URL: &str = "https://acruxmacro.com/api/tile-candidates";
const BATCH: usize = 8;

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
            policy: Policy::Paired,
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

// Use an allowlist, not the on-disk serializer. Never export fingerprints,
// timestamps, dimensions, path digests, place numbers, or input sequences.
fn summary(ticket: &Ticket, r: &Record) -> Value {
    let n = r.changes.max(1) as i32;
    let mut event = json!({
        "id":ticket.id, "build":ticket.build, "os":std::env::consts::OS,
        "policy":ticket.policy, "visual":ticket.visual,
        "goal":match r.goal { Goal::Fish=>"fish",Goal::Shop=>"shop",Goal::Place(_)=>"place" },
        "result":r.result, "legs":r.legs, "plannedMs":r.planned_ms, "elapsedMs":r.elapsed_ms,
        "samples":r.samples, "changes":r.changes, "deltaMs":r.delta_us/1000,
        "directionMilli":r.metrics.direction_sum*1000/n,
        "errorMs":r.metrics.error_ms_sum/r.changes.max(1),
        "confidenceMilli":r.metrics.confidence_milli_sum/r.changes.max(1)
    });
    if let Some(shortcut) = r.shortcut {
        event["shortcut"] = json!({"backtracks":shortcut.backtracks,"corners":shortcut.corners,"savedMs":shortcut.saved_ms});
    }
    event
}

impl Learning {
    pub(super) fn pending_tiles(&self) -> impl Iterator<Item = (&str, &Record)> {
        self.data.runs.iter().filter_map(|r| {
            if !self.data.share_tiles || r.labelled_tiles().next().is_none() {
                return None;
            }
            Some((r.tile_ticket.as_deref()?, r))
        })
    }

    pub(super) fn tile_batch(&self) -> Vec<Value> {
        if self.walk.is_some() || self.problem {
            return Vec::new();
        }
        self.pending_tiles()
            .take(BATCH)
            .map(|(id, r)| {
                let tiles: Vec<_> = r
                    .labelled_tiles()
                    .map(|t| json!({"from":t.from,"to":t.to,"height":t.height}))
                    .collect();
                json!({"id":id,"tiles":tiles})
            })
            .collect()
    }

    pub(super) fn pending(&self) -> impl Iterator<Item = (&Ticket, &Record)> {
        self.data.runs.iter().filter_map(|r| {
            if !self.data.sharing || r.result.label().is_none() {
                return None;
            }
            Some((r.ticket.as_ref()?, r))
        })
    }

    pub(super) fn batch(&self) -> Vec<Value> {
        if self.walk.is_some() || self.problem {
            return vec![];
        }
        self.pending()
            .take(BATCH)
            .map(|(ticket, run)| summary(ticket, run))
            .collect()
    }

    pub(super) fn acknowledge(&mut self, batch: &[Value], tiles: bool) {
        let mut changed = false;
        for r in &mut self.data.runs {
            let id = if tiles {
                r.tile_ticket.as_deref()
            } else {
                r.ticket.as_ref().map(|t| t.id.as_str())
            };
            if id.is_some_and(|id| batch.iter().any(|v| v["id"] == id)) {
                if tiles {
                    r.tile_ticket = None;
                } else {
                    r.ticket = None;
                }
                changed = true;
            }
        }
        // An ongoing walk will persist the receipt on completion. A crash
        // before then can only retry the same idempotent event.
        if changed && self.walk.is_none() {
            self.save();
        }
    }

    pub(super) fn notify_collection(&self) {
        if let Some(tx) = &self.delivery {
            if self.walk.is_none()
                && (self.pending().next().is_some() || self.pending_tiles().next().is_some())
            {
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
            .spawn(move || deliver(rx))
            .is_ok()
        {
            self.delivery = Some(tx);
            self.notify_collection();
        }
    }
}

#[derive(Deserialize)]
struct Receipt {
    accepted: usize,
}

fn deliver(rx: mpsc::Receiver<()>) {
    while rx.recv().is_ok() {
        let mut retry = 30;
        loop {
            // No HTTP calls or sleeps under the game runtime's mutex. Rebuild
            // the batch after each delay so an opt-out also cancels retries.
            let mut failed = false;
            for (url, tiles) in [(URL, false), (TILE_URL, true)] {
                let batch = if tiles {
                    crate::runtime().learning.tile_batch()
                } else {
                    crate::runtime().learning.batch()
                };
                if batch.is_empty() {
                    continue;
                }
                let sent = crate::biome::client().ok().and_then(|client| {
                    client
                        .post(url)
                        .json(&json!({"schema":1,"results":batch}))
                        .send()
                        .and_then(|r| r.error_for_status())
                        .ok()?
                        .json::<Receipt>()
                        .ok()
                });
                if sent.is_some_and(|r| r.accepted == batch.len()) {
                    crate::runtime().learning.acknowledge(&batch, tiles);
                } else {
                    failed = true;
                }
            }
            if !failed {
                break;
            }
            thread::sleep(Duration::from_secs(retry));
            retry = (retry * 2).min(900);
        }
    }
}
