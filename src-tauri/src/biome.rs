use chrono::{SecondsFormat, Utc};
use regex::Regex;
use reqwest::{blocking::Client, redirect::Policy, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    sync::{mpsc, Arc, LazyLock, Mutex, Weak},
    time::{Duration, Instant},
};

const TARGETS: &[&str] = &[
    "WINDY",
    "SNOWY",
    "RAINY",
    "SANDSTORM",
    "HELL",
    "STARFALL",
    "HEAVEN",
    "CORRUPTION",
    "NULL",
    "GLITCHED",
    "DREAMSPACE",
    "CYBERSPACE",
    "SINGULARITY",
    "LOSTFOREST",
    "RADIANTFOREST",
    "PUMPKINMOON",
    "GRAVEYARD",
    "BLOODRAIN",
];
const RARE: &[&str] = &["GLITCHED", "DREAMSPACE", "CYBERSPACE"];
const SAFE_SECONDS: u64 = 60;
static JOIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"! Joining game '([0-9a-fA-F-]{36})' place (\d+)").unwrap());
static RPC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""largeImage"\s*:\s*\{[^}]*"hoverText"\s*:\s*"([^"]+)""#).unwrap()
});
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
// An alert queued for a previous session must not survive a slow webhook or a 429.
#[derive(Clone)]
struct Delivery {
    payload: Value,
    session: Option<Weak<()>>,
}
impl Delivery {
    fn current(&self) -> bool {
        self.session
            .as_ref()
            .is_none_or(|session| session.upgrade().is_some())
    }
}
static QUEUES: LazyLock<Mutex<HashMap<String, mpsc::Sender<Delivery>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    pub webhooks: Vec<String>,
    pub ps_link: String,
    pub everyone: bool,
    pub mentions: HashMap<String, bool>,
    pub roles: HashMap<String, String>,
    pub player: String,
    pub safe_mode: bool,
    pub safe_v2: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            webhooks: vec![],
            ps_link: String::new(),
            everyone: true,
            mentions: HashMap::new(),
            roles: HashMap::new(),
            player: String::new(),
            safe_mode: true,
            safe_v2: false,
        }
    }
}
impl Settings {
    pub fn normalized(mut self) -> Self {
        if !self.safe_v2 {
            self.safe_mode = true;
            self.safe_v2 = true;
        }
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.webhooks.len() > 32
            || self
                .webhooks
                .iter()
                .any(|url| !url.is_empty() && !is_hook(url))
        {
            return Err("디스코드 웹후크 주소를 확인하세요.".into());
        }
        if self.ps_link.len() > 2048 || self.player.len() > 100 {
            return Err("바이옴 설정이 너무 깁니다.".into());
        }
        Ok(())
    }
}
// A settings screen and the Android overlay can be open at the same time.
// A field edit must not write back the screen's stale copy of the on/off switch.
#[derive(Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "camelCase")]
pub enum Edit {
    Enabled(bool),
    Webhooks(Vec<String>),
    PsLink(String),
    Everyone(bool),
    SafeMode(bool),
    #[cfg(target_os = "android")]
    #[serde(skip)]
    Toggle,
}
impl Edit {
    pub fn apply(self, mut settings: Settings) -> Settings {
        match self {
            Self::Enabled(value) => settings.enabled = value,
            Self::Webhooks(value) => settings.webhooks = value,
            Self::PsLink(value) => settings.ps_link = value,
            Self::Everyone(value) => settings.everyone = value,
            Self::SafeMode(value) => settings.safe_mode = value,
            #[cfg(target_os = "android")]
            Self::Toggle => settings.enabled = !settings.enabled,
        }
        settings.normalized()
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub settings: Settings,
    pub current: Option<String>,
    pub watching: bool,
    pub message: String,
    pub logs: Vec<String>,
    pub history: Vec<(i64, String)>,
    pub owner: String,
    pub job: Option<String>,
    pub safe: bool,
    pub safe_left: u64,
    pub held: Option<String>,
}
struct State {
    settings: Settings,
    current: Option<String>,
    watching: bool,
    message: String,
    primary: i32,
    disconnected: bool,
    session: Arc<()>,
    #[cfg(test)]
    outbox: Vec<Delivery>,
    since: Instant,
    logs: VecDeque<String>,
    history: VecDeque<(i64, String)>,
    owner: String,
    job: Option<String>,
    job_since: Option<Instant>,
    skip_requested: bool,
    held: Option<String>,
    announced: Option<String>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            current: None,
            watching: false,
            message: "꺼짐".into(),
            primary: 0,
            disconnected: false,
            session: Arc::new(()),
            #[cfg(test)]
            outbox: Vec::new(),
            since: Instant::now(),
            logs: VecDeque::new(),
            history: VecDeque::new(),
            owner: String::new(),
            job: None,
            job_since: None,
            skip_requested: false,
            held: None,
            announced: None,
        }
    }
}
fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn clear_log() {
    lock().logs.clear();
}
pub fn platform_log(message: String) {
    lock().log(message);
}
pub fn settings() -> Settings {
    lock().settings.clone()
}

