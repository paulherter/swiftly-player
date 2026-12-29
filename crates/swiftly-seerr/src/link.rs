//! How the Seerr settings page links up: the mode (automatic or manual), the one state machine
//! [`SeerrLink`] behind the page's status row, and the search for the Seerr that belongs to a media server.
//!
//! * [`SeerrMode::Auto`] (the default): Swiftly finds Seerr by itself ([`candidates`] + [`detect`]: the
//!   address is derived from the media server's) and signs in with the media server account
//!   (`POST auth/jellyfin`, the password remembered at the media server sign-in). No input. When the media server
//!   is on https, only https addresses are looked at and signed in to ([`may_sign_in_by_itself`]).
//! * Next to a Swiftly Engine nothing is looked for: it answers requests itself ([`config_at_engine`]). Another Seerr counts
//!   there only when a person typed its address.
//! * [`SeerrMode::Manual`]: the user types the address and the login.
//! * Every move of the status is in [`SeerrLink::transition`]; the words (`Sucht Seerr…`, `Angemeldet als X`) are
//!   the core's (`swiftly-vm`). The password never enters this module.
//!
//! UI per state: `Detecting` = loading line, `SignedIn` = the user's name, `Failed` = "Nicht angemeldet" with the
//! reason below, `Unreachable` = "Server nicht erreichbar" with a retry, `Manual` = "Nicht angemeldet" and the form.

use std::time::Duration;

use swiftly_jellyfin::OwnHeader;
use swiftly_net::{HttpRequest, HttpTransport, Method, Url};

use crate::setup::{SeerrServerConfig, SignInCause};

/// Who finds Seerr and signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeerrMode {
    /// Swiftly finds Seerr and signs in with the media server account. The default.
    #[default]
    Auto,
    /// The user types the address and the login.
    Manual,
}

impl SeerrMode {
    /// The stored value of the setting `seerrModus`; anything unknown (or nothing) is the default, automatic.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("manual") => Self::Manual,
            _ => Self::Auto,
        }
    }

    /// The value to store.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
        }
    }
}

/// Why the automatic way did not end in a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkReason {
    /// No Seerr answered at any address derived from the media server.
    NotFound,
    /// Seerr is there, but no password of the media server account is stored (Quick Connect, or never typed).
    NoPassword,
    /// Seerr said no.
    Refused(SignInCause),
    /// The user pressed "Verbindung trennen".
    Disconnected,
}

/// The status of the link, one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeerrLink {
    /// Looking for Seerr and signing in, or checking the stored session.
    Detecting,
    /// Signed in as this Seerr user.
    SignedIn {
        /// The name Seerr shows for the account.
        user: String,
    },
    /// Automatic mode ended without a session.
    Failed(LinkReason),
    /// The address is known but Seerr does not answer.
    Unreachable,
    /// Manual mode, not signed in.
    Manual,
}

/// What can happen to a [`SeerrLink`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    /// The page opens (or the mode changes, or "Erneut versuchen"): a new run in this mode.
    Begin(SeerrMode),
    /// A session works.
    Signed {
        /// The Seerr user's name.
        user: String,
    },
    /// The run ended without a session.
    Failed(LinkReason),
    /// Seerr does not answer.
    Unreachable,
    /// "Verbindung trennen" (in this mode).
    Disconnect(SeerrMode),
}

/// An event that does not fit the state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRefused;

impl LinkEvent {
    /// The event a failed sign-in is: an unanswered Seerr is "unreachable", everything else a reason.
    pub fn of_cause(cause: SignInCause) -> Self {
        match cause {
            SignInCause::Unreachable | SignInCause::Certificate => Self::Unreachable,
            other => Self::Failed(LinkReason::Refused(other)),
        }
    }
}

impl SeerrLink {
    /// Before anything ran.
    pub fn new() -> Self {
        Self::Manual
    }

