//! What the Library and Search screens share: sizes per form factor, the grid tile, the bottom sheet (sort, filter and
//! tile menus), the search field, the page chrome around a body, and the scripted server behind `--demo library|search`
//! (a `MockTransport`, no network). Numbers come from the Swift `Theme`, `PosterTile`, `ValuePill`, `SelectionSheet`,
//! `SearchField` and `SheetModifier`; the per-screen differences are noted in the code and
//! `search-screen.md`.

use crate::art;
use crate::home::{self, Bar, Form, fill_frame, ins, rgba, text};
use futures_executor::ThreadPool;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use swiftly_design::tokens::{touch, tv};
use swiftly_design::tokens_generated::color;
use swiftly_design::tokens_generated::desktop as dsk;
use swiftly_jellyfin::ServerKind;
use swiftly_layout::{Align, Alignment, EdgeInsets, Size};
use swiftly_library::MemoryStore;
use swiftly_net::{ErrorKind, MockTransport};
use swiftly_render::Color;
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, FocusLook, Idiom, ImageId, Node, Paint, Tones};
use swiftly_vm::{AccountRef, Badge, Clock, Host, Sleeper, Spawner, Tile};

/// The address the offline states name.
pub const SERVER: &str = "tv.example.test";

/// What the scripted server does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    /// Answers with titles.
    Ready,
    /// Not asked yet (library only): the status stays `Loading`.
    Loading,
    /// Every request fails.
    Offline,
    /// The server answers with nothing.
    Empty,
    /// Worst-case data (`break-ui`): 10,000 titles, very long, Arabic, Japanese and emoji names, missing posters, huge
    /// numbers.
    Worst,
}

struct Pool(ThreadPool);
impl Spawner for Pool {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        self.0.spawn_ok(task);
    }
}
struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> f64 {
        1000.0
    }
}
/// Sleeps by blocking a pool thread (the pool has two; the debounce is 0.3 s).
pub struct ThreadSleeper;
impl Sleeper for ThreadSleeper {
    fn sleep(&self, seconds: f64) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move { std::thread::sleep(Duration::from_secs_f64(seconds)) })
    }
}

/// A host over a small thread pool and an in-memory store.
///
/// # Panics
/// If the thread pool cannot be created.
pub fn host() -> Host {
    let pool = ThreadPool::builder().pool_size(2).create();
    Host {
        spawner: Arc::new(Pool(pool.unwrap_or_else(|e| panic!("thread pool: {e}")))),
        clock: Arc::new(FixedClock),
        store: Arc::new(MemoryStore::new()),
        locale: swiftly_l10n::current_locale(),
        device_name: "Demo".into(),
        client_version: "0.0.0".into(),
        zone: swiftly_vm::system_zone(),
        cache: None,
    }
}

/// The account the demos sign in with.
pub fn account() -> AccountRef {
    AccountRef {
        base_url: format!("https://{SERVER}"),
        user_id: "demo-user".into(),
        token: "DEMO".into(),
        server_kind: ServerKind::Jellyfin,
        device_id: "demo-device".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    }
}

// l10n:demo-begin (made-up titles of the `--demo library|search` server, never shown by the real app)
const TITLES: [&str; 14] = [
    "Nordlicht",
    "Sommerregen",
    "Die Brücke",
    "Der Weg zurück",
    "Stilles Wasser",
    "Letzte Ausfahrt",
    "Papierschiffe",
    "Das andere Ufer",
    "Winterlicht",
    "Halbe Wahrheit",
    "Ein ruhiger Ort",
    "Fremde Küste",
    "Goldener Herbst",
    "Nachtzug",
];

/// A title a real library can hold, for the `Worst` scenario: the longest realistic names, right-to-left and CJK
/// scripts, emoji (also a joined family), one letter, a name with a colon and a year.
pub fn worst_title(i: usize) -> &'static str {
    const WORST: [&str; 9] = [
        "Die unglaubliche und wahre Geschichte des außergewöhnlichen Herrn Bartholomäus von und zu Hohenlohe-Schillingsfürst, Teil 3: Die Rückkehr des Königs der Nacht (Director's Cut)",
        "مسلسل الحياة الجميلة في القرية الصغيرة الجزء الثاني",
        "千と千尋の神隠し ~ スタジオジブリ作品 完全版",
        "👨‍👩‍👧‍👦 Familienbande 🎬🍿",
        "M",
        "Pirates of the Caribbean: Dead Men Tell No Tales — Extended Version (2017) [2160p HDR]",
        "Ñandú & Çiğdem: Ångström’s Œuvre",
        "Supercalifragilisticexpialidocious-Zwischenmahlzeitenverordnungsentwurf",
        "ภาพยนตร์เรื่องยาวเกี่ยวกับการเดินทางข้ามประเทศไทย",
    ];
    WORST[i % WORST.len()]
}

/// `json` with the demo titles swapped for `worst_title`s and every third poster dropped (`Worst` scenario).
pub fn worstify(json: &str) -> String {
    let mut out = json.to_owned();
    for (k, t) in TITLES.iter().enumerate() {
        out = out.replace(&format!("\"{t}\""), &format!("\"{}\"", worst_title(k)));
    }
    let key = "\"ImageTags\":{\"Primary\":\"";
    let mut res = String::with_capacity(out.len());
    let mut rest = out.as_str();
    let mut n = 0_usize;
    while let Some(at) = rest.find(key) {
        res.push_str(&rest[..at]);
        let tail = &rest[at + key.len()..];
        let end = tail.find("\"}").map_or(tail.len(), |e| e + 2);
        if n % 3 != 2 {
            res.push_str(key);
            res.push_str(&tail[..end]);
        } else {
            res.push_str("\"ImageTags\":{}");
        }
        n += 1;
        rest = &tail[end..];
    }
    res.push_str(rest);
    res
}

fn item(i: usize, series: bool) -> String {
    let name = TITLES[i % TITLES.len()];
    let user = match i % 6 {
        1 => r#""UserData":{"Played":true,"IsFavorite":true}"#.to_owned(),
        2 => r#""UserData":{"Played":true}"#.to_owned(),
        3 => format!(
            r#""UserData":{{"PlaybackPositionTicks":{},"PlayedPercentage":{}.0,"Played":false}}"#,
            (i as u64 + 2) * 3_000_000_000_u64,
            20 + (i * 13) % 60
        ),
        _ => r#""UserData":{"Played":false}"#.to_owned(),
    };
    let kind = if series { "Series" } else { "Movie" };
    // Audio German for every third title, English for the rest: what the filter sheet's language rows are read from.
    let language = if i.is_multiple_of(3) { "deu" } else { "eng" };
    format!(
        r#"{{"Id":"x{i}","Name":"{name}","Type":"{kind}","ProductionYear":{},"ChildCount":3,"RunTimeTicks":54000000000,"ImageTags":{{"Primary":"p-x{i}"}},"MediaSources":[{{"MediaStreams":[{{"Type":"Audio","Language":"{language}"}}]}}],{user}}}"#,
        2008 + i % 16
    )
}

