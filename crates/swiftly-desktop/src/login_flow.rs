//! The desktop sign-in over the core's flow (`LoginFlowModel`, the same one the Apple and Android shells use): the core
//! owns every step, title, line, note, account and error text; `signin_run` runs the effects, this module draws
//! `LoginFlowState` as `Sources/Shared/LoginPages.swift` does on a wide screen. No wording of its own apart from the
//! button labels (catalogue keys).
//!
//! Every page is `Subpage(form:)`: one column of the form width under the header's row, a 112 high slot for the mark or the
//! person, the title, the step's one big thing, and the buttons right under it. All measures are the Swift tokens (the
//! window draws them at the interface zoom of the Mac app).

use crate::browse::wide;
use crate::forms::{self, Fm, Trail};
use crate::home::ins;
use crate::login_mac::t;
use crate::login_screen::{Field, Parts};
pub use crate::signin_run::FlowRun;
use swiftly_design::tokens_generated::color;
use swiftly_design::{Colour, TextStyle};
use swiftly_jellyfin::ServerKind;
use swiftly_layout::{Align, Alignment};
use swiftly_ui::components::color as paint;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, Node};
use swiftly_uniffi::{
    CodeWaitPart, LoginFlowEntry, LoginFlowIntent as I, LoginFlowState, LoginFlowStep as S,
    LoginPlexProfile, LoginPlexServer, ServerCardInfo,
};

/// What the page draws: the core's state plus what only the shell knows.
#[derive(Clone, PartialEq)]
pub struct FlowView {
    /// The core's state.
    pub state: LoginFlowState,
    /// The eye is open (the typed password shows).
    pub reveal: bool,
    /// How far the field or the PIN cells stand aside while a refusal shakes them.
    pub shift: f32,
    /// The turn of the loading ring, one of [`RING_STEPS`].
    pub ring: u8,
    /// The own picture of the account that just signed in, for "Hallo".
    pub hello_image: Option<String>,
}

/// Steps of one turn of the loading ring.
pub(crate) const RING_STEPS: u8 = 24;
/// One turn of the ring in ms (`motion.spin`).
pub(crate) const RING_TURN_MS: f64 = 900.0;

/// Whether the page of `s` shows the loading ring.
pub(crate) fn shows_ring(s: &LoginFlowState) -> bool {
    s.working
        || matches!(
            s.step,
            S::Checking | S::Insecure | S::PlexOpening | S::PlexLoading
        )
        || s.servers.iter().any(|sv| sv.connecting)
        || (s.step == S::PlexLink && s.plex_link.as_ref().is_none_or(|l| l.code.is_none()))
}

/// The field that gets the keyboard when the step opens.
pub(crate) fn field_of(s: &LoginFlowState) -> Option<Field> {
    match s.step {
        S::Address => Some(Field::Address),
        S::Password if s.user_editable && s.user.trim().is_empty() => Some(Field::User),
        S::Password => Some(Field::Password),
        S::PlexPin => Some(Field::Pin),
        _ => None,
    }
}

/// The field with the keyboard on this step: the one that has it while the step owns it, else the step's first.
pub(crate) fn field_on(s: &LoginFlowState, now: Field) -> Option<Field> {
    let keeps = match s.step {
        S::Address => matches!(now, Field::Address | Field::HName(_) | Field::HValue(_)),
        S::Password => now == Field::Password || (now == Field::User && s.user_editable),
        _ => false,
    };
    if keeps { Some(now) } else { field_of(s) }
}

// ---- measures -------------------------------------------------------------------------------------------------------

/// The form's column (`Theme.formWidth`).
const COL: f32 = 420.0;
/// The row of the back button with the title bar above it (measured on the Mac picture: the first slot stands at 176.7, the
/// form's 96 under this row).
const HEADER: f32 = 80.7;
/// The same row on a page of the settings window: down to the foot of its head ([`forms::column_head`]), without a title the
/// round buttons alone.
const COVER_HEADER: f32 = forms::COLUMN_BODY_TOP - 16.0;
const COVER_BARE_HEADER: f32 = forms::COLUMN_BODY_TOP;
/// The air above the first slot (`Subpage(form:)`, wide).
const FORM_TOP: f32 = 96.0;
/// The line an empty heading of a group keeps.
const EMPTY_HEADING: f32 = 17.0;
/// Height of the slot at the top of every page (`LoginSlot`).
const SLOT: f32 = 112.0;
/// `Radius.field`: fields and the cells of codes and PINs.
const FIELD_RADIUS: f32 = 22.0;
/// `SwiftlyFieldIconStyle`: the target of the eye at a field's end (`minTarget`).
const FIELD_BUTTON: f32 = 44.0;
/// `Spacing.sm`, `md`, `blockGap`, `xl`, `cardGap`.
const SM: f32 = 8.0;
const MD: f32 = 12.0;
const TITLE_GAP: f32 = 20.0;
const XL: f32 = 24.0;
const BLOCK: f32 = 32.0;
/// `Spacing.pageWide`: what the groups and the tiles keep free at the column's edges.
const GROUP_MARGIN: f32 = 28.0;

const fn style(size: f32, weight: u16, tracking: f32) -> TextStyle {
    TextStyle {
        size,
        weight,
        tracking,
        uppercase: false,
    }
}
/// `bodyDefault`, `bodySmall`, `captionDefault`, `labelGroup`, `labelChip`, `labelTile`, `labelRowTitle`, `labelButton`.
const BODY: TextStyle = style(15.0, 400, 0.12);
const SMALL: TextStyle = style(13.0, 400, 0.11);
const CAPTION: TextStyle = style(13.0, 400, 0.1);
const ACCOUNT: TextStyle = style(13.0, 600, 0.12);
const CHIP: TextStyle = style(15.0, 400, 0.12);
const HEADING: TextStyle = style(13.0, 400, 0.11);
const BUTTON: TextStyle = style(15.0, 600, 0.14);
/// `headingCategory` and `headingState`.
const CARD_HEAD: TextStyle = style(17.0, 600, 0.06);
const CARD_NAME: TextStyle = style(20.0, 600, -0.05);

thread_local! {
    /// The interface zoom of the page being built: the Mac window's ([`crate::desk`]), none over the profile.
    static ZOOM: std::cell::Cell<f32> = const { std::cell::Cell::new(crate::desk::BASE_FACTOR) };
}

/// The line of a text of `size`, as the Mac sets it: Onest's ascent (0.97 em) and descent (0.305 em) are rounded up to whole
/// points of the window, each for itself. 15 pt text stands 18.0 apart in the window (measured on the code and the
/// unreachable page), not 16.8 as 1.275 em would give.
fn line_of(size: f32) -> swiftly_text::LineHeight {
    let zoom = ZOOM.get();
    let up = |em: f32| (em * size * zoom).ceil();
    swiftly_text::LineHeight::Points((up(0.97) + up(0.305)) / zoom)
}

/// A text of the sign-in with the Mac's line height.
fn text(
    cx: &Cx,
    s: &str,
    st: TextStyle,
    c: Colour,
    lines: Option<usize>,
    align: swiftly_text::Align,
) -> Node {
    let style = swiftly_text::TextStyle::from(st).with_line_height(line_of(st.size));
    Node::text(cx, s, &style, paint(c), lines, align)
}

/// [`text`] with figures of one width.
fn tabular_text(
    cx: &Cx,
    s: &str,
    st: TextStyle,
    c: Colour,
    lines: Option<usize>,
    align: swiftly_text::Align,
) -> Node {
    let style = swiftly_text::TextStyle::from(st)
        .with_line_height(line_of(st.size))
        .with_tabular();
    Node::text(cx, s, &style, paint(c), lines, align)
}

fn top(n: Node, gap: f32) -> Node {
    n.padding(ins(gap, 0.0, 0.0, 0.0))
}

fn centred(cx: &Cx, s: &str, st: TextStyle, c: Colour) -> Node {
    text(cx, s, st, c, None, swiftly_text::Align::Center)
}

fn kind_name(k: ServerKind) -> &'static str {
    match k {
        ServerKind::Jellyfin => "Jellyfin",
        ServerKind::Emby => "Emby",
        ServerKind::Plex => "Plex",
        ServerKind::Swiftly => "Swiftly",
    }
}

// ---- parts ----------------------------------------------------------------------------------------------------------

/// The shipped brand pictures, decoded once: the four kinds, then the Engine's mark with its wordmark (`EngineTileMark`).
fn brand_picture(which: usize) -> Option<&'static crate::app_icon::Picture> {
    static PICTURES: [std::sync::OnceLock<Option<crate::app_icon::Picture>>; 5] =
        [const { std::sync::OnceLock::new() }; 5];
    let png = |bytes: &[u8]| {
        swiftly_images::decode::decode(bytes, 4096)
            .ok()
            .map(|d| (d.rgba, d.width, d.height))
    };
    PICTURES
        .get(which)?
        .get_or_init(|| match which {
            0 => crate::app_icon::brand_rgba(ServerKind::Jellyfin),
            1 => crate::app_icon::brand_rgba(ServerKind::Plex),
            2 => crate::app_icon::brand_rgba(ServerKind::Emby),
            3 => png(include_bytes!("../assets/brand/swiftly-mark.png")),
            _ => png(include_bytes!("../assets/brand/swiftly-engine.png")),
        })
        .as_ref()
}