    /// The only place the status changes.
    ///
    /// # Errors
    /// [`LinkRefused`] for an event the state cannot take; the state stays with the caller's copy.
    pub fn transition(self, event: LinkEvent) -> Result<Self, LinkRefused> {
        use LinkEvent as E;
        use SeerrLink as S;
        Ok(match (self, event) {
            (_, E::Begin(SeerrMode::Auto)) => S::Detecting,
            (_, E::Begin(SeerrMode::Manual)) => S::Manual,
            (_, E::Signed { user }) => S::SignedIn { user },
            (
                S::Detecting | S::Manual | S::Failed(_) | S::Unreachable | S::SignedIn { .. },
                E::Failed(r),
            ) => S::Failed(r),
            (
                S::Detecting | S::Manual | S::Failed(_) | S::Unreachable | S::SignedIn { .. },
                E::Unreachable,
            ) => S::Unreachable,
            (S::SignedIn { .. }, E::Disconnect(SeerrMode::Auto)) => {
                S::Failed(LinkReason::Disconnected)
            }
            (S::SignedIn { .. }, E::Disconnect(SeerrMode::Manual)) => S::Manual,
            _ => return Err(LinkRefused),
        })
    }
}

impl Default for SeerrLink {
    fn default() -> Self {
        Self::new()
    }
}

/// The addresses a Seerr of this media server may have, most likely first: Seerr's own port next to the media
/// server (`:5055`), the sibling host name (`jellyfin.x` -> `seerr.x`) and last the media server's own address
/// (a reverse proxy, or the Engine, serves both). At most five; none for an address that is no URL. All have the
/// media server's scheme: the account's password goes there without a question, so https never becomes http.
pub fn candidates(media_address: &str) -> Vec<String> {
    let Ok(url) = Url::parse(media_address.trim()) else {
        return Vec::new();
    };
    let (scheme, Some(host)) = (url.scheme().to_string(), url.host_str().map(str::to_string))
    else {
        return Vec::new();
    };
    if scheme != "http" && scheme != "https" {
        return Vec::new();
    }
    let host_part = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let origin = match url.port() {
        Some(p) => format!("{scheme}://{host_part}:{p}"),
        None => format!("{scheme}://{host_part}"),
    };
    let mut out = vec![format!("{scheme}://{host_part}:5055")];
    let first_label = host.split('.').next().unwrap_or("");
    if host.matches('.').count() >= 2 && !host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        let rest = &host[first_label.len()..];
        let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
        for name in ["seerr", "jellyseerr", "requests"] {
            if first_label != name {
                out.push(format!("{scheme}://{name}{rest}{port}"));
            }
        }
    }
    out.push(origin);
    out.dedup();
    out.truncate(5);
    out
}

/// Whether `address` is a URL of this scheme.
pub fn has_scheme(address: &str, scheme: &str) -> bool {
    Url::parse(address.trim()).is_ok_and(|u| u.scheme() == scheme)
}

/// The same Seerr address, ignoring a trailing slash and the case.
pub fn same_address(a: &str, b: &str) -> bool {
    a.trim()
        .trim_end_matches('/')
        .eq_ignore_ascii_case(b.trim().trim_end_matches('/'))
}

/// Whether the account's stored password (or Plex token) may go to the Seerr at `address` without the person doing
/// anything: always over https; over http only when the media server itself is on http, or when a person typed
/// exactly this address (`config`). An unknown media server address counts as https. Every way that signs in by
/// itself asks here; hosts that cannot (Swift, Kotlin) have the same rule next to their password source.
pub fn may_sign_in_by_itself(
    media_address: Option<&str>,
    config: Option<&SeerrServerConfig>,
    address: &str,
) -> bool {
    has_scheme(address, "https")
        || media_address.is_some_and(|m| has_scheme(m, "http"))
        || config.is_some_and(|c| c.is_typed() && same_address(&c.address, address))
}

/// The per-server configuration next to a Swiftly Engine at `engine`, in the automatic mode: the Engine answers requests
/// itself, so an address the search stored becomes the Engine's own. One a person typed stays, and so does one without an
/// origin: it is asked first, like everywhere else.
pub fn config_at_engine(
    engine: &str,
    config: Option<SeerrServerConfig>,
) -> Option<SeerrServerConfig> {
    match config {
        Some(c) if c.is_found() && !same_address(&c.address, engine) => {
            SeerrServerConfig::found(engine)
        }
        other => other,
    }
}

/// [`may_sign_in_by_itself`] next to a Swiftly Engine at `engine`: to the Engine itself, or to exactly the address a person
/// typed. Nowhere else.
pub fn may_sign_in_at_engine(
    engine: &str,
    config: Option<&SeerrServerConfig>,
    address: &str,
) -> bool {
    same_address(engine, address)
        || config.is_some_and(|c| c.is_typed() && same_address(&c.address, address))
}

