//! The tile menu of Swift (`Shared/TileMenu.swift`, the same on every device) as the list of entries a long press or
//! right click opens, for Home, Library and the rails of the Detail page. The sheet itself is `browse::sheet`.

use crate::browse::SheetRow;
use crate::home::Form;
use swiftly_ui::Action;
use swiftly_ui::popover::{self, MenuItem};
use swiftly_vm::{Badge, MenuContext, Tile};

/// One entry of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// "Abspielen" / "Fortsetzen".
    Play,
    /// "Von vorn" (a begun film or episode, desktop).
    FromStart,
    /// "Zur Übersicht" (Continue Watching only).
    Overview,
    /// "Merken" / "Gemerkt".
    Remember,
    /// "Als gesehen markieren".
    Watched,
    /// "Als ungesehen markieren".
    Unwatched,
    /// "Laden" (touch).
    Load,
    /// "Abspielen auf …", a submenu of the devices in reach.
    PlayOn,
    /// "Gemeinsam schauen".
    Together,
    /// "Aus Weiterschauen entfernen".
    Remove,
    /// "Download entfernen" (an episode of the series page that lies on this device).
    Unload,
}

/// What of an episode lies on this device. Only the series page says so; everywhere else it is [`Stored::No`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stored {
    /// Nothing, or the page cannot remove it.
    #[default]
    No,
    /// The finished file, beside the server's own row.
    Here,
    /// The finished file, and the server gives no row: everything but playing and removing would ask it.
    Alone,
}

/// What the menu needs besides the tile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cx {
    /// The host's facts (download button, devices, SyncPlay, Continue Watching).
    pub host: MenuContext,
    /// The title is on the watchlist.
    pub favourite: bool,
    /// The copy on this device that "Download entfernen" would delete.
    pub stored: Stored,
}

fn kind(tile: Option<&Tile>) -> Option<&str> {
    tile.and_then(|t| t.facts.kind.as_deref())
}

/// `TileMenu.carries`: movies, series and episodes (an unknown kind counts as one).
pub fn carries(tile: Option<&Tile>) -> bool {
    kind(tile).is_none_or(|k| {
        ["movie", "series", "episode"]
            .iter()
            .any(|x| k.eq_ignore_ascii_case(x))
    })
}

fn is_series(tile: Option<&Tile>) -> bool {
    kind(tile).is_some_and(|k| k.eq_ignore_ascii_case("series"))
}

fn begun(tile: Option<&Tile>) -> bool {
    tile.is_some_and(|t| t.progress.is_some_and(|p| p > 0.0))
}

/// The entries in the order of `TileMenu.entries`. Windows and Linux show the list of the app on the Mac; the tv has no
/// "Laden". Only an entry that has an effect is listed, except for a series (partly watched) and a begun title.
pub fn entries(form: Form, cx: &Cx, tile: Option<&Tile>) -> Vec<Entry> {
    if !carries(tile) {
        return Vec::new();
    }
    let (series, begun) = (is_series(tile), begun(tile));
    let anew = form == Form::Desktop && !series && begun;
    if cx.stored == Stored::Alone {
        let mut v = vec![Entry::Play, Entry::Unload];
        if anew {
            v.insert(1, Entry::FromStart);
        }
        return v;
    }
    let episode = kind(tile).is_some_and(|k| k.eq_ignore_ascii_case("episode"));
    let watched = tile.is_some_and(|t| t.badges.contains(&Badge::Watched));
    let player = cx.host.in_player;
    let mut v = Vec::new();
    if !player {
        v.push(Entry::Play);
        if anew {
            v.push(Entry::FromStart);
        }
    }
    if cx.host.continue_watching {
        v.push(Entry::Overview);
    }
    if series || !watched {
        v.push(Entry::Watched);
    }
    if series || watched || begun {
        v.push(Entry::Unwatched);
    }
    // An episode is not kept on the watchlist, its series is.
    if !player && !episode {
        v.push(Entry::Remember);
    }
    if form != Form::Tv
        && !series
        && !player
        && cx.host.download_button
        && !cx.host.on_device
        && cx.stored == Stored::No
        && !tile.is_some_and(|t| crate::live::current().is_some_and(|w| w.on_device(&t.id)))
    {
        v.push(Entry::Load);
    }
    if !series && !player && !cx.host.play_on.is_empty() {
        v.push(Entry::PlayOn);
    }
    if !series && !player && cx.host.together {
        v.push(Entry::Together);
    }
    if cx.host.continue_watching {
        v.push(Entry::Remove);
    }
    if cx.stored == Stored::Here && !player {
        v.push(Entry::Unload);
    }
    v
}

