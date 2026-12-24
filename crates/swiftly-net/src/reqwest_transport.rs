//! The default transport: reqwest with rustls.
//!
//! **TLS.** reqwest 0.13's `rustls` feature verifies server certificates through
//! `rustls-platform-verifier`, i.e. the operating system's trust store (Keychain on Apple,
//! the system store on Android, Windows and Linux). A server with a private CA works once
//! the CA is installed in the OS, like in the Swift app, and no certificate is ever accepted
//! "blindly". There is no certificate pinning and no override.
//!
//! **Proxy.** The system proxy settings (`system-proxy` feature) are honoured, as URLSession
//! does.
//!
//! **Timeouts** (NetworkSession.swift:20-34): 15 s without data (`timeoutIntervalForRequest`),
//! 20 s for the whole call (`timeoutIntervalForResource`). A request can carry its own timeout
//! (the 8 s address check, AddressCheck.swift).
//!
//! **Cookies** are kept in a jar per transport (Seerr needs a session cookie).
//!
//! **Redirects.** `NetworkSession.swift` sets no redirect rule, so URLSession's default
//! applies: follow. Here they are followed by hand (up to [`MAX_REDIRECTS`]) so that headers
//! can be handled: 301, 302 and 303 turn a POST into a GET without body (as URLSession does);
//! 307 and 308 keep method and body. When the target is another origin (scheme, host or
//! port), every header except `Accept`, `Content-Type` and `User-Agent` is dropped, so the
//! token and the user's own gateway headers (`Authorization`, `CF-Access-*`) never leave the
//! server they were meant for. A PATCH is never followed: the 3xx answer is the result (as on iOS and Android).
//! A request that was sent with content never moves from https to http, whatever the status: the 3xx answer is the
//! result there, too (the same rule on iOS and Android).

use std::error::Error as StdError;
use std::io;
use std::time::Duration;

use url::Url;

use crate::{
    CertificateReason, ErrorKind, HttpRequest, HttpResponse, HttpStream, HttpTransport, Method,
    TransportReason, certificate_reason, peer_is_not_tls, url_error,
};

/// Most redirects followed for one request.
pub const MAX_REDIRECTS: usize = 10;

/// Timeouts and switches of [`ReqwestTransport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportConfig {
    /// Longest silence while reading (`timeoutIntervalForRequest`, 15 s).
    pub request_timeout: Duration,
    /// Longest wait for the connection itself. A server whose packets are dropped never refuses; 5 s is far above a
    /// LAN or internet connect, and the page says so after 5 s instead of after 15 s.
    pub connect_timeout: Duration,
    /// Longest time for the whole call (`timeoutIntervalForResource`, 20 s).
    pub resource_timeout: Duration,
    /// Keep cookies between requests.
    pub cookies: bool,
    /// Largest answer body that is read; a bigger one fails with `CANNOT_PARSE_RESPONSE` instead of filling memory.
    pub max_response_bytes: usize,
    /// How long an idle connection stays in the pool. Plex sends `Keep-Alive: timeout=20` and
    /// stops answering shortly before it closes, so a pooled socket older than that fails the
    /// next call; 15 s keeps the pool below the server's limit (research 13, Plezy #2670).
    pub pool_idle_timeout: Duration,
}

/// Default idle time of a pooled connection ([`TransportConfig::pool_idle_timeout`]).
pub const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(15);

/// Default connect timeout ([`TransportConfig::connect_timeout`]).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Default cap for one answer body: library pages and images are far below this; a malicious server is not.
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;

impl Default for TransportConfig {
    /// `URLSession.localNetworkCapable`: 15 s / 20 s (NetworkSession.swift:30-32).
    fn default() -> Self {
        Self {
            request_timeout: Duration::from_secs(15),
            connect_timeout: CONNECT_TIMEOUT,
            resource_timeout: Duration::from_secs(20),
            cookies: true,
            max_response_bytes: MAX_RESPONSE_BYTES,
            pool_idle_timeout: POOL_IDLE_TIMEOUT,
        }
    }
}

