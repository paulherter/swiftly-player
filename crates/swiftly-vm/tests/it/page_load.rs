//! `PageLoad` is one state machine (settings plan 3.1): every transition sits in `reduce_page_load`, this table pins it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_vm::settings_tree::{PageLoad, PageLoadEvent as Ev, reduce_page_load as reduce};

fn empty() -> PageLoad {
    PageLoad::Empty {
        text: "none".to_owned(),
    }
}

fn arrived(empty_text: Option<&str>) -> Ev {
    Ev::ListsArrived {
        empty: empty_text.map(str::to_owned),
    }
}

#[test]
fn page_load_transitions_table() {
    use PageLoad::{Loading, Offline, Ready};
    let reload_missing = Ev::Reload {
        lists_missing: true,
    };
    let reload_have = Ev::Reload {
        lists_missing: false,
    };
    let table: Vec<(PageLoad, Ev, PageLoad)> = vec![
        // Ready -> Loading only when lists are missing.
        (Ready, reload_missing.clone(), Loading),
        (Ready, reload_have.clone(), Ready),
        // Loading -> Ready / Empty on the lists, -> Offline on a net error.
        (Loading, arrived(None), Ready),
        (Loading, arrived(Some("none")), empty()),
        (Loading, Ev::NetError, Offline),
        (Loading, reload_missing.clone(), Loading),
        // Offline keeps cached options; the next good list brings it back, a reload tries again.
        (Offline, arrived(None), Ready),
        (Offline, arrived(Some("none")), empty()),
        (Offline, Ev::NetError, Offline),
        (Offline, reload_missing.clone(), Loading),
        (Offline, reload_have.clone(), Offline),
        // A page that had content and loses the network goes Offline, never blocks.
        (Ready, Ev::NetError, Offline),
        (Ready, arrived(Some("none")), empty()),
        // Empty is a result: a net error does not hide the line, a reload starts over.
        (empty(), Ev::NetError, empty()),
        (empty(), reload_missing, Loading),
        (empty(), reload_have, empty()),
        (empty(), arrived(None), Ready),
    ];
    for (from, ev, to) in table {
        assert_eq!(reduce(from.clone(), ev.clone()), to, "{from:?} on {ev:?}");
    }
}
