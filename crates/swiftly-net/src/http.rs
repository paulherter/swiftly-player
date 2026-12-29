use std::pin::Pin;
use std::time::Duration;

use futures_util::{Stream, StreamExt};
use url::Url;

use crate::{ErrorKind, TransportReason};

/// HTTP method; only the ones the clients use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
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

impl Method {
    /// The method name as sent on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Patch => "PATCH",
        }
    }
}

/// A request. Headers keep their insertion order; names compare case-insensitively.
#[derive(Clone, PartialEq)]
pub struct HttpRequest {
    /// Method.
    pub method: Method,
    /// Complete address including the query string.
    pub url: Url,
    /// Header fields in the order they were set.
    pub headers: Vec<(String, String)>,
    /// Body, if any.
    pub body: Option<Vec<u8>>,
    /// Overrides the transport's timeouts for this one request (address check).
    pub timeout: Option<Duration>,
    /// Refuse a redirect that would change the method (a POST turned into a GET by a 301/302/303):
    /// the 3xx answer then comes back as the result instead of a misleading answer from the target
    /// (`KeepPostRedirects`, Seerr sign-in). The own server's 301 or 302 from http to https changes no method
    /// (`follow`), so the request goes on there with its content.
    pub keep_method: bool,
    /// Follow no redirect at all: any 3xx is the result. For a request whose content is meant for one service only
    /// (a proof of purchase).
    pub no_redirects: bool,
    /// Neither send nor keep a cookie of the transport's own store. What the own server sets on the way of this request goes
    /// along on that way and stands in the answer ([`follow`](crate::follow)). For a sign-in: the session belongs to the
    /// person who signs in, and the app keeps it itself.
    pub no_stored_cookies: bool,
    /// The user's own headers among `headers` ([`Self::set_own_header`]): the name, and what the app itself says there.
    pub(crate) own: Vec<(String, Option<String>)>,
}

/// `Debug` never shows the body, secret headers (`Authorization`, cookies, tokens) or secret query values.
impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(n, v)| (n.as_str(), crate::redact::header_value(n, v)))
            .collect();
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &crate::redact::url(&self.url))
            .field("headers", &headers)
            .field("body_len", &self.body.as_ref().map(Vec::len))
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl HttpRequest {
    /// A request without headers or body.
    pub fn new(method: Method, url: Url) -> Self {
        Self {
            method,
            url,
            headers: Vec::new(),
            body: None,
            timeout: None,
            keep_method: false,
            no_redirects: false,
            no_stored_cookies: false,
            own: Vec::new(),
        }
    }

    /// Sets one of the user's own headers. It is for the own server only: another one gets what the app itself says under that
    /// name (`User-Agent`), if anything ([`follow`](crate::follow)).
    pub fn set_own_header(&mut self, name: &str, value: &str) {
        let known = self
            .own
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(name));
        let usual = match known {
            // Set twice: the first time knew what the app says.
            Some(at) => self.own.remove(at).1,
            None => self.header(name).map(str::to_owned),
        };
        self.set_header(name, value);
        self.own.push((name.to_owned(), usual));
    }

    /// Takes the user's own headers out and puts back what the app itself says under their names.
    pub(crate) fn leave_own_headers(&mut self) {
        for (name, usual) in std::mem::take(&mut self.own) {
            self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(&name));
            if let Some(usual) = usual {
                self.headers.push((name, usual));
            }
        }
    }

    /// Sets a header, replacing an earlier one of the same name
    /// (`URLRequest.setValue(_:forHTTPHeaderField:)`).
    pub fn set_header(&mut self, name: &str, value: &str) {
        self.own.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        if let Some(slot) = self
            .headers
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            slot.1 = value.to_string();
        } else {
            self.headers.push((name.to_string(), value.to_string()));
        }
    }

    /// The value of a header, name compared case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A complete answer.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Status code.
    pub status: u16,
    /// Header fields.
    pub headers: Vec<(String, String)>,
    /// Body.
    pub body: Vec<u8>,
    /// The address that finally answered (after redirects).
    pub url: Option<Url>,
    /// The way led over another server than the one asked, also when it came back: from there on the sign-in was not sent.
    /// Set by [`follow`](crate::follow); a transport that asks one address says `false`.
    pub elsewhere: bool,
}

