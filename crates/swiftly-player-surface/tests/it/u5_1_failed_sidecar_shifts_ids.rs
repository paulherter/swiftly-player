//! u5-1: a title with three external subtitle files A, B, C where B does not load (its address answers 404).
//! The core holds the ids by the place in the list it handed over (A = base, B = base + 1, C = base + 2), so the
//! engine's list must keep C at base + 2. Real libmpv, real `sub-add`, real `track-list`. Fails (not skips) when
//! libmpv or ffmpeg is missing, so a green run always means the path ran.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};
use swiftly_playback::engine::{EngineEvent, EngineLoad, ExternalSubtitle, PlaybackEngine};
use swiftly_player_surface::SurfaceEngine;
use swiftly_player_surface::mpv::MpvEngine;
use swiftly_player_surface::translate::EXTERNAL_BASE;
use swiftly_rules::buffer_level::BufferLevel;

/// A short clip without subtitles of its own; `None` when ffmpeg is missing.
fn clip(tag: &str) -> Option<String> {
    let path = std::env::temp_dir().join(format!("swiftly-{tag}-{}.mkv", std::process::id()));
    std::process::Command::new("ffmpeg")
        .args(["-v", "quiet", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=320x180:rate=30:duration=30")
        .args(["-c:v", "mpeg4", "-g", "10"])
        .arg(&path)
        .status()
        .is_ok_and(|s| s.success())
        .then(|| path.to_string_lossy().into_owned())
}

/// A tiny HTTP server on localhost: `files` by path, anything else is a 404. Returns its base address.
fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let files = files.clone();
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                let mut buf = [0_u8; 1024];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
                        _ => return,
                    }
                }
                let head = String::from_utf8_lossy(&seen).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                let reply = match files.iter().find(|(p, _)| *p == path) {
                    Some((_, body)) => {
                        let mut r = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/x-subrip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .into_bytes();
                        r.extend_from_slice(body);
                        r
                    }
                    None => {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    }
                };
                let _ = stream.write_all(&reply);
            });
        }
    });
    base
}

fn load(url: String, subs: Vec<ExternalSubtitle>) -> EngineLoad {
    EngineLoad {
        url,
        headers: vec![],
        start: None,
        audio_server_index: None,
        subtitle_server_index: -1,
        external_subtitles: subs,
        software_decode: true,
        buffer_level: BufferLevel::Normal,
        frame_rate_match: false,
        live: None,
    }
}

fn sub(url: String, name: &str) -> ExternalSubtitle {
    ExternalSubtitle {
        url,
        name: Some(name.into()),
        language: Some("ger".into()),
        is_forced: false,
        format_hint: None,
    }
}

fn srt(word: &str) -> Vec<u8> {
    format!("1\n00:00:01,000 --> 00:00:03,000\n{word}\n\n2\n00:00:05,000 --> 00:00:07,000\n{word} again\n").into_bytes()
}

#[test]
fn a_file_that_does_not_load_does_not_move_the_later_files_to_its_id() {
    let engine = MpvEngine::new().expect("libmpv is needed for this check");
    let url = clip("u5-1").expect("ffmpeg is needed for this check");
    // b.srt is not served: 404.
    let base = serve(vec![("/a.srt", srt("AAA")), ("/c.srt", srt("CCC"))]);
    engine.load(load(
        url,
        vec![
            sub(format!("{base}/a.srt"), "A"),
            sub(format!("{base}/b.srt"), "B"),
            sub(format!("{base}/c.srt"), "C"),
        ],
    ));
    let mut listed: Vec<(String, i64)> = Vec::new();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(40) && !listed.iter().any(|(n, _)| n == "C") {
        for ev in engine.poll_events() {
            if let EngineEvent::Tracks { subtitles, .. } = ev {
                listed = subtitles.iter().map(|t| (t.name.clone(), t.id)).collect();
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        listed.iter().any(|(n, _)| n == "A") && listed.iter().any(|(n, _)| n == "C"),
        "A and C never showed in the engine's list: {listed:?}"
    );
    assert!(
        !listed.iter().any(|(n, _)| n == "B"),
        "B answered 404 and is listed: {listed:?}"
    );
    let id_of_c = listed.iter().find(|(n, _)| n == "C").map(|(_, id)| *id);
    // The menu row "C" selects base + 2; the row "B" selects base + 1.
    assert_eq!(
        id_of_c,
        Some(EXTERNAL_BASE + 2),
        "C sits on another file's id (B is base + 1): picking B draws C, picking C finds no track. List: {listed:?}"
    );
}
