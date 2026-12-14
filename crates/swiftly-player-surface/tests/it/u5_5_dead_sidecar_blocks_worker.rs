//! u5-5: an external subtitle address that accepts the connection and never answers. The picture size (the box the
//! subtitle margin is measured against) and the track list of the title must not wait for it. Real libmpv.
//! Fails (not skips) when libmpv or ffmpeg is missing.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};
use swiftly_playback::engine::{EngineEvent, EngineLoad, ExternalSubtitle, PlaybackEngine};
use swiftly_player_surface::SurfaceEngine;
use swiftly_player_surface::mpv::MpvEngine;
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

/// Seconds until the first picture size and until a track list arrived, within `limit`.
fn first_signs(engine: &MpvEngine, limit: Duration) -> (Option<f64>, Option<f64>) {
    let (mut size, mut tracks) = (None, None);
    let t0 = Instant::now();
    while t0.elapsed() < limit && (size.is_none() || tracks.is_none()) {
        for ev in engine.poll_events() {
            match ev {
                EngineEvent::VideoSize { .. } => size = size.or(Some(t0.elapsed().as_secs_f64())),
                EngineEvent::Tracks { .. } => tracks = tracks.or(Some(t0.elapsed().as_secs_f64())),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    (size, tracks)
}

#[test]
fn a_dead_subtitle_address_does_not_hold_back_the_picture_size() {
    let url = clip("u5-5").expect("ffmpeg is needed for this check");
    const LIMIT: Duration = Duration::from_secs(8);
    // Control: the same clip without an external file, on this machine, now.
    let plain = MpvEngine::new().expect("libmpv is needed for this check");
    plain.load(load(url.clone(), vec![]));
    let (size, tracks) = first_signs(&plain, LIMIT);
    assert!(
        size.is_some() && tracks.is_some(),
        "control failed: size {size:?} tracks {tracks:?}"
    );
    drop(plain);
    // A socket that accepts (kernel backlog) and never answers.
    let dead = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/sub.srt", dead.local_addr().unwrap());
    let engine = MpvEngine::new().unwrap();
    engine.load(load(url, vec![sub(address, "Deutsch")]));
    let (dead_size, dead_tracks) = first_signs(&engine, LIMIT);
    assert!(
        dead_size.is_some() && dead_tracks.is_some(),
        "with a dead subtitle address: picture size after {dead_size:?} s, track list after {dead_tracks:?} s \
         (limit {LIMIT:?}); without it: {size:?} s / {tracks:?} s"
    );
    drop(dead);
}
