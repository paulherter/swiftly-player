//! The Live TV page of the desktop (the sidebar's "Live TV"), after `Sources/macOS/MacLiveTv.swift`: title, search,
//! group chips, the list of channels with what is on now and how long it still runs, the programme grid, and the state
//! cards of the core's list and guide states. Every text comes from the core (`failure_text`, the catalogue); the shell
//! only lays it out.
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
use swiftly_ui::{Action, Cx, Env, Node, Ui, UiEvent};
use swiftly_vm::channels_vm::ChannelsIntent;
use swiftly_vm::channels_vm::{ListView, failure_text};
use swiftly_vm::guide_vm::{GuideBody, GuideIntent};

/// What the page shows: the channel list or the programme grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Rows: logo, number, name, what is on, time left.
    List,
    /// The programme grid of the next hours.
    Guide,
}

/// Points per minute of the programme grid (the Mac's 6 pt/min); the window scrolls sideways.
const PER_MIN: f32 = 6.0;
/// Height of a grid row and of the ruler.
const ROW_H: f32 = 64.0;
const RULER_H: f32 = 32.0;
const NAME_W: f32 = 184.0;

#[derive(Clone, PartialEq)]
struct Row {
    id: String,
    number: String,
    name: String,
    initials: String,
    hue: u16,
    now: Option<String>,
    remaining: Option<String>,
    /// "Danach 20:15 Titel" (the core's `after_text`), only while a programme airs.
    after: Option<String>,
    progress: f32,
    label: String,
    logo: Option<swiftly_vm::ImageRef>,
    favourite: bool,
}

/// One line of "Sender bearbeiten": star (favourite) and switch (shown).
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

/// What the detail sheet of one programme shows, all of it the core's words.
#[derive(Clone, PartialEq)]
struct CellInfo {
    /// Start as UTC milliseconds: with the channel id it names the programme.
    start_ms: i64,
    overview: Option<String>,
    /// "20:15–21:45".
    time_range: String,
    /// "Danach 21:30 Titel" / "Danach keine Daten".
    after: String,
    /// "Sport \u{b7} 45 Min. \u{b7} in 1 Std. 5 Min." (the core's meta line).
    meta_text: String,
    /// "Das Erste einschalten" (the core's button text).
    tune_label: String,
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
    cells: Vec<Cell>,
}

/// Everything the view draws, read by the worker.
#[derive(Clone, PartialEq, Default)]
struct Snap {
    view: Option<ListViewKind>,
    /// The sentence of a failed or empty list.
    card: Option<String>,
    banner: Option<String>,
    /// "Aktualisiert vor 2 Min." while the list shows stored rows (stale or offline).
    updated: Option<String>,
    guide_line: Option<String>,
    active: String,
    groups: Vec<(String, String)>,
    rows: Vec<Row>,
    ruler: Vec<(u32, String)>,
    now_min: u32,
    /// The core's clock text of the now tag on the ruler, `14:32`.
    now_label: String,
    window_min: u32,
    days: Vec<DayItem>,
    grid: Vec<GRow>,
    /// Every channel of the server, shown ones first in number order, then the hidden ones.
    edit: Vec<EditRow>,
}

/// [`ListView`] without its payloads (they are in `card`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ListViewKind {
    Loading,
    Failed,
    NoChannels,
    AllHidden,
    EmptyGroup,
    Rows,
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
    /// The right-click menu of a channel row.
    menu: crate::desk::Pop,
    /// The detail sheet: the channel id and the start (UTC ms) of the programme it shows.
    info: Option<(String, i64)>,
    /// The grid is scrolled away from the now line (or shows another day): the "Jetzt" pill shows.
    off_now: bool,
}

