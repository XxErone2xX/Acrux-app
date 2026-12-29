//! X11 and XWayland only. No pointer warps, focus changes or uinput events.
use super::{keycode, Desktop, GameWindow, Target as Geometry};
use crate::game_window::{Event, Size, Target, Window};
use crate::vision::Frame;
use std::cell::Cell;
use x11rb::{
    connection::Connection,
    protocol::{
        composite::{ConnectionExt as _, Redirect},
        xproto::{self, ConnectionExt as _, EventMask, KeyButMask},
    },
    CURRENT_TIME, NONE,
};

#[cfg(test)]
#[path = "linux_window_test.rs"]
mod tests;

pub(crate) struct BoundWindow {
    desktop: Desktop,
    xid: u32,
    pid: u32,
    modifiers: Cell<u16>,
    mapping: Vec<(char, u8, KeyButMask)>,
    redirected: bool,
    pixels: Vec<u8>,
}

impl BoundWindow {
    fn current(&self) -> Option<Geometry> {
        self.desktop.target(self.xid).filter(|t| t.pid == self.pid)
    }

    fn send(&self, event: impl Into<[u8; 32]>) -> bool {
        // An empty event mask sends only to the owner of the destination.
        self.desktop.x11().is_ok_and(|conn| {
            conn.send_event(false, self.xid, EventMask::NO_EVENT, event.into())
                .is_ok_and(|reply| reply.check().is_ok())
        })
    }

    fn key(&self, detail: u8, down: bool, state: KeyButMask) -> bool {
        self.send(xproto::KeyPressEvent {
            response_type: if down {
                xproto::KEY_PRESS_EVENT
            } else {
                xproto::KEY_RELEASE_EVENT
            },
            detail,
            sequence: 0,
            time: CURRENT_TIME,
            root: self.desktop.root,
            event: self.xid,
            child: NONE,
            root_x: 0,
            root_y: 0,
            event_x: 0,
            event_y: 0,
            state,
            same_screen: true,
        })
    }

    fn stroke(&self, key: u8, state: KeyButMask) -> bool {
        self.key(key, true, state) && self.key(key, false, state)
    }

    fn capture(&mut self, target: Geometry) -> Result<(), String> {
        let c = self.desktop.x11()?;
        if !self.redirected {
            c.composite_query_version(0, 4)
                .map_err(|e| e.to_string())?
                .reply()
                .map_err(|e| e.to_string())?;
            c.composite_redirect_window(self.xid, Redirect::AUTOMATIC)
                .map_err(|e| e.to_string())?
                .check()
                .map_err(|e| format!("Sober 창 전용 캡처에 실패했습니다. {e}"))?;
            self.redirected = true;
        }
        // A named pixmap can outlive a resize. Take a new reference each time.
        let pixmap = c.generate_id().map_err(|e| e.to_string())?;
        c.composite_name_window_pixmap(self.xid, pixmap)
            .map_err(|e| e.to_string())?
            .check()
            .map_err(|e| e.to_string())?;
        let pixels = self.desktop.x11_pixels(self.xid, pixmap, target);
        c.free_pixmap(pixmap)
            .map_err(|e| e.to_string())?
            .check()
            .map_err(|e| e.to_string())?;
        self.pixels = pixels?;
        Ok(())
    }
}

impl Window for BoundWindow {
    fn find() -> Result<Target, String> {
        let d = Desktop::new()?;
        let t = d.game().ok_or("Sober 창을 열고 최소화를 해제하세요.")?;
        let GameWindow::X11(id) = t.window else {
            return Err("현재 Sober는 Wayland 창입니다. Sober를 종료한 뒤 Acrux에서 게임 열기를 눌러 XWayland로 시작하세요.".into());
        };
        if t.pid == 0 {
            return Err("Sober 창의 프로세스를 확인할 수 없습니다.".into());
        }
        Ok(Target {
            pid: t.pid,
            id: id.into(),
        })
    }

