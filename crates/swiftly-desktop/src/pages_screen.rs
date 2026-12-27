//! The pages the Mac has besides film and series: Person with filmography, Playlist, Genre, Collection and the Seerr search
//! block and detail page (`PersonView`, `PlaylistPage`, `GenreView`, `MacCollection`, `SeerrTileAndPage`; spec
//! the Mac detail, series and people pages). Drawn from `PersonVm`, `PlaylistVm`
//! and `SeerrVm` parts for the desktop form; one screen type with one `Kind` per page, pushed over a transparent root like
//! the Detail screen.

use crate::detail_screen::{
    Art, Kit, Pushed, UiState, capped, fill_frame, ins, look, menu_key, rgba, title_ground, txt,
    txt_center, weight, wide,
};
use crate::home_data::Scenario;
use crate::letter_strip::{self, Strip, StripPart};
use std::rc::Rc;

pub(crate) mod seerr_views;
use std::sync::Arc;
use swiftly_design::tokens_generated::color;
use swiftly_l10n::Locale;
use swiftly_layout::{Align, Alignment, Axis, Point, Rect, Size};
use swiftly_library::library_state::PAGES_SIZE;
use swiftly_library::list_rules::ListRules;
use swiftly_library::{LibraryFilter, ShelfSource};
use swiftly_model::{Item, Person};
use swiftly_render::{Color, DrawList, RgbaImage};
use swiftly_seerr::models::{SeerrDetail, SeerrHit, SeerrPerson, SeerrSeason, SeerrState};
use swiftly_text::{LineHeight, TextStyle};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::interact::PressStyle;
use swiftly_ui::popover::{self, Anchor, MenuEntry, MenuItem};
use swiftly_ui::{Action, Cx, Env, Node, Paint};
use swiftly_vm::{
    DiscoverPart, LibraryIntent, LibrarySpec, LibraryStatus, LibraryVm, PERSON_PAGE_SIZE,
    PersonDetail, PersonPart, PersonVm, PlaylistPart, PlaylistVm, SeerrEffect, SeerrIntent,
    SeerrPart, SeerrTile, SeerrTileCard, SeerrVm, Tile, TileFacts,
};

/// Which page a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A person and their titles on the server.
    Person,
    /// A playlist.
    Playlist,
    /// A genre: its titles, no filter or sort row.
    Genre,
    /// A collection: title, filter and sort pills, grid.
    Collection,
    /// The "Über Seerr anfragen" block of the search.
    SeerrSearch,
    /// A Seerr title with its request flow.
    SeerrDetail,
    /// A Seerr title of the core's screens: page, season status rows and the request sheet.
    SeerrTitle,
    /// "Meine Anfragen": the account's requests with their state.
    Requests,
    /// "Verwaltung": the administrator's queue and the problems with their thread.
    SeerrAdmin,
}

/// An external provider profile already checked by the exact source-scoped guest endpoint.
#[derive(Debug,Clone,PartialEq,Eq)]
pub(crate) struct GuestProfilePageData {
    pub profile: swiftly_playback::xray::GuestProfile,
    pub origin: Option<String>,
    pub clicked_role: Option<String>,
}

/// The pictures and tiles of a live person page (the demo page draws placeholders from the ids instead).
#[derive(Clone, PartialEq, Default)]
pub struct PersonArt {
    /// The portrait: the cast tile's picture at first, the sharp one when the person has loaded.
    pub portrait: Option<swiftly_vm::ImageRef>,
    /// The banner picture of the first title with a landscape picture.
    pub banner: Option<swiftly_vm::ImageRef>,
    /// The filmography as tiles with their pictures.
    pub tiles: Vec<Tile>,
    /// Seerr's titles of the person that the own server does not have (`seerrCards`).
    pub requests: Vec<SeerrTileCard>,
    guest_profile: Option<GuestProfilePageData>,
    guest_portrait: Option<swiftly_ui::ImageId>,
}

/// A tap on a cast tile: what the person page opens with (the Mac's `PersonRoute`).
#[derive(Clone, Debug, PartialEq)]
pub struct PersonTap {
    /// Person id.
    pub id: String,
    /// Name.
    pub name: String,
    /// The role in the title the tap came from.
    pub role: Option<String>,
    /// The cast tile's picture.
    pub image: Option<swiftly_vm::ImageRef>,
    /// The title the tap came from (shown above the role).
    pub origin: Option<String>,
    /// The TMDB person id of a cast tile on a Seerr title page: the person then has no library entry (`id` is empty).
    pub tmdb: Option<i64>,
}

/// Whether the page has to load again for a change of the lists. One that comes while a load is on its way waits for that
/// load to end: the answer may have been read before the change.
fn reload_due(changes: u64, seen: &mut u64, loading: bool) -> bool {
    if loading || changes == *seen {
        return false;
    }
    *seen = changes;
    true
}

/// The running load of a live person page.
struct PersonLive {
    rx: Option<crate::login_screen::Pending<crate::live_person::Loaded>>,
    /// The next page of the filmography: its start index and the load.
    more: Option<(i64, crate::login_screen::Pending<crate::live_person::Page>)>,
    client: crate::live::Client,
    id: String,
    verified_name: Option<String>,
    locale: Locale,
    /// What a retry loads again (the Mac's `DisturbHint(retry: load)`).
    core: std::sync::Arc<crate::live::Core>,
    account: swiftly_vm::AccountRef,
}

impl PersonLive {
    /// Loads the page again, as far as it is shown.
    fn ask(
        &self,
        vm: Option<&PersonVm>,
    ) -> Option<crate::login_screen::Pending<crate::live_person::Loaded>> {
        let size = vm.map_or(PERSON_PAGE_SIZE, PersonVm::load_size);
        self.ask_size(size)
    }

    fn ask_size(&self, size: i64) -> Option<crate::login_screen::Pending<crate::live_person::Loaded>> {
        if let Some(name) = self.verified_name.as_deref() {
            crate::live_person::start_native(&self.core, &self.account, &self.id, Some(name), size)
        } else {
            crate::live_person::start(&self.core, &self.account, &self.id, size)
        }
    }
}

/// The load of a live playlist page: its entries (`None`: the server did not answer).
struct PlaylistLive {
    core: std::sync::Arc<crate::live::Core>,
    account: swiftly_vm::AccountRef,
    id: String,
    client: crate::live::Client,
    locale: Locale,
    rx: Option<crate::login_screen::Pending<Option<Vec<Item>>>>,
    /// The list changes already reloaded for.
    seen: u64,
}

impl PlaylistLive {
    fn load(&mut self) {
        let (tx, rx) = crate::login_screen::Pending::channel();
        let client = self.core.client_for(&self.account).ok();
        let id = self.id.clone();
        self.core.spawn(async move {
            let entries = match client {
                Some(c) => swiftly_library::client_ext::playlist_entries_video(&c, &id, false)
                    .await
                    .ok(),
                None => None,
            };
            let _ = tx.send(entries);
        });
        self.rx = Some(rx);
    }
}

/// A page of a genre with the server's total (`None`: the server did not answer).
type GenreAnswer = Option<(Vec<Item>, i64)>;

/// The titles of a live genre page: page after page, newest first, with the server's total (`GenreView.swift`).
struct GenrePages {
    core: std::sync::Arc<crate::live::Core>,
    account: swiftly_vm::AccountRef,
    name: String,
    client: crate::live::Client,
    locale: Locale,
    items: Vec<Item>,
    total: usize,
    /// How many server entries are fetched. Not `items.len()`: a work in two libraries is one tile, the server counts two.
    retrieved: usize,
    /// The running request, and whether it is a further page.
    rx: Option<crate::login_screen::Pending<GenreAnswer>>,
    more: bool,
    /// A further page failed: the next try waits until the last row has left the window's reach.
    waits: bool,
    /// The list changes already reloaded for.
    seen: u64,
}

impl GenrePages {
    fn ask(&mut self, start: usize, count: usize) {
        let (tx, rx) = crate::login_screen::Pending::channel();
        let client = self.core.client_for(&self.account).ok();
        let name = self.name.clone();
        let (start, count) = (start as i64, count as i64);
        self.core.spawn(async move {
            let page = match client {
                Some(c) => {
                    swiftly_library::client_ext::title_genre_page(&c, &name, count, start).await
                }
                None => None,
            };
            let _ = tx.send(page);
        });
        self.rx = Some(rx);
        self.more = start > 0;
    }

    /// Asks for everything shown again, from the first title on.
    fn reload(&mut self) {
        self.ask(0, self.retrieved.clamp(PAGES_SIZE, 300));
    }
}

/// What the two pills of a collection page say (`SelectionButton` with the chosen value).
#[derive(Clone, PartialEq)]
struct Pills {
    filter: String,
    sort: String,
}

/// The empty state of a grid page: heading, text, and the way out as (label, action).
type EmptyNote = (String, String, Option<(String, String)>);

/// The filters a collection page offers: for shows the same three as on the iPhone, else all four; "Merkliste" only while the
/// watchlist is switched on (`CollectionView.filter`).
pub fn collection_filters(art: Option<&str>) -> Vec<(LibraryFilter, &'static str)> {
    let offered = crate::library_screen::offered_filters(
        art == Some("tvshows"),
        crate::library_screen::watchlist_on(),
    );
    crate::library_screen::FILTERS
        .iter()
        .copied()
        .filter(|(f, _)| offered.contains(f))
        .map(|(f, l)| (f, swiftly_l10n::tr(l)))
        .collect()
}

/// The shelf behind a live collection page: the library view model with a collection as its source
/// (`LibraryView(collection:)` with its own `LibraryModel`, never remembered).
struct Shelf {
    vm: LibraryVm<crate::net::AppTransport>,
    art: Option<String>,
    end: crate::library_screen::ListEnd,
    /// The grid version the page shows.
    shown: u64,
}

/// The parts of a collection as Seerr lists them, without those on the own server (`loadSeerrCards`).
struct PartsOut {
    desk: crate::seerr_desk::Desk,
    came: Arc<std::sync::Mutex<Vec<SeerrTileCard>>>,
}

impl PartsOut {
    /// Asks for the titles of the person `tmdb` that the own server does not have (`personCards`). `None` without Seerr.
    fn credits(core: &Arc<crate::live::Core>, tmdb: i64) -> Option<PartsOut> {
        let desk = crate::seerr_desk::Desk::stored(core)?;
        let came = Arc::<std::sync::Mutex<Vec<SeerrTileCard>>>::default();
        let out = Arc::clone(&came);
        let (hub, lists) = (Arc::clone(desk.hub()), Arc::clone(desk.lists()));
        desk.run(async move {
            if !hub.available() {
                let _ = hub.refresh().await;
            }
            let cards = lists.person_credits(tmdb).await;
            *out.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = cards;
        });
        Some(PartsOut { desk, came })
    }

    /// Asks for them: the TMDB id stands on the server's own entry of the collection. `None` without Seerr.
    fn ask(w: &crate::live::Wiring, id: &str) -> Option<PartsOut> {
        let desk = crate::seerr_desk::Desk::stored(&w.core)?;
        let client = w.core.client_for(&w.account).ok()?;
        let came = Arc::<std::sync::Mutex<Vec<SeerrTileCard>>>::default();
        let (out, id) = (Arc::clone(&came), id.to_owned());
        let (hub, lists) = (Arc::clone(desk.hub()), Arc::clone(desk.lists()));
        desk.run(async move {
            let Some(tmdb) = client.item(&id).await.ok().and_then(|i| tmdb_of(&i)) else {
                return;
            };
            if !hub.available() {
                let _ = hub.refresh().await;
            }
            let cards = lists.collection_parts(tmdb).await;
            *out.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = cards;
        });
        Some(PartsOut { desk, came })
    }
}

/// The TMDB id of an entry of the server.
fn tmdb_of(i: &Item) -> Option<i64> {
    i.provider_ids.as_ref()?.get("Tmdb")?.parse().ok()
}

#[derive(Clone, PartialEq)]
enum Body {
    Person(PersonPart, Box<PersonArt>),
    /// The playlist and its entries as tiles with their pictures.
    Playlist(PlaylistPart, Vec<Tile>),
    Grid {
        name: String,
        tiles: Vec<Tile>,
        /// Parts of a collection the server does not have, from Seerr: tiles after the own ones.
        parts: Vec<SeerrTileCard>,
        loading: bool,
        failed: bool,
        /// The number of titles, once it is known.
        count: Option<usize>,
        pills: Option<Pills>,
        empty: Option<EmptyNote>,
    },
    Discover(DiscoverPart),
    Seerr(Box<SeerrPart>),
    /// The Seerr title page.
    Title(Box<seerr_views::TitlePart>),
    /// "Meine Anfragen" and the management page's tab row over it (empty for a single section).
    Requests(
        Box<swiftly_vm::SeerrRequestsInfo>,
        String,
        Vec<seerr_views::HubTab>,
        Box<(seerr_views::AdminPane, seerr_views::CardState)>,
        // Seerr's discover rails over the list, as the root of the sidebar's "Anfragen".
        // and the rail titles the own library has (they draw and open as library tiles).
        Option<seerr_views::RequestRoot>,
    ),
    Admin(Box<seerr_views::AdminBody>),
}

#[derive(Clone, PartialEq)]
struct Data {
    body: Body,
    /// The letter strip of a collection in the order "By name".
    strip: Option<StripPart>,
    /// Seerr's address for the "does not answer" text of the Seerr title page.
    address: String,
    /// The page stands in a column of another screen (the profile place's "Verwaltung"): no top bar, no ground, the
    /// column's own paddings (`forms::building_place`).
    embedded: bool,
}

/// A tile of a model item (title, year); the picture comes from the hub or the demo art.
fn tile_of(i: &Item) -> Tile {
    Tile {
        id: i.id.clone(),
        row_key: i.id.clone(),
        title: i.name.clone(),
        subtitle: i.production_year.map(|y| y.to_string()),
        progress: None,
        image: None,
        badges: Vec::new(),
        remaining: None,
        facts: TileFacts {
            kind: i.type_.clone(),
            name: i.name.clone(),
            year: i.production_year.map(|y| y as i32),
            ..TileFacts::default()
        },
    }
}

fn header(k: &Kit, title: &str, right: Option<Node>) -> Node {
    let t = txt(
        k.cx,
        title,
        weight(k.lk.rail, 30.0, 700),
        color::TEXT_PRIMARY,
        Some(1),
    );
    let mut row = vec![t];
    if let Some(r) = right {
        row.push(Node::rest());
        row.push(r);
    }
    Node::hstack(Align::Center, Some(12.0), row).padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge))
}

/// The head of a page that is opened over another one: the title stacks below the pinned 44-point Back row, as the Mac's
/// `SubpageHeader` does (`stacked`). Beside it nothing of the row is free, a title that started higher lay under the disc.
/// On the desktop the number of titles is in the Back row ([`back_row_count`]), elsewhere at the end of the title's line.
pub(crate) fn pushed_header(k: &Kit, title: &str, count: Option<usize>) -> Node {
    if k.lk.form != crate::home::Form::Desktop {
        return header(k, title, count.map(|n| count_mark(k, n))).padding(ins(58.0, 0.0, 0.0, 0.0));
    }
    let width = (k.env.size.w - 2.0 * k.lk.edge).max(0.0);
    let line_height = 32.0;
    // `SwiftlyHeaderTitle(.subpage)`: 28 bold, tracking -0.4, on the line of 32.
    let style = TextStyle::from(crate::forms::mac::style(crate::forms::mac::TITLE_SUBPAGE))
        .onest()
        .with_line_height(LineHeight::Points(line_height));
    // Text paints to its own bounds. Give the paint the whole row so single-line
    // truncation uses the available width instead of the intrinsic text width.
    Node::fixed(width, line_height)
        .paint(Paint::Text {
            text: title.to_owned(),
            style,
            color: color(color::TEXT_PRIMARY),
            lines: Some(1),
            align: swiftly_text::Align::Start,
        })
        .a11y_label(swiftly_ui::a11y::Role::Heading, title)
        .padding(ins(
            crate::desk::TOP_CENTER + 22.0,
            k.lk.edge,
            0.0,
            k.lk.edge,
        ))
}

/// The number of titles (`CountMark`).
fn count_mark(k: &Kit, n: usize) -> Node {
    let n = i64::try_from(n).unwrap_or(i64::MAX);
    let word = swiftly_vm::count_text(n, swiftly_l10n::current_locale().language());
    let number = txt(
        k.cx,
        &word,
        weight(k.lk.small, 13.0, 500),
        color::TEXT_TERTIARY,
        Some(1),
    )
    .a11y_label(
        swiftly_ui::a11y::Role::Text,
        swiftly_l10n::plural("%lld Titel", n, &[]),
    );
    crate::browse::count_place(Some((word, number)))
}

/// The number of titles at the end of the pinned Back row (`SubpageHeader`'s `right`), on the arrow's line.
fn back_row_count(k: &Kit, n: usize) -> Node {
    count_mark(k, n)
        .frame(None, Some(2.0 * crate::desk::TOP_CENTER), Alignment::CENTER)
        .padding(ins(0.0, 0.0, 0.0, k.lk.edge))
}

/// From the title of an opened page down to its first row, on the desktop: under the header 18 + 12, over the grid 8
/// (`SubpageHeader.bottom`, `BlurHeader`, the grid's own top).
pub(crate) const TITLE_TO_GRID: f32 = 38.0;
/// The same for the row of chips under a title (`ValueRail`), and from the chips to the grid (12 + 8).
const TITLE_TO_CHIPS: f32 = 12.0;
const CHIPS_TO_GRID: f32 = 20.0;

/// The grid of a page opened over the library: the library page's columns and tiles (`Theme.columns`, `SwiftlyTile`) over
/// the whole window.
pub(crate) fn page_grid(k: &Kit) -> (crate::browse::Metrics, crate::browse::Grid) {
    let m = crate::browse::Metrics {
        side: 0.0,
        ..crate::browse::metrics(k.env)
    };
    (m, crate::browse::grid(&m, k.env.size.w))
}

/// The poster grid.
fn grid(k: &Kit, tiles: &[Tile], prefix: &str) -> Node {
    grid_with_parts(k, tiles, &[], prefix)
}

/// [`grid`] with the Seerr tiles of a collection after the own ones, in the same columns (keys `part:{i}`).
fn grid_with_parts(k: &Kit, tiles: &[Tile], parts: &[SeerrTileCard], prefix: &str) -> Node {
    let (m, g) = page_grid(k);
    let row = Size::new(
        g.columns as f32 * g.w + (g.columns - 1) as f32 * g.gap,
        g.h + 8.0 + crate::browse::text_height(k.cx, &m),
    );
    let own = tiles.len();
    let part = seerr_views::card_builder(k, parts, "part", &seerr_views::Own::new(), g.w);
    let (cx, icons, art) = (k.cx.clone(), k.icons.clone(), k.art.for_grid());
    let (tiles, prefix) = (Arc::new(tiles.to_vec()), prefix.to_owned());
    crate::browse::lazy_rows(
        k.lk.form != crate::home::Form::Tv,
        own + parts.len(),
        g.columns,
        g.gap,
        m.row_gap,
        row,
        move |i| {
            if i >= own {
                return part(i - own);
            }
            let key = format!("{prefix}:{i}");
            crate::browse::grid_tile(&cx, &icons, &m, &art, &tiles[i], &g, &key)
        },
    )
    .padding(ins(0.0, m.edge, 0.0, 0.0))
}

