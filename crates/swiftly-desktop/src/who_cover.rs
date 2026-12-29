//! "Wer schaut?" at a cold start (Catalyst `WhoWatchesCover.swift`, `LaunchWhoScreen`): a full-window cover over the app, shown
//! once at launch while "Beim Start fragen, wer schaut" is on and more than one person is signed in. The question, the server's
//! name, the people as round pictures (two a line, `SwiftlySwitcher(.stage)`), and the glass pill "Nicht mehr fragen" at the
//! bottom. A person is picked (the picture flies to the header's, the suite switches to that account behind it) or the cover is
//! dismissed.
//!
//! Drawn at the window's own scale (the cover stands above the 0.88 window, like the profile place): the suite lays it out in
//! unscaled points. How it comes and goes is [`Leave`] and the times below (`LaunchEntrance.swift`, `LaunchTiming`).

use std::rc::Rc;

use crate::home::{fill_frame, ins, text};
use crate::hub::{HubSlot, HubSlotExt};
use crate::report_sheet::st;
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment};
use swiftly_motion::catalogue::Id;
use swiftly_render::DrawList;
use swiftly_ui::components::color;
use swiftly_ui::{Action, Cx, Env, Motion, Node, PressStyle, Ui, UiEvent};

/// `SwiftlyTokens.Size.avatarStage`.
const FACE: f32 = 100.0;
/// `SwiftlyTokens.State.focusRing` x 2 on each side of the face (the ring's room stays, no ring is drawn).
const RING_ROOM: f32 = 4.0;
/// `SwiftlyTileTheme.focusScale`: a person grows to this under the pointer (`SwiftlySwitcherPress`, `grown`).
const HOVER_SCALE: f32 = swiftly_design::tokens_generated::tv::STATE_FOCUS_SCALE;
/// Gap of the tile's parts (`Spacing.sm`), between tiles (`Spacing.cardGap`) and between lines (`Spacing.xl`).
const SM: f32 = 8.0;
const CARD_GAP: f32 = 32.0;
const LINE_GAP: f32 = 24.0;
/// A dot of the server pager, and the room over and under the people while there is one (`WhoWatches.coverGap`).
const DOT: f32 = 7.0;
const COVER_GAP: f32 = 32.0;
/// `playerGlass`: the height of the glass pill.
const PILL_H: f32 = 40.0;
/// The pill's distance from the window's bottom edge (`Spacing.valueGap`).
const PILL_BOTTOM: f32 = 44.0;
/// Measured on the Catalyst picture (the window's 800 pt): the title lies 2.5 pt lower, the server line 3 pt further from it,
/// the people 1 pt further from that, the names 1 pt closer to the faces.
const TITLE_GAP: f32 = 3.0;
const PEOPLE_GAP: f32 = 1.0;
const NUDGE: f32 = 4.5;
/// The room under the content block that the question and the people are centred above (the pill and its gaps).
const BELOW: f32 = 59.0;

// `LaunchTiming`, in seconds. The picker's own entrance: the question, the people (from 0.96), the button.
const ENTER_TITLE: f64 = 0.08;
const ENTER_PEOPLE: f64 = 0.16;
const ENTER_BUTTON: f64 = 0.30;
const ENTER_SCALE: f32 = 0.96;
/// After the press: until the flight rests (it starts with its own delay), the ground dissolves, Start's rows come in.
const FLIGHT_REST: f64 = 0.69;
const GROUND_START: f64 = 0.12;
const ROW_START: f64 = 0.33;
/// How low the rows of Start wait.
pub(crate) const ROW_RISE: f32 = 12.0;
/// Every way out but the flight: the rows come at once, the cover is gone after its fade.
const ROWS_AT_ONCE: f64 = 0.05;
const REDUCED_LEAVE: f64 = 0.30;

/// The start of Start's row `index` (the first rail is 0) after the first one (`LaunchTiming.rowDelay`).
pub(crate) fn row_delay(index: usize) -> f64 {
    match index {
        0 => 0.0,
        1 => 0.07,
        2 => 0.12,
        n => 0.12 + 0.05 * (n - 2) as f64,
    }
}

/// How the cover leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Leave {
    /// The picked picture flies to the header's, everything else goes around it.
    Flight,
    /// "Nicht mehr fragen", Escape: the cover fades as a whole.
    Fade,
    /// A person was picked with reduced motion or without a place to fly to: the short fade, nothing travels.
    Short,
}

impl Leave {
    /// When the cover is gone and the header's own picture takes over (seconds after the choice).
    fn end(self) -> f64 {
        match self {
            Leave::Flight => Id::LaunchFlight.entry().delay + FLIGHT_REST,
            Leave::Fade => Id::SheetExit.curve().settle_seconds(),
            Leave::Short => REDUCED_LEAVE,
        }
    }

    /// When Start's rows come in.
    fn rows(self) -> f64 {
        match self {
            Leave::Flight => ROW_START,
            Leave::Fade | Leave::Short => ROWS_AT_ONCE,
        }
    }

    /// The opacity of the whole cover `t` seconds after the choice.
    fn whole(self, t: f64) -> f32 {
        let gone = match self {
            Leave::Flight => 0.0,
            Leave::Fade => Id::SheetExit.curve().progress(t),
            Leave::Short => Id::Reduced.curve().progress(t),
        };
        (1.0 - gone).clamp(0.0, 1.0) as f32
    }

