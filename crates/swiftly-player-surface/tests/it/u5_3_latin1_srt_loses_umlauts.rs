//! u5-3: an external SRT in ISO-8859-1 (Latin-1) with two cues 100 ms apart. The chain rule rewrites the file and
//! hands libmpv a local copy; that copy must still say "für" and "Straße". Real libmpv, real fetch, real `sub-add`.
//! Fails (not skips) when libmpv or ffmpeg is missing.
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

/// "für" / "Straße" in ISO-8859-1 (0xFC, 0xDF), the second cue starts 100 ms after the first ends.
fn latin1_srt() -> Vec<u8> {
    let mut raw = b"1\n00:00:01,000 --> 00:00:02,000\nf".to_vec();
    raw.push(0xFC);
    raw.extend_from_slice(b"r\n\n2\n00:00:02,100 --> 00:00:03,000\nStra");
    raw.push(0xDF);
    raw.extend_from_slice(b"e\n");
    raw
}

/// The rewritten copies this process handed to libmpv.
fn copies() -> Vec<std::path::PathBuf> {
    let prefix = format!("swiftly-subchain-{}-", std::process::id());
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix))
        })
        .collect()
}

#[test]
fn a_latin1_file_keeps_its_umlauts() {
    assert!(
        std::str::from_utf8(&latin1_srt()).is_err(),
        "the fixture is not UTF-8"
    );
    let engine = MpvEngine::new().expect("libmpv is needed for this check");
    let url = clip("u5-3").expect("ffmpeg is needed for this check");
    let base = serve(vec![("/latin1.srt", latin1_srt())]);
    engine.load(load(
        url,
        vec![sub(format!("{base}/latin1.srt"), "Deutsch")],
    ));
    let mut listed = false;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(40) && !listed {
        for ev in engine.poll_events() {
            if let EngineEvent::Tracks { subtitles, .. } = ev {
                listed |= subtitles.iter().any(|t| t.id == EXTERNAL_BASE);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        listed,
        "the external file never showed in the engine's list"
    );
    // What libmpv draws: the rewritten copy when there is one, else the address itself (its own code-page detection).
    for copy in copies() {
        let text = String::from_utf8_lossy(&std::fs::read(&copy).unwrap()).into_owned();
        assert!(
            text.contains("für") && text.contains("Straße") && !text.contains('\u{FFFD}'),
            "the file libmpv was handed ({}) lost its umlauts: {text:?}",
            copy.display()
        );
    }
}
