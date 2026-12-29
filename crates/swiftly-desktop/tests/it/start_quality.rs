//! A film starts in the quality chosen in the settings, not only after a change in the player: the server is asked with
//! that limit. "Always original" stays without one, and the server's own choice counts before the device-wide one. An account
//! that may not have video converted gets the original, and the limit never keeps a title from starting.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::live_play::{PlayRequest, Prepared};
use swiftly_desktop::player_host::PlanAsk;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::{ErrorKind, HttpRequest, MockTransport};
use swiftly_playback::device_profile::DEFAULT_MAX_BITRATE;
use swiftly_settings::{KeyValueStore, Value};

const ADDRESS: &str = "http://home.test:8096";
const PLEX_MOVIE: &str = include_str!("../../../swiftly-plex/tests/fixtures/movie.json");

fn core(tag: &str, mock: MockTransport, account: Account) -> Core {
    let dir = std::env::temp_dir().join(format!("start-quality-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core =
        swiftly_desktop::store::open_in_config_dir(&dir, || Core::open_with(Some(mock))).unwrap();
    let kind = account.session.kind;
    save_bundles(
        &*core.secrets,
        &ServerBundles::new(vec![(kind, AccountBundle::new(account))], kind),
    );
    core
}

fn session(kind: ServerKind, url: &str) -> Session {
    Session {
        access_token: "tok".into(),
        user_id: "u1".into(),
        user_name: "demo".into(),
        server_url: url.into(),
        kind,
    }
}

fn press(core: &Core, request: PlayRequest) -> Result<Prepared, String> {
    core.prepare_play(&core.account().unwrap(), request)
        .0
        .recv_timeout(Duration::from_secs(20))
        .unwrap()
}

fn from_the_start(id: &str) -> PlayRequest {
    PlayRequest {
        item_id: id.into(),
        since: 0.0,
        source_id: None,
    }
}

/// What the server was asked while the title `id` started.
fn start(core: &Core, id: &str) -> Vec<HttpRequest> {
    let done = press(core, from_the_start(id));
    assert!(done.is_ok(), "{:?}", done.err());
    requests(core)
}

/// What the server was asked so far.
fn requests(core: &Core) -> Vec<HttpRequest> {
    let mut net = &*core.net;
    while let swiftly_desktop::net::AppTransport::Watched(inner, _) = net {
        net = inner;
    }
    match net {
        swiftly_desktop::net::AppTransport::Mock(m) => m.requests(),
        _ => Vec::new(),
    }
}

const FILM: &str = r#"{"Id":"f1","Name":"Film","Type":"Movie","RunTimeTicks":72000000000}"#;
const PLAN: &str = r#"{"PlaySessionId":"s1","MediaSources":[{"Id":"f1","Container":"mkv","SupportsDirectPlay":true,"SupportsDirectStream":true,"SupportsTranscoding":true,"RunTimeTicks":72000000000,"MediaStreams":[{"Index":0,"Type":"Video","Codec":"h264"},{"Index":1,"Type":"Audio","Codec":"aac"}]}]}"#;
const MAY: &str = r#"{"Id":"u1","Policy":{"EnableVideoPlaybackTranscoding":true}}"#;
const MAY_NOT: &str = r#"{"Id":"u1","Policy":{"EnableVideoPlaybackTranscoding":false}}"#;
/// The account's answer does not name the right.
const SILENT: &str = r#"{"Id":"u1"}"#;
const UNLIMITED: (i64, i64) = (DEFAULT_MAX_BITRATE, DEFAULT_MAX_BITRATE);
const EIGHT: (i64, i64) = (8_000_000, 8_000_000);

/// A Jellyfin server with one film, what it says about the account and its answers to the play questions, in turn.
fn film(tag: &str, user: &str, plans: &[&str], settings: &[(String, Value)]) -> Core {
    let mut mock = MockTransport::new()
        .route("/Items/f1", 200, FILM)
        .route("/Users/u1", 200, user);
    for plan in plans {
        mock = mock.route("/Items/f1/PlaybackInfo", 200, plan);
    }
    let core = core(
        tag,
        mock,
        Account::new(session(ServerKind::Jellyfin, ADDRESS)),
    );
    for (key, value) in settings {
        core.settings.set(key, value.clone()).unwrap();
    }
    core
}

/// 8 Mbit/s, chosen for this server.
fn eight() -> Vec<(String, Value)> {
    vec![
        (own("immerDirectPlay"), Value::Bool(false)),
        (own("bitratenGrenze"), Value::Int(8)),
    ]
}

fn is_plan(r: &HttpRequest) -> bool {
    r.url.path().ends_with("/PlaybackInfo")
}

fn bodies(all: &[HttpRequest]) -> Vec<serde_json::Value> {
    all.iter()
        .filter(|r| is_plan(r))
        .map(|r| serde_json::from_slice(r.body.as_deref().unwrap()).unwrap())
        .collect()
}

/// The limits of all play questions, in order.
fn asked_limits(all: &[HttpRequest]) -> Vec<(i64, i64)> {
    bodies(all).iter().map(limits).collect()
}

/// Whether the account's right was asked for before the first play question.
fn right_first(all: &[HttpRequest]) -> bool {
    all.iter()
        .take_while(|r| !is_plan(r))
        .any(|r| r.url.path().ends_with("/Users/u1"))
}

/// The body of the play question a Jellyfin start sends, with these settings.
fn asked(tag: &str, settings: &[(String, Value)]) -> serde_json::Value {
    let all = start(&film(tag, SILENT, &[PLAN], settings), "f1");
    let mut asks = bodies(&all);
    assert_eq!(asks.len(), 1, "one play question");
    asks.remove(0)
}

/// The limit of the question and the one of the profile inside it.
fn limits(body: &serde_json::Value) -> (i64, i64) {
    (
        body["MaxStreamingBitrate"].as_i64().unwrap(),
        body["DeviceProfile"]["MaxStreamingBitrate"]
            .as_i64()
            .unwrap(),
    )
}

fn own(name: &str) -> String {
    swiftly_settings::server_key(name, &swiftly_settings::jellyfin_server(ADDRESS))
}

#[test]
fn a_film_starts_with_the_chosen_limit() {
    let body = asked(
        "limit",
        &[
            (own("immerDirectPlay"), Value::Bool(false)),
            (own("bitratenGrenze"), Value::Int(8)),
        ],
    );
    assert_eq!(limits(&body), EIGHT);
}

#[test]
fn always_original_starts_without_a_limit() {
    let body = asked(
        "original",
        &[
            (own("immerDirectPlay"), Value::Bool(true)),
            (own("bitratenGrenze"), Value::Int(8)),
        ],
    );
    assert_eq!(limits(&body), UNLIMITED);
}

#[test]
fn a_start_without_a_choice_asks_as_before() {
    let body = asked("nothing", &[]);
    assert_eq!(limits(&body), UNLIMITED);
    // "Automatic" is no limit either.
    let automatic = asked(
        "automatic",
        &[
            (own("immerDirectPlay"), Value::Bool(false)),
            (own("bitratenGrenze"), Value::Int(0)),
        ],
    );
    assert_eq!(automatic, body);
}

#[test]
fn the_servers_own_limit_counts_before_the_device_wide_one() {
    let wide = [
        ("immerDirectPlay".to_owned(), Value::Bool(false)),
        ("bitratenGrenze".to_owned(), Value::Int(20)),
    ];
    assert_eq!(limits(&asked("wide", &wide)), (20_000_000, 20_000_000));
    let mut both = wide.to_vec();
    both.push((own("bitratenGrenze"), Value::Int(8)));
    assert_eq!(limits(&asked("both", &both)), EIGHT);
}

#[test]
fn an_account_that_may_not_convert_starts_with_the_original() {
    let all = start(&film("may-not", MAY_NOT, &[PLAN], &eight()), "f1");
    assert!(right_first(&all));
    assert_eq!(asked_limits(&all), [UNLIMITED]);
}

#[test]
fn an_account_that_may_convert_starts_with_the_limit() {
    let all = start(&film("may", MAY, &[PLAN], &eight()), "f1");
    assert_eq!(asked_limits(&all), [EIGHT]);
}

#[test]
fn a_start_without_a_limit_does_not_wait_for_the_right() {
    let mut original = eight();
    original[0].1 = Value::Bool(true);
    for (tag, settings) in [("free", Vec::new()), ("free-original", original)] {
        let all = start(&film(tag, MAY_NOT, &[PLAN], &settings), "f1");
        assert!(!right_first(&all), "{tag}");
        assert_eq!(asked_limits(&all), [UNLIMITED], "{tag}");
    }
}

#[test]
fn a_known_right_is_not_asked_for_again() {
    // The server would say the opposite now: only what was learned before can explain the question.
    let core = film("known", MAY, &[PLAN], &eight());
    let key = core.account().unwrap().key();
    core.convert_rights.learn(&key, Some(false));
    let all = start(&core, "f1");
    assert!(!right_first(&all));
    assert_eq!(asked_limits(&all), [UNLIMITED]);
}

#[test]
fn the_right_belongs_to_one_account() {
    let core = film("person", MAY, &[PLAN], &eight());
    core.convert_rights.learn("someone else", Some(false));
    let all = start(&core, "f1");
    assert!(right_first(&all));
    assert_eq!(asked_limits(&all), [EIGHT]);
    // Changing over asks anew.
    let account = core.account().unwrap();
    assert_eq!(core.convert_rights.get(&account.key()), Some(true));
    core.convert_rights.forget(&account.key());
    assert_eq!(core.convert_rights.get(&account.key()), None);
}

#[test]
fn a_limit_without_a_file_asks_once_more_without_it() {
    for (tag, none) in ["none", "none-code", "none-allowed"].iter().zip(NOTHING) {
        let all = start(&film(tag, SILENT, &[none, PLAN], &eight()), "f1");
        assert_eq!(asked_limits(&all), [EIGHT, UNLIMITED], "{tag}");
    }
}

/// The answers that name nothing to play: no version, the server's word for it, and a version it allows no way to play.
const NOTHING: [&str; 3] = [
    r#"{"MediaSources":[]}"#,
    r#"{"MediaSources":[],"ErrorCode":"NoCompatibleStream"}"#,
    r#"{"MediaSources":[{"Id":"f1","Container":"mkv","SupportsDirectPlay":false,"SupportsDirectStream":false,"SupportsTranscoding":false}],"ErrorCode":"NotAllowed"}"#,
];

#[test]
fn a_start_asks_without_the_limit_once_at_most() {
    for none in &NOTHING[..2] {
        let core = film("once", SILENT, &[none], &eight());
        let said = press(&core, from_the_start("f1")).err();
        assert_eq!(asked_limits(&requests(&core)), [EIGHT, UNLIMITED]);
        // The sentence is the one of a start without a limit.
        let free = film("once-free", SILENT, &[none], &[]);
        assert!(said.is_some());
        assert_eq!(said, press(&free, from_the_start("f1")).err());
        assert_eq!(asked_limits(&requests(&free)), [UNLIMITED]);
    }
}

/// A question that failed says nothing about the limit: no second one, and the sentence stays the one of today.
#[test]
fn a_failed_question_is_not_asked_again_without_the_limit() {
    let broken = |tag: &str, settings: &[(String, Value)], answer: &Broken| {
        let mock = MockTransport::new()
            .route("/Items/f1", 200, FILM)
            .route("/Users/u1", 200, MAY);
        let mock = match answer {
            Broken::Status(code) => mock.route("/Items/f1/PlaybackInfo", *code, "{}"),
            Broken::Net(kind) => mock.route_error("/Items/f1/PlaybackInfo", kind.clone()),
            Broken::Refused(body) => mock.route("/Items/f1/PlaybackInfo", 200, body),
        };
        let core = core(
            tag,
            mock,
            Account::new(session(ServerKind::Jellyfin, ADDRESS)),
        );
        for (key, value) in settings {
            core.settings.set(key, value.clone()).unwrap();
        }
        let said = press(&core, from_the_start("f1")).err();
        (said, asked_limits(&requests(&core)))
    };
    for (name, answer) in [
        ("401", Broken::Status(401)),
        ("500", Broken::Status(500)),
        ("503", Broken::Status(503)),
        ("timeout", Broken::Net(ErrorKind::Network { code: -1001 })),
        ("net", Broken::Net(ErrorKind::Network { code: -1004 })),
        (
            "refused",
            Broken::Refused(r#"{"MediaSources":[],"ErrorCode":"RateLimitExceeded"}"#),
        ),
    ] {
        let (said, asked) = broken(&format!("broken-{name}"), &eight(), &answer);
        let (today, before) = broken(&format!("broken-{name}-free"), &[], &answer);
        assert!(said.is_some(), "{name}");
        assert_eq!(said, today, "{name}");
        assert!(asked.iter().all(|l| *l == EIGHT), "{name}: {asked:?}");
        assert_eq!(asked.len(), before.len(), "{name}");
    }
}

enum Broken {
    Status(u16),
    Net(ErrorKind),
    Refused(&'static str),
}

const TWO_VERSIONS: &str = r#"{"PlaySessionId":"s1","MediaSources":[{"Id":"v1","Container":"mkv","SupportsDirectPlay":true,"MediaStreams":[{"Index":0,"Type":"Video","Codec":"h264"}]},{"Id":"v2","Container":"mkv","SupportsDirectPlay":true,"DefaultAudioStreamIndex":2,"DefaultSubtitleStreamIndex":3,"MediaStreams":[{"Index":0,"Type":"Video","Codec":"h264"},{"Index":1,"Type":"Audio","Codec":"aac","Language":"eng"},{"Index":2,"Type":"Audio","Codec":"aac","Language":"ger"},{"Index":3,"Type":"Subtitle","Codec":"subrip","Language":"ger"}]}]}"#;

/// The second question is the first one but for the limit, and what starts is what a start without a limit gives:
/// position, version, audio track and subtitle.
#[test]
fn asking_without_the_limit_changes_nothing_else() {
    let run = |tag: &str, plans: &[&str], settings: &[(String, Value)]| {
        let core = film(tag, SILENT, plans, settings);
        let done = press(
            &core,
            PlayRequest {
                since: 1234.0,
                source_id: Some("v2".into()),
                ..from_the_start("f1")
            },
        )
        .unwrap();
        let ready = done.ready().unwrap();
        let started = (
            ready.start_at(),
            ready.spec().plan.media_source_id.clone(),
            ready.spec().audio_index,
            ready.spec().subtitle_index,
        );
        (
            started,
            ready.extra().without_limit,
            bodies(&requests(&core)),
        )
    };
    let (free, free_mark, free_asks) = run("same-free", &[TWO_VERSIONS], &[]);
    assert_eq!(free.0, 1234.0);
    assert_eq!(free.1.as_deref(), Some("v2"));
    assert_eq!(free.2, Some(2));
    assert!(!free_mark);
    let (again, mark, asks) = run("same-again", &[NOTHING[0], TWO_VERSIONS], &eight());
    assert_eq!(again, free);
    assert!(mark, "the player is told");
    assert_eq!(asks.len(), 2);
    assert_eq!(limits(&asks[0]), EIGHT);
    assert_eq!(asks[1], free_asks[0]);
    let mut first = asks[0].clone();
    for key in ["MaxStreamingBitrate", "MaxStaticBitrate"] {
        for at in ["", "/DeviceProfile"] {
            let from = free_asks[0].pointer(at).and_then(|v| v.get(key)).cloned();
            if let (Some(v), Some(to)) = (from, first.pointer_mut(at).and_then(|o| o.get_mut(key)))
            {
                *to = v;
            }
        }
    }
    assert_eq!(first, asks[1], "only the limit differs");
}

/// It counts for that start alone: the stored limit stays, and the next title is asked with it again.
#[test]
fn the_next_title_is_asked_with_the_limit_again() {
    let core = film("alone", SILENT, &[NOTHING[0], PLAN], &eight());
    start(&core, "f1");
    assert_eq!(
        core.settings.get(&own("bitratenGrenze")),
        Some(Value::Int(8))
    );
    assert_eq!(
        core.settings.get(&own("immerDirectPlay")),
        Some(Value::Bool(false))
    );
    let planner = core.planner(&core.account().unwrap());
    let done = planner
        .plan(PlanAsk {
            id: "f1".into(),
            since: 0.0,
            from_card: false,
            reload: false,
            subtitle: None,
            source_id: None,
            quality: planner.quality(),
        })
        .0
        .recv_timeout(Duration::from_secs(20))
        .unwrap();
    assert!(!done.unwrap().extra.unwrap().without_limit);
    assert_eq!(asked_limits(&requests(&core)), [EIGHT, UNLIMITED, EIGHT]);
}

/// The next episode and one picked in the player go through the planner, which follows the same rule.
#[test]
fn the_players_next_title_follows_the_same_rule() {
    let next = |tag: &str, user: &str, plans: &[&str], ahead: bool| {
        let core = film(tag, user, plans, &eight());
        let planner = core.planner(&core.account().unwrap());
        let ask = PlanAsk {
            id: "f1".into(),
            since: 0.0,
            from_card: false,
            reload: false,
            subtitle: None,
            source_id: None,
            quality: planner.quality(),
        };
        if ahead {
            planner.prepare_next(ask.clone());
        }
        let done = planner
            .plan(ask)
            .0
            .recv_timeout(Duration::from_secs(20))
            .unwrap();
        assert!(done.is_ok(), "{tag}: {:?}", done.err());
        asked_limits(&requests(&core))
    };
    let none = r#"{"MediaSources":[]}"#;
    for ahead in [false, true] {
        let tag = |t: &str| format!("next-{t}-{ahead}");
        assert_eq!(next(&tag("no"), MAY_NOT, &[PLAN], ahead), [UNLIMITED]);
        assert_eq!(next(&tag("yes"), MAY, &[PLAN], ahead), [EIGHT]);
        assert_eq!(
            next(&tag("none"), SILENT, &[none, PLAN], ahead),
            [EIGHT, UNLIMITED]
        );
    }
}

/// Reads one request whole: its first line and its body.
fn read_request(s: &mut std::net::TcpStream) -> (String, String) {
    let (mut all, mut buf) = (Vec::new(), [0u8; 4096]);
    loop {
        let n = s.read(&mut buf).unwrap_or(0);
        all.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&all).to_string();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let length = head
            .lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.trim().parse().ok())
            .unwrap_or(0);
        if n == 0 || (text.contains("\r\n\r\n") && body.len() >= length) {
            let line = text.lines().next().unwrap_or_default().to_owned();
            return (line, body.to_owned());
        }
    }
}

/// A server that never answers for the account: the start waits two seconds at most, then asks with the limit.
#[test]
fn a_right_that_never_comes_does_not_hold_the_start_up() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", l.local_addr().unwrap());
    let plans: Arc<Mutex<Vec<(Instant, String)>>> = Arc::default();
    let seen = Arc::clone(&plans);
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let seen = Arc::clone(&seen);
            std::thread::spawn(move || {
                let (line, body) = read_request(&mut s);
                if line.contains("/Users/u1") {
                    std::thread::sleep(Duration::from_secs(30));
                    return;
                }
                let answer = if line.contains("/PlaybackInfo") {
                    seen.lock().unwrap().push((Instant::now(), body));
                    PLAN
                } else if line.contains("/Items/f1") {
                    FILM
                } else {
                    r#"{"Items":[]}"#
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            });
        }
    });
    let dir = std::env::temp_dir().join(format!("start-quality-silent-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core = swiftly_desktop::store::open_in_config_dir(&dir, || Core::open_with(None)).unwrap();
    save_bundles(
        &*core.secrets,
        &ServerBundles::new(
            vec![(
                ServerKind::Jellyfin,
                AccountBundle::new(Account::new(session(ServerKind::Jellyfin, &address))),
            )],
            ServerKind::Jellyfin,
        ),
    );
    core.settings
        .set("immerDirectPlay", Value::Bool(false))
        .unwrap();
    core.settings.set("bitratenGrenze", Value::Int(8)).unwrap();
    let pressed = Instant::now();
    let _ = start(&core, "f1");
    let plans = plans.lock().unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!(limits(&serde_json::from_str(&plans[0].1).unwrap()), EIGHT);
    let waited = plans[0].0 - pressed;
    assert!(waited >= Duration::from_millis(1900), "{waited:?}");
    assert!(waited < Duration::from_secs(6), "{waited:?}");
}

/// Plex plays the file itself and is never asked with a limit: a stored one changes no request. A guard only: no change
/// to `prepare_play` alone turns it red.
#[test]
fn a_plex_start_asks_the_same_with_a_stored_limit() {
    let run = |tag: &str, settings: &[(&str, Value)]| {
        let mut account = Account::new(session(ServerKind::Plex, "https://plex.example.test"));
        account.plex = Some(
            serde_json::from_value(serde_json::json!({ "machineIdentifier": "machine-1", "serverName": "Home", "accountToken": "tok" }))
                .unwrap(),
        );
        let mock = MockTransport::new().route("/library/metadata/1", 200, PLEX_MOVIE);
        let core = core(tag, mock, account);
        for (key, value) in settings {
            core.settings.set(key, value.clone()).unwrap();
        }
        let mut lines: Vec<_> = start(&core, "1")
            .iter()
            .map(|r| format!("{:?} {}", r.method, r.url.path()))
            .collect();
        lines.sort();
        lines
    };
    let plain = run("plex-plain", &[]);
    assert!(!plain.is_empty());
    let limited = run(
        "plex-limit",
        &[
            ("immerDirectPlay", Value::Bool(false)),
            ("bitratenGrenze", Value::Int(8)),
        ],
    );
    assert_eq!(limited, plain);
}
