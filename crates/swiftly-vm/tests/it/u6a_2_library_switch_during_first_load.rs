//! u6a-2: the title menu of the desktop page (Linux, Windows). The page opens on "All" and the viewer picks one
//! library while that first load is still on its way. The late answer of "All" must not end up in the chosen library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::account;
use common::script::{Script, host, list, movie, param, wait_for};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_vm::{LibrarySpec, LibraryStatus, LibraryVm};

fn ready(vm: &LibraryVm<Script>) -> bool {
    let s = vm.status();
    s.status == LibraryStatus::Ready && !s.loading_more
}

fn shown(vm: &LibraryVm<Script>) -> (Vec<String>, i64) {
    let grid = vm.grid();
    (
        grid.tiles.iter().map(|t| t.id.clone()).collect(),
        grid.total,
    )
}

#[test]
fn a_library_picked_during_the_first_load_keeps_its_own_titles() {
    // The first request for library l1 (the id list "All" waits for) hangs until `hold` is lifted.
    let hold = Arc::new(AtomicBool::new(true));
    let armed = Arc::new(AtomicBool::new(true));
    let hanging = Arc::new(AtomicBool::new(false));
    let passed = Arc::new(AtomicBool::new(false));
    let (h, a, e, p) = (hold.clone(), armed.clone(), hanging.clone(), passed.clone());
    let net = Script::new(move |r| {
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        let film = |id: &str, n: usize| {
            let mut m = movie(n);
            m["Id"] = id.into();
            m["ProviderIds"] = serde_json::json!({"Tmdb": n.to_string()});
            m
        };
        let first = [film("a0", 0), film("a1", 1), film("a2", 2)];
        let second = [film("b2", 2), film("b3", 3)];
        let everything: Vec<_> = first.iter().chain(&second).cloned().collect();
        match param(r, "ParentId").as_deref() {
            Some("l1") => {
                if a.swap(false, Ordering::SeqCst) {
                    e.store(true, Ordering::SeqCst);
                    while h.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    p.store(true, Ordering::SeqCst);
                }
                return Some(list(&first, 3));
            }
            Some("l2") => return Some(list(&second, 2)),
            _ => {}
        }
        if let Some(ids) = param(r, "Ids") {
            let found: Vec<_> = everything
                .iter()
                .filter(|m| ids.split(',').any(|i| m["Id"] == i))
                .cloned()
                .collect();
            return Some(list(&found, found.len()));
        }
        Some(list(&everything, everything.len()))
    });
    let spec = LibrarySpec {
        source: ShelfSource::new(None, Some("movies"), false, &[]),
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
    let library = |id: &str| swiftly_model::Item {
        id: id.into(),
        name: id.into(),
        collection_type: Some("movies".into()),
        ..swiftly_model::Item::default()
    };
    // The page opens: "All" starts loading and hangs on the ids of l1.
    vm.follow_offering(swiftly_playback::section_offering::SectionOffering::new(
        "movies",
        vec![library("l1"), library("l2")],
        0,
        0,
    ));
    wait_for("the load of All is on its way", || {
        hanging.load(Ordering::SeqCst)
    });
    // The viewer picks the second library; its two titles arrive at once.
    let menu = vm.list().expect("the title menu");
    let key = menu
        .entries
        .iter()
        .find(|e| e.key.contains("l2"))
        .unwrap_or_else(|| panic!("{menu:#?}"))
        .key
        .clone();
    assert!(vm.select(&key));
    wait_for("the chosen library", || ready(&vm) && vm.grid().total == 2);
    let chosen = (vec!["b2".to_owned(), "b3".to_owned()], 2);
    assert_eq!(shown(&vm), chosen);

    // Now the answer of "All" comes in. Watch the grid for a while: it must stay the chosen library's.
    hold.store(false, Ordering::SeqCst);
    wait_for("the late answer", || passed.load(Ordering::SeqCst));
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end && shown(&vm) == chosen {
        std::thread::sleep(Duration::from_millis(2));
    }
    wait_for("settled", || ready(&vm));
    assert_eq!(
        shown(&vm),
        chosen,
        "the late answer of \"All\" changed the grid of the chosen library"
    );
}
