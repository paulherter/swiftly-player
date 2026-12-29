//! The looks panel over the real Start page (`LooksPanel`, `Sources/Shared/LookGiftSheet.swift:601-800`) and the preview
//! bar (`LookPreviewBar`): one row of looks, the glow, the season switch, "App-Icon zum Look" and the accent, then
//! "Verwenden". A look this person may wear is stored at once; any other one (a supporter look) is only tried on: the page
//! under the panel takes its glow, nothing is stored, and the preview bar takes the panel's place.
//!
//! What may be worn, what the preview does and what is stored is the core's `LookStore`; this file only draws it and maps
//! taps to its calls. The supporter state is read from the key keeper's `SupportStore`.

use std::sync::Arc;

use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment};
use swiftly_render::{Color, DrawList, LinearGradient};
use swiftly_settings::JsonFileStore;
use swiftly_support::look::{Look, LookAccent, LookColor, LookGlow, LookSelection};
use swiftly_support::look_store::LookStore;
use swiftly_support::season::LookSeason;
use swiftly_support::support::SupportStore;
use swiftly_support::time::Calendar;
use swiftly_ui::components::color;
use swiftly_ui::{Action, Cx, Env, Node, Paint, Ui};

use crate::detail_screen::{look as style_of, txt, weight, wide};
use crate::home::{fill_frame, ins};
use crate::support_card::Shared;

/// What a tap on the panel or the bar meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookTap {
    /// "Verwenden", the X or Esc: the panel closes.
    Close,
    /// "Unterstützer-Schlüssel" / "Freischalten": the key page opens.
    Support,
    /// Something inside the panel changed (the page under it recolours).
    Changed,
}

/// `SwiftlyPartsTheme.segmentInset`: the track's padding around the cells (phone and pad).
const SEGMENT_INSET: f32 = 3.0;
/// A cell of `SwiftlySegmented` on touch and Catalyst: `max(requested, minTarget 44 - 2 x inset)`.
const SEGMENT_CELL_H: f32 = 38.0;

/// The glow strengths in the order of the control.
const GLOWS: [(LookGlow, &str); 3] = [
    (LookGlow::None, "Aus"),
    (LookGlow::Off, "Dynamisch"),
    (LookGlow::Soft, "Farbe"),
];

/// Everything the view draws.
#[derive(Clone, PartialEq)]
struct Parts {
    open: bool,
    selection: LookSelection,
    wearable: bool,
    supporter: bool,
    previewing: bool,
    /// Every look of the row and whether it is locked for this person.
    looks: Vec<(Look, bool)>,
    effects: bool,
    /// The last day of the season window the shown look is in, as "2 Nov".
    season_end: Option<String>,
}

/// The panel and the bar over the page.
pub struct LooksPanel {
    store: LookStore<Shared>,
    settings: Arc<JsonFileStore>,
    ui: Ui<Parts>,
    open: bool,
    preview_expanded: bool,
}

fn rgb(c: LookColor, a: f32) -> Color {
    Color::new(c.red() as f32, c.green() as f32, c.blue() as f32, a)
}

/// The look's icon as a tile: its page colour with the play mark in its gradient.
pub(crate) fn tile(look: &Look, size: f32) -> Node {
    let mark = look.logo_gradient;
    let (first, last) = (
        mark.first().copied().unwrap_or(look.accent.main),
        mark.last().copied().unwrap_or(look.accent.main),
    );
    let inner = Node::spacer()
        .frame(Some(size * 0.46), Some(size * 0.46), Alignment::CENTER)
        .paint(Paint::Linear {
            gradient: LinearGradient::horizontal(rgb(first, 1.0), rgb(last, 1.0)),
            radius: size * 0.23,
        });
    inner
        .frame(Some(size), Some(size), Alignment::CENTER)
        .background(
            Node::rect(rgb(look.background, 1.0), size * 0.24),
            Alignment::CENTER,
        )
        .background(
            Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), size * 0.24).paint(Paint::Stroke {
                color: color(color::SURFACE_FOCUS),
                width: 1.0,
                radius: size * 0.24,
            }),
            Alignment::CENTER,
        )
}

/// "2. Nov." for the last day of a season: the core's one day-and-month reader (catalogue month names), in the UI language.
pub(crate) fn season_end(season: &LookSeason, now: f64, calendar: Calendar) -> String {
    let _ = (now, calendar);
    let month = season.to.month.clamp(1, 12);
    let t = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
    swiftly_vm::short_date(&t, &format!("2026-{month:02}-{:02}", season.to.day))
}

/// "Gilt bis 15. Jan.": the short date brings its own full stop in some languages and the sentence ends with one, so the
/// date gives its own away.
pub(crate) fn season_note(t: &swiftly_l10n::Translator, last_day: &str) -> String {
    let day = last_day.strip_suffix('.').unwrap_or(last_day);
    t.t_args("Gilt bis %@.", &[swiftly_l10n::Arg::Str(day.to_owned())])
}

/// The name of the switch for a season look's moving extras (`LookEffects.switchTitle`).
pub(crate) fn effects_title(look: &Look) -> &'static str {
    match look.id {
        "winter" => swiftly_l10n::tr("Schneefall"),
        _ => swiftly_l10n::tr("Fledermäuse und Spinnennetz"),
    }
}

