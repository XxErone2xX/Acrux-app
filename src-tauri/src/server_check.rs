use crate::{
    macro_step::Step,
    navigation::Motion,
    ocr::Word,
    vision::{Frame, Point, Rect},
};
use serde_json::{json, Value};

const MENU: Point = Point(33. / 1920., 673. / 1080.);
const MENU_LABELS: [(&str, f64); 6] = [
    ("seoson", 441.),
    ("ochlev", 494.),
    ("flshlng", 539.),
    ("settlng", 586.),
    ("robux", 633.),
    ("develop", 679.),
];

#[derive(Clone, Copy)]
enum Stage {
    Reset(usize),
    Open(u8),
    Read(u8),
    Close(Point, bool),
    Verify(bool),
    OpenPanel(u8),
    ReadPanel(u8),
    ClosePanel(u8),
    VerifyPanel(u8),
    Done,
}

struct MobilePositions {
    reset: [Point; 3],
    command: Point,
    menu_close: Point,
    panel_close: Point,
}

pub(crate) struct ScreenJob {
    stage: Stage,
    menu: Option<Point>,
    mobile: Option<MobilePositions>,
    reset_wait: f64,
    due: f64,
    next: Option<(Stage, f64)>,
    failures: usize,
    own: Option<bool>,
    reason: &'static str,
    logs: Vec<String>,
}

impl ScreenJob {
    pub(crate) fn new(config: &Value, check_server: bool, at: f64) -> Self {
        let menu = serde_json::from_value::<Point>(config["base"]["menu_pos"].clone())
            .ok()
            .filter(|point| (0. ..1.).contains(&point.0) && (0. ..1.).contains(&point.1));
        Self {
            stage: Stage::Reset(0),
            mobile: None,
            menu: check_server.then_some(menu.unwrap_or(MENU)),
            reset_wait: config["move"]["reset_wait"]
                .as_f64()
                .unwrap_or(3.5)
                .clamp(0.5, 30.),
            due: at,
            next: None,
            failures: 0,
            own: None,
            reason: "",
            logs: Vec::new(),
        }
    }

    pub(crate) fn mobile(
        config: &Value,
        positions: &std::collections::BTreeMap<String, Point>,
        at: f64,
    ) -> Option<Self> {
        let point = |key| positions.get(key).copied();
        let menu = point("game_menu")?;
        let mut job = Self::new(config, true, at);
        job.menu = Some(menu);
        job.mobile = Some(MobilePositions {
            reset: [
                point("menu_btn")?,
                point("reset_btn")?,
                point("reset_confirm")?,
            ],
            command: point("private_server_commands")?,
            menu_close: point("ps_menu_close")?,
            panel_close: point("ps_panel_close")?,
        });
        Some(job)
    }

    pub(crate) fn reset_due(&self, at: f64) -> bool {
        at >= self.due && matches!(self.stage, Stage::Reset(_))
    }

    fn input(&mut self, motion: Motion, next: Stage, wait: f64) -> Step {
        self.next = Some((next, wait));
        Step::Input(motion)
    }

