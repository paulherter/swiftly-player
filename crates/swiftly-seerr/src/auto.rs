//! Automatic Seerr sign-in with the Jellyfin account's own credentials (`POST auth/jellyfin`).
//!
//! One enum, every move in [`AutoSignIn::transition`]. The password only ever passes through the
//! `password` closure of [`auto_sign_in`] into the request body; no state, error or log holds it.
//!
//! UI per state: `NotConfigured` = nothing shown, `Checking` / `SigningIn` = loading,
//! `NoPassword` = ask for it (manual sign-in), `Rejected` = error with the readable text (never
//! retried by itself), `Unreachable` = offline hint, `SignedIn` = done.

use swiftly_jellyfin::OwnHeader;
use swiftly_net::{ErrorKind, HttpTransport};

use crate::client::{CookieJar, SeerrClient, SeerrSessionState};
use crate::models::SeerrAccess;
use crate::session_owner::SessionOwner;

/// Where the host keeps the Jellyfin account's password for the automatic Seerr sign-in: one slot per
/// server and user (user names are not case sensitive), so another profile of the same server never gets (or deletes) this one's password.
/// Hosts put this name on their secure store (Keychain, Keystore-backed storage, the desktop vault).
#[must_use]
pub fn password_slot(server: &str, user: &str) -> String {
    ["seerr", server, &user.trim().to_lowercase(), PASSWORD].join("|")
}

/// Last part of the name [`password_slot`] gives. It is stored on every device and never shown.
pub(crate) const PASSWORD: &str = "passwort";

/// The secure-store slot of one account's Seerr session (address and cookie). One per server AND user: a profile never
/// sees the session of another profile of the same server. Hosts that keep the session themselves (Keychain, Keystore)
/// name it with this; the same name on every host.
#[must_use]
pub fn session_slot(server: &str, user: &str) -> String {
    format!("seerr|{server}|{}|sitzung", user.trim().to_lowercase())
}

/// The settings key of the time that account's Seerr session last changed on this device (same scope as [`session_slot`]).
#[must_use]
pub fn session_time_slot(server: &str, user: &str) -> String {
    format!("seerrSyncZeit|{server}|{}", user.trim().to_lowercase())
}

/// The settings key of a host that says whose Seerr account the session of an account is, same scope as [`session_slot`]. It
/// stays on this device and is never part of the settings sync.
///
/// - true: another one than the media server account's own (e-mail and password,
///   [`SignInMethod::Local`](crate::SignInMethod::Local)). Nothing signs in to that Seerr by itself with the media server account
///   when the session ends: the page asks. Also after a session ended of which nobody could say whose it was.
/// - false: the media server account's own ([`SessionOwner::MediaAccount`]). It signs in again by itself.
/// - not there: not known, a session from before this was kept. While such a session of a Jellyfin account is stored, nothing signs
///   in by itself; the next answer of Seerr with it says whose it is. Without a session the account signs in as ever.
///
/// "Disconnect" and a sign-out remove it.
#[must_use]
pub fn own_account_slot(server: &str, user: &str) -> String {
    format!("seerrOwnAccount|{server}|{}", user.trim().to_lowercase())
}

/// The slot of a whole server (one password for every profile). Not used, hosts delete it.
#[must_use]
pub fn legacy_password_slot(server: &str) -> String {
    ["seerr", server, "passwort"].join("|")
}

/// Whether `typed` is the media server account's own name (user names are not case sensitive). Only then a password typed in
/// the Seerr form is kept for the silent sign-in: another name's would take the place of the account's password, or lie in a
/// slot nothing reads and "disconnect" does not clear.
#[must_use]
pub fn is_account_name(account: &str, typed: &str) -> bool {
    let account = account.trim().to_lowercase();
    !account.is_empty() && account == typed.trim().to_lowercase()
}

/// Where the automatic sign-in stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoSignIn {
    /// Nothing started.
    Idle,
    /// No Seerr set up for this server.
    NotConfigured,
    /// The stored session is being checked.
    Checking(SeerrAccess),
    /// A session is needed and the host has no password for the account.
    NoPassword,
    /// Signing in with the stored credentials.
    SigningIn,
    /// Done: the connection to store.
    SignedIn(SeerrAccess),
    /// Seerr refused the stored password (401/403): the host forgets it and asks once by hand.
    Refused,
    /// Seerr said no (no Seerr there, login page, other): shown, not retried.
    Rejected(String),
    /// Seerr could not be reached; the next start tries again.
    Unreachable,
}

/// What can happen to an [`AutoSignIn`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoEvent {
    /// Start: `configured` = a Seerr address is set; `stored` = the saved connection, if any.
    Begin {
        /// A Seerr address is set for the server.
        configured: bool,
        /// The saved connection.
        stored: Option<SeerrAccess>,
    },
    /// Answer of `auth/me` for the stored connection.
    Checked(SeerrSessionState),
    /// The host's answer whether it has a password for the account.
    Password(bool),
    /// `auth/jellyfin` worked.
    Signed(SeerrAccess),
    /// `auth/jellyfin` failed.
    Failed(ErrorKind),
}

