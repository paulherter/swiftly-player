//! The Series screen of the shared Rust UI: head like the Detail screen, then the page tabs (the first one is the season
//! picker), the episode list with progress and watched state, cast, similar and extras. Drawn from `SeriesVm` parts
//! for `touch`, `desktop` and `tv`. Differences from the Swift `SeriesView` are noted in the code.

use crate::detail_screen::{
    Art, HERO_DESKTOP, Head, Kit, Pushed, UiState, VERSION_MENU_WIDTH, body_touch, cast_grid,
    cast_grid_slot, cast_rail, disturb_hint, extras_row, fill_frame, hero, hero_buttons,
    holds_tone, ins, look, menu_key, mood_strips, resume_info, rgba, sheet, sized_tile,
    status_card, tile_rail, title_ground, txt, txt_onest, version_entries, weight, wide,
};
use crate::home::Form;
use crate::home_data::Scenario;
use crate::live_downloads::Device;
use crate::live_shuffle::ShuffleRead;
use crate::net::AppTransport;
use crate::title_data;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens::{touch, tv};
use swiftly_design::tokens_generated::color;
use swiftly_design::tokens_generated::desktop::{SPACE_MD, SPACE_SM, SPACE_XL, SPACE_XS};
use swiftly_layout::{Align, Alignment, Axis};
use swiftly_render::{Color, DrawList, RgbaImage};
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::icons::Icons;
use swiftly_ui::popover::{self, Anchor, MenuItem};
use swiftly_ui::{Action, Cx, Env, FocusLook, Motion, Node, Paint, feel};
use swiftly_vm::{
    EpisodeRow, EpisodesPart, EpisodesStatus, MorePart, PlayAction, SeasonsPart,
    SeerrSeasonRowInfo, SeerrSheetInfo, SeriesButtonPart, SeriesIntent, SeriesVm, SheetPhase,
};

#[derive(Clone, PartialEq)]
struct Data {
    head: Head,
    /// The seasons Seerr knows (`SeerrTitleFlow.picker`) while "Staffel wählen" is open; empty without Seerr.
    picker: Vec<SeerrSeasonRowInfo>,
    /// The open request sheet of a season that is not on the server.
    request: Option<SeerrSheetInfo>,
    /// Similar titles only Seerr knows, after the library's own (`SeriesView.similarSection`).
    missing: Arc<Vec<swiftly_vm::SeerrTileCard>>,
    seasons: Arc<SeasonsPart>,
    episodes: Arc<EpisodesPart>,
    /// Which pick of a season the episodes belong to: the list of a picked season cross-fades, the first one is simply there.
    season_pick: u32,
    more: Arc<MorePart>,
    /// Which episodes lie on this device, and whether only those play now.
    device: Arc<Device>,
    /// The episodes on this device while the server gives none: they stand under the hint and play.
    here: Vec<EpisodeRow>,
    /// The texts of the More menu (the core's `more_menu`; the sheet of touch lists them).
    menu: Vec<String>,
    /// Whether the hero picture's hues are known: the mood backdrop is built from them, and the page must be rebuilt when
    /// they arrive after the page (the view alone never learns about them).
    tones: bool,
    /// The tone waits for the push to settle and is not drawn yet (`holds_tone`).
    hold_mood: bool,
}

impl crate::detail_screen::Headed for Data {}

/// A tile for an episode row, so the tile menu knows what it is (the Mac builds the menu from the episode's `Item`).
fn episode_tile(e: &EpisodeRow, series: &str) -> swiftly_vm::Tile {
    swiftly_vm::Tile {
        id: e.id.clone(),
        row_key: e.id.clone(),
        title: e.title.clone(),
        subtitle: None,
        progress: e.progress,
        image: e.image.clone(),
        badges: if e.watched {
            vec![swiftly_vm::Badge::Watched]
        } else {
            Vec::new()
        },
        remaining: e.remaining.clone(),
        facts: swiftly_vm::TileFacts {
            kind: Some("Episode".into()),
            name: e.title.clone(),
            series_id: Some(series.to_owned()).filter(|s| !s.is_empty()),
            episode_number: e.number.and_then(|n| i32::try_from(n).ok()),
            ..swiftly_vm::TileFacts::default()
        },
    }
}

/// Whether the page offers "Laden" at all (`AppModel.downloadButtonShow`): the field of the row goes by it.
fn load_offered() -> bool {
    crate::live::current().is_none_or(|w| w.download_button())
}

/// Whether a Jellyfin or Emby picture address (`.../Items/<id>/Images/...`) names another item than `id`. Every other address
/// counts as the title's own.
fn of_another(address: &str, id: &str) -> bool {
    let item = address
        .split_once("/Items/")
        .and_then(|(_, r)| r.split_once("/Images/"));
    item.is_some_and(|(of, _)| {
        !of.replace('-', "")
            .eq_ignore_ascii_case(&id.replace('-', ""))
    })
}

fn head_of(b: &SeriesButtonPart, directors: Vec<String>, load: bool) -> Head {
    Head {
        id: b.id.clone(),
        logo: b.logo.clone(),
        image: b.image.clone(),
        lent: b
            .image
            .as_ref()
            .is_some_and(|i| of_another(&i.address, &b.id)),
        stand: crate::detail_screen::Stand {
            pictures: b.tile_images.clone(),
            blur: b.image_blur_hash.clone(),
        },
        title: b.title.clone(),
        secondary: b.secondary_line.clone(),
        overview: b.overview.clone(),
        // The button's label answers with the title: until then three quiet lines hold the description's place.
        overview_wait: b.overview.is_none() && !b.label_ready && !b.state_failed,
        directors,
        label: b.label.clone(),
        label_wait: !b.label_ready,
        enabled: b.enabled,
        grey_off: true,
        remaining: b.remaining.clone(),
        progress: b.progress,
        watched: b.watched,
        favorite: b.favorite,
        fav_caption: b.favorite_caption.clone(),
        // `titleActionRow(downloadShown: model.downloadButtonShow, downloadEntries: nil)`: always the resting arrow, a press
        // opens the episode selection.
        download: load.then_some(swiftly_vm::DownloadState::Nothing),
        download_share: None,
        // The line under the title: Direct Play, rating, age (`DetailView.swift:578`).
        proof: if b.proof.visible
            || matches!(b.proof.phase, swiftly_vm::ProofPhase::Waiting)
            || b.proof.rating.is_some()
            || b.proof.age_rating.is_some()
        {
            Some((
                b.proof.direct_play,
                b.proof.hint.clone(),
                b.proof.rating.clone(),
                b.proof.age_rating.clone(),
            ))
        } else {
            None
        },
        // Like the Mac (`proof.phase != .settled`): the playback chip's slot is held from frame 1, whatever else is known.
        proof_pending: !b.proof.visible && matches!(b.proof.phase, swiftly_vm::ProofPhase::Waiting),
        proof_quiet: !b.proof.visible && matches!(b.proof.phase, swiftly_vm::ProofPhase::Settled),
        more_open: false,
        message: b.message.clone(),
        trailer: false,
        versions: false,
        share: None,
    }
}

fn episode_size(form: Form) -> (f32, f32) {
    match form {
        Form::Touch => (touch::EPISODE_WIDTH, touch::EPISODE_HEIGHT),
        Form::Desktop => CAT_STILL,
        Form::Tv => (320.0, 180.0),
    }
}

/// One episode: still with progress bar or watched check, "N. Name" and the quiet line (`EpisodeRow` of the Swift list).
fn episode_node(k: &Kit, device: &Device, e: &EpisodeRow, key: &str) -> Node {
    let lk = &k.lk;
    let (w, h) = episode_size(lk.form);
    let mut img = k
        .art
        .node_blur(
            e.image.as_ref(),
            e.image_blur_hash.as_deref(),
            true,
            &e.id,
            w,
            h,
            lk.corner,
        )
        .paint(Paint::Stroke {
            color: color(color::BORDER_TILE),
            width: 1.0,
            radius: lk.corner,
        });
    if let Some(p) = e.progress.filter(|p| *p > 0.0 && !e.watched) {
        let bar = crate::home::progress_bar(w, lk.corner, p);
        img = img.overlay(bar, Alignment::BOTTOM_LEADING);
    }
    if e.watched {
        let check = k
            .icons
            .node("check", 12.0, true, color(color::TEXT_PRIMARY))
            .frame(Some(22.0), Some(22.0), Alignment::CENTER)
            .background(
                Node::rect(color(color::SCRIM_BUTTON), 11.0),
                Alignment::CENTER,
            )
            .padding(ins(0.0, 0.0, 6.0, 6.0));
        img = img.overlay(check, Alignment::BOTTOM_TRAILING);
    }
    let (name, second) = episode_words(e);
    let tcolor = if e.watched {
        color::TEXT_SECONDARY
    } else {
        color::TEXT_PRIMARY
    };
    let text_w = (k.env.size.w - 2.0 * lk.edge - w - 14.0).max(120.0);
    if lk.form == Form::Tv {
        let mut n = Node::vstack(
            Align::Start,
            Some(10.0),
            vec![
                img,
                txt(k.cx, &name, lk.tile, tcolor, Some(1)).frame(Some(w), None, Alignment::LEADING),
                txt(k.cx, &second, lk.small, color::TEXT_TERTIARY, Some(1)).frame(
                    Some(w),
                    None,
                    Alignment::LEADING,
                ),
            ],
        )
        .key(key)
        .on_tap(Action::from(format!("episode:{}", e.id).as_str()));
        n = n.focusable(focus_id(key), Some(FocusLook::tile(lk.corner)));
        return n;
    }
    if lk.form == Form::Desktop {
        return catalyst_episode_row(k, device, e, key, RowOf::Server);
    }
    let text = Node::vstack(
        Align::Start,
        Some(2.0),
        vec![
            txt(k.cx, &name, weight(lk.body, 15.0, 600), tcolor, Some(2)),
            txt(
                k.cx,
                &second,
                weight(lk.small, 12.0, 400),
                color::TEXT_SECONDARY,
                Some(1),
            ),
        ],
    )
    .frame(Some(text_w), None, Alignment::LEADING);
    Node::hstack(Align::Center, Some(14.0), vec![img, text])
        .padding(ins(8.0, lk.edge, 8.0, lk.edge))
        .frame(None, None, Alignment::LEADING)
        .key(key)
        .on_tap(Action::from(format!("episode:{}", e.id).as_str()))
}

/// The name of a row with its number, and the quiet line under it.
fn episode_words(e: &EpisodeRow) -> (String, String) {
    let name = match e.number {
        Some(n) => format!("{n}. {}", e.title),
        None => e.title.clone(),
    };
    let second = e.remaining.clone().or_else(|| e.runtime.clone());
    (name, second.unwrap_or_default())
}

/// The Catalyst episode list is the iPad's: `readColumn` (700 + the rows' own margin on both sides) with the rows in two
/// columns (`SeriesView.episodeRows`: `Grid`).
pub(crate) const CAT_EPISODE_COLUMN: f32 = 700.0 + 2.0 * crate::desk::EDGE;
/// The grid's `horizontalSpacing: cardGap - 2 * margin`: how far two cells stand apart (below zero they overlap).
const CAT_CELL_GAP: f32 = 32.0 - 2.0 * crate::desk::EDGE;
/// The still of a row (`Theme.episodeWidth` x `episodeHeight`) and the gap to its text (`Spacing.md`).
pub(crate) const CAT_STILL: (f32, f32) = (148.0, 83.0);
/// The width of one cell of the grid on a page `page_w` wide: both columns together are the read column.
fn cat_cell_width(page_w: f32) -> f32 {
    (CAT_EPISODE_COLUMN.min(page_w) - CAT_CELL_GAP) / 2.0
}

/// The detail line of an episode (`EpisodesRow.secondaryText`): the runtime, two spaces on a star of 10 and the rating.
fn episode_detail(k: &Kit, second: &str, rating: Option<&str>) -> Node {
    let word = |s: &str| {
        crate::home::tabular_text(
            k.cx,
            s,
            weight(k.lk.small, 12.0, 400),
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        )
    };
    let Some(rating) = rating else {
        return word(second);
    };
    let star = k
        .icons
        .node("star.fill", 10.0, false, color(color::TEXT_TERTIARY));
    let shown = Node::hstack(Align::Center, Some(3.0), vec![star, word(rating)]);
    if second.is_empty() {
        return shown;
    }
    Node::hstack(Align::Center, Some(6.0), vec![word(second), shown])
}

/// Where a row of the Catalyst list comes from.
#[derive(Clone, Copy)]
enum RowOf {
    /// The server's list: with its picture and the menu.
    Server,
    /// A download of this device while the server gives no list, with the picture saved beside it: it plays
    /// (`SeriesView.episodesHere`) and its file can be removed, everything else would ask the server.
    Device(Option<swiftly_ui::ImageId>),
}

