//! The startup installer runs before desktop services. Once running, only check for notifications.
mod install;
pub(crate) use install::{forward, start, status};

use reqwest::blocking::Client;
use std::{
    io::Read,
    sync::{mpsc, Mutex, OnceLock},
    thread,
    time::Duration,
};

const RELEASES: &str = "https://github.com/XxErone2xX/Acrux-app/releases";
const MARKER: &str = if cfg!(target_os = "windows") {
    "Acrux-Alpha.exe.version"
} else {
    "Acrux-Desktop.version"
};
const INTERVAL: Duration = Duration::from_secs(5 * 60);

fn release_destination(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443)
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}

// The small notification marker follows the same policy as the signed download.
fn release_client() -> reqwest::Result<Client> {
    Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 5 && release_destination(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .user_agent("Acrux-Alpha")
        .build()
}

static MONITOR: OnceLock<Monitor> = OnceLock::new();

struct Monitor {
    report: Mutex<Report>,
    refresh: mpsc::SyncSender<()>,
}

#[derive(Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    available: Option<Build>,
    checking: bool,
    failed: bool,
    can_install: bool,
    startup_issue: Option<&'static str>,
}

#[derive(Clone, serde::Serialize)]
struct Build {
    run: u64,
    commit: String,
}

pub(crate) fn report() -> Option<Report> {
    Some(MONITOR.get()?.report.lock().unwrap().clone())
}

pub(crate) fn can_restart() -> bool {
    report().is_some_and(|r| r.can_install && r.available.is_some())
}

// Reopening the tray window and launching a second EXE both reach the existing
// process. Wake its one checker, never the installer or a second worker.
pub(crate) fn refresh() {
    if let Some(monitor) = MONITOR.get() {
        let mut report = monitor.report.lock().unwrap();
        if !report.checking {
            report.checking = monitor.refresh.try_send(()).is_ok();
            report.failed = !report.checking;
        }
    }
}

pub fn release_url() -> Option<String> {
    let sha = report()?.available?.commit;
    let tag = if cfg!(target_os = "windows") {
        "alpha".to_owned()
    } else {
        format!("alpha-{sha}")
    };
    Some(format!("{RELEASES}/tag/{tag}"))
}

impl Build {
    fn parse(marker: &str) -> Option<Self> {
        if marker.len() > 96 {
            return None;
        }
        let (run, sha) = marker.trim().split_once(' ')?;
        let run = run.parse::<u64>().ok()?;
        if run == 0 || sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(Self {
            run,
            commit: sha.to_owned(),
        })
    }
}

impl Report {
    // This marker is only used for notifications. The startup installer always
    // fetches and verifies its own signed manifest before launching anything.
    fn finish(&mut self, installed: &str, run: u64, marker: Option<&str>) -> bool {
        self.checking = false;
        let Some(build) = marker.and_then(Build::parse) else {
            self.failed = true;
            return false;
        };
        self.failed = false;
        if build.run <= run
            || build.commit == installed
            || self
                .available
                .as_ref()
                .is_some_and(|last| build.run <= last.run)
        {
            return false;
        }
        let notify = self
            .available
            .as_ref()
            .is_none_or(|last| last.commit != build.commit);
        self.available = Some(build);
        notify
    }
}

fn fetch(client: &Client) -> Option<String> {
    let mut marker = String::new();
    let response = client
        .get(format!("{RELEASES}/download/alpha/{MARKER}"))
        .header("Cache-Control", "no-cache")
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.take(97).read_to_string(&mut marker).ok()?;
    Some(marker)
}

fn watch(app: tauri::AppHandle, startup_issue: Option<&'static str>) {
    // A local source build has no published build number to compare against.
    let (Some(installed), Some(run)) = (
        option_env!("GITHUB_SHA"),
        option_env!("GITHUB_RUN_NUMBER").and_then(|n| n.parse::<u64>().ok()),
    ) else {
        return;
    };
    #[cfg(target_os = "macos")]
    crate::macos::request_notifications();
    let (tx, rx) = mpsc::sync_channel(1);
    let monitor = MONITOR.get_or_init(|| Monitor {
        report: Mutex::new(Report {
            checking: true,
            startup_issue,
            can_install: install::enabled(startup_issue),
            ..Report::default()
        }),
        refresh: tx,
    });
    let worker = thread::Builder::new()
        .name("alpha-updates".into())
        .spawn(move || loop {
            monitor.report.lock().unwrap().checking = true;
            let marker = release_client().ok().and_then(|client| fetch(&client));
            let notify = monitor
                .report
                .lock()
                .unwrap()
                .finish(installed, run, marker.as_deref());
            if notify {
                let text = match crate::runtime().macro_settings["lang"].as_str() {
                    Some("en") => "An update is available. You can keep running the macro.",
                    Some("ja") => "新しいバージョンがあります。マクロはそのまま使えます。",
                    _ => "새 버전이 있습니다. 매크로는 계속 실행할 수 있습니다.",
                };
                crate::desktop::notify_update(&app, text);
            }
            if matches!(
                rx.recv_timeout(INTERVAL),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ) {
                return;
            }
        });
    if worker.is_err() {
        let mut report = monitor.report.lock().unwrap();
        report.checking = false;
        report.failed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marker_and_installer_share_the_release_destination_policy() {
        for host in [
            "github.com",
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
        ] {
            assert!(release_destination(
                &reqwest::Url::parse(&format!("https://{host}/file")).unwrap()
            ));
        }
        for url in [
            "https://example.invalid/file",
            "http://github.com/file",
            "https://github.com:8443/file",
            "https://user@github.com/file",
        ] {
            assert!(!release_destination(&reqwest::Url::parse(url).unwrap()));
        }
    }
    const LOCAL: &str = "0123456789abcdef0123456789abcdef01234567";
    #[test]
    fn announces_each_new_published_build_once() {
        let mut report = Report::default();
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
            assert!(!report.finish(LOCAL, 9, Some(invalid)));
            assert!(report.available.is_none());
        }
        assert!(report.finish(LOCAL, 9, Some(&format!("11 {first}\n"))));
        assert!(!report.finish(LOCAL, 9, Some(&format!("11 {first}"))));
        assert!(!report.finish(LOCAL, 9, Some(&format!("12 {first}"))));
        assert!(!report.finish(LOCAL, 9, Some(&format!("11 {second}"))));
        assert!(report.finish(LOCAL, 9, Some(&format!("13 {second}"))));
        assert_eq!(report.available.unwrap().commit, second);
    }

    #[test]
    fn a_failed_refresh_is_visible_and_does_not_lose_a_known_update() {
        let mut report = Report {
            checking: true,
            ..Report::default()
        };
        assert!(!report.finish(LOCAL, 116, Some("invalid")));
        assert!(report.failed && !report.checking);
        let latest = format!("117 {}", "f".repeat(40));
        assert!(report.finish(LOCAL, 116, Some(&latest)));
        assert!(!report.failed);
        assert!(!report.finish(LOCAL, 116, None));
        assert!(report.failed);
        assert_eq!(report.available.as_ref().unwrap().run, 117);
        assert!(!report.finish(LOCAL, 116, Some(&latest)));
        assert!(!report.failed);
    }
}