/// Whether the stored session at `session_address` belongs to a Seerr the search found next to a Swiftly Engine at `engine`:
/// the Engine answers requests itself, so the session gives way ([`crate::https_move::move_to_engine`]). `config` may name the
/// Engine already (another device was first). One a person typed and one without an origin are not.
pub fn is_found_next_to_engine(
    engine: &str,
    config: Option<&SeerrServerConfig>,
    session_address: &str,
) -> bool {
    !same_address(engine, session_address) && config.is_some_and(SeerrServerConfig::is_found)
}

/// Whether the stored session at `session_address` is left over from a search that still accepted http: next to a media
/// server on https, for the http address that search stored (`config`, source "found"). The address is synced: when another
/// device has found Seerr on https already, `config` is the https one and the session here is still the old one. Such a
/// session moves to https or is dropped ([`crate::https_move`]). One a person typed, one without an origin and one next to a media server of unknown address are not.
pub fn is_leftover_of_search(
    media_address: Option<&str>,
    config: Option<&SeerrServerConfig>,
    session_address: &str,
) -> bool {
    media_address.is_some_and(|m| has_scheme(m, "https"))
        && has_scheme(session_address, "http")
        && config.is_some_and(|c| {
            c.is_found()
                && (same_address(&c.address, session_address) || has_scheme(&c.address, "https"))
        })
}

/// Whether Seerr answers at `address`: `GET api/v1/status` with a JSON body that names a version. An https address
/// whose answer came from http (a redirect) is none.
pub async fn is_seerr<T: HttpTransport>(transport: &T, address: &str) -> bool {
    asks_seerr(transport, address, &[], None).await
}

/// [`is_seerr`] with the person's own headers for this address: without them a gateway in front refuses.
pub async fn is_seerr_behind<T: HttpTransport>(
    transport: &T,
    address: &str,
    headers: &[OwnHeader],
) -> bool {
    asks_seerr(transport, address, headers, None).await
}

/// [`is_seerr`] with a time limit of its own.
pub(crate) async fn is_seerr_within<T: HttpTransport>(
    transport: &T,
    address: &str,
    limit: Option<Duration>,
) -> bool {
    asks_seerr(transport, address, &[], limit).await
}

async fn asks_seerr<T: HttpTransport>(
    transport: &T,
    address: &str,
    headers: &[OwnHeader],
    limit: Option<Duration>,
) -> bool {
    let Ok(url) = Url::parse(&format!("{}/api/v1/status", address.trim_end_matches('/'))) else {
        return false;
    };
    let mut request = HttpRequest::new(Method::Get, url);
    request.timeout = limit;
    for header in headers {
        request.set_header(&header.name, &header.value);
    }
    match transport.send(request).await {
        Ok(a)
            if has_scheme(address, "https")
                && a.url.as_ref().is_some_and(|u| u.scheme() != "https") =>
        {
            false
        }
        Ok(a) if a.status == 200 => a
            .text_prefix(4096)
            .is_some_and(|t| t.contains("\"version\"")),
        _ => false,
    }
}

/// Whether a Swiftly Engine answers at `address` (`GET swiftly/v1/system`). For an account stored before the Engine was told
/// apart: its kind does not say so.
async fn is_engine<T: HttpTransport>(transport: &T, address: &str) -> bool {
    let url = format!("{}/swiftly/v1/system", address.trim().trim_end_matches('/'));
    let Ok(url) = Url::parse(&url) else {
        return false;
    };
    let mut request = HttpRequest::new(Method::Get, url);
    request.timeout = Some(swiftly_jellyfin::ENGINE_PROBE_DEADLINE);
    match transport.send(request).await {
        Ok(a) if a.status == 200 && !a.elsewhere => {
            serde_json::from_slice::<swiftly_jellyfin::EngineSystem>(&a.body)
                .is_ok_and(|system| system.is_engine())
        }
        _ => false,
    }
}

