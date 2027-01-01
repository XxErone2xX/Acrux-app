mod activities;
#[cfg(target_os = "android")]
mod android;
#[cfg(desktop)]
mod background;
mod biome;
mod coordinator;
mod desktop_ui;
mod diagnostics;
mod discord;
mod fishing;
#[cfg(desktop)]
mod game_window;
mod items;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "macos", test))]
mod mac_access;
#[cfg(target_os = "macos")]
mod macos;
mod macro_step;
mod mobile_items;
mod mobile_routes;
mod mods;
mod navigation;
mod ocr;
mod online;
mod reel;
mod server_check;
mod tiles;
mod trail;
#[cfg(desktop)]
mod updates;
mod vision;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
use linux as desktop;
#[cfg(target_os = "macos")]
use macos as desktop;
#[cfg(target_os = "windows")]
use windows as desktop;

use fishing::{Calibration, CalibrationPositions, Fishing, Phase, Stats, Tuning};
use navigation::{Job, Motion, Navigation, Options, Place, Task, Tick};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::{LazyLock, Mutex, MutexGuard},
    time::Instant,
};
use tauri::Manager;
use trail::learning::{Goal, Learning, ResultKind};

static SESSION_STARTED: LazyLock<f64> =
    LazyLock::new(|| chrono::Utc::now().timestamp_millis() as f64 / 1000.);
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);
static RUNTIME: LazyLock<Mutex<Runtime>> = LazyLock::new(|| Mutex::new(Runtime::default()));

fn now() -> f64 {
    STARTED.elapsed().as_secs_f64()
}

fn runtime() -> MutexGuard<'static, Runtime> {
    RUNTIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
