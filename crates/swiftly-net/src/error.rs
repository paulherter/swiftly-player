//! Error cases of the Swift client (`JellyfinError`, JellyfinClient.swift:24-76) without user text.
//!
//! Wording lives in another crate. `ErrorKind` only says what happened; the
//! four [`ErrorTopic`]s sort it for the callers that react differently to a
//! network, an auth, a server or a decode problem.

/// Codes of `NSURLErrorDomain`. The Swift code keeps them in `JellyfinError.network(code:)`
/// and the UI wording and the address fallback rule key on them, so the Rust
/// error carries the same numbers.
pub mod url_error {
    /// `.cancelled`
    pub const CANCELLED: i32 = -999;
    /// `.timedOut`
    pub const TIMED_OUT: i32 = -1001;
    /// `.cannotFindHost`
    pub const CANNOT_FIND_HOST: i32 = -1003;
    /// `.cannotConnectToHost`
    pub const CANNOT_CONNECT_TO_HOST: i32 = -1004;
    /// `.networkConnectionLost`
    pub const NETWORK_CONNECTION_LOST: i32 = -1005;
    /// `.dnsLookupFailed`
    pub const DNS_LOOKUP_FAILED: i32 = -1006;
    /// `.httpTooManyRedirects`
    pub const TOO_MANY_REDIRECTS: i32 = -1007;
    /// `.notConnectedToInternet`
    pub const NOT_CONNECTED_TO_INTERNET: i32 = -1009;
    /// `.cannotParseResponse`
    pub const CANNOT_PARSE_RESPONSE: i32 = -1017;
    /// `.secureConnectionFailed`
    pub const SECURE_CONNECTION_FAILED: i32 = -1200;
    /// `.serverCertificateHasBadDate`
    pub const CERTIFICATE_BAD_DATE: i32 = -1201;
    /// `.serverCertificateUntrusted`
    pub const CERTIFICATE_UNTRUSTED: i32 = -1202;
    /// `.serverCertificateHasUnknownRoot`
    pub const CERTIFICATE_UNKNOWN_ROOT: i32 = -1203;
    /// `.serverCertificateNotYetValid`
    pub const CERTIFICATE_NOT_YET_VALID: i32 = -1204;
    /// `.clientCertificateRejected`
    pub const CLIENT_CERTIFICATE_REJECTED: i32 = -1205;
    /// `.clientCertificateRequired`
    pub const CLIENT_CERTIFICATE_REQUIRED: i32 = -1206;
    /// Not an `NSURLErrorDomain` code: the https attempt reached a port whose peer does not speak
    /// TLS at all (plain http). Same meaning as a refused connection for the scheme fallback: nothing
    /// answers https there. Only [`ErrorKind::from_tls_failure`](super::ErrorKind::from_tls_failure) makes it.
    pub const NO_TLS_LISTENER: i32 = -2200;
}

/// `errSSL…` codes (Security framework) that say "the peer did not speak TLS": `errSSLProtocol`,
/// `errSSLClosedAbort`, `errSSLClosedNoNotify`, `errSSLRecordOverflow`. The Apple shell appends
/// the underlying code to the text as `(errSSL -9800)`, see [`peer_is_not_tls`].
pub const NOT_TLS_ERRSSL_CODES: [i32; 4] = [-9800, -9806, -9816, -9847];

/// What made the server's certificate fail (JellyfinClient.swift:11-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CertificateReason {
    /// Self-signed, or the issuer is unknown.
    NotTrusted,
    /// The validity period is over.
    Expired,
    /// The validity period has not started yet.
    AppliesNotYet,
    /// Valid, but issued for a different name.
    OtherAddress,
    /// TLS failed and the reason is not available.
    Otherwise,
}

/// Why a request failed without a status, where the Swift code had its own sentence
/// (`JellyfinError.transport(String)`). The sentence is the other crate's job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportReason {
    /// "Keine HTTP-Antwort." (JellyfinClient.swift:239, 279)
    NoHttpResponse,
    /// A gateway answered with a login page instead of JSON
    /// (`OwnHeaders.loginPageText`, OwnHeaders.swift).
    LoginPage,
    /// The server turned Quick Connect off, 503 (Login.swift:84).
    QuickConnectDisabled,
    /// The server refused the metadata refresh (JellyfinClient.swift:964).
    RefreshRejected,
    /// The other device did not react (JellyfinClient.swift:1166).
    RemoteDeviceSilent,
    /// Anything else; a developer-readable description.
    Other(String),
}

