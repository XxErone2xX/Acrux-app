use super::*;
use crate::trail::Recording;

type Stroke = (i8, i8, bool, u64);

fn record(inputs: &[Stroke], percent: f64) -> Vec<Segment> {
    let mut rec = Recording::default();
    let mut now = 0;
    for &(x, y, jump, us) in inputs {
        rec.sample(Input { x, y, jump }, now);
        now += us;
    }
    rec.sample(Input::default(), now);
    rec.finish().unwrap().plan(percent).unwrap()
}

const NORTH: Stroke = (0, -1, false, 1_000_000);
const EAST: Stroke = (1, 0, false, 1_000_000);
const WAIT: Stroke = (0, 0, false, 310_000);

#[test]
fn trims_only_two_minor_tiles_on_both_sides_of_a_long_corner() {
    let plan = record(&[NORTH, EAST], 100.);
    let (p, s) = shorten(&plan, 100.).unwrap();
    assert_eq!(plan, record(&[NORTH, EAST], 100.));
    assert_eq!(
        s,
        Shortcut {
            backtracks: 0,
            corners: 1,
            saved_ms: 146
        }
    );
    assert_eq!(
        p.iter().map(|v| (v.x, v.y, v.end_us)).collect::<Vec<_>>(),
        [
            (0, -6 * ONE, 750_000),
            (2 * ONE, -8 * ONE, 1_103_553),
            (8 * ONE, -8 * ONE, 1_853_553)
        ]
    );
    assert_eq!(
        p[1].input,
        Input {
            x: 1,
            y: -1,
            jump: false
        }
    );
}

#[test]
fn a_brief_key_overlap_counts_toward_the_two_tile_limit() {
    for (x, y) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        let horizontal = (x, 0, false, 1_000_000);
        let vertical = (0, y, false, 1_000_000);
        for (first, last) in [(horizontal, vertical), (vertical, horizontal)] {
            let original = record(&[first, (x, y, false, 125_000), last], 100.);
            let (p, s) = shorten(&original, 100.).unwrap();
            assert_eq!(p.len(), 3);
            assert_eq!(p[1].x - p[0].x, i64::from(x) * 2 * ONE);
            assert_eq!(p[1].y - p[0].y, i64::from(y) * 2 * ONE);
            assert_eq!((p[2].x, p[2].y), (original[2].x, original[2].y));
            assert_eq!(
                s,
                Shortcut {
                    corners: 1,
                    backtracks: 0,
                    saved_ms: 94
                }
            );
            for turn in [
                (x, y, true, 125_000),
                (-x, y, false, 125_000),
                (x, y, false, 400_000),
            ] {
                assert!(shorten(&record(&[first, turn, last], 100.), 100.).is_none());
            }
        }
    }
}

#[test]
fn retracing_removes_only_the_overlap_even_when_passing_the_start() {
    let south = (0, 1, false, 250_000);
    for (strokes, net, saved_ms) in [
        ([NORTH, south], (0, -1, false, 750_000), 500),
        (
            [(0, -1, false, 250_000), (0, 1, false, 1_000_000)],
            (0, 1, false, 750_000),
            500,
        ),
        (
            [(1, -1, false, 800_000), (-1, 1, false, 300_000)],
            (1, -1, false, 500_000),
            600,
        ),
    ] {
        let (plan, s) = shorten(&record(&strokes, 100.), 100.).unwrap();
        assert_eq!(plan, record(&[net], 100.));
        assert_eq!(
            s,
            Shortcut {
                backtracks: 1,
                corners: 0,
                saved_ms
            }
        );
    }
}

