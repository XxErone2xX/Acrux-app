use super::*;
use crate::trail::Input;

const SIZE: (usize, usize) = (320, 256);

fn path() -> Arc<[Segment]> {
    Arc::from([Segment {
        input: Input {
            x: 0,
            y: -1,
            jump: false,
        },
        end_us: 2_000_000,
        x: 0,
        y: -16_000_000,
    }])
}

fn start(l: &mut Learning, goal: Goal) -> i64 {
    l.begin(goal, path(), SIZE, None);
    assert_eq!(l.sample_id(), 0);
    l.start(0.);
    l.walk.as_ref().unwrap().record.id
}

// Deterministic textured scenes with no saved images. None is a blank screen.
fn sample(l: &mut Learning, id: i64, ms: u32, scene: Option<u8>) {
    with_frame(scene, |frame| l.sample(id, ms as f64 / 1000., frame));
}

fn with_frame(scene: Option<u8>, read: impl FnOnce(&Frame<'_>)) {
    let (w, h) = SIZE;
    let mut pixels = vec![0; w * h * 4];
    if let Some(seed) = scene {
        let bits = Sha256::digest([seed]);
        for i in 0..64 {
            let x = (4 + (i % 8) * 3) * w / 32;
            let y = (5 + (i / 8) * 3) * h / 32;
            let offset = if bits[i / 8] & (1 << (i % 8)) == 0 {
                0
            } else if (i % 8 + i / 8) % 2 == 0 {
                w / 24
            } else {
                w * (h / 24)
            };
            for row in 0..3 {
                let pos = 4 * ((y + row) * w + x + offset);
                pixels[pos..pos + 12].fill(255);
            }
        }
    }
    let f = Frame::new(&pixels, w, h, w * 4, 4, false).unwrap();
    read(&f);
}

fn confirmed_route(l: &mut Learning) -> i64 {
    let id = start(l, Goal::Fish);
    for i in 0..14 {
        sample(l, id, i * 150, Some(i as u8));
    }
    assert_eq!(l.adjust(0, 1.96), 0);
    l.finish(ResultKind::Unknown, 2.).unwrap();
    assert!(l.confirm(Goal::Fish, 3.).is_some());
    id
}

fn baseline(l: &mut Learning) {
    let id = confirmed_route(l);
    l.command("reference", Some(id)).unwrap();
}

fn replay(l: &mut Learning, first: u8) -> i32 {
    let id = start(l, Goal::Fish);
    sample(l, id, 1500, Some(first));
    sample(l, id, 1650, Some(first + 1));
    let change = l.adjust(0, 1.66);
    assert_eq!(l.adjust(0, 1.68), 0);
    l.finish(ResultKind::Unknown, 2.).unwrap();
    change
}

#[test]
fn fresh_evidence_can_rescue_a_short_leg_but_only_one_change_is_applied() {
    let mut l = Learning::default();
    let mut plan = path();
    let leg = &mut Arc::make_mut(&mut plan)[0];
    leg.end_us = 600_000;
    leg.y = -4_800_000;
    l.begin(Goal::Fish, plan.clone(), SIZE, None);
    l.start(0.);
    let id = l.sample_id();
    for i in 0..4 {
        sample(&mut l, id, i * 150, Some(i as u8));
    }
    l.finish(ResultKind::Unknown, 0.6);
    l.confirm(Goal::Fish, 3.).unwrap();
    assert!(l.data.runs.back().unwrap().timing.is_none());
    l.command("reference", Some(id)).unwrap();
    l.command("share", None).unwrap();
    l.begin(Goal::Fish, plan, SIZE, None);
    l.start(0.);
    let id = l.sample_id();
    sample(&mut l, id, 0, Some(0));
    sample(&mut l, id, 150, Some(0));
    assert_eq!(l.adjust(0, 0.290), 0);
    assert_eq!(l.adjust(0, 0.298), 0);
    sample(&mut l, id, 300, Some(1));
    assert_eq!(l.adjust(0, 0.390), 48_000);
    sample(&mut l, id, 498, Some(2));
    assert_eq!(l.adjust(0, 0.510), 0);
    l.finish(ResultKind::Unknown, 0.648);
    l.confirm(Goal::Fish, 1.).unwrap();
    let event = &l.batch()[0];
    assert_eq!(event["changes"], 1);
    assert_eq!(event["deltaMs"], 48);
    assert_eq!(event["timing"]["attempts"], 2);
    assert_eq!(event["timing"]["checkedLegs"], 1);
    assert_eq!(event["timing"]["rejected"].as_object().unwrap().len(), 1);
}

#[test]
fn cancelled_phase_keeps_the_walk_and_a_fresh_pair_can_still_correct_it() {
    let mut l = Learning::default();
    baseline(&mut l);
    l.command("share", None).unwrap();
    let id = start(&mut l, Goal::Fish);
    // Accurate matches, but the two measured lags differ by a whole sample.
    sample(&mut l, id, 1350, Some(8));
    sample(&mut l, id, 1650, Some(9));
    assert_eq!(l.adjust(0, 1.66), 0);
    assert_eq!(l.adjust(0, 1.70), 0);
    assert_eq!(l.walk.as_ref().unwrap().shift, 0);
    sample(&mut l, id, 1800, Some(10));
    assert_eq!(l.adjust(0, 1.81), 100_000);
    assert_eq!(l.adjust(0, 1.84), 0);
    l.finish(ResultKind::Unknown, 2.1);
    l.confirm(Goal::Fish, 2.2).unwrap();
    let event = &l.batch()[0];
    assert_eq!(event["changes"], 1);
    assert_eq!(
        event["timing"],
        serde_json::json!({
            "checkedLegs": 1, "attempts": 2, "rejected": {"inconsistent": 1}
        })
    );
}

#[test]
fn android_sample_spacing_uses_capture_time_despite_delivery_jitter() {
    const ORIGIN: i64 = 9_000_000_000_000;
    for receipts in [[1350, 1500, 1650], [1351, 1500, 1653]] {
        let mut l = Learning::default();
        baseline(&mut l);
        l.begin(Goal::Fish, path(), SIZE, None);
        l.start_capture(42., ORIGIN);
        let id = l.sample_id();
        assert_ne!(id, 0);
        assert_eq!(l.capture_id(ORIGIN - 1, 42.), 0);
        assert_eq!(l.capture_id(ORIGIN + 300_000_000, 42.1), 0);
        for (i, arrival) in receipts.into_iter().enumerate() {
            let ns = ORIGIN + (1350 + i as i64 * 150) * 1_000_000;
            let now = 42. + arrival as f64 / 1000.;
            assert_eq!(l.capture_id(ns, now), id);
            with_frame(Some(8 + i as u8), |f| {
                l.sample_captured(id - 1, ns, now, f);
                l.sample_captured(id, ns, now, f);
                l.sample_captured(id, ns, now + 0.2, f);
            });
        }
        let trace = &l.walk.as_ref().unwrap().record.trace;
        assert_eq!(
            trace.iter().map(|s| s.ms).collect::<Vec<_>>(),
            [1350, 1500, 1650]
        );
        assert_eq!(l.adjust(0, 43.69), 75_000);
    }
}

#[test]
fn warming_the_surface_does_not_consume_the_first_in_window_frame() {
    let mut l = Learning::default();
    let mut plan = path();
    Arc::make_mut(&mut plan)[0].end_us = 3_000_000;
    l.begin(Goal::Fish, plan, SIZE, None);
    l.start_capture(0., 1_000_000_000);
    assert_eq!(l.capture_id(0, 0.89), 0);
    assert_eq!(l.capture_id(0, 0.92), l.sample_id());
    assert_eq!(l.capture_id(1_920_000_000, 1.01), 0);
    assert_eq!(l.capture_id(2_000_000_000, 1.01), l.sample_id());
}

#[test]
fn android_rounds_half_milliseconds_before_adding_the_walk_origin() {
    let mut l = Learning::default();
    l.begin(Goal::Fish, path(), SIZE, None);
    l.start_capture(42., 1_000_000_000);
    let id = l.sample_id();
    for ns in [1_001_500_000, 1_151_500_000] {
        with_frame(Some(4), |f| l.sample_captured(id, ns, 42.2, f));
    }
    let trace = &l.walk.as_ref().unwrap().record.trace;
    assert_eq!(trace.iter().map(|s| s.ms).collect::<Vec<_>>(), [2, 152]);
}

#[test]
fn timing_distinguishes_no_reference_missing_stale_and_aligned_evidence() {
    let mut l = Learning::default();
    l.command("share", None).unwrap();
    baseline(&mut l);
    assert_eq!(
        l.batch()[0]["timing"],
        serde_json::json!({"attempts":1,"checkedLegs":1,"rejected":{"noReference":1}})
    );
    let id = start(&mut l, Goal::Fish);
    sample(&mut l, id, 1200, Some(8));
    sample(&mut l, id, 1350, Some(9));
    assert_eq!(l.adjust(0, 1.66), 0);
    sample(&mut l, id, 1670, None);
    sample(&mut l, id, 1680, Some(11));
    assert_eq!(l.adjust(0, 1.7), 0);
    sample(&mut l, id, 1830, Some(12));
    assert_eq!(l.adjust(0, 1.85), 0);
    l.finish(ResultKind::Unknown, 2.);
    l.command("failure", Some(id)).unwrap();
    let event = &l.batch()[1];
    assert_eq!(
        event["timing"],
        serde_json::json!({"attempts":3,"checkedLegs":1,
        "rejected":{"stale":1,"needFrames":1,"belowThreshold":1}})
    );
    assert_eq!(event["changes"], 0);
    l.command("withdraw", None).unwrap();
    assert!(l.data.runs.iter().all(|r| r.timing.is_none()));
    assert!(l.batch().is_empty());
}

#[test]
fn fixed_controller_is_identical_after_success_failure_or_no_label() {
    for success in [true, false] {
        let mut l = Learning::default();
        baseline(&mut l);
        let change = replay(&mut l, 9);
        assert!((1..=100_000).contains(&change));
        let id = l.data.runs.back().unwrap().id;
        assert_eq!(replay(&mut l, 9), change); // unconfirmed has no influence
        l.command(if success { "success" } else { "failure" }, Some(id))
            .unwrap();
        assert_eq!(replay(&mut l, 9), change);
        assert!((-100_000..0).contains(&replay(&mut l, 11)));
        assert_eq!(replay(&mut l, 10), 0);
        assert_eq!(replay(&mut l, 6), 100_000);
    }
}

#[test]
fn no_automatic_reference_after_success_and_legacy_automatic_references_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut l = Learning::default();
    l.load(&profile);
    let id = confirmed_route(&mut l);
    assert!(l.data.references.is_empty());
    assert_eq!(replay(&mut l, 9), 0);
    let other = l.data.runs.back().unwrap().id;
    l.command("success", Some(other)).unwrap();
    assert!(l.data.references.is_empty());
    l.command("reference", Some(id)).unwrap();
    assert_eq!(replay(&mut l, 9), 75_000);
    let mut old = l.data.references[0].clone();
    old.automatic = true;
    old.goal = Goal::Shop;
    old.id += 1;
    l.data.references.push_back(old);
    assert!(l.save());
    let mut reopened = Learning::default();
    reopened.load(&profile);
    assert_eq!(reopened.data.references.len(), 1);
    assert_eq!(reopened.data.references[0].id, id);
    reopened.command("unpin", Some(id)).unwrap();
    confirmed_route(&mut reopened);
    assert!(reopened.data.references.is_empty());
    assert_eq!(replay(&mut reopened, 9), 0);
}

