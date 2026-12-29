//! The Library grid screen (Movies, Series, one genre) of the shared Rust UI, drawn from `LibraryVm` parts for `touch`,
//! `desktop` and `tv`. Differences from the Swift screens are noted in the code.

use crate::browse::{self, Art, Grid, Metrics, Scenario, SheetRow};
use crate::home::{Bar, Form, TABS, empty_state, fill_frame, ins};
use crate::hub::HubSlotExt;
use crate::letter_strip::{self, Strip, StripPart};
use crate::load_panel::{self, LoadSpec};
use crate::net::AppTransport;
use crate::tile_menu::{self, Cx as TCx, Entry};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens::touch;
use swiftly_design::tokens_generated::color;
use swiftly_design::tokens_generated::desktop as dsk;
use swiftly_layout::{Align, Alignment, Axis, Size};
use swiftly_library::library_filter::Sorting;
use swiftly_library::{
    FilterChoice, LibraryFilter, MemoryKeyValue, RememberGenre, SheetLine, ShelfSource, SortingExt,
};
use swiftly_render::{Color, DrawList, RgbaImage};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::popover::{MenuEntry, MenuItem};
use swiftly_ui::{Action, Cx, Env, Node, Ui, UiEvent};
use swiftly_vm::{
    GridPart, LibraryIntent, LibraryList, LibrarySpec, LibraryStatus, LibraryStatusPart, LibraryVm,
    Tile, TileRequest,
};

thread_local! {
    /// `ScrollRemember.state`: scroll offsets of library pages, kept while the page is gone (Detail on top, bar switch).
    static REMEMBER: RefCell<HashMap<String, f64>> = RefCell::new(HashMap::new());
}

/// When a list asks for its next page (`ListEnd` on Apple): once per tile at its end. A list that is complete or is being
/// read again forgets what it asked for: afterwards the same tile may ask once more, or the grey tiles behind it would
/// stay for ever. So does one whose page came without a new title: the pages behind it are still to come.
#[derive(Default)]
pub(crate) struct ListEnd {
    /// The tile it asked for, and the version of the status before the page came.
    asked: Option<(String, u64)>,
    /// The page asked for failed. A reload takes that mark away, also one that began and ended between two frames.
    failed: bool,
}

impl ListEnd {
    /// Whether to ask now; `tile` is the one at the end of what is shown, if there is one. To be called on every frame.
    pub(crate) fn asks(&mut self, status: &LibraryStatusPart, tile: Option<&str>) -> bool {
        let read_again = status.refreshing || (self.failed && !status.load_more_failed);
        self.failed = status.load_more_failed;
        if !status.more_available || read_again {
            self.asked = None;
        }
        if !status.more_available || status.refreshing {
            return false;
        }
        let Some(tile) = tile else { return false };
        let waits = |(asked, version): &(String, u64)| {
            asked == tile && (*version == status.version || status.load_more_failed)
        };
        if status.loading_more || self.asked.as_ref().is_some_and(waits) {
            return false;
        }
        self.asked = Some((tile.to_owned(), status.version));
        // The new attempt takes the mark away too.
        self.failed = false;
        true
    }
}

/// The sort orders in the menu (`Sorting.allCases`) and their labels.
pub const SORTINGS: [(Sorting, &str); 4] = [
    (Sorting::Name, "Nach Name"),
    (Sorting::Latest, "Zuletzt"),
    (Sorting::Rating, "Bewertung"),
    (Sorting::Erscheinung, "Jahr"),
];
/// The rows of the sort menu (`SortEntry.all`): the orders as `{order}{i}`, and under "Reihenfolge" the two directions as
/// `{turn}0` (ascending) and `{turn}1`.
pub(crate) fn sort_menu(status: &LibraryStatusPart, order: &str, turn: &str) -> Vec<MenuEntry> {
    let row = |action: String, label: &'static str, on: bool| {
        let item = MenuItem::new(Action::from(action.as_str()), label);
        MenuEntry::Item(item.checked(on))
    };
    let mut rows: Vec<MenuEntry> = SORTINGS
        .iter()
        .enumerate()
        .map(|(i, (s, l))| {
            row(
                format!("{order}{i}"),
                swiftly_l10n::tr(l),
                *s == status.sorting,
            )
        })
        .collect();
    rows.extend([
        heading_row(swiftly_l10n::tr("Reihenfolge")),
        row(
            format!("{turn}0"),
            swiftly_l10n::tr("Aufsteigend"),
            !status.descending,
        ),
        row(
            format!("{turn}1"),
            swiftly_l10n::tr("Absteigend"),
            status.descending,
        ),
    ]);
    rows
}
/// A quiet heading inside a choice ("Reihenfolge", "Bibliotheken").
fn heading_row(label: &str) -> MenuEntry {
    MenuEntry::Item(MenuItem::new(Action::from("lib.heading"), label).disabled())
}

/// The filters in the menu (`LibraryFilter.allCases`) and their labels.
pub const FILTERS: [(LibraryFilter, &str); 4] = [
    (LibraryFilter::All, "Alle"),
    (LibraryFilter::Begun, "Angefangen"),
    (LibraryFilter::Watchlist, "Merkliste"),
    (LibraryFilter::Unwatched, "Ungesehen"),
];

/// The status filters a list offers (`LibraryFilter.offered`): the shows have no "Ungesehen", and "Merkliste" is there only
/// while the watchlist is switched on.
pub(crate) fn offered_filters(shows: bool, watchlist: bool) -> Vec<LibraryFilter> {
    let all: Vec<LibraryFilter> = LibraryFilter::ALL
        .into_iter()
        .filter(|f| !shows || *f != LibraryFilter::Unwatched)
        .collect();
    LibraryFilter::offered(&all, watchlist)
}

/// Whether the watchlist is switched on (the demo has it).
pub(crate) fn watchlist_on() -> bool {
    crate::live::current().is_none_or(|w| w.watchlist_shown())
}

/// The kinds of the Merkliste pill (`RememberGenre.allCases`) and their labels.
pub const KINDS: [(RememberGenre, &str); 3] = [
    (RememberGenre::All, "Alle"),
    (RememberGenre::Movies, "Filme"),
    (RememberGenre::SeriesList, "Serien"),
];

/// What the page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The movies of the library (tab "Filme").
    Movies,
    /// The series (tab "Serien").
    Series,
    /// One genre page, titled with the genre.
    Genre(String),
    /// The watchlist ("Merkliste"): the movies grid on its own page with the watchlist filter.
    Watchlist,
}

impl Kind {
    fn title(&self) -> &str {
        match self {
            Kind::Movies => swiftly_l10n::tr("Filme"),
            Kind::Series => swiftly_l10n::tr("Serien"),
            Kind::Genre(g) => g,
            Kind::Watchlist => swiftly_l10n::tr("Merkliste"),
        }
    }
    fn tab(&self) -> usize {
        match self {
            Kind::Watchlist => 4,
            _ => {
                usize::from(!matches!(self, Kind::Movies)) + 1
                    - usize::from(matches!(self, Kind::Genre(_)))
            }
        }
    }
}

/// The open sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Open {
    None,
    Sort,
    Filter,
    /// The kind pill of the Merkliste (Alle, Filme, Serien).
    Kind,
    Menu(String),
    /// The title menu: libraries, collections, playlists.
    Section,
    /// "Abspielen auf …" of a tile.
    Devices(String),
    /// The download sheet of a tile.
    Load(String),
}

/// What the filter pill and the filter sheet show: all of it comes from the core (`FilterSheet`), the screen only
/// draws it and hands a line's `choice` back to `LibraryVm::pick`.
#[derive(Clone, Debug, Default, PartialEq)]
struct FilterView {
    /// The sheet's title.
    title: String,
    /// The pill's text (status, year span, language).
    pill: String,
    /// The rows of all groups, the group headings on their first line.
    lines: Vec<SheetLine>,
}

impl FilterView {
    fn of(vm: &LibraryVm<AppTransport>, offered: &[LibraryFilter]) -> FilterView {
        let sheet = vm.filter_sheet(offered);
        FilterView {
            lines: sheet.flat_rows(),
            title: sheet.title,
            pill: sheet.pill,
        }
    }
}

#[derive(Clone, PartialEq)]
struct Parts {
    status: Arc<LibraryStatusPart>,
    filter: Arc<FilterView>,
    grid: Arc<GridPart>,
    bar: Bar,
    open: Open,
    /// What this screen toggled itself, per title (`true`: on the Merkliste); until a fresh grid arrives.
    favourites: Vec<(String, bool)>,
    /// The kind the Merkliste shows.
    kind: RememberGenre,
    mcx: TCx,
    load: LoadSpec,
    list: Option<LibraryList>,
    cards: Vec<Tile>,
    /// The posters of the collection cards without a picture of their own (`CollectionMosaic`).
    mosaics: Arc<HashMap<String, Vec<swiftly_vm::ImageRef>>>,
    rail: Option<StripPart>,
    /// The chips are more than half gone with the scroll: they take no press any more.
    chips_shut: bool,
    pictures: u64,
    pop: crate::desk::Pop,
}

struct Ctx {
    art: Art,
    icons: Icons,
    title: String,
    /// How much of the desktop's chip row shows now.
    chips: swiftly_ui::Fade,
}

/// `Theme.valueRailsDistance`: the scroll over which the chip row fades out.
const CHIPS_FADE: f32 = 44.0;

/// `ValueRail.opened`: 1 at rest, 0 once the page has scrolled [`CHIPS_FADE`]. The row keeps its room.
fn chips_open(offset: f64) -> f32 {
    1.0 - (offset as f32 / CHIPS_FADE).clamp(0.0, 1.0)
}

/// Whether the list is narrowed by anything: the status, a year span or a language.
fn narrowed(status: &LibraryStatusPart) -> bool {
    status.filter != LibraryFilter::All || status.years.is_some() || status.language.is_some()
}

fn label<T: PartialEq + Copy>(all: &[(T, &'static str)], v: T) -> &'static str {
    all.iter()
        .find(|(x, _)| *x == v)
        .map_or("", |(_, l)| swiftly_l10n::tr(l))
}

/// The distance from the pill row to the grid: 24 on the Mac (`LibraryView.swift:235`), 22 on touch, 48 on tv.
fn grid_top_pad(form: Form) -> f32 {
    match form {
        Form::Tv => 48.0,
        Form::Desktop | Form::Touch => 22.0,
    }
}

/// What a library page says instead of its grid on the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vacant {
    /// The server does not answer.
    Offline,
    /// The Merkliste holds nothing.
    Unmarked,
    /// The filter leaves nothing.
    Narrowed,
    /// The library holds nothing.
    Empty,
}

/// The status page of a library or the Merkliste (`MainView.swift` `LibraryView`, `WatchlistView`: `SwiftlyStatusPage` in the
/// page's `ZStack`), an overlay over the whole page, so the words stand in the middle of the window, not under the header.
fn vacant_status(cx: &Cx, ctx: &Ctx, state: Vacant) -> Node {
    let said = |asset, title, text, button: &str| {
        crate::home::status_page_mac(
            cx,
            &ctx.icons,
            asset,
            title,
            text,
            button,
            !button.is_empty(),
            false,
            "retry",
        )
    };
    let page = match state {
        Vacant::Offline => {
            let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
                "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
            ));
            crate::home::status_page_mac_switch(
                cx,
                &ctx.icons,
                "wifi-slash",
                &title,
                &text,
                swiftly_l10n::tr("Erneut versuchen"),
                true,
                "retry",
            )
        }
        Vacant::Unmarked => said(
            "bookmark-simple",
            swiftly_l10n::tr("Noch nichts gemerkt"),
            swiftly_l10n::tr("Tippe irgendwo auf das Lesezeichen. Dein Zukunfts-Ich freut sich."),
            "",
        ),
        Vacant::Narrowed => said(
            "funnel",
            swiftly_l10n::tr("Nichts gefunden"),
            swiftly_l10n::tr("Mit diesem Filter liegt gerade nichts in der Liste."),
            swiftly_l10n::tr("Filter zurücksetzen"),
        ),
        Vacant::Empty => said(
            "tray",
            swiftly_l10n::tr("Hier ist noch nichts"),
            swiftly_l10n::tr("Sobald in dieser Bibliothek etwas liegt, taucht es hier auf."),
            swiftly_l10n::tr("Aktualisieren"),
        ),
    };
    centred_status(page, crate::sidebar_width::width())
}

/// A status page over the whole window (`SwiftlyStatusPage` in the page's `ZStack`), `side` from the left edge taken by the
/// sidebar.
pub(crate) fn centred_status(page: Node, side: f32) -> Node {
    // Catalyst build 61: the words stand 13 pt lower than the window's middle (measured on `catalyst-merkliste-leer.png`).
    // The page overlay spans the window, the content column starts after the sidebar: its middle is the words' middle (reference is now Catalyst
    // build 61: centre x 737, not 640).
    fill_frame(page, Alignment::CENTER).padding(ins(30.0, 28.0 + side, 0.0, 28.0))
}

/// Which status page the desktop shows now; none while there is a grid, a card list or a first load.
fn vacant_state(p: &Parts, desktop: bool) -> Option<Vacant> {
    let watch = p.bar.tab == 4;
    let cards = !watch && p.list.as_ref().is_some_and(|l| l.cards);
    if !desktop || cards || !p.grid.tiles.is_empty() {
        return None;
    }
    match p.status.status {
        LibraryStatus::Loading => None,
        // `WatchlistView`: a load that failed with nothing to show is the error page; "Noch nichts gemerkt" is only said
        // when the server answered that the list is empty.
        LibraryStatus::Offline => Some(Vacant::Offline),
        _ if watch => Some(Vacant::Unmarked),
        _ if narrowed(&p.status) => Some(Vacant::Narrowed),
        _ => Some(Vacant::Empty),
    }
}

