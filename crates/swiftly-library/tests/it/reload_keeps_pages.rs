//! A list that is read again while it stands open keeps what somebody scrolled to: nothing falls back to the first
//! page, no title is skipped, and a next page asked for meanwhile still comes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_library::library_state::{FillStep, LibraryCommand, LibraryState, PAGES_SIZE, Page};
use swiftly_library::shelf::TitleFilter;
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_model::Item;

/// A server whose list can get a new title in front.
struct Server(Vec<Item>);

impl Server {
    fn new(size: usize) -> Self {
        Self((0..size).map(title).collect())
    }

    fn answer(&self, command: &LibraryCommand) -> (u64, Option<Page>) {
        let LibraryCommand::FetchPage {
            run, since, count, ..
        } = command
        else {
            panic!("a page is asked for: {command:?}");
        };
        let items: Vec<Item> = self.0.iter().skip(*since).take(*count).cloned().collect();
        let page = Page {
            delivered: items.len(),
            items,
            total: self.0.len() as i64,
        };
        (*run, Some(page))
    }
}

fn title(n: usize) -> Item {
    Item::new(format!("t{n}"), format!("Title {n}"), None)
}

fn one() -> ShelfSource {
    ShelfSource::new(Some("l1"), Some("movies"), false, &[])
}

fn several() -> ShelfSource {
    ShelfSource::new(None, None, false, &["a", "b"])
}

fn load(s: &mut LibraryState, server: &Server) {
    let next = s.begin_load(0, false, Some(&one())).command;
    settle(s, server, next);
}

/// Answers every page the reload asks for, as the driver does.
fn settle(s: &mut LibraryState, server: &Server, mut next: Option<LibraryCommand>) {
    while let Some(command) = next {
        let (run, page) = server.answer(&command);
        next = s.page_loaded(run, &one(), page, false);
    }
}

fn more(s: &mut LibraryState, server: &Server) {
    let command = s.begin_load_more(0, &one(), PAGES_SIZE).expect("more");
    let (run, page) = server.answer(&command);
    s.more_page_arrived(run, page, false);
}

fn opened(server: &Server, pages: usize) -> LibraryState {
    let mut s = LibraryState::new(None, &MemoryKeyValue::new());
    load(&mut s, server);
    for _ in 1..pages {
        more(&mut s, server);
    }
    s
}

fn ids(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.id.as_str()).collect()
}

#[test]
fn a_new_title_does_not_cut_a_long_list_to_three_hundred() {
    let mut server = Server::new(700);
    let mut s = opened(&server, 10);
    assert_eq!(s.items.len(), 600);
    server.0.insert(0, title(9000));
    load(&mut s, &server);
    assert_eq!(ids(&s.items), ids(&server.0[..600]));
    // Scrolling on reaches every title, none is skipped.
    while s.still_more_present() {
        more(&mut s, &server);
    }
    assert_eq!(ids(&s.items), ids(&server.0));
}

#[test]
fn a_piece_that_fails_leaves_the_list_as_it_was() {
    let mut server = Server::new(700);
    let mut s = opened(&server, 10);
    server.0.insert(0, title(9000));
    let first = s.begin_load(0, false, Some(&one())).command.unwrap();
    let (run, page) = server.answer(&first);
    let second = s.page_loaded(run, &one(), page, false);
    assert!(second.is_some(), "the rest is asked for");
    assert!(s.page_loaded(run, &one(), None, false).is_none());
    assert_eq!((s.items.len(), s.disrupted, s.running), (600, false, false));
    more(&mut s, &server);
    assert_eq!(s.items.len(), 659, "one title moved over the edge");
}

#[test]
fn a_page_that_came_in_during_the_reload_stays_when_the_total_changed() {
    let mut server = Server::new(200);
    let mut s = opened(&server, 1);
    let reload = s.begin_load(0, false, Some(&one())).command;
    more(&mut s, &server);
    assert_eq!(s.items.len(), 120);
    server.0.insert(0, title(9000));
    settle(&mut s, &server, reload);
    assert_eq!(ids(&s.items), ids(&server.0[..120]));
}

