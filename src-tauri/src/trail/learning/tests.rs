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
    l.sample(id, ms as f64 / 1000., &f);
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
fn success_cannot_set_or_replace_the_reference_without_an_explicit_choice() {
    let mut l = Learning::default();
    let id = confirmed_route(&mut l);
    assert_eq!(replay(&mut l, 9), 0);
    let unknown = l.data.runs.back().unwrap().id;
    assert!(l.command("reference", Some(unknown)).is_err());
    l.command("reference", Some(id)).unwrap();
    let change = replay(&mut l, 9);
    assert!(change > 0);
    for _ in 0..HISTORY + 1 {
        confirmed_route(&mut l);
    }
    assert_eq!(l.data.references.len(), 1);
    assert_eq!(l.data.references[0].id, id);
    assert_eq!(replay(&mut l, 9), change);
    l.command("unpin", Some(id)).unwrap();
    assert_eq!(replay(&mut l, 9), 0);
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
    restart.acknowledge(&results, false);
    assert_eq!(restart.tile_batch(), tiles);
    restart.command("withdraw", None).unwrap();
    assert_eq!(restart.tile_batch(), tiles);
    restart.acknowledge(&tiles, true);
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
            "id":uuid,"policy":"fixed-v2","os":std::env::consts::OS,"build":option_env!("GITHUB_RUN_NUMBER").and_then(|s|s.parse::<u32>().ok()).unwrap_or(0),
            "visual":"reference","goal":"fish","result":"failure","legs":1,"plannedMs":2000,"elapsedMs":2000,
            "samples":2,"changes":1,"deltaMs":change/1000,"directionMilli":1000,"errorMs":150,
            "confidenceMilli":event["confidenceMilli"]
        })
    );
    assert!(event["confidenceMilli"].as_u64().unwrap() <= 1000);
    let mut restart = Learning::default();
    restart.load(&profile);
    assert_eq!(restart.batch(), first);
    let id = start(&mut restart, Goal::Place(27));
    restart.finish(ResultKind::Unknown, 2.);
    restart.command("success", Some(id)).unwrap();
    restart.acknowledge(&first, false);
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
    let mut legacy = serde_json::to_value(&original.data).unwrap();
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
    assert_eq!(rows[1]["policy"], "fixed-v2");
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
