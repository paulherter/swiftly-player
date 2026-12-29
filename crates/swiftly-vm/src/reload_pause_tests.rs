//! The pause on a clock the test moves: no real time passes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use swiftly_cache::Scope;

use super::ReloadPause;
use crate::host::{Clock, Host, Spawner};

type Task = Pin<Box<dyn Future<Output = ()> + Send>>;

/// The time, and the tasks that wait for it.
#[derive(Default)]
struct World {
    now: Mutex<f64>,
    tasks: Mutex<Vec<Task>>,
}

impl Clock for World {
    fn now(&self) -> f64 {
        *self.now.lock().unwrap()
    }
}

impl Spawner for World {
    fn spawn(&self, task: Task) {
        self.tasks.lock().unwrap().push(task);
    }
}

impl World {
    /// Lets `seconds` pass in steps of a tenth.
    fn pass(&self, seconds: f64) {
        for _ in 0..(seconds * 10.0).round() as usize {
            *self.now.lock().unwrap() += 0.1;
            let mut due = std::mem::take(&mut *self.tasks.lock().unwrap());
            due.retain_mut(|t| {
                t.as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            });
            self.tasks.lock().unwrap().extend(due);
        }
    }

    fn waits(&self) -> usize {
        self.tasks.lock().unwrap().len()
    }
}

/// One page: when and for whom it loaded, and whether it still loads.
struct Page {
    world: Arc<World>,
    pause: Arc<ReloadPause>,
    loads: Arc<Mutex<Vec<(f64, String)>>>,
    busy: Arc<AtomicBool>,
}

fn page() -> Page {
    let world = Arc::new(World::default());
    let host = Host {
        spawner: Arc::<World>::clone(&world),
        clock: Arc::<World>::clone(&world),
        store: Arc::new(swiftly_library::MemoryStore::new()),
        locale: swiftly_l10n::Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0".into(),
        cache: None,
        zone: crate::host::utc_zone(),
    };
    // Counts its own steps: `now` may be set back, the time that passes may not.
    let sleep: swiftly_plex::Sleep = Arc::new(|time: std::time::Duration| {
        let mut steps = (time.as_secs_f64() * 10.0 - 0.001).ceil() as usize;
        Box::pin(std::future::poll_fn(move |_| {
            steps = steps.saturating_sub(1);
            if steps == 0 {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }))
    });
    let loads: Arc<Mutex<Vec<(f64, String)>>> = Arc::default();
    let busy = Arc::new(AtomicBool::new(false));
    let (seen, still, time) = (Arc::clone(&loads), Arc::clone(&busy), Arc::clone(&world));
    let pause = ReloadPause::with_timer(&host, sleep, move |scope| {
        if still.load(Ordering::SeqCst) {
            return false;
        }
        seen.lock().unwrap().push((time.now(), scope.0.clone()));
        true
    });
    Page {
        world,
        pause,
        loads,
        busy,
    }
}

impl Page {
    fn heard(&self, who: &str) {
        self.pause.heard(&Scope(who.into()));
    }

    fn count(&self) -> usize {
        self.loads.lock().unwrap().len()
    }
}

#[test]
fn one_message_loads_once_and_nothing_waits() {
    let p = page();
    p.heard("a");
    assert_eq!(p.count(), 1, "at once");
    assert_eq!(p.world.waits(), 0);
    p.world.pass(10.0);
    assert_eq!(p.count(), 1);
}

#[test]
fn forty_messages_load_at_once_and_once_more_when_the_pause_is_over() {
    let p = page();
    for _ in 0..40 {
        p.heard("a");
    }
    assert_eq!(p.count(), 1);
    assert_eq!(p.world.waits(), 1, "one timer, not one per message");
    p.world.pass(2.8);
    assert_eq!(p.count(), 1);
    p.world.pass(0.4);
    assert_eq!(p.count(), 2, "the last message is not lost");
    // The load at the end of the pause begins one of its own, and what comes in it is not lost either.
    p.heard("a");
    assert_eq!(p.count(), 2);
    p.world.pass(3.2);
    assert_eq!(p.count(), 3);
    p.world.pass(10.0);
    assert_eq!(p.count(), 3);
    assert_eq!(p.world.waits(), 0);
}

#[test]
fn a_message_just_before_the_pause_is_over_loads_when_it_is() {
    let p = page();
    p.heard("a");
    p.world.pass(2.9);
    p.heard("a");
    assert_eq!(p.count(), 1);
    p.world.pass(0.3);
    assert_eq!(p.count(), 2);
    p.world.pass(10.0);
    assert_eq!(p.count(), 2);
}

#[test]
fn a_stream_of_messages_loads_every_three_seconds_and_is_never_put_off() {
    let p = page();
    for _ in 0..60 {
        p.heard("a");
        p.world.pass(0.2);
    }
    let at: Vec<f64> = p.loads.lock().unwrap().iter().map(|l| l.0).collect();
    assert!((4..=5).contains(&at.len()), "{at:?}");
    for pair in at.windows(2) {
        let gap = pair[1] - pair[0];
        assert!((2.9..=3.3).contains(&gap), "{at:?}");
    }
}

#[test]
fn a_page_that_still_loads_is_not_cut_off_but_loads_again_afterwards() {
    let p = page();
    p.busy.store(true, Ordering::SeqCst);
    p.heard("a");
    for _ in 0..20 {
        p.world.pass(0.5);
        p.heard("a");
    }
    assert_eq!(p.count(), 0);
    assert_eq!(p.world.waits(), 1);
    p.busy.store(false, Ordering::SeqCst);
    p.world.pass(3.2);
    assert_eq!(p.count(), 1);
    p.world.pass(10.0);
    assert_eq!(p.count(), 1);
}

#[test]
fn the_message_of_the_account_that_left_is_not_loaded_for_the_next_one() {
    let p = page();
    p.heard("a");
    p.heard("a");
    // Another account is in front now, and its server says something too.
    p.heard("b");
    p.world.pass(10.0);
    let who: Vec<String> = p
        .loads
        .lock()
        .unwrap()
        .iter()
        .map(|l| l.1.clone())
        .collect();
    assert_eq!(who, ["a", "b"]);
}

#[test]
fn a_load_for_another_reason_answers_what_waited() {
    let p = page();
    p.heard("a");
    p.heard("a");
    p.pause.loaded();
    p.world.pass(10.0);
    assert_eq!(p.count(), 1);
}

#[test]
fn a_clock_that_is_set_back_holds_the_page_no_longer_than_the_pause() {
    let p = page();
    *p.world.now.lock().unwrap() = 100_000.0;
    p.heard("a");
    *p.world.now.lock().unwrap() = 10.0;
    p.heard("a");
    p.world.pass(3.2);
    assert_eq!(p.count(), 2);
}
