//! The Live TV page of the desktop (the sidebar's "Live TV"), after `LiveTVView.gridPage` of today's Mac app: group chips,
//! the quiet status line, the programme grid, and the page's states (loading, empty, hidden, offline, failed) with the
//! sheet of a programme. What the page shows and every word of it is the core's `live_page::page_state`; the shell only lays
//! it out.
//!
//! The core's getters never block, so the page reads them on the UI thread, once per change of the channel list or the
//! guide (their version bells) and once per minute (the "Noch N Min." and "Aktualisiert vor" words), into a [`Snap`].

use crate::forms::{self, Fm};
use crate::home::{fill_frame, ins, rgba, text};
use crate::hub::{HubSlot, HubSlotExt, remote_node};
use crate::live_tv::LiveTv;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment, Axis};
use swiftly_text::TextInputEvent;
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::color;
use swiftly_ui::field::{FieldState, FieldView};
use swiftly_ui::{Action, Cx, Env, Motion, Node, Ui, UiEvent, feel};
use swiftly_vm::channels_vm::ChannelsIntent;
use swiftly_vm::channels_vm::SearchHits;
use swiftly_vm::guide_vm::GuideIntent;
use swiftly_vm::live_page::{
    Notice, NoticeAction, NoticeKind, PageInput, PageState, TickRef, Trouble, page_state,
};

/// What the page shows: the channel list or the programme grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Rows: logo, number, name, what is on, time left.
    List,
    /// The programme grid of the next hours.
    Guide,
}

/// Points per minute of the programme grid (`LiveGuideSpec.perMinute`, token `size.guide-points-per-minute`); the window
/// scrolls sideways.
const PER_MIN: f32 = 5.0;
/// Height of a grid row: the tile (`size.guide-row` 76) and the gap below it (`LiveGuideSpec.gap` 4); the ruler and the
/// channel column (`size.guide-ruler` 28, `size.guide-channel-column` 112).
const TILE_ROW: f32 = 76.0;
const GAP: f32 = 4.0;
const ROW_H: f32 = TILE_ROW + GAP;
/// One row of the plain list.
const LIST_ROW_H: f32 = 64.0;
/// Grid rows built above and below the ones on screen.
const GRID_MARGIN: u32 = 12;
const RULER_H: f32 = 28.0;
const NAME_W: f32 = 112.0;
/// Where the chip row stands (36 under the suite's top row, as on the iPad's picture of the same page) and
/// the room under it up to the ruler (the status line's place, `LiveTVView.statusLine`).
const CHIPS_TOP: f32 = 100.0;
const CHIPS_H: f32 = 32.0;
const BELOW_CHIPS: f32 = 38.0;
/// The room between the header (the chips, or the bar row alone when there are none) and a page without a status line: the
/// loading grid's ruler starts 45 under the chips' top on the Mac's pictures.
const HEADER_GAP: f32 = 13.0;
/// The chips' own room above them (`Spacing.md`); it goes with them when there is no channel to choose.
const CHIPS_PAD: f32 = 12.0;
/// The longest stretch drawn as one cell, in minutes (`LiveGuideSpec.segmentMinutes`).
const SEGMENT_MIN: u32 = 120;
/// Room one ruler label needs (`LiveGuideSpec.tickLabel`).
const TICK_LABEL: f32 = 44.0;
/// How long (ms) the page keeps drawing after it asked the core for something, as the suite does after an input: the answer
/// shows at once. A later one shows with the next look of the idle app (`Suite::live_idle`).
const ANSWER_MS: f64 = 2500.0;
/// Where the now line rests right of the channel column (`Spacing.guideNowLead`).
const NOW_LEAD: f32 = 20.0;

#[derive(Clone, PartialEq)]
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) number: String,
    pub(crate) name: String,
    pub(crate) initials: String,
    pub(crate) hue: u16,
    pub(crate) now: Option<String>,
    /// The episode title of what airs now.
    pub(crate) episode: Option<String>,
    pub(crate) remaining: Option<String>,
    /// "Danach 20:15 Titel" (the core's `after_text`), only while a programme airs.
    pub(crate) after: Option<String>,
    pub(crate) progress: f32,
    pub(crate) label: String,
    pub(crate) logo: Option<swiftly_vm::ImageRef>,
    pub(crate) favourite: bool,
}

/// One line of "Sender bearbeiten": a channel and whether it is shown.
#[derive(Clone, PartialEq)]
struct EditRow {
    id: String,
    number: String,
    name: String,
    initials: String,
    hue: u16,
    logo: Option<swiftly_vm::ImageRef>,
    favourite: bool,
    visible: bool,
}

#[derive(Clone, PartialEq)]
struct Cell {
    start: u32,
    end: u32,
    title: String,
    airing: bool,
    gap: bool,
    label: String,
    /// The second line of a block: the minutes left, the start time, or "08:00 · 3 Sendungen"; empty for a gap.
    meta: String,
    /// The detail sheet's data (the core's `cell_detail`); `None` for a gap or a block of several programmes.
    detail: Option<Box<CellInfo>>,
}

/// What the sheet of one programme shows (`LiveCellDetail`), all of it the core's words.
#[derive(Clone, PartialEq)]
struct CellInfo {
    title: String,
    episode: Option<String>,
    /// "20:15\u{2013}21:45 \u{b7} Sport \u{b7} 90 Min. \u{b7} noch 12 Min." (`live_detail_meta`).
    meta: String,
    overview: Option<String>,
    /// It airs now: the sheet has the bar and "Einschalten".
    airing: bool,
}

/// The open sheet of a programme. It keeps what it was opened with, as the Mac's does.
#[derive(Clone, PartialEq)]
struct Info {
    channel: String,
    detail: CellInfo,
    /// How far the running programme is; `None` when it does not air.
    progress: Option<f32>,
    /// The click it was opened with: the box hangs under it. Without one it stands in the middle.
    at: Option<(f32, f32)>,
}

/// One entry of the day menu.
#[derive(Clone, PartialEq)]
struct DayItem {
    /// Local midnight as UTC milliseconds (`GuideIntent::Day`).
    ms: i64,
    label: String,
    on: bool,
}

#[derive(Clone, PartialEq)]
struct GRow {
    id: String,
    number: String,
    name: String,
    initials: String,
    logo: Option<swiftly_vm::ImageRef>,
    cells: Vec<Cell>,
}

/// Everything the view draws, read by the worker.
#[derive(Clone, PartialEq, Default)]
struct Snap {
    /// What the page shows, with its words (the core's rule); `None` before the first read.
    page: Option<PageState>,
    active: String,
    groups: Vec<(String, String)>,
    rows: Vec<Row>,
    ruler: Vec<(u32, String)>,
    now_min: u32,
    /// The core's clock text of the now tag on the ruler, `14:32`.
    now_label: String,
    window_min: u32,
    days: Vec<DayItem>,
    /// The built rows of the grid, the index of the first one and how many rows the grid has in all.
    grid: Vec<GRow>,
    grid_first: u32,
    grid_total: u32,
    /// Every channel of the server, shown ones first in number order, then the hidden ones.
    edit: Vec<EditRow>,
}

impl Snap {
    /// The guide is on the page (rows, or the hits of a search).
    fn has_guide(&self) -> bool {
        matches!(self.page, Some(PageState::Rows(_) | PageState::Search(_)))
    }

    /// There is no channel to choose at all (none on the server, or every one hidden): the chips have nothing to filter.
    fn no_channels(&self) -> bool {
        match &self.page {
            Some(PageState::Empty(n)) => n.kind == NoticeKind::NoChannels,
            Some(PageState::AllHidden(_)) => true,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq)]
struct Parts {
    snap: Arc<Snap>,
    mode: Mode,
    searching: bool,
    field: FieldView,
    /// The picture hub's stamp: a logo that arrived rebuilds the page.
    pics: u64,
    /// "Sender bearbeiten" is open.
    edit: bool,
    /// The channel whose programme page is open.
    channel: Option<String>,
    /// How the bar of the page over this one stands (`home::bar_strength`).
    bar: u8,
    /// The right-click menu of a channel row.
    menu: crate::desk::Pop,
    /// The sheet of a programme.
    info: Option<Info>,
    /// The grid is scrolled away from the now line (or shows another day): the "Jetzt" pill shows.
    off_now: bool,
    /// The rows of the list that are built (first row and count); the others are empty room of the same height.
    listed: (u32, u32),
    /// The sideways scroll of the programme lanes in points, whole: a title that starts left of the visible edge sticks to it.
    scroll_x: i32,
    /// Rows run under the ruler: it stands on the page's ground.
    covered: bool,
    /// The page's glow (`TabPage(glowImage:)`: the first channel's logo colour, else Start's first picture).
    glow: (crate::look_glow::Glow, u16),
}

/// What the page shows now: the core's rule over the list, the guide and the search, as the facade of the other platforms
/// feeds it (`LiveTvVm::page_of`).
fn page_of(tv: &LiveTv, tr: &swiftly_l10n::Translator) -> PageState {
    let state = tv.vm().channels().state();
    let guide = tv.vm().guide();
    let active = state.active_group().to_owned();
    let group_title = state
        .groups()
        .into_iter()
        .find(|g| g.id == active)
        .map(|g| tr.t(&g.title_key))
        .unwrap_or_default();
    let query = state.query().to_owned();
    let hits = if query.trim().is_empty() {
        SearchHits::default()
    } else {
        state.search_hits()
    };
    let input = PageInput {
        list: state.view(),
        guide: guide.state().state.clone(),
        rows: state.row_refs(),
        in_all_group: active == "all",
        group_title,
        updated_text: state.updated_text(),
        query,
        hits,
        found: state
            .search_rows()
            .into_iter()
            .map(|r| r.channel.id.0)
            .collect(),
        now: guide.window().window.now,
        ticks: guide
            .ruler()
            .into_iter()
            .map(|t| TickRef {
                at: t.at,
                local_minute: t.local_minute,
                label: t.label(),
            })
            .collect(),
    };
    page_state(tr, &input)
}

/// A row of the core's channel list with its words and the address of its logo.
pub(crate) fn row_of(
    tv: &LiveTv,
    tr: &swiftly_l10n::Translator,
    now_ms: swiftly_livetv::UtcMs,
    r: swiftly_vm::channels_vm::ChannelRow,
) -> Row {
    Row {
        id: r.channel.id.0,
        number: r.channel.number,
        name: r.channel.name,
        initials: r.channel.initials,
        hue: r.channel.hue,
        remaining: r
            .now
            .as_ref()
            .and_then(|p| swiftly_vm::live_texts::remaining_text(tr, now_ms, p.end)),
        logo: r.channel.logo.as_ref().and_then(|l| tv.logo_ref(l)),
        after: r.now.as_ref().map(|_| {
            swiftly_vm::live_texts::after_text(
                tr,
                &*swiftly_vm::system_zone(),
                r.next.as_ref().map(|p| (p.start, p.title.as_str())),
            )
        }),
        episode: r.now.as_ref().and_then(|p| p.episode_title.clone()),
        now: r.now.map(|p| p.title),
        progress: r.progress.unwrap_or(0.0),
        label: r.label,
        favourite: r.channel.favourite,
    }
}

/// Reads the core's parts into a [`Snap`].
fn read(tv: &LiveTv, query: &str, shown: (u32, u32)) -> Snap {
    let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
    let now_ms = tv.now_ms();
    let state = tv.vm().channels().state();
    let mut s = Snap {
        page: Some(page_of(tv, &tr)),
        active: state.active_group().to_owned(),
        groups: state
            .groups()
            .into_iter()
            .map(|g| (g.id, tr.t(&g.title_key)))
            .collect(),
        ..Snap::default()
    };
    read_days(tv, &mut s);
    let card_row = |c: swiftly_vm::channels_vm::ChannelCard, visible: bool| EditRow {
        logo: c.logo.as_ref().and_then(|l| tv.logo_ref(l)),
        id: c.id.0,
        number: c.number,
        name: c.name,
        initials: c.initials,
        hue: c.hue,
        favourite: c.favourite,
        visible,
    };
    s.edit = state
        .mini_list("all")
        .into_iter()
        .map(|c| card_row(c, true))
        .chain(
            state
                .hidden_channels()
                .into_iter()
                .map(|c| card_row(c, false)),
        )
        .collect();
    if !s.has_guide() {
        return s;
    }
    // A search shows its channel hits instead of the list (best match first, whatever group is chosen).
    let listed = if query.trim().is_empty() {
        state.rows(0, u32::MAX)
    } else {
        state.search_rows()
    };
    s.rows = listed
        .into_iter()
        .map(|r| row_of(tv, &tr, now_ms, r))
        .collect();
    read_grid(tv, shown, &mut s);
    s
}

/// The rows the grid builds for the rows on screen: a margin on both sides, in steps, so a scroll rebuilds only now and then.
fn built_rows(first: u32, count: u32) -> (u32, u32) {
    let step = first / 8 * 8;
    let from = step.saturating_sub(GRID_MARGIN);
    (from, step + count + 8 + GRID_MARGIN - from)
}

/// The grid: the same channels, their cells inside the window. Only the rows in and near view are read (`built`: first row and
/// count); the others are empty room of the same height, however many channels the server has.
fn read_grid(tv: &LiveTv, built: (u32, u32), s: &mut Snap) {
    let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
    let state = tv.vm().channels().state();
    let guide = tv.vm().guide();
    let window = guide.window();
    s.now_min = guide.now_line_min();
    s.now_label = guide.now_label();
    s.window_min =
        u32::try_from((window.window.end - window.window.origin).max(0) / 60_000).unwrap_or(0);
    s.ruler = guide
        .ruler()
        .into_iter()
        .map(|t| (t.minute, t.label()))
        .collect();
    s.grid_total = window.channels;
    // A list that got shorter under a deep scroll still shows its last rows.
    let (from, count) = built;
    let from = from.min(s.grid_total.saturating_sub(count));
    s.grid_first = from;
    s.grid = guide
        .detailed_rows(from, count)
        .into_iter()
        .map(|(g, details)| {
            let c = state.channel(&g.channel);
            GRow {
                id: g.channel.0.clone(),
                number: c.map(|c| c.number.text.clone()).unwrap_or_default(),
                name: c.map(|c| c.name.clone()).unwrap_or_default(),
                initials: c.map(|c| c.fallback.initials.clone()).unwrap_or_default(),
                logo: c.and_then(|c| c.logo.as_ref()).and_then(|l| tv.logo_ref(l)),
                cells: {
                    let raw = g.cells;
                    raw.iter()
                        .zip(details)
                        .map(|(c, d)| {
                            let d = d
                                .filter(|_| matches!(c.kind, swiftly_livetv::CellKind::Program(_)));
                            Cell {
                                meta: match &c.kind {
                                    swiftly_livetv::CellKind::Gap => String::new(),
                                    swiftly_livetv::CellKind::Block(v) => {
                                        format!(
                                            "{} \u{b7} {} {}",
                                            clock(c.start),
                                            v.len(),
                                            tr.t("Sendungen")
                                        )
                                    }
                                    // A programme says its span (and, while it airs, what is left) in the core's words.
                                    swiftly_livetv::CellKind::Program(_) => d.as_ref().map_or_else(
                                        || clock(c.start),
                                        |d| match &d.remaining_inline {
                                            Some(left) => format!("{} \u{b7} {left}", d.time_range),
                                            None => d.time_range.clone(),
                                        },
                                    ),
                                },
                                start: c.start_min,
                                end: c.end_min,
                                gap: matches!(c.kind, swiftly_livetv::CellKind::Gap),
                                title: c.title.clone(),
                                airing: c.airing,
                                label: c.label.clone(),
                                detail: d.map(|d| {
                                    Box::new(CellInfo {
                                        title: d.title,
                                        episode: d.episode_title,
                                        meta: detail_meta(
                                            &d.time_range,
                                            &d.time_text,
                                            &d.meta_text,
                                        ),
                                        overview: d.overview,
                                        airing: d.airing,
                                    })
                                }),
                            }
                        })
                        .collect()
                },
            }
        })
        .collect();
}

/// The days of the guide and which one it shows.
fn read_days(tv: &LiveTv, s: &mut Snap) {
    let guide = tv.vm().guide();
    let origin = guide.window().window.origin;
    let chips = guide.days();
    s.days = chips
        .iter()
        .enumerate()
        .map(|(i, d)| DayItem {
            ms: d.day_start_utc_ms,
            on: d.day_start_utc_ms <= origin
                && chips.get(i + 1).is_none_or(|n| origin < n.day_start_utc_ms),
            label: guide.day_title(d),
        })
        .collect();
}

/// The line under the title of a programme's sheet: the time, then the core's meta text (`live_detail_meta`).
fn detail_meta(range: &str, time: &str, meta: &str) -> String {
    let time = if range.is_empty() { time } else { range };
    [time, meta]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

/// "Sturm der Liebe \u{b7} Der größte Wunsch": the series and its episode in one line, just the title when there is no episode
/// title or it only repeats the title (`liveProgrammeName`).
pub(crate) fn programme_name(title: &str, episode: Option<&str>) -> String {
    match episode.map(str::trim) {
        Some(e) if !e.is_empty() && e.to_lowercase() != title.to_lowercase() => {
            format!("{title} \u{b7} {e}")
        }
        _ => title.to_owned(),
    }
}

/// The Live TV page.
pub struct LivePage {
    ui: Ui<Parts>,
    tv: Arc<LiveTv>,
    snap: Arc<Snap>,
    /// Channel version, guide version and minute the snap was read at.
    seen: (u64, u64, i64),
    /// The grid rows the snap was read for (first row, count).
    built: (u32, u32),
    /// The rows on screen as last told to the core: first row, count, all rows, group and first built channel.
    told: Option<(u32, u32, u32, String, String)>,
    hub: HubSlot,
    /// What the page was last built with ([`LivePage::parts`]).
    drawn: Option<Parts>,
    /// The sideways offset ([`LivePage::guide_x`]) the page was last built with.
    drawn_x: i32,
    /// Until when (ms, app clock) an answer of the core is waited for ([`ANSWER_MS`]).
    answer_until: f64,
    scrolled: bool,
    /// The next scroll to the now line is the one of "Jetzt": it glides. The page opens at the line, and a day too.
    glides_to_now: bool,
    mode: Mode,
    searching: bool,
    field: FieldState,
    clip: Box<dyn swiftly_text::Clipboard>,
    closed: bool,
    play: Option<String>,
    now: f64,
    edit: bool,
    /// The channel whose programme page is open ("Programm von \u{2026}").
    channel: Option<String>,
    menu: crate::desk::Pop,
    info: Option<Info>,
    /// The channel the open right-click menu belongs to.
    ctx: Option<Row>,
    /// Where the primary button last went down: a sheet opens under it (`SwiftlyPointerSpot`).
    spot: Option<(f32, f32)>,
}

impl LivePage {
    /// The page over `tv` (it opens the list and the guide).
    pub fn new(env: Env, cx: Cx, tv: Arc<LiveTv>, mode: Mode) -> LivePage {
        let hub: HubSlot = HubSlot::default();
        tv.vm().send_channels(ChannelsIntent::Open);
        tv.vm().send_channels(ChannelsIntent::Visible(true));
        tv.vm().send_guide(GuideIntent::Open);
        tv.vm().send_guide(GuideIntent::Visible(true));
        let field = FieldState::new(swiftly_text::TextEditor::single_line());
        let parts = Parts {
            snap: Arc::new(Snap::default()),
            mode,
            searching: false,
            field: field.view(swiftly_l10n::tr(PLACEHOLDER), false, 0.0),
            pics: 0,
            edit: false,
            channel: None,
            bar: 0,
            menu: crate::desk::Pop::default(),
            info: None,
            off_now: false,
            listed: built_rows(0, 20),
            scroll_x: 0,
            covered: false,
            glow: (crate::look_glow::Glow::default(), 0),
        };
        let icons = swiftly_ui::icons::Icons::new(&cx, env.scale);
        let view_hub = Rc::clone(&hub);
        let art = std::cell::OnceCell::new();
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons, &view_hub, &art),
            parts,
            env,
            cx,
        );
        LivePage {
            ui,
            tv,
            snap: Arc::new(Snap::default()),
            seen: (u64::MAX, u64::MAX, i64::MIN),
            built: (0, 0),
            told: None,
            hub,
            drawn: None,
            drawn_x: 0,
            answer_until: 0.0,
            scrolled: false,
            glides_to_now: false,
            mode,
            searching: false,
            field,
            clip: Box::new(crate::field_book::SystemClipboard),
            closed: false,
            play: None,
            now: 0.0,
            edit: false,
            channel: None,
            menu: crate::desk::Pop::default(),
            info: None,
            ctx: None,
            spot: None,
        }
    }

