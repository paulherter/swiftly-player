//! The one place that decides what goes where when a server answers with a redirect. The default transport and every
//! transport of a host (`URLSession`, `HttpURLConnection`) ask one address at a time and leave the way to [`follow`].
//!
//! * At most [`MAX_REDIRECTS`]. 303 turns every request into a GET without content, 301 and 302 only a POST; 307 and 308
//!   keep method and content. A PATCH is never followed.
//! * The own server that sends http on to https keeps the POST at 301 and 302 as well: an account may stay at the http
//!   address, and a playback report that arrives as a GET is none.
//! * Content goes to the own server ([`same_server`]) only, and never from https to http: the 3xx answer is the result then.
//! * One time limit for the whole way: from the first redirect on, what is left of the request's own timeout, or of the
//!   transport's.
//! * Another server gets none of the headers but `Accept`, `Content-Type`, `Range` and `User-Agent`, and the address without
//!   the values the request signed in with ([`SignIn`]). Once the way led there, nothing comes back for the own server either.

use std::future::Future;
use std::pin::pin;
use std::time::{Duration, Instant};

use futures_util::future::{Either, select};
use url::Url;

use crate::sign_in::SignIn;
use crate::{
    ErrorKind, HttpRequest, HttpResponse, HttpStream, Method, Timer, same_server, url_error,
};

/// Most redirects followed for one request.
pub const MAX_REDIRECTS: usize = 10;

/// The time one request may take with everything it is led on to, on a platform whose own limit for one exchange is the same
/// (`timeoutIntervalForResource`, 20 s).
pub const WHOLE_WAY: Duration = Duration::from_secs(20);

/// What one address answered, as far as [`follow`] has to know it.
pub trait HopAnswer {
    /// Status code.
    fn status(&self) -> u16;
    /// The `Location` field.
    fn location(&self) -> Option<&str>;
    /// The address that answered, for a transport that does not name it.
    fn answered_from(&mut self, _url: Url) {}
}

impl HopAnswer for HttpResponse {
    fn status(&self) -> u16 {
        self.status
    }
    fn location(&self) -> Option<&str> {
        self.header("Location")
    }
    fn answered_from(&mut self, url: Url) {
        self.url.get_or_insert(url);
    }
}

impl HopAnswer for HttpStream {
    fn status(&self) -> u16 {
        self.status
    }
    fn location(&self) -> Option<&str> {
        self.header("Location")
    }
    fn answered_from(&mut self, url: Url) {
        self.url.get_or_insert(url);
    }
}

