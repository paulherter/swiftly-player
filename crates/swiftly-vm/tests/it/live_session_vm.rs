//! The live session view model over a fake provider: the zap flow, stale and late opens, the one
//! close per handle (by `Stopped` only after an acknowledged start), the persisted open stream and
//! the crash recovery.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;
use crate::vod_rig as rig;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::script::wait_for;
use common::{Gate, Pool, pool};
use rig::{Fake, spec};
use swiftly_jellyfin::PlayMethod;
use swiftly_l10n::Locale;
use swiftly_library::MemoryStore;
use swiftly_livetv::live_session::Phase;
use swiftly_livetv::provider::{Page, SessionIds};
use swiftly_livetv::{
    Availability, ChannelId, ChannelPage, CloseRef, CloseVia, FavOrigin, GuideFailure, GuideScope,
    LiveStreamHandle, LiveTvProvider, Program, ProgramId, SecretUrl, SeekInfo, ServerFamily,
    TuneFailure, TuneRef, UtcMs,
};
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_playback::track_label::LabelText;
use swiftly_vm::live_session_vm::{LiveIntent, LiveSessionVm, SessionStore};
use swiftly_vm::{
    Clock, Host, OutcomeFn, PlayerPrefs, PlayerSpec, PlayerVm, ReportKind, ReportMessage,
    ReportOutcome, Reporter, Sleeper,
};

// ---- fakes ---------------------------------------------------------------------------------

struct Words;
impl LabelText for Words {
    fn language_name(&self, _c: &str) -> Option<String> {
        None
    }
    fn knows_code(&self, _c: &str) -> bool {
        false
    }
    fn unknown(&self) -> String {
        "?".into()
    }
    fn forced(&self) -> String {
        "f".into()
    }
    fn hearing_impaired(&self) -> String {
        "h".into()
    }
    fn file(&self) -> String {
        "d".into()
    }
}

#[derive(Default)]
struct Desk {
    sent: Mutex<Vec<ReportMessage>>,
    answers: Mutex<Vec<OutcomeFn>>,
}
impl Reporter for Desk {
    fn report(&self, m: ReportMessage) {
        self.sent.lock().unwrap().push(m);
    }
    fn report_acked(&self, m: ReportMessage, f: OutcomeFn) {
        self.sent.lock().unwrap().push(m);
        self.answers.lock().unwrap().push(f);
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
    fn answer(&self, i: usize, o: ReportOutcome) {
        let f = self.answers.lock().unwrap().remove(i);
        f(o);
    }
}

/// Sleeps that return when the test fires them: `fire(seconds)` releases the oldest sleep of that length.
#[derive(Default)]
struct Timers(Mutex<Vec<(f64, bool, Arc<Gate>)>>);
impl Timers {
    fn asked(&self, seconds: f64) -> usize {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|t| (t.0 - seconds).abs() < 1e-6)
            .count()
    }
    /// Waits for the n-th (0-based) sleep of that length to exist, then releases it.
    fn fire(&self, seconds: f64, n: usize) {
        wait_for("a sleep", || self.asked(seconds) > n);
        let g = {
            let t = self.0.lock().unwrap();
            let i = t
                .iter()
                .enumerate()
                .filter(|(_, t)| (t.0 - seconds).abs() < 1e-6)
                .nth(n)
                .unwrap()
                .0;
            Arc::clone(&t[i].2)
        };
        g.open();
    }
}
impl Sleeper for Timers {
    fn sleep(
        &self,
        seconds: f64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        let g = Arc::new(Gate::default());
        self.0
            .lock()
            .unwrap()
            .push((seconds, false, Arc::clone(&g)));
        g.wait()
    }
}

struct Clk;
impl Clock for Clk {
    fn now(&self) -> f64 {
        1_000.0
    }
}

