//! The Search screen of the shared Rust UI, drawn from `SearchVm` parts for `touch`, `desktop` and `tv`: field, results
//! grouped (Serien, Filme), recents, empty and offline states. Differences from the Swift screens:
//!
//! The text field is the shared one (`swiftly_ui::field` over `swiftly_text::TextEditor`): caret and selection,
//! composition, paste, undo. The per-OS bridges (system keyboard, IME inset, screen reader) are in

use crate::browse::{self, Art, Metrics, Scenario};
use crate::home::{Bar, Form, empty_state, fill_frame, ins, text};
use crate::hub::HubSlotExt;
use crate::net::AppTransport;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens::{touch, tv};
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, Size};
use swiftly_library::MemoryKeyValue;
use swiftly_render::{Color, DrawList, RgbaImage};
use swiftly_text::{Clipboard, TextEditor, TextInputEvent};
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::field::{FieldState, FieldView};
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, FocusLook, Node, Paint, Ui, UiEvent, tuning};
use swiftly_vm::{
    SearchGroup, SearchIntent, SearchKind, SearchResultsPart, SearchStatus, SearchStatusPart,
    SearchVm, Tile,
};

/// The placeholder of the field (`SearchField.placeholder`).
pub const PLACEHOLDER: &str = "Filme, Serien und Folgen";
/// The room over the spinner in place of Seerr's rails (`SearchView.spinnerTop`).
const SPINNER_TOP: f32 = 96.0;

#[derive(Clone, PartialEq)]
struct Parts {
    status: Arc<SearchStatusPart>,
    results: Arc<SearchResultsPart>,
    recents: Arc<Vec<String>>,
    text: String,
    field: FieldView,
    field_accessibility: A11yNode,
    bar: Bar,
    pictures: u64,
    menu: crate::desk::TileMenu,
    /// The channels of Live TV the word finds (`SearchView.channels`).
    channels: Rc<Vec<crate::live_page::Row>>,
    /// No channel is found so far, but they are still loading.
    channels_wait: bool,
    /// How far the spinner in place of Seerr's rails has turned (0 to 1).
    turn: f32,
    /// What Seerr knows and the own server does not, and the discover rails (`None` when nothing is connected).
    seerr: Option<Box<SeerrView>>,
}

/// The core's Seerr search block and discover rails of the moment.
#[derive(Clone, PartialEq)]
struct SeerrView {
    search: swiftly_vm::SeerrSearchInfo,
    discover: swiftly_vm::SeerrDiscoverRails,
    /// The rail titles the own library has (they draw and open as library tiles).
    own: std::collections::BTreeMap<(String, i64), swiftly_vm::LibraryHit>,
}

impl SeerrView {
    /// Tiles of the search block are there (the library's empty state then stays away).
    fn has_tiles(&self) -> bool {
        self.search.groups.iter().any(|g| !g.tiles.is_empty())
    }
}

struct Ctx {
    art: Art,
    icons: Icons,
    /// The pictures of the Seerr tiles (TMDB addresses through the same hub).
    seerr_art: crate::detail_screen::Art,
}

/// Fills the width only (`fill_frame` also takes all the height).
fn wide(n: Node, align: Alignment) -> Node {
    n.flex_frame(swiftly_layout::FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(align),
        ..swiftly_layout::FlexFrame::default()
    })
}

