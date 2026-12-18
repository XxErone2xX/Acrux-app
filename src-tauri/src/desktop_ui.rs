use crate::{now, runtime};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::Manager;

#[cfg(desktop)]
fn shortcut_action(previous: u8, keys: u8, active: bool) -> Option<crate::Action> {
    let down = keys & !previous;
    if active && down != 0 {
        Some(crate::Action::Stop)
    } else if !active && down == 1 && keys == 1 {
        Some(crate::Action::Start)
    } else {
        None
    }
}

// Poll the same edge latch in the idle loop and during long key holds. A held
// start key must not immediately stop the job, or restart it after a stop.
#[cfg(desktop)]
pub fn shortcuts(toggle: bool, stop: bool) -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static KEYS: AtomicU8 = AtomicU8::new(0);
    let keys = u8::from(toggle) | (u8::from(stop) << 1);
    let previous = KEYS.swap(keys, Ordering::Relaxed);
    if keys & !previous == 0 {
        return false;
    }
    let state = runtime();
    let Some(action) = shortcut_action(previous, keys, state.phase().active()) else {
        return false;
    };
    let generation = state.generation;
    drop(state);
    if action == crate::Action::Stop {
        runtime().stop("단축키로 중지됨");
    } else if let Err(error) =
        crate::desktop_navigation().and_then(|_| crate::control(action, Some(generation)))
    {
        runtime().push_log(format!("F3 시작 실패 · {error}"));
    }
    true
}

#[test]
#[cfg(desktop)]
fn shortcuts_only_fire_on_key_down_and_f7_never_starts() {
    use crate::Action::*;
    assert!(shortcut_action(0, 1, false) == Some(Start));
    assert!(shortcut_action(1, 1, true).is_none());
    assert!(shortcut_action(0, 1, true) == Some(Stop));
    assert!(shortcut_action(1, 1, false).is_none());
    assert!(shortcut_action(0, 2, true) == Some(Stop));
    assert!(shortcut_action(0, 2, false).is_none());
    assert!(shortcut_action(0, 3, false).is_none());
}

#[tauri::command]
pub(crate) fn desktop_places() -> Value {
    let state = runtime();
    json!({"move":state.macro_config()["move"], "routes_version":state.routes_version})
}

#[tauri::command]
pub(crate) fn desktop_edit_place(
    action: String,
    feat: String,
    place: Option<usize>,
    name: Option<String>,
    version: i64,
) -> Result<Value, String> {
    let mut state = runtime();
    let mut config = state.macro_config();
    if feat != "mpop" {
        return Err("정해진 장소는 변경할 수 없습니다.".into());
    }
    if state.phase().active() || version != state.routes_version as i64 {
        return Ok(
            json!({"error":"이동 중이거나 장소가 변경됐습니다. 다시 시도하세요.", "move":config["move"], "routes_version":state.routes_version}),
        );
    }
    let places = config["move"]["places"]
        .as_array_mut()
        .ok_or("장소 목록을 읽을 수 없습니다.")?;
    if action == "add" {
        if places.len() >= 30 {
            return Err("장소는 30개까지 저장할 수 있습니다.".into());
        }
        places.push(json!({"name":"","feat":feat,"key":"","route":null,"points":[]}));
    } else {
        let i = place
            .filter(|&i| {
                places.get(i).is_some_and(|p| {
                    p["feat"] == feat && p["key"].as_str().unwrap_or("").is_empty()
                })
            })
            .ok_or("장소를 찾을 수 없습니다.")?;
        match action.as_str() {
            "rename" => {
                places[i]["name"] = name
                    .unwrap_or_default()
                    .chars()
                    .take(40)
                    .collect::<String>()
                    .into()
            }
            "delete" => {
                places.remove(i);
            }
            _ => return Err("알 수 없는 장소 변경입니다.".into()),
        }
    }
    let previous = std::mem::replace(&mut state.macro_settings, config);
    if let Err(error) = state.save(state.fishing.tuning) {
        state.macro_settings = previous;
        return Err(error);
    }
    state.routes_version += 1;
    Ok(json!({"move":state.macro_settings["move"], "routes_version":state.routes_version}))
}

