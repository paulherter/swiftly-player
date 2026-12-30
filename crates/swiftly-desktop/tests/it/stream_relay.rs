//! What the player opens at a server with own headers: film, subtitles and playlists come through, the values reach the own
//! server and no one else, and the player never sees them.
//! Real local services (127.0.0.1); values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use swiftly_desktop::stream_relay;
use swiftly_jellyfin::{OwnHeader, OwnHeaders};
use swiftly_net::{TlsOptions, Url};
use swiftly_playback::engine::{
    EngineLoad, ExternalSubtitle, PipCmd, PlaybackEngine, SubtitleRoute,
};
use swiftly_rules::buffer_level::BufferLevel;

use crate::local_services::{Service, reply};

const FILM: &str = "the film, whole and in order";
/// With commas: a list of headers joined by them would fall apart.
const GATE: &str = "made-up, with,commas";

/// An engine that only keeps what it was given to open.
#[derive(Default)]
struct Keeps(Mutex<Option<EngineLoad>>);

impl PlaybackEngine for Keeps {
    fn live_edge(&self) {}
    fn load(&self, request: EngineLoad) {
        *self.0.lock().unwrap() = Some(request);
    }
    fn play(&self) {}
    fn pause(&self) {}
    fn seek(&self, _seconds: f64) {}
    fn set_rate(&self, _tempo: f32) {}
    fn set_volume(&self, _percent: u8) {}
    fn set_audio_delay(&self, _milliseconds: i32) {}
    fn select_audio(&self, _server_index: i32) -> bool {
        true
    }
    fn select_subtitle(&self, _server_index: i32) -> SubtitleRoute {
        SubtitleRoute::Cues
    }
    fn set_fill(&self, _on: bool) {}
    fn place(&self, _rect: swiftly_playback::engine::Rect) {}
    fn stop(&self, _reset_display: bool) {}
    fn pip(&self, _command: PipCmd) {}
}

/// What the engine behind the app's own one is given for `url`; the relay lives as long as the first value.
fn opened(url: &str, subtitle: Option<&str>) -> (Arc<dyn PlaybackEngine>, EngineLoad) {
    opened_with(url, subtitle, &TlsOptions::default())
}

fn opened_with(
    url: &str,
    subtitle: Option<&str>,
    tls: &TlsOptions,
) -> (Arc<dyn PlaybackEngine>, EngineLoad) {
    let keeps = Arc::new(Keeps::default());
    let engine = stream_relay::in_front_of(Arc::clone(&keeps) as Arc<dyn PlaybackEngine>, tls);
    loaded(engine, &keeps, url, subtitle)
}

/// The same with the switch on: an address that carries a sign-in goes through the relay.
fn opened_by_sign_in(url: &str, subtitle: Option<&str>) -> (Arc<dyn PlaybackEngine>, EngineLoad) {
    let keeps = Arc::new(Keeps::default());
    let engine = stream_relay::in_front_of_with(
        Arc::clone(&keeps) as Arc<dyn PlaybackEngine>,
        &TlsOptions::default(),
        true,
    );
    loaded(engine, &keeps, url, subtitle)
}

fn loaded(
    engine: Arc<dyn PlaybackEngine>,
    keeps: &Keeps,
    url: &str,
    subtitle: Option<&str>,
) -> (Arc<dyn PlaybackEngine>, EngineLoad) {
    engine.load(EngineLoad {
        url: url.to_owned(),
        headers: Vec::new(),
        start: None,
        audio_server_index: None,
        subtitle_server_index: -1,
        external_subtitles: subtitle
            .map(|s| ExternalSubtitle {
                url: s.to_owned(),
                name: None,
                language: None,
                is_forced: false,
                format_hint: None,
            })
            .into_iter()
            .collect(),
        software_decode: false,
        buffer_level: BufferLevel::Normal,
        frame_rate_match: false,
        live: None,
    });
    let given = keeps.0.lock().unwrap().take().expect("loaded");
    (engine, given)
}

/// The own server behind a gate; without the header it answers 403.
fn guarded(answer: impl Fn(&str) -> String + Send + 'static) -> (Service, String) {
    let own = Service::http(move |request| {
        if header(request, "x-gate").as_deref() == Some(GATE) {
            answer(request)
        } else {
            reply("403 Forbidden", "", "")
        }
    });
    let base = format!("http://127.0.0.1:{}", own.port);
    OwnHeaders::set_down(
        &[OwnHeader::new("X-Gate", GATE)],
        &Url::parse(&base).unwrap(),
    );
    (own, base)
}

fn header(message: &str, name: &str) -> Option<String> {
    message.lines().find_map(|line| {
        let (n, v) = line.split_once(':')?;
        n.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
    })
}

fn film(request: &str) -> String {
    let from = header(request, "range").and_then(|r| {
        r.strip_prefix("bytes=")?
            .trim_end_matches('-')
            .parse::<usize>()
            .ok()
    });
    match from {
        Some(from) => reply(
            "206 Partial Content",
            &format!(
                "Content-Range: bytes {from}-{}/{}\r\n",
                FILM.len() - 1,
                FILM.len()
            ),
            &FILM[from..],
        ),
        None => reply("200 OK", "", FILM),
    }
}