/// The groups a failure belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorTopic {
    /// The request did not get through (connection, TLS, address).
    Network,
    /// The sign-in was refused.
    Auth,
    /// The sign-in is fine, the server does not allow this (403): a child outside its hours, a missing right.
    Forbidden,
    /// The server answered, but not with success.
    Server,
    /// The answer could not be read.
    Decode,
}

/// Everything that can go wrong in a client call (Swift `JellyfinError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// The server address cannot be turned into a request address.
    InvalidServerUrl,
    /// A call that needs a session was made without one.
    NotAuthenticated,
    /// Name and password are right, the server wants another confirmation
    /// (401 with an `AccessToken` in the body).
    TwoFactor,
    /// A status outside 2xx; `body` is the first bytes of the answer as text.
    Http {
        /// Status code.
        status: u16,
        /// First bytes of the body, if readable UTF-8.
        body: Option<String>,
    },
    /// The answer could not be decoded; the decoder's text, for the log only.
    Decoding(String),
    /// The request did not get through: the `NSURLErrorDomain` code, see [`url_error`].
    Network {
        /// URL error code.
        code: i32,
    },
    /// The server's certificate was the cause.
    Certificate(CertificateReason),
    /// A failure with its own case instead of a code.
    Transport(TransportReason),
    /// The server names no playable version.
    NoPlayableSource,
    /// The server names no version and says why (`ErrorCode` in `PlaybackInfo`).
    PlaybackRejected(String),
    /// The Quick Connect code ran out (`QuickConnectExpired`, Login.swift).
    QuickConnectExpired,
    /// The caller gave up (`CancellationError`).
    Cancelled,
}

impl ErrorKind {
    /// The group this failure belongs to.
    pub fn topic(&self) -> ErrorTopic {
        match self {
            Self::InvalidServerUrl
            | Self::Network { .. }
            | Self::Certificate(_)
            | Self::Cancelled => ErrorTopic::Network,
            Self::Transport(TransportReason::LoginPage) => ErrorTopic::Auth,
            Self::Transport(_) => ErrorTopic::Network,
            Self::NotAuthenticated | Self::TwoFactor => ErrorTopic::Auth,
            Self::Http { status: 401, .. } => ErrorTopic::Auth,
            Self::Http { status: 403, .. } => ErrorTopic::Forbidden,
            Self::Http { .. }
            | Self::NoPlayableSource
            | Self::PlaybackRejected(_)
            | Self::QuickConnectExpired => ErrorTopic::Server,
            Self::Decoding(_) => ErrorTopic::Decode,
        }
    }

    /// The URL error code if the request did not get through (`urlErrorCode`,
    /// JellyfinClient.swift:70). For a certificate failure there is none.
    pub fn url_error_code(&self) -> Option<i32> {
        match self {
            Self::Network { code } => Some(*code),
            _ => None,
        }
    }

    /// Classifies a failed sign-in (JellyfinClient.swift:1547): 401 **with** a token in
    /// the body means the password was right and a two-factor plugin wants
    /// confirmation. Everything else stays an [`ErrorKind::Http`].
    pub fn login_error(status: u16, body: Option<String>) -> Self {
        if status == 401
            && body
                .as_deref()
                .is_some_and(|b| b.contains("\"AccessToken\""))
        {
            return Self::TwoFactor;
        }
        Self::Http { status, body }
    }

    /// Does a second try on the other scheme (http/https) make sense after this failure?
    /// This is the ONE place that decides; every sign-in path (Apple/Android `LegacyLogin`,
    /// desktop `Backend::connect`, `LoginVm`, Emby) asks it.
    ///
    /// Only when nothing listens at that scheme and port (the connection was refused). Never
    /// after a certificate or TLS failure: that would send the sign-in over plain http to a
    /// server (or an attacker) that just failed to prove who it is. A timeout, a missing
    /// name, a lost network, a cancel or any answer from the server does not pay off either.
    pub fn fallback_pays_off(&self) -> bool {
        matches!(
            self,
            Self::Network { code }
                if *code == url_error::CANNOT_CONNECT_TO_HOST || *code == url_error::NO_TLS_LISTENER
        )
    }

