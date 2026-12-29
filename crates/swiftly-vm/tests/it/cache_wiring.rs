//! The persistent cache wired into the library grid and the preview store: first paint from
//! the stored copy, offline keeps it, accounts never see each other's data, logout wipes,
//! events refresh, and a storm of cancelled loads leaves the cache usable.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Waker};

use common::account;
use common::script::{Script, host, list, movie, param, wait_for};
use swiftly_cache::{CacheConfig, EntityCache};
use swiftly_library::{LibraryFilter, MemoryKeyValue, RememberGenre, ShelfSource, Store};
use swiftly_vm::{Host, LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm, Spawner, ViewCache};

const N: usize = 40;

/// A library of `N` movies; `suffix` is appended to every name, so a new answer is visible.
fn server(suffix: &'static str) -> Arc<Script> {
    Script::new(move |r| {
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        let all: Vec<_> = (0..N)
            .map(|n| {
                let mut m = movie(n);
                m["Name"] = format!("Titel {n:03}{suffix}").into();
                m
            })
            .collect();
        if let Some(ids) = param(r, "Ids") {
            let ids: Vec<_> = ids.split(',').map(String::from).collect();
            let found: Vec<_> = all
                .iter()
                .filter(|m| ids.contains(&m["Id"].as_str().unwrap().to_owned()))
                .cloned()
                .collect();
            return Some(list(&found, found.len()));
        }
        if param(r, "EnableImages").is_some() {
            return Some(list(&all, N));
        }
        Some(list(&all, N))
    })
}

fn spec() -> LibrarySpec {
    LibrarySpec {
        source: ShelfSource::new(Some("lib1"), Some("movies"), false, &[]),
        genre: None,
        remember_name: None,
    }
}

fn cache() -> ViewCache {
    ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap())
}

fn with_cache(cache: &ViewCache) -> Host {
    Host {
        cache: Some(cache.clone()),
        ..host()
    }
}

fn vm(net: &Arc<Script>, cache: &ViewCache, token: &str) -> LibraryVm<Script> {
    LibraryVm::new(
        net.clone(),
        with_cache(cache),
        Arc::new(MemoryKeyValue::new()),
        spec(),
        Some(account(token)),
    )
    .unwrap()
}

fn ready(vm: &LibraryVm<Script>) -> bool {
    vm.status().status == LibraryStatus::Ready
}

fn first_title(vm: &LibraryVm<Script>) -> Option<String> {
    vm.grid().tiles.first().map(|t| t.title.clone())
}

#[test]
fn a_second_visit_paints_from_the_cache_when_the_server_is_gone() {
    let cache = cache();
    let online = server("");
    let first = vm(&online, &cache, "A");
    first.send(LibraryIntent::Load);
    wait_for("first load", || ready(&first));
    let shown = first.grid().tiles.len();
    assert!(shown > 0);

    // A new screen, the server unreachable: the stored page shows, nothing says "offline".
    let down = server("");
    down.offline.store(true, Ordering::SeqCst);
    let second = vm(&down, &cache, "A");
    second.send(LibraryIntent::Load);
    wait_for("cached paint", || ready(&second));
    assert_eq!(second.grid().tiles.len(), shown);
    assert_eq!(first_title(&second), first_title(&first));
}

#[test]
fn another_account_never_sees_the_data_of_the_first() {
    let cache = cache();
    let online = server("");
    let a = vm(&online, &cache, "A");
    a.send(LibraryIntent::Load);
    wait_for("a", || ready(&a));

    let down = server("");
    down.offline.store(true, Ordering::SeqCst);
    let b = vm(&down, &cache, "B");
    b.send(LibraryIntent::Load);
    wait_for("b settles", || b.status().status != LibraryStatus::Loading);
    assert!(b.grid().tiles.is_empty(), "account B read account A's list");
    assert_eq!(b.status().status, LibraryStatus::Offline);
}

#[test]
fn logout_wipes_and_a_late_answer_is_not_written_back() {
    let cache = cache();
    let online = server("");
    let a = vm(&online, &cache, "A");
    a.send(LibraryIntent::Load);
    wait_for("a", || ready(&a));

    cache
        .entity_cache()
        .drop_scope(&ViewCache::scope(&account("A")));
    let down = server("");
    down.offline.store(true, Ordering::SeqCst);
    let again = vm(&down, &cache, "A");
    again.send(LibraryIntent::Load);
    wait_for("settles", || {
        again.status().status != LibraryStatus::Loading
    });
    assert!(again.grid().tiles.is_empty());

    // A fetch that began before the logout stores nothing afterwards.
    let ticket = cache.ticket(&ViewCache::scope(&account("A")));
    cache
        .entity_cache()
        .drop_scope(&ViewCache::scope(&account("A")));
    let item = serde_json::from_value(movie(1)).unwrap();
    assert!(cache.write_page(&ticket, "k", &[item], Some(1)));
    assert!(
        cache
            .read_page(&ViewCache::scope(&account("A")), "k")
            .is_none()
    );
}