/// `count` titles as a Jellyfin list answer.
pub fn list(count: usize, series: bool) -> String {
    let items: Vec<String> = (0..count).map(|i| item(i, series || i % 5 == 4)).collect();
    format!(
        r#"{{"Items":[{}],"TotalRecordCount":{count}}}"#,
        items.join(",")
    )
}

/// The scripted server: `count` titles for `/Items`, or the failure/empty answers.
pub fn transport(scenario: Scenario, count: usize, series: bool) -> MockTransport {
    // The demo server's libraries are named like an English server names them; the library title shows this name.
    let (movies, shows) = (swiftly_l10n::tr("Filme"), swiftly_l10n::tr("Serien"));
    let views = format!(
        r#"{{"Items":[{{"Id":"lib-movies","Name":"{movies}","Type":"CollectionFolder","CollectionType":"movies"}},{{"Id":"lib-shows","Name":"{shows}","Type":"CollectionFolder","CollectionType":"tvshows"}}],"TotalRecordCount":2}}"#
    );
    let views = views.as_str();
    match scenario {
        Scenario::Offline => ["UserViews", "/Items"]
            .iter()
            .fold(MockTransport::new(), |m, p| {
                m.route_error(p, ErrorKind::Network { code: -1009 })
            }),
        Scenario::Empty => MockTransport::new().route("UserViews", 200, views).route(
            "/Items",
            200,
            &list(0, series),
        ),
        Scenario::Worst => MockTransport::new().route("UserViews", 200, views).route(
            "/Items",
            200,
            &worstify(&list(10_000, series))
                .replace("\"ChildCount\":3", "\"ChildCount\":12345")
                .replace("\"ProductionYear\":20", "\"ProductionYear\":99"),
        ),
        _ => MockTransport::new()
            .route("UserViews", 200, views)
            // The production years the filter sheet offers as decades (the titles' years are 2008..2023).
            .route(
                "Items/Filters",
                200,
                r#"{"Years":[2023,2020,2015,2010,2008]}"#,
            )
            .route("/Items", 200, &list(count, series)),
    }
}

// l10n:demo-end

// ---- sizes ---------------------------------------------------------------------------------------------------------

/// Sizes of the grid pages per form factor (`Theme` of each Swift app).
#[derive(Clone, Copy)]
pub struct Metrics {
    /// The form factor.
    pub form: Form,
    /// Page edge.
    pub edge: f32,
    /// Smallest gap between two tiles.
    pub gap: f32,
    /// Gap between two rows (`Theme.gridRowGap`).
    pub row_gap: f32,
    /// Tile width: the target for flexible tiles (touch), the fixed width otherwise.
    pub tile_w: f32,
    /// Tile height of the fixed layouts.
    pub tile_h: f32,
    /// Tile corner.
    pub corner: f32,
    /// Title style under a tile.
    pub title: swiftly_design::TextStyle,
    /// Second line style.
    pub small: swiftly_design::TextStyle,
    /// Width taken away by the sidebar.
    pub side: f32,
    /// Distance of the content from the top of the page.
    pub top: f32,
}

impl Metrics {
    /// Where the first row of a root page starts: `Theme.rootContentTop`, the content top plus the iPad's air under the top
    /// row (`Style.swift:198`; 56 + 24 on the Mac). Pages that are not roots keep `top`.
    pub fn root_top(&self) -> f32 {
        if self.form == Form::Desktop {
            // The Catalyst page: the title line of a library page starts here (measured, 96 pt layout).
            crate::desk::LIB_TOP
        } else {
            self.top
        }
    }
}

/// The metrics of `env`.
pub fn metrics(env: &Env) -> Metrics {
    let form = Form::of(env.idiom);
    let pad = env.idiom == Idiom::Pad;
    match form {
        Form::Touch => Metrics {
            form,
            edge: if pad {
                touch::EDGE_PAGE_WIDE
            } else {
                touch::EDGE_SPACING
            },
            gap: touch::TILE_SPACING,
            row_gap: 32.0,
            tile_w: if pad { 124.0 } else { 104.0 },
            tile_h: 0.0,
            corner: touch::CORNER_TILE,
            title: touch::text::TILE,
            small: touch::text::SMALL,
            side: 0.0,
            top: env.safe.top + 58.0 + 8.0,
        },
        Form::Desktop => Metrics {
            form,
            // The Catalyst Mac app lays the grid out the iPad's way: flexible tiles of at least `tileTarget(wide:)` = 160, 12 apart
            // (`Theme.tileSpacing`), rows 32 apart (`Theme.gridRowGap`), the wide page margin.
            edge: crate::desk::EDGE,
            gap: touch::TILE_SPACING,
            row_gap: 32.0,
            tile_w: 160.0,
            tile_h: 0.0,
            // `Radius.tile` of the package (16), as the start rail has it; the desktop scale's 12 left the grid's posters 2.5 pt
            // too square at 1 pt above the foot (reference is now Catalyst build 61: inset 10.0 there, 8.0 here).
            corner: home::mac::RADIUS_POSTER,
            // `SwiftlyTile` (`Tile.swift:846-847`): the title 13 regular, the line under it 13 (the package's `labelTile` and
            // `captionSmall`, read on the phone scale).
            title: crate::forms::mac::style(crate::forms::mac::GROUP_TITLE),
            small: crate::forms::mac::style(crate::forms::mac::UNDER),
            side: crate::sidebar_width::width(),
            top: dsk::SPACE_CONTENT_TOP,
        },
        Form::Tv => Metrics {
            form,
            edge: 80.0,
            gap: tv::TILE_SPACING,
            row_gap: 58.0,
            tile_w: tv::POSTER_WIDTH,
            tile_h: tv::POSTER_HEIGHT,
            corner: 18.0,
            title: tv::text::TILE,
            small: tv::text::SMALL,
            side: 0.0,
            top: tv::CONTENT_TOP,
        },
    }
}

/// The grid geometry for the width the page has: columns, tile size, gap.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grid {
    /// Columns.
    pub columns: usize,
    /// Tile width.
    pub w: f32,
    /// Tile image height.
    pub h: f32,
    /// Gap between two tiles in a row.
    pub gap: f32,
}

/// The least width of a tile when a wide window shows three instead of two (`Theme.columns`, `Style.swift:545-553`).
const WIDE_TILE_MIN: f32 = 140.0;

