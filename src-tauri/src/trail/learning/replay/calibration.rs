//! Offline calibration and held-out replay. Built only by cargo test.
use super::super::phase::{Evidence, Model, MAX_ERROR, MIN_GAP, MODEL};
use super::super::{FIXED_GAIN, MAX_ADJUSTMENT_MS};
use super::{shifted, Scene, Trial};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default)]
struct Score {
    correct: usize,
    inaccurate: usize,
    absolute_ms: f64,
    spurious: usize,
    peak_ms: f32,
    improvement: f64,
    near: usize,
}

// The visual winner and the two refined lags are identical to #120. Restore
// its original margin and quality limits for the paired comparison.
fn fixed(e: Evidence) -> Option<(f32, f32)> {
    let confidence = (e.gap * 3.).min(1. - e.best / MAX_ERROR);
    (e.gap >= MIN_GAP && (confidence * 1000.).round() > 0.)
        .then_some(((e.a + e.b) / 2., confidence))
}

impl Score {
    fn record(&mut self, trial: Trial, delay: i32, (lag, confidence): (f32, f32)) {
        use Trial::*;
        let limit = MAX_ADJUSTMENT_MS as f32;
        let change = (lag * FIXED_GAIN * confidence).clamp(-limit, limit);
        let target = match trial {
            Aligned | Jitter | Noise => (delay as f32 * FIXED_GAIN).clamp(-limit, limit),
            _ => 0.,
        };
        // Reduction of squared error vs making no change. Rejections and
        // missing frames contribute zero. Controls have a target of zero.
        self.improvement += f64::from(target).powi(2) - f64::from(target - change).powi(2);
        match trial {
            Aligned | Jitter | Noise => {
                let error = (lag - delay as f32).abs();
                if lag * delay as f32 <= 0. || error >= 65. {
                    self.inaccurate += 1;
                } else {
                    self.correct += 1;
                    self.absolute_ms += f64::from(error);
                }
            }
            OnTime if delay != 0 => self.near += 1,
            OnTime | Panel => panic!("stationary control triggered a change"),
            Different => {
                self.spurious += 1;
                self.peak_ms = self.peak_ms.max(change.abs());
            }
        }
    }

    fn retains(self, old: Self) -> bool {
        self.correct >= old.correct
            && self.inaccurate <= old.inaccurate
            && self.spurious <= old.spurious
            && self.peak_ms <= old.peak_ms
            && self.near <= old.near
    }
}

// Each texture is used for training OR validation, never both. Reuse the
// exact same measured evidence for every model, including the baseline.
fn compare(seeds: Range<i32>, models: &[Model]) -> Vec<[Score; 3]> {
    use Trial::*;
    let mut stats = vec![[Score::default(); 3]; models.len() + 2];
    for seed in seeds {
        for contrast in [8., 19., 35., 53.] {
            for speed in [0.4, 1., 1.8, 2.6, 3.8] {
                let scene = Scene {
                    seed,
                    contrast,
                    speed,
                };
                let references = [0, 1, 2].map(|cadence| {
                    let mut ms = 0;
                    let mut samples = vec![];
                    for k in 0..25 {
                        if ms > 3600 {
                            break;
                        }
                        samples.extend(scene.at(ms, false, false));
                        ms += 150
                            + match cadence {
                                0 => 0,
                                1 => (seed * 13 + k * 29) % 61,
                                _ => (seed * 31 + k * 57) % 151,
                            };
                    }
                    samples
                });
                for trial in [Aligned, Jitter, Noise, OnTime, Panel, Different] {
                    let delays = if trial == OnTime {
                        &[0, -15, 15, -30, 30, -60, 60][..]
                    } else {
                        trial.delays()
                    };
                    for pair in trial.pairs(scene).flatten() {
                        for &delay in delays {
                            let (a, b) = shifted(pair, delay);
                            for (k, reference) in references.iter().enumerate() {
                                let Ok(e) = a.evidence(b, reference, 0, 3600) else {
                                    continue;
                                };
                                if let Some(prediction) = fixed(e) {
                                    stats[0][k].record(trial, delay, prediction);
                                }
                                for (scores, &model) in stats[1..].iter_mut().zip(models) {
                                    if let Ok(prediction) = e.estimate(model) {
                                        scores[k].record(trial, delay, prediction);
                                    }
                                }
                                // Same visual rules with the temporal disagreement removed.
                                if let Ok(prediction) = e.without_phase() {
                                    stats[models.len() + 1][k].record(trial, delay, prediction);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    stats
}

#[test]
#[ignore = "fit on known shifts and verify on disjoint textures"]
fn phase_calibration() {
    let grid: Vec<_> = (60..=150)
        .step_by(15)
        .flat_map(|half_turn_ms| {
            (1..=4).map(move |eighths| Model {
                half_turn_ms,
                weight: eighths as f32 / 8.,
            })
        })
        .collect();
    let folds = [112, 128, 144, 160].map(|start| compare(start..start + 16, &grid));
    let retains = |scores: &[Score; 3], old: &[Score; 3]| {
        scores.iter().zip(old).all(|(&s, &base)| s.retains(base))
    };
    // Retain coverage and error limits in every block and cadence. Among
    // these models, prefer the closest approach to the bounded target.
    let benefit = |i: usize| {
        folds
            .iter()
            .flat_map(|fold| &fold[i])
            .map(|s| s.improvement)
            .sum::<f64>()
    };
    let (i, chosen) = grid
        .iter()
        .enumerate()
        .filter(|(i, _)| folds.iter().all(|fold| retains(&fold[i + 1], &fold[0])))
        .min_by(|(a, _), (b, _)| benefit(b + 1).total_cmp(&benefit(a + 1)))
        .expect("no candidate retained the baseline");
    println!(
        "fit {chosen:?} benefit {} -> {}",
        benefit(0),
        benefit(i + 1)
    );
    assert_eq!(*chosen, MODEL);
    let validation = compare(4096..4160, &[MODEL]);
    println!(
        "held-out #120 {:?}\nphase {:?}\nno phase {:?}",
        validation[0], validation[1], validation[2]
    );
    assert!(retains(&validation[1], &validation[0]));
    let total = |i: usize| validation[i].iter().map(|s| s.improvement).sum::<f64>();
    assert!(total(1) >= total(0));
}
