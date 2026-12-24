//! "Bild: Zoomen" with real libmpv: the bars burnt into the film are found while it plays, then its real picture grows to
//! the sides of a wide window and stands in the middle, however uneven the bars are. Skips when libmpv is not installed.
#![cfg(feature = "mpv")]
use std::time::{Duration, Instant};
use swiftly_playback::engine::{EngineLoad, PictureMode, PlaybackEngine};
use swiftly_player_surface::mpv::MpvEngine;
use swiftly_player_surface::{FrameBuffer, FrameStatus, SurfaceEngine, VideoSurface};
use swiftly_rules::buffer_level::BufferLevel;

/// The window: 1600 x 720. The film is 1280 x 720 with a white picture of 528 rows in it. libmpv's software renderer cuts
/// on whole groups of rows, which in a film of 180 rows alone was a visible 3 % of the height.
const WINDOW: (u32, u32) = (1600, 720);

fn film(top: u32) -> EngineLoad {
    EngineLoad {
        url: format!(
            "av://lavfi:color=c=white:size=1280x528:rate=25:duration=30,pad=1280:720:0:{top}:black"
        ),
        headers: vec![],
        start: None,
        audio_server_index: None,
        subtitle_server_index: -1,
        external_subtitles: vec![],
        software_decode: true,
        buffer_level: BufferLevel::Normal,
        frame_rate_match: false,
        live: None,
    }
}

/// Plays until the newest frame passes `done`, at most `secs`.
fn play_until(
    e: &MpvEngine,
    buf: &mut FrameBuffer,
    secs: u64,
    done: impl Fn(&FrameBuffer) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        let _ = e.poll_events();
        if e.acquire_frame(WINDOW.0, WINDOW.1, buf) == FrameStatus::New && done(buf) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    false
}

/// The first and the last lit row in the middle of the frame.
fn lit(b: &FrameBuffer) -> Option<(usize, usize)> {
    let (w, h) = (b.width as usize, b.height as usize);
    let on = |y: &usize| b.rgba[(y * w + w / 2) * 4] > 128;
    Some(((0..h).find(on)?, (0..h).rfind(on)?))
}

#[test]
fn burnt_in_bars_are_cut_and_the_picture_stands_in_the_middle() {
    // Even bars, then uneven ones.
    for top in [96, 144] {
        let e = match MpvEngine::new() {
            Ok(e) => e,
            Err(m) => {
                swiftly_test_support::skip!(m.to_string());
            }
        };
        e.load(film(top));
        let mut buf = FrameBuffer::default();
        let first = top as usize;
        assert!(
            play_until(&e, &mut buf, 20, |b| lit(b) == Some((first, first + 527))),
            "the whole picture first, bars at {top}: {:?} at {}x{}",
            lit(&buf),
            buf.width,
            buf.height
        );
        assert_eq!((buf.width, buf.height), (1280, 720));
        assert!(e.letterbox().is_none(), "nothing is read without zoom");

        e.set_picture(PictureMode::Zoom);
        // 1.25 times as large: 660 rows, 30 of black above and below.
        let near = |b: &FrameBuffer| {
            lit(b).is_some_and(|(a, z)| a.abs_diff(30) <= 2 && z.abs_diff(689) <= 2)
        };
        assert!(
            play_until(&e, &mut buf, 20, |b| b.width == WINDOW.0 && near(b)),
            "zoomed, bars at {top}: {:?} at {}x{}, bars {:?}",
            lit(&buf),
            buf.width,
            buf.height,
            e.letterbox()
        );

        // Back to the whole picture.
        e.set_picture(PictureMode::Original);
        assert!(
            play_until(&e, &mut buf, 20, |b| b.width == 1280
                && lit(b) == Some((first, first + 527))),
            "the whole picture again, bars at {top}: {:?} at {}x{}, {:?}",
            lit(&buf),
            buf.width,
            buf.height,
            e.stats()
        );
        assert_eq!((buf.width, buf.height), (1280, 720));
    }
}
