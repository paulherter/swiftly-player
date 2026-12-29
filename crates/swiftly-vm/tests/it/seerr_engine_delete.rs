//! "Vom Server löschen" by where the connection goes. Next to Jellyfin or Plex it stays whatever a question does; over a
//! Swiftly Engine it is there only while the Engine lists `wish-delete-files`, whoever answers the requests behind it; and no
//! delete follows a session that moved to an Engine. What counts is what reaches the scripted servers.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use futures_util::FutureExt;
use swiftly_jellyfin::{OwnHeader, ServerKind};
use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, Method, MockTransport, Url,
};
use swiftly_seerr::{
    MoveEnd, MovedSessions, NoCookies, RefusedMoves, SeerrAccess, SeerrClient, SignInKind,
    move_to_engine,
};
use swiftly_vm::{DeletePhase, SeerrDeleteScreen, SeerrHub, TitleMenuKind};

const SYSTEM: &str = "/swiftly/v1/system";
const PLAIN_ENGINE: &str = r#"{"product":"swiftly-engine","features":["requests"]}"#;
const DELETING_ENGINE: &str =
    r#"{"product":"swiftly-engine","features":["requests","wish-delete-files"]}"#;

const ENGINE: &str = "https://engine.test";
const MEDIA: &str = "https://media.test";
const OWN: &str = "https://seerr.test";
/// The Engine takes the account's token as the session, a Seerr signs its own.
const TOKEN: &str = "connect.sid=0123abcd";
const SIGNED: &str = "connect.sid=s%3Aabc.def";

/// What a server says to the question what it is.
#[derive(Clone)]
enum Says {
    Answer(HttpResponse),
    Nothing,
    Hangs,
}

fn says(status: u16, body: &str) -> Says {
    Says::Answer(HttpResponse::new(status, body))
}

/// Every answer that is none: no answer, a server that is starting, a gateway, another server's page.
fn unclear() -> Vec<Says> {
    let mut foreign = HttpResponse::new(200, "<html></html>");
    foreign.elsewhere = true;
    vec![
        Says::Nothing,
        says(503, ""),
        says(401, ""),
        says(403, ""),
        Says::Answer(foreign),
    ]
}

type Hook = Box<dyn FnOnce() + Send>;