#[derive(Default)]
struct Mem {
    last: Mutex<Option<String>>,
    open: Mutex<Option<String>>,
}
impl SessionStore for Mem {
    fn last(&self) -> Option<String> {
        self.last.lock().unwrap().clone()
    }
    fn set_last(&self, v: Option<String>) {
        *self.last.lock().unwrap() = v;
    }
    fn open(&self) -> Option<String> {
        self.open.lock().unwrap().clone()
    }
    fn set_open(&self, v: Option<String>) {
        *self.open.lock().unwrap() = v;
    }
}

#[derive(Default)]
struct Fp {
    gates: Mutex<HashMap<String, Arc<Gate>>>,
    opens: Mutex<Vec<(String, u64)>>,
    closes: Mutex<Vec<(String, CloseVia)>>,
    fail: Mutex<HashMap<String, TuneFailure>>,
    /// When set, every `close` waits for this gate (a slow server).
    close_hold: Mutex<Option<Arc<Gate>>>,
    /// When set, every opened stream is a server-side conversion (a transcoded channel).
    transcoded: Mutex<bool>,
}
impl Fp {
    fn hold(&self, channel: &str) -> Arc<Gate> {
        Arc::clone(
            self.gates
                .lock()
                .unwrap()
                .entry(channel.into())
                .or_default(),
        )
    }
    fn opened(&self) -> Vec<String> {
        self.opens
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.0.clone())
            .collect()
    }
    fn closed(&self) -> Vec<(String, CloseVia)> {
        self.closes.lock().unwrap().clone()
    }
}
fn close_ref(channel: &str, generation: u64) -> CloseRef {
    CloseRef::Jellyfin {
        item_id: channel.into(),
        live_stream_id: format!("ls-{channel}-{generation}"),
        play_session_id: "ps".into(),
        media_source_id: "ms".into(),
    }
}
impl LiveTvProvider for Fp {
    fn family(&self) -> ServerFamily {
        ServerFamily::Jellyfin
    }
    fn guide_scope(&self) -> GuideScope {
        GuideScope::PerChannel
    }
    async fn availability(&self) -> Result<Availability, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn channels(&self, _p: Page) -> Result<ChannelPage, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn programs(
        &self,
        _c: &[ChannelId],
        _f: UtcMs,
        _t: UtcMs,
        _g: u64,
    ) -> Result<Vec<Program>, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn program_detail(&self, _i: &ProgramId) -> Result<Program, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn on_now(&self, _l: u32) -> Result<Vec<Program>, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn set_favourite(&self, _c: &ChannelId, _o: bool) -> Result<FavOrigin, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn open(
        &self,
        tune: &TuneRef,
        generation: u64,
        _s: &SessionIds,
    ) -> Result<LiveStreamHandle, TuneFailure> {
        let TuneRef::Jellyfin { item_id } = tune else {
            unreachable!()
        };
        self.opens
            .lock()
            .unwrap()
            .push((item_id.clone(), generation));
        self.hold(item_id).wait().await;
        if let Some(f) = self.fail.lock().unwrap().get(item_id) {
            return Err(f.clone());
        }
        Ok(LiveStreamHandle {
            channel: ChannelId(item_id.clone()),
            generation,
            close: close_ref(item_id, generation),
            url: SecretUrl::new(format!(
                "https://tv.test/{item_id}.m3u8?ApiKey=SECRET-TOKEN"
            )),
            container: Some("ts".into()),
            seekable: SeekInfo::Window { seconds: 1800 },
            tracks: Vec::new(),
            method: if *self.transcoded.lock().unwrap() {
                swiftly_livetv::PlayMethod::Transcode {
                    reason_key: "Video wird umgewandelt".into(),
                }
            } else {
                swiftly_livetv::PlayMethod::DirectPlay
            },
        })
    }
    async fn close(&self, close: &CloseRef, via: CloseVia) {
        let CloseRef::Jellyfin { live_stream_id, .. } = close else {
            unreachable!()
        };
        let hold = self.close_hold.lock().unwrap().clone();
        if let Some(g) = hold {
            g.wait().await;
        }
        self.closes
            .lock()
            .unwrap()
            .push((live_stream_id.clone(), via));
    }
}

