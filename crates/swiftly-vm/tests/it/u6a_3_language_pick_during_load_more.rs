//! u6a-3: the viewer scrolls down (the next page is asked for) and picks an audio language in the filter sheet before
//! that page arrived. Afterwards the list must still load its further pages.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::account;
use common::script::{Script, host, list, movie, param, wait_for};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_vm::{LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm};

const N: usize = 150;
/// Every third title has a German audio track.
const GERMAN: usize = 50;

fn ready(vm: &LibraryVm<Script>) -> bool {
    let s = vm.status();
    s.status == LibraryStatus::Ready && !s.loading_more
}

#[test]
fn a_language_picked_while_the_next_page_loads_does_not_end_paging() {
    // The request of the second page (it asks for title m60) hangs until `hold` is lifted, once.
    let hold = Arc::new(AtomicBool::new(true));
    let armed = Arc::new(AtomicBool::new(false));
    let hanging = Arc::new(AtomicBool::new(false));
    let passed = Arc::new(AtomicBool::new(false));
    let (h, a, e, p) = (hold.clone(), armed.clone(), hanging.clone(), passed.clone());
    let net = Script::new(move |r| {
        if r.url.path().ends_with("/Items/Filters") {
            return Some(serde_json::json!({ "Years": [2000, 2001] }).to_string());
        }
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        let all: Vec<_> = (0..N)
            .map(|n| {
                let mut m = movie(n);
                let language = if n % 3 == 0 { "deu" } else { "eng" };
                m["MediaSources"] = serde_json::json!([{"MediaStreams": [{"Type": "Audio", "Language": language}]}]);
                m
            })
            .collect();
        let second_page = param(r, "Ids").is_some_and(|ids| ids.split(',').any(|i| i == "m60"))
            || param(r, "StartIndex").as_deref() == Some("60");
        if second_page && a.swap(false, Ordering::SeqCst) {
            e.store(true, Ordering::SeqCst);
            while h.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            p.store(true, Ordering::SeqCst);
        }
        if let Some(ids) = param(r, "Ids") {
            let found: Vec<_> = all
                .iter()
                .filter(|m| ids.split(',').any(|i| m["Id"] == i))
                .cloned()
                .collect();
            return Some(list(&found, found.len()));
        }
        if param(r, "EnableImages").is_some() {
            return Some(list(&all, N));
        }
        let since: usize = param(r, "StartIndex")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let limit: usize = param(r, "Limit")
            .and_then(|v| v.parse().ok())
            .unwrap_or(100);
        let page: Vec<_> = all.into_iter().skip(since).take(limit).collect();
        Some(list(&page, N))
    });
    let spec = LibrarySpec {
        source: ShelfSource::new(Some("lib1"), Some("movies"), false, &[]),
        genre: None,
        remember_name: None,
    };
    let vm = LibraryVm::new(
        net.clone(),
        host(),
        Arc::new(MemoryKeyValue::new()),
        spec,
        Some(account("TOKEN-A")),
    )
    .unwrap();
    vm.send(LibraryIntent::Load);
    wait_for("ready", || ready(&vm));
    assert_eq!((vm.grid().tiles.len(), vm.grid().total), (60, N as i64));

    // The viewer scrolls to the end: the next page is asked for and stays on its way.
    armed.store(true, Ordering::SeqCst);
    vm.send(LibraryIntent::LoadMore);
    wait_for("the next page is on its way", || {
        hanging.load(Ordering::SeqCst)
    });
    // Filter sheet → German. The list reloads with the language.
    vm.send(LibraryIntent::SetLanguage {
        language: Some("deu".into()),
    });
    // The page asked for before comes in late.
    hold.store(false, Ordering::SeqCst);
    wait_for("the late page", || passed.load(Ordering::SeqCst));
    wait_for("the German list", || {
        vm.status().status == LibraryStatus::Ready && vm.grid().total == GERMAN as i64
    });
    let first = vm.grid().tiles.len();
    assert!(
        first < GERMAN && vm.status().more_available,
        "the first fill shows a part of the {GERMAN} German titles ({first}) and offers more"
    );

    // The viewer scrolls on: the rest must come.
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end && vm.grid().tiles.len() < GERMAN {
        vm.send(LibraryIntent::LoadMore);
        std::thread::sleep(Duration::from_millis(5));
    }
    let status = vm.status();
    assert_eq!(
        vm.grid().tiles.len(),
        GERMAN,
        "the list stays at {first} of {GERMAN} titles although more is offered (more_available = {}, loading_more = {})",
        status.more_available,
        status.loading_more
    );
}
