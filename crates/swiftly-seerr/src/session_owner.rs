//! Whose Seerr account a stored session is: the one the media server account signs in to by itself, or another one.
//!
//! Seerr's `POST auth/jellyfin` picks its user by one thing, `jellyfinUserId == <id of the Jellyfin account>`, and `GET auth/me`
//! names that field for the user of the session. The same id means the silent sign-in ends at the very same Seerr user, also for
//! somebody who signed in with an e-mail address and linked the Jellyfin account. A missing or another id means it would not.

use serde_json::Value;

use crate::client::SeerrSessionState;

/// Whose account a session is, seen from the media server account on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionOwner {
    /// The Seerr user the media server account signs in to.
    MediaAccount,
    /// Another Seerr user: the media server account must not take its place.
    Another,
    /// The answer does not say.
    #[default]
    Unknown,
}

/// One answer to `auth/me`: whether the session works, and whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionAnswer {
    /// Whether the session works.
    pub state: SeerrSessionState,
    /// Whose it is; [`SessionOwner::Unknown`] unless the session works.
    pub owner: SessionOwner,
}

/// Reads the owner from the body of `auth/me`. `media_user` is the id of the Jellyfin account on this device.
///
/// Only that id is brought into the form Jellyfin writes (no dashes, small letters). Seerr's own value is compared as it is,
/// because Seerr compares it that way: another spelling there would not be found at a sign-in, and a new user be made.
#[must_use]
pub fn session_owner(body: &[u8], media_user: &str) -> SessionOwner {
    let ours = media_user.trim().replace('-', "").to_lowercase();
    let Ok(me) = serde_json::from_slice::<Value>(body) else {
        return SessionOwner::Unknown;
    };
    // The login page of a gateway answers 200 as well.
    if ours.is_empty() || !me.get("id").is_some_and(Value::is_number) {
        return SessionOwner::Unknown;
    }
    match me.get("jellyfinUserId") {
        Some(Value::String(theirs)) if *theirs == ours => SessionOwner::MediaAccount,
        // A user from a Jellyfin or Emby server without the field: a Swiftly Engine, which leaves it out.
        None if matches!(me.get("userType").and_then(Value::as_i64), Some(3 | 4)) => {
            SessionOwner::Unknown
        }
        _ => SessionOwner::Another,
    }
}
