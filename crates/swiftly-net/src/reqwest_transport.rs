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
//! **Cookies** are kept per transport and server (Seerr needs a session cookie); once a redirect has led to another server,
//! that request neither sends nor keeps any.
//!
//! **Redirects** are followed by hand, by the rules of [`crate::follow`]: what stays with the own server and what goes to
//! another one is decided there, for this transport and for those of the hosts.

use std::error::Error as StdError;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use url::Url;

use crate::cookies::{self, Cookies};
use crate::redirects::{HopAnswer, follow};
use crate::sign_in::SignIn;
use crate::{
    CertificateReason, ErrorKind, HttpRequest, HttpResponse, HttpStream, HttpTransport, Method,
    TokioTimer, TransportReason, certificate_reason, peer_is_not_tls, url_error,
};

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

/// The PEM certificates in a file, each by itself, the words around them left aside: one that is broken then costs only itself.
/// The last bytes of one without an end are those before the next beginning.
pub fn pem_certificates(bytes: &[u8]) -> Vec<&[u8]> {
    const BEGIN: &[u8] = b"-----BEGIN CERTIFICATE-----";
    const END: &[u8] = b"-----END CERTIFICATE-----";
    let find = |from: usize, words: &[u8]| {
        bytes[from..]
            .windows(words.len())
            .position(|w| w == words)
            .map(|at| from + at)
    };
    let mut found = Vec::new();
    let mut next = find(0, BEGIN);
    while let Some(start) = next {
        next = find(start + BEGIN.len(), BEGIN);
        let until = next.unwrap_or(bytes.len());
        let end = find(start, END)
            .map(|at| at + END.len())
            .filter(|end| *end <= until);
        found.push(&bytes[start..end.unwrap_or(until)]);
    }
    found
}

/// Whether a client starts with these authorities: the verifier refuses to with bytes that are no certificate.
fn start_with(certs: &[reqwest::Certificate]) -> bool {
    let mut builder = reqwest::Client::builder();
    for cert in certs {
        builder = builder.add_root_certificate(cert.clone());
    }
    builder.build().is_ok()
}

/// Leaves out the certificates a client does not start with, by halves: a long file with one broken certificate stays cheap.
fn readable(
    certs: Vec<(usize, reqwest::Certificate)>,
    bad: &mut Vec<usize>,
) -> Vec<(usize, reqwest::Certificate)> {
    let all: Vec<_> = certs.iter().map(|(_, c)| c.clone()).collect();
    if certs.is_empty() || start_with(&all) {
        return certs;
    }
    if let [(number, _)] = certs.as_slice() {
        bad.push(*number);
        return Vec::new();
    }
    let mut first = certs;
    let second = first.split_off(first.len() / 2);
    let mut good = readable(first, bad);
    good.extend(readable(second, bad));
    good
}

