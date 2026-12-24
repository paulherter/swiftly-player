//! `LiveTvVm`: the channel list, the guide and the live session wired by the core, over a fake
//! provider. No test here calls one part from another: that is what the facade is for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;
use crate::vod_rig as rig;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::script::wait_for;
use common::{Gate, Pool, pool};
use rig::{Fake, spec};
use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_jellyfin::PlayMethod;
use swiftly_l10n::Locale;
use swiftly_library::MemoryStore;
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::guide_state::GuideState;
use swiftly_livetv::live_session::Phase;
use swiftly_livetv::provider::{Page, SessionIds};
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, CloseVia, EndFailure, FavOrigin,
    GuideFailure, GuideScope, HolderCandidate, LiveStreamHandle, LiveTvProvider, Program,
    ProgramId, SecretUrl, SeekInfo, ServerFamily, TuneFailure, TuneRef, TunerInfo, UtcMs,
};
use swiftly_playback::track_label::LabelText;
use swiftly_vm::app_tabs::{ActiveDownloads, AppTab, TabInputs, TabLayout, TabsIntent};
use swiftly_vm::channels_vm::{ChannelsInput, ChannelsIntent, ChannelsVm, FavouriteMode};
use swiftly_vm::guide_vm::{Activation, GuideIntent};
use swiftly_vm::live_session_vm::{LiveIntent, LiveSessionVm, SessionStore, SpecFor, TuneFor};
use swiftly_vm::livetv_vm::LiveTvVm;
use swiftly_vm::{
    Clock, Host, OutcomeFn, PlayerPrefs, PlayerSpec, PlayerVm, ReportMessage, Reporter, Sleeper,
};

const H: i64 = 3_600_000;
/// 10 June 2026 12:05 UTC.
const NOW_MS: i64 = 1_781_093_100_000;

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
struct Desk;
impl Reporter for Desk {
    fn report(&self, _m: ReportMessage) {}
    fn report_acked(&self, _m: ReportMessage, _f: OutcomeFn) {}
}

/// Sleeps that return when the test fires them.
#[derive(Default)]
struct Timers(Mutex<Vec<(f64, Arc<Gate>)>>);
impl Timers {
    fn asked(&self, seconds: f64) -> usize {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|t| (t.0 - seconds).abs() < 1e-6)
            .count()
    }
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
            Arc::clone(&t[i].1)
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
        self.0.lock().unwrap().push((seconds, Arc::clone(&g)));
        g.wait()
    }
}

