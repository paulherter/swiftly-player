//! A subtitle line the app draws stands in the PICTURE, not in the window (`SubtitleOverlay.show`: everything is measured
//! from `visible` = picture ∩ window): its bottom gap, its centre, its widest line, its text size and the raised step. A
//! 2.39:1 film in a 1280 x 800 window had its line in the black bar under the film.
//! Runs without libmpv: a made-up engine names the size of its film, hands over flat grey pictures and one cue.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::arc_with_non_send_sync
)]

use std::sync::{Arc, Mutex};
use swiftly_desktop::frame_surface::app_cx;
use swiftly_desktop::player_screen::{LiveEngine, PlayerScreen};
use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_layout::Size;
use swiftly_model::MediaStream;
use swiftly_playback::engine::{
    Cue, CueBody, EngineEvent, EngineLoad, EngineState, PipCmd, PlaybackEngine, SubtitleRoute,
};
use swiftly_playback::player_state::EngineRequest;
use swiftly_rules::buffer_level::BufferLevel;
use swiftly_settings::{JsonFileStore, KeyValueStore, Value};
use swiftly_support::subtitle::{Position, SubtitleLook};
use swiftly_ui::{Env, Idiom};
use swiftly_vm::{PlayerIntent, PlayerSpec, Reporter};

/// The flat grey of the film: the bars beside it are black, the half black box on it is `GREY / 2`.
const GREY: u8 = 120;
const SHORT: &str = "Hallo Welt";
const LONG: &str = "Das ist eine sehr lange Zeile, die in jedem Fenster umbrechen muss, weil sie viel mehr Wörter hat, als in einer einzigen Zeile unter einem Film Platz haben können";

struct Still;
impl PlaybackEngine for Still {
    fn live_edge(&self) {}
    fn load(&self, _request: EngineLoad) {}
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

/// The host side of the engine: a film of `size` pixels, as flat grey pictures of its own shape.
struct Film {
    size: (u32, u32),
    events: Mutex<Vec<EngineEvent>>,
}
impl LiveEngine for Film {
    fn events(&self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.events.lock().unwrap())
    }
    fn frame(&self, _w: u32, _h: u32, sink: &mut dyn FnMut(u32, u32, &[u8])) {
        let (w, h) = (self.size.0 / 4, self.size.1 / 4);
        let rgba = [GREY, GREY, GREY, 255].repeat((w * h) as usize);
        sink(w, h, &rgba);
    }
    fn source_size(&self) -> Option<(u32, u32)> {
        Some(self.size)
    }
}

struct Quiet;
impl Reporter for Quiet {
    fn report(&self, _message: swiftly_vm::ReportMessage) {}
}

