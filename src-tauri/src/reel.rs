//! Mobile touch prediction uses observations in fractions of the reel bar width.
use std::collections::VecDeque;

// All devices use the same control parameters. Only current-frame motion
// and pending touches are tracked, and each reel starts with an empty pilot.
const FALL: f64 = 0.29;
const JUMP: f64 = 0.087;
const DELAY: f64 = 0.15;

#[derive(Clone, Copy, PartialEq)]
enum Feedback {
    Pending,
    Seen,
    Lost,
}

// Difference between two adjacent readings, in fractions of the bar.
// A missing frame or a stale transition must not change the next reel.
#[derive(Clone, Copy)]
struct Motion {
    at: f64,
    dt: f64,
    change: f64,
}

impl Motion {
    fn recent(self, now: f64) -> bool {
        (0.0..0.65).contains(&(now - self.at))
    }
}

#[derive(Default)]
pub(crate) struct Pilot {
    pub(crate) moved: bool,
    touches: VecDeque<(f64, Feedback)>,
    first: Option<(f64, f64)>,
    last: Option<(f64, f64)>,
    live: bool,
    suspect: Option<(f64, f64)>,
    descent: Option<Motion>,
    response: Option<(Motion, f64)>,
    drift: f64,
    zone: Option<(f64, f64)>,
    slot: u8,
    slot_started: Option<f64>,
    slot_sent: u8,
    slot_seen: bool,
    switches: u8,
}

impl Pilot {
    // Project the current movement from recent visual transitions. No fit,
    // moving model coefficients, or saved device calibration.
    fn projection(&self, at: f64) -> (f64, f64, f64) {
        let fall = self
            .descent
            .filter(|m| m.recent(at))
            .map_or(FALL, |m| -m.change / m.dt);
        let Some((m, sent)) = self.response.filter(|(m, _)| m.recent(at)) else {
            return (fall, JUMP, DELAY);
        };
        let rise = (m.change + fall * m.dt).clamp(0.05, 0.125);
        let lag = (m.at - m.dt * 0.5 - sent).clamp(0.05, 0.27);
        (fall, rise, lag)
    }

