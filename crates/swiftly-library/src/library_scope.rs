//! Which libraries the app shows: the user can switch single libraries off (setting `bibliothekenAus`, the ids that
//! are OFF, so a new library is on by default).
//!
//! The scope is [`LibraryScope::All`] while nothing eligible is off; then every request is exactly today's single
//! request. Otherwise it is [`LibraryScope::Only`] and the library-bound rows ask each library that is on, one request
//! each, and merge ([`Scoped`]). Jellyfin items carry no library id, so a client-side filter is not possible.

use std::collections::HashSet;

use futures_util::future::join_all;
use swiftly_model::Item;
use swiftly_net::ErrorKind;

use crate::home::{HomePageSource, NextUpOptions};

/// What a library holds, as far as the on/off switch is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    /// `movies`.
    Movies,
    /// `tvshows`.
    Shows,
    /// `mixed`, or no collection type (how a server sends a mixed library): counts for both kinds.
    Mixed,
}

/// A library that can be switched: movies, tvshows or mixed. Music, books, photos, live TV, playlists and boxsets are
/// never eligible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeLibrary {
    /// The server's view id.
    pub id: String,
    /// The name, as the server has it.
    pub name: String,
    /// Its kind.
    pub kind: ScopeKind,
}

/// The eligible libraries among the user's views, in server order.
pub fn eligible(views: &[Item]) -> Vec<ScopeLibrary> {
    views
        .iter()
        .filter_map(|v| {
            // A real mixed library comes without a collection type at all.
            let kind = match v
                .collection_type
                .as_deref()
                .map(str::to_lowercase)
                .as_deref()
            {
                Some("movies") => ScopeKind::Movies,
                Some("tvshows") => ScopeKind::Shows,
                Some("mixed") | None => ScopeKind::Mixed,
                Some(_) => return None,
            };
            Some(ScopeLibrary {
                id: v.id.clone(),
                name: v.name.clone(),
                kind,
            })
        })
        .collect()
}

/// The libraries that are on, or everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryScope {
    /// Nothing eligible is off (or the off list covers every library, so the app is never empty).
    All,
    /// Only the libraries in `on`; `off` are the eligible ones that are switched off.
    Only {
        /// Eligible libraries that are on.
        on: Vec<ScopeLibrary>,
        /// Ids of the eligible libraries that are off.
        off: Vec<String>,
    },
}

impl LibraryScope {
    /// The scope for the user's views and the stored off list. Ids in `off` that match no library are ignored.
    pub fn from_off(views: &[Item], off: &[String]) -> Self {
        let all = eligible(views);
        let on: Vec<ScopeLibrary> = all
            .iter()
            .filter(|l| !off.contains(&l.id))
            .cloned()
            .collect();
        if on.len() == all.len() || on.is_empty() {
            Self::All
        } else {
            let off = all
                .iter()
                .filter(|l| !on.iter().any(|o| o.id == l.id))
                .map(|l| l.id.clone())
                .collect();
            Self::Only { on, off }
        }
    }

    /// The off list that counts: empty when nothing eligible is off or when it would switch off every library there is
    /// (never an empty app), else the ids of the eligible libraries that are off.
    pub fn effective_off(views: &[Item], off: &[String]) -> Vec<String> {
        match Self::from_off(views, off) {
            Self::All => Vec::new(),
            Self::Only { off, .. } => off,
        }
    }

    /// The views without the libraries that are off (collections, music and so on always stay).
    pub fn visible_views(views: &[Item], off: &[String]) -> Vec<Item> {
        let scope = Self::from_off(views, off);
        views
            .iter()
            .filter(|v| scope.shows(&v.id))
            .cloned()
            .collect()
    }

    /// The ids that are on, `None` for `All`.
    pub fn only_ids(&self) -> Option<Vec<String>> {
        match self {
            Self::All => None,
            Self::Only { on, .. } => Some(on.iter().map(|l| l.id.clone()).collect()),
        }
    }

    /// Whether a library may show: always with `All`, and for anything that is not an eligible library that is off
    /// (collections, music and so on are never hidden).
    pub fn shows(&self, id: &str) -> bool {
        match self {
            Self::All => true,
            Self::Only { off, .. } => !off.iter().any(|o| o == id),
        }
    }