    /// What is left of the ground.
    fn ground(self, t: f64) -> f32 {
        match self {
            Leave::Flight => {
                let gone = Id::LaunchSettle
                    .curve()
                    .progress((t - GROUND_START).max(0.0));
                (1.0 - gone).clamp(0.0, 1.0) as f32
            }
            _ => self.whole(t),
        }
    }
}

/// The picked picture on its way: one value moves its place, its size and its ring (`ProfileFlight`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flight {
    /// `[x, y, w, h]` of the picture on the cover and in the header.
    from: [f32; 4],
    to: [f32; 4],
    /// 0 on the cover, 1 on the header's picture; the spring goes a little past it.
    progress: f32,
}

impl Flight {
    /// The size of the header's picture in parts of the tile's.
    fn shrink(&self) -> f32 {
        self.to[2] / self.from[2]
    }

    fn scale(&self) -> f32 {
        1.0 + (self.shrink() - 1.0) * self.progress
    }

    /// How far the middle has travelled.
    fn shift(&self) -> (f32, f32) {
        let mid = |r: [f32; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let (a, b) = (mid(self.from), mid(self.to));
        ((b.0 - a.0) * self.progress, (b.1 - a.1) * self.progress)
    }
}

/// One person of the cover.
#[derive(Clone, PartialEq)]
pub struct Person {
    /// The account key.
    pub key: String,
    /// The user name.
    pub name: String,
    /// The address of the user's picture.
    pub address: Option<String>,
    /// The signed-in account.
    pub active: bool,
    /// The host of the account's server: with more than one of them each has a page of its own.
    pub server: String,
}

#[derive(Clone, PartialEq)]
struct Parts {
    /// The name of the signed-in account's server, else its host.
    server: String,
    people: Vec<Person>,
    /// The server whose page is in front (`WhoWatchesCover.page`).
    page: usize,
    /// Changes when a picture arrived (rebuild).
    stamp: u64,
    /// Where the wall stands in its slow drift (points).
    drift: (f32, f32),
    /// The picked person (the account key) while the picture flies.
    picked: Option<(String, Flight)>,
}

/// What the person did with the cover.
#[derive(Clone, PartialEq, Debug)]
pub enum Choice {
    /// A person was picked (the account key).
    Pick(String),
    /// "Nicht mehr fragen": the setting goes off and the cover leaves.
    Quiet,
}

/// The cover.
pub struct WhoCover {
    ui: Ui<Parts>,
    parts: Parts,
    hub: HubSlot,
    check: Option<Box<dyn crate::server_check::ServerCheck>>,
    host: String,
    choice: Option<Choice>,
    /// The way out, and since when (`None` until its first frame).
    leave: Option<(Leave, Option<f64>)>,
    /// How far the way out was in the last frame (seconds).
    left: f64,
    /// The time of the first frame: the wall's drift counts from it.
    born: Option<f64>,
}

impl WhoCover {
    /// The cover for `people`, over a window of `env`. `host` stands under the question until the check knows the server's name.
    pub fn new(
        env: Env,
        cx: Cx,
        people: Vec<Person>,
        host: &str,
        hub: Option<Rc<crate::hub::ImageHub>>,
        check: Option<Box<dyn crate::server_check::ServerCheck>>,
    ) -> WhoCover {
        let slot = HubSlot::default();
        if let Some(h) = hub {
            slot.attach(h);
        }
        let page = servers(&people)
            .iter()
            .position(|(_, of)| of.iter().any(|p| p.active))
            .unwrap_or(0);
        let parts = Parts {
            server: host.to_owned(),
            people,
            page,
            stamp: 0,
            drift: (0.0, 0.0),
            picked: None,
        };
        let view_slot = Rc::clone(&slot);
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| {
                view_slot.begin_build();
                view(p, env, cx, &view_slot)
            },
            parts.clone(),
            env,
            cx,
        );
        WhoCover {
            ui,
            parts,
            hub: slot,
            check,
            host: host.to_owned(),
            choice: None,
            leave: None,
            left: 0.0,
            born: None,
        }
    }

    /// A new window size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// Whether the cover asks (it takes every click and key). On its way out it is only a picture.
    pub fn open(&self) -> bool {
        self.leave.is_none()
    }

    /// Whether the way out is over: the cover can be dropped.
    pub fn gone(&self) -> bool {
        self.leave.is_some_and(|(how, _)| self.left >= how.end())
    }

    /// Whether Start's rows may come in.
    pub fn frees_rows(&self) -> bool {
        self.leave.is_some_and(|(how, _)| self.left >= how.rows())
    }

    /// What is left of the cover's ground, 1 while it asks.
    pub fn ground_left(&self) -> f32 {
        self.leave.map_or(1.0, |(how, _)| how.ground(self.left))
    }

    /// What was chosen since the last call.
    pub fn take_choice(&mut self) -> Option<Choice> {
        self.choice.take()
    }

    /// Closes the cover without a person ("Nicht mehr fragen", Escape: `accessibilityAction(.escape, close)`).
    pub fn close(&mut self) {
        if self.leave.is_none() {
            self.leave = Some((Leave::Fade, None));
        }
    }

