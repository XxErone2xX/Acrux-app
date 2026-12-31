//! Sparse, ordered screen evidence shared by timing and terrain review.
use super::phase::{Evidence, MAX_ERROR, MIN_GAP, MODEL};
use super::{Frame, Rejection, MIN_INTERVAL_MS};
use serde::{Deserialize, Serialize};

pub(super) const MIN_SHARED: u32 = 20;
const SEARCH_MS: u32 = 680;

// Intersect masks and compare signs *before* folding the two scales.
// A site gets one vote even when it has two strong comparisons.
pub(super) fn sites(bits: u128) -> u64 {
    bits as u64 | (bits >> 64) as u64
}

fn neighbor(i: usize) -> usize {
    let (x, y) = (i % 8, i / 8);
    if (x + y) % 2 == 0 {
        if y < 7 {
            i + 8
        } else {
            i - 8
        }
    } else if x < 7 {
        i + 1
    } else {
        i - 1
    }
}

// A 4x4 panel can change every comparison touching it, even those starting
// outside it. An edge can be explained by either endpoint. Track the nearest
// possible extremes along each axis; we need a gap of at least four cells.
pub(super) fn dispersed(mut changes: u128) -> bool {
    let (mut left, mut right, mut top, mut bottom) = (7, 0, 7, 0);
    while changes != 0 {
        let bit = changes.trailing_zeros() as usize;
        changes &= changes - 1;
        let a = bit % 64;
        let b = if bit < 64 { a } else { neighbor(a) };
        left = left.min((a % 8).max(b % 8));
        right = right.max((a % 8).min(b % 8));
        top = top.min((a / 8).max(b / 8));
        bottom = bottom.max((a / 8).min(b / 8));
        if right >= left + 4 || bottom >= top + 4 {
            return true;
        }
    }
    false
}

// Only the signs and validity of relative luminance comparisons survive.
// The low half preserves existing traces. The high half compares adjacent
// sites on the perpendicular axis using the same pixels.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) struct Sample {
    pub(super) ms: u32,
    pub(super) signs: u128,
    pub(super) mask: u128,
}
impl Sample {
    pub(super) fn read(frame: &Frame<'_>, ms: u32) -> Option<Self> {
        if frame.width < 128 || frame.height < 128 {
            return None;
        }
        let mut s = Self {
            ms,
            signs: 0,
            mask: 0,
        };
        let brightness = |x: usize, y: usize| {
            let mut sum = 0;
            for dx in [0, 2] {
                for dy in [0, 2] {
                    let [r, g, b] = frame.pixel(x + dx, y + dy);
                    sum += i32::from(r) + 2 * i32::from(g) + i32::from(b);
                }
            }
            sum / 16
        };
        let mut sums = [0; 64];
        for (i, sum) in sums.iter_mut().enumerate() {
            let x = (4 + (i % 8) * 3) * frame.width / 32;
            let y = (5 + (i / 8) * 3) * frame.height / 32;
            let (dx, dy) = if (i % 8 + i / 8) % 2 == 0 {
                (frame.width / 24, 0)
            } else {
                (0, frame.height / 24)
            };
            let a = brightness(x, y);
            let b = brightness(x + dx, y + dy);
            *sum = a + b;
            s.contrast(i, b - a, 9);
        }
        for (i, &sum) in sums.iter().enumerate() {
            // Both sums contain two probes. Keep the same minimum contrast.
            s.contrast(i + 64, sums[neighbor(i)] - sum, 18);
        }
        (sites(s.mask).count_ones() >= 22).then_some(s)
    }

    fn contrast(&mut self, index: usize, difference: i32, minimum: i32) {
        if difference.abs() >= minimum {
            self.mask |= 1 << index;
            if difference > 0 {
                self.signs |= 1 << index;
            }
        }
    }

    // A comparison present in only one image is unknown. Give it half
    // the cost of a contradiction so lost contrast cannot improve a match.
    fn cost(self, other: Self) -> f32 {
        let shared = self.mask & other.mask;
        let different = ((self.signs ^ other.signs) & shared).count_ones();
        let missing = (self.mask ^ other.mask).count_ones();
        (2 * different + missing) as f32 / (2 * (shared.count_ones() + missing)) as f32
    }