#[cfg(target_os = "android")]
pub(crate) fn indicator() -> i32 {
    let state = lock();
    if state.settings.enabled {
        1 + i32::from(state.watching)
    } else {
        0
    }
}

// The scheduler needs one event, not the UI's full log, settings or history.
pub(crate) struct Observation {
    pub latest: Option<(i64, String)>,
    pub current: Option<String>,
    pub watching: bool,
    pub own: bool,
}

pub(crate) fn observation() -> Observation {
    let state = lock();
    Observation {
        latest: state.history.back().cloned(),
        current: state.current.clone(),
        watching: state.watching,
        own: state.watching && state.owner == "ok",
    }
}

pub fn status() -> Status {
    let state = lock();
    let left = state.safe_left();
    Status {
        settings: state.settings.clone(),
        current: state.current.clone(),
        watching: state.watching,
        message: state.message.clone(),
        logs: state.logs.iter().rev().cloned().collect(),
        history: state.history.iter().cloned().collect(),
        owner: state.owner.clone(),
        job: state.job.as_ref().map(|job| job.chars().take(8).collect()),
        safe: state.settings.safe_mode,
        safe_left: left,
        held: state.held.clone().filter(|_| left > 0),
    }
}
pub fn load(settings: Settings) {
    let mut state = lock();
    if settings.validate().is_ok() {
        state.settings = settings.normalized();
    }
    if state.settings.enabled {
        state.message = "로그 연결 대기 중".into();
    }
}
pub fn configure(settings: Settings) {
    lock().configure(settings);
}
#[cfg(target_os = "android")]
pub fn connection(watching: bool, message: String) {
    lock().connection(watching, message);
}
#[cfg(target_os = "android")]
pub fn line(line: &str, source: i32, snapshot: bool) {
    let mut state = lock();
    if !state.settings.enabled || (!snapshot && !state.watching) {
        return;
    }
    state.ingest(line, source, snapshot);
    if !snapshot {
        state.release_held();
    }
}
pub fn skip_safe() -> bool {
    let mut state = lock();
    if state.job.is_none() || !state.can_notify() || state.safe_left() == 0 {
        return false;
    }
    state.skip_requested = true;
    state.log("안전 모드 타이머 건너뜀 (K)".into());
    state.release_held();
    true
}
impl State {
    fn cancel_alerts(&mut self) {
        self.session = Arc::new(());
        self.held = None;
        self.announced = None;
        self.skip_requested = false;
    }

    fn end_session(&mut self) {
        self.cancel_alerts();
        self.current = None;
        self.job = None;
        self.job_since = None;
        self.primary = 0;
        self.disconnected = true;
    }

    fn connection(&mut self, watching: bool, message: String) {
        if !watching && (self.watching || self.job.is_some() || self.current.is_some()) {
            self.end_session();
        }
        self.watching = watching;
        self.message = message;
    }

    fn configure(&mut self, settings: Settings) {
        let settings = settings.normalized();
        let changed = self.settings.enabled != settings.enabled;
        if self.settings.player != settings.player {
            self.end_session();
            self.owner.clear();
            self.watching = false;
        } else if settings != self.settings {
            self.cancel_alerts();
        }
        self.settings = settings;
        if !changed {
            return;
        }
        // Desktop automation continues to observe live changes with webhooks disabled.
        #[cfg(target_os = "android")]
        if !self.settings.enabled {
            self.connection(false, "꺼짐".into());
        }
        self.since = Instant::now();
        let enabled = self.settings.enabled;
        self.message = if enabled {
            "로그 연결 대기 중"
        } else {
            "꺼짐"
        }
        .into();
        let payload = self.embed(
            format!(
                "> ## Biome Macro {}\nJoin discord to download macro\nhttps://discord.gg/cc9APrrnNv",
                if enabled { "Enabled" } else { "Disabled" }
            ),
            0xffffff,
        );
        self.send(payload, false);
        self.log(
            if enabled {
                "바이옴 매크로 켜짐"
            } else {
                "바이옴 매크로 꺼짐"
            }
            .into(),
        );
    }

