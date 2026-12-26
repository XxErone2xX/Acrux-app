//! Send only changed key states. One absolute clock for the whole path
//! prevents polling and key dispatch latency accumulating at every turn.
use super::Segment;
use std::time::{Duration, Instant};

const KEYS: [u16; 5] = [0x57, 0x41, 0x53, 0x44, 0x20];
const CHECK_INTERVAL: Duration = Duration::from_millis(8);
const STALL: Duration = Duration::from_millis(50);

pub(crate) fn drive(
    plan: &[Segment],
    generation: i32,
    valid: impl FnMut() -> bool,
    key: impl FnMut(u16, bool) -> bool,
) -> bool {
    let clock = Instant::now();
    run(
        plan,
        valid,
        key,
        || clock.elapsed(),
        std::thread::sleep,
        |i, seg| {
            let mut state = crate::runtime();
            if state.input_current(generation) {
                state.push_log(seg.log(i, plan.len()));
            }
        },
    )
}

// A 4 ms keyboard poll can sample both (or neither) of two keys as
// the player turns. When that transient state is already over, switch
// directly to the intended chord without sending an extra late input.
fn expired_transition(plan: &[Segment], index: usize) -> bool {
    if index == 0 || index + 1 >= plan.len() {
        return false;
    }
    let before = plan[index - 1];
    let current = plan[index];
    let next = plan[index + 1].input;
    let mid = current.input;
    let prev = before.input;
    // Each physical direction key changes one axis by one. A transition
    // contains exactly the release and press, not a third direction.
    let one_key = |a: super::Input, b: super::Input| a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1;
    current.end_us.saturating_sub(before.end_us) <= 8_000
        && prev.moving()
        && next.moving()
        && prev != next
        && prev.jump == mid.jump
        && mid.jump == next.jump
        && one_key(prev, mid)
        && one_key(mid, next)
}

fn run(
    plan: &[Segment],
    mut valid: impl FnMut() -> bool,
    mut key: impl FnMut(u16, bool) -> bool,
    mut now: impl FnMut() -> Duration,
    mut sleep: impl FnMut(Duration),
    mut report: impl FnMut(usize, &Segment),
) -> bool {
    let mut held = [false; 5];
    let mut origin = None;
    let mut skipped = false;
    let mut success = !plan.is_empty();
    'walking: for (index, seg) in plan.iter().enumerate() {
        if !valid() {
            success = false;
            break;
        }
        let start = *origin.get_or_insert_with(&mut now);
        let until = start + Duration::from_micros(seg.end_us.into());
        let due = if index == 0 {
            start
        } else {
            start + Duration::from_micros(plan[index - 1].end_us.into())
        };
        let late = |at: Duration| at >= until || at.saturating_sub(due) > STALL;
        let at = now();
        if !skipped
            && at >= until
            && at.saturating_sub(due) <= STALL
            && expired_transition(plan, index)
        {
            skipped = true;
            continue;
        }
        skipped = false;
        if late(at) {
            // Never burst through missed turns after a process stall.
            success = false;
            break;
        }
        let d = seg.input;
        let next = [d.y < 0, d.x < 0, d.y > 0, d.x > 0, d.jump];
        for down in [false, true] {
            for (i, &vk) in KEYS.iter().enumerate() {
                if next[i] == down && held[i] != down {
                    if (down && late(now())) || !key(vk, down) {
                        success = false;
                        break 'walking;
                    }
                    held[i] = down;
                }
            }
        }
        report(index + 1, seg);
        loop {
            let at = now();
            if at >= until {
                if at - until > STALL {
                    success = false;
                    break 'walking;
                }
                break;
            }
            sleep(CHECK_INTERVAL.min(until - at));
            if now() < until && !valid() {
                success = false;
                break 'walking;
            }
        }
    }
    // Stop, focus loss, a failed key, or a normal finish must all release
    // every held key. No further key-down is attempted during cleanup.
    for (i, &vk) in KEYS.iter().enumerate().rev() {
        if held[i] {
            success &= key(vk, false);
        }
    }
    success && valid()
}

#[cfg(test)]
mod tests {
    use super::super::{Input, Recording};
    use super::*;
    use std::cell::Cell;

    fn route() -> Vec<Segment> {
        let mut rec = Recording::default();
        for (at, keys) in [
            (0, &[0x57][..]),
            (125_000, &[0x57, 0x44]),
            (234_567, &[0x57, 0x44, 0x20]),
            (280_000, &[0x44]),
            (390_000, &[]),
            (412_345, &[0x53]),
            (565_432, &[]),
        ] {
            rec.sample(Input::keys(keys), at);
        }
        rec.finish().unwrap().plan(100.).unwrap()
    }

    #[test]
    fn turns_and_jumps_keep_continuous_keys_and_use_absolute_deadlines() {
        let now = Cell::new(Duration::ZERO);
        let mut edges = vec![];
        assert!(run(
            &route(),
            || true,
            |k, d| {
                edges.push((now.get().as_micros(), k, d));
                true
            },
            || now.get(),
            |d| now.set(now.get() + d),
            |_, _| now.set(now.get() + Duration::from_micros(399))
        ));
        assert_eq!(
            edges,
            [
                (0, 0x57, true),
                (125_000, 0x44, true),
                (234_567, 0x20, true),
                (280_000, 0x57, false),
                (280_000, 0x20, false),
                (390_000, 0x44, false),
                (412_345, 0x53, true),
                (565_432, 0x53, false)
            ]
        );
    }

