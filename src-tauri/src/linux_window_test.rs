use super::{BoundWindow, Connection, Event, Window, CURRENT_TIME};
use x11rb::{
    protocol::{xproto::*, Event as XEvent},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    COPY_FROM_PARENT,
};

#[test]
#[ignore = "isolated Xvfb display only"]
fn covered_sober_window() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(std::env::var("ACRUX_TEST_XVFB").as_deref(), Ok("1"));
    let (c, screen) = RustConnection::connect(None)?;
    let root = c.setup().roots[screen].root;
    let game = c.generate_id()?;
    let cover = c.generate_id()?;
    let events = EventMask::KEY_PRESS
        | EventMask::KEY_RELEASE
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION;
    for (window, color) in [(game, 0x1050c0), (cover, 0xef1840)] {
        c.create_window(
            COPY_FROM_PARENT as u8,
            window,
            root,
            20,
            20,
            320,
            192,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .background_pixel(color)
                .event_mask(events),
        )?
        .check()?;
    }
    let pid = c.intern_atom(false, b"_NET_WM_PID")?.reply()?.atom;
    c.change_property8(
        PropMode::REPLACE,
        game,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"sober\0Sober\0",
    )?
    .check()?;
    c.change_property32(
        PropMode::REPLACE,
        game,
        pid,
        AtomEnum::CARDINAL,
        &[std::process::id()],
    )?
    .check()?;
    c.map_window(game)?.check()?;
    c.map_window(cover)?.check()?;
    c.set_input_focus(InputFocus::PARENT, cover, CURRENT_TIME)?
        .check()?;
    let before = c.query_pointer(root)?.reply()?;
    let target = BoundWindow::find()?;
    assert_eq!(target.id, u64::from(game));
    let mut bound = BoundWindow::connect(target)?;
    let size = bound.size().unwrap();
    assert_eq!(size, (320, 192));
    // Draw after connecting while another window fully covers the game.
    bound.frame(size)?;
    c.change_window_attributes(
        game,
        &ChangeWindowAttributesAux::new().background_pixel(0x2976fa),
    )?
    .check()?;
    c.clear_area(false, game, 0, 0, 0, 0)?.check()?;
    let frame = bound.frame(size)?.unwrap();
    assert_eq!(frame.pixel(132, 80), [0x29, 0x76, 0xfa]);
    let shown = c
        .get_image(ImageFormat::Z_PIXMAP, root, 152, 100, 1, 1, u32::MAX)?
        .reply()?;
    assert_eq!(&shown.data[..3], &[0x40, 0x18, 0xef]);
    // Exercise the actual preview and worker without a virtual input device.
    let mut worker = crate::game_window::Worker::default();
    {
        let mut state = crate::runtime();
        assert!(!state.input);
        state.macro_settings = serde_json::json!({
            "game_background": true, "ret":{"start_wait":0.0},
            "play":{"pos":[0.4125,0.42], "skip_pos":[0.2,0.2]}
        });
        assert!(state.input_ready());
    }
    crate::game_window::prepare(true)?;
    let preview = crate::game_window::preview()?;
    assert_eq!(&preview[8..12], &[0x29, 0x76, 0xfa, 0xff]);
    {
        let mut state = crate::runtime();
        state.return_play = Some(crate::server_check::Play::new(&state.macro_settings, false));
        state.returning_until = crate::now() + 10.;
    }
    while c.poll_for_event()?.is_some() {}
    assert!(worker.step());
    for event in [
        Event::Key(0x57, true),
        Event::Key(0x57, false),
        Event::SelectAll,
        Event::Type('A'),
    ] {
        assert!(bound.emit(event));
    }
    let after = c.query_pointer(root)?.reply()?;
    assert_eq!((before.root_x, before.root_y), (after.root_x, after.root_y));
    assert_eq!(c.get_input_focus()?.reply()?.focus, cover);
    let mut received = Vec::new();
    while let Some(event) = c.poll_for_event()? {
        match event {
            XEvent::MotionNotify(e) => {
                assert_eq!((e.event, e.event_x, e.event_y), (game, 132, 80));
                received.push(6);
            }
            XEvent::ButtonPress(e) | XEvent::ButtonRelease(e) => {
                assert_eq!((e.event, e.event_x, e.event_y), (game, 132, 80));
                received.push(e.response_type & 127);
            }
            XEvent::KeyPress(e) | XEvent::KeyRelease(e) => {
                assert_eq!(e.event, game);
                received.push(e.response_type & 127);
            }
            _ => {}
        }
    }
    assert_eq!(received, [6, 4, 5, 2, 3, 2, 3, 2, 3]);
    {
        let mut state = crate::runtime();
        state.return_play = Some(crate::server_check::Play::new(&state.macro_settings, true));
    }
    assert!(bound.emit(Event::Key(0x57, true)));
    c.unmap_window(game)?.check()?;
    assert!(!bound.emit(Event::Key(0x41, true)));
    assert!(bound.emit(Event::Key(0x57, false)));
    assert!(worker.step());
    assert!(!crate::runtime().phase().active());
    assert!(!worker.step());
    c.map_window(game)?.check()?;
    c.change_property32(
        PropMode::REPLACE,
        game,
        pid,
        AtomEnum::CARDINAL,
        &[std::process::id() + 1],
    )?
    .check()?;
    assert!(bound.size().is_none());
    assert!(!bound.emit(Event::Key(0x57, true)));
    assert!(!bound.emit(Event::Key(0x57, false)));
    assert!(bound.frame(size).is_err());
    Ok(())
}