    // Compare both images and the ordered transition. Count a mismatch at
    // either end of the transition only once per site.
    fn distance(self, last: Self, a: Self, b: Self) -> Option<(f32, u128)> {
        let common = self.mask & a.mask & last.mask & b.mask;
        let n = sites(common).count_ones();
        if n < MIN_SHARED {
            return None;
        }
        let errors = (self.signs ^ a.signs) | (last.signs ^ b.signs);
        let score = self
            .cost(a)
            .max(last.cost(b))
            .max(sites(errors & common).count_ones() as f32 / n as f32);
        let changes = (self.signs ^ last.signs) & common & !errors;
        Some((score, changes))
    }

    // Refine a unique match between capture times. Compare progress toward
    // the two neighbors; symmetric differences cancel. Never extrapolate
    // past a midpoint or interpolate across a gap or an ambiguous neighbor.
    fn offset(self, window: &[Self], index: usize) -> Option<f32> {
        let center = window[index];
        let error = self.cost(center);
        if error == 0.0 {
            return Some(0.0);
        }
        let toward = |other: Self| {
            let dt = center.ms.abs_diff(other.ms);
            if dt > MIN_INTERVAL_MS * 2
                || sites(self.mask & center.mask & other.mask).count_ones() < MIN_SHARED
            {
                return None;
            }
            let span = center.cost(other);
            if span < MIN_GAP {
                return None;
            }
            // For a view a fraction f along this transition the distances
            // to its ends are f * span and (1 - f) * span.
            let fraction = (error + span - self.cost(other)) / (2.0 * span);
            Some(fraction.clamp(0.0, 0.5) * dt as f32)
        };
        let prev = *window.get(index.checked_sub(1)?)?;
        let next = *window.get(index + 1)?;
        Some(toward(next)? - toward(prev)?)
    }

    pub(super) fn lag(
        self,
        last: Self,
        reference: &[Self],
        begin: u32,
        end: u32,
    ) -> Result<(f32, f32), Rejection> {
        self.evidence(last, reference, begin, end)?.estimate(MODEL)
    }

    // Allow a missed capture when the elapsed times still agree.
    fn compare_pairs(
        self,
        last: Self,
        window: &[Self],
        span: u32,
        mut visit: impl FnMut(usize, usize, f32, u128),
    ) {
        for (i, &a) in window.iter().enumerate() {
            if a.ms > self.ms + SEARCH_MS {
                break;
            }
            for (j, &b) in window.iter().enumerate().skip(i + 1) {
                let dt = b.ms - a.ms;
                if dt > span + MIN_INTERVAL_MS {
                    break;
                }
                if b.ms.abs_diff(last.ms) > SEARCH_MS || dt.abs_diff(span) > MIN_INTERVAL_MS {
                    continue;
                }
                let Some((score, changes)) = self.distance(last, a, b) else {
                    continue;
                };
                visit(i, j, score, changes);
            }
        }
    }

