//! The desktop player's menu box: the core's `PlayerVm::menus()` flattened into rows the box draws. The core owns the
//! levels, the texts and every action; this file only decides which rows a level shows on a desktop and where the box
//! hangs under the bar's capsule.

use crate::player_host::EpisodeCardData;
use swiftly_layout::Rect;
use swiftly_vm::{
    ChaptersPart, HandoffState, MenuAction, MenuLevel, PanelTab, PlayerMenus, TrackChoice,
    TrackTab, Words,
};

/// The capsule button a menu opens from (the box hangs under it and the button shows the open state).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    /// "Folgen": the episodes and chapters box (films: chapters only).
    Folgen,
    /// "Untertitel": Ton & Untertitel and the levels below it.
    Tracks,
    /// "Einstellungen": Optionen and the levels below it.
    Settings,
    /// "Übergeben an".
    Handoff,
}

impl Half {
    /// The level the box starts on.
    pub fn first_level(self) -> MenuLevel {
        match self {
            Half::Folgen => MenuLevel::Episodes(PanelTab::Episodes),
            Half::Tracks => MenuLevel::Tracks(TrackTab::Subtitles),
            Half::Settings => MenuLevel::Options,
            Half::Handoff => MenuLevel::Handoff,
        }
    }
}

/// The open menu box: which button it hangs under, the level it shows and the highlighted row (keyboard).
#[derive(Clone, Debug, PartialEq)]
pub struct Pm {
    pub from: Half,
    pub level: MenuLevel,
    /// Index into [`Page::actions`].
    pub hl: Option<usize>,
}

/// One drawn row of a level.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// The level's title; `back` (an action index) draws the back chevron.
    Title { text: String, back: Option<usize> },
    /// The tab row (Untertitel | Ton): text, selected, action index.
    Tabs(Vec<(String, bool, usize)>),
    /// A row that opens a level: title, value, action index.
    Nav {
        title: String,
        value: String,
        act: usize,
    },
    /// A row of the desktop's settings sheet (`SwiftlyPlayerSheetListRow.pick`): its symbol, its name and what is set; `opens`
    /// is a row that leaves the sheet's list (Gemeinsam schauen) and carries a chevron.
    Pick {
        symbol: &'static str,
        title: String,
        value: Option<String>,
        opens: bool,
        act: usize,
    },
    /// A rare action under the settings rows, small and quiet (`SwiftlyPlayerSheetListRow.quiet`: Problem melden).
    Quiet {
        symbol: &'static str,
        title: String,
        act: usize,
    },
    /// The quiet sentence under the choices of the settings sheet (the zoom's explanation), two lines.
    Hint(String),
    /// A choice row with a check.
    Check {
        label: String,
        detail: Option<String>,
        selected: bool,
        act: usize,
    },
    /// A device of the hand-over list: its icon (by kind), name and second line.
    Device {
        name: String,
        detail: Option<String>,
        symbol: &'static str,
        act: usize,
    },
    /// A plain action row; `key` names the node when a screen test or the host looks for it.
    Press {
        title: String,
        act: usize,
        key: Option<&'static str>,
    },
    /// A person of the group: the name, how far they are at the end (`SwiftlyMenuRowSpec.person`).
    Person { name: String, status: String },
    /// Leaving the group: the door and the word in the warning colour.
    Leave { title: String, act: usize },
    /// A small heading above capsules.
    Heading(String),
    /// The title of a column of Untertitel & Ton: small capitals, the only ones the Mac draws (`PlayerMenuSheets.column`).
    ColumnTitle(String),
    /// Capsules in one row: text, selected, action index.
    Capsules(Vec<(String, bool, usize)>),
    /// A group of the desktop's Aussehen page (`MenuCapsuleRow`, compact): its caption over choices that share the row's width.
    Choices {
        caption: String,
        cells: Vec<(String, bool, usize)>,
    },
    /// The timing stepper (`MenuStepRow` in `MenuRows.swift`): the value large with its meaning under it, "Zurücksetzen" at
    /// the right of both, and two wide buttons below. `reset` is `None` while there is nothing to reset; the value's two
    /// lines are taller than it, so the buttons stay under the pointer when the first press brings it up.
    Stepper {
        value: String,
        meaning: String,
        reset: Option<(String, usize)>,
        earlier: (String, usize),
        later: (String, usize),
    },
    /// A quiet sentence; in the desktop's track columns the line that says they are being loaded.
    Note(String),
    /// A hairline between groups.
    Rule,
    /// The "Staffel N" button of the Folgen tab (opens the season list): text, action index.
    Season { text: String, act: usize },
    /// One episode row: the card the core's host built, `card` its index.
    Episode {
        card: usize,
        title: String,
        sub: Option<String>,
        progress: Option<f32>,
        watched: bool,
        current: bool,
        act: usize,
    },
}

