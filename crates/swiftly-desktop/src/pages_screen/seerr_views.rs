//! The Seerr pages drawn from the core's screens (`swiftly_vm::seerr_io`): the title page with its request sheet, "Meine
//! Anfragen", the search block with the discover rails and the home block. Every word, state and count comes from the
//! core's `info()` records; this file only draws them and names the taps. Component names follow the design's part table
//! (`SeerrMark`, `SeerrTile`, `SeasonPickerRow`, `QuotaLine`, `PrimaryButton`, `RequestRow`, `ArrivalBanner`,
//! `AttentionLine`).

use super::*;
use crate::home::Form;
use swiftly_vm::{
    BadgeKind, ListLoad, PrimaryKind, RowWork, SeerrBadge, SeerrHomeInfo, SeerrPrimary,
    SeerrRequestRow, SeerrRequestsInfo, SeerrSearchInfo, SeerrSeasonRowInfo, SeerrSheetInfo,
    SeerrTileCard, SeerrTitleInfo, SheetPhase, TitleLoad,
};

impl crate::detail_screen::Headed for Data {
    fn head_kind(&self) -> crate::detail_screen::HeadKind {
        use crate::detail_screen::HeadKind;
        match self.body {
            Body::Person(..) | Body::Title(_) => HeadKind::Detail,
            Body::Playlist(..) | Body::Grid { .. } => HeadKind::Grid,
            Body::Discover(_) | Body::Seerr(_) | Body::Requests(..) | Body::Admin(_) => {
                HeadKind::Subpage
            }
        }
    }

    fn glow_tones(
        &self,
        tones_of: &dyn Fn(&swiftly_vm::ImageRef) -> Option<Vec<f64>>,
    ) -> Option<Vec<f64>> {
        match &self.body {
            Body::Requests(_, _, _, _, Some(root)) => root_glow_tones(root, tones_of),
            _ => None,
        }
    }
}

/// `SeerrRequestsPlace.glowImage`: the first picture of the discover rails, else Start's (`StartGlow.image`). A title the
/// library has is drawn with its own cover, so that one gives the colour.
fn root_glow_tones(
    root: &RequestRoot,
    tones_of: &dyn Fn(&swiftly_vm::ImageRef) -> Option<Vec<f64>>,
) -> Option<Vec<f64>> {
    let first = match root {
        RequestRoot::Waiting => None,
        RequestRoot::Ready(data) => {
            let (rails, own) = data.as_ref();
            rails
                .rails
                .first()
                .and_then(|r| r.tiles.first())
                .and_then(|t| {
                    let address = match own.get(&(t.art.clone(), t.tmdb)) {
                        Some(hit) => hit.cover.as_deref(),
                        None => t.poster.as_deref(),
                    };
                    remote(address, swiftly_vm::ImageKind::Poster, 342, 513)
                })
        }
    };
    first
        .and_then(|img| tones_of(&img))
        .or_else(crate::look_glow::start_tones)
}

/// Which section of the core's Home block to draw (the two sit in the Home row order like any other row).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HomePart {
    /// "<Titel> ist da" (a stack when several) and the manager's line.
    Arrival,
    /// "Meine Anfragen".
    Requests,
}

/// The Seerr hit behind a tile (what the shell opens a title page with).
pub(crate) fn hit_of(c: &SeerrTileCard) -> SeerrHit {
    SeerrHit {
        id: c.tmdb,
        art: c.art.clone(),
        title: c.title.clone(),
        year: c.year,
        poster_path: c.poster.clone(),
        backdrop_path: None,
        state: SeerrState::Opened,
    }
}

/// `BadgeKind.tint` (`SeerrBridge+Title.swift`): the quiet text for what can still be asked, the warning for a request that
/// waits, the accent for what is on its way, white for what is there, the error colour for what did not work.
fn badge_colour(kind: BadgeKind) -> swiftly_design::Colour {
    match kind {
        BadgeKind::Waits => crate::look_glow::warning(),
        BadgeKind::Failed | BadgeKind::Declined => color::STATE_ERROR,
        BadgeKind::Fetching | BadgeKind::Partial | BadgeKind::Searching | BadgeKind::Soon => {
            crate::look_glow::accent()
        }
        BadgeKind::Available => color::TEXT_PRIMARY,
        BadgeKind::Requestable | BadgeKind::Blocked => color::TEXT_SECONDARY,
    }
}

/// The icon asset of a core badge symbol (an SF name, as `IconMap.swift` maps it).
fn badge_asset(symbol: &str) -> &'static str {
    match symbol {
        "plus" | "plus.circle" => "plus",
        "clock" => "clock",
        "magnifyingglass" => "magnifying-glass",
        "calendar" => "calendar-blank",
        "arrow.down.circle" => "arrow-circle-down",
        "circle.lefthalf.filled" => "circle-half",
        "checkmark" | "checkmark.circle" => "check",
        "xmark" => "x",
        "exclamationmark.triangle" => "warning",
        "nosign" => "x-circle",
        _ => "film-strip",
    }
}

/// `SeerrBadgeCapsule` on `SwiftlyTileBadgePlate`: the plate at the tile's top right (`badge.tile` 0A0A0B at 78 %, 22 high,
/// radius 8, 6 either side), a 6 pt dot in the state's colour and the word (13 semibold, white), or, for "+" and no word,
/// the symbol in the state's colour.
pub(crate) fn seerr_badge_plate(k: &Kit, b: &SeerrBadge) -> Node {
    let c = badge_colour(b.kind);
    let has_word = !b.word.is_empty() && b.word != "+";
    let inner = if has_word {
        Node::hstack(
            Align::Center,
            Some(4.0),
            vec![
                Node::rect(color(c), 3.0).frame(Some(6.0), Some(6.0), Alignment::CENTER),
                txt(
                    k.cx,
                    &b.word,
                    swiftly_design::TextStyle {
                        size: 13.0,
                        weight: 600,
                        tracking: 0.11,
                        uppercase: false,
                    },
                    color::TEXT_PRIMARY,
                    Some(1),
                )
                // The plate grows to its word like "62 %" ("15. Jan." read "15\u{2026}" in a 39 pt plate, 60 on Catalyst build 61).
                .fixed_size(true, false),
            ],
        )
    } else {
        k.icons.node(badge_asset(&b.symbol), 13.0, true, color(c))
    };
    inner
        .fixed_size(true, false)
        .padding(ins(0.0, 6.0, 0.0, 6.0))
        .frame(None, Some(22.0), Alignment::CENTER)
        .flex_frame(swiftly_layout::FlexFrame {
            min_w: Some(22.0),
            align: Some(Alignment::CENTER),
            ..swiftly_layout::FlexFrame::default()
        })
        .background(
            Node::rect(
                Color::new(10.0 / 255.0, 10.0 / 255.0, 11.0 / 255.0, 0.78),
                8.0,
            ),
            Alignment::CENTER,
        )
}

/// A bar for a running download (0...1).
fn progress_bar(p: f32, w: f32) -> Node {
    let fill = Node::rect(color(crate::look_glow::accent()), 2.0).frame(
        Some((w * p.clamp(0.0, 1.0)).max(2.0)),
        Some(4.0),
        Alignment::LEADING,
    );
    // `Colors.progressTrack`: white at 0.28.
    Node::rect(rgba(color::TEXT_PRIMARY, 0.28), 2.0)
        .frame(Some(w), Some(4.0), Alignment::LEADING)
        .overlay(fill, Alignment::LEADING)
}

/// The two caption lines under a Seerr card and the gap between them: on the desktop the library tile's own
/// (`SwiftlyTile` is the same view for both: title 13 regular, line under it 13, 2 apart), elsewhere the touch captions.
fn caption_styles(k: &Kit) -> (swiftly_design::TextStyle, swiftly_design::TextStyle, f32) {
    if k.lk.form == Form::Desktop {
        let m = crate::browse::metrics(k.env);
        (m.title, m.small, 2.0)
    } else {
        (
            weight(k.lk.tile, 13.0, 500),
            weight(k.lk.small, 12.0, 400),
            1.0,
        )
    }
}

/// The tile width of a Seerr rail and of the tiles beside the library's: Catalyst `Theme.railsWidth` (the 172 poster) on the
/// desktop, the 150 of the phone forms elsewhere.
fn rail_tile_w(k: &Kit) -> f32 {
    if k.lk.form == Form::Desktop {
        k.lk.poster.w
    } else {
        150.0
    }
}

/// One caption line of a Seerr tile: `SwiftlyTile`'s title and line are set in the parts' own typeface, Onest (the Inter line read
/// 2 units wide on "Sommerregen": 77 against 75), the line under it with tabular figures where the tile has them.
fn caption_text(
    k: &Kit,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    tabular: bool,
) -> Node {
    if k.lk.form != Form::Desktop {
        return if tabular {
            crate::home::tabular_text(k.cx, s, st, c, Some(1), swiftly_text::Align::Start)
        } else {
            txt(k.cx, s, st, c, Some(1))
        };
    }
    let style = swiftly_text::TextStyle::from(st).onest();
    let style = if tabular { style.with_tabular() } else { style };
    Node::text(
        k.cx,
        s,
        &style,
        color(c),
        Some(1),
        swiftly_text::Align::Start,
    )
}

/// The picture corner of a Seerr tile: `Theme.cornerTile` of the library tiles on the desktop, 10 elsewhere.
fn tile_corner(k: &Kit) -> f32 {
    if k.lk.form == Form::Desktop {
        crate::browse::metrics(k.env).corner
    } else {
        10.0
    }
}

/// `SeerrTile` of the core's card: the picture in full colour, the status plate top right, title, "2019 · Serie".
pub(crate) fn seerr_tile_card(k: &Kit, t: &SeerrTileCard, key: &str) -> Node {
    seerr_tile_card_w(k, t, key, rail_tile_w(k))
}

/// [`seerr_tile_card`] at the width `w` (the grid's flexible column; the picture is 2:3).
pub(crate) fn seerr_tile_card_w(k: &Kit, t: &SeerrTileCard, key: &str, w: f32) -> Node {
    let h = (w * 1.5).round();
    let round = if t.art == "person" {
        w / 2.0
    } else {
        tile_corner(k)
    };
    let mut img = k.art.node_plate(
        remote(t.poster.as_deref(), swiftly_vm::ImageKind::Poster, 342, 513).as_ref(),
        &t.title,
        w,
        h,
        round,
    );
    // `SeerrTile`: full colour cover, the mark at the top right (`badgeInset` 6).
    if let Some(b) = &t.badge {
        img = img.overlay(
            seerr_badge_plate(k, b).padding(ins(6.0, 0.0, 0.0, 6.0)),
            Alignment::TOP_TRAILING,
        );
    }
    // `SwiftlyTile(progress:)`: the shade and the accent line of a running download (62 %).
    if let Some(p) = t
        .badge
        .as_ref()
        .and_then(|b| b.progress)
        .filter(|_| k.lk.form == Form::Desktop)
    {
        img = img.overlay(
            crate::home::tile_progress(w, round, p),
            Alignment::BOTTOM_LEADING,
        );
    }
    let kind = match t.art.as_str() {
        "tv" => swiftly_l10n::tr("Serie"),
        "person" => swiftly_l10n::tr("Person"),
        "collection" => swiftly_l10n::tr("Sammlung"),
        _ => swiftly_l10n::tr("Film"),
    };
    let sub = t
        .year
        .map_or(kind.to_owned(), |y| format!("{y} \u{b7} {kind}"));
    let (cap_title, cap_small, cap_gap) = caption_styles(k);
    let n = Node::vstack(
        Align::Start,
        Some(8.0),
        vec![
            img,
            Node::vstack(
                Align::Start,
                Some(cap_gap),
                vec![
                    caption_text(k, &t.title, cap_title, color::TEXT_SECONDARY, false).frame(
                        Some(w),
                        None,
                        Alignment::LEADING,
                    ),
                    // Tabular figures except on a person's tile (`monospacedSubtitle: mode != .person`).
                    caption_text(k, &sub, cap_small, color::TEXT_TERTIARY, t.art != "person")
                        .frame(Some(w), None, Alignment::LEADING),
                ],
            ),
        ],
    )
    .key(key)
    .a11y_label(swiftly_ui::a11y::Role::Button, t.announcement.clone());
    if t.art == "person" || t.art == "collection" {
        n
    } else {
        let n = n
            .on_tap(Action::from(key))
            .hover_grow()
            .press_style(PressStyle::Button);
        if k.lk.form == Form::Desktop {
            // After 150 ms of rest the title behind the tile is fetched ahead, as on the library's tiles.
            n.on_hover_rest(Action::from(format!("rest:{key}").as_str()))
        } else {
            n
        }
    }
}

/// Size of a [`seerr_tile_card`]: the 2:3 picture, 8, the two lines of text.
pub(crate) fn seerr_card_size(k: &Kit) -> Size {
    seerr_card_size_w(k, rail_tile_w(k))
}

/// [`seerr_card_size`] at the width `w`.
pub(crate) fn seerr_card_size_w(k: &Kit, w: f32) -> Size {
    Size::new(
        w,
        (w * 1.5).round() + 8.0 + {
            let (a, b, gap) = caption_styles(k);
            // The lines are Onest on the desktop (`caption_text`), taller than Inter's by 0.065 em.
            let line = |st: swiftly_design::TextStyle| {
                let st = swiftly_text::TextStyle::from(st);
                let st = if k.lk.form == Form::Desktop {
                    st.onest()
                } else {
                    st
                };
                k.cx.measure_text("Ag", &st, Some(1), swiftly_layout::Proposal::NIL)
                    .h
            };
            line(a) + gap + line(b)
        },
    )
}

/// Builds tile `i` of `tiles` with key `{prefix}:{i}` from owned parts, for the lazy rows and rails (which build a tile
/// only when it nears the window, so only those ask for their picture).
pub(crate) fn card_builder(
    k: &Kit,
    tiles: &[SeerrTileCard],
    prefix: &str,
    own: &Own,
    w: f32,
) -> impl Fn(usize) -> Node + 'static {
    let (cx, env, icons, art) = (k.cx.clone(), *k.env, k.icons.clone(), k.art.clone());
    let (tiles, prefix, own) = (Arc::new(tiles.to_vec()), prefix.to_owned(), own.clone());
    move |i| {
        let k = Kit {
            cx: &cx,
            env: &env,
            lk: look(&env),
            art: &art,
            icons: &icons,
            hold_mood: false,
        };
        let key = format!("{prefix}:{i}");
        match own.get(&(tiles[i].art.clone(), tiles[i].tmdb)) {
            Some(hit) => own_tile_card(&k, &tiles[i], hit, &key, w),
            None => seerr_tile_card_w(&k, &tiles[i], &key, w),
        }
    }
}

/// What the library has of the rails' titles, by art and TMDB id.
pub(crate) type Own = std::collections::BTreeMap<(String, i64), swiftly_vm::LibraryHit>;

/// A rail title the own library has (`SeerrDiscoverView.tile`): the normal poster tile with the item's own cover, the title in
/// white and the year under it, the library's own mark (no Seerr status mark).
fn own_tile_card(
    k: &Kit,
    t: &SeerrTileCard,
    hit: &swiftly_vm::LibraryHit,
    key: &str,
    w: f32,
) -> Node {
    let h = (w * 1.5).round();
    let cover = hit.cover.as_deref().map(|a| swiftly_vm::ImageRef {
        address: a.to_owned(),
        kind: swiftly_vm::ImageKind::Poster,
        wanted_width: 342,
        wanted_height: 513,
    });
    let mut img = k
        .art
        .node_for(cover.as_ref(), false, &t.title, w, h, tile_corner(k));
    // `SwiftlyTile(item:)`: the one mark at the top right (`DisplayRules.tileMark`: check, "4 offen", "2 Staffeln").
    if let Some(mark) = hit
        .mark
        .as_ref()
        .and_then(|m| crate::browse::tile_mark_of(k.cx, k.icons, std::slice::from_ref(m)))
    {
        img = img.overlay(mark, Alignment::TOP_TRAILING);
    }
    // `SwiftlyTile(item:)`: the user's watch progress as the shade and the accent line (`SeerrDiscoverView.tile`).
    if let Some(p) = hit.progress.filter(|_| k.lk.form == Form::Desktop) {
        img = img.overlay(
            crate::home::tile_progress(w, tile_corner(k), p),
            Alignment::BOTTOM_LEADING,
        );
    }
    let (cap_title, cap_small, cap_gap) = caption_styles(k);
    let mut lines = vec![
        caption_text(k, &t.title, cap_title, color::TEXT_PRIMARY, false).frame(
            Some(w),
            None,
            Alignment::LEADING,
        ),
    ];
    // The Mac prints the library item's own year (`item.productionYear`), not Seerr's.
    if let Some(y) = hit.year.or(t.year) {
        lines.push(
            // `SwiftlyTile(monospacedSubtitle: mode != .person)`: the year in tabular figures (the plain ones read 26 pt wide
            // where Catalyst build 61 draws 31).
            caption_text(k, &y.to_string(), cap_small, color::TEXT_TERTIARY, true).frame(
                Some(w),
                None,
                Alignment::LEADING,
            ),
        );
    }
    Node::vstack(
        Align::Start,
        Some(8.0),
        vec![img, Node::vstack(Align::Start, Some(cap_gap), lines)],
    )
    .key(key)
    .a11y_label(swiftly_ui::a11y::Role::Button, t.title.clone())
    .on_tap(Action::from(key))
    .hover_grow()
    .press_style(PressStyle::Button)
}

/// The tiles in rows of `per`, keys `{prefix}:{index}`, built a row at a time when the row nears the window (the library
/// grids' `lazy_rows`; the tv builds every row).
pub(crate) fn seerr_card_grid(k: &Kit, tiles: &[SeerrTileCard], per: usize, prefix: &str) -> Node {
    let card = seerr_card_size(k);
    seerr_card_grid_w(k, tiles, per, prefix, card.w, 16.0, 20.0)
}

/// [`seerr_card_grid`] with the grid's own column width, gap and row gap (the search page's flexible columns).
pub(crate) fn seerr_card_grid_w(
    k: &Kit,
    tiles: &[SeerrTileCard],
    per: usize,
    prefix: &str,
    w: f32,
    gap: f32,
    row_gap: f32,
) -> Node {
    let per = per.max(1);
    let card = seerr_card_size_w(k, w);
    let row = Size::new(per as f32 * card.w + (per - 1) as f32 * gap, card.h);
    crate::browse::lazy_rows(
        k.lk.form != Form::Tv,
        tiles.len(),
        per,
        gap,
        row_gap,
        row,
        card_builder(k, tiles, prefix, &Own::new(), w),
    )
}

fn sub_heading(k: &Kit, text: &str) -> Node {
    txt(
        k.cx,
        text,
        weight(k.lk.body, 15.0, 600),
        color::TEXT_SECONDARY,
        Some(1),
    )
}

/// The films and series of the search answer in one list (`SeerrSearchFlow.tiles`), the desktop's single grid (keys `seerr-0:{i}`).
pub(crate) fn outside_tiles(info: &SeerrSearchInfo) -> Vec<SeerrTileCard> {
    info.groups
        .iter()
        .filter(|g| {
            matches!(
                g.kind,
                swiftly_vm::SearchGroupKind::Movies | swiftly_vm::SearchGroupKind::Series
            )
        })
        .flat_map(|g| g.tiles.iter().cloned())
        .collect()
}

/// The title of a block of the search page with its count at the far edge (`SearchView.blockTitle`: `Theme.rail` with
/// `Theme.lockRail`, `CountMark`); no count for nothing.
fn block_title(k: &Kit, title: &str, count: i64) -> Node {
    let mut row = vec![
        txt(
            k.cx,
            title,
            swiftly_design::tokens::touch::text::RAIL,
            color::TEXT_PRIMARY,
            Some(1),
        ),
        Node::rest(),
    ];
    if count > 0 {
        row.push(crate::browse::count_mark(k.cx, count, false));
    }
    Node::hstack(Align::Center, Some(8.0), row)
}

/// The search block "Noch nicht auf deinem Server": the core's groups of dimmed tiles, or the offline line with its retry,
/// or the "Auch nicht bei Seerr" line. Keys `seerr-{group}:{index}`. Draws nothing when the core has nothing to say.
pub(crate) fn search_block(
    k: &Kit,
    info: &SeerrSearchInfo,
    per: usize,
    alone: bool,
) -> Option<Node> {
    let edge = k.lk.edge;
    // Catalyst: `blockTitle` pads 16 above (`Spacing.lg`) and `.padding(.top, Spacing.sm)` adds 8, with or without own hits above.
    let top = if k.lk.form == Form::Desktop {
        24.0
    } else if alone {
        30.0
    } else {
        40.0
    };
    let mut kids: Vec<Node> = Vec::new();
    // The Mac (`SearchView`) draws the films and series of every group as one grid under the block's title, counted
    // together; people and collections show only when the own library has them. Other forms keep the core's groups.
    let flat = k.lk.form == Form::Desktop;
    let outside = outside_tiles(info);
    let has_tiles = if flat {
        !outside.is_empty()
    } else {
        info.groups.iter().any(|g| !g.tiles.is_empty())
    };
    if has_tiles {
        kids.push(
            block_title(
                k,
                &info.block_title,
                if flat {
                    outside.len() as i64
                } else {
                    info.count
                },
            )
            .padding(ins(top, edge, 0.0, edge)),
        );
        if flat {
            // Catalyst `seerrGrid`: the library's flexible columns (`Theme.columns`), 12 apart, 32 between rows.
            let g = crate::browse::grid(&crate::browse::metrics(k.env), k.env.size.w);
            kids.push(
                seerr_card_grid_w(
                    k,
                    &outside,
                    g.columns,
                    "seerr-0",
                    g.w,
                    g.gap,
                    crate::browse::metrics(k.env).row_gap,
                )
                .padding(ins(10.0, edge, 10.0, edge)),
            );
        } else {
            let many = info.groups.len() > 1;
            for (gi, g) in info.groups.iter().enumerate() {
                if g.tiles.is_empty() {
                    continue;
                }
                let mut col = Vec::new();
                if many {
                    col.push(sub_heading(k, &g.title));
                }
                col.push(seerr_card_grid(k, &g.tiles, per, &format!("seerr-{gi}")));
                kids.push(
                    Node::vstack(Align::Start, Some(12.0), col).padding(ins(16.0, edge, 0.0, edge)),
                );
            }
        }
    } else if let Some(e) = &info.error {
        if k.lk.form == Form::Desktop {
            // One calm box, one way out (`SearchView.offlineBox`): a `SwiftlyNotice` line (glyph 15 and the 13 caption, tertiary,
            // 8 apart, within the form width 420), then the secondary button over the reading width (700 with the margins).
            let line = Node::hstack(
                Align::Center,
                Some(8.0),
                vec![
                    k.icons
                        .node("wifi-slash", 15.0, true, color(color::TEXT_TERTIARY))
                        .frame(Some(20.0), None, Alignment::CENTER),
                    txt(
                        k.cx,
                        e,
                        swiftly_design::TextStyle {
                            size: 13.0,
                            weight: 400,
                            tracking: 0.1,
                            uppercase: false,
                        },
                        color::TEXT_TERTIARY,
                        Some(3),
                    )
                    .layout_priority(1.0),
                ],
            )
            .frame(None, None, Alignment::LEADING)
            .flex_frame(swiftly_layout::FlexFrame {
                max_w: Some(420.0),
                align: Some(Alignment::LEADING),
                ..swiftly_layout::FlexFrame::default()
            });
            let retry = crate::forms::button(
                k.cx,
                k.icons,
                &crate::forms::fm(k.env),
                "seerr-retry",
                swiftly_l10n::tr("Erneut versuchen"),
                None,
                false,
                false,
                true,
            );
            // Beside own hits the block's title stands over it, alone it follows the status page 8 below.
            if !alone {
                kids.push(block_title(k, &info.block_title, 0).padding(ins(top, edge, 10.0, edge)));
            }
            kids.push(
                Node::vstack(Align::Start, Some(12.0), vec![line, retry])
                    .padding(ins(if alone { 8.0 } else { 0.0 }, edge, 10.0, edge))
                    .flex_frame(swiftly_layout::FlexFrame {
                        max_w: Some(700.0),
                        align: Some(Alignment::LEADING),
                        ..swiftly_layout::FlexFrame::default()
                    }),
            );
        } else {
            // One calm box, one way out (`SearchView.offlineBox`): the line, then the retry under it.
            kids.push(
                Node::vstack(
                    Align::Start,
                    Some(12.0),
                    vec![
                        txt(
                            k.cx,
                            e,
                            weight(k.lk.body, 15.0, 400),
                            color::TEXT_SECONDARY,
                            Some(3),
                        )
                        .padding(ins(13.0, 14.0, 13.0, 14.0))
                        .background(
                            Node::rect(color(color::SURFACE_CONTROL), 12.0),
                            Alignment::CENTER,
                        ),
                        txt(
                            k.cx,
                            swiftly_l10n::tr("Erneut versuchen"),
                            weight(k.lk.body, 15.0, 500),
                            crate::look_glow::accent(),
                            Some(1),
                        )
                        .key("seerr-retry")
                        .on_tap(Action::from("seerr-retry")),
                    ],
                )
                .padding(ins(top, edge, 0.0, edge)),
            );
        }
    } else if let Some(line) = &info.nothing_line {
        kids.push(
            txt(
                k.cx,
                line,
                weight(k.lk.body, 15.0, 400),
                color::TEXT_TERTIARY,
                Some(2),
            )
            .padding(ins(top, edge, 0.0, edge)),
        );
    }
    (!kids.is_empty()).then(|| Node::vstack(Align::Start, Some(0.0), kids))
}