#[test]
fn manual_pin_requires_a_confirmed_success_with_enough_samples() {
    let mut l = Learning::default();
    for (n, action, valid) in [
        (2, "success", false),
        (8, "failure", false),
        (8, "success", true),
    ] {
        let id = start(&mut l, Goal::Place(2));
        for i in 0..n {
            sample(&mut l, id, i * 150, Some(i as u8));
        }
        l.finish(ResultKind::Unknown, 2.);
        assert!(l.command("reference", Some(id)).is_err());
        l.command(action, Some(id)).unwrap();
        assert_eq!(l.command("reference", Some(id)).is_ok(), valid);
    }
}

#[test]
fn stale_frozen_ambiguous_missing_or_blank_scenes_leave_deadlines_unchanged() {
    let mut l = Learning::default();
    baseline(&mut l);
    for (a, b, at) in [(9, 9, 1.66), (9, 12, 1.66), (9, 10, 1.95), (81, 82, 1.66)] {
        let id = start(&mut l, Goal::Fish);
        sample(&mut l, id, 1500, Some(a));
        sample(&mut l, id, 1650, Some(b));
        assert_eq!(l.adjust(0, at), 0);
        l.cancel(2.);
    }
    let id = start(&mut l, Goal::Fish);
    sample(&mut l, id, 1350, Some(8));
    sample(&mut l, id, 1500, Some(9));
    sample(&mut l, id, 1650, None);
    assert_eq!(l.adjust(0, 1.66), 0);
    l.cancel(2.);
    let next = start(&mut l, Goal::Fish);
    sample(&mut l, id, 1500, Some(9));
    assert_ne!(id, next);
    assert!(l.walk.as_ref().unwrap().record.trace.is_empty());
    sample(&mut l, next, 1500, Some(9));
    sample(&mut l, next, 1650, Some(10));
    let w = l.walk.as_mut().unwrap();
    w.reference[10] = Sample {
        ms: 1500,
        ..w.reference[9]
    };
    assert_eq!(l.adjust(0, 1.66), 0);
}