/// One of them `h` points high (never redrawn, never tinted).
fn brand(icons: &Icons, which: usize, h: f32) -> Node {
    match brand_picture(which) {
        Some((rgba, pw, ph)) => icons.picture_box(
            &format!("login.brand.{which}.{h}"),
            rgba,
            *pw,
            *ph,
            h * *pw as f32 / *ph as f32,
            h,
        ),
        None => Node::fixed(0.0, h),
    }
}

/// The logo of the server called `name`, as large as it fits into a square of `side`.
pub(crate) fn brand_fitted(icons: &Icons, name: &str, side: f32) -> Node {
    let which = match name {
        "Plex" => 1,
        "Emby" => 2,
        _ => 0,
    };
    let wide = brand_picture(which).map_or(1.0, |(_, w, h)| *w as f32 / (*h).max(1) as f32);
    brand(icons, which, side / wide.max(1.0)).frame(Some(side), Some(side), Alignment::CENTER)
}

/// The Engine's mark with its wordmark, one drawing.
fn engine_tile(icons: &Icons) -> Node {
    brand(icons, 4, 42.0)
}

/// The kind's logo `h` points high.
fn logo(icons: &Icons, kind: ServerKind, h: f32) -> Node {
    let which = match kind {
        ServerKind::Jellyfin => 0,
        ServerKind::Plex => 1,
        ServerKind::Emby => 2,
        ServerKind::Swiftly => 3,
    };
    brand(icons, which, h)
}

/// `ServerKind.pillHeight`.
fn pill_height(kind: ServerKind) -> f32 {
    match kind {
        ServerKind::Jellyfin | ServerKind::Swiftly => 26.0,
        ServerKind::Plex => 20.0,
        ServerKind::Emby => 18.0,
    }
}
/// `AppParts.tileMarkScale`: the logo on a tile and above a title against its height on the card.
const TILE_MARK_SCALE: f32 = 1.4;

/// The kind above the title (`AppParts.kindPill`): the Engine's drawing, else the logo; Emby's has no word in it, so the
/// name stands under it.
fn kind_mark(cx: &Cx, icons: &Icons, kind: ServerKind) -> Node {
    let mark = match kind {
        ServerKind::Swiftly => engine_tile(icons),
        ServerKind::Emby => Node::vstack(
            Align::Center,
            Some(SM),
            vec![
                logo(icons, kind, pill_height(kind) * TILE_MARK_SCALE),
                centred(cx, "Emby", CARD_HEAD, color::TEXT_PRIMARY),
            ],
        ),
        k => logo(icons, k, pill_height(k) * TILE_MARK_SCALE),
    };
    mark.a11y_label(swiftly_ui::a11y::Role::Image, kind_name(kind))
}

/// The slot at the top of a page.
fn slot(content: Option<Node>) -> Node {
    content
        .unwrap_or_else(|| Node::fixed(0.0, 0.0))
        .frame(Some(COL), Some(SLOT), Alignment::CENTER)
}

/// The app's own icon on the first page of the first start (`AppIconMark`).
fn app_mark(icons: &Icons, h: f32) -> Node {
    match crate::app_icon::app_icon_picture() {
        Some((rgba, w, ph)) => icons.picture(
            &format!("app.icon.{h}"),
            rgba,
            *w,
            *ph,
            h,
            h * 230.0 / 1024.0,
        ),
        None => Node::fixed(h, h),
    }
}

/// The headline block (`SwiftlyLoginTitle`): the title, one line, the Plex account and the small print, centred.
fn title_block(
    cx: &Cx,
    title: Option<&str>,
    line: Option<&str>,
    account: Option<&str>,
    note: Option<&str>,
) -> Node {
    let some = |s: Option<&str>| s.filter(|x| !x.is_empty()).map(str::to_owned);
    let mut rows = Vec::new();
    if let Some(x) = some(title) {
        rows.push(cat_title(cx, &x));
    }
    for (x, st) in [
        (some(line), BODY),
        (some(account), ACCOUNT),
        (some(note), CAPTION),
    ] {
        if let Some(x) = x {
            rows.push(centred(cx, &x, st, color::TEXT_SECONDARY));
        }
    }
    wide(
        Node::vstack(Align::Center, Some(SM), rows),
        Alignment::CENTER,
    )
}

/// The step's own headline: title, line, account and note as the core words them.
fn title_of(cx: &Cx, s: &LoginFlowState) -> Node {
    top(
        title_block(
            cx,
            Some(&s.title)
                .filter(|t| Some(t.as_str()) != chrome_title(s.entry.clone()))
                .map(String::as_str),
            s.line.as_deref(),
            s.account.as_deref(),
            s.note.as_deref(),
        ),
        TITLE_GAP,
    )
}

/// The title of the settings page the flow is (`nil` on the first start, where it is the whole screen).
fn chrome_title(entry: LoginFlowEntry) -> Option<&'static str> {
    match entry {
        LoginFlowEntry::AddServer => Some(swiftly_l10n::tr("Server hinzufügen")),
        LoginFlowEntry::AddAccount { .. } => Some(swiftly_l10n::tr("Konto hinzufügen")),
        _ => None,
    }
}

/// An error under a field (`SwiftlyLoginText(role: .error)`).
fn error_line(cx: &Cx, s: Option<&str>) -> Option<Node> {
    s.filter(|e| !e.is_empty())
        .map(|e| top(centred(cx, e, SMALL, color::STATE_ERROR), SM))
}

/// The round person (`SwiftlyLoginAvatar`): the picture when there is one, else the first letter at 42 % of the size.
fn person(cx: &Cx, hub: &crate::hub::HubSlot, name: &str, image: Option<&str>, size: f32) -> Node {
    let letter = || {
        let initial: String = name
            .trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        centred(
            cx,
            &initial,
            style((size * 0.42).round(), 600, 0.0),
            color::TEXT_SECONDARY,
        )
        .frame(Some(size), Some(size), Alignment::CENTER)
    };
    let hub = hub.borrow().clone();
    let face = match (hub, image) {
        (Some(hub), Some(address)) => crate::hub::avatar_for_slot(
            hub.slot(
                Some(&crate::hub::avatar_ref(address)),
                size,
                size,
                swiftly_images::Priority::Visible,
            ),
            size,
            letter,
        ),
        _ => letter(),
    };
    face.frame(Some(size), Some(size), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_RAISED), size / 2.0),
            Alignment::CENTER,
        )
}

/// The loading ring (`SwiftlySpinner`): three quarters of a circle, 18 points, line 2, at step `turn` of its round.
fn ring(icons: &Icons, turn: u8, c: Colour) -> Node {
    const PT: f32 = 20.0;
    const PX: u32 = 80;
    let turn = turn % RING_STEPS;
    let key = format!("login.ring.{turn}.{:08x}", c.rgba8);
    let scale = PX as f32 / PT;
    let (mid, radius, half) = (PX as f32 / 2.0, 9.0 * scale, scale);
    let start = f32::from(turn) / f32::from(RING_STEPS) * std::f32::consts::TAU;
    let sweep = 0.75 * std::f32::consts::TAU;
    let end_at = |a: f32| (mid + radius * a.cos(), mid + radius * a.sin());
    let ends = [end_at(start), end_at(start + sweep)];
    let mut rgba = Vec::with_capacity((PX * PX * 4) as usize);
    for y in 0..PX {
        for x in 0..PX {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (px - mid, py - mid);
            let angle = (dy.atan2(dx) - start).rem_euclid(std::f32::consts::TAU);
            let off = if angle <= sweep {
                (dx.hypot(dy) - radius).abs()
            } else {
                // Round caps.
                ends.iter()
                    .map(|(ex, ey)| (px - ex).hypot(py - ey))
                    .fold(f32::MAX, f32::min)
            };
            let alpha = (half + 0.5 - off).clamp(0.0, 1.0);
            let [r, g, b, _] = c.rgba8.to_be_bytes();
            rgba.extend_from_slice(&[r, g, b, (alpha * 255.0).round() as u8]);
        }
    }
    icons.picture(&key, &rgba, PX, PX, PT, 0.0)
}

