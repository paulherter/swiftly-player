//! The cookies of the default transport, kept apart by server: scheme, name and port. A cookie by itself knows only a name,
//! and two servers on one machine are two.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{HeaderMap, SET_COOKIE};
use url::Url;

/// One jar for each server. `Debug` shows no cookie.
#[derive(Default)]
pub(crate) struct Cookies(Mutex<BTreeMap<String, Jar>>);

impl std::fmt::Debug for Cookies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cookies")
    }
}

/// Scheme, name and port.
pub(crate) fn server(url: &Url) -> String {
    url.origin().ascii_serialization()
}

impl Cookies {
    fn jars(&self) -> MutexGuard<'_, BTreeMap<String, Jar>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The `Cookie` field for a request to `url`. `way`: the servers that count as its own, the one asked last; of two
    /// cookies of one name the later server's is taken.
    pub(crate) fn field(&self, way: &[String], url: &Url) -> Option<String> {
        let jars = self.jars();
        let mut found: Vec<String> = Vec::new();
        for held in way.iter().rev().filter_map(|s| jars.get(s)?.cookies(url)) {
            let before = found.len();
            for pair in held.to_str().ok()?.split("; ") {
                let name = |p: &str| p.split('=').next().map(str::to_owned);
                if !found[..before].iter().any(|f| name(f) == name(pair)) {
                    found.push(pair.to_owned());
                }
            }
        }
        (!found.is_empty()).then(|| found.join("; "))
    }

    /// Keeps what the server at `url` set.
    pub(crate) fn keep(&self, headers: &HeaderMap, url: &Url) {
        let mut set = headers.get_all(SET_COOKIE).iter().peekable();
        if set.peek().is_some() {
            self.jars()
                .entry(server(url))
                .or_default()
                .set_cookies(&mut set, url);
        }
    }
}