/// `GridPlaceholder(columns:)`: three rows in the grid's columns (tv: two).
fn placeholders(k: &Kit) -> Node {
    let (m, g) = page_grid(k);
    let rows = if k.lk.form == crate::home::Form::Tv {
        2
    } else {
        3
    };
    crate::browse::grid_placeholder(&m, &g, rows).padding(ins(0.0, m.edge, 0.0, 0.0))
}

/// What a grid page says instead of titles (`SwiftlyStatusPage`): the server did not answer, or there is nothing.
enum GridNote<'a> {
    /// `SwiftlyStatusPage.serverDived`.
    Offline,
    /// Symbol, heading, text and the quiet action (label, key).
    Empty(&'a str, &'a str, &'a str, Option<(&'a str, &'a str)>),
}

/// The note of the page over the whole window, as on the library's pages; `None` while there are titles or a load.
fn grid_note<'a>(body: &'a Body) -> Option<GridNote<'a>> {
    match body {
        Body::Playlist(p, _) if p.loading => None,
        Body::Playlist(p, _) if p.disrupted => Some(GridNote::Offline),
        Body::Playlist(p, _) => p
            .empty
            .as_ref()
            .map(|e| GridNote::Empty("tray", &e.headline, &e.text, Some((&e.button, "refresh")))),
        Body::Grid { loading: true, .. } => None,
        Body::Grid { failed: true, .. } => Some(GridNote::Offline),
        Body::Grid { tiles, empty, .. } if tiles.is_empty() => Some(match empty {
            Some((title, text, action)) => {
                let action = action.as_ref().map(|(l, a)| (l.as_str(), a.as_str()));
                let narrowed = action.is_some_and(|(_, a)| a == "reset-filter");
                GridNote::Empty(
                    if narrowed { "funnel" } else { "tray" },
                    title,
                    text,
                    action,
                )
            }
            None => GridNote::Empty(
                "tag",
                swiftly_l10n::tr("Nichts in diesem Genre"),
                swiftly_l10n::tr(
                    "In diesem Genre gibt es auf deinem Server gerade keine Filme und Serien.",
                ),
                None,
            ),
        }),
        _ => None,
    }
}

/// [`grid_note`] drawn with the library's status page.
fn grid_status(k: &Kit, note: &GridNote) -> Node {
    let page = match note {
        GridNote::Offline => {
            let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
                "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
            ));
            crate::home::status_page_mac_switch(
                k.cx,
                k.icons,
                "wifi-slash",
                &title,
                &text,
                swiftly_l10n::tr("Erneut versuchen"),
                true,
                "retry",
            )
        }
        GridNote::Empty(symbol, title, text, action) => {
            let (label, key) = action.unwrap_or(("", "refresh"));
            crate::home::status_page_mac(
                k.cx, k.icons, symbol, title, text, label, true, false, key,
            )
        }
    };
    crate::library_screen::centred_status(page, 0.0)
}

/// `EmptyState`: disc 78, symbol, title, text (max 262), the quiet accent action.
pub(crate) fn empty_state(
    k: &Kit,
    icon: &str,
    title: &str,
    text: &str,
    action: Option<(&str, &str)>,
) -> Node {
    let disc = k
        .icons
        .node(icon, 44.0, true, color(color::TEXT_SECONDARY))
        .frame(Some(78.0), Some(78.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 39.0),
            Alignment::CENTER,
        );
    let mut kids = vec![
        disc,
        txt_center(
            k.cx,
            title,
            weight(k.lk.rail, 17.0, 600),
            color::TEXT_PRIMARY,
            2,
        ),
        txt_center(
            k.cx,
            text,
            weight(k.lk.body, 15.0, 400),
            color::TEXT_SECONDARY,
            3,
        )
        .frame(Some(262.0), None, Alignment::CENTER),
    ];
    if let Some((label, a)) = action {
        kids.push(
            txt_center(
                k.cx,
                label,
                weight(k.lk.body, 15.0, 500),
                crate::look_glow::accent(),
                1,
            )
            .frame(None, Some(44.0), Alignment::CENTER)
            .key(a)
            .on_tap(Action::from(a)),
        );
    }
    wide(
        Node::vstack(Align::Center, Some(10.0), kids),
        Alignment::CENTER,
    )
    .padding(ins(80.0, 0.0, 0.0, 0.0))
}

fn primary(k: &Kit, label: &str, icon: Option<&str>, w: f32, key: &str, on: bool) -> Node {
    let (fg, bg) = if on {
        (color::SURFACE_BASE, color::TEXT_PRIMARY)
    } else {
        (color::TEXT_TERTIARY, color::SURFACE_CONTROL)
    };
    let mut kids = Vec::new();
    if let Some(i) = icon {
        kids.push(k.icons.node(i, 17.0, true, color(fg)));
    }
    kids.push(txt(k.cx, label, weight(k.lk.body, 17.0, 600), fg, Some(1)));
    let n = Node::hstack(Align::Center, Some(9.0), kids)
        .frame(Some(w), Some(48.0), Alignment::CENTER)
        .background(Node::rect(color(bg), 10.0), Alignment::CENTER)
        .key(key);
    if on {
        n.on_tap(Action::from(key))
            .hover_surface(rgba(color::SURFACE_BASE, 0.12), 10.0)
            .press_style(PressStyle::Button)
    } else {
        n
    }
}

/// The page backdrop: a picture right aligned, run out to the ground at the left and the foot (`Backdrop`).
fn backdrop(
    k: &Kit,
    image: Option<&swiftly_vm::ImageRef>,
    id: &str,
    w: f32,
    h: f32,
    bw: f32,
) -> Node {
    let img = k.art.node_for(image, true, id, bw, h, 0.0);
    let n = (h / 6.0).ceil() as usize;
    let bands: Vec<Node> = (0..n)
        .map(|i| {
            let ym = (i as f32 + 0.5) * 6.0;
            let v = crate::detail_screen::curve_at(&crate::detail_screen::BACKDROP_V, ym / h);
            let stops = crate::detail_screen::BACKDROP_H
                .iter()
                .map(|&(x, a)| (x, rgba(color::SURFACE_BASE, 1.0 - a * v)))
                .collect();
            Node::rect(Color::CLEAR, 0.0)
                .paint(Paint::Stops {
                    stops,
                    vertical: false,
                    radius: 0.0,
                })
                .frame(Some(bw), Some(6.0), Alignment::CENTER)
        })
        .collect();
    let covered = img.overlay(
        Node::vstack(Align::Start, Some(0.0), bands),
        Alignment::TOP_LEADING,
    );
    Node::hstack(Align::Start, Some(0.0), vec![Node::spacer(), covered]).frame(
        Some(w),
        Some(h),
        Alignment::TOP_LEADING,
    )
}

/// `Theme.heroHeightWide`: the photo at the top of the person page.
const PERSON_PHOTO_HEIGHT: f32 = 420.0;
/// `HeroRunOut`: height and coverage of the run-out from the photo into the page's ground.
const PERSON_RUN_OUT: f32 = 240.0;
const PERSON_RUN_OUT_STOPS: [(f32, f32); 5] = [
    (0.0, 0.0),
    (0.32, 0.28),
    (0.56, 0.58),
    (0.78, 0.85),
    (1.0, 1.0),
];
/// `Theme.railsSpacing` (`Spacing.railGap`): above every row of the page.
const PERSON_RAIL_GAP: f32 = 36.0;
/// `Theme.tileWidth` x `Theme.tileHeight`: the own titles, smaller than the 172 of the Seerr row.
const PERSON_TILE: Size = Size { w: 116.0, h: 174.0 };

/// `HeroImage`: the photo fills the page's width from its top edge down and goes at half the content's speed while the
/// page scrolls (`drift`). The banner of the titles is only the fallback without a portrait.
fn person_photo(k: &Kit, art: &PersonArt, name: &str, w: f32, drift: f32) -> Node {
    let h = PERSON_PHOTO_HEIGHT;
    let ground =
        Node::rect(color(color::SURFACE_CONTROL), 0.0).frame(Some(w), Some(h), Alignment::CENTER);
    // Height by width of the picture and the largest cut worth keeping, in device pixels.
    let (image, ratio, cut) = match (&art.portrait, &art.banner) {
        (Some(p), _) => (Some(p), 1.5_f32, (600.0_f32, 900.0_f32)),
        (None, Some(b)) => (Some(b), 9.0 / 16.0, (1920.0, 1080.0)),
        (None, None) => (None, 1.5, (600.0, 900.0)),
    };
    let tall = (w * ratio).max(h);
    let across = tall / ratio;
    let hub = k.art.hub.borrow().clone();
    let picture = if k.art.blank.get() {
        return ground;
    } else if let Some(hub) = hub {
        let Some(image) = image else { return ground };
        let scale = hub.scale().max(0.1);
        let slot = hub.slot(
            Some(image),
            cut.0 / scale,
            cut.1 / scale,
            swiftly_images::Priority::Visible,
        );
        if matches!(slot, crate::hub::RemoteSlot::Loading) {
            // `SwiftlySkeleton` in the photo's place until it is there.
            return crate::home::bone(w, h, 0.0);
        }
        crate::hub::remote_node(slot, across, tall, 0.0, || Node::fixed(0.0, 0.0))
    } else {
        k.art.node(false, name, across, tall, 0.0)
    };
    ground
        .overlay(
            picture
                .offset(0.0, drift.clamp(0.0, h), swiftly_ui::Motion::Instant)
                .frame(Some(w), Some(h), Alignment::TOP),
            Alignment::TOP,
        )
        .clipped()
}

/// `CollapsibleText`: three lines, "Mehr" only where the text is really longer.
fn person_biography(k: &Kit, p: &PersonPart, bio: &str, w: f32) -> Node {
    let style = TextStyle {
        line_height: LineHeight::Points(15.0 * 1.21 + 3.0),
        ..TextStyle::from(weight(k.lk.body, 15.0, 400))
    }
    .onest();
    let measure = |lines: Option<usize>| {
        let l =
            k.cx.text
                .borrow_mut()
                .layout(bio, &style, Some(w), lines, swiftly_text::Align::Start);
        (l.lines().len(), l.height())
    };
    let long = measure(None).0 > 3;
    let lines = (long && !p.biography_expanded).then_some(3);
    let text = Node::text(
        k.cx,
        bio,
        &style,
        color(color::TEXT_PRIMARY),
        lines,
        swiftly_text::Align::Start,
    )
    // `withAnimation(Theme.leap)` around the toggle: the frame follows the text's height.
    .animated_frame(
        Some(w),
        Some(measure(lines).1),
        Alignment::TOP_LEADING,
        swiftly_ui::feel::leap(),
    )
    .clipped()
    .key("bio-text");
    let mut kids = vec![text];
    if long {
        kids.push(
            crate::detail_screen::txt_onest(
                k.cx,
                if p.biography_expanded {
                    swiftly_l10n::tr("Weniger")
                } else {
                    swiftly_l10n::tr("Mehr")
                },
                weight(k.lk.tile, 13.0, 500),
                crate::look_glow::accent(),
                Some(1),
            )
            .frame(None, Some(28.0), Alignment::LEADING)
            .key("bio-toggle")
            .on_tap(Action::from("bio-toggle")),
        );
    }
    Node::vstack(Align::Start, Some(4.0), kids)
}

/// The own titles: the library's tile at `Theme.tileWidth`, built when it nears the window.
fn person_titles(k: &Kit, title: &str, tiles: Vec<Tile>) -> Node {
    let m = crate::browse::metrics(k.env);
    let g = crate::browse::Grid {
        columns: 1,
        w: PERSON_TILE.w,
        h: PERSON_TILE.h,
        gap: 12.0,
    };
    let height = g.h + 8.0 + crate::browse::text_height(k.cx, &m);
    let mut lk = look(k.env);
    lk.poster = PERSON_TILE;
    let small = Kit {
        cx: k.cx,
        env: k.env,
        lk,
        art: k.art,
        icons: k.icons,
        hold_mood: false,
    };
    let (cx, icons, art) = (k.cx.clone(), k.icons.clone(), k.art.for_grid());
    crate::detail_screen::segment_lazy(
        &small,
        "titles",
        title,
        tiles.len(),
        Size::new(g.w, height),
        g.gap,
        height,
        move |i| {
            crate::browse::grid_tile(&cx, &icons, &m, &art, &tiles[i], &g, &format!("titles:{i}"))
        },
    )
}

/// `RailsPlaceholder` in the frame the page gives it: the poster height plus 30, the rest cut off.
fn person_placeholder(k: &Kit, w: f32) -> Node {
    let poster = k.lk.poster;
    let tiles = (0..4)
        .map(|_| crate::home::bone(poster.w, poster.h, crate::browse::metrics(k.env).corner))
        .collect();
    Node::vstack(
        Align::Start,
        Some(12.0),
        vec![
            crate::home::bone(148.0, 18.0, 4.0).frame(None, Some(24.0), Alignment::LEADING),
            Node::hstack(Align::Start, Some(12.0), tiles),
        ],
    )
    .padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge))
    .frame(Some(w), Some(poster.h + 30.0), Alignment::TOP_LEADING)
    .clipped()
}

fn guest_profile_page(k:&Kit,p:&PersonPart,guest:&GuestProfilePageData,portrait:Option<swiftly_ui::ImageId>)->Node{
    let w=k.env.size.w;
    let edge=k.lk.edge;
    let column=(w-2.0*edge).max(1.0);
    let image=136.0_f32.min((column*0.32).max(40.0));
    let initials:String=p.name.split_whitespace().filter_map(|s|s.chars().next()).take(2).collect();
    let photo=portrait.map_or_else(|| {
        crate::detail_screen::txt_onest(k.cx,&initials,weight(k.lk.rail,30.0,600),color::TEXT_SECONDARY,Some(1))
            .frame(Some(image),Some(image),Alignment::CENTER)
            .background(Node::rect(color(color::SURFACE_CONTROL),20.0),Alignment::CENTER)
    }, |id|Node::image(id,image,image,20.0)).key("guest-portrait");
    let text_w=(column-image-18.0).max(1.0);
    let line=|s:&str,size:f32,weight_value:u16,c,lines|{
        crate::detail_screen::txt_onest(k.cx,s,weight(k.lk.rail,size,weight_value),c,Some(lines))
            .frame(Some(text_w),None,Alignment::LEADING)
    };
    let mut words=vec![line(&p.name,28.0,700,color::TEXT_PRIMARY,2).key("guest-name")];
    if let Some(role)=&p.role_line{words.push(line(role,15.0,500,color::TEXT_SECONDARY,2));}
    let profile=&guest.profile;
    if let Some(date)=profile.birthday.as_deref().and_then(|s|crate::live_person::long_date(s,&swiftly_l10n::current_locale())){
        words.push(line(&swiftly_l10n::t_args("Geboren %@",&[date.into()]),13.0,400,color::TEXT_SECONDARY,2));
    }
    if let Some(date)=profile.deathday.as_deref().and_then(|s|crate::live_person::long_date(s,&swiftly_l10n::current_locale())){
        words.push(line(&swiftly_l10n::t_args("Gestorben %@",&[date.into()]),13.0,400,color::TEXT_SECONDARY,2));
    }
    if let Some(country)=&profile.country{words.push(line(country,13.0,400,color::TEXT_SECONDARY,1));}
    let hero=Node::hstack(Align::Center,Some(18.0),vec![photo,Node::vstack(Align::Start,Some(5.0),words)])
        .frame(Some(column),None,Alignment::LEADING).padding(ins(28.0,edge,0.0,edge));
    let title=crate::detail_screen::txt_onest(k.cx,swiftly_l10n::tr("TVmaze-Fernsehcredits"),weight(k.lk.rail,20.0,700),color::TEXT_PRIMARY,Some(2))
        .key("guest-credit-heading");
    let scope=crate::detail_screen::txt_onest(k.cx,swiftly_l10n::tr("Nur Fernsehcredits, keine vollständige Filmografie."),weight(k.lk.small,13.0,400),color::TEXT_SECONDARY,Some(2))
        .key("guest-credit-scope");
    let mut credits=vec![title,scope];
    if !profile.credits_available || profile.credits.is_empty() {
        let text=if profile.credits_available {swiftly_l10n::tr("Keine TV-Credits hinterlegt.")} else {swiftly_l10n::tr("TVmaze-Credits nicht verfügbar.")};
        credits.push(crate::detail_screen::txt_onest(k.cx,text,weight(k.lk.body,15.0,400),color::TEXT_SECONDARY,Some(2)).key("guest-credit-empty"));
    } else {
        for (i,credit) in profile.credits.iter().enumerate() {
            let name=crate::detail_screen::txt_onest(k.cx,&credit.name,weight(k.lk.body,15.0,600),color::TEXT_PRIMARY,Some(2))
                .frame(Some((column-112.0).max(1.0)),None,Alignment::LEADING);
            let mut row=vec![name,Node::rest()];
            if let Some(year)=credit.premiered.as_deref().and_then(|d|d.get(..4)){
                row.push(crate::detail_screen::txt_onest(k.cx,year,weight(k.lk.small,13.0,400),color::TEXT_SECONDARY,Some(1))
                    .frame(Some(48.0),None,Alignment::CENTER).key(format!("guest-year:{i}").as_str()));
            }
            // Provider television rows are not native library items and must never offer playback or requests.
            credits.push(Node::hstack(Align::Center,Some(10.0),row)
                .padding(ins(10.0,12.0,10.0,12.0)).frame(Some(column),None,Alignment::LEADING)
                .background(Node::rect(color(color::SURFACE_CONTROL),12.0),Alignment::CENTER)
                .key(format!("guest-credit:{i}").as_str()));
        }
    }
    Node::vstack(Align::Start,Some(28.0),vec![hero,
        Node::vstack(Align::Start,Some(9.0),credits).frame(Some(column),None,Alignment::LEADING)
            .padding(ins(0.0,edge,28.0,edge))])
}

