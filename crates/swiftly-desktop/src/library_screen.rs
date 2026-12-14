//! The Library grid screen (Movies, Series, one genre) of the shared Rust UI, drawn from `LibraryVm` parts for `touch`,
//! `desktop` and `tv`. Differences from the Swift screens are noted in the code.

use crate::browse::{self, Art, Grid, Metrics, Scenario, SheetRow};
use crate::home::{Bar, Form, TABS, empty_state, fill_frame, ins};
use crate::hub::HubSlotExt;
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
use swiftly_rules::alphabet_index::{AlphabetIndex, Entry as IndexEntry};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::popover::{Anchor, MenuEntry, MenuItem};
use swiftly_ui::{Action, Cx, Env, Node, Ui, UiEvent};
use swiftly_vm::{
    GridPart, LibraryIntent, LibraryList, LibrarySpec, LibraryStatus, LibraryStatusPart, LibraryVm,
    Tile, TileRequest,
};

thread_local! {
    /// `ScrollRemember.state`: scroll offsets of library pages, kept while the page is gone (Detail on top, bar switch).
    static REMEMBER: RefCell<HashMap<String, f64>> = RefCell::new(HashMap::new());
}

/// Width of the letter strip (`AlphabetRail.width`).
const RAIL_WIDTH: f32 = 22.0;
/// How far left of the drawn strip a pointer still hits it (the strip itself stays the iOS size).
const RAIL_HIT_SLOP: f32 = 8.0;

/// The sort orders in the menu (`Sorting.allCases`) and their labels.
pub const SORTINGS: [(Sorting, &str); 4] = [
    (Sorting::Name, "Nach Name"),
    (Sorting::Latest, "Zuletzt"),
    (Sorting::Rating, "Bewertung"),
    (Sorting::Erscheinung, "Jahr"),
];
/// The filters in the menu (`LibraryFilter.allCases`) and their labels.
pub const FILTERS: [(LibraryFilter, &str); 4] = [
    (LibraryFilter::All, "Alle"),
    (LibraryFilter::Begun, "Angefangen"),
    (LibraryFilter::Watchlist, "Merkliste"),
    (LibraryFilter::Unwatched, "Ungesehen"),
];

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
    fn of(vm: &LibraryVm<AppTransport>) -> FilterView {
        let sheet = vm.filter_sheet(&LibraryFilter::ALL);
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
    rail: Option<RailPart>,
    pictures: u64,
    pop: crate::desk::Pop,
}

/// What the letter strip draws.
#[derive(Clone, PartialEq)]
struct RailPart {
    shown: Vec<IndexEntry>,
    lit: Option<String>,
    row: f32,
    top: f32,
    height: f32,
}

