//! The startup installer runs before desktop services. Once running, only check for notifications.
mod install;
pub(crate) use install::{forward, start, status};

use reqwest::blocking::Client;
use std::{io::Read, sync::Mutex, thread, time::Duration};

const RELEASES: &str = "https://github.com/XxErone2xX/Acrux-app/releases";
const MARKER: &str = if cfg!(target_os = "windows") {
    "Acrux-Alpha.exe.version"
} else {
    "Acrux-Desktop.version"
};
const INTERVAL: Duration = Duration::from_secs(5 * 60);
static AVAILABLE: Mutex<Option<String>> = Mutex::new(None);

pub fn available() -> Option<String> {
    AVAILABLE.lock().unwrap().clone()
}

pub fn release_url() -> Option<String> {
    let sha = available()?;
    let tag = if cfg!(target_os = "windows") {
        "alpha".to_owned()
    } else {
        format!("alpha-{sha}")
    };
    Some(format!("{RELEASES}/tag/{tag}"))
}

struct Watch {
    installed: &'static str,
    last_run: u64,
    last_sha: String,
}

impl Watch {
    // The package version is shared by all alpha builds. Order by the Alpha workflow run.
    fn accept(&mut self, marker: &str) -> Option<String> {
        if marker.len() > 96 {
            return None;
        }
        let (run, sha) = marker.trim().split_once(' ')?;
        let run = run.parse::<u64>().ok()?;
        if run <= self.last_run || sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        self.last_run = run;
        if sha == self.installed || sha == self.last_sha {
            return None;
        }
        self.last_sha = sha.to_owned();
        Some(self.last_sha.clone())
    }
}

fn fetch(client: &Client) -> Option<String> {
    let mut marker = String::new();
    client
        .get(format!("{RELEASES}/download/alpha/{MARKER}"))
        .header("Cache-Control", "no-cache")
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .take(97)
        .read_to_string(&mut marker)
        .ok()?;
    Some(marker)
}

pub fn watch(app: tauri::AppHandle) {
    // A local source build has no published build number to compare against.
    let (Some(installed), Some(run)) = (
        option_env!("GITHUB_SHA"),
        option_env!("GITHUB_RUN_NUMBER").and_then(|n| n.parse::<u64>().ok()),
    ) else {
        return;
    };
    #[cfg(target_os = "macos")]
    crate::macos::request_notifications();
    let _ = thread::Builder::new()
        .name("alpha-updates".into())
        .spawn(move || {
            let mut watch = Watch {
                installed,
                last_run: run,
                last_sha: String::new(),
            };
            let Ok(client) = Client::builder()
                .https_only(true)
                .timeout(Duration::from_secs(15))
                .user_agent("Acrux-Alpha")
                .build()
            else {
                return;
            };
            loop {
                if let Some(sha) = fetch(&client).and_then(|m| watch.accept(&m)) {
                    // Keep the app notice available even if notifications are blocked or the webview sleeps.
                    *AVAILABLE.lock().unwrap() = Some(sha);
                    let text = match crate::runtime().macro_settings["lang"].as_str() {
                        Some("en") => "An update is available. You can keep running the macro.",
                        Some("ja") => "新しいバージョンがあります。マクロはそのまま使えます。",
                        _ => "새 버전이 있습니다. 매크로는 계속 실행할 수 있습니다.",
                    };
                    crate::desktop::notify_update(&app, text);
                }
                thread::sleep(INTERVAL);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOCAL: &str = "0123456789abcdef0123456789abcdef01234567";
    #[test]
    fn announces_each_new_published_build_once() {
        let mut watch = Watch {
            installed: LOCAL,
            last_run: 9,
            last_sha: String::new(),
        };
        let first = "a".repeat(40);
        let second = "b".repeat(40);
        for invalid in [
            "",
            "not a release",
            "99 abc",
            "11 ../../archive",
            &"x".repeat(97),
            &format!("12 {}", "Z".repeat(40)),
            &format!("8 {first}"),
            &format!("9 {first}"),
            &format!("10 {LOCAL}"),
        ] {
            assert_eq!(watch.accept(invalid), None);
        }
        assert_eq!(watch.accept(&format!("11 {first}\n")), Some(first.clone()));
        assert_eq!(watch.accept(&format!("11 {first}")), None);
        assert_eq!(watch.accept(&format!("12 {first}")), None);
        assert_eq!(watch.accept(&format!("11 {second}")), None);
        assert_eq!(watch.accept(&format!("13 {second}")), Some(second));
    }
}
