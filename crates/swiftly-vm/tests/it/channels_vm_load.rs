//! The channel list loads itself from a provider: paging, the timer, Refresh, and a stale answer
//! never replacing a newer one.
#![allow(clippy::unwrap_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use common::script::wait_for;
use common::{Gate, Pool, pool};
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::provider::{Page, SessionIds};
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, FavOrigin, GuideFailure, GuideScope,
    LiveStreamHandle, LiveTvProvider, Program, ProgramId, ServerFamily, TuneFailure, TuneRef,
    UtcMs,
};
use swiftly_vm::channels_vm::{
    ChannelsInput, ChannelsIntent as Do, ChannelsVm, Effect, FavouriteMode, ListView,
};
use swiftly_vm::{Clock, Sleeper};

const MIN: i64 = 60_000;

struct Clk(Mutex<i64>);
impl Clock for Clk {
    fn now(&self) -> f64 {
        *self.0.lock().unwrap() as f64 / 1000.0
    }
}

#[derive(Default)]
struct Ticker(Arc<Mutex<(u64, u64, Vec<Waker>)>>);
impl Ticker {
    fn release(&self, n: u64) {
        let wakers = {
            let mut s = self.0.lock().unwrap();
            s.0 += n;
            std::mem::take(&mut s.2)
        };
        wakers.into_iter().for_each(Waker::wake);
    }
}
impl Sleeper for Ticker {
    fn sleep(
        &self,
        _seconds: f64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        let state = Arc::clone(&self.0);
        Box::pin(std::future::poll_fn(move |cx| {
            let mut s = state.lock().unwrap();
            if s.1 < s.0 {
                s.1 += 1;
                Poll::Ready(())
            } else {
                s.2.push(cx.waker().clone());
                Poll::Pending
            }
        }))
    }
}

fn lineup(prefix: &str, n: u32) -> Vec<Channel> {
    (0..n)
        .map(|i| {
            Channel::new(
                &format!("{prefix}{i:03}"),
                &(i + 1).to_string(),
                &format!("{prefix} {i}"),
                TuneRef::Jellyfin {
                    item_id: format!("{prefix}{i:03}"),
                },
            )
        })
        .collect()
}

/// The first channel call answers `first`, every later one `later`; a call waits for its gate
/// when `hold` lists its index.
struct Fake {
    first: Vec<Channel>,
    later: Vec<Channel>,
    hold: Vec<usize>,
    gates: Mutex<HashMap<usize, Arc<Gate>>>,
    list_calls: AtomicUsize,
    page_calls: AtomicUsize,
    /// The channels whose programmes were asked for, in order.
    asked: Mutex<Vec<ChannelId>>,
}

impl Fake {
    fn new(first: Vec<Channel>, later: Vec<Channel>, hold: Vec<usize>) -> Arc<Self> {
        Arc::new(Self {
            first,
            later,
            hold,
            gates: Mutex::new(HashMap::new()),
            list_calls: AtomicUsize::new(0),
            page_calls: AtomicUsize::new(0),
            asked: Mutex::new(Vec::new()),
        })
    }
    fn gate(&self, i: usize) -> Arc<Gate> {
        Arc::clone(self.gates.lock().unwrap().entry(i).or_default())
    }
}

impl LiveTvProvider for Fake {
    fn family(&self) -> ServerFamily {
        ServerFamily::Jellyfin
    }
    fn guide_scope(&self) -> GuideScope {
        GuideScope::PerChannel
    }
    async fn availability(&self) -> Result<Availability, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn channels(&self, page: Page) -> Result<ChannelPage, GuideFailure> {
        // A list load starts with its first page (start 0): that is the call that counts.
        let call = if page.start == 0 {
            self.list_calls.fetch_add(1, Ordering::SeqCst)
        } else {
            self.list_calls.load(Ordering::SeqCst) - 1
        };
        self.page_calls.fetch_add(1, Ordering::SeqCst);
        if self.hold.contains(&call) {
            self.gate(call).wait().await;
        }
        let all = if call == 0 { &self.first } else { &self.later };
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
        ids: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
        _g: u64,
    ) -> Result<Vec<Program>, GuideFailure> {
        self.asked.lock().unwrap().extend(ids.iter().cloned());
        Ok(ids
            .iter()
            .map(|c| Program::new(&format!("p-{}", c.0), &c.0, from, to, "On air"))
            .collect())
    }
    async fn program_detail(&self, _id: &ProgramId) -> Result<Program, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn on_now(&self, _limit: u32) -> Result<Vec<Program>, GuideFailure> {
        Ok(Vec::new())
    }
    async fn set_favourite(&self, _c: &ChannelId, _on: bool) -> Result<FavOrigin, GuideFailure> {
        Ok(FavOrigin::Local)
    }
    async fn open(
        &self,
        _t: &TuneRef,
        _g: u64,
        _s: &SessionIds,
    ) -> Result<LiveStreamHandle, TuneFailure> {
        Err(TuneFailure::Offline)
    }
    async fn close(&self, _c: &CloseRef, _via: swiftly_livetv::CloseVia) {}
}

