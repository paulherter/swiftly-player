//! HTTP implemented by the host (URLSession on Apple), so the Apple binary carries no TLS stack.
//! The host gets plain records and answers with a record or an [`HttpFailure`]; this file maps
//! them to `swiftly-net` types.

use std::sync::Arc;

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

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
    /// Follow no redirect at all and return the 3xx answer (a proof of purchase goes to one service only).
    #[uniffi(default = false)]
    pub no_redirects: bool,
}

/// The complete answer. Redirects are followed by the host (unless the request says otherwise); `url` is the final address.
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
    /// Sends the request, follows redirects, returns the complete answer.
    async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure>;
}

/// [`HttpTransport`] over the host's [`HttpClient`].
#[derive(Clone)]
pub struct ForeignTransport(pub(crate) Arc<dyn HttpClient>);

impl HttpTransport for ForeignTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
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
        self.moved
            .settle(&mut request, || CoreTimer.sleep(swiftly_seerr::MOVE_WAIT))
            .await?;
        if request.timeout.is_some() {
            // A request with its own short timeout is a probe (address check, Plex connection
            // race): it is answered as given, not retried.
            let options = RequestOptions {
                retry: false,
                ..RequestOptions::with_priority(swiftly_net::Priority::Visible)
            };
            self.layer.send_with(request, options).await
        } else {
            self.layer.send(request).await
        }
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
}