fn path_of(request: &str) -> &str {
    request.split_whitespace().nth(1).unwrap_or_default()
}

/// Asks for `url` as the player does: head and body as they come.
fn ask(url: &str, method: &str, more: &str) -> (String, String) {
    let url = Url::parse(url).unwrap();
    let mut s = TcpStream::connect((url.host_str().unwrap(), url.port().unwrap())).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    let target = format!("{}{query}", url.path());
    write!(
        s,
        "{method} {target} HTTP/1.1\r\nHost: x\r\nUser-Agent: player\r\n{more}Connection: close\r\n\r\n"
    )
    .unwrap();
    let mut all = String::new();
    s.read_to_string(&mut all).unwrap();
    let (head, body) = all.split_once("\r\n\r\n").expect("a whole head");
    (head.to_owned(), body.to_owned())
}

fn get(url: &str) -> (String, String) {
    ask(url, "GET", "")
}

#[test]
fn the_film_comes_through_and_the_player_never_sees_the_values() {
    let (own, base) = guarded(film);
    let (_engine, given) = opened(&format!("{base}/film.mkv?static=true"), None);
    assert_eq!(given.headers, Vec::new());
    assert!(!given.url.contains("made-up"));
    assert!(
        given.url.ends_with("/film.mkv?static=true"),
        "the format is read off the name"
    );
    let (head, body) = get(&given.url);
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    assert_eq!(body, FILM);
    let (head, body) = ask(&given.url, "GET", "Range: bytes=9-\r\n");
    assert!(head.starts_with("HTTP/1.1 206 "), "{head}");
    assert_eq!(header(&head, "content-range").unwrap(), "bytes 9-27/28");
    assert_eq!(body, &FILM[9..]);
    assert_eq!(own.seen().len(), 2);
    assert_eq!(header(&own.seen()[1], "user-agent").unwrap(), "player");
}

#[test]
fn a_server_without_own_headers_is_opened_as_ever() {
    for url in [
        "http://shows.invalid:8096/film.mkv?b=a+b%2f&api_key=made-up",
        "/films/a film.mkv",
        "C:\\films\\film.mkv",
    ] {
        let (_engine, given) = opened(url, Some(url));
        assert_eq!(given.url, url);
        assert_eq!(given.external_subtitles[0].url, url);
    }
}

/// Switched on: what signs in by its address goes through the app, everything else as ever. Another server gets the range
/// and not the sign-in.
#[test]
fn switched_on_an_address_with_a_sign_in_goes_through() {
    let other = Service::http(film);
    let to = format!("http://localhost:{}/there", other.port);
    let own = Service::http(move |request| match path_of(request) {
        p if p.starts_with("/moved") => {
            let query = p.split_once('?').map_or("", |(_, q)| q);
            reply("302 Found", &format!("Location: {to}?{query}\r\n"), "")
        }
        _ => film(request),
    });
    let base = format!("http://127.0.0.1:{}", own.port);
    let film_at = format!("{base}/film.mkv?static=true&ApiKey=made-up-1");
    let (_engine, given) = opened_by_sign_in(&film_at, Some(&format!("{base}/3.srt")));
    assert_ne!(
        Url::parse(&given.url).unwrap().port(),
        Some(own.port),
        "through the app"
    );
    let (head, body) = ask(&given.url, "GET", "Range: bytes=9-\r\n");
    assert!(head.starts_with("HTTP/1.1 206 "), "{head}");
    assert_eq!(body, &FILM[9..]);
    assert_eq!(
        path_of(&own.seen()[0]),
        "/film.mkv?static=true&ApiKey=made-up-1"
    );
    assert_eq!(
        given.external_subtitles[0].url,
        format!("{base}/3.srt"),
        "without a sign-in: as it is"
    );

    let (_engine, given) =
        opened_by_sign_in(&format!("{base}/moved.mkv?a=1&ApiKey=made-up-1"), None);
    let (head, body) = ask(&given.url, "GET", "Range: bytes=9-\r\n");
    assert!(head.starts_with("HTTP/1.1 206 "), "{head}");
    assert_eq!(body, &FILM[9..]);
    assert_eq!(path_of(&other.seen()[0]), "/there?a=1");
}

/// Switched on: everything the own server names of its own goes through, with a sign-in or without; a signed address elsewhere
/// stays as it is.
#[test]
fn switched_on_a_playlist_leads_its_own_pieces_through() {
    let elsewhere = "http://ads.invalid/ad.ts?token=made-up-2";
    let own = Service::http(move |request| match path_of(request) {
        "/live/main.m3u8?ApiKey=made-up-1" => reply(
            "200 OK",
            "",
            &format!("#EXTM3U\na.ts?ApiKey=made-up-1\nb.m3u8\n{elsewhere}\n"),
        ),
        // A playlist below the first one, asked for without a sign-in, that names one.
        "/live/b.m3u8" => reply("200 OK", "", "#EXTM3U\nc.ts?ApiKey=made-up-1\n"),
        path => reply("200 OK", "", &format!("piece {path}")),
    });
    let base = format!("http://127.0.0.1:{}", own.port);
    let (_engine, given) =
        opened_by_sign_in(&format!("{base}/live/main.m3u8?ApiKey=made-up-1"), None);
    let at = Url::parse(&given.url).unwrap();
    let list = get(&given.url).1;
    let rows: Vec<&str> = list.lines().collect();
    let piece = at.join(rows[1]).unwrap();
    assert_eq!(piece.port(), at.port(), "through the app");
    assert_eq!(get(piece.as_str()).1, "piece /live/a.ts?ApiKey=made-up-1");
    assert_eq!(rows[3], elsewhere);
    let below = at.join(rows[2]).unwrap();
    assert_eq!(below.port(), at.port(), "through the app");
    let list = get(below.as_str()).1;
    let piece = below.join(list.lines().nth(1).unwrap()).unwrap();
    assert_eq!(piece.port(), at.port(), "through the app");
    assert_eq!(get(piece.as_str()).1, "piece /live/c.ts?ApiKey=made-up-1");
}

