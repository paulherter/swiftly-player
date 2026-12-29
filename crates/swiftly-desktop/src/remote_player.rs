//! The player of another device's playback (`RemotePlayerScreen`): the title's cover, the device it runs on, and the
//! transport and the timeline that steer that device; "Hier weiterschauen" brings it here. It covers the whole window: it
//! comes up from the bottom edge and goes back down; under Reduce Motion it only fades.

use crate::detail_screen::{fill_frame, ins, rgba, txt_onest, wide};
use crate::player_backdrop::{self, Backdrop};
use crate::player_card::{StillSource, tween};
use crate::player_glyphs::Glyphs;
use crate::player_screen::{
    PLAYER_TRACK, TRACK, TRACK_HELD, keyed, play_time, row_time, row_time_style, skip_symbol,
    track_bar,
};
use crate::player_scrub::{Bar, Scrub, Step};
use crate::together::{Elsewhere, Steer};
use std::sync::{Arc, Mutex, PoisonError};
use swiftly_design::tokens_generated::{color, touch};
use swiftly_layout::{Align, Alignment, ContentMode, FlexFrame};
use swiftly_motion::catalogue::Id;
use swiftly_render::{Color, DrawList, ShadowStyle};
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::{ON_GLASS, color};
use swiftly_ui::{Action, Cx, Env, ImageId, Motion, Node, Paint, PressStyle, Ui, UiEvent, feel};

/// `playerMenuSide`, `playerTop`: the header's and the column's margins.
const SIDE: f32 = 20.0;
const TOP: f32 = 20.0;
/// The centred column of a wide window.
const COLUMN: f32 = 520.0;
/// The cover's most height, its shape and its shadow.
const COVER_H: f32 = 420.0;
const COVER_RATIO: f32 = 2.0 / 3.0;
const COVER_SHADOW: (f32, f32, f32) = (0.45, 24.0, 12.0);
/// The dimming over the backdrop.
const DIM: f32 = 0.35;
/// `SwiftlyPlayerTheme.transport(compact)`: arrow, play, their boxes and the gap.
const SKIP: f32 = 24.0;
const PLAY: f32 = 36.0;
const SKIP_BOX: f32 = 44.0;
const PLAY_BOX: f32 = 60.0;
const TRANSPORT_GAP: f32 = 30.0;
/// The round buttons of the header.
const CIRCLE: f32 = 40.0;
const GLYPH: f32 = 20.0;
/// `SwiftlyCloseButton`: the X is drawn a little larger.
const X_OPTICAL: f32 = 1.16;
/// The time row: figures, height and the gap beside the bar.
const TIME: f32 = 13.0;
const ROW_H: f32 = 44.0;
const ROW_GAP: f32 = 14.0;
/// The room of the time over the held handle, as in the player's own preview without a picture.
const HELD_W: f32 = 80.0;
/// `space.card-gap`: the air under the button.
const BOTTOM: f32 = 32.0;

/// A picture of the title, cut to one size and kept in one region of the image page that every title writes again.
pub(crate) struct Cover {
    source: StillSource,
    name: &'static str,
    size: (u32, u32),
    fetch: Arc<Mutex<Fetch>>,
    shown: Option<(ImageId, f64)>,
}

enum Fetch {
    Idle,
    Loading,
    Ready(swiftly_images::decode::Decoded),
    Done,
}

impl Cover {
    /// `size` are device pixels; nothing is fetched before the first [`poll`](Self::poll).
    pub(crate) fn new(source: StillSource, name: &'static str, size: (u32, u32)) -> Cover {
        Cover {
            source,
            name,
            size,
            fetch: Arc::new(Mutex::new(Fetch::Idle)),
            shown: None,
        }
    }