/// The server card (`SwiftlyServerCard`): the kind's mark, what is known about the server, one dot with a word. Without
/// `info` the name is still on its way: a breathing bar.
fn server_card(
    cx: &Cx,
    icons: &Icons,
    kind: ServerKind,
    info: Option<&ServerCardInfo>,
    address: &str,
) -> Node {
    let mut mark = vec![logo(icons, kind, pill_height(kind))];
    if kind == ServerKind::Emby {
        mark.push(centred(
            cx,
            "Emby",
            style(15.0, 600, -0.02),
            color::TEXT_PRIMARY,
        ));
    }
    let mut head = vec![Node::hstack(Align::Center, Some(6.0), mark), Node::spacer()];
    let status = info.and_then(|i| {
        if i.insecure_badge {
            Some((swiftly_l10n::tr("Nicht verschlüsselt"), true))
        } else {
            i.https.then(|| (swiftly_l10n::tr("Verschlüsselt"), false))
        }
    });
    if let Some((word, warning)) = status {
        let dot = if warning {
            paint(crate::look_glow::warning())
        } else {
            paint(crate::look_glow::accent())
        };
        head.push(Node::hstack(
            Align::Center,
            Some(6.0),
            vec![
                Node::rect(dot, 3.5).frame(Some(7.0), Some(7.0), Alignment::CENTER),
                centred(
                    cx,
                    word,
                    CAPTION,
                    if warning {
                        crate::look_glow::warning()
                    } else {
                        color::TEXT_SECONDARY
                    },
                ),
            ],
        ));
    }
    let name = match info {
        Some(i) => text(
            cx,
            &i.name,
            CARD_NAME,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
        None => Node::rect(paint(color::SURFACE_RAISED), 8.0)
            .frame(Some((COL - 36.0) * 0.55), Some(16.0), Alignment::CENTER)
            .appear_from(1.0, 0.5)
            .opacity(1.0, swiftly_ui::feel::skeleton())
            .frame(None, Some(24.0), Alignment::TOP_LEADING),
    };
    let place = info.map(|i| {
        if i.reached_local {
            swiftly_l10n::tr("im WLAN")
        } else {
            swiftly_l10n::tr("über das Internet")
        }
    });
    let host: Vec<&str> = [
        Some(address).filter(|a| !a.is_empty()),
        info.and_then(|i| i.version.as_deref()),
        place,
    ]
    .into_iter()
    .flatten()
    .collect();
    let rows = vec![
        wide(
            Node::hstack(Align::Center, Some(0.0), head),
            Alignment::LEADING,
        )
        .frame(None, Some(32.0), Alignment::CENTER),
        top(name, 14.0),
        top(
            text(
                cx,
                &host.join(" \u{00B7} "),
                CAPTION,
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            2.0,
        ),
    ];
    wide(
        Node::vstack(Align::Start, Some(0.0), rows).padding(ins(18.0, 18.0, 16.0, 18.0)),
        Alignment::LEADING,
    )
    .background(
        Node::rect(paint(color::SURFACE_CONTROL), swiftly_ui::corner::CARD),
        Alignment::CENTER,
    )
}

/// The problem card (`SwiftlyStatusPage(card:)`): a plate with the symbol and what it is about, the cause under it.
fn status_card(cx: &Cx, icons: &Icons, symbol: &str, head: &str, cause: Option<&str>) -> Node {
    let plate = icons
        .node(symbol, 22.0, true, paint(color::TEXT_SECONDARY))
        .frame(Some(52.0), Some(52.0), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_RAISED), swiftly_ui::corner::CARD),
            Alignment::CENTER,
        );
    let start =
        |s: &str, st: TextStyle, c: Colour| text(cx, s, st, c, None, swiftly_text::Align::Start);
    let mut line = vec![plate];
    // A Plex problem has no address to name.
    if !head.is_empty() {
        line.push(start(head, CARD_HEAD, color::TEXT_PRIMARY));
    }
    let mut rows = vec![Node::hstack(Align::Center, Some(14.0), line)];
    if let Some(cause) = cause.filter(|c| !c.is_empty()) {
        rows.push(start(cause, BODY, color::TEXT_SECONDARY));
    }
    wide(
        Node::vstack(Align::Start, Some(MD), rows).padding(ins(16.0, 16.0, 16.0, 16.0)),
        Alignment::LEADING,
    )
    .background(
        Node::rect(paint(color::SURFACE_GROUP), swiftly_ui::corner::CARD),
        Alignment::CENTER,
    )
}

/// A code in single cells (`SwiftlyCode`): `slots` keeps empty cells while it is on its way, `split` leaves a gap.
fn code_cells(cx: &Cx, code: &str, slots: usize, split: Option<usize>) -> Node {
    let chars: Vec<char> = code.chars().collect();
    let cell = |i: usize| {
        let c = chars.get(i).map(char::to_string).unwrap_or_default();
        tabular_text(
            cx,
            &c,
            style(32.0, 700, 0.0),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Center,
        )
        .frame(Some(44.0), Some(58.0), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_RAISED), FIELD_RADIUS),
            Alignment::CENTER,
        )
    };
    let mut row = Vec::new();
    for i in 0..slots.max(chars.len()) {
        if split == Some(i) {
            row.push(Node::fixed(6.0, 1.0));
        }
        row.push(cell(i));
    }
    let spoken: Vec<String> = chars.iter().map(char::to_string).collect();
    Node::hstack(Align::Center, Some(SM), row)
        .a11y_label(swiftly_ui::a11y::Role::Text, spoken.join(" "))
        .key("codecells")
}

/// The second action of a step on a grey surface (`ButtonStyle.secondary`).
pub(crate) fn secondary(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    label: &str,
    symbol: Option<&str>,
) -> Node {
    let mut row = Vec::new();
    if let Some(name) = symbol {
        row.push(icons.node(name, 16.0, true, paint(color::TEXT_PRIMARY)));
    }
    row.push(centred(cx, label, BUTTON, color::TEXT_PRIMARY));
    let n = wide(
        Node::hstack(Align::Center, Some(SM), row).frame(None, Some(44.0), Alignment::CENTER),
        Alignment::CENTER,
    )
    .background(
        Node::rect(paint(color::SURFACE_CONTROL), swiftly_ui::corner::CONTROL),
        Alignment::CENTER,
    );
    forms::tappable(n, f, key, swiftly_ui::corner::CONTROL)
}

fn cat_title(cx: &Cx, s: &str) -> Node {
    // `titleLarge`: 28 bold, tracking -0.4.
    text(
        cx,
        s,
        swiftly_design::TextStyle {
            size: swiftly_design::tokens_generated::desktop::TEXT_TITLE_SUBPAGE.size,
            weight: 700,
            tracking: -0.4,
            uppercase: false,
        },
        color::TEXT_PRIMARY,
        Some(2),
        swiftly_text::Align::Center,
    )
}

/// `SwiftlyField` in the sign-in: 52 high, corner 22 (`Radius.field`) on the control surface, 16 inside, the symbol in a 24 column, 8 before the
/// text (`labelField` 17); the eye at the trailing edge once there is text; [`forms::focus_line`] while it has the keyboard.
#[allow(clippy::too_many_arguments)] // one value per part of the field
pub(crate) fn cat_field(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    placeholder: &str,
    value: &str,
    secret: bool,
    focused: bool,
    edit: Option<&swiftly_text::Display>,
    trailing: Option<Node>,
) -> Node {
    cat_field_in(
        cx,
        icons,
        f,
        key,
        symbol,
        placeholder,
        value,
        secret,
        focused,
        edit,
        trailing,
        false,
    )
}

/// [`cat_field`] as `SwiftlyField` itself draws it (`Field.swift`): the symbol in a 20 column (`fieldIconColumn`), 12 before the
/// text (`fieldIconGap`), the placeholder in `text.tertiary` (the Seerr page; measured against Catalyst build 61).
/// `source` false keeps the sign-in's own geometry (24 column, 8 gap); the placeholder is `text.tertiary` in both.
#[allow(clippy::too_many_arguments)] // one value per part of the field
pub(crate) fn cat_field_in(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    placeholder: &str,
    value: &str,
    secret: bool,
    focused: bool,
    edit: Option<&swiftly_text::Display>,
    trailing: Option<Node>,
    source: bool,
) -> Node {
    // `SwiftlyField.slot` is `text.tertiary` for every placeholder (Catalyst build 61: 154,154,156 on the sign-in too).
    let ph_tone = color::TEXT_TERTIARY;
    let (column, gap) = if source { (20.0, 12.0) } else { (24.0, 8.0) };
    let mut row = Vec::new();
    if !symbol.is_empty() {
        row.push(
            icons
                .node(symbol, 17.0, false, paint(color::TEXT_PRIMARY))
                // In the 24 column the symbol stands at its start (measured on the Mac's address page).
                .padding(ins(0.0, if source { 0.0 } else { 1.2 }, 0.0, 0.0))
                .frame(
                    Some(column),
                    None,
                    if source {
                        Alignment::CENTER
                    } else {
                        Alignment::LEADING
                    },
                ),
        );
    }
    let style = swiftly_text::TextStyle::new(17.0, 400);
    if let (true, Some(d)) = (focused, edit) {
        let look = swiftly_ui::field::FieldLook {
            style,
            text: paint(color::TEXT_PRIMARY),
            placeholder: paint(ph_tone),
            caret: paint(crate::look_glow::accent()),
            selection: crate::home::rgba(crate::look_glow::accent(), 0.35),
            caret_height: Some(21.0),
        };
        let view = swiftly_ui::field::FieldView {
            display: d.clone(),
            placeholder: placeholder.to_owned(),
            focused: true,
            caret_on: true,
            touch: false,
            loupe: None,
        };
        let content = swiftly_ui::field::field_content(cx, &view, &look);
        row.push(forms::typed_line(content, d, 17.0 * 1.4));
    } else if value.is_empty() {
        row.push(t(
            cx,
            placeholder,
            17.0,
            400,
            ph_tone,
            1,
            swiftly_text::Align::Start,
        ));
    } else {
        let shown = if secret {
            "\u{2022}".repeat(value.chars().count())
        } else {
            value.to_owned()
        };
        row.push(t(
            cx,
            &shown,
            17.0,
            400,
            color::TEXT_PRIMARY,
            1,
            swiftly_text::Align::Start,
        ));
    }
    if !(focused && edit.is_some()) {
        row.push(Node::rest());
    }
    // The button at the end takes the place of the right inner padding, 12 from the text.
    let end = if trailing.is_some() {
        FIELD_BUTTON + 12.0
    } else {
        16.0
    };
    let inner = Node::hstack(Align::Center, Some(gap), row)
        .padding(ins(0.0, 16.0, 0.0, end))
        .frame(None, Some(52.0), Alignment::LEADING);
    let n = wide(inner, Alignment::LEADING)
        .background(
            Node::rect(paint(color::SURFACE_CONTROL), FIELD_RADIUS),
            Alignment::CENTER,
        )
        .overlay(forms::focus_line(FIELD_RADIUS, focused), Alignment::CENTER);
    let field = forms::tappable(n, f, key, FIELD_RADIUS);
    match trailing {
        Some(extra) => field.overlay(extra, Alignment::TRAILING),
        None => field,
    }
}