/// Height of a row of the box (pt).
pub const ROW_H: f32 = 44.0;
/// The value and its meaning over the stepper's buttons: 8 above, a line of 32, 2, a line of 16, 12 below.
pub const STEP_HEAD: f32 = 70.0;
/// The stepper's buttons: a row and 4 (`row + Spacing.xs`).
pub const STEP_BUTTON: f32 = ROW_H + 4.0;

impl Item {
    /// The height the box gives this row.
    pub fn height(&self) -> f32 {
        match self {
            Item::Title { .. } => 44.0,
            Item::Tabs(_) => 44.0,
            Item::Heading(_) => 32.0,
            // `SheetLook.captionHeight` and `captionGap` of the Mac.
            Item::ColumnTitle(_) => 16.0 + 6.0,
            Item::Capsules(_) => 44.0,
            // 3 above, the caption's line of 16, 5, the choices of 32, 6 below.
            Item::Choices { .. } => 62.0,
            Item::Stepper { .. } => STEP_HEAD + STEP_BUTTON + 4.0,
            // `Size.sheetRowHeight`.
            Item::Quiet { .. } => 36.0,
            // 8 above, two lines of 16.
            Item::Hint(_) => 40.0,
            Item::Rule => 13.0,
            Item::Season { .. } => 48.0,
            Item::Episode { .. } => 60.0,
            _ => ROW_H,
        }
    }

    /// The action index of a row that can be pressed.
    pub fn act(&self) -> Option<usize> {
        match self {
            Item::Nav { act, .. }
            | Item::Pick { act, .. }
            | Item::Quiet { act, .. }
            | Item::Check { act, .. }
            | Item::Device { act, .. }
            | Item::Press { act, .. }
            | Item::Leave { act, .. }
            | Item::Episode { act, .. } => Some(*act),
            _ => None,
        }
    }

    /// Everything the arrow keys reach in this row, in order: the stepper has three things to press, a plain row one.
    fn presses(&self) -> Vec<usize> {
        match self {
            Item::Stepper {
                earlier,
                later,
                reset,
                ..
            } => [Some(earlier), Some(later), reset.as_ref()]
                .into_iter()
                .flatten()
                .map(|(_, act)| *act)
                .collect(),
            _ => self.act().into_iter().collect(),
        }
    }

    /// Rows that stay above the scrolling part of the box (title and tabs).
    pub fn sticky(&self) -> bool {
        matches!(
            self,
            Item::Title { .. } | Item::Tabs(_) | Item::Season { .. }
        )
    }
}

/// A level as rows, and the actions the rows refer to by index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub items: Vec<Item>,
    /// Catalyst sheets reuse the same action indices for both lists and the tool row.
    pub(crate) columns: Option<(usize, usize)>, // first right row, first tool

    pub actions: Vec<MenuAction>,
    /// Action indices of the rows the keyboard walks through, in order.
    pub walk: Vec<usize>,
    /// Action index of an episode row -> its card index (the host plays it; the core has no action for it).
    pub episode_of: Vec<(usize, usize)>,
}

/// What the Folgen box shows besides the core's tabs and season list: the host's episode cards and the core's chapters.
pub struct Panel<'a> {
    pub cards: &'a [EpisodeCardData],
    /// The running episode's card.
    pub current: Option<usize>,
    pub chapters: &'a ChaptersPart,
    /// Formats a start time.
    pub time: fn(f64) -> String,
    /// The picture has been running for a while and no sound track came: the film has none.
    pub silent: bool,
}

impl Page {
    fn add(&mut self, a: MenuAction) -> usize {
        self.actions.push(a);
        self.actions.len() - 1
    }

    /// Top of item `i` (pt) from the top of the scrolling part, and its height.
    pub fn scroll_span(&self, item: usize) -> (f32, f32) {
        let mut y = 0.0;
        for (i, it) in self.items.iter().filter(|it| !it.sticky()).enumerate() {
            if i == item {
                return (y, it.height());
            }
            y += it.height();
        }
        (y, 0.0)
    }

    /// The scrolling item that shows action `act`.
    pub fn item_of(&self, act: usize) -> Option<usize> {
        self.items
            .iter()
            .filter(|it| !it.sticky())
            .position(|it| it.presses().contains(&act))
    }

    /// The pressed row after `step` (±1) from `hl`, wrapping.
    pub fn walk_from(&self, hl: Option<usize>, step: i32) -> Option<usize> {
        if self.walk.is_empty() {
            return None;
        }
        let at = hl.and_then(|h| self.walk.iter().position(|a| *a == h));
        let n = self.walk.len() as i32;
        let next = match at {
            Some(i) => (i as i32 + step).rem_euclid(n),
            None if step > 0 => 0,
            None => n - 1,
        };
        Some(self.walk[next as usize])
    }
}