struct Ctx {
    art: Art,
    icons: Icons,
    title: String,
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

/// `HintStrip`: a capsule 34 high on `raised` with a 1 px `margin` border, read out as a status line.
fn notice_strip(cx: &Cx, text: &str) -> Node {
    crate::detail_screen::txt(
        cx,
        text,
        swiftly_design::TextStyle {
            size: 15.0,
            weight: 400,
            tracking: 0.0,
            uppercase: false,
        },
        color::TEXT_PRIMARY,
        Some(1),
    )
    .padding(ins(0.0, 14.0, 0.0, 14.0))
    .frame(None, Some(34.0), Alignment::CENTER)
    .background(
        Node::rect(color(color::SURFACE_RAISED), 17.0).paint(swiftly_ui::Paint::Stroke {
            color: color(color::SURFACE_FOCUS),
            width: 1.0,
            radius: 17.0,
        }),
        Alignment::CENTER,
    )
    .a11y_label(swiftly_ui::a11y::Role::Status, text)
    .key("notice")
    .on_tap(Action::from("notice"))
    .appear_from(0.97, 0.0)
    .exit_to(0.97, 0.0)
}

fn body(cx: &Cx, env: &Env, p: &Parts, ctx: &Ctx) -> Node {
    let m: Metrics = browse::metrics(env);
    let g: Grid = browse::grid(&m, env.size.w);
    let mut col: Vec<Node> = Vec::new();
    // The Merkliste is a page of its own (Mac `WatchlistView`): its title is fixed, no libraries menu, no filter pill (the
    // filter IS the page). The view model's list is the movies library's, so it must not rename the page.
    let watch = p.bar.tab == 4;
    let list = p.list.as_ref().filter(|_| !watch);
    let menu = list.is_some_and(|l| l.is_menu);
    let shown_title = list.map_or(ctx.title.as_str(), |l| l.title.as_str());
    let cards = list.is_some_and(|l| l.cards);
    if menu {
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
    } else if m.form == Form::Desktop {
        col.push(browse::heading(cx, &m, shown_title));
    }
    let tv = m.form == Form::Tv;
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
                        Some("squares-four"),
                        label(&KINDS, p.kind),
                        "lib.kind",
                    )
                } else {
                    browse::popup_chip(cx, &ctx.icons, None, &p.filter.pill, "lib.filter")
                });
                row.push(browse::popup_chip(
                    cx,
                    &ctx.icons,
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
            row.push(Node::spacer());
            row.push(if p.grid.total > 0 && (m.form != Form::Desktop || watch) {
                browse::count_mark(cx, p.grid.total, tv)
            } else {
                Node::fixed(0.0, 0.0)
            });
            row
        },
    )
    .padding(ins(if tv { 0.0 } else { 14.0 }, m.edge, 0.0, m.edge))
    .frame(
        None,
        Some(if tv { 56.0 } else { 30.0 + 14.0 }),
        Alignment::TOP_LEADING,
    );
    col.push(controls);
    // A failed Merken or a failed refresh of this list: the old list stays, a strip under the pills says why
    // (`HintStrip` of the title page; the screen withdraws it after 3 s through `dismiss_toggle_error`).
    if let Some(text) = &p.status.toggle_error {
        col.push(notice_strip(cx, text).padding(ins(0.0, m.edge, 8.0, m.edge)));
    }
    // tv: the grid starts `capsuleRailPadding` (48) under the 56 high chip row.
    let grid_pad = ins(if tv { 48.0 } else { 22.0 }, m.edge, 0.0, m.edge);
    match (p.status.status, p.grid.tiles.is_empty()) {
        _ if cards => {
            // Collections and playlists in the same grid with the same tile; the count line stands where the year does.
            let (cx2, icons2, art2, m2, g2) = (cx.clone(), ctx.icons.clone(), ctx.art.clone(), m, g);
            let (cards, mosaics) = (Arc::new(p.cards.clone()), Arc::clone(&p.mosaics));
            let row = Size::new(
                g.columns as f32 * g.w + (g.columns - 1) as f32 * g.gap,
                g.h + 8.0 + browse::text_height(cx, &m),
            );
            let rows = browse::lazy_rows(m.form != Form::Tv, cards.len(), g.columns, g.gap, m.row_gap, row, move |i| {
                let t = &cards[i];
                let mosaic = mosaics.get(&t.id).map(Vec::as_slice);
                browse::grid_tile_with(&cx2, &icons2, &m2, &art2, t, &g2, &format!("c:{i}"), mosaic)
            });
            col.push(rows.padding(grid_pad).reveal_as("lib.grid"));
        }
        (LibraryStatus::Loading, _) => col.push(browse::grid_placeholder(&m, &g, 2).padding(grid_pad).reveal_as("lib.loading")),
        (LibraryStatus::Offline, true) => {
            let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
                "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
            ));
            col.push(empty_state(
                cx,
                &ctx.icons,
                "hard-drive-x",
                &title,
                &text,
                swiftly_l10n::tr("Erneut versuchen"),
            )
            .padding(ins(80.0, 0.0, 0.0, 0.0)))
        }
        // The Merkliste page itself: its filter is the page, so "pick another filter" would make no sense here.
        (_, true) if watch => col.push(
            empty_state(
                cx,
                &ctx.icons,
                "bookmark-simple",
                swiftly_l10n::tr("Noch nichts gemerkt"),
                swiftly_l10n::tr("Auf jeder Film- und Serienseite steht „Merkliste“ in der Knopfreihe. Was du dort antippst, sammelt sich hier."),
                swiftly_l10n::tr("Aktualisieren"),
            )
            .padding(ins(80.0, 0.0, 0.0, 0.0)),
        ),
        (_, true) => {
            let narrowed = narrowed(&p.status);
            col.push(
                empty_state(
                    cx,
                    &ctx.icons,
                    if narrowed { "funnel" } else { "tray" },
                    if narrowed { swiftly_l10n::tr("Nichts gefunden") } else { swiftly_l10n::tr("Hier ist noch nichts") },
                    &if narrowed {
                        swiftly_l10n::t_args(
                            "Unter „%@“ liegt gerade nichts. Nimm einen anderen Filter.",
                            &[p.filter.pill.to_owned().into()],
                        )
                    } else {
                        swiftly_l10n::tr("Sobald in dieser Bibliothek etwas liegt, taucht es hier auf.").to_owned()
                    },
                    if narrowed { swiftly_l10n::tr("Filter zurücksetzen") } else { swiftly_l10n::tr("Aktualisieren") },
                )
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
                            .map(|(c, t)| browse::grid_tile(cx, &ctx.icons, &m, &ctx.art, t, &g, &format!("t:{}", r * g.columns + c)))
                            .collect();
                        Node::hstack(Align::Start, Some(g.gap), cells)
                    })
                    .collect();
                col.push(Node::vstack(Align::Start, Some(m.row_gap), eager).padding(grid_pad));
            } else {
                col.push(rows.padding(grid_pad));
            }
            if p.status.load_more_failed {
                col.push(
                    crate::home::text(cx, swiftly_l10n::tr("Erneut versuchen"), swiftly_design::TextStyle { size: 15.0, weight: 500, tracking: 0.0, uppercase: false }, crate::look_glow::accent(), Some(1), swiftly_text::Align::Center)
                        .frame(None, Some(44.0), Alignment::CENTER)
                        .key("more")
                        .on_tap(Action::from("more")),
                );
            }
        }
    }
    let bottom = match m.form {
        Form::Touch => touch::STRIP_HEIGHT + env.safe.bottom + 12.0,
        Form::Desktop => 40.0,
        Form::Tv => 48.0,
    };
    let top = m.top;
    let column = Node::vstack(Align::Start, Some(0.0), col).padding(ins(top, 0.0, bottom, 0.0));
    let scroll = fill_frame(
        Node::scroll(Axis::Vertical, None, column).key("lib-scroll"),
        Alignment::TOP_LEADING,
    );
    match &p.rail {
        Some(r) => scroll.overlay(
            rail_node(cx, r, rail_inset(env, &m)),
            Alignment::TOP_TRAILING,
        ),
        None => scroll,
    }
}