fn st(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

fn section_title(cx: &Cx, m: &Metrics, s: &str) -> Node {
    // tv: `Theme.rail` 44 bold.
    let style = if m.form == Form::Tv {
        st(44.0, 700)
    } else if m.form == Form::Desktop {
        // `SearchView.category`: `Theme.rail` + `Theme.lockRail`.
        touch::text::RAIL
    } else {
        st(17.0, 600)
    };
    text(
        cx,
        s,
        style,
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )
}

/// The Seerr search block "Noch nicht auf deinem Server" (`SearchView`): 40 below the library's groups (30 when there are
/// none), drawn by `pages_screen::seerr_views` from the core's search info.
fn seerr_block(
    cx: &Cx,
    env: &Env,
    m: &Metrics,
    ctx: &Ctx,
    v: &SeerrView,
    typed: bool,
    alone: bool,
) -> Option<Node> {
    let kit = crate::detail_screen::Kit {
        cx,
        env,
        lk: crate::detail_screen::look(env),
        art: &ctx.seerr_art,
        icons: &ctx.icons,
        hold_mood: false,
    };
    let per = browse::grid(m, env.size.w).columns;
    if typed {
        crate::pages_screen::seerr_views::search_block(&kit, &v.search, per, alone)
    } else {
        // The rails keep their measured place under the top row; only the page's own start is lower than `LIB_TOP`.
        let air = crate::pages_screen::seerr_views::RAILS_AIR
            - (crate::desk::SEARCH_TOP - crate::desk::LIB_TOP);
        crate::pages_screen::seerr_views::discover_rails(&kit, &v.discover, &v.own, air)
    }
}

fn recents_block(cx: &Cx, m: &Metrics, ctx: &Ctx, recents: &[String]) -> Node {
    let tv = m.form == Form::Tv;
    let mac = m.form == Form::Desktop;
    let (word_size, icon, row_h) = if tv {
        (30.0, 30.0, 72.0)
    } else {
        (15.0, 20.0, 44.0)
    };
    let mut rows = vec![
        Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                section_title(cx, m, swiftly_l10n::tr("Zuletzt gesucht")),
                Node::rest(),
                text(
                    cx,
                    if tv {
                        swiftly_l10n::tr("Verlauf löschen")
                    } else {
                        swiftly_l10n::tr("Löschen")
                    },
                    st(if tv { 30.0 } else { 13.0 }, 500),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::End,
                )
                .frame(None, Some(44.0), Alignment::CENTER)
                .key("recents.clear")
                .on_tap(Action::from("recents.clear")),
            ],
        )
        .padding(ins(18.0, m.edge, 0.0, m.edge)),
    ];
    for (i, word) in recents.iter().enumerate() {
        let row = Node::hstack(
            Align::Center,
            Some(12.0),
            vec![
                ctx.icons
                    .node(
                        "clock-counter-clockwise",
                        icon,
                        true,
                        color(color::TEXT_PRIMARY),
                    )
                    .frame(Some(icon), None, Alignment::CENTER),
                text(
                    cx,
                    word,
                    st(word_size, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                Node::rest(),
            ],
        )
        .padding(EdgeInsets::symmetric(m.edge, 0.0))
        .frame(None, Some(row_h), Alignment::LEADING);
        rows.push(
            fill_frame(row, Alignment::LEADING)
                .key(format!("recent:{i}").as_str())
                .on_tap(Action::from(format!("recent:{i}").as_str())),
        );
        if i + 1 < recents.len() {
            // `SeparatorLine` (its own `edgeSpacing` 20) behind `Theme.separatorInset` (margin + 34) on the wide page.
            let inset = m.edge + if mac { 54.0 } else { 34.0 };
            rows.push(
                Node::rect(color(color::BORDER_HAIRLINE), 0.0)
                    .frame(None, Some(1.0), Alignment::CENTER)
                    .padding(ins(0.0, inset, 0.0, 0.0)),
            );
        }
    }
    // The full width of the field above it ("Löschen" at the page's right edge).
    Node::vstack(Align::Start, Some(0.0), rows)
}

/// The result tiles are the library's (`SearchView.group`: `LazyVGrid` of flexible columns, `Theme.columns`, `SwiftlyTile`): the
/// Catalyst app has no search grid of its own, so every form takes the shared metrics.
fn result_metrics(m: Metrics) -> Metrics {
    m
}

/// The group "Sender" (`SearchView.channels`): the title of a group, 12 above and below, and a row per channel.
fn channels_block(cx: &Cx, env: &Env, m: &Metrics, ctx: &Ctx, p: &Parts) -> Option<Node> {
    if p.channels.is_empty() {
        return None;
    }
    let f = crate::forms::fm(env);
    let hub = ctx.art.hub.borrow();
    let mut rows = vec![
        section_title(cx, m, swiftly_l10n::tr("Sender")).padding(ins(12.0, m.edge, 12.0, m.edge)),
    ];
    let lead = crate::live_search::lead(m.edge);
    // The column beside the sidebar: with the window's whole width the row ran out of it on the right.
    let row_w = env.size.w - m.side - lead;
    rows.extend(p.channels.iter().map(|r| {
        crate::live_search::row_node(cx, &f, hub.as_deref(), r, row_w)
            .padding(ins(0.0, lead, 0.0, 0.0))
    }));
    Some(Node::vstack(Align::Start, Some(0.0), rows))
}

/// The flexible grid of the library pages (`Theme.columns(usableNow:wide:)`, 12 between tiles).
fn result_grid(m: &Metrics, page_w: f32) -> browse::Grid {
    browse::grid(m, page_w)
}

/// A hit as its group draws it: under a series stand the year and its seasons ("2020 · 1 Staffel", `Item.groupedHitInfo`).
/// The TV's line is another one (`Item.posterHitInfo`), so its tiles stay as they are.
fn hit_tile(t: &Tile, form: Form) -> Tile {
    let mut t = t.clone();
    if form != Form::Tv
        && t.facts.kind.as_deref() == Some("Series")
        && let Some(count) = t.facts.child_count
    {
        let seasons = swiftly_l10n::plural(
            "%lld Staffeln",
            i64::from(count),
            &[swiftly_l10n::Arg::Int(i64::from(count))],
        );
        t.subtitle = Some(match t.facts.year {
            Some(year) => format!("{year} · {seasons}"),
            None => seasons,
        });
    }
    t
}

fn group_node(
    cx: &Cx,
    m: &Metrics,
    ctx: &Ctx,
    g: &SearchGroup,
    grid: browse::Grid,
    first_key: usize,
    title_shown: bool,
) -> (Node, usize) {
    let title = if g.kind == SearchKind::Series {
        swiftly_l10n::tr("Serien")
    } else {
        swiftly_l10n::tr("Filme")
    };
    let tiles: Vec<Tile> = g.tiles.iter().map(|t| hit_tile(t, m.form)).collect();
    tiles_group(cx, m, ctx, title, &tiles, grid, first_key, "h", title_shown)
}

/// A titled group of poster tiles in the grid's columns (`SearchView.group`), the tile `i` keyed `{key}:{first_key + i}`.
#[allow(clippy::too_many_arguments)]
fn tiles_group(
    cx: &Cx,
    m: &Metrics,
    ctx: &Ctx,
    title: &str,
    tiles: &[Tile],
    grid: browse::Grid,
    first_key: usize,
    key: &str,
    title_shown: bool,
) -> (Node, usize) {
    let row = Size::new(
        grid.columns as f32 * grid.w + (grid.columns - 1) as f32 * grid.gap,
        grid.h + 8.0 + browse::text_height(cx, m),
    );
    let (cx2, icons2, art2, m2, g2) = (cx.clone(), ctx.icons.clone(), ctx.art.clone(), *m, grid);
    let count = tiles.len();
    let tiles = Arc::new(tiles.to_vec());
    let key = key.to_owned();
    let (columns, gap) = (grid.columns, grid.gap);
    let rows = browse::lazy_rows(
        m.form != Form::Tv,
        tiles.len(),
        columns,
        gap,
        m.row_gap,
        row,
        move |i| {
            browse::grid_tile(
                &cx2,
                &icons2,
                &m2,
                &art2,
                &tiles[i],
                &g2,
                &format!("{key}:{}", first_key + i),
            )
        },
    );
    let node = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            // Catalyst `SearchView.group`: the title is a list-row title (17 semibold, `rowTitleSize`), `cardGap - 10` (22) above and
            // 12 below, the capitals of `Theme.group` belong to the three blocks, not their parts.
            if m.form == Form::Desktop {
                text(
                    cx,
                    title,
                    st(17.0, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .padding(ins(22.0, m.edge, 12.5, m.edge))
            } else {
                section_title(cx, m, title).padding(ins(30.0, m.edge, 12.0, m.edge))
            },
            rows.padding(ins(0.0, m.edge, 10.0, m.edge)),
        ]
        .into_iter()
        .skip(usize::from(!title_shown))
        .collect(),
    );
    (node, count)
}

/// The tile of a collection the own library has (`SearchView.ownCollections`: the item itself, its own name and cover),
/// keyed `own-c:{i}`. Its tap opens the collection's page like any collection tile.
fn collection_tile(i: usize, c: &swiftly_vm::OwnCollection) -> Tile {
    Tile {
        id: c.library_id.clone(),
        row_key: format!("own-c:{i}"),
        title: c.name.clone(),
        subtitle: None,
        progress: None,
        image: c.cover.as_deref().map(|a| swiftly_vm::ImageRef {
            address: a.to_owned(),
            kind: swiftly_vm::ImageKind::Poster,
            wanted_width: 342,
            wanted_height: 513,
        }),
        badges: Vec::new(),
        remaining: None,
        facts: swiftly_vm::TileFacts {
            kind: Some("BoxSet".to_owned()),
            name: c.name.clone(),
            ..swiftly_vm::TileFacts::default()
        },
    }
}

/// What a tap on the own person `i` opens (`PersonRoute(person:)`): the library's person page, from Seerr's name and portrait.
fn person_tap(p: &swiftly_vm::OwnPerson) -> crate::pages_screen::PersonTap {
    crate::pages_screen::PersonTap {
        id: p.library_id.clone(),
        name: p.name.clone(),
        role: None,
        image: p.portrait.as_deref().map(|a| swiftly_vm::ImageRef {
            address: a.to_owned(),
            kind: swiftly_vm::ImageKind::Poster,
            wanted_width: 185,
            wanted_height: 185,
        }),
        origin: None,
        tmdb: None,
    }
}

/// "Auf deinem Server" with the number of everything the own server has for the word: the library's hits, the people and
/// the collections (Catalyst `blockTitle`: `Theme.rail` + `lockRail`, `CountMark`, 16 above, 10 below).
fn own_heading(cx: &Cx, m: &Metrics, count: usize) -> Node {
    // `blockTitle`: 16 above, 0.5 less for the line box, under the desktop's `SEARCH_TOP`. The touch page starts elsewhere
    // (its field stands above) and keeps its own distance.
    let above = if m.form == Form::Desktop { 15.5 } else { 31.5 };
    Node::hstack(
        Align::Center,
        Some(8.0),
        vec![
            text(
                cx,
                swiftly_l10n::tr("Auf deinem Server"),
                touch::text::RAIL,
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            Node::rest(),
            // `HStack(alignment: .firstTextBaseline)`: the 15 pt count stands on the 22 pt title's baseline (the centre alignment left
            // it 2.25 high; reference is now Catalyst build 61: "2" at 119.5-129.5).
            browse::count_mark(cx, count as i64, false).offset(
                0.0,
                2.25,
                swiftly_ui::Motion::Instant,
            ),
        ],
    )
    // 11.5 under the title: Catalyst's 22 pt Onest line is 1.5 taller than the desktop's box (the groups below stood 1 to 2.5 high).
    .padding(ins(above, m.edge, 11.5, m.edge))
}

/// The people and collections of the own library that Seerr's answer named, under the library's own groups
/// (`SearchView.people`, `group(... ownCollections)`): "Personen" as round portraits, "Sammlungen" as poster tiles.
fn own_extra(
    cx: &Cx,
    env: &Env,
    m: &Metrics,
    ctx: &Ctx,
    own: &swiftly_vm::OwnSearch,
    grid: browse::Grid,
    page_w: f32,
) -> Vec<Node> {
    let mut out = Vec::new();
    if !own.people.is_empty() {
        let kit = crate::detail_screen::Kit {
            cx,
            env,
            lk: crate::detail_screen::look(env),
            art: &ctx.seerr_art,
            icons: &ctx.icons,
            hold_mood: false,
        };
        // `LazyVGrid(.adaptive(minimum: 84, maximum: 110), spacing: rowPadV)`: as many columns as 84 fit, each up to 110.
        let (gap, room) = (14.0_f32, (page_w - 2.0 * m.edge).max(84.0));
        let per = (((room + gap) / (84.0 + gap)).floor() as usize).max(1);
        let size = ((room - gap * (per as f32 - 1.0)) / per as f32).clamp(84.0, 110.0);
        // The disc of every person tile (`SwiftlyTile(person:)`), in the middle of its column.
        let disc = crate::detail_screen::CAST_IMAGE;
        let tiles: Vec<Node> = own
            .people
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let image = person_tap(p).image;
                let portrait =
                    kit.art
                        .node_for(image.as_ref(), false, &p.library_id, disc, disc, disc / 2.0);
                Node::vstack(
                    Align::Center,
                    Some(8.0),
                    vec![
                        portrait,
                        crate::detail_screen::txt_center(
                            cx,
                            &p.name,
                            m.title,
                            color::TEXT_PRIMARY,
                            2,
                        ),
                    ],
                )
                .frame(Some(size), None, Alignment::TOP)
                .key(format!("own-p:{i}").as_str())
                .on_tap(Action::from(format!("own-p:{i}").as_str()))
                .a11y_label(swiftly_ui::a11y::Role::Button, p.name.clone())
                .hover_grow()
            })
            .collect();
        let mut it = tiles.into_iter();
        let mut grid_rows = Vec::new();
        loop {
            let row: Vec<Node> = it.by_ref().take(per).collect();
            if row.is_empty() {
                break;
            }
            grid_rows.push(Node::hstack(Align::Start, Some(gap), row));
        }
        out.push(Node::vstack(
            Align::Start,
            Some(0.0),
            vec![
                text(
                    cx,
                    swiftly_l10n::tr("Personen"),
                    st(17.0, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .padding(ins(22.0, m.edge, 12.0, m.edge)),
                Node::vstack(Align::Start, Some(m.row_gap), grid_rows)
                    .padding(ins(0.0, m.edge, 10.0, m.edge)),
            ],
        ));
    }
    if !own.collections.is_empty() {
        let tiles: Vec<Tile> = own
            .collections
            .iter()
            .enumerate()
            .map(|(i, c)| collection_tile(i, c))
            .collect();
        out.push(
            tiles_group(
                cx,
                m,
                ctx,
                swiftly_l10n::tr("Sammlungen"),
                &tiles,
                grid,
                0,
                "own-c",
                true,
            )
            .0,
        );
    }
    out
}

/// The desktop's status page within the search page: centred, `Spacing.xl` (24) under the page's top padding.
fn mac_status(edge: f32, page: Node) -> Node {
    fill_frame(page, Alignment::TOP).padding(ins(24.0, edge, 0.0, edge))
}

fn body(cx: &Cx, env: &Env, p: &Parts, ctx: &Ctx) -> Node {
    let m = result_metrics(browse::metrics(env));
    let w = env.size.w;
    if m.form == Form::Tv {
        return tv_body(cx, &m, p, ctx);
    }
    let mut col: Vec<Node> = Vec::new();
    let tv = m.form == Form::Tv;
    // The Mac has no title and no field of its own here: the live field stands in the window's top row
    // (`SearchView.swift`, `MacTopSearchField`); `view` draws it there.
    if m.form != Form::Desktop {
        let field = browse::search_field(cx, &ctx.icons, &p.field, tv);
        let field = if m.form == Form::Touch {
            field
        } else {
            field.frame(
                Some(if tv { 760.0 } else { 700.0 }),
                None,
                Alignment::LEADING,
            )
        };
        col.push(wide(field, Alignment::LEADING).padding(ins(
            if m.form == Form::Touch { 4.0 } else { 0.0 },
            m.edge,
            16.0,
            m.edge,
        )));
    }
    let term = p.results.query.clone();
    let typed = p.text.trim();
    // The people and collections of the own library that Seerr's answer names stand with the library's own hits.
    let own_more = p
        .seerr
        .as_ref()
        .map(|v| swiftly_vm::own_search(&v.search, &v.own))
        .unwrap_or_default();
    let hint = || {
        Node::vstack(
            Align::Center,
            Some(if tv { 20.0 } else { 8.0 }),
            vec![
                ctx.icons.node(
                    "magnifying-glass",
                    if tv { 88.0 } else { 44.0 },
                    true,
                    color(color::TEXT_PRIMARY),
                ),
                text(
                    cx,
                    swiftly_l10n::tr("Filme, Serien und Folgen durchsuchen"),
                    st(if tv { 30.0 } else { 15.0 }, 400),
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Center,
                ),
            ],
        )
        .padding(ins(
            if m.form == Form::Desktop { 72.0 } else { 70.0 },
            0.0,
            0.0,
            0.0,
        ))
        .frame(None, None, Alignment::TOP)
    };
    let nothing = |recents: &[String]| {
        if m.form == Form::Desktop {
            // `SwiftlyStatusPage(symbol:title:text:quiet:)`: what Seerr says about the word stands as its text, "Suche leeren"
            // under it.
            let seerr_line = p
                .seerr
                .as_ref()
                .and_then(|v| v.search.nothing_line.as_deref());
            return mac_status(
                m.edge,
                crate::home::status_page_mac(
                    cx,
                    &ctx.icons,
                    "magnifying-glass",
                    swiftly_l10n::tr("Nichts gefunden"),
                    seerr_line.unwrap_or_default(),
                    swiftly_l10n::tr("Suche leeren"),
                    true,
                    false,
                    "search.clear",
                ),
            );
        }
        let mut v = vec![
            empty_state(
                cx,
                &ctx.icons,
                "magnifying-glass",
                &swiftly_l10n::t_args(
                    "Nichts gefunden zu „%@“",
                    &[(if term.is_empty() { typed } else { &term })
                        .to_owned()
                        .into()],
                ),
                swiftly_l10n::tr(
                    "Auf deinem Server steht dazu nichts. Manchmal ist es nur ein Buchstabe.",
                ),
                "",
            )
            .padding(ins(24.0, 0.0, 0.0, 0.0)),
        ];
        if !recents.is_empty() {
            v.push(recents_block(cx, &m, ctx, recents));
        }
        Node::vstack(Align::Start, Some(0.0), v)
    };
    match p.status.status {
        SearchStatus::Idle | SearchStatus::SignedOut => {
            // With Seerr connected and in reach the empty page is its alone (`SearchView.body`): its rails, a spinner while
            // they load, the hint when it has none; never the recent words.
            match p.seerr.as_ref().filter(|_| m.form == Form::Desktop) {
                Some(v) if !v.discover.rails.is_empty() => {}
                Some(v) if v.discover.load == swiftly_vm::ListLoad::Loading => {
                    col.push(
                        wide(crate::server_admin_pages::spinner(p.turn), Alignment::TOP)
                            .padding(ins(SPINNER_TOP, 0.0, 0.0, 0.0)),
                    )
                }
                Some(v)
                    if matches!(
                        v.discover.load,
                        swiftly_vm::ListLoad::Empty | swiftly_vm::ListLoad::Failed
                    ) =>
                {
                    col.push(wide(hint(), Alignment::TOP));
                }
                _ => col.push(if p.recents.is_empty() {
                    wide(hint(), Alignment::TOP)
                } else {
                    recents_block(cx, &m, ctx, &p.recents)
                }),
            }
        }
        SearchStatus::Searching if p.results.groups.is_empty() => {
            // `GridPlaceholder(columns: Theme.columns(...), rails: 2)`, 12 under the top.
            let g = result_grid(&m, w);
            col.push(
                browse::grid_placeholder(&m, &g, 2)
                    .padding(ins(12.0, m.edge, 0.0, m.edge))
                    .reveal_as("search.loading"),
            );
        }
        SearchStatus::Offline => {
            let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
                "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
            ));
            col.push(if m.form == Form::Desktop {
                // `SwiftlyStatusPage.serverDived`: the same page as an offline library.
                mac_status(
                    m.edge,
                    crate::home::status_page_mac_switch(
                        cx,
                        &ctx.icons,
                        "wifi-slash",
                        &title,
                        &text,
                        swiftly_l10n::tr("Erneut versuchen"),
                        true,
                        "retry",
                    ),
                )
            } else {
                empty_state(
                    cx,
                    &ctx.icons,
                    "hard-drive-x",
                    &title,
                    &text,
                    swiftly_l10n::tr("Erneut versuchen"),
                )
                .padding(ins(24.0, 0.0, 0.0, 0.0))
            })
        }
        // With Seerr tiles to show the library's empty state stays away (the block below is what the search found).
        SearchStatus::Empty
            if !p.channels.is_empty() || p.seerr.as_ref().is_some_and(|v| v.has_tiles()) =>
        {
            // The own server has no hit of its own, but a channel, or a person or collection Seerr named (`outsideShows`).
            if m.form != Form::Tv && own_more.count() > 0 {
                col.push(own_heading(cx, &m, own_more.heading_count(0)));
                col.extend(own_extra(
                    cx,
                    env,
                    &m,
                    ctx,
                    &own_more,
                    result_grid(&m, w),
                    w,
                ));
            }
            col.extend(channels_block(cx, env, &m, ctx, p));
        }
        // The channels are still loading: the placeholder of a running search, not "Nichts gefunden".
        SearchStatus::Empty if p.channels_wait => {
            let g = result_grid(&m, w);
            col.push(
                browse::grid_placeholder(&m, &g, 2)
                    .padding(ins(12.0, m.edge, 0.0, m.edge))
                    .reveal_as("search.loading"),
            );
        }
        SearchStatus::Empty => col.push(nothing(&p.recents)),
        _ => {
            let mut n = 0;
            // Catalyst `SearchView`: "Auf deinem Server" with the count of the own hits stands over them while Seerr is connected
            // ("no heading without Seerr"); `blockTitle`: `Theme.rail` + `lockRail`, `CountMark`, 16 above, 10 below.
            let own: usize = p.results.groups.iter().map(|g| g.tiles.len()).sum();
            // `SearchView.ownHeading`: the library's hits, the people and the collections.
            if m.form == Form::Desktop && own_more.heading_count(own) > 0 && p.seerr.is_some() {
                col.push(own_heading(cx, &m, own_more.heading_count(own)));
            }
            for g in &p.results.groups {
                let (node, used) = group_node(cx, &m, ctx, g, result_grid(&m, w), n, true);
                n += used;
                col.push(node);
            }
            col.extend(own_extra(
                cx,
                env,
                &m,
                ctx,
                &own_more,
                result_grid(&m, w),
                w,
            ));
            col.extend(channels_block(cx, env, &m, ctx, p));
        }
    }
    // The desktop's "Nichts gefunden" already says Seerr's line and has the recent words under Seerr's own notice.
    let nothing_found = m.form == Form::Desktop
        && p.status.status == SearchStatus::Empty
        && p.channels.is_empty()
        && !p.channels_wait
        && !p.seerr.as_ref().is_some_and(|v| v.has_tiles());
    if let (Some(v), false) = (&p.seerr, m.form == Form::Tv)
        && !(nothing_found && v.search.nothing_line.is_some())
        && let Some(block) = seerr_block(
            cx,
            env,
            &m,
            ctx,
            v,
            !p.text.trim().is_empty(),
            p.results.groups.is_empty(),
        )
    {
        col.push(block);
    }
    if nothing_found && !p.recents.is_empty() {
        col.push(recents_block(cx, &m, ctx, &p.recents));
    }
    let bottom = if m.form == Form::Touch {
        touch::STRIP_HEIGHT + env.safe.bottom + 12.0
    } else if m.form == Form::Desktop {
        // `xl + lg` under the last block (`SearchView.swift:292`).
        40.0
    } else {
        24.0
    };
    let top = if m.form == Form::Desktop {
        crate::desk::SEARCH_TOP
    } else {
        m.top
    };
    let column = Node::vstack(Align::Start, Some(0.0), col).padding(ins(top, 0.0, bottom, 0.0));
    fill_frame(
        Node::scroll(Axis::Vertical, None, column).key("search-scroll"),
        Alignment::TOP_LEADING,
    )
}