/// The room between `LIB_TOP` and the first rail's title.
pub(crate) const RAILS_AIR: f32 = 23.1;

/// The discover rails of the empty search page (`DiscoverView`): a heading and a row of tiles each, keys `rail-{r}:{i}`.
/// `air` is the room above the first title.
pub(crate) fn discover_rails(
    k: &Kit,
    rails: &swiftly_vm::SeerrDiscoverRails,
    own: &Own,
    air: f32,
) -> Option<Node> {
    let kids: Vec<Node> = rails
        .rails
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.tiles.is_empty())
        .map(|(ri, r)| {
            crate::detail_screen::segment_lazy(
                k,
                &format!("rail-{ri}"),
                &r.title,
                r.tiles.len(),
                seerr_card_size(k),
                // Catalyst `Theme.tileSpacing`.
                12.0,
                // The tile's own height: the Mac's `PagingRail` is as tall as its tiles (a fixed 36 for the captions left
                // the next rail 2.5 pt low).
                seerr_card_size(k).h,
                card_builder(
                    k,
                    &r.tiles,
                    &format!("rail-{ri}"),
                    own,
                    seerr_card_size(k).w,
                ),
            )
        })
        .collect();
    (!kids.is_empty()).then(|| {
        // Measured against Catalyst build 61 with Onest as the one face: the first title [`RAILS_AIR`] under `LIB_TOP`, the rails
        // 27.8 apart (their hover room included; the pictures 1.5 nearer their title, see `segment_row`).
        Node::vstack(Align::Start, Some(27.8), kids).padding(ins(air, 0.0, 0.0, 0.0))
    })
}

// ---- the title page and its sheet ---------------------------------------------------------------------------------

/// The action of the title page's head (`SeerrDetailView.primaryBlock`): the page's one big button, white with a plus while the title
/// can be asked for. A status (asked for, on its way) and a reached limit stand as the same button, locked; the quota line
/// stands under it while there is something to ask for or the limit is the reason.
fn head_button(k: &Kit, p: &SeerrPrimary, quota: Option<&str>) -> Option<Node> {
    if p.kind == PrimaryKind::Hidden {
        return None;
    }
    let w = crate::detail_screen::CATALYST_PRIMARY_WIDTH;
    let on = p.kind == PrimaryKind::Request && p.enabled;
    let (fg, fill) = if on {
        (crate::look_glow::on_accent(), Color::WHITE)
    } else {
        (color::TEXT_TERTIARY, color(color::SURFACE_CONTROL))
    };
    let mut row = Vec::new();
    let symbol = match p.kind {
        PrimaryKind::Request => Some("plus"),
        PrimaryKind::Requested => Some("check"),
        _ => None,
    };
    if let Some(symbol) = symbol {
        row.push(k.icons.node(symbol, 15.0, true, color(fg)));
    }
    row.push(crate::detail_screen::txt_onest(
        k.cx,
        &p.text,
        weight(k.lk.body, 17.0, 600),
        fg,
        Some(1),
    ));
    let button = Node::hstack(Align::Center, Some(8.0), row)
        .frame(Some(w), Some(52.0), Alignment::CENTER)
        .background(Node::rect(fill, 16.0), Alignment::CENTER)
        .a11y_label(swiftly_ui::a11y::Role::Button, p.text.as_str())
        .key("primary");
    let button = if on {
        button
            .on_tap(Action::from("primary"))
            .hover_surface(rgba(color::SURFACE_BASE, 0.10), 16.0)
            .press_style(PressStyle::Primary)
    } else {
        button
    };
    let mut block = vec![button];
    if matches!(p.kind, PrimaryKind::Request | PrimaryKind::Locked) {
        block.push(quota_line(k, quota, p.kind == PrimaryKind::Locked, w));
    }
    Some(Node::vstack(Align::Start, Some(8.0), block))
}

/// What a season that is not on the server shows in "Staffel wählen" (`SeasonPickerEntry` with a badge): its name very quiet,
/// its state as the tile's capsule at the end; and the words a screen reader says.
pub(crate) fn season_face(k: &Kit, r: &SeerrSeasonRowInfo) -> (Node, String) {
    use crate::forms::mac;
    let style = swiftly_design::TextStyle {
        size: 17.0,
        weight: 400,
        tracking: 0.02,
        uppercase: false,
    };
    let name = crate::forms::text_ct(
        k.cx,
        &r.title,
        style,
        color::TEXT_TERTIARY,
        Some(1),
        swiftly_text::Align::Start,
    );
    let row = Node::hstack(
        Align::Center,
        Some(mac::ROW_GAP),
        vec![
            Node::fixed(mac::ICON_COLUMN, 0.0),
            name,
            Node::rest(),
            seerr_badge_plate(k, &r.badge),
        ],
    )
    .padding(ins(0.0, mac::ROW_PAD_H, 0.0, mac::ROW_PAD_H));
    let word = if r.badge.line.is_empty() {
        &r.badge.word
    } else {
        &r.badge.line
    };
    (row, format!("{}, {word}", r.title))
}

/// "Staffel wählen" (`SeasonPickerHost` with the core's rows): the season's name very quiet, at the end its state as the tile's
/// capsule. A season that can be asked for closes the list and opens the request sheet.
fn season_list(k: &Kit, rows: &[SeerrSeasonRowInfo], at: (f32, f32)) -> Node {
    use crate::forms::mac;
    let h = 2.0 * mac::ROW_PAD_V + crate::forms::onest_line(17.0);
    let kids = rows
        .iter()
        .map(|r| {
            let (row, label) = season_face(k, r);
            if !r.selectable {
                return wide(row, Alignment::LEADING).frame(None, Some(h), Alignment::LEADING);
            }
            crate::load_panel::press_row(
                row,
                Alignment::LEADING,
                h,
                &crate::forms::fm(k.env),
                &format!("season:{}", r.number),
                &label,
            )
        })
        .collect();
    let mut sheet = crate::load_panel::ClickSheet::new(k.cx, swiftly_l10n::tr("Staffel wählen"))
        .closing("season-close");
    sheet.list(kids, "sheet-list");
    sheet.line();
    sheet.node(k.env, Some(at))
}

/// One season of the request sheet (`RequestSheet.seasonRow`): title, "· 8 Folgen", at the end the round check (a season that can
/// be asked for) or its state in a word (already there, waiting, ...). A season that cannot be asked for stays quiet.
fn season_picker_row(k: &Kit, r: &SeerrSeasonRowInfo, key: &str) -> Node {
    let fg = if r.selectable {
        color::TEXT_PRIMARY
    } else {
        color::TEXT_TERTIARY
    };
    let small = |s: &str| {
        txt(
            k.cx,
            s,
            weight(k.lk.small, 13.0, 400),
            color::TEXT_TERTIARY,
            Some(1),
        )
    };
    let mut kids = vec![txt(
        k.cx,
        &r.title,
        weight(k.lk.body, 15.0, 400),
        fg,
        Some(1),
    )];
    if let Some(e) = &r.episodes {
        kids.push(small(&format!("\u{b7} {e}")));
    }
    kids.push(Node::rest());
    if r.selectable {
        let (glyph, tint) = if r.selected {
            ("check-circle.fill", crate::look_glow::accent())
        } else {
            ("circle", color::TEXT_TERTIARY)
        };
        kids.push(k.icons.node(glyph, 20.0, !r.selected, color(tint)));
    } else if r.badge.word.is_empty() {
        kids.push(small(&r.badge.line));
    } else {
        kids.push(small(&r.badge.word));
    }
    sheet_row(k, kids, &r.title, r.selectable.then_some(key))
}

/// `Size.rowPick`: the height of every row of the request sheet.
const SHEET_ROW: f32 = 52.0;

/// A row of the request sheet, 20 in from the edges, 8 between its parts; with a `key` it can be clicked.
fn sheet_row(k: &Kit, kids: Vec<Node>, label: &str, key: Option<&str>) -> Node {
    let row = Node::hstack(Align::Center, Some(8.0), kids).padding(ins(0.0, 20.0, 0.0, 20.0));
    match key {
        Some(key) => crate::load_panel::press_row(
            row,
            Alignment::LEADING,
            SHEET_ROW,
            &crate::forms::fm(k.env),
            key,
            label,
        ),
        None => wide(row, Alignment::LEADING).frame(None, Some(SHEET_ROW), Alignment::LEADING),
    }
}

/// A row of the sheet with a label at the start and something at the end (`adminRow` / `choiceRow`).
fn sheet_line(k: &Kit, label: &str, end: Vec<Node>, key: Option<&str>) -> Node {
    let mut kids = vec![txt(
        k.cx,
        label,
        weight(k.lk.body, 15.0, 400),
        color::TEXT_PRIMARY,
        Some(1),
    )];
    kids.push(Node::rest());
    kids.extend(end);
    sheet_row(k, kids, label, key)
}

/// Where the sheet over a title page stands and how far its season list goes on.
#[derive(Clone, Copy, Default)]
pub(crate) struct SheetPlace {
    /// The click that opened it.
    pub at: Option<(f32, f32)>,
    /// The choice over it (true: quality, false: folder) and its click.
    pub pick: Option<(bool, (f32, f32))>,
}

/// The request sheet (`RequestSheet`) in the Mac's box at the click: the title, the seasons to tick (a series), the
/// administrator's 4K switch and the quality and folder rows, the quota line and a refusal, a hairline and the one action as
/// a line of text; a click beside it or Escape closes it. Keys `sheet:season:N`, `sheet:4k`, `sheet:quality`,
/// `sheet:folder`, `sheet:confirm`, `sheet-close`, `sheet:pick:N`, `sheet-pick-close`.
pub(crate) fn request_sheet(k: &Kit, s: &SeerrSheetInfo, place: SheetPlace) -> Node {
    let mut sheet = crate::load_panel::ClickSheet::new(k.cx, &s.title).closing("sheet-close");
    if !s.rows.is_empty() {
        let rows = s
            .rows
            .iter()
            .map(|r| season_picker_row(k, r, &format!("sheet:season:{}", r.number)))
            .collect();
        sheet.list(rows, "sheet-list");
    }
    if let Some(t) = &s.four_k {
        let end = vec![crate::forms::toggle_switch_mac(t.on, true)];
        sheet.push(sheet_line(k, &t.label, end, Some("sheet:4k")));
    }
    for (row, key) in [(&s.quality, "sheet:quality"), (&s.folder, "sheet:folder")] {
        if let Some(c) = row {
            let end = vec![
                txt(
                    k.cx,
                    &c.value,
                    weight(k.lk.small, 13.0, 400),
                    color::TEXT_SECONDARY,
                    Some(1),
                ),
                k.icons
                    .node("caret-right", 11.0, false, color(color::TEXT_TERTIARY)),
            ];
            // A reserved row (choices still being read) stands but does not open an empty list.
            let key = (!c.options.is_empty()).then_some(key);
            sheet.push(sheet_line(k, &c.label, end, key));
        }
    }
    // The line's room is there while it can still fill in; without a limit nothing will ever come into it.
    if s.quota_loading || s.quota_line.is_some() || s.error.is_some() {
        let top = if s.rows.is_empty() { 0.0 } else { 12.0 };
        let below = if s.error.is_some() { 4.0 } else { 12.0 };
        let line = quota_line(
            k,
            s.quota_line.as_deref(),
            s.quota_warning,
            crate::load_panel::CLICK_W - 2.0 * crate::load_panel::CLICK_EDGE,
        );
        sheet.push(line.padding(ins(top, 20.0, below, 20.0)));
        if let Some(e) = &s.error {
            let small = weight(k.lk.small, 13.0, 400);
            sheet.text(k.cx, e, small, crate::look_glow::warning(), (0.0, 12.0));
        }
    }
    sheet.line();
    let (key, tone) = if s.primary.enabled {
        (Some("sheet:confirm"), crate::look_glow::accent())
    } else {
        (None, color::TEXT_TERTIARY)
    };
    let f = crate::forms::fm(k.env);
    sheet.word(k.cx, &f, key, &s.primary.text, tone, SHEET_ROW);
    let sheet = sheet.node(k.env, place.at);
    let pick = place.pick.and_then(|(quality, at)| {
        let row = if quality { &s.quality } else { &s.folder }.as_ref()?;
        let entries: Vec<(String, bool)> = row
            .options
            .iter()
            .map(|o| (o.name.clone(), o.id == row.selected))
            .collect();
        Some(crate::load_panel::choice_sheet(
            k.cx,
            k.icons,
            k.env,
            Some(at),
            &row.label,
            &entries,
            "sheet:pick:",
            "sheet-pick-close",
        ))
    });
    crate::desk::over(sheet, pick, Alignment::TOP_LEADING)
}

/// `QuotaLine`, `w` wide: 13 in the quiet font colour, the warning with its triangle; its room is kept while
/// there is nothing to say.
pub(crate) fn quota_line(k: &Kit, text: Option<&str>, warning: bool, w: f32) -> Node {
    let c = if warning {
        crate::look_glow::warning()
    } else {
        color::TEXT_SECONDARY
    };
    let small = weight(k.lk.small, 13.0, 400);
    let mark = warning && text.is_some();
    let words = if mark { w - 13.0 - 4.0 } else { w };
    let mut kids = Vec::new();
    if mark {
        kids.push(k.icons.node("warning", 13.0, true, color(c)).a11y_hidden());
    }
    let shown = text.unwrap_or(" ");
    kids.push(
        crate::forms::text_ct(k.cx, shown, small, c, None, swiftly_text::Align::Start).frame(
            Some(words),
            None,
            Alignment::LEADING,
        ),
    );
    Node::hstack(Align::Center, Some(4.0), kids)
}

/// The rows of the open season (`SeerrEpisodes` without its heading): the library page's row (`EpisodesRowsLayout`) in one column,
/// the still 148 x 83, beside it "N. Name" and the runtime with the day. A row has no action.
fn episode_rows(k: &Kit, season: &SeerrSeasonRowInfo) -> Node {
    use crate::series_screen::{CAT_EPISODE_COLUMN, CAT_STILL};
    let edge = k.lk.edge;
    let (w, h) = CAT_STILL;
    let cell = CAT_EPISODE_COLUMN.min(k.env.size.w);
    let text_w = (cell - 2.0 * edge - w - 12.0).max(60.0);
    let rows = season
        .episode_list
        .iter()
        .map(|e| {
            let key = format!("episode:{}:{}", season.number, e.number);
            let still = k.art.node_for(
                remote(
                    e.still.as_deref(),
                    swiftly_vm::ImageKind::Backdrop,
                    300,
                    169,
                )
                .as_ref(),
                true,
                &key,
                w,
                h,
                16.0,
            );
            let line = |s: &str, size: f32, bold: u16, c, lines| {
                crate::detail_screen::txt_onest(
                    k.cx,
                    s,
                    weight(k.lk.small, size, bold),
                    c,
                    Some(lines),
                )
                .frame(Some(text_w), None, Alignment::LEADING)
            };
            let text = vec![
                line(
                    &format!("{}. {}", e.number, e.title),
                    15.0,
                    600,
                    color::TEXT_PRIMARY,
                    2,
                ),
                line(&e.meta, 12.0, 400, color::TEXT_TERTIARY, 1),
            ];
            Node::hstack(
                Align::Start,
                Some(12.0),
                vec![still, Node::vstack(Align::Start, Some(4.0), text)],
            )
            .padding(ins(14.0, edge, 14.0, edge))
            .frame(Some(cell), None, Alignment::TOP_LEADING)
            .key(key.as_str())
        })
        .collect();
    Node::vstack(Align::Start, Some(0.0), rows)
}

/// What the page of a title the server does not have shows: the core's record, the tile it was opened from (its words and
/// picture stand until the record is there), the account's quota line and the season whose episodes were picked.
#[derive(Clone, PartialEq)]
pub(crate) struct TitlePart {
    pub(crate) info: SeerrTitleInfo,
    pub(crate) hit: SeerrHit,
    pub(crate) quota: Option<String>,
    pub(crate) season: Option<i64>,
}

impl TitlePart {
    pub(crate) fn title(&self) -> &str {
        if self.info.title.is_empty() {
            &self.hit.title
        } else {
            &self.info.title
        }
    }

    /// The year, runtime and genre; before they are there only what the title is.
    fn secondary(&self) -> String {
        if !self.info.secondary_line.is_empty() {
            self.info.secondary_line.clone()
        } else if self.hit.is_series() {
            swiftly_l10n::tr("Serie").to_owned()
        } else {
            swiftly_l10n::tr("Film").to_owned()
        }
    }
}