#[tauri::command]
pub(crate) fn desktop_link(
    app: tauri::AppHandle,
    site: String,
    id: Option<u64>,
) -> Result<(), String> {
    let url = match site.as_str() {
        #[cfg(desktop)]
        "update" => crate::updates::release_url().ok_or("새 배포 정보를 찾지 못했습니다.")?,
        "discord" => "https://discord.gg/cyK26gsjCC".into(),
        "roblox" => "https://www.roblox.com/ko/users/11743130211/profile".into(),
        "donate" => "https://ko-fi.com/acrux_".into(),
        "web" => "https://acruxmacro.com".into(),
        "post" => format!(
            "https://acruxmacro.com/mods/#post/{}",
            id.filter(|id| *id > 0).ok_or("잘못된 글 번호입니다.")?
        ),
        "folder" | "mods" => {
            let mut path = if site == "mods" {
                app.path().app_data_dir()
            } else {
                app.path().app_config_dir()
            }
            .map_err(|e| e.to_string())?;
            if site == "mods" {
                path.push("mods");
            }
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            path.to_str()
                .ok_or("폴더 경로를 열 수 없습니다.")?
                .to_owned()
        }
        "join" => {
            let config = runtime().macro_config();
            config["ret"]["ps_link"]
                .as_str()
                .and_then(crate::server_check::roblox_deep_link)
                .ok_or("복귀 설정에 내 브섭 링크를 입력하세요.")?
        }
        "restart" => {
            app.request_restart();
            return Ok(());
        }
        _ => return Err("열 수 없는 항목입니다.".into()),
    };
    crate::open_url(&app, &url)
}

#[tauri::command]
pub(crate) async fn desktop_release_notes() -> Result<Value, String> {
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("AcruxMacro")
        .build()
        .map_err(|e| e.to_string())?
        .get("https://api.github.com/repos/XxErone2xX/Acrux-app/releases?per_page=100")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let releases: Vec<Value> = response.json().await.map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for release in releases {
        let Some(version) = release["tag_name"]
            .as_str()
            .and_then(|t| t.strip_prefix('v'))
        else {
            continue;
        };
        if release["draft"] == true {
            continue;
        }
        let (mut ko, mut en) = (Vec::new(), Vec::new());
        let mut section = "";
        for line in release["body"].as_str().unwrap_or("").lines() {
            if line.trim().starts_with("## ") && line.trim_end().ends_with("업데이트") {
                section = "ko";
            } else if line.trim().starts_with("## ") && line.trim_end().ends_with("Update") {
                section = "en";
            } else if section == "ko" {
                ko.push(line);
            } else if section == "en" {
                en.push(line);
            }
        }
        let (ko, en) = (ko.join("\n"), en.join("\n"));
        if !ko.trim().is_empty() || !en.trim().is_empty() {
            entries.push(json!({"version":version, "date":release["published_at"].as_str().unwrap_or("").get(..10).unwrap_or(""), "ko":ko.trim(),"en":en.trim()}));
        }
    }
    entries.sort_by_cached_key(|e| {
        std::cmp::Reverse(
            e["version"]
                .as_str()
                .unwrap_or("")
                .split('.')
                .map(|x| x.parse::<u32>().unwrap_or(0))
                .collect::<Vec<_>>(),
        )
    });
    Ok(json!({"entries":entries,"current":env!("CARGO_PKG_VERSION")}))
}

