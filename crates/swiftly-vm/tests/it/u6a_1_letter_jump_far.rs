//! u6a-1: a letter far down a big library. The hosts jump by asking "load more" until the letter's first title is
//! loaded; the Apple page allows itself 20 rounds, the desktop goes on until it is there. The library has the shape of
//! the fixture server's `huge` mode (`xtask/src/fixture_modes.rs`: sort names whose first letter climbs A..Z), 20,000
//! titles.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host, list, param, wait_for};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_vm::{LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm};

const TOTAL: usize = 20_000;
/// The rounds `LibraryModel.jumpTarget` allows itself (`Sources/Shared/LibraryModel.swift`, `for _ in 0..<20`).
const HOST_ROUNDS: usize = 20;

fn letter(n: usize) -> char {
    (b'A' + (n * 26 / TOTAL).min(25) as u8) as char
}

fn title(n: usize) -> serde_json::Value {
    let name = format!("{}{n:05}", letter(n));
    serde_json::json!({"Id": format!("m{n}"), "Name": name, "SortName": name, "Type": "Movie",
        "ProductionYear": 1950 + n % 75, "ImageTags": {"Primary": format!("p{n}")}})
}

fn huge() -> Arc<Script> {
    let all: Arc<Vec<serde_json::Value>> = Arc::new((0..TOTAL).map(title).collect());
    let whole = Arc::new(list(&all, TOTAL));
    Script::new(move |r| {
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        if let Some(ids) = param(r, "Ids") {
            let found: Vec<_> = ids
                .split(',')
                .filter_map(|id| id.strip_prefix('m')?.parse::<usize>().ok())
                .filter_map(|n| all.get(n).cloned())
                .collect();
            return Some(list(&found, found.len()));
        }
        if param(r, "EnableImages").is_some() {
            return Some((*whole).clone());
        }
        let since: usize = param(r, "StartIndex")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let limit: usize = param(r, "Limit")
            .and_then(|v| v.parse().ok())
            .unwrap_or(100);
        let page: Vec<_> = all.iter().skip(since).take(limit).cloned().collect();
        Some(list(&page, TOTAL))
    })
}

fn ready(vm: &LibraryVm<Script>) -> bool {
    let s = vm.status();
    s.status == LibraryStatus::Ready && !s.loading_more
}

/// The page on "By name" with its letter strip; returns where "Z" starts in the whole list.
fn open(net: &Arc<Script>) -> (LibraryVm<Script>, usize) {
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
    futures_executor::block_on(vm.load_alphabet());
    let strip = vm.alphabet();
    let target = vm.jump_target("Z", &strip).expect("Z is on the strip");
    assert_eq!(letter(target), 'Z');
    assert_eq!(letter(target - 1), 'Y');
    (vm, target)
}

/// One round of a host's jump loop: "the title is not loaded yet, load more". False when nothing came.
fn one_more(vm: &LibraryVm<Script>) -> bool {
    let before = vm.grid().tiles.len();
    if !vm.status().more_available {
        return false;
    }
    vm.send(LibraryIntent::LoadMore);
    wait_for("more", || ready(vm) && vm.grid().tiles.len() > before);
    true
}

/// iPhone, iPad, Mac: tap "Z" on the strip. The page asks 20 times at most, then scrolls to the last loaded title.
#[test]
fn a_tap_on_z_reaches_the_first_z_title_within_the_rounds_the_apple_page_allows() {
    let net = huge();
    let (vm, target) = open(&net);
    for _ in 0..HOST_ROUNDS {
        if target < vm.grid().tiles.len() || !one_more(&vm) {
            break;
        }
    }
    let grid = vm.grid();
    let last = grid
        .tiles
        .last()
        .map(|t| t.title.clone())
        .unwrap_or_default();
    assert!(
        target < grid.tiles.len(),
        "Z starts at title {target}, but after {HOST_ROUNDS} load-mores only {} titles are loaded: the list scrolls \
         to \"{last}\" instead",
        grid.tiles.len()
    );
}

/// Linux, Windows: the jump goes on until the title is there. It must take a few requests, not hundreds.
#[test]
fn a_jump_to_z_costs_a_few_requests_not_hundreds() {
    let net = huge();
    let (vm, target) = open(&net);
    let asked_before = net.urls().len();
    let mut rounds = 0;
    while target >= vm.grid().tiles.len() && rounds < 1000 && one_more(&vm) {
        rounds += 1;
    }
    let requests = net.urls().len() - asked_before;
    assert!(
        target < vm.grid().tiles.len(),
        "Z at {target} was never reached"
    );
    assert!(
        rounds <= HOST_ROUNDS && requests <= 40,
        "the jump to Z (title {target} of {TOTAL}) took {rounds} load-more rounds and {requests} requests"
    );
}