#[test]
fn long_walks_sample_only_near_useful_deadlines_and_stop_at_the_trace_budget() {
    let mut l = Learning::default();
    let mut long = path();
    Arc::make_mut(&mut long)[0].end_us = 300_000_000;
    l.begin(Goal::Fish, long, SIZE, None);
    l.start(0.);
    let id = l.sample_id();
    assert_eq!(l.sample_wait_ms(0.), Some(298_000));
    sample(&mut l, id, 120_000, Some(2));
    assert_eq!(l.walk.as_ref().unwrap().record.trace.len(), 0);
    assert_eq!(l.sample_wait_ms(298.01), Some(0));
    sample(&mut l, id, 298_020, Some(3));
    assert_eq!(l.walk.as_ref().unwrap().record.trace.len(), 1);
    assert_eq!(l.sample_wait_ms(300.1), None);
    l.cancel(300.1);
    for input in [
        Input::default(),
        Input {
            x: 1,
            y: 0,
            jump: true,
        },
    ] {
        let mut other = path();
        Arc::make_mut(&mut other)[0].input = input;
        l.begin(Goal::Fish, other, SIZE, None);
        l.start(0.);
        assert_eq!(l.sample_id() != 0, input.jump);
        assert_eq!(l.adjust(0, 1.68), 0);
        l.cancel(2.);
    }
    let plan: Vec<_> = (1..=100)
        .map(|i| Segment {
            end_us: i * 1_000_000,
            ..path()[0]
        })
        .collect();
    l.begin(Goal::Fish, plan.into(), SIZE, None);
    l.start(0.);
    let id = l.sample_id();
    for i in 0..520 {
        sample(&mut l, id, i * 150, Some(i as u8));
    }
    assert_eq!(l.sample_id(), 0);
    l.finish(ResultKind::Unknown, 100.);
    let r = l.data.runs.back().unwrap();
    assert_eq!(r.samples, TRACE_LIMIT);
    assert_eq!(r.elapsed_ms, 100_000);
    assert_eq!(r.result, ResultKind::Unknown);
}

#[test]
fn disabled_sampling_different_size_goal_or_route_cannot_reuse_a_match() {
    let mut l = Learning::default();
    baseline(&mut l);
    let mut other = path();
    Arc::make_mut(&mut other)[0].end_us += 10;
    for (goal, plan, size) in [
        (Goal::Shop, path(), SIZE),
        (Goal::Fish, path(), (310, 256)),
        (Goal::Fish, other, SIZE),
    ] {
        l.begin(goal, plan, size, None);
        assert!(l.walk.as_ref().unwrap().reference.is_empty());
        l.cancel(2.);
    }
    l.command("off", None).unwrap();
    assert_eq!(replay(&mut l, 9), 0);
    assert_eq!(l.data.runs.back().unwrap().samples, 0);
    l.command("on", None).unwrap();
    assert!(replay(&mut l, 9) > 0);
}

#[test]
fn only_matching_evidence_or_manual_feedback_can_resolve_an_unknown_run() {
    let mut l = Learning::default();
    let first = start(&mut l, Goal::Shop);
    assert!(l.command("clear", None).is_err());
    l.finish(ResultKind::Unknown, 2.);
    assert!(l.confirm(Goal::Fish, 2.1).is_none());
    assert!(l.confirm(Goal::Shop, 47.1).is_none());
    let id = start(&mut l, Goal::Shop);
    l.finish(ResultKind::Unknown, 2.);
    assert!(l.confirm(Goal::Shop, 2.1).is_some());
    assert!(l.command("failure", Some(id)).is_err());
    assert!(l.command("success", Some(id + 10)).is_err());
    let data = l.command("failure", Some(first)).unwrap();
    assert_eq!(data["runs"][0]["result"], "dialog");
    assert_eq!(data["runs"][1]["result"], "failure");
    let manual = start(&mut l, Goal::Fish);
    l.finish(ResultKind::Unknown, 2.);
    l.command("success", Some(manual)).unwrap();
    assert!(l.confirm(Goal::Fish, 2.1).is_none());
    assert!(l.command("failure", Some(manual)).is_err());
    let interrupted = start(&mut l, Goal::Fish);
    l.finish(ResultKind::Interrupted, 1.);
    assert!(l.command("failure", Some(interrupted)).is_err());
    assert!(l.confirm(Goal::Fish, 2.1).is_none());
    assert_eq!(l.data.runs.back().unwrap().result.label(), None);
}

#[test]
fn history_is_bounded_private_and_resettable_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut l = Learning::default();
    baseline(&mut l);
    for _ in 0..HISTORY + 1 {
        let id = start(&mut l, Goal::Place(1));
        sample(&mut l, id, 150, Some(1));
        l.finish(ResultKind::Unknown, 2.);
    }
    assert_eq!(l.data.runs.len(), HISTORY);
    assert_eq!(
        l.data.runs.iter().filter(|r| !r.trace.is_empty()).count(),
        8
    );
    l.load(&profile);
    baseline(&mut l);
    let mut reload = Learning::default();
    reload.load(&profile);
    assert!(replay(&mut reload, 9) > 0);
    let status = reload.command("status", None).unwrap();
    assert_eq!(status["runs"][1]["result"], "cast");
    assert_eq!(status["runs"][1]["samples"], 14);
    for private in ["trace", "features", "key", "signs", "mask"] {
        assert!(!status.to_string().contains(private));
    }
    reload.command("clear", None).unwrap();
    assert!(reload.confirm(Goal::Fish, 3.).is_none());
    let mut clean = Learning::default();
    clean.load(&profile);
    assert!(clean.data.runs.is_empty());
    assert_eq!(replay(&mut clean, 9), 0);
}

