//! A server that says it is starting.
//!
//! While a Swiftly Engine starts, or rebuilds its database after an update, every route answers 503 and its own API names the
//! reason: `code` is `starting`, with a `Retry-After`. For a page that is a server which does not answer, as every 503 is: the
//! same place, the same button, it asks again by itself. Only the words and the pace differ, and those are kept here beside
//! the page states, which are plain `Copy` enums (as the sentence of a 403 is, see `refusal`). A 503 without the code changes
//! nothing.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::{ErrorKind, HttpResponse, Url};

/// Seconds between two tries when the server names none.
const USUAL_WAIT: f64 = 5.0;
/// The shortest and the longest wait a server can ask for: never faster than any page asks, never slower than one that has
/// waited for a while.
const WAITS: (f64, f64) = (3.0, 30.0);
/// How long the word of a server counts without a new one. Longer than the longest wait, so it holds from try to try.
const COUNTS_FOR: Duration = Duration::from_secs(90);
/// The text of the same moment on the Engine's Jellyfin routes, which have no `code`.
const PLAIN: &[u8] = b"Migrating";

/// Whether the body of a 503 names the start.
fn names_the_start(body: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(body)
        .is_ok_and(|json| json.get("code").and_then(|c| c.as_str()) == Some("starting"))
}

/// The server asked says that it is starting.
#[must_use]
pub fn says_starting(response: &HttpResponse) -> bool {
    response.status == 503 && !response.elsewhere && names_the_start(&response.body)
}

/// An answer that may mean a start but does not say so: the Engine's own API has to be asked. Never taken for a start alone.
#[must_use]
pub fn may_be_starting(response: &HttpResponse) -> bool {
    response.status == 503 && !response.elsewhere && response.body.trim_ascii() == PLAIN
}

/// [`says_starting`] for the error a call ended with.
#[must_use]
pub fn is_starting(error: &ErrorKind) -> bool {
    matches!(error, ErrorKind::Http { status: 503, body: Some(body) } if names_the_start(body.as_bytes()))
}

struct Start {
    server: Url,
    at: Instant,
    wait: f64,
}

/// Name, port and path say which server it is: two on one machine are two.
fn is_same(one: &Url, other: &Url) -> bool {
    one.host_str() == other.host_str()
        && one.port_or_known_default() == other.port_or_known_default()
        && one.path().trim_end_matches('/') == other.path().trim_end_matches('/')
}

/// The servers an address can mean; without `http://` or `https://` the usual port of both.
fn meant(address: &str) -> Vec<Url> {
    let address = address.trim();
    let whole = if address.contains("://") {
        vec![address.to_owned()]
    } else {
        ["https", "http"].map(|s| format!("{s}://{address}")).into()
    };
    whole.iter().filter_map(|a| Url::parse(a).ok()).collect()
}

/// Who is starting now, by address.
struct Starts(Vec<Start>);

impl Starts {
    const fn new() -> Self {
        Self(Vec::new())
    }

    fn note(&mut self, asked: &Url, answer: &Result<HttpResponse, ErrorKind>, now: Instant) {
        let starts = match answer {
            Ok(r) if says_starting(r) => Some(wait(r)),
            // Neither a word about the start nor one that it is over: a busy server lets one request run into its time limit
            // while the next one is answered, and 502 to 504 come from a gateway in front of it.
            Ok(r) if matches!(r.status, 502..=504) || r.elsewhere => return,
            Err(_) => return,
            // It answers.
            Ok(_) => None,
        };
        self.0.retain(|s| {
            now.saturating_duration_since(s.at) < COUNTS_FOR && !is_same(&s.server, asked)
        });
        if let Some(wait) = starts {
            self.0.push(Start {
                server: asked.clone(),
                at: now,
                wait,
            });
        }
    }

    fn current(&self, now: Instant) -> impl Iterator<Item = &Start> {
        self.0
            .iter()
            .filter(move |s| now.saturating_duration_since(s.at) < COUNTS_FOR)
    }

