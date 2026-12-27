//! The next-episode card (`EpisodeNextLayer`, `SwiftlyPlayerNextCard`): a glass card at the bottom right with the still and
//! two lines, under them the quiet pill that stays with the credits and the light one whose white runs with the countdown.
//! The still is a picture of its own over the card: it grows to the whole picture when the next episode starts.

use super::*;
use swiftly_design::look_generated::{glass, shadow};

/// `playerNextPillFill`: the light pill under its countdown.
const PILL_FILL: Color = Color::new(1.0, 1.0, 1.0, 0.62);
/// `playerSheetFillQuiet`.
const PILL_QUIET: Color = Color::new(1.0, 1.0, 1.0, 0.10);
/// `playerSheetDim`: the small line.
const DIM: Color = Color::new(1.0, 1.0, 1.0, 0.60);
/// `playerControlGap`, `SwiftlyPlayerTheme.pillGlyphGap`.
const GAP: f32 = 8.0;
/// The play glyph on the light pill.
const GLYPH: f32 = 16.0;

fn line(c: &Ctx<'_>, text: &str, size: f32, ink: Color) -> Node {
    let style = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size,
        weight: 600,
        tracking: 0.0,
        uppercase: false,
    })
    .onest()
    .with_tabular();
    Node::text(c.cx, text, &style, ink, Some(1), swiftly_text::Align::Start)
}

/// The glass card without its still.
fn glass_card(c: &Ctx<'_>, w: f32, title: &str, share: f64, secs: i64, on: bool) -> Node {
    use player_card::{CORNER, HEIGHT, PAD, PILL_H, THUMB_H, THUMB_W};
    let lines = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            line(c, swiftly_l10n::tr("Nächste Folge"), 12.0, DIM),
            line(c, title, 15.0, ON_GLASS),
        ],
    )
    .frame(
        Some((w - 3.0 * PAD - THUMB_W).max(0.0)),
        Some(THUMB_H),
        Alignment::LEADING,
    )
    .padding(ins(0.0, THUMB_W + PAD, 0.0, 0.0));
    let pill_w = ((w - 2.0 * PAD - GAP) / 2.0).max(0.0);
    let end = line(c, swiftly_l10n::tr("Abspann"), 15.0, ON_GLASS)
        .frame(Some(pill_w), Some(PILL_H), Alignment::CENTER)
        .background(Node::rect(PILL_QUIET, PILL_H / 2.0), Alignment::CENTER)
        .key("card-end");
    let left = swiftly_l10n::plural("In %lld s", secs, &[]);
    let ground = Node::zstack(
        Alignment::LEADING,
        vec![
            Node::rect(PILL_FILL, 0.0),
            Node::rect(Color::WHITE, 0.0).frame(
                Some(pill_w * share.clamp(0.0, 1.0) as f32),
                Some(PILL_H),
                Alignment::LEADING,
            ),
        ],
    )
    .frame(Some(pill_w), Some(PILL_H), Alignment::LEADING)
    .clipped_rounded(PILL_H / 2.0);
    let play = Node::hstack(
        Align::Center,
        Some(GAP),
        vec![
            c.g.node("play", GLYPH, player_offer::INK),
            line(c, &left, 15.0, player_offer::INK),
        ],
    )
    .frame(Some(pill_w), Some(PILL_H), Alignment::CENTER)
    .background(ground, Alignment::CENTER)
    .key("card-play");
    let (end, play) = if on {
        let mut said = swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Button, left);
        said.value = Some(starts_in(secs));
        (
            end.a11y_label(swiftly_ui::a11y::Role::Button, swiftly_l10n::tr("Abspann"))
                .on_tap(Action::from("card-end")),
            play.a11y(said).on_tap(Action::from("card-play")),
        )
    } else {
        (end, play)
    };
    Node::vstack(
        Align::Start,
        Some(PAD),
        vec![
            lines,
            Node::hstack(Align::Center, Some(GAP), vec![end, play]),
        ],
    )
    .padding(ins(PAD, PAD, PAD, PAD))
    .frame(Some(w), Some(HEIGHT), Alignment::TOP_LEADING)
    .background(
        swiftly_ui::components::video_glass_surface(&glass::MENUE, HEIGHT, CORNER),
        Alignment::CENTER,
    )
}

fn starts_in(secs: i64) -> String {
    swiftly_l10n::plural("Startet in %lld Sekunden", secs, &[])
}

