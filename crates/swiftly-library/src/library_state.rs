//! The pure state of a library page (Swift `Sources/Shared/LibraryModel.swift`, class
//! `LibraryModel`): load, load more, filtered load and fill, each with a run token.
//!
//! The Swift `async` functions are split at their `await`s. The driver does the fetch a returned
//! [`LibraryCommand`] asks for and feeds the answer to the matching `*_loaded` / `fill_page`
//! method. Only the latest run writes: an answer of an overtaken run changes nothing. Nothing
//! here does I/O; the letter strip (`loadAlphabet`, `jumpTarget`) is not ported (see NOTES.md).

use swiftly_model::Item;

use crate::library_filter::{LibraryFilter, Sorting, SortingExt};
use crate::list_rules::ListRules;
use crate::narrowing::{ListFilter, Narrowing};
use crate::shelf::{ShelfSource, TitleFilter};
use crate::store::KeyValue;

/// Large enough that the first swipe does not reach the end, small enough that the first page
/// appears quickly (`AppModel.pagesSize`, `AppModel.swift:2082`).
pub const PAGES_SIZE: usize = 60;

/// The most entries one request of a reload asks for.
const PIECE: usize = 300;

/// The most further pages one load or load more brings along by itself (`goes_on`); the next one goes on from there.
const GO_ON_MAX: usize = 40;

/// The least time between two whole reads of a long list because the server's library changed, in seconds.
pub const WHOLE_PAUSE: f64 = 60.0;

/// The most titles one load more may ask for when a letter jump needs far more than a page.
pub const JUMP_MAX: usize = 50_000;

/// How many titles the next load more asks for: a page, or (a letter jump wants `want` titles loaded and `loaded` are)
/// as many as reach the jump's target plus one page, in one request. The one place that sizes a jump, for every shell.
pub fn jump_page_count(want: usize, loaded: usize) -> usize {
    if want > loaded {
        (want - loaded + PAGES_SIZE).min(JUMP_MAX)
    } else {
        PAGES_SIZE
    }
}

/// One answered page: its titles and the server total (`(title:, total:)`).
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// The titles of the page.
    pub items: Vec<Item>,
    /// The server's total.
    pub total: i64,
    /// How many entries the server delivered for it, with the hidden ones (series without episodes). The next page
    /// starts behind these (F-598).
    pub delivered: usize,
}

/// A fetch the driver has to do.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryCommand {
    /// `model.items(from:sorting:filter:since:count:)`; answer with the matching `*_loaded`.
    FetchPage {
        /// The run this belongs to.
        run: u64,
        /// The order to ask for.
        sorting: Sorting,
        /// The direction the user picked (`None`: the order's own).
        descending: Option<bool>,
        /// The filter (status and narrowing) to ask for.
        filter: ListFilter,
        /// Offset.
        since: usize,
        /// How many.
        count: usize,
    },
    /// `model.titleFilter(source, filter:)`; answer with [`LibraryState::title_filter_loaded`].
    FetchTitleFilter {
        /// The run this belongs to.
        run: u64,
        /// The filter (status and narrowing) to ask for.
        filter: ListFilter,
    },
}

/// The result of [`LibraryState::begin_load`].
#[derive(Debug, Clone, PartialEq)]
pub struct LoadStart {
    /// The run token to pass back.
    pub run: u64,
    /// What to fetch, `None` if the load ended at once (no source).
    pub command: Option<LibraryCommand>,
}

/// What a fill step wants next.
#[derive(Debug, Clone, PartialEq)]
pub enum FillStep {
    /// Fetch this page and call [`LibraryState::fill_page`] again.
    Fetch(LibraryCommand),
    /// The fill is over and its result is applied (or discarded as stale).
    Done,
}

#[derive(Debug, Clone)]
enum Purpose {
    /// `filteredLoad`: the run and what the result is stored for.
    Load { of: String },
    /// `loadMore` with a filter: the `loadedFor` seen when it began.
    More { before: Option<String> },
}

/// `fill(...)` (:296-317): fetch pages until something remains.
#[derive(Debug, Clone)]
struct Fill {
    run: u64,
    purpose: Purpose,
    filter: TitleFilter,
    new: Vec<Item>,
    offset: usize,
    raw: i64,
    count: usize,
}

/// A library with filter, sorting and paging (`LibraryModel`).
#[derive(Debug, Clone)]
pub struct LibraryState {
    /// The titles shown.
    pub items: Vec<Item>,
    /// The server's total.
    pub total: i64,
    /// A first page is on its way and nothing is shown.
    pub loads: bool,
    /// A load run started and has not finished, whether or not titles are shown. Differs from `loads`
    /// on a quiet refresh: the old titles stay while the new page is on its way.
    pub running: bool,
    /// The server did not answer, as opposed to "nothing here".
    pub disrupted: bool,
    /// Loading more failed; the view shows a tappable row.
    pub load_more_failed: bool,
    /// The sort order. Use [`LibraryState::set_sorting`] so it is remembered.
    pub sorting: Sorting,
    /// The direction the user picked for this library (`Some(true)`: descending); `None` is the
    /// direction the order has by itself. Use [`LibraryState::set_descending`] so it is remembered.
    pub descending: Option<bool>,
    /// The filter. Use [`LibraryState::set_filter`] so it is remembered.
    pub filter: LibraryFilter,
    /// Years and language the list is narrowed to. Use [`LibraryState::set_narrowing`].
    pub narrowing: Narrowing,
    remember_name: Option<String>,
    loads_post: bool,
    for_account: u64,
    run: u64,
    filter_ref: Option<TitleFilter>,
    raw_offset: usize,
    raw_total: i64,
    /// How many entries the server delivered to a plain (non-filtering) list, before duplicates were
    /// dropped. The next `StartIndex` is this, not the number of tiles shown: a page whose entries were
    /// all known already must still move on (Plex repeats entries across pages).
    plain_raw: usize,
    loaded_for: Option<String>,
    /// The list was sifted by a rule that no longer holds: the next answer replaces it, even with the same total.
    replace: bool,
    /// The server's library changed and the list was not read to its end since (`whole_read_due`).
    owed: bool,
    /// The running load reads the list as far as it is shown, whatever its first piece says. Stays set when the load is
    /// overtaken, so the next one does it.
    whole: bool,
    /// When the last such read of a list longer than one piece began.
    whole_since: Option<f64>,
    fill: Option<Fill>,
    more: Option<Option<String>>,
    /// The run a plain load more was asked in; only an answer of that run counts (see `more_page_arrived`).
    more_run: u64,
    /// The server offset the next page in flight starts at (plain grid).
    more_since: usize,
    /// The list was replaced while that page was on its way: it only fits when it counts the same total.
    more_replaced: bool,
    /// How many entries the running load asked for last, and what its earlier pieces brought: a long list is read
    /// again in several pieces and only replaced once all are there.
    asked: usize,
    pieces: Vec<Item>,
    /// How many entries the server delivered for `pieces`.
    pieces_raw: usize,
    /// What the running load or load more brought so far (see `goes_on`): titles shown, entries delivered, and how many
    /// pages it went on by itself. `arrived`: a page was just taken over and `goes_on` has not looked at it yet.
    gained: usize,
    read: usize,
    went_on: usize,
    arrived: bool,
    /// The end of the list was on screen while a sifted list is read again: the load brings the next page along.
    fill_further: bool,
}

fn len64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

impl LibraryState {
    /// The order of a library page nobody has chosen an order for yet: "Recently added".
    /// A list without a remember name (collections, genre shelves) keeps "By name".
    pub const DEFAULT_PAGE_SORTING: Sorting = Sorting::Latest;
    /// The order a collection page starts on: premiere year ascending, so a saga or a series of films reads in order
    /// (nothing is remembered; `LibraryView(collection:)`).
    pub const COLLECTION_PAGE_SORTING: Sorting = Sorting::Erscheinung;