/// `Theme.columns` (flexible tiles on touch and desktop) and the Mac/tv rule (fixed tiles spread to both edges).
pub fn grid(m: &Metrics, page_w: f32) -> Grid {
    let usable = (page_w - m.side - 2.0 * m.edge).max(m.tile_w);
    if m.form != Form::Tv {
        let fit = (((usable + m.gap) / (m.tile_w + m.gap)).floor() as usize).max(2);
        // Two posters in a narrow window come out huge: three, as long as each keeps 140 (`Theme.columns`, `wide`).
        let three = (usable - 2.0 * m.gap) / 3.0 >= WIDE_TILE_MIN;
        let n = if m.form == Form::Desktop && fit < 3 && three {
            3
        } else {
            fit
        };
        let w = (usable - (n - 1) as f32 * m.gap) / n as f32;
        Grid {
            columns: n,
            w,
            h: (w * 1.5).round(),
            gap: m.gap,
        }
    } else {
        let n = (((usable + m.gap) / (m.tile_w + m.gap)).floor() as usize).max(1);
        let gap = if m.form == Form::Tv {
            m.gap
        } else if n > 1 {
            m.gap.max((usable - n as f32 * m.tile_w) / (n - 1) as f32)
        } else {
            0.0
        };
        Grid {
            columns: n,
            w: m.tile_w,
            h: m.tile_h,
            gap,
        }
    }
}

/// Height of two single text lines, `gap` apart (the title and the line under a tile).
pub fn two_lines_height(
    cx: &Cx,
    a: swiftly_design::TextStyle,
    b: swiftly_design::TextStyle,
    gap: f32,
) -> f32 {
    let line = |st: swiftly_design::TextStyle| {
        cx.measure_text(
            "Ag",
            &swiftly_text::TextStyle::from(st),
            Some(1),
            swiftly_layout::Proposal::NIL,
        )
        .h
    };
    line(a) + gap + line(b)
}

/// A grid of `count` cells in rows of `columns`, built a row at a time when the row comes near the window. A cell asks
/// for its picture when it is built, so a grid that builds every cell asks for far more pictures than the page holds
/// and the rest stay grey. `row` is the size of one row; `cell(i)` builds cell `i`. With `lazy` false every row is
/// built (the TV keeps its focus headroom per row).
pub fn lazy_rows(
    lazy: bool,
    count: usize,
    columns: usize,
    gap: f32,
    row_gap: f32,
    row: Size,
    cell: impl Fn(usize) -> Node + 'static,
) -> Node {
    let columns = columns.max(1);
    if !lazy {
        let rows = (0..count.div_ceil(columns))
            .map(|r| {
                let cells = (r * columns..count.min((r + 1) * columns))
                    .map(&cell)
                    .collect();
                Node::hstack(Align::Start, Some(gap), cells)
            })
            .collect();
        return Node::vstack(Align::Start, Some(row_gap), rows);
    }
    Node::lazy_stack(
        swiftly_layout::Axis::Vertical,
        row_gap,
        count.div_ceil(columns),
        row,
        0.0,
        0.0,
        move |r| {
            let cells = (r * columns..count.min((r + 1) * columns))
                .map(&cell)
                .collect();
            Node::hstack(Align::Start, Some(gap), cells)
        },
    )
}

/// Height of the two text lines under a tile.
pub fn text_height(cx: &Cx, m: &Metrics) -> f32 {
    let line = |st: swiftly_design::TextStyle| {
        cx.measure_text(
            "Ag",
            &swiftly_text::TextStyle::from(st),
            Some(1),
            swiftly_layout::Proposal::NIL,
        )
        .h
    };
    line(m.title) + 2.0 + line(m.small)
}

/// The pictures standing in for server images.
#[derive(Clone)]
pub struct Art {
    posters: Vec<ImageId>,
    /// The image hub, attached by the screen's `with_images`; without one every picture is demo art.
    pub hub: crate::hub::HubSlot,
}

impl Art {
    /// Adds the poster set to `cx`.
    pub fn new(cx: &Cx) -> Art {
        Art {
            posters: art::posters(cx),
            hub: std::rc::Rc::new(std::cell::RefCell::new(None)),
        }
    }
    /// The pictures of a page that already has the poster set.
    pub(crate) fn of(posters: Vec<ImageId>, hub: crate::hub::HubSlot) -> Art {
        Art { posters, hub }
    }
    fn pick(&self, id: &str) -> Option<ImageId> {
        let h = id.bytes().fold(7_usize, |a, b| {
            a.wrapping_mul(31).wrapping_add(usize::from(b))
        });
        self.posters.get(h % self.posters.len().max(1)).copied()
    }
}

/// The Mac `TileBadge` in the top right corner of a poster: a checkmark (watched), "N offen" (a series that was started)
/// or "N Staffeln" (a series nobody started); 10/600 white on `reason` 78 %, radius 8, 6 pt from the edges.
pub(crate) fn tile_mark(cx: &Cx, icons: &Icons, tile: &Tile) -> Option<Node> {
    tile_mark_of(cx, icons, &tile.badges)
}

/// [`tile_mark`] for the badges themselves (a Seerr rail's own title has no `Tile`, only its mark).
pub(crate) fn tile_mark_of(cx: &Cx, icons: &Icons, badges: &[Badge]) -> Option<Node> {
    let mut parts = Vec::new();
    let label = if badges.contains(&Badge::Watched) {
        // `SwiftlyTileBadgeView`: the check in the badge token (13) in bold.
        parts.push(icons.node("check", 13.0, true, color(color::TEXT_PRIMARY)));
        None
    } else {
        badges.iter().find_map(|b| match b {
            Badge::Unplayed { count } => Some(swiftly_l10n::t_args(
                "%lld offen",
                &[swiftly_l10n::Arg::Int(i64::from(*count))],
            )),
            Badge::Seasons { count: 1 } => Some(swiftly_l10n::tr("1 Staffel").to_owned()),
            Badge::Seasons { count } => Some(swiftly_l10n::plural(
                "%lld Staffeln",
                i64::from(*count),
                &[swiftly_l10n::Arg::Int(i64::from(*count))],
            )),
            _ => None,
        })
    };
    if let Some(l) = &label {
        // `captionStrong` (13 semibold; the Mac typeface sets no tracking).
        parts.push(text(
            cx,
            l,
            style(13.0, 600),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ));
    }
    if parts.is_empty() {
        return None;
    }
    // `SwiftlyTileBadgePlate`: 6 either side, 22 high and at least 22 wide, radius small (8), `badgeTileSurface` (10,10,11 at 78 %).
    Some(
        Node::hstack(Align::Center, Some(4.0), parts)
            .padding(EdgeInsets::symmetric(6.0, 0.0))
            .flex_frame(swiftly_layout::FlexFrame {
                min_w: Some(22.0),
                min_h: Some(22.0),
                max_h: Some(22.0),
                align: Some(Alignment::CENTER),
                ..swiftly_layout::FlexFrame::default()
            })
            .background(
                Node::rect(rgba(color::SURFACE_BASE, 0.78), 8.0),
                Alignment::CENTER,
            )
            .padding(EdgeInsets::all(6.0)),
    )
}

/// The colour of a tile's title: a watched title steps down (`SwiftlyTile.titleColor`: `isWatched ? titleQuiet : title`).
pub(crate) fn title_ink(form: Form, badges: &[Badge]) -> swiftly_design::Colour {
    if form == Form::Desktop && badges.contains(&Badge::Watched) {
        color::TEXT_SECONDARY
    } else {
        color::TEXT_PRIMARY
    }
}

