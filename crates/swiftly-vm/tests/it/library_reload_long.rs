//! A library scrolled far down is read again after the server got a new title: the list stays as long as it was.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::account;
use common::script::{Script, host, list, movie, param, wait_for};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_vm::{LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm};

#[test]
fn a_new_title_keeps_a_long_library_as_long_as_it_was() {
    let grown = Arc::new(AtomicBool::new(false));
    let new = Arc::clone(&grown);
    let net = Script::new(move |r| {
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        let mut all: Vec<_> = (0..500).map(movie).collect();
        if new.load(Ordering::SeqCst) {
            all.insert(0, movie(9000));
        }
        let number = |name| param(r, name).and_then(|v| v.parse::<usize>().ok());
        let (since, limit) = (
            number("StartIndex").unwrap_or(0),
            number("Limit").unwrap_or(100),
        );
        let page: Vec<_> = all.iter().skip(since).take(limit).cloned().collect();
        Some(list(&page, all.len()))
    });
    let spec = LibrarySpec {
        source: ShelfSource::new(Some("lib1"), Some("movies"), false, &[]),
        genre: None,
        // The library page opens on "recently added", in the server's own order.
        remember_name: Some("movies".into()),
    };
    let store = Arc::new(MemoryKeyValue::new());
    let vm = LibraryVm::new(net, host(), store, spec, Some(account("TOKEN-A"))).unwrap();
    let ready = || {
        let s = vm.status();
        s.status == LibraryStatus::Ready && !s.loading_more && !s.refreshing
    };
    vm.send(LibraryIntent::Load);
    wait_for("ready", ready);
    for tiles in [120, 180, 240, 300, 360, 420] {
        vm.send(LibraryIntent::LoadMore);
        wait_for("the next page", || {
            ready() && vm.grid().tiles.len() == tiles
        });
    }
    grown.store(true, Ordering::SeqCst);
    vm.send(LibraryIntent::Load);
    wait_for("the new title", || ready() && vm.grid().total == 501);
    let ids: Vec<String> = vm.grid().tiles.iter().map(|t| t.id.clone()).collect();
    let want: Vec<String> = std::iter::once(9000)
        .chain(0..419)
        .map(|n| format!("m{n}"))
        .collect();
    assert_eq!(ids, want);
}