struct Runtime {
    #[cfg(desktop)]
    window_target: Option<game_window::Target>,
    fishing: Fishing,
    learning: Learning,
    settings: Option<PathBuf>,
    settings_error: Option<String>,
    capture: bool,
    input: bool,
    totals: Stats,
    log: VecDeque<(f64, String)>,
    log_seq: u64,
    routes_version: u64,
    crash_until: Option<f64>,
    cancel_recovery: bool,
    counted: serde_json::Value,
    discord: discord::Account,
    macro_since: Option<f64>,
    returning_until: f64,
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    return_play: Option<server_check::Play>,
    #[cfg(target_os = "android")]
    resume_after_return: bool,
    #[cfg(target_os = "android")]
    mobile_fishing: bool,
    #[cfg(target_os = "android")]
    resume_after_check: bool,
    #[cfg(target_os = "android")]
    resume_route_retry: f64,
    logged: Option<String>,
    navigation: Navigation,
    job: Option<Job>,
    empty_sales: u8,
    generation: i32,
    macro_settings: serde_json::Value,
    coordinator: coordinator::Coordinator,
    fish_retry_at: f64,
    fish_backoff: f64,
    next_poll: f64,
    background_ocr: Option<u64>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Profile {
    biome: biome::Settings,
    online: online::Settings,
    discord: discord::Account,
    reel_learning: reel::Learning,
    calibration: Option<Calibration>,
    fish_anchors: Vec<fishing::FishAnchor>,
    tuning: Tuning,
    totals: Stats,
    navigation: Navigation,
    macro_settings: serde_json::Value,
}

#[derive(Serialize)]
struct RecordingStatus {
    place: usize,
    elapsed: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    platform: &'static str,
    version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    alpha_build: Option<u64>,
    #[cfg(desktop)]
    #[serde(skip_serializing_if = "Option::is_none")]
    update: Option<updates::Report>,
    generation: i32,
    recording: Option<RecordingStatus>,
    routes_version: u64,
    log_seq: u64,
    recovery_left: Option<f64>,
    feature_stats: serde_json::Value,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    logs: Vec<serde_json::Value>,
    capture_ready: bool,
    input_ready: bool,
    game_available: bool,
    connection_message: String,
    calibrated: bool,
    reel_measurement: Option<(f64, u8)>,
    positions: Option<CalibrationPositions>,
    phase: Phase,
    message: String,
    macro_running: bool,
    returning: bool,
    #[cfg(desktop)]
    play_only: bool,
    feature_statuses: serde_json::Value,
    settings_error: Option<String>,
    stats: Stats,
    totals: Stats,
    tuning: Tuning,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NavigationStatus<'a> {
    options: Options,
    positions: &'a std::collections::BTreeMap<String, vision::Point>,
    fish: usize,
    sell: usize,
}

enum GameInput {
    Tap(fishing::Tap),
    Motion(Motion),
    Text { text: String, submit: bool },
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
struct BackgroundOcr {
    request: coordinator::Observation,
    generation: i32,
    words: Result<Vec<ocr::Word>, String>,
}
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
static OCR_INBOX: LazyLock<Mutex<Option<BackgroundOcr>>> = LazyLock::new(|| Mutex::new(None));
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
static OCR_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The platform worker holds no Runtime lock while doing native OCR.
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn desktop_frame(frame: &vision::Frame<'_>, generation: i32) -> Option<(GameInput, i32)> {
    // Capture and OCR can outlive a stop and even the next start. Reject
    // stale pixels, then tag each command before releasing the same lock.
    let current = || {
        let state = runtime();
        (state.generation == generation).then_some(state)
    };
    let request = {
        let state = current()?;
        state
            .coordinator
            .observation()
            .filter(|request| state.background_ocr != Some(request.token))
    };
    if let Some(request) = request {
        if request.background() {
            use std::sync::atomic::Ordering;
            if !OCR_BUSY.swap(true, Ordering::AcqRel) {
                if !request.needs_ocr(frame) {
                    OCR_BUSY.store(false, Ordering::Release);
                    let mut state = current()?;
                    // No notice on this frame. Keep serving the fishing loop.
                    return state
                        .complete_observation(request, None, Ok(Vec::new()))
                        .or_else(|| state.frame(frame))
                        .map(|command| (command, state.generation));
                }
                let crop =
                    ocr::BackgroundCrop::capture(frame, request.region, request.scale, request.pad);
                let Some(mut state) = current() else {
                    OCR_BUSY.store(false, Ordering::Release);
                    return None;
                };
                state.background_ocr = Some(request.token);
                drop(state);
                if let Err(error) = std::thread::Builder::new()
                    .name("acrux-feature-ocr".into())
                    .spawn(move || {
                        let words = crop.and_then(ocr::BackgroundCrop::read);
                        *OCR_INBOX.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(BackgroundOcr {
                                request,
                                generation,
                                words,
                            });
                        OCR_BUSY.store(false, Ordering::Release);
                    })
                {
                    OCR_BUSY.store(false, Ordering::Release);
                    let mut state = current()?;
                    state.background_ocr = None;
                    return state
                        .complete_observation(
                            request,
                            None,
                            Err(format!("OCR 작업을 시작하지 못했습니다: {error}")),
                        )
                        .map(|command| (command, state.generation));
                }
            }
            let mut state = current()?;
            return state
                .frame(frame)
                .map(|command| (command, state.generation));
        }
        let words = if request.needs_ocr(frame) {
            ocr::read_with_options(frame, request.region, request.scale, request.pad)
        } else {
            Ok(Vec::new())
        };
        let mut state = current()?;
        state
            .complete_observation(request, Some(frame), words)
            .map(|command| (command, state.generation))
    } else {
        let region = {
            let mut state = current()?;
            let at = now();
            if at < state.returning_until {
                return None;
            }
            let Some(region) = state.job.as_mut().and_then(|job| job.sale_ocr(at, frame)) else {
                return state
                    .frame(frame)
                    .map(|command| (command, state.generation));
            };
            region
        };
        let result = ocr::read(frame, region);
        let mut state = current()?;
        if now() < state.returning_until {
            return None;
        }
        let words = result.unwrap_or_else(|error| {
            state.push_log(format!("판매 화면 글자 인식 실패 · {error}"));
            Vec::new()
        });
        let tick = state.job.as_mut()?.tick_with_words(now(), frame, &words);
        state
            .navigation_tick(tick)
            .map(|command| (command, state.generation))
    }
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn desktop_input_ack(generation: i32, completed: bool) {
    let mut state = runtime();
    if state.generation == generation {
        state.input_ack(completed, now());
    }
}

impl Runtime {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    fn deliver_background_ocr(&mut self) -> Option<GameInput> {
        let Some(result) = OCR_INBOX.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return None;
        };
        if self.background_ocr == Some(result.request.token) {
            self.background_ocr = None;
        }
        if self.generation != result.generation {
            return None;
        }
        self.complete_observation(result.request, None, result.words)
    }

    fn complete_observation(
        &mut self,
        request: coordinator::Observation,
        frame: Option<&vision::Frame<'_>>,
        words: Result<Vec<ocr::Word>, String>,
    ) -> Option<GameInput> {
        // Active schedules have already merged the defaults. A manual
        // merchant check can also run before any schedule has started.
        let manual =
            (request.background() && !self.coordinator.running).then(|| self.macro_config());
        let config = manual.as_ref().unwrap_or(&self.macro_settings);
        let step = self
            .coordinator
            .observed(request.token, config, now(), frame, words);
        let input = step.and_then(|step| self.macro_step(step));
        self.macro_updates();
        input
    }
    fn status(&self) -> Status {
        let game_available = game_available();
        Status {
            platform: std::env::consts::OS,
            version: env!("CARGO_PKG_VERSION"),
            alpha_build: option_env!("GITHUB_RUN_NUMBER").and_then(|n| n.parse().ok()),
            #[cfg(desktop)]
            update: updates::report(),
            generation: self.generation,
            routes_version: self.routes_version,
            log_seq: self.log_seq,
            feature_stats: serde_json::json!({"started":*SESSION_STARTED, "session":self.coordinator.session_stats(), "all":self.macro_settings["stats"],"since":self.macro_settings["stats_since"]}),
            recovery_left: self.crash_until.map(|until| (until - now()).max(0.)),
            logs: Vec::new(),
            recording: self
                .job
                .as_ref()
                .and_then(|job| job.recording_status(now()))
                .map(|(place, elapsed)| RecordingStatus { place, elapsed }),
            capture_ready: self.capture,
            input_ready: self.input_ready(),
            game_available,
            connection_message: {
                #[cfg(target_os = "linux")]
                {
                    linux::connection_message()
                }
                #[cfg(not(target_os = "linux"))]
                {
                    if game_available {
                        "Roblox 연결됨"
                    } else {
                        "Roblox 창을 열어 주세요."
                    }
                    .into()
                }
            },
            calibrated: self.fishing.calibration.is_some(),
            reel_measurement: self.fishing.reel_learning.measurement(),
            positions: self.fishing.calibration.map(Calibration::positions),
            phase: self.phase(),
            message: diagnostics::redact(&self.message()).into_owned(),
            macro_running: self.coordinator.running,
            returning: now() < self.returning_until,
            #[cfg(desktop)]
            play_only: self
                .return_play
                .as_ref()
                .is_some_and(|play| play.standalone),
            feature_statuses: {
                let mut statuses = self.coordinator.statuses(&self.macro_settings, now());
                if !statuses["mfish"]["running"].as_bool().unwrap_or(false) {
                    statuses["mfish"]["running"] = self.fishing.phase.active().into();
                    statuses["mfish"]["msg"] = self.fishing.message.into();
                    statuses["mfish"]["stats"] =
                        serde_json::to_value(self.fishing.stats).unwrap_or_default();
                }
                statuses
            },
            settings_error: self.settings_error.clone(),
            stats: self.fishing.stats,
            totals: self.totals,
            tuning: self.fishing.tuning,
        }
    }

    fn load(&mut self, path: PathBuf) {
        self.learning.load(&path);
        match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Profile>(&bytes) {
                Ok(profile) => {
                    biome::load(profile.biome);
                    online::load(profile.online);
                    self.discord = profile.discord;
                    self.fishing.reel_learning = profile.reel_learning.checked();
                    self.fishing.calibration = profile.calibration;
                    self.fishing.anchors = profile.fish_anchors;
                    self.totals = profile.totals;
                    self.navigation = profile.navigation;
                    self.macro_settings = profile.macro_settings;
                    match self.navigation.options.validate() {
                        Ok(options) => self.navigation.options = options,
                        Err(error) => {
                            self.navigation.options = Options::default();
                            self.settings_error = Some(error.into());
                        }
                    }
                    match profile.tuning.validate() {
                        Ok(tuning) => self.fishing.tuning = tuning,
                        Err(error) => self.settings_error = Some(error.into()),
                    }
                }
                Err(error) => {
                    self.settings_error = Some(format!("설정 파일을 읽을 수 없습니다. {error}"))
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                self.settings_error = Some(format!("설정 파일을 열 수 없습니다. {error}"))
            }
        }
        self.settings = Some(path);
    }

    fn save(&self, tuning: Tuning) -> Result<(), String> {
        self.save_biome_profile(tuning, biome::settings())
    }

    fn save_biome_profile(&self, tuning: Tuning, biome: biome::Settings) -> Result<(), String> {
        let mut macro_settings = self.macro_settings.clone();
        if let Some(group) = macro_settings
            .get_mut("biome")
            .and_then(|v| v.as_object_mut())
        {
            group.insert("enabled".into(), biome.enabled.into());
        }
        self.persist_profile(&Profile {
            biome,
            online: online::settings(),
            discord: self.discord.clone(),
            reel_learning: self.fishing.reel_learning,
            calibration: self.fishing.calibration,
            fish_anchors: self.fishing.anchors.clone(),
            tuning,
            totals: self.totals,
            macro_settings,
            navigation: if cfg!(any(
                target_os = "windows",
                target_os = "linux",
                target_os = "macos"
            )) {
                Navigation::default()
            } else {
                self.navigation.clone()
            },
        })
    }

    fn persist_profile(&self, profile: &Profile) -> Result<(), String> {
        let path = self
            .settings
            .as_ref()
            .ok_or("설정 저장소가 준비되지 않았습니다.")?;
        let data = serde_json::to_vec_pretty(profile).map_err(|error| error.to_string())?;
        let temporary = path.with_extension("tmp");
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            let mut options = fs::OpenOptions::new();
            options.create(true).truncate(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temporary)?;
            file.write_all(&data)?;
            drop(file);
            fs::rename(&temporary, path)
        };
        write().map_err(|error| format!("설정을 저장하지 못했습니다. {error}"))
    }

    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    ))]
    fn frame(&mut self, frame: &vision::Frame<'_>) -> Option<GameInput> {
        if now() < self.returning_until {
            return None;
        }
        #[cfg(target_os = "android")]
        if std::mem::take(&mut self.resume_after_return) {
            if let Err(error) = self.control(Action::Start) {
                self.push_log(error);
            }
        }
        #[cfg(target_os = "android")]
        if self.resume_route_retry > 0. && now() >= self.resume_route_retry {
            self.resume_mobile_route();
        }
        if let Some(job) = self.job.as_mut() {
            let tick = job.tick(now(), frame);
            return self.navigation_tick(tick);
        }
        if self.coordinator.has_job() && self.coordinator.is_ready() {
            return None;
        }
        if self.macro_settings["mfish"].is_object() {
            if let Err(error) = self
                .fishing
                .configure_positions(&self.macro_settings["mfish"], (frame.width, frame.height))
            {
                self.stop(error);
                self.record();
                return None;
            }
        }
        let before = self.fishing.stats;
        let was_fishing = self.fishing.phase;
        let test_fishing = self.fishing.testing();
        let tap = self.fishing.frame(now(), frame);
        if std::mem::take(&mut self.fishing.cast_confirmed) && was_fishing != Phase::Calibrating {
            self.confirm_arrival(Goal::Fish);
        }
        let changed = before != self.fishing.stats;
        // Retry the saved route once per stall. Further failures keep the normal backoff.
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        if self.coordinator.running
            && !self.coordinator.has_job()
            && self.navigation.options.use_move
            && self.fish_backoff == 0.
            && tap.is_none()
            && !changed
            && self.fishing.missing_panel(now())
        {
            self.fish_backoff = 15.;
            self.fishing.stop("낚시 장소로 복귀 중");
            self.push_log("30초 동안 낚시 창을 찾지 못해 저장한 길로 복귀합니다.".into());
            self.begin_fishing();
            self.record();
            return None;
        }
        if changed {
            self.totals.record_delta(before, self.fishing.stats);
            if self.macro_settings["stats_since"].is_null() {
                self.macro_settings["stats_since"] = chrono::Utc::now().timestamp().into();
            }
            if !self.fishing.stats.inventory_increased(before) {
                self.fish_backoff = 0.;
                self.fish_retry_at = 0.;
            }
        }
        if !test_fishing
            && self.navigation.options.use_sell
            && self.fishing.stats.inventory_increased(before)
        {
            match self.navigation.job(Task::Sell, now(), true) {
                Ok(job) => self.job = Some(job),
                Err(error) => {
                    if self.coordinator.running {
                        self.block_fishing(error);
                    } else {
                        self.stop(error);
                    }
                }
            }
        }
        if self.coordinator.running
            && was_fishing.active()
            && was_fishing != Phase::Calibrating
            && !self.fishing.phase.active()
            && self.job.is_none()
        {
            self.block_fishing(self.fishing.message);
        }
        self.record();
        if let Some(line) = self.fishing.reel_log.take() {
            self.push_log(line);
        }
        if std::mem::take(&mut self.fishing.calibration_changed) || changed {
            self.settings_error = self.save(self.fishing.tuning).err();
        }
        tap.map(|tap| {
            if let Some(tile) = frame.grid().at(tap.x, tap.y) {
                self.push_log(format!(
                    "낚시 입력 요청 | 메이저 {} / 마이너 {} | 게임 ({}, {}) px",
                    tile.major, tile.minor, tap.x, tap.y
                ));
            }
            GameInput::Tap(tap)
        })
    }

    fn confirm_arrival(&mut self, goal: Goal) {
        if let Some(log) = self.learning.confirm(goal, now()) {
            self.push_log(log);
        }
    }

    fn cancel_walk(&mut self) {
        if let Some(log) = self.learning.cancel(now()) {
            self.push_log(log);
        }
    }

    fn navigation_tick(&mut self, mut tick: Tick) -> Option<GameInput> {
        if let Tick::Input(Motion::Walk(plan, stick)) = &mut tick {
            let shortcuts = self.learning.shortcuts_enabled();
            let can_jump = stick.as_ref().is_none_or(|s| s.jump.is_some());
            if let Some((goal, size, shortcut)) = self
                .job
                .as_mut()
                .and_then(|job| job.prepare_walk(plan, shortcuts, can_jump))
            {
                self.learning.begin(goal, plan.clone(), size, shortcut);
            }
        }
        if self
            .job
            .as_mut()
            .is_some_and(|job| std::mem::take(&mut job.shop_verified))
        {
            self.confirm_arrival(Goal::Shop);
        }
        if matches!(tick, Tick::Failed(_)) {
            self.cancel_walk();
        }
        if let Some(log) = self.job.as_mut().and_then(|job| job.tile_log.take()) {
            self.push_log(log);
        }
        if self.coordinator.traveling() {
            return match tick {
                Tick::Input(motion) => Some(GameInput::Motion(motion)),
                Tick::Wait | Tick::Observe => None,
                Tick::Done { .. } => {
                    self.job = None;
                    self.generation = self.generation.wrapping_add(1);
                    self.coordinator.travel_done(true, now());
                    self.macro_updates();
                    None
                }
                Tick::Failed(error) => {
                    self.job = None;
                    self.generation = self.generation.wrapping_add(1);
                    self.coordinator.travel_done(false, now());
                    self.push_log(error.into());
                    None
                }
            };
        }
        let input = match tick {
            Tick::Input(motion) => Some(GameInput::Motion(motion)),
            Tick::Wait | Tick::Observe => None,
            Tick::Done {
                resume,
                message,
                sold,
            } => {
                if let Some(draft) = self.job.as_mut().and_then(Job::take_sale_draft) {
                    match self.edit_navigation(|navigation| {
                        for key in navigation::SELL {
                            if let Some(position) = draft.get(key).copied() {
                                navigation.set_point(key, position)?;
                            }
                        }
                        Ok(())
                    }) {
                        Ok(()) => self.stop(message),
                        Err(error) => {
                            self.settings_error = Some(error);
                            self.stop("판매 위치를 저장하지 못했습니다.");
                        }
                    }
                    self.record();
                    return None;
                }
                if let Some(count) = sold {
                    self.empty_sales = if count == 0 {
                        self.empty_sales.saturating_add(1)
                    } else {
                        0
                    };
                }
                if resume && self.empty_sales >= 2 {
                    self.stop("두 번 연속 팔 물고기가 없어 중지했습니다. 낚시 장소를 확인하세요.");
                    self.record();
                    return None;
                }
                self.job = None;
                if self.coordinator.running {
                    self.push_log(message.into());
                } else {
                    self.end_session(message, resume);
                }
                if resume {
                    if let Err(error) = self.fishing.start(now()) {
                        self.stop(error);
                    }
                }
                None
            }
            Tick::Failed(error) => {
                if self.coordinator.running {
                    self.job = None;
                    self.block_fishing(error);
                } else {
                    self.stop(error);
                }
                None
            }
        };

        self.record();
        input
    }

    fn headless_navigation(&mut self, geometry: (usize, usize)) -> Option<GameInput> {
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        if let Some(input) = self.deliver_background_ocr() {
            return Some(input);
        }
        if now() < self.returning_until {
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            return self
                .return_play
                .as_mut()
                .and_then(|play| play.tap(now()))
                .map(GameInput::Motion);
            #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
            return None;
        }
        // Timers and biome events do not require parsing the entire profile
        // at input/capture frequency. Input, OCR and stop signals still run
        // on every tick, including while an activity is in progress.
        let at = now();
        if self.coordinator.running && at >= self.next_poll {
            self.next_poll = at + 0.1;
            // Starts and committed edits install the merged settings once.
            // A timer tick must never copy the routes or the UI log.
            self.coordinator.poll(&self.macro_settings, at);
        }
        #[cfg(target_os = "android")]
        let fishing = self.mobile_fishing;
        #[cfg(not(target_os = "android"))]
        let fishing = self.macro_settings["mfish"]["enabled"]
            .as_bool()
            .unwrap_or(false);
        if self.coordinator.running
            && !fishing
            && self.fishing.phase.active()
            && self.fishing.phase != Phase::Calibrating
        {
            self.fishing.stop("자동 낚시 꺼짐");
        }
        if self.coordinator.take_preempted() {
            self.cancel_walk();
            self.generation = self.generation.wrapping_add(1);
            self.job = None;
            self.fishing.release(now());
        }
        if self.coordinator.hold() == Some(coordinator::Hold::Urgent)
            && self.job.is_some()
            && !self.coordinator.traveling()
        {
            self.cancel_walk();
            self.job = None;
            self.generation = self.generation.wrapping_add(1);
            self.coordinator.cleanup_navigation();
            self.fishing.stop("긴급 기능을 먼저 실행합니다.");
        }
        if let Some(job) = self.job.as_mut() {
            if job.needs_frame() {
                return None;
            }
            let tick = job.tick_without_frame(now(), geometry);
            return self.navigation_tick(tick);
        }
        if let Some(hold) = self.coordinator.hold() {
            match hold {
                coordinator::Hold::Replace => {
                    if !self.coordinator.is_ready() {
                        self.fishing.stop("다른 기능을 실행하는 중");
                        self.fishing.release(now());
                    }
                    self.coordinator.ready();
                }
                coordinator::Hold::FinishCatch | coordinator::Hold::Urgent => {
                    if self.fishing.phase == Phase::Calibrating {
                        self.fishing.stop("긴급 기능을 먼저 실행합니다.");
                    }
                    self.fishing.hold(hold == coordinator::Hold::Urgent, now());
                    if self.fishing.is_yielded() {
                        self.coordinator.ready();
                    }
                }
            }
        }
        let step = self.coordinator.tick(now());
        let input = step.and_then(|step| self.macro_step(step));
        self.macro_updates();
        if input.is_some() {
            return input;
        }
        if self.coordinator.running
            && !self.coordinator.has_job()
            && fishing
            && !self.fishing.phase.active()
            && now() >= self.fish_retry_at
        {
            self.begin_fishing();
        }
        None
    }

    #[cfg(any(test, target_os = "android"))]
    fn mobile_frame_interval(&self, at: f64) -> u64 {
        // A route is clock-driven, including while the pad is recording.
        // Android maps a pixel buffer only for visual tasks (sale, fishing).
        if self.job.as_ref().is_some_and(|job| !job.frame_due(at)) {
            return 0;
        }
        self.phase().capture_interval_ms()
    }

    fn needs_frame(&self) -> bool {
        if now() < self.returning_until {
            return false;
        }
        if let Some(job) = self.job.as_ref() {
            return job.frame_due(now());
        }
        if let Some(request) = self.coordinator.observation() {
            if request.background() && self.background_ocr == Some(request.token) {
                return self.fishing.phase.active() && !self.fishing.is_yielded();
            }
            return true;
        }
        if self.coordinator.has_job() && self.coordinator.is_ready() {
            return false;
        }
        self.fishing.phase.active() && !self.fishing.is_yielded()
    }

    fn input_ack(&mut self, completed: bool, at: f64) {
        if let Some(job) = self.job.as_mut().filter(|job| job.walk_pending()) {
            job.walk_finished();
            let outcome = if completed {
                ResultKind::Unknown
            } else {
                ResultKind::Interrupted
            };
            if let Some(log) = self.learning.finish(outcome, at) {
                self.push_log(log);
            }
            if !completed {
                self.navigation_tick(Tick::Failed("이동 입력이 끊겨 경로를 중지했습니다."));
            }
            return;
        }
        if completed {
            if let Some(job) = &mut self.job {
                job.input_delivered(at);
                return;
            }
        } else {
            self.fishing.discard_pending_cast();
        }
        self.coordinator.ack(completed, at);
        self.macro_updates();
    }

    fn macro_step(&mut self, step: macro_step::Step) -> Option<GameInput> {
        match step {
            macro_step::Step::Input(motion) => Some(GameInput::Motion(motion)),
            macro_step::Step::Text { value, submit } => Some(GameInput::Text {
                text: value,
                submit,
            }),
            macro_step::Step::Travel { place } => {
                match self.navigation.desktop_move_place(place, now()) {
                    Ok(job) => self.job = Some(job),
                    Err(error) => {
                        self.coordinator.travel_done(false, now());
                        self.push_log(error.into());
                    }
                }
                None
            }
            macro_step::Step::Done | macro_step::Step::Failed(_) => None,
            macro_step::Step::Observe { .. } | macro_step::Step::Wait(_) => None,
        }
    }

    fn macro_updates(&mut self) {
        if self.coordinator.take_stats_change() {
            let session = self.coordinator.session_stats();
            let mut totals = self.macro_settings["stats"]
                .as_object()
                .cloned()
                .unwrap_or_default();
            let mut changed = false;
            for (key, value) in session.as_object().into_iter().flatten() {
                let delta = value
                    .as_u64()
                    .unwrap_or(0)
                    .saturating_sub(self.counted[key].as_u64().unwrap_or(0));
                if delta > 0 {
                    let total = totals.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
                    totals.insert(key.clone(), total.saturating_add(delta).into());
                    changed = true;
                }
            }
            self.counted = session;
            if changed {
                self.macro_settings["stats"] = totals.into();
                if self.macro_settings["stats_since"].is_null() {
                    self.macro_settings["stats_since"] = chrono::Utc::now().timestamp().into();
                }
                if let Err(error) = self.save(self.fishing.tuning) {
                    self.settings_error = Some(error);
                }
            }
        }
        for line in self.coordinator.take_logs() {
            self.push_log(line);
        }
        if let Some(patch) = self.coordinator.take_patch() {
            let old = self.macro_settings.clone();
            let mut config = self.macro_config();
            if let Some(groups) = patch.as_object() {
                for (group, value) in groups {
                    if let Some(values) = value.as_object() {
                        if !config[group].is_object() {
                            config[group] = serde_json::json!({});
                        }
                        config[group]
                            .as_object_mut()
                            .unwrap()
                            .extend(values.clone());
                    }
                }
            }
            config["macro_on"] = false.into();
            self.macro_settings = config;
            if let Err(error) = self.save(self.fishing.tuning) {
                self.macro_settings = old;
                self.settings_error = Some(error.clone());
                self.push_log(error);
            } else {
                self.settings_applied();
            }
        }
        if let Some(restart) = self.coordinator.take_release() {
            self.fishing.release(now());
            #[cfg(target_os = "android")]
            if std::mem::take(&mut self.resume_after_check)
                && self.navigation.route_parts(Place::Fish) > 0
            {
                self.fishing.stop("낚시 장소로 돌아갈 준비 중");
                self.resume_mobile_route();
            }
            if restart {
                self.fishing.stop("낚시 장소로 돌아갈 준비 중");
            }
        }
        self.record();
    }

    #[cfg(target_os = "android")]
    fn resume_mobile_route(&mut self) {
        match self.navigation.job(Task::Fish, now(), true) {
            Ok(job) => {
                self.job = Some(job);
                self.resume_route_retry = 0.;
            }
            Err(error) => {
                self.resume_route_retry = now() + 15.;
                self.push_log(format!("낚시 장소 복귀 실패 · 15초 뒤 다시 시도 · {error}"));
            }
        }
    }

    fn begin_fishing(&mut self) {
        if self.navigation.options.use_move || self.navigation.desktop.is_some() {
            match self.navigation.job(Task::Fish, now(), true) {
                Ok(job) => self.job = Some(job),
                Err(error) => self.block_fishing(error),
            }
        } else if let Err(error) = self.fishing.start(now()) {
            self.block_fishing(error);
        }
    }

    fn block_fishing(&mut self, error: &'static str) {
        self.fishing.stop(error);
        self.fish_backoff = (self.fish_backoff * 2.).clamp(30., 300.);
        self.fish_retry_at = now() + self.fish_backoff;
        self.push_log(format!(
            "{error} · {}초 뒤 다시 시도",
            self.fish_backoff as u64
        ));
    }

    #[cfg(any(target_os = "android", target_os = "macos", test))]
    fn standalone_route(&self) -> bool {
        !self.coordinator.active() && self.job.as_ref().is_some_and(Job::input_only)
    }

    fn record_desktop_sample(&mut self, keys: &[u16], at: f64) {
        if let Some(job) = self.job.as_mut() {
            job.record_desktop(keys, at);
        }
    }

    fn macro_config(&self) -> serde_json::Value {
        let mut config: serde_json::Value =
            serde_json::from_str(include_str!("../../frontend/desktop-defaults.json"))
                .expect("packaged configuration");
        if let (Some(defaults), Some(saved)) =
            (config.as_object_mut(), self.macro_settings.as_object())
        {
            for (key, value) in saved {
                if let (Some(base), Some(group)) = (
                    defaults.get_mut(key).and_then(|v| v.as_object_mut()),
                    value.as_object(),
                ) {
                    if key == "mpop" {
                        let mut templates = base.get("templates").cloned().unwrap_or_default();
                        if let (Some(stock), Some(custom)) = (
                            templates.as_object_mut(),
                            group.get("templates").and_then(|v| v.as_object()),
                        ) {
                            stock.extend(custom.clone());
                        }
                        base.extend(group.clone());
                        base.insert("templates".into(), templates);
                    } else {
                        base.extend(group.clone());
                    }
                } else {
                    defaults.insert(key.clone(), value.clone());
                }
            }
        }
        if let Some(places) = config["move"]["places"].as_array_mut() {
            for (key, name, feat) in [
                ("fish_spot", "낚시 장소", "mfish"),
                ("sell_spot", "물고기 판매 장소", "mfish"),
                ("craft_spot", "포션 제작 장소", "mcraft"),
                ("match_spot", "메모리 매치 장소", "mmatch"),
            ] {
                if !places
                    .iter()
                    .any(|place| place["key"].as_str() == Some(key))
                {
                    places
                        .push(serde_json::json!({"key":key,"name":name,"feat":feat,"route":null}));
                }
            }
        }
        #[cfg(target_os = "android")]
        {
            config["mfish"]["enabled"] = self.mobile_fishing.into();
            if !config["mitem"]["mobileItems"].is_array() {
                config["mitem"]["mobileItems"]=items::TIMED_ITEMS.iter().map(|(id,name,min)|serde_json::json!({"id":id,"name":name,"on":true,"trigger":"every","min":min,"amount":1,"biomes":[],"only":[],"not":[]})).collect();
            }
            for key in [
                "inventory_pos",
                "items_pos",
                "search_pos",
                "item_pos",
                "amount_pos",
                "use_pos",
            ] {
                if let Some(p) = self.navigation.positions.get(key) {
                    config["base"][key] = serde_json::json!(p);
                }
            }
            if let (Some(a), Some(b)) = (
                self.navigation.positions.get("item_ocr_a"),
                self.navigation.positions.get("item_ocr_b"),
            ) {
                config["base"]["ocr_region"] =
                    serde_json::json!([a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]);
            }
        }
        let biome = biome::settings().normalized();
        if !config["biome"].is_object() {
            config["biome"] = serde_json::json!({});
        }
        config["biome"]["enabled"] = biome.enabled.into();
        config["biome"]["safe_mode"] = biome.safe_mode.into();
        config["biome"]["safe_v2"] = biome.safe_v2.into();
        config["macro_on"] = self.coordinator.running.into();
        config
    }

    fn phase(&self) -> Phase {
        #[cfg(target_os = "android")]
        if self.resume_after_return || self.resume_route_retry > 0. {
            return Phase::Moving;
        }
        if now() < self.returning_until {
            return Phase::Moving;
        }
        match self.job.as_ref() {
            Some(job) if job.recording_at.is_some() => Phase::Recording,
            Some(job) if job.action == Task::Sell => Phase::Selling,
            Some(_) => Phase::Moving,
            None if self.fishing.phase.active() => self.fishing.phase,
            None if self.coordinator.active() => Phase::Moving,
            None => Phase::Idle,
        }
    }

    fn message(&self) -> Cow<'static, str> {
        if now() < self.returning_until {
            #[cfg(desktop)]
            if let Some(play) = &self.return_play {
                return play.status(self.returning_until - now()).into();
            }
            return "비공개 서버로 복귀 중".into();
        }
        if let Some(job) = self.job.as_ref() {
            return job.message().into();
        }
        self.coordinator
            .message()
            .map_or(Cow::Borrowed(self.fishing.message), Cow::Owned)
    }

    fn can_recover(&self, generation: i32) -> bool {
        self.coordinator.running && self.generation == generation && !self.cancel_recovery
    }

    fn stop_on_biome_exit(&mut self) {
        const MESSAGE: &str = "바이옴 감시 중 서버 이탈 · 전체 매크로와 자동 복귀 정지";
        self.stop(MESSAGE);
        self.push_log(MESSAGE.into());
        if let Some(biome) = self
            .macro_settings
            .get_mut("biome")
            .and_then(|v| v.as_object_mut())
        {
            biome.insert("enabled".into(), false.into());
        }
        if let Err(error) = self.save(self.fishing.tuning) {
            self.push_log(format!("바이옴 정지 상태 저장 실패 · {error}"));
        }
    }

    fn stop(&mut self, message: &'static str) {
        self.end_session(message, false)
    }

    fn end_session(&mut self, message: &'static str, resume_fishing: bool) {
        #[cfg(desktop)]
        if !resume_fishing {
            self.window_target = None;
        }
        if !resume_fishing {
            self.cancel_walk();
        }
        self.cancel_recovery = true;
        self.crash_until = None;
        self.generation = self.generation.wrapping_add(1);
        self.job = None;
        self.returning_until = 0.;
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        {
            self.return_play = None;
        }
        #[cfg(target_os = "android")]
        {
            self.mobile_fishing = false;
            self.resume_after_return = false;
            self.resume_after_check = false;
            self.resume_route_retry = 0.;
        }
        // Cancelling a server check releases fishing. Clear every deferred
        // resume first so the release cannot enqueue another walk.
        self.coordinator.stop_all(now());
        self.macro_updates();
        self.background_ocr = None;
        self.fishing.release(now());
        self.fishing.stop(message);
    }

    fn no_target(&mut self) {
        if now() < self.returning_until {
            return;
        }
        if self.coordinator.feature() == Some("startup_reset") {
            self.coordinator.missing_startup_target(now());
            self.macro_updates();
            return;
        }
        if self.coordinator.has_job() {
            let traveling = self.coordinator.traveling();
            self.coordinator
                .fail_current("Roblox 화면이 바뀌어 실행을 중지했습니다.".into(), now());
            if traveling {
                self.cancel_walk();
                self.job = None;
            }
            self.generation = self.generation.wrapping_add(1);
            self.macro_updates();
        }
        if let Some(job) = self.job.as_mut() {
            if job.desktop_recording()
                && job
                    .recording_at
                    .is_some_and(|start| now() - start < trail::RECORD_LIMIT)
            {
                // Focus can move to the Arrived button. Never count a held
                // key or text typed into another window as part of the path.
                job.pause_desktop_record(now());
                return;
            }
            if job.started || now() > job.deadline {
                self.stop("Roblox 화면이 바뀌어 이동 · 판매를 중지했습니다.");
            }
        } else {
            self.fishing.no_target(now());
        }
    }

    fn input_current(&self, generation: i32) -> bool {
        self.generation == generation && self.phase().active()
    }

    fn input_ready(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.window_mode() {
            // Window-addressed X11 events do not require a uinput device.
            return true;
        }
        self.input
    }

    fn record(&mut self) {
        let message = self.message();
        if self.logged.as_deref() == Some(message.as_ref()) {
            return;
        }
        let message = message.into_owned();
        self.push_log(message.clone());
        self.logged = Some(message);
    }

    fn push_log(&mut self, message: String) {
        let message = diagnostics::log_line(message);
        if self.log.len() == 300 {
            self.log.pop_front();
        }
        eprintln!("[acrux] {message}");
        self.log_seq += 1;
        self.log.push_back((
            chrono::Utc::now().timestamp_millis() as f64 / 1000.,
            message,
        ));
    }

    fn settings_applied(&mut self) {
        self.coordinator.update_items(&self.macro_settings);
        self.next_poll = 0.;
    }

    fn start_schedule(&mut self, config: serde_json::Value) -> Result<(), String> {
        self.coordinator.start(&config, now())?;
        self.macro_settings = config;
        self.next_poll = 0.;
        Ok(())
    }

    fn control(&mut self, action: Action) -> Result<(), String> {
        if action == Action::Stop {
            self.stop("중지됨");
            return Ok(());
        }
        if !self.capture || !self.input_ready() {
            return Err("화면 캡처와 입력을 먼저 준비하세요.".into());
        }
        if self.job.is_some() || now() < self.returning_until || self.coordinator.screen_job() {
            return Err("실행 중인 작업을 먼저 중지하세요.".into());
        }
        if action == Action::TestFish {
            return self.fishing.start_test(now()).map_err(str::to_owned);
        }
        if action == Action::Start && self.coordinator.running {
            return Err("이미 매크로가 실행 중입니다.".into());
        }
        #[cfg(desktop)]
        if action == Action::Start {
            let config = self.macro_config();
            // F3 can start the macro without invoking the desktop settings command.
            let navigation = Navigation::for_run(&config)?;
            let fishing = config["mfish"]["enabled"].as_bool().unwrap_or(false);
            if fishing {
                navigation.job(Task::Fish, now(), true)?;
                if self.fishing.calibration.is_none() {
                    return Err(
                        "낚시 버튼과 릴링 영역을 지정하거나 낚시 자동 보정을 먼저 실행하세요."
                            .into(),
                    );
                }
            }
            self.start_schedule(config)?;
            self.navigation = navigation;
            self.fishing.reset_failures();
            self.macro_since = Some(now());
            self.fish_retry_at = 0.;
            self.fish_backoff = 0.;
            self.empty_sales = 0;
            // Fishing already resets at the start of its route.
            if !fishing {
                self.coordinator.startup_reset(&self.macro_settings, now());
            }
            return Ok(());
        }
        if action == Action::Start {
            self.next_poll = 0.;
            self.fishing.reset_failures();
            self.macro_since = Some(now());
            self.empty_sales = 0;
        }
        if action == Action::Start && self.navigation.options.use_move {
            if self.fishing.calibration.is_none() {
                return Err("낚시 자동 보정을 먼저 실행하세요.".into());
            }
            #[cfg(target_os = "android")]
            self.navigation
                .job(Task::Sell, now(), false)
                .map_err(|error| {
                    format!("자동 낚시를 시작하려면 이동과 판매 설정을 마쳐 주세요. {error}")
                })?;
            self.job = Some(self.navigation.job(Task::Fish, now(), true)?);
            #[cfg(target_os = "android")]
            self.start_mobile_items_with_fishing();
            return Ok(());
        }
        let result = match action {
            Action::Calibrate => self.fishing.calibrate(now()),
            Action::Start => self.fishing.start(now()),
            Action::Stop | Action::TestFish => unreachable!(),
        }
        .map_err(str::to_owned);
        #[cfg(target_os = "android")]
        if result.is_ok() && action == Action::Start {
            self.start_mobile_items_with_fishing();
        }
        result
    }

    #[cfg(target_os = "android")]
    fn start_mobile_items_with_fishing(&mut self) {
        self.mobile_fishing = true;
        let cfg = self.macro_config();
        if cfg["mitem"]["enabled"] == true {
            let _ = self.start_schedule(cfg);
        }
    }

    fn arrive_desktop(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(Job::desktop_recording) {
            return false;
        }
        let _ = self.save_arrival();
        true
    }

    fn save_arrival(&mut self) -> Result<(), &'static str> {
        let job = self
            .job
            .as_mut()
            .filter(|j| j.desktop_recording())
            .ok_or("스폰에서 경로를 기록하는 중에 눌러 주세요.")?;
        let result = job.finish_desktop_record(now()).and_then(|(index, route)| {
            let mut config = self.macro_config();
            let place = config["move"]["places"]
                .as_array_mut()
                .and_then(|places| places.get_mut(index))
                .ok_or("길을 저장할 장소가 없습니다.")?;
            place["route"] = route;
            let navigation = Navigation::routes(&config)?;
            let previous = std::mem::replace(&mut self.macro_settings, config);
            if let Err(error) = self.save(self.fishing.tuning) {
                self.macro_settings = previous;
                self.settings_error = Some(error);
                return Err("길 기록을 저장하지 못했습니다.");
            }
            self.settings_error = None;
            self.navigation = navigation;
            self.routes_version += 1;
            self.stop("스폰 타일 경로를 저장했습니다.");
            Ok(())
        });
        if let Err(error) = result {
            if let Some(job) = self.job.as_mut() {
                job.arrival_failed(error);
            }
        }
        self.record();
        result
    }

    fn task(&mut self, task: Task) -> Result<(), &'static str> {
        if !self.input_ready() {
            return Err("게임 입력을 먼저 준비하세요.");
        }
        if !self.capture && task.needs_capture() {
            return Err("화면 캡처와 입력을 먼저 준비하세요.");
        }
        if self.phase().active() {
            return Err("실행 중인 작업을 먼저 중지하세요.");
        }
        self.job = Some(self.navigation.job(task, now(), false)?);
        Ok(())
    }

    fn edit_navigation(
        &mut self,
        edit: impl FnOnce(&mut Navigation) -> Result<(), &'static str>,
    ) -> Result<(), String> {
        let previous = self.navigation.clone();
        if let Err(error) = edit(&mut self.navigation) {
            self.navigation = previous;
            return Err(error.into());
        }
        if let Err(error) = self.save(self.fishing.tuning) {
            self.navigation = previous;
            return Err(error);
        }
        Ok(())
    }
}