    /// The wait the server at `address` asked for, `None` when it is not starting.
    fn wait(&self, address: &str, now: Instant) -> Option<f64> {
        let meant = meant(address);
        self.current(now)
            .find(|s| meant.iter().any(|m| is_same(m, &s.server)))
            .map(|s| s.wait)
    }

    fn starting(&self, address: &str, now: Instant) -> bool {
        self.wait(address, now).is_some()
    }
}

/// The wait the server asks for, within [`WAITS`].
fn wait(response: &HttpResponse) -> f64 {
    let asked = response
        .header("Retry-After")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .map_or(USUAL_WAIT, f64::from);
    asked.clamp(WAITS.0, WAITS.1)
}

static STARTS: Mutex<Starts> = Mutex::new(Starts::new());

/// Keeps what an answer of the server at `asked` says about its start: the code notes it, and only another answer of the server
/// ends it, or 90 seconds without a new word. A request without an answer and a gateway's 502, 503 or 504 say nothing.
pub fn note_start(asked: &Url, answer: &Result<HttpResponse, ErrorKind>) {
    STARTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .note(asked, answer, Instant::now());
}

/// Whether the server at this address (with its port and path, the scheme may be missing) said it is starting.
#[must_use]
pub fn server_starting(address: &str) -> bool {
    STARTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .starting(address, Instant::now())
}

