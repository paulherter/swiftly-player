//! u6a-5: after a letter jump the stretch skipped on the way arrives slim (no image tags), so its tiles have no
//! poster. The core fills the window the host shows (`LibraryIntent::Window`): within one request round every
//! visible tile has its picture. Same 20,000-title shape as u6a-1, but the slim whole list really carries no tags.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host, list, param, wait_for};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_vm::{LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm};

const TOTAL: usize = 20_000;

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
    // The slim whole list (`EnableImages=false`): id and names, no image tags.
    let bare: Vec<_> = all
        .iter()
        .map(|t| {
            let mut t = t.clone();
            t.as_object_mut().expect("object").remove("ImageTags");
            t
        })
        .collect();
    let slim = Arc::new(list(&bare, TOTAL));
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
            return Some((*slim).clone());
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

/// What the host shows after a jump to "Z" and a scroll back up: tiles in the skipped (slim) stretch.
const WINDOW: usize = 48;

/// Tiles without their poster: a title that arrived slim has no image tag, so its picture is a guess without `tag=`.
fn without_poster(vm: &LibraryVm<Script>, first: usize) -> usize {
    vm.grid().tiles[first..first + WINDOW]
        .iter()
        .filter(|t| !t.image.as_ref().is_some_and(|i| i.address.contains("tag=")))
        .count()
}

#[test]
fn the_window_after_a_jump_gets_its_posters_in_one_round() {
    let net = huge();
    let (vm, target) = open(&net);
    // The jump: the next load more is sized to the target (u6a-1).
    vm.send(LibraryIntent::LoadMore);
    wait_for("more", || ready(&vm) && vm.grid().tiles.len() > target);
    let first = target - 300; // the slim stretch ends 120 titles before the target
    assert!(
        without_poster(&vm, first) > 0,
        "precondition: the skipped stretch before the target arrives slim"
    );
    let asked = net.urls().len();
    vm.send(LibraryIntent::Window {
        first: first as u32,
        count: WINDOW as u32,
    });
    wait_for("posters", || without_poster(&vm, first) == 0);
    let requests = net.urls().len() - asked;
    assert!(
        requests <= 2,
        "filling {WINDOW} tiles took {requests} requests, one round is at most two (batches of ids)"
    );
}

/// The hosts only ask the core for the jump target (`jump_target`); the pictures around it come with that call.
#[test]
fn asking_for_the_jump_target_fills_the_pictures_around_it() {
    let net = huge();
    let (vm, target) = open(&net);
    vm.send(LibraryIntent::LoadMore);
    wait_for("more", || ready(&vm) && vm.grid().tiles.len() > target);
    let first = target - 170;
    assert!(without_poster(&vm, first) > 0, "precondition: slim stretch");
    let strip = vm.alphabet();
    assert_eq!(vm.jump_target("Z", &strip), Some(target));
    wait_for("posters", || without_poster(&vm, first) == 0);
}