/// The own server names an address elsewhere and puts the sign-in there, too: it is left out, everything else stays.
#[test]
fn a_playlist_gives_no_sign_in_to_another_server() {
    let there = "http://ads.invalid/ad.ts?a=b+c%2f";
    let own = Service::http(move |_| {
        reply(
            "200 OK",
            "",
            &format!("#EXTM3U\n{there}&ApiKey=made-up-1&z=1\n"),
        )
    });
    let base = format!("http://127.0.0.1:{}", own.port);
    let (_engine, given) = opened_by_sign_in(&format!("{base}/main.m3u8?ApiKey=made-up-1"), None);
    let list = get(&given.url).1;
    assert_eq!(list.lines().nth(1).unwrap(), format!("{there}&z=1"));
}

/// The film is open, and only a later request is led to another server: that one gets the range and nothing else.
#[test]
fn a_redirect_in_the_middle_of_the_film() {
    let other = Service::http(film);
    let to = format!("http://localhost:{}/there", other.port);
    let (own, base) = guarded(move |request| match header(request, "range") {
        Some(_) => {
            let query = path_of(request).split_once('?').map_or("", |(_, q)| q);
            reply("302 Found", &format!("Location: {to}?{query}\r\n"), "")
        }
        None => film(request),
    });
    let (_engine, given) = opened(&format!("{base}/film.mkv?a=1&api_key=made-up-1"), None);
    assert_eq!(get(&given.url).1, FILM);
    assert_eq!(ask(&given.url, "GET", "Range: bytes=9-\r\n").1, &FILM[9..]);
    assert!(
        own.seen()
            .iter()
            .all(|r| header(r, "x-gate").as_deref() == Some(GATE))
    );
    let seen = &other.seen()[0];
    assert_eq!(path_of(seen), "/there?a=1");
    assert_eq!(header(seen, "range").unwrap(), "bytes=9-");
    for name in ["x-gate", "cookie", "authorization", "referer"] {
        assert_eq!(header(seen, name), None, "{name}");
    }
}

#[test]
fn subtitles_come_through() {
    let (_own, base) = guarded(|_| reply("200 OK", "", "1\n00:00:01,000 --> 00:00:02,000\nHi\n"));
    let (_engine, given) = opened(&format!("{base}/film.mkv"), Some(&format!("{base}/3.srt")));
    let (head, body) = get(&given.external_subtitles[0].url);
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    assert!(body.contains("Hi"));
}

#[test]
fn another_server_gets_the_range_and_nothing_else() {
    let other = Service::http(film);
    let to = format!(
        "http://localhost:{}/there?api_key=made-up-1&a=1",
        other.port
    );
    let (own, base) = guarded(move |_| reply("302 Found", &format!("Location: {to}\r\n"), ""));
    let (_engine, given) = opened(&format!("{base}/film.mkv?api_key=made-up-1"), None);
    let (head, body) = ask(&given.url, "GET", "Range: bytes=9-\r\n");
    assert!(head.starts_with("HTTP/1.1 206 "), "{head}");
    assert_eq!(body, &FILM[9..]);
    assert_eq!(own.seen().len(), 1);
    let seen = &other.seen()[0];
    assert_eq!(path_of(seen), "/there?a=1");
    assert_eq!(header(seen, "range").unwrap(), "bytes=9-");
    assert_eq!(header(seen, "x-gate"), None);
}

/// An own header under a name the player uses, too: the own server gets the user's value, another one the player's.
#[test]
fn another_server_gets_the_name_of_the_player() {
    let other = Service::http(film);
    let to = format!("http://localhost:{}/there", other.port);
    let (own, base) = guarded(move |_| reply("302 Found", &format!("Location: {to}\r\n"), ""));
    OwnHeaders::set_down(
        &[
            OwnHeader::new("X-Gate", GATE),
            OwnHeader::new("user-agent", "made-up-agent"),
        ],
        &Url::parse(&base).unwrap(),
    );
    let (_engine, given) = opened(&format!("{base}/film.mkv"), None);
    assert_eq!(get(&given.url).1, FILM);
    assert_eq!(
        header(&own.seen()[0], "user-agent").unwrap(),
        "made-up-agent"
    );
    assert_eq!(header(&other.seen()[0], "user-agent").unwrap(), "player");
}