#[test]
fn shortcuts_keep_a_separate_screen_reference_and_only_share_an_aggregate_after_a_label() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut l = Learning::default();
    l.load(&profile);
    let route: crate::trail::TileRoute = serde_json::from_value(crate::trail::fixture()).unwrap();
    let plan = route.plan(100.).unwrap();
    let (shorter, stats) = crate::trail::shortcut::shorten(&plan, 100.).unwrap();
    l.begin(Goal::Fish, plan.into(), SIZE, None);
    l.start(0.);
    let id = l.sample_id();
    for i in 0..8 {
        sample(&mut l, id, i * 150, Some(i as u8));
    }
    l.finish(ResultKind::Unknown, 1.25);
    l.confirm(Goal::Fish, 2.).unwrap();
    l.command("reference", Some(id)).unwrap();
    l.command("share", None).unwrap();
    l.begin(Goal::Fish, shorter.into(), SIZE, Some(stats));
    l.start(0.);
    l.finish(ResultKind::Unknown, 1.104);
    assert!(l.batch().is_empty());
    let status = l.command("shortcutsOff", None).unwrap();
    assert!(status["runs"][0]["referenceId"].is_null());
    assert_eq!(status["runs"][1]["referenceId"], id);
    let run = status["runs"][0]["id"].as_i64().unwrap();
    l.command("failure", Some(run)).unwrap();
    let mut restart = Learning::default();
    restart.load(&profile);
    assert!(!restart.shortcuts_enabled());
    assert_eq!(restart.batch().len(), 1);
    let event = &restart.batch()[0];
    assert_eq!(
        event["shortcut"],
        serde_json::json!({"backtracks":0,"corners":1,"savedMs":146})
    );
    assert_eq!(event["plannedMs"], 1103);
    assert_eq!(event["result"], "failure");
    assert!(restart.command("shortcutsOn", None).unwrap()["enabled"]
        .as_bool()
        .unwrap());
    assert!(restart.shortcuts_enabled());
}

#[test]
fn jumps_need_matching_screens_and_labels_before_becoming_review_candidates() {
    for (scene, label, height) in [
        (Some(7), "success", Some(1)),
        (Some(4), "failure", Some(2)),
        (Some(4), "success", None),
        (Some(7), "failure", None),
        (None, "failure", None),
    ] {
        let mut l = Learning::default();
        l.command("shareTiles", None).unwrap();
        let id = jump_samples(&mut l, scene);
        assert!(l.tile_batch().is_empty());
        let status = l.command(label, Some(id)).unwrap();
        let tiles = status["runs"][0]["tiles"].as_array().unwrap();
        if let Some(height) = height {
            assert_eq!(
                tiles,
                &vec![serde_json::json!({"from":[4,0],"to":[5,0],"height":height})]
            );
            let batch = l.tile_batch();
            assert_eq!(batch.len(), 1);
            assert_eq!(
                batch[0],
                serde_json::json!({"id":batch[0]["id"],"tiles":tiles})
            );
        } else {
            assert!(tiles.is_empty());
            assert!(l.tile_batch().is_empty());
        }
        assert!(l.batch().is_empty());
    }
}

fn jump_samples(l: &mut Learning, landing: Option<u8>) -> i64 {
    let mut rec = crate::trail::Recording::default();
    let walk = Input {
        x: 1,
        y: 0,
        jump: false,
    };
    rec.sample(walk, 0);
    rec.sample(Input { jump: true, ..walk }, 500_000);
    rec.sample(walk, 540_000);
    rec.sample(Input::default(), 1_400_000);
    let plan = rec.finish().unwrap().plan(100.).unwrap();
    l.begin(Goal::Fish, plan.into(), SIZE, None);
    l.start(0.);
    let id = l.walk.as_ref().unwrap().record.id;
    for (ms, scene) in [
        (450, Some(4)),
        (600, Some(5)),
        (750, Some(6)),
        (900, Some(6)),
        (1050, landing),
    ] {
        sample(l, id, ms, scene);
    }
    assert_eq!(l.adjust(2, 1.1), 0);
    l.finish(ResultKind::Unknown, 1.4).unwrap();
    id
}

#[test]
fn flat_hints_need_movement_and_change_and_cannot_train_the_local_planner() {
    let mut l = Learning::default();
    let no_history = crate::trail::terrain::reviewed_count();
    for same in [true, false] {
        let id = start(&mut l, Goal::Fish);
        for i in 0..13 {
            sample(&mut l, id, 150 * i, Some(if same { 42 } else { i as u8 }));
        }
        l.finish(ResultKind::Unknown, 2.);
        l.confirm(Goal::Fish, 2.1).unwrap();
        let status = l.command("status", None).unwrap();
        let hints = status["runs"][0]["tiles"].as_array().unwrap();
        assert_eq!(hints.len(), if same { 0 } else { MAX_HINTS });
        assert!(hints.iter().all(|t| t["height"] == 0
            && t["from"][0] == 0
            && t["to"][1].as_i64().unwrap() == t["from"][1].as_i64().unwrap() - 1));
        assert_eq!(status["reviewedTiles"], no_history);
        assert!(l.tile_batch().is_empty());
    }
    l.command("off", None).unwrap();
    let id = jump_samples(&mut l, Some(4));
    assert_eq!(
        l.command("failure", Some(id)).unwrap()["runs"][0]["tiles"],
        serde_json::json!([])
    );
}

#[test]
fn sharing_choice_is_saved_once_and_only_applies_to_new_walks() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let open = || {
        let mut l = Learning::default();
        l.load(&profile);
        assert!(!l.problem);
        l
    };
    let mut l = open();
    assert_eq!(l.command("needsConsent", None).unwrap(), true);
    let old = jump_samples(&mut l, Some(4));
    l.command("declineSharing", None).unwrap();
    let mut l = open();
    assert_eq!(l.command("needsConsent", None).unwrap(), false);
    assert!(!l.data.sharing && !l.data.share_tiles);
    start(&mut l, Goal::Fish);
    l.command("acceptSharing", None).unwrap();
    let current = &l.walk.as_ref().unwrap().record;
    assert!(current.ticket.is_none() && current.tile_ticket.is_none());
    l.cancel(1.);
    l.command("failure", Some(old)).unwrap();
    assert!(l.data.outbox.empty());
    let mut l = open();
    assert_eq!(l.command("needsConsent", None).unwrap(), false);
    assert!(l.data.sharing && l.data.share_tiles);
    let id = jump_samples(&mut l, Some(4));
    l.command("failure", Some(id)).unwrap();
    assert_eq!(l.batch().len(), 1);
    assert_eq!(l.tile_batch().len(), 1);
    start(&mut l, Goal::Shop);
    l.command("declineSharing", None).unwrap();
    let current = &l.walk.as_ref().unwrap().record;
    assert!(current.ticket.is_none() && current.tile_ticket.is_none());
    let mut l = open();
    assert!(l.data.outbox.empty());
    assert!(!l.data.sharing && !l.data.share_tiles);
    assert!(!l.data.runs.is_empty());
    l.command("clear", None).unwrap();
    assert_eq!(open().command("needsConsent", None).unwrap(), false);
}

