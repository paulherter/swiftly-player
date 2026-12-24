//! The mini player of another device's playback (`ElsewhereMini`, `SwiftlyMiniPlayer`): a glass capsule at the bottom
//! centre of the content with the cover, the title over the device it plays on, and play or pause for that device. It
//! rises from the bottom edge while it fades in and goes back down the same way; under Reduce Motion it only fades.

use crate::detail_screen::{fill_frame, ins};
use swiftly_design::look_generated::{GlassRecipe, glass_colour};
use swiftly_design::tokens_generated::{color, touch};
use swiftly_layout::{Align, Alignment, EdgeInsets};
use swiftly_render::{Color, DrawList};
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::{color, press_veil, shared_glass};
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, ImageId, Node, Paint, PressStyle, Ui, UiEvent, feel};

/// `size.mini-player`.
const HEIGHT: f32 = 48.0;
/// The widest the capsule gets where no tab bar stands under it (`Style.swift`).
const MAX_W: f32 = 560.0;
/// `space.float-gap` and the 12 points a layout without a tab bar adds.
const BELOW: f32 = 8.0 + 12.0;
/// What it takes of the foot of a page (`elsewhereMiniRoom`).
pub const ROOM: f32 = HEIGHT + BELOW;
/// `size.mini-cover-wide`, `size.mini-cover`.
const COVER: (f32, f32) = (57.0, 32.0);
/// The space around the cover; its corner is concentric to the capsule's.
const INNER: f32 = touch::SPACE_SM;
/// `size.mini-button`, `size.mini-glyph`, `size.mini-meta-glyph`.
const BUTTON: f32 = 40.0;
const GLYPH: f32 = 20.0;
const META_GLYPH: f32 = 13.0;
/// The hairline of the edge (`SwiftlyPartsTheme.rowHairline`).
const EDGE: f32 = 1.0;
/// The mini player's own glass (`MiniGlass`): lighter than the buttons' and flat.
const GLASS: GlassRecipe = GlassRecipe {
    tint: "glass.mini",
    blur: "blur.mini-player",
    large: false,
    edge_to_edge: true,
    shadow: "shadow.glass-small",
    tv_blur_scale: None,
};

/// What plays on the other device.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    /// The session, so a command reaches the right device.
    pub session: String,
    /// The series, or the title of a film.
    pub title: String,
    /// The device's name.
    pub device: String,
    /// The glyph of the device's kind (`together_ui::device_symbol`).
    pub symbol: String,
    /// What the device last said.
    pub paused: bool,
    /// The cover, cut to [`cover_size`], and how far it has faded in.
    pub cover: Option<(ImageId, f32)>,
}

/// What a click on the capsule asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tap {
    /// Open the remote player of this session.
    Open(String),
    /// Pause (`true`) or continue the playback of this session.
    Pause(String, bool),
}

/// The state just asked for, until the device says it itself (`ElsewhereMini.asked`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Asked(Option<bool>);

impl Asked {
    /// The device's word changed: it counts again.
    fn heard(&mut self, before: bool, now: bool) {
        if before != now {
            self.0 = None;
        }
    }

    fn paused(self, said: bool) -> bool {
        self.0.unwrap_or(said)
    }
}

/// The cover's place in device pixels at `scale`.
pub fn cover_size(scale: f32) -> (u32, u32) {
    (
        (COVER.0 * scale).round() as u32,
        (COVER.1 * scale).round() as u32,
    )
}

fn capsule_width(content: f32) -> f32 {
    (content - 2.0 * touch::SPACE_PAGE).clamp(0.0, MAX_W)
}

fn line(cx: &Cx, text: &str, st: (f32, u16, f32, f32), ink: swiftly_design::Colour) -> Node {
    let (size, weight, tracking, height) = st;
    let style = swiftly_text::TextStyle {
        line_height: swiftly_text::LineHeight::Points(height),
        ..swiftly_text::TextStyle::from(swiftly_design::TextStyle {
            size,
            weight,
            tracking,
            uppercase: false,
        })
    };
    Node::text(
        cx,
        text,
        &style.onest(),
        color(ink),
        Some(1),
        swiftly_text::Align::Start,
    )
}