struct Rig {
    vm: LiveSessionVm<Fp, Fake, Desk>,
    fp: Arc<Fp>,
    timers: Arc<Timers>,
    player: Arc<PlayerVm<Fake, Desk>>,
    engine: Arc<Fake>,
    desk: Arc<Desk>,
    store: Arc<Mem>,
}

fn host() -> Host {
    Host {
        spawner: Arc::new(Pool(pool())),
        clock: Arc::new(Clk),
        store: Arc::new(MemoryStore::new()),
        locale: Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0.0.0".into(),
        cache: None,
        zone: swiftly_vm::utc_zone(),
    }
}

fn rig_with_store(store: Arc<Mem>) -> Rig {
    rig_with(store, Arc::new(Fp::default()))
}

fn rig_with(store: Arc<Mem>, fp: Arc<Fp>) -> Rig {
    let timers = Arc::new(Timers::default());
    let engine = Arc::new(Fake::default());
    let desk = Arc::new(Desk::default());
    let player = Arc::new(PlayerVm::new(
        engine.clone(),
        desk.clone(),
        Arc::new(Words),
        PlayerPrefs::default(),
        spec(0.0, false),
        100.0,
    ));
    player.start(100.0);
    let tune: swiftly_vm::live_session_vm::TuneFor = Arc::new(|c| {
        Some(TuneRef::Jellyfin {
            item_id: c.0.clone(),
        })
    });
    let spec_for: swiftly_vm::live_session_vm::SpecFor =
        Arc::new(|_h: &LiveStreamHandle| -> PlayerSpec {
            let mut s = spec(0.0, false);
            s.request.runtime = 0.0;
            s.plan.method = PlayMethod::Transcode;
            s
        });
    let vm = LiveSessionVm::new(
        fp.clone(),
        host(),
        timers.clone() as Arc<dyn Sleeper>,
        player.clone(),
        store.clone() as Arc<dyn SessionStore>,
        SessionIds {
            session_id: "sid".into(),
        },
        tune,
        spec_for,
    );
    Rig {
        vm,
        fp,
        timers,
        player,
        engine,
        desk,
        store,
    }
}

fn rig() -> Rig {
    rig_with_store(Arc::new(Mem::default()))
}

fn ch(s: &str) -> ChannelId {
    ChannelId(s.into())
}

impl Rig {
    /// Selects `c`, lets the debounce end and the open answer; waits until it plays.
    fn tune(&self, c: &str, debounce_n: usize) {
        self.vm.send(LiveIntent::Select(ch(c)));
        self.timers.fire(0.35, debounce_n);
        self.fp.hold(c).open();
        wait_for(
            "playing",
            || matches!(self.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch(c)),
        );
    }
    /// The player shows a picture and sends its start; `answer` is the server's reply.
    fn picture_and_start(&self, t0: f64) {
        let e = |ev| self.player.engine_event(ev, t0);
        e(EngineEvent::LoadFinished { attempt: 1 });
        e(EngineEvent::State(EngineState::Playing));
        e(EngineEvent::FirstFrame);
        let mut t = t0;
        while t < t0 + 20.0 {
            t += 0.5;
            self.player.engine_event(
                EngineEvent::Clock {
                    position: 100.0 + (t - t0),
                    source_time: 100.0 + (t - t0),
                },
                t,
            );
            self.player.display_tick(t - 0.25);
            self.player.tick(t);
        }
    }
    fn closes(&self) -> Vec<(String, CloseVia)> {
        self.fp.closed()
    }
}

// ---- the first picture ----------------------------------------------------------------------

