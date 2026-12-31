//! Reproducible screen timing experiment. No game capture or OS input.
mod calibration;

use super::{Frame, Sample};

#[derive(Clone, Copy)]
struct Scene {
    seed: i32,
    speed: f64,
    contrast: f64,
}

impl Scene {
    // Evaluate a scrolling texture only where the two probes read it.
    // The same texture can be sampled at arbitrary sub-frame times.
    fn at(self, ms: i32, noise: bool, panel: bool) -> Option<Sample> {
        const W: usize = 160;
        let mut pixels = vec![0; W * W * 3];
        let shift = f64::from(ms) * self.speed / 1000.;
        let phase = f64::from(self.seed) * 11.787;
        for i in 0..64 {
            let (x, y) = ((4 + i % 8 * 3) * W / 32, (5 + i / 8 * 3) * W / 32);
            let second = if (i % 8 + i / 8) % 2 == 0 {
                (x + W / 24, y)
            } else {
                (x, y + W / 24)
            };
            for (k, (x, y)) in [(x, y), second].into_iter().enumerate() {
                let u = x as f64 / 15. - shift;
                let v = y as f64 / 15. + shift * (0.38 + 0.29 * phase.sin());
                let texture = (u * 1.09 + phase).sin() * (v * 1.7 - phase).cos()
                    + 0.54 * ((u + v) * 2.42 + phase).cos()
                    + 0.6 * (u * 3.99 + v * 0.7 - phase * 0.41).sin()
                    + 0.32 * (0.73 * u * v + phase * 0.15).cos();
                let mut value = 128. + self.contrast * texture;
                if noise {
                    let hash = i as i32 * 307 + k as i32 * 677 + ms * 167 + self.seed * 37;
                    value += f64::from(hash % 11 - 5) * 0.7;
                }
                if panel && (2..6).contains(&(i % 8)) && (1..5).contains(&(i / 8)) {
                    value = 255. - value;
                }
                for row in [y, y + 2] {
                    for col in [x, x + 2] {
                        pixels[(row * W + col) * 3..][..3].fill(value as u8);
                    }
                }
            }
        }
        let frame = Frame::new(&pixels, W, W, W * 3, 3, false).unwrap();
        Sample::read(&frame, ms as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trial {
    Aligned,
    Jitter,
    Noise,
    OnTime,
    Panel,
    Different,
}

#[derive(Default)]
struct Counts {
    attempts: usize,
    matched: usize,
    error: f32,
    max: f32,
}

impl Trial {
    fn pairs(self, scene: Scene) -> impl Iterator<Item = Option<(Sample, Sample)>> {
        use Trial::*;
        let live = match self {
            Panel => Scene { speed: 0., ..scene },
            Different => Scene {
                seed: scene.seed + 7,
                ..scene
            },
            _ => scene,
        };
        (5..20).map(move |i| {
            let (offset, span) = if self == Aligned {
                (0, 150)
            } else {
                (
                    (i * 17 + scene.seed * 31) % 141 - 70,
                    150 + (i * 19 + scene.seed * 17) % 101,
                )
            };
            let t = i * 150 + offset;
            let first = live.at(t, self == Noise, false);
            let last = live.at(t + span, self == Noise, self == Panel);
            first.zip(last)
        })
    }

    fn delays(self) -> &'static [i32] {
        if self == Self::OnTime {
            &[0]
        } else {
            &[-240, -125, 125, 240]
        }
    }
}

fn shifted((mut a, mut b): (Sample, Sample), delay: i32) -> (Sample, Sample) {
    a.ms = a.ms.checked_add_signed(delay).unwrap();
    b.ms = b.ms.checked_add_signed(delay).unwrap();
    (a, b)
}

impl Counts {
    fn run(&mut self, scene: Scene, reference: &[Sample], trial: Trial) {
        for pair in trial.pairs(scene) {
            for &delay in trial.delays() {
                self.attempts += 1;
                let Some(pair) = pair else { continue };
                let (a, b) = shifted(pair, delay);
                if let Ok((lag, confidence)) = a.lag(b, reference, 0, 3600) {
                    self.matched += 1;
                    // A different scene has no true lag. Count every match as spurious.
                    if trial == Trial::Different {
                        self.max = self.max.max(lag.abs() * confidence * super::FIXED_GAIN);
                    } else {
                        assert!(lag * delay as f32 > 0.);
                        let error = (lag - delay as f32).abs();
                        self.error += error;
                        self.max = self.max.max(error);
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "synthetic sweep, run with --lib screen_timing_sweep -- --ignored --nocapture"]
fn screen_timing_sweep() {
    use Trial::*;
    let mut trials =
        [Aligned, Jitter, Noise, OnTime, Panel, Different].map(|mode| (mode, Counts::default()));
    for seed in 8..24 {
        for contrast in [8., 19., 35., 53.] {
            for speed in [0.4, 1., 1.8, 2.6, 3.8] {
                let scene = Scene {
                    seed,
                    contrast,
                    speed,
                };
                let reference: Vec<_> = (0..25)
                    .filter_map(|i| scene.at(i * 150, false, false))
                    .collect();
                for (trial, counts) in &mut trials {
                    counts.run(scene, &reference, *trial);
                }
            }
        }
    }
    for (trial, c) in trials {
        print!("{trial:?} {}/{}", c.matched, c.attempts);
        match trial {
            Aligned | Jitter | Noise => {
                assert!(c.matched > 0);
                println!(
                    " mean {:.2} ms, max {:.2} ms",
                    c.error / c.matched as f32,
                    c.max
                );
                assert!(c.max < 75.);
            }
            OnTime | Panel => {
                println!();
                assert_eq!(c.matched, 0);
            }
            Different => println!(" spurious, largest proposed correction {:.2} ms", c.max),
        }
    }
}