    /// The person `key` was picked: the picture flies to `to`, the header's picture (`[x, y, w, h]` in the cover's points).
    pub fn pick(&mut self, key: &str, to: Option<[f32; 4]>) {
        if self.leave.is_some() {
            return;
        }
        let from = self.ui.frame_of(format!("face:{key}").as_str());
        let how = match (from, to) {
            (Some(from), Some(to)) if !self.ui.env().reduce_motion && from[2] > 0.0 => {
                let flight = Flight {
                    from,
                    to,
                    progress: 0.0,
                };
                self.parts.picked = Some((key.to_owned(), flight));
                self.ui.set_parts(self.parts.clone());
                Leave::Flight
            }
            _ => Leave::Short,
        };
        self.leave = Some((how, None));
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            let UiEvent::Tap(a) = ev else { continue };
            let dot = (0..servers(&self.parts.people).len())
                .find(|i| a == Action::from(format!("who.page:{i}").as_str()));
            if a == Action::from("who:quiet") {
                self.choice = Some(Choice::Quiet);
            } else if let Some(page) = dot {
                self.parts.page = page;
                self.ui.set_parts(self.parts.clone());
            } else if let Some(p) = self
                .parts
                .people
                .iter()
                .find(|p| a == Action::from(format!("who:{}", p.key).as_str()))
            {
                self.choice = Some(Choice::Pick(p.key.clone()));
            }
        }
    }

    /// A press.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_down(x, y, now);
        self.drain();
    }

    /// The pointer moves while pressed.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_move(x, y, now);
        self.ui.pointer_move(x, y, now);
    }

    /// The press ends.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_up(x, y, now);
        self.drain();
    }

    /// The pointer moves without a button.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
    }

    /// Settles the pictures (headless tests).
    pub fn settle(&self, now: f64) {
        self.hub.settle(now);
    }

    /// One frame; the second value asks for another (a picture is on its way, the name is being looked up).
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.hub.frame(now);
        let name = self
            .check
            .as_ref()
            .and_then(|c| c.state().name)
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| self.host.clone());
        let born = *self.born.get_or_insert(now);
        let (ew, eh, still) = {
            let e = self.ui.env();
            (e.size.w, e.size.h, e.reduce_motion)
        };
        // Reduce Motion: the wall stands (`WallDrift.drifts`).
        let drift = if still {
            (0.0, 0.0)
        } else {
            let t = (now - born) / 1000.0;
            (
                drift_at(t, DRIFT_X.0 * ew, DRIFT_X.1),
                drift_at(t, DRIFT_Y.0 * eh, DRIFT_Y.1),
            )
        };
        if let Some((_, since)) = &mut self.leave {
            self.left = (now - *since.get_or_insert(now)).max(0.0) / 1000.0;
        }
        let mut picked = self.parts.picked.clone();
        if let Some((_, flight)) = &mut picked {
            flight.progress = Id::LaunchFlight.curve().progress(self.left) as f32;
        }
        let parts = Parts {
            server: name,
            people: self.parts.people.clone(),
            page: self.parts.page,
            stamp: self.hub.stamp(),
            drift,
            picked,
        };
        if parts != self.parts {
            self.parts = parts.clone();
            self.ui.set_parts(parts);
        }
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        if let Some((how, _)) = self.leave {
            list.fade(how.whole(self.left));
        }
        self.drain();
        let waiting = self
            .check
            .as_ref()
            .is_some_and(|c| c.state().name.is_none())
            && self.parts.server == self.host;
        (
            list,
            self.ui.needs_frame() || self.hub.busy() || waiting || !still || self.leave.is_some(),
        )
    }

    /// The accessibility nodes.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }
}

/// The people by server, in the order they were added (`WhoWatchesCover.servers`): the host and who is on it.
fn servers(people: &[Person]) -> Vec<(&str, Vec<&Person>)> {
    let mut out: Vec<(&str, Vec<&Person>)> = Vec::new();
    for p in people {
        match out.iter_mut().find(|(host, _)| *host == p.server) {
            Some((_, of)) => of.push(p),
            None => out.push((p.server.as_str(), vec![p])),
        }
    }
    out
}

/// The pager's dots (`serverDots`): one per server, the shown one in full strength.
fn server_dots(count: usize, page: usize) -> Node {
    let dots = (0..count)
        .map(|i| {
            let key = format!("who.page:{i}");
            Node::rect(color(color::TEXT_PRIMARY), DOT / 2.0)
                .frame(Some(DOT), Some(DOT), Alignment::CENTER)
                .opacity(if i == page { 0.9 } else { 0.3 }, swiftly_ui::feel::hover())
                .padding(ins(SM - 1.0, SM - 1.0, SM - 1.0, SM - 1.0))
                .key(key.as_str())
                .on_tap(Action::from(key.as_str()))
        })
        .collect();
    Node::hstack(Align::Center, Some(SM), dots)
}