#[test]
fn a_channel_waits_for_its_first_picture_from_the_tune_until_the_first_frame() {
    let r = rig();
    r.vm.send(LiveIntent::Select(ch("a")));
    r.timers.fire(0.35, 0);
    wait_for("opening", || {
        matches!(r.vm.state().phase, Phase::Opening { .. })
    });
    assert!(
        r.vm.state().waiting_for_picture,
        "the debounce is over, the tune is on its way"
    );
    r.fp.hold("a").open();
    wait_for(
        "playing",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("a")),
    );
    assert!(
        r.vm.state().waiting_for_picture,
        "playing the handle is not a picture yet: the shell shows the spinner"
    );
    let seen = r.vm.version();
    r.picture_and_start(101.0);
    r.vm.send(LiveIntent::EngineFirstFrame);
    assert!(!r.vm.state().waiting_for_picture, "the first frame is up");
    assert!(r.vm.version() > seen, "the shell is told");
}

// ---- the zap flow ---------------------------------------------------------------------------

#[test]
fn zap_a_b_c_fast_opens_only_c_and_closes_a_once() {
    let r = rig();
    r.tune("a", 0);
    r.vm.send(LiveIntent::Select(ch("b")));
    r.vm.send(LiveIntent::Select(ch("c")));
    // The three debounce timers: a's (done), b's and c's.
    r.timers.fire(0.35, 1);
    r.timers.fire(0.35, 2);
    r.fp.hold("c").open();
    wait_for(
        "c plays",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("c")),
    );
    assert_eq!(r.fp.opened(), vec!["a", "c"], "b is never opened");
    assert_eq!(
        r.closes(),
        vec![("ls-a-1".to_string(), CloseVia::LiveStreams)]
    );
}

#[test]
fn a_stale_opened_is_closed_once_and_never_played() {
    let r = rig();
    r.vm.send(LiveIntent::Select(ch("a")));
    r.timers.fire(0.35, 0);
    wait_for("a is opening", || r.fp.opened() == vec!["a"]);
    r.vm.send(LiveIntent::Select(ch("b"))); // a's open is abandoned
    r.fp.hold("a").open(); // and lands late
    wait_for("a closed", || r.closes().len() == 1);
    r.timers.fire(0.35, 1);
    r.fp.hold("b").open();
    wait_for(
        "b plays",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("b")),
    );
    assert_eq!(r.closes().len(), 1, "{:?}", r.closes());
    assert_eq!(r.closes()[0].1, CloseVia::LiveStreams);
    assert!(!r.engine.calls().iter().any(|c| c.contains("a.m3u8")));
}

#[test]
fn a_timeout_fails_the_tune_and_the_late_opened_is_closed() {
    let r = rig();
    r.vm.send(LiveIntent::Select(ch("a")));
    r.timers.fire(0.35, 0);
    wait_for("opening", || r.fp.opened() == vec!["a"]);
    r.timers.fire(20.0, 0);
    wait_for("failed", || {
        matches!(r.vm.state().phase, Phase::Failed { .. })
    });
    r.fp.hold("a").open();
    wait_for("late open closed", || r.closes().len() == 1);
    assert!(matches!(r.vm.state().phase, Phase::Failed { .. }));
    // Only the load of the player's own start spec: the channel was never loaded.
    assert_eq!(
        r.engine
            .calls()
            .iter()
            .filter(|c| c.starts_with("load"))
            .count(),
        1
    );
}

#[test]
fn stop_while_opening_closes_the_late_stream_and_plays_nothing() {
    let r = rig();
    r.vm.send(LiveIntent::Select(ch("a")));
    r.timers.fire(0.35, 0);
    wait_for("opening", || r.fp.opened() == vec!["a"]);
    r.vm.send(LiveIntent::Stop);
    r.fp.hold("a").open();
    wait_for("closed", || r.closes().len() == 1);
    wait_for("idle", || matches!(r.vm.state().phase, Phase::Idle));
    assert_eq!(r.closes()[0].1, CloseVia::LiveStreams);
}

// ---- the close by Stopped or LiveStreams ----------------------------------------------------

#[test]
fn stop_after_an_acknowledged_start_closes_by_stopped() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.desk.answer(0, ReportOutcome::Sent);
    wait_for(
        "acked",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.start_acked),
    );
    r.vm.send(LiveIntent::Stop);
    wait_for("closed", || r.closes().len() == 1);
    assert_eq!(r.closes(), vec![("ls-a-1".to_string(), CloseVia::Stopped)]);
}

