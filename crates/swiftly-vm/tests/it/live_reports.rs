//! The live reports of the player view model (session-lessons): one `Start` per handle, none before the
//! handle has a stream id, and the answer of a `Start` belongs to the handle it was sent for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::vod_rig as rig;

use std::sync::{Arc, Mutex};

use rig::{Fake, spec};
use swiftly_livetv::{ChannelId, SeekInfo};
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_playback::track_label::LabelText;
use swiftly_vm::{
    LiveInfo, OutcomeFn, Playback, PlayerIntent, PlayerPrefs, PlayerSpec, PlayerVm, ReportKind,
    ReportMessage, ReportOutcome, Reporter,
};

struct Words;
impl LabelText for Words {
    fn language_name(&self, _code: &str) -> Option<String> {
        None
    }
    fn knows_code(&self, _code: &str) -> bool {
        false
    }
    fn unknown(&self) -> String {
        "unbekannt".into()
    }
    fn forced(&self) -> String {
        "Erzwungen".into()
    }
    fn hearing_impaired(&self) -> String {
        "Hörgeschädigt".into()
    }
    fn file(&self) -> String {
        "Datei".into()
    }
}

/// Keeps every report and holds back the answers of the starts until the test releases them.
#[derive(Default)]
struct Desk {
    sent: Mutex<Vec<ReportMessage>>,
    answers: Mutex<Vec<OutcomeFn>>,
}

impl Reporter for Desk {
    fn report(&self, message: ReportMessage) {
        self.sent.lock().unwrap().push(message);
    }
    fn report_acked(&self, message: ReportMessage, on_outcome: OutcomeFn) {
        self.sent.lock().unwrap().push(message);
        self.answers.lock().unwrap().push(on_outcome);
    }
}

impl Desk {
    fn starts(&self) -> usize {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|m| matches!(m.kind, ReportKind::Start))
            .count()
    }
    /// Answers the oldest unanswered start.
    fn answer(&self, outcome: ReportOutcome) {
        let f = self.answers.lock().unwrap().remove(0);
        f(outcome);
    }
}

fn live_spec(g: u64, id: Option<&str>) -> PlayerSpec {
    let mut s = spec(0.0, false);
    s.playback = Playback::Live(LiveInfo {
        live_stream_id: id.map(Into::into),
        channel: ChannelId("ch1".into()),
        handle_gen: g,
        seek: SeekInfo::Window { seconds: 1800 },
        dvr_seconds: 1800,
    });
    s.request.runtime = 0.0;
    s
}

fn player(spec: PlayerSpec) -> (PlayerVm<Fake, Desk>, Arc<Desk>) {
    let desk = Arc::new(Desk::default());
    let vm = PlayerVm::new(
        Arc::new(Fake::default()),
        desk.clone(),
        Arc::new(Words),
        PlayerPrefs::default(),
        spec,
        100.0,
    );
    vm.start(100.0);
    (vm, desk)
}

/// First picture at `t0`, then 500 ms ticks until `to`.
fn run(vm: &PlayerVm<Fake, Desk>, t0: f64, to: f64) {
    let e = |ev| vm.engine_event(ev, t0);
    e(EngineEvent::LoadFinished { attempt: 1 });
    e(EngineEvent::State(EngineState::Playing));
    e(EngineEvent::FirstFrame);
    let mut t = t0;
    while t < to {
        t += 0.5;
        vm.engine_event(
            EngineEvent::Clock {
                position: 100.0 + (t - t0),
                source_time: 100.0 + (t - t0),
            },
            t,
        );
        vm.display_tick(t - 0.25);
        vm.tick(t);
    }
}

#[test]
fn a_reload_of_the_same_handle_sends_no_second_start() {
    let (vm, desk) = player(live_spec(1, Some("ls-1")));
    run(&vm, 101.0, 121.0);
    assert_eq!(desk.starts(), 1);
    // An audio or subtitle change reloads the title with the same handle.
    vm.load_title(live_spec(1, Some("ls-1")), 125.0);
    run(&vm, 126.0, 146.0);
    assert_eq!(
        desk.starts(),
        1,
        "{:?}",
        desk.sent
            .lock()
            .unwrap()
            .iter()
            .map(|m| m.kind)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_new_handle_sends_its_own_start() {
    let (vm, desk) = player(live_spec(1, Some("ls-1")));
    run(&vm, 101.0, 121.0);
    vm.load_title(live_spec(2, Some("ls-2")), 125.0);
    run(&vm, 126.0, 146.0);
    assert_eq!(desk.starts(), 2);
}

#[test]
fn a_channel_without_a_stream_id_sends_no_report_at_all() {
    let (vm, desk) = player(live_spec(1, None));
    run(&vm, 101.0, 141.0);
    vm.send(PlayerIntent::Close, 141.0);
    assert!(
        desk.sent.lock().unwrap().is_empty(),
        "no film report with a channel id: {:?}",
        desk.sent.lock().unwrap()
    );
}

#[test]
fn the_ack_of_a_start_marks_its_own_handle_and_tells_the_hook() {
    let (vm, desk) = player(live_spec(1, Some("ls-1")));
    let told = Arc::new(Mutex::new(Vec::new()));
    let sink = told.clone();
    vm.on_live_start_acked(move |g| sink.lock().unwrap().push(g));
    run(&vm, 101.0, 121.0);
    assert!(!vm.live_start_acked());
    desk.answer(ReportOutcome::Sent);
    assert!(vm.live_start_acked());
    assert_eq!(*told.lock().unwrap(), vec![1]);
}

#[test]
fn a_failed_start_is_not_an_ack() {
    let (vm, desk) = player(live_spec(1, Some("ls-1")));
    let told = Arc::new(Mutex::new(Vec::new()));
    let sink = told.clone();
    vm.on_live_start_acked(move |g| sink.lock().unwrap().push(g));
    run(&vm, 101.0, 121.0);
    desk.answer(ReportOutcome::TimedOut);
    assert!(!vm.live_start_acked());
    assert!(told.lock().unwrap().is_empty());
}

#[test]
fn a_late_ack_of_an_old_handle_never_marks_the_new_one() {
    let (vm, desk) = player(live_spec(1, Some("ls-1")));
    let told = Arc::new(Mutex::new(Vec::new()));
    let sink = told.clone();
    vm.on_live_start_acked(move |g| sink.lock().unwrap().push(g));
    run(&vm, 101.0, 121.0);
    // The zap loads handle 2 while the start of handle 1 is still out.
    vm.load_title(live_spec(2, Some("ls-2")), 125.0);
    run(&vm, 126.0, 146.0);
    desk.answer(ReportOutcome::Sent); // the old start answers late
    assert!(!vm.live_start_acked(), "handle 2 has not been acknowledged");
    assert!(
        told.lock().unwrap().is_empty(),
        "{:?}",
        told.lock().unwrap()
    );
    desk.answer(ReportOutcome::Sent);
    assert!(vm.live_start_acked());
    assert_eq!(*told.lock().unwrap(), vec![2]);
}

#[test]
fn a_channel_tuned_after_a_stop_loads_again_and_waits_for_its_own_picture() {
    let (vm, _desk) = player(live_spec(1, Some("ls-1")));
    run(&vm, 101.0, 105.0);
    assert!(vm.picture_shown());
    vm.send(PlayerIntent::Close, 106.0);
    // The same player takes the next channel (a live session keeps one player): its picture is not shown yet.
    vm.load_title(live_spec(1, Some("ls-2")), 110.0);
    assert!(
        !vm.picture_shown(),
        "a stale picture flag hides the spinner over a black screen"
    );
}