/// The title page of a title that is not on the server (`SeerrDetailView`): head with backdrop, state line, one primary
/// button, the seasons with their status, the cast, the suggestions; the request sheet lies over it.
pub(crate) fn title_page(
    k: &Kit,
    part: &TitlePart,
    address: &str,
    sx: &UiState,
    place: SheetPlace,
) -> (Node, Option<Node>) {
    let i = &part.info;
    let edge = k.lk.edge;
    // The head is the library detail page's own (`detail_screen::hero`, `SeriesPageFrame`): it stands from the first frame with the
    // tile's words and picture, and the record fills it in place.
    let backdrop = part.hit.backdrop(1280);
    let head = crate::detail_screen::Head {
        id: format!("seerr:{}", i.tmdb),
        image: remote(
            i.backdrop
                .as_deref()
                .or(i.poster.as_deref())
                .or(backdrop.as_deref()),
            swiftly_vm::ImageKind::Backdrop,
            1280,
            720,
        ),
        title: part.title().to_owned(),
        secondary: part.secondary(),
        overview: i.overview.clone().filter(|t| !t.is_empty()),
        ..Default::default()
    };
    let mut chips = Vec::new();
    if let Some(r) = i.rating.filter(|r| *r > 0.0) {
        chips.push(crate::detail_screen::mark(
            k,
            Some(("star.fill", color(color::TEXT_SECONDARY))),
            &swiftly_vm::rating_text(r, swiftly_l10n::current_locale().language()),
            color::TEXT_SECONDARY,
            400,
            rgba(color::TEXT_SECONDARY, 0.15),
        ));
    }
    if let Some(b) = &i.badge {
        // `ProofRow(own:)`: the state in the quiet tone of every other fact.
        chips.push(crate::detail_screen::mark(
            k,
            Some((badge_asset(&b.symbol), color(color::TEXT_SECONDARY))),
            &b.line,
            color::TEXT_SECONDARY,
            400,
            rgba(color::TEXT_SECONDARY, 0.15),
        ));
    }
    let mut buttons = vec![
        Node::hstack(Align::Center, Some(8.0), chips)
            .frame(None, Some(26.0), Alignment::LEADING)
            .padding(ins(20.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(b) = head_button(k, &i.primary, part.quota.as_deref()) {
        buttons.push(b.padding(ins(20.0, 0.0, 0.0, 0.0)));
    }
    if let Some(d) = crate::detail_screen::description(k, &head, sx.overview_open) {
        // `sm` under the action block plus `blockGap` 20.
        buttons.push(d.padding(ins(28.0, 0.0, 0.0, 0.0)));
    }
    let hero = if k.lk.form == Form::Touch {
        let below =
            Node::vstack(Align::Start, Some(0.0), buttons).padding(ins(16.0, edge, 0.0, edge));
        Node::vstack(
            Align::Start,
            Some(0.0),
            vec![crate::detail_screen::hero(k, &head, Vec::new()), below],
        )
    } else {
        crate::detail_screen::hero(k, &head, buttons)
    };
    let mut kids = vec![hero];
    let cast = (!i.cast.is_empty()).then(|| {
        let cast: Vec<swiftly_vm::CastTile> = i
            .cast
            .iter()
            .enumerate()
            .map(|(n, c)| swiftly_vm::CastTile {
                id: format!("c{n}"),
                row_key: format!("c{n}"),
                name: c.name.clone(),
                role: c.role.clone(),
                image: remote(c.image.as_deref(), swiftly_vm::ImageKind::Poster, 185, 185),
            })
            .collect();
        crate::detail_screen::cast_rail(k, &cast)
    });
    let similar = (!i.similar.is_empty()).then(|| {
        let tiles: Vec<Node> = i
            .similar
            .iter()
            .enumerate()
            .map(|(n, t)| seerr_tile_card(k, t, &format!("similar:{n}")))
            .collect();
        crate::detail_screen::segment(
            k,
            "similar",
            swiftly_l10n::tr("Ähnliche Titel"),
            tiles,
            // `Theme.tileSpacing`, as tall as its tiles.
            12.0,
            seerr_card_size(k).h,
        )
    });
    if part.hit.is_series() {
        // The library series page's tab row: the season with its chevron, then cast and similar titles; "Extras" keeps its
        // invisible place at the end.
        let current = i.episode_season(part.season);
        let offered = !i.seasons.is_empty();
        let first = current.map_or_else(
            || {
                if offered {
                    swiftly_l10n::tr("Staffel").to_owned()
                } else {
                    swiftly_l10n::tr("Folgen").to_owned()
                }
            },
            |s| s.title.clone(),
        );
        let labels = [
            (first, offered),
            (swiftly_l10n::tr("Besetzung").to_owned(), false),
            (swiftly_l10n::tr("Ähnliches").to_owned(), false),
            (swiftly_l10n::tr("Extras").to_owned(), false),
        ];
        let tabs = crate::series_screen::tab_row(k, &labels, true, sx, sx.season_pick.is_some());
        let content = match sx.tab {
            0 => Some(current.map_or_else(
                || {
                    crate::detail_screen::txt_onest(
                        k.cx,
                        swiftly_l10n::tr("Zu dieser Serie sind noch keine Folgen bekannt."),
                        weight(k.lk.body, 15.0, 400),
                        color::TEXT_SECONDARY,
                        None,
                    )
                    .padding(ins(12.0, edge, 0.0, edge))
                },
                |s| episode_rows(k, s),
            )),
            1 => cast,
            _ => similar,
        };
        let mut block = vec![tabs];
        block.extend(content);
        // As the library page's block under its head (`SeriesPageFrame`).
        kids.push(Node::vstack(Align::Start, Some(0.0), block).padding(ins(
            8.0 + 24.0 - 4.5,
            0.0,
            0.0,
            0.0,
        )));
    } else {
        let rows: Vec<Node> = cast.into_iter().chain(similar).collect();
        if !rows.is_empty() {
            kids.push(crate::detail_screen::bottom_stack(k, rows, 36.0));
        }
    }
    if matches!(
        i.load,
        TitleLoad::Offline | TitleLoad::Failed | TitleLoad::Unavailable
    ) {
        // `DisturbHint` as the page's foot, 40 under what stands.
        kids.push(
            wide(
                crate::home::status_inline(
                    k.cx,
                    k.icons,
                    "hard-drive-x",
                    swiftly_l10n::tr("Server ist abgetaucht"),
                    &swiftly_l10n::t_args(
                        "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
                        &[swiftly_l10n::Arg::Str(address.to_string())],
                    ),
                    "retry",
                ),
                Alignment::CENTER,
            )
            .padding(ins(40.0, 0.0, 0.0, 0.0)),
        );
    }
    let sheet = (i.sheet.phase != SheetPhase::Closed).then(|| request_sheet(k, &i.sheet, place));
    let sheet = sheet.or_else(|| {
        sx.season_pick
            .filter(|_| !i.seasons.is_empty())
            .map(|at| season_list(k, &i.seasons, at))
    });
    let stack = Node::vstack(Align::Start, Some(0.0), kids);
    // The mood colour scrolls with the page under the head and the rows, as on the library page.
    let tones = k.art.glow_for_head(&head);
    let page = if tones.is_empty() || k.lk.form != Form::Desktop {
        stack
    } else {
        let total = crate::detail_screen::HERO_DESKTOP + swiftly_images::mood::RUN_OUT as f32;
        stack.background(
            crate::detail_screen::mood_strips(
                &tones,
                crate::detail_screen::HERO_DESKTOP,
                (0.0, total),
                0.0,
                k.env.size.w,
                |_| 1.0,
                true,
            ),
            Alignment::TOP_LEADING,
        )
    };
    (page, sheet)
}

// ---- "Meine Anfragen" -----------------------------------------------------------------------------------------------

/// `RequestRow`: poster, title with year, the state line with a bar while it downloads, the detail, "Zurückziehen".
/// `SwiftlyPosterRow` (`PosterRow.swift`): the poster (64 x 96, or 48 x 72 compact) and, 14 to its right, the title (15 / 600,
/// two lines at most, Onest like every package part without the app's typeface) with `lines` 4 apart under it; 10 (8
/// compact) above and below. The row is not a button; `key` makes the whole row tappable.
fn poster_row(
    k: &Kit,
    poster: Node,
    title: &str,
    lines: Vec<Node>,
    compact: bool,
    key: Option<&str>,
) -> Node {
    let (w, h) = if compact { (48.0, 72.0) } else { (64.0, 96.0) };
    // Onest with CoreText's line box (`forms::onest_line`: 15 pt is 20 high; reference is now Catalyst build 61: the lines of
    // the request rows stand 1.0 / 2.0 / 3.5 pt lower than with the unrounded box).
    let mut col = vec![crate::forms::text_ct(
        k.cx,
        title,
        swiftly_design::TextStyle {
            size: 15.0,
            weight: 600,
            // `labelRowTitle` carries 0.14 of tracking (reference is now Catalyst build 61: "Nordwestpassage" 129.5 wide, 127.5
            // without it).
            tracking: crate::forms::mac::TITLE.2,
            uppercase: false,
        },
        color::TEXT_PRIMARY,
        Some(2),
        swiftly_text::Align::Start,
    )];
    col.extend(lines);
    let row = Node::hstack(
        Align::Start,
        Some(14.0),
        vec![
            poster.frame(Some(w), Some(h), Alignment::CENTER),
            wide(
                Node::vstack(Align::Start, Some(4.0), col),
                Alignment::LEADING,
            ),
        ],
    )
    .padding(ins(
        if compact { 8.0 } else { 10.0 },
        0.0,
        if compact { 8.0 } else { 10.0 },
        0.0,
    ));
    match key {
        Some(key) => row.key(key).on_tap(Action::from(key)),
        None => row,
    }
}

/// A line of a poster row in the Mac's small type (`growing(12)`: 16 high with CoreText's rounding of Onest).
fn small_line(k: &Kit, s: &str, c: swiftly_design::Colour, lines: usize) -> Node {
    wide(
        crate::forms::text_ct(
            k.cx,
            s,
            weight(k.lk.small, 12.0, 400),
            c,
            Some(lines),
            swiftly_text::Align::Start,
        ),
        Alignment::LEADING,
    )
}

/// One request (`requestRow`): poster, title, "Film \u{b7} Lena", the state with its symbol in the state's colour, a bar for a
/// running download and the verbs the core allows as chips. The list is `w` wide.
fn request_row(k: &Kit, r: &SeerrRequestRow, index: usize, admin: bool, w: f32) -> Node {
    let key = format!("row:{index}");
    // Catalyst `RequestDetailView.swift:89`: `Picture(..., symbolText: "film")`, a missing cover shows the film symbol (not the plain ground).
    // `RequestsView` and `AdminQueueView` draw `Picture(url:corner:)`: a cover that has not come is the plain ground, no symbol.
    let poster = k.art.node_plain(
        remote(r.poster.as_deref(), swiftly_vm::ImageKind::Poster, 185, 278).as_ref(),
        false,
        &r.title,
        64.0,
        96.0,
        12.0,
    );
    let art = if r.art == "tv" {
        swiftly_l10n::tr("Serie")
    } else {
        swiftly_l10n::tr("Film")
    };
    let asker = if admin {
        r.requested_by.as_deref()
    } else {
        None
    };
    let meta = [Some(art), r.detail.as_deref(), asker]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    let tint = badge_colour(r.badge.kind);
    let mut lines = vec![
        small_line(k, &meta, color::TEXT_TERTIARY, 1),
        Node::hstack(
            Align::Center,
            // Catalyst build 61: the words start 2.5 pt closer to the mark than 8 apart ("Wartet auf Freigabe" stays on one line).
            Some(5.5),
            vec![
                k.icons
                    .node(badge_asset(&r.badge.symbol), 11.0, true, color(tint)),
                crate::forms::text_ct(
                    k.cx,
                    &r.badge.line,
                    weight(k.lk.small, 13.0, 500),
                    tint,
                    Some(2),
                    swiftly_text::Align::Start,
                )
                .fixed_size(true, false),
            ],
        ),
    ];
    if let Some(p) = r.badge.progress {
        lines.push(
            progress_bar(p, (w - POSTER_LINE_INDENT).max(2.0)).padding(ins(4.0, 0.0, 0.0, 0.0)),
        );
    }
    // The verbs stand under the poster row, lined up with its words (`RequestEntry`, `AdminQueueView`: a `VStack` of the row and
    // its chips, `posterLineIndent` from the left), not inside the words' column.
    let mut verbs_row: Option<Node> = None;
    // The queue says what is running, or what went wrong, in a line of its own under the row (`AdminQueueEntry`).
    let mut below: Option<Node> = None;
    let under = |n: Node| n.padding(ins(0.0, POSTER_LINE_INDENT, 0.0, 0.0));
    if r.work == RowWork::Working {
        let line = crate::forms::text_ct(
            k.cx,
            r.work_text.as_deref().unwrap_or(""),
            weight(k.lk.small, 13.0, 500),
            crate::look_glow::accent(),
            Some(1),
            swiftly_text::Align::Start,
        );
        if admin {
            below = Some(under(line));
        } else {
            lines.push(line);
        }
    } else {
        let mut verbs: Vec<Node> = Vec::new();
        let mut verb = |on: bool, asset: &str, label: &str, id: String| {
            if on {
                verbs.push(crate::browse::pad_chip(
                    k.cx,
                    k.icons,
                    Some(asset),
                    label,
                    false,
                    &id,
                ));
            }
        };
        if admin {
            verb(
                r.can_approve,
                "check",
                swiftly_l10n::tr("Freigeben"),
                format!("approve:{}", r.id),
            );
            verb(
                r.can_decline,
                "x",
                swiftly_l10n::tr("Ablehnen"),
                format!("decline:{}", r.id),
            );
            verb(
                r.can_retry,
                "arrow-clockwise",
                swiftly_l10n::tr("Nochmal"),
                format!("retry:{}", r.id),
            );
        } else {
            verb(
                r.can_withdraw,
                "arrow-u-up-left",
                swiftly_l10n::tr("Zur\u{00FC}ckziehen"),
                format!("withdraw:{}", r.id),
            );
        }
        if !verbs.is_empty() {
            // Leading, not trailing: the chips stand under the words (Catalyst build 61: 78 pt in from the poster's edge).
            verbs_row = Some(under(Node::hstack(Align::Center, Some(8.0), verbs)));
        }
        if r.work == RowWork::Failed
            && let Some(t) = &r.work_text
        {
            if admin {
                below = Some(under(wide(
                    crate::forms::text_ct(
                        k.cx,
                        t,
                        weight(k.lk.small, 13.0, 400),
                        color::STATE_ERROR,
                        None,
                        swiftly_text::Align::Start,
                    ),
                    Alignment::LEADING,
                )));
            } else {
                lines.push(small_line(k, t, color::STATE_ERROR, 2));
            }
        }
    }
    let summary = poster_row(k, poster, &r.title, lines, false, Some(key.as_str())).a11y_label(
        swiftly_ui::a11y::Role::Button,
        format!("{}, {}", r.title, r.badge.line),
    );
    // `.padding(.vertical, Spacing.sm)` around the entry. The chips stand 4 under the row (`RequestEntry`); in the queue they
    // stand in the words' column at the poster's foot, so every row is as tall as its poster (`AdminQueueEntry`).
    let mut kids = Vec::new();
    match verbs_row {
        Some(verbs) if admin => kids.push(Node::zstack(
            Alignment::BOTTOM_LEADING,
            vec![summary, verbs],
        )),
        verbs => {
            kids.push(summary);
            kids.extend(verbs);
        }
    }
    kids.extend(below);
    Node::vstack(Align::Start, Some(if admin { 8.0 } else { 4.0 }), kids)
        .padding(ins(8.0, 0.0, 8.0, 0.0))
}

/// Where a regular poster row's words start (`SwiftlyPartsTheme.posterLineIndent`: the poster 64 and the gap 14).
const POSTER_LINE_INDENT: f32 = 78.0;

/// A row of the Mac's filter chips (`MacRequestPills`: `AppParts.chip`, 8 apart); each is the key `{prefix}:{n}`.
fn pill_row(k: &Kit, items: &[(String, bool)], prefix: &str) -> Node {
    // `ScrollView(.horizontal)` of `AppParts.chip`s 8 apart with `.padding(.vertical, Spacing.md)` (12 under the row): a long
    // row scrolls sideways, no chip is squeezed.
    let row = Node::hstack(
        Align::Center,
        Some(8.0),
        items
            .iter()
            .enumerate()
            .map(|(n, (label, on))| {
                crate::browse::pad_chip(k.cx, k.icons, None, label, *on, &format!("{prefix}:{n}"))
            })
            .collect(),
    );
    // The row keeps its ideal width inside the scroll (a chip is never cut to "Fehlgeschlage...").
    Node::scroll(Axis::Horizontal, None, row.fixed_size(true, false))
        .frame(None, Some(32.0), Alignment::TOP_LEADING)
        .padding(ins(0.0, 0.0, 12.0, 0.0))
}

/// The page of a Mac status (`SwiftlyStatusPage` in a frame of at least 360 / 300): `wifi.slash` for an answer that did not
/// come, with the quiet "Erneut versuchen".
fn list_status(
    k: &Kit,
    asset: &str,
    title: &str,
    text: &str,
    action: Option<(&str, &str)>,
    quiet_symbol: bool,
    height: f32,
) -> Node {
    let (label, key) = action.unwrap_or(("", "retry"));
    wide(
        crate::home::status_page_mac(
            k.cx,
            k.icons,
            asset,
            title,
            text,
            label,
            true,
            quiet_symbol,
            key,
        )
        .frame(None, Some(height), Alignment::CENTER),
        Alignment::CENTER,
    )
}

/// A list whose first answer is still on its way shows nothing at all; it fades in as a whole (`flow.settled`).
fn unsettled(load: ListLoad, rows: usize) -> bool {
    matches!(load, ListLoad::Idle | ListLoad::Loading) && rows == 0
}

/// How long a list may stay blank before the ring turns in its place: one that is there at once must not flash it.
const RING_AFTER_MS: f64 = 300.0;

/// Whether the request or report opened over the list is still being read; `None` while none is open.
fn page_waits(
    pane: &AdminPane,
    card: &CardState,
    thread: Option<(i64, bool)>,
    issue: Option<&swiftly_vm::SeerrIssueDetail>,
) -> Option<bool> {
    match (pane, thread) {
        (AdminPane::Request(_), _) => Some(*card == CardState::Loading),
        (AdminPane::List, Some((id, read))) => Some(!read && issue.is_none_or(|d| d.row.id != id)),
        _ => None,
    }
}

/// Whether what stands in front of a management page has no first answer yet: the opened request or report, else the list.
/// The sidebar's "Anfragen" has its rails.
pub(super) fn list_waits(body: &Body) -> bool {
    let over = match body {
        Body::Admin(b) => page_waits(&b.pane, &b.card, b.thread, b.issue.as_ref()),
        Body::Requests(_, _, _, over, _) => page_waits(&over.0, &over.1, None, None),
        _ => None,
    };
    if let Some(waits) = over {
        return waits;
    }
    match body {
        Body::Admin(b) if b.tabs.is_empty() => b.access == swiftly_vm::HubState::Loading,
        Body::Admin(b) if b.tab == swiftly_vm::AdminTab::Requests => {
            unsettled(b.queue.load, b.queue.rows.len())
        }
        Body::Admin(b) => unsettled(b.issues.load, b.issues.rows.len()),
        Body::Requests(i, _, _, _, None) => unsettled(i.load, i.rows.len()),
        _ => false,
    }
}

/// The turn of the ring at `now`: `None` while nothing is waited for and in the first moment of a wait.
pub(super) fn ring_turn(since: &mut Option<f64>, waits: bool, now: f64) -> Option<f32> {
    if !waits {
        *since = None;
        return None;
    }
    let began = *since.get_or_insert(now);
    (now - began >= RING_AFTER_MS).then(|| crate::server_admin_pages::spinner_turn(now))
}

/// The ring in place of a list that is still being read (`arrives(_:height:)`: in the middle of 120).
fn ring_row(sx: &UiState) -> Vec<Node> {
    let Some(turn) = sx.ring else {
        return Vec::new();
    };
    vec![
        wide(
            crate::server_admin_pages::spinner(turn).frame(None, Some(120.0), Alignment::CENTER),
            Alignment::CENTER,
        )
        .reveal_as("hub.ring"),
    ]
}

/// The settled list, or the ring while there is none.
fn settled_or_ring(rows: Vec<Node>, key: &str, sx: &UiState) -> Vec<Node> {
    if rows.is_empty() {
        ring_row(sx)
    } else {
        settled(rows, key)
    }
}

/// The settled list, fading in as one.
fn settled(rows: Vec<Node>, key: &str) -> Vec<Node> {
    if rows.is_empty() {
        return rows;
    }
    vec![
        wide(
            Node::vstack(Align::Start, Some(0.0), rows),
            Alignment::TOP_LEADING,
        )
        .reveal_as(key),
    ]
}

/// The width of the management column in the settings window: `Theme.readWidth` (700) holds the page margin of both sides
/// (`ManagementHubView`: `.frame(maxWidth: readWidth)` around the padded page).
pub(crate) fn place_column_width(window_w: f32) -> f32 {
    window_w.min(swiftly_design::tokens_generated::desktop::SIZE_READ_WIDTH)
        - 2.0 * crate::forms::PLACE_MARGIN
}

/// The margin of the management page as a page of its own.
const HUB_MARGIN: f32 = 28.0;

/// The width of the management page's lists: the reading column with the page margin inside it.
fn hub_width(k: &Kit) -> f32 {
    if crate::forms::in_place_build() {
        place_column_width(k.env.size.w)
    } else {
        k.env
            .size
            .w
            .min(swiftly_design::tokens_generated::desktop::SIZE_READ_WIDTH)
            - 2.0 * HUB_MARGIN
    }
}

/// The management page in the settings window: the window has its title and the way back; here are the tab row and the
/// section over the page's width.
fn place_hub_frame(k: &Kit, tabs: &[(String, bool)], prefix: &str, content: Vec<Node>) -> Node {
    use swiftly_ui::window_rows::metric;
    let mut kids = Vec::new();
    if !tabs.is_empty() {
        kids.push(crate::forms::page_tabs(k.cx, tabs, prefix).padding(ins(
            0.0,
            0.0,
            PLACE_SECTION_TOP,
            0.0,
        )));
    }
    kids.push(wide(
        Node::vstack(Align::Start, Some(0.0), content),
        Alignment::TOP_LEADING,
    ));
    Node::vstack(Align::Start, Some(0.0), kids)
        .frame(Some(hub_width(k)), None, Alignment::TOP_LEADING)
        .padding(ins(metric::PAGE_TOP, metric::PAGE, 0.0, metric::PAGE))
}

/// The gap between the tab row and the section.
pub(crate) const PLACE_SECTION_TOP: f32 = 16.0;

/// The management page's frame (`ManagementHubView`): in the profile place the place's own, else a pushed page: the way back,
/// the big title under it, 18 below the tab row and the section in the reading column.
fn hub_frame(
    k: &Kit,
    title: &str,
    tabs: &[(String, bool)],
    prefix: &str,
    content: Vec<Node>,
) -> Node {
    if crate::forms::in_place_build() {
        return place_hub_frame(k, tabs, prefix, content);
    }
    let mut column = Vec::new();
    if !tabs.is_empty() {
        column.push(crate::forms::page_tabs(k.cx, tabs, prefix).padding(ins(
            0.0,
            0.0,
            PLACE_SECTION_TOP,
            0.0,
        )));
    }
    column.push(wide(
        Node::vstack(Align::Start, Some(0.0), content),
        Alignment::TOP_LEADING,
    ));
    let column = Node::vstack(Align::Start, Some(0.0), column)
        .frame(Some(hub_width(k)), None, Alignment::TOP_LEADING)
        .padding(ins(0.0, HUB_MARGIN, 0.0, 0.0));
    Node::vstack(
        Align::Start,
        Some(18.0),
        vec![pushed_header(k, title, None), column],
    )
}

/// The list part of "Meine Anfragen" (`MacRequestsContent`): the filter chips, the quota, the rows or a status page, `w` wide.
fn requests_list(k: &Kit, i: &SeerrRequestsInfo, w: f32) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    if i.load == ListLoad::Content || !i.rows.is_empty() {
        // A chip with nothing behind it stays out, unless it is the chosen one (`RequestsView.pills`).
        let pills: Vec<(String, bool)> = i
            .pills
            .iter()
            .filter(|p| p.count > 0 || p.selected)
            .map(|p| (format!("{} {}", p.title, p.count), p.selected))
            .collect();
        out.push(wide(pill_row(k, &pills, "pill"), Alignment::LEADING));
        if let Some(q) = &i.quota_summary {
            // `QuotaLine`: `Theme.small` (13 on Catalyst: 17 high), under the chips' 12, 4 above the rows (the line box
            // sits 1.0 higher and 4.5 short under it: measured on Catalyst build 61 against the 12 pt line it replaces).
            out.push(
                wide(
                    crate::forms::text_ct(
                        k.cx,
                        q,
                        weight(k.lk.small, 13.0, 400),
                        color::TEXT_SECONDARY,
                        None,
                        swiftly_text::Align::Start,
                    ),
                    Alignment::LEADING,
                )
                .padding(ins(-1.0, 0.0, 4.5, 0.0)),
            );
        }
    }
    match i.load {
        ListLoad::Idle | ListLoad::Loading if i.rows.is_empty() => {}
        ListLoad::Offline | ListLoad::Failed => out.push(list_status(
            k,
            "wifi-slash",
            swiftly_l10n::tr("Seerr antwortet gerade nicht"),
            i.error.as_deref().unwrap_or(""),
            Some((swiftly_l10n::tr("Erneut versuchen"), "retry")),
            true,
            420.0,
        )),
        // A filter without rows shows only its chips (`RequestsView.content`).
        ListLoad::Content if i.rows.is_empty() => {}
        _ if i.rows.is_empty() => out.push(list_status(
            k,
            "tray",
            swiftly_l10n::tr("Noch nichts angefragt"),
            swiftly_l10n::tr("Was du bei Seerr anfragst, steht hier mit seinem Stand."),
            None,
            false,
            420.0,
        )),
        _ => out.extend(
            i.rows
                .iter()
                .enumerate()
                .map(|(n, r)| request_row(k, r, n, false, w)),
        ),
    }
    out
}

/// The sidebar root never falls back to the management hub. A cached list can
/// arrive before the first discover rail, and must not flash its filters at the top.
#[derive(Clone, PartialEq)]
pub(crate) enum RequestRoot {
    Waiting,
    Ready(Box<(swiftly_vm::SeerrDiscoverRails, Own)>),
}

/// The shared VM clears the rails on begin(), including a restored set. Keep
/// the last complete picture during refresh. Empty, offline and failed are
/// final answers too. A missing session can leave the VM idle after work ends.
fn request_rails(
    last: &mut Option<swiftly_vm::SeerrDiscoverRails>,
    next: swiftly_vm::SeerrDiscoverRails,
    busy: bool,
) -> Option<swiftly_vm::SeerrDiscoverRails> {
    if busy && matches!(next.load, ListLoad::Idle | ListLoad::Loading) {
        return last.clone();
    }
    if last.as_ref().map(|r| r.version) != Some(next.version) {
        *last = Some(next.clone());
    }
    Some(next)
}

/// "Meine Anfragen": under the management hub's title and tabs, or, as the root of the sidebar's "Anfragen" (`rails` given),
/// under Seerr's discover rails with no title of its own (`MacRequestsPlace`: the column is the window's width, 36 at the
/// sides, `rootContentTop` (80) from the top, the rails and the list `Theme.railsSpacing` apart).
pub(crate) fn requests_page(
    k: &Kit,
    i: &SeerrRequestsInfo,
    title: &str,
    tabs: &[HubTab],
    over: &(AdminPane, CardState),
    rails: Option<&RequestRoot>,
    sx: &UiState,
) -> (Node, Option<Node>) {
    let page = match rails {
        Some(RequestRoot::Waiting) => Node::fixed(0.0, 0.0),
        Some(RequestRoot::Ready(data)) => {
            let (r, own) = data.as_ref();
            let mut kids: Vec<Node> = Vec::new();
            // `MacSeerrRails` pads its block by `xl + sm` (32); `discover_rails` carries 30 of it.
            kids.extend(discover_rails(k, r, own, RAILS_AIR));
            // The rails bring their own margin at the sides (`segment_row`); the list takes the same one, as in Verwaltung
            // (`SeerrRequestsPlace`: `RequestsView` brings it itself, F-290).
            let w = hub_width(k);
            let list = requests_list(k, i, w);
            if !list.is_empty() {
                kids.push(
                    Node::vstack(Align::Start, Some(0.0), list)
                        .frame(Some(w), None, Alignment::TOP_LEADING)
                        .padding(ins(0.0, crate::forms::PLACE_MARGIN, 0.0, 0.0))
                        .reveal_as("requests.embedded"),
                );
            }
            wide(
                Node::vstack(
                    Align::Start,
                    // `Theme.railsSpacing` (36); the last rail carries the room of its growing tile under itself.
                    Some(27.8),
                    kids,
                ),
                Alignment::TOP_LEADING,
            )
            // `TabPage(titleless:)`: the same first row as the Search page's discover rails (`LIB_TOP`, 96 layout; the old 80
            // stood 13.5 pt high, reference is now Catalyst build 61: heading y 109.5).
            .padding(ins(crate::desk::LIB_TOP, 0.0, 0.0, 0.0))
        }
        None => hub_frame(
            k,
            title,
            &tab_items(tabs),
            "hub",
            settled_or_ring(requests_list(k, i, hub_width(k)), "requests.own", sx),
        ),
    };
    let sheet = match over {
        (AdminPane::List, _) => None,
        (pane, card) => Some(request_pane(k, pane, card, sx)),
    };
    (page, sheet)
}

// ---- the home block -------------------------------------------------------------------------------------------------

/// `ArrivalBanner` ("<Titel> ist da" with Abspielen and X), `AttentionLine` ("Wartet auf dich") and the "Angefragt" rail
/// of the home page; `None` when the core says to draw nothing. Keys `arrival-play`, `arrival-dismiss`,
/// `attention`, `home-seerr:{i}`. `width` is the room of the page (the banner and the line fill it, edges included).
pub(crate) fn home_block(
    k: &Kit,
    i: &SeerrHomeInfo,
    width: f32,
    part: HomePart,
    tv: bool,
    mac: bool,
) -> Option<Node> {
    // `Pending`: the core's blank content of the last start's shape, laid out like the real block but invisible and
    // untouchable, so the rails below stand where they stay when the answer comes (it fades in over the same room).
    let pending = match i.state {
        swiftly_vm::SeerrHomeState::Hidden => return None,
        swiftly_vm::SeerrHomeState::Pending => true,
        swiftly_vm::SeerrHomeState::Shown => false,
    };
    let edge = k.lk.edge;
    let inner = (width - 2.0 * edge).max(0.0);
    let mut kids: Vec<Node> = Vec::new();
    // The arrivals in the core's stack order, the front card first (`arrivals`; `arrival` alone when a host fills only it).
    let cards: Vec<&swiftly_vm::SeerrArrival> = if part == HomePart::Arrival {
        if i.arrivals.is_empty() {
            i.arrival.iter().collect()
        } else {
            i.arrivals.iter().collect()
        }
    } else {
        Vec::new()
    };
    if !cards.is_empty() {
        kids.push(arrival_stack(
            k,
            &cards,
            i.arrivals_expanded,
            inner,
            edge,
            pending,
            tv,
            mac,
        ));
    }
    if part == HomePart::Arrival
        && let Some(a) = &i.attention
    {
        let line = if mac {
            attention_row(k, a)
        } else {
            arrival_control(
                Node::hstack(
                    Align::Center,
                    Some(10.0),
                    vec![
                        txt(
                            k.cx,
                            &a.title,
                            weight(k.lk.body, 15.0, 600),
                            color::TEXT_PRIMARY,
                            Some(1),
                        ),
                        txt(
                            k.cx,
                            &a.detail,
                            weight(k.lk.body, 14.0, 400),
                            color::TEXT_SECONDARY,
                            Some(1),
                        ),
                    ],
                )
                .frame(Some((inner - 32.0).max(0.0)), None, Alignment::LEADING)
                .padding(ins(12.0, 16.0, 12.0, 16.0))
                .background(
                    Node::rect(color(color::SURFACE_CONTROL), 12.0),
                    Alignment::CENTER,
                )
                .padding(ins(0.0, edge, 0.0, edge)),
                "attention",
                12.0,
                tv,
            )
        };
        kids.push(quiet(line, pending));
    }
    if part == HomePart::Requests && !i.rail.is_empty() {
        let rail = if mac {
            // `SeerrHomeBlock.requested`: the page's own poster rail, `Theme.tileSpacing` (12) between the tiles.
            let size = seerr_card_size(k);
            crate::detail_screen::segment_lazy(
                k,
                "home-seerr",
                &i.rail_title,
                i.rail.len(),
                size,
                12.0,
                size.h,
                card_builder(k, &i.rail, "home-seerr", &Own::new(), size.w),
            )
        } else {
            let tiles: Vec<Node> = i
                .rail
                .iter()
                .enumerate()
                .map(|(n, t)| seerr_tile_card(k, t, &format!("home-seerr:{n}")))
                .collect();
            crate::detail_screen::segment(
                k,
                "home-seerr",
                &i.rail_title,
                tiles,
                16.0,
                225.0 + 8.0 + 36.0,
            )
        };
        kids.push(quiet(rail, pending));
    }
    (!kids.is_empty()).then(|| {
        // `Spacing.md` between the arrivals and "Wartet auf dich".
        let gap = if mac { 12.0 } else { 18.0 };
        Node::vstack(Align::Start, Some(gap), kids).opacity(1.0, swiftly_ui::feel::reveal())
    })
}

/// `AttentionLine`: a card (`CardView`: `groupsArea`, corner 26) over the page's width with one row in it: the clock, "Wartet
/// auf dich" over what waits, the number (`SeerrCountMark`) and the chevron.
fn attention_row(k: &Kit, a: &swiftly_vm::SeerrAttention) -> Node {
    let words = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            crate::detail_screen::txt_onest(
                k.cx,
                &a.title,
                weight(k.lk.body, 17.0, 500),
                color::TEXT_PRIMARY,
                Some(1),
            ),
            crate::detail_screen::txt_onest(
                k.cx,
                &a.detail,
                weight(k.lk.small, 13.0, 400),
                color::TEXT_TERTIARY,
                Some(1),
            ),
        ],
    );
    let mut row = vec![
        k.icons
            .node("clock", 20.0, true, color(color::TEXT_PRIMARY))
            .frame(Some(26.0), None, Alignment::CENTER),
        words,
        Node::rest(),
    ];
    if a.count > 0 {
        row.push(count_capsule(k, a.count));
    }
    row.push(
        k.icons
            .node("caret-right", 13.0, true, color(color::TEXT_PRIMARY)),
    );
    let card = wide(
        Node::hstack(Align::Center, Some(12.0), row).padding(ins(14.0, 16.0, 14.0, 16.0)),
        Alignment::LEADING,
    )
    .background(
        Node::rect(color(color::SURFACE_GROUP), MAC_CARD_RADIUS),
        Alignment::CENTER,
    )
    .hover_surface(color(color::SURFACE_HOVER), MAC_CARD_RADIUS);
    arrival_control(card, "attention", MAC_CARD_RADIUS, false)
        .padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge))
}

