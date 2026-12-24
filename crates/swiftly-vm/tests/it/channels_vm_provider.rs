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
fn a_refused_favourite_has_the_sentence_of_every_refused_action() {
    assert_eq!(
        Effect::FavouriteRolledBack(id("2")).hint(),
        Some("Das hat nicht geklappt.")
    );
    // Work for the host has no words.
    assert_eq!(Effect::SaveHidden(vec![id("2")]).hint(), None);
    assert_eq!(Effect::WakeAt(NOW).hint(), None);
}

/// Takes the events the moment the bell rings, as a shell that reads right after `changed`.
struct TakesAtTheBell {
    vm: Arc<ChannelsVm<LocalFavourites>>,
    seen: Mutex<Vec<Effect>>,
}

impl std::task::Wake for TakesAtTheBell {
    fn wake(self: Arc<Self>) {
        let events = self.vm.take_events();
        self.seen.lock().unwrap().extend(events);
    }
}

/// Keeps the tasks until the test runs them.
#[derive(Default)]
struct Held(Mutex<Vec<Pin<Box<dyn Future<Output = ()> + Send>>>>);

impl Spawner for Held {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        self.0.lock().unwrap().push(task);
    }
}

#[test]
fn the_refusal_is_there_when_the_bell_rings() {
    let held = Arc::new(Held::default());
    let vm = Arc::new(
        ChannelsVm::new(LocalFavourites::default(), FavouriteMode::Server).with_provider(
            Arc::new(Fake {
                mode: Mutex::new(Mode::Refuse),
                calls: Mutex::new(Vec::new()),
            }),
            Arc::clone(&held) as Arc<dyn Spawner>,
            Arc::new(At(AtomicU64::new((NOW as f64 / 1000.0).to_bits()))),
        ),
    );
    vm.send(Do::Open);
    vm.apply(In::Clock(NOW));
    vm.apply(In::Loaded(lineup()));
    vm.send(Do::ToggleFavourite(id("2")));
    let shell = Arc::new(TakesAtTheBell {
        vm: Arc::clone(&vm),
        seen: Mutex::new(Vec::new()),
    });
    let waker = std::task::Waker::from(Arc::clone(&shell));
    let mut changed = Box::pin(vm.changed(vm.version()));
    assert!(
        changed
            .as_mut()
            .poll(&mut std::task::Context::from_waker(&waker))
            .is_pending()
    );
    let tasks = std::mem::take(&mut *held.0.lock().unwrap());
    for task in tasks {
        futures_executor::block_on(task);
    }
    assert_eq!(
        *shell.seen.lock().unwrap(),
        [Effect::FavouriteRolledBack(id("2"))]
    );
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

#[test]
fn what_has_to_be_stored_goes_to_the_keeper_whoever_sends() {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&kept);
    let vm = ChannelsVm::new(LocalFavourites::default(), FavouriteMode::Local).with_keeper(
        Arc::new(move |e: &Effect| store.lock().unwrap().push(e.clone())),
    );
    vm.apply(In::Loaded(lineup()));
    // The sender drops what comes back, as a page that only wants the list to change.
    let rest = [
        vm.send(Do::ToggleFavourite(id("2"))),
        vm.send(Do::Hide(id("3"), true)),
    ]
    .concat();
    assert_eq!(
        *kept.lock().unwrap(),
        [
            Effect::SaveLocalFavourites(vec![id("2")]),
            Effect::SaveHidden(vec![id("3")])
        ]
    );
    assert!(!rest.iter().any(Effect::is_save), "{rest:?}");
}
