//! Where the player's addresses lead is asked before the player opens them: another server gets the player without the
//! sign-in, the own server is opened as ever, and nothing is started twice.
//! Real local services (127.0.0.1; `localhost` is the other name); values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use swiftly_desktop::net::AppTransport;
use swiftly_desktop::player_screen::LiveEngine;
use swiftly_desktop::stream_way::{self, Ways};
use swiftly_jellyfin::ServerKind;
use swiftly_net::ReqwestTransport;
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, EngineState, ExternalSubtitle, PipCmd, PlaybackEngine, SubtitleRoute,
};
use swiftly_rules::buffer_level::BufferLevel;

use crate::local_services::{Service, reply};

const FILM: &str = "/Videos/1/stream?static=true&mediaSourceId=1&ApiKey=made-up-access";
const LINES: &str = "/Videos/1/1/Subtitles/3/0/Stream.srt?ApiKey=made-up-access";
const ACCESS: &str = "made-up-access";

/// An engine that writes down what it is told; `gone` events are waiting in it.
#[derive(Default)]
struct Notes {
    loads: Mutex<Vec<EngineLoad>>,
    told: Mutex<Vec<String>>,
    events: AtomicUsize,
}

impl Notes {
    fn note(&self, what: impl Into<String>) {
        self.told.lock().unwrap().push(what.into());
    }
    fn told(&self) -> Vec<String> {
        self.told.lock().unwrap().clone()
    }
}

impl PlaybackEngine for Notes {
    fn live_edge(&self) {}
    fn load(&self, request: EngineLoad) {
        self.note("load");
        self.loads.lock().unwrap().push(request);
    }
    fn play(&self) {
        self.note("play");
    }
    fn pause(&self) {
        self.note("pause");
    }
    fn seek(&self, seconds: f64) {
        self.note(format!("seek {seconds}"));
    }
    fn set_rate(&self, _tempo: f32) {}
    fn set_volume(&self, percent: u8) {
        self.note(format!("volume {percent}"));
    }
    fn set_audio_delay(&self, _milliseconds: i32) {}
    fn select_audio(&self, server_index: i32) -> bool {
        self.note(format!("audio {server_index}"));
        true
    }
    fn select_subtitle(&self, _server_index: i32) -> SubtitleRoute {
        SubtitleRoute::Cues
    }
    fn set_fill(&self, _on: bool) {}
    fn place(&self, _rect: swiftly_playback::engine::Rect) {}
    fn stop(&self, _reset_display: bool) {
        self.note("stop");
    }
    fn pip(&self, _command: PipCmd) {}
}

impl LiveEngine for Notes {
    fn events(&self) -> Vec<EngineEvent> {
        (0..self.events.swap(0, Ordering::SeqCst))
            .map(|_| EngineEvent::State(EngineState::Playing))
            .collect()
    }
    fn frame(&self, _max_w: u32, _max_h: u32, _sink: &mut dyn FnMut(u32, u32, &[u8])) {}
}

fn load(film: &str, files: &[String]) -> EngineLoad {
    EngineLoad {
        url: film.to_owned(),
        headers: Vec::new(),
        start: None,
        audio_server_index: None,
        subtitle_server_index: -1,
        external_subtitles: files
            .iter()
            .map(|url| ExternalSubtitle {
                url: url.clone(),
                name: None,
                language: None,
                is_forced: false,
                format_hint: None,
            })
            .collect(),
        software_decode: false,
        buffer_level: BufferLevel::Normal,
        frame_rate_match: false,
        live: None,
    }
}

/// The player's engine as the app builds it, over [`Notes`].
struct Player {
    rt: tokio::runtime::Runtime,
    ways: Arc<Ways>,
    notes: Arc<Notes>,
    engine: Arc<dyn PlaybackEngine>,
    feed: Arc<dyn LiveEngine>,
}