/// The round picture of a person (the letter on the raised ground while there is none).
fn portrait(cx: &Cx, hub: &HubSlot, p: &Person) -> Node {
    let letter = || {
        let initial: String = p
            .name
            .trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        text(
            cx,
            &initial,
            st((FACE * 0.42).round(), 600),
            color::TEXT_SECONDARY,
            Some(1),
            swiftly_text::Align::Center,
        )
        .frame(Some(FACE), Some(FACE), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_RAISED), FACE / 2.0),
            Alignment::CENTER,
        )
    };
    crate::hub::avatar_node(hub, p.address.as_deref(), FACE, letter).frame(
        Some(FACE),
        Some(FACE),
        Alignment::CENTER,
    )
}

/// A node of its own around `n`, so each of the two motions of a part has one.
fn shell(n: Node) -> Node {
    Node::vstack(Align::Center, Some(0.0), vec![n])
}

/// A part of the cover that comes in `delay` seconds after the first frame (`EnterFade`) and leaves with the press
/// (`PickFadeOut`). With reduced motion it is there from the first frame.
fn part(n: Node, key: &str, delay: f64, out: bool, still: bool) -> Node {
    let motion = if out {
        swiftly_ui::feel::of(Id::SheetExit)
    } else {
        swiftly_ui::feel::of_delayed(Id::LaunchFade, delay)
    };
    let n = shell(n)
        .key(key)
        .opacity(if out { 0.0 } else { 1.0 }, motion);
    if still { n } else { n.appear_from(1.0, 0.0) }
}

/// One person: the round picture, the name under it. `picked` is the person whose picture flies: that tile is empty at
/// once and its name leaves, the other people leave and step back a little.
fn tile(cx: &Cx, hub: &HubSlot, p: &Person, picked: Option<&str>) -> Node {
    let mine = picked == Some(p.key.as_str());
    let leaves = swiftly_ui::feel::of(Id::SheetExit);
    let shown = |on: bool| if on { 1.0 } else { 0.0 };
    let face = shell(portrait(cx, hub, p))
        .key(format!("face:{}", p.key).as_str())
        .opacity(shown(!mine), Motion::Instant)
        .padding(ins(RING_ROOM, RING_ROOM, RING_ROOM, RING_ROOM));
    // `labelFieldMedium`: 17 regular, tracking 0.04.
    let name = text(
        cx,
        &p.name,
        swiftly_design::TextStyle {
            size: swiftly_design::tokens_generated::touch::TEXT_BODY_LARGE.size,
            weight: 400,
            tracking: 0.04,
            uppercase: false,
        },
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Center,
    );
    let name = shell(name).opacity(shown(!mine), leaves);
    let stays = picked.is_none() || mine;
    let body = Node::vstack(Align::Center, Some(SM - 1.0), vec![face, name])
        .frame(Some(FACE + 2.0 * RING_ROOM), None, Alignment::TOP)
        .scaled(if stays { 1.0 } else { ENTER_SCALE }, leaves)
        .opacity(shown(stays), leaves);
    shell(body)
        .a11y_label(swiftly_ui::a11y::Role::Button, p.name.as_str())
        .key(format!("who:{}", p.key).as_str())
        .on_tap(Action::from(format!("who:{}", p.key).as_str()))
        .press_style(PressStyle::Stage)
        .hover_scale(HOVER_SCALE)
}

/// The picked picture in flight, over everything: on the header's picture it stands exactly as that one does, ring included.
fn flying(cx: &Cx, hub: &HubSlot, p: &Person, f: &Flight) -> Node {
    let mut edge = color(color::BORDER_EDGE);
    edge.a *= f.progress.clamp(0.0, 1.0);
    let ring = Node::rect(swiftly_render::Color::CLEAR, FACE / 2.0)
        .paint(swiftly_ui::Paint::Stroke {
            color: edge,
            width: 1.0 / f.shrink(),
            radius: FACE / 2.0,
        })
        .frame(Some(FACE), Some(FACE), Alignment::CENTER);
    let (dx, dy) = f.shift();
    let face = portrait(cx, hub, p)
        .overlay(ring, Alignment::CENTER)
        .offset(dx, dy, Motion::Instant)
        .scaled(f.scale(), Motion::Instant);
    fill_frame(
        shell(face)
            .key("who:flight")
            .padding(ins(f.from[1], f.from[0], 0.0, 0.0)),
        Alignment::TOP_LEADING,
    )
}