    /// The picture and its opacity at `now` (ms); the first call starts the fetch.
    pub(crate) fn poll(&mut self, cx: &Cx, now: f64, reduce: bool) -> Option<(ImageId, f32)> {
        if self.shown.is_none() {
            let mut f = self.fetch.lock().unwrap_or_else(PoisonError::into_inner);
            if matches!(*f, Fetch::Idle) {
                *f = Fetch::Loading;
                let (state, source) = (Arc::clone(&self.fetch), Arc::clone(&self.source));
                let (w, h) = self.size;
                std::thread::spawn(move || {
                    let done = source()
                        .and_then(|b| swiftly_images::decode::decode(&b, 0).ok())
                        .filter(|d| d.width > 0 && d.height > 0)
                        .map_or(Fetch::Done, |d| {
                            Fetch::Ready(crate::hub::fit_fill(&d, w, h))
                        });
                    *state.lock().unwrap_or_else(PoisonError::into_inner) = done;
                });
            } else if let Fetch::Ready(d) = &*f {
                self.shown = place(cx, self.name, d).map(|id| (id, now));
                *f = Fetch::Done;
            }
        }
        self.shown
            .map(|(id, at)| (id, tween(Id::Picture, (now - at) / 1000.0, reduce) as f32))
    }

    /// Whether the picture is on its way or still fading in.
    pub(crate) fn moving(&self, now: f64) -> bool {
        match self.shown {
            Some((_, at)) => (now - at) / 1000.0 < Id::Picture.curve().settle_seconds(),
            None => !matches!(
                *self.fetch.lock().unwrap_or_else(PoisonError::into_inner),
                Fetch::Done
            ),
        }
    }
}

/// Writes the picture into the region kept for `name` at this size.
fn place(cx: &Cx, name: &str, d: &swiftly_images::decode::Decoded) -> Option<ImageId> {
    let key = (format!("{name}-{}", d.width), d.height);
    let kept = cx.icon_cache.borrow().get(&key).copied().flatten();
    if let Some(id) = kept {
        let done = cx
            .images
            .borrow_mut()
            .rewrite_in(&id, d.width, d.height, &d.rgba);
        return done.then_some(id);
    }
    let id = cx.add_image(d.width, d.height, &d.rgba)?;
    cx.icon_cache.borrow_mut().insert(key, Some(id));
    Some(id)
}

/// The other device's clock between two of its reports, and what was just asked of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Clock {
    /// The second reported or asked for, and when (ms).
    spot: f64,
    at: f64,
    /// What the device last said, and what was asked for until it says it itself.
    said: bool,
    asked: Option<bool>,
    length: f64,
    /// Held while the pointer is on the timeline; sent on release.
    dragged: Option<f64>,
}

impl Clock {
    /// A fresh report of the device counts again.
    fn take(&mut self, e: &Elsewhere, now: f64) {
        self.spot = e.spot;
        self.at = now;
        self.said = e.paused;
        self.asked = None;
        self.length = e.length;
    }

    fn paused(&self) -> bool {
        self.asked.unwrap_or(self.said)
    }

    fn held(&self, second: f64) -> f64 {
        let most = if self.length > 0.0 {
            self.length
        } else {
            f64::INFINITY
        };
        second.clamp(0.0, most)
    }

    fn position(&self, now: f64) -> f64 {
        if let Some(d) = self.dragged {
            return d;
        }
        let run = if self.paused() {
            0.0
        } else {
            (now - self.at) / 1000.0
        };
        self.held(self.spot + run)
    }

    /// Pauses or goes on from where the clock stands; what to ask for.
    fn toggle(&mut self, now: f64) -> bool {
        let pause = !self.paused();
        self.spot = self.position(now);
        self.at = now;
        self.asked = Some(pause);
        pause
    }

    /// Goes to a second; the one to ask for.
    fn seek(&mut self, second: f64, now: f64) -> f64 {
        self.spot = self.held(second);
        self.at = now;
        self.spot
    }

    /// When the clock shows its next second.
    fn next_second(&self, now: f64) -> Option<f64> {
        let at = self.position(now);
        let over = self.length > 0.0 && at >= self.length;
        (!self.paused() && self.dragged.is_none() && !over)
            .then(|| now + ((1.0 - at.fract()) * 1000.0).max(1.0))
    }
}