// ---- tv: the on-screen keyboard card with the results at its right (`TVSearchKeyboard`, `SearchView`) ----

/// Left edge of the right column (`SearchLayout.historyLeft`).
const TV_RIGHT_X: f32 = 620.0;
/// `SearchLayout.keyboardWidth` and `keyboardInset`.
const TV_KEYBOARD: f32 = 460.0;
const TV_INSET: f32 = 16.0;
const TV_KEY: f32 = 64.0;
const TV_KEY_GAP: f32 = 8.0;
const TV_FIELD: f32 = 72.0;
/// `TVSpec.searchColumns`.
const TV_COLUMNS: usize = 5;
/// Keys per row of the keyboard (`SearchKeys.columns`).
const TV_ROW_KEYS: usize = swiftly_rules::search_keys::COLUMNS;

/// The letter keys of the app language (core: `swiftly_rules::search_keys::keys_for`).
fn tv_letters() -> Vec<char> {
    swiftly_rules::search_keys::keys_for(swiftly_l10n::current_locale().language())
}

/// What typing a letter key adds (`SearchKeys.typed`): a capital at the start of a word, lower case otherwise.
pub fn key_typed(character: &str, term: &str) -> String {
    let starts = term.chars().last().is_none_or(|c| c == ' ' || c == '-');
    let upper = character.to_uppercase();
    let add = if starts && upper.chars().count() == 1 {
        upper
    } else {
        character.to_lowercase()
    };
    format!("{term}{add}")
}

/// A space only after a character that is not a space (`SearchKeys.spaceFits`).
pub fn space_fits(term: &str) -> bool {
    term.chars().last().is_some_and(|c| c != ' ')
}

fn tv_surface(n: Node, radius: f32, key: &str) -> Node {
    n.background(
        Node::rect(Color::new(1.0, 1.0, 1.0, 0.0), radius).paint(Paint::FocusFill {
            color: Color::WHITE,
            radius,
        }),
        Alignment::CENTER,
    )
    .key(key)
    .on_tap(Action::from(key))
    .focusable(
        focus_id(key),
        Some(FocusLook::tile(radius).scaled(tuning::FOCUS_SCALE_SMALL)),
    )
}