    pub(crate) fn tick(&mut self, at: f64, frame: Option<&Frame<'_>>, words: &[Word]) -> Step {
        if at < self.due {
            return Step::Wait(self.due - at);
        }
        match self.stage {
            Stage::Reset(index) => {
                let (keys, next, wait): (&'static [u16], _, _) = match index {
                    0 => (&[0x1b], Stage::Reset(1), 0.5),
                    1 => (&[0x52], Stage::Reset(2), 0.5),
                    _ => (
                        &[0x0d],
                        self.menu.map_or(Stage::Done, |_| Stage::Open(0)),
                        self.reset_wait,
                    ),
                };
                let motion = self
                    .mobile
                    .as_ref()
                    .map_or(Motion::Keys(keys, 40), |mobile| {
                        Motion::Tap(mobile.reset[index.min(2)], 40)
                    });
                self.input(motion, next, wait)
            }
            Stage::Open(attempt) => self.input(
                Motion::Tap(self.menu.unwrap_or(MENU), 40),
                Stage::Read(attempt),
                0.9,
            ),
            Stage::Read(_) | Stage::Verify(_) | Stage::ReadPanel(_) | Stage::VerifyPanel(_)
                if frame.is_none() =>
            {
                Step::Observe {
                    region: Some(Rect(0.16, 0.18, 0.84, 0.92)),
                    ocr: true,
                }
            }
            Stage::Read(attempt) => {
                let menu = measure(words, frame.unwrap());
                if let Some((own, close)) = menu {
                    if self.mobile.is_some() {
                        self.stage = Stage::OpenPanel(0);
                        return self.tick(at, None, &[]);
                    }
                    if !own && attempt % 2 == 0 {
                        self.stage = Stage::Read(attempt + 1);
                        self.due = at + 0.5;
                        return Step::Wait(0.5);
                    }
                    self.own = Some(own);
                    self.stage = Stage::Close(close, false);
                } else if attempt % 2 == 0 {
                    self.stage = Stage::Read(attempt + 1);
                    self.due = at + 0.6;
                    return Step::Wait(0.6);
                } else if attempt < 3 {
                    self.stage = Stage::Open(attempt + 1);
                } else {
                    self.reason = "menu";
                    self.stage = Stage::Done;
                }
                self.tick(at, None, &[])
            }
            Stage::Close(point, fallback) => {
                self.input(Motion::Tap(point, 40), Stage::Verify(fallback), 0.6)
            }
            Stage::Verify(fallback) => {
                if measure(words, frame.unwrap()).is_some() {
                    if !fallback {
                        self.stage = Stage::Close(self.menu.unwrap_or(MENU), true);
                        return self.tick(at, None, &[]);
                    }
                    self.logs.push(
                        "서버 확인 후 메뉴를 닫지 못했습니다. 게임에서 메뉴를 닫아 주세요.".into(),
                    );
                }
                self.stage = Stage::Done;
                Step::Done
            }
            Stage::OpenPanel(attempt) => {
                let command = self.mobile.as_ref().unwrap().command;
                self.input(Motion::Tap(command, 40), Stage::ReadPanel(attempt), 0.5)
            }
            Stage::ReadPanel(attempt) => {
                if panel_visible(words) {
                    self.own = Some(true);
                    self.stage = Stage::ClosePanel(0);
                } else if attempt < 5 {
                    self.stage = if attempt == 2 {
                        Stage::OpenPanel(attempt + 1)
                    } else {
                        Stage::ReadPanel(attempt + 1)
                    };
                    self.due = at + 0.45;
                    return Step::Wait(0.45);
                } else if measure(words, frame.unwrap()).is_some() {
                    self.own = Some(false);
                    self.stage = Stage::Close(self.mobile.as_ref().unwrap().menu_close, false);
                } else {
                    self.reason = "menu";
                    self.stage = Stage::Done;
                }
                self.tick(at, None, &[])
            }
            Stage::ClosePanel(attempt) => {
                let close = self.mobile.as_ref().unwrap().panel_close;
                self.input(Motion::Tap(close, 40), Stage::VerifyPanel(attempt), 0.6)
            }
            Stage::VerifyPanel(attempt) => {
                if panel_visible(words) {
                    if attempt == 0 {
                        self.stage = Stage::ClosePanel(1);
                        return self.tick(at, None, &[]);
                    }
                    self.logs
                        .push("서버 확인 후 관리창을 닫지 못했습니다.".into());
                } else if measure(words, frame.unwrap()).is_some() {
                    self.stage = Stage::Close(self.mobile.as_ref().unwrap().menu_close, false);
                    return self.tick(at, None, &[]);
                }
                self.stage = Stage::Done;
                Step::Done
            }
            Stage::Done => Step::Done,
        }
    }

    pub(crate) fn ack(&mut self, ok: bool, at: f64) {
        let Some((next, wait)) = self.next.take() else {
            return;
        };
        if ok {
            self.stage = next;
            self.due = at + wait;
        } else if self.menu.is_none() {
            // Even the first key may have been pressed successfully before
            // key-up failed. Never repeat any part of a dispatched reset.
            self.interrupt_reset(at);
        } else {
            self.own = None;
            self.reason = "error";
            self.stage = Stage::Done;
            self.due = at;
        }
    }

    fn interrupt_reset(&mut self, at: f64) {
        self.logs
            .push("시작 재설정 중 입력이 끊겨 키를 다시 보내지 않습니다.".into());
        self.stage = Stage::Done;
        self.due = at;
    }

