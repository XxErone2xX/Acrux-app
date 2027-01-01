use crate::{
    runtime,
    vision::{Frame, Point},
    GameInput, Motion,
};
use std::{
    collections::BTreeSet,
    io,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Window {
    pid: i32,
    id: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
extern "C" {
    fn acrux_notification_permission();
    fn acrux_update_notification(text: *const std::ffi::c_char);
    fn acrux_window(out: *mut Window, front: bool) -> bool;
    fn acrux_focus(pid: i32) -> bool;
    fn acrux_access(request: u32) -> u32;
    fn acrux_snapshot(target: Window, rgba: *mut u8, w: usize, h: usize) -> bool;
    fn acrux_cursor(x: *mut f64, y: *mut f64);
    fn acrux_pressed(key: u16) -> bool;
    fn acrux_route_pressed(key: u16) -> bool;
    fn acrux_left() -> bool;
    fn acrux_key(pid: i32, id: u32, key: u16, down: bool) -> bool;
    fn acrux_mouse(pid: i32, id: u32, kind: i32, x: f64, y: f64, delta_y: i32) -> bool;
    fn acrux_select_all(pid: i32, id: u32) -> bool;
    fn acrux_text(pid: i32, id: u32, text: *const u16, n: usize) -> bool;
}
pub fn request_notifications() {
    unsafe { acrux_notification_permission() }
}
pub fn notify_update(_: &tauri::AppHandle, text: &str) {
    if let Ok(message) = std::ffi::CString::new(text) {
        unsafe { acrux_update_notification(message.as_ptr()) }
    }
}
fn window(front: bool) -> Option<Window> {
    let mut w = Window::default();
    (unsafe { acrux_window(&mut w, front) }
        && w.w >= 1.
        && w.h >= 1.
        && w.w <= 16384.
        && w.h <= 16384.)
        .then_some(w)
}
pub fn game_available() -> bool {
    window(false).is_some()
}
pub fn geometry() -> Option<(usize, usize)> {
    window(false).map(|w| (w.w as usize, w.h as usize))
}
fn permissions(request: u32) -> crate::mac_access::Access {
    let access = crate::mac_access::Access::from_mask(unsafe { acrux_access(request) });
    let mut state = runtime();
    state.capture = access.capture;
    state.input = access.input;
    access
}

pub fn access_action(action: &str) -> Result<crate::mac_access::Access, String> {
    let request = match action {
        "status" => 0,
        "capture" => 1,
        "input" => 2,
        "monitor" => 4,
        "screenSettings" | "inputSettings" | "monitorSettings" | "reveal" => {
            let mut cmd = std::process::Command::new("/usr/bin/open");
            if action == "reveal" {
                let exe = std::env::current_exe().map_err(|_| "실행 중인 앱을 찾지 못했습니다.")?;
                let bundle = exe
                    .ancestors()
                    .find(|p| p.extension().is_some_and(|ext| ext == "app"))
                    .ok_or("실행 중인 앱 번들을 찾지 못했습니다.")?;
                cmd.arg("-R").arg(bundle);
            } else {
                cmd.arg(if action == "screenSettings" {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
                } else if action == "monitorSettings" {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
                } else {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
                });
            }
            if !cmd.status().is_ok_and(|status| status.success()) {
                return Err("시스템 설정 또는 Finder를 열지 못했습니다.".into());
            }
            0
        }
        _ => return Err("알 수 없는 권한 작업입니다.".into()),
    };
    Ok(permissions(request))
}

pub fn check_input() -> Result<(), &'static str> {
    permissions(0).require(true)
}

pub fn check_route_input() -> Result<(), &'static str> {
    permissions(0).require_route_input()
}

fn active_permissions() -> Result<(), &'static str> {
    let (input_only, recording) = {
        let state = runtime();
        (
            state.standalone_route(),
            state.job.as_ref().is_some_and(|job| job.record_job()),
        )
    };
    if recording {
        permissions(0).require_recording()
    } else if input_only {
        check_route_input()
    } else {
        check_input()
    }
}

pub fn focus_game() -> Result<(), String> {
    active_permissions()?;
    activate_game()
}

pub fn focus_route() -> Result<(), String> {
    check_route_input()?;
    activate_game()
}

pub fn focus_recording() -> Result<(), String> {
    permissions(0).require_recording()?;
    activate_game()
}

pub fn focus_for_preview() -> Result<(), String> {
    permissions(0).require(false)?;
    activate_game()
}