/// `ButtonStyle.primary`: 52 high, corner 16, the white plate, the label in `labelPrimary` (17 semibold, 0.15) in the ground
/// colour.
pub(crate) fn cat_primary(cx: &Cx, f: &Fm, key: &str, label: &str, enabled: bool) -> Node {
    let n = wide(
        text(
            cx,
            label,
            swiftly_design::TextStyle {
                size: swiftly_design::tokens_generated::desktop::TEXT_HEADING_CATEGORY.size,
                weight: 600,
                tracking: 0.15,
                uppercase: false,
            },
            color::SURFACE_BASE,
            Some(1),
            swiftly_text::Align::Center,
        )
        .frame(None, Some(52.0), Alignment::CENTER),
        Alignment::CENTER,
    )
    .background(
        Node::rect(swiftly_render::Color::new(1.0, 1.0, 1.0, 1.0), 16.0),
        Alignment::CENTER,
    )
    .opacity(if enabled { 1.0 } else { 0.4 }, swiftly_ui::Motion::Instant);
    if enabled {
        forms::tappable(n, f, key, 16.0)
    } else {
        n.key(key)
    }
}

/// A primary button whose answer is on its way (`ButtonStyle.primary(loading:)`): the plate stays, the ring stands in for
/// the word, and it takes no tap.
fn busy_button(icons: &Icons, turn: u8, label: &str) -> Node {
    wide(
        ring(icons, turn, color::SURFACE_BASE).frame(None, Some(52.0), Alignment::CENTER),
        Alignment::CENTER,
    )
    .background(
        Node::rect(swiftly_render::Color::new(1.0, 1.0, 1.0, 1.0), 16.0),
        Alignment::CENTER,
    )
    .a11y_label(swiftly_ui::a11y::Role::ProgressBar, label)
}

/// The text link of a step (`LoginDock.quiet`), 44 high; `accent` puts it in the accent colour.
fn link(cx: &Cx, f: &Fm, key: &str, label: &str, accent: bool) -> Node {
    let ink = if accent {
        crate::look_glow::accent()
    } else {
        color::TEXT_SECONDARY
    };
    wide(
        forms::tappable(
            centred(cx, label, style(15.0, 500, 0.0), ink)
                .padding(ins(0.0, 12.0, 0.0, 12.0))
                .frame(None, Some(44.0), Alignment::CENTER),
            f,
            key,
            8.0,
        ),
        Alignment::CENTER,
    )
}

// ---- the frame ------------------------------------------------------------------------------------------------------

/// What a step hands to the page's frame.
struct Page {
    /// The step's rows, one under the other.
    body: Vec<Node>,
    /// The buttons right under them.
    dock: Vec<Node>,
    /// The round back button.
    back: bool,
    /// The bright glow of the pages that ask, wait or greet; the others have the soft one.
    bright: bool,
    /// The whole block stands in the middle of the window (code, hello).
    middle: bool,
    /// The settings title over the page.
    title: Option<&'static str>,
}

impl Page {
    fn new(s: &LoginFlowState, body: Vec<Node>) -> Page {
        Page {
            body,
            dock: Vec::new(),
            back: true,
            bright: false,
            middle: false,
            title: chrome_title(s.entry.clone()),
        }
    }
    fn dock(mut self, buttons: Vec<Node>) -> Page {
        self.dock = buttons;
        self
    }
    fn bright(mut self) -> Page {
        self.bright = true;
        self
    }
    fn middle(mut self) -> Page {
        self.middle = true;
        self
    }
}

