//! The Downloads page of the shared Rust UI, drawn from `DownloadsVm` parts after the app's own page
//! (`Sources/Shared/DownloadsView.swift`, the tab of the wide layout): the title with the pencil at its right, the storage
//! bar under it, the rows still loading under "L\u{00E4}dt gerade", the finished titles grouped by series, and in edit mode the
//! check circles and the delete button at the foot, which asks before it removes anything.
//!
//! A finished film opens its title page and a series its series page (`openItem`), the same pages as everywhere; there a
//! downloaded episode plays from its file. A right click on a row, or the menu key, offers
//! "Download entfernen"; the pencil removes several at once.

use crate::browse;
use crate::forms::{self, Fm};
use crate::home::{Form, ins, rgba, text};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use swiftly_design::tokens::touch;
use swiftly_design::tokens_generated::color;
use swiftly_downloads::{
    Art, DownloadItem, DownloadManagerState, DownloadRules, DownloadState, DownloadTransport,
    Effect, Intent, ProgressEstimator, RunningTransfer, TaskParts,
};
use swiftly_layout::{Align, Alignment, Point};
use swiftly_motion::catalogue::Id;
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::popover::{self, MenuController, MenuEntry, MenuItem, MenuOutcome};
use swiftly_ui::{Action, Animated, Cx, Env, ImageId, Motion, Node, PressStyle, Ui, UiEvent, feel};
use swiftly_vm::{
    DownloadRow, DownloadServices, DownloadsIntent, DownloadsVm, ListPart, OrphansPart, RowState,
    StoragePart, Tile,
};

use crate::live_downloads::{file_stamp, saved_picture};
use crate::load_sheets::{AddSheet, SeasonSheet, Sheet};
pub use crate::load_sheets::{LoadRequest, Look, Pictures};

#[path = "downloads_widgets.rs"]
pub(crate) mod widgets;
use widgets::st;

/// The open sheet as the view reads it; the revision tells the view when it changed.
#[derive(Clone)]
struct SheetPart {
    rev: u64,
    data: Arc<Sheet>,
}

impl PartialEq for SheetPart {
    fn eq(&self, other: &SheetPart) -> bool {
        self.rev == other.rev
    }
}

/// How far the check circle of edit mode slides in from the leading edge: its own width and the gap.
const CHECK_SLIDE: f32 = 28.0;

/// The demo transport: records nothing, runs nothing.
#[derive(Default)]
pub struct Quiet(Mutex<Vec<String>>);
impl DownloadTransport for Quiet {
    fn start(&self, parts: &TaskParts, _: &str, _: Option<&[u8]>) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(parts.description());
    }
    fn cancel(&self, _: &str, _: Option<i64>, _: i64, _: bool) {}
    fn resume(&self, _: &str) {}
    fn running(&self) -> Vec<RunningTransfer> {
        Vec::new()
    }
}
impl DownloadServices for Quiet {
    fn run(&self, _: &Effect) {}
}

/// Any transport behind the page: the demo's `Quiet` or the real file downloads.
pub struct Dyn(pub Arc<dyn DownloadTransport>);
impl DownloadTransport for Dyn {
    fn start(&self, parts: &TaskParts, address: &str, resume: Option<&[u8]>) {
        self.0.start(parts, address, resume);
    }
    fn cancel(
        &self,
        id: &str,
        task_generation: Option<i64>,
        new_generation: i64,
        want_resume_data: bool,
    ) {
        self.0
            .cancel(id, task_generation, new_generation, want_resume_data);
    }
    fn resume(&self, id: &str) {
        self.0.resume(id);
    }
    fn running(&self) -> Vec<RunningTransfer> {
        self.0.running()
    }
}

/// What the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    /// Two running, three finished (one series with three episodes).
    Mixed,
    /// Nothing stored.
    Empty,
    /// One title in every state: loading, waiting, paused, failed, done.
    States,
    /// The sample rows of the SwiftUI parity check (`ParitySnapshots.testDownloadsFilled`): one loading, one waiting,
    /// one failed, a series of eight finished episodes (1080p) and one finished film. Same ids, titles, sizes and states
    /// as the Swift fixture there, so both sides draw the same rows.
    Parity,
    /// Worst case (`break-ui`): 400 stored titles with the longest realistic, right-to-left, CJK and emoji names, one
    /// series with 400 episodes, sizes up to 90 GB.
    Worst,
}

fn film(
    id: &str,
    title: &str,
    bytes: i64,
    state: DownloadState,
    loaded: i64,
    at: f64,
) -> DownloadItem {
    let mut i = DownloadItem::new(id, "u1", Art::Film, title, bytes, at);
    i.state = state;
    i.loaded = loaded;
    i
}

fn episode(n: i64, state: DownloadState, loaded: i64) -> DownloadItem {
    let mut i = DownloadItem::new(
        format!("e{n}"),
        "u1",
        Art::Episode,
        // The made-up server names its episodes in the language of the app, as a real one does without metadata.
        swiftly_l10n::t_args("Folge %lld", &[n.into()]),
        900_000_000,
        20.0 + n as f64,
    );
    i.series = Some("Die Nachbarn".into());
    i.series_identifier = Some("s1".into());
    i.season = Some(1);
    i.episode = Some(n);
    i.state = state;
    i.loaded = loaded;
    i
}

fn items(s: Scenario) -> Vec<DownloadItem> {
    match s {
        Scenario::Empty => Vec::new(),
        Scenario::States => vec![
            film(
                "a1",
                "Der lange Weg",
                2_400_000_000,
                DownloadState::Loads,
                1_080_000_000,
                10.0,
            ),
            film(
                "a2",
                "Nachts im Zug",
                1_500_000_000,
                DownloadState::Waits,
                0,
                11.0,
            ),
            film(
                "a3",
                "Stille Wasser",
                1_800_000_000,
                DownloadState::Halted,
                600_000_000,
                12.0,
            ),
            film(
                "a4",
                "Kaputte Kopie",
                900_000_000,
                DownloadState::Error,
                0,
                13.0,
            ),
            film(
                "a5",
                "Das letzte Licht",
                1_200_000_000,
                DownloadState::Done,
                1_200_000_000,
                14.0,
            ),
        ],
        Scenario::Parity => {
            let mut v = vec![
                film(
                    "p1",
                    "Der lange Weg",
                    3_400_000_000,
                    DownloadState::Loads,
                    1_200_000_000,
                    10.0,
                ),
                film(
                    "p2",
                    "Nachts im Zug",
                    1_500_000_000,
                    DownloadState::Waits,
                    0,
                    11.0,
                ),
                film(
                    "p3",
                    "Kaputte Kopie",
                    900_000_000,
                    DownloadState::Error,
                    0,
                    12.0,
                ),
            ];
            for n in 1..=8 {
                let mut e = episode(n, DownloadState::Done, 700_000_000);
                e.bytes = 700_000_000;
                e.quality = Some(swiftly_downloads::DownloadQuality::Hd1080);
                v.push(e);
            }
            let mut done = film(
                "p4",
                "Stille Wasser",
                1_800_000_000,
                DownloadState::Done,
                1_800_000_000,
                40.0,
            );
            done.container = Some("mkv".into());
            v.push(done);
            v
        }
        Scenario::Worst => {
            let mut v: Vec<DownloadItem> = (0..400)
                .map(|n| {
                    let state = match n % 5 {
                        0 => DownloadState::Loads,
                        1 => DownloadState::Waits,
                        2 => DownloadState::Halted,
                        3 => DownloadState::Error,
                        _ => DownloadState::Done,
                    };
                    let bytes = if n % 7 == 0 {
                        90_000_000_000
                    } else {
                        1_500_000_000 + n as i64
                    };
                    film(
                        &format!("w{n}"),
                        crate::browse::worst_title(n),
                        bytes,
                        state,
                        bytes / 3,
                        10.0 + n as f64,
                    )
                })
                .collect();
            for n in 1..=400 {
                let mut e = episode(n, DownloadState::Done, 900_000_000);
                e.series = Some(crate::browse::worst_title(0).into());
                v.push(e);
            }
            v
        }
        Scenario::Mixed => vec![
            film(
                "f1",
                "Der lange Weg",
                2_400_000_000,
                DownloadState::Loads,
                1_080_000_000,
                10.0,
            ),
            episode(4, DownloadState::Halted, 300_000_000),
            film(
                "f2",
                "Stille Wasser",
                1_800_000_000,
                DownloadState::Done,
                1_800_000_000,
                11.0,
            ),
            episode(1, DownloadState::Done, 900_000_000),
            episode(2, DownloadState::Done, 900_000_000),
            episode(3, DownloadState::Done, 900_000_000),
        ],
    }
}

#[derive(Clone, PartialEq)]
struct Parts {
    list: Arc<ListPart>,
    storage: Arc<StoragePart>,
    /// The stored titles with everything the sub lines read (container, quality, runtime).
    items: Arc<Vec<DownloadItem>>,
    /// The estimated byte count of every loading or paused title, refreshed 30 times a second.
    shown: Vec<(String, i64)>,
    /// What the ring of each of them shows: it glides after the estimate (`Theme.progressTravel`).
    rings: Vec<(String, f32)>,
    edit: bool,
    selected: Vec<String>,
    /// The question over the delete button, or a list of the add sheet.
    menu: MenuController,
    /// The add popover or the season sheet.
    sheet: Option<SheetPart>,
    /// The first frame is over: rings that appear from now on play the reveal.
    settled: bool,
    /// Only the sheet draws: the page it floats over is the title page the sheet was opened from.
    sheet_only: bool,
    /// The page stands in the settings window ([`DownloadsScreen::embedded`]).
    embedded: bool,
    /// Finished files no list entry claims (u2-1b), read from the core.
    orphans: Arc<OrphansPart>,
    /// How many covers have been saved: a cover that arrives draws the page again.
    covers: u64,
    /// The free space on the disk, for the storage bar.
    free: i64,
}

struct Ctx {
    icons: Icons,
    /// The generated pictures of the demo list; empty over real downloads.
    posters: Vec<ImageId>,
    /// The folder the engine saved the covers in (`MacDownloads.imageAddress`: disk first); `None` in the demo.
    covers: Option<std::path::PathBuf>,
    /// What is known of the cover files, by file name, since the last cover was saved: the file's stamp, and whether it gave
    /// a picture. A file that is not there is not in it, so the next build looks again.
    seen: RefCell<HashMap<String, (u64, bool)>>,
    /// The count of saved covers `seen` belongs to (`live_downloads::covers_saved`).
    seen_at: Cell<u64>,
}

impl Ctx {
    /// A build of the page begins; `saved`: how many covers have been saved so far. A new one lets every file count again.
    fn begin_build(&self, cx: &Cx, saved: u64) {
        cx.kept.borrow_mut().begin_build();
        if self.seen_at.replace(saved) != saved {
            self.seen.borrow_mut().clear();
        }
    }

    /// The saved cover of `id` (`account`'s download folder), as the Mac shows it (`.fill`): cut to the shape of the
    /// `space` in pixels it is drawn in, never squeezed into it. Over real
    /// downloads a title without a file gets no picture (the caller draws the ground and the symbol); only the demo list
    /// uses generated art. The decoded pictures are kept with the services (`Cx::kept`), not with this screen: the image
    /// page is never given back, and a page that added its covers on every visit filled it until no new one had room.
    fn picture(&self, cx: &Cx, account: &str, id: &str, space: (u32, u32)) -> Option<ImageId> {
        let Some(dir) = &self.covers else {
            let h = id.bytes().fold(7_usize, |a, b| {
                a.wrapping_mul(31).wrapping_add(usize::from(b))
            });
            return self.posters.get(h % self.posters.len().max(1)).copied();
        };
        let file = DownloadItem::image_name(account, id);
        let name = format!("{file}@{}x{}", space.0, space.1);
        let seen = self.seen.borrow().get(&name).copied();
        let stamp = match seen {
            Some((_, false)) => return None,
            Some((stamp, true)) => stamp,
            None => file_stamp(&dir.join(&file))?,
        };
        let picture = saved_picture(cx, dir, &file, stamp, space);
        self.seen
            .borrow_mut()
            .insert(name, (stamp, picture.is_some()));
        picture
    }
}

