//! **"Swiftly unterstützen"** on Windows and Linux: a window over the app with the looks to leaf through at the left and the
//! way to support at the right, and the thank-you page once this device has it. The parts are `swiftly_ui::support`, shared
//! with Music. Neither system has a store, so there is no price and no buy button here: the page shows a QR code and the same
//! code to type, the phone does the rest ([`crate::share_link`]). Only with the feature `share`.

use std::collections::VecDeque;
use std::sync::Arc;

use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, FlexFrame, Rect, Size};
use swiftly_render::{Color, DrawList};
use swiftly_settings::JsonFileStore;
use swiftly_support::look::{Look, LookColor};
use swiftly_support::season::LookSeason;
use swiftly_support::support::SupportStore;
use swiftly_support::time::Calendar;
use swiftly_text::TextStyle;
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::icons::Icons;
use swiftly_ui::support::{self as parts, LookWheel, WheelLook};
use swiftly_ui::{Action, Cx, Dir, Env, NavKey, Node, Phase, Ui, UiEvent, corner, feel};

use crate::share_link::{ConnectLink, ConnectState, ConnectStep};
use crate::support_card::Shared;

/// `SwiftlySupportPageMetric.window`.
const SIZE: Size = Size { w: 860.0, h: 530.0 };
/// From this much air around it on the page is the window, below it one narrow column.
const AIR: f32 = 40.0;
/// The narrow page.
const COLUMN: f32 = 430.0;
/// The icon in the middle of the wheel.
const ICON: f32 = 148.0;
const ICON_LOW: f32 = 104.0;
/// The height of the light behind the wheel.
const LIGHT: f32 = 420.0;
/// How much the app behind the window darkens, as behind the settings.
const SCRIM: f32 = 0.46;
/// The white square of the QR code, and its quiet edge.
const PLACE: f32 = 212.0;
const QUIET: f32 = 16.0;

/// The looks of the wheel from left to right, the app's own in the middle. Winter joins in its season; Halloween waits for its
/// new icon (`SupportLooks.page`).
pub fn wheel_looks(now: f64) -> Vec<Look> {
    let mut all = vec![
        Look::EMERALD,
        Look::GOLD,
        Look::EMBER,
        Look::SUNSET,
        Look::ORIGINAL,
        Look::NEON_NIGHT,
        Look::AURORA,
        Look::ICE,
        Look::SILVER,
    ];
    if LookSeason::WINTER.is_active(now, Calendar::UTC) {
        all.push(Look::WINTER);
    }
    all
}

fn rgb(c: LookColor) -> Color {
    Color::new(c.red() as f32, c.green() as f32, c.blue() as f32, 1.0)
}

fn part(icons: &Icons, look: &Look) -> Option<WheelLook> {
    Some(WheelLook {
        icon: crate::share_fan::picture(icons, look, ICON)?,
        name: swiftly_l10n::t(look.name_key),
        tone: rgb(look.glow_color),
        tint: rgb(look.glow_tint().unwrap_or(look.glow_color)),
    })
}

/// What the page asks the app for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// "Look ausprobieren": the looks panel with this look (its place in [`wheel_looks`]).
    TryLook(usize),
    /// "Zeig mir meine Startseite".
    Home,
    /// "Unterstützer-Schlüssel": the page with the key field.
    Key,
}

#[derive(Clone, PartialEq, Default)]
struct Parts {
    open: bool,
    looks: Vec<Look>,
    place: f32,
    spread: f32,
    connect: ConnectState,
    /// This device has the support; `true` inside: it came just now.
    done: Option<bool>,
    /// The thank-you icons have opened.
    fanned: bool,
    name: String,
}

fn ins(top: f32, leading: f32, bottom: f32, trailing: f32) -> EdgeInsets {
    EdgeInsets {
        top,
        leading,
        bottom,
        trailing,
    }
}

fn wide(n: Node, align: Alignment) -> Node {
    n.flex_frame(FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(align),
        ..FlexFrame::default()
    })
}

