//! The core runs the favourite write itself through the Live TV provider and feeds the answer back.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::unimplemented)]

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel as mpsc};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::provider::{LiveTvProvider, Page, SessionIds};
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, CloseVia, FavOrigin, GuideFailure,
    GuideScope, LiveStreamHandle, Program, ProgramId, ServerFamily, TuneFailure, TuneRef, UtcMs,
};
use swiftly_vm::channels_vm::{
    ChannelsInput as In, ChannelsIntent as Do, ChannelsVm, Effect, FavouriteMode,
};
use swiftly_vm::{Clock, Spawner};

const NOW: UtcMs = 1_000_000_000_000;

fn id(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}

fn channel(id: &str, number: &str, name: &str, groups: &[&str]) -> Channel {
    let mut c = Channel::new(
        id,
        number,
        name,
        TuneRef::Jellyfin {
            item_id: id.to_owned(),
        },
    );
    c.groups = groups.iter().map(|g| (*g).to_owned()).collect();
    c
}

fn lineup() -> Vec<Channel> {
    ["1", "2", "3"]
        .iter()
        .map(|n| channel(n, n, &format!("Chan {n}"), &[]))
        .collect()
}

#[derive(Clone, Copy)]
enum Mode {
    Ok,
    Refuse,
    Never,
}

struct Fake {
    mode: Mutex<Mode>,
    calls: Mutex<Vec<(ChannelId, bool)>>,
}

impl LiveTvProvider for Fake {
    fn family(&self) -> ServerFamily {
        ServerFamily::Jellyfin
    }
    fn guide_scope(&self) -> GuideScope {
        GuideScope::PerChannel
    }
    async fn availability(&self) -> Result<Availability, GuideFailure> {
        unimplemented!()
    }
    async fn channels(&self, _page: Page) -> Result<ChannelPage, GuideFailure> {
        unimplemented!()
    }
    async fn programs(
        &self,
        _channels: &[ChannelId],
        _from: UtcMs,
        _to: UtcMs,
        _generation: u64,
    ) -> Result<Vec<Program>, GuideFailure> {
        unimplemented!()
    }
    async fn program_detail(&self, _id: &ProgramId) -> Result<Program, GuideFailure> {
        unimplemented!()
    }
    async fn on_now(&self, _limit: u32) -> Result<Vec<Program>, GuideFailure> {
        unimplemented!()
    }
    async fn set_favourite(
        &self,
        channel: &ChannelId,
        on: bool,
    ) -> Result<FavOrigin, GuideFailure> {
        self.calls.lock().unwrap().push((channel.clone(), on));
        let mode = *self.mode.lock().unwrap();
        match mode {
            Mode::Ok => Ok(FavOrigin::Server),
            Mode::Refuse => Err(GuideFailure::Server),
            Mode::Never => std::future::pending().await,
        }
    }
    async fn open(
        &self,
        _tune: &TuneRef,
        _generation: u64,
        _session: &SessionIds,
    ) -> Result<LiveStreamHandle, TuneFailure> {
        unimplemented!()
    }
    async fn close(&self, _close: &CloseRef, _via: CloseVia) {}
}

/// Runs every task on its own thread and says when one is done.
struct Threads(Mutex<Sender<()>>);

impl Spawner for Threads {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        let done = self.0.lock().unwrap().clone();
        std::thread::spawn(move || {
            futures_executor::block_on(task);
            let _ = done.send(());
        });
    }
}

struct At(AtomicU64);

impl Clock for At {
    fn now(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::SeqCst))
    }
}

struct Rig {
    vm: ChannelsVm<LocalFavourites>,
    fake: Arc<Fake>,
    done: std::sync::mpsc::Receiver<()>,
}

fn rig(mode: Mode) -> Rig {
    let fake = Arc::new(Fake {
        mode: Mutex::new(mode),
        calls: Mutex::new(Vec::new()),
    });
    let (tx, done) = mpsc();
    let clock = Arc::new(At(AtomicU64::new((NOW as f64 / 1000.0).to_bits())));
    let vm = ChannelsVm::new(LocalFavourites::default(), FavouriteMode::Server).with_provider(
        Arc::clone(&fake),
        Arc::new(Threads(Mutex::new(tx))),
        clock,
    );
    vm.send(Do::Open);
    vm.apply(In::Clock(NOW));
    vm.apply(In::Loaded(lineup()));
    Rig { vm, fake, done }
}

impl Rig {
    fn wait(&self) {
        self.done
            .recv_timeout(Duration::from_secs(5))
            .expect("the favourite task finished");
    }
    fn favs(&self) -> Vec<String> {
        self.vm
            .state()
            .rows(0, 100)
            .into_iter()
            .filter(|r| r.channel.favourite)
            .map(|r| r.channel.name)
            .collect()
    }
}

fn is_request(fx: &[Effect]) -> bool {
    fx.iter()
        .any(|e| matches!(e, Effect::SetServerFavourite { .. }))
}

#[test]
fn the_core_writes_the_favourite_and_the_shell_never_sees_the_effect() {
    let r = rig(Mode::Ok);
    let fx = r.vm.send(Do::ToggleFavourite(id("2")));
    assert!(!is_request(&fx), "{fx:?}");
    r.wait();
    assert_eq!(*r.fake.calls.lock().unwrap(), vec![(id("2"), true)]);
    assert_eq!(r.favs(), ["Chan 2"]);
    // Answered: a list from the server wins again.
    r.vm.apply(In::Loaded(lineup()));
    assert!(r.favs().is_empty());
    assert!(r.vm.take_events().is_empty());
}

#[test]
fn a_refusal_rolls_the_flag_back_and_leaves_an_event_for_the_shell() {
    let r = rig(Mode::Refuse);
    r.vm.send(Do::ToggleFavourite(id("2")));
    r.wait();
    assert!(r.favs().is_empty());
    assert_eq!(
        r.vm.take_events(),
        vec![Effect::FavouriteRolledBack(id("2"))]
    );
    assert!(r.vm.take_events().is_empty(), "taken once");
}

#[test]
fn a_provider_that_never_answers_is_refused_at_the_deadline() {
    let r = rig(Mode::Never);
    r.vm.send(Do::ToggleFavourite(id("2")));
    assert_eq!(r.favs(), ["Chan 2"]);
    let fx = r.vm.apply(In::Clock(NOW + 15_000));
    assert!(fx.contains(&Effect::FavouriteRolledBack(id("2"))), "{fx:?}");
    assert!(r.favs().is_empty());
}

#[test]
fn a_fast_double_toggle_sends_two_requests_one_after_the_other() {
    let r = rig(Mode::Ok);
    r.vm.send(Do::ToggleFavourite(id("2")));
    r.vm.send(Do::ToggleFavourite(id("2")));
    r.wait();
    r.wait();
    assert_eq!(
        *r.fake.calls.lock().unwrap(),
        vec![(id("2"), true), (id("2"), false)]
    );
    assert!(r.favs().is_empty());
}

#[test]
fn without_a_provider_the_shell_still_gets_the_effect() {
    let vm = ChannelsVm::new(LocalFavourites::default(), FavouriteMode::Server);
    vm.send(Do::Open);
    vm.apply(In::Clock(NOW));
    vm.apply(In::Loaded(lineup()));
    let fx = vm.send(Do::ToggleFavourite(id("2")));
    assert!(is_request(&fx));
}