/// One row of the Catalyst list (`EpisodesRowsLayout`): the still 148 x 83, 12 apart the text (title 15 semibold two lines,
/// the detail line and the description 12 very quiet), 14 above and below, the page margin 28 on both sides; the cell is
/// `cat_cell_width` wide. The row carries no buttons, as on the Mac: everything beside playing is in the menu of a right click
/// or of the menu key.
fn catalyst_episode_row(k: &Kit, device: &Device, e: &EpisodeRow, key: &str, of: RowOf) -> Node {
    let lk = &k.lk;
    let (name, second) = episode_words(e);
    let (name, second) = (name.as_str(), second.as_str());
    let (w, h) = CAT_STILL;
    let corner = 16.0;
    let mut still = match of {
        RowOf::Device(Some(saved)) => Node::image(saved, w, h, corner),
        _ => k.art.node_blur(
            e.image.as_ref(),
            e.image_blur_hash.as_deref(),
            true,
            &e.id,
            w,
            h,
            corner,
        ),
    };
    if let Some(p) = e.progress.filter(|p| *p > 0.0 && !e.watched) {
        still = still.overlay(
            crate::home::progress_bar(w, corner, p),
            Alignment::BOTTOM_LEADING,
        );
    }
    if e.watched {
        // `watchedCheckmark`: the check alone says it, the picture keeps its full colour.
        still = still.overlay(
            k.icons
                .node("check", 11.0, true, color(color::TEXT_PRIMARY))
                .frame(Some(18.0), Some(18.0), Alignment::CENTER)
                .background(
                    Node::rect(rgba(color::SURFACE_BASE, 0.78), 9.0),
                    Alignment::CENTER,
                )
                .padding(ins(5.0, 0.0, 0.0, 5.0)),
            Alignment::TOP_TRAILING,
        );
    }
    if device.done.contains(&e.id) {
        // Downloaded: a small round arrow in the picture's corner, so the list shows which episodes are on the device.
        still = still.overlay(
            k.icons
                .node("arrow-circle-down.fill", 16.0, false, Color::WHITE)
                .padding(ins(0.0, 0.0, 6.0, 6.0)),
            Alignment::BOTTOM_TRAILING,
        );
    }
    // Without a file on the server, or offline without one on this device: nothing to play, so no click and no menu.
    let away = device.out_of_reach(&e.id);
    let rests = e.missing || away;
    let cell = cat_cell_width(k.env.size.w);
    let text_w = (cell - 2.0 * lk.edge - w - 12.0).max(60.0);
    let mut lines = vec![
        txt_onest(
            k.cx,
            name,
            weight(lk.body, 15.0, 600),
            if e.watched {
                color::TEXT_SECONDARY
            } else {
                color::TEXT_PRIMARY
            },
            Some(2),
        )
        .frame(Some(text_w), None, Alignment::LEADING),
    ];
    if !second.is_empty() || e.rating.is_some() {
        lines.push(episode_detail(k, second, e.rating.as_deref()).frame(
            Some(text_w),
            None,
            Alignment::LEADING,
        ));
    }
    if let Some(o) = e.overview.as_deref().filter(|o| !o.is_empty()) {
        lines.push(
            txt_onest(
                k.cx,
                o,
                weight(lk.small, 12.0, 400),
                color::TEXT_TERTIARY,
                Some(2),
            )
            .frame(Some(text_w), None, Alignment::LEADING),
        );
    }
    let text = Node::vstack(Align::Start, Some(SPACE_XS), lines);
    let row = Node::hstack(Align::Start, Some(12.0), vec![still, text])
        .padding(ins(14.0, lk.edge, 14.0, lk.edge))
        .frame(Some(cell), None, Alignment::TOP_LEADING)
        .key(key);
    if rests {
        // A placeholder the server knows without a file is dimmed to 0.55, one out of reach offline to 0.45.
        let missing = if e.missing { 0.55 } else { 1.0 };
        let share = if away { 0.45 * missing } else { missing };
        return row.opacity(share, swiftly_ui::Motion::Instant);
    }
    let row = row
        .on_tap(Action::from(format!("episode:{}", e.id).as_str()))
        .on_secondary(Action::from(format!("tilemenu:{}", e.id).as_str()));
    let row = match episode_value(device, e) {
        Some(v) => row.a11y(
            swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Button, "")
                .merged()
                .with_value(v),
        ),
        None => row,
    };
    crate::forms::row_wash(row)
        .hoverable()
        .press_style(swiftly_ui::interact::PressStyle::Row)
        .focusable(focus_id(key), Some(FocusLook::tile(12.0)))
}

/// What a screen reader says after an episode's words (the row's `accessibilityValue` in `EpisodesRow`): watched or how far, and
/// "geladen" for one on this device. The marks on the picture carry no words of their own.
fn episode_value(device: &Device, e: &EpisodeRow) -> Option<String> {
    let seen = if e.watched {
        Some(swiftly_l10n::t("Gesehen"))
    } else {
        // Only from one percent: "zero percent watched" tells nothing.
        e.progress
            .map(|p| (p * 100.0) as i64)
            .filter(|n| *n >= 1)
            .map(|n| swiftly_l10n::t_args("%lld Prozent gesehen", &[swiftly_l10n::Arg::Int(n)]))
    };
    let here = device
        .done
        .contains(&e.id)
        .then(|| swiftly_l10n::t("geladen"));
    let said: Vec<String> = seen.into_iter().chain(here).collect();
    (!said.is_empty()).then(|| said.join(", "))
}

/// `DisturbHint` under the tabs: 40 below them (`statusInlineTop`), centred on `width` points.
fn tab_hint(k: &Kit, retry: &str, width: f32) -> Node {
    disturb_hint(k, retry, width).padding(ins(40.0, 0.0, 0.0, 0.0))
}

/// The hint, and under it the episodes that lie on this device: a downloaded one always plays, also when the server is away.
fn hint_and_here(k: &Kit, d: &Data, retry: &str, width: f32) -> Node {
    let hint = tab_hint(k, retry, width);
    if d.here.is_empty() {
        return hint;
    }
    k.cx.kept.borrow_mut().begin_build();
    let px = |v: f32| (v * k.env.scale).round().max(1.0) as u32;
    let space = (px(CAT_STILL.0), px(CAT_STILL.1));
    let rows = d.here.iter().enumerate().map(|(i, e)| {
        let of = RowOf::Device(d.device.picture(k.cx, &e.id, space));
        catalyst_episode_row(k, &d.device, e, &format!("here:{i}"), of)
    });
    let mut kids = vec![hint];
    kids.extend(row_pairs(k, rows.collect(), "here-pair"));
    Node::vstack(Align::Start, Some(0.0), kids)
}

/// Catalyst: two columns of rows (`Grid`, `CAT_CELL_GAP` between them), no gap between the rows
/// (each carries its own 14 above and below).
fn row_pairs(k: &Kit, rows: Vec<Node>, name: &str) -> Vec<Node> {
    let cell = cat_cell_width(k.env.size.w);
    let mut it = rows.into_iter();
    let mut pairs = Vec::new();
    while let Some(first) = it.next() {
        let mut pair = vec![first.frame(Some(cell + CAT_CELL_GAP), None, Alignment::TOP_LEADING)];
        pair.extend(it.next());
        // The rows the link brings fade in, and the link glides under them (`withAnimation(Theme.reveal)`).
        let at = pairs.len();
        pairs.push(
            Node::hstack(Align::Start, Some(0.0), pair).listed(format!("{name}:{at}").as_str()),
        );
    }
    pairs
}

/// The rows of the finished downloads of `series`, of the season `season` when one is picked.
fn rows_here(device: &Device, series: &str, season: Option<i64>) -> Vec<EpisodeRow> {
    swiftly_downloads::DownloadRules::episodes_here(&device.loaded, series, season)
        .into_iter()
        .map(|e| EpisodeRow {
            id: e.id.clone(),
            number: e.episode,
            title: e.title.clone(),
            code: None,
            overview: None,
            rating: None,
            runtime: e.runtime_ticks.filter(|t| *t >= 600_000_000).map(|t| {
                swiftly_vm::minutes_text(swiftly_l10n::current_locale(), t as f64 / 10_000_000.0)
            }),
            remaining: None,
            progress: e
                .point_ticks
                .zip(e.runtime_ticks)
                .filter(|(at, all)| *at > 0 && *all > 0)
                .map(|(at, all)| (at as f32 / all as f32).min(1.0)),
            watched: e.watched,
            image: None,
            image_blur_hash: None,
            missing: false,
        })
        .collect()
}

/// A row of the list while the season loads (`EpisodesPlaceholder`): the still and the bars of a title and a detail line, each
/// `Spacing.xs` thinner above and below than the line it stands for.
fn episode_placeholder(k: &Kit) -> Node {
    let bar = |s: &str, size: f32, bold: u16| {
        let style = swiftly_text::TextStyle::from(weight(k.lk.body, size, bold)).onest();
        let line =
            k.cx.measure_text(s, &style, Some(1), swiftly_layout::Proposal::NIL);
        crate::home::load_field(line.w, line.h - 2.0 * SPACE_XS, 3.0).frame(
            Some(line.w),
            Some(line.h),
            Alignment::CENTER,
        )
    };
    let bars = vec![bar("10. Folgentitel", 15.0, 600), bar("45 min", 12.0, 400)];
    Node::hstack(
        Align::Start,
        Some(SPACE_MD),
        vec![
            crate::home::load_field(CAT_STILL.0, CAT_STILL.1, k.lk.corner),
            Node::vstack(Align::Start, Some(SPACE_XS), bars),
        ],
    )
    .padding(ins(14.0, k.lk.edge, 14.0, k.lk.edge))
}

fn episodes_section(k: &Kit, d: &Data) -> Node {
    let lk = &k.lk;
    let (w, h) = episode_size(lk.form);
    let ep = &d.episodes;
    // What stands in place of the rows is centred on their column.
    let column = CAT_EPISODE_COLUMN.min(k.env.size.w);
    // The seasons failed and there are no rows: the hint retries the whole load.
    if lk.form == Form::Desktop && d.seasons.disturbed && d.seasons.seasons.is_empty() {
        return hint_and_here(k, d, "retry-seasons", column);
    }
    match ep.status {
        EpisodesStatus::Loading if lk.form == Form::Desktop => {
            let rows = (0..4).map(|_| episode_placeholder(k)).collect();
            Node::vstack(Align::Start, Some(0.0), rows)
        }
        EpisodesStatus::Loading => {
            let rows: Vec<Node> = (0..4)
                .map(|_| {
                    Node::rect(color(color::SURFACE_CONTROL), lk.corner)
                        .frame(Some(w), Some(h), Alignment::CENTER)
                        .padding(ins(8.0, lk.edge, 8.0, lk.edge))
                })
                .collect();
            Node::vstack(Align::Start, Some(0.0), rows)
        }
        EpisodesStatus::Empty if lk.form == Form::Desktop => crate::home::status_line(
            k.cx,
            // Without seasons "Keine Folgen", with them the season is empty.
            if d.seasons.seasons.is_empty() {
                swiftly_l10n::tr("Keine Folgen")
            } else {
                swiftly_l10n::tr("Keine Folgen in dieser Staffel")
            },
            column,
        ),
        EpisodesStatus::Empty => txt(
            k.cx,
            swiftly_l10n::tr("Keine Folgen in dieser Staffel"),
            lk.body,
            color::TEXT_SECONDARY,
            Some(1),
        )
        .padding(ins(24.0, lk.edge, 24.0, lk.edge)),
        EpisodesStatus::Disturbed if lk.form == Form::Desktop => {
            hint_and_here(k, d, "retry-episodes", column)
        }
        EpisodesStatus::Disturbed => {
            let (title, text) =
                crate::net::page_trouble(swiftly_l10n::tr("Die Folgen kommen gerade nicht an."));
            status_card(
                k,
                "hard-drive-x",
                &title,
                &text,
                swiftly_l10n::tr("Erneut versuchen"),
                "retry-episodes",
            )
            .frame(None, Some(300.0), Alignment::CENTER)
        }
        EpisodesStatus::Ready => {
            if lk.form == Form::Tv {
                let kids: Vec<Node> = ep
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, e)| episode_node(k, &d.device, e, &format!("ep:{i}")))
                    .collect();
                let strip = Node::hstack(Align::Start, Some(lk.tile_gap), kids).padding(ins(
                    swiftly_ui::tuning::FOCUS_HEADROOM_PT,
                    lk.edge,
                    swiftly_ui::tuning::FOCUS_HEADROOM_PT,
                    lk.edge,
                ));
                Node::scroll(Axis::Horizontal, None, strip)
                    .frame(
                        None,
                        Some(h + 90.0 + 2.0 * swiftly_ui::tuning::FOCUS_HEADROOM_PT),
                        Alignment::TOP_LEADING,
                    )
                    .focus_scope(swiftly_ui::ScopeSpec::section(focus_id("episodes")))
            } else {
                let rows: Vec<Node> = ep
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, e)| episode_node(k, &d.device, e, &format!("ep:{i}")))
                    .collect();
                if lk.form == Form::Desktop {
                    let mut pairs = Vec::new();
                    if d.device.offline {
                        let words = txt_onest(
                            k.cx,
                            swiftly_l10n::tr(
                                "Du bist offline. Abspielen geht nur mit geladenen Folgen.",
                            ),
                            weight(lk.small, 13.0, 400),
                            color::TEXT_SECONDARY,
                            None,
                        );
                        pairs.push(
                            Node::vstack(Align::Start, Some(0.0), vec![words])
                                .padding(ins(0.0, lk.edge, SPACE_SM, lk.edge))
                                .listed("episodes-offline"),
                        );
                    }
                    pairs.extend(row_pairs(k, rows, "episode-pair"));
                    if ep.more_available {
                        let more = txt_onest(
                            k.cx,
                            swiftly_l10n::tr("Weitere Folgen anzeigen"),
                            weight(lk.body, 15.0, 600),
                            crate::look_glow::accent(),
                            Some(1),
                        )
                        // `MoreEpisodesLink`: the word in the middle of the column, 56 high.
                        .frame(Some(column), Some(56.0), Alignment::CENTER)
                        .key("more-episodes")
                        .on_tap(Action::from("more-episodes"))
                        .press_style(swiftly_ui::interact::PressStyle::Button);
                        pairs.push(
                            Node::vstack(Align::Start, Some(0.0), vec![more])
                                .listed("episodes-more"),
                        );
                    }
                    return Node::vstack(Align::Start, Some(0.0), pairs).key("episode-pairs");
                }
                Node::vstack(Align::Start, Some(0.0), rows)
            }
        }
    }
}

/// The page tabs (`PageTab`): the first is the season name with a chevron, then Besetzung, Ähnliches, Extras.
/// Design name: PageTab
fn tabs(k: &Kit, d: &Data, sx: &UiState) -> Node {
    let mut labels: Vec<(String, bool)> = vec![(
        d.seasons
            .seasons
            .iter()
            .find(|s| Some(&s.id) == d.seasons.selected.as_ref())
            .map_or_else(
                // `SeriesView.swift:168`: with seasons but none chosen yet the tab reads "Staffel", without seasons "Folgen".
                || {
                    if d.seasons.seasons.is_empty() {
                        swiftly_l10n::tr("Folgen").to_owned()
                    } else {
                        swiftly_l10n::tr("Staffel").to_owned()
                    }
                },
                |s| s.name.clone(),
            ),
        // The core's rule (`chevron`): decided from facts that are there in frame 1, the same on every platform.
        d.seasons.chevron,
    )];
    labels.push((swiftly_l10n::tr("Besetzung").into(), false));
    labels.push((swiftly_l10n::tr("Ähnliches").into(), false));
    // Extras stands in the row from frame 1: a quiet, invisible word while the extras are unknown or none, so the tab
    // row never changes when they arrive (the word lights up in place).
    let extras = !d.more.extras.is_empty();
    labels.push((swiftly_l10n::tr("Extras").into(), false));
    tab_row(k, &labels, !extras, sx, sx.menu.boxed().is_some())
}

