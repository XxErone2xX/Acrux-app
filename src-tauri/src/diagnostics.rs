//! Redact diagnostic copies only. Connections and settings still need their original values.
use regex::{Captures, Regex};
use std::{borrow::Cow, sync::LazyLock};

pub(crate) fn redact(text: &str) -> Cow<'_, str> {
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        // Credentials can be quoted or contain spaces. Drop the rest of that line.
        Regex::new(concat!(
            r"(?i)(?P<link>(?:(?:https?|roblox|discord)://|roblox-player:)\S+)|",
            r"(?:\b(?:authorization|cookie|(?:access[_-]?|refresh[_-]?)?token|api[_-]?key|",
            r#"privateServerLink(?:Code)?|linkCode|ps[_-]?link|webhooks?)["']?[ \t]*[:=]|\bbearer[ \t]+)[^\r\n]*"#,
        )).unwrap()
    });
    PRIVATE.replace_all(text, |found: &Captures<'_>| {
        if found.name("link").is_some() {
            "[링크]"
        } else {
            "[비공개]"
        }
    })
}

pub(crate) fn log_line(text: String) -> String {
    match redact(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(clean) => clean,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_before_buffering_and_keep_the_event_and_tile() {
        let mut app = crate::Runtime::default();
        app.push_log(
            "복귀 roblox://placeId=1&linkCode=demoA https://example.invalid/demoB 완료".into(),
        );
        assert_eq!(app.log[0].1, "복귀 [링크] [링크] 완료");
        app.push_log("HTTP 403\nAuthorization: Bearer demoC\n타일 4 (8, 9)".into());
        assert_eq!(app.log[1].1, "HTTP 403\n[비공개]\n타일 4 (8, 9)");
        assert_eq!(app.log_seq, 2);
    }

    #[test]
    fn diagnostics_are_idempotent_and_ordinary_lines_are_borrowed() {
        for sample in [
            "Bearer demo",
            "LINKCODE=demo",
            "privateServerLink=demo",
            "ps_link: demo",
            "roblox-player:demo",
            "access_token=demo",
            "webhook: demo",
            r#""token": "demo""#,
            "Cookie: demo",
            "HTTPS://example.invalid/demo",
        ] {
            let safe = redact(sample);
            assert!(!safe.contains("demo"));
            assert_eq!(redact(&safe), safe);
        }
        assert!(matches!(
            redact("HTTP 429 · tile 5 (89, 25)"),
            Cow::Borrowed(_)
        ));
    }
}
