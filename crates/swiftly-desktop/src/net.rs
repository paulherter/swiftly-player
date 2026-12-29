//! The transport of the app: the scripted server of the demo or the real network. The screens are written once over
//! this type; `--demo app` keeps the scripted one for the goldens.

use swiftly_jellyfin::OwnHeaders;
use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, MockTransport, ReqwestTransport,
};

/// A blocking HTTP stack the platform provides (Android: `HttpURLConnection` over JNI, so system trust, user CAs and
/// proxies apply). One call is one exchange with one address: a redirect is never followed here, the 3xx comes back as the
/// answer and the core decides (`swiftly_net::follow`). It runs on a blocking thread of the network runtime.
pub trait HostHttp: Send + Sync {
    /// Sends the request and returns the complete answer.
    ///
    /// # Errors
    /// The kind of failure when the request did not get through.
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind>;
}

static HOST_HTTP: std::sync::OnceLock<std::sync::Arc<dyn HostHttp>> = std::sync::OnceLock::new();

/// Registers the platform stack; `Core::open` then uses it instead of reqwest. Called once by the Android shell.
pub fn set_host_http(h: std::sync::Arc<dyn HostHttp>) {
    let _ = HOST_HTTP.set(h);
}

/// The registered platform stack, if any.
pub fn host_http() -> Option<std::sync::Arc<dyn HostHttp>> {
    HOST_HTTP.get().cloned()
}

/// Scripted (demo, goldens) or real (reqwest) network.
pub enum AppTransport {
    /// The scripted server.
    Mock(MockTransport),
    /// reqwest over rustls with the platform certificate verifier. reqwest needs a tokio reactor, so every request
    /// is spawned on this runtime and awaited from whatever executor asked (view model pool, image loader pool).
    Real(ReqwestTransport, tokio::runtime::Handle),
    /// The platform's own stack (`HostHttp`), called on a blocking thread of the runtime.
    Host(std::sync::Arc<dyn HostHttp>, tokio::runtime::Handle),
    /// Another transport whose server's 401 answers are reported (with the token the request carried) to the callback: the
    /// app learns about a revoked token on any page, not only at the start check (u7-5b).
    Watched(Box<AppTransport>, RevokedWatch),
}

/// Called with the access token of a request the server answered with 401.
pub type RevokedWatch = std::sync::Arc<dyn Fn(&str) + Send + Sync>;

/// The approval of a Quick Connect code: its 401 speaks of the code or of Quick Connect itself (Jellyfin: switched off, Engine: a wrong
/// code), so it is no word about the token. When it may be one, the client asks for the user, and that answer counts.
fn asks_about_a_code(request: &HttpRequest) -> bool {
    request
        .url
        .path()
        .to_ascii_lowercase()
        .ends_with("/quickconnect/authorize")
}

/// The access token a request carries (Jellyfin/Emby `Authorization … Token="…"`, `X-Emby-Token`, `X-Plex-Token`).
fn token_of(request: &HttpRequest) -> Option<String> {
    for (name, value) in &request.headers {
        let name = name.to_ascii_lowercase();
        if name == "x-emby-token" || name == "x-plex-token" || name == "x-mediabrowser-token" {
            return Some(value.clone());
        }
        if name == "authorization"
            && let Some(rest) = value.split("Token=\"").nth(1)
            && let Some(t) = rest.split('"').next()
        {
            return Some(t.to_owned());
        }
    }
    None
}

impl HttpTransport for AppTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        self.send_noted(request, true).await
    }
}

/// The hosts whose last request did not get through, how often one of them has answered again since the app began, and
/// how many requests did not get through.
type Silent = (std::collections::BTreeSet<String>, u64, u64);

static SILENT: std::sync::Mutex<Silent> =
    std::sync::Mutex::new((std::collections::BTreeSet::new(), 0, 0));

/// How often a server that was silent has answered again. The app asks its server every few seconds on every page, so a page
/// with nothing left to load learns of the return as well: only its pictures failed meanwhile (F-355).
#[must_use]
pub fn server_returns() -> u64 {
    SILENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .1
}