    /// `init(rememberName:)` (:55-61): reads the remembered order and filter; without a name
    /// nothing is remembered. A remembered place (a library page) starts on
    /// [`Self::DEFAULT_PAGE_SORTING`] until the viewer picked another order.
    pub fn new(remember_name: Option<&str>, store: &dyn KeyValue) -> Self {
        let mut s = Self {
            items: Vec::new(),
            total: 0,
            loads: true,
            running: false,
            disrupted: false,
            load_more_failed: false,
            sorting: if remember_name.is_some() {
                Self::DEFAULT_PAGE_SORTING
            } else {
                Sorting::Name
            },
            descending: None,
            filter: LibraryFilter::All,
            narrowing: Narrowing::default(),
            remember_name: remember_name.map(String::from),
            loads_post: false,
            for_account: 0,
            run: 0,
            filter_ref: None,
            raw_offset: 0,
            raw_total: 0,
            plain_raw: 0,
            loaded_for: None,
            replace: false,
            owed: false,
            whole: false,
            whole_since: None,
            fill: None,
            more: None,
            more_run: 0,
            more_since: 0,
            more_replaced: false,
            asked: 0,
            pieces: Vec::new(),
            pieces_raw: 0,
            gained: 0,
            read: 0,
            went_on: 0,
            arrived: false,
            fill_further: false,
        };
        if let Some(name) = remember_name {
            if let Some(v) = store
                .get(&format!("sortierung.{name}"))
                .and_then(|r| Sorting::from_raw(&r))
            {
                s.sorting = v;
            }
            s.descending = match store.get(&format!("richtung.{name}")).as_deref() {
                Some("ab") => Some(true),
                Some("auf") => Some(false),
                _ => None,
            };
            // An older Android build kept the whole filter in one text (`alle|j2010-2019|sdeu`):
            // the status first, then years and language. Read here once for every OS; the
            // separate keys, where a newer build wrote them, win.
            let stored = store.get(&format!("filter.{name}"));
            let (status_raw, old_narrowing) =
                match stored.as_deref().and_then(|r| r.split_once('|')) {
                    Some((status, rest)) => (
                        Some(status.to_string()),
                        Narrowing::from_id(&format!("|{rest}")),
                    ),
                    None => (stored.clone(), Narrowing::default()),
                };
            if let Some(v) = status_raw.and_then(|r| LibraryFilter::from_raw(&r)) {
                s.filter = v;
            }
            let own = Narrowing::read(name, store);
            s.narrowing = Narrowing {
                years: own.years.or(old_narrowing.years),
                language: own.language.or(old_narrowing.language),
            };
        }
        s
    }

    /// Sets the order and remembers it per place (`didSet { secure() }`, :64-72).
    pub fn set_sorting(&mut self, sorting: Sorting, store: &dyn KeyValue) {
        // Another order starts in its own direction.
        if sorting != self.sorting {
            self.descending = None;
        }
        self.sorting = sorting;
        self.secure(store);
    }

    /// Sets the direction (`None`: the order's own) and remembers it per place.
    pub fn set_descending(&mut self, descending: Option<bool>, store: &dyn KeyValue) {
        self.descending = descending;
        self.secure(store);
    }