/// The person page (`PersonView`): the photo across the page with the name on its foot, the role, the biography, then
/// what the server has and what it has not. `drift` is how far the photo lags behind the scrolled page.
fn person_page(k: &Kit, p: &PersonPart, art: &PersonArt, drift: f32) -> Node {
    if let Some(guest)=&art.guest_profile{return guest_profile_page(k,p,guest,art.guest_portrait);}
    let w = k.env.size.w;
    let edge = k.lk.edge;
    let column = (w - 2.0 * edge).max(0.0);
    let line = |s: &str, style: swiftly_design::TextStyle, c, lines| {
        crate::detail_screen::txt_onest(k.cx, s, style, c, Some(lines)).frame(
            Some(column),
            None,
            Alignment::LEADING,
        )
    };
    let title = swiftly_design::TextStyle {
        tracking: -0.59, // `Theme.lockTitle`
        ..weight(k.lk.rail, 28.0, 700)
    };
    // `Theme.small` is `caption.default`, 13 on Catalyst. Both lines have their place from the start and only fade in.
    let quiet = |s: &Option<String>| {
        line(
            s.as_deref().unwrap_or(" "),
            weight(k.lk.small, 13.0, 400),
            color::TEXT_SECONDARY,
            2,
        )
    };
    let dates = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![quiet(&p.born_line), quiet(&p.place)],
    )
    .opacity(if p.loaded { 1.0 } else { 0.0 }, swiftly_ui::feel::reveal());
    let words = Node::vstack(
        Align::Start,
        Some(4.0),
        vec![line(&p.name, title, color::TEXT_PRIMARY, 2), dates],
    )
    .padding(ins(0.0, edge, 16.0, edge));
    let hero = person_photo(k, art, &p.name, w, drift)
        .overlay(
            Node::rect(Color::CLEAR, 0.0)
                .paint(Paint::Stops {
                    stops: PERSON_RUN_OUT_STOPS
                        .iter()
                        .map(|&(at, cover)| (at, rgba(color::SURFACE_BASE, cover)))
                        .collect(),
                    vertical: true,
                    radius: 0.0,
                })
                .frame(Some(w), Some(PERSON_RUN_OUT), Alignment::CENTER),
            Alignment::BOTTOM,
        )
        .overlay(words, Alignment::BOTTOM_LEADING);
    let mut kids = vec![hero];
    if let Some(r) = &p.role_line {
        // `Theme.tile`: 13 medium.
        kids.push(
            line(r, weight(k.lk.tile, 13.0, 500), color::TEXT_SECONDARY, 2)
                .padding(ins(12.0, edge, 0.0, edge)),
        );
    }
    if let Some(bio) = p.biography.as_deref() {
        kids.push(
            person_biography(k, p, bio, capped(700.0, w, edge)).padding(ins(0.0, edge, 0.0, edge)),
        );
    }
    let arrives = |key: &str, n: Node| {
        n.key(key)
            .appear_from(1.0, 0.0)
            .opacity(1.0, swiftly_ui::feel::reveal())
            .appear_after_first_build()
    };
    if !p.loaded {
        kids.push(
            person_placeholder(k, w)
                .padding(ins(PERSON_RAIL_GAP, 0.0, 0.0, 0.0))
                .key("person-placeholder"),
        );
        return Node::vstack(Align::Start, Some(0.0), kids);
    }
    // A row carries its room for the growing tile under itself; the next one stands that much nearer.
    let mut room = 0.0;
    if !p.titles.is_empty() {
        let tiles = if art.tiles.is_empty() {
            p.titles.iter().map(tile_of).collect()
        } else {
            art.tiles.clone()
        };
        kids.push(arrives(
            "person-titles",
            person_titles(k, &p.rail_title, tiles).padding(ins(PERSON_RAIL_GAP, 0.0, 0.0, 0.0)),
        ));
        room = crate::detail_screen::hover_room(PERSON_TILE.h);
    }
    if !art.requests.is_empty() {
        let size = seerr_views::seerr_card_size(k);
        kids.push(arrives(
            "person-seerr",
            crate::detail_screen::segment_lazy(
                k,
                "requestable",
                // The Mac's own heading; the core's `requestable_title` is another sentence.
                swiftly_l10n::tr("Nicht auf deinem Server"),
                art.requests.len(),
                size,
                12.0,
                size.h,
                seerr_views::card_builder(
                    k,
                    &art.requests,
                    "part",
                    &seerr_views::Own::default(),
                    size.w,
                ),
            )
            .padding(ins(PERSON_RAIL_GAP - room, 0.0, 0.0, 0.0)),
        ));
    }
    if p.disrupted && p.titles.is_empty() {
        // `DisturbHint(spacingTop: 26)`, always with the words for a server that does not answer.
        let (title, text) =
            swiftly_vm::LoadFailure::Offline.copy(&crate::desk::card().server_name());
        kids.push(arrives(
            "person-trouble",
            wide(
                crate::home::status_inline(k.cx, k.icons, "hard-drive-x", title, &text, "retry"),
                Alignment::CENTER,
            )
            .padding(ins(26.0, 0.0, 0.0, 0.0)),
        ));
    } else if let Some(e) = &p.empty_text {
        kids.push(arrives(
            "person-empty",
            crate::detail_screen::txt_onest(
                k.cx,
                e,
                weight(k.lk.body, 15.0, 400),
                color::TEXT_SECONDARY,
                None,
            )
            .frame(Some(column), None, Alignment::LEADING)
            .padding(ins(24.0, edge, 0.0, edge)),
        ));
    }
    Node::vstack(Align::Start, Some(0.0), kids)
}

fn playlist_page(k: &Kit, p: &PlaylistPart, tiles: &[Tile]) -> Node {
    let mut kids = vec![pushed_header(k, &p.title, p.count)];
    let desk = k.lk.form == crate::home::Form::Desktop;
    let can_play = !p.shown.is_empty();
    kids.push(if desk {
        // The Mac's chip (`AppParts.chip`, `play.fill`), faint and without a tap while there is nothing to play.
        let label = swiftly_l10n::tr("Abspielen");
        let key = if can_play { "play" } else { "play.off" };
        crate::browse::popup_chip(k.cx, k.icons, Some("play.fill"), label, key)
            .opacity(
                if can_play { 1.0 } else { 0.4 },
                swiftly_ui::Motion::Instant,
            )
            .padding(ins(TITLE_TO_CHIPS, k.lk.edge, 0.0, 0.0))
    } else {
        primary(
            k,
            swiftly_l10n::tr("Abspielen"),
            Some("play.fill"),
            200.0,
            "play",
            can_play,
        )
        .padding(ins(14.0, k.lk.edge, 0.0, 0.0))
    });
    let over_grid = if desk { CHIPS_TO_GRID } else { 22.0 };
    kids.push(if p.loading {
        placeholders(k)
            .padding(ins(over_grid, 0.0, 0.0, 0.0))
            .reveal_as("page.loading")
    } else {
        grid(k, tiles, "entry").padding(ins(over_grid, 0.0, 0.0, 0.0))
    });
    Node::vstack(Align::Start, Some(0.0), kids)
}

/// The grid of a grid page, for its place on the page.
const GRID_KEY: &str = "page-grid";

#[allow(clippy::too_many_arguments)]
fn grid_page(
    k: &Kit,
    title: Node,
    tiles: &[Tile],
    parts: &[SeerrTileCard],
    loading: bool,
    failed: bool,
    pills: Option<&Pills>,
    empty: Option<&EmptyNote>,
) -> Node {
    let mut kids = vec![title];
    let desk = k.lk.form == crate::home::Form::Desktop;
    let over_grid = if pills.is_none() && desk {
        TITLE_TO_GRID
    } else {
        CHIPS_TO_GRID
    };
    if let Some(Pills { filter, sort }) = pills {
        // `ShelfControls`: the library page's two chips. The row stays empty at the same height while there is nothing to
        // filter or sort: the server did not answer, or the collection is empty without a filter.
        let narrowed = empty
            .and_then(|(_, _, button)| button.as_ref())
            .is_some_and(|(_, a)| a == "reset-filter");
        let chips = if failed || (tiles.is_empty() && !loading && !narrowed) {
            Vec::new()
        } else {
            vec![
                crate::browse::popup_chip(k.cx, k.icons, Some("funnel"), filter, "pill:filter"),
                crate::browse::popup_chip(k.cx, k.icons, Some("arrows-down-up"), sort, "pill:sort"),
            ]
        };
        kids.push(
            Node::hstack(Align::Center, Some(8.0), chips)
                .frame(None, Some(32.0), Alignment::CENTER)
                .padding(ins(TITLE_TO_CHIPS, k.lk.edge, 0.0, 0.0)),
        );
    }
    kids.push(if loading {
        placeholders(k)
            .padding(ins(over_grid, 0.0, 0.0, 0.0))
            .reveal_as("page.loading")
    } else if failed {
        // [`grid_note`] stands over the page.
        Node::fixed(0.0, 0.0)
    } else {
        // Nothing of the own server in the list: the page says so, without tiles beside the note.
        let parts = if tiles.is_empty() { &[] } else { parts };
        grid_with_parts(k, tiles, parts, "tile")
            .key(GRID_KEY)
            .padding(ins(over_grid, 0.0, 0.0, 0.0))
    });
    Node::vstack(Align::Start, Some(0.0), kids)
}

/// A TMDB picture as the hub loads it (`hit.poster(width: 342)`, `hit.backdrop(width: 1280)`).
fn remote(
    address: Option<&str>,
    kind: swiftly_vm::ImageKind,
    w: u32,
    h: u32,
) -> Option<swiftly_vm::ImageRef> {
    address.map(|a| swiftly_vm::ImageRef {
        address: a.to_owned(),
        kind,
        wanted_width: w,
        wanted_height: h,
    })
}

/// The Seerr tiles in rows of `per`, keys `{prefix}:{index}` (the search block and the person page use it).
pub(crate) fn seerr_grid(k: &Kit, tiles: &[SeerrTile], per: usize, prefix: &str) -> Node {
    let per = per.max(1);
    let style = |size: f32, w: u16, base: swiftly_design::TextStyle| swiftly_design::TextStyle {
        size,
        weight: w,
        ..base
    };
    let row = Size::new(
        per as f32 * 150.0 + (per - 1) as f32 * 16.0,
        225.0
            + 8.0
            + crate::browse::two_lines_height(
                k.cx,
                style(13.0, 500, k.lk.tile),
                style(12.0, 400, k.lk.small),
                1.0,
            ),
    );
    let (cx, env, icons, art) = (k.cx.clone(), *k.env, k.icons.clone(), k.art.clone());
    let (tiles, prefix) = (Arc::new(tiles.to_vec()), prefix.to_owned());
    crate::browse::lazy_rows(
        k.lk.form != crate::home::Form::Tv,
        tiles.len(),
        per,
        16.0,
        20.0,
        row,
        move |i| {
            let k = Kit {
                cx: &cx,
                env: &env,
                lk: look(&env),
                art: &art,
                icons: &icons,
                hold_mood: false,
            };
            seerr_tile(&k, &tiles[i], &format!("{prefix}:{i}"))
        },
    )
}

fn state_colour(s: SeerrState) -> swiftly_design::Colour {
    match s {
        SeerrState::WaitsSharing => crate::look_glow::warning(),
        SeerrState::Loads | SeerrState::PartWayPresent => crate::look_glow::accent(),
        SeerrState::Present => color::TEXT_PRIMARY,
        _ => color::TEXT_SECONDARY,
    }
}

/// `SeerrTile`: picture at 45 %, a status capsule bottom left, title 13 medium, "2019 · Serie" 12 very quiet.
pub(crate) fn seerr_tile(k: &Kit, t: &SeerrTile, key: &str) -> Node {
    let (w, h) = (150.0, 225.0);
    let mut img = k
        .art
        .node_for(
            remote(t.poster.as_deref(), swiftly_vm::ImageKind::Poster, 342, 513).as_ref(),
            false,
            &t.hit.title,
            w,
            h,
            10.0,
        )
        .opacity(0.45, swiftly_ui::Motion::Instant);
    if let Some(word) = &t.short_word {
        let c = state_colour(t.hit.state);
        let icon = match t.hit.state {
            SeerrState::WaitsSharing => "clock",
            SeerrState::Loads => "arrow-circle-down",
            _ => "circle-half",
        };
        let cap = Node::hstack(
            Align::Center,
            Some(4.0),
            vec![
                k.icons.node(icon, 10.0, false, color(color::SURFACE_BASE)),
                txt(
                    k.cx,
                    &word.to_uppercase(),
                    swiftly_design::TextStyle {
                        size: 10.0,
                        weight: 600,
                        tracking: 1.0,
                        ..k.lk.small
                    },
                    color::SURFACE_BASE,
                    Some(1),
                ),
            ],
        )
        .padding(ins(3.0, 6.0, 3.0, 8.0))
        .background(Node::rect(color(c), 8.0), Alignment::CENTER)
        .padding(ins(0.0, 8.0, 8.0, 0.0));
        img = img.overlay(cap, Alignment::BOTTOM_LEADING);
    }
    let kind = if t.hit.art == "tv" {
        swiftly_l10n::tr("Serie")
    } else {
        swiftly_l10n::tr("Film")
    };
    let sub = t
        .hit
        .year
        .map_or(kind.to_owned(), |y| format!("{y} \u{b7} {kind}"));
    Node::vstack(
        Align::Start,
        Some(8.0),
        vec![
            img,
            Node::vstack(
                Align::Start,
                Some(1.0),
                vec![
                    txt(
                        k.cx,
                        &t.hit.title,
                        weight(k.lk.tile, 13.0, 500),
                        color::TEXT_SECONDARY,
                        Some(1),
                    )
                    .frame(Some(w), None, Alignment::LEADING),
                    // Monospaced digits, as under every tile that is no person (`monospacedSubtitle`).
                    crate::home::tabular_text(
                        k.cx,
                        &sub,
                        weight(k.lk.small, 12.0, 400),
                        color::TEXT_TERTIARY,
                        Some(1),
                        swiftly_text::Align::Start,
                    )
                    .frame(Some(w), None, Alignment::LEADING),
                ],
            ),
        ],
    )
    .key(key)
    .on_tap(Action::from(key))
    .a11y_label(
        swiftly_ui::a11y::Role::Button,
        format!("{}, {}", t.hit.title, t.announcement),
    )
    .hover_grow()
    .press_style(PressStyle::Button)
}

fn discover_page(k: &Kit, d: &DiscoverPart) -> Node {
    let per = (((k.env.size.w - 2.0 * k.lk.edge + 16.0) / 166.0).floor() as usize).max(1);
    let grid = seerr_grid(k, &d.tiles, per, "seerr");
    Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            pushed_header(
                k,
                swiftly_l10n::tr("Über Seerr anfragen"),
                Some(d.tiles.len()),
            ),
            grid.padding(ins(
                if k.lk.form == crate::home::Form::Desktop {
                    TITLE_TO_GRID
                } else {
                    18.0
                },
                k.lk.edge,
                0.0,
                0.0,
            )),
        ],
    )
}