fn body(cx: &Cx, env: &Env, p: &Parts, ctx: &Ctx) -> Node {
    let m: Metrics = browse::metrics(env);
    let mut g: Grid = browse::grid(&m, env.size.w);
    let mut col: Vec<Node> = Vec::new();
    // The Merkliste is a page of its own (Mac `WatchlistView`): its title is fixed, no libraries menu, no filter pill (the
    // filter IS the page). The view model's list is the movies library's, so it must not rename the page.
    let watch = p.bar.tab == 4;
    if watch && m.form == Form::Desktop {
        // `WatchlistView`: an adaptive grid of fixed tiles, left aligned at `tileSpacing` (the library pages spread them).
        g.gap = m.gap;
    }
    let list = p.list.as_ref().filter(|_| !watch);
    let menu = list.is_some_and(|l| l.is_menu);
    let shown_title = list.map_or(ctx.title.as_str(), |l| l.title.as_str());
    let cards = list.is_some_and(|l| l.cards);
    if m.form == Form::Desktop {
        // `LibraryView.swift:106-115`: the title (the menu "Filme ⌄" when there are libraries to pick), the count of titles
        // at the far edge of the same row (the Merkliste's `CountMark` too, `WatchlistView.swift:46-52`).
        col.push(browse::title_row(
            cx,
            &ctx.icons,
            &m,
            shown_title,
            menu.then_some(p.open == Open::Section),
            Some(p.grid.total).filter(|n| *n > 0 && !cards),
        ));
    } else if menu {
        // `TitleSelection`: the large title is the menu ("Filme \u{2304}"); the compact one lives in the bar.
        let head = Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                // The title and its chevron keep the title's own width (`fixedSize`), whatever the row proposes.
                browse::heading(cx, &m, shown_title)
                    .fixed_size(true, false)
                    .padding(ins(0.0, 0.0, 0.0, -m.edge)),
                ctx.icons
                    .node("caret-down", 14.0, true, color(color::TEXT_SECONDARY)),
            ],
        )
        .padding(ins(
            if m.form == Form::Touch { 4.0 } else { 0.0 },
            0.0,
            0.0,
            0.0,
        ))
        .key("lib.title")
        .on_tap(Action::from("lib.title"));
        col.push(head);
    }
    let tv = m.form == Form::Tv;
    let desktop = m.form == Form::Desktop;
    // Title to pills: 14, the pills to the grid 22 (tv 48): the Catalyst app lays the library out the iPad's way, so the desktop takes
    // the touch numbers (reference is now Catalyst build 61: the chips stood 2.0 high at 12 / 24).
    let pill_top = if tv { 0.0 } else { 14.0 };
    let controls = Node::hstack(
        Align::Center,
        Some(if tv { 20.0 } else { 8.0 }),
        if cards {
            vec![Node::spacer()]
        } else {
            let mut row = Vec::new();
            if m.form == Form::Desktop {
                // Mac: `SelectionButton` pills with a caret; the filter pill carries no symbol (the Merkliste's has one).
                row.push(if watch {
                    browse::popup_chip(
                        cx,
                        &ctx.icons,
                        // Catalyst `WatchlistView.values`: `line.3.horizontal.decrease` (the funnel) for the kind.
                        Some("funnel"),
                        label(&KINDS, p.kind),
                        "lib.kind",
                    )
                } else {
                    browse::popup_chip(cx, &ctx.icons, Some("funnel"), &p.filter.pill, "lib.filter")
                });
                row.push(browse::popup_chip(
                    cx,
                    &ctx.icons,
                    // Catalyst `WatchlistView.values`: the sort chip always carries `arrow.up.arrow.down` (the Mac's
                    // per-order symbol is not on the iPad page).
                    Some("arrows-down-up"),
                    label(&SORTINGS, p.status.sorting),
                    "lib.sort",
                ));
            } else if watch {
                row.push(browse::value_pill(
                    cx,
                    &ctx.icons,
                    "squares-four",
                    label(&KINDS, p.kind),
                    "lib.kind",
                    tv,
                ));
            } else {
                row.push(browse::value_pill(
                    cx,
                    &ctx.icons,
                    "funnel",
                    &p.filter.pill,
                    "lib.filter",
                    tv,
                ));
            }
            if m.form != Form::Desktop {
                row.push(browse::value_pill(
                    cx,
                    &ctx.icons,
                    "arrows-down-up",
                    label(&SORTINGS, p.status.sorting),
                    "lib.sort",
                    tv,
                ));
            }
            if desktop && p.chips_shut {
                // `allowsHitTesting(opened > 0.5)`, `accessibilityHidden(opened < 0.5)`.
                row = row
                    .into_iter()
                    .map(|mut chip: Node| {
                        chip.gestures = swiftly_ui::Gestures::default();
                        chip.press_feedback = false;
                        chip.a11y_hidden()
                    })
                    .collect();
            }
            row.push(Node::rest());
            row.push(if p.grid.total > 0 && m.form != Form::Desktop {
                browse::count_mark(cx, p.grid.total, tv)
            } else {
                Node::fixed(0.0, 0.0)
            });
            row
        },
    )
    .padding(ins(pill_top, m.edge, 0.0, m.edge))
    .frame(
        None,
        Some(if tv { 56.0 } else { 30.0 + pill_top }),
        Alignment::TOP_LEADING,
    );
    let controls = if desktop {
        controls.driven_by(Rc::new(ctx.chips.clone()))
    } else {
        controls
    };
    // Catalyst build 61 (`catalyst-filme-offline.png`): the offline page of a library has the title and no filter pills.
    let offline_page =
        desktop && !watch && p.status.status == LibraryStatus::Offline && p.grid.tiles.is_empty();
    // `ShelfControls`: an empty library has nothing to filter or sort, its row stays empty at the same height; a filter that
    // empties the list keeps its chips.
    let empty_page = vacant_state(p, desktop) == Some(Vacant::Empty);
    if empty_page {
        col.push(Node::fixed(0.0, 30.0 + pill_top));
    } else if !offline_page {
        col.push(controls);
    }
    // TabPageHeader is a pinned sibling of the scroll, not a row in it. Measure the
    // same title and controls that are drawn, including offline and long-title states.
    let pinned = desktop.then(|| Node::vstack(Align::Start, Some(0.0), std::mem::take(&mut col)));
    let rows = pinned
        .as_ref()
        .map_or(0.0, |n| n.fitted_height(env.size.w - m.side));
    // tv: the grid starts `capsuleRailPadding` (48) under the 56 high chip row.
    let grid_pad = ins(grid_top_pad(m.form), m.edge, 0.0, m.edge);
    match (p.status.status, p.grid.tiles.is_empty()) {
        _ if cards => {
            // Collections and playlists in the same grid with the same tile; the count line stands where the year does.
            let (cx2, icons2, art2, m2, g2) =
                (cx.clone(), ctx.icons.clone(), ctx.art.clone(), m, g);
            let (cards, mosaics) = (Arc::new(p.cards.clone()), Arc::clone(&p.mosaics));
            let row = Size::new(
                g.columns as f32 * g.w + (g.columns - 1) as f32 * g.gap,
                g.h + 8.0 + browse::text_height(cx, &m),
            );
            let rows = browse::lazy_rows(
                m.form != Form::Tv,
                cards.len(),
                g.columns,
                g.gap,
                m.row_gap,
                row,
                move |i| {
                    let t = &cards[i];
                    let mosaic = mosaics.get(&t.id).map(Vec::as_slice);
                    browse::grid_tile_with(
                        &cx2,
                        &icons2,
                        &m2,
                        &art2,
                        t,
                        &g2,
                        &format!("c:{i}"),
                        mosaic,
                    )
                },
            );
            col.push(rows.padding(grid_pad).reveal_as("lib.grid"));
        }
        (LibraryStatus::Loading, _) => col.push(
            // `GridPlaceholder(columns:)`: three rows (tv: two).
            browse::grid_placeholder(&m, &g, if tv { 2 } else { 3 })
                .padding(grid_pad)
                .reveal_as("lib.loading"),
        ),
        // The desktop's states are the page's overlay (`view`), not a block in the column.
        (_, true) if desktop => col.push(Node::fixed(0.0, 0.0)),
        (LibraryStatus::Offline, true) => {
            let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
                "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
            ));
            col.push(
                empty_state(
                    cx,
                    &ctx.icons,
                    "hard-drive-x",
                    &title,
                    &text,
                    swiftly_l10n::tr("Erneut versuchen"),
                )
                .padding(ins(80.0, 0.0, 0.0, 0.0)),
            );
        }
        // The Merkliste page itself: its filter is the page, so "pick another filter" would make no sense here.
        (_, true) if watch => {
            let (asset, title, body_text, button) = (
                "bookmark-simple",
                swiftly_l10n::tr("Noch nichts gemerkt"),
                swiftly_l10n::tr(
                    "Tippe irgendwo auf das Lesezeichen. Dein Zukunfts-Ich freut sich.",
                ),
                swiftly_l10n::tr("Aktualisieren"),
            );
            col.push(
                empty_state(cx, &ctx.icons, asset, title, body_text, button)
                    .padding(ins(80.0, 0.0, 0.0, 0.0)),
            );
        }
        (_, true) => {
            let narrowed = narrowed(&p.status);
            let asset = if narrowed { "funnel" } else { "tray" };
            let title = if narrowed {
                swiftly_l10n::tr("Nichts gefunden")
            } else {
                swiftly_l10n::tr("Hier ist noch nichts")
            };
            let text = if narrowed {
                swiftly_l10n::tr("Mit diesem Filter liegt gerade nichts in der Liste.").to_owned()
            } else {
                swiftly_l10n::tr("Sobald in dieser Bibliothek etwas liegt, taucht es hier auf.")
                    .to_owned()
            };
            let button = if narrowed {
                swiftly_l10n::tr("Filter zurücksetzen")
            } else {
                swiftly_l10n::tr("Aktualisieren")
            };
            col.push(
                empty_state(cx, &ctx.icons, asset, title, &text, button)
                    .padding(ins(80.0, 0.0, 0.0, 0.0)),
            );
        }
        _ => {
            // Rows are built when they come near the window: a tile asks for its picture when it is built, so a grid
            // that builds every loaded tile asks for hundreds of pictures and the page holds only a screenful.
            let (cx2, icons2, art2, grid2, m2, g2) = (
                cx.clone(),
                ctx.icons.clone(),
                ctx.art.clone(),
                Arc::clone(&p.grid),
                m,
                g,
            );
            let row_count = p.grid.tiles.len().div_ceil(g.columns);
            let row = Size::new(
                g.columns as f32 * g.w + (g.columns - 1) as f32 * g.gap,
                g.h + 8.0 + browse::text_height(cx, &m),
            );
            let rows = Node::lazy_stack(
                Axis::Vertical,
                m.row_gap,
                row_count,
                row,
                0.0,
                0.0,
                move |r| {
                    let cells = grid2
                        .tiles
                        .iter()
                        .enumerate()
                        .skip(r * g2.columns)
                        .take(g2.columns)
                        .map(|(i, t)| {
                            browse::grid_tile(&cx2, &icons2, &m2, &art2, t, &g2, &format!("t:{i}"))
                        })
                        .collect();
                    Node::hstack(Align::Start, Some(g2.gap), cells)
                },
            );
            // The TV grid keeps its focus headroom per row, so its rows stay as they are.
            if m.form == Form::Tv {
                let eager: Vec<Node> = p
                    .grid
                    .tiles
                    .chunks(g.columns)
                    .enumerate()
                    .map(|(r, chunk)| {
                        let cells = chunk
                            .iter()
                            .enumerate()
                            .map(|(c, t)| {
                                browse::grid_tile(
                                    cx,
                                    &ctx.icons,
                                    &m,
                                    &ctx.art,
                                    t,
                                    &g,
                                    &format!("t:{}", r * g.columns + c),
                                )
                            })
                            .collect();
                        Node::hstack(Align::Start, Some(g.gap), cells)
                    })
                    .collect();
                col.push(Node::vstack(Align::Start, Some(m.row_gap), eager).padding(grid_pad));
            } else {
                col.push(rows.padding(grid_pad));
            }
            if p.status.load_more_failed {
                // `MainView.swift` `LibraryView`: `Theme.labelButton` in the accent, centred over the grid, 44 high, 12 above.
                let again = crate::home::text_onest(
                    cx,
                    swiftly_l10n::tr("Erneut versuchen"),
                    swiftly_design::TextStyle {
                        size: 15.0,
                        weight: if desktop { 600 } else { 500 },
                        tracking: if desktop { 0.14 } else { 0.0 },
                        uppercase: false,
                    },
                    crate::look_glow::accent(),
                    Some(1),
                    swiftly_text::Align::Center,
                )
                .frame(None, Some(44.0), Alignment::CENTER)
                .key("more")
                .on_tap(Action::from("more"))
                .hover_grow();
                col.push(if desktop {
                    browse::wide(again, Alignment::CENTER).padding(ins(
                        dsk::SPACE_MD,
                        0.0,
                        0.0,
                        0.0,
                    ))
                } else {
                    again
                });
            } else if desktop && p.status.more_available {
                // `GridPlaceholder(columns:rails: 1)`: more titles are on their way, a row of tiles stands for them. Not by
                // the server's count: it includes the hidden empty series.
                col.push(
                    browse::grid_placeholder(&m, &g, 1).padding(ins(20.0, m.edge, 0.0, m.edge)),
                );
            }
        }
    }
    let bottom = match m.form {
        Form::Touch => touch::STRIP_HEIGHT + env.safe.bottom + 12.0,
        Form::Desktop => 40.0,
        Form::Tv => 48.0,
    };
    let top = m.root_top() + rows;
    let column = Node::vstack(Align::Start, Some(0.0), col).padding(ins(top, 0.0, bottom, 0.0));
    let scroll = fill_frame(
        Node::scroll(Axis::Vertical, None, column).key("lib-scroll"),
        Alignment::TOP_LEADING,
    );
    let scroll = if let Some(header) = pinned {
        scroll
            .overlay(
                crate::home::root_veil(p.bar.header > 0, rows),
                Alignment::TOP,
            )
            .overlay(
                header.padding(ins(m.root_top(), 0.0, 0.0, 0.0)),
                Alignment::TOP_LEADING,
            )
    } else {
        scroll
    };
    let page = match &p.rail {
        Some(r) => scroll.overlay(letter_strip::node(cx, r), Alignment::TOP_TRAILING),
        None => scroll,
    };
    // A failed Merken or a failed refresh of this list: the old list stays, a toast says why (the screen withdraws it through
    // `dismiss_toggle_error`).
    let notice = p.status.toggle_error.as_deref();
    let notice = notice.map(|text| swiftly_ui::components::toast(cx, text, "notice"));
    page.overlay(
        swiftly_ui::components::toast_layer(notice.into_iter().collect())
            .padding(ins(0.0, m.side, 0.0, 0.0)),
        Alignment::TOP,
    )
}