/// `Debug` shows the body size only (bodies carry tokens on sign-in) and masks secret headers (`Set-Cookie`).
impl std::fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(n, v)| (n.as_str(), crate::redact::header_value(n, v)))
            .collect();
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers", &headers)
            .field("body_len", &self.body.len())
            .field("url", &self.url.as_ref().map(crate::redact::url))
            .field("elsewhere", &self.elsewhere)
            .finish()
    }
}

impl HttpResponse {
    /// An answer with a status and a body and no headers.
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.into(),
            url: None,
            elsewhere: false,
        }
    }

    /// Adds a header (builder style).
    #[must_use]
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// The value of a header, name compared case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// `200..300`.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The server asked refuses the sign-in. A 401 at the end of a way over another server says nothing about it.
    pub fn refuses_sign_in(&self) -> bool {
        self.status == 401 && !self.elsewhere
    }

    /// This answer, as far as it is one of the server asked. After a way over another server ([`Self::elsewhere`]) a call
    /// that changes something is neither done nor refused, and a status in `refusals` refuses nothing: the server asked has
    /// not answered.
    ///
    /// # Errors
    /// [`TransportReason::NoHttpResponse`], or [`TransportReason::LoginPage`] when it is one.
    pub fn of_server(self, method: Method, refusals: &[u16]) -> Result<Self, ErrorKind> {
        if !self.elsewhere || (method == Method::Get && !refusals.contains(&self.status)) {
            return Ok(self);
        }
        Err(ErrorKind::Transport(if self.is_login_page() {
            TransportReason::LoginPage
        } else {
            TransportReason::NoHttpResponse
        }))
    }

    /// The first `n` bytes as UTF-8 text, `None` if they are not valid UTF-8
    /// (Swift: `String(data: data.prefix(n), encoding: .utf8)`).
    pub fn text_prefix(&self, n: usize) -> Option<String> {
        let end = self.body.len().min(n);
        std::str::from_utf8(&self.body[..end])
            .ok()
            .map(str::to_string)
    }

    /// An answer whose `Content-Type` starts with `text/html`: a gateway in front of
    /// the server answered, not the server (`OwnHeaders.loginPage`, OwnHeaders.swift).
    pub fn is_login_page(&self) -> bool {
        self.header("Content-Type")
            .is_some_and(|t| t.to_lowercase().starts_with("text/html"))
    }
}

/// The body of a streamed answer: chunks as they arrive. Dropping it ends the transfer.
pub type BodyStream = Pin<Box<dyn Stream<Item = Result<Vec<u8>, ErrorKind>> + Send>>;

/// An answer whose body is still on its way: status and headers are here, the body comes chunk by chunk
/// (a server transcode, which has no end to wait for). Dropping the value cancels the transfer.
pub struct HttpStream {
    /// Status code.
    pub status: u16,
    /// Header fields.
    pub headers: Vec<(String, String)>,
    /// The address that finally answered (after redirects).
    pub url: Option<Url>,
    /// The way to this answer led over another server; as [`HttpResponse::elsewhere`].
    pub elsewhere: bool,
    /// The body, chunk by chunk.
    pub body: BodyStream,
}

impl std::fmt::Debug for HttpStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpStream")
            .field("status", &self.status)
            .field("url", &self.url.as_ref().map(crate::redact::url))
            .finish_non_exhaustive()
    }
}

impl HttpStream {
    /// A complete answer as a stream of one chunk (what a transport without streaming delivers).
    pub fn from_response(response: HttpResponse) -> Self {
        let HttpResponse {
            status,
            headers,
            body,
            url,
            elsewhere,
        } = response;
        let chunks: Vec<Result<Vec<u8>, ErrorKind>> = if body.is_empty() {
            Vec::new()
        } else {
            vec![Ok(body)]
        };
        Self {
            status,
            headers,
            url,
            elsewhere,
            body: futures_util::stream::iter(chunks).boxed(),
        }
    }

    /// The value of a header, name compared case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The next chunk; `None` at the end of the body. Safe to drop while waiting (a later call goes on).
    pub async fn next_chunk(&mut self) -> Option<Result<Vec<u8>, ErrorKind>> {
        self.body.next().await
    }
}