fn game_available() -> bool {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    return desktop::game_available();
    #[cfg(target_os = "android")]
    return android::game_available();
    #[cfg(not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    )))]
    false
}

fn open_url(_app: &tauri::AppHandle, url: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    return android::open_url(_app, url);
    #[cfg(target_os = "windows")]
    return windows::open_url(url);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return std::process::Command::new(if cfg!(target_os = "linux") {
        "xdg-open"
    } else {
        "open"
    })
    .arg(url)
    .spawn()
    .map(|_| ())
    .map_err(|error| error.to_string());
    #[allow(unreachable_code)]
    Err("브라우저를 열 수 없습니다.".into())
}

static PRIVATE_SCREEN: Mutex<()> = Mutex::new(());

fn private_link(state: &Runtime) -> Option<String> {
    let config = state.macro_config();
    let link = |value: &serde_json::Value| value.as_str().and_then(server_check::roblox_deep_link);
    link(&config["ret"]["ps_link"])
        .or_else(|| server_check::roblox_deep_link(&biome::settings().ps_link))
}

fn check_private_server(progress: impl Fn(&str)) -> serde_json::Value {
    use serde_json::json;
    let link = private_link(&runtime()).is_some();
    let unavailable = |why| json!({"own": null, "why": why, "link": link});
    let Ok(_screen) = PRIVATE_SCREEN.try_lock() else {
        return unavailable("busy");
    };
    #[cfg(not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    )))]
    return unavailable("error");
    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    ))]
    {
        #[cfg(target_os = "macos")]
        if macos::check_input().is_err() {
            return unavailable("perm");
        }
        let mobile = cfg!(target_os = "android");
        let (job, generation, fishing) = {
            let state = runtime();
            if now() < state.returning_until {
                return unavailable("returning");
            }
            if !state.capture || !state.input_ready() {
                return unavailable("perm");
            }
            if state.fishing.phase == Phase::Calibrating || state.fishing.testing() {
                return unavailable(if mobile { "other" } else { "cal" });
            }
            if matches!(state.coordinator.feature(), Some("mpop" | "mblood")) {
                return unavailable("popping");
            }
            if state.job.is_some() || state.coordinator.active() {
                return unavailable(if mobile { "other" } else { "busy" });
            }
            let config = state.macro_config();
            #[cfg(target_os = "android")]
            let config = {
                let mut config = config;
                config["move"]["reset_wait"] =
                    serde_json::json!(state.navigation.options.reset_wait);
                config
            };
            let job = if mobile {
                server_check::ScreenJob::mobile(&config, &state.navigation.positions, now())
            } else {
                Some(server_check::ScreenJob::new(&config, true, now()))
            };
            let Some(job) = job else {
                return unavailable("menu_pos");
            };
            (job, state.generation, state.fishing.phase.active())
        };
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        {
            if !desktop::game_available() {
                return unavailable("no_roblox");
            }
            if game_window::prepare(true).is_err() {
                return unavailable("error");
            }
        }
        #[cfg(target_os = "android")]
        let _foreground = match android::bring_game_forward() {
            Ok(guard) => guard,
            Err(_) => return unavailable("no_roblox"),
        };
        {
            let mut state = runtime();
            if state.generation != generation
                || state.job.is_some()
                || state.fishing.testing()
                || state.fishing.phase == Phase::Calibrating
            {
                return unavailable("busy");
            }
            if let Err(why) = state.coordinator.check_server(job, mobile) {
                return unavailable(why);
            }
            #[cfg(target_os = "android")]
            {
                state.resume_after_check = fishing;
            }
        }
        let mut waiting = mobile && fishing;
        if waiting {
            progress("waiting");
        } else {
            progress("checking");
        }
        let mut timeout = now() + if waiting { 60. } else { 42. };
        loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let mut state = runtime();
            if let Some(result) = state.coordinator.server_result() {
                if !result["error"].is_null() {
                    return unavailable("error");
                }
                return json!({"own": result["own"], "why": result["why"], "link": link});
            }
            if state.generation != generation {
                return unavailable("error");
            }
            if now() >= timeout {
                state.coordinator.stop_feature("ps_check", now());
                state.generation = state.generation.wrapping_add(1);
                #[cfg(target_os = "android")]
                if waiting {
                    state.resume_after_check = false;
                }
                state.macro_updates();
                return unavailable("stuck");
            }
            if waiting && state.coordinator.is_ready() {
                waiting = false;
                timeout = now() + 35.;
                drop(state);
                progress("checking");
            }
        }
    }
}

