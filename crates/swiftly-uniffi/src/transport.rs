//! HTTP implemented by the host (URLSession on Apple), so the Apple binary carries no TLS stack.
//! The host gets plain records and answers with a record or an [`HttpFailure`]; this file maps
//! them to `swiftly-net` types.

use std::sync::Arc;

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use swiftly_jellyfin::OwnHeaders;
use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, LayerConfig, LayeredTransport, Method,
    RequestOptions, Timer, Url,
};

/// HTTP method of a [`NetRequest`].
#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum NetMethod {
    /// GET
    Get,
    /// POST
    Post,
    /// PUT
    Put,
    /// DELETE
    Delete,
    /// PATCH
    Patch,
}

/// A header field (order is kept by the list).
#[derive(Debug, Clone, uniffi::Record)]
pub struct NetHeader {
    /// Field name.
    pub name: String,
    /// Field value.
    pub value: String,
}

/// One request for the host to send.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NetRequest {
    /// Method.
    pub method: NetMethod,
    /// Complete address.
    pub url: String,
    /// Header fields in order.
    pub headers: Vec<NetHeader>,
    /// Body, if any.
    pub body: Option<Vec<u8>>,
    /// Timeout for this one request in milliseconds (replaces the session's), if set.
    pub timeout_ms: Option<u64>,
    /// Refuse a redirect that would change the method (POST turned into GET) and return the 3xx
    /// answer instead (`KeepPostRedirects`; the Seerr sign-in sets it).
    #[uniffi(default = false)]
    pub keep_method: bool,
    /// Follow no redirect at all and return the 3xx answer. Set on every request of the core: it follows by its own rules
    /// (`swiftly_net::follow`).
    #[uniffi(default = false)]
    pub no_redirects: bool,
    /// The way has led over another server: the host adds none of the user's own headers, whatever the address.
    #[uniffi(default = false)]
    pub no_own_headers: bool,
    /// The host neither sends nor keeps cookies of a store of its own (`URLSession`'s shared one). `Set-Cookie` stays in the
    /// answer.
    #[uniffi(default = false)]
    pub no_stored_cookies: bool,
}

/// The complete answer. `url` is the address that answered.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NetResponse {
    /// Status code (any, also non-2xx).
    pub status: u16,
    /// Header fields.
    pub headers: Vec<NetHeader>,
    /// Body.
    pub body: Vec<u8>,
    /// Final address after redirects.
    pub url: Option<String>,
}

/// Why a request did not get an answer.
#[derive(Debug, uniffi::Error)]
pub enum HttpFailure {
    /// `NSURLErrorDomain` code (timeout -1001, no host -1003, ...).
    Network {
        /// The URL error code.
        code: i32,
    },
    /// TLS failure; the code and the error text sort the reason.
    Certificate {
        /// The URL error code (-1200 ...).
        code: i32,
        /// The error text, for the reason rules.
        text: String,
    },
    /// The request was cancelled.
    Cancelled,
    /// Anything else.
    Other {
        /// Developer-readable description.
        message: String,
    },
}

impl std::fmt::Display for HttpFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for HttpFailure {}

/// The host's HTTP stack. Implemented in Swift with URLSession (system trust, proxies, cookies).
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait HttpClient: Send + Sync {
    /// Sends the request and returns the complete answer. Follows redirects only where the request does not forbid it.
    async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure>;
}

/// [`HttpTransport`] over the host's [`HttpClient`].
#[derive(Clone)]
pub struct ForeignTransport(pub(crate) Arc<dyn HttpClient>);

impl HttpTransport for ForeignTransport {
    async fn send(&self, mut request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        // The host adds the user's own headers by the address it is asked for. A request that is led on needs them from here:
        // the new address of the own server (http to https) is not in the table. A value the request brings itself stays.
        for own in OwnHeaders::cleaned(&OwnHeaders::of(&request.url)) {
            if request.header(&own.name).is_none() {
                request.set_own_header(&own.name, &own.value);
            }
        }
        // The host checks every certificate, so an https answer says whose server it is.
        swiftly_net::follow(
            request,
            (&CoreTimer, swiftly_net::WHOLE_WAY),
            |_| true,
            |request, elsewhere| self.send_once(request, elsewhere),
        )
        .await
    }
}