#[cfg(test)]
thread_local! {
    /// Every host is silent for the test on this thread.
    pub(crate) static AWAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the last request to the host of `address` did not get through. A host nobody asked is not silent.
pub(crate) fn is_silent(address: &str) -> bool {
    #[cfg(test)]
    if AWAY.get() {
        return true;
    }
    let Ok(url) = swiftly_net::Url::parse(address) else {
        return false;
    };
    SILENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .0
        .contains(url.authority())
}

/// How many requests did not get through since the app began: a caller that only hears "no result" compares it before and
/// after to tell a silent server from one that refused.
pub(crate) fn silences() -> u64 {
    SILENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .2
}

/// Notes in `silent` what `answer` says about `host`: any answer at all ends its silence.
fn note_silence(silent: &mut Silent, host: &str, answer: &Result<HttpResponse, ErrorKind>) {
    match answer {
        Ok(_) => {
            if silent.0.remove(host) {
                silent.1 += 1;
            }
        }
        Err(ErrorKind::Network { .. } | ErrorKind::Transport(_)) => {
            silent.0.insert(host.to_owned());
            silent.2 += 1;
        }
        Err(_) => {}
    }
}

impl AppTransport {
    /// Sends `request`. `speaks`: whether it may say that its server is silent or back. A picture does not: one that breaks
    /// off every time would else bring itself back for ever.
    async fn send_noted(
        &self,
        request: HttpRequest,
        speaks: bool,
    ) -> Result<HttpResponse, ErrorKind> {
        match self {
            AppTransport::Watched(inner, watch) => {
                let token = token_of(&request);
                let about_a_code = asks_about_a_code(&request);
                let host = speaks.then(|| request.url.authority().to_owned());
                let answer = inner.send_plain(request).await;
                if let Some(host) = host {
                    let mut silent = SILENT
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    note_silence(&mut silent, &host, &answer);
                }
                if about_a_code && answer.as_ref().is_ok_and(|r| r.status == 401) {
                    return answer;
                }
                note_answer(&answer);
                if let (Ok(r), Some(t)) = (&answer, token)
                    && r.refuses_sign_in()
                {
                    watch(&t);
                }
                answer
            }
            other => other.send_plain(request).await,
        }
    }
}

/// The network of the image loader, which also reads the pictures this device keeps in `dir` (the covers saved beside the
/// downloads): a `file:` address is answered from the disk, so it shows without a server and shares the loader's memory.
/// Nothing outside `dir` is read, whatever an address says.
pub struct SavedPictures {
    /// Where every other address goes.
    pub net: std::sync::Arc<AppTransport>,
    /// The folder with the saved pictures.
    pub dir: std::path::PathBuf,
}

impl HttpTransport for SavedPictures {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        if request.url.scheme() != "file" {
            return self.net.send_noted(request, false).await;
        }
        let bytes = request
            .url
            .to_file_path()
            .ok()
            .filter(|p| p.parent() == Some(self.dir.as_path()))
            .and_then(|p| std::fs::read(p).ok());
        Ok(match bytes {
            Some(bytes) => HttpResponse::new(200, bytes),
            None => HttpResponse::new(404, Vec::<u8>::new()),
        })
    }
}

/// Why the last page request failed (the core's words, `LoadFailure`): the pages that have no rows to show read it for
/// their error text, so a refused token reads "Anmeldung abgelehnt" and not "Server ist abgetaucht" (r12-r8; the
/// desktop pages only kept a flag before). `None` while the last answer was fine.
static LAST_FAILURE: std::sync::Mutex<Option<swiftly_net::ErrorTopic>> =
    std::sync::Mutex::new(None);