    pub(super) fn evidence(
        mut self,
        mut last: Self,
        reference: &[Self],
        begin: u32,
        end: u32,
    ) -> Result<Evidence, Rejection> {
        let span = last.ms.checked_sub(self.ms).ok_or(Rejection::Stale)?;
        let start =
            reference.partition_point(|s| s.ms < begin.max(self.ms.saturating_sub(SEARCH_MS)));
        let window = &reference[start..];
        let limit = window.partition_point(|s| s.ms <= end.min(last.ms + SEARCH_MS));
        let window = &window[..limit];
        // Early reference files have only the local scale.
        if window.iter().all(|s| s.mask >> 64 == 0) {
            self.mask &= u64::MAX as u128;
            last.mask &= u64::MAX as u128;
        }
        let mut best = 1.0_f32;
        let mut runner_up = 1.0_f32;
        let mut winner = None;
        let mut compared = 0;
        self.compare_pairs(last, window, span, |i, j, score, changes| {
            compared += 1;
            if score < best {
                runner_up = best;
                best = score;
                winner = Some((i, j, changes));
            } else {
                runner_up = runner_up.min(score);
            }
        });
        let (i, j, changes) = winner.ok_or(Rejection::NeedPairs)?;
        let gap = runner_up - best;
        let a = self.ms as f32 - window[i].ms as f32;
        let b = last.ms as f32 - window[j].ms as f32;
        if compared < 3 {
            return Err(Rejection::NeedPairs);
        }
        if best >= MAX_ERROR {
            return Err(Rejection::WeakMatch);
        }
        // Even perfectly aligned timing cannot rescue a visual tie.
        if !Evidence::plausible(best, gap) {
            return Err(Rejection::Ambiguous);
        }
        // Support is only for uncertainty about one endpoint. Two separate
        // occurrences of a similar transition can both look perfectly timed.
        if gap < MIN_GAP {
            let mut repeated = false;
            self.compare_pairs(last, window, span, |p, q, error, _| {
                repeated |= p != i && q != j && error - best < MIN_GAP;
            });
            if repeated {
                return Err(Rejection::Ambiguous);
            }
        }
        if !dispersed(changes) {
            return Err(Rejection::LocalChange);
        }
        if a.abs().min(b.abs()) < 65. {
            return Err(Rejection::BelowThreshold);
        }
        if a.signum() != b.signum() {
            return Err(Rejection::Inconsistent);
        }
        let direction = a.signum();
        let first = self.offset(window, i);
        let second = last.offset(window, j);
        let a = a - first.unwrap_or_default();
        let b = b - second.unwrap_or_default();
        if a.abs().min(b.abs()) < 65. {
            return Err(Rejection::BelowThreshold);
        }
        if (direction * a).min(direction * b) < 65.
            || a.abs().max(b.abs()) > SEARCH_MS as f32
            || (a - b).abs() > MIN_INTERVAL_MS as f32
            || b - a >= span as f32
        {
            return Err(Rejection::Inconsistent);
        }
        Ok(Evidence {
            a,
            b,
            best,
            gap,
            refined: first.is_some() && second.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: u128 = u64::MAX as u128;
    const LEFT: u128 = 0x0f0f_0f0f_0f0f_0f0f;
    const STRIPES: u128 = 0xaaaa_aaaa_aaaa_aaaa;

    fn sample(ms: u32, signs: u128) -> Sample {
        Sample {
            ms,
            signs,
            mask: ALL,
        }
    }

    #[test]
    fn a_panel_can_also_change_the_comparisons_pointing_into_it() {
        for y in 0..=4 {
            for x in 0..=4 {
                let inside = 0x0f0f_0f0fu128 << (8 * y + x);
                let mut changes = inside;
                for i in 0..64 {
                    if inside & ((1 << i) | (1 << neighbor(i))) != 0 {
                        changes |= 1 << (i + 64);
                    }
                }
                assert!(!dispersed(changes));
            }
        }
        assert!(dispersed(1 | (1 << 4)));
        assert!(dispersed((1 << 64) | (1 << 127)));
    }

    #[test]
    fn flat_patches_reveal_a_pattern_only_between_neighbors() {
        // Both probes in each cell are identical, including on edge cells.
        let mut pixels = vec![0u8; 320 * 320 * 3];
        for y in 0..320 {
            for x in 0..320 {
                let cell = ((x + 20) / 30 + (y + 10) / 30) % 2;
                pixels[(y * 320 + x) * 3..][..3].fill((cell * 9) as u8);
            }
        }
        let frame = Frame::new(&pixels, 320, 320, 960, 3, false).unwrap();
        let v = Sample::read(&frame, 150).unwrap();
        assert_eq!(v.mask, ALL << 64);
        assert_eq!(v.signs.count_ones(), 32);
        assert_eq!(sites(v.mask | ALL), u64::MAX);
        let restored: Sample = serde_json::from_slice(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!((restored.signs, restored.mask), (v.signs, v.mask));
    }

    #[test]
    fn a_unique_ordered_pair_disambiguates_repeated_individual_views() {
        let mut reference: Vec<_> = [ALL, LEFT, STRIPES, 0, LEFT, STRIPES, 0, ALL]
            .into_iter()
            .enumerate()
            .map(|(i, v)| sample(i as u32 * 150, v))
            .collect();
        for (ms, lag) in [(600, 150.), (300, -150.)] {
            let a = sample(ms, 0);
            let b = sample(ms + 150, LEFT);
            assert_eq!(a.lag(b, &reference, 0, 1200), Ok((lag, 1.)));
        }
        reference[7].signs = LEFT;
        let a = sample(600, 0);
        let b = sample(750, LEFT);
        assert!(a.lag(b, &reference, 0, 1200).is_err());
        // A repeat outside the walking leg does not create ambiguity.
        assert_eq!(a.lag(b, &reference, 0, 850), Ok((150., 1.)));
    }

    #[test]
    fn a_distant_runner_up_cannot_give_a_weak_match_full_confidence() {
        let reference = [
            sample(0, 0),
            sample(150, LEFT),
            sample(300, STRIPES),
            sample(450, ALL),
            sample(600, !STRIPES & ALL),
        ];
        // Ten of 64 sites disagree even at the best match.
        let a = sample(150, 0x3ff);
        let b = sample(300, LEFT ^ 0x3ff);
        let (_, confidence) = a.lag(b, &reference, 0, 600).unwrap();
        assert!((0.0..0.03).contains(&confidence));
    }

    #[test]
    fn timing_can_resolve_one_endpoint_but_not_a_second_occurrence() {
        let a = sample(300, 0);
        let b = sample(450, LEFT);
        // Five mismatches at 64 sites. The alternate end shares the start.
        let mut reference = [ALL, 0, LEFT, LEFT ^ 31, STRIPES, ALL]
            .into_iter()
            .enumerate()
            .map(|(i, signs)| sample(i as u32 * 150, signs))
            .collect::<Vec<_>>();
        assert_eq!(a.lag(b, &reference, 0, 750), Ok((150., 3. * 5. / 64.)));
        // A second, disjoint occurrence would imply a lag of the opposite sign.
        reference[3].signs = 0;
        reference[4].signs = LEFT ^ 31;
        assert_eq!(a.lag(b, &reference, 0, 750), Err(Rejection::Ambiguous));
    }

    #[test]
    fn partial_contrast_is_not_a_perfect_match_and_old_references_remain_usable() {
        let reference = [ALL, 0, LEFT, STRIPES, ALL]
            .into_iter()
            .enumerate()
            .map(|(i, v)| sample(i as u32 * 150, v))
            .collect::<Vec<_>>();
        let mut a = sample(300, 0);
        let mut b = sample(450, LEFT);
        a.mask = LEFT;
        b.mask = LEFT;
        assert_eq!(a.cost(reference[1]), 0.25);
        assert!(a.lag(b, &reference, 0, 600).is_err());
        // Current captures can have an additional entire scale of contrast.
        a.mask = u128::MAX;
        b.mask = u128::MAX;
        b.signs |= ALL << 64;
        assert_eq!(a.lag(b, &reference, 0, 600), Ok((150., 1.)));
    }

    #[test]
    fn interpolation_needs_both_neighbors_and_stays_between_midpoints() {
        let mut window = [sample(0, ALL ^ LEFT), sample(200, 0), sample(400, LEFT)];
        // One quarter of the 32 changes toward the next view has happened.
        let live = sample(350, 0x0f0f);
        assert_eq!(live.offset(&window, 1), Some(50.));
        assert_eq!(sample(350, LEFT).offset(&window, 1), Some(100.));
        assert_eq!(sample(350, 0xf0f0).offset(&window, 1), Some(-50.));
        assert_eq!(live.offset(&window, 0), None);
        window[0].signs = 0;
        assert_eq!(live.offset(&window, 1), None);
        window[0].signs = ALL ^ LEFT;
        window[2].ms = 501;
        assert_eq!(live.offset(&window, 1), None);
    }

    #[test]
    fn timing_does_not_join_disjoint_patches_or_different_scales() {
        let mut a = sample(300, 0);
        let mut b = sample(450, LEFT);
        let reference = [
            sample(0, ALL),
            sample(150, 0),
            sample(300, LEFT),
            sample(450, STRIPES),
            sample(600, ALL),
        ];
        assert!(a.lag(b, &reference, 0, 600).is_ok());
        a.mask = LEFT;
        b.mask = ALL ^ LEFT;
        assert!(a.lag(b, &reference, 0, 600).is_err());
        a.mask = ALL;
        b.mask = ALL << 64;
        b.signs <<= 64;
        let both = reference.map(|s| Sample {
            mask: u128::MAX,
            signs: s.signs | s.signs << 64,
            ..s
        });
        assert!(a.lag(b, &both, 0, 600).is_err());
        // Two scales over 19 sites are still only 19 sites.
        a.mask = 0x7ffff | 0x7ffff << 64;
        b.mask = a.mask;
        b.signs |= LEFT;
        assert!(a.lag(b, &both, 0, 600).is_err());
    }
}