impl ForeignTransport {
    /// One request to one address. `elsewhere`: the way has led over another server.
    async fn send_once(
        &self,
        request: HttpRequest,
        elsewhere: bool,
    ) -> Result<HttpResponse, ErrorKind> {
        let headers: Vec<NetHeader> = request
            .headers
            .into_iter()
            .map(|(name, value)| NetHeader { name, value })
            .collect();
        let net = NetRequest {
            method: match request.method {
                Method::Get => NetMethod::Get,
                Method::Post => NetMethod::Post,
                Method::Patch => NetMethod::Patch,
                Method::Put => NetMethod::Put,
                Method::Delete => NetMethod::Delete,
            },
            url: request.url.to_string(),
            headers,
            body: request.body,
            timeout_ms: request
                .timeout
                .map(|t| u64::try_from(t.as_millis()).unwrap_or(u64::MAX)),
            keep_method: request.keep_method,
            no_redirects: request.no_redirects,
            no_own_headers: elsewhere,
            no_stored_cookies: request.no_stored_cookies,
        };
        let answer = self.0.send(net).await.map_err(map_failure)?;
        Ok(HttpResponse {
            status: answer.status,
            headers: answer
                .headers
                .into_iter()
                .map(|h| (h.name, h.value))
                .collect(),
            body: answer.body,
            url: answer.url.and_then(|u| Url::parse(&u).ok()),
            elsewhere: false,
        })
    }
}

fn map_failure(failure: HttpFailure) -> ErrorKind {
    match failure {
        HttpFailure::Network { code } => ErrorKind::Network { code },
        HttpFailure::Certificate { code, text } => ErrorKind::from_tls_failure(code, &text),
        HttpFailure::Cancelled => ErrorKind::Cancelled,
        HttpFailure::Other { .. } => ErrorKind::Network { code: -1 },
    }
}

/// Sleeps on the core's tokio runtime (the layer's retry delays and deadline).
pub(crate) struct CoreTimer;

impl Timer for CoreTimer {
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        // `Compat`: the picture loader waits for an address on its own threads, which have no runtime.
        Box::pin(async_compat::Compat::new(async move {
            tokio::time::sleep(duration).await;
        }))
    }
}

/// What every view model gets: the host's HTTP behind the shared request layer (identical
/// in-flight GETs share one call, visible work goes first, at most 12 calls per host, transient
/// failures of GETs are retried, a screen that goes away cancels its calls).
///
/// One per core, so Home, Library and Detail share dedup and limits; the dedup key includes
/// the headers, so two accounts never share an answer.
#[derive(Clone)]
pub struct CoreTransport {
    layer: LayeredTransport<ForeignTransport>,
    /// The Seerr sessions that wait for their move, or are not used over http any more; every request passes here.
    pub(crate) moved: Arc<swiftly_seerr::MovedSessions>,
}

impl CoreTransport {
    pub(crate) fn new(http: Arc<dyn HttpClient>) -> Self {
        let config = LayerConfig {
            max_per_host: 12,
            // Not longer than the host's own limit for one request (20 s), so an unreachable
            // server is reported as early as before.
            deadline: Duration::from_secs(21),
            ..LayerConfig::default()
        };
        Self {
            layer: LayeredTransport::with_config(
                ForeignTransport(http),
                Arc::new(CoreTimer),
                config,
            ),
            moved: Arc::default(),
        }
    }

    /// The bare host transport, for the player (live position reports must not queue behind a
    /// host limit and are POSTs the layer would not touch anyway).
    pub(crate) fn foreign(&self) -> &ForeignTransport {
        self.layer.inner()
    }
}