    /// Opens "Sender bearbeiten" at once (from Profil > Live TV).
    pub fn open_edit(&mut self) {
        self.edit = true;
    }

    /// The channel the viewer asked to watch (a row or an airing cell), once.
    pub fn take_play(&mut self) -> Option<String> {
        self.play.take()
    }

    /// Switches between the list and the grid.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// The mode on screen (tests, scripts).
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The versions of the core's list and guide and the minute: the snap is read again when one of them moves.
    fn bells(&self) -> (u64, u64, i64) {
        (
            self.tv.vm().channels().version(),
            self.tv.vm().guide().version(),
            self.tv.now_ms() / 60_000,
        )
    }

    fn sync(&mut self) {
        let key = self.bells();
        let (first, count) = self.rows_on_screen();
        let built = built_rows(first, count);
        if key != self.seen {
            self.seen = key;
            self.built = built;
            let next = read(&self.tv, self.field.editor.text(), built);
            if next != *self.snap {
                self.snap = Arc::new(next);
            }
        } else if built != self.built {
            self.built = built;
            if self.snap.has_guide() {
                let mut next = Snap::clone(&self.snap);
                read_grid(&self.tv, built, &mut next);
                self.snap = Arc::new(next);
            }
        }
        self.tell_rows(first, count);
        self.drawn_x = self.guide_x();
        let parts = self.parts();
        self.drawn = Some(parts.clone());
        self.ui.set_parts(parts);
    }

    /// What the page is built from as it stands now.
    fn parts(&self) -> Parts {
        Parts {
            snap: Arc::clone(&self.snap),
            pics: self.hub.stamp(),
            edit: self.edit,
            channel: self.channel.clone(),
            bar: {
                // `SubpageHeader`: the small title comes with the scroll, as on every pushed page.
                let off = self
                    .ui
                    .scroll_of("live-sub-scroll")
                    .map_or(0.0, |(pos, _, _)| pos as f32);
                crate::home::bar_strength(off, crate::home::BAR_SINCE, crate::home::BAR_SPAN)
            },
            menu: self.menu.clone(),
            info: self.info.clone(),
            off_now: self.off_now(),
            listed: self.listed_rows(),
            glow: {
                // The first channel's logo colour, else Start's first picture (`LiveTVView.gridPage`).
                let own = self
                    .snap
                    .rows
                    .first()
                    .and_then(|r| r.logo.as_ref())
                    .and_then(|l| self.hub.borrow().as_ref().and_then(|h| h.tones(l)));
                let start = crate::look_glow::start_tones();
                let offset = self
                    .ui
                    .scroll_of("live-scroll")
                    .map_or(0.0, |(pos, _, _)| pos);
                let state =
                    crate::look_glow::bar_state_with(offset, own.as_deref().or(start.as_deref()));
                // A failed page glows in the error colour instead (`glowError`).
                if matches!(self.snap.page, Some(PageState::Error(_))) {
                    (crate::look_glow::error(), 0)
                } else {
                    state
                }
            },
            scroll_x: self.guide_x(),
            covered: self
                .ui
                .scroll_of("live-scroll")
                .is_some_and(|(pos, _, _)| pos > 0.5),
            mode: self.mode,
            searching: self.searching,
            field: self
                .field
                .view(swiftly_l10n::tr(PLACEHOLDER), false, self.now),
        }
    }

    /// How far the guide is scrolled sideways, in whole points.
    fn guide_x(&self) -> i32 {
        self.ui
            .scroll_of("live-guide-h")
            .map_or(0, |(pos, _, _)| pos.round() as i32)
    }

    /// The rows of the list in and near view. It stands still while the grid shows, so scrolling that builds nothing here.
    fn listed_rows(&self) -> (u32, u32) {
        let found =
            matches!(&self.snap.page, Some(PageState::Search(f)) if !f.channel_ids.is_empty());
        let scroll = (found || self.mode == Mode::List)
            .then(|| self.ui.scroll_of("live-scroll"))
            .flatten();
        scroll.map_or(built_rows(0, 20), |(pos, _, view)| {
            let pitch = f64::from(LIST_ROW_H);
            built_rows(
                (pos / pitch).max(0.0) as u32,
                (view / pitch).ceil() as u32 + 1,
            )
        })
    }

    /// Whether the now line is out of the grid's window, or the grid shows another day than today.
    fn off_now(&self) -> bool {
        if self.mode != Mode::Guide || self.snap.grid.is_empty() {
            return false;
        }
        if self.snap.days.iter().any(|d| d.on) && !self.snap.days.first().is_some_and(|d| d.on) {
            return true;
        }
        match self.ui.scroll_of("live-guide-h") {
            Some((pos, _, view)) => {
                let x = f64::from(self.snap.now_min) * f64::from(PER_MIN);
                x < pos || x > pos + view
            }
            None => false,
        }
    }

    fn search(&mut self) {
        let q = self.field.editor.text().to_owned();
        self.seen = (u64::MAX, u64::MAX, i64::MIN);
        self.answer_until = self.now + ANSWER_MS;
        self.tv
            .vm()
            .send_channels(ChannelsIntent::Search(q.clone()));
        self.tv.vm().send_guide(GuideIntent::Search(q));
    }

    fn tapped(&mut self, a: &Action) {
        let is = |s: &str| *a == Action::from(s);
        let snap = Arc::clone(&self.snap);
        if is("mode:list") {
            self.mode = Mode::List;
        } else if is("mode:guide") {
            self.mode = Mode::Guide;
        } else if is("jetzt") {
            self.tv.vm().send_guide(GuideIntent::JumpToNow);
            self.scrolled = false;
            self.glides_to_now = true;
        } else if is("day.open") {
            use swiftly_ui::popover::{MenuEntry, MenuItem};
            let rows = snap
                .days
                .iter()
                .map(|d| {
                    let action = Action::from(format!("day:{}", d.ms).as_str());
                    MenuEntry::Item(MenuItem::new(action, d.label.as_str()).checked(d.on))
                })
                .collect();
            let title = self.tv.vm().guide().day_sheet_title();
            self.menu
                .open_boxed(rows, &title, self.spot.unwrap_or_default());
        } else if is("load.close") {
            // A click beside the sheet of a programme.
            self.info = None;
        } else if is("info.play") {
            if let Some(info) = self.info.take() {
                self.play = Some(info.channel);
            }
        } else if is(crate::home::SWITCH) {
            crate::desk::request_switch_server();
        } else if is("edit.open") {
            self.edit = true;
        } else if is("back") {
            self.back(self.now);
        } else if is("retry") {
            self.tv.vm().send_channels(ChannelsIntent::Refresh);
            self.tv.vm().send_guide(GuideIntent::Refresh);
        } else if is("search.open") {
            self.searching = true;
            self.field.set_focused(true, self.now);
        } else if is("search.clear") {
            self.field.editor.set_text("");
            self.searching = false;
            self.field.set_focused(false, self.now);
            self.search();
        } else if is("group:all") {
            self.group("all");
        }
        for d in &snap.days {
            if is(&format!("day:{}", d.ms)) {
                self.menu.close();
                self.tv.vm().send_guide(GuideIntent::Day(d.ms));
                self.scrolled = false;
                self.glides_to_now = false;
            }
        }
        for (id, _) in &snap.groups {
            if is(&format!("group:{id}")) {
                self.group(id);
            }
        }
        if self.menu.dismissed(a) {
            return;
        }
        for r in snap.edit.iter() {
            if is(&format!("edit.show:{}", r.id)) {
                self.tv
                    .send_channels(ChannelsIntent::Hide(lt_id(&r.id), r.visible));
            }
        }
        if let Some(id) = self.channel.clone() {
            if is("prog.play") {
                self.play = Some(id);
                return;
            }
            if is("prog.fav") {
                self.tv
                    .send_channels(ChannelsIntent::ToggleFavourite(lt_id(&id)));
                return;
            }
            let cells = snap.grid.iter().find(|g| g.id == id).map(|g| &g.cells);
            let picked = cells.and_then(|cells| {
                let at = (0..cells.len()).find(|ci| is(&format!("prog:{ci}")))?;
                cells.get(at)
            });
            if let Some(c) = picked {
                self.pick_cell(&id, c);
                return;
            }
        }
        if let Some(r) = self.ctx.clone() {
            let picked = [
                "ctx.play", "ctx.fav", "ctx.info", "ctx.prog", "ctx.hide", "ctx.edit",
            ]
            .into_iter()
            .find(|act| is(act));
            if picked.is_some() {
                self.menu.close();
                self.ctx = None;
            }
            match picked {
                Some("ctx.play") => self.play = Some(r.id.clone()),
                Some("ctx.fav") => self
                    .tv
                    .send_channels(ChannelsIntent::ToggleFavourite(lt_id(&r.id))),
                Some("ctx.info") => {
                    self.info = Some(Info {
                        channel: r.id.clone(),
                        detail: now_info(&snap, &r),
                        progress: r.now.is_some().then_some(r.progress),
                        at: self.spot,
                    });
                }
                Some("ctx.prog") => self.channel = Some(r.id.clone()),
                Some("ctx.hide") => self
                    .tv
                    .send_channels(ChannelsIntent::Hide(lt_id(&r.id), true)),
                Some("ctx.edit") => self.edit = true,
                _ => {}
            }
        }
        for r in &snap.rows {
            if is(&format!("row:{}", r.id)) {
                self.play = Some(r.id.clone());
            }
        }
        for (at_row, g) in snap.grid.iter().enumerate() {
            let ri = snap.grid_first as usize + at_row;
            if is(&format!("name:{}", g.id)) {
                self.play = Some(g.id.clone());
            }
            for (ci, c) in g.cells.iter().enumerate() {
                if is(&format!("cell:{ri}:{ci}")) {
                    self.pick_cell(&g.id, c);
                }
            }
        }
    }

    /// A programme was picked: the running one tunes its channel, a later one opens its sheet.
    fn pick_cell(&mut self, channel: &str, c: &Cell) {
        if c.airing {
            self.play = Some(channel.to_owned());
        } else if let Some(d) = &c.detail {
            self.info = Some(Info {
                channel: channel.to_owned(),
                detail: CellInfo::clone(d),
                progress: None,
                at: self.spot,
            });
        }
    }

    /// No page lies over the guide: the suite's top row belongs to it.
    pub fn is_root(&self) -> bool {
        !self.edit && self.channel.is_none()
    }