    pub(crate) fn click(
        &mut self,
        at: f64,
        marker: f64,
        (left, right): (f64, f64),
        min_gap: f64,
        lead: f64,
        deadband: f64,
    ) -> bool {
        // Reject isolated glare before deciding that Ready ended or using
        // the displacement as tap feedback. A second nearby frame can
        // establish a new position after a real jump or a capture gap.
        if let Some((time, prior)) = self.last.or(self.first) {
            let dt = at - time;
            if dt <= 0. {
                return false;
            }
            let delta = marker - prior;
            let unexpected = if self.live {
                delta < -(0.05 + dt * 0.9) || delta > 0.15
            } else {
                delta.abs() > 0.15
            };
            if unexpected && (!self.live || dt < 0.25) {
                if !self
                    .suspect
                    .is_some_and(|(t, x)| at > t && at - t < 0.3 && (marker - x).abs() < 0.1)
                {
                    self.suspect = Some((at, marker));
                    return false;
                }
                if !self.live {
                    self.first = self.suspect;
                }
                self.last = None;
            }
        }
        self.suspect = None;
        let (first_at, first_marker) = *self.first.get_or_insert((at, marker));
        self.moved |= (marker - first_marker).abs() >= 0.012;
        self.live |= self.moved || at - first_at >= 2.5;
        if !self.live {
            return false;
        }

        while self.touches.front().is_some_and(|tap| at - tap.0 > 0.65) {
            self.touches.pop_front();
        }
        for (time, state) in &mut self.touches {
            if *state == Feedback::Pending && at - *time > DELAY + 0.2 {
                *state = Feedback::Lost;
            }
        }
        if let Some((time, previous)) = self.last.filter(|(time, _)| at > *time) {
            let dt = at - time;
            let change = marker - previous;
            let motion = Motion { at, dt, change };
            if (0.01..0.18).contains(&dt)
                && marker > 0.01
                && previous < 0.99
                && (0.10..=0.50).contains(&(-change / dt))
            {
                self.descent = Some(motion);
            }
            if change > JUMP * 0.35
                || (dt <= 0.25 && change > 0. && change + FALL * dt >= JUMP * 0.60)
            {
                let expected = ((change + FALL * dt) / JUMP).round().clamp(1., 10.) as usize;
                // Consume outstanding taps in the order they were issued.
                // Matching against the default delay can skip a slow tap.
                for _ in 0..expected {
                    let Some(tap) = self
                        .touches
                        .iter_mut()
                        .find(|tap| tap.1 == Feedback::Pending && at - tap.0 >= 0.015)
                    else {
                        break;
                    };
                    tap.1 = Feedback::Seen;
                    if expected == 1 && marker > 0.01 && marker < 0.99 && dt < 0.17 {
                        self.response = Some((motion, tap.0));
                    }
                    if self.slot_started.is_some_and(|start| tap.0 >= start) {
                        self.slot_seen = true;
                    }
                }
            }
        }
        self.last = Some((at, marker));

        let center = (left + right) / 2.;
        // Estimate the zone speed in bar widths per second. The same motion
        // should not become more sluggish just because frames arrive slowly.
        let refresh = self.zone.map_or(0., |(t, _)| (at - t).clamp(0., 0.1));
        if let Some((time, previous)) = self.zone.filter(|(time, _)| at > *time && at - time < 0.3)
        {
            let elapsed = at - time;
            let speed = ((center - previous) / elapsed).clamp(-0.6, 0.6);
            let blend = elapsed / (0.05 + elapsed);
            self.drift += blend * (speed - self.drift);
        }
        self.zone = Some((at, center));
        let (fall, jump, delay) = self.projection(at);
        let pending = self
            .touches
            .iter()
            .filter(|&&(time, state)| state == Feedback::Pending && at - time < delay + 0.06)
            .count() as f64;
        // A crossing can happen halfway between two observations. A tap
        // always moves right, so don't add one past the target's far edge.
        let horizon = (delay + lead + refresh * 0.5).min(0.6);
        let predicted = (marker - fall * horizon + jump * pending).max(0.);
        let target = center + self.drift * horizon.min(0.3) - jump / 2. - deadband;
        if marker > right
            || predicted >= target
            || self
                .touches
                .back()
                .is_some_and(|tap| at - tap.0 < min_gap.max(0.07))
        {
            return false;
        }
        if !self.slot_seen
            && self.slot_sent >= 6
            && self.switches < 2
            && self.slot_started.is_some_and(|start| at - start >= 1.)
        {
            self.slot = (self.slot + 1) % 3;
            self.switches += 1;
            self.slot_started = None;
            self.slot_sent = 0;
        }
        self.slot_started.get_or_insert(at);
        self.slot_sent = self.slot_sent.saturating_add(1);
        self.touches.push_back((at, Feedback::Pending));
        true
    }

    #[cfg(target_os = "android")]
    pub(crate) fn marker(&self) -> Option<f64> {
        self.last.map(|(_, marker)| marker)
    }