impl HttpTransport for CoreTransport {
    async fn send(&self, mut request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let verdict = self
            .moved
            .settle(&mut request, || CoreTimer.sleep(swiftly_seerr::MOVE_WAIT))
            .await?;
        let answer = if request.timeout.is_some() {
            // A request with its own short timeout is a probe (address check, Plex connection
            // race): it is answered as given, not retried.
            let options = RequestOptions {
                retry: false,
                ..RequestOptions::with_priority(swiftly_net::Priority::Visible)
            };
            self.layer.send_with(request, options).await
        } else {
            self.layer.send(request).await
        };
        verdict.of(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Recorder(Mutex<Vec<NetRequest>>);

    #[async_trait::async_trait]
    impl HttpClient for Recorder {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            self.0.lock().unwrap().push(request);
            Ok(NetResponse {
                status: 204,
                headers: vec![],
                body: vec![],
                url: None,
            })
        }
    }

    #[test]
    fn a_patch_request_reaches_the_host_as_patch() {
        let rec = Arc::new(Recorder(Mutex::new(vec![])));
        let transport = ForeignTransport(Arc::<Recorder>::clone(&rec));
        let mut req = HttpRequest::new(Method::Patch, Url::parse("https://x.test/a").unwrap());
        req.body = Some(b"{}".to_vec());
        let answer = futures_executor::block_on(transport.send(req)).unwrap();
        assert_eq!(answer.status, 204);
        let seen = rec.0.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(matches!(seen[0].method, NetMethod::Patch));
        assert!(
            seen[0]
                .headers
                .iter()
                .all(|h| !h.name.eq_ignore_ascii_case("X-HTTP-Method-Override"))
        );
    }

    /// A host that is led on from `own.test` to `to`, and from `other.test` back to `own.test/back`.
    struct Leads(&'static str, Mutex<Vec<NetRequest>>);

    #[async_trait::async_trait]
    impl HttpClient for Leads {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            let to = match request.url.split('?').next().unwrap() {
                "http://own.test/in" => Some(self.0),
                "https://other.test/in" => Some("https://own.test/back"),
                _ => None,
            };
            let url = Some(request.url.clone());
            self.1.lock().unwrap().push(request);
            Ok(NetResponse {
                status: if to.is_some() { 307 } else { 200 },
                headers: to
                    .map(|to| NetHeader {
                        name: "Location".into(),
                        value: to.into(),
                    })
                    .into_iter()
                    .collect(),
                body: vec![],
                url,
            })
        }
    }

    fn led(to: &'static str, content: bool) -> (HttpResponse, Vec<NetRequest>) {
        let host = Arc::new(Leads(to, Mutex::default()));
        let url = Url::parse("http://own.test/in?secret=made-up-1").unwrap();
        let mut r = HttpRequest::new(if content { Method::Post } else { Method::Get }, url);
        r.set_header("X-Gate", "made-up-2");
        r.body = content.then(|| b"made-up-3".to_vec());
        let transport = ForeignTransport(Arc::<Leads>::clone(&host));
        let answer = futures_executor::block_on(transport.send(r)).unwrap();
        let seen = std::mem::take(&mut *host.1.lock().unwrap());
        (answer, seen)
    }

    /// The host is asked for one address at a time and never follows by itself.
    #[test]
    fn content_leaves_the_host_for_the_own_server_only() {
        let (answer, seen) = led("https://other.test/in", true);
        assert_eq!((answer.status, seen.len()), (307, 1));
        assert!(seen[0].no_redirects);

        let (answer, seen) = led("https://own.test:8920/in", true);
        assert_eq!((answer.status, seen.len()), (200, 2));
        assert_eq!(seen[1].body.as_deref(), Some(&b"made-up-3"[..]));
        assert_eq!((seen[1].headers.len(), seen[1].no_own_headers), (1, false));
        assert_eq!(
            answer.url.map(String::from).as_deref(),
            Some("https://own.test:8920/in")
        );
    }

    /// Leads on by these pairs. Notes what the core asks for, and the own header `X-Gate` as it goes out: a real host puts the
    /// table's value for the address in the place of one of the same name.
    struct Way(
        Vec<(String, String)>,
        Mutex<Vec<(NetRequest, Option<String>)>>,
    );

    #[async_trait::async_trait]
    impl HttpClient for Way {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            let to = self.0.iter().find(|(from, _)| *from == request.url);
            let table = OwnHeaders::of(&Url::parse(&request.url).unwrap());
            let gate = |h: &NetHeader| h.name == "X-Gate";
            let own = table.into_iter().find(|h| h.name == "X-Gate");
            let out = own
                .filter(|_| !request.no_own_headers)
                .map(|h| h.value)
                .or_else(|| Some(request.headers.iter().find(|h| gate(h))?.value.clone()));
            let url = Some(request.url.clone());
            self.1.lock().unwrap().push((request, out));
            Ok(NetResponse {
                status: if to.is_some() { 301 } else { 200 },
                headers: to
                    .map(|(_, to)| NetHeader {
                        name: "Location".into(),
                        value: to.clone(),
                    })
                    .into_iter()
                    .collect(),
                body: vec![],
                url,
            })
        }
    }

    /// Asks `way[0]`, which leads on to each next address. `gate`: the user's own header for that server; `brings`:
    /// the one the request has already. What was asked for, and the header as it went out, address by address.
    fn gated(
        way: &[&str],
        gate: Option<&str>,
        brings: Option<&str>,
    ) -> Vec<(NetRequest, Option<String>)> {
        let first = Url::parse(way[0]).unwrap();
        // The table is the whole process's: every test has a server of its own.
        let own: Vec<_> = gate
            .iter()
            .map(|v| swiftly_jellyfin::OwnHeader::new("X-Gate", v))
            .collect();
        OwnHeaders::set_down(&own, &first.join("/").unwrap());
        let pairs = way.windows(2).map(|w| (w[0].into(), w[1].into())).collect();
        let host = Arc::new(Way(pairs, Mutex::default()));
        let mut r = HttpRequest::new(Method::Get, first.clone());
        r.set_header("Accept", "application/json");
        if let Some(value) = brings {
            r.set_own_header("X-Gate", value);
        }
        let transport = ForeignTransport(Arc::<Way>::clone(&host));
        futures_executor::block_on(transport.send(r)).unwrap();
        OwnHeaders::set_down(&[], &first.join("/").unwrap());
        let seen = std::mem::take(&mut *host.1.lock().unwrap());
        assert_eq!(seen.len(), way.len());
        seen
    }