fn tv_letter_key(cx: &Cx, ch: &str) -> Node {
    let mut label = text(
        cx,
        ch,
        st(30.0, 600),
        color::TEXT_SECONDARY,
        Some(1),
        swiftly_text::Align::Center,
    );
    label.paint = label
        .paint
        .into_iter()
        .map(|p| match p {
            Paint::Text {
                text,
                style,
                lines,
                align,
                ..
            } => Paint::FocusText {
                text,
                style,
                rest: color(color::TEXT_SECONDARY),
                focused: color(color::SURFACE_BASE),
                lines,
                align,
            },
            other => other,
        })
        .collect();
    let n = tv_surface(
        label.frame(Some(TV_KEY), Some(TV_KEY), Alignment::CENTER),
        8.0,
        &format!("key:{ch}"),
    );
    if ch == "A" { n.default_focus() } else { n }
}

/// A key drawn with an icon whose tint follows the focus (quiet at rest, `reason` on the white surface).
#[allow(clippy::too_many_arguments)]
fn tv_icon_key(
    ctx: &Ctx,
    asset: &str,
    pt: f32,
    outlined: bool,
    id: &str,
    w: f32,
    h: f32,
    muted: bool,
) -> Node {
    let rest = if muted {
        color::TEXT_TERTIARY
    } else {
        color::TEXT_SECONDARY
    };
    let mut icon = ctx.icons.node(asset, pt, outlined, color(rest));
    for p in &mut icon.paint {
        if let Paint::Image { image, radius, .. } = *p {
            *p = Paint::FocusImage {
                image,
                rest: color(rest),
                focused: color(color::SURFACE_BASE),
                radius,
            };
        }
    }
    tv_surface(icon.frame(Some(w), Some(h), Alignment::CENTER), 8.0, id)
}

fn tv_field(cx: &Cx, ctx: &Ctx, term: &str) -> Node {
    let mut row =
        vec![
            ctx.icons
                .node("magnifying-glass", 28.0, true, color(color::TEXT_SECONDARY)),
        ];
    let caret = || {
        Node::rect(color(crate::look_glow::accent()), 0.0).frame(
            Some(3.0),
            Some(34.0),
            Alignment::CENTER,
        )
    };
    if term.is_empty() {
        row.push(Node::hstack(
            Align::Center,
            Some(0.0),
            vec![
                caret(),
                text(
                    cx,
                    swiftly_l10n::tr("Titel, Serie, Person"),
                    st(28.0, 400),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .padding(ins(0.0, 4.0, 0.0, 0.0)),
            ],
        ));
    } else {
        // Cut at the front when long so the last letter stays visible.
        let chars: Vec<char> = term.chars().collect();
        let shown: String = if chars.len() > 16 {
            chars[chars.len() - 16..].iter().collect()
        } else {
            term.to_owned()
        };
        row.push(Node::hstack(
            Align::Center,
            Some(0.0),
            vec![
                text(
                    cx,
                    &shown.replace(' ', "\u{00A0}"),
                    st(28.0, 400),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                caret(),
            ],
        ));
    }
    row.push(Node::rest());
    Node::hstack(Align::Center, Some(16.0), row)
        .padding(EdgeInsets::symmetric(16.0, 0.0))
        .frame(
            Some(TV_KEYBOARD - 2.0 * TV_INSET),
            Some(TV_FIELD),
            Alignment::LEADING,
        )
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 8.0),
            Alignment::CENTER,
        )
}

fn tv_keyboard(cx: &Cx, ctx: &Ctx, term: &str) -> Node {
    let keys_w = TV_KEYBOARD - 2.0 * TV_INSET;
    let space_muted = !space_fits(term);
    let space = tv_icon_key(
        ctx,
        "space",
        30.0,
        true,
        "key:space",
        TV_KEY,
        TV_KEY,
        space_muted,
    );
    let letter_rows =
        swiftly_rules::search_keys::letter_rows(swiftly_l10n::current_locale().language());
    let mut rows: Vec<Node> = Vec::new();
    let mut space = Some(space);
    for (i, row) in letter_rows.iter().enumerate() {
        let mut cells: Vec<Node> = row
            .iter()
            .map(|c| tv_letter_key(cx, &c.to_string()))
            .collect();
        if i + 1 == letter_rows.len() && row.len() < TV_ROW_KEYS {
            cells.extend(space.take());
        }
        rows.push(space_between(cells, keys_w));
    }
    // A full last letter row: the space key stands alone in the next row.
    if let Some(space) = space {
        rows.push(space_between(vec![space], keys_w));
    }
    // Delete and microphone: 36 symbols, 72 high, three columns wide each.
    let span3 = 3.0 * TV_KEY + 2.0 * TV_KEY_GAP;
    let bottom = Node::hstack(
        Align::Center,
        Some(keys_w - 2.0 * span3),
        vec![
            tv_icon_key(
                ctx,
                "delete.left",
                36.0,
                true,
                "key:delete",
                span3,
                TV_FIELD,
                false,
            ),
            tv_icon_key(ctx, "mic", 36.0, true, "key:mic", span3, TV_FIELD, false),
        ],
    );
    let keys = Node::vstack(
        Align::Start,
        Some(TV_KEY_GAP),
        vec![Node::vstack(Align::Start, Some(TV_KEY_GAP), rows), bottom],
    );
    Node::vstack(
        Align::Start,
        Some(16.0),
        vec![tv_field(cx, ctx, term), keys],
    )
    .padding(EdgeInsets::all(TV_INSET))
    .frame(Some(TV_KEYBOARD), None, Alignment::TOP_LEADING)
    .background(
        Node::rect(color(color::SURFACE_GROUP), 16.0),
        Alignment::CENTER,
    )
}

/// Keys of one grid row in `w`: the gap is the one of a full row (first and last key of a full row
/// touch the edges), a shorter row keeps it and starts at the left.
fn space_between(cells: Vec<Node>, w: f32) -> Node {
    let full = TV_ROW_KEYS as f32;
    let gap = (w - full * TV_KEY) / (full - 1.0);
    Node::hstack(Align::Center, Some(gap), cells).frame(Some(w), Some(TV_KEY), Alignment::LEADING)
}

fn tv_note(cx: &Cx, ctx: &Ctx, w: f32, asset: &str, sentence: &str) -> Node {
    Node::vstack(
        Align::Center,
        Some(20.0),
        vec![
            ctx.icons
                .node(asset, 88.0, true, color(color::TEXT_TERTIARY)),
            text(
                cx,
                sentence,
                st(30.0, 400),
                color::TEXT_TERTIARY,
                None,
                swiftly_text::Align::Center,
            ),
        ],
    )
    .frame(Some(w), None, Alignment::TOP)
}

/// `EmptyState` on tv: symbol 88 very quiet, title `Theme.rail` 44 bold, hint 30 quiet, 20 apart, centred in the column.
fn tv_empty(
    cx: &Cx,
    ctx: &Ctx,
    w: f32,
    asset: &str,
    title: &str,
    hint: &str,
    button: Option<&str>,
) -> Node {
    let mut v = vec![
        ctx.icons
            .node(asset, 88.0, true, color(color::TEXT_TERTIARY)),
        text(
            cx,
            title,
            st(44.0, 700),
            color::TEXT_PRIMARY,
            Some(2),
            swiftly_text::Align::Center,
        ),
        text(
            cx,
            hint,
            st(30.0, 400),
            color::TEXT_SECONDARY,
            None,
            swiftly_text::Align::Center,
        ),
    ];
    if let Some(b) = button {
        v.push(
            text(
                cx,
                b,
                tv::text::BUTTON,
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::Center,
            )
            .padding(EdgeInsets::symmetric(tv::TAB_PADDING, 0.0))
            .frame(None, Some(tv::TAB_HEIGHT), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_TRANSLUCENT), 999.0),
                Alignment::CENTER,
            )
            .key("retry")
            .on_tap(Action::from("retry"))
            .focusable(focus_id("retry"), Some(FocusLook::tile(999.0))),
        );
    }
    Node::vstack(Align::Center, Some(20.0), v)
        .frame(Some(w), None, Alignment::TOP)
        .padding(ins(70.0, 0.0, 0.0, 0.0))
}

/// Long words in the middle (`shortened`).
fn shortened(word: &str) -> String {
    let clean = word.trim();
    let c: Vec<char> = clean.chars().collect();
    if c.len() > 32 {
        format!(
            "{}\u{2026}{}",
            c[..14].iter().collect::<String>(),
            c[c.len() - 14..].iter().collect::<String>()
        )
    } else {
        clean.to_owned()
    }
}