fn capsule(cx: &Cx, env: &Env, icons: &Icons, p: &Playing) -> Node {
    let radius = HEIGHT / 2.0;
    let width = capsule_width(env.size.w);
    let mut picture = vec![Node::rect(color(color::SURFACE_RAISED), 0.0)];
    if let Some((image, alpha)) = p.cover {
        picture.push(
            Node::image(image, COVER.0, COVER.1, 0.0).opacity(alpha, swiftly_ui::Motion::Instant),
        );
    }
    let cover = Node::zstack(Alignment::CENTER, picture)
        .frame(Some(COVER.0), Some(COVER.1), Alignment::CENTER)
        .clipped_rounded(radius - INNER);
    let taken = INNER + COVER.0 + 2.0 * touch::SPACE_MD + BUTTON + touch::SPACE_SM;
    let words = (width - taken).max(0.0);
    // `label.mini-title` over `caption.small`; text on glass is pure white.
    let white = swiftly_ui::components::ON_GLASS;
    let lines = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            line(cx, &p.title, (15.0, 600, -0.02, 18.0), white),
            Node::hstack(
                Align::Center,
                Some(touch::SPACE_SM),
                vec![
                    icons.node(&p.symbol, META_GLYPH, true, color(white)),
                    line(cx, &p.device, (13.0, 400, 0.09, 16.0), white),
                ],
            ),
        ],
    )
    .frame(Some(words), None, Alignment::LEADING);
    let glyph = if p.paused { "play.fill" } else { "pause.fill" };
    let mut said = A11yNode::new("", Role::Button, swiftly_l10n::tr("Wiedergabe"));
    said.value = Some(if p.paused {
        swiftly_l10n::t("Pause")
    } else {
        swiftly_l10n::t("Läuft")
    });
    let button = icons
        .node(glyph, GLYPH, false, color(white))
        .frame(Some(BUTTON), Some(BUTTON), Alignment::CENTER)
        .a11y(said)
        .key("mini-toggle")
        .on_tap(Action::from("mini-toggle"))
        .press_style(PressStyle::None);
    let edge = glass_colour::MINI_EDGE;
    let ground = shared_glass(&GLASS, radius)
        .overlay(
            press_veil(glass_colour::PLAYER_PRESSED.alpha as f32, radius),
            Alignment::CENTER,
        )
        .overlay(
            Node::flexible().paint(Paint::Stroke {
                color: Color::new(1.0, 1.0, 1.0, edge.alpha as f32),
                width: EDGE,
                radius,
            }),
            Alignment::CENTER,
        );
    Node::hstack(
        Align::Center,
        Some(touch::SPACE_MD),
        vec![cover, lines, button],
    )
    .padding(ins(0.0, INNER, 0.0, touch::SPACE_SM))
    .frame(Some(width), Some(HEIGHT), Alignment::LEADING)
    .background(ground, Alignment::CENTER)
    .a11y_label(Role::Button, format!("{}, {}", p.title, p.device))
    .key("mini")
    .on_tap(Action::from("mini"))
    .press_style(PressStyle::Button)
}

fn view(cx: &Cx, env: &Env, icons: &Icons, p: Option<&Playing>) -> Node {
    let kids = p
        .map(|p| {
            // `.move(edge: .bottom)` with the fade, in and out: its whole height with the air under it.
            capsule(cx, env, icons, p)
                .padding(EdgeInsets {
                    top: 0.0,
                    leading: 0.0,
                    bottom: BELOW,
                    trailing: 0.0,
                })
                .offset(0.0, 0.0, feel::reveal())
                .appear_offset(0.0, HEIGHT + BELOW)
                .exit_offset(0.0, HEIGHT + BELOW)
                .appear_from(1.0, 0.0)
                .exit_to(1.0, 0.0)
                .key("mini-layer")
        })
        .into_iter()
        .collect();
    fill_frame(Node::zstack(Alignment::BOTTOM, kids), Alignment::BOTTOM)
}

/// The capsule over the pages: it is told what plays elsewhere and says what a click asked for.
pub struct MiniPlayer {
    ui: Ui<Option<Playing>>,
    playing: Option<Playing>,
    asked: Asked,
}

impl MiniPlayer {
    /// A capsule for a content area of `env`.
    pub fn new(env: Env, cx: Cx) -> MiniPlayer {
        let icons = Icons::new(&cx, env.scale);
        let ui = Ui::new(
            move |p: &Option<Playing>, env: &Env, cx: &Cx| view(cx, env, &icons, p.as_ref()),
            None,
            env,
            cx,
        );
        MiniPlayer {
            ui,
            playing: None,
            asked: Asked::default(),
        }
    }

    /// A new content size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// What plays on another device now; `None` lets the capsule go.
    pub fn set(&mut self, playing: Option<Playing>) {
        match (&self.playing, &playing) {
            (Some(a), Some(b)) if a.session == b.session => self.asked.heard(a.paused, b.paused),
            _ => self.asked = Asked::default(),
        }
        self.playing = playing;
        self.publish();
    }

