//! What the player opens at a server with own headers: film, subtitles and playlists come through, the values reach the own
//! server and no one else, and the player never sees them.
//! Real local services (127.0.0.1); values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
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

/// More connections than a player ever has are not served, and room comes back.
#[test]
fn only_so_many_connections_at_once() {
    let (_own, base) = guarded(film);
    let (_engine, given) = opened(&format!("{base}/film.mkv"), None);
    let url = Url::parse(&given.url).unwrap();
    let silent: Vec<TcpStream> = (0..80)
        .map(|_| TcpStream::connect(("127.0.0.1", url.port().unwrap())).unwrap())
        .collect();
    let mut last = &silent[79];
    last.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    assert!(
        matches!(last.read(&mut [0u8; 1]), Ok(0)),
        "one too many is closed at once"
    );
    drop(silent);
    let t = Instant::now();
    loop {
        let again = std::panic::catch_unwind(|| get(&given.url).1);
        if again.is_ok_and(|body| body == FILM) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(10), "no room again");
        std::thread::sleep(Duration::from_millis(20));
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
