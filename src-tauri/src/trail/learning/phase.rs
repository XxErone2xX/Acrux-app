//! Score two observations of the same time shift. No route or input selection.
use super::{Rejection, MAX_ADJUSTMENT_MS};

pub(super) const MIN_GAP: f32 = 0.09;
pub(super) const MAX_ERROR: f32 = 0.16;
const MAX_WEIGHT: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Model {
    pub(super) half_turn_ms: u16,
    pub(super) weight: f32,
}

// Reproduce with the offline phase_calibration test. Never fit on a device.
pub(super) const MODEL: Model = Model {
    half_turn_ms: 150,
    weight: MAX_WEIGHT,
};

impl Model {
    // Power of two equal phasors, (1 + cos(angle)) / 2. Interpolate 16
    // intervals in a half turn, without platform-specific trig or wraparound.
    fn agreement(self, difference_ms: f32) -> f32 {
        const POWER: [u16; 17] = [
            1000, 990, 962, 916, 854, 778, 691, 598, 500, 402, 309, 222, 146, 84, 38, 10, 0,
        ];
        if difference_ms >= f32::from(self.half_turn_ms) {
            return 0.;
        }
        // Small timing residuals are common even after interpolation. Use
        // normalized squared error as the fraction of a half turn.
        let residual = difference_ms / f32::from(self.half_turn_ms);
        let x = 16. * residual * residual;
        let i = (x as usize).min(15);
        let left = f32::from(POWER[i]);
        (left + (f32::from(POWER[i + 1]) - left) * (x - i as f32)) / 1000.
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Evidence {
    pub(super) a: f32,
    pub(super) b: f32,
    pub(super) best: f32,
    pub(super) gap: f32,
    pub(super) refined: bool,
}

impl Evidence {
    pub(super) fn plausible(best: f32, gap: f32) -> bool {
        gap >= MIN_GAP || (best < MIN_GAP && gap * (1. + MAX_WEIGHT) >= MIN_GAP)
    }

    // Compare refined lags, not capture intervals. Only a strong match with
    // both times resolved and a clear lead/lag can gain extra separation.
    pub(super) fn estimate(self, model: Model) -> Result<(f32, f32), Rejection> {
        let power = model.agreement((self.a - self.b).abs());
        self.weighted(power, model.weight)
    }

    #[cfg(test)]
    pub(super) fn without_phase(self) -> Result<(f32, f32), Rejection> {
        self.weighted(1., MODEL.weight)
    }

    fn weighted(self, power: f32, weight: f32) -> Result<(f32, f32), Rejection> {
        if power == 0. {
            return Err(Rejection::Inconsistent);
        }
        let clear_shift = self.a.abs().min(self.b.abs()) >= MAX_ADJUSTMENT_MS as f32;
        let support = if self.refined && clear_shift {
            (1. - self.best / MIN_GAP).max(0.) * power * weight
        } else {
            0.
        };
        if self.gap * (1. + support) < MIN_GAP {
            return Err(Rejection::Ambiguous);
        }
        // Support can qualify a borderline pair, never inflate the size of
        // an existing correction. Keep both original visual confidence caps.
        let quality = 1. - self.best / MAX_ERROR;
        let confidence = power.sqrt() * (self.gap * 3.).min(quality);
        if (confidence * 1000.).round() < 1. {
            return Err(Rejection::WeakMatch);
        }
        Ok(((self.a + self.b) / 2., confidence))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_falls_to_zero_once_and_never_wraps() {
        let width = f32::from(MODEL.half_turn_ms);
        assert_eq!(MODEL.agreement(0.), 1.);
        assert_eq!(MODEL.agreement(width / 2.), 0.854);
        assert_eq!(MODEL.agreement(width), 0.);
        assert_eq!(MODEL.agreement(2. * width), 0.);
        let mut previous = 1.;
        for step in 0..=1000 {
            let x = step as f32 / 1000.;
            let power = MODEL.agreement(x * width);
            assert!((0.0..=previous).contains(&power));
            let exact = (1. + (x * x * std::f32::consts::PI).cos()) / 2.;
            assert!((power - exact).abs() < 0.003);
            previous = power;
        }
    }

    #[test]
    fn agreement_has_no_direction_and_cannot_inflate_an_existing_change() {
        let e = Evidence {
            a: 150.,
            b: 150.,
            best: 0.03,
            gap: 0.18,
            refined: true,
        };
        let (_, aligned) = e.estimate(MODEL).unwrap();
        assert_eq!(aligned, e.gap * 3.);
        let (lag, confidence) = Evidence { b: 225., ..e }.estimate(MODEL).unwrap();
        assert_eq!(lag, 187.5);
        assert!(confidence > 0. && confidence < aligned);
        assert_eq!(
            Evidence {
                a: -225.,
                b: -150.,
                ..e
            }
            .estimate(MODEL),
            Ok((-lag, confidence))
        );
        assert_eq!(
            Evidence { b: 300., ..e }.estimate(MODEL),
            Err(Rejection::Inconsistent)
        );
    }

    #[test]
    fn timing_alone_cannot_support_weak_unresolved_or_small_shifts() {
        let e = Evidence {
            a: 150.,
            b: 150.,
            best: 0.,
            gap: 0.08,
            refined: true,
        };
        assert!(e.estimate(MODEL).is_ok());
        for rejected in [
            Evidence { gap: 0.059, ..e },
            Evidence { best: MIN_GAP, ..e },
            Evidence {
                refined: false,
                ..e
            },
            Evidence {
                a: 99.,
                b: 99.,
                ..e
            },
        ] {
            assert_eq!(rejected.estimate(MODEL), Err(Rejection::Ambiguous));
        }
    }
}