struct Rig {
    vm: ChannelsVm<LocalFavourites>,
    fake: Arc<Fake>,
    clock: Arc<Clk>,
    ticker: Arc<Ticker>,
}

fn rig(fake: Arc<Fake>) -> Rig {
    let clock = Arc::new(Clk(Mutex::new(1_000_000_000_000)));
    let ticker = Arc::new(Ticker::default());
    let vm = ChannelsVm::new(LocalFavourites::new(), FavouriteMode::Local)
        .with_provider(
            Arc::clone(&fake),
            Arc::new(Pool(pool())),
            Arc::clone(&clock) as Arc<dyn Clock>,
        )
        .with_loading(Arc::clone(&ticker) as Arc<dyn Sleeper>);
    Rig {
        vm,
        fake,
        clock,
        ticker,
    }
}

fn count(vm: &ChannelsVm<LocalFavourites>) -> usize {
    vm.state().rows(0, 1000).len()
}

#[test]
fn open_loads_every_page_by_itself() {
    let r = rig(Fake::new(lineup("a", 160), Vec::new(), Vec::new()));
    r.vm.send(Do::Open);
    wait_for("all 160 channels", || count(&r.vm) == 160);
    assert_eq!(r.fake.page_calls.load(Ordering::SeqCst), 3, "75 + 75 + 10");
    assert_eq!(r.vm.state().view(), ListView::Rows);
}

/// F-96: the list grew while it was read, so the second page starts with the channel that ended the first one. The same id is
/// one row; another channel of the same name is a channel of its own.
#[test]
fn a_channel_on_two_pages_is_one_row_and_a_namesake_stays() {
    let mut list = lineup("a", 80);
    let mut namesake = list[3].clone();
    namesake.id = ChannelId("other".into());
    list.push(namesake);
    list.insert(75, list[74].clone());
    let r = rig(Fake::new(list, Vec::new(), Vec::new()));
    r.vm.send(Do::Open);
    wait_for("both pages", || count(&r.vm) == 81);
    assert_eq!(r.fake.page_calls.load(Ordering::SeqCst), 2, "75 + 7");
    let rows = r.vm.state().rows(0, 1000);
    let with_id = |id: &str| rows.iter().filter(|row| row.channel.id.0 == id).count();
    assert_eq!(with_id("a074"), 1);
    assert_eq!((with_id("a003"), with_id("other")), (1, 1));
}

#[test]
fn a_stale_load_never_overwrites_a_newer_one() {
    let r = rig(Fake::new(lineup("old", 3), lineup("new", 5), vec![0]));
    r.vm.send(Do::Open);
    wait_for("the first load to start", || {
        r.fake.list_calls.load(Ordering::SeqCst) == 1
    });
    r.vm.send(Do::Refresh);
    wait_for("the second load to land", || count(&r.vm) == 5);
    r.fake.gate(0).open();
    wait_for("the old load to finish", || {
        r.fake.page_calls.load(Ordering::SeqCst) >= 2
    });
    // Give the stale answer every chance to land.
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let names: Vec<String> =
        r.vm.state()
            .rows(0, 10)
            .into_iter()
            .map(|row| row.channel.id.0)
            .collect();
    assert_eq!(names.len(), 5);
    assert!(names.iter().all(|n| n.starts_with("new")), "{names:?}");
}