/// The row itself, shared with the Seerr title page (`SwiftlyPageTabs`): the words with their chevron, the last one invisible
/// while `last_hidden`; `open` turns the chevron up.
pub(crate) fn tab_row(
    k: &Kit,
    labels: &[(String, bool)],
    last_hidden: bool,
    sx: &UiState,
    open: bool,
) -> Node {
    let lk = &k.lk;
    let mac = lk.form == Form::Desktop;
    let size = if lk.form == Form::Tv {
        34.0
    } else if mac {
        15.0
    } else {
        17.0
    };
    let mut tabs = Vec::new();
    let kids: Vec<Node> = labels
        .iter()
        .enumerate()
        .filter_map(|(i, (s, chevron))| {
            let on = usize::from(sx.tab) == i;
            let hidden = last_hidden && i + 1 == labels.len();
            let c = if on {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_SECONDARY
            };
            // The tab is as wide as its word, the chevron and the gap: a long season name ("Staffel 13") must never be
            // squeezed into what the row proposes for the half of the pair (`fixedSize`).
            // A season name longer than 320 pt (a custom name) is cut with an ellipsis, so the row of tabs never runs out of the window.
            // `Theme.listTitle` is `Font.app(15, semibold)`: Inter without tracking (the rail's -0.4 is the heading's, not the tab's).
            // Reference is now Catalyst build 61: `SwiftlyPageTabs` sets `labelButton` through the `.app` typeface (Onest on
            // Catalyst, no tracking): "Staffel 2" read 3 pt short in Inter.
            // `labelButton` carries tracking 0.14 (`Tokens.generated.swift`): "Ähnliches" starts 1.5 pt and "Extras" 3 pt
            // further right on Catalyst build 61 than with none.
            let style = swiftly_design::TextStyle {
                tracking: if mac { 0.14 } else { lk.rail.tracking },
                ..weight(lk.rail, size, 600)
            };
            let family = |st: swiftly_text::TextStyle| if mac { st.onest() } else { st };
            let natural =
                k.cx.measure_text(
                    s,
                    &family(swiftly_text::TextStyle::from(style)),
                    Some(1),
                    swiftly_layout::Proposal::NIL,
                )
                .w;
            let word = if mac {
                crate::detail_screen::txt_onest(k.cx, s, style, c, Some(1))
            } else {
                txt(k.cx, s, style, c, Some(1))
            };
            let word = if natural > 320.0 {
                word.frame(Some(320.0), None, Alignment::LEADING)
            } else {
                word.fixed_size(true, false)
            };
            let mut row = vec![word];
            if *chevron {
                // Mac: the chevron points up while the season list is open (`chevronOpen`).
                let name = if !mac {
                    "caret-right"
                } else if open {
                    "caret-up"
                } else {
                    "caret-down"
                };
                row.push(
                    k.icons
                        .node(name, if mac { 12.0 } else { size * 0.7 }, true, color(c)),
                );
            }
            let key = format!("tab:{i}");
            // `tabChevronGap` 5 plus the glyph's own side room: the tab stood 5 px short of the reference (Staffel 2 underline 134 vs 139).
            let mut n = Node::hstack(Align::Center, Some(if mac { 6.8 } else { 4.0 }), row).frame(
                None,
                Some(if mac { 18.0 } else { 44.0 }),
                Alignment::CENTER,
            );
            if mac {
                tabs.push(crate::forms::Tab {
                    key,
                    label: s.clone(),
                    // The word's own line (18) over 12 of air then the line, as the Mac's `Text` + `.padding(.bottom, md)`; the
                    // 6 above keep the word where the 26 high row held it (measured against the Mac picture).
                    face: n.padding(ins(6.0, 0.0, 12.0, 0.0)),
                    w: natural.min(320.0) + if *chevron { 6.8 + 12.0 } else { 0.0 },
                    shown: !hidden,
                });
                return None;
            }
            if hidden {
                return Some(n.opacity(0.0, swiftly_ui::Motion::Instant));
            }
            n = n.key(key.as_str()).on_tap(Action::from(key.as_str()));
            if lk.form == Form::Tv {
                n = n.focusable(focus_id(key.as_str()), Some(FocusLook::tile(12.0)));
            }
            Some(n)
        })
        .collect();
    if mac {
        let row = crate::forms::tab_line(tabs, Some(usize::from(sx.tab)));
        // The hairline runs under the whole tab row, 820 wide from the 36 margin.
        let line = Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(
            None,
            Some(1.0),
            Alignment::CENTER,
        );
        return Node::vstack(
            Align::Start,
            Some(0.0),
            vec![row, wide(line, Alignment::CENTER)],
        )
        // Catalyst `SwiftlyPageTabs`: the hairline runs under the whole row, margin to margin.
        .frame(
            Some((k.env.size.w - 2.0 * lk.edge).max(0.0)),
            None,
            Alignment::TOP_LEADING,
        )
        .padding(ins(0.0, lk.edge, 0.0, 0.0));
    }
    Node::hstack(
        Align::Center,
        Some(if lk.form == Form::Tv { 48.0 } else { 28.0 }),
        kids,
    )
    .padding(ins(0.0, lk.edge, 0.0, lk.edge))
}

/// What stands in one place in turn, under `key`: the old one fades out while the new one fades in with `motion`. What is
/// there from the start does not fade.
pub(crate) fn in_turn(content: Node, key: &str, motion: Motion) -> Node {
    Node::vstack(Align::Start, Some(0.0), vec![content])
        .appear_from(1.0, 0.0)
        .exit_to(1.0, 0.0)
        .opacity(1.0, motion)
        .with_parent()
        .key(key)
}

/// What a tab shows starts `Spacing.page` under the line of the tabs (the episodes bring their own room).
const TAB_TOP: f32 = 20.0;

fn page(d: &Data, sx: &UiState, env: &Env, cx: &Cx, art: &Art, icons: &Icons) -> Node {
    let k = Kit {
        cx,
        env,
        lk: look(env),
        art,
        icons,
        hold_mood: d.hold_mood,
    };
    let lk = &k.lk;
    let head = Head {
        more_open: sx.more_active(),
        ..d.head.clone()
    };
    let h = &head;
    let bottom_pad = match lk.form {
        Form::Touch => 32.0 + env.safe.bottom,
        Form::Desktop => 40.0,
        Form::Tv => 48.0,
    };
    let head = match lk.form {
        Form::Touch => vec![hero(&k, h, vec![]), body_touch(&k, h, sx.overview_open)],
        // Mac `SeriesView`: a normal flow. The head is as tall as its content (title, buttons, description, directors) and
        // the tab row follows it 34 pt below; a fixed head height let the tabs lie over the description and its "Mehr".
        // The panels that open under the button row take their place from `DETAIL_RAIL_BOTTOM`, not from the head.
        Form::Desktop => vec![hero(&k, h, hero_buttons(&k, h, sx.overview_open))],
        Form::Tv => vec![hero(&k, h, hero_buttons(&k, h, false))],
    };
    let section = match sx.tab {
        // A picked season (`SeriesView.selectSeason`: `withAnimation(Theme.reveal)`).
        0 => in_turn(
            episodes_section(&k, d),
            &format!("season-pick:{}", d.season_pick),
            feel::reveal(),
        ),
        1 => {
            if !d.more.cast.is_empty() {
                if lk.form == Form::Desktop {
                    cast_grid(&k, &d.more.cast).padding(ins(TAB_TOP, 0.0, 0.0, 0.0))
                } else {
                    cast_rail(&k, &d.more.cast)
                }
            } else if lk.form != Form::Desktop {
                Node::fixed(0.0, 0.0)
            } else if d.more.similar_loads {
                cast_grid_slot(&k).padding(ins(TAB_TOP, 0.0, 0.0, 0.0))
            } else {
                crate::home::status_line(
                    cx,
                    swiftly_l10n::tr("Keine Besetzung hinterlegt."),
                    env.size.w,
                )
            }
        }
        3 if !d.more.extras.is_empty() && lk.form == Form::Desktop => {
            // The row brings 12 of the 20 over its pictures along (its room for the hover).
            extras_row(&k, &d.more.extras).padding(ins(TAB_TOP - 12.0, 0.0, 0.0, 0.0))
        }
        3 if !d.more.extras.is_empty() => tile_rail(
            &k,
            "extras",
            swiftly_l10n::tr("Extras"),
            &d.more.extras,
            true,
        ),
        _ if lk.form == Form::Desktop && !(d.more.similar.is_empty() && d.missing.is_empty()) => {
            // The library's grid (`Theme.columns`): flexible tiles 12 apart, the rows 32.
            let (m, g) = crate::pages_screen::page_grid(&k);
            // Own titles first, then the ones Seerr could fetch.
            let own = d.more.similar.iter().enumerate();
            let missing = d.missing.iter().enumerate();
            let size = swiftly_layout::Size::new(g.w, g.h);
            let mut tiles = own
                .map(|(i, t)| sized_tile(&k, t, &format!("similar:{i}"), false, size))
                .chain(missing.map(|(i, t)| {
                    crate::pages_screen::seerr_views::seerr_tile_card_w(
                        &k,
                        t,
                        &format!("missing:{i}"),
                        g.w,
                    )
                }));
            let mut rows: Vec<Node> = Vec::new();
            loop {
                let row: Vec<Node> = tiles.by_ref().take(g.columns).collect();
                if row.is_empty() {
                    break;
                }
                rows.push(Node::hstack(Align::Start, Some(g.gap), row));
            }
            Node::vstack(Align::Start, Some(m.row_gap), rows)
                .padding(ins(TAB_TOP, lk.edge, 0.0, 0.0))
        }
        _ if lk.form == Form::Desktop => {
            if d.more.similar_failed {
                tab_hint(&k, "retry-similar", env.size.w)
            } else if d.more.similar_loads {
                let (m, g) = crate::pages_screen::page_grid(&k);
                crate::browse::grid_placeholder(&m, &g, 1).padding(ins(TAB_TOP, lk.edge, 0.0, 0.0))
            } else {
                crate::home::status_line(
                    cx,
                    swiftly_l10n::tr("Nichts Ähnliches gefunden."),
                    env.size.w,
                )
            }
        }
        _ => {
            if d.more.similar.is_empty() {
                let s = if d.more.similar_failed {
                    swiftly_l10n::tr("Das ging schief. Der Server antwortet nicht.")
                } else {
                    swiftly_l10n::tr("Nichts Ähnliches gefunden.")
                };
                txt(cx, s, lk.body, color::TEXT_SECONDARY, Some(2))
                    .padding(ins(0.0, lk.edge, 0.0, lk.edge))
            } else {
                tile_rail(
                    &k,
                    "similar",
                    swiftly_l10n::tr("Ähnliche Titel"),
                    &d.more.similar,
                    false,
                )
            }
        }
    };
    // The content of the tabs (`.animation(Theme.sectionSwitch, value: tab)`).
    let section = in_turn(section, &format!("tab-content:{}", sx.tab), feel::section());
    let mut kids = head;
    if lk.form == Form::Desktop {
        // Catalyst `SeriesPageFrame`: the head block (8 under the action row, `xl` 24 over the tab row), the tabs, the content
        // right under the tab line, then the watchers' strip as the frame's foot (`sm` above it).
        // The foot glides to its new place when what stands over it changes: with the tab (`Theme.sectionSwitch`), with a
        // season and with more episodes (`Theme.reveal`). The section and the empty node behind it say that it changed.
        let picked = sx.watcher.as_deref();
        let motion = if sx.tab_turned {
            feel::section()
        } else {
            feel::reveal()
        };
        let list = format!("section-list:{}:{}", d.season_pick, d.episodes.rows.len());
        let mut block = vec![
            tabs(&k, d, sx),
            section.glides(motion),
            Node::fixed(0.0, 0.0).glides(motion).key(list.as_str()),
        ];
        if !d.more.watchers.is_empty() {
            block.push(
                crate::detail_screen::watchers_rail(&k, &d.more.watchers, picked)
                    .padding(ins(SPACE_SM, 0.0, 0.0, 0.0))
                    .glides(motion)
                    .key("section-foot"),
            );
        }
        kids.push(Node::vstack(Align::Start, Some(0.0), block).padding(ins(
            SPACE_SM + SPACE_XL - 4.5,
            0.0,
            0.0,
            0.0,
        )));
    } else {
        let (gap, top) = (12.0, 22.0);
        kids.push(
            Node::vstack(Align::Start, Some(gap), vec![tabs(&k, d, sx), section])
                .padding(ins(top, 0.0, 0.0, 0.0)),
        );
        if lk.form != Form::Touch && !d.more.watchers.is_empty() {
            // `WatchersRow`: after the tab content, so its late answer moves nothing above it.
            kids.push(
                crate::detail_screen::watchers_rail(&k, &d.more.watchers, None)
                    .padding(ins(34.0, 0.0, 0.0, 0.0)),
            );
        }
    }
    let mut column = wide(
        Node::vstack(Align::Start, Some(0.0), kids).padding(ins(0.0, 0.0, bottom_pad, 0.0)),
        Alignment::TOP_LEADING,
    );
    let tones = if d.hold_mood {
        crate::detail_screen::HeadGlow::default()
    } else {
        k.art.glow_for_head(h)
    };
    if lk.form == Form::Touch && !tones.is_empty() {
        // The mood-colour backdrop of the title pages (`StretchedMood` over `since + 1300`), as on the Detail page.
        let since = if lk.pad { 420.0 } else { 350.0 };
        let total = since + swiftly_images::mood::RUN_OUT as f32;
        column = column.background(
            mood_strips(&tones, since, (0.0, total), 0.0, env.size.w, |_| 1.0, false),
            Alignment::TOP_LEADING,
        );
    }
    if lk.form == Form::Desktop && !tones.is_empty() {
        let total = HERO_DESKTOP + swiftly_images::mood::RUN_OUT as f32;
        column = column.background(
            mood_strips(
                &tones,
                HERO_DESKTOP,
                (0.0, total),
                0.0,
                env.size.w,
                |_| 1.0,
                true,
            ),
            Alignment::TOP_LEADING,
        );
    }
    let scroll = Node::scroll(Axis::Vertical, None, column).key("series-scroll");
    let mut page = fill_frame(scroll, Alignment::TOP_LEADING)
        .driven_by(Rc::new(sx.title_content.clone()))
        .overlay(
            crate::detail_screen::title_top_bar(&k, h, d.hold_mood, sx),
            Alignment::TOP,
        );
    let menu = match sx.menu.boxed() {
        // "Staffel wählen" (the other box is "Mehr"): with Seerr its rows say how a season stands.
        Some(menu) => Some(crate::load_panel::menu_sheet_faced(
            cx,
            env,
            &menu,
            &|action| {
                d.picker
                    .iter()
                    .find(|r| action == Action::from(format!("seerr:{}", r.number).as_str()))
                    .map(|r| crate::pages_screen::seerr_views::season_face(&k, r))
            },
        )),
        None => crate::desk::menu_over(&sx.menu, cx, env),
    };
    if lk.form == Form::Desktop {
        page = page.overlay(crate::detail_screen::message_toast(cx, h), Alignment::TOP);
    }
    page = crate::desk::over(page, menu, Alignment::TOP_LEADING);
    let request = d.request.as_ref().map(|s| {
        let place = crate::pages_screen::seerr_views::SheetPlace {
            at: sx.sheet_at,
            pick: sx.sheet_pick,
        };
        crate::pages_screen::seerr_views::request_sheet(&k, s, place)
    });
    page = crate::desk::over(page, request, Alignment::TOP_LEADING);
    let sheet = match sx.sheet {
        1 => {
            let rows: Vec<(String, bool)> = d.menu.iter().map(|s| (s.clone(), false)).collect();
            Some(sheet(&k, &h.title, &rows, "menu"))
        }
        3 => {
            let rows: Vec<(String, bool)> = d
                .seasons
                .seasons
                .iter()
                .map(|s| (s.name.clone(), Some(&s.id) == d.seasons.selected.as_ref()))
                .collect();
            Some(sheet(
                &k,
                swiftly_l10n::tr("Staffel wählen"),
                &rows,
                "season",
            ))
        }
        _ => None,
    };
    page = crate::desk::over(page, sheet, Alignment::CENTER);
    let _ = (resume_info, tv::BUTTON_HEIGHT);
    title_ground(page, sx)
}

