//! Seerr (Jellyseerr / Overseerr): search, details, requests, the person filmography and the
//! sign-in with an explicit cookie. The session cookie is part of [`SeerrConnection`], which the
//! host keeps in its secret store (`seerr|<account>`); the platform cookie jar is only the
//! fallback of the sign-in and is forgotten on sign-out.

use std::sync::Arc;

use swiftly_jellyfin::{OwnHeader, OwnHeaders};
use swiftly_net::Url;
use swiftly_seerr::{
    CookieJar, SeerrAccess, SeerrClient, SeerrDetail, SeerrHit, SeerrPerson, SeerrSeason,
    SeerrSessionState, SeerrState, SessionOwner,
};

use crate::error::CoreError;
use crate::transport::CoreTransport;

#[uniffi::remote(Record)]
pub struct OwnHeader {
    pub name: String,
    pub value: String,
}

#[uniffi::remote(Enum)]
pub enum SeerrState {
    Opened,
    WaitsSharing,
    Loads,
    PartWayPresent,
    Present,
    Blocklisted,
    Deleted,
}

#[uniffi::remote(Record)]
pub struct SeerrHit {
    pub id: i64,
    pub art: String,
    pub title: String,
    pub year: Option<i64>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub state: SeerrState,
}

#[uniffi::remote(Record)]
pub struct SeerrPerson {
    pub id: i64,
    pub name: String,
    pub role: Option<String>,
    pub image_path: Option<String>,
}

#[uniffi::remote(Record)]
pub struct SeerrSeason {
    pub number: i64,
    pub episodes: i64,
    pub state: SeerrState,
}

#[uniffi::remote(Record)]
pub struct SeerrDetail {
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub runtime: Option<i64>,
    pub rating: Option<f64>,
    pub seasons: Vec<SeerrSeason>,
    pub cast: Vec<SeerrPerson>,
    pub similar_one: Vec<SeerrHit>,
    pub state: Option<SeerrState>,
}

#[uniffi::remote(Enum)]
pub enum SeerrSessionState {
    Valid,
    Invalid,
    Unreachable,
}

#[uniffi::remote(Enum)]
pub enum SessionOwner {
    MediaAccount,
    Another,
    Unknown,
}

/// One answer of Seerr about the stored session: whether it works, and whose account it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct SeerrSessionAnswer {
    /// Whether the session works.
    pub state: SeerrSessionState,
    /// Whose it is; unknown unless the session works.
    pub owner: SessionOwner,
}

/// The stored connection of a Seerr: address and session cookie (`name=value`), plus the
/// user's own headers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SeerrConnection {
    /// Base address without `/api`.
    pub address: String,
    /// The session cookie.
    pub cookie: String,
    /// The user's own headers.
    pub headers: Vec<OwnHeader>,
}

impl From<SeerrAccess> for SeerrConnection {
    fn from(a: SeerrAccess) -> Self {
        Self {
            address: a.address,
            cookie: a.cookie,
            headers: a.headers,
        }
    }
}

/// What the silent move to https looks at (`Core::seerr_move_to_https`). No `Debug`: it carries the plex.tv token.
#[derive(uniffi::Record, Clone)]
pub struct SeerrMoveStart {
    /// The server as in `seerr_password_slot`.
    pub server: String,
    pub mode: swiftly_seerr::SeerrMode,
    pub media_address: Option<String>,
    /// The setting `seerrServer`.
    pub config: Option<String>,
    /// The profile's stored session.
    pub stored: SeerrConnection,
    /// The media server account's name.
    pub user: Option<String>,
    pub plex_token: Option<String>,
    /// The media server is a Swiftly Engine: a session of a Seerr the search had found next to it gives way to the Engine.
    #[uniffi(default = false)]
    pub media_is_engine: bool,
}

/// What the silent move to https ended with (`Core::seerr_move_to_https`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SeerrMoveEnd {
    /// Store this in place of the old session.
    Moved {
        /// The session and the address.
        session: SeerrMoved,
    },
    /// Seerr on https takes neither the session nor the account: drop the session, keep the password. The person signs in
    /// again on the Seerr page.
    SignInAgain,
    /// What is stored stays.
    Unchanged,
}

/// The session the silent move to https ended with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SeerrMoved {
    /// The new session to store for the profile.
    pub connection: SeerrConnection,
    /// The setting `seerrServer` of the server.
    pub server_config: String,
}

/// The refused address in the host's key-value store.
pub(crate) struct RefusedInStore {
    pub(crate) store: Arc<dyn crate::stores::KeyValueStore>,
    pub(crate) slot: String,
}