/// Every address in a playlist leads to where its piece is: those of the own server through the gate, the others straight.
#[test]
fn a_playlist_and_everything_in_it_comes_through() {
    let other = Service::http(|_| reply("200 OK", "", "from elsewhere"));
    let elsewhere = format!("http://localhost:{}/ad.ts", other.port);
    let there = elsewhere.clone();
    let base_of_list = Arc::new(Mutex::new(String::new()));
    let own_base = Arc::clone(&base_of_list);
    let (_own, base) = guarded(move |request| match path_of(request) {
        "/live/main.m3u8?x=1" => reply(
            "200 OK",
            "",
            &format!(
                "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"/key\"\nnext/a.ts\n/root/b.ts\n{}/c.ts?y=2\n{there}\n",
                own_base.lock().unwrap()
            ),
        ),
        path => reply("200 OK", "", &format!("piece {path}")),
    });
    base_of_list.lock().unwrap().clone_from(&base);
    let (_engine, given) = opened(&format!("{base}/live/main.m3u8?x=1"), None);
    // The player asks with a range for everything, a playlist too.
    let (head, list) = ask(&given.url, "GET", "Range: bytes=0-\r\n");
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    let at = Url::parse(&given.url).unwrap();
    let rows: Vec<&str> = list.lines().collect();
    let piece = |row: &str| get(at.join(row).unwrap().as_str()).1;
    let key = rows[1].split('"').nth(1).unwrap();
    assert_eq!(piece(key), "piece /key");
    assert_eq!(piece(rows[2]), "piece /live/next/a.ts");
    assert_eq!(piece(rows[3]), "piece /root/b.ts");
    assert_eq!(piece(rows[4]), "piece /c.ts?y=2");
    assert_eq!(rows[5], elsewhere, "not through the app");
    assert!(!list.contains("made-up"));
}

/// The playlist itself lies on another server: its short addresses mean that one.
#[test]
fn a_playlist_from_another_server_keeps_its_place() {
    let other = Service::http(|request| match path_of(request) {
        "/cdn/main.m3u8" => reply(
            "200 OK",
            "",
            "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\na.ts\n/b.ts\n",
        ),
        path => reply("200 OK", "", &format!("piece {path}")),
    });
    let to = format!("http://localhost:{}/cdn/main.m3u8", other.port);
    let (_own, base) = guarded(move |_| reply("302 Found", &format!("Location: {to}\r\n"), ""));
    let (_engine, given) = opened(&format!("{base}/live/main.m3u8"), None);
    let list = get(&given.url).1;
    let at = Url::parse(&given.url).unwrap();
    let rows: Vec<&str> = list.lines().collect();
    let piece = |row: &str| get(at.join(row).unwrap().as_str()).1;
    assert_eq!(
        piece(rows[1].split('"').nth(1).unwrap()),
        "piece /cdn/init.mp4"
    );
    assert_eq!(piece(rows[2]), "piece /cdn/a.ts");
    assert_eq!(piece(rows[3]), "piece /b.ts");
    assert!(other.seen().iter().all(|r| header(r, "x-gate").is_none()));
}

/// A playlist from another server may name the own one: the player opens that itself, and the values stay here.
#[test]
fn a_playlist_from_another_server_opens_nothing_at_the_own_one() {
    let named = Arc::new(Mutex::new(String::new()));
    let at_own = Arc::clone(&named);
    let other = Service::http(move |_| {
        let own = at_own.lock().unwrap();
        reply("200 OK", "", &format!("#EXTM3U\n{own}/private/a.ts\n"))
    });
    let to = format!("http://localhost:{}/main.m3u8", other.port);
    let (_own, base) = guarded(move |_| reply("302 Found", &format!("Location: {to}\r\n"), ""));
    named.lock().unwrap().clone_from(&base);
    let (_engine, given) = opened(&format!("{base}/main.m3u8"), None);
    let list = get(&given.url).1;
    assert_eq!(
        list.lines().nth(1).unwrap(),
        format!("{base}/private/a.ts"),
        "not through the app"
    );
}

/// The same when neither its type nor its name says that it is a playlist: it is known by its beginning. Of a part of one
/// nothing goes to the player, as it cannot be rewritten.
#[test]
fn a_playlist_without_a_type_or_a_name_is_one_all_the_same() {
    let named = Arc::new(Mutex::new(String::new()));
    let at_own = Arc::clone(&named);
    let other = Service::http(move |request| {
        let own = at_own.lock().unwrap();
        let list = format!("\u{feff}\r\n#EXTM3U\n{own}/private/a.ts\nb.ts\n");
        let kind = "Content-Type: application/octet-stream\r\n";
        let whole = list.len();
        match header(request, "range").as_deref() {
            Some("bytes=0-") => {
                let part = format!("{kind}Content-Range: bytes 0-{}/{whole}\r\n", whole - 1);
                reply("206 Partial Content", &part, &list)
            }
            Some(_) => {
                let part = format!("{kind}Content-Range: bytes 0-19/{whole}\r\n");
                reply("206 Partial Content", &part, &list[..20])
            }
            None => reply("200 OK", kind, &list),
        }
    });
    let there = format!("http://localhost:{}", other.port);
    let to = format!("{there}/watch");
    let (_own, base) = guarded(move |_| reply("302 Found", &format!("Location: {to}\r\n"), ""));
    named.lock().unwrap().clone_from(&base);
    let (_engine, given) = opened(&format!("{base}/film"), None);
    for range in ["", "Range: bytes=0-\r\n"] {
        let (head, list) = ask(&given.url, "GET", range);
        assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
        assert_eq!(
            header(&head, "content-length"),
            Some(list.len().to_string())
        );
        assert!(list.starts_with("\r\n#EXTM3U\n"), "{list}");
        let rows: Vec<&str> = list.lines().skip(2).collect();
        assert_eq!(
            rows,
            [format!("{base}/private/a.ts"), format!("{there}/b.ts")]
        );
    }
    let (head, body) = ask(&given.url, "GET", "Range: bytes=0-19\r\n");
    assert!(head.starts_with("HTTP/1.1 502 "), "{head}");
    assert_eq!(body, "");
}