/// Reads the core's parts into a [`Snap`].
fn read(tv: &LiveTv, query: &str) -> Snap {
    let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
    let now_ms = tv.now_ms();
    let state = tv.vm().channels().state();
    let mut s = Snap {
        active: state.active_group().to_owned(),
        groups: state
            .groups()
            .into_iter()
            .map(|g| (g.id, tr.t(&g.title_key)))
            .collect(),
        banner: state.banner(),
        updated: state.updated_text(),
        ..Snap::default()
    };
    let kind = match state.view() {
        ListView::Idle | ListView::Loading => ListViewKind::Loading,
        ListView::Failed(f) => {
            s.card = Some(failure_text(&tr, f));
            ListViewKind::Failed
        }
        ListView::NoChannels => ListViewKind::NoChannels,
        ListView::AllHidden => ListViewKind::AllHidden,
        ListView::EmptyGroup => ListViewKind::EmptyGroup,
        ListView::Stale(f) => {
            s.banner = Some(failure_text(&tr, f));
            ListViewKind::Rows
        }
        ListView::Offline { .. } | ListView::BackOnline | ListView::Rows => ListViewKind::Rows,
    };
    if kind == ListViewKind::EmptyGroup {
        s.card = Some(match tv.vm().guide().body() {
            GuideBody::EmptyGroup { group, text_key } => {
                let title = state
                    .groups()
                    .into_iter()
                    .find(|g| g.id == group)
                    .map_or(group, |g| tr.t(&g.title_key));
                tr.t_args(text_key, &[swiftly_l10n::Arg::from(title.as_str())])
            }
            GuideBody::Grid => tr.t("Keine Sender"),
        });
    }
    s.view = Some(kind);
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
    if kind != ListViewKind::Rows {
        return s;
    }
    s.rows = state
        .rows(0, 400)
        .into_iter()
        .map(|r| Row {
            id: r.channel.id.0,
            number: r.channel.number,
            name: r.channel.name,
            initials: r.channel.initials,
            hue: r.channel.hue,
            remaining: r
                .now
                .as_ref()
                .and_then(|p| swiftly_vm::live_texts::remaining_text(&tr, now_ms, p.end)),
            logo: r.channel.logo.as_ref().and_then(|l| tv.logo_ref(l)),
            after: r.now.as_ref().map(|_| {
                swiftly_vm::live_texts::after_text(
                    &tr,
                    &*swiftly_vm::system_zone(),
                    r.next.as_ref().map(|p| (p.start, p.title.as_str())),
                )
            }),
            now: r.now.map(|p| p.title),
            progress: r.progress.unwrap_or(0.0),
            label: r.label,
            favourite: r.channel.favourite,
        })
        .collect();
    // A search shows its channel hits instead of the list (best match first).
    if !query.trim().is_empty() {
        let hits = state.search_hits().channels;
        let all = std::mem::take(&mut s.rows);
        s.rows = hits
            .iter()
            .filter_map(|i| all.get(*i as usize).cloned())
            .collect();
        if s.rows.is_empty() {
            s.card = Some(tr.t_args(
                "Nichts gefunden für „%@“.",
                &[swiftly_l10n::Arg::from(query.trim())],
            ));
            s.view = Some(ListViewKind::EmptyGroup);
            return s;
        }
    }
    // The grid: the same channels, their cells inside the window.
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
    let count = window.channels.min(120);
    s.grid = guide
        .rows(0, count)
        .into_iter()
        .enumerate()
        .map(|(ri, g)| {
            let c = state.channel(&g.channel);
            GRow {
                id: g.channel.0.clone(),
                number: c.map(|c| c.number.text.clone()).unwrap_or_default(),
                name: c.map(|c| c.name.clone()).unwrap_or_default(),
                cells: {
                    let raw = g.cells;
                    let mut cells: Vec<Cell> = raw
                        .iter()
                        .enumerate()
                        .map(|(ci, c)| {
                            let d = match &c.kind {
                                swiftly_livetv::CellKind::Program(_) => {
                                    guide.cell_detail(ri as u32, ci as u32)
                                }
                                _ => None,
                            };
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
                                        start_ms: c.start,
                                        overview: d.overview,
                                        time_range: d.time_range,
                                        after: String::new(),
                                        meta_text: d.meta_text,
                                        tune_label: d.tune_label,
                                    })
                                }),
                            }
                        })
                        .collect();
                    // "Danach ...": the next real programme of the row after this one ends.
                    let zone = swiftly_vm::system_zone();
                    for ci in 0..cells.len() {
                        let end = raw[ci].end;
                        let next = raw
                            .iter()
                            .find(|n| {
                                n.start >= end && !matches!(n.kind, swiftly_livetv::CellKind::Gap)
                            })
                            .map(|n| (n.start, n.title.as_str()));
                        if let Some(info) = cells[ci].detail.as_mut() {
                            info.after = swiftly_vm::live_texts::after_text(&tr, &*zone, next);
                        }
                    }
                    cells
                },
            }
        })
        .collect();
    let origin = window.window.origin;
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
    use swiftly_livetv::guide_state::GuideState as G;
    s.guide_line = match guide.state().state {
        G::Cached {
            refreshing: true, ..
        } => Some(tr.t("Wird aktualisiert")),
        G::Offline { .. } => Some(tr.t("Kein Netz")),
        G::Stale { fetched, .. } => {
            Some(swiftly_vm::live_texts::updated_text(&tr, now_ms, fetched))
        }
        G::Empty => Some(tr.t("Keine Programmdaten")),
        _ => None,
    };
    s
}