/// The symbol in front of one entry (`TileMenu.entries`): play, info circle, check circle, crossed eye, bookmark (filled
/// when kept), the download arrow, TV, two people, minus circle.
pub fn icon(e: &Entry, cx: &Cx) -> &'static str {
    match e {
        Entry::Play => "play.fill",
        Entry::FromStart => "arrow-counter-clockwise",
        Entry::Overview => "info",
        Entry::Remember if cx.favourite => "bookmark-simple.fill",
        Entry::Remember => "bookmark-simple",
        Entry::Watched => "check-circle",
        Entry::Unwatched => "eye-slash",
        Entry::Load => "arrow-circle-down",
        Entry::PlayOn => "television",
        Entry::Together => "users",
        Entry::Remove => "minus-circle",
        Entry::Unload => "trash",
    }
}

/// The symbol of an entry of a title page's More menu (`DetailView.coreMenu` / `seriesMenu`: tv, gobackward,
/// arrow.counterclockwise.circle, person.2, arrow.clockwise, film, forward.end.alt, shuffle, checkmark.circle, the
/// download arrow; the ellipsis for the rest).
pub fn more_icon(kind: &swiftly_vm::MenuKind) -> &'static str {
    use swiftly_vm::MenuKind as K;
    match kind {
        K::PlayOn { .. } => "television",
        // The Mac draws `gobackward` and `arrow.counterclockwise.circle` with the same symbol (`IconMap.swift`).
        K::PlayFromStart | K::PlayEpisodeFromStart | K::ResetProgress => "arrow-counter-clockwise",
        K::Together => "users",
        K::RefreshMetadata => "arrow-clockwise",
        K::Trailer => "film-strip",
        K::NextEpisode => "skip-forward",
        K::Shuffle => "shuffle",
        K::MarkSeasonWatched { .. } | K::MarkWatched => "check-circle",
        K::MarkUnwatched => "eye-slash",
        K::Download => "arrow-circle-down",
        K::Play => "play.fill",
        K::Overview => "info",
        K::RemoveFromContinue => "minus-circle",
    }
}

/// The rows of a title page's More box (`moreActions` of `BrowseViews.swift` and `SeriesView.swift`): the trailer first, then
/// the core's entries (`menu:{i}`), then what Seerr offers (`SeerrTitleMenu.actions`). "Laden" is a field of the row, never
/// an entry here.
pub(crate) fn more_rows(core: &[swiftly_vm::MenuEntry]) -> Vec<popover::MenuEntry> {
    use swiftly_vm::MenuKind;
    let row = |action: &str, label: String, icon: &'static str| {
        MenuItem::new(Action::from(action), label).icon(icon)
    };
    let mut rows = Vec::new();
    // The core lists a series' trailer only while downloads are on; the page adds it otherwise.
    if !core.iter().any(|e| matches!(e.kind, MenuKind::Trailer)) {
        let icon = more_icon(&MenuKind::Trailer);
        rows.push(row("trailer", swiftly_l10n::t("Trailer"), icon));
    }
    rows.extend(
        core.iter()
            .enumerate()
            .map(|(i, e)| row(&format!("menu:{i}"), e.text.clone(), more_icon(&e.kind))),
    );
    // The core's title menu rule, told to the suite.
    if crate::desk::report_offered() {
        let label = swiftly_l10n::t("Problem melden");
        rows.push(row("report", label, "message-square-warning"));
    }
    if crate::desk::delete_offered() {
        let label = swiftly_l10n::t("Vom Server löschen");
        rows.push(row("delete", label, "trash").destructive());
    }
    rows.into_iter().map(popover::MenuEntry::Item).collect()
}

/// The wording of one entry (Swift catalog keys).
pub fn label(e: &Entry, cx: &Cx, tile: Option<&Tile>) -> &'static str {
    match e {
        Entry::Play if !is_series(tile) && begun(tile) => swiftly_l10n::tr("Fortsetzen"),
        Entry::Play => swiftly_l10n::tr("Abspielen"),
        Entry::FromStart => swiftly_l10n::tr("Von vorn"),
        Entry::Overview => swiftly_l10n::tr("Zur Übersicht"),
        Entry::Remember if cx.favourite => swiftly_l10n::tr("Gemerkt"),
        Entry::Remember => swiftly_l10n::tr("Merken"),
        Entry::Watched => swiftly_l10n::tr("Als gesehen markieren"),
        Entry::Unwatched => swiftly_l10n::tr("Als ungesehen markieren"),
        Entry::Load => swiftly_l10n::tr("Laden"),
        Entry::PlayOn => swiftly_l10n::tr("Abspielen auf \u{2026}"),
        Entry::Together => swiftly_l10n::tr("Gemeinsam schauen"),
        Entry::Remove => swiftly_l10n::tr("Aus Weiterschauen entfernen"),
        Entry::Unload => swiftly_l10n::tr("Download entfernen"),
    }
}

/// The sheet rows of the menu.
pub fn rows(form: Form, cx: &Cx, tile: Option<&Tile>) -> Vec<SheetRow> {
    rows_of(&entries(form, cx, tile), cx, tile)
}