/// The failure group of an answer, `Some(None)` for a good one that clears the note, `None` for one that says nothing about
/// the page (a missing image, a 404 on one title).
fn topic_of(answer: &Result<HttpResponse, ErrorKind>) -> Option<Option<swiftly_net::ErrorTopic>> {
    use swiftly_net::ErrorTopic;
    match answer {
        Err(e) => Some(Some(e.topic())),
        Ok(r) if r.refuses_sign_in() => Some(Some(ErrorTopic::Auth)),
        // Another server's 401: the own one has not answered.
        Ok(r) if r.status == 401 => Some(Some(ErrorTopic::Network)),
        Ok(r) if r.status == 403 => Some(Some(ErrorTopic::Forbidden)),
        Ok(r) if r.status >= 500 => Some(Some(ErrorTopic::Server)),
        Ok(r) if (200..300).contains(&r.status) => Some(None),
        Ok(_) => None,
    }
}

fn note_answer(answer: &Result<HttpResponse, ErrorKind>) {
    if let Ok(r) = answer {
        swiftly_net::note_refusal(r);
    }
    if let Some(t) = topic_of(answer) {
        *LAST_FAILURE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = t;
    }
}

/// The cause the pages name when they have nothing to show: unreachable until a request said otherwise.
#[must_use]
pub fn page_failure() -> swiftly_vm::LoadFailure {
    let t = *LAST_FAILURE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    t.map_or(
        swiftly_vm::LoadFailure::Offline,
        swiftly_vm::LoadFailure::from_topic,
    )
}

/// [`swiftly_vm::LoadFailure::copy_at`] for a page that names `server`.
#[must_use]
pub fn failure_copy(failure: swiftly_vm::LoadFailure, server: &str) -> (&'static str, String) {
    failure.copy_at(server, crate::desk::card().address_of(server))
}

/// The heading and sentence of a page's whole-page error for `failure`. The two "does not answer" causes keep the
/// page's own sentence (`own`: "Die Titel kommen gerade nicht an."); a refused sign-in and an unreadable answer use the
/// core's words (`LoadFailure::copy`), because "does it still run?" is the wrong question for them.
#[must_use]
pub fn trouble_words(
    failure: swiftly_vm::LoadFailure,
    own: &str,
    server: &str,
) -> (String, String) {
    use swiftly_vm::{FailKind, LoadFailure};
    let card = crate::desk::card();
    if let Some((title, text)) = card.address_of(server).and_then(|a| failure.start_words(a)) {
        return (title.to_owned(), text.to_owned());
    }
    let args = [server.to_owned().into()];
    match failure {
        LoadFailure::Offline | LoadFailure::Failed(FailKind::Server) => (
            swiftly_l10n::tr("Server ist abgetaucht").to_owned(),
            own.to_owned(),
        ),
        LoadFailure::Failed(FailKind::Forbidden) => {
            let (title, text) = failure.copy(server);
            (title.to_owned(), text)
        }
        LoadFailure::Failed(FailKind::Denied) => (
            swiftly_l10n::tr("Anmeldung abgelehnt").to_owned(),
            swiftly_l10n::t_args(
                "%@ hat die Anmeldung abgelehnt. Wechsel den Server oder melde dich neu an.",
                &args,
            ),
        ),
        LoadFailure::Failed(FailKind::Unreadable) => (
            swiftly_l10n::tr("Antwort unlesbar").to_owned(),
            swiftly_l10n::t_args(
                "%@ hat etwas geschickt, das die App nicht lesen kann. Versuch es gleich nochmal.",
                &args,
            ),
        ),
    }
}

/// [`trouble_words`] for the last failure and the active server; `own` may hold `%@` for the server's name.
#[must_use]
pub fn page_trouble(own: &str) -> (String, String) {
    let server = crate::desk::card().server_name().to_owned();
    let own = own.replace("%@", &server);
    trouble_words(page_failure(), &own, &server)
}

/// The clock of a runtime for a request that is awaited outside of it.
struct OnRuntime<'a>(&'a tokio::runtime::Handle);

impl swiftly_net::Timer for OnRuntime<'_> {
    fn sleep(
        &self,
        duration: std::time::Duration,
    ) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
        let _inside = self.0.enter();
        Box::pin(tokio::time::sleep(duration))
    }
}