fn activate_game() -> Result<(), String> {
    let w = window(false).ok_or("Roblox 창을 열어 주세요.")?;
    if window(true).is_none() {
        unsafe {
            acrux_focus(w.pid);
        }
    }
    for _ in 0..20 {
        if window(true).is_some_and(|target| target.id == w.id) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err("Roblox 창을 활성화하지 못했습니다.".into())
}
// The preview and the worker share a single ScreenCaptureKit filter.
static CAPTURE: Mutex<()> = Mutex::new(());
fn capture(w: Window, pixels: &mut Vec<u8>) -> Result<(), String> {
    let _guard = CAPTURE
        .lock()
        .map_err(|_| "화면 캡처 중 오류가 발생했습니다.")?;
    let (width, height) = (w.w as usize, w.h as usize);
    let len = width * height * 4;
    if len > 256 * 1024 * 1024 {
        return Err("게임 화면이 너무 큽니다.".into());
    }
    pixels.resize(8 + len, 0);
    pixels[..4].copy_from_slice(&(width as u32).to_le_bytes());
    pixels[4..8].copy_from_slice(&(height as u32).to_le_bytes());
    if !unsafe { acrux_snapshot(w, pixels[8..].as_mut_ptr(), width, height) } {
        permissions(0).require(false)?;
        return Err("Roblox 화면을 읽지 못했습니다. 게임 창이 화면에 보이는지 확인하세요.".into());
    }
    Ok(())
}
pub fn snapshot() -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    capture(window(true).ok_or("Roblox 창을 활성화하세요.")?, &mut bytes)?;
    Ok(bytes)
}
pub(crate) fn route_frame(read: impl FnOnce(&Frame<'_>)) -> Option<()> {
    if !permissions(0).capture {
        return None;
    }
    let w = window(true)?;
    let mut bytes = Vec::new();
    capture(w, &mut bytes).ok()?;
    window(true)
        .filter(|next| next.id == w.id && next.pid == w.pid && next.w == w.w && next.h == w.h)?;
    Some(read(&Frame::from_snapshot(&bytes)?))
}
pub fn open_game() -> Result<(), String> {
    if game_available() {
        return activate_game();
    }
    open("roblox://placeId=15532962292")
}
pub(crate) fn open(url: &str) -> Result<(), String> {
    let result = std::process::Command::new("/usr/bin/open")
        .arg(url)
        .status()
        .map_err(|e| e.to_string())?;
    if result.success() {
        Ok(())
    } else {
        Err("Roblox를 열 수 없습니다.".into())
    }
}
pub fn rejoin(url: &str, generation: i32) -> Result<(), String> {
    if runtime().generation != generation {
        return Err("서버 복귀가 취소됐습니다.".into());
    }
    open(url)
}

fn code(v: u16) -> Option<u16> {
    Some(match v {
        0x41 => 0,
        0x53 => 1,
        0x44 => 2,
        0x46 => 3,
        0x48 => 4,
        0x47 => 5,
        0x5a => 6,
        0x58 => 7,
        0x43 => 8,
        0x56 => 9,
        0x42 => 11,
        0x51 => 12,
        0x57 => 13,
        0x45 => 14,
        0x52 => 15,
        0x59 => 16,
        0x54 => 17,
        0x31 => 18,
        0x32 => 19,
        0x33 => 20,
        0x34 => 21,
        0x36 => 22,
        0x35 => 23,
        0x39 => 25,
        0x37 => 26,
        0x38 => 28,
        0x30 => 29,
        0x4f => 31,
        0x55 => 32,
        0x49 => 34,
        0x50 => 35,
        0x0d => 36,
        0x4c => 37,
        0x4a => 38,
        0x4b => 40,
        0x4e => 45,
        0x4d => 46,
        0x09 => 48,
        0x20 => 49,
        0x08 => 51,
        0x1b => 53,
        0x10 => 56,
        0x11 => 59,
        0x25 => 123,
        0x27 => 124,
        0x28 => 125,
        0x26 => 126,
        _ => return None,
    })
}
fn shortcut() -> bool {
    unsafe { crate::desktop_ui::shortcuts(acrux_pressed(99), acrux_pressed(98)) }
}

use crate::game_window::{Event, Size, Target};

pub(crate) struct BoundWindow {
    target: Target,
    pixels: Vec<u8>,
}

impl BoundWindow {
    fn current(&self) -> Option<Window> {
        window(false).filter(|w| w.id as u64 == self.target.id && w.pid as u32 == self.target.pid)
    }
}

impl crate::game_window::Window for BoundWindow {
    fn find() -> Result<Target, String> {
        let w = window(false).ok_or("Roblox 창을 열고 최소화를 해제하세요.")?;
        Ok(Target {
            pid: w.pid as u32,
            id: w.id.into(),
        })
    }

    fn connect(target: Target) -> Result<Self, String> {
        let bound = Self {
            target,
            pixels: Vec::new(),
        };
        bound.current().ok_or("Roblox 창이 변경됐습니다.")?;
        Ok(bound)
    }

    fn size(&self) -> Option<Size> {
        let w = self.current()?;
        Some((w.w as usize, w.h as usize))
    }

    fn frame(&mut self, size: Size) -> Result<Option<Frame<'_>>, String> {
        let w = self.current().ok_or("Roblox 창이 변경됐습니다.")?;
        capture(w, &mut self.pixels)?;
        if self.size() != Some(size) {
            return Err("Roblox 창이 변경됐습니다.".into());
        }
        Frame::from_snapshot(&self.pixels)
            .map(Some)
            .ok_or_else(|| "Roblox 창을 읽지 못했습니다.".into())
    }

    fn shortcut(&self) -> bool {
        shortcut()
    }

    fn emit(&self, event: Event) -> bool {
        let pid = self.target.pid as i32;
        let id = self.target.id as u32;
        // The native side checks the bundle even for releases after minimization.
        let w = self.current();
        if w.is_none() && !matches!(event, Event::Key(_, false) | Event::Button(_, _, false)) {
            return false;
        }
        unsafe {
            match event {
                Event::Key(vk, down) => code(vk).is_some_and(|key| acrux_key(pid, id, key, down)),
                Event::SelectAll => acrux_select_all(pid, id),
                Event::Type(ch) => {
                    let mut buf = [0; 2];
                    let units = ch.encode_utf16(&mut buf);
                    acrux_text(pid, id, units.as_ptr(), units.len())
                }
                Event::Move(x, y) | Event::Button(x, y, _) => {
                    let kind = match event {
                        Event::Move(..) => 5,
                        Event::Button(_, _, true) => 0,
                        _ => 1,
                    };
                    let w = w.unwrap_or_default();
                    acrux_mouse(pid, id, kind, w.x + x as f64, w.y + y as f64, 0)
                }
            }
        }
    }
}

