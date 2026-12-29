//! Optional desktop mode. Neither capture nor input may fall back to the desktop.
use crate::{desktop::BoundWindow, now, runtime, vision::Frame, GameInput, Motion, Runtime};
use std::{
    thread,
    time::{Duration, Instant},
};

#[cfg(test)]
#[path = "game_window_test.rs"]
mod tests;

pub type Size = (usize, usize);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub pid: u32,
    pub id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Move(usize, usize),
    Button(usize, usize, bool),
    Key(u16, bool),
    SelectAll,
    Type(char),
}

pub trait Window: Sized {
    fn find() -> Result<Target, String>;
    fn connect(target: Target) -> Result<Self, String>;
    fn size(&self) -> Option<Size>;
    fn frame(&mut self, size: Size) -> Result<Option<Frame<'_>>, String>;
    fn shortcut(&self) -> bool;
    fn emit(&self, event: Event) -> bool;
    fn can_type(&self, _ch: char) -> bool {
        true
    }
}

impl Runtime {
    pub fn window_mode(&self) -> bool {
        self.macro_settings["game_background"] == true
    }
    pub(crate) fn validate_window_mode(
        &self,
        config: &mut serde_json::Value,
    ) -> Result<(), String> {
        let next = config
            .get("game_background")
            .and_then(|v| v.as_bool())
            .unwrap_or(self.window_mode());
        if self.phase().active() && next != self.window_mode() {
            return Err("매크로를 정지한 뒤 Roblox 백그라운드 실행을 변경하세요.".into());
        }
        config["game_background"] = next.into();
        Ok(())
    }
    pub(crate) fn window_job(&self) -> bool {
        self.window_mode() && !self.job.as_ref().is_some_and(|job| job.record_job())
    }
    fn owns(&self, generation: i32, key: Target) -> bool {
        self.input_current(generation) && self.window_job() && self.window_target == Some(key)
    }
}