/// The sheet rows of a list of entries that was computed once (a sheet that is open carries out the very entries it
/// shows).
pub fn rows_of(entries: &[Entry], cx: &Cx, tile: Option<&Tile>) -> Vec<SheetRow> {
    entries
        .iter()
        .map(|e| SheetRow {
            label: label(e, cx, tile).into(),
            selected: false,
        })
        .collect()
}

/// What a Home request "Remember:<id>:<on|off>" asks for as the menu context's `favourite`: `off` is what the row
/// "Gemerkt" sends (the title is on the watchlist), `on` what "Merken" sends. A request without the flag falls
/// back to the tile as it is now.
pub fn favourite_of_request(flag: Option<&str>, tile: &Tile) -> bool {
    match flag {
        Some("off") => true,
        Some("on") => false,
        _ => tile.badges.contains(&Badge::Favorite),
    }
}

/// The rows of the "Abspielen auf …" submenu: the device names.
pub fn device_rows(cx: &Cx) -> Vec<SheetRow> {
    cx.host
        .play_on
        .iter()
        .map(|(_, name)| SheetRow {
            label: name.clone(),
            selected: false,
        })
        .collect()
}

/// The menu context of the demo host: a TV in reach, SyncPlay allowed, downloads on.
pub fn demo_cx(continue_watching: bool) -> Cx {
    Cx {
        host: MenuContext {
            download_button: true,
            on_device: false,
            play_on: vec![("tv-1".into(), "Wohnzimmer".into())],
            together: true,
            continue_watching,
            in_player: false,
        },
        favourite: false,
        stored: Stored::No,
    }
}

/// The menu context of a tile on a title page: the real one when the app is signed in (the tile's own favourite mark,
/// the devices in reach and watching together), the demo host's otherwise.
pub fn context_for(tile: Option<&Tile>) -> Cx {
    let Some(w) = crate::live::current() else {
        return demo_cx(false);
    };
    Cx {
        host: live_host(&w, false),
        favourite: tile.is_some_and(|t| t.badges.contains(&Badge::Favorite)),
        stored: Stored::No,
    }
}

/// The devices in reach and whether watching together is open to this account, from the hub of the signed-in app. The
/// More menus of the title pages send it to their view models (the Mac's `DetailCore.send(options:)`).
pub(crate) fn live_host(w: &crate::live::Wiring, continue_watching: bool) -> MenuContext {
    let (play_on, together) = w
        .together()
        .map_or((Vec::new(), false), |h| (h.play_targets(), h.may_create()));
    // The right is asked once; until the answer is here an unknown right counts as allowed (`DownloadPermission`).
    w.ask_download_right();
    MenuContext {
        play_on,
        together,
        continue_watching,
        download_button: w.download_button(),
        ..MenuContext::default()
    }
}

/// The menu context of a tile on Home or in a library: the real one when the app is signed in, the demo host's
/// otherwise. `continue_watching`: the tile sits in the "Weiterschauen" rail.
pub fn rail_cx(continue_watching: bool, favourite: bool) -> Cx {
    let Some(w) = crate::live::current() else {
        let mut c = demo_cx(continue_watching);
        c.favourite = favourite;
        return c;
    };
    Cx {
        host: live_host(&w, continue_watching),
        favourite,
        stored: Stored::No,
    }
}

/// What the host does after a pick of the tile menu on a title page (`TileMenu`).
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Start this title (`controls.launch`): from the resume point (`since` < 0) or from the start.
    Play(crate::live_play::PlayRequest),
    /// Open the page of this tile (`navigator.openIt(.title)`; an episode leads to its series).
    Open,
    /// The server write was sent; the lists around reload.
    Wrote,
    /// Nothing to do here.
    Nothing,
}

type Writers = Vec<swiftly_vm::DetailVm<crate::net::AppTransport>>;