#[test]
fn a_page_on_its_way_survives_the_reload() {
    let server = Server::new(200);
    let mut s = opened(&server, 1);
    let page = s.begin_load_more(0, &one(), PAGES_SIZE).unwrap();
    load(&mut s, &server);
    let (run, answer) = server.answer(&page);
    s.more_page_arrived(run, answer, false);
    assert_eq!(ids(&s.items), ids(&server.0[..120]));
    more(&mut s, &server);
    assert_eq!(s.items.len(), 180);
}

#[test]
fn a_page_from_before_a_new_title_does_not_hide_one() {
    let mut server = Server::new(200);
    let mut s = opened(&server, 1);
    let page = s.begin_load_more(0, &one(), PAGES_SIZE).unwrap();
    let (run, old) = server.answer(&page);
    server.0.insert(0, title(9000));
    load(&mut s, &server);
    s.more_page_arrived(run, old, false);
    while s.still_more_present() {
        more(&mut s, &server);
    }
    assert_eq!(ids(&s.items), ids(&server.0));
}

#[test]
fn a_page_that_never_comes_frees_the_list() {
    let server = Server::new(200);
    let mut s = opened(&server, 1);
    s.begin_load_more(0, &one(), PAGES_SIZE).unwrap();
    s.more_lost();
    assert!(s.load_more_failed);
    load(&mut s, &server);
    more(&mut s, &server);
    assert_eq!(s.items.len(), 120);
}

/// Several libraries at once: every title of `server` is allowed.
fn opened_sifted(server: &Server) -> LibraryState {
    let mut s = LibraryState::new(None, &MemoryKeyValue::new());
    let run = s.begin_load(0, false, Some(&several())).run;
    let first = sift(&mut s, server, run);
    fill(&mut s, server, first);
    assert_eq!(s.items.len(), 60);
    s
}

fn sift(s: &mut LibraryState, server: &Server, run: u64) -> LibraryCommand {
    let filter = TitleFilter::from_identifiers(&server.0);
    s.title_filter_loaded(run, &several(), Some(filter), false)
        .expect("the first page")
}

fn fill(s: &mut LibraryState, server: &Server, mut command: LibraryCommand) {
    loop {
        let (run, page) = server.answer(&command);
        match s.fill_page(run, page, false) {
            FillStep::Fetch(next) => command = next,
            FillStep::Done => return,
        }
    }
}

#[test]
fn scrolling_during_a_sifted_reload_does_not_replace_the_list_by_its_second_page() {
    let server = Server::new(200);
    let mut s = opened_sifted(&server);
    let run = s.begin_load(0, false, Some(&several())).run;
    // The end of the list is on screen before the title filter is back.
    let page = s.begin_load_more(0, &several(), PAGES_SIZE);
    let first = sift(&mut s, &server, run);
    if let Some(page) = page {
        let (run, answer) = server.answer(&page);
        s.fill_page(run, answer, false);
    }
    fill(&mut s, &server, first);
    assert_eq!(ids(&s.items), ids(&server.0[..120]));
}

#[test]
fn a_sifted_page_on_its_way_comes_with_the_reload() {
    let server = Server::new(200);
    let mut s = opened_sifted(&server);
    let page = s.begin_load_more(0, &several(), PAGES_SIZE).unwrap();
    let run = s.begin_load(0, false, Some(&several())).run;
    let first = sift(&mut s, &server, run);
    let (old, answer) = server.answer(&page);
    s.fill_page(old, answer, false);
    fill(&mut s, &server, first);
    assert_eq!(ids(&s.items), ids(&server.0[..120]));
    assert!(s.begin_load_more(0, &several(), PAGES_SIZE).is_some());
}

#[test]
fn scrolling_while_the_sifted_reload_fills_is_not_forgotten() {
    let server = Server::new(200);
    let mut s = opened_sifted(&server);
    let run = s.begin_load(0, false, Some(&several())).run;
    let first = sift(&mut s, &server, run);
    assert!(s.begin_load_more(0, &several(), PAGES_SIZE).is_none());
    fill(&mut s, &server, first);
    assert_eq!(ids(&s.items), ids(&server.0[..120]));
}