/// Extra TLS and proxy settings of [`ReqwestTransport::with_tls`] (the "TLS cases" of the Swift app).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TlsOptions {
    /// Certificate authorities the user added, PEM or DER, trusted in addition to the platform store.
    pub extra_roots: Vec<Vec<u8>>,
    /// Trust any certificate on EVERY host (legacy switch of the desktop shell). Dangerous; prefer
    /// [`TlsOptions::accept_invalid_hosts`], which limits the exception to the hosts the user named.
    pub accept_invalid_certs: bool,
    /// Hosts (lower case, no port) whose certificate is not checked because the user accepted them. Every other
    /// host is still verified; the exception never applies to a redirect target on another host.
    pub accept_invalid_hosts: Vec<String>,
    /// A proxy for every request (`http://host:port`); `None` keeps the system proxy settings.
    pub proxy: Option<String>,
}

/// reqwest + rustls (platform verifier) behind [`HttpTransport`].
#[derive(Debug, Clone)]
pub struct ReqwestTransport {
    client: reqwest::Client,
    /// A client that skips certificate checks, used only for the hosts in `lenient_hosts`.
    lenient: Option<reqwest::Client>,
    /// The same two clients without the idle-read limit, for a request that sets its own timeout
    /// (a long poll is silent for longer than `request_timeout`; reqwest has no per-request read timeout).
    own_timeout: reqwest::Client,
    own_timeout_lenient: Option<reqwest::Client>,
    lenient_hosts: Vec<String>,
    max_response_bytes: usize,
}

impl ReqwestTransport {
    /// A transport with the Swiftly defaults.
    ///
    /// # Errors
    /// [`ErrorKind::Transport`] if the TLS stack or the platform verifier cannot start.
    pub fn new() -> Result<Self, ErrorKind> {
        Self::with_config(TransportConfig::default())
    }

    /// A transport with its own timeouts.
    ///
    /// # Errors
    /// [`ErrorKind::Transport`] if the TLS stack or the platform verifier cannot start.
    pub fn with_config(config: TransportConfig) -> Result<Self, ErrorKind> {
        Self::with_tls(config, &TlsOptions::default())
    }

    /// A transport with its own timeouts, user certificate authorities, an optional proxy and the self-signed switch.
    ///
    /// # Errors
    /// [`ErrorKind::Transport`] if a certificate or the proxy address cannot be read, or the TLS stack cannot start.
    pub fn with_tls(config: TransportConfig, tls: &TlsOptions) -> Result<Self, ErrorKind> {
        let other = |e: reqwest::Error| {
            ErrorKind::Transport(TransportReason::Other(e.without_url().to_string()))
        };
        let base = |insecure: bool, read_limit: bool| -> Result<reqwest::Client, ErrorKind> {
            let mut builder = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .cookie_store(config.cookies)
                .pool_idle_timeout(config.pool_idle_timeout)
                .tcp_nodelay(true)
                .connect_timeout(config.connect_timeout.min(config.request_timeout))
                .timeout(config.resource_timeout);
            if read_limit {
                builder = builder.read_timeout(config.request_timeout);
            }
            for bytes in &tls.extra_roots {
                let cert = reqwest::Certificate::from_pem(bytes)
                    .or_else(|_| reqwest::Certificate::from_der(bytes))
                    .map_err(other)?;
                builder = builder.add_root_certificate(cert);
            }
            if insecure {
                builder = builder.danger_accept_invalid_certs(true);
            }
            if let Some(url) = &tls.proxy {
                builder = builder.proxy(reqwest::Proxy::all(url.as_str()).map_err(other)?);
            }
            builder.build().map_err(other)
        };
        let lenient_hosts: Vec<String> = tls
            .accept_invalid_hosts
            .iter()
            .map(|h| h.to_ascii_lowercase())
            .collect();
        let lenient = if lenient_hosts.is_empty() {
            None
        } else {
            Some(base(true, true)?)
        };
        let own_timeout_lenient = if lenient_hosts.is_empty() {
            None
        } else {
            Some(base(true, false)?)
        };
        Ok(Self {
            client: base(tls.accept_invalid_certs, true)?,
            lenient,
            own_timeout: base(tls.accept_invalid_certs, false)?,
            own_timeout_lenient,
            lenient_hosts,
            max_response_bytes: config.max_response_bytes,
        })
    }