impl AppTransport {
    /// Whether an https answer of this address proves whose server it is; without that the way from http to it is followed
    /// without the access (`swiftly_net::follow`).
    pub(crate) fn certificate_counts(&self, url: &swiftly_net::Url) -> bool {
        match self {
            AppTransport::Real(r, _) => r.certificate_counts(url),
            AppTransport::Watched(inner, _) => inner.certificate_counts(url),
            AppTransport::Mock(_) | AppTransport::Host(..) => true,
        }
    }

    /// Whether [`Self::leads_to`] can answer: the scripted server and the platform's own stack cannot.
    pub(crate) fn can_tell_the_way(&self) -> bool {
        match self {
            AppTransport::Real(..) => true,
            AppTransport::Watched(inner, _) => inner.can_tell_the_way(),
            AppTransport::Mock(_) | AppTransport::Host(..) => false,
        }
    }

    /// The address at another server a player would be led to from `url` (`ReqwestTransport::leads_to`); `None` when it stays
    /// at its own, and when nothing was learnt within `limit`.
    pub(crate) async fn leads_to(
        &self,
        url: swiftly_net::Url,
        limit: std::time::Duration,
    ) -> Option<swiftly_net::Url> {
        match self {
            AppTransport::Real(r, _) => r.leads_to(url, limit).await.ok().flatten(),
            AppTransport::Watched(inner, _) => Box::pin(inner.leads_to(url, limit)).await,
            AppTransport::Mock(_) | AppTransport::Host(..) => None,
        }
    }

    /// The three real transports (a watched one wraps one of them, never another watcher).
    async fn send_plain(&self, mut request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        // The user's own headers of this address, for whoever asks there: Seerr behind the gateway of the media server needs
        // them too (as `ForeignTransport` does for the other devices). A value the request brings itself stays.
        for own in OwnHeaders::cleaned(&OwnHeaders::of(&request.url)) {
            if request.header(&own.name).is_none() {
                request.set_own_header(&own.name, &own.value);
            }
        }
        match self {
            AppTransport::Mock(m) => m.send(request).await,
            AppTransport::Real(r, handle) => {
                let r = r.clone();
                handle
                    .spawn(async move { r.send(request).await })
                    .await
                    .unwrap_or(Err(ErrorKind::Cancelled))
            }
            AppTransport::Host(h, handle) => {
                // The platform checks every certificate, so an https answer says whose server it is.
                swiftly_net::follow(
                    request,
                    (&OnRuntime(handle), swiftly_net::WHOLE_WAY),
                    |_| true,
                    |request, _| {
                        let h = std::sync::Arc::clone(h);
                        async move {
                            handle
                                .spawn_blocking(move || h.send(request))
                                .await
                                .unwrap_or(Err(ErrorKind::Cancelled))
                        }
                    },
                )
                .await
            }
            AppTransport::Watched(..) => Err(ErrorKind::Cancelled),
        }
    }
}

#[cfg(test)]
mod failure_tests {
    use super::*;
    use swiftly_net::ErrorTopic;
    use swiftly_vm::{FailKind, LoadFailure};

    fn answer(status: u16) -> Result<HttpResponse, ErrorKind> {
        Ok(HttpResponse {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            url: None,
            elsewhere: false,
        })
    }

    /// F-355: a return is counted once, with the first answer of the host that was silent; another host, a refusal of the
    /// caller and an answer without a silence before it count nothing.
    #[test]
    fn a_server_returns_with_its_first_answer_after_a_silence() {
        let mut silent = Default::default();
        let mut after = |host: &str, a: Result<HttpResponse, ErrorKind>| {
            note_silence(&mut silent, host, &a);
            silent.1
        };
        let lost = || Err(ErrorKind::Network { code: -1005 });
        assert_eq!(after("a:1", answer(200)), 0);
        assert_eq!(after("a:1", Err(ErrorKind::Cancelled)), 0);
        assert_eq!(after("a:1", answer(200)), 0, "nothing was silent");
        assert_eq!(after("a:1", lost()), 0);
        assert_eq!(after("a:1", lost()), 0);
        assert_eq!(after("b:1", answer(200)), 0, "another server");
        assert_eq!(after("a:1", answer(404)), 1, "any answer is a return");
        assert_eq!(after("a:1", answer(200)), 1, "once");
    }