fn return_private_server() -> serde_json::Value {
    begin_return(false, None)
}

fn begin_return(test: bool, recovery: Option<i32>) -> serde_json::Value {
    use serde_json::json;
    let error = |why| json!({"ok": false, "why": why});
    let Ok(_screen) = PRIVATE_SCREEN.try_lock() else {
        return error("busy");
    };
    #[cfg(not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    )))]
    return error("error");
    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    ))]
    {
        let (link, generation) = {
            let mut state = runtime();
            if recovery.is_some_and(|generation| !state.can_recover(generation)) {
                return error("cancelled");
            }
            // An explicit test must never fall back to a different server.
            let link = if test {
                state.macro_settings["ret"]["ps_link"]
                    .as_str()
                    .and_then(server_check::roblox_deep_link)
            } else {
                private_link(&state)
            };
            let Some(link) = link else {
                return error("no_link");
            };
            if now() < state.returning_until {
                return error("returning");
            }
            if state.job.is_some()
                || state.coordinator.has_job()
                || state.coordinator.observation().is_some()
                || (recovery.is_none() && state.coordinator.running)
                || state.fishing.phase == Phase::Calibrating
                || state.fishing.testing()
            {
                return error("busy");
            }
            state.generation = state.generation.wrapping_add(1);
            #[cfg(target_os = "android")]
            {
                state.resume_after_return = state.fishing.phase.active();
            }
            state.fishing.stop("비공개 서버로 복귀 중");
            #[cfg(desktop)]
            {
                state.window_target = None;
            }
            state.returning_until = now() + 45.;
            state.record();
            (link, state.generation)
        };
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        let original_log = server_check::join_cursor();
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        let launched = desktop::rejoin(&link, generation);
        #[cfg(target_os = "android")]
        let launched = android::rejoin(&link, generation);
        if let Err(reason) = launched {
            let mut state = runtime();
            if state.generation == generation {
                state.returning_until = 0.;
                #[cfg(target_os = "android")]
                {
                    state.resume_after_return = false;
                }
                state.push_log(reason.clone());
            }
            #[cfg(target_os = "windows")]
            return json!({"ok":false,"why":"launch","message":reason});
            #[cfg(not(target_os = "windows"))]
            return error("error");
        }
        #[cfg(target_os = "android")]
        let manual = false;
        #[cfg(desktop)]
        let manual;
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        {
            {
                let mut state = runtime();
                if state.generation != generation {
                    return error("error");
                }
                let config = state.macro_config();
                let max_time = config["play"]["max_time"]
                    .as_f64()
                    .unwrap_or(300.)
                    .clamp(10., 600.);
                state.returning_until = now() + if test { max_time.min(90.) } else { max_time };
                let play = server_check::Play::new(&config, false);
                manual = play.manual();
                state.return_play = Some(play);
                state.push_log("서버 복귀 · 게임 입장 확인 대기".into());
                state.record();
            }
            std::thread::spawn(move || server_check::watch_join(generation, original_log));
        }
        json!({"ok":true, "why":"", "manual":manual})
    }
}