/// The clock of the season windows. `SWIFTLY_LOOK_DATE` (unix seconds) stands in for it in the proof runs, like the
/// Mac's `-lookDate`.
pub(crate) fn now_seconds() -> f64 {
    #[cfg(test)]
    if let Some(t) = TEST_NOW.with(std::cell::Cell::get) {
        return t;
    }
    if let Some(t) = std::env::var("SWIFTLY_LOOK_DATE")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        return t;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

#[cfg(test)]
thread_local! {
    /// The date of the season windows in a test of this thread; `None`: the clock.
    pub(crate) static TEST_NOW: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

fn tappable(n: Node, key: &str) -> Node {
    n.key(key).on_tap(Action::from(key))
}

fn view(p: &Parts, env: &Env, cx: &Cx, icons: &swiftly_ui::icons::Icons) -> Node {
    if !p.open {
        return fill_frame(Node::spacer(), Alignment::BOTTOM);
    }
    let lk = style_of(env);
    let t = |s: &str, size: f32, w: u16, c: swiftly_design::types::Colour| {
        txt(cx, s, weight(lk.body, size, w), c, Some(1))
    };
    let look = p.selection.look();
    let palette = p.selection.palette();
    let button = |title: &str, key: &str, w: f32| {
        tappable(
            t(title, 16.0, 600, color::SURFACE_BASE)
                .frame(Some(w), Some(44.0), Alignment::CENTER)
                .background(
                    Node::rect(color(color::TEXT_PRIMARY), 22.0),
                    Alignment::CENTER,
                )
                .hover_surface(Color::new(0.0, 0.0, 0.0, 0.12), 22.0),
            key,
        )
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            title,
        ))
    };
    // The preview bar: icon, name, "Vorschau", chevrons and "Freischalten".
    if p.previewing {
        let chevron = |name: &str, key: &str, label: &str| {
            tappable(
                icons
                    .node(name, 14.0, true, color(color::TEXT_SECONDARY))
                    .frame(Some(32.0), Some(44.0), Alignment::CENTER)
                    .a11y(swiftly_ui::a11y::A11yNode::new(
                        "",
                        swiftly_ui::a11y::Role::Button,
                        label,
                    )),
                key,
            )
            .hover_grow()
        };
        let row = Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                chevron("caret-left", "look-prev", swiftly_l10n::tr("Voriger Look")),
                tappable(
                    Node::hstack(
                        Align::Center,
                        Some(8.0),
                        vec![
                            picture_tile(icons, &look, 40.0),
                            Node::vstack(
                                Align::Start,
                                Some(0.0),
                                vec![
                                    t(
                                        swiftly_l10n::tr(look.name_key),
                                        15.0,
                                        600,
                                        color::TEXT_PRIMARY,
                                    ),
                                    t(
                                        swiftly_l10n::tr("Vorschau"),
                                        12.0,
                                        400,
                                        color::TEXT_TERTIARY,
                                    ),
                                ],
                            )
                            .frame(
                                Some(150.0),
                                None,
                                Alignment::LEADING,
                            ),
                        ],
                    )
                    .hover_surface(
                        Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                        8.0,
                    )
                    .a11y(swiftly_ui::a11y::A11yNode::new(
                        "",
                        swiftly_ui::a11y::Role::Button,
                        swiftly_l10n::tr("Wähl deinen Look"),
                    )),
                    "look-reopen",
                ),
                chevron(
                    "caret-right",
                    "look-next",
                    swiftly_l10n::tr("Nächster Look"),
                ),
                button(swiftly_l10n::tr("Freischalten"), "look-support", 120.0),
            ],
        )
        .padding(ins(8.0, 10.0, 8.0, 12.0));
        let bar = row
            .background(
                Node::rect(color(color::SURFACE_RAISED), 32.0),
                Alignment::CENTER,
            )
            .background(
                Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 32.0).paint(Paint::Stroke {
                    color: color(color::SURFACE_FOCUS),
                    width: 1.0,
                    radius: 32.0,
                }),
                Alignment::CENTER,
            )
            .key("look-bar")
            .appear_from(0.97, 0.0)
            .exit_to(0.97, 0.0);
        return fill_frame(bar.padding(ins(0.0, 0.0, 28.0, 0.0)), Alignment::BOTTOM);
    }

    // The panel is the Catalyst `LooksPanel` in the Mac's menu box (`MenuAtPointer`, centred): 600 wide, `surfaceControl`, corner
    // 26, a white 8 % edge, 20 either side. Heading 22 bold, the strip of looks (tile 60 in a column of 68, 6 apart, scrolls
    // sideways), the group of settings on the raised surface (rows 52, corner 14), then the play button 52 high.
    let zoom = if env.idiom == swiftly_ui::Idiom::Desktop {
        1.0 / crate::desk::BASE_FACTOR
    } else {
        1.0
    };
    let z = |v: f32| v * zoom;
    let inset = z(20.0);
    let none = Color::new(0.0, 0.0, 0.0, 0.0);
    let heading = wide(
        txt(
            cx,
            swiftly_l10n::tr("Wähl deinen Look"),
            swiftly_design::TextStyle {
                size: z(22.0),
                weight: 700,
                // `LooksPanel`: `.giftFont(22, .bold).tracking(-0.44)` (reference is now Catalyst build 61: the title is 181.5 wide).
                tracking: z(-0.44),
                uppercase: false,
            },
            color::TEXT_PRIMARY,
            Some(1),
        ),
        Alignment::LEADING,
    )
    .padding(ins(z(24.0), 0.0, 0.0, z(50.0)));
    let note = if p.wearable {
        Node::fixed(0.0, 0.0)
    } else {
        Node::hstack(
            Align::Center,
            Some(z(6.0)),
            vec![
                icons.node("lock", z(12.0), true, color(color::TEXT_TERTIARY)),
                t(
                    swiftly_l10n::tr("Nur für Unterstützer"),
                    z(13.0),
                    400,
                    color::TEXT_TERTIARY,
                ),
            ],
        )
    }
    .frame(None, Some(z(17.0)), Alignment::LEADING)
    .padding(ins(z(4.0), 0.0, 0.0, 0.0));

    // One column per look: its tile (60), a ring when chosen (2 pt, 4 outside), a lock when not allowed, its name.
    let row: Vec<Node> = p
        .looks
        .iter()
        .map(|(item, locked)| {
            let chosen = *item == look;
            // A tile that is not allowed is mixed with the panel in P3 (`mix_in_p3`) instead of a 0.45 layer; a chosen one
            // (the ring lies under it) keeps the layer.
            let pre_mixed = *locked && !chosen;
            let mut face = picture_tile_with(icons, item, z(60.0), pre_mixed);
            if chosen {
                face = face.background(
                    Node::rect(none, z(17.5))
                        .paint(Paint::Stroke {
                            color: color(color::TEXT_PRIMARY),
                            width: z(2.0),
                            radius: z(17.5),
                        })
                        .padding(ins(z(-4.0), z(-4.0), z(-4.0), z(-4.0))),
                    Alignment::CENTER,
                );
            }
            if *locked && !pre_mixed {
                face = face.opacity(0.45, swiftly_ui::feel::leap());
            }
            if *locked {
                face = face.overlay(
                    icons
                        .node("lock.fill", z(10.0), true, color(color::TEXT_PRIMARY))
                        .frame(Some(z(20.0)), Some(z(20.0)), Alignment::CENTER)
                        .background(
                            Node::rect(color(color::SURFACE_RAISED), z(10.0)),
                            Alignment::CENTER,
                        )
                        .padding(ins(0.0, 0.0, z(-4.0), z(-4.0))),
                    Alignment::BOTTOM_TRAILING,
                );
            }
            // The name under a tile: 12 pt Onest in CoreText's 16 high line box (`forms::onest_line`).
            let name = crate::forms::text_ct(
                cx,
                swiftly_l10n::tr(item.name_key),
                weight(lk.body, z(12.0), if chosen { 600 } else { 400 }),
                if chosen {
                    color::TEXT_PRIMARY
                } else {
                    color::TEXT_SECONDARY
                },
                Some(1),
                swiftly_text::Align::Start,
            );
            let name = if *locked {
                name.opacity(0.6, swiftly_ui::feel::leap())
            } else {
                name
            };
            tappable(
                Node::vstack(Align::Center, Some(z(8.0)), vec![face, name]).frame(
                    Some(z(68.0)),
                    None,
                    Alignment::TOP,
                ),
                &format!("look:{}", item.id),
            )
            .a11y(swiftly_ui::a11y::A11yNode::new(
                "",
                swiftly_ui::a11y::Role::Button,
                swiftly_l10n::tr(item.name_key),
            ))
        })
        .collect();
    // 6 above for the ring and the lock, 2 below; the first look starts on the page margin and the strip runs to the card's edges.
    let strip = Node::scroll(
        swiftly_layout::Axis::Horizontal,
        None,
        Node::hstack(Align::Start, Some(z(6.0)), row).padding(ins(z(6.0), inset, z(2.0), inset)),
    )
    .key("look-strip")
    // 6 + tile 60 + 8 + name line 16 + 2 (the strip keeps no height of its own: the row decides).
    .frame(Some(z(600.0)), Some(z(92.0)), Alignment::TOP_LEADING)
    .padding(ins(z(12.0), -inset, 0.0, -inset));

    // The settings under the row: the same rows, greyed while the look is only tried on. `SwiftlyLookRow`: 52 high, 16 in.
    let line = |title: &str, trail: Node, enabled: bool| {
        let row = Node::hstack(
            Align::Center,
            Some(z(12.0)),
            vec![
                wide(
                    t(title, z(15.0), 600, color::TEXT_PRIMARY),
                    Alignment::LEADING,
                ),
                trail.layout_priority(2.0),
            ],
        )
        .padding(ins(0.0, z(16.0), 0.0, z(16.0)))
        .frame(None, Some(z(52.0)), Alignment::LEADING)
        .opacity(if enabled { 1.0 } else { 0.45 }, swiftly_ui::feel::leap());
        wide(row, Alignment::LEADING)
    };
    let divider = || {
        Node::rect(color(color::BORDER_HAIRLINE), 0.0)
            .frame(None, Some(z(1.0)), Alignment::CENTER)
            .padding(ins(0.0, z(16.0), 0.0, 0.0))
    };
    let mut rows: Vec<Node> = Vec::new();
    if p.season_end.is_some() {
        rows.push(line(
            effects_title(&look),
            tappable(
                crate::forms::toggle_switch_mac(p.effects, true),
                "look-effects",
            ),
            true,
        ));
        rows.push(divider());
    }
    // `AppParts.segments` on the pad's segmented control: the track 36 high (glass chip, a white edge), cells as wide as their
    // label plus 10 either side (the share of 56 is too narrow for "Dynamisch"), the chosen cell on the raised surface.
    let glow_cells: Vec<Node> = GLOWS
        .iter()
        .enumerate()
        .map(|(i, (g, name))| {
            let name = swiftly_l10n::tr(name);
            let on = palette.glow == *g;
            // `Segmented` labels carry the label tracking (0.14) and 10.5 of room either side (Catalyst build 61: the control was
            // 5 pt narrower with 0 and 10).
            let mut label = weight(lk.body, z(13.0), 600);
            label.tracking = 0.14;
            tappable(
                txt(
                    cx,
                    name,
                    label,
                    // `text.on-glass`: every word on the glass track is pure white, the thumb alone shows the choice.
                    swiftly_design::Colour {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                        rgba8: 0xFFFF_FFFF,
                    },
                    Some(1),
                )
                // The cell is as wide as its word (a squeezed one read "Dynamis\u{2026}", the control 8 pt short).
                .fixed_size(true, false)
                .padding(ins(0.0, z(10.0), 0.0, z(10.0)))
                // `SwiftlySegmented`: a cell is `tapHeight` = 44 minus twice the inset (`segmentInset` 3) = 38 high.
                .frame(None, Some(z(SEGMENT_CELL_H)), Alignment::CENTER)
                .background(
                    Node::rect(
                        if on {
                            color(color::SURFACE_RAISED)
                        } else {
                            none
                        },
                        z(9.0),
                    ),
                    Alignment::CENTER,
                ),
                &format!("look-glow:{i}"),
            )
            .a11y(swiftly_ui::a11y::A11yNode::new(
                "",
                swiftly_ui::a11y::Role::Button,
                name,
            ))
        })
        .collect();
    rows.push(line(
        swiftly_l10n::tr("Startseiten-Schein"),
        Node::hstack(Align::Center, Some(0.0), glow_cells)
            .padding(ins(
                z(SEGMENT_INSET),
                z(SEGMENT_INSET),
                z(SEGMENT_INSET),
                z(SEGMENT_INSET),
            ))
            .background(
                Node::rect(
                    Color::new(33.0 / 255.0, 33.0 / 255.0, 34.0 / 255.0, 1.0),
                    z(10.0),
                ),
                Alignment::CENTER,
            )
            // The glass chip's rim (white 14 % along the top edge to 5 % along the bottom edge: 64 to 44 on the picture).
            .overlay(
                crate::desk::glass_rim_radius(z(SEGMENT_CELL_H + 2.0 * SEGMENT_INSET), z(10.0)),
                Alignment::CENTER,
            ),
        p.wearable,
    ));
    rows.push(divider());
    // No "App-Icon zum Look" row: the Mac has no switchable app icon (`!isMacCatalystApp`), so the row stays away there
    // (reference is now Catalyst build 61: `catalyst-set-looks.png`). The key "look-icon" still works for a host that offers it.
    let accent_trail = if p.supporter {
        Node::hstack(
            Align::Center,
            Some(z(8.0)),
            LookAccent::ALL
                .iter()
                .map(|a| {
                    let on = palette.accent.id == a.id;
                    tappable(
                        Node::spacer()
                            .frame(Some(z(20.0)), Some(z(20.0)), Alignment::CENTER)
                            .background(Node::rect(rgb(a.main, 1.0), z(10.0)), Alignment::CENTER)
                            .padding(ins(z(3.0), z(3.0), z(3.0), z(3.0)))
                            .background(
                                Node::rect(none, z(13.0)).paint(Paint::Stroke {
                                    color: if on { color(color::TEXT_PRIMARY) } else { none },
                                    width: z(2.0),
                                    radius: z(13.0),
                                }),
                                Alignment::CENTER,
                            ),
                        &format!("look-accent:{}", a.id),
                    )
                    .hover_grow()
                })
                .collect(),
        )
    } else {
        // `SwiftlyLookCard(pill:)`: 32 high capsule on the control surface, label 13 medium, 12 in.
        tappable(
            t(
                swiftly_l10n::tr("Unterstützer-Schlüssel"),
                z(13.0),
                500,
                color::TEXT_PRIMARY,
            )
            .fixed_size(true, false)
            .padding(ins(0.0, z(12.0), 0.0, z(12.0)))
            .frame(None, Some(z(32.0)), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_CONTROL), z(16.0)),
                Alignment::CENTER,
            )
            .hover_surface(
                Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                z(16.0),
            ),
            "look-support",
        )
    };
    rows.push(line(
        swiftly_l10n::tr("Akzentfarbe"),
        accent_trail,
        p.wearable || !p.supporter,
    ));
    let settings = wide(
        Node::vstack(Align::Start, Some(0.0), rows).background(
            Node::rect(color(color::SURFACE_RAISED), z(14.0)),
            Alignment::CENTER,
        ),
        Alignment::LEADING,
    );
    // `SwiftlyButtonStyle.play`: white, 52 high, corner 16, the play triangle (17) and the label (17 semibold) 8 apart.
    let play = |title: &str, key: &str| {
        tappable(
            Node::hstack(
                Align::Center,
                Some(z(8.0)),
                vec![
                    icons.node(
                        "play.fill",
                        z(17.0),
                        false,
                        color(crate::look_glow::on_accent()),
                    ),
                    t(title, z(17.0), 600, crate::look_glow::on_accent()).fixed_size(true, false),
                ],
            )
            .flex_frame(swiftly_layout::FlexFrame {
                max_w: Some(f32::INFINITY),
                min_h: Some(z(52.0)),
                max_h: Some(z(52.0)),
                align: Some(Alignment::CENTER),
                ..swiftly_layout::FlexFrame::default()
            })
            .background(Node::rect(Color::WHITE, z(16.0)), Alignment::CENTER)
            .hover_surface(Color::new(0.0, 0.0, 0.0, 0.12), 16.0),
            key,
        )
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            title,
        ))
    };
    let action = if p.wearable {
        play(swiftly_l10n::tr("Verwenden"), "look-use")
    } else {
        play(swiftly_l10n::tr("Unterstützer-Schlüssel"), "look-support")
    };
    let body = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            heading,
            note,
            strip,
            settings
                .opacity(
                    if p.wearable { 1.0 } else { 0.42 },
                    swiftly_ui::feel::leap(),
                )
                .padding(ins(z(14.0), 0.0, 0.0, 0.0)),
            wide(action, Alignment::LEADING).padding(ins(z(16.0), 0.0, z(16.0), 0.0)),
        ],
    )
    .padding(ins(0.0, inset, 0.0, inset));
    // The X in the corner (`closeCorner`): a compact icon button, 36, 12 + 4 from the top and 8 + 4 from the right.
    let close = tappable(
        icons
            .node("x", z(15.0), true, color(color::TEXT_PRIMARY))
            .frame(Some(z(36.0)), Some(z(36.0)), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_RAISED), z(18.0)),
                Alignment::CENTER,
            )
            .hover_surface(
                Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                z(18.0),
            )
            .a11y(swiftly_ui::a11y::A11yNode::new(
                "",
                swiftly_ui::a11y::Role::Button,
                swiftly_l10n::tr("Schlie\u{00DF}en"),
            )),
        "look-close",
    )
    .padding(ins(z(16.0), 0.0, 0.0, z(12.0)));
    let card = body
        .frame(Some(z(600.0)), None, Alignment::TOP_LEADING)
        .overlay(close, Alignment::TOP_TRAILING)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), z(26.0)).paint(Paint::Stroke {
                color: Color::new(1.0, 1.0, 1.0, 0.08),
                width: z(1.0),
                radius: z(26.0),
            }),
            Alignment::CENTER,
        )
        .key("look-panel")
        .appear_from(0.97, 0.0)
        .exit_to(0.97, 0.0);
    // Centred in the whole window (the sheet's carrier is the window, not the page beside the sidebar), so the card gives
    // back the sidebar's width on the right.
    let side = if env.idiom == swiftly_ui::Idiom::Desktop {
        crate::sidebar_width::width()
    } else {
        0.0
    };
    fill_frame(card.padding(ins(0.0, 0.0, 0.0, side)), Alignment::CENTER)
}