/// One title of a grid: image with corner and edge, progress bar, watched mark, name and the quiet line. `key` is the
/// focus key on tv; a tap reports `tile:<id>`, a long press `menu:<id>`.
#[allow(clippy::too_many_arguments)]
/// Design name: PosterCell
pub fn grid_tile(
    cx: &Cx,
    icons: &Icons,
    m: &Metrics,
    art: &Art,
    tile: &Tile,
    g: &Grid,
    key: &str,
) -> Node {
    grid_tile_with(cx, icons, m, art, tile, g, key, None)
}

/// `CollectionMosaic` (`MacCollection.swift`): the placeholder poster of a collection without a picture of its own,
/// made of the posters of its first titles with 2 pt gaps. One title fills the field, two sit side by side, from three
/// on it is a 2 x 2 grid (the last row may hold one). No posters yet: one field with the film symbol.
fn mosaic_node(
    hub: &crate::hub::ImageHub,
    images: &[swiftly_vm::ImageRef],
    w: f32,
    h: f32,
    corner: f32,
) -> Node {
    const GAP: f32 = 2.0;
    let rows: Vec<&[swiftly_vm::ImageRef]> = match images.len() {
        0 => vec![&[]],
        1 | 2 => vec![images],
        _ => vec![&images[..2], &images[2..images.len().min(4)]],
    };
    let row_h = (h - (rows.len() as f32 - 1.0) * GAP) / rows.len() as f32;
    let cells = rows
        .iter()
        .map(|row| {
            let n = row.len().max(1) as f32;
            let cell_w = (w - (n - 1.0) * GAP) / n;
            let cells = if row.is_empty() {
                vec![hub.node(None, cell_w, row_h, 0.0)]
            } else {
                row.iter()
                    .map(|i| hub.node(Some(i), cell_w, row_h, 0.0))
                    .collect()
            };
            Node::hstack(Align::Start, Some(GAP), cells)
        })
        .collect();
    // The Mac clips the whole mosaic as one rounded card (`clipShape(RoundedRectangle)`), the cells themselves are square.
    Node::vstack(Align::Start, Some(GAP), cells)
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .clipped_rounded(corner)
}

/// A tile of the desktop: `caption` under `picture`. Picture and caption grow together under the pointer and give way
/// together to a click (`SwiftlyTileButtonStyle`). The focus ring sits on the picture alone; Enter on it does what the
/// click does.
pub fn tile_body(
    picture: Node,
    caption: Node,
    gap: f32,
    corner: f32,
    key: &str,
    tap: Action,
) -> Node {
    let picture = picture
        .on_tap_silent(tap)
        .focusable(focus_id(key), None)
        .focus_ring(color(crate::look_glow::accent()), corner);
    Node::vstack(Align::Start, Some(gap), vec![picture, caption])
        .key(key)
        .on_tap(tap)
        .hover_grow()
}

