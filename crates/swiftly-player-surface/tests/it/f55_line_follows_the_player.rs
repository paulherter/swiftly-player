//! F-55: a subtitle line without any delay is on screen exactly while the file says so: after off and on again inside
//! the line, after a seek out of it and back, and after the same title is loaded again. Real libmpv, the text is the cue
//! the engine hands out. Skips when libmpv is not installed.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::time::{Duration, Instant};
use swiftly_playback::engine::{CueBody, EngineEvent, EngineLoad, PlaybackEngine};
use swiftly_player_surface::mpv::MpvEngine;
use swiftly_player_surface::{FrameBuffer, SurfaceEngine, VideoSurface};
use swiftly_rules::buffer_level::BufferLevel;

/// Two overlapping lines, a gap, and a last line of a tenth of a second.
const SRT: &str = "1\n00:00:02,000 --> 00:00:04,000\nfirst\n\n2\n00:00:03,000 --> 00:00:05,000\nsecond\n\n3\n00:00:08,000 --> 00:00:08,100\nlast\n";

struct Player {
    engine: MpvEngine,
    buf: FrameBuffer,
    line: String,
    listed: bool,
    landed: bool,
    /// Every line that came up, in order.
    seen: Vec<String>,
}

impl Player {
    fn step(&mut self) {
        for ev in self.engine.poll_events() {
            match ev {
                EngineEvent::Tracks { subtitles, .. } => {
                    self.listed = subtitles.iter().any(|t| t.id == 1);
                }
                EngineEvent::SeekLanded { .. } => self.landed = true,
                EngineEvent::Cues(cues) => {
                    self.line = cues
                        .iter()
                        .map(|c| match &c.body {
                            CueBody::Text(t) => t.clone(),
                            _ => String::new(),
                        })
                        .collect();
                    if !self.line.is_empty() {
                        self.seen.push(self.line.clone());
                    }
                }
                _ => {}
            }
        }
        let _ = self.engine.acquire_frame(320, 180, &mut self.buf);
        std::thread::sleep(Duration::from_millis(3));
    }

    fn until(&mut self, what: &str, ok: impl Fn(&Player) -> bool) {
        let t0 = Instant::now();
        while !ok(self) {
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "{what}: line {:?} at {:?}",
                self.line,
                self.engine.clock_now()
            );
            self.step();
        }
    }

    fn open(&mut self, url: &str) {
        (self.listed, self.landed) = (false, false);
        self.engine.load(EngineLoad {
            url: url.to_owned(),
            headers: vec![],
            start: None,
            audio_server_index: None,
            subtitle_server_index: 1,
            external_subtitles: vec![],
            software_decode: true,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: false,
            live: None,
        });
        self.until("the track list", |p| p.listed);
        self.engine.select_subtitle(1);
    }

    fn seek(&mut self, to: f64) {
        self.landed = false;
        self.engine.seek(to);
        self.until("the seek", |p| p.landed);
    }
}

#[test]
fn a_line_without_a_delay_follows_off_on_seek_and_a_second_load() {
    let engine = match MpvEngine::new() {
        Ok(e) => e,
        Err(m) => {
            swiftly_test_support::skip!(m.to_string());
        }
    };
    let base = std::env::temp_dir().join(format!("swiftly-f55-{}", std::process::id()));
    let (srt, mkv) = (base.with_extension("srt"), base.with_extension("mkv"));
    std::fs::write(&srt, SRT).unwrap();
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "quiet", "-y", "-f", "lavfi", "-i"])
        .arg("color=c=black:size=320x180:rate=30:duration=12")
        .arg("-i")
        .arg(&srt)
        .args([
            "-map", "0:v", "-map", "1:s", "-c:v", "mpeg4", "-g", "10", "-c:s", "srt",
        ])
        .arg(&mkv)
        .status()
        .is_ok_and(|s| s.success());
    assert!(made, "ffmpeg is needed for this check");
    let url = mkv.to_string_lossy().into_owned();
    let mut p = Player {
        engine,
        buf: FrameBuffer::default(),
        line: String::new(),
        listed: false,
        landed: false,
        seen: vec![],
    };
    p.open(&url);
    p.until("the first line", |p| p.line == "first");

    // Off and on again while the line stands.
    p.engine.pause();
    p.engine.select_subtitle(-1);
    p.until("off", |p| p.line.is_empty());
    p.engine.select_subtitle(1);
    p.until("on again inside the line", |p| p.line == "first");

    // Out of the line into the gap, and back into the overlap.
    p.seek(6.0);
    p.until("nothing in the gap", |p| p.line.is_empty());
    p.seek(3.5);
    p.until("both lines of the overlap", |p| {
        p.line.contains("first") && p.line.contains("second")
    });

    // The same title again, from inside a line: the old line does not stand over the start.
    p.open(&url);
    p.until("no line at the start", |p| p.line.is_empty());
    p.seen.clear();
    p.engine.play();
    p.until("the first line of the second load", |p| p.line == "first");
    assert_eq!(p.seen, ["first"], "a line came up before its time");
    assert!(p.engine.clock_now().is_some_and(|t| t >= 1.9));

    // A last line of a tenth of a second comes up and leaves.
    p.seek(7.0);
    p.seen.clear();
    p.until("past the last line", |p| {
        p.engine.clock_now().is_some_and(|t| t > 8.6)
    });
    assert_eq!(p.seen, ["last"]);
    assert_eq!(p.line, "");
    drop(p);
    std::fs::remove_file(&srt).ok();
    std::fs::remove_file(&mkv).ok();
}