#[test]
fn first_prompt_preserves_each_117_permission_and_never_grants_on_read_or_write_errors() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(STORE);
    for (results, tiles) in [(false, false), (true, false), (false, true), (true, true)] {
        let previous = serde_json::json!({
            "vision_off":false, "runs":[], "sharing":results, "share_tiles":tiles
        });
        let bytes = serde_json::to_vec(&previous).unwrap();
        std::fs::write(&file, &bytes).unwrap();
        let mut l = Learning::default();
        l.load(&file);
        assert!(!l.problem);
        assert_eq!(l.command("needsConsent", None).unwrap(), true);
        assert_eq!((l.data.sharing, l.data.share_tiles), (results, tiles));
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
    }
    std::fs::write(&file, "broken").unwrap();
    let mut broken = Learning::default();
    broken.load(&file);
    assert_eq!(broken.command("needsConsent", None).unwrap(), true);
    assert!(broken.command("acceptDetails", None).is_err());
    assert!(!broken.data.details_enabled());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "broken");
    let mut unwritable = Learning::default();
    unwritable.load(&dir.path().join("missing/profile.json"));
    assert!(unwritable.command("acceptSharing", None).is_err());
    assert!(!unwritable.data.sharing && !unwritable.data.share_tiles);
    assert!(!unwritable.data.sharing_decided);
}

#[test]
fn tile_consent_is_not_retroactive_and_withdrawal_does_not_touch_other_results() {
    let mut l = Learning::default();
    l.command("share", None).unwrap();
    let id = jump_samples(&mut l, Some(7));
    l.command("shareTiles", None).unwrap();
    l.command("success", Some(id)).unwrap();
    assert_eq!(l.batch().len(), 1);
    assert!(l.tile_batch().is_empty());
    let id = jump_samples(&mut l, Some(4));
    l.command("failure", Some(id)).unwrap();
    assert_eq!(l.tile_batch().len(), 1);
    let id = start(&mut l, Goal::Fish);
    sample(&mut l, id, 0, Some(4));
    l.command("withdrawTiles", None).unwrap();
    l.command("shareTiles", None).unwrap();
    sample(&mut l, id, 200, Some(7));
    l.finish(ResultKind::Unknown, 2.);
    let status = l.command("success", Some(id)).unwrap();
    assert!(!status["runs"][0]["tiles"].as_array().unwrap().is_empty());
    assert!(l.tile_batch().is_empty());
    assert_eq!(l.batch().len(), 3);
    assert!(l.batch().iter().all(|r| r.get("tiles").is_none()));
}

#[test]
fn tile_ids_and_receipts_are_independent_and_persist_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut l = Learning::default();
    l.load(&profile);
    l.command("shareTiles", None).unwrap();
    l.command("share", None).unwrap();
    let id = jump_samples(&mut l, Some(4));
    l.command("failure", Some(id)).unwrap();
    let tiles = l.tile_batch();
    let results = l.batch();
    assert_ne!(tiles[0]["id"], results[0]["id"]);
    let mut restart = Learning::default();
    restart.load(&profile);
    assert_eq!(restart.tile_batch(), tiles);
    restart.acknowledge(&results, Results);
    assert_eq!(restart.tile_batch(), tiles);
    restart.command("withdraw", None).unwrap();
    assert_eq!(restart.tile_batch(), tiles);
    restart.acknowledge(&tiles, Tiles);
    assert!(restart.tile_batch().is_empty());
    let id = jump_samples(&mut restart, Some(7));
    restart.command("success", Some(id)).unwrap();
    assert_eq!(restart.tile_batch().len(), 1);
    restart.command("clear", None).unwrap();
    assert!(restart.tile_batch().is_empty());
}

#[test]
fn collection_never_backfills_and_withdrawing_cancels_pending_and_current_walks() {
    let mut l = Learning::default();
    baseline(&mut l);
    let prior = start(&mut l, Goal::Fish);
    assert_eq!(l.command("status", None).unwrap()["sharing"], false);
    l.command("share", None).unwrap();
    l.finish(ResultKind::Unknown, 2.);
    l.command("failure", Some(prior)).unwrap();
    assert!(l.batch().is_empty());
    start(&mut l, Goal::Shop);
    l.finish(ResultKind::Interrupted, 0.4);
    start(&mut l, Goal::Shop);
    l.cancel(0.4);
    start(&mut l, Goal::Fish);
    l.finish(ResultKind::Unknown, 2.);
    assert!(l.batch().is_empty());
    l.confirm(Goal::Fish, 3.).unwrap();
    assert_eq!(l.batch()[0]["result"], "cast");
    let mid = start(&mut l, Goal::Shop);
    l.command("withdraw", None).unwrap();
    l.command("share", None).unwrap();
    l.finish(ResultKind::Unknown, 2.);
    l.command("success", Some(mid)).unwrap();
    assert!(l.batch().is_empty());
}

#[test]
fn retry_across_restarts_uses_only_the_same_public_fields_and_one_random_event_id() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut l = Learning::default();
    l.load(&profile);
    baseline(&mut l);
    l.command("share", None).unwrap();
    let change = replay(&mut l, 9);
    let run = l.data.runs.back().unwrap().id;
    assert!(l.batch().is_empty());
    l.command("failure", Some(run)).unwrap();
    let first = l.batch();
    assert_eq!(first.len(), 1);
    let event = &first[0];
    let uuid = event["id"].as_str().unwrap();
    assert_eq!(uuid.len(), 32);
    assert_eq!(uuid::Uuid::parse_str(uuid).unwrap().get_version_num(), 4);
    assert_eq!(
        event,
        &serde_json::json!({
            "id":uuid,"policy":"phase-v1","os":std::env::consts::OS,"build":option_env!("GITHUB_RUN_NUMBER").and_then(|s|s.parse::<u32>().ok()).unwrap_or(0),
            "visual":"reference","goal":"fish","result":"failure","legs":1,"plannedMs":2000,"elapsedMs":2000,
            "samples":2,"changes":1,"deltaMs":change/1000,"directionMilli":1000,"errorMs":150,
            "confidenceMilli":event["confidenceMilli"],
            "timing":{"checkedLegs":1,"attempts":1,"rejected":{}}
        })
    );
    assert!(event["confidenceMilli"].as_u64().unwrap() <= 1000);
    let mut restart = Learning::default();
    restart.load(&profile);
    assert_eq!(restart.batch(), first);
    let id = start(&mut restart, Goal::Place(27));
    restart.finish(ResultKind::Unknown, 2.);
    restart.command("success", Some(id)).unwrap();
    restart.acknowledge(&first, Results);
    assert_eq!(restart.batch().len(), 1);
    assert_eq!(restart.batch()[0]["goal"], "place");
    assert_ne!(restart.batch()[0]["id"], uuid);
    restart.command("withdraw", None).unwrap();
    let mut clean = Learning::default();
    clean.load(&profile);
    assert!(!clean.data.sharing);
    clean.command("share", None).unwrap();
    assert!(clean.batch().is_empty());
}

