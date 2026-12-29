//! Catalyst 59c74f5e8, PlayerLayers.sheetContent and PlayerMenuSheets.
//! Navigation and row actions still belong to the same core menu page.
use super::player_sheet_layout as layout;
use super::*;
use crate::player_menu_box::{Half, Item, Page, Pm};
use swiftly_vm::{MenuAction, MenuLevel};

pub(super) fn columns(c: &Ctx<'_>, pm: &Pm, page: &Page, right: usize, tools: usize) -> Node {
    let tracks = pm.from == Half::Tracks;
    let (w, h) = (c.env.size.w, c.env.size.h);
    let footer = if tracks {
        c.m.pill_h + layout::TOOLS_GAP
    } else {
        0.0
    };
    let rows = |items: &[Item]| items.iter().map(Item::height).sum::<f32>();
    let left = &page.items[..right];
    let choices = &page.items[right..tools];
    let available = (w - 2.0 * c.m.edge).clamp(0.0, 704.0);
    let (width, gap) = layout::columns(available, tracks);
    let body = if gap > 0.0 {
        rows(left).max(rows(choices))
    } else {
        rows(left) + rows(choices)
    };
    // The whole height: from 700 on the lists stand in the middle, whatever the tools below them take.
    // The settings carry their air below with them (`PlayerSettingsContent`: `.padding(.bottom, SheetLook.cardGap)`), so
    // their rows stand half of it higher.
    let air = if tracks { 0.0 } else { layout::CARD_GAP };
    let l = layout::layout(w, h, c.m.rail_top + c.m.button, footer, body + air);
    let list = |items: &[Item], key: &str| {
        let children = items
            .iter()
            .map(|it| {
                let picked = it
                    .act()
                    .and_then(|act| page.actions.get(act))
                    .is_some_and(|a| {
                        matches!(a, MenuAction::Open(level) if *level == pm.level
                            || (pm.level == MenuLevel::Options && *level == MenuLevel::Speed))
                    });
                row(c, it, pm.hl, picked, width)
            })
            .collect();
        Node::vstack(Align::Start, Some(0.0), children)
            .frame(Some(width), None, Alignment::TOP_LEADING)
            .key(key)
    };
    let left = list(left, "pm-left");
    let right = list(choices, "pm-right");
    let block = if tracks && gap > 0.0 {
        // The Mac's `SelectionColumn`: the heading rows stay and each column scrolls on its own, so 50 subtitles do not
        // move the audio column.
        let column = |n: Node, key: &str| {
            Node::scroll(Axis::Vertical, None, n).key(key).frame(
                Some(width),
                Some(l.list_height),
                Alignment::TOP_LEADING,
            )
        };
        Node::hstack(
            Align::Start,
            Some(gap),
            vec![
                column(left, "pm-scroll-left"),
                column(right, "pm-scroll-right"),
            ],
        )
        .key(format!("pm-list-{:?}", pm.level).as_str())
        .frame(Some(l.width), Some(l.list_height), Alignment::TOP_LEADING)
        .padding(ins(l.top, (w - l.width) / 2.0, 0.0, 0.0))
    } else {
        let block = if gap > 0.0 {
            Node::hstack(Align::Start, Some(gap), vec![left, right])
        } else {
            Node::vstack(Align::Start, Some(0.0), vec![left, right])
        }
        .padding(ins(0.0, 0.0, air, 0.0));
        Node::scroll(Axis::Vertical, None, block)
            .key(format!("pm-list-{:?}", pm.level).as_str())
            .frame(Some(l.width), Some(l.list_height), Alignment::TOP_LEADING)
            .padding(ins(l.top, (w - l.width) / 2.0, 0.0, 0.0))
    };
    if !tracks {
        return block;
    }
    let buttons = page.items[tools..]
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let Item::Press { title, act, key } = it else {
                return None;
            };
            let glyph = ["clock", "text-aa", "magnifying-glass"][i];
            let name = key.map_or_else(|| format!("pm:{act}"), str::to_owned);
            Some(
                glass_pill(c, glyph, title, &name, title, pm.hl == Some(*act), true)
                    .a11y_label(swiftly_ui::a11y::Role::Button, title.as_str()),
            )
        })
        .collect();
    let buttons = Node::scroll(
        Axis::Horizontal,
        None,
        Node::hstack(Align::Center, Some(8.0), buttons),
    )
    .key("pm-tools")
    .frame(
        Some((w - 2.0 * l.side).max(0.0)),
        Some(c.m.pill_h),
        Alignment::LEADING,
    )
    .padding(ins((h - c.m.pill_h - l.side).max(0.0), l.side, 0.0, 0.0));
    Node::zstack(Alignment::TOP_LEADING, vec![block, buttons])
}