/// The season list of a series request (`SeerrDetailView.seasonList`): rows of 38 (checkbox, name, "· episodes"), as tall as
/// its rows at most 380 and 320 wide, raised with a hairline and no shadow. It floats on the page (`season_overlay`).
fn season_panel(k: &Kit, p: &SeerrPart) -> Node {
    let rows: Vec<Node> = p
        .seasons
        .iter()
        .map(|r| {
            let key = format!("season:{}", r.number);
            let on = r.selected;
            let fg = if r.requestable {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_TERTIARY
            };
            let (glyph, tint) = if !r.requestable {
                ("check-circle", color::TEXT_TERTIARY)
            } else if on {
                ("check-square.fill", crate::look_glow::accent())
            } else {
                ("square", color::TEXT_TERTIARY)
            };
            let mut kids = vec![
                k.icons
                    .node(glyph, 17.0, !on && r.requestable, color(tint))
                    .frame(Some(22.0), None, Alignment::CENTER),
                txt(k.cx, &r.title, weight(k.lk.body, 14.0, 500), fg, Some(1)),
            ];
            if let Some(e) = r.episodes.as_ref().or(r.note.as_ref()) {
                kids.push(txt(
                    k.cx,
                    &format!("\u{b7} {e}"),
                    weight(k.lk.small, 12.0, 400),
                    color::TEXT_TERTIARY,
                    Some(1),
                ));
            }
            let n = Node::hstack(Align::Center, Some(10.0), kids)
                .padding(ins(0.0, 14.0, 0.0, 14.0))
                .frame(Some(320.0), Some(38.0), Alignment::LEADING)
                .key(key.as_str());
            if r.requestable {
                n.on_tap(Action::from(key.as_str()))
                    .hover_surface(rgba(color::TEXT_PRIMARY, 0.08), 8.0)
            } else {
                n
            }
        })
        .collect();
    let height = (38.0 * p.seasons.len() as f32).clamp(38.0, 380.0);
    let list = Node::vstack(Align::Start, Some(0.0), rows);
    Node::scroll(Axis::Vertical, None, list)
        .frame(Some(320.0), Some(height), Alignment::TOP_LEADING)
        .background(
            Node::flexible()
                .paint(Paint::Fill {
                    color: color(color::SURFACE_RAISED),
                    radius: 12.0,
                })
                .paint(Paint::Stroke {
                    color: color(color::SURFACE_FOCUS),
                    width: 1.0,
                    radius: 12.0,
                }),
            Alignment::CENTER,
        )
        .appear_from(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
        .exit_to(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
        .scaled(1.0, swiftly_ui::feel::leap())
        .opacity(1.0, swiftly_ui::feel::leap())
        .scale_about(0.0, 0.0)
        .key("season-panel")
}

/// The season list on the page, not in the block (`SeerrDetailView.body`): a catcher below it so a click beside it
/// closes it, the list at the left edge below the request button (`titleHeight + 98 + 182 + button + 10`).
fn season_overlay(k: &Kit, p: &SeerrPart) -> Node {
    let (w, h) = (k.env.size.w, k.env.size.h);
    let catcher = Node::rect(Color::new(0.0, 0.0, 0.0, 0.001), 0.0)
        .on_tap_silent(Action::from("seasons-close"))
        .key("seasons-catcher");
    let top = 44.0 + 98.0 + 182.0 + 56.0 + 10.0;
    let panel = season_panel(k, p).padding(ins(top, k.lk.edge, 0.0, 0.0));
    Node::zstack(Alignment::TOP_LEADING, vec![catcher, panel])
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .key("seasons-overlay")
}

/// The request button's words (`SeerrDetailView.buttonText`): a series names the step, the count is on the button.
fn request_label(p: &SeerrPart) -> String {
    if p.running || !p.hit.is_series() {
        return p.button_text.clone();
    }
    let n = p.seasons.iter().filter(|r| r.selected).count();
    if !p.sheet_open || n == 0 {
        swiftly_l10n::tr("Staffeln w\u{e4}hlen").to_owned()
    } else {
        swiftly_l10n::plural(
            "%lld Staffeln anfragen",
            n as i64,
            &[swiftly_l10n::Arg::Int(n as i64)],
        )
    }
}

/// The hero of a Seerr page: its text column (top 150, title 42, details 20, overview 66, buttons 48 = 326 and the title's
/// gap) must fit inside, or the buttons stick out below the frame and a tap on their lower half is lost (a frame clips hits).
pub(crate) const HERO_HEIGHT: f32 = 400.0;
/// The buttons end at y = 380 (measured in the live run); a smaller frame brings the clipped hits back.
const _: () = assert!(HERO_HEIGHT >= 380.0);

fn seerr_page(k: &Kit, p: &SeerrPart, address: &str) -> Node {
    let (w, edge) = (k.env.size.w, k.lk.edge);
    // The header's 640 pt column never outgrows the page.
    let col_w = capped(640.0, w, edge);
    let c = state_colour(p.state);
    let mut details = vec![txt(
        k.cx,
        &p.secondary_line,
        weight(k.lk.small, 12.0, 400),
        color::TEXT_SECONDARY,
        Some(1),
    )];
    if let Some(r) = p.rating {
        details.push(Node::hstack(
            Align::Center,
            Some(4.0),
            vec![
                k.icons
                    .node("star.fill", 11.0, false, color(color::TEXT_PRIMARY)),
                txt(
                    k.cx,
                    &swiftly_vm::rating_text(r, swiftly_l10n::current_locale().language()),
                    weight(k.lk.small, 13.0, 500),
                    color::TEXT_PRIMARY,
                    Some(1),
                ),
            ],
        ));
    }
    details.push(txt(
        k.cx,
        &p.status_word,
        weight(k.lk.small, 13.0, 500),
        c,
        Some(1),
    ));
    let desc = p.description.clone().unwrap_or_default();
    let mut btn = Vec::new();
    if p.can_request {
        btn.push(primary(
            k,
            &request_label(p),
            Some(if p.button_checked { "check" } else { "plus" }),
            320.0,
            "press",
            !p.running,
        ));
    }
    if let Some(e) = &p.error {
        btn.push(
            txt(
                k.cx,
                e,
                weight(k.lk.small, 12.0, 400),
                crate::look_glow::warning(),
                Some(2),
            )
            .frame(Some(240.0), None, Alignment::LEADING),
        );
    }
    let text = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            txt(
                k.cx,
                &p.hit.title,
                weight(k.lk.rail, 30.0, 700),
                color::TEXT_PRIMARY,
                Some(1),
            )
            .frame(Some(col_w), Some(42.0), Alignment::LEADING),
            Node::hstack(Align::Center, Some(14.0), details)
                .frame(Some(col_w), Some(20.0), Alignment::LEADING)
                .padding(ins(12.0, 0.0, 0.0, 0.0)),
            txt(
                k.cx,
                &desc,
                weight(k.lk.body, 15.0, 400),
                color::TEXT_SECONDARY,
                Some(3),
            )
            .frame(Some(col_w), Some(66.0), Alignment::TOP_LEADING)
            .padding(ins(18.0, 0.0, 0.0, 0.0)),
            Node::hstack(Align::Center, Some(12.0), btn)
                .frame(Some(col_w), Some(48.0), Alignment::LEADING)
                .padding(ins(24.0, 0.0, 0.0, 0.0)),
        ],
    )
    .padding(ins(150.0, edge, 0.0, 0.0));
    let hero = fill_frame(text, Alignment::TOP_LEADING)
        .frame(Some(w), Some(HERO_HEIGHT), Alignment::TOP_LEADING)
        .background(
            backdrop(
                k,
                remote(
                    p.backdrop.as_deref(),
                    swiftly_vm::ImageKind::Backdrop,
                    1280,
                    720,
                )
                .as_ref(),
                &p.hit.title,
                w,
                350.0,
                350.0 * 1.62,
            ),
            Alignment::TOP_LEADING,
        );
    let mut kids = vec![hero];
    if let Some(n) = &p.note {
        kids.push(
            txt(
                k.cx,
                n,
                weight(k.lk.body, 15.0, 400),
                color::TEXT_SECONDARY,
                Some(3),
            )
            .padding(ins(13.0, 14.0, 13.0, 14.0))
            .frame(Some(420.0), None, Alignment::LEADING)
            .background(
                Node::rect(color(color::SURFACE_CONTROL), 16.0),
                Alignment::CENTER,
            )
            .padding(ins(16.0, edge, 0.0, 0.0)),
        );
    }
    if p.disturbed {
        let (title, text) = crate::net::trouble_words(
            crate::net::page_failure(),
            &swiftly_l10n::t_args(
                "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
                &[address.to_owned().into()],
            ),
            address,
        );
        kids.push(empty_state(
            k,
            "hard-drive-x",
            &title,
            &text,
            Some((swiftly_l10n::tr("Erneut versuchen"), "retry")),
        ));
    }
    let mut rails = Vec::new();
    if !p.cast.is_empty() {
        let cast: Vec<swiftly_vm::CastTile> = p
            .cast
            .iter()
            .enumerate()
            .map(|(i, c)| swiftly_vm::CastTile {
                id: format!("c{i}"),
                row_key: format!("c{i}"),
                name: c.name.clone(),
                role: c.role.clone(),
                image: remote(c.image.as_deref(), swiftly_vm::ImageKind::Poster, 185, 185),
            })
            .collect();
        rails.push(crate::detail_screen::cast_rail(k, &cast));
    }
    if !p.similar.is_empty() {
        let tiles: Vec<Node> = p
            .similar
            .iter()
            .enumerate()
            .map(|(i, t)| seerr_tile(k, t, &format!("similar:{i}")))
            .collect();
        rails.push(crate::detail_screen::segment(
            k,
            "similar",
            swiftly_l10n::tr("Ähnliche Titel"),
            tiles,
            16.0,
            225.0 + 8.0 + 36.0,
        ));
    }
    kids.push(Node::vstack(Align::Start, Some(26.0), rails).padding(ins(26.0, 0.0, 0.0, 0.0)));
    Node::vstack(Align::Start, Some(0.0), kids)
}

fn page(d: &Data, sx: &UiState, env: &Env, cx: &Cx, art: &Art, icons: &Icons) -> Node {
    // Embedded in the profile place the page is built as the place's (reading column, the place's paddings).
    let _place = d.embedded.then(crate::forms::building_place);
    let k = Kit {
        cx,
        env,
        lk: look(env),
        art,
        icons,
        hold_mood: false,
    };
    let mut sheet: Option<Node> = None;
    let (content, title) = match &d.body {
        Body::Person(p, a) => (
            // `swiftlyHeroParallax`: half the content's speed.
            person_page(&k, p, a, f32::from(sx.offset) * 0.5),
            p.name.clone(),
        ),
        Body::Playlist(p, tiles) => (playlist_page(&k, p, tiles), p.title.clone()),
        Body::Grid {
            name,
            tiles,
            parts,
            loading,
            failed,
            count,
            pills,
            empty,
        } => (
            grid_page(
                &k,
                pushed_header(&k, name, *count),
                tiles,
                parts,
                *loading,
                *failed,
                pills.as_ref(),
                empty.as_ref(),
            ),
            name.clone(),
        ),
        Body::Discover(p) => (
            discover_page(&k, p),
            swiftly_l10n::tr("Über Seerr anfragen").to_owned(),
        ),
        Body::Seerr(p) => (seerr_page(&k, p, &d.address), p.hit.title.clone()),
        Body::Title(t) => {
            let (n, sheet_node) = seerr_views::title_page(
                &k,
                t,
                &d.address,
                sx,
                seerr_views::SheetPlace {
                    at: sx.sheet_at,
                    pick: sx.sheet_pick,
                },
            );
            sheet = sheet_node;
            (n, t.title().to_owned())
        }
        Body::Requests(i, title, tabs, over, rails) => {
            let (n, sheet_node) =
                seerr_views::requests_page(&k, i, title, tabs, over, rails.as_ref(), sx);
            sheet = sheet_node;
            (n, swiftly_l10n::tr("Meine Anfragen").to_owned())
        }
        Body::Admin(b) => {
            let (n, sheet_node) = seerr_views::admin_page(&k, b, sx);
            sheet = sheet_node;
            (n, swiftly_l10n::tr("Verwaltung").to_owned())
        }
    };
    let scroll = Node::scroll(
        Axis::Vertical,
        None,
        wide(
            content.padding(ins(0.0, 0.0, 40.0, 0.0)),
            Alignment::TOP_LEADING,
        ),
    )
    .key("page-scroll");
    // The playlist page draws the look's glow behind its scroll view (`PlaylistPage.swift:105`), and so does Anfragen at its root
    // (every page of the sidebar has the same glow).
    let scroll = if matches!(d.body, Body::Playlist(..))
        || matches!(&d.body, Body::Requests(_, _, _, _, Some(_)))
    {
        crate::look_glow::behind(
            fill_frame(scroll, Alignment::TOP_LEADING),
            sx.glow,
            env.size.w,
        )
    } else {
        scroll
    };
    let mut page = fill_frame(scroll, Alignment::TOP_LEADING);
    if let Some(strip) = &d.strip {
        page = page.overlay(letter_strip::node(cx, strip), Alignment::TOP_TRAILING);
    }
    // The page's own coming and going (`TitleFade`): the way back stands from the first frame, the content comes after it.
    let faded = |n: Node| n.driven_by(Rc::new(sx.title_content.clone()));
    page = faded(page);
    if matches!(&d.body, Body::Requests(_, _, _, _, Some(_))) {
        // SeerrRequestsPlace uses the titleless root header like Home, never a
        // pushed page's Back button or its compact "Meine Anfragen" title.
        let veiled = crate::home::root_veiled(f32::from(sx.offset), false);
        page = page.overlay(
            crate::home::root_veil(veiled, 0.0).driven_by(Rc::new(sx.title_header.clone())),
            Alignment::TOP,
        );
    } else if !d.embedded {
        // `ShareTitleLink(tmdb:)`: the page of a title the server does not have shares TMDB's public page.
        let share = matches!(d.body, Body::Title(_));
        page = page.overlay(
            crate::detail_screen::top_bar_share(&k, &title, sx.header, None, share)
                .driven_by(Rc::new(sx.title_header.clone())),
            Alignment::TOP,
        );
        let count = match &d.body {
            Body::Playlist(p, _) => p.count,
            Body::Grid { count, .. } => *count,
            Body::Discover(p) => Some(p.tiles.len()),
            _ => None,
        }
        .filter(|n| *n > 0);
        if let (Some(n), crate::home::Form::Desktop) = (count, k.lk.form) {
            page = page.overlay(faded(back_row_count(&k, n)), Alignment::TOP_TRAILING);
        }
    }
    if let Some(note) = grid_note(&d.body) {
        page = page.overlay(faded(grid_status(&k, &note)), Alignment::TOP_LEADING);
    }
    if let Body::Seerr(p) = &d.body
        && p.sheet_open
        && p.hit.is_series()
    {
        page = page.overlay(season_overlay(&k, p), Alignment::TOP_LEADING);
    }
    page = crate::desk::over(page, sheet, Alignment::TOP_LEADING);
    page = crate::desk::over(
        page,
        crate::desk::menu_over(&sx.menu, cx, env),
        Alignment::TOP_LEADING,
    );
    if d.embedded {
        return page;
    }
    title_ground(page, sx)
}

// ---- demo data --------------------------------------------------------------------------------------------------------

fn item(id: &str, name: &str, kind: &str, year: i64) -> Item {
    Item {
        id: id.into(),
        name: name.into(),
        type_: Some(kind.into()),
        production_year: Some(year),
        ..Item::default()
    }
}

// l10n:demo-begin (made-up titles of the `--demo` pages, never shown by the real app)
fn demo_items() -> Vec<Item> {
    [
        "Nordlicht",
        "Der Weg zurück",
        "Stille Wasser",
        "Hafenlichter",
        "Die Lotsin",
        "Nebelbank",
        "Letzte Fähre",
        "Salzwind",
        "Kaltes Licht",
        "Das Wrack",
        "Mara",
        "Ebbe",
    ]
    .iter()
    .enumerate()
    .map(|(i, n)| {
        item(
            &format!("t{i}"),
            n,
            if i % 3 == 2 { "Series" } else { "Movie" },
            2010 + i as i64,
        )
    })
    .collect()
}

fn demo_hit(i: usize, state: SeerrState) -> SeerrHit {
    let names = [
        "Nachtschicht",
        "Küstenwache",
        "Der Leuchtturm",
        "Sturmfeuer",
        "Blaue Stunde",
        "Flutwelle",
    ];
    SeerrHit {
        id: 100 + i as i64,
        art: if i.is_multiple_of(2) {
            "tv".into()
        } else {
            "movie".into()
        },
        title: names[i % names.len()].into(),
        year: Some(2015 + i as i64),
        poster_path: None,
        backdrop_path: None,
        state,
    }
}

fn demo_parts() -> Vec<SeerrTileCard> {
    [
        ("Sturmfeuer", 9, 2021, "movie"),
        ("Blaue Stunde", 10, 2018, "tv"),
    ]
    .iter()
    .map(|&(title, tmdb, year, art)| SeerrTileCard {
        art: art.into(),
        tmdb,
        title: title.into(),
        year: Some(year),
        poster: None,
        badge: None,
        media_id: None,
        on_server: false,
        announcement: title.into(),
    })
    .collect()
}

// l10n:demo-end

/// A page screen: a UI over the view model of its kind, pushed over a transparent root.
pub struct PageScreen {
    host: Pushed<Data>,
    kind: Kind,
    person: Option<PersonVm>,
    playlist: Option<PlaylistVm>,
    seerr: Option<SeerrVm>,
    grid: (String, Vec<Tile>, bool, bool),
    log: Vec<String>,
    play_req: Option<crate::live_play::PlayRequest>,
    roll: usize,
    art: PersonArt,
    guest_still: Option<crate::player_card::CardStill>,
    live: Option<PersonLive>,
    /// The live load of a playlist.
    playlist_live: Option<PlaylistLive>,
    /// The live genre page's titles.
    genre: Option<GenrePages>,
    /// The live collection page's shelf (filter, sort, paging).
    shelf: Option<Shelf>,
    /// The letter strip beside the collection's grid.
    strip: Strip,
    /// Where the grid began when the strip was placed last (window points, unscrolled).
    grid_top: Option<f32>,
    /// The parts of the collection the server does not have, on their way from Seerr, and what came.
    parts_out: Option<PartsOut>,
    parts: Vec<SeerrTileCard>,
    tapped: Option<Tile>,
    /// The title the open tile menu (right click on a tile of a genre, collection or playlist) belongs to.
    menu_tile: Option<Tile>,
    /// "Abspielen auf \u{2026}" and "Gemeinsam schauen" of that menu, for the host (`take_requests`).
    requests: Vec<swiftly_vm::TileRequest>,
    /// The Seerr flow of a live page (search block, title page, the person's request rail); none without a session.
    flow: Option<crate::seerr_flow::Flow>,
    /// The Seerr title that was tapped, once.
    seerr_tapped: Option<SeerrHit>,
    /// A rail title the own library has, tapped on the sidebar's "Anfragen": its own page opens (see `take_tile`).
    own_tapped: Option<Tile>,
    /// The cast tile of a Seerr title page that was tapped.
    person_tapped: Option<PersonTap>,
    /// The core's Seerr screens behind a title page or "Meine Anfragen".
    side: Option<seerr_views::Side>,
    /// The person's Seerr filmography was handed to the model.
    films_applied: bool,
    /// The next page of the filmography did not come.
    more_failed: bool,
    /// The list changes already reloaded for.
    seen_changes: u64,
    /// The push over the page below has settled once (a Seerr title takes its answer only after that).
    settled_once: bool,
    /// The last press on the page: a sheet opens under it.
    pub(crate) click: (f32, f32),
    /// The sheet that was in front at the last refresh.
    front: Option<String>,
    /// The management list in front waits for its first answer, and since when (page clock).
    waits: bool,
    waits_since: Option<f64>,
    locale: Locale,
    /// The page is the root of a sidebar section ("Anfragen"), not a page pushed over one: the top row stands over it.
    root: bool,
    /// The page is drawn into a column of another screen (see `Data::embedded`).
    embedded: bool,
}