#[test]
fn legacy_samples_and_pending_summaries_retain_their_original_meaning() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut original = Learning::default();
    original.command("share", None).unwrap();
    baseline(&mut original);
    // Reproduce the legacy file with a ticket embedded in a confirmed run.
    original.data.runs[0].ticket = Some(Ticket::new(true, false));
    original.data.outbox = Default::default();
    let mut legacy = serde_json::to_value(&original.data).unwrap();
    legacy["runs"][0].as_object_mut().unwrap().remove("timing");
    legacy["runs"][0]["ticket"]
        .as_object_mut()
        .unwrap()
        .remove("policy");
    std::fs::write(dir.path().join(STORE), serde_json::to_vec(&legacy).unwrap()).unwrap();
    let mut l = Learning::default();
    l.load(&profile);
    assert!(!l.problem);
    assert_eq!(l.batch()[0]["policy"], "fixed-v1");
    assert_eq!(replay(&mut l, 9), 75_000);
    l.confirm(Goal::Fish, 2.1).unwrap();
    let mut restored = Learning::default();
    restored.load(&profile);
    let rows = restored.batch();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["policy"], "fixed-v1");
    assert!(rows[0].get("timing").is_none());
    assert!(rows[1].get("timing").is_some());
    assert_eq!(rows[1]["policy"], "phase-v1");
}

#[test]
fn full_dual_scale_history_stays_within_the_local_read_limit() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut l = Learning::default();
    baseline(&mut l);
    let trace: Vec<_> = (0..TRACE_LIMIT as u32)
        .map(|i| Sample {
            ms: 150_000 + i * MIN_INTERVAL_MS,
            signs: u128::MAX,
            mask: u128::MAX,
        })
        .collect();
    let mut reference = l.data.references.pop_back().unwrap();
    reference.trace = trace.clone();
    l.data.references = std::iter::repeat_n(reference, REFERENCES).collect();
    let run = l.data.runs.pop_back().unwrap();
    for i in 0..HISTORY {
        let mut record = run.clone();
        record.id += i as i64;
        if i < 16 {
            record.trace = trace.clone();
            record.samples = TRACE_LIMIT;
            if i >= 8 {
                record.result = ResultKind::Failure;
            }
        } else {
            record.trace.clear();
        }
        l.data.runs.push_back(record);
    }
    l.load(&profile);
    assert!(l.save());
    let mut restored = Learning::default();
    restored.load(&profile);
    assert!(!restored.problem);
    assert_eq!(restored.data.references[7].trace[511].mask, u128::MAX);
    assert_eq!(restored.data.runs[15].trace[511].signs, u128::MAX);
}

#[test]
fn corrupt_history_does_not_block_walking_or_get_overwritten_without_reset() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join(STORE);
    std::fs::write(&store, "broken").unwrap();
    let mut l = Learning::default();
    l.load(&dir.path().join("profile.json"));
    assert_eq!(replay(&mut l, 9), 0);
    assert!(l.problem);
    assert!(l.command("on", None).is_err());
    assert!(l.data.vision_off);
    assert_eq!(std::fs::read_to_string(&store).unwrap(), "broken");
    l.command("clear", None).unwrap();
    assert!(!l.problem);
    l.command("on", None).unwrap();
}

#[test]
fn old_tickets_survive_history_rollover_and_only_matching_receipts_remove_them() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let mut legacy = Learning::default();
    legacy.command("share", None).unwrap();
    legacy.command("shareTiles", None).unwrap();
    jump_samples(&mut legacy, Some(4));
    // #117 saved the verdict and both tickets together in each history entry.
    let template = legacy.data.runs.pop_front().unwrap();
    for index in 0..HISTORY {
        let mut r = template.clone();
        r.id += index as i64;
        r.result = ResultKind::Failure;
        r.ticket = Some(Ticket::new(true, false));
        r.tile_ticket = Some(uuid::Uuid::new_v4().simple().to_string());
        legacy.data.runs.push_back(r);
    }
    let original = serde_json::to_value(&legacy.data).unwrap();
    assert!(original.get("outbox").is_none());
    std::fs::write(
        dir.path().join(STORE),
        serde_json::to_vec(&original).unwrap(),
    )
    .unwrap();

    let mut l = Learning::default();
    l.load(&profile);
    assert!(!l.problem);
    let first = l.batch();
    let first_tiles = l.tile_batch();
    assert_eq!(first[0]["id"], original["runs"][0]["ticket"]["id"]);
    assert_eq!(first_tiles[0]["id"], original["runs"][0]["tileTicket"]);
    for _ in 0..=HISTORY {
        start(&mut l, Goal::Fish);
        l.finish(ResultKind::Unknown, 2.);
        l.confirm(Goal::Fish, 3.).unwrap();
    }
    assert_eq!(l.data.runs.len(), HISTORY);
    assert!(l.data.runs.iter().all(|r| r.result == ResultKind::Cast));
    let mut restored = Learning::default();
    restored.load(&profile);
    assert!(!restored.problem);
    assert_eq!(restored.batch(), first);
    assert_eq!(restored.tile_batch(), first_tiles);
    let outbox = serde_json::to_value(&restored.data.outbox).unwrap();
    for key in ["trace", "key", "size", "from", "to", "tiles", "tileTicket"] {
        assert!(outbox["results"][0].get(key).is_none());
    }
    assert_eq!(outbox["tiles"][0].as_object().unwrap().len(), 2);
    let mut remaining = HISTORY;
    while remaining > 0 {
        let batch = restored.batch();
        assert_eq!(batch.len(), 8);
        restored.acknowledge(&batch, Results);
        restored.acknowledge(&batch, Results);
        remaining -= batch.len();
        let status = restored.command("status", None).unwrap();
        assert_eq!(status["pending"], remaining);
        assert_eq!(status["pendingTiles"], HISTORY);
    }
    restored.command("withdrawTiles", None).unwrap();
    let mut reopened = Learning::default();
    reopened.load(&profile);
    reopened.command("shareTiles", None).unwrap();
    assert!(reopened.tile_batch().is_empty());
    assert!(reopened.batch().is_empty());
}