/// Distance of the strip from the trailing edge: in the margin, centred (`(edgeSpacing - width) / 2`).
fn rail_inset(env: &Env, m: &Metrics) -> f32 {
    let _ = env;
    ((m.edge - RAIL_WIDTH) / 2.0).max(0.0)
}

/// Where the strip sits on the page: `(x, y, height)`. Mac: under the title and chips (`contentTop + 96`), 24 above the
/// foot; touch: under the chip row, above the tab bar. Not on tv (the focus engine has its own `TVAlphabetRail`).
fn rail_box(env: &Env, m: &Metrics) -> Option<(f32, f32, f32)> {
    let (top, foot) = match m.form {
        Form::Desktop => (m.top + 96.0, 24.0),
        Form::Touch => (m.top + 60.0, touch::STRIP_HEIGHT + env.safe.bottom + 12.0),
        Form::Tv => return None,
    };
    Some((
        env.size.w - rail_inset(env, m) - RAIL_WIDTH,
        top,
        (env.size.h - top - foot).max(0.0),
    ))
}

/// `AlphabetRail`: letters (or years, ratings) in 11/600, the lit one in the accent colour, a dot between the steps of a
/// scale. Mac rows are 17 high and the strip sits at the top of its box; touch spreads over the whole height.
/// Design name: AlphabetRail
fn rail_node(cx: &Cx, r: &RailPart, inset: f32) -> Node {
    let mut col: Vec<Node> = Vec::new();
    for e in &r.shown {
        if e.gap {
            col.push(
                Node::rect(color(color::TEXT_TERTIARY), 1.5)
                    .frame(Some(3.0), Some(3.0), Alignment::CENTER)
                    .frame(
                        Some(RAIL_WIDTH),
                        Some(r.row * AlphabetIndex::GAP_SHARE as f32),
                        Alignment::CENTER,
                    ),
            );
        }
        let c = if r.lit.as_deref() == Some(e.letter.as_str()) {
            crate::look_glow::accent()
        } else {
            color::TEXT_SECONDARY
        };
        col.push(
            crate::home::text(
                cx,
                &e.label,
                swiftly_design::TextStyle {
                    size: 11.0,
                    weight: 600,
                    tracking: 0.0,
                    uppercase: false,
                },
                c,
                Some(1),
                swiftly_text::Align::Center,
            )
            .frame(Some(RAIL_WIDTH), Some(r.row), Alignment::CENTER),
        );
    }
    let strip = Node::vstack(Align::Center, Some(0.0), col).frame(
        Some(RAIL_WIDTH),
        Some(r.height),
        Alignment::TOP,
    );
    strip.padding(ins(r.top, 0.0, 0.0, inset))
}