    #[test]
    fn answers_name_the_cause_of_a_page_failure() {
        assert_eq!(topic_of(&answer(401)), Some(Some(ErrorTopic::Auth)));
        let mut other = HttpResponse::new(401, "");
        other.elsewhere = true;
        assert_eq!(topic_of(&Ok(other)), Some(Some(ErrorTopic::Network)));
        assert_eq!(topic_of(&answer(403)), Some(Some(ErrorTopic::Forbidden)));
        assert_eq!(topic_of(&answer(502)), Some(Some(ErrorTopic::Server)));
        assert_eq!(topic_of(&answer(200)), Some(None));
        assert_eq!(
            topic_of(&answer(404)),
            None,
            "one missing image says nothing about the page"
        );
        assert_eq!(
            topic_of(&Err(ErrorKind::Network { code: -1009 })),
            Some(Some(ErrorTopic::Network))
        );
    }

    #[test]
    fn a_refused_token_gets_its_own_words_not_the_server_went_dark() {
        let own = "Der Server antwortet nicht.";
        let denied = LoadFailure::Failed(FailKind::Denied);
        let (t, b) = trouble_words(denied, own, "Plex-Server");
        assert_eq!(t, "Anmeldung abgelehnt");
        assert!(b.contains("Plex-Server") && b.contains("abgelehnt"), "{b}");
        assert_eq!(
            trouble_words(LoadFailure::Offline, own, "x"),
            ("Server ist abgetaucht".to_owned(), own.to_owned())
        );
        assert_eq!(
            trouble_words(LoadFailure::Failed(FailKind::Unreadable), own, "x").0,
            "Antwort unlesbar"
        );
    }
}