/// [`grid_tile`] with the mosaic of a collection card without a picture (`Some`: the posters found so far).
#[allow(clippy::too_many_arguments)]
pub fn grid_tile_with(
    cx: &Cx,
    icons: &Icons,
    m: &Metrics,
    art: &Art,
    tile: &Tile,
    g: &Grid,
    key: &str,
    mosaic: Option<&[swiftly_vm::ImageRef]>,
) -> Node {
    let hub = art.hub.borrow().clone();
    let image = match (hub, tile.image.as_ref()) {
        (Some(hub), _) if mosaic.is_some() => {
            mosaic_node(&hub, mosaic.unwrap_or_default(), g.w, g.h, m.corner)
        }
        // No picture: the ground and the symbol of the kind (`Theme.area`, `tileCharacter`), never demo art.
        (Some(hub), _) => hub.node_with_symbol_sized(
            tile.image.as_ref(),
            g.w,
            g.h,
            m.corner,
            crate::detail_screen::tile_character_icon(
                tile.facts.kind.as_deref(),
                tile.facts.series_id.as_deref(),
            ),
            // `Picture(symbolText:)`: `characterSize` 44.
            44.0,
        ),
        (None, _) => match art.pick(&tile.id) {
            Some(id) => Node::image(id, g.w, g.h, m.corner),
            None => Node::rect(color(color::SURFACE_CONTROL), m.corner).frame(
                Some(g.w),
                Some(g.h),
                Alignment::CENTER,
            ),
        },
    };
    // The Mac tile has no edge stroke (`Tile.swift:490-530`), on Start as in a grid.
    let mut image = if m.form == Form::Desktop {
        image
    } else {
        image.paint(Paint::Stroke {
            color: color(color::BORDER_TILE),
            width: 1.0,
            radius: m.corner,
        })
    };
    if let Some(mark) = tile_mark(cx, icons, tile) {
        image = image.overlay(mark, Alignment::TOP_TRAILING);
    }
    if let Some(share) = tile.progress.filter(|p| *p > 0.0) {
        let bar = home::tile_progress(g.w, m.corner, share);
        image = image.overlay(bar, Alignment::BOTTOM_LEADING);
    }
    let tv = m.form == Form::Tv;
    let mut lines = vec![
        text(
            cx,
            &tile.title,
            m.title,
            title_ink(m.form, &tile.badges),
            Some(1),
            swiftly_text::Align::Start,
        )
        .frame(
            Some(g.w),
            if tv { Some(34.0) } else { None },
            swiftly_ui::components::natural_edge(&tile.title),
        ),
    ];
    if let Some(sub) = tile.subtitle.as_ref().filter(|_| !tv) {
        // The Mac's second line has monospaced digits (`monospacedSubtitle`, `Tile.swift:627`), as on Start.
        let line_text = if m.form == Form::Desktop {
            home::tabular_text
        } else {
            text
        };
        lines.push(
            line_text(
                cx,
                sub,
                m.small,
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .frame(Some(g.w), None, swiftly_ui::components::natural_edge(sub)),
        );
    }
    let tap = Action::from(format!("tile:{}", tile.row_key).as_str());
    let caption = Node::vstack(Align::Start, Some(2.0), lines);
    let mut n = if m.form == Form::Desktop {
        tile_body(image, caption, 8.0, m.corner, key, tap)
    } else {
        Node::vstack(
            Align::Start,
            Some(if tv { 18.0 } else { 8.0 }),
            vec![image, caption],
        )
        .key(key)
        .on_tap(tap)
    }
    .on_long_press(Action::from(format!("menu:{}", tile.row_key).as_str()));
    if m.form == Form::Tv {
        n = n.focusable(focus_id(key), Some(FocusLook::tile(m.corner)));
    }
    if m.form == Form::Desktop {
        // After 150 ms of rest the title behind the tile is fetched ahead (as on Start, `rest:`).
        n = n
            .on_secondary(Action::from(format!("menu:{}", tile.row_key).as_str()))
            .on_hover_rest(Action::from(format!("rest:{}", tile.row_key).as_str()));
    }
    n
}

/// `TilePlaceholder`s in their final shape: `rows` rows of the grid.
pub fn grid_placeholder(m: &Metrics, g: &Grid, rows: usize) -> Node {
    if m.form == Form::Desktop {
        // `GridPlaceholder` (`Style.swift:2391-2423`): the poster 2:3, 8 under it the tile's two lines (as wide as the
        // tile and 42, both 16 high, 2 apart), the tiles and rows as far apart as the real grid's.
        let tile = || {
            Node::vstack(
                Align::Start,
                Some(8.0),
                vec![
                    home::bone(g.w, g.h, m.corner),
                    Node::vstack(
                        Align::Start,
                        Some(2.0),
                        vec![home::bone(g.w, 16.0, 3.0), home::bone(42.0, 16.0, 3.0)],
                    ),
                ],
            )
        };
        let row = || {
            Node::hstack(
                Align::Start,
                Some(m.gap),
                (0..g.columns).map(|_| tile()).collect(),
            )
        };
        return Node::vstack(
            Align::Start,
            Some(m.row_gap),
            (0..rows).map(|_| row()).collect(),
        );
    }
    let row = || {
        let tiles = (0..g.columns)
            .map(|_| home::load_field(g.w, g.h, m.corner))
            .collect();
        Node::hstack(Align::Start, Some(g.gap), tiles)
    };
    Node::vstack(
        Align::Start,
        Some(m.row_gap),
        (0..rows).map(|_| row()).collect(),
    )
}

fn style(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// `ValuePill`: a capsule on the area colour with an 11 pt symbol and a 13 pt label, 30 high. On tv (`tv`) the
/// `CapsuleStyle`: 22 pt symbol at 60 %, 26 semibold label, 24 side padding, 56 high, white 10 % (white when focused).
pub fn value_pill(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    label: &str,
    action: &str,
    tv: bool,
) -> Node {
    if tv {
        let n = Node::hstack(
            Align::Center,
            Some(12.0),
            vec![
                icons.node(asset, 22.0, true, rgba(color::TEXT_PRIMARY, 0.6)),
                text(
                    cx,
                    label,
                    style(26.0, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
            ],
        )
        .padding(EdgeInsets::symmetric(24.0, 0.0))
        .frame(None, Some(56.0), Alignment::CENTER)
        .background(
            Node::rect(Color::new(1.0, 1.0, 1.0, 0.10), 999.0).paint(Paint::FocusFill {
                color: Color::WHITE,
                radius: 999.0,
            }),
            Alignment::CENTER,
        )
        .key(action)
        .on_tap(Action::from(action));
        return n.focusable(focus_id(action), Some(FocusLook::tile(999.0)));
    }
    Node::hstack(
        Align::Center,
        Some(6.0),
        vec![
            icons.node(asset, 11.0, true, color(color::TEXT_PRIMARY)),
            text(
                cx,
                label,
                style(13.0, 500),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
        ],
    )
    .padding(EdgeInsets::symmetric(12.0, 0.0))
    .frame(None, Some(30.0), Alignment::CENTER)
    .background(
        Node::rect(color(color::SURFACE_CONTROL), 15.0),
        Alignment::CENTER,
    )
    .key(action)
    .on_tap(Action::from(action))
}

/// The selection chip of the library and Merkliste pages (`AppParts.chip`, no caret), drawn as the Catalyst app draws it.
pub fn popup_chip(cx: &Cx, icons: &Icons, asset: Option<&str>, label: &str, action: &str) -> Node {
    pad_chip(cx, icons, asset, label, false, action)
}

/// `accent.selection-quiet-pressed` (`tokens-final.json`, `Tokens.generated.swift`); the generated Rust tokens lack it.
const CHIP_CHOSEN_HELD: Color = Color::new(22.0 / 255.0, 66.0 / 255.0, 63.0 / 255.0, 1.0);

/// The Catalyst app's chip (`SwiftlyChip` on the `pad` device, `Chip.swift`): the symbol and the label at 15 (regular, tracking
/// 0.12), 6 apart, 12 on the sides, 32 high (`Size.chipHeight`), a capsule. Resting it is the chip glass (`swiftlyGlass(.chip)`)
/// with its rim and the pure white of everything on glass (`text.on-glass`); chosen it is `accent.selection-quiet` with the
/// `accent.selection` word and symbol. `key` is the tap key.
pub fn pad_chip(
    cx: &Cx,
    icons: &Icons,
    asset: Option<&str>,
    label: &str,
    selected: bool,
    key: &str,
) -> Node {
    pad_chip_face(cx, icons, asset, label, selected, key).on_tap(Action::from(key))
}

/// [`pad_chip`] without its tap: a chip that is there and does nothing (`.disabled`; `SwiftlyChipStyle` has no look of its own
/// for it, so it stays as bright as the others).
pub fn pad_chip_face(
    cx: &Cx,
    icons: &Icons,
    asset: Option<&str>,
    label: &str,
    selected: bool,
    key: &str,
) -> Node {
    let white = swiftly_ui::components::ON_GLASS;
    let ink = Tones::new(color(white), color(color::ACCENT_SELECTION));
    // What lies on the glass: nothing at rest, white 12 % while held (`restingVeil`); the chosen fill covers the glass and is
    // one step lighter while held (`selectedFill`).
    let chosen = color(color::ACCENT_SELECTION_QUIET);
    let fill = Tones::new(Color::new(chosen.r, chosen.g, chosen.b, 0.0), chosen).held(
        Color::new(1.0, 1.0, 1.0, color::SURFACE_FOCUS.a),
        CHIP_CHOSEN_HELD,
    );
    let toggle = swiftly_ui::feel::toggle();
    let mut kids = Vec::new();
    if let Some(asset) = asset {
        // `icon.partFont(labelChip)`: the symbol is as big as the word (15), not the 11 of `Image(icon:size:)`.
        // The custom symbol at a 15 pt font lays out 1.65 wider than its 15 box (reference is now Catalyst build 61: the
        // "Alle" and "Zuletzt" chips measure 1.5 pt wider each, the word starts 1.5 pt later).
        kids.push(
            icons
                .node(asset, 15.0, true, ink.rest)
                .toned(ink)
                .frame(Some(16.65), None, Alignment::CENTER)
                .a11y_hidden(),
        );
    }
    let st = crate::forms::mac::style(crate::forms::mac::CHIP);
    // One line, always (`Chip.swift`): a long label makes the chip wider, never taller. The word keeps the width it measures
    // at, so a chip in a row never squeezes it to an ellipsis (reference is now Catalyst build 61: "Fehlgeschlagen 1" whole).
    let wide = cx
        .measure_text(
            label,
            &swiftly_text::TextStyle::from(st),
            Some(1),
            swiftly_layout::Proposal::NIL,
        )
        .w
        .ceil();
    kids.push(
        text(cx, label, st, white, Some(1), swiftly_text::Align::Start)
            .toned(ink)
            .frame(Some(wide), None, Alignment::LEADING),
    );
    Node::hstack(Align::Center, Some(6.0), kids)
        .padding(EdgeInsets::symmetric(12.0, 0.0))
        .frame(None, Some(home::mac::CHIP_HEIGHT), Alignment::CENTER)
        .background(
            crate::desk::glass_chip(home::mac::CHIP_HEIGHT / 2.0).overlay(
                Node::rect(fill.rest, home::mac::CHIP_HEIGHT / 2.0).toned(fill),
                Alignment::CENTER,
            ),
            Alignment::CENTER,
        )
        // The rim belongs to the glass; the chosen chip has none.
        .overlay(
            crate::desk::glass_rim(32.0).opacity(if selected { 0.0 } else { 1.0 }, toggle),
            Alignment::CENTER,
        )
        .a11y(
            swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Button, label)
                .with_selected(selected),
        )
        .key(key)
        .chosen(selected, toggle)
}

/// The word of a root page's title (Filme, Serien, Merkliste, Downloads), without the row around it.
pub(crate) fn title_word(cx: &Cx, title: &str) -> Node {
    // `SwiftlyHeaderTitle(.large)` is `TypeScale.titleTab` (33 bold, tracking -0.48 in `Tokens.generated.swift`); the 34 / -0.7 of
    // the touch scale read 2 to 2.5 pt wide (reference is now Catalyst build 61: "Filme" 69.5, "Merkliste" 123.5).
    text(
        cx,
        title,
        crate::forms::mac::style(crate::forms::mac::TITLE_TAB),
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )
    .fixed_size(true, false)
    // Catalyst build 61: the 34 pt title's ink stands 2 pt lower in its line than the Inter-tall Onest box puts it.
    .offset(0.0, 2.0, swiftly_ui::Motion::Instant)
}

/// The title row of a library page on the Mac (`LibraryView.swift:106-115`): the large title (26/700), as the menu "Filme
/// ⌄" when `menu` says whether its list is open (15/600 chevron, 6 away, quiet, up while open), and the count of titles
/// at the far edge (13/500 very quiet, 12 or more away, on the title's baseline).
pub fn title_row(
    cx: &Cx,
    icons: &Icons,
    m: &Metrics,
    title: &str,
    menu: Option<bool>,
    count: Option<i64>,
) -> Node {
    let word = title_word(cx, title);
    let title = match menu {
        Some(open) => {
            // `libraryTitle` (MainView.swift): the chevron is `Image(icon: "chevron.down", size: 15)` in `Theme.listTitle` (15
            // semibold) and the primary text colour, 4 (`Spacing.xs`) from the word (reference is now Catalyst build 61: the
            // chevron is white and bolder than the old quiet 13).
            let c = color(color::TEXT_PRIMARY);
            Node::hstack(
                Align::Center,
                Some(5.5),
                vec![
                    word,
                    // `HStack(alignment: .firstTextBaseline)`: the chevron hangs 8 lower than a centred one (measured: 3.5 pt window).
                    icons
                        .node(if open { "caret-up" } else { "caret-down" }, 15.0, true, c)
                        .padding(ins(16.6, 0.0, 0.0, 0.0)),
                ],
            )
            .key("lib.title")
            .on_tap(Action::from("lib.title"))
            .hover_grow()
        }
        None => word,
    };
    // `SwiftlyPageHeader` (`.tab`): `HStack(alignment: .center)`, the count centred on the title's line (reference is
    // now Catalyst build 61: the digit's ink 99.5 to 110, 7 pt above the title's baseline).
    // (measured on the pictures: the digit's ink 99.5 to 110 against 97 to 107 with the plain centre, so 2.5 lower.)
    let count = count.map(|n| count_text(cx, n, false));
    let count = count_place(count).offset(0.0, 2.5, swiftly_ui::Motion::Instant);
    let kids = vec![title, Node::spacer_min(dsk::SPACE_MD), count];
    Node::hstack(Align::Center, Some(0.0), kids).padding(ins(0.0, m.edge, 0.0, m.edge))
}

/// `CountMark`: the total, 13 pt medium, very quiet (tv: `Theme.small`, 24).
pub fn count_mark(cx: &Cx, count: i64, tv: bool) -> Node {
    count_place(Some(count_text(cx, count, tv)))
}

/// The place of a page's count (`CountMark`), there without a number as well: a new number fades in over the old one, the
/// first one fades in where it stands (`SwiftlyMotion.quick` on the count).
pub(crate) fn count_place(number: Option<(String, Node)>) -> Node {
    let number = number.map(|(word, node)| {
        crate::series_screen::in_turn(node, &format!("count:{word}"), swiftly_ui::feel::hover())
    });
    Node::vstack(Align::End, Some(0.0), number.into_iter().collect())
}

/// The number of [`count_mark`] with its word.
fn count_text(cx: &Cx, count: i64, tv: bool) -> (String, Node) {
    // Catalyst `SwiftlyChipCount`: `labelChip` (15 regular, tracking 0.12), tertiary, monospaced digits; the digit is 10.5 pt tall.
    let st = if tv {
        style(24.0, 400)
    } else {
        crate::forms::mac::style(crate::forms::mac::CHIP)
    };
    // `CountMark`: `.monospacedDigit()` (a "1" is as wide as the other digits).
    let word = swiftly_vm::count_text(count, swiftly_l10n::current_locale().language());
    let node = home::tabular_text(
        cx,
        &word,
        st,
        color::TEXT_TERTIARY,
        Some(1),
        swiftly_text::Align::End,
    );
    (word, node)
}

/// Fills the width only (`fill_frame` also takes all the height).
pub fn wide(n: Node, align: Alignment) -> Node {
    n.flex_frame(swiftly_layout::FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(align),
        ..swiftly_layout::FlexFrame::default()
    })
}

/// One row of a sheet.
pub struct SheetRow {
    /// The label.
    pub label: String,
    /// Marked with the check (the value in use).
    pub selected: bool,
}

/// `SheetModifier` + `SelectionSheet`: a dimmed page (black 55 %), a card from the bottom (corner 28, area colour,
/// hairline, a 36 x 5 handle), the title 17/600 and 60 pt rows (check 18, label 17, white and semibold when selected).
/// Rows report `<prefix><index>`; a tap on the scrim reports `sheet.close`. On desktop and tv the card is 600 wide and
/// centred.
/// Design name: SelectionSheet
pub fn sheet(
    cx: &Cx,
    icons: &Icons,
    m: &Metrics,
    title: &str,
    rows: &[SheetRow],
    prefix: &str,
    checks: bool,
) -> Node {
    sheet_with(cx, icons, m, title, rows, prefix, checks, &[])
}

/// [`sheet`] with section headers: `(row index, text)` puts a quiet caption in front of that row (the title menu's
/// "Bibliotheken").
#[allow(clippy::too_many_arguments)]
pub fn sheet_with(
    cx: &Cx,
    icons: &Icons,
    m: &Metrics,
    title: &str,
    rows: &[SheetRow],
    prefix: &str,
    checks: bool,
    headers: &[(usize, String)],
) -> Node {
    let mut list: Vec<Node> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let c = if r.selected {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_SECONDARY
            };
            let key = format!("{prefix}{i}");
            let mut n = Node::hstack(
                Align::Center,
                Some(14.0),
                vec![
                    if checks {
                        icons
                            .node(
                                "check",
                                17.0,
                                true,
                                if r.selected {
                                    color(color::TEXT_PRIMARY)
                                } else {
                                    rgba(color::TEXT_PRIMARY, 0.0)
                                },
                            )
                            .frame(Some(18.0), None, Alignment::CENTER)
                    } else {
                        Node::fixed(0.0, 0.0)
                    },
                    text(
                        cx,
                        &r.label,
                        style(17.0, if r.selected { 600 } else { 400 }),
                        c,
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                    Node::rest(),
                ],
            )
            .padding(EdgeInsets::symmetric(touch::EDGE_SPACING, 0.0))
            .frame(None, Some(60.0), Alignment::LEADING);
            n = wide(n, Alignment::LEADING)
                .key(key.as_str())
                .on_tap(Action::from(key.as_str()));
            if m.form == Form::Tv {
                n = n.focusable(focus_id(key.as_str()), Some(FocusLook::tile(12.0)));
            }
            n
        })
        .collect();
    for (at, caption) in headers.iter().rev() {
        let h = text(
            cx,
            caption,
            style(13.0, 600),
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(10.0, touch::EDGE_SPACING, 4.0, touch::EDGE_SPACING));
        list.insert((*at).min(list.len()), wide(h, Alignment::LEADING));
    }
    let handle = Node::rect(Color::new(1.0, 1.0, 1.0, 0.18), 2.5)
        .frame(Some(36.0), Some(5.0), Alignment::CENTER)
        .padding(ins(8.0, 0.0, 0.0, 0.0));
    let head = text(
        cx,
        title,
        style(17.0, 600),
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )
    .padding(ins(4.0, touch::EDGE_SPACING, 14.0, touch::EDGE_SPACING))
    .frame(None, None, Alignment::LEADING);
    let card_w = (m.form != Form::Touch).then_some(600.0);
    let card = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            wide(handle, Alignment::TOP),
            wide(head, Alignment::LEADING),
            Node::vstack(Align::Start, Some(0.0), list),
        ],
    )
    .padding(ins(0.0, 0.0, 24.0, 0.0));
    let card = wide(card, Alignment::TOP_LEADING)
        .frame(card_w, None, Alignment::TOP_LEADING)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 28.0).paint(Paint::Stroke {
                color: color(color::BORDER_HAIRLINE),
                width: 1.0,
                radius: 28.0,
            }),
            Alignment::CENTER,
        )
        .on_tap_silent(Action::from("sheet.nop"));
    let col = Node::vstack(Align::Center, Some(0.0), vec![Node::spacer(), card]);
    fill_frame(col, Alignment::BOTTOM)
        .background(
            Node::rect(Color::new(0.0, 0.0, 0.0, 0.55), 0.0),
            Alignment::CENTER,
        )
        .on_tap(Action::from("sheet.close"))
}