fn view(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx) -> Node {
    ctx.art.hub.begin_build();
    let m = browse::metrics(env);
    let overlay = match &p.open {
        Open::None => None,
        Open::Sort | Open::Filter | Open::Kind | Open::Section | Open::Menu(_)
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
            "pick.d.",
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
    match p.pop.overlay(cx, env) {
        Some(o) => page.overlay(o, Alignment::TOP_LEADING),
        None => page,
    }
}

/// Waits for the grid to come back on its own. The Mac shows "Erneut versuchen" and reloads when the window comes
/// back to the front; the desktop has no such moment when the server returns while the window stays in front, so an
/// empty "server unreachable" page asks again after 3 s, 6 s, 12 s, 24 s and then every 30 s. It also stops waiting
/// for the libraries of the account after 8 s (the grid then reads the bare section instead of staying on skeletons).
/// The schedule runs on the frame time alone: a retry that is still on its way (`Answer::Pending`) neither restarts it nor
/// holds it back, so it does not depend on how fast the load thread answers.
#[derive(Default)]
struct Recovery {
    /// Since when the page has been offline, and the time of the next retry (ms).
    offline: Option<(f64, f64)>,
    tries: u32,
    /// Since when the screen waits for the libraries (ms), and whether it gave up already.
    offering: Option<f64>,
    gave_up: bool,
}

/// What the page knows about the server, as far as the retry schedule is concerned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Answer {
    /// The server did not answer and nothing is shown.
    Offline,
    /// A load is on its way and nothing is shown yet (the first one, or a retry of ours).
    Pending,
    /// Titles, an empty answer or no account: nothing to wait for.
    Settled,
}

impl Recovery {
    const OFFERING_WAIT: f64 = 8000.0;

