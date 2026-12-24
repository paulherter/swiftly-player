//! The thin strip above the pages that holds the window buttons on Windows and Linux (the Mac keeps its own title bar).
//!
//! The window has no system caption there; this strip is the caption: the ground colour of the app, a drag area (double
//! click maximises) and the three buttons at the right. Windows draws the 46 px wide flat cells of Windows 11 (the close
//! cell turns red); KDE draws Breeze's flat round buttons and GNOME Adwaita's always-visible ones.
//!
//! All measures are logical window pixels, independent of the interface zoom, so the buttons are as large as the system's
//! own. The hit test, the hover state and the click rules are pure and tested; the drawing is a `Ui` that is only told
//! what to show.

use crate::desk::WinAction;
use swiftly_layout::{Align, Alignment};
use swiftly_render::{Color, DrawList};
use swiftly_ui::components::{GROUND, color};
use swiftly_ui::{Cx, Env, Node, Ui};

/// The strip's height in logical pixels (the system's caption is 32 on Windows 11, 30 in Breeze at its default size).
pub const HEIGHT: f32 = 30.0;
/// The width of one Windows 11 button cell.
const WIN_CELL: f32 = 46.0;
/// The width of one round-button cell (Breeze, Adwaita) and the circle inside it.
const ROUND_CELL: f32 = 30.0;
const ROUND_DIAMETER: f32 = 22.0;
/// The room right of the last round button.
const ROUND_EDGE: f32 = 6.0;
/// The glyph size of the Windows buttons (the system's own glyphs are 10 px).
const WIN_GLYPH: f32 = 10.0;
/// The glyph size of the round buttons.
const ROUND_GLYPH: f32 = 8.0;
/// A second press on the bare strip within this many milliseconds is a double click.
pub const DOUBLE_CLICK_MS: f64 = 450.0;
/// The system's close red on Windows 11 and Breeze's destructive red: the platforms' own colours, not part of the app's palette.
const WIN_CLOSE: Color = Color {
    r: 196.0 / 255.0,
    g: 43.0 / 255.0,
    b: 28.0 / 255.0,
    a: 1.0,
};
const BREEZE_CLOSE: Color = Color {
    r: 218.0 / 255.0,
    g: 68.0 / 255.0,
    b: 83.0 / 255.0,
    a: 1.0,
};

/// Whose buttons the strip imitates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Windows 11: flat 46 px cells, close turns red.
    Windows,
    /// KDE Breeze: flat glyphs, a round hover disc.
    Breeze,
    /// GNOME Adwaita: a faint round disc always.
    Adwaita,
}

impl Look {
    /// The look of the system the app runs on.
    pub fn system() -> Look {
        if cfg!(windows) {
            return Look::Windows;
        }
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        if desktop.to_ascii_uppercase().contains("GNOME") {
            Look::Adwaita
        } else {
            Look::Breeze
        }
    }

    fn cell(self) -> f32 {
        if self == Look::Windows {
            WIN_CELL
        } else {
            ROUND_CELL
        }
    }

    fn edge(self) -> f32 {
        if self == Look::Windows {
            0.0
        } else {
            ROUND_EDGE
        }
    }
}

/// Whether this build draws its own window strip: Windows and Linux, in the desktop layout (the Mac keeps its title bar).
pub fn wanted(form: swiftly_ui::Idiom) -> bool {
    cfg!(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    ))) && form == swiftly_ui::Idiom::Desktop
}

/// How far from the window edge a press starts a resize (logical px).
pub const EDGE: f32 = 5.0;
/// How far from a corner a press at the edge starts a diagonal resize (logical px).
pub const CORNER: f32 = 12.0;

/// A resize edge or corner of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Top.
    North,
    /// Bottom.
    South,
    /// Right.
    East,
    /// Left.
    West,
    /// Top left.
    NorthWest,
    /// Top right.
    NorthEast,
    /// Bottom left.
    SouthWest,
    /// Bottom right.
    SouthEast,
}

/// The edge under `(x, y)` in a `w` x `h` window (logical pixels), none inside.
pub fn resize_edge(x: f32, y: f32, w: f32, h: f32) -> Option<Edge> {
    let on_x = x < EDGE || x >= w - EDGE;
    let on_y = y < EDGE || y >= h - EDGE;
    let corner_x = x < CORNER || x >= w - CORNER;
    let corner_y = y < CORNER || y >= h - CORNER;
    let (west, north) = (x < w / 2.0, y < h / 2.0);
    if (on_x && corner_y) || (on_y && corner_x) {
        Some(match (west, north) {
            (true, true) => Edge::NorthWest,
            (false, true) => Edge::NorthEast,
            (true, false) => Edge::SouthWest,
            (false, false) => Edge::SouthEast,
        })
    } else if on_x {
        Some(if west { Edge::West } else { Edge::East })
    } else if on_y {
        Some(if north { Edge::North } else { Edge::South })
    } else {
        None
    }
}