/// Where the strip sits on the page. Mac: under the title and chips (`contentTop + 96`), 24 above the foot, centred there
/// in rows of 17; touch: under the chip row, above the tab bar, over the whole height. In the margin, centred
/// (`(edgeSpacing - width) / 2`). Not on tv (the focus engine has its own `TVAlphabetRail`).
fn rail_place(env: &Env, m: &Metrics) -> Option<letter_strip::Place> {
    let (top, foot, compact) = match m.form {
        Form::Desktop => (m.root_top() + 96.0, 24.0, Some(letter_strip::COMPACT_ROW)),
        Form::Touch => (
            m.top + 60.0,
            touch::STRIP_HEIGHT + env.safe.bottom + 12.0,
            None,
        ),
        Form::Tv => return None,
    };
    Some(letter_strip::Place {
        inset: ((m.edge - letter_strip::WIDTH) / 2.0).max(0.0),
        top,
        height: (env.size.h - top - foot).max(0.0),
        compact,
    })
}

fn view(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx) -> Node {
    ctx.art.hub.begin_build();
    let m = browse::metrics(env);
    let overlay = match &p.open {
        Open::None => None,
        Open::Sort
        | Open::Filter
        | Open::Kind
        | Open::Section
        | Open::Menu(_)
        | Open::Devices(_)
            if m.form == Form::Desktop =>
        {
            None
        }
        Open::Sort => Some(browse::sheet(
            cx,
            &ctx.icons,
            &m,
            swiftly_l10n::tr("Sortieren"),
            &SORTINGS
                .iter()
                .map(|(s, l)| SheetRow {
                    label: swiftly_l10n::tr(l).into(),
                    selected: *s == p.status.sorting,
                })
                .collect::<Vec<_>>(),
            "pick.s.",
            true,
        )),
        Open::Filter => {
            let rows: Vec<SheetRow> = p
                .filter
                .lines
                .iter()
                .map(|l| SheetRow {
                    label: l.label.clone(),
                    selected: l.selected,
                })
                .collect();
            let heads: Vec<(usize, String)> = p
                .filter
                .lines
                .iter()
                .enumerate()
                .filter_map(|(i, l)| l.heading.clone().map(|h| (i, h)))
                .collect();
            Some(browse::sheet_with(
                cx,
                &ctx.icons,
                &m,
                &p.filter.title,
                &rows,
                "pick.f.",
                true,
                &heads,
            ))
        }
        Open::Kind => Some(browse::sheet(
            cx,
            &ctx.icons,
            &m,
            swiftly_l10n::tr("Anzeigen"),
            &KINDS
                .iter()
                .map(|(k, l)| SheetRow {
                    label: swiftly_l10n::tr(l).into(),
                    selected: *k == p.kind,
                })
                .collect::<Vec<_>>(),
            "pick.k.",
            true,
        )),
        Open::Section => p.list.as_ref().map(|l| {
            let rows: Vec<SheetRow> = l
                .entries
                .iter()
                .map(|e| SheetRow {
                    label: e.label.clone(),
                    selected: e.selected,
                })
                .collect();
            let heads: Vec<(usize, String)> = l
                .entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| e.category.clone().map(|c| (i, c)))
                .collect();
            browse::sheet_with(cx, &ctx.icons, &m, &l.title, &rows, "pick.l.", true, &heads)
        }),
        Open::Menu(id) => {
            let tile = p.grid.tiles.iter().find(|t| &t.id == id);
            let mut mcx = p.mcx.clone();
            mcx.favourite = is_remembered(&p.favourites, tile, id);
            Some(browse::sheet(
                cx,
                &ctx.icons,
                &m,
                tile.map_or("", |t| t.title.as_str()),
                &tile_menu::rows(m.form, &mcx, tile),
                "pick.m.",
                false,
            ))
        }
        Open::Devices(_) => Some(browse::sheet(
            cx,
            &ctx.icons,
            &m,
            swiftly_l10n::tr("Abspielen auf \u{2026}"),
            &tile_menu::device_rows(&p.mcx),
            "pick.g.",
            false,
        )),
        Open::Load(_) => Some(load_panel::load_sheet(cx, &ctx.icons, env, &p.load)),
    };
    let page = browse::page(
        cx,
        env,
        &ctx.icons,
        &ctx.art.hub,
        p.bar.clone(),
        &ctx.title,
        body(cx, env, p, ctx),
        overlay,
    );
    let page = match vacant_state(p, m.form == Form::Desktop) {
        Some(state) => page.overlay(vacant_status(cx, ctx, state), Alignment::TOP_LEADING),
        None => page,
    };
    crate::desk::over(page, p.pop.overlay(cx, env), Alignment::TOP_LEADING)
}

/// Waits for the grid to come back on its own. The Mac shows "Erneut versuchen" and reloads when the window comes
/// back to the front; the desktop has no such moment when the server returns while the window stays in front, so an
/// empty "server unreachable" page asks again on the schedule of every device (`swiftly_vm::server_retry_after`). It also stops waiting
/// for the libraries of the account after 8 s (the grid then reads the bare section instead of staying on skeletons).
/// The schedule runs on the frame time alone: a retry that is still on its way (`Answer::Pending`) neither restarts it nor
/// holds it back, so it does not depend on how fast the load thread answers.
#[derive(Default)]
pub(crate) struct Recovery {
    /// Since when the page has been offline, and the time of the next retry (ms).
    offline: Option<(f64, f64)>,
    tries: u32,
    /// Since when the screen waits for the libraries (ms), and whether it gave up already.
    offering: Option<f64>,
    gave_up: bool,
}

/// What the page knows about the server, as far as the retry schedule is concerned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Answer {
    /// The server did not answer and nothing is shown.
    Offline,
    /// A load is on its way and nothing is shown yet (the first one, or a retry of ours).
    Pending,
    /// Titles, an empty answer or no account: nothing to wait for.
    Settled,
}

/// Whether the server of a page was silent, to notice the answer that ends it (F-355). Unlike [`Recovery`] it goes on while
/// nobody looks at the page, and the user's own retry ends the silence as well.
#[derive(Default)]
pub(crate) struct Silence(bool);

impl Silence {
    /// True once, with the first answer after a silence.
    pub(crate) fn ended(&mut self, answer: Answer) -> bool {
        match answer {
            Answer::Offline => self.0 = true,
            Answer::Pending => {}
            Answer::Settled => return std::mem::take(&mut self.0),
        }
        false
    }
}

impl Recovery {
    const OFFERING_WAIT: f64 = 8000.0;

    /// The pause (ms) after `tries` tries that found no server.
    fn pause(tries: u32) -> f64 {
        swiftly_vm::server_retry_after(tries, crate::desk::card().server_address()) * 1000.0
    }

    /// Whether to ask again now.
    pub(crate) fn retry_due(&mut self, answer: Answer, now: f64) -> bool {
        match answer {
            Answer::Settled => {
                self.offline = None;
                self.tries = 0;
                return false;
            }
            // Only an offline page starts the schedule; a pending load keeps the one that runs.
            Answer::Pending if self.offline.is_none() => return false,
            Answer::Pending | Answer::Offline => {}
        }
        let (_, next) = *self.offline.get_or_insert((now, now + Self::pause(0)));
        if now < next {
            return false;
        }
        self.tries += 1;
        let wait = Self::pause(self.tries);
        self.offline = self.offline.map(|(since, _)| (since, now + wait));
        true
    }

    /// Whether the wait for the libraries has run out (once).
    fn offering_overdue(&mut self, waiting: bool, now: f64) -> bool {
        if !waiting {
            self.offering = None;
            return false;
        }
        let since = *self.offering.get_or_insert(now);
        if self.gave_up || now - since < Self::OFFERING_WAIT {
            return false;
        }
        self.gave_up = true;
        true
    }
}

/// When a title page asks a silent server again by itself (F-433): on the shared schedule, and at once when the server is
/// back, as something else in the app may notice that first. Only while someone looks at the page.
pub(crate) struct TitleWait {
    /// The returns of a silent server the page knows of ([`crate::net::server_returns`]).
    returns: u64,
    recovery: Recovery,
    front: bool,
    /// How often the page asked by itself.
    tries: u32,
}

impl TitleWait {
    pub(crate) fn new(returns: u64) -> Self {
        Self {
            returns,
            recovery: Recovery::default(),
            front: true,
            tries: 0,
        }
    }

    /// Whether someone looks at the page; coming back to it starts the schedule over.
    pub(crate) fn set_front(&mut self, front: bool) {
        self.front = front;
        if !front {
            self.recovery = Recovery::default();
        }
    }

    pub(crate) fn tries(&self) -> u32 {
        self.tries
    }

    /// Whether to ask now (`now` in ms).
    pub(crate) fn due(&mut self, returns: u64, answer: Answer, now: f64) -> bool {
        if !self.front {
            return false;
        }
        // A load on its way may still meet the silence: the return stays unseen until its answer is there.
        let back =
            answer != Answer::Pending && std::mem::replace(&mut self.returns, returns) != returns;
        if back {
            self.recovery = Recovery::default();
        }
        let due = back && answer == Answer::Offline || self.recovery.retry_due(answer, now);
        self.tries += u32::from(due);
        due
    }
}

/// The Library screen: a UI over a `LibraryVm`.
pub struct LibraryScreen {
    ui: Ui<Parts>,
    pop: crate::desk::Pop,
    /// Where the last right click was (the device list opens there).
    menu_at: swiftly_layout::Point,
    /// The last press, and the one the open choice stands under.
    press: (f32, f32),
    box_at: (f32, f32),
    hub: crate::hub::HubSlot,
    vm: LibraryVm<AppTransport>,
    /// The core's filter pill and sheet, rebuilt when the status changed (`filter_seen` is its version).
    filter: Arc<FilterView>,
    filter_seen: u64,
    /// The status filters this page offers now.
    offered: Vec<LibraryFilter>,
    /// What the page shows.
    page: Kind,
    tab: usize,
    open: Open,
    favourites: Vec<(String, bool)>,
    load: LoadSpec,
    opened: Vec<String>,
    strip: Strip,
    /// How much of the desktop's chip row shows ([`chips_open`]); the view reads it when it paints.
    chips: swiftly_ui::Fade,
    /// What the scroll position belongs to (choice, sorting, filter); a change scrolls to the top.
    ident: String,
    returned: bool,
    first_frame: Option<f64>,
    now: f64,
    /// Since when `toggle_error` has been on screen (the strip withdraws after 3 s).
    notice_since: Option<f64>,
    refreshes: u32,
    /// Quiet retries while the server does not answer, and the wait for the libraries of the account.
    recovery: Recovery,
    away: Silence,
    auto_retries: u32,
    end: ListEnd,
    columns: usize,
    /// The kind of the Merkliste page (the pill).
    remember: RememberGenre,
    scenario: Scenario,
    /// The libraries of the account on their way (real app).
    offering: Option<crate::login_screen::Pending<Offered>>,
    /// The posters of collection cards without a picture, as they arrive (real app), and what has arrived.
    mosaic_rx: Option<std::sync::mpsc::Receiver<(String, Vec<swiftly_vm::ImageRef>)>>,
    mosaics: Arc<HashMap<String, Vec<swiftly_vm::ImageRef>>>,
}