#[test]
fn nested_retracing_can_expose_an_earlier_corner_but_never_an_empty_walk() {
    let west = (-1, 0, false, 1_000_000);
    let south = (0, 1, false, 1_000_000);
    let p = record(&[NORTH, EAST, west, south], 100.);
    assert!(shorten(&p, 100.).is_none());
    let p = record(&[NORTH, EAST, west, south, WAIT, EAST], 100.);
    assert!(shorten(&p, 100.).is_none());
    let p = record(&[NORTH, EAST, west, south, west, south], 100.);
    let (short, s) = shorten(&p, 100.).unwrap();
    assert_eq!((s.backtracks, s.corners, s.saved_ms), (2, 1, 4146));
    assert_eq!(
        short,
        shorten(&record(&[west, south], 100.), 100.).unwrap().0
    );
}

#[test]
fn never_cuts_across_a_jump_or_wait_or_creates_a_tiny_remainder() {
    for input in [
        vec![NORTH, WAIT, EAST],
        vec![NORTH, (0, 0, true, 123_000), EAST],
        vec![NORTH, (1, 0, true, 1_000_000)],
        vec![NORTH, (0, 1, true, 900_000)],
        vec![(0, -1, false, 281_250), EAST],
        vec![NORTH, (0, 1, false, 940_000)],
        vec![NORTH, (1, -1, false, 250_000), WAIT, EAST],
    ] {
        assert!(shorten(&record(&input, 100.), 100.).is_none(), "{input:?}");
    }
}

fn protected(plan: &[Segment]) -> Vec<(Input, i64, i64, u32)> {
    let mut start = 0;
    plan.iter()
        .filter_map(|v| {
            let us = v.end_us - start;
            start = v.end_us;
            (v.input.jump || !v.input.moving()).then_some((v.input, v.x, v.y, us))
        })
        .collect()
}

#[test]
fn scaled_zigzags_preserve_signed_targets_and_all_jump_and_wait_durations() {
    for percent in [50., 100., 103.2, 150.] {
        let input = [
            NORTH,
            EAST,
            NORTH,
            WAIT,
            (0, 0, true, 245_000),
            (-1, 1, true, 334_567),
            (-1, 0, false, 900_000),
            (1, 0, false, 300_000),
            (0, 1, false, 391_000),
        ];
        let original = record(&input, percent);
        let (p, s) = shorten(&original, percent).unwrap();
        // At 50% the last turn would leave only 70.5 ms of straight movement.
        assert_eq!(
            (s.backtracks, s.corners),
            (1, if percent == 50. { 2 } else { 3 })
        );
        assert_eq!(protected(&p), protected(&original));
        assert_eq!(
            p.last().map(|v| (v.x, v.y)),
            original.last().map(|v| (v.x, v.y))
        );
        assert!(p.windows(2).all(|a| a[1].end_us > a[0].end_us));
        assert_eq!(
            s.saved_ms,
            (original.last().unwrap().end_us - p.last().unwrap().end_us) / 1000
        );
        assert_eq!(shorten(&original, percent), Some((p, s)));
    }
}

#[test]
fn many_diagonals_share_one_clock_instead_of_rounding_each_deadline_increment() {
    let mut inputs = [NORTH, EAST, WAIT].repeat(100);
    inputs.pop();
    let original = record(&inputs, 100.);
    let (plan, stats) = shorten(&original, 100.).unwrap();
    assert_eq!(stats.corners, 100);
    assert_eq!(protected(&plan), protected(&original));
    let expected = 100. * (1_500_000. + 250_000. * std::f64::consts::SQRT_2) + 99. * 310_000.;
    assert_eq!(plan.last().unwrap().end_us, expected.round() as u32);
}

#[test]
fn never_expands_a_full_input_packet_past_the_step_limit() {
    let mut input = vec![NORTH, EAST];
    for i in 2..MAX_LEGS {
        input.push(if i % 2 == 0 {
            (0, -1, false, 60_000)
        } else {
            (1, 0, false, 60_000)
        });
    }
    let p = record(&input, 100.);
    assert_eq!(p.len(), MAX_LEGS);
    assert!(shorten(&p, 100.).is_none());
    input.pop();
    let (p, s) = shorten(&record(&input, 100.), 100.).unwrap();
    assert_eq!(p.len(), MAX_LEGS);
    assert_eq!(s.corners, 1);
}