/// `SeerrCountMark`: how many wait, dark on the warning tone.
fn count_capsule(k: &Kit, count: i64) -> Node {
    let style = swiftly_text::TextStyle::from(weight(k.lk.small, 10.0, 600))
        .onest()
        .with_tabular();
    Node::text(
        k.cx,
        &swiftly_vm::count_text(count, swiftly_l10n::current_locale().language()),
        &style,
        color(color::SURFACE_BASE),
        Some(1),
        swiftly_text::Align::Center,
    )
    .padding(ins(4.0, 8.0, 4.0, 8.0))
    .background(
        Node::rect(color(crate::look_glow::warning()), 999.0),
        Alignment::CENTER,
    )
}

/// A part of the reserve that has no skeleton: takes its room, shows nothing, cannot be touched or read.
fn quiet(n: Node, pending: bool) -> Node {
    if pending {
        n.opacity(0.0, swiftly_ui::Motion::Instant)
            .disabled(true)
            .a11y_hidden()
    } else {
        n
    }
}

/// How many cards peek out below the front one while the stack is closed, and how far each is drawn in on both sides.
const PEEKS: usize = 2;
const PEEK_INSET: f32 = 14.0;
const PEEK_HEIGHT: f32 = 6.0;
const PEEK_GAP: f32 = 2.0;
/// One card is its cover (66) and the card's 12 above and below; the open list's gap and the height of "Weniger anzeigen".
const ARRIVAL_CARD_H: f32 = 90.0;
/// The Mac's card (`DesktopArrival.card`): 84 high, a 40 x 60 cover.
const MAC_CARD_H: f32 = 84.0;
/// `Theme.cornerCard`, `ArrivalMotion.peek` and `ArrivalMotion.closedRoom`.
const MAC_CARD_RADIUS: f32 = swiftly_ui::corner::CARD;
const MAC_PEEK: f32 = 12.0;
const MAC_CLOSED_ROOM: f32 = 8.0;
const OPEN_GAP: f32 = 8.0;
const OPEN_FOOTER_H: f32 = 32.0;
/// `ArrivalStack.footer`: the field of "Weniger anzeigen", its capsule 32 high in the middle.
const MAC_FOOTER_H: f32 = 44.0;

/// `Shadows.small` as `ArrivalBanner` draws it: `.shadow(color:, radius: blur, y:)`, the token's blur taken as SwiftUI's radius.
fn lifted_shadow_style() -> swiftly_render::ShadowStyle {
    use swiftly_design::look_generated::shadow::SMALL;
    swiftly_render::ShadowStyle {
        color: Color::new(0.0, 0.0, 0.0, SMALL.alpha as f32),
        dx: 0.0,
        dy: SMALL.y as f32,
        blur: SMALL.blur as f32,
        spread: 0.0,
    }
}

/// The shadow of a lifted arrival card, a layer behind it.
fn lifted_shadow() -> Node {
    Node::flexible().paint(Paint::Shadow {
        style: lifted_shadow_style(),
        radius: MAC_CARD_RADIUS,
    })
}

/// A focusable, clickable control: pointer and touch tap it, the TV's focus engine selects it.
fn arrival_control(n: Node, key: &str, radius: f32, tv: bool) -> Node {
    let n = n.key(key).on_tap(Action::from(key));
    if tv {
        n.focusable(
            swiftly_ui::components::focus_id(key),
            Some(swiftly_ui::FocusLook::tile(radius)),
        )
    } else {
        n
    }
}

/// One "ist da" card: cover and words (the body: a click or select opens the title, or opens the stack when it is
/// closed), the count of a closed stack, Abspielen and the X. `skeleton`: the same shape as calm placeholders, for the
/// room that is reserved while Seerr has not answered (same sizes as the real card, so nothing moves when it arrives).
#[allow(clippy::too_many_arguments)]
fn arrival_card(
    k: &Kit,
    a: &swiftly_vm::SeerrArrival,
    inner: f32,
    badge: Option<usize>,
    body_key: &str,
    skeleton: bool,
    tv: bool,
    mac: bool,
) -> Node {
    let tone = crate::detail_screen::rgba(color::TEXT_PRIMARY, 0.10);
    let bar =
        |w: f32, h: f32| Node::rect(tone, h / 2.0).frame(Some(w), Some(h), Alignment::LEADING);
    let text_w = (inner - 330.0).clamp(80.0, 520.0);
    let id = a.request_id;
    let (poster, words, tail): (Node, Node, Vec<Node>) = if skeleton {
        (
            Node::rect(tone, 6.0).frame(
                Some(if mac { 40.0 } else { 44.0 }),
                Some(if mac { 60.0 } else { 66.0 }),
                Alignment::CENTER,
            ),
            Node::vstack(
                Align::Start,
                Some(10.0),
                vec![bar(text_w * 0.55, 14.0), bar(text_w * 0.35, 12.0)],
            )
            .frame(Some(text_w), None, Alignment::LEADING),
            vec![
                Node::rect(tone, 10.0).frame(Some(96.0), Some(34.0), Alignment::CENTER),
                Node::rect(tone, 16.0).frame(Some(32.0), Some(32.0), Alignment::CENTER),
            ],
        )
    } else {
        let poster = k
            .art
            .node_for(
                remote(a.poster.as_deref(), swiftly_vm::ImageKind::Poster, 185, 278).as_ref(),
                false,
                &a.title,
                44.0,
                66.0,
                6.0,
            )
            .frame(Some(44.0), Some(66.0), Alignment::CENTER);
        if mac {
            return mac_arrival_card(k, a, inner, badge, body_key, tv);
        }
        let words = txt(
            k.cx,
            &a.line,
            weight(k.lk.body, 16.0, 600),
            color::TEXT_PRIMARY,
            Some(2),
        )
        .frame(Some(text_w), None, Alignment::LEADING);
        let mut tail = Vec::new();
        if let Some(n) = badge {
            tail.push(
                txt(
                    k.cx,
                    &n.to_string(),
                    weight(k.lk.body, 13.0, 600),
                    color::TEXT_SECONDARY,
                    Some(1),
                )
                .padding(ins(4.0, 10.0, 4.0, 10.0))
                .background(
                    Node::rect(crate::detail_screen::rgba(color::TEXT_PRIMARY, 0.10), 999.0),
                    Alignment::CENTER,
                ),
            );
        }
        tail.push(
            arrival_control(
                txt(
                    k.cx,
                    swiftly_l10n::tr("Abspielen"),
                    weight(k.lk.body, 14.0, 600),
                    color::SURFACE_BASE,
                    Some(1),
                )
                .padding(ins(8.0, 16.0, 8.0, 16.0))
                .background(
                    Node::rect(color(color::TEXT_PRIMARY), 10.0),
                    Alignment::CENTER,
                ),
                &format!("arrival-play:{id}"),
                10.0,
                tv,
            )
            .hover_grow(),
        );
        tail.push(
            arrival_control(
                k.icons
                    .node("x", 16.0, true, color(color::TEXT_SECONDARY))
                    .frame(Some(32.0), Some(32.0), Alignment::CENTER)
                    .a11y_label(
                        swiftly_ui::a11y::Role::Button,
                        swiftly_l10n::tr("Ausblenden"),
                    ),
                &format!("arrival-dismiss:{id}"),
                16.0,
                tv,
            )
            .hover_grow(),
        );
        (poster, words, tail)
    };
    let body = Node::hstack(Align::Center, Some(14.0), vec![poster, words]);
    let body = if skeleton {
        body
    } else {
        let body = arrival_control(body, body_key, 14.0, tv);
        if body_key == "arrival-expand" {
            body.a11y_label(
                swiftly_ui::a11y::Role::Button,
                swiftly_l10n::tr("Alle Meldungen anzeigen"),
            )
        } else {
            body
        }
    };
    let mut row = vec![body, Node::rest()];
    row.extend(tail);
    Node::hstack(Align::Center, Some(14.0), row)
        .frame(Some((inner - 28.0).max(0.0)), None, Alignment::LEADING)
        .padding(ins(12.0, 16.0, 12.0, 12.0))
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 14.0),
            Alignment::CENTER,
        )
}

/// The Catalyst card (`ArrivalBanner` over `SwiftlyNotice(card:)`, `Notice.swift`): 84 high on `surface.control` with the
/// corner `Radius.card` (26), a 40 x 60 cover (corner 8), the core's line (15 semibold, two lines at most) over "Deine
/// Anfrage" (13, tertiary) with the count of a closed stack as a capsule beside it. "Abspielen" is the quiet compact button
/// (`SwiftlyButtonStyle(.quiet)`: a play glyph and the word in the secondary colour, no surface, 36 high, 12 padding) at the
/// trailing bottom; the X is a 44 x 44 field in the top trailing corner.
fn mac_arrival_card(
    k: &Kit,
    a: &swiftly_vm::SeerrArrival,
    inner: f32,
    badge: Option<usize>,
    body_key: &str,
    tv: bool,
) -> Node {
    let id = a.request_id;
    let poster = k
        .art
        .node_for(
            remote(a.poster.as_deref(), swiftly_vm::ImageKind::Poster, 185, 278).as_ref(),
            false,
            &a.title,
            40.0,
            60.0,
            8.0,
        )
        .frame(Some(40.0), Some(60.0), Alignment::CENTER);
    // `SwiftlyNotice` draws through `partText` with `.appParts()`: Onest on Catalyst (`Font.app`) and no tracking (the `.app`
    // typeface adds the token's only `if AppFont.onest`; measured: "Deine Anfrage" 152 px = Onest 13 at tracking 0, 154 with the
    // token's .1). In Inter the title read 1.2 % wider than the reference.
    let tracked = |size: f32, w: u16, _token_tracking: f32| swiftly_design::TextStyle {
        tracking: 0.0,
        ..weight(k.lk.body, size, w)
    };
    let mut sub = vec![crate::detail_screen::txt_onest(
        k.cx,
        swiftly_l10n::tr("Deine Anfrage"),
        tracked(13.0, 400, 0.1),
        color::TEXT_TERTIARY,
        Some(1),
    )];
    if let Some(n) = badge {
        // `labelMeta` 11 on `surface.raised`, 7 / 2 inside.
        sub.push(
            crate::detail_screen::txt_onest(
                k.cx,
                &n.to_string(),
                tracked(11.0, 400, 0.09),
                color::TEXT_SECONDARY,
                Some(1),
            )
            .padding(ins(2.0, 7.0, 2.0, 7.0))
            .background(
                Node::rect(color(color::SURFACE_RAISED), 999.0),
                Alignment::CENTER,
            ),
        );
    }
    let words = Node::vstack(
        Align::Start,
        Some(4.0),
        vec![
            crate::detail_screen::txt_onest(
                k.cx,
                &a.line,
                tracked(15.0, 600, -0.01),
                color::TEXT_PRIMARY,
                Some(2),
            ),
            Node::hstack(Align::Center, Some(6.0), sub),
        ],
    );
    let body = arrival_control(
        Node::hstack(Align::Center, Some(12.0), vec![poster, words]),
        body_key,
        14.0,
        tv,
    );
    let body = if body_key == "arrival-expand" {
        body.a11y_label(
            swiftly_ui::a11y::Role::Button,
            swiftly_l10n::tr("Alle Meldungen anzeigen"),
        )
    } else {
        body
    };
    let play = arrival_control(
        Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                k.icons
                    .node("play.fill", 15.0, false, color(color::TEXT_SECONDARY)),
                txt(
                    k.cx,
                    swiftly_l10n::tr("Abspielen"),
                    weight(k.lk.body, 15.0, 400),
                    color::TEXT_SECONDARY,
                    Some(1),
                ),
            ],
        )
        .padding(ins(0.0, 12.0, 0.0, 12.0))
        .frame(None, Some(36.0), Alignment::CENTER)
        .hover_surface(rgba(color::TEXT_PRIMARY, 0.08), 8.0),
        &format!("arrival-play:{id}"),
        8.0,
        tv,
    )
    .hover_grow();
    let close = arrival_control(
        k.icons
            .node("x", 13.0, true, color(color::TEXT_TERTIARY))
            .frame(Some(44.0), Some(44.0), Alignment::CENTER)
            .hover_surface(rgba(color::TEXT_PRIMARY, 0.08), 22.0)
            .a11y_label(
                swiftly_ui::a11y::Role::Button,
                swiftly_l10n::tr("Ausblenden"),
            ),
        &format!("arrival-dismiss:{id}"),
        22.0,
        tv,
    )
    .hover_grow();
    // The one way on stands at the card's trailing edge under the close button: a column of the cover's height.
    let way = Node::vstack(Align::End, Some(0.0), vec![Node::spacer(), play]).frame(
        None,
        Some(60.0),
        Alignment::BOTTOM_TRAILING,
    );
    Node::hstack(Align::Center, Some(12.0), vec![body, Node::rest(), way])
        .padding(ins(12.0, 12.0, 12.0, 12.0))
        .frame(Some(inner), Some(MAC_CARD_H), Alignment::LEADING)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), MAC_CARD_RADIUS),
            Alignment::CENTER,
        )
        .overlay(close, Alignment::TOP_TRAILING)
}

