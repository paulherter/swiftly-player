//! Shared components built from swiftly-design tokens: `Tile`, `Rail`, `PressButton`, and a `page` background.

use crate::cx::{Cx, ImageId};
use crate::env::Env;
use crate::focus::{FocusId, ScopeSpec};
use crate::tuning;
use crate::view::{Action, FocusLook, Key, Node, Paint};
use swiftly_design::tokens::{touch, tv};
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, FlexFrame, Proposal, Size};
use swiftly_render::Color;
use swiftly_text::TextStyle;

/// The ground behind everything (`surface.base`) as a render colour, for the clear colour of every renderer:
/// the frame before the UI paints must already be the app's ground, never a separate hard-coded grey.
pub const GROUND: Color = Color {
    r: color::SURFACE_BASE.r,
    g: color::SURFACE_BASE.g,
    b: color::SURFACE_BASE.b,
    a: 1.0,
};

/// A design colour as a render colour.
pub fn color(c: swiftly_design::Colour) -> Color {
    Color::new(c.r, c.g, c.b, c.a)
}

/// `SwiftlySpinner`: three quarters of a circle, 2 wide, turned by `turn` (0 to 1).
pub fn turning_ring(turn: f32, side: f32, ink: Color) -> Node {
    let from = (0.25 + turn).rem_euclid(1.0);
    let to = from + 0.75;
    let mut ring = Node::fixed(side, side);
    for (from, to) in [(from, to.min(1.0)), (0.0, to - 1.0)] {
        if to > from {
            ring = ring.paint(Paint::Arc {
                color: ink,
                width: 2.0,
                from,
                to,
            });
        }
    }
    ring
}

/// A glass tint token (`glass.button` ...) as a render colour: its `#RRGGBB` with its alpha.
pub fn glass_color(c: swiftly_design::look_generated::GlassColour) -> Color {
    let ch = |v: u8| f32::from(v) / 255.0;
    Color::new(ch(c.rgb[0]), ch(c.rgb[1]), ch(c.rgb[2]), c.alpha as f32)
}

/// The tone layers every glass shares (`glass.multiply`, `glass.bright-scale`, `glass.bright-knee`, `glass.darken-cap`,
/// `glass.lift`), from the tokens.
pub fn glass_tone() -> swiftly_render::GlassTone {
    use swiftly_design::look_generated::glass_colour as g;
    let grey = |c: swiftly_design::look_generated::GlassColour| f32::from(c.rgb[0]) / 255.0;
    swiftly_render::GlassTone {
        multiply: grey(g::MULTIPLY),
        bright_scale: grey(g::BRIGHT_SCALE),
        bright_knee: grey(g::BRIGHT_KNEE),
        cap: g::DARKEN_CAP.rgb.map(|v| f32::from(v) / 255.0),
        lift: g::LIFT.alpha as f32,
    }
}

/// The tone layers of glass that has none, only blur and tint: at the screen's edge (`.vollbild`, `Level.shared`) and over a
/// film ([`video_glass`]).
fn no_tone() -> swiftly_render::GlassTone {
    swiftly_render::GlassTone {
        multiply: 1.0,
        bright_scale: 0.0,
        bright_knee: 0.5,
        cap: [1.0; 3],
        lift: 0.0,
    }
}

/// Text and symbols on glass (`text.on-glass`): pure white, never dimmed.
pub const ON_GLASS: swiftly_design::Colour = swiftly_design::Colour {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
    rgba8: 0xFFFF_FFFF,
};

/// The one glass of the app for a recipe (`glass::KNOPF`, `glass::CHIP`, `glass::MENUE`, `glass::BLATT`,
/// `glass::VOLLBILD`), without its rim: the recipe's blur token under its tint token and the shared tone layers, as
/// Apple's `swiftlyGlass` (the full-screen glass has no tone layers there either). The renderer's blur counts twice the
/// sigma, the token is the sigma. A recipe whose tokens are unknown draws nothing.
pub fn shared_glass(recipe: &swiftly_design::look_generated::GlassRecipe, radius: f32) -> Node {
    use swiftly_design::look_generated::{blur_by_name, glass_tint};
    let n = Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), radius);
    match (glass_tint(recipe.tint), blur_by_name(recipe.blur)) {
        (Some(tint), Some(blur)) => n.paint(Paint::Glass {
            blur: 2.0 * blur.sigma as f32,
            tint: glass_color(tint),
            tone: if recipe.edge_to_edge {
                no_tone()
            } else {
                glass_tone()
            },
            radius,
        }),
        _ => n,
    }
}