impl swiftly_seerr::RefusedMoves for RefusedInStore {
    fn refused_at(&self) -> Option<String> {
        String::from_utf8(self.store.get(self.slot.clone())?).ok()
    }
    fn remember(&self, address: &str) {
        self.store
            .set(self.slot.clone(), address.as_bytes().to_vec());
    }
}

/// The platform's cookie store (`HTTPCookieStorage` on Apple). Optional: every call sends the
/// cookie of the connection itself.
#[uniffi::export(with_foreign)]
pub trait SeerrCookieJar: Send + Sync {
    /// The session cookie (`name=value`) the platform received for this address, if any.
    fn session_cookie(&self, address: String) -> Option<String>;
    /// Removes all cookies of this address.
    fn forget(&self, address: String);
}

/// The host's secret seam for the Jellyfin account's password (Keychain / Keystore). Read only
/// when a sign-in is needed; never logged.
#[uniffi::export(with_foreign)]
pub trait SeerrPasswordSource: Send + Sync {
    /// The stored password of the signed-in Jellyfin account, if the host has one.
    fn password(&self) -> Option<String>;
    /// Keeps the password at Jellyfin sign-in (secure store only; never settings, sync or logs).
    fn remember(&self, password: String);
    /// Deletes it: sign-out, account removal, or Seerr refused it.
    fn forget(&self);
}

/// The secure-store slot of one account's password (`swiftly_seerr::password_slot`): the same name on every host.
#[uniffi::export]
#[must_use]
pub fn seerr_password_slot(server: String, user: String) -> String {
    swiftly_seerr::password_slot(&server, &user)
}

/// Whether a password typed in the Seerr form belongs to the media server account and may be kept
/// (`swiftly_seerr::is_account_name`).
#[uniffi::export]
#[must_use]
pub fn seerr_is_account_name(account: String, typed: String) -> bool {
    swiftly_seerr::is_account_name(&account, &typed)
}

/// The secure-store slot of one account's Seerr session (`swiftly_seerr::session_slot`): per server and user, never shared
/// between the profiles of a server. The same name on every host.
#[uniffi::export]
#[must_use]
pub fn seerr_session_slot(server: String, user: String) -> String {
    swiftly_seerr::session_slot(&server, &user)
}

/// The settings key of the time that account's Seerr session last changed here (`swiftly_seerr::session_time_slot`).
#[uniffi::export]
#[must_use]
pub fn seerr_session_time_slot(server: String, user: String) -> String {
    swiftly_seerr::session_time_slot(&server, &user)
}

/// The slot an earlier version used (one per server); hosts delete it when they find it.
#[uniffi::export]
#[must_use]
pub fn seerr_legacy_password_slot(server: String) -> String {
    swiftly_seerr::legacy_password_slot(&server)
}

/// Where the automatic Seerr sign-in ended (one state, one UI each).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SeerrAutoState {
    /// No Seerr for this server: show nothing.
    NotConfigured,
    /// Signed in (stored session still valid, or a new one): store this connection.
    SignedIn { connection: SeerrConnection },
    /// The host has no password: ask the user (manual sign-in).
    NoPassword,
    /// Seerr said no: show the text, do not retry by itself.
    Rejected { message: String },
    /// Seerr not reachable: offline hint, try again later.
    Unreachable,
}

impl From<swiftly_seerr::AutoSignIn> for SeerrAutoState {
    fn from(s: swiftly_seerr::AutoSignIn) -> Self {
        use swiftly_seerr::AutoSignIn as A;
        match s {
            A::SignedIn(a) => Self::SignedIn {
                connection: a.into(),
            },
            A::NoPassword | A::Refused => Self::NoPassword,
            A::Rejected(message) => Self::Rejected { message },
            A::Unreachable | A::Checking(_) | A::SigningIn => Self::Unreachable,
            A::NotConfigured | A::Idle => Self::NotConfigured,
        }
    }
}

pub(crate) struct JarAdapter(pub(crate) Option<Arc<dyn SeerrCookieJar>>);

impl CookieJar for JarAdapter {
    fn session_cookie(&self, address: &Url) -> Option<String> {
        self.0.as_ref()?.session_cookie(address.to_string())
    }
    fn forget(&self, address: &Url) {
        if let Some(j) = &self.0 {
            j.forget(address.to_string());
        }
    }
}

/// The sentence for a failed Seerr call, in the process-wide language (the host sets it once at start,
/// `swiftly_l10n::set_device_locale`).
pub(crate) fn readable(e: &swiftly_net::ErrorKind) -> CoreError {
    readable_in(&swiftly_l10n::current_locale(), e)
}

