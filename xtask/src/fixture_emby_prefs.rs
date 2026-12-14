//! The Emby side of the settings sync in `cargo xtask fixture-server`: `/emby/DisplayPreferences/<id>?userId=&client=`.
//! [verify] The shape is what the plan assumes Emby does (the same `CustomPrefs` document as Jellyfin under the `/emby`
//! root); it is checked against this fixture only until a real Emby is at hand.
//!
//! * `GET` answers the stored document of that user (an empty `CustomPrefs` first), `POST` keeps it (204).
//! * Mode, per process: `SWIFTLY_FIXTURE_EMBY_PREFS=ok|missing|readonly`, or `POST /__emby_prefs/mode?missing` (404 on
//!   both calls, an Emby without the call), `?readonly` (403 on the write, a user who may not save), `?ok`.

use std::sync::Mutex;

use crate::fixture_server::Reply;

static DOCS: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());
static MODE: Mutex<Option<String>> = Mutex::new(None);

/// Paths this module answers.
pub fn handles(path: &str) -> bool {
    path.starts_with("/emby/DisplayPreferences/") || path.starts_with("/__emby_prefs/")
}

fn mode() -> String {
    MODE.lock()
        .ok()
        .and_then(|m| m.clone())
        .or_else(|| std::env::var("SWIFTLY_FIXTURE_EMBY_PREFS").ok())
        .unwrap_or_else(|| "ok".into())
}

fn user_of(target: &str) -> String {
    target
        .split_once('?')
        .map(|(_, q)| q)
        .unwrap_or_default()
        .split('&')
        .find_map(|p| p.strip_prefix("userId="))
        .unwrap_or_default()
        .to_owned()
}

/// The answer to `method` `target` (path with query); `None` when the path is not this module's.
pub fn answer(method: &str, target: &str, body: &str) -> Option<Reply> {
    if let Some(rest) = target.strip_prefix("/__emby_prefs/mode?") {
        if let Ok(mut m) = MODE.lock() {
            *m = Some(rest.to_owned());
        }
        if let Ok(mut d) = DOCS.lock() {
            d.clear();
        }
        return Some(Reply(204, "text/plain", Vec::new()));
    }
    if !target.starts_with("/emby/DisplayPreferences/") {
        return None;
    }
    let mode = mode();
    if mode == "missing" {
        return Some(Reply(404, "text/plain", b"Not Found".to_vec()));
    }
    let user = user_of(target);
    if method == "POST" {
        if mode == "readonly" {
            return Some(Reply(403, "text/plain", b"Forbidden".to_vec()));
        }
        if let Ok(mut d) = DOCS.lock() {
            d.retain(|(k, _)| *k != user);
            d.push((user, body.as_bytes().to_vec()));
        }
        return Some(Reply(204, "text/plain", Vec::new()));
    }
    let stored = DOCS
        .lock()
        .ok()
        .and_then(|d| d.iter().find(|(k, _)| *k == user).map(|(_, v)| v.clone()));
    Some(Reply(
        200,
        "application/json",
        stored.unwrap_or_else(|| br#"{"Id":"swiftly","CustomPrefs":{}}"#.to_vec()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GET: &str = "/emby/DisplayPreferences/swiftly?userId=e1&client=Swiftly";

    // One test: the mode is process-wide, so the cases run in order.
    #[test]
    fn emby_prefs_fixture_answers_200_then_404_and_403() {
        answer("POST", "/__emby_prefs/mode?ok", "").unwrap();
        let Reply(s, _, first) = answer("GET", GET, "").unwrap();
        assert_eq!(
            (s, first.as_slice()),
            (200, br#"{"Id":"swiftly","CustomPrefs":{}}"#.as_slice())
        );
        let doc = r#"{"Id":"swiftly","CustomPrefs":{"swiftly.changed":"1"}}"#;
        assert_eq!(answer("POST", GET, doc).unwrap().0, 204);
        assert_eq!(answer("GET", GET, "").unwrap().2, doc.as_bytes());
        // Another user has nothing.
        let other = "/emby/DisplayPreferences/swiftly?userId=e2&client=Swiftly";
        assert_eq!(answer("GET", other, "").unwrap().2, first);

        answer("POST", "/__emby_prefs/mode?readonly", "").unwrap();
        assert_eq!(answer("GET", GET, "").unwrap().0, 200);
        assert_eq!(answer("POST", GET, doc).unwrap().0, 403);

        answer("POST", "/__emby_prefs/mode?missing", "").unwrap();
        assert_eq!(answer("GET", GET, "").unwrap().0, 404);
        assert_eq!(answer("POST", GET, doc).unwrap().0, 404);

        answer("POST", "/__emby_prefs/mode?ok", "").unwrap();
        assert!(answer("GET", "/DisplayPreferences/swiftly", "").is_none());
    }
}
