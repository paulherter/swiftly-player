//! The one place that decides what goes where when a server answers with a redirect. The default transport and every
//! transport of a host (`URLSession`, `HttpURLConnection`) ask one address at a time and leave the way to [`follow`].
//!
//! * At most [`MAX_REDIRECTS`]. 303 turns every request into a GET without content, 301 and 302 only a POST; 307 and 308
//!   keep method and content. A PATCH is never followed.
//! * The own server that sends http on to https keeps the POST at 301 and 302 as well: an account may stay at the http
//!   address, and a playback report that arrives as a GET is none. A request with [`HttpRequest::keep_method`] goes along
//!   there too; wherever else its method would change, the 3xx answer is the result.
//! * Content goes to the own server ([`same_server`]) only, and never from https to http: the 3xx answer is the result then.
//! * A request without the transport's cookie store ([`HttpRequest::no_stored_cookies`]) takes along what the own server set on
//!   this way, and the answer names it too. Another server's cookies are never taken over.
//! * One time limit for the whole way: from the first redirect on, what is left of the request's own timeout, or of the
//!   transport's.
//! * Another server gets none of the headers but `Accept`, `Content-Type`, `Range` and `User-Agent`, these with the
//!   app's own value also where the user set an own header of that name, and the address without
//!   the values the request signed in with ([`SignIn`]). Once the way led there, nothing comes back for the own server either,
//!   and the answer says so ([`HttpResponse::elsewhere`]).

use std::future::Future;
use std::pin::pin;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    /// The way led over another server.
    fn led_elsewhere(&mut self) {}
    /// The header fields, where the answer is handed on to whoever asked.
    fn fields(&mut self) -> Option<&mut Vec<(String, String)>> {
        None
    }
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
    fn led_elsewhere(&mut self) {
        self.elsewhere = true;
    }
    fn fields(&mut self) -> Option<&mut Vec<(String, String)>> {
        Some(&mut self.headers)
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
    fn led_elsewhere(&mut self) {
        self.elsewhere = true;
    }
    fn fields(&mut self) -> Option<&mut Vec<(String, String)>> {
        Some(&mut self.headers)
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
    // Only without the store, and only where the request brings no cookie itself.
    let brings = request.header("Cookie").is_some();
    let mut on_the_way = request.no_stored_cookies.then(WayCookies::default);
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
        if let (Some(cookies), Some(fields)) = (&mut on_the_way, answer.fields()) {
            cookies.pass(fields, !elsewhere);
        }
        let status = answer.status();
        let next = matches!(status, 301 | 302 | 303 | 307 | 308)
            .then(|| answer.location().and_then(|l| current.url.join(l).ok()))
            .flatten();
        let Some(mut next) = next.filter(|_| !current.no_redirects) else {
            return Ok(ended(answer, hop, current.url, elsewhere));
        };
        let vouched = vouched(&next);
        let own = !elsewhere && same_server(&current.url, &next, vouched);
        // On its own way to https a POST stays one, so [`HttpRequest::keep_method`] has nothing to refuse there.
        let to_https = own && current.url.scheme() == "http" && next.scheme() == "https";
        let turns = becomes_get(status, current.method) && (status == 303 || !to_https);
        let leaves_https = current.url.scheme() == "https" && next.scheme() == "http";
        // A sign-in session never turns its POST into a GET, and content stays with the own server.
        if (current.keep_method && turns)
            || current.method == Method::Patch
            || (with_content && leaves_https)
            || (current.body.is_some() && !turns && !own)
        {
            return Ok(ended(answer, hop, current.url, elsewhere));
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
        if let Some(cookies) = on_the_way.as_ref().filter(|_| !elsewhere && !brings) {
            match cookies.field(&current.url) {
                Some(field) => current.set_header("Cookie", &field),
                None => current
                    .headers
                    .retain(|(n, _)| !n.eq_ignore_ascii_case("cookie")),
            }
        }
    }
    Err(ErrorKind::Network {
        code: url_error::TOO_MANY_REDIRECTS,
    })
}

/// The answer at the end of the way, `hop` redirects after the first address.
fn ended<A: HopAnswer>(mut answer: A, hop: usize, at: Url, elsewhere: bool) -> A {
    if hop > 0 {
        answer.answered_from(at);
    }
    if elsewhere {
        answer.led_elsewhere();
    }
    answer
}

/// What the own server set on the way of one request: name and whole `Set-Cookie` value, the newer one of a name.
#[derive(Default)]
struct WayCookies(Vec<(String, String)>);

impl WayCookies {
    /// Notes what an answer sets and adds to it what earlier ones set. An answer that is not the own server's, or came after
    /// another one, sets nothing.
    fn pass(&mut self, fields: &mut Vec<(String, String)>, own: bool) {
        let sets = |n: &str| n.eq_ignore_ascii_case("set-cookie");
        if !own {
            fields.retain(|(n, _)| !sets(n));
            return;
        }
        let new: Vec<(String, String)> = fields
            .iter()
            .filter(|(n, _)| sets(n))
            .flat_map(|(_, v)| each_cookie(v))
            .filter_map(|c| Some((c.split_once('=')?.0.trim().to_owned(), c.trim().to_owned())))
            .collect();
        self.0
            .retain(|(name, _)| !new.iter().any(|(n, _)| n == name));
        fields.extend(
            self.0
                .iter()
                .map(|(_, whole)| ("Set-Cookie".to_owned(), whole.clone())),
        );
        self.0
            .extend(new.into_iter().filter(|(_, whole)| !takes_back(whole)));
    }

    /// The `Cookie` field for the next address. A `Secure` one goes over https only.
    fn field(&self, url: &Url) -> Option<String> {
        let pairs: Vec<&str> = self
            .0
            .iter()
            .filter(|(_, whole)| {
                url.scheme() == "https" || !attributes(whole).any(|a| a == "secure")
            })
            .filter_map(|(_, whole)| whole.split(';').next())
            .map(str::trim)
            .collect();
        (!pairs.is_empty()).then(|| pairs.join("; "))
    }
}

/// The attributes of a `Set-Cookie` value, in small letters.
fn attributes(whole: &str) -> impl Iterator<Item = String> + '_ {
    whole
        .split(';')
        .skip(1)
        .map(|a| a.trim().to_ascii_lowercase())
}