#[tauri::command]
async fn desktop_return_private() -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    macos::check_input()?;
    tauri::async_runtime::spawn_blocking(|| begin_return(true, None))
        .await
        .map_err(|error| error.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Calibrate,
    TestFish,
    Start,
    Stop,
}

#[tauri::command]
fn status(since: Option<u64>) -> Status {
    let mut state = runtime();
    state.record();
    let mut result = state.status();
    if let Some(since) = since {
        let first = state.log_seq - state.log.len() as u64 + 1;
        result.logs = state.log.iter().zip(first..)
            .filter(|(_, id)| *id > since)
            .map(|((time, msg), seq)| serde_json::json!({"seq":seq, "time":time, "msg":msg, "color":"d"}))
            .collect();
    }
    result
}

#[tauri::command]
fn control(action: Action, generation: Option<i32>) -> Result<Status, String> {
    if action != Action::Stop {
        {
            let state = runtime();
            if generation.is_some_and(|g| g != state.generation) {
                return Err("이전 실행 요청이 취소됐습니다.".into());
            }
        }
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        if let Err(error) = game_window::prepare(true) {
            if runtime().window_mode()
                || cfg!(target_os = "macos")
                || action != Action::Start
                || !desktop::game_available()
            {
                return Err(error);
            }
        }
    }
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    let geometry = desktop::geometry();
    let mut state = runtime();
    if action != Action::Stop && generation.is_some_and(|g| g != state.generation) {
        return Err("이전 실행 요청이 취소됐습니다.".into());
    }
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    if action != Action::Stop {
        if let Some(geometry) = geometry {
            let config = state.macro_config();
            if config["mfish"]["enabled"].as_bool().unwrap_or(false) || action == Action::Calibrate
            {
                state
                    .fishing
                    .configure_positions(&config["mfish"], geometry)?;
            }
        }
    }
    state.control(action)?;
    state.record();
    Ok(state.status())
}

