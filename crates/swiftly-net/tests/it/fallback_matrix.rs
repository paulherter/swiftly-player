//! Class guard for the scheme fallback (u7-2): a sign-in that failed on https may be retried on
//! http ONLY when nothing listens (connection refused). Every other `ErrorKind` - above all each
//! certificate and TLS failure, in either spelling (typed case or URL error code) - must stop.
//! The matrix walks all kinds, so a new variant has to be classified here before it compiles.

use swiftly_net::{CertificateReason, ErrorKind, TransportReason, url_error};

/// Compile-time reminder: adding an `ErrorKind` variant breaks this match until the matrix below
/// has rows for it.
fn classified(kind: &ErrorKind) {
    match kind {
        ErrorKind::InvalidServerUrl
        | ErrorKind::NotAuthenticated
        | ErrorKind::TwoFactor
        | ErrorKind::Http { .. }
        | ErrorKind::Decoding(_)
        | ErrorKind::Network { .. }
        | ErrorKind::Certificate(_)
        | ErrorKind::Transport(_)
        | ErrorKind::NoPlayableSource
        | ErrorKind::PlaybackRejected(_)
        | ErrorKind::QuickConnectExpired
        | ErrorKind::Cancelled => {}
    }
}

fn all_kinds() -> Vec<ErrorKind> {
    let mut kinds = vec![
        ErrorKind::InvalidServerUrl,
        ErrorKind::NotAuthenticated,
        ErrorKind::TwoFactor,
        ErrorKind::Decoding("x".into()),
        ErrorKind::NoPlayableSource,
        ErrorKind::PlaybackRejected("x".into()),
        ErrorKind::QuickConnectExpired,
        ErrorKind::Cancelled,
        ErrorKind::Transport(TransportReason::NoHttpResponse),
        ErrorKind::Transport(TransportReason::LoginPage),
        ErrorKind::Transport(TransportReason::QuickConnectDisabled),
        ErrorKind::Transport(TransportReason::RefreshRejected),
        ErrorKind::Transport(TransportReason::RemoteDeviceSilent),
        ErrorKind::Transport(TransportReason::Other("x".into())),
    ];
    for status in [301, 400, 401, 403, 404, 500, 502, 503] {
        kinds.push(ErrorKind::Http { status, body: None });
    }
    for reason in [
        CertificateReason::NotTrusted,
        CertificateReason::Expired,
        CertificateReason::AppliesNotYet,
        CertificateReason::OtherAddress,
        CertificateReason::Otherwise,
    ] {
        kinds.push(ErrorKind::Certificate(reason));
    }
    // Every URL error code the core knows, plus the whole TLS block of codes and an unknown one.
    for code in (-1210..=-1200).chain([
        url_error::CANCELLED,
        url_error::TIMED_OUT,
        url_error::CANNOT_FIND_HOST,
        url_error::CANNOT_CONNECT_TO_HOST,
        url_error::NETWORK_CONNECTION_LOST,
        url_error::DNS_LOOKUP_FAILED,
        url_error::TOO_MANY_REDIRECTS,
        url_error::NOT_CONNECTED_TO_INTERNET,
        url_error::CANNOT_PARSE_RESPONSE,
        url_error::NO_TLS_LISTENER,
        -1,
        0,
    ]) {
        kinds.push(ErrorKind::Network { code });
    }
    kinds
}

fn is_tls_failure(kind: &ErrorKind) -> bool {
    match kind {
        ErrorKind::Certificate(_) => true,
        ErrorKind::Network { code } => (-1210..=-1200).contains(code),
        _ => false,
    }
}

#[test]
fn only_a_refused_connection_falls_back_and_never_with_a_tls_failure() {
    let mut falls_back = Vec::new();
    for kind in all_kinds() {
        classified(&kind);
        if kind.fallback_pays_off() {
            assert!(
                !is_tls_failure(&kind),
                "{kind:?} is a certificate/TLS failure and must never lead to plain http"
            );
            falls_back.push(kind);
        }
    }
    assert_eq!(
        falls_back,
        vec![
            ErrorKind::Network {
                code: url_error::CANNOT_CONNECT_TO_HOST
            },
            // u7-2d: https against a port whose peer is not speaking TLS (plain http there).
            ErrorKind::Network {
                code: url_error::NO_TLS_LISTENER
            },
        ],
        "the scheme fallback is allowed for a refused connection or a peer without TLS only"
    );
}

// ---- u7-9: the http fallback only on the local network, a question everywhere else ----

use swiftly_net::{HostKind, InsecureChoice, SchemeFallback, host_kind, scheme_fallback};

const LOCAL_HOSTS: &[&str] = &[
    "10.0.0.5",
    "10.255.255.255",
    "172.16.0.1",
    "172.31.255.254",
    "192.168.1.20",
    "169.254.10.1",
    "fe80::1",
    "[fe80::abcd]",
    "fc00::1",
    "fd12:3456::9",
    "100.64.0.1",
    "100.127.255.254",
    "127.0.0.1",
    "127.1.2.3",
    "::1",
    "[::1]",
    "localhost",
    "LOCALHOST",
    "nas.local",
    "My-NAS.LOCAL",
    "nas.local.",
];

