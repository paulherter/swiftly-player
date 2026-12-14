//! One `[LiveTV]` log line for every 401 or 403 a Live TV request gets, so a refused token and a
//! missing right can be told apart in the log: method, address path (no query, so no `ApiKey`),
//! status and the first 200 bytes of the answer, credentials blacked out.

use std::future::Future;
use std::sync::Arc;

use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};

/// Where a finished line goes (the platform's log).
pub type LiveLogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// How many bytes of the answer a line carries.
const BODY_BYTES: usize = 200;

/// The line for one refused answer, or `None` for any other status.
pub fn refused_line(request: &HttpRequest, response: &HttpResponse) -> Option<String> {
    if !matches!(response.status, 401 | 403) {
        return None;
    }
    let end = response.body.len().min(BODY_BYTES);
    let body = String::from_utf8_lossy(&response.body[..end]);
    let body = swiftly_support::log_ring::redact(&body)
        .replace(['\n', '\r'], " ");
    Some(format!(
        "[LiveTV] {} {} -> {} · {}",
        request.method.as_str(),
        request.url.path(),
        response.status,
        body
    ))
}

/// A transport that tells `sink` about every 401 and 403 and otherwise changes nothing.
pub struct LiveAccessLog<T> {
    inner: Arc<T>,
    sink: LiveLogSink,
}

impl<T> LiveAccessLog<T> {
    /// Wraps `inner`.
    pub fn new(inner: Arc<T>, sink: LiveLogSink) -> Self {
        Self { inner, sink }
    }
}

impl<T: HttpTransport> HttpTransport for LiveAccessLog<T> {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        let inner = Arc::clone(&self.inner);
        let sink = Arc::clone(&self.sink);
        async move {
            let sent = request.clone();
            let answer = inner.send(request).await;
            if let Ok(response) = &answer
                && let Some(line) = refused_line(&sent, response)
            {
                sink(&line);
            }
            answer
        }
    }
}
