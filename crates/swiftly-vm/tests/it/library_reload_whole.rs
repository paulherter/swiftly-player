//! F-598: a series far down a long library gets its first episode, so the server's count stays the same. The message that
//! the library changed has the whole list read again, but a stream of messages does that once a minute at most.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::script::{Script, host, list, movie, param, wait_for};
use common::{Manual, account};
use swiftly_cache::{CacheConfig, EntityCache, Invalidation};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_vm::{Host, LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm, ViewCache};

const TOTAL: usize = 1200;
const FAR: usize = 1007;

#[test]
fn a_series_far_down_appears_and_many_messages_read_the_list_once() {
    let filled = Arc::new(AtomicBool::new(false));
    let has_episode = Arc::clone(&filled);
    let net = Script::new(move |r| {
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        let number = |name| param(r, name).and_then(|v| v.parse::<usize>().ok());
        let since = number("StartIndex").unwrap_or(0);
        let page: Vec<_> = (since..TOTAL)
            .take(number("Limit").unwrap_or(100))
            .map(|n| {
                let mut m = movie(n);
                let empty = n == FAR && !has_episode.load(Ordering::SeqCst);
                m["Type"] = "Series".into();
                m["ChildCount"] = usize::from(!empty).into();
                m["RecursiveItemCount"] = usize::from(!empty).into();
                m
            })
            .collect();
        Some(list(&page, TOTAL))
    });
    let clock = Manual::at(1000.0);
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let host = Host {
        clock: clock.clone(),
        cache: Some(cache.clone()),
        ..host()
    };
    let spec = LibrarySpec {
        source: ShelfSource::new(Some("lib1"), Some("tvshows"), false, &[]),
        genre: None,
        // The library page opens on "recently added", in the server's own order.
        remember_name: Some("tvshows".into()),
    };
    let who = account("TOKEN-A");
    let store = Arc::new(MemoryKeyValue::new());
    let vm = LibraryVm::new(net.clone(), host, store, spec, Some(who.clone())).unwrap();
    let ready = || {
        let s = vm.status();
        s.status == LibraryStatus::Ready && !s.loading_more && !s.refreshing
    };
    vm.send(LibraryIntent::Load);
    wait_for("ready", ready);
    while vm.status().more_available {
        let tiles = vm.grid().tiles.len();
        vm.send(LibraryIntent::LoadMore);
        wait_for("the next page", || ready() && vm.grid().tiles.len() > tiles);
    }
    let far = format!("m{FAR}");
    let shown = || vm.grid().tiles.iter().any(|t| t.id == far);
    assert!(!shown() && vm.grid().tiles.len() == TOTAL - 1);

    // How often a reload read from `since` on.
    let pieces = |since: usize| {
        let of = |url: &str, part: String| url.split(['?', '&']).any(|p| p == part);
        net.urls()
            .iter()
            .filter(|u| of(u, format!("StartIndex={since}")) && of(u, "Limit=300".into()))
            .count()
    };
    let changed = || {
        let event = Invalidation::LibraryChanged {
            added: Vec::new(),
            updated: vec![far.clone()],
            removed: Vec::new(),
        };
        cache.apply_event(&who, &event);
    };
    let watched = Invalidation::UserDataChanged {
        item_ids: vec!["m0".into()],
    };
    cache.apply_event(&who, &watched);
    wait_for("the front", || pieces(0) == 1 && ready());
    assert_eq!(pieces(900), 0, "watched: only the front is read");

    filled.store(true, Ordering::SeqCst);
    clock.set(1010.0);
    changed();
    wait_for("the series far down", || shown() && ready());
    assert_eq!((pieces(0), pieces(900)), (2, 1));

    for _ in 0..30 {
        changed();
    }
    wait_for("the front once more", || pieces(0) == 3 && ready());
    assert_eq!(pieces(900), 1, "the whole list was read a moment ago");

    clock.set(1071.0);
    changed();
    wait_for("the whole list, a minute later", || {
        pieces(900) == 2 && ready()
    });
    assert_eq!(vm.grid().tiles.len(), TOTAL);
}