/// [`shared_glass`] of a surface `height` high with its rim ([`glass_rim`]).
pub fn glass_surface(
    recipe: &swiftly_design::look_generated::GlassRecipe,
    height: f32,
    radius: f32,
) -> Node {
    shared_glass(recipe, radius).overlay(glass_rim(recipe, height, radius), Alignment::CENTER)
}

/// [`glass_surface`] of a button (`swiftlyGlass(_:in:pressed:)`): while the button is held, white 16 % (`glass.player-pressed`)
/// lies over the glass, under its rim.
pub fn glass_button(
    recipe: &swiftly_design::look_generated::GlassRecipe,
    height: f32,
    radius: f32,
) -> Node {
    shared_glass(recipe, radius)
        .overlay(press_veil(GLASS_PRESSED_ALPHA, radius), Alignment::CENTER)
        .overlay(glass_rim(recipe, height, radius), Alignment::CENTER)
}

/// The tint of the glass over a film (`SwiftlyVideoGlass.tint`): one dark tone in place of the tone layers, denser where no
/// blur lies under it.
fn video_tint(blurred: bool) -> Color {
    let ch = |v: u8| f32::from(v) / 255.0;
    Color::new(
        ch(0x29),
        ch(0x29),
        ch(0x2B),
        if blurred { 0.675 } else { 0.82 },
    )
}

/// The one glass over a playing film or channel (F-241), without its rim: the recipe's blur under one dark tint and no tone
/// layers, so blur, tint, rim and symbols fade by the one opacity of their group. Everywhere else [`shared_glass`] stays.
pub fn video_glass(recipe: &swiftly_design::look_generated::GlassRecipe, radius: f32) -> Node {
    match swiftly_design::look_generated::blur_by_name(recipe.blur) {
        Some(blur) => Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), radius).paint(Paint::Glass {
            blur: 2.0 * blur.sigma as f32,
            tint: video_tint(true),
            tone: no_tone(),
            radius,
        }),
        None => Node::rect(video_tint(false), radius),
    }
}

/// [`glass_surface`] over a film ([`video_glass`]).
pub fn video_glass_surface(
    recipe: &swiftly_design::look_generated::GlassRecipe,
    height: f32,
    radius: f32,
) -> Node {
    video_glass(recipe, radius).overlay(glass_rim(recipe, height, radius), Alignment::CENTER)
}

/// [`glass_button`] over a film ([`video_glass`]).
pub fn video_glass_button(
    recipe: &swiftly_design::look_generated::GlassRecipe,
    height: f32,
    radius: f32,
) -> Node {
    video_glass(recipe, radius)
        .overlay(press_veil(GLASS_PRESSED_ALPHA, radius), Alignment::CENTER)
        .overlay(glass_rim(recipe, height, radius), Alignment::CENTER)
}

/// `glass.player-pressed`.
const GLASS_PRESSED_ALPHA: f32 = 0.16;

/// White of `alpha` that is there only while the button around it is held.
pub fn press_veil(alpha: f32, radius: f32) -> Node {
    let white = Color::new(1.0, 1.0, 1.0, alpha);
    Node::rect(white, radius).toned(crate::interact::Tones::veil(white))
}

