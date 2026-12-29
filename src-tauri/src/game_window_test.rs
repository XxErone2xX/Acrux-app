use super::*;
use crate::{vision::Point, Navigation};
use std::cell::RefCell;

const SIZE: Size = (320, 200);

#[derive(Default)]
struct Probe {
    events: RefCell<Vec<Event>>,
    reject: Option<Event>,
}
impl Window for Probe {
    fn find() -> Result<Target, String> {
        unreachable!()
    }
    fn connect(_: Target) -> Result<Self, String> {
        unreachable!()
    }
    fn size(&self) -> Option<Size> {
        Some(SIZE)
    }
    fn frame(&mut self, _: Size) -> Result<Option<Frame<'_>>, String> {
        Ok(Frame::new(&[0; 4], 1, 1, 4, 4, false))
    }
    fn shortcut(&self) -> bool {
        false
    }
    fn can_type(&self, ch: char) -> bool {
        ch.is_ascii()
    }
    fn emit(&self, event: Event) -> bool {
        if self.reject == Some(event) {
            return false;
        }
        self.events.borrow_mut().push(event);
        true
    }
}

#[test]
fn opt_in_keeps_manual_recording_in_the_foreground_and_pins_the_session() {
    let mut state = Runtime::default();
    assert!(!state.window_mode());
    let mut config = state.macro_config();
    config["game_background"] = true.into();
    state.macro_settings = config;
    let navigation = Navigation::routes(&state.macro_config()).unwrap();
    state.job = Some(navigation.desktop_record(0, now()).unwrap());
    assert!(state.window_mode() && !state.window_job());
    state.job = None;
    state.returning_until = now() + 10.;
    let key = Target { pid: 12, id: 25 };
    state.window_target = Some(key);
    assert!(state.owns(state.generation, key));
    let mut legacy = serde_json::json!({});
    state.validate_window_mode(&mut legacy).unwrap();
    assert_eq!(legacy["game_background"], true);
    let mut off = serde_json::json!({"game_background":false});
    assert!(state.validate_window_mode(&mut off).is_err());
    assert!(!state.owns(state.generation.wrapping_add(1), key));
    assert!(!state.owns(state.generation, Target { pid: 13, ..key }));
    assert!(!state.owns(state.generation, Target { id: 26, ..key }));
    state.stop("test");
    assert!(state.window_target.is_none());
    assert!(state.window_mode());
    state.validate_window_mode(&mut off).unwrap();
}

#[test]
fn stale_pixels_and_out_of_window_coordinates_cannot_trigger_input() {
    let mut probe = Probe::default();
    assert!(frame_ready(&mut probe, SIZE, |_| panic!("stale frame")).is_err());
    for point in [Point(-0.1, 0.5), Point(1., 0.5), Point(0., f64::NAN)] {
        assert!(!send(
            &probe,
            SIZE,
            1,
            GameInput::Motion(Motion::Tap(point, 0)),
            || true
        ));
    }
    assert!(!send(
        &probe,
        (319, 200),
        1,
        GameInput::Motion(Motion::Tap(Point(0.5, 0.5), 0)),
        || true
    ));
    assert!(probe.events.borrow().is_empty());
}

#[test]
fn stop_during_a_click_releases_only_the_pressed_button() {
    let probe = Probe::default();
    let input = || GameInput::Motion(Motion::Tap(Point(0.5, 0.75), 1000));
    assert!(!send(&probe, SIZE, 1, input(), || probe
        .events
        .borrow()
        .is_empty()));
    assert_eq!(probe.events.take(), [Event::Move(160, 150)]);
    assert!(!send(&probe, SIZE, 1, input(), || probe
        .events
        .borrow()
        .len()
        < 2));
    assert_eq!(
        probe.events.take(),
        [
            Event::Move(160, 150),
            Event::Button(160, 150, true),
            Event::Button(160, 150, false)
        ]
    );
}

#[test]
fn cancellation_and_rejected_keys_unwind_in_reverse_order() {
    let mut probe = Probe::default();
    let chord = || GameInput::Motion(Motion::Keys(&[0x57, 0x44, 0x20], 5000));
    let before_jump = [
        Event::Key(0x57, true),
        Event::Key(0x44, true),
        Event::Key(0x44, false),
        Event::Key(0x57, false),
    ];
    assert!(!send(&probe, SIZE, 1, chord(), || probe
        .events
        .borrow()
        .len()
        < 2));
    assert_eq!(probe.events.take(), before_jump);
    probe.reject = Some(Event::Key(0x20, true));
    assert!(!send(&probe, SIZE, 1, chord(), || true));
    assert_eq!(probe.events.take(), before_jump);
}

#[test]
fn unsupported_text_and_chat_shortcuts_do_not_clear_the_field() {
    let probe = Probe::default();
    for text in ["a/b", "abc\n", "abc한글"] {
        assert!(!send(
            &probe,
            SIZE,
            1,
            GameInput::Text {
                text: text.into(),
                submit: true
            },
            || true
        ));
    }
    assert!(!send(
        &probe,
        SIZE,
        1,
        GameInput::Motion(Motion::Keys(&[0xbf], 0)),
        || true
    ));
    assert!(probe.events.borrow().is_empty());
}