/// White on the sheet's glass at `alpha`.
fn ink(alpha: f32) -> swiftly_design::Colour {
    swiftly_design::Colour {
        a: alpha,
        rgba8: 0xFFFF_FF00 | (alpha * 255.0).round() as u32,
        ..swiftly_ui::components::ON_GLASS
    }
}

/// `playerSheetSegmentInk`, `playerSheetDim`, `playerSheetCaption`, `playerSheetFillQuiet`, `playerSheetFillSelected`.
const SEGMENT_INK: f32 = 0.78;
const DIM: f32 = 0.60;
const CAPTION: f32 = 0.55;
const FILL_QUIET: f32 = 0.10;
const FILL_SELECTED: f32 = 0.18;
/// `SheetLook.rowPad`, `SheetLook.rowRadius`, `playerSheetCheckColumn`, `Spacing.md`.
const ROW_PAD: f32 = 14.0;
const ROW_RADIUS: f32 = 12.0;
const CHECK_COLUMN: f32 = 20.0;
const ROW_GAP: f32 = 12.0;

/// One row of the sheet's two lists (`SwiftlyPlayerSheetListRow`). `picked`: the settings row whose choices stand beside it.
fn row(c: &Ctx<'_>, it: &Item, hl: Option<usize>, picked: bool, width: f32) -> Node {
    let white = swiftly_ui::components::ON_GLASS;
    let line = |kids: Vec<Node>, gap: f32, pad: f32| {
        crate::browse::wide(
            Node::hstack(Align::Center, Some(gap), kids)
                .padding(ins(0.0, pad, 0.0, pad))
                .frame(None, Some(it.height()), Alignment::LEADING),
            Alignment::LEADING,
        )
    };
    let press = |n: Node, act: usize, lit: bool| {
        let n = if lit {
            n.background(
                Node::rect(color(ink(FILL_QUIET)), ROW_RADIUS),
                Alignment::CENTER,
            )
        } else {
            n
        };
        let key = format!("pm:{act}");
        n.hover_surface(color(color::SURFACE_HOVER), ROW_RADIUS)
            .selected(hl == Some(act))
            .key(key.as_str())
            .on_tap(Action::from(key.as_str()))
    };
    match it {
        Item::Pick {
            symbol,
            title,
            value,
            opens,
            act,
        } => {
            let quiet = |a: f32| if picked { white } else { ink(a) };
            let mut kids = vec![
                c.g.node(symbol, 18.0, color(quiet(SEGMENT_INK)))
                    .frame(Some(CHECK_COLUMN), None, Alignment::CENTER)
                    .key(format!("pm-symbol-{symbol}").as_str()),
                label(c, title, 15.0, 600, white).layout_priority(1.0),
                Node::spacer_min(8.0),
            ];
            if let Some(v) = value.as_ref().filter(|v| !v.is_empty()) {
                kids.push(label(c, v, 15.0, 500, quiet(DIM)));
            }
            if *opens {
                kids.push(
                    c.g.node("caret-right", 16.0, color(ink(DIM)))
                        .key(format!("pm-chevron-{act}").as_str()),
                );
            }
            press(line(kids, ROW_GAP, ROW_PAD), *act, picked)
        }
        Item::Check {
            label: text,
            detail,
            selected,
            act,
        } => {
            let check = if *selected {
                c.g.node("check", 16.0, color(crate::look_glow::accent()))
            } else {
                Node::fixed(16.0, 16.0)
            };
            let mut kids = vec![
                check.frame(Some(CHECK_COLUMN), None, Alignment::CENTER),
                label(c, text, 15.0, if *selected { 600 } else { 500 }, white)
                    .layout_priority(1.0)
                    .key(format!("pmt:{act}").as_str()),
                Node::spacer_min(8.0),
            ];
            if let Some(d) = detail.as_ref().filter(|d| !d.is_empty()) {
                kids.push(label(c, d, 12.0, 400, ink(DIM)));
            }
            press(line(kids, ROW_GAP, ROW_PAD), *act, *selected)
        }
        Item::Quiet { symbol, title, act } => press(
            line(
                vec![
                    c.g.node(symbol, 14.0, color(ink(DIM))),
                    label(c, title, 12.0, 400, ink(DIM)),
                    Node::rest(),
                ],
                8.0,
                ROW_PAD + 2.0,
            ),
            *act,
            false,
        ),
        Item::ColumnTitle(t) => crate::browse::wide(
            label(c, t, 12.0, 600, ink(CAPTION))
                .frame(None, Some(16.0), Alignment::LEADING)
                .padding(ins(0.0, ROW_PAD, 6.0, ROW_PAD)),
            Alignment::LEADING,
        ),
        Item::Hint(t) => {
            let style = swiftly_design::TextStyle {
                size: swiftly_design::tokens_generated::desktop::TEXT_CAPTION_SMALL.size,
                weight: 400,
                ..base()
            };
            txt(c.cx, t, style, ink(DIM), Some(2))
                .frame(
                    Some((width - 2.0 * ROW_PAD).max(0.0)),
                    Some(32.0),
                    Alignment::TOP_LEADING,
                )
                .padding(ins(8.0, ROW_PAD, 0.0, ROW_PAD))
        }
        // The tracks are on their way: a ring in the check's column.
        Item::Note(t) => line(
            vec![
                spinner(c.p.turn, color(ink(DIM))).frame(
                    Some(CHECK_COLUMN),
                    None,
                    Alignment::CENTER,
                ),
                label(c, t, 15.0, 500, ink(DIM)),
            ],
            ROW_GAP,
            ROW_PAD,
        ),
        Item::Rule => Node::rect(color(color::BORDER_HAIRLINE), 0.0)
            .frame(None, Some(1.0), Alignment::CENTER)
            .padding(ins(6.0, ROW_PAD, 6.0, ROW_PAD))
            .key("pm-rule"),
        _ => pm_row(c, it, hl),
    }
}