/// `SearchField`: a 56 high rounded field (corner 10, area colour) with a 17 pt magnifier, the text in 15 pt (the
/// placeholder very quiet), a caret while focused and the clear button (`xmark.circle.fill`, 44 x 44 target).
pub fn search_field(cx: &Cx, icons: &Icons, v: &swiftly_ui::field::FieldView, tv: bool) -> Node {
    // tv: `SearchLayout.fieldHeight` 72, 30 pt text (`Theme.body`) and symbol.
    let (icon, high) = if tv { (30.0, 72.0) } else { (17.0, 56.0) };
    let look = search_look(tv);
    let filled = !v.display.text.is_empty();
    let mut row = vec![icons.node("magnifying-glass", icon, true, color(color::TEXT_PRIMARY))];
    row.push(swiftly_ui::field::field_content(cx, v, &look).key("field.text"));
    row.push(Node::rest());
    if filled {
        row.push(
            icons
                .node("x-circle.fill", 17.0, false, color(color::TEXT_TERTIARY))
                .frame(Some(44.0), Some(44.0), Alignment::CENTER)
                .padding(ins(0.0, 0.0, 0.0, -13.0))
                .key("field.clear")
                .on_tap(Action::from("field.clear"))
                .hover_grow(),
        );
    }
    Node::hstack(Align::Center, Some(10.0), row)
        .padding(EdgeInsets::symmetric(14.0, 0.0))
        .frame(None, Some(high), Alignment::LEADING)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 10.0),
            Alignment::CENTER,
        )
        .key("field")
        .on_tap(Action::from("field.focus"))
        .text_box()
}