type Token = (f32, u16, f32);
const TITLE: Token = (26.0, 700, -0.52);
const THANKS: Token = (32.0, 700, -0.64);
const NAME: Token = (17.0, 600, 0.0);
const BODY: Token = (15.0, 400, 0.0);
const LABEL: Token = (14.0, 600, 0.0);
const THANKS_TEXT: Token = (16.0, 400, 0.0);
const CAPTION: Token = (13.0, 400, 0.0);
const LEGAL: Token = (12.0, 400, 0.0);
const CODE: Token = (26.0, 600, 3.0);

fn words(
    cx: &Cx,
    s: &str,
    t: Token,
    c: swiftly_design::Colour,
    align: swiftly_text::Align,
) -> Node {
    let style = TextStyle::from(crate::forms::mac::style(t)).onest();
    Node::text(cx, s, &style, color(c), None, align)
}

const MIDDLE: swiftly_text::Align = swiftly_text::Align::Center;

/// Whether the app leaves the window its room.
fn is_window(env: &Env) -> bool {
    env.size.w >= SIZE.w + AIR && env.size.h >= SIZE.h + AIR
}

fn page_size(env: &Env) -> Size {
    if is_window(env) {
        SIZE
    } else {
        Size {
            w: COLUMN.min(env.size.w - 24.0).max(1.0),
            h: (env.size.h - 24.0).clamp(1.0, 760.0),
        }
    }
}

/// The looks: the wheel, the name under it, "Look ausprobieren".
fn hero(p: &Parts, looks: &[WheelLook], cx: &Cx, width: f32, size: f32) -> Node {
    let chosen = (p.place.round().max(0.0) as usize).min(looks.len().saturating_sub(1));
    let try_look = words(
        cx,
        swiftly_l10n::tr("Look ausprobieren"),
        LABEL,
        color::TEXT_PRIMARY,
        MIDDLE,
    )
    .padding(ins(0.0, 14.0, 0.0, 14.0))
    .frame(None, Some(32.0), Alignment::CENTER)
    .background(
        Node::rect(Color::new(1.0, 1.0, 1.0, 0.1), 16.0),
        Alignment::CENTER,
    )
    .hover_surface(Color::new(1.0, 1.0, 1.0, 0.06), 16.0)
    .on_tap("sw.try")
    .focusable(focus_id("sw.try"), None)
    .focus_ring(Color::new(1.0, 1.0, 1.0, 0.9), 16.0)
    .a11y_label(Role::Button, swiftly_l10n::tr("Look ausprobieren"));
    Node::vstack(
        Align::Center,
        Some(10.0),
        vec![
            parts::look_wheel(
                looks,
                (p.place, p.spread),
                size,
                width,
                swiftly_l10n::tr("Look"),
                ("sw.wheel", "sw.pan", "sw.look."),
            ),
            words(
                cx,
                looks.get(chosen).map_or("", |l| l.name.as_str()),
                NAME,
                color::TEXT_PRIMARY,
                MIDDLE,
            )
            .a11y_hidden(),
            try_look,
        ],
    )
}

/// The QR code, dark on light as every camera expects it, on the white square of [`PLACE`]. A module is a whole number of the
/// screen's pixels, so no seam shows between two of them.
fn qr_card(link: &str, scale: f32) -> Option<Node> {
    let rows = crate::share_link::qr_rows(link)?;
    let count = rows.len().max(1) as f32;
    let module = (((PLACE - 2.0 * QUIET) * scale / count).floor() / scale).max(1.0);
    let rows = rows
        .into_iter()
        .map(|runs| {
            let cells = runs
                .into_iter()
                .enumerate()
                .map(|(i, n)| {
                    let w = n as f32 * module;
                    if i % 2 == 0 {
                        Node::fixed(w, module)
                    } else {
                        Node::rect(color(color::SURFACE_BASE), 0.0).frame(
                            Some(w),
                            Some(module),
                            Alignment::CENTER,
                        )
                    }
                })
                .collect();
            Node::hstack(Align::Start, Some(0.0), cells)
        })
        .collect();
    Some(
        Node::vstack(Align::Start, Some(0.0), rows)
            .frame(Some(PLACE), Some(PLACE), Alignment::CENTER)
            .background(Node::rect(Color::WHITE, corner::AREA), Alignment::CENTER)
            .a11y_label(Role::Image, swiftly_l10n::tr("QR-Code")),
    )
}