    fn group(&mut self, id: &str) {
        self.tv.remember_group(id);
        self.tv
            .vm()
            .send_channels(ChannelsIntent::Group(id.to_owned()));
        self.tv.vm().send_guide(GuideIntent::Group(id.to_owned()));
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            match ev {
                UiEvent::Tap(a) => self.tapped(&a),
                UiEvent::Secondary { action, x, y } => {
                    let row = self
                        .is_root()
                        .then(|| {
                            let ids = self.snap.rows.iter().map(|r| &r.id);
                            let id = ids
                                .chain(self.snap.grid.iter().map(|g| &g.id))
                                .find(|id| action == Action::from(format!("ctx:{id}").as_str()))?;
                            channel_row(&self.snap, id)
                        })
                        .flatten();
                    if let Some(row) = row {
                        self.open_menu(&row, x, y);
                    }
                }
                _ => {}
            }
        }
    }

    /// The right-click menu of a channel (`LiveChannelActions` in `LiveTVView.swift`).
    fn open_menu(&mut self, r: &Row, x: f32, y: f32) {
        self.menu.open(
            channel_menu(r),
            swiftly_ui::popover::Anchor::Pointer(swiftly_layout::Point::new(x, y)),
            0.0,
        );
        self.ctx = Some(r.clone());
    }

    /// Starts showing the page.
    pub fn open(&mut self, _now: f64) {
        self.closed = false;
    }
    /// Whether the page is still on the stack.
    pub fn is_open(&self) -> bool {
        !self.closed
    }
    /// The page covers what is behind it.
    pub fn covers(&self) -> bool {
        true
    }
    /// Back: ends the search first, then leaves the page.
    pub fn back(&mut self, now: f64) -> bool {
        if self.info.is_some() {
            self.info = None;
        } else if self.channel.is_some() {
            self.channel = None;
        } else if self.edit {
            self.edit = false;
        } else if self.searching {
            self.field.editor.set_text("");
            self.searching = false;
            self.field.set_focused(false, now);
            self.search();
        } else {
            self.closed = true;
        }
        true
    }
    /// A new window size or scale.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }
    /// What of a text field lies at `(x, y)`.
    pub(crate) fn text_hit(&self, x: f32, y: f32) -> swiftly_ui::field::TextHit {
        self.ui.text_hit(x, y)
    }

    /// Takes the keyboard from the search field.
    pub(crate) fn unfocus(&mut self) {
        self.field.set_focused(false, self.now);
    }

    /// The text area of the field with the keyboard (`[x, y, w, h]`), for the pointer.
    pub(crate) fn field_area(&self) -> Option<[f32; 4]> {
        self.ui.frame_of(swiftly_ui::field::CONTENT_KEY)
    }

    /// A finger goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.spot = Some((x, y));
        self.ui.touch_down(x, y, now);
        self.drain();
    }
    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_move(x, y, now);
        self.drain();
    }
    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_up(x, y, now);
        self.drain();
    }
    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        self.ui.touch_cancel(now);
        self.drain();
    }
    /// The pointer moved over the window.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
        self.drain();
    }
    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
        self.drain();
    }
    /// A right click: the menu of a channel row.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let hit = self.ui.secondary_click(x, y, now);
        self.drain();
        hit
    }
    /// The wheel over the page.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        // The ruler stands still over the rows and is part of the guide: the wheel over it moves the lanes behind it.
        let ruler = (self.is_root() && self.info.is_none() && !self.menu.is_open())
            .then(|| self.ui.frame_of("live-ruler"))
            .flatten();
        let (x, y) = match ruler {
            Some([left, top, w, h])
                if (left..left + w).contains(&x) && (top..top + h).contains(&y) =>
            {
                (x.max(left + NAME_W + 1.0), top + h + 1.0)
            }
            _ => (x, y),
        };
        self.ui.wheel_scroll(x, y, dx, dy, now)
    }
    /// Arrow, Tab, Enter or Esc.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if self.menu.is_open() {
            match self.menu.key(key, down, now) {
                crate::desk::PopKey::Pick(a) => self.tapped(&a),
                crate::desk::PopKey::Closed => self.menu.close(),
                crate::desk::PopKey::None => {}
            }
            return swiftly_ui::Outcome::None;
        }
        if down && matches!(key, swiftly_ui::NavKey::Escape) {
            self.back(now);
            return swiftly_ui::Outcome::None;
        }
        let out = self.ui.nav_key(key, down, now);
        self.drain();
        out
    }
    /// The first row on screen and how many fit (a guess before the first layout).
    fn rows_on_screen(&self) -> (u32, u32) {
        let pitch = match self.mode {
            Mode::Guide => ROW_H,
            Mode::List => LIST_ROW_H,
        };
        self.ui
            .scroll_of("live-scroll")
            .map_or((0, 20), |(pos, _, view)| {
                let first = (pos / f64::from(pitch)).max(0.0);
                ((first as u32), (view / f64::from(pitch)).ceil() as u32 + 1)
            })
    }

    /// The grid rows the snap has to hold for the rows on screen.
    fn rows_to_build(&self) -> (u32, u32) {
        let (first, count) = self.rows_on_screen();
        built_rows(first, count)
    }

    /// Tells the core which rows are on screen. The servers hand the programme out in pages of channels and the core fetches
    /// only the pages of the rows it is told about, for the guide and for the list alike.
    fn tell_rows(&mut self, first: u32, count: u32) {
        let Some(top) = self.snap.grid.first() else {
            return;
        };
        let first = first / 4 * 4;
        let now = (
            first,
            count + 4,
            self.snap.grid_total,
            self.snap.active.clone(),
            top.id.clone(),
        );
        if self.told.as_ref() == Some(&now) {
            return;
        }
        self.tv.vm().send_guide(GuideIntent::ScrollTo {
            first_row: now.0,
            count: now.1,
        });
        self.tv.vm().send_channels(ChannelsIntent::Window {
            first: now.0,
            count: now.1,
        });
        self.told = Some(now);
        self.answer_until = self.now + ANSWER_MS;
    }

    /// The scroll view with the channels, scrolled so grid row `row` is the first one (tests, scripts).
    pub fn scroll_to_row(&mut self, row: u32, now: f64) {
        if let Some((pos, _, _)) = self.ui.scroll_of("live-scroll") {
            let want = f64::from(row) * f64::from(ROW_H);
            self.ui.scroll_key_by("live-scroll", want - pos, now);
        }
    }

    /// The name and the programmes of grid row `row`, when it is built (tests).
    pub fn grid_row(&self, row: u32) -> Option<(String, Vec<String>)> {
        let g = self
            .snap
            .grid
            .get(row.checked_sub(self.snap.grid_first)? as usize)?;
        let titles = g.cells.iter().filter(|c| !c.gap);
        Some((g.name.clone(), titles.map(|c| c.title.clone()).collect()))
    }

    /// The names of the list's rows: during a search the channels it found (tests).
    pub fn list_names(&self) -> Vec<String> {
        self.snap.rows.iter().map(|r| r.name.clone()).collect()
    }

    /// The picture of a drawn frame, by the software renderer (tests).
    pub fn render_software(&self, list: &swiftly_render::DrawList) -> swiftly_render::RgbaImage {
        self.ui.render(list, swiftly_render::Color::BLACK)
    }

    /// One frame at `now` ms.
    pub fn frame(&mut self, now: f64) -> (swiftly_render::DrawList, bool) {
        self.now = now;
        self.hub.open();
        self.hub.frame(now);
        self.sync();
        let mut list = self.ui.frame(now);
        // The ruler follows the lanes by their offset: when this frame moved them, it is drawn again with the new one.
        if self.guide_x() != self.drawn_x {
            self.sync();
            list = self.ui.frame(now);
        }
        self.hub.finish(&mut list);
        self.drain();
        self.start_at_now_line(now);
        // The page that closed in this frame is followed by one without it.
        (list, self.closed || self.wants_frame())
    }
    /// Shows the logos of the server through `hub`.
    #[must_use]
    pub fn with_images(self, hub: Rc<crate::hub::ImageHub>) -> Self {
        self.hub.attach(hub);
        self
    }

    /// Once the grid is on screen, scrolls it so the now line is near the left edge (the Mac opens on "now").
    fn start_at_now_line(&mut self, now: f64) {
        if self.scrolled || self.mode != Mode::Guide || self.snap.grid.is_empty() {
            return;
        }
        if let Some((pos, max, _)) = self.ui.scroll_of("live-guide-h")
            && max > 0.0
        {
            self.scrolled = true;
            let want =
                (f64::from(self.snap.now_min) * f64::from(PER_MIN) - f64::from(NOW_LEAD)).max(0.0);
            // `alignToNow` stands still; only the button scrolls with `SwiftlyMotion.leap`.
            let motion = if std::mem::take(&mut self.glides_to_now) {
                feel::leap()
            } else {
                Motion::Instant
            };
            self.ui
                .scroll_key_with("live-guide-h", want - pos, motion, now);
        }
    }

    /// The page asks for the next frame while something moves or loads, while an answer of the core is due, and while it
    /// stands other than it was last built. At rest it asks for none: a change of the core and the next minute show with
    /// the idle app's look at the page four times a second (`Suite::live_idle`), a logo wakes the window itself. Once it is
    /// closed it asks for none: the suite takes a closed page away only then, and an unseen page takes the clicks.
    pub fn wants_frame(&self) -> bool {
        !self.closed
            && (self.hub.busy()
                || self.ui.needs_frame()
                || self.now < self.answer_until
                || self.play.is_some()
                || self.bells() != self.seen
                || self.rows_to_build() != self.built
                || self.drawn.as_ref() != Some(&self.parts()))
    }

    /// The next moment (ms, app clock) the page changes without an event: the caret of its search field toggles.
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        self.wants_text()
            .then(|| swiftly_ui::field::next_blink_at(now, self.field.last_input_ms))
    }
    /// What a screen reader gets.
    pub fn a11y_nodes(&self) -> Vec<A11yNode> {
        self.ui.a11y_nodes()
    }
    /// Whether the search field has the keyboard.
    pub fn wants_text(&self) -> bool {
        self.searching && self.field.focused
    }
    /// What the input method needs.
    pub fn ime_state(&self) -> crate::ime::ImeState {
        crate::ime::ImeState {
            allowed: self.wants_text(),
            password: false,
            area: None,
        }
    }
    /// One input event for the search field.
    pub fn text_event(&mut self, ev: &TextInputEvent) -> bool {
        let out = self.field.apply(ev, self.clip.as_mut(), self.now);
        if out.text_changed {
            self.search();
        }
        true
    }
    /// Opens the search field (Ctrl+F).
    pub fn focus_search(&mut self) {
        self.searching = true;
        self.field.set_focused(true, self.now);
    }
}

/// The device's local clock at an instant, `20:15`.
pub(crate) fn clock(ms: i64) -> String {
    use swiftly_livetv::time::ZoneOffset;
    swiftly_vm::clock_text_in_language(
        ms as f64 / 1000.0,
        i64::from(crate::live_tv::DeviceZone.offset_minutes(ms)) * 60,
        swiftly_l10n::current_locale().language(),
    )
}

/// The right-click menu of a channel: the entries are the core's, the same on every system.
fn channel_menu(r: &Row) -> Vec<swiftly_ui::popover::MenuEntry> {
    use swiftly_ui::popover::{MenuEntry, MenuItem};
    use swiftly_vm::live_page::ChannelAction as A;
    let item = |act: &str, label: String, icon: &'static str| {
        MenuEntry::Item(MenuItem::new(Action::from(act), label).icon(icon))
    };
    swiftly_vm::live_page::channel_menu(
        &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
        &r.name,
        r.favourite,
        r.now.is_some(),
        swiftly_vm::MenuSystem::Desktop,
    )
    .into_iter()
    .map(|e| match e.action {
        A::Tune => item("ctx.play", e.label, "play.fill"),
        A::Favourite if r.favourite => item("ctx.fav", e.label, "sf-heart-slash"),
        A::Favourite => item("ctx.fav", e.label, "heart"),
        A::Info => item("ctx.info", e.label, "info"),
        A::Programme => item("ctx.prog", e.label, "list"),
        A::Hide => item("ctx.hide", e.label, "eye-slash"),
        A::Edit => item("ctx.edit", e.label, "sliders-horizontal"),
    })
    .collect()
}

/// The channel `id` as a list row. During a search the list holds what was found; another channel of the guide is put
/// together from "Sender bearbeiten" (every channel) and its guide row.
fn channel_row(s: &Snap, id: &str) -> Option<Row> {
    if let Some(r) = s.rows.iter().find(|r| r.id == id) {
        return Some(r.clone());
    }
    let e = s.edit.iter().find(|e| e.id == id)?;
    let cell = s
        .grid
        .iter()
        .find(|g| g.id == id)
        .and_then(|g| g.cells.iter().find(|c| c.airing && !c.gap));
    Some(Row {
        id: e.id.clone(),
        number: e.number.clone(),
        name: e.name.clone(),
        initials: e.initials.clone(),
        hue: e.hue,
        now: cell.map(|c| c.title.clone()),
        episode: None,
        remaining: None,
        after: None,
        progress: cell.map_or(0.0, |c| {
            let span = c.end.saturating_sub(c.start).max(1);
            s.now_min.saturating_sub(c.start) as f32 / span as f32
        }),
        label: cell.map(|c| c.label.clone()).unwrap_or_default(),
        logo: e.logo.clone(),
        favourite: e.favourite,
    })
}

/// The information of the programme on air on a channel: the guide's cell, else what the channel list knows
/// (`LiveTvVm::now_info`).
fn now_info(s: &Snap, r: &Row) -> CellInfo {
    s.grid
        .iter()
        .find(|g| g.id == r.id)
        .and_then(|g| g.cells.iter().find(|c| c.airing))
        .and_then(|c| c.detail.as_deref().cloned())
        .unwrap_or_else(|| CellInfo {
            title: r.now.clone().unwrap_or_default(),
            episode: r.episode.clone(),
            meta: r.label.clone(),
            overview: None,
            airing: true,
        })
}

fn lt_id(id: &str) -> swiftly_livetv::ChannelId {
    swiftly_livetv::ChannelId(id.to_owned())
}

const PLACEHOLDER: &str = "Sender oder Sendung";

/// One line in Onest, the Mac's `.font(.swiftly(token))` (`style` is the token's size, weight and tracking); `tabular` is
/// `.monospacedDigit()`.
pub(crate) fn onest_text(
    cx: &Cx,
    s: &str,
    style: (f32, u16, f32),
    ink: swiftly_design::Colour,
    tabular: bool,
) -> Node {
    let mut ts = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size: style.0,
        weight: style.1,
        tracking: style.2,
        uppercase: false,
    })
    .onest();
    if tabular {
        ts = ts.with_tabular();
    }
    Node::text(cx, s, &ts, color(ink), Some(1), swiftly_text::Align::Start)
}

/// [`onest_text`] over up to `lines` lines.
fn onest_lines(
    cx: &Cx,
    s: &str,
    style: (f32, u16, f32),
    ink: swiftly_design::Colour,
    lines: usize,
) -> Node {
    let ts = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size: style.0,
        weight: style.1,
        tracking: style.2,
        uppercase: false,
    })
    .onest();
    Node::text(
        cx,
        s,
        &ts,
        color(ink),
        Some(lines),
        swiftly_text::Align::Start,
    )
}

fn st(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// The channel tile of the channel list and of "Sender bearbeiten": 44 x 32, a ground of the channel's hue, the logo or the
/// initials. It is this app's own; the guide uses `guide_logo`, the free logo of the template (`LiveLogoImage.swift`).
const TILE_W: f32 = 44.0;
const TILE_H: f32 = 32.0;

fn tile_plate(hue: u16) -> Node {
    Node::rect(
        crate::home::hsb(f32::from(hue) / 360.0, 0.35, 0.35),
        swiftly_ui::corner::CONTROL,
    )
}

/// The channel's logo, loaded as the core gave it; the initials tile is only the fallback (no logo, or it failed).
fn tile(
    cx: &Cx,
    hub: Option<&crate::hub::ImageHub>,
    logo: Option<&swiftly_vm::ImageRef>,
    r_initials: &str,
    hue: u16,
) -> Node {
    let initials = || {
        onest_text(
            cx,
            r_initials,
            (13.0, 600, 0.12),
            color::TEXT_PRIMARY,
            false,
        )
        .frame(Some(TILE_W), Some(TILE_H), Alignment::CENTER)
        .background(tile_plate(hue), Alignment::CENTER)
    };
    match (hub, logo) {
        (Some(h), Some(l)) => {
            let slot = h.slot(Some(l), TILE_W, TILE_H, swiftly_images::Priority::Visible);
            tile_plate(hue)
                .frame(Some(TILE_W), Some(TILE_H), Alignment::CENTER)
                .overlay(
                    remote_node(slot, TILE_W - 8.0, TILE_H - 8.0, 4.0, initials),
                    Alignment::CENTER,
                )
        }
        _ => initials(),
    }
}

/// Tile widths of the loading grid in minutes per row (`SwiftlySkeletonGrid.guidePattern`).
const LOADING_ROWS: [[u8; 4]; 6] = [
    [45, 30, 60, 45],
    [60, 25, 50, 60],
    [30, 60, 30, 60],
    [50, 45, 45, 40],
    [60, 60, 40, 30],
    [25, 55, 60, 45],
];

/// The guide before it exists (`SwiftlySkeletonGrid`): the ruler's room, a logo per channel and tiles as wide as their
/// minutes. It stands at the page's own left edge, without the margin of the real guide, as on the Mac.
fn loading_grid() -> Node {
    let mut rows = vec![Node::fixed(0.0, RULER_H)];
    for (r, tiles) in LOADING_ROWS.iter().enumerate() {
        let mut row = vec![
            crate::home::bone(32.0, 24.0, 8.0)
                .padding(ins(0.0, 6.0, 0.0, 0.0))
                .frame(Some(NAME_W), Some(TILE_ROW), Alignment::LEADING),
        ];
        for (i, minutes) in tiles.iter().enumerate() {
            row.push(
                crate::home::bone(
                    f32::from(*minutes) * PER_MIN - GAP,
                    TILE_ROW,
                    swiftly_ui::corner::CONTROL,
                )
                .key(format!("live-bone:{r}:{i}").as_str()),
            );
        }
        rows.push(Node::hstack(Align::Center, Some(GAP), row));
    }
    fill_frame(
        Node::vstack(Align::Start, Some(GAP), rows),
        Alignment::TOP_LEADING,
    )
    .clipped()
    .a11y(A11yNode::new(
        "",
        Role::Group,
        swiftly_l10n::tr("Wird aktualisiert"),
    ))
    .key("live-loading")
}

/// The room the head of "Sender bearbeiten" and the margin under it take from the window.
const EDIT_HEAD: f32 = 200.0;

/// The rows of "Sender bearbeiten" before the channels are there.
fn loading_rows(width: f32) -> Node {
    let rows = (0..8)
        .map(|_| crate::home::bone(width, 44.0, swiftly_ui::corner::CONTROL))
        .collect();
    Node::vstack(Align::Start, Some(8.0), rows)
        .a11y(A11yNode::new(
            "",
            Role::Group,
            swiftly_l10n::tr("Wird aktualisiert"),
        ))
        .key("edit-loading")
}

/// The core's page state as a whole page: a notice or a failure. `None` while it loads and when there are rows.
fn state_page(cx: &Cx, icons: &swiftly_ui::icons::Icons, page: Option<&PageState>) -> Option<Node> {
    match page? {
        PageState::Empty(n) | PageState::AllHidden(n) | PageState::NoSearchHits(n) => {
            Some(notice_page(cx, icons, n))
        }
        PageState::Offline(t) | PageState::Error(t) => Some(trouble_page(cx, icons, t.trouble)),
        PageState::Loading | PageState::Rows(_) | PageState::Search(_) => None,
    }
}

/// A whole-page notice of the core with its way out (`LiveTVView.wholePage`).
fn notice_page(cx: &Cx, icons: &swiftly_ui::icons::Icons, n: &Notice) -> Node {
    let asset = match n.kind {
        NoticeKind::Group | NoticeKind::NoChannels => "television",
        NoticeKind::AllHidden => "eye-slash",
        NoticeKind::NoSearchHits => "magnifying-glass",
    };
    let action = match n.action {
        NoticeAction::ShowAllChannels => "group:all",
        NoticeAction::EditChannels => "edit.open",
        NoticeAction::Refresh => "retry",
        NoticeAction::ClearSearch => "search.clear",
    };
    if n.action_quiet {
        // "Aktualisieren", "Suche löschen": the calm way out is a grey button here, not an accent link.
        crate::home::status_page_secondary(
            cx,
            icons,
            asset,
            &n.title,
            &n.text,
            &n.action_label,
            action,
        )
    } else {
        crate::home::status_page_mac(
            cx,
            icons,
            asset,
            &n.title,
            &n.text,
            &n.action_label,
            false,
            false,
            action,
        )
    }
}

/// A whole-page failure (`SwiftlyStatusPage.serverDived`): the app's own words by cause, "Erneut versuchen" and "Server
/// wechseln". Offline rests on a quieter symbol than an error.
fn trouble_page(cx: &Cx, icons: &swiftly_ui::icons::Icons, trouble: Trouble) -> Node {
    use swiftly_vm::{FailKind, LoadFailure};
    let failure = match trouble {
        Trouble::Unreachable => LoadFailure::Offline,
        Trouble::Unreadable => LoadFailure::Failed(FailKind::Unreadable),
        Trouble::Server => LoadFailure::Failed(FailKind::Server),
    };
    let server = crate::desk::card().server_name();
    let own = swiftly_l10n::t_args(
        "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
        &[swiftly_l10n::Arg::from(server.as_str())],
    );
    let (title, text) = crate::net::trouble_words(failure, &own, &server);
    crate::home::status_page_mac_switch(
        cx,
        icons,
        "wifi-slash",
        &title,
        &text,
        swiftly_l10n::tr("Erneut versuchen"),
        trouble == Trouble::Unreachable,
        "retry",
    )
}

/// The width of the sheet's box (`menuAtPointerWidth`) and its inner margin (`Theme.edgeSpacing`).
const INFO_W: f32 = 320.0;
const INFO_EDGE: f32 = swiftly_design::tokens_generated::touch::SPACE_PAGE;

/// One of the sheet's text steps: Onest with the line box of the Catalyst app.
fn info_style(size: f32, weight: u16, tracking: f32) -> swiftly_text::TextStyle {
    swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size,
        weight,
        tracking,
        uppercase: false,
    })
    .onest()
    .with_line_height(swiftly_text::LineHeight::Points(forms::onest_line(size)))
}