/// The server removes the cookie: an empty value, or no time left. `Max-Age` goes before `Expires`; what cannot be read
/// removes nothing.
fn takes_back(whole: &str) -> bool {
    let pair = whole.split(';').next().unwrap_or_default();
    // Only the first `=` parts name and value: a value may end in one itself (Base64).
    let value = pair.split_once('=').map_or("", |(_, v)| v.trim());
    if matches!(value, "" | "\"\"") {
        return true;
    }
    let named = |name: &str| {
        attributes(whole).find_map(|a| {
            let (n, v) = a.split_once('=')?;
            (n.trim() == name).then(|| v.trim().to_owned())
        })
    };
    if let Some(left) = named("max-age").and_then(|v| v.parse::<i64>().ok()) {
        return left <= 0;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    match (named("expires").and_then(|v| seconds(&v)), now) {
        (Some(end), Some(now)) => end <= now,
        _ => false,
    }
}

/// `wed, 01 jan 2031 00:00:00 gmt` (also with `-` in the date) in seconds since 1970.
fn seconds(date: &str) -> Option<i64> {
    const IN_A_DATE: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut parts = date
        .split([' ', ',', '-', ':'])
        .filter(|p| !p.is_empty())
        .skip(1);
    let day: i64 = parts.next()?.parse().ok()?;
    let month = parts.next()?;
    let month = i64::try_from(IN_A_DATE.iter().position(|m| *m == month)?).ok()?;
    let year: i64 = parts.next()?.parse().ok()?;
    let mut clock = || parts.next()?.parse::<i64>().ok();
    let (hours, minutes, secs) = (clock()?, clock()?, clock()?);
    let real = (1601..=9999).contains(&year)
        && (1..=31).contains(&day)
        && [hours, minutes, secs].iter().all(|n| (0..=60).contains(n));
    if !real {
        return None;
    }
    // Years from March on, so the leap day is the last one.
    let (y, m) = if month < 2 {
        (year - 1, month + 10)
    } else {
        (year, month - 2)
    };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 719_469;
    Some(((days * 24 + hours) * 60 + minutes) * 60 + secs)
}

/// The cookies of one `Set-Cookie` field. `URLSession` joins several with a comma, which a date has inside as well: a new
/// cookie starts only where a name and `=` follow.
fn each_cookie(field: &str) -> Vec<&str> {
    let starts = |rest: &str| {
        let head = rest.trim_start().split([';', ',']).next();
        head.and_then(|h| h.split_once('='))
            .is_some_and(|(name, _)| !name.is_empty() && !name.contains([' ', '\t']))
    };
    let mut found = Vec::new();
    let mut from = 0;
    for (at, _) in field.match_indices(',') {
        if starts(&field[at + 1..]) {
            found.push(&field[from..at]);
            from = at + 1;
        }
    }
    found.push(&field[from..]);
    found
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
        from.leave_own_headers();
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

    /// An own header under a name the app uses, too, is for the own server: another one gets the app's value, or none.
    #[test]
    fn an_own_header_never_stands_in_for_the_apps_elsewhere() {
        let go = |r: HttpRequest, to: &str| redirect(r, Url::parse(to).expect("url"), false, true);
        for usual in [None, Some("app/1")] {
            let mut r = HttpRequest::new(Method::Get, Url::parse("https://a.test/x").expect("url"));
            if let Some(usual) = usual {
                r.set_header("User-Agent", usual);
            }
            // Twice, as two layers of the app do.
            r.set_own_header("user-agent", "made-up");
            r.set_own_header("user-agent", "made-up");
            let r = go(r, "https://a.test/y");
            assert_eq!(r.header("User-Agent"), Some("made-up"));
            let r = go(r, "https://b.test/x");
            assert_eq!(r.header("User-Agent"), usual);
            // Back at the own one it stays so.
            assert_eq!(go(r, "https://a.test/z").header("User-Agent"), usual);
        }
        // What the app sets afterwards is its own.
        let mut r = HttpRequest::new(Method::Get, Url::parse("https://a.test/x").expect("url"));
        r.set_own_header("Range", "bytes=1-");
        r.set_header("Range", "bytes=5-");
        assert_eq!(go(r, "https://b.test/x").header("Range"), Some("bytes=5-"));
    }

    /// `URLSession` joins the fields of an answer with commas; a date has one inside.
    #[test]
    fn joined_cookies_come_apart_again() {
        let joined = "gate=1; Path=/; Expires=Wed, 01 Jan 2031 00:00:00 GMT, connect.sid=s%3Aa.b; HttpOnly,x=2";
        assert_eq!(
            each_cookie(joined),
            [
                "gate=1; Path=/; Expires=Wed, 01 Jan 2031 00:00:00 GMT",
                " connect.sid=s%3Aa.b; HttpOnly",
                "x=2"
            ]
        );
    }

    #[test]
    fn a_cookie_taken_back_or_secure_stays_out() {
        let set = |v: &str| vec![("Set-Cookie".to_owned(), v.to_owned())];
        let (http, https) = (
            Url::parse("http://a.test/").expect("url"),
            Url::parse("https://a.test/").expect("url"),
        );
        let mut way = WayCookies::default();
        way.pass(&mut set("a=1, b=2; Secure, c=3"), true);
        assert_eq!(way.field(&http).as_deref(), Some("a=1; c=3"));
        assert_eq!(way.field(&https).as_deref(), Some("a=1; b=2; c=3"));
        way.pass(&mut set("a=; Path=/, c=3; Max-Age=0"), true);
        assert_eq!(way.field(&http), None);
        assert_eq!(way.field(&https).as_deref(), Some("b=2"));
    }

    #[test]
    fn only_an_empty_or_ended_cookie_is_taken_back() {
        for kept in [
            "gate=YWI=",
            "gate=YWI==; Path=/",
            "a==",
            "a=1; Max-Age=60",
            "a=1; Max-Age=60; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
            "a=1; Max-Age=soon",
            "a=1; Expires=Fri, 31 Dec 9999 23:59:59 GMT",
            "a=1; Expires=someday",
        ] {
            assert!(!takes_back(kept), "{kept}");
        }
        for gone in [
            "a=",
            "a= ; Path=/",
            "a=\"\"; Path=/",
            "a=1; Max-Age=0",
            "a=1; max-age=-1",
            "a=1; Max-Age=0; Expires=Fri, 31 Dec 9999 23:59:59 GMT",
            "a=1; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
            "a=1; Expires=Thu, 01-Jan-1970 00:00:01 GMT",
        ] {
            assert!(takes_back(gone), "{gone}");
        }
        // The value goes on along the way, whole.
        let mut way = WayCookies::default();
        let mut set = vec![("Set-Cookie".to_owned(), "gate=YWI=; Path=/".to_owned())];
        way.pass(&mut set, true);
        let url = Url::parse("http://a.test/").expect("url");
        assert_eq!(way.field(&url).as_deref(), Some("gate=YWI="));
    }

    #[test]
    fn a_cookie_date_in_seconds() {
        for (date, expected) in [
            ("thu, 01 jan 1970 00:00:00 gmt", 0),
            ("tue, 29 feb 2000 12:00:00 gmt", 951_825_600),
            ("wed, 01-jan-2031 00:00:00 gmt", 1_924_992_000),
        ] {
            assert_eq!(seconds(date), Some(expected), "{date}");
        }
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
