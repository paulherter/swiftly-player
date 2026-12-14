//! u5-10: the external subtitle files are added one after another, so a file behind a dead address (accepts, never
//! answers) waits for the full 15 s read timeout of the one before it. Each file must load on its own: here a good
//! file listed AFTER a dead one must be in the engine's list within a few seconds. Real libmpv, real `sub-add`.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};
use swiftly_playback::engine::{EngineEvent, EngineLoad, ExternalSubtitle, PlaybackEngine};
use swiftly_player_surface::SurfaceEngine;
use swiftly_player_surface::mpv::MpvEngine;
use swiftly_rules::buffer_level::BufferLevel;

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

fn serve(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let body = body.clone();
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                let mut buf = [0_u8; 1024];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
                        _ => return,
                    }
                }
                let mut r = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-subrip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                r.extend_from_slice(&body);
                let _ = stream.write_all(&r);
            });
        }
    });
    base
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

#[test]
fn a_good_file_behind_a_dead_address_does_not_wait_for_its_timeout() {
    let engine = MpvEngine::new().expect("libmpv is needed for this check");
    let url = clip("u5-10").expect("ffmpeg is needed for this check");
    // Accepts (kernel backlog) and never answers.
    let dead = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_url = format!("http://{}/dead.srt", dead.local_addr().unwrap());
    let base = serve(b"1\n00:00:01,000 --> 00:00:03,000\nGOOD\n\n".to_vec());
    engine.load(EngineLoad {
        url,
        headers: vec![],
        start: None,
        audio_server_index: None,
        subtitle_server_index: -1,
        external_subtitles: vec![
            sub(dead_url, "Dead"),
            sub(format!("{base}/good.srt"), "Good"),
        ],
        software_decode: true,
        buffer_level: BufferLevel::Normal,
        frame_rate_match: false,
        live: None,
    });
    const LIMIT: Duration = Duration::from_secs(6);
    let t0 = Instant::now();
    let mut seen = false;
    while t0.elapsed() < LIMIT && !seen {
        for ev in engine.poll_events() {
            if let EngineEvent::Tracks { subtitles, .. } = ev {
                seen |= subtitles.iter().any(|t| t.name == "Good");
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        seen,
        "the good file listed after a dead address is not in the engine's list after {LIMIT:?} (sequential sub-add waits the dead one's 15 s)"
    );
    drop(dead);
}