/// The sheet of a programme (`LiveDetailBody` in the Mac's menu box, `MenuAtPointer`): "Serie \u{b7} Folge", time and genre,
/// the text; while it airs the bar and one button. The margin is the same on all four sides: on the Mac the title touches the
/// box's top edge, a flaw that is not taken over. The box hangs 18 under the click and stays 12 inside the window; a taller
/// one scrolls.
fn info_sheet(cx: &Cx, env: &Env, info: &Info) -> Node {
    let d = &info.detail;
    let inner = INFO_W - 2.0 * INFO_EDGE;
    let name = programme_name(&d.title, d.episode.as_deref());
    let mut height = 0.0_f32;
    let mut line =
        |s: &str, style: swiftly_text::TextStyle, ink: swiftly_design::Colour, top: f32| {
            height += top
                + cx.measure_text(
                    s,
                    &style,
                    None,
                    swiftly_layout::Proposal::new(Some(inner), None),
                )
                .h;
            Node::text(cx, s, &style, color(ink), None, swiftly_text::Align::Start)
                .frame(Some(inner), None, Alignment::LEADING)
                .padding(ins(top, 0.0, 0.0, 0.0))
        };
    // `Theme.rail` with `lockRail`, `Theme.small` with the figures of one width, `Theme.body`.
    let mut col = vec![
        line(
            &name,
            info_style(20.0, 600, -0.33),
            color::TEXT_PRIMARY,
            0.0,
        )
        .key("info.title"),
    ];
    if !d.meta.is_empty() {
        let style = info_style(13.0, 400, 0.0).with_tabular();
        col.push(line(&d.meta, style, color::TEXT_TERTIARY, 4.0).key("info.meta"));
    }
    let overview = d
        .overview
        .as_deref()
        .map(|o| line(o, info_style(15.0, 400, 0.0), color::TEXT_PRIMARY, 12.0));
    if let Some(share) = info.progress {
        height += 12.0;
        col.push(
            Node::rect(swiftly_render::Color::new(1.0, 1.0, 1.0, 0.28), 2.0)
                .frame(Some(inner), Some(4.0), Alignment::LEADING)
                .overlay(
                    Node::rect(color(crate::look_glow::accent()), 2.0).frame(
                        Some(inner * share.clamp(0.0, 1.0)),
                        Some(4.0),
                        Alignment::LEADING,
                    ),
                    Alignment::LEADING,
                )
                .key("info.bar")
                .padding(ins(8.0, 0.0, 0.0, 0.0)),
        );
    }
    col.extend(overview);
    if d.airing {
        height += 20.0 + 52.0;
        let label = swiftly_l10n::tr("Einschalten");
        col.push(
            crate::home::text_onest_fit(
                cx,
                label,
                swiftly_design::TextStyle {
                    size: swiftly_design::tokens_generated::desktop::TEXT_HEADING_CATEGORY.size,
                    weight: 600,
                    tracking: 0.15,
                    uppercase: false,
                },
                crate::look_glow::on_accent(),
                swiftly_text::Align::Center,
            )
            .frame(Some(inner), Some(52.0), Alignment::CENTER)
            .background(
                Node::rect(swiftly_render::Color::WHITE, 16.0),
                Alignment::CENTER,
            )
            .hover_surface(
                swiftly_render::Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                16.0,
            )
            .a11y(A11yNode::new("", Role::Button, label))
            .key("info.play")
            .on_tap(Action::from("info.play"))
            .padding(ins(20.0, 0.0, 0.0, 0.0)),
        );
    }
    height += 2.0 * INFO_EDGE;
    let body = Node::vstack(Align::Start, Some(0.0), col)
        .padding(ins(INFO_EDGE, INFO_EDGE, INFO_EDGE, INFO_EDGE));
    let h = height.min(env.size.h - 24.0);
    let body = if h < height {
        Node::scroll(Axis::Vertical, None, body)
            .key("info-scroll")
            .frame(Some(INFO_W), Some(h), Alignment::TOP_LEADING)
    } else {
        body
    };
    crate::load_panel::at_click(
        crate::load_panel::raised_card(body, INFO_W, &name),
        (INFO_W, h),
        info.at,
        env,
        "load.close",
    )
}

fn view(
    p: &Parts,
    env: &Env,
    cx: &Cx,
    icons: &swiftly_ui::icons::Icons,
    hub: &HubSlot,
    art: &std::cell::OnceCell<crate::detail_screen::Art>,
) -> Node {
    let page = view_page(p, env, cx, icons, hub);
    let deeper = (p.edit || p.channel.is_some()).then(|| {
        let k = crate::detail_screen::Kit {
            cx,
            env,
            lk: crate::detail_screen::look(env),
            // The frame of a pushed page asks for it, nothing here draws its pictures.
            art: art.get_or_init(|| crate::detail_screen::Art::new(cx)),
            icons,
            hold_mood: false,
        };
        match &p.channel {
            Some(id) => channel_page(&k, &p.snap, id, p.bar, hub.borrow().as_deref()),
            None => edit_page(&k, &p.snap, p.bar),
        }
    });
    let page = crate::desk::lay(page, deeper, Alignment::TOP_LEADING);
    let sheet = p.info.as_ref().map(|i| info_sheet(cx, env, i));
    let page = crate::desk::over(page, sheet, Alignment::TOP_LEADING);
    crate::desk::over(page, p.menu.overlay(cx, env), Alignment::TOP_LEADING)
}