impl PageScreen {
    /// A page of `kind` over demo data in `scenario` (`Loading`: the loading state; `Offline`: the server did not answer;
    /// `Empty`: nothing there; `Ready`: filled).
    pub fn new(env: Env, cx: Cx, kind: Kind, scenario: Scenario) -> PageScreen {
        let locale = swiftly_l10n::current_locale();
        let (mut person, mut playlist, mut seerr) = (None, None, None);
        let mut grid = (
            "Drama".to_owned(),
            Vec::new(),
            scenario == Scenario::Loading,
            scenario == Scenario::Offline,
        );
        let mut tiles = demo_items().iter().map(tile_of).collect::<Vec<_>>();
        if scenario == Scenario::Empty {
            tiles.clear();
        }
        match kind {
            Kind::Person => {
                let mut vm = PersonVm::new(
                    locale,
                    Person {
                        id: "p0".into(),
                        name: "Mara Brandt".into(),
                        role: Some("Lotsin".into()),
                        type_: Some("Actor".into()),
                        primary_image_tag: None,
                    },
                    Some("Nordlicht".into()),
                );
                match scenario {
                    Scenario::Loading => {}
                    Scenario::Offline => {
                        vm.loaded(None, None);
                        vm.seerr_loaded(&[]);
                    }
                    Scenario::Empty => {
                        vm.loaded(Some(PersonDetail::default()), Some((Vec::new(), 0)));
                        vm.seerr_loaded(&[]);
                    }
                    Scenario::Ready | Scenario::Worst => {
                        // l10n:demo (made-up person of the `--demo` page)
                        let bio = "Mara Brandt wuchs an der Küste auf und stand mit siebzehn zum ersten Mal vor der Kamera. Seitdem spielt sie vor allem Frauen, die zwischen Pflicht und Heimweh wählen müssen. Für „Nordlicht“ lernte sie ein halbes Jahr lang, ein Lotsenboot zu steuern. Zwischen den Dreharbeiten schreibt sie Hörspiele, die im Radio laufen, und sie unterrichtet jeden Winter eine Woche an einer Schauspielschule im Norden. Sie lebt mit ihrer Familie in Hamburg, fährt im Sommer lieber mit dem Boot als mit dem Auto und sagt von sich, dass sie am liebsten dort arbeitet, wo es nach Salz riecht.";
                        vm.loaded(
                            Some(PersonDetail {
                                // l10n:demo
                                born: Some("12. März 1984".into()),
                                places: vec!["Kiel".into()],
                                biography: Some(bio.into()),
                                tmdb_id: Some(7),
                            }),
                            Some((demo_items().into_iter().take(8).collect(), 8)),
                        );
                        vm.seerr_loaded(&[swiftly_vm::RequestableHit {
                            id: "9".into(),
                            title: "Sturmfeuer".into(),
                            already_present: false,
                        }]);
                    }
                }
                person = Some(vm);
            }
            Kind::Playlist => {
                let mut vm = PlaylistVm::new(
                    locale,
                    // l10n:keep sample data of the page fixture, not a screen text
                    item("pl1", "Wochenende", "Playlist", 2024),
                    Some("movies".into()),
                );
                match scenario {
                    Scenario::Loading => {}
                    Scenario::Offline => vm.loaded(None),
                    Scenario::Empty => vm.loaded(Some(Vec::new())),
                    Scenario::Ready | Scenario::Worst => {
                        vm.loaded(Some(demo_items().into_iter().take(9).collect()))
                    }
                }
                playlist = Some(vm);
            }
            Kind::Genre => grid.1 = tiles,
            Kind::Collection => {
                "Nordlicht-Reihe".clone_into(&mut grid.0);
                grid.1 = tiles;
            }
            // The core's Seerr pages are made by `seerr_live` / `requests_live`; they start empty.
            Kind::SeerrTitle | Kind::Requests | Kind::SeerrAdmin => {}
            Kind::SeerrSearch | Kind::SeerrDetail => {
                let mut vm = SeerrVm::new(locale);
                let hits: Vec<SeerrHit> = [
                    SeerrState::Opened,
                    SeerrState::WaitsSharing,
                    SeerrState::Loads,
                    SeerrState::PartWayPresent,
                    SeerrState::Opened,
                    SeerrState::Deleted,
                ]
                .iter()
                .enumerate()
                .map(|(i, s)| demo_hit(i, *s))
                .collect();
                if scenario != Scenario::Empty {
                    let _ = vm.handle(SeerrIntent::SearchLoaded {
                        term: "licht".into(),
                        hits: hits.clone(),
                    });
                }
                if kind == Kind::SeerrDetail {
                    let _ = vm.handle(SeerrIntent::Open(hits[0].clone()));
                    let detail = (scenario == Scenario::Ready).then(|| SeerrDetail {
                        // l10n:demo
                        description: Some("Auf einer Nachtschicht im Hafen verschwindet ein Container. Die Zöllnerin Ilse folgt der Spur bis in eine Stadt, die sie lange nicht mehr gesehen hat.".into()),
                        genres: vec!["Drama".into(), "Krimi".into()],
                        runtime: Some(118),
                        rating: Some(7.8),
                        seasons: (1..=3).map(|n| SeerrSeason { number: n, episodes: 8, state: if n == 1 { SeerrState::Present } else { SeerrState::Opened } }).collect(),
                        cast: (0..5).map(|i| SeerrPerson { id: i, name: ["Mara Brandt", "Jonas Keller", "Ilse Vogel", "Tom Albers", "Nina Sommer"][i as usize].into(), role: Some("Rolle".into()), image_path: None }).collect(),
                        similar_one: hits[1..4].to_vec(),
                        state: Some(SeerrState::Opened),
                    });
                    let _ = vm.handle(SeerrIntent::DetailLoaded(detail));
                }
                seerr = Some(vm);
            }
        }
        let art = Rc::new(Art::new(&cx));
        let icons = Icons::new(&cx, env.scale);
        let art2 = Rc::clone(&art);
        let data = Data {
            body: Self::body(
                kind,
                &person,
                &playlist,
                seerr.as_ref(),
                &grid,
                &PersonArt::default(),
                false,
                None,
                None,
                Vec::new(),
            ),
            strip: None,
            address: String::new(),
            embedded: false,
        };
        let host = Pushed::new(env, cx, data, art, true, move |d, sx, env, cx| {
            page(d, sx, env, cx, &art2, &icons)
        });
        // The page of a Seerr title opens like the library's title pages (`swiftlyZoomDestination`), every other page stands
        // at once.
        let host = if matches!(kind, Kind::SeerrTitle | Kind::SeerrDetail) {
            host.for_title(true)
        } else {
            host.for_page()
        };
        let mut s = PageScreen {
            host,
            kind,
            person,
            playlist,
            seerr,
            grid,
            log: Vec::new(),
            play_req: None,
            roll: 0,
            art: PersonArt::default(),
            guest_still: None,
            live: None,
            playlist_live: None,
            genre: None,
            shelf: None,
            strip: Strip::default(),
            grid_top: None,
            parts_out: None,
            parts: if kind == Kind::Person && matches!(scenario, Scenario::Ready | Scenario::Worst)
            {
                demo_parts()
            } else {
                Vec::new()
            },
            tapped: None,
            menu_tile: None,
            requests: Vec::new(),
            flow: None,
            seerr_tapped: None,
            own_tapped: None,
            person_tapped: None,
            side: None,
            films_applied: false,
            more_failed: false,
            seen_changes: crate::desk::list_changes(),
            settled_once: false,
            click: (0.0, 0.0),
            front: None,
            waits: false,
            waits_since: None,
            locale: swiftly_l10n::current_locale(),
            root: false,
            embedded: false,
        };
        s.refresh();
        s
    }

    /// The person page over the live server (the Mac's `PersonView` with its `PersonController`): name, role and the
    /// cast picture stand from the tap, everything else fades in once `item(person)` and `Items?PersonIds=` answered.
    pub fn person_live(env: Env, cx: Cx, w: &crate::live::Wiring, tap: PersonTap) -> PageScreen {
        Self::person_live_mode(env, cx, w, tap, false)
    }

    /// A read-only, already verified TVmaze external guest page. No native person or library item is synthesized.
    pub(crate) fn xray_guest_profile(env:Env,cx:Cx,data:GuestProfilePageData,still:Option<crate::player_card::CardStill>)->PageScreen {
        let mut s=PageScreen::new(env,cx,Kind::Person,Scenario::Loading);
        let locale=swiftly_l10n::current_locale();
        let role=data.clicked_role.clone().or_else(||data.profile.roles.first().cloned());
        let mut vm=PersonVm::new(locale.clone(),Person{id:String::new(),name:data.profile.name.clone(),role,
            type_:Some("Actor".into()),primary_image_tag:None},data.origin.clone());
        vm.loaded_without_library();
        s.locale=locale;
        s.person=Some(vm);
        s.art=PersonArt{guest_profile:Some(data),..PersonArt::default()};
        s.guest_still=still;
        s.refresh();
        s
    }

    pub(crate) fn xray_person_live(env: Env, cx: Cx, w: &crate::live::Wiring, tap: PersonTap) -> PageScreen {
        Self::person_live_mode(env, cx, w, tap, true)
    }

    fn person_live_mode(env: Env, cx: Cx, w: &crate::live::Wiring, tap: PersonTap, verify_native: bool) -> PageScreen {
        let mut s = PageScreen::new(env, cx, Kind::Person, Scenario::Loading);
        let locale = w.core.host().locale;
        s.locale = locale.clone();
        s.flow = crate::seerr_flow::Live::stored(&w.core)
            .map(|b| crate::seerr_flow::Flow::new(b, locale.clone()));
        let person = Person {
            id: tap.id.clone(),
            name: tap.name.clone(),
            role: tap.role.clone(),
            type_: Some("Actor".into()),
            primary_image_tag: None,
        };
        s.person = Some(match tap.tmdb {
            Some(tmdb) => PersonVm::for_seerr(
                locale.clone(),
                person,
                swiftly_vm::SeerrPersonRef {
                    tmdb,
                    image: tap.image.as_ref().map(|i| i.address.clone()),
                },
                tap.origin.clone(),
            ),
            None => PersonVm::new(locale.clone(), person, tap.origin.clone()),
        });
        s.art = PersonArt {
            portrait: tap.image.as_ref().map(crate::live_person::sharp),
            ..PersonArt::default()
        };
        if let Ok(client) = w.core.client_for(&w.account) {
            let verified_name = verify_native.then_some(tap.name.clone());
            let rx = if let Some(name) = verified_name.as_deref() {
                crate::live_person::start_native(&w.core, &w.account, &tap.id, Some(name), PERSON_PAGE_SIZE)
            } else {
                crate::live_person::start(&w.core, &w.account, &tap.id, PERSON_PAGE_SIZE)
            };
            s.live = Some(PersonLive {
                rx,
                more: None,
                client,
                id: tap.id,
                verified_name,
                locale,
                core: std::sync::Arc::clone(&w.core),
                account: w.account.clone(),
            });
        }
        s.refresh();
        s
    }

    /// A genre page over the live server (`GenreView`): the movies and series of the genre, newest first, page after page
    /// until all are there; the chip's name as the title, the server's total as the count.
    pub fn genre_live(env: Env, cx: Cx, w: &crate::live::Wiring, name: &str) -> PageScreen {
        let mut s = PageScreen::new(env, cx, Kind::Genre, Scenario::Loading);
        s.grid = (name.to_owned(), Vec::new(), true, false);
        if let Ok(client) = w.core.client_for(&w.account) {
            let mut g = GenrePages {
                core: std::sync::Arc::clone(&w.core),
                account: w.account.clone(),
                name: name.to_owned(),
                client,
                locale: w.core.host().locale,
                items: Vec::new(),
                total: 0,
                retrieved: 0,
                rx: None,
                more: false,
                waits: false,
                seen: crate::desk::list_changes(),
            };
            g.reload();
            s.genre = Some(g);
        } else {
            s.grid.2 = false;
            s.grid.3 = true;
        }
        s.refresh();
        s
    }

    /// A collection page over the live server (`CollectionDetailPage`): a library page with the collection as its
    /// source, the name as the title, the filter and sort pills, sorted by year at first (the Mac's
    /// `shelf.sorting = .erscheinung`). `art` says whether its movies or its shows are meant (`None`: everything in
    /// it). Sort and filter are not remembered.
    pub fn collection_live(
        env: Env,
        cx: Cx,
        w: &crate::live::Wiring,
        id: &str,
        name: &str,
        art: Option<&str>,
    ) -> PageScreen {
        let mut s = PageScreen::new(env, cx, Kind::Collection, Scenario::Loading);
        s.grid = (name.to_owned(), Vec::new(), true, false);
        let spec = LibrarySpec {
            source: ShelfSource::new(Some(id), art, true, &[]),
            genre: None,
            remember_name: None,
        };
        match LibraryVm::new(
            std::sync::Arc::clone(&w.core.net),
            w.core.host(),
            std::sync::Arc::clone(&w.core.kv),
            spec,
            Some(w.account.clone()),
        ) {
            Ok(vm) => {
                vm.send(LibraryIntent::SetSorting {
                    sorting: swiftly_library::LibraryState::COLLECTION_PAGE_SORTING,
                });
                s.shelf = Some(Shelf {
                    vm,
                    art: art.map(str::to_owned),
                    end: Default::default(),
                    shown: 0,
                });
                s.parts_out = PartsOut::ask(w, id);
            }
            Err(_) => {
                s.grid.2 = false;
                s.grid.3 = true;
            }
        }
        s.refresh();
        s
    }

    /// A playlist page over the live server (`PlaylistPage`): its video entries in the playlist's order.
    pub fn playlist_live(
        env: Env,
        cx: Cx,
        w: &crate::live::Wiring,
        id: &str,
        name: &str,
        art: &str,
    ) -> PageScreen {
        let mut s = PageScreen::new(env, cx, Kind::Playlist, Scenario::Loading);
        let locale = w.core.host().locale;
        s.playlist = Some(PlaylistVm::new(
            locale.clone(),
            Item {
                id: id.to_owned(),
                name: name.to_owned(),
                ..Item::default()
            },
            Some(art.to_owned()),
        ));
        if let Ok(client) = w.core.client_for(&w.account) {
            let mut l = PlaylistLive {
                core: std::sync::Arc::clone(&w.core),
                account: w.account.clone(),
                id: id.to_owned(),
                client,
                locale,
                rx: None,
                seen: crate::desk::list_changes(),
            };
            l.load();
            s.playlist_live = Some(l);
        } else if let Some(p) = s.playlist.as_mut() {
            p.loaded(None);
        }
        s.refresh();
        s
    }

    /// Takes the answer of a playlist load, and reloads the list quietly after a watched or watchlist change.
    fn poll_playlist(&mut self) {
        let (Some(l), Some(vm)) = (self.playlist_live.as_mut(), self.playlist.as_mut()) else {
            return;
        };
        let Some(rx) = &l.rx else {
            let changes = crate::desk::list_changes();
            if changes != l.seen {
                l.seen = changes;
                l.load();
            }
            return;
        };
        let Ok(got) = rx.0.try_recv() else { return };
        l.rx = None;
        // What was loaded stays when a later load fails.
        if let Some(items) = &got {
            self.art.tiles = swiftly_vm::poster_tiles(items, &l.client, l.locale.clone());
        }
        vm.loaded(got);
    }

    /// Whether the last of `len` tiles is in the window or close below it.
    fn last_tile_near(&mut self, len: usize) -> bool {
        let ui = self.host.ui();
        let h = ui.env().size.h;
        len > 0
            && ui
                .frame_of(format!("tile:{}", len - 1).as_str())
                .is_some_and(|f| f[1] < h + 420.0)
    }

    /// Takes the answers of the genre page, reloads it quietly after a watched or watchlist change, and asks for the next
    /// page when the last row is near.
    fn poll_genre(&mut self) {
        let near = self.last_tile_near(self.grid.1.len());
        let Some(g) = self.genre.as_mut() else {
            return;
        };
        if let Some(rx) = &g.rx {
            let Ok(got) = rx.0.try_recv() else { return };
            g.rx = None;
            match got {
                Some((page, total)) => {
                    g.total = usize::try_from(total).unwrap_or(0);
                    if g.more {
                        g.items = ListRules::append(&page, &g.items);
                        g.retrieved += PAGES_SIZE;
                    } else {
                        g.items = page;
                        g.retrieved = g.retrieved.clamp(PAGES_SIZE, 300);
                    }
                    let tiles = swiftly_vm::poster_tiles(&g.items, &g.client, g.locale.clone());
                    self.art.tiles = tiles.clone();
                    self.grid.1 = tiles;
                    self.grid.3 = false;
                }
                // Titles that stay are better than an error message.
                None if g.more => g.waits = true,
                None => self.grid.3 = g.items.is_empty(),
            }
            self.grid.2 = false;
            // Where the last row stands now is known after the next frame.
            return;
        }
        let changes = crate::desk::list_changes();
        if changes != g.seen {
            g.seen = changes;
            g.reload();
            return;
        }
        g.waits &= near;
        if near && !g.waits && g.retrieved < g.total {
            g.ask(g.retrieved, PAGES_SIZE);
        }
    }

    /// The number of titles of a live genre page (`CountMark(count: max(total, items.count))`) or of a collection's shelf
    /// (`countShown`).
    fn grid_count(&self) -> Option<usize> {
        if let Some(sh) = &self.shelf {
            return usize::try_from(sh.vm.grid().total).ok();
        }
        let g = self.genre.as_ref()?;
        Some(g.total.max(g.items.len()))
    }

    /// Takes what the collection's shelf has loaded: the tiles, the loading and failure states, and asks for the next
    /// page when the last row is near (`shelf.solvesLoadMoreOut`).
    fn poll_shelf(&mut self) {
        let before = self.grid.1.len();
        let near = self.last_tile_near(before);
        let Some(sh) = self.shelf.as_mut() else {
            return;
        };
        let status = sh.vm.status();
        let grid = sh.vm.grid();
        if sh.shown != grid.version {
            sh.shown = grid.version;
            self.art.tiles = grid.tiles.clone();
            self.grid.1 = grid.tiles.clone();
        }
        self.grid.2 = matches!(status.status, LibraryStatus::Loading);
        self.grid.3 = matches!(status.status, LibraryStatus::Offline) && grid.tiles.is_empty();
        // `near` is about the tiles of the last frame, not about ones that came just now.
        let last = grid.tiles.last().map(|t| t.id.as_str());
        if sh
            .end
            .asks(&status, last.filter(|_| near && before == grid.tiles.len()))
        {
            sh.vm.send(LibraryIntent::LoadMore);
        }
    }