/// What the page asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A step for the device of this session.
    Steer(String, Steer),
    /// Continue the playback of this session here; the page is already on its way out.
    Here(String),
}

/// What the page draws.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    title: String,
    device: String,
    symbol: &'static str,
    /// Whole seconds, so the picture changes once a second.
    at: f64,
    length: f64,
    paused: bool,
    held: bool,
    jumps: (i64, i64),
    fullscreen: bool,
    ground: Option<(ImageId, f32)>,
    cover: Option<(ImageId, f32)>,
}

fn circle(g: &Glyphs, glyph: &'static str, key: &str, name: &str, tip: String) -> Node {
    let optical = if glyph == "x" { X_OPTICAL } else { 1.0 };
    g.node(glyph, GLYPH * optical, color(ON_GLASS))
        .frame(Some(CIRCLE), Some(CIRCLE), Alignment::CENTER)
        .background(crate::desk::button_glass(CIRCLE), Alignment::CENTER)
        .tooltip(tip)
        .key(key)
        .a11y_label(Role::Button, name)
        .on_tap(Action::from(key))
}

fn style(size: f32, weight: u16, tracking: f32) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking,
        uppercase: false,
    }
}

fn header(cx: &Cx, g: &Glyphs, s: &Shown) -> Node {
    let runs_on = swiftly_l10n::t_args("Läuft auf „%@“", &[s.device.clone().into()]);
    let words = Node::vstack(
        Align::Start,
        Some(2.0),
        vec![
            txt_onest(
                cx,
                &s.title,
                style(20.0, 600, 0.0),
                color::TEXT_PRIMARY,
                Some(1),
            ),
            Node::hstack(
                Align::Center,
                Some(touch::SPACE_SM),
                vec![
                    g.icons()
                        .node(s.symbol, 13.0, true, color(color::TEXT_SECONDARY))
                        .a11y_hidden(),
                    txt_onest(
                        cx,
                        &runs_on,
                        style(13.0, 400, 0.0),
                        color::TEXT_SECONDARY,
                        Some(1),
                    ),
                ],
            ),
        ],
    );
    let (glyph, full) = if s.fullscreen {
        ("collapse", swiftly_l10n::tr("Vollbild verlassen"))
    } else {
        ("expand", swiftly_l10n::tr("Vollbild"))
    };
    let close = swiftly_l10n::tr("Player schließen");
    let buttons = Node::hstack(
        Align::Center,
        Some(touch::SPACE_SM),
        vec![
            // No key beside the name: the page has no shortcut for it.
            circle(g, glyph, "remote-full", full, full.to_owned()),
            circle(g, "x", "remote-close", close, keyed(close, "esc")),
        ],
    );
    wide(
        Node::hstack(
            Align::Start,
            Some(touch::SPACE_LG),
            vec![words, Node::rest(), buttons],
        ),
        Alignment::LEADING,
    )
    .padding(ins(TOP, SIDE, 0.0, SIDE))
}

/// The cover, as large as the column leaves it; a plain surface until the picture is there.
fn cover(s: &Shown) -> Node {
    let (alpha, blur, dy) = COVER_SHADOW;
    let radius = swiftly_ui::corner::AREA;
    // The shadow first: painted after the fill it would lie on it.
    let mut kids = vec![
        Node::flexible()
            .paint(Paint::Shadow {
                style: ShadowStyle {
                    color: Color::new(0.0, 0.0, 0.0, alpha),
                    dx: 0.0,
                    dy,
                    blur,
                    spread: 0.0,
                },
                radius,
            })
            .paint(Paint::Fill {
                color: color(color::SURFACE_RAISED),
                radius,
            }),
    ];
    if let Some((image, alpha)) = s.cover {
        kids.push(
            Node::flexible()
                .paint(Paint::Image {
                    image,
                    tint: Color::WHITE,
                    radius,
                    dither: false,
                })
                .opacity(alpha, Motion::Instant),
        );
    }
    Node::zstack(Alignment::CENTER, kids)
        .aspect_ratio(Some(COVER_RATIO), ContentMode::Fit)
        .flex_frame(FlexFrame {
            max_h: Some(COVER_H),
            align: Some(Alignment::CENTER),
            ..FlexFrame::default()
        })
        .padding(ins(0.0, SIDE, 0.0, SIDE))
        .a11y_hidden()
}