impl Player {
    fn new(kind: ServerKind) -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let net = ReqwestTransport::new().unwrap();
        let net = Arc::new(AppTransport::Real(net, rt.handle().clone()));
        let ways = Arc::new(Ways::new(net, rt.handle().clone()));
        let notes = Arc::new(Notes::default());
        let (engine, feed) = stream_way::in_front_of(
            (
                Arc::clone(&notes) as Arc<dyn PlaybackEngine>,
                Arc::clone(&notes) as Arc<dyn LiveEngine>,
            ),
            Arc::clone(&ways),
            kind,
        );
        Self {
            rt,
            ways,
            notes,
            engine,
            feed,
        }
    }

    /// The `n`th load, once it has come.
    fn opened(&self, n: usize) -> EngineLoad {
        let began = Instant::now();
        loop {
            if let Some(load) = self.notes.loads.lock().unwrap().get(n) {
                return load.clone();
            }
            assert!(began.elapsed() < Duration::from_secs(5), "never opened");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn header(message: &str, name: &str) -> Option<String> {
    message.lines().find_map(|line| {
        let (n, v) = line.split_once(':')?;
        n.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
    })
}

fn target(request: &str) -> &str {
    request.split_whitespace().nth(1).unwrap_or_default()
}

/// The own server, which sends every address on to `base`, the whole address with it.
fn sends_on(base: String) -> (Service, String) {
    let own = Service::http(move |request| {
        let to = format!("Location: {base}{}&sig=a%2Bb\r\n", target(request));
        reply("302 Found", &to, "")
    });
    let base = format!("http://127.0.0.1:{}", own.port);
    (own, base)
}

fn film_server() -> (Service, String) {
    let own =
        Service::http(|_| reply("206 Partial Content", "Content-Range: bytes 0-0/9\r\n", "f"));
    let base = format!("http://127.0.0.1:{}", own.port);
    (own, base)
}

#[test]
fn another_server_gets_the_player_without_the_sign_in() {
    let there = Service::http(|_| reply("200 OK", "", ""));
    for base in [
        format!("http://127.0.0.1:{}", there.port),
        format!("http://localhost:{}", there.port),
    ] {
        let (own, from) = sends_on(base.clone());
        let player = Player::new(ServerKind::Jellyfin);
        player
            .engine
            .load(load(&format!("{from}{FILM}"), &[format!("{from}{LINES}")]));
        let given = player.opened(0);
        assert_eq!(
            given.url,
            format!("{base}/Videos/1/stream?static=true&mediaSourceId=1&sig=a%2Bb")
        );
        assert_eq!(
            given.external_subtitles[0].url,
            format!("{base}/Videos/1/1/Subtitles/3/0/Stream.srt?sig=a%2Bb")
        );
        assert_eq!(own.seen().len(), 2, "one question for each file");
    }
    // Its address may count once only: the player is the first to come.
    assert!(there.seen().is_empty());
}

#[test]
fn the_own_server_is_opened_as_ever() {
    let (own, from) = film_server();
    let player = Player::new(ServerKind::Jellyfin);
    let (film, lines) = (format!("{from}{FILM}"), format!("{from}{LINES}"));
    player
        .engine
        .load(load(&film, std::slice::from_ref(&lines)));
    let given = player.opened(0);
    assert_eq!(
        (given.url, given.external_subtitles[0].url.clone()),
        (film, lines)
    );
    let seen = own.seen();
    assert_eq!(seen.len(), 2);
    for request in seen {
        assert_eq!(header(&request, "range").as_deref(), Some("bytes=0-0"));
    }
}

/// A converted film, a session and a channel at a server that is not known to share it would start twice.
#[test]
fn what_would_start_twice_is_not_asked_for() {
    let (own, from) = film_server();
    for (kind, address) in [
        (
            ServerKind::Jellyfin,
            "/Videos/1/stream.ts?VideoCodec=h264&ApiKey=made-up-access",
        ),
        (
            ServerKind::Jellyfin,
            "/videos/1/main.m3u8?ApiKey=made-up-access",
        ),
        (
            ServerKind::Emby,
            "/videos/1/master.m3u8?api_key=made-up-access",
        ),
        (
            ServerKind::Emby,
            "/Videos/1/stream?static=true&LiveStreamId=a&api_key=made-up-access",
        ),
        (
            ServerKind::Plex,
            "/video/:/transcode/universal/start.m3u8?X-Plex-Token=made-up-access",
        ),
        // Without a sign-in there is nothing to keep back.
        (ServerKind::Jellyfin, "/Videos/1/stream?static=true"),
    ] {
        let player = Player::new(kind);
        let url = format!("{from}{address}");
        player.engine.load(load(&url, &[]));
        assert_eq!(player.opened(0).url, url);
    }
    assert!(own.seen().is_empty());
}

#[test]
fn what_the_player_is_told_meanwhile_comes_after_the_film_and_in_order() {
    let slow = Service::http(|_| {
        std::thread::sleep(Duration::from_millis(300));
        reply("200 OK", "", "f")
    });
    let film = format!("http://127.0.0.1:{}{FILM}", slow.port);
    let player = Player::new(ServerKind::Jellyfin);
    player.engine.set_volume(40);
    let began = Instant::now();
    player.engine.load(load(&film, &[]));
    player.engine.pause();
    player.engine.seek(12.0);
    assert!(player.engine.select_audio(2));
    player.engine.play();
    assert!(began.elapsed() < Duration::from_millis(150), "nobody waits");
    assert_eq!(player.notes.told(), ["volume 40"]);
    player.opened(0);
    player.engine.set_volume(50);
    assert_eq!(
        player.notes.told(),
        [
            "volume 40",
            "load",
            "pause",
            "seek 12",
            "audio 2",
            "play",
            "volume 50"
        ]
    );

    // What the engine still says about this film is not about the next one.
    player.notes.events.store(1, Ordering::SeqCst);
    assert_eq!(player.feed.events().len(), 1);
    player.engine.load(load(&film, &[]));
    player.notes.events.store(1, Ordering::SeqCst);
    assert!(player.feed.events().is_empty());
    player.opened(1);
    player.notes.events.store(1, Ordering::SeqCst);
    assert_eq!(player.feed.events().len(), 1);

    // A stop, and a film chosen after it, are the last word.
    player.engine.load(load(&film, &[]));
    player.engine.stop(true);
    player.engine.load(load("file:///film.mkv", &[]));
    std::thread::sleep(Duration::from_millis(900));
    let urls: Vec<String> = player
        .notes
        .loads
        .lock()
        .unwrap()
        .iter()
        .map(|l| l.url.clone())
        .collect();
    assert_eq!(urls, [film.as_str(), film.as_str(), "file:///film.mkv"]);
}

#[test]
fn a_subtitle_file_that_is_slow_does_not_hold_the_film() {
    let own = Service::http(|request| {
        if target(request).contains("Subtitles") {
            std::thread::sleep(Duration::from_secs(3));
        }
        reply("200 OK", "", "f")
    });
    let from = format!("http://127.0.0.1:{}", own.port);
    let lines = format!("{from}{LINES}");
    let player = Player::new(ServerKind::Jellyfin);
    // The film is asked for at a server of its own: the slow one answers one after the other.
    let (_film, at) = film_server();
    let began = Instant::now();
    player
        .engine
        .load(load(&format!("{at}{FILM}"), std::slice::from_ref(&lines)));
    assert_eq!(player.opened(0).external_subtitles[0].url, lines);
    assert!(began.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_title_asked_for_ahead_opens_at_once() {
    let there = Service::http(|_| reply("200 OK", "", ""));
    let (own, from) = sends_on(format!("http://127.0.0.1:{}", there.port));
    let player = Player::new(ServerKind::Jellyfin);
    let film = format!("{from}{FILM}");
    player.rt.block_on(
        player
            .ways
            .ahead(&film, Vec::new(), ServerKind::Jellyfin, true),
    );
    player.engine.load(load(&film, &[]));
    let loads = player.notes.loads.lock().unwrap();
    assert_eq!(loads.len(), 1, "in the same call");
    assert!(!loads[0].url.contains(ACCESS));
    assert_eq!(own.seen().len(), 1, "asked once");
}

/// The real player: what arrives at the other server, for the film, its subtitle file and a list with pieces.
#[cfg(feature = "mpv")]
mod real_player {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::path::{Path, PathBuf};
    use swiftly_desktop::live::Core;

    type Log = Arc<Mutex<Vec<String>>>;

    /// Serves the files of `dir` by the last part of the path, or sends on to `to`. Every connection on its own thread.
    fn serve(dir: PathBuf, to: Option<String>, pause: Duration) -> (String, Log) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let log = Log::default();
        let seen = Arc::clone(&log);
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let (dir, to, seen) = (dir.clone(), to.clone(), Arc::clone(&seen));
                std::thread::spawn(move || {
                    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
                    let mut raw = Vec::new();
                    let mut piece = [0u8; 4096];
                    while !raw.ends_with(b"\r\n\r\n") {
                        match c.read(&mut piece) {
                            Ok(n) if n > 0 => raw.extend_from_slice(&piece[..n]),
                            _ => return,
                        }
                    }
                    let request = String::from_utf8_lossy(&raw).into_owned();
                    seen.lock().unwrap().push(request.clone());
                    std::thread::sleep(pause);
                    if let Some(to) = to {
                        let head = format!(
                            "HTTP/1.1 302 Found\r\nLocation: {to}{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            target(&request)
                        );
                        let _ = c.write_all(head.as_bytes());
                        return;
                    }
                    let path = target(&request).split('?').next().unwrap_or_default();
                    let name = match path.rsplit('/').next().unwrap_or_default() {
                        "stream" => "film.mkv",
                        "Stream.srt" => "lines.srt",
                        other => other,
                    };
                    let Ok(all) = std::fs::read(dir.join(name)) else {
                        let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        return;
                    };
                    let range = header(&request, "range").and_then(|r| {
                        let (from, to) = r.strip_prefix("bytes=")?.split_once('-')?;
                        let to = to.parse().unwrap_or(all.len() - 1).min(all.len() - 1);
                        Some((from.parse::<usize>().ok()?.min(to), to))
                    });
                    let (status, from, to) = match range {
                        Some((from, to)) => ("206 Partial Content", from, to),
                        None => ("200 OK", 0, all.len() - 1),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {from}-{to}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        all.len(),
                        to + 1 - from
                    );
                    let _ = c.write_all(head.as_bytes());
                    let _ = c.write_all(&all[from..=to]);
                });
            }
        });
        (format!("http://127.0.0.1:{port}"), log)
    }

    fn ffmpeg(dir: &Path, args: &[&str]) -> bool {
        std::process::Command::new("ffmpeg")
            .current_dir(dir)
            .args(["-v", "quiet", "-y"])
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    }

    /// A film, a list with its pieces and a subtitle file.
    fn files() -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("swiftly-way-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(
            dir.join("lines.srt"),
            "1\n00:00:00,000 --> 00:00:05,000\nHallo\n",
        )
        .ok()?;
        let made = ffmpeg(
            &dir,
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc=s=320x180:r=25:d=6",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "film.mkv",
            ],
        ) && ffmpeg(
            &dir,
            &[
                "-i",
                "film.mkv",
                "-c",
                "copy",
                "-hls_time",
                "2",
                "-hls_list_size",
                "0",
                "-hls_segment_filename",
                "piece%d.ts",
                "main.m3u8",
            ],
        );
        std::fs::write(
            dir.join("master.m3u8"),
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000\nmain.m3u8\n",
        )
        .ok()?;
        made.then_some(dir)
    }

    /// Opens `request` in a new player and gives the time to the first picture.
    fn first_picture(core: &Core, kind: ServerKind, request: EngineLoad) -> Option<Duration> {
        let (engine, feed) = swiftly_desktop::live_play::live_engines(core, kind).ok()?;
        engine.set_volume(0);
        let began = Instant::now();
        engine.load(request);
        let mut took = None;
        while took.is_none() && began.elapsed() < Duration::from_secs(15) {
            let _ = feed.events();
            feed.frame(320, 180, &mut |_, _, _| {
                took = took.or(Some(began.elapsed()))
            });
            std::thread::sleep(Duration::from_millis(2));
        }
        // The subtitle files come after the film.
        std::thread::sleep(Duration::from_millis(700));
        engine.stop(true);
        assert!(took.is_some(), "no picture");
        took
    }

    #[test]
    fn the_sign_in_does_not_reach_the_other_server() {
        let Some(dir) = files() else {
            swiftly_test_support::skip!("ffmpeg could not make the film");
        };
        let core = Core::open().unwrap();
        for list in [false, true] {
            for name in ["127.0.0.1", "localhost"] {
                let (there, came) = serve(dir.clone(), None, Duration::ZERO);
                let there = there.replace("127.0.0.1", name);
                let (own, asked) = serve(dir.clone(), Some(there), Duration::ZERO);
                let film = if list {
                    format!("{own}/videos/1/master.m3u8?ApiKey={ACCESS}")
                } else {
                    format!("{own}{FILM}")
                };
                let request = load(&film, &[format!("{own}{LINES}")]);
                if first_picture(&core, ServerKind::Jellyfin, request).is_none() {
                    swiftly_test_support::skip!("no libmpv");
                }
                let came = came.lock().unwrap();
                assert!(came.iter().any(|r| r.contains("Subtitles")));
                let with = came.iter().filter(|r| r.contains(ACCESS)).count();
                println!(
                    "{name}, list {list}: {} at the other server, {with} with the sign-in",
                    came.len()
                );
                assert_eq!(with, 0);
                assert_eq!(
                    asked.lock().unwrap().len(),
                    2,
                    "the own server is asked once for each file"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