/// The arrivals as the core's `ArrivalDeck` says: one card is a plain banner; several are a notification stack, closed
/// (the front card with the others peeking out below, a click or select opens it) or open (every card as a list and
/// "Weniger anzeigen"). Every card has its own X and Abspielen; a card click opens the title. While Seerr has not
/// answered (`pending`) the room holds skeleton cards of the same shape, and the real cards fade in over it.
#[allow(clippy::too_many_arguments)]
fn arrival_stack(
    k: &Kit,
    cards: &[&swiftly_vm::SeerrArrival],
    expanded: bool,
    inner: f32,
    edge: f32,
    pending: bool,
    tv: bool,
    mac: bool,
) -> Node {
    let stacked = cards.len() > 1;
    let open = expanded && stacked;
    let motion =
        |lag: f64| swiftly_ui::feel::of_delayed(swiftly_motion::catalogue::Id::ArrivalStack, lag);
    // One room, every part at a place of its own that it moves to with the Mac's spring (`ArrivalMotion.spring`): the
    // cards open into a list, a closed card lets the ones below slide up, and the room itself grows and shrinks, so the
    // rows under it move with it and never jump. Each card follows the one above by a breath.
    let card_at = |index: usize, y: f32, body_key: &str, badge: Option<usize>| {
        let a = cards[index];
        let lag = 0.03 * index.min(4) as f64;
        // `ArrivalBanner.lifted` (`stacked && !open && index < shownBehind`): the front card and the first one behind it carry
        // `Shadows.small` (reference is now Catalyst build 61: the second card's sliver darkens 22 to 18 under the front card).
        let lifted = mac && stacked && !open && !pending && index < PEEKS;
        let card = arrival_card(k, a, inner, badge, body_key, pending, tv, mac);
        let card = if lifted {
            card.background(lifted_shadow(), Alignment::CENTER)
        } else {
            card
        };
        card.key(format!("arrival-card:{}", a.request_id).as_str())
            .offset(0.0, y, motion(lag))
            .opacity(1.0, motion(lag))
            .appear_from(1.0, 0.0)
            .appear_after_first_build()
            .exit_to(0.97, 0.0)
    };
    let card_h = if mac { MAC_CARD_H } else { ARRIVAL_CARD_H };
    let step = card_h + OPEN_GAP;
    let footer = if mac { MAC_FOOTER_H } else { OPEN_FOOTER_H };
    let mut layers: Vec<Node> = Vec::new();
    let height = if open {
        for (i, a) in cards.iter().copied().enumerate() {
            layers.push(card_at(
                i,
                i as f32 * step,
                &format!("arrival-open:{}", a.request_id),
                None,
            ));
        }
        let y = cards.len() as f32 * step;
        if !pending {
            layers.push(
                arrival_control(
                    txt(
                        k.cx,
                        swiftly_l10n::tr("Weniger anzeigen"),
                        weight(k.lk.body, 13.0, 600),
                        color::TEXT_SECONDARY,
                        Some(1),
                    )
                    .padding(if mac {
                        ins(0.0, 12.0, 0.0, 12.0)
                    } else {
                        ins(6.0, 14.0, 6.0, 14.0)
                    })
                    .frame(None, mac.then_some(32.0), Alignment::CENTER)
                    .background(
                        Node::rect(
                            if mac {
                                color(color::SURFACE_GROUP)
                            } else {
                                crate::detail_screen::rgba(color::TEXT_PRIMARY, 0.10)
                            },
                            999.0,
                        ),
                        Alignment::CENTER,
                    ),
                    "arrival-collapse",
                    999.0,
                    tv,
                )
                .hover_grow()
                .frame(
                    Some((inner - 28.0).max(0.0)),
                    Some(footer),
                    Alignment::CENTER,
                )
                .padding(ins(0.0, 14.0, 0.0, 0.0))
                .key("arrival-collapse-slot")
                .offset(0.0, y, motion(0.0))
                .opacity(1.0, motion(0.0))
                .appear_from(1.0, 0.0)
                .appear_after_first_build()
                .exit_to(1.0, 0.0),
            );
        }
        if pending { y - OPEN_GAP } else { y + footer }
    } else {
        let front = cards[0];
        let body_key = if stacked {
            "arrival-expand".to_owned()
        } else {
            format!("arrival-open:{}", front.request_id)
        };
        layers.push(card_at(0, 0.0, &body_key, stacked.then_some(cards.len())));
        // The peeks: cards behind the front one, lifted toward the text colour (dark on dark disappears) and drawn in
        // one step each. Only this room is laid out, so the rows below stand at the same place for any count.
        let peeks = (cards.len() - 1).min(PEEKS);
        for (depth, behind) in cards.iter().enumerate().skip(1).take(peeks) {
            if mac {
                // `DesktopArrivalStack.swift:105-128`: a whole card per depth, scaled by 1 - 0.05 x depth about its bottom
                // edge and moved down by `ArrivalMotion.peek` (12) x depth, lifted by the depth wash (text colour 0.10 x
                // min(depth, 2)) with a 1 pt hairline at 0.16 (`depthWash`). The front card hides all but the lower edge.
                let scale = 1.0 - 0.05 * depth as f32;
                let (w, h) = (inner * scale, card_h * scale);
                // The card behind is a whole card: its poster (40 x 60, 12 in, centred) is scaled with it and shows as a
                // sliver of its lower edge below the front card.
                let poster = k
                    .art
                    .node_for(
                        remote(
                            behind.poster.as_deref(),
                            swiftly_vm::ImageKind::Poster,
                            185,
                            278,
                        )
                        .as_ref(),
                        false,
                        &behind.title,
                        40.0 * scale,
                        60.0 * scale,
                        // The Mac rounds the poster with a continuous corner (radius 6), whose tip is much narrower than a
                        // circle's: the 0.6 pt of poster that shows below the front card is 21 pt wide there, 33 pt with
                        // a circle of 6. The renderer has no continuous corner, so the circle takes about twice the radius (measured: 20 pt).
                        11.0 * scale,
                    )
                    .frame(Some(40.0 * scale), Some(60.0 * scale), Alignment::CENTER)
                    .padding(ins((h - 60.0 * scale) / 2.0, 12.0 * scale, 0.0, 0.0));
                // Behind the front card (z-order: the deepest first).
                layers.insert(
                    0,
                    Node::flexible()
                        .paint(Paint::Shadow {
                            style: lifted_shadow_style(),
                            radius: MAC_CARD_RADIUS,
                        })
                        .paint(Paint::Fill {
                            color: color(color::SURFACE_CONTROL),
                            radius: MAC_CARD_RADIUS,
                        })
                        // The card's own content under the depth wash, as on the Mac (`.overlay(depthWash)`).
                        .overlay(poster, Alignment::TOP_LEADING)
                        .overlay(
                            Node::flexible()
                                .paint(Paint::Fill {
                                    // Catalyst `ArrivalBanner`: `Color.black.opacity(stackStepDim * depth)` over the card.
                                    color: Color::new(0.0, 0.0, 0.0, 0.10 * depth as f32),
                                    radius: MAC_CARD_RADIUS,
                                })
                                .paint(Paint::Stroke {
                                    color: color(color::BORDER_HAIRLINE),
                                    width: 1.0,
                                    radius: MAC_CARD_RADIUS,
                                }),
                            Alignment::CENTER,
                        )
                        .frame(Some(w), Some(h), Alignment::CENTER)
                        .padding(ins(0.0, (inner - w) / 2.0, 0.0, 0.0))
                        .key(format!("arrival-peek:{depth}").as_str())
                        .offset(0.0, card_h + MAC_PEEK * depth as f32 - h, motion(0.0))
                        .opacity(1.0, motion(0.0))
                        .appear_from(1.0, 0.0)
                        .appear_after_first_build()
                        .exit_to(1.0, 0.0),
                );
                continue;
            }
            let shade = if pending { 0.06 } else { 0.10 } * depth as f32;
            let y = card_h + PEEK_GAP + (depth - 1) as f32 * (PEEK_HEIGHT + PEEK_GAP);
            layers.push(
                Node::rect(color(color::SURFACE_CONTROL), 8.0)
                    .overlay(
                        Node::rect(crate::detail_screen::rgba(color::TEXT_PRIMARY, shade), 8.0),
                        Alignment::CENTER,
                    )
                    .frame(
                        Some((inner - 28.0 - 2.0 * PEEK_INSET * depth as f32).max(0.0)),
                        Some(PEEK_HEIGHT),
                        Alignment::CENTER,
                    )
                    .padding(ins(0.0, 14.0 + PEEK_INSET * depth as f32, 0.0, 0.0))
                    .key(format!("arrival-peek:{depth}").as_str())
                    .offset(0.0, y, motion(0.0))
                    .opacity(1.0, motion(0.0))
                    .appear_from(1.0, 0.0)
                    .appear_after_first_build()
                    .exit_to(1.0, 0.0),
            );
        }
        if mac {
            // `DesktopArrivalMetrics.height`: the front card plus `closedRoom` (8) for any stack; the peeks are drawn beyond it.
            card_h + if peeks > 0 { MAC_CLOSED_ROOM } else { 0.0 }
        } else {
            card_h + peeks as f32 * (PEEK_GAP + PEEK_HEIGHT)
        }
    };
    let mut column = Node::zstack(Alignment::TOP_LEADING, layers).animated_frame(
        None,
        Some(height),
        Alignment::TOP_LEADING,
        motion(0.0),
    );
    // The Mac draws the closed stack's peeks beyond its room, so only the open list clips.
    if !(mac && !open) {
        column = column.clipped();
    }
    let mut column = column
        // The same node open or closed (its key never changes), so its height can move.
        .key("arrival-stack");
    if stacked && !pending && !open {
        // A click on the closed stack anywhere opens it; the buttons of the front card keep their own taps.
        column = column.on_tap(Action::from("arrival-expand"));
    }
    let column = column.padding(ins(0.0, edge, 0.0, edge));
    if pending {
        column
            .key("arrival-skeleton")
            .exit_to(1.0, 0.0)
            .exit_beneath()
            .opacity(1.0, swiftly_ui::feel::reveal())
    } else {
        column.reveal_as("arrival-cards")
    }
}

// ---- the page screen's side of it ---------------------------------------------------------------------------------

/// What a page of the new Seerr screens holds.
pub(crate) struct Side {
    pub(crate) desk: crate::seerr_desk::Desk,
    pub(crate) title: Option<std::sync::Arc<crate::seerr_desk::Title>>,
    /// The count of answers the page last drew.
    pub(crate) seen: u64,
    last_rails: Option<swiftly_vm::SeerrDiscoverRails>,
    /// The season picked for the episode list (`None`: the first season that has episodes).
    pub(crate) episode_season: Option<i64>,
    /// The tile the title page was opened from (`None` on the other pages).
    pub(crate) hit: Option<SeerrHit>,
    /// The administrator page's own state (unused on the other pages).
    pub(crate) admin: AdminUi,
    /// The page was pushed over the settings screen: its "Server" tab can slide back to the server page there.
    pub(crate) server_tab: bool,
    /// The "Server" tab was tapped, once (the shell slides this page away).
    pub(crate) want_server: bool,
    /// The X of the page over the profile place was pressed, once.
    pub(crate) want_close: bool,
    /// A tab of the other Seerr page was tapped, once (Anfragen on the reports page and the other way round): the host
    /// swaps the page.
    pub(crate) want_dest: Option<crate::management_hub::Dest>,
}

/// Opens the request sheet of `title` at once (`season`: the one to tick) and reads what it still lacks.
pub(crate) fn open_request(
    desk: &crate::seerr_desk::Desk,
    title: &std::sync::Arc<crate::seerr_desk::Title>,
    season: Option<i64>,
) {
    let _ = title.open_sheet(season);
    let t = std::sync::Arc::clone(title);
    desk.run(async move {
        let _ = t.load_sheet().await;
    });
}

/// A tap in the open request sheet `sheet` or in the choice over it; false when it was none of theirs.
pub(crate) fn request_sheet_tap(
    desk: &crate::seerr_desk::Desk,
    title: &std::sync::Arc<crate::seerr_desk::Title>,
    sheet: &SeerrSheetInfo,
    sx: &mut UiState,
    click: (f32, f32),
    a: &Action,
) -> bool {
    let is = |s: &str| *a == Action::from(s);
    if is("sheet-close") {
        let _ = title.close_sheet();
    } else if is("sheet:confirm") {
        let t = std::sync::Arc::clone(title);
        desk.run(async move {
            let _ = t.confirm().await;
        });
    } else if is("sheet:quality") || is("sheet:folder") {
        let quality = is("sheet:quality");
        let row = if quality {
            sheet.quality.as_ref()
        } else {
            sheet.folder.as_ref()
        };
        if row.is_some_and(|r| !r.options.is_empty()) {
            sx.sheet_pick = Some((quality, click));
        }
    } else if is("sheet-pick-close") {
        sx.sheet_pick = None;
    } else if let Some((quality, id)) = sx.sheet_pick.and_then(|(quality, _)| {
        let row = if quality {
            sheet.quality.as_ref()
        } else {
            sheet.folder.as_ref()
        }?;
        row.options
            .iter()
            .enumerate()
            .find(|(n, _)| is(&format!("sheet:pick:{n}")))
            .map(|(_, o)| (quality, o.id.clone()))
    }) {
        sx.sheet_pick = None;
        if quality {
            if let Ok(id) = id.parse::<i64>() {
                let _ = title.choose_quality(id);
            }
        } else {
            let _ = title.choose_folder(id);
        }
    } else if is("sheet:4k") {
        let on = sheet.four_k.as_ref().is_some_and(|t| t.on);
        let _ = title.set_four_k(!on);
    } else if let Some(n) = sheet
        .rows
        .iter()
        .map(|r| r.number)
        .find(|n| is(&format!("sheet:season:{n}")))
    {
        let _ = title.toggle(n);
    } else {
        return false;
    }
    true
}

/// One tab of the management page: where it leads, its text, whether it is the one shown.
pub(crate) type HubTab = (crate::management_hub::Dest, String, bool);

fn tab_items(tabs: &[HubTab]) -> Vec<(String, bool)> {
    tabs.iter().map(|(_, t, on)| (t.clone(), *on)).collect()
}

impl Side {
    /// The management page's title: the Profile entry's ("Verwaltung" for an administrator, "Meine Anfragen" for an account
    /// that only reads its own), as Catalyst `ManagementHubView` titles the page with its route.
    pub(crate) fn hub_title(&self, fallback: &str) -> String {
        self.desk
            .entry()
            .map_or_else(|| fallback.to_owned(), |e| e.title)
    }

    /// The management page's tab row with `selected` on: the core's sections this form draws (the Server tab only when
    /// the settings screen lies below); empty for a single section.
    pub(crate) fn hub_tabs(&self, selected: crate::management_hub::Dest) -> Vec<HubTab> {
        let Some(entry) = self.desk.entry() else {
            return Vec::new();
        };
        let tabs: Vec<HubTab> = crate::management_hub::tabs(&entry, selected)
            .into_iter()
            .filter(|t| self.server_tab || t.0 != crate::management_hub::Dest::Server)
            .collect();
        if tabs.len() < 2 { Vec::new() } else { tabs }
    }
}

impl PageScreen {
    /// The Seerr title page of the core's screens: asks the title at once; the request sheet opens over it. `ahead`: the
    /// title a rest on its tile already read; the page starts from it and reads it again behind the content.
    pub fn seerr_live(
        env: Env,
        cx: Cx,
        w: &crate::live::Wiring,
        hit: SeerrHit,
        ahead: Option<(
            crate::seerr_desk::Desk,
            std::sync::Arc<crate::seerr_desk::Title>,
        )>,
    ) -> Option<PageScreen> {
        let (desk, title) = match ahead {
            Some(read) => read,
            None => {
                let desk = crate::seerr_desk::Desk::stored(&w.core)?;
                let title = desk.title(&hit.art, hit.id);
                (desk, title)
            }
        };
        let t = std::sync::Arc::clone(&title);
        desk.run(async move {
            let _ = t.load().await;
        });
        let mut s = PageScreen::new(env, cx, Kind::SeerrTitle, Scenario::Loading);
        s.locale = w.core.host().locale;
        s.side = Some(Side {
            desk,
            title: Some(title),
            seen: 0,
            last_rails: None,
            episode_season: None,
            hit: Some(hit),
            admin: AdminUi::default(),
            server_tab: false,
            want_server: false,
            want_close: false,
            want_dest: None,
        });
        s.refresh();
        Some(s)
    }

    /// "Meine Anfragen" over the stored Seerr session; `None` when Seerr is not connected.
    pub fn requests_live(env: Env, cx: Cx, w: &crate::live::Wiring) -> Option<PageScreen> {
        // The account's library answers which rail titles the server has (`SeerrSearchFlow.resolve`).
        let desk = crate::seerr_desk::Desk::stored(&w.core)?.with_account(w.account.clone());
        desk.load_requests();
        let mut s = PageScreen::new(env, cx, Kind::Requests, Scenario::Loading);
        s.locale = w.core.host().locale;
        s.side = Some(Side {
            desk,
            title: None,
            seen: 0,
            last_rails: None,
            episode_season: None,
            hit: None,
            admin: AdminUi::default(),
            server_tab: false,
            want_server: false,
            want_close: false,
            want_dest: None,
        });
        s.refresh();
        Some(s)
    }

    /// "Verwaltung" over the stored Seerr session: reads the queue and the problems at once; `None` when Seerr is not
    /// connected.
    pub fn admin_live(env: Env, cx: Cx, w: &crate::live::Wiring) -> Option<PageScreen> {
        PageScreen::admin_live_on(env, cx, w, false)
    }

    /// The same, on the reports tab when `issues`.
    pub fn admin_live_on(
        env: Env,
        cx: Cx,
        w: &crate::live::Wiring,
        issues: bool,
    ) -> Option<PageScreen> {
        let desk = crate::seerr_desk::Desk::stored(&w.core)?;
        desk.load_admin();
        let mut s = PageScreen::new(env, cx, Kind::SeerrAdmin, Scenario::Loading);
        s.locale = w.core.host().locale;
        let ui = AdminUi::default();
        if issues {
            ui.set_tab(swiftly_vm::AdminTab::Issues);
        }
        s.side = Some(Side {
            desk,
            title: None,
            seen: 0,
            last_rails: None,
            episode_season: None,
            hit: None,
            admin: ui,
            server_tab: false,
            want_server: false,
            want_close: false,
            want_dest: None,
        });
        s.refresh();
        Some(s)
    }

    /// The body of a page of the core's Seerr screens.
    pub(super) fn side_body(&mut self) -> Option<Body> {
        let side = self.side.as_mut()?;
        Some(match self.kind {
            Kind::SeerrAdmin => Body::Admin(Box::new(side.admin.body(
                side.desk.admin(),
                side.desk.hub().info().state,
                side.hub_title(swiftly_l10n::tr("Verwaltung")),
                |on| side.hub_tabs(on),
            ))),
            Kind::SeerrTitle => {
                let hit = side.hit.clone()?;
                Body::Title(Box::new(TitlePart {
                    info: side.title.as_ref()?.info(),
                    quota: side.desk.hub().quota_line(hit.art.clone()),
                    hit,
                    season: side.episode_season,
                }))
            }
            _ => Body::Requests(
                Box::new(side.desk.lists().requests()),
                side.hub_title(swiftly_l10n::tr("Meine Anfragen")),
                side.hub_tabs(crate::management_hub::Dest::Requests),
                Box::new(side.admin.pane()),
                self.root.then(|| {
                    let Some(rails) = request_rails(
                        &mut side.last_rails,
                        side.desk.lists().discover(),
                        side.desk.busy(),
                    ) else {
                        return RequestRoot::Waiting;
                    };
                    let cards: Vec<(String, i64)> = rails
                        .rails
                        .iter()
                        .flat_map(|r| r.tiles.iter().map(|t| (t.art.clone(), t.tmdb)))
                        .collect();
                    side.desk.resolve_own(&cards);
                    RequestRoot::Ready(Box::new((rails, side.desk.own())))
                }),
            ),
        })
    }

    /// The hub this Seerr page reads with (`None`: not a Seerr page).
    pub(crate) fn seerr_hub(&self) -> Option<&std::sync::Arc<crate::seerr_desk::Hub>> {
        self.side.as_ref().map(|s| s.desk.hub())
    }

    /// The page was pushed over the settings screen (its "Server" tab leads back to the server page there).
    pub fn set_server_tab(&mut self, on: bool) {
        if let Some(s) = self.side.as_mut() {
            s.server_tab = on;
        }
    }

    /// The "Server" tab was tapped, once (the shell slides this page away and the settings screen shows the server).
    pub fn take_server_open(&mut self) -> bool {
        self.side
            .as_mut()
            .is_some_and(|s| std::mem::take(&mut s.want_server))
    }

    /// A tab of the other Seerr page was tapped, once (the host swaps the page for the one `dest` names).
    pub fn take_tab_dest(&mut self) -> Option<crate::management_hub::Dest> {
        self.side.as_mut().and_then(|s| s.want_dest.take())
    }

    /// A call of the core's Seerr screens is out or an answer has not been drawn yet.
    pub(super) fn side_busy(&self) -> bool {
        self.side
            .as_ref()
            .is_some_and(|s| s.desk.busy() || s.desk.changed() != s.seen)
    }

    /// The taps of the Seerr pages; `true` when the tap was one of theirs.
    pub(super) fn side_tap(&mut self, a: &Action) -> bool {
        let is = |s: &str| *a == Action::from(s);
        if let Some(side) = self.side.as_mut()
            && matches!(self.kind, Kind::SeerrAdmin | Kind::Requests)
        {
            use crate::management_hub::Dest;
            let on = if self.kind == Kind::Requests {
                Dest::Requests
            } else if side.admin.tab_is(swiftly_vm::AdminTab::Issues) {
                Dest::Reports
            } else {
                Dest::Queue
            };
            for (n, (dest, _, _)) in side.hub_tabs(on).iter().enumerate() {
                if is(&format!("hub:{n}")) {
                    let admin = self.kind == Kind::SeerrAdmin;
                    match dest {
                        Dest::Server => side.want_server = true,
                        Dest::Queue if admin => side.admin.set_tab(swiftly_vm::AdminTab::Requests),
                        Dest::Reports if admin => side.admin.set_tab(swiftly_vm::AdminTab::Issues),
                        Dest::Requests if !admin => {}
                        // The other page (an account that only reads its own: Anfragen and Meldungen are two pages).
                        other => side.want_dest = Some(*other),
                    }
                    return true;
                }
            }
        }
        if is("place:close") {
            if let Some(side) = self.side.as_mut() {
                let desk = side.desk.clone();
                while side.admin.page_over() && side.admin.close_front(&desk) {}
                side.want_close = true;
            }
            return true;
        }
        let Some(side) = self.side.as_ref() else {
            return false;
        };
        let desk = side.desk.clone();
        if self.kind == Kind::SeerrAdmin {
            return side.admin.tap(&desk, a);
        }
        if self.kind == Kind::Requests {
            let lists = std::sync::Arc::clone(desk.lists());
            let info = lists.requests();
            if is("retry") {
                desk.load_requests();
                return true;
            }
            // A card of Seerr's discover rails (the sidebar's "Anfragen"): the title's page.
            for (r, rail) in lists.discover().rails.iter().enumerate() {
                for (i, t) in rail.tiles.iter().enumerate() {
                    if is(&format!("rail-{r}:{i}")) {
                        // A title the library has opens its own page.
                        if let Some(own) = desk.own().get(&(t.art.clone(), t.tmdb)) {
                            self.own_tapped = Some(Tile {
                                id: own.id.clone(),
                                row_key: own.id.clone(),
                                title: t.title.clone(),
                                subtitle: t.year.map(|y| y.to_string()),
                                progress: None,
                                image: None,
                                badges: Vec::new(),
                                remaining: None,
                                facts: TileFacts {
                                    kind: Some(
                                        if t.art == "tv" { "Series" } else { "Movie" }.to_owned(),
                                    ),
                                    name: t.title.clone(),
                                    ..TileFacts::default()
                                },
                            });
                        } else {
                            self.seerr_tapped = Some(hit_of(t));
                        }
                        return true;
                    }
                }
            }
            for (n, p) in info.pills.iter().enumerate() {
                if is(&format!("pill:{n}")) {
                    let _ = lists.select_pill(p.pill);
                    return true;
                }
            }
            // An open card (and its sure-question) takes its own taps: verbs, close, decline.
            if side.admin.pane().0 != AdminPane::List && side.admin.tap(&desk, a) {
                return true;
            }
            for (n, r) in info.rows.iter().enumerate() {
                if is(&format!("withdraw:{}", r.id)) {
                    let id = r.id;
                    desk.run(async move {
                        let _ = lists.withdraw(id).await;
                    });
                    return true;
                }
                // The Mac opens the request's card here (`RequestDetailView`), not the title page.
                if is(&format!("row:{n}")) {
                    side.admin.open_mine(&desk, r.id);
                    return true;
                }
            }
            return false;
        }
        let Some(title) = side.title.clone() else {
            return false;
        };
        let info = title.info();
        if request_sheet_tap(&desk, &title, &info.sheet, &mut self.host.sx, self.click, a) {
            return true;
        }
        let open = |title: std::sync::Arc<crate::seerr_desk::Title>, season: Option<i64>| {
            open_request(&desk, &title, season);
        };
        if is("overview") {
            self.host.sx.overview_open = !self.host.sx.overview_open;
        } else if is("primary") {
            open(title, None);
        } else if is("share") {
            // The desktop has no share sheet: the link goes to the clipboard and the hint strip says so.
            let link = format!("https://www.themoviedb.org/{}/{}", info.art, info.tmdb);
            let _ = crate::signin_flows::copy_text(&link);
            crate::desk::post_hint(swiftly_l10n::tr("Kopiert").to_string());
        } else if let Some(n) = (0..4_u8).find(|n| is(&format!("tab:{n}"))) {
            // `PageTab.onReselect`: the season's tab opens the list of the seasons once it is the open one.
            if n == 0 && self.host.sx.tab == 0 && !info.seasons.is_empty() {
                self.host.sx.season_pick = Some(self.click);
            }
            self.host.sx.tab = n;
        } else if is("season-close") {
            self.host.sx.season_pick = None;
        } else if is("retry") {
            desk.run(async move {
                let _ = title.load().await;
            });
        } else if let Some(n) = info
            .seasons
            .iter()
            .map(|r| r.number)
            .find(|n| is(&format!("season:{n}")))
        {
            // The list closes, the page shows that season's episodes and the request sheet opens with it.
            self.host.sx.season_pick = None;
            if let Some(s) = self.side.as_mut() {
                s.episode_season = Some(n);
            }
            open(title, Some(n));
        } else if let Some(c) = info
            .cast
            .iter()
            .enumerate()
            .find(|(n, _)| is(&format!("person:c{n}")))
            .map(|(_, c)| c)
        {
            // The same open-person rule as every host: a Seerr cast tile has no library id, only the TMDB one.
            let seerr = c.person_ref();
            self.person_tapped = Some(super::PersonTap {
                id: String::new(),
                name: c.name.clone(),
                role: c.role.clone(),
                image: super::remote(
                    seerr.image.as_deref(),
                    swiftly_vm::ImageKind::Poster,
                    185,
                    185,
                ),
                origin: Some(info.title.clone()),
                tmdb: Some(seerr.tmdb),
            });
        } else if let Some(t) = info
            .similar
            .iter()
            .enumerate()
            .find(|(n, _)| is(&format!("similar:{n}")))
            .map(|(_, t)| t)
        {
            self.seerr_tapped = Some(hit_of(t));
        } else {
            return false;
        }
        true
    }
}