/// The certificate authorities in one file of the user (PEM by its words, everything else as DER), and why the rest of it was
/// left out: no content of the file, only the number of the certificate. Nothing in it keeps the app from starting.
fn own_roots(bytes: &[u8], left_out: &mut Vec<String>) -> Vec<reqwest::Certificate> {
    const PEM: &[u8] = b"-----BEGIN ";
    let mut certs = Vec::new();
    let mut bad = Vec::new();
    if bytes.windows(PEM.len()).any(|w| w == PEM) {
        let blocks = pem_certificates(bytes);
        if blocks.is_empty() {
            left_out.push("the PEM file holds no certificate".to_owned());
        }
        for (i, block) in blocks.into_iter().enumerate() {
            match reqwest::Certificate::from_pem(block) {
                Ok(cert) if block.ends_with(b"-----END CERTIFICATE-----") => {
                    certs.push((i + 1, cert));
                }
                Ok(_) => left_out.push(format!("certificate {} has no END line", i + 1)),
                Err(_) => bad.push(i + 1),
            }
        }
    } else if let Ok(cert) = reqwest::Certificate::from_der(bytes) {
        certs.push((1, cert));
    } else {
        bad.push(1);
    }
    let good = readable(certs, &mut bad);
    bad.sort_unstable();
    left_out.extend(
        bad.iter()
            .map(|number| format!("certificate {number} cannot be read")),
    );
    good.into_iter().map(|(_, cert)| cert).collect()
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
    /// The switch "any certificate on every host" is on: a certificate then says nothing about its server.
    any_certificate: bool,
    /// Why certificates of the user were left out.
    left_out: Arc<[String]>,
    /// The cookies of the first two clients and those of the two with their own timeout; `None` keeps none.
    cookies: Option<Arc<[Cookies; 2]>>,
    max_response_bytes: usize,
    resource_timeout: Duration,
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
    /// [`ErrorKind::Transport`] if the proxy address cannot be read or the TLS stack cannot start. A certificate that cannot be
    /// read is left out ([`Self::left_out`]).
    pub fn with_tls(config: TransportConfig, tls: &TlsOptions) -> Result<Self, ErrorKind> {
        let other = |e: reqwest::Error| {
            ErrorKind::Transport(TransportReason::Other(e.without_url().to_string()))
        };
        let mut left_out = Vec::new();
        let extra_roots: Vec<_> = tls
            .extra_roots
            .iter()
            .flat_map(|bytes| own_roots(bytes, &mut left_out))
            .collect();
        let base = |insecure: bool, read_limit: bool| -> Result<reqwest::Client, ErrorKind> {
            let mut builder = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .pool_idle_timeout(config.pool_idle_timeout)
                .tcp_nodelay(true)
                .connect_timeout(config.connect_timeout.min(config.request_timeout))
                .timeout(config.resource_timeout);
            if read_limit {
                builder = builder.read_timeout(config.request_timeout);
            }
            for cert in &extra_roots {
                builder = builder.add_root_certificate(cert.clone());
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
            any_certificate: tls.accept_invalid_certs,
            left_out: left_out.into(),
            cookies: config.cookies.then(Arc::default),
            max_response_bytes: config.max_response_bytes,
            resource_timeout: config.resource_timeout,
        })
    }

    /// Why certificates of the user ([`TlsOptions::extra_roots`]) do not count, a line each, without anything of the files.
    pub fn left_out(&self) -> &[String] {
        &self.left_out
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

    /// Whether an https answer of this host proves whose server it is: its certificate is checked, or the user accepted
    /// it for this host. Checked before the request goes out, so a certificate that fails gets nothing.
    pub fn certificate_counts(&self, url: &Url) -> bool {
        !self.any_certificate
            || url
                .host_str()
                .is_some_and(|h| self.lenient_hosts.iter().any(|a| a.eq_ignore_ascii_case(h)))
    }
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
    elsewhere: bool,
}

impl HopAnswer for Opened {
    fn status(&self) -> u16 {
        self.status
    }
    fn location(&self) -> Option<&str> {
        self.response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
    }
    fn led_elsewhere(&mut self) {
        self.elsewhere = true;
    }
    fn fields(&mut self) -> Option<&mut Vec<(String, String)>> {
        Some(&mut self.headers)
    }
}

/// An answer of the own server, or the address of another one, which is not asked.
enum Way {
    Own(Opened),
    Elsewhere(Url),
}

impl HopAnswer for Way {
    fn status(&self) -> u16 {
        match self {
            Self::Own(opened) => opened.status(),
            Self::Elsewhere(_) => 200,
        }
    }
    fn location(&self) -> Option<&str> {
        match self {
            Self::Own(opened) => opened.location(),
            Self::Elsewhere(_) => None,
        }
    }
}

impl ReqwestTransport {
    /// Where a player that opens `url` would be led: the address at another server, without the sign-in ([`follow`]). `None`
    /// when the own server answers, and for an address that carries no sign-in. Asks for one byte and reads none; the other
    /// server is not asked. No cookie goes along: the player has none.
    ///
    /// # Errors
    /// As [`HttpTransport::send`].
    pub async fn leads_to(&self, url: Url, limit: Duration) -> Result<Option<Url>, ErrorKind> {
        let mut request = HttpRequest::new(Method::Get, url);
        if SignIn::of(&request).is_empty() {
            return Ok(None);
        }
        request.set_header("Range", "bytes=0-0");
        request.timeout = Some(limit);
        let way = follow(
            request,
            (&TokioTimer, limit),
            |url| self.certificate_counts(url),
            |request, elsewhere| async move {
                if elsewhere {
                    return Ok(Way::Elsewhere(request.url));
                }
                self.open_once(request, None).await.map(Way::Own)
            },
        );
        match tokio::time::timeout(limit, way).await {
            Ok(Ok(Way::Elsewhere(url))) => Ok(Some(url)),
            Ok(Ok(Way::Own(_))) => Ok(None),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(ErrorKind::Network {
                code: url_error::TIMED_OUT,
            }),
        }
    }

    /// Sends the request and follows redirects ([`follow`]); the body of the final answer is left unread.
    async fn open(&self, request: HttpRequest) -> Result<Opened, ErrorKind> {
        // The servers so far: all of them are the own one, or no cookie is touched any more.
        let mut way: Vec<String> = Vec::new();
        follow(
            request,
            (&TokioTimer, self.resource_timeout),
            |url| self.certificate_counts(url),
            |request, elsewhere| {
                way.push(cookies::server(&request.url));
                let stored = !elsewhere && !request.no_stored_cookies;
                self.open_once(request, stored.then(|| way.clone()))
            },
        )
        .await
    }

    /// One request to one address. `way`: the servers whose cookies go along, `None` for a request without any.
    async fn open_once(
        &self,
        mut request: HttpRequest,
        way: Option<Vec<String>>,
    ) -> Result<Opened, ErrorKind> {
        let kept = way.and_then(|way| {
            let both = self.cookies.as_deref()?;
            Some((&both[usize::from(request.timeout.is_some())], way))
        });
        // A cookie the request brings itself counts alone.
        if let Some((cookies, way)) = &kept
            && request.header("Cookie").is_none()
            && let Some(field) = cookies.field(way, &request.url)
        {
            request.set_header("Cookie", &field);
        }
        let mut builder = self
            .client_for(&request.url, request.timeout.is_some())
            .request(to_reqwest(request.method), request.url.clone());
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }
        if let Some(t) = request.timeout {
            builder = builder.timeout(t);
        }
        // Name and port: two servers on one machine are two.
        let host = &request.url[url::Position::BeforeHost..url::Position::AfterPort];
        let response = builder
            .send()
            .await
            .map_err(map_error)
            .inspect_err(|e| crate::reach().failed(host, e))?;
        if let Some(peer) = response.remote_addr() {
            crate::reach().answered(host, peer);
        }
        if let Some((cookies, _)) = &kept {
            cookies.keep(response.headers(), response.url());
        }
        Ok(Opened {
            status: response.status().as_u16(),
            headers: response
                .headers()
                .iter()
                .filter_map(|(n, v)| v.to_str().ok().map(|v| (n.to_string(), v.to_string())))
                .collect(),
            url: response.url().clone(),
            response,
            elsewhere: false,
        })
    }
}

/// A streamed answer lives longer than a call: the whole-call limit of the client does not apply to it
/// (the silence limit of the client still does).
const STREAM_TIMEOUT: Duration = Duration::from_secs(30 * 60);

impl HttpTransport for ReqwestTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        // The body belongs to the time of the whole way, too.
        let whole = request.timeout.unwrap_or(self.resource_timeout);
        let answer = async {
            let opened = self.open(request).await?;
            let body = read_capped(opened.response, self.max_response_bytes).await?;
            Ok(HttpResponse {
                status: opened.status,
                headers: opened.headers,
                body,
                url: Some(opened.url),
                elsewhere: opened.elsewhere,
            })
        };
        tokio::time::timeout(whole, answer)
            .await
            .unwrap_or(Err(ErrorKind::Network {
                code: url_error::TIMED_OUT,
            }))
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
            elsewhere: opened.elsewhere,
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