#[tauri::command]
fn macro_action(
    action: String,
    payload: serde_json::Value,
    generation: Option<i32>,
) -> Result<Status, String> {
    if action == "start" {
        return control(Action::Start, generation);
    }
    if action == "stop" {
        return control(Action::Stop, generation);
    }
    let stopping = action.ends_with("_stop");
    {
        let state = runtime();
        if generation.is_some_and(|expected| expected != state.generation) {
            return Err("이전 실행 요청이 취소됐습니다.".into());
        }
        #[cfg(not(target_os = "macos"))]
        if !stopping && (!state.capture || !state.input_ready()) {
            return Err("게임 캡처와 입력을 먼저 연결하세요.".into());
        }
    }
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    if !stopping {
        game_window::prepare(true)?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    if !stopping {
        return Err("이 매크로 동작은 아직 데스크톱에만 연결돼 있습니다.".into());
    }
    let mut state = runtime();
    if generation.is_some_and(|expected| expected != state.generation) {
        return Err("이전 실행 요청이 취소됐습니다.".into());
    }
    if !stopping && state.job.is_some() {
        return Err("이동 작업이 끝난 뒤 다시 시도하세요.".into());
    }
    let cancel_current = stopping && action.strip_suffix("_stop") == state.coordinator.feature();
    let cancel_travel = cancel_current && state.coordinator.traveling();
    let config = state.macro_config();
    state
        .coordinator
        .action(&action, &payload, &config, now())?;
    if !stopping || cancel_current {
        state.generation = state.generation.wrapping_add(1);
        state.background_ocr = None;
    }
    if cancel_travel {
        state.cancel_walk();
        state.job = None;
    }
    if action == "mfish_stop" {
        state.fishing.stop("자동 낚시 중지됨");
    }
    state.macro_updates();
    Ok(state.status())
}

#[tauri::command]
fn macro_settings() -> serde_json::Value {
    runtime().macro_config()
}

#[tauri::command]
fn save_macro_settings(
    mut config: serde_json::Value,
    edit_places: Option<u64>,
) -> Result<serde_json::Value, String> {
    if !config.is_object() {
        return Err("설정 형식을 확인하세요.".into());
    }
    let mut state = runtime();
    if state.phase().active() && !state.coordinator.running {
        return Err("실행 중인 작업을 먼저 중지하세요.".into());
    }
    let current = state.macro_config();
    #[cfg(desktop)]
    state.validate_window_mode(&mut config)?;
    if let Some(version) = edit_places {
        if version != state.routes_version {
            return Err("장소가 변경됐습니다. 다시 시도하세요.".into());
        }
    } else {
        config["move"]["places"] = current["move"]["places"].clone();
    }
    config["stats"] = current["stats"].clone();
    config["stats_since"] = current["stats_since"].clone();
    let places_changed = config["move"]["places"] != current["move"]["places"];
    #[cfg(desktop)]
    let updated_navigation = if state.coordinator.running
        && (config["move"] != current["move"]
            || config["mfish"] != current["mfish"]
            || config["base"] != current["base"])
    {
        let nav = Navigation::for_run(&config)?;
        if config["mfish"]["enabled"] == true {
            nav.job(Task::Fish, now(), true)?;
        }
        Some(nav)
    } else {
        None
    };
    config["macro_on"] = false.into();
    let mut tuning = serde_json::to_value(state.fishing.tuning).map_err(|e| e.to_string())?;
    for (ui, key) in [
        ("bite_max", "biteSeconds"),
        ("lead_ms", "leadMs"),
        ("target_pct", "targetPercent"),
        ("click_gap_ms", "clickGapMs"),
        ("cast_retry", "castRetries"),
    ] {
        if let Some(value) = config["mfish"].get(ui) {
            tuning[key] = value.clone();
        }
    }
    let tuning: Tuning =
        serde_json::from_value(tuning).map_err(|_| "낚시 설정의 숫자 형식을 확인하세요.")?;
    let tuning = tuning.validate()?;
    let source = &config["biome"];
    let biome = serde_json::from_value::<biome::Settings>(serde_json::json!({
        // Only the explicit start/stop command may change this flag. A
        // debounced edit may have been queued before a disconnect.
        "enabled":current["biome"]["enabled"],
        "webhooks":source.get("webhooks").cloned().unwrap_or(serde_json::json!([])),
        "psLink":source["ps_link"].as_str().unwrap_or(""),
        "player":source["player"].as_str().unwrap_or(""),
        "everyone":true,"mentions":source.get("everyone").cloned().unwrap_or(serde_json::json!({})),
        "roles":source.get("roles").cloned().unwrap_or(serde_json::json!({})),
        "safeMode":source["safe_mode"].as_bool().unwrap_or(true),
        "safeV2":source["safe_v2"].as_bool().unwrap_or(false)
    }))
    .map_err(|_| "바이옴 설정 형식을 확인하세요.")?
    .normalized();
    biome.validate()?;
    if !config["biome"].is_object() {
        config["biome"] = serde_json::json!({});
    }
    config["biome"]["enabled"] = biome.enabled.into();
    config["biome"]["safe_mode"] = biome.safe_mode.into();
    config["biome"]["safe_v2"] = biome.safe_v2.into();
    let online = online::Settings {
        share: config["online_share"].as_bool().unwrap_or(true),
        ..online::settings()
    };
    state.persist_profile(&Profile {
        biome: biome.clone(),
        online: online.clone(),
        discord: state.discord.clone(),
        reel_learning: state.fishing.reel_learning,
        calibration: state.fishing.calibration,
        fish_anchors: state.fishing.anchors.clone(),
        tuning,
        totals: state.totals,
        navigation: if cfg!(any(
            target_os = "windows",
            target_os = "linux",
            target_os = "macos"
        )) {
            Navigation::default()
        } else {
            state.navigation.clone()
        },
        macro_settings: config.clone(),
    })?;
    if places_changed {
        state.routes_version += 1;
    }
    #[cfg(desktop)]
    if let Some(nav) = updated_navigation {
        state.navigation = nav;
    }
    state.macro_settings = config;
    state.settings_applied();
    state.fishing.tuning = tuning;
    #[cfg(desktop)]
    if state.coordinator.running {
        if !coordinator::FEATURES
            .iter()
            .any(|&key| state.macro_settings[key]["enabled"] == true)
        {
            state.stop("실행할 기능이 없어 중지했습니다.");
        } else if current["mfish"]["enabled"] == true
            && state.macro_settings["mfish"]["enabled"] != true
        {
            if !state.coordinator.traveling()
                && state
                    .job
                    .as_ref()
                    .is_some_and(|job| matches!(job.action, Task::Fish | Task::Sell))
            {
                state.cancel_walk();
                state.job = None;
                state.generation = state.generation.wrapping_add(1);
            }
            state.fishing.stop("자동 낚시 꺼짐");
        }
    }
    if !state.coordinator.running && !state.coordinator.screen_job() {
        state.generation = state.generation.wrapping_add(1);
    }
    biome::configure(biome);
    online::load(online);
    Ok(state.macro_config())
}

// Focus must succeed before publishing a job to the worker. A stop during
// activation invalidates this request and cannot cancel a later job.
fn desktop_job(
    needs_capture: bool,
    recording: bool,
    start: impl FnOnce(&mut Runtime) -> Result<(), &'static str>,
) -> Result<(), String> {
    let generation = {
        let state = runtime();
        if state.phase().active() {
            return Err("실행 중인 작업을 먼저 중지하세요.".into());
        }
        state.generation
    };
    #[cfg(desktop)]
    if recording {
        #[cfg(target_os = "macos")]
        macos::focus_recording()?;
        #[cfg(not(target_os = "macos"))]
        desktop::focus_game()?;
    } else {
        game_window::prepare(needs_capture)?;
    }
    let mut state = runtime();
    if state.generation != generation || state.phase().active() {
        return Err("이전 실행 요청이 취소됐습니다.".into());
    }
    if !state.input_ready() || (recording && !state.input) {
        return Err("게임 입력을 먼저 준비하세요.".into());
    }
    let config = state.macro_config();
    state.navigation = if needs_capture {
        Navigation::from_saved(&config)?
    } else {
        Navigation::routes(&config)?
    };
    start(&mut state)?;
    state.generation = state.generation.wrapping_add(1);
    state.record();
    Ok(())
}

#[tauri::command]
fn desktop_record(place: usize) -> Result<(), String> {
    desktop_job(false, true, |state| {
        state.job = Some(state.navigation.desktop_record(place, now())?);
        Ok(())
    })
}

#[tauri::command]
fn desktop_move_place(place: usize) -> Result<(), String> {
    desktop_job(false, false, |state| {
        state.job = Some(state.navigation.desktop_move_place(place, now())?);
        Ok(())
    })
}

#[tauri::command]
fn desktop_route_clear(place: usize) -> Result<(), String> {
    let mut state = runtime();
    if state.phase().active() {
        return Err("실행 중인 작업을 먼저 중지하세요.".into());
    }
    let mut config = state.macro_config();
    let selected = config["move"]["places"]
        .as_array_mut()
        .and_then(|places| places.get_mut(place))
        .ok_or("지울 장소를 찾을 수 없습니다.")?;
    selected["route"] = serde_json::Value::Null;
    let navigation = Navigation::routes(&config)?;
    let old = std::mem::replace(&mut state.macro_settings, config);
    if let Err(error) = state.save(state.fishing.tuning) {
        state.macro_settings = old;
        return Err(error);
    }
    state.navigation = navigation;
    state.routes_version += 1;
    Ok(())
}
#[tauri::command]
async fn desktop_pick_region() -> Result<Vec<f64>, String> {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    return tauri::async_runtime::spawn_blocking(desktop::pick_region)
        .await
        .map_err(|e| e.to_string())?;
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    Err("이 환경에서는 화면 영역 지정을 지원하지 않습니다.".into())
}
#[tauri::command]
fn desktop_mac_access(action: String) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    return Ok(serde_json::json!(macos::access_action(&action)?));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = action;
        Err("macOS에서만 사용할 수 있습니다.".into())
    }
}

#[cfg(desktop)]
fn preview_snapshot() -> Result<Vec<u8>, String> {
    if runtime().window_mode() {
        return game_window::preview();
    }
    #[cfg(target_os = "macos")]
    macos::focus_for_preview()?;
    #[cfg(not(target_os = "macos"))]
    desktop::focus_game()?;
    desktop::snapshot()
}

#[tauri::command]
async fn desktop_snapshot(app: tauri::AppHandle) -> Result<tauri::ipc::Response, String> {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    {
        let result = tauri::async_runtime::spawn_blocking(preview_snapshot)
            .await
            .map_err(|e| e.to_string());
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_focus();
        }
        result?.map(tauri::ipc::Response::new)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = app;
        Err("이 환경에서는 게임 화면 연결을 지원하지 않습니다.".into())
    }
}
#[tauri::command]
async fn desktop_open_game() -> Result<Status, String> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    tauri::async_runtime::spawn_blocking(desktop::open_game)
        .await
        .map_err(|e| e.to_string())??;
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(|| {
            if desktop::focus_game().is_ok() {
                return Ok(());
            }
            std::process::Command::new("cmd")
                .args(["/C", "start", "", "roblox://placeId=15532962292"])
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Roblox를 열지 못했습니다: {e}"))
        })
        .await
        .map_err(|e| e.to_string())??;
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    return Err("이 환경에서는 게임 실행을 지원하지 않습니다.".into());
    Ok(runtime().status())
}

#[tauri::command]
fn save_tuning(tuning: Tuning) -> Result<Status, String> {
    let mut state = runtime();
    if state.phase().active() {
        return Err("실행 중인 작업을 먼저 중지하세요.".into());
    }
    let tuning = tuning.validate()?;
    state.save(tuning)?;
    state.fishing.tuning = tuning;
    state.settings_error = None;
    Ok(state.status())
}