fn view_page(
    p: &Parts,
    env: &Env,
    cx: &Cx,
    icons: &swiftly_ui::icons::Icons,
    hub: &HubSlot,
) -> Node {
    hub.begin_build();
    let hub = hub.borrow().clone();
    let f: Fm = forms::fm(env);
    let s = &p.snap;
    // The wide page margin of the Catalyst pages (`Theme.margin(wide: true)`), for the chips and the grid.
    let edge = crate::desk::EDGE;
    // The Catalyst page (`LiveTVView.gridPage`): no title, no search and no mode switch here (the top row of the suite carries
    // the search field and the profile picture; the list is the phone's); the group chips with the day chip behind them
    // (`chips(days:)`, `AppParts.chip`), the status line's room under them, then the guide.
    let mut chip_row: Vec<Node> = Vec::new();
    if p.searching {
        // A search started from a programme ("Sendung suchen"): the field stands before the chips.
        chip_row.push(crate::browse::search_field_mac(cx, icons, &p.field).frame(
            Some(300.0),
            None,
            Alignment::LEADING,
        ));
    }
    for (id, title) in &s.groups {
        let asset = (id.as_str() == swiftly_livetv::groups::FAVOURITES).then_some("star");
        chip_row.push(crate::browse::pad_chip(
            cx,
            icons,
            asset,
            title,
            *id == s.active,
            &format!("group:{id}"),
        ));
    }
    if p.mode == Mode::Guide && s.days.len() > 1 {
        let label = s
            .days
            .iter()
            .find(|d| d.on)
            .map_or_else(|| swiftly_l10n::t("Heute"), |d| d.label.clone());
        chip_row.push(crate::browse::pad_chip(
            cx,
            icons,
            Some("calendar-blank"),
            &label,
            false,
            "day.open",
        ));
    }
    // No group or day to choose, no chips; while the groups are still to come their room is kept.
    let header = if s.no_channels()
        || (chip_row.is_empty() && !matches!(s.page, None | Some(PageState::Loading)))
    {
        Node::fixed(0.0, CHIPS_TOP - CHIPS_PAD)
    } else {
        Node::scroll(
            Axis::Horizontal,
            None,
            Node::hstack(Align::Center, Some(8.0), chip_row),
        )
        .key("live-chips")
        .frame(None, Some(CHIPS_H), Alignment::LEADING)
        .padding(ins(CHIPS_TOP, edge, 0.0, edge))
    };
    let mut col = vec![header];
    if let Some(PageState::Rows(rows)) = &s.page {
        // `LiveTVView.statusLine`: one quiet line of the core, its room kept while there is nothing to say.
        let mut line = Vec::new();
        if let Some(status) = &rows.status {
            let small = (13.0, 400, 0.0);
            line.push(onest_text(
                cx,
                &status.text,
                small,
                color::TEXT_SECONDARY,
                false,
            ));
            if let Some(label) = &status.refresh_label {
                line.push(
                    onest_text(cx, label, small, color::TEXT_PRIMARY, false)
                        .a11y(A11yNode::new("", Role::Button, label.clone()))
                        .key("retry")
                        .on_tap(Action::from("retry"))
                        .hover_grow(),
                );
            }
        }
        col.push(
            Node::hstack(Align::Center, Some(8.0), line)
                .padding(ins(8.0, edge, 0.0, edge))
                .frame(None, Some(BELOW_CHIPS), Alignment::TOP_LEADING)
                .key("live-status"),
        );
    } else {
        col.push(Node::fixed(0.0, HEADER_GAP));
    }
    let whole = |page: Node| {
        // `wholePage(...)` centres itself in the room under the header, 28 from either side.
        fill_frame(page, Alignment::CENTER)
            .padding(ins(0.0, edge, 0.0, edge))
            .key("live-notice")
    };
    let body = match &s.page {
        // "Sender bearbeiten" covers this page and says the same: one page, one button.
        _ if p.edit && s.edit.is_empty() => Node::fixed(0.0, 0.0),
        None | Some(PageState::Loading) => loading_grid(),
        Some(PageState::Empty(n) | PageState::AllHidden(n) | PageState::NoSearchHits(n)) => {
            whole(notice_page(cx, icons, n))
        }
        Some(PageState::Offline(t) | PageState::Error(t)) => {
            whole(trouble_page(cx, icons, t.trouble))
        }
        Some(PageState::Rows(_) | PageState::Search(_)) if p.mode == Mode::List => {
            list(cx, &f, s, p.listed, edge, hub.as_deref())
        }
        // The grid holds the chosen group only: channels a search found show as the list, or they would stay out of sight.
        Some(PageState::Search(found)) if !found.channel_ids.is_empty() => {
            list(cx, &f, s, p.listed, edge, hub.as_deref())
        }
        Some(PageState::Rows(_) | PageState::Search(_)) => grid(
            cx,
            &f,
            icons,
            s,
            edge,
            p.off_now,
            (p.scroll_x as f32, p.covered),
            hub.as_deref(),
        ),
    };
    col.push(body);
    let page = Node::vstack(Align::Start, Some(0.0), col);
    let page =
        crate::look_glow::behind(fill_frame(page, Alignment::TOP_LEADING), p.glow, env.size.w);
    fill_frame(page, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

fn list(
    cx: &Cx,
    f: &Fm,
    s: &Snap,
    built: (u32, u32),
    edge: f32,
    hub: Option<&crate::hub::ImageHub>,
) -> Node {
    // A list that got shorter under a deep scroll still shows its last rows.
    let count = (built.1 as usize).min(s.rows.len());
    let from = (built.0 as usize).min(s.rows.len() - count);
    let below = s.rows.len() - count - from;
    let room = |rows: usize, key: &'static str| {
        (rows > 0).then(|| Node::fixed(1.0, LIST_ROW_H * rows as f32).key(key))
    };
    let shown = s.rows[from..from + count].iter().map(|r| {
        let under = match (&r.now, &r.remaining) {
            (Some(n), Some(t)) => format!("{n} \u{b7} {t}"),
            (Some(n), None) => n.clone(),
            _ => swiftly_l10n::t("Keine Programmdaten"),
        };
        let bar = Node::rect(color(crate::look_glow::accent()), 1.5)
            .frame(
                Some(360.0 * r.progress.clamp(0.0, 1.0)),
                Some(3.0),
                Alignment::LEADING,
            )
            .frame(Some(360.0), Some(3.0), Alignment::LEADING)
            .background(
                Node::rect(rgba(color::TEXT_PRIMARY, 0.2), 1.5),
                Alignment::CENTER,
            );
        let mut lines = vec![
            text(
                cx,
                &r.name,
                st(15.0, 600),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            text(
                cx,
                &under,
                st(13.0, 400),
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
        ];
        if r.now.is_some() {
            lines.push(bar);
        }
        let n = Node::hstack(
            Align::Center,
            Some(12.0),
            vec![
                text(
                    cx,
                    &r.number,
                    st(13.0, 500),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::End,
                )
                .frame(Some(44.0), None, Alignment::TRAILING),
                tile(cx, hub, r.logo.as_ref(), &r.initials, r.hue),
                Node::vstack(Align::Start, Some(3.0), lines),
            ],
        )
        .padding(ins(8.0, 10.0, 8.0, 10.0))
        .frame(None, Some(LIST_ROW_H), Alignment::LEADING)
        .a11y(A11yNode::new("", Role::Button, r.label.as_str()));
        forms::row_wash(forms::tappable_kb(n, f, &format!("row:{}", r.id), 10.0))
            .on_secondary(Action::from(format!("ctx:{}", r.id).as_str()))
    });
    let rows: Vec<Node> = room(from, "list-above")
        .into_iter()
        .chain(shown)
        .chain(room(below, "list-below"))
        .collect();
    let col =
        Node::vstack(Align::Start, Some(0.0), rows).padding(ins(0.0, edge - 10.0, 24.0, edge));
    Node::scroll(Axis::Vertical, None, col).key("live-scroll")
}

#[allow(clippy::too_many_arguments)] // one value per input of the picture, grouping them would only move the list
fn grid(
    cx: &Cx,
    f: &Fm,
    _icons: &swiftly_ui::icons::Icons,
    s: &Snap,
    edge: f32,
    off_now: bool,
    (scroll_x, covered): (f32, bool),
    hub: Option<&crate::hub::ImageHub>,
) -> Node {
    // The guide of `LiveGuideGrid.swift` with the tokens of `LiveGuideSpec`: tiles 76 high on rows 80 apart, 5 pt a minute,
    // a 28 high ruler, the channel column 112 wide.
    let now_x = PER_MIN * s.now_min as f32;
    let mut names = Vec::new();
    let mut lanes = Vec::new();
    // The rows that are not built keep their room above and below.
    let above = ROW_H * s.grid_first as f32;
    if s.grid_first > 0 {
        names.push(Node::fixed(NAME_W, above).key("live-above"));
        lanes.push(Node::fixed(1.0, above).key("live-above"));
    }
    for (at_row, g) in s.grid.iter().enumerate() {
        let ri = s.grid_first as usize + at_row;
        let mut cells = Vec::new();
        let mut at = 0.0_f32;
        for (ci, c) in g.cells.iter().enumerate() {
            let (a, b) = (c.start, c.end.min(s.window_min));
            if b <= a {
                continue;
            }
            // A long stretch is drawn as several round cells, never one strip whose rounded ends are far off screen. All of
            // them take the press, but it is one programme: a screen reader hears the first cell in sight, or the last one.
            let mut heard = false;
            let mut from = a;
            while from < b {
                let to = (from + SEGMENT_MIN).min(b);
                let first = from == a;
                let x = from as f32 * PER_MIN;
                if x > at {
                    cells.push(Node::fixed(x - at, 1.0));
                }
                let w = ((to - from) as f32 * PER_MIN - GAP).max(1.0);
                let mut n = guide_tile(cx, f, c, ri, ci, x, w, first, now_x, scroll_x);
                if !first {
                    n = n.key(format!("cell:{ri}:{ci}:{from}").as_str());
                }
                if heard || (to < b && x + w <= scroll_x) {
                    n = n.a11y_hidden();
                } else {
                    heard = true;
                }
                cells.push(n);
                cells.push(Node::fixed(GAP, 1.0));
                at = to as f32 * PER_MIN;
                from = to;
            }
        }
        // `LiveLogoImage` (32 x 24) in the channel column: the picture sits free, initials only stand in for a missing one;
        // number (`captionSmall`, tertiary) over the name (`captionMedium`, primary, two lines).
        let logo = guide_logo(cx, hub, g.logo.as_ref(), &g.initials);
        let name = Node::hstack(
            Align::Center,
            Some(4.0),
            vec![
                logo,
                Node::vstack(
                    Align::Start,
                    Some(0.0),
                    vec![
                        onest_text(cx, &g.number, (13.0, 400, 0.09), color::TEXT_TERTIARY, true),
                        onest_lines(cx, &g.name, (13.0, 400, 0.1), color::TEXT_PRIMARY, 2),
                    ],
                )
                .frame(Some(NAME_W - 8.0 - 32.0 - 4.0), None, Alignment::LEADING),
            ],
        )
        .padding(ins(0.0, 4.0, 0.0, 4.0))
        .frame(Some(NAME_W), Some(TILE_ROW), Alignment::LEADING)
        .a11y(A11yNode::new("", Role::Button, g.name.as_str()));
        names.push(
            forms::tappable_kb(name, f, &format!("name:{}", g.id), 8.0)
                // `.swiftlyContextMenu { LiveChannelActions }` on the channel column.
                .on_secondary(Action::from(format!("ctx:{}", g.id).as_str()))
                .frame(Some(NAME_W), Some(ROW_H), Alignment::TOP_LEADING),
        );
        lanes.push(
            Node::hstack(Align::Start, Some(0.0), cells)
                .frame(None, Some(ROW_H), Alignment::TOP_LEADING)
                .key(format!("lane:{ri}").as_str()),
        );
    }
    let below = ROW_H * s.grid_total as f32 - above - ROW_H * s.grid.len() as f32;
    if below > 0.0 {
        names.push(Node::fixed(NAME_W, below).key("live-below"));
        lanes.push(Node::fixed(1.0, below).key("live-below"));
    }
    // The lanes scroll sideways beside a fixed name column; the now line crosses all of them.
    let rows_h = ROW_H * s.grid_total as f32;
    let width = PER_MIN * s.window_min as f32;
    let lanes = Node::vstack(Align::Start, Some(0.0), lanes).frame(
        Some(width),
        None,
        Alignment::TOP_LEADING,
    );
    // The line in the rows is the accent at `guideNowLineRowAlpha` (0.45), its head in the ruler the full accent.
    let line_rows = Node::rect(rgba_of(crate::look_glow::accent(), 0.45), 0.0)
        .frame(Some(2.0), Some(rows_h), Alignment::TOP_LEADING)
        .padding(ins(0.0, now_x, 0.0, 0.0))
        .frame(Some(width), Some(rows_h), Alignment::TOP_LEADING);
    let lanes = lanes.overlay(line_rows, Alignment::TOP_LEADING);
    let side = Node::scroll(Axis::Horizontal, None, lanes).key("live-guide-h");
    let both = Node::hstack(
        Align::Start,
        Some(0.0),
        vec![Node::vstack(Align::Start, Some(0.0), names), side],
    )
    .padding(ins(0.0, edge, 24.0, 0.0));
    // The ruler stays under the chips while the rows scroll and cuts them at its lower edge (`LiveGuideRuler`, `TopCut`).
    let page = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            guide_ruler(cx, s, now_x, scroll_x, covered).padding(ins(0.0, edge, 0.0, 0.0)),
            Node::scroll(Axis::Vertical, None, both).key("live-scroll"),
        ],
    );
    if !off_now {
        return crate::desk::lay(page, None, Alignment::BOTTOM_TRAILING);
    }
    // "Jetzt" (`LiveGuideGrid`): a raised capsule at the bottom right, `labelActionSmall`, `Spacing.md` from the corner.
    let high = forms::onest_line(15.0) + 2.0 * 8.0;
    let pill = onest_text(
        cx,
        swiftly_l10n::tr("Jetzt"),
        (15.0, 600, 0.13),
        color::TEXT_PRIMARY,
        false,
    )
    .padding(ins(0.0, 12.0, 0.0, 12.0))
    .frame(None, Some(high), Alignment::CENTER)
    .background(
        Node::rect(color(color::SURFACE_RAISED), high / 2.0),
        Alignment::CENTER,
    )
    // The capsule is as high as its word, the target 44 (`controlHeight`).
    .frame(None, Some(44.0), Alignment::CENTER)
    .a11y(A11yNode::new("", Role::Button, swiftly_l10n::tr("Jetzt")))
    .key("jetzt")
    .on_tap(Action::from("jetzt"))
    .padding(ins(0.0, 0.0, 12.0, 12.0));
    // `SwiftlyMotion.appear(anchor: .bottomTrailing)` with `SwiftlyMotion.quick`.
    let pill = pill
        .appear_from(feel::PANEL_EXPAND_SCALE, 0.0)
        .exit_to(feel::PANEL_EXPAND_SCALE, 0.0)
        .scale_about(1.0, 1.0)
        .opacity(1.0, feel::hover())
        .with_parent()
        .key("jetzt.in");
    crate::desk::lay(page, Some(pill), Alignment::BOTTOM_TRAILING)
}

/// Where a ruler label stands right of the channel column and how much of it shows. Past the left edge it sticks there until
/// the next one comes too close, and it gives way to the now tag; both fade over `guideFadeSpan` (24).
fn ruler_label(tick: f32, next: f32, tag: f32, scroll_x: f32) -> (f32, f32) {
    const FADE: f32 = 24.0;
    let at = tick.max(scroll_x);
    let stuck = if tick >= scroll_x {
        1.0
    } else {
        ((next - scroll_x - TICK_LABEL) / FADE).clamp(0.0, 1.0)
    };
    let half = TICK_LABEL / 2.0 + 8.0;
    let clear = (tag - half - (at + TICK_LABEL)).max(at - (tag + half));
    (at - scroll_x, stuck * (clear / FADE).clamp(0.0, 1.0))
}

/// The guide's ruler (`LiveGuideRuler`): the half hours, the head of the now line and the time on it. It stands above the rows
/// and follows their sideways scroll. At rest it is clear, so the page's glow runs on behind it; `covered`, with rows scrolled
/// under it, it stands on the page's ground.
fn guide_ruler(cx: &Cx, s: &Snap, now_x: f32, scroll_x: f32, covered: bool) -> Node {
    let accent = crate::look_glow::accent();
    let tag = now_x + 1.0;
    let mut parts = Vec::new();
    for (i, (m, label)) in s.ruler.iter().enumerate() {
        let next = s
            .ruler
            .get(i + 1)
            .map_or(f32::INFINITY, |(m, _)| *m as f32 * PER_MIN);
        let tag = if s.now_label.is_empty() {
            f32::NEG_INFINITY
        } else {
            tag
        };
        let (x, shown) = ruler_label(*m as f32 * PER_MIN, next, tag, scroll_x);
        if shown <= 0.0 {
            continue;
        }
        // `captionSmall` (Onest 13 regular, 0.09) `.monospacedDigit()` in `textTertiary`, 4 right of the tick (`Spacing.xs`),
        // 6 from the top (`LiveGuideSpec.tickTop`).
        parts.push(
            onest_text(cx, label, (13.0, 400, 0.09), color::TEXT_TERTIARY, true)
                .fixed_size(true, false)
                .frame(Some(TICK_LABEL), None, Alignment::LEADING)
                .tooltip(label.as_str())
                .opacity(shown, Motion::Instant)
                .offset(NAME_W + x + 4.0, 6.0, Motion::Instant)
                .key(format!("ruler:{m}").as_str()),
        );
    }
    parts.push(
        Node::rect(color(accent), 0.0)
            .frame(Some(2.0), Some(RULER_H), Alignment::TOP_LEADING)
            .offset(NAME_W + now_x - scroll_x, 0.0, Motion::Instant)
            .key("ruler-now"),
    );
    // The now tag: `captionSmall` on the accent in `textOnAccent`, `Spacing.sm` either side, `ruler - sm` high, `Spacing.xs`
    // from the top, centred on the line.
    if !s.now_label.is_empty() {
        let small = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
            size: swiftly_design::tokens_generated::touch::TEXT_CAPTION_DEFAULT.size,
            weight: 400,
            tracking: 0.09,
            uppercase: false,
        })
        .onest()
        .with_tabular();
        let free = swiftly_layout::Proposal::NIL;
        let tag_w = cx.measure_text(&s.now_label, &small, Some(1), free).w + 16.0;
        parts.push(
            onest_text(
                cx,
                &s.now_label,
                (13.0, 400, 0.09),
                crate::look_glow::on_accent(),
                true,
            )
            .fixed_size(true, false)
            .padding(ins(0.0, 8.0, 0.0, 8.0))
            .frame(None, Some(RULER_H - 8.0), Alignment::CENTER)
            .background(
                Node::rect(color(accent), (RULER_H - 8.0) / 2.0),
                Alignment::CENTER,
            )
            .offset(NAME_W + tag - scroll_x - tag_w / 2.0, 4.0, Motion::Instant)
            .key("ruler-tag"),
        );
    }
    crate::browse::wide(
        Node::zstack(Alignment::TOP_LEADING, parts),
        Alignment::TOP_LEADING,
    )
    .frame(None, Some(RULER_H), Alignment::TOP_LEADING)
    .background(
        Node::rect(color(color::SURFACE_BASE), 0.0)
            .opacity(if covered { 1.0 } else { 0.0 }, feel::hover()),
        Alignment::CENTER,
    )
    .clipped()
    .key("live-ruler")
}

/// A channel's logo in the guide (`LiveLogoImage(width: 32, height: 24)`): the picture free on the page, the initials on a
/// quiet surface only when there is none.
fn guide_logo(
    cx: &Cx,
    hub: Option<&crate::hub::ImageHub>,
    logo: Option<&swiftly_vm::ImageRef>,
    initials: &str,
) -> Node {
    let fallback = || {
        onest_text(cx, initials, (11.0, 600, 0.0), color::TEXT_SECONDARY, false)
            .frame(Some(32.0), Some(24.0), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_CONTROL), swiftly_ui::corner::CONTROL),
                Alignment::CENTER,
            )
    };
    match (hub, logo) {
        (Some(h), Some(l)) => {
            // `NetworkImage(art: .fit)`: the logo whole in the 32 x 24 box.
            let (slot, w, h) = h.slot_fit(Some(l), 32.0, 24.0, swiftly_images::Priority::Visible);
            remote_node(slot, w, h, 0.0, fallback).frame(Some(32.0), Some(24.0), Alignment::CENTER)
        }
        _ => fallback(),
    }
}

/// How far a tile's words slide to the right so that they stay in view (`stickyNear` in `LiveGuideGrid.swift`): they start
/// `lead` into the tile at `x`, want to stand `edge` right of the visible left edge and may slide at most `room`.
fn words_slide(scroll_x: f32, x: f32, lead: f32, edge: f32, room: f32) -> f32 {
    (scroll_x + edge - (x + lead)).clamp(0.0, room.max(0.0))
}

/// Where the visible part of a tile ends at rest, with the now line `NOW_LEAD` right of the channel column. Measured from the
/// rest position and not from where the guide stands: the running tile's title keeps its width while the guide scrolls.
fn rest_visible(x: f32, w: f32, now_x: f32) -> f32 {
    x + w - (now_x - NOW_LEAD).max(0.0)
}

/// How much of a title still shows when `visible` points of its tile are left on the screen: it fades out over 24 points
/// (`guideFadeSpan`) once less is left than the words need, instead of standing there cut.
fn words_fade(visible: f32, words: f32) -> f32 {
    ((visible - words - 8.0) / 24.0 + 1.0).clamp(0.0, 1.0)
}

/// How a title `natural` wide stands in a box of `box_w`: its lines and its width. Whole when it fits, else cut where enough of
/// it stays readable (no wider than `CUT_TEXT`, two lines from a box of 140), else nothing. The running programme's tile never
/// stays empty: its title is cut to the box, however short (`ViewThatFits` in `LiveGuideChannelLine.tile`).
fn title_fit(natural: f32, box_w: f32, airing: bool) -> (usize, f32) {
    const MIN_CUT: f32 = 100.0;
    const CUT_TEXT: f32 = 120.0;
    if natural <= box_w {
        (1, natural.ceil())
    } else if box_w >= MIN_CUT {
        (if box_w < 140.0 { 1 } else { 2 }, box_w.min(CUT_TEXT))
    } else if airing {
        (1, box_w)
    } else {
        (1, 0.0)
    }
}

/// How wide the name of a running tile with little left may be: what shows of the tile at rest or `visible` now, the larger;
/// 0 where too little for words. The same rule as Android's `guideShortBox` and Apple's `liveGuideShortBox`.
fn short_box(w: f32, rest_visible: f32, visible: f32) -> f32 {
    let room = (w - 8.0).min(rest_visible.max(visible) - 12.0);
    if room >= 40.0 { room } else { 0.0 }
}

/// The room for a title in its tile. The running one's is no wider than what shows at rest, or it would stand there faded out.
fn title_box(room: f32, airing: bool, rest_visible: f32) -> f32 {
    let most = room.min(320.0);
    if airing {
        most.min(rest_visible - 8.0).max(0.0)
    } else {
        most
    }
}