fn readable_in(locale: &swiftly_l10n::Locale, e: &swiftly_net::ErrorKind) -> CoreError {
    use swiftly_net::{ErrorKind, TransportReason};
    let message = match e {
        // A server's own words are no key and stay; the client's sentences are keys.
        ErrorKind::Transport(TransportReason::Other(t)) => {
            swiftly_l10n::Translator::new(locale.clone()).t(t)
        }
        other => swiftly_l10n::error_text::readable_error(
            &swiftly_l10n::Translator::new(locale.clone()),
            other,
        ),
    };
    CoreError::Failed { message }
}

/// A Seerr connection to talk to.
#[derive(uniffi::Object)]
pub struct SeerrModel {
    client: Arc<SeerrClient<CoreTransport, JarAdapter>>,
}

impl SeerrModel {
    /// The client, for the screens over the same connection.
    pub(crate) fn client(&self) -> &SeerrClient<CoreTransport, JarAdapter> {
        &self.client
    }

    /// The same client, shared with the hub of the screens (one session, one cookie state).
    pub(crate) fn shared_client(&self) -> Arc<SeerrClient<CoreTransport, JarAdapter>> {
        Arc::clone(&self.client)
    }

    #[cfg(test)]
    pub(crate) fn build(
        transport: CoreTransport,
        connection: SeerrConnection,
        jar: Option<Arc<dyn SeerrCookieJar>>,
    ) -> Arc<Self> {
        Self::build_stashed(transport, connection, jar, None, None)
    }

    /// The same, keeping the answer of every read in `stash` (the screens paint it before the live read).
    pub(crate) fn build_stashed(
        transport: CoreTransport,
        connection: SeerrConnection,
        jar: Option<Arc<dyn SeerrCookieJar>>,
        stash: Option<Arc<dyn swiftly_seerr::BodyStash>>,
        log: Option<swiftly_seerr::SeerrLog>,
    ) -> Arc<Self> {
        let access = SeerrAccess::new(&connection.address, &connection.cookie, &connection.headers);
        let sessions = Arc::clone(&transport.moved);
        let mut client =
            SeerrClient::with_jar(access, transport, JarAdapter(jar)).with_sessions(sessions);
        if let Some(stash) = stash {
            client = client.with_stash(stash);
        }
        if let Some(log) = log {
            client = client.with_log(log);
        }
        Arc::new(Self {
            client: Arc::new(client),
        })
    }

    /// Checks the stored session; without a valid one signs in with the Jellyfin user name and the
    /// password of `secret` (`swiftly_seerr::auto_sign_in`).
    pub(crate) async fn auto_sign_in(
        transport: CoreTransport,
        jar: Option<Arc<dyn SeerrCookieJar>>,
        typed: &str,
        user: &str,
        stored: Option<SeerrConnection>,
        secret: Arc<dyn SeerrPasswordSource>,
        headers: &[OwnHeader],
    ) -> SeerrAutoState {
        let jar = JarAdapter(jar);
        let stored = stored.map(|c| SeerrAccess::new(&c.address, &c.cookie, &c.headers));
        let end = swiftly_seerr::auto_sign_in(
            &transport,
            &jar,
            typed,
            user,
            stored,
            || secret.password(),
            headers,
        )
        .await;
        // Seerr refused the stored password: it is of no use, the host asks once by hand again.
        if end == swiftly_seerr::AutoSignIn::Refused {
            secret.forget();
        }
        end.into()
    }

    /// Signs in with the Jellyfin user (`auth/jellyfin`), trying the typed address with the
    /// schemes and ports of `Seerr.addresses`.
    pub(crate) async fn sign_in(
        transport: CoreTransport,
        jar: Option<Arc<dyn SeerrCookieJar>>,
        typed: &str,
        user: &str,
        password: &str,
        headers: &[OwnHeader],
    ) -> Result<SeerrConnection, CoreError> {
        let jar = JarAdapter(jar);
        SeerrClient::<CoreTransport, JarAdapter>::sign_in_typed(
            &transport, &jar, typed, user, password, headers,
        )
        .await
        .map(SeerrConnection::from)
        .map_err(|e| readable(&e))
    }
}

#[uniffi::export]
impl SeerrModel {
    /// The address this model talks to.
    pub fn address(&self) -> String {
        self.client.address().to_owned()
    }