    /// The client for this address: the lenient one only for a host the user accepted.
    fn client_for(&self, url: &Url, own_timeout: bool) -> &reqwest::Client {
        let (lenient, strict) = if own_timeout {
            (&self.own_timeout_lenient, &self.own_timeout)
        } else {
            (&self.lenient, &self.client)
        };
        match (lenient, url.host_str()) {
            (Some(c), Some(h)) if self.lenient_hosts.iter().any(|a| a.eq_ignore_ascii_case(h)) => c,
            _ => strict,
        }
    }
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn to_reqwest(method: Method) -> reqwest::Method {
    match method {
        Method::Get => reqwest::Method::GET,
        Method::Post => reqwest::Method::POST,
        Method::Put => reqwest::Method::PUT,
        Method::Delete => reqwest::Method::DELETE,
        Method::Patch => reqwest::Method::PATCH,
    }
}

/// An answer whose body is not read yet.
struct Opened {
    status: u16,
    headers: Vec<(String, String)>,
    response: reqwest::Response,
    url: Url,
}

impl ReqwestTransport {
    /// Sends the request and follows redirects; the body of the final answer is left unread.
    async fn open(&self, request: HttpRequest) -> Result<Opened, ErrorKind> {
        let mut current = request;
        let with_content = current.body.is_some();
        for _ in 0..=MAX_REDIRECTS {
            let mut builder = self
                .client_for(&current.url, current.timeout.is_some())
                .request(to_reqwest(current.method), current.url.clone());
            for (name, value) in &current.headers {
                builder = builder.header(name, value);
            }
            if let Some(body) = &current.body {
                builder = builder.body(body.clone());
            }
            if let Some(t) = current.timeout {
                builder = builder.timeout(t);
            }
            // Name and port: two servers on one machine are two.
            let host = &current.url[url::Position::BeforeHost..url::Position::AfterPort];
            let response = builder
                .send()
                .await
                .map_err(map_error)
                .inspect_err(|e| crate::reach().failed(host, e))?;
            if let Some(peer) = response.remote_addr() {
                crate::reach().answered(host, peer);
            }
            let status = response.status().as_u16();
            let headers: Vec<(String, String)> = response
                .headers()
                .iter()
                .filter_map(|(n, v)| v.to_str().ok().map(|v| (n.to_string(), v.to_string())))
                .collect();
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|l| current.url.join(l).ok());
            // A sign-in session never turns its POST into a GET: the 3xx answer is the result.
            let changes_method = matches!(status, 301..=303) && current.method != Method::Get;
            // A PATCH is never followed (iOS and Android hand the 3xx back too): the answer is the result.
            let is_redirect = matches!(status, 301 | 302 | 303 | 307 | 308);
            // Content sent over https stays there.
            let leaves_https = current.url.scheme() == "https"
                && location.as_ref().is_some_and(|l| l.scheme() == "http");
            if (current.no_redirects && is_redirect)
                || (current.keep_method && changes_method)
                || (is_redirect
                    && (current.method == Method::Patch || (with_content && leaves_https)))
            {
                // fall through to the answer below
            } else if let (true, Some(next)) =
                (matches!(status, 301 | 302 | 303 | 307 | 308), location)
            {
                // Only http(s) targets: a redirect to file:, ftp: and the like is refused outright.
                if !matches!(next.scheme(), "http" | "https") {
                    return Err(ErrorKind::InvalidServerUrl);
                }
                current = redirect(current, next, status);
                continue;
            }
            let url = response.url().clone();
            return Ok(Opened {
                status,
                headers,
                response,
                url,
            });
        }
        Err(ErrorKind::Network {
            code: url_error::TOO_MANY_REDIRECTS,
        })
    }
}

/// A streamed answer lives longer than a call: the whole-call limit of the client does not apply to it
/// (the silence limit of the client still does).
const STREAM_TIMEOUT: Duration = Duration::from_secs(30 * 60);

impl HttpTransport for ReqwestTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let opened = self.open(request).await?;
        let body = read_capped(opened.response, self.max_response_bytes).await?;
        Ok(HttpResponse {
            status: opened.status,
            headers: opened.headers,
            body,
            url: Some(opened.url),
        })
    }

    async fn send_stream(&self, mut request: HttpRequest) -> Result<HttpStream, ErrorKind> {
        use futures_util::StreamExt;
        request.timeout.get_or_insert(STREAM_TIMEOUT);
        let opened = self.open(request).await?;
        let body = futures_util::stream::unfold(Some(opened.response), |state| async move {
            let mut response = state?;
            match response.chunk().await {
                Ok(Some(chunk)) => Some((Ok(chunk.to_vec()), Some(response))),
                Ok(None) => None,
                Err(e) => Some((Err(map_error(e)), None)),
            }
        })
        .boxed();
        Ok(HttpStream {
            status: opened.status,
            headers: opened.headers,
            url: Some(opened.url),
            body,
        })
    }
}