const PUBLIC_HOSTS: &[&str] = &[
    "example.com",
    "media.example.org",
    "8.8.8.8",
    "172.15.0.1",
    "172.32.0.1",
    "100.63.255.255",
    "100.128.0.1",
    "169.253.0.1",
    "11.0.0.1",
    "192.169.0.1",
    "2001:db8::1",
    "fec0::1",
    "fb00::1",
    // Names that only look private: `.lan`, `.home`, bare names and a lookalike suffix.
    "nas.lan",
    "nas.home",
    "nas",
    "nas.local.example.com",
    "evil-local",
    "localhost.example.com",
    "tv.swiftly-fixture.localhost",
    "",
];

#[test]
fn host_kinds_follow_the_rule() {
    for host in LOCAL_HOSTS {
        assert_eq!(host_kind(host), HostKind::LocalNetwork, "{host}");
    }
    for host in PUBLIC_HOSTS {
        assert_eq!(host_kind(host), HostKind::Public, "{host}");
    }
}

/// host kinds x error kinds x stored choice. Only a refused connection ever leads anywhere but
/// `Stop`; on the local network it always tries http, elsewhere the stored choice decides.
#[test]
fn table_host_kind_by_error_kind_by_stored_choice() {
    let choices = [
        None,
        Some(InsecureChoice::Allow),
        Some(InsecureChoice::Decline),
    ];
    for kind in all_kinds() {
        classified(&kind);
        for host in LOCAL_HOSTS.iter().chain(PUBLIC_HOSTS) {
            for stored in choices {
                let got = scheme_fallback(&kind, host, stored);
                let expected = if !kind.fallback_pays_off() {
                    SchemeFallback::Stop
                } else if host_kind(host) == HostKind::LocalNetwork {
                    SchemeFallback::TryHttp
                } else {
                    match stored {
                        None => SchemeFallback::AskInsecure,
                        Some(InsecureChoice::Allow) => SchemeFallback::TryHttp,
                        // Legacy: a "decline" stored by an older version is ignored, it asks again.
                        Some(InsecureChoice::Decline) => SchemeFallback::AskInsecure,
                    }
                };
                assert_eq!(got, expected, "{kind:?} on {host:?} with {stored:?}");
                if is_tls_failure(&kind) {
                    assert_eq!(got, SchemeFallback::Stop, "{kind:?} must never reach http");
                }
            }
        }
    }
}

#[test]
fn spot_checks_of_the_decision() {
    let refused = ErrorKind::Network {
        code: url_error::CANNOT_CONNECT_TO_HOST,
    };
    assert_eq!(
        scheme_fallback(&refused, "192.168.1.5", None),
        SchemeFallback::TryHttp
    );
    assert_eq!(
        scheme_fallback(&refused, "media.example.com", None),
        SchemeFallback::AskInsecure
    );
    assert_eq!(
        scheme_fallback(&refused, "media.example.com", Some(InsecureChoice::Allow)),
        SchemeFallback::TryHttp
    );
    assert_eq!(
        scheme_fallback(
            &ErrorKind::Certificate(CertificateReason::NotTrusted),
            "192.168.1.5",
            None
        ),
        SchemeFallback::Stop
    );
}

/// u7-2d: every TLS failure text a transport can produce is sorted by the one function; only "the
/// peer does not speak TLS" may reach the http question, a certificate problem never.
#[test]
fn tls_failures_are_sorted_by_one_function() {
    let not_tls = [
        (
            -1,
            "error sending request: client error (Connect): received corrupt message of type InvalidContentType",
        ),
        (-1, "SSL_ERROR_RX_RECORD_TOO_LONG"),
        (-1, "error:1408F10B:SSL routines:wrong version number"),
        (
            -1,
            "javax.net.ssl.SSLException: Unable to parse TLS packet header",
        ),
        (
            -1,
            "javax.net.ssl.SSLHandshakeException: Connection closed by peer",
        ),
        (-1200, "SSLHandshakeException: connection closed"),
        (
            -1200,
            "An SSL error has occurred and a secure connection to the server cannot be made. (errSSL -9800)",
        ),
        (-1200, "(errSSL -9806)"),
    ];
    let certificate = [
        (-1, "invalid peer certificate: UnknownIssuer"),
        (-1, "invalid peer certificate: Expired"),
        (-1, "invalid peer certificate: NotValidForName"),
        (
            -1202,
            "CertPathValidatorException: Trust anchor for certification path not found.",
        ),
        (-1, "Certificate expired"),
        (-1, "received fatal alert: HandshakeFailure"),
        (-1200, ""),
        (-1201, ""),
        (-1202, "(errSSL -9800)"),
        (-1203, ""),
        (-1204, ""),
    ];
    for (code, text) in not_tls {
        let kind = ErrorKind::from_tls_failure(code, text);
        assert!(kind.fallback_pays_off(), "{code} {text}: {kind:?}");
        assert_eq!(
            scheme_fallback(&kind, "203.0.113.9", None),
            SchemeFallback::AskInsecure,
            "{text}"
        );
        assert_eq!(
            scheme_fallback(&kind, "192.168.1.5", None),
            SchemeFallback::TryHttp,
            "{text}"
        );
    }
    for (code, text) in certificate {
        let kind = ErrorKind::from_tls_failure(code, text);
        assert!(
            matches!(kind, ErrorKind::Certificate(_)),
            "{code} {text}: {kind:?}"
        );
        assert_eq!(
            scheme_fallback(&kind, "203.0.113.9", None),
            SchemeFallback::Stop,
            "{text}"
        );
        assert_eq!(
            scheme_fallback(&kind, "192.168.1.5", None),
            SchemeFallback::Stop,
            "{text}"
        );
    }
}