/// What the account cannot do right now (what no desktop can do, the core never offers: `MenuSystem::Desktop`). "Gemeinsam schauen" is listed only while the hub may create a group (`desk::together_offered`), "Problem melden" only while the Seerr account
/// may report (`desk::report_offered`, the core's title menu).
fn supported(a: &MenuAction) -> bool {
    match a {
        MenuAction::ReportProblem => crate::desk::report_offered(),
        MenuAction::StartTogether => crate::desk::together_offered(),
        _ => true,
    }
}

/// Which level the back chevron goes to (`None`: the level is the box's first page).
pub fn parent(level: MenuLevel, from: Half) -> Option<MenuLevel> {
    match level {
        MenuLevel::Speed
        | MenuLevel::Sleep
        | MenuLevel::Picture
        | MenuLevel::Quality
        | MenuLevel::Together => Some(MenuLevel::Options),
        MenuLevel::SubtitleLook => Some(MenuLevel::Tracks(TrackTab::Subtitles)),
        MenuLevel::TimeAdjust(tab) => Some(MenuLevel::Tracks(tab)),
        MenuLevel::Options | MenuLevel::Tracks(_) | MenuLevel::Handoff => {
            let _ = from;
            None
        }
        MenuLevel::Episodes(_) => None,
        MenuLevel::Seasons => Some(MenuLevel::Episodes(PanelTab::Episodes)),
    }
}

pub(crate) fn words(w: &Words) -> String {
    match w {
        Words::Key(k) => swiftly_l10n::t(k),
        Words::Count(k, n) => swiftly_l10n::t_args(k, &[swiftly_l10n::Arg::Int(*n)]),
        Words::Pair(a, b) => format!("{} · {}", swiftly_l10n::t(a), swiftly_l10n::t(b)),
        Words::Literal(s) => s.clone(),
    }
}

fn track_label(t: &TrackChoice) -> String {
    if t.label_is_key {
        swiftly_l10n::t(&t.label)
    } else {
        t.label.clone()
    }
}

fn capsules(page: &mut Page, choices: &[swiftly_vm::MenuChoice]) -> Item {
    let mut cells = Vec::new();
    for c in choices {
        let a = page.add(c.action.clone());
        cells.push((words(&c.label), c.selected, a));
    }
    Item::Capsules(cells)
}

/// The left list of the desktop's settings sheet (`PlayerSettingsContent.list`): the rows whose choices stand beside them
/// first, with their symbol and value, then a line, Gemeinsam schauen and, small and quiet, Problem melden.
fn settings_rows(menus: &PlayerMenus) -> Page {
    let mut p = Page::default();
    let mut rest = Vec::new();
    for r in &menus.options.rows {
        if !supported(&r.action) {
            continue;
        }
        let symbol = match r.action {
            MenuAction::Open(MenuLevel::Speed) => "gauge",
            MenuAction::Open(MenuLevel::Picture) => "expand",
            MenuAction::Open(MenuLevel::Sleep) => "moon",
            MenuAction::Open(MenuLevel::Quality) => "chart-bar",
            _ => {
                rest.push(r);
                continue;
            }
        };
        let act = p.add(r.action.clone());
        p.items.push(Item::Pick {
            symbol,
            title: words(&r.title),
            value: Some(words(&r.value)),
            opens: false,
            act,
        });
    }
    let report = menus
        .options
        .footer
        .iter()
        .find(|r| r.action == MenuAction::ReportProblem && supported(&r.action));
    if !rest.is_empty() || report.is_some() {
        p.items.push(Item::Rule);
    }
    for r in rest {
        let together = matches!(
            r.action,
            MenuAction::StartTogether | MenuAction::Open(MenuLevel::Together)
        );
        let act = p.add(r.action.clone());
        p.items.push(Item::Pick {
            symbol: if together { "users" } else { "sliders" },
            title: words(&r.title),
            value: (!together).then(|| words(&r.value)),
            opens: true,
            act,
        });
    }
    if let Some(r) = report {
        let act = p.add(r.action.clone());
        p.items.push(Item::Quiet {
            symbol: "warning-outline",
            title: words(&r.title),
            act,
        });
    }
    p
}

/// The minutes and bitrates the settings sheet offers (`PlayerMenuSpecs.sleepShown`, `bitrateShown`); the chosen one is
/// always among them.
const SLEEP_SHOWN: [i64; 3] = [15, 30, 60];
const BITRATE_SHOWN: [i64; 4] = [40, 20, 8, 4];