/// The way leads over another server and back: the own one gets nothing any more, for its playlist and for what that names.
#[test]
fn the_way_back_from_another_server_brings_nothing_along() {
    let back = Arc::new(Mutex::new(String::new()));
    let leads = Arc::clone(&back);
    let other = Service::http(move |_| {
        let own = leads.lock().unwrap();
        reply(
            "302 Found",
            &format!("Location: {own}/again/main.m3u8\r\n"),
            "",
        )
    });
    let to = format!("http://localhost:{}/", other.port);
    let own = Service::http(move |request| match path_of(request) {
        "/again/main.m3u8" => reply("200 OK", "", "#EXTM3U\na.ts\n"),
        _ => reply("302 Found", &format!("Location: {to}\r\n"), ""),
    });
    let base = format!("http://127.0.0.1:{}", own.port);
    back.lock().unwrap().clone_from(&base);
    OwnHeaders::set_down(
        &[OwnHeader::new("X-Gate", GATE)],
        &Url::parse(&base).unwrap(),
    );
    let (_engine, given) = opened(&format!("{base}/main.m3u8"), None);
    let list = get(&given.url).1;
    assert_eq!(
        list.lines().nth(1).unwrap(),
        format!("{base}/again/a.ts"),
        "not through the app"
    );
    let gate: Vec<bool> = own
        .seen()
        .iter()
        .map(|r| header(r, "x-gate").is_some())
        .collect();
    assert_eq!(gate, [true, false]);
}

/// The own server sends the playlist's address on to another folder: its short addresses mean that folder.
#[test]
fn a_playlist_that_moved_on_the_own_server_keeps_its_place() {
    let other = Service::http(|_| reply("200 OK", "", "from elsewhere"));
    let port = other.port;
    let (_own, base) = guarded(move |request| match path_of(request) {
        "/live/main.m3u8" => reply("302 Found", "Location: /session/7/main.m3u8\r\n", ""),
        "/session/7/main.m3u8" => reply(
            "200 OK",
            "",
            &format!("#EXTM3U\na.ts\n/b.ts\n//localhost:{port}/c.ts\n"),
        ),
        path => reply("200 OK", "", &format!("piece {path}")),
    });
    let (_engine, given) = opened(&format!("{base}/live/main.m3u8"), None);
    let list = get(&given.url).1;
    let at = Url::parse(&given.url).unwrap();
    let rows: Vec<&str> = list.lines().collect();
    let piece = |row: &str| get(at.join(row).unwrap().as_str()).1;
    assert_eq!(piece(rows[1]), "piece /session/7/a.ts");
    assert_eq!(piece(rows[2]), "piece /b.ts");
    assert_eq!(piece(rows[3]), "from elsewhere");
}

/// The server is known as http and moves everything to https of the same name: what its playlist names there is still its own.
#[test]
fn a_playlist_with_https_addresses_of_the_own_server_comes_through() {
    let secure_port = Arc::new(Mutex::new(0));
    let there = Arc::clone(&secure_port);
    let secure = Service::https(move |request| {
        if header(request, "x-gate").as_deref() != Some(GATE) {
            return reply("403 Forbidden", "", "");
        }
        match path_of(request) {
            "/live/main.m3u8" => reply(
                "200 OK",
                "",
                &format!(
                    "#EXTM3U\nhttps://127.0.0.1:{}/live/a.ts?x=1\nb.ts\n",
                    there.lock().unwrap()
                ),
            ),
            path => reply("200 OK", "", &format!("piece {path}")),
        }
    });
    *secure_port.lock().unwrap() = secure.port;
    let port = secure.port;
    let (_own, base) = guarded(move |request| {
        let to = format!("Location: https://127.0.0.1:{port}{}\r\n", path_of(request));
        reply("302 Found", &to, "")
    });
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into()],
        ..TlsOptions::default()
    };
    let (_engine, given) = opened_with(&format!("{base}/live/main.m3u8"), None, &tls);
    let list = get(&given.url).1;
    let at = Url::parse(&given.url).unwrap();
    let rows: Vec<&str> = list.lines().collect();
    for row in &rows[1..] {
        let url = at.join(row).unwrap();
        assert_eq!(url.scheme(), "http", "through the app");
        assert_eq!(url.port(), at.port(), "through the app");
    }
    let piece = |row: &str| get(at.join(row).unwrap().as_str()).1;
    assert_eq!(piece(rows[1]), "piece /live/a.ts?x=1");
    assert_eq!(piece(rows[2]), "piece /live/b.ts");
}