/// Catalyst PlayerLayers.stripTile: a live position wins even before a resume point exists.
fn episode_duration(
    card: &EpisodeCardData,
    playing_at: Option<f64>,
    tr: &swiftly_l10n::Translator,
) -> Option<String> {
    let total = card.runtime_seconds.filter(|s| s.is_finite() && *s > 0.0)?;
    let position = match playing_at {
        Some(s) => Some(s).filter(|s| s.is_finite() && *s >= 0.0),
        None if card.watched => None,
        None => swiftly_playback::resume_point::since(card.stored_seconds, Some(total)),
    };
    if let Some(since) = position {
        let minutes = ((total - since) / 60.0).ceil() as i64;
        return Some(swiftly_vm::live_texts::remaining_words(tr, minutes, true));
    }
    let minutes = swiftly_rules::display_rules::runtime_minutes(Some(total))?;
    Some(tr.t_args("%lld Min.", &[minutes.into()]))
}

/// `Radius.tileWide` of the episode and chapter tiles, and `playerTileNowInk` on the "Läuft" mark.
const TILE_RADIUS: f32 = swiftly_ui::corner::TILE_WIDE;
const NOW_INK: swiftly_design::Colour = swiftly_design::Colour {
    r: 17.0 / 255.0,
    g: 17.0 / 255.0,
    b: 17.0 / 255.0,
    a: 1.0,
    rgba8: 0x1111_11FF,
};