struct Clk;
impl Clock for Clk {
    fn now(&self) -> f64 {
        NOW_MS as f64 / 1000.0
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

struct Fp {
    channels: Vec<Channel>,
    gates: Mutex<HashMap<String, Arc<Gate>>>,
    opens: Mutex<Vec<String>>,
    closes: Mutex<Vec<String>>,
    fail: Mutex<HashMap<String, TuneFailure>>,
    holders: Mutex<Vec<HolderCandidate>>,
    ended: Mutex<Vec<String>>,
    end_result: Mutex<Result<(), EndFailure>>,
    track_calls: AtomicUsize,
    track_answer: Mutex<Result<(), TuneFailure>>,
}
impl Fp {
    fn new(n: u32) -> Arc<Self> {
        let channels = (0..n)
            .map(|i| {
                Channel::new(
                    &format!("c{i:03}"),
                    &(i + 1).to_string(),
                    &format!("Channel {i}"),
                    TuneRef::Jellyfin {
                        item_id: format!("c{i:03}"),
                    },
                )
            })
            .collect();
        Arc::new(Self {
            channels,
            gates: Mutex::default(),
            opens: Mutex::default(),
            closes: Mutex::default(),
            fail: Mutex::default(),
            holders: Mutex::default(),
            ended: Mutex::default(),
            end_result: Mutex::new(Ok(())),
            track_calls: AtomicUsize::new(0),
            track_answer: Mutex::new(Ok(())),
        })
    }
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
        self.opens.lock().unwrap().clone()
    }
}
fn handle(item: &str, generation: u64) -> LiveStreamHandle {
    LiveStreamHandle {
        channel: ChannelId(item.into()),
        generation,
        close: CloseRef::Jellyfin {
            item_id: item.into(),
            live_stream_id: format!("ls-{item}-{generation}"),
            play_session_id: "ps".into(),
            media_source_id: "ms".into(),
        },
        url: SecretUrl::new(format!("https://tv.test/{item}.m3u8?ApiKey=SECRET")),
        container: Some("ts".into()),
        seekable: SeekInfo::Window { seconds: 1800 },
        tracks: Vec::new(),
        method: swiftly_livetv::PlayMethod::DirectPlay,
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
        Ok(Availability {
            enabled: true,
            tuner: TunerInfo {
                count: Some(1),
                busy_known: false,
            },
            guide_days: (NOW_MS, NOW_MS + 3 * 24 * H),
        })
    }
    async fn channels(&self, page: Page) -> Result<ChannelPage, GuideFailure> {
        let all = &self.channels;
        let start = (page.start as usize).min(all.len());
        let end = (start + page.limit as usize).min(all.len());
        Ok(ChannelPage {
            channels: all[start..end].to_vec(),
            start: u32::try_from(start).unwrap(),
            total: Some(u32::try_from(all.len()).unwrap()),
        })
    }
    async fn programs(
        &self,
        channels: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
        generation: u64,
    ) -> Result<Vec<Program>, GuideFailure> {
        let mut out = Vec::new();
        for c in channels {
            let mut t = from;
            while t < to {
                let e = (t + H).min(to);
                out.push(Program::new(
                    &format!("{}-{generation}-{t}", c.0),
                    &c.0,
                    t,
                    e,
                    "Show",
                ));
                t = e;
            }
        }
        Ok(out)
    }
    async fn program_detail(&self, _i: &ProgramId) -> Result<Program, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn on_now(&self, _l: u32) -> Result<Vec<Program>, GuideFailure> {
        Ok(Vec::new())
    }
    async fn set_favourite(&self, _c: &ChannelId, _o: bool) -> Result<FavOrigin, GuideFailure> {
        Ok(FavOrigin::Local)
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
        self.opens.lock().unwrap().push(item_id.clone());
        self.hold(item_id).wait().await;
        if let Some(f) = self.fail.lock().unwrap().get(item_id) {
            return Err(f.clone());
        }
        Ok(handle(item_id, generation))
    }
    async fn change_tracks(
        &self,
        h: &LiveStreamHandle,
        _a: Option<i64>,
        _s: Option<i64>,
    ) -> Result<LiveStreamHandle, TuneFailure> {
        self.track_calls.fetch_add(1, Ordering::SeqCst);
        self.track_answer.lock().unwrap().clone()?;
        let mut n = h.clone();
        n.url = SecretUrl::new("https://tv.test/new-tracks.m3u8?ApiKey=SECRET".to_owned());
        Ok(n)
    }
    async fn close(&self, close: &CloseRef, _via: CloseVia) {
        let CloseRef::Jellyfin { live_stream_id, .. } = close else {
            unreachable!()
        };
        self.closes.lock().unwrap().push(live_stream_id.clone());
    }
    async fn busy_candidates(&self) -> Vec<HolderCandidate> {
        self.holders.lock().unwrap().clone()
    }
    async fn end_session(&self, session_id: &str) -> Result<(), EndFailure> {
        self.ended.lock().unwrap().push(session_id.into());
        let r = *self.end_result.lock().unwrap();
        if r.is_ok() {
            self.fail.lock().unwrap().clear();
        }
        r
    }
}

type Vm = LiveTvVm<Fp, Fake, Desk, LocalFavourites>;

struct T {
    vm: Vm,
    fp: Arc<Fp>,
    timers: Arc<Timers>,
    channels: Arc<ChannelsVm<LocalFavourites>>,
}

fn ch(s: &str) -> ChannelId {
    ChannelId(s.into())
}

fn rig(n: u32) -> T {
    let fp = Fp::new(n);
    let timers = Arc::new(Timers::default());
    let host = Host {
        spawner: Arc::new(Pool(pool())),
        clock: Arc::new(Clk),
        store: Arc::new(MemoryStore::new()),
        locale: Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0.0.0".into(),
        cache: None,
        zone: swiftly_vm::utc_zone(),
    };
    let engine = Arc::new(Fake::default());
    let player = Arc::new(PlayerVm::new(
        engine,
        Arc::new(Desk),
        Arc::new(Words),
        PlayerPrefs::default(),
        spec(0.0, false),
        100.0,
    ));
    player.start(100.0);
    let tune: TuneFor = Arc::new(|c| {
        Some(TuneRef::Jellyfin {
            item_id: c.0.clone(),
        })
    });
    let spec_for: SpecFor = Arc::new(|_h: &LiveStreamHandle| -> PlayerSpec {
        let mut s = spec(0.0, false);
        s.request.runtime = 0.0;
        s.plan.method = PlayMethod::Transcode;
        s
    });
    let session = LiveSessionVm::new(
        Arc::clone(&fp),
        host.clone(),
        timers.clone() as Arc<dyn Sleeper>,
        Arc::clone(&player),
        Arc::new(Mem::default()),
        SessionIds {
            session_id: "sid".into(),
        },
        tune,
        spec_for,
    );
    let channels = Arc::new(ChannelsVm::new(
        LocalFavourites::default(),
        FavouriteMode::Local,
    ));
    channels.send(ChannelsIntent::Open);
    channels.apply(ChannelsInput::Clock(NOW_MS));
    channels.apply(ChannelsInput::Loaded(fp.channels.clone()));
    let cache = EpgCache::new(
        EntityCache::in_memory(CacheConfig {
            now: Arc::new(|| NOW_MS as f64 / 1000.0),
            ..CacheConfig::default()
        })
        .unwrap(),
    );
    let guide = swiftly_vm::guide_vm::GuideVm::new(
        Arc::clone(&fp),
        host.clone(),
        cache,
        Scope::new("https://tv.example.test", "u1"),
        timers.clone() as Arc<dyn Sleeper>,
    );
    let vm = LiveTvVm::new(
        Arc::clone(&fp),
        host,
        Arc::clone(&channels),
        guide,
        session,
        player,
        TabInputs::default(),
    );
    T {
        vm,
        fp,
        timers,
        channels,
    }
}

impl T {
    fn open_guide(&self) {
        self.vm.send_guide(GuideIntent::ScrollTo {
            first_row: 0,
            count: 10,
        });
        self.vm.send_guide(GuideIntent::Open);
        wait_for("guide live", || {
            matches!(self.vm.guide().state().state, GuideState::Live { .. })
        });
    }
    fn row_ids(&self) -> Vec<String> {
        self.vm
            .guide()
            .rows(0, 500)
            .into_iter()
            .map(|r| r.channel.0)
            .collect()
    }
    fn playing(&self, c: &str) -> bool {
        matches!(self.vm.session().state().phase, Phase::Playing(ref p) if p.handle.channel == ch(c))
    }
    /// Lets the debounce end and the open answer for the n-th zap.
    fn finish_tune(&self, c: &str, n: usize) {
        self.timers.fire(0.35, n);
        self.fp.hold(c).open();
        wait_for("playing", || self.playing(c));
    }
}

#[test]
fn a_tune_from_the_guide_plays_and_the_next_open_focuses_that_row() {
    let t = rig(40);
    t.open_guide();
    // The row of c007 and its cell that airs now.
    let row = t.row_ids().iter().position(|c| c == "c007").unwrap() as u32;
    wait_for("row loaded", || t.vm.guide().rows(row, 1)[0].loaded);
    let cell = t.vm.guide().cell_at(row, NOW_MS).unwrap();
    assert_eq!(t.vm.activate(row, cell), Activation::Tune(ch("c007")));
    t.finish_tune("c007", 0);
    // The shell did nothing else: the list knows the channel and the guide opens on its row.
    wait_for("list told", || {
        t.channels.state().last_channel().map(|c| c.id) == Some(ch("c007"))
    });
    t.vm.send_guide(GuideIntent::Open);
    wait_for("focus", || t.vm.guide().initial_focus_row() == row);
}

#[test]
fn hiding_a_channel_in_the_list_removes_its_guide_row_without_a_shell_call() {
    let t = rig(12);
    t.open_guide();
    assert!(t.row_ids().contains(&"c004".to_owned()));
    let effects = t.vm.send_channels(ChannelsIntent::Hide(ch("c004"), true));
    assert!(
        !effects.is_empty(),
        "the save of the hidden set stays with the shell"
    );
    wait_for("row gone", || !t.row_ids().contains(&"c004".to_owned()));
    assert_eq!(t.row_ids().len(), 11);
}

#[test]
fn previous_channel_and_a_list_tune_reach_the_session() {
    let t = rig(6);
    t.vm.select(ch("c001"));
    t.finish_tune("c001", 0);
    t.vm.select(ch("c002"));
    t.finish_tune("c002", 1);
    wait_for("list told", || t.channels.state().prev_channel().is_some());
    let rest = t.vm.send_channels(ChannelsIntent::PreviousChannel);
    assert!(rest.is_empty(), "the tune is taken by the facade");
    t.finish_tune("c001", 2);
    assert_eq!(t.fp.opened(), vec!["c001", "c002", "c001"]);
}

#[test]
fn zap_down_and_up_step_through_the_list_and_wrap_around() {
    let t = rig(3);
    // Nothing tuned yet: down starts at the first channel.
    t.vm.zap(1);
    t.finish_tune("c000", 0);
    t.vm.zap(1);
    t.finish_tune("c001", 1);
    t.vm.zap(-1);
    t.finish_tune("c000", 2);
    // Up from the first wraps to the last.
    t.vm.zap(-1);
    t.finish_tune("c002", 3);
    // Down from the last wraps to the first.
    t.vm.zap(1);
    t.finish_tune("c000", 4);
    assert_eq!(t.fp.opened(), vec!["c000", "c001", "c000", "c002", "c000"]);
}

#[test]
fn a_busy_tuner_lists_the_candidates_ending_one_retries_and_plays() {
    let t = rig(4);
    t.fp.fail.lock().unwrap().insert(
        "c001".into(),
        TuneFailure::TunerBusy {
            holder: Some("Anna".into()),
            can_end: true,
        },
    );
    *t.fp.holders.lock().unwrap() = vec![
        HolderCandidate {
            session_id: "s-anna".into(),
            user: Some("Anna".into()),
            device: Some("TV".into()),
            channel: Some("c000".into()),
        },
        HolderCandidate {
            session_id: "s-ben".into(),
            user: Some("Ben".into()),
            device: None,
            channel: None,
        },
    ];
    t.vm.select(ch("c001"));
    t.timers.fire(0.35, 0);
    t.fp.hold("c001").open();
    wait_for("busy part", || t.vm.state().busy.is_some());
    let busy = t.vm.state().busy.unwrap();
    assert_eq!(busy.channel, ch("c001"));
    assert_eq!(busy.candidates.len(), 2);
    // An unknown id ends nothing.
    t.vm.end_session("nobody");
    assert!(t.fp.ended.lock().unwrap().is_empty());
    t.vm.end_session("s-anna");
    wait_for("played after the end", || t.playing("c001"));
    assert_eq!(*t.fp.ended.lock().unwrap(), vec!["s-anna"]);
    assert_eq!(t.fp.opened(), vec!["c001", "c001"], "one retry");
    assert!(t.vm.state().busy.is_none());
}

#[test]
fn a_refused_end_stays_with_the_busy_part_and_does_not_retry() {
    let t = rig(4);
    t.fp.fail.lock().unwrap().insert(
        "c001".into(),
        TuneFailure::TunerBusy {
            holder: None,
            can_end: true,
        },
    );
    *t.fp.holders.lock().unwrap() = vec![HolderCandidate {
        session_id: "s1".into(),
        user: None,
        device: None,
        channel: None,
    }];
    *t.fp.end_result.lock().unwrap() = Err(EndFailure::NotOnThisServer);
    t.vm.select(ch("c001"));
    t.timers.fire(0.35, 0);
    t.fp.hold("c001").open();
    wait_for("busy part", || t.vm.state().busy.is_some());
    t.vm.end_session("s1");
    wait_for("failure shown", || {
        t.vm.state()
            .busy
            .is_some_and(|b| b.failure == Some(EndFailure::NotOnThisServer) && !b.ending)
    });
    assert_eq!(t.fp.opened(), vec!["c001"], "no retry after a refused end");
    // The failure of the channel says so, in the words every shell shows.
    let de = swiftly_l10n::Translator::new(swiftly_l10n::Locale::parse("de"));
    let busy = TuneFailure::TunerBusy {
        holder: None,
        can_end: true,
    };
    let words = |t: &T| t.vm.tune_failure_text(&de, &busy).detail;
    assert_eq!(
        words(&t).as_deref(),
        Some("Auf diesem Server kannst du den anderen Stream nicht beenden.")
    );
    // The next try starts without it.
    t.vm.send_session(LiveIntent::Retry);
    assert_eq!(words(&t), None);
}

#[test]
fn a_track_change_keeps_the_tuner_count_and_a_stale_answer_retunes() {
    let t = rig(4);
    t.vm.select(ch("c001"));
    t.finish_tune("c001", 0);
    t.vm.change_tracks(Some(2), None);
    wait_for("provider asked", || {
        t.fp.track_calls.load(Ordering::SeqCst) == 1
    });
    assert_eq!(t.fp.opened(), vec!["c001"], "no second open");
    assert!(t.fp.closes.lock().unwrap().is_empty(), "no close");
    assert!(t.playing("c001"));
    // A server that cannot switch in place: the session retunes.
    *t.fp.track_answer.lock().unwrap() = Err(TuneFailure::Stale);
    t.vm.change_tracks(None, Some(3));
    wait_for("retune opens again", || t.fp.opened().len() == 2);
}

#[test]
fn live_tv_on_moves_downloads_into_the_profile_with_the_badge() {
    let t = rig(1);
    t.vm.send_tabs(TabsIntent::DownloadsOn(true));
    t.vm.send_tabs(TabsIntent::ActiveDownloads(ActiveDownloads(3)));
    let before = t.vm.state().tabs;
    assert!(before.tabs.contains(&AppTab::Downloads));
    assert_eq!(
        before.layout,
        TabLayout::Standard {
            downloads_badge: Some(3)
        }
    );
    t.vm.send_tabs(TabsIntent::LiveAvailability(true));
    let after = t.vm.state().tabs;
    assert!(after.tabs.contains(&AppTab::LiveTv) && !after.tabs.contains(&AppTab::Downloads));
    assert_eq!(
        after.layout,
        TabLayout::WithLiveTv {
            profile_badge: Some(3)
        }
    );
    t.vm.send_tabs(TabsIntent::LiveEnabled(false));
    assert!(t.vm.state().tabs.tabs.contains(&AppTab::Downloads));
}