fn view(p: &Parts, env: &Env, cx: &Cx, hub: &HubSlot) -> Node {
    let still = env.reduce_motion;
    let picked = p.picked.as_ref().map(|(key, _)| key.as_str());
    let out = picked.is_some();
    // The tile = face + ring room + 8 + name line 21.
    let tile_h = FACE + 2.0 * RING_ROOM + SM + 21.0;
    let grid_h = |people: usize| {
        let lines = people.max(1).div_ceil(2) as f32;
        lines * tile_h + (lines - 1.0) * LINE_GAP
    };
    // Two a line; an odd last person stands centred under the pair.
    let grid = |of: &[&Person]| {
        let rows = of
            .chunks(2)
            .map(|pair| {
                Node::hstack(
                    Align::Start,
                    Some(CARD_GAP),
                    pair.iter().map(|q| tile(cx, hub, q, picked)).collect(),
                )
            })
            .collect();
        Node::vstack(Align::Center, Some(LINE_GAP), rows)
    };
    let by_server = servers(&p.people);
    let many = by_server.len() > 1;
    let tallest = by_server
        .iter()
        .map(|(_, of)| grid_h(of.len()))
        .fold(grid_h(1), f32::max);
    let people_h = if many {
        tallest + 2.0 * COVER_GAP
    } else {
        tallest
    };
    let faces = if many {
        // One page per server side by side; the dots under them turn the page, and leave with the question.
        let w = env.size.w;
        let pages = by_server
            .iter()
            .map(|(_, of)| grid(of).frame(Some(w), Some(people_h), Alignment::TOP))
            .collect();
        Node::hstack(Align::Start, Some(0.0), pages)
            .offset(-(p.page as f32) * w, 0.0, swiftly_ui::feel::hover())
            .frame(Some(w), Some(people_h), Alignment::TOP_LEADING)
            .clipped()
            .overlay(
                shell(server_dots(by_server.len(), p.page))
                    .key("who.dots")
                    .opacity(
                        if out { 0.0 } else { 1.0 },
                        swiftly_ui::feel::of(Id::SheetExit),
                    ),
                Alignment::BOTTOM,
            )
    } else {
        grid(&p.people.iter().collect::<Vec<_>>())
    };
    // The people grow to their size on the sheet spring while they fade in on the standard one.
    let grown = shell(faces).key("who.people.size").scaled(
        1.0,
        swiftly_ui::feel::of_delayed(Id::LaunchSettle, ENTER_PEOPLE),
    );
    let grown = if still {
        grown
    } else {
        grown.appear_from(ENTER_SCALE, 1.0)
    };
    // They leave one by one, not as a block (`tile`).
    let people = part(grown, "who.people", ENTER_PEOPLE, false, still);
    let title = text(
        cx,
        swiftly_l10n::tr("Wer schaut?"),
        swiftly_design::TextStyle {
            size: swiftly_design::tokens_generated::desktop::TEXT_TITLE_SUBPAGE.size,
            weight: 700,
            // `LaunchWhoScreen`: `.font(.app(size: titleLarge, weight: .bold))`, no tracking of its own.
            tracking: 0.0,
            uppercase: false,
        },
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Center,
    )
    .frame(None, Some(32.0), Alignment::CENTER)
    .a11y(swiftly_ui::a11y::A11yNode::new(
        "",
        swiftly_ui::a11y::Role::Heading,
        swiftly_l10n::tr("Wer schaut?"),
    ));
    // The server of the page in front: by its name where the check asked it, else by its host.
    let shown = by_server
        .get(p.page)
        .filter(|(_, of)| many && !of.iter().any(|q| q.active))
        .map_or(p.server.as_str(), |(host, _)| *host);
    let server = text(
        cx,
        shown,
        swiftly_design::TextStyle {
            size: swiftly_design::tokens_generated::touch::TEXT_CAPTION_DEFAULT.size,
            weight: 400,
            tracking: 0.1,
            uppercase: false,
        },
        color::TEXT_TERTIARY,
        Some(1),
        swiftly_text::Align::Center,
    )
    .frame(None, Some(16.0), Alignment::CENTER)
    .padding(ins(4.0 + TITLE_GAP, 0.0, 0.0, 0.0));
    let block = Node::vstack(
        Align::Center,
        Some(0.0),
        vec![
            part(title, "who.title", ENTER_TITLE, out, still),
            part(server, "who.server", ENTER_TITLE, out, still),
            people.padding(ins(32.0 + PEOPLE_GAP, 0.0, 0.0, 0.0)),
        ],
    );
    // The block's height: title 32, caption 4 + 16, gap 32, the people.
    let height = 32.0 + 20.0 + TITLE_GAP + 32.0 + PEOPLE_GAP + people_h;
    let top = ((env.size.h - BELOW - height) / 2.0 + NUDGE).max(32.0);
    let content =
        block
            .padding(ins(top, 0.0, 0.0, 0.0))
            .frame(Some(env.size.w), None, Alignment::TOP);
    // The glass pill (`SwiftlyGlassTextButton`): `labelRowTitle` 15 semibold, 16 on each side, 40 high.
    let pill_text = text(
        cx,
        swiftly_l10n::tr("Nicht mehr fragen"),
        swiftly_design::TextStyle {
            size: swiftly_design::tokens_generated::desktop::TEXT_LABEL_ROW_TITLE.size,
            weight: 600,
            tracking: 0.0,
            uppercase: false,
        },
        swiftly_ui::components::ON_GLASS,
        Some(1),
        swiftly_text::Align::Center,
    )
    .padding(ins(0.0, 16.0, 0.0, 16.0))
    .frame(None, Some(PILL_H), Alignment::CENTER);
    let pill = pill_text
        // `SwiftlyGlassTextButton` is `.knopf` glass, not the chip's (reference is now Catalyst build 61: the pill reads 44,29,47
        // over the wall, the chip tint gave 41,29,44); `knob_glass` carries the rim too.
        .background(crate::desk::knob_glass(PILL_H), Alignment::CENTER)
        .a11y_label(
            swiftly_ui::a11y::Role::Button,
            swiftly_l10n::tr("Nicht mehr fragen"),
        )
        .key("who:quiet")
        .on_tap(Action::from("who:quiet"));
    let pill =
        part(pill, "who.quiet", ENTER_BUTTON, out, still).padding(ins(0.0, 0.0, PILL_BOTTOM, 0.0));
    let bottom = fill_frame(pill, Alignment::BOTTOM);
    let page = fill_frame(content, Alignment::TOP).overlay(bottom, Alignment::BOTTOM);
    // The ground dissolves by itself, a moment after the press (`LaunchGround`).
    let ground = fill_frame(ground(env, cx, p.drift), Alignment::TOP_LEADING)
        .clipped()
        .background(
            Node::rect(color(color::SURFACE_BASE), 0.0),
            Alignment::CENTER,
        );
    let ground = fill_frame(ground, Alignment::TOP_LEADING)
        .key("who.ground")
        .opacity(
            if out { 0.0 } else { 1.0 },
            swiftly_ui::feel::of_delayed(Id::LaunchSettle, GROUND_START),
        );
    let page = page.background(ground, Alignment::TOP_LEADING);
    let flight = p.picked.as_ref().and_then(|(key, f)| {
        let person = p.people.iter().find(|q| q.key == *key)?;
        Some(flying(cx, hub, person, f))
    });
    match flight {
        Some(f) => page.overlay(f, Alignment::TOP_LEADING),
        None => page,
    }
}