fn transport(cx: &Cx, g: &Glyphs, s: &Shown) -> Node {
    let button = |n: Node, side: f32, key: &str, name: String| {
        n.frame(Some(side), Some(side), Alignment::CENTER)
            .key(key)
            .a11y_label(Role::Button, name)
            .on_tap(Action::from(key))
    };
    let (back, forward) = s.jumps;
    let glyph = if s.paused { "play" } else { "pause" };
    let toggle = if s.paused {
        swiftly_l10n::tr("Abspielen")
    } else {
        swiftly_l10n::tr("Anhalten")
    };
    Node::hstack(
        Align::Center,
        Some(TRANSPORT_GAP),
        vec![
            button(
                skip_symbol(cx, g, false, back, SKIP, 1.0),
                SKIP_BOX,
                "remote-back",
                swiftly_l10n::plural("%lld Sekunden zurück", back, &[]),
            ),
            button(
                crate::glyph_swap::replace(
                    g.node(glyph, PLAY, color(color::TEXT_PRIMARY)),
                    !s.paused,
                ),
                PLAY_BOX,
                "remote-toggle",
                toggle.to_owned(),
            ),
            button(
                skip_symbol(cx, g, true, forward, SKIP, 1.0),
                SKIP_BOX,
                "remote-forward",
                swiftly_l10n::plural("%lld Sekunden vor", forward, &[]),
            ),
        ],
    )
}

