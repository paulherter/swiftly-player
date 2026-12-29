//! Two quick messages of the server on an open page: the last one is never lost, a load that runs is not cut off, and what
//! waited for one account is not loaded for the next. The pause itself is in `src/reload_pause_tests.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::script::{Script, host, list, movie, wait_for};
use common::{Net, account};
use swiftly_cache::{CacheConfig, EntityCache};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_vm::{
    HomeIntent, HomePrefs, HomeVm, Host, LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm,
    RailKind, ViewCache,
};

/// Longer than the pause between two loads.
const LONGER: Duration = Duration::from_millis(3600);

/// The films of a server whose names carry the state it is in.
fn films(state: &Arc<AtomicUsize>) -> Arc<Script> {
    let state = state.clone();
    Script::new(move |r| {
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        let now = state.load(Ordering::SeqCst);
        let all: Vec<_> = (0..40)
            .map(|n| {
                let mut m = movie(n);
                m["Name"] = format!("Titel {n:03} Stand {now}").into();
                m
            })
            .collect();
        Some(list(&all, all.len()))
    })
}

fn cached() -> (ViewCache, Host) {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let host = Host {
        cache: Some(cache.clone()),
        ..host()
    };
    (cache, host)
}

fn library(net: &Arc<Script>, host: Host) -> LibraryVm<Script> {
    let spec = LibrarySpec {
        source: ShelfSource::new(Some("lib1"), Some("movies"), false, &[]),
        genre: None,
        remember_name: None,
    };
    let vm = LibraryVm::new(
        net.clone(),
        host,
        Arc::new(MemoryKeyValue::new()),
        spec,
        Some(account("A")),
    )
    .unwrap();
    vm.send(LibraryIntent::Load);
    wait_for("the first load", || {
        vm.status().status == LibraryStatus::Ready
    });
    vm
}

fn shows(vm: &LibraryVm<Script>, state: usize) -> bool {
    let grid = vm.grid();
    let first = grid.tiles.first();
    first.is_some_and(|t| t.title.ends_with(&format!("Stand {state}")))
}

fn message(cache: &ViewCache) {
    let scope = ViewCache::scope(&account("A"));
    cache.entity_cache().lists_changed(&scope);
}

/// Waits until nothing was asked for a while (what a page asks after it is up) and gives the number of requests.
fn settled(asked: impl Fn() -> usize) -> usize {
    let mut last = asked();
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let now = asked();
        if now == last {
            return now;
        }
        last = now;
    }
}

#[test]
fn a_list_shows_the_last_of_two_quick_messages_and_then_rests() {
    let state = Arc::new(AtomicUsize::new(0));
    let net = films(&state);
    let (cache, host) = cached();
    let vm = library(&net, host);
    state.store(1, Ordering::SeqCst);
    message(&cache);
    wait_for("the first message", || shows(&vm, 1));
    state.store(2, Ordering::SeqCst);
    message(&cache);
    wait_for("the last message", || shows(&vm, 2));
    let asked = settled(|| net.count("/Items"));
    std::thread::sleep(LONGER);
    assert_eq!(net.count("/Items"), asked, "nothing new, nothing loaded");
}

#[test]
fn a_message_while_the_list_loads_is_shown_after_that_load() {
    let state = Arc::new(AtomicUsize::new(0));
    let net = films(&state);
    let (cache, host) = cached();
    let vm = library(&net, host);
    let before = settled(|| net.count("/Items"));
    net.gate.close();
    state.store(1, Ordering::SeqCst);
    message(&cache);
    wait_for("the load", || net.count("/Items") > before);
    let running = settled(|| net.count("/Items"));
    state.store(2, Ordering::SeqCst);
    message(&cache);
    // The answer takes longer than the pause: the load that runs is not started over.
    std::thread::sleep(LONGER);
    assert_eq!(net.count("/Items"), running);
    net.gate.open();
    wait_for("the message that came meanwhile", || shows(&vm, 2));
}

#[test]
fn what_waited_is_not_loaded_for_the_next_account_nor_for_a_closed_list() {
    let state = Arc::new(AtomicUsize::new(0));
    let (cache, host) = cached();
    let (switched, closed) = (films(&state), films(&state));
    let one = library(&switched, host.clone());
    let two = library(&closed, host);
    settled(|| switched.count("/Items") + closed.count("/Items"));
    state.store(1, Ordering::SeqCst);
    message(&cache);
    wait_for("the first message", || shows(&one, 1) && shows(&two, 1));
    message(&cache);
    one.send(LibraryIntent::AccountSwitched {
        account: Some(account("B")),
    });
    drop(two);
    wait_for("the next account", || {
        one.status().status == LibraryStatus::Ready
    });
    let asked = settled(|| switched.count("/Items"));
    let left = closed.count("/Items");
    std::thread::sleep(LONGER);
    assert_eq!(switched.count("/Items"), asked, "loaded for the wrong one");
    assert_eq!(closed.count("/Items"), left, "loaded for nobody");
}

fn home(net: &Arc<Net>, host: Host) -> HomeVm<Net> {
    let vm = HomeVm::new(net.clone(), host, HomePrefs::default(), Some(account("A"))).unwrap();
    vm.send(HomeIntent::Load);
    common::until(&vm, "the first load", common::ready);
    vm
}

fn rows(net: &Net) -> usize {
    let seen = net.seen.lock().unwrap();
    seen.iter()
        .filter(|r| r.url.path().ends_with("UserItems/Resume"))
        .count()
}

fn continues(vm: &HomeVm<Net>, id: &str) -> bool {
    let rails = vm.rails();
    let row = rails
        .rails
        .iter()
        .find(|r| r.kind == RailKind::ContinueWatching);
    row.is_some_and(|r| r.ids.iter().any(|i| i == id))
}

#[test]
fn the_start_page_shows_the_last_of_two_quick_messages_and_then_rests() {
    let net = Net::new(true);
    let (cache, host) = cached();
    let vm = home(&net, host);
    let before = settled(|| rows(&net));
    assert!(continues(&vm, "r1"));
    message(&cache);
    wait_for("the first message", || rows(&net) == before + 1);
    // Watched to its end right after it.
    net.r1_finished.store(true, Ordering::SeqCst);
    message(&cache);
    wait_for("the last message", || !continues(&vm, "r1"));
    assert_eq!(rows(&net), before + 2);
    std::thread::sleep(LONGER);
    assert_eq!(rows(&net), before + 2, "nothing new, nothing loaded");

    // The next person: what waited for the first one is not loaded for them.
    message(&cache);
    message(&cache);
    vm.send(HomeIntent::AccountSwitched {
        account: Some(account("B")),
    });
    common::until(&vm, "the next account", common::ready);
    let asked = settled(|| rows(&net));
    std::thread::sleep(LONGER);
    assert_eq!(rows(&net), asked, "loaded for the wrong one");
}

#[test]
fn a_message_while_the_start_page_loads_is_shown_after_that_load() {
    let net = Net::new(true);
    let (cache, host) = cached();
    let vm = home(&net, host);
    let before = settled(|| rows(&net));
    net.gate.close();
    message(&cache);
    wait_for("the load", || rows(&net) == before + 1);
    net.r1_finished.store(true, Ordering::SeqCst);
    message(&cache);
    std::thread::sleep(LONGER);
    assert_eq!(rows(&net), before + 1, "the load that runs is not cut off");
    net.gate.open();
    wait_for("the message that came meanwhile", || !continues(&vm, "r1"));
}