    // Only a missing target before the first dispatch is safe to retry.
    pub(crate) fn missing_target(&mut self, at: f64) {
        if !self.reset_due(at) || self.menu.is_some() || self.next.is_some() {
            return;
        }
        if !matches!(self.stage, Stage::Reset(0)) {
            self.interrupt_reset(at);
            return;
        }
        self.failures += 1;
        if self.failures < 5 {
            self.due = at + (self.failures * 2) as f64;
            if self.failures == 1 {
                self.logs
                    .push("시작 재설정에 실패했습니다. 잠시 후 다시 시도합니다.".into());
            }
        } else {
            self.logs
                .push("시작 재설정이 5회 실패해 재설정 없이 실행합니다.".into());
            self.stage = Stage::Done;
            self.due = at;
        }
    }

    pub(crate) fn status(&self) -> Value {
        let message = if self.menu.is_none() {
            "시작 재설정 중"
        } else {
            match (self.stage, self.own) {
                (Stage::Done, Some(true)) => "내 비공개 서버입니다.",
                (Stage::Done, Some(false)) => "내 비공개 서버가 아닙니다.",
                (Stage::Done, None) => "비공개 서버를 확인하지 못했습니다.",
                _ => "비공개 서버 확인 중",
            }
        };
        json!({"msg":message, "own":self.own, "why":self.reason})
    }

    pub(crate) fn take_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.logs)
    }
}

fn center(rect: Rect) -> Point {
    rect.at(0.5, 0.5)
}

fn label(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| match character.to_ascii_lowercase() {
            'a' => 'o',
            'i' | '1' => 'l',
            ch => ch,
        })
        .collect()
}

fn panel_visible(words: &[Word]) -> bool {
    let labels: String = words
        .iter()
        .filter(|word| {
            let Point(x, y) = center(word.rect);
            (0.22..0.78).contains(&x) && (0.2..0.8).contains(&y)
        })
        .map(|word| label(&word.text))
        .collect();
    let headings = [
        "server information",
        "server logs",
        "server control",
        "player control",
        "player list",
    ];
    let matches = headings
        .iter()
        .filter(|heading| labels.contains(&label(heading)))
        .count();
    matches >= 2 || matches == 1 && labels.contains(&label("Private Server Management"))
}