    /// The device did not take the command: the button shows its own state again.
    pub fn refused(&mut self) {
        self.asked = Asked::default();
        self.publish();
    }

    fn publish(&mut self) {
        let asked = self.asked;
        self.ui.set_parts(self.playing.clone().map(|mut p| {
            p.paused = asked.paused(p.paused);
            p
        }));
    }

    /// Whether `(x, y)` (content points) is on the capsule: it keeps the click from the page.
    pub fn hits(&self, x: f32, y: f32) -> bool {
        self.playing.is_some()
            && self
                .ui
                .frame_of("mini")
                .is_some_and(|f| x >= f[0] && x <= f[0] + f[2] && y >= f[1] && y <= f[1] + f[3])
    }

    /// The pointer goes down on the capsule.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_down(x, y, now);
    }

    /// The pointer moves while it is held.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_move(x, y, now);
    }

    /// The pointer is let go: what the click asked for. A new state of the button shows at once.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) -> Option<Tap> {
        self.ui.touch_up(x, y, now);
        let mut tap = None;
        for event in self.ui.take_events() {
            let (UiEvent::Tap(action), Some(p)) = (event, &self.playing) else {
                continue;
            };
            if action == Action::from("mini-toggle") {
                let pause = !self.asked.paused(p.paused);
                self.asked = Asked(Some(pause));
                tap = Some(Tap::Pause(p.session.clone(), pause));
            } else if action == Action::from("mini") {
                tap = Some(Tap::Open(p.session.clone()));
            }
        }
        self.publish();
        tap
    }

    /// The press is taken back: nothing is asked for.
    pub fn touch_cancel(&mut self, now: f64) {
        self.ui.touch_cancel(now);
    }

    /// The capsule's part of the page's reading list.
    pub fn a11y_nodes(&self) -> Vec<A11yNode> {
        self.ui.a11y_nodes()
    }

    /// Whether a frame is wanted without a new event.
    pub fn wants_frame(&self) -> bool {
        self.ui.needs_frame()
    }

    /// Where the capsule stands, in content points.
    pub fn rect(&self) -> Option<[f32; 4]> {
        self.playing.as_ref().and_then(|_| self.ui.frame_of("mini"))
    }

    /// The capsule over the content at `now`, and whether it still wants frames.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        let list = self.ui.frame(now);
        (list, self.ui.needs_frame())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_ui::Idiom;

    fn playing(paused: bool) -> Playing {
        Playing {
            session: "s".into(),
            title: "Severance".into(),
            device: "Wohnzimmer".into(),
            symbol: "television".into(),
            paused,
            cover: None,
        }
    }

    fn mini() -> MiniPlayer {
        let size = swiftly_layout::Size::new(1000.0, 800.0);
        MiniPlayer::new(Env::new(size, 2.0, Idiom::Desktop), Cx::new())
    }

    #[test]
    fn it_is_as_wide_as_the_content_up_to_its_most() {
        assert_eq!(capsule_width(1000.0), 560.0);
        assert_eq!(capsule_width(400.0), 360.0);
        assert_eq!(capsule_width(10.0), 0.0);
    }

    #[test]
    fn it_rests_at_the_bottom_centre_and_goes_when_nothing_plays() {
        let mut m = mini();
        let _ = m.frame(0.0);
        assert_eq!(m.rect(), None);
        m.set(Some(playing(false)));
        assert!(m.frame(16.0).1, "it rises");
        let _ = m.frame(2000.0);
        let r = m.rect().expect("in view");
        assert!(
            (r[0] - 220.0).abs() < 0.5 && (r[1] - 732.0).abs() < 0.5,
            "{r:?}"
        );
        m.set(None);
        assert!(!m.hits(500.0, 750.0), "no click while it goes");
    }

    #[test]
    fn the_button_shows_what_was_asked_until_the_device_says_it() {
        let mut m = mini();
        m.set(Some(playing(false)));
        let _ = m.frame(0.0);
        let _ = m.frame(2000.0);
        let (x, y) = (760.0, 756.0);
        m.touch_down(x, y, 2010.0);
        assert_eq!(m.touch_up(x, y, 2050.0), Some(Tap::Pause("s".into(), true)));
        m.set(Some(playing(false)));
        assert!(m.asked.paused(false), "an old answer changes nothing");
        m.set(Some(playing(true)));
        assert_eq!(m.asked, Asked(None));
        m.touch_down(400.0, y, 3000.0);
        assert_eq!(m.touch_up(400.0, y, 3040.0), Some(Tap::Open("s".into())));
    }
}