/// Seconds until the next try while the server at this address (as in [`server_starting`]) is starting, `None` when it is not.
#[must_use]
pub fn starting_wait(address: &str) -> Option<f64> {
    STARTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .wait(address, Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url_error;

    const CODE: &str = r#"{"code":"starting","message":"Starting.","requestId":""}"#;

    fn answer(status: u16, body: &str, retry: Option<&str>) -> HttpResponse {
        let mut r = HttpResponse::new(status, body);
        if let Some(retry) = retry {
            r.headers.push(("Retry-After".into(), retry.into()));
        }
        r
    }

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn only_a_503_with_the_code_says_it() {
        assert!(says_starting(&answer(503, CODE, None)));
        for (status, body) in [
            (200, CODE),
            (500, CODE),
            (502, CODE),
            (503, ""),
            (503, "Migrating"),
            (503, "starting"),
            (503, r#"{"code":"overloaded"}"#),
            (503, r#"{"message":"starting"}"#),
            (503, "<html>503 Service Unavailable</html>"),
        ] {
            assert!(
                !says_starting(&answer(status, body, Some("5"))),
                "{status} {body}"
            );
        }
        let mut foreign = answer(503, CODE, None);
        foreign.elsewhere = true;
        assert!(!says_starting(&foreign), "another server's answer");
        let error = |status, body: &str| ErrorKind::Http {
            status,
            body: Some(body.into()),
        };
        assert!(is_starting(&error(503, CODE)));
        assert!(!is_starting(&error(503, "Migrating")));
        assert!(!is_starting(&error(500, CODE)));
    }

    #[test]
    fn the_plain_text_only_asks_for_the_question() {
        assert!(may_be_starting(&answer(503, "Migrating", None)));
        assert!(may_be_starting(&answer(503, "Migrating\n", None)));
        for (status, body) in [
            (503, ""),
            (503, CODE),
            (503, "Migrating now"),
            (200, "Migrating"),
        ] {
            assert!(!may_be_starting(&answer(status, body, None)), "{body}");
        }
    }

    #[test]
    fn the_wait_of_the_server_counts_within_limits() {
        for (asked, wait_for) in [
            (Some("5"), 5.0),
            (Some(" 12 "), 12.0),
            (Some("0"), 3.0),
            (Some("86400"), 30.0),
            (Some("Wed, 21 Oct 2026 07:28:00 GMT"), 5.0),
            (Some("-1"), 5.0),
            (None, 5.0),
        ] {
            let got = wait(&answer(503, CODE, asked));
            assert!((got - wait_for).abs() < f64::EPSILON, "{asked:?}: {got}");
        }
    }

    #[test]
    fn the_word_belongs_to_one_server_and_ends_with_its_next_answer() {
        let now = Instant::now();
        let engine = url("http://nas.test:8097/base");
        let other = url("http://nas.test:8096");
        let starting = Ok(answer(503, CODE, Some("7")));
        let silent = |code| Err(ErrorKind::Network { code });
        for (end, ends) in [
            (Ok(answer(200, "{}", None)), true),
            (Ok(answer(401, "", None)), true),
            (Ok(answer(500, "", None)), true),
            (silent(url_error::TIMED_OUT), false),
            (silent(url_error::CANNOT_CONNECT_TO_HOST), false),
            (Ok(answer(502, "", None)), false),
            (Ok(answer(504, "", None)), false),
            (Ok(answer(503, "Service Unavailable", None)), false),
            (Err(ErrorKind::Cancelled), false),
        ] {
            let mut starts = Starts::new();
            starts.note(&engine, &starting, now);
            for same in ["http://NAS.test:8097/base/", "nas.test:8097/base"] {
                assert!(starts.starting(same, now), "{same}");
            }
            for another in [
                "http://nas.test:8096",
                "http://nas.test:8097",
                "http://nas.test:8097/other",
                "http://tv.test:8097/base",
                "nas.test",
                "Der Server",
                "",
            ] {
                assert!(!starts.starting(another, now), "{another}");
            }
            assert_eq!(starts.wait(engine.as_str(), now), Some(7.0));
            assert_eq!(starts.wait(other.as_str(), now), None);
            // Another service on the same machine says nothing about this one.
            starts.note(&other, &Ok(answer(200, "{}", None)), now);
            assert!(starts.starting(engine.as_str(), now));
            starts.note(&engine, &end, now);
            assert_eq!(starts.starting(engine.as_str(), now), !ends, "{end:?}");
            assert_eq!(starts.wait(engine.as_str(), now).is_none(), ends, "{end:?}");
        }
    }

    #[test]
    fn the_word_runs_out() {
        let now = Instant::now();
        let mut starts = Starts::new();
        starts.note(&url("http://[::1]:8097"), &Ok(answer(503, CODE, None)), now);
        let longest = Duration::from_secs_f64(WAITS.1);
        assert!(starts.starting("http://[::1]:8097", now + longest * 2));
        assert!(!starts.starting("http://[::1]:8097", now + COUNTS_FOR));
        assert_eq!(starts.wait("http://[::1]:8097", now + COUNTS_FOR), None);
    }

    #[test]
    fn a_503_without_the_code_notes_nothing() {
        let now = Instant::now();
        let mut starts = Starts::new();
        starts.note(
            &url("http://tv.test"),
            &Ok(answer(503, "Migrating", Some("5"))),
            now,
        );
        assert!(!starts.starting("http://tv.test", now));
    }

    #[test]
    fn every_server_has_its_own_wait() {
        let now = Instant::now();
        let mut starts = Starts::new();
        for (server, asked) in [("http://a.test", "4"), ("http://b.test", "20")] {
            starts.note(&url(server), &Ok(answer(503, CODE, Some(asked))), now);
        }
        assert_eq!(starts.wait("http://a.test", now), Some(4.0));
        assert_eq!(starts.wait("http://b.test", now), Some(20.0));
        assert_eq!(starts.wait("http://c.test", now), None);
    }

    #[test]
    fn an_address_without_a_scheme_means_the_usual_port_of_both() {
        let now = Instant::now();
        for base in ["http://tv.test/", "https://tv.test"] {
            let mut starts = Starts::new();
            starts.note(&url(base), &Ok(answer(503, CODE, None)), now);
            assert!(starts.starting("tv.test", now), "{base}");
            assert!(!starts.starting("tv.test:8096", now), "{base}");
        }
    }
}
