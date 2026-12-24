//! u5-7: the chain rule ("a gap under 500 ms between two cues shows no blank frame", `CHAIN_GAP_MS`, "every renderer
//! follows it") on libmpv for the three ways a text subtitle reaches it: an http address (rewritten today), a local
//! file (the subtitle of a download) and a track inside the file. Two cues 300 ms apart; the frames inside the gap
//! must still show text. The app draws a text track itself (one box above the bar), so "text" is the cue the engine holds
//! at that frame, and libmpv must not draw the same text into the picture as well. Real libmpv, real frames. Fails (not
//! skips) when libmpv or ffmpeg is missing.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, ExternalSubtitle, PlaybackEngine, SubtitleRoute,
};
use swiftly_player_surface::mpv::MpvEngine;
use swiftly_player_surface::translate::EXTERNAL_BASE;
use swiftly_player_surface::{FrameBuffer, FrameStatus, SurfaceEngine, VideoSurface};
use swiftly_rules::buffer_level::BufferLevel;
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

const SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nMMMMMMMMMM\n\n2\n00:00:03,300 --> 00:00:05,000\nWWWWWWWWWW\n";

fn ffmpeg(args: &[&str]) {
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "quiet", "-y"])
        .args(args)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg is needed for this check ({args:?})");
}

/// Plays `url`, switches subtitle `id` on and returns (frames with text while cue 1 shows, frames in that window,
/// frames with text inside the 300 ms gap, frames in the gap).
fn run(url: String, subs: Vec<ExternalSubtitle>, id: i32) -> (u32, u32, u32, u32) {
    let engine = MpvEngine::new().expect("libmpv is needed for this check");
    engine.load(load(url, subs));
    let mut buf = FrameBuffer::default();
    let (mut selected, mut listed, mut cue) = (false, false, false);
    let (mut cue_text, mut cue_all, mut gap_text, mut gap_all) = (0, 0, 0, 0);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(20) {
        for ev in engine.poll_events() {
            match ev {
                EngineEvent::Tracks { subtitles, .. } => {
                    listed |= subtitles.iter().any(|t| t.id == i64::from(id));
                }
                EngineEvent::Cues(cues) => cue = !cues.is_empty(),
                _ => {}
            }
        }
        if listed && !selected {
            assert_eq!(
                engine.select_subtitle(id),
                SubtitleRoute::Cues,
                "the app draws a text track"
            );
            selected = true;
        }
        if engine.acquire_frame(640, 360, &mut buf) == FrameStatus::New
            && let Some(t) = engine.clock_now()
        {
            let (w, h) = (buf.width as usize, buf.height as usize);
            let bright = buf.rgba[(h * 2 / 3) * w * 4..]
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 150 && p[1] > 150 && p[2] > 150)
                .count();
            assert!(
                bright <= 20,
                "libmpv draws the text a second time at {t:.2} s ({bright} bright pixels)"
            );
            let text = u32::from(cue);
            if (1.6..2.8).contains(&t) {
                cue_all += 1;
                cue_text += text;
            } else if (3.07..3.23).contains(&t) {
                gap_all += 1;
                gap_text += text;
            } else if t > 3.6 {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(selected, "subtitle {id} never showed in the engine's list");
    (cue_text, cue_all, gap_text, gap_all)
}

#[test]
fn a_short_gap_shows_no_blank_frame_whatever_way_the_text_arrives() {
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let plain = dir
        .join(format!("swiftly-u5-7-{pid}.mkv"))
        .to_string_lossy()
        .into_owned();
    let inside = dir
        .join(format!("swiftly-u5-7-{pid}-sub.mkv"))
        .to_string_lossy()
        .into_owned();
    let file = dir
        .join(format!("swiftly-u5-7-{pid}.srt"))
        .to_string_lossy()
        .into_owned();
    std::fs::write(&file, SRT).unwrap();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:size=640x360:rate=30:duration=8",
        "-c:v",
        "mpeg4",
        "-g",
        "10",
        &plain,
    ]);
    ffmpeg(&[
        "-i", &plain, "-i", &file, "-map", "0:v", "-map", "1:s", "-c:v", "copy", "-c:s", "srt",
        &inside,
    ]);
    let base = serve(vec![("/s.srt", SRT.as_bytes().to_vec())]);
    let ext = EXTERNAL_BASE as i32;
    let http = run(
        plain.clone(),
        vec![sub(format!("{base}/s.srt"), "http")],
        ext,
    );
    let local = run(plain, vec![sub(file, "local")], ext);
    let embedded = run(inside, vec![], 1);
    for (name, r) in [
        ("http", http),
        ("local file", local),
        ("embedded", embedded),
    ] {
        assert!(
            r.1 >= 10 && r.0 * 10 >= r.1 * 9,
            "control, {name}: cue 1 was held on {} of {} frames",
            r.0,
            r.1
        );
        assert!(
            r.3 >= 2,
            "control, {name}: only {} frames fell into the gap",
            r.3
        );
    }
    assert_eq!(
        http.2, http.3,
        "control: the http address is chained, {} of {} gap frames show text",
        http.2, http.3
    );
    assert!(
        local.2 == local.3 && embedded.2 == embedded.3,
        "blank frames inside a 300 ms gap: local file {} of {} gap frames with text, embedded {} of {}, http {} of {}",
        local.2,
        local.3,
        embedded.2,
        embedded.3,
        http.2,
        http.3
    );
}