    /// The ONE place that sorts a failed TLS handshake from any transport (rustls, URLSession,
    /// Android `SSLException`): the peer is not speaking TLS at all (a plain-http port answered or
    /// hung up on the ClientHello) is "no TLS listener", [`url_error::NO_TLS_LISTENER`]; everything
    /// else stays a certificate failure with its reason. A real certificate problem (untrusted,
    /// expired, wrong name) is never turned into a listener problem.
    pub fn from_tls_failure(code: i32, text: &str) -> Self {
        if peer_is_not_tls(code, text) {
            return Self::Network {
                code: url_error::NO_TLS_LISTENER,
            };
        }
        Self::Certificate(certificate_reason(code, text).unwrap_or(CertificateReason::Otherwise))
    }
}

/// Is this TLS failure "the peer is not speaking TLS" (see [`ErrorKind::from_tls_failure`])?
///
/// A named certificate cause (code -1201..-1204 or one of the certificate words) always wins. Then
/// the text decides: rustls ("received corrupt message of type InvalidContentType", handshake EOF),
/// OpenSSL/BoringSSL/Conscrypt ("wrong version number", "packet length too long", "http request"),
/// the JDK ("Unable to parse TLS packet header", "Connection closed by peer"), and Apple's
/// `(errSSL -9800)` marker. A TLS alert from a real TLS server ("received fatal alert") is not it.
pub fn peer_is_not_tls(code: i32, text: &str) -> bool {
    if matches!(
        code,
        url_error::CERTIFICATE_BAD_DATE
            | url_error::CERTIFICATE_UNTRUSTED
            | url_error::CERTIFICATE_UNKNOWN_ROOT
            | url_error::CERTIFICATE_NOT_YET_VALID
            | url_error::CLIENT_CERTIFICATE_REJECTED
            | url_error::CLIENT_CERTIFICATE_REQUIRED
    ) {
        return false;
    }
    let k = text.to_lowercase();
    let names_certificate = [
        "invalid peer certificate",
        "certificate verif",
        "invalid certificate",
        "certificate has expired",
        "not yet valid",
        "unknownissuer",
        "unknown issuer",
        "self signed",
        "self-signed",
        "trust anchor",
        "notvalidforname",
        "subject name",
        "hostname",
        "certpathvalidator",
        "certificateexpired",
        "received fatal alert",
    ]
    .iter()
    .any(|w| k.contains(w));
    if names_certificate {
        return false;
    }
    if NOT_TLS_ERRSSL_CODES
        .iter()
        .any(|c| k.contains(&format!("errssl {c}")))
    {
        return true;
    }
    [
        "invalidcontenttype",
        "received corrupt message",
        "wrong version number",
        "wrong_version_number",
        "packet length too long",
        "packet_length_too_long",
        "http request",
        "http_request",
        "unable to parse tls packet header",
        "connection closed by peer",
        // Conscrypt (Android) when a plain-http port hangs up on the ClientHello: "SSLHandshakeException: connection closed".
        "connection closed",
        "close_notify",
        "handshake eof",
        "eof during handshake",
        "unexpected eof",
        "unexpected end of stream",
        "record overflow",
        "rx_record_too_long",
        "record too long",
        "first record does not look like a tls handshake",
    ]
    .iter()
    .any(|w| k.contains(w))
}