    fn safe_left(&self) -> u64 {
        if !self.settings.safe_mode || self.skip_requested {
            return 0;
        }
        self.job_since.map_or(SAFE_SECONDS, |since| {
            SAFE_SECONDS.saturating_sub(since.elapsed().as_secs())
        })
    }

    fn can_notify(&self) -> bool {
        self.settings.enabled
            && self.watching
            && !self.disconnected
            && (self.owner == "ok" || cfg!(target_os = "android"))
            && (!self.settings.safe_mode || self.job.is_some())
            && self.settings.webhooks.iter().any(|hook| !hook.is_empty())
    }

    fn release_held(&mut self) {
        if self.held.is_none() {
            return;
        }
        if !self.settings.safe_mode || !self.can_notify() || self.current != self.held {
            self.held = None;
            return;
        }
        if self.safe_left() == 0 {
            if let Some(held) = self.held.take() {
                self.log(format!("안전 모드 통과 — {} 알림 보냄", show(&held)));
                self.start_alert(held);
            }
        }
    }

    fn start_alert(&mut self, name: String) {
        self.send(self.biome(&name, true), true);
        self.announced = Some(name);
    }

    fn ingest(&mut self, line: &str, source: i32, snapshot: bool) {
        // Auxiliary logs can trail the selected stream. A conflicting exit is
        // reason to withhold alerts, never to announce a disconnect on its own.
        if !snapshot && self.primary != 0 && self.primary != source {
            if line.contains("Client:Disconnect") {
                self.end_session();
            }
            return;
        }
        if let Some(join) = JOIN.captures(line) {
            let job = join[1].to_ascii_lowercase();
            if !snapshot && self.job.as_deref() == Some(job.as_str()) {
                return;
            }
            self.end_session();
            self.disconnected = false;
            self.job_since = Some(Instant::now());
            if self.settings.safe_mode {
                self.log(format!(
                    "서버 접속 (서버 ID {}) — 안전 모드: 60초 동안 그대로면 바이옴 알림 보냄",
                    &job[..8]
                ));
            }
            self.job = Some(job);
            return;
        }
        if line.contains("Client:Disconnect") {
            let notify = !snapshot && self.can_notify() && self.safe_left() == 0;
            if !snapshot && !self.disconnected {
                self.log("로블록스 접속 끊김".into());
            }
            self.end_session();
            if notify {
                self.send(
                    self.embed(
                        "> ## Player has left the game (Disconnected/Left)".into(),
                        0xff0000,
                    ),
                    true,
                );
            }
            return;
        }
        if self.disconnected {
            return;
        }
        let Some(name) = parse(line) else {
            return;
        };
        if snapshot {
            // Restore display only. No history trigger, webhook, timer or mention.
            self.cancel_alerts();
            self.current = Some(name);
            return;
        }
        self.primary = source;
        if self.current.as_deref() == Some(&name) {
            return;
        }
        self.held = None;
        let previous = self.current.replace(name.clone());
        self.history
            .push_back((Utc::now().timestamp(), name.clone()));
        while self.history.len() > 50 {
            self.history.pop_front();
        }
        self.log(format!(
            "바이옴: {} → {}",
            previous.as_deref().unwrap_or("-"),
            show(&name)
        ));
        let announced = self.announced.take();
        if !self.can_notify() {
            return;
        }
        if let Some(previous) = previous.filter(|name| announced.as_ref() == Some(name)) {
            self.send(self.biome(&previous, false), true);
        }
        if !TARGETS.contains(&name.as_str()) {
            return;
        }
        let left = self.safe_left();
        if left > 0 {
            self.log(format!(
                "안전 모드 — {} 알림 대기 ({}초 · K 로 건너뛰기)",
                show(&name),
                left
            ));
            self.held = Some(name);
        } else {
            self.start_alert(name);
        }
    }

