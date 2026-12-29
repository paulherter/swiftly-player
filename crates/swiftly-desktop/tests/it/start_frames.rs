//! Between the answer to a start and the first picture the player asks for its frames itself: the app keeps no time after a
//! start any more (`Suite::live_idle`), and a window that shows a player gets no look four times a second either.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use swiftly_desktop::player_screen::{LiveEngine, NoReports, PlayerScreen, SimEngine};
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_layout::Size;
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_playback::player_state::EngineRequest;
use swiftly_rules::buffer_level::BufferLevel;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::PlayerSpec;

/// An engine that has nothing to say yet. It wakes the host by itself, so playing alone asks for no frames.
struct Silent;
impl LiveEngine for Silent {
    fn events(&self) -> Vec<EngineEvent> {
        Vec::new()
    }
    fn frame(&self, _w: u32, _h: u32, _sink: &mut dyn FnMut(u32, u32, &[u8])) {}
    fn wake_driven(&self) -> bool {
        true
    }
}

pub(crate) fn spec() -> PlayerSpec {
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
            streams: Vec::new(),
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

fn says(nodes: &[A11yNode], text: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.label.contains(text) || says(&n.children, text))
}

fn env() -> Env {
    Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop)
}

/// An engine that opens its file for ever, as a slow server makes it: it says once that it loads (mpv does at
/// `START_FILE`) and nothing after that.
#[derive(Default)]
pub(crate) struct Opening(AtomicBool);
impl LiveEngine for Opening {
    fn events(&self) -> Vec<EngineEvent> {
        if self.0.swap(true, Ordering::SeqCst) {
            return Vec::new();
        }
        vec![EngineEvent::State(EngineState::Loading)]
    }
    fn frame(&self, _w: u32, _h: u32, _sink: &mut dyn FnMut(u32, u32, &[u8])) {}
    fn wake_driven(&self) -> bool {
        true
    }
}

/// The start is answered and the player open, but its engine shows nothing for two minutes: every frame asks for the next.
#[test]
fn a_player_without_a_picture_asks_for_every_frame() {
    no_picture_for_two_minutes(Arc::new(Silent));
}

/// The same while the engine says that it loads: only the engine itself may say that the title plays.
#[test]
fn a_player_that_still_loads_asks_for_every_frame() {
    no_picture_for_two_minutes(Arc::new(Opening::default()));
}

fn no_picture_for_two_minutes(feed: Arc<dyn LiveEngine>) {
    let cx = Cx::deterministic();
    let mut s = Suite::new(env(), cx.clone());
    s.show_player(PlayerScreen::live(
        env(),
        cx,
        0.0,
        spec(),
        ("Film".into(), String::new()),
        Arc::new(SimEngine::default()),
        feed,
        Arc::new(NoReports),
        |_| {},
    ));
    for i in 0..480 {
        let now = f64::from(i) * 250.0;
        assert!(s.frame(now).1, "at {now} ms the window goes to sleep");
        let player = s.player().expect("the player");
        assert!(player.wants_frame(), "at {now} ms the player rests");
    }
}

/// An engine that opens its file for a while and then says that it cannot. It only answers when it is asked, so what it says
/// is heard in a frame the player wanted by itself.
#[derive(Default)]
struct Broken(AtomicU32);
impl Broken {
    /// The looks it takes until it gives up.
    const LOOKS: u32 = 120;
}
impl LiveEngine for Broken {
    fn events(&self) -> Vec<EngineEvent> {
        match self.0.fetch_add(1, Ordering::SeqCst) {
            0 => vec![EngineEvent::State(EngineState::Loading)],
            Self::LOOKS => vec![EngineEvent::LoadFailed {
                attempt: 1,
                message: "Zeitüberschreitung".into(),
                kind: None,
            }],
            _ => Vec::new(),
        }
    }
    fn frame(&self, _w: u32, _h: u32, _sink: &mut dyn FnMut(u32, u32, &[u8])) {}
    fn wake_driven(&self) -> bool {
        true
    }
}

/// The engine cannot open the file: the page that says so comes with the frames the player asks for, without any input.
#[test]
fn the_page_of_a_failed_start_comes_by_itself() {
    crate::common::pin_german();
    let cx = Cx::deterministic();
    let mut s = Suite::new(env(), cx.clone());
    s.show_player(PlayerScreen::live(
        env(),
        cx,
        0.0,
        spec(),
        ("Film".into(), String::new()),
        Arc::new(SimEngine::default()),
        Arc::new(Broken::default()),
        Arc::new(NoReports),
        |_| {},
    ));
    let mut now = 0.0;
    let mut more = s.frame(now).1;
    let up = |s: &mut Suite| {
        says(
            &s.player().expect("the player").a11y_nodes(),
            "Das startet nicht",
        )
    };
    assert!(!up(&mut s), "the page is up before anything failed");
    while !up(&mut s) {
        assert!(more, "at {now} ms no frame is asked for and no page is up");
        assert!(now < 20_000.0, "the page never comes");
        now += 16.0;
        more = s.frame(now).1;
    }
}