/// Sorts a TLS failure (`certificateReason(code:text:)`, ErrorText.swift).
///
/// First by code. For anything else the text decides, but only when it is about TLS at
/// all, so no error sticks to a word like "expired". The more specific words come first
/// ("certificate has expired" also contains "certificate").
pub fn certificate_reason(code: i32, text: &str) -> Option<CertificateReason> {
    match code {
        url_error::CERTIFICATE_BAD_DATE => return Some(CertificateReason::Expired),
        url_error::CERTIFICATE_NOT_YET_VALID => return Some(CertificateReason::AppliesNotYet),
        url_error::CERTIFICATE_UNTRUSTED | url_error::CERTIFICATE_UNKNOWN_ROOT => {
            return Some(CertificateReason::NotTrusted);
        }
        url_error::SECURE_CONNECTION_FAILED
        | url_error::CLIENT_CERTIFICATE_REJECTED
        | url_error::CLIENT_CERTIFICATE_REQUIRED => return Some(CertificateReason::Otherwise),
        _ => {}
    }
    let k = text.to_lowercase();
    if !(k.contains("ssl") || k.contains("tls") || k.contains("certificate")) {
        return None;
    }
    let has = |w: &str| k.contains(w);
    Some(if has("not yet valid") || has("notvalidyet") {
        CertificateReason::AppliesNotYet
    } else if has("expired") {
        CertificateReason::Expired
    } else if has("subject name") || has("hostname") || has("notvalidforname") {
        CertificateReason::OtherAddress
    } else if has("self signed")
        || has("self-signed")
        || has("unable to get local issuer")
        || has("unable to get issuer")
        || has("verify failed")
        || has("not trusted")
        || has("unknownissuer")
        || has("unknown issuer")
    {
        CertificateReason::NotTrusted
    } else {
        CertificateReason::Otherwise
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ErrorKindTests.swift: network codes stay codes, certificate reasons are sorted.
    #[test]
    fn codes_stay_codes() {
        for code in [-1001, -1003, -1004, -1005, -1009] {
            let e = ErrorKind::Network { code };
            assert_eq!(e.url_error_code(), Some(code));
            assert_eq!(e.topic(), ErrorTopic::Network);
        }
        assert_eq!(
            ErrorKind::Certificate(CertificateReason::Expired).url_error_code(),
            None
        );
    }

    #[test]
    fn certificate_codes_and_text() {
        assert_eq!(
            certificate_reason(-1201, ""),
            Some(CertificateReason::Expired)
        );
        assert_eq!(
            certificate_reason(-1204, ""),
            Some(CertificateReason::AppliesNotYet)
        );
        assert_eq!(
            certificate_reason(-1202, ""),
            Some(CertificateReason::NotTrusted)
        );
        assert_eq!(
            certificate_reason(-1203, ""),
            Some(CertificateReason::NotTrusted)
        );
        assert_eq!(
            certificate_reason(-1200, ""),
            Some(CertificateReason::Otherwise)
        );
        assert_eq!(
            certificate_reason(-1, "SSL certificate problem: self signed certificate"),
            Some(CertificateReason::NotTrusted)
        );
        assert_eq!(
            certificate_reason(-1, "SSL: certificate has expired"),
            Some(CertificateReason::Expired)
        );
        assert_eq!(
            certificate_reason(-1, "TLS: no alternative certificate subject name matches"),
            Some(CertificateReason::OtherAddress)
        );
        assert_eq!(
            certificate_reason(-1, "TLS certificate is not yet valid"),
            Some(CertificateReason::AppliesNotYet)
        );
        // Not about TLS: "expired" alone is not enough.
        assert_eq!(certificate_reason(-1, "the cookie expired"), None);
        assert_eq!(certificate_reason(-1001, "timed out"), None);
    }

    // ErrorKindTests.swift:241 twoFactorBecomesDetected
    #[test]
    fn two_factor_is_a_401_with_a_token() {
        assert_eq!(
            ErrorKind::login_error(401, Some(r#"{"AccessToken":"x"}"#.into())),
            ErrorKind::TwoFactor
        );
        assert_eq!(
            ErrorKind::login_error(401, Some("{}".into())),
            ErrorKind::Http {
                status: 401,
                body: Some("{}".into())
            }
        );
        assert_eq!(
            ErrorKind::login_error(500, Some(r#"{"AccessToken":"x"}"#.into())),
            ErrorKind::Http {
                status: 500,
                body: Some(r#"{"AccessToken":"x"}"#.into())
            }
        );
    }

    #[test]
    fn topics() {
        assert_eq!(ErrorKind::NotAuthenticated.topic(), ErrorTopic::Auth);
        assert_eq!(
            ErrorKind::Http {
                status: 401,
                body: None
            }
            .topic(),
            ErrorTopic::Auth
        );
        assert_eq!(
            ErrorKind::Http {
                status: 403,
                body: None
            }
            .topic(),
            ErrorTopic::Forbidden
        );
        assert_eq!(
            ErrorKind::Http {
                status: 500,
                body: None
            }
            .topic(),
            ErrorTopic::Server
        );
        assert_eq!(ErrorKind::Decoding("x".into()).topic(), ErrorTopic::Decode);
    }

    // AddressCheckTests.swift: noFallBackNameDeadlineCancel, fallBackRejectedConnection
    #[test]
    fn address_fallback_rule() {
        for code in [-1003, -1006, -1001, -999, -1009, -1005, -1200, -1202] {
            assert!(!ErrorKind::Network { code }.fallback_pays_off(), "{code}");
        }
        assert!(ErrorKind::Network { code: -1004 }.fallback_pays_off());
        assert!(
            ErrorKind::Network {
                code: url_error::NO_TLS_LISTENER
            }
            .fallback_pays_off()
        );
        // A refused certificate never steps down to http (u7-2).
        assert!(!ErrorKind::Certificate(CertificateReason::NotTrusted).fallback_pays_off());
        assert!(!ErrorKind::Cancelled.fallback_pays_off());
    }

    // u7-2d: a peer that does not speak TLS is a listener problem, a real certificate problem is not.
    #[test]
    fn plain_http_peer_is_no_tls_listener() {
        let no_tls = ErrorKind::Network {
            code: url_error::NO_TLS_LISTENER,
        };
        for (code, text) in [
            (-1, "received corrupt message of type InvalidContentType"),
            (-1, "SSL routines:OPENSSL_internal:WRONG_VERSION_NUMBER"),
            (
                -1,
                "error:1408F10B:SSL routines:ssl3_get_record:wrong version number",
            ),
            (-1, "SSL_ERROR_RX_RECORD_TOO_LONG packet length too long"),
            (
                -1,
                "javax.net.ssl.SSLException: Unable to parse TLS packet header",
            ),
            (-1, "SSLHandshakeException: Connection closed by peer"),
            (
                -1,
                "peer closed connection without sending TLS close_notify",
            ),
            (-1200, "An SSL error has occurred (errSSL -9800)"),
            (-1200, "Secure connection failed (errSSL -9806)"),
            (-1200, "Secure connection failed (errSSL -9816)"),
        ] {
            assert_eq!(
                ErrorKind::from_tls_failure(code, text),
                no_tls,
                "{code} {text}"
            );
        }
    }

    #[test]
    fn a_real_certificate_problem_stays_a_certificate_error() {
        let cert = |r| ErrorKind::Certificate(r);
        assert_eq!(
            ErrorKind::from_tls_failure(-1200, ""),
            cert(CertificateReason::Otherwise)
        );
        assert_eq!(
            ErrorKind::from_tls_failure(-1202, "wrong version number"),
            cert(CertificateReason::NotTrusted)
        );
        assert_eq!(
            ErrorKind::from_tls_failure(-1, "invalid peer certificate: UnknownIssuer"),
            cert(CertificateReason::NotTrusted)
        );
        assert_eq!(
            ErrorKind::from_tls_failure(-1, "invalid peer certificate: Expired"),
            cert(CertificateReason::Expired)
        );
        assert_eq!(
            ErrorKind::from_tls_failure(-1, "invalid peer certificate: NotValidForName"),
            cert(CertificateReason::OtherAddress)
        );
        assert_eq!(
            ErrorKind::from_tls_failure(
                -1202,
                "CertPathValidatorException: Trust anchor for certification path not found."
            ),
            cert(CertificateReason::NotTrusted)
        );
        assert_eq!(
            ErrorKind::from_tls_failure(-1200, "TLS received fatal alert: HandshakeFailure"),
            cert(CertificateReason::Otherwise)
        );
        // Apple: an errSSL code for an untrusted chain is not a missing listener.
        assert_eq!(
            ErrorKind::from_tls_failure(-1202, "certificate is not trusted (errSSL -9807)"),
            cert(CertificateReason::NotTrusted)
        );
    }
}
