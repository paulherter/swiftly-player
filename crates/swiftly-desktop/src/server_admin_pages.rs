//! The pages of the server management on the desktop: the server page (`ServerAdminPart`), the log pages
//! (`ServerLogsPart`) and the Profile row. Everything shown comes from the core's finished page objects (counts, task
//! progress, stream cards, load and drives, the actions with their texts, the question before a restart); this file only
//! places them with the desktop's form components. Two columns where the window allows it (`forms::settings_page`).
//!
//! Keys: `admin:scan`, `admin:restart`, `admin:logs`, `admin:retry`, `admin:stop-task:{id}`, `admin:stop-stream:{session}`,
//! `admin:ask.ok`, `admin:ask.cancel`, `admin:ask.message` (the field), `load.close` (a click beside the question), `admin:log:{i}`, `go:management` (the Profile row), `hub:tab:{n}` (the tab row). Every stream card has the key
//! `admin:card:{id}` (session and title), so a card that stays keeps its poster while the numbers move.

use crate::browse::wide;
use crate::forms::{self, Cols, Fm, Trail};
use crate::home::{ins, tabular_text, text};
use crate::hub::HubSlot;
use crate::management_hub::Dest;
use crate::server_admin_link::poster_address;
use std::sync::Arc;
use swiftly_design::tokens_generated::color;
use swiftly_images::ImageAddress;
use swiftly_layout::{Align, Alignment};
use swiftly_render::Color;
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, Node};
use swiftly_vm::{
    ImageKind, ImageRef, ProfileEntry, ProfileEntryKind, ServerAction, ServerActionKind,
    ServerAdminAsk, ServerAdminPage, ServerAdminPart, ServerAdminState, ServerBadgeKind,
    ServerLoadView, ServerLogsPart, ServerLogsState, ServerStreamCard,
};

pub(crate) mod log_text;

/// What the pages draw (part of the settings screen's `Parts`: a change rebuilds the page).
#[derive(Clone, PartialEq)]
pub struct AdminView {
    /// The server page.
    pub part: Arc<ServerAdminPart>,
    /// The log pages.
    pub logs: Arc<ServerLogsPart>,
    /// The text of the open log file, and the bytes of it that are marked.
    pub(crate) log: std::rc::Rc<log_text::LogText>,
    /// See `log`.
    pub(crate) marked: Option<std::ops::Range<usize>>,
    /// For posters and viewer pictures.
    pub images: Option<ImageAddress>,
    /// The one Profile entry (`profile_entry`), when the account has one.
    pub entry: Option<ProfileEntry>,
    /// The management page's tab row with "Server" on (`management_hub::tabs`); empty for a single section.
    pub tabs: Vec<(Dest, String, bool)>,
    /// Where the click was that opened the question.
    pub at: Option<(f32, f32)>,
    /// How far the spinner in place of the resolutions has turned (0 to 1).
    pub turn: f32,
    /// The message to the viewer whose stream is stopped, as the administrator wrote it.
    pub message: swiftly_ui::field::FieldView,
}

/// The turn of a [`spinner`] at `now` ms: 0.9 s a round (`motion.spin`) in steps of a 60th of a second.
pub(crate) fn spinner_turn(now: f64) -> f32 {
    ((now / 900.0).fract() * 54.0).floor() as f32 / 54.0
}

/// `SwiftlySpinner`: three quarters of a white ring, 18 wide, 2 thick.
pub(crate) fn spinner(turn: f32) -> Node {
    let from = turn.rem_euclid(1.0);
    let to = from + 0.75;
    let part = |from: f32, to: f32| swiftly_ui::Paint::Arc {
        color: color(color::TEXT_PRIMARY),
        width: 2.0,
        from,
        to,
    };
    let ring = Node::rect(Color::CLEAR, 0.0).paint(part(from, to.min(1.0)));
    let ring = if to > 1.0 {
        ring.paint(part(0.0, to - 1.0))
    } else {
        ring
    };
    ring.frame(Some(18.0), Some(18.0), Alignment::CENTER)
}

/// The message field before there is a question.
pub(crate) fn no_message() -> swiftly_ui::field::FieldView {
    let editor = swiftly_text::TextEditor::multi_line();
    swiftly_ui::field::FieldState::new(editor).view("", false, 0.0)
}

/// `Theme.small` on the touch layout (Catalyst too): token `caption.default`, 13 pt.
const CAPTION: f32 = swiftly_design::tokens_generated::touch::TEXT_CAPTION_DEFAULT.size;

fn style(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// `Colors.originalWarning`: transcoding and a nearly full drive.
const WARNING: swiftly_design::Colour = swiftly_design::Colour {
    r: 0.910,
    g: 0.514,
    b: 0.227,
    a: 1.0,
    rgba8: 0xE883_3AFF,
};

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b, 1.0)
}

/// The Profile's one management group (`ProfileEntry`): "Verwaltung" for an administrator with what waits as its second
/// line and as the count, "Meine Anfragen" for everyone else with Seerr. The row opens the page behind it (`go:management`).
pub fn profile_group(cx: &Cx, icons: &Icons, f: &Fm, entry: &ProfileEntry, selected: bool) -> Node {
    let (symbol, trail) = match entry.kind {
        ProfileEntryKind::Admin if entry.count > 0 => {
            ("gauge", Trail::ValueChevron(entry.count.to_string()))
        }
        ProfileEntryKind::Admin => ("gauge", Trail::Chevron),
        ProfileEntryKind::Mine => ("arrow-circle-down", Trail::Chevron),
    };
    // `MacManagementEntry`: `SettingGroup` (its own `groupTop`) and `.padding(.top, Spacing.lg)` above it on the Mac.
    // Catalyst picture: the card stands 32 under the "Einstellungen" group (it was 44).
    let top = if f.form == crate::home::Form::Desktop {
        32.0
    } else {
        forms::GROUP_GAP
    };
    let row = forms::row_kb(
        cx,
        icons,
        f,
        "go:management",
        symbol,
        &entry.title,
        entry.under.as_deref(),
        trail,
        true,
    );
    // Reference is now Catalyst build 61: the card is 67.0 high (570 to 637), ours came out 66.43 (CoreText rounds the two
    // lines of the row to whole points, our line boxes are fractional), and its text block stands 588-621 where ours stood
    // 586-620: the 0.57 comes in as 1.5 above and -0.93 below.
    let row = if f.form == crate::home::Form::Desktop && f.place {
        row.padding(ins(1.5, 0.0, -0.93, 0.0))
    } else {
        row
    };
    // The row of the page in the place's right column stands on a lighter pill (`PadProfile.profileShown`).
    let row = if selected {
        row.background(
            Node::rect(crate::home::rgba(color::TEXT_PRIMARY, 0.18), 24.0),
            Alignment::CENTER,
        )
    } else {
        row
    };
    forms::setting_group(cx, f, "", top, vec![row])
}

/// The height of the tab row with its gap below.
const TAB_ROW_H: f32 = 46.0;

/// The tab row of the management page (`hub:tab:{n}`), the same capsules as the Seerr pages draw.
pub fn hub_tabs(cx: &Cx, tabs: &[(Dest, String, bool)]) -> Node {
    let pills: Vec<Node> = tabs
        .iter()
        .enumerate()
        .map(|(n, (_, label, on))| {
            let key = format!("hub:tab:{n}");
            let (fg, bg) = if *on {
                (color::SURFACE_BASE, color::TEXT_PRIMARY)
            } else {
                (color::TEXT_SECONDARY, color::SURFACE_CONTROL)
            };
            text(
                cx,
                label,
                style(13.0, 600),
                fg,
                Some(1),
                swiftly_text::Align::Start,
            )
            .padding(ins(7.0, 14.0, 7.0, 14.0))
            .background(Node::rect(color(bg), 16.0), Alignment::CENTER)
            .key(key.as_str())
            .on_tap(Action::from(key.as_str()))
            .a11y_label(swiftly_ui::a11y::Role::Button, label.clone())
        })
        .collect();
    Node::hstack(Align::Center, Some(8.0), pills).padding(ins(0.0, 0.0, 14.0, 0.0))
}