#[tauri::command]
fn route_learning(action: String, id: Option<i64>) -> Result<serde_json::Value, String> {
    let mut state = runtime();
    let status = state.learning.command(&action, id)?;
    if matches!(action.as_str(), "acceptSharing" | "share" | "shareTiles") {
        state.learning.connect_collection();
    }
    Ok(status)
}

#[tauri::command]
fn navigation_status() -> serde_json::Value {
    let state = runtime();
    serde_json::to_value(NavigationStatus {
        options: state.navigation.options,
        positions: &state.navigation.positions,
        fish: state.navigation.route_parts(Place::Fish),
        sell: state.navigation.route_parts(Place::Sell),
    })
    .expect("navigation status serializes")
}

#[tauri::command]
fn save_navigation(options: Options) -> Result<(), String> {
    let mut state = runtime();
    if state.phase().active() {
        return Err("실행 중인 작업을 먼저 중지하세요.".into());
    }
    let options = options.validate()?;
    state.edit_navigation(|nav| {
        nav.options = options;
        Ok(())
    })
}

#[tauri::command]
fn desktop_navigation() -> Result<(), String> {
    if !cfg!(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos"
    )) {
        return Err("Windows에서만 게임 입력을 사용할 수 있습니다.".into());
    }
    let mut state = runtime();
    if state.job.is_some()
        || state.coordinator.has_job()
        || (state.phase().active() && !state.coordinator.running)
    {
        return Err("실행 중인 작업을 먼저 중지하세요.".into());
    }
    let config = state.macro_config();
    state.navigation = if state.coordinator.running {
        Navigation::for_run(&config)?
    } else {
        Navigation::routes(&config)?
    };
    Ok(())
}

#[tauri::command]
fn desktop_task(task: Task) -> Result<(), String> {
    if !cfg!(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos"
    )) {
        return Err("Windows에서만 게임 입력을 사용할 수 있습니다.".into());
    }
    desktop_job(task.needs_capture(), false, |state| state.task(task))
}

#[tauri::command]
fn desktop_arrive() -> Result<(), String> {
    runtime().save_arrival().map_err(str::to_owned)
}

#[tauri::command]
async fn desktop_pick() -> Result<vision::Point, String> {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    return tauri::async_runtime::spawn_blocking(desktop::pick)
        .await
        .map_err(|e| e.to_string())?;
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    Err("이 환경에서는 화면 위치 지정을 지원하지 않습니다.".into())
}

#[tauri::command]
fn desktop_cancel_pick() {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    desktop::cancel_pick();
}

#[tauri::command]
fn clear_navigation() -> Result<(), String> {
    let mut state = runtime();
    if state.phase().active() {
        return Err("실행 중인 작업을 먼저 중지하세요.".into());
    }
    state.edit_navigation(|nav| {
        nav.positions.clear();
        nav.set_path(Place::Fish, None);
        nav.set_path(Place::Sell, None);
        Ok(())
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Reset {
    Calibration,
    Reel,
    Session,
    Total,
    Log,
}

#[tauri::command]
fn reset(kind: Reset) -> Result<Status, String> {
    let mut state = runtime();
    match kind {
        Reset::Reel => {
            if state.phase().active() {
                return Err("릴링 측정값을 초기화하려면 실행 중인 작업을 멈춰 주세요.".into());
            }
            let previous = std::mem::take(&mut state.fishing.reel_learning);
            if let Err(error) = state.save(state.fishing.tuning) {
                state.fishing.reel_learning = previous;
                return Err(error);
            }
        }
        Reset::Session => state.fishing.stats = Stats::default(),
        Reset::Log => {
            state.log.clear();
            biome::clear_log();
        }
        Reset::Calibration | Reset::Total => {
            let previous = (state.fishing.calibration, state.totals);
            let mut old_anchors = None;
            match kind {
                Reset::Calibration => {
                    state.stop("보정 초기화");
                    state.fishing.calibration = None;
                    old_anchors = Some(std::mem::take(&mut state.fishing.anchors));
                }
                Reset::Total => state.totals = Stats::default(),
                _ => unreachable!(),
            }
            if let Err(error) = state.save(state.fishing.tuning) {
                (state.fishing.calibration, state.totals) = previous;
                if let Some(anchors) = old_anchors {
                    state.fishing.anchors = anchors;
                }
                return Err(error);
            }
            if matches!(kind, Reset::Total) {
                state.fishing.stats = Stats::default();
            }
        }
    }
    Ok(state.status())
}

#[tauri::command]
fn fishing_log() -> Vec<String> {
    let mut lines: Vec<String> = runtime()
        .log
        .iter()
        .rev()
        .map(|(_, text)| text.clone())
        .collect();
    lines.extend(biome::status().logs);
    lines.truncate(300);
    lines
}

#[tauri::command]
fn mobile_report_options(
    _app: tauri::AppHandle,
    options: serde_json::Value,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "android")]
    {
        android::report_options(&_app, options)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = options;
        Err("Android에서 사용할 수 있습니다.".into())
    }
}
#[tauri::command]
fn mobile_clipboard(
    _app: tauri::AppHandle,
    action: String,
    text: Option<String>,
) -> Result<String, String> {
    if !matches!(action.as_str(), "copy" | "paste")
        || text.as_ref().is_some_and(|t| t.len() > 2 * 1024 * 1024)
    {
        return Err("길 공유 요청을 확인하세요.".into());
    }
    #[cfg(target_os = "android")]
    {
        android::clipboard(&_app, &action, text)
    }
    #[cfg(not(target_os = "android"))]
    Err("Android에서 사용할 수 있습니다.".into())
}
#[tauri::command]
fn android_setup(
    _app: tauri::AppHandle,
    action: String,
    options: Option<serde_json::Value>,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    return android::setup(&_app, &action, options);
    #[cfg(not(target_os = "android"))]
    {
        let _ = (action, options);
        Err("안드로이드에서만 사용할 수 있습니다.".into())
    }
}

#[tauri::command]
fn biome_status() -> biome::Status {
    biome::status()
}

fn launch_biome_server(link: &str) -> Result<(), String> {
    // This is a join, not recovery. Never force-close an existing game.
    #[cfg(target_os = "windows")]
    return server_check::open_private_link(link, windows::open_url).map(|_| ());
    #[cfg(target_os = "linux")]
    return linux::join_game(link);
    #[cfg(target_os = "macos")]
    return macos::open(link);
    #[cfg(target_os = "android")]
    return android::join_game(link);
    #[allow(unreachable_code)]
    Err("이 환경에서는 비공개 서버를 열 수 없습니다.".into())
}

fn apply_biome(edit: biome::Edit) -> Result<biome::Status, String> {
    // An overlay and a settings window can both issue a start. Serialize
    // them, but never call back into the platform with the runtime locked.
    static EDIT: Mutex<()> = Mutex::new(());
    let _editing = EDIT.lock().unwrap_or_else(|p| p.into_inner());
    let mut state = runtime();
    let previous = biome::settings();
    let mut settings = edit.apply(previous.clone());
    settings.validate()?;
    #[cfg(target_os = "android")]
    let changed = settings.enabled != previous.enabled;
    if let Some(link) = settings.start_link(previous.enabled)? {
        let _screen = PRIVATE_SCREEN
            .try_lock()
            .map_err(|_| "비공개 서버 작업이 진행 중입니다.")?;
        if state.returning_until > now() {
            return Err("비공개 서버로 복귀 중입니다.".into());
        }
        drop(state);
        #[cfg(desktop)]
        let cursor = biome::LaunchLogs::snapshot();
        launch_biome_server(&link)?;
        state = runtime();
        // Retain unrelated fields saved while the OS opened Roblox.
        settings = biome::settings();
        settings.enabled = true;
        state.save_biome_profile(state.fishing.tuning, settings.clone())?;
        #[cfg(desktop)]
        biome::start_after(settings, cursor);
        #[cfg(target_os = "android")]
        biome::configure(settings);
    } else {
        state.save_biome_profile(state.fishing.tuning, settings.clone())?;
        biome::configure(settings);
    }
    // Opening Roblox can suspend the WebView before it gets the reply.
    // Start/stop the service here for both the app and the overlay.
    #[cfg(target_os = "android")]
    if changed {
        drop(state);
        if let Err(error) = android::refresh_biome() {
            let state = runtime();
            let mut current = biome::settings();
            if current.enabled {
                current.enabled = false;
                biome::configure(current);
                state.save(state.fishing.tuning)?;
            }
            return Err(error);
        }
    }
    Ok(biome::status())
}

#[tauri::command]
async fn save_biome(edit: biome::Edit) -> Result<biome::Status, String> {
    tauri::async_runtime::spawn_blocking(move || apply_biome(edit))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn biome_test() -> Result<(), String> {
    biome::test()
}

#[tauri::command]
fn biome_transport(_app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "android")]
    return android::transport(&_app);
    #[cfg(not(target_os = "android"))]
    Ok(serde_json::json!({"connection": "off", "testOutput": "", "testUntil": 0}))
}

#[tauri::command]
fn online_status() -> serde_json::Value {
    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    ))]
    online::start();
    serde_json::json!({"online": online::count(), "share": online::settings().share})
}

#[tauri::command]
fn save_online(share: bool) -> Result<(), String> {
    let state = runtime();
    let previous = online::settings();
    online::load(online::Settings {
        share,
        ..previous.clone()
    });
    if let Err(error) = state.save(state.fishing.tuning) {
        online::load(previous);
        return Err(error);
    }
    Ok(())
}