    fn log(&mut self, message: String) {
        self.logs.push_back(message);
        while self.logs.len() > 300 {
            self.logs.pop_front();
        }
    }
    fn embed(&self, description: String, color: u32) -> Value {
        json!({"embeds": [{"description": description, "color": color, "timestamp": Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true), "footer": {"text": format!("Acrux{} V{}", if cfg!(target_os = "android") { " Mobile" } else { "" }, env!("CARGO_PKG_VERSION"))}}], "allowed_mentions": {"parse": ["everyone", "roles"]}})
    }
    fn biome(&self, name: &str, started: bool) -> Value {
        let word = if started { "Started" } else { "Ended" };
        let mut payload = self.embed(
            format!(
                "> ## Biome {word} - {}\n> \n> **{word}:** <t:{}:R>",
                show(name),
                Utc::now().timestamp()
            ),
            0xffffff,
        );
        let seconds = self.since.elapsed().as_secs();
        let mut fields = vec![
            json!({"name": "Uptime", "value": format!("{}hr {}mn {}sc", seconds / 3600, seconds % 3600 / 60, seconds % 60), "inline": true}),
        ];
        if started {
            fields.push(json!({"name": "Private Server Link", "value": if self.settings.ps_link.is_empty() { "None" } else { &self.settings.ps_link }, "inline": false}));
        }
        payload["embeds"][0]["fields"] = fields.into();
        if TARGETS[..13].contains(&name) {
            payload["embeds"][0]["thumbnail"] = json!({"url": format!("https://raw.githubusercontent.com/rngenesis0-coder/Acrux-macro/refs/heads/main/{name}.png")});
        }
        if started {
            let mention = self
                .settings
                .mentions
                .get(name)
                .copied()
                .unwrap_or(self.settings.everyone && RARE.contains(&name));
            let role = self
                .settings
                .roles
                .get(name)
                .filter(|role| !role.is_empty() && role.chars().all(|c| c.is_ascii_digit()));
            payload["content"] = json!(format!(
                "{}{}",
                if mention { "@everyone " } else { "" },
                role.map(|role| format!("<@&{role}>")).unwrap_or_default()
            ));
        }
        payload
    }
    fn send(&mut self, payload: Value, scoped: bool) {
        let delivery = Delivery {
            payload,
            session: scoped.then(|| Arc::downgrade(&self.session)),
        };
        for hook in self.settings.webhooks.iter().filter(|url| !url.is_empty()) {
            #[cfg(not(test))]
            enqueue(hook, delivery.clone());
            #[cfg(test)]
            {
                let _ = hook;
                self.outbox.push(delivery.clone());
            }
        }
    }
}
fn show(name: &str) -> &str {
    match name {
        "LOSTFOREST" => "LOST FOREST",
        "RADIANTFOREST" => "RADIANT FOREST",
        "PUMPKINMOON" => "PUMPKIN MOON",
        "BLOODRAIN" => "BLOOD RAIN",
        name => name,
    }
}
pub fn parse(line: &str) -> Option<String> {
    if !line.contains("BloxstrapRPC") {
        return None;
    }
    let unescaped = line.replace("\\\"", "\"");
    let captures = RPC.captures(&unescaped)?;
    let raw: String = captures[1]
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let name = raw
        .strip_prefix("THE")
        .filter(|name| TARGETS.contains(name))
        .unwrap_or(&raw);
    if name.is_empty() {
        return None;
    }
    if TARGETS.contains(&name) {
        return Some(name.into());
    }
    let best = TARGETS
        .iter()
        .map(|target| (*target, distance(name, target)))
        .min_by_key(|(_, distance)| *distance);
    Some(
        best.filter(|(target, distance)| name.len() >= 5 && *distance <= (target.len() / 5).max(1))
            .map(|(target, _)| target)
            .unwrap_or(name)
            .into(),
    )
}
fn distance(a: &str, b: &str) -> usize {
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, a) in a.bytes().enumerate() {
        let mut next = vec![i + 1];
        for (j, b) in b.bytes().enumerate() {
            next.push(
                (next[j] + 1)
                    .min(previous[j + 1] + 1)
                    .min(previous[j] + usize::from(a != b)),
            );
        }
        previous = next;
    }
    previous[b.len()]
}
pub fn client() -> Result<Client, reqwest::Error> {
    let builder = Client::builder();
    #[cfg(target_os = "android")]
    let builder = builder.tls_backend_preconfigured(
        rustls::ClientConfig::builder()
            .with_root_certificates(rustls::RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            })
            .with_no_client_auth(),
    );
    builder
        .timeout(Duration::from_secs(8))
        .redirect(Policy::none())
        .user_agent("Acrux/0.1")
        .build()
}
fn is_hook(value: &str) -> bool {
    static HOOK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^https://(?:(?:ptb|canary)\.)?discord(?:app)?\.com/api/(?:v\d+/)?webhooks/\d+/[A-Za-z0-9_-]+/?(?:\?[A-Za-z0-9_=&-]*)?$").unwrap()
    });
    HOOK.is_match(value) && Url::parse(value).is_ok()
}
fn enqueue(hook: &str, payload: Delivery) {
    if !is_hook(hook) {
        return;
    }
    let mut queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
    let sender = queues.entry(hook.into()).or_insert_with(|| {
        let (sender, receiver) = mpsc::channel::<Delivery>();
        let url = hook.to_owned();
        std::thread::spawn(move || {
            let Ok(client) = client() else {
                return;
            };
            for payload in receiver {
                if let Err(error) = post(&client, &url, &payload) {
                    lock().log(error);
                }
            }
        });
        sender
    });
    let _ = sender.send(payload);
}
fn post(client: &Client, url: &str, delivery: &Delivery) -> Result<(), String> {
    for attempt in 0..4 {
        if !delivery.current() {
            return Ok(());
        }
        let response = client
            .post(url)
            .json(&delivery.payload)
            .send()
            .map_err(|_| "웹후크 연결 실패".to_owned())?;
        if response.status().is_success() {
            return Ok(());
        }
        if response.status().as_u16() != 429 || attempt == 3 {
            return Err(format!("웹후크 전송 실패 ({})", response.status().as_u16()));
        }
        let header = response
            .headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<f64>().ok());
        let body = response
            .json::<Value>()
            .ok()
            .and_then(|v| v["retry_after"].as_f64());
        let wait = body
            .or(header)
            .filter(|v| v.is_finite())
            .unwrap_or(1.5)
            .clamp(0.5, 10.0);
        std::thread::sleep(Duration::from_secs_f64(wait));
    }
    Ok(())
}
pub fn test() -> Result<(), String> {
    let (hooks, mut payload) = {
        let state = lock();
        let mut payload = state.embed(
            "> ## Webhook Test\n> Webhook connection test".into(),
            0xffffff,
        );
        payload["embeds"][0]["fields"] = json!([{"name": "Private Server Link", "value": if state.settings.ps_link.is_empty() { "Not set" } else { &state.settings.ps_link }}]);
        (state.settings.webhooks.clone(), payload)
    };
    payload["allowed_mentions"] = json!({"parse": []});
    if !hooks.iter().any(|url| !url.is_empty()) {
        return Err("웹후크를 먼저 입력하세요.".into());
    }
    // Use the same queues as live notifications so a test cannot reorder alerts.
    for hook in hooks.iter().filter(|url| !url.is_empty()) {
        enqueue(
            hook,
            Delivery {
                payload: payload.clone(),
                session: None,
            },
        );
    }
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn log_directories() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|path| path.join("Roblox/logs"))
            .into_iter()
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|p| p.join("Library/Logs/Roblox"))
            .into_iter()
            .collect()
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut paths = Vec::new();
        if let Some(home) = &home {
            paths.push(home.join(".var/app/org.vinegarhq.Sober/data/sober/appData/logs"));
        }
        if let Some(data) = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|path| path.join(".local/share")))
        {
            paths.push(data.join("sober/appData/logs"));
        }
        paths
    }
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub(crate) fn latest_desktop_log() -> Option<std::path::PathBuf> {
    use std::fs;
    log_directories()
        .into_iter()
        .filter_map(|path| fs::read_dir(path).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".log")
        })
        .max_by_key(|entry| entry.metadata().and_then(|meta| meta.modified()).ok())
        .map(|entry| entry.path())
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub fn watch_desktop() {
    std::thread::spawn(|| {
        use std::{
            fs,
            io::{Read, Seek, SeekFrom},
            path::PathBuf,
        };
        let mut file: Option<(PathBuf, u64)> = None;
        let mut pending = String::new();
        let mut player = String::new();
        let mut owner: Option<bool> = None;
        let mut initial = Vec::new();
        let user = Regex::new(
            r#"(?i)Players\.([^.']+)\.PlayerGui:WaitForChild\((?:"|\\")TutorialCursor(?:"|\\")\)"#,
        )
        .unwrap();
        loop {
            let config = settings();
            let requested = config.player.trim().trim_start_matches('@').trim();
            if player != requested {
                player = requested.to_owned();
                file = None;
            }
            let result = (|| -> std::io::Result<()> {
                if player.is_empty() {
                    return Ok(());
                }
                let path = latest_desktop_log().ok_or(std::io::ErrorKind::NotFound)?;
                let mut reader = fs::File::open(&path)?;
                let length = reader.metadata()?.len();
                let offset = file
                    .as_ref()
                    .filter(|(last, offset)| last == &path && *offset <= length)
                    .map(|(_, offset)| *offset);
                let fresh = offset.is_none();
                if fresh {
                    pending.clear();
                    owner = None;
                    initial.clear();
                    let mut state = lock();
                    state.connection(false, "로그 확인 중".into());
                    state.owner.clear();
                }
                let previous = offset.unwrap_or(0);
                reader.seek(SeekFrom::Start(previous))?;
                let mut bytes = Vec::new();
                reader.read_to_end(&mut bytes)?;
                file = Some((path, previous + bytes.len() as u64));
                pending.push_str(&String::from_utf8_lossy(&bytes));
                let consumed = pending.rfind('\n').map_or(0, |i| i + 1);
                let lines = pending[..consumed].lines();
                if owner.is_none() {
                    if let Some(name) = lines
                        .clone()
                        .find_map(|entry| user.captures(entry).map(|c| c[1].trim().to_owned()))
                    {
                        owner = Some(name.eq_ignore_ascii_case(&player));
                    }
                }
                let mut state = lock();
                if state.settings.player != config.player {
                    file = None;
                    return Ok(());
                }
                state.owner = match owner {
                    Some(true) => "ok",
                    Some(false) => "other",
                    None => "",
                }
                .into();
                state.connection(true, "감시 중".into());
                let events = lines.filter(|entry| {
                    entry.contains("Joining game")
                        || entry.contains("Client:Disconnect")
                        || entry.contains("BloxstrapRPC")
                });
                if fresh || owner != Some(true) {
                    // Keep just the latest session boundary and its most recent RPC.
                    for entry in events {
                        if JOIN.is_match(entry) || entry.contains("Client:Disconnect") {
                            initial.clear();
                        } else if parse(entry).is_some() {
                            if initial
                                .last()
                                .is_some_and(|s: &String| s.contains("BloxstrapRPC"))
                            {
                                initial.pop();
                            }
                        } else {
                            continue;
                        }
                        initial.push(entry.to_owned());
                    }
                    if owner == Some(true) {
                        for entry in initial.drain(..) {
                            state.ingest(&entry, 1, true);
                        }
                    }
                } else {
                    for entry in initial.drain(..) {
                        state.ingest(&entry, 1, true);
                    }
                    // A join and disconnect can be part of the same read. Do not
                    // pre-scan joins or release a pending alert midway through it.
                    for entry in events {
                        state.ingest(entry, 1, false);
                    }
                }
                if owner == Some(true) {
                    state.release_held();
                }
                pending.drain(..consumed);
                Ok(())
            })();
            if player.is_empty() || result.is_err() {
                file = None;
                let mut state = lock();
                state.owner = if player.is_empty() { "noname" } else { "" }.into();
                state.connection(
                    false,
                    if player.is_empty() {
                        "플레이어 이름 입력 필요"
                    } else {
                        "Roblox 로그 대기 중"
                    }
                    .into(),
                );
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_original_rpc_and_escaped_rpc() {
        assert_eq!(
            parse(r#"[BloxstrapRPC] {"largeImage":{"hoverText":"The Lost Forest"}}"#).as_deref(),
            Some("LOSTFOREST")
        );
        assert_eq!(
            parse(r#"[BloxstrapRPC] {\"largeImage\":{\"hoverText\":\"Sand Storm\"}}"#).as_deref(),
            Some("SANDSTORM")
        );
        assert_eq!(parse("unrelated hoverText RAINY"), None);
    }
    #[test]
    fn webhook_validation_rejects_foreign_hosts() {
        assert!(is_hook("https://discord.com/api/webhooks/123/abc_DEF-9"));
        assert!(!is_hook(
            "https://discord.com.example.org/api/webhooks/123/abc"
        ));
        assert!(!is_hook(
            "https://discord.com/api/webhooks/123/abc#fragment"
        ));
    }
    #[test]
    fn reconnect_and_secondary_source_cannot_replay_old_biomes() {
        let mut state = State::default();
        state.settings.enabled = true;
        state.ingest(
            r#"[BloxstrapRPC] {"largeImage":{"hoverText":"RAINY"}}"#,
            1,
            true,
        );
        state.ingest(
            r#"[BloxstrapRPC] {"largeImage":{"hoverText":"RAINY"}}"#,
            1,
            false,
        );
        state.ingest(
            r#"[BloxstrapRPC] {"largeImage":{"hoverText":"HELL"}}"#,
            1,
            false,
        );
        state.ingest(
            r#"[BloxstrapRPC] {"largeImage":{"hoverText":"RAINY"}}"#,
            2,
            false,
        );
        state.ingest(
            r#"[BloxstrapRPC] {"largeImage":{"hoverText":"HELL"}}"#,
            1,
            false,
        );
        assert_eq!(state.current.as_deref(), Some("HELL"));
        // RAINY restored the display only. Only the live change to HELL
        // counts as a trigger for automatic actions.
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.history[0].1, "HELL");
    }
    const SERVER_A: &str = "! Joining game 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa' place 1";
    const SERVER_B: &str = "! Joining game 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb' place 1";
    const RARE_LINE: &str = r#"[BloxstrapRPC] {"largeImage":{"hoverText":"DREAMSPACE"}}"#;
    const RAIN: &str = r#"[BloxstrapRPC] {"largeImage":{"hoverText":"RAINY"}}"#;
    const LEFT: &str = "Client:Disconnect";

    fn watching() -> State {
        let mut state = State {
            watching: true,
            owner: "ok".into(),
            settings: Settings {
                enabled: true,
                webhooks: vec!["memory-only".into()],
                ..Settings::default().normalized()
            },
            ..Default::default()
        };
        state.ingest(SERVER_A, 1, false);
        state
    }
    fn elapse(state: &mut State, seconds: u64) {
        if state.job.is_some() {
            state.job_since = Some(Instant::now() - Duration::from_secs(seconds));
        }
        state.release_held();
    }
    fn alerts(state: &State) -> Vec<&Value> {
        state
            .outbox
            .iter()
            .filter(|d| d.session.is_some() && d.current())
            .map(|d| &d.payload)
            .collect()
    }
    fn toggle(state: &mut State, enabled: bool) {
        state.configure(Settings {
            enabled,
            ..state.settings.clone()
        });
    }

    #[test]
    fn live_start_released_once_and_only_announced_biomes_end() {
        let mut state = watching();
        state.ingest(RARE_LINE, 1, false);
        elapse(&mut state, 59);
        assert_eq!(state.held.as_deref(), Some("DREAMSPACE"));
        assert!(alerts(&state).is_empty());
        elapse(&mut state, 60);
        state.ingest(RARE_LINE, 1, false);
        elapse(&mut state, 61);
        assert_eq!(alerts(&state).len(), 1);
        assert_eq!(alerts(&state)[0]["content"], "@everyone ");
        state.ingest(RAIN, 1, false);
        assert_eq!(alerts(&state).len(), 3);
        assert!(alerts(&state)[1].get("content").is_none());
        assert_eq!(alerts(&state)[2]["content"], "");

        let mut state = watching();
        state.ingest(RARE_LINE, 1, false);
        state.ingest(RAIN, 1, false);
        elapse(&mut state, 61);
        assert_eq!(alerts(&state).len(), 1);
        assert_eq!(alerts(&state)[0]["content"], "");
    }

    #[test]
    fn no_held_mention_crosses_a_session_or_setting_change() {
        for mode in [
            "left", "new", "rejoin", "watch", "toggle", "player", "source", "other",
        ] {
            let mut state = watching();
            state.ingest(RARE_LINE, 1, false);
            assert!(state.held.is_some());
            match mode {
                "left" => state.ingest(LEFT, 1, false),
                "new" => state.ingest(SERVER_B, 1, false),
                "rejoin" => {
                    state.ingest(LEFT, 1, false);
                    state.ingest(SERVER_A, 1, false);
                }
                "watch" => {
                    state.connection(false, String::new());
                    state.connection(true, String::new());
                }
                "toggle" => {}
                "player" => state.configure(Settings {
                    player: "new".into(),
                    ..state.settings.clone()
                }),
                "source" => state.ingest(LEFT, 2, false),
                "other" => state.owner = "other".into(),
                _ => unreachable!(),
            }
            elapse(&mut state, if mode == "toggle" { 4 } else { 61 });
            assert!(alerts(&state).is_empty(), "{mode}");
            toggle(&mut state, false);
            toggle(&mut state, true);
            elapse(&mut state, 61);
            assert!(state.held.is_none());
            assert!(alerts(&state).is_empty(), "{mode}");
        }
    }

    #[test]
    fn disconnect_needs_a_new_join_even_if_the_same_server_returns() {
        for safe_mode in [false, true] {
            let mut state = watching();
            state.settings.safe_mode = safe_mode;
            elapse(&mut state, 61);
            state.ingest(RAIN, 1, false);
            state.ingest(LEFT, 1, false);
            let before = state.outbox.len();
            state.ingest(LEFT, 1, false);
            state.ingest(RARE_LINE, 1, false);
            state.ingest(RARE_LINE, 2, false);
            assert!(state.disconnected && state.job.is_none() && state.current.is_none());
            assert_eq!(state.outbox.len(), before);
            state.ingest(SERVER_A, 1, false);
            state.ingest(RARE_LINE, 1, false);
            assert_eq!(alerts(&state).is_empty(), safe_mode);
            elapse(&mut state, 60);
            assert_eq!(alerts(&state).len(), 1);
        }
    }

    #[test]
    fn restoring_after_a_toggle_is_silent_for_both_old_and_new_servers() {
        for server in [SERVER_A, SERVER_B] {
            let mut state = watching();
            elapse(&mut state, 80);
            state.ingest(RAIN, 1, false);
            toggle(&mut state, false);
            state.connection(false, String::new());
            toggle(&mut state, true);
            let before = state.outbox.len();
            state.ingest(server, 1, true);
            state.ingest(RARE_LINE, 1, true);
            state.connection(true, String::new());
            state.ingest(RARE_LINE, 1, false);
            elapse(&mut state, 61);
            assert_eq!(state.current.as_deref(), Some("DREAMSPACE"));
            assert_eq!(state.history.len(), 1);
            assert!(state.announced.is_none() && state.held.is_none());
            assert_eq!(state.outbox.len(), before);
            state.ingest(RAIN, 1, false);
            assert_eq!(alerts(&state).len(), 1);
            assert_eq!(alerts(&state)[0]["content"], "");
        }
    }

    #[test]
    fn queued_alerts_expire_before_retries_even_after_a_skip() {
        let mut state = watching();
        state.ingest(RARE_LINE, 1, false);
        state.skip_requested = true;
        state.release_held();
        let queued = state.outbox[0].clone();
        assert!(queued.current());
        state.ingest(SERVER_B, 1, false);
        assert!(!queued.current());
        assert!(!state.skip_requested && state.safe_left() > 0);
        state.ingest(RARE_LINE, 1, false);
        elapse(&mut state, 60);
        let queued = state.outbox.last().unwrap().clone();
        toggle(&mut state, false);
        assert!(!queued.current());
    }

    #[test]
    fn field_edits_preserve_the_latest_overlay_switch() {
        let cfg = Settings::default().normalized();
        let edit: Edit =
            serde_json::from_value(json!({"field":"safeMode", "value":false})).unwrap();
        let cfg = edit.apply(Edit::Enabled(true).apply(cfg));
        assert!(cfg.enabled && !cfg.safe_mode);
        let edit: Edit =
            serde_json::from_value(json!({"field":"psLink","value":"example"})).unwrap();
        let cfg = edit.apply(Edit::Enabled(false).apply(cfg));
        assert!(!cfg.enabled && !cfg.safe_mode);
        assert_eq!(cfg.ps_link, "example");
    }

    #[test]
    fn rare_mentions_apply_only_to_start_notifications() {
        let mut state = State::default();
        state.settings.ps_link = "https://www.roblox.com/share?code=example".into();
        assert_eq!(state.biome("GLITCHED", true)["content"], "@everyone ");
        assert!(state.biome("GLITCHED", false).get("content").is_none());
        state.settings.everyone = false;
        assert_eq!(state.biome("GLITCHED", true)["content"], "");
    }
}