    /// Whether to ask again now.
    fn retry_due(&mut self, answer: Answer, now: f64) -> bool {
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
        let (_, next) = *self.offline.get_or_insert((now, now + 3000.0));
        if now < next {
            return false;
        }
        self.tries += 1;
        let wait = (3000.0 * f64::from(1_u32 << self.tries.min(3))).min(30_000.0);
        let wait = if self.tries > 3 { 30_000.0 } else { wait };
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

/// The Library screen: a UI over a `LibraryVm`.
pub struct LibraryScreen {
    ui: Ui<Parts>,
    pop: crate::desk::Pop,
    hub: crate::hub::HubSlot,
    vm: LibraryVm<AppTransport>,
    /// The core's filter pill and sheet, rebuilt when the status changed (`filter_seen` is its version).
    filter: Arc<FilterView>,
    filter_seen: u64,
    tab: usize,
    open: Open,
    favourites: Vec<(String, bool)>,
    load: LoadSpec,
    opened: Vec<String>,
    index: Option<(u64, Sorting, Rc<AlphabetIndex>)>,
    /// The letter under the finger, the last one jumped to (until the grid is there) and the one waiting for its page.
    touched: Option<String>,
    held: Option<(String, f64)>,
    pending: Option<String>,
    /// The largest scroll offset seen while a jump waited for the picture to catch up with the loaded pages.
    jump_max: Option<f64>,
    top_key: Option<String>,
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
    auto_retries: u32,
    asked: Option<String>,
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
        };
        let tab = kind.tab();
        let filter = Arc::new(FilterView::of(&vm));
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
            ui,
            hub,
            vm,
            filter,
            filter_seen: 0,
            tab,
            open: Open::None,
            load: LoadSpec::demo(""),
            opened: Vec::new(),
            favourites: Vec::new(),
            index: None,
            touched: None,
            held: None,
            pending: None,
            jump_max: None,
            top_key: None,
            ident: String::new(),
            returned: false,
            first_frame: None,
            now: 0.0,
            notice_since: None,
            refreshes: 0,
            recovery: Recovery::default(),
            auto_retries: 0,
            asked: None,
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
        let seen = self.vm.status().version;
        if seen == self.filter_seen {
            return false;
        }
        self.filter_seen = seen;
        let fresh = FilterView::of(&self.vm);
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
        self.touched
            .clone()
            .or_else(|| self.held.as_ref().map(|h| h.0.clone()))
            .or_else(|| self.top_key.clone())
    }
    /// Asks for the first title under a strip entry; scrolls there (animated) once loaded, loading pages on the way.
    pub fn jump_to(&mut self, key: &str) {
        self.pending = Some(key.to_owned());
        self.jump_max = None;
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
        self.ui.scroll_offsets().first().copied().unwrap_or(0.0)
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
        let controls = if m.form == Form::Tv { 56.0 } else { 44.0 };
        let grid_top = m.top + heading + controls + if m.form == Form::Tv { 48.0 } else { 22.0 };
        (m, g, row_h, grid_top)
    }

    fn rail_part(&self) -> Option<RailPart> {
        let env = *self.ui.env();
        let m = browse::metrics(&env);
        let (_, top, height) = rail_box(&env, &m)?;
        let (_, _, index) = self.index.as_ref()?;
        if self.vm.list().is_some_and(|l| l.cards)
            || !index.is_shown()
            || !crate::live::alphabet_shown()
            || height < 28.0
        {
            return None;
        }
        let compact = (m.form == Form::Desktop).then_some(17.0_f32);
        let slots = (height / compact.unwrap_or(14.0)) as i64;
        let shown = index.condensed(slots.max(2));
        let fitted = height / (AlphabetIndex::rows(&shown) as f32).max(1.0);
        let row = compact.map_or(fitted, |c| c.min(fitted));
        let strip = row * AlphabetIndex::rows(&shown) as f32;
        // Mac: the strip sits centred in its box; touch: it spreads over all of it.
        let top = if compact.is_some() {
            top + (height - strip) / 2.0
        } else {
            top
        };
        Some(RailPart {
            height: strip,
            shown,
            lit: self.rail_lit(),
            row,
            top,
        })
    }