fn measure(words: &[Word], frame: &Frame<'_>) -> Option<(bool, Point)> {
    let labels: Vec<_> = words
        .iter()
        .map(|word| (label(&word.text), center(word.rect)))
        .collect();
    let mut rows = Vec::new();
    for (key, reference) in MENU_LABELS {
        if let Some((_, point)) = labels
            .iter()
            .filter(|(text, point)| {
                text.contains(key)
                    && (point.0 - 0.5).abs() * (frame.width as f64) < frame.height as f64 * 0.28
            })
            .min_by(|(_, a), (_, b)| {
                (a.1 - reference / 1080.)
                    .abs()
                    .total_cmp(&(b.1 - reference / 1080.).abs())
            })
        {
            rows.push((reference, point.1));
        }
    }
    let (&(first, top), &(last, bottom)) = (rows.first()?, rows.last()?);
    if last <= first || bottom <= top {
        return None;
    }
    let height = frame.height as f64;
    let width = frame.width as f64;
    let scale = (bottom - top) * height / (last - first);
    let title = labels.iter().find(|(text, point)| {
        matches!(text.as_str(), "menu" | "menux")
            && point.1 < top
            && (point.0 - 0.5).abs() * width < height * 0.2
    });
    let (cx, ty) = title.map_or((0.5, top - (first - 389.) * scale / height), |(_, p)| {
        (p.0, p.1)
    });
    let own = labels.iter().any(|(text, point)| {
        text.contains("prlv")
            && (text.contains("serv") || text.contains("comm"))
            && point.1 > bottom
            && (point.0 - cx).abs() * width < height * 0.25
    });
    Some((
        own,
        Point(
            (cx + 163. * scale / width).clamp(0., 1.),
            (ty - scale / height).clamp(0., 1.),
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_private_commands_only_below_a_recognized_menu() {
        let pixels = vec![0; 192 * 108 * 3];
        let frame = Frame::new(&pixels, 192, 108, 192 * 3, 3, false).unwrap();
        let word = |text: &str, x, y| Word {
            text: text.into(),
            rect: Rect(x, y, x, y),
        };
        let mut words = vec![
            word("Menu", 0.5, 0.36),
            word("Season", 0.5, 0.41),
            word("Settings", 0.5, 0.54),
            word("Privote Server Commonds", 0.8, 0.67),
        ];
        assert_eq!(measure(&words, &frame).map(|m| m.0), Some(false));
        words.push(word("Private Server Commands", 0.5, 0.68));
        assert_eq!(measure(&words, &frame).map(|m| m.0), Some(true));
        assert!(measure(&words[2..], &frame).is_none());
    }

    #[test]
    fn rejoin_accepts_roblox_private_links_and_rejects_other_hosts() {
        let share = "roblox://navigation/share_links?code=abc_123&type=Server";
        assert_eq!(
            roblox_deep_link("https://www.roblox.com/share?code=abc_123&type=Server").as_deref(),
            Some(share)
        );
        assert_eq!(roblox_deep_link(share).as_deref(), Some(share));
        assert_eq!(
            roblox_deep_link("https://www.roblox.com/ko/share?type=Server&code=abc_123").as_deref(),
            Some(share)
        );
        let private = "roblox://placeId=123&linkCode=abc";
        assert_eq!(roblox_deep_link(private).as_deref(), Some(private));
        assert_eq!(
            roblox_deep_link(
                "https://www.roblox.com/en-us/games/123/title?privateServerLinkCode=abc"
            )
            .as_deref(),
            Some(private)
        );
        assert!(
            roblox_deep_link("https://www.roblox.com/profile/share?code=abc&type=Server").is_none()
        );
        assert!(
            roblox_deep_link("https://www.roblox.com/ko/share?code=abc&type=PrivateChat").is_none()
        );
        assert_eq!(
            roblox_deep_link("https://www.roblox.com/games/123/title?privateServerLinkCode=abc")
                .as_deref(),
            Some(private)
        );
        assert!(
            roblox_deep_link("https://www.roblox.com.example.org/share?code=abc&type=Server")
                .is_none()
        );
        assert!(
            roblox_deep_link("https://www.roblox.com/share?code=abc%26bad&type=Server").is_none()
        );
    }

    #[test]
    fn rejoin_accepts_a_single_copied_server_link_without_retaining_extras() {
        let link = "roblox://navigation/share_links?code=abc_123&type=Server";
        for pasted in [
            "<https://www.roblox.com/share?code=abc_123&type=Server>",
            "https://www.roblox.com/ko/share/?code=abc_123&amp;type=Server",
            "https://roblox.com/share-links?type=server&code=abc_123&tracking=x",
            "https%3A%2F%2Fwww.roblox.com%2Fshare%3Fcode%3Dabc_123%26type%3DServer",
        ] {
            assert_eq!(roblox_deep_link(pasted).as_deref(), Some(link));
        }
        for invalid in [
            "https://example.com/?url=https://roblox.com/share?code=a&type=Server",
            "https://roblox.com/share?code=a&code=b&type=Server",
            "https://roblox.com/share?code=a&amp;type=PrivateChat",
            "roblox://other/share_links?code=a&type=Server",
            "https://roblox.com/profile?placeId=123&linkCode=a",
            "https://roblox.com/share?code=a%26type=Server",
            "https://roblox.com/share?type=Server&code=a\nhttps://roblox.com/share?code=b",
        ] {
            assert!(roblox_deep_link(invalid).is_none());
        }
    }

    #[test]
    fn partial_reset_does_not_resend_menu_or_confirm() {
        for failed in [0, 1, 2] {
            let mut job = ScreenJob::new(&json!({}), false, 0.);
            for (i, key) in [0x1b, 0x52, 0x0d].into_iter().enumerate().take(failed + 1) {
                let at = i as f64;
                assert!(
                    matches!(job.tick(at,None,&[]), Step::Input(Motion::Keys(keys, _)) if keys == [key])
                );
                job.ack(i != failed, at);
            }
            assert!(matches!(job.tick(60., None, &[]), Step::Done));
        }
    }

    #[test]
    fn gives_up_after_five_missing_targets_without_sending_a_key() {
        let mut job = ScreenJob::new(&json!({}), false, 0.);
        let mut at = 0.;
        for attempt in 1..=5 {
            job.missing_target(at);
            if attempt < 5 {
                assert!(matches!(job.tick(at, None, &[]), Step::Wait(_)));
                at += f64::from(attempt * 2);
            }
        }
        assert!(matches!(job.tick(at, None, &[]), Step::Done));
    }
}

/// Accept only a single Roblox private-server destination. Both forms used
/// to launch it are rebuilt from validated fields, never from the clipboard.
enum PrivateServer {
    Place(String, String),
    Share(String),
}

impl PrivateServer {
    fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let value = value
            .strip_prefix('<')
            .and_then(|s| s.strip_suffix('>'))
            .unwrap_or(value);
        if value.is_empty() || value.len() > 2048 {
            return None;
        }
        // Some copy-link controls escape the entire URL. Never decode a query
        // twice: a %26 inside a normal code must not become another parameter.
        let decoded;
        let value = if value
            .get(..14)
            .is_some_and(|s| s.eq_ignore_ascii_case("https%3a%2f%2f"))
            && !value.contains(['?', '&', '#'])
        {
            decoded = reqwest::Url::parse(&format!("https://roblox.com/?url={value}"))
                .ok()?
                .query_pairs()
                .next()?
                .1
                .into_owned();
            decoded.as_str()
        } else {
            value
        };
        if value
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '\\'))
        {
            return None;
        }
        let value = value.replace("&amp;", "&");
        let url = reqwest::Url::parse(&value).ok()?;
        if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
            return None;
        }
        let mut path = url.path().trim_matches('/');
        let query = match url.scheme() {
            "https" if matches!(url.host_str(), Some("roblox.com" | "www.roblox.com")) => {
                if let Some((locale, rest)) = path.split_once('/') {
                    let letters =
                        |s: &str| s.len() == 2 && s.bytes().all(|c| c.is_ascii_alphabetic());
                    if letters(locale)
                        || locale
                            .split_once('-')
                            .is_some_and(|(a, b)| letters(a) && letters(b))
                    {
                        path = rest.trim_end_matches('/');
                    }
                }
                url.query()?
            }
            "roblox" if url.host_str() == Some("navigation") && path == "share_links" => {
                url.query()?
            }
            "roblox"
                if value.starts_with("roblox://placeId=")
                    && url.query().is_none()
                    && path.is_empty() =>
            {
                value.strip_prefix("roblox://")?
            }
            _ => return None,
        };
        let pairs: Vec<_> = reqwest::Url::parse(&format!("https://roblox.com/?{query}"))
            .ok()?
            .query_pairs()
            .into_owned()
            .collect();
        let field = |keys: &[&str]| -> Option<Option<&str>> {
            let mut found = pairs
                .iter()
                .filter(|(key, _)| keys.iter().any(|k| key.eq_ignore_ascii_case(k)));
            let first = found.next().map(|(_, value)| value.as_str());
            found.next().is_none().then_some(first)
        };
        let code_ok = |value: &&str| {
            (1..=128).contains(&value.len())
                && value
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == b'-' || ch == b'_')
        };
        let place = field(&["placeId"])?;
        let private = field(&["privateServerLinkCode", "privateServerLink", "linkCode"])?;
        let code = field(&["code"])?;
        let kind = field(&["type"])?;
        if matches!(path, "share" | "share_links" | "share-links") {
            if place.is_some()
                || private.is_some()
                || kind.is_some_and(|k| !k.eq_ignore_ascii_case("server"))
            {
                return None;
            }
            return Some(Self::Share(code.filter(code_ok)?.into()));
        }
        let place = if path.is_empty() {
            place?
        } else {
            let id = path.strip_prefix("games/")?.split('/').next()?;
            if place.is_some_and(|p| p != id) {
                return None;
            }
            id
        };
        if code.is_some()
            || !(1..=20).contains(&place.len())
            || !place.bytes().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        Some(Self::Place(place.into(), private.filter(code_ok)?.into()))
    }

    fn deep_link(&self) -> String {
        match self {
            Self::Place(place, code) => format!("roblox://placeId={place}&linkCode={code}"),
            Self::Share(code) => format!("roblox://navigation/share_links?code={code}&type=Server"),
        }
    }

    #[cfg(any(target_os = "windows", test))]
    fn web_link(&self) -> String {
        match self {
            Self::Place(place, code) => {
                format!("https://www.roblox.com/games/{place}?privateServerLinkCode={code}")
            }
            Self::Share(code) => format!("https://www.roblox.com/share?code={code}&type=Server"),
        }
    }
}