/// The canvas of `LaunchGroundImage`: 90 x 192 points.
const WALL_W: usize = 90;
const WALL_H: usize = 192;
/// `CIGaussianBlur` radius of `LaunchGroundImage.blurred`.
const WALL_BLUR: f32 = 6.0;
/// `LaunchGroundImage.wallOpacity`.
const WALL_OPACITY: f32 = 0.7;
/// `WallDrift`: the picture travels +-11 % of the window sideways in 38 s and up and down in 52 s (`easeInEaseOut`, back and forth).
const DRIFT_X: (f32, f64) = (0.11, 38.0);
const DRIFT_Y: (f32, f64) = (0.11, 52.0);

/// `makeFields` of `LaunchGroundImage`: the near-black canvas (0.04, 0.04, 0.05) with four radial spots (centre x and y from the
/// bottom, radius, all in canvas fractions; the colours accent, `launchField1..3`) that fade to nothing at the radius, then one
/// Gaussian blur of radius 6 with the edge pixels extended. Straight RGBA, opaque.
fn wall_pixels(accent: u32) -> Vec<u8> {
    let rgb = |v: u32| [(v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF].map(|c| c as f32 / 255.0);
    let spots: [(f32, f32, f32, [f32; 3]); 4] = [
        (0.2, 0.85, 0.7, rgb(accent)),
        (0.85, 0.65, 0.65, rgb(0x404CB3)),
        (0.3, 0.4, 0.7, rgb(0x8C388C)),
        (0.8, 0.15, 0.6, rgb(0x26808C)),
    ];
    let mut px = vec![[0.04_f32, 0.04, 0.05]; WALL_W * WALL_H];
    for (x, y_up, r, c) in spots {
        let (cx, cy) = (x * WALL_W as f32, (1.0 - y_up) * WALL_H as f32);
        let radius = r * WALL_W as f32;
        for row in 0..WALL_H {
            for col in 0..WALL_W {
                let d = (col as f32 + 0.5 - cx).hypot(row as f32 + 0.5 - cy);
                let a = (1.0 - d / radius).clamp(0.0, 1.0);
                if a > 0.0 {
                    let p = &mut px[row * WALL_W + col];
                    for k in 0..3 {
                        // The 8 bit canvas of the context rounds after every spot.
                        p[k] = (((p[k] * (1.0 - a) + c[k] * a) * 255.0).round()) / 255.0;
                    }
                }
            }
        }
    }
    let n = (WALL_BLUR * 3.0).ceil() as i32;
    let kernel: Vec<f32> = {
        let k: Vec<f32> = (-n..=n)
            .map(|i| (-0.5 * (i as f32 / WALL_BLUR).powi(2)).exp())
            .collect();
        let sum: f32 = k.iter().sum();
        k.iter().map(|v| v / sum).collect()
    };
    let at = |v: &Vec<[f32; 3]>, col: i32, row: i32| {
        v[row.clamp(0, WALL_H as i32 - 1) as usize * WALL_W
            + col.clamp(0, WALL_W as i32 - 1) as usize]
    };
    let mut across = px.clone();
    for row in 0..WALL_H as i32 {
        for col in 0..WALL_W as i32 {
            let mut sum = [0.0_f32; 3];
            for (i, w) in kernel.iter().enumerate() {
                let p = at(&px, col + i as i32 - n, row);
                for k in 0..3 {
                    sum[k] += w * p[k];
                }
            }
            across[row as usize * WALL_W + col as usize] = sum;
        }
    }
    let mut out = Vec::with_capacity(WALL_W * WALL_H * 4);
    for row in 0..WALL_H as i32 {
        for col in 0..WALL_W as i32 {
            let mut sum = [0.0_f32; 3];
            for (i, w) in kernel.iter().enumerate() {
                let p = at(&across, col, row + i as i32 - n);
                for k in 0..3 {
                    sum[k] += w * p[k];
                }
            }
            out.extend(sum.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8));
            out.push(255);
        }
    }
    out
}