fn tv_body(cx: &Cx, m: &Metrics, p: &Parts, ctx: &Ctx) -> Node {
    let w = TV_COLUMNS as f32 * tv::POSTER_WIDTH + (TV_COLUMNS - 1) as f32 * tv::TILE_SPACING;
    let grid = browse::Grid {
        columns: TV_COLUMNS,
        w: tv::POSTER_WIDTH,
        h: tv::POSTER_HEIGHT,
        gap: tv::TILE_SPACING,
    };
    let flat = Metrics { edge: 0.0, ..*m };
    let term = p.results.query.clone();
    let typed = p.text.trim();
    let mut col: Vec<Node> = Vec::new();
    match p.status.status {
        SearchStatus::Idle | SearchStatus::SignedOut => {
            if p.recents.is_empty() {
                col.push(
                    tv_note(
                        cx,
                        ctx,
                        w,
                        "magnifying-glass",
                        swiftly_l10n::tr("Titel, Serie oder Name. Ab zwei Zeichen wird gesucht."),
                    )
                    .padding(ins(240.0, 0.0, 0.0, 0.0)),
                );
            } else {
                col.push(recents_block(cx, &flat, ctx, &p.recents));
            }
        }
        SearchStatus::Searching if p.results.groups.is_empty() => {
            col.push(browse::grid_placeholder(&flat, &grid, 1))
        }
        SearchStatus::Offline => {
            let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
                "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
            ));
            col.push(tv_empty(
                cx,
                ctx,
                w,
                "hard-drive-x",
                &title,
                &text,
                Some(swiftly_l10n::tr("Erneut versuchen")),
            ))
        }
        SearchStatus::Empty => {
            col.push(tv_empty(
                cx,
                ctx,
                w,
                "magnifying-glass",
                &swiftly_l10n::t_args(
                    "Nichts gefunden zu „%@“",
                    &[shortened(if term.is_empty() { typed } else { &term })
                        .to_owned()
                        .into()],
                ),
                swiftly_l10n::tr(
                    "Auf deinem Server steht dazu nichts. Manchmal ist es nur ein Buchstabe.",
                ),
                None,
            ));
            if !p.recents.is_empty() {
                col.push(
                    recents_block(cx, &flat, ctx, &p.recents).padding(ins(64.0, 0.0, 0.0, 0.0)),
                );
            }
        }
        _ => {
            // Block titles only when more than one block stands there (`SearchGroups.showsTitles`).
            let titles = p
                .results
                .groups
                .iter()
                .filter(|g| !g.tiles.is_empty())
                .count()
                > 1;
            let mut n = 0;
            let mut blocks = Vec::new();
            for g in &p.results.groups {
                let (node, used) = group_node(cx, &flat, ctx, g, grid, n, titles);
                n += used;
                blocks.push(node);
            }
            col.push(Node::vstack(Align::Start, Some(m.row_gap), blocks));
        }
    }
    let right = Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(Align::Start, Some(0.0), col).padding(ins(0.0, 0.0, 60.0, 0.0)),
    )
    .key("search-scroll")
    .frame(Some(w), None, Alignment::TOP_LEADING);
    let keyboard = tv_keyboard(cx, ctx, &p.text);
    let gap = TV_RIGHT_X - m.edge - TV_KEYBOARD;
    let row = Node::hstack(
        Align::Start,
        Some(gap),
        vec![keyboard, right.frame(Some(w), None, Alignment::TOP_LEADING)],
    );
    fill_frame(
        row.padding(ins(tv::CONTENT_TOP - 60.0 + 60.0, m.edge, 0.0, 0.0)),
        Alignment::TOP_LEADING,
    )
}

fn view(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx) -> Node {
    ctx.art.hub.begin_build();
    let page = browse::page(
        cx,
        env,
        &ctx.icons,
        &ctx.art.hub,
        p.bar.clone(),
        swiftly_l10n::tr("Suche"),
        body(cx, env, p, ctx),
        None,
    );
    // The live field of the top row (`MainView.swift:194`): a window-wide overlay holding the field at the row's place.
    let page = if Form::of(env.idiom) == Form::Desktop {
        let [x, y, w, _] = crate::desk::TopRow::field_rect_for(env.size.w);
        let field = browse::search_field_mac(cx, &ctx.icons, &p.field)
            .a11y(p.field_accessibility.clone())
            .frame(Some(w), None, Alignment::LEADING)
            .padding(ins(y, x, 0.0, 0.0));
        page.overlay(
            fill_frame(field, Alignment::TOP_LEADING),
            Alignment::TOP_LEADING,
        )
    } else {
        page
    };
    crate::desk::over(page, p.menu.overlay(cx, env), Alignment::TOP_LEADING)
}

/// The Search screen: a UI over a `SearchVm`.
pub struct SearchScreen {
    ui: Ui<Parts>,
    hub: crate::hub::HubSlot,
    vm: SearchVm<AppTransport>,
    field: FieldState,
    clip: Box<dyn Clipboard>,
    cx: Cx,
    /// The mouse button is down in the field: moving selects.
    dragging: bool,
    now: f64,
    opened: Vec<String>,
    /// A person of the own library that Seerr's answer named was tapped, once (the shell opens the person page).
    person_tapped: Option<crate::pages_screen::PersonTap>,
    /// Results the pointer rested on since the last call (see [`SearchScreen::take_rested`]).
    rested: Vec<String>,
    /// Seerr tiles the pointer rested on since the last frame (kind and TMDB id).
    seerr_rested: Vec<(String, i64)>,
    /// A collection of the own library that Seerr's answer named was tapped, once (the shell opens its page).
    tile_tapped: Option<Tile>,
    tab: usize,
    scenario: Scenario,
    menu: crate::desk::TileMenu,
    /// "Abspielen auf \u{2026}" and "Gemeinsam schauen" of the tile menu, for the host.
    requests: Vec<swiftly_vm::TileRequest>,
    /// Where the last right click was (the device list opens there).
    menu_at: swiftly_layout::Point,
    /// The core's Seerr screens behind the block "Noch nicht auf deinem Server"; none without a Seerr session.
    desk: Option<crate::seerr_desk::Desk>,
    /// The typed term waits for its 300 ms before Seerr is asked.
    seerr_wait: Option<(String, std::time::Instant)>,
    /// The term the flow was last given.
    flow_term: String,
    /// The count of Seerr answers the last drawn parts held.
    seerr_seen: u64,
    /// The Seerr tile that was tapped, once.
    seerr_tapped: Option<swiftly_seerr::models::SeerrHit>,
    /// The channels the typed word finds, as the host last handed them over.
    channels: Rc<Vec<crate::live_page::Row>>,
    /// No channel is found so far, but they are still loading.
    channels_wait: bool,
    /// The channel that was tapped, once.
    channel_tapped: Option<String>,
}

