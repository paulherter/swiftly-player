//! The transport of the app: the scripted server of the demo or the real network. The screens are written once over
//! this type; `--demo app` keeps the scripted one for the goldens.

use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, MockTransport, ReqwestTransport,
};

/// A blocking HTTP stack the platform provides (Android: `HttpURLConnection` over JNI, so system trust, user CAs and
/// proxies apply). One call is one complete exchange; it runs on a blocking thread of the network runtime.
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
    /// Another transport whose 401 answers are reported (with the token the request carried) to the callback: the
    /// app learns about a revoked token on any page, not only at the start check (u7-5b).
    Watched(Box<AppTransport>, RevokedWatch),
}

/// Called with the access token of a request the server answered with 401.
pub type RevokedWatch = std::sync::Arc<dyn Fn(&str) + Send + Sync>;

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
                let host = speaks.then(|| request.url.authority().to_owned());
                let answer = inner.send_plain(request).await;
                if let Some(host) = host {
                    let mut silent = SILENT
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    note_silence(&mut silent, &host, &answer);
                }
                note_answer(&answer);
                if let (Ok(r), Some(t)) = (&answer, token)
                    && r.status == 401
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
        Ok(r) if r.status == 401 => Some(Some(ErrorTopic::Auth)),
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

impl AppTransport {
    /// The three real transports (a watched one wraps one of them, never another watcher).
    async fn send_plain(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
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
                let h = std::sync::Arc::clone(h);
                handle
                    .spawn_blocking(move || h.send(request))
                    .await
                    .unwrap_or(Err(ErrorKind::Cancelled))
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