/// One of the three buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Minimise.
    Minimize,
    /// Maximise or restore.
    Maximize,
    /// Close.
    Close,
}

const ORDER: [Button; 3] = [Button::Minimize, Button::Maximize, Button::Close];

/// The cell of `button` in a strip `width` logical pixels wide: `[x, y, w, h]`.
pub fn cell_rect(look: Look, width: f32, button: Button) -> [f32; 4] {
    let n = ORDER.iter().position(|b| *b == button).unwrap_or(0) as f32;
    let w = look.cell();
    let x = width - look.edge() - w * (3.0 - n);
    [x, 0.0, w, HEIGHT]
}

/// The button under `(x, y)` (logical pixels in the strip).
pub fn hit(look: Look, width: f32, x: f32, y: f32) -> Option<Button> {
    if !(0.0..HEIGHT).contains(&y) {
        return None;
    }
    ORDER.into_iter().find(|b| {
        let r = cell_rect(look, width, *b);
        x >= r[0] && x < r[0] + r[2]
    })
}

/// What the strip shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Parts {
    look: Look,
    hover: Option<Button>,
    pressed: Option<Button>,
    maximized: bool,
    active: bool,
    width: f32,
    /// The strip's ground: the sidebar's colour, blending to the profile's while the profile opens and closes.
    tint: Color,
}

fn glyph_color(p: &Parts, button: Button) -> Color {
    let hot = p.hover == Some(button) && button == Button::Close;
    if hot {
        return Color::new(1.0, 1.0, 1.0, 1.0);
    }
    color(if p.active {
        swiftly_design::tokens_generated::color::TEXT_PRIMARY
    } else {
        swiftly_design::tokens_generated::color::TEXT_TERTIARY
    })
}

fn disc_color(p: &Parts, button: Button) -> Color {
    use swiftly_design::tokens_generated::color as tok;
    let over = p.hover == Some(button);
    let down = over && p.pressed == Some(button);
    if button == Button::Close && over {
        let red = if p.look == Look::Windows {
            WIN_CLOSE
        } else {
            BREEZE_CLOSE
        };
        return if down { Color { a: 0.85, ..red } } else { red };
    }
    match (over, down, p.look) {
        (_, true, _) => color(tok::SURFACE_FOCUS),
        (true, _, _) => color(tok::SURFACE_SELECTED),
        (_, _, Look::Adwaita) => color(tok::SURFACE_HOVER),
        _ => Color::new(0.0, 0.0, 0.0, 0.0),
    }
}

fn glyph_name(p: &Parts, b: Button) -> (&'static str, f32) {
    let (name, size) = match b {
        Button::Minimize => ("minus", 17.0),
        Button::Maximize if p.maximized => ("copy", 12.0),
        Button::Maximize => ("square", 13.0),
        Button::Close => ("x", 20.0),
    };
    let k = if p.look == Look::Windows {
        WIN_GLYPH
    } else {
        ROUND_GLYPH
    } / WIN_GLYPH;
    (name, size * k)
}

fn view(p: &Parts, env: &Env, cx: &Cx, icons: &swiftly_ui::icons::Icons) -> Node {
    let _ = (env, cx);
    let cells: Vec<Node> = ORDER
        .iter()
        .map(|&b| {
            let (name, size) = glyph_name(p, b);
            let glyph = icons.node(name, size, true, glyph_color(p, b));
            let disc = if p.look == Look::Windows {
                Node::rect(disc_color(p, b), 0.0).frame(
                    Some(WIN_CELL),
                    Some(HEIGHT),
                    Alignment::CENTER,
                )
            } else {
                Node::rect(disc_color(p, b), ROUND_DIAMETER / 2.0).frame(
                    Some(ROUND_DIAMETER),
                    Some(ROUND_DIAMETER),
                    Alignment::CENTER,
                )
            };
            Node::zstack(Alignment::CENTER, vec![disc, glyph]).frame(
                Some(p.look.cell()),
                Some(HEIGHT),
                Alignment::CENTER,
            )
        })
        .collect();
    let row = Node::hstack(Align::Center, Some(0.0), cells);
    let strip = Node::hstack(
        Align::Center,
        Some(0.0),
        vec![Node::spacer(), row, Node::fixed(p.look.edge(), 0.0)],
    );
    strip
        .frame(Some(p.width), Some(HEIGHT), Alignment::CENTER)
        .background(Node::rect(p.tint, 0.0), Alignment::CENTER)
}