/// The hairline of a glass surface `height` high (`glassRimWidth` 0.5), lighter along the top edge than along the bottom one:
/// small glass white 14 % to 5 % (`backdrop.glass.rim`), large glass 9 % to 4 % (`backdrop.glass.rim-large`), glass that ends
/// at the screen's edge none. `Paint` has no gradient stroke, so the fall-off is a ring at the bottom's alpha plus five
/// rings that share the rise, each clipped to a shorter top part of the height.
pub fn glass_rim(
    recipe: &swiftly_design::look_generated::GlassRecipe,
    height: f32,
    radius: f32,
) -> Node {
    const STEPS: usize = 5;
    use swiftly_design::look_generated::glass_fit as fit;
    if recipe.edge_to_edge {
        return Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), radius);
    }
    let (bottom, fall) = if recipe.large {
        (
            fit::GLASS_FIT_RIM_LARGE_BOTTOM,
            fit::GLASS_FIT_RIM_LARGE_FALL,
        )
    } else {
        (fit::GLASS_FIT_RIM_BOTTOM, fit::GLASS_FIT_RIM_FALL)
    };
    let ring = |alpha: f32| {
        Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), radius)
            .paint(Paint::Stroke {
                color: Color::new(1.0, 1.0, 1.0, alpha),
                width: fit::GLASS_FIT_RIM_WIDTH as f32,
                radius,
            })
            .frame(None, Some(height), Alignment::TOP)
    };
    let mut node = ring(bottom as f32);
    for k in 1..=STEPS {
        let part = height * (1.0 - k as f32 / (STEPS as f32 + 1.0));
        node = node.overlay(
            ring(fall as f32 / STEPS as f32)
                .frame(None, Some(part), Alignment::TOP)
                .clipped()
                .frame(None, Some(height), Alignment::TOP),
            Alignment::TOP,
        );
    }
    node
}

/// Where a line of text sits in a frame wider than the text: the start edge of its own direction, like SwiftUI's
/// natural alignment (Latin on the left, Arabic and Hebrew on the right).
pub fn natural_edge(s: &str) -> Alignment {
    if swiftly_text::is_rtl_text(s) {
        Alignment::TRAILING
    } else {
        Alignment::LEADING
    }
}

/// Height of `lines` lines of the tile title style.
pub fn tile_title_height(cx: &Cx, lines: usize) -> f32 {
    let style = TextStyle::from(touch::text::TILE);
    cx.measure_text("Ag", &style, Some(1), Proposal::NIL).h * lines as f32
}

/// The size one tile takes in a rail: poster, gap and room for the title lines.
pub fn tile_slot(cx: &Cx) -> Size {
    Size::new(
        touch::TILE_WIDTH,
        touch::TILE_HEIGHT
            + tuning::TILE_TITLE_GAP
            + tile_title_height(cx, tuning::TILE_TITLE_LINES),
    )
}

/// A poster tile: poster 116 x 174, radius 10, 1 pt edge, title below. Taps report `action` and show the press feedback.
/// Design name: PosterTile
pub fn poster_tile(
    cx: &Cx,
    key: impl Into<Key>,
    title: &str,
    image: ImageId,
    action: impl Into<Action>,
) -> Node {
    let poster = Node::image(
        image,
        touch::TILE_WIDTH,
        touch::TILE_HEIGHT,
        touch::CORNER_TILE,
    )
    .paint(Paint::Stroke {
        color: color(color::BORDER_TILE),
        width: 1.0,
        radius: touch::CORNER_TILE,
    });
    let title = Node::text(
        cx,
        title,
        &TextStyle::from(touch::text::TILE),
        color(color::TEXT_PRIMARY),
        Some(tuning::TILE_TITLE_LINES),
        swiftly_text::Align::Start,
    );
    Node::vstack(
        Align::Start,
        Some(tuning::TILE_TITLE_GAP),
        vec![poster, title],
    )
    .key(key)
    .on_tap(action)
}

/// A horizontal lazy row of tiles with a section header. `item(i)` builds tile `i` when it nears the viewport.
pub fn rail(
    cx: &Cx,
    key: impl Into<Key>,
    title: &str,
    count: usize,
    item: impl Fn(usize) -> Node + 'static,
) -> Node {
    let slot = tile_slot(cx);
    let step = touch::TILE_WIDTH + touch::TILE_SPACING;
    let row = Node::scroll(
        Axis::Horizontal,
        tuning::RAIL_SNAPS.then_some(step),
        Node::lazy_stack(
            Axis::Horizontal,
            touch::TILE_SPACING,
            count,
            slot,
            touch::EDGE_SPACING,
            touch::EDGE_SPACING,
            item,
        ),
    )
    .frame(None, Some(slot.h), Alignment::TOP_LEADING);
    let header = Node::text(
        cx,
        title,
        &TextStyle::from(touch::text::RAIL),
        color(color::TEXT_PRIMARY),
        Some(1),
        swiftly_text::Align::Start,
    )
    .padding(EdgeInsets {
        top: 0.0,
        leading: touch::EDGE_SPACING,
        bottom: 0.0,
        trailing: touch::EDGE_SPACING,
    });
    Node::vstack(
        Align::Start,
        Some(tuning::RAIL_HEADER_GAP),
        vec![header, row],
    )
    .key(key)
}