/// Reads the body chunk by chunk and stops with an error once it grows past `cap` (a declared
/// `Content-Length` over the cap fails before any byte is read).
async fn read_capped(mut response: reqwest::Response, cap: usize) -> Result<Vec<u8>, ErrorKind> {
    let too_big = || ErrorKind::Network {
        code: url_error::CANNOT_PARSE_RESPONSE,
    };
    if response.content_length().is_some_and(|n| n > cap as u64) {
        return Err(too_big());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_error)? {
        if body.len().saturating_add(chunk.len()) > cap {
            return Err(too_big());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// The request for the redirect target (rules in the module documentation).
fn redirect(mut from: HttpRequest, next: Url, status: u16) -> HttpRequest {
    let drop_body = matches!(status, 301..=303) && from.method != Method::Get;
    if drop_body {
        from.method = Method::Get;
        from.body = None;
    }
    if !same_origin(&from.url, &next) {
        from.headers.retain(|(n, _)| {
            let n = n.to_ascii_lowercase();
            n == "accept" || n == "user-agent" || (n == "content-type" && from.body.is_some())
        });
    } else if drop_body {
        from.headers
            .retain(|(n, _)| !n.eq_ignore_ascii_case("content-type"));
    }
    from.url = next;
    from
}

fn chain_text(e: &reqwest::Error) -> (String, Option<io::ErrorKind>) {
    let mut text = e.to_string();
    let mut kind = None;
    let mut source: Option<&(dyn StdError + 'static)> = e.source();
    while let Some(s) = source {
        text.push_str(": ");
        text.push_str(&s.to_string());
        if let Some(io) = s.downcast_ref::<io::Error>() {
            kind.get_or_insert(io.kind());
        }
        source = s.source();
    }
    (text.to_lowercase(), kind)
}

/// Sorts a reqwest failure into the codes the Swift code knows (`JellyfinError(petition:)`,
/// JellyfinClient.swift:56-69). The certificate question is asked first, like there. Public so that a download (which
/// runs its own request) words its failure like every other call does, never with the library's English text.
pub fn map_error(e: reqwest::Error) -> ErrorKind {
    let (text, io_kind) = chain_text(&e);
    if e.is_builder() {
        return ErrorKind::InvalidServerUrl;
    }
    if e.is_timeout() {
        return ErrorKind::Network {
            code: url_error::TIMED_OUT,
        };
    }
    if let Some(reason) = tls_reason(&text) {
        // A peer that is not speaking TLS is no certificate problem (u7-2d).
        return if peer_is_not_tls(-1, &text) {
            ErrorKind::from_tls_failure(-1, &text)
        } else {
            ErrorKind::Certificate(reason)
        };
    }
    if peer_is_not_tls(-1, &text) && (e.is_connect() || text.contains("tls")) {
        return ErrorKind::from_tls_failure(-1, &text);
    }
    if e.is_redirect() {
        return ErrorKind::Network {
            code: url_error::TOO_MANY_REDIRECTS,
        };
    }
    let dns = text.contains("dns error")
        || text.contains("failed to lookup")
        || text.contains("nodename nor servname")
        || text.contains("name or service not known");
    let code = if e.is_connect() {
        if dns {
            url_error::CANNOT_FIND_HOST
        } else if text.contains("network is unreachable") || text.contains("network unreachable") {
            url_error::NOT_CONNECTED_TO_INTERNET
        } else {
            url_error::CANNOT_CONNECT_TO_HOST
        }
    } else {
        match io_kind {
            Some(
                io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::BrokenPipe
                | io::ErrorKind::UnexpectedEof,
            ) => url_error::NETWORK_CONNECTION_LOST,
            _ if e.is_decode() || e.is_body() => url_error::CANNOT_PARSE_RESPONSE,
            _ => -1,
        }
    };
    ErrorKind::Network { code }
}

/// A TLS verification failure, if the text is one. rustls words these as
/// `invalid peer certificate: UnknownIssuer` and similar.
fn tls_reason(text: &str) -> Option<CertificateReason> {
    // The verifier refused the certificate itself. A reason without a sentence of its own (a self-signed
    // leaf reads `CaUsedAsEndEntity`, `BadSignature`, `Other(..)`) still is "not trusted": the message has
    // to name the certificate, not a failed connection (u7-2c).
    if text.contains("invalid peer certificate")
        || text.contains("certificate verif")
        || text.contains("invalid certificate")
    {
        return Some(match certificate_reason(-1, text) {
            Some(CertificateReason::Otherwise) | None => CertificateReason::NotTrusted,
            Some(named) => named,
        });
    }
    if text.contains("tls handshake")
        || text.contains("received fatal alert")
        || text.contains("peer is incompatible")
    {
        return certificate_reason(-1, text).or(Some(CertificateReason::Otherwise));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(method: Method, url: &str, body: bool) -> HttpRequest {
        let mut r = HttpRequest::new(method, Url::parse(url).expect("url"));
        r.set_header("Authorization", "MediaBrowser x");
        r.set_header("Accept", "application/json");
        r.set_header("CF-Access-Client-Id", "id");
        if body {
            r.set_header("Content-Type", "application/json");
            r.body = Some(b"{}".to_vec());
        }
        r
    }

    #[test]
    fn same_origin_keeps_headers() {
        let next = Url::parse("https://a.test/other").expect("url");
        let r = redirect(req(Method::Get, "https://a.test/x", false), next, 302);
        assert!(r.header("Authorization").is_some());
        assert!(r.header("CF-Access-Client-Id").is_some());
    }

    #[test]
    fn other_origin_drops_everything_but_accept() {
        let next = Url::parse("https://b.test/x").expect("url");
        let r = redirect(req(Method::Get, "https://a.test/x", false), next, 302);
        assert_eq!(
            r.headers,
            vec![("Accept".to_string(), "application/json".to_string())]
        );
        // http -> https on the same host and a changed port count as another origin, too.
        let r = redirect(
            req(Method::Get, "https://a.test/x", false),
            Url::parse("http://a.test/x").expect("url"),
            301,
        );
        assert!(r.header("Authorization").is_none());
    }

    #[test]
    fn post_becomes_get_on_302_but_not_on_307() {
        let next = Url::parse("https://a.test/y").expect("url");
        let r = redirect(
            req(Method::Post, "https://a.test/x", true),
            next.clone(),
            302,
        );
        assert_eq!((r.method, r.body.is_none()), (Method::Get, true));
        assert!(r.header("Content-Type").is_none());
        let r = redirect(req(Method::Post, "https://a.test/x", true), next, 307);
        assert_eq!(r.method, Method::Post);
        assert!(r.body.is_some());
    }

    #[test]
    fn rustls_words_map_to_reasons() {
        assert_eq!(
            tls_reason("invalid peer certificate: unknownissuer"),
            Some(CertificateReason::NotTrusted)
        );
        assert_eq!(
            tls_reason("invalid peer certificate: expired"),
            Some(CertificateReason::Expired)
        );
        assert_eq!(
            tls_reason("invalid peer certificate: notvalidforname"),
            Some(CertificateReason::OtherAddress)
        );
        assert_eq!(tls_reason("connection refused"), None);
    }

    /// u7-2c: a certificate the verifier refuses for a reason without a sentence of its own (a
    /// self-signed leaf reads `CaUsedAsEndEntity`, `BadSignature`, `Other(..)`) is still a certificate
    /// problem, not "the encrypted connection failed".
    #[test]
    fn an_unnamed_certificate_refusal_still_names_the_certificate() {
        for text in [
            "invalid peer certificate: other(othererror(causedasendentity))",
            "invalid peer certificate: badsignature",
            "invalid peer certificate: badencoding",
            "invalid peer certificate: unhandledcriticalextension",
            "error sending request: invalid certificate",
            "certificate verification failed",
        ] {
            assert_eq!(
                tls_reason(text),
                Some(CertificateReason::NotTrusted),
                "{text}"
            );
        }
        // A handshake that fails without a word about the certificate stays the general sentence.
        assert_eq!(
            tls_reason("tls handshake eof"),
            Some(CertificateReason::Otherwise)
        );
        assert_eq!(
            tls_reason("received fatal alert: handshakefailure"),
            Some(CertificateReason::Otherwise)
        );
    }
}