/// A look's tile as the picture of the Catalyst catalogue (`LookIcon-*`, corner 0.225 of the side, a white 8 % edge).
pub(crate) fn picture_tile(icons: &swiftly_ui::icons::Icons, look: &Look, size: f32) -> Node {
    picture_tile_with(icons, look, size, false)
}

/// Display P3 and sRGB share the transfer curve; only the primaries differ.
const SRGB_TO_P3: [[f32; 3]; 3] = [
    [0.822_462, 0.177_538, 0.0],
    [0.033_194, 0.966_806, 0.0],
    [0.017_083, 0.072_397, 0.910_520],
];
const P3_TO_SRGB: [[f32; 3]; 3] = [
    [1.224_94, -0.224_94, 0.0],
    [-0.042_057, 1.042_057, 0.0],
    [-0.019_637, -0.078_636, 1.098_273],
];

fn decode_srgb(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn encode_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn mat(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// `layer` (sRGB, straight alpha) at `alpha` over `ground` (sRGB, opaque) mixed the way the Mac does it: in the display's
/// Display P3 numbers, not in sRGB ones (reference is now Catalyst build 61: the Smaragd glyph 43,105,83 at 0.45, an sRGB
/// mix gives 35,105,82). Only the dimmed look tiles use it; every other layer keeps the renderer's sRGB mix.
fn mix_in_p3(layer: [f32; 3], alpha: f32, ground: [f32; 3]) -> [f32; 3] {
    let to_p3 = |c: [f32; 3]| mat(&SRGB_TO_P3, c.map(decode_srgb)).map(encode_srgb);
    let (l, g) = (to_p3(layer), to_p3(ground));
    let mixed = [0, 1, 2].map(|i| l[i] * alpha + g[i] * (1.0 - alpha));
    mat(&P3_TO_SRGB, mixed.map(decode_srgb)).map(encode_srgb)
}

/// The dimmed tile of a look that is not allowed (`SwiftlyLookMetric.rowDimmed` 0.45 over the card's control surface),
/// opaque, per look in the order of `Look::ALL`.
fn dimmed_tile_rgba(look: &Look) -> Option<&'static crate::app_icon::Picture> {
    static TILES: std::sync::OnceLock<Vec<Option<crate::app_icon::Picture>>> =
        std::sync::OnceLock::new();
    let tiles = TILES.get_or_init(|| {
        let g = color(color::SURFACE_CONTROL);
        let ground = [g.r, g.g, g.b];
        Look::ALL
            .iter()
            .map(|l| {
                let (rgba, w, h) = crate::app_icon::look_tile_rgba(l.id)?;
                let mut out = Vec::with_capacity(rgba.len());
                for p in rgba.as_chunks::<4>().0 {
                    let a = f32::from(p[3]) / 255.0 * 0.45;
                    let c = mix_in_p3([0, 1, 2].map(|i| f32::from(p[i]) / 255.0), a, ground);
                    out.extend(c.map(|v| (v * 255.0).round() as u8));
                    out.push(255);
                }
                Some((out, *w, *h))
            })
            .collect()
    });
    let at = Look::ALL.iter().position(|l| l.id == look.id).unwrap_or(0);
    tiles.get(at)?.as_ref()
}

/// [`picture_tile`]; `dimmed` is the tile of a look the person may not wear yet, already mixed with the panel.
pub(crate) fn picture_tile_with(
    icons: &swiftly_ui::icons::Icons,
    look: &Look,
    size: f32,
    dimmed: bool,
) -> Node {
    let radius = size * 0.225;
    let face = match if dimmed {
        dimmed_tile_rgba(look)
    } else {
        crate::app_icon::look_tile_rgba(look.id)
    } {
        Some((rgba, w, h)) => icons.picture(
            &format!("look.tile.{}{}", if dimmed { "dim." } else { "" }, look.id),
            rgba,
            *w,
            *h,
            size,
            radius,
        ),
        None => tile(look, size),
    };
    face.frame(Some(size), Some(size), Alignment::CENTER)
        .overlay(
            Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), radius).paint(Paint::Stroke {
                color: Color::new(1.0, 1.0, 1.0, if dimmed { 0.08 * 0.45 } else { 0.08 }),
                width: 1.0,
                radius,
            }),
            Alignment::CENTER,
        )
}