#[test]
fn stop_with_the_start_unanswered_closes_by_live_streams() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.vm.send(LiveIntent::Stop);
    wait_for("closed", || r.closes().len() == 1);
    assert_eq!(
        r.closes(),
        vec![("ls-a-1".to_string(), CloseVia::LiveStreams)]
    );
}

#[test]
fn zapping_an_acknowledged_stream_closes_it_once_by_live_streams() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.desk.answer(0, ReportOutcome::Sent);
    wait_for(
        "acked",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.start_acked),
    );
    r.tune("b", 1);
    assert_eq!(
        r.closes(),
        vec![("ls-a-1".to_string(), CloseVia::LiveStreams)]
    );
    r.vm.send(LiveIntent::Stop);
    wait_for("b closed", || r.closes().len() == 2);
    assert_eq!(r.closes().iter().filter(|c| c.0 == "ls-a-1").count(), 1);
}

#[test]
fn a_late_start_answer_of_a_closed_handle_does_not_mark_the_next_one() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.tune("b", 1);
    r.picture_and_start(130.0);
    assert_eq!(r.desk.starts(), 2, "one start per handle");
    r.desk.answer(0, ReportOutcome::Sent); // a's start answers late
    r.vm.send(LiveIntent::Stop);
    wait_for("closed", || r.closes().len() == 2);
    assert_eq!(r.closes()[1], ("ls-b-2".to_string(), CloseVia::LiveStreams));
}

// ---- persistence ----------------------------------------------------------------------------

#[test]
fn the_open_stream_is_stored_until_it_is_closed_and_the_last_channel_is_kept() {
    let r = rig();
    r.tune("a", 0);
    assert!(r.store.open().unwrap().contains("ls-a-1"));
    assert!(r.store.last().unwrap().contains('a'));
    r.vm.send(LiveIntent::Stop);
    wait_for("cleared", || r.store.open().is_none());
    assert_eq!(r.closes().len(), 1);
}

#[test]
fn a_stream_left_open_by_a_crash_is_closed_once_on_start() {
    let store = Arc::new(Mem::default());
    let first = rig_with_store(store.clone());
    first.tune("a", 0);
    let left = store.open().unwrap();
    // The app died: a new session over the same store.
    let second = rig_with_store(Arc::new(Mem {
        last: Mutex::default(),
        open: Mutex::new(Some(left)),
    }));
    wait_for("recovered", || second.fp.closed().len() == 1);
    assert_eq!(
        second.fp.closed(),
        vec![("ls-a-1".to_string(), CloseVia::LiveStreams)]
    );
    wait_for("cleared", || second.store.open().is_none());
    // Nothing else closes it again.
    second.vm.send(LiveIntent::Stop);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(second.fp.closed().len(), 1);
}

#[test]
fn no_open_goes_out_while_the_recovery_close_of_a_crashed_run_is_still_running() {
    let store = Arc::new(Mem::default());
    let first = rig_with_store(store.clone());
    first.tune("a", 0);
    let left = store.open().unwrap();
    // The new run: the server is slow to answer the recovery close.
    let fp = Arc::new(Fp::default());
    let release = Arc::new(Gate::default());
    *fp.close_hold.lock().unwrap() = Some(Arc::clone(&release));
    let second = rig_with(
        Arc::new(Mem {
            last: Mutex::default(),
            open: Mutex::new(Some(left)),
        }),
        fp,
    );
    second.vm.send(LiveIntent::Select(ch("b")));
    second.timers.fire(0.35, 0);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(
        second.fp.opened().is_empty(),
        "the open must wait for the recovery close (same tuner)"
    );
    release.open();
    second.fp.hold("b").open();
    wait_for(
        "b plays",
        || matches!(second.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("b")),
    );
    assert_eq!(second.fp.opened(), vec!["b"]);
    assert_eq!(second.fp.closed().len(), 1);
}

// ---- the player's loss feeds the session by itself ----------------------------------------------