#[test]
fn the_timer_refreshes_after_five_minutes() {
    let r = rig(Fake::new(lineup("a", 2), lineup("b", 4), Vec::new()));
    r.vm.send(Do::Open);
    wait_for("the first load", || count(&r.vm) == 2);
    // One tick a minute: nothing yet.
    *r.clock.0.lock().unwrap() += MIN;
    r.ticker.release(1);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(r.fake.list_calls.load(Ordering::SeqCst), 1);
    *r.clock.0.lock().unwrap() += 5 * MIN;
    r.ticker.release(1);
    wait_for("the refresh", || count(&r.vm) == 4);
    assert_eq!(r.fake.list_calls.load(Ordering::SeqCst), 2);
}

/// A host that fetches itself (Apple and Android through the bindings) gets the same five minutes.
#[test]
fn the_timer_asks_a_host_that_fetches_itself_after_five_minutes() {
    let clock = Arc::new(Clk(Mutex::new(1_000_000_000_000)));
    let ticker = Arc::new(Ticker::default());
    let asked = Arc::new(AtomicUsize::new(0));
    let fake = Fake::new(Vec::new(), Vec::new(), Vec::new());
    let count_asked = Arc::clone(&asked);
    let vm = ChannelsVm::new(LocalFavourites::new(), FavouriteMode::Local)
        .with_provider(
            Arc::clone(&fake),
            Arc::new(Pool(pool())),
            Arc::clone(&clock) as Arc<dyn Clock>,
        )
        .with_refresh_timer(
            Arc::clone(&ticker) as Arc<dyn Sleeper>,
            Arc::new(move |effects: Vec<Effect>| {
                let n = effects
                    .iter()
                    .filter(|e| matches!(e, Effect::FetchChannels))
                    .count();
                count_asked.fetch_add(n, Ordering::SeqCst);
            }),
        );
    let minutes = |n: i64| {
        for _ in 0..n {
            *clock.0.lock().unwrap() += MIN;
            ticker.release(1);
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    };
    // Shown but never opened: there is nothing to renew.
    vm.send(Do::Visible(true));
    minutes(6);
    assert_eq!(asked.load(Ordering::SeqCst), 0);

    let first = vm.send(Do::Open);
    assert!(first.contains(&Effect::FetchChannels), "the host loads");
    vm.apply(ChannelsInput::Loaded(lineup("a", 2)));
    minutes(4);
    assert_eq!(asked.load(Ordering::SeqCst), 0, "not before five minutes");
    minutes(1);
    wait_for("the renewal", || asked.load(Ordering::SeqCst) == 1);
    vm.apply(ChannelsInput::Loaded(lineup("b", 4)));
    assert_eq!(count(&vm), 4);

    // Out of sight it rests; back in sight the next minute renews it.
    vm.send(Do::Visible(false));
    minutes(7);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    vm.send(Do::Visible(true));
    minutes(1);
    wait_for("the second renewal", || asked.load(Ordering::SeqCst) == 2);
    assert_eq!(
        fake.list_calls.load(Ordering::SeqCst),
        0,
        "the core itself loads nothing"
    );
}

fn place(name: &str, on: bool) -> Do {
    Do::InUse {
        place: name.into(),
        on,
    }
}

/// Start ("Läuft gerade") and the search show channels too: leaving Live TV does not stop the renewal while one of them
/// is in sight, on any device. When the last place is gone it rests.
#[test]
fn the_list_renews_while_any_place_shows_it() {
    for other in ["home", "search"] {
        let r = rig(Fake::new(lineup("a", 2), lineup("b", 4), Vec::new()));
        let lists = || r.fake.list_calls.load(Ordering::SeqCst);
        let six_minutes = || {
            *r.clock.0.lock().unwrap() += 6 * MIN;
            r.ticker.release(1);
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        r.vm.send(Do::Open);
        wait_for("the first load", || count(&r.vm) == 2);
        r.vm.send(place(other, true));
        r.vm.send(Do::Visible(true));
        r.vm.send(Do::Visible(false));
        six_minutes();
        wait_for("the renewal after Live TV closed", || lists() == 2);
        wait_for("its rows", || count(&r.vm) == 4);

        // The next place comes before the old one goes: no gap, and saying it twice changes nothing.
        r.vm.send(place("page", true));
        r.vm.send(place("page", true));
        r.vm.send(place(other, false));
        six_minutes();
        wait_for("the renewal on the page", || lists() == 3);

        r.vm.send(place("page", false));
        six_minutes();
        assert_eq!(lists(), 3, "nobody shows the list");
        r.vm.send(place(other, true));
        r.ticker.release(1);
        wait_for("the renewal once it is back", || lists() == 4);
    }
}

#[test]
fn the_shell_fed_input_still_works_next_to_a_provider() {
    let r = rig(Fake::new(Vec::new(), Vec::new(), Vec::new()));
    r.vm.apply(swiftly_vm::channels_vm::ChannelsInput::Loaded(lineup(
        "s", 2,
    )));
    assert_eq!(count(&r.vm), 2);
}

/// 160 channels on three pages, one of them a favourite: `wanted` is the last one.
fn many_with_one_favourite() -> (Vec<Channel>, ChannelId) {
    let all = lineup("a", 160);
    let wanted = all.last().unwrap().id.clone();
    (all, wanted)
}

fn found(vm: &ChannelsVm<LocalFavourites>) -> Vec<ChannelId> {
    vm.state()
        .search_rows()
        .into_iter()
        .map(|r| r.channel.id)
        .collect()
}

#[test]
fn a_search_rings_when_only_channels_outside_the_chosen_group_match() {
    let (all, wanted) = many_with_one_favourite();
    let favourite = all[0].id.clone();
    let r = rig(Fake::new(all, Vec::new(), Vec::new()));
    r.vm.send(Do::Open);
    wait_for("all 160 channels", || count(&r.vm) == 160);
    r.vm.send(Do::ToggleFavourite(favourite));
    r.vm.send(Do::Group("favourites".into()));
    assert_eq!(count(&r.vm), 1, "the group shows the favourite alone");
    // The shell reads again only when the version moves.
    let seen = r.vm.version();
    r.vm.send(Do::Search("a 159".into()));
    assert_eq!(found(&r.vm), vec![wanted]);
    assert!(r.vm.version() > seen, "the shell is told");
    let seen = r.vm.version();
    r.vm.send(Do::Search(String::new()));
    assert!(r.vm.version() > seen, "and told when the word is gone");
}

#[test]
fn a_search_before_the_channels_are_there_waits_and_then_finds() {
    let (all, wanted) = many_with_one_favourite();
    let r = rig(Fake::new(all, Vec::new(), vec![0]));
    r.vm.send(Do::Open);
    r.vm.send(Do::Search("a 159".into()));
    assert!(
        r.vm.state().search_hits().waiting,
        "not \"nothing found\" yet"
    );
    r.fake.gate(0).open();
    wait_for("the late hit", || found(&r.vm) == vec![wanted.clone()]);
    assert!(!r.vm.state().search_hits().waiting);
}

#[test]
fn a_search_that_finds_nothing_stops_waiting_and_rings() {
    let (all, _) = many_with_one_favourite();
    let r = rig(Fake::new(all, Vec::new(), vec![0]));
    r.vm.send(Do::Open);
    r.vm.send(Do::Search("nowhere".into()));
    let seen = r.vm.version();
    r.fake.gate(0).open();
    wait_for("the answer", || !r.vm.state().search_hits().waiting);
    // The answer comes on another thread: the state is there first, the bell rings right after it.
    wait_for("the bell", || r.vm.version() > seen);
    // A later refresh with channels on screen is no reason to wait again.
    r.vm.send(Do::Refresh);
    assert!(!r.vm.state().search_hits().waiting);
}

#[test]
fn a_search_beside_the_list_brings_the_programmes_of_its_best_hits_and_rings() {
    let (all, wanted) = many_with_one_favourite();
    let favourite = all[0].id.clone();
    let r = rig(Fake::new(all, Vec::new(), Vec::new()));
    r.vm.send(Do::Open);
    wait_for("all 160 channels", || count(&r.vm) == 160);
    r.vm.send(Do::ToggleFavourite(favourite));
    r.vm.send(Do::Group("favourites".into()));
    let seen = r.vm.version();
    let hit = |word: &str| r.vm.find(word).search_rows();
    assert_eq!(hit("a 159")[0].channel.id, wanted);
    wait_for("the programme", || hit("a 159")[0].now.is_some());
    assert!(
        r.vm.version() > seen,
        "the page is told, though no row of the group moved"
    );
    assert_eq!(r.vm.state().query(), "", "the list keeps its own search");
    let asked = || r.fake.asked.lock().unwrap().len();
    assert_eq!(asked(), 1, "asked once, however often the page reads");
    // Many hits: only the best ones.
    assert!(hit("a 1").len() > 25);
    wait_for("the best hits", || asked() > 1);
    assert!(asked() <= 26, "{}", asked());
}