/// Sends `request` and follows redirects by the rules of this module. `ask` sends one request and follows nothing itself
/// (`no_redirects` is set on every request it gets); its second argument says that the way has led over another server: a
/// host that adds the user's own headers adds none then. `vouched`: whether an https answer of an address proves whose
/// server it is ([`same_server`]). `limit`: the clock, and the time for the whole way when the request has none of its own;
/// the first exchange ends by the transport's limits alone.
///
/// # Errors
/// What `ask` answers, `TIMED_OUT` when the time is over on the way, [`ErrorKind::InvalidServerUrl`] for a target that is no http(s) address, `TOO_MANY_REDIRECTS`.
pub async fn follow<A, F>(
    request: HttpRequest,
    limit: (&(dyn Timer + '_), Duration),
    vouched: impl Fn(&Url) -> bool,
    mut ask: impl FnMut(HttpRequest, bool) -> F,
) -> Result<A, ErrorKind>
where
    A: HopAnswer,
    F: Future<Output = Result<A, ErrorKind>>,
{
    let sign_in = SignIn::of(&request);
    let with_content = request.body.is_some();
    let (clock, whole) = limit;
    let whole = request.timeout.unwrap_or(whole);
    let started = Instant::now();
    let timed_out = || ErrorKind::Network {
        code: url_error::TIMED_OUT,
    };
    let mut elsewhere = false;
    let mut current = request;
    for hop in 0..=MAX_REDIRECTS {
        let mut once = current.clone();
        once.no_redirects = true;
        let mut answer = if hop == 0 {
            ask(once, elsewhere).await?
        } else {
            let left = whole.saturating_sub(started.elapsed());
            if left.is_zero() {
                return Err(timed_out());
            }
            if once.timeout.is_some() {
                once.timeout = Some(left);
            }
            match select(pin!(ask(once, elsewhere)), pin!(clock.sleep(left))).await {
                Either::Left((answer, _)) => answer?,
                Either::Right(_) => return Err(timed_out()),
            }
        };
        let status = answer.status();
        let next = matches!(status, 301 | 302 | 303 | 307 | 308)
            .then(|| answer.location().and_then(|l| current.url.join(l).ok()))
            .flatten();
        let Some(mut next) = next.filter(|_| !current.no_redirects) else {
            if hop > 0 {
                answer.answered_from(current.url);
            }
            return Ok(answer);
        };
        let vouched = vouched(&next);
        let own = !elsewhere && same_server(&current.url, &next, vouched);
        // Whoever asked for the 3xx instead of another method ([`HttpRequest::keep_method`]) gets it as ever.
        let to_https = own && current.url.scheme() == "http" && next.scheme() == "https";
        let turns = becomes_get(status, current.method)
            && (status == 303 || current.keep_method || !to_https);
        let leaves_https = current.url.scheme() == "https" && next.scheme() == "http";
        // A sign-in session never turns its POST into a GET, and content stays with the own server.
        if (current.keep_method && turns)
            || current.method == Method::Patch
            || (with_content && leaves_https)
            || (current.body.is_some() && !turns && !own)
        {
            if hop > 0 {
                answer.answered_from(current.url);
            }
            return Ok(answer);
        }
        // Only http(s) targets: a redirect to file:, ftp: and the like is refused outright.
        if !matches!(next.scheme(), "http" | "https") {
            return Err(ErrorKind::InvalidServerUrl);
        }
        if !own {
            elsewhere = true;
            sign_in.leave_out(&mut next);
        }
        current = redirect(current, next, turns, vouched);
    }
    Err(ErrorKind::Network {
        code: url_error::TOO_MANY_REDIRECTS,
    })
}

/// Whether this redirect makes a GET of the request, as `URLSession` and browsers do.
fn becomes_get(status: u16, method: Method) -> bool {
    match status {
        303 => method != Method::Get,
        301 | 302 => method == Method::Post,
        _ => false,
    }
}

/// The request for the redirect target (rules in the module documentation). `drop_body`: it becomes a GET.
fn redirect(mut from: HttpRequest, next: Url, drop_body: bool, vouched: bool) -> HttpRequest {
    if drop_body {
        from.method = Method::Get;
        from.body = None;
    }
    if !same_server(&from.url, &next, vouched) {
        from.headers.retain(|(n, _)| {
            let n = n.to_ascii_lowercase();
            matches!(n.as_str(), "accept" | "range" | "user-agent")
                || (n == "content-type" && from.body.is_some())
        });
    } else if drop_body {
        from.headers
            .retain(|(n, _)| !n.eq_ignore_ascii_case("content-type"));
    }
    from.url = next;
    from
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
        let r = redirect(
            req(Method::Get, "https://a.test/x", false),
            next,
            false,
            true,
        );
        assert!(r.header("Authorization").is_some());
        assert!(r.header("CF-Access-Client-Id").is_some());
    }

    #[test]
    fn other_origin_drops_everything_but_accept() {
        let next = Url::parse("https://b.test/x").expect("url");
        let r = redirect(
            req(Method::Get, "https://a.test/x", false),
            next,
            false,
            true,
        );
        assert_eq!(
            r.headers,
            vec![("Accept".to_string(), "application/json".to_string())]
        );
        // https -> http on the same host counts as another server, too.
        let r = redirect(
            req(Method::Get, "https://a.test/x", false),
            Url::parse("http://a.test/x").expect("url"),
            false,
            true,
        );
        assert!(r.header("Authorization").is_none());
    }

    #[test]
    fn post_becomes_get_on_302_but_not_on_307() {
        let next = Url::parse("https://a.test/y").expect("url");
        let r = redirect(
            req(Method::Post, "https://a.test/x", true),
            next.clone(),
            becomes_get(302, Method::Post),
            true,
        );
        assert_eq!((r.method, r.body.is_none()), (Method::Get, true));
        assert!(r.header("Content-Type").is_none());
        let r = redirect(
            req(Method::Post, "https://a.test/x", true),
            next,
            becomes_get(307, Method::Post),
            true,
        );
        assert_eq!(r.method, Method::Post);
        assert!(r.body.is_some());
    }
}