#[test]
fn a_live_ended_of_the_player_retunes_the_same_channel_without_host_wiring() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.player.engine_event(EngineEvent::LiveEnded, 130.0);
    wait_for(
        "retuned",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.generation == 2),
    );
    assert_eq!(r.fp.opened(), vec!["a", "a"]);
    assert_eq!(
        r.closes(),
        vec![("ls-a-1".to_string(), CloseVia::LiveStreams)]
    );
}

#[test]
fn a_live_lost_of_the_player_retunes_too() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.player.engine_event(EngineEvent::LiveLost, 130.0);
    wait_for("retuned", || r.fp.opened() == vec!["a", "a"]);
}

// ---- no first frame: retune once, then fail ------------------------------------------------------------

#[test]
fn no_first_frame_in_25_seconds_retunes_once_and_then_fails() {
    let r = rig();
    r.tune("a", 0);
    // The open was accepted but the engine never shows a picture (the playlist answers 500).
    r.timers.fire(25.0, 0);
    wait_for("retuned once", || r.fp.opened() == vec!["a", "a"]);
    assert_eq!(
        r.closes(),
        vec![("ls-a-1".to_string(), CloseVia::LiveStreams)]
    );
    assert!(r.vm.state().notices.iter().any(|n| matches!(
        n,
        swiftly_livetv::live_session::SessionNotice::Retuning { attempt: 1, .. }
    )));
    wait_for(
        "second attempt plays",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.generation == 2),
    );
    // Still no picture: the second wait ends in the failure card, no third open.
    r.timers.fire(25.0, 1);
    wait_for("failed", || {
        failed_with(&r, "a") == Some(TuneFailure::Timeout)
    });
    assert_eq!(r.fp.opened(), vec!["a", "a"]);
    wait_for("second stream closed", || {
        r.closes()
            .contains(&("ls-a-2".to_string(), CloseVia::LiveStreams))
    });
}

/// A transcoded channel needs the server to produce the first segments before anything can show
/// (up to ~19 s measured, more on a loaded server): its wait is 40 s, direct streams keep 25 s.
#[test]
fn a_transcoded_channel_gets_forty_seconds_for_the_first_frame() {
    let fp = Arc::new(Fp::default());
    *fp.transcoded.lock().unwrap() = true;
    let r = rig_with(Arc::new(Mem::default()), fp);
    r.tune("a", 0);
    wait_for("40 s timer armed", || r.timers.asked(40.0) == 1);
    assert_eq!(r.timers.asked(25.0), 0);
    r.timers.fire(40.0, 0);
    wait_for("retuned once", || r.fp.opened() == vec!["a", "a"]);
    wait_for(
        "second attempt plays",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.generation == 2),
    );
    r.timers.fire(40.0, 1);
    wait_for("failed", || {
        failed_with(&r, "a") == Some(TuneFailure::Timeout)
    });
    assert_eq!(r.fp.opened(), vec!["a", "a"]);
}

#[test]
fn a_direct_stream_keeps_the_25_second_wait() {
    let r = rig();
    r.tune("a", 0);
    wait_for("25 s timer armed", || r.timers.asked(25.0) == 1);
    assert_eq!(r.timers.asked(40.0), 0);
}

#[test]
fn a_first_frame_before_the_25_seconds_cancels_the_rule() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.timers.fire(25.0, 0);
    // Give a wrongly started retune the chance to show up, then check nothing happened.
    r.vm.send(LiveIntent::Visible(true));
    assert!(matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.generation == 1));
    assert_eq!(r.fp.opened(), vec!["a"]);
    assert!(r.closes().is_empty());
}

/// The open's own 20 s timer must not act once the stream plays with a picture (it carries the same
/// generation as the first-frame wait, so it used to retune a healthy channel).
#[test]
fn the_open_timer_does_nothing_once_the_picture_is_up() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.timers.fire(20.0, 0);
    // The released timer runs on the host's spawner; a wrong step shows within a moment.
    std::thread::sleep(std::time::Duration::from_millis(300));
    r.vm.send(LiveIntent::Visible(true));
    assert!(matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.generation == 1));
    assert_eq!(r.fp.opened(), vec!["a"]);
    assert!(r.closes().is_empty());
}