#[test]
fn failed_uploads_retry_separately_and_do_not_bypass_a_walk_or_withdrawal() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let mut l = Learning::default();
    l.command("share", None).unwrap();
    l.command("shareTiles", None).unwrap();
    let id = jump_samples(&mut l, Some(4));
    l.command("failure", Some(id)).unwrap();
    let results = l.start_batch(Results, now);
    let tiles = l.start_batch(Tiles, now);
    assert_eq!(results.len(), 1);
    assert_eq!(tiles.len(), 1);
    assert!(l.start_batch(Results, now).is_empty());
    l.finish_batch(&results, Results, false, now);
    l.finish_batch(&tiles, Tiles, false, now);
    assert_eq!(l.next_retry(), Some(now + Duration::from_secs(30)));
    assert!(l.start_batch(Results, now).is_empty());
    assert!(l.start_batch(Tiles, now).is_empty());
    l.command("online", None).unwrap();
    assert_eq!(l.start_batch(Results, now), results);
    assert_eq!(l.start_batch(Tiles, now), tiles);
    l.finish_batch(&tiles, Tiles, false, now);
    l.finish_batch(&results, Results, true, now);
    assert!(l.batch().is_empty());
    assert!(l.start_batch(Tiles, now).is_empty());
    start(&mut l, Goal::Shop);
    l.command("online", None).unwrap();
    assert!(l.start_batch(Tiles, now).is_empty());
    l.cancel(0.8);
    assert_eq!(l.start_batch(Tiles, now), tiles);
    l.command("withdrawTiles", None).unwrap();
    l.command("online", None).unwrap();
    assert!(l.next_retry().is_none());
    assert!(l.start_batch(Tiles, now).is_empty());
    assert!(!l.data.share_tiles);
    l.command("shareTiles", None).unwrap();
    let id = jump_samples(&mut l, Some(4));
    l.command("failure", Some(id)).unwrap();
    l.finish_batch(&tiles, Tiles, false, now);
    assert!(l.next_retry().is_none());
    let next = l.start_batch(Tiles, now);
    assert_eq!(next.len(), 1);
    assert_ne!(next[0]["id"], tiles[0]["id"]);
}

#[test]
fn automatic_retry_keeps_ids_and_caps_the_delay_at_fifteen_minutes() {
    use std::time::{Duration, Instant};
    let mut l = Learning::default();
    l.command("share", None).unwrap();
    let id = jump_samples(&mut l, Some(4));
    l.command("failure", Some(id)).unwrap();
    let mut now = Instant::now();
    let batch = l.batch();
    assert_eq!(batch.len(), 1);
    for wait in [30, 60, 120, 240, 480, 900, 900] {
        assert_eq!(l.start_batch(Results, now), batch);
        l.finish_batch(&batch, Results, false, now);
        now += Duration::from_secs(wait);
        assert_eq!(l.next_retry(), Some(now));
        assert!(l
            .start_batch(Results, now - Duration::from_secs(1))
            .is_empty());
    }
    assert_eq!(l.start_batch(Results, now), batch);
    l.finish_batch(&batch, Results, true, now);
    assert!(l.next_retry().is_none());
    assert!(l.batch().is_empty());
}

#[test]
#[ignore = "run node server/collector/check-queue.mjs with an isolated loopback collector"]
fn pending_receipts_end_to_end() {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    let port = std::env::var("ACRUX_TEST_COLLECTOR_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut legacy = Learning::default();
    legacy.command("share", None).unwrap();
    legacy.command("shareTiles", None).unwrap();
    for _ in 0..17 {
        jump_samples(&mut legacy, Some(4));
    }
    // Simulate a mixed-version queue after an update.
    for run in &mut legacy.data.runs {
        run.result = ResultKind::Failure;
    }
    let mut profile = serde_json::to_value(&legacy.data).unwrap();
    profile["runs"][0].as_object_mut().unwrap().remove("timing");
    profile["runs"][0]["ticket"]
        .as_object_mut()
        .unwrap()
        .remove("policy");
    profile["runs"][1]["ticket"]["policy"] = "fixed-v2".into();
    let file = dir.path().join(STORE);
    std::fs::write(&file, serde_json::to_vec(&profile).unwrap()).unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    {
        let mut state = crate::runtime();
        state.learning.load(&dir.path().join("profile.json"));
        let l = &mut state.learning;
        l.command("acceptDetails", None).unwrap();
        let id = jump_samples(l, Some(4));
        l.command("failure", Some(id)).unwrap();
        let id = start(l, Goal::Place(1234));
        l.step(1);
        sample(l, id, 150, Some(8));
        l.finish(ResultKind::Interrupted, 1.);
        start(l, Goal::Shop);
        l.cancel(0.1);
        state.learning.delivery = Some(tx);
        state.learning.notify_collection();
    }
    let worker = std::thread::spawn(move || {
        let mut first = true;
        let mut first_detail = true;
        collection::deliver(rx, |url, batch| {
            let endpoint = url.rsplit('/').next().unwrap();
            let url = format!("http://127.0.0.1:{port}/api/{endpoint}");
            assert!(collection::send(&url, batch));
            // Lose just the first receipt *after* commit. Tile batches must
            // still finish, then reconnecting must reuse the same IDs.
            if batch[0].get("frames").is_some() {
                !std::mem::take(&mut first_detail)
            } else {
                !std::mem::take(&mut first)
            }
        })
    });
    let until = Instant::now() + Duration::from_secs(15);
    let mut retried = false;
    loop {
        let mut state = crate::runtime();
        let l = &mut state.learning;
        if !retried && l.next_retry().is_some() && l.data.outbox.count(Tiles) == 0 {
            assert_eq!(l.data.outbox.count(Results), 18);
            assert_eq!(l.data.outbox.count(Details), 3);
            l.command("online", None).unwrap();
            retried = true;
        }
        if l.data.outbox.empty() {
            l.delivery = None;
            break;
        }
        drop(state);
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(20));
    }
    worker.join().unwrap();
    assert!(retried);
    let mut restart = Learning::default();
    restart.load(&file);
    assert!(!restart.problem && restart.data.outbox.empty());
    assert!(restart.data.runs.iter().all(|r| !r.collected));
}