    /// Seerr's tiles after the own ones, only while no filter narrows the list (`state.filter == .all`).
    fn shown_parts(&mut self) -> Vec<SeerrTileCard> {
        if let Some(out) = &self.parts_out
            && !out.desk.busy()
        {
            self.parts = std::mem::take(
                &mut *out
                    .came
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            self.parts_out = None;
        }
        let narrowed = self
            .shelf
            .as_ref()
            .is_some_and(|sh| sh.vm.status().filter != LibraryFilter::All);
        if narrowed {
            Vec::new()
        } else {
            self.parts.clone()
        }
    }

    /// Where the collection's grid begins on the unscrolled page, once it is drawn.
    fn grid_begins(&self) -> Option<f32> {
        self.shelf.as_ref()?;
        Some(self.host.frame_of(GRID_KEY)?[1] + self.host.page_offset() as f32)
    }

    /// The letter strip beside a collection's grid (`CollectionView`): from the grid's first row, where it stands before
    /// the page is scrolled, down to 24 above the foot, spread over the whole height.
    fn poll_strip(&mut self) -> Option<StripPart> {
        let sh = self.shelf.as_ref()?;
        let (grid, status) = (sh.vm.grid(), sh.vm.status());
        self.strip.follow(&sh.vm, grid.version, status.sorting);
        let env = *self.host.ui().env();
        let offset = self.host.page_offset();
        self.grid_top = self.grid_begins();
        let grid_top = self.grid_top?;
        let m = crate::browse::Metrics {
            side: 0.0,
            ..crate::browse::metrics(&env)
        };
        let g = crate::browse::grid(&m, env.size.w);
        let row = g.h + 8.0 + crate::browse::text_height(self.host.cx(), &m) + m.row_gap;
        // What stays over the page while it scrolls: the Back row.
        let pinned = if m.form == crate::home::Form::Desktop {
            2.0 * crate::desk::TOP_CENTER
        } else {
            env.safe.top + 44.0
        };
        let first = ((offset as f32 + pinned - grid_top).max(0.0) / row).floor() as usize;
        let now = self.host.now;
        if self.strip.waits() {
            let max = self
                .host
                .ui()
                .scroll_of("page-scroll")
                .map(|(_, max, _)| max);
            let place = |i: usize| f64::from(grid_top + (i / g.columns) as f32 * row - pinned);
            if let Some(y) = self.strip.target(&sh.vm, max, place) {
                self.host.ui().scroll_first_to(Axis::Vertical, y, true, now);
            }
        }
        self.strip.settle(&sh.vm, &grid, first * g.columns, now);
        if grid.tiles.is_empty() {
            return None;
        }
        self.strip.part(letter_strip::Place {
            inset: ((m.edge - letter_strip::WIDTH) / 2.0).max(0.0),
            top: grid_top,
            height: (env.size.h - grid_top - 24.0).max(0.0),
            compact: None,
        })
    }

    /// One gesture for tap and slide along the strip; true when the point is on it.
    fn strip_touch(&mut self, x: f32, y: f32) -> bool {
        if !self.strip.is_touched() && (self.host.sx.menu.is_open() || !self.host.covers()) {
            return false;
        }
        let Some(part) = self.poll_strip() else {
            return false;
        };
        let width = self.host.ui().env().size.w;
        let on = self.strip.touch(&part, x, y, width);
        if on {
            self.refresh();
        }
        on
    }

    /// The pills and the empty state of a live collection page.
    fn shelf_view(&self) -> Option<(Pills, EmptyNote)> {
        let sh = self.shelf.as_ref()?;
        let st = sh.vm.status();
        let label = |f: LibraryFilter| {
            crate::library_screen::FILTERS
                .iter()
                .find(|(g, _)| *g == f)
                .map_or("", |(_, l)| swiftly_l10n::tr(l))
        };
        let sort = crate::library_screen::SORTINGS
            .iter()
            .find(|(g, _)| *g == st.sorting)
            .map_or("", |(_, l)| swiftly_l10n::tr(l));
        let narrowed = st.filter != LibraryFilter::All;
        let empty = if narrowed {
            (
                swiftly_l10n::tr("Nichts gefunden").to_owned(),
                swiftly_l10n::tr("Mit diesem Filter liegt gerade nichts in der Liste.").to_owned(),
                Some((
                    swiftly_l10n::tr("Filter zurücksetzen").to_owned(),
                    "reset-filter".to_owned(),
                )),
            )
        } else {
            (
                swiftly_l10n::tr("Hier ist noch nichts").to_owned(),
                swiftly_l10n::tr("Sobald in dieser Sammlung etwas liegt, taucht es hier auf.")
                    .to_owned(),
                Some((
                    swiftly_l10n::tr("Aktualisieren").to_owned(),
                    "refresh".to_owned(),
                )),
            )
        };
        Some((
            Pills {
                filter: label(st.filter).to_owned(),
                sort: sort.to_owned(),
            },
            empty,
        ))
    }

    /// Takes the answer of the live load: the view model gets exactly what the Mac's controller gives it, the page
    /// its pictures.
    fn poll_live(&mut self) {
        // After the player, a state change or a watchlist change the page loads again (`listenRefresh`); what it shows
        // stays until the answer is there.
        if let Some(l) = self.live.as_mut()
            && reload_due(
                crate::desk::list_changes(),
                &mut self.seen_changes,
                l.rx.is_some(),
            )
        {
            l.rx = l.ask(self.person.as_ref());
            self.films_applied = false;
        }
        let Some(l) = self.live.as_mut() else { return };
        let Some(rx) = &l.rx else { return };
        let Ok(got) = rx.0.try_recv() else { return };
        l.rx = None;
        let Some(vm) = self.person.as_mut() else {
            return;
        };
        let tag = got.tag.clone();
        let identity_valid = l.verified_name.is_none() || got.detail.is_some();
        if !vm.in_library() {
            vm.loaded_without_library();
        } else if let Some(size) = vm.loaded_up_to(got.size, got.detail, got.page) {
            l.rx = l.ask_size(size);
            return;
        }
        // A next page still on its way stays: its answer frees the model for the page after it.
        self.more_failed = false;
        if self.parts.is_empty()
            && self.parts_out.is_none()
            && let Some(tmdb) = vm.tmdb_id()
        {
            self.parts_out = PartsOut::credits(&l.core, tmdb);
        }
        // Seerr's filmography decides whether the page may say "nothing else".
        match (self.flow.as_mut(), vm.tmdb_id()) {
            (Some(f), Some(id)) => {
                f.ask_films(id);
                self.films_applied = false;
            }
            _ => vm.seerr_loaded(&[]),
        }
        let titles = vm.part().titles.clone();
        self.art.tiles = swiftly_vm::poster_tiles(&titles, &l.client, l.locale.clone());
        self.art.banner = crate::live_person::banner(&titles, &l.client);
        // The tap's own picture stands already; the same one under another address would load and fade a second time.
        if identity_valid && self.art.portrait.is_none() {
            self.art.portrait = crate::live_person::portrait(&l.client, &l.id, tag.as_deref());
        }
    }

    /// The next page of the filmography once the last tile is built (`onAppear` of a tile, `titleVisible`).
    fn poll_more_titles(&mut self) {
        let last = self.person.as_ref().and_then(|v| {
            v.part()
                .titles
                .last()
                .map(|t| (v.part().titles.len(), t.id.clone()))
        });
        let seen = last.filter(|(n, _)| {
            self.host
                .frame_of(format!("titles:{}", n - 1).as_str())
                .is_some()
        });
        let (Some(l), Some(vm)) = (self.live.as_mut(), self.person.as_mut()) else {
            return;
        };
        if let Some((since, rx)) = &l.more {
            let Ok(page) = rx.0.try_recv() else { return };
            let since = *since;
            l.more = None;
            let failed = page.is_none();
            vm.page_loaded(since, page);
            // A failed page is asked for again only after the page itself loads again, not on every frame.
            self.more_failed = failed;
            self.art.tiles =
                swiftly_vm::poster_tiles(&vm.part().titles, &l.client, l.locale.clone());
            return;
        }
        if l.rx.is_some() || self.more_failed {
            return;
        }
        if let Some((_, id)) = seen
            && let Some(since) = vm.title_visible(&id)
        {
            l.more = crate::live_person::start_more(&l.core, &l.account, &l.id, since)
                .map(|rx| (since, rx));
            if l.more.is_none() {
                vm.page_loaded(since, None);
                self.more_failed = true;
            }
        }
    }

    /// Runs the Seerr timers and replies; hands the person's filmography to the model once it came.
    fn poll_flow(&mut self) {
        let Some(f) = self.flow.as_mut() else { return };
        f.poll(std::time::Instant::now());
        if self.kind != Kind::Person || self.films_applied {
            return;
        }
        let (Some(films), Some(vm)) = (f.films(), self.person.as_mut()) else {
            return;
        };
        self.films_applied = true;
        let hits: Vec<swiftly_vm::RequestableHit> = films
            .iter()
            .map(|h| swiftly_vm::RequestableHit {
                id: h.id.to_string(),
                title: h.title.clone(),
                already_present: h.state.already_present(),
            })
            .collect();
        vm.seerr_loaded(&hits);
    }

    /// The Seerr title that was tapped (a search tile, a suggestion, a request of the person page), once.
    pub fn take_seerr(&mut self) -> Option<SeerrHit> {
        self.seerr_tapped.take()
    }

    /// The cast tile of a Seerr title page that was tapped, once: the person page opens over the title.
    pub fn take_person(&mut self) -> Option<PersonTap> {
        self.person_tapped.take()
    }

    /// The Seerr title page over `flow`, which is asked for the detail of `hit` at once.
    #[cfg(test)]
    pub(crate) fn seerr_over(
        env: Env,
        cx: Cx,
        mut flow: crate::seerr_flow::Flow,
        hit: SeerrHit,
    ) -> PageScreen {
        let mut s = PageScreen::new(env, cx, Kind::SeerrDetail, Scenario::Loading);
        s.seerr = None;
        flow.open(hit);
        s.flow = Some(flow);
        s.refresh();
        s
    }

    /// The title tile that was tapped on a live person page, once.
    pub fn take_tile(&mut self) -> Option<Tile> {
        self.tapped.take().or_else(|| self.own_tapped.take())
    }

    /// Whether a live load is still out.
    pub fn loading(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| l.rx.is_some() || l.more.is_some())
    }

    #[allow(clippy::too_many_arguments)]
    fn body(
        kind: Kind,
        person: &Option<PersonVm>,
        playlist: &Option<PlaylistVm>,
        seerr: Option<&SeerrVm>,
        grid: &(String, Vec<Tile>, bool, bool),
        art: &PersonArt,
        live: bool,
        count: Option<usize>,
        shelf: Option<(Pills, EmptyNote)>,
        parts: Vec<SeerrTileCard>,
    ) -> Body {
        // The number of titles of a grid page, once there are titles; the demo page counts its own.
        let count = if live { count } else { Some(grid.1.len()) }
            .filter(|n| *n > 0 && !grid.1.is_empty() && !grid.2 && !grid.3);
        match kind {
            Kind::Person => Body::Person(
                person
                    .as_ref()
                    .map(|v| v.part().clone())
                    .unwrap_or_else(|| unreachable!("person page without model")),
                Box::new(PersonArt {
                    requests: parts,
                    ..art.clone()
                }),
            ),
            Kind::Playlist => {
                let part = playlist
                    .as_ref()
                    .map(|v| v.part().clone())
                    .unwrap_or_else(|| unreachable!("playlist page without model"));
                // The loaded tiles carry picture, mark and progress; the demo page has only the entries.
                let tiles = part
                    .shown
                    .iter()
                    .map(|i| {
                        let loaded = art.tiles.iter().find(|t| t.id == i.id);
                        loaded.cloned().unwrap_or_else(|| tile_of(i))
                    })
                    .collect();
                Body::Playlist(part, tiles)
            }
            Kind::Genre => Body::Grid {
                name: grid.0.clone(),
                tiles: grid.1.clone(),
                parts: Vec::new(),
                loading: grid.2,
                failed: grid.3,
                count,
                pills: None,
                empty: None,
            },
            Kind::Collection => Body::Grid {
                name: grid.0.clone(),
                tiles: grid.1.clone(),
                parts,
                loading: grid.2,
                failed: grid.3,
                count,
                // The pills of the scripted page do nothing; a live page's pills are its shelf's.
                pills: match &shelf {
                    Some((p, _)) => Some(p.clone()),
                    None => (!live).then(|| Pills {
                        filter: swiftly_l10n::tr("Alle").into(),
                        sort: swiftly_l10n::tr("Jahr").into(),
                    }),
                },
                empty: Some(shelf.map_or_else(
                    || {
                        (
                            swiftly_l10n::tr("Hier ist noch nichts").into(),
                            swiftly_l10n::tr(
                                "Sobald in dieser Sammlung etwas liegt, taucht es hier auf.",
                            )
                            .into(),
                            None,
                        )
                    },
                    |(_, e)| e,
                )),
            },
            Kind::SeerrSearch => Body::Discover(
                seerr
                    .map(|v| v.discover().clone())
                    .unwrap_or_else(|| unreachable!("seerr page without model")),
            ),
            Kind::SeerrTitle | Kind::Requests | Kind::SeerrAdmin => Body::Grid {
                name: String::new(),
                tiles: Vec::new(),
                parts: Vec::new(),
                loading: true,
                failed: false,
                count: None,
                pills: None,
                empty: None,
            },
            Kind::SeerrDetail => seerr.and_then(|v| v.page().cloned()).map_or_else(
                || {
                    Body::Discover(
                        seerr
                            .map(|v| v.discover().clone())
                            .unwrap_or_else(|| unreachable!()),
                    )
                },
                |p| Body::Seerr(Box::new(p)),
            ),
        }
    }

    fn refresh(&mut self) {
        self.poll_live();
        self.poll_more_titles();
        self.poll_flow();
        self.poll_playlist();
        self.poll_genre();
        self.poll_shelf();
        // `InTravel` (the library page's hold, `detail_screen.rs`): a Seerr title's or a collection's answer lands only when the push has
        // settled, so the page is not rebuilt in the middle of the slide. `seen` stays behind, which keeps the page busy
        // until the answer is drawn.
        if self.host.depth() > 1 && self.host.covers() {
            self.settled_once = true;
        }
        let in_travel = matches!(
            self.kind,
            Kind::SeerrTitle | Kind::SeerrDetail | Kind::Collection
        ) && self.host.depth() > 1
            && !self.host.covers()
            && !self.settled_once;
        if in_travel {
            return;
        }
        let parts = self.shown_parts();
        let strip = self.poll_strip();
        let side_body = self.side_body();
        let seen = self.side.as_ref().map(|s| s.desk.changed());
        if let (Some(side), Some(c)) = (self.side.as_mut(), seen) {
            side.seen = c;
        }
        let d = Data {
            body: side_body.unwrap_or_else(|| {
                Self::body(
                    self.kind,
                    &self.person,
                    &self.playlist,
                    self.flow
                        .as_ref()
                        .map(crate::seerr_flow::Flow::vm)
                        .or(self.seerr.as_ref()),
                    &self.grid,
                    &self.art,
                    self.genre.is_some() || self.shelf.is_some(),
                    self.grid_count(),
                    self.shelf_view(),
                    parts,
                )
            }),
            strip,
            address: self
                .flow
                .as_ref()
                .map(crate::seerr_flow::Flow::address)
                .unwrap_or_default(),
            embedded: self.embedded,
        };
        self.place_sheet();
        self.waits = seerr_views::list_waits(&d.body);
        self.host.set_data(d);
        self.host.sync();
    }

    /// Notes the click a sheet was opened with; the box stays there whatever is clicked in it.
    fn place_sheet(&mut self) {
        let front = self.side.as_ref().and_then(|s| {
            s.title
                .as_ref()
                .filter(|t| t.info().sheet.phase != swiftly_vm::SheetPhase::Closed)
                .map(|_| "request".to_owned())
                .or_else(|| s.admin.front())
        });
        let over = self.side.as_ref().is_some_and(|s| s.admin.page_over());
        if over != self.host.sx.page_over.is_some() {
            self.host.sx.page_over = over.then_some(0);
        }
        if front != self.front {
            self.host.sx.sheet_at = front.is_some().then_some(self.click);
            self.host.sx.sheet_pick = None;
            self.front = front;
        }
    }

    /// Closes what lies over the page (Escape, Back): a choice over the sheet, the sheet, the keyboard of the reply field,
    /// then a card of the administrator's page. Returns whether there was one.
    pub(crate) fn close_front(&mut self) -> bool {
        if self.host.sx.sheet_pick.take().is_some() || self.host.sx.season_pick.take().is_some() {
            return true;
        }
        let Some(side) = self.side.as_ref() else {
            return false;
        };
        if let Some(t) = side.title.as_ref()
            && t.info().sheet.phase != swiftly_vm::SheetPhase::Closed
        {
            let _ = t.close_sheet();
            return true;
        }
        if self.wants_text() {
            // Esc first takes the keyboard from the reply field.
            side.admin.blur();
            return true;
        }
        matches!(self.kind, Kind::SeerrAdmin | Kind::Requests) && side.admin.close_front(&side.desk)
    }

    /// Marks the page as the root of a sidebar section ("Anfragen"): the window's top row stands over it.
    pub fn set_root(&mut self, on: bool) {
        self.root = on;
        // The rails over the list (`MacRequestsPlace`): the last visit's, then the live read.
        if on && let Some(side) = self.side.as_ref() {
            side.desk.load_discover();
        }
        // requests_live prepared the management body before the host knew this was
        // a sidebar root. Replace that body before push captures the first frame.
        self.refresh();
    }

    /// Makes the page a column of another screen (the profile place's "Verwaltung", Catalyst `ManagementHubView`): it has
    /// no top bar and no ground, and it stands at once, with no slide. The host gives it the column's size
    /// (`set_env`) and shifts what it draws.
    #[must_use]
    pub fn embedded(mut self) -> Self {
        self.embedded = true;
        // Pushed far in the past: the slide has settled when the first frame is drawn.
        self.host.push(-1.0e7);
        self.refresh();
        self
    }

    /// An opened request or report covers its whole column, the place's X with it: it draws one of its own there.
    pub(crate) fn covers_column(&self) -> bool {
        self.embedded && self.side.as_ref().is_some_and(|s| s.admin.page_over())
    }

    /// The X of an opened request or report was pressed, once: the place closes.
    pub(crate) fn take_place_close(&mut self) -> bool {
        self.side
            .as_mut()
            .is_some_and(|s| std::mem::take(&mut s.want_close))
    }

    /// Whether the page is a column of another screen.
    pub fn is_embedded(&self) -> bool {
        self.embedded
    }

    /// Whether the page is the root of a sidebar section.
    pub fn is_root(&self) -> bool {
        self.root
    }