// ---- a zap stops the old picture at once ---------------------------------------------------------

#[test]
fn a_zap_stops_the_old_picture_when_the_debounce_ends_and_does_not_close_the_player() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    let _ = r.player.take_effects();
    r.vm.send(LiveIntent::Select(ch("b")));
    r.timers.fire(0.35, 1);
    wait_for("old picture stopped", || r.engine.has("stop false"));
    wait_for("a closed", || r.closes().len() == 1);
    assert!(
        !r.player
            .take_effects()
            .iter()
            .any(|e| matches!(e, swiftly_vm::PlayerEffect::Close)),
        "the player screen stays up"
    );
}

// ---- the token never shows ------------------------------------------------------------------------

#[test]
fn the_api_token_never_appears_in_anything_a_full_zap_emits() {
    let r = rig();
    r.tune("a", 0);
    r.picture_and_start(101.0);
    r.desk.answer(0, ReportOutcome::Sent);
    r.tune("b", 1);
    r.vm.send(LiveIntent::Stop);
    wait_for("b closed", || r.closes().len() == 2);
    let mut seen = String::new();
    seen += &format!("{:?}", r.vm.state());
    seen += &format!("{:?}", r.player.take_effects());
    seen += &format!("{:?}", r.desk.sent.lock().unwrap());
    seen += &format!("{:?}", r.closes());
    seen += &r.store.open().unwrap_or_default();
    seen += &r.store.last().unwrap_or_default();
    assert!(!seen.contains("SECRET-TOKEN"), "{seen}");
    assert!(!seen.contains("ApiKey"), "{seen}");
}

// ---- every phase has a way out: a failing tune ends in a failure card -------------------------------

fn failed_with(r: &Rig, channel: &str) -> Option<TuneFailure> {
    match &r.vm.state().phase {
        Phase::Failed {
            channel: c, cause, ..
        } if *c == ch(channel) => Some(cause.clone()),
        _ => None,
    }
}

#[test]
fn every_failing_open_ends_in_a_failure_with_a_notice_and_a_retry() {
    let causes = [
        // The limited tuner: the server says the tuner is busy.
        TuneFailure::TunerBusy {
            holder: None,
            can_end: false,
        },
        // HTTP 500 and an empty PlaybackInfo (200 without a stream).
        TuneFailure::Server(500),
        TuneFailure::Server(200),
        TuneFailure::NotFound,
        TuneFailure::Timeout,
    ];
    for cause in causes {
        let r = rig();
        r.fp.fail.lock().unwrap().insert("a".into(), cause.clone());
        r.vm.send(LiveIntent::Select(ch("a")));
        r.timers.fire(0.35, 0);
        r.fp.hold("a").open();
        wait_for("failed", || failed_with(&r, "a").is_some());
        assert_eq!(failed_with(&r, "a"), Some(cause.clone()));
        assert!(
            r.vm.state().notices.iter().any(|n| matches!(
                n,
                swiftly_livetv::live_session::SessionNotice::TuneFailed { channel, .. }
                    if *channel == ch("a")
            )),
            "{cause:?}: a failure notice"
        );
        // The retry works once the server lets the channel through.
        r.fp.fail.lock().unwrap().clear();
        r.vm.send(LiveIntent::Retry);
        wait_for(
            "playing after retry",
            || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("a")),
        );
    }
}

#[test]
fn an_open_that_never_answers_fails_by_the_timeout_and_a_zap_leaves_the_failure() {
    let r = rig();
    r.vm.send(LiveIntent::Select(ch("a")));
    r.timers.fire(0.35, 0);
    wait_for("opening", || r.fp.opened() == vec!["a"]);
    r.timers.fire(20.0, 0);
    wait_for("failed", || {
        failed_with(&r, "a") == Some(TuneFailure::Timeout)
    });
    r.vm.send(LiveIntent::Select(ch("b")));
    r.timers.fire(0.35, 1);
    r.fp.hold("b").open();
    wait_for(
        "b plays",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("b")),
    );
}