/// The frame of every sign-in page (`Subpage(form:)`). `cover`: it stands in the profile's right column, `env` is as
/// wide as that.
fn frame(cx: &Cx, icons: &Icons, f: &Fm, env: &Env, p: Page, cover: bool) -> Node {
    let mut rows = p.body;
    if !p.dock.is_empty() {
        rows.push(top(Node::vstack(Align::Center, Some(4.0), p.dock), XL));
    }
    let col = Node::vstack(Align::Center, Some(0.0), rows).frame(Some(COL), None, Alignment::TOP);
    // With a settings title the header is one title line taller.
    let header = match (cover, p.title.is_some()) {
        (true, true) => COVER_HEADER,
        (true, false) => COVER_BARE_HEADER,
        (false, true) => HEADER + 32.0,
        (false, false) => HEADER,
    };
    let content = if p.middle {
        wide(col, Alignment::CENTER)
            .padding(ins(header + XL, 0.0, header + XL, 0.0))
            .flex_frame(swiftly_layout::FlexFrame {
                min_w: Some(env.size.w),
                max_w: Some(env.size.w),
                min_h: Some(env.size.h),
                align: Some(Alignment::CENTER),
                ..swiftly_layout::FlexFrame::default()
            })
    } else {
        wide(col, Alignment::TOP)
            .padding(ins(header + FORM_TOP, 0.0, XL, 0.0))
            .frame(Some(env.size.w), None, Alignment::TOP)
    };
    let scroll = Node::scroll(swiftly_layout::Axis::Vertical, None, content).key("form-scroll");
    let mut page = crate::home::fill_frame(scroll, Alignment::TOP_LEADING);
    if let (Some(title), true) = (p.title, cover) {
        page = page.overlay(
            forms::column_head(cx, icons, f, env.size.w, title, p.back, None),
            Alignment::TOP_LEADING,
        );
    } else if let Some(title) = p.title {
        page = page.overlay(
            text(
                cx,
                title,
                style(28.0, 700, -0.4),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .frame(None, Some(32.0), Alignment::LEADING)
            .padding(ins(HEADER, 24.0, 0.0, 24.0)),
            Alignment::TOP_LEADING,
        );
    }
    // The round back button (36 pt in the window = 41 layout, 19.9 / 38 from the corner): the glyph reads 7 x 12 pt and sits
    // `SwiftlyPending.chevronOptical` (1.5) left of the disc's centre (measured on the Mac picture).
    if p.back && cover {
        if p.title.is_none() {
            let btn = forms::glass_disc(icons, f, false, "back").padding(ins(8.0, 14.0, 0.0, 0.0));
            page = page.overlay(btn, Alignment::TOP_LEADING);
        }
    } else if p.back {
        let btn = forms::tappable(
            icons
                .node(
                    "caret-left",
                    20.0,
                    true,
                    paint(swiftly_ui::components::ON_GLASS),
                )
                .padding(ins(0.0, 0.0, 0.0, 3.0))
                .frame(Some(41.0), Some(41.0), Alignment::CENTER)
                .background(crate::desk::knob_glass(41.0), Alignment::CENTER)
                .a11y_label(swiftly_ui::a11y::Role::Button, swiftly_l10n::tr("Zurück")),
            f,
            "back",
            20.5,
        )
        .tooltip(swiftly_l10n::tr("Zurück"))
        .padding(ins(38.0, 20.0, 0.0, 0.0));
        page = page.overlay(btn, Alignment::TOP_LEADING);
    }
    if cover {
        page = forms::column_close(page, icons);
    }
    let glow = crate::look_glow::Glow {
        tone: crate::look_glow::accent().rgba8 >> 8,
        tint: None,
        strength: if p.bright { 320 } else { 200 },
        dynamic: false,
    };
    page.background(
        crate::look_glow::node(glow, env.size.w, 0),
        Alignment::TOP_LEADING,
    )
    .clipped()
    .background(
        Node::rect(paint(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

// ---- pages ----------------------------------------------------------------------------------------------------------

/// The kinds in the order of the tiles, two a line: the number in the tile's key and the kind.
const TILES: [(usize, ServerKind); 4] = [
    (3, ServerKind::Swiftly),
    (0, ServerKind::Jellyfin),
    (1, ServerKind::Plex),
    (2, ServerKind::Emby),
];

/// A group of rows with the settings' margin (`SettingGroup`, wide).
fn group(cx: &Cx, f: &Fm, title: &str, gap: f32, rows: Vec<Node>) -> Node {
    wide(
        forms::setting_group(cx, f, title, gap, rows),
        Alignment::TOP,
    )
    .padding(ins(0.0, GROUP_MARGIN, 0.0, GROUP_MARGIN))
}

fn kind_tile(cx: &Cx, icons: &Icons, f: &Fm, index: usize, kind: ServerKind) -> Node {
    let (mark, name, label) = match kind {
        ServerKind::Swiftly => (engine_tile(icons), None, "Swiftly Engine"),
        ServerKind::Emby => (
            logo(icons, kind, pill_height(kind) * TILE_MARK_SCALE),
            Some("Emby"),
            "Emby",
        ),
        ServerKind::Plex => (
            logo(icons, kind, pill_height(kind) * TILE_MARK_SCALE),
            None,
            swiftly_l10n::tr("Plex-Konto"),
        ),
        ServerKind::Jellyfin => (
            logo(icons, kind, pill_height(kind) * TILE_MARK_SCALE),
            None,
            "Jellyfin",
        ),
    };
    let mut rows = vec![mark.frame(None, Some(36.0), Alignment::CENTER)];
    if let Some(name) = name {
        rows.push(centred(cx, name, BUTTON, color::TEXT_PRIMARY));
    }
    let width = (COL - 2.0 * GROUP_MARGIN - MD) / 2.0;
    let n = Node::vstack(Align::Center, Some(MD), rows)
        .frame(Some(width), Some(112.0), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_CONTROL), 22.0),
            Alignment::CENTER,
        )
        .a11y_label(swiftly_ui::a11y::Role::Button, label);
    forms::tappable(n, f, &format!("kind:{index}"), 22.0)
}

/// Which server: the ones found on the network, then the kinds.
fn welcome(cx: &Cx, icons: &Icons, f: &Fm, s: &LoginFlowState, p: &Parts) -> Page {
    let listed = !s.found.is_empty();
    let first = s.entry == LoginFlowEntry::FirstRun;
    let mut b = vec![
        slot(first.then(|| app_mark(icons, if listed { 56.0 } else { 72.0 }))),
        title_of(cx, s),
    ];
    let row = |key: String, symbol: &str, title: &str, under: &str| {
        forms::row(
            cx,
            icons,
            f,
            &key,
            symbol,
            title,
            Some(under),
            Trail::Chevron,
            true,
        )
    };
    if !s.found.is_empty() {
        let rows = s
            .found
            .iter()
            .map(|c| {
                let under = match &c.version {
                    Some(v) => format!("{} {v}", kind_name(c.kind)),
                    None => kind_name(c.kind).to_owned(),
                };
                row(
                    format!("found:{}", c.row_key),
                    "hard-drives",
                    &c.name,
                    &under,
                )
            })
            .collect();
        b.push(group(
            cx,
            f,
            swiftly_l10n::tr("Im WLAN gefunden"),
            GROUP_MARGIN,
            rows,
        ));
    }
    // The servers whose account could not be read or was refused (`UnreadableAccountsSection`): the sentence stands under them.
    if first && !p.needs_sign_in.is_empty() {
        let rows = p
            .needs_sign_in
            .iter()
            .map(|l| {
                let key = format!("needs:{}", l.key);
                row(key, &format!("brand:{}", l.name), &l.name, &l.under)
            })
            .collect();
        b.push(
            wide(
                forms::setting_group_foot(
                    cx,
                    f,
                    swiftly_l10n::tr("Neu anmelden"),
                    GROUP_MARGIN,
                    rows,
                    54.0,
                    p.error.as_deref(),
                ),
                Alignment::TOP,
            )
            .padding(ins(0.0, GROUP_MARGIN, 0.0, GROUP_MARGIN)),
        );
    }
    let mut grid = Vec::new();
    if listed {
        grid.push(
            wide(
                centred(
                    cx,
                    swiftly_l10n::tr("Oder selbst wählen"),
                    HEADING,
                    color::TEXT_SECONDARY,
                ),
                Alignment::LEADING,
            )
            .padding(ins(0.0, 22.0, MD, 22.0)),
        );
    }
    let lines = TILES
        .chunks(2)
        .map(|line| {
            Node::hstack(
                Align::Center,
                Some(MD),
                line.iter()
                    .map(|(i, k)| kind_tile(cx, icons, f, *i, *k))
                    .collect(),
            )
        })
        .collect();
    grid.push(Node::vstack(Align::Center, Some(MD), lines));
    b.push(
        Node::vstack(Align::Start, Some(0.0), grid)
            .frame(Some(COL - 2.0 * GROUP_MARGIN), None, Alignment::TOP)
            .padding(ins(GROUP_MARGIN, 0.0, 0.0, 0.0)),
    );
    let mut p = Page::new(s, b).bright().dock(vec![link(
        cx,
        f,
        "byaddress",
        swiftly_l10n::tr("Adresse eingeben"),
        false,
    )]);
    p.back = !first;
    p
}

/// "Erweitert" on the address page (`AdvancedSection`): the fold, the core's intro, one row per header with its name, its
/// value and the cross, and the button for one more.
fn advanced(cx: &Cx, icons: &Icons, f: &Fm, s: &LoginFlowState, p: &Parts, field: Field) -> Node {
    let m = &p.mac;
    let mut b = vec![wide(
        forms::tappable(
            Node::hstack(
                Align::Center,
                Some(4.0),
                vec![
                    centred(
                        cx,
                        swiftly_l10n::tr("Erweitert"),
                        SMALL,
                        color::TEXT_SECONDARY,
                    ),
                    icons.node(
                        if m.advanced {
                            "caret-down"
                        } else {
                            "caret-right"
                        },
                        11.0,
                        true,
                        paint(color::TEXT_SECONDARY),
                    ),
                ],
            )
            .frame(None, Some(44.0), Alignment::CENTER),
            f,
            "adv:toggle",
            8.0,
        )
        .hover_grow(),
        Alignment::CENTER,
    )];
    if m.advanced {
        if let Some(intro) = &s.headers_intro {
            b.push(wide(
                text(
                    cx,
                    intro,
                    SMALL,
                    color::TEXT_TERTIARY,
                    None,
                    swiftly_text::Align::Start,
                ),
                Alignment::LEADING,
            ));
        }
        for (i, (name, value)) in m.headers.iter().enumerate() {
            let input = |key: String, ph: &str, value: &str, secret: bool, at: Field| {
                cat_field(
                    cx,
                    icons,
                    f,
                    &key,
                    "",
                    ph,
                    value,
                    secret,
                    field == at,
                    p.edit.as_ref(),
                    None,
                )
            };
            let remove = forms::tappable(
                icons
                    .node("x", 18.0, true, paint(color::TEXT_TERTIARY))
                    .frame(Some(44.0), Some(44.0), Alignment::CENTER)
                    .a11y_label(
                        swiftly_ui::a11y::Role::Button,
                        swiftly_l10n::tr("Header entfernen"),
                    ),
                f,
                &format!("adv:del:{i}"),
                22.0,
            )
            .hover_grow();
            let mut rows = vec![Node::hstack(
                Align::Center,
                Some(SM),
                vec![
                    input(
                        format!("field:hn{i}"),
                        swiftly_l10n::tr("Name"),
                        name,
                        false,
                        Field::HName(i),
                    ),
                    input(
                        format!("field:hv{i}"),
                        swiftly_l10n::tr("Wert"),
                        value,
                        true,
                        Field::HValue(i),
                    ),
                    remove,
                ],
            )];
            if swiftly_jellyfin::OwnHeaders::is_locked(name) {
                rows.push(text(
                    cx,
                    swiftly_l10n::tr("Den setzt Swiftly selbst."),
                    SMALL,
                    crate::look_glow::warning(),
                    None,
                    swiftly_text::Align::Start,
                ));
            }
            b.push(top(
                wide(
                    Node::vstack(Align::Start, Some(SM), rows),
                    Alignment::LEADING,
                ),
                4.0,
            ));
        }
        b.push(top(
            secondary(
                cx,
                icons,
                f,
                "adv:add",
                swiftly_l10n::tr("Header hinzufügen"),
                Some("plus"),
            ),
            4.0,
        ));
    }
    Node::vstack(Align::Start, Some(SM), b)
}

/// "Wo steht dein Server?".
fn address(cx: &Cx, icons: &Icons, f: &Fm, v: &FlowView, p: &Parts, field: Field) -> Page {
    let s = &v.state;
    let mut b = vec![
        slot(s.kind.map(|k| kind_mark(cx, icons, k))),
        title_of(cx, s),
    ];
    b.push(top(
        cat_field(
            cx,
            icons,
            f,
            "field:addr",
            "globe",
            swiftly_l10n::tr("Adresse"),
            &p.address,
            false,
            field == Field::Address,
            p.edit.as_ref(),
            None,
        )
        .offset(v.shift, 0.0, swiftly_ui::Motion::Instant),
        BLOCK,
    ));
    b.extend(error_line(cx, s.error.as_deref()));
    b.push(top(advanced(cx, icons, f, s, p, field), SM));
    let connect = swiftly_l10n::tr("Verbinden");
    Page::new(s, b).dock(vec![if s.working {
        busy_button(icons, v.ring, connect)
    } else {
        cat_primary(cx, f, "connect", connect, true)
    }])
}

/// Checking, found and the http question share one page, so the card fills in and the dialog opens over it.
fn check(cx: &Cx, icons: &Icons, f: &Fm, v: &FlowView) -> Page {
    let s = &v.state;
    let kind = s
        .kind
        .or_else(|| s.server_card.as_ref().map(|c| c.kind))
        .unwrap_or(ServerKind::Jellyfin);
    let asks = s.step == S::Insecure;
    let title = title_of(cx, s);
    let b = vec![
        slot(None),
        if asks {
            title
                .opacity(0.0, swiftly_ui::Motion::Instant)
                .a11y_hidden()
        } else {
            title
        },
        top(
            server_card(
                cx,
                icons,
                kind,
                s.server_card.as_ref().filter(|_| s.step != S::Checking),
                s.insecure_host.as_deref().unwrap_or(&s.address),
            ),
            BLOCK,
        ),
    ];
    let button = if s.step == S::Found {
        cat_primary(cx, f, "continue", swiftly_l10n::tr("Weiter"), true)
    } else {
        busy_button(icons, v.ring, swiftly_l10n::tr("Verbinden"))
    };
    let page = Page::new(s, b).dock(vec![button]);
    if s.step == S::Checking {
        page.bright()
    } else {
        page
    }
}

/// The http question over the dimmed page (`SwiftlyAskDialog`): two buttons, the calm one first.
fn ask(cx: &Cx, icons: &Icons, f: &Fm, env: &Env, s: &LoginFlowState) -> Node {
    let mut rows = vec![centred(cx, &s.title, CARD_HEAD, color::TEXT_PRIMARY)];
    if let Some(cause) = s.error.as_deref().or(s.line.as_deref()) {
        rows.push(centred(cx, cause, SMALL, color::TEXT_SECONDARY));
    }
    let half = (320.0 - 44.0 - 10.0) / 2.0;
    rows.push(top(
        Node::hstack(
            Align::Center,
            Some(10.0),
            vec![
                secondary(
                    cx,
                    icons,
                    f,
                    "insecure:decline",
                    swiftly_l10n::tr("Abbrechen"),
                    None,
                )
                .frame(Some(half), None, Alignment::CENTER),
                cat_primary(cx, f, "insecure:allow", swiftly_l10n::tr("Verbinden"), true).frame(
                    Some(half),
                    None,
                    Alignment::CENTER,
                ),
            ],
        ),
        SM,
    ));
    let card = Node::vstack(Align::Center, Some(MD), rows)
        .padding(ins(22.0, 22.0, 22.0, 22.0))
        .frame(Some(320.0), None, Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_CONTROL), swiftly_ui::corner::CARD),
            Alignment::CENTER,
        );
    // The page under the question takes no tap.
    Node::rect(paint(color::SURFACE_OVERLAY), 0.0)
        .frame(Some(env.size.w), Some(env.size.h), Alignment::CENTER)
        .on_tap_silent("asking")
        .overlay(card, Alignment::CENTER)
}

/// The server page of a Plex account that has none (`noPlexServer`).
fn no_plex_server(s: &LoginFlowState) -> bool {
    s.step == S::PlexServers && s.servers.is_empty()
}

/// Not reachable, certificate, wrong kind, Plex failed or without a server, not saved: the cause on a card, what to do
/// under it.
fn problem(cx: &Cx, icons: &Icons, f: &Fm, s: &LoginFlowState) -> Page {
    let of_plex = s.step == S::PlexFailed || no_plex_server(s);
    let kind = s
        .wrong_kind
        .or(s.kind)
        .or(of_plex.then_some(ServerKind::Plex));
    // Unreachable, certificate and the Plex problems: the cause stands on the card, so the title stands alone.
    let on_card = of_plex || matches!(s.step, S::Unreachable | S::Certificate);
    let title = if on_card {
        top(
            title_block(cx, Some(&s.title), None, s.account.as_deref(), None),
            TITLE_GAP,
        )
    } else {
        title_of(cx, s)
    };
    let mut b = vec![slot(kind.map(|k| kind_mark(cx, icons, k))), title];
    b.push(top(
        match (s.step, &s.server_card) {
            (S::WrongKind, Some(card)) => server_card(
                cx,
                icons,
                kind.unwrap_or(ServerKind::Jellyfin),
                Some(card),
                &s.address,
            ),
            _ => {
                let symbol = match s.step {
                    S::Unreachable => "wifi-x",
                    S::Certificate => "warning",
                    _ => "circle-alert",
                };
                let head = s
                    .certificate_host
                    .as_deref()
                    .or(s.server_card.as_ref().map(|c| c.name.as_str()))
                    .unwrap_or(if s.address.is_empty() {
                        &s.user
                    } else {
                        &s.address
                    });
                let cause = if on_card {
                    s.line.as_deref().or(s.error.as_deref())
                } else {
                    s.error.as_deref()
                };
                status_card(cx, icons, symbol, head, cause)
            }
        },
        BLOCK,
    ));
    let again = || cat_primary(cx, f, "retry", swiftly_l10n::tr("Erneut versuchen"), true);
    Page::new(s, b).dock(match s.step {
        S::WrongKind => vec![
            cat_primary(cx, f, "switch", swiftly_l10n::tr("Weiter"), true),
            link(cx, f, "other", swiftly_l10n::tr("Andere Adresse"), false),
        ],
        S::PlexFailed | S::SaveFailed => vec![again()],
        S::PlexServers => vec![
            cat_primary(
                cx,
                f,
                "plexagain",
                swiftly_l10n::tr("Noch mal suchen"),
                true,
            ),
            link(
                cx,
                f,
                "plexother",
                swiftly_l10n::tr("Anderes Plex-Konto"),
                false,
            ),
        ],
        _ => vec![
            again(),
            link(cx, f, "other", swiftly_l10n::tr("Adresse ändern"), true),
        ],
    })
}

/// "Wer schaut?" (`LoginWhoPage`): the people as round pictures, up to three a line, "Andere Person" last.
fn who(cx: &Cx, icons: &Icons, f: &Fm, s: &LoginFlowState, hub: &crate::hub::HubSlot) -> Page {
    const FACE: f32 = 140.0;
    let mut b = vec![
        slot(s.kind.map(|k| kind_mark(cx, icons, k))),
        title_of(cx, s),
    ];
    let tile = |key: &str, face: Node, name: &str, ink: Colour| {
        let n = Node::vstack(
            Align::Center,
            Some(SM),
            vec![
                face,
                text(cx, name, CHIP, ink, Some(2), swiftly_text::Align::Center),
            ],
        )
        .frame(Some(FACE + 12.0), None, Alignment::TOP);
        forms::tappable(n, f, key, 14.0)
    };
    let mut cells: Vec<Node> = s
        .public_users
        .iter()
        .map(|u| {
            tile(
                &format!("user:{}", u.row_key),
                person(cx, hub, &u.name, u.image.as_deref(), FACE),
                &u.name,
                color::TEXT_PRIMARY,
            )
        })
        .collect();
    let plus = icons
        .node("plus", 20.0, false, paint(color::TEXT_SECONDARY))
        .frame(Some(FACE), Some(FACE), Alignment::CENTER)
        .overlay(
            Node::rect(swiftly_render::Color::CLEAR, FACE / 2.0).paint(swiftly_ui::Paint::Stroke {
                color: paint(color::BORDER_HAIRLINE),
                width: 1.5,
                radius: FACE / 2.0,
            }),
            Alignment::CENTER,
        );
    cells.push(tile(
        "otheruser",
        plus,
        swiftly_l10n::tr("Andere Person"),
        color::TEXT_SECONDARY,
    ));
    // The rows are built by hand: a last row with fewer tiles stands in the middle.
    let mut rows = Vec::new();
    while !cells.is_empty() {
        let rest = cells.split_off(cells.len().min(3));
        rows.push(Node::hstack(
            Align::Start,
            Some(16.0),
            std::mem::replace(&mut cells, rest),
        ));
    }
    b.push(top(
        Node::vstack(Align::Center, Some(TITLE_GAP), rows),
        BLOCK,
    ));
    if s.quick_connect {
        b.push(top(
            link(
                cx,
                f,
                "quick",
                swiftly_l10n::tr("Mit Quick Connect anmelden"),
                true,
            ),
            XL,
        ));
    }
    Page::new(s, b)
}

/// The password (`LoginPasswordPage`): a known person as a big picture with the name as the title, else the kind's mark and
/// a name field; "Anmelden" is never dead, the core names what is missing.
fn password(cx: &Cx, icons: &Icons, f: &Fm, v: &FlowView, p: &Parts, field: Field) -> Page {
    let s = &v.state;
    let mut b = Vec::new();
    if s.user_editable {
        b.push(slot(s.kind.map(|k| kind_mark(cx, icons, k))));
        b.push(title_of(cx, s));
        b.push(top(
            cat_field(
                cx,
                icons,
                f,
                "field:user",
                "circle-user",
                swiftly_l10n::tr("Benutzername"),
                &p.user,
                false,
                field == Field::User,
                p.edit.as_ref(),
                None,
            ),
            BLOCK,
        ));
    } else {
        // The letter, as on the Mac: this page never shows the picture.
        b.push(slot(Some(person(cx, &p.mac.hub.0, &s.user, None, SLOT))));
        b.push(top(
            title_block(cx, Some(&s.user), None, None, None),
            TITLE_GAP,
        ));
    }
    let shown = if v.reveal {
        p.password.clone()
    } else {
        "\u{2022}".repeat(s.password_length as usize)
    };
    // The eye only while there is something to show (`SwiftlyField.showsEye`).
    let eye = (s.password_length > 0).then(|| {
        let (symbol, label) = if v.reveal {
            ("eye-slash", swiftly_l10n::tr("Passwort verbergen"))
        } else {
            ("eye", swiftly_l10n::tr("Passwort zeigen"))
        };
        forms::tappable(
            icons
                .node(symbol, 17.0, false, paint(color::TEXT_PRIMARY))
                .frame(Some(FIELD_BUTTON), Some(FIELD_BUTTON), Alignment::CENTER)
                .a11y_label(swiftly_ui::a11y::Role::Button, label),
            f,
            "eye",
            8.0,
        )
    });
    b.push(top(
        cat_field(
            cx,
            icons,
            f,
            "field:pass",
            "lock",
            swiftly_l10n::tr("Passwort"),
            &shown,
            !v.reveal,
            field == Field::Password,
            p.edit.as_ref(),
            eye,
        )
        .offset(v.shift, 0.0, swiftly_ui::Motion::Instant),
        if s.user_editable { MD } else { XL },
    ));
    b.extend(error_line(cx, s.error.as_deref()));
    if s.quick_connect {
        b.push(top(
            link(
                cx,
                f,
                "quick",
                swiftly_l10n::tr("Mit Quick Connect anmelden"),
                true,
            ),
            SM,
        ));
    }
    let sign_in = swiftly_l10n::tr("Anmelden");
    Page::new(s, b).dock(vec![if s.working {
        busy_button(icons, v.ring, sign_in)
    } else {
        cat_primary(cx, f, "signin", sign_in, true)
    }])
}

/// Quick Connect (`LoginCodePage`): title, code, wait line and "Code kopieren" stand together in the middle.
fn code(cx: &Cx, icons: &Icons, f: &Fm, s: &LoginFlowState) -> Page {
    let waits: Option<&CodeWaitPart> = s.code.as_ref().filter(|c| !c.gave_up);
    let mut b: Vec<Node> = s
        .kind
        .map(|k| kind_mark(cx, icons, k))
        .into_iter()
        .collect();
    let line = waits.map(|c| c.hint.as_str()).or(s.line.as_deref());
    b.push(top(
        title_block(cx, Some(&s.title), line, s.account.as_deref(), None),
        if s.kind.is_some() { TITLE_GAP } else { 0.0 },
    ));
    let mut dock = Vec::new();
    match waits {
        Some(c) => {
            let shown = c.code.as_deref().unwrap_or_default();
            b.push(top(code_cells(cx, shown, 6, Some(3)), BLOCK));
            b.push(top(
                tabular_text(
                    cx,
                    &c.wait_line,
                    SMALL,
                    color::TEXT_SECONDARY,
                    None,
                    swiftly_text::Align::Center,
                ),
                TITLE_GAP,
            ));
            if c.code.is_some() {
                b.push(top(
                    secondary(
                        cx,
                        icons,
                        f,
                        "copy",
                        swiftly_l10n::tr("Code kopieren"),
                        Some("copy"),
                    ),
                    BLOCK,
                ));
            }
        }
        None => b.push(top(
            status_card(cx, icons, "circle-alert", &s.title, s.error.as_deref()),
            BLOCK,
        )),
    }
    if s.code.as_ref().is_some_and(|c| c.gave_up) {
        dock.push(cat_primary(
            cx,
            f,
            "newcode",
            swiftly_l10n::tr("Neuen Code holen"),
            true,
        ));
        dock.push(link(cx, f, "back", swiftly_l10n::tr("Anmelden"), false));
    }
    Page::new(s, b).dock(dock).bright().middle()
}

/// "Hallo, <Name>": the one moment after sign-in.
fn hello(cx: &Cx, v: &FlowView, hub: &crate::hub::HubSlot) -> Page {
    let s = &v.state;
    let image = s
        .public_users
        .iter()
        .find(|u| u.name == s.user)
        .and_then(|u| u.image.as_deref())
        .or_else(|| {
            s.profiles
                .iter()
                .find(|p| p.name == s.user)
                .and_then(|p| p.image.as_deref())
        })
        // Not picked from the people or shown there without one: the account's own (`helloImage`).
        .or(v.hello_image.as_deref());
    let place: Vec<&str> = [
        s.server_card.as_ref().map(|c| c.name.as_str()),
        s.server_card
            .as_ref()
            .map(|c| c.kind)
            .or(s.kind)
            .map(kind_name),
    ]
    .into_iter()
    .flatten()
    .collect();
    let place = place.join(" \u{00B7} ");
    let b = vec![
        person(cx, hub, &s.user, image, 128.0),
        top(
            title_block(
                cx,
                Some(&s.title),
                Some(s.line.as_deref().unwrap_or(&place)),
                s.account.as_deref(),
                s.note.as_deref(),
            ),
            XL,
        ),
    ];
    let mut p = Page::new(s, b).bright().middle();
    p.back = false;
    p
}

/// One Plex Home profile (`SwiftlyPerson`): 84 across, a small lock before the name of a protected one.
fn profile(cx: &Cx, icons: &Icons, f: &Fm, p: &LoginPlexProfile, w: f32) -> Node {
    let (name, locked) = (p.name.as_str(), p.protected);
    let hub = crate::hub::HubSlot::default();
    let mut words = Vec::new();
    if locked {
        words.push(icons.node("lock", 12.0, true, paint(color::TEXT_PRIMARY)));
    }
    words.push(text(
        cx,
        name,
        CHIP,
        color::TEXT_PRIMARY,
        Some(2),
        swiftly_text::Align::Center,
    ));
    let n = Node::vstack(
        Align::Center,
        Some(SM),
        vec![
            person(cx, &hub, name, None, 84.0),
            Node::hstack(Align::Center, Some(4.0), words),
        ],
    )
    .frame(Some(w), None, Alignment::TOP);
    forms::tappable(n, f, &format!("profile:{}", p.row_key), 14.0)
}

/// The line under a Plex server: what a click on it came to, else whose it is and where it can be reached.
fn server_line(sv: &LoginPlexServer) -> String {
    if sv.connecting {
        return swiftly_l10n::tr("Verbinden…").to_owned();
    }
    if sv.unreachable {
        return swiftly_l10n::tr("Antwortet gerade nicht. Versuch es noch mal.").to_owned();
    }
    let owner = match sv.shared_by.as_deref().filter(|x| !x.is_empty()) {
        Some(x) => swiftly_l10n::t_args("Von %@ freigegeben", &[x.into()]),
        None => swiftly_l10n::tr("Dein Server").to_owned(),
    };
    let place = if !sv.online {
        swiftly_l10n::tr("laut Plex offline")
    } else if sv.local {
        swiftly_l10n::tr("im WLAN")
    } else {
        swiftly_l10n::tr("über das Internet")
    };
    format!("{owner} \u{00B7} {place}")
}

/// Plex: the link code, then profiles, PIN and server.
fn plex(cx: &Cx, icons: &Icons, f: &Fm, v: &FlowView) -> Page {
    let s = &v.state;
    let links = s.step == S::PlexLink;
    let mut b = vec![
        slot(Some(kind_mark(cx, icons, ServerKind::Plex))),
        if links {
            top(
                title_block(cx, Some(&s.title), None, s.account.as_deref(), None),
                TITLE_GAP,
            )
        } else {
            title_of(cx, s)
        },
    ];
    let mut dock = Vec::new();
    match s.step {
        S::PlexLink => {
            if let Some(l) = &s.plex_link {
                b.push(top(
                    match &l.code {
                        Some(c) => code_cells(cx, c, c.chars().count(), None),
                        None => ring(icons, v.ring, color::TEXT_PRIMARY),
                    },
                    BLOCK,
                ));
                for (x, st) in [(&s.line, BODY), (&s.note, CAPTION)] {
                    if let Some(x) = x {
                        b.push(top(centred(cx, x, st, color::TEXT_SECONDARY), TITLE_GAP));
                    }
                }
                dock.push(cat_primary(
                    cx,
                    f,
                    "plexopen",
                    swiftly_l10n::tr("Plex öffnen"),
                    true,
                ));
            }
        }
        S::PlexProfiles => {
            // `SwiftlyPeople`: three equal columns, filled from the left.
            let w = (COL - 32.0) / 3.0;
            let rows = s
                .profiles
                .chunks(3)
                .map(|line| {
                    Node::hstack(
                        Align::Start,
                        Some(16.0),
                        line.iter().map(|p| profile(cx, icons, f, p, w)).collect(),
                    )
                })
                .collect();
            b.push(top(
                wide(
                    Node::vstack(Align::Start, Some(TITLE_GAP), rows),
                    Alignment::LEADING,
                ),
                BLOCK,
            ));
        }
        S::PlexPin => {
            if let Some(pin) = &s.pin {
                let cell = |i: u32| {
                    let mut n = Node::rect(paint(color::SURFACE_CONTROL), FIELD_RADIUS);
                    if !pin.checking && i == pin.filled.min(3) {
                        n = n.overlay(
                            Node::rect(swiftly_render::Color::CLEAR, FIELD_RADIUS).paint(
                                swiftly_ui::Paint::Stroke {
                                    color: paint(color::TEXT_PRIMARY),
                                    width: 2.0,
                                    radius: FIELD_RADIUS,
                                },
                            ),
                            Alignment::CENTER,
                        );
                    }
                    let n = n.frame(Some(56.0), Some(64.0), Alignment::CENTER);
                    if i < pin.filled {
                        n.overlay(
                            Node::rect(paint(color::TEXT_PRIMARY), 7.0).frame(
                                Some(14.0),
                                Some(14.0),
                                Alignment::CENTER,
                            ),
                            Alignment::CENTER,
                        )
                    } else {
                        n
                    }
                };
                b.push(top(
                    Node::hstack(Align::Center, Some(MD), (0..4).map(cell).collect())
                        .a11y_label(
                            swiftly_ui::a11y::Role::PasswordField,
                            swiftly_l10n::tr("PIN"),
                        )
                        .key("pinboxes")
                        .offset(v.shift, 0.0, swiftly_ui::Motion::Instant),
                    BLOCK,
                ));
                // The core's line: the wrong PIN until the next digit, or that it is being checked.
                let line = pin.locked.as_deref().unwrap_or(&pin.hint);
                if pin.wrong || pin.locked.is_some() {
                    b.extend(error_line(cx, Some(line)));
                } else if !line.is_empty() {
                    b.push(top(centred(cx, line, SMALL, color::TEXT_SECONDARY), SM));
                }
            }
            b.extend(error_line(cx, s.error.as_deref()));
        }
        S::PlexServers => {
            let busy = s.servers.iter().any(|sv| sv.connecting);
            let rows = s
                .servers
                .iter()
                .map(|sv| {
                    let key = format!("server:{}", sv.row_key);
                    let line = server_line(sv);
                    // One server is tried at a time; the others are locked until it has answered.
                    if sv.connecting {
                        let turn = Trail::Node(ring(icons, v.ring, color::TEXT_SECONDARY));
                        return forms::row_ex(
                            cx,
                            icons,
                            f,
                            &key,
                            "hard-drives",
                            &sv.name,
                            Some(&line),
                            turn,
                            true,
                            false,
                        );
                    }
                    let row = if sv.unreachable {
                        forms::row_failed
                    } else {
                        forms::row
                    };
                    row(
                        cx,
                        icons,
                        f,
                        &key,
                        "hard-drives",
                        &sv.name,
                        Some(&line),
                        Trail::Chevron,
                        !busy,
                    )
                })
                .collect();
            // `SettingGroup(title: "")`: the empty heading keeps its line and the gap under it.
            let above = GROUP_MARGIN + EMPTY_HEADING + forms::mac::TITLE_BOTTOM;
            b.push(top(group(cx, f, "", above, rows), BLOCK));
        }
        _ => b.push(top(ring(icons, v.ring, color::TEXT_PRIMARY), BLOCK)),
    }
    let page = Page::new(s, b).dock(dock);
    if links { page.bright() } else { page }
}

/// "Anmelden" again after the server dropped the sign-in.
fn sign_in_again(cx: &Cx, icons: &Icons, f: &Fm, s: &LoginFlowState) -> Page {
    let b = vec![
        slot(s.kind.map(|k| kind_mark(cx, icons, k))),
        title_of(cx, s),
        top(
            // A new account has no name yet: the address stands alone.
            if s.user.is_empty() {
                status_card(cx, icons, "circle-user", &s.address, None)
            } else {
                status_card(cx, icons, "circle-user", &s.user, Some(&s.address))
            },
            BLOCK,
        ),
    ];
    Page::new(s, b).dock(vec![cat_primary(
        cx,
        f,
        "again",
        swiftly_l10n::tr("Anmelden"),
        true,
    )])
}

/// The desktop picture of the core's step.
pub(crate) fn view(v: &FlowView, p: &Parts, env: &Env, cx: &Cx, icons: &Icons, f: &Fm) -> Node {
    let s = &v.state;
    let hub = &p.mac.hub.0;
    crate::hub::HubSlotExt::begin_build(hub);
    ZOOM.set(if p.cover {
        1.0
    } else {
        crate::desk::BASE_FACTOR
    });
    // The groups are the settings' ones: rows of at least 52.
    let f = &Fm { place: true, ..*f };
    let field = field_on(s, p.field).unwrap_or(p.field);
    let page = match s.step {
        S::Welcome => welcome(cx, icons, f, s, p),
        S::Address => address(cx, icons, f, v, p, field),
        S::Checking | S::Found | S::Insecure => check(cx, icons, f, v),
        S::WrongKind | S::Unreachable | S::Certificate | S::PlexFailed | S::SaveFailed => {
            problem(cx, icons, f, s)
        }
        S::PlexServers if no_plex_server(s) => problem(cx, icons, f, s),
        S::Who => who(cx, icons, f, s, hub),
        S::Password => password(cx, icons, f, v, p, field),
        S::Code => code(cx, icons, f, s),
        S::WelcomeIn | S::Done => hello(cx, v, hub),
        S::PlexOpening
        | S::PlexLink
        | S::PlexLoading
        | S::PlexProfiles
        | S::PlexPin
        | S::PlexServers => plex(cx, icons, f, v),
        S::SignInAgain => sign_in_again(cx, icons, f, s),
    };
    let page = frame(cx, icons, f, env, page, p.cover);
    if s.step == S::Insecure {
        page.overlay(ask(cx, icons, f, env, s), Alignment::CENTER)
    } else {
        page
    }
}

/// Every key of the page that means an intent now, with that intent. The rows of the lists the core answers with go by their
/// `row_key`, not by their place: a list that grew or was sorted anew under the pointer still gives the row that was meant.
fn taps(s: &LoginFlowState) -> Vec<(String, I)> {
    let retry = if s.step == S::PlexFailed {
        I::PlexSearchAgain
    } else {
        I::Retry
    };
    let mut all: Vec<(String, I)> = [
        ("connect", I::Connect),
        ("continue", I::FoundContinue),
        ("cancel", I::Cancel),
        ("switch", I::SwitchKind),
        ("other", I::OtherAddress),
        ("retry", retry),
        ("plexagain", I::PlexSearchAgain),
        ("plexother", I::PlexOtherAccount),
        ("insecure:allow", I::Answer { allow: true }),
        ("insecure:decline", I::Answer { allow: false }),
        ("otheruser", I::OtherUser),
        ("signin", I::SignIn),
        ("again", I::Continue),
        ("quick", I::UseQuickConnect),
        ("newcode", I::UseQuickConnect),
        ("back", I::Back),
        // The core reads the kind off the server's own answer.
        (
            "byaddress",
            I::PickKind {
                kind: ServerKind::Swiftly,
            },
        ),
    ]
    .into_iter()
    .map(|(key, intent)| (key.to_owned(), intent))
    .collect();
    all.extend(
        TILES
            .iter()
            .map(|(i, kind)| (format!("kind:{i}"), I::PickKind { kind: *kind })),
    );
    all.extend(s.found.iter().map(|c| {
        (
            format!("found:{}", c.row_key),
            I::PickFound { card: c.clone() },
        )
    }));
    all.extend(s.public_users.iter().map(|u| {
        (
            format!("user:{}", u.row_key),
            I::PickUser { id: u.id.clone() },
        )
    }));
    all.extend(s.profiles.iter().map(|p| {
        (
            format!("profile:{}", p.row_key),
            I::PlexPickProfile { id: p.id.clone() },
        )
    }));
    all.extend(s.servers.iter().enumerate().map(|(i, sv)| {
        (
            format!("server:{}", sv.row_key),
            I::PlexTapServer { index: i as u32 },
        )
    }));
    all
}

/// The intent of a tap (`None`: not one of the flow). A tap carries only the hash of its key, so it is compared with the keys
/// the state has now ([`taps`]); there is no second list of keys that could miss one.
pub(crate) fn tapped(s: &LoginFlowState, tap: &Action) -> Option<I> {
    taps(s)
        .into_iter()
        .find(|(key, _)| *tap == Action::from(key.as_str()))
        .map(|(_, intent)| intent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_uniffi::WhoUserInfo;

    fn user(id: &str, row_key: &str) -> WhoUserInfo {
        WhoUserInfo {
            id: id.into(),
            name: id.into(),
            image: None,
            passwordless: false,
            row_key: row_key.into(),
        }
    }
    fn server(row_key: &str) -> LoginPlexServer {
        LoginPlexServer {
            id: "s".into(),
            name: "Wohnzimmer".into(),
            shared_by: None,
            local: true,
            online: true,
            row_key: row_key.into(),
            connecting: false,
            unreachable: false,
        }
    }

    #[test]
    fn the_line_of_a_plex_server_says_what_a_click_came_to_else_whose_it_is() {
        swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse("de")));
        let mut sv = server("s");
        assert_eq!(server_line(&sv), "Dein Server \u{b7} im WLAN");
        sv.local = false;
        sv.shared_by = Some("Oma".into());
        assert_eq!(
            server_line(&sv),
            "Von Oma freigegeben \u{b7} über das Internet"
        );
        sv.online = false;
        assert_eq!(
            server_line(&sv),
            "Von Oma freigegeben \u{b7} laut Plex offline"
        );
        sv.unreachable = true;
        assert_eq!(
            server_line(&sv),
            "Antwortet gerade nicht. Versuch es noch mal."
        );
        sv.connecting = true;
        assert_eq!(server_line(&sv), "Verbinden…");
    }

    #[test]
    fn a_row_is_found_by_its_key_wherever_it_stands() {
        let mut s = LoginFlowState {
            public_users: vec![user("anna", "anna"), user("ben", "ben")],
            servers: vec![server("s"), server("s#2")],
            ..swiftly_uniffi::LoginFlowModel::new(LoginFlowEntry::FirstRun, "de".into()).state()
        };
        let picked = |s: &LoginFlowState| match tapped(s, &Action::from("user:ben")) {
            Some(I::PickUser { id }) => id,
            _ => panic!("no row"),
        };
        assert_eq!(picked(&s), "ben");
        // Somebody joined the list before the click arrived.
        s.public_users.insert(0, user("aaron", "aaron"));
        assert_eq!(picked(&s), "ben");
        assert!(
            tapped(&s, &Action::from("user:1")).is_none(),
            "a place is no key"
        );
        assert!(matches!(
            tapped(&s, &Action::from("server:s#2")),
            Some(I::PlexTapServer { index: 1 })
        ));
        assert!(tapped(&s, &Action::from("server:gone")).is_none());
    }
}
