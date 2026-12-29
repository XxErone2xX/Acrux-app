//! Spawn-relative, directional minor-tile transitions. Local observations and
//! the shared, reviewed build input never share a write path.
use super::{Input, Segment, MAX_LEGS, ONE, RANGE, VERSION};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

type Cell = [i16; 2];
pub(super) type Edge = (Cell, Cell);
pub(super) const FLAT: u8 = 0;
pub(super) const JUMP: u8 = 1;
pub(super) const BLOCKED: u8 = 2;
pub(super) const MAX_HINTS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tile {
    pub from: Cell,
    pub to: Cell,
    pub height: u8,
}
impl Tile {
    pub(super) fn valid(&self) -> bool {
        self.height <= BLOCKED
            && self.from != self.to
            && self.from.into_iter().zip(self.to).all(|(a, b)| {
                a.abs_diff(b) <= 1 && [a, b].iter().all(|&v| i64::from(v).abs() <= RANGE / ONE)
            })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    origin: String,
    reviewed: Vec<Tile>,
}

#[derive(Default)]
struct Terrain(BTreeMap<Edge, u8>);

impl Terrain {
    fn parse(input: &str) -> Option<Self> {
        let catalog: Catalog = serde_json::from_str(input).ok()?;
        if catalog.origin != VERSION {
            return None;
        }
        let mut terrain = Self::default();
        for tile in catalog.reviewed {
            if !tile.valid()
                || terrain
                    .0
                    .insert((tile.from, tile.to), tile.height)
                    .is_some()
            {
                return None;
            }
        }
        Some(terrain)
    }
}

const DATA: &str = include_str!("terrain/verified.json");
static COMMON: LazyLock<Terrain> = LazyLock::new(|| Terrain::parse(DATA).unwrap_or_default());

pub(crate) fn reviewed_count() -> usize {
    COMMON.0.len()
}

pub(super) const SPAWN: Segment = Segment {
    input: Input {
        x: 0,
        y: 0,
        jump: false,
    },
    x: 0,
    y: 0,
    end_us: 0,
};

// Rasterize a validated 8-way leg. Keep the original sub-tile endpoints and
// interpolate absolute deadlines, including when a coordinate is negative.
pub(super) fn crossings(
    start: Segment,
    end: Segment,
) -> impl Iterator<Item = (Edge, Segment, Segment)> {
    let cell = |s: Segment| [s.x.div_euclid(ONE) as i16, s.y.div_euclid(ONE) as i16];
    let a = cell(start);
    let b = cell(end);
    let n = i64::from(a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])));
    let mut prev = start;
    (1..=n).map(move |i| {
        let interpolate = |a: i64, b: i64| a + (b - a) * i / n;
        let next = Segment {
            x: interpolate(start.x, end.x),
            y: interpolate(start.y, end.y),
            end_us: interpolate(i64::from(start.end_us), i64::from(end.end_us)) as u32,
            input: end.input,
        };
        let from = std::mem::replace(&mut prev, next);
        ((cell(from), cell(next)), from, next)
    })
}

pub(crate) enum Decision {
    Unchanged,
    Jump(Vec<Segment>),
    Original,
}

// Only revise a proposed plan. Any unsupported change falls back to the
// recorded walk, with no delay or wait for a screen check.
pub(crate) fn apply(plan: &[Segment], can_jump: bool) -> Decision {
    COMMON.apply(plan, can_jump)
}

impl Terrain {
    fn apply(&self, plan: &[Segment], can_jump: bool) -> Decision {
        if self.0.is_empty() {
            return Decision::Unchanged;
        }
        let mut out = Vec::with_capacity(plan.len());
        let mut start = SPAWN;
        let mut changed = false;
        for &end in plan {
            let mut at = start;
            for (edge, from, to) in crossings(start, end) {
                match self.0.get(&edge).copied() {
                    Some(BLOCKED) => return Decision::Original,
                    Some(JUMP) if !end.input.jump => {
                        // One full transition with jump held. Preserve the
                        // original endpoint, direction and total time.
                        if !can_jump
                            || to.end_us - from.end_us < 90_000
                            || (from.end_us != at.end_us && from.end_us - at.end_us < 90_000)
                            || (to.end_us != end.end_us && end.end_us - to.end_us < 90_000)
                        {
                            return Decision::Original;
                        }
                        if from.end_us > at.end_us {
                            out.push(Segment {
                                input: end.input,
                                ..from
                            });
                        }
                        out.push(Segment {
                            input: Input {
                                jump: true,
                                ..end.input
                            },
                            ..to
                        });
                        at = to;
                        changed = true;
                    }
                    // Flat and unknown keep walking. Never erase a recorded jump.
                    _ => {}
                }
            }
            if at.end_us < end.end_us {
                out.push(end)
            }
            if out.len() > MAX_LEGS {
                return Decision::Original;
            }
            start = end;
        }
        if changed {
            Decision::Jump(out)
        } else {
            Decision::Unchanged
        }
    }
}

#[cfg(test)]
mod tests;