#[tauri::command]
pub(crate) fn desktop_play_test() -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    {
        let config = runtime().macro_config();
        for (key, label) in [("pos", "Play"), ("skip_pos", "Click to skip")] {
            if crate::items::read_point(&config["play"][key]).is_none() {
                return Err(format!("{label} 버튼 위치를 먼저 지정하세요."));
            }
        }
        crate::desktop::focus_game()?;
        let mut state = runtime();
        if state.phase().active() || state.coordinator.running {
            return Err("실행 중인 작업을 먼저 중지하세요.".into());
        }
        state.return_play = Some(crate::server_check::Play::new(&config, true));
        state.returning_until = now()
            + config["play"]["max_time"]
                .as_f64()
                .unwrap_or(45.)
                .clamp(10., 45.);
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        let cursor = crate::server_check::join_cursor();
        std::thread::spawn(move || crate::server_check::watch_join(generation, cursor));
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    Err("게임 창 입력을 사용할 수 없습니다.".into())
}

fn ocr_engine() -> &'static str {
    if cfg!(target_os = "linux") {
        "Tesseract"
    } else if cfg!(target_os = "windows") {
        "Windows OCR"
    } else if cfg!(target_os = "macos") {
        "Apple Vision"
    } else {
        "시스템 OCR"
    }
}

#[tauri::command]
pub(crate) async fn desktop_diagnostic(
    app: tauri::AppHandle,
    kind: String,
) -> Result<Value, String> {
    if kind == "ocr_info" {
        return Ok(json!({"engine":ocr_engine(),"rapid":false}));
    }
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    {
        let result = tauri::async_runtime::spawn_blocking(move || {
            let config = runtime().macro_config();
            if kind != "mpop_ocr_test" && kind != "mfish_check" {
                return Err("알 수 없는 진단입니다.".into());
            }
            crate::desktop::focus_game()?;
            let pixels = crate::desktop::snapshot()?;
            let frame = crate::vision::Frame::from_snapshot(&pixels)
                .ok_or("캡처한 화면을 읽을 수 없습니다.")?;
            diagnostic_frame(&kind, &config, &frame)
        })
        .await
        .map_err(|e| e.to_string());
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_focus();
        }
        result?
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = app;
        Err("게임 화면 캡처를 사용할 수 없습니다.".into())
    }
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn diagnostic_frame(
    kind: &str,
    config: &Value,
    frame: &crate::vision::Frame<'_>,
) -> Result<Value, String> {
    use crate::{
        items::{read_point, read_rect},
        vision::{Bar, Button, Catch},
    };
    let ocr = |rect| {
        crate::ocr::read(frame, rect).map(|words| {
            words
                .into_iter()
                .map(|w| w.text)
                .collect::<Vec<_>>()
                .join(" ")
        })
    };
    if kind == "mpop_ocr_test" {
        let text =
            ocr(read_rect(&config["base"]["ocr_region"]).ok_or("OCR 영역을 먼저 지정하세요.")?)?;
        let (name, count) = crate::items::parse_ocr(&text);
        runtime().push_log(format!("OCR 테스트 · {text}"));
        return Ok(json!({"text":text,"name":name,"count":count,"engine":ocr_engine()}));
    }
    let fish = &config["mfish"];
    let mut out = json!({});
    if let Some(point) = read_point(&fish["fish_btn"]) {
        out["button"] = match frame.button(point) {
            Some(Button::Fish) => "Fish (파랑)",
            Some(Button::Exit) => "Exit (빨강)",
            None => "안 보임",
        }
        .into();
    }
    if let Some(rect) = read_rect(&fish["bar_region"]) {
        let mut bar = Bar::default();
        out["bar"] = if bar.read(frame, rect) {
            let (marker, zones, _) = bar.track(frame, rect);
            marker.map_or_else(
                || "보임".to_string(),
                |x| format!("보임 · 내 위치 {x:.0} · 구간 {zones:?}"),
            )
        } else {
            "안 보임".to_string()
        }
        .into();
    }
    if let Some(rect) = read_rect(&fish["panel_region"]) {
        out["diamond"] = if frame.idle_panel_diamond(rect) {
            "대기 자리"
        } else {
            "대기 다이아몬드 안 보임"
        }
        .into();
    }
    if let Some(point) = read_point(&fish["title_pos"]) {
        out["title"] = match frame.title(point) {
            Some(Catch::Success) => "성공",
            Some(Catch::Junk) => "쓰레기",
            Some(Catch::Fail) => "실패",
            None => "안 보임",
        }
        .into();
    }
    if let Some(rect) =
        read_rect(&config["base"]["notice_region"]).or_else(|| read_rect(&fish["notice_region"]))
    {
        let text = ocr(rect)?.to_lowercase();
        out["notice"] = if [
            "cannot fish",
            "inventory space",
            "not have enough",
            "inventory",
        ]
        .iter()
        .any(|word| text.contains(word))
        {
            "인벤토리 가득 알림 있음"
        } else {
            "없음"
        }
        .into();
    }
    Ok(out)
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub fn watch_disconnect() {
    std::thread::spawn(|| {
        let mut seen = false;
        let mut missing = None;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let present = crate::game_available();
            let mut state = runtime();
            if std::mem::take(&mut state.cancel_recovery) {
                seen = false;
                missing = None;
                state.crash_until = None;
            }
            if present || !state.coordinator.running || state.returning_until > now() {
                seen = present;
                missing = None;
                state.crash_until = None;
                continue;
            }
            if !seen {
                continue;
            }
            let at = now();
            if at - *missing.get_or_insert(at) < 1.5 {
                continue;
            }
            if let Some(until) = state.crash_until {
                if at >= until {
                    seen = false;
                    missing = None;
                    state.crash_until = None;
                    drop(state);
                    let result = crate::return_private_server();
                    if result["ok"] != true {
                        runtime()
                            .push_log("게임 종료 후 비공개 서버로 복귀하지 못했습니다.".into());
                    }
                }
            } else {
                let cfg = state.macro_config();
                if crate::private_link(&state).is_none()
                    || ["pos", "skip_pos"]
                        .iter()
                        .any(|k| crate::items::read_point(&cfg["play"][*k]).is_none())
                {
                    seen = false;
                    state.push_log(
                        "자동 복구에는 비공개 서버 링크와 Play · Click to skip 위치가 필요합니다."
                            .into(),
                    );
                } else {
                    state.crash_until = Some(at + 10.);
                    state.push_log("로블록스가 꺼졌습니다. 10초 뒤 자동 복구합니다.".into());
                }
            }
        }
    });
}