/// The own headers belong to one folder of the server. What the playlist names outside of it, over https, stays there: it
/// never goes to the http address, where its query would be readable on the way.
#[test]
fn an_https_address_outside_the_folder_of_the_headers_stays_https() {
    let secure_port = Arc::new(Mutex::new(0));
    let there = Arc::clone(&secure_port);
    let secure = Service::https(move |_| {
        let at = format!("https://127.0.0.1:{}", there.lock().unwrap());
        reply(
            "200 OK",
            "",
            &format!("#EXTM3U\n{at}/hls/a.ts?token=made-up-1\n{at}/jellyfin/b.ts\n"),
        )
    });
    *secure_port.lock().unwrap() = secure.port;
    let port = secure.port;
    let (_own, base) = guarded(move |request| {
        let to = format!("Location: https://127.0.0.1:{port}{}\r\n", path_of(request));
        reply("302 Found", &to, "")
    });
    let folder = format!("{base}/jellyfin");
    OwnHeaders::set_down(&[], &Url::parse(&base).unwrap());
    OwnHeaders::set_down(
        &[OwnHeader::new("X-Gate", GATE)],
        &Url::parse(&folder).unwrap(),
    );
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into()],
        ..TlsOptions::default()
    };
    let (_engine, given) = opened_with(&format!("{folder}/main.m3u8"), None, &tls);
    let list = get(&given.url).1;
    let rows: Vec<&str> = list.lines().collect();
    assert_eq!(
        rows[1],
        format!("https://127.0.0.1:{port}/hls/a.ts?token=made-up-1")
    );
    let at = Url::parse(&given.url).unwrap();
    assert_eq!(
        Url::parse(rows[2]).unwrap().port(),
        at.port(),
        "in the folder: through the app"
    );
}

/// The playlist came over https and names a piece over http, or one at another server. There are own headers for all of them;
/// the player fetches such a piece itself, with nothing.
#[test]
fn a_piece_outside_the_own_server_gets_no_own_headers() {
    let port = Arc::new(Mutex::new(0));
    let at = Arc::clone(&port);
    let secure = Service::https(move |_| {
        let port = at.lock().unwrap();
        reply(
            "200 OK",
            "",
            &format!(
                "#EXTM3U\nhttp://127.0.0.1:{port}/a.ts\nhttp://localhost:{port}/b.ts\nhttps://127.0.0.1:{port}/c.ts\n"
            ),
        )
    });
    *port.lock().unwrap() = secure.port;
    let port = secure.port;
    let own = [
        format!("https://127.0.0.1:{port}"),
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
    ];
    for base in &own {
        OwnHeaders::set_down(
            &[OwnHeader::new("X-Gate", GATE)],
            &Url::parse(base).unwrap(),
        );
    }
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into()],
        ..TlsOptions::default()
    };
    let (_engine, given) = opened_with(&format!("{}/main.m3u8", own[0]), None, &tls);
    let list = get(&given.url).1;
    let rows: Vec<&str> = list.lines().collect();
    assert_eq!(rows[1], format!("{}/a.ts", own[1]), "not through the app");
    assert_eq!(rows[2], format!("{}/b.ts", own[2]), "not through the app");
    let through = Url::parse(rows[3]).unwrap();
    assert_eq!(through.port(), Url::parse(&given.url).unwrap().port());
}

/// Connections that say nothing never keep the player out, however many they are: the oldest of them close.
#[test]
fn strangers_never_keep_the_player_out() {
    let (_own, base) = guarded(film);
    let (_engine, given) = opened(&format!("{base}/film.mkv"), None);
    let port = Url::parse(&given.url).unwrap().port().unwrap();
    let silent: Vec<TcpStream> = (0..80)
        .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
        .collect();
    assert_eq!(get(&given.url).1, FILM, "served while they are open");
    let mut oldest = &silent[0];
    oldest
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let end = oldest.read(&mut [0u8; 1]);
    assert!(
        !matches!(&end, Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)),
        "closed: {end:?}"
    );
}