    /// Whether the Movies and the Shows tab stay: a kind with zero libraries that are on hides its tab (`mixed` counts
    /// for both). A server with no library of a kind at all keeps today's behaviour (the tab stays).
    pub fn kinds_shown(views: &[Item], off: &[String]) -> (bool, bool) {
        let all = eligible(views);
        let on = Self::from_off(views, off);
        let has = |pick: fn(&ScopeLibrary) -> bool, list: &[ScopeLibrary]| list.iter().any(pick);
        let movie = |l: &ScopeLibrary| l.kind != ScopeKind::Shows;
        let show = |l: &ScopeLibrary| l.kind != ScopeKind::Movies;
        match on {
            Self::All => (true, true),
            Self::Only { on, .. } => (
                has(movie, &on) || !has(movie, &all),
                has(show, &on) || !has(show, &all),
            ),
        }
    }
}

/// One library row of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarLibrary {
    /// The server's view id.
    pub id: String,
    /// The name, verbatim.
    pub name: String,
    /// Switched off (`bibliothekenAus`): not a row in the sidebar, but listed so a menu can bring it back.
    pub hidden: bool,
}

/// The libraries of the sidebar in the user's order (`seitenleisteBibliotheken`, view ids). Listed ids come first in
/// that order, the rest follow in server order, so a new library lands at the end. Ids that match no eligible library
/// are ignored and repeats count once. `hidden` follows the effective off list, so the last library can never vanish.
pub fn sidebar_libraries(views: &[Item], order: &[String], off: &[String]) -> Vec<SidebarLibrary> {
    let all = eligible(views);
    let off = LibraryScope::effective_off(views, off);
    let mut out: Vec<SidebarLibrary> = Vec::with_capacity(all.len());
    let mut push = |l: &ScopeLibrary| {
        if !out.iter().any(|o| o.id == l.id) {
            out.push(SidebarLibrary {
                id: l.id.clone(),
                name: l.name.clone(),
                hidden: off.contains(&l.id),
            });
        }
    };
    for id in order {
        if let Some(l) = all.iter().find(|l| &l.id == id) {
            push(l);
        }
    }
    for l in &all {
        push(l);
    }
    out
}

/// The order to store after dragging the visible row `from` to the visible slot `to` (indexes into the shown rows,
/// hidden ones skipped). Hidden libraries keep their place relative to the others. Out-of-range moves change nothing.
pub fn sidebar_order_moved(current: &[SidebarLibrary], from: usize, to: usize) -> Vec<String> {
    let mut ids: Vec<String> = current.iter().map(|l| l.id.clone()).collect();
    let shown: Vec<usize> = (0..current.len()).filter(|&i| !current[i].hidden).collect();
    let (Some(&a), Some(&b)) = (shown.get(from), shown.get(to)) else {
        return ids;
    };
    let id = ids.remove(a);
    ids.insert(b, id);
    ids
}

/// One switch of the libraries subpage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToggleRow {
    /// The view id.
    pub id: String,
    /// The name, verbatim.
    pub name: String,
    /// Shown.
    pub on: bool,
    /// False for the last library that is on: it cannot be switched off.
    pub enabled: bool,
}

/// A group of the subpage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToggleSection {
    /// What the libraries hold.
    pub kind: ScopeKind,
    /// The libraries, in server order.
    pub rows: Vec<ToggleRow>,
}

/// The subpage: Movies, Shows, Mixed (each only when it has libraries).
pub fn toggle_sections(views: &[Item], off: &[String]) -> Vec<ToggleSection> {
    let all = eligible(views);
    let on_count = all.iter().filter(|l| !off.contains(&l.id)).count();
    // Off covers every library: the app shows all (see `from_off`), so they all read as on.
    let all_on = on_count == 0;
    [ScopeKind::Movies, ScopeKind::Shows, ScopeKind::Mixed]
        .into_iter()
        .filter_map(|kind| {
            let rows: Vec<ToggleRow> = all
                .iter()
                .filter(|l| l.kind == kind)
                .map(|l| {
                    let on = all_on || !off.contains(&l.id);
                    ToggleRow {
                        id: l.id.clone(),
                        name: l.name.clone(),
                        on,
                        enabled: !(on && (all_on && all.len() == 1 || !all_on && on_count == 1)),
                    }
                })
                .collect();
            (!rows.is_empty()).then_some(ToggleSection { kind, rows })
        })
        .collect()
}