struct Input {
    window: Window,
    generation: i32,
    held: BTreeSet<u16>,
}
impl Input {
    fn valid(&self) -> bool {
        runtime().input_current(self.generation)
            && window(true).is_some_and(|w| {
                w.id == self.window.id
                    && w.pid == self.window.pid
                    && w.x == self.window.x
                    && w.y == self.window.y
                    && w.w == self.window.w
                    && w.h == self.window.h
            })
    }
    fn wait(&self, ms: u32) -> bool {
        let end = Instant::now() + Duration::from_millis(ms.into());
        while Instant::now() < end {
            if shortcut() || !self.valid() {
                return false;
            }
            thread::sleep(
                end.saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(15)),
            );
        }
        self.valid()
    }
    fn key(&mut self, v: u16, down: bool) -> bool {
        let Some(k) = code(v) else {
            return false;
        };
        if (down && !self.valid()) || !unsafe { acrux_key(self.window.pid, 0, k, down) } {
            return false;
        }
        if down {
            self.held.insert(k);
        } else {
            self.held.remove(&k);
        }
        true
    }
    fn release(&mut self) {
        for k in std::mem::take(&mut self.held) {
            unsafe {
                acrux_key(self.window.pid, 0, k, false);
            }
        }
    }
    fn click(&self, point: Point, right: bool, ms: u32) -> bool {
        if !self.valid() || !(0. ..1.).contains(&point.0) || !(0. ..1.).contains(&point.1) {
            return false;
        }
        let (x, y) = (
            self.window.x + point.0 * self.window.w,
            self.window.y + point.1 * self.window.h,
        );
        let kind = if right { 2 } else { 0 };
        if !unsafe { acrux_mouse(self.window.pid, 0, 5, x, y, 0) }
            || !self.wait(25)
            || !unsafe { acrux_mouse(self.window.pid, 0, kind, x, y, 0) }
        {
            return false;
        }
        let ok = self.wait(ms);
        let released = unsafe { acrux_mouse(self.window.pid, 0, kind + 1, x, y, 0) };
        ok && released
    }
    fn send(&mut self, input: GameInput) -> bool {
        if !self.valid() {
            return false;
        }
        match input {
            GameInput::Tap(tap) => self.click(
                Point(tap.x as f64 / self.window.w, tap.y as f64 / self.window.h),
                false,
                tap.duration.as_millis() as u32,
            ),
            GameInput::Text { text, submit } => {
                if text.contains('/')
                    || text.chars().any(char::is_control)
                    || text.encode_utf16().count() > 8192
                    || !unsafe { acrux_select_all(self.window.pid, 0) }
                    || !self.wait(35)
                    || !self.key(0x08, true)
                    || !self.key(0x08, false)
                    || !self.wait(25)
                {
                    return false;
                }
                let started = Instant::now();
                for ch in text.chars() {
                    let mut buffer = [0; 2];
                    let units = ch.encode_utf16(&mut buffer);
                    if started.elapsed() > Duration::from_secs(12)
                        || !self.valid()
                        || !unsafe { acrux_text(self.window.pid, 0, units.as_ptr(), units.len()) }
                        || !self.wait(15)
                    {
                        return false;
                    }
                }
                !submit || (self.key(0x0d, true) && self.key(0x0d, false))
            }
            GameInput::Motion(motion) => match motion {
                Motion::Tap(p, ms) => self.click(p, false, ms),
                Motion::Keys(keys, ms) => {
                    let mut ok = keys.iter().all(|k| self.key(*k, true)) && self.wait(ms);
                    for k in keys.iter().rev() {
                        if code(*k).is_some_and(|k| self.held.contains(&k)) {
                            ok &= self.key(*k, false);
                        }
                    }
                    ok
                }
                Motion::Walk(plan, None) => {
                    let (w, generation) = (self.window, self.generation);
                    crate::trail::desktop::drive(
                        &plan,
                        generation,
                        || {
                            !shortcut()
                                && runtime().input_current(generation)
                                && window(true).is_some_and(|next| {
                                    next.id == w.id && next.w == w.w && next.h == w.h
                                })
                        },
                        |vk, down| self.key(vk, down),
                    )
                }
                _ => false,
            },
        }
    }
}
fn cursor(w: Window) -> Point {
    let (mut x, mut y) = (0., 0.);
    unsafe {
        acrux_cursor(&mut x, &mut y);
    }
    Point((x - w.x) / w.w, (y - w.y) / w.h)
}
pub fn start() -> io::Result<()> {
    permissions(0);
    thread::Builder::new()
        .name("acrux-macos".into())
        .spawn(|| {
            let mut stateful: Option<Input> = None;
            let mut pixels = Vec::new();
            let mut arrive = false;
            let mut skip = false;
            let mut last_access = Instant::now();
            let mut failed_captures = 0;
            let mut window_worker = crate::game_window::Worker::default();
            loop {
                if let Some(done) = crate::background::quit_request() {
                    if let Some(mut last) = stateful.take() {
                        last.release();
                    }
                    let _ = done.send(());
                    return;
                }
                let (phase, generation) = {
                    let s = runtime();
                    (s.phase(), s.generation)
                };
                let safe_down = unsafe { acrux_pressed(40) };
                let w = if phase.active() || safe_down || !crate::background::resident() {
                    window(true)
                } else {
                    None
                };
                if stateful.as_ref().is_some_and(|s| {
                    s.generation != generation
                        || !phase.active()
                        || w.is_none_or(|w| w.id != s.window.id || w.pid != s.window.pid)
                }) {
                    if let Some(mut last) = stateful.take() {
                        last.release();
                    }
                }
                let k = safe_down && w.is_some();
                if k && !skip {
                    crate::biome::skip_safe();
                }
                skip = k;
                if shortcut() {
                    continue;
                }
                let pressed = phase == crate::Phase::Recording && w.is_some()
                    && unsafe { acrux_route_pressed(97) };
                let finish = pressed && !arrive;
                arrive = pressed;
                if !phase.active() {
                    window_worker = crate::game_window::Worker::default();
                    pixels = Vec::new();
                    thread::sleep(Duration::from_millis(35));
                    continue;
                }
                if last_access.elapsed() >= Duration::from_secs(1) {
                    last_access = Instant::now();
                    if let Err(error) = active_permissions() {
                        let mut state = runtime();
                        if state.input_current(generation) {
                            state.stop(error);
                            state.record();
                        }
                        continue;
                    }
                }
                if window_worker.step() {
                    pixels = Vec::new();
                    continue;
                }
                let Some(w) = w else {
                    runtime().no_target();
                    thread::sleep(Duration::from_millis(100));
                    continue;
                };
                let (mut command, needs, mut generation) = {
                    let mut s = runtime();
                    if s.window_job() || s.generation != generation {continue;}
                    if s.job.as_ref().is_some_and(|j| j.desktop_recording()) {
                        let keys = [0x57, 0x41, 0x53, 0x44, 0x20].map(|v|
                            if unsafe { acrux_route_pressed(code(v).unwrap()) } { v } else { 0 });
                        // F6 and key-up often land in the same poll.
                        s.record_desktop_sample(&keys, crate::now());
                        if finish && s.arrive_desktop() { continue; }
                    }
                    let cmd = s.headless_navigation((w.w as usize, w.h as usize));
                    (cmd, s.needs_frame(), s.generation)
                };
                if command.is_none() && needs {
                    match capture(w, &mut pixels) {
                        Ok(()) => {
                            failed_captures = 0;
                            if !runtime().input_current(generation) || !window(true).is_some_and(|next|
                                    next.id == w.id && next.pid == w.pid && next.x == w.x && next.y == w.y && next.w == w.w && next.h == w.h) {
                                continue;
                            }
                            if let Some(frame) = Frame::from_snapshot(&pixels) {
                                if let Some((input, current)) = crate::desktop_frame(&frame, generation) {
                                    command = Some(input);
                                    generation = current;
                                }
                            }
                        }
                        Err(reason) => {
                            failed_captures += 1;
                            let mut state = runtime();
                            if state.input_current(generation) {
                                if failed_captures == 1 { state.push_log(reason); }
                                if failed_captures >= 3 {
                                    state.stop("macOS 게임 화면을 읽지 못했습니다. 화면 기록 권한과 Roblox 창을 확인하세요.");
                                    state.record();
                                }
                            }
                            drop(state);
                            thread::sleep(Duration::from_millis(100));
                            continue;
                        }
                    }
                } else {
                    failed_captures = 0;
                }
                if let Some(cmd) = command {
                    let state = stateful.get_or_insert_with(|| Input {
                        window: w,
                        generation,
                        held: BTreeSet::new(),
                    });
                    if state.generation != generation {
                        state.release();
                        state.generation = generation;
                    }
                    state.window = w;
                    let ok = active_permissions().is_ok() && state.send(cmd);
                    crate::desktop_input_ack(generation, ok);
                    if !ok {
                        state.release();
                        let mut runtime = runtime();
                        if runtime.input_current(generation) && !runtime.coordinator.screen_job() {
                            runtime.stop(
                                "macOS 입력 실패 · Roblox 창과 손쉬운 사용 권한을 확인하세요.",
                            );
                            runtime.record();
                        }
                    }
                }
                // Recording samples input without capturing the game.
                let interval = if phase == crate::Phase::Recording {
                    4
                } else if needs {
                    phase.capture_interval_ms()
                } else {
                    8
                };
                thread::sleep(Duration::from_millis(interval));
            }
        })?;
    Ok(())
}
static PICK: AtomicU64 = AtomicU64::new(0);
pub fn cancel_pick() {
    PICK.fetch_add(1, Ordering::AcqRel);
}
fn select(region: bool) -> Result<(Point, Point), String> {
    let id = PICK.fetch_add(1, Ordering::AcqRel) + 1;
    activate_game()?;
    let w = window(true).ok_or("게임 창이 없습니다.")?;
    let mut down = unsafe { acrux_left() };
    let mut start = None;
    let end = Instant::now() + Duration::from_secs(120);
    while PICK.load(Ordering::Acquire) == id
        && Instant::now() < end
        && !unsafe { acrux_pressed(53) }
    {
        if window(true)
            .is_none_or(|current| current.id != w.id || current.w != w.w || current.h != w.h)
        {
            break;
        }
        let pressed = unsafe { acrux_left() };
        let p = cursor(w);
        if (0. ..1.).contains(&p.0) && (0. ..1.).contains(&p.1) {
            if pressed && !down {
                if !region {
                    return Ok((p, p));
                }
                start = Some(p);
            }
            if !pressed && down {
                if let Some(first) = start.take() {
                    return Ok((first, p));
                }
            }
        } else if !pressed {
            start = None;
        }
        down = pressed;
        thread::sleep(Duration::from_millis(10));
    }
    Err("위치 지정이 취소됐습니다.".into())
}
pub fn pick() -> Result<Point, String> {
    select(false).map(|p| p.0)
}
pub fn pick_region() -> Result<Vec<f64>, String> {
    let (a, b) = select(true)?;
    if a.0 == b.0 || a.1 == b.1 {
        return Err("넓이가 있는 영역을 드래그하세요.".into());
    }
    Ok(vec![a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)])
}
