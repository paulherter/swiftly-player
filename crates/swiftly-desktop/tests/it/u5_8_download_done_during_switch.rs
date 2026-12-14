//! u5-8: a subtitle download that finishes while another switch (here: a quality change whose plan is slow) is still
//! being planned. The panel closes and says the subtitle was added; the title must still load with the new track
//! once the running switch is over, or the track is neither in the menu nor on screen.
#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex};
use swiftly_desktop::login_screen::Pending;
use swiftly_desktop::player_host::{PlanAsk, Planner, SubtitleSearch, Switched};
use swiftly_desktop::player_screen::{PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{
    PlayerIntent, PlayerLayer, Quality, SubtitleHitRow, SubtitleSearchIntent, SubtitleSearchPart,
    SubtitleSearchPhase,
};

fn done() -> SubtitleSearchPart {
    SubtitleSearchPart {
        version: 2,
        phase: SubtitleSearchPhase::Done,
        title: "Untertitel suchen".into(),
        languages: Vec::new(),
        rows: Vec::new(),
        message: Some("Untertitel hinzugefügt.".into()),
        tracks: Vec::new(),
        added: 1,
        selected_track: Some(5),
    }
}

fn results() -> SubtitleSearchPart {
    SubtitleSearchPart {
        version: 1,
        phase: SubtitleSearchPhase::Results,
        rows: vec![SubtitleHitRow {
            id: "fx_1".into(),
            title: "Example.de.srt".into(),
            source_line: "SRT · Fixture".into(),
            meta_line: String::new(),
            rating: None,
            downloads: None,
            hearing_impaired: false,
            matches_file: false,
            busy: false,
        }],
        message: None,
        added: 0,
        selected_track: None,
        ..done()
    }
}

struct Scripted(Mutex<SubtitleSearchPart>);

impl SubtitleSearch for Scripted {
    fn part(&self) -> Arc<SubtitleSearchPart> {
        Arc::new(self.0.lock().unwrap().clone())
    }
    fn send(&self, intent: SubtitleSearchIntent) {
        *self.0.lock().unwrap() = match intent {
            SubtitleSearchIntent::Search { .. } => results(),
            SubtitleSearchIntent::Download { .. } => done(),
        };
    }
}

/// A planner whose plans stay open until the test answers them.
struct Host {
    asks: Mutex<Vec<PlanAsk>>,
    open: Mutex<Vec<std::sync::mpsc::Sender<Result<Switched, String>>>>,
    search: Arc<Scripted>,
}

impl Planner for Host {
    fn plan(&self, ask: PlanAsk) -> Pending<Result<Switched, String>> {
        let (tx, rx) = Pending::channel();
        self.asks.lock().unwrap().push(ask);
        self.open.lock().unwrap().push(tx);
        rx
    }
    fn quality(&self) -> Quality {
        Quality {
            direct_play: true,
            limit: 0,
        }
    }
    fn save_quality(&self, _quality: Quality) {}
    fn forget_prepared(&self) {}
    fn offers_subtitle_search(&self) -> bool {
        true
    }
    fn subtitle_search(&self, _item_id: &str) -> Option<Arc<dyn SubtitleSearch>> {
        Some(Arc::clone(&self.search) as Arc<dyn SubtitleSearch>)
    }
}

fn settle(s: &mut PlayerScreen, from: f64) -> f64 {
    let mut now = from;
    for _ in 0..40 {
        now += 16.0;
        let _ = s.frame(now);
    }
    now
}

fn tap(s: &mut PlayerScreen, key: &str, now: f64) -> f64 {
    let [x, y, w, h] = s
        .frame_of(key)
        .unwrap_or_else(|| panic!("no control {key}"));
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    s.touch_down(cx, cy, now);
    s.touch_up(cx, cy, now + 40.0);
    settle(s, now + 40.0)
}

#[test]
fn a_download_that_finishes_during_a_switch_still_loads_the_new_track() {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let host = Arc::new(Host {
        asks: Mutex::new(Vec::new()),
        open: Mutex::new(Vec::new()),
        search: Arc::new(Scripted(Mutex::new(SubtitleSearchPart {
            phase: SubtitleSearchPhase::Idle,
            ..results()
        }))),
    });
    s.set_planner(Arc::clone(&host) as Arc<dyn Planner>);
    let _ = s.frame(0.0);
    let mut now = settle(&mut s, 0.0);
    // A quality change: its plan is asked and stays open (a slow server).
    s.send_intent(PlayerIntent::Quality(Some(4_000_000)), now);
    now = settle(&mut s, now);
    assert_eq!(
        host.asks.lock().unwrap().len(),
        1,
        "precondition: the quality change asked for a plan"
    );
    assert_eq!(host.asks.lock().unwrap()[0].subtitle, None);
    // Meanwhile: Tracks layer, search, download. The download ends in `Done` with stream 5 as the new track.
    s.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Tracks)), now);
    now = settle(&mut s, now);
    now = tap(&mut s, "search:open", now);
    now = tap(&mut s, "search:dl:fx_1", now);
    assert!(
        s.vm().controls().layer.is_none(),
        "the panel closed on Done"
    );
    // The slow plan fails (or ends): the switch is over.
    for tx in host.open.lock().unwrap().drain(..) {
        let _ = tx.send(Err("Zeitüberschreitung".into()));
    }
    now = settle(&mut s, now);
    let _ = settle(&mut s, now);
    let asks = host.asks.lock().unwrap();
    assert!(
        asks.iter().any(|a| a.subtitle == Some(5)),
        "the download said \"Untertitel hinzugefügt.\" and closed, but the title was never loaded with track 5: {:?}",
        asks.iter()
            .map(|a| (a.reload, a.subtitle))
            .collect::<Vec<_>>()
    );
}
