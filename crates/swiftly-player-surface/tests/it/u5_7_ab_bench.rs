//! u5-7 A/B BENCH (not a check): the chain rule ("a gap under 500 ms between two cues shows no blank frame", `CHAIN_GAP_MS`, "every renderer
//! follows it") on libmpv for the three ways a text subtitle reaches it: an http address (rewritten today), a local
//! file (the subtitle of a download) and a track inside the file. Two cues 300 ms apart; the frames inside the gap
//! must still show text. Real libmpv, real frames. Fails (not skips) when libmpv or ffmpeg is missing.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};
use swiftly_playback::engine::{EngineEvent, EngineLoad, ExternalSubtitle, PlaybackEngine};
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

fn ffmpeg(args: &[&str]) {
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "quiet", "-y"])
        .args(args)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg is needed ({args:?})");
}
fn cpu_ticks() -> u64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let rest = s.rsplit(')').next().unwrap_or("");
    let f: Vec<&str> = rest.split_whitespace().collect();
    f.get(11).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0)
        + f.get(12).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0)
}
fn ts(t: f64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        (t / 3600.0) as u32,
        ((t / 60.0) as u32) % 60,
        (t as u32) % 60,
        ((t.fract()) * 1000.0).round() as u32
    )
}
fn tsa(t: f64) -> String {
    format!(
        "{}:{:02}:{:02}.{:02}",
        (t / 3600.0) as u32,
        ((t / 60.0) as u32) % 60,
        (t as u32) % 60,
        ((t.fract()) * 100.0).round() as u32
    )
}
struct Fx {
    name: &'static str,
    ass: bool,
    tag: bool,
    cues: [(f64, f64); 2],
    win: (f64, f64),
}
fn srt_of(f: &Fx) -> String {
    let mut s = String::new();
    for (i, (a, b)) in f.cues.iter().enumerate() {
        s += &format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            ts(*a),
            ts(*b),
            if i == 0 { "MMMMMMMMMM" } else { "WWWWWWWWWW" }
        );
    }
    s
}
fn ass_of(f: &Fx) -> String {
    let mut s = String::from(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,30,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    for (i, (a, b)) in f.cues.iter().enumerate() {
        let t = if i == 0 { "MMMMMMMMMM" } else { "WWWWWWWWWW" };
        let t = if f.tag {
            format!("{{\\i1\\b1}}{t}")
        } else {
            t.to_string()
        };
        s += &format!(
            "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
            tsa(*a),
            tsa(*b),
            t
        );
    }
    s
}
/// (text frames in window, frames in window, cpu ticks)
fn play(url: String, subs: Vec<ExternalSubtitle>, id: i32, win: (f64, f64)) -> (u32, u32, u64) {
    let engine = MpvEngine::new().expect("libmpv");
    engine.load(load(url, subs));
    let mut buf = FrameBuffer::default();
    let (mut selected, mut listed) = (false, false);
    let (mut text_n, mut all_n) = (0, 0);
    let (c0, t0) = (cpu_ticks(), Instant::now());
    while t0.elapsed() < Duration::from_secs(20) {
        for ev in engine.poll_events() {
            if let EngineEvent::Tracks { subtitles, .. } = ev {
                listed |= subtitles.iter().any(|t| t.id == i64::from(id));
            }
        }
        if listed && !selected {
            engine.select_subtitle(id);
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
            if t > win.0 && t < win.1 {
                all_n += 1;
                text_n += u32::from(bright > 20);
            } else if t > win.1 + 0.2 {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    (text_n, all_n, cpu_ticks() - c0)
}

#[test]
#[ignore]
fn ab_bench() {
    let variant = std::env::var("AB").unwrap_or_else(|_| "base".into());
    let b = variant == "B";
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let p = |s: &str| {
        dir.join(format!("swiftly-ab-{pid}-{s}"))
            .to_string_lossy()
            .into_owned()
    };
    let plain = p("plain.mkv");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:size=640x360:rate=60:duration=7",
        "-c:v",
        "mpeg4",
        "-g",
        "10",
        &plain,
    ]);
    let fx = [
        Fx {
            name: "srt100",
            ass: false,
            tag: false,
            cues: [(0.8, 2.0), (2.1, 3.3)],
            win: (2.02, 2.08),
        },
        Fx {
            name: "srt300",
            ass: false,
            tag: false,
            cues: [(0.8, 2.0), (2.3, 3.5)],
            win: (2.03, 2.27),
        },
        Fx {
            name: "srt600",
            ass: false,
            tag: false,
            cues: [(0.8, 2.0), (2.6, 3.8)],
            win: (2.03, 2.57),
        },
        Fx {
            name: "srt1200_pause",
            ass: false,
            tag: false,
            cues: [(0.8, 2.0), (3.2, 4.4)],
            win: (2.03, 3.17),
        },
        Fx {
            name: "srt_overlap",
            ass: false,
            tag: false,
            cues: [(0.8, 2.4), (2.0, 3.6)],
            win: (1.0, 3.5),
        },
        Fx {
            name: "ass300",
            ass: true,
            tag: false,
            cues: [(0.8, 2.0), (2.3, 3.5)],
            win: (2.03, 2.27),
        },
        Fx {
            name: "ass300_tags",
            ass: true,
            tag: true,
            cues: [(0.8, 2.0), (2.3, 3.5)],
            win: (2.03, 2.27),
        },
        Fx {
            name: "ass1200_pause",
            ass: true,
            tag: false,
            cues: [(0.8, 2.0), (3.2, 4.4)],
            win: (2.03, 3.17),
        },
    ];
    let base = serve(vec![
        ("/s300.srt", srt_of(&fx[1]).into_bytes()),
        ("/s1200.srt", srt_of(&fx[3]).into_bytes()),
    ]);
    let ext = EXTERNAL_BASE as i32;
    for f in &fx {
        let raw = if f.ass { ass_of(f) } else { srt_of(f) };
        // B = the chain rule applied to the text first (what chained_sub would hand over); it only knows SRT/WebVTT.
        let text = if b && !f.ass {
            swiftly_playback::subtitle_cues::chain_text(&raw)
        } else {
            raw
        };
        let file = p(&format!("{}.{}", f.name, if f.ass { "ass" } else { "srt" }));
        std::fs::write(&file, &text).unwrap();
        let inside = p(&format!("{}-in.mkv", f.name));
        ffmpeg(&[
            "-i",
            &plain,
            "-i",
            &file,
            "-map",
            "0:v",
            "-map",
            "1:s",
            "-c:v",
            "copy",
            "-c:s",
            if f.ass { "ass" } else { "srt" },
            &inside,
        ]);
        let mut runs: Vec<(&str, (u32, u32, u64))> = vec![
            (
                "local",
                play(plain.clone(), vec![sub(file.clone(), "local")], ext, f.win),
            ),
            ("embedded", play(inside, vec![], 1, f.win)),
        ];
        if f.name == "srt300" || f.name == "srt1200_pause" {
            let path = if f.name == "srt300" {
                "/s300.srt"
            } else {
                "/s1200.srt"
            };
            runs.push((
                "http",
                play(
                    plain.clone(),
                    vec![sub(format!("{base}{path}"), "http")],
                    ext,
                    f.win,
                ),
            ));
        }
        for (kind, (t, a, c)) in runs {
            println!("ABROW\t{variant}\t{}\t{kind}\t{t}\t{a}\t{c}", f.name);
        }
    }
}