#[cfg(test)]
mod host_redirect_tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use swiftly_jellyfin::OwnHeader;
    use swiftly_net::{Method, Url};

    /// Leads `own.test` on to the address it holds and keeps every request.
    struct Leads(&'static str, Mutex<Vec<HttpRequest>>);

    impl HostHttp for Leads {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            let first = request.url.as_str() == "http://own.test/in";
            self.1.lock().unwrap().push(request);
            Ok(if first {
                HttpResponse::new(308, "").with_header("Location", self.0)
            } else {
                HttpResponse::new(200, "{}")
            })
        }
    }

    /// Asks `http://<server>/x` with the user's own header `X-Gate` kept for that server; the first answer leads on to `to`.
    /// `brings`: the value the request has already. The header of every request that went out.
    fn gated(server: &str, to: &str, brings: Option<&str>) -> Vec<Option<String>> {
        struct On(String, Mutex<Vec<Option<String>>>);
        impl HostHttp for On {
            fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
                let mut seen = self.1.lock().unwrap();
                seen.push(request.header("X-Gate").map(str::to_owned));
                Ok(if seen.len() == 1 {
                    HttpResponse::new(301, "").with_header("Location", &self.0)
                } else {
                    HttpResponse::new(200, "{}")
                })
            }
        }
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let base = Url::parse(&format!("http://{server}/")).unwrap();
        // The table is the whole process's: every test has a server of its own.
        OwnHeaders::set_down(&[OwnHeader::new("X-Gate", "made-up")], &base);
        let host = Arc::new(On(to.to_owned(), Mutex::default()));
        let transport = AppTransport::Host(
            Arc::clone(&host) as Arc<dyn HostHttp>,
            runtime.handle().clone(),
        );
        let mut r = HttpRequest::new(Method::Get, base.join("x").unwrap());
        if let Some(value) = brings {
            r.set_own_header("X-Gate", value);
        }
        runtime.block_on(transport.send(r)).unwrap();
        OwnHeaders::set_down(&[], &base);
        let seen = host.1.lock().unwrap().clone();
        assert_eq!(seen.len(), 2);
        seen
    }

    /// Seerr at the address of the media server, whose gateway wants a header and sends http on to https.
    #[test]
    fn a_request_without_it_gets_the_own_header_also_after_the_way_to_https() {
        let seen = gated("desk-a.test", "https://desk-a.test/x", None);
        assert_eq!(
            seen,
            [Some("made-up".to_owned()), Some("made-up".to_owned())]
        );
    }

    #[test]
    fn another_server_never_gets_the_own_header() {
        let seen = gated("desk-b.test", "https://elsewhere.test/x", None);
        assert_eq!(seen, [Some("made-up".to_owned()), None]);
    }

    #[test]
    fn a_header_the_request_brings_keeps_its_value() {
        let seen = gated("desk-c.test", "https://desk-c.test/x", Some("seerr"));
        assert_eq!(seen, [Some("seerr".to_owned()), Some("seerr".to_owned())]);
    }

    /// The platform's own stack is asked for one address at a time; content goes to the own server only.
    #[test]
    fn content_goes_through_the_platform_to_the_own_server_only() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for (to, status, asked) in [
            ("https://other.test/in", 308, 1),
            ("http://own.test:8096/in", 308, 1),
            ("https://own.test:8920/in", 200, 2),
        ] {
            let host = Arc::new(Leads(to, Mutex::default()));
            let transport = AppTransport::Host(
                Arc::clone(&host) as Arc<dyn HostHttp>,
                runtime.handle().clone(),
            );
            let mut r = HttpRequest::new(Method::Post, Url::parse("http://own.test/in").unwrap());
            r.body = Some(b"made-up".to_vec());
            let answer = runtime.block_on(transport.send(r)).unwrap();
            let seen = host.1.lock().unwrap();
            assert_eq!((answer.status, seen.len()), (status, asked), "{to}");
            assert!(seen.iter().all(|r| r.no_redirects), "{to}");
        }
    }

    /// Leads `own.test/in` on to the address it holds, `other.test/way` back to the own server; everything else is a 401.
    struct Refuses(&'static str);

    impl HostHttp for Refuses {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            let to = match request.url.as_str() {
                "http://own.test/in" => self.0,
                "https://other.test/way" => "http://own.test/back",
                _ => return Ok(HttpResponse::new(401, "")),
            };
            Ok(HttpResponse::new(302, "").with_header("Location", to))
        }
    }

    /// Only a 401 of the server asked is reported, also after its own way to https.
    #[test]
    fn a_401_is_reported_when_the_server_asked_gave_it() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for (to, reported) in [
            ("https://other.test/in", 0),
            ("https://other.test/way", 0),
            ("/moved", 1),
            ("https://own.test:8920/in", 1),
        ] {
            let told = Arc::new(Mutex::new(Vec::new()));
            let list = Arc::clone(&told);
            let transport = AppTransport::Watched(
                Box::new(AppTransport::Host(
                    Arc::new(Refuses(to)),
                    runtime.handle().clone(),
                )),
                Arc::new(move |token: &str| list.lock().unwrap().push(token.to_owned())),
            );
            let mut r = HttpRequest::new(Method::Get, Url::parse("http://own.test/in").unwrap());
            r.set_header("X-Emby-Token", "made-up");
            let answer = runtime.block_on(transport.send(r)).unwrap();
            assert_eq!(
                (answer.status, told.lock().unwrap().len()),
                (401, reported),
                "{to}"
            );
        }
    }

    /// A server with one answer to the approval of a code and one to the question for the user.
    struct Approves((u16, &'static str), (u16, &'static str));

    impl HostHttp for Approves {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            let (status, body) = if request.url.path().ends_with("/QuickConnect/Authorize") {
                self.0
            } else {
                self.1
            };
            Ok(HttpResponse::new(status, body))
        }
    }

    /// A wrong code and Quick Connect switched off sign nobody out; a sign-in that ended still does.
    #[test]
    fn a_401_about_a_quick_connect_code_does_not_sign_out() {
        use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (holds, ended) = ((200, r#"{"Id":"u1"}"#), (401, ""));
        let off = ErrorKind::Transport(swiftly_net::TransportReason::QuickConnectDisabled);
        let silent = ErrorKind::Transport(swiftly_net::TransportReason::Other(
            swiftly_l10n::tr("Der Server hat nicht geantwortet.").into(),
        ));
        for (approval, user, error, reported) in [
            ((401, "\"Quick connect is disabled\""), holds, off, 0),
            ((401, ""), holds, ErrorKind::QuickConnectExpired, 0),
            ((404, ""), holds, ErrorKind::QuickConnectExpired, 0),
            ((401, ""), (503, ""), silent, 0),
            (
                (401, ""),
                ended,
                ErrorKind::Http {
                    status: 401,
                    body: Some(String::new()),
                },
                1,
            ),
        ] {
            let told = Arc::new(Mutex::new(Vec::new()));
            let list = Arc::clone(&told);
            let transport = AppTransport::Watched(
                Box::new(AppTransport::Host(
                    Arc::new(Approves(approval, user)),
                    runtime.handle().clone(),
                )),
                Arc::new(move |token: &str| list.lock().unwrap().push(token.to_owned())),
            );
            let base = "http://own.test/jf";
            let client =
                JellyfinClient::new(transport, base, ClientConfig::new("dev", "Test", "1.0"))
                    .unwrap();
            client.set_session(Some(Session {
                access_token: "made-up".into(),
                user_id: "u1".into(),
                user_name: "Test".into(),
                server_url: base.into(),
                kind: ServerKind::Jellyfin,
            }));
            let said = runtime.block_on(client.quick_connect_share("123456"));
            assert_eq!(said, Err(error), "{approval:?} {user:?}");
            assert_eq!(
                told.lock().unwrap().len(),
                reported,
                "{approval:?} {user:?}"
            );
        }
    }

    /// Only the approval itself is about a code, wherever the server lies.
    #[test]
    fn only_the_approval_of_a_code_is_about_a_code() {
        for (address, about) in [
            ("http://own.test/QuickConnect/Authorize?code=123456", true),
            ("http://own.test/jf/quickconnect/authorize?code=1", true),
            ("http://own.test/quickconnect/QuickConnect/Authorize", true),
            ("http://own.test/quickconnect/Users/u1", false),
            (
                "http://own.test/quickconnect/Items?next=/quickconnect/authorize",
                false,
            ),
            ("http://own.test/QuickConnect/Enabled", false),
            ("http://own.test/QuickConnect/Initiate", false),
            ("http://own.test/QuickConnect/Connect?secret=s", false),
        ] {
            let request = HttpRequest::new(Method::Post, Url::parse(address).unwrap());
            assert_eq!(asks_about_a_code(&request), about, "{address}");
        }
    }

    /// Asking for a code goes without a token, so Quick Connect switched off has nobody to sign out.
    #[test]
    fn a_code_asked_for_carries_no_token_to_sign_out() {
        use swiftly_jellyfin::{ClientConfig, JellyfinClient};
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let list = Arc::clone(&told);
        let off = (401, "\"Quick connect is disabled\"");
        let transport = AppTransport::Watched(
            Box::new(AppTransport::Host(
                Arc::new(Approves(off, off)),
                runtime.handle().clone(),
            )),
            Arc::new(move |token: &str| list.lock().unwrap().push(token.to_owned())),
        );
        let config = ClientConfig::new("dev", "Test", "1.0");
        let client = JellyfinClient::new(transport, "http://own.test", config).unwrap();
        assert_eq!(
            runtime.block_on(client.quick_connect_start()).err(),
            Some(ErrorKind::Transport(
                swiftly_net::TransportReason::QuickConnectDisabled
            ))
        );
        assert!(told.lock().unwrap().is_empty());
    }
}