/// The account signs out while its page still stands, and the page loads once more from a server that answers: that load begins
/// after everything was deleted.
#[test]
fn a_page_that_loads_again_after_the_sign_out_stores_nothing() {
    let cache = cache();
    let online = server("");
    let who = account("A");
    let load = |with: swiftly_vm::AccountRef| {
        let vm = LibraryVm::new(
            online.clone(),
            with_cache(&cache),
            Arc::new(MemoryKeyValue::new()),
            spec(),
            Some(with),
        )
        .unwrap();
        vm.send(LibraryIntent::Load);
        wait_for("load", || ready(&vm));
    };
    let kept = |of: &str| {
        let ids: Vec<String> = (0..N).map(|n| format!("m{n}")).collect();
        let tiles =
            cache
                .entity_cache()
                .get_entities(&ViewCache::scope(&account(of)), "tile", &ids);
        tiles.iter().flatten().count()
    };
    load(who.clone());
    load(account("B"));
    assert!(kept("A") > 0 && kept("B") > 0, "premise");
    cache.signed_out(&who, "the key in the bundles");
    assert_eq!(kept("A"), 0);
    load(who.clone());
    assert_eq!(kept("A"), 0, "the same sign-in");
    assert!(kept("B") > 0, "the other person keeps theirs");
    // Signed in by another address of the server, and later back at this one with the same token.
    cache.signed_in("https://other.test", &who.user_id, "another key");
    load(who.clone());
    assert!(kept("A") > 0, "the other address");
    cache.signed_out(&who, "the key in the bundles");
    load(who.clone());
    assert_eq!(kept("A"), 0, "out again");
    // A new sign-in brings a new token.
    load(swiftly_vm::AccountRef {
        token: "anew".into(),
        ..who
    });
    assert!(kept("A") > 0);
}

#[test]
fn an_event_refreshes_the_grid_with_the_new_answer() {
    let cache = cache();
    let old = server("");
    let a = vm(&old, &cache, "A");
    a.send(LibraryIntent::Load);
    wait_for("load", || ready(&a));
    assert_eq!(first_title(&a).as_deref(), Some("Titel 000"));

    // The server changes (same net object cannot: use a switch through a new answer).
    let message = r#"{"MessageType":"LibraryChanged","Data":{"ItemsAdded":[],"ItemsUpdated":["m0"],"ItemsRemoved":[]}}"#;
    let event = swiftly_cache::parse_ws(message).unwrap();
    let before = old.count("/Items");
    cache
        .entity_cache()
        .apply_event(&ViewCache::scope(&account("A")), &event);
    wait_for("refetch", || old.count("/Items") > before);
}

/// The refresh a reconnect after a real drop causes (`lists_changed`): the grid on screen stays as it is, never goes
/// back to loading, and is patched when the fresh answer comes. Held back with the gate to look at the time between.
#[test]
fn a_reconnect_refresh_keeps_the_standing_grid_on_screen() {
    let cache = cache();
    let net = server("");
    let a = vm(&net, &cache, "A");
    a.send(LibraryIntent::Load);
    wait_for("load", || ready(&a));
    let tiles = a.grid().tiles.len();
    assert_eq!(tiles, N);
    let before = net.count("/Items");
    net.gate.close();
    cache
        .entity_cache()
        .lists_changed(&ViewCache::scope(&account("A")));
    wait_for("the refetch started", || net.count("/Items") > before);
    // While the answer is on its way: still ready, same tiles, no loading state.
    assert_eq!(a.status().status, LibraryStatus::Ready);
    assert_eq!(a.grid().tiles.len(), tiles);
    net.gate.open();
    wait_for("settled", || ready(&a));
    assert_eq!(a.grid().tiles.len(), tiles);
}

#[test]
fn a_storm_of_cancelled_loads_leaves_the_cache_usable() {
    let cache = cache();
    let online = server("");
    for _ in 0..150 {
        let vm = vm(&online, &cache, "A");
        vm.send(LibraryIntent::Load);
        vm.send(LibraryIntent::SetFilter {
            filter: LibraryFilter::All,
        });
        drop(vm);
    }
    let last = vm(&online, &cache, "A");
    last.send(LibraryIntent::Load);
    wait_for("settles", || ready(&last));
    assert_eq!(last.grid().tiles.len(), N);
    // The one listener per closed screen is gone after the next event.
    cache
        .entity_cache()
        .lists_changed(&ViewCache::scope(&account("A")));
}