#[test]
fn a_late_failure_of_the_channel_zapped_away_does_not_overwrite_the_next_one() {
    let r = rig();
    r.vm.send(LiveIntent::Select(ch("a")));
    r.timers.fire(0.35, 0);
    wait_for("a opening", || r.fp.opened() == vec!["a"]);
    // Zap on while a's open is out; then a's open fails (limited tuner) before b's debounce ends.
    r.vm.send(LiveIntent::Select(ch("b")));
    r.fp.fail.lock().unwrap().insert(
        "a".into(),
        TuneFailure::TunerBusy {
            holder: None,
            can_end: false,
        },
    );
    r.fp.hold("a").open();
    // The answer is applied (or ignored) before b goes on: b's selection is never replaced by a's failure.
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(
        matches!(r.vm.state().phase, Phase::Selecting { ref channel, .. } if *channel == ch("b")),
        "{:?}",
        r.vm.state().phase
    );
    r.timers.fire(0.35, 1);
    r.fp.hold("b").open();
    wait_for(
        "b plays",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("b")),
    );
}

#[test]
fn a_late_failure_of_the_previous_channel_while_the_next_opens_is_ignored() {
    let r = rig();
    r.vm.send(LiveIntent::Select(ch("a")));
    r.timers.fire(0.35, 0);
    wait_for("a opening", || r.fp.opened() == vec!["a"]);
    r.vm.send(LiveIntent::Select(ch("b")));
    r.timers.fire(0.35, 1);
    wait_for("b opening", || r.fp.opened() == vec!["a", "b"]);
    r.fp.fail
        .lock()
        .unwrap()
        .insert("a".into(), TuneFailure::Server(500));
    r.fp.hold("a").open();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(
        matches!(r.vm.state().phase, Phase::Opening { ref attempt, .. } if attempt.channel == ch("b")),
        "{:?}",
        r.vm.state().phase
    );
    r.fp.hold("b").open();
    wait_for(
        "b plays",
        || matches!(r.vm.state().phase, Phase::Playing(ref p) if p.handle.channel == ch("b")),
    );
}

#[test]
fn a_zap_to_a_failing_channel_shows_the_failure_and_the_previous_channel_is_closed() {
    let r = rig();
    r.tune("a", 0);
    r.fp.fail.lock().unwrap().insert(
        "limited".into(),
        TuneFailure::TunerBusy {
            holder: None,
            can_end: false,
        },
    );
    r.vm.send(LiveIntent::Select(ch("limited")));
    r.timers.fire(0.35, 1);
    r.fp.hold("limited").open();
    // Jellyfin frees the tuner a moment after the close: the reducer retries a busy answer once, then fails.
    r.timers.fire(0.3, 0);
    wait_for("failed", || failed_with(&r, "limited").is_some());
    assert_eq!(r.closes().len(), 1, "a is closed once");
}

#[test]
fn a_channel_whose_load_fails_in_the_engine_retunes_and_then_fails_with_a_card() {
    let r = rig();
    r.tune("a", 0);
    // The server hands out a stream address that the engine cannot play (limited tuner behind the open).
    r.fp.fail.lock().unwrap().insert(
        "a".into(),
        TuneFailure::TunerBusy {
            holder: None,
            can_end: false,
        },
    );
    r.player.engine_event(
        EngineEvent::State(EngineState::Error {
            message: "http 500".into(),
            kind: None,
        }),
        130.0,
    );
    // The ladder: one open per rung, each failing; the waits are the timers.
    wait_for("first retune open", || r.fp.opened().len() >= 2);
    r.timers.fire(2.0, 0);
    r.timers.fire(5.0, 0);
    wait_for("failure card", || failed_with(&r, "a").is_some());
    assert_eq!(failed_with(&r, "a"), Some(TuneFailure::SourceDown));
}