impl SearchScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// A search page for `env` over a scripted server in `scenario` (what the server answers, whatever the term is).
    /// `recents` fills the history.
    ///
    /// # Panics
    /// If the view model cannot be built.
    pub fn new(env: Env, cx: Cx, scenario: Scenario, recents: &[&str]) -> SearchScreen {
        let history = Arc::new(MemoryKeyValue::new());
        let vm = match crate::live::current() {
            Some(w) => SearchVm::new(
                Arc::clone(&w.core.net),
                w.core.host(),
                w.core.sleeper(),
                Arc::clone(&w.core.kv),
                Some(w.account.clone()),
            )
            .inspect(|vm| vm.set_libraries_off(crate::home_data::live_libraries_off(&w))),
            None => SearchVm::new(
                Arc::new(AppTransport::Mock(browse::transport(scenario, 9, false))),
                browse::host(),
                Arc::new(browse::ThreadSleeper),
                history,
                Some(browse::account()),
            ),
        }
        .unwrap_or_else(|e| panic!("search vm: {e:?}"));
        for r in recents.iter().rev() {
            vm.send(SearchIntent::Pick {
                term: (*r).to_owned(),
            });
            vm.send(SearchIntent::Remember);
        }
        if !recents.is_empty() {
            Self::settle(&vm);
            vm.send(SearchIntent::Query {
                text: String::new(),
            });
        }
        let touch_idiom = Form::of(env.idiom) == Form::Touch;
        let cx_text = cx.clone();
        let art = Art::new(&cx);
        let mut seerr_art = crate::detail_screen::Art::new(&cx);
        seerr_art.hub = Rc::clone(&art.hub);
        let ctx = Rc::new(Ctx {
            art,
            icons: Icons::new(&cx, env.scale),
            seerr_art,
        });
        let field = FieldState::new(TextEditor::single_line());
        let parts = Parts {
            status: vm.status(),
            results: vm.results(),
            recents: vm.recents(),
            text: String::new(),
            field_accessibility: field.a11y(
                "field",
                swiftly_l10n::tr("Suche"),
                swiftly_l10n::tr(PLACEHOLDER),
            ),
            field: field.view(swiftly_l10n::tr(PLACEHOLDER), touch_idiom, 0.0),
            bar: Bar {
                tab: 3,
                header: 0,
                downloads: false,
                settings: false,
                card: crate::desk::Card::Demo,
                offer: None,
                mine: (true, true, 0),
                side: crate::desk::Side::default(),
                glow: (crate::look_glow::Glow::default(), 0),
            },
            pictures: 0,
            menu: crate::desk::TileMenu::default(),
            channels: Rc::default(),
            channels_wait: false,
            turn: 0.0,
            seerr: None,
        };
        let hub = Rc::clone(&ctx.art.hub);
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &ctx),
            parts,
            env,
            cx,
        );
        let mut s = SearchScreen {
            ui,
            hub,
            vm,
            field,
            clip: Box::new(crate::field_book::SystemClipboard),
            cx: cx_text,
            dragging: false,
            now: 0.0,
            opened: Vec::new(),
            person_tapped: None,
            rested: Vec::new(),
            seerr_rested: Vec::new(),
            tile_tapped: None,
            tab: 3,
            scenario,
            menu: crate::desk::TileMenu::default(),
            requests: Vec::new(),
            menu_at: swiftly_layout::Point::new(0.0, 0.0),
            desk: None,
            seerr_wait: None,
            seerr_seen: 0,
            flow_term: String::new(),
            seerr_tapped: None,
            channels: Rc::default(),
            channels_wait: false,
            channel_tapped: None,
        };
        s.sync();
        s
    }

    /// Polls until the view model is no longer searching.
    ///
    /// # Panics
    /// If it does not settle within ten seconds.
    pub fn settle(vm: &SearchVm<AppTransport>) {
        let started = std::time::Instant::now();
        loop {
            if !matches!(vm.status().status, SearchStatus::Searching) {
                return;
            }
            assert!(started.elapsed().as_secs() < 10, "search vm did not settle");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// The view model.
    pub fn vm(&self) -> &SearchVm<AppTransport> {
        &self.vm
    }
    /// The text in the field.
    pub fn text(&self) -> &str {
        self.field.editor.text()
    }
    /// The text field state (tests, accessibility).
    pub fn field(&self) -> &FieldState {
        &self.field
    }
    /// The accessibility node of the field.
    pub fn a11y(&self) -> A11yNode {
        self.field.a11y(
            "field",
            swiftly_l10n::tr("Suche"),
            swiftly_l10n::tr(PLACEHOLDER),
        )
    }
    /// The system clipboard the shell provides (default: in memory).
    pub fn set_clipboard(&mut self, clip: Box<dyn Clipboard>) {
        self.clip = clip;
    }
    /// The top row shares the search clipboard, but not a previous search's text or undo history.
    pub(crate) fn edit_top(&mut self, field: &mut FieldState, ev: &TextInputEvent, now: f64) {
        let _ = field.apply(ev, self.clip.as_mut(), now);
    }

    /// Keep the committed text, selection and undo state without replaying the input.
    pub(crate) fn accept_top(&mut self, field: FieldState) {
        self.field = field;
        self.query();
    }

    /// One input event for the field (the shell maps winit to it); a changed text starts a new search.
    pub fn text_event(&mut self, ev: &TextInputEvent) -> swiftly_text::Outcome {
        self.field.set_focused(true, self.now);
        let out = self.field.apply(ev, self.clip.as_mut(), self.now);
        if out.text_changed {
            self.query();
        }
        if out.submitted {
            self.submit();
        }
        out
    }
    /// Titles opened so far.
    pub fn opened(&self) -> &[String] {
        &self.opened
    }
    /// The scenario of the scripted server.
    pub fn scenario(&self) -> Scenario {
        self.scenario
    }

    fn query(&mut self) {
        self.vm.send(SearchIntent::Query {
            text: self.field.editor.text().to_owned(),
        });
    }
    /// The tab the bar shows (changes when a bar entry is tapped).
    pub fn tab(&self) -> usize {
        self.tab
    }
    /// Puts the bar back on a tab.
    pub fn set_tab(&mut self, tab: usize) {
        self.tab = tab;
    }
    /// Whether the field has the keyboard (typed text goes into it).
    pub fn wants_text(&self) -> bool {
        self.field.focused
    }
    /// What the input method needs: open while the field has the keyboard, and its candidate window at the caret (or
    /// the composition) in window points.
    pub fn ime_state(&self) -> crate::ime::ImeState {
        let tv = Form::of(self.ui.env().idiom) == Form::Tv;
        let area = self
            .ui
            .frame_of(swiftly_ui::field::CONTENT_KEY)
            .filter(|_| self.field.focused)
            .map(|origin| {
                let view = self
                    .field
                    .view(swiftly_l10n::tr(PLACEHOLDER), false, self.now);
                let look = if tv {
                    browse::search_look(true)
                } else if Form::of(self.ui.env().idiom) == Form::Desktop {
                    browse::search_look_mac()
                } else {
                    browse::search_look(false)
                };
                crate::ime::anchor(
                    origin,
                    swiftly_ui::field::candidate_rect(self.ui.cx(), &view, &look),
                )
            });
        crate::ime::ImeState {
            allowed: self.field.focused,
            password: self.field.editor.is_password(),
            area,
        }
    }
    /// What of a text field lies at `(x, y)`.
    pub(crate) fn text_hit(&self, x: f32, y: f32) -> swiftly_ui::field::TextHit {
        self.ui.text_hit(x, y)
    }
    /// Gives the keyboard to the field (`SearchView`: `onAppear { inField = true }` and Cmd+F).
    pub fn focus(&mut self) {
        self.field.set_focused(true, self.now);
    }
    /// Takes the keyboard from the field.
    pub fn unfocus(&mut self) {
        self.field.set_focused(false, self.now);
        let _ = self.field.apply(
            &TextInputEvent::CancelComposition,
            self.clip.as_mut(),
            self.now,
        );
    }
    /// Typed characters (the platform's text input calls this).
    pub fn type_text(&mut self, s: &str) {
        let _ = self.text_event(&TextInputEvent::Text(s.to_owned()));
    }
    /// Paste hook: the platform hands over the clipboard text; the editor turns line breaks into spaces.
    pub fn paste(&mut self, s: &str) {
        // The text comes from the caller, so it never touches (or depends on) the system clipboard.
        let system = std::mem::replace(
            &mut self.clip,
            Box::new(swiftly_text::MemoryClipboard::default()),
        );
        self.clip.set_text(s);
        let _ = self.text_event(&TextInputEvent::Paste);
        self.clip = system;
    }
    /// Backspace.
    pub fn backspace(&mut self) {
        let _ = self.text_event(&TextInputEvent::Key(
            swiftly_text::EditKey::Backspace,
            swiftly_text::Mods::NONE,
        ));
    }
    /// Empties the field (the clear button).
    pub fn clear_text(&mut self) {
        let _ = self.text_event(&TextInputEvent::Clear);
    }
    /// Return in the field: remembers the term.
    pub fn submit(&mut self) {
        self.vm.send(SearchIntent::Remember);
    }

    /// Connects the block "Über Seerr anfragen" (the Mac's `model.seerr.searching`): what is typed in the field is
    /// asked of Seerr as well, after its own 300 ms.
    pub fn set_seerr(&mut self, desk: crate::seerr_desk::Desk) {
        desk.load_discover();
        self.desk = Some(desk);
    }

    /// The server has no requests any more: the block goes.
    pub fn clear_seerr(&mut self) {
        self.desk = None;
    }

    /// Whether the block is connected.
    pub fn has_seerr(&self) -> bool {
        self.desk.is_some()
    }

    /// The account the block speaks for (tests).
    pub(crate) fn seerr_account(&self) -> Option<String> {
        self.desk.as_ref()?.account_key()
    }

    /// The results the pointer rested on since the last call: the title pages behind them are fetched ahead.
    pub fn take_rested(&mut self) -> Vec<String> {
        std::mem::take(&mut self.rested)
    }

    /// Reads the Seerr titles the pointer rested on ahead of the tap (see [`crate::seerr_desk::Desk::prefetch_title`]).
    pub fn prefetch_seerr(&mut self) {
        for (art, tmdb) in std::mem::take(&mut self.seerr_rested) {
            if let Some(d) = &self.desk {
                d.prefetch_title(&art, tmdb);
            }
        }
    }

    /// The title page of `hit` that was read ahead, with the desk it belongs to (once).
    pub fn seerr_ahead(
        &self,
        hit: &swiftly_seerr::models::SeerrHit,
    ) -> Option<(
        crate::seerr_desk::Desk,
        std::sync::Arc<crate::seerr_desk::Title>,
    )> {
        let desk = self.desk.as_ref()?;
        Some((desk.clone(), desk.take_ahead(&hit.art, hit.id)?))
    }

    /// The Seerr tile that reports `rest:{key}` (`seerr-0:{i}` of the answer, `rail-{r}:{i}` of the discover rails).
    fn seerr_at_rest(&self, a: &Action) -> Option<(String, i64)> {
        let lists = self.desk.as_ref()?.lists();
        let is = |key: String| *a == Action::from(format!("rest:{key}").as_str());
        let found = crate::pages_screen::seerr_views::outside_tiles(&lists.search_info())
            .iter()
            .enumerate()
            .find(|(i, _)| is(format!("seerr-0:{i}")))
            .map(|(_, t)| (t.art.clone(), t.tmdb));
        found.or_else(|| {
            lists
                .discover()
                .rails
                .iter()
                .enumerate()
                .find_map(|(r, rail)| {
                    rail.tiles
                        .iter()
                        .enumerate()
                        .find(|(i, _)| is(format!("rail-{r}:{i}")))
                        .map(|(_, t)| (t.art.clone(), t.tmdb))
                })
        })
    }

    /// The own person that was tapped, once (the shell opens the person page).
    pub fn take_person(&mut self) -> Option<crate::pages_screen::PersonTap> {
        self.person_tapped.take()
    }

    /// The own collection that was tapped, once (the shell opens its page).
    pub fn take_tile(&mut self) -> Option<Tile> {
        self.tile_tapped.take()
    }

    /// The Seerr title that was tapped, once (the shell opens its page).
    pub fn take_seerr(&mut self) -> Option<swiftly_seerr::models::SeerrHit> {
        self.seerr_tapped.take()
    }

    /// The word the channels of Live TV are searched for: the one the results belong to.
    pub(crate) fn channel_word(&self) -> String {
        self.vm.results().query.trim().to_owned()
    }

    /// The channels the host found for [`SearchScreen::channel_word`].
    pub(crate) fn set_channels(&mut self, rows: Vec<crate::live_page::Row>, waiting: bool) {
        self.channels_wait = waiting;
        if *self.channels != rows {
            self.channels = Rc::new(rows);
        }
    }

    /// The channel that was tapped, once (the shell tunes it).
    pub fn take_channel(&mut self) -> Option<String> {
        self.channel_tapped.take()
    }

    /// Hands the typed term to Seerr after its 300 ms (an empty term clears the block and shows the discover rails).
    fn sync_seerr(&mut self) {
        let Some(d) = self.desk.clone() else { return };
        self.seerr_seen = d.changed();
        let cards: Vec<(String, i64)> = d
            .lists()
            .discover()
            .rails
            .iter()
            .flat_map(|r| r.tiles.iter().map(|t| (t.art.clone(), t.tmdb)))
            .collect();
        d.resolve_own(&cards);
        // The people and collections of the search answer: the library is asked for each by TMDB id (`ownTarget`).
        d.resolve_own(&swiftly_vm::own_lookups(&d.lists().search_info()));
        let typed = self.field.editor.text().trim().to_owned();
        let now = std::time::Instant::now();
        if typed != self.flow_term {
            self.flow_term = typed.clone();
            self.seerr_wait = Some((typed, now + crate::seerr_flow::SEARCH_WAIT));
        }
        if let Some((term, at)) = self.seerr_wait.clone()
            && now >= at
        {
            self.seerr_wait = None;
            let lists = std::sync::Arc::clone(d.lists());
            let term = if swiftly_rules::display_rules::search_term_fits(&term) {
                term
            } else {
                String::new()
            };
            d.run(async move {
                let _ = lists.search(term).await;
            });
        }
    }

    /// Seerr's rails are on their way and the empty page waits for them.
    fn rails_coming(&self) -> bool {
        matches!(
            self.vm.status().status,
            SearchStatus::Idle | SearchStatus::SignedOut
        ) && self.desk.as_ref().is_some_and(|d| {
            let rails = d.lists().discover();
            rails.rails.is_empty() && rails.load == swiftly_vm::ListLoad::Loading
        })
    }

    /// The turn of their spinner, still with Reduce Motion.
    fn rails_turn(&self) -> f32 {
        if self.ui.env().reduce_motion || !self.rails_coming() {
            return 0.0;
        }
        crate::server_admin_pages::spinner_turn(self.now)
    }

    fn sync(&mut self) {
        let _all = crate::stats::span("search: sync");
        {
            let _t = crate::stats::span("search: sync_seerr");
            self.sync_seerr();
        }
        let header = if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            u8::from(crate::home::root_veiled(
                self.ui.scroll_offsets().first().copied().unwrap_or(0.0) as f32,
                false,
            ))
        } else {
            ((self.ui.scroll_offsets().first().copied().unwrap_or(0.0) as f32 / 30.0)
                .clamp(0.0, 1.0)
                * 8.0)
                .round() as u8
        };
        let results = self.vm.results();
        // `TabPage(glowImage: hit.first.flatMap { model.gridTileImageURL($0) } ?? StartGlow.image)`: the page glows from its first hit
        // while there is one, else from Start's first picture.
        let hit_tones = results
            .groups
            .first()
            .and_then(|g| g.tiles.first())
            .and_then(|t| t.image.as_ref())
            .and_then(|img| self.hub.borrow().as_ref().and_then(|h| h.tones(img)));
        self.ui.set_parts(Parts {
            status: self.vm.status(),
            results,
            recents: self.vm.recents(),
            text: self.field.editor.text().to_owned(),
            field_accessibility: self.a11y(),
            field: self.field.view(
                swiftly_l10n::tr(PLACEHOLDER),
                Form::of(self.ui.env().idiom) == Form::Touch,
                self.now,
            ),
            bar: Bar {
                tab: 3,
                header,
                downloads: crate::desk::downloads_front(),
                settings: crate::desk::settings_front(),
                card: crate::desk::card(),
                offer: crate::desk::offer(),
                mine: crate::desk::mine(),
                side: crate::desk::side(),
                // `.lookGlow(image: StartGlow.image)`: without a look of its own the glow takes Start's first picture.
                glow: crate::look_glow::bar_state_with(
                    self.ui.scroll_offsets().first().copied().unwrap_or(0.0),
                    hit_tones
                        .as_deref()
                        .or(crate::look_glow::start_tones().as_deref()),
                ),
            },
            pictures: self.hub.stamp(),
            menu: self.menu.clone(),
            channels: Rc::clone(&self.channels),
            channels_wait: self.channels_wait,
            turn: self.rails_turn(),
            seerr: self.desk.as_ref().map(|d| {
                Box::new(SeerrView {
                    search: d.lists().search_info(),
                    discover: d.lists().discover(),
                    own: d.own(),
                })
            }),
        });
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            if let UiEvent::Secondary { action, x, y } = &ev {
                let tile = self
                    .vm
                    .results()
                    .groups
                    .iter()
                    .flat_map(|g| g.tiles.iter())
                    .find(|t| *action == Action::from(format!("menu:{}", t.row_key).as_str()))
                    .cloned();
                if let Some(t) = tile {
                    self.menu_at = swiftly_layout::Point::new(*x, *y);
                    self.menu.open(
                        &t,
                        &crate::tile_menu::context_for(Some(&t)),
                        self.menu_at,
                        false,
                    );
                }
                continue;
            }
            if let UiEvent::HoverRest(a) = &ev {
                // The pointer rested on a result: the title behind it is fetched ahead (`Suite::prefetch`).
                if let Some(t) = self
                    .vm
                    .results()
                    .groups
                    .iter()
                    .flat_map(|g| g.tiles.iter())
                    .find(|t| *a == Action::from(format!("rest:{}", t.row_key).as_str()))
                {
                    self.rested.push(t.id.clone());
                } else if let Some(hit) = self.seerr_at_rest(a) {
                    self.seerr_rested.push(hit);
                }
                continue;
            }
            if let UiEvent::Tap(a) = &ev
                && self.menu.is_open()
            {
                match self.menu.tap(a) {
                    Some(crate::desk::Pick::Row(id, i)) => self.picked(&id, i),
                    Some(crate::desk::Pick::Device(id, device)) => {
                        self.requests
                            .push(swiftly_vm::TileRequest::PlayOn { id, device });
                    }
                    _ => {}
                }
                continue;
            }
            if let UiEvent::Tap(a) = ev {
                crate::forms::note_tap(&a);
                let is = |s: &str| a == Action::from(s);
                for i in 0..crate::home::TABS.len() {
                    if is(&format!("tab:{i}")) {
                        self.tab = i;
                    }
                }
                for ch in tv_letters() {
                    if is(&format!("key:{ch}")) {
                        let typed = key_typed(&ch.to_string(), self.field.editor.text());
                        self.field.editor.set_text(&typed);
                        self.query();
                    }
                }
                if is("key:space") && space_fits(self.field.editor.text()) {
                    let _ = self.text_event(&TextInputEvent::Text(" ".into()));
                } else if is("key:delete") {
                    self.backspace();
                }
                if is("field.focus") {
                    self.field.set_focused(true, self.now);
                } else if is("field.clear") || is("search.clear") {
                    self.clear_text();
                } else if is(crate::home::SWITCH) {
                    crate::desk::request_switch_server();
                } else if is("recents.clear") {
                    self.vm.send(SearchIntent::ClearRecents);
                } else if is("retry") {
                    self.query();
                }
                for (i, w) in self.vm.recents().iter().enumerate() {
                    if is(&format!("recent:{i}")) {
                        self.field.editor.set_text(w);
                        self.field.set_focused(false, self.now);
                        self.vm.send(SearchIntent::Pick { term: w.clone() });
                    }
                }
                if let Some(d) = &self.desk {
                    let lists = d.lists();
                    // The people and collections of the own library that the answer named.
                    let own = swiftly_vm::own_search(&lists.search_info(), &d.own());
                    for (i, person) in own.people.iter().enumerate() {
                        if is(&format!("own-p:{i}")) {
                            self.person_tapped = Some(person_tap(person));
                            self.vm.send(SearchIntent::Remember);
                        }
                    }
                    for (i, c) in own.collections.iter().enumerate() {
                        if is(&format!("tile:own-c:{i}")) {
                            self.tile_tapped = Some(collection_tile(i, c));
                            self.vm.send(SearchIntent::Remember);
                        }
                    }
                    if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
                        let info = lists.search_info();
                        for (i, t) in crate::pages_screen::seerr_views::outside_tiles(&info)
                            .iter()
                            .enumerate()
                        {
                            if is(&format!("seerr-0:{i}")) {
                                self.seerr_tapped =
                                    Some(crate::pages_screen::seerr_views::hit_of(t));
                            }
                        }
                    }
                    for (g, group) in lists.search_info().groups.iter().enumerate() {
                        if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
                            break;
                        }
                        for (i, t) in group.tiles.iter().enumerate() {
                            if is(&format!("seerr-{g}:{i}")) {
                                self.seerr_tapped =
                                    Some(crate::pages_screen::seerr_views::hit_of(t));
                            }
                        }
                    }
                    for (r, rail) in lists.discover().rails.iter().enumerate() {
                        for (i, t) in rail.tiles.iter().enumerate() {
                            if is(&format!("rail-{r}:{i}")) {
                                // A title the library has opens its own page, not Seerr's.
                                if let Some(own) = d.own().get(&(t.art.clone(), t.tmdb)) {
                                    self.opened.push(own.id.clone());
                                } else {
                                    self.seerr_tapped =
                                        Some(crate::pages_screen::seerr_views::hit_of(t));
                                }
                            }
                        }
                    }
                    if is("seerr-retry") {
                        let term = self.flow_term.clone();
                        let lists = std::sync::Arc::clone(lists);
                        d.run(async move {
                            let _ = lists.search(term).await;
                        });
                    }
                }
                for r in self.channels.iter() {
                    if is(&format!("chan:{}", r.id)) {
                        self.channel_tapped = Some(r.id.clone());
                        self.vm.send(SearchIntent::Remember);
                    }
                }
                for g in &self.vm.results().groups {
                    for t in &g.tiles {
                        if is(&format!("tile:{}", t.row_key)) {
                            self.opened.push(t.id.clone());
                            self.vm.send(SearchIntent::Remember);
                        }
                    }
                }
            }
        }
    }

    /// A row of the right-click menu was chosen: the entry is carried out here or handed to the host.
    fn picked(&mut self, id: &str, row: usize) {
        use crate::tile_menu::Entry;
        let tile = self
            .vm
            .results()
            .groups
            .iter()
            .flat_map(|g| g.tiles.iter())
            .find(|t| t.id == id)
            .cloned();
        let cx = crate::tile_menu::context_for(tile.as_ref());
        let entries = crate::tile_menu::entries(crate::home::Form::Desktop, &cx, tile.as_ref());
        match entries.get(row) {
            Some(Entry::Play) => {
                crate::desk::request_play(id);
                self.vm.send(SearchIntent::Remember);
            }
            Some(Entry::FromStart) => {
                crate::desk::request_play_from_start(id);
                self.vm.send(SearchIntent::Remember);
            }
            Some(Entry::Overview) => {
                self.opened.push(id.to_owned());
                self.vm.send(SearchIntent::Remember);
            }
            Some(Entry::Load) => crate::desk::request_download(id),
            Some(Entry::Together) => self
                .requests
                .push(swiftly_vm::TileRequest::Together { id: id.to_owned() }),
            Some(Entry::PlayOn) => {
                self.menu
                    .open_devices(id, &cx.host.play_on, self.menu_at, false)
            }
            Some(e @ (Entry::Watched | Entry::Unwatched | Entry::Remember)) => {
                if let Some(t) = &tile {
                    let _ = crate::tile_menu::run(e, t, &cx);
                }
            }
            Some(Entry::Remove | Entry::Unload) | None => {}
        }
    }

    /// The frame `[x, y, w, h]` of a keyed node (tests).
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// The requests of the tile menu for the host since the last call.
    pub fn take_requests(&mut self) -> Vec<swiftly_vm::TileRequest> {
        std::mem::take(&mut self.requests)
    }

    /// Whether the right-click menu is open.
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// The shortcut of `entry` (Ctrl+D, Ctrl+Shift+G) while the right-click menu is open. False when it did nothing.
    pub fn menu_shortcut(&mut self, entry: &crate::tile_menu::Entry) -> bool {
        match self.menu.pick_entry(entry) {
            Some(crate::desk::Pick::Row(id, i)) => {
                self.picked(&id, i);
                true
            }
            _ => false,
        }
    }

    /// A right click on a result tile.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        self.menu.close();
        let hit = self.ui.secondary_click(x, y, now);
        self.drain();
        hit
    }

    /// The menu key and Shift+F10: the menu of the tile that has the keyboard focus, its first row highlighted. False when
    /// nothing opened.
    pub fn open_menu_at_focus(&mut self, now: f64) -> bool {
        if self.menu.is_open() || !self.ui.secondary_at_focus(now) {
            return false;
        }
        self.drain();
        if !self.menu.is_open() {
            return false;
        }
        let _ = self.menu.key(swiftly_ui::popover::MenuKey::Down, now);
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

    /// Arrow, Tab, Enter or Esc.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if self.menu.is_open() {
            use swiftly_ui::popover::MenuKey as K;
            let k = match key {
                swiftly_ui::NavKey::Arrow(swiftly_ui::Dir::Up) => Some(K::Up),
                swiftly_ui::NavKey::Arrow(swiftly_ui::Dir::Down) => Some(K::Down),
                swiftly_ui::NavKey::Enter => Some(K::Enter),
                swiftly_ui::NavKey::Escape => Some(K::Escape),
                _ => None,
            };
            if let (Some(k), true) = (k, down) {
                match self.menu.key(k, now) {
                    Some(crate::desk::Pick::Row(id, i)) => self.picked(&id, i),
                    Some(crate::desk::Pick::Device(id, device)) => {
                        self.requests
                            .push(swiftly_vm::TileRequest::PlayOn { id, device });
                    }
                    _ => {}
                }
            }
            return swiftly_ui::Outcome::None;
        }
        let out = self.ui.nav_key(key, down, now);
        self.drain();
        out
    }
    /// Desktop field: a press inside the field puts the caret at the pointer, a drag extends the selection. Returns whether
    /// the press was in the field (the clear button is not).
    fn place_caret(&mut self, x: f32, y: f32, extend: bool) -> bool {
        if Form::of(self.ui.env().idiom) != Form::Desktop {
            return false;
        }
        let Some([fx, fy, fw, fh]) = self.ui.frame_of("field") else {
            return false;
        };
        let Some([tx, ..]) = self.ui.frame_of("field.text") else {
            return false;
        };
        let on_clear = self
            .ui
            .frame_of("field.clear")
            .is_some_and(|[cx, cy, cw, ch]| x >= cx && x <= cx + cw && y >= cy && y <= cy + ch);
        if on_clear || (!extend && (x < fx || x > fx + fw || y < fy || y > fy + fh)) {
            return false;
        }
        let d = self.field.editor.display();
        let style = browse::search_look_mac().style;
        let layout = self.cx.text.borrow_mut().layout(
            &d.text,
            &style,
            None,
            None,
            swiftly_text::Align::Start,
        );
        let index = layout
            .hit_test(x - tx, 0.0)
            .min(self.field.editor.text().len());
        self.field.set_focused(true, self.now);
        let _ = self.field.apply(
            &TextInputEvent::SetCaret { index, extend },
            self.clip.as_mut(),
            self.now,
        );
        true
    }
    /// A finger goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.dragging = self.place_caret(x, y, false);
        self.ui.touch_down(x, y, now);
        self.drain();
    }
    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        if self.dragging {
            self.place_caret(x, y, true);
        }
        self.ui.touch_move(x, y, now);
        self.drain();
    }
    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.dragging = false;
        self.ui.touch_up(x, y, now);
        self.drain();
    }
    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        self.ui.touch_cancel(now);
        self.drain();
    }
    /// One frame at `now` ms.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        self.hub.open();
        self.hub.frame(now);
        self.sync();
        let mut list = {
            let _t = crate::stats::span("search: layout and paint");
            self.ui.frame(now)
        };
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

    /// Another frame is wanted (an animation, or the search is still running).
    pub fn wants_frame(&self) -> bool {
        // A focused field no longer asks for every frame: its caret needs one only when it toggles (`next_wake`).
        self.hub.busy()
            || self.ui.needs_frame()
            || self
                .desk
                .as_ref()
                .is_some_and(|d| d.busy() || d.changed() != self.seerr_seen)
            || matches!(self.vm.status().status, SearchStatus::Searching)
            || self.rails_coming()
    }

    /// The next moment (ms, app clock) the page changes without any event: the caret of the focused field toggles.
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        self.field
            .focused
            .then(|| swiftly_ui::field::next_blink_at(now, self.field.last_input_ms))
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
}