thread_local! {
    /// The view models of the writes the server has not answered yet, from whichever menu they came.
    static WRITERS: std::cell::RefCell<Writers> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Drops the view models of the writes that have finished (the list holds the ones in flight, nothing else) and says how
/// many those were.
fn prune(keep: &mut Writers) -> usize {
    let before = keep.len();
    keep.retain(swiftly_vm::DetailVm::busy);
    before - keep.len()
}

/// Once a frame: the pages load again for the writes the server has answered since. Not when the write goes out: the
/// answer of that load could be older than the write, and the page kept the old mark (F-129).
pub fn pump_writes() {
    if WRITERS.with(|w| prune(&mut w.borrow_mut())) > 0 {
        crate::desk::note_list_change();
    }
}

/// Whether a write is still waiting for its answer.
pub fn writing() -> bool {
    WRITERS.with(|w| !w.borrow().is_empty())
}

fn hold(vm: swiftly_vm::DetailVm<crate::net::AppTransport>) {
    WRITERS.with(|w| w.borrow_mut().push(vm));
}

/// Carries out one entry for `tile`. The writes are the core's: a `DetailVm` over the tile sends the same
/// `SetWatched` / `SetWatchlist` the Mac's `model.setWatched` / `setWatchlist` run; the view model is kept until the
/// server has answered ([`pump_writes`]).
pub fn run(e: &Entry, tile: &Tile, cx: &Cx) -> Outcome {
    let write = |intent: swiftly_vm::DetailIntent| {
        let Some(w) = crate::live::current() else {
            return Outcome::Nothing;
        };
        if let Ok(vm) = swiftly_vm::DetailVm::new(
            std::sync::Arc::clone(&w.core.net),
            w.core.host(),
            w.stand_in(&tile.id, &tile.title),
            Some(w.account.clone()),
        ) {
            vm.send(intent);
            hold(vm);
            Outcome::Wrote
        } else {
            Outcome::Nothing
        }
    };
    let play = |since: f64| {
        Outcome::Play(crate::live_play::PlayRequest {
            item_id: tile.id.clone(),
            since,
            source_id: None,
        })
    };
    match e {
        // A series starts at its next episode (`live_play::episode_of_series`).
        Entry::Play => play(-1.0),
        Entry::FromStart => play(0.0),
        Entry::Overview => Outcome::Open,
        Entry::Watched => write(swiftly_vm::DetailIntent::SetWatched { on: true }),
        Entry::Unwatched => write(swiftly_vm::DetailIntent::SetWatched { on: false }),
        Entry::Remember => write(swiftly_vm::DetailIntent::SetWatchlist { on: !cx.favourite }),
        Entry::Load | Entry::PlayOn | Entry::Together | Entry::Remove | Entry::Unload => {
            Outcome::Nothing
        }
    }
}

/// The entry a shortcut command of an open tile menu stands for: Ctrl+D and Ctrl+Shift+G work while the menu is open,
/// the rows do not name them.
pub fn shortcut_entry(command: &str) -> Option<Entry> {
    match command {
        "tile.remember" => Some(Entry::Remember),
        "tile.watched" => Some(Entry::Watched),
        _ => None,
    }
}

/// The popover rows of the tile menu at the pointer: the entries of [`entries`], `tmenu:{i}` as their actions.
pub fn pop_items(form: Form, cx: &Cx, tile: Option<&Tile>) -> Vec<swiftly_ui::popover::MenuEntry> {
    let entries = entries(form, cx, tile);
    match tile {
        Some(t) => crate::desk::tile_rows(&entries, t, cx, "tmenu:"),
        None => entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                swiftly_ui::popover::MenuEntry::Item(
                    swiftly_ui::popover::MenuItem::new(
                        swiftly_ui::Action::from(format!("tmenu:{i}").as_str()),
                        label(e, cx, tile),
                    )
                    .icon(icon(e, cx)),
                )
            })
            .collect(),
    }
}

#[cfg(test)]
mod round2_tests {
    use super::*;
    use swiftly_ui::popover::MenuEntry;

    #[test]
    fn the_rows_name_no_shortcuts_and_none_is_red() {
        let tile = Tile {
            id: "m1".into(),
            row_key: "m1".into(),
            title: "Nordlicht".into(),
            subtitle: None,
            progress: None,
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: swiftly_vm::TileFacts {
                kind: Some("Movie".into()),
                ..swiftly_vm::TileFacts::default()
            },
        };
        // `TileMenu.entries`: plain buttons with a symbol, no `keyboardShortcut`, no `role: .destructive`.
        let rows = pop_items(Form::Desktop, &demo_cx(true), Some(&tile));
        assert!(rows.len() > 5);
        for r in rows {
            let MenuEntry::Item(i) = r else {
                panic!("a line between the rows");
            };
            assert_eq!(i.shortcut, None, "{}", i.label);
            assert!(!i.destructive, "{}", i.label);
        }
    }

    pub(super) fn tile_for_test() -> Tile {
        Tile {
            id: "m1".into(),
            row_key: "m1".into(),
            title: "Nordlicht".into(),
            subtitle: None,
            progress: Some(0.4),
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: swiftly_vm::TileFacts {
                kind: Some("Movie".into()),
                ..swiftly_vm::TileFacts::default()
            },
        }
    }