pub(crate) fn roblox_deep_link(value: &str) -> Option<String> {
    Some(PrivateServer::parse(value)?.deep_link())
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn open_private_link(
    value: &str,
    mut open: impl FnMut(&str) -> Result<(), String>,
) -> Result<bool, String> {
    let server = PrivateServer::parse(value).ok_or("비공개 서버 링크 형식을 확인하세요.")?;
    if open(&server.deep_link()).is_ok() {
        Ok(false)
    } else {
        open(&server.web_link())
            .map_err(|_| "Roblox와 브라우저에서 비공개 서버 링크를 열지 못했습니다.")?;
        Ok(true)
    }
}

#[test]
fn launcher_uses_the_same_private_server_in_a_browser_only_if_the_handler_failed() {
    for input in [
        "roblox://placeId=123&linkCode=abc",
        "roblox://navigation/share_links?code=abc_123&type=Server",
    ] {
        let mut attempts = Vec::new();
        let browser = open_private_link(input, |uri| {
            attempts.push(uri.to_string());
            if uri.starts_with("https://www.roblox.com/") {
                Ok(())
            } else {
                Err("unregistered".into())
            }
        });
        assert_eq!(browser, Ok(true));
        assert_eq!(attempts[0], input);
        assert_eq!(roblox_deep_link(&attempts[1]).as_deref(), Some(input));
        attempts.clear();
        assert_eq!(
            open_private_link(input, |uri| {
                attempts.push(uri.to_string());
                Ok(())
            }),
            Ok(false)
        );
        assert_eq!(attempts.len(), 1);
    }
    assert!(open_private_link("https://example.net", |_| panic!()).is_err());
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub(crate) struct Play {
    pub(crate) standalone: bool,
    points: Vec<Point>,
    index: usize,
    taps: usize,
    next: f64,
    interval: f64,
    load_wait: f64,
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
impl Play {
    pub(crate) fn new(config: &Value, standalone: bool) -> Self {
        let point = |key| {
            serde_json::from_value::<Point>(config["play"][key].clone())
                .ok()
                .filter(|p| (0. ..1.).contains(&p.0) && (0. ..1.).contains(&p.1))
        };
        let points = match (point("pos"), point("skip_pos")) {
            (Some(play), Some(skip)) => vec![play, skip],
            _ => Vec::new(),
        };
        Self {
            standalone,
            points,
            index: 0,
            taps: 0,
            next: 0.,
            interval: config["play"]["interval"]
                .as_f64()
                .unwrap_or(0.15)
                .clamp(0.1, 30.),
            load_wait: if standalone {
                1.
            } else {
                config["ret"]["start_wait"]
                    .as_f64()
                    .or_else(|| config["play"]["load_wait"].as_f64())
                    .unwrap_or(7.5)
                    .clamp(0., 60.)
            },
        }
    }

    pub(crate) fn manual(&self) -> bool {
        self.points.is_empty()
    }

    pub(crate) fn status(&self, left: f64) -> String {
        let stage = if self.manual() {
            "직접 입장해 주세요 · 입장 로그 확인 중".to_owned()
        } else if self.next == 0. {
            "Roblox 창 대기".to_owned()
        } else if self.taps == 0 {
            "게임 로딩 대기".to_owned()
        } else {
            format!("Play · Skip {}회 시도, 입장 로그 확인 중", self.taps)
        };
        format!("{stage} · {}초 남음", left.ceil() as u32)
    }

    pub(crate) fn tap(&mut self, at: f64) -> Option<Motion> {
        if self.points.is_empty() {
            return None;
        }
        if self.next == 0. {
            self.next = at + self.load_wait;
        }
        if at < self.next {
            return None;
        }
        let point = self.points[self.index];
        self.taps += 1;
        self.index = (self.index + 1) % self.points.len();
        self.next = at + self.interval;
        Some(Motion::Tap(point, 30))
    }
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub(crate) fn join_cursor() -> Option<(std::path::PathBuf, u64)> {
    let path = crate::biome::latest_desktop_log()?;
    let size = std::fs::metadata(&path).ok()?.len();
    Some((path, size))
}

#[cfg(desktop)]
fn entered_game(text: &str) -> bool {
    static MARKER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)"state\\*"\s*:\s*\\*"Equipped"#).unwrap()
    });
    MARKER.is_match(text)
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub(crate) fn watch_join(generation: i32, cursor: Option<(std::path::PathBuf, u64)>) {
    use std::{
        fs::File,
        io::{Read, Seek, SeekFrom},
        thread,
        time::Duration,
    };
    let mut offsets: std::collections::HashMap<_, _> = cursor.into_iter().collect();
    let mut focused = false;
    loop {
        thread::sleep(Duration::from_millis(250));
        {
            let state = crate::runtime();
            if state.generation != generation || crate::now() >= state.returning_until {
                break;
            }
            if !focused
                && state
                    .return_play
                    .as_ref()
                    .is_some_and(|p| p.standalone || p.next > 0.)
            {
                focused = true;
            }
        }
        if !focused && crate::desktop::game_available() {
            focused = true;
            if let Err(error) = crate::desktop::focus_game() {
                let mut state = crate::runtime();
                if state.generation == generation && crate::now() < state.returning_until {
                    state.push_log(format!("Roblox를 직접 앞으로 가져와 주세요. {error}"));
                }
            }
        }
        let Some(path) = crate::biome::latest_desktop_log() else {
            continue;
        };
        let Ok(mut file) = File::open(&path) else {
            continue;
        };
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        let end = metadata.len();
        // Some clients append to the same log after a rejoin or truncate it in place.
        let offset = offsets
            .get(&path)
            .copied()
            .filter(|&pos| pos <= end)
            .unwrap_or(0)
            .max(end.saturating_sub(131_072));
        if offset >= end || file.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        let mut bytes = Vec::new();
        if file.take(131_072).read_to_end(&mut bytes).is_err() {
            continue;
        }
        if entered_game(&String::from_utf8_lossy(&bytes)) {
            let mut state = crate::runtime();
            if state.generation == generation && crate::now() < state.returning_until {
                state.returning_until = 0.;
                state.return_play = None;
                state.push_log("게임 입장을 확인했습니다.".into());
            }
            return;
        }
        if let Some(last_line) = bytes.iter().rposition(|&ch| ch == b'\n') {
            offsets.insert(path, offset + last_line as u64 + 1);
        } else {
            offsets.insert(path, offset);
        }
    }
    let mut state = crate::runtime();
    if state.generation == generation && state.returning_until > 0. {
        state.returning_until = 0.;
        let reason = match state.return_play.take() {
            Some(play) if play.manual() => "직접 입장 확인 시간 초과 · Roblox 로그를 확인하세요.",
            Some(play) if play.taps > 0 => {
                "입장 확인 시간 초과 · Play와 Skip 위치, Roblox 로그를 확인하세요."
            }
            _ => "입장 확인 시간 초과 · Roblox 창을 활성화하지 못했습니다.",
        };
        state.push_log(reason.into());
    }
}

#[cfg(desktop)]
#[test]
fn entry_accepts_plain_and_escaped_logs_and_reports_progress() {
    assert!(entered_game(r#"{"state": "Equipped"}"#));
    assert!(entered_game(r#"{\"state\":\"Equipped\"}"#));
    assert!(!entered_game(r#"{"state":"Unequipped"}"#));
    let config = serde_json::json!({"play":{"pos":[0.3,0.7],"skip_pos":[0.4,0.8]}});
    let mut p = Play::new(&config, true);
    assert!(p.tap(10.).is_none());
    assert!(matches!(p.tap(11.), Some(Motion::Tap(Point(0.3, 0.7), _))));
    assert!(matches!(p.tap(11.2), Some(Motion::Tap(Point(0.4, 0.8), _))));
    assert!(p.status(23.5).contains("24초"));
}

#[cfg(desktop)]
#[test]
fn incomplete_play_coordinates_never_send_partial_input() {
    for play in [
        serde_json::json!({}),
        serde_json::json!({"pos":[0.1, 0.8]}),
        serde_json::json!({"pos":[0.1, 0.8], "skip_pos":[1.2, 0.3]}),
    ] {
        let mut p = Play::new(&serde_json::json!({"play":play}), false);
        assert!(p.manual() && p.status(45.).contains("직접 입장"));
        assert!(p.tap(0.).is_none() && p.tap(20.).is_none());
    }
}