/// The same series at Seerr (`SeerrTitleFlow`): its seasons for "Staffel wählen" and the request sheet.
struct SeerrSide {
    desk: crate::seerr_desk::Desk,
    title: Arc<crate::seerr_desk::Title>,
    /// The seasons of the library, as last told.
    numbers: Vec<i64>,
    /// The request sheet was opened and has not closed yet.
    asking: bool,
    /// The count of answers the sheet last drew.
    seen: u64,
    /// Seerr's similar titles that are not on the server, and the count of answers they were read at.
    missing: Arc<Vec<swiftly_vm::SeerrTileCard>>,
    listed: Option<u64>,
}

impl SeerrSide {
    /// The open sheet still waits for an answer, or has not drawn the last one.
    fn waits(&self) -> bool {
        self.asking && (self.desk.busy() || self.desk.changed() != self.seen)
    }

    /// Seerr's similar titles are still on their way, or came and are not read yet.
    fn fills(&self) -> bool {
        self.desk.busy() || self.listed != Some(self.desk.changed())
    }
}

/// The answer "Entfernen" to the question behind "Download entfernen".
const UNLOAD_GO: &str = "unload.go";

/// The Series screen: a UI over a `SeriesVm`, pushed from a poster of a list.
pub struct SeriesScreen {
    host: Pushed<Data>,
    vm: SeriesVm<AppTransport>,
    log: Vec<String>,
    play_req: Option<crate::live_play::PlayRequest>,
    /// "Laden" was chosen: the button rect the season sheet grows out of (once, see `take_download`).
    download_req: Option<Option<swiftly_layout::Rect>>,
    person_req: Option<crate::pages_screen::PersonTap>,
    /// The similar tile that was tapped (the Mac's `navigator.openIt(.title)`), once.
    tile_req: Option<swiftly_vm::Tile>,
    /// The similar title only Seerr knows that was tapped, once.
    seerr_req: Option<swiftly_seerr::models::SeerrHit>,
    message_since: Option<f64>,
    /// Trailer links the core wants opened in the browser, taken by the app.
    web_req: Vec<String>,
    /// The versions the open version menu lists (a pick is looked up here).
    versions: Vec<swiftly_vm::VersionOption>,
    /// The More menu as the core lists it.
    menu: Vec<swiftly_vm::MenuEntry>,
    /// The series at Seerr, once its TMDB id is known and Seerr is connected.
    seerr: Option<SeerrSide>,
    /// Which title Seerr was asked about, and with which connection.
    seerr_asked: crate::seerr_desk::Asked,
    /// Seerr's seasons as the open list shows them.
    picker: Vec<SeerrSeasonRowInfo>,
    /// What of the series lies on this device, and the count of the downloads it was read at.
    device: Arc<Device>,
    device_seen: Option<u64>,
    /// The options last sent to the core.
    sent_options: Option<swiftly_vm::SeriesOptions>,
    /// The tile whose menu is open (a similar or extra tile, or an episode).
    tile_id: Option<String>,
    /// The entries that menu shows: a pick means the row that was read, also when the server came back meanwhile.
    tile_entries: Vec<crate::tile_menu::Entry>,
    /// "Abspielen auf \u{2026}" and "Gemeinsam schauen" of the tile menu, for the host (`take_requests`).
    requests: Vec<swiftly_vm::TileRequest>,
    /// The list changes already reloaded for (`desk::list_changes`, the Mac's `pagesRefresh`).
    seen_changes: u64,
    /// Asks a silent server again (F-433).
    wait: crate::library_screen::TitleWait,
    /// The season the episode really belongs to, waiting for the seasons to be loaded; `true` once the reader
    /// picked a season themselves (then the fresh one never overrides it).
    fresh_season: Option<(Option<String>, Option<i64>)>,
    picked_season: bool,
    /// Counts the other seasons the reader picked (`Data::season_pick`).
    season_pick: u32,
    /// "Zufällig abspielen": the episodes on their way.
    shuffle: Option<ShuffleRead>,
    art: Rc<Art>,
    /// Whether the tone was there at the first refresh, and whether the push has settled once.
    first_tone: Option<bool>,
    settled_once: bool,
}

