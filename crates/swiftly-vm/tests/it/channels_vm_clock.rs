//! A list built over a provider knows the time from the host clock before its first tick: the rows show what
//! airs now (Jellyfin fixture shape: programs around the clock, one channel without data).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::unimplemented)]

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel as mpsc};
use std::sync::{Arc, Mutex};

use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::provider::{LiveTvProvider, Page, SessionIds};
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, CloseVia, FavOrigin, GuideFailure,
    GuideScope, LiveStreamHandle, NowNext, Program, ProgramId, ServerFamily, TuneFailure, TuneRef,
    UtcMs,
};
use swiftly_vm::channels_vm::{
    ChannelsInput as In, ChannelsIntent as Do, ChannelsVm, FavouriteMode,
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

struct Fake;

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
        let _ = (channel, on);
        Ok(FavOrigin::Server)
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

#[test]
fn rows_show_the_airing_program_before_the_host_ticks() {
    let (tx, _done) = mpsc();
    let clock = Arc::new(At(AtomicU64::new((NOW as f64 / 1000.0).to_bits())));
    let vm = ChannelsVm::new(LocalFavourites::default(), FavouriteMode::Server).with_provider(
        Arc::new(Fake),
        Arc::new(Threads(Mutex::new(tx))),
        clock,
    );
    // No `Clock` input at all: the shell ticks only once a minute.
    vm.send(Do::Open);
    vm.apply(In::Loaded(lineup()));
    let half = 30 * 60_000;
    let nn = |ch: &str| NowNext {
        channel: id(ch),
        now: Some(Program::new(
            &format!("{ch}a"),
            ch,
            NOW - half,
            NOW + half,
            "Now show",
        )),
        next: Some(Program::new(
            &format!("{ch}b"),
            ch,
            NOW + half,
            NOW + 2 * half,
            "Next show",
        )),
        progress: Some(0.5),
        at: NOW,
    };
    // Channel 3 has no data on purpose.
    vm.apply(In::NowNext(vec![nn("1"), nn("2")]));
    let rows = vm.state().rows(0, 3);
    for row in &rows[..2] {
        assert_eq!(row.now.as_ref().map(|p| p.title.as_str()), Some("Now show"));
        assert_eq!(
            row.next.as_ref().map(|p| p.title.as_str()),
            Some("Next show")
        );
        assert!(row.progress.is_some());
    }
    assert!(rows[2].now.is_none() && rows[2].next.is_none());
}