/// The place of the code and the code in letters under it: it is being fetched, it stands there, or why it does not. The place
/// keeps its size, so nothing jumps (`SwiftlySupportCodeOffer`).
fn code(p: &Parts, cx: &Cx, scale: f32) -> Node {
    let (place, letters) = match &p.connect.step {
        ConnectStep::Showing { code, link, .. } => {
            let half = code.len() / 2;
            let shown = match (code.get(..half), code.get(half..)) {
                (Some(a), Some(b)) => format!("{a} {b}"),
                _ => code.clone(),
            };
            (
                qr_card(link, scale),
                words(cx, &shown, CODE, color::TEXT_PRIMARY, MIDDLE)
                    .a11y_label(Role::Text, spelled(code)),
            )
        }
        ConnectStep::Failed(why) => (
            Some(Node::vstack(
                Align::Center,
                Some(14.0),
                vec![
                    words(cx, why, BODY, color::TEXT_SECONDARY, MIDDLE),
                    quiet_button(cx, "sw.again", swiftly_l10n::tr("Neuen Code holen")),
                ],
            )),
            words(cx, " ", CODE, color::TEXT_PRIMARY, MIDDLE).a11y_hidden(),
        ),
        _ => (
            Some(
                Node::rect(Color::new(1.0, 1.0, 1.0, 0.06), corner::AREA)
                    .a11y_label(Role::Text, swiftly_l10n::tr("Code wird geholt")),
            ),
            words(cx, " ", CODE, color::TEXT_PRIMARY, MIDDLE).a11y_hidden(),
        ),
    };
    Node::vstack(
        Align::Center,
        Some(16.0),
        vec![
            place.unwrap_or_else(|| Node::fixed(PLACE, PLACE)).frame(
                Some(PLACE),
                Some(PLACE),
                Alignment::CENTER,
            ),
            letters,
        ],
    )
}

