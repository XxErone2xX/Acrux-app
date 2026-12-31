//! Desktop shell. A single native runtime owns all workers and the tray. The
//! settings WebView may come and go without restarting the macro or updater.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, OnceLock,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, RunEvent, WebviewWindowBuilder, WindowEvent,
};

static RESIDENT: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
pub(crate) const TRAY: &str = "acrux-runtime";
static QUIT: OnceLock<mpsc::Sender<()>> = OnceLock::new();

pub(crate) fn quit_request() -> Option<&'static mpsc::Sender<()>> {
    QUIT.get()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Show,
    Background,
    Stop,
    Quit,
}

impl Command {
    // Only accept a single known switch, never pass arguments through to a
    // shell or use a second launch as a way to inject input into a game.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Self {
        match args {
            [arg] => match arg.as_ref() {
                "--show" => Self::Show,
                "--background" => Self::Background,
                "--stop" => Self::Stop,
                "--quit" => Self::Quit,
                _ => Self::Show,
            },
            _ => Self::Show,
        }
    }

    pub fn current() -> Self {
        let args = std::env::args_os()
            .skip(1)
            .take(2)
            .map(|s| s.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        Self::parse(&args)
    }

    pub fn switch(self) -> &'static str {
        match self {
            Self::Show => "--show",
            Self::Background => "--background",
            Self::Stop => "--stop",
            Self::Quit => "--quit",
        }
    }

    pub fn starts_session(self) -> bool {
        matches!(self, Self::Show | Self::Background)
    }
}

pub(crate) fn resident() -> bool {
    RESIDENT.load(Ordering::Acquire)
}

fn stop() {
    crate::desktop::cancel_pick();
    let mut state = crate::runtime();
    state.cancel_recovery = true;
    state.stop("중지됨");
    state.record();
}

fn show(app: &AppHandle) -> tauri::Result<()> {
    let window = match app.get_webview_window("main") {
        Some(window) => window,
        None => {
            let config = &app.config().app.windows[0];
            WebviewWindowBuilder::from_config(app, config)?.build()?
        }
    };
    RESIDENT.store(false, Ordering::Release);
    window.show()?;
    window.unminimize()?;
    window.set_focus()
}

fn update_idle(state: &crate::Runtime, biome_enabled: bool) -> bool {
    !state.phase().active() && state.crash_until.is_none() && !biome_enabled
}

fn exit_session(app: &AppHandle, update: bool) -> Result<(), String> {
    let (done, worker) = mpsc::channel();
    {
        let state = crate::runtime();
        if update {
            if !crate::updates::can_restart() {
                return Err("설치할 새 버전을 확인해 주세요.".into());
            }
            if !update_idle(&state, crate::biome::settings().enabled) {
                return Err(
                    "매크로, 길 기록, 자동 복귀와 바이옴 감시를 멈춘 뒤 업데이트해 주세요.".into(),
                );
            }
        }
        if QUIT.set(done).is_err() {
            return Ok(());
        }
    }
    if update {
        crate::desktop::cancel_pick();
    } else {
        stop();
    }
    // Let the native loop release held inputs before Tauri exits. An
    // unavailable device or an update still starting must not trap Quit.
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = worker.recv_timeout(std::time::Duration::from_secs(1));
        if update {
            handle.request_restart();
        } else {
            handle.exit(0);
        }
    });
    Ok(())
}

fn hide(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        // A machine without a usable tray must still have a way back in.
        if app.tray_by_id(TRAY).is_none() {
            return window.minimize();
        }
        crate::desktop::cancel_pick();
        RESIDENT.store(true, Ordering::Release);
        if let Err(err) = window.destroy() {
            RESIDENT.store(false, Ordering::Release);
            return Err(err);
        }
        READY.store(false, Ordering::Release);
    }
    Ok(())
}