fn tile(c: &Ctx<'_>, it: &Item, width: f32, hl: Option<usize>, chapter: usize) -> Option<Node> {
    let (title, sub, current, act, episode) = match it {
        Item::Episode {
            card,
            title,
            sub,
            progress,
            watched,
            current,
            act,
        } => (
            title,
            sub,
            *current,
            *act,
            Some((*card, *progress, *watched)),
        ),
        Item::Check {
            label,
            detail,
            selected,
            act,
        } => (label, detail, *selected, *act, None),
        _ => return None,
    };
    let duration;
    let sub = if let Some((card, _, _)) = episode
        && let Some(data) = c.p.cards.get(card)
    {
        duration = episode_duration(
            data,
            current.then_some(c.p.t.position),
            &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
        );
        &duration
    } else {
        sub
    };
    let w = if current {
        width * layout::CURRENT_SCALE
    } else {
        width
    };
    let h = w * 9.0 / 16.0;
    let accent = color(crate::look_glow::accent());
    let mut picture = Node::rect(color(color::SURFACE_CONTROL), TILE_RADIUS).frame(
        Some(w),
        Some(h),
        Alignment::CENTER,
    );
    if episode.is_none()
        && let Some((_, img)) = c.p.chapter_images.iter().find(|(i, _)| *i == chapter)
    {
        picture = picture.overlay(Node::image(*img, w, h, TILE_RADIUS), Alignment::CENTER);
    }
    let mut seen = false;
    if let Some((card, progress, watched)) = episode {
        seen = watched;
        if let Some(Some((img, a))) = c.p.card_imgs.get(card) {
            picture = picture.overlay(
                Node::image(*img, w, h, TILE_RADIUS).opacity(*a, Motion::Instant),
                Alignment::CENTER,
            );
        } else if c.p.cards.get(card).is_some_and(|d| d.image.is_none()) {
            // An episode without a picture shows the mark of its kind, like every tile.
            let symbol = crate::detail_screen::tile_character_icon(Some("Episode"), None);
            picture = picture.overlay(
                c.g.icons()
                    .node(symbol, 44.0, true, color(color::TEXT_PRIMARY)),
                Alignment::CENTER,
            );
        }
        let share = if current && c.p.t.duration > 0.0 {
            Some((c.p.t.position / c.p.t.duration) as f32)
        } else {
            progress.filter(|_| !watched)
        };
        if let Some(share) = share.filter(|s| *s > 0.0) {
            picture = picture.overlay(
                crate::home::tile_progress(w, TILE_RADIUS, share),
                Alignment::BOTTOM_LEADING,
            );
        }
        if watched
            && let Some(mark) =
                crate::browse::tile_mark_of(c.cx, c.g.icons(), &[swiftly_vm::Badge::Watched])
        {
            picture = picture.overlay(mark, Alignment::TOP_TRAILING);
        }
    }
    if current {
        let mark = Node::hstack(
            Align::Center,
            Some(4.0),
            vec![
                c.g.node("play", 10.0, color(NOW_INK)),
                label(c, swiftly_l10n::tr("Läuft"), 11.0, 700, NOW_INK),
            ],
        )
        .padding(ins(0.0, 8.0, 0.0, 8.0))
        .frame(None, Some(20.0), Alignment::CENTER)
        .background(Node::rect(accent, 10.0), Alignment::CENTER)
        .padding(ins(10.0, 10.0, 0.0, 0.0));
        picture = picture
            .overlay(
                Node::rect(Color::CLEAR, 0.0).paint(Paint::Stroke {
                    color: accent,
                    width: 2.0,
                    radius: TILE_RADIUS,
                }),
                Alignment::CENTER,
            )
            .overlay(mark, Alignment::TOP_LEADING)
            .key("pm-current");
    }
    // `SwiftlyTileCaption`: both lines 13 regular, 8 under the picture and 2 apart; a watched title steps back.
    let tone = if seen {
        color::TEXT_SECONDARY
    } else {
        color::TEXT_PRIMARY
    };
    let mut lines = vec![
        picture,
        label(c, title, 13.0, 400, tone).padding(ins(8.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(sub) = sub {
        lines.push(
            time_label(c, sub, 13.0, 400, color::TEXT_TERTIARY).padding(ins(2.0, 0.0, 0.0, 0.0)),
        );
    }
    let n = Node::vstack(Align::Start, Some(0.0), lines)
        .frame(Some(w), None, Alignment::TOP_LEADING)
        .hover_scale(swiftly_ui::feel::HOVER_TILE_SCALE)
        .selected(hl == Some(act))
        .key(format!("pm:{act}").as_str())
        .on_tap(Action::from(format!("pm:{act}").as_str()));
    Some(if let Some((card, _, _)) = episode {
        n.on_secondary(Action::from(format!("epmenu:{card}").as_str()))
            .on_long_press(Action::from(format!("epmenu:{card}").as_str()))
    } else {
        n
    })
}

/// What the description of the running episode takes from the tiles' height.
pub(super) const OVERVIEW_ROOM: f32 = 54.0 + 12.0;

pub(super) fn rail_room(h: f32, m: &Metrics) -> f32 {
    let start = m.rail_top + m.button + if h - m.rail_top < 330.0 { 10.0 } else { 16.0 };
    (h - start - m.edge).max(0.0)
}

/// The words of the header's tabs: the room beside a word, the height of a segment and the gap between two.
const TAB_PAD: f32 = 12.0;
const TAB_HIGH: f32 = 28.0;
const TAB_GAP: f32 = 2.0;

/// Where the lit capsule stands under the tab `at` and how wide it is, for the widths of the words.
fn lit_tab(words: &[f32], at: usize) -> (f32, f32) {
    let segment = |w: &f32| w + 2.0 * TAB_PAD;
    let before: f32 = words[..at].iter().map(|w| segment(w) + TAB_GAP).sum();
    (before, segment(&words[at]))
}

/// Between the tiles' row and the running episode's description (`playerStripCaptionGap` and `Spacing.md`, less the 4 the
/// row keeps under its captions).
const DESCRIPTION_GAP: f32 = 22.0;

pub(super) fn strip(c: &Ctx<'_>, pm: &Pm, page: &Page) -> (Node, Node) {
    let mut header = Vec::new();
    for it in &page.items {
        match it {
            Item::Tabs(tabs) => {
                // The chosen word's capsule glides to the next one and takes its width (`SwiftlyPlayerSheetTabs`), and the
                // words change colour with it.
                let motion = swiftly_ui::feel::select();
                let tones =
                    swiftly_ui::Tones::new(color(ink(SEGMENT_INK)), color(color::TEXT_PRIMARY));
                let words: Vec<f32> = tabs
                    .iter()
                    .map(|(text, _, _)| label_width(c, text, 13.0, 600).ceil() + 1.0)
                    .collect();
                let segments = tabs
                    .iter()
                    .zip(&words)
                    .map(|((text, selected, act), width)| {
                        label(c, text, 13.0, 600, color::TEXT_PRIMARY)
                            .toned(tones)
                            .frame(Some(*width), None, Alignment::CENTER)
                            .padding(ins(0.0, TAB_PAD, 0.0, TAB_PAD))
                            .frame(None, Some(TAB_HIGH), Alignment::CENTER)
                            .chosen(*selected, motion)
                            .key(format!("pm:{act}").as_str())
                            .on_tap(Action::from(format!("pm:{act}").as_str()))
                    })
                    .collect();
                let mut layers = Vec::new();
                if let Some(at) = tabs.iter().position(|(_, selected, _)| *selected) {
                    let (x, width) = lit_tab(&words, at);
                    layers.push(
                        Node::rect(color(ink(FILL_SELECTED)), TAB_HIGH / 2.0)
                            .animated_frame(Some(width), Some(TAB_HIGH), Alignment::CENTER, motion)
                            .offset(x, 0.0, motion)
                            .key("pm-lit"),
                    );
                }
                layers.push(Node::hstack(Align::Center, Some(TAB_GAP), segments));
                header.push(
                    Node::zstack(Alignment::LEADING, layers)
                        .padding(ins(2.0, 2.0, 2.0, 2.0))
                        .background(Node::rect(color(ink(FILL_QUIET)), 16.0), Alignment::CENTER),
                );
            }
            Item::Season { text, act } => {
                if header.is_empty() {
                    header.push(label(
                        c,
                        swiftly_l10n::tr("Folgen"),
                        17.0,
                        600,
                        color::TEXT_PRIMARY,
                    ));
                }
                header.push(
                    Node::hstack(
                        Align::Center,
                        // `SwiftlyPlayerSheetDrop`: quiet white (10 %) under the words, no glass on the glass.
                        Some(4.0),
                        vec![
                            // Its natural width: beside the plain word "Folgen" it got half of the two and was cut.
                            label(c, text, 13.0, 600, color::TEXT_PRIMARY).fixed_size(true, false),
                            c.g.node("caret-down", 16.0, color(color::TEXT_PRIMARY)),
                        ],
                    )
                    .padding(ins(0.0, 12.0, 0.0, 10.0))
                    .frame(None, Some(32.0), Alignment::CENTER)
                    .background(
                        Node::rect(Color::new(1.0, 1.0, 1.0, 0.10), 16.0),
                        Alignment::CENTER,
                    )
                    .key(format!("pm:{act}").as_str())
                    .on_tap(Action::from(format!("pm:{act}").as_str()))
                    // It belongs to the episodes: it fades out and in with the tab.
                    .padding(ins(0.0, 0.0, 0.0, 0.0))
                    .opacity(1.0, swiftly_ui::feel::select())
                    .appear_from(1.0, 0.0)
                    .exit_to(1.0, 0.0)
                    .with_parent()
                    .key("pm-season"),
                );
            }
            _ => {}
        }
    }
    if header.is_empty() {
        let name = if matches!(
            pm.level,
            MenuLevel::Episodes(swiftly_vm::PanelTab::Chapters)
        ) {
            swiftly_l10n::tr("Kapitel")
        } else {
            swiftly_l10n::tr("Folgen")
        };
        header.push(label(
            c,
            swiftly_l10n::tr(name),
            17.0,
            600,
            color::TEXT_PRIMARY,
        ));
    }
    let (w, h) = (c.env.size.w, c.env.size.h);
    let start = c.m.rail_top + c.m.button + if h - c.m.rail_top < 330.0 { 10.0 } else { 16.0 };
    let room = rail_room(h, &c.m);
    let overview =
        c.p.current_card
            .and_then(|i| c.p.cards.get(i))
            .and_then(|card| card.overview.as_deref())
            .map(str::trim)
            .filter(|s| {
                !s.is_empty()
                    && matches!(
                        pm.level,
                        MenuLevel::Episodes(swiftly_vm::PanelTab::Episodes)
                    )
                    && room >= 180.0
            });
    // The room the description takes from the tiles, and what it stands on in the end: 26 under the captions (the tiles'
    // room below keeps 4 of them) and two lines.
    let (below, words) = if overview.is_some() {
        (OVERVIEW_ROOM, DESCRIPTION_GAP + 36.0)
    } else {
        (0.0, 0.0)
    };
    let chapters = matches!(
        pm.level,
        MenuLevel::Episodes(swiftly_vm::PanelTab::Chapters)
    );
    let caption = if chapters {
        layout::CHAPTER_CAPTION
    } else {
        layout::EPISODE_CAPTION
    };
    let width = layout::tile_width(room - below, caption);
    let tiles = page
        .items
        .iter()
        .filter_map(|it| {
            let index = match it.act().and_then(|a| page.actions.get(a)) {
                Some(MenuAction::Player(PlayerIntent::JumpToChapter(i))) => *i,
                _ => usize::MAX,
            };
            tile(c, it, width, pm.hl, index)
        })
        .collect();
    let row = Node::hstack(Align::Start, Some(layout::TILE_GAP), tiles)
        .padding(ins(0.0, c.m.edge, 0.0, c.m.edge));
    // The row is as high as its largest tile with both lines, so nothing of it is cut.
    let height = width * layout::CURRENT_SCALE * 9.0 / 16.0 + layout::EPISODE_CAPTION;
    let top = if w.min(h) >= 700.0 {
        start + (room - height - words).max(0.0) / 2.0
    } else {
        start
    };
    let body = Node::scroll(Axis::Horizontal, None, row)
        .key(format!("pm-list-{:?}", pm.level).as_str())
        .frame(Some(w), Some(height), Alignment::TOP_LEADING);
    let body = if let Some(text) = overview {
        let caption = txt(
            c.cx,
            text,
            swiftly_design::TextStyle {
                size: swiftly_design::tokens_generated::touch::TEXT_LABEL_CONTROL.size,
                weight: 500,
                ..base()
            },
            ink(DIM),
            Some(2),
        )
        .frame(
            Some((w - 2.0 * c.m.edge).clamp(0.0, 560.0)),
            None,
            Alignment::LEADING,
        )
        .padding(ins(0.0, c.m.edge, 0.0, 0.0))
        .key("pm-overview");
        Node::vstack(Align::Start, Some(DESCRIPTION_GAP), vec![body, caption])
    } else {
        body
    }
    .padding(ins(top, 0.0, 0.0, 0.0));
    (Node::hstack(Align::Center, Some(8.0), header), body)
}

#[cfg(test)]
mod tab_tests {
    use super::lit_tab;

    #[test]
    fn the_capsule_stands_under_the_chosen_word() {
        assert_eq!(lit_tab(&[40.0, 60.0], 0), (0.0, 64.0));
        assert_eq!(lit_tab(&[40.0, 60.0], 1), (66.0, 84.0));
    }
}

#[cfg(test)]
mod episode_duration_tests {
    use super::episode_duration;
    use swiftly_l10n::{Locale, Translator};
    use swiftly_model::{Item, UserItemData};

    #[test]
    fn current_episode_follows_transport_while_neighbours_show_runtime() {
        let de = Translator::new(Locale::parse("de"));
        let en = Translator::new(Locale::parse("en"));
        let card = crate::live_play::episode_card(&Item {
            run_time_ticks: Some(1_200_000_000),
            ..Item::default()
        });
        assert_eq!(
            episode_duration(&card, Some(3.0), &de).as_deref(),
            Some("Noch 2 Min.")
        );
        assert_eq!(
            episode_duration(&card, None, &de).as_deref(),
            Some("2 Min.")
        );
        assert_eq!(
            episode_duration(&card, Some(65.0), &en).as_deref(),
            Some("1 min left")
        );
        assert_eq!(
            episode_duration(&card, Some(f64::NAN), &en).as_deref(),
            Some("2 min")
        );
        let unknown = crate::live_play::episode_card(&Item::default());
        assert_eq!(episode_duration(&unknown, Some(3.0), &de), None);
    }

    #[test]
    fn only_unwatched_neighbours_use_valid_resume_points() {
        let en = Translator::new(Locale::parse("en"));
        let mut card = crate::live_play::episode_card(&Item {
            run_time_ticks: Some(6_000_000_000),
            user_data: Some(UserItemData {
                playback_position_ticks: Some(1_250_000_000),
                ..UserItemData::default()
            }),
            ..Item::default()
        });
        assert_eq!(
            episode_duration(&card, None, &en).as_deref(),
            Some("8 min left")
        );
        assert_eq!(
            episode_duration(&card, Some(3.0), &en).as_deref(),
            Some("10 min left")
        );
        card.watched = true;
        assert_eq!(
            episode_duration(&card, None, &en).as_deref(),
            Some("10 min")
        );
        card.watched = false;
        card.stored_seconds = Some(555.0);
        assert_eq!(
            episode_duration(&card, None, &en).as_deref(),
            Some("10 min")
        );
    }
}