/// The Mac's live search field (`SwiftlySearchField(.floating)`, `Field.swift:236-273`): a glass capsule 48 high, 16 either
/// side (4 at the end while there is text to clear), the 17 pt magnifier and the 17/400 text 8 apart, the clear glyph in a
/// 44 x 44 field. The caller sets the width and the place.
pub fn search_field_mac(cx: &Cx, icons: &Icons, v: &swiftly_ui::field::FieldView) -> Node {
    let look = search_look_mac();
    let filled = !v.display.text.is_empty();
    let mut row = vec![
        icons
            .node(
                "magnifying-glass",
                17.0,
                true,
                color(swiftly_ui::components::ON_GLASS),
            )
            .frame(Some(20.0), None, Alignment::CENTER),
        swiftly_ui::field::field_content(cx, v, &look).layout_priority(1.0),
        Node::spacer(),
    ];
    if filled {
        row.push(
            icons
                .node(
                    "x-circle.fill",
                    17.0,
                    false,
                    color(swiftly_ui::components::ON_GLASS),
                )
                .frame(Some(44.0), Some(44.0), Alignment::CENTER)
                .cursor(swiftly_ui::Cursor::Arrow)
                .key("field.clear")
                .on_tap(Action::from("field.clear"))
                .hover_grow(),
        );
    }
    let high = crate::desk::TOP_FIELD_H;
    Node::hstack(Align::Center, Some(8.0), row)
        .padding(ins(0.0, 16.0, 0.0, if filled { 4.0 } else { 16.0 }))
        .frame(None, Some(high), Alignment::LEADING)
        .background(crate::desk::glass_chip(high / 2.0), Alignment::CENTER)
        .overlay(crate::desk::glass_rim(high), Alignment::CENTER)
        .overlay(
            crate::forms::focus_line(high / 2.0, v.focused),
            Alignment::CENTER,
        )
        .key("field")
        .on_tap(Action::from("field.focus"))
        .text_box()
}