/// Whether the Link row "Bibliotheken" exists: at least two eligible libraries.
pub fn offers_toggles(views: &[Item]) -> bool {
    eligible(views).len() >= 2
}

/// The new off list after switching `id`; `None` when that is refused (the last library that is on). Ids of libraries
/// that are gone stay in the list, so a library that comes back keeps its choice.
pub fn set_off(views: &[Item], off: &[String], id: &str, on: bool) -> Option<Vec<String>> {
    let all = eligible(views);
    let mut next: Vec<String> = off.iter().filter(|o| *o != id).cloned().collect();
    if on {
        return Some(next);
    }
    next.push(id.to_owned());
    let still_on = all.iter().filter(|l| !next.contains(&l.id)).count();
    let was_on = all.iter().filter(|l| !off.contains(&l.id)).count();
    // The last one stays on; if the list already covered everything there is nothing left to refuse.
    if still_on == 0 && was_on > 0 {
        None
    } else {
        Some(next)
    }
}

/// The new off list after "Alle aus" / "Alle ein" for the libraries of one group. "Alle aus" leaves the last library
/// that is on (refused as a whole when it would switch off every library). `None` when refused.
pub fn set_group_off(
    views: &[Item],
    off: &[String],
    kind: ScopeKind,
    on: bool,
) -> Option<Vec<String>> {
    let all = eligible(views);
    let group: HashSet<&str> = all
        .iter()
        .filter(|l| l.kind == kind)
        .map(|l| l.id.as_str())
        .collect();
    let mut next: Vec<String> = off
        .iter()
        .filter(|o| !group.contains(o.as_str()))
        .cloned()
        .collect();
    if on {
        return Some(next);
    }
    next.extend(all.iter().filter(|l| l.kind == kind).map(|l| l.id.clone()));
    let still_on = all.iter().filter(|l| !next.contains(&l.id)).count();
    if still_on == 0 { None } else { Some(next) }
}

/// Merges per-library answers by `newest` (descending, missing last), each title once, cut to `limit`.
pub fn merge_newest(
    lists: Vec<Vec<Item>>,
    newest: impl Fn(&Item) -> Option<String>,
    limit: usize,
) -> Vec<Item> {
    let mut all: Vec<Item> = lists.into_iter().flatten().collect();
    all.sort_by_key(|a| std::cmp::Reverse(newest(a)));
    dedupe_cut(all, limit)
}

/// Merges per-library answers that carry no usable time (next episodes) by taking turns, so each library keeps its own
/// order; each title once, cut to `limit`.
pub fn merge_turns(lists: Vec<Vec<Item>>, limit: usize) -> Vec<Item> {
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    let mut all = Vec::new();
    for i in 0..longest {
        for l in &lists {
            if let Some(item) = l.get(i) {
                all.push(item.clone());
            }
        }
    }
    dedupe_cut(all, limit)
}

fn dedupe_cut(items: Vec<Item>, limit: usize) -> Vec<Item> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|i| seen.insert(i.id.clone()))
        .take(limit)
        .collect()
}

fn played(i: &Item) -> Option<String> {
    i.user_data
        .as_ref()
        .and_then(|d| d.last_played_date.clone())
}

fn created(i: &Item) -> Option<String> {
    i.date_created.clone()
}

fn count(n: i64) -> usize {
    usize::try_from(n).unwrap_or(0)
}

/// A source that asks one request per library that is on, for the rows bound to libraries (Continue Watching, Next
/// Up, Latest, new additions, genre rows), and hides the libraries that are off from the list of libraries.
pub struct Scoped<'a, S> {
    source: &'a S,
    libs: Vec<ScopeLibrary>,
}