struct World {
    /// What each address says to the question; 404 otherwise.
    says: Mutex<Vec<(&'static str, Says)>>,
    /// The requests side, the same behind every address.
    requests: MockTransport,
    sessions: Arc<MovedSessions>,
    /// Runs once when the first delete has been answered.
    after_delete: Mutex<Option<Hook>>,
}

#[derive(Clone)]
struct Net(Arc<World>);

impl HttpTransport for Net {
    async fn send(&self, mut request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let verdict = self
            .0
            .sessions
            .settle(&mut request, std::future::pending)
            .await?;
        let answer = self.0.requests.send(request.clone()).await;
        if request.method == Method::Delete
            && let Some(hook) = self.0.after_delete.lock().unwrap().take()
        {
            hook();
        }
        if !request.url.path().ends_with(SYSTEM) {
            return verdict.of(answer);
        }
        let told = {
            let all = self.0.says.lock().unwrap();
            let at = all
                .iter()
                .find(|(at, _)| request.url.as_str().starts_with(at));
            at.map_or_else(|| says(404, ""), |(_, s)| s.clone())
        };
        match told {
            Says::Answer(answer) => Ok(answer),
            Says::Nothing => Err(ErrorKind::Network { code: -1001 }),
            Says::Hangs => std::future::pending().await,
        }
    }
}

impl Net {
    /// An administrator's requests with one film, also behind the Engine.
    fn new(says: Vec<(&'static str, Says)>) -> Net {
        let session =
            HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=neu; Path=/");
        Net(Arc::new(World {
            says: Mutex::new(says),
            requests: MockTransport::new()
                .route(
                    "auth/me",
                    200,
                    r#"{"id":2,"displayName":"demo","permissions":2}"#,
                )
                .route_response("auth/jellyfin", session)
                .route(
                    "movie/27205",
                    200,
                    r#"{"id":27205,"title":"Inception","mediaInfo":{"id":9,"tmdbId":27205,"status":5}}"#,
                ),
            sessions: Arc::default(),
            after_delete: Mutex::new(None),
        }))
    }

    fn now_says(&self, at: &'static str, what: Says) {
        *self.0.says.lock().unwrap() = vec![(at, what)];
    }

    fn sent(&self, wanted: impl Fn(&HttpRequest) -> bool) -> Vec<String> {
        let all = self.0.requests.requests();
        all.iter()
            .filter(|r| wanted(r))
            .map(|r| r.url.to_string())
            .collect()
    }

    fn deletes(&self) -> Vec<String> {
        self.sent(|r| r.method == Method::Delete)
    }

    fn questions(&self) -> usize {
        self.sent(|r| r.url.path().ends_with(SYSTEM)).len()
    }
}

type Hub = Arc<SeerrHub<Net, NoCookies>>;

/// The account is read; the question of the delete is not asked yet.
fn read(net: &Net, access: SeerrAccess, media: (&str, ServerKind)) -> Hub {
    let client = SeerrClient::new(access, net.clone()).with_sessions(Arc::clone(&net.0.sessions));
    let hub = SeerrHub::new(Some(client), "de".into());
    hub.client().unwrap().set_media_server(media.0, media.1);
    assert_eq!(hub.ensure().now_or_never(), Some(true), "waits for nobody");
    hub
}

fn hub(net: &Net, address: &str, cookie: &str, media: (&str, ServerKind)) -> Hub {
    let hub = read(net, SeerrAccess::new(address, cookie, &[]), media);
    block_on(hub.ask_deletes());
    hub
}

fn at_engine() -> (&'static str, ServerKind) {
    (ENGINE, ServerKind::Swiftly)
}

fn has(hub: &Hub, kind: TitleMenuKind) -> bool {
    hub.title_menu().iter().any(|e| e.kind == kind)
}

fn offers(hub: &Hub) -> bool {
    has(hub, TitleMenuKind::DeleteFromServer)
}

type Screen = Arc<SeerrDeleteScreen<Net, NoCookies>>;

/// The sheet of the film; whether it came up.
fn sheet(hub: &Hub) -> (Screen, bool) {
    let screen = SeerrDeleteScreen::new(Arc::clone(hub), None);
    let info = block_on(screen.prepare("movie".into(), 27205, "Inception".into(), None, None));
    (screen, info.is_some())
}

fn offers_and_runs(hub: &Hub, net: &Net) {
    assert!(offers(hub));
    let (screen, came_up) = sheet(hub);
    assert!(came_up);
    let before = net.deletes().len();
    block_on(screen.run(&[false]));
    assert_eq!(net.deletes().len(), before + 2, "the files, then the title");
}

fn offers_nothing(hub: &Hub, net: &Net) {
    assert!(!offers(hub));
    assert!(has(hub, TitleMenuKind::ReportProblem), "the rest stays");
    let (screen, came_up) = sheet(hub);
    assert!(!came_up);
    block_on(screen.run(&[false]));
    block_on(screen.retry());
    assert!(net.deletes().is_empty());
}

// ---- Jellyfin and Plex ----

#[test]
fn next_to_jellyfin_and_plex_nobody_is_asked_and_nothing_is_lost() {
    for kind in [ServerKind::Jellyfin, ServerKind::Plex, ServerKind::Emby] {
        for answer in unclear().into_iter().chain([Says::Hangs]) {
            let net = Net::new(vec![(OWN, answer.clone()), (MEDIA, answer)]);
            // What the app heard from a Jellyfin; Plex and Emby are none by their kind.
            if kind == ServerKind::Jellyfin {
                net.0.sessions.note_server(MEDIA, false);
            }
            let hub = read(&net, SeerrAccess::new(OWN, SIGNED, &[]), (MEDIA, kind));
            assert!(offers(&hub), "{kind:?}: at once");
            assert_eq!(hub.ask_deletes().now_or_never(), Some(()));
            offers_and_runs(&hub, &net);
            assert_eq!(net.questions(), 0);
        }
    }
}

/// Stored as Jellyfin and not recognised as an Engine: no Engine, whatever becomes of the question.
#[test]
fn a_jellyfin_nobody_has_asked_yet_has_the_delete_from_the_start() {
    for answer in unclear().into_iter().chain([Says::Hangs]) {
        let net = Net::new(vec![(MEDIA, answer.clone()), (OWN, answer.clone())]);
        let access = SeerrAccess::new(OWN, SIGNED, &[]);
        let hub = read(&net, access, (MEDIA, ServerKind::Jellyfin));
        assert!(offers(&hub), "at once");
        let asked = hub.ask_deletes().now_or_never();
        assert_eq!(asked.is_none(), matches!(answer, Says::Hangs));
        assert!(net.questions() > 0 && offers(&hub));
        // The sheet waits for nobody either.
        let screen = SeerrDeleteScreen::new(Arc::clone(&hub), None);
        let sheet = screen.prepare("movie".into(), 27205, "Inception".into(), None, None);
        assert!(sheet.now_or_never().flatten().is_some());
        // A question that hangs ends without an answer after its time.
        *net.0.says.lock().unwrap() = vec![(MEDIA, Says::Nothing), (OWN, Says::Nothing)];
        block_on(screen.run(&[false]));
        assert_eq!(net.deletes().len(), 2);
    }
}

#[test]
fn an_engine_stored_as_jellyfin_loses_the_delete_with_its_first_clear_answer() {
    let jellyfin = (ENGINE, ServerKind::Jellyfin);
    let net = Net::new(vec![(ENGINE, Says::Nothing)]);
    let first = hub(&net, ENGINE, TOKEN, jellyfin);
    assert!(offers(&first));
    let (screen, came_up) = sheet(&first);
    assert!(came_up);
    // It answers while the sheet is open.
    net.now_says(ENGINE, says(200, PLAIN_ENGINE));
    let seen = first.version();
    block_on(screen.run(&[false]));
    assert!(net.deletes().is_empty());
    assert!(!offers(&first) && first.version() > seen);
    // From then on it is known, also when it falls silent, and by the next hub from the start.
    net.now_says(ENGINE, Says::Nothing);
    offers_nothing(&first, &net);
    let access = SeerrAccess::new(ENGINE, TOKEN, &[]);
    assert!(!offers(&read(&net, access, jellyfin)));
    // One that deletes files keeps the entry.
    let net = Net::new(vec![(ENGINE, says(200, DELETING_ENGINE))]);
    offers_and_runs(&hub(&net, ENGINE, TOKEN, jellyfin), &net);
}

/// The Seerr address typed next to a Plex server is the Engine of another account, which the host has stored.
#[test]
fn a_plex_account_whose_seerr_address_is_a_known_engine_deletes_nothing() {
    for answer in [says(200, PLAIN_ENGINE), Says::Nothing] {
        let net = Net::new(vec![(ENGINE, answer)]);
        net.0.sessions.note_server(ENGINE, true);
        let access = SeerrAccess::new(ENGINE, SIGNED, &[]);
        let hub = read(&net, access, (MEDIA, ServerKind::Plex));
        assert!(!offers(&hub), "from the first moment");
        block_on(hub.ask_deletes());
        offers_nothing(&hub, &net);
    }
    // An account of the Engine in front tells it as well.
    let net = Net::new(vec![(ENGINE, says(200, PLAIN_ENGINE))]);
    let _ = read(&net, SeerrAccess::new(OWN, SIGNED, &[]), at_engine());
    let access = SeerrAccess::new(ENGINE, SIGNED, &[]);
    offers_nothing(&read(&net, access, (MEDIA, ServerKind::Plex)), &net);
}

/// The session of the connection goes on at another address: what that one says is not noted for this one.
#[test]
fn the_question_stays_at_its_address_when_the_session_moved() {
    let net = Net::new(vec![
        (ENGINE, says(200, PLAIN_ENGINE)),
        (MEDIA, Says::Nothing),
    ]);
    let old = SeerrAccess::new(OWN, SIGNED, &[]);
    net.0.sessions.keep(&old, &moved(&net));
    let before = net.questions();
    let hub = read(&net, old, (MEDIA, ServerKind::Jellyfin));
    block_on(hub.ask_deletes());
    let mut asked = net
        .sent(|r| r.url.path().ends_with(SYSTEM))
        .split_off(before);
    asked.retain(|u| !u.starts_with(MEDIA));
    assert_eq!(asked, [format!("{OWN}{SYSTEM}")]);
    assert_ne!(net.0.sessions.is_engine(OWN), Some(true));
}

// ---- the Engine ----

#[test]
fn over_an_engine_only_its_feature_brings_the_delete() {
    let net = Net::new(vec![(ENGINE, says(200, PLAIN_ENGINE))]);
    offers_nothing(&hub(&net, ENGINE, TOKEN, at_engine()), &net);
    let net = Net::new(vec![(ENGINE, says(200, DELETING_ENGINE))]);
    offers_and_runs(&hub(&net, ENGINE, TOKEN, at_engine()), &net);
}

#[test]
fn an_engine_gains_the_feature_and_loses_it_while_the_app_runs() {
    let net = Net::new(vec![(ENGINE, says(200, PLAIN_ENGINE))]);
    let hub = hub(&net, ENGINE, TOKEN, at_engine());
    assert!(!offers(&hub));
    net.now_says(ENGINE, says(200, DELETING_ENGINE));
    let seen = hub.version();
    block_on(hub.ask_deletes());
    assert!(offers(&hub));
    assert!(hub.version() > seen, "the pages hear of it");
    let (screen, came_up) = sheet(&hub);
    assert!(came_up);
    // The sheet is open while the Engine goes back.
    net.now_says(ENGINE, says(200, PLAIN_ENGINE));
    block_on(screen.run(&[false]));
    block_on(screen.retry());
    assert!(net.deletes().is_empty());
    assert!(!offers(&hub));
}

#[test]
fn an_unclear_answer_offers_nothing_until_the_next_question() {
    for answer in unclear() {
        // Whatever the session looks like, and also when the Engine's own address seems to know nothing.
        for cookie in [TOKEN, SIGNED] {
            let net = Net::new(vec![(ENGINE, answer.clone())]);
            offers_nothing(&hub(&net, ENGINE, cookie, at_engine()), &net);
        }
        let net = Net::new(vec![(OWN, answer)]);
        let hub = hub(&net, OWN, SIGNED, at_engine());
        assert!(!offers(&hub));
        net.now_says(OWN, says(404, ""));
        block_on(hub.ask_deletes());
        offers_and_runs(&hub, &net);
    }
    let net = Net::new(vec![(ENGINE, says(404, ""))]);
    net.0.sessions.note_server(ENGINE, true);
    offers_nothing(&hub(&net, ENGINE, TOKEN, at_engine()), &net);
}

/// Unclear right after "Löschen": the sheet shows the error it has for this step, and goes on by retry.
#[test]
fn an_unclear_answer_after_the_press_shows_the_error_of_the_step() {
    for chosen in [false, true] {
        let net = Net::new(vec![]);
        let hub = hub(&net, OWN, SIGNED, at_engine());
        let (screen, came_up) = sheet(&hub);
        assert!(came_up);
        net.now_says(OWN, Says::Nothing);
        let info = if chosen {
            block_on(screen.run_chosen())
        } else {
            block_on(screen.run(&[false]))
        };
        assert_eq!(info.phase, DeletePhase::Failed);
        assert!(info.can_retry);
        assert_eq!(
            info.error.as_deref(),
            Some("Radarr oder Sonarr hat die Dateien nicht gelöscht.")
        );
        assert!(net.deletes().is_empty());
        net.now_says(OWN, says(404, ""));
        block_on(screen.retry());
        assert_eq!(net.deletes().len(), 2);
    }
}

/// An answer that fails between two steps holds the delete up; "Erneut versuchen" goes on once the answer is clear again.
#[test]
fn a_delete_held_up_by_an_unclear_answer_goes_on_by_retry() {
    let net = Net::new(vec![]);
    let hub = hub(&net, OWN, SIGNED, at_engine());
    let (screen, came_up) = sheet(&hub);
    assert!(came_up);
    let world = Arc::clone(&net.0);
    *net.0.after_delete.lock().unwrap() = Some(Box::new(move || {
        *world.says.lock().unwrap() = vec![(OWN, Says::Nothing)];
    }));
    assert_eq!(block_on(screen.run(&[false])).phase, DeletePhase::Failed);
    block_on(screen.retry());
    assert_eq!(net.deletes().len(), 1);
    net.now_says(OWN, says(404, ""));
    block_on(screen.retry());
    assert_eq!(net.deletes().len(), 2);
}

#[test]
fn a_seerr_of_ones_own_next_to_an_engine_keeps_the_delete() {
    let net = Net::new(vec![(ENGINE, says(200, PLAIN_ENGINE))]);
    let there_and_back = [
        hub(&net, OWN, SIGNED, at_engine()),
        hub(&net, ENGINE, TOKEN, at_engine()),
        hub(&net, OWN, SIGNED, at_engine()),
    ];
    assert_eq!(there_and_back.each_ref().map(offers), [true, false, true]);
    offers_and_runs(&there_and_back[2], &net);
    assert!(net.deletes().iter().all(|u| u.starts_with(OWN)));
}

#[test]
fn an_api_key_and_a_redirect_to_https_are_answers_like_any_other() {
    let key = OwnHeader {
        name: "X-Api-Key".into(),
        value: "made-up".into(),
    };
    let net = Net::new(vec![(OWN, says(404, ""))]);
    let access = SeerrAccess::new(OWN, "", std::slice::from_ref(&key));
    let hub = read(&net, access, at_engine());
    block_on(hub.ask_deletes());
    offers_and_runs(&hub, &net);
    let unsigned =
        net.sent(|r| r.url.path().ends_with(SYSTEM) && r.header("X-Api-Key") != Some("made-up"));
    assert!(unsigned.is_empty(), "{unsigned:?}");

    let mut led = HttpResponse::new(404, "");
    led.url = Url::parse(&format!("{OWN}{SYSTEM}")).ok();
    let net = Net::new(vec![("http://seerr.test", Says::Answer(led))]);
    let access = SeerrAccess::new("http://seerr.test", SIGNED, &[]);
    let hub = read(&net, access, at_engine());
    block_on(hub.ask_deletes());
    assert!(offers(&hub));
}

#[test]
fn the_hub_is_ready_while_the_question_hangs() {
    let net = Net::new(vec![(OWN, Says::Hangs)]);
    let hub = read(&net, SeerrAccess::new(OWN, SIGNED, &[]), at_engine());
    assert!(hub.available() && hub.info().can_manage_requests);
    assert_eq!(hub.ask_deletes().now_or_never(), None);
    assert!(has(&hub, TitleMenuKind::ReportProblem) && !offers(&hub));
}

// ---- a session that moves to the Engine ----

struct Never;

impl RefusedMoves for Never {
    fn refused_at(&self) -> Option<String> {
        None
    }
    fn remember(&self, _address: &str) {}
}

/// The real move, up to where a host keeps its end.
fn moved(net: &Net) -> MoveEnd {
    let account = || {
        Some(SignInKind::Jellyfin {
            user: "tester".into(),
            password: "made-up".into(),
        })
    };
    let end = block_on(move_to_engine(net, &NoCookies, ENGINE, &Never, account));
    assert!(matches!(end, MoveEnd::Moved(_)), "{end:?}");
    end
}

fn keep(sessions: &MovedSessions, end: &MoveEnd) {
    let deciding = sessions.begin(&SeerrAccess::new(OWN, SIGNED, &[]));
    sessions.note_engine_move(ENGINE, end);
    deciding.end(end);
}

/// The numbers on the sheet are the Seerr's before: not even an Engine that deletes files gets them.
#[test]
fn an_open_sheet_deletes_nothing_after_the_move() {
    for engine in [PLAIN_ENGINE, DELETING_ENGINE] {
        let net = Net::new(vec![(ENGINE, says(200, engine))]);
        let hub = hub(&net, OWN, SIGNED, at_engine());
        let (screen, came_up) = sheet(&hub);
        assert!(came_up);
        keep(&net.0.sessions, &moved(&net));
        assert!(!offers(&hub), "at once, without a question");
        block_on(screen.run(&[false]));
        block_on(screen.run_chosen());
        block_on(screen.retry());
        assert_eq!(net.deletes(), Vec::<String>::new());
    }
}

#[test]
fn a_running_delete_stops_at_the_move_and_does_not_go_on_by_retry() {
    for engine in [PLAIN_ENGINE, DELETING_ENGINE] {
        let net = Net::new(vec![(ENGINE, says(200, engine))]);
        let hub = hub(&net, OWN, SIGNED, at_engine());
        let (screen, came_up) = sheet(&hub);
        assert!(came_up);
        let (sessions, end) = (Arc::clone(&net.0.sessions), moved(&net));
        *net.0.after_delete.lock().unwrap() = Some(Box::new(move || keep(&sessions, &end)));
        assert_eq!(
            block_on(screen.run(&[false])).phase,
            DeletePhase::Failed,
            "the second step did not go out"
        );
        block_on(screen.retry());
        let deletes = net.deletes();
        assert_eq!(deletes.len(), 1, "{deletes:?}");
        assert!(deletes[0].starts_with(OWN), "{deletes:?}");
    }
}

/// Another account came in front: its host closes the sheet.
#[test]
fn a_closed_sheet_takes_no_further_step() {
    let net = Net::new(vec![]);
    let hub = hub(&net, OWN, SIGNED, (MEDIA, ServerKind::Plex));
    let (screen, came_up) = sheet(&hub);
    assert!(came_up);
    let closes = Arc::clone(&screen);
    *net.0.after_delete.lock().unwrap() = Some(Box::new(move || closes.close()));
    block_on(screen.run(&[false]));
    assert_eq!(net.deletes().len(), 1);
}