#[cfg(test)]
mod channel_row_tests {
    use super::*;

    #[test]
    fn a_series_hit_names_its_seasons_under_the_poster() {
        swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse("de")));
        let hit = |kind: &str, year, child_count| Tile {
            id: "t".into(),
            row_key: "t".into(),
            title: "Hafenlichter".into(),
            subtitle: Some("2020".into()),
            progress: None,
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: swiftly_vm::TileFacts {
                kind: Some(kind.into()),
                year,
                child_count,
                ..Default::default()
            },
        };
        let line = |t: Tile, form| hit_tile(&t, form).subtitle.unwrap_or_default();
        let one = || hit("Series", Some(2020), Some(1));
        assert_eq!(line(one(), Form::Desktop), "2020 · 1 Staffel");
        assert_eq!(
            line(hit("Series", Some(2020), Some(3)), Form::Desktop),
            "2020 · 3 Staffeln"
        );
        assert_eq!(
            line(hit("Series", None, Some(1)), Form::Desktop),
            "1 Staffel"
        );
        assert_eq!(line(hit("Series", Some(2020), None), Form::Desktop), "2020");
        assert_eq!(
            line(hit("Movie", Some(2020), Some(3)), Form::Desktop),
            "2020"
        );
        assert_eq!(line(one(), Form::Tv), "2020");
        swiftly_l10n::set_thread_locale(None);
    }

    /// "Auf deinem Server" stands at the same place as before `SEARCH_TOP`: on the desktop the page's start took over 16 of its
    /// room, on touch the page starts where it did and the heading keeps all of it.
    #[test]
    fn the_own_heading_keeps_its_place_in_every_form() {
        let under = |idiom, w: f32, h: f32| {
            let env = Env::new(swiftly_layout::Size::new(w, h), 1.0, idiom);
            let mut ui = Ui::new(
                move |_: &u8, env: &Env, cx: &Cx| {
                    let m = browse::metrics(env);
                    let below = Node::fixed(10.0, 10.0).key("under");
                    let col = vec![own_heading(cx, &m, 1), below];
                    fill_frame(
                        Node::vstack(Align::Start, Some(0.0), col),
                        Alignment::TOP_LEADING,
                    )
                },
                0u8,
                env,
                Cx::deterministic(),
            );
            let _ = ui.frame(0.0);
            ui.frame_of("under").expect("the node below")[1]
        };
        let desktop = under(swiftly_ui::Idiom::Desktop, 1454.0, 909.0);
        let phone = under(swiftly_ui::Idiom::Phone, 390.0, 844.0);
        let moved = crate::desk::SEARCH_TOP - crate::desk::LIB_TOP;
        assert!(
            (phone - desktop - moved).abs() < 0.6,
            "phone {phone}, desktop {desktop}"
        );
    }

    /// Without Seerr the group's title is the first heading: the posters under it start 92 under the search field.
    #[test]
    fn the_first_group_stands_where_the_macs_does() {
        let env = Env::new(
            swiftly_layout::Size::new(1454.0, 909.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = SearchScreen::new(env, Cx::deterministic(), Scenario::Ready, &[]);
        s.type_text("nord");
        SearchScreen::settle(s.vm());
        for i in 1..40 {
            let _ = s.frame(f64::from(i) * 16.0);
        }
        let [_, y, _, _] = s.frame_of("h:0").expect("the first hit");
        assert!(
            (y - (crate::desk::TOP_CENTER + crate::desk::TOP_FIELD_H / 2.0 + 92.0)).abs() < 1.5,
            "the first poster starts at {y}"
        );
    }

    #[test]
    fn a_found_channel_ends_at_the_window_with_the_time_left_in_view() {
        let env = Env::new(
            swiftly_layout::Size::new(1454.0, 909.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = SearchScreen::new(env, Cx::deterministic(), Scenario::Empty, &[]);
        let mut now = 0.0;
        let mut run = |s: &mut SearchScreen, frames: u32| {
            for _ in 0..frames {
                now += 16.0;
                let _ = s.frame(now);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        run(&mut s, 5);
        s.type_text("Kanal 1190");
        let row = crate::live_page::Row {
            id: "c1190".into(),
            number: "1190".into(),
            name: "Kanal 1190".into(),
            initials: "K".into(),
            hue: 0,
            now: Some("Feature 13".into()),
            episode: None,
            remaining: Some("Noch 16 Min.".into()),
            after: Some("Danach 04:00 Feature 14".into()),
            progress: 0.4,
            label: "Kanal 1190".into(),
            logo: None,
            favourite: false,
        };
        for _ in 0..40 {
            s.set_channels(vec![row.clone()], false);
            run(&mut s, 10);
            if s.frame_of("chan:c1190").is_some() {
                break;
            }
        }
        let [x, _, w, _] = s.frame_of("chan:c1190").expect("the channel's row");
        assert!(
            (x + w - 1454.0).abs() < 1.0,
            "the row runs from {x} to {}",
            x + w
        );
    }
}