/// Many subtitles wait for a slow server: the film and a jump in it come at once, and the subtitles still come.
#[test]
fn many_subtitles_never_hold_up_the_film() {
    const SUBTITLES: usize = 40;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    let slow = Arc::new((Mutex::new(0usize), Condvar::new()));
    let gate = Arc::clone(&slow);
    std::thread::spawn(move || {
        for socket in server.incoming() {
            let (Ok(mut socket), gate) = (socket, Arc::clone(&gate)) else {
                return;
            };
            std::thread::spawn(move || {
                let mut head = Vec::new();
                let mut piece = [0u8; 4096];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = socket.read(&mut piece).unwrap();
                    if n == 0 {
                        return;
                    }
                    head.extend_from_slice(&piece[..n]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                if path_of(&head).ends_with(".srt") {
                    let (waiting, change) = &*gate;
                    let mut waiting = waiting.lock().unwrap();
                    *waiting += 1;
                    change.notify_all();
                    // Until the test has seen the film: `usize::MAX / 2` opens the gate.
                    while *waiting < usize::MAX / 2 {
                        waiting = change.wait(waiting).unwrap();
                    }
                }
                let _ = socket.write_all(film(&head).as_bytes());
            });
        }
    });
    OwnHeaders::set_down(
        &[OwnHeader::new("X-Gate", GATE)],
        &Url::parse(&base).unwrap(),
    );
    let (_engine, given) = opened(&format!("{base}/film.mkv"), Some(&format!("{base}/1.srt")));
    let subtitle = given.external_subtitles[0].url.clone();
    let (waiting, change) = &*slow;
    // One after the other: a connection counts as the player's once its request is read, and of those that are not read yet
    // the relay keeps only so many. All at once they are more than that while the program is slow to start. In the end all
    // of them wait together.
    let readers: Vec<_> = (1..=SUBTITLES)
        .map(|asked| {
            let subtitle = subtitle.clone();
            let reader = std::thread::spawn(move || get(&subtitle).1);
            let (held, late) = change
                .wait_timeout_while(waiting.lock().unwrap(), Duration::from_secs(9), |n| {
                    *n < asked
                })
                .unwrap();
            assert!(!late.timed_out(), "only {} are asked for", *held);
            reader
        })
        .collect();
    assert_eq!(get(&given.url).1, FILM);
    assert_eq!(ask(&given.url, "GET", "Range: bytes=9-\r\n").1, &FILM[9..]);
    *waiting.lock().unwrap() = usize::MAX / 2;
    change.notify_all();
    for reader in readers {
        assert_eq!(reader.join().unwrap(), FILM);
    }
}

#[test]
fn only_the_player_gets_an_answer() {
    let (own, base) = guarded(film);
    let (_engine, given) = opened(&format!("{base}/film.mkv"), None);
    let url = Url::parse(&given.url).unwrap();
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert_ne!(url.port(), Some(own.port));
    let mark = url.path_segments().unwrap().next().unwrap().to_owned();
    assert_eq!(mark.len(), 32);
    for wrong in [
        "/film.mkv".to_owned(),
        format!("/{}/film.mkv", "0".repeat(32)),
    ] {
        let mut other = url.clone();
        other.set_path(&wrong);
        assert!(
            get(other.as_str()).0.starts_with("HTTP/1.1 404 "),
            "{wrong}"
        );
    }
    assert!(ask(url.as_str(), "POST", "").0.starts_with("HTTP/1.1 405 "));
    assert_eq!(own.seen(), Vec::<String>::new());
    // Another player has another mark.
    let (_second, again) = opened(&format!("{base}/film.mkv"), None);
    assert!(!again.url.contains(&mark));
}

/// Without a length the player tells the end by the last chunk. A server that breaks off sends none, and neither does the app.
#[test]
fn a_stream_without_a_length_ends_only_when_it_is_whole() {
    let (_own, base) = guarded(|request| {
        let body = match path_of(request) {
            "/whole.ts" => "5\r\nhello\r\n0\r\n\r\n",
            _ => "5\r\nhello\r\n",
        };
        format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{body}")
    });
    for (name, whole) in [("whole.ts", true), ("broken.ts", false)] {
        let (_engine, given) = opened(&format!("{base}/{name}"), None);
        let (head, body) = get(&given.url);
        assert_eq!(header(&head, "transfer-encoding").unwrap(), "chunked");
        assert_eq!(header(&head, "content-length"), None);
        assert!(body.starts_with("5\r\nhello\r\n"), "{name}: {body}");
        assert_eq!(body.ends_with("0\r\n\r\n"), whole, "{name}: {body}");
    }
}

/// A slow tuner sends the head long before the first bytes: it reaches the player at once.
#[test]
fn the_head_of_a_film_does_not_wait_for_its_first_bytes() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    let (go, wait) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        let _ = socket.read(&mut [0u8; 4096]).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: 4\r\nConnection: close\r\n\r\n")
            .unwrap();
        // Only once the player has the head.
        let _ = wait.recv_timeout(Duration::from_secs(20));
        socket.write_all(b"film").unwrap();
    });
    OwnHeaders::set_down(
        &[OwnHeader::new("X-Gate", GATE)],
        &Url::parse(&base).unwrap(),
    );
    let (_engine, given) = opened(&format!("{base}/channel"), None);
    let url = Url::parse(&given.url).unwrap();
    let mut player = TcpStream::connect(("127.0.0.1", url.port().unwrap())).unwrap();
    player
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    write!(player, "GET {} HTTP/1.1\r\nHost: x\r\n\r\n", url.path()).unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0u8; 1];
        player
            .read_exact(&mut byte)
            .expect("the head before the body");
        head.push(byte[0]);
    }
    assert!(head.starts_with(b"HTTP/1.1 200 "));
    go.send(()).unwrap();
    let mut body = String::new();
    player.read_to_string(&mut body).unwrap();
    assert_eq!(body, "film");
}