impl SeriesScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.host.a11y_nodes()
    }

    /// A series screen for `env` over a scripted server in `scenario`; the list is in front until [`Self::open`].
    pub fn new(env: Env, cx: Cx, scenario: Scenario) -> SeriesScreen {
        Self::with_root(env, cx, scenario, false)
    }

    /// A series screen for the app: the root page is transparent (see `DetailScreen::overlay`).
    pub fn overlay(env: Env, cx: Cx, scenario: Scenario) -> SeriesScreen {
        Self::with_root(env, cx, scenario, true)
    }

    fn with_root(env: Env, cx: Cx, scenario: Scenario, bare: bool) -> SeriesScreen {
        let _all = crate::stats::span("series: with_root");
        let t = crate::stats::span("series: series_vm");
        let vm = title_data::series_vm(scenario);
        drop(t);
        let t = crate::stats::span("series: Art+Icons");
        let art = Rc::new(Art::new(&cx));
        let icons = Icons::new(&cx, env.scale);
        drop(t);
        let art2 = Rc::clone(&art);
        let art3 = Rc::clone(&art);
        let t = crate::stats::span("series: data");
        let data = Self::data(&vm, &[], &art);
        drop(t);
        let t = crate::stats::span("series: Pushed::new");
        let host = Pushed::new(
            env,
            cx,
            data,
            Rc::clone(&art),
            bare,
            move |d, sx, env, cx| page(d, sx, env, cx, &art2, &icons),
        )
        .for_title(bare);
        drop(t);
        let mut s = SeriesScreen {
            host,
            vm,
            log: Vec::new(),
            play_req: None,
            download_req: None,
            person_req: None,
            tile_req: None,
            seerr_req: None,
            message_since: None,
            web_req: Vec::new(),
            versions: Vec::new(),
            menu: Vec::new(),
            seerr: None,
            seerr_asked: crate::seerr_desk::Asked::default(),
            picker: Vec::new(),
            device: Arc::default(),
            device_seen: None,
            sent_options: crate::live::current().map(|w| title_data::live_series_options(&w)),
            tile_id: None,
            tile_entries: Vec::new(),
            requests: Vec::new(),
            seen_changes: crate::desk::list_changes(),
            wait: crate::library_screen::TitleWait::new(crate::net::server_returns()),
            fresh_season: None,
            picked_season: false,
            season_pick: 0,
            shuffle: None,
            art: art3,
            first_tone: None,
            settled_once: false,
        };
        let t = crate::stats::span("series: first refresh");
        s.refresh();
        drop(t);
        s
    }

    fn data(vm: &SeriesVm<AppTransport>, menu: &[swiftly_vm::MenuEntry], art: &Art) -> Data {
        let _all = crate::stats::span("series: Self::data");
        let t = crate::stats::span("data: button+directors+head");
        let mut head = head_of(&vm.button(), vm.directors(), load_offered());
        drop(t);
        let t = crate::stats::span("data: versions_next");
        head.versions = vm.versions_next().len() >= 2;
        head.share = vm
            .item_json(None)
            .as_deref()
            .and_then(crate::detail_screen::share_link);
        drop(t);
        let t = crate::stats::span("data: glow_for_head");
        let tones = !art.glow_for_head(&head).is_empty();
        drop(t);
        let t = crate::stats::span("data: seasons");
        let seasons = vm.seasons();
        drop(t);
        let t = crate::stats::span("data: episodes");
        let episodes = vm.episodes();
        drop(t);
        let t = crate::stats::span("data: more");
        let more = vm.more();
        drop(t);
        Data {
            head,
            picker: Vec::new(),
            request: None,
            missing: Arc::default(),
            seasons,
            episodes,
            season_pick: 0,
            more,
            device: Arc::default(),
            here: Vec::new(),
            menu: menu.iter().map(|e| e.text.clone()).collect(),
            tones,
            hold_mood: false,
        }
    }

    fn refresh(&mut self) {
        self.update_data();
        self.host.sync();
    }

    /// Reads the view model into the page's data; the next sync builds the page from it (in a frame `frame_list` does, once).
    fn update_data(&mut self) {
        let _all = crate::stats::span("series: refresh");
        // First what lies on this device: the main button may name an episode of it.
        if let Some(w) = crate::live::current() {
            let seen = crate::live_downloads::device_version(&w.account.key());
            if self.device_seen != Some(seen) {
                self.set_device(crate::live_downloads::device(
                    &w.core,
                    &w.account,
                    w.download_button(),
                ));
                // Read again: the engine may have been opened just now.
                self.device_seen = Some(crate::live_downloads::device_version(&w.account.key()));
            }
        }
        let t = crate::stats::span("refresh: more_menu");
        self.menu = self.vm.more_menu();
        drop(t);
        let mut d = Self::data(&self.vm, &self.menu, &self.art);
        d.picker.clone_from(&self.picker);
        d.season_pick = self.season_pick;
        d.device = Arc::clone(&self.device);
        d.here = self.here();
        if let Some(side) = self.seerr.as_mut() {
            let answers = side.desk.changed();
            if side.listed != Some(answers) {
                side.listed = Some(answers);
                let cards = side.title.info().similar;
                side.missing = Arc::new(crate::seerr_desk::missing_titles(
                    &cards,
                    self.seerr_asked.tmdb(),
                ));
            }
            d.missing = Arc::clone(&side.missing);
        }
        if let Some(side) = self.seerr.as_mut().filter(|s| s.asking) {
            side.seen = side.desk.changed();
            let sheet = side.title.info().sheet;
            side.asking = sheet.phase != SheetPhase::Closed;
            d.request = side.asking.then_some(sheet);
        }
        // `InTravel`: the tone that lands while the page still slides in waits for the push to settle, then stands.
        if self.host.depth() > 1 && self.host.covers() {
            self.settled_once = true;
        }
        let travelling = self.host.depth() > 1 && !self.host.covers() && !self.settled_once;
        let first = *self.first_tone.get_or_insert(d.tones);
        d.hold_mood = holds_tone(first, travelling);
        // The Extras tab goes away with the extras: back to the episodes (`SeriesView.swift:251`).
        if self.host.sx.tab == 3 && d.more.extras.is_empty() {
            self.host.sx.tab = 0;
        }
        self.host.set_data(d);
    }

    /// Asks Seerr about the series as soon as its TMDB id is known, and tells it which seasons the library has
    /// (`SeriesView.startSeerr`).
    fn pump_seerr(&mut self, w: &crate::live::Wiring) {
        let Some(tmdb) = self.vm.tmdb_id() else {
            return;
        };
        // The server's requests are off: nothing here can ask for one any more. On again, the page asks anew.
        if !w.core.requests_offered() {
            self.seerr_asked = crate::seerr_desk::Asked::default();
            if self.seerr.take().is_some() {
                self.host.sx.sheet_pick = None;
                self.refresh();
            }
            return;
        }
        let signed_in = self.seerr.as_ref().is_some_and(|s| s.desk.signed_in());
        if self
            .seerr_asked
            .due(tmdb, signed_in, || w.core.seerr_access())
        {
            let access = self.seerr_asked.access();
            self.seerr = access.map(|access| {
                let desk = crate::seerr_desk::Desk::over(&w.core, access);
                let title = desk.title("tv", tmdb);
                let t = Arc::clone(&title);
                desk.run(async move {
                    let _ = t.load().await;
                });
                SeerrSide {
                    desk,
                    title,
                    numbers: Vec::new(),
                    asking: false,
                    seen: 0,
                    missing: Arc::default(),
                    listed: None,
                }
            });
        }
        let Some(side) = self.seerr.as_mut() else {
            return;
        };
        let numbers: Vec<i64> = self
            .vm
            .seasons()
            .seasons
            .iter()
            .filter_map(|s| s.number)
            .collect();
        if numbers != side.numbers {
            side.title.set_library_seasons(numbers.clone());
            side.numbers = numbers;
        }
    }

    /// "Ähnliches" is open and Seerr's part of it is not there yet: the page keeps asking for frames.
    fn similar_fills(&self) -> bool {
        self.host.sx.tab == 2 && self.seerr.as_ref().is_some_and(SeerrSide::fills)
    }

    /// Closes the request sheet (Escape, Back): a choice over it first. Returns whether there was one.
    fn close_request(&mut self) -> bool {
        let Some(side) = self.seerr.as_ref().filter(|s| s.asking) else {
            return false;
        };
        if self.host.sx.sheet_pick.take().is_none() {
            let _ = side.title.close_sheet();
        }
        self.refresh();
        true
    }

    /// Whether someone looks at the page: a page that lies under another one, under the player or in a window behind others asks nothing.
    pub(crate) fn set_front(&mut self, front: bool) {
        self.wait.set_front(front);
    }

    /// How often the page asked a silent server by itself.
    pub fn auto_retries(&self) -> u32 {
        self.wait.tries()
    }

    /// Asks a silent server for the whole page again (F-433), never one that refused.
    fn ask_again(&mut self, now: f64) {
        let answer = self.answer();
        if self.wait.due(crate::net::server_returns(), answer, now) {
            self.vm.send(SeriesIntent::Load);
        }
    }

    /// What the server said to this page, for [`Self::ask_again`]: the core speaks for all its parts at once and never
    /// calls a refusal silence.
    fn answer(&self) -> crate::library_screen::Answer {
        use crate::library_screen::Answer;
        let part = self.vm.more();
        if part.waits_for_server {
            Answer::Offline
        } else if part.similar_loads {
            Answer::Pending
        } else {
            Answer::Settled
        }
    }

    /// What the core tells the host to do (the Mac's `drainSeries`): play, trailer, browser link, the state notes.
    fn pump_effects(&mut self) {
        use swiftly_vm::{MenuKind, SeriesEffect as E};
        self.pump_fresh_season();
        if let Some(w) = crate::live::current() {
            self.pump_seerr(&w);
            let options = title_data::live_series_options(&w);
            if self.sent_options.as_ref() != Some(&options) {
                self.sent_options = Some(options.clone());
                self.vm.send(SeriesIntent::Options(options));
                // The "Laden" field comes and goes with them.
                self.refresh();
            }
            // The Mac's `pagesRefresh`: after the player, a state change or a watchlist change the page loads again.
            let n = crate::desk::list_changes();
            if n != self.seen_changes {
                self.seen_changes = n;
                self.vm.send(SeriesIntent::Refresh);
            }
        }
        if let Some(first) = self.shuffle.as_ref().and_then(ShuffleRead::poll) {
            self.shuffle = None;
            self.start_shuffled(first);
        }
        for effect in self.vm.take_effects() {
            match effect {
                E::Play(action) => self.launch(action, None),
                E::PlayTrailer { item, .. } => {
                    self.play_req = Some(crate::live_play::PlayRequest {
                        item_id: item.id.clone(),
                        since: 0.0,
                        source_id: None,
                    });
                    self.log.push(format!("play trailer {}", item.id));
                }
                E::OpenWeb(url) => self.web_req.push(url.to_string()),
                // The series' own entries act on the episode that plays next (`SeriesView.moreActions`).
                E::Menu(MenuKind::PlayOn { id, .. }) => {
                    let title = self.next_title();
                    self.requests.push(swiftly_vm::TileRequest::PlayOn {
                        id: title,
                        device: id,
                    });
                }
                E::Menu(MenuKind::Together) => {
                    let id = self.next_title();
                    self.requests.push(swiftly_vm::TileRequest::Together { id });
                }
                E::Menu(MenuKind::Shuffle) => {
                    let id = self.vm.button().id.clone();
                    if let Some(w) = crate::live::current() {
                        self.shuffle = ShuffleRead::start(&w.core, &w.account, &id);
                    }
                }
                E::Menu(_) => {}
                E::StateChanged | E::WatchlistChanged => crate::desk::note_list_change(),
            }
        }
    }

    /// Opens the version menu of the Play button (the main button's episode): only its versions, the default one
    /// checked. Nothing opens with one version or while its versions are not known. `keyboard` highlights the first
    /// row at once. True when a menu opened.
    pub fn open_versions(&mut self, anchor: Anchor, keyboard: bool) -> bool {
        let versions = self.vm.versions_next();
        self.show_versions(versions, anchor, keyboard)
    }

    /// The version menu from the Play button's own rect: a long press and the keyboard commands.
    pub fn open_versions_at_play(&mut self, keyboard: bool) -> bool {
        let rect = self
            .host
            .ui()
            .frame_of("play")
            .map_or(swiftly_layout::Rect::new(0.0, 0.0, 280.0, 56.0), |f| {
                swiftly_layout::Rect::new(f[0], f[1], f[2], f[3])
            });
        self.open_versions(Anchor::Button(rect), keyboard)
    }

    /// Whether Play has a version choice to offer now.
    pub fn versions_offered(&self) -> bool {
        !self.vm.versions_next().is_empty()
    }

    fn show_versions(
        &mut self,
        versions: Vec<swiftly_vm::VersionOption>,
        anchor: Anchor,
        keyboard: bool,
    ) -> bool {
        if versions.len() < 2 || self.host.sx.menu.is_open() || self.host.sx.sheet != 0 {
            return false;
        }
        self.host.sx.menu_for(false).open(
            version_entries(&versions),
            anchor,
            VERSION_MENU_WIDTH,
            keyboard,
        );
        if keyboard {
            // Opened by the keyboard, Enter starts the default version: the highlight starts on the checked row.
            self.host.sx.menu.highlight_checked();
        }
        self.versions = versions;
        self.log.push("versions open".into());
        true
    }

    /// What a press on Play (or a menu entry that plays) does, as the core decides it (`SeriesCore.launch`).
    fn launch(&mut self, action: PlayAction, since: Option<f64>) {
        match action {
            PlayAction::Wait => {}
            // The list entry has no `MediaSources`: the player fetches and asks itself (as on the Mac).
            PlayAction::Resolve { item_id, since: at } => {
                self.play_req = Some(crate::live_play::PlayRequest {
                    item_id,
                    since: since.unwrap_or(at),
                    source_id: None,
                });
                self.log.push("play resolve".into());
            }
            PlayAction::Start {
                item_id,
                since: at,
                source_id,
            } => {
                self.play_req = Some(crate::live_play::PlayRequest {
                    item_id,
                    since: since.unwrap_or(at),
                    source_id,
                });
                self.log.push("play start".into());
            }
        }
    }

    /// What a press on an episode does: the main button's episode goes through `play_next`, so a pick works when it
    /// lies in another season than the open one (`SeriesCore.episodeAction`).
    fn episode_action(&self, id: &str) -> PlayAction {
        if self.vm.button().next_episode.as_deref() == Some(id) {
            self.vm.play_next(None)
        } else {
            self.vm.play_episode(id, None)
        }
    }

    /// The downloads of this series that stand under the hint while the server gives no episodes; empty while it does.
    fn here(&self) -> Vec<EpisodeRow> {
        let seasons = self.vm.seasons();
        if !seasons.disturbed && self.vm.episodes().status != EpisodesStatus::Disturbed {
            return Vec::new();
        }
        let season = seasons
            .seasons
            .iter()
            .find(|s| Some(&s.id) == seasons.selected.as_ref())
            .and_then(|s| s.number);
        rows_here(&self.device, &self.vm.button().id, season)
    }

    /// The menu context of a tile or episode of this page: an episode on this device can be removed from it.
    fn menu_cx(&self, tile: Option<&swiftly_vm::Tile>) -> crate::tile_menu::Cx {
        use crate::tile_menu::Stored;
        let mut cx = crate::tile_menu::context_for(tile);
        if let Some(t) = tile.filter(|t| self.device.done.contains(&t.id)) {
            cx.stored = if self.here().iter().any(|e| e.id == t.id) {
                Stored::Alone
            } else if self.vm.episodes().rows.iter().any(|e| e.id == t.id) {
                Stored::Here
            } else {
                Stored::No
            };
        }
        cx
    }

    /// "Download entfernen" of an episode asks first, in the box and the words of the Downloads page.
    fn ask_unload(&mut self, id: &str) {
        let ids = [id.to_owned()];
        let (row, title) =
            crate::downloads_screen::delete_question(&self.device.loaded, &ids, UNLOAD_GO);
        let (x, y) = self.host.pointer;
        self.host
            .sx
            .menu_for(false)
            .open_boxed(row, title, swiftly_layout::Point::new(x, y));
    }

    /// The question was answered: the file of episode `id` goes, with or without the server.
    fn unload(&mut self, id: &str) {
        self.log.push(format!("unload {id}"));
        if let Some(w) = crate::live::current() {
            crate::live_downloads::remove(&w.core, &w.account, id);
        } else {
            // A scripted page has no engine: what it was given is all there is.
            let mut device = (*self.device).clone();
            device.done.remove(id);
            device.loaded.retain(|e| e.id != id);
            self.set_device(device);
        }
    }

    /// The tile of a similar or extra tile, or of an episode row, by id.
    fn tile_by_id(&self, id: &str) -> Option<swiftly_vm::Tile> {
        let more = self.vm.more();
        more.similar
            .iter()
            .chain(more.extras.iter())
            .find(|t| t.id == id)
            .cloned()
            .or_else(|| {
                let series = self.vm.button().id.clone();
                self.vm
                    .episodes()
                    .rows
                    .iter()
                    .chain(self.here().iter())
                    .find(|e| e.id == id)
                    .map(|e| episode_tile(e, &series))
            })
    }

    /// The fresh season of the episode that opened this page (`SeasonTarget`): applied as soon as the seasons are known,
    /// unless the reader chose one meanwhile.
    pub fn apply_fresh_season(&mut self, series: &str, id: Option<String>, number: Option<i64>) {
        if self.vm.button().id == series {
            self.fresh_season = Some((id, number));
        }
    }

    fn pump_fresh_season(&mut self) {
        if self.fresh_season.is_none() {
            return;
        }
        let seasons = self.vm.seasons();
        if seasons.seasons.is_empty() {
            return;
        }
        let (id, number) = self.fresh_season.take().unwrap_or_default();
        if self.picked_season {
            return;
        }
        let row = seasons
            .seasons
            .iter()
            .find(|r| id.as_deref() == Some(r.id.as_str()))
            .or_else(|| number.and_then(|n| seasons.seasons.iter().find(|r| r.number == Some(n))));
        if let Some(row) = row
            && seasons.selected.as_deref() != Some(row.id.as_str())
        {
            self.vm
                .send(SeriesIntent::SelectSeason { id: row.id.clone() });
        }
    }

    /// The first episode of a shuffled run plays from its start (`SeriesView`, `.shuffle`); without one the page says so.
    fn start_shuffled(&mut self, first: Option<String>) {
        match first {
            Some(item_id) => {
                self.log.push(format!("play shuffled {item_id}"));
                self.play_req = Some(crate::live_play::PlayRequest {
                    item_id,
                    since: 0.0,
                    source_id: None,
                });
            }
            None => {
                crate::desk::post_hint(swiftly_l10n::t("Die Folge konnte nicht geladen werden."))
            }
        }
    }

    /// Trailer links of the core for the browser, once.
    pub fn take_web(&mut self) -> Vec<String> {
        std::mem::take(&mut self.web_req)
    }

    /// The view model.
    pub fn vm(&self) -> &SeriesVm<AppTransport> {
        &self.vm
    }

    /// What the UI asked of the host (play, person, tile): readable lines for tests.
    pub fn log(&self) -> &[String] {
        &self.log
    }

    /// Whether the series page is pushed.
    pub fn is_open(&self) -> bool {
        self.host.depth() > 1
    }

    /// Pushes the series page as a tap on a poster does.
    pub fn open(&mut self, now: f64) {
        self.host.push(now);
    }

    /// The title page is fully in and nothing moves (the app then skips drawing the page below).
    pub fn below(&self) -> Option<(f32, f32)> {
        self.host.below()
    }

    /// Whether the page is fully in.
    pub fn covers(&self) -> bool {
        self.host.covers()
    }

    /// Back (Esc): closes the open panel or sheet first (the Mac closes only the popover), then pops the page.
    pub fn back(&mut self, now: f64) -> bool {
        if self.close_request() {
            return true;
        }
        if self.host.sx.menu.is_open() || self.host.sx.sheet != 0 {
            let _ = self.nav_key(swiftly_ui::NavKey::Escape, true, now);
            return true;
        }
        self.host.pop(now)
    }

    /// The "Laden" request of the last press, once: the rect of the button the season sheet hangs under (`None` when
    /// the page has not been laid out). The host builds a `LoadRequest::Season` for the series.
    pub fn take_download(&mut self) -> Option<Option<swiftly_layout::Rect>> {
        self.download_req.take()
    }

    /// The cast tile that was tapped, once.
    pub fn take_person(&mut self) -> Option<crate::pages_screen::PersonTap> {
        self.person_req.take()
    }

    /// The episode that plays next (the series itself when the server names none).
    fn next_title(&self) -> String {
        let b = self.vm.button();
        b.next_episode.clone().unwrap_or_else(|| b.id.clone())
    }

    /// The requests of the tile menu for the host since the last call.
    pub fn take_requests(&mut self) -> Vec<swiftly_vm::TileRequest> {
        std::mem::take(&mut self.requests)
    }

    /// What the create panel says the group will watch when `id` (an episode row or a tile of this page) is chosen.
    pub fn together_line(&self, id: &str) -> Option<String> {
        let series = self.vm.button().title.clone();
        if let Some(row) = self.vm.episodes().rows.iter().find(|e| e.id == id) {
            let (season, number) = row
                .code
                .as_deref()
                .and_then(crate::together_ui::parse_code)
                .map_or((None, row.number), |(s, e)| (Some(s), Some(e)));
            return Some(crate::together_ui::title_line(
                true, &series, season, number, &row.title,
            ));
        }
        self.tile_by_id(id)
            .map(|t| crate::together_ui::tile_line(&t))
    }

    /// The similar tile that was tapped, once: the title page of that tile opens next.
    pub fn take_tile(&mut self) -> Option<swiftly_vm::Tile> {
        self.tile_req.take()
    }

    /// The similar title only Seerr knows that was tapped, once: its Seerr page opens next.
    pub fn take_seerr(&mut self) -> Option<swiftly_seerr::models::SeerrHit> {
        self.seerr_req.take()
    }

    fn title_now(&self) -> Option<String> {
        let t = self.vm.button().title.clone();
        Some(t).filter(|t| !t.is_empty())
    }

    /// The play request of the last press, once.
    pub fn take_play(&mut self) -> Option<crate::live_play::PlayRequest> {
        let asked = self.play_req.take();
        if asked.is_some() {
            // Something plays now: a shuffled run still on its way must not start when that player closes.
            self.shuffle = None;
        }
        asked
    }

    fn drain(&mut self, now: f64) {
        self.handle_events(now);
        self.refresh();
    }

    fn handle_events(&mut self, now: f64) {
        for a in self.host.drain(now) {
            let is = |s: &str| a == Action::from(s);
            if let Some(side) = self.seerr.as_ref().filter(|s| s.asking) {
                let sheet = side.title.info().sheet;
                let click = self.host.pointer;
                if crate::pages_screen::seerr_views::request_sheet_tap(
                    &side.desk,
                    &side.title,
                    &sheet,
                    &mut self.host.sx,
                    click,
                    &a,
                ) {
                    continue;
                }
            }
            // A season that is not on the server: the list closes and the request sheet opens where it was picked.
            let asked = self
                .picker
                .iter()
                .find(|r| r.selectable && is(&format!("seerr:{}", r.number)))
                .map(|r| r.number);
            if let (Some(number), Some(side)) = (asked, self.seerr.as_mut()) {
                self.host.sx.menu.close();
                self.host.sx.sheet_at = Some(self.host.pointer);
                self.host.sx.sheet_pick = None;
                crate::pages_screen::seerr_views::open_request(
                    &side.desk,
                    &side.title,
                    Some(number),
                );
                side.asking = true;
                continue;
            }
            let desktop = self.host.ui().env().idiom == swiftly_ui::Idiom::Desktop;
            let pressed = {
                let (rows, here) = (self.vm.episodes(), self.here());
                let mut ids = rows.rows.iter().chain(&here).map(|e| e.id.as_str());
                ids.find(|id| is(&format!("tilemenu:{id}")))
                    .map(str::to_owned)
            };
            let pressed = pressed.or_else(|| {
                let more = self.vm.more();
                let mut similar = more.similar.iter();
                similar
                    .find(|t| is(&format!("tilemenu:{}", t.row_key)))
                    .map(|t| t.id.clone())
            });
            if a == popover::DISMISS {
                self.host.sx.menu.close();
            } else if self.host.sx.watcher_tap(&self.vm.more().watchers, &a) {
                // Their words stand under the row now, or are gone.
            } else if desktop && let Some(id) = pressed {
                // Right click on an episode or a similar title: the Mac's tile menu (`TileMenuMac`) at the pointer.
                self.tile_id = Some(id.clone());
                let tile = self.tile_by_id(&id);
                let cx = self.menu_cx(tile.as_ref());
                self.tile_entries = crate::tile_menu::entries(Form::Desktop, &cx, tile.as_ref());
                let items = crate::tile_menu::pop_items(Form::Desktop, &cx, tile.as_ref());
                if !items.is_empty() {
                    let p = self.host.pointer;
                    self.host.sx.menu_for(false).open(
                        items,
                        Anchor::Pointer(swiftly_layout::Point::new(p.0, p.1)),
                        swiftly_ui::feel::DROPDOWN_WIDTH,
                        false,
                    );
                }
            } else if is("share") {
                // The desktop has no share sheet: the link of the title goes to the clipboard and the hint strip says so.
                if let Some(link) = self
                    .vm
                    .item_json(None)
                    .as_deref()
                    .and_then(crate::detail_screen::share_link)
                {
                    let _ = crate::signin_flows::copy_text(&link);
                    crate::desk::post_hint(swiftly_l10n::tr("Kopiert").to_string());
                }
            } else if desktop && is("more") {
                let items = crate::tile_menu::more_rows(&self.menu);
                let title = self.more_title();
                let (x, y) = self.host.pointer;
                self.host.sx.menu_for(true).open_boxed(
                    items,
                    title,
                    swiftly_layout::Point::new(x, y),
                );
            } else if is(crate::detail_screen::PLAY_MENU) {
                // Right click on Play: the versions of the main button's episode at the pointer (nothing with one).
                let p = self.host.pointer;
                self.open_versions(Anchor::Pointer(swiftly_layout::Point::new(p.0, p.1)), false);
            } else if is(crate::detail_screen::PLAY_HOLD) {
                self.open_versions_at_play(false);
            } else if let Some(id) = self
                .versions
                .iter()
                .find(|v| is(&format!("ver:{}", v.id)))
                .map(|v| v.id.clone())
            {
                // A row of the version menu: the core's `play_next(pick)`.
                self.host.sx.menu.close();
                self.log.push(format!("start version {id}"));
                let a = self.vm.play_next(Some(&id));
                self.launch(a, None);
            } else if is("play") {
                let a = self.vm.play_next(None);
                self.launch(a, None);
            } else if let Some(t) = self
                .vm
                .more()
                .extras
                .iter()
                .find(|t| is(&format!("tile:{}", t.row_key)))
                .cloned()
            {
                // `SeriesView.swift:292`: an extra plays from the start instead of opening a page.
                self.play_req = Some(crate::live_play::PlayRequest {
                    item_id: t.id.clone(),
                    since: 0.0,
                    source_id: None,
                });
                self.log.push(format!("play extra {}", t.id));
            } else if let Some(tile) = self
                .vm
                .more()
                .similar
                .iter()
                .find(|t| is(&format!("tile:{}", t.row_key)))
                .cloned()
            {
                self.log.push(format!("open {}", tile.id));
                self.tile_req = Some(tile);
            } else if let Some(card) = self.seerr.as_ref().and_then(|side| {
                let mut all = side.missing.iter().enumerate();
                all.find(|(n, _)| is(&format!("missing:{n}")))
                    .map(|(_, c)| c)
            }) {
                self.seerr_req = Some(crate::pages_screen::seerr_views::hit_of(card));
            } else if let Some(c) = self
                .vm
                .more()
                .cast
                .iter()
                .find(|c| is(&format!("person:{}", c.row_key)))
                .cloned()
            {
                self.person_req = Some(crate::pages_screen::PersonTap {
                    id: c.id,
                    name: c.name,
                    role: c.role,
                    image: c.image,
                    origin: self.title_now(),
                    tmdb: None,
                });
            } else if is("favorite") {
                if let Some(on) = crate::detail_screen::watchlist_press(self.vm.button().watchlist)
                {
                    self.vm.send(SeriesIntent::SetWatchlist { on });
                    crate::desk::note_list_change();
                }
            } else if is("watched") {
                self.vm.send(SeriesIntent::SetWatched {
                    on: !self.vm.button().watched,
                });
                crate::desk::note_list_change();
            } else if is("more") {
                self.host.sx.sheet = 1;
            } else if is("overview") {
                self.host.sx.overview_open = !self.host.sx.overview_open;
            } else if is("close-sheet") {
                self.host.sx.sheet = 0;
            } else if is("retry-similar") {
                // Everything that failed comes back, not this part alone (F-433).
                self.vm.send(SeriesIntent::Load);
            } else if is("retry-seasons") {
                self.vm.send(SeriesIntent::Load);
            } else if is("retry-episodes") || is("retry") {
                self.vm.send(SeriesIntent::RetryEpisodes);
            } else if is("more-episodes") {
                self.host.sx.tab_turned = false;
                self.vm.send(SeriesIntent::MoreEpisodes);
            } else if is("download") {
                // The season sheet grows out of the "Laden" field.
                let at = self
                    .host
                    .ui()
                    .frame_of("download")
                    .map(|f| swiftly_layout::Rect::new(f[0], f[1], f[2], f[3]));
                self.host.sx.menu.close();
                self.download_req = Some(at);
            } else if is("trailer") {
                self.host.sx.menu.close();
                self.vm
                    .send(SeriesIntent::Menu(swiftly_vm::MenuKind::Trailer));
            } else if is("report") {
                self.host.sx.menu.close();
                crate::desk::request_report(&self.vm.button().id, None);
            } else if is("delete") {
                self.host.sx.menu.close();
                crate::desk::request_delete(&self.vm.button().id, true);
            } else if is("menu:0") && self.menu.is_empty() {
                // No entries from the core (scripted pages): the season mark, as before.
                self.host.sx.sheet = 0;
                self.host.sx.menu.close();
                self.vm.send(SeriesIntent::MarkSeasonWatched);
                crate::desk::note_list_change();
            } else {
                for i in 0..4_u8 {
                    if is(&format!("tab:{i}")) {
                        let several = self.vm.seasons().chevron;
                        if i == 0 && self.host.sx.tab == 0 && several {
                            if desktop {
                                // The seasons come as the sheet of the app at the click (`SeasonPickerHost`).
                                self.picker = self
                                    .seerr
                                    .as_ref()
                                    .map(|s| s.title.season_picker())
                                    .unwrap_or_default();
                                let items = season_entries(&self.vm.seasons(), &self.picker);
                                let at = swiftly_layout::Point::new(
                                    self.host.pointer.0,
                                    self.host.pointer.1,
                                );
                                self.host.sx.menu_for(false).open_boxed(
                                    items,
                                    swiftly_l10n::tr("Staffel wählen"),
                                    at,
                                );
                            } else {
                                self.host.sx.sheet = 3;
                            }
                        } else if desktop {
                            self.host.sx.menu.close();
                        }
                        self.host.sx.tab = i;
                        self.host.sx.tab_turned = true;
                    }
                }
                for i in 0..self.menu.len() {
                    if is(&format!("menu:{i}")) {
                        self.host.sx.sheet = 0;
                        self.host.sx.menu.close();
                        self.vm.send(SeriesIntent::Menu(self.menu[i].kind.clone()));
                    }
                }
                self.tile_pick(&a);
                let seasons = self.vm.seasons();
                for (i, s) in seasons.seasons.iter().enumerate() {
                    if is(&format!("season:{i}")) {
                        self.picked_season = true;
                        self.host.sx.tab_turned = false;
                        if seasons.selected.as_ref() != Some(&s.id) {
                            self.season_pick += 1;
                        }
                        self.host.sx.sheet = 0;
                        self.host.sx.menu.close();
                        self.vm
                            .send(SeriesIntent::SelectSeason { id: s.id.clone() });
                    }
                }
                let listed = self.vm.episodes();
                for e in &listed.rows {
                    if is(&format!("episode:{}", e.id)) {
                        self.host.sx.menu.close();
                        let a = self.episode_action(&e.id);
                        self.launch(a, None);
                    }
                }
                if !listed.rows.iter().any(|e| is(&format!("episode:{}", e.id))) {
                    self.play_here(&a);
                }
            }
        }
    }

    /// Takes what lies on this device; the core names the episode the main button plays from it while the server has none.
    fn set_device(&mut self, device: Device) {
        self.vm.set_downloads(&device.loaded);
        self.device = Arc::new(device);
    }

    /// A press on a row the server did not list: the file on this device plays, from the place it was left at.
    fn play_here(&mut self, a: &Action) {
        let file = self
            .device
            .loaded
            .iter()
            .find(|e| *a == Action::from(format!("episode:{}", e.id).as_str()));
        if let Some(e) = file {
            self.play_req = Some(crate::live_play::PlayRequest {
                item_id: e.id.clone(),
                since: -1.0,
                source_id: None,
            });
            self.log.push("play file".into());
        }
    }

    /// The title of the "Mehr" box: the series and, once it is known, the episode behind the button
    /// (`SeriesView.sheetTitle`: "Serie · S1 · F3").
    fn more_title(&self) -> String {
        let button = self.vm.button();
        let episodes = self.vm.episodes();
        let tag = button
            .next_episode
            .as_ref()
            .and_then(|id| {
                let row = episodes.rows.iter().find(|e| e.id == *id);
                // The next episode may lie in another season than the open one.
                row.and_then(|e| e.code.clone())
                    .or_else(|| code_of(&self.vm.item_json(Some(id))?))
            })
            .unwrap_or_default();
        match (button.title.is_empty(), tag.is_empty()) {
            (_, true) => button.title.clone(),
            (true, false) => tag,
            (false, false) => format!("{} · {tag}", button.title),
        }
    }

    /// A pick of the tile menu (`tmenu:{i}`) for the tile it was opened on.
    fn tile_pick(&mut self, a: &Action) {
        let Some(id) = self.tile_id.clone() else {
            return;
        };
        if *a == Action::from(UNLOAD_GO) {
            self.host.sx.menu.close();
            self.unload(&id);
            return;
        }
        let tile = self.tile_by_id(&id);
        let cx = self.menu_cx(tile.as_ref());
        // The device list of "Abspielen auf \u{2026}": the title goes to that device.
        for (i, (device, _)) in cx.host.play_on.iter().enumerate() {
            if *a == Action::from(format!("tdev:{i}").as_str()) {
                self.host.sx.menu.close();
                self.requests.push(swiftly_vm::TileRequest::PlayOn {
                    id: id.clone(),
                    device: device.clone(),
                });
            }
        }
        for (i, e) in self.tile_entries.clone().into_iter().enumerate() {
            if *a != Action::from(format!("tmenu:{i}").as_str()) {
                continue;
            }
            self.host.sx.menu.close();
            let Some(t) = tile.clone() else { continue };
            match e {
                crate::tile_menu::Entry::Load => {
                    crate::desk::request_download(&id);
                    continue;
                }
                crate::tile_menu::Entry::Unload => {
                    self.ask_unload(&id);
                    continue;
                }
                crate::tile_menu::Entry::Together => {
                    self.requests
                        .push(swiftly_vm::TileRequest::Together { id: id.clone() });
                    continue;
                }
                crate::tile_menu::Entry::PlayOn => {
                    let items = crate::desk::device_menu(&cx.host.play_on, "tdev:");
                    let p = self.host.pointer;
                    self.host.sx.menu_for(false).open(
                        items,
                        Anchor::Pointer(swiftly_layout::Point::new(p.0, p.1)),
                        swiftly_ui::feel::DROPDOWN_WIDTH,
                        false,
                    );
                    continue;
                }
                _ => {}
            }
            // An episode of the list is marked by the page itself: it reads its list again once the server has the mark.
            if let crate::tile_menu::Entry::Watched | crate::tile_menu::Entry::Unwatched = e
                && self.vm.episodes().rows.iter().any(|r| r.id == id)
            {
                self.log.push(format!("menu {e:?} {id}"));
                self.vm.send(SeriesIntent::SetEpisodeWatched {
                    id: id.clone(),
                    on: e == crate::tile_menu::Entry::Watched,
                });
                continue;
            }
            match crate::tile_menu::run(&e, &t, &cx) {
                crate::tile_menu::Outcome::Play(req) => {
                    self.log.push(format!("play {}", t.id));
                    self.play_req = Some(req);
                }
                crate::tile_menu::Outcome::Open => {
                    self.log.push(format!("open {}", t.id));
                    self.tile_req = Some(t);
                }
                crate::tile_menu::Outcome::Wrote => self.log.push(format!("menu {e:?} {}", t.id)),
                crate::tile_menu::Outcome::Nothing => {}
            }
        }
    }

    /// Arrow, Tab, Enter or Esc on the focus engine; Esc goes back.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if self.seerr.as_ref().is_some_and(|s| s.asking) {
            if down && key == swiftly_ui::NavKey::Escape {
                self.close_request();
            }
            return swiftly_ui::Outcome::None;
        }
        if self.host.sx.menu.is_open() {
            if down && let Some(k) = menu_key(key) {
                if let popover::MenuOutcome::Activate(a) = self.host.sx.menu.key(k, now) {
                    self.host.injected.push(a);
                }
                self.drain(now);
            }
            return swiftly_ui::Outcome::None;
        }
        if self.host.sx.sheet != 0 && key == swiftly_ui::NavKey::Escape && down {
            self.host.sx.sheet = 0;
            self.refresh();
            return swiftly_ui::Outcome::None;
        }
        let out = self.host.ui().nav_key(key, down, now);
        if out == swiftly_ui::Outcome::Back(swiftly_ui::BackOutcome::Pop) {
            self.host.pop(now);
        }
        self.drain(now);
        out
    }

    /// A finger goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        // The season list opens where the click was.
        self.host.pointer = (x, y);
        self.host.ui().touch_down(x, y, now);
        self.drain(now);
    }

    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().touch_move(x, y, now);
        self.drain(now);
    }

    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().touch_up(x, y, now);
        self.drain(now);
    }

    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        self.host.ui().touch_cancel(now);
        self.drain(now);
    }

    /// One frame at `now` ms.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.host.now = now;
        self.update_data();
        if let Some(text) = &self.vm.button().message {
            let since = *self.message_since.get_or_insert(now);
            if now - since >= swiftly_ui::components::toast_ms(text) {
                self.message_since = None;
                self.vm.send(SeriesIntent::DismissMessage);
            }
        } else {
            self.message_since = None;
        }
        let mut r = self.host.frame_list(now);
        // The sheet fills in when Seerr answers.
        r.1 |= self.seerr.as_ref().is_some_and(SeerrSide::waits) || self.similar_fills();
        self.handle_events(now);
        // Only when something came: a build after the frame was drawn is not seen, and the first frame of a page paid for the
        // whole page a second time.
        // The frame in which the page came to rest also counts: what waited for that (`settled_once`) starts from this moment.
        if self.host.had_events || (self.host.covers() && !self.settled_once) {
            self.refresh();
        }
        self.ask_again(now);
        self.pump_effects();
        r
    }

    /// The frame `(x, y, w, h)` of a keyed node in window points (tests click and hover by it).
    pub fn frame_of(&mut self, key: &str) -> Option<[f32; 4]> {
        self.host.ui().frame_of(key)
    }

    /// The pointer moved to `(x, y)` (hover, tooltips, cursor).
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().pointer_move(x, y, now);
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.host.ui().pointer_leave(now);
    }

    /// A right click at `(x, y)`; true when a node took it.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let took = self.host.ui().secondary_click(x, y, now);
        self.drain(now);
        took
    }

    /// The menu key and Shift+F10: the menu of the episode that has the keyboard focus, its first row highlighted.
    /// False when nothing opened.
    pub fn open_menu_at_focus(&mut self, now: f64) -> bool {
        if self.menu_open() || self.host.sx.sheet != 0 || !self.host.ui().secondary_at_focus(now) {
            return false;
        }
        self.drain(now);
        if !self.host.sx.menu.is_open() {
            return false;
        }
        let _ = self.host.sx.menu.key(popover::MenuKey::Down, now);
        true
    }

    /// A mouse wheel step scrolls the page under the pointer.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        self.host.ui().wheel_scroll(x, y, dx, dy, now)
    }

    /// The cursor the node under the pointer asks for.
    pub fn cursor(&mut self) -> swiftly_ui::Cursor {
        self.host.ui().cursor()
    }

    /// The tooltip to draw at `now`.
    pub fn visible_tooltip(&mut self, now: f64) -> Option<(String, swiftly_layout::Rect)> {
        self.host.ui().visible_tooltip(now)
    }

    /// Closes the anchored panel: the sheet that came from it is up (or gone), and the Mac shows no menu there.
    pub fn close_menu(&mut self) {
        self.host.sx.menu.close();
    }

    /// Whether the page has a link to share (the window's top row shows the button).
    pub fn can_share(&self) -> bool {
        self.host.data().head.share.is_some()
    }

    /// The top row's share button was pressed.
    pub(crate) fn press_share(&mut self) {
        self.host.injected.push(Action::from("share"));
    }

    /// A panel or box (More, season list, episode menu, request sheet) is open.
    pub fn menu_open(&mut self) -> bool {
        self.host.sx.menu.is_open() || self.seerr.as_ref().is_some_and(|s| s.asking)
    }

    /// Shows the real pictures of the server through `hub` (without it the demo art stays).
    #[must_use]
    pub fn with_images(mut self, hub: std::rc::Rc<crate::hub::ImageHub>) -> Self {
        crate::hub::HubSlotExt::attach(&self.host.hub, hub);
        // What was "there at the first build" is what the real pictures say, not the demo art the constructor saw.
        self.first_tone = None;
        self
    }

    /// Waits for every picture and applies it (headless goldens).
    pub fn settle_images(&mut self, now: f64) {
        crate::hub::HubSlotExt::settle(&self.host.hub, now);
        // The hues that came with the pictures are read at the moment they arrived.
        self.host.now = now;
        self.refresh();
    }

    /// Whether the page still slides in or out. Not [`Self::wants_frame`]: that also waits for every picture that loads
    /// anywhere in the window, and a page that has left would stay in front, unseen, and take the clicks.
    pub fn slides(&self) -> bool {
        self.host.slides()
    }

    /// An animation or a glide needs another frame.
    pub fn wants_frame(&self) -> bool {
        self.host.wants_frame()
            || self.seerr.as_ref().is_some_and(SeerrSide::waits)
            || self.similar_fills()
            || self.shuffle.is_some()
            || self.play_asked()
            || self.device_moved()
    }

    /// A title is asked to play and the app has not taken it yet: the next frame does (only a signed-in app takes them).
    fn play_asked(&self) -> bool {
        self.play_req.is_some() && crate::live::current().is_some()
    }

    /// A download finished or the network came or went since the page was built.
    fn device_moved(&self) -> bool {
        crate::live::current().is_some_and(|w| {
            self.device_seen
                .is_some_and(|n| n != crate::live_downloads::device_version(&w.account.key()))
        })
    }

    /// A new window size or scale.
    pub fn set_env(&mut self, env: Env) {
        self.host.set_env(env);
    }

    /// The services (atlas pages) the renderers read.
    pub fn cx(&self) -> &Cx {
        self.host.cx()
    }

    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &DrawList) -> RgbaImage {
        self.host.render(list)
    }

    /// Scroll offsets of all scroll views in tree order.
    pub fn scroll_offsets(&mut self) -> Vec<f64> {
        self.host.ui().scroll_offsets()
    }

    /// The focused key on tv.
    pub fn focused(&mut self) -> Option<swiftly_ui::FocusId> {
        self.host.ui().focused()
    }

    /// Opens a sheet (tests): 1 more, 3 seasons.
    pub fn open_sheet(&mut self, which: u8) {
        self.host.sx.sheet = which;
        self.refresh();
    }

    /// Switches the tab (tests).
    pub fn set_tab(&mut self, tab: u8) {
        self.host.sx.tab = tab;
        self.refresh();
    }
}