/// Look of a [`press_button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    /// Accent fill, dark label.
    Primary,
    /// Translucent fill with an edge, light label.
    Secondary,
}

/// A pill button (height 56) with press feedback.
/// Design name: PrimaryButton (alias: also covers the secondary look through [`ButtonStyle`])
pub fn press_button(
    cx: &Cx,
    key: impl Into<Key>,
    label: &str,
    style: ButtonStyle,
    action: impl Into<Action>,
) -> Node {
    let (text_color, fill) = match style {
        ButtonStyle::Primary => (color::TEXT_ON_ACCENT, color::ACCENT_SELECTION),
        ButtonStyle::Secondary => (color::TEXT_PRIMARY, color::SURFACE_SELECTED),
    };
    let text = Node::text(
        cx,
        label,
        &TextStyle::from(touch::text::CATEGORY),
        color(text_color),
        Some(1),
        swiftly_text::Align::Center,
    )
    .padding(EdgeInsets::symmetric(tuning::BUTTON_LABEL_PADDING, 0.0))
    .frame(None, Some(touch::CONTROL_HEIGHT), Alignment::CENTER);
    let mut back = Node::rect(color(fill), 999.0);
    if style == ButtonStyle::Secondary {
        back = back.paint(Paint::Stroke {
            color: color(color::SURFACE_FOCUS),
            width: 1.0,
            radius: 999.0,
        });
    }
    text.background(back, Alignment::CENTER)
        .key(key)
        .on_tap(action)
}

/// A page: the ground colour behind a column that fills the window, content hugging the top-leading corner.
pub fn page(env: &Env, children: Vec<Node>) -> Node {
    Node::vstack(Align::Start, Some(touch::RAILS_SPACING), children)
        .padding(EdgeInsets {
            top: env.safe.top + touch::HEADER_TOP,
            leading: 0.0,
            bottom: 0.0,
            trailing: 0.0,
        })
        .flex_frame(FlexFrame {
            max_w: Some(f32::INFINITY),
            max_h: Some(f32::INFINITY),
            align: Some(Alignment::TOP_LEADING),
            ..FlexFrame::default()
        })
        .background(
            Node::rect(color(color::SURFACE_BASE), 0.0),
            Alignment::CENTER,
        )
}

// ---- tv: focusable components --------------------------------------------------------------------------------------

/// The focus id a keyed node gets: the key itself.
pub fn focus_id(key: impl Into<Key>) -> FocusId {
    FocusId(key.into().0)
}

/// Corner radius (pt) of a tv poster and its focus shadow. Source: the touch tile radius scaled to the 1.8 x larger
/// tv poster, estimated.
const TV_TILE_RADIUS: f32 = 18.0;

/// A tv poster tile (208 x 312, title below) that takes focus: it lifts to 1.06 with the one soft shadow, springs
/// back when focus leaves; the tap is `action`, a long press is `long` (the tile menu).
/// Design name: TileCard (TV)
pub fn tile_card(
    cx: &Cx,
    key: impl Into<Key>,
    title: &str,
    image: ImageId,
    action: impl Into<Action>,
    long: Option<Action>,
) -> Node {
    let key = key.into();
    let poster = Node::image(image, tv::POSTER_WIDTH, tv::POSTER_HEIGHT, TV_TILE_RADIUS).paint(
        Paint::Stroke {
            color: color(color::BORDER_TILE),
            width: 1.0,
            radius: TV_TILE_RADIUS,
        },
    );
    let label = Node::text(
        cx,
        title,
        &TextStyle::from(tv::text::TILE),
        color(color::TEXT_PRIMARY),
        Some(tuning::TILE_TITLE_LINES),
        swiftly_text::Align::Start,
    );
    let mut n = Node::vstack(
        Align::Start,
        Some(tuning::TILE_TITLE_GAP),
        vec![poster, label],
    )
    .key(key)
    .on_tap(action)
    .focusable(focus_id(key), Some(FocusLook::tile(TV_TILE_RADIUS)));
    if let Some(l) = long {
        n = n.on_long_press(l);
    }
    n
}