/// The strip: state, hit test and picture.
pub struct WindowStrip {
    ui: Ui<Parts>,
    parts: Parts,
    scale: f32,
    /// The button a press began on (it fires on release over the same button).
    press: Option<Button>,
    /// When the bare strip was last pressed (double click).
    last_bare: Option<f64>,
    /// A press began on the bare strip (nothing to fire on release).
    bare_press: bool,
}

impl WindowStrip {
    /// A strip `width` logical pixels wide at `scale` device pixels per logical pixel.
    pub fn new(look: Look, width: f32, scale: f32, cx: Cx) -> WindowStrip {
        let env = Env::new(
            swiftly_layout::Size::new(width, HEIGHT),
            scale,
            swiftly_ui::Idiom::Desktop,
        );
        let icons = swiftly_ui::icons::Icons::new(&cx, scale);
        let parts = Parts {
            look,
            hover: None,
            pressed: None,
            maximized: false,
            active: true,
            width,
            tint: GROUND,
        };
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons),
            parts,
            env,
            cx,
        );
        WindowStrip {
            ui,
            parts,
            scale,
            press: None,
            last_bare: None,
            bare_press: false,
        }
    }

    /// The strip's width or scale changed, or the system's wish for less motion.
    pub fn resize(&mut self, width: f32, scale: f32, reduce_motion: bool) {
        self.scale = scale;
        self.parts.width = width;
        let mut env = Env::new(
            swiftly_layout::Size::new(width, HEIGHT),
            scale,
            swiftly_ui::Idiom::Desktop,
        );
        env.reduce_motion = reduce_motion;
        self.ui.set_env(env);
        self.ui.set_parts(self.parts);
    }

    /// The strip's ground colour of this frame (the sidebar's, or the blend towards the profile's).
    pub fn set_tint(&mut self, tint: Color) {
        self.parts.tint = tint;
    }

    /// The device pixel height of the strip.
    pub fn height_px(scale: f32) -> u32 {
        (HEIGHT * scale).round().max(1.0) as u32
    }

    /// Whether the window is maximised and whether it has the focus.
    pub fn set_window_state(&mut self, maximized: bool, active: bool) {
        self.parts.maximized = maximized;
        self.parts.active = active;
    }

    fn at(&self, px: (f32, f32)) -> Option<Button> {
        hit(
            self.parts.look,
            self.parts.width,
            px.0 / self.scale,
            px.1 / self.scale,
        )
    }

    /// The pointer is at `px` (device pixels in the strip).
    pub fn pointer(&mut self, px: (f32, f32)) {
        self.parts.hover = self.at(px);
    }

    /// The pointer left the strip.
    pub fn leave(&mut self) {
        self.parts.hover = None;
        if self.press.is_none() {
            self.parts.pressed = None;
        }
    }

    /// The primary button went down in the strip at `px`. Returns the window action it asks for at once.
    pub fn press(&mut self, px: (f32, f32), now: f64) -> Option<WinAction> {
        self.parts.hover = self.at(px);
        match self.parts.hover {
            Some(b) => {
                self.press = Some(b);
                self.parts.pressed = Some(b);
                self.bare_press = false;
                None
            }
            None => {
                self.bare_press = true;
                let double = self
                    .last_bare
                    .is_some_and(|t| now >= t && now - t <= DOUBLE_CLICK_MS);
                if double {
                    self.last_bare = None;
                    Some(WinAction::ToggleMaximize)
                } else {
                    self.last_bare = Some(now);
                    Some(WinAction::MoveWindow)
                }
            }
        }
    }

    /// The primary button went up at `px`: fires the button the press began on when the pointer is still on it.
    pub fn release(&mut self, px: (f32, f32)) -> Option<WinAction> {
        self.bare_press = false;
        let began = self.press.take();
        self.parts.pressed = None;
        self.parts.hover = self.at(px);
        let b = began.filter(|b| self.parts.hover == Some(*b))?;
        Some(match b {
            Button::Minimize => WinAction::Minimize,
            Button::Maximize => WinAction::ToggleMaximize,
            Button::Close => WinAction::Close,
        })
    }

    /// Whether a press that began in the strip is still held.
    pub fn holding(&self) -> bool {
        self.press.is_some() || self.bare_press
    }

    /// Forgets an open press (the system took the mouse for a window move).
    pub fn cancel(&mut self) {
        self.press = None;
        self.bare_press = false;
        self.parts.pressed = None;
    }

    /// The hovered button (tests, cursor).
    pub fn hovered(&self) -> Option<Button> {
        self.parts.hover
    }

    /// The strip's picture at `now`, in the points of a surface drawn at `shell_scale`.
    pub fn frame(&mut self, now: f64, shell_scale: f32) -> DrawList {
        self.ui.set_parts(self.parts);
        let mut list = self.ui.frame(now);
        list.rebase_scale(shell_scale);
        list
    }

    /// Whether the strip animates (a hover fade).
    pub fn needs_frame(&self) -> bool {
        self.ui.needs_frame()
    }

    /// The accessibility nodes of the three buttons.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cells_are_46_wide_at_the_right_edge_and_close_is_last() {
        let c = cell_rect(Look::Windows, 1000.0, Button::Close);
        assert_eq!(c, [954.0, 0.0, 46.0, HEIGHT]);
        let m = cell_rect(Look::Windows, 1000.0, Button::Minimize);
        assert_eq!(m[0], 862.0);
    }

    #[test]
    fn a_point_finds_its_button_and_the_bare_strip_has_none() {
        assert_eq!(hit(Look::Windows, 1000.0, 990.0, 10.0), Some(Button::Close));
        assert_eq!(
            hit(Look::Windows, 1000.0, 930.0, 10.0),
            Some(Button::Maximize)
        );
        assert_eq!(hit(Look::Windows, 1000.0, 500.0, 10.0), None);
        assert_eq!(hit(Look::Windows, 1000.0, 990.0, HEIGHT), None);
        assert_eq!(hit(Look::Breeze, 1000.0, 990.0, 5.0), Some(Button::Close));
        assert_eq!(hit(Look::Breeze, 1000.0, 997.0, 5.0), None);
    }

    fn strip() -> WindowStrip {
        WindowStrip::new(Look::Windows, 1000.0, 1.0, Cx::deterministic())
    }

    #[test]
    fn a_click_fires_on_release_over_the_same_button_only() {
        let mut s = strip();
        assert_eq!(s.press((990.0, 10.0), 0.0), None);
        assert_eq!(s.release((990.0, 10.0)), Some(WinAction::Close));
        s.press((990.0, 10.0), 10.0);
        assert_eq!(s.release((500.0, 10.0)), None);
        s.press((870.0, 10.0), 20.0);
        assert_eq!(s.release((870.0, 10.0)), Some(WinAction::Minimize));
    }

    #[test]
    fn the_bare_strip_moves_the_window_and_a_double_click_maximises() {
        let mut s = strip();
        assert_eq!(s.press((300.0, 10.0), 100.0), Some(WinAction::MoveWindow));
        s.release((300.0, 10.0));
        assert_eq!(
            s.press((300.0, 10.0), 300.0),
            Some(WinAction::ToggleMaximize)
        );
        s.release((300.0, 10.0));
        assert_eq!(s.press((300.0, 10.0), 400.0), Some(WinAction::MoveWindow));
        s.release((300.0, 10.0));
        assert_eq!(s.press((300.0, 10.0), 1200.0), Some(WinAction::MoveWindow));
    }

    #[test]
    fn edges_and_corners_are_found_and_the_inside_is_none() {
        assert_eq!(resize_edge(500.0, 300.0, 1000.0, 600.0), None);
        assert_eq!(resize_edge(2.0, 300.0, 1000.0, 600.0), Some(Edge::West));
        assert_eq!(resize_edge(998.0, 300.0, 1000.0, 600.0), Some(Edge::East));
        assert_eq!(resize_edge(500.0, 1.0, 1000.0, 600.0), Some(Edge::North));
        assert_eq!(resize_edge(500.0, 598.0, 1000.0, 600.0), Some(Edge::South));
        assert_eq!(resize_edge(2.0, 3.0, 1000.0, 600.0), Some(Edge::NorthWest));
        assert_eq!(
            resize_edge(998.0, 598.0, 1000.0, 600.0),
            Some(Edge::SouthEast)
        );
        assert_eq!(
            resize_edge(990.0, 2.0, 1000.0, 600.0),
            Some(Edge::NorthEast)
        );
        assert_eq!(
            resize_edge(3.0, 590.0, 1000.0, 600.0),
            Some(Edge::SouthWest)
        );
    }

    #[test]
    fn the_strip_draws_something_and_scales_with_the_surface() {
        let mut s = strip();
        let list = s.frame(0.0, 1.0);
        assert!(!list.quads().is_empty());
        assert_eq!(WindowStrip::height_px(1.5), 45);
    }
}
