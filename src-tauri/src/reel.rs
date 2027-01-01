//! Mobile touch prediction uses observations in fractions of the reel bar width.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Learning {
    fall: f64,
    jump: f64,
    delay: f64,
    tap_slot: u8,
    measured: bool,
}

impl Default for Learning {
    fn default() -> Self {
        Self {
            fall: 0.29,
            jump: 0.087,
            delay: 0.15,
            tap_slot: 0,
            measured: false,
        }
    }
}

impl Learning {
    pub(crate) fn measurement(self) -> Option<(f64, u8)> {
        (self.measured || self.delay != Self::default().delay || self.tap_slot != 0)
            .then_some((self.delay, self.tap_slot))
    }
    pub(crate) fn checked(self) -> Self {
        if (0.03..=1.5).contains(&self.fall)
            && (0.02..=0.3).contains(&self.jump)
            && (0.03..=0.6).contains(&self.delay)
            && self.tap_slot <= 2
        {
            self
        } else {
            Self::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Feedback {
    Pending,
    Seen,
    Lost,
}

#[derive(Default)]
pub(crate) struct Pilot {
    pub(crate) learning: Learning,
    pub(crate) moved: bool,
    touches: VecDeque<(f64, Feedback)>,
    samples: VecDeque<(f64, f64)>,
    first: Option<(f64, f64)>,
    last: Option<(f64, f64)>,
    live: bool,
    suspect: Option<(f64, f64)>,
    drift: f64,
    zone: Option<(f64, f64)>,
    last_fit: f64,
    slot: u8,
    slot_started: Option<f64>,
    slot_sent: u8,
    slot_seen: bool,
    switches: u8,
}

impl Pilot {
    pub(crate) fn new(learning: Learning) -> Self {
        Self {
            slot: learning.tap_slot,
            learning,
            ..Self::default()
        }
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
                self.samples.clear();
            }
        }
        self.suspect = None;
        let (first_at, first_marker) = *self.first.get_or_insert((at, marker));
        self.moved |= (marker - first_marker).abs() >= 0.012;
        self.live |= self.moved || at - first_at >= 2.5;
        if !self.live {
            return false;
        }

        let Learning {
            fall, jump, delay, ..
        } = self.learning;
        while self.touches.front().is_some_and(|tap| at - tap.0 > 4.1) {
            self.touches.pop_front();
        }
        for (time, state) in &mut self.touches {
            if *state == Feedback::Pending && at - *time > delay + 0.2 {
                *state = Feedback::Lost;
            }
        }
        let wall = !(0.01..0.99).contains(&marker);
        if let Some((time, previous)) = self.last.filter(|(time, _)| at > *time) {
            let dt = at - time;
            let change = marker - previous;
            if change > (jump * 0.35).max(0.012)
                || (dt <= 0.25 && change > 0. && change + fall * dt >= jump * 0.60)
            {
                let expected = ((change + fall * dt) / jump).round().clamp(1., 10.) as usize;
                let midpoint = (at + time) / 2.;
                for _ in 0..expected {
                    let Some(tap) = self
                        .touches
                        .iter_mut()
                        .filter(|tap| tap.1 == Feedback::Pending && at - tap.0 >= 0.015)
                        .min_by(|a, b| {
                            (midpoint - a.0 - delay)
                                .abs()
                                .total_cmp(&(midpoint - b.0 - delay).abs())
                        })
                    else {
                        break;
                    };
                    tap.1 = Feedback::Seen;
                    self.learning.measured = true;
                    if self.slot_started.is_some_and(|start| tap.0 >= start) {
                        self.slot_seen = true;
                        self.learning.tap_slot = self.slot;
                    }
                    let gain = change + fall * dt;
                    if expected == 1 && !wall && (0.02..=0.3).contains(&gain) {
                        self.learning.jump = jump * 0.7 + gain * 0.3;
                    }
                }
            } else if !wall
                && (0.012..=0.2).contains(&dt)
                && !self.touches.iter().any(|&(sent, state)| {
                    state != Feedback::Lost && (time - 0.05..=at + 0.05).contains(&(sent + delay))
                })
            {
                let speed = -change / dt;
                if (0.03..=1.5).contains(&speed) {
                    self.learning.fall = fall * 0.8 + speed * 0.2;
                }
            }
        }
        self.last = Some((at, marker));
        if wall {
            self.samples.clear();
        } else {
            self.samples.push_back((at, marker));
            while self
                .samples
                .front()
                .is_some_and(|(time, _)| at - time > 3. || self.samples.len() > 256)
            {
                self.samples.pop_front();
            }
            if self.samples.len() >= 12 && at - self.last_fit >= 0.15 {
                self.last_fit = at;
                self.fit_delay();
            }
        }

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
        let Learning {
            fall, jump, delay, ..
        } = self.learning;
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

    pub(crate) fn summary(&self) -> String {
        let Learning {
            fall, jump, delay, ..
        } = self.learning;
        format!(
            "릴링 · 터치 지연 {:.0} ms · 낙하 {:.2}/s · 상승 {:.3}",
            delay * 1000.,
            fall,
            jump
        )
    }

    fn fit_delay(&mut self) {
        let (Some(&(start, _)), Some(&(end, _))) = (self.samples.front(), self.samples.back())
        else {
            return;
        };
        let current = self.learning.delay;
        let taps: Vec<_> = self
            .touches
            .iter()
            .filter(|&&(time, state)| state != Feedback::Lost && time + 0.6 > start)
            .map(|tap| tap.0)
            .collect();
        if taps.len() < 2 {
            return;
        }
        let mut best = (f64::INFINITY, current);
        let mut current_error = f64::INFINITY;
        for step in 3..=60 {
            let candidate = f64::from(step) / 100.;
            if taps
                .iter()
                .filter(|&&tap| (start..=end).contains(&(tap + candidate)))
                .count()
                < 2
            {
                continue;
            }
            let mut touches = taps.iter().copied().peekable();
            let mut absorbed = 0;
            let mut sum = 0.;
            let mut squares = 0.;
            for &(at, marker) in &self.samples {
                while touches.next_if(|tap| *tap + candidate <= at).is_some() {
                    absorbed += 1;
                }
                let residual = marker + self.learning.fall * (at - start)
                    - self.learning.jump * f64::from(absorbed);
                sum += residual;
                squares += residual * residual;
            }
            let error = (squares - sum * sum / self.samples.len() as f64).max(0.);
            if step == (current * 100.).round() as u32 {
                current_error = error;
            }
            if error < best.0
                || error == best.0 && (candidate - current).abs() < (best.1 - current).abs()
            {
                best = (error, candidate);
            }
        }
        if (best.1 - current).abs() <= 0.035 {
            self.learning.delay = current * 0.6 + best.1 * 0.4;
        } else if best.0 < current_error * 0.8 {
            self.learning.delay = current + (best.1 - current).clamp(-0.08, 0.08);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(pilot.learning.measured);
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