// ---- "Verwaltung" ---------------------------------------------------------------------------------------------------

/// The pane of the administrator page that lies over the list: nothing, a request's card or the decline question.
#[derive(Clone, PartialEq, Default)]
pub(crate) enum AdminPane {
    #[default]
    List,
    /// A request's card (its lines come from the core when they arrive).
    Request(i64),
    /// "Anfrage ablehnen?" for this request; from the card it goes back to the card (the Mac's sheet lies over it).
    Decline {
        id: i64,
        title: String,
        from_card: bool,
    },
}

/// The card of an open request: being read, read, or not readable (never "Lade ..." for a read that failed).
#[derive(Clone, PartialEq, Default)]
pub(crate) enum CardState {
    #[default]
    Loading,
    Ready(Box<swiftly_vm::SeerrRequestCard>),
    Failed,
}

impl From<Option<swiftly_vm::SeerrRequestCard>> for CardState {
    fn from(read: Option<swiftly_vm::SeerrRequestCard>) -> CardState {
        read.map_or(CardState::Failed, |c| CardState::Ready(Box::new(c)))
    }
}

/// Everything the administrator page draws.
#[derive(Clone, PartialEq)]
pub(crate) struct AdminBody {
    /// The page's title: the Profile entry's ("Verwaltung", or "Meine Meldungen" for an account that only reads its own).
    pub(crate) title: String,
    pub(crate) tabs: Vec<swiftly_vm::SeerrTabInfo>,
    pub(crate) tab: swiftly_vm::AdminTab,
    /// Where the account's sign-in at Seerr stands: what it may manage (`tabs`) is only known once that was answered.
    pub(crate) access: swiftly_vm::HubState,
    /// The management page's tab row (`management_hub::tabs`); empty for a single section.
    pub(crate) hub: Vec<HubTab>,
    pub(crate) queue: SeerrRequestsInfo,
    pub(crate) issues: swiftly_vm::SeerrIssuesInfo,
    pub(crate) pane: AdminPane,
    pub(crate) card: CardState,
    /// The open problem with its thread (the core keeps which one).
    pub(crate) issue: Option<swiftly_vm::SeerrIssueDetail>,
    /// The report whose page is open: `false` until its thread was read (or could not be).
    pub(crate) thread: Option<(i64, bool)>,
    /// The reply field under the thread (its text, caret and blink) and whether a reply is on its way.
    pub(crate) reply: swiftly_ui::field::FieldView,
    pub(crate) reply_state: ReplyState,
}

/// The reply under an open problem: being written, or on its way to Seerr (the field and "Senden" wait meanwhile).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ReplyState {
    #[default]
    Writing,
    Sending,
}

struct AdminSt {
    tab: Option<swiftly_vm::AdminTab>,
    pane: AdminPane,
    card: CardState,
    /// The open card came from "Meine Anfragen" (its row can withdraw; the queue's cannot).
    mine: bool,
    /// The open report and whether its read is done.
    thread: Option<(i64, bool)>,
    /// The reply field; one editor, reset when another problem opens or the thread closes.
    reply: swiftly_ui::field::FieldState,
    reply_for: Option<i64>,
    reply_state: ReplyState,
    /// Counts the fields: a reply answers only the field it was written in.
    reply_turn: u64,
    now: f64,
}

impl AdminSt {
    /// Another problem (or none) means a fresh, unfocused field.
    fn reply_to(&mut self, open: Option<i64>) {
        if self.reply_for != open {
            self.reply_for = open;
            self.reply = swiftly_ui::field::FieldState::new(swiftly_text::TextEditor::multi_line());
            self.reply_state = ReplyState::Writing;
            self.reply_turn += 1;
        }
    }

    /// The reply written in field `turn` came back. Meanwhile another problem may be open, with a text of its own.
    fn replied(&mut self, turn: u64, went_through: bool) {
        if self.reply_turn != turn {
            return;
        }
        self.reply_state = ReplyState::Writing;
        if went_through {
            self.reply.editor.set_text("");
        }
    }
}

impl Default for AdminSt {
    fn default() -> AdminSt {
        AdminSt {
            tab: None,
            pane: AdminPane::default(),
            card: CardState::Loading,
            mine: false,
            thread: None,
            reply: swiftly_ui::field::FieldState::new(swiftly_text::TextEditor::multi_line()),
            reply_for: None,
            reply_state: ReplyState::Writing,
            reply_turn: 0,
            now: 0.0,
        }
    }
}

/// What the page keeps besides the core's states: the tab, the pane over the list and the card of the open request.
#[derive(Clone, Default)]
pub(crate) struct AdminUi {
    st: std::sync::Arc<std::sync::Mutex<AdminSt>>,
}

fn held<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl AdminUi {
    /// The page now: the core's tabs (only those the rights allow), queue and problems, plus this page's pane.
    pub(crate) fn body(
        &self,
        admin: &crate::seerr_desk::Admin,
        access: swiftly_vm::HubState,
        title: String,
        hub: impl Fn(crate::management_hub::Dest) -> Vec<HubTab>,
    ) -> AdminBody {
        let tabs = admin.tabs();
        let mut st = held(&self.st);
        let issue = admin.issue_detail(false);
        st.reply_to(issue.as_ref().map(|d| d.row.id));
        let tab = st
            .tab
            .filter(|t| tabs.iter().any(|x| x.tab == *t))
            .or_else(|| tabs.first().map(|t| t.tab))
            .unwrap_or(swiftly_vm::AdminTab::Requests);
        let on = if tab == swiftly_vm::AdminTab::Issues {
            crate::management_hub::Dest::Reports
        } else {
            crate::management_hub::Dest::Queue
        };
        AdminBody {
            title,
            tabs,
            tab,
            access,
            hub: hub(on),
            queue: admin.requests(),
            issues: admin.issues(),
            pane: st.pane.clone(),
            card: st.card.clone(),
            issue,
            thread: st.thread,
            reply: st.reply.view(
                swiftly_l10n::tr("Antwort schreiben \u{2026}"),
                false,
                st.now,
            ),
            reply_state: st.reply_state,
        }
    }

    /// The clock of the caret's blink (the page's frame time).
    pub(crate) fn set_now(&self, now: f64) {
        held(&self.st).now = now;
    }

    /// What lies over the list, by name: another one opens under another click.
    pub(crate) fn front(&self) -> Option<String> {
        let st = held(&self.st);
        match &st.pane {
            AdminPane::List => st.thread.map(|(id, _)| format!("issue:{id}")),
            AdminPane::Request(id) => Some(format!("card:{id}")),
            AdminPane::Decline { id, .. } => Some(format!("decline:{id}")),
        }
    }

    /// An opened request or report shows as a page of its own over the list.
    pub(crate) fn page_over(&self) -> bool {
        let st = held(&self.st);
        match &st.pane {
            AdminPane::List => st.thread.is_some(),
            AdminPane::Request(_) => true,
            AdminPane::Decline { from_card, .. } => *from_card,
        }
    }

    /// Closes the card, the question or the report that is open, as its own way out does.
    pub(crate) fn close_front(&self, desk: &crate::seerr_desk::Desk) -> bool {
        self.front().is_some() && self.tap(desk, &Action::from("sheet-close"))
    }

    /// The pane over "Meine Anfragen" (the same state the administrator page keeps: one card, one sure-question).
    pub(crate) fn pane(&self) -> (AdminPane, CardState) {
        let st = held(&self.st);
        (st.pane.clone(), st.card.clone())
    }

    /// A row of "Meine Anfragen" opens its card; the card is read from the account's own list so it can withdraw.
    pub(crate) fn open_mine(&self, desk: &crate::seerr_desk::Desk, id: i64) {
        {
            let mut st = held(&self.st);
            st.pane = AdminPane::Request(id);
            st.card = CardState::Loading;
            st.mine = true;
        }
        let slot = std::sync::Arc::clone(&self.st);
        let admin = std::sync::Arc::clone(desk.admin());
        let lists = std::sync::Arc::clone(desk.lists());
        desk.run(async move {
            reread(&slot, &admin, &lists, id, true).await;
        });
    }

    /// Whether the reply field has the keyboard.
    pub(crate) fn wants_text(&self) -> bool {
        let st = held(&self.st);
        st.reply.focused && st.reply_for.is_some()
    }

    /// The next moment (ms, app clock) the reply field's caret toggles, while it has the keyboard.
    pub(crate) fn next_wake(&self, now: f64) -> Option<f64> {
        let st = held(&self.st);
        (st.reply.focused && st.reply_for.is_some())
            .then(|| swiftly_ui::field::next_blink_at(now, st.reply.last_input_ms))
    }

    /// Takes the keyboard away from the reply field.
    pub(crate) fn blur(&self) {
        let mut st = held(&self.st);
        let now = st.now;
        st.reply.set_focused(false, now);
    }

    /// One text-input event into the reply field: `None` when it has no keyboard, else whether Return was pressed.
    fn feed(&self, ev: &swiftly_text::TextInputEvent) -> Option<bool> {
        let mut st = held(&self.st);
        if !(st.reply.focused && st.reply_for.is_some()) {
            return None;
        }
        if st.reply_state == ReplyState::Sending {
            return Some(false);
        }
        let now = st.now;
        let mut clip = crate::field_book::SystemClipboard;
        Some(st.reply.apply(ev, &mut clip, now).submitted)
    }

    /// One text-input event for the reply field; Return begins a new line (`axis: .vertical`), the round button sends. Returns
    /// whether the field took it.
    pub(crate) fn edit(
        &self,
        desk: &crate::seerr_desk::Desk,
        ev: &swiftly_text::TextInputEvent,
    ) -> bool {
        let Some(submitted) = self.feed(ev) else {
            return false;
        };
        if submitted {
            self.send(desk);
        }
        true
    }

    /// The text written so far (tests).
    pub(crate) fn reply_text(&self) -> String {
        held(&self.st).reply.editor.text().to_owned()
    }

    /// Posts the written reply through the core; the field clears when it went through (the core's error line shows
    /// otherwise and the text stays for another try).
    pub(crate) fn send(&self, desk: &crate::seerr_desk::Desk) {
        let admin = std::sync::Arc::clone(desk.admin());
        let (text, turn) = {
            let mut st = held(&self.st);
            let text = st.reply.editor.text().trim().to_owned();
            if text.is_empty() || st.reply_state == ReplyState::Sending {
                return;
            }
            st.reply_state = ReplyState::Sending;
            (text, st.reply_turn)
        };
        let slot = std::sync::Arc::clone(&self.st);
        desk.run(async move {
            let out = admin.reply(text).await;
            held(&slot).replied(turn, out.is_some_and(|d| d.error.is_none()));
        });
    }

    /// Chooses the tab (the management page's tab row).
    pub(crate) fn set_tab(&self, tab: swiftly_vm::AdminTab) {
        held(&self.st).tab = Some(tab);
    }

    /// Whether `tab` is the one chosen (before the first choice: the first of the core's tabs).
    pub(crate) fn tab_is(&self, tab: swiftly_vm::AdminTab) -> bool {
        held(&self.st).tab == Some(tab)
    }

    /// Opens the page of report `id` and reads its thread, also for another try.
    fn read_thread(&self, st: &mut AdminSt, desk: &crate::seerr_desk::Desk, id: i64) {
        st.thread = Some((id, false));
        let slot = std::sync::Arc::clone(&self.st);
        let admin = std::sync::Arc::clone(desk.admin());
        desk.run(async move {
            let _ = admin.open_issue(id).await;
            if let Some(t) = held(&slot).thread.as_mut().filter(|t| t.0 == id) {
                t.1 = true;
            }
        });
    }

    /// A tap on the administrator page; every decision is the core's call, this only names which one.
    pub(crate) fn tap(&self, desk: &crate::seerr_desk::Desk, a: &Action) -> bool {
        let is = |s: &str| *a == Action::from(s);
        let admin = std::sync::Arc::clone(desk.admin());
        let title = swiftly_l10n::tr("Verwaltung").to_owned();
        let b = self.body(&admin, desk.hub().info().state, title, |_| Vec::new());
        let mut st = held(&self.st);
        // The verbs of an open card keep the card (it reads again); "Zur\u{fc}ckziehen" is the one that leaves it.
        if let AdminPane::Request(id) = st.pane.clone() {
            let mine = st.mine;
            if is(CARD_RETRY) {
                st.card = CardState::Loading;
                let slot = std::sync::Arc::clone(&self.st);
                let lists = std::sync::Arc::clone(desk.lists());
                desk.run(async move {
                    reread(&slot, &admin, &lists, id, mine).await;
                });
                return true;
            }
            if is(&format!("approve:{id}")) || is(&format!("retry:{id}")) {
                let approve = is(&format!("approve:{id}"));
                let slot = std::sync::Arc::clone(&self.st);
                let lists = std::sync::Arc::clone(desk.lists());
                desk.run(async move {
                    let _ = if approve {
                        admin.approve(id).await
                    } else {
                        admin.retry(id).await
                    };
                    reread(&slot, &admin, &lists, id, mine).await;
                });
                return true;
            }
            if is(&format!("decline:{id}")) {
                let title = match &st.card {
                    CardState::Ready(c) => c.row.title.clone(),
                    _ => String::new(),
                };
                st.pane = AdminPane::Decline {
                    id,
                    title,
                    from_card: true,
                };
                return true;
            }
            if is(&format!("withdraw:{id}")) {
                st.pane = AdminPane::List;
                st.card = CardState::Loading;
                st.mine = false;
                let lists = std::sync::Arc::clone(desk.lists());
                desk.run(async move {
                    let _ = lists.withdraw(id).await;
                });
                return true;
            }
        }
        if is(THREAD_RETRY) {
            if let Some((id, true)) = st.thread {
                self.read_thread(&mut st, desk, id);
            }
            return true;
        }
        if is("reply-field") {
            let now = st.now;
            st.reply.set_focused(true, now);
            return true;
        }
        if is("reply-send") {
            drop(st);
            self.send(desk);
            return true;
        }
        // Any other tap takes the keyboard from the field.
        let now = st.now;
        st.reply.set_focused(false, now);
        if is("retry") {
            let hub = std::sync::Arc::clone(desk.hub());
            desk.run(async move {
                // Without an answer about the account there is no section to read yet.
                if admin.tabs().is_empty() {
                    let _ = hub.refresh().await;
                    let _ = admin.load_all().await;
                    return;
                }
                let _ = admin.load_requests().await;
                let _ = admin.load_issues().await;
            });
            return true;
        }
        if is("sheet-close") {
            if let AdminPane::Decline {
                id,
                from_card: true,
                ..
            } = st.pane
            {
                // "Abbrechen" on the sure-question: back to the card under it.
                st.pane = AdminPane::Request(id);
            } else if st.pane != AdminPane::List {
                st.pane = AdminPane::List;
                st.card = CardState::Loading;
                if std::mem::take(&mut st.mine) {
                    // The card may have changed the request: "Meine Anfragen" reads again (the Mac's `changed`).
                    desk.load_requests();
                }
            } else if st.thread.take().is_some() {
                admin.close_issue();
            }
            return true;
        }
        if is("decline-confirm") {
            if let AdminPane::Decline { id, from_card, .. } = st.pane.clone() {
                // From the card the card stays and reads again; from the list the list shows the verdict.
                let mine = st.mine;
                st.pane = if from_card {
                    AdminPane::Request(id)
                } else {
                    AdminPane::List
                };
                let slot = std::sync::Arc::clone(&self.st);
                let lists = std::sync::Arc::clone(desk.lists());
                desk.run(async move {
                    let _ = admin.decline(id).await;
                    if from_card {
                        reread(&slot, &admin, &lists, id, mine).await;
                    }
                });
            }
            return true;
        }
        if is("issue-resolve") || is("issue-reopen") {
            let resolve = is("issue-resolve");
            desk.run(async move {
                if resolve {
                    let _ = admin.resolve_issue().await;
                } else {
                    let _ = admin.reopen_issue().await;
                }
            });
            return true;
        }
        for (n, t) in b.tabs.iter().enumerate() {
            if is(&format!("tab:{n}")) {
                st.tab = Some(t.tab);
                return true;
            }
        }
        for (n, p) in b.queue.pills.iter().enumerate() {
            if is(&format!("pill:{n}")) {
                let _ = admin.select_pill(p.pill);
                return true;
            }
        }
        for (n, p) in b.issues.pills.iter().enumerate() {
            if is(&format!("ipill:{n}")) {
                let _ = admin.select_issue_pill(p.pill);
                return true;
            }
        }
        for r in &b.issues.rows {
            if is(&format!("issue:{}", r.id)) {
                self.read_thread(&mut st, desk, r.id);
                return true;
            }
        }
        for (n, r) in b.queue.rows.iter().enumerate() {
            let id = r.id;
            if is(&format!("approve:{id}")) || is(&format!("retry:{id}")) {
                let approve = is(&format!("approve:{id}"));
                st.pane = AdminPane::List;
                st.card = CardState::Loading;
                desk.run(async move {
                    let _ = if approve {
                        admin.approve(id).await
                    } else {
                        admin.retry(id).await
                    };
                });
                return true;
            }
            if is(&format!("decline:{id}")) {
                st.pane = AdminPane::Decline {
                    id,
                    title: r.title.clone(),
                    from_card: false,
                };
                return true;
            }
            if is(&format!("row:{n}")) {
                st.pane = AdminPane::Request(id);
                st.card = CardState::Loading;
                st.mine = false;
                let slot = std::sync::Arc::clone(&self.st);
                let lists = std::sync::Arc::clone(desk.lists());
                desk.run(async move {
                    reread(&slot, &admin, &lists, id, false).await;
                });
                return true;
            }
        }
        false
    }
}

/// "Anfrage ablehnen?": the sure-question over a request.
fn decline_sheet(k: &Kit, title: &str, at: Option<(f32, f32)>) -> Node {
    let f = crate::forms::fm(k.env);
    let mut sheet = crate::load_panel::ClickSheet::new(k.cx, swiftly_l10n::tr("Anfrage ablehnen?"))
        .closing("sheet-close");
    sheet.name(k.cx, title, 2);
    sheet.gap(4.0);
    sheet.note(
        k.cx,
        swiftly_l10n::tr("Wer sie gestellt hat, sieht nur \u{201e}Abgelehnt\u{201c}."),
        12.0,
    );
    sheet.line();
    sheet.word(
        k.cx,
        &f,
        Some("decline-confirm"),
        swiftly_l10n::tr("Ablehnen"),
        crate::look_glow::warning(),
        crate::load_panel::CLICK_ROW,
    );
    sheet.line();
    sheet.cancel(k.cx, &f, "sheet-close", swiftly_l10n::tr("Abbrechen"));
    sheet.node(k.env, at)
}

/// Reads the card of request `id` again (from the account's own list or the queue) and keeps it, if that card is still
/// the open one.
async fn reread(
    slot: &std::sync::Mutex<AdminSt>,
    admin: &crate::seerr_desk::Admin,
    lists: &crate::seerr_desk::Lists,
    id: i64,
    mine: bool,
) {
    let read = if mine {
        lists.request_detail(id).await
    } else {
        admin.request_detail(id).await
    };
    let mut st = held(slot);
    if st.pane == AdminPane::Request(id) {
        st.card = CardState::from(read);
    }
}