impl LibraryScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// A page of `kind` for `env` over a scripted server in `scenario`.
    ///
    /// # Panics
    /// If the view model cannot be built or does not settle within ten seconds.
    pub fn new(env: Env, cx: Cx, kind: &Kind, scenario: Scenario) -> LibraryScreen {
        let series = matches!(kind, Kind::Series);
        let spec = LibrarySpec {
            source: if series {
                ShelfSource::new(Some("lib-shows"), Some("tvshows"), false, &[])
            } else {
                ShelfSource::new(Some("lib-movies"), Some("movies"), false, &[])
            },
            genre: match kind {
                Kind::Genre(g) => Some(g.clone()),
                _ => None,
            },
            remember_name: None,
        };
        let vm = match crate::live::current() {
            Some(w) => LibraryVm::new(
                Arc::clone(&w.core.net),
                w.core.host(),
                Arc::clone(&w.core.kv),
                live_spec(kind),
                Some(w.account.clone()),
            ),
            None => LibraryVm::new(
                Arc::new(AppTransport::Mock(browse::transport(scenario, 90, series))),
                browse::host(),
                Arc::new(MemoryKeyValue::new()),
                spec,
                Some(browse::account()),
            ),
        }
        .unwrap_or_else(|e| panic!("library vm: {e:?}"));
        // The real app loads once the libraries of this section are known: "All" is those libraries, each title once
        // (the Mac's `LibraryView.source`), so a first load from the bare section would show titles twice.
        let waits_for_offering =
            crate::live::current().is_some() && matches!(kind, Kind::Movies | Kind::Series);
        if scenario != Scenario::Loading && !waits_for_offering {
            vm.send(LibraryIntent::Load);
            if matches!(kind, Kind::Watchlist) {
                vm.set_remember_kind(vm.remembered_kind());
            }
            let started = std::time::Instant::now();
            while matches!(vm.status().status, LibraryStatus::Loading) {
                assert!(
                    started.elapsed().as_secs() < 10,
                    "library vm did not settle"
                );
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        let ctx = Ctx {
            art: Art::new(&cx),
            icons: Icons::new(&cx, env.scale),
            title: kind.title().to_owned(),
            chips: swiftly_ui::Fade::default(),
        };
        let chips = ctx.chips.clone();
        let tab = kind.tab();
        let offered = offered_filters(series, watchlist_on());
        let filter = Arc::new(FilterView::of(&vm, &offered));
        let parts = Parts {
            filter: Arc::clone(&filter),
            status: vm.status(),
            grid: vm.grid(),
            bar: Bar {
                tab,
                header: 0,
                downloads: false,
                settings: false,
                card: crate::desk::Card::Demo,
                offer: None,
                mine: (true, true, 0),
                side: crate::desk::Side::default(),
                glow: (crate::look_glow::Glow::default(), 0),
            },
            open: Open::None,
            favourites: Vec::new(),
            kind: RememberGenre::All,
            mcx: tile_menu::rail_cx(false, false),
            load: LoadSpec::demo(""),
            list: None,
            cards: Vec::new(),
            mosaics: Arc::default(),
            rail: None,
            chips_shut: false,
            pictures: 0,
            pop: crate::desk::Pop::default(),
        };
        let hub = Rc::clone(&ctx.art.hub);
        let ctx = Rc::new(ctx);
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &ctx),
            parts,
            env,
            cx,
        );
        let remember = if matches!(kind, Kind::Watchlist) {
            vm.remembered_kind()
        } else {
            RememberGenre::All
        };
        let mut s = LibraryScreen {
            pop: crate::desk::Pop::default(),
            menu_at: swiftly_layout::Point::new(0.0, 0.0),
            press: (0.0, 0.0),
            box_at: (0.0, 0.0),
            ui,
            hub,
            vm,
            filter,
            filter_seen: 0,
            offered,
            page: kind.clone(),
            tab,
            open: Open::None,
            load: LoadSpec::demo(""),
            opened: Vec::new(),
            favourites: Vec::new(),
            strip: Strip::default(),
            chips,
            ident: String::new(),
            returned: false,
            first_frame: None,
            now: 0.0,
            notice_since: None,
            refreshes: 0,
            recovery: Recovery::default(),
            away: Silence::default(),
            auto_retries: 0,
            end: ListEnd::default(),
            columns: 3,
            remember,
            scenario,
            offering: None,
            mosaic_rx: None,
            mosaics: Arc::default(),
        };
        s.offer(kind);
        s.sync();
        s
    }

    /// The demo's libraries: two of this kind, three collections and two playlists, so the title is a menu.
    fn offer(&mut self, kind: &Kind) {
        if let Some(w) = crate::live::current() {
            // Real app: one entry per library of the account (`UserViews` of this kind), each with its view id as the
            // parent of the source, like the Swift title menu.
            if matches!(kind, Kind::Movies | Kind::Series) {
                let (offering, mosaics) = fetch_offering(&w, matches!(kind, Kind::Series));
                self.offering = Some(offering);
                self.mosaic_rx = Some(mosaics);
            }
            return;
        }
        if matches!(kind, Kind::Genre(_)) || self.scenario == Scenario::Loading {
            return;
        }
        let series = matches!(kind, Kind::Series);
        let art = if series { "tvshows" } else { "movies" };
        let lib = |id: &str, name: &str| swiftly_model::Item {
            id: id.into(),
            name: name.into(),
            collection_type: Some(art.into()),
            ..swiftly_model::Item::default()
        };
        // l10n:demo (made-up collection of the `--demo` library)
        let (a, b) = if series {
            (swiftly_l10n::tr("Serien"), "Anime")
        } else {
            // l10n:demo
            (swiftly_l10n::tr("Filme"), "Filme 4K")
        };
        self.vm
            .set_offering(swiftly_playback::section_offering::SectionOffering::new(
                art,
                vec![
                    lib(if series { "lib-shows" } else { "lib-movies" }, a),
                    lib("lib-more", b),
                ],
                3,
                2,
            ));
        let card = |i: usize, name: &str, line: &str| Tile {
            id: format!("card-{i}"),
            row_key: format!("card-{i}"),
            title: name.into(),
            subtitle: Some(line.into()),
            progress: None,
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: swiftly_vm::TileFacts::default(),
        };
        let unit = if series {
            swiftly_l10n::tr("Serien")
        } else {
            swiftly_l10n::tr("Filme")
        };
        self.vm.set_cards(
            // l10n:demo
            vec![
                card(0, "Marvel", &format!("12 {unit}")),
                // l10n:demo
                card(1, "Die Tribute von Panem", &format!("4 {unit}")),
                card(2, "Star Wars", &format!("11 {unit}")),
            ],
            vec![
                card(3, "Wochenende", "6 Titel"),
                card(4, "Mit den Kindern", "9 Titel"),
            ],
        );
    }

    /// The collection cards that show a mosaic and how many posters it has so far, by id (tests).
    #[doc(hidden)]
    pub fn mosaic_counts(&self) -> Vec<(String, usize)> {
        let mut all: Vec<_> = self
            .mosaics
            .iter()
            .map(|(k, v)| (k.clone(), v.len()))
            .collect();
        all.sort();
        all
    }

    /// Starts the Merkliste: both kinds (or the one chosen last), favourites only, loaded now.
    pub fn start_watchlist(&mut self) {
        self.remember = self.vm.remembered_kind();
        self.vm.set_remember_kind(self.remember);
    }

    /// The view model.
    pub fn vm(&self) -> &LibraryVm<AppTransport> {
        &self.vm
    }
    /// Titles opened so far (server ids).
    pub fn opened(&self) -> &[String] {
        &self.opened
    }
    /// How many reloads the user started.
    pub fn refreshes(&self) -> u32 {
        self.refreshes
    }
    /// How many times the screen asked again by itself after the server did not answer.
    pub fn auto_retries(&self) -> u32 {
        self.auto_retries
    }
    /// The scenario of the scripted server.
    pub fn scenario(&self) -> Scenario {
        self.scenario
    }
    /// Whether a sheet (sort, filter or tile menu) is open.
    pub fn sheet_open(&self) -> bool {
        self.open != Open::None || self.pop.is_open()
    }
    /// Opens the sort sheet (`"sort"`), the filter sheet (`"filter"`) or the menu of a tile (its id).
    pub fn show(&mut self, what: &str) {
        self.open = match what {
            "sort" => Open::Sort,
            "filter" => Open::Filter,
            "kind" => Open::Kind,
            id => Open::Menu(id.to_owned()),
        };
        if self.open == Open::Filter {
            self.open_filter();
        }
    }

    /// The filter sheet is about to show: the core fetches the decades and languages (rows follow while it loads) and the
    /// screen takes its rows. On desktop the pill opens a popover with them.
    fn open_filter(&mut self) {
        self.vm.send(LibraryIntent::LoadFilterOptions);
        self.refresh_filter();
        if Form::of(self.ui.env().idiom) == Form::Desktop {
            self.open_popover("lib.filter");
        }
    }

    /// Takes the core's pill and sheet again when the status changed (a pick, the facets arriving). True when they changed.
    fn refresh_filter(&mut self) -> bool {
        let status = self.vm.status();
        let offered = offered_filters(self.page == Kind::Series, watchlist_on());
        if status.version == self.filter_seen && offered == self.offered {
            return false;
        }
        self.filter_seen = status.version;
        self.offered = offered;
        // A filter the page no longer offers must not keep narrowing the list with no row left to undo it.
        let kept = status.filter.kept(&self.offered);
        if kept != status.filter && matches!(self.page, Kind::Movies | Kind::Series) {
            self.vm.send(LibraryIntent::SetFilter { filter: kept });
        }
        let fresh = FilterView::of(&self.vm, &self.offered);
        if *self.filter == fresh {
            return false;
        }
        self.filter = Arc::new(fresh);
        true
    }

    /// Back to every title: no status, no year span, no language.
    fn clear_filters(&mut self) {
        self.vm.pick(FilterChoice::Years(None));
        self.vm.pick(FilterChoice::Language(None));
        self.vm.pick(FilterChoice::Status(LibraryFilter::All));
    }
    /// The tab the bar shows (changes when a bar entry is tapped).
    pub fn tab(&self) -> usize {
        self.tab
    }
    /// Puts the bar back on a tab (the app switched pages and this page stays behind).
    pub fn set_tab(&mut self, tab: usize) {
        self.tab = tab;
    }
    /// Opens the title menu (libraries, collections, playlists).
    pub fn show_section(&mut self) {
        self.open = Open::Section;
    }
    /// Whether the letter strip is drawn.
    pub fn rail_shown(&self) -> bool {
        self.rail_part().is_some()
    }
    /// The strip entry lit now (the letter, year or rating of the topmost title, or the one touched).
    pub fn rail_lit(&self) -> Option<String> {
        self.strip.lit()
    }
    /// Asks for the first title under a strip entry; scrolls there (animated) once loaded, loading pages on the way.
    pub fn jump_to(&mut self, key: &str) {
        self.strip.jump_to(key);
        self.try_jump();
    }
    /// Forgets nothing: stores the scroll offset for the next visit (`onDisappear`).
    pub fn leave(&mut self) {
        let (ident, y) = (self.ident.clone(), self.offset());
        REMEMBER.with(|m| {
            m.borrow_mut().insert(ident, y);
        });
    }
    /// Every scroll offset in tree order (tests, measuring).
    pub fn scroll_offsets(&self) -> Vec<f64> {
        self.ui.scroll_offsets()
    }
    /// The overlay scroll bar's thumb (window points) and opacity (tests, measuring).
    pub fn scroll_bar(&self) -> Option<(swiftly_layout::Rect, f32)> {
        self.ui.scroll_bar()
    }
    /// Page scroll offset.
    pub fn offset(&self) -> f64 {
        self.ui.scroll_of("lib-scroll").map_or(0.0, |s| s.0)
    }

    fn geometry(&self) -> (Metrics, browse::Grid, f32, f32) {
        let env = *self.ui.env();
        let m = browse::metrics(&env);
        let g = browse::grid(&m, env.size.w);
        let row_h = g.h + 8.0 + browse::text_height(self.ui.cx(), &m) + m.row_gap;
        let heading = if m.form == Form::Desktop || self.vm.list().is_some_and(|l| l.is_menu) {
            34.0 * 1.25
        } else {
            0.0
        };
        let controls = match m.form {
            Form::Tv => 56.0,
            Form::Desktop => 30.0 + 14.0,
            Form::Touch => 44.0,
        };
        let grid_top = m.root_top() + heading + controls + grid_top_pad(m.form);
        (m, g, row_h, grid_top)
    }

    fn rail_part(&self) -> Option<StripPart> {
        let env = *self.ui.env();
        let place = rail_place(&env, &browse::metrics(&env))?;
        if self.vm.list().is_some_and(|l| l.cards) {
            return None;
        }
        self.strip.part(place)
    }

    /// Scrolls to the title a pending strip jump asks for, or waits for its page ([`Strip::target`]).
    fn try_jump(&mut self) {
        if !self.strip.waits() {
            return;
        }
        let (m, g, row_h, grid_top) = self.geometry();
        let max = self.ui.scroll_of("lib-scroll").map(|(_, max, _)| max);
        // The row's top just under the header (iOS: the tile's top at the top of the scroll view).
        let place = |i: usize| f64::from(grid_top + (i / g.columns) as f32 * row_h - m.root_top());
        if let Some(y) = self.strip.target(&self.vm, max, place) {
            let now = self.now;
            self.ui.scroll_first_to(Axis::Vertical, y, true, now);
        }
    }

    fn sync(&mut self) {
        let env = *self.ui.env();
        let m = browse::metrics(&env);
        let g = browse::grid(&m, env.size.w);
        self.columns = g.columns;
        let status = self.vm.status();
        let grid = self.vm.grid();
        // The Swift `onAppear` of a tile in one of the last rows: ask for the next page.
        if grid.tiles.is_empty() {
            self.end.asks(&status, None);
        } else {
            let row_h = g.h + 8.0 + browse::text_height(self.ui.cx(), &m) + m.row_gap;
            let seen = (self.offset() as f32 + env.size.h - m.root_top() - 80.0).max(0.0);
            let last =
                (((seen / row_h).floor() as usize + 1) * g.columns).min(grid.tiles.len()) - 1;
            let id = grid.tiles[last].id.clone();
            if self.end.asks(&status, Some(&id)) {
                self.vm.send(LibraryIntent::Visible {
                    id,
                    columns: g.columns as u32,
                });
            }
        }
        // The strip: rebuilt when the list or its order changed.
        self.strip.follow(&self.vm, grid.version, status.sorting);
        self.try_jump();
        // The topmost loaded title decides the lit entry.
        let (_, g, row_h, grid_top) = self.geometry();
        let first = ((self.offset() as f32 - (grid_top - env.size.h.min(0.0))).max(0.0) / row_h)
            .floor() as usize
            * g.columns;
        self.strip.settle(&self.vm, &grid, first, self.now);
        // Scroll position: a new choice, sorting or filter starts at the top; the first titles of a return restore it.
        let choice = self.vm.list().map(|l| l.choice).unwrap_or_default();
        let ident = format!(
            "{choice}|{:?}|{}|{:?}",
            status.sorting, status.descending, status.filter
        );
        if ident != self.ident {
            let first = self.ident.is_empty();
            self.ident = ident;
            if !first {
                self.ui.jump_first_scroll(Axis::Vertical, 0.0);
                self.returned = true;
            }
        }
        if self.first_frame.is_none() {
            self.first_frame = Some(self.now);
        }
        if !self.returned
            && !grid.tiles.is_empty()
            && self.first_frame.is_some_and(|t| self.now - t >= 60.0)
        {
            let y = REMEMBER
                .with(|m| m.borrow().get(&self.ident).copied())
                .unwrap_or(0.0);
            if y > 1.0 {
                self.returned = self.ui.jump_first_scroll(Axis::Vertical, y);
            } else {
                self.returned = true;
            }
        }
        let header = if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            u8::from(crate::home::root_veiled(self.offset() as f32, true))
        } else {
            ((self.offset() as f32 / 30.0).clamp(0.0, 1.0) * 8.0).round() as u8
        };
        self.chips.set(chips_open(self.offset()));
        // The facets of the filter sheet arrive after it opened: the open popover takes the new rows.
        if self.refresh_filter() && self.open == Open::Filter && self.pop.is_open() {
            self.open_popover("lib.filter");
        }
        // Catalyst `LibraryView` (`MainView.swift:1277`): the glow takes the colour of the page's own first picture
        // (`TabPage(glowImage: state.items.first ...)`), not Start's; none until that picture is there.
        let glow_tones = grid
            .tiles
            .first()
            .and_then(|t| t.image.as_ref())
            .and_then(|img| self.hub.borrow().as_ref().and_then(|h| h.tones(img)));
        self.ui.set_parts(Parts {
            filter: Arc::clone(&self.filter),
            status,
            grid,
            bar: Bar {
                tab: self.tab,
                header,
                downloads: crate::desk::downloads_front(),
                settings: crate::desk::settings_front(),
                card: crate::desk::card(),
                offer: crate::desk::offer(),
                mine: crate::desk::mine(),
                side: crate::desk::side(),
                // `TabPage(glowImage: first picture)` on the Merkliste too (`WatchlistView`): the page's own first picture gives the
                // glow its colour where the look has none; the look's own glow shows on every root page.
                glow: crate::look_glow::bar_state_with(self.offset(), glow_tones.as_deref()),
            },
            open: self.open.clone(),
            favourites: self.favourites.clone(),
            kind: self.remember,
            mcx: tile_menu::rail_cx(false, false),
            load: self.load.clone(),
            list: self.vm.list(),
            cards: self.vm.cards(),
            mosaics: Arc::clone(&self.mosaics),
            rail: self.rail_part(),
            chips_shut: self.chips.get() <= 0.5,
            pictures: self.hub.stamp(),
            pop: self.pop.clone(),
        });
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            match ev {
                UiEvent::Secondary { action: a, x, y }
                    if Form::of(self.ui.env().idiom) == Form::Desktop =>
                {
                    let grid = self.vm.grid();
                    if let Some(t) = grid
                        .tiles
                        .iter()
                        .find(|t| a == Action::from(format!("menu:{}", t.row_key).as_str()))
                    {
                        let mcx = tile_menu::rail_cx(
                            false,
                            is_remembered(&self.favourites, Some(t), &t.id),
                        );
                        let entries = tile_menu::entries(Form::Desktop, &mcx, Some(t));
                        if !entries.is_empty() {
                            self.open = Open::Menu(t.id.clone());
                            self.menu_at = swiftly_layout::Point::new(x, y);
                            let rows = crate::desk::tile_rows(&entries, t, &mcx, "pick.m.");
                            self.pop.open(
                                rows,
                                swiftly_ui::popover::Anchor::Pointer(self.menu_at),
                                0.0,
                            );
                        }
                    }
                }
                UiEvent::LongPress(a) | UiEvent::Secondary { action: a, .. } => {
                    let grid = self.vm.grid();
                    if let Some(t) = grid
                        .tiles
                        .iter()
                        .find(|t| a == Action::from(format!("menu:{}", t.row_key).as_str()))
                    {
                        self.open = Open::Menu(t.id.clone());
                    }
                }
                UiEvent::Tap(a) => {
                    crate::forms::note_tap(&a);
                    self.tapped(&a);
                }
                _ => {}
            }
        }
    }

    /// The rows of the core's filter sheet: each group under its heading, `pick.f.<line>`, a group still loading is one greyed
    /// row.
    fn filter_rows(&self) -> Vec<MenuEntry> {
        let mut entries = Vec::new();
        for (i, line) in self.filter.lines.iter().enumerate() {
            if let Some(heading) = &line.heading {
                entries.push(heading_row(heading));
            }
            let item = MenuItem::new(
                Action::from(format!("pick.f.{i}").as_str()),
                line.label.as_str(),
            )
            .checked(line.selected);
            entries.push(MenuEntry::Item(if line.choice.is_some() {
                item
            } else {
                item.disabled()
            }));
        }
        entries
    }

    /// Desktop: a pill or the title opens its choice in the box at the click, titled as in the template; the rows report the
    /// sheet's `pick.*` actions.
    fn open_popover(&mut self, which: &str) {
        let row = |action: String, label: &str, on: bool| {
            MenuEntry::Item(MenuItem::new(Action::from(action.as_str()), label).checked(on))
        };
        let (title, rows): (String, Vec<MenuEntry>) = match which {
            "lib.filter" => (self.filter.title.clone(), self.filter_rows()),
            // The Merkliste has the orders without a direction (`WatchlistView`).
            "lib.sort" if self.tab != 4 => (
                swiftly_l10n::tr("Sortieren").to_owned(),
                sort_menu(&self.vm.status(), "pick.s.", "pick.d."),
            ),
            "lib.kind" => {
                let cur = self.remember;
                (
                    swiftly_l10n::tr("Gattung").to_owned(),
                    KINDS
                        .iter()
                        .enumerate()
                        .map(|(i, (k, l))| {
                            row(format!("pick.k.{i}"), swiftly_l10n::tr(l), *k == cur)
                        })
                        .collect(),
                )
            }
            "lib.sort" => {
                let cur = self.vm.status().sorting;
                (
                    swiftly_l10n::tr("Sortieren").to_owned(),
                    SORTINGS
                        .iter()
                        .enumerate()
                        .map(|(i, (s, l))| {
                            row(format!("pick.s.{i}"), swiftly_l10n::tr(l), *s == cur)
                        })
                        .collect(),
                )
            }
            _ => {
                let Some(l) = self.vm.list() else {
                    return;
                };
                let mut rows = Vec::new();
                for (i, e) in l.entries.iter().enumerate() {
                    if let Some(heading) = &e.category {
                        rows.push(heading_row(heading));
                    }
                    rows.push(row(format!("pick.l.{i}"), &e.label, e.selected));
                }
                (l.title.clone(), rows)
            }
        };
        self.pop.open_boxed(rows, &title, self.box_at);
    }

    fn tapped(&mut self, a: &Action) {
        let is = |s: &str| *a == Action::from(s);
        if self.pop.dismissed(a) {
            self.open = Open::None;
            return;
        }
        let desktop = Form::of(self.ui.env().idiom) == Form::Desktop;
        if desktop && (is("lib.filter") || is("lib.sort") || is("lib.kind") || is("lib.title")) {
            let (open, which) = if is("lib.filter") {
                (Open::Filter, "lib.filter")
            } else if is("lib.sort") {
                (Open::Sort, "lib.sort")
            } else if is("lib.kind") {
                (Open::Kind, "lib.kind")
            } else {
                (Open::Section, "lib.title")
            };
            self.open = open;
            self.box_at = self.press;
            if is("lib.filter") {
                self.open_filter();
            } else {
                self.open_popover(which);
            }
            return;
        }
        if is("sheet.close") {
            self.open = Open::None;
        } else if is("lib.filter") {
            self.open = Open::Filter;
            self.open_filter();
        } else if is("lib.sort") {
            self.open = Open::Sort;
        } else if is("lib.kind") {
            self.open = Open::Kind;
        } else if is("lib.title") {
            self.open = Open::Section;
        } else if is(crate::home::SWITCH) {
            crate::desk::request_switch_server();
        } else if is("retry") || is("more") {
            self.refreshes += 1;
            let status = self.vm.status();
            // "Filter zurücksetzen" of the empty page: the status, the years and the language all go.
            if narrowed(&status) && is("retry") && status.status == LibraryStatus::Empty {
                self.clear_filters();
            } else {
                self.vm.send(if is("more") {
                    LibraryIntent::LoadMore
                } else {
                    LibraryIntent::Load
                });
            }
        }
        if self.open == Open::Section
            && let Some(list) = self.vm.list()
        {
            for (i, e) in list.entries.iter().enumerate() {
                if is(&format!("pick.l.{i}")) {
                    self.open = Open::None;
                    self.vm.select(&e.key);
                }
            }
        }
        // A row of the core's filter sheet: the line's choice goes to the core as it is.
        let lines = Arc::clone(&self.filter);
        for (i, line) in lines.lines.iter().enumerate() {
            if let Some(choice) = &line.choice
                && is(&format!("pick.f.{i}"))
            {
                self.vm.pick(choice.clone());
                self.open = Open::None;
            }
        }
        for (i, (k, _)) in KINDS.iter().enumerate() {
            if is(&format!("pick.k.{i}")) {
                self.remember = *k;
                self.vm.set_remember_kind(*k);
                self.open = Open::None;
            }
        }
        for (i, (s, _)) in SORTINGS.iter().enumerate() {
            if is(&format!("pick.s.{i}")) {
                self.vm.send(LibraryIntent::SetSorting { sorting: *s });
                self.open = Open::None;
            }
        }
        for descending in [false, true] {
            if is(&format!("pick.d.{}", u8::from(descending))) {
                self.vm.send(LibraryIntent::SetDescending { descending });
                self.open = Open::None;
            }
        }
        if let Open::Menu(id) = self.open.clone() {
            let tile = self.vm.grid().tiles.iter().find(|t| t.id == id).cloned();
            let mcx =
                tile_menu::rail_cx(false, is_remembered(&self.favourites, tile.as_ref(), &id));
            self.vm.set_menu_context(mcx.host.clone());
            for (i, e) in tile_menu::entries(Form::of(self.ui.env().idiom), &mcx, tile.as_ref())
                .into_iter()
                .enumerate()
            {
                if !is(&format!("pick.m.{i}")) {
                    continue;
                }
                self.open = Open::None;
                match e {
                    Entry::Play => crate::desk::request_play(&id),
                    Entry::FromStart => crate::desk::request_play_from_start(&id),
                    Entry::Overview => self.opened.push(id.clone()),
                    Entry::Watched => {
                        self.vm.send(LibraryIntent::SetWatched {
                            id: id.clone(),
                            on: true,
                        });
                        crate::desk::note_list_change();
                    }
                    Entry::Unwatched => {
                        self.vm.send(LibraryIntent::SetWatched {
                            id: id.clone(),
                            on: false,
                        });
                        crate::desk::note_list_change();
                    }
                    Entry::Remember => {
                        let on = !is_remembered(&self.favourites, tile.as_ref(), &id);
                        self.favourites.retain(|(f, _)| f != &id);
                        self.favourites.push((id.clone(), on));
                        self.vm
                            .send(LibraryIntent::SetWatchlist { id: id.clone(), on });
                        crate::desk::note_list_change();
                    }
                    Entry::Load if crate::live::current().is_some() => {
                        crate::desk::request_download(&id);
                    }
                    Entry::Load => {
                        self.load = LoadSpec::demo(tile.as_ref().map_or("", |t| t.title.as_str()));
                        self.open = Open::Load(id.clone());
                    }
                    Entry::PlayOn => {
                        self.open = Open::Devices(id.clone());
                        if Form::of(self.ui.env().idiom) == Form::Desktop {
                            self.pop.open(
                                crate::desk::device_menu(&mcx.host.play_on, "pick.g."),
                                swiftly_ui::popover::Anchor::Pointer(self.menu_at),
                                0.0,
                            );
                        }
                    }
                    Entry::Together => self.vm.request(TileRequest::Together { id: id.clone() }),
                    Entry::Remove | Entry::Unload => {}
                }
            }
        }
        if let Open::Devices(id) = self.open.clone() {
            for (i, (device, _)) in self.vm.menu_context().play_on.into_iter().enumerate() {
                if is(&format!("pick.g.{i}")) {
                    self.vm.request(TileRequest::PlayOn {
                        id: id.clone(),
                        device,
                    });
                    self.open = Open::None;
                }
            }
        }
        // After the devices: a click on one of them closes the popover too.
        if self.open == Open::None {
            self.pop.close();
        }
        if let Open::Load(id) = self.open.clone() {
            if is("load.go") || is("load.queue") || is("load.cell") || is("load.clean") {
                self.vm.request(TileRequest::Load { id });
                self.open = Open::None;
            } else if is("load.close") {
                self.open = Open::None;
            }
        }
        for i in 0..TABS.len() {
            if is(&format!("tab:{i}")) {
                self.tab = i;
            }
        }
        for t in self.vm.grid().tiles.iter().chain(self.vm.cards().iter()) {
            if is(&format!("tile:{}", t.row_key)) {
                self.opened.push(t.id.clone());
            }
        }
    }

    /// One gesture for tap and slide (`DragGesture(minimumDistance: 0)`), see [`Strip::touch`].
    fn rail_touch(&mut self, x: f32, y: f32) -> bool {
        let Some(r) = self.rail_part() else {
            return false;
        };
        if self.open != Open::None && !self.strip.is_touched() {
            return false;
        }
        let width = self.ui.env().size.w;
        let on = self.strip.touch(&r, x, y, width);
        self.try_jump();
        on
    }

    /// A new window size or scale.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }
    /// The tooltip to draw at `now` (tests).
    pub fn visible_tooltip(&self, now: f64) -> Option<(String, swiftly_layout::Rect)> {
        self.ui.visible_tooltip(now)
    }

    /// The text of the tooltip the last click hid.
    pub fn dismissed_tooltip(&self) -> Option<String> {
        self.ui.dismissed_tooltip()
    }

    /// Keeps a tooltip hidden that a click on the screen before hid.
    pub fn inherit_dismissed_tooltip(&mut self, text: Option<String>) {
        self.ui.inherit_dismissed_tooltip(text);
    }

    /// The pointer moved over the window (no button held): hover, cursor, tooltips.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
        self.drain();
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
        self.drain();
    }

    /// A wheel notch of `(dx, dy)` points at `(x, y)`.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        self.ui.wheel_scroll(x, y, dx, dy, now)
    }

    /// Home, End, Page up and down.
    pub fn scroll_key(&mut self, key: swiftly_ui::shortcuts::ScrollKey, now: f64) -> bool {
        self.ui.scroll_key(key, now)
    }

    /// The cursor under the pointer.
    pub fn cursor(&self) -> swiftly_ui::Cursor {
        self.ui.cursor()
    }

    /// A right click on a tile: the tile menu (the same rows as the long press sheet).
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let hit = self.ui.secondary_click(x, y, now);
        self.drain();
        hit
    }

    /// The menu key and Shift+F10: the menu of the tile that has the keyboard focus, its first row highlighted. False when
    /// nothing opened.
    pub fn open_menu_at_focus(&mut self, now: f64) -> bool {
        if self.pop.is_open() || !self.ui.secondary_at_focus(now) {
            return false;
        }
        self.drain();
        if !self.pop.is_open() {
            return false;
        }
        let first = swiftly_ui::NavKey::Arrow(swiftly_ui::Dir::Down);
        let _ = self.pop.key(first, true, now);
        true
    }

    /// The shortcut of `entry` (Ctrl+D, Ctrl+Shift+G) while the right-click menu is open. False when it did nothing.
    pub fn menu_shortcut(&mut self, entry: &Entry) -> bool {
        let Open::Menu(id) = self.open.clone() else {
            return false;
        };
        if !self.pop.is_open() {
            return false;
        }
        let tile = self.vm.grid().tiles.iter().find(|t| t.id == id).cloned();
        let mcx = tile_menu::rail_cx(false, is_remembered(&self.favourites, tile.as_ref(), &id));
        let entries = tile_menu::entries(Form::of(self.ui.env().idiom), &mcx, tile.as_ref());
        let Some(i) = entries.iter().position(|e| e == entry) else {
            return false;
        };
        self.tapped(&Action::from(format!("pick.m.{i}").as_str()));
        true
    }

    /// Arrow, Tab, Enter or Esc on the focus engine; Esc closes a sheet.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if self.pop.is_open() {
            match self.pop.key(key, down, now) {
                crate::desk::PopKey::Pick(a) => self.tapped(&a),
                crate::desk::PopKey::Closed => self.open = Open::None,
                crate::desk::PopKey::None => {}
            }
            return swiftly_ui::Outcome::None;
        }
        let out = self.ui.nav_key(key, down, now);
        self.drain();
        out
    }
    /// A finger goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        if self.rail_touch(x, y) {
            return;
        }
        self.press = (x, y);
        self.ui.touch_down(x, y, now);
        self.drain();
    }
    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        if self.strip.is_touched() {
            self.rail_touch(x, y);
            return;
        }
        self.ui.touch_move(x, y, now);
        self.drain();
    }
    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        if self.strip.release(now) {
            return;
        }
        self.ui.touch_up(x, y, now);
        self.drain();
    }
    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        let _ = self.strip.release(now);
        self.ui.touch_cancel(now);
        self.drain();
    }
    /// Asks again when the server did not answer, and stops waiting for slow libraries (see [`Recovery`]).
    fn recover(&mut self, now: f64) {
        let status = self.vm.status();
        // Titles are there, the next page did not come: the server went away while the page was open. It asks for that page
        // again on the same schedule ("Erneut versuchen" stood under the titles until someone pressed it).
        let further = !self.vm.grid().tiles.is_empty();
        let answer = if further {
            if status.load_more_failed {
                Answer::Offline
            } else if status.loading_more {
                Answer::Pending
            } else {
                Answer::Settled
            }
        } else {
            match status.status {
                LibraryStatus::Offline => Answer::Offline,
                LibraryStatus::Loading => Answer::Pending,
                _ => Answer::Settled,
            }
        };
        if self.away.ended(answer) {
            self.hub.server_back();
        }
        if self.recovery.retry_due(answer, now) {
            self.auto_retries += 1;
            self.vm.send(if further {
                LibraryIntent::LoadMore
            } else {
                LibraryIntent::Load
            });
        }
        if self.recovery.offering_overdue(self.offering.is_some(), now) {
            self.vm.send(LibraryIntent::Load);
        }
    }

    /// Takes the libraries of the section when they have arrived and starts the grid on them. The section behind the one
    /// in front calls this too, so its grid is loaded when it is opened (it showed skeleton tiles first).
    fn poll_offering(&mut self) {
        match self.offering.as_ref().map(|p| p.0.try_recv()) {
            Some(Ok((o, collections, playlists))) => {
                self.offering = None;
                let empty = !o.has_inventory();
                self.vm.follow_offering(o);
                self.vm.set_cards(collections, playlists);
                // Nothing of this kind on the account: the grid has no source to follow, it reads the section itself.
                if empty {
                    self.vm.send(LibraryIntent::Load);
                }
            }
            // The libraries could not be read: show the section as it is.
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.offering = None;
                self.vm.send(LibraryIntent::Load);
            }
            _ => {}
        }
    }

    /// Whether the libraries of the section are still on their way.
    pub fn awaiting_libraries(&self) -> bool {
        self.offering.is_some()
    }

    /// A frame of the section while another one is in front: it reads what has arrived, it draws nothing.
    pub fn pump(&mut self, now: f64) {
        self.now = now;
        self.poll_offering();
    }

    /// One frame at `now` ms.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        self.hub.open();
        self.hub.frame(now);
        self.recover(now);
        if let Some(text) = &self.vm.status().toggle_error {
            let since = *self.notice_since.get_or_insert(now);
            if now - since >= swiftly_ui::components::toast_ms(text) {
                self.notice_since = None;
                self.vm.dismiss_toggle_error();
            }
        } else {
            self.notice_since = None;
        }
        if !self.favourites.is_empty() {
            // A toggle this screen made is settled once the tile carries the same heart: from then on the tile speaks.
            let grid = self.vm.grid();
            self.favourites.retain(|(id, on)| {
                grid.tiles
                    .iter()
                    .find(|t| &t.id == id)
                    .is_some_and(|t| t.badges.contains(&swiftly_vm::Badge::Favorite) != *on)
            });
        }
        if let Some(rx) = &self.mosaic_rx {
            let mut all = (*self.mosaics).clone();
            let before = all.len();
            let mut changed = false;
            while let Ok((id, images)) = rx.try_recv() {
                changed |= all.get(&id) != Some(&images);
                all.insert(id, images);
            }
            if changed || all.len() != before {
                self.mosaics = Arc::new(all);
            }
        }
        self.poll_offering();
        self.sync();
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        self.drain();
        // The frame that ends a scroll moved the page after the chips were set: one more draws them where they belong.
        let behind = (chips_open(self.offset()) - self.chips.get()).abs() > 0.001;
        let wants = self.wants_frame() || behind;
        (list, wants)
    }
    /// The owner the picture hub knows this screen by (see `ImageHub::set_hidden`).
    pub(crate) fn hub_owner(&self) -> crate::hub::HubOwner {
        Rc::downgrade(&self.hub)
    }

    /// Shows the real pictures of the server through `hub` (without it the demo art stays).
    #[must_use]
    pub fn with_images(self, hub: Rc<crate::hub::ImageHub>) -> Self {
        self.hub.attach(hub);
        self
    }

    /// Waits for every picture and applies it (headless goldens).
    pub fn settle_images(&mut self, now: f64) {
        self.hub.settle(now);
    }

    /// Another frame is wanted.
    pub fn wants_frame(&self) -> bool {
        self.hub.busy()
            || self.ui.needs_frame()
            || self.strip.waits()
            || self.notice_since.is_some()
    }
    /// The services the renderers read.
    pub fn cx(&self) -> &Cx {
        self.ui.cx()
    }
    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &DrawList) -> RgbaImage {
        self.ui.render(list, Color::BLACK)
    }
    /// Focused key on tv.
    pub fn focused(&self) -> Option<swiftly_ui::FocusId> {
        self.ui.focused()
    }
    /// Sidebar width on desktop, for hit tests.
    pub fn sidebar() -> f32 {
        crate::sidebar_width::width()
    }
    /// Unused colour helper kept for symmetry with the other screens.
    #[doc(hidden)]
    pub fn ground() -> Color {
        color(color::SURFACE_BASE)
    }
}