    fn connect(target: Target) -> Result<Self, String> {
        let desktop = Desktop::new()?;
        let c = desktop.x11()?;
        let setup = c.setup();
        let map = c
            .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        let mut mapping = Vec::new();
        for (i, row) in map
            .keysyms
            .chunks(usize::from(map.keysyms_per_keycode).max(1))
            .enumerate()
        {
            for (index, &symbol) in row.iter().take(2).enumerate() {
                if (32..=126).contains(&symbol) {
                    mapping.push((
                        symbol as u8 as char,
                        setup.min_keycode + i as u8,
                        if index == 0 {
                            KeyButMask::default()
                        } else {
                            KeyButMask::SHIFT
                        },
                    ));
                }
            }
        }
        let window = Self {
            desktop,
            xid: target.id as u32,
            pid: target.pid,
            mapping,
            modifiers: Cell::new(0),
            redirected: false,
            pixels: Vec::new(),
        };
        window.current().ok_or("Sober 창이 변경됐습니다.")?;
        Ok(window)
    }

    fn size(&self) -> Option<Size> {
        let t = self.current()?;
        (t.width.checked_mul(t.height)? <= 32 * 1024 * 1024).then_some((t.width, t.height))
    }
    fn frame(&mut self, size: Size) -> Result<Option<Frame<'_>>, String> {
        let target = self.current().ok_or("Sober 창이 변경됐습니다.")?;
        self.capture(target)?;
        if self.size() != Some(size) {
            return Err("Sober 창이 변경됐습니다.".into());
        }
        Frame::from_snapshot(&self.pixels)
            .map(Some)
            .ok_or_else(|| "Sober 창을 읽지 못했습니다.".into())
    }
    fn shortcut(&self) -> bool {
        let [start, stop] = self.desktop.keys_down([0x72, 0x76]).unwrap_or_default();
        crate::desktop_ui::shortcuts(start, stop)
    }
    fn can_type(&self, ch: char) -> bool {
        self.mapping.iter().any(|v| v.0 == ch)
    }
    fn emit(&self, event: Event) -> bool {
        let target = self.current();
        let releasing = matches!(event, Event::Button(_, _, false) | Event::Key(_, false));
        if target.is_none() && (!releasing || self.desktop.sober_pid(self.xid) != Some(self.pid)) {
            return false;
        }
        let state = KeyButMask::from(self.modifiers.get());
        match event {
            Event::Key(vk, down) => {
                let Some(key) = keycode(vk) else {
                    return false;
                };
                if !self.key((key + 8) as u8, down, state) {
                    return false;
                }
                let mask = match vk {
                    0x10 => 1,
                    0x11 => 4,
                    _ => 0,
                };
                self.modifiers.set(if down {
                    self.modifiers.get() | mask
                } else {
                    self.modifiers.get() & !mask
                });
                true
            }
            Event::SelectAll => self
                .mapping
                .iter()
                .find(|v| v.0 == 'a')
                .is_some_and(|v| self.stroke(v.1, KeyButMask::CONTROL)),
            Event::Type(ch) => self
                .mapping
                .iter()
                .find(|v| v.0 == ch)
                .is_some_and(|v| self.stroke(v.1, v.2)),
            Event::Move(x, y) | Event::Button(x, y, _) => {
                if !releasing && target.is_none_or(|t| x >= t.width || y >= t.height) {
                    return false;
                }
                let event_x = x as i16;
                let event_y = y as i16;
                let root_x = (target.map_or(0, |t| t.x) + x as i32) as i16;
                let root_y = (target.map_or(0, |t| t.y) + y as i32) as i16;
                if let Event::Button(_, _, down) = event {
                    self.send(xproto::ButtonPressEvent {
                        response_type: if down {
                            xproto::BUTTON_PRESS_EVENT
                        } else {
                            xproto::BUTTON_RELEASE_EVENT
                        },
                        detail: 1,
                        sequence: 0,
                        time: CURRENT_TIME,
                        root: self.desktop.root,
                        event: self.xid,
                        child: NONE,
                        root_x,
                        root_y,
                        event_x,
                        event_y,
                        state: if down {
                            state
                        } else {
                            state | KeyButMask::BUTTON1
                        },
                        same_screen: true,
                    })
                } else {
                    self.send(xproto::MotionNotifyEvent {
                        response_type: xproto::MOTION_NOTIFY_EVENT,
                        detail: xproto::Motion::NORMAL,
                        sequence: 0,
                        time: CURRENT_TIME,
                        root: self.desktop.root,
                        event: self.xid,
                        child: NONE,
                        root_x,
                        root_y,
                        event_x,
                        event_y,
                        state,
                        same_screen: true,
                    })
                }
            }
        }
    }
}