    #[test]
    fn every_tile_menu_row_and_more_menu_entry_carries_a_symbol_that_exists() {
        use swiftly_vm::MenuKind as K;
        let mut cx = demo_cx(true);
        for favourite in [false, true] {
            cx.favourite = favourite;
            for e in [
                Entry::Play,
                Entry::FromStart,
                Entry::Overview,
                Entry::Remember,
                Entry::Watched,
                Entry::Unwatched,
                Entry::Load,
                Entry::PlayOn,
                Entry::Together,
                Entry::Remove,
                Entry::Unload,
            ] {
                assert!(
                    swiftly_ui::icons::path_data(icon(&e, &cx)).is_some(),
                    "{e:?} has no drawn symbol"
                );
            }
        }
        cx.favourite = true;
        assert_eq!(icon(&Entry::Remember, &cx), "bookmark-simple.fill");
        for k in [
            K::Play,
            K::PlayFromStart,
            K::Overview,
            K::MarkWatched,
            K::MarkUnwatched,
            K::Download,
            K::PlayOn {
                id: String::new(),
                name: String::new(),
            },
            K::Together,
            K::RemoveFromContinue,
            K::ResetProgress,
            K::RefreshMetadata,
            K::PlayEpisodeFromStart,
            K::NextEpisode,
            K::Shuffle,
            K::MarkSeasonWatched {
                name: String::new(),
            },
            K::Trailer,
        ] {
            assert!(
                swiftly_ui::icons::path_data(more_icon(&k)).is_some(),
                "{k:?} has no drawn symbol"
            );
        }
        let rows = pop_items(Form::Desktop, &cx, Some(&tile_for_test()));
        assert!(!rows.is_empty());
        for r in rows {
            if let swiftly_ui::popover::MenuEntry::Item(i) = r {
                assert!(i.icon.is_some(), "{} has no symbol", i.label);
            }
        }
    }
}

#[cfg(test)]
mod download_entry_tests {
    use super::*;

    fn tile(kind: &str) -> Tile {
        Tile {
            id: "t1".into(),
            row_key: "t1".into(),
            title: "Titel".into(),
            subtitle: None,
            progress: None,
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: swiftly_vm::TileFacts {
                kind: Some(kind.into()),
                ..swiftly_vm::TileFacts::default()
            },
        }
    }

    fn has_load(form: Form, cx: &Cx, kind: &str) -> bool {
        entries(form, cx, Some(&tile(kind))).contains(&Entry::Load)
    }

    #[test]
    fn the_right_click_menu_offers_laden_for_films_and_episodes_that_can_be_downloaded() {
        let cx = demo_cx(false);
        assert!(has_load(Form::Desktop, &cx, "Movie"));
        assert!(has_load(Form::Desktop, &cx, "Episode"));
        // A series has no single file; the tv menu never had the entry.
        assert!(!has_load(Form::Desktop, &cx, "Series"));
        assert!(!has_load(Form::Tv, &cx, "Movie"));
        // No download button (switch off or the account may not download), a copy on the device or queued, the player.
        let mut off = demo_cx(false);
        off.host.download_button = false;
        assert!(!has_load(Form::Desktop, &off, "Movie"));
        let mut on_device = demo_cx(false);
        on_device.host.on_device = true;
        assert!(!has_load(Form::Desktop, &on_device, "Movie"));
        let mut player = demo_cx(false);
        player.host.in_player = true;
        assert!(!has_load(Form::Desktop, &player, "Movie"));
    }

    /// F-591: a loaded episode offers to remove its file, last and in red, and no second "Laden". Without the server's row
    /// only what needs no server is left.
    #[test]
    fn a_loaded_episode_offers_to_remove_its_download() {
        let t = tile("Episode");
        let mut cx = demo_cx(false);
        assert!(!entries(Form::Desktop, &cx, Some(&t)).contains(&Entry::Unload));
        cx.stored = Stored::Here;
        let list = entries(Form::Desktop, &cx, Some(&t));
        assert_eq!(list.last(), Some(&Entry::Unload), "{list:?}");
        assert!(!list.contains(&Entry::Load), "{list:?}");
        let rows = pop_items(Form::Desktop, &cx, Some(&t));
        let Some(popover::MenuEntry::Item(row)) = rows.last() else {
            panic!("no row");
        };
        assert_eq!(row.label, "Download entfernen");
        assert!(row.destructive);
        cx.stored = Stored::Alone;
        assert_eq!(
            entries(Form::Desktop, &cx, Some(&t)),
            [Entry::Play, Entry::Unload]
        );
    }

    #[test]
    fn a_picked_laden_reaches_the_suite_once_in_order() {
        let _ = crate::desk::take_download_requests();
        crate::desk::request_download("a");
        crate::desk::request_download("b");
        assert_eq!(crate::desk::take_download_requests(), ["a", "b"]);
        assert!(crate::desk::take_download_requests().is_empty());
    }
}

#[cfg(test)]
mod writers_tests {
    use super::*;
    use swiftly_vm::{DetailIntent, DetailVm};

    fn writer(server: swiftly_net::MockTransport) -> DetailVm<crate::net::AppTransport> {
        let item = serde_json::from_value(serde_json::json!({
            "Id": "m1", "Name": "Nordlicht", "Type": "Movie"
        }))
        .unwrap();
        DetailVm::new(
            std::sync::Arc::new(crate::net::AppTransport::Mock(server)),
            crate::home_data::scripted_host(),
            item,
            Some(crate::home_data::account()),
        )
        .unwrap()
    }