/// One programme tile of the guide (`LiveGuideChannelLine.tile`): three grounds (running, later, and a faint one where the
/// server has no data), the title sticking to the visible left edge while the tile reaches past it, a title that does not fit
/// cut with an ellipsis, and left out where too little room is left.
#[allow(clippy::too_many_arguments)] // the geometry of one tile
fn guide_tile(
    cx: &Cx,
    f: &Fm,
    c: &Cell,
    ri: usize,
    ci: usize,
    x: f32,
    w: f32,
    first: bool,
    now_x: f32,
    scroll_x: f32,
) -> Node {
    const MIN_TEXT: f32 = 56.0;
    let corner = swiftly_ui::corner::CONTROL;
    let fill = if c.gap {
        rgba(color::SURFACE_CONTROL, 0.3)
    } else if c.airing {
        color(color::SURFACE_CONTROL)
    } else {
        rgba(color::SURFACE_CONTROL, 0.6)
    };
    let ink = if c.gap {
        color::TEXT_TERTIARY
    } else if c.airing {
        color::TEXT_PRIMARY
    } else {
        color::TEXT_SECONDARY
    };
    let title = if c.gap {
        swiftly_l10n::t("Keine Daten")
    } else {
        c.title.clone()
    };
    // The now line crosses the running cell: its text starts right of the line, unless that leaves too little room.
    let line_clear = if x + w - now_x > 60.0 && c.airing && x <= now_x {
        now_x - x + 2.0 + 6.0
    } else {
        0.0
    };
    let lead = line_clear.max(8.0);
    let room = (w - lead - 6.0).max(0.0);
    let rest_visible = rest_visible(x, w, now_x);
    let box_w = title_box(room, c.airing && !c.gap, rest_visible);
    let running_short = c.airing && !c.gap && rest_visible < MIN_TEXT + 8.0 + lead;
    let narrow = room < MIN_TEXT || running_short;
    let narrow_box = if running_short {
        short_box(w, rest_visible, x + w - scroll_x)
    } else {
        (w - 10.0).max(0.0)
    };
    let show = (first || c.gap)
        && if running_short {
            narrow_box > 0.0
        } else {
            room >= MIN_TEXT || narrow_box >= 12.0
        };
    let words = if show && narrow {
        let shown = if c.gap { "\u{2026}" } else { title.as_str() };
        // The running tile's title floats from the visible left edge while the tile has room for it.
        let stick = if running_short {
            words_slide(scroll_x, x, 4.0, 4.0, w - 4.0 - narrow_box - 4.0)
        } else {
            0.0
        };
        onest_text(cx, shown, (13.0, 400, 0.1), ink, false)
            .frame(Some(narrow_box), Some(TILE_ROW), Alignment::LEADING)
            .padding(ins(
                0.0,
                if running_short { 4.0 } else { 5.0 } + stick,
                0.0,
                0.0,
            ))
    } else if show {
        let ts = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
            size: swiftly_design::tokens_generated::touch::TEXT_CAPTION_DEFAULT.size,
            weight: 400,
            tracking: 0.1,
            uppercase: false,
        })
        .onest();
        let natural = cx
            .measure_text(&title, &ts, Some(1), swiftly_layout::Proposal::NIL)
            .w;
        let (lines, width) = title_fit(natural, box_w, c.airing && !c.gap);
        let slide = room - width;
        let stick = words_slide(scroll_x, x, lead, 8.0, slide);
        let words = onest_lines(cx, &title, (13.0, 400, 0.1), ink, lines)
            .frame(Some(width), Some(TILE_ROW), Alignment::LEADING)
            .padding(ins(0.0, lead + stick, 0.0, 0.0));
        words.opacity(
            words_fade(x + w - scroll_x, width),
            swiftly_ui::Motion::Instant,
        )
    } else {
        Node::fixed(0.0, 0.0)
    };
    let n = words
        .frame(Some(w), Some(TILE_ROW), Alignment::LEADING)
        .background(Node::rect(fill, corner), Alignment::CENTER)
        .clipped()
        .tooltip(c.label.as_str())
        .a11y(A11yNode::new("", Role::Button, c.label.as_str()));
    forms::tappable_kb(n, f, &format!("cell:{ri}:{ci}"), corner)
}

fn rgba_of(c: swiftly_design::Colour, a: f32) -> swiftly_render::Color {
    let _ = c;
    let mut out = color(c);
    out.a = a;
    out
}

/// "Sender bearbeiten" (`LiveEditChannels`): one card with a switch row per channel of the server, the hidden ones last.
fn edit_page(k: &crate::detail_screen::Kit, s: &Snap, strength: u8) -> Node {
    let f: Fm = forms::fm(k.env);
    let mut rows = Vec::new();
    for (i, r) in s.edit.iter().enumerate() {
        if i > 0 {
            rows.push(row_line());
        }
        rows.push(forms::row_kb(
            k.cx,
            k.icons,
            &f,
            &format!("edit.show:{}", r.id),
            if r.favourite {
                "heart.fill"
            } else {
                "television"
            },
            &r.name,
            Some(&r.number),
            forms::Trail::Switch(r.visible),
            true,
        ));
    }
    // `CardView`: `Theme.groupsArea`, `cornerCard`, the page margin on both sides.
    let corner = swiftly_ui::corner::CARD;
    let card = crate::browse::wide(
        Node::vstack(Align::Start, Some(0.0), rows).clipped_rounded(corner),
        Alignment::TOP_LEADING,
    )
    .background(
        Node::rect(color(color::SURFACE_GROUP), corner),
        Alignment::CENTER,
    )
    .key("edit-card")
    .padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge));
    let card = if s.edit.is_empty() {
        // Opened from the profile this can be the first page that needs the channels: it says what the list is doing.
        let width = (k.env.size.w - 2.0 * k.lk.edge).max(0.0);
        match state_page(k.cx, k.icons, s.page.as_ref()) {
            Some(page) => page
                .frame(
                    Some(width),
                    Some((k.env.size.h - EDIT_HEAD).max(0.0)),
                    Alignment::CENTER,
                )
                .key("edit-notice"),
            None => loading_rows(width),
        }
        .padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge))
    } else {
        card
    };
    sub_page(k, swiftly_l10n::tr("Sender bearbeiten"), card, strength)
}

/// `SeparatorLine`: `border.hairline`, one point, 20 from the start.
fn row_line() -> Node {
    forms::separator_line_full().padding(ins(0.0, 20.0, 0.0, 0.0))
}

/// A page one level deeper over the Live TV page (`Subpage`): the way back, the title and `body` in one scroll view. The page
/// under it stays where it was and is out of reach.
fn sub_page(k: &crate::detail_screen::Kit, title: &str, body: Node, strength: u8) -> Node {
    let column = Node::vstack(
        Align::Start,
        Some(crate::pages_screen::TITLE_TO_GRID),
        vec![
            crate::pages_screen::pushed_header(k, title, None),
            // `contentMargins(.bottom, Theme.stripHeight + 12)`: 49 on the Mac.
            body.padding(ins(0.0, 0.0, 49.0 + 12.0, 0.0)),
        ],
    );
    let scroll = Node::scroll(
        Axis::Vertical,
        None,
        crate::browse::wide(column, Alignment::TOP_LEADING),
    )
    .key("live-sub-scroll");
    let ground =
        Node::rect(color(color::SURFACE_BASE), 0.0).on_tap_silent(Action::from("sub-ground"));
    let page = fill_frame(scroll, Alignment::TOP_LEADING).overlay(
        crate::detail_screen::top_bar(k, title, crate::home::HeadBar::subpage(strength), None),
        Alignment::TOP,
    );
    fill_frame(
        Node::zstack(Alignment::TOP_LEADING, vec![ground, page]),
        Alignment::TOP_LEADING,
    )
}

/// "Programm von \u{2026}" (`LiveChannelPage`): the logo and number with the heart, "Einschalten", then the channel's programme in
/// the window of the guide. What airs now tunes, a later one opens its sheet.
fn channel_page(
    k: &crate::detail_screen::Kit,
    s: &Snap,
    id: &str,
    strength: u8,
    hub: Option<&crate::hub::ImageHub>,
) -> Node {
    let cx = k.cx;
    let edge = k.lk.edge;
    let f: Fm = forms::fm(k.env);
    let mut col = Vec::new();
    let channel = channel_row(s, id);
    if let Some(c) = &channel {
        let heart = k
            .icons
            .node(
                if c.favourite { "heart.fill" } else { "heart" },
                22.0,
                !c.favourite,
                color(color::TEXT_PRIMARY),
            )
            .frame(Some(44.0), Some(44.0), Alignment::CENTER)
            .a11y_label(
                Role::Button,
                if c.favourite {
                    swiftly_l10n::t("Aus Favoriten")
                } else {
                    swiftly_l10n::t("Zu Favoriten")
                },
            )
            .key("prog.fav")
            .on_tap(Action::from("prog.fav"))
            .hover_grow();
        let number =
            swiftly_l10n::t_args("Sender %@", &[swiftly_l10n::Arg::from(c.number.as_str())]);
        col.push(
            Node::hstack(
                Align::Center,
                Some(12.0),
                vec![
                    free_logo(cx, hub, c),
                    onest_text(cx, &number, (13.0, 400, 0.0), color::TEXT_SECONDARY, true),
                    Node::rest(),
                    heart,
                ],
            )
            .padding(ins(0.0, edge, 0.0, edge)),
        );
        let label = swiftly_l10n::tr("Einschalten");
        let w = (k.env.size.w - 2.0 * edge).max(0.0);
        col.push(
            crate::detail_screen::txt_onest(
                cx,
                label,
                st(17.0, 600),
                crate::look_glow::on_accent(),
                Some(1),
            )
            .frame(Some(w), Some(52.0), Alignment::CENTER)
            .background(
                Node::rect(swiftly_render::Color::WHITE, 16.0),
                Alignment::CENTER,
            )
            .a11y_label(Role::Button, label)
            .key("prog.play")
            .on_tap(Action::from("prog.play"))
            .hover_surface(rgba(color::SURFACE_BASE, 0.10), 16.0)
            .press_style(swiftly_ui::interact::PressStyle::Primary)
            .padding(ins(16.0, edge, 0.0, edge)),
        );
    }
    if let Some(g) = s.grid.iter().find(|g| g.id == id) {
        let mut rows = Vec::new();
        for (ci, c) in g.cells.iter().enumerate().filter(|(_, c)| !c.gap) {
            let row = Node::vstack(
                Align::Start,
                Some(4.0),
                vec![
                    onest_text(cx, &c.title, (15.0, 600, 0.0), color::TEXT_PRIMARY, false),
                    onest_text(cx, &c.label, (13.0, 400, 0.0), color::TEXT_TERTIARY, true),
                ],
            )
            .padding(ins(12.0, edge, 12.0, edge));
            let row = forms::tappable_kb(
                crate::browse::wide(row, Alignment::LEADING),
                &f,
                &format!("prog:{ci}"),
                0.0,
            )
            .hover_surface(
                rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                0.0,
            )
            .press_style(swiftly_ui::interact::PressStyle::Row);
            rows.push(if rows.is_empty() {
                row
            } else {
                row.overlay(row_line(), Alignment::TOP_LEADING)
            });
        }
        let list = if rows.is_empty() {
            onest_text(
                cx,
                &swiftly_l10n::t("Keine Programmdaten"),
                (15.0, 400, 0.0),
                color::TEXT_SECONDARY,
                false,
            )
            .padding(ins(8.0, edge, 0.0, edge))
        } else {
            Node::vstack(Align::Start, Some(0.0), rows)
        };
        col.push(list.padding(ins(12.0, 0.0, 0.0, 0.0)));
    }
    let title = channel.map(|c| c.name).unwrap_or_default();
    sub_page(
        k,
        &title,
        Node::vstack(Align::Start, Some(0.0), col),
        strength,
    )
}

/// `LiveLogoImage` at 64 x 40: the logo free on the page; only the initials of a channel without one get a quiet plate.
pub(crate) fn free_logo(cx: &Cx, hub: Option<&crate::hub::ImageHub>, r: &Row) -> Node {
    const W: f32 = 64.0;
    const H: f32 = 40.0;
    let initials = || {
        onest_text(
            cx,
            &r.initials,
            (13.0, 600, 0.0),
            color::TEXT_SECONDARY,
            false,
        )
        .frame(Some(W), Some(H), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), swiftly_ui::corner::CONTROL),
            Alignment::CENTER,
        )
    };
    match (hub, r.logo.as_ref()) {
        (Some(h), Some(l)) => {
            let (slot, w, h) = h.slot_fit(Some(l), W, H, swiftly_images::Priority::Visible);
            remote_node(slot, w, h, 0.0, initials).frame(Some(W), Some(H), Alignment::CENTER)
        }
        _ => initials(),
    }
}

#[cfg(test)]
mod guide_words_tests {
    use super::{
        rest_visible, ruler_label, short_box, title_box, title_fit, words_fade, words_slide,
    };

    /// A label past the left edge sticks there in full, fades as the next one comes, and hides under the now tag.
    #[test]
    fn a_ruler_label_sticks_to_the_edge_and_gives_way() {
        let far = 5000.0;
        assert_eq!(ruler_label(150.0, 300.0, far, 100.0), (50.0, 1.0));
        assert_eq!(ruler_label(150.0, 300.0, far, 200.0), (0.0, 1.0));
        assert_eq!(ruler_label(150.0, 300.0, far, 244.0), (0.0, 0.5));
        assert_eq!(ruler_label(150.0, 300.0, far, 256.0), (0.0, 0.0));
        assert_eq!(ruler_label(150.0, 300.0, 170.0, 0.0).1, 0.0);
    }

    /// The running tile that ends 80 right of the now line shows 100 at rest, wherever the guide has been scrolled to.
    #[test]
    fn the_room_of_a_running_title_is_the_one_at_rest() {
        assert_eq!(rest_visible(0.0, 340.0, 260.0), 100.0);
        assert_eq!(
            rest_visible(0.0, 90.0, 10.0),
            90.0,
            "just after the guide's start nothing is scrolled away"
        );
    }

    #[test]
    fn a_title_fades_when_less_of_its_tile_is_left_than_it_needs() {
        assert_eq!(words_fade(300.0, 85.0), 1.0);
        assert_eq!(words_fade(93.0, 85.0), 1.0);
        assert_eq!(words_fade(81.0, 85.0), 0.5);
        assert_eq!(words_fade(69.0, 85.0), 0.0);
        assert_eq!(words_fade(-50.0, 85.0), 0.0);
    }

    /// F-343: a running programme with some minutes left had an empty tile when its title was longer than the box.
    #[test]
    fn the_running_title_is_cut_instead_of_left_out() {
        assert_eq!(title_fit(180.0, 70.0, true), (1, 70.0));
        assert_eq!(title_fit(180.0, 70.0, false), (1, 0.0), "a later one");
        assert_eq!(title_fit(60.4, 70.0, true), (1, 61.0), "it fits");
        assert_eq!(title_fit(180.0, 110.0, true), (1, 110.0));
        assert_eq!(title_fit(240.0, 200.0, true), (2, 120.0));
    }

    /// The rest of F-343: scrolled back to its start, a programme with 2 to 5 minutes left had an empty tile. The numbers are
    /// those of Android's `GuideWordsTest`.
    #[test]
    fn scrolled_back_a_short_running_tile_shows_its_name() {
        assert_eq!(short_box(176.0, 38.0, 38.0), 0.0, "no room at rest");
        assert_eq!(short_box(176.0, 38.0, 180.0), 168.0, "all of it shows");
        assert_eq!(short_box(176.0, 38.0, 90.0), 78.0, "half of it shows");
        assert_eq!(short_box(176.0, 56.0, 20.0), 44.0, "scrolled on");
    }

    /// A tile that began long ago has room to the left of the screen; its title counts only what shows at rest.
    #[test]
    fn the_running_title_is_not_faded_out_at_rest() {
        let (x, now_x) = (0.0, 260.0);
        for end in 312..700 {
            let w = end as f32;
            let visible = rest_visible(x, w, now_x);
            let width = title_fit(180.0, title_box(w - 14.0, true, visible), true).1;
            assert!(width > 0.0 && words_fade(visible, width) == 1.0, "{end}");
        }
    }

    /// Where the words start, from the visible left edge.
    fn seen(scroll_x: f32, x: f32, lead: f32, edge: f32, room: f32) -> f32 {
        x + lead + words_slide(scroll_x, x, lead, edge, room) - scroll_x
    }

    /// At rest the now line stands 20 right of the visible edge and a running programme's words begin 8 right of the line,
    /// in a long tile as in a short one. They used to begin 8 right of the edge plus the whole way to the line.
    #[test]
    fn a_long_running_programme_begins_right_of_the_now_line() {
        let (scroll_x, now_x) = (240.0, 260.0);
        assert_eq!(seen(scroll_x, 0.0, now_x + 8.0, 8.0, 900.0), 28.0);
    }