/// An event that does not fit the state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoRefused;

impl AutoSignIn {
    /// The only place the state changes.
    ///
    /// # Errors
    /// [`AutoRefused`] for an event the state cannot take; the state stays.
    pub fn transition(self, event: AutoEvent) -> Result<Self, AutoRefused> {
        Ok(match (self, event) {
            // A new run may start from any resting state, never in the middle of one.
            (
                Self::Idle
                | Self::NoPassword
                | Self::Rejected(_)
                | Self::Refused
                | Self::Unreachable
                | Self::SignedIn(_)
                | Self::NotConfigured,
                AutoEvent::Begin { configured, stored },
            ) => match (configured, stored) {
                (false, _) => Self::NotConfigured,
                (true, Some(a)) => Self::Checking(a),
                (true, None) => Self::SigningIn,
            },
            (Self::Checking(a), AutoEvent::Checked(state)) => match state {
                SeerrSessionState::Valid => Self::SignedIn(a),
                SeerrSessionState::Invalid => Self::SigningIn,
                SeerrSessionState::Unreachable => Self::Unreachable,
            },
            (Self::SigningIn, AutoEvent::Password(false)) => Self::NoPassword,
            (Self::SigningIn, AutoEvent::Password(true)) => Self::SigningIn,
            (Self::SigningIn, AutoEvent::Signed(a)) => Self::SignedIn(a),
            (Self::SigningIn, AutoEvent::Failed(e)) => match e {
                ErrorKind::Network { .. } => Self::Unreachable,
                ErrorKind::Http { status, .. } if status >= 500 => Self::Unreachable,
                ErrorKind::Http {
                    status: 401 | 403, ..
                } => Self::Refused,
                ErrorKind::Transport(swiftly_net::TransportReason::Other(text))
                    if text == crate::client::WRONG_CREDENTIALS =>
                {
                    Self::Refused
                }
                // The text is shown as it is, so it is the readable sentence in the app's language, never the key or
                // the name of the failure in the code.
                other => Self::Rejected(swiftly_l10n::error_text::readable_error(
                    &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
                    &other,
                )),
            },
            _ => return Err(AutoRefused),
        })
    }
}

/// Runs the machine to a resting state: checks the stored session, else signs in with the
/// Jellyfin user name and the password `password` yields (the host reads its Keychain there).
/// Returns the final state; a `SignedIn` carries the connection to store. Without `headers` the person's own ones of the
/// stored session go along ([`SeerrAccess::headers_for`]): a gateway in front would refuse the sign-in otherwise, and the
/// host would delete a good password.
pub async fn auto_sign_in<T: HttpTransport, J: CookieJar>(
    transport: &T,
    jar: &J,
    typed: &str,
    user: &str,
    stored: Option<SeerrAccess>,
    password: impl FnOnce() -> Option<String>,
    headers: &[OwnHeader],
) -> AutoSignIn {
    auto_sign_in_for(transport, jar, typed, user, "", stored, password, headers)
        .await
        .0
}

/// [`auto_sign_in`] that also says whose account the stored session is ([`SessionOwner`]), from the answer it reads anyway:
/// [`SessionOwner::Unknown`] unless that session works. `media_user` is the id of the Jellyfin account on this device.
#[allow(clippy::too_many_arguments)] // The arguments of `auto_sign_in` and one id.
pub async fn auto_sign_in_for<T: HttpTransport, J: CookieJar>(
    transport: &T,
    jar: &J,
    typed: &str,
    user: &str,
    media_user: &str,
    stored: Option<SeerrAccess>,
    password: impl FnOnce() -> Option<String>,
    headers: &[OwnHeader],
) -> (AutoSignIn, SessionOwner) {
    let mut owner = SessionOwner::Unknown;
    let step = |s: AutoSignIn, e: AutoEvent| s.transition(e).unwrap_or(AutoSignIn::Idle);
    let configured = !typed.trim().is_empty() || stored.is_some();
    let own = match &stored {
        Some(access) if headers.is_empty() => access.headers_for(typed).to_vec(),
        _ => headers.to_vec(),
    };
    let mut state = step(AutoSignIn::Idle, AutoEvent::Begin { configured, stored });
    if let AutoSignIn::Checking(a) = &state {
        let answer = SeerrClient::<T, J>::session_answer(transport, a, media_user).await;
        owner = answer.owner;
        state = step(state, AutoEvent::Checked(answer.state));
    }
    if state == AutoSignIn::SigningIn {
        let Some(secret) = password() else {
            return (step(state, AutoEvent::Password(false)), owner);
        };
        state = step(state, AutoEvent::Password(true));
        let result =
            SeerrClient::<T, J>::sign_in_typed(transport, jar, typed, user, &secret, &own).await;
        state = step(
            state,
            match result {
                Ok(a) => AutoEvent::Signed(a),
                Err(e) => AutoEvent::Failed(e),
            },
        );
    }
    (state, owner)
}