/// Elapsed, the bar in one piece, and the time left; `w` is the row's width.
fn time_row(cx: &Cx, s: &Shown, w: f32) -> Node {
    let word = |t: &str| {
        let one_line = swiftly_layout::Proposal::NIL;
        let width = cx
            .measure_text(t, &row_time_style(TIME), Some(1), one_line)
            .w
            .ceil();
        let n = row_time(cx, TIME, t).frame(Some(width), None, Alignment::CENTER);
        (n, width)
    };
    let (left, left_w) = word(&play_time(s.at));
    let rest = format!("\u{2212}{}", play_time((s.length - s.at).max(0.0)));
    let (right, right_w) = word(&rest);
    let bar_w = (w - left_w - right_w - 2.0 * ROW_GAP).max(0.0);
    let share = if s.length > 0.0 {
        (s.at / s.length).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let high = if s.held { TRACK_HELD } else { TRACK };
    let mut bar = Node::zstack(
        Alignment::LEADING,
        vec![
            track_bar(bar_w, high, Color::new(1.0, 1.0, 1.0, PLAYER_TRACK)),
            track_bar(bar_w * share, high, color(color::TEXT_PRIMARY)),
        ],
    )
    .frame(Some(bar_w), Some(ROW_H), Alignment::LEADING)
    .key("remote-bar");
    if s.held {
        let x = (bar_w * share - HELD_W / 2.0).clamp(0.0, (bar_w - HELD_W).max(0.0));
        // On its own surface like there (`playerLabelSurface`): no scrim lies under it.
        let time = row_time(cx, TIME, &play_time(s.at))
            .padding(ins(3.0, touch::SPACE_SM, 3.0, touch::SPACE_SM))
            .background(
                Node::rect(rgba(color::SURFACE_BASE, 0.82), 20.0),
                Alignment::CENTER,
            )
            .frame(Some(HELD_W), None, Alignment::CENTER)
            .padding(ins(0.0, x, ROW_H + 0.5, 0.0));
        bar = bar.overlay(time, Alignment::BOTTOM_LEADING);
    }
    let bar = bar.a11y(
        A11yNode::new(
            "remote-bar",
            Role::Slider,
            swiftly_l10n::tr("Abspielstelle"),
        )
        .with_range(s.at, 0.0, s.length.max(1.0))
        .with_value(play_time(s.at)),
    );
    Node::hstack(Align::Center, Some(ROW_GAP), vec![left, bar, right])
}

fn footer(cx: &Cx, g: &Glyphs, s: &Shown, w: f32) -> Node {
    let here = swiftly_l10n::tr("Hier weiterschauen");
    let label = Node::hstack(
        Align::Center,
        Some(touch::SPACE_SM),
        vec![
            g.icons()
                .node(
                    "device-mobile",
                    17.0,
                    true,
                    color(crate::look_glow::on_accent()),
                )
                .a11y_hidden(),
            txt_onest(
                cx,
                here,
                style(17.0, 600, 0.15),
                crate::look_glow::on_accent(),
                Some(1),
            ),
        ],
    );
    let button = label
        .frame(Some(w), Some(touch::SIZE_PRIMARY_HEIGHT), Alignment::CENTER)
        .background(
            Node::rect(Color::WHITE, touch::RADIUS_BUTTON),
            Alignment::CENTER,
        )
        .key("remote-here")
        .a11y_label(Role::Button, here)
        .on_tap(Action::from("remote-here"))
        .hover_surface(rgba(color::SURFACE_BASE, 0.10), touch::RADIUS_BUTTON)
        .press_style(PressStyle::Primary);
    Node::vstack(
        Align::Start,
        Some(touch::SPACE_XL),
        vec![time_row(cx, s, w), button],
    )
    .padding(ins(0.0, SIDE, BOTTOM, SIDE))
}

fn view(cx: &Cx, env: &Env, g: &Glyphs, shown: Option<&Shown>) -> Node {
    let (w, h) = (env.size.w, env.size.h);
    let Some(s) = shown else {
        return fill_frame(
            Node::zstack(Alignment::TOP_LEADING, Vec::new()),
            Alignment::TOP,
        );
    };
    let column = COLUMN.min(w);
    // The cover takes what the fixed parts leave, the air around it the rest.
    let air = || Node::spacer_min(0.0).layout_priority(-1.0);
    let body = Node::vstack(
        Align::Center,
        Some(0.0),
        vec![
            header(cx, g, s),
            air(),
            cover(s),
            air(),
            transport(cx, g, s),
            air(),
            footer(cx, g, s, (column - 2.0 * SIDE).max(0.0)).frame(
                Some(column),
                None,
                Alignment::CENTER,
            ),
        ],
    )
    .frame(Some(w), Some(h), Alignment::TOP);
    let mut layers = vec![Node::rect(color(color::SURFACE_BASE), 0.0)];
    if let Some((image, alpha)) = s.ground {
        layers.push(player_backdrop::node(image, alpha, w, h));
    }
    layers.push(Node::rect(Color::new(0.0, 0.0, 0.0, DIM), 0.0));
    layers.push(body);
    // The system's cover: the whole window up from its bottom edge and down again.
    let faded = if env.reduce_motion { 0.0 } else { 1.0 };
    let page = Node::zstack(Alignment::TOP_LEADING, layers)
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .offset(0.0, 0.0, feel::of(Id::Default))
        .appear_offset(0.0, h)
        .exit_offset(0.0, h)
        .appear_from(1.0, faded)
        .exit_to(1.0, faded)
        .key("remote-page");
    fill_frame(
        Node::zstack(Alignment::TOP_LEADING, vec![page]),
        Alignment::TOP_LEADING,
    )
}

/// The page over the window: it is told what the device says and says what a click asked for.
pub struct RemotePlayer {
    ui: Ui<Option<Shown>>,
    cx: Cx,
    playing: Option<Elsewhere>,
    clock: Clock,
    /// How many session lists the server had answered when the session was last among them.
    answers: u64,
    jumps: (i64, i64),
    fullscreen: bool,
    wants_fullscreen: bool,
    ground: Option<Backdrop>,
    cover: Option<Cover>,
    scrub: Option<Scrub>,
    acts: Vec<Act>,
    now: f64,
}

impl RemotePlayer {
    /// The page for a window of `env`; closed.
    pub fn new(env: Env, cx: Cx) -> RemotePlayer {
        let glyphs = Glyphs::new(&cx, env.scale);
        let ui = Ui::new(
            move |s: &Option<Shown>, env: &Env, cx: &Cx| view(cx, env, &glyphs, s.as_ref()),
            None,
            env,
            cx.clone(),
        );
        RemotePlayer {
            ui,
            cx,
            playing: None,
            clock: Clock::default(),
            answers: 0,
            jumps: (10, 10),
            fullscreen: false,
            wants_fullscreen: false,
            ground: None,
            cover: None,
            scrub: None,
            acts: Vec::new(),
            now: 0.0,
        }
    }

    /// A new window size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// Whether the window is fullscreen, for the button's picture.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
    }

    /// The page asked the window to toggle fullscreen (read once).
    pub fn take_fullscreen_request(&mut self) -> bool {
        std::mem::take(&mut self.wants_fullscreen)
    }

    /// Whether the page takes the clicks and keys.
    pub fn open(&self) -> bool {
        self.playing.is_some()
    }

    /// Opens the page for a playback; `jumps` are the seconds of the two arrows, `ground` and `cover` its pictures.
    pub fn show(
        &mut self,
        e: Elsewhere,
        jumps: (i64, i64),
        ground: Option<StillSource>,
        cover: Option<StillSource>,
        now: f64,
    ) {
        let k = self.ui.env().scale;
        let size = (
            (COVER_H * COVER_RATIO * k).round() as u32,
            (COVER_H * k).round() as u32,
        );
        self.clock = Clock::default();
        self.clock.take(&e, now);
        self.jumps = jumps;
        self.ground = ground.map(Backdrop::new);
        self.cover = cover.map(|s| Cover::new(s, "remote-cover", size));
        self.scrub = None;
        self.answers = u64::MAX;
        self.playing = Some(e);
    }

    /// Lets the page go.
    pub fn close(&mut self) {
        self.playing = None;
        self.scrub = None;
        self.ui.dismiss_tooltip();
    }

    /// What plays on the other devices after `answers` lists of the server. A session that is gone from a newer list has
    /// ended: the page closes. A list that never came says nothing.
    pub fn heard(&mut self, list: &[Elsewhere], answers: u64, now: f64) {
        let Some(shown) = &self.playing else { return };
        match list.iter().find(|e| e.session == shown.session) {
            Some(fresh) => {
                self.answers = answers;
                if fresh != shown {
                    self.clock.take(fresh, now);
                    self.playing = Some(fresh.clone());
                }
            }
            None if answers > self.answers => self.close(),
            None => {
                if self.answers == u64::MAX {
                    self.answers = answers;
                }
            }
        }
    }

    /// The device did not take the pause: the button shows its own state again.
    pub fn refused(&mut self, session: &str) {
        if self.playing.as_ref().is_some_and(|e| e.session == session) {
            self.clock.asked = None;
        }
    }

    /// What the clicks asked for since the last call.
    pub fn take_acts(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.acts)
    }

    fn bar(&self) -> Option<([f32; 4], Bar)> {
        let f = self.ui.frame_of("remote-bar")?;
        Some((
            f,
            Bar::new(f[2], self.clock.length.max(1.0), Vec::new(), &[]),
        ))
    }

    fn seek(&mut self, second: f64, now: f64) {
        let Some(session) = self.playing.as_ref().map(|e| e.session.clone()) else {
            return;
        };
        let to = self.clock.seek(second, now);
        self.acts.push(Act::Steer(session, Steer::Seek(to)));
    }

    /// The pointer goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        let on_bar = self
            .bar()
            .is_some_and(|(f, _)| x >= f[0] && x <= f[0] + f[2] && y >= f[1] && y <= f[1] + f[3]);
        if on_bar {
            self.scrub = Some(Scrub::down(x, y));
        } else {
            self.ui.touch_down(x, y, now);
        }
    }

    /// The pointer moves while it is held.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        let Some(mut scrub) = self.scrub else {
            self.ui.touch_move(x, y, now);
            return;
        };
        if let Some((_, bar)) = self.bar() {
            match scrub.moved(x, y, self.clock.position(now), &bar) {
                Step::Begin(to) | Step::Move(to) => self.clock.dragged = Some(to),
                Step::None => {}
            }
        }
        self.scrub = Some(scrub);
    }

    /// The pointer is let go: the clicked button acts, a dragged handle seeks.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        if let Some(scrub) = self.scrub.take() {
            let to = self.bar().and_then(|(f, bar)| scrub.up(x, f[0], &bar));
            self.clock.dragged = None;
            if let Some(to) = to {
                self.seek(to, now);
            }
            return;
        }
        self.ui.touch_up(x, y, now);
        for event in self.ui.take_events() {
            let UiEvent::Tap(action) = event else {
                continue;
            };
            self.tapped(&action, now);
        }
    }

    fn tapped(&mut self, action: &Action, now: f64) {
        let Some(session) = self.playing.as_ref().map(|e| e.session.clone()) else {
            return;
        };
        let is = |key: &str| *action == Action::from(key);
        if is("remote-close") {
            self.close();
        } else if is("remote-full") {
            self.wants_fullscreen = true;
        } else if is("remote-back") {
            self.seek(self.clock.position(now) - self.jumps.0 as f64, now);
        } else if is("remote-forward") {
            self.seek(self.clock.position(now) + self.jumps.1 as f64, now);
        } else if is("remote-toggle") {
            let pause = self.clock.toggle(now);
            self.acts.push(Act::Steer(session, Steer::Pause(pause)));
        } else if is("remote-here") {
            self.close();
            self.acts.push(Act::Here(session));
        }
    }

    /// The press is taken back: nothing is sent.
    pub fn touch_cancel(&mut self, now: f64) {
        self.scrub = None;
        self.clock.dragged = None;
        self.ui.touch_cancel(now);
    }

    /// The pointer moves with no button held.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
    }

    /// The reading list of the page.
    pub fn a11y_nodes(&self) -> Vec<A11yNode> {
        self.ui.a11y_nodes()
    }

    /// Whether a frame is wanted without a new event.
    pub fn wants_frame(&self) -> bool {
        let coming = self.cover.as_ref().is_some_and(|c| c.moving(self.now));
        self.ui.needs_frame() || self.playing.is_some() && coming
    }

    /// When the clock shows its next second.
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        self.playing.as_ref()?;
        self.clock.next_second(now)
    }

    /// The page over the window at `now`, and whether it still wants frames.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        let reduce = self.ui.env().reduce_motion;
        let (cx, clock) = (&self.cx, &self.clock);
        let shown = self.playing.as_ref().map(|e| Shown {
            title: e.title.clone(),
            device: e.device.clone(),
            symbol: crate::together_ui::device_symbol(e.kind),
            at: if clock.dragged.is_some() {
                clock.position(now)
            } else {
                clock.position(now).floor()
            },
            length: clock.length,
            paused: clock.paused(),
            held: clock.dragged.is_some(),
            jumps: self.jumps,
            fullscreen: self.fullscreen,
            ground: self
                .ground
                .as_mut()
                .and_then(|b| b.poll(cx, now / 1000.0, reduce)),
            cover: self.cover.as_mut().and_then(|c| c.poll(cx, now, reduce)),
        });
        // The backdrop fades in with the cover's curve: it asks for frames as long as it is not whole.
        let fading = shown
            .as_ref()
            .and_then(|s| s.ground)
            .is_some_and(|(_, alpha)| alpha < 0.999);
        self.ui.set_parts(shown);
        let list = self.ui.frame(now);
        (list, fading || self.wants_frame())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_ui::Idiom;

    fn plays(paused: bool, spot: f64) -> Elsewhere {
        Elsewhere {
            session: "s".into(),
            item_id: "e1".into(),
            title: "Severance".into(),
            device: "Wohnzimmer".into(),
            kind: swiftly_playback::takeover::DevicesKind::Tv,
            paused,
            spot,
            length: 3000.0,
        }
    }

    fn page() -> RemotePlayer {
        let size = swiftly_layout::Size::new(1200.0, 800.0);
        let mut p = RemotePlayer::new(Env::new(size, 1.0, Idiom::Desktop), Cx::new());
        p.show(plays(false, 100.0), (10, 30), None, None, 0.0);
        let _ = p.frame(0.0);
        let _ = p.frame(3000.0);
        p
    }

    fn click(p: &mut RemotePlayer, key: &str, now: f64) -> Vec<Act> {
        let f = p.ui.frame_of(key).expect("in view");
        let (x, y) = (f[0] + f[2] / 2.0, f[1] + f[3] / 2.0);
        p.touch_down(x, y, now);
        p.touch_up(x, y, now);
        p.take_acts()
    }

    #[test]
    fn the_clock_runs_between_two_reports_and_stays_in_the_title() {
        let mut c = Clock::default();
        c.take(&plays(false, 2990.0), 1000.0);
        assert_eq!(c.position(3500.0), 2992.5);
        assert_eq!(c.next_second(3500.0), Some(4000.0));
        assert_eq!(c.position(60_000.0), 3000.0);
        assert_eq!(c.next_second(60_000.0), None, "it stands at the end");
        assert!(c.toggle(3500.0), "it asks for a pause");
        assert_eq!(c.position(9000.0), 2992.5, "and stands from there");
        assert_eq!(c.seek(-5.0, 9000.0), 0.0);
        c.take(&plays(false, 12.0), 10_000.0);
        assert!(!c.paused(), "the device's own word counts again");
    }

    #[test]
    fn the_buttons_steer_the_other_device() {
        let mut p = page();
        let steer = |s| vec![Act::Steer("s".into(), s)];
        assert_eq!(
            click(&mut p, "remote-toggle", 3000.0),
            steer(Steer::Pause(true))
        );
        assert_eq!(
            click(&mut p, "remote-back", 3000.0),
            steer(Steer::Seek(93.0))
        );
        assert_eq!(
            click(&mut p, "remote-forward", 3000.0),
            steer(Steer::Seek(123.0))
        );
        assert_eq!(
            click(&mut p, "remote-here", 3000.0),
            vec![Act::Here("s".into())]
        );
        assert!(!p.open(), "it leaves before the playback comes here");
    }

    #[test]
    fn a_drag_on_the_bar_is_sent_once_when_it_ends() {
        let mut p = page();
        let f = p.ui.frame_of("remote-bar").expect("bar");
        let y = f[1] + f[3] / 2.0;
        p.touch_down(f[0] + 5.0, y, 3000.0);
        p.touch_move(f[0] + 105.0, y, 3010.0);
        assert!(p.take_acts().is_empty() && p.clock.dragged.is_some());
        p.touch_up(f[0] + 105.0, y, 3020.0);
        assert!(matches!(p.take_acts()[..], [Act::Steer(_, Steer::Seek(_))]));
        assert_eq!(p.clock.dragged, None);
    }

    #[test]
    fn it_closes_when_a_newer_list_no_longer_has_the_session() {
        let mut p = page();
        p.heard(&[plays(true, 40.0)], 3, 4000.0);
        assert!(p.clock.paused() && p.clock.position(9000.0) == 40.0);
        p.heard(&[], 3, 5000.0);
        assert!(p.open(), "a question without an answer ends nothing");
        p.heard(&[], 4, 6000.0);
        assert!(!p.open());
    }
}