impl Drop for LibraryScreen {
    /// `onDisappear { ScrollRemember.state[rememberKey] = offset }`.
    fn drop(&mut self) {
        self.leave();
    }
}

/// What the title menu of a section is made of: the offering and the cards of its collections and playlists.
type Offered = (
    swiftly_playback::section_offering::SectionOffering,
    Vec<Tile>,
    Vec<Tile>,
);

/// Asks the server for the libraries of the account that hold `series` or movies, and for its collections and video
/// playlists (`AppModel.offeringLoad`: mixed libraries count only where they hold titles of that kind; collections
/// need two titles of the kind, playlists one).
fn fetch_offering(
    w: &crate::live::Wiring,
    series: bool,
) -> (
    crate::login_screen::Pending<Offered>,
    std::sync::mpsc::Receiver<(String, Vec<swiftly_vm::ImageRef>)>,
) {
    let (tx, rx) = crate::login_screen::Pending::channel();
    let (mosaic_tx, mosaic_rx) = std::sync::mpsc::channel();
    let art = if series { "tvshows" } else { "movies" };
    let client = w.core.client_for(&w.account).ok();
    let host = w.core.host();
    let locale = host.locale.clone();
    let account = w.account.clone();
    if let Ok(server) = w.core.server_for(&w.account) {
        w.core.spawn(async move {
            let Ok((views, shares)) = crate::live_server::views_and_shares(&server).await else {
                return;
            };
            let (mut directory, mut playlists) = (None, None);
            if let Some(c) = &client {
                // The collections are the account's shared directory (the core keeps it for a minute for the home page,
                // the detail pages and this one): a library page that opens right after another asks nothing again.
                directory = swiftly_vm::account_directory(c, &host, &account).await;
                playlists = swiftly_library::client_ext::playlist_directory(c)
                    .await
                    .ok();
            }
            let offering = swiftly_playback::section_offering::SectionOffering::compose(
                art,
                &views,
                &shares,
                directory.as_ref(),
                playlists.as_ref(),
            );
            let (collections, lists) = client
                .as_ref()
                .map(|c| {
                    swiftly_vm::section_cards(
                        art,
                        directory.as_ref(),
                        playlists.as_ref(),
                        c,
                        locale.clone(),
                    )
                })
                .unwrap_or_default();
            let _ = tx.send((offering, collections, lists));
            // The collections without a picture of their own get the mosaic of their first posters (the Mac's
            // `AppModel.collectionPosters`: first four by year, ascending, in this section's kind).
            if let (Some(c), Some(d)) = (&client, directory.as_ref()) {
                let bare: Vec<_> = d
                    .collections(art)
                    .into_iter()
                    .filter(|col| {
                        !col.item
                            .image_tags
                            .as_ref()
                            .is_some_and(|t| t.contains_key("Primary"))
                    })
                    .collect();
                for col in &bare {
                    let _ = mosaic_tx.send((format!("collection:{}", col.id()), Vec::new()));
                }
                for col in &bare {
                    let source = ShelfSource::new(Some(col.id()), Some(art), true, &[]);
                    let query = swiftly_jellyfin::ItemsQuery {
                        parent_id: Some(col.id().to_owned()),
                        limit: 4,
                        sort_by: Sorting::Erscheinung.input_field().to_owned(),
                        sort_order: source.bearing(Sorting::Erscheinung).to_owned(),
                        recursive: source.recursive(),
                        include_item_types: source.types().into_iter().map(str::to_owned).collect(),
                        ..swiftly_jellyfin::ItemsQuery::default()
                    };
                    if let Ok(found) = c.items(&query).await {
                        let images = swiftly_vm::poster_tiles(&found.items, c, locale.clone())
                            .into_iter()
                            .filter_map(|t| t.image)
                            .collect();
                        let _ = mosaic_tx.send((format!("collection:{}", col.id()), images));
                    }
                }
            }
        });
    }
    (rx, mosaic_rx)
}

