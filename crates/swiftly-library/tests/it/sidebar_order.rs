//! The sidebar order rule: edge cases around `sidebar_libraries` and `sidebar_order_moved`.

use swiftly_library::library_scope::{SidebarLibrary, sidebar_libraries, sidebar_order_moved};
use swiftly_model::Item;

fn view(id: &str, kind: &str) -> Item {
    Item {
        id: id.into(),
        name: format!("Name {id}"),
        collection_type: Some(kind.into()),
        ..Item::default()
    }
}

fn s(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|i| (*i).to_owned()).collect()
}

fn ids(v: &[SidebarLibrary]) -> Vec<&str> {
    v.iter().map(|l| l.id.as_str()).collect()
}

#[test]
fn no_stored_order_keeps_the_server_order() {
    let v = vec![
        view("a", "movies"),
        view("b", "tvshows"),
        view("c", "movies"),
    ];
    assert_eq!(ids(&sidebar_libraries(&v, &[], &[])), ["a", "b", "c"]);
}

#[test]
fn a_new_library_lands_at_the_end() {
    let v = vec![
        view("a", "movies"),
        view("b", "movies"),
        view("new", "tvshows"),
    ];
    let got = sidebar_libraries(&v, &s(&["b", "a"]), &[]);
    assert_eq!(ids(&got), ["b", "a", "new"]);
}

#[test]
fn a_partial_order_puts_only_the_listed_ones_first() {
    let v = vec![
        view("a", "movies"),
        view("b", "movies"),
        view("c", "movies"),
    ];
    assert_eq!(
        ids(&sidebar_libraries(&v, &s(&["c"]), &[])),
        ["c", "a", "b"]
    );
}

#[test]
fn no_libraries_gives_an_empty_sidebar_and_no_move() {
    assert!(sidebar_libraries(&[], &s(&["a"]), &[]).is_empty());
    assert!(sidebar_order_moved(&[], 0, 1).is_empty());
}

#[test]
fn moving_a_row_onto_itself_changes_nothing() {
    let v = vec![
        view("a", "movies"),
        view("b", "movies"),
        view("c", "movies"),
    ];
    let cur = sidebar_libraries(&v, &[], &[]);
    assert_eq!(sidebar_order_moved(&cur, 1, 1), ["a", "b", "c"]);
}

#[test]
fn moving_up_and_down_shifts_the_neighbours() {
    let v = vec![
        view("a", "movies"),
        view("b", "movies"),
        view("c", "movies"),
    ];
    let cur = sidebar_libraries(&v, &[], &[]);
    assert_eq!(sidebar_order_moved(&cur, 2, 0), ["c", "a", "b"]);
    assert_eq!(sidebar_order_moved(&cur, 0, 2), ["b", "c", "a"]);
}

#[test]
fn an_out_of_range_source_changes_nothing() {
    let v = vec![view("a", "movies"), view("b", "movies")];
    let cur = sidebar_libraries(&v, &[], &[]);
    assert_eq!(sidebar_order_moved(&cur, 5, 0), ["a", "b"]);
}

#[test]
fn a_hidden_library_keeps_its_place_when_others_move() {
    let v = vec![
        view("a", "movies"),
        view("h", "movies"),
        view("b", "movies"),
        view("c", "movies"),
    ];
    let cur = sidebar_libraries(&v, &[], &s(&["h"]));
    // shown: a b c; move c to the top.
    let moved = sidebar_order_moved(&cur, 2, 0);
    assert_eq!(moved, ["c", "a", "h", "b"]);
    // Stored and read back, the same rows come out in that order.
    assert_eq!(
        ids(&sidebar_libraries(&v, &moved, &s(&["h"]))),
        ["c", "a", "h", "b"]
    );
}