#[tauri::command]
pub(crate) fn cancel_recovery() {
    let mut state = runtime();
    state.cancel_recovery = true;
    state.crash_until = None;
    state.push_log("복귀 취소 · 대기".into());
}

#[tauri::command]
pub(crate) fn clear_desktop_install(app: tauri::AppHandle) -> Result<(), String> {
    // The dev executable is portable. Only erase data owned by this installation.
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let mods = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("mods");
    if dir.file_name().and_then(|s| s.to_str()) != Some("com.acrux.next")
        || mods
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            != Some("com.acrux.next")
    {
        return Err("앱 데이터 폴더를 확인할 수 없습니다.".into());
    }
    let mut state = runtime();
    state.stop("앱 데이터 삭제");
    if let Some(window) = app.get_webview_window("main") {
        window
            .clear_all_browsing_data()
            .map_err(|e| e.to_string())?;
    }
    for path in [
        dir.join("main-port-profile.json"),
        dir.join("main-port-profile.tmp"),
    ] {
        if let Err(e) = std::fs::remove_file(path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.to_string());
            }
        }
    }
    match std::fs::symlink_metadata(&mods) {
        Ok(m) if m.is_dir() && !m.is_symlink() => {
            std::fs::remove_dir_all(mods).map_err(|e| e.to_string())?
        }
        Ok(_) => return Err("모드 폴더 경로를 확인하세요.".into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
        _ => {}
    }
    state.settings = None;
    drop(state);
    app.exit(0);
    Ok(())
}