    #[test]
    fn interruption_failed_key_and_stall_release_every_key() {
        for failure in 0..3 {
            let now = Cell::new(Duration::ZERO);
            let mut edges = vec![];
            assert!(!run(
                &route(),
                || failure != 0 || now.get().as_millis() < 16,
                |k, d| {
                    if failure == 1 && k == 0x44 {
                        return false;
                    }
                    edges.push((k, d));
                    true
                },
                || now.get(),
                |d| now.set(
                    now.get()
                        + if failure == 2 {
                            Duration::from_secs(1)
                        } else {
                            d
                        }
                ),
                |_, _| {}
            ));
            assert_eq!(edges, [(0x57, true), (0x57, false)]);
        }
    }

    #[test]
    fn delayed_poll_can_cross_a_single_sample_overlap_but_never_a_jump() {
        for (bridge, ok) in [
            (&[0x57, 0x44][..], true),
            (&[][..], true),
            (&[0x20][..], false),
            (&[0x41][..], false),
        ] {
            let mut rec = Recording::default();
            for (at, keys) in [
                (0, &[0x57][..]),
                (200_000, bridge),
                (204_000, &[0x44][..]),
                (400_000, &[][..]),
            ] {
                rec.sample(Input::keys(keys), at);
            }
            let plan = rec.finish().unwrap().plan(100.).unwrap();
            let clock = Cell::new(Duration::ZERO);
            let mut keys = vec![];
            let finished = run(
                &plan,
                || {
                    if clock.get().as_micros() == 200_000 {
                        clock.set(Duration::from_micros(205_000));
                    }
                    true
                },
                |vk, down| {
                    keys.push((clock.get().as_micros(), vk, down));
                    true
                },
                || clock.get(),
                |duration| clock.set(clock.get() + duration),
                |_, _| {},
            );
            assert_eq!(finished, ok, "{bridge:?}");
            if ok {
                assert_eq!(
                    keys,
                    [
                        (0, 0x57, true),
                        (205_000, 0x57, false),
                        (205_000, 0x44, true),
                        (400_000, 0x44, false)
                    ]
                );
            } else {
                assert_eq!(keys, [(0, 0x57, true), (205_000, 0x57, false)]);
            }
        }
    }

    #[test]
    fn only_an_intermediate_key_release_or_overlap_may_expire() {
        let bridge = |start: &[u16], mid: &[u16], next: &[u16]| {
            let mut rec = Recording::default();
            rec.sample(Input::keys(start), 0);
            rec.sample(Input::keys(mid), 200_000);
            rec.sample(Input::keys(next), 204_000);
            rec.sample(Input::default(), 400_000);
            expired_transition(&rec.finish().unwrap().plan(100.).unwrap(), 1)
        };
        // WA → W → WD is a release then a press. WA → WD → SD
        // passes through an independent direction and must never be lost.
        assert!(bridge(&[0x57, 0x41], &[0x57], &[0x57, 0x44]));
        assert!(!bridge(&[0x57, 0x41], &[0x57, 0x44], &[0x53, 0x44]));
    }

    #[test]
    fn delayed_foreground_check_cannot_shift_a_turn_into_the_next_leg() {
        let clock = Cell::new(Duration::ZERO);
        let mut keys = vec![];
        let finished = run(
            &route(),
            || {
                if clock.get() == Duration::from_millis(125) {
                    clock.set(clock.get() + Duration::from_millis(55));
                }
                true
            },
            |vk, down| {
                keys.push((vk, down));
                true
            },
            || clock.get(),
            |duration| clock.set(clock.get() + duration),
            |_, _| {},
        );
        assert!(!finished);
        assert_eq!(keys, [(0x57, true), (0x57, false)]);
    }

    // Real monotonic timer, simulated key sink. Do not use these numbers
    // as an estimate of OS input latency, game speed, or position error.
    #[test]
    #[ignore = "manual wall-clock measurement, no OS key events"]
    fn walk_clock() {
        let mut rec = Recording::default();
        let mut duration = 0u64;
        for i in 0..200 {
            rec.sample(
                Input::keys(&[if i % 2 == 0 { 0x57 } else { 0x44 }]),
                duration,
            );
            duration += 20_000 + (i % 11) * 271;
        }
        rec.sample(Input::default(), duration);
        let plan = rec.finish().unwrap().plan(100.).unwrap();
        let clock = Instant::now();
        let mut mutations = Vec::with_capacity(plan.len() * 2);
        assert!(run(
            &plan,
            || true,
            |vk, down| {
                mutations.push((clock.elapsed(), vk, down));
                true
            },
            || clock.elapsed(),
            std::thread::sleep,
            |_, _| std::thread::sleep(Duration::from_micros(250)),
        ));
        assert_eq!(mutations.len(), plan.len() * 2);
        let mut delta = plan
            .iter()
            .zip(mutations.chunks_exact(2))
            .map(|(step, key)| {
                assert_eq!(key[0].1, key[1].1);
                assert!(key[0].2 && !key[1].2);
                (key[1].0 - mutations[0].0).as_micros() as i64 - i64::from(step.end_us)
            })
            .collect::<Vec<_>>();
        let last = *delta.last().unwrap();
        delta.sort_unstable();
        eprintln!("{} legs, target {duration} us, release offsets (us): median {}, p95 {}, max {}, final {last}", plan.len(), delta[99], delta[189], delta[199]);
    }
}