/// "A B C D": a screen reader says the letters one by one.
fn spelled(code: &str) -> String {
    let mut out = String::new();
    for c in code.chars() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

fn quiet_button(cx: &Cx, key: &'static str, label: &str) -> Node {
    words(cx, label, LABEL, color::TEXT_PRIMARY, MIDDLE)
        .padding(ins(0.0, 14.0, 0.0, 14.0))
        .frame(None, Some(32.0), Alignment::CENTER)
        .background(
            Node::rect(Color::new(1.0, 1.0, 1.0, 0.1), 16.0),
            Alignment::CENTER,
        )
        .hover_surface(Color::new(1.0, 1.0, 1.0, 0.06), 16.0)
        .on_tap(key)
        .focusable(focus_id(key), None)
        .focus_ring(Color::new(1.0, 1.0, 1.0, 0.9), 16.0)
        .a11y_label(Role::Button, label)
}

/// Title, sentence, code, and the way for whoever has a key.
fn choice(p: &Parts, cx: &Cx, scale: f32) -> Node {
    let line = |s: &str, t, c| wide(words(cx, s, t, c, MIDDLE), Alignment::CENTER);
    let title = swiftly_l10n::tr("Hilf Swiftly zu wachsen");
    let mut col = vec![
        line(title, TITLE, color::TEXT_PRIMARY).a11y_label(Role::Heading, title),
        line(
            swiftly_l10n::tr("Scann den Code mit dem Handy."),
            BODY,
            color::TEXT_SECONDARY,
        )
        .padding(ins(6.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(ended) = &p.connect.ended {
        col.push(line(ended, CAPTION, color::TEXT_SECONDARY).padding(ins(12.0, 0.0, 0.0, 0.0)));
    }
    col.push(wide(code(p, cx, scale), Alignment::CENTER).padding(ins(22.0, 0.0, 0.0, 0.0)));
    let key_name = swiftly_l10n::tr("Unterstützer-Schlüssel");
    col.push(
        wide(
            words(cx, key_name, LEGAL, color::TEXT_TERTIARY, MIDDLE)
                .padding(ins(8.0, 0.0, 8.0, 0.0))
                .on_tap("sw.key")
                .press_style(swiftly_ui::PressStyle::Text)
                .focusable(focus_id("sw.key"), None)
                .focus_ring(Color::new(1.0, 1.0, 1.0, 0.9), corner::SMALL)
                .a11y_label(Role::Button, key_name),
            Alignment::CENTER,
        )
        .padding(ins(14.0, 0.0, 0.0, 0.0)),
    );
    Node::vstack(Align::Center, Some(0.0), col)
}

fn offer(p: &Parts, looks: &[WheelLook], env: &Env, cx: &Cx) -> Node {
    let size = page_size(env);
    if is_window(env) {
        let half = size.w / 2.0;
        let line = Node::rect(Color::new(1.0, 1.0, 1.0, 0.07), 0.0).frame(
            Some(1.0),
            None,
            Alignment::CENTER,
        );
        return Node::hstack(
            Align::Start,
            Some(0.0),
            vec![
                hero(p, looks, cx, half, ICON)
                    .frame(Some(half), Some(size.h), Alignment::CENTER)
                    .clipped()
                    .overlay(line, Alignment::TRAILING),
                Node::scroll(
                    Axis::Vertical,
                    None,
                    choice(p, cx, env.scale).padding(ins(56.0, 32.0, 32.0, 32.0)),
                )
                .frame(Some(half), Some(size.h), Alignment::TOP_LEADING),
            ],
        );
    }
    let icon = if env.size.h < 720.0 { ICON_LOW } else { ICON };
    Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(
            Align::Center,
            Some(30.0),
            vec![
                hero(p, looks, cx, size.w, icon),
                choice(p, cx, env.scale).padding(ins(0.0, 20.0, 0.0, 20.0)),
            ],
        )
        .padding(ins(36.0, 0.0, 20.0, 0.0)),
    )
    .frame(Some(size.w), Some(size.h), Alignment::TOP)
}

fn thanks(p: &Parts, looks: &[WheelLook], fresh: bool, env: &Env, cx: &Cx, icons: &Icons) -> Node {
    let size = page_size(env);
    let chosen = (p.place.round().max(0.0) as usize).min(looks.len().saturating_sub(1));
    let title = if !fresh {
        swiftly_l10n::tr("Du bist Unterstützer").to_owned()
    } else if p.name.is_empty() {
        swiftly_l10n::tr("Danke").to_owned()
    } else {
        swiftly_l10n::t_args(
            swiftly_l10n::tr("Danke, %@"),
            &[swiftly_l10n::Arg::Str(p.name.clone())],
        )
    };
    let f = crate::forms::fm(env);
    let button =
        |key, label, filled| crate::load_panel::sheet_button(cx, icons, &f, key, label, filled);
    let buttons = Node::vstack(
        Align::Center,
        Some(8.0),
        vec![
            button(
                "sw.home",
                swiftly_l10n::tr("Zeig mir meine Startseite"),
                true,
            ),
            button("sw.close", swiftly_l10n::tr("Fertig"), false),
        ],
    )
    .frame(Some(360.0_f32.min(size.w - 40.0)), None, Alignment::CENTER);
    Node::vstack(
        Align::Center,
        Some(0.0),
        vec![
            parts::thanks_arc(looks, chosen, p.fanned || env.reduce_motion, size.w),
            words(cx, &title, THANKS, color::TEXT_PRIMARY, MIDDLE)
                .a11y_label(Role::Heading, title.as_str())
                .padding(ins(14.0, 20.0, 0.0, 20.0)),
            words(
                cx,
                swiftly_l10n::tr("Looks und Icons gehören jetzt dir."),
                THANKS_TEXT,
                color::TEXT_SECONDARY,
                MIDDLE,
            )
            .padding(ins(8.0, 20.0, 0.0, 20.0)),
            Node::spacer_min(16.0),
            buttons,
        ],
    )
    .padding(ins(0.0, 0.0, 36.0, 0.0))
    .frame(Some(size.w), Some(size.h), Alignment::TOP)
}

fn close_disc(icons: &Icons) -> Node {
    icons
        .node("x", 12.0, true, color(color::TEXT_PRIMARY))
        .frame(Some(30.0), Some(30.0), Alignment::CENTER)
        .background(
            Node::rect(Color::new(1.0, 1.0, 1.0, 0.1), 15.0),
            Alignment::CENTER,
        )
        .hover_surface(Color::new(1.0, 1.0, 1.0, 0.06), 15.0)
        .on_tap("sw.close")
        .focusable(focus_id("sw.x"), None)
        .focus_ring(Color::new(1.0, 1.0, 1.0, 0.9), 15.0)
        .a11y_label(Role::Button, swiftly_l10n::tr("Schließen"))
        .padding(ins(14.0, 0.0, 0.0, 14.0))
}

fn view(p: &Parts, env: &Env, cx: &Cx, icons: &Icons) -> Node {
    let whole = |n: Node| n.frame(Some(env.size.w), Some(env.size.h), Alignment::TOP_LEADING);
    if !p.open {
        return whole(Node::zstack(Alignment::TOP_LEADING, vec![]));
    }
    let looks: Vec<WheelLook> = p.looks.iter().filter_map(|l| part(icons, l)).collect();
    let size = page_size(env);
    let ground = color(color::SURFACE_BASE);
    let half = is_window(env) && p.done.is_none();
    let light = parts::look_light(
        &looks,
        p.place,
        if half { 0.5 } else { 1.0 },
        (size.w, LIGHT.min(size.h)),
        ground,
    );
    let body = match p.done {
        Some(fresh) => thanks(p, &looks, fresh, env, cx, icons)
            .appear_from(1.0, 0.0)
            .opacity(1.0, parts::turn())
            .exit_to(1.0, 0.0)
            .key("sw.thanks"),
        None => offer(p, &looks, env, cx)
            .exit_to(0.985, 0.0)
            .opacity(1.0, parts::turn())
            .key("sw.offer"),
    };
    let title = swiftly_l10n::tr("Swiftly unterstützen");
    let page = Node::zstack(Alignment::TOP_LEADING, vec![light, body])
        .overlay(close_disc(icons), Alignment::TOP_TRAILING)
        .frame(Some(size.w), Some(size.h), Alignment::TOP_LEADING)
        .background(
            Node::rect(ground, 0.0).on_tap_silent("sw.nop"),
            Alignment::CENTER,
        )
        .clipped_rounded(corner::AREA)
        .a11y(A11yNode::new("", Role::Dialog, title))
        .appear_from(0.975, 0.0)
        .opacity(1.0, feel::sheet())
        .key("sw.page");
    let at = page_rect(env);
    let scrim = Node::rect(Color::new(0.0, 0.0, 0.0, SCRIM), 0.0)
        .on_tap_silent("sw.close")
        .a11y_hidden()
        .appear_from(1.0, 0.0)
        .opacity(1.0, feel::sheet())
        .key("sw.scrim");
    whole(Node::zstack(
        Alignment::TOP_LEADING,
        vec![scrim, page.padding(ins(at.y, at.x, 0.0, 0.0))],
    ))
}

fn page_rect(env: &Env) -> Rect {
    let s = page_size(env);
    Rect::new((env.size.w - s.w) / 2.0, (env.size.h - s.h) / 2.0, s.w, s.h)
}

/// The window: open or closed. While it is open it takes every click and key.
pub struct SupportWindow {
    ui: Ui<Parts>,
    p: Parts,
    wheel: Option<LookWheel>,
    link: Option<Box<dyn ConnectLink>>,
    settings: Arc<JsonFileStore>,
    /// The support was there when the window opened, or its thanks were shown.
    had: bool,
    picks: VecDeque<Pick>,
    now: f64,
}

impl SupportWindow {
    /// A closed window over an app of `env`.
    pub fn new(env: Env, cx: Cx, settings: Arc<JsonFileStore>) -> SupportWindow {
        let icons = Icons::new(&cx, env.scale);
        let p = Parts::default();
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons),
            p.clone(),
            env,
            cx,
        );
        SupportWindow {
            ui,
            p,
            wheel: None,
            link: None,
            settings,
            had: false,
            picks: VecDeque::new(),
            now: 0.0,
        }
    }

    /// A new window size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// Whether it is up.
    pub fn is_open(&self) -> bool {
        self.p.open
    }

    fn supporter(&self) -> bool {
        SupportStore::new(Shared(Arc::clone(&self.settings)))
            .status()
            .is_supporter()
    }

    /// Opens the page for `name` at `now`; `wall` is the calendar's time in seconds. Someone who supports sees the thank-you
    /// page, everyone else gets a code.
    pub fn open(&mut self, link: Box<dyn ConnectLink>, name: &str, now: f64, wall: f64) {
        self.now = now;
        self.had = self.supporter();
        let looks = wheel_looks(wall);
        let start = looks.iter().position(|l| *l == Look::ORIGINAL).unwrap_or(0);
        self.wheel = Some(LookWheel::new(
            looks.len(),
            start,
            now,
            self.ui.env().reduce_motion,
        ));
        if !self.had {
            link.open();
        }
        self.p = Parts {
            open: true,
            looks,
            connect: link.state(),
            done: self.had.then_some(false),
            name: name.to_owned(),
            ..Parts::default()
        };
        self.link = Some(link);
        self.sync();
    }

    /// Closes it: the X, Escape, a click beside it, "Fertig".
    pub fn close(&mut self) {
        if let Some(link) = self.link.take() {
            link.close();
        }
        self.wheel = None;
        self.p = Parts::default();
        self.ui.set_parts(self.p.clone());
    }

    /// What was asked for, once each.
    pub fn take_pick(&mut self) -> Option<Pick> {
        self.picks.pop_front()
    }

    fn sync(&mut self) {
        if let Some(w) = &self.wheel {
            self.p.place = w.place();
            self.p.spread = w.spread();
        }
        self.ui.set_parts(self.p.clone());
    }

    fn follow_link(&mut self) {
        let Some(link) = &self.link else { return };
        let state = link.state();
        if state.step == ConnectStep::Done {
            // The status is written right after the licence; until then the code stays and the next frame looks again.
            if !self.supporter() {
                return;
            }
            link.close();
            self.p.done = Some(true);
            crate::look_glow::apply_saved(Shared(Arc::clone(&self.settings)));
        }
        self.p.connect = state;
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            match ev {
                UiEvent::Tap(a) => self.tapped(a),
                UiEvent::Pan {
                    action,
                    phase,
                    translation,
                    velocity,
                } if action == Action::from("sw.pan") => {
                    let size = self.icon();
                    let Some(w) = &mut self.wheel else { continue };
                    match phase {
                        Phase::Began | Phase::Changed => w.drag(translation.0, size, self.now),
                        Phase::Ended => w.release(velocity.0, size, self.now),
                        Phase::Cancelled => w.release(0.0, size, self.now),
                    }
                }
                _ => {}
            }
        }
    }

    fn icon(&self) -> f32 {
        let env = self.ui.env();
        if is_window(env) || env.size.h >= 720.0 {
            ICON
        } else {
            ICON_LOW
        }
    }

    fn tapped(&mut self, a: Action) {
        let is = |k: &str| a == Action::from(k);
        if is("sw.close") {
            self.close();
        } else if is("sw.try") {
            let place = self.wheel.as_ref().map_or(0, LookWheel::chosen);
            self.leave(Pick::TryLook(place));
        } else if is("sw.home") {
            self.leave(Pick::Home);
        } else if is("sw.key") {
            self.leave(Pick::Key);
        } else if is("sw.again") {
            if let Some(link) = &self.link {
                link.open();
            }
        } else if let Some(i) = (0..self.p.looks.len()).find(|i| is(&format!("sw.look.{i}"))) {
            let still = self.ui.env().reduce_motion;
            if let Some(w) = &mut self.wheel {
                w.go(i, !still, self.now);
            }
        }
    }

    fn leave(&mut self, pick: Pick) {
        self.close();
        self.picks.push_back(pick);
    }

    /// A press.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        self.ui.touch_down(x, y, now);
        self.drain();
    }

    /// The pointer moves with the button held.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        self.ui.touch_move(x, y, now);
        self.drain();
    }

    /// The press ends.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        self.ui.touch_up(x, y, now);
        self.drain();
    }

    /// The pointer moves.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// The mouse wheel at `(x, y)`.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) {
        self.ui.wheel_scroll(x, y, dx, dy, now);
    }

    /// A key: the arrows leaf through the looks, Tab goes through the page, Return presses, Escape closes.
    pub fn key(&mut self, key: NavKey, now: f64) {
        self.now = now;
        let by = match key {
            NavKey::Arrow(Dir::Left) => -1,
            NavKey::Arrow(Dir::Right) => 1,
            _ => 0,
        };
        match &mut self.wheel {
            Some(w) if by != 0 && self.p.done.is_none() => w.step_by(by, now),
            _ => {
                self.ui.nav_key(key, true, now);
                self.ui.nav_key(key, false, now);
            }
        }
        self.drain();
    }

    /// One frame; the second value asks for another.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        if self.p.open {
            self.follow_link();
            if let Some(w) = &mut self.wheel {
                w.advance(now);
            }
            // The arc opens with the frame after the one the page came with.
            let fanned = self.p.done.is_some();
            self.sync();
            let list = self.ui.frame(now);
            self.p.fanned = fanned;
            self.sync();
            return (list, self.wants_frame());
        }
        (self.ui.frame(now), self.ui.needs_frame())
    }

    /// Whether it has something to draw.
    pub fn wants_frame(&self) -> bool {
        self.ui.needs_frame()
            || self.wheel.as_ref().is_some_and(LookWheel::is_active)
            // The time left counts down, and the phone may answer at any moment.
            || (self.p.open && self.p.done.is_none())
    }

    /// What a screen reader gets.
    pub fn a11y_nodes(&self) -> Vec<A11yNode> {
        self.ui.a11y_nodes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::share_link::ScriptedConnect;
    use swiftly_support::support::{Source, SupportStatus};

    const NOW: f64 = 1_798_000_000.0;

    fn window(name: &str) -> (SupportWindow, Arc<JsonFileStore>, crate::testdir::TestDir) {
        let dir = crate::testdir::TestDir::new(&format!("swiftly-support-window-{name}"));
        let settings = Arc::new(JsonFileStore::open(dir.join("s.json")).expect("store"));
        let env = Env::new(
            Size {
                w: 1280.0,
                h: 800.0,
            },
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let w = SupportWindow::new(env, Cx::deterministic(), Arc::clone(&settings));
        (w, settings, dir)
    }

    fn support(settings: &Arc<JsonFileStore>) {
        let _ =
            SupportStore::new(Shared(Arc::clone(settings))).set_status(SupportStatus::Supporter {
                source: Source::Key,
                since: Some(NOW),
            });
    }

    fn says(w: &SupportWindow, what: &str) -> bool {
        w.a11y_nodes()
            .iter()
            .any(|n| n.walk().iter().any(|n| n.label.contains(what)))
    }

    #[test]
    fn it_asks_for_a_code_and_says_thanks_once_the_phone_agreed() {
        let (mut w, settings, _dir) = window("code");
        let link = ScriptedConnect::default();
        let state = Arc::clone(&link.0);
        w.open(Box::new(link), "Mara", 0.0, NOW);
        w.frame(0.0);
        assert!(says(&w, "A B C D E F G H"), "the code, letter by letter");
        state.lock().expect("state").step = ConnectStep::Done;
        w.frame(16.0);
        assert!(!says(&w, "Danke"), "not before the status is written");
        support(&settings);
        w.frame(32.0);
        w.frame(48.0);
        assert!(says(&w, "Danke, Mara"));
        assert!(!says(&w, "A B C D"));
    }

    /// The thank-you page as the software renderer draws it, for the comparison with the Mac's: the icons fanned
    /// out, the words and both buttons inside the window. Kept when `SWIFTLY_PROOF_DIR` names a folder.
    #[test]
    fn proof_picture_of_the_thank_you_page() {
        let (_, settings, _dir) = window("thanks-picture");
        let cx = Cx::deterministic();
        let env = Env::new(
            Size {
                w: 1440.0,
                h: 900.0,
            },
            2.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut w = SupportWindow::new(env, cx, Arc::clone(&settings));
        let link = ScriptedConnect::default();
        let state = Arc::clone(&link.0);
        w.open(Box::new(link), "Mara", 0.0, NOW);
        w.frame(0.0);
        state.lock().expect("state").step = ConnectStep::Done;
        support(&settings);
        let mut now = 0.0;
        while now < 3000.0 {
            now += 1000.0 / 60.0;
            w.frame(now);
        }
        assert!(says(&w, "Danke, Mara"));
        let page = page_rect(&env);
        for key in ["sw.home", "sw.close"] {
            let [x, y, bw, bh] = w.ui.frame_of(key).expect("the button is drawn");
            assert!(
                x >= page.x
                    && x + bw <= page.x + page.w
                    && y >= page.y
                    && y + bh <= page.y + page.h,
                "{key} stands inside the page: {x} {y} {bw} {bh}"
            );
        }
        if let Some(dir) = std::env::var_os("SWIFTLY_PROOF_DIR") {
            let list = w.frame(now).0;
            let img = w.ui.render(&list, Color::BLACK);
            img.write_png(&std::path::Path::new(&dir).join("desktop-danke.png"))
                .expect("png");
        }
    }

    #[test]
    fn a_supporter_is_never_asked_again() {
        let (mut w, settings, _dir) = window("already");
        support(&settings);
        let link = ScriptedConnect::default();
        let state = Arc::clone(&link.0);
        w.open(Box::new(link), "Mara", 0.0, NOW);
        w.frame(0.0);
        assert!(says(&w, "Du bist Unterstützer"));
        assert_eq!(
            state.lock().expect("state").step,
            ConnectStep::Closed,
            "no code is fetched"
        );
    }

    #[test]
    fn a_click_beside_it_and_the_arrows() {
        let (mut w, _settings, _dir) = window("keys");
        w.open(Box::new(ScriptedConnect::default()), "", 0.0, NOW);
        w.frame(0.0);
        w.frame(1000.0);
        w.key(NavKey::Arrow(Dir::Right), 1010.0);
        w.frame(1020.0);
        assert!(w.a11y_nodes().iter().any(|n| n.walk().iter().any(|n| {
            n.role == Role::Slider && n.value.as_deref() == Some(swiftly_l10n::tr("Neon"))
        })));
        // Inside it stays, beside it closes.
        w.touch_down(640.0, 60.0 + 135.0, 1100.0);
        w.touch_up(640.0, 60.0 + 135.0, 1110.0);
        assert!(w.is_open());
        w.touch_down(20.0, 20.0, 1200.0);
        w.touch_up(20.0, 20.0, 1210.0);
        assert!(!w.is_open());
    }
}