    pub(crate) fn tap_slot(&self) -> u8 {
        self.slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_projection_expires_without_changing_defaults() {
        let mut p = Pilot::default();
        let zone = (0.44, 0.60);
        p.click(0., 0.5, zone, 0.05, 0., 0.);
        assert!(p.click(0.1, 0.44, zone, 0.05, 0., 0.));
        p.click(0.15, 0.43, zone, 0.05, 0., 0.);
        p.click(0.20, 0.50, zone, 0.05, 0., 0.);
        let (fall, rise, delay) = p.projection(0.2);
        assert!((fall - 0.20).abs() < 1e-9);
        assert!((rise - 0.08).abs() < 1e-9);
        assert!((delay - 0.075).abs() < 1e-9);
        assert_eq!(p.projection(0.86), (FALL, JUMP, DELAY));
        assert_eq!(Pilot::default().projection(0.21), (FALL, JUMP, DELAY));
    }

    #[test]
    fn waits_for_ready_and_accounts_for_an_unseen_touch() {
        let mut pilot = Pilot::default();
        let zone = (0.4, 0.6);
        assert!(!pilot.click(1., 0.32, zone, 0.045, 0., 0.));
        assert!(!pilot.click(2., 0.32, zone, 0.045, 0., 0.));
        assert!(pilot.click(2.1, 0.44, zone, 0.045, 0., 0.));
        assert!(!pilot.click(2.18, 0.43, zone, 0.045, 0., 0.));
        assert!(pilot.moved);
    }

    #[test]
    fn a_glint_during_ready_cannot_start_the_reel_or_poison_the_first_sample() {
        for first in [0.21, 0.5] {
            let mut pilot = Pilot::default();
            for (i, marker) in [first, 0.5, 0.5, 0., 0.5, 0.97, 0.5]
                .into_iter()
                .enumerate()
            {
                assert!(!pilot.click(i as f64 * 0.05, marker, (0.42, 0.58), 0.05, 0., 0.));
            }
            assert!(!pilot.moved && pilot.touches.is_empty());
            assert!(pilot.click(0.4, 0.45, (0.48, 0.64), 0.05, 0., 0.));
        }
    }

    #[test]
    fn one_bad_read_never_queues_a_touch_but_two_can_reacquire_the_marker() {
        let mut pilot = Pilot::default();
        for (i, marker) in [0.5, 0.47, 0.45, 0.05, 0.43, 0.04].into_iter().enumerate() {
            assert!(!pilot.click(i as f64 * 0.05, marker, (0.26, 0.42), 0.05, 0., 0.));
        }
        assert!(pilot.click(0.30, 0.03, (0.26, 0.42), 0.05, 0., 0.));
        assert_eq!(pilot.touches.len(), 1);
    }

    #[test]
    fn extra_lead_or_a_delayed_frame_cannot_push_past_the_right_edge() {
        let mut pilot = Pilot::default();
        for (i, marker) in [0.55, 0.53, 0.52, 0.51].into_iter().enumerate() {
            assert!(!pilot.click(i as f64 * 0.075, marker, (0.33, 0.50), 0.05, 0.5, -0.06));
        }
        assert!(pilot.moved && pilot.touches.is_empty());
    }

    #[test]
    fn slow_frame_includes_both_tap_response_and_fall() {
        let mut pilot = Pilot::default();
        let zone = (0.44, 0.60);
        assert!(!pilot.click(0., 0.5, zone, 0.05, 0., 0.));
        assert!(pilot.click(0.1, 0.44, zone, 0.05, 0., 0.));
        // +0.025 on screen plus 0.058 of fall is one jump, already applied.
        pilot.click(0.3, 0.465, zone, 0.05, 0., 0.);
        assert!(pilot.touches[0].1 == Feedback::Seen);
        assert_eq!(Pilot::default().tap_slot(), 0);
    }

    #[test]
    fn follows_a_moving_zone_through_delayed_taps_and_missing_frames() {
        let mut pilot = Pilot::default();
        let mut arrivals = VecDeque::new();
        let mut marker: f64 = 0.5;
        let mut inside = 0;
        // 20 Hz observations with a 150 ms touch delay and occasional
        // unreadable frames. The simulated fish starts moving at tick 30.
        for tick in 0..200 {
            let elapsed = (tick as f64 - 30.) * 0.05;
            let center = 0.5 + 0.15 * (elapsed.max(0.) * 1.1).sin();
            let zone = (center - 0.08, center + 0.08);
            if tick >= 30 {
                marker -= 0.29 * 0.05;
                if arrivals.front() == Some(&tick) {
                    marker += 0.087;
                    arrivals.pop_front();
                }
                if tick >= 40 && (zone.0..=zone.1).contains(&marker) {
                    inside += 1;
                }
            }
            if tick % 13 == 0 {
                continue;
            }
            let seen = if tick % 23 == 0 { 0. } else { marker };
            if pilot.click(tick as f64 * 0.05, seen, zone, 0.05, 0., 0.) {
                assert!(tick >= 30 && marker <= zone.1);
                arrivals.push_back(tick + 3);
            }
        }
        assert!(inside >= 144, "inside for {inside}/160 ticks");
    }
}
