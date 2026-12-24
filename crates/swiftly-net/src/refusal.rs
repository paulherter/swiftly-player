//! The sentence of a 403.
//!
//! A 403 is not a refused sign-in: the account is fine, the server just does not let it in now (a child's hours) or not
//! here. Servers say why in one language only, so their text is never shown: the three sentences Jellyfin and the Engine
//! send are recognised word for word and stand for a text of our own; the pages have their neutral words for the rest. The
//! page states are plain `Copy` enums, so the reason of the last 403 is kept here beside them.

use std::sync::{Mutex, PoisonError};

use crate::HttpResponse;

static LAST: Mutex<Option<&'static str>> = Mutex::new(None);

/// What the server says with a 403 (the whole body, plain text) and the catalogue key of our own sentence for it. The key
/// is also, word for word, the `message` the Engine's own `/api` sends for the same reason (its `german_denial`).
const KNOWN: [(&str, &str); 3] = [
    (
        "User is not allowed access at this time.",
        "Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.", // l10n:keep (a key: whoever shows it translates it)
    ),
    (
        "User is not allowed access from this device.",
        "Von diesem Gerät aus darfst du dich nicht anmelden.", // l10n:keep (as above)
    ),
    (
        "User is at their maximum number of sessions.",
        "Du bist schon auf so vielen Geräten angemeldet, wie erlaubt ist.", // l10n:keep (as above)
    ),
];

/// The catalogue key of our sentence for the body of a 403, `None` for any text we do not know (and for none at all).
#[must_use]
pub fn refusal_sentence_in(body: &str) -> Option<&'static str> {
    let body = body.trim();
    if body.starts_with('{') {
        let json: serde_json::Value = serde_json::from_str(body).ok()?;
        let message = json.get("message")?.as_str()?;
        return KNOWN
            .iter()
            .map(|(_, key)| *key)
            .find(|key| *key == message);
    }
    KNOWN
        .iter()
        .find(|(said, _)| *said == body)
        .map(|(_, key)| *key)
}

/// Keeps the reason of a 403 (or that we do not know it); any other answer leaves the note alone.
pub fn note_refusal(response: &HttpResponse) {
    if response.status == 403 {
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = std::str::from_utf8(&response.body)
            .ok()
            .and_then(refusal_sentence_in);
    }
}

/// The catalogue key of our sentence for the last 403, if we know its reason.
#[must_use]
pub fn refusal_sentence() -> Option<&'static str> {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_known_sentences_stand_for_our_own() {
        for (said, key) in [
            (
                "User is not allowed access at this time.",
                "Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.",
            ),
            (
                "User is not allowed access from this device.",
                "Von diesem Gerät aus darfst du dich nicht anmelden.",
            ),
            (
                "User is at their maximum number of sessions.",
                "Du bist schon auf so vielen Geräten angemeldet, wie erlaubt ist.",
            ),
        ] {
            assert_eq!(refusal_sentence_in(said), Some(key));
            assert_eq!(refusal_sentence_in(&format!("{said}\n")), Some(key));
            // The same reason from the Engine's `/api`.
            let api = format!(r#"{{"code":"forbidden","message":"{key}","requestId":"r"}}"#);
            assert_eq!(refusal_sentence_in(&api), Some(key));
        }
    }

    #[test]
    fn a_text_we_do_not_know_is_never_shown() {
        for body in [
            "",
            "{}",
            "Forbidden",
            "User is not allowed access.",
            "User is not allowed access at this time. Ask your parents.",
            "Error processing request.",
            "<html><body>403 Forbidden.</body></html>",
            r#"{"message":"User is not allowed access at this time."}"#,
            r#"{"message":"No access for you today."}"#,
            r#"{"code":"forbidden","message":"Das darfst du nicht. Frag einen Admin.","requestId":"r"}"#,
            r#"{"error":"Zu dieser Zeit darfst du nicht auf Swiftly zugreifen."}"#,
            r#"{"message":"Zu dieser Zeit darfst du nicht auf Swiftly zugreifen."#,
            "Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.",
        ] {
            assert_eq!(refusal_sentence_in(body), None, "{body}");
        }
    }
}