// Resolve an explicit start before publishing work to the platform thread.
// Rejoining is the only automatic path that can bind to another window.
pub fn prepare(capture: bool) -> Result<(), String> {
    let (targeted, generation) = {
        let state = runtime();
        (state.window_mode(), state.generation)
    };
    if !targeted {
        #[cfg(target_os = "macos")]
        if !capture {
            return crate::macos::focus_route();
        }
        return crate::desktop::focus_game();
    }
    #[cfg(target_os = "macos")]
    if capture {
        crate::macos::check_input()?;
    } else {
        crate::macos::check_route_input()?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = capture;
    let key = BoundWindow::find()?;
    let mut state = runtime();
    if state.generation != generation || !state.window_mode() {
        return Err("이전 실행 요청이 취소됐습니다.".into());
    }
    if state.phase().active() && state.window_target.is_some_and(|old| old != key) {
        return Err("실행 중인 Roblox 창이 달라졌습니다. 정지 후 다시 시작하세요.".into());
    }
    state.window_target = Some(key);
    Ok(())
}

fn frame_ready<W: Window, T>(
    window: &mut W,
    size: Size,
    read: impl FnOnce(&Frame<'_>) -> T,
) -> Result<Option<T>, String> {
    let Some(frame) = window.frame(size)? else {
        return Ok(None);
    };
    if (frame.width, frame.height) != size {
        return Err("Roblox 창 크기가 변경됐습니다.".into());
    }
    Ok(Some(read(&frame)))
}

pub fn preview() -> Result<Vec<u8>, String> {
    let key = {
        let state = runtime();
        state
            .phase()
            .active()
            .then_some(state.window_target)
            .flatten()
    };
    let mut window = BoundWindow::connect(match key {
        Some(key) => key,
        None => BoundWindow::find()?,
    })?;
    let size = window.size().ok_or(MISSING)?;
    let start = Instant::now();
    loop {
        if let Some(image) = frame_ready(&mut window, size, |f| {
            let mut image = Vec::with_capacity(8 + f.width * f.height * 4);
            image.extend_from_slice(&(f.width as u32).to_le_bytes());
            image.extend_from_slice(&(f.height as u32).to_le_bytes());
            for y in 0..f.height {
                for x in 0..f.width {
                    let [r, g, b] = f.pixel(x, y);
                    image.extend_from_slice(&[r, g, b, 255]);
                }
            }
            image
        })? {
            return Ok(image);
        }
        if start.elapsed() > Duration::from_secs(2) {
            return Err("Roblox 창에서 새 화면을 받지 못했습니다.".into());
        }
        thread::sleep(Duration::from_millis(10));
    }
}

// The optional route sampler runs on a different thread with its own
// capture resources. Failure to sample never interrupts the route clock.
pub fn route_frame(generation: i32, read: impl FnOnce(&Frame<'_>)) -> Option<()> {
    let key = {
        let state = runtime();
        if !state.input_current(generation) {
            return None;
        }
        if !state.window_job() {
            None
        } else {
            Some(state.window_target?)
        }
    };
    let Some(key) = key else {
        return crate::desktop::route_frame(read);
    };
    thread_local! {
        static WINDOW: std::cell::RefCell<Option<(Target,BoundWindow)>> = const { std::cell::RefCell::new(None) };
    }
    WINDOW.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.as_ref().is_none_or(|(old, _)| *old != key) {
            *slot = Some((key, BoundWindow::connect(key).ok()?));
        }
        let (_, window) = slot.as_mut()?;
        let size = window.size()?;
        let _ = frame_ready(window, size, read).ok()?;
        Some(())
    })
}

const MISSING: &str = "Roblox 창을 확인할 수 없습니다. 최소화를 해제한 뒤 다시 시작하세요.";

#[derive(Default)]
pub struct Worker {
    bound: Option<(Target, BoundWindow)>,
    waiting: Option<Instant>,
}

impl Worker {
    // A handled tick never reaches the foreground input path, even on error.
    pub fn step(&mut self) -> bool {
        let start = Instant::now();
        let (generation, target, returning) = {
            let state = runtime();
            if !state.phase().active() || !state.window_job() {
                drop(state);
                self.bound = None;
                self.waiting = None;
                return false;
            }
            // During a rejoin the previous game window can still exist while
            // the launcher closes it. Do not bind until launching has finished.
            let joining = now() < state.returning_until;
            if joining && state.return_play.is_none() {
                drop(state);
                self.bound = None;
                self.waiting = None;
                thread::sleep(Duration::from_millis(30));
                return true;
            }
            (
                state.generation,
                state.window_target,
                joining && state.return_play.as_ref().is_some_and(|p| !p.standalone),
            )
        };
        let period = match self.tick(generation, target) {
            Ok(ms) => ms,
            Err(error) => {
                self.bound = None;
                self.waiting = None;
                let mut state = runtime();
                if state.input_current(generation) && state.window_job() {
                    if returning && now() < state.returning_until {
                        state.window_target = None;
                    } else {
                        state.stop("Roblox 백그라운드 실행이 중지됐습니다.");
                        state.record();
                        state.push_log(error);
                    }
                }
                100
            }
        };
        thread::sleep(Duration::from_millis(period).saturating_sub(start.elapsed()));
        true
    }

    fn tick(&mut self, generation: i32, key: Option<Target>) -> Result<u64, String> {
        let key = match key {
            Some(key) => key,
            None => {
                let key = BoundWindow::find()?;
                let mut state = runtime();
                if !state.input_current(generation) || !state.window_job() {
                    return Ok(10);
                }
                *state.window_target.get_or_insert(key)
            }
        };
        if self.bound.as_ref().is_none_or(|(old, _)| *old != key) {
            self.bound = Some((key, BoundWindow::connect(key)?));
            self.waiting = None;
        }
        let (_, window) = self.bound.as_mut().unwrap();
        let size = window.size().ok_or(MISSING)?;
        let (mut command, capture, mut generation, phase) = {
            let mut state = runtime();
            if !state.owns(generation, key) {
                return Ok(10);
            }
            let command = state.headless_navigation(size);
            (
                command,
                state.needs_frame(),
                state.generation,
                state.phase(),
            )
        };
        if command.is_none() && capture {
            let received = frame_ready(window, size, |frame| {
                crate::desktop_frame(frame, generation)
            })?;
            let Some(frame_command) = received else {
                if self.waiting.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(2)
                {
                    return Err(
                        "Roblox 창에서 새 화면을 받지 못했습니다. 창과 캡처 권한을 확인하세요."
                            .into(),
                    );
                }
                return Ok(12);
            };
            if let Some((input, current)) = frame_command {
                command = Some(input);
                generation = current;
            }
        }
        self.waiting = None;
        if let Some(command) = command {
            let valid = || runtime().owns(generation, key);
            if !valid() {
                return Ok(10);
            }
            let completed = send(window, size, generation, command, valid);
            crate::desktop_input_ack(generation, completed);
            if !completed && valid() {
                let mut state = runtime();
                if state.owns(generation, key) {
                    state.stop("Roblox 창 전용 입력을 보낼 수 없어 중지했습니다.");
                    state.record();
                }
            }
        }
        Ok(if capture {
            phase.capture_interval_ms()
        } else {
            10
        })
    }
}

fn send<W: Window>(
    window: &W,
    size: Size,
    generation: i32,
    input: GameInput,
    current: impl Fn() -> bool,
) -> bool {
    let valid = || current() && !window.shortcut() && window.size() == Some(size);
    let wait = |duration: Duration| {
        let end = Instant::now() + duration;
        while Instant::now() < end {
            if !valid() {
                return false;
            }
            thread::sleep(
                Duration::from_millis(8).min(end.saturating_duration_since(Instant::now())),
            );
        }
        valid()
    };
    let tap = |x, y, duration| {
        if x >= size.0
            || y >= size.1
            || !valid()
            || !window.emit(Event::Move(x, y))
            || !valid()
            || !window.emit(Event::Button(x, y, true))
        {
            return false;
        }
        let held = wait(duration);
        window.emit(Event::Button(x, y, false)) && held
    };
    let chord = |keys: &[u16], ms| {
        let mut down = 0;
        for &vk in keys {
            if !valid() || !window.emit(Event::Key(vk, true)) {
                break;
            }
            down += 1;
        }
        let mut ok = down == keys.len() && wait(Duration::from_millis(ms));
        for &vk in keys[..down].iter().rev() {
            ok &= window.emit(Event::Key(vk, false));
        }
        ok
    };
    match input {
        GameInput::Tap(t) => tap(t.x, t.y, t.duration),
        GameInput::Motion(Motion::Tap(p, ms)) => {
            (0. ..1.).contains(&p.0)
                && (0. ..1.).contains(&p.1)
                && tap(
                    (p.0 * size.0 as f64) as usize,
                    (p.1 * size.1 as f64) as usize,
                    Duration::from_millis(ms.into()),
                )
        }
        GameInput::Motion(Motion::Keys(keys, ms)) => {
            !keys.iter().any(|key| matches!(key, 0xbf | 0x6f)) && chord(keys, ms.into())
        }
        GameInput::Motion(Motion::Walk(plan, None)) => {
            crate::trail::desktop::drive(&plan, generation, valid, |vk, down| {
                (!down || valid()) && window.emit(Event::Key(vk, down))
            })
        }
        GameInput::Text { text, submit } => {
            if text.contains('/')
                || text.encode_utf16().count() > 8192
                || text.chars().any(|c| c.is_control() || !window.can_type(c))
                || !valid()
                || !window.emit(Event::SelectAll)
                || !chord(&[0x08], 25)
            {
                return false;
            }
            let began = Instant::now();
            for ch in text.chars() {
                if began.elapsed() > Duration::from_secs(12)
                    || !valid()
                    || !window.emit(Event::Type(ch))
                    || !wait(Duration::from_millis(15))
                {
                    return false;
                }
            }
            !submit || chord(&[0x0d], 40)
        }
        _ => false,
    }
}