/// The Live TV page.
pub struct LivePage {
    ui: Ui<Parts>,
    tv: Arc<LiveTv>,
    snap: Arc<Snap>,
    /// Channel version, guide version and minute the snap was read at.
    seen: (u64, u64, i64),
    hub: HubSlot,
    scrolled: bool,
    mode: Mode,
    searching: bool,
    field: FieldState,
    clip: Box<dyn swiftly_text::Clipboard>,
    closed: bool,
    play: Option<String>,
    now: f64,
    edit: bool,
    menu: crate::desk::Pop,
    info: Option<(String, i64)>,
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
            menu: crate::desk::Pop::default(),
            info: None,
            off_now: false,
        };
        let icons = swiftly_ui::icons::Icons::new(&cx, env.scale);
        let view_hub = Rc::clone(&hub);
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons, &view_hub),
            parts,
            env,
            cx,
        );
        LivePage {
            ui,
            tv,
            snap: Arc::new(Snap::default()),
            seen: (u64::MAX, u64::MAX, i64::MIN),
            hub,
            scrolled: false,
            mode,
            searching: false,
            field,
            clip: Box::new(crate::field_book::SystemClipboard),
            closed: false,
            play: None,
            now: 0.0,
            edit: false,
            menu: crate::desk::Pop::default(),
            info: None,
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

    fn sync(&mut self) {
        let key = (
            self.tv.vm().channels().version(),
            self.tv.vm().guide().version(),
            self.tv.now_ms() / 60_000,
        );
        if key != self.seen {
            self.seen = key;
            let next = read(&self.tv, self.field.editor.text());
            if next != *self.snap {
                self.snap = Arc::new(next);
            }
        }
        self.ui.set_parts(Parts {
            snap: Arc::clone(&self.snap),
            pics: self.hub.stamp(),
            edit: self.edit,
            menu: self.menu.clone(),
            info: self.info.clone(),
            off_now: self.off_now(),
            mode: self.mode,
            searching: self.searching,
            field: self
                .field
                .view(swiftly_l10n::tr(PLACEHOLDER), false, self.now),
        });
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
        } else if is("day.open") {
            if let Some(b) = self.ui.frame_of("day.open") {
                let rows: Vec<(String, String, bool)> = snap
                    .days
                    .iter()
                    .map(|d| (format!("day:{}", d.ms), d.label.clone(), d.on))
                    .collect();
                self.menu.open_list(&rows, b, 170.0);
            }
        } else if is("info.close") {
            self.info = None;
        } else if is("info.play") {
            if let Some((id, _)) = self.info.take() {
                self.play = Some(id);
            }
        } else if is("info.fav") {
            if let Some((id, _)) = &self.info {
                self.tv
                    .send_channels(ChannelsIntent::ToggleFavourite(lt_id(id)));
            }
        } else if is("info.prog") {
            if let Some((id, _)) = self.info.take() {
                if let Some(r) = snap.rows.iter().find(|r| r.id == id) {
                    self.field.editor.set_text(&r.name);
                    self.searching = true;
                    self.field.set_focused(true, self.now);
                    self.search();
                }
            }
        } else if is("edit.open") {
            self.edit = true;
        } else if is("edit.done") {
            self.edit = false;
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
            if is(&format!("edit.fav:{}", r.id)) {
                self.tv
                    .send_channels(ChannelsIntent::ToggleFavourite(lt_id(&r.id)));
            }
            if is(&format!("edit.show:{}", r.id)) {
                self.tv
                    .send_channels(ChannelsIntent::Hide(lt_id(&r.id), r.visible));
            }
        }
        for r in &snap.rows {
            if is(&format!("ctx.play:{}", r.id)) {
                self.menu.close();
                self.play = Some(r.id.clone());
            } else if is(&format!("ctx.fav:{}", r.id)) {
                self.menu.close();
                self.tv
                    .send_channels(ChannelsIntent::ToggleFavourite(lt_id(&r.id)));
            } else if is(&format!("ctx.info:{}", r.id)) {
                self.menu.close();
                // The programme that airs now, from the grid row of the channel.
                self.info = snap
                    .grid
                    .iter()
                    .find(|g| g.id == r.id)
                    .and_then(|g| {
                        g.cells
                            .iter()
                            .find(|c| c.airing)
                            .and_then(|c| c.detail.as_ref())
                    })
                    .map(|d| (r.id.clone(), d.start_ms));
            } else if is(&format!("ctx.prog:{}", r.id)) {
                self.menu.close();
                self.field.editor.set_text(&r.name);
                self.searching = true;
                self.field.set_focused(true, self.now);
                self.search();
            } else if is(&format!("ctx.hide:{}", r.id)) {
                self.menu.close();
                self.tv
                    .send_channels(ChannelsIntent::Hide(lt_id(&r.id), true));
            }
            if is(&format!("row:{}", r.id)) {
                self.play = Some(r.id.clone());
            }
        }
        for (ri, g) in snap.grid.iter().enumerate() {
            if is(&format!("name:{}", g.id)) {
                self.play = Some(g.id.clone());
            }
            for (ci, c) in g.cells.iter().enumerate() {
                if is(&format!("cell:{ri}:{ci}")) {
                    if c.airing {
                        self.play = Some(g.id.clone());
                    } else if let Some(d) = &c.detail {
                        self.info = Some((g.id.clone(), d.start_ms));
                    }
                }
            }
        }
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
                    let row = (!self.edit)
                        .then(|| {
                            self.snap
                                .rows
                                .iter()
                                .find(|r| action == Action::from(format!("ctx:{}", r.id).as_str()))
                                .cloned()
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

    /// The right-click menu of a channel row (`MacLiveTv.swift` contextMenu): turn on, favourite, programme, hide.
    fn open_menu(&mut self, r: &Row, x: f32, y: f32) {
        use swiftly_ui::popover::{MenuEntry, MenuItem};
        let item = |act: &str, label: String, icon: &'static str| {
            MenuEntry::Item(
                MenuItem::new(Action::from(format!("{act}:{}", r.id).as_str()), label).icon(icon),
            )
        };
        let mut rows = vec![
            item("ctx.play", swiftly_l10n::t("Einschalten"), "play.fill"),
            item(
                "ctx.fav",
                if r.favourite {
                    swiftly_l10n::t("Aus Favoriten")
                } else {
                    swiftly_l10n::t("Zu Favoriten")
                },
                if r.favourite { "star.fill" } else { "star" },
            ),
            item(
                "ctx.prog",
                swiftly_l10n::t_args(
                    "Programm von %@",
                    &[swiftly_l10n::Arg::from(r.name.as_str())],
                ),
                "calendar-blank",
            ),
            MenuEntry::Separator,
            item(
                "ctx.hide",
                swiftly_l10n::t("Sender ausblenden"),
                "eye-slash",
            ),
        ];
        if r.now.is_some() {
            rows.insert(
                2,
                item("ctx.info", swiftly_l10n::t("Infos zur Sendung"), "info"),
            );
        }
        self.menu.open(
            rows,
            swiftly_ui::popover::Anchor::Pointer(swiftly_layout::Point::new(x, y)),
            0.0,
        );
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
    /// A finger goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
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
    /// One frame at `now` ms.
    pub fn frame(&mut self, now: f64) -> (swiftly_render::DrawList, bool) {
        self.now = now;
        self.hub.frame(now);
        self.sync();
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        self.drain();
        self.start_at_now_line(now);
        (list, true)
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
            let want = (f64::from(self.snap.now_min) * f64::from(PER_MIN) - 60.0).max(0.0);
            self.ui.scroll_key_by("live-guide-h", want - pos, now);
        }
    }

    /// The page asks for the next frame while a picture loads, and otherwise polls the core's bells each frame.
    pub fn wants_frame(&self) -> bool {
        true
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
fn clock(ms: i64) -> String {
    use swiftly_livetv::time::ZoneOffset;
    swiftly_vm::clock_text_in_language(
        ms as f64 / 1000.0,
        i64::from(crate::live_tv::DeviceZone.offset_minutes(ms)) * 60,
        swiftly_l10n::current_locale().language(),
    )
}

fn lt_id(id: &str) -> swiftly_livetv::ChannelId {
    swiftly_livetv::ChannelId(id.to_owned())
}

const PLACEHOLDER: &str = "Sender oder Sendung";

fn st(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// A group chip of the design (`.chip`, 13 pt side padding): the favourites chip carries a small filled star.
fn group_chip(
    cx: &Cx,
    icons: &swiftly_ui::icons::Icons,
    label: &str,
    active: bool,
    id: &str,
) -> Node {
    let key = format!("group:{id}");
    if id != swiftly_livetv::groups::FAVOURITES {
        return chip(cx, label, active, &key);
    }
    let (fill, ink) = if active {
        (color(color::SURFACE_RAISED), color::TEXT_PRIMARY)
    } else {
        (color(color::SURFACE_CONTROL), color::TEXT_SECONDARY)
    };
    Node::hstack(
        Align::Center,
        Some(6.0),
        vec![
            icons
                .node("star.fill", 11.0, false, color(ink))
                .a11y_hidden(),
            text(
                cx,
                label,
                st(13.0, 500),
                ink,
                Some(1),
                swiftly_text::Align::Center,
            ),
        ],
    )
    .padding(ins(0.0, 13.0, 0.0, 13.0))
    .frame(None, Some(30.0), Alignment::CENTER)
    .background(Node::rect(fill, 15.0), Alignment::CENTER)
    .a11y(A11yNode::new("", Role::Button, label).with_selected(active))
    .key(key.as_str())
    .on_tap(Action::from(key.as_str()))
}

fn chip(cx: &Cx, label: &str, active: bool, key: &str) -> Node {
    let (fill, ink) = if active {
        (color(color::SURFACE_RAISED), color::TEXT_PRIMARY)
    } else {
        (color(color::SURFACE_CONTROL), color::TEXT_SECONDARY)
    };
    let n = text(
        cx,
        label,
        st(13.0, 500),
        ink,
        Some(1),
        swiftly_text::Align::Center,
    )
    .padding(ins(0.0, 13.0, 0.0, 13.0))
    .frame(None, Some(30.0), Alignment::CENTER)
    .background(Node::rect(fill, 15.0), Alignment::CENTER)
    .a11y(A11yNode::new("", Role::Button, label).with_selected(active));
    n.key(key).on_tap(Action::from(key))
}

/// The channel tile of the design (`--chan-tile-w/h`, `.ctile`): a raised plate with a hairline, 56 x 34.
const TILE_W: f32 = 56.0;
const TILE_H: f32 = 34.0;

fn tile_plate() -> Node {
    Node::rect(color(color::SURFACE_RAISED), 8.0).paint(swiftly_ui::Paint::Stroke {
        color: color(color::BORDER_TILE),
        width: 1.0,
        radius: 8.0,
    })
}

/// The channel's logo, loaded as the core gave it; the initials tile is only the fallback (no logo, or it failed).
fn tile(
    cx: &Cx,
    hub: Option<&crate::hub::ImageHub>,
    logo: Option<&swiftly_vm::ImageRef>,
    r_initials: &str,
    _hue: u16,
) -> Node {
    let initials = || {
        text(
            cx,
            r_initials,
            st(10.0, 600),
            color::TEXT_SECONDARY,
            Some(1),
            swiftly_text::Align::Center,
        )
        .frame(Some(TILE_W), Some(TILE_H), Alignment::CENTER)
        .background(tile_plate(), Alignment::CENTER)
    };
    match (hub, logo) {
        (Some(h), Some(l)) => {
            let slot = h.slot(Some(l), TILE_W, TILE_H, swiftly_images::Priority::Visible);
            tile_plate()
                .frame(Some(TILE_W), Some(TILE_H), Alignment::CENTER)
                .overlay(
                    remote_node(slot, TILE_W - 8.0, TILE_H - 8.0, 4.0, initials),
                    Alignment::CENTER,
                )
        }
        _ => initials(),
    }
}

fn hsl(h: f32, s: f32, l: f32) -> swiftly_render::Color {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    swiftly_render::Color::new(f(0.0), f(8.0), f(4.0), 1.0)
}

fn note(cx: &Cx, line: &str, action: Option<(&str, &str)>) -> Node {
    let mut kids = vec![text(
        cx,
        line,
        st(17.0, 600),
        color::TEXT_PRIMARY,
        None,
        swiftly_text::Align::Center,
    )];
    if let Some((label, key)) = action {
        kids.push(chip(cx, label, false, key));
    }
    fill_frame(
        Node::vstack(Align::Center, Some(12.0), kids),
        Alignment::CENTER,
    )
}

/// The detail sheet of the design (`mac-livetv.html` `detailSheet`): channel and time, title, genre and time text, the
/// description, the buttons and the core's "Danach" line, centred over a veil; a tap beside it or Esc closes it.
fn detail_sheet(
    cx: &Cx,
    icons: &swiftly_ui::icons::Icons,
    env: &Env,
    id: &str,
    start_ms: i64,
    s: &Snap,
) -> Option<Node> {
    let g = s.grid.iter().find(|g| g.id == id)?;
    let cell = g
        .cells
        .iter()
        .find(|c| c.detail.as_ref().is_some_and(|d| d.start_ms == start_ms))?;
    let d = cell.detail.as_ref()?;
    let fav = s
        .rows
        .iter()
        .find(|r| r.id == id)
        .is_some_and(|r| r.favourite);
    let day = match s.days.iter().position(|d| d.on) {
        Some(0) => Some(swiftly_l10n::tr("Heute").to_owned()),
        Some(1) => Some(swiftly_l10n::tr("Morgen").to_owned()),
        Some(i) => Some(s.days[i].label.clone()),
        None => None,
    };
    let l1 = match day {
        Some(day) => format!("{} \u{b7} {day} {}", g.name, d.time_range),
        None => format!("{} \u{b7} {}", g.name, d.time_range),
    };
    let meta = d.meta_text.clone();
    let mut col = vec![
        text(
            cx,
            &l1,
            st(12.0, 600),
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
        Node::fixed(0.0, 8.0),
        text(
            cx,
            &cell.title,
            st(22.0, 700),
            color::TEXT_PRIMARY,
            Some(2),
            swiftly_text::Align::Start,
        )
        .padding(ins(0.0, 0.0, 0.0, 40.0)),
        Node::fixed(0.0, 8.0),
        text(
            cx,
            &meta,
            st(13.0, 400),
            color::TEXT_SECONDARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
    ];
    if let Some(o) = &d.overview {
        col.push(Node::fixed(0.0, 14.0));
        col.push(text(
            cx,
            o,
            st(15.0, 400),
            color::TEXT_SECONDARY,
            Some(6),
            swiftly_text::Align::Start,
        ));
    }
    let play_label = d.tune_label.clone();
    let primary = Node::hstack(
        Align::Center,
        Some(8.0),
        vec![
            icons
                .node("play.fill", 17.0, false, color(color::SURFACE_BASE))
                .a11y_hidden(),
            text(
                cx,
                &play_label,
                st(17.0, 600),
                color::SURFACE_BASE,
                Some(1),
                swiftly_text::Align::Start,
            ),
        ],
    )
    .padding(ins(0.0, 24.0, 0.0, 24.0))
    .frame(None, Some(48.0), Alignment::CENTER)
    .background(
        Node::rect(color(color::TEXT_PRIMARY), 16.0),
        Alignment::CENTER,
    )
    .a11y(A11yNode::new("", Role::Button, play_label.clone()))
    .key("info.play")
    .on_tap(Action::from("info.play"));
    let square = |name: &str, label: &str, key: &str| {
        icons
            .node(name, 18.0, true, color(color::TEXT_PRIMARY))
            .a11y_hidden()
            .frame(Some(40.0), Some(40.0), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_CONTROL), 10.0),
                Alignment::CENTER,
            )
            .a11y(A11yNode::new("", Role::Button, label))
            .tooltip(label.to_owned())
            .key(key)
            .on_tap(Action::from(key))
    };
    let fav_label = if fav {
        swiftly_l10n::tr("Aus Favoriten")
    } else {
        swiftly_l10n::tr("Zu Favoriten")
    };
    let prog_label = swiftly_l10n::t_args(
        "Programm von %@",
        &[swiftly_l10n::Arg::from(g.name.as_str())],
    );
    col.push(Node::fixed(0.0, 22.0));
    col.push(Node::hstack(
        Align::Center,
        Some(8.0),
        vec![
            primary,
            square(
                if fav { "star.fill" } else { "star" },
                fav_label,
                "info.fav",
            ),
            square("calendar-blank", &prog_label, "info.prog"),
        ],
    ));
    col.push(Node::fixed(0.0, 22.0));
    col.push(Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(
        None,
        Some(1.0),
        Alignment::CENTER,
    ));
    col.push(Node::fixed(0.0, 16.0));
    col.push(text(
        cx,
        &d.after,
        st(13.0, 400),
        color::TEXT_TERTIARY,
        Some(2),
        swiftly_text::Align::Start,
    ));
    let close = icons
        .node("x", 14.0, true, color(color::TEXT_SECONDARY))
        .a11y_hidden()
        .frame(Some(36.0), Some(36.0), Alignment::CENTER)
        .a11y(A11yNode::new(
            "",
            Role::Button,
            swiftly_l10n::tr("Schließen"),
        ))
        .tooltip(swiftly_l10n::tr("Schließen"))
        .key("info.close.x")
        .on_tap(Action::from("info.close"));
    let sheet = Node::vstack(Align::Start, Some(0.0), col)
        .padding(ins(24.0, 24.0, 24.0, 24.0))
        .frame(Some(560.0), None, Alignment::TOP_LEADING)
        .background(
            Node::rect(color(color::SURFACE_GROUP), 28.0),
            Alignment::CENTER,
        )
        .overlay(
            close.padding(ins(14.0, 0.0, 0.0, 14.0)),
            Alignment::TOP_TRAILING,
        )
        .on_tap(Action::from("info.keep"))
        .appear_from(0.97, 0.0)
        .exit_to(0.97, 0.0)
        .key("info.sheet");
    let veil = Node::rect(rgba(color::SURFACE_BASE, 0.62), 0.0)
        .opacity(1.0, swiftly_ui::feel::leap())
        .key("info.veil");
    Some(
        Node::zstack(
            Alignment::CENTER,
            vec![
                fill_frame(veil, Alignment::CENTER).on_tap(Action::from("info.close")),
                fill_frame(sheet, Alignment::CENTER),
            ],
        )
        .frame(Some(env.size.w), Some(env.size.h), Alignment::CENTER)
        .key("info.panel"),
    )
}

fn view(p: &Parts, env: &Env, cx: &Cx, icons: &swiftly_ui::icons::Icons, hub: &HubSlot) -> Node {
    let page = view_page(p, env, cx, icons, hub);
    let sheet = p
        .info
        .as_ref()
        .and_then(|(id, start)| detail_sheet(cx, icons, env, id, *start, &p.snap));
    let page = match sheet {
        Some(n) => page.overlay(n, Alignment::CENTER),
        None => page,
    };
    match p.menu.overlay(cx, env) {
        Some(o) => page.overlay(o, Alignment::TOP_LEADING),
        None => page,
    }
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
    let edge = f.edge.max(24.0);
    let s = &p.snap;
    if p.edit {
        return edit_page(cx, &f, icons, s, edge, hub.as_deref());
    }
    // Header: title, search, the two modes.
    let mut head = vec![text(
        cx,
        swiftly_l10n::tr("Live TV"),
        st(26.0, 700),
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )];
    head.push(Node::fixed(8.0, 0.0));
    if p.searching {
        let field = crate::browse::search_field_desktop(cx, icons, &p.field).frame(
            Some(300.0),
            Some(34.0),
            Alignment::LEADING,
        );
        head.push(field);
    } else {
        head.push(
            icons
                .node("magnifying-glass", 16.0, true, color(color::TEXT_SECONDARY))
                .frame(Some(30.0), Some(30.0), Alignment::CENTER)
                .a11y(A11yNode::new("", Role::Button, swiftly_l10n::tr("Suche")))
                .tooltip(swiftly_l10n::tr("Suche"))
                .key("search.open")
                .on_tap(Action::from("search.open")),
        );
    }
    head.push(Node::spacer());
    head.push(chip(
        cx,
        swiftly_l10n::tr("Sender"),
        p.mode == Mode::List,
        "mode:list",
    ));
    head.push(chip(
        cx,
        swiftly_l10n::tr("Programm"),
        p.mode == Mode::Guide,
        "mode:guide",
    ));
    let head = Node::hstack(Align::Center, Some(8.0), head).padding(ins(46.0, edge, 10.0, edge));
    let chips: Vec<Node> = s
        .groups
        .iter()
        .map(|(id, title)| group_chip(cx, icons, title, *id == s.active, id))
        .collect();
    let chips = Node::scroll(
        Axis::Horizontal,
        None,
        Node::hstack(Align::Center, Some(8.0), chips),
    )
    .key("live-chips")
    .frame(None, Some(34.0), Alignment::LEADING);
    let mut chip_row = vec![chips];
    if p.mode == Mode::Guide && !s.days.is_empty() && s.view == Some(ListViewKind::Rows) {
        let label = s
            .days
            .iter()
            .find(|d| d.on)
            .map_or_else(|| swiftly_l10n::t("Heute"), |d| d.label.clone());
        let day = Node::hstack(
            Align::Center,
            Some(7.0),
            vec![
                icons
                    .node("calendar-blank", 14.0, true, color(color::TEXT_SECONDARY))
                    .a11y_hidden(),
                text(
                    cx,
                    &label,
                    st(13.0, 600),
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                icons
                    .node("caret-down", 11.0, true, color(color::TEXT_SECONDARY))
                    .a11y_hidden(),
            ],
        )
        .padding(ins(0.0, 12.0, 0.0, 12.0))
        .frame(None, Some(30.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 15.0),
            Alignment::CENTER,
        )
        .a11y(A11yNode::new("", Role::Button, label.as_str()))
        .key("day.open")
        .on_tap(Action::from("day.open"));
        chip_row.push(Node::spacer());
        chip_row.push(day);
    }
    let chips =
        Node::hstack(Align::Center, Some(10.0), chip_row).padding(ins(0.0, edge, 10.0, edge));
    let mut col = vec![head, chips];
    let quiet = |line: &str| {
        text(
            cx,
            line,
            st(13.0, 400),
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        )
    };
    let mut lines = Vec::new();
    if let Some(b) = &s.banner {
        lines.push(quiet(b));
    }
    if let Some(u) = &s.updated
        && s.banner.as_ref() != Some(u)
    {
        lines.push(quiet(u));
    }
    if let Some(b) = &s.guide_line
        && p.mode == Mode::Guide
        && s.banner.as_ref() != Some(b)
        && s.updated.as_ref() != Some(b)
    {
        lines.push(quiet(b));
    }
    if !lines.is_empty() {
        let mut row = lines;
        row.push(chip(cx, swiftly_l10n::tr("Aktualisieren"), false, "retry"));
        col.push(Node::hstack(Align::Center, Some(10.0), row).padding(ins(0.0, edge, 8.0, edge)));
    }
    let body = match s.view {
        None | Some(ListViewKind::Loading) => {
            note(cx, swiftly_l10n::tr("Live TV wird geladen"), None)
        }
        Some(ListViewKind::Failed) => note(
            cx,
            s.card.as_deref().unwrap_or(""),
            Some((swiftly_l10n::tr("Nochmal versuchen"), "retry")),
        ),
        Some(ListViewKind::NoChannels) => note(
            cx,
            swiftly_l10n::tr("Dieser Server hat kein Live TV."),
            None,
        ),
        Some(ListViewKind::AllHidden) => note(
            cx,
            swiftly_l10n::tr("Alle Sender sind ausgeblendet."),
            Some((swiftly_l10n::tr("Sender bearbeiten"), "edit.open")),
        ),
        Some(ListViewKind::EmptyGroup) => note(
            cx,
            s.card.as_deref().unwrap_or(""),
            Some((swiftly_l10n::tr("Alle Sender zeigen"), "group:all")),
        ),
        Some(ListViewKind::Rows) if p.mode == Mode::List => list(cx, &f, s, edge, hub.as_deref()),
        Some(ListViewKind::Rows) => grid(cx, &f, icons, s, edge, p.off_now, hub.as_deref()),
    };
    col.push(body);
    let page = Node::vstack(Align::Start, Some(0.0), col);
    fill_frame(page, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

fn list(cx: &Cx, f: &Fm, s: &Snap, edge: f32, hub: Option<&crate::hub::ImageHub>) -> Node {
    let rows: Vec<Node> = s
        .rows
        .iter()
        .map(|r| {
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
            .frame(None, Some(64.0), Alignment::LEADING)
            .hover_surface(color(color::SURFACE_HOVER), 10.0)
            .a11y(A11yNode::new("", Role::Button, r.label.as_str()));
            forms::tappable_kb(n, f, &format!("row:{}", r.id), 10.0)
                .on_secondary(Action::from(format!("ctx:{}", r.id).as_str()))
        })
        .collect();
    let col =
        Node::vstack(Align::Start, Some(0.0), rows).padding(ins(0.0, edge - 10.0, 24.0, edge));
    Node::scroll(Axis::Vertical, None, col).key("live-scroll")
}

fn grid(
    cx: &Cx,
    f: &Fm,
    icons: &swiftly_ui::icons::Icons,
    s: &Snap,
    edge: f32,
    off_now: bool,
    hub: Option<&crate::hub::ImageHub>,
) -> Node {
    let ruler: Vec<Node> = s
        .ruler
        .iter()
        .map(|(m, label)| {
            text(
                cx,
                label,
                st(12.0, 500),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .frame(Some(30.0 * PER_MIN), Some(RULER_H), Alignment::LEADING)
            .tooltip(label.as_str())
            .key(format!("ruler:{m}").as_str())
        })
        .collect();
    let mut names = vec![Node::fixed(NAME_W, RULER_H)];
    let mut lanes = vec![Node::hstack(Align::Center, Some(0.0), ruler).frame(
        None,
        Some(RULER_H),
        Alignment::LEADING,
    )];
    for (ri, g) in s.grid.iter().enumerate() {
        let mut cells = Vec::new();
        let mut at = 0_u32;
        for (ci, c) in g.cells.iter().enumerate() {
            let (a, b) = (c.start.max(at), c.end.min(s.window_min));
            if b <= a {
                continue;
            }
            if a > at {
                cells.push(Node::fixed((a - at) as f32 * PER_MIN, 1.0));
            }
            let w = ((b - a) as f32 * PER_MIN - 2.0).max(1.0);
            let (fill, ink, meta_ink) = if c.gap {
                (
                    rgba(color::SURFACE_BASE, 0.0),
                    color::TEXT_TERTIARY,
                    color::TEXT_TERTIARY,
                )
            } else if c.airing {
                (
                    color(color::SURFACE_RAISED),
                    color::TEXT_PRIMARY,
                    color::TEXT_SECONDARY,
                )
            } else {
                (
                    color(color::SURFACE_CONTROL),
                    color::TEXT_PRIMARY,
                    color::TEXT_TERTIARY,
                )
            };
            let title = if c.gap {
                swiftly_l10n::t("Keine Programmdaten")
            } else {
                c.title.clone()
            };
            let body = if w < 56.0 {
                Node::fixed(0.0, 0.0)
            } else {
                let mut lines = vec![text(
                    cx,
                    &title,
                    st(13.0, if c.gap { 500 } else { 600 }),
                    ink,
                    Some(1),
                    swiftly_text::Align::Start,
                )];
                if !c.meta.is_empty() {
                    lines.push(text(
                        cx,
                        &c.meta,
                        st(12.0, 400),
                        meta_ink,
                        Some(1),
                        swiftly_text::Align::Start,
                    ));
                }
                Node::vstack(Align::Start, Some(3.0), lines)
            };
            let pad_x = if w < 56.0 { 0.0 } else { 12.0 };
            let bg = if c.gap {
                Node::rect(fill, 8.0).paint(swiftly_ui::Paint::Stroke {
                    color: color(color::BORDER_HAIRLINE),
                    width: 1.0,
                    radius: 8.0,
                })
            } else {
                Node::rect(fill, 8.0)
            };
            let n = body
                .padding(ins(0.0, pad_x, 0.0, pad_x))
                .frame(Some(w), Some(ROW_H - 4.0), Alignment::LEADING)
                .background(bg, Alignment::CENTER);
            let n = n.clipped().tooltip(c.label.as_str()).a11y(A11yNode::new(
                "",
                Role::Button,
                c.label.as_str(),
            ));
            cells.push(forms::tappable_kb(n, f, &format!("cell:{ri}:{ci}"), 8.0));
            cells.push(Node::fixed(2.0, 1.0));
            at = b;
        }
        // The same tile as the list (logo, initials as the fallback); the rows carry what the core knows of the channel.
        let known = s.rows.iter().find(|r| r.id == g.id);
        let initials = known.map_or_else(
            || g.name.chars().take(3).collect::<String>(),
            |r| r.initials.clone(),
        );
        let name = Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                text(
                    cx,
                    &g.number,
                    st(13.0, 500),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::End,
                )
                .frame(Some(26.0), None, Alignment::TRAILING),
                tile(
                    cx,
                    hub,
                    known.and_then(|r| r.logo.as_ref()),
                    &initials,
                    known.map_or(0, |r| r.hue),
                ),
                text(
                    cx,
                    &g.name,
                    st(14.0, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .frame(
                    Some(NAME_W - 26.0 - TILE_W - 16.0),
                    None,
                    Alignment::LEADING,
                ),
            ],
        )
        .frame(Some(NAME_W), Some(ROW_H), Alignment::LEADING)
        .a11y(A11yNode::new("", Role::Button, g.name.as_str()));
        names.push(forms::tappable_kb(name, f, &format!("name:{}", g.id), 8.0));
        lanes.push(Node::hstack(Align::Center, Some(0.0), cells).frame(
            None,
            Some(ROW_H),
            Alignment::LEADING,
        ));
    }
    // The lanes scroll sideways under a fixed name column; the now line crosses all of them.
    let total_h = RULER_H + ROW_H * s.grid.len() as f32;
    let width = PER_MIN * s.window_min as f32;
    let lanes = Node::vstack(Align::Start, Some(0.0), lanes).frame(
        Some(width),
        None,
        Alignment::TOP_LEADING,
    );
    let now_line = Node::rect(rgba(color::TEXT_PRIMARY, 0.28), 0.0)
        .frame(Some(2.0), Some(total_h), Alignment::TOP_LEADING)
        .padding(ins(0.0, PER_MIN * s.now_min as f32, 0.0, 0.0))
        .frame(Some(width), Some(total_h), Alignment::TOP_LEADING);
    let lanes = lanes.overlay(now_line, Alignment::TOP_LEADING);
    // The now tag (`.nowtag`): an accent pill with the core's clock text, centred on the now line in the ruler.
    let tag = text(
        cx,
        &s.now_label,
        st(12.0, 600),
        color::TEXT_ON_ACCENT,
        Some(1),
        swiftly_text::Align::Center,
    )
    .padding(ins(0.0, 7.0, 0.0, 7.0))
    .frame(None, Some(22.0), Alignment::CENTER)
    .background(
        Node::rect(color(color::ACCENT_SELECTION), 11.0),
        Alignment::CENTER,
    )
    .padding(ins(5.0, PER_MIN * s.now_min as f32 - 24.0, 0.0, 0.0))
    .frame(Some(width), Some(RULER_H), Alignment::TOP_LEADING);
    let lanes = if s.now_label.is_empty() {
        lanes
    } else {
        lanes.overlay(tag, Alignment::TOP_LEADING)
    };
    let side = Node::scroll(Axis::Horizontal, None, lanes).key("live-guide-h");
    let both = Node::hstack(
        Align::Start,
        Some(0.0),
        vec![Node::vstack(Align::Start, Some(0.0), names), side],
    )
    .padding(ins(0.0, edge, 24.0, edge));
    let page = Node::scroll(Axis::Vertical, None, both).key("live-scroll");
    if !off_now {
        return page;
    }
    // "Jetzt": back to the now line, at the left edge of the time area, on the ruler row.
    let pill = Node::hstack(
        Align::Center,
        Some(6.0),
        vec![
            icons
                .node("caret-left", 11.0, true, color(color::TEXT_SECONDARY))
                .a11y_hidden(),
            text(
                cx,
                swiftly_l10n::tr("Jetzt"),
                st(13.0, 500),
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
        ],
    )
    .padding(ins(0.0, 13.0, 0.0, 13.0))
    .frame(None, Some(30.0), Alignment::CENTER)
    .background(
        Node::rect(color(color::SURFACE_CONTROL), 15.0),
        Alignment::CENTER,
    )
    .a11y(A11yNode::new("", Role::Button, swiftly_l10n::tr("Jetzt")))
    .key("jetzt")
    .on_tap(Action::from("jetzt"))
    .padding(ins(1.0, edge + NAME_W, 0.0, 0.0));
    page.overlay(pill, Alignment::TOP_LEADING)
}

/// "Sender bearbeiten" (`LiveEditChannels`, design `editPage`): a star (favourite) and a switch (shown) in every row.
fn edit_page(
    cx: &Cx,
    f: &Fm,
    icons: &swiftly_ui::icons::Icons,
    s: &Snap,
    edge: f32,
    hub: Option<&crate::hub::ImageHub>,
) -> Node {
    let head = Node::hstack(
        Align::Center,
        Some(8.0),
        vec![
            text(
                cx,
                &swiftly_l10n::t("Sender bearbeiten"),
                st(26.0, 700),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            Node::spacer(),
            chip(cx, swiftly_l10n::tr("Fertig"), false, "edit.done"),
        ],
    )
    .padding(ins(46.0, edge, 10.0, edge));
    let rows: Vec<Node> = s
        .edit
        .iter()
        .map(|r| {
            let name_c = if r.visible {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_TERTIARY
            };
            let star = icons
                .node(
                    if r.favourite { "star.fill" } else { "star" },
                    18.0,
                    !r.favourite,
                    if r.favourite {
                        color(crate::look_glow::accent())
                    } else {
                        color(color::TEXT_SECONDARY)
                    },
                )
                .frame(Some(34.0), Some(34.0), Alignment::CENTER)
                .a11y(A11yNode::new(
                    "",
                    Role::Button,
                    if r.favourite {
                        swiftly_l10n::t("Aus Favoriten")
                    } else {
                        swiftly_l10n::t("Zu Favoriten")
                    },
                ))
                .key(format!("edit.fav:{}", r.id).as_str())
                .on_tap(Action::from(format!("edit.fav:{}", r.id).as_str()));
            let switch = forms::toggle_switch_mac(r.visible)
                .a11y(A11yNode::new(
                    "",
                    Role::Switch,
                    format!("{} {}", r.name, swiftly_l10n::t("Sichtbar")),
                ))
                .key(format!("edit.show:{}", r.id).as_str())
                .on_tap(Action::from(format!("edit.show:{}", r.id).as_str()));
            Node::hstack(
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
                    text(
                        cx,
                        &r.name,
                        st(15.0, 600),
                        name_c,
                        Some(1),
                        swiftly_text::Align::Start,
                    )
                    .frame(None, None, Alignment::LEADING),
                    Node::spacer(),
                    star,
                    switch,
                ],
            )
            .padding(ins(8.0, 10.0, 8.0, 10.0))
            .frame(None, Some(56.0), Alignment::LEADING)
        })
        .collect();
    let _ = f;
    let col = Node::vstack(Align::Start, Some(0.0), rows).padding(ins(0.0, edge, 24.0, edge));
    let page = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            head,
            Node::scroll(Axis::Vertical, None, col).key("live-edit-scroll"),
        ],
    );
    fill_frame(page, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}