    #[test]
    fn the_writers_list_shrinks_once_the_requests_have_finished() {
        let mut keep = Vec::new();
        for _ in 0..5 {
            let vm = writer(swiftly_net::MockTransport::new());
            vm.send(DetailIntent::SetWatched { on: true });
            keep.push(vm);
        }
        assert_eq!(keep.len(), 5);
        let began = std::time::Instant::now();
        while keep.iter().any(DetailVm::busy) && began.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        prune(&mut keep);
        assert!(keep.is_empty(), "the answered writes are dropped");
    }

    #[test]
    fn a_write_still_in_flight_is_kept() {
        // The server never answers in time for this check: the request is held by a transport that blocks.
        struct Stuck(std::sync::Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>);
        impl crate::net::HostHttp for Stuck {
            fn send(
                &self,
                _request: swiftly_net::HttpRequest,
            ) -> Result<swiftly_net::HttpResponse, swiftly_net::ErrorKind> {
                let (open, bell) = &*self.0;
                let mut open = open.lock().unwrap();
                while !*open {
                    open = bell.wait(open).unwrap();
                }
                Ok(swiftly_net::HttpResponse::new(200, "{}"))
            }
        }
        let gate = std::sync::Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let transport = crate::net::AppTransport::Host(
            std::sync::Arc::new(Stuck(std::sync::Arc::clone(&gate))),
            runtime.handle().clone(),
        );
        let item = serde_json::from_value(serde_json::json!({
            "Id": "m1", "Name": "Nordlicht", "Type": "Movie"
        }))
        .unwrap();
        let vm = DetailVm::new(
            std::sync::Arc::new(transport),
            crate::home_data::scripted_host(),
            item,
            Some(crate::home_data::account()),
        )
        .unwrap();
        vm.send(DetailIntent::SetWatched { on: true });
        hold(vm);
        let before = crate::desk::list_changes();
        std::thread::sleep(std::time::Duration::from_millis(100));
        pump_writes();
        assert!(writing(), "a request in flight keeps its view model");
        // F-129: a page that loaded again now would get the answer from before the write.
        assert_eq!(crate::desk::list_changes(), before, "nothing to load yet");
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        let began = std::time::Instant::now();
        while writing() && began.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            pump_writes();
        }
        assert!(!writing());
        assert_eq!(
            crate::desk::list_changes(),
            before + 1,
            "the pages load once"
        );
        runtime.shutdown_background();
    }

    #[test]
    fn the_remember_flag_is_what_the_row_said() {
        let mut tile = Tile {
            id: "m1".into(),
            row_key: "m1".into(),
            title: "Nordlicht".into(),
            subtitle: None,
            progress: None,
            image: None,
            badges: vec![Badge::Favorite],
            remaining: None,
            facts: swiftly_vm::TileFacts::default(),
        };
        // The row said "Merken" while the title was not on the list; the title was put on it meanwhile: still "on".
        assert!(!favourite_of_request(Some("on"), &tile));
        assert!(favourite_of_request(Some("off"), &tile));
        assert!(favourite_of_request(None, &tile));
        tile.badges.clear();
        assert!(!favourite_of_request(None, &tile));
    }

    /// The More box of a title page against the Mac's `moreActions`: order, words, symbols, no "Laden".
    #[test]
    fn the_more_box_lists_what_the_mac_lists() {
        use swiftly_vm::{MenuEntry, MenuKind};
        let entry = |kind: MenuKind, text: &str| MenuEntry {
            kind,
            text: text.into(),
        };
        let seen = |core: &[MenuEntry]| -> Vec<(String, &'static str, bool)> {
            more_rows(core)
                .into_iter()
                .filter_map(|r| match r {
                    popover::MenuEntry::Item(i) => Some((i.label, i.icon?, i.destructive)),
                    popover::MenuEntry::Separator => None,
                })
                .collect()
        };
        let film = [
            entry(MenuKind::PlayFromStart, "Von vorn abspielen"),
            entry(MenuKind::ResetProgress, "Fortschritt zurücksetzen"),
            entry(MenuKind::Together, "Gemeinsam schauen"),
            entry(MenuKind::RefreshMetadata, "Metadaten neu einlesen"),
        ];
        crate::desk::set_report_offered(true);
        crate::desk::set_delete_offered(true);
        let rows = seen(&film);
        crate::desk::set_report_offered(false);
        crate::desk::set_delete_offered(false);
        let want = [
            ("Trailer", "film-strip", false),
            ("Von vorn abspielen", "arrow-counter-clockwise", false),
            ("Fortschritt zurücksetzen", "arrow-counter-clockwise", false),
            ("Gemeinsam schauen", "users", false),
            ("Metadaten neu einlesen", "arrow-clockwise", false),
            ("Problem melden", "message-square-warning", false),
            ("Vom Server löschen", "trash", true),
        ];
        assert_eq!(rows, want.map(|(l, i, d)| (l.to_owned(), i, d)));
        // A series: the trailer stands once, whether the core lists it (downloads on) or not.
        let shuffle = entry(MenuKind::Shuffle, "Zufällig abspielen");
        let with = [entry(MenuKind::Trailer, "Trailer"), shuffle.clone()];
        assert_eq!(seen(&with), seen(&[shuffle]));
    }

    #[test]
    fn report_and_delete_stay_out_of_the_tile_menu_also_where_seerr_offers_them() {
        // They live in the More menu of the title's page; `TileMenu.entries` has neither.
        let tile = super::round2_tests::tile_for_test();
        crate::desk::set_report_offered(true);
        crate::desk::set_delete_offered(true);
        let c = demo_cx(true);
        let labels: Vec<&str> = entries(Form::Desktop, &c, Some(&tile))
            .iter()
            .map(|e| label(e, &c, Some(&tile)))
            .collect();
        crate::desk::set_report_offered(false);
        crate::desk::set_delete_offered(false);
        assert!(!labels.contains(&"Problem melden"), "{labels:?}");
        assert!(!labels.contains(&"Vom Server löschen"), "{labels:?}");
    }
}