/// The still in the frame `r`: black until the picture is there, `rest` (1 in the card, 0 as the whole picture) of its
/// corners and shadow.
fn still(c: &Ctx<'_>, r: swiftly_layout::Rect, rest: f32) -> Node {
    let corner = player_card::THUMB_CORNER * rest;
    let mut layers = vec![
        Node::flexible()
            .paint(Paint::Shadow {
                style: swiftly_render::ShadowStyle {
                    color: Color::new(0.0, 0.0, 0.0, shadow::CARD.alpha as f32 * rest),
                    dx: 0.0,
                    dy: shadow::CARD.y as f32 * rest,
                    blur: shadow::CARD.blur as f32 * rest,
                    spread: 0.0,
                },
                radius: corner,
            })
            .paint(Paint::Fill {
                color: Color::BLACK,
                radius: corner,
            }),
    ];
    if let Some((image, alpha)) = c.p.card_img {
        // On its way the frame takes the window's shape: the 16:9 picture covers it and the frame clips it.
        let k = (r.w / 16.0).max(r.h / 9.0);
        layers.push(
            Node::zstack(
                Alignment::CENTER,
                vec![Node::image(image, k * 16.0, k * 9.0, 0.0)],
            )
            .frame(Some(r.w), Some(r.h), Alignment::CENTER)
            .clipped_rounded(corner)
            .opacity(alpha, Motion::Instant),
        );
    }
    Node::zstack(Alignment::TOP_LEADING, layers).frame(Some(r.w), Some(r.h), Alignment::TOP_LEADING)
}

/// The card's layer over the picture.
pub(super) fn card(c: &Ctx<'_>) -> Option<Node> {
    let (look, data) = (c.p.card, c.p.card_data.as_ref()?);
    if !look.shown || c.m.form != Form::Desktop {
        return None;
    }
    let (title, share, secs, code) = data;
    let (w, h) = (c.env.size.w, c.env.size.h);
    let r = player_card::card_rect(w, h, c.m.edge,
        xray_countdown_bottom(c.env, c.p.xray_fraction), &look);
    let on = matches!(c.p.offer.view, OfferView::Card { .. }) && !look.turning && !menu_up(c);
    let name = if code == title {
        title.clone()
    } else {
        format!("{code} \u{00B7} {title}")
    };
    let at = player_card::thumb_rect(w, h, r, &look);
    let mut still = still(c, at, 1.0 - look.zoom)
        .key("card-still")
        .opacity(look.image, Motion::Instant);
    if on {
        let mut said = swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            swiftly_l10n::t_args("Nächste Folge abspielen: %@", &[code.as_str().into()]),
        );
        said.value = Some(starts_in(*secs));
        still = still.a11y(said).on_tap(Action::from("card-play"));
    }
    let place = |n: Node, r: swiftly_layout::Rect| {
        fill_frame(n.padding(ins(r.y, r.x, 0.0, 0.0)), Alignment::TOP_LEADING)
    };
    let glass = glass_card(c, r.w, &name, *share, *secs, on).key("card-panel").opacity(look.details, Motion::Instant);
    let group = Node::zstack(
        Alignment::TOP_LEADING,
        vec![place(glass, r), place(still, at)],
    )
    .frame(Some(w), Some(h), Alignment::TOP_LEADING)
    // The scale grows from the middle of the card.
    .scaled(look.scale, Motion::Instant)
    .scale_about(
        (r.x + r.w / 2.0) / w.max(1.0),
        (r.y + r.h / 2.0) / h.max(1.0),
    )
    .opacity(look.opacity, Motion::Instant)
    .key("card");
    // Keep the normal countdown vignette, but fade it out while X-Ray's own player scrim
    // is present; the countdown does not darken the cast cards or the controls beneath it.
    let scrim = Node::flexible()
        .paint(Paint::Radial {
            center: [0.88, 0.92],
            radii: [0.75, 0.75],
            stops: vec![
                (0.0, Color::new(0.0, 0.0, 0.0, 0.78)),
                (0.7, Color::new(0.0, 0.0, 0.0, 0.0)),
            ],
        })
        .opacity(look.details * (1.0 - c.p.xray_fraction), Motion::Instant);
    Some(Node::zstack(Alignment::TOP_LEADING, vec![scrim, group]))
}