    /// Hits for a term, people left out by the caller's view (empty on any failure).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn search(&self, term: String) -> Result<Vec<SeerrHit>, CoreError> {
        Ok(self.client.searching(&term).await)
    }

    /// The detail of a title (`art` = `movie` or `tv`); `None` when the call failed.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn detail(&self, art: String, id: i64) -> Result<Option<SeerrDetail>, CoreError> {
        Ok(self.client.detail(&art, id).await)
    }

    /// Requests a title (`seasons` only for a series).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn ask_for(
        &self,
        art: String,
        id: i64,
        seasons: Option<Vec<i64>>,
    ) -> Result<(), CoreError> {
        self.client
            .ask_for(&art, id, seasons.as_deref())
            .await
            .map_err(|e| readable(&e))
    }

    /// The titles of a person (TMDB id) that Seerr knows.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn filmography(&self, person_tmdb: i64) -> Result<Vec<SeerrHit>, CoreError> {
        Ok(self.client.filmography(person_tmdb).await)
    }

    /// Whether the stored session still works.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn applies(&self) -> Result<SeerrSessionState, CoreError> {
        Ok(self.client.applies().await)
    }

    /// [`Self::applies`] with whose account the session is, from the same answer (`swiftly_seerr::session_owner`). `media_user`:
    /// the id of the Jellyfin account on this device.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn applies_for(&self, media_user: String) -> Result<SeerrSessionAnswer, CoreError> {
        let answer = self.client.applies_for(&media_user).await;
        Ok(SeerrSessionAnswer {
            state: answer.state,
            owner: answer.owner,
        })
    }

    /// Forgets the platform cookies of this address (sign-out).
    pub fn forget_cookies(&self) {
        self.client.forget_cookies();
    }
}

/// Registers the user's own headers for a server address (an empty list removes them). The
/// core's HTTP path sends them with every request to that origin and path.
#[uniffi::export]
pub fn set_own_headers(server_url: String, headers: Vec<OwnHeader>) {
    if let Ok(base) = Url::parse(&server_url) {
        OwnHeaders::set_down(&headers, &base);
    }
}

/// The headers registered for exactly this server address.
#[uniffi::export]
pub fn own_headers_of(server_url: String) -> Vec<OwnHeader> {
    Url::parse(&server_url)
        .map(|u| OwnHeaders::registered(&u))
        .unwrap_or_default()
}

/// The headers cleaned like the Swift `OwnHeaders.cleaned`: locked names and bad names removed.
#[uniffi::export]
pub fn own_headers_cleaned(headers: Vec<OwnHeader>) -> Vec<OwnHeader> {
    OwnHeaders::cleaned(&headers)
}

/// Whether a header name is allowed as an own header.
#[uniffi::export]
pub fn own_header_name_suits(name: String) -> bool {
    OwnHeaders::name_suits(&name) && !OwnHeaders::is_locked(&name)
}

#[cfg(test)]
mod language_tests {
    use super::readable_in;
    use crate::error::CoreError;
    use swiftly_l10n::Locale;
    use swiftly_net::ErrorKind;

    fn text(locale: &Locale) -> String {
        match readable_in(locale, &ErrorKind::NotAuthenticated) {
            CoreError::Failed { message } => message,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn the_error_follows_the_device_language() {
        assert_eq!(text(&Locale::for_device(Some("en-US"))), "Not signed in.");
        assert_eq!(
            text(&Locale::for_device(Some("de-DE"))),
            "Nicht angemeldet."
        );
        // A language with no catalogue falls back to English, not German.
        assert_eq!(text(&Locale::for_device(None)), "Not signed in.");
    }

    /// The Seerr client's own sentences are catalogue keys (it recognises a refusal by them); what a server wrote
    /// itself stays as it is.
    #[test]
    fn the_seerr_clients_own_sentences_are_translated() {
        let said = |tag: &str, t: &str| {
            let e = ErrorKind::Transport(swiftly_net::TransportReason::Other(t.into()));
            match readable_in(&Locale::for_device(Some(tag)), &e) {
                CoreError::Failed { message } => message,
                other => panic!("unexpected {other:?}"),
            }
        };
        assert_eq!(
            said("en-US", "Name oder Passwort stimmen nicht."),
            "Name or password is wrong."
        );
        assert_ne!(
            said("en-US", "Seerr hat keine Sitzung mitgegeben."),
            "Seerr hat keine Sitzung mitgegeben."
        );
        assert_eq!(
            said("de-DE", "Name oder Passwort stimmen nicht."),
            "Name oder Passwort stimmen nicht."
        );
        assert_eq!(
            said("en-US", "Quota reached, 3 days"),
            "Quota reached, 3 days"
        );
    }
}
