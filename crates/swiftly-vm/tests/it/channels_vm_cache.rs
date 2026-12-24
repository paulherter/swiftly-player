//! A first load that fails (server down, no network) falls back to the stored channel list in
//! the core: rows stay, the view is stale or offline instead of the failed card, and the list
//! says when it was fetched. Without a stored list the failed card stays.
#![allow(clippy::unwrap_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use common::script::wait_for;
use common::{Gate, Pool, pool};
use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::provider::{Page, SessionIds};
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, FavOrigin, GuideFailure, GuideScope,
    LiveStreamHandle, LiveTvProvider, Program, ProgramId, ServerFamily, TuneFailure, TuneRef,
    UtcMs,
};
use swiftly_vm::channels_vm::{ChannelsIntent as Do, ChannelsVm, FavouriteMode, ListView};
use swiftly_vm::{Clock, Sleeper};

const MIN: i64 = 60_000;
const T0: i64 = 1_000_000_000_000;

struct Clk(Mutex<i64>);
impl Clock for Clk {
    fn now(&self) -> f64 {
        *self.0.lock().unwrap() as f64 / 1000.0
    }
}

struct Idle;
impl Sleeper for Idle {
    fn sleep(
        &self,
        _seconds: f64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        Box::pin(std::future::pending::<()>())
    }
}

/// A provider that answers `lineup` until `down` is set, then fails with `failure`. An answer waits for `answers`.
struct Fake {
    answers: Arc<Gate>,
    down: AtomicBool,
    failure: GuideFailure,
}

fn lineup(n: u32) -> Vec<Channel> {
    (0..n)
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
        .collect()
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
    async fn channels(&self, _page: Page) -> Result<ChannelPage, GuideFailure> {
        self.answers.wait().await;
        if self.down.load(Ordering::SeqCst) {
            return Err(self.failure);
        }
        let all = lineup(4);
        Ok(ChannelPage {
            total: Some(4),
            start: 0,
            channels: all,
        })
    }
    async fn programs(
        &self,
        _c: &[ChannelId],
        _f: UtcMs,
        _t: UtcMs,
        _g: u64,
    ) -> Result<Vec<Program>, GuideFailure> {
        Ok(Vec::new())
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

fn scope() -> Scope {
    Scope::new("https://tv.example.test", "u1")
}

fn new_cache(clock: &Arc<Clk>) -> EpgCache {
    let c = Arc::clone(clock);
    let config = CacheConfig {
        now: Arc::new(move || *c.0.lock().unwrap() as f64 / 1000.0),
        ..CacheConfig::default()
    };
    EpgCache::new(EntityCache::in_memory(config).unwrap())
}

/// A cold start: the stored list of an earlier session (stored at `T0`), 20 minutes later, the
/// server failing with `failure`.
fn cold_start(failure: GuideFailure, stored: bool) -> (ChannelsVm<LocalFavourites>, Arc<Clk>) {
    let (vm, clock, answers) = cold_start_held(failure, stored);
    answers.open();
    (vm, clock)
}

/// [`cold_start`] with a server that says nothing until the returned gate opens.
fn cold_start_held(
    failure: GuideFailure,
    stored: bool,
) -> (ChannelsVm<LocalFavourites>, Arc<Clk>, Arc<Gate>) {
    let clock = Arc::new(Clk(Mutex::new(T0)));
    let cache = new_cache(&clock);
    if stored {
        let ticket = cache.begin_refresh(&scope());
        cache.put_channels(&ticket, &lineup(4)).unwrap();
    }
    *clock.0.lock().unwrap() = T0 + 20 * MIN;
    let answers = Arc::new(Gate::default());
    let fake = Arc::new(Fake {
        answers: Arc::clone(&answers),
        down: AtomicBool::new(true),
        failure,
    });
    let vm = ChannelsVm::new(LocalFavourites::new(), FavouriteMode::Local)
        .with_provider(
            fake,
            Arc::new(Pool(pool())),
            Arc::clone(&clock) as Arc<dyn Clock>,
        )
        .with_loading(Arc::new(Idle))
        .with_cache(cache, scope());
    (vm, clock, answers)
}

/// Both answers are in: the server's failure and the stored list. They come in either order. The stored list alone shows
/// plain rows while the server is still asked, so "something is on screen" does not mean the failure has arrived.
fn settled(vm: &ChannelsVm<LocalFavourites>) -> bool {
    matches!(
        vm.state().view(),
        ListView::Stale(_) | ListView::Offline { .. }
    )
}

#[test]
fn the_stored_list_shows_as_rows_until_the_server_has_failed() {
    let (vm, _clock, answers) = cold_start_held(GuideFailure::Server, true);
    vm.send(Do::Open);
    wait_for("the stored rows", || vm.state().view() == ListView::Rows);
    assert_eq!(vm.state().rows(0, 10).len(), 4);
    assert_eq!(vm.state().cache_fetched(), Some(T0));
    assert!(!settled(&vm), "the server has not answered yet");
    answers.open();
    wait_for("the failure", || settled(&vm));
    assert_eq!(vm.state().view(), ListView::Stale(GuideFailure::Server));
    assert_eq!(vm.state().rows(0, 10).len(), 4);
}

#[test]
fn a_failed_first_load_shows_the_stored_list_as_stale_with_its_fetch_time() {
    let (vm, clock) = cold_start(GuideFailure::Server, true);
    vm.send(Do::Open);
    wait_for("the stored list", || settled(&vm));
    let state = vm.state();
    assert_eq!(state.view(), ListView::Stale(GuideFailure::Server));
    assert_eq!(state.rows(0, 10).len(), 4);
    assert_eq!(state.cache_fetched(), Some(T0));
    assert_eq!(
        state.updated_text(),
        Some("Aktualisiert vor 20 Min.".to_owned())
    );
    drop(clock);
}

#[test]
fn offline_the_stored_list_replaces_the_failed_card() {
    let (vm, _clock) = cold_start(GuideFailure::Offline, true);
    vm.send(Do::Open);
    wait_for("the stored list", || settled(&vm));
    assert!(matches!(vm.state().view(), ListView::Offline { .. }));
    assert_eq!(vm.state().rows(0, 10).len(), 4);
    assert_eq!(vm.state().cache_fetched(), Some(T0));
}

#[test]
fn without_a_stored_list_the_failed_card_stays() {
    let (vm, _clock) = cold_start(GuideFailure::Server, false);
    vm.send(Do::Open);
    wait_for("the failure", || {
        vm.state().view() == ListView::Failed(GuideFailure::Server)
    });
    assert_eq!(vm.state().cache_fetched(), None);
    assert_eq!(vm.state().updated_text(), None);
}
