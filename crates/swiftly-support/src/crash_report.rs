//! "Share crash report": what the host writes to a file when the app dies from an uncaught error, and what it
//! offers on the next start.
//!
//! Sans-I/O: the host catches the crash, calls [`compose`] and writes the text; on the next start it reads the file
//! (if any) into a [`CrashNotice`], shows the notice while [`CrashNotice::report`] has a text and deletes the file
//! when [`CrashNotice::close`] says so. The report holds the version, the system, the time and the stack, never
//! log lines or settings, and the stack passes the log redaction so an address with a key or password is blacked out.

use crate::log_ring::{iso8601_utc, redact};

/// Name of the file the host keeps the pending report in.
pub const FILE_NAME: &str = "Swiftly-Absturz.txt";

/// Longest stack text kept (chars); a recursion crash can be a megabyte.
pub const MAX_STACK: usize = 12_000;

/// The crash report text: version line, system line, `Stand <ISO8601>`, the thread, an empty line, the stack.
pub fn compose(
    version_line: &str,
    system: &str,
    unix_seconds: f64,
    thread: &str,
    stack: &str,
) -> String {
    let stack = redact(stack);
    let stack: String = if stack.chars().count() > MAX_STACK {
        let head: String = stack.chars().take(MAX_STACK).collect();
        format!("{head}\n\u{2026} (cut)")
    } else {
        stack
    };
    [
        version_line.to_owned(),
        system.to_owned(),
        format!("Stand {}", iso8601_utc(unix_seconds)),
        format!("Thread {}", redact(thread)),
        String::new(),
        stack,
    ]
    .join("\n")
}

/// The notice on start: nothing to offer, a report to offer, or already answered.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CrashNotice {
    #[default]
    Nothing,
    Offered(String),
    Closed,
}

impl CrashNotice {
    /// From the file's text (`None` when there is no file). A blank file offers nothing.
    pub fn found(text: Option<String>) -> Self {
        match text {
            Some(t) if !t.trim().is_empty() => Self::Offered(t),
            _ => Self::Nothing,
        }
    }

    /// The text to share while the notice is open.
    pub fn report(&self) -> Option<&str> {
        match self {
            Self::Offered(t) => Some(t),
            _ => None,
        }
    }

    /// The user shared or dismissed. Returns whether the file has to be deleted now; a second call returns false.
    pub fn close(&mut self) -> bool {
        let had = matches!(self, Self::Offered(_));
        if had {
            *self = Self::Closed;
        }
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_has_parts_and_no_secret() {
        let t = compose(
            "Swiftly 1.0 (Build 2)",
            "Android 15",
            0.0,
            "main",
            "boom at http://u:pw@host/x?api_key=ABC123\n at A.b",
        );
        assert!(t.starts_with(
            "Swiftly 1.0 (Build 2)\nAndroid 15\nStand 1970-01-01T00:00:00Z\nThread main\n\nboom"
        ));
        assert!(!t.contains("ABC123") && !t.contains("u:pw@"));
        assert!(t.ends_with("at A.b"));
    }

    #[test]
    fn long_stack_is_cut() {
        let t = compose("v", "s", 0.0, "t", &"x".repeat(MAX_STACK * 2));
        assert!(t.chars().count() < MAX_STACK + 200 && t.ends_with("(cut)"));
    }

    #[test]
    fn notice_offers_once() {
        assert_eq!(CrashNotice::found(None), CrashNotice::Nothing);
        assert_eq!(CrashNotice::found(Some(" \n".into())), CrashNotice::Nothing);
        let mut n = CrashNotice::found(Some("report".into()));
        assert_eq!(n.report(), Some("report"));
        assert!(n.close());
        assert_eq!(n.report(), None);
        assert!(!n.close());
        assert!(!CrashNotice::Nothing.close());
    }

    #[test]
    fn redacts_tokens_and_keyed_urls_everywhere() {
        let stack = "GET https://h.example/Items?api_key=KEY1&x=1 failed\n\
                     X-Emby-Token: TOK2\n\
                     Authorization: MediaBrowser Token=\"TOK3\", Client=\"x\"\n\
                     at https://user:PASS4@h.example/p?ApiKey=KEY5";
        let t = compose("v", "s", 0.0, "worker api_key=TH6", stack);
        for secret in ["KEY1", "TOK2", "TOK3", "PASS4", "KEY5", "TH6"] {
            assert!(!t.contains(secret), "{secret} leaked:\n{t}");
        }
        assert!(t.contains("failed") && t.contains("h.example"));
    }

    #[test]
    fn cut_keeps_valid_utf8_and_the_limit() {
        // Multi-byte chars right at the limit: the cut is by chars, never inside one.
        for unit in ["\u{e4}", "\u{20ac}", "\u{1f600}", "e\u{301}"] {
            let t = compose("v", "s", 0.0, "t", &unit.repeat(MAX_STACK + 7));
            assert!(t.ends_with("\n\u{2026} (cut)"));
            let stack = t.split("\n\n").nth(1).unwrap();
            let body = stack.strip_suffix("\n\u{2026} (cut)").unwrap();
            assert_eq!(body.chars().count(), MAX_STACK);
        }
        // Exactly at the limit: not cut.
        let t = compose("v", "s", 0.0, "t", &"x".repeat(MAX_STACK));
        assert!(!t.ends_with("(cut)"));
    }

    #[test]
    fn secret_at_the_cut_edge_is_redacted_before_cutting() {
        let stack = format!("{}api_key=SECRET9", "x".repeat(MAX_STACK - 10));
        let t = compose("v", "s", 0.0, "t", &stack);
        assert!(!t.contains("SECRET9") && !t.contains("SECRE"));
    }

    #[test]
    fn answered_notice_deletes_once_and_never_offers_again() {
        let mut n = CrashNotice::found(Some("report".into()));
        assert!(n.close(), "first answer deletes the file");
        assert_eq!(n, CrashNotice::Closed);
        assert_eq!(n.report(), None);
        assert!(!n.close(), "second answer deletes nothing");
        // A closed notice does not come back from the same value; a new start reads the (deleted) file again.
        assert_eq!(CrashNotice::found(None), CrashNotice::Nothing);
        let mut none = CrashNotice::Nothing;
        assert!(!none.close());
        assert_eq!(none, CrashNotice::Nothing);
    }
}