/// The first address of [`candidates`] where Seerr answers. A Swiftly Engine at the media server's address is the answer
/// itself; nothing else is asked then.
pub async fn detect<T: HttpTransport>(transport: &T, media_address: &str) -> Option<String> {
    if is_engine(transport, media_address).await {
        return Some(media_address.trim().trim_end_matches('/').to_owned());
    }
    for address in candidates(media_address) {
        if is_seerr(transport, &address).await {
            return Some(address);
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use LinkEvent as E;
    use SeerrLink as S;

    fn signed() -> S {
        S::SignedIn {
            user: "Lena".into(),
        }
    }

    #[test]
    fn the_default_mode_is_automatic() {
        assert_eq!(SeerrMode::from_setting(None), SeerrMode::Auto);
        assert_eq!(SeerrMode::from_setting(Some("kaputt")), SeerrMode::Auto);
        assert_eq!(SeerrMode::from_setting(Some("manual")), SeerrMode::Manual);
        assert_eq!(
            SeerrMode::from_setting(Some(SeerrMode::Manual.setting())),
            SeerrMode::Manual
        );
    }

    #[test]
    fn a_run_goes_from_detecting_to_one_end() {
        let s = S::Manual.transition(E::Begin(SeerrMode::Auto)).unwrap();
        assert_eq!(s, S::Detecting);
        assert_eq!(
            s.clone().transition(E::Signed {
                user: "Lena".into()
            }),
            Ok(signed())
        );
        assert_eq!(
            s.clone().transition(E::Failed(LinkReason::NotFound)),
            Ok(S::Failed(LinkReason::NotFound))
        );
        assert_eq!(s.transition(E::Unreachable), Ok(S::Unreachable));
    }

    #[test]
    fn manual_mode_starts_not_signed_in_and_can_sign_in() {
        let s = signed().transition(E::Begin(SeerrMode::Manual)).unwrap();
        assert_eq!(s, S::Manual);
        assert_eq!(
            s.transition(E::Signed {
                user: "Lena".into()
            }),
            Ok(signed())
        );
    }

    #[test]
    fn disconnect_follows_the_mode_and_only_from_signed_in() {
        assert_eq!(
            signed().transition(E::Disconnect(SeerrMode::Auto)),
            Ok(S::Failed(LinkReason::Disconnected))
        );
        assert_eq!(
            signed().transition(E::Disconnect(SeerrMode::Manual)),
            Ok(S::Manual)
        );
        assert_eq!(
            S::Detecting.transition(E::Disconnect(SeerrMode::Auto)),
            Err(LinkRefused)
        );
        assert_eq!(
            S::Manual.transition(E::Disconnect(SeerrMode::Manual)),
            Err(LinkRefused)
        );
    }

    #[test]
    fn a_lost_session_ends_in_failed_or_unreachable() {
        assert_eq!(
            signed().transition(E::Failed(LinkReason::Refused(SignInCause::SessionLost))),
            Ok(S::Failed(LinkReason::Refused(SignInCause::SessionLost)))
        );
        assert_eq!(signed().transition(E::Unreachable), Ok(S::Unreachable));
    }

    #[test]
    fn an_unanswered_seerr_is_unreachable_other_causes_are_reasons() {
        assert_eq!(E::of_cause(SignInCause::Unreachable), E::Unreachable);
        assert_eq!(
            E::of_cause(SignInCause::NotViaMediaServer),
            E::Failed(LinkReason::Refused(SignInCause::NotViaMediaServer))
        );
    }

    #[test]
    fn candidates_start_next_to_the_media_server_and_end_at_its_own_address() {
        assert_eq!(
            candidates("http://192.168.1.5:8096"),
            vec!["http://192.168.1.5:5055", "http://192.168.1.5:8096"]
        );
        assert_eq!(
            candidates("https://jellyfin.example.de"),
            vec![
                "https://jellyfin.example.de:5055",
                "https://seerr.example.de",
                "https://jellyseerr.example.de",
                "https://requests.example.de",
                "https://jellyfin.example.de",
            ]
        );
        assert!(candidates("kein url").is_empty());
    }

    #[test]
    fn a_media_server_behind_a_proxy_has_its_seerr_on_the_sibling_host_name() {
        let c = candidates("https://tv.example.de");
        assert!(c.contains(&"https://seerr.example.de".to_string()), "{c:?}");
        assert_eq!(
            c.first().map(String::as_str),
            Some("https://tv.example.de:5055")
        );
    }

    #[test]
    fn a_password_goes_by_itself_to_https_or_where_http_was_chosen() {
        let http = "http://tv.example.de:5055";
        let typed = SeerrServerConfig::typed(http, &[]);
        let found = SeerrServerConfig::found(http);
        let unknown = SeerrServerConfig {
            source: None,
            ..typed.clone().unwrap()
        };
        let secure = Some("https://tv.example.de");
        let may = |media, config: Option<&SeerrServerConfig>, address| {
            may_sign_in_by_itself(media, config, address)
        };
        assert!(may(secure, None, "https://seerr.example.de"));
        assert!(may(None, None, "HTTPS://seerr.example.de"));
        assert!(may(Some("http://192.168.1.5:8096"), None, http));
        assert!(may(secure, typed.as_ref(), "http://tv.example.de:5055/"));
        assert!(!may(secure, None, http));
        assert!(!may(secure, found.as_ref(), http));
        assert!(!may(secure, Some(&unknown), http));
        assert!(!may(secure, typed.as_ref(), "http://other.example.de"));
        assert!(!may(None, found.as_ref(), http));
        // Without a scheme the client would try both.
        assert!(!may(secure, None, "tv.example.de:5055"));
    }

    #[test]
    fn next_to_an_engine_only_a_typed_address_counts() {
        let engine = "https://tv.example.de";
        let beside = "https://tv.example.de:5055";
        let typed = SeerrServerConfig::typed(beside, &[]);
        let found = SeerrServerConfig::found(beside);
        let unknown = typed
            .clone()
            .map(|c| SeerrServerConfig { source: None, ..c });
        let own = SeerrServerConfig::found(engine);

        assert_eq!(config_at_engine(engine, found.clone()), own);
        for stays in [None, typed.clone(), unknown.clone(), own.clone()] {
            assert_eq!(config_at_engine(engine, stays.clone()), stays);
        }

        let may = |config: Option<&SeerrServerConfig>, address| {
            may_sign_in_at_engine(engine, config, address)
        };
        assert!(may(None, "https://tv.example.de/"));
        assert!(may(typed.as_ref(), beside));
        assert!(!may(None, beside));
        assert!(!may(found.as_ref(), beside));
        assert!(!may(unknown.as_ref(), beside));
        assert!(!may(typed.as_ref(), "https://other.example.de"));

        let gives_way = |config: Option<&SeerrServerConfig>, address| {
            is_found_next_to_engine(engine, config, address)
        };
        assert!(gives_way(found.as_ref(), beside));
        // Another device was first, and the sync brought its address.
        assert!(gives_way(own.as_ref(), beside));
        assert!(!gives_way(own.as_ref(), "https://tv.example.de/"));
        assert!(!gives_way(typed.as_ref(), beside));
        assert!(!gives_way(unknown.as_ref(), beside));
        assert!(!gives_way(None, beside));
    }

    #[test]
    fn an_engine_is_the_answer_itself() {
        use futures_executor::block_on;
        use swiftly_net::MockTransport;
        let engine = MockTransport::new()
            .route("/swiftly/v1/system", 200, r#"{"product":"swiftly-engine"}"#)
            .route("api/v1/status", 200, r#"{"version":"2.0.0"}"#);
        assert_eq!(
            block_on(detect(&engine, "http://192.168.1.5:8096/")).as_deref(),
            Some("http://192.168.1.5:8096")
        );
        assert_eq!(engine.requests().len(), 1);
        // Another product under that path is none.
        let other = MockTransport::new()
            .route("/swiftly/v1/system", 200, r#"{"product":"other"}"#)
            .route("api/v1/status", 200, r#"{"version":"2.0.0"}"#);
        assert_eq!(
            block_on(detect(&other, "http://192.168.1.5:8096")).as_deref(),
            Some("http://192.168.1.5:5055")
        );
    }

    #[test]
    fn detect_takes_the_first_address_that_is_seerr() {
        use futures_executor::block_on;
        use swiftly_net::MockTransport;
        let t = MockTransport::new().route("api/v1/status", 200, r#"{"version":"2.0.0"}"#);
        assert_eq!(
            block_on(detect(&t, "http://192.168.1.5:8096")).as_deref(),
            Some("http://192.168.1.5:5055")
        );
        let none = MockTransport::new().route("api/v1/status", 200, r#"{"foo":1}"#);
        assert_eq!(block_on(detect(&none, "http://192.168.1.5:8096")), None);
        let down = MockTransport::new().route("api/v1/status", 503, "");
        assert_eq!(block_on(detect(&down, "http://192.168.1.5:8096")), None);
    }
}