pub(crate) fn dispatch(app: &AppHandle, command: Command) {
    if quit_request().is_some() {
        return;
    }
    if command == Command::Show {
        crate::updates::refresh();
    }
    let result = match command {
        // WebView2 cannot synchronously create a WebView in an event handler.
        #[cfg(target_os = "windows")]
        Command::Show if app.get_webview_window("main").is_none() => {
            static OPENING: AtomicBool = AtomicBool::new(false);
            if !OPENING.swap(true, Ordering::AcqRel) {
                let handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(err) = show(&handle) {
                        crate::runtime().push_log(format!("Acrux 창 제어 실패 · {err}"));
                    }
                    OPENING.store(false, Ordering::Release);
                });
            }
            Ok(())
        }
        Command::Show => show(app),
        Command::Stop => {
            stop();
            Ok(())
        }
        Command::Background | Command::Quit => {
            // Let the existing save queue drain, including the 350 ms edit
            // debounce. During startup or with no UI there is no edit queue.
            let quit = command == Command::Quit;
            if let Some(window) = app
                .get_webview_window("main")
                .filter(|_| READY.load(Ordering::Acquire))
            {
                window.eval(if quit {
                    "window.acruxRequestClose(true)"
                } else {
                    "window.acruxRequestClose(false)"
                })
            } else if quit {
                let _ = exit_session(app, false);
                Ok(())
            } else {
                hide(app)
            }
        }
    };
    if let Err(err) = result {
        crate::runtime().push_log(format!("Acrux 창 제어 실패 · {err}"));
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum WindowAction {
    Ready,
    Background,
    Quit,
    Check,
    Update,
}

#[tauri::command]
pub(crate) async fn desktop_window(app: AppHandle, action: WindowAction) -> Result<(), String> {
    match action {
        WindowAction::Ready => READY.store(true, Ordering::Release),
        WindowAction::Background => hide(&app).map_err(|e| e.to_string())?,
        WindowAction::Quit => exit_session(&app, false)?,
        WindowAction::Check => crate::updates::refresh(),
        WindowAction::Update => exit_session(&app, true)?,
    }
    Ok(())
}

pub(crate) fn event(app: &AppHandle, event: RunEvent) {
    match event {
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            api.prevent_close();
            dispatch(app, Command::Background);
        }
        // Destroying the last WebView requests an implicit exit. Never
        // intercept explicit exits, including update handoff and uninstall.
        RunEvent::ExitRequested {
            code: None, api, ..
        } if resident() => api.prevent_exit(),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => dispatch(app, Command::Show),
        _ => {}
    }
}

#[cfg(target_os = "linux")]
fn indicator_available() -> bool {
    // The tray backend loads one of these libraries at runtime and panics
    // if neither is installed. Keep a normal window available in that case.
    [c"libayatana-appindicator3.so.1", c"libappindicator3.so.1"]
        .iter()
        .any(|lib| unsafe {
            let handle = libc::dlopen(lib.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
            if handle.is_null() {
                return false;
            }
            libc::dlclose(handle);
            true
        })
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    if !indicator_available() {
        return Ok(());
    }
    let labels = match crate::runtime().macro_settings["lang"].as_str() {
        Some("ja") => ["Acrux を開く", "マクロを停止", "Acrux を終了"],
        Some("en") => ["Open Acrux", "Stop macro", "Quit Acrux"],
        _ => ["Acrux 열기", "매크로 정지", "완전 종료"],
    };
    let item = |id, label| MenuItem::with_id(app, id, label, true, None::<&str>);
    let open = item("acrux-open", labels[0])?;
    let stop = item("acrux-stop", labels[1])?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = item("acrux-quit", labels[2])?;
    let menu = Menu::with_items(app, &[&open, &stop, &separator, &quit])?;
    let Some(icon) = app.default_window_icon() else {
        return Ok(());
    };
    TrayIconBuilder::with_id(TRAY)
        .icon(icon.clone())
        .tooltip("Acrux macro")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "acrux-open" => dispatch(app, Command::Show),
            "acrux-stop" => dispatch(app, Command::Stop),
            "acrux-quit" => dispatch(app, Command::Quit),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                dispatch(tray.app_handle(), Command::Show);
            }
        })
        .build(app)?;
    Ok(())
}

pub(crate) fn init(app: &AppHandle, command: Command) {
    if let Err(e) = tray(app) {
        crate::runtime().push_log(format!("트레이 아이콘을 만들지 못했습니다. {e}"));
    }
    if command == Command::Background {
        if app.tray_by_id(TRAY).is_none() {
            dispatch(app, Command::Show);
            return;
        }
        RESIDENT.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::Command;
    #[test]
    fn an_update_restart_requires_an_idle_session() {
        let mut state = crate::Runtime::default();
        assert!(super::update_idle(&state, false));
        assert!(!super::update_idle(&state, true));
        state.coordinator.running = true;
        assert!(!super::update_idle(&state, false));
        state.coordinator.running = false;
        state.crash_until = Some(crate::now() + 10.);
        assert!(!super::update_idle(&state, false));
        state.crash_until = None;
        state.returning_until = crate::now() + 10.;
        assert!(!super::update_idle(&state, false));
        state.returning_until = 0.;
        state.fishing.phase = crate::Phase::Calibrating;
        assert!(!super::update_idle(&state, false));
    }
    #[test]
    fn allow_only_explicit_single_switches() {
        for command in [
            Command::Show,
            Command::Background,
            Command::Stop,
            Command::Quit,
        ] {
            assert_eq!(Command::parse(&[command.switch()]), command);
        }
        assert_eq!(Command::parse::<&str>(&[]), Command::Show);
        assert_eq!(Command::parse(&["--quit", "--background"]), Command::Show);
        assert_eq!(Command::parse(&["--start"]), Command::Show);
        assert!(!Command::Stop.starts_session() && !Command::Quit.starts_session());
    }
}