/// The wall as one picture in the image page, made once per accent.
fn wall_image(cx: &Cx, accent: u32) -> Option<swiftly_ui::ImageId> {
    let key = (format!("who-wall:{accent:06x}"), 0);
    if let Some(hit) = cx.icon_cache.borrow().get(&key) {
        return *hit;
    }
    let id = cx.add_image(WALL_W as u32, WALL_H as u32, &wall_pixels(accent));
    cx.icon_cache.borrow_mut().insert(key, id);
    id
}

/// `CAMediaTimingFunction(name: .easeInEaseOut)`: the cubic bezier (0.42, 0, 0.58, 1), progress for the time fraction `u`.
fn ease_in_out(u: f32) -> f32 {
    let bez = |t: f32, a: f32, b: f32| {
        3.0 * (1.0 - t).powi(2) * t * a + 3.0 * (1.0 - t) * t * t * b + t.powi(3)
    };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, 0.42, 0.58) < u {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez((lo + hi) / 2.0, 0.0, 1.0)
}

/// Where the wall's picture stands `seconds` after it came in: from -travel to +travel and back (`WallDrift.sync`, additive
/// `CABasicAnimation` with `autoreverses`), whole tenths of a point so the cover is built again only when it moved.
fn drift_at(seconds: f64, travel: f32, period: f64) -> f32 {
    let phase = (seconds / period).rem_euclid(2.0);
    let u = if phase <= 1.0 { phase } else { 2.0 - phase } as f32;
    ((-travel + 2.0 * travel * ease_in_out(u)) * 10.0).round() / 10.0
}

