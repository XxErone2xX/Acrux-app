//! Suggested transitions for offline review only. Neither successful runs nor
//! the screen fingerprints below can update the bundled terrain.
use super::screen::{dispersed, sites, MIN_SHARED};
use super::{Sample, Segment};
use crate::trail::terrain::{crossings, Edge, Tile, BLOCKED, FLAT, JUMP, MAX_HINTS, SPAWN};
use std::collections::BTreeMap;

fn moved(visible: u128, changes: u128) -> bool {
    let n = sites(visible).count_ones();
    let active = changes & visible;
    n >= MIN_SHARED && sites(active).count_ones() * 5 >= n && dispersed(active)
}

// Look for the same comparisons changing at takeoff and remaining changed
// after landing, or returning to the original state. A missing sign at any
// stage cannot be used as evidence of either outcome.
fn landing(first: Sample, air: Sample, last: Sample) -> Option<u8> {
    let visible = first.mask & last.mask;
    let common = visible & air.mask;
    let lift = first.signs ^ air.signs;
    let delta = first.signs ^ last.signs;
    if !moved(first.mask & air.mask, lift) {
        return None;
    }
    if moved(visible, delta) && moved(common, lift & delta) {
        return Some(JUMP);
    }
    let returned = |mask| sites(mask & delta).count_ones() * 20 <= sites(mask).count_ones();
    if returned(visible) && returned(common) && moved(common, lift & !delta) {
        return Some(BLOCKED);
    }
    None
}

fn jump_hint(trace: &[Sample], ms: u32, until: u32) -> Option<u8> {
    let before = trace.partition_point(|s| s.ms <= ms);
    let first = *trace.get(before.checked_sub(1)?)?;
    if ms - first.ms > 225 {
        return None;
    }
    let end = trace.partition_point(|s| s.ms <= until.min(ms + 900));
    let window = trace.get(before..end)?;
    let mid = window.partition_point(|s| s.ms < ms + 450);
    let mut previous = first;
    let mut hint = None;
    for &s in window {
        if s.ms - previous.ms > 300 {
            return None;
        }
        previous = s;
        if s.ms >= ms + 450 {
            for &air in &window[..mid] {
                if let Some(height) = landing(first, air, s) {
                    if hint.is_some_and(|prior| prior != height) {
                        return None;
                    }
                    hint = Some(height);
                }
            }
        }
    }
    hint
}

pub(super) fn candidates(plan: &[Segment], trace: &[Sample]) -> Vec<Tile> {
    if trace.len() < 2 {
        return Vec::new();
    }
    let mut edges = BTreeMap::<Edge, Option<u8>>::new();
    let mut suggest = |edge: Edge, height: u8| {
        edges
            .entry(edge)
            .and_modify(|v| {
                if *v != Some(height) {
                    *v = None
                }
            })
            .or_insert(Some(height));
    };
    let mut start = SPAWN;
    let mut airborne_until = 0;
    for (index, &end) in plan.iter().enumerate() {
        let begin = start.end_us / 1000;
        if end.input.jump && !start.input.jump && end.input.moving() {
            // A held jump is one attempt, not a chain of separate ledges.
            let mut until = end.end_us / 1000;
            let mut edge = crossings(start, end).next().map(|v| v.0);
            let mut prev = end;
            for next in &plan[index + 1..] {
                if until >= begin + 900
                    || next.input.x != end.input.x
                    || next.input.y != end.input.y
                    || next.input.jump
                {
                    break;
                }
                // A short key press can end before reaching the first tile.
                if edge.is_none() && until <= begin + 250 {
                    edge = crossings(prev, *next).next().map(|v| v.0);
                }
                until = next.end_us / 1000;
                prev = *next;
            }
            if let (Some(height), Some(edge)) = (jump_hint(trace, begin, until), edge) {
                suggest(edge, height);
            }
        }
        if end.input.jump {
            airborne_until = end.end_us / 1000 + 900;
        } else if end.input.moving() {
            for (edge, from, to) in crossings(start, end) {
                let mid = (from.end_us + to.end_us) / 2000;
                let i = trace.partition_point(|s| s.ms <= mid);
                if i == 0 || i == trace.len() {
                    continue;
                }
                let (a, b) = (trace[i - 1], trace[i]);
                if a.ms >= begin.max(airborne_until)
                    && b.ms <= end.end_us / 1000
                    && b.ms - a.ms <= 300
                    && moved(a.mask & b.mask, a.signs ^ b.signs)
                {
                    suggest(edge, FLAT);
                }
            }
        }
        start = end;
    }
    // Prefer jumps over common walking samples. Canonical order never exposes
    // the sequence of the inputs. Contradictory observations stay unknown.
    let mut tiles: Vec<_> = edges
        .into_iter()
        .filter_map(|((from, to), height)| {
            Some(Tile {
                from,
                to,
                height: height?,
            })
        })
        .collect();
    tiles.sort_by_key(|t| t.height == FLAT);
    tiles.truncate(MAX_HINTS);
    tiles.sort_unstable_by_key(|t| (t.from, t.to));
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: u64 = 0x0f0f_0f0f_0f0f_0f0f;
    const ALL: u64 = u64::MAX;

    fn view(ms: u32, signs: u64, mask: u64) -> Sample {
        Sample {
            ms,
            signs: signs.into(),
            mask: mask.into(),
        }
    }

    #[test]
    fn jumping_requires_the_same_sites_not_just_equal_change_counts() {
        for (air, land, expected) in [
            (view(150, LEFT, ALL), view(450, LEFT, ALL), Some(JUMP)),
            (view(150, LEFT, ALL), view(450, !LEFT, ALL), None),
            (view(150, LEFT, ALL), view(450, 0, ALL), Some(BLOCKED)),
            (view(150, LEFT, LEFT), view(450, 0, !LEFT), None),
        ] {
            assert_eq!(jump_hint(&[view(0, 0, ALL), air, land], 0, 900), expected);
        }
    }

    #[test]
    fn a_change_cannot_switch_scale_between_takeoff_and_landing() {
        let first = Sample {
            ms: 0,
            signs: 0,
            mask: u128::MAX,
        };
        let air = Sample {
            ms: 150,
            signs: LEFT.into(),
            ..first
        };
        let last = Sample {
            ms: 450,
            signs: air.signs << 64,
            ..first
        };
        assert_eq!(jump_hint(&[first, air, last], 0, 900), None);
        // An occlusion in the middle cannot hide a conflicting landing.
        let air = view(150, LEFT, LEFT);
        let last = view(450, !LEFT, ALL);
        assert_eq!(jump_hint(&[first, air, last], 0, 900), None);
    }

    #[test]
    fn local_changes_and_conflicting_landings_stay_unknown() {
        let start = view(0, 0, ALL);
        let air = view(150, LEFT, ALL);
        let landed = view(450, LEFT, ALL);
        let back = view(600, 0, ALL);
        assert_eq!(jump_hint(&[start, air, landed, back], 0, 900), None);
        assert_eq!(jump_hint(&[start, air, landed, back], 0, 450), Some(JUMP));
        for y in 0..=4 {
            for x in 0..=4 {
                let panel = 0x0f0f_0f0f << (y * 8 + x);
                let change = view(150, panel, ALL);
                for signs in [0, panel] {
                    assert_eq!(
                        jump_hint(&[start, change, view(450, signs, ALL)], 0, 900),
                        None
                    );
                }
            }
        }
    }
}