fn spec() -> PlayerSpec {
    let stream = |index: i64, kind: &str, codec: &str| MediaStream {
        index: Some(index),
        type_: Some(kind.into()),
        codec: Some(codec.into()),
        ..MediaStream::default()
    };
    PlayerSpec {
        item_id: "film".into(),
        title: "Film".into(),
        plan: ReportPlan {
            play_session_id: None,
            media_source_id: None,
            method: PlayMethod::DirectPlay,
        },
        request: EngineRequest {
            item_id: "film".into(),
            streams: vec![
                stream(0, "Video", "h264"),
                stream(1, "Audio", "aac"),
                stream(2, "Subtitle", "subrip"),
            ],
            runtime: 2700.0,
            subtitle_files: Vec::new(),
            url: "demo://film".into(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        start_at: 0.0,
        audio_index: None,
        subtitle_index: -1,
        next: None,
        series_id: None,
        track_title: None,
        downloaded: false,
        playback: swiftly_vm::Playback::Vod,
    }
}

/// One film in one window, and where its picture must be on screen (x, y, w, h in points).
struct Case {
    name: &'static str,
    film: (u32, u32),
    window: (f32, f32),
    fill: bool,
    raised: bool,
    picture: (f32, f32, f32, f32),
}

const CASES: [Case; 6] = [
    Case {
        name: "16:9 in 1280x800",
        film: (1920, 1080),
        window: (1280.0, 800.0),
        fill: false,
        raised: false,
        picture: (0.0, 40.0, 1280.0, 720.0),
    },
    Case {
        name: "2.39:1 in 1280x800",
        film: (1920, 804),
        window: (1280.0, 800.0),
        fill: false,
        raised: false,
        picture: (0.0, 132.0, 1280.0, 536.0),
    },
    Case {
        name: "2.39:1 in 1280x800, raised",
        film: (1920, 804),
        window: (1280.0, 800.0),
        fill: false,
        raised: true,
        picture: (0.0, 132.0, 1280.0, 536.0),
    },
    Case {
        name: "4:3 in 1600x900",
        film: (1440, 1080),
        window: (1600.0, 900.0),
        fill: false,
        raised: false,
        picture: (200.0, 0.0, 1200.0, 900.0),
    },
    Case {
        name: "16:9 full screen",
        film: (1920, 1080),
        window: (1920.0, 1080.0),
        fill: false,
        raised: false,
        picture: (0.0, 0.0, 1920.0, 1080.0),
    },
    // Filled, the film is larger than the window: the window's edge counts.
    Case {
        name: "2.39:1 filling 1280x800",
        film: (1920, 804),
        window: (1280.0, 800.0),
        fill: true,
        raised: false,
        picture: (0.0, 0.0, 1280.0, 800.0),
    },
];

/// What is seen of the line: the bounds of its white ink in the whole window and of its dark box on the grey film
/// (x0, y0, x1, y1; the last two are one past the end).
#[derive(Debug)]
struct Seen {
    ink: (f32, f32, f32, f32),
    dark: (f32, f32, f32, f32),
}

fn bounds(points: impl Iterator<Item = (usize, usize)>) -> Option<(f32, f32, f32, f32)> {
    points.fold(None, |b, (x, y)| {
        let (x, y) = (x as f32, y as f32);
        Some(
            b.map_or((x, y, x + 1.0, y + 1.0), |b: (f32, f32, f32, f32)| {
                (b.0.min(x), b.1.min(y), b.2.max(x + 1.0), b.3.max(y + 1.0))
            }),
        )
    })
}

/// Plays the case's film with `text` on and returns what the window shows once the controls are gone.
fn play(case: &Case, text: Option<&str>) -> Option<Seen> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let path =
        std::env::temp_dir().join(format!("subtitle-picture-{}-{n}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let store = Arc::new(JsonFileStore::open(path.clone()).unwrap());
    if case.raised {
        let look = SubtitleLook {
            position: Position::Raised,
            ..SubtitleLook::STANDARD
        };
        store
            .set("utAussehen", Value::Data(look.encoded()))
            .unwrap();
    }
    let film = Arc::new(Film {
        size: case.film,
        events: Mutex::new(vec![
            EngineEvent::LoadFinished { attempt: 1 },
            EngineEvent::Duration(2700.0),
            EngineEvent::State(EngineState::Playing),
            EngineEvent::FirstFrame,
        ]),
    });
    let mut screen = PlayerScreen::live(
        Env::new(Size::new(case.window.0, case.window.1), 1.0, Idiom::Desktop),
        app_cx(),
        0.0,
        spec(),
        ("Film".into(), String::new()),
        Arc::new(Still),
        Arc::clone(&film) as Arc<dyn LiveEngine>,
        Arc::new(Quiet),
        |_| {},
    );
    screen.set_store(store, 0.0);
    let (mut now, mut position) = (0.0, 25.0);
    let mut run = |screen: &mut PlayerScreen, ms: f64| {
        let end = now + ms;
        while now < end {
            now += 50.0;
            position += 0.05;
            film.events.lock().unwrap().push(EngineEvent::Clock {
                position,
                source_time: position,
            });
            let _ = screen.frame(now);
        }
        now
    };
    let at = run(&mut screen, 500.0);
    if case.fill {
        screen.pinch(2.0, at);
    }
    if let Some(text) = text {
        screen.send_intent(PlayerIntent::SelectSubtitle(2), at);
        let at = run(&mut screen, 200.0);
        screen.engine_event(
            EngineEvent::Cues(vec![Cue {
                id: 1,
                start: 0.0,
                end: 9999.0,
                body: CueBody::Text(text.into()),
            }]),
            at,
        );
    }
    let at = run(&mut screen, 8000.0);
    assert!(
        !screen.vm().controls().visible,
        "{}: the controls are still up",
        case.name
    );
    let (list, _) = screen.frame(at + 16.0);
    let img = screen.render_software(&list);
    let _ = std::fs::remove_file(&path);
    let (w, h) = (case.window.0 as usize, case.window.1 as usize);
    let (px, py, pw, ph) = case.picture;
    // The film really lies where the case says: grey just inside its corners.
    for (x, y) in [
        (px + 3.0, py + 3.0),
        (px + pw - 4.0, py + 3.0),
        (px + 3.0, py + ph - 4.0),
        (px + pw - 4.0, py + ph - 4.0),
    ] {
        let p = img.pixel(x as usize, y as usize);
        assert!(
            p[..3].iter().all(|c| c.abs_diff(GREY) < 6),
            "{}: no film at {x},{y}: {p:?}",
            case.name
        );
    }
    let all = || (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)));
    let ink = bounds(all().filter(|&(x, y)| img.pixel(x, y)[..3].iter().all(|c| *c > 200)))?;
    // Two points inside the film, so that its soft edge towards the bars is no box.
    let inside = |x: usize, y: usize| {
        let (x, y) = (x as f32, y as f32);
        x >= px + 2.0 && x < px + pw - 2.0 && y >= py + 2.0 && y < py + ph - 2.0
    };
    let dark = bounds(all().filter(|&(x, y)| {
        inside(x, y)
            && img.pixel(x, y)[..3]
                .iter()
                .all(|c| c.abs_diff(GREY / 2) < 12)
    }))
    .unwrap_or((0.0, 0.0, 0.0, 0.0));
    Some(Seen { ink, dark })
}

/// The text size of the default look in a picture `h` points high.
fn text_size(h: f32) -> f32 {
    (h * 0.0625 * 0.78).round()
}

/// Every fault of the line, not only the first: a red run names all cases.
fn faults(case: &Case) -> Vec<String> {
    let (px, py, pw, ph) = case.picture;
    let size = text_size(ph);
    let mut out = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            out.push(format!("{}: {what}", case.name));
        }
    };
    let short = play(case, Some(SHORT)).expect("the short line is on screen");
    let long = play(case, Some(LONG)).expect("the long line is on screen");
    eprintln!("{}: short {short:?} long {long:?}", case.name);
    for (which, s) in [("short", &short), ("long", &long)] {
        let (ink, dark) = (s.ink, s.dark);
        check(
            ink.0 >= px && ink.1 >= py && ink.2 <= px + pw && ink.3 <= py + ph,
            format!(
                "the {which} text {ink:?} leaves the picture {:?}",
                case.picture
            ),
        );
        check(
            dark.0 < ink.0 && dark.1 < ink.1 && dark.2 > ink.2 && dark.3 > ink.3,
            format!("the {which} box {dark:?} is not whole around its text {ink:?}"),
        );
        // 16 points under the line (its outline takes no room, as on Apple), the box reaches 0.1 em below the text itself;
        // 7 % of the picture more when raised.
        let raise = if case.raised { 0.07 * ph } else { 0.0 };
        let want = py + ph - 16.0 - raise + size * 0.1;
        check(
            (dark.3 - want).abs() <= 1.5,
            format!("the {which} box ends at {}, expected {want:.1}", dark.3),
        );
        let middle = (dark.0 + dark.2) / 2.0;
        check(
            (middle - (px + pw / 2.0)).abs() <= 1.5,
            format!("the {which} box stands around {middle}"),
        );
    }
    // The box of one line is one line of the text size high (1.21 em of Inter and 0.1 em above and below).
    let line = (short.dark.3 - short.dark.1) / size;
    check(
        (1.3..=1.6).contains(&line),
        format!("one line is {line:.2} em high at a text size of {size}"),
    );
    let widest = pw * 0.9;
    let wide = long.ink.2 - long.ink.0;
    check(
        wide <= widest + 1.0 && wide > widest * 0.6,
        format!("the long line is {wide} wide, at most {widest} fit"),
    );
    out
}

#[test]
fn the_line_stands_inside_the_visible_picture() {
    let out: Vec<String> = CASES.iter().flat_map(faults).collect();
    assert!(out.is_empty(), "{} faults:\n{}", out.len(), out.join("\n"));
}

/// The counter-check of the measure: without a cue nothing white and no box is found.
#[test]
fn without_a_cue_the_window_holds_no_line() {
    assert!(play(&CASES[0], None).is_none());
}