/// One problem (`issueRow`): a compact poster row with "Bild \u{b7} Staffel 2 \u{b7} Folge 3 \u{b7} bei 23:14" in the quiet text
/// colour and "Offen \u{b7} Lena" under it, in the warning colour while it is open.
fn issue_row(k: &Kit, r: &swiftly_vm::SeerrIssueRow) -> Node {
    let key = format!("issue:{}", r.id);
    let place = [
        Some(r.kind_word.as_str()),
        r.place.as_deref(),
        r.time_text.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" \u{b7} ");
    let who = [Some(r.status_word.as_str()), r.reporter.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    let poster = k.art.node_plain(
        remote(r.poster.as_deref(), swiftly_vm::ImageKind::Poster, 185, 278).as_ref(),
        false,
        &r.title,
        48.0,
        72.0,
        12.0,
    );
    let lines = vec![
        small_line(k, &place, color::TEXT_SECONDARY, 2),
        small_line(
            k,
            &who,
            if r.is_open {
                crate::look_glow::warning()
            } else {
                color::TEXT_TERTIARY
            },
            1,
        ),
    ];
    poster_row(k, poster, &r.title, lines, true, Some(key.as_str()))
        .hover_surface(rgba(color::TEXT_PRIMARY, 0.06), 12.0)
        .a11y_label(
            swiftly_ui::a11y::Role::Button,
            format!("{}, {}", r.title, place),
        )
}

/// The reading column of an opened request or report (`Theme.readWidth` with the page margin on both sides).
fn detail_width(k: &Kit) -> f32 {
    hub_width(k)
}

/// A page over the list (`RequestDetailView`, `IssueDetailView`): the title with the way back over `body` in the reading column.
/// In the profile place it fills the right column, the list stays beside it (F-346); else it is a pushed page with the big title.
fn detail_page(k: &Kit, title: &str, body: Option<Node>, strength: u8) -> Node {
    let edge = k.lk.edge;
    let body = body.unwrap_or_else(|| Node::fixed(0.0, 0.0));
    let page = if crate::forms::in_place_build() {
        let body = Node::scroll(
            Axis::Vertical,
            None,
            wide(
                body.padding(ins(0.0, edge, 40.0, edge)),
                Alignment::TOP_LEADING,
            ),
        )
        .key("detail-scroll");
        crate::forms::hosted_page(k.cx, k.icons, k.env, &crate::forms::fm(k.env), title, body)
    } else {
        let column = Node::vstack(
            Align::Start,
            Some(18.0),
            vec![
                pushed_header(k, title, None),
                body.padding(ins(0.0, edge, 40.0, edge)),
            ],
        );
        let scroll = Node::scroll(Axis::Vertical, None, wide(column, Alignment::TOP_LEADING))
            .key("detail-scroll");
        fill_frame(scroll, Alignment::TOP_LEADING)
            .overlay(
                crate::detail_screen::top_bar(
                    k,
                    title,
                    crate::home::HeadBar::subpage(strength),
                    None,
                ),
                Alignment::TOP,
            )
            .background(
                Node::rect(color(color::SURFACE_BASE), 0.0),
                Alignment::CENTER,
            )
    };
    // The list under it is out of reach.
    let ground =
        Node::rect(color(color::SURFACE_BASE), 0.0).on_tap_silent(Action::from("detail-ground"));
    fill_frame(
        Node::zstack(Alignment::TOP_LEADING, vec![ground, page]),
        Alignment::TOP_LEADING,
    )
}

/// What stands on such a page while it is read: the ring of the lists.
fn detail_ring(sx: &UiState) -> Option<Node> {
    ring_row(sx).pop()
}

/// "Erneut versuchen" on the page of a request and on that of a report.
const CARD_RETRY: &str = "card-retry";
const THREAD_RETRY: &str = "thread-retry";

/// What stands on such a page when Seerr could not read it; `retry` reads it again.
fn detail_failed(k: &Kit, text: &str, retry: &str) -> Node {
    list_status(
        k,
        "wifi-slash",
        swiftly_l10n::tr("Seerr antwortet gerade nicht"),
        text,
        Some((swiftly_l10n::tr("Erneut versuchen"), retry)),
        true,
        420.0,
    )
}

/// Text of an opened request or report in the app's typeface, wrapping at `w`.
fn detail_text(
    k: &Kit,
    s: &str,
    (size, bold): (f32, u16),
    c: swiftly_design::Colour,
    lines: Option<usize>,
    w: f32,
) -> Node {
    crate::forms::text_ct(
        k.cx,
        s,
        weight(k.lk.body, size, bold),
        c,
        lines,
        swiftly_text::Align::Start,
    )
    .frame(Some(w), None, Alignment::LEADING)
}

/// A button over the whole column: the white main one (52, corner 16, 17 semibold) or the grey second one (44, corner 12, 15
/// semibold).
fn detail_button(k: &Kit, label: &str, key: &str, primary: bool) -> Node {
    let (h, corner, size, fg, fill, lit) = if primary {
        (
            52.0,
            16.0,
            17.0,
            crate::look_glow::on_accent(),
            Color::WHITE,
            color::SURFACE_BASE,
        )
    } else {
        (
            44.0,
            swiftly_ui::corner::CONTROL,
            15.0,
            color::TEXT_PRIMARY,
            color(color::SURFACE_CONTROL),
            color::TEXT_PRIMARY,
        )
    };
    crate::forms::text_ct(
        k.cx,
        label,
        weight(k.lk.body, size, 600),
        fg,
        Some(1),
        swiftly_text::Align::Center,
    )
    .frame(Some(detail_width(k)), Some(h), Alignment::CENTER)
    .background(Node::rect(fill, corner), Alignment::CENTER)
    .key(key)
    .on_tap(Action::from(key))
    .hover_surface(rgba(lit, 0.10), corner)
    .press_style(if primary {
        PressStyle::Primary
    } else {
        PressStyle::Button
    })
    .a11y_label(swiftly_ui::a11y::Role::Button, label.to_owned())
}

/// An opened request, or the question over it when it was asked there.
fn request_pane(k: &Kit, pane: &AdminPane, card: &CardState, sx: &UiState) -> Node {
    let page = |id: i64| {
        let (title, body) = match card {
            CardState::Loading => (swiftly_l10n::tr("Anfrage"), detail_ring(sx)),
            CardState::Failed => (
                swiftly_l10n::tr("Anfrage"),
                Some(detail_failed(
                    k,
                    swiftly_l10n::tr("Diese Anfrage lässt sich gerade nicht lesen."),
                    CARD_RETRY,
                )),
            ),
            CardState::Ready(c) => (c.row.title.as_str(), Some(request_card(k, c, id))),
        };
        detail_page(k, title, body, sx.page_over.unwrap_or(0))
    };
    match pane {
        AdminPane::Decline {
            id,
            title,
            from_card,
        } => {
            let ask = decline_sheet(k, title, sx.sheet_at);
            if *from_card {
                crate::desk::over(page(*id), Some(ask), Alignment::TOP_LEADING)
            } else {
                ask
            }
        }
        AdminPane::Request(id) => page(*id),
        AdminPane::List => Node::fixed(0.0, 0.0),
    }
}

/// `RequestDetailView`: the poster (80 x 120) beside the kind (13) and the state (its symbol and the line, 14 medium, with the bar
/// while it downloads), one card of label / value rows and the verbs the core allows, as buttons over the column. The title is the
/// page's own.
fn request_card(k: &Kit, c: &swiftly_vm::SeerrRequestCard, id: i64) -> Node {
    let r = &c.row;
    let w = detail_width(k);
    let poster = k.art.node_for(
        remote(r.poster.as_deref(), swiftly_vm::ImageKind::Poster, 185, 278).as_ref(),
        false,
        &r.title,
        80.0,
        120.0,
        // `Theme.cornerTile`.
        tile_corner(k),
    );
    let text_w = w - 80.0 - 12.0;
    let art = if r.art == "tv" {
        swiftly_l10n::tr("Serie")
    } else {
        swiftly_l10n::tr("Film")
    };
    let kind = [Some(art), r.detail.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    let tint = badge_colour(r.badge.kind);
    let state = Node::hstack(
        Align::Center,
        Some(4.0),
        vec![
            k.icons
                .node(badge_asset(&r.badge.symbol), 12.0, true, color(tint))
                .a11y_hidden(),
            crate::forms::text_ct(
                k.cx,
                &r.badge.line,
                weight(k.lk.body, 14.0, 500),
                tint,
                Some(2),
                swiftly_text::Align::Start,
            ),
        ],
    )
    .frame(Some(text_w), None, Alignment::LEADING);
    let mut col = vec![
        detail_text(k, &kind, (13.0, 400), color::TEXT_TERTIARY, None, text_w),
        state,
    ];
    if let Some(p) = r.badge.progress {
        col.push(progress_bar(p, text_w).padding(ins(4.0, 0.0, 0.0, 0.0)));
    }
    let mut kids = vec![Node::hstack(
        Align::Start,
        Some(12.0),
        vec![poster, Node::vstack(Align::Start, Some(4.0), col)],
    )];
    let mut lines = vec![];
    for (n, row) in c.rows.iter().enumerate() {
        if n > 0 {
            lines.push(
                Node::rect(Color::new(1.0, 1.0, 1.0, 0.06), 0.0)
                    .frame(Some(w - 16.0), Some(1.0), Alignment::CENTER)
                    .padding(ins(0.0, 16.0, 0.0, 0.0)),
            );
        }
        let cell = |s: &str, c, align| {
            crate::forms::text_ct(k.cx, s, weight(k.lk.body, 15.0, 400), c, None, align)
        };
        lines.push(
            Node::hstack(
                Align::Start,
                Some(12.0),
                vec![
                    cell(
                        &row.label,
                        color::TEXT_SECONDARY,
                        swiftly_text::Align::Start,
                    ),
                    Node::rest(),
                    cell(&row.value, color::TEXT_PRIMARY, swiftly_text::Align::End),
                ],
            )
            .padding(ins(12.0, 16.0, 12.0, 16.0))
            .frame(Some(w), None, Alignment::LEADING),
        );
    }
    if !lines.is_empty() {
        kids.push(
            Node::vstack(Align::Start, Some(0.0), lines)
                .frame(Some(w), None, Alignment::LEADING)
                .background(
                    Node::rect(
                        color(color::SURFACE_GROUP),
                        // `CardView`: `radius.card`.
                        swiftly_ui::corner::CARD,
                    ),
                    Alignment::CENTER,
                ),
        );
    }
    let mut verbs = vec![];
    if r.work == RowWork::Working {
        verbs.push(
            crate::forms::text_ct(
                k.cx,
                r.work_text.as_deref().unwrap_or(""),
                weight(k.lk.small, 15.0, 500),
                crate::look_glow::accent(),
                None,
                swiftly_text::Align::Center,
            )
            .frame(Some(w), None, Alignment::CENTER),
        );
    }
    for (on, label, key, primary) in [
        (
            r.can_approve,
            swiftly_l10n::tr("Freigeben"),
            "approve",
            true,
        ),
        (r.can_retry, swiftly_l10n::tr("Nochmal"), "retry", true),
        (
            r.can_decline,
            swiftly_l10n::tr("Ablehnen"),
            "decline",
            false,
        ),
        (
            r.can_withdraw,
            swiftly_l10n::tr("Zurückziehen"),
            "withdraw",
            false,
        ),
    ] {
        if on {
            verbs.push(detail_button(k, label, &format!("{key}:{id}"), primary));
        }
    }
    if !verbs.is_empty() {
        kids.push(Node::vstack(Align::Start, Some(8.0), verbs));
    }
    Node::vstack(Align::Start, Some(16.0), kids)
}

/// The reply field under the thread: one to four lines on the control surface and the round send button beside its last line,
/// very quiet while there is nothing to send.
fn reply_row(k: &Kit, b: &AdminBody) -> Node {
    let look = swiftly_ui::field::FieldLook {
        style: swiftly_text::TextStyle::from(weight(k.lk.body, 15.0, 400)).onest(),
        text: color(color::TEXT_PRIMARY),
        placeholder: color(color::TEXT_TERTIARY),
        caret: color(crate::look_glow::accent()),
        selection: color(crate::look_glow::accent()).with_alpha(0.30),
        caret_height: Some(18.0),
    };
    let w = detail_width(k) - 44.0 - 8.0;
    let (area, h) = swiftly_ui::field::field_area(k.cx, &b.reply, &look, w - 24.0, (1, 4));
    let field = area
        .padding(ins(12.0, 12.0, 12.0, 12.0))
        .frame(Some(w), Some(h + 24.0), Alignment::TOP_LEADING)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 22.0),
            Alignment::CENTER,
        )
        .overlay(
            crate::forms::focus_line(22.0, b.reply.focused),
            Alignment::CENTER,
        )
        .key("reply-field")
        .on_tap(Action::from("reply-field"))
        .text_box()
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "reply-field",
            swiftly_ui::a11y::Role::TextField,
            swiftly_l10n::tr("Antwort schreiben …"),
        ));
    let ready = !b.reply.display.text.trim().is_empty();
    let tint = if ready {
        crate::look_glow::accent()
    } else {
        color::TEXT_TERTIARY
    };
    let send = k
        .icons
        .node("arrow-circle-up.fill", 30.0, false, color(tint))
        .frame(Some(44.0), Some(44.0), Alignment::CENTER)
        .key("reply-send")
        .on_tap(Action::from("reply-send"))
        .press_style(PressStyle::Button)
        .hover_grow()
        .a11y_label(
            swiftly_ui::a11y::Role::Button,
            swiftly_l10n::tr("Senden").to_owned(),
        );
    Node::hstack(Align::End, Some(8.0), vec![field, send])
}

/// `IssueDetailView`: what is wrong and where (14 medium), the state with who reported it (12, in the warning colour while it is
/// open), the thread, the reply field and the verb over the column. The page's header names the title.
fn issue_thread(k: &Kit, d: &swiftly_vm::SeerrIssueDetail, b: &AdminBody) -> Node {
    let w = detail_width(k);
    let joined = |parts: &[Option<&str>]| {
        parts
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    };
    let place = joined(&[
        Some(d.row.kind_word.as_str()),
        d.row.place.as_deref(),
        d.row.time_text.as_deref(),
    ]);
    let state = joined(&[Some(d.row.status_word.as_str()), d.row.reporter.as_deref()]);
    let tone = if d.row.is_open {
        crate::look_glow::warning()
    } else {
        color::TEXT_TERTIARY
    };
    let mut kids = vec![Node::vstack(
        Align::Start,
        Some(4.0),
        vec![
            detail_text(k, &place, (14.0, 500), color::TEXT_SECONDARY, None, w),
            detail_text(k, &state, (12.0, 400), tone, None, w),
        ],
    )];
    let bubbles: Vec<Node> = d
        .messages
        .iter()
        .map(|m| {
            let inner = w - 24.0;
            let who = joined(&[Some(m.author.as_str()), m.when_text.as_deref()]);
            let tint = if m.by_admin {
                crate::look_glow::accent()
            } else {
                color::TEXT_SECONDARY
            };
            Node::vstack(
                Align::Start,
                Some(4.0),
                vec![
                    detail_text(k, &who, (13.0, 600), tint, None, inner),
                    detail_text(k, &m.text, (15.0, 400), color::TEXT_PRIMARY, None, inner),
                ],
            )
            .padding(ins(8.0, 12.0, 8.0, 12.0))
            .background(
                Node::rect(color(color::SURFACE_GROUP), swiftly_ui::corner::CONTROL),
                Alignment::CENTER,
            )
            .key(format!("msg:{}", m.id).as_str())
        })
        .collect();
    kids.push(Node::vstack(Align::Start, Some(8.0), bubbles));
    if let Some(e) = &d.error {
        kids.push(detail_text(k, e, (13.0, 400), color::STATE_ERROR, None, w));
    }
    if d.can_reply {
        kids.push(reply_row(k, b));
    }
    let mut verbs = vec![];
    if d.can_resolve {
        verbs.push(detail_button(
            k,
            swiftly_l10n::tr("Erledigt"),
            "issue-resolve",
            true,
        ));
    }
    if d.can_reopen {
        verbs.push(detail_button(
            k,
            swiftly_l10n::tr("Wieder öffnen"),
            "issue-reopen",
            false,
        ));
    }
    if !verbs.is_empty() {
        kids.push(Node::vstack(Align::Start, Some(8.0), verbs));
    }
    Node::vstack(Align::Start, Some(16.0), kids)
}

/// The administrator page: the tabs, the queue or the problems, and the pane that lies over them.
pub(crate) fn admin_page(k: &Kit, b: &AdminBody, sx: &UiState) -> (Node, Option<Node>) {
    let title = b.title.as_str();
    let mut content: Vec<Node> = Vec::new();
    if b.tabs.is_empty() {
        // Nothing to manage is an answer: until Seerr has said what the account may do the ring stands here.
        let words = match b.access {
            swiftly_vm::HubState::Loading => Vec::new(),
            swiftly_vm::HubState::Offline => vec![list_status(
                k,
                "wifi-slash",
                swiftly_l10n::tr("Seerr antwortet gerade nicht"),
                "",
                Some((swiftly_l10n::tr("Erneut versuchen"), "retry")),
                true,
                360.0,
            )],
            swiftly_vm::HubState::Ready | swiftly_vm::HubState::Unavailable => vec![list_status(
                k,
                "tray",
                swiftly_l10n::tr("Nichts zu verwalten"),
                swiftly_l10n::tr("Hier erscheint, wor\u{00FC}ber du bei Seerr entscheidest."),
                None,
                false,
                420.0,
            )],
        };
        let page = hub_frame(
            k,
            title,
            &[],
            "hub",
            settled_or_ring(words, "admin.none", sx),
        );
        return (page, None);
    }
    let (tabs, prefix): (Vec<(String, bool)>, &str) = if !b.hub.is_empty() {
        (tab_items(&b.hub), "hub")
    } else if b.tabs.len() > 1 {
        (
            b.tabs
                .iter()
                .map(|t| (format!("{} {}", t.title, t.count), t.tab == b.tab))
                .collect(),
            "tab",
        )
    } else {
        (Vec::new(), "tab")
    };
    let pills = |i: &[(&str, i64, bool)]| -> Vec<(String, bool)> {
        i.iter()
            .map(|(t, c, on)| (format!("{t} {c}"), *on))
            .collect()
    };
    if b.tab == swiftly_vm::AdminTab::Requests {
        let i = &b.queue;
        let quiet = unsettled(i.load, i.rows.len());
        if !quiet {
            content.push(wide(
                pill_row(
                    k,
                    &pills(
                        &i.pills
                            .iter()
                            .map(|p| (p.title.as_str(), p.count, p.selected))
                            .collect::<Vec<_>>(),
                    ),
                    "pill",
                ),
                Alignment::LEADING,
            ));
        }
        match i.load {
            _ if quiet => {}
            ListLoad::Offline | ListLoad::Failed => content.push(list_status(
                k,
                "wifi-slash",
                swiftly_l10n::tr("Seerr antwortet gerade nicht"),
                i.error.as_deref().unwrap_or(""),
                Some((swiftly_l10n::tr("Erneut versuchen"), "retry")),
                true,
                360.0,
            )),
            _ if i.rows.is_empty() => content.push(list_status(
                k,
                "check-circle",
                swiftly_l10n::tr("Nichts zu entscheiden"),
                swiftly_l10n::tr("Neue Anfragen erscheinen hier."),
                None,
                false,
                320.0,
            )),
            _ => content.extend(
                i.rows
                    .iter()
                    .enumerate()
                    .map(|(n, r)| request_row(k, r, n, true, hub_width(k))),
            ),
        }
    } else {
        let i = &b.issues;
        let quiet = unsettled(i.load, i.rows.len());
        if !quiet {
            content.push(wide(
                pill_row(
                    k,
                    &pills(
                        &i.pills
                            .iter()
                            .map(|p| (p.title.as_str(), p.count, p.selected))
                            .collect::<Vec<_>>(),
                    ),
                    "ipill",
                ),
                Alignment::LEADING,
            ));
        }
        match i.load {
            _ if quiet => {}
            ListLoad::Offline | ListLoad::Failed => content.push(list_status(
                k,
                "wifi-slash",
                swiftly_l10n::tr("Seerr antwortet gerade nicht"),
                i.error.as_deref().unwrap_or(""),
                Some((swiftly_l10n::tr("Erneut versuchen"), "retry")),
                true,
                360.0,
            )),
            _ if i.rows.is_empty() => content.push(list_status(
                k,
                "check-circle",
                swiftly_l10n::tr("Keine Meldungen"),
                swiftly_l10n::tr("Was beim Schauen nicht stimmt, steht hier."),
                None,
                false,
                320.0,
            )),
            _ => content.extend(i.rows.iter().map(|r| issue_row(k, r))),
        }
    }
    let shown = if b.tab == swiftly_vm::AdminTab::Requests {
        "admin.requests"
    } else {
        "admin.issues"
    };
    let kids = hub_frame(k, title, &tabs, prefix, settled_or_ring(content, shown, sx));
    let sheet = match (&b.pane, b.thread) {
        (AdminPane::List, None) => None,
        (AdminPane::List, Some((id, read))) => {
            let strength = sx.page_over.unwrap_or(0);
            Some(match b.issue.as_ref().filter(|d| d.row.id == id) {
                Some(d) => detail_page(k, &d.row.title, Some(issue_thread(k, d, b)), strength),
                None => {
                    let shown = if read {
                        Some(detail_failed(
                            k,
                            swiftly_l10n::tr("Diese Meldung lässt sich gerade nicht lesen."),
                            THREAD_RETRY,
                        ))
                    } else {
                        detail_ring(sx)
                    };
                    detail_page(k, swiftly_l10n::tr("Meldung"), shown, strength)
                }
            })
        }
        (pane, _) => Some(request_pane(k, pane, &b.card, sx)),
    };
    (kids, sheet)
}

#[cfg(test)]
mod reply_tests {
    use super::*;

    #[test]
    fn requests_do_not_flash_filters_above_discover_during_refresh() {
        let answer = |version, load| swiftly_vm::SeerrDiscoverRails {
            version,
            load,
            rails: Vec::new(),
            error: None,
        };
        let mut last = None;
        assert!(request_rails(&mut last, answer(1, ListLoad::Idle), true).is_none());
        assert!(request_rails(&mut last, answer(2, ListLoad::Loading), true).is_none());
        let cached = answer(3, ListLoad::Content);
        assert_eq!(
            request_rails(&mut last, cached.clone(), true),
            Some(cached.clone())
        );
        assert_eq!(
            request_rails(&mut last, answer(4, ListLoad::Loading), true),
            Some(cached)
        );
        for load in [
            ListLoad::Empty,
            ListLoad::Offline,
            ListLoad::Failed,
            ListLoad::Idle,
        ] {
            let result = answer(5, load);
            assert_eq!(
                request_rails(&mut last, result.clone(), false),
                Some(result)
            );
        }
    }

    /// F-74: "Anfragen" glows at its top like every root page, also with the original look: in the colour of the first
    /// discover picture, else of Start's first one. The same list below the management hub has no glow.
    #[test]
    fn requests_glow_like_every_root_page() {
        let card = swiftly_vm::SeerrTileCard {
            announcement: String::new(),
            art: "movie".into(),
            tmdb: 7,
            title: "Nordlicht".into(),
            year: Some(2024),
            poster: Some("https://pictures.test/seerr.jpg".into()),
            badge: None,
            media_id: None,
            on_server: false,
        };
        let rails = swiftly_vm::SeerrDiscoverRails {
            version: 1,
            load: ListLoad::Content,
            rails: vec![swiftly_vm::SeerrRail {
                id: swiftly_vm::RailId::Trending,
                title: "Im Trend".into(),
                tiles: vec![card],
            }],
            error: None,
        };
        let ready = RequestRoot::Ready(Box::new((rails, Own::default())));
        let loaded = |img: &swiftly_vm::ImageRef| {
            (img.address == "https://pictures.test/seerr.jpg").then(|| vec![120.0])
        };
        let nothing = |_: &swiftly_vm::ImageRef| None;

        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = PageScreen::new(env, Cx::deterministic(), Kind::Requests, Scenario::Loading);
        // The original look: no colour of its own.
        crate::look_glow::set(crate::look_glow::Glow {
            dynamic: true,
            ..Default::default()
        });
        let mut glow = |root: Option<RequestRoot>| {
            s.host.set_data(Data {
                body: Body::Requests(
                    Box::new(SeerrRequestsInfo {
                        version: 1,
                        load: ListLoad::Empty,
                        pills: vec![],
                        rows: vec![],
                        quota_summary: None,
                        error: None,
                    }),
                    String::new(),
                    vec![],
                    Box::new((AdminPane::List, CardState::default())),
                    root,
                ),
                strip: None,
                address: String::new(),
                embedded: false,
            });
            s.host.sync();
            s.host.sx.glow.0
        };
        crate::look_glow::set_start_tones(&[240.0]);
        let start = crate::look_glow::content_glow(&[240.0]).unwrap();
        assert_eq!(glow(Some(RequestRoot::Waiting)), start, "Start's colour");
        assert_eq!(glow(Some(ready.clone())), start, "while the picture loads");
        assert!(!glow(None).visible(), "the hub's list has none");

        assert_eq!(root_glow_tones(&ready, &loaded), Some(vec![120.0]));
        assert_eq!(root_glow_tones(&ready, &nothing), Some(vec![240.0]));
        crate::look_glow::set(crate::look_glow::Glow::default());
    }