impl LooksPanel {
    /// A panel over the settings file `settings`, for a content area of `env`.
    pub fn new(settings: Arc<JsonFileStore>, env: Env, cx: Cx) -> LooksPanel {
        let store = LookStore::load(Shared(Arc::clone(&settings)));
        let icons = swiftly_ui::icons::Icons::new(&cx, env.scale);
        let mut panel = LooksPanel {
            ui: Ui::new(
                move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons),
                Parts {
                    open: false,
                    selection: LookSelection::original(),
                    wearable: true,
                    supporter: false,
                    previewing: false,
                    looks: Vec::new(),
                    effects: true,
                    season_end: None,
                },
                env,
                cx,
            ),
            store,
            settings,
            open: false,
            preview_expanded: false,
        };
        panel.sync();
        panel
    }

    /// A new content size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// The panel or its bar is up.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The glow of what the page under the panel shows now (the saved look, or the one being tried on).
    pub fn glow(&self) -> crate::look_glow::Glow {
        crate::look_glow::glow_of(&self.store)
    }

    /// Hands the page under the panel the glow and the accent of what shows now (the saved look or the one tried on).
    pub fn theme(&self) {
        crate::look_glow::apply(&self.store);
    }

    /// Reads the supporter state (the key keeper's `SupportStore`) and the store again, then redraws.
    fn sync(&mut self) {
        let supporter = SupportStore::new(Shared(Arc::clone(&self.settings)))
            .status()
            .is_supporter();
        let _ = self.store.set_supporter(supporter);
        let (now, calendar) = (now_seconds(), Calendar::UTC);
        let selection = self.store.selection();
        let looks = self
            .store
            .picker_looks(now, calendar)
            .into_iter()
            .map(|l| {
                let allowed = self.store.state().may_wear(&LookSelection::of(l.id))
                    || (l.is_gift && !self.store.state().owned().contains(l.id));
                (l, !allowed)
            })
            .collect();
        let season_end = selection
            .look()
            .availability
            .filter(|s| s.is_active(now, calendar))
            .map(|s| season_end(&s, now, calendar));
        let parts = Parts {
            open: self.open,
            wearable: self.store.state().may_wear(&selection),
            supporter,
            previewing: self.store.state().is_previewing() && !self.preview_expanded,
            looks,
            effects: self.store.effects_on(),
            season_end,
            selection,
        };
        self.ui.set_parts(parts);
    }

    /// Opens the panel on the saved look (`GiftFlow.openLooks`).
    pub fn open(&mut self) {
        self.store = LookStore::load(Shared(Arc::clone(&self.settings)));
        self.open = true;
        self.preview_expanded = false;
        self.sync();
    }

    /// Closes it; a look only tried on is dropped.
    pub fn close(&mut self) {
        let _ = self.store.end_preview();
        self.open = false;
        self.preview_expanded = false;
        self.sync();
    }

    /// The look `step` places along the picker, round the end; gifts not picked up are skipped (`LookPreviewBar.move`).
    fn step(&mut self, step: i64) {
        let (now, calendar) = (now_seconds(), Calendar::UTC);
        let looks: Vec<Look> = self
            .store
            .picker_looks(now, calendar)
            .into_iter()
            .filter(|l| !(l.is_gift && !self.store.state().owned().contains(l.id)))
            .collect();
        let current = self.store.selection().look();
        let Some(i) = looks.iter().position(|l| *l == current) else {
            return;
        };
        if looks.len() < 2 {
            return;
        }
        let n = looks.len() as i64;
        let next = looks[((i as i64 + step).rem_euclid(n)) as usize];
        self.pick(&next);
    }

    fn pick(&mut self, look: &Look) {
        let mut next = self.store.selection().switching(look);
        if !self.store.state().may_wear(&next) {
            next.glow = Some(LookGlow::Soft);
        }
        self.preview_expanded = false;
        self.apply(next);
    }

    /// Live: what may be worn is stored, anything else is a preview (`LooksPanel.apply`).
    fn apply(&mut self, next: LookSelection) {
        if self.store.state().may_wear(&next) {
            let _ = self.store.end_preview();
            let _ = self.store.choose(next);
        } else {
            if !self.store.state().is_previewing() {
                let _ = self.store.begin_preview();
            }
            let _ = self.store.try_on(next);
        }
    }

    /// Runs a tap on `key`; what the host has to do next, if anything.
    pub fn tap(&mut self, key: &str) -> Option<LookTap> {
        let selection = self.store.selection();
        let look = selection.look();
        let out = if let Some(id) = key.strip_prefix("look:") {
            let item = Look::with_id(id);
            if item == look {
                return None;
            }
            // A gift not picked up yet: picking it here picks it up.
            if item.is_gift && !self.store.state().owned().contains(item.id) {
                let _ = self.store.claim(&item);
            } else {
                self.pick(&item);
            }
            Some(LookTap::Changed)
        } else if let Some(i) = key
            .strip_prefix("look-glow:")
            .and_then(|s| s.parse::<usize>().ok())
        {
            let mut next = selection;
            let glow = GLOWS.get(i)?.0;
            next.glow = (glow != look.default_glow).then_some(glow);
            self.apply(next);
            Some(LookTap::Changed)
        } else if let Some(id) = key.strip_prefix("look-accent:") {
            let accent = LookAccent::with_id(id)?;
            let mut next = selection;
            next.accent_id = (accent != look.accent).then(|| accent.id.to_owned());
            self.apply(next);
            Some(LookTap::Changed)
        } else {
            match key {
                "look-effects" => {
                    let _ = self.store.set_effects_on(!self.store.effects_on());
                    Some(LookTap::Changed)
                }
                "look-icon" if look.icon_name.is_some() => {
                    let mut next = selection.clone();
                    next.uses_look_icon = if selection.uses_look_icon == Some(false) {
                        None
                    } else {
                        Some(false)
                    };
                    self.apply(next);
                    Some(LookTap::Changed)
                }
                "look-prev" => {
                    self.step(-1);
                    Some(LookTap::Changed)
                }
                "look-next" => {
                    self.step(1);
                    Some(LookTap::Changed)
                }
                "look-reopen" => {
                    self.preview_expanded = true;
                    Some(LookTap::Changed)
                }
                "look-support" => Some(LookTap::Support),
                "look-use" | "look-close" => {
                    self.close();
                    return Some(LookTap::Close);
                }
                _ => None,
            }
        };
        self.sync();
        out
    }

    /// The key of what lies at `(x, y)` (content points), if the panel or bar is open.
    pub fn hit(&self, x: f32, y: f32) -> Option<String> {
        if !self.open {
            return None;
        }
        let inside = |f: [f32; 4]| x >= f[0] && x <= f[0] + f[2] && y >= f[1] && y <= f[1] + f[3];
        let mut best: Option<(String, f32)> = None;
        for look in Look::ALL {
            let key = format!("look:{}", look.id);
            if self.ui.frame_of(key.as_str()).is_some_and(inside) {
                best = Some((key, 0.0));
            }
        }
        if let Some((k, _)) = best {
            return Some(k);
        }
        let mut keys: Vec<String> = [
            "look-close",
            "look-use",
            "look-support",
            "look-prev",
            "look-next",
            "look-reopen",
            "look-effects",
            "look-icon",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        keys.extend((0..GLOWS.len()).map(|i| format!("look-glow:{i}")));
        keys.extend(
            LookAccent::ALL
                .iter()
                .map(|a| format!("look-accent:{}", a.id)),
        );
        keys.into_iter()
            .find(|k| self.ui.frame_of(k.as_str()).is_some_and(inside))
    }

    /// Update hover on the controls of the picker or preview bar.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// Whether `(x, y)` is on the panel or the bar (it swallows the click).
    pub fn hits(&self, x: f32, y: f32) -> bool {
        self.open
            && ["look-panel", "look-bar"].iter().any(|k| {
                self.ui
                    .frame_of(*k)
                    .is_some_and(|f| x >= f[0] && x <= f[0] + f[2] && y >= f[1] && y <= f[1] + f[3])
            })
    }

    /// The reading list of the panel or the bar, in content points (the host shifts it past the sidebar).
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        if self.open {
            self.ui.a11y_nodes()
        } else {
            Vec::new()
        }
    }

    /// The panel over the page at `now`, and whether it still wants frames.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        let list = self.ui.frame(now);
        (list, self.ui.needs_frame())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_day_ends_its_sentence_with_one_full_stop() {
        for language in ["de", "en", "ru"] {
            let t = swiftly_l10n::Translator::new(swiftly_l10n::Locale::parse(language));
            for date in ["2026-01-15", "2026-11-02", "2026-05-31"] {
                let note = season_note(&t, &swiftly_vm::short_date(&t, date));
                assert!(note.ends_with('.') && !note.ends_with(".."), "{note}");
            }
        }
        let t = swiftly_l10n::Translator::new(swiftly_l10n::Locale::parse("de"));
        assert_eq!(season_note(&t, "15. Jan."), "Gilt bis 15. Jan.");
        assert_eq!(season_note(&t, "31. Mai"), "Gilt bis 31. Mai.");
    }
    use swiftly_layout::Size as Sz;
    use swiftly_ui::Idiom;

    fn panel(name: &str) -> (LooksPanel, crate::testdir::TestDir) {
        let dir = crate::testdir::TestDir::new(&format!("swiftly-looks-{name}"));
        let settings = Arc::new(JsonFileStore::open(dir.join("s.json")).expect("store"));
        let env = Env::new(Sz::new(1000.0, 800.0), 2.0, Idiom::Desktop);
        (LooksPanel::new(settings, env, Cx::default()), dir)
    }

    #[test]
    fn a_look_a_non_supporter_may_not_wear_is_only_tried_on() {
        let (mut p, _dir) = panel("preview");
        p.open();
        let _ = p.frame(0.0);
        let before = p.glow();
        let locked = Look::ALL
            .iter()
            .find(|l| !l.is_gift && **l != Look::ORIGINAL)
            .expect("a supporter look");
        assert_eq!(
            p.tap(&format!("look:{}", locked.id)),
            Some(LookTap::Changed)
        );
        assert!(
            p.store.state().is_previewing(),
            "the bar takes the panel's place"
        );
        assert_ne!(
            p.store.selection().look(),
            Look::ORIGINAL,
            "the page shows it"
        );
        // Nothing stored: a fresh load still has the original.
        let fresh = LookStore::load(Shared(Arc::clone(&p.settings)));
        assert_eq!(fresh.selection().look(), Look::ORIGINAL);
        // Closing drops the preview and brings the original glow back.
        assert_eq!(p.tap("look-close"), Some(LookTap::Close));
        assert!(!p.is_open());
        assert_eq!(p.glow(), before);
    }

    #[test]
    fn the_preview_bar_steps_round_the_row() {
        let (mut p, _dir) = panel("step");
        p.open();
        p.tap("look-next");
        let first = p.store.selection().look();
        assert_ne!(first, Look::ORIGINAL);
        p.tap("look-prev");
        assert_eq!(p.store.selection().look(), Look::ORIGINAL);
        p.tap("look-prev");
        assert_ne!(p.store.selection().look(), Look::ORIGINAL, "round the end");
    }

    #[test]
    fn the_glow_choice_of_the_original_is_stored_and_can_be_taken_back() {
        let (mut p, _dir) = panel("glow");
        p.open();
        // Aus · Dynamisch · Farbe; the original's choice "Aus" (none) is free and stored.
        p.tap("look-glow:0");
        let fresh = LookStore::load(Shared(Arc::clone(&p.settings)));
        assert_eq!(fresh.selection().palette().glow, LookGlow::None);
        p.tap("look-glow:1");
        assert!(!p.glow().visible());
    }

    #[test]
    fn every_control_is_hit_at_its_centre() {
        let (mut p, _dir) = panel("hit");
        p.open();
        let _ = p.frame(0.0);
        let _ = p.frame(1000.0);
        let mut keys: Vec<String> = ["look-close", "look-use", "look-effects", "look-icon"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        keys.extend((0..GLOWS.len()).map(|i| format!("look-glow:{i}")));
        keys.extend(Look::ALL.iter().map(|l| format!("look:{}", l.id)));
        for key in keys {
            let Some(f) = p.ui.frame_of(key.as_str()) else {
                eprintln!("no frame for {key}");
                continue;
            };
            eprintln!("{key}: {f:?}");
            assert_eq!(
                p.hit(f[0] + f[2] / 2.0, f[1] + f[3] / 2.0).as_deref(),
                Some(key.as_str()),
                "{key}"
            );
        }
        let nodes = p.a11y_nodes();
        let labels: Vec<&str> = nodes.iter().map(|n| n.label.as_str()).collect();
        for want in ["Aus", "Dynamisch", "Farbe", "Verwenden", "Schlie\u{00DF}en"] {
            assert!(labels.contains(&want), "{want} in {labels:?}");
        }
    }
}