/// The types of playlists begin like those of sound.
#[test]
fn a_playlist_with_a_type_of_sound_is_one() {
    for kind in ["audio/mpegurl", "audio/x-mpegurl"] {
        let (_own, base) = guarded(move |_| {
            reply(
                "200 OK",
                &format!("Content-Type: {kind}\r\n"),
                "#EXTM3U\n/a.ts\n",
            )
        });
        let (_engine, given) = opened(&format!("{base}/channel"), None);
        let list = get(&given.url).1;
        assert_ne!(list.lines().nth(1), Some("/a.ts"), "{kind}");
    }
}

/// The length of a playlist is another one than the server's: it is not told ahead.
#[test]
fn only_the_head() {
    let (_own, base) = guarded(|request| match path_of(request) {
        "/main.m3u8" => reply("200 OK", "", "#EXTM3U\n/a.ts\n"),
        _ => film(request),
    });
    let (_engine, given) = opened(
        &format!("{base}/film.mkv"),
        Some(&format!("{base}/main.m3u8")),
    );
    let (head, body) = ask(&given.url, "HEAD", "");
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    assert_eq!(header(&head, "content-length").unwrap(), "28");
    assert_eq!(body, "");
    let (head, body) = ask(&given.external_subtitles[0].url, "HEAD", "");
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    assert_eq!(header(&head, "content-length"), None);
    assert_eq!(body, "");
}

/// The player gives up before the server has said anything: the server's connection ends soon, too.
#[test]
fn a_request_ends_with_its_player() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", silent.local_addr().unwrap());
    OwnHeaders::set_down(
        &[OwnHeader::new("X-Gate", GATE)],
        &Url::parse(&base).unwrap(),
    );
    let (_engine, given) = opened(&format!("{base}/film.mkv"), None);
    let url = Url::parse(&given.url).unwrap();
    let mut player = TcpStream::connect(("127.0.0.1", url.port().unwrap())).unwrap();
    write!(player, "GET {} HTTP/1.1\r\nHost: x\r\n\r\n", url.path()).unwrap();
    let (mut asked, _) = silent.accept().unwrap();
    asked
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    assert!(asked.read(&mut [0u8; 4096]).unwrap() > 0, "it was asked");
    drop(player);
    // An end or a reset, but no silence.
    let t = Instant::now();
    while matches!(asked.read(&mut [0u8; 4096]), Ok(n) if n > 0) {}
    assert!(t.elapsed() < Duration::from_secs(15), "still waiting");
}

/// Stopped, the port and every connection close, also one whose player reads nothing.
#[test]
fn everything_closes_when_the_film_ends() {
    const LARGE: usize = 64 << 20;
    let (_own, base) = guarded(|request| match path_of(request) {
        "/large.mkv" => reply("200 OK", "", &"x".repeat(LARGE)),
        _ => film(request),
    });
    let (engine, given) = opened(&format!("{base}/large.mkv"), None);
    let url = Url::parse(&given.url).unwrap();
    let at = ("127.0.0.1", url.port().unwrap());
    let mut paused = TcpStream::connect(at).unwrap();
    paused
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(paused, "GET {} HTTP/1.1\r\nHost: x\r\n\r\n", url.path()).unwrap();
    paused.read_exact(&mut [0u8; 9]).unwrap();
    engine.stop(false);
    let t = Instant::now();
    let mut got = 0;
    let mut piece = vec![0u8; 1 << 16];
    // An end or a reset, but no silence.
    let end = loop {
        match paused.read(&mut piece) {
            Ok(0) => break Ok(()),
            Ok(n) => got += n,
            Err(e) => break Err(e.kind()),
        }
    };
    assert!(t.elapsed() < Duration::from_secs(9), "{end:?}");
    assert!(got < LARGE, "the rest did not come");
    while TcpStream::connect(at).is_ok() {
        assert!(t.elapsed() < Duration::from_secs(20), "still open");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The next title of the same player: the address of the one before leads nowhere.
#[test]
fn only_the_open_title_is_served() {
    let (_own, base) = guarded(film);
    let keeps = Arc::new(Keeps::default());
    let engine = stream_relay::in_front_of(
        Arc::clone(&keeps) as Arc<dyn PlaybackEngine>,
        &TlsOptions::default(),
    );
    let (engine, first) = loaded(engine, &keeps, &format!("{base}/1.mkv"), None);
    let (engine, second) = loaded(engine, &keeps, &format!("{base}/2.mkv"), None);
    assert!(get(&first.url).0.starts_with("HTTP/1.1 404 "));
    assert_eq!(get(&second.url).1, FILM);
    engine.stop(true);
    let (_engine, third) = loaded(engine, &keeps, &format!("{base}/3.mkv"), None);
    assert_eq!(get(&third.url).1, FILM, "stopped, the next one opens anew");
}

#[test]
fn nothing_listens_once_the_player_is_gone() {
    let (_own, base) = guarded(film);
    let (engine, given) = opened(&format!("{base}/film.mkv"), None);
    let url = Url::parse(&given.url).unwrap();
    let at = (url.host_str().unwrap().to_owned(), url.port().unwrap());
    assert_eq!(get(&given.url).1, FILM);
    drop(engine);
    let t = Instant::now();
    while TcpStream::connect((at.0.as_str(), at.1)).is_ok() {
        assert!(t.elapsed() < Duration::from_secs(10), "still open");
        std::thread::sleep(Duration::from_millis(20));
    }
}