impl<'a, S: HomePageSource> Scoped<'a, S> {
    /// A source for `scope`; with `All` it asks nothing differently.
    pub fn new(source: &'a S, scope: &LibraryScope) -> Self {
        let libs = match scope {
            LibraryScope::All => Vec::new(),
            LibraryScope::Only { on, .. } => on.clone(),
        };
        Self { source, libs }
    }

    fn of_kind(&self, movies: bool) -> Vec<&ScopeLibrary> {
        self.libs
            .iter()
            .filter(|l| l.kind == ScopeKind::Mixed || (l.kind == ScopeKind::Movies) == movies)
            .collect()
    }

    fn first_error<T>(results: &[Result<T, ErrorKind>]) -> Option<ErrorKind> {
        results.iter().find_map(|r| r.as_ref().err().cloned())
    }
}

impl<S: HomePageSource> HomePageSource for Scoped<'_, S> {
    async fn resume_items(&self, limit: i64) -> Result<Vec<Item>, ErrorKind> {
        let answers = join_all(
            self.libs
                .iter()
                .map(|l| self.source.resume_items_in(&l.id, limit)),
        )
        .await;
        if answers.iter().all(Result::is_err)
            && let Some(e) = Self::first_error(&answers)
        {
            return Err(e);
        }
        Ok(merge_newest(
            answers.into_iter().filter_map(Result::ok).collect(),
            played,
            count(limit),
        ))
    }
    async fn next_up_with(
        &self,
        limit: i64,
        options: &NextUpOptions,
    ) -> Result<Vec<Item>, ErrorKind> {
        let answers = join_all(
            self.libs
                .iter()
                .map(|l| self.source.next_up_in(&l.id, limit, options)),
        )
        .await;
        if answers.iter().all(Result::is_err)
            && let Some(e) = Self::first_error(&answers)
        {
            return Err(e);
        }
        Ok(merge_turns(
            answers.into_iter().filter_map(Result::ok).collect(),
            count(limit),
        ))
    }
    async fn last_added(
        &self,
        library: Option<&str>,
        fetch: i64,
        show_item: i64,
    ) -> Option<Vec<Item>> {
        if library.is_some() {
            return self.source.last_added(library, fetch, show_item).await;
        }
        let answers = join_all(
            self.libs
                .iter()
                .map(|l| self.source.last_added(Some(&l.id), fetch, show_item)),
        )
        .await;
        let lists: Vec<Vec<Item>> = answers.into_iter().flatten().collect();
        if lists.is_empty() {
            return None;
        }
        Some(merge_newest(lists, created, count(show_item)))
    }
    async fn title(&self, genre: &str, limit: i64) -> Option<Vec<Item>> {
        let answers = join_all(
            self.libs
                .iter()
                .map(|l| self.source.title_in(genre, &l.id, limit)),
        )
        .await;
        let lists: Vec<Vec<Item>> = answers.into_iter().flatten().collect();
        if lists.is_empty() {
            return None;
        }
        Some(merge_newest(lists, created, count(limit)))
    }
    async fn libraries(&self) -> Option<Vec<Item>> {
        let all = self.source.libraries().await?;
        let off: HashSet<String> = eligible(&all)
            .into_iter()
            .filter(|l| !self.libs.iter().any(|on| on.id == l.id))
            .map(|l| l.id)
            .collect();
        Some(all.into_iter().filter(|v| !off.contains(&v.id)).collect())
    }
    async fn new_arrivals(&self, genre: &str, fetch: i64, show_item: i64) -> Option<Vec<Item>> {
        let libs = self.of_kind(genre == "Movie");
        let answers = join_all(
            libs.iter()
                .map(|l| self.source.new_arrivals_in(genre, &l.id, fetch, show_item)),
        )
        .await;
        let lists: Vec<Vec<Item>> = answers.into_iter().flatten().collect();
        if lists.is_empty() {
            return None;
        }
        Some(merge_newest(lists, created, count(show_item)))
    }
    async fn new_series(&self, library: Option<&str>, show_item: i64) -> Option<Vec<Item>> {
        if library.is_some() {
            return self.source.new_series(library, show_item).await;
        }
        let libs = self.of_kind(false);
        let answers = join_all(
            libs.iter()
                .map(|l| self.source.new_series(Some(&l.id), show_item)),
        )
        .await;
        let lists: Vec<Vec<Item>> = answers.into_iter().flatten().collect();
        if lists.is_empty() {
            return None;
        }
        Some(merge_turns(lists, count(show_item)))
    }
    async fn latest_title(
        &self,
        library: &str,
        collection: bool,
        show_item: i64,
    ) -> Option<Vec<Item>> {
        self.source
            .latest_title(library, collection, show_item)
            .await
    }
    fn merges_libraries(&self) -> bool {
        self.source.merges_libraries()
    }
    fn log(&self, line: &str) {
        self.source.log(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::{HomeLoader, LoadRequest};
    use futures_executor::block_on;
    use std::sync::Mutex;

    fn view(id: &str, kind: &str) -> Item {
        Item {
            id: id.into(),
            name: format!("Name {id}"),
            collection_type: Some(kind.into()),
            ..Item::default()
        }
    }

    fn views() -> Vec<Item> {
        vec![
            view("f1", "movies"),
            view("f2", "movies"),
            view("s1", "tvshows"),
            view("m1", "music"),
        ]
    }

    fn off(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }

    fn item(id: &str, created: &str) -> Item {
        Item {
            id: id.into(),
            date_created: Some(created.into()),
            ..Item::default()
        }
    }

    /// F-277: a real mixed library has no collection type. It has its switch, and it is still asked for when another
    /// library is off.
    #[test]
    fn a_library_without_a_collection_type_is_mixed() {
        let mut all = views();
        all.push(Item {
            id: "x1".into(),
            name: "Name x1".into(),
            ..Item::default()
        });
        let sections = toggle_sections(&all, &[]);
        let mixed: Vec<&str> = sections
            .iter()
            .filter(|s| s.kind == ScopeKind::Mixed)
            .flat_map(|s| s.rows.iter().map(|r| r.id.as_str()))
            .collect();
        assert_eq!(mixed, ["x1"]);
        assert_eq!(
            LibraryScope::from_off(&all, &off(&["f1"])).only_ids(),
            Some(off(&["f2", "s1", "x1"]))
        );
        assert!(!LibraryScope::from_off(&all, &off(&["x1"])).shows("x1"));
        assert!(!eligible(&all).iter().any(|l| l.id == "m1"));
    }

    /// Answers with one title per library and writes every request down.
    #[derive(Default)]
    struct Recording {
        log: Mutex<Vec<String>>,
    }

    impl Recording {
        fn note(&self, line: String) {
            self.log.lock().unwrap().push(line);
        }
        fn lines(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }
    }

    impl HomePageSource for Recording {
        async fn resume_items(&self, limit: i64) -> Result<Vec<Item>, ErrorKind> {
            self.note(format!("resume all {limit}"));
            Ok(vec![item("r", "2024")])
        }
        async fn next_up_with(
            &self,
            limit: i64,
            o: &NextUpOptions,
        ) -> Result<Vec<Item>, ErrorKind> {
            self.note(format!("nextup all {limit} {}", o.rewatching));
            Ok(vec![item("n", "2024")])
        }
        async fn last_added(&self, l: Option<&str>, f: i64, s: i64) -> Option<Vec<Item>> {
            self.note(format!("latest {l:?} {f} {s}"));
            Some(vec![item(&format!("a{}", l.unwrap_or("-")), "2024")])
        }
        async fn title(&self, g: &str, limit: i64) -> Option<Vec<Item>> {
            self.note(format!("title {g} all {limit}"));
            Some(vec![item("t", "2024")])
        }
        async fn libraries(&self) -> Option<Vec<Item>> {
            self.note("libraries".into());
            Some(views())
        }
        async fn new_arrivals(&self, g: &str, f: i64, s: i64) -> Option<Vec<Item>> {
            self.note(format!("arrivals {g} all {f} {s}"));
            Some(vec![item("x", "2024")])
        }
        async fn new_series(&self, l: Option<&str>, s: i64) -> Option<Vec<Item>> {
            self.note(format!("series {l:?} {s}"));
            Some(vec![item("y", "2024")])
        }
        async fn resume_items_in(&self, lib: &str, limit: i64) -> Result<Vec<Item>, ErrorKind> {
            self.note(format!("resume {lib} {limit}"));
            Ok(vec![item(&format!("r{lib}"), "2024")])
        }
        async fn next_up_in(
            &self,
            lib: &str,
            limit: i64,
            _o: &NextUpOptions,
        ) -> Result<Vec<Item>, ErrorKind> {
            self.note(format!("nextup {lib} {limit}"));
            Ok(vec![item(&format!("n{lib}"), "2024")])
        }
        async fn title_in(&self, g: &str, lib: &str, limit: i64) -> Option<Vec<Item>> {
            self.note(format!("title {g} {lib} {limit}"));
            Some(vec![item(&format!("t{lib}"), "2024")])
        }
    }

    #[test]
    fn all_on_asks_exactly_the_old_requests() {
        for disconnected in [false, true] {
            let old = Recording::default();
            let new = Recording::default();
            let wish = LoadRequest::new(disconnected);
            let a = block_on(HomeLoader::load(&old, &wish));
            let scope = LibraryScope::from_off(&views(), &[]);
            assert_eq!(scope, LibraryScope::All);
            let b = block_on(HomeLoader::load_scoped(&new, &wish, &scope));
            assert_eq!(old.lines(), new.lines(), "disconnected = {disconnected}");
            assert_eq!(a, b);
            let names = off(&["Drama"]);
            let (g1, g2) = (
                block_on(HomeLoader::genre_rails(&old, &names)),
                block_on(HomeLoader::genre_rails_scoped(&new, &names, &scope)),
            );
            assert_eq!(g1, g2);
            assert_eq!(old.lines(), new.lines());
        }
    }

    #[test]
    fn one_off_asks_one_request_per_library_that_is_on() {
        let source = Recording::default();
        let scope = LibraryScope::from_off(&views(), &off(&["f2"]));
        let LibraryScope::Only { on, .. } = &scope else {
            panic!("expected Only")
        };
        assert_eq!(
            on.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            ["f1", "s1"]
        );
        let home = block_on(HomeLoader::load_scoped(
            &source,
            &LoadRequest::new(false),
            &scope,
        ));
        let lines = source.lines();
        for want in [
            "resume f1 20",
            "resume s1 20",
            "nextup f1 20",
            "nextup s1 20",
        ] {
            assert!(lines.contains(&want.to_owned()), "{want} in {lines:?}");
        }
        assert!(
            lines
                .iter()
                .all(|l| !l.contains("f2") && !l.starts_with("resume all")),
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l.starts_with("latest Some(\"f1\")")));
        assert!(home.continue_watching.is_some_and(|c| c.len() == 2));
    }

    #[test]
    fn one_kind_off_hides_its_tab_and_mixed_counts_for_both() {
        let v = views();
        assert_eq!(LibraryScope::kinds_shown(&v, &[]), (true, true));
        assert_eq!(LibraryScope::kinds_shown(&v, &off(&["f1"])), (true, true));
        assert_eq!(
            LibraryScope::kinds_shown(&v, &off(&["f1", "f2"])),
            (false, true)
        );
        assert_eq!(LibraryScope::kinds_shown(&v, &off(&["s1"])), (true, false));
        let mut with_mixed = v.clone();
        with_mixed.push(view("x1", "mixed"));
        assert_eq!(
            LibraryScope::kinds_shown(&with_mixed, &off(&["f1", "f2", "s1"])),
            (true, true)
        );
        // No movie library on the server at all: the tab stays as it is today.
        let only_shows = vec![view("s1", "tvshows"), view("s2", "tvshows")];
        assert_eq!(
            LibraryScope::kinds_shown(&only_shows, &off(&["s2"])),
            (true, true)
        );
    }

    #[test]
    fn the_last_library_that_is_on_cannot_be_switched_off() {
        let v = views();
        let mut now: Vec<String> = Vec::new();
        now = set_off(&v, &now, "f1", false).unwrap();
        now = set_off(&v, &now, "f2", false).unwrap();
        assert_eq!(set_off(&v, &now, "s1", false), None);
        let rows = toggle_sections(&v, &now);
        let last = rows
            .iter()
            .flat_map(|s| &s.rows)
            .find(|r| r.id == "s1")
            .unwrap();
        assert!(last.on && !last.enabled);
        assert!(
            rows.iter()
                .flat_map(|s| &s.rows)
                .filter(|r| r.id != "s1")
                .all(|r| !r.on && r.enabled)
        );
        // Switching one back on is always allowed.
        assert_eq!(set_off(&v, &now, "f1", true).unwrap(), off(&["f2"]));
        // Group actions: all off leaves the app non-empty only if something else is on.
        assert_eq!(
            set_group_off(&v, &[], ScopeKind::Movies, false).unwrap(),
            off(&["f1", "f2"])
        );
        assert_eq!(
            set_group_off(&v, &off(&["f1", "f2"]), ScopeKind::Shows, false),
            None
        );
        assert_eq!(
            set_group_off(&v, &off(&["f1", "f2"]), ScopeKind::Movies, true).unwrap(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn deleted_libraries_and_new_libraries() {
        let v = views();
        // Everything that exists is off (libraries were recreated with new ids): never an empty app.
        assert_eq!(
            LibraryScope::from_off(&v, &off(&["f1", "f2", "s1"])),
            LibraryScope::All
        );
        // Ids that match no library are ignored and kept.
        assert_eq!(
            LibraryScope::from_off(&v, &off(&["gone"])),
            LibraryScope::All
        );
        assert_eq!(
            set_off(&v, &off(&["gone"]), "f1", false).unwrap(),
            off(&["gone", "f1"])
        );
        // A library that appears later is on.
        let mut grown = v.clone();
        grown.push(view("f3", "movies"));
        let scope = LibraryScope::from_off(&grown, &off(&["f1"]));
        assert!(scope.shows("f3") && !scope.shows("f1"));
        // Music and the like are never listed, and never hidden.
        assert!(
            toggle_sections(&v, &[])
                .iter()
                .flat_map(|s| &s.rows)
                .all(|r| r.id != "m1")
        );
        assert!(scope.shows("m1"));
        assert!(!offers_toggles(&[
            view("f1", "movies"),
            view("m1", "music")
        ]));
        assert!(offers_toggles(&v));
    }

    #[test]
    fn merge_never_exceeds_the_limit_and_has_no_duplicates() {
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..300 {
            let lists: Vec<Vec<Item>> = (0..(next() % 5))
                .map(|_| {
                    (0..(next() % 12))
                        .map(|_| item(&format!("i{}", next() % 15), &format!("{}", next() % 50)))
                        .collect()
                })
                .collect();
            let limit = (next() % 20) as usize;
            for merged in [
                merge_newest(lists.clone(), created, limit),
                merge_turns(lists.clone(), limit),
            ] {
                assert!(merged.len() <= limit);
                let ids: HashSet<&str> = merged.iter().map(|i| i.id.as_str()).collect();
                assert_eq!(ids.len(), merged.len());
            }
            let sorted = merge_newest(lists, created, limit);
            assert!(sorted.windows(2).all(|w| created(&w[0]) >= created(&w[1])));
        }
    }
    #[test]
    fn effective_off_covers_all_means_all() {
        let v = views();
        assert!(LibraryScope::effective_off(&v, &[]).is_empty());
        assert_eq!(LibraryScope::effective_off(&v, &off(&["f2"])), off(&["f2"]));
        // Every eligible library off: the app is never empty, so nothing is off.
        assert!(LibraryScope::effective_off(&v, &off(&["f1", "f2", "s1"])).is_empty());
        // Music is not eligible; ids of gone libraries are ignored.
        assert!(LibraryScope::effective_off(&v, &off(&["m1", "gone"])).is_empty());
        assert!(LibraryScope::effective_off(&[], &off(&["f1"])).is_empty());
    }

    #[test]
    fn visible_views_drop_only_libraries_that_are_off() {
        let v = views();
        let ids = |l: Vec<Item>| l.into_iter().map(|i| i.id).collect::<Vec<_>>();
        assert_eq!(
            ids(LibraryScope::visible_views(&v, &off(&["f2"]))),
            ["f1", "s1", "m1"]
        );
        assert_eq!(
            ids(LibraryScope::visible_views(&v, &[])),
            ["f1", "f2", "s1", "m1"]
        );
        assert_eq!(
            ids(LibraryScope::visible_views(&v, &off(&["f1", "f2", "s1"]))),
            ["f1", "f2", "s1", "m1"]
        );
    }

    #[test]
    fn sidebar_order_puts_listed_first_new_last_and_marks_hidden() {
        let v = vec![
            view("f1", "movies"),
            view("f2", "movies"),
            view("s1", "tvshows"),
        ];
        let order = vec![
            "s1".to_owned(),
            "gone".to_owned(),
            "f2".to_owned(),
            "s1".to_owned(),
        ];
        let got = sidebar_libraries(&v, &order, &["f2".to_owned()]);
        let ids: Vec<_> = got.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["s1", "f2", "f1"]);
        assert!(got[1].hidden && !got[0].hidden && !got[2].hidden);
    }

    #[test]
    fn sidebar_never_hides_every_library() {
        let v = vec![view("f1", "movies"), view("f2", "movies")];
        let got = sidebar_libraries(&v, &[], &["f1".to_owned(), "f2".to_owned()]);
        assert!(got.iter().all(|l| !l.hidden));
    }

    #[test]
    fn dragging_a_shown_row_skips_the_hidden_ones() {
        let v = vec![
            view("a", "movies"),
            view("b", "movies"),
            view("c", "movies"),
            view("d", "movies"),
        ];
        let cur = sidebar_libraries(&v, &[], &["b".to_owned()]);
        // shown: a c d; move a to the last shown slot.
        assert_eq!(sidebar_order_moved(&cur, 0, 2), ["b", "c", "d", "a"]);
        assert_eq!(sidebar_order_moved(&cur, 0, 9), ["a", "b", "c", "d"]);
    }

    mod sidebar_props {
        use super::*;
        use proptest::prelude::*;
        use std::collections::HashSet;

        fn ids_pool() -> Vec<String> {
            (0..6).map(|i| format!("v{i}")).collect()
        }

        proptest! {
            #[test]
            fn sidebar_is_a_permutation_of_the_eligible_libraries_and_never_all_hidden(
                kinds in proptest::collection::vec(0u8..4, 0..6),
                order in proptest::collection::vec(0usize..8, 0..10),
                off_idx in proptest::collection::vec(0usize..8, 0..8),
            ) {
                let pool = ids_pool();
                let views: Vec<Item> = kinds
                    .iter()
                    .enumerate()
                    .map(|(i, k)| view(&pool[i], ["movies", "tvshows", "mixed", "music"][usize::from(*k)]))
                    .collect();
                let name = |i: usize| format!("v{}", i);
                let order: Vec<String> = order.into_iter().map(name).collect();
                let off: Vec<String> = off_idx.into_iter().map(name).collect();
                let got = sidebar_libraries(&views, &order, &off);
                let want: HashSet<String> = eligible(&views).into_iter().map(|l| l.id).collect();
                let have: Vec<String> = got.iter().map(|l| l.id.clone()).collect();
                prop_assert_eq!(have.len(), want.len());
                prop_assert_eq!(have.iter().cloned().collect::<HashSet<_>>(), want.clone());
                if !got.is_empty() {
                    prop_assert!(got.iter().any(|l| !l.hidden), "every library hidden");
                }
                // Moving a visible row keeps it a permutation and the hidden flags stay put.
                let shown = got.iter().filter(|l| !l.hidden).count();
                for from in 0..shown {
                    for to in 0..shown {
                        let moved = sidebar_order_moved(&got, from, to);
                        let mut a = moved.clone();
                        let mut b = have.clone();
                        a.sort();
                        b.sort();
                        prop_assert_eq!(a, b);
                        if from == to {
                            prop_assert_eq!(&moved, &have);
                        }
                    }
                }
                // Out of range: unchanged.
                prop_assert_eq!(sidebar_order_moved(&got, shown, 0), have.clone());
                prop_assert_eq!(sidebar_order_moved(&got, 0, shown), have);
            }
        }
    }
}
