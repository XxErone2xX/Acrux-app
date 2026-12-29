use super::*;
use crate::trail::TileRoute;
use serde_json::json;

fn terrain(height: u8) -> Terrain {
    Terrain::parse(
        &json!({"origin":VERSION,"reviewed":[{"from":[0,-2],"to":[0,-3],"height":height}]})
            .to_string(),
    )
    .unwrap()
}

fn plan() -> Vec<Segment> {
    let route: TileRoute = serde_json::from_value(crate::trail::fixture()).unwrap();
    route.plan(100.).unwrap()
}

#[test]
fn checked_in_catalog_has_one_valid_entry_per_directed_neighbor() {
    assert!(Terrain::parse(DATA).is_some());
    let item = json!({"from":[0,0],"to":[1,-1],"height":0});
    for bad in [
        json!([item, item]),
        json!([{"from":[1,1],"to":[1,1],"height":1}]),
        json!([{"from":[1,1],"to":[3,1],"height":0}]),
        json!([{"from":[-2400,0],"to":[-2401,0],"height":2}]),
        json!([{"from":[1,0],"to":[0,1],"height":3}]),
        json!([{"from":[1,0],"to":[0,1],"height":-1}]),
        json!([{"from":[1,0],"to":[0,1],"height":0,"trace":[]}]),
    ] {
        assert!(Terrain::parse(&json!({"origin":VERSION,"reviewed":bad}).to_string()).is_none());
    }
    assert!(Terrain::parse(&json!({"origin":"old","reviewed":[item]}).to_string()).is_none());
    assert!(Terrain::parse(&json!({"id":"test","tiles":[item]}).to_string()).is_none());
}

#[test]
fn one_way_height_inserts_a_single_jump_and_preserves_the_remaining_clock() {
    let p = plan();
    assert!(matches!(terrain(FLAT).apply(&p, true), Decision::Unchanged));
    assert!(matches!(
        terrain(BLOCKED).apply(&p, true),
        Decision::Original
    ));
    assert!(matches!(terrain(JUMP).apply(&p, false), Decision::Original));
    let Decision::Jump(walk) = terrain(JUMP).apply(&p, true) else {
        panic!()
    };
    assert_eq!(
        walk.iter()
            .map(|s| (s.input.jump, s.end_us))
            .collect::<Vec<_>>(),
        [
            (false, 250_000),
            (true, 375_000),
            (false, 1_000_000),
            (false, 1_250_000)
        ]
    );
    assert_eq!(&walk[2..], p);
    assert_eq!(walk[1].y, -3 * ONE);
    assert!(matches!(
        terrain(JUMP).apply(&walk, true),
        Decision::Unchanged
    ));
    let up = Terrain(BTreeMap::from([(([0, -3], [0, -2]), BLOCKED)]));
    assert!(matches!(up.apply(&p, true), Decision::Unchanged));
}

#[test]
fn checked_diagonal_blocks_only_the_shortcut_and_keeps_the_recorded_path() {
    let original = plan();
    let (shorter, _) = crate::trail::shortcut::shorten(&original, 100.).unwrap();
    let map = Terrain(BTreeMap::from([(([0, -6], [1, -7]), BLOCKED)]));
    assert!(matches!(map.apply(&shorter, true), Decision::Original));
    assert!(matches!(map.apply(&original, true), Decision::Unchanged));
    assert_eq!(original, plan());
}

#[test]
fn fractional_signed_steps_stay_adjacent_and_keep_the_last_deadline() {
    for scale in [50., 103.2, 150.] {
        let mut rec = crate::trail::Recording::default();
        for (i, (x, y)) in [
            (1, 0),
            (-1, -1),
            (-1, 0),
            (1, 1),
            (0, -1),
            (1, -1),
            (-1, 1),
            (0, 0),
        ]
        .into_iter()
        .enumerate()
        {
            rec.sample(Input { x, y, jump: false }, i as u64 * 413_577);
        }
        let mut start = SPAWN;
        for end in rec.finish().unwrap().plan(scale).unwrap() {
            let mut last = start;
            for ((from, to), a, b) in crossings(start, end) {
                assert!(Tile {
                    from,
                    to,
                    height: FLAT
                }
                .valid());
                assert_eq!(last, a);
                assert!(b.end_us > a.end_us);
                last = b;
            }
            assert_eq!(last, end);
            start = end;
        }
    }
}

#[test]
fn cannot_add_a_too_short_jump_or_drop_a_jump_the_player_recorded() {
    let mut p = plan();
    p[0].end_us = 500_000;
    assert!(matches!(terrain(JUMP).apply(&p, true), Decision::Original));
    p[0].input.jump = true;
    assert!(matches!(terrain(FLAT).apply(&p, true), Decision::Unchanged));
    assert!(matches!(terrain(JUMP).apply(&p, true), Decision::Unchanged));
}
