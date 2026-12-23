use super::*;
use serde_json::json;

fn path(transitions: &[(u64, &[u16])]) -> TileRoute {
    let mut rec = Recording::default();
    for &(at, keys) in transitions {
        rec.sample(Input::keys(keys), at);
    }
    rec.finish().unwrap()
}

#[test]
fn standing_before_and_after_recording_creates_no_travel_or_dwell() {
    let route = path(&[
        (5_000, &[]),
        (2_000_000, &[0x57]),
        (3_000_000, &[]),
        (60_000_000, &[]),
    ]);
    let steps = route.plan(100.).unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!((steps[0].x, steps[0].y), (0, -8 * ONE));
    assert_eq!(steps[0].end_us, 1_000_000);
    let json = serde_json::to_value(route).unwrap();
    assert_eq!(
        json,
        json!({"origin":VERSION,"legs":[{"x":0,"y":-8000000,"jump":false}]})
    );
}

#[test]
fn signed_tiles_use_euclidean_indices_across_spawn() {
    let route = path(&[
        (0, &[0x41]),
        (1, &[0x57]),
        (2, &[0x44]),
        (125_002, &[0x53]),
        (250_002, &[]),
    ]);
    let steps = route.plan(100.).unwrap();
    assert!(steps[0].log(1, 4).contains("메이저 (-1, 0) / 마이너 8 "));
    assert!(steps[1].log(2, 4).contains("메이저 (-1, -1) / 마이너 64 "));
    assert!(steps[2].log(3, 4).contains("메이저 (0, -1) / 마이너 57 "));
    assert!(steps[3].log(4, 4).contains("메이저 (0, 0) / 마이너 1 "));
    assert_eq!(steps[0].x, -8);
}

#[test]
fn nonuniform_sampling_is_invariant_between_input_edges() {
    let mut expected = None;
    for period in [1_000, 4_000, 16_667, 33_333, 700_000] {
        let mut rec = Recording::default();
        for (start, end, keys) in [
            (0, 325_110, &[0x57][..]),
            (325_110, 992_210, &[0x57, 0x44, 0x20]),
            (992_210, 1_210_559, &[0x44]),
            (1_210_559, 1_900_000, &[]),
            (1_900_000, 2_555_555, &[0x53]),
        ] {
            for at in (start..end).step_by(period) {
                rec.sample(Input::keys(keys), at);
            }
        }
        rec.sample(Input::default(), 2_555_555);
        let plan = rec.finish().unwrap().plan(100.).unwrap();
        assert_eq!(plan.last().unwrap().end_us, 2_555_555);
        assert_eq!(&plan, expected.get_or_insert_with(|| plan.clone()));
    }
}

#[test]
fn diagonal_and_cardinal_walk_the_same_distance_and_reverse_to_zero() {
    for keys in [
        &[0x57][..],
        &[0x57, 0x41],
        &[0x53, 0x44],
        &[0x44],
        &[0x53],
        &[0x41],
    ] {
        let mut rec = Recording::default();
        let active = Input::keys(keys);
        rec.sample(active, 0);
        rec.sample(
            Input {
                x: -active.x,
                y: -active.y,
                jump: false,
            },
            1_000_000,
        );
        rec.sample(Input::default(), 2_000_000);
        let plan = rec.finish().unwrap().plan(100.).unwrap();
        assert!(((plan[0].x as f64).hypot(plan[0].y as f64) - 8_000_000.).abs() < 1.);
        assert_eq!((plan[1].x, plan[1].y), (0, 0));
        assert_eq!(plan[0].end_us, 1_000_000);
        assert_eq!(plan[1].end_us, 2_000_000);
    }
}

#[test]
fn calibration_does_not_stretch_waits_or_stationary_jumps() {
    let route = path(&[
        (0, &[0x20]),
        (99_000, &[]),
        (399_000, &[0x41]),
        (499_000, &[0x41, 0x20]),
        (699_000, &[0x41]),
        (899_000, &[]),
    ]);
    let plan = route.plan(101.5).unwrap();
    assert_eq!(
        plan.iter().map(|s| s.end_us).collect::<Vec<_>>(),
        [99_000, 399_000, 500_500, 703_500, 906_500]
    );
    assert_eq!(
        plan.iter().map(|s| s.input.jump).collect::<Vec<_>>(),
        [true, false, false, true, false]
    );
    assert_eq!(plan.last().unwrap().x, -4 * ONE);
    assert!(route.plan(f64::NAN).is_err());
    assert!(route.plan(49.9).is_err());
    assert!(route.plan(150.1).is_err());
}