/// A tv pill button (height 76) that takes focus, as the Swift `ButtonLabel`: white 10 % fill and white label at rest,
/// solid white with the dark ground colour as label when focused, lifted to 1.06. `style` only keeps the call sites of
/// the touch button readable: the Swift tv buttons have no accent fill (the accent is reserved for Direct Play).
/// Design name: ThemedButton (TV)
pub fn themed_button(
    cx: &Cx,
    key: impl Into<Key>,
    label: &str,
    _style: ButtonStyle,
    action: impl Into<Action>,
) -> Node {
    themed_button_height(cx, key, label, tv::BUTTON_HEIGHT, action)
}

/// A [`themed_button`] of another height (the tab capsules of the top bar are 68 high).
pub fn themed_button_height(
    cx: &Cx,
    key: impl Into<Key>,
    label: &str,
    height: f32,
    action: impl Into<Action>,
) -> Node {
    let key = key.into();
    let mut text = Node::text(
        cx,
        label,
        &TextStyle::from(tv::text::BUTTON),
        color(color::TEXT_PRIMARY),
        Some(1),
        swiftly_text::Align::Center,
    );
    // The label's own paint becomes one that fades to the focused colour.
    text.paint = text
        .paint
        .into_iter()
        .map(|p| match p {
            Paint::Text {
                text,
                style,
                lines,
                align,
                ..
            } => Paint::FocusText {
                text,
                style,
                rest: color(color::TEXT_PRIMARY),
                focused: color(color::SURFACE_BASE),
                lines,
                align,
            },
            other => other,
        })
        .collect();
    let text =
        text.padding(EdgeInsets::symmetric(40.0, 0.0))
            .frame(None, Some(height), Alignment::CENTER);
    let surface = Node::rect(
        Color::new(1.0, 1.0, 1.0, tuning::FOCUS_BUTTON_REST_ALPHA),
        999.0,
    )
    .paint(Paint::FocusFill {
        color: Color::WHITE,
        radius: 999.0,
    });
    text.background(surface, Alignment::CENTER)
        .key(key)
        .on_tap(action)
        .focusable(focus_id(key), Some(FocusLook::tile(999.0)))
}

/// A tv rail: a header over a horizontal lazy row of focusable tiles. The rail is a focus section, so a vertical move
/// into it keeps the column; `item(i)` builds tile `i` (use [`tile_card`]).
pub fn tv_rail(
    cx: &Cx,
    key: impl Into<Key>,
    title: &str,
    count: usize,
    item: impl Fn(usize) -> Node + 'static,
) -> Node {
    let key = key.into();
    let slot = Size::new(
        tv::POSTER_WIDTH,
        tv::POSTER_HEIGHT
            + tuning::TILE_TITLE_GAP
            + cx.measure_text(
                "Ag",
                &TextStyle::from(tv::text::TILE),
                Some(1),
                Proposal::NIL,
            )
            .h * tuning::TILE_TITLE_LINES as f32,
    );
    let row = Node::scroll(
        Axis::Horizontal,
        None,
        Node::lazy_stack(
            Axis::Horizontal,
            tv::TILE_SPACING,
            count,
            slot,
            tv::RAILS_PADDING,
            tv::RAILS_PADDING,
            item,
        )
        .padding(EdgeInsets {
            top: tuning::FOCUS_HEADROOM_PT,
            leading: 0.0,
            bottom: tuning::FOCUS_HEADROOM_PT,
            trailing: 0.0,
        }),
    )
    .frame(
        None,
        Some(slot.h + 2.0 * tuning::FOCUS_HEADROOM_PT),
        Alignment::TOP_LEADING,
    );
    let header = Node::text(
        cx,
        title,
        &TextStyle::from(tv::text::RAIL),
        color(color::TEXT_PRIMARY),
        Some(1),
        swiftly_text::Align::Start,
    )
    .padding(EdgeInsets {
        top: 0.0,
        leading: tv::RAILS_PADDING,
        bottom: 0.0,
        trailing: 0.0,
    });
    Node::vstack(
        Align::Start,
        Some(tv::RAILS_HEADER_PADDING - tuning::FOCUS_HEADROOM_PT),
        vec![header, row],
    )
    .key(key)
    .focus_scope(ScopeSpec::section(focus_id(key)))
}