/// The rows of "Staffel wählen" (`SeasonPickerHost`): the library's seasons (`season:{i}`), the open one with its check. With
/// Seerr's rows (`picker`) the list follows those: a season the library has is its own row, any other one `seerr:{number}`,
/// which can be pressed only while it can be asked for.
fn season_entries(seasons: &SeasonsPart, picker: &[SeerrSeasonRowInfo]) -> Vec<popover::MenuEntry> {
    let own = |n: usize| {
        let s = &seasons.seasons[n];
        MenuItem::new(Action::from(format!("season:{n}").as_str()), s.name.clone())
            .checked(Some(&s.id) == seasons.selected.as_ref())
    };
    if picker.is_empty() {
        return (0..seasons.seasons.len())
            .map(|n| popover::MenuEntry::Item(own(n)))
            .collect();
    }
    picker
        .iter()
        .map(|r| {
            let here = seasons
                .seasons
                .iter()
                .position(|s| r.on_server && s.number == Some(r.number));
            popover::MenuEntry::Item(match here {
                Some(n) => own(n),
                None => {
                    let mut item = MenuItem::new(
                        Action::from(format!("seerr:{}", r.number).as_str()),
                        r.title.clone(),
                    );
                    item.enabled = r.selectable;
                    item
                }
            })
        })
        .collect()
}