/// Everything one row needs.
struct Line {
    key: String,
    ring_key: Option<String>,
    title: String,
    sub: String,
    state: RowState,
    /// A single title that was watched: the picture is dimmed and carries the check (`watchedCheckmark`).
    watched: bool,
    share: Option<f32>,
    /// The share the ring shows.
    ring_share: f32,
    picked: Option<bool>,
    group: bool,
    landscape: bool,
    picture: Option<String>,
    /// The account of the download (the cover's file name).
    account: String,
    /// Play the reveal when the ring changes state.
    reveal: bool,
}

/// The width of the content column.
fn col_w(env: &Env, f: &Fm) -> f32 {
    if f.place {
        env.size.w - 2.0 * forms::PLACE_MARGIN
    } else if f.form == Form::Desktop {
        env.size.w - 2.0 * browse::metrics(env).edge
    } else {
        env.size.w.min(f.col + 2.0 * f.edge) - 2.0 * f.edge
    }
}

/// The picture of a row: a film's or a series' poster and an episode's still (`DownloadRow.packageRow`).
const POSTER: (f32, f32) = (64.0, 96.0);
const STILL: (f32, f32) = (148.0, 83.0);
/// `Radius.thumb`.
const THUMB_RADIUS: f32 = 8.0;
/// The gap between the parts of a row (`Spacing.md`).
const ROW_GAP: f32 = 12.0;
/// The check circle of edit mode (`SwiftlyDownloadRow` sets the mark in `headingCategory`).
const CHECK: f32 = 17.0;
/// The arrow at the end of a series row: `Image(icon:size:)` without a font of its own stands in the body's 17, the size in
/// the call only picks the stroke.
const CHEVRON: f32 = 17.0;

/// The width of a row's words: what the picture, the circle and the control at the end leave.
fn words_width(col: f32, picture: f32, editing: bool, trailing: f32) -> f32 {
    let check = if editing { CHECK + ROW_GAP } else { 0.0 };
    let end = if trailing > 0.0 {
        trailing + ROW_GAP
    } else {
        0.0
    };
    (col - check - picture - ROW_GAP - end).max(80.0)
}

/// `SwiftlyDownloadRow`: picture, title, one line and the thin bar in a button, the ring beside it (a button of its own);
/// 12 between the parts, 8 above and below, no line between rows; in edit mode the check circle comes in first.
fn line(cx: &Cx, ctx: &Ctx, f: &Fm, env: &Env, l: &Line) -> Node {
    let icons = &ctx.icons;
    let (iw, ih) = if l.landscape { STILL } else { POSTER };
    let trailing = if l.group {
        CHEVRON
    } else if l.picked.is_none() {
        widgets::RING_HIT
    } else {
        0.0
    };
    let text_w = words_width(col_w(env, f), iw, l.picked.is_some(), trailing);
    let sub_colour = match l.state {
        RowState::Loading => crate::look_glow::accent(),
        RowState::Failed => color::STATE_ERROR,
        _ => color::TEXT_TERTIARY,
    };
    let tracked = |size: f32, weight: u16, tracking: f32| swiftly_design::TextStyle {
        tracking,
        ..st(size, weight)
    };
    let sub_style = swiftly_text::TextStyle::from(tracked(13.0, 400, 0.09)).with_tabular();
    let mut col = vec![
        text(
            cx,
            &l.title,
            tracked(15.0, 600, 0.14),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
        Node::text(
            cx,
            &l.sub,
            &sub_style,
            color(sub_colour),
            Some(1),
            swiftly_text::Align::Start,
        ),
    ];
    if let (Some(s), RowState::Loading | RowState::Paused) = (l.share, l.state) {
        col.push(widgets::bar(s, text_w).padding(ins(4.0, 0.0, 0.0, 0.0)));
    }
    let mut inner = Vec::new();
    if let Some(on) = l.picked {
        let check = icons
            .node(
                if on { "check-circle.fill" } else { "circle" },
                CHECK,
                !on,
                color(if on {
                    crate::look_glow::accent()
                } else {
                    color::TEXT_TERTIARY
                }),
            )
            .a11y_hidden();
        // The circle comes in from the leading edge (`.move(edge: .leading)` + opacity, leap) and goes the same way.
        inner.push(
            check
                .key(format!("check:{}", l.key).as_str())
                .appear_offset(-CHECK_SLIDE, 0.0)
                .exit_offset(-CHECK_SLIDE, 0.0)
                .appear_from(1.0, 0.0)
                .exit_to(1.0, 0.0)
                .opacity(1.0, feel::leap()),
        );
    }
    // Decoded to the pixels the row shows, so a long list fits the image page.
    let pixels = |pt: f32| (pt * env.scale).ceil().max(1.0) as u32;
    let space = (pixels(iw), pixels(ih));
    let pic = match ctx.picture(
        cx,
        &l.account,
        l.picture.as_deref().unwrap_or(&l.key),
        space,
    ) {
        Some(id) => Node::image(id, iw, ih, THUMB_RADIUS),
        // `NetworkImage(symbolText: landscape ? "tv" : "film")` on `Theme.area`.
        None => icons
            .node(
                if l.landscape {
                    "television"
                } else {
                    "film-strip"
                },
                22.0,
                true,
                color(color::TEXT_PRIMARY),
            )
            .frame(Some(iw), Some(ih), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_CONTROL), THUMB_RADIUS),
                Alignment::CENTER,
            ),
    };
    let pic = if l.watched {
        // `watchedCheckmark` (18, 5): the picture keeps its full colour, the check on its dark disc alone says "gesehen".
        let check = icons
            .node("check", 10.0, true, color(color::TEXT_PRIMARY))
            .frame(Some(18.0), Some(18.0), Alignment::CENTER)
            .background(
                Node::rect(rgba(color::SURFACE_BASE, 0.78), 9.0),
                Alignment::CENTER,
            )
            .padding(ins(5.0, 5.0, 0.0, 0.0));
        pic.overlay(check, Alignment::TOP_TRAILING)
    } else {
        pic
    };
    inner.push(pic);
    // The words take exactly the room that is left. No spacer behind them: with its gap and its least length it made the row,
    // and with it the page and the pencil, 20 wider than the window.
    inner.push(Node::vstack(Align::Start, Some(2.0), col).frame(
        Some(text_w),
        None,
        Alignment::LEADING,
    ));
    // Playing, unfolding and selecting hang on one button; the ring beside it is a button itself.
    let mut main = forms::tappable(
        browse::wide(
            Node::hstack(Align::Center, Some(ROW_GAP), inner),
            Alignment::LEADING,
        ),
        f,
        &l.key,
        10.0,
    )
    .press_style(PressStyle::Text);
    if f.form == Form::Desktop {
        // `Dim`: the press dims the content to 0.6 (`PressStyle::Text`); keyboard focus (Tab, then Return) fills the row with
        // `hoverArea` at radius 10 and nothing shows on hover.
        main = main
            .focusable(swiftly_ui::components::focus_id(l.key.as_str()), None)
            .focus_fill(
                swiftly_render::Color::new(1.0, 1.0, 1.0, feel::HOVER_SURFACE_ALPHA),
                feel::HOVER_SURFACE_RADIUS,
            );
    }
    // In edit mode the row is the selection control (its circle is drawn only): it says whether it is chosen.
    let value = match l.picked {
        Some(on) => {
            let state = if on {
                swiftly_l10n::tr("Ausgewählt")
            } else {
                swiftly_l10n::tr("Nicht ausgewählt")
            };
            if l.sub.is_empty() {
                state.to_owned()
            } else {
                format!("{}, {state}", l.sub)
            }
        }
        None => l.sub.clone(),
    };
    let main = main.a11y(
        A11yNode::new("", Role::Button, l.title.clone())
            .with_value(value)
            .with_selected(l.picked == Some(true)),
    );
    let mut parts = vec![main];
    if l.group {
        parts.push(
            icons
                .node("caret-right", CHEVRON, true, color(color::TEXT_PRIMARY))
                .a11y_hidden(),
        );
    } else if let (Some(k), None) = (&l.ring_key, l.picked) {
        parts.push(widgets::ring(
            cx,
            icons,
            f,
            Some(l.state),
            l.ring_share,
            k,
            l.reveal,
        ));
    }
    let row = Node::hstack(Align::Center, Some(ROW_GAP), parts).padding(ins(8.0, 0.0, 8.0, 0.0));
    let mut row = browse::wide(row, Alignment::LEADING);
    if f.form == Form::Desktop && l.picked.is_none() {
        row = row.on_secondary(Action::from(format!("ctx:{}", l.key).as_str()));
    }
    row.listed(format!("list.{}", l.key).as_str())
}

/// The state a title's ring shows: the one the list already put the row under (`ItemRow.state`), so a finished video
/// whose subtitles are still on their way stays "loading" in its ring as well as in its section, instead of the ring
/// saying "on this PC" while the row still sits under "Lädt gerade". The stored item's own state is the fallback.
fn ring_state(rows: &[DownloadRow], d: &DownloadItem) -> RowState {
    rows.iter()
        .flat_map(|r| r.items.iter())
        .find(|i| i.id == d.id)
        .map_or_else(|| RowState::from(d.state), |i| i.state)
}

/// The line of a stored title, with the estimated progress.
fn item_line(p: &Parts, d: &DownloadItem, pick: Option<bool>) -> Line {
    let loaded = p
        .shown
        .iter()
        .find(|s| s.0 == d.id)
        .map_or(d.loaded, |s| s.1);
    let share = if d.bytes > 0 {
        Some((loaded as f32 / d.bytes as f32).clamp(0.0, 1.0))
    } else {
        d.share().map(|s| s as f32)
    };
    let state = ring_state(&p.list.rows, d);
    Line {
        key: format!("row:{}", d.id),
        ring_key: Some(format!("ring:{}", d.id)),
        title: d.title.clone(),
        sub: widgets::subline(d, loaded),
        state,
        watched: d.watched,
        share,
        ring_share: p
            .rings
            .iter()
            .find(|r| r.0 == d.id)
            .map_or(share.unwrap_or(0.0), |r| r.1),
        picked: pick,
        group: false,
        landscape: d.art == Art::Episode,
        picture: Some(d.id.clone()),
        account: d.account.clone(),
        reveal: p.settled,
    }
}

/// `GroupsTitle`: the size of a rail's title, 4 above and 8 below.
fn heading(cx: &Cx, s: &str) -> Node {
    browse::wide(
        text(
            cx,
            s,
            swiftly_design::TextStyle {
                tracking: touch::text::RAIL.tracking,
                ..st(20.0, 600)
            },
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(4.0, 0.0, 8.0, 0.0)),
        Alignment::LEADING,
    )
}