    /// The `SortOrder` a fetch of this list asks the server for.
    pub fn bearing(&self, source: &ShelfSource) -> &'static str {
        source.bearing_in(self.sorting, self.descending)
    }

    /// Sets the filter and remembers it per place.
    pub fn set_filter(&mut self, filter: LibraryFilter, store: &dyn KeyValue) {
        self.filter = filter;
        self.secure(store);
    }

    /// Sets the years and language and remembers them per place.
    pub fn set_narrowing(&mut self, narrowing: Narrowing, store: &dyn KeyValue) {
        self.narrowing = narrowing;
        self.secure(store);
    }

    fn secure(&self, store: &dyn KeyValue) {
        if let Some(name) = &self.remember_name {
            Self::remember(self.sorting, name, store);
            Self::remember_direction(self.descending, name, store);
            store.set(&format!("filter.{name}"), self.filter.raw_value());
            self.narrowing.write(name, store);
        }
    }

    /// The status filter and the narrowing as one value, what a fetch is asked for.
    pub fn list_filter(&self) -> ListFilter {
        ListFilter::new(self.filter, self.narrowing.clone())
    }

    /// Whether the pages are sifted on this side: several libraries, or a language the server
    /// cannot filter by.
    pub fn sifts(&self, source: &ShelfSource) -> bool {
        source.is_filtering() || self.narrowing.language.is_some()
    }

    /// Stores the order of a place without a page in memory (`remember(_:for:)`, :77-79).
    pub fn remember(sorting: Sorting, remember_name: &str, store: &dyn KeyValue) {
        store.set(&format!("sortierung.{remember_name}"), sorting.raw_value());
    }

    /// Stores the direction of a place (`""` is the order's own).
    pub fn remember_direction(descending: Option<bool>, remember_name: &str, store: &dyn KeyValue) {
        let raw = match descending {
            Some(true) => "ab",
            Some(false) => "auf",
            None => "",
        };
        store.set(&format!("richtung.{remember_name}"), raw);
    }

    /// If either changes, reload (`identifier`, :82).
    pub fn identifier(&self) -> String {
        format!(
            "{}{}|{}{}",
            self.sorting.raw_value(),
            match self.descending {
                Some(true) => "-ab",
                Some(false) => "-auf",
                None => "",
            },
            self.filter.raw_value(),
            self.narrowing.id()
        )
    }

    /// Do the contents still belong to the signed-in account? (`outdated`, :35).
    pub fn outdated(&self, account_switch: u64) -> bool {
        self.for_account != account_switch
    }

    /// Drops a running fill and a running plain load more. A load more that held the guard never answers
    /// then (its page is ignored), so it frees it. A plain one counts too: a language picked while it ran turns
    /// the list into a sifted one, and the late page is then routed to a fill that does not exist.
    fn drop_fill(&mut self) {
        self.fill = None;
        if self.more.take().is_some() {
            self.loads_post = false;
        }
    }

    /// Whether there is more beyond what is already shown (:151-154).
    pub fn still_more_present(&self) -> bool {
        if self.filter_ref.is_none() {
            ListRules::still_more_present(len64(self.plain_raw.max(self.items.len())), self.total)
        } else {
            ListRules::still_more_present(len64(self.raw_offset), self.raw_total)
        }
    }

    /// Whether this tile triggers loading more: any of the last three rows (:165).
    pub fn solves_load_more_out(&self, id: &str, columns: i64) -> bool {
        ListRules::post_load_section(id, &self.items, columns)
    }

    /// What `items` was loaded for: source, sort, filter, account (:170 and :195-200).
    fn key_of(&self, source: &ShelfSource) -> String {
        format!(
            "{}|{}|{}",
            source.key(),
            self.identifier(),
            self.for_account
        )
    }

    fn page_command(&self, run: u64, since: usize, count: usize) -> LibraryCommand {
        LibraryCommand::FetchPage {
            run,
            sorting: self.sorting,
            descending: self.descending,
            filter: self.list_filter(),
            since,
            count,
        }
    }

    /// The task that fetched a next page is gone without an answer: paging is free again.
    pub fn more_lost(&mut self) {
        if self.more.is_some() {
            self.drop_fill();
            self.load_more_failed = true;
        }
    }

    /// How many of the server's entries the plain grid has asked through.
    fn shown_raw(&self) -> usize {
        self.plain_raw.max(self.items.len())
    }

    /// What the shown titles were sifted by has changed ("Leere Serien ausblenden"): the next answer replaces the list as far
    /// as it is shown; until then it stands.
    pub fn replace_at_next_load(&mut self) {
        self.replace = true;
    }

    /// Titles were added, changed or removed on the server, perhaps far behind the first piece of the list.
    pub fn library_changed(&mut self) {
        self.owed = true;
    }

    /// A change of the library still waits for a whole read.
    pub fn owes_whole_read(&self) -> bool {
        self.owed
    }

    /// Call before `begin_load`: decides whether that load reads the whole list because the library changed. A list that
    /// one answer covers anyway always does, a longer one at most every [`WHOLE_PAUSE`] seconds. Returns the seconds until
    /// a whole read is due when this load has to do without.
    pub fn whole_read_due(&mut self, source: &ShelfSource, now: f64) -> Option<f64> {
        if !self.owed {
            return None;
        }
        let long = self.stands_for(source) && !self.sifts(source) && self.shown_raw() > PIECE;
        if long {
            // A clock that was set back must not hold the list for longer than the pause.
            let left = self
                .whole_since
                .map_or(0.0, |since| (since + WHOLE_PAUSE - now).min(WHOLE_PAUSE));
            if left > 0.0 && !self.whole {
                return Some(left);
            }
            self.whole_since = Some(now);
        }
        self.owed = false;
        self.whole = true;
        None
    }

    /// The pieces of a whole read are coming in: the same load once more would only begin again at the first.
    pub fn reads_pieces(&self, source: &ShelfSource) -> bool {
        self.running && self.pieces_raw > 0 && self.stands_for(source)
    }

    /// What is shown was loaded for this source, order and filter.
    pub fn stands_for(&self, source: &ShelfSource) -> bool {
        self.loaded_for.as_deref() == Some(self.key_of(source).as_str())
    }

    /// The load failed: what it should have found is still to be read.
    fn whole_read_failed(&mut self) {
        self.owed |= std::mem::take(&mut self.whole);
    }

    /// Starts a load (`load(_:from:)`, :174-231). `views_empty` is `model.views.isEmpty`.
    pub fn begin_load(
        &mut self,
        account_switch: u64,
        views_empty: bool,
        source: Option<&ShelfSource>,
    ) -> LoadStart {
        self.run += 1;
        let run = self.run;
        self.pieces.clear();
        self.pieces_raw = 0;
        self.arrived = false;
        self.fill_further = false;
        // Empty right after an account switch, so placeholders show until the new account fades in.
        if self.outdated(account_switch) {
            self.items.clear();
            self.total = 0;
            self.filter_ref = None;
            self.loaded_for = None;
        }
        self.loads = self.items.is_empty();
        self.running = true;
        self.disrupted = false;
        self.load_more_failed = false;
        self.for_account = account_switch;
        // The same list read again keeps a next page that is on its way; for any other list that page is foreign.
        let same = source
            .is_some_and(|source| self.loaded_for.as_deref() == Some(self.key_of(source).as_str()));
        let waits = same && self.more.as_ref() == Some(&self.loaded_for);
        if !waits || self.fill.is_some() {
            self.drop_fill();
            self.fill_further = waits;
        }
        let Some(source) = source else {
            // A server without a library of this type, or one that did not answer at all: tell
            // them apart by whether any libraries are known.
            self.disrupted = views_empty;
            self.loads = false;
            self.running = false;
            return LoadStart { run, command: None };
        };
        if self.sifts(source) {
            return LoadStart {
                run,
                command: Some(LibraryCommand::FetchTitleFilter {
                    run,
                    filter: self.list_filter(),
                }),
            };
        }
        self.filter_ref = None;
        // When refreshing, fetch as many as are already shown (300 at a time, see `page_loaded`).
        let reach = if same {
            PIECE.min(PAGES_SIZE.max(self.shown_raw()))
        } else {
            PAGES_SIZE
        };
        self.asked = reach;
        LoadStart {
            run,
            command: Some(self.page_command(run, 0, reach)),
        }
    }

    /// The first page arrived (the end of `load`, :206-230). `None` is a failed fetch;
    /// `cancelled` says it failed because the task was cancelled, which is not an outage.
    /// The returned command, if any, fetches the next piece of a long list for this same method.
    pub fn page_loaded(
        &mut self,
        run: u64,
        source: &ShelfSource,
        answer: Option<Page>,
        cancelled: bool,
    ) -> Option<LibraryCommand> {
        if run != self.run {
            return None;
        }
        self.arrived = false;
        if let Some(page) = answer {
            let of = self.key_of(source);
            let same = self.loaded_for.as_deref() == Some(of.as_str());
            let full = page.delivered >= self.asked;
            let raw = std::mem::take(&mut self.pieces_raw) + page.delivered;
            let mut fresh = std::mem::take(&mut self.pieces);
            fresh.extend(page.items);
            let stands = same && page.total == self.total && !self.replace;
            if stands && raw >= self.shown_raw() {
                // The answer reaches as far as the list was read: it is the list.
                self.items = ListRules::without_double(&fresh);
                self.plain_raw = raw;
            } else if stands
                && !self.whole
                && raw == fresh.len()
                && self.shown_raw() == self.items.len()
            {
                self.items = ListRules::refresh(&fresh, &self.items, self.total, page.total);
            } else if stands
                && !self.whole
                && let Some(items) = self.with_front(&fresh)
            {
                // Entries are hidden, but the answer shows the titles the list starts with: only those are renewed.
                // What changed further down comes with the next whole read (`whole_read_due`).
                // Reading a long list to its end for every change on the server would take one request per `PIECE`.
                self.items = items;
            } else {
                // Another total moved every title behind the change, so nothing old can stay; and where entries are
                // hidden, the places in the answer and in the list do not match. The list is replaced once the answer
                // reaches as far as it is shown; until then it stands as it is.
                let shown = self
                    .shown_raw()
                    .min(usize::try_from(page.total).unwrap_or(0));
                // A server that delivers less than was asked must not cut the list of a whole read short.
                let goes_on = full || (self.whole && page.delivered > 0);
                if same && goes_on && raw < shown {
                    let since = raw;
                    self.asked = PIECE.min(shown - since);
                    self.pieces = fresh;
                    self.pieces_raw = raw;
                    return Some(self.page_command(run, since, self.asked));
                }
                self.items = ListRules::without_double(&fresh);
                self.more_replaced = true;
                self.replace = false;
                self.plain_raw = raw;
            }
            self.whole = false;
            self.loaded_for = Some(of);
            self.total = page.total;
            self.looks_anew();
        } else {
            self.whole_read_failed();
            if !cancelled {
                // If something is already shown it stays.
                self.disrupted = self.items.is_empty();
            }
        }
        // A next page that is still on its way for an empty list may bring its first titles.
        self.loads = self.items.is_empty() && self.more.is_some();
        self.running = false;
        None
    }

    /// The list with `fresh` in place of its first titles, if those are the same titles in the same order.
    fn with_front(&self, fresh: &[Item]) -> Option<Vec<Item>> {
        let mut items = ListRules::without_double(fresh);
        let (front, rest) = self.items.split_at_checked(items.len())?;
        if !front.iter().zip(&items).all(|(old, new)| old.id == new.id) {
            return None;
        }
        items.extend_from_slice(rest);
        Some(items)
    }

    /// The count to show beside the list: the server's, which includes hidden entries, until a plain list is read to its
    /// end; then what is really there.
    pub fn shown_total(&self, source: &ShelfSource) -> i64 {
        if self.sifts(source) || self.still_more_present() {
            self.total
        } else {
            len64(self.items.len())
        }
    }

    /// Counts for `goes_on` from the list as it stands. A next page on its way counts for itself.
    fn looks_anew(&mut self) {
        if self.more.is_none() {
            self.gained = self.items.len();
            self.read = self.plain_raw;
            self.went_on = 0;
            self.arrived = true;
        }
    }

    /// **The next page without anyone asking for it** (F-598): after a page of a plain list was taken over, when hidden or
    /// repeated entries left too little of it to show. No new tile then appears that could ask, and an empty list has none
    /// at all. One page after the other until enough is there or the server has no more, at most `GO_ON_MAX` for one load
    /// or load more once a title is there: an empty list with more to come would say "empty" and never ask again. It ends
    /// all the same, every page moves on and an empty one is the last. Pass the result to [`LibraryState::more_page_arrived`] and ask again. (A sifted list does the same in
    /// [`LibraryState::fill_page`].)
    pub fn goes_on(&mut self, account_switch: u64, source: &ShelfSource) -> Option<LibraryCommand> {
        if !std::mem::take(&mut self.arrived)
            || self.sifts(source)
            || self.loaded_for.as_deref() != Some(self.key_of(source).as_str())
            || self.gained >= (PAGES_SIZE / 2).min(self.read)
            || (self.went_on >= GO_ON_MAX && !self.items.is_empty())
        {
            return None;
        }
        let (gained, read, went_on) = (self.gained, self.read, self.went_on + 1);
        // A long hidden stretch is crossed in larger steps.
        let count = if went_on <= 2 { PAGES_SIZE } else { PIECE };
        let command = self.begin_load_more(account_switch, source, count)?;
        (self.gained, self.read, self.went_on) = (gained, read, went_on);
        self.loads = self.items.is_empty();
        Some(command)
    }

    /// The title filter for "All" arrived (`filteredLoad`, :244-266). Returns the first fetch of
    /// the fill, or `None` if the load ended.
    pub fn title_filter_loaded(
        &mut self,
        run: u64,
        source: &ShelfSource,
        fetched: Option<TitleFilter>,
        cancelled: bool,
    ) -> Option<LibraryCommand> {
        if run != self.run {
            return None;
        }
        let Some(new_filter) = fetched else {
            self.whole_read_failed();
            if !cancelled {
                self.disrupted = self.items.is_empty();
            }
            self.loads = false;
            self.running = false;
            return None;
        };
        let of = self.key_of(source);
        let first = PAGES_SIZE.max(if self.loaded_for.as_deref() == Some(of.as_str()) {
            self.raw_offset
        } else {
            0
        });
        self.fill_further |= self.more.is_some() && self.more.as_ref() == Some(&self.loaded_for);
        self.drop_fill();
        self.fill = Some(Fill {
            run,
            purpose: Purpose::Load { of },
            filter: new_filter,
            new: Vec::new(),
            offset: 0,
            raw: 0,
            count: first,
        });
        Some(self.page_command(run, 0, first))
    }

    /// Starts loading more (`loadMore`, :234-290). `None` if nothing is to be fetched (outdated,
    /// nothing more, or a load is running). Locks `loads_post` before the first fetch so two
    /// tiles of the loading area cannot both get through. Pass the result of the fetch to
    /// [`LibraryState::more_page_loaded`], or to [`LibraryState::fill_page`] for a filtering
    /// source (the returned command is then a fill step).
    pub fn begin_load_more(
        &mut self,
        account_switch: u64,
        source: &ShelfSource,
        count: usize,
    ) -> Option<LibraryCommand> {
        if self.outdated(account_switch) {
            return None;
        }
        if !self.still_more_present() || self.loads_post || self.loads {
            return None;
        }
        if self.fill.is_some() || (self.running && self.sifts(source)) {
            // A sifted list is being read again: its pages and a next one cannot be told apart, so that load goes on
            // by one page.
            self.fill_further = self.loaded_for.as_deref() == Some(self.key_of(source).as_str());
            return None;
        }
        self.loads_post = true;
        // The list the page is asked for: right after a new order was picked that is not yet the one shown.
        let before = Some(self.key_of(source));
        self.load_more_failed = false;
        self.more = Some(before.clone());
        self.more_run = self.run;
        if self.sifts(source)
            && let Some(filter) = self.filter_ref.clone()
        {
            let run = self.run;
            self.fill = Some(Fill {
                run,
                purpose: Purpose::More { before },
                filter,
                new: Vec::new(),
                offset: self.raw_offset,
                raw: 0,
                count,
            });
            return Some(self.page_command(run, self.raw_offset, count));
        }
        self.plain_raw = self.shown_raw();
        self.more_since = self.plain_raw;
        (self.gained, self.read, self.went_on) = (0, 0, 0);
        self.more_replaced = false;
        Some(self.page_command(self.run, self.plain_raw, count))
    }

    /// The page of a plain load more arrived, with the run it was asked in. A page of an older run (a new order or
    /// filter started meanwhile) is dropped, even when a newer load more is waiting for its own answer.
    pub fn more_page_arrived(&mut self, run: u64, page: Option<Page>, cancelled: bool) {
        if self.more.is_some() && run == self.more_run {
            self.more_page_loaded(page, cancelled);
        }
    }

    /// The page of a plain (non-filtering) load more arrived (:276-290).
    pub fn more_page_loaded(&mut self, page: Option<Page>, cancelled: bool) {
        let Some(before) = self.more.take() else {
            return;
        };
        self.loads_post = false;
        self.arrived = false;
        // Only a list without a title is still loading here (`goes_on`); a load that runs beside it says so itself.
        self.loads = self.running && self.items.is_empty();
        let Some(page) = page else {
            if !cancelled {
                self.load_more_failed = true;
                self.disrupted |= self.items.is_empty() && !self.running;
            }
            return;
        };
        // If it was re-sorted or filtered meanwhile, the page belongs to a different list.
        // After a reload the list may end or start somewhere else: the page would leave a gap.
        let shifted = self.more_replaced && page.total != self.total;
        if self.loaded_for != before || self.more_since != self.plain_raw || shifted {
            if self.loaded_for == before && !self.running {
                self.looks_anew();
            }
            return;
        }
        let had = self.items.len();
        self.items = ListRules::append(&page.items, &self.items);
        self.loads &= self.items.is_empty();
        self.gained += self.items.len() - had;
        self.read += page.delivered;
        self.arrived = true;
        self.total = page.total;
        // The server's own offset moves by what it delivered; an empty page ends the list instead of
        // asking for the same page again for ever.
        self.plain_raw = if page.delivered == 0 {
            usize::try_from(page.total.max(0)).unwrap_or(usize::MAX)
        } else {
            self.plain_raw + page.delivered
        };
    }

    /// A page of a running fill arrived (`fill`, :296-317); `None` is a failed fetch. A page of
    /// an overtaken run is ignored. The result of a finished fill is applied here
    /// (`filteredLoad` :258-266 or `loadMore` :258-270).
    pub fn fill_page(&mut self, run: u64, page: Option<Page>, cancelled: bool) -> FillStep {
        // A page of an overtaken run must not take the running fill away.
        if self.fill.as_ref().is_none_or(|f| f.run != run) {
            return FillStep::Done;
        }
        let Some(mut fill) = self.fill.take() else {
            return FillStep::Done;
        };
        match page {
            None => self.fill_finished(fill, None, cancelled),
            Some(page) => {
                fill.new.extend(fill.filter.sift(&page.items));
                fill.offset += page.delivered;
                fill.raw = page.total;
                fill.count = PAGES_SIZE;
                let open = page.delivered > 0 && len64(fill.offset) < fill.raw;
                let enough = fill.new.len() >= PAGES_SIZE / 2;
                let further = enough && std::mem::take(&mut self.fill_further);
                let go_on = open && (!enough || further);
                if go_on {
                    let cmd = self.page_command(run, fill.offset, fill.count);
                    self.fill = Some(fill);
                    FillStep::Fetch(cmd)
                } else {
                    self.fill_finished(fill, Some(()), cancelled)
                }
            }
        }
    }

    fn fill_finished(&mut self, fill: Fill, ok: Option<()>, cancelled: bool) -> FillStep {
        match fill.purpose {
            Purpose::Load { of } => {
                if fill.run == self.run {
                    if ok.is_none() {
                        self.whole_read_failed();
                        if !cancelled {
                            self.disrupted = self.items.is_empty();
                        }
                    } else {
                        self.whole = false;
                        self.total = fill.filter.total;
                        self.filter_ref = Some(fill.filter);
                        self.items = fill.new;
                        self.raw_offset = fill.offset;
                        self.raw_total = fill.raw;
                        self.loaded_for = Some(of);
                    }
                    self.loads = false;
                    self.running = false;
                }
            }
            Purpose::More { before } => {
                self.more = None;
                self.loads_post = false;
                if self.loaded_for == before {
                    if ok.is_none() {
                        if !cancelled {
                            self.load_more_failed = true;
                        }
                    } else {
                        self.filter_ref = Some(fill.filter);
                        self.items = ListRules::append(&fill.new, &self.items);
                        self.raw_offset = fill.offset;
                        self.raw_total = fill.raw;
                    }
                }
            }
        }
        FillStep::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryKeyValue;

    fn t(id: &str) -> Item {
        Item::new(id, id, None)
    }
    fn many(from: usize, n: usize) -> Vec<Item> {
        (from..from + n).map(|i| t(&format!("i{i}"))).collect()
    }
    fn page(from: usize, n: usize, total: i64) -> Option<Page> {
        Some(Page {
            items: many(from, n),
            total,
            delivered: n,
        })
    }
    fn lib() -> ShelfSource {
        ShelfSource::new(Some("l1"), Some("movies"), false, &[])
    }
    fn state() -> LibraryState {
        LibraryState::new(None, &MemoryKeyValue::new())
    }
    fn fetch(c: &Option<LibraryCommand>) -> (u64, usize, usize) {
        match c {
            Some(LibraryCommand::FetchPage {
                run, since, count, ..
            }) => (*run, *since, *count),
            other => panic!("not a page fetch: {other:?}"),
        }
    }
    /// Loads the first page and `more` further pages.
    fn loaded(s: &mut LibraryState, total: i64, pages: usize) {
        let st = s.begin_load(0, false, Some(&lib()));
        let (run, _, count) = fetch(&st.command);
        s.page_loaded(
            run,
            &lib(),
            page(0, count.min(usize::try_from(total).unwrap_or(0)), total),
            false,
        );
        for _ in 1..pages {
            let cmd = s.begin_load_more(0, &lib(), PAGES_SIZE);
            let (_, since, count) = fetch(&cmd);
            s.more_page_loaded(
                page(
                    since,
                    count.min(usize::try_from(total).unwrap_or(0) - since),
                    total,
                ),
                false,
            );
        }
    }

    #[test]
    fn first_load_then_refresh_keeps_further_pages() {
        let mut s = state();
        loaded(&mut s, 2000, 3);
        assert_eq!(s.items.len(), 180);
        // Back from a detail page: as many as shown are fetched (up to 300), the list does not shrink.
        let st = s.begin_load(0, false, Some(&lib()));
        assert_eq!(fetch(&st.command), (st.run, 0, 180));
        assert!(!s.loads, "something is shown");
        s.page_loaded(st.run, &lib(), page(0, 180, 2000), false);
        assert_eq!(s.items.len(), 180);
        // Above 300 the reach stops at 300.
        loaded(&mut s, 2000, 6);
        let st = s.begin_load(0, false, Some(&lib()));
        assert_eq!(fetch(&st.command).2, 300);
    }

    #[test]
    fn total_change_replaces() {
        let mut s = state();
        loaded(&mut s, 120, 2);
        let st = s.begin_load(0, false, Some(&lib()));
        let mut p = page(0, 60, 121);
        if let Some(p) = p.as_mut() {
            p.items[0] = t("neu");
        }
        s.page_loaded(st.run, &lib(), p, false);
        assert_eq!(s.items.len(), 60);
        assert_eq!(s.items[0].id, "neu");
    }

    #[test]
    fn overtaken_run_does_not_write() {
        let mut s = state();
        let old = s.begin_load(0, false, Some(&lib()));
        let new = s.begin_load(0, false, Some(&lib()));
        s.page_loaded(old.run, &lib(), page(0, 60, 100), false);
        assert!(s.items.is_empty() && s.loads, "the old answer is dropped");
        s.page_loaded(new.run, &lib(), page(100, 60, 200), false);
        assert_eq!(s.items[0].id, "i100");
        assert!(!s.loads);
    }

    #[test]
    fn account_switch_empties_at_once_and_blocks_load_more() {
        let mut s = state();
        loaded(&mut s, 200, 1);
        assert!(
            s.begin_load_more(1, &lib(), PAGES_SIZE).is_none(),
            "nothing appended after a switch"
        );
        assert!(s.outdated(1));
        let st = s.begin_load(1, false, Some(&lib()));
        assert!(s.items.is_empty() && s.loads && s.total == 0);
        s.page_loaded(st.run, &lib(), page(500, 60, 100), false);
        assert_eq!(s.items.len(), 60);
        assert!(!s.outdated(1));
    }

    #[test]
    fn failed_first_page_is_disrupted_only_if_empty_and_not_cancelled() {
        let mut s = state();
        let st = s.begin_load(0, false, Some(&lib()));
        s.page_loaded(st.run, &lib(), None, true);
        assert!(!s.disrupted && !s.loads, "cancelled is not an outage");
        let st = s.begin_load(0, false, Some(&lib()));
        s.page_loaded(st.run, &lib(), None, false);
        assert!(s.disrupted);
        loaded(&mut s, 100, 1);
        let st = s.begin_load(0, false, Some(&lib()));
        s.page_loaded(st.run, &lib(), None, false);
        assert!(!s.disrupted, "what is shown stays");
    }

    #[test]
    fn no_source_is_disrupted_only_without_known_libraries() {
        let mut s = state();
        let st = s.begin_load(0, true, None);
        assert!(st.command.is_none() && s.disrupted && !s.loads);
        let st = s.begin_load(0, false, None);
        assert!(st.command.is_none() && !s.disrupted);
    }

    #[test]
    fn load_more_is_locked_and_appends_only_new() {
        let mut s = state();
        loaded(&mut s, 150, 1);
        let first = s.begin_load_more(0, &lib(), PAGES_SIZE);
        assert_eq!(fetch(&first).1, 60);
        assert!(
            s.begin_load_more(0, &lib(), PAGES_SIZE).is_none(),
            "second tile gets nothing through"
        );
        // The server added a title in between: the page overlaps the shown list.
        s.more_page_loaded(page(59, 60, 151), false);
        assert_eq!(s.items.len(), 119);
        assert_eq!(s.total, 151);
        assert!(
            s.begin_load_more(0, &lib(), PAGES_SIZE).is_some(),
            "the lock is released"
        );
    }

    /// F8 (dossier 16): a page whose entries were all shown already (Plex repeats entries) must
    /// still move the next `StartIndex` on, and an empty page ends the list.
    #[test]
    fn plain_paging_uses_the_server_offset() {
        let mut s = state();
        loaded(&mut s, 100, 1);
        let first = s.begin_load_more(0, &lib(), PAGES_SIZE);
        assert_eq!(fetch(&first).1, 60);
        // Three ids already shown, nothing new: the tiles stay 60, the server offset moves to 63.
        s.more_page_loaded(page(0, 3, 100), false);
        assert_eq!(s.items.len(), 60);
        let next = s.begin_load_more(0, &lib(), PAGES_SIZE);
        assert_eq!(fetch(&next).1, 63);
        // A page that delivers nothing at all stops the list.
        s.more_page_loaded(page(0, 0, 100), false);
        assert!(!s.still_more_present());
        assert!(s.begin_load_more(0, &lib(), PAGES_SIZE).is_none());
    }

    /// What a server of `total` titles answers, of which the entries `hidden` names are not shown.
    fn sifted(
        command: &LibraryCommand,
        total: usize,
        hidden: &dyn Fn(usize) -> bool,
    ) -> Option<Page> {
        let (_, since, count) = fetch(&Some(command.clone()));
        let end = total.min(since + count);
        Some(Page {
            items: (since..end)
                .filter(|n| !hidden(*n))
                .map(|n| t(&format!("i{n}")))
                .collect(),
            total: total as i64,
            delivered: end.saturating_sub(since),
        })
    }
    /// Answers every page the list goes on to by itself, as the driver does; returns how many.
    fn go_on(s: &mut LibraryState, total: usize, hidden: &dyn Fn(usize) -> bool) -> usize {
        let mut pages = 0;
        while let Some(next) = s.goes_on(0, &lib()) {
            pages += 1;
            assert!(
                s.items.is_empty() == s.loads,
                "an empty list says loading, not empty"
            );
            s.more_page_loaded(sifted(&next, total, hidden), false);
        }
        pages
    }
    fn load_sifted(s: &mut LibraryState, total: usize, hidden: &dyn Fn(usize) -> bool) -> usize {
        let start = s.begin_load(0, false, Some(&lib()));
        let mut next = start.command;
        while let Some(command) = next {
            let page = sifted(&command, total, hidden);
            next = s.page_loaded(start.run, &lib(), page, false);
        }
        go_on(s, total, hidden)
    }
    fn more_sifted(s: &mut LibraryState, total: usize, hidden: &dyn Fn(usize) -> bool) -> usize {
        let command = s.begin_load_more(0, &lib(), PAGES_SIZE).expect("more");
        s.more_page_loaded(sifted(&command, total, hidden), false);
        go_on(s, total, hidden)
    }
    fn shown(s: &LibraryState) -> Vec<String> {
        s.items.iter().map(|i| i.id.clone()).collect()
    }
    fn expected(total: usize, hidden: &dyn Fn(usize) -> bool) -> Vec<String> {
        (0..total)
            .filter(|n| !hidden(*n))
            .map(|n| format!("i{n}"))
            .collect()
    }

    /// F-598: 200 series, numbers 31 to 90 without an episode. The list ended after 30.
    #[test]
    fn hidden_titles_in_the_middle_do_not_end_the_list() {
        let hidden = |n: usize| (30..90).contains(&n);
        let mut s = state();
        load_sifted(&mut s, 200, &hidden);
        assert_eq!(s.items.len(), 30);
        while s.still_more_present() {
            more_sifted(&mut s, 200, &hidden);
        }
        assert_eq!(shown(&s), expected(200, &hidden));
        assert_eq!(s.items.len(), 140);
        // Read again: as far as it was, nothing twice, nothing gone.
        load_sifted(&mut s, 200, &hidden);
        assert_eq!(s.items.len(), 140);
        assert!(!s.still_more_present() && !s.loads);
    }

    /// F-598: the first 60 are hidden. The page stayed empty, and without a tile nothing asked for more.
    #[test]
    fn a_hidden_first_page_brings_the_next_one_along() {
        let hidden = |n: usize| n < 60;
        let mut s = state();
        assert_eq!(load_sifted(&mut s, 200, &hidden), 1);
        assert_eq!(s.items.len(), 60);
        assert!(!s.loads && s.still_more_present());
    }

    #[test]
    fn a_list_of_hidden_titles_only_ends_empty() {
        let mut s = state();
        assert_eq!(load_sifted(&mut s, 200, &|_| true), 3);
        assert!(s.items.is_empty() && !s.loads && !s.disrupted);
        assert!(!s.still_more_present());
        assert!(s.goes_on(0, &lib()).is_none());
    }

    #[test]
    fn going_on_has_a_limit_and_the_next_load_more_continues_there() {
        let hidden = |n: usize| n >= 60;
        let mut s = state();
        assert_eq!(load_sifted(&mut s, 100_000, &hidden), 0);
        assert_eq!(more_sifted(&mut s, 100_000, &hidden), GO_ON_MAX);
        assert!(s.still_more_present() && !s.load_more_failed);
        let read = s.plain_raw;
        let next = s.begin_load_more(0, &lib(), PAGES_SIZE);
        assert_eq!(fetch(&next).1, read);
    }

    /// The limit does not hold for an empty list: "empty" is only said at the server's end.
    #[test]
    fn a_long_hidden_front_is_crossed_beyond_the_limit() {
        let mut s = state();
        assert!(load_sifted(&mut s, 20_000, &|_| true) > GO_ON_MAX);
        assert!(s.items.is_empty() && !s.loads && !s.still_more_present());
        let mut s = state();
        load_sifted(&mut s, 20_000, &|n| n < 19_990);
        assert_eq!(s.items.len(), 10);
    }

    /// Every change on the server reads the list again: with one hidden series that took a request per 300 entries.
    #[test]
    fn a_reload_of_a_long_list_with_hidden_titles_asks_once() {
        let hidden = |n: usize| n % 50 == 7;
        let mut s = state();
        load_sifted(&mut s, 3_000, &hidden);
        while s.still_more_present() {
            more_sifted(&mut s, 3_000, &hidden);
        }
        let all = expected(3_000, &hidden);
        assert_eq!(shown(&s), all);
        let reload = |s: &mut LibraryState, hidden: &dyn Fn(usize) -> bool| {
            let start = s.begin_load(0, false, Some(&lib()));
            let (mut next, mut asked) = (start.command, 0);
            while let Some(command) = next {
                asked += 1;
                let mut page = sifted(&command, 3_000, hidden).unwrap();
                for item in &mut page.items {
                    item.name = "new".into();
                }
                next = s.page_loaded(start.run, &lib(), Some(page), false);
            }
            asked + go_on(s, 3_000, hidden)
        };
        assert_eq!(reload(&mut s, &hidden), 1);
        assert_eq!(shown(&s), all);
        assert_eq!(s.items[0].name, "new", "the front is renewed");
        assert_ne!(s.items[all.len() - 1].name, "new", "the rest stands");
        assert!(!s.still_more_present());
        // Number 7 got its first episode: now the places differ and the whole list is read, once.
        let after = |n: usize| hidden(n) && n != 7;
        assert_eq!(reload(&mut s, &after), 10);
        assert_eq!(shown(&s), expected(3_000, &after));
        assert_eq!(reload(&mut s, &after), 1);
    }

    /// One load as the driver does it: how many requests it took, and when a whole read is due if it did without.
    fn read_again(
        s: &mut LibraryState,
        now: f64,
        total: usize,
        hidden: &dyn Fn(usize) -> bool,
    ) -> (usize, Option<f64>) {
        let left = s.whole_read_due(&lib(), now);
        let start = s.begin_load(0, false, Some(&lib()));
        let (mut next, mut asked) = (start.command, 0);
        while let Some(command) = next {
            asked += 1;
            next = s.page_loaded(start.run, &lib(), sifted(&command, total, hidden), false);
        }
        (asked + go_on(s, total, hidden), left)
    }
    fn read_to_the_end(total: usize, hidden: &dyn Fn(usize) -> bool) -> LibraryState {
        let mut s = state();
        load_sifted(&mut s, total, hidden);
        while s.still_more_present() {
            more_sifted(&mut s, total, hidden);
        }
        s
    }

    /// F-598: number 1007 gets its first episode or loses its last one; the server's count stays the same.
    #[test]
    fn a_change_far_down_shows_after_the_library_changed() {
        let (without, with) = (|n: usize| n == 1007 || n == 5, |n: usize| n == 5);
        let mut s = read_to_the_end(1_500, &without);
        // "Watched" changed: the front is enough.
        assert_eq!(read_again(&mut s, 0.0, 1_500, &with), (1, None));
        assert_eq!(shown(&s), expected(1_500, &without));
        s.library_changed();
        assert_eq!(read_again(&mut s, 0.0, 1_500, &with), (5, None));
        assert_eq!(shown(&s), expected(1_500, &with));
        s.library_changed();
        assert_eq!(read_again(&mut s, WHOLE_PAUSE, 1_500, &without), (5, None));
        assert_eq!(shown(&s), expected(1_500, &without));
        assert!(!s.owes_whole_read());
    }

    #[test]
    fn many_changes_read_a_long_list_once_a_minute() {
        let (without, with) = (|n: usize| n == 1007, |_: usize| false);
        let mut s = read_to_the_end(1_500, &without);
        s.library_changed();
        assert_eq!(read_again(&mut s, 100.0, 1_500, &without).0, 5);
        for n in 1..20 {
            s.library_changed();
            let now = 100.0 + 3.0 * f64::from(n);
            let (asked, left) = read_again(&mut s, now, 1_500, &with);
            assert_eq!((asked, left), (1, Some(160.0 - now)));
        }
        // Made up for once the minute is over, without another message.
        assert!(s.owes_whole_read());
        assert_eq!(read_again(&mut s, 160.0, 1_500, &with), (5, None));
        assert_eq!(shown(&s), expected(1_500, &with));
        assert_eq!(read_again(&mut s, 161.0, 1_500, &with), (1, None));
        // One answer covers a short list: it never waits.
        let mut s = read_to_the_end(200, &|n| n == 150);
        for now in [0.0, 3.0] {
            s.library_changed();
            assert_eq!(read_again(&mut s, now, 200, &with), (1, None));
        }
        assert_eq!(shown(&s), expected(200, &with));
    }

    #[test]
    fn a_whole_read_that_broke_off_is_still_owed() {
        let (without, with) = (|n: usize| n == 1007, |_: usize| false);
        let mut s = read_to_the_end(1_500, &without);
        s.library_changed();
        assert_eq!(s.whole_read_due(&lib(), 0.0), None);
        let start = s.begin_load(0, false, Some(&lib()));
        assert!(!s.reads_pieces(&lib()));
        let first = sifted(&start.command.unwrap(), 1_500, &with);
        assert!(s.page_loaded(start.run, &lib(), first, false).is_some());
        assert!(s.reads_pieces(&lib()), "the same load again would lose it");
        assert!(s.page_loaded(start.run, &lib(), None, false).is_none());
        assert_eq!(shown(&s), expected(1_500, &without));
        assert!(s.owes_whole_read() && !s.reads_pieces(&lib()));
        assert_eq!(read_again(&mut s, 5.0, 1_500, &with), (1, Some(55.0)));
        // Overtaken by another load: that one reads everything.
        assert_eq!(s.whole_read_due(&lib(), 60.0), None);
        s.begin_load(0, false, Some(&lib()));
        assert_eq!(read_again(&mut s, 61.0, 1_500, &with), (5, None));
        assert_eq!(shown(&s), expected(1_500, &with));
    }

    /// A server that never delivers more than 100 entries at once: a whole read goes on until everything is there.
    #[test]
    fn a_whole_read_takes_short_answers() {
        let mut s = read_to_the_end(700, &|_| false);
        s.library_changed();
        s.whole_read_due(&lib(), 0.0);
        let start = s.begin_load(0, false, Some(&lib()));
        let mut next = start.command;
        while let Some(command) = next {
            let (_, since, count) = fetch(&Some(command));
            let count = count.min(100).min(700 - since);
            next = s.page_loaded(start.run, &lib(), page(since, count, 700), false);
        }
        assert_eq!(shown(&s), expected(700, &|_| false));
    }

    #[test]
    fn a_failure_ends_going_on() {
        let mut s = state();
        let start = s.begin_load(0, false, Some(&lib()));
        let first = sifted(&start.command.unwrap(), 200, &|n| n < 60);
        s.page_loaded(start.run, &lib(), first, false);
        assert!(s.goes_on(0, &lib()).is_some() && s.loads);
        s.more_page_loaded(None, false);
        assert!(s.disrupted && !s.loads, "an empty list says why");
        assert!(s.goes_on(0, &lib()).is_none());
    }

    /// A load of the same list that begins while the empty list goes on keeps the page on its way.
    #[test]
    fn a_reload_while_the_list_goes_on_loses_nothing() {
        let hidden = |n: usize| n < 60;
        let mut s = state();
        let start = s.begin_load(0, false, Some(&lib()));
        let first = sifted(&start.command.unwrap(), 200, &hidden);
        s.page_loaded(start.run, &lib(), first, false);
        let on_its_way = s.goes_on(0, &lib()).expect("the next page");
        load_sifted(&mut s, 200, &hidden);
        assert!(s.loads, "the first titles are still on their way");
        s.more_page_loaded(sifted(&on_its_way, 200, &hidden), false);
        go_on(&mut s, 200, &hidden);
        assert_eq!(s.items.len(), 60);
        assert!(!s.loads);
    }

    /// A series far up got its first episode: the places of the titles behind it move, none may be lost.
    #[test]
    fn a_long_list_read_again_after_a_series_appeared_keeps_every_title() {
        let before = |n: usize| n == 10;
        let mut s = state();
        load_sifted(&mut s, 700, &before);
        for _ in 0..6 {
            more_sifted(&mut s, 700, &before);
        }
        assert_eq!(s.items.len(), 419);
        load_sifted(&mut s, 700, &|_| false);
        assert_eq!(shown(&s), expected(420, &|_| false));
    }

    #[test]
    fn a_sifted_list_counts_what_the_server_delivered() {
        let src = ShelfSource::new(None, None, false, &["a", "b"]);
        let mut s = state();
        let start = s.begin_load(0, false, Some(&src));
        let filter = TitleFilter::from_identifiers(&many(0, 200));
        let mut next = s
            .title_filter_loaded(start.run, &src, Some(filter), false)
            .expect("the first page");
        while let FillStep::Fetch(command) =
            s.fill_page(start.run, sifted(&next, 200, &|n| n < 60), false)
        {
            next = command;
        }
        assert_eq!(s.items.len(), 60);
        let more = s.begin_load_more(0, &src, PAGES_SIZE);
        assert_eq!(fetch(&more).1, 120);
    }

    #[test]
    fn load_more_failure_and_resort_meanwhile() {
        let mut s = state();
        loaded(&mut s, 150, 1);
        assert!(s.begin_load_more(0, &lib(), PAGES_SIZE).is_some());
        s.more_page_loaded(None, false);
        assert!(s.load_more_failed);
        assert!(s.begin_load_more(0, &lib(), PAGES_SIZE).is_some());
        // Re-sorted meanwhile: a new load changed `loaded_for`, so the late page is dropped.
        let st = s.begin_load(0, false, Some(&lib()));
        s.sorting = Sorting::Latest;
        s.page_loaded(st.run, &lib(), page(0, 60, 150), false);
        s.more_page_loaded(page(60, 60, 150), false);
        assert_eq!(s.items.len(), 60);
    }

    #[test]
    fn filtering_source_fills_until_something_remains() {
        let src = ShelfSource::new(None, None, false, &["a", "b"]);
        let mut s = state();
        let st = s.begin_load(0, false, Some(&src));
        assert!(matches!(
            st.command,
            Some(LibraryCommand::FetchTitleFilter { .. })
        ));
        // Only i0..i9 and i100.. are allowed; the first page is almost all foreign titles.
        let allowed: Vec<Item> = many(0, 10).into_iter().chain(many(100, 100)).collect();
        let filter = TitleFilter::from_identifiers(&allowed);
        let cmd = s.title_filter_loaded(st.run, &src, Some(filter), false);
        assert_eq!(fetch(&cmd), (st.run, 0, PAGES_SIZE));
        // Page 1: ids 0..60 -> 10 allowed (< 30), so it asks again with the page size.
        let FillStep::Fetch(next) = s.fill_page(st.run, page(0, 60, 1000), false) else {
            panic!("filled too early")
        };
        assert_eq!(fetch(&Some(next)), (st.run, 60, PAGES_SIZE));
        // Page 2: ids 100..160 -> 60 allowed, enough.
        assert_eq!(
            s.fill_page(st.run, page(100, 60, 1000), false),
            FillStep::Done
        );
        assert_eq!(s.items.len(), 70);
        assert_eq!(s.total, 110);
        assert!(!s.loads);
        assert!(
            s.still_more_present(),
            "paging follows the server's offset, not what remained"
        );
        // Load more continues from the raw offset.
        let more = s.begin_load_more(0, &src, PAGES_SIZE);
        assert_eq!(fetch(&more).1, 120);
        assert_eq!(
            s.fill_page(st.run, page(160, 0, 1000), false),
            FillStep::Done,
            "an empty page ends the fill"
        );
        assert_eq!(s.items.len(), 70);
        assert!(
            s.begin_load_more(0, &src, PAGES_SIZE).is_some(),
            "the lock was released"
        );
    }

    #[test]
    fn filter_fetch_failure_and_stale_fill() {
        let src = ShelfSource::new(None, None, false, &["a"]);
        let mut s = state();
        let st = s.begin_load(0, false, Some(&src));
        assert!(s.title_filter_loaded(st.run, &src, None, false).is_none());
        assert!(s.disrupted && !s.loads);
        let old = s.begin_load(0, false, Some(&src));
        let cmd = s.title_filter_loaded(
            old.run,
            &src,
            Some(TitleFilter::from_identifiers(&many(0, 5))),
            false,
        );
        assert!(cmd.is_some());
        let _new = s.begin_load(0, false, Some(&src));
        assert_eq!(s.fill_page(old.run, page(0, 5, 5), false), FillStep::Done);
        assert!(s.items.is_empty(), "the overtaken fill wrote nothing");
    }

    #[test]
    fn narrowing_is_remembered_and_reaches_the_fetch() {
        use crate::narrowing::YearSpan;
        let kv = MemoryKeyValue::new();
        let mut s = LibraryState::new(Some("movies"), &kv);
        assert!(s.narrowing.is_none());
        let narrowing = Narrowing {
            years: Some(YearSpan::decade(2015)),
            language: None,
        };
        s.set_narrowing(narrowing.clone(), &kv);
        assert_eq!(kv.get("jahre.movies").as_deref(), Some("2010-2019"));
        let again = LibraryState::new(Some("movies"), &kv);
        assert_eq!(again.narrowing, narrowing);
        assert_eq!(
            LibraryState::new(Some("series"), &kv).narrowing,
            Narrowing::default()
        );
        // The status filter stays as it was and combines with the years.
        s.set_filter(LibraryFilter::Begun, &kv);
        match s.begin_load(0, false, Some(&lib())).command {
            Some(LibraryCommand::FetchPage { filter, .. }) => {
                assert_eq!(filter.status, LibraryFilter::Begun);
                assert_eq!(filter.years().len(), 10);
                assert_eq!(filter.raw_value(), "angefangen|j2010-2019");
            }
            other => panic!("not a page fetch: {other:?}"),
        }
        // Another span is another list: the identifier differs, so the grid is replaced, not refreshed.
        let before = s.identifier();
        s.set_narrowing(Narrowing::default(), &kv);
        assert_ne!(s.identifier(), before);
        assert_eq!(s.identifier(), "neueste|angefangen");
    }

    #[test]
    fn a_language_sifts_even_one_library() {
        let kv = MemoryKeyValue::new();
        let mut s = LibraryState::new(None, &kv);
        s.set_narrowing(
            Narrowing {
                years: None,
                language: Some("deu".into()),
            },
            &kv,
        );
        let start = s.begin_load(0, false, Some(&lib()));
        match start.command {
            Some(LibraryCommand::FetchTitleFilter { filter, .. }) => {
                assert_eq!(filter.narrowing.language.as_deref(), Some("deu"));
            }
            other => panic!("a language is asked as a title filter first: {other:?}"),
        }
    }

    #[test]
    fn a_library_page_starts_on_recently_added_and_keeps_a_chosen_order() {
        let kv = MemoryKeyValue::new();
        assert_eq!(
            LibraryState::new(Some("movies"), &kv).sorting,
            Sorting::Latest
        );
        // No remember name (collection, genre shelf): by name, as before.
        assert_eq!(LibraryState::new(None, &kv).sorting, Sorting::Name);
        // A viewer who chose "By name" keeps it.
        LibraryState::remember(Sorting::Name, "movies", &kv);
        assert_eq!(
            LibraryState::new(Some("movies"), &kv).sorting,
            Sorting::Name
        );
        assert_eq!(
            LibraryState::new(Some("tvshows"), &kv).sorting,
            Sorting::Latest
        );
    }

    #[test]
    fn direction_defaults_to_the_orders_own_is_remembered_and_goes_into_the_fetch() {
        let kv = MemoryKeyValue::new();
        let mut s = LibraryState::new(Some("movies"), &kv);
        assert_eq!(s.descending, None);
        assert_eq!(s.bearing(&lib()), "Descending");
        s.set_descending(Some(false), &kv);
        assert_eq!(s.bearing(&lib()), "Ascending");
        assert_eq!(kv.get("richtung.movies").as_deref(), Some("auf"));
        let again = LibraryState::new(Some("movies"), &kv);
        assert_eq!(again.descending, Some(false));
        assert!(matches!(
            again.page_command(1, 0, 60),
            LibraryCommand::FetchPage {
                descending: Some(false),
                ..
            }
        ));
        assert_ne!(
            again.identifier(),
            LibraryState::new(None, &kv).identifier()
        );
        // Another order starts in its own direction again.
        let mut s = again;
        s.set_sorting(Sorting::Rating, &kv);
        assert_eq!(s.descending, None);
        assert_eq!(LibraryState::new(Some("movies"), &kv).descending, None);
        // Name is ascending by itself; descending is asked for explicitly.
        s.set_sorting(Sorting::Name, &kv);
        assert_eq!(s.bearing(&lib()), "Ascending");
        s.set_descending(Some(true), &kv);
        assert_eq!(s.bearing(&lib()), "Descending");
        assert_eq!(kv.get("richtung.movies").as_deref(), Some("ab"));
    }

    #[test]
    fn order_and_filter_are_remembered_per_place() {
        let kv = MemoryKeyValue::new();
        let mut s = LibraryState::new(Some("movies"), &kv);
        assert_eq!((s.sorting, s.filter), (Sorting::Latest, LibraryFilter::All));
        s.set_sorting(Sorting::Rating, &kv);
        s.set_filter(LibraryFilter::Begun, &kv);
        assert_eq!(kv.get("sortierung.movies").as_deref(), Some("bewertung"));
        assert_eq!(kv.get("filter.movies").as_deref(), Some("angefangen"));
        let again = LibraryState::new(Some("movies"), &kv);
        assert_eq!(
            (again.sorting, again.filter),
            (Sorting::Rating, LibraryFilter::Begun)
        );
        assert_eq!(again.identifier(), "bewertung|angefangen");
        let other = LibraryState::new(Some("series"), &kv);
        assert_eq!(other.sorting, Sorting::Latest);
        let mut nameless = LibraryState::new(None, &kv);
        nameless.set_sorting(Sorting::Latest, &kv);
        assert_eq!(kv.get("sortierung.movies").as_deref(), Some("bewertung"));
        LibraryState::remember(Sorting::Latest, "movies", &kv);
        assert_eq!(kv.get("sortierung.movies").as_deref(), Some("neueste"));
    }

    #[test]
    fn an_old_android_filter_value_keeps_years_and_language() {
        let kv = MemoryKeyValue::new();
        kv.set("filter.movies", "alle|j2010-2019|sdeu");
        let s = LibraryState::new(Some("movies"), &kv);
        assert_eq!(s.filter, LibraryFilter::All);
        assert_eq!(
            s.narrowing.years,
            Some(crate::narrowing::YearSpan {
                from: 2010,
                to: 2019
            })
        );
        assert_eq!(s.narrowing.language.as_deref(), Some("deu"));
        // Status and only years, and a status other than "all".
        kv.set("filter.series", "angefangen|j1990-1999");
        let t = LibraryState::new(Some("series"), &kv);
        assert_eq!(t.filter, LibraryFilter::Begun);
        assert_eq!(
            t.narrowing.years,
            Some(crate::narrowing::YearSpan {
                from: 1990,
                to: 1999
            })
        );
        assert_eq!(t.narrowing.language, None);
        // The separate keys of a newer build win.
        kv.set("jahre.movies", "2000-2009");
        let u = LibraryState::new(Some("movies"), &kv);
        assert_eq!(
            u.narrowing.years,
            Some(crate::narrowing::YearSpan {
                from: 2000,
                to: 2009
            })
        );
        assert_eq!(u.narrowing.language.as_deref(), Some("deu"));
    }

    #[test]
    fn load_more_trigger() {
        let mut s = state();
        loaded(&mut s, 100, 1);
        assert!(s.solves_load_more_out("i59", 5));
        assert!(!s.solves_load_more_out("i0", 5));
    }
}

#[cfg(test)]
mod jump_page_count_tests {
    use super::*;

    #[test]
    fn a_jump_is_sized_to_its_target_in_one_request() {
        assert_eq!(jump_page_count(0, 60), PAGES_SIZE);
        assert_eq!(jump_page_count(60, 60), PAGES_SIZE);
        assert_eq!(jump_page_count(19_232, 60), 19_232 - 60 + PAGES_SIZE);
        assert_eq!(jump_page_count(1_000_000, 60), JUMP_MAX);
    }
}