/// Type and colours of the Mac search field (`labelField`: 17 regular, +0.02): on its glass the typed word is pure white, the
/// prompt one step down (`Field.swift:236-246`).
pub fn search_look_mac() -> swiftly_ui::field::FieldLook {
    swiftly_ui::field::FieldLook {
        style: swiftly_text::TextStyle::from(crate::forms::mac::style(crate::forms::mac::FIELD)),
        text: color(swiftly_ui::components::ON_GLASS),
        placeholder: color(color::TEXT_SECONDARY),
        caret_height: Some(21.0),
        ..search_look(false)
    }
}

/// Type and colours of the search field's text (also what the candidate window's anchor is measured with).
pub fn search_look(tv: bool) -> swiftly_ui::field::FieldLook {
    swiftly_ui::field::FieldLook {
        style: swiftly_text::TextStyle::from(style(if tv { 30.0 } else { 15.0 }, 400)),
        text: color(color::TEXT_PRIMARY),
        placeholder: color(color::TEXT_TERTIARY),
        caret: color(crate::look_glow::accent()),
        selection: color(crate::look_glow::accent()).with_alpha(0.30),
        caret_height: Some(if tv { 36.0 } else { 20.0 }),
    }
}

/// The chrome around a body: the touch header (`title`) and tab bar, the desktop sidebar and top strip, the tv top bar.
#[allow(clippy::too_many_arguments)]
pub fn page(
    cx: &Cx,
    env: &Env,
    icons: &Icons,
    hub: &crate::hub::HubSlot,
    bar: Bar,
    title: &str,
    body: Node,
    overlay: Option<Node>,
) -> Node {
    let m = metrics(env);
    let page = match m.form {
        Form::Touch => fill_frame(body, Alignment::TOP_LEADING)
            .overlay(home::header(cx, env, &bar, title), Alignment::TOP)
            .overlay(home::tab_bar(cx, env, &bar, icons), Alignment::BOTTOM),
        Form::Desktop => {
            // The library owns its measured pinned rows and veil; Search has just the field.
            let body = fill_frame(body, Alignment::TOP_LEADING);
            let body = if bar.tab == 3 {
                body.overlay(home::root_veil(bar.header > 0, 0.0), Alignment::TOP)
            } else {
                body
            };
            let side = crate::look_glow::behind(
                body,
                bar.glow,
                env.size.w - (dsk::SIZE_SIDEBAR_WIDTH - bar.side.fold),
            );
            Node::hstack(
                Align::Start,
                Some(0.0),
                vec![home::sidebar(cx, &bar, icons, hub, env.size.h), side],
            )
        }
        Form::Tv => fill_frame(body, Alignment::TOP_LEADING)
            .overlay(home::header_bar(cx, &bar, "P"), Alignment::TOP),
    };
    let page = fill_frame(page, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    );
    crate::desk::over(page, overlay, Alignment::BOTTOM)
}

/// The page title on desktop and tv (the touch header carries its own): `Theme.titleLarge`.
/// Design name: PageTitle
pub fn heading(cx: &Cx, m: &Metrics, title: &str) -> Node {
    text(
        cx,
        title,
        touch::text::TITLE_LARGE,
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )
    .padding(ins(0.0, m.edge, 0.0, m.edge))
}

/// Size of the body width the grid may use.
pub fn body_width(env: &Env, m: &Metrics) -> Size {
    Size::new(env.size.w - m.side, env.size.h)
}

#[cfg(test)]
mod mosaic_tests {
    use super::*;
    use swiftly_images::fixture::FixtureImages;
    use swiftly_images::{Device, ImageLoader};

    #[test]
    fn the_mosaic_is_one_rounded_card_with_square_cells() {
        let cx = Cx::new();
        let hub = crate::hub::ImageHub::new(
            Box::new(ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac)),
            &cx,
            1.0,
            Device::Mac,
        );
        let images: Vec<swiftly_vm::ImageRef> = Vec::new();
        let n = mosaic_node(&hub, &images, 120.0, 180.0, 12.0);
        assert!(
            n.clip && n.clip_radius == 12.0,
            "the card clips its cells with the tile corner"
        );
    }
}

#[cfg(test)]
mod no_demo_art_tests {
    use super::*;
    use crate::hub::HubSlotExt;
    use swiftly_images::fixture::FixtureImages;
    use swiftly_images::{Device, ImageLoader};
    use swiftly_ui::Idiom;

    fn uvs(n: &Node, out: &mut Vec<[f32; 4]>) {
        for p in &n.paint {
            if let Paint::Image { image, .. } = p {
                out.push(image.uv);
            }
        }
        for c in &n.children {
            uvs(c, out);
        }
    }

    fn bare(kind: &str) -> Tile {
        Tile {
            id: "t1".into(),
            row_key: "t1".into(),
            title: "Ohne Bild".into(),
            subtitle: None,
            progress: None,
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: swiftly_vm::TileFacts {
                kind: Some(kind.into()),
                ..Default::default()
            },
        }
    }

    /// `Theme.columns(usableNow:wide:)` (`Style.swift:545-553`): where only two tiles of 160 fit, three of at least 140 stand.
    #[test]
    fn a_narrow_window_shows_three_posters_before_two_huge_ones() {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            2.0,
            Idiom::Desktop,
        );
        let m = metrics(&env);
        let columns = |usable: f32| grid(&m, usable + m.side + 2.0 * m.edge).columns;
        assert_eq!(columns(3.0 * 160.0 + 2.0 * m.gap), 3);
        assert_eq!(columns(3.0 * 140.0 + 2.0 * m.gap), 3);
        assert_eq!(columns(3.0 * 140.0 + 2.0 * m.gap - 3.0), 2);
        assert_eq!(columns(4.0 * 160.0 + 3.0 * m.gap), 4);
    }

    /// A title without a picture is the tile ground and its kind's symbol over the real hub: never one of the generated
    /// demo posters (`Theme.area` + `tileCharacter`).
    #[test]
    fn a_grid_tile_without_a_picture_never_draws_demo_art() {
        let cx = Cx::new();
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            2.0,
            Idiom::Desktop,
        );
        let m = metrics(&env);
        let g = grid(&m, 1000.0);
        let icons = Icons::new(&cx, env.scale);
        let art = Art::new(&cx);
        let demo: Vec<[f32; 4]> = art.posters.iter().map(|p| p.uv).collect();
        assert!(!demo.is_empty());
        let hub = crate::hub::ImageHub::new(
            Box::new(ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac)),
            &cx,
            2.0,
            Device::Mac,
        );
        art.hub.attach(hub);
        for kind in ["Movie", "Series"] {
            let n = grid_tile(&cx, &icons, &m, &art, &bare(kind), &g, "k");
            let mut found = Vec::new();
            uvs(&n, &mut found);
            assert!(
                found.iter().all(|u| !demo.contains(u)),
                "{kind}: a generated poster is drawn"
            );
        }
    }
}