fn empty_state(cx: &Cx, ctx: &Ctx) -> Node {
    let icons = &ctx.icons;
    let disc = icons
        .node(
            "arrow-circle-down",
            touch::EMPTY_SYMBOL,
            true,
            color(color::TEXT_PRIMARY),
        )
        .frame(
            Some(touch::EMPTY_DISC),
            Some(touch::EMPTY_DISC),
            Alignment::CENTER,
        )
        .background(
            Node::rect(color(color::SURFACE_CONTROL), touch::EMPTY_DISC / 2.0),
            Alignment::CENTER,
        );
    browse::wide(
        Node::vstack(
            Align::Center,
            Some(8.0),
            vec![
                disc.padding(ins(0.0, 0.0, 16.0, 0.0)),
                text(
                    cx,
                    swiftly_l10n::tr("Noch nichts geladen"),
                    st(20.0, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Center,
                ),
                text(
                    cx,
                    swiftly_l10n::tr("Lad was runter, bevor der Zug ins Funkloch f\u{00E4}hrt."),
                    st(15.0, 400),
                    color::TEXT_SECONDARY,
                    Some(3),
                    swiftly_text::Align::Center,
                )
                .frame(Some(touch::EMPTY_TEXT_WIDTH), None, Alignment::CENTER),
            ],
        )
        .padding(ins(110.0, 0.0, 0.0, 0.0)),
        Alignment::CENTER,
    )
}

/// The Mac's empty state: `SwiftlyStatusPage(symbol: "arrow.down.circle", title:, text:)` without an action, the same page
/// the library family draws (`home::status_page_mac`: disc 64, symbol 28, title 20/600, text 15 within 300). It is
/// centred in the whole content area, not in the page body.
fn mac_empty_state(cx: &Cx, ctx: &Ctx) -> Node {
    let block = crate::home::status_page_mac(
        cx,
        &ctx.icons,
        "arrow-circle-down",
        swiftly_l10n::tr("Noch nichts geladen"),
        swiftly_l10n::tr("Lad was runter, bevor der Zug ins Funkloch f\u{00E4}hrt."),
        "",
        false,
        false,
        "retry",
    );
    crate::home::fill_frame(block, Alignment::CENTER)
}

fn body(cx: &Cx, env: &Env, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    if p.list.rows.is_empty() {
        return if has_orphans(p) {
            vec![orphan_rows(cx, ctx, f, p)]
        } else {
            vec![empty_state(cx, ctx)]
        };
    }
    let mut out = Vec::new();
    let s = &p.storage;
    let find = |id: &str| p.items.iter().find(|d| d.id == id);
    let pick = |ids: &[&str]| {
        p.edit
            .then(|| ids.iter().all(|i| p.selected.iter().any(|s| s == i)))
    };
    // "Ongoing" is everything that is not done; the done ones are grouped by series.
    let running: Vec<&DownloadItem> = p
        .list
        .rows
        .iter()
        .flat_map(|r| r.items.iter())
        .filter(|i| i.state != RowState::Done)
        .filter_map(|i| find(&i.id))
        .collect();
    if !running.is_empty() {
        out.push(
            heading(
                cx,
                if s.offline {
                    swiftly_l10n::tr("Wartet auf Netz")
                } else {
                    swiftly_l10n::tr("L\u{00E4}dt gerade")
                },
            )
            .listed("list.running"),
        );
        out.extend(
            running
                .iter()
                .map(|d| line(cx, ctx, f, env, &item_line(p, d, pick(&[d.id.as_str()])))),
        );
    }
    // Between what still loads and what is there (`DownloadOrphanBlock`).
    if has_orphans(p) {
        out.push(orphan_rows(cx, ctx, f, p).listed("list.orphans"));
    }
    let mut done_rows = Vec::new();
    for r in &p.list.rows {
        let done: Vec<&DownloadItem> = r
            .items
            .iter()
            .filter(|i| i.state == RowState::Done)
            .filter_map(|i| find(&i.id))
            .collect();
        if done.is_empty() {
            continue;
        }
        // `DownloadRules.grouped` decides (`MacDownloads.swift`): episodes of one series group, even a single finished one.
        let owned: Vec<DownloadItem> = done.iter().map(|d| (*d).clone()).collect();
        if matches!(
            DownloadRules::grouped(&owned).as_slice(),
            [swiftly_downloads::DownloadGroup::Series { .. }]
        ) {
            let ids: Vec<&str> = done.iter().map(|d| d.id.as_str()).collect();
            done_rows.push(line(
                cx,
                ctx,
                f,
                env,
                &Line {
                    key: format!("grp:{}", r.id),
                    ring_key: None,
                    title: r.title.clone(),
                    sub: widgets::group_subline(&done),
                    state: RowState::Done,
                    watched: false,
                    share: None,
                    ring_share: 0.0,
                    picked: pick(&ids),
                    group: true,
                    landscape: false,
                    picture: Some(r.id.strip_prefix("serie-").unwrap_or(&r.id).to_owned()),
                    account: done.first().map(|d| d.account.clone()).unwrap_or_default(),
                    reveal: false,
                },
            ));
        } else {
            for d in done {
                done_rows.push(line(
                    cx,
                    ctx,
                    f,
                    env,
                    &item_line(p, d, pick(&[d.id.as_str()])),
                ));
            }
        }
    }
    if !done_rows.is_empty() {
        // No heading above the finished titles: everything on the page is on this device.
        out.push(Node::fixed(
            0.0,
            if running.is_empty() { 4.0 } else { 26.0 },
        ));
        out.extend(done_rows);
    }
    out
}

/// "N Dateien l\u{00F6}schen? Das geht nicht r\u{00FC}ckg\u{00E4}ngig." for the files no entry claims.
fn unknown_question(orphans: &OrphansPart) -> String {
    swiftly_l10n::plural(
        "%lld Dateien l\u{00F6}schen? Das geht nicht r\u{00FC}ckg\u{00E4}ngig.",
        orphans.unknown.len() as i64,
        &[],
    )
}

/// Files in the downloads folder that no list entry claims (`DownloadsVm::orphans`, u2-1b).
fn has_orphans(p: &Parts) -> bool {
    !p.orphans.unknown.is_empty() || !p.orphans.offers.is_empty()
}

/// The rows for files in the downloads folder that no list entry claims (the Apple and Android rows, u2-1b):
/// "Fertige Downloads gefunden" offers them again, "Unbekannte Dateien entfernen" cleans up the rest. The button of the
/// second asks first ([`DownloadsScreen::ask_unknown`]); nothing is deleted before that question is answered.
fn orphan_rows(cx: &Cx, _ctx: &Ctx, f: &Fm, p: &Parts) -> Node {
    let pill = |key: &str, label: &str, tone: swiftly_design::Colour| {
        let n = text(
            cx,
            label,
            st(15.0, 600),
            tone,
            Some(1),
            swiftly_text::Align::Center,
        )
        .padding(ins(0.0, 16.0, 0.0, 16.0))
        .frame(None, Some(40.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 10.0),
            Alignment::CENTER,
        )
        .hover_surface(color(color::SURFACE_HOVER), 10.0);
        forms::tappable_kb(n, f, key, 10.0).a11y(A11yNode::new("", Role::Button, label))
    };
    let row = |title: &str, explain: &str, trail: Node| {
        let words = Node::vstack(
            Align::Start,
            Some(0.0),
            vec![
                text(
                    cx,
                    title,
                    st(15.0, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                text(
                    cx,
                    explain,
                    st(13.0, 400),
                    color::TEXT_SECONDARY,
                    Some(3),
                    swiftly_text::Align::Start,
                ),
            ],
        );
        browse::wide(
            Node::hstack(Align::Center, Some(12.0), vec![words, Node::rest(), trail]),
            Alignment::LEADING,
        )
    };
    let mut rows = Vec::new();
    if !p.orphans.offers.is_empty() {
        rows.push(row(
            swiftly_l10n::tr("Fertige Downloads gefunden"),
            swiftly_l10n::tr("Die Dateien sind noch da, nur die Liste kennt sie nicht mehr."),
            pill(
                "orphans.reclaim",
                swiftly_l10n::tr("Wieder aufnehmen"),
                color::TEXT_PRIMARY,
            ),
        ));
    }
    if !p.orphans.unknown.is_empty() {
        rows.push(row(
            swiftly_l10n::tr("Unbekannte Dateien entfernen"),
            swiftly_l10n::tr(
                "Diese Dateien liegen im Download-Ordner, aber in deiner Liste fehlt der Eintrag dazu.",
            ),
            pill(
                "orphans.ask",
                swiftly_l10n::tr("Entfernen"),
                color::TEXT_PRIMARY,
            ),
        ));
    }
    Node::vstack(Align::Start, Some(12.0), rows).padding(ins(12.0, 0.0, 12.0, 0.0))
}

/// `DownloadsEditToggle`: the pencil, in edit mode the cross in the accent; a glyph without a field.
fn edit_toggle(ctx: &Ctx, f: &Fm, p: &Parts) -> Node {
    let (symbol, tint, label) = if p.edit {
        ("x", crate::look_glow::accent(), swiftly_l10n::tr("Fertig"))
    } else {
        (
            "pencil-simple.fill",
            color::TEXT_PRIMARY,
            swiftly_l10n::tr("Bearbeiten"),
        )
    };
    // The slot of 44 ends at the page's margin (`headerSlot`), so the glyph stands over the rings of the rows.
    let glyph = ctx
        .icons
        .node(symbol, EDIT_GLYPH, p.edit, color(tint))
        .frame(Some(EDIT_HIT), Some(EDIT_HIT), Alignment::CENTER);
    forms::tappable(glyph, f, "edit", EDIT_HIT / 2.0)
        .a11y(A11yNode::new("", Role::Button, label).with_selected(p.edit))
        .hover_grow()
}

/// The glyph of the pencil (`Theme.actionSymbol`) and its hit area.
const EDIT_GLYPH: f32 = 22.0;
const EDIT_HIT: f32 = 44.0;

/// The height of the delete button (`Size.primaryHeight`), its corner and the ground under it.
const DELETE_H: f32 = 52.0;
const DELETE_RADIUS: f32 = 16.0;
const DELETE_BOTTOM: f32 = 8.0;

/// The words of the delete button and of its question: "3 entfernen \u{00B7} 7,42 GB" (`DeleteBar.title`).
fn delete_title(items: &[DownloadItem], selected: &[String]) -> String {
    let bytes: i64 = items
        .iter()
        .filter(|d| selected.contains(&d.id))
        .map(|d| d.bytes)
        .sum();
    format!(
        "{} \u{00B7} {}",
        // l10n:keep (plural reads the key)
        swiftly_l10n::plural("%lld entfernen", selected.len() as i64, &[]),
        DownloadRules::size(bytes, widgets::sep())
    )
}

/// The question before downloads are deleted (`SwiftlySheet(title: deleteTitle)`), for the box at the click: its row, which
/// reports `go`, and its title. The series page asks the same one for a single episode.
pub(crate) fn delete_question(
    items: &[DownloadItem],
    ids: &[String],
    go: &str,
) -> (Vec<MenuEntry>, String) {
    let remove = MenuItem::new(go, swiftly_l10n::tr("Entfernen"))
        .icon("trash")
        .destructive();
    (vec![MenuEntry::Item(remove)], delete_title(items, ids))
}

/// `DeleteBar`: the button at the foot of the page in edit mode, grey while nothing is chosen.
fn delete_bar(cx: &Cx, f: &Fm, p: &Parts, edge: f32) -> Node {
    let active = !p.selected.is_empty();
    let label = delete_title(&p.items, &p.selected);
    // `.primary`: pure white under the dark word, the control grey while nothing is chosen.
    let (ground, word) = if active {
        (
            forms::white_ground(DELETE_RADIUS),
            crate::look_glow::on_accent(),
        )
    } else {
        (
            Node::rect(color(color::SURFACE_CONTROL), DELETE_RADIUS),
            color::TEXT_TERTIARY,
        )
    };
    let style = swiftly_design::TextStyle {
        tracking: 0.15,
        ..st(17.0, 600)
    };
    let face = browse::wide(
        text(
            cx,
            &label,
            style,
            word,
            Some(1),
            swiftly_text::Align::Center,
        ),
        Alignment::CENTER,
    )
    .frame(None, Some(DELETE_H), Alignment::CENTER)
    .background(ground, Alignment::CENTER);
    let button = if active {
        forms::tappable_kb(face, f, "delete", DELETE_RADIUS).hoverable()
    } else {
        face.key("delete").disabled(true)
    };
    browse::wide(
        button
            .a11y(A11yNode::new("", Role::Button, label).disabled(!active))
            .padding(ins(0.0, edge, DELETE_BOTTOM, edge)),
        Alignment::CENTER,
    )
    .background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

/// `cacheBar`: how much of the room these downloads take, 6 high; the loaded part in the accent, the rest raised.
fn storage_bar(items: &[DownloadItem], free: i64, w: f32) -> Node {
    let share = storage_share(items, free);
    let own = Node::rect(color(crate::look_glow::accent()), 0.0).frame(
        Some(w * share),
        Some(6.0),
        Alignment::LEADING,
    );
    own.frame(Some(w), Some(6.0), Alignment::LEADING)
        .background(
            Node::rect(color(color::SURFACE_RAISED), 0.0),
            Alignment::CENTER,
        )
        .clipped_rounded(3.0)
        .a11y_hidden()
}

/// The loaded part of what the downloads and the free space make together, 0 to 1.
fn storage_share(items: &[DownloadItem], free: i64) -> f32 {
    let own = DownloadRules::allocation(items).1.max(0) as f64;
    (own / (own + free.max(0) as f64).max(1.0)) as f32
}

fn view(p: &Parts, env: &Env, cx: &Cx, ctx: &Rc<Ctx>) -> Node {
    let f = forms::fm(env);
    let overlay = match &p.sheet {
        Some(s) => {
            let sheet = crate::load_sheets::sheet_node(cx, &ctx.icons, env, &s.data);
            // The list of the qualities or sound tracks is a box of its own over the sheet.
            let list = p
                .menu
                .boxed()
                .map(|m| crate::load_panel::pick_box(cx, env, &m, s.data.spot()));
            Some(crate::desk::over(sheet, list, Alignment::TOP_LEADING))
        }
        None => match p.menu.boxed() {
            // The question over the delete button is a sheet of the page (`SwiftlySheet`), its action has a symbol.
            Some(m) if matches!(m.entries, [MenuEntry::Item(i)] if i.icon.is_some()) => {
                Some(crate::load_panel::menu_sheet(cx, env, &m))
            }
            // The question before unknown files are deleted.
            Some(m) => Some(crate::load_panel::ask_box(cx, env, &m)),
            None => p.menu.overlay(cx, env),
        },
    };
    if p.sheet_only {
        // The add sheet over another page: nothing of the Downloads page itself is drawn.
        let none = || Node::fixed(0.0, 0.0);
        return crate::home::fill_frame(none(), Alignment::TOP_LEADING)
            .overlay(overlay.unwrap_or_else(none), Alignment::TOP_LEADING);
    }
    ctx.begin_build(cx, p.covers);
    let any = !p.list.rows.is_empty();
    if f.form != Form::Desktop {
        // Touch and tv keep the shared page with the back header.
        let mut b = body(cx, env, &f, p, ctx);
        b.push(Node::fixed(0.0, if p.edit { 84.0 } else { 8.0 }));
        let page = forms::page(
            cx,
            &ctx.icons,
            env,
            &f,
            swiftly_l10n::tr("Downloads"),
            any.then(|| edit_toggle(ctx, &f, p)),
            b,
            overlay,
        );
        return if p.edit {
            page.overlay(delete_bar(cx, &f, p, f.edge), Alignment::BOTTOM)
        } else {
            page
        };
    }
    // `TabPage`: the title row every root page has, the pencil at its far edge as soon as there are downloads (it lies over
    // the row, so the title stands still), then the storage bar 12 under the row and the list 12 under that.
    let m = browse::metrics(env);
    let edge = m.edge;
    if p.embedded {
        return column_view(p, env, cx, ctx, &f, forms::PLACE_MARGIN, overlay);
    }
    let mut head = browse::wide(
        browse::title_word(cx, swiftly_l10n::tr("Downloads")),
        Alignment::LEADING,
    );
    if any {
        head = head.overlay(edit_toggle(ctx, &f, p), Alignment::TRAILING);
    }
    let mut rows = vec![head.padding(ins(m.root_top(), 0.0, 0.0, 0.0))];
    if any {
        rows.push(
            storage_bar(&p.items, p.free, env.size.w - 2.0 * edge)
                .padding(ins(BAR_TOP, 0.0, 0.0, 0.0)),
        );
    }
    rows.push(Node::fixed(0.0, HEAD_BOTTOM));
    let head = Node::vstack(Align::Start, Some(0.0), rows);
    if any {
        widgets::mac_page(
            env,
            edge,
            head,
            over_the_bar(p, body(cx, env, &f, p, ctx)),
            foot(cx, &f, env, p, edge, overlay),
        )
    } else {
        // The empty state sits in the page over what the folder still holds; a sheet or menu comes over it.
        let found = if has_orphans(p) {
            vec![orphan_rows(cx, ctx, &f, p)]
        } else {
            Vec::new()
        };
        let page = widgets::mac_page(env, edge, head, found, None)
            .overlay(mac_empty_state(cx, ctx), Alignment::CENTER);
        crate::desk::over(page, overlay, Alignment::TOP_LEADING)
    }
}

/// The list in the settings window (`DownloadsView(subpage: true)`): the window has its title, "Bearbeiten" and the way back.
/// It has no storage bar (the area's page has it) and no ground: the window lies under it.
fn column_view(
    p: &Parts,
    env: &Env,
    cx: &Cx,
    ctx: &Rc<Ctx>,
    f: &Fm,
    edge: f32,
    overlay: Option<Node>,
) -> Node {
    let clear = swiftly_render::Color::new(0.0, 0.0, 0.0, 0.0);
    let head = Node::fixed(0.0, swiftly_ui::window_rows::metric::PAGE_TOP);
    if !p.list.rows.is_empty() {
        let rows = over_the_bar(p, body(cx, env, f, p, ctx));
        let foot = foot(cx, f, env, p, edge, overlay);
        return widgets::mac_page_on(clear, env, edge, head, rows, foot);
    }
    let found = if has_orphans(p) {
        vec![orphan_rows(cx, ctx, f, p)]
    } else {
        Vec::new()
    };
    let page = widgets::mac_page_on(clear, env, edge, head, found, None)
        .overlay(mac_empty_state(cx, ctx), Alignment::CENTER);
    crate::desk::over(page, overlay, Alignment::TOP_LEADING)
}

/// From the title's line to the storage bar and from the header to the list. The line is 40 high in a row of 44, so 12
/// under the row are 14 under the line, as at the library's chips.
const BAR_TOP: f32 = 14.0;
const HEAD_BOTTOM: f32 = 12.0;

/// The rows with the room the delete button takes at the foot, so the last one can be scrolled clear of it.
fn over_the_bar(p: &Parts, mut rows: Vec<Node>) -> Vec<Node> {
    if p.edit {
        rows.push(Node::fixed(0.0, 2.0 * (DELETE_H + DELETE_BOTTOM)));
    }
    rows
}

/// What lies over the page: in edit mode the delete button at its foot, and over that a sheet or menu.
fn foot(cx: &Cx, f: &Fm, env: &Env, p: &Parts, edge: f32, overlay: Option<Node>) -> Option<Node> {
    if !p.edit {
        return overlay;
    }
    let bar =
        Node::fixed(env.size.w, env.size.h).overlay(delete_bar(cx, f, p, edge), Alignment::BOTTOM);
    Some(crate::desk::over(bar, overlay, Alignment::TOP_LEADING))
}

/// The Downloads page: a UI over a `DownloadsVm`.
pub struct DownloadsScreen {
    ui: Ui<Parts>,
    vm: DownloadsVm<Dyn>,
    edit: bool,
    selected: Vec<String>,
    menu: MenuController,
    titles: Vec<Tile>,
    closed: bool,
    items: Arc<Vec<DownloadItem>>,
    seen: u64,
    estimators: HashMap<String, ProgressEstimator>,
    reported: HashMap<String, i64>,
    shown: Vec<(String, i64)>,
    rings: HashMap<String, Animated>,
    last_tick: f64,
    counting: bool,
    sheet: Option<Sheet>,
    /// The language of the device for the sheets' preselected sound (the real app only: a scripted page names none).
    device_language: Option<String>,
    /// The settings file (the real app only): the sheets read `tonSprache` from it when they open.
    settings: Option<Arc<swiftly_settings::JsonFileStore>>,
    sheet_rev: u64,
    sheet_dirty: bool,
    settled: bool,
    sheet_only: bool,
    /// How many pages the section behind had open when this page came up: what is over that was opened from here.
    opened_at: usize,
    embedded: bool,
    /// Where the pointer was last, in the page's points.
    pointer: (f32, f32),
    /// What "Download entfernen" of a row's menu would remove, once the question is answered.
    removing: Vec<String>,
    /// "Wieder aufnehmen" was pressed: the host fetches the server items of the offers ([`Self::take_reclaim`]).
    reclaim_wanted: bool,
    /// "Erneut versuchen" of the season sheet was pressed: the host reads the seasons again ([`Self::take_season_retry`]).
    season_retry: bool,
    /// The pictures are the covers on disk (not the demo's art): the page follows the covers that arrive.
    real_covers: bool,
    /// The count of saved covers the page was drawn with last.
    covers_drawn: u64,
}

impl DownloadsScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// The page for `env` over a scripted download list.
    pub fn new(env: Env, cx: Cx, scenario: Scenario) -> DownloadsScreen {
        let quiet = Arc::new(Quiet::default());
        let machine = DownloadManagerState::new(
            1,
            true,
            false,
            Box::new(swiftly_vm::TrackNames::new(
                swiftly_l10n::current_locale().language(),
            )),
        );
        let vm = DownloadsVm::new(
            Arc::new(Dyn(Arc::clone(&quiet) as Arc<dyn DownloadTransport>)),
            quiet as Arc<dyn DownloadServices>,
            swiftly_l10n::current_locale(),
            machine,
            true,
        );
        for intent in [
            Intent::SignIn {
                account: Some("u1".into()),
                stored: items(scenario),
                client: true,
            },
            Intent::NetworkChanged {
                wlan: true,
                none: false,
            },
            Intent::RunningTransfers(Vec::new()),
            Intent::SpaceChanged(100_000_000_000),
        ] {
            let _ = vm.send(DownloadsIntent::Engine(Box::new(intent)));
        }
        Self::build(env, cx, vm, None)
    }

    /// The page over a view model that is already running (the real app's file downloads).
    pub fn over(env: Env, cx: Cx, vm: DownloadsVm<Dyn>) -> DownloadsScreen {
        Self::build(env, cx, vm, Some(crate::live_downloads::downloads_dir()))
    }

    /// The page over `vm`; `folder`: the pictures are the covers saved in it (the real app), not generated demo art.
    fn build(
        env: Env,
        cx: Cx,
        vm: DownloadsVm<Dyn>,
        folder: Option<std::path::PathBuf>,
    ) -> DownloadsScreen {
        let covers = folder.is_some();
        let items = Arc::new(vm.entries());
        let parts = Parts {
            list: vm.list(),
            storage: vm.storage(),
            items: Arc::clone(&items),
            shown: Vec::new(),
            rings: Vec::new(),
            edit: false,
            selected: Vec::new(),
            menu: MenuController::new(),
            sheet: None,
            settled: false,
            sheet_only: false,
            embedded: false,
            orphans: vm.orphans(),
            covers: 0,
            free: vm.free(),
        };
        let ctx = Rc::new(Ctx {
            icons: Icons::new(&cx, env.scale),
            posters: if covers {
                Vec::new()
            } else {
                crate::art::posters(&cx)
            },
            covers: folder,
            seen: RefCell::default(),
            seen_at: Cell::new(0),
        });
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &ctx),
            parts,
            env,
            cx,
        );
        let seen = vm.version();
        let mut s = DownloadsScreen {
            ui,
            vm,
            edit: false,
            selected: Vec::new(),
            menu: MenuController::new(),
            titles: Vec::new(),
            closed: false,
            items,
            seen,
            estimators: HashMap::new(),
            reported: HashMap::new(),
            shown: Vec::new(),
            rings: HashMap::new(),
            last_tick: f64::NEG_INFINITY,
            counting: false,
            sheet: None,
            device_language: covers
                .then(crate::device_language::device_language)
                .flatten(),
            settings: None,
            sheet_rev: 0,
            sheet_dirty: false,
            settled: false,
            sheet_only: false,
            opened_at: 0,
            embedded: false,
            pointer: (-1.0, -1.0),
            removing: Vec::new(),
            reclaim_wanted: false,
            season_retry: false,
            real_covers: covers,
            covers_drawn: 0,
        };
        s.clock(0.0);
        s.sync();
        s
    }

    /// The page with the settings file, so the download sheets start the sound on the audio language of the settings
    /// (`tonSprache`) before the language of the device, as the player does.
    #[must_use]
    pub fn with_settings(mut self, settings: Arc<swiftly_settings::JsonFileStore>) -> Self {
        self.settings = Some(settings);
        self
    }

    /// The audio language of the settings (`tonSprache`), empty for none or without a settings file.
    fn audio_language(&self) -> String {
        self.settings
            .as_deref()
            .map(|store| crate::live_play::text(store, "tonSprache"))
            .unwrap_or_default()
    }

    /// Makes the page the right column of the profile. The host gives it the column's size (`set_env`) and shifts what it
    /// draws.
    #[must_use]
    pub fn embedded(mut self) -> Self {
        self.embedded = true;
        self.sync();
        self
    }

    /// Whether the titles can be chosen now; `None` while there is none. The window's head has the button.
    pub(crate) fn choosing(&self) -> Option<bool> {
        (!self.vm.list().rows.is_empty()).then_some(self.edit)
    }

    /// "Bearbeiten" or "Fertig" in the window's head was pressed.
    pub(crate) fn toggle_edit(&mut self) {
        self.tapped(&Action::from("edit"));
    }

    /// Closes what lies over the list (a menu, a sheet) or ends the editing. False when there is nothing to close.
    pub(crate) fn close_front(&mut self) -> bool {
        self.go_back()
    }

    /// A wheel notch over the list.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        let moved = self.ui.wheel_scroll(x, y, dx, dy, now);
        self.drain();
        moved
    }

    /// The view model.
    pub fn vm(&self) -> &DownloadsVm<Dyn> {
        &self.vm
    }
    /// Whether edit mode is on.
    pub fn editing(&self) -> bool {
        self.edit
    }
    /// Switches edit mode (tests).
    #[doc(hidden)]
    pub fn set_editing(&mut self, on: bool) {
        self.edit = on;
        self.selected.clear();
    }
    /// Whether the question over the delete button or a list of the add sheet is open.
    pub fn sheet_open(&self) -> bool {
        self.menu.is_open()
    }
    /// Takes the finished titles and the series that were tapped in the list (the host opens their pages).
    pub fn take_titles(&mut self) -> Vec<Tile> {
        std::mem::take(&mut self.titles)
    }
    /// The ids of the finished files the list lost, once after "Wieder aufnehmen": the host reads their server items and
    /// hands them to [`Self::reclaim`].
    pub fn take_reclaim(&mut self) -> Option<Vec<String>> {
        if !std::mem::take(&mut self.reclaim_wanted) {
            return None;
        }
        let ids: Vec<String> = self
            .vm
            .orphans()
            .offers
            .iter()
            .map(|o| o.id.clone())
            .collect();
        (!ids.is_empty()).then_some(ids)
    }

    /// The server items of the offered files: they come back as finished downloads (the core ignores other ids).
    pub fn reclaim(&mut self, items: Vec<DownloadItem>) {
        let _ = self
            .vm
            .send(DownloadsIntent::Engine(Box::new(Intent::Reclaim(items))));
    }

    /// Presses a control by its key (`edit`, `delete`, `row:<id>`, `ring:<id>`, `grp:<id>`), for tests.
    pub fn press(&mut self, key: &str) {
        self.tapped(&Action::from(key));
    }
    /// No text input here.
    pub fn wants_text(&self) -> bool {
        false
    }
    /// The pointer moved over the window (hover, tooltips).
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.pointer = (x, y);
        self.ui.pointer_move(x, y, now);
        self.drain();
    }
    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
        self.drain();
    }
    /// A right click: the menu of the row under it.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let used = self.ui.secondary_click(x, y, now);
        self.drain();
        used
    }

    /// The menu key and Shift+F10: the menu of the row that has the keyboard focus, its entry highlighted. False when nothing
    /// opened.
    pub fn open_menu_at_focus(&mut self, now: f64) -> bool {
        if self.menu.is_open() || self.sheet.is_some() || !self.ui.secondary_at_focus(now) {
            return false;
        }
        self.drain();
        if !self.menu.is_open() {
            return false;
        }
        let _ = self.menu.key(popover::MenuKey::Down, now);
        true
    }

    /// The menu of a row (a single title, or a series with its finished episodes `ids`) at the pointer.
    fn open_row_menu(&mut self, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        self.removing = ids;
        let item = MenuItem::new("ctx.remove", swiftly_l10n::tr("Download entfernen"))
            .icon("trash")
            .destructive();
        self.menu.open(
            vec![MenuEntry::Item(item)],
            popover::Anchor::Pointer(Point::new(self.pointer.0, self.pointer.1)),
            feel::DROPDOWN_WIDTH,
            false,
        );
    }

    /// The question over the delete button: the same words and "Entfernen".
    fn ask_delete(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let (row, title) = delete_question(&self.items, &self.selected, "delete.go");
        let at = self.spot_on("delete");
        self.menu.open_boxed(row, title, at);
    }

    /// Where the box of a button hangs: at the click on it, else (the keyboard) in its middle.
    fn spot_on(&self, key: &str) -> Point {
        let Some([x, y, w, h]) = self.ui.frame_of(key) else {
            return Point::new(260.0, 240.0);
        };
        let (px, py) = self.pointer;
        if (x..=x + w).contains(&px) && (y..=y + h).contains(&py) {
            Point::new(px, py)
        } else {
            Point::new(x + w / 2.0, y + h / 2.0)
        }
    }

    /// The question before the unknown files are deleted (`DownloadOrphanBlock`): a box at the button that asked, with
    /// "L\u{00F6}schen" alone. Esc or a click beside it deletes nothing.
    fn ask_unknown(&mut self) {
        let orphans = self.vm.orphans();
        if orphans.unknown.is_empty() {
            return;
        }
        let at = self.spot_on("orphans.ask");
        self.open_unknown_question(&orphans, at);
    }

    fn open_unknown_question(&mut self, orphans: &OrphansPart, at: Point) {
        let delete = MenuItem::new("orphans.delete", swiftly_l10n::tr("L\u{00F6}schen"));
        self.menu.open_boxed(
            vec![MenuEntry::Item(delete.destructive())],
            unknown_question(orphans),
            at,
        );
    }

    fn sync(&mut self) {
        let v = self.vm.version();
        let changed = v != self.seen;
        if changed {
            self.seen = v;
            self.items = Arc::new(self.vm.entries());
        }
        if (changed || self.sheet_dirty) && self.sheet.is_some() {
            let no_wlan = !self.vm.may_load();
            match self.sheet.as_mut() {
                Some(Sheet::Add(a)) => a.refresh(&self.vm, no_wlan),
                Some(Sheet::Season(s)) => s.refresh(&self.vm),
                None => {}
            }
            self.sheet_rev += 1;
            self.sheet_dirty = false;
        }
        let orphans = self.vm.orphans();
        // The open question names what would be deleted now: it goes with the last file and follows a new count.
        if self.sheet.is_none()
            && let Some(asked) = self.menu.boxed()
            && matches!(asked.entries, [MenuEntry::Item(i)] if i.action == Action::from("orphans.delete"))
            && (orphans.unknown.is_empty() || asked.title != unknown_question(&orphans))
        {
            let at = asked.at;
            if orphans.unknown.is_empty() {
                self.menu.close();
            } else {
                self.open_unknown_question(&orphans, at);
            }
        }
        let list = self.vm.list();
        self.selected
            .retain(|s| self.items.iter().any(|i| &i.id == s));
        let covers = self.covers_now();
        self.covers_drawn = covers;
        self.ui.set_parts(Parts {
            list,
            storage: self.vm.storage(),
            items: Arc::clone(&self.items),
            shown: self.shown.clone(),
            rings: self
                .shown
                .iter()
                .filter_map(|(id, _)| {
                    let ring = self.rings.get(id)?;
                    Some((id.clone(), widgets::ring_step(ring.value() as f32)))
                })
                .collect(),
            edit: self.edit,
            selected: self.selected.clone(),
            menu: self.menu.clone(),
            sheet: self.sheet.clone().map(|s| SheetPart {
                rev: self.sheet_rev,
                data: Arc::new(s),
            }),
            settled: self.settled,
            sheet_only: self.sheet_only,
            embedded: self.embedded,
            orphans,
            covers,
            free: self.vm.free(),
        });
    }

    /// Opens the add popover or the season sheet. This is the hook of the download buttons on Detail and Series: they
    /// build a [`LoadRequest`] and the host hands it to the Downloads page in front (the page opens first if it is not).
    pub fn request_load(&mut self, request: LoadRequest) {
        self.season_retry = false;
        self.menu.close();
        let audio_language = self.audio_language();
        self.sheet = Some(match request {
            LoadRequest::Add {
                title,
                items,
                images,
                quality_select,
                streams,
                anchor,
            } => Sheet::Add(Box::new(
                AddSheet::new(
                    title,
                    items,
                    images,
                    quality_select,
                    streams,
                    anchor,
                    self.device_language.clone(),
                )
                .with_audio_language(&audio_language),
            )),
            LoadRequest::Season {
                account,
                series,
                seasons,
                episodes,
                quality_select,
                anchor,
                pictures,
            } => Sheet::Season(Box::new(
                SeasonSheet::new(
                    account,
                    *series,
                    seasons,
                    episodes,
                    quality_select,
                    anchor,
                    pictures,
                )
                .with_device_language(self.device_language.clone())
                .with_audio_language(&audio_language),
            )),
        });
        self.sheet_dirty = true;
        self.sync();
    }

    /// Draws only the sheet (it floats over the page it was opened from, not over the Downloads page).
    pub fn set_sheet_only(&mut self, on: bool) {
        self.sheet_only = on;
        self.sheet_dirty = true;
    }

    pub(crate) fn set_opened_at(&mut self, pages: usize) {
        self.opened_at = pages;
    }

    pub(crate) fn opened_at(&self) -> usize {
        self.opened_at
    }

    /// Whether only the sheet draws (see [`DownloadsScreen::set_sheet_only`]).
    pub fn is_sheet_only(&self) -> bool {
        self.sheet_only
    }

    /// Whether the page is the root of the Downloads section (not the add sheet alone):
    /// the window's top row stands over it.
    pub fn is_root(&self) -> bool {
        !self.sheet_only
    }

    /// Whether the add popover or the season sheet is open.
    pub fn load_open(&self) -> bool {
        self.sheet.is_some()
    }

    /// The seasons of the open season sheet that still have to be read, in batches of three (empty when none is open).
    pub fn season_pending(&self) -> Vec<Vec<String>> {
        match &self.sheet {
            Some(Sheet::Season(s)) => s.sel.batches(),
            _ => Vec::new(),
        }
    }

    /// "Erneut versuchen" was pressed in the season sheet since last asked.
    pub fn take_season_retry(&mut self) -> bool {
        std::mem::take(&mut self.season_retry)
    }

    /// The seasons are read once more: the sheet is back to "wird gelesen …", whatever the read before left in it.
    pub fn season_restarted(&mut self) {
        if let Some(Sheet::Season(s)) = self.sheet.as_mut() {
            s.sel.begin_load();
            self.sheet_dirty = true;
        }
    }

    /// The answer for one season of the open season sheet (`None` = the request failed).
    pub fn season_loaded(&mut self, season: &str, episodes: Option<Vec<swiftly_model::Item>>) {
        if let Some(Sheet::Season(s)) = self.sheet.as_mut() {
            s.sel.record_season(season, episodes);
            self.sheet_dirty = true;
        }
    }

    /// All seasons have been tried: the sheet stops saying "wird gelesen …".
    pub fn season_finished(&mut self) {
        if let Some(Sheet::Season(s)) = self.sheet.as_mut() {
            s.sel.finish_load();
            self.sheet_dirty = true;
        }
    }

    /// The Delete key: removes the selected rows in edit mode. True when it did something.
    pub fn delete_key(&mut self) -> bool {
        if self.sheet.is_some() || !self.edit || self.selected.is_empty() {
            return false;
        }
        let ids = std::mem::take(&mut self.selected);
        self.remove(&ids);
        self.edit = false;
        true
    }

    /// The selected rows of edit mode (ids).
    pub fn selected(&self) -> &[String] {
        &self.selected
    }

    fn go_back(&mut self) -> bool {
        if self.menu.is_open() {
            self.menu.close();
            true
        } else if self.sheet.take().is_some() {
            true
        } else if self.edit {
            self.edit = false;
            self.selected.clear();
            true
        } else {
            false
        }
    }

    fn remove(&mut self, ids: &[String]) {
        let all: Vec<(String, RowState)> = self
            .vm
            .list()
            .rows
            .iter()
            .flat_map(|r| r.items.iter().map(|i| (i.id.clone(), i.state)))
            .collect();
        let done: Vec<String> = all
            .iter()
            .filter(|(i, s)| ids.contains(i) && *s == RowState::Done)
            .map(|(i, _)| i.clone())
            .collect();
        if !done.is_empty() {
            let _ = self.vm.send(DownloadsIntent::Delete(done));
        }
        for (i, s) in &all {
            if ids.contains(i) && *s != RowState::Done {
                let _ = self.vm.send(DownloadsIntent::Cancel(i.clone()));
            }
        }
    }

    /// Opens the list of a choice of the sheet; the page draws it as a box over the sheet. False when the sheet has none.
    fn open_sheet_menu(&mut self, key: &str) -> bool {
        let Some(entries) = self.sheet.as_ref().and_then(|s| s.menu(key)) else {
            return false;
        };
        let title = if key.ends_with("sound") {
            swiftly_l10n::tr("Ton")
        } else {
            swiftly_l10n::tr("Qualit\u{00E4}t")
        };
        self.menu.open_boxed(entries, title, Point::new(0.0, 0.0));
        true
    }

    fn tapped(&mut self, a: &Action) {
        let is = |s: &str| *a == Action::from(s);
        if *a == popover::DISMISS {
            self.menu.close();
            return;
        }
        if self.sheet.is_some() {
            if is("load.close") {
                self.sheet = None;
                return;
            }
            if let Some(t) = Sheet::TRIGGERS.into_iter().find(|t| is(t))
                && self.open_sheet_menu(t)
            {
                return;
            }
            let keys = self.sheet.as_ref().map(Sheet::keys).unwrap_or_default();
            if let Some(k) = keys.into_iter().find(|k| is(k)) {
                self.menu.close();
                if k == "load.cell"
                    && let Some(store) = self.settings.as_deref()
                {
                    // `model.onlyOverWLAN = false`: the answer holds from now on, like the switch in the settings.
                    let off = swiftly_settings::Value::Bool(false);
                    crate::store::set_logged(store, "nurUeberWLAN", off);
                }
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0.0, |d| d.as_secs_f64());
                // "Laden" of the selection: the download sheet of the chosen episodes takes its place (`LoadFlow`).
                if k == "sel.go"
                    && let Some(Sheet::Season(s)) = &self.sheet
                {
                    self.sheet = s.confirmation(now).map(|a| Sheet::Add(Box::new(a)));
                    self.sheet_dirty = true;
                    return;
                }
                if k == "load.cell"
                    && let Some(store) = self.settings.as_deref()
                {
                    crate::store::set_logged(
                        store,
                        "nurUeberWLAN",
                        swiftly_settings::Value::Bool(false),
                    );
                }
                if k == "sel.retry" {
                    self.season_retry = true;
                }
                let done = match self.sheet.as_mut() {
                    Some(Sheet::Add(s)) => s.act(&k, &self.vm),
                    Some(Sheet::Season(s)) => s.act(&k),
                    None => None,
                };
                if done == Some(true) {
                    self.sheet = None;
                } else {
                    self.sheet_dirty = true;
                }
            }
            return;
        }
        if is("orphans.reclaim") {
            self.reclaim_wanted = true;
        } else if is("orphans.ask") {
            self.ask_unknown();
        } else if is("orphans.delete") {
            // Only the row of the question reports it: the core deletes the files it listed as unknown.
            self.menu.close();
            let _ = self.vm.send(DownloadsIntent::Engine(Box::new(
                Intent::RemoveUnknownFiles,
            )));
        } else if is("edit") {
            self.menu.close();
            self.edit = !self.edit;
            self.selected.clear();
        } else if is("delete") {
            self.ask_delete();
        } else if is("delete.go") {
            self.menu.close();
            // The question of the pencil's choice, or of the row whose menu asked.
            let ids = if self.edit {
                self.edit = false;
                std::mem::take(&mut self.selected)
            } else {
                std::mem::take(&mut self.removing)
            };
            self.remove(&ids);
        } else if is("ctx.remove") {
            let (row, title) = delete_question(&self.items, &self.removing, "delete.go");
            let at = Point::new(self.pointer.0, self.pointer.1);
            self.menu.open_boxed(row, title, at);
        }
        let list = self.vm.list();
        for r in &list.rows {
            let group_ids: Vec<String> = r
                .items
                .iter()
                .filter(|i| i.state == RowState::Done)
                .map(|i| i.id.clone())
                .collect();
            if is(&format!("grp:{}", r.id)) {
                if self.edit {
                    self.toggle(&group_ids);
                } else {
                    self.titles.push(crate::live_offline::series_tile(r));
                }
            } else if is(&format!("ctx:grp:{}", r.id)) {
                self.open_row_menu(group_ids);
            }
            for i in &r.items {
                let id = &i.id;
                if is(&format!("row:{id}")) {
                    if self.edit {
                        self.toggle(std::slice::from_ref(id));
                    } else if i.state == RowState::Done {
                        // A single title leads to its title page (`openItem`).
                        self.titles.extend(
                            self.vm
                                .item(id)
                                .map(|d| crate::live_offline::title_tile(&d)),
                        );
                    }
                } else if is(&format!("ctx:row:{id}")) {
                    self.open_row_menu(vec![id.clone()]);
                } else if is(&format!("ring:{id}"))
                    && let Some(intent) = crate::live_downloads::ring_press(i.state, id)
                {
                    let _ = self.vm.send(intent);
                }
            }
        }
    }

    fn toggle(&mut self, ids: &[String]) {
        if ids.iter().all(|i| self.selected.contains(i)) {
            self.selected.retain(|s| !ids.contains(s));
        } else {
            for i in ids {
                if !self.selected.contains(i) {
                    self.selected.push(i.clone());
                }
            }
        }
    }

    /// The timeline of `DownloadRow` (`TimelineView(.animation(minimumInterval: 1.0 / 30))`): while bytes arrive the number
    /// and the bar read the estimate between two reports, and the ring glides after it; paused titles stand at the larger of
    /// estimate and report.
    fn clock(&mut self, now: f64) {
        for ring in self.rings.values_mut() {
            ring.advance(now);
        }
        let t = now / 1000.0;
        // Half a millisecond of tolerance, or every second frame of a 60 Hz screen comes a hair too early.
        if t - self.last_tick < 1.0 / 30.0 - 0.000_5 {
            return;
        }
        self.last_tick = t;
        let storage = self.vm.storage();
        let no_network = storage.offline || storage.waiting_for_wlan;
        // Without motion the arc is simply where it belongs.
        let travel = if self.ui.env().reduce_motion {
            Motion::Instant
        } else {
            feel::of(Id::Follow)
        };
        let mut shown = Vec::new();
        let mut counting = false;
        for d in self.vm.entries() {
            if !matches!(d.state, DownloadState::Loads | DownloadState::Halted) {
                self.estimators.remove(&d.id);
                self.reported.remove(&d.id);
                self.rings.remove(&d.id);
                continue;
            }
            let comes = d.state == DownloadState::Loads && !no_network;
            let e = self.estimators.entry(d.id.clone()).or_default();
            let before = self.reported.get(&d.id);
            if before != Some(&d.loaded) {
                if before.is_none() {
                    e.begin(d.loaded, d.bytes, t);
                } else {
                    e.report(d.loaded, d.bytes, t);
                }
                self.reported.insert(d.id.clone(), d.loaded);
            }
            if !comes {
                e.halt();
            }
            let v = if comes {
                e.value(t)
            } else {
                e.value(t).max(d.loaded)
            };
            counting |= comes;
            if d.bytes > 0 {
                let share = (v as f64 / d.bytes as f64).clamp(0.0, 1.0);
                let ring = self
                    .rings
                    .entry(d.id.clone())
                    .or_insert_with(|| Animated::new(share));
                ring.set_target(share, now, travel);
            }
            shown.push((d.id.clone(), v));
        }
        self.shown = shown;
        self.counting = counting;
    }

    /// Starts showing the page (no slide yet).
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
    /// Back: closes the menu, then edit mode, then the page.
    pub fn back(&mut self, _now: f64) -> bool {
        if !self.go_back() {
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
        self.pointer = (x, y);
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
    /// Arrow, Tab, Enter or Esc; Esc goes back.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if down && self.menu.is_open() {
            // The open menu owns the keys: arrows, Enter, Esc.
            if let Some(k) = crate::detail_screen::menu_key(key) {
                if let MenuOutcome::Activate(a) = self.menu.key(k, now) {
                    self.tapped(&a);
                }
                return swiftly_ui::Outcome::None;
            }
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
        self.clock(now);
        self.sync();
        let list = self.ui.frame(now);
        self.settled = true;
        self.drain();
        let wants = self.wants_frame();
        (list, wants)
    }
    /// Another frame is wanted (the loading rows count, a ring is on its way).
    pub fn wants_frame(&self) -> bool {
        // A closed page waits for no transfer and no cover: until it asks for no frame it stays in front, unseen, and takes
        // the clicks.
        self.ui.needs_frame()
            || !self.closed
                && (self.counting
                    || self.rings.values().any(Animated::is_active)
                    || self.real_covers
                        && (crate::live_downloads::covers_coming()
                            || self.covers_drawn != crate::live_downloads::covers_saved()))
    }

    /// The count of saved covers this page follows (the demo list has none).
    fn covers_now(&self) -> u64 {
        if self.real_covers {
            crate::live_downloads::covers_saved()
        } else {
            0
        }
    }
    /// The services the renderers read.
    pub fn cx(&self) -> &Cx {
        self.ui.cx()
    }
    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &swiftly_render::DrawList) -> swiftly_render::RgbaImage {
        self.ui.render(list, swiftly_render::Color::BLACK)
    }
    /// Focused key on tv.
    pub fn focused(&self) -> Option<swiftly_ui::FocusId> {
        self.ui.focused()
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            match ev {
                UiEvent::Tap(a) => self.tapped(&a),
                UiEvent::Secondary { action, x, y } => {
                    // What lies over the list takes the click: a menu closes, a sheet stays.
                    if self.menu.is_open() {
                        self.menu.close();
                    } else if self.sheet.is_none() {
                        self.pointer = (x, y);
                        self.tapped(&action);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod core_rule_tests {
    use super::*;

    /// F-596: a right click on a row offers "Download entfernen", and the pencil leads to removing as well.
    #[test]
    fn a_row_has_a_menu_and_the_pencil_removes_what_is_chosen() {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = DownloadsScreen::new(env, Cx::deterministic(), Scenario::Mixed);
        let _ = s.frame(0.0);
        for key in ["row:f1", "grp:serie-s1"] {
            let [x, y, w, h] = s.ui.frame_of(key).expect(key);
            assert!(s.secondary_click(x + w / 2.0, y + h / 2.0, 10.0), "{key}");
            assert!(s.sheet_open(), "{key}: its menu");
            let _ = s.frame(20.0);
            assert!(s.ui.frame_of("menu-panel").is_some(), "at the pointer");
            s.back(30.0);
            assert!(!s.sheet_open() && s.is_open(), "Esc closes only the menu");
            let _ = s.frame(35.0);
        }
        assert!(s.ui.frame_of("edit").is_some(), "the pencil is on the page");
        s.press("edit");
        assert!(s.editing());
        s.press("row:f1");
        let _ = s.frame(40.0);
        s.press("delete");
        assert!(s.sheet_open(), "the question of the Mac");
        let _ = s.frame(60.0);
        // The box of the page with its title and "Entfernen", not a list at the button.
        let card = s.ui.frame_of("load-card").expect("the box");
        assert_eq!(card[2], crate::load_panel::CLICK_W);
        assert!(s.ui.frame_of("delete.go").is_some());
        assert!(s.ui.frame_of("menu-panel").is_none());
        s.back(70.0);
        assert!(!s.sheet_open() && s.editing(), "Esc removes nothing");
        assert_eq!(s.selected(), ["f1".to_owned()]);
        s.press("delete");
        s.press("delete.go");
        assert!(!s.editing() && !s.sheet_open(), "removed, back to the list");
    }

    fn mixed() -> DownloadsScreen {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = DownloadsScreen::new(env, Cx::deterministic(), Scenario::Mixed);
        let _ = s.frame(0.0);
        s
    }

    fn stored(s: &DownloadsScreen) -> Vec<String> {
        let mut ids: Vec<String> = s.vm.entries().into_iter().map(|i| i.id).collect();
        ids.sort();
        ids
    }

    /// F-596: "Download entfernen" of a row asks with the page's own question and removes that row alone, a series with its
    /// finished episodes and a title that still loads too. The list and the storage bar follow at once.
    #[test]
    fn the_menu_of_a_row_removes_it_after_the_question() {
        for (key, title, left) in [
            (
                "row:f2",
                "1 entfernen \u{00B7} 1,8 GB",
                vec!["e1", "e2", "e3", "e4", "f1"],
            ),
            (
                "grp:serie-s1",
                "3 entfernen \u{00B7} 2,7 GB",
                vec!["e4", "f1", "f2"],
            ),
            (
                "row:f1",
                "1 entfernen \u{00B7} 2,4 GB",
                vec!["e1", "e2", "e3", "e4", "f2"],
            ),
        ] {
            let mut s = mixed();
            let all = stored(&s);
            let [x, y, w, h] = s.ui.frame_of(key).expect(key);
            let at = (x + w / 2.0, y + h / 2.0);
            // Asked and left with Esc: nothing goes.
            assert!(s.secondary_click(at.0, at.1, 10.0));
            s.press("ctx.remove");
            let _ = s.frame(20.0);
            let asked = s.menu.boxed().expect("the question");
            assert_eq!((asked.title, asked.entries.len()), (title, 1), "{key}");
            assert_eq!((asked.at.x, asked.at.y), at, "at the click");
            s.back(30.0);
            assert_eq!(stored(&s), all);
            let _ = s.frame(40.0);
            // Asked and answered: only this row goes.
            assert!(s.secondary_click(at.0, at.1, 50.0));
            s.press("ctx.remove");
            s.press("delete.go");
            let _ = s.frame(60.0);
            assert!(!s.sheet_open());
            assert_eq!(stored(&s), left, "{key}");
            assert_eq!(s.ui.frame_of(key), None, "{key} left the list");
            assert_eq!(s.items.len(), left.len(), "what the storage bar counts");
        }
    }

    /// F-596: the menu key opens the menu of the row with the keyboard focus. In edit mode a row is chosen, it has none.
    #[test]
    fn the_menu_key_opens_the_menu_of_the_focused_row() {
        use swiftly_ui::{Dir, NavKey};
        let mut s = mixed();
        assert!(!s.open_menu_at_focus(5.0), "no focus is shown yet");
        s.nav_key(NavKey::Arrow(Dir::Down), true, 10.0);
        s.nav_key(NavKey::Arrow(Dir::Down), false, 12.0);
        assert!(
            s.ui.set_focus(swiftly_ui::components::focus_id("row:f2"), 14.0),
            "the row takes the focus"
        );
        let _ = s.frame(20.0);
        assert!(s.open_menu_at_focus(30.0));
        assert_eq!(s.removing, ["f2".to_owned()]);
        s.nav_key(NavKey::Enter, true, 40.0);
        assert!(s.menu.boxed().is_some(), "Return on the row asks");
        s.back(50.0);
        s.press("edit");
        let _ = s.frame(60.0);
        let [x, y, w, h] = s.ui.frame_of("row:f2").expect("its row");
        assert!(!s.secondary_click(x + w / 2.0, y + h / 2.0, 70.0));
        assert!(!s.sheet_open());
    }

    #[test]
    fn the_group_rule_is_the_cores_and_a_group_opens_its_series() {
        let e = episode(2, DownloadState::Done, 900_000_000);
        // A series with one finished episode is still a series group on the Mac (`DownloadRules.grouped`).
        assert!(matches!(
            DownloadRules::grouped(std::slice::from_ref(&e)).as_slice(),
            [swiftly_downloads::DownloadGroup::Series { .. }]
        ));
        // `DownloadsView.rowFor`: the row of a series hands on the id and the name of the series, never the group's own id.
        let mut now = 0.0;
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = DownloadsScreen::new(env, Cx::deterministic(), Scenario::Mixed);
        let _ = s.frame(now);
        s.press("grp:serie-s1");
        now += 20.0;
        let _ = s.frame(now);
        let taken = s.take_titles();
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].id, "s1");
        assert_eq!(taken[0].title, "Die Nachbarn");
        assert_eq!(taken[0].facts.kind.as_deref(), Some("Series"));
        assert!(s.take_titles().is_empty(), "it is handed on once");
    }
}

#[cfg(test)]
mod cover_tests {
    use super::*;
    use swiftly_render::Atlas;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().expect("header");
        wr.write_image_data(&vec![200u8; (w * h * 4) as usize])
            .expect("data");
        drop(wr);
        out
    }

    /// Over real downloads the row picture is the cover the engine saved (`DownloadItem::image_name`), a title without a
    /// file gets none (ground + symbol), and the generated demo posters are only for the demo list.
    #[test]
    fn the_row_picture_is_the_saved_cover_never_a_generated_poster() {
        let dir = std::env::temp_dir().join(format!("swiftly-covers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join(DownloadItem::image_name("u1", "f1")), png(8, 12)).expect("cover");
        let cx = Cx::deterministic();
        let live = Ctx {
            icons: Icons::new(&cx, 1.0),
            posters: Vec::new(),
            covers: Some(dir.clone()),
            seen: RefCell::default(),
            seen_at: Cell::new(0),
        };
        assert!(
            live.picture(&cx, "u1", "f1", (64, 96)).is_some(),
            "the saved cover is read"
        );
        assert!(
            live.picture(&cx, "u1", "f2", (64, 96)).is_none(),
            "no file: no generated art"
        );
        assert!(
            live.picture(&cx, "u2", "f1", (64, 96)).is_none(),
            "another account's cover is not shared"
        );
        let demo = Ctx {
            icons: Icons::new(&cx, 1.0),
            posters: crate::art::posters(&cx),
            covers: None,
            seen: RefCell::default(),
            seen_at: Cell::new(0),
        };
        assert!(demo.picture(&cx, "u1", "f2", (64, 96)).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An opaque magenta poster: a colour nothing else on the page has.
    fn poster() -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 320, 480);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().expect("header");
        wr.write_image_data(&[255_u8, 0, 255, 255].repeat(320 * 480))
            .expect("data");
        drop(wr);
        out
    }

    /// The page over the downloads of the sample list, with the covers of `dir`; nothing loads, so nothing but a cover
    /// draws the page again.
    fn page(cx: &Cx, dir: &std::path::Path) -> DownloadsScreen {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut list = DownloadsScreen::new(env, Cx::deterministic(), Scenario::Mixed);
        list.press("ring:f1");
        DownloadsScreen::build(env, cx.clone(), list.vm().clone(), Some(dir.to_path_buf()))
    }

    /// The names of every cover the page can ask for.
    fn names(s: &DownloadsScreen) -> Vec<String> {
        s.items
            .iter()
            .flat_map(|d| {
                std::iter::once(&d.id)
                    .chain(d.series_identifier.as_ref())
                    .map(|id| DownloadItem::image_name(&d.account, id))
            })
            .collect()
    }

    /// Draws the page for a second and says how many pixels are the poster's.
    fn drawn(s: &mut DownloadsScreen, now: &mut f64) -> usize {
        let mut list = s.frame(*now).0;
        for _ in 0..60 {
            *now += 1000.0 / 60.0;
            list = s.frame(*now).0;
        }
        s.render_software(&list)
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 200 && p[1] < 60 && p[2] > 200)
            .count()
    }

    /// Full width, like every other page: the pencil's slot of 44 ends at the page's own right margin, in a wide window too,
    /// and the glyph stands over the rings of the rows (measured in the app on the Mac, 22.12.). The column used to stop at
    /// 900 and the pencil hung in the middle of the page.
    #[test]
    fn the_pencil_stands_at_the_far_edge_of_a_wide_page() {
        for w in [1087.0, 1280.0, 1920.0] {
            let env = Env::new(
                swiftly_layout::Size::new(w, 800.0),
                1.0,
                swiftly_ui::Idiom::Desktop,
            );
            let mut s = DownloadsScreen::new(env, Cx::deterministic(), Scenario::Mixed);
            let _ = s.frame(0.0);
            let [x, _, hit, _] = s.ui.frame_of("edit").expect("the pencil");
            assert!((hit - EDIT_HIT).abs() < 0.1, "{w}: the slot is {hit} wide");
            let end = x + hit;
            let edge = browse::metrics(&env).edge;
            assert!(
                (end - (w - edge)).abs() < 1.0,
                "{w}: the pencil ends at {end}, the margin is {edge}"
            );
        }
    }

    /// A film whose cover comes after the page was drawn shows it without a new visit: the file alone changed nothing the
    /// page draws from, so the symbol stood until something else moved (Linux package of 22.12.).
    #[test]
    fn a_cover_that_arrives_later_is_drawn_at_once() {
        let dir = crate::testdir::TestDir::new("swiftly-cover-later");
        let cx = Cx::deterministic();
        let mut s = page(&cx, &dir);
        let mut now = 0.0;
        assert_eq!(drawn(&mut s, &mut now), 0, "no cover yet");
        assert!(!s.counting, "a loading row would draw the page anyway");
        for name in names(&s) {
            crate::live_downloads::save_cover(&dir, &name, &poster());
        }
        assert!(s.wants_frame(), "the page asks for a frame by itself");
        assert!(drawn(&mut s, &mut now) > 1000, "the symbol stays");
    }

    /// Back from Downloads while a transfer counts and a cover is on its way: the page that left waits for neither.
    #[test]
    fn a_closed_page_waits_for_no_transfer_and_no_cover() {
        let dir = crate::testdir::TestDir::new("swiftly-cover-closed");
        let cx = Cx::deterministic();
        let mut s = page(&cx, &dir);
        let mut now = 0.0;
        let _ = drawn(&mut s, &mut now);
        for name in names(&s) {
            crate::live_downloads::save_cover(&dir, &name, &poster());
        }
        s.counting = true;
        assert!(s.wants_frame());
        s.closed = true;
        assert_eq!(s.wants_frame(), s.ui.needs_frame());
    }

    /// An episode without a still of its own has the portrait poster: its row cuts it to its shape
    /// and never squeezes it, as the Mac's `.fill` (the poster lay flat in the row, Linux package of 22.12.).
    #[test]
    fn a_poster_in_a_landscape_space_is_cut_and_not_squeezed() {
        let dir = crate::testdir::TestDir::new("swiftly-cover-shape");
        // 320 x 480: a magenta square of 160 in the middle of black.
        let (w, h) = (320_u32, 480_u32);
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let inside = (80..240).contains(&x) && (160..320).contains(&y);
                px.extend(if inside {
                    [255_u8, 0, 255, 255]
                } else {
                    [0, 0, 0, 255]
                });
            }
        }
        let mut file = Vec::new();
        let mut e = png::Encoder::new(&mut file, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().expect("header");
        wr.write_image_data(&px).expect("data");
        drop(wr);
        let cx = Cx::deterministic();
        let ctx = Ctx {
            icons: Icons::new(&cx, 1.0),
            posters: Vec::new(),
            covers: Some(dir.to_path_buf()),
            seen: RefCell::default(),
            seen_at: Cell::new(0),
        };
        crate::live_downloads::save_cover(&dir, &DownloadItem::image_name("u1", "e1"), &file);
        for space in [(116, 65), (64, 96), (148, 83)] {
            let id = ctx.picture(&cx, "u1", "e1", space).expect("a picture");
            let images = cx.images.borrow();
            let (pw, ph) = images.page.size();
            let (iw, ih) = (
                (id.uv[2] - id.uv[0]) * pw as f32,
                (id.uv[3] - id.uv[1]) * ph as f32,
            );
            let (shape, wanted) = (iw / ih, space.0 as f32 / space.1 as f32);
            assert!(
                (shape / wanted - 1.0).abs() < 0.03,
                "{space:?}: the picture is {iw} x {ih} and would be squeezed"
            );
        }
    }

    /// A file that could not be read once is not given up for good: the cover saved after it is drawn.
    #[test]
    fn a_broken_cover_is_read_again_when_a_whole_one_is_saved() {
        let dir = crate::testdir::TestDir::new("swiftly-cover-broken");
        let cx = Cx::deterministic();
        let mut s = page(&cx, &dir);
        let whole = poster();
        for name in names(&s) {
            std::fs::write(dir.join(name), &whole[..40]).expect("half a file");
        }
        let mut now = 0.0;
        assert_eq!(drawn(&mut s, &mut now), 0, "half a picture is none");
        for name in names(&s) {
            crate::live_downloads::save_cover(&dir, &name, &whole);
        }
        assert!(drawn(&mut s, &mut now) > 1000, "the symbol stays");
    }

    /// Every visit of the page added all its covers to the image page again, and that page is never given back: after some
    /// visits it was full and a fresh film showed the symbol until the app started again.
    #[test]
    fn many_visits_leave_room_for_the_cover_of_a_new_film() {
        let dir = crate::testdir::TestDir::new("swiftly-cover-visits");
        let cx = Cx::deterministic();
        let list = page(&cx, &dir);
        let film = list.items.iter().find(|d| d.series_identifier.is_none());
        let film = film.expect("the list has a film");
        let fresh = DownloadItem::image_name(&film.account, &film.id);
        for name in names(&list).iter().filter(|n| **n != fresh) {
            crate::live_downloads::save_cover(&dir, name, &poster());
        }
        let mut now = 0.0;
        let first = drawn(&mut page(&cx, &dir), &mut now);
        assert!(first > 0, "the known covers are drawn");
        let filled = cx.images.borrow().cursor();
        for _ in 0..12 {
            assert_eq!(drawn(&mut page(&cx, &dir), &mut now), first);
        }
        assert_eq!(
            cx.images.borrow().cursor(),
            filled,
            "twelve visits take no more room than one"
        );
        crate::live_downloads::save_cover(&dir, &fresh, &poster());
        let mut s = page(&cx, &dir);
        let _ = drawn(&mut s, &mut now);
        assert!(
            cx.images.borrow().cursor() != filled,
            "the new film's cover found room"
        );
    }
}

#[cfg(test)]
mod ring_state_tests {
    use super::*;
    use swiftly_downloads::DownloadState;

    fn row(id: &str, state: RowState) -> DownloadRow {
        DownloadRow {
            id: id.into(),
            title: String::new(),
            subtitle: None,
            state,
            progress: None,
            size: String::new(),
            items: vec![swiftly_vm::ItemRow {
                id: id.into(),
                title: String::new(),
                season: None,
                episode: None,
                state,
                progress: None,
                size: String::new(),
                progress_text: None,
                reason: None,
                watched: false,
                can_pause: false,
                can_resume: false,
                can_cancel: false,
                can_delete: false,
            }],
        }
    }

    /// The list files a finished video with pending subtitles under "loading"; its ring must say the same.
    #[test]
    fn the_ring_follows_the_list_row_not_the_stored_state() {
        let mut item = DownloadItem::new("m1", "acc", Art::Film, "Film", 100, 0.0);
        item.state = DownloadState::Done;
        item.subtitles_pending = true;
        let rows = [row("m1", RowState::Loading)];
        assert_eq!(ring_state(&rows, &item), RowState::Loading);
        assert_eq!(
            widgets::ring_label(Some(ring_state(&rows, &item))),
            "L\u{00E4}dt, anhalten"
        );
        assert_eq!(
            ring_state(&[], &item),
            RowState::Done,
            "unlisted: the stored state"
        );
    }
}

#[cfg(test)]
mod page_rule_tests {
    use super::*;

    /// The arc runs to a new share in 0.24 s at an even pace (`SwiftlyMotion.glide`); without motion it is there at once.
    #[test]
    fn the_ring_glides_after_its_share() {
        for reduce in [false, true] {
            let mut env = Env::new(
                swiftly_layout::Size::new(1280.0, 800.0),
                1.0,
                swiftly_ui::Idiom::Desktop,
            );
            env.reduce_motion = reduce;
            let mut s = DownloadsScreen::new(env, Cx::deterministic(), Scenario::States);
            s.rings.insert("a3".to_owned(), Animated::new(0.0));
            let at = |s: &DownloadsScreen| s.rings["a3"].value();
            s.clock(1000.0);
            let share = s.rings["a3"].target();
            assert!(
                (share - 1.0 / 3.0).abs() < 1e-6,
                "a third is loaded: {share}"
            );
            s.clock(1120.0);
            let half = if reduce { share } else { share / 2.0 };
            assert!((at(&s) - half).abs() < 1e-6, "reduce {reduce}: {}", at(&s));
            s.clock(1250.0);
            assert!((at(&s) - share).abs() < 1e-9 && !s.rings["a3"].is_active());
        }
    }

    /// The words get what the picture, the circle and the control at the end leave (`SwiftlyDownloadRow`, 12 between them).
    #[test]
    fn the_words_take_the_rest_of_the_row() {
        assert_eq!(
            words_width(1000.0, 64.0, false, 44.0),
            1000.0 - 64.0 - 12.0 - 44.0 - 12.0
        );
        assert_eq!(
            words_width(1000.0, 148.0, true, 0.0),
            1000.0 - 17.0 - 12.0 - 148.0 - 12.0
        );
        assert_eq!(
            words_width(100.0, 148.0, true, 0.0),
            80.0,
            "never less than 80"
        );
    }

    /// The bar says the share of what is loaded and free together; a title that still loads is not in it.
    #[test]
    fn the_storage_bar_counts_finished_titles_only() {
        let item = |id: &str, state, bytes| {
            let mut d = DownloadItem::new(id, "u1", Art::Film, id, bytes, 0.0);
            d.state = state;
            d
        };
        let items = [
            item("a", DownloadState::Done, 25),
            item("b", DownloadState::Loads, 500),
        ];
        assert!((storage_share(&items, 75) - 0.25).abs() < 1e-6);
        assert_eq!(
            storage_share(&[], 0),
            0.0,
            "nothing loaded, nothing measured"
        );
        assert_eq!(
            storage_share(&items, -1),
            1.0,
            "a free space nobody measured is none"
        );
    }
}

#[cfg(test)]
mod orphan_tests {
    use super::*;

    fn labels(s: &DownloadsScreen) -> Vec<String> {
        fn all(nodes: Vec<A11yNode>, out: &mut Vec<String>) {
            for n in nodes {
                out.push(n.label);
                all(n.children, out);
            }
        }
        let mut out = Vec::new();
        all(s.a11y_nodes(), &mut out);
        out
    }

    fn page_with_stray_file() -> DownloadsScreen {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = DownloadsScreen::new(env, Cx::deterministic(), Scenario::Empty);
        let _ = s
            .vm()
            .send(DownloadsIntent::Engine(Box::new(Intent::FolderListed(
                vec![
                    swiftly_downloads::FolderFile::new("u1-ra0.mp4", 1),
                    swiftly_downloads::FolderFile::new("stray.mkv", 1),
                ],
            ))));
        let _ = s.frame(0.0);
        s
    }

    /// u2-1b: the files no entry claims are listed on the page (the core fills `orphans()`; no screen read it), and
    /// nothing is deleted before the user confirmed.
    #[test]
    fn unknown_files_are_listed_and_removed_only_after_confirming() {
        let mut s = page_with_stray_file();
        assert_eq!(s.vm().orphans().unknown, vec!["stray.mkv".to_owned()]);
        let before = labels(&s);
        assert!(
            before.iter().any(|l| l == "Unbekannte Dateien entfernen"),
            "{before:?}"
        );
        s.press("orphans.ask");
        let _ = s.frame(16.0);
        assert_eq!(s.vm().orphans().unknown.len(), 1, "asking deletes nothing");
        assert!(labels(&s).iter().any(|l| l == "L\u{00F6}schen"));
        s.back(20.0);
        let _ = s.frame(32.0);
        assert!(!s.sheet_open() && s.is_open(), "Esc closes the question");
        assert_eq!(s.vm().orphans().unknown.len(), 1, "cancel deletes nothing");
        s.press("orphans.ask");
        s.press("orphans.delete");
        let _ = s.frame(48.0);
        assert!(
            s.vm().orphans().unknown.is_empty(),
            "confirmed: the core removed the files"
        );
        assert!(
            !labels(&s)
                .iter()
                .any(|l| l == "Unbekannte Dateien entfernen")
        );
    }

    /// F-320: the question is a box of its own at the button, as on the Mac: the whole question, "L\u{00F6}schen" and no
    /// "Abbrechen". Esc, Enter without a chosen row and a click beside the box delete nothing; only "L\u{00F6}schen" does.
    #[test]
    fn the_question_is_a_box_and_every_way_out_of_it_deletes_nothing() {
        use swiftly_ui::NavKey;
        let k = crate::desk::BASE_FACTOR;
        let mut s = page_with_stray_file();
        let button = s.ui.frame_of("orphans.ask").expect("the button");
        let click = |s: &mut DownloadsScreen, x: f32, y: f32, now: f64| {
            s.touch_down(x, y, now);
            s.touch_up(x, y, now + 40.0);
            let _ = s.frame(now + 60.0);
            let _ = s.frame(now + 900.0);
        };
        let (bx, by) = (button[0] + button[2] / 2.0, button[1] + button[3] / 2.0);
        click(&mut s, bx, by, 1000.0);
        assert!(s.sheet_open(), "the question is open");
        let question = unknown_question(&s.vm().orphans());
        let asked = s.menu.boxed().expect("a box");
        assert_eq!((asked.title, asked.entries.len()), (question.as_str(), 1));
        assert!(!labels(&s).iter().any(|l| l == "Abbrechen"));
        assert!(
            s.ui.frame_of("orphans.ask").is_some(),
            "the row behind stays as it was"
        );
        let card = s.ui.frame_of("load-card").expect("the box");
        let row = s.ui.frame_of("orphans.delete").expect("the row");
        assert!((card[2] * k - 320.0).abs() < 0.1, "{card:?}");
        assert!((row[3] * k - 44.0).abs() < 0.1, "{row:?}");
        // The question wraps instead of being cut: two lines of 20 at least over the row.
        assert!(
            (row[1] - card[1]) * k > 18.0 + 2.0 * 20.0,
            "{card:?} {row:?}"
        );

        s.nav_key(NavKey::Enter, true, 2000.0);
        assert_eq!(s.vm().orphans().unknown.len(), 1, "Enter on nothing");
        s.nav_key(NavKey::Escape, true, 2100.0);
        let _ = s.frame(3000.0);
        assert!(
            !s.sheet_open() && s.is_open(),
            "Esc closes the question only"
        );
        assert_eq!(s.vm().orphans().unknown.len(), 1, "Esc deletes nothing");

        click(&mut s, bx, by, 4000.0);
        assert!(s.sheet_open());
        click(&mut s, card[0] - 30.0, card[1] + 30.0, 6000.0);
        assert!(!s.sheet_open(), "a click beside it closes the question");
        assert_eq!(s.vm().orphans().unknown.len(), 1, "and deletes nothing");

        click(&mut s, bx, by, 8000.0);
        click(
            &mut s,
            row[0] + row[2] / 2.0,
            row[1] + row[3] / 2.0,
            10000.0,
        );
        assert!(!s.sheet_open());
        assert!(s.vm().orphans().unknown.is_empty(), "answered: deleted");
    }

    /// The open question counts what would be deleted now, and goes when nothing is left to delete.
    #[test]
    fn the_open_question_follows_the_files() {
        let mut s = page_with_stray_file();
        let list = |s: &mut DownloadsScreen, names: &[&str], now: f64| {
            let files = names
                .iter()
                .map(|n| swiftly_downloads::FolderFile::new(*n, 1))
                .collect();
            let _ = s
                .vm()
                .send(DownloadsIntent::Engine(Box::new(Intent::FolderListed(
                    files,
                ))));
            let _ = s.frame(now);
        };
        s.press("orphans.ask");
        let one = s.menu.boxed().expect("asked").title.to_owned();
        list(&mut s, &["stray.mkv", "other.mkv"], 100.0);
        let two = s.menu.boxed().expect("still asked").title.to_owned();
        assert_ne!(one, two);
        assert_eq!(two, unknown_question(&s.vm().orphans()));
        list(&mut s, &[], 200.0);
        assert!(!s.sheet_open());
    }

    /// u2-1b: finished files the list lost are offered again; the host gets their ids and hands the server items back.
    #[test]
    fn lost_finished_files_are_offered_again() {
        let mut s = page_with_stray_file();
        assert!(labels(&s).iter().any(|l| l == "Wieder aufnehmen"));
        assert_eq!(s.take_reclaim(), None, "nothing is asked before the press");
        s.press("orphans.reclaim");
        assert_eq!(s.take_reclaim(), Some(vec!["ra0".to_owned()]));
        s.reclaim(vec![DownloadItem::new(
            "ra0",
            "u1",
            Art::Film,
            "Film",
            10,
            0.0,
        )]);
        let _ = s.frame(16.0);
        assert!(s.vm().orphans().offers.is_empty());
        assert!(
            s.vm()
                .entries()
                .iter()
                .any(|e| e.id == "ra0" && e.state == DownloadState::Done)
        );
    }
}
