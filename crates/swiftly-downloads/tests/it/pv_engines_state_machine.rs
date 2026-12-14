//! Guard: any interleaving of pause, resume, network drop, address ok and address failure ends in a state the user
//! can act on. Never stuck in Waits without a trigger, never Error after a single transient failure that follows a
//! success.

#![allow(clippy::expect_used)]

use crate::common;

use std::collections::HashMap;

use common::*;
use proptest::prelude::*;
use swiftly_downloads::{DownloadManagerState, DownloadState, Effect, Intent};

const IDS: [&str; 2] = ["a", "b"];

#[derive(Debug, Clone)]
enum Ev {
    Halt(usize),
    Resume(usize),
    NetDrop,
    NetUp,
    AddressOk(usize),
    AddressFail(usize),
    StaleFail(usize),
    Tick,
}

fn ev() -> impl Strategy<Value = Ev> {
    prop_oneof![
        (0..2usize).prop_map(Ev::Halt),
        (0..2usize).prop_map(Ev::Resume),
        Just(Ev::NetDrop),
        Just(Ev::NetUp),
        (0..2usize).prop_map(Ev::AddressOk),
        (0..2usize).prop_map(Ev::AddressFail),
        (0..2usize).prop_map(Ev::StaleFail),
        Just(Ev::Tick),
    ]
}

struct Rig {
    m: DownloadManagerState,
    /// The address request each title is waiting on (id -> generation), as the platform would see it.
    out: HashMap<String, i64>,
    /// Applied address failures since the last applied good answer, per title.
    fails: HashMap<String, u32>,
    /// Titles that were started once (only those have a generation a stale answer can differ from).
    seen: std::collections::HashSet<String>,
}

impl Rig {
    fn run(&mut self, intent: Intent) {
        let fx = self.m.handle(intent);
        for e in fx {
            if let Effect::RequestAddress { id, generation, .. } = e {
                self.seen.insert(id.clone());
                self.out.insert(id, generation);
            }
        }
    }

    fn state(&self, i: usize) -> DownloadState {
        self.m.item(IDS[i]).expect("item").state
    }

    fn step(&mut self, e: &Ev) {
        match e {
            Ev::Halt(i) => {
                self.out.remove(IDS[*i]);
                self.run(Intent::Halt(IDS[*i].into()));
            }
            Ev::Resume(i) => {
                self.out.remove(IDS[*i]);
                self.run(Intent::Resume(IDS[*i].into()));
            }
            Ev::NetDrop => {
                // A drop puts running titles back: their old requests are void.
                self.out.clear();
                self.run(Intent::NetworkChanged {
                    wlan: false,
                    none: true,
                });
            }
            Ev::NetUp => self.run(Intent::NetworkChanged {
                wlan: true,
                none: false,
            }),
            Ev::Tick => self.run(Intent::Tick),
            Ev::AddressOk(i) => {
                if let Some(generation) = self.out.remove(IDS[*i]) {
                    self.fails.remove(IDS[*i]);
                    self.run(Intent::AddressReady {
                        id: IDS[*i].into(),
                        generation,
                        address: "https://srv/x".into(),
                    });
                }
            }
            Ev::AddressFail(i) => {
                if let Some(generation) = self.out.remove(IDS[*i]) {
                    *self.fails.entry(IDS[*i].into()).or_default() += 1;
                    self.run(Intent::AddressFailed {
                        id: IDS[*i].into(),
                        generation,
                        reason: swiftly_downloads::REASON_NO_ADDRESS.into(),
                    });
                }
            }
            Ev::StaleFail(i) if self.seen.contains(IDS[*i]) => {
                // An answer of a request that was replaced long ago changes nothing.
                let before = self.state(*i);
                self.m.handle(Intent::AddressFailed {
                    id: IDS[*i].into(),
                    generation: -7,
                    reason: swiftly_downloads::REASON_NO_ADDRESS.into(),
                });
                assert_eq!(self.state(*i), before, "a stale failure changed the state");
            }
            Ev::StaleFail(_) => {}
        }
    }

    fn check_step(&self) {
        let loading = (0..2)
            .filter(|i| self.state(*i) == DownloadState::Loads)
            .count();
        assert!(loading <= 1, "two titles load at once");
        for (i, id) in IDS.iter().enumerate() {
            if self.state(i) == DownloadState::Error {
                assert!(
                    self.fails.get(*id).copied().unwrap_or(0) >= 2,
                    "{}: Error after fewer than two failed address requests since the last good one",
                    id
                );
            }
        }
    }
}

fn rig() -> Rig {
    let mut m = DownloadManagerState::new(1_000, false, false, Box::new(Fake));
    m.handle(Intent::SignIn {
        account: Some("u1".into()),
        stored: vec![],
        client: true,
    });
    m.handle(Intent::RunningTransfers(vec![]));
    let mut r = Rig {
        m,
        out: HashMap::new(),
        fails: HashMap::new(),
        seen: Default::default(),
    };
    r.run(Intent::NetworkChanged {
        wlan: true,
        none: false,
    });
    r.run(Intent::Add {
        items: IDS.iter().map(|i| entry(i)).collect(),
        images: HashMap::new(),
        check_space: false,
    });
    r
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn every_interleaving_ends_actionable(events in proptest::collection::vec(ev(), 0..40)) {
        let mut r = rig();
        for e in &events {
            r.step(e);
            r.check_step();
        }
        // The trigger the user or the system gives at the end: the network is back and the queue ticks.
        r.run(Intent::NetworkChanged { wlan: true, none: false });
        r.run(Intent::Tick);
        let any_loading = (0..2).any(|i| r.state(i) == DownloadState::Loads);
        for (i, id) in IDS.iter().enumerate() {
            if r.state(i) == DownloadState::Waits {
                prop_assert!(any_loading, "{} waits with nothing loading after a trigger: {events:?}", id);
            }
        }
        // Whatever stopped can be taken up again by the user, and then it runs or queues behind a running one.
        for id in IDS {
            r.run(Intent::Resume(id.into()));
        }
        let any_loading = (0..2).any(|i| r.state(i) == DownloadState::Loads);
        prop_assert!(any_loading, "after resuming everything nothing loads: {events:?}");
        for (i, id) in IDS.iter().enumerate() {
            prop_assert!(
                matches!(r.state(i), DownloadState::Loads | DownloadState::Waits),
                "{} is {:?} after resume: {events:?}", id, r.state(i)
            );
        }
    }
}