    /// Scrolled past the line, the words of a tile that reaches past the edge stand 8 inside it (4 in a short tile).
    #[test]
    fn words_stand_at_the_visible_edge_and_stop_at_the_end_of_their_tile() {
        assert_eq!(seen(500.0, 0.0, 268.0, 8.0, 900.0), 8.0);
        assert_eq!(seen(500.0, 450.0, 8.0, 8.0, 100.0), 8.0);
        assert_eq!(seen(500.0, 420.0, 4.0, 4.0, 90.0), 4.0);
        assert_eq!(words_slide(500.0, 420.0, 4.0, 4.0, 30.0), 30.0);
        assert_eq!(words_slide(500.0, 600.0, 8.0, 8.0, 100.0), 0.0);
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;
    use swiftly_vm::live_page::TroublePage;

    /// The page area of the Mac's pictures: the window 1454.5 x 909 without its sidebar of 220.
    const PAGE: (f32, f32) = (1234.5, 909.0);

    fn notice(kind: NoticeKind, action: NoticeAction, quiet: bool) -> Notice {
        Notice {
            kind,
            title: "Keine Sender".into(),
            text: "Dieser Server hat keine Sender. Richte im Server einen Tuner ein.".into(),
            action,
            action_label: "Aktualisieren".into(),
            action_quiet: quiet,
        }
    }

    fn programme(airing: bool) -> CellInfo {
        CellInfo {
            title: "Cartoon 13".into(),
            episode: Some("Sub 13".into()),
            meta: "18:00\u{2013}18:30 \u{b7} Kids \u{b7} 30 Min. \u{b7} noch 27 Min.".into(),
            overview: Some("Description of programme 13 on channel 101.".into()),
            airing,
        }
    }

    /// The drawn page for a state of the core, with the group chips there.
    fn drawn(page: Option<PageState>, info: Option<Info>) -> Ui<Parts> {
        drawn_with(page, info, |_| {})
    }

    /// [`drawn`] after `change` to what the page shows.
    fn drawn_with(
        page: Option<PageState>,
        info: Option<Info>,
        change: impl FnOnce(&mut Parts),
    ) -> Ui<Parts> {
        let env = Env::new(
            swiftly_layout::Size::new(PAGE.0, PAGE.1),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let cx = Cx::deterministic();
        let icons = swiftly_ui::icons::Icons::new(&cx, 1.0);
        let hub = HubSlot::default();
        let art = std::cell::OnceCell::new();
        let mut parts = Parts {
            snap: Arc::new(Snap {
                page,
                active: "all".into(),
                groups: vec![("all".into(), "Alle Sender".into())],
                ..Snap::default()
            }),
            mode: Mode::Guide,
            searching: false,
            field: FieldState::new(swiftly_text::TextEditor::single_line()).view(
                PLACEHOLDER,
                false,
                0.0,
            ),
            pics: 0,
            edit: false,
            channel: None,
            bar: 0,
            menu: crate::desk::Pop::default(),
            info,
            off_now: false,
            listed: built_rows(0, 20),
            scroll_x: 0,
            covered: false,
            glow: (crate::look_glow::Glow::default(), 0),
        };
        change(&mut parts);
        let mut ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons, &hub, &art),
            parts,
            env,
            cx,
        );
        // Long enough for the sheet's entrance to be over.
        for i in 0..90 {
            let _ = ui.frame(f64::from(i) * 1000.0 / 60.0);
        }
        ui
    }

    fn near(got: [f32; 4], want: [f32; 4], slack: f32) {
        let off = got.iter().zip(want).any(|(g, w)| (g - w).abs() > slack);
        assert!(!off, "{got:?} is not {want:?}");
    }

    /// Measured on `mac-livetv-loading.png`: the first tile starts 116 right of the page's edge and 77 under the
    /// chips' top ([`CHIPS_TOP`], 100 under the window's since the Mac's new top row), 45 minutes wide and 76 high.
    #[test]
    fn the_loading_grid_stands_where_the_mac_has_it() {
        for page in [None, Some(PageState::Loading)] {
            let ui = drawn(page, None);
            near(
                ui.frame_of("live-bone:0:0").unwrap(),
                [116.0, 177.0, 221.0, 76.0],
                0.5,
            );
            near(
                ui.frame_of("live-bone:1:1").unwrap(),
                [416.0, 257.0, 121.0, 76.0],
                0.5,
            );
            assert!(ui.frame_of("live-notice").is_none());
        }
    }

    /// `mac-livetv-empty.png` and `mac-livetv-none.png`: the words stand in the middle of the room under the header, which is
    /// higher where there are no chips.
    #[test]
    fn a_notice_fills_the_room_under_the_header() {
        let group = notice(NoticeKind::Group, NoticeAction::ShowAllChannels, false);
        let ui = drawn(Some(PageState::Empty(group)), None);
        assert!(ui.frame_of("live-chips").is_some());
        near(
            ui.frame_of("live-notice").unwrap(),
            [0.0, 145.0, PAGE.0, 764.0],
            0.5,
        );

        let none = notice(NoticeKind::NoChannels, NoticeAction::Refresh, true);
        let hidden = notice(NoticeKind::AllHidden, NoticeAction::EditChannels, false);
        for page in [PageState::Empty(none), PageState::AllHidden(hidden)] {
            let ui = drawn(Some(page), None);
            assert!(
                ui.frame_of("live-chips").is_none(),
                "nothing to choose, no chips"
            );
            near(
                ui.frame_of("live-notice").unwrap(),
                [0.0, 101.0, PAGE.0, 808.0],
                0.5,
            );
        }
    }

    /// Every way out of the core has a button that reports it; "Aktualisieren" is the grey one, 44 high.
    #[test]
    fn the_button_of_a_notice_reports_its_way_out() {
        for (action, key) in [
            (NoticeAction::ShowAllChannels, "group:all"),
            (NoticeAction::EditChannels, "edit.open"),
            (NoticeAction::Refresh, "retry"),
            (NoticeAction::ClearSearch, "search.clear"),
        ] {
            let page = PageState::NoSearchHits(notice(NoticeKind::NoSearchHits, action, true));
            // Without the group chips: "Alle Sender" among them bears the same key as the button.
            let mut ui = drawn_with(Some(page), None, |p| {
                p.snap = Arc::new(Snap {
                    page: p.snap.page.clone(),
                    ..Snap::default()
                });
            });
            let [x, y, w, h] = ui.frame_of(key).expect(key);
            assert_eq!(h, 44.0);
            let now = 2_000.0;
            ui.touch_down(x + w / 2.0, y + h / 2.0, now);
            ui.touch_up(x + w / 2.0, y + h / 2.0, now + 50.0);
            assert!(
                ui.take_events()
                    .iter()
                    .any(|e| matches!(e, UiEvent::Tap(a) if *a == Action::from(key))),
                "{key}"
            );
        }
    }

    #[test]
    fn a_failure_offers_another_try_and_another_server() {
        let page = |trouble| TroublePage {
            trouble,
            text: String::new(),
        };
        for page in [
            PageState::Offline(page(Trouble::Unreachable)),
            PageState::Error(page(Trouble::Server)),
            PageState::Error(page(Trouble::Unreadable)),
        ] {
            let ui = drawn(Some(page), None);
            assert!(ui.frame_of("retry").is_some());
            assert!(ui.frame_of("fail-quiet").is_some(), "Server wechseln");
        }
    }

    fn open(airing: bool, at: Option<(f32, f32)>) -> Info {
        Info {
            channel: "c1".into(),
            detail: programme(airing),
            progress: airing.then_some(0.1),
            at,
        }
    }

    /// `mac-livetv-info.png`: 320 wide, the button 52 high, 182 from the title's top to the button's foot. The margin around it
    /// is ours: 20 on every side.
    #[test]
    fn the_sheet_of_a_running_programme_has_the_measures_of_the_mac() {
        let ui = drawn(Some(PageState::Loading), Some(open(true, None)));
        let title = ui.frame_of("info.title").unwrap();
        let play = ui.frame_of("info.play").unwrap();
        let bar = ui.frame_of("info.bar").unwrap();
        assert!(
            (title[0] - (PAGE.0 - 320.0) / 2.0 - 20.0).abs() < 1.0,
            "{title:?}"
        );
        assert_eq!((play[2], play[3]), (280.0, 52.0));
        assert!(
            (bar[1] - title[1] - 54.0).abs() < 1.5,
            "bar {bar:?} title {title:?}"
        );
        let foot = play[1] + play[3];
        assert!((foot - title[1] - 182.0).abs() < 2.0, "{play:?} {title:?}");
        // In the middle of the page, so the margins above and below are alike.
        assert!(
            (title[1] - (PAGE.1 - foot)).abs() < 2.5,
            "{play:?} {title:?}"
        );
    }

    #[test]
    fn a_later_programme_has_neither_bar_nor_button() {
        let ui = drawn(Some(PageState::Loading), Some(open(false, None)));
        assert!(ui.frame_of("info.title").is_some());
        assert!(ui.frame_of("info.bar").is_none());
        assert!(ui.frame_of("info.play").is_none());
    }

    #[test]
    fn the_sheet_hangs_under_the_click_and_stays_in_the_window() {
        let title = |at| {
            drawn(Some(PageState::Loading), Some(open(true, Some(at))))
                .frame_of("info.title")
                .unwrap()
        };
        let free = title((300.0, 200.0));
        assert!((free[0] - 320.0).abs() < 0.5, "{free:?}");
        assert!((free[1] - 238.0).abs() < 2.0, "{free:?}");
        let corner = title((PAGE.0 - 5.0, PAGE.1 - 5.0));
        assert!(
            (corner[0] - (PAGE.0 - 12.0 - 300.0)).abs() < 0.5,
            "{corner:?}"
        );
        assert!(corner[1] < PAGE.1 - 12.0 - 190.0 - 10.0, "{corner:?}");
    }

    fn known(id: &str, visible: bool) -> EditRow {
        EditRow {
            id: id.into(),
            number: "101".into(),
            name: format!("Kanal {id}"),
            initials: "K".into(),
            hue: 0,
            logo: None,
            favourite: false,
            visible,
        }
    }

    /// "Programm von \u{2026}" is a page over the guide (`LiveChannelPage`): the way back, logo and heart in one line, the button over
    /// the page's width, then the programme without the gaps. The chips under it cannot be reached.
    #[test]
    fn the_programme_of_a_channel_is_a_page_over_the_guide() {
        let cell = |title: &str, gap: bool| Cell {
            start: 0,
            end: 30,
            title: title.into(),
            airing: false,
            gap,
            label: "20:15".into(),
            meta: String::new(),
            detail: None,
        };
        let ui = drawn_with(Some(PageState::Loading), None, |p| {
            p.channel = Some("c1".into());
            let s = Arc::make_mut(&mut p.snap);
            s.edit = vec![known("c1", true)];
            s.grid = vec![GRow {
                id: "c1".into(),
                number: "101".into(),
                name: "Kanal c1".into(),
                initials: "K".into(),
                logo: None,
                cells: vec![cell("Eins", false), cell("", true), cell("Zwei", false)],
            }];
        });
        let heart = ui.frame_of("prog.fav").unwrap();
        near(
            [heart[0] + heart[2], 0.0, 0.0, 0.0],
            [PAGE.0 - crate::desk::EDGE, 0.0, 0.0, 0.0],
            0.5,
        );
        let play = ui.frame_of("prog.play").unwrap();
        near(
            play,
            [
                crate::desk::EDGE,
                heart[1] + 44.0 + 16.0,
                PAGE.0 - 2.0 * crate::desk::EDGE,
                52.0,
            ],
            0.5,
        );
        let (one, two) = (
            ui.frame_of("prog:0").unwrap(),
            ui.frame_of("prog:2").unwrap(),
        );
        near(
            [one[0], one[1], one[2], 0.0],
            [0.0, play[1] + 52.0 + 12.0, PAGE.0, 0.0],
            0.5,
        );
        near(
            [two[1], 0.0, 0.0, 0.0],
            [one[1] + one[3], 0.0, 0.0, 0.0],
            0.5,
        );
        assert!(ui.frame_of("prog:1").is_none(), "a gap is no programme");
    }

    /// A programme of more than two hours is several cells: each with an identity of its own (two with the same one ended the
    /// app under a screen reader), all of them take the press, and a screen reader hears the programme once, where it is seen.
    #[test]
    fn a_long_programme_is_heard_once_and_every_part_of_it_can_be_pressed() {
        let long = |scroll_x| {
            let rows = PageState::Rows(swiftly_vm::live_page::RowsPage {
                count: 1,
                sections: Vec::new(),
                status: None,
                rail: Vec::new(),
            });
            drawn_with(Some(rows), None, |p| {
                p.scroll_x = scroll_x;
                let s = Arc::make_mut(&mut p.snap);
                s.window_min = 720;
                s.grid_total = 1;
                s.grid = vec![GRow {
                    id: "c1".into(),
                    number: "101".into(),
                    name: "Kanal c1".into(),
                    initials: "K".into(),
                    logo: None,
                    cells: vec![Cell {
                        start: 0,
                        end: 400,
                        title: "Lange Nacht".into(),
                        airing: false,
                        gap: false,
                        label: "Lange Nacht, 20:15".into(),
                        meta: String::new(),
                        detail: None,
                    }],
                }];
            })
        };
        fn flat<'a>(
            nodes: &'a [swiftly_ui::a11y::A11yNode],
            out: &mut Vec<&'a swiftly_ui::a11y::A11yNode>,
        ) {
            for n in nodes {
                out.push(n);
                flat(&n.children, out);
            }
        }
        let mut ui = long(0);
        let parts = ["cell:0:0", "cell:0:0:120", "cell:0:0:240", "cell:0:0:360"]
            .map(|key| ui.frame_of(key).unwrap_or_else(|| panic!("no {key}")));
        for scroll_x in [0, 700, 5_000] {
            let nodes = long(scroll_x).a11y_nodes();
            let built = crate::a11y_bridge::build("", &nodes, 1.0);
            assert!(built.doubled.is_empty(), "{:?}", built.doubled);
            let mut all = Vec::new();
            flat(&nodes, &mut all);
            let heard: Vec<_> = all
                .iter()
                .filter(|n| n.label.starts_with("Lange Nacht"))
                .collect();
            assert_eq!(heard.len(), 1, "once, scrolled by {scroll_x}");
            let part = [0, 700, 5_000].iter().position(|s| *s == scroll_x);
            let want = parts[[0, 1, 3][part.unwrap()]];
            assert!((heard[0].bounds.unwrap()[2] - want[2]).abs() < 0.5);
        }
        for (i, [x, y, _, h]) in parts.into_iter().enumerate().take(2) {
            let at = (x + 20.0, y + h / 2.0);
            let now = 2_000.0 + 1_000.0 * i as f64;
            ui.touch_down(at.0, at.1, now);
            ui.touch_up(at.0, at.1, now + 50.0);
            assert!(
                ui.take_events()
                    .iter()
                    .any(|e| matches!(e, UiEvent::Tap(a) if *a == Action::from("cell:0:0"))),
                "part {i}"
            );
        }
    }

    /// F-222: opened from the profile before Live TV was ever open, the page has no channel yet, or never gets one.
    #[test]
    fn the_channels_to_edit_say_why_there_are_none() {
        let edit = |page| drawn_with(page, None, |p| p.edit = true);
        for page in [None, Some(PageState::Loading)] {
            let ui = edit(page);
            assert!(ui.frame_of("edit-loading").is_some());
        }
        let none = notice(NoticeKind::NoChannels, NoticeAction::Refresh, true);
        let failed = TroublePage {
            trouble: Trouble::Server,
            text: String::new(),
        };
        for page in [PageState::Empty(none), PageState::Error(failed)] {
            let mut ui = edit(Some(page));
            assert!(ui.frame_of("edit-loading").is_none());
            let [x, y, w, h] = ui.frame_of("edit-notice").unwrap();
            assert!(y >= 0.0 && y + h <= PAGE.1, "whole in the window: {y} {h}");
            assert!(x >= crate::desk::EDGE && x + w <= PAGE.0 - crate::desk::EDGE);
            // The button of this page, not the one of the page below.
            let [x, y, w, h] = ui.frame_of("retry").unwrap();
            ui.touch_down(x + w / 2.0, y + h / 2.0, 2_000.0);
            ui.touch_up(x + w / 2.0, y + h / 2.0, 2_050.0);
            assert!(
                ui.take_events()
                    .iter()
                    .any(|e| matches!(e, UiEvent::Tap(a) if *a == Action::from("retry")))
            );
        }
    }

    #[test]
    fn a_tap_beside_the_rows_of_a_page_over_the_guide_reaches_nothing_below() {
        let mut ui = drawn_with(Some(PageState::Loading), None, |p| p.edit = true);
        let [x, y, w, h] = ui.frame_of("group:all").expect("the chip is still there");
        ui.touch_down(x + w / 2.0, y + h / 2.0, 2_000.0);
        ui.touch_up(x + w / 2.0, y + h / 2.0, 2_050.0);
        assert!(
            !ui.take_events()
                .iter()
                .any(|e| matches!(e, UiEvent::Tap(a) if *a == Action::from("group:all")))
        );
    }

    /// "Sender bearbeiten" (`LiveEditChannels`): a card on the page margin with a row per channel that switches as a whole.
    #[test]
    fn the_channels_to_edit_stand_in_one_card() {
        let ui = drawn_with(Some(PageState::Loading), None, |p| {
            p.edit = true;
            Arc::make_mut(&mut p.snap).edit = vec![known("c1", true), known("c2", false)];
        });
        let card = ui.frame_of("edit-card").unwrap();
        near(
            [card[0], card[2], 0.0, 0.0],
            [
                crate::desk::EDGE,
                PAGE.0 - 2.0 * crate::desk::EDGE,
                0.0,
                0.0,
            ],
            0.5,
        );
        let (one, two) = (
            ui.frame_of("edit.show:c1").unwrap(),
            ui.frame_of("edit.show:c2").unwrap(),
        );
        assert_eq!(
            (one[0], one[2]),
            (card[0], card[2]),
            "the whole row switches"
        );
        near(
            [two[1], 0.0, 0.0, 0.0],
            [one[1] + one[3] + 1.0, 0.0, 0.0, 0.0],
            0.5,
        );
    }

    fn channel(favourite: bool, now: Option<&str>) -> Row {
        Row {
            id: "c1".into(),
            number: "101".into(),
            name: "Das Erste".into(),
            initials: "DE".into(),
            hue: 0,
            now: now.map(str::to_owned),
            episode: None,
            remaining: None,
            after: None,
            progress: 0.0,
            label: String::new(),
            logo: None,
            favourite,
        }
    }

    /// `LiveChannelActions`: six entries in this order, no separator; the favourite is always among them.
    #[test]
    fn the_menu_of_a_channel_is_the_one_of_the_mac() {
        let words = |r: &Row| -> Vec<String> {
            channel_menu(r)
                .into_iter()
                .map(|e| match e {
                    swiftly_ui::popover::MenuEntry::Item(i) => i.label,
                    _ => "?".to_owned(),
                })
                .collect()
        };
        assert_eq!(
            words(&channel(false, Some("Tatort"))),
            [
                "Einschalten",
                "Zu Favoriten",
                "Infos zur Sendung",
                "Programm von Das Erste",
                "Sender ausblenden",
                "Sender bearbeiten"
            ]
        );
        assert_eq!(
            words(&channel(true, None)),
            [
                "Einschalten",
                "Aus Favoriten",
                "Programm von Das Erste",
                "Sender ausblenden",
                "Sender bearbeiten"
            ]
        );
    }

    #[test]
    fn a_channel_below_the_read_list_still_has_its_menu() {
        let s = Snap {
            edit: vec![EditRow {
                id: "c900".into(),
                number: "900".into(),
                name: "Kanal 900".into(),
                initials: "K9".into(),
                hue: 0,
                logo: None,
                favourite: true,
                visible: true,
            }],
            ..Snap::default()
        };
        let r = channel_row(&s, "c900").expect("the channel");
        assert!(r.favourite && r.name == "Kanal 900");
        assert!(channel_row(&s, "c901").is_none());
    }

    /// Names and programmes stand in one scroll view: after a far jump, and in the frames until the rows there are read, a
    /// channel's name is on the line of its own programmes.
    #[test]
    fn after_a_far_jump_every_name_stands_beside_its_programmes() {
        const ROWS: u32 = 500;
        let env = Env::new(
            swiftly_layout::Size::new(PAGE.0, PAGE.1),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let cx = Cx::deterministic();
        let icons = swiftly_ui::icons::Icons::new(&cx, 1.0);
        let snap = |first: u32, count: u32| Snap {
            window_min: 24 * 60,
            now_min: 60,
            grid: (first..(first + count).min(ROWS))
                .map(|i| GRow {
                    id: format!("c{i}"),
                    number: i.to_string(),
                    // Names of one and of two lines.
                    name: if i % 3 == 0 {
                        format!("Ein langer Sendername {i}")
                    } else {
                        format!("K {i}")
                    },
                    initials: "K".into(),
                    logo: None,
                    cells: vec![Cell {
                        start: i % 7 * 10,
                        end: 24 * 60,
                        title: format!("Sendung {i}"),
                        airing: false,
                        gap: false,
                        label: String::new(),
                        meta: "20:15".into(),
                        detail: None,
                    }],
                })
                .collect(),
            grid_first: first,
            grid_total: ROWS,
            ..Snap::default()
        };
        let mut ui = Ui::new(
            move |s: &Snap, env: &Env, cx: &Cx| {
                grid(
                    cx,
                    &forms::fm(env),
                    &icons,
                    s,
                    32.0,
                    false,
                    (0.0, false),
                    None,
                )
            },
            snap(0, 32),
            env,
            cx,
        );
        let mut now = 0.0;
        let _ = ui.frame(now);
        let check = |ui: &Ui<Snap>, (first, count): (u32, u32), row: u32| {
            let mut seen = 0;
            for i in first..(first + count).min(ROWS) {
                let name = ui.frame_of(format!("name:c{i}").as_str());
                let lane = ui.frame_of(format!("lane:{i}").as_str());
                let (Some(name), Some(lane)) = (name, lane) else {
                    panic!("row {i} is not built after the jump to {row}");
                };
                assert!(
                    (name[1] - lane[1]).abs() < 0.01,
                    "jump to {row}: name {i} at {}, programmes at {}",
                    name[1],
                    lane[1]
                );
                seen += 1;
            }
            assert!(seen > 0);
        };
        let mut built = (0, 32);
        for row in [160, 3, 487, 250, 0, 499, 41] {
            let (pos, _, _) = ui.scroll_of("live-scroll").expect("the rows scroll");
            ui.scroll_key_by("live-scroll", f64::from(row) * f64::from(ROW_H) - pos, now);
            now += 16.0;
            let _ = ui.frame(now);
            check(&ui, built, row);
            built = built_rows(row, 12);
            ui.set_parts(snap(built.0, built.1));
            for _ in 0..40 {
                now += 16.0;
                let _ = ui.frame(now);
                check(&ui, built, row);
            }
            let (pos, max, _) = ui.scroll_of("live-scroll").expect("the rows scroll");
            let want = (f64::from(row) * f64::from(ROW_H)).min(max);
            assert!((pos - want).abs() < 1.0, "row {row}: at {pos} of {want}");
        }
    }

    #[test]
    fn the_name_and_the_line_under_it_read_as_on_the_mac() {
        assert_eq!(
            programme_name("Cartoon 13", Some("Sub 13")),
            "Cartoon 13 \u{b7} Sub 13"
        );
        assert_eq!(programme_name("Tatort", Some(" tatort ")), "Tatort");
        assert_eq!(programme_name("Tatort", Some("  ")), "Tatort");
        assert_eq!(programme_name("Tatort", None), "Tatort");
        assert_eq!(
            detail_meta("20:15\u{2013}21:45", "Noch 5 Min.", "Sport"),
            "20:15\u{2013}21:45 \u{b7} Sport"
        );
        assert_eq!(detail_meta("", "Heute", ""), "Heute");
    }
}

