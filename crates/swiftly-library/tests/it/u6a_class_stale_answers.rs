//! Class guard for u6a-2 and u6a-3 (stale page answers applied): any interleaving of a new order or filter, a load
//! more and the answers of the fetches, in any order, ends with the grid showing the last request, and paging not stuck.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use proptest::prelude::*;
use swiftly_library::library_filter::{LibraryFilter, Sorting};
use swiftly_library::library_state::{LibraryCommand, LibraryState, PAGES_SIZE, Page};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_model::Item;

const TOTAL: usize = 200;

#[derive(Debug, Clone)]
enum Op {
    /// Pick another order (a new load run).
    Sort(u8),
    /// Pick another status filter (a new load run).
    Filter(u8),
    /// The viewer scrolls to the end.
    More,
    /// The server answers the n-th outstanding fetch (mod their number).
    Answer(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u8..4).prop_map(Op::Sort),
        (0u8..3).prop_map(Op::Filter),
        Just(Op::More),
        (0usize..8).prop_map(Op::Answer),
    ]
}

/// What the server answers for a list at an offset: every title carries the list it came from.
fn page(tag: &str, since: usize, count: usize) -> Page {
    let items: Vec<Item> = (since..TOTAL.min(since + count))
        .map(|n| Item::new(format!("{tag}:{n}"), format!("{tag}:{n}"), None))
        .collect();
    Page {
        delivered: items.len(),
        items,
        total: TOTAL as i64,
    }
}

struct Ask {
    more: bool,
    command: LibraryCommand,
    tag: String,
}

fn deliver(state: &mut LibraryState, ask: Ask, source: &ShelfSource) {
    let LibraryCommand::FetchPage {
        run, since, count, ..
    } = ask.command
    else {
        return;
    };
    let answer = Some(page(&ask.tag, since, count));
    if ask.more {
        state.more_page_arrived(run, answer, false);
    } else {
        state.page_loaded(run, source, answer, false);
    }
}

proptest! {
    #[test]
    fn the_grid_ends_with_the_last_request(ops in proptest::collection::vec(op(), 1..40)) {
        let source = ShelfSource::new(Some("l1"), Some("movies"), false, &[]);
        let store = MemoryKeyValue::new();
        let mut state = LibraryState::new(None, &store);
        let tag = |s: Sorting, f: LibraryFilter| format!("{s:?}/{f:?}");
        let mut asked: Vec<Ask> = Vec::new();
        let start = state.begin_load(0, false, Some(&source));
        asked.push(Ask { more: false, command: start.command.unwrap(), tag: tag(state.sorting, state.filter) });
        for op in ops {
            match op {
                Op::Sort(n) => {
                    state.set_sorting([Sorting::Name, Sorting::Latest, Sorting::Rating, Sorting::Erscheinung][usize::from(n)], &store);
                    let start = state.begin_load(0, false, Some(&source));
                    asked.push(Ask { more: false, command: start.command.unwrap(), tag: tag(state.sorting, state.filter) });
                }
                Op::Filter(n) => {
                    state.set_filter([LibraryFilter::All, LibraryFilter::Unwatched, LibraryFilter::Begun][usize::from(n)], &store);
                    let start = state.begin_load(0, false, Some(&source));
                    asked.push(Ask { more: false, command: start.command.unwrap(), tag: tag(state.sorting, state.filter) });
                }
                Op::More => {
                    if let Some(command) = state.begin_load_more(0, &source, PAGES_SIZE) {
                        asked.push(Ask { more: true, command, tag: tag(state.sorting, state.filter) });
                    }
                }
                Op::Answer(n) if !asked.is_empty() => {
                    let ask = asked.remove(n % asked.len());
                    deliver(&mut state, ask, &source);
                }
                Op::Answer(_) => {}
            }
        }
        while !asked.is_empty() {
            let ask = asked.remove(0);
            deliver(&mut state, ask, &source);
        }
        // Everything is answered: the grid belongs to the last request, and paging is not stuck.
        let last = tag(state.sorting, state.filter);
        for item in &state.items {
            prop_assert!(item.id.starts_with(&format!("{last}:")), "{} is not from {last}", item.id);
        }
        if state.still_more_present() {
            prop_assert!(state.begin_load_more(0, &source, PAGES_SIZE).is_some(), "paging is locked");
        }
    }
}