#[test]
fn upgrade_asks_again_without_widening_a_legacy_grant_or_backfilling() {
    for shared in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile.json");
        let mut legacy = Learning::default();
        legacy.load(&profile);
        legacy.set_sharing(shared, shared);
        let old = jump_samples(&mut legacy, Some(4));
        let mut l = Learning::default();
        l.load(&profile);
        assert_eq!(l.command("needsConsent", None).unwrap(), true);
        assert!(l.detail_batch().is_empty());
        let current = start(&mut l, Goal::Shop);
        l.command("acceptDetails", None).unwrap();
        l.finish(ResultKind::Unknown, 2.);
        for id in [old, current] {
            l.command("failure", Some(id)).unwrap();
        }
        assert!(l.detail_batch().is_empty());
        let mut next = Learning::default();
        next.load(&profile);
        assert_eq!(next.command("needsConsent", None).unwrap(), false);
        assert!(next.data.details_enabled());
        next.command("declineSharing", None).unwrap();
        let mut reopened = Learning::default();
        reopened.load(&profile);
        assert_eq!(reopened.command("needsConsent", None).unwrap(), false);
        confirmed_route(&mut reopened);
        assert!(reopened.data.outbox.empty());
    }
}

#[test]
fn detail_snapshots_are_bounded_and_use_only_spawn_coordinates_and_contrast() {
    let mut l = Learning::default();
    l.command("acceptDetails", None).unwrap();
    let id = start(&mut l, Goal::Place(3782));
    l.step(1);
    sample(&mut l, id, 0, None);
    sample(&mut l, id, 150, Some(4));
    assert_eq!(l.adjust(0, 1.7), 0);
    #[cfg(desktop)]
    l.interrupted(Stop::Deadline);
    l.finish(ResultKind::Interrupted, 1.86);
    let d = &l.detail_batch()[0];
    assert_eq!(d["end"], "interrupted");
    #[cfg(desktop)]
    assert_eq!(d["stop"], "deadline");
    assert_eq!(d["goal"], "place");
    assert_eq!(d["startedLeg"], 1);
    assert_eq!(
        d["path"],
        serde_json::json!([[1, 2000000, 0, -16000000, 0, -1, false]])
    );
    assert_eq!(
        d["checks"],
        serde_json::json!([[1, 1700, "noReference", 0]])
    );
    assert_eq!(d["size"], serde_json::json!(SIZE));
    assert_eq!(d["lowContrast"], 1);
    assert_eq!(d["frames"][0][0], 150);
    for k in [
        "name",
        "key",
        "trace",
        "reference",
        "chat",
        "image",
        "user",
        "from",
        "to",
        "tiles",
        "timestamp",
    ] {
        assert!(d.get(k).is_none());
    }
    assert!(l.batch().is_empty() && l.tile_batch().is_empty() && l.data.runs.is_empty());
    l.command("clear", None).unwrap();
    let plan: Arc<[Segment]> = (1..=4096)
        .map(|i| Segment {
            input: Input {
                x: -1,
                y: 0,
                jump: false,
            },
            end_us: i * 100000,
            x: -2_400_000_000,
            y: 2_400_000_000,
        })
        .collect();
    l.begin(Goal::Place(0), plan, SIZE, None);
    l.start(0.);
    l.step(4095);
    let w = l.walk.as_mut().unwrap();
    w.record.trace = (0..512)
        .map(|i| Sample {
            ms: i * 150,
            signs: u128::MAX,
            mask: u128::MAX,
        })
        .collect();
    w.tracking.as_mut().unwrap().checks = (1..=2048)
        .map(|i| (i, 300000, Some(Rejection::NoReference), 0))
        .collect();
    l.cancel(300.);
    assert!(l.data.outbox.valid(true, true, true));
    let d = &l.detail_batch()[0];
    assert_eq!(d["path"][0][0], 1);
    assert_eq!(d["path"][510][0], 4095);
    assert_eq!(d["path"][511][0], 4096);
    assert_eq!(d["frames"].as_array().unwrap().len(), 512);
    assert_eq!(d["checks"].as_array().unwrap().len(), 128);
    assert!(d.to_string().len() + 64 < 96 * 1024);
}

#[test]
fn detail_ack_removes_the_only_probe_copy_while_an_unconfirmed_trip_can_still_be_labelled() {
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.json");
    let open = || {
        let mut l = Learning::default();
        l.load(&profile);
        assert!(!l.problem);
        l
    };
    let mut l = open();
    l.command("acceptDetails", None).unwrap();
    let id = jump_samples(&mut l, Some(4));
    assert!(l.data.runs[0].trace.is_empty());
    assert!(l.data.runs[0].key.is_empty());
    let now = Instant::now();
    let detail = l.start_batch(Details, now);
    assert_eq!(detail[0]["frames"].as_array().unwrap().len(), 5);
    l.finish_batch(&detail, Details, false, now);
    let mut l = open();
    assert_eq!(l.start_batch(Details, now), detail);
    l.finish_batch(&detail, Details, true, now);
    let mut l = open();
    assert!(l.detail_batch().is_empty());
    l.command("failure", Some(id)).unwrap();
    let summary = l.batch();
    let tiles = l.tile_batch();
    assert_eq!(summary[0]["id"], detail[0]["id"]);
    assert_ne!(summary[0]["id"], tiles[0]["id"]);
    assert_eq!(summary[0]["result"], "failure");
    l.acknowledge(&summary, Results);
    assert_eq!(open().tile_batch(), tiles);
    l.acknowledge(&tiles, Tiles);
    let l = open();
    assert!(l.data.outbox.empty() && l.data.runs.is_empty() && l.data.references.is_empty());
    let disk = std::fs::read_to_string(dir.path().join(STORE)).unwrap();
    for k in ["frames", "checks", "trace", "path", "ticket", "outbox"] {
        assert!(!disk.contains(k));
    }
}

#[test]
fn revocation_drops_pending_details_invalidates_receipts_and_cannot_rearm_a_walk() {
    use std::time::Instant;
    let mut l = Learning::default();
    l.command("acceptDetails", None).unwrap();
    confirmed_route(&mut l);
    let now = Instant::now();
    let first = l.start_batch(Details, now);
    assert!(!first.is_empty());
    start(&mut l, Goal::Shop);
    l.command("declineSharing", None).unwrap();
    l.command("acceptDetails", None).unwrap();
    l.cancel(1.);
    assert!(l.data.outbox.empty());
    start(&mut l, Goal::Shop);
    l.cancel(1.);
    l.finish_batch(&first, Details, true, now);
    assert_ne!(l.detail_batch()[0]["id"], first[0]["id"]);
    l.command("declineSharing", None).unwrap();
    assert!(l.data.outbox.empty());
}