/// One rule per entry, against `Shared/TileMenu.swift`: the entries, their order and their conditions on the desktop form.
#[cfg(test)]
mod mac_rule_tests {
    use super::*;

    fn tile(kind: &str, progress: Option<f32>, watched: bool, series_id: Option<&str>) -> Tile {
        Tile {
            id: "t1".into(),
            row_key: "t1".into(),
            title: "Titel".into(),
            subtitle: None,
            progress,
            image: None,
            badges: if watched {
                vec![Badge::Watched]
            } else {
                Vec::new()
            },
            remaining: None,
            facts: swiftly_vm::TileFacts {
                kind: Some(kind.into()),
                series_id: series_id.map(Into::into),
                ..swiftly_vm::TileFacts::default()
            },
        }
    }

    fn list(cx: &Cx, t: &Tile) -> Vec<Entry> {
        entries(Form::Desktop, cx, Some(t))
    }

    fn cx(cw: bool) -> Cx {
        let mut c = demo_cx(cw);
        c.host.download_button = false;
        c
    }

    #[test]
    fn a_film_in_weiterschauen_has_the_macs_entries_in_the_macs_order() {
        let t = tile("Movie", Some(0.4), false, None);
        assert_eq!(
            list(&cx(true), &t),
            vec![
                Entry::Play,
                Entry::FromStart,
                Entry::Overview,
                Entry::Watched,
                Entry::Unwatched,
                Entry::Remember,
                Entry::PlayOn,
                Entry::Together,
                Entry::Remove,
            ]
        );
        assert_eq!(label(&Entry::Play, &cx(true), Some(&t)), "Fortsetzen");
    }

    /// F-596: a begun film or episode can start again, by right click; nothing else offers it.
    #[test]
    fn a_begun_title_can_start_again() {
        let begun = tile("Episode", Some(0.4), false, Some("s"));
        let c = cx(false);
        assert_eq!(list(&c, &begun)[..2], [Entry::Play, Entry::FromStart]);
        assert_eq!(label(&Entry::FromStart, &c, Some(&begun)), "Von vorn");
        assert!(matches!(
            run(&Entry::FromStart, &begun, &c),
            Outcome::Play(r) if r.item_id == "t1" && r.since == 0.0
        ));
        let none = |c: &Cx, t: &Tile| !list(c, t).contains(&Entry::FromStart);
        assert!(none(&c, &tile("Movie", None, false, None)));
        assert!(none(&c, &tile("Series", Some(0.2), false, None)));
        let mut player = cx(false);
        player.host.in_player = true;
        assert!(none(&player, &begun));
        assert!(!entries(Form::Touch, &c, Some(&begun)).contains(&Entry::FromStart));
        // Without the server the file on this device starts again too.
        let mut alone = cx(false);
        alone.stored = Stored::Alone;
        assert_eq!(
            list(&alone, &begun),
            [Entry::Play, Entry::FromStart, Entry::Unload]
        );
    }

    #[test]
    fn overview_and_remove_come_only_from_the_weiterschauen_rail() {
        let t = tile("Movie", None, false, None);
        let rail = list(&cx(false), &t);
        assert!(!rail.contains(&Entry::Overview) && !rail.contains(&Entry::Remove));
        let cw = list(&cx(true), &t);
        assert!(cw.contains(&Entry::Overview) && cw.last() == Some(&Entry::Remove));
        // "Zur Übersicht" sits right after the play entries, "Aus Weiterschauen entfernen" is last.
        let at = |e: Entry| cw.iter().position(|x| *x == e).unwrap();
        assert_eq!(at(Entry::Overview), at(Entry::Play) + 1);
    }