    /// The page kind.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The name of the page as the window and a screen reader give it, by the Mac's routes (`person`, `genre`,
    /// `collection`, `playlist`, `seerrTitle`): a person page is "Person", not a nameless "Seite".
    pub fn window_title(&self) -> &'static str {
        match self.kind {
            Kind::Person => swiftly_l10n::tr("Person"),
            Kind::Playlist => swiftly_l10n::tr("Playlist"),
            Kind::Genre => swiftly_l10n::tr("Genre"),
            Kind::Collection => swiftly_l10n::tr("Sammlung"),
            Kind::SeerrSearch => swiftly_l10n::tr("Anfragen"),
            Kind::SeerrDetail | Kind::SeerrTitle => swiftly_l10n::tr("Anfrage"),
            Kind::Requests if self.root => swiftly_l10n::tr("Anfragen (Bereich)"),
            Kind::Requests => swiftly_l10n::tr("Meine Anfragen"),
            Kind::SeerrAdmin => swiftly_l10n::tr("Verwaltung"),
        }
    }

    /// What the UI asked of the host, as readable lines for tests.
    pub fn log(&self) -> &[String] {
        &self.log
    }

    /// The play request of the last press ("Abspielen" of a playlist), once.
    pub fn take_play(&mut self) -> Option<crate::live_play::PlayRequest> {
        self.play_req.take()
    }

    /// The Seerr model (tests send intents through it).
    pub fn seerr(&mut self) -> Option<&mut SeerrVm> {
        self.seerr.as_mut()
    }

    /// Whether the page is pushed.
    pub fn is_open(&self) -> bool {
        self.host.depth() > 1
    }

    /// Whether the page is fully in.
    pub fn covers(&self) -> bool {
        self.host.covers()
    }

    /// The page below while this one slides (offset, dim).
    pub fn below(&self) -> Option<(f32, f32)> {
        self.host.below()
    }

    /// Opens a sidebar root in place. Drill-down pages use the normal navigation transition.
    pub fn open(&mut self, now: f64) {
        self.host
            .push(if self.is_root() { now - 10_000.0 } else { now });
    }

    /// Back (Esc): closes the open panel or season list first (the Mac closes only the popover), then pops the page.
    pub fn back(&mut self, now: f64) -> bool {
        let sheet = self
            .flow
            .as_ref()
            .and_then(|f| f.vm().page())
            .is_some_and(|p| p.sheet_open);
        if self.close_front() {
            return true;
        }
        if self.host.sx.menu.is_open() || sheet {
            let _ = self.nav_key(swiftly_ui::NavKey::Escape, true, now);
            return true;
        }
        self.host
            .pop(if self.is_root() { now - 10_000.0 } else { now })
    }

    fn effects(&mut self, fx: Vec<SeerrEffect>) {
        for e in fx {
            match e {
                SeerrEffect::Ask { .. } => {
                    if let Some(v) = self.seerr.as_mut() {
                        let _ = v.handle(SeerrIntent::Asked(None));
                    }
                }
                other => self.log.push(format!("seerr {other:?}")),
            }
        }
    }

    /// The Seerr title behind a tapped tile key: `seerr:N` (search block), `similar:N` (suggestions on a Seerr page)
    /// or `part:N` (a collection's missing parts, the person page's Seerr row).
    fn seerr_tile_at(&self, a: &Action) -> Option<SeerrHit> {
        let pick = |prefix: &str, tiles: &[SeerrTile]| {
            tiles
                .iter()
                .enumerate()
                .find(|(i, _)| *a == Action::from(format!("{prefix}:{i}").as_str()))
                .map(|(_, t)| t.hit.clone())
        };
        let part =
            |(i, _): &(usize, &SeerrTileCard)| *a == Action::from(format!("part:{i}").as_str());
        if let Some((_, card)) = self.parts.iter().enumerate().find(part) {
            return Some(seerr_views::hit_of(card));
        }
        let vm = self.flow.as_ref()?.vm();
        pick("seerr", &vm.discover().tiles)
            .or_else(|| vm.page().and_then(|p| pick("similar", &p.similar)))
    }

    /// The season number behind a tapped season row of the request list.
    fn season_at(&self, a: &Action) -> Option<i64> {
        self.flow
            .as_ref()?
            .vm()
            .page()?
            .seasons
            .iter()
            .find(|r| *a == Action::from(format!("season:{}", r.number).as_str()))
            .map(|r| r.number)
    }

    /// The pointer rested on a grid tile: nothing opens, and an open menu stays.
    fn tile_rested(&self, a: &Action) -> bool {
        let is = |id: &str| *a == Action::from(format!("rest:{id}").as_str());
        self.grid.1.iter().any(|t| is(&t.row_key))
            || (0..self.parts.len()).any(|i| is(&format!("part:{i}")))
            || self.art.tiles.iter().any(|t| is(&t.row_key))
            || self
                .playlist
                .as_ref()
                .is_some_and(|v| v.part().shown.iter().any(|i| is(&i.id)))
    }

    /// The tile menu of a genre, collection, playlist or person (the Mac's `.tileMenu`): a
    /// right click on a tile (`menu:<id>`) opens the title page's entries at the pointer, a row (`tmenu:<i>`) or a device
    /// (`tdev:<i>`) of it carries one out through `tile_menu::run`. True when the action was one of these.
    fn tile_menu_tap(&mut self, a: &Action) -> bool {
        use crate::tile_menu::Entry;
        let form = crate::home::Form::of(self.host.ui().env().idiom);
        if form != crate::home::Form::Desktop
            || !matches!(
                self.kind,
                Kind::Genre | Kind::Collection | Kind::Playlist | Kind::Person
            )
        {
            return false;
        }
        // The grids draw the library's tile, whose right click is `menu:<id>`. A playlist's entries and the demo person's titles are the model's items.
        let shown: Vec<Tile> = self
            .playlist
            .as_ref()
            .map(|v| v.part().shown.iter())
            .into_iter()
            .flatten()
            .chain(
                self.person
                    .as_ref()
                    .map(|v| v.part().titles.iter())
                    .into_iter()
                    .flatten(),
            )
            .map(tile_of)
            .collect();
        let opened = self
            .art
            .tiles
            .iter()
            .chain(self.grid.1.iter())
            .chain(shown.iter())
            .find(|t| *a == Action::from(format!("menu:{}", t.row_key).as_str()))
            .cloned();
        if let Some(tile) = opened {
            let mcx = crate::tile_menu::context_for(Some(&tile));
            let items = crate::tile_menu::pop_items(form, &mcx, Some(&tile));
            if !items.is_empty() {
                let p = self.host.pointer;
                self.host
                    .sx
                    .menu
                    .open(items, Anchor::Pointer(Point::new(p.0, p.1)), 0.0, false);
                self.menu_tile = Some(tile);
            }
            return true;
        }
        let Some(tile) = self.menu_tile.clone() else {
            return false;
        };
        let mcx = crate::tile_menu::context_for(Some(&tile));
        for (i, (device, _)) in mcx.host.play_on.iter().enumerate() {
            if *a == Action::from(format!("tdev:{i}").as_str()) {
                self.host.sx.menu.close();
                self.requests.push(swiftly_vm::TileRequest::PlayOn {
                    id: tile.id.clone(),
                    device: device.clone(),
                });
                return true;
            }
        }
        for (i, e) in crate::tile_menu::entries(form, &mcx, Some(&tile))
            .into_iter()
            .enumerate()
        {
            if *a != Action::from(format!("tmenu:{i}").as_str()) {
                continue;
            }
            self.host.sx.menu.close();
            match e {
                Entry::Load if crate::live::current().is_some() => {
                    crate::desk::request_download(&tile.id);
                }
                Entry::PlayOn => {
                    // The devices as the next list at the same spot.
                    let rows = crate::desk::device_menu(&mcx.host.play_on, "tdev:");
                    let p = self.host.pointer;
                    self.host
                        .sx
                        .menu
                        .open(rows, Anchor::Pointer(Point::new(p.0, p.1)), 0.0, false);
                }
                Entry::Together => self.requests.push(swiftly_vm::TileRequest::Together {
                    id: tile.id.clone(),
                }),
                other => match crate::tile_menu::run(&other, &tile, &mcx) {
                    crate::tile_menu::Outcome::Play(req) => {
                        self.log.push(format!("play {}", tile.id));
                        self.play_req = Some(req);
                    }
                    crate::tile_menu::Outcome::Open => {
                        self.log.push(format!("open {}", tile.id));
                        self.tapped = Some(tile.clone());
                    }
                    crate::tile_menu::Outcome::Wrote => {
                        self.log.push(format!("menu {other:?} {}", tile.id));
                    }
                    crate::tile_menu::Outcome::Nothing => {}
                },
            }
            return true;
        }
        false
    }

    /// Host requests of the tile menu ("Abspielen auf \u{2026}", "Gemeinsam schauen") since the last call.
    pub fn take_requests(&mut self) -> Vec<swiftly_vm::TileRequest> {
        std::mem::take(&mut self.requests)
    }

    fn drain(&mut self, now: f64) {
        for a in self.host.drain(now) {
            let is = |s: &str| a == Action::from(s);
            if a == popover::DISMISS {
                self.host.sx.menu.close();
            } else if is("bio-toggle") {
                if let Some(v) = self.person.as_mut() {
                    v.toggle_biography();
                }
            } else if is("play") && self.kind == Kind::Playlist {
                if let Some(first) = self.playlist.as_ref().and_then(|v| v.start()) {
                    self.play_req = Some(crate::live_play::PlayRequest {
                        item_id: first.id.clone(),
                        since: 0.0,
                        source_id: None,
                    });
                    self.log.push(format!("play {}", first.id));
                }
            } else if self.tile_rested(&a) || self.tile_menu_tap(&a) || self.side_tap(&a) {
            } else if is("seasons-close") {
                // A click beside the floating season list closes it (the Mac's catcher layer).
                if let Some(f) = self.flow.as_mut() {
                    f.send(SeerrIntent::CloseSheet);
                }
            } else if self.kind == Kind::SeerrDetail
                && self.flow.is_some()
                && (is("press") || is("confirm-seasons") || self.season_at(&a).is_some())
            {
                self.roll += 1;
                let roll = self.roll;
                let season = self.season_at(&a);
                if let Some(f) = self.flow.as_mut() {
                    let asking = f
                        .vm()
                        .page()
                        .is_some_and(|p| p.sheet_open && p.hit.is_series());
                    if is("press") && asking {
                        // The Mac's `pressed`: with the list open the button asks with the ticked seasons.
                        f.send(SeerrIntent::ConfirmSeasons);
                    } else if is("press") {
                        f.send(SeerrIntent::Press { roll });
                    } else if is("confirm-seasons") {
                        f.send(SeerrIntent::ConfirmSeasons);
                    } else if let Some(n) = season {
                        f.send(SeerrIntent::ToggleSeason(n));
                    }
                }
            } else if let Some(hit) = self.seerr_tile_at(&a) {
                self.seerr_tapped = Some(hit);
            } else if is("press") {
                self.roll += 1;
                let fx = self
                    .seerr
                    .as_mut()
                    .map(|v| v.handle(SeerrIntent::Press { roll: self.roll }))
                    .unwrap_or_default();
                self.effects(fx);
            } else if is("pill:filter") || is("pill:sort") {
                let sort = is("pill:sort");
                let key = if sort { "sort" } else { "filter" };
                let (names, now_at): (Vec<&str>, usize) = match (&self.shelf, sort) {
                    // The live page's sort menu is the library's (below).
                    (Some(_), true) => (Vec::new(), 0),
                    (Some(sh), false) => {
                        let st = sh.vm.status();
                        let offered = collection_filters(sh.art.as_deref());
                        (
                            offered.iter().map(|(_, l)| *l).collect(),
                            offered
                                .iter()
                                .position(|(g, _)| *g == st.filter)
                                .unwrap_or(0),
                        )
                    }
                    (None, true) => (
                        vec![
                            swiftly_l10n::tr("Name"),
                            swiftly_l10n::tr("Zuletzt"),
                            swiftly_l10n::tr("Bewertung"),
                            swiftly_l10n::tr("Jahr"),
                        ],
                        0,
                    ),
                    (None, false) => (
                        vec![
                            swiftly_l10n::tr("Alle"),
                            swiftly_l10n::tr("Angefangen"),
                            swiftly_l10n::tr("Merkliste"),
                            swiftly_l10n::tr("Ungesehen"),
                        ],
                        0,
                    ),
                };
                let items = names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| {
                        MenuEntry::Item(
                            MenuItem::new(Action::from(format!("{key}:{i}").as_str()), *n)
                                .checked(i == now_at),
                        )
                    })
                    .collect();
                let items = match &self.shelf {
                    Some(sh) if sort => {
                        crate::library_screen::sort_menu(&sh.vm.status(), "sort:", "turn:")
                    }
                    _ => items,
                };
                let title = if sort {
                    swiftly_l10n::tr("Sortieren")
                } else {
                    swiftly_l10n::tr("Filtern")
                };
                let at = swiftly_layout::Point::new(self.click.0, self.click.1);
                self.host.sx.menu.open_boxed(items, title, at);
            } else if let Some(sh) = self.shelf.as_ref().filter(|sh| {
                is("reset-filter")
                    || is("turn:0")
                    || is("turn:1")
                    || (0..crate::library_screen::SORTINGS.len()).any(|i| is(&format!("sort:{i}")))
                    || (0..collection_filters(sh.art.as_deref()).len())
                        .any(|i| is(&format!("filter:{i}")))
            }) {
                // A pick in a pill's list: the shelf reloads, the list closes.
                if is("reset-filter") {
                    sh.vm.send(LibraryIntent::SetFilter {
                        filter: LibraryFilter::All,
                    });
                }
                for descending in [false, true] {
                    if is(&format!("turn:{}", u8::from(descending))) {
                        sh.vm.send(LibraryIntent::SetDescending { descending });
                    }
                }
                for (i, (sorting, _)) in crate::library_screen::SORTINGS.iter().enumerate() {
                    if is(&format!("sort:{i}")) {
                        sh.vm.send(LibraryIntent::SetSorting { sorting: *sorting });
                    }
                }
                for (i, (filter, _)) in collection_filters(sh.art.as_deref())
                    .into_iter()
                    .enumerate()
                {
                    if is(&format!("filter:{i}")) {
                        sh.vm.send(LibraryIntent::SetFilter { filter });
                    }
                }
                self.host.sx.menu.close();
                self.host.ui().jump_first_scroll(Axis::Vertical, 0.0);
            } else if let Some(t) = self
                .art
                .tiles
                .iter()
                .find(|t| is(&format!("tile:{}", t.row_key)))
            {
                self.tapped = Some(t.clone());
            } else if is(crate::home::SWITCH) {
                crate::desk::request_switch_server();
            } else if let (true, Some(l)) =
                (is("retry") || is("refresh"), self.playlist_live.as_mut())
            {
                l.load();
            } else if let (true, Some(g)) = (is("retry"), self.genre.as_mut()) {
                self.grid.2 = true;
                self.grid.3 = false;
                g.reload();
            } else if (is("retry") || is("refresh")) && self.shelf.is_some() {
                if let Some(sh) = &self.shelf {
                    sh.vm.send(LibraryIntent::Load);
                }
            } else if (is("retry") || is("refresh")) && self.kind == Kind::SeerrDetail {
                // The Mac's `DisturbHint(retry: load)` over Seerr: ask for the detail again.
                let hit = self
                    .flow
                    .as_ref()
                    .and_then(|f| f.vm().page().map(|p| p.hit.clone()));
                if let (Some(f), Some(hit)) = (self.flow.as_mut(), hit) {
                    f.open(hit);
                }
            } else if is("retry") || is("refresh") {
                self.log.push("retry".into());
                self.films_applied = false;
                // A live person page asks the server again.
                if let Some(l) = self.live.as_mut() {
                    l.rx = l.ask(self.person.as_ref());
                }
            } else {
                self.log.push(format!("tap {}", a.0));
                self.host.sx.menu.close();
            }
        }
        self.refresh();
    }

    /// Arrow, Enter or Esc: a menu takes them first; Esc goes back.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if self.host.sx.menu.is_open() {
            if down && let Some(k) = menu_key(key) {
                if let popover::MenuOutcome::Activate(a) = self.host.sx.menu.key(k, now) {
                    self.host.injected.push(a);
                }
                self.drain(now);
            }
            return swiftly_ui::Outcome::None;
        }
        let out = self.host.ui().nav_key(key, down, now);
        if out == swiftly_ui::Outcome::Back(swiftly_ui::BackOutcome::Pop) {
            // Esc closes the season list first (the Mac's catcher layer), then goes back.
            let sheet = self
                .flow
                .as_ref()
                .and_then(|f| f.vm().page())
                .is_some_and(|p| p.sheet_open);
            if let (true, Some(f)) = (sheet, self.flow.as_mut()) {
                f.send(SeerrIntent::CloseSheet);
            } else if !self.close_front() {
                self.host.pop(now);
            }
        }
        self.drain(now);
        out
    }

    /// The text area of the field with the keyboard (`[x, y, w, h]`), for the pointer.
    pub(crate) fn field_area(&self) -> Option<[f32; 4]> {
        self.host.frame_of(swiftly_ui::field::CONTENT_KEY)
    }

    /// A finger or click goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.host.now = now;
        if self.strip_touch(x, y) {
            return;
        }
        self.click = (x, y);
        self.host.ui().touch_down(x, y, now);
        self.drain(now);
    }

    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        if self.strip.is_touched() {
            self.host.now = now;
            self.strip_touch(x, y);
            return;
        }
        self.host.ui().touch_move(x, y, now);
        self.drain(now);
    }

    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        if self.strip.release(now) {
            return;
        }
        self.host.ui().touch_up(x, y, now);
        self.drain(now);
    }

    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        let _ = self.strip.release(now);
        self.host.ui().touch_cancel(now);
        self.drain(now);
    }

    /// What a screen reader gets for this page.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.host.a11y_nodes()
    }

    /// The pointer moved.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().pointer_move(x, y, now);
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.host.ui().pointer_leave(now);
    }

    /// A right click.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let took = self.host.ui().secondary_click(x, y, now);
        self.drain(now);
        took
    }

    /// The menu key and Shift+F10: the menu of the tile that has the keyboard focus, its first row highlighted. False when
    /// nothing opened.
    pub fn open_menu_at_focus(&mut self, now: f64) -> bool {
        if self.host.sx.menu.is_open() || !self.host.ui().secondary_at_focus(now) {
            return false;
        }
        self.drain(now);
        if !self.host.sx.menu.is_open() {
            return false;
        }
        let _ = self.host.sx.menu.key(popover::MenuKey::Down, now);
        true
    }

    /// A mouse wheel step.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        self.host.ui().wheel_scroll(x, y, dx, dy, now)
    }

    /// The cursor the node under the pointer asks for.
    pub fn cursor(&mut self) -> swiftly_ui::Cursor {
        self.host.ui().cursor()
    }

    /// The tooltip to draw at `now`.
    pub fn visible_tooltip(&mut self, now: f64) -> Option<(String, Rect)> {
        self.host.ui().visible_tooltip(now)
    }

    /// An anchored panel is open.
    pub fn menu_open(&mut self) -> bool {
        self.host.sx.menu.is_open()
    }

    /// Shows the real pictures of the server through `hub`.
    #[must_use]
    pub fn with_images(self, hub: Rc<crate::hub::ImageHub>) -> Self {
        crate::hub::HubSlotExt::attach(&self.host.hub, hub);
        self
    }

    /// One frame at `now` ms.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        if let Some(still)=self.guest_still.as_mut(){
            self.art.guest_portrait=still.poll(self.host.cx(),now/1000.0,true).map(|(id,_)|id);
        }
        if let Some(side) = self.side.as_ref() {
            side.admin.set_now(now);
        }
        self.refresh();
        let waits = self.waits && self.side_busy();
        let ring = seerr_views::ring_turn(&mut self.waits_since, waits, now);
        if self.host.sx.ring != ring {
            self.host.sx.ring = ring;
            self.host.sync();
        }
        let r = self.host.frame_list(now);
        self.drain(now);
        (
            r.0,
            r.1 || self.loading()
                || self.guest_still.as_ref().is_some_and(|s|s.moving(now/1000.0))
                || self.flow.as_ref().is_some_and(|f| f.busy())
                || self.side_busy()
                || self.shelf_busy(),
        )
    }

    /// Whether the page still comes or goes. Not [`Self::wants_frame`]: that also waits for every picture that loads
    /// anywhere in the window, and a page that has left would stay in front, unseen, and take the clicks.
    pub fn slides(&self) -> bool {
        self.host.slides()
    }

    /// An animation needs another frame.
    pub fn wants_frame(&self) -> bool {
        self.host.wants_frame()
            || self.guest_still.as_ref().is_some_and(|s|s.moving(self.host.now/1000.0))
            || self.flow.as_ref().is_some_and(|f| f.busy())
            || self.side_busy()
            || self.shelf_busy()
    }

    /// A jump of the letter strip waits for its page, Seerr's parts are still out, or the grid was just drawn (or moved)
    /// and the strip beside it is not placed yet.
    fn shelf_busy(&self) -> bool {
        let placed = match (self.grid_begins(), self.grid_top) {
            (Some(now), Some(then)) => (now - then).abs() < 0.5,
            (now, then) => now.is_none() && then.is_none(),
        };
        self.strip.waits() || self.parts_out.is_some() || !placed
    }

    /// The next moment (ms, app clock) the page changes without an event: the reply field's caret toggles.
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        self.side.as_ref().and_then(|s| s.admin.next_wake(now))
    }

    /// Whether typed text goes into a field of this page (the reply under an open problem).
    pub fn wants_text(&self) -> bool {
        self.kind == Kind::SeerrAdmin && self.side.as_ref().is_some_and(|s| s.admin.wants_text())
    }

    /// One text-input event for the page's field (typing, caret keys, clipboard, undo, composition; Return sends).
    pub fn text_event(&mut self, ev: &swiftly_text::TextInputEvent) -> bool {
        let Some(side) = self.side.as_ref() else {
            return false;
        };
        let took = side.admin.edit(&side.desk, ev);
        if took {
            self.refresh();
        }
        took
    }

    /// What the input method needs over the page's field: open while it has the keyboard (no caret rectangle yet, the
    /// candidate window sits at the window's default place).
    pub fn ime_state(&self) -> crate::ime::ImeState {
        crate::ime::ImeState {
            allowed: self.wants_text(),
            password: false,
            area: None,
        }
    }

    /// The text written in the page's field (tests).
    pub fn field_text(&self) -> String {
        self.side
            .as_ref()
            .map(|s| s.admin.reply_text())
            .unwrap_or_default()
    }

    /// A new window size or scale.
    pub fn set_env(&mut self, env: Env) {
        self.host.set_env(env);
    }

    /// Scrolling by this table instead of the running OS's (goldens that must not depend on the platform).
    pub fn set_scroll_tuning(&mut self, t: swiftly_motion::ScrollTuning) {
        self.host.ui().set_scroll_tuning(t);
    }

    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &DrawList) -> RgbaImage {
        self.host.render(list)
    }

    /// Scroll offsets of all scroll views.
    pub fn scroll_offsets(&mut self) -> Vec<f64> {
        self.host.ui().scroll_offsets()
    }

    /// The frame of a keyed node, for tests.
    pub fn frame_of(&mut self, key: &str) -> Option<Point> {
        self.host.ui().frame_of(key).map(|f| Point::new(f[0], f[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seerr_flow::tests::{Script, hit};
    use crate::seerr_flow::{Backend, Flow};
    use std::sync::Arc;

    /// A title marked as watched while the person page still loads: the page kept the old mark.
    #[test]
    fn a_change_during_a_load_is_read_after_it() {
        let mut seen = 4;
        assert!(!reload_due(4, &mut seen, false), "nothing changed");
        assert!(!reload_due(5, &mut seen, true), "a load is on its way");
        assert!(reload_due(5, &mut seen, false), "and now its turn");
        assert!(!reload_due(5, &mut seen, false), "once");
    }

    fn series_detail() -> SeerrDetail {
        SeerrDetail {
            description: Some("Eine Serie.".into()),
            genres: vec!["Drama".into()],
            runtime: None,
            rating: Some(7.5),
            seasons: (1..=2)
                .map(|n| SeerrSeason {
                    number: n,
                    episodes: 8,
                    state: SeerrState::Opened,
                })
                .collect(),
            cast: vec![SeerrPerson {
                id: 1,
                name: "Mara Brandt".into(),
                role: None,
                image_path: Some("/p.jpg".into()),
            }],
            similar_one: vec![hit(9, SeerrState::Opened)],
            state: Some(SeerrState::Opened),
        }
    }

    fn page(detail: Option<SeerrDetail>) -> (PageScreen, Arc<Script>) {
        let script = Arc::new(Script {
            detail,
            ..Script::default()
        });
        let backend = Arc::clone(&script) as Arc<dyn Backend>;
        let flow = Flow::new(backend, Locale::parse("de"));
        let mut tv = hit(5, SeerrState::Opened);
        tv.art = "tv".into();
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let cx = Cx::deterministic();
        (PageScreen::seerr_over(env, cx, flow, tv), script)
    }

    fn tap(s: &mut PageScreen, key: &str) {
        s.host.injected.push(Action::from(key));
        s.drain(0.0);
        s.refresh();
    }

    #[test]
    fn the_seerr_page_loads_its_detail_and_a_series_asks_for_seasons_first() {
        let (mut s, script) = page(Some(series_detail()));
        s.refresh();
        assert_eq!(*script.calls.lock().unwrap(), vec!["detail tv 5"]);
        let part = s.flow.as_ref().and_then(|f| f.vm().page()).cloned();
        assert!(
            part.as_ref()
                .is_some_and(|p| p.can_request && !p.sheet_open)
        );
        tap(&mut s, "press");
        assert!(
            s.flow
                .as_ref()
                .and_then(|f| f.vm().page())
                .is_some_and(|p| p.sheet_open)
        );
        tap(&mut s, "season:2");
        // The Mac's `pressed`: the request button itself asks with the ticked seasons while the list is open.
        tap(&mut s, "press");
        s.flow.as_mut().map(|f| f.poll(std::time::Instant::now()));
        let calls = script.calls.lock().unwrap().clone();
        assert!(calls.iter().any(|c| c == "ask tv 5 Some([2])"), "{calls:?}");
    }

    #[test]
    fn the_season_list_floats_below_the_button_and_a_click_beside_it_closes_it() {
        let (mut s, _) = page(Some(series_detail()));
        s.refresh();
        s.open(0.0);
        let _ = s.frame(0.0);
        // The page arrives as a title page does (`SwiftlyMacZoom`): the button can be pressed once its content is there.
        for t in 0..60 {
            let _ = s.frame(16.0 * f64::from(t));
        }
        assert!(s.host.covers(), "the page is in");
        assert!(s.host.ui().frame_of("season-panel").is_none(), "closed");
        tap(&mut s, "press");
        for t in 60..90 {
            let _ = s.frame(16.0 * f64::from(t));
        }
        let panel = s
            .host
            .ui()
            .frame_of("season-panel")
            .expect("the list shows");
        assert!(
            (panel[1] - 390.0).abs() < 1.0 && (panel[2] - 320.0).abs() < 1.0,
            "below the 182 + 56 button row of the block, 320 wide: {panel:?}"
        );
        assert!(
            s.host.ui().frame_of("seasons-catcher").is_some(),
            "a catcher lies below it"
        );
        tap(&mut s, "seasons-close");
        assert!(
            s.flow
                .as_ref()
                .and_then(|f| f.vm().page())
                .is_some_and(|p| !p.sheet_open),
            "a click beside the list closes it"
        );
    }

    #[test]
    fn a_series_request_button_names_the_step_and_counts_the_ticked_seasons() {
        let (mut s, _) = page(Some(series_detail()));
        s.refresh();
        let label = |s: &PageScreen| {
            let p = s
                .flow
                .as_ref()
                .and_then(|f| f.vm().page())
                .cloned()
                .unwrap();
            request_label(&p)
        };
        let pick = swiftly_l10n::tr("Staffeln w\u{e4}hlen").to_owned();
        assert_eq!(label(&s), pick);
        tap(&mut s, "press");
        assert_eq!(label(&s), pick, "nothing ticked yet");
        tap(&mut s, "season:2");
        assert_eq!(
            label(&s),
            swiftly_l10n::plural("%lld Staffeln anfragen", 1, &[swiftly_l10n::Arg::Int(1)])
        );
    }

    #[test]
    fn a_suggestion_on_the_seerr_page_opens_that_title() {
        let (mut s, _) = page(Some(series_detail()));
        s.refresh();
        tap(&mut s, "similar:0");
        assert_eq!(s.take_seerr().map(|h| h.id), Some(9));
        assert!(s.take_seerr().is_none());
    }

    #[test]
    fn a_failed_detail_names_seerr_and_retry_asks_again() {
        let (mut s, script) = page(None);
        s.refresh();
        assert!(
            s.flow
                .as_ref()
                .and_then(|f| f.vm().page())
                .is_some_and(|p| p.disturbed)
        );
        tap(&mut s, "retry");
        assert_eq!(script.calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn the_persons_request_rail_shows_what_seerr_knows_and_the_own_server_does_not() {
        let script = Arc::new(Script {
            hits: vec![hit(1, SeerrState::Opened), hit(2, SeerrState::Present)],
            ..Script::default()
        });
        let backend = Arc::clone(&script) as Arc<dyn Backend>;
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = PageScreen::new(env, Cx::deterministic(), Kind::Person, Scenario::Loading);
        s.flow = Some(Flow::new(backend, Locale::parse("de")));
        if let Some(f) = s.flow.as_mut() {
            f.ask_films(7);
        }
        s.refresh();
        let kept = &s.person.as_ref().unwrap().part().requestable;
        assert_eq!(kept, &["1"], "present titles stay out");
        // The row shows the core's cards of the person's credits.
        s.parts = demo_parts();
        s.person
            .as_mut()
            .unwrap()
            .loaded(None, Some((Vec::new(), 0)));
        s.refresh();
        tap(&mut s, "part:0");
        assert_eq!(s.take_seerr().map(|h| h.id), Some(9));
    }

    /// A live collection page over a scripted server of 90 films, in the order "By name".
    fn collection_by_name() -> PageScreen {
        let vm = LibraryVm::new(
            Arc::new(crate::net::AppTransport::Mock(crate::browse::transport(
                crate::browse::Scenario::Ready,
                90,
                false,
            ))),
            crate::browse::host(),
            Arc::new(swiftly_library::MemoryKeyValue::new()),
            LibrarySpec {
                source: ShelfSource::new(Some("box"), Some("movies"), true, &[]),
                genre: None,
                remember_name: None,
            },
            Some(crate::browse::account()),
        )
        .expect("a view model");
        vm.send(LibraryIntent::SetSorting {
            sorting: swiftly_library::library_filter::Sorting::Name,
        });
        vm.send(LibraryIntent::Load);
        collection_over(vm)
    }

    /// A live collection page over the list `vm`, which has its first titles.
    fn collection_over(vm: LibraryVm<crate::net::AppTransport>) -> PageScreen {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = PageScreen::new(
            env,
            Cx::deterministic(),
            Kind::Collection,
            Scenario::Loading,
        );
        let started = std::time::Instant::now();
        while vm.grid().tiles.is_empty() {
            assert!(started.elapsed().as_secs() < 10, "the list did not load");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        s.shelf = Some(Shelf {
            vm,
            art: Some("movies".into()),
            end: Default::default(),
            shown: 0,
        });
        s.open(-10_000.0);
        s
    }

    /// Grey tiles stayed at the end of the shelf after "Leere Serien ausblenden" was turned off and on.
    #[test]
    fn a_collection_read_again_in_place_asks_for_its_end_again() {
        use crate::library_screen::tests::{HOLLOW, asks_for_the_end_after_every_reload, list_of};
        let (vm, net) = list_of(&HOLLOW);
        let mut s = collection_over(vm.clone());
        let mut now = 0.0;
        asks_for_the_end_after_every_reload(|| run(&mut s, &mut now, 16.0), &vm, &net);
    }

    #[test]
    fn a_collection_asks_for_a_failed_page_again_after_a_reload_only() {
        use crate::library_screen::tests::{FAILING, asks_again_only_after_a_reload, list_of};
        let (vm, net) = list_of(&FAILING);
        let mut s = collection_over(vm.clone());
        let mut now = 0.0;
        asks_again_only_after_a_reload(|| run(&mut s, &mut now, 16.0), &vm, &net);
    }

    fn run(s: &mut PageScreen, now: &mut f64, ms: f64) {
        let end = *now + ms;
        while *now < end {
            *now += 1000.0 / 60.0;
            let _ = s.frame(*now);
        }
    }

    /// `CollectionView`: the page of a collection has the letter strip of the library (Windows and Linux had none). A press
    /// jumps there, the slide goes on, and an order without letters shows none.
    #[test]
    fn a_collection_by_name_has_the_letter_strip_of_the_library() {
        let mut s = collection_by_name();
        let mut now = 0.0;
        run(&mut s, &mut now, 600.0);
        assert!(!s.shelf_busy(), "the page comes to rest");
        assert!(s.poll_strip().is_some(), "a strip beside 90 titles");
        let top = s.grid_begins().expect("a grid");
        let at = |share: f32| top + (800.0 - 24.0 - top) * share;
        s.touch_down(1264.0, at(0.6), now);
        let lit = s.strip.lit();
        s.touch_up(1264.0, at(0.6), now + 16.0);
        run(&mut s, &mut now, 1500.0);
        let down = s.host.page_offset();
        assert!(down > 100.0, "the jump scrolled ({down})");
        assert!(lit.is_some());
        s.touch_down(1264.0, at(0.6), now);
        s.touch_move(1264.0, at(0.02), now + 16.0);
        s.touch_up(1264.0, at(0.02), now + 32.0);
        run(&mut s, &mut now, 1500.0);
        assert!(s.host.page_offset() < down, "a slide up scrolls back");
        assert!(s.take_tile().is_none(), "the strip opens no title under it");
        if let Some(sh) = &s.shelf {
            sh.vm.send(LibraryIntent::SetSorting {
                sorting: swiftly_library::LibraryState::COLLECTION_PAGE_SORTING,
            });
        }
        run(&mut s, &mut now, 600.0);
        assert!(s.poll_strip().is_none(), "years have no strip");
    }

    /// `CollectionView.seerrCards`: the parts the own server does not have stand after the own ones, a tap opens the Seerr
    /// page, and a filter leaves only the own ones.
    #[test]
    fn a_collection_shows_what_is_missing_from_seerr_after_its_own_titles() {
        let mut s = collection_by_name();
        s.host.set_env(Env::new(
            swiftly_layout::Size::new(1280.0, 9000.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        ));
        s.parts = vec![SeerrTileCard {
            announcement: String::new(),
            art: "movie".into(),
            tmdb: 77,
            title: "Der fehlende Teil".into(),
            year: Some(2024),
            poster: None,
            badge: None,
            media_id: None,
            on_server: false,
        }];
        let mut now = 0.0;
        run(&mut s, &mut now, 1500.0);
        let own = s.grid.1.len();
        let last = s
            .host
            .frame_of(&format!("tile:{}", own - 1))
            .expect("the last own title");
        let part = s
            .host
            .frame_of("part:0")
            .expect("the missing part has a tile");
        assert!(
            part[1] > last[1] + 1.0 || part[0] > last[0],
            "after the own ones: {part:?} and {last:?}"
        );
        assert!((part[2] - last[2]).abs() < 1.0, "as wide as the own ones");
        let (x, y) = (part[0] + 40.0, part[1] + 40.0);
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 60.0);
        run(&mut s, &mut now, 300.0);
        assert_eq!(s.take_seerr().map(|h| h.id), Some(77));
        if let Some(sh) = &s.shelf {
            sh.vm.send(LibraryIntent::SetFilter {
                filter: LibraryFilter::Unwatched,
            });
        }
        run(&mut s, &mut now, 300.0);
        assert!(s.host.frame_of("part:0").is_none(), "only without a filter");
    }

    /// The Seerr tiles of the search page are built only near the window, like the library's grids and the home rails:
    /// an eager grid asks for every picture at once, and each picture that lands rebuilt every tile while scrolling.
    #[test]
    fn seerr_search_tiles_are_built_only_near_the_window() {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let cx = Cx::deterministic();
        let card = |i: i64| swiftly_vm::SeerrTileCard {
            announcement: String::new(),
            art: "movie".into(),
            tmdb: i,
            title: format!("Titel {i}"),
            year: Some(2024),
            poster: None,
            badge: None,
            media_id: None,
            on_server: false,
        };
        let tiles: Vec<swiftly_vm::SeerrTileCard> = (0..60).map(card).collect();
        let rails = swiftly_vm::SeerrDiscoverRails {
            rails: vec![swiftly_vm::SeerrRail {
                id: swiftly_vm::RailId::Trending,
                title: "Im Trend".into(),
                tiles: tiles.clone(),
            }],
            version: 0,
            load: swiftly_vm::ListLoad::Content,
            error: None,
        };
        let (art, icons) = (Art::new(&cx), Icons::new(&cx, env.scale));
        let mut ui = swiftly_ui::Ui::new(
            move |_: &u8, env: &Env, cx: &Cx| {
                let k = Kit {
                    cx,
                    env,
                    lk: look(env),
                    art: &art,
                    icons: &icons,
                    hold_mood: false,
                };
                let mut col = vec![
                    seerr_views::discover_rails(&k, &rails, &Default::default()).expect("one rail"),
                ];
                col.push(seerr_views::seerr_card_grid(&k, &tiles, 6, "seerr-0"));
                Node::scroll(
                    Axis::Vertical,
                    None,
                    Node::vstack(Align::Start, Some(0.0), col),
                )
            },
            0u8,
            env,
            cx,
        );
        let _ = ui.frame(0.0);
        assert!(ui.frame_of("rail-0:0").is_some());
        assert!(
            ui.frame_of("rail-0:59").is_none(),
            "the rail built every tile"
        );
        assert!(ui.frame_of("seerr-0:0").is_some());
        assert!(
            ui.frame_of("seerr-0:59").is_none(),
            "the grid built every row"
        );
    }
}

#[cfg(test)]
mod xray_guest_profile_view_tests {
    use super::*;
    use swiftly_playback::xray::{GuestCredit,GuestProfile};

    #[test]
    fn xray_guest_profile_is_read_only_tv_credits_and_has_no_synthetic_native_person() {
        let env=Env::new(Size::new(1280.0,800.0),1.0,swiftly_ui::Idiom::Desktop);
        let profile=GuestProfile{name:"Guest Actor".into(),birthday:Some("1970-12-01".into()),deathday:None,
            country:Some("United Kingdom".into()),roles:vec!["Character".into()],credits_available:true,
            credits:vec![GuestCredit{show_id:12,name:"Verified Television Credit".into(),premiered:Some("2020-01-01".into())},
                         GuestCredit{show_id:13,name:"Another TV Credit".into(),premiered:None}]};
        let data=GuestProfilePageData{profile,origin:Some("Current Episode".into()),clicked_role:Some("Character".into())};
        let mut p=PageScreen::xray_guest_profile(env,Cx::deterministic(),data,None);
        p.open(0.0);
        for i in 0..60 {let _=p.frame(i as f64*16.7);}
        let (list,_)=p.frame(1000.0);
        assert!(!p.person.as_ref().unwrap().in_library());
        assert!(p.live.is_none() && p.flow.is_none() && p.art.tiles.is_empty());
        assert!(p.host.frame_of("guest-credit-heading").is_some());
        let credit=p.host.frame_of("guest-credit:0").unwrap();
        let year=p.host.frame_of("guest-year:0").unwrap();
        assert!(year[2]>=48.0 && year[0]+year[2]<=credit[0]+credit[2],"retain all four year digits inside the credits row");
        assert!(p.host.frame_of("titles:0").is_none(),"never turn external television credits into native playable library tiles");
        if let Some(path)=std::env::var_os("SWIFTLY_XRAY_GUEST_PROFILE_TEST_PNG") {
            p.host.render(&list).write_png(std::path::Path::new(&path)).unwrap();
        }
    }
}
