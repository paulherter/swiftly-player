//! The values a request signed in with, and the address of another server without them.

use url::{Url, form_urlencoded};

use crate::{HttpRequest, Method};

/// The names under which Jellyfin, Emby and Plex take the sign-in in an address (any case); `secret` belongs to Quick
/// Connect, `pin` to a Plex profile.
const NAMES: [&str; 9] = [
    "api_key",
    "apikey",
    "x-plex-token",
    "x-emby-token",
    "x-mediabrowser-token",
    "token",
    "access_token",
    "secret",
    "pin",
];

/// Headers that say something about the request or the device. Every other one is access, also a name the user chose.
const DESCRIBING: [&str; 18] = [
    "accept",
    "accept-encoding",
    "accept-language",
    "cache-control",
    "connection",
    "content-length",
    "content-type",
    "host",
    "if-match",
    "if-modified-since",
    "if-none-match",
    "if-range",
    "origin",
    "pragma",
    "range",
    "referer",
    "upgrade",
    "user-agent",
];

/// A shorter value of a cookie or of an own header (`1`, `true`) is no secret, and other parameters may hold the same.
/// A shorter value of any kind is not looked for inside other values.
const SHORTEST: usize = 8;

/// The values one request signed in with, from its address and its headers. Never printed. The same rule as
/// `AddressAccess.swift` of the Apple apps.
pub(crate) struct SignIn(Vec<String>);

/// Whether an address carries a sign-in in its query.
pub fn carries_sign_in(url: &Url) -> bool {
    !SignIn::of(&HttpRequest::new(Method::Get, url.clone())).is_empty()
}

/// Takes the sign-in of `first`, a request to the own server, out of the address of another one: what a redirect does, for an
/// address the server names in its answer.
pub fn without_sign_in(url: &mut Url, first: &HttpRequest) {
    SignIn::of(first).leave_out(url);
}

/// `+` and a space are the same in a query; the values are compared with one of them.
fn plain(value: &str) -> String {
    value.replace(' ', "+")
}

impl SignIn {
    pub(crate) fn of(request: &HttpRequest) -> Self {
        let is_named = |name: &str| NAMES.iter().any(|n| name.eq_ignore_ascii_case(n));
        let mut found: Vec<String> = request
            .url
            .query_pairs()
            .filter(|(name, _)| is_named(name))
            .map(|(_, value)| plain(&value))
            .collect();
        for (name, value) in &request.headers {
            let name = name.to_ascii_lowercase();
            if is_named(&name) {
                found.push(plain(value));
            } else if name.ends_with("authorization") {
                found.push(plain(credentials(value)));
            } else if name == "cookie" {
                let held = value.split(';').filter_map(|c| c.split_once('='));
                found.extend(
                    held.map(|(_, v)| decoded(v.trim()))
                        .filter(|v| v.len() >= SHORTEST),
                );
            } else if !DESCRIBING.contains(&name.as_str())
                && !name.starts_with("x-plex-")
                && !name.starts_with("sec-")
                && value.len() >= SHORTEST
            {
                found.push(plain(value));
            }
        }
        found.retain(|v| !v.is_empty());
        Self(found)
    }

    /// The request carries no sign-in at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `url` without the parameters that carry one of the values. All others stay byte for byte: a signed address is only
    /// valid as it is.
    pub(crate) fn leave_out(&self, url: &mut Url) {
        let Some(query) = url.query() else { return };
        let kept: Vec<&str> = query.split('&').filter(|p| !self.is_in(p)).collect();
        if kept.len() == query.split('&').count() {
            return;
        }
        let rest = kept.join("&");
        url.set_query((!rest.is_empty()).then_some(rest.as_str()));
    }

    /// Whether the value of one parameter, as it is written in the address, is one of the values or holds one (an address to
    /// come back to, encoded once or twice).
    fn is_in(&self, parameter: &str) -> bool {
        let Some((_, value)) = parameter.split_once('=') else {
            return false;
        };
        let once = decoded(value);
        let twice = decoded(&once);
        self.0.iter().any(|v| {
            *v == once
                || (v.len() >= SHORTEST
                    && (once.contains(v.as_str()) || twice.contains(v.as_str())))
        })
    }
}

/// `MediaBrowser Client="…", Token="…"` holds it by name, every other scheme (`Bearer …`) right after its own.
fn credentials(value: &str) -> &str {
    const MARK: &str = "token=\"";
    if let Some(at) = value.to_ascii_lowercase().find(MARK) {
        let rest = &value[at + MARK.len()..];
        return rest.split('"').next().unwrap_or_default();
    }
    value.split_once(' ').map_or(value, |(_, rest)| rest)
}

/// `text` with its percent signs resolved once.
fn decoded(text: &str) -> String {
    let whole = format!("={}", text.replace('&', "%26"));
    form_urlencoded::parse(whole.as_bytes())
        .next()
        .map(|(_, v)| plain(&v))
        .unwrap_or_default()
}