    fn went_out(seen: &[(NetRequest, Option<String>)]) -> Vec<Option<&str>> {
        seen.iter().map(|(_, gate)| gate.as_deref()).collect()
    }

    /// Seerr at the address of the media server, whose gateway wants a header and sends http on to https.
    #[test]
    fn the_own_header_goes_along_to_https_of_the_own_server() {
        let seen = gated(
            &[
                "http://gate-a.test/api/v1/x",
                "https://gate-a.test/api/v1/x",
            ],
            Some("made-up"),
            None,
        );
        assert_eq!(went_out(&seen), [Some("made-up"); 2]);
    }

    #[test]
    fn another_server_never_gets_the_own_header_nor_does_the_way_back() {
        let seen = gated(
            &[
                "http://gate-b.test/x",
                "https://elsewhere.test/x",
                "http://gate-b.test/y",
            ],
            Some("made-up"),
            None,
        );
        assert_eq!(went_out(&seen), [Some("made-up"), None, None]);
    }

    #[test]
    fn without_an_own_header_the_request_is_as_it_was() {
        let seen = gated(
            &["http://gate-c.test/x", "https://gate-c.test/x"],
            None,
            None,
        );
        for (asked, _) in &seen {
            let names: Vec<_> = asked.headers.iter().map(|h| h.name.as_str()).collect();
            assert_eq!(names, ["Accept"]);
        }
    }

    /// Seerr has an own header of the same name: both addresses get what they got before the core knew the table's.
    #[test]
    fn a_header_the_request_brings_keeps_its_value() {
        let seen = gated(
            &["http://gate-d.test/x", "https://gate-d.test/x"],
            Some("media"),
            Some("seerr"),
        );
        assert_eq!(went_out(&seen), [Some("media"), Some("seerr")]);
        for (asked, _) in &seen {
            let values: Vec<_> = asked
                .headers
                .iter()
                .filter(|h| h.name == "X-Gate")
                .collect();
            assert_eq!(values.len(), 1);
            assert_eq!(values[0].value, "seerr");
        }
    }

    /// Leads on for ever and takes 100 ms for every answer.
    struct Endless(Mutex<usize>);

    #[async_trait::async_trait]
    impl HttpClient for Endless {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            *self.0.lock().unwrap() += 1;
            CoreTimer.sleep(Duration::from_millis(100)).await;
            Ok(NetResponse {
                status: 302,
                headers: vec![NetHeader {
                    name: "Location".into(),
                    value: "/on".into(),
                }],
                body: vec![],
                url: Some(request.url),
            })
        }
    }

    /// The time a request has counts for the whole way, not for every address on it.
    #[test]
    fn the_whole_way_has_one_time_limit() {
        let host = Arc::new(Endless(Mutex::default()));
        let mut r = HttpRequest::new(Method::Get, Url::parse("http://own.test/in").unwrap());
        r.timeout = Some(Duration::from_millis(250));
        let transport = ForeignTransport(Arc::<Endless>::clone(&host));
        let answer = futures_executor::block_on(transport.send(r));
        let timed_out = ErrorKind::Network {
            code: swiftly_net::url_error::TIMED_OUT,
        };
        assert_eq!(answer.map(|a| a.status), Err(timed_out));
        assert!(*host.0.lock().unwrap() <= 3);
    }

    /// The host hears it for every address of the way, and only when the request says so.
    #[test]
    fn the_host_hears_that_its_cookies_stay_out() {
        for wish in [true, false] {
            let host = Arc::new(Leads("https://own.test/in", Mutex::default()));
            let mut r = HttpRequest::new(Method::Post, Url::parse("http://own.test/in").unwrap());
            r.no_stored_cookies = wish;
            r.body = Some(b"made-up".to_vec());
            let transport = ForeignTransport(Arc::<Leads>::clone(&host));
            futures_executor::block_on(transport.send(r)).unwrap();
            let seen = host.1.lock().unwrap();
            assert_eq!(seen.len(), 2);
            assert!(seen.iter().all(|r| r.no_stored_cookies == wish));
        }
    }

    #[test]
    fn after_another_server_the_host_adds_nothing_either() {
        let (answer, seen) = led("https://other.test/in?secret=made-up-1&a=1", false);
        assert_eq!((answer.status, seen.len()), (200, 3));
        assert_eq!(seen[1].url, "https://other.test/in?a=1");
        assert_eq!(seen[2].url, "https://own.test/back");
        for asked in &seen[1..] {
            assert!(asked.headers.is_empty() && asked.no_own_headers && asked.no_redirects);
        }
        assert!(!seen[0].no_own_headers);
    }
}