/// The bare number of a choice of the core ("15", "40"), 0 without one.
fn number(w: &Words) -> i64 {
    match w {
        Words::Count(_, n) => *n,
        Words::Literal(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

/// The words around the numbers of [`numbered`], keys it hands to the catalogue.
const MINUTES: &str = "%lld Min.";
const MEGABITS: &str = "%lld Mbit/s";

/// The choices of the settings sheet that are numbers, each a row like every other choice: "30 Min.", "1 Std.", "20 Mbit/s".
fn numbered(page: &mut Page, choices: &[swiftly_vm::MenuChoice], shown: &[i64], unit: &str) {
    for c in choices {
        let n = number(&c.label);
        if !c.selected && !shown.contains(&n) {
            continue;
        }
        let act = page.add(c.action.clone());
        page.items.push(Item::Check {
            label: if unit == MINUTES && n == 60 {
                swiftly_l10n::t("1 Std.")
            } else {
                swiftly_l10n::t_args(unit, &[swiftly_l10n::Arg::Int(n)])
            },
            detail: None,
            selected: c.selected,
            act,
        });
    }
}

/// A plain choice of the core as a row with a check.
fn choice(page: &mut Page, c: &swiftly_vm::MenuChoice) {
    let act = page.add(c.action.clone());
    page.items.push(Item::Check {
        label: words(&c.label),
        detail: c.detail.as_ref().map(words),
        selected: c.selected,
        act,
    });
}

/// The line of an empty list of sound tracks.
fn no_track(silent: bool) -> String {
    if silent {
        swiftly_l10n::t("Kein Ton")
    } else {
        swiftly_l10n::t("Spuren werden geladen …")
    }
}

/// How long the picture runs without a sound track before the film counts as silent (ms; a slow answer has that long).
pub const SILENT_AFTER_MS: f64 = 2000.0;

/// The rows of `level` from the core's menus.
/// `search_offered`: the server can search subtitles (a host fact; the core lists the row either way).
pub(crate) fn page_for(
    menus: &PlayerMenus,
    level: MenuLevel,
    from: Half,
    search_offered: bool,
    panel: &Panel<'_>,
    desktop: bool,
) -> Page {
    let split = desktop
        && from == Half::Settings
        && matches!(
            level,
            MenuLevel::Options
                | MenuLevel::Speed
                | MenuLevel::Picture
                | MenuLevel::Sleep
                | MenuLevel::Quality
        );
    let mut p = if split {
        settings_rows(menus)
    } else {
        Page::default()
    };
    let choices_first = split && level != MenuLevel::Options;
    let level = if split && level == MenuLevel::Options {
        if p.actions.contains(&MenuAction::Open(MenuLevel::Speed)) {
            MenuLevel::Speed
        } else if let Some(first) = p.actions.iter().find_map(|a| match a {
            MenuAction::Open(l @ (MenuLevel::Picture | MenuLevel::Sleep | MenuLevel::Quality)) => {
                Some(*l)
            }
            _ => None,
        }) {
            first
        } else {
            return p;
        }
    } else {
        level
    };
    let boundary = p.items.len();
    let back = if split {
        None
    } else {
        parent(level, from).map(|l| p.add(MenuAction::Open(l)))
    };
    let title = |p: &mut Page, text: String| {
        if !split {
            p.items.push(Item::Title { text, back });
        }
    };
    match level {
        MenuLevel::Options => {
            for r in &menus.options.rows {
                if !supported(&r.action) {
                    continue;
                }
                let act = p.add(r.action.clone());
                p.items.push(Item::Nav {
                    title: words(&r.title),
                    value: words(&r.value),
                    act,
                });
            }
            let foot: Vec<_> = menus
                .options
                .footer
                .iter()
                .filter(|r| supported(&r.action))
                .collect();
            if !foot.is_empty() {
                p.items.push(Item::Rule);
            }
            for r in foot {
                let act = p.add(r.action.clone());
                p.items.push(Item::Press {
                    title: words(&r.title),
                    act,
                    key: None,
                });
            }
        }
        MenuLevel::Episodes(tab) => {
            let e = &menus.episodes;
            if e.tabs.len() > 1 {
                let mut cells = Vec::new();
                for x in &e.tabs {
                    let act = p.add(MenuAction::Open(MenuLevel::Episodes(*x)));
                    let name = match x {
                        PanelTab::Episodes => swiftly_l10n::t("Folgen"),
                        PanelTab::Chapters => swiftly_l10n::t(panel.chapters.title),
                    };
                    cells.push((name, *x == tab, act));
                }
                p.items.push(Item::Tabs(cells));
            }
            if tab == PanelTab::Episodes {
                if let Some(b) = &e.season_button {
                    let act = p.add(b.action.clone());
                    p.items.push(Item::Season {
                        text: {
                            // "Staffel" + "Staffel 1" would say the word twice.
                            let word = swiftly_l10n::tr("Staffel");
                            format!("{} {}", words(&b.title), words(&b.value))
                                .replace(&format!("{word} {word}"), word)
                        },
                        act,
                    });
                }
                for (i, d) in panel.cards.iter().enumerate() {
                    let act = p.add(MenuAction::Open(MenuLevel::Episodes(PanelTab::Episodes)));
                    p.episode_of.push((act, i));
                    p.items.push(Item::Episode {
                        card: i,
                        title: if desktop {
                            d.number
                                .map_or_else(|| d.title.clone(), |n| format!("{n}. {}", d.title))
                        } else {
                            d.header.clone()
                        },
                        sub: d.sub.clone(),
                        progress: d.progress,
                        watched: d.watched,
                        current: Some(i) == panel.current,
                        act,
                    });
                }
            } else {
                for r in &panel.chapters.rows {
                    let act = p.add(MenuAction::Player(swiftly_vm::PlayerIntent::JumpToChapter(
                        r.index,
                    )));
                    let name = r.name.clone().unwrap_or_else(|| {
                        swiftly_l10n::t_args(
                            panel.chapters.number_title,
                            &[swiftly_l10n::Arg::Int(r.number)],
                        )
                    });
                    p.items.push(Item::Check {
                        label: name,
                        detail: Some((panel.time)(r.start)),
                        selected: r.current,
                        act,
                    });
                }
            }
        }
        MenuLevel::Seasons => {
            let e = &menus.episodes;
            title(&mut p, words(&e.seasons_title));
            for c in &e.seasons {
                let act = p.add(c.action.clone());
                p.items.push(Item::Check {
                    label: words(&c.label),
                    detail: None,
                    selected: c.selected,
                    act,
                });
            }
        }
        MenuLevel::Speed | MenuLevel::Picture => {
            let page = if level == MenuLevel::Speed {
                &menus.speed
            } else {
                &menus.picture
            };
            title(&mut p, words(&page.title));
            for c in &page.choices {
                let act = p.add(c.action.clone());
                p.items.push(Item::Check {
                    label: words(&c.label),
                    detail: c.detail.as_ref().map(words),
                    selected: c.selected,
                    act,
                });
            }
            // The hint describes the chosen mode, so it stands only under "Zoomen".
            let zoomed = page.choices.iter().any(|c| {
                c.selected
                    && c.action
                        == MenuAction::Player(swiftly_vm::PlayerIntent::Picture(
                            swiftly_playback::engine::PictureMode::Zoom,
                        ))
            });
            if split && zoomed {
                p.items.push(Item::Hint(swiftly_l10n::t(
                    "Zoomen füllt oben und unten, rechts und links bleibt Rand.",
                )));
            }
        }
        // The sheet: Aus, a handful of minutes and the end of the episode, one row each (`PlayerSettingsContent.choices`).
        MenuLevel::Sleep if split => {
            let mut own = menus.sleep.choices.iter();
            if let Some(off) = own.next() {
                choice(&mut p, off);
            }
            numbered(&mut p, &menus.sleep.minutes, &SLEEP_SHOWN, MINUTES);
            for c in own {
                choice(&mut p, c);
            }
        }
        // The Technikschild is a switch of Einstellungen > Wiedergabe there, not of the player's sheet.
        MenuLevel::Quality if split => {
            choice(&mut p, &menus.quality.original);
            if menus.quality.offered {
                numbered(&mut p, &menus.quality.bitrates, &BITRATE_SHOWN, MEGABITS);
            }
        }
        MenuLevel::Sleep => {
            title(&mut p, words(&menus.sleep.title));
            for c in &menus.sleep.choices {
                let act = p.add(c.action.clone());
                p.items.push(Item::Check {
                    label: words(&c.label),
                    detail: None,
                    selected: c.selected,
                    act,
                });
            }
            p.items
                .push(Item::Heading(words(&menus.sleep.minutes_title)));
            let caps = capsules(&mut p, &menus.sleep.minutes);
            p.items.push(caps);
        }
        MenuLevel::Quality => {
            title(&mut p, words(&menus.quality.title));
            if menus.quality.offered {
                let o = &menus.quality.original;
                let act = p.add(o.action.clone());
                p.items.push(Item::Check {
                    label: words(&o.label),
                    detail: o.detail.as_ref().map(words),
                    selected: o.selected,
                    act,
                });
                p.items
                    .push(Item::Heading(words(&menus.quality.bitrate_title)));
                let caps = capsules(&mut p, &menus.quality.bitrates);
                p.items.push(caps);
            }
            p.items.push(Item::Rule);
            let act = p.add(menus.quality.badge_action.clone());
            p.items.push(Item::Check {
                label: words(&menus.quality.badge_title),
                detail: None,
                selected: menus.quality.badge_on,
                act,
            });
        }
        MenuLevel::Together => {
            if let Some(t) = menus.together.as_ref().filter(|_| desktop) {
                // The page bears the group's name.
                title(&mut p, t.group_name.clone());
                for m in &t.members {
                    p.items.push(Item::Person {
                        name: m.name.clone(),
                        status: words(&m.status),
                    });
                }
                p.items.push(Item::Rule);
                let act = p.add(t.leave.action.clone());
                p.items.push(Item::Leave {
                    title: words(&t.leave.title),
                    act,
                });
            } else if let Some(t) = &menus.together {
                title(&mut p, words(&t.title));
                p.items.push(Item::Heading(t.group_name.clone()));
                for m in &t.members {
                    p.items
                        .push(Item::Note(format!("{} · {}", m.name, words(&m.status))));
                }
                p.items.push(Item::Rule);
                let act = p.add(t.leave.action.clone());
                p.items.push(Item::Press {
                    title: words(&t.leave.title),
                    act,
                    key: None,
                });
            }
        }
        MenuLevel::Tracks(_) if desktop => {
            let t = &menus.tracks;
            let mut right = 0;
            for (i, tab) in [&t.audio, &t.subtitles].into_iter().enumerate() {
                if i == 1 {
                    right = p.items.len();
                }
                p.items
                    .push(Item::ColumnTitle(words(&tab.title).to_uppercase()));
                if i == 0 && tab.rows.is_empty() {
                    p.items.push(Item::Note(no_track(panel.silent)));
                }
                for r in &tab.rows {
                    let act = p.add(r.action.clone());
                    p.items.push(Item::Check {
                        label: track_label(r),
                        detail: None,
                        selected: r.selected,
                        act,
                    });
                }
            }
            p.columns = Some((right, p.items.len()));
            for tool in [&t.subtitle_time, &t.look] {
                let act = p.add(tool.action.clone());
                p.items.push(Item::Press {
                    title: words(&tool.title),
                    act,
                    key: None,
                });
            }
            if let Some(search) = t.subtitles.search.as_ref().filter(|_| search_offered) {
                let act = p.add(search.clone());
                p.items.push(Item::Press {
                    title: swiftly_l10n::t("Untertitel suchen"),
                    act,
                    key: Some("search:open"),
                });
            }
        }
        MenuLevel::Tracks(tab) => {
            let t = &menus.tracks;
            if t.tabs.len() > 1 {
                let mut cells = Vec::new();
                for x in &t.tabs {
                    let act = p.add(MenuAction::Open(MenuLevel::Tracks(*x)));
                    let name = match x {
                        TrackTab::Subtitles => swiftly_l10n::t("Untertitel"),
                        TrackTab::Audio => swiftly_l10n::t("Ton"),
                    };
                    cells.push((name, *x == tab, act));
                }
                p.items.push(Item::Tabs(cells));
            }
            let page = if tab == TrackTab::Subtitles {
                &t.subtitles
            } else {
                &t.audio
            };
            for r in &page.rows {
                let act = p.add(r.action.clone());
                p.items.push(Item::Check {
                    label: track_label(r),
                    detail: None,
                    selected: r.selected,
                    act,
                });
            }
            // The bar is up before the stream answers, so this menu can open too: with no audio track known yet, a quiet
            // line says the rows are coming (the page is rebuilt when the tracks arrive).
            if t.audio.rows.is_empty() {
                p.items.push(Item::Note(no_track(panel.silent)));
            }
            if let Some(search) = page.search.as_ref().filter(|_| search_offered) {
                let act = p.add(search.clone());
                p.items.push(Item::Press {
                    title: swiftly_l10n::t("Untertitel suchen …"),
                    act,
                    key: Some("search:open"),
                });
            }
            p.items.push(Item::Rule);
            if tab == TrackTab::Subtitles {
                let act = p.add(t.look.action.clone());
                p.items.push(Item::Nav {
                    title: words(&t.look.title),
                    value: words(&t.look.value),
                    act,
                });
            }
            let time = if tab == TrackTab::Subtitles {
                &t.subtitle_time
            } else {
                &t.audio_time
            };
            let act = p.add(time.action.clone());
            p.items.push(Item::Nav {
                title: words(&time.title),
                value: words(&time.value),
                act,
            });
        }
        MenuLevel::SubtitleLook => {
            title(&mut p, words(&menus.look.title));
            for g in &menus.look.groups {
                if desktop {
                    if let Item::Capsules(cells) = capsules(&mut p, &g.choices) {
                        p.items.push(Item::Choices {
                            caption: words(&g.title),
                            cells,
                        });
                    }
                    continue;
                }
                p.items.push(Item::Heading(words(&g.title)));
                let caps = capsules(&mut p, &g.choices);
                p.items.push(caps);
            }
        }
        MenuLevel::TimeAdjust(tab) => {
            title(&mut p, words(&menus.time.title));
            if desktop {
                let tabs = [&menus.tracks.subtitles, &menus.tracks.audio]
                    .into_iter()
                    .zip([TrackTab::Subtitles, TrackTab::Audio])
                    .map(|(track, side)| {
                        let act = p.add(MenuAction::Open(MenuLevel::TimeAdjust(side)));
                        (words(&track.title), side == tab, act)
                    })
                    .collect();
                p.items.push(Item::Tabs(tabs));
            }
            if let Some(t) = menus.time.tabs.iter().find(|t| t.tab == tab) {
                let e = p.add(t.earlier.action.clone());
                let l = p.add(t.later.action.clone());
                let reset = t
                    .reset
                    .as_ref()
                    .map(|r| (words(&r.title), p.add(r.action.clone())));
                p.items.push(Item::Stepper {
                    value: t.value.clone(),
                    meaning: words(&t.meaning),
                    reset,
                    earlier: (words(&t.earlier.title), e),
                    later: (words(&t.later.title), l),
                });
            }
        }
        MenuLevel::Handoff => {
            let h = &menus.handoff;
            title(&mut p, words(&h.title));
            match h.state {
                HandoffState::List => {
                    for d in &h.rows {
                        let act = p.add(d.action.clone());
                        p.items.push(Item::Device {
                            name: d.name.clone(),
                            detail: d.detail.clone(),
                            symbol: crate::together_ui::device_symbol(d.kind),
                            act,
                        });
                    }
                }
                _ => {
                    if let Some(t) = &h.text {
                        p.items.push(Item::Note(words(t)));
                    }
                }
            }
        }
    }
    if split {
        p.columns = Some((boundary, p.items.len()));
    }
    // The title row's back chevron is an action too, but not a row the arrows stop on.
    p.walk = p.items.iter().flat_map(Item::presses).collect();
    if choices_first {
        p.walk
            .rotate_left(p.items[..boundary].iter().filter_map(Item::act).count());
    }
    p
}

/// Where the capsule's buttons sit (window points): the circle X right of the capsule, then the capsule's halves from
/// right to left. `slots` is the number of halves.
pub struct Slots {
    #[cfg_attr(not(test), allow(dead_code))]
    pub capsule: Rect,
    pub halves: Vec<Rect>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub close: Rect,
    /// Desktop only: the fullscreen half left of the close half (empty in the touch and tv forms).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fullscreen: Rect,
}

/// Capsule geometry: halves of `half_w` x `h`, a gap of 8 to the X circle of `h`, the right edge at `right`, centred on
/// the rail line `mid`.
pub fn slots(right: f32, mid: f32, n: usize, half_w: f32, h: f32) -> Slots {
    let close = Rect::new(right - h, mid - h / 2.0, h, h);
    let w = half_w * n as f32;
    let capsule = Rect::new(close.x - 8.0 - w, mid - h / 2.0, w, h);
    let halves = (0..n)
        .map(|i| Rect::new(capsule.x + half_w * i as f32, capsule.y, half_w, h))
        .collect();
    Slots {
        capsule,
        halves,
        fullscreen: Rect::new(close.x, close.y, 0.0, 0.0),
        close,
    }
}

/// Desktop geometry: two capsules of one height on the rail line `mid`. The window capsule (fullscreen, close: two halves)
/// ends at `right`; the menu capsule (`n` halves, the speaker last) ends a gap of 8 left of it.
pub fn desktop_slots(right: f32, mid: f32, n: usize, half_w: f32, h: f32) -> Slots {
    let y = mid - h / 2.0;
    let close = Rect::new(right - half_w, y, half_w, h);
    let fullscreen = Rect::new(close.x - half_w, y, half_w, h);
    let w = half_w * n as f32;
    let capsule = Rect::new(fullscreen.x - 8.0 - w, y, w, h);
    let halves = (0..n)
        .map(|i| Rect::new(capsule.x + half_w * i as f32, y, half_w, h))
        .collect();
    Slots {
        capsule,
        halves,
        close,
        fullscreen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_run_right_to_left_with_the_x_alone() {
        let s = slots(1000.0, 30.0, 3, 40.0, 36.0);
        assert_eq!(s.close.x + s.close.w, 1000.0);
        assert_eq!(s.capsule.x + s.capsule.w, s.close.x - 8.0);
        assert_eq!(s.halves.len(), 3);
        assert_eq!(s.halves[2].x + 40.0, s.capsule.x + s.capsule.w);
    }

    #[test]
    fn desktop_slots_put_fullscreen_and_close_in_one_capsule_and_the_speaker_last_in_the_menu_capsule()
     {
        let s = desktop_slots(1000.0, 30.0, 4, 40.0, 36.0);
        assert_eq!(s.close.x + s.close.w, 1000.0);
        assert_eq!(s.fullscreen.x + s.fullscreen.w, s.close.x);
        assert_eq!((s.close.y, s.close.h), (s.capsule.y, s.capsule.h));
        assert_eq!(s.capsule.x + s.capsule.w, s.fullscreen.x - 8.0);
        assert_eq!(s.halves.len(), 4);
        assert_eq!(s.halves[3].x + 40.0, s.capsule.x + s.capsule.w);
    }

    /// Gemeinsam schauen: the group's name is the title, every person has a row with their state at the end, and only
    /// "leave" can be pressed.
    #[test]
    fn the_group_page_bears_the_groups_name_and_only_leave_is_pressed() {
        use swiftly_vm::{
            GroupInfo, GroupMember, HandoffInput, MemberStatus, MenuInputs, MenuState, SleepState,
            TracksPart,
        };
        let state = MenuState {
            live: false,
            tempo: 1.0,
            sleep: SleepState::Off,
            picture: swiftly_playback::engine::PictureMode::Original,
            quality: None,
            series: false,
            has_chapters: false,
            tracks: TracksPart {
                audio: Vec::new(),
                subtitles: Vec::new(),
                subtitles_off: true,
                audio_delay_ms: 0,
                subtitle_delay_ms: 0,
            },
        };
        let member = |name: &str, me: bool, status: MemberStatus| GroupMember {
            name: name.into(),
            me,
            status,
        };
        let inputs = MenuInputs {
            language: "de".into(),
            tech_badge: false,
            group: Some(GroupInfo {
                name: "Filmabend".into(),
                members: vec![
                    member("Anna", true, MemberStatus::Watching),
                    member("Lena", false, MemberStatus::Paused),
                ],
            }),
            look: Default::default(),
            seasons: Vec::new(),
            shown_season: None,
            handoff: HandoffInput::Loading,
            system: swiftly_vm::MenuSystem::Desktop,
        };
        let menus = swiftly_vm::build_menus(&state, &inputs);
        let chapters = ChaptersPart {
            title: "Kapitel",
            number_title: "Kapitel %lld",
            rows: Vec::new(),
        };
        let panel = Panel {
            cards: &[],
            current: None,
            chapters: &chapters,
            time: |_| String::new(),
            silent: false,
        };
        let page = page_for(
            &menus,
            MenuLevel::Together,
            Half::Settings,
            false,
            &panel,
            true,
        );
        assert!(
            matches!(&page.items[0], Item::Title { text, .. } if text == "Filmabend"),
            "{:?}",
            page.items[0]
        );
        let people: Vec<(&str, &str)> = page
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Person { name, status } => Some((name.as_str(), status.as_str())),
                _ => None,
            })
            .collect();
        let status = |key: &'static str| words(&Words::Key(key));
        assert_eq!(
            people,
            [
                ("Anna", status("Du").as_str()),
                ("Lena", status("hat pausiert").as_str())
            ]
        );
        let Some(Item::Leave { act, .. }) = page.items.last() else {
            panic!("leave is the last row: {:?}", page.items);
        };
        assert_eq!(page.actions[*act], MenuAction::LeaveGroup);
        assert_eq!(page.walk, [*act], "nothing else can be pressed");
    }

    /// A film without a sound track says so once its picture runs, instead of loading tracks for ever.
    #[test]
    fn a_film_without_sound_says_so() {
        assert_eq!(no_track(false), swiftly_l10n::t("Spuren werden geladen …"));
        assert_eq!(no_track(true), swiftly_l10n::t("Kein Ton"));
        assert_ne!(no_track(true), no_track(false));
    }

    #[test]
    fn the_keyboard_walks_the_rows_and_wraps() {
        let mut p = Page::default();
        for i in 0..3 {
            let act = p.add(MenuAction::TechBadge(i == 0));
            p.items.push(Item::Press {
                title: i.to_string(),
                act,
                key: None,
            });
        }
        p.walk = p.items.iter().filter_map(Item::act).collect();
        assert_eq!(p.walk_from(None, 1), Some(0));
        assert_eq!(p.walk_from(Some(2), 1), Some(0));
        assert_eq!(p.walk_from(None, -1), Some(2));
        assert_eq!(p.walk_from(Some(0), -1), Some(2));
    }
}