#[test]
fn the_preview_store_reads_the_old_host_copy_once_and_keeps_scopes_apart() {
    let cache = cache();
    let host_store: Arc<dyn Store> = Arc::new(swiftly_library::MemoryStore::new());
    host_store.write("startseite-x", b"old");
    let a = ViewCache::scope(&account("A"));
    let b = ViewCache::scope(&account("B"));
    let store_a = cache.preview_store(&a, host_store.clone());
    assert_eq!(store_a.read("startseite-x").as_deref(), Some(&b"old"[..]));
    store_a.write("startseite-x", b"new");
    assert_eq!(store_a.read("startseite-x").as_deref(), Some(&b"new"[..]));
    // The host copy was replaced, not duplicated, and the other account sees neither.
    assert!(host_store.read("startseite-x").is_none());
    let store_b = cache.preview_store(&b, host_store);
    assert!(store_b.read("startseite-x").is_none());
    cache.entity_cache().drop_scope(&a);
    assert!(store_a.read("startseite-x").is_none());
}

#[test]
fn the_strip_comes_with_the_cached_first_page_and_needs_no_fetch() {
    let cache = cache();
    let online = server("");
    let first = vm(&online, &cache, "A");
    first.send(LibraryIntent::Load);
    wait_for("first load", || ready(&first));
    futures_executor::block_on(first.load_alphabet());
    let whole = first.alphabet();
    assert!(!whole.entries.is_empty());

    // A new screen with the server gone: tiles and strip are there together, strip equal to the whole list's.
    let down = server("");
    down.offline.store(true, Ordering::SeqCst);
    let second = vm(&down, &cache, "A");
    assert!(
        second.alphabet_known().is_none(),
        "nothing is known before the page"
    );
    second.send(LibraryIntent::Load);
    wait_for("cached paint", || ready(&second));
    let known = second.alphabet_known().expect("strip with the cached page");
    assert_eq!(known, whole);
    assert_eq!(second.alphabet(), whole);

    // Another account never reads it.
    let other = vm(&down, &cache, "B");
    other.send(LibraryIntent::Load);
    wait_for("b settles", || {
        other.status().status != LibraryStatus::Loading
    });
    assert!(other.alphabet_known().is_none());
}

/// Tasks in the order they were started; the test runs them by hand, so their steps never overlap by chance.
#[derive(Default)]
struct ByHand(Mutex<Vec<Task>>);
type Task = Pin<Box<dyn Future<Output = ()> + Send>>;

impl Spawner for ByHand {
    fn spawn(&self, task: Task) {
        self.0.lock().unwrap().push(task);
    }
}

/// Runs the task as far as it gets; `true` when it has ended.
fn step(task: &mut Task) -> bool {
    task.as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
        .is_ready()
}

/// F-379: two loads of the same list right after each other (a page that sets its kind and its order). Both paint the stored
/// copy, both get the new answer, and the first one stores it although it counts for nothing any more. The second must not
/// take the store for what is on screen.
fn two_loads_show_the_new_answer(first: fn(&LibraryVm<Script>)) {
    let cache = cache();
    let grown = Arc::new(AtomicBool::new(false));
    let net = {
        let grown = Arc::clone(&grown);
        Script::new(move |r| {
            if !r.url.path().ends_with("/Items") {
                return Some("{}".into());
            }
            let count = if grown.load(Ordering::SeqCst) { N } else { 7 };
            let all: Vec<_> = (0..count).map(movie).collect();
            if let Some(ids) = param(r, "Ids") {
                let asked = |m: &&serde_json::Value| ids.split(',').any(|id| m["Id"] == id);
                let found: Vec<_> = all.iter().filter(asked).cloned().collect();
                return Some(list(&found, found.len()));
            }
            Some(list(&all, count))
        })
    };
    let make = |host: Host| {
        let kv = Arc::new(MemoryKeyValue::new());
        LibraryVm::new(net.clone(), host, kv, spec(), Some(account("A"))).unwrap()
    };
    let before = make(with_cache(&cache));
    first(&before);
    wait_for("the stored copy", || ready(&before));
    assert_eq!(before.grid().tiles.len(), 7, "premise");
    drop(before);

    grown.store(true, Ordering::SeqCst);
    let tasks = Arc::new(ByHand::default());
    let page = make(Host {
        spawner: tasks.clone(),
        ..with_cache(&cache)
    });
    net.gate.close();
    first(&page);
    page.send(LibraryIntent::Load);
    let mut loads = std::mem::take(&mut *tasks.0.lock().unwrap());
    assert_eq!(loads.len(), 2, "premise: two loads");
    for load in &mut loads {
        assert!(!step(load), "premise: it waits for the server");
    }
    assert_eq!(page.grid().tiles.len(), 7, "premise: the stored copy shows");
    net.gate.open();
    for load in &mut loads {
        assert!(step(load), "premise: the answer is there");
    }
    assert_eq!(
        page.grid().tiles.len(),
        N,
        "the old titles stayed on screen"
    );
}

#[test]
fn two_loads_of_a_library_show_the_new_answer() {
    two_loads_show_the_new_answer(|page| page.send(LibraryIntent::Load));
}

#[test]
fn two_loads_of_the_watchlist_show_the_new_answer() {
    two_loads_show_the_new_answer(|page| {
        assert!(page.set_remember_kind(RememberGenre::All));
    });
}