/// "S1 · F3" of an episode as the server's JSON.
fn code_of(json: &str) -> Option<String> {
    let episode: swiftly_model::Item = serde_json::from_str(json).ok()?;
    swiftly_vm::episode_code(swiftly_l10n::current_locale(), &episode)
}

#[cfg(test)]
mod round2_tests {
    use super::*;

    /// Only an address that names another item is a lent picture; an address without an item in it is the title's own.
    #[test]
    fn a_picture_of_an_episode_is_lent_to_its_series() {
        let of = |a: &str| of_another(a, "00aa11bb");
        assert!(of("http://h/Items/ee22/Images/Primary?tag=t"));
        assert!(!of("http://h/base/Items/00AA-11bb/Images/Backdrop/0?tag=t"));
        assert!(!of("https://image.tmdb.org/t/p/w1280/x.jpg"));
    }

    fn demo() -> SeriesScreen {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = SeriesScreen::new(env, Cx::deterministic(), Scenario::Ready);
        let _ = s.frame(0.0);
        s
    }

    #[test]
    fn the_fresh_season_of_an_episode_moves_the_page_unless_the_reader_chose_one() {
        let mut s = demo();
        let seasons = s.vm().seasons();
        let other = seasons
            .seasons
            .iter()
            .find(|r| Some(&r.id) != seasons.selected.as_ref())
            .expect("the demo series has a second season")
            .clone();
        let series = s.vm().button().id.clone();
        // A fresh season of another series is ignored.
        s.apply_fresh_season("another-series", Some(other.id.clone()), other.number);
        let _ = s.frame(16.0);
        assert_ne!(
            s.vm().seasons().selected.as_deref(),
            Some(other.id.as_str())
        );
        // The page's own series moves to it, by id.
        s.apply_fresh_season(&series, Some(other.id.clone()), None);
        let _ = s.frame(32.0);
        assert_eq!(
            s.vm().seasons().selected.as_deref(),
            Some(other.id.as_str())
        );
    }