    #[test]
    fn a_card_that_could_not_be_read_is_failed_not_loading() {
        assert!(matches!(CardState::from(None), CardState::Failed));
        assert!(matches!(CardState::default(), CardState::Loading));
    }

    fn open_thread(ui: &AdminUi) {
        let mut st = held(&ui.st);
        st.reply_for = Some(7);
        st.reply.set_focused(true, 0.0);
    }

    #[test]
    fn typed_text_lands_in_the_reply_and_return_begins_a_new_line() {
        let ui = AdminUi::default();
        assert_eq!(
            ui.feed(&swiftly_text::TextInputEvent::Text("x".into())),
            None
        );
        open_thread(&ui);
        assert!(ui.wants_text());
        assert_eq!(
            ui.feed(&swiftly_text::TextInputEvent::Text("Hallo".into())),
            Some(false)
        );
        assert_eq!(ui.reply_text(), "Hallo");
        let enter = swiftly_text::TextInputEvent::Key(
            swiftly_text::EditKey::Enter,
            swiftly_text::Mods::NONE,
        );
        assert_eq!(ui.feed(&enter), Some(false));
        assert_eq!(ui.reply_text(), "Hallo\n");
    }

    #[test]
    fn an_opened_report_is_a_page_over_the_list_from_the_first_frame() {
        let ui = AdminUi::default();
        assert!(!ui.page_over() && ui.front().is_none());
        held(&ui.st).thread = Some((7, false));
        assert!(ui.page_over());
        assert_eq!(ui.front().as_deref(), Some("issue:7"));
        // The question over a request leaves the request's page in place; asked in the list it is only a box.
        let ask = |from_card| AdminPane::Decline {
            id: 3,
            title: String::new(),
            from_card,
        };
        held(&ui.st).thread = None;
        held(&ui.st).pane = ask(true);
        assert!(ui.page_over());
        held(&ui.st).pane = ask(false);
        assert!(!ui.page_over());
    }

    #[test]
    fn nothing_is_typed_while_a_reply_is_on_its_way() {
        let ui = AdminUi::default();
        open_thread(&ui);
        held(&ui.st).reply_state = ReplyState::Sending;
        assert_eq!(
            ui.feed(&swiftly_text::TextInputEvent::Text("x".into())),
            Some(false)
        );
        assert_eq!(ui.reply_text(), "");
    }

    /// The answer to a reply comes after another problem was opened: it cleared what was being written there.
    #[test]
    fn a_late_answer_leaves_the_text_of_another_problem_alone() {
        let ui = AdminUi::default();
        let write = |text: &str| {
            held(&ui.st).reply.set_focused(true, 0.0);
            assert_eq!(
                ui.feed(&swiftly_text::TextInputEvent::Text(text.into())),
                Some(false)
            );
        };
        held(&ui.st).reply_to(Some(7));
        write("Danke");
        let turn = held(&ui.st).reply_turn;
        held(&ui.st).reply_state = ReplyState::Sending;
        held(&ui.st).reply_to(None);
        held(&ui.st).reply_to(Some(8));
        write("Neu");
        held(&ui.st).replied(turn, true);
        assert_eq!(ui.reply_text(), "Neu");
        // Its own answer clears it, a failed one keeps it.
        let turn = held(&ui.st).reply_turn;
        held(&ui.st).replied(turn, false);
        assert_eq!(ui.reply_text(), "Neu");
        held(&ui.st).replied(turn, true);
        assert_eq!(ui.reply_text(), "");
    }

    #[test]
    fn blur_takes_the_keyboard() {
        let ui = AdminUi::default();
        open_thread(&ui);
        ui.blur();
        assert!(!ui.wants_text());
    }
}

#[cfg(test)]
mod title_page_tests {
    use super::*;

    fn badge() -> SeerrBadge {
        SeerrBadge {
            kind: BadgeKind::Waits,
            word: "wartet".into(),
            line: "Wartet auf Freigabe".into(),
            progress: None,
            symbol: "clock".into(),
        }
    }

    fn season(number: i64, episodes: i64, selectable: bool) -> SeerrSeasonRowInfo {
        SeerrSeasonRowInfo {
            number,
            title: format!("Staffel {number}"),
            episodes: None,
            badge: badge(),
            on_server: false,
            missing: true,
            selectable,
            selected: false,
            waiting_request: None,
            episode_list: (1..=episodes)
                .map(|n| swiftly_vm::SeerrEpisodeInfo {
                    number: n,
                    title: format!("Teil {n}"),
                    meta: "45 Min.".into(),
                    overview: None,
                    still: None,
                })
                .collect(),
        }
    }

    fn series(kind: PrimaryKind) -> TitlePart {
        let quiet = || SeerrPrimary {
            kind,
            text: "Anfragen".into(),
            enabled: kind == PrimaryKind::Request,
        };
        TitlePart {
            info: SeerrTitleInfo {
                version: 1,
                load: TitleLoad::Content,
                art: "tv".into(),
                tmdb: 7,
                media_id: None,
                title: "Leuchtfeuer".into(),
                secondary_line: "2008".into(),
                overview: None,
                rating: None,
                poster: None,
                backdrop: None,
                badge: Some(badge()),
                on_server: false,
                primary: quiet(),
                seasons: vec![season(1, 2, true), season(2, 3, false)],
                cast: Vec::new(),
                similar: Vec::new(),
                sheet: SeerrSheetInfo {
                    phase: SheetPhase::Closed,
                    title: String::new(),
                    rows: Vec::new(),
                    quota_line: None,
                    quota_loading: false,
                    quota_warning: false,
                    primary: quiet(),
                    four_k: None,
                    quality: None,
                    folder: None,
                    error: None,
                },
                error: None,
            },
            hit: SeerrHit {
                id: 7,
                art: "tv".into(),
                title: "Leuchtfeuer".into(),
                year: None,
                poster_path: None,
                backdrop_path: None,
                state: SeerrState::Opened,
            },
            quota: Some("Noch 1 von 3 Staffeln frei".into()),
            season: None,
        }
    }

    /// The frames of `keys` on the page of `part` in a window of 1280 x 1400.
    fn frames(part: TitlePart, sx: UiState, keys: &[&str]) -> Vec<Option<[f32; 4]>> {
        let env = Env::new(Size::new(1280.0, 1400.0), 1.0, swiftly_ui::Idiom::Desktop);
        let cx = Cx::deterministic();
        let art = Art::new(&cx);
        let icons = Icons::new(&cx, 1.0);
        let mut u = swiftly_ui::Ui::new(
            move |_: &(), env: &Env, cx: &Cx| {
                let k = Kit {
                    cx,
                    env,
                    lk: look(env),
                    art: &art,
                    icons: &icons,
                    hold_mood: false,
                };
                let place = SheetPlace {
                    at: None,
                    pick: None,
                };
                let (page, sheet) = title_page(&k, &part, "seerr", &sx, place);
                crate::desk::over(
                    fill_frame(page, Alignment::TOP_LEADING),
                    sheet,
                    Alignment::TOP_LEADING,
                )
            },
            (),
            env,
            cx.clone(),
        );
        let _ = u.frame(0.0);
        keys.iter().map(|k| u.frame_of(*k)).collect()
    }

    #[test]
    fn a_series_shows_the_library_pages_tabs_over_the_episodes_of_its_first_season() {
        let got = frames(
            series(PrimaryKind::Request),
            UiState::default(),
            &[
                "primary",
                "tab:0",
                "tab:1",
                "tab:2",
                "tab:3",
                "episode:1:1",
                "episode:1:2",
                "episode:2:1",
            ],
        );
        let primary = got[0].expect("the button");
        assert_eq!((primary[2], primary[3]), (350.0, 52.0));
        let (first, second) = (got[1].expect("the season"), got[2].expect("the cast"));
        assert!(second[0] > first[0] + first[2] && got[3].is_some());
        assert!(got[4].is_none(), "Extras only holds its place");
        let (one, two) = (got[5].expect("episode 1"), got[6].expect("episode 2"));
        assert_eq!(
            (one[0], one[2]),
            (0.0, crate::series_screen::CAT_EPISODE_COLUMN)
        );
        assert!(one[1] > first[1] && two[1] > one[1]);
        assert!(got[7].is_none(), "only one season shows");
    }

    #[test]
    fn the_season_list_hangs_under_the_click_and_offers_only_what_can_be_asked_for() {
        let mut sx = UiState::default();
        sx.season_pick = Some((300.0, 500.0));
        let got = frames(series(PrimaryKind::Request), sx, &["season:1", "season:2"]);
        let row = got[0].expect("the season that can be asked for");
        assert_eq!((row[0], row[2]), (300.0, crate::load_panel::CLICK_W));
        assert!(row[1] > 518.0);
        assert!(got[1].is_none(), "a season that is on its way is no button");
    }

    #[test]
    fn a_status_is_the_same_button_locked_and_a_title_not_read_yet_keeps_its_name() {
        let got = frames(
            series(PrimaryKind::Requested),
            UiState::default(),
            &["primary"],
        );
        assert_eq!(got[0].expect("the button")[3], 52.0);
        let mut part = series(PrimaryKind::Hidden);
        part.info.title = String::new();
        part.info.secondary_line = String::new();
        assert_eq!(part.title(), "Leuchtfeuer");
        assert_eq!(part.secondary(), swiftly_l10n::tr("Serie"));
    }
}

#[cfg(test)]
mod issue_page_tests {
    use super::*;

    /// The reports with the page of number 7 open over them.
    fn body(issue: Option<swiftly_vm::SeerrIssueDetail>) -> AdminBody {
        AdminBody {
            title: "Verwaltung".into(),
            tabs: vec![swiftly_vm::SeerrTabInfo {
                tab: swiftly_vm::AdminTab::Issues,
                title: "Meldungen".into(),
                count: 1,
            }],
            tab: swiftly_vm::AdminTab::Issues,
            access: swiftly_vm::HubState::Ready,
            hub: Vec::new(),
            queue: SeerrRequestsInfo {
                version: 0,
                load: ListLoad::Idle,
                pills: Vec::new(),
                rows: Vec::new(),
                quota_summary: None,
                error: None,
            },
            issues: swiftly_vm::SeerrIssuesInfo {
                version: 0,
                load: ListLoad::Idle,
                pills: Vec::new(),
                rows: Vec::new(),
                error: None,
            },
            pane: AdminPane::List,
            card: CardState::default(),
            issue,
            thread: Some((7, true)),
            reply: held(&AdminUi::default().st).reply.view("", false, 0.0),
            reply_state: ReplyState::Writing,
        }
    }

    fn arcs(n: &Node) -> usize {
        let own = n
            .paint
            .iter()
            .filter(|p| matches!(p, Paint::Arc { .. }))
            .count();
        own + n.children.iter().map(arcs).sum::<usize>()
    }

    fn has_key(n: &Node, key: &str) -> bool {
        n.key == Some(key.into()) || n.children.iter().any(|c| has_key(c, key))
    }

    /// F-345: an opened report or request that is still being read shows the ring, one that could not be read says so with
    /// "Erneut versuchen".
    #[test]
    fn an_opened_page_shows_the_ring_and_then_what_went_wrong() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let cx = Cx::deterministic();
        let (art, icons) = (Art::new(&cx), Icons::new(&cx, 1.0));
        let k = Kit {
            cx: &cx,
            env: &env,
            lk: look(&env),
            art: &art,
            icons: &icons,
            hold_mood: false,
        };
        let quiet = UiState::default();
        let mut late = UiState::default();
        late.ring = Some(0.0);
        let page = |b: &AdminBody, sx: &UiState| admin_page(&k, b, sx).1.expect("the page");

        let mut b = body(None);
        b.thread = Some((7, false));
        assert!(list_waits(&Body::Admin(Box::new(b.clone()))));
        assert_eq!(arcs(&page(&b, &quiet)), 0, "not in the first moment");
        assert!(arcs(&page(&b, &late)) > 0, "the ring");
        assert!(!has_key(&page(&b, &late), THREAD_RETRY));
        b.thread = Some((7, true));
        assert!(!list_waits(&Body::Admin(Box::new(b.clone()))));
        assert!(has_key(&page(&b, &quiet), THREAD_RETRY));
        assert_eq!(arcs(&page(&b, &quiet)), 0);

        b.thread = None;
        b.pane = AdminPane::Request(3);
        assert!(list_waits(&Body::Admin(Box::new(b.clone()))));
        assert!(arcs(&page(&b, &late)) > 0, "the ring");
        b.card = CardState::Failed;
        assert!(!list_waits(&Body::Admin(Box::new(b.clone()))));
        assert!(has_key(&page(&b, &quiet), CARD_RETRY));
    }

    /// In the settings window an opened report fills the page only: back and X stand where the window has them.
    #[test]
    fn an_opened_report_stands_in_the_settings_window() {
        let window = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut env = window;
        let page = swiftly_ui::window_rows::page_rect(window.size);
        env.size = Size::new(page.w, page.h);
        let cx = Cx::deterministic();
        let (art, icons) = (Art::new(&cx), Icons::new(&cx, 1.0));
        let b = body(None);
        let mut u = swiftly_ui::Ui::new(
            move |_: &(), env: &Env, cx: &Cx| {
                let _place = crate::forms::building_place();
                let k = Kit {
                    cx,
                    env,
                    lk: look(env),
                    art: &art,
                    icons: &icons,
                    hold_mood: false,
                };
                admin_page(&k, &b, &UiState::default()).1.expect("the page")
            },
            (),
            env,
            cx.clone(),
        );
        let _ = u.frame(0.0);
        let [x, y, _, _] = u.frame_of("back").expect("the way back");
        assert!((0.0..crate::forms::PLACE_MARGIN).contains(&x), "{x}");
        assert!((0.0..crate::forms::COLUMN_BODY_TOP).contains(&y), "{y}");
        // Where the window has its own.
        let round = swiftly_ui::window_rows::metric::ROUND.0;
        let [x, y, w, h] = u.frame_of("place:close").expect("the X");
        let end = env.size.w - swiftly_ui::window_rows::metric::HEADER_TRAIL;
        assert!((x + w - end).abs() < 8.0 && w >= round, "{x} {w}");
        assert!(
            (y + h / 2.0 - crate::forms::COLUMN_BODY_TOP / 2.0).abs() < 0.6,
            "{y}"
        );
    }

    /// The page's header names the title; the thread under it does not say it again.
    #[test]
    fn an_opened_report_says_its_title_once() {
        let title = "Hafenlichter";
        let issue = swiftly_vm::SeerrIssueDetail {
            version: 1,
            row: swiftly_vm::SeerrIssueRow {
                id: 7,
                art: "tv".into(),
                tmdb: 1,
                title: title.into(),
                poster: None,
                kind_word: "Ton".into(),
                place: Some("Staffel 2 \u{b7} Folge 3".into()),
                time_text: None,
                is_open: true,
                status_word: "Offen".into(),
                reporter: Some("Lena".into()),
                message: "Kein Ton".into(),
                messages: 1,
            },
            messages: vec![swiftly_vm::SeerrIssueMessage {
                id: 1,
                author: "Lena".into(),
                text: "Kein Ton".into(),
                when_text: None,
                by_admin: false,
                mine: true,
            }],
            play_from: None,
            can_reply: false,
            can_resolve: false,
            can_reopen: false,
            work: RowWork::Idle,
            error: None,
        };
        let body = body(Some(issue));
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let cx = Cx::deterministic();
        let (art, icons) = (Art::new(&cx), Icons::new(&cx, 1.0));
        let k = Kit {
            cx: &cx,
            env: &env,
            lk: look(&env),
            art: &art,
            icons: &icons,
            hold_mood: false,
        };
        fn says(n: &Node, want: &str) -> usize {
            let own = n
                .paint
                .iter()
                .filter(|p| matches!(p, Paint::Text { text, .. } if text == want))
                .count();
            own + n.children.iter().map(|c| says(c, want)).sum::<usize>()
        }
        // What scrolls: the big title and the thread. The bar over it has the small title of a scrolled page.
        fn scrolled(n: &Node) -> Option<&Node> {
            if n.key == Some("detail-scroll".into()) {
                return Some(n);
            }
            n.children.iter().find_map(scrolled)
        }
        let (_, sheet) = admin_page(&k, &body, &UiState::default());
        let sheet = sheet.expect("the report's page");
        let page = scrolled(&sheet).expect("its scroll view");
        assert_eq!(says(page, "Ton \u{b7} Staffel 2 \u{b7} Folge 3"), 1);
        assert_eq!(says(page, title), 1);

        // F-254: until Seerr has said what the account may do, the page waits with the ring; "Nichts zu verwalten" is an
        // answer, and a Seerr that does not answer gets its own words.
        let words = |access: swiftly_vm::HubState| {
            let mut early = body.clone();
            (early.tabs, early.thread, early.access) = (Vec::new(), None, access);
            let page = admin_page(&k, &early, &UiState::default()).0;
            let said = [
                swiftly_l10n::tr("Nichts zu verwalten"),
                swiftly_l10n::tr("Seerr antwortet gerade nicht"),
            ]
            .map(|w| says(&page, w));
            (said, list_waits(&Body::Admin(Box::new(early))))
        };
        assert_eq!(words(swiftly_vm::HubState::Loading), ([0, 0], true));
        assert_eq!(words(swiftly_vm::HubState::Ready), ([1, 0], false));
        assert_eq!(words(swiftly_vm::HubState::Offline), ([0, 1], false));
    }
}

#[cfg(test)]
mod request_row_tests {
    use super::*;

    fn row(admin: bool, work: RowWork, progress: Option<f32>) -> SeerrRequestRow {
        SeerrRequestRow {
            id: 3,
            art: "movie".into(),
            tmdb: 7,
            media_id: None,
            title: "Nordwestpassage".into(),
            year: None,
            poster: None,
            badge: SeerrBadge {
                kind: BadgeKind::Waits,
                word: "wartet".into(),
                line: "Wartet auf Freigabe".into(),
                progress,
                symbol: "clock".into(),
            },
            requested_by: Some("Lena".into()),
            detail: None,
            can_withdraw: !admin,
            can_approve: admin,
            can_decline: admin,
            can_retry: false,
            work,
            work_text: (work != RowWork::Idle).then(|| "Das hat nicht geklappt.".into()),
        }
    }

    /// The frames of `keys` in one row of a list 644 wide.
    fn frames(r: SeerrRequestRow, admin: bool, keys: &[&str]) -> Vec<Option<[f32; 4]>> {
        let env = Env::new(Size::new(644.0, 400.0), 1.0, swiftly_ui::Idiom::Desktop);
        let cx = Cx::deterministic();
        let art = Art::new(&cx);
        let icons = Icons::new(&cx, 1.0);
        let mut u = swiftly_ui::Ui::new(
            move |_: &(), env: &Env, cx: &Cx| {
                let k = Kit {
                    cx,
                    env,
                    lk: look(env),
                    art: &art,
                    icons: &icons,
                    hold_mood: false,
                };
                fill_frame(
                    request_row(&k, &r, 0, admin, 644.0).key("entry"),
                    Alignment::TOP_LEADING,
                )
            },
            (),
            env,
            cx.clone(),
        );
        let _ = u.frame(0.0);
        keys.iter().map(|k| u.frame_of(*k)).collect()
    }

    #[test]
    fn a_list_is_empty_until_its_first_answer() {
        assert!(unsettled(ListLoad::Idle, 0) && unsettled(ListLoad::Loading, 0));
        assert!(
            !unsettled(ListLoad::Loading, 2),
            "a second reading keeps the rows"
        );
        assert!(!unsettled(ListLoad::Empty, 0) && !unsettled(ListLoad::Offline, 0));
        assert!(settled(Vec::new(), "x").is_empty());
    }

    /// A management list that takes its time shows the turning ring in its place, one that is there at once does not.
    #[test]
    fn a_waiting_list_shows_the_ring_after_a_moment_and_never_beside_rows() {
        let mut since = None;
        assert_eq!(ring_turn(&mut since, true, 5000.0), None);
        assert_eq!(ring_turn(&mut since, true, 5250.0), None);
        let first = ring_turn(&mut since, true, 5300.0).expect("the ring");
        let later = ring_turn(&mut since, true, 5400.0).expect("the ring");
        assert!(first != later, "it turns");
        assert_eq!(ring_turn(&mut since, false, 5500.0), None);
        assert_eq!(ring_turn(&mut since, true, 5600.0), None, "a new wait");

        fn arcs(n: &Node) -> usize {
            let own = n
                .paint
                .iter()
                .filter(|p| matches!(p, Paint::Arc { .. }))
                .count();
            own + n.children.iter().map(arcs).sum::<usize>()
        }
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let cx = Cx::deterministic();
        let (art, icons) = (Art::new(&cx), Icons::new(&cx, 1.0));
        let k = Kit {
            cx: &cx,
            env: &env,
            lk: look(&env),
            art: &art,
            icons: &icons,
            hold_mood: false,
        };
        let mut sx = UiState::default();
        let mut own = SeerrRequestsInfo {
            version: 0,
            load: ListLoad::Loading,
            pills: Vec::new(),
            rows: Vec::new(),
            quota_summary: None,
            error: None,
        };
        let over = (AdminPane::List, CardState::default());
        let page = |i: &SeerrRequestsInfo, sx: &UiState| {
            arcs(&requests_page(&k, i, "Verwaltung", &[], &over, None, sx).0)
        };
        assert_eq!(page(&own, &sx), 0);
        sx.ring = Some(0.0);
        assert!(page(&own, &sx) > 0);
        own.rows.push(row(false, RowWork::Idle, None));
        own.load = ListLoad::Content;
        assert_eq!(page(&own, &sx), 0, "the rows took its place");
    }

    #[test]
    fn the_queues_verbs_stand_at_the_posters_foot_and_a_failure_under_the_row() {
        let got = frames(
            row(true, RowWork::Idle, None),
            true,
            &["row:0", "approve:3", "decline:3", "entry"],
        );
        let (line, yes, no) = (
            got[0].expect("the row"),
            got[1].expect("approve"),
            got[2].expect("decline"),
        );
        assert_eq!(yes[0], POSTER_LINE_INDENT);
        assert!(no[0] > yes[0] + yes[2]);
        assert!(
            (yes[1] + yes[3] - (line[1] + line[3])).abs() < 0.6,
            "at the row's foot"
        );
        assert!(
            (got[3].expect("the entry")[3] - (line[3] + 16.0)).abs() < 0.6,
            "no band under the row"
        );
        let failed = frames(row(true, RowWork::Failed, None), true, &["row:0", "entry"]);
        assert!(failed[1].expect("the entry")[3] > failed[0].expect("the row")[3] + 16.0 + 8.0);
        // A running download reaches from the words to the list's end.
        assert_eq!(place_column_width(1280.0), 652.0);
        assert_eq!(place_column_width(600.0), 600.0 - 48.0);
        // An own request keeps its verb under the row.
        let own = frames(
            row(false, RowWork::Idle, None),
            false,
            &["row:0", "withdraw:3"],
        );
        let (line, back) = (own[0].expect("the row"), own[1].expect("withdraw"));
        assert!((back[1] - (line[1] + line[3] + 4.0)).abs() < 0.6);
    }
}