#[test]
fn changing_waypoint_distance_changes_playback_and_diagonal_speed() {
    let mut value = fixture();
    value["legs"][0]["y"] = (-6_000_000).into();
    let route: TileRoute = serde_json::from_value(value).unwrap();
    let plan = route.plan(100.).unwrap();
    assert_eq!(plan[0].end_us, 750_000);
    assert_eq!((plan[1].input.x, plan[1].input.y), (1, -1));
    assert_eq!(plan[1].end_us, 1_103_553);
}

#[test]
fn four_thousand_turns_and_signed_fractional_positions_do_not_accumulate_clock_error() {
    let mut rec = Recording::default();
    let mut at = 0;
    let mut reference = Vec::new();
    for i in 0..4000 {
        let input = match i % 4 {
            0 => Input::keys(&[0x57, 0x44]),
            1 => Input::keys(&[0x57, 0x44, 0x20]),
            2 => Input::keys(&[0x41]),
            _ => Input::keys(&[0x53, 0x41]),
        };
        rec.sample(input, at);
        at += 35_000 + (i * 403) % 36_521;
        reference.push((at, input));
    }
    rec.sample(Input::default(), at);
    let recorded = rec.finish().unwrap();
    let bytes = serde_json::to_vec(&recorded).unwrap();
    let reloaded: TileRoute = serde_json::from_slice(&bytes).unwrap();
    for rate in [50., 98.7, 100., 107.3, 150.] {
        let plan = reloaded.plan(rate).unwrap();
        assert_eq!(plan.len(), reference.len());
        for (step, &(end, input)) in plan.iter().zip(&reference) {
            assert_eq!(step.input, input);
            assert_eq!(step.end_us, (end as f64 * rate / 100.).round() as u32);
        }
    }
}

#[test]
fn a_missing_walk_or_failed_record_never_becomes_a_route() {
    let mut rec = Recording::default();
    assert!(rec.finish().is_err());
    rec.sample(Input::keys(&[0x57, 0x53, 0x41, 0x44]), 10);
    assert!(rec.finish().is_err());
    rec.sample(Input::keys(&[0x20]), 20);
    rec.sample(Input::default(), 40);
    assert!(rec.finish().is_err());
    rec.sample(Input::keys(&[0x44]), 41);
    assert!(rec.finish().is_err());
    rec.sample(Input::default(), 40);
    assert_eq!(rec.error(), Some(TIMING));
    assert!(rec.finish().is_err());
}

#[test]
fn invalid_paths_cannot_trigger_opaque_inputs_or_unbounded_travel() {
    for legs in [
        json!([]),
        json!([{"x":0,"y":0,"jump":false}]),
        json!([{"x":4000,"y":7000,"jump":false}]),
        json!([{"x":i64::MIN,"y":0,"jump":false}]),
        json!([{"x":1_000_000,"y":0,"jump":false,"holdUs":1}]),
        json!([{"x":1_000_000,"y":0,"jump":false,"keys":[13]}]),
        json!([{"x":1_600_000_000,"y":0,"jump":false},{"x":0,"y":0,"jump":false}]),
        json!([{"x":1_000_000,"y":0,"jump":false},{"x":1_000_000,"y":0,"jump":true,"holdUs":u32::MAX}]),
        json!(vec![json!({"x":0,"y":7000,"jump":true}); MAX_LEGS + 1]),
    ] {
        let value = json!({"origin":VERSION,"legs":legs});
        assert!(!TileRoute::available(&value));
        let route: TileRoute = serde_json::from_value(value).unwrap();
        assert!(route.plan(100.).is_err());
    }
}

#[test]
fn legacy_landmarks_are_preserved_not_interpreted_as_coordinates() {
    let old = json!({"origin":"spawn-tiles-v1","marks":[{"anchor":[0,0],"samples":[[0,0,[55,66,77]]]},{}]});
    let route: TileRoute = serde_json::from_value(old.clone()).unwrap();
    assert!(route.plan(100.).is_err());
    assert!(!TileRoute::available(&old));
    assert_eq!(serde_json::to_value(route).unwrap(), old);
}

#[test]
fn switching_windows_releases_input_without_recording_an_artificial_wait() {
    let mut rec = Recording::default();
    rec.sample(Input::keys(&[0x57]), 500_000);
    rec.suspend(625_000);
    rec.suspend(700_000);
    assert_eq!(rec.finish().unwrap().plan(100.).unwrap()[0].end_us, 125_000);
    rec.sample(Input::default(), 32_000_000);
    rec.sample(Input::keys(&[0x44]), 32_020_000);
    rec.sample(Input::default(), 32_220_000);
    let steps = rec.finish().unwrap().plan(100.).unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[1].input, Input::default());
    assert_eq!(steps[1].end_us, 145_000);
    assert_eq!(steps[2].end_us, 345_000);
    assert_eq!((steps[2].x, steps[2].y), (1_600_000, -1_000_000));
}