#[tauri::command]
fn desktop_update_status(app: tauri::AppHandle, skip: bool) -> serde_json::Value {
    #[cfg(desktop)]
    return updates::status(&app, skip);
    #[cfg(mobile)]
    {
        let _ = (app, skip);
        serde_json::json!({"phase":"ready"})
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(desktop)]
    if updates::forward() {
        return;
    }
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::plugin());
    let context = tauri::generate_context!();
    #[cfg(desktop)]
    let command = background::Command::current();
    #[cfg(desktop)]
    let context = {
        let mut context = context;
        if command != background::Command::Show {
            context.config_mut().app.windows[0].create = false;
        }
        context
    };
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
        let command = background::Command::parse(args.get(1..).unwrap_or_default());
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || background::dispatch(&handle, command));
    }));
    let app = builder
        .setup(move |app| {
            #[cfg(desktop)]
            if !command.starts_session() {
                // A control-only invocation without an existing instance.
                app.handle().exit(0);
                return Ok(());
            }
            LazyLock::force(&SESSION_STARTED);
            let dir = app.path().app_config_dir()?;
            fs::create_dir_all(&dir)?;
            runtime().load(dir.join("main-port-profile.json"));
            {
                let mut state = runtime();
                state.learning.connect_collection();
                if state.settings_error.is_none() {
                    state.settings_error = state.save(state.fishing.tuning).err();
                }
            }
            #[cfg(desktop)]
            {
                background::init(app.handle(), command);
                updates::start(app.handle().clone());
            }
            #[cfg(target_os = "android")]
            android::remember_app(app.handle().clone());
            #[cfg(mobile)]
            discord::start();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            #[cfg(desktop)]
            background::desktop_window,
            desktop_update_status,
            status,
            biome_status,
            biome_transport,
            save_biome,
            biome_test,
            online_status,
            save_online,
            discord::discord_state,
            discord::discord_login,
            discord::discord_open_page,
            discord::discord_cancel,
            discord::discord_logout,
            desktop_ui::desktop_diagnostic,
            desktop_ui::cancel_recovery,
            desktop_ui::clear_desktop_install,
            desktop_ui::desktop_release_notes,
            desktop_ui::desktop_link,
            mobile_routes::mobile_routes,
            mobile_clipboard,
            mobile_report_options,
            mobile_items::mobile_item_settings,
            mobile_items::save_mobile_items,
            mobile_items::mobile_item_action,
            mods::mods_list,
            mods::mods_install,
            mods::mods_remove,
            mods::mods_store,
            mods::mods_get,
            desktop_ui::desktop_edit_place,
            desktop_ui::desktop_places,
            desktop_ui::desktop_play_test,
            desktop_return_private,
            control,
            macro_action,
            save_tuning,
            macro_settings,
            save_macro_settings,
            desktop_record,
            desktop_move_place,
            desktop_route_clear,
            desktop_pick_region,
            desktop_mac_access,
            desktop_snapshot,
            desktop_open_game,
            android_setup,
            reset,
            fishing_log,
            route_learning,
            navigation_status,
            save_navigation,
            clear_navigation,
            desktop_navigation,
            desktop_task,
            desktop_arrive,
            desktop_pick,
            desktop_cancel_pick
        ])
        .build(context)
        .expect("could not launch Acrux");
    #[cfg(desktop)]
    app.run(background::event);
    #[cfg(mobile)]
    app.run(|_, _| {});
}

#[cfg(all(test, desktop))]
#[test]
fn f3_does_not_schedule_a_second_reset_before_the_first_memory_trip() {
    let mut state = Runtime {
        capture: true,
        input: true,
        ..Default::default()
    };
    let mut config = state.macro_config();
    config["mmatch"]["enabled"] = true.into();
    let place = config["move"]["places"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|place| place["feat"] == "mmatch")
        .unwrap();
    place["route"] = trail::fixture();
    state.macro_settings = config;
    state.control(Action::Start).unwrap();
    assert!(state.coordinator.running && !state.coordinator.screen_job());
    assert!(state.headless_navigation((1024, 768)).is_none());
    assert!(state.coordinator.traveling());
    let job = state.job.as_mut().unwrap();
    let mut sent = Vec::new();
    for t in 0..20 {
        let at = now() + t as f64;
        match job.tick_without_frame(at, (1024, 768)) {
            Tick::Wait => (),
            Tick::Input(navigation::Motion::Keys(keys, _)) => {
                sent.extend_from_slice(keys);
                job.input_delivered(at);
            }
            Tick::Input(navigation::Motion::Walk(..)) => break,
            _ => panic!("The first trip must reach a walk from spawn"),
        }
    }
    assert!(job.walk_pending());
    assert_eq!(sent, [0x1b, 0x52, 0x0d]);
}

#[cfg(all(test, desktop))]
#[test]
fn startup_can_wait_for_focus_but_does_not_replay_a_sent_reset() {
    let mut coordinator = coordinator::Coordinator::default();
    coordinator.startup_reset(&serde_json::json!({}), 0.);
    coordinator.missing_startup_target(0.);
    assert!(!coordinator.startup_due(1.));
    assert!(coordinator.startup_due(2.));
    assert!(matches!(
        coordinator.tick(2.),
        Some(macro_step::Step::Input(navigation::Motion::Keys(
            &[0x1b],
            _
        )))
    ));
    coordinator.ack(true, 2.);
    coordinator.missing_startup_target(3.);
    assert!(!coordinator.screen_job());
    assert!(coordinator.tick(30.).is_none());
}

#[cfg(all(test, desktop))]
#[test]
fn biome_exit_invalidates_active_motion_and_the_recovery_deadline() {
    let mut state = Runtime {
        capture: true,
        input: true,
        ..Default::default()
    };
    state.macro_settings = state.macro_config();
    state.macro_settings["biome"]["enabled"] = true.into();
    state.macro_settings["move"]["places"][0]["route"] = trail::fixture();
    state.macro_settings["mfish"]["enabled"] = true.into();
    state
        .fishing
        .configure_positions(
            &serde_json::json!({"fish_btn":[0.42,0.3], "bar_region":[0.2,0.5,0.8,0.6]}),
            (1024, 768),
        )
        .unwrap();
    state.control(Action::Start).unwrap();
    state.headless_navigation((1024, 768));
    assert!(state.job.is_some());
    let generation = state.generation;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("profile.json");
    state.settings = Some(path.clone());
    state.crash_until = Some(now() + 1.);
    state.returning_until = now() + 30.;
    state.return_play = Some(server_check::Play::new(&state.macro_settings, false));
    assert!(state.can_recover(generation));
    state.stop_on_biome_exit();
    let saved: Profile = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(!saved.biome.enabled && saved.macro_settings["biome"]["enabled"] == false);
    assert!(state.return_play.is_none());
    assert!(state.job.is_none() && !state.coordinator.active() && !state.fishing.phase.active());
    assert!(state.crash_until.is_none() && state.returning_until == 0.);
    assert!(!state.can_recover(generation) && state.generation != generation);
    assert_eq!(state.macro_settings["biome"]["enabled"], false);
    assert!(state.headless_navigation((1024, 768)).is_none());
}

#[cfg(all(test, desktop))]
#[test]
fn disabled_sale_does_not_block_non_fishing_start_or_path_recording() {
    let mut state = Runtime {
        capture: true,
        input: true,
        ..Runtime::default()
    };
    let mut config = state.macro_config();
    config["mfish"]["enabled"] = false.into();
    config["mfish"]["sell_delay"] = 9.into();
    config["mfish"]["sell_all_pos"] = serde_json::json!([0.2]);
    config["mitem"]["enabled"] = true.into();
    state.macro_settings = config;
    assert!(Navigation::from_saved(&state.macro_settings).is_err());
    state.control(Action::Start).unwrap();
    assert!(state.coordinator.running && !state.navigation.options.use_sell);
    state.control(Action::Stop).unwrap();
    assert!(state.navigation.desktop_record(0, now()).is_ok());
    // Never replace invalid sale positions with a default click.
    assert!(state.navigation.job(Task::Sell, now(), false).is_err());
}

#[cfg(all(test, desktop))]
#[test]
fn start_checks_fishing_before_reset_and_does_not_queue_a_second_spawn() {
    let mut state = Runtime {
        capture: true,
        input: true,
        ..Runtime::default()
    };
    let mut config = state.macro_config();
    config["mfish"]["enabled"] = true.into();
    state.macro_settings = config;
    assert!(state
        .control(Action::Start)
        .unwrap_err()
        .contains("길을 먼저"));
    state.macro_settings["move"]["places"][0]["route"] = trail::fixture();
    assert!(state.control(Action::Start).unwrap_err().contains("보정"));
    assert!(state.macro_since.is_none() && !state.coordinator.running && state.job.is_none());
    let pos = serde_json::json!({"fish_btn":[0.42,0.3], "bar_region":[0.2,0.5,0.8,0.6]});
    state
        .fishing
        .configure_positions(&pos, (1024, 768))
        .unwrap();
    state.control(Action::Start).unwrap();
    assert!(state.control(Action::Start).is_err());
    assert!(!state.coordinator.has_job());
    assert!(state.headless_navigation((1024, 768)).is_none());
    assert!(state
        .job
        .as_ref()
        .is_some_and(|job| job.action == Task::Fish));
    state.control(Action::Stop).unwrap();
    assert!(state.headless_navigation((1024, 768)).is_none());
    assert!(state.job.is_none() && !state.coordinator.running);
}

#[cfg(test)]
#[test]
fn capture_keeps_the_fast_reel_interval() {
    assert_eq!(Phase::Idle.capture_interval_ms(), 0);
    assert_eq!(Phase::Reeling.capture_interval_ms(), 8);
    assert_eq!(Phase::Calibrating.capture_interval_ms(), 8);
    assert!(Phase::Searching.capture_interval_ms() > Phase::Reeling.capture_interval_ms());
}

/// CPU cost only. No system capture, game input, or disk-backed profile.
#[cfg(all(test, desktop))]
#[test]
#[ignore = "run with cargo test --release --lib frame_cost -- --ignored --nocapture"]
fn frame_cost() {
    use std::hint::black_box;
    fn measure(label: &str, rounds: u32, mut f: impl FnMut()) {
        f();
        let mut runs = [0; 5];
        for run in &mut runs {
            let t = Instant::now();
            for _ in 0..rounds {
                f();
            }
            *run = (t.elapsed() / rounds).as_nanos();
        }
        runs.sort_unstable();
        eprintln!("{label} median {} ns/op {runs:?}", runs[2]);
    }
    let mut state = Runtime::default();
    let mut config = state.macro_config();
    let mut recorder = trail::Recording::default();
    for i in 0..80 {
        let k = if i % 2 == 0 { 0x57 } else { 0x44 };
        recorder.sample(trail::Input::keys(&[k]), i * 125_000);
    }
    recorder.sample(trail::Input::default(), 10_000_000);
    let recorded = recorder.finish().unwrap();
    let route = serde_json::to_value(&recorded).unwrap();
    for place in 0..2 {
        config["move"]["places"][place]["route"] = route.clone();
    }
    state.macro_settings = config;
    state.coordinator.running = true;
    // Model the old 4 ms input tick. Include every 100 ms poll, even
    // though this benchmark itself runs much faster than wall time.
    let mut tick = 0;
    measure("scheduler", 500, || {
        if tick % 25 == 0 {
            state.next_poll = 0.;
        }
        tick += 1;
        black_box(state.headless_navigation((1920, 1080)));
    });
    let mut rec = trail::Recording::default();
    let mut us = 0;
    measure("record held input", 100_000, || {
        us += 4_000;
        rec.sample(black_box(trail::Input::keys(&[0x57, 0x44])), us);
        black_box(&rec);
    });
    measure("plan 80 legs", 1_000, || {
        black_box(recorded.plan(100.).unwrap());
    });
    let mut finder = vision::WindowFinder::default();
    let mut pixels = vec![40; 1920 * 1080 * 4];
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        if i % 107 == 0 {
            p.fill(248);
        } else if i % 59 == 0 {
            p.fill(222);
        }
    }
    let frame = vision::Frame::new(&pixels, 1920, 1080, 1920 * 4, 4, false).unwrap();
    measure("panel miss 1920x1080", 12, || {
        assert!(finder.find(black_box(&frame), |_, _| true).is_none());
    });
}