fn live_spec(kind: &Kind) -> LibrarySpec {
    let series = matches!(kind, Kind::Series);
    LibrarySpec {
        source: if series {
            ShelfSource::new(None, Some("tvshows"), false, &[])
        } else {
            ShelfSource::new(None, Some("movies"), false, &[])
        },
        genre: match kind {
            Kind::Genre(g) => Some(g.clone()),
            _ => None,
        },
        // Sort and filter are remembered per place like the Mac's `LibraryModel(rememberName:)`.
        remember_name: match kind {
            Kind::Movies => Some("movies".to_owned()),
            Kind::Series => Some("tvshows".to_owned()),
            Kind::Watchlist => Some("merkliste".to_owned()),
            _ => None,
        },
    }
}

/// Whether the tile menu says "Gemerkt": what this screen just toggled, else the heart the core put on the
/// tile (the Merkliste carries it on every title; a library list on the titles it knows).
fn is_remembered(over: &[(String, bool)], tile: Option<&swiftly_vm::Tile>, id: &str) -> bool {
    over.iter().rev().find(|(i, _)| i == id).map_or_else(
        || tile.is_some_and(|t| t.badges.contains(&swiftly_vm::Badge::Favorite)),
        |(_, on)| *on,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_ui::Idiom;

    /// A list over a server that hands out `pages` in turn, each as its first title, the one after its last and the total;
    /// `None` is a server that does not answer. The first page is asked for at once.
    pub(crate) fn list_of(
        pages: &[Option<(usize, usize, usize)>],
    ) -> (LibraryVm<AppTransport>, Arc<AppTransport>) {
        let net = pages
            .iter()
            .fold(swiftly_net::MockTransport::new(), |net, page| {
                let Some((from, to, total)) = page else {
                    return net
                        .route_error("/Items", swiftly_net::ErrorKind::Network { code: -1009 });
                };
                let titles: Vec<String> = (*from..*to)
                    .map(|n| format!(r#"{{"Id":"m{n}","Name":"Film {n}","Type":"Movie"}}"#))
                    .collect();
                let body = format!(
                    r#"{{"Items":[{}],"TotalRecordCount":{total}}}"#,
                    titles.join(",")
                );
                net.route("/Items", 200, &body)
            });
        let net = Arc::new(AppTransport::Mock(net));
        let vm = LibraryVm::new(
            Arc::clone(&net),
            browse::host(),
            Arc::new(MemoryKeyValue::new()),
            LibrarySpec {
                source: ShelfSource::new(Some("lib-movies"), Some("movies"), false, &[]),
                genre: None,
                remember_name: None,
            },
            Some(browse::account()),
        )
        .expect("a view model");
        // Not by name: that order reads the whole list at once and pages through it itself.
        if vm.status().sorting == Sorting::Latest {
            vm.send(LibraryIntent::Load);
        } else {
            vm.send(LibraryIntent::SetSorting {
                sorting: Sorting::Latest,
            });
        }
        (vm, net)
    }

    /// How many pages the server was asked for.
    pub(crate) fn pages_asked(net: &AppTransport) -> usize {
        let AppTransport::Mock(net) = net else {
            panic!("a scripted server");
        };
        net.requests()
            .iter()
            .filter(|r| r.url.path().ends_with("/Items"))
            .count()
    }

    fn drawn(frame: &mut impl FnMut()) {
        for _ in 0..80 {
            frame();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// The server counts more titles than it hands out (series without episodes).
    pub(crate) const HOLLOW: [Option<(usize, usize, usize)>; 6] = [
        Some((0, 1, 2)),
        Some((1, 1, 2)),
        Some((0, 1, 3)),
        Some((1, 1, 3)),
        Some((0, 1, 4)),
        Some((1, 1, 4)),
    ];

    /// Over [`HOLLOW`]: each time the list is taken over in place, the empty page behind the tiles that already stand is
    /// asked for once, and the grey tiles go; then it is quiet. `frame` draws the page with `list`.
    pub(crate) fn asks_for_the_end_after_every_reload(
        mut frame: impl FnMut(),
        list: &LibraryVm<AppTransport>,
        net: &AppTransport,
    ) {
        for round in 0..3 {
            if round > 0 {
                list.send(LibraryIntent::Load);
            }
            drawn(&mut frame);
            assert!(!list.status().more_available, "grey tiles, round {round}");
            assert_eq!(pages_asked(net), 2 * (round + 1), "round {round}");
        }
    }

    /// The next page fails: it is not asked for again on every frame, but once more after the list was read again.
    pub(crate) const FAILING: [Option<(usize, usize, usize)>; 4] =
        [Some((0, 1, 2)), None, Some((0, 1, 2)), Some((1, 1, 2))];

    pub(crate) fn asks_again_only_after_a_reload(
        mut frame: impl FnMut(),
        list: &LibraryVm<AppTransport>,
        net: &AppTransport,
    ) {
        drawn(&mut frame);
        assert!(list.status().more_available);
        assert_eq!(pages_asked(net), 2, "not on every frame");
        list.send(LibraryIntent::Load);
        drawn(&mut frame);
        assert!(!list.status().more_available, "grey tiles");
        assert_eq!(pages_asked(net), 4);
    }

    /// A library page of `size` over `pages`.
    fn page_over(
        pages: &[Option<(usize, usize, usize)>],
        size: Size,
    ) -> (LibraryScreen, Arc<AppTransport>) {
        let (vm, net) = list_of(pages);
        let env = Env::new(size, 1.0, Idiom::Desktop);
        let mut s = LibraryScreen::new(env, Cx::deterministic(), &Kind::Movies, Scenario::Ready);
        s.vm = vm;
        (s, net)
    }

    fn drawing(s: &mut LibraryScreen) -> impl FnMut() + '_ {
        let mut now = 0.0;
        move || {
            now += 16.0;
            let _ = s.frame(now);
        }
    }

    /// Grey tiles stayed at the end of the list after "Leere Serien ausblenden" was turned off and on.
    #[test]
    fn a_library_read_again_in_place_asks_for_its_end_again() {
        let (mut s, net) = page_over(&HOLLOW, Size::new(1280.0, 800.0));
        let list = s.vm.clone();
        asks_for_the_end_after_every_reload(drawing(&mut s), &list, &net);
    }

    /// How many tiles of the grey row behind the grid are drawn (`bone`: a field in the colour of a control, as wide as a tile).
    fn grey_tiles(s: &mut LibraryScreen, now: f64) -> usize {
        let grey = color(color::SURFACE_CONTROL);
        let env = s.ui.env();
        let g = browse::grid(&browse::metrics(env), env.size.w);
        let (list, _) = s.frame(now);
        list.quads()
            .iter()
            .filter(|q| q.color == grey && (q.rect.w - g.w).abs() < 1.0 && q.rect.h > g.w)
            .count()
    }

    /// Waits until the server's first page stands, without drawing: the page after it has not been asked for.
    fn first_page_there(s: &LibraryScreen) {
        for _ in 0..400 {
            if !s.vm.grid().tiles.is_empty() && !s.vm.status().refreshing {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("no first page");
    }

    /// The server counts the hidden empty series too; a list that is read to its end counts what it shows (F-598). Grey tiles
    /// stand only while a page is still to come, also after the switch was turned (the list is read again in place).
    #[test]
    fn grey_tiles_stand_only_while_a_page_is_still_to_come() {
        let (mut s, _) = page_over(&HOLLOW, Size::new(1280.0, 800.0));
        first_page_there(&s);
        assert!(grey_tiles(&mut s, 0.0) > 0, "the second page is to come");
        for round in 0..3 {
            if round > 0 {
                s.vm.send(LibraryIntent::Load);
            }
            drawn(&mut drawing(&mut s));
            let (grid, status) = (s.vm.grid(), s.vm.status());
            assert!(!status.more_available);
            assert_eq!(grid.tiles.len() as i64, grid.total, "what is there");
            assert_eq!(grey_tiles(&mut s, 5_000.0), 0, "round {round}");
        }
    }

    /// Five series at the front and two at the end are hidden. The second page brings only titles that are there
    /// already, so the tile at the end stays the same and the last page has to be asked for from it once more.
    #[test]
    fn a_page_without_a_new_title_does_not_leave_grey_tiles() {
        let (mut s, net) = page_over(
            &[
                Some((5, 100, 102)),
                Some((95, 100, 102)),
                Some((100, 100, 102)),
            ],
            Size::new(1280.0, 9000.0),
        );
        drawn(&mut drawing(&mut s));
        assert_eq!(s.vm.grid().tiles.len(), 95);
        assert_eq!(pages_asked(&net), 3, "every page once");
        assert!(!s.vm.status().more_available);
        assert_eq!(grey_tiles(&mut s, 5_000.0), 0);
    }

    #[test]
    fn a_library_asks_for_a_failed_page_again_after_a_reload_only() {
        let (mut s, net) = page_over(&FAILING, Size::new(1280.0, 800.0));
        let list = s.vm.clone();
        asks_again_only_after_a_reload(drawing(&mut s), &list, &net);
    }

    /// The first load asks for every page once.
    #[test]
    fn a_library_asks_for_every_page_once() {
        let (mut s, net) = page_over(
            &[Some((0, 100, 150)), Some((100, 150, 150))],
            Size::new(1280.0, 9000.0),
        );
        drawn(&mut drawing(&mut s));
        assert_eq!(s.vm.grid().tiles.len(), 150);
        assert_eq!(pages_asked(&net), 2);
    }

    #[test]
    fn a_silence_ends_once_with_the_first_answer() {
        use Answer::{Offline, Pending, Settled};
        let mut s = Silence::default();
        let seen: Vec<bool> = [
            Pending, Settled, Offline, Pending, Offline, Settled, Settled,
        ]
        .into_iter()
        .map(|a| s.ended(a))
        .collect();
        assert_eq!(seen, [false, false, false, false, false, true, false]);
    }

    /// The pauses depend on the frame time only: whether the load behind a retry has answered by the next frame
    /// (offline again) or not yet (pending) must not change when the next retry happens.
    #[test]
    fn retry_pauses_do_not_depend_on_how_fast_a_load_answers() {
        use Answer::{Offline, Pending, Settled};
        let run = |between: Answer| {
            let mut r = Recovery::default();
            let mut due = Vec::new();
            for (now, seen) in [
                (0.0, Offline),
                (3_100.0, Offline),
                (8_000.0, between),
                (9_200.0, between),
                (21_300.0, between),
            ] {
                if r.retry_due(seen, now) {
                    due.push(now);
                }
            }
            due
        };
        assert_eq!(run(Offline), vec![3_100.0, 9_200.0, 21_300.0]);
        assert_eq!(run(Pending), run(Offline));
        // The whole schedule, each pause counted from the try before it.
        let mut r = Recovery::default();
        let due: Vec<u32> = (0..=140)
            .filter(|s| r.retry_due(Offline, f64::from(*s) * 1000.0))
            .collect();
        assert_eq!(due, [3, 9, 21, 45, 75, 105, 135]);
        // A first load that has not answered starts nothing; an answer ends the schedule.
        let mut r = Recovery::default();
        assert!(!r.retry_due(Pending, 10_000.0));
        assert!(!r.retry_due(Offline, 10_000.0));
        assert!(!r.retry_due(Settled, 11_000.0));
        assert!(
            !r.retry_due(Offline, 12_000.0),
            "a new schedule starts from 3 s"
        );
        assert!(r.retry_due(Offline, 15_000.0));
    }

    /// F-433: a film or series page that met a silent server stood on "Erneut versuchen" until someone pressed it.
    #[test]
    fn a_title_page_asks_on_the_schedule_and_at_once_when_the_server_is_back() {
        use Answer::{Offline, Pending, Settled};
        let mut w = TitleWait::new(4);
        assert!(!w.due(4, Pending, 0.0), "the first load");
        assert!(!w.due(4, Offline, 1_000.0));
        assert!(w.due(4, Offline, 4_000.0), "3 s after the silence");
        assert!(!w.due(4, Pending, 4_100.0));
        assert!(!w.due(4, Offline, 5_000.0));
        assert!(w.due(5, Offline, 5_100.0), "the server is back");
        assert!(!w.due(5, Offline, 5_200.0), "one return, one try");
        assert!(!w.due(6, Pending, 5_300.0));
        assert!(
            w.due(6, Offline, 5_400.0),
            "back while a load was on its way"
        );
        assert!(!w.due(6, Settled, 60_000.0));
        assert!(
            !w.due(7, Settled, 61_000.0),
            "a page with its answer asks nothing"
        );
        assert!(!w.due(7, Offline, 62_000.0), "an older return is no reason");
        assert_eq!(w.tries(), 3);
    }

    #[test]
    fn a_title_page_nobody_looks_at_asks_nothing_and_starts_over_in_front() {
        let mut w = TitleWait::new(0);
        assert!(!w.due(0, Answer::Offline, 0.0));
        w.set_front(false);
        assert!(!w.due(0, Answer::Offline, 60_000.0));
        w.set_front(true);
        assert!(!w.due(0, Answer::Offline, 61_000.0));
        assert!(w.due(0, Answer::Offline, 64_000.0));
        w.set_front(false);
        assert!(!w.due(1, Answer::Offline, 65_000.0));
        w.set_front(true);
        assert!(
            w.due(1, Answer::Offline, 66_000.0),
            "the server came back meanwhile"
        );
    }

    fn screen(idiom: Idiom, size: Size) -> LibraryScreen {
        let env = Env::new(size, 1.0, idiom);
        let mut s = LibraryScreen::new(env, Cx::deterministic(), &Kind::Movies, Scenario::Ready);
        let _ = s.frame(0.0);
        s
    }

    /// Frames until the core has the sheet's decades and languages (they arrive from a pool thread).
    fn until_facets(s: &mut LibraryScreen) {
        let started = std::time::Instant::now();
        let mut now = 0.0;
        while s.filter.lines.iter().any(|l| l.choice.is_none()) || s.filter.lines.len() < 8 {
            assert!(
                started.elapsed().as_secs() < 10,
                "the facets did not arrive"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
            now += 16.0;
            let _ = s.frame(now);
        }
    }

    fn line_of(s: &LibraryScreen, label: &str) -> usize {
        s.filter
            .lines
            .iter()
            .position(|l| l.label == label)
            .unwrap_or_else(|| panic!("no line {label}: {:?}", s.filter.lines))
    }

    /// The Merkliste: a failed load without titles is the error page, whatever the sidebar knows; only an answered empty list
    /// says that nothing is bookmarked yet.
    #[test]
    fn a_merkliste_that_could_not_be_read_is_not_called_empty() {
        for (scenario, failed) in [(Scenario::Offline, true), (Scenario::Empty, false)] {
            let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
            let mut s = LibraryScreen::new(env, Cx::deterministic(), &Kind::Watchlist, scenario);
            for i in 0..40 {
                let _ = s.frame(f64::from(i) * 16.0);
            }
            let words = format!("{:?}", s.a11y_nodes());
            assert_eq!(
                words.contains(swiftly_l10n::tr("Erneut versuchen")),
                failed,
                "{words}"
            );
            assert_eq!(
                words.contains(swiftly_l10n::tr("Noch nichts gemerkt")),
                !failed,
                "{words}"
            );
        }
    }

    /// `ShelfControls`: the chips stand over a library with titles and over one a filter emptied, not over an empty one.
    #[test]
    fn an_empty_library_has_no_filter_and_no_sorting() {
        for (scenario, there) in [(Scenario::Ready, true), (Scenario::Empty, false)] {
            let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
            let mut s = LibraryScreen::new(env, Cx::deterministic(), &Kind::Series, scenario);
            for i in 0..40 {
                let _ = s.frame(f64::from(i) * 16.0);
            }
            for key in ["lib.filter", "lib.sort"] {
                assert_eq!(s.ui.frame_of(key).is_some(), there, "{key}");
            }
            if !there {
                // The filter that leaves nothing can be taken back.
                s.vm.send(LibraryIntent::SetFilter {
                    filter: LibraryFilter::Begun,
                });
                let started = std::time::Instant::now();
                let mut now = 1_000.0;
                while s.ui.frame_of("lib.filter").is_none() {
                    assert!(started.elapsed().as_secs() < 10, "no chips");
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    now += 16.0;
                    let _ = s.frame(now);
                }
            }
        }
    }

    /// `ValueRail`: the chips fade out over the first 44 pt of the scroll, take no press once they are half gone, and come
    /// back at the top.
    #[test]
    fn the_chips_leave_with_the_scroll_and_come_back() {
        let mut s = screen(Idiom::Desktop, Size::new(1280.0, 800.0));
        let mut now = 0.0;
        let at = s.ui.frame_of("lib.filter").expect("the chip");
        let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
        // How much of the row shows with the page scrolled to `to`.
        let shown = |s: &mut LibraryScreen, now: &mut f64, to: f64| {
            s.ui.jump_first_scroll(Axis::Vertical, to);
            for _ in 0..3 {
                *now += 16.0;
                let _ = s.frame(*now);
            }
            s.chips.get()
        };
        let tap = |s: &mut LibraryScreen, now: &mut f64| {
            s.touch_down(x, y, *now);
            s.touch_up(x, y, *now + 16.0);
            *now += 32.0;
            let _ = s.frame(*now);
            s.open.clone()
        };
        let named = |s: &LibraryScreen| {
            let words = format!("{:?}", s.a11y_nodes());
            words.contains(label(&SORTINGS, s.vm.status().sorting))
        };
        for (to, want) in [
            (0.0, 1.0),
            (11.0, 0.75),
            (33.0, 0.25),
            (44.0, 0.0),
            (400.0, 0.0),
        ] {
            let is = shown(&mut s, &mut now, to);
            assert!((is - want).abs() < 0.01, "at {to}: {is}");
            assert_eq!(named(&s), want > 0.5, "at {to}");
        }
        assert!(
            tap(&mut s, &mut now) != Open::Filter,
            "a hidden chip opens nothing"
        );
        shown(&mut s, &mut now, 0.0);
        assert!(named(&s));
        assert!(tap(&mut s, &mut now) == Open::Filter);
    }

    /// The same on the picture: the word on the chip is white at the top and gone after 44 pt.
    #[test]
    fn a_scrolled_library_draws_no_chips() {
        let mut s = screen(Idiom::Desktop, Size::new(1280.0, 800.0));
        let [x, y, w, h] = s.ui.frame_of("lib.sort").expect("the chip");
        let mut white = |to: f64, now: f64| {
            s.ui.jump_first_scroll(Axis::Vertical, to);
            for i in 0..40 {
                let _ = s.frame(now + f64::from(i) * 16.0);
            }
            let (list, _) = s.frame(now + 700.0);
            let img = s.render_software(&list);
            (x as usize + 4..(x + w) as usize - 4)
                .flat_map(|x| (y as usize + 6..(y + h) as usize - 6).map(move |y| (x, y)))
                .filter(|&(x, y)| img.pixel(x, y)[..3].iter().all(|v| *v > 215))
                .count()
        };
        let (rest, gone) = (white(0.0, 100.0), white(60.0, 1_000.0));
        assert!(rest > 40, "{rest}");
        assert_eq!(gone, 0);
        assert_eq!(white(0.0, 2_000.0), rest);
    }

    /// A changed sorting starts the grid at the top again (Mac: `position.scrollTo(edge: .top)` on a new `shelf.identifier`);
    /// the first load does not touch the offset.
    #[test]
    fn a_new_sorting_scrolls_the_grid_to_the_top() {
        let mut s = screen(Idiom::Desktop, Size::new(1280.0, 500.0));
        let mut now = 0.0;
        let frames = |s: &mut LibraryScreen, now: &mut f64, n: u32| {
            for _ in 0..n {
                std::thread::sleep(std::time::Duration::from_millis(5));
                *now += 16.0;
                let _ = s.frame(*now);
            }
        };
        frames(&mut s, &mut now, 40);
        let filter = s.ui.frame_of("lib.filter").expect("visible filter");
        let jumped = s.ui.jump_first_scroll(Axis::Vertical, 400.0);
        frames(&mut s, &mut now, 5);
        let scrolled = s.offset();
        assert_eq!(
            s.ui.frame_of("lib.filter"),
            Some(filter),
            "filter stays pinned"
        );
        let (draw, _) = s.frame(now);
        assert!(
            draw.quads().iter().any(|q| {
                q.kind == swiftly_render::QuadKind::BackdropBlur && q.rect.h > filter[1]
            }),
            "the veil reaches under the pinned rows"
        );
        assert!(
            scrolled > 100.0,
            "the grid scrolled away from the top: {scrolled} (jump {jumped})"
        );
        let was = s.vm.status().sorting;
        let other = SORTINGS
            .iter()
            .map(|(x, _)| *x)
            .find(|x| *x != was)
            .unwrap();
        s.vm.send(LibraryIntent::SetSorting { sorting: other });
        frames(&mut s, &mut now, 60);
        assert_eq!(
            s.offset(),
            0.0,
            "a new sorting starts at the top (was {scrolled})"
        );
    }

    /// The sort menu turns the list around, as the Mac's sheet does under "Reihenfolge".
    #[test]
    fn the_sort_menu_has_both_directions() {
        let mut s = screen(Idiom::Desktop, Size::new(1280.0, 800.0));
        s.tapped(&Action::from("lib.sort"));
        assert!(s.pop.is_open());
        let was = s.vm.status().descending;
        let turned = format!("pick.d.{}", u8::from(!was));
        s.tapped(&Action::from(turned.as_str()));
        assert_eq!(s.vm.status().descending, !was);
        assert!(!s.pop.is_open(), "a pick closes the menu");
        let rows = sort_menu(&s.vm.status(), "a", "b");
        let checked: Vec<&str> = rows
            .iter()
            .filter_map(|r| match r {
                MenuEntry::Item(i) if i.checked => Some(i.label.as_str()),
                _ => None,
            })
            .collect();
        let way = if was { "Aufsteigend" } else { "Absteigend" };
        assert_eq!(checked, [label(&SORTINGS, s.vm.status().sorting), way]);
    }

    /// The devices of "Abspielen auf …" shared their action names with the two directions of the sort menu: a click on one
    /// of the first two turned the list around and nothing played. The first direction is "Aufsteigend", so the list stands
    /// the other way here.
    #[test]
    fn a_click_on_the_first_device_plays_there_and_leaves_the_sorting_alone() {
        for (idiom, size) in [
            (Idiom::Desktop, Size::new(1280.0, 800.0)),
            (Idiom::Phone, Size::new(390.0, 844.0)),
        ] {
            let mut s = screen(idiom, size);
            let mut now = 0.0;
            let frames = |s: &mut LibraryScreen, now: &mut f64| {
                for _ in 0..40 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    *now += 16.0;
                    let _ = s.frame(*now);
                }
            };
            s.vm.send(LibraryIntent::SetDescending { descending: true });
            frames(&mut s, &mut now);
            let tile = s.vm.grid().tiles.first().cloned().expect("a title");
            let sorted = |s: &LibraryScreen| (s.vm.status().sorting, s.vm.status().descending);
            let before = sorted(&s);
            assert!(before.1);
            let _ = s.vm.take_requests();
            let mcx =
                tile_menu::rail_cx(false, is_remembered(&s.favourites, Some(&tile), &tile.id));
            let play_on = tile_menu::entries(Form::of(idiom), &mcx, Some(&tile))
                .iter()
                .position(|e| *e == Entry::PlayOn)
                .expect("the menu offers it");
            s.open = Open::Menu(tile.id.clone());
            s.menu_at = swiftly_layout::Point::new(400.0, 300.0);
            s.tapped(&Action::from(format!("pick.m.{play_on}").as_str()));
            frames(&mut s, &mut now);
            // The demo host has one device: the popover's panel is its row.
            let row = if idiom == Idiom::Desktop {
                "menu-panel"
            } else {
                "pick.g.0"
            };
            let [x, y, w, h] = s.ui.frame_of(row).expect("the device's row");
            s.touch_down(x + w / 2.0, y + h / 2.0, now);
            s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
            let (device, _) = mcx.host.play_on[0].clone();
            let id = tile.id;
            assert_eq!(s.vm.take_requests(), [TileRequest::PlayOn { id, device }]);
            assert_eq!(sorted(&s), before);
            assert_eq!(s.open, Open::None);
            assert!(!s.pop.is_open(), "the click closes the menu");
        }
    }

    #[test]
    fn the_desktop_popover_shows_the_cores_rows_and_the_picks_combine() {
        let mut s = screen(Idiom::Desktop, Size::new(1280.0, 800.0));
        assert_eq!(s.filter.pill, "Alle");
        s.show("filter");
        assert!(s.pop.is_open(), "the pill opens the popover");
        until_facets(&mut s);
        let text: Vec<_> = s
            .filter
            .lines
            .iter()
            .map(|l| (l.heading.as_deref(), l.label.as_str()))
            .collect();
        assert_eq!(
            text[..4],
            [
                (None, "Alle"),
                (None, "Angefangen"),
                (None, "Merkliste"),
                (None, "Ungesehen")
            ]
        );
        assert_eq!(
            text[4..7],
            [
                (Some("Erscheinungsjahr"), "Alle Jahre"),
                (None, "2020\u{2013}2029"),
                (None, "2010\u{2013}2019"),
            ]
        );
        assert!(
            text.contains(&(Some("Sprache"), "Alle Sprachen")),
            "{text:?}"
        );

        // A decade, then a language, then a status: each one stays when the next is picked.
        let decade = line_of(&s, "2010\u{2013}2019");
        s.open = Open::Filter;
        s.tapped(&Action::from(format!("pick.f.{decade}").as_str()));
        assert_eq!(s.open, Open::None);
        assert!(!s.pop.is_open(), "a pick closes the popover");
        assert_eq!(
            s.vm.status().years,
            Some(swiftly_library::YearSpan::decade(2010))
        );
        let german = line_of(&s, "Deutsch");
        s.open = Open::Filter;
        s.tapped(&Action::from(format!("pick.f.{german}").as_str()));
        let unwatched = line_of(&s, "Ungesehen");
        s.open = Open::Filter;
        s.tapped(&Action::from(format!("pick.f.{unwatched}").as_str()));
        let _ = s.frame(5000.0);
        let status = s.vm.status();
        assert_eq!(status.filter, LibraryFilter::Unwatched);
        assert_eq!(status.language.as_deref(), Some("deu"));
        assert_eq!(
            s.filter.pill,
            "Ungesehen \u{b7} 2010\u{2013}2019 \u{b7} Deutsch"
        );
        let picked: Vec<_> = s
            .filter
            .lines
            .iter()
            .filter(|l| l.selected)
            .map(|l| l.label.as_str())
            .collect();
        assert_eq!(picked, ["Ungesehen", "2010\u{2013}2019", "Deutsch"]);

        // "Alle Jahre" lifts only the years.
        let all_years = line_of(&s, "Alle Jahre");
        s.open = Open::Filter;
        s.tapped(&Action::from(format!("pick.f.{all_years}").as_str()));
        let _ = s.frame(6000.0);
        assert_eq!(s.filter.pill, "Ungesehen \u{b7} Deutsch");
        s.clear_filters();
        let _ = s.frame(7000.0);
        assert_eq!(s.filter.pill, "Alle");
    }

    /// `MainView`: the shows offer "Alle", "Angefangen" and "Merkliste"; a stored "Ungesehen" of before lets go of the list.
    #[test]
    fn the_shows_offer_no_unwatched_and_let_go_of_a_stored_one() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = LibraryScreen::new(env, Cx::deterministic(), &Kind::Series, Scenario::Ready);
        s.vm.send(LibraryIntent::SetFilter {
            filter: LibraryFilter::Unwatched,
        });
        for i in 0..10 {
            let _ = s.frame(f64::from(i) * 16.0);
        }
        assert_eq!(s.vm.status().filter, LibraryFilter::All);
        assert!(s.filter.lines.iter().all(|l| l.label != "Ungesehen"));
        assert!(s.filter.lines.iter().any(|l| l.label == "Merkliste"));
    }

    #[test]
    fn a_switched_off_watchlist_is_no_filter() {
        use LibraryFilter::{All, Begun, Unwatched, Watchlist};
        assert_eq!(
            offered_filters(false, true),
            [All, Begun, Watchlist, Unwatched]
        );
        assert_eq!(offered_filters(false, false), [All, Begun, Unwatched]);
        assert_eq!(offered_filters(true, true), [All, Begun, Watchlist]);
        assert_eq!(offered_filters(true, false), [All, Begun]);
    }

    #[test]
    fn the_touch_sheet_draws_the_same_lines_with_headings() {
        let mut s = screen(Idiom::Phone, Size::new(390.0, 844.0));
        s.show("filter");
        until_facets(&mut s);
        let _ = s.frame(2000.0);
        assert!(s.sheet_open());
        assert!(!s.pop.is_open(), "touch has a bottom sheet, no popover");
        let heads: Vec<_> = s
            .filter
            .lines
            .iter()
            .filter_map(|l| l.heading.as_deref())
            .collect();
        assert_eq!(heads, ["Erscheinungsjahr", "Sprache"]);
        assert_eq!(s.filter.title, "Filtern");
    }
}