/// A progress line: `share` 0...1 of `w` points, 4 high, rounded.
fn bar(share: f64, w: f32, fill: Color) -> Node {
    let share = share.clamp(0.0, 1.0) as f32;
    let track = Node::rect(Color::new(1.0, 1.0, 1.0, 0.12), 2.0).frame(
        Some(w),
        Some(4.0),
        Alignment::LEADING,
    );
    if share <= 0.0 {
        return track;
    }
    track.overlay(
        Node::rect(fill, 2.0).frame(Some((w * share).max(4.0)), Some(4.0), Alignment::LEADING),
        Alignment::LEADING,
    )
}

fn accent() -> Color {
    color(crate::look_glow::accent())
}

/// A label on the left, a value on the right, the line under them (a task, the load, a drive).
fn meter_row(
    cx: &Cx,
    label: &str,
    value: &str,
    share: f64,
    w: f32,
    warn: bool,
    trail: Option<Node>,
) -> Node {
    let tone = if warn {
        color::STATE_ERROR
    } else {
        color::TEXT_SECONDARY
    };
    let head = Node::hstack(
        Align::Center,
        Some(8.0),
        vec![
            text(
                cx,
                label,
                style(15.0, 500),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .layout_priority(1.0),
            Node::rest(),
            tabular_text(
                cx,
                value,
                style(13.0, 400),
                tone,
                Some(1),
                swiftly_text::Align::End,
            ),
        ],
    );
    let line = bar(
        share,
        w - 32.0,
        if warn { color(WARNING) } else { accent() },
    );
    let col = Node::vstack(
        Align::Start,
        Some(10.0),
        vec![wide(head, Alignment::LEADING), line],
    );
    let col = col.padding(ins(14.0, 16.0, 14.0, 16.0));
    match trail {
        Some(t) => Node::hstack(
            Align::Center,
            Some(0.0),
            vec![wide(col, Alignment::LEADING), t],
        ),
        None => wide(col, Alignment::LEADING),
    }
}

/// "Server": the name with its version, then the counts and (when known) the resolutions in rows of three.
fn server_group(cx: &Cx, f: &Fm, page: &ServerAdminPage, col_w: f32) -> Node {
    let head = Node::hstack(
        Align::Center,
        Some(6.0),
        vec![
            text(
                cx,
                &page.name,
                style(15.0, 700),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .layout_priority(1.0),
            text(
                cx,
                &page.version,
                style(15.0, 500),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            Node::rest(),
        ],
    )
    .padding(ins(14.0, 16.0, 14.0, 16.0));
    let cell_w = ((col_w - 8.0 - 32.0) / 3.0).floor();
    let numbers = |list: &[swiftly_vm::ServerNumber]| -> Node {
        let cells = list
            .iter()
            .map(|n| {
                Node::vstack(
                    Align::Start,
                    Some(2.0),
                    vec![
                        tabular_text(
                            cx,
                            &n.text,
                            style(22.0, 700),
                            color::TEXT_PRIMARY,
                            Some(1),
                            swiftly_text::Align::Start,
                        ),
                        text(
                            cx,
                            &n.label,
                            style(13.0, 400),
                            color::TEXT_SECONDARY,
                            Some(1),
                            swiftly_text::Align::Start,
                        ),
                    ],
                )
                .frame(Some(cell_w), None, Alignment::LEADING)
            })
            .collect();
        wide(
            Node::hstack(Align::Start, Some(0.0), cells).padding(ins(14.0, 16.0, 14.0, 16.0)),
            Alignment::LEADING,
        )
    };
    let mut rows = vec![wide(head, Alignment::LEADING), numbers(&page.counts)];
    if !page.resolutions.is_empty() {
        rows.push(numbers(&page.resolutions));
    } else if page.resolutions_loading {
        // The counts come after the page itself (#69): a quiet dash holds their place.
        rows.push(wide(
            text(
                cx,
                "…",
                style(22.0, 700),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .padding(ins(0.0, 16.0, 14.0, 16.0)),
            Alignment::LEADING,
        ));
    }
    forms::setting_group_at(cx, f, &page.server_title, 0.0, rows, 0.0)
}

/// "Aufgaben": the running tasks with their progress, each with a button that asks before it stops the task.
fn tasks_group(cx: &Cx, icons: &Icons, f: &Fm, page: &ServerAdminPage, col_w: f32) -> Node {
    let rows = page
        .tasks
        .iter()
        .map(|t| {
            let stop = icons
                .node("x-circle", 22.0, true, color(color::TEXT_SECONDARY))
                .frame(Some(44.0), Some(44.0), Alignment::CENTER);
            let stop = forms::tappable_kb(stop, f, &format!("admin:stop-task:{}", t.id), 22.0)
                .hover_surface(
                    crate::home::rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                    22.0,
                )
                .padding(ins(0.0, 0.0, 0.0, 8.0));
            meter_row(
                cx,
                &t.name,
                t.progress_text.as_deref().unwrap_or(""),
                t.progress.unwrap_or(0.0),
                col_w - 8.0 - 52.0,
                false,
                Some(stop),
            )
        })
        .collect();
    forms::setting_group_at(cx, f, &page.tasks_title, 26.0, rows, 0.0)
}

fn badge_colour(kind: ServerBadgeKind) -> Color {
    match kind {
        ServerBadgeKind::Resolution => rgb(0.494, 0.231, 0.718),
        ServerBadgeKind::Range => rgb(0.471, 0.298, 0.157),
        ServerBadgeKind::Video => rgb(0.247, 0.298, 0.616),
        ServerBadgeKind::Audio => rgb(0.231, 0.231, 0.251),
    }
}

/// A poster through the hub (one picture per address, so a card that stays keeps its picture), else the plain ground.
fn poster(hub: &HubSlot, address: Option<&str>, w: f32, h: f32, radius: f32) -> Node {
    let hub = hub.borrow().clone();
    match (hub, address) {
        (Some(hub), Some(a)) => hub.node(
            Some(&ImageRef {
                address: a.to_owned(),
                kind: ImageKind::Poster,
                wanted_width: (w * 2.0) as u32,
                wanted_height: (h * 2.0) as u32,
            }),
            w,
            h,
            radius,
        ),
        _ => Node::rect(color(color::SURFACE_CONTROL), radius).frame(
            Some(w),
            Some(h),
            Alignment::CENTER,
        ),
    }
}

/// One "Wiedergaben" card: poster, title, who watches, badges, device, position, how it is delivered.
fn stream_card(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    hub: &HubSlot,
    images: Option<&ImageAddress>,
    s: &ServerStreamCard,
    col_w: f32,
) -> Node {
    let ph = if s.square_poster { 92.0 } else { 138.0 };
    let pic = poster(
        hub,
        images
            .and_then(|i| poster_address(i, &s.poster_id, s.poster_tag.as_deref(), ph))
            .as_deref(),
        92.0,
        ph,
        8.0,
    )
    .padding(ins(8.0, 8.0, 8.0, 8.0));
    let who = {
        let initial = s
            .user_name
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        let letter = || {
            text(
                cx,
                &initial,
                style(11.0, 600),
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::Center,
            )
        };
        let avatar = crate::hub::avatar_node(
            hub,
            s.user_image.as_ref().map(|i| i.address.as_str()),
            22.0,
            letter,
        )
        .frame(Some(22.0), Some(22.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 11.0),
            Alignment::CENTER,
        );
        Node::hstack(
            Align::Center,
            Some(6.0),
            vec![
                avatar,
                text(
                    cx,
                    &s.user_name,
                    style(13.0, 500),
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
            ],
        )
    };
    let stop = icons
        .node("x-circle", 20.0, true, color(color::TEXT_SECONDARY))
        .frame(Some(32.0), Some(32.0), Alignment::CENTER);
    let stop = forms::tappable_kb(
        stop,
        f,
        &format!("admin:stop-stream:{}", s.session_id),
        16.0,
    )
    .hover_surface(
        crate::home::rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
        16.0,
    );
    let mut title_line = vec![
        text(
            cx,
            &s.title,
            style(15.0, 700),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .layout_priority(1.0),
    ];
    if let Some(a) = &s.addition {
        title_line.push(text(
            cx,
            a,
            style(13.0, 500),
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        ));
    }
    title_line.push(Node::rest());
    title_line.push(who);
    title_line.push(stop);
    let mut col = vec![wide(
        Node::hstack(Align::Center, Some(8.0), title_line),
        Alignment::LEADING,
    )];
    if let Some(sub) = &s.subtitle {
        col.push(wide(
            text(
                cx,
                sub,
                style(13.0, 400),
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            Alignment::LEADING,
        ));
    }
    if !s.badges.is_empty() {
        let badges = s
            .badges
            .iter()
            .map(|b| {
                text(
                    cx,
                    &b.text,
                    style(11.0, 700),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Center,
                )
                .padding(ins(2.0, 7.0, 2.0, 7.0))
                .background(Node::rect(badge_colour(b.kind), 5.0), Alignment::CENTER)
            })
            .collect();
        col.push(wide(
            Node::hstack(Align::Center, Some(5.0), badges),
            Alignment::LEADING,
        ));
    }
    col.push(wide(
        text(
            cx,
            &s.device_line,
            style(12.0, 400),
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
        Alignment::LEADING,
    ));
    let content_w = col_w - 8.0 - 8.0 - 92.0 - 8.0 - 28.0;
    let glyph = icons.node(
        if s.paused { "pause" } else { "play" },
        11.0,
        false,
        color(color::TEXT_SECONDARY),
    );
    col.push(wide(
        Node::hstack(
            Align::Center,
            Some(6.0),
            vec![
                glyph,
                tabular_text(
                    cx,
                    &s.time_line,
                    style(12.0, 500),
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
            ],
        ),
        Alignment::LEADING,
    ));
    col.push(bar(
        s.share,
        content_w,
        if s.paused {
            color(color::TEXT_TERTIARY)
        } else {
            color(color::TEXT_PRIMARY)
        },
    ));
    let (tone, fill) = if s.cautionary {
        (WARNING, Color::new(0.910, 0.514, 0.227, 0.16))
    } else {
        (
            crate::look_glow::accent(),
            Color::new(0.314, 0.835, 0.855, 0.16),
        )
    };
    col.push(wide(
        text(
            cx,
            &s.delivery_line,
            style(12.0, 600),
            tone,
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(4.0, 10.0, 4.0, 10.0))
        .background(Node::rect(fill, 11.0), Alignment::CENTER),
        Alignment::LEADING,
    ));
    let body = Node::vstack(Align::Start, Some(7.0), col)
        .padding(ins(12.0, 8.0, 12.0, 14.0))
        .frame(Some(content_w + 28.0 + 8.0), None, Alignment::TOP_LEADING);
    Node::hstack(Align::Start, Some(0.0), vec![pic, body])
        .key(format!("admin:card:{}", s.id).as_str())
}

/// "Wiedergaben": one card per stream; nobody playing says so.
fn streams_group(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    hub: &HubSlot,
    images: Option<&ImageAddress>,
    page: &ServerAdminPage,
    col_w: f32,
) -> Node {
    if page.streams.is_empty() {
        let line = wide(
            text(
                cx,
                &page.streams_empty,
                style(15.0, 400),
                color::TEXT_SECONDARY,
                None,
                swiftly_text::Align::Start,
            ),
            Alignment::LEADING,
        )
        .padding(ins(16.0, 16.0, 16.0, 16.0));
        return forms::setting_group_at(cx, f, &page.streams_title, 26.0, vec![line], 0.0);
    }
    let groups = page
        .streams
        .iter()
        .enumerate()
        .map(|(i, s)| {
            forms::setting_group_at(
                cx,
                f,
                if i == 0 { &page.streams_title } else { "" },
                if i == 0 { 26.0 } else { 10.0 },
                vec![stream_card(cx, icons, f, hub, images, s, col_w)],
                0.0,
            )
        })
        .collect();
    wide(
        Node::vstack(Align::Start, Some(0.0), groups),
        Alignment::TOP_LEADING,
    )
}

/// "Auslastung": the plugin's processor and memory, the drives' rate, and one line per drive.
fn load_group(cx: &Cx, f: &Fm, page: &ServerAdminPage, col_w: f32) -> Option<Node> {
    let mut rows: Vec<Node> = Vec::new();
    let mut meter = |label: &str, text_: &str, share: f64| {
        rows.push(meter_row(cx, label, text_, share, col_w - 8.0, false, None));
    };
    if let Some(ServerLoadView { cpu, memory, .. }) = &page.load {
        for m in [cpu, memory].into_iter().flatten() {
            meter(&m.label, &m.text, m.share);
        }
    }
    if let Some(io) = page.load.as_ref().and_then(|l| l.disk_io.as_ref()) {
        rows.push(wide(
            Node::hstack(
                Align::Center,
                Some(8.0),
                vec![
                    text(
                        cx,
                        &io.label,
                        style(15.0, 500),
                        color::TEXT_PRIMARY,
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                    Node::rest(),
                    tabular_text(
                        cx,
                        &io.text,
                        style(13.0, 400),
                        color::TEXT_SECONDARY,
                        Some(1),
                        swiftly_text::Align::End,
                    ),
                ],
            )
            .padding(ins(16.0, 16.0, 16.0, 16.0)),
            Alignment::LEADING,
        ));
    }
    for d in &page.disks {
        rows.push(meter_row(
            cx,
            &d.title,
            &d.free_text,
            d.free_share,
            col_w - 8.0,
            d.nearly_full,
            None,
        ));
    }
    (!rows.is_empty()).then(|| forms::setting_group_at(cx, f, &page.load_title, 0.0, rows, 0.0))
}

/// A row of the server's actions (`ServerEntry`): in the warning colour while the core marks it (a restart is due).
fn action_row(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    a: &ServerAction,
    key: &str,
    symbol: &str,
    trail: Trail,
) -> Node {
    let under = a.under.as_deref();
    if a.accent {
        forms::row_warning(cx, icons, f, key, symbol, &a.title, under, trail)
    } else {
        forms::row_kb(cx, icons, f, key, symbol, &a.title, under, trail, true)
    }
}

/// "Verwaltung": scan, restart, the log files; the answer to the last action under them.
fn actions_group(cx: &Cx, icons: &Icons, f: &Fm, page: &ServerAdminPage, top: f32) -> Node {
    let rows = page
        .actions
        .iter()
        .map(|a: &ServerAction| {
            let (key, symbol, trail) = match a.kind {
                ServerActionKind::ScanLibraries => ("admin:scan", "arrows-clockwise", Trail::None),
                ServerActionKind::Restart => ("admin:restart", "arrow-clockwise", Trail::None),
                ServerActionKind::Logs => ("admin:logs", "file-text", Trail::Chevron),
            };
            action_row(cx, icons, f, a, key, symbol, trail)
        })
        .collect();
    let group = forms::setting_group(cx, f, &page.actions_title, top, rows);
    match &page.notice {
        Some(n) => Node::vstack(
            Align::Start,
            Some(0.0),
            vec![group, forms::note(cx, f, n, false, false)],
        ),
        None => group,
    }
}

/// The question before something is done (`ServerAskSheet`: restart, stop a task, stop a stream) in the box at the click:
/// the core's title and note, for a stream the message to the viewer as a field, then the one answer with its symbol in the
/// warning colour, and "Abbrechen".
fn ask_dialog(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    env: &Env,
    v: &AdminView,
    ask: &ServerAdminAsk,
) -> Option<Node> {
    use crate::load_panel::{CLICK_EDGE, CLICK_ROW, CLICK_W, ClickSheet};
    let (title, note, action, symbol) = match ask {
        ServerAdminAsk::Nothing => return None,
        ServerAdminAsk::Restart {
            title,
            note,
            action,
        } => (title, Some(note), action, "arrow-clockwise"),
        ServerAdminAsk::StopTask { title, action, .. } => (title, None, action, "x-circle"),
        ServerAdminAsk::StopStream {
            title,
            line,
            action,
            ..
        } => (title, Some(line), action, "x-circle"),
    };
    let mut sheet = ClickSheet::new(cx, title);
    if let Some(note) = note {
        sheet.note(cx, note, 12.0);
    }
    if let ServerAdminAsk::StopStream { message_label, .. } = ask {
        sheet.note(cx, message_label, 4.0);
        let width = CLICK_W - 2.0 * CLICK_EDGE;
        let look = swiftly_ui::field::FieldLook {
            style: message_style(),
            text: color(color::TEXT_PRIMARY),
            placeholder: color(color::TEXT_TERTIARY),
            caret: color(color::ACCENT_SELECTION),
            selection: color(color::ACCENT_SELECTION).with_alpha(0.30),
            caret_height: Some(18.0),
        };
        let (area, h) =
            swiftly_ui::field::field_area(cx, &v.message, &look, MESSAGE_W, MESSAGE_LINES);
        let mut a11y = A11yNode::new(
            MESSAGE_KEY,
            Role::MultilineTextField,
            message_label.as_str(),
        );
        a11y.value = Some(v.message.display.text.clone());
        a11y.focused = v.message.focused;
        a11y.editable = true;
        let field = area
            .padding(ins(12.0, 12.0, 12.0, 12.0))
            .frame(Some(width), Some(h + 24.0), Alignment::TOP_LEADING)
            .background(
                // `Theme.cornerField` (`Radius.field`, 22). The field has the box's own colour, as in the template.
                Node::rect(color(color::SURFACE_CONTROL), 22.0),
                Alignment::CENTER,
            )
            .key(MESSAGE_KEY)
            .on_tap(Action::from(MESSAGE_KEY))
            .a11y(a11y)
            .padding(ins(0.0, CLICK_EDGE, 12.0, CLICK_EDGE));
        sheet.push(field);
    }
    sheet.line();
    sheet.act(
        cx,
        icons,
        f,
        "admin:ask.ok",
        symbol,
        action,
        crate::look_glow::warning(),
        CLICK_ROW,
    );
    sheet.line();
    sheet.cancel(cx, f, "admin:ask.cancel", swiftly_l10n::tr("Abbrechen"));
    Some(sheet.node(env, v.at))
}

/// The field of the message to the viewer.
pub(crate) const MESSAGE_KEY: &str = "admin:ask.message";
/// The width its text wraps at: the box (320) less its margins (20) and the field's own (12).
pub(crate) const MESSAGE_W: f32 = 256.0;
/// `.lineLimit(2...4)`.
const MESSAGE_LINES: (usize, usize) = (2, 4);

/// `Theme.body` in Catalyst's line box.
pub(crate) fn message_style() -> swiftly_text::TextStyle {
    let mut style = swiftly_text::TextStyle::new(15.0, 400);
    style.line_height = swiftly_text::LineHeight::Points(forms::onest_line(15.0));
    style
}

/// What stands in for a page that could not be read (`ServerAdminView.notice`): the sentence in the middle, 160 under the
/// page's top, and the chip that reads again.
fn notice(cx: &Cx, icons: &Icons, hint: &str, retry: Option<&str>) -> Node {
    let mut col = vec![text(
        cx,
        hint,
        style(15.0, 400),
        color::TEXT_SECONDARY,
        None,
        swiftly_text::Align::Center,
    )];
    if let Some(key) = retry {
        col.push(crate::browse::pad_chip(
            cx,
            icons,
            Some("arrow-clockwise"),
            swiftly_l10n::tr("Nochmal"),
            false,
            key,
        ));
    }
    wide(
        Node::vstack(Align::Center, Some(16.0), col),
        Alignment::CENTER,
    )
    .padding(ins(160.0, 0.0, 0.0, 0.0))
}

/// A sentence with a button under it (a failed read, a missing right).
fn message_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    hint: &str,
    retry: Option<(&str, &str)>,
) -> Node {
    let mut col = vec![
        wide(
            text(
                cx,
                hint,
                style(15.0, 400),
                color::TEXT_SECONDARY,
                None,
                swiftly_text::Align::Start,
            ),
            Alignment::LEADING,
        )
        .padding(ins(0.0, 22.0, 0.0, 0.0)),
    ];
    if let Some((key, label)) = retry {
        col.push(
            forms::button(
                cx,
                icons,
                f,
                key,
                label,
                Some("arrows-clockwise"),
                true,
                false,
                true,
            )
            .padding(ins(12.0, 0.0, 0.0, 0.0)),
        );
    }
    forms::settings_page(
        cx,
        icons,
        env,
        f,
        title,
        0.0,
        Cols::One,
        vec![col],
        vec![],
        None,
    )
}

// ---- the Mac's server section (`MacServerContent`, `ManagementSections.swift:209-540`) -------------------------------

/// `Theme.section`: 22 bold, a group's title tracks -0.2.
fn section_title(cx: &Cx, s: &str) -> Node {
    wide(
        text(
            cx,
            s,
            // `GroupsTitle`: `Theme.rail` (20 semibold) with the rail tracking (`catalyst-verwaltung-server.png`).
            swiftly_design::TextStyle {
                tracking: -0.24,
                ..style(20.0, 600)
            },
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
        Alignment::LEADING,
    )
}

/// `Theme.cornerCard` (`radius.card`): the corner of the section's cards.
const CARD_RADIUS: f32 = swiftly_design::tokens_generated::touch::RADIUS_CARD;

/// `CardView`: the group surface, `cornerCard`, the rows apart by `SwiftlySheetLine`s; the padding above the first and below
/// the last row is the caller's (reference is now Catalyst build 61,
/// `catalyst-verwaltung-server.png`: the server card ends 1.25 above and 0.5 under its rows, the task card has none).
fn mac_card_pad(rows: Vec<Node>, top: f32, bottom: f32) -> Node {
    let col: Vec<Node> = rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            if i == 0 {
                r
            } else {
                forms::with_row_line_at(r, 0.0)
            }
        })
        .collect();
    wide(
        Node::vstack(Align::Start, Some(0.0), col)
            .padding(ins(top, 0.0, bottom, 0.0))
            .clipped_rounded(CARD_RADIUS),
        Alignment::TOP_LEADING,
    )
    .background(
        Node::rect(color(color::SURFACE_GROUP), CARD_RADIUS),
        Alignment::CENTER,
    )
}

/// `group(title)`: the title, the card under it, `Theme.groupTop` (28) above all.
fn mac_group(cx: &Cx, title: &str, rows: Vec<Node>) -> Node {
    mac_group_card(cx, title, mac_card_pad(rows, 0.0, 0.0))
}

/// [`mac_group`] around a card that is already built. Reference is now Catalyst build 61 (`catalyst-verwaltung-server.png`):
/// every heading stands 31.5 under the card above it (the title line's own 3.5 and `groupTop` 28; 24 gave 27.5) and the card
/// 0.75 further under the heading than 8.
fn mac_group_card(cx: &Cx, title: &str, card: Node) -> Node {
    Node::vstack(
        Align::Start,
        Some(8.75),
        vec![section_title(cx, title), card],
    )
    .padding(ins(forms::mac::GROUP_TOP, 0.0, 0.0, 0.0))
}

/// `MacServerBar`: a capsule 4 high on `Theme.margin`, the share filled.
fn mac_bar(share: f64, w: f32, fill: Color) -> Node {
    let share = share.clamp(0.0, 1.0) as f32;
    // `Theme.margin` = token `border.edge` (white 8 %) on the Mac and Catalyst; reference is now Catalyst build 61: the
    // track reads 38 on the card's 19 (the 0.12 it had read 47).
    let track =
        Node::rect(color(color::BORDER_EDGE), 2.0).frame(Some(w), Some(4.0), Alignment::LEADING);
    if share <= 0.0 {
        return track;
    }
    track.overlay(
        Node::rect(fill, 2.0).frame(Some((w * share).max(4.0)), Some(4.0), Alignment::LEADING),
        Alignment::LEADING,
    )
}

/// `ServerShareLine`: a plain value row (`SwiftlyRow(.value)`), under it the bar 16 in from the sides and 12 above the end.
fn share_line(cx: &Cx, label: &str, value: &str, share: Option<f64>, w: f32, warn: bool) -> Node {
    use forms::mac;
    let row = Node::hstack(
        Align::Center,
        Some(mac::ROW_GAP),
        vec![
            text(
                cx,
                label,
                mac::style(mac::TITLE),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .layout_priority(1.0),
            Node::rest(),
            text(
                cx,
                value,
                mac::style(mac::VALUE),
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::End,
            )
            .fixed_size(true, false),
        ],
    )
    .padding(ins(0.0, mac::ROW_PAD_H, 0.0, mac::ROW_PAD_H))
    .frame(None, Some(mac::ROW_MIN_H), Alignment::CENTER);
    let mut col = vec![wide(row, Alignment::LEADING)];
    if let Some(share) = share {
        let fill = if warn { color(WARNING) } else { accent() };
        col.push(mac_bar(share, w - 32.0, fill).padding(ins(0.0, 16.0, 12.0, 16.0)));
    }
    wide(
        Node::vstack(Align::Start, Some(0.0), col),
        Alignment::LEADING,
    )
}

/// `ServerTaskView`: the name (17 medium), the progress (13 medium, tabular) and `stop`, the bar 8 below; 16 / 14 padding.
fn task_line(cx: &Cx, label: &str, value: &str, share: f64, w: f32, stop: Node) -> Node {
    // The name and the value stand on the row's first baseline (`HStack(alignment: .firstTextBaseline)`), which sits
    // `drop` lower than the middle of the 32 pt button beside them.
    let drop = 1.5;
    let head = vec![
        text(
            cx,
            label,
            style(17.0, 500),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(2.0 * drop, 0.0, 0.0, 0.0))
        .layout_priority(1.0),
        Node::rest(),
        tabular_text(
            cx,
            value,
            style(13.0, 500),
            color::TEXT_SECONDARY,
            Some(1),
            swiftly_text::Align::End,
        )
        .padding(ins(2.0 * drop, 0.0, 0.0, 0.0)),
        stop,
    ];
    let col = vec![
        wide(
            Node::hstack(Align::Center, Some(8.0), head),
            Alignment::LEADING,
        ),
        mac_bar(share, w - 32.0, accent()),
    ];
    wide(
        Node::vstack(Align::Start, Some(8.0), col).padding(ins(14.0, 16.0, 14.0, 16.0)),
        Alignment::LEADING,
    )
}

/// `MacServerNumbers`: the figures in equal cells (22 bold tabular, the label 12 quiet under it), 8 apart.
fn mac_numbers(cx: &Cx, list: &[swiftly_vm::ServerNumber], w: f32) -> Node {
    let cell_w =
        ((w - 32.0 - 8.0 * (list.len().max(1) as f32 - 1.0)) / list.len().max(1) as f32).floor();
    let cells = list
        .iter()
        .map(|n| {
            Node::vstack(
                Align::Start,
                Some(0.0),
                vec![
                    // Catalyst build 61: the figure is set 20 bold wide but stands on a 26.5 pt line (`Theme.section`), so
                    // each row of figures is 2 pt taller than a 20 pt line and a 14 pt label made it.
                    Node::text(
                        cx,
                        &n.text,
                        &swiftly_text::TextStyle::from(style(20.0, 700))
                            .onest()
                            .with_tabular()
                            .with_line_height(swiftly_text::LineHeight::Points(26.5)),
                        color(color::TEXT_PRIMARY),
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                    crate::home::text_onest(
                        cx,
                        &n.label,
                        style(13.0, 400),
                        color::TEXT_TERTIARY,
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                ],
            )
            .frame(Some(cell_w), None, Alignment::LEADING)
        })
        .collect();
    wide(
        Node::hstack(Align::Start, Some(8.0), cells).padding(ins(14.0, 16.0, 14.0, 16.0)),
        Alignment::LEADING,
    )
}

/// `MacServerRing`: a ring of 112, 10 wide, the figure and its label in the middle.
fn mac_ring(cx: &Cx, m: &swiftly_vm::ServerMeter) -> Node {
    let track = Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 56.0)
        .paint(swiftly_ui::Paint::Stroke {
            color: color(color::SURFACE_RAISED),
            width: 10.0,
            radius: 56.0,
        })
        .frame(Some(112.0), Some(112.0), Alignment::CENTER);
    let arc = crate::downloads_screen::widgets::arc_wide(cx, m.share as f32, accent(), 112.0, 10.0);
    let mid = Node::vstack(
        Align::Center,
        Some(0.0),
        vec![
            tabular_text(
                cx,
                &m.text,
                style(22.0, 700),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Center,
            ),
            text(
                cx,
                &m.label,
                style(CAPTION, 400),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Center,
            ),
        ],
    );
    track
        .overlay(arc, Alignment::CENTER)
        .overlay(mid, Alignment::CENTER)
}

/// One session playing now (`MacServerStream`): the poster 84 wide over the full height, then the text column (padding 12,
/// 8 apart), at least 126 high, on the group surface with `cornerCard`.
fn mac_stream(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    hub: &HubSlot,
    images: Option<&ImageAddress>,
    s: &ServerStreamCard,
    w: f32,
) -> Node {
    let pw = 84.0;
    let mut title = vec![
        text(
            cx,
            &s.title,
            style(15.0, 600),
            color::TEXT_PRIMARY,
            Some(2),
            swiftly_text::Align::Start,
        )
        .layout_priority(1.0),
    ];
    if let Some(a) = &s.addition {
        title.push(
            text(
                cx,
                a,
                style(13.0, 500),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            // A limited word is squeezed to an ellipsis by its neighbour ("20..."); the year keeps its width.
            .fixed_size(true, false)
            // The Mac sets title and year as one text run ("title" + two spaces + year) on one baseline; here they are two boxes.
            // Reference is now Catalyst build 61: verwaltung-server, "2026" ink y 619.5-629.0 (was 617.0-626.5) and 1.5 to the
            // right of the box's start (the run's two spaces are wider than the 6 gap).
            .offset(1.5, 2.5, swiftly_ui::Motion::Instant),
        );
    }
    let mut head_col = vec![wide(
        Node::hstack(Align::Start, Some(6.0), title),
        Alignment::LEADING,
    )];
    if let Some(sub) = &s.subtitle {
        head_col.push(wide(
            forms::text_ct(
                cx,
                sub,
                style(CAPTION, 400),
                color::TEXT_SECONDARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            Alignment::LEADING,
        ));
    }
    let head = Node::hstack(
        Align::Start,
        Some(8.0),
        vec![
            wide(
                Node::vstack(Align::Start, Some(0.0), head_col),
                Alignment::LEADING,
            ),
            // `ServerStreamView.user`: a 20 round face (the picture, else the initial on `Theme.raised`) and the name, 4 apart.
            {
                let initial = s
                    .user_name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default();
                let letter = || {
                    forms::text_ct(
                        cx,
                        &initial,
                        style(CAPTION, 400),
                        color::TEXT_PRIMARY,
                        Some(1),
                        swiftly_text::Align::Center,
                    )
                };
                let face = crate::hub::avatar_node(
                    hub,
                    s.user_image.as_ref().map(|i| i.address.as_str()),
                    20.0,
                    letter,
                )
                .frame(Some(20.0), Some(20.0), Alignment::CENTER)
                .background(
                    Node::rect(color(color::SURFACE_RAISED), 10.0),
                    Alignment::CENTER,
                );
                Node::hstack(
                    Align::Center,
                    Some(4.0),
                    vec![
                        face,
                        forms::text_ct(
                            cx,
                            &s.user_name,
                            style(CAPTION, 400),
                            color::TEXT_SECONDARY,
                            Some(1),
                            swiftly_text::Align::End,
                        ),
                    ],
                )
            },
        ],
    );
    // The heading block stands 1.0 lower than Catalyst's (measured: title, badges, device, time and pill all +1.0).
    let mut col = vec![head.padding(ins(0.0, 0.0, -1.0, 0.0))];
    if !s.badges.is_empty() {
        let badges = s
            .badges
            .iter()
            .map(|b| {
                forms::text_ct(
                    cx,
                    &b.text,
                    style(CAPTION, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Center,
                )
                // `ServerStreamView.badges`: `Theme.small` semibold, 4 in on both sides, no height of its own (the line is 17).
                .fixed_size(true, false)
                .padding(ins(0.0, 4.0, 0.0, 4.0))
                .background(Node::rect(badge_colour(b.kind), 6.0), Alignment::CENTER)
            })
            .collect();
        col.push(wide(
            Node::hstack(Align::Center, Some(4.0), badges),
            Alignment::LEADING,
        ));
    }
    col.push(wide(
        forms::text_ct(
            cx,
            &s.device_line,
            style(CAPTION, 400),
            color::TEXT_TERTIARY,
            Some(2),
            swiftly_text::Align::Start,
        ),
        Alignment::LEADING,
    ));
    // `Spacer(minLength: 0)` is a child of the VStack: it holds one more 8 pt gap before the position row.
    col.push(Node::fixed(0.0, 0.0));
    let inner = w - pw - 24.0;
    let glyph = icons.node(
        if s.paused { "pause.fill" } else { "play.fill" },
        11.0,
        false,
        color(color::TEXT_SECONDARY),
    );
    let time = forms::text_ct_with(
        cx,
        &s.time_line,
        style(CAPTION, 400),
        color::TEXT_SECONDARY,
        Some(1),
        swiftly_text::Align::Start,
        true,
    );
    // The line takes what the time leaves (`MacServerBar` fills the rest of the `HStack`).
    let time_w = cx
        .measure_text(
            &s.time_line,
            &swiftly_text::TextStyle::from(style(CAPTION, 400)).with_tabular(),
            Some(1),
            swiftly_layout::Proposal::NIL,
        )
        .w
        .ceil();
    col.push(wide(
        Node::hstack(
            Align::Center,
            // `HStack(spacing: xs)`: 4 between the mark, the time and the bar (which has 4 more in front of it).
            Some(4.0),
            vec![
                // The mark's box is 13 wide on Catalyst (the symbol's own width at the label size), the ink 1 in.
                glyph.frame(Some(13.0), None, Alignment::CENTER),
                time.fixed_size(true, false),
                mac_bar(
                    s.share,
                    (inner - 13.0 - time_w - 12.0).max(40.0),
                    color(color::TEXT_SECONDARY),
                )
                .padding(ins(0.0, 4.0, 0.0, 0.0)),
            ],
        ),
        Alignment::LEADING,
    ));
    let (tone, fill) = if s.cautionary {
        (WARNING, Color::new(0.910, 0.514, 0.227, 0.16))
    } else {
        (
            crate::look_glow::accent(),
            color(crate::look_glow::accent()).with_alpha(0.16),
        )
    };
    col.push(wide(
        forms::text_ct(
            cx,
            &s.delivery_line,
            style(CAPTION, 600),
            tone,
            Some(1),
            swiftly_text::Align::Start,
        )
        .fixed_size(true, false)
        .padding(ins(0.0, 8.0, 0.0, 8.0))
        .background(Node::rect(fill, 9.0), Alignment::CENTER),
        Alignment::LEADING,
    ));
    let body = wide(
        Node::vstack(Align::Start, Some(8.0), col).padding(ins(12.0, 12.0, 12.0, 12.0)),
        Alignment::TOP_LEADING,
    );
    // The poster fills the card's height (`frame(maxHeight: .infinity)`, card `minHeight: 126`).
    let ph = body.fitted_height(w - pw).ceil().max(126.0);
    let pic = poster(
        hub,
        images
            .and_then(|i| poster_address(i, &s.poster_id, s.poster_tag.as_deref(), ph))
            .as_deref(),
        pw,
        ph,
        0.0,
    );
    let key = format!("admin:stop-stream:{}", s.session_id);
    let card = Node::hstack(
        Align::Start,
        Some(0.0),
        vec![pic.clipped_rounded(0.0), body],
    )
    .frame(Some(w), None, Alignment::TOP_LEADING)
    .clipped_rounded(CARD_RADIUS)
    .background(
        Node::rect(color(color::SURFACE_GROUP), CARD_RADIUS),
        Alignment::CENTER,
    )
    .key(format!("admin:card:{}", s.id).as_str());
    let _ = f;
    card.overlay(Node::fixed(0.0, 0.0), Alignment::CENTER)
        .on_tap(Action::from(key.as_str()))
        .hover_grow()
}

/// The page body of the section (`pageBody`): the groups one under the other, each 24 below the one before.
#[allow(clippy::too_many_arguments)]
fn mac_server_body(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    hub: &HubSlot,
    images: Option<&ImageAddress>,
    page: &ServerAdminPage,
    w: f32,
    turn: f32,
) -> Vec<Node> {
    let mut out = Vec::new();
    // Server: name and version, the counts, the resolutions.
    let mut rows = vec![wide(
        Node::hstack(
            Align::Center,
            // `Text(name) + Text("  " + version)`: two spaces, 8 on the Catalyst picture ("Fixture (10.11.2)" 112 wide, 6 gave 110).
            Some(8.0),
            vec![
                text(
                    cx,
                    &page.name,
                    style(15.0, 600),
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .layout_priority(1.0),
                text(
                    cx,
                    &page.version,
                    style(15.0, 600),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
            ],
        )
        .padding(ins(14.0, 16.0, 14.0, 16.0)),
        Alignment::LEADING,
    )];
    if !page.counts.is_empty() {
        rows.push(mac_numbers(cx, &page.counts, w + 1.5));
    }
    if !page.resolutions.is_empty() {
        rows.push(mac_numbers(cx, &page.resolutions, w + 1.5));
    } else if page.resolutions_loading {
        // The counts come after the page itself: a small spinner holds their place.
        rows.push(
            wide(spinner(turn).key("admin:spinner"), Alignment::CENTER)
                .frame(None, Some(44.0), Alignment::CENTER)
                .a11y_hidden(),
        );
    }
    out.push(mac_group_card(
        cx,
        &page.server_title,
        mac_card_pad(rows, 1.25, 0.5),
    ));
    if !page.tasks.is_empty() {
        let rows = page
            .tasks
            .iter()
            .map(|t| {
                // `ServerTaskView`: the stop mark 20 in a 44 x 32 frame.
                let stop = icons
                    .node("x-circle", 20.0, true, color(color::TEXT_SECONDARY))
                    .frame(Some(44.0), Some(32.0), Alignment::CENTER);
                let stop = forms::tappable_kb(stop, f, &format!("admin:stop-task:{}", t.id), 13.0);
                // `ServerTaskView`: `rowPadV` 14 above and below the 32 / 8 / 4 stack, the card no padding (reference is now
                // Catalyst build 61: 461 to 533, the bar 54 under the top); the name stands 1.5 under the button's middle.
                task_line(
                    cx,
                    &t.name,
                    t.progress_text.as_deref().unwrap_or(""),
                    t.progress.unwrap_or(0.0),
                    w,
                    stop,
                )
            })
            .collect();
        out.push(mac_group_card(
            cx,
            &page.tasks_title,
            mac_card_pad(rows, 0.0, 0.0),
        ));
    }
    // Wiedergaben: no card around the cards.
    let mut streams = vec![section_title(cx, &page.streams_title)];
    if !page.streams.is_empty() {
        // Catalyst build 61: the first card stands 9.5 pt lower under its heading than the 8 pt spacing gives (1.5 and the 8 gap).
        streams.push(Node::fixed(0.0, 1.5));
    }
    if page.streams.is_empty() {
        streams.push(wide(
            text(
                cx,
                &page.streams_empty,
                style(15.0, 400),
                color::TEXT_TERTIARY,
                None,
                swiftly_text::Align::Start,
            ),
            Alignment::LEADING,
        ));
    }
    streams.extend(
        page.streams
            .iter()
            .map(|s| mac_stream(cx, icons, f, hub, images, s, w)),
    );
    out.push(Node::vstack(Align::Start, Some(8.0), streams).padding(ins(
        forms::mac::GROUP_TOP,
        0.0,
        0.0,
        0.0,
    )));
    // Auslastung.
    let mut rows: Vec<Node> = Vec::new();
    if let Some(load) = &page.load {
        let rings: Vec<Node> = [&load.cpu, &load.memory]
            .into_iter()
            .flatten()
            .map(|m| mac_ring(cx, m))
            .collect();
        if !rings.is_empty() {
            rows.push(wide(
                Node::hstack(Align::Center, Some(28.0), rings)
                    .padding(ins(16.0, 0.0, 16.0, 0.0))
                    .frame(None, None, Alignment::CENTER),
                Alignment::CENTER,
            ));
        }
        if let Some(io) = &load.disk_io {
            rows.push(share_line(cx, &io.label, &io.text, None, w, false));
        }
    }
    for d in &page.disks {
        let share = Some(d.free_share);
        rows.push(share_line(
            cx,
            &d.title,
            &d.free_text,
            share,
            w,
            d.nearly_full,
        ));
    }
    if !rows.is_empty() {
        out.push(mac_group(cx, &page.load_title, rows));
    }
    // Verwaltung: scan, restart, the log files.
    let rows = page
        .actions
        .iter()
        .map(|a: &ServerAction| {
            let (key, symbol, trail) = match a.kind {
                ServerActionKind::ScanLibraries => ("admin:scan", "arrows-clockwise", Trail::None),
                ServerActionKind::Restart => ("admin:restart", "arrow-clockwise", Trail::None),
                ServerActionKind::Logs => ("admin:logs", "file-text", Trail::Chevron),
            };
            action_row(cx, icons, f, a, key, symbol, trail)
        })
        .collect();
    out.push(mac_group(cx, &page.actions_title, rows));
    if let Some(n) = &page.notice {
        out.push(
            wide(
                text(
                    cx,
                    n,
                    style(12.0, 400),
                    color::TEXT_TERTIARY,
                    None,
                    swiftly_text::Align::Start,
                ),
                Alignment::LEADING,
            )
            .padding(ins(12.0, 0.0, 0.0, 0.0)),
        );
    }
    out
}

/// The server section as the column of the profile place (Catalyst `ManagementHubView` with `ServerAdminView` in `PadProfile`'s
/// right column): `(title, column, dialog)`. The title is the place's big one ("Verwaltung" over a tab row, else the page's
/// own); the column is the tab row and the section, `w` wide, for `forms::place_page`, which carries the title. The core's
/// states all have their place here: reading shows the tab row only, a refusal or failure its sentence (and "Nochmal").
pub fn admin_place(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    hub: &HubSlot,
    v: &AdminView,
) -> (String, Vec<Node>, Option<Node>) {
    let w = crate::pages_screen::seerr_views::place_column_width(env.size.w);
    let part = &v.part;
    let hub_title = !v.tabs.is_empty();
    let title = if hub_title {
        swiftly_l10n::tr("Verwaltung").to_owned()
    } else {
        part.title.clone()
    };
    // The body of `place_page` stands 7 above the title's line end (the first group's heading); the tab row takes it back.
    let lift = forms::mac::GROUP_TOP - 21.0;
    let mut col: Vec<Node> = Vec::new();
    if hub_title {
        let items: Vec<(String, bool)> = v.tabs.iter().map(|(_, l, on)| (l.clone(), *on)).collect();
        col.push(forms::page_tabs(cx, &items, "hub:tab").padding(ins(
            crate::pages_screen::seerr_views::PLACE_TABS_TOP + lift,
            0.0,
            0.0,
            0.0,
        )));
    }
    // The server body's groups carry their own heading space (`mac_group`), so Catalyst's heading stands 10 pt higher
    // under the tab line than the request list's first chip row (measured against catalyst-verwaltung-server.png).
    let ready = matches!(v.part.state, ServerAdminState::Ready { .. });
    let section_top = if hub_title {
        // The groups carry `groupTop` 28 (was 24): the section starts 4 higher, and the first heading 2.25 more (reference is now
        // Catalyst build 61: "Server" ink 181.0-196.5).
        crate::pages_screen::seerr_views::PLACE_SECTION_TOP - if ready { 12.25 } else { 0.0 }
    } else {
        lift
    };
    let mut dialog = None;
    let section: Vec<Node> = match &part.state {
        ServerAdminState::Loading => Vec::new(),
        ServerAdminState::NotAllowed { hint } => vec![notice(cx, icons, hint, None)],
        ServerAdminState::Failed { hint } => vec![notice(cx, icons, hint, Some("admin:retry"))],
        ServerAdminState::Ready { page } => {
            dialog = ask_dialog(cx, icons, f, env, v, &page.ask);
            mac_server_body(cx, icons, f, hub, v.images.as_ref(), page, w, v.turn)
        }
    };
    col.push(Node::vstack(Align::Start, Some(0.0), section).padding(ins(
        section_top,
        0.0,
        0.0,
        0.0,
    )));
    let col =
        Node::vstack(Align::Start, Some(0.0), col).frame(Some(w), None, Alignment::TOP_LEADING);
    (title, vec![col], dialog)
}

/// The server page by the core's one state.
pub fn admin_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm, hub: &HubSlot, v: &AdminView) -> Node {
    let part = &v.part;
    match &part.state {
        // Read ahead from the Profile, so this is rarely seen: the title and nothing that would pop in.
        ServerAdminState::Loading => forms::settings_page(
            cx,
            icons,
            env,
            f,
            &part.title,
            0.0,
            Cols::One,
            vec![vec![]],
            vec![],
            None,
        ),
        ServerAdminState::NotAllowed { hint } => {
            message_page(cx, icons, env, f, &part.title, hint, None)
        }
        ServerAdminState::Failed { hint } => message_page(
            cx,
            icons,
            env,
            f,
            &part.title,
            hint,
            Some(("admin:retry", retry_label())),
        ),
        ServerAdminState::Ready { page } if f.form == crate::home::Form::Desktop => {
            // One column of the reading width under "Verwaltung" and its tab row, as `MacManagementPage` frames the section.
            let (w, _, _) = forms::column_layout(env, Cols::One);
            let mut col = Vec::new();
            let hub_title = !v.tabs.is_empty();
            if hub_title {
                let items: Vec<(String, bool)> =
                    v.tabs.iter().map(|(_, l, on)| (l.clone(), *on)).collect();
                col.push(
                    forms::page_tabs(cx, &items, "hub:tab").padding(ins(16.0, 0.0, 16.0, 0.0)),
                );
            }
            col.extend(mac_server_body(
                cx,
                icons,
                f,
                hub,
                v.images.as_ref(),
                page,
                w,
                v.turn,
            ));
            let overlay = ask_dialog(cx, icons, f, env, v, &page.ask);
            forms::settings_page_head(
                cx,
                icons,
                env,
                f,
                if hub_title {
                    swiftly_l10n::tr("Verwaltung")
                } else {
                    &part.title
                },
                forms::Head::Subpage,
                Cols::One,
                vec![col],
                vec![],
                overlay,
            )
        }
        ServerAdminState::Ready { page } => {
            let (col_w, _, two) = forms::column_layout(env, Cols::Equal);
            let streams = streams_group(cx, icons, f, hub, v.images.as_ref(), page, col_w);
            let mut left = vec![server_group(cx, f, page, col_w)];
            if !page.tasks.is_empty() {
                left.push(tasks_group(cx, icons, f, page, col_w));
            }
            left.push(streams);
            let mut right = Vec::new();
            let load = load_group(cx, f, page, col_w);
            let top = if load.is_some() { 26.0 } else { 0.0 };
            right.extend(load);
            right.push(actions_group(
                cx,
                icons,
                f,
                page,
                if two { top } else { 26.0 },
            ));
            let overlay = ask_dialog(cx, icons, f, env, v, &page.ask);
            if !v.tabs.is_empty() {
                // The row sits above both columns: the first column carries it, the second keeps its place below it.
                left.insert(0, hub_tabs(cx, &v.tabs));
                right.insert(0, Node::fixed(0.0, TAB_ROW_H));
            }
            forms::settings_page(
                cx,
                icons,
                env,
                f,
                &part.title,
                0.0,
                Cols::Equal,
                vec![left, right],
                vec![],
                overlay,
            )
        }
    }
}

fn retry_label() -> &'static str {
    swiftly_l10n::tr("Erneut versuchen")
}

/// The key of the log pages' scroll area; a file has its own, so it starts with its own place.
pub(crate) const LOGS_SCROLL: &str = "logs-scroll";

/// The key of the scroll area of the open file `name`.
pub(crate) fn file_scroll(name: &str) -> String {
    format!("{LOGS_SCROLL}:{name}")
}

/// The log pages (`ServerLogsView`): the files, then one file at its end. On the desktop they stand beside the profile's list.
pub fn logs_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm, v: &AdminView) -> Node {
    let part = &v.logs;
    let margin = forms::PLACE_MARGIN;
    let width = forms::page_width(env);
    let column = crate::pages_screen::seerr_views::place_column_width(width);
    let in_column = |n: Node, top: f32| {
        wide(
            n.frame(Some(column), None, Alignment::TOP_LEADING)
                .padding(ins(top, 0.0, LOGS_FOOT, 0.0)),
            Alignment::TOP,
        )
    };
    let mut title = part.title.as_str();
    let mut key = LOGS_SCROLL.to_owned();
    let content = match &part.state {
        ServerLogsState::Loading => None,
        ServerLogsState::Empty { hint } | ServerLogsState::Failed { hint } => {
            Some(in_column(notice(cx, icons, hint, None), 0.0))
        }
        ServerLogsState::Files { rows } => {
            let rows = rows
                .iter()
                .enumerate()
                .map(|(i, r)| log_row(cx, icons, f, i, r))
                .collect();
            Some(in_column(mac_card_pad(rows, 0.0, 0.0), 16.0))
        }
        ServerLogsState::Text { name, .. } => {
            title = name.as_str();
            key = file_scroll(name);
            let pieces = v.log.nodes(cx, width - 2.0 * margin, v.marked.as_ref());
            Some(
                wide(
                    Node::vstack(Align::Start, Some(0.0), pieces),
                    Alignment::TOP_LEADING,
                )
                .padding(ins(16.0, margin, LOGS_FOOT, margin)),
            )
        }
    };
    let content = content.map_or_else(|| Node::fixed(0.0, 0.0), |n| n.reveal_as("logs-content"));
    let body = Node::scroll(swiftly_layout::Axis::Vertical, None, content).key(key.as_str());
    forms::pinned_page(
        cx,
        icons,
        env,
        f,
        title,
        crate::home::fill_frame(body, Alignment::TOP),
        None,
    )
}

/// Under the last row or line (`xl + lg`).
const LOGS_FOOT: f32 = 40.0;

/// One file (`ServerLogsView.fileRow`): its name over the day and the size, the arrow at the end.
fn log_row(cx: &Cx, icons: &Icons, f: &Fm, index: usize, r: &swiftly_vm::ServerLogRow) -> Node {
    let under = [r.day.as_deref(), Some(r.size_text.as_str())]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{00B7} ");
    let line =
        |s: &str, st, tone| forms::text_ct(cx, s, st, tone, Some(1), swiftly_text::Align::Start);
    let words = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            line(&r.name, style(17.0, 500), color::TEXT_PRIMARY),
            line(&under, style(13.0, 400), color::TEXT_TERTIARY),
        ],
    );
    let row = wide(
        Node::hstack(
            Align::Center,
            Some(12.0),
            vec![
                wide(words, Alignment::LEADING),
                icons
                    .node("caret-right", 13.0, true, color(color::TEXT_PRIMARY))
                    .a11y_hidden(),
            ],
        )
        .padding(ins(14.0, 16.0, 14.0, 16.0)),
        Alignment::LEADING,
    );
    forms::tappable_kb(
        row.a11y_label(Role::Button, format!("{}, {under}", r.name)),
        f,
        &format!("admin:log:{index}"),
        0.0,
    )
    .press_style(swiftly_ui::interact::PressStyle::Row)
}