#[cfg(test)]
mod rest_tests {
    use super::*;

    /// The page at rest asks for no frame, and the idle app's looks at it (four a second) ask for none either; what moves it
    /// asks again.
    #[test]
    fn a_resting_page_asks_for_no_frame() {
        let dir = std::env::temp_dir().join(format!("swiftly-live-rest-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
        })
        .expect("the scripted core");
        let tv = core
            .live_tv(
                &crate::home_data::account(),
                Arc::new(crate::player_screen::SimEngine::default()),
                Arc::new(crate::player_screen::NoReports),
                Vec::new(),
                Vec::new(),
            )
            .expect("live tv");
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut page = LivePage::new(env, Cx::deterministic(), Arc::new(tv), Mode::Guide);
        let mut now = 0.0;
        let rest = |page: &mut LivePage, now: &mut f64| {
            let began = std::time::Instant::now();
            while page.frame(*now).1 {
                assert!(began.elapsed().as_secs() < 20, "it goes on drawing");
                *now += 1000.0 / 60.0;
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        rest(&mut page, &mut now);
        assert!(!page.wants_frame());
        // A minute that passes meanwhile may ask for a few.
        let asked = (0..20)
            .filter(|_| {
                now += 250.0;
                page.frame(now).1
            })
            .count();
        assert!(asked < 5, "{asked} of 20 looks asked for more");

        rest(&mut page, &mut now);
        page.tv.vm().send_channels(ChannelsIntent::Refresh);
        assert!(page.wants_frame(), "the core's list moved");
        rest(&mut page, &mut now);
        page.open_edit();
        assert!(page.wants_frame(), "another page of it opens");
        rest(&mut page, &mut now);

        // The caret of the search field is woken for when it toggles, not drawn for at every frame.
        assert_eq!(page.next_wake(now), None);
        page.focus_search();
        assert!(page.wants_frame(), "the field opens");
        rest(&mut page, &mut now);
        assert!(page.next_wake(now).is_some_and(|at| at > now));

        while page.is_open() {
            page.back(now);
        }
        assert!(!page.wants_frame());
        assert!(page.frame(now).1, "one more frame shows what was under it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A scripted server with two channels that have a logo each. On the first "Vorher" runs until `turn` (unix seconds) and
    /// "Nachher" from then on, on the second "Lang" runs all the time.
    fn server(turn: f64) -> swiftly_net::MockTransport {
        let at = |s: f64| swiftly_model::timestamp_days_before(s, 0);
        let show = |id: &str, channel: &str, name: &str, from: f64, to: f64| {
            format!(
                r#"{{"Id":"{id}","ChannelId":"{channel}","Name":"{name}","StartDate":"{}","EndDate":"{}"}}"#,
                at(from),
                at(to)
            )
        };
        let shows = [
            show("p1", "c1", "Vorher", turn - 1800.0, turn),
            show("p2", "c1", "Nachher", turn, turn + 3600.0),
            show("p3", "c2", "Lang", turn - 1200.0, turn + 2400.0),
        ];
        let shows = format!(r#"{{"Items":[{}],"TotalRecordCount":3}}"#, shows.join(","));
        let channels = r#"{"Items":[{"Id":"c1","Name":"Eins","ChannelNumber":"1","ImageTags":{"Primary":"t1"}},{"Id":"c2","Name":"Zwei","ChannelNumber":"2","ImageTags":{"Primary":"t2"}}],"TotalRecordCount":2}"#;
        let days = format!(
            r#"{{"StartDate":"{}","EndDate":"{}"}}"#,
            at(turn - 86_400.0),
            at(turn + 86_400.0)
        );
        let info = r#"{"IsEnabled":true,"EnabledUsers":["demo-user"]}"#;
        swiftly_net::MockTransport::new()
            .route("LiveTv/Info", 200, info)
            .route("LiveTv/GuideInfo", 200, &days)
            .route("LiveTv/Channels", 200, channels)
            .route("LiveTv/Programs/Recommended", 200, &shows)
            .route("LiveTv/Programs", 200, &shows)
    }

    fn core_over(
        name: &str,
        server: swiftly_net::MockTransport,
    ) -> (crate::live::Core, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("swiftly-live-{name}-{}", std::process::id()));
        let core =
            crate::store::open_in_config_dir(&dir, || crate::live::Core::open_with(Some(server)));
        (core.expect("the scripted core"), dir)
    }

    /// The page in a window that is drawn as the app draws it: at once when the page asks for a frame, else with the look four
    /// times a second, which shows its picture when that is another one than before.
    struct Window {
        page: LivePage,
        now: f64,
        more: bool,
        list: swiftly_render::DrawList,
    }

    impl Window {
        fn new(core: &crate::live::Core, cx: Cx, mode: Mode) -> Window {
            let tv = core
                .live_tv(
                    &crate::home_data::account(),
                    Arc::new(crate::player_screen::SimEngine::default()),
                    Arc::new(crate::player_screen::NoReports),
                    Vec::new(),
                    Vec::new(),
                )
                .expect("live tv");
            let env = Env::new(
                swiftly_layout::Size::new(1280.0, 800.0),
                1.0,
                swiftly_ui::Idiom::Desktop,
            );
            let mut page = LivePage::new(env, cx, Arc::new(tv), mode);
            let (list, more) = page.frame(0.0);
            Window {
                page,
                now: 0.0,
                more,
                list,
            }
        }

        fn step(&mut self) {
            self.now += if self.more { 1000.0 / 60.0 } else { 250.0 };
            (self.list, self.more) = self.page.frame(self.now);
        }

        fn until(&mut self, what: &str, ok: impl Fn(&Window) -> bool) {
            let began = std::time::Instant::now();
            while !ok(self) {
                assert!(began.elapsed().as_secs() < 20, "timed out: {what}");
                self.step();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }

        fn picture(&self) -> String {
            format!("{:?}", self.list)
        }

        /// What runs on the first channel, by the list.
        fn on_air(&self) -> Option<&str> {
            self.page.snap.rows.first()?.now.as_deref()
        }

        /// Whether the guide's running cell of the first channel is `title`.
        fn guide_airs(&self, title: &str) -> bool {
            let row = self.page.snap.grid.first();
            row.is_some_and(|g| g.cells.iter().any(|c| c.airing && c.title == title))
        }

        /// How far the programme of the second channel is.
        fn share(&self) -> f32 {
            self.page.snap.rows.get(1).map_or(0.0, |r| r.progress)
        }
    }

    /// Nobody touches the resting page. With the next full minute the now line moves on, the bar of a running programme grows
    /// and the next programme takes the place of one that ended, in the guide and in the list.
    #[test]
    fn the_resting_page_follows_the_clock_by_itself() {
        // The next full minute, or the one after it when that is too near to have the page at rest before.
        let wall = swiftly_vm::wall_secs();
        let mut turn = (wall / 60.0).floor() * 60.0 + 60.0;
        if turn - wall < 20.0 {
            turn += 60.0;
        }
        let (core, dir) = core_over("minute", server(turn));
        let mut guide = Window::new(&core, Cx::deterministic(), Mode::Guide);
        let mut list = Window::new(&core, Cx::deterministic(), Mode::List);
        guide.until("the guide", |w| w.guide_airs("Vorher"));
        list.until("the list", |w| {
            w.on_air() == Some("Vorher") && w.share() > 0.0
        });
        guide.until("the guide rests", |w| !w.more);
        list.until("the list rests", |w| !w.more);
        let line = (
            guide.page.snap.now_min,
            guide.page.snap.now_label.clone(),
            guide.picture(),
        );
        let bar = (list.share(), list.picture());

        let began = std::time::Instant::now();
        // At midnight the guide begins anew: its minutes count from there, and the clock on the line starts over.
        while !guide.guide_airs("Nachher")
            || (guide.page.snap.now_min <= line.0 && guide.page.snap.now_label >= line.1)
            || list.on_air() != Some("Nachher")
            || list.share() <= bar.0
        {
            assert!(
                began.elapsed().as_secs() < 100,
                "at rest: guide {} {}, list {:?} {}",
                guide.page.snap.now_min,
                guide.guide_airs("Nachher"),
                list.on_air(),
                list.share()
            );
            guide.step();
            list.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_ne!(guide.page.snap.now_label, line.1, "the time on the line");
        assert_ne!(guide.picture(), line.2, "the guide is drawn anew");
        assert_ne!(list.picture(), bar.1, "the list is drawn anew");
        let said = list.page.a11y_nodes();
        assert!(
            said.iter().any(|n| n.label.contains("Nachher")),
            "the list says what runs now"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The loader of the logos, whose answers are kept back until `open`.
    struct Late {
        inner: swiftly_images::ImageLoader<swiftly_images::fixture::FixtureImages>,
        open: Rc<std::cell::Cell<bool>>,
    }

    impl crate::hub::Backend for Late {
        fn request(
            &self,
            url: &swiftly_images::Url,
            border: u32,
            priority: swiftly_images::Priority,
        ) -> swiftly_images::Slot {
            let slot = self.inner.request(url, border, priority);
            if self.open.get() {
                slot
            } else {
                swiftly_images::Slot::Loading
            }
        }
        fn cancel(&self, url: &swiftly_images::Url) {
            self.inner.cancel(url);
        }
        fn poll(&self) -> Vec<String> {
            if self.open.get() {
                self.inner.poll()
            } else {
                Vec::new()
            }
        }
        fn tones(&self, url: &swiftly_images::Url) -> Option<Vec<f64>> {
            self.open.get().then(|| self.inner.tones(url)).flatten()
        }
        fn settle(&self) {
            self.inner.settle();
        }
    }

    /// Logos that come long after the page stands are drawn by themselves, and the page rests once they are in.
    #[test]
    fn late_logos_show_by_themselves() {
        let (core, dir) = core_over("logos", server(swiftly_vm::wall_secs() + 1200.0));
        let cx = Cx::deterministic();
        let open = Rc::new(std::cell::Cell::new(false));
        let device = swiftly_images::Device::Mac;
        let late = Late {
            inner: swiftly_images::ImageLoader::new(
                Arc::new(swiftly_images::fixture::FixtureImages),
                None,
                device,
            ),
            open: Rc::clone(&open),
        };
        let hub = crate::hub::ImageHub::new(Box::new(late), &cx, 1.0, device);
        let mut w = Window::new(&core, cx, Mode::List);
        w.page = w.page.with_images(Rc::clone(&hub));
        let logos = |w: &Window| {
            let quads = w.list.quads().iter();
            quads
                .filter(|q| q.kind == swiftly_render::QuadKind::Image && hub.in_region(q.uv))
                .filter(|q| q.color.a > 0.9)
                .count()
        };
        w.until("the rows", |w| w.on_air() == Some("Vorher"));
        w.until("the logos are asked for", |_| hub.image_counts().0 == 2);
        for _ in 0..300 {
            w.step();
            assert!(w.more, "a logo is on its way");
        }
        assert_eq!(logos(&w), 0);
        open.set(true);
        w.until("both logos", |w| logos(w) >= 2);
        w.until("rest", |w| !w.more);
        assert!(logos(&w) >= 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