    /// The row carries "Laden" like the Mac's (`titleActionRow`), between "Gesehen" and "Mehr"; a press asks for the season
    /// sheet, which grows out of the field.
    #[test]
    fn the_row_has_a_laden_field_that_asks_for_the_season_sheet() {
        let mut s = demo();
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..80 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let watched = s.frame_of("watched").expect("Gesehen");
        let load = s.frame_of("download").expect("Laden");
        let more = s.frame_of("more").expect("Mehr");
        assert!(watched[0] < load[0] && load[0] < more[0]);
        assert!((load[1] - more[1]).abs() < 0.5, "one row");
        assert!((load[2] - more[2]).abs() < 0.5, "equal shares");
        let (x, y) = (load[0] + load[2] / 2.0, load[1] + load[3] / 2.0);
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 40.0);
        let _ = s.frame(now + 60.0);
        assert!(!s.menu_open(), "the field opens no menu");
        let at = s
            .take_download()
            .flatten()
            .expect("the request with a rect");
        assert!((at.x - load[0]).abs() < 0.5, "it grows out of the field");
        assert_eq!(s.take_download(), None, "once");
        // Without the right or with downloads off there is no field.
        assert!(
            head_of(&s.vm().button(), Vec::new(), false)
                .download
                .is_none()
        );
    }

    /// Opened by the keyboard, the version menu of the main button starts on the checked default and Enter starts it.
    #[test]
    fn a_keyboard_opened_version_menu_starts_on_the_default_and_enter_starts_it() {
        let mut s = demo();
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..30 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let v = |id: &str, is_default: bool| swiftly_vm::VersionOption {
            id: id.into(),
            name: id.into(),
            label: id.into(),
            is_default,
        };
        let play = s.frame_of("play").expect("the Play button");
        let at = Anchor::Button(swiftly_layout::Rect::new(
            play[0], play[1], play[2], play[3],
        ));
        assert!(s.show_versions(vec![v("a", false), v("b", true), v("c", false)], at, true));
        assert_eq!(s.host.sx.menu.highlighted(), Some(1), "the checked row");
        let _ = s.nav_key(swiftly_ui::NavKey::Enter, true, now);
        assert!(!s.menu_open(), "Enter closes the menu");
        assert!(
            s.log.iter().any(|l| l == "start version b"),
            "Enter starts the default: {:?}",
            s.log
        );
    }

    /// The server is away and the series was never opened: the episodes on this device stand under the hint, and a press on
    /// one plays its file.
    #[test]
    fn without_the_server_the_downloaded_episodes_stand_under_the_hint_and_play() {
        let mut s = demo();
        let series = s.vm().button().id.clone();
        let mut entry = swiftly_downloads::DownloadItem::new(
            "here1",
            "u1",
            swiftly_downloads::Art::Episode,
            "Am Meer",
            900_000_000,
            20.0,
        );
        entry.series_identifier = Some(series.clone());
        entry.season = Some(1);
        entry.episode = Some(4);
        entry.state = swiftly_downloads::DownloadState::Done;
        let device = Device {
            offline: true,
            done: std::collections::HashSet::from(["here1".to_owned()]),
            loaded: vec![entry],
            covers: std::path::PathBuf::new(),
        };
        let rows = rows_here(&device, &series, None);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].id.as_str(), rows[0].number), ("here1", Some(4)));
        assert!(rows_here(&device, "another-series", None).is_empty());
        assert!(rows_here(&device, &series, Some(2)).is_empty());

        s.device = Arc::new(device);
        s.play_here(&Action::from("episode:here1"));
        let asked = s.play_req.take().expect("the file is asked for");
        assert_eq!((asked.item_id.as_str(), asked.since), ("here1", -1.0));
    }

    /// The marks on an episode's picture are said too: watched or how far, and that it is on this device.
    #[test]
    fn an_episode_row_says_that_it_is_watched_and_on_this_device() {
        // Tall enough that the first row of the list stands on the page.
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 1600.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = SeriesScreen::new(env, Cx::deterministic(), Scenario::Ready);
        let _ = s.frame(0.0);
        let rows = s.vm().episodes();
        let mut e = rows.rows.first().expect("an episode").clone();
        e.missing = false;
        let device = Device {
            offline: false,
            done: std::collections::HashSet::from([e.id.clone()]),
            loaded: Vec::new(),
            covers: std::path::PathBuf::new(),
        };
        let nothing = Device::default();
        (e.watched, e.progress) = (false, Some(0.25));
        assert_eq!(
            episode_value(&device, &e).as_deref(),
            Some("25 Prozent gesehen, geladen")
        );
        e.progress = Some(0.004);
        assert_eq!(episode_value(&nothing, &e), None);
        assert_eq!(episode_value(&device, &e).as_deref(), Some("geladen"));
        e.watched = true;
        assert_eq!(episode_value(&nothing, &e).as_deref(), Some("Gesehen"));

        // On the page: the row keeps its words as the name and carries the state as its value.
        s.device = Arc::new(device);
        s.refresh();
        s.open(0.0);
        for i in 1..90 {
            let _ = s.frame(f64::from(i) * 16.0);
        }
        let row = s
            .a11y_nodes()
            .into_iter()
            .find(|n| n.value.as_deref().is_some_and(|v| v.ends_with("geladen")))
            .expect("the downloaded episode says so");
        assert!(row.label.contains(&e.title), "{}", row.label);
    }

    /// "Mehr" has no "Laden": it is a field of the row, as on the Mac.
    #[test]
    fn the_more_box_has_the_trailer_first_and_no_laden() {
        let mut s = demo();
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..80 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let more = s.frame_of("more").expect("Mehr");
        let (x, y) = (more[0] + more[2] / 2.0, more[1] + more[3] / 2.0);
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 40.0);
        let menu = s.host.sx.menu.boxed().expect("the box is open");
        let labels: Vec<&str> = menu
            .entries
            .iter()
            .filter_map(|e| match e {
                popover::MenuEntry::Item(i) => Some(i.label.as_str()),
                popover::MenuEntry::Separator => None,
            })
            .collect();
        assert_eq!(labels.first(), Some(&"Trailer"));
        assert!(labels.contains(&"Zufällig abspielen"), "{labels:?}");
        assert!(!labels.contains(&"Laden"), "{labels:?}");
    }

    /// The first episode of a shuffled run starts at zero; without an answer the page says so.
    #[test]
    fn a_shuffled_run_starts_with_its_first_episode() {
        let mut s = demo();
        s.start_shuffled(Some("e7".into()));
        let asked = s.play_req.take().expect("the first episode starts");
        assert_eq!((asked.item_id.as_str(), asked.since), ("e7", 0.0));
        assert_eq!(s.log().last().map(String::as_str), Some("play shuffled e7"));
        s.start_shuffled(None);
        assert!(s.play_req.is_none());
        assert_eq!(
            crate::desk::take_hints(),
            ["Die Folge konnte nicht geladen werden."]
        );
    }

    /// The title of the "Mehr" box names the next episode also when another season is open.
    #[test]
    fn the_tag_of_an_episode_is_read_from_the_servers_item() {
        let json =
            r#"{"Id":"e9","Name":"Neun","Type":"Episode","ParentIndexNumber":2,"IndexNumber":9}"#;
        assert_eq!(code_of(json).as_deref(), Some("S2 · F9"));
        assert_eq!(code_of(r#"{"Id":"e9","Name":"Neun"}"#), None);
    }

    #[test]
    fn a_season_the_reader_picked_stays_when_the_fresh_one_arrives() {
        let mut s = demo();
        s.picked_season = true;
        let before = s.vm().seasons().selected.clone();
        let series = s.vm().button().id.clone();
        let other = s
            .vm()
            .seasons()
            .seasons
            .iter()
            .find(|r| Some(&r.id) != before.as_ref())
            .map(|r| r.id.clone());
        s.apply_fresh_season(&series, other, None);
        let _ = s.frame(16.0);
        assert_eq!(s.vm().seasons().selected, before);
    }

    /// With Seerr the list shows every season it knows, in its order: the library's open, the others are asked for or, when they
    /// are on their way, only shown.
    #[test]
    fn seerrs_seasons_join_the_list_and_only_the_missing_ones_can_be_asked_for() {
        let s = demo();
        let seasons = s.vm().seasons();
        let own = seasons.seasons.first().expect("a season").clone();
        let number = own.number.expect("a numbered season");
        let row = |n: i64, on_server: bool, selectable: bool| SeerrSeasonRowInfo {
            number: n,
            title: format!("Staffel {n}"),
            episodes: None,
            badge: swiftly_vm::SeerrBadge {
                kind: swiftly_vm::BadgeKind::Waits,
                word: "wartet".into(),
                line: String::new(),
                progress: None,
                symbol: "clock".into(),
            },
            on_server,
            missing: !on_server,
            selectable,
            selected: false,
            waiting_request: None,
            episode_list: Vec::new(),
        };
        let picker = [
            row(number, true, false),
            row(90, false, true),
            row(91, false, false),
        ];
        let got: Vec<(Action, bool)> = season_entries(&seasons, &picker)
            .into_iter()
            .filter_map(|e| match e {
                popover::MenuEntry::Item(i) => Some((i.action, i.enabled)),
                _ => None,
            })
            .collect();
        assert_eq!(
            got,
            [
                (Action::from("season:0"), true),
                (Action::from("seerr:90"), true),
                (Action::from("seerr:91"), false)
            ]
        );
        assert_eq!(season_entries(&seasons, &[]).len(), seasons.seasons.len());
    }

    /// "Staffel wählen" is the app's sheet at the click: the page under it keeps its place, a season picked there opens.
    #[test]
    fn the_season_list_is_a_box_at_the_click_and_moves_nothing() {
        let mut s = demo();
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..60 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let tab = s.frame_of("tab:0").expect("the season tab");
        let (x, y) = (tab[0] + 10.0, tab[1] + tab[3] / 2.0);
        let row = "ep:0";
        let before = s.frame_of(row).expect("the first episode");
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 40.0);
        for _ in 0..40 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let menu = s.host.sx.menu.boxed().expect("the box is open");
        assert_eq!((menu.at.x, menu.at.y), (x, y), "at the click");
        assert_eq!(menu.title, swiftly_l10n::tr("Staffel wählen"));
        assert_eq!(
            s.frame_of(row),
            Some(before),
            "the episodes stay where they are"
        );
        let seasons = s.vm().seasons();
        let other = seasons
            .seasons
            .iter()
            .position(|r| Some(&r.id) != seasons.selected.as_ref())
            .expect("a second season");
        let [x, y, w, h] = s.frame_of(&format!("season:{other}")).expect("its row");
        s.touch_down(x + w / 2.0, y + h / 2.0, now);
        s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
        assert!(!s.menu_open(), "the choice closes the box");
        assert_eq!(
            s.vm().seasons().selected.as_deref(),
            Some(seasons.seasons[other].id.as_str())
        );
    }

    /// A page tall enough that the first rows of the list stand on it.
    fn tall() -> (SeriesScreen, String, String, f64) {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 1600.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = SeriesScreen::new(env, Cx::deterministic(), Scenario::Ready);
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..80 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let rows = s.vm().episodes();
        let i = rows.rows.iter().position(|e| !e.missing);
        let i = i.expect("an episode");
        (s, rows.rows[i].id.clone(), format!("ep:{i}"), now)
    }

    /// A finished download of episode `id` of the page's series, 900 MB.
    fn on_this_device(s: &SeriesScreen, id: &str, offline: bool) -> Device {
        let mut entry = swiftly_downloads::DownloadItem::new(
            id,
            "u1",
            swiftly_downloads::Art::Episode,
            "Am Meer",
            900_000_000,
            20.0,
        );
        entry.series_identifier = Some(s.vm().button().id.clone());
        entry.season = Some(1);
        entry.episode = Some(4);
        entry.state = swiftly_downloads::DownloadState::Done;
        Device {
            offline,
            done: std::collections::HashSet::from([id.to_owned()]),
            loaded: vec![entry],
            covers: std::path::PathBuf::new(),
        }
    }

    /// Where the node a screen reader calls `label` stands.
    fn named(s: &SeriesScreen, label: &str) -> Option<[f32; 4]> {
        let nodes = s.a11y_nodes();
        let mut all = nodes.iter().flat_map(|n| n.walk());
        all.find(|n| n.label == label).and_then(|n| n.bounds)
    }

    fn click(s: &mut SeriesScreen, at: [f32; 4], now: &mut f64) {
        let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
        s.touch_down(x, y, *now);
        s.touch_up(x, y, *now + 40.0);
        run(s, now);
    }

    fn run(s: &mut SeriesScreen, now: &mut f64) {
        for _ in 0..40 {
            *now += 16.0;
            let _ = s.frame(*now);
        }
    }

    /// F-591: a right click on a loaded episode removes its file, after the question of the Downloads page.
    #[test]
    fn a_loaded_episode_is_removed_by_its_menu_after_the_question() {
        let (mut s, id, key, mut now) = tall();
        let device = on_this_device(&s, &id, false);
        s.set_device(device);
        run(&mut s, &mut now);
        let row = s.frame_of(&key).expect("its row");
        let (x, y) = (row[0] + row[2] / 2.0, row[1] + row[3] / 2.0);
        for answer in [false, true] {
            assert!(s.secondary_click(x, y, now));
            run(&mut s, &mut now);
            assert!(
                !s.tile_entries.contains(&crate::tile_menu::Entry::Load),
                "it is loaded already"
            );
            let remove = named(&s, "Download entfernen").expect("the row of the menu");
            click(&mut s, remove, &mut now);
            let asked = s.host.sx.menu.boxed().expect("the question");
            assert_eq!(asked.title, "1 entfernen \u{00B7} 900 MB");
            assert!(s.device.done.contains(&id), "asking removes nothing");
            if answer {
                let go = named(&s, "Entfernen").expect("the answer");
                click(&mut s, go, &mut now);
            } else {
                assert!(s.back(now));
                run(&mut s, &mut now);
            }
            assert!(!s.menu_open() && s.is_open());
            assert_eq!(s.device.done.contains(&id), !answer);
        }
        assert!(s.device.loaded.is_empty());
        let nodes = s.a11y_nodes();
        let mut all = nodes.iter().flat_map(|n| n.walk());
        assert!(
            !all.any(|n| n.value.as_deref().is_some_and(|v| v.ends_with("geladen"))),
            "no row says it is loaded"
        );
    }

    /// F-591: the same without a server. Its row under the hint has a menu with what needs none, and goes with the file.
    #[test]
    fn without_the_server_a_loaded_episode_is_removed_the_same_way() {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 1600.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = SeriesScreen::new(env, Cx::deterministic(), Scenario::Offline);
        let device = on_this_device(&s, "here1", true);
        s.set_device(device);
        s.open(0.0);
        let mut now = 0.0;
        run(&mut s, &mut now);
        run(&mut s, &mut now);
        let row = s.frame_of("here:0").expect("the row under the hint");
        let (x, y) = (row[0] + row[2] / 2.0, row[1] + row[3] / 2.0);
        assert!(s.secondary_click(x, y, now));
        run(&mut s, &mut now);
        assert_eq!(
            s.tile_entries,
            [
                crate::tile_menu::Entry::Play,
                crate::tile_menu::Entry::Unload
            ]
        );
        let remove = named(&s, "Download entfernen").expect("the row of the menu");
        click(&mut s, remove, &mut now);
        let go = named(&s, "Entfernen").expect("the answer");
        click(&mut s, go, &mut now);
        assert!(s.device.loaded.is_empty());
        assert_eq!(s.frame_of("here:0"), None, "the row goes with the file");
    }

    /// F-596: a similar title of the series page has the same menu.
    #[test]
    fn a_similar_title_has_the_tile_menu() {
        use crate::tile_menu::Entry;
        let (mut s, _, _, mut now) = tall();
        s.set_tab(2);
        run(&mut s, &mut now);
        let f = s.frame_of("similar:0").expect("the tile");
        assert!(s.secondary_click(f[0] + f[2] / 2.0, f[1] + 40.0, now));
        assert!(s.host.sx.menu.is_open());
        let tile = s.vm().more().similar[0].clone();
        assert_eq!(s.tile_id.as_deref(), Some(tile.id.as_str()));
        assert_eq!(s.tile_entries.first(), Some(&Entry::Play));
        assert!(!s.tile_entries.contains(&Entry::Unload));
        s.host.injected.push(Action::from("tmenu:0"));
        run(&mut s, &mut now);
        assert!(!s.menu_open());
        assert_eq!(s.take_play().map(|p| p.item_id), Some(tile.id));
    }

    /// F-596: a begun episode starts at its beginning by right click.
    #[test]
    fn a_begun_episode_can_start_again() {
        let (mut s, _, _, mut now) = tall();
        let rows = s.vm().episodes();
        let begun = |e: &EpisodeRow| !e.missing && e.progress.is_some_and(|p| p > 0.0);
        let i = rows.rows.iter().position(begun).expect("a begun episode");
        let f = s.frame_of(&format!("ep:{i}")).expect("its row");
        assert!(s.secondary_click(f[0] + f[2] / 2.0, f[1] + f[3] / 2.0, now));
        run(&mut s, &mut now);
        let again = named(&s, "Von vorn").expect("the row of the menu");
        click(&mut s, again, &mut now);
        assert!(!s.menu_open());
        let play = s.take_play().expect("it starts");
        assert_eq!(play.item_id, rows.rows[i].id);
        assert!(play.since == 0.0, "at its beginning");
    }

    #[test]
    fn a_press_on_merken_before_the_server_has_answered_does_nothing() {
        use swiftly_vm::WatchlistState;
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = SeriesScreen::new(env, Cx::deterministic(), Scenario::Loading);
        s.open(0.0);
        for i in 0..=60 {
            let _ = s.frame(f64::from(i) * 16.0);
        }
        assert_eq!(s.vm().button().watchlist, WatchlistState::Loading);
        let [x, y, w, h] = s.frame_of("favorite").expect("the field");
        s.touch_down(x + w / 2.0, y + h / 2.0, 1_010.0);
        s.touch_up(x + w / 2.0, y + h / 2.0, 1_040.0);
        let _ = s.frame(1_060.0);
        assert_eq!(s.vm().button().watchlist, WatchlistState::Loading);
    }

    /// The Mac's row has no buttons: nothing shows under the pointer, and the words have the whole width beside the still.
    #[test]
    fn an_episode_row_carries_no_buttons_and_its_words_fill_it() {
        let (mut s, id, key, now) = tall();
        let row = s.frame_of(&key).expect("its row");
        let (x, y) = (row[0] + row[2] / 2.0, row[1] + row[3] / 2.0);
        s.pointer_move(x, y, now);
        let _ = s.frame(now + 400.0);
        for key in ["epload", "epmore"] {
            assert_eq!(s.frame_of(&format!("{key}:{id}")), None, "{key}");
        }
        assert!(s.secondary_click(x, y, now + 420.0));
        assert!(s.menu_open(), "a right click opens the menu");
    }

    /// Every way the row's buttons had is in its menu, in the Mac's order, by right click and by the menu key.
    #[test]
    fn the_menu_key_opens_the_menu_of_the_focused_episode_on_its_first_row() {
        let (mut s, id, key, mut now) = tall();
        assert!(!s.open_menu_at_focus(now), "nothing has the focus yet");
        for _ in 0..80 {
            let _ = s.nav_key(swiftly_ui::NavKey::Tab, true, now);
            let _ = s.nav_key(swiftly_ui::NavKey::Tab, false, now + 8.0);
            now += 16.0;
            let _ = s.frame(now);
            if s.host.ui().focused() == Some(focus_id(key.as_str())) {
                break;
            }
        }
        assert_eq!(s.host.ui().focused(), Some(focus_id(key.as_str())));
        assert!(s.open_menu_at_focus(now), "the menu key opens it");
        assert_eq!(s.host.sx.menu.highlighted(), Some(0));
        assert_eq!(s.tile_id.as_deref(), Some(id.as_str()));
        let tile = s.tile_by_id(&id);
        let cx = crate::tile_menu::context_for(tile.as_ref());
        let entries = crate::tile_menu::entries(Form::Desktop, &cx, tile.as_ref());
        use crate::tile_menu::Entry;
        assert_eq!(entries.first(), Some(&Entry::Play));
        assert!(entries.contains(&Entry::Load), "Laden: {entries:?}");
        assert!(
            entries.contains(&Entry::Watched) || entries.contains(&Entry::Unwatched),
            "{entries:?}"
        );
        assert!(!s.open_menu_at_focus(now), "one menu at a time");
        let _ = s.nav_key(swiftly_ui::NavKey::Enter, true, now + 16.0);
        assert!(!s.menu_open(), "Enter chooses the first row");
        assert!(
            s.play_req.as_ref().is_some_and(|r| r.item_id == id),
            "it plays the episode: {:?}",
            s.log
        );
    }
}