/// `LaunchGround`: `Theme.reason`, the wall at 70 % (`LaunchGroundImage.fields` while no wall of covers is stored: the blurred
/// colour fields above, fitted to fill a picture 30 % larger than the window, centred, drifting by `drift`), the menu scrim at
/// 55 % of its 72 %, and the look's soft glow at 50 %.
fn ground(env: &Env, cx: &Cx, drift: (f32, f32)) -> Node {
    use swiftly_render::Color;
    let (w, h) = (env.size.w, env.size.h);
    let (pw, ph) = (w * 1.3, h * 1.3);
    let accent = crate::look_glow::accent().rgba8 >> 8;
    // The canvas (90 x 192) filled into the picture: its width fits, its height is cropped around the middle.
    let canvas_h = WALL_H as f32 / WALL_W as f32 * pw;
    let base = Node::rect(Color::new(0.04, 0.04, 0.05, 1.0), 0.0).frame(
        Some(pw),
        Some(ph),
        Alignment::TOP_LEADING,
    );
    let wall = match wall_image(cx, accent) {
        Some(id) => base.overlay(
            Node::image(id, pw, canvas_h, 0.0).frame(Some(pw), Some(ph), Alignment::CENTER),
            Alignment::TOP_LEADING,
        ),
        None => base,
    };
    let wall = wall
        .opacity(WALL_OPACITY, swiftly_ui::Motion::Instant)
        .offset(
            -0.15 * w + drift.0,
            -0.15 * h + drift.1,
            swiftly_ui::Motion::Instant,
        )
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .clipped();
    // The first frame is the plain ground; the wall and the glow come in on the sheet spring.
    let arrives = |n: Node, key: &str| {
        let n = fill_frame(n, Alignment::TOP_LEADING)
            .key(key)
            .opacity(1.0, swiftly_ui::feel::of(Id::Sheet));
        if env.reduce_motion {
            n
        } else {
            n.appear_from(1.0, 0.0)
        }
    };
    let wall = arrives(wall, "who.wall");
    let scrim = Node::rect(
        Color::new(10.0 / 255.0, 10.0 / 255.0, 11.0 / 255.0, 0.72 * 0.55),
        0.0,
    )
    .frame(Some(w), Some(h), Alignment::TOP_LEADING);
    let glow = crate::look_glow::Glow {
        tone: accent,
        tint: None,
        strength: 100,
        dynamic: false,
    };
    wall.overlay(scrim, Alignment::TOP_LEADING).overlay(
        arrives(crate::look_glow::node(glow, w, 0), "who.glow"),
        Alignment::TOP_LEADING,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_ui::Idiom;

    fn cover(reduce: bool) -> WhoCover {
        let mut env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        env.reduce_motion = reduce;
        let person = |key: &str, active| Person {
            key: key.to_owned(),
            name: key.to_owned(),
            address: None,
            active,
            server: "demo".to_owned(),
        };
        let people = vec![person("ada", true), person("bo", false)];
        WhoCover::new(env, Cx::deterministic(), people, "demo", None, None)
    }

    const SLOT: [f32; 4] = [1210.0, 20.0, 37.0, 37.0];

    #[test]
    fn each_server_has_its_own_page_in_the_order_they_were_added() {
        let person = |key: &str, server: &str, active| Person {
            key: key.to_owned(),
            name: key.to_owned(),
            address: None,
            active,
            server: server.to_owned(),
        };
        let people = vec![
            person("ada", "a.test", false),
            person("bo", "b.test", true),
            person("cy", "a.test", false),
        ];
        let by: Vec<(&str, usize)> = servers(&people)
            .into_iter()
            .map(|(host, of)| (host, of.len()))
            .collect();
        assert_eq!(by, [("a.test", 2), ("b.test", 1)]);
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut w = WhoCover::new(env, Cx::deterministic(), people, "b.test", None, None);
        assert_eq!(
            w.parts.page, 1,
            "the signed-in account's server is in front"
        );
        let _ = w.frame(0.0);
        let _ = w.frame(1000.0);
        let dot = w.ui.frame_of("who.page:0").expect("a dot per server");
        w.touch_down(dot[0] + dot[2] / 2.0, dot[1] + dot[3] / 2.0, 1010.0);
        w.touch_up(dot[0] + dot[2] / 2.0, dot[1] + dot[3] / 2.0, 1050.0);
        assert_eq!(w.parts.page, 0);
    }

    #[test]
    fn a_tap_picks_the_person_that_is_shown_on_every_server_page() {
        let person = |key: &str, server: &str, active| Person {
            key: key.to_owned(),
            name: key.to_owned(),
            address: None,
            active,
            server: server.to_owned(),
        };
        let people = || {
            vec![
                person("ada", "a.test", false),
                person("bo", "b.test", true),
                person("cy", "a.test", false),
            ]
        };
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        for (active, shown) in [("a.test", "ada"), ("b.test", "bo")] {
            let mut w = WhoCover::new(env, Cx::deterministic(), people(), active, None, None);
            let _ = w.frame(0.0);
            let _ = w.frame(3000.0);
            let front = if active == "a.test" { 0 } else { 1 };
            if w.parts.page != front {
                w.parts.page = front;
                w.ui.set_parts(w.parts.clone());
                let _ = w.frame(3010.0);
                let _ = w.frame(6000.0);
            }
            let f =
                w.ui.frame_of(format!("who:{shown}").as_str())
                    .expect("its tile");
            let (x, y) = (f[0] + f[2] / 2.0, f[1] + f[3] / 2.0);
            assert!(
                (0.0..1280.0).contains(&x),
                "{shown} stands on screen: {f:?}"
            );
            if shown == "bo" {
                assert!((x - 640.0).abs() < 1.0, "alone in the middle: {f:?}");
            }
            w.touch_down(x, y, 6010.0);
            w.touch_up(x, y, 6050.0);
            assert_eq!(w.take_choice(), Some(Choice::Pick(shown.to_owned())));
        }
    }

    #[test]
    fn the_rows_follow_the_table() {
        let delays: Vec<f64> = (0..5).map(row_delay).collect();
        for (a, b) in delays.iter().zip([0.0, 0.07, 0.12, 0.17, 0.22]) {
            assert!((a - b).abs() < 1e-9, "{delays:?}");
        }
    }

    #[test]
    fn the_flight_starts_on_the_tile_and_ends_on_the_header() {
        let mut f = Flight {
            from: [500.0, 300.0, 100.0, 100.0],
            to: SLOT,
            progress: 0.0,
        };
        assert_eq!((f.scale(), f.shift()), (1.0, (0.0, 0.0)));
        f.progress = 1.0;
        assert!((f.scale() - 0.37).abs() < 1e-6);
        assert_eq!(f.shift(), (678.5, -311.5));
        // The spring rests within a thousandth when the header's own picture takes over.
        let end = Leave::Flight.end();
        assert!((end - 0.71).abs() < 1e-9);
        assert!((Id::LaunchFlight.curve().progress(end) - 1.0).abs() < 0.002);
    }

    #[test]
    fn a_pick_leaves_on_the_table_and_a_second_one_changes_nothing() {
        let mut w = cover(false);
        let _ = w.frame(0.0);
        let _ = w.frame(1000.0);
        w.pick("bo", Some(SLOT));
        assert!(!w.open() && !w.gone());
        let _ = w.frame(1000.0);
        assert!(!w.frees_rows());
        assert_eq!(w.ground_left(), 1.0);
        w.close();
        let _ = w.frame(1340.0);
        assert!(w.frees_rows() && !w.gone());
        assert!(w.ground_left() < 1.0 && w.ground_left() > 0.0);
        let _ = w.frame(1711.0);
        assert!(w.gone());
    }

    #[test]
    fn reduced_motion_only_fades() {
        let mut w = cover(true);
        let _ = w.frame(0.0);
        w.pick("bo", Some(SLOT));
        let (first, _) = w.frame(100.0);
        assert!(w.parts.picked.is_none(), "nothing flies");
        let (last, _) = w.frame(350.0);
        let sum = |l: &DrawList| l.quads().iter().map(|q| q.opacity).sum::<f32>();
        assert!(sum(&first) > 0.0 && sum(&last) == 0.0);
        assert!(!w.gone());
        let _ = w.frame(401.0);
        assert!(w.gone());
    }

    #[test]
    fn a_dismissed_cover_fades_as_a_whole() {
        let mut w = cover(false);
        let _ = w.frame(0.0);
        w.close();
        let _ = w.frame(1000.0);
        let _ = w.frame(1060.0);
        assert!(w.frees_rows() && !w.gone() && w.ground_left() < 1.0);
        let _ = w.frame(1000.0 + Leave::Fade.end() * 1000.0 + 1.0);
        assert!(w.gone());
    }
}