    #[test]
    fn watched_and_unwatched_are_offered_only_where_they_have_an_effect() {
        let fresh = list(&cx(false), &tile("Movie", None, false, None));
        assert!(fresh.contains(&Entry::Watched) && !fresh.contains(&Entry::Unwatched));
        let seen = list(&cx(false), &tile("Movie", None, true, None));
        assert!(!seen.contains(&Entry::Watched) && seen.contains(&Entry::Unwatched));
        // Begun counts as unwatched-able, a series carries both.
        let begun = list(&cx(false), &tile("Movie", Some(0.3), false, None));
        assert!(begun.contains(&Entry::Watched) && begun.contains(&Entry::Unwatched));
        let series = list(&cx(false), &tile("Series", None, true, None));
        assert!(series.contains(&Entry::Watched) && series.contains(&Entry::Unwatched));
    }

    #[test]
    fn remember_is_for_films_and_series_and_flips_its_wording() {
        let t = tile("Movie", None, false, None);
        let mut c = cx(false);
        assert!(list(&c, &t).contains(&Entry::Remember));
        assert_eq!(label(&Entry::Remember, &c, Some(&t)), "Merken");
        c.favourite = true;
        assert_eq!(label(&Entry::Remember, &c, Some(&t)), "Gemerkt");
        assert!(list(&c, &tile("Series", None, false, None)).contains(&Entry::Remember));
        assert!(!list(&c, &tile("Episode", None, false, Some("s"))).contains(&Entry::Remember));
    }

    #[test]
    fn play_on_needs_a_device_in_reach_and_no_series() {
        let t = tile("Movie", None, false, None);
        let mut c = cx(false);
        assert!(list(&c, &t).contains(&Entry::PlayOn));
        assert!(!list(&c, &tile("Series", None, false, None)).contains(&Entry::PlayOn));
        c.host.play_on.clear();
        assert!(!list(&c, &t).contains(&Entry::PlayOn));
    }

    #[test]
    fn watch_together_needs_the_right_and_no_series() {
        let t = tile("Episode", None, false, Some("s"));
        let mut c = cx(false);
        assert!(list(&c, &t).contains(&Entry::Together));
        assert!(!list(&c, &tile("Series", None, false, None)).contains(&Entry::Together));
        c.host.together = false;
        assert!(!list(&c, &t).contains(&Entry::Together));
    }

    #[test]
    fn the_player_menu_has_only_the_watched_entries() {
        let mut c = cx(false);
        c.host.in_player = true;
        let t = tile("Episode", Some(0.5), false, Some("s"));
        assert_eq!(list(&c, &t), vec![Entry::Watched, Entry::Unwatched]);
    }

    #[test]
    fn other_kinds_get_no_menu() {
        assert!(
            entries(
                Form::Desktop,
                &cx(false),
                Some(&tile("Person", None, false, None))
            )
            .is_empty()
        );
    }

    #[test]
    fn the_picks_navigate_remove_or_hand_off() {
        let t = tile("Episode", None, false, Some("s"));
        let c = cx(true);
        // "Zur Übersicht" opens the page (an episode leads to its series).
        assert_eq!(run(&Entry::Overview, &t, &c), Outcome::Open);
        // "Abspielen" starts from the resume point, a series at its next episode.
        assert!(matches!(run(&Entry::Play, &t, &c), Outcome::Play(r) if r.since < 0.0));
        let series = tile("Series", None, false, None);
        assert!(matches!(run(&Entry::Play, &series, &c), Outcome::Play(r) if r.item_id == "t1"));
    }

    #[test]
    fn the_shortcut_commands_stand_for_the_macs_rows() {
        assert_eq!(shortcut_entry("tile.remember"), Some(Entry::Remember));
        assert_eq!(shortcut_entry("tile.watched"), Some(Entry::Watched));
        assert_eq!(shortcut_entry("tile.info"), None);
        assert_eq!(shortcut_entry("cmd.back"), None);
    }

    #[test]
    fn a_shortcut_chooses_its_row_of_the_open_menu_once() {
        use swiftly_layout::Point;
        let t = tile("Movie", None, false, None);
        let c = cx(false);
        let mut menu = crate::desk::TileMenu::default();
        // Closed: nothing happens.
        assert_eq!(menu.pick_entry(&Entry::Watched), None);
        assert!(menu.open(&t, &c, Point::new(10.0, 10.0), false));
        let want = entries(Form::Desktop, &c, Some(&t))
            .iter()
            .position(|e| *e == Entry::Watched)
            .unwrap();
        assert_eq!(
            menu.pick_entry(&Entry::Watched),
            Some(crate::desk::Pick::Row("t1".into(), want))
        );
        // The pick closed it; a second press does nothing.
        assert!(!menu.is_open());
        assert_eq!(menu.pick_entry(&Entry::Watched), None);
        // A row the menu does not have: no pick, the menu stays.
        assert!(menu.open(&t, &c, Point::new(10.0, 10.0), false));
        assert_eq!(menu.pick_entry(&Entry::Remove), None);
        assert!(menu.is_open());
    }
}