    /// Scrolls to the title a pending strip jump asks for, or loads the next page and waits (`jumpTarget`).
    ///
    /// The jump stays pending until the scroll view can reach the row: the content of the last picture may still be
    /// shorter than the pages loaded since (a clamped scroll would land on the wrong rows and never be repeated). A
    /// target the content really cannot reach (the last rows) is held at the end once the content stopped growing.
    fn try_jump(&mut self) {
        let Some(key) = self.pending.clone() else {
            return;
        };
        let Some((_, _, index)) = self.index.clone() else {
            return;
        };
        let loaded = self.vm.grid().tiles.len();
        if let Some(i) = self.vm.jump_target(&key, &index).filter(|i| *i < loaded) {
            let (m, g, row_h, grid_top) = self.geometry();
            // The row's top just under the header (iOS: the tile's top at the top of the scroll view).
            let y = f64::from(grid_top + (i / g.columns) as f32 * row_h - m.top).max(0.0);
            let max = self.ui.scroll_of("lib-scroll").map(|(_, max, _)| max);
            let reachable = max.is_some_and(|mx| y <= mx + 0.5);
            let settled = max.is_some() && max == self.jump_max;
            if reachable || settled {
                let now = self.now;
                self.ui.scroll_first_to(Axis::Vertical, y, true, now);
                self.pending = None;
                self.jump_max = None;
            } else {
                // The picture has to catch up with the loaded pages first; look again with the next frame.
                self.jump_max = max;
            }
        } else if self.vm.status().more_available && !self.vm.status().loading_more {
            self.jump_max = None;
            self.vm.send(LibraryIntent::LoadMore);
        } else if !self.vm.status().more_available {
            self.pending = None;
            self.jump_max = None;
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
        if status.more_available && !grid.tiles.is_empty() {
            let row_h = g.h + 8.0 + browse::text_height(self.ui.cx(), &m) + m.row_gap;
            let seen = (self.offset() as f32 + env.size.h - m.top - 80.0).max(0.0);
            let last =
                (((seen / row_h).floor() as usize + 1) * g.columns).min(grid.tiles.len()) - 1;
            let id = grid.tiles[last].id.clone();
            if self.asked.as_ref() != Some(&id) {
                self.asked = Some(id.clone());
                self.vm.send(LibraryIntent::Visible {
                    id,
                    columns: g.columns as u32,
                });
            }
        }
        // The strip: rebuilt when the list or its order changed.
        if self
            .index
            .as_ref()
            .is_none_or(|(v, so, _)| *v != grid.version || *so != status.sorting)
        {
            self.index = Some((grid.version, status.sorting, Rc::new(self.vm.alphabet())));
        }
        self.try_jump();
        // The topmost loaded title decides the lit entry.
        if let Some((_, _, index)) = self.index.clone() {
            let (_, g, row_h, grid_top) = self.geometry();
            let first = ((self.offset() as f32 - (grid_top - env.size.h.min(0.0))).max(0.0) / row_h)
                .floor() as usize
                * g.columns;
            if let Some(t) = grid
                .tiles
                .get(first.min(grid.tiles.len().saturating_sub(1)))
            {
                self.top_key = self.vm.key_of(&t.id, &index);
            }
        }
        if let Some((_, since)) = &self.held
            && self.now - since > AlphabetIndex::HOLD_SECONDS as f64 * 1000.0
        {
            self.held = None;
        }
        if self
            .held
            .as_ref()
            .is_some_and(|(k, _)| Some(k) == self.top_key.as_ref())
        {
            self.held = None;
        }
        // Scroll position: a new choice, sorting or filter starts at the top; the first titles of a return restore it.
        let choice = self.vm.list().map(|l| l.choice).unwrap_or_default();
        let ident = format!("{choice}|{:?}|{:?}", status.sorting, status.filter);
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
            crate::home::bar_strength(self.offset() as f32, crate::home::BAR_SINCE, 26.0)
        } else {
            ((self.offset() as f32 / 30.0).clamp(0.0, 1.0) * 8.0).round() as u8
        };
        // The facets of the filter sheet arrive after it opened: the open popover takes the new rows.
        if self.refresh_filter() && self.open == Open::Filter && self.pop.is_open() {
            self.open_popover("lib.filter");
        }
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
                glow: crate::look_glow::bar_state(self.offset()),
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
                            let rows = crate::desk::tile_rows(&entries, t, &mcx, "pick.m.");
                            self.pop.open(
                                rows,
                                swiftly_ui::popover::Anchor::Pointer(swiftly_layout::Point::new(
                                    x, y,
                                )),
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

    /// The core's filter sheet as a popover under the pill: each group's heading is a quiet row after a hairline, the
    /// rows report `pick.f.<line>`, a group still loading is one greyed row.
    fn open_filter_popover(&mut self, button: [f32; 4]) {
        let mut entries = Vec::new();
        for (i, line) in self.filter.lines.iter().enumerate() {
            if let Some(heading) = &line.heading {
                if i > 0 {
                    entries.push(MenuEntry::Separator);
                }
                entries.push(MenuEntry::Item(
                    MenuItem::new(Action::from("lib.heading"), heading.as_str()).disabled(),
                ));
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
        let below = [button[0], button[1] + 8.0, button[2], button[3]];
        let anchor = Anchor::Button(swiftly_layout::Rect::new(
            below[0], below[1], below[2], below[3],
        ));
        self.pop
            .open(entries, anchor, swiftly_ui::feel::DROPDOWN_WIDTH);
    }

    /// Desktop: the pill or title opens an anchored popover whose rows report the sheet's `pick.*` actions.
    fn open_popover(&mut self, which: &str) {
        let Some(button) = self.ui.frame_of(which) else {
            return;
        };
        let rows: Vec<(String, String, bool)> = match which {
            "lib.filter" => {
                self.open_filter_popover(button);
                return;
            }
            "lib.kind" => {
                let cur = self.remember;
                KINDS
                    .iter()
                    .enumerate()
                    .map(|(i, (k, l))| {
                        (
                            format!("pick.k.{i}"),
                            swiftly_l10n::tr(l).to_owned(),
                            *k == cur,
                        )
                    })
                    .collect()
            }
            "lib.sort" => {
                let cur = self.vm.status().sorting;
                SORTINGS
                    .iter()
                    .enumerate()
                    .map(|(i, (s, l))| {
                        (
                            format!("pick.s.{i}"),
                            swiftly_l10n::tr(l).to_owned(),
                            *s == cur,
                        )
                    })
                    .collect()
            }
            _ => match self.vm.list() {
                Some(l) => l
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (format!("pick.l.{i}"), e.label.clone(), e.selected))
                    .collect(),
                None => return,
            },
        };
        let width = if which == "lib.title" {
            260.0
        } else {
            swiftly_ui::feel::DROPDOWN_WIDTH
        };
        let below = [button[0], button[1] + 8.0, button[2], button[3]];
        self.pop.open_list(&rows, below, width);
    }

    fn tapped(&mut self, a: &Action) {
        let is = |s: &str| *a == Action::from(s);
        if self.pop.dismissed(a) {
            self.open = Open::None;
            return;
        }
        if is("notice") {
            self.notice_since = None;
            self.vm.dismiss_toggle_error();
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
                    Entry::Play
                    | Entry::FromStart
                    | Entry::Info
                    | Entry::Overview
                    | Entry::ToSeries => self.opened.push(id.clone()),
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
                    Entry::Report => crate::desk::request_report(&id, None),
                    Entry::Delete => crate::desk::request_delete(&id, false),
                    Entry::Load if crate::live::current().is_some() => {
                        crate::desk::request_download(&id);
                    }
                    Entry::Load => {
                        self.load = LoadSpec::demo(tile.as_ref().map_or("", |t| t.title.as_str()));
                        self.open = Open::Load(id.clone());
                    }
                    Entry::PlayOn => self.open = Open::Devices(id.clone()),
                    Entry::Together => self.vm.request(TileRequest::Together { id: id.clone() }),
                    Entry::Remove => {}
                }
            }
        }
        if self.open == Open::None {
            self.pop.close();
        }
        if let Open::Devices(id) = self.open.clone() {
            for (i, (device, _)) in self.vm.menu_context().play_on.into_iter().enumerate() {
                if is(&format!("pick.d.{i}")) {
                    self.vm.request(TileRequest::PlayOn {
                        id: id.clone(),
                        device,
                    });
                    self.open = Open::None;
                }
            }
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

    /// One gesture for tap and slide (`DragGesture(minimumDistance: 0)`): the entry under the finger jumps once per new
    /// entry. True when the point is on the strip (or the finger is already sliding along it).
    fn rail_touch(&mut self, x: f32, y: f32) -> bool {
        let env = *self.ui.env();
        let m = browse::metrics(&env);
        let (Some((rx, _, _)), Some(r)) = (rail_box(&env, &m), self.rail_part()) else {
            return false;
        };
        // The strip is drawn 22 wide; the hit target reaches from a little left of it to the window edge.
        let inside = x >= rx - RAIL_HIT_SLOP
            && x <= env.size.w
            && y >= r.top
            && y <= r.top + r.height
            && self.open == Open::None;
        if !inside && self.touched.is_none() {
            return false;
        }
        let local = f64::from((y - r.top).clamp(0.0, r.height));
        if let Some(e) = AlphabetIndex::entry_at(local, f64::from(r.height), &r.shown) {
            let letter = e.letter.clone();
            if self.touched.as_ref() != Some(&letter) {
                self.touched = Some(letter.clone());
                self.jump_to(&letter);
            }
        }
        true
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

    /// The shortcut of `entry` (Ctrl+D, Ctrl+Shift+G, Ctrl+I) while the right-click menu is open. False when it did nothing.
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
        self.ui.touch_down(x, y, now);
        self.drain();
    }
    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        if self.touched.is_some() {
            self.rail_touch(x, y);
            return;
        }
        self.ui.touch_move(x, y, now);
        self.drain();
    }
    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        if let Some(k) = self.touched.take() {
            self.held = Some((k, now));
            return;
        }
        self.ui.touch_up(x, y, now);
        self.drain();
    }
    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        if let Some(k) = self.touched.take() {
            self.held = Some((k, now));
        }
        self.ui.touch_cancel(now);
        self.drain();
    }
    /// Asks again when the server did not answer, and stops waiting for slow libraries (see [`Recovery`]).
    fn recover(&mut self, now: f64) {
        let answer = if !self.vm.grid().tiles.is_empty() {
            Answer::Settled
        } else {
            match self.vm.status().status {
                LibraryStatus::Offline => Answer::Offline,
                LibraryStatus::Loading => Answer::Pending,
                _ => Answer::Settled,
            }
        };
        if self.recovery.retry_due(answer, now) {
            self.auto_retries += 1;
            self.vm.send(LibraryIntent::Load);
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
        self.hub.frame(now);
        self.recover(now);
        if self.vm.status().toggle_error.is_some() {
            let since = *self.notice_since.get_or_insert(now);
            if now - since >= 3000.0 {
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
        let wants = self.wants_frame();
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
            || self.pending.is_some()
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
        dsk::SIZE_SIDEBAR_WIDTH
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

/// Whether the tile menu offers "Nicht mehr merken": what this screen just toggled, else the heart the core put on the
/// tile (the Merkliste carries it on every title; a library list on the titles it knows).
fn is_remembered(over: &[(String, bool)], tile: Option<&swiftly_vm::Tile>, id: &str) -> bool {
    over.iter().rev().find(|(i, _)| i == id).map_or_else(
        || tile.is_some_and(|t| t.badges.contains(&swiftly_vm::Badge::Favorite)),
        |(_, on)| *on,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_ui::Idiom;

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
        let jumped = s.ui.jump_first_scroll(Axis::Vertical, 400.0);
        frames(&mut s, &mut now, 5);
        let scrolled = s.offset();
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