/// How long a toast stays, in ms (`SwiftlyToastRules.seconds`): three seconds, a longer text one per 18 characters, at most six.
pub fn toast_ms(text: &str) -> f64 {
    (text.chars().count() as f64 / 18.0).clamp(3.0, 6.0) * 1000.0
}

/// A short message that goes away by itself (`SwiftlyToast`): a capsule on the control surface that fades in and out. `key`
/// names it; the caller withdraws it after [`toast_ms`] and places it with [`toast_layer`].
pub fn toast(cx: &Cx, text: &str, key: &str) -> Node {
    // `PartsTheme.toastText`.
    let style = swiftly_design::TextStyle {
        size: swiftly_design::tokens_generated::desktop::TEXT_LABEL_TILE.size,
        weight: 500,
        tracking: 0.0,
        uppercase: false,
    };
    Node::text(
        cx,
        text,
        &TextStyle::from(style).onest(),
        color(color::TEXT_PRIMARY),
        Some(2),
        swiftly_text::Align::Center,
    )
    // `toastPadH`, `toastPadV`.
    .padding(EdgeInsets::symmetric(18.0, 12.0))
    // More than half the height of two lines: a capsule.
    .background(
        Node::rect(color(color::SURFACE_CONTROL), 40.0),
        Alignment::CENTER,
    )
    .a11y_label(crate::a11y::Role::Status, text)
    .key(key)
    .opacity(1.0, crate::feel::change())
    .appear_from(1.0, 0.0)
    .exit_to(1.0, 0.0)
}

/// The layer over a page its toasts stand in: at the top, in the middle, 34 from the edge (`Size.toastEdgeTop`), 24 from the sides
/// (`toastSide`). It is there without a toast as well, so the page under it keeps its identity.
pub fn toast_layer(toasts: Vec<Node>) -> Node {
    Node::vstack(Align::Center, Some(10.0), toasts)
        .padding(EdgeInsets {
            top: 34.0,
            leading: 24.0,
            bottom: 0.0,
            trailing: 24.0,
        })
        .flex_frame(FlexFrame {
            max_w: Some(f32::INFINITY),
            max_h: Some(f32::INFINITY),
            align: Some(Alignment::TOP),
            ..FlexFrame::default()
        })
}

#[cfg(test)]
mod video_glass_tests {
    use super::*;
    use swiftly_design::look_generated::glass;

    /// F-241: the glass over a film is the recipe's blur and one dark tint; its tone layers change nothing. The glass of the
    /// pages keeps its layers.
    #[test]
    fn the_glass_over_a_film_is_blur_and_one_tint() {
        for recipe in [&glass::KNOPF, &glass::MENUE] {
            let parts = |n: Node| {
                n.paint.iter().find_map(|p| match p {
                    Paint::Glass {
                        blur, tint, tone, ..
                    } => Some((*blur, *tint, *tone)),
                    _ => None,
                })
            };
            let film = parts(video_glass(recipe, 20.0)).expect("glass");
            let page = parts(shared_glass(recipe, 20.0)).expect("glass");
            assert_eq!(film.0, page.0, "the same blur");
            assert_eq!(film.1, video_tint(true));
            assert_eq!(film.2, no_tone());
            assert_eq!(page.2, glass_tone());
        }
        assert_eq!((video_tint(true).a, video_tint(false).a), (0.675, 0.82));
    }
}

#[cfg(test)]
mod toast_tests {
    use super::*;

    #[test]
    fn a_toast_stays_three_to_six_seconds_by_its_length() {
        assert_eq!(toast_ms("Kurz"), 3000.0);
        assert_eq!(toast_ms(&"a".repeat(72)), 4000.0);
        assert_eq!(toast_ms(&"ä".repeat(72)), 4000.0, "characters, not bytes");
        assert_eq!(toast_ms(&"a".repeat(500)), 6000.0);
    }
}

#[cfg(test)]
mod natural_edge_tests {
    use super::*;

    #[test]
    fn right_to_left_titles_sit_on_the_right_like_swiftui_natural_alignment() {
        assert_eq!(natural_edge("Nordlicht"), Alignment::LEADING);
        assert_eq!(natural_edge("العربية"), Alignment::TRAILING);
        assert_eq!(natural_edge("עברית"), Alignment::TRAILING);
        assert_eq!(natural_edge("123 العربية"), Alignment::TRAILING);
        assert_eq!(natural_edge(""), Alignment::LEADING);
    }
}
