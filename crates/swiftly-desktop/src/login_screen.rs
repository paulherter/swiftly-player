//! The sign-in flow of the shared Rust UI: server address, user and password, the Quick Connect code screen with its
//! countdown, the account switcher and the error lines. The steps follow `ServerOnboardingView`, `QuickConnectLogin`
//! and `QuickConnectModel`; the server is scripted (no network). Differences from the Swift screens are noted in the code.

use crate::browse::{self, wide};
use crate::forms::{self, Fm, Trail};
use crate::home::{ins, tabular_text, text};
use crate::login_mac::{self, Kind, Mac, PinState, PlexStep};
use crate::signin_flows::{self, EmbyFound, PlexEvent};
use std::rc::Rc;
use swiftly_design::tokens_generated::color;
use swiftly_jellyfin::discovery::FoundServer;
use swiftly_jellyfin::{QuickConnectDeadline, QuickConnectState, QuickConnectWait, WaitEvent};
use swiftly_layout::{Align, Alignment};
use swiftly_text::{TextEditor, TextInputEvent};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, Node, Ui};

/// Where the flow starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The server address (add a server).
    Address,
    /// The account list (switch account).
    Accounts,
    /// Approve the code another device shows.
    Share,
    /// The kind picker of the first start (desktop).
    Kind,
    /// The kind picker of "Server hinzufügen" (desktop).
    AddKind,
}

/// The step in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Server address entry.
    Address,
    /// The server answered: user name and password.
    Credentials,
    /// The Quick Connect code and the wait.
    Quick,
    /// The account list.
    Accounts,
    /// The kind picker (desktop).
    Kind,
    /// The Emby address (desktop).
    EmbyAddress,
    /// The Emby user and password (desktop).
    EmbyCredentials,
    /// The Plex steps (desktop, `Mac::plex`).
    Plex,
    /// Approve the code another device shows (profile, "Quick Connect").
    Share,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Address,
    User,
    Password,
    HName(usize),
    HValue(usize),
    Pin,
    Share,
}

/// The code the scripted server hands out.
pub const CODE: &str = "482915";

/// A server that needs a new sign-in, as a row: what tells it from the other rows (`SignInRow::row_key`), the kind of server
/// and what stands under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignInLine {
    /// Stays with its server when another row goes.
    pub key: String,
    /// The kind of server.
    pub name: String,
    /// The second line.
    pub under: String,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Parts {
    pub(crate) step: Step,
    pub(crate) field: Field,
    pub(crate) mac: Mac,
    pub(crate) address: String,
    pub(crate) user: String,
    pub(crate) password: String,
    pub(crate) checking: bool,
    pub(crate) code: String,
    pub(crate) error: Option<String>,
    pub(crate) left: u64,
    pub(crate) accounts: Vec<(String, String)>,
    /// The account whose sign-out is asked about, and the click the question stands at.
    pub(crate) sign_out_ask: Option<(usize, (f32, f32))>,
    /// Accounts that could not be read at the start: server name and the short label ("Neu anmelden nötig").
    pub(crate) needs_sign_in: Vec<SignInLine>,
    pub(crate) active: usize,
    /// The shared editor's display of the field that has the keyboard: caret, selection, composition (a password is
    /// bullets).
    pub(crate) edit: Option<swiftly_text::Display>,
    /// The core's sign-in flow state when the screen runs over `LoginFlowModel` (desktop).
    pub(crate) flow: Option<Rc<crate::login_flow::FlowView>>,
    /// The page lies over the profile and fills the window like it: the pinned row with the X.
    pub(crate) cover: bool,
}

impl Parts {
    /// What field `f` shows: its text, and the composition when it is the field that has the keyboard.
    pub(crate) fn shown(&self, f: Field) -> String {
        let value = match f {
            Field::Address => &self.address,
            Field::User => &self.user,
            Field::Password => &self.password,
            Field::HName(i) => self.mac.headers.get(i).map_or(&self.address, |h| &h.0),
            Field::HValue(i) => self.mac.headers.get(i).map_or(&self.address, |h| &h.1),
            Field::Pin => &self.mac.pin,
            Field::Share => &self.mac.share_code,
        };
        value.clone()
    }
}

pub(crate) struct Ctx {
    pub(crate) icons: Icons,
}

fn st(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

fn dot(size: f32) -> Node {
    Node::rect(color(crate::look_glow::accent()), size / 2.0).frame(
        Some(size),
        Some(size),
        Alignment::CENTER,
    )
}

pub(crate) fn code_fields(cx: &Cx, f: &Fm, code: &str) -> Node {
    let tv = f.form == crate::home::Form::Tv;
    let chars: Vec<char> = code.chars().collect();
    let mut cells = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        if i == chars.len() / 2 && !tv {
            cells.push(Node::fixed(6.0, 1.0));
        }
        // tvOS `CodeFields`: 92 bold in 120 x 160 on `raised`, corner 16, spacing 20 (read across the room).
        let cell = if tv {
            text(
                cx,
                &c.to_string(),
                st(92.0, 700),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Center,
            )
            .frame(Some(120.0), Some(160.0), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_RAISED), 16.0),
                Alignment::CENTER,
            )
        } else {
            text(
                cx,
                &c.to_string(),
                st(28.0, 600),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Center,
            )
            .frame(Some(46.0), Some(60.0), Alignment::CENTER)
            .background(
                Node::rect(
                    color(color::SURFACE_CONTROL),
                    if f.form == crate::home::Form::Touch {
                        10.0
                    } else {
                        12.0
                    },
                ),
                Alignment::CENTER,
            )
        };
        cells.push(cell);
    }
    let row = wide(
        Node::hstack(Align::Center, Some(if tv { 20.0 } else { 8.0 }), cells),
        Alignment::CENTER,
    );
    if tv {
        row
    } else {
        row.padding(ins(34.0, 0.0, 0.0, 0.0))
    }
}

/// The code boxes inside the countdown ring (desktop design: a 22-radius outline, 3 wide, 16 around the boxes; the track is
/// the selected fill, the accent part runs down with the core's `QuickConnectDeadline::fraction`). tv has no ring.
pub(crate) fn code_ring(f: &Fm, code: Node, left: u64) -> Node {
    if f.form == crate::home::Form::Tv {
        return code;
    }
    let track = Node::rect(swiftly_render::Color::CLEAR, 22.0).paint(swiftly_ui::Paint::Stroke {
        color: color(color::SURFACE_SELECTED),
        width: 3.0,
        radius: 22.0,
    });
    let part =
        Node::rect(swiftly_render::Color::CLEAR, 22.0).paint(swiftly_ui::Paint::TrimStroke {
            color: color(color::ACCENT_SELECTION),
            width: 3.0,
            radius: 22.0,
            from: 0.0,
            to: QuickConnectDeadline::fraction(left),
        });
    code.padding(ins(16.0, 16.0, 16.0, 16.0))
        .background(track, Alignment::CENTER)
        .background(part, Alignment::CENTER)
}

fn quick_body(cx: &Cx, f: &Fm, p: &Parts) -> Vec<Node> {
    let mut b = vec![
        text(
            cx,
            swiftly_l10n::tr(
                "Gib diesen Code in Jellyfin auf einem Gerät ein, an dem du schon angemeldet bist.",
            ),
            st(15.0, 400),
            color::TEXT_SECONDARY,
            Some(4),
            swiftly_text::Align::Start,
        )
        .padding(ins(10.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(e) = &p.error {
        b.push(
            wide(
                text(
                    cx,
                    e,
                    st(15.0, 400),
                    color::STATE_ERROR,
                    Some(3),
                    swiftly_text::Align::Center,
                ),
                Alignment::CENTER,
            )
            .padding(ins(40.0, 0.0, 0.0, 0.0)),
        );
    } else {
        b.push(code_ring(f, code_fields(cx, f, &p.code), p.left));
        b.push(
            wide(
                Node::hstack(
                    Align::Center,
                    Some(9.0),
                    vec![
                        dot(8.0),
                        tabular_text(
                            cx,
                            &waiting_for_approval(p.left),
                            st(13.0, 400),
                            color::TEXT_SECONDARY,
                            Some(1),
                            swiftly_text::Align::Start,
                        ),
                    ],
                ),
                Alignment::CENTER,
            )
            .padding(ins(22.0, 0.0, 0.0, 0.0)),
        );
    }
    let step = |n: u8, s: &str| {
        Node::hstack(
            Align::Start,
            Some(12.0),
            vec![
                text(
                    cx,
                    &n.to_string(),
                    st(13.0, 400),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .frame(Some(20.0), None, Alignment::LEADING),
                text(
                    cx,
                    s,
                    st(13.0, 400),
                    color::TEXT_SECONDARY,
                    Some(3),
                    swiftly_text::Align::Start,
                ),
            ],
        )
        .padding(ins(10.0, 0.0, 0.0, 0.0))
    };
    b.push(
        Node::vstack(
            Align::Start,
            Some(0.0),
            vec![
                wide(
                    Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(
                        None,
                        Some(1.0),
                        Alignment::CENTER,
                    ),
                    Alignment::CENTER,
                )
                .padding(ins(0.0, 0.0, 14.0, 0.0)),
                text(
                    cx,
                    swiftly_l10n::tr("So gehts"),
                    swiftly_design::TextStyle {
                        tracking: -0.2,
                        ..st(22.0, 700)
                    },
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                step(
                    1,
                    swiftly_l10n::tr("Jellyfin im Browser öffnen und anmelden"),
                ),
                step(
                    2,
                    swiftly_l10n::tr("Oben rechts aufs Profil, dann Quick Connect"),
                ),
                step(
                    3,
                    swiftly_l10n::tr("Code eingeben, dann geht es hier von selbst weiter"),
                ),
            ],
        )
        .padding(ins(38.0, 0.0, 0.0, 0.0)),
    );
    // `safeAreaInset(edge: .bottom)`: the button stays pinned (see `pinned_new_code`); room below the guide for it.
    b.push(Node::fixed(1.0, 52.0 + 24.0));
    b
}

/// "Neuen Code holen" pinned at the bottom of the touch and desktop page: padding 24 below, the form column wide.
fn pinned_new_code(cx: &Cx, f: &Fm, env: &Env, ctx: &Ctx) -> Node {
    let b = forms::button(
        cx,
        &ctx.icons,
        f,
        "newcode",
        swiftly_l10n::tr("Neuen Code holen"),
        None,
        false,
        false,
        true,
    );
    let col = wide(b, Alignment::CENTER)
        .padding(ins(0.0, f.edge, 0.0, f.edge))
        .frame(
            Some((f.col + 2.0 * f.edge).min(env.size.w)),
            None,
            Alignment::CENTER,
        );
    wide(col, Alignment::CENTER).padding(ins(0.0, 0.0, 24.0 + env.safe.bottom, 0.0))
}

fn address_body(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let mark = ctx
        .icons
        .node("hard-drives", 22.0, true, color(color::TEXT_PRIMARY))
        .frame(Some(44.0), Some(44.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 22.0),
            Alignment::CENTER,
        );
    let mut b = vec![
        wide(mark, Alignment::LEADING).padding(ins(8.0, 0.0, 0.0, 0.0)),
        wide(
            text(
                cx,
                swiftly_l10n::tr("Wo steht dein Jellyfin-Server?"),
                st(15.0, 400),
                color::TEXT_SECONDARY,
                Some(2),
                swiftly_text::Align::Start,
            ),
            Alignment::LEADING,
        )
        .padding(ins(14.0, 0.0, 0.0, 0.0)),
        forms::input_ex(
            cx,
            &ctx.icons,
            f,
            "field:addr",
            "globe",
            if f.form == crate::home::Form::Tv {
                swiftly_l10n::tr("tv.beispiel.de")
            } else {
                swiftly_l10n::tr("jellyfin.beispiel.de")
            },
            &p.shown(Field::Address),
            false,
            p.field == Field::Address,
            p.edit.as_ref(),
        )
        .padding(ins(24.0, 0.0, 0.0, 0.0)),
        forms::note(
            cx,
            f,
            if f.form == crate::home::Form::Tv {
                swiftly_l10n::tr("https:// kannst du weglassen.")
            } else {
                swiftly_l10n::tr(
                    "https:// kannst du weglassen. Du bleibst auch beim anderen Server angemeldet.",
                )
            },
            false,
            false,
        )
        .padding(ins(10.0, 2.0, 0.0, 0.0)),
        forms::button(
            cx,
            &ctx.icons,
            f,
            "connect",
            if p.checking {
                swiftly_l10n::tr("Verbinden…")
            } else {
                swiftly_l10n::tr("Verbinden")
            },
            None,
            true,
            false,
            !p.checking && !p.address.is_empty(),
        )
        .padding(ins(20.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(e) = &p.error {
        b.push(forms::note(cx, f, e, true, true).padding(ins(12.0, 0.0, 0.0, 0.0)));
    }
    b
}

fn credentials_body(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let mut b = vec![
        Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                dot(7.0),
                text(
                    cx,
                    &swiftly_l10n::t_args("Verbunden · Jellyfin %@", &["10.10.3".into()]),
                    st(12.0, 400),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
            ],
        )
        .padding(ins(8.0, 0.0, 0.0, 0.0)),
        forms::input_ex(
            cx,
            &ctx.icons,
            f,
            "field:user",
            "user",
            swiftly_l10n::tr("Benutzername"),
            &p.shown(Field::User),
            false,
            p.field == Field::User,
            p.edit.as_ref(),
        )
        .padding(ins(28.0, 0.0, 0.0, 0.0)),
        forms::input_ex(
            cx,
            &ctx.icons,
            f,
            "field:pass",
            "lock",
            swiftly_l10n::tr("Passwort"),
            &p.shown(Field::Password),
            true,
            p.field == Field::Password,
            p.edit.as_ref(),
        )
        .padding(ins(10.0, 0.0, 0.0, 0.0)),
        forms::button(
            cx,
            &ctx.icons,
            f,
            "signin",
            if p.checking {
                swiftly_l10n::tr("Anmelden…")
            } else {
                swiftly_l10n::tr("Anmelden")
            },
            None,
            true,
            false,
            !p.checking && !p.user.is_empty(),
        )
        .padding(ins(20.0, 0.0, 0.0, 0.0)),
        Node::hstack(
            Align::Center,
            Some(12.0),
            vec![
                wide(
                    Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(
                        None,
                        Some(1.0),
                        Alignment::CENTER,
                    ),
                    Alignment::CENTER,
                ),
                text(
                    cx,
                    swiftly_l10n::tr("oder"),
                    st(12.0, 400),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::Center,
                ),
                wide(
                    Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(
                        None,
                        Some(1.0),
                        Alignment::CENTER,
                    ),
                    Alignment::CENTER,
                ),
            ],
        )
        .padding(ins(16.0, 0.0, 0.0, 0.0)),
        forms::button(
            cx,
            &ctx.icons,
            f,
            "quick",
            swiftly_l10n::tr("Mit Quick Connect anmelden"),
            Some("television"),
            false,
            true,
            true,
        )
        .padding(ins(10.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(e) = &p.error {
        b.push(forms::note(cx, f, e, true, true).padding(ins(12.0, 0.0, 0.0, 0.0)));
    }
    b
}

fn accounts_body(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let rows = p
        .accounts
        .iter()
        .enumerate()
        .map(|(i, (name, server))| {
            forms::row(
                cx,
                &ctx.icons,
                f,
                &format!("acct:{i}"),
                "user",
                name,
                Some(server),
                if i == p.active {
                    Trail::Check
                } else {
                    Trail::None
                },
                true,
            )
        })
        .chain(p.needs_sign_in.iter().map(|line| {
            // An account that could not be read: listed, greyed, with what the user must do.
            // Dimmed, but a tap starts the sign-in for that server again.
            // A real button (role and key, `needs:{key}`), only drawn quiet: a disabled row took no tap (u7-1b).
            forms::row_ex(
                cx,
                &ctx.icons,
                f,
                &format!("needs:{}", line.key),
                "user",
                &line.name,
                Some(&line.under),
                Trail::None,
                true,
                true,
            )
            .opacity(0.5, swiftly_ui::Motion::Instant)
        }))
        .collect();
    // Per-row sign-out: one row per account under the list (the list row itself switches).
    let outs = p
        .accounts
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            forms::row(
                cx,
                &ctx.icons,
                f,
                &format!("out:{i}"),
                "sign-out",
                &swiftly_l10n::t_args("%@ abmelden", &[name.as_str().into()]),
                None,
                Trail::None,
                true,
            )
        })
        .collect();
    let mut body = Vec::new();
    if let Some(e) = &p.error {
        body.push(forms::note(cx, f, e, true, false).padding(ins(0.0, 0.0, 12.0, 0.0)));
    }
    body.extend([
        forms::setting_group(cx, f, swiftly_l10n::tr("Konten"), 18.0, rows),
        forms::setting_group(cx, f, swiftly_l10n::tr("Abmelden"), 18.0, outs),
        forms::button(
            cx,
            &ctx.icons,
            f,
            "add",
            swiftly_l10n::tr("Server hinzufügen"),
            Some("plug"),
            false,
            false,
            true,
        )
        .padding(ins(24.0, 0.0, 0.0, 0.0)),
    ]);
    body
}

/// A centred tv column on `reason` (`tvOS/QuickConnectView.swift`: no header, the title in the page, buttons in a row).
fn tv_page(rows: Vec<Node>) -> Node {
    let col = Node::vstack(Align::Center, Some(0.0), rows);
    crate::home::fill_frame(col, Alignment::CENTER).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

fn tv_title(cx: &Cx, s: &str) -> Node {
    text(
        cx,
        s,
        swiftly_design::TextStyle {
            tracking: 0.0,
            ..st(56.0, 700)
        },
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Center,
    )
}

/// tvOS Quick Connect: title, sentence 30 wide 1100, the code, "Läuft ab in m:ss", the guide 900 wide, three buttons.
fn tv_quick(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Node {
    let mut rows = vec![
        tv_title(cx, "Quick Connect"),
        text(
            cx,
            swiftly_l10n::tr(
                "Gib diesen Code in Jellyfin auf einem Gerät ein, an dem du schon angemeldet bist.",
            ),
            st(30.0, 400),
            color::TEXT_SECONDARY,
            Some(3),
            swiftly_text::Align::Center,
        )
        .frame(Some(1100.0), None, Alignment::CENTER)
        .padding(ins(16.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(e) = &p.error {
        rows.push(
            text(
                cx,
                e,
                st(30.0, 400),
                color::STATE_ERROR,
                Some(3),
                swiftly_text::Align::Center,
            )
            .frame(Some(1100.0), None, Alignment::CENTER)
            .padding(ins(56.0, 0.0, 0.0, 0.0)),
        );
    } else {
        rows.push(code_fields(cx, f, &p.code).padding(ins(56.0, 0.0, 0.0, 0.0)));
        rows.push(
            tabular_text(
                cx,
                &expires_in(p.left),
                st(24.0, 400),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Center,
            )
            .padding(ins(28.0, 0.0, 0.0, 0.0)),
        );
    }
    let step = |n: u8, s: &str| {
        Node::hstack(
            Align::Start,
            Some(20.0),
            vec![
                text(
                    cx,
                    &n.to_string(),
                    st(26.0, 500),
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .frame(Some(32.0), None, Alignment::LEADING),
                text(
                    cx,
                    s,
                    st(26.0, 500),
                    color::TEXT_SECONDARY,
                    Some(2),
                    swiftly_text::Align::Start,
                ),
            ],
        )
    };
    rows.push(
        Node::vstack(
            Align::Start,
            Some(14.0),
            vec![
                text(
                    cx,
                    swiftly_l10n::tr("So gehts"),
                    swiftly_design::TextStyle {
                        tracking: -0.2,
                        ..st(34.0, 700)
                    },
                    color::TEXT_PRIMARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                step(
                    1,
                    swiftly_l10n::tr("Jellyfin im Browser öffnen und anmelden"),
                ),
                step(
                    2,
                    swiftly_l10n::tr("Oben rechts aufs Profil, dann Quick Connect"),
                ),
                step(
                    3,
                    swiftly_l10n::tr("Code eingeben, dann geht es hier von selbst weiter"),
                ),
            ],
        )
        .frame(Some(900.0), None, Alignment::LEADING)
        .padding(ins(56.0, 0.0, 0.0, 0.0)),
    );
    rows.push(
        Node::hstack(
            Align::Center,
            Some(24.0),
            vec![
                forms::button(
                    cx,
                    &ctx.icons,
                    f,
                    "newcode",
                    swiftly_l10n::tr("Neuer Code"),
                    None,
                    false,
                    false,
                    true,
                )
                .frame(Some(300.0), None, Alignment::CENTER),
                forms::button(
                    cx,
                    &ctx.icons,
                    f,
                    "password",
                    swiftly_l10n::tr("Lieber Name und Passwort"),
                    None,
                    false,
                    false,
                    true,
                )
                .frame(Some(560.0), None, Alignment::CENTER),
                forms::button(
                    cx,
                    &ctx.icons,
                    f,
                    "back",
                    swiftly_l10n::tr("Zurück"),
                    None,
                    false,
                    false,
                    true,
                )
                .frame(Some(260.0), None, Alignment::CENTER),
            ],
        )
        .padding(ins(52.0, 0.0, 0.0, 0.0)),
    );
    tv_page(rows)
}

/// tvOS user name and password ("Anmelden", placeholder "Kennwort", "Lieber Quick Connect").
fn tv_password(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Node {
    let mut rows = vec![
        tv_title(cx, swiftly_l10n::tr("Anmelden")),
        Node::vstack(
            Align::Start,
            Some(20.0),
            vec![
                forms::input_ex(
                    cx,
                    &ctx.icons,
                    f,
                    "field:user",
                    "user",
                    swiftly_l10n::tr("Benutzername"),
                    &p.shown(Field::User),
                    false,
                    p.field == Field::User,
                    p.edit.as_ref(),
                ),
                forms::input_ex(
                    cx,
                    &ctx.icons,
                    f,
                    "field:pass",
                    "lock",
                    swiftly_l10n::tr("Kennwort"),
                    &p.shown(Field::Password),
                    true,
                    p.field == Field::Password,
                    p.edit.as_ref(),
                ),
            ],
        )
        .frame(Some(760.0), None, Alignment::CENTER)
        .padding(ins(56.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(e) = &p.error {
        rows.push(
            text(
                cx,
                e,
                st(30.0, 400),
                color::STATE_ERROR,
                Some(3),
                swiftly_text::Align::Center,
            )
            .frame(Some(1100.0), None, Alignment::CENTER)
            .padding(ins(28.0, 0.0, 0.0, 0.0)),
        );
    }
    rows.push(
        Node::hstack(
            Align::Center,
            Some(24.0),
            vec![
                forms::button(
                    cx,
                    &ctx.icons,
                    f,
                    "signin",
                    if p.checking {
                        swiftly_l10n::tr("Anmelden…")
                    } else {
                        swiftly_l10n::tr("Anmelden")
                    },
                    None,
                    true,
                    false,
                    !p.checking && !p.user.is_empty(),
                )
                .frame(Some(300.0), None, Alignment::CENTER),
                forms::button(
                    cx,
                    &ctx.icons,
                    f,
                    "quick",
                    swiftly_l10n::tr("Lieber Quick Connect"),
                    None,
                    false,
                    false,
                    true,
                )
                .frame(Some(460.0), None, Alignment::CENTER),
            ],
        )
        .padding(ins(52.0, 0.0, 0.0, 0.0)),
    );
    tv_page(rows)
}

fn view(p: &Parts, env: &Env, cx: &Cx, ctx: &Rc<Ctx>) -> Node {
    let page = page_view(p, env, cx, ctx);
    match sign_out_question(p, env, cx, ctx) {
        Some(question) => page.overlay(question, Alignment::TOP_LEADING),
        None => page,
    }
}

/// "Von … abmelden?" at the click, in the box the profile asks in (`ProfileView`: `signOutSheet`).
fn sign_out_question(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx) -> Option<Node> {
    let (i, at) = p.sign_out_ask?;
    let (name, _) = p.accounts.get(i)?;
    Some(crate::load_panel::action_sheet(
        cx,
        &ctx.icons,
        env,
        Some(at),
        &swiftly_l10n::t_args("Von %@ abmelden?", &[name.as_str().into()]),
        Some(swiftly_l10n::tr(
            "Du kannst dich jederzeit wieder anmelden.",
        )),
        &[crate::load_panel::SheetAct {
            key: "pick.o.0",
            symbol: "sign-out",
            label: swiftly_l10n::tr("Abmelden"),
            cautionary: true,
        }],
        "pick.o.1",
    ))
}

fn page_view(p: &Parts, env: &Env, cx: &Cx, ctx: &Rc<Ctx>) -> Node {
    if let Some(v) = &p.flow
        && crate::home::Form::of(env.idiom) == crate::home::Form::Desktop
    {
        let page = crate::login_flow::view(v, p, env, cx, &ctx.icons, &forms::fm(env));
        if v.state.step == swiftly_uniffi::LoginFlowStep::Code {
            let toast = login_mac::toast(
                cx,
                &ctx.icons,
                swiftly_l10n::tr("Code kopiert"),
                p.mac.copied,
            );
            return page.overlay(toast, Alignment::BOTTOM);
        }
        return page;
    }
    if crate::home::Form::of(env.idiom) == crate::home::Form::Tv {
        let f = forms::fm(env);
        match p.step {
            Step::Quick => return tv_quick(cx, &f, p, ctx),
            Step::Credentials => return tv_password(cx, &f, p, ctx),
            _ => {}
        }
    }
    let f = Fm {
        col: forms::fm(env).col.min(if p.step == Step::Accounts {
            560.0
        } else {
            420.0
        }),
        ..forms::fm(env)
    };
    if f.form == crate::home::Form::Desktop {
        let covered = |title: &str, body| {
            let col = Node::vstack(Align::Start, Some(0.0), body).frame(
                Some(f.col),
                None,
                Alignment::TOP_LEADING,
            );
            let col = crate::browse::wide(col, Alignment::TOP).padding(ins(0.0, 0.0, 48.0, 0.0));
            let scroll = Node::scroll(swiftly_layout::Axis::Vertical, None, col).key("form-scroll");
            forms::hosted_page(cx, &ctx.icons, env, &f, title, scroll)
        };
        if p.cover && p.step == Step::Share {
            // The first line stands where every page of the sign-in has its first slot.
            let mut rows = vec![Node::fixed(0.0, 74.0)];
            rows.extend(login_mac::share_rows(cx, &ctx.icons, &f, p));
            return covered("Quick Connect", rows);
        }
        return login_mac::view(p, env, cx, ctx, &f, || {
            let title = swiftly_l10n::tr("Profil wechseln");
            let body = accounts_body(cx, &f, p, ctx);
            if p.cover {
                return covered(title, body);
            }
            forms::page(cx, &ctx.icons, env, &f, title, None, body, None)
        });
    }
    let (title, body) = match p.step {
        Step::Address => (
            swiftly_l10n::tr("Server hinzufügen"),
            address_body(cx, &f, p, ctx),
        ),
        Step::Credentials => ("demo.swiftly.test", credentials_body(cx, &f, p, ctx)),
        Step::Quick => ("Quick Connect", quick_body(cx, &f, p)),
        Step::Accounts => (
            swiftly_l10n::tr("Konto wechseln"),
            accounts_body(cx, &f, p, ctx),
        ),
        Step::Share => (
            "Quick Connect",
            login_mac::share_rows(cx, &ctx.icons, &f, p),
        ),
        Step::Kind | Step::EmbyAddress | Step::EmbyCredentials | Step::Plex => (
            swiftly_l10n::tr("Server hinzufügen"),
            address_body(cx, &f, p, ctx),
        ),
    };
    let pinned = (p.step == Step::Quick).then(|| pinned_new_code(cx, &f, env, ctx));
    forms::page(cx, &ctx.icons, env, &f, title, None, body, pinned)
}

/// The sign-in flow and account switcher.
pub struct LoginScreen {
    /// The picture hub the shared frame hooks (the same slot as `Mac::hub`, which the pages draw their faces from).
    hub: crate::hub::HubSlot,
    /// Every text field of the flow: one editor each, the keyboard in one of them (the shared field model).
    book: crate::field_book::FieldBook<Field>,
    cx: Cx,
    /// The mouse button is down in a field: moving selects.
    dragging: bool,
    ui: Ui<Parts>,
    p: Parts,
    /// The host of the core's sign-in flow, when the screen runs over it.
    flow: Option<Box<crate::login_flow::FlowRun>>,
    /// The clock of the last frame (the ring and the shake of the flow's pages stand by it).
    flow_now: f64,
    /// The core's wait for the approval (`QuickConnectWait`): deadline on the clock, a failed question does not end it.
    quick_wait: Option<QuickConnectWait>,
    /// Seconds the tests let the wait run ahead.
    quick_skew: f64,
    /// Whether the server offers Quick Connect (`quickConnectOffered`), while the answer is on its way.
    offered_rx: Option<Pending<bool>>,
    closed: bool,
    /// The X of the profile place was pressed ([`Self::take_close_place`]).
    close_place: bool,
    signed_in: Option<String>,
    switched: Option<usize>,
    sign_out: Option<usize>,
    /// Where the button last went down.
    press_at: (f32, f32),
    add_server: bool,
    sign_in_again: Option<login_mac::Kind>,
    /// The key of that row ([`Self::take_sign_in_row`]).
    sign_in_row: Option<String>,
    /// The refused server this sign-in was opened for ([`Self::for_refused`]).
    refused: Option<(swiftly_jellyfin::ServerKind, String)>,
    /// The real server behind the flow (`None`: the scripted one of the demo).
    backend: Option<Rc<dyn SignInBackend>>,
    waiting: Option<Wait>,
    /// The text the user asked to copy (the shell puts it on the clipboard).
    copy: Option<String>,
    /// When the current Plex step or Emby load began.
    stage_since: Option<f64>,
    /// When the chip "Kopiert" came up (it goes after 1.4 s, as on the Mac).
    copied_at: Option<f64>,
    /// Servers found by the broadcast (live only).
    found_rx: Option<std::sync::mpsc::Receiver<Vec<FoundServer>>>,
    /// The full address behind each row of `Mac::found`.
    found_full: Vec<String>,
    /// The Emby user list while it loads.
    users_rx: Option<Pending<Vec<String>>>,
    /// The Plex worker's messages.
    plex_rx: Option<std::sync::mpsc::Receiver<PlexEvent>>,
    /// When the Plex wait began.
    plex_since: Option<f64>,
    /// How long plex.tv lets the code live (seconds; the scripted demo and an answer without a figure use 300).
    plex_total: u64,
    /// A page the shell should open in the browser.
    open: Option<String>,
    /// The page of the running Plex sign-in ("Seite noch mal öffnen").
    plex_url: Option<String>,
    /// When the share was approved.
    share_since: Option<f64>,
}

/// A result that arrives from a worker thread.
pub struct Pending<T>(pub std::sync::mpsc::Receiver<T>);

impl<T> Pending<T> {
    /// A pending value and the sender that fills it.
    pub fn channel() -> (std::sync::mpsc::Sender<T>, Pending<T>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (tx, Pending(rx))
    }
}

/// What the sign-in flow needs from a real server. Every call returns at once; the answer arrives in the `Pending`.
pub trait SignInBackend {
    /// The app core when the desktop sign-in runs over the core's flow (`LoginFlowModel`).
    fn flow_core(&self) -> Option<std::sync::Arc<crate::live::Core>> {
        None
    }
    /// Checks the typed address (scheme guess, `http` fallback, 8 s deadline). Answer: the address that works.
    fn connect(&self, typed: &str) -> Pending<Result<String, String>>;
    /// The open `InsecureServer` question of the last failed `connect` (u7-9), if there is one.
    fn take_insecure(&self) -> Option<swiftly_vm::InsecurePrompt> {
        None
    }
    /// The answer to the `InsecureServer` question (`true` = connect anyway), remembered for that server; then the
    /// address is checked again.
    fn insecure_answer(&self, _typed: &str, _allow: bool) -> Pending<Result<String, String>> {
        let (tx, rx) = Pending::channel();
        let _ = tx.send(Err(String::new()));
        rx
    }
    /// User name and password. Answer: the signed-in user name.
    fn password(&self, user: &str, password: &str) -> Pending<Result<String, String>>;
    /// Starts Quick Connect. Answer: the six-digit code.
    fn quick_start(&self) -> Pending<Result<String, String>>;
    /// Asks whether the code was approved. A failed question is `Failed`; it does not end the wait.
    fn quick_poll(&self) -> Pending<signin_flows::QuickAnswer>;
    /// Whether the checked server has Quick Connect switched on (`quickConnectOffered`).
    fn quick_offered(&self) -> Pending<bool> {
        let (tx, rx) = Pending::channel();
        let _ = tx.send(true);
        rx
    }
    /// The addresses of the servers that already have an account (hidden from the "Im Netzwerk gefunden" list, like the
    /// Mac's `ServerDiscovery.shown(found, except:)`).
    fn known_servers(&self) -> Vec<String> {
        Vec::new()
    }
    /// Hands the typed "Erweitert" headers over before the next address check; the transport sends them to that server.
    fn set_headers(&self, _headers: &[(String, String)]) {}
    /// Servers found on the local network, round by round (all found so far). `None`: no discovery.
    fn discover(&self) -> Option<std::sync::mpsc::Receiver<Vec<FoundServer>>> {
        None
    }
    /// Checks the typed Emby address.
    fn emby_connect(&self, _typed: &str) -> Pending<Result<EmbyFound, String>> {
        let (tx, rx) = Pending::channel();
        let _ = tx.send(Err(swiftly_l10n::tr(signin_flows::EMBY_DOWN).to_owned()));
        rx
    }
    /// The picture address of each user `emby_users` answered with (same order; `None`: no picture).
    fn emby_user_pictures(&self) -> Vec<Option<String>> {
        Vec::new()
    }
    /// The user names of the Emby server ("Wer schaut?").
    fn emby_users(&self) -> Pending<Vec<String>> {
        let (tx, rx) = Pending::channel();
        let _ = tx.send(Vec::new());
        rx
    }
    /// Approves the code another device shows with the signed-in account (`quickConnectShare`).
    fn quick_share(&self, _code: &str) -> Pending<Result<(), String>> {
        let (tx, rx) = Pending::channel();
        let _ = tx.send(Err(swiftly_l10n::tr("Nicht angemeldet.").to_owned()));
        rx
    }
    /// Starts the Plex sign-in. The worker sends the page to open, then the profiles, or a failure.
    fn plex_begin(&self) -> Option<std::sync::mpsc::Receiver<PlexEvent>> {
        None
    }
    /// Picks a Plex profile (`pin` empty for none) and lists the servers: (name, detail).
    fn plex_pick(
        &self,
        _index: usize,
        _pin: &str,
    ) -> Pending<Result<Vec<(String, String)>, String>> {
        let (tx, rx) = Pending::channel();
        let _ = tx.send(Err(swiftly_l10n::tr("Das hat nicht geklappt.").to_owned()));
        rx
    }
    /// Picks a Plex server and stores the account. Answer: the profile name.
    fn plex_finish(&self, _index: usize) -> Pending<Result<String, String>> {
        let (tx, rx) = Pending::channel();
        let _ = tx.send(Err(swiftly_l10n::tr("Das hat nicht geklappt.").to_owned()));
        rx
    }
}

enum Wait {
    Connect(Pending<Result<String, String>>),
    Password(Pending<Result<String, String>>),
    QuickStart(Pending<Result<String, String>>),
    QuickPoll(Pending<signin_flows::QuickAnswer>),
    EmbyConnect(Pending<Result<EmbyFound, String>>),
    PlexPick(Pending<Result<Vec<(String, String)>, String>>),
    PlexFinish(Pending<Result<String, String>>),
    Share(Pending<Result<(), String>>),
}

impl LoginScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// The flow over a real server, starting at the address.
    pub fn live(env: Env, cx: Cx, backend: Rc<dyn SignInBackend>) -> LoginScreen {
        let desktop = crate::home::Form::of(env.idiom) == crate::home::Form::Desktop;
        let mut s = LoginScreen::new(env, cx, if desktop { Start::Kind } else { Start::Address });
        s.p.mac.available = [true; 3];
        if desktop && let Some(core) = backend.flow_core() {
            let mut run = crate::login_flow::FlowRun::new(
                swiftly_uniffi::LoginFlowEntry::FirstRun,
                Some(core),
            );
            run.found_rx = backend.discover();
            s.flow = Some(Box::new(run));
        }
        s.found_rx = if s.flow.is_some() {
            None
        } else {
            backend.discover()
        };
        s.p.mac.version.clear();
        s.p.mac.found.clear();
        s.p.mac.users = None;
        s.p.mac.quick_offered = false;
        s.p.mac.server_name.clear();
        s.p.accounts.clear();
        s.p.code = String::new();
        s.backend = Some(backend);
        s.sync();
        s
    }

    /// Shows the real pictures of the Emby users and Plex profiles through `hub` (without it only the initials show).
    #[must_use]
    pub fn with_images(mut self, hub: Rc<crate::hub::ImageHub>) -> Self {
        crate::hub::HubSlotExt::attach(&self.p.mac.hub.0, hub);
        self.sync();
        self
    }

    /// The page stands in the profile's right column, beside its list.
    pub(crate) fn set_cover(&mut self, cover: bool) {
        self.p.cover = cover;
        self.sync();
    }

    /// The settings window it stands in closes: the page goes with it.
    pub(crate) fn leave(&mut self) {
        self.closed = true;
    }

    /// The X closed the whole settings window, once.
    pub(crate) fn take_close_place(&mut self) -> bool {
        std::mem::take(&mut self.close_place)
    }

    /// The flow as "Server hinzufügen" (the picker with its header; no change on touch and tv).
    #[must_use]
    pub fn into_add(self) -> LoginScreen {
        self.into_entry(swiftly_uniffi::LoginFlowEntry::AddServer)
    }

    /// The flow opened from inside the app at `entry` (`AddServerFlow`): the picker, a second account on a known server or
    /// a stored account that has to sign in again.
    #[must_use]
    pub fn into_entry(mut self, entry: swiftly_uniffi::LoginFlowEntry) -> LoginScreen {
        self.p.mac.add = true;
        if let Some(old) = self.flow.take() {
            let mut run = crate::login_flow::FlowRun::new(entry, old.core());
            run.found_rx = self.backend.as_ref().and_then(|b| b.discover());
            self.flow = Some(Box::new(run));
        }
        self.sync();
        self
    }

    /// The page that approves the code another device shows, over a real server.
    pub fn share(env: Env, cx: Cx, backend: Rc<dyn SignInBackend>) -> LoginScreen {
        let mut s = LoginScreen::new(env, cx, Start::Share);
        s.backend = Some(backend);
        s
    }

    /// The account list over the stored accounts of the real app (`accounts`: name and server, `active` the one in use).
    pub fn with_accounts(
        env: Env,
        cx: Cx,
        accounts: Vec<(String, String)>,
        active: usize,
    ) -> LoginScreen {
        let mut s = LoginScreen::new(env, cx, Start::Accounts);
        s.p.accounts = accounts;
        s.p.active = active;
        s.sync();
        s
    }

    /// Says `text` above the list: what was just asked for did not work.
    pub fn with_notice(mut self, text: &str) -> Self {
        self.p.error = Some(text.to_owned());
        self.sync();
        self
    }

    /// Tells the user that accounts could not be read (u7-1b): the notice stands above the list of accounts or the
    /// first sign-in step, and each server that needs a new sign-in is listed as a greyed row.
    pub fn with_unreadable(mut self, rows: Vec<SignInLine>, notice: Option<String>) -> Self {
        self.p.needs_sign_in = rows;
        self.p.error = notice;
        self.sync();
        self
    }

    /// Takes the answer of a worker thread, if it has come.
    fn poll_wait(&mut self) {
        use std::sync::mpsc::TryRecvError::{Disconnected, Empty};
        let Some(w) = self.waiting.take() else { return };
        macro_rules! take {
            ($rx:expr, $w:ident) => {
                match $rx.0.try_recv() {
                    Ok(v) => v,
                    Err(Empty) => {
                        self.waiting = Some(Wait::$w($rx));
                        return;
                    }
                    Err(Disconnected) => {
                        self.p.checking = false;
                        self.p.error =
                            Some(swiftly_l10n::tr("Die Verbindung ist abgebrochen.").into());
                        self.sync();
                        return;
                    }
                }
            };
        }
        match w {
            Wait::Connect(rx) => match take!(rx, Connect) {
                Ok(addr) => {
                    self.p.mac.server_name = addr
                        .trim_start_matches("https://")
                        .trim_start_matches("http://")
                        .trim_end_matches('/')
                        .to_owned();
                    self.p.address = addr;
                    self.p.checking = false;
                    self.p.error = None;
                    self.p.step = Step::Credentials;
                    self.p.field = Field::User;
                    self.p.mac.quick_offered = false;
                    self.offered_rx = self.backend.as_ref().map(|b| b.quick_offered());
                }
                Err(e) => {
                    self.p.checking = false;
                    self.p.mac.insecure = self.backend.as_ref().and_then(|b| b.take_insecure());
                    self.p.error = if self.p.mac.insecure.is_some() {
                        None
                    } else {
                        Some(e)
                    };
                }
            },
            Wait::Password(rx) => match take!(rx, Password) {
                Ok(user) => {
                    self.p.checking = false;
                    self.signed_in = Some(user);
                    self.closed = true;
                }
                Err(e) => {
                    self.p.checking = false;
                    self.p.error = Some(e);
                }
            },
            Wait::QuickStart(rx) => match take!(rx, QuickStart) {
                Ok(code) => {
                    self.p.code = code;
                    self.quick_wait = None;
                    self.quick_skew = 0.0;
                    self.p.left = QuickConnectDeadline::SECONDS;
                }
                Err(e) => self.p.error = Some(e),
            },
            Wait::EmbyConnect(rx) => match take!(rx, EmbyConnect) {
                Ok(f) => {
                    self.p.checking = false;
                    self.p.error = None;
                    self.p.address = f.address;
                    self.p.mac.kind = Kind::Emby;
                    self.p.mac.server_name = f.name;
                    self.p.mac.version = f.version;
                    self.p.mac.users = None;
                    self.p.step = Step::EmbyCredentials;
                    self.p.field = Field::User;
                    self.users_rx = self.backend.as_ref().map(|b| b.emby_users());
                }
                Err(e) => {
                    self.p.checking = false;
                    self.p.error = Some(e);
                }
            },
            Wait::PlexPick(rx) => match take!(rx, PlexPick) {
                Ok(servers) => {
                    self.p.mac.servers = servers;
                    self.p.mac.server_busy = None;
                    self.p.mac.server_failed.clear();
                    self.p.mac.plex = PlexStep::Servers;
                    self.p.mac.pin.clear();
                    self.p.mac.pin_state = PinState::Idle;
                }
                Err(e)
                    if e == swiftly_l10n::tr(
                        swiftly_plex::PlexError::ProfilePinWrong
                            .text_key()
                            .unwrap_or_default(),
                    ) =>
                {
                    self.p.mac.pin.clear();
                    self.p.mac.pin_state = PinState::Wrong;
                }
                Err(e) => {
                    self.p.mac.plex = PlexStep::Failed;
                    self.p.error = Some(e);
                }
            },
            Wait::PlexFinish(rx) => match take!(rx, PlexFinish) {
                Ok(name) => {
                    self.signed_in = Some(name);
                    self.closed = true;
                }
                Err(_) => {
                    // The row says "Antwortet gerade nicht. Versuch es noch mal."; the list stays.
                    if let Some(i) = self.p.mac.server_busy.take()
                        && !self.p.mac.server_failed.contains(&i)
                    {
                        self.p.mac.server_failed.push(i);
                    }
                }
            },
            Wait::Share(rx) => match take!(rx, Share) {
                Ok(()) => self.p.mac.share = login_mac::ShareState::Done,
                Err(e) => self.p.mac.share = login_mac::ShareState::Failed(e),
            },
            Wait::QuickPoll(rx) => {
                use signin_flows::QuickAnswer;
                let answer = take!(rx, QuickPoll);
                let state = match answer {
                    QuickAnswer::Waiting => QuickConnectState::Opened,
                    QuickAnswer::Failed => QuickConnectState::Failed,
                    QuickAnswer::Expired => QuickConnectState::Expired,
                    QuickAnswer::SignedIn(user) => {
                        self.signed_in = Some(user);
                        self.closed = true;
                        QuickConnectState::Released
                    }
                    QuickAnswer::SignInFailed(text) => {
                        self.p.error = Some(text);
                        QuickConnectState::Released
                    }
                };
                let event = self.quick_wait.as_mut().and_then(|w| w.answer(state));
                if let Some(WaitEvent::End(last)) = event {
                    self.quick_ended(last);
                }
            }
        }
        self.sync();
    }

    /// The wait is over without approval (`QuickConnectDeadline.endText`): the counter stands at 0:00 and the sentence
    /// is kept. The Mac window keeps the code on screen; the touch and tv pages show the sentence.
    fn quick_ended(&mut self, last: QuickConnectState) {
        self.p.left = 0;
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        self.p.error = Some(swiftly_l10n::error_text::quick_connect_end_text(
            &tr,
            last == QuickConnectState::Failed,
        ));
    }

    /// The Quick Connect wait of the core: counts the time left on the clock and asks every two seconds. A failed
    /// question does not end it (`AccountsHost.quickWait`).
    fn poll_quick(&mut self, now: f64) {
        if let Some(rx) = &self.offered_rx
            && let Ok(offered) = rx.0.try_recv()
        {
            self.p.mac.quick_offered = offered;
            self.offered_rx = None;
        }
        if self.p.step != Step::Quick || self.p.code.is_empty() {
            return;
        }
        let secs = (now + self.quick_skew) / 1000.0;
        let wait = self
            .quick_wait
            .get_or_insert_with(|| QuickConnectWait::start(secs));
        let step = wait.tick(secs);
        match step.event {
            Some(WaitEvent::Rest(left)) => self.p.left = left.max(0) as u64,
            Some(WaitEvent::End(last)) => self.quick_ended(last),
            _ => {}
        }
        if step.ask
            && self.waiting.is_none()
            && let Some(b) = self.backend.clone()
        {
            self.waiting = Some(Wait::QuickPoll(b.quick_poll()));
        }
    }
}

impl LoginScreen {
    /// The flow for `env`, starting at `start`.
    pub fn new(env: Env, cx: Cx, start: Start) -> LoginScreen {
        let p = Parts {
            step: match start {
                Start::Address => Step::Address,
                Start::Accounts => Step::Accounts,
                Start::Share => Step::Share,
                Start::Kind | Start::AddKind
                    if crate::home::Form::of(env.idiom) == crate::home::Form::Desktop =>
                {
                    Step::Kind
                }
                Start::Kind | Start::AddKind => Step::Address,
            },
            field: if start == Start::Share {
                Field::Share
            } else {
                Field::Address
            },
            mac: Mac {
                add: start == Start::AddKind,
                ..Mac::new()
            },
            address: String::new(),
            user: String::new(),
            password: String::new(),
            checking: false,
            code: CODE.to_owned(),
            error: None,
            left: QuickConnectDeadline::SECONDS,
            accounts: vec![
                ("Paul".into(), browse::SERVER.into()),
                ("Mama".into(), browse::SERVER.into()),
                ("Paul".into(), "kino.zuhause.example".into()),
            ],
            sign_out_ask: None,
            needs_sign_in: Vec::new(),
            active: 0,
            edit: None,
            flow: None,
            cover: false,
        };
        let text_cx = cx.clone();
        let ctx = Rc::new(Ctx {
            icons: Icons::new(&cx, env.scale),
        });
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &ctx),
            p.clone(),
            env,
            cx,
        );
        LoginScreen {
            hub: Rc::clone(&p.mac.hub.0),
            ui,
            p,
            flow: None,
            flow_now: 0.0,
            quick_wait: None,
            quick_skew: 0.0,
            offered_rx: None,
            closed: false,
            close_place: false,
            signed_in: None,
            switched: None,
            sign_out: None,
            press_at: (0.0, 0.0),
            add_server: false,
            sign_in_again: None,
            sign_in_row: None,
            refused: None,
            backend: None,
            waiting: None,
            copy: None,
            stage_since: None,
            copied_at: None,
            found_rx: None,
            found_full: Vec::new(),
            users_rx: None,
            plex_rx: None,
            plex_since: None,
            plex_total: 300,
            open: None,
            plex_url: None,
            share_since: None,
            book: crate::field_book::FieldBook::new(),
            cx: text_cx,
            dragging: false,
        }
    }

    /// Whether a worker is running or the Quick Connect wait is on (the app keeps drawing frames). Every answer that is
    /// still on its way counts: it must wake the window when it arrives, not on the next key or mouse move.
    pub fn pending(&self) -> bool {
        self.flow.is_some()
            || self.backend.is_some()
                && (self.waiting.is_some()
                    || self.p.step == Step::Quick
                    || self.plex_rx.is_some()
                    || self.offered_rx.is_some()
                    || self.users_rx.is_some()
                    || (self.found_rx.is_some() && self.p.step == Step::Address))
    }

    /// The step in front.
    pub fn step(&self) -> Step {
        self.p.step
    }
    /// The error line, if any.
    pub fn error(&self) -> Option<&str> {
        self.p.error.as_deref()
    }
    /// The user that signed in (the flow is done).
    pub fn signed_in(&self) -> Option<&str> {
        self.signed_in.as_deref()
    }
    /// The account picked in the list.
    pub fn switched(&self) -> Option<usize> {
        self.switched
    }
    /// The account whose sign-out was asked for and confirmed (taken once).
    pub fn take_sign_out(&mut self) -> Option<usize> {
        self.sign_out.take()
    }
    /// The host has taken the picked account.
    pub fn clear_switched(&mut self) {
        self.switched = None;
    }
    /// Whether "Server hinzufügen" was tapped in the account list.
    pub fn add_server(&mut self) -> bool {
        std::mem::take(&mut self.add_server)
    }
    /// The server kind whose greyed "Neu anmelden nötig" row was tapped (taken once): the host opens its sign-in.
    pub fn take_sign_in_again(&mut self) -> Option<login_mac::Kind> {
        self.sign_in_again.take()
    }
    /// Which of the rows of [`Self::with_unreadable`] it was (taken once): two servers of one kind are two rows.
    pub fn take_sign_in_row(&mut self) -> Option<String> {
        self.sign_in_row.take()
    }
    /// This sign-in answers the row of the refused server at `address`.
    #[must_use]
    pub fn for_refused(mut self, kind: swiftly_jellyfin::ServerKind, address: String) -> Self {
        self.refused = Some((kind, address));
        self
    }
    /// The refused server this sign-in was opened for.
    pub fn refused(&self) -> Option<&(swiftly_jellyfin::ServerKind, String)> {
        self.refused.as_ref()
    }
    /// Seconds left of the Quick Connect code.
    pub fn seconds_left(&self) -> u64 {
        self.p.left
    }
    /// Escape goes back from every flow page, also with a field focused (the Mac's `cancelAction` button).
    pub fn escape_backs(&self) -> bool {
        true
    }
    /// Whether typed text goes into a field.
    pub fn wants_text(&self) -> bool {
        if let Some(r) = &self.flow {
            return crate::login_flow::field_of(&r.state).is_some();
        }
        matches!(
            self.p.step,
            Step::Address
                | Step::Credentials
                | Step::EmbyAddress
                | Step::EmbyCredentials
                | Step::Share
        ) || (self.p.step == Step::Plex && self.p.mac.plex == PlexStep::Pin)
    }
    /// The text of the field that has the keyboard.
    fn field_mut(&mut self) -> &mut String {
        match self.p.field {
            Field::Address => &mut self.p.address,
            Field::User => &mut self.p.user,
            Field::Password => &mut self.p.password,
            Field::HName(i) => {
                let n = self.p.mac.headers.len();
                &mut self.p.mac.headers[i.min(n.saturating_sub(1))].0
            }
            Field::HValue(i) => {
                let n = self.p.mac.headers.len();
                &mut self.p.mac.headers[i.min(n.saturating_sub(1))].1
            }
            Field::Pin => &mut self.p.mac.pin,
            Field::Share => &mut self.p.mac.share_code,
        }
    }
    /// The composition of the input method (empty ends it).
    pub fn set_preedit(&mut self, text: &str) {
        self.edit(&TextInputEvent::Preedit {
            text: text.to_owned(),
            cursor: Some((text.len(), text.len())),
        });
    }
    /// What the input method needs: whether it may open, whether the field is a password, and the caret's rectangle
    /// in window points (the candidate window sits there).
    pub fn ime_state(&self) -> crate::ime::ImeState {
        let area = match self.ui.frame_of(swiftly_ui::field::CONTENT_KEY) {
            Some([x, y, _, h]) => {
                // The candidate window sits at the caret (inside the composition while one is open).
                let caret = self.book.state(self.p.field).and_then(|s| {
                    let d = s.editor.display();
                    let style = self.field_style();
                    let layout = self.cx.text.borrow_mut().layout(
                        &d.text,
                        &style,
                        None,
                        None,
                        swiftly_text::Align::Start,
                    );
                    d.caret
                        .or(d.preedit.as_ref().map(|r| r.end))
                        .or(Some(d.text.len()))
                        .map(|c| layout.caret_rect(c, 1.5).x)
                });
                Some([x + caret.unwrap_or(0.0), y, 1.5, h])
            }
            None => self.ui.frame_of(crate::forms::CARET_KEY),
        };
        crate::ime::ImeState {
            allowed: self.wants_text(),
            password: matches!(
                self.p.field,
                Field::Password | Field::Pin | Field::HValue(_)
            ),
            area,
        }
    }
    /// The type of the focused field in this idiom (the Mac layout's rows are 14, television 28, the rest 15; the code of
    /// another device has its own), so a click and the input method find the caret where it is drawn.
    fn field_style(&self) -> swiftly_text::TextStyle {
        if self.p.field == Field::Share {
            return login_mac::share_style();
        }
        let size = match crate::home::Form::of(self.ui.env().idiom) {
            crate::home::Form::Tv => 28.0,
            crate::home::Form::Desktop => login_mac::FIELD_SIZE,
            crate::home::Form::Touch => 15.0,
        };
        swiftly_text::TextStyle::new(size, 400)
    }
    /// Typed text.
    pub fn type_text(&mut self, s: &str) {
        self.edit(&TextInputEvent::Text(s.to_owned()));
    }
    /// Backspace.
    pub fn backspace(&mut self) {
        self.edit(&TextInputEvent::Key(
            swiftly_text::EditKey::Backspace,
            swiftly_text::Mods::NONE,
        ));
    }
    /// Ctrl+A: selects the whole text of the field that has the keyboard.
    pub fn select_all(&mut self) {
        self.edit(&TextInputEvent::SelectAll);
    }
    /// Uses another clipboard than the system's (tests).
    pub fn set_clipboard(&mut self, clip: Box<dyn swiftly_text::Clipboard>) {
        self.book.set_clipboard(clip);
    }
    /// Makes sure the editor of `f` exists (password fields mask and never give text away, the PIN takes four digits).
    fn ensure_field(&mut self, f: Field) {
        self.book.ensure(f, || match f {
            Field::Password | Field::HValue(_) => TextEditor::single_line().password(),
            Field::Pin => TextEditor::single_line().max_len(4),
            Field::Share => TextEditor::single_line().max_len(8),
            _ => TextEditor::single_line(),
        });
    }
    /// Gives the keyboard to the field the form says has it and loads its text into the editor.
    fn bind_editor(&mut self) {
        let f = self.p.field;
        self.ensure_field(f);
        self.book.focus(f, 0.0);
        let text = self.field_mut().clone();
        self.book.set_text(f, &text);
    }
    /// One text-input event for the field in front (typing, caret keys, selection, clipboard, undo, composition). The
    /// editor is the single state machine; the form's strings follow it. Returns whether a field took it.
    pub fn edit(&mut self, ev: &TextInputEvent) -> bool {
        if !self.wants_text() {
            return false;
        }
        if self.flow_state().map(|s| s.step) == Some(swiftly_uniffi::LoginFlowStep::PlexPin) {
            return self.flow_pin(ev);
        }
        self.bind_editor();
        let f = self.p.field;
        let Some(out) = self.book.apply(ev, 0.0) else {
            return false;
        };
        let text = self.book.text(f).to_owned();
        *self.field_mut() = text;
        if out.text_changed {
            // A changed address ends the check that is still running (`addressChanged` -> `checkTask.cancel`): its answer
            // is for the old text and must not take the user to the sign-in.
            if matches!(self.p.field, Field::Address)
                && matches!(self.waiting, Some(Wait::Connect(_) | Wait::EmbyConnect(_)))
            {
                self.waiting = None;
                self.p.checking = false;
            }
            self.p.error = None;
            self.p.mac.pin_state = PinState::Idle;
            if self.p.step == Step::Plex && self.p.field == Field::Pin {
                self.check_pin();
            }
        }
        if out.submitted {
            self.submit();
        }
        self.sync();
        true
    }
    /// What of a text field lies at `(x, y)`.
    pub(crate) fn text_hit(&self, x: f32, y: f32) -> swiftly_ui::field::TextHit {
        self.ui.text_hit(x, y)
    }

    /// The mouse went down at `(x, y)` (page coordinates): the field under it gets the keyboard and the caret goes where
    /// the pointer is (a double click selects the word).
    pub fn pointer_press(&mut self, x: f32, y: f32, shift: bool) {
        self.press_at = (x, y);
        if !self.wants_text() {
            return;
        }
        for (key, f) in [
            ("field:addr", Field::Address),
            ("field:user", Field::User),
            ("field:pass", Field::Password),
        ] {
            let Some([fx, fy, fw, fh]) = self.ui.frame_of(key) else {
                continue;
            };
            if x < fx || x > fx + fw || y < fy || y > fy + fh {
                continue;
            }
            self.p.field = f;
            self.bind_editor();
            self.dragging = true;
            self.place_caret(f, x, shift);
            return;
        }
    }
    /// The mouse moved with the button down: the selection follows.
    pub fn pointer_drag(&mut self, x: f32, _y: f32) {
        if self.dragging && self.wants_text() {
            let f = self.p.field;
            self.place_caret(f, x, true);
        }
    }
    /// The mouse button went up.
    pub fn pointer_release(&mut self) {
        self.dragging = false;
    }
    fn place_caret(&mut self, f: Field, x: f32, extend: bool) {
        let Some(state) = self.book.state(f) else {
            return;
        };
        let d = state.editor.display();
        let Some([tx, ..]) = self.ui.frame_of(swiftly_ui::field::CONTENT_KEY) else {
            return;
        };
        let style = self.field_style();
        let layout = self.cx.text.borrow_mut().layout(
            &d.text,
            &style,
            None,
            None,
            swiftly_text::Align::Start,
        );
        let index = layout.hit_test(x - tx, 0.0);
        let _ = self
            .book
            .apply(&TextInputEvent::SetCaret { index, extend }, 0.0);
        self.sync();
    }
    /// The editor's display for the field in front, for drawing.
    fn current_display(&mut self) -> Option<swiftly_text::Display> {
        if !self.wants_text() {
            return None;
        }
        self.bind_editor();
        self.book.state(self.p.field).map(|s| s.editor.display())
    }
    /// A caret key without the editor in the way (tests of the old selection model).
    pub fn deselect(&mut self) {
        self.edit(&TextInputEvent::Key(
            swiftly_text::EditKey::Right,
            swiftly_text::Mods::NONE,
        ));
    }
    /// Whether the whole text of the field in front is selected (tests).
    pub fn is_selected(&self) -> bool {
        let Some(state) = self.book.state(self.p.field) else {
            return false;
        };
        !state.editor.text().is_empty()
            && state.editor.selection() == (0..state.editor.text().len())
    }
    /// The text of the field in front (tests).
    pub fn field_text(&mut self) -> String {
        self.field_mut().clone()
    }
    /// Tab and Shift+Tab: the keyboard goes to the next (previous) field of the step, in reading order. Returns whether
    /// there was another field to go to.
    pub fn tab_field(&mut self, reverse: bool) -> bool {
        if !self.wants_text() {
            return false;
        }
        let mut order = vec![Field::User, Field::Password];
        if let Some(r) = &self.flow {
            use swiftly_uniffi::LoginFlowStep as S;
            match r.state.step {
                S::Address if self.p.mac.advanced && !self.p.mac.headers.is_empty() => {
                    order = vec![Field::Address];
                    for i in 0..self.p.mac.headers.len() {
                        order.extend([Field::HName(i), Field::HValue(i)]);
                    }
                }
                S::Password if r.state.user_editable => {}
                _ => return false,
            }
        } else if !matches!(self.p.step, Step::Credentials | Step::EmbyCredentials) {
            return false;
        }
        let at = order.iter().position(|f| *f == self.p.field).unwrap_or(0);
        let next = if reverse {
            (at + order.len() - 1) % order.len()
        } else {
            (at + 1) % order.len()
        };
        self.p.field = order[next];
        self.bind_editor();
        self.sync();
        true
    }
    /// Return: the primary button of the step.
    pub fn submit(&mut self) {
        if let Some(r) = &self.flow {
            let k = match r.state.step {
                swiftly_uniffi::LoginFlowStep::Address => "connect",
                swiftly_uniffi::LoginFlowStep::Password => "signin",
                swiftly_uniffi::LoginFlowStep::Insecure => "insecure:allow",
                _ => return,
            };
            self.flow_key_action(&Action::from(k));
            return;
        }
        match self.p.step {
            Step::Address | Step::EmbyAddress => self.connect(),
            Step::Credentials | Step::EmbyCredentials => self.sign_in(),
            Step::Plex if self.p.mac.plex == PlexStep::Pin => self.check_pin(),
            Step::Share => self.share_code(),
            _ => {}
        }
    }

    /// The answer to the `InsecureServer` question. Allow checks the address again over http; decline shows the first
    /// reason on the address step.
    fn answer_insecure(&mut self, allow: bool) {
        if self.p.mac.insecure.take().is_none() {
            return;
        }
        if let Some(b) = self.backend.clone()
            && self.waiting.is_none()
        {
            self.p.checking = true;
            self.p.error = None;
            self.waiting = Some(Wait::Connect(b.insecure_answer(&self.p.address, allow)));
        }
    }

    fn connect(&mut self) {
        if self.p.address.is_empty() {
            return;
        }
        if let Some(b) = self.backend.clone() {
            if self.waiting.is_none() {
                self.p.checking = true;
                self.p.error = None;
                self.p.mac.insecure = None;
                b.set_headers(&self.p.mac.headers);
                self.waiting = Some(if self.p.step == Step::EmbyAddress {
                    Wait::EmbyConnect(b.emby_connect(&self.p.address))
                } else {
                    Wait::Connect(b.connect(&self.p.address))
                });
            }
            return;
        }
        let emby = self.p.step == Step::EmbyAddress;
        if self.p.address.contains("offline") {
            self.p.error = Some(if emby {
                swiftly_l10n::tr(signin_flows::EMBY_DOWN).into()
            } else {
                swiftly_l10n::tr(signin_flows::JELLYFIN_DOWN).into()
            });
        } else {
            self.p.error = None;
            self.p.field = Field::User;
            if emby {
                self.p.step = Step::EmbyCredentials;
                self.p.mac.kind = Kind::Emby;
                self.p.mac.server_name = "Emby Zuhause".into();
                self.p.mac.version = "4.8.8.0".into();
                self.p.mac.users = None;
                self.stage_since = None;
            } else {
                self.p.step = Step::Credentials;
            }
        }
    }

    fn sign_in(&mut self) {
        if self.p.user.is_empty() {
            return;
        }
        if let Some(b) = self.backend.clone() {
            if self.waiting.is_none() {
                self.p.checking = true;
                self.p.error = None;
                self.waiting = Some(Wait::Password(b.password(&self.p.user, &self.p.password)));
            }
            return;
        }
        if self.p.password == "falsch" {
            self.p.error =
                Some(swiftly_l10n::tr("Benutzername oder Passwort stimmt nicht.").into());
        } else {
            self.signed_in = Some(self.p.user.clone());
            self.closed = true;
        }
    }

    /// Sends the typed code to the server (needs four characters).
    fn share_code(&mut self) {
        if self.p.mac.share_code.chars().count() < 4
            || self.waiting.is_some()
            || self.p.mac.share == login_mac::ShareState::Done
        {
            return;
        }
        if let Some(b) = self.backend.clone() {
            self.p.mac.share = login_mac::ShareState::Running;
            self.waiting = Some(Wait::Share(b.quick_share(&self.p.mac.share_code)));
        }
    }

    fn start_quick(&mut self) {
        if let Some(b) = self.backend.clone() {
            self.p.code = String::new();
            self.waiting = Some(Wait::QuickStart(b.quick_start()));
        }
    }

    fn sync(&mut self) {
        self.flow_sync();
        self.p.edit = self.current_display();
        self.ui.set_parts(self.p.clone());
    }

    fn clock(&mut self, now: f64) {
        self.tick(now);
    }

    /// This screen has no drag.
    fn panned(&mut self, _: &swiftly_ui::Action, _: swiftly_ui::Phase, _: (f32, f32)) {}

    /// This screen asks for no frames of its own.
    fn extra_frame(&self) -> bool {
        false
    }

    fn go_back(&mut self) -> bool {
        if self.p.sign_out_ask.take().is_some() {
            return true;
        }
        if let Some(r) = &self.flow {
            // The first page of the flow has nothing before it: there the way back leaves the flow (`LoginFlowView.page`),
            // except at the first sign-in, which is the whole app until somebody is signed in.
            let (step, first) = (
                r.state.step,
                r.state.entry == swiftly_uniffi::LoginFlowEntry::FirstRun,
            );
            if step == swiftly_uniffi::LoginFlowStep::Welcome {
                return first;
            }
            self.flow_key_action(&Action::from("back"));
            return first || self.flow_state().map(|s| s.step) != Some(step);
        }
        match self.p.step {
            Step::Quick => {
                self.p.step = Step::Credentials;
                self.p.error = None;
                self.quick_wait = None;
                // Leaving the code halts the wait: no more questions, a late approval signs nobody in.
                if matches!(self.waiting, Some(Wait::QuickPoll(_) | Wait::QuickStart(_))) {
                    self.waiting = None;
                }
                true
            }
            Step::Credentials => {
                self.p.step = Step::Address;
                self.p.field = Field::Address;
                self.p.error = None;
                true
            }
            Step::Address if self.p.mac.via_picker => {
                self.p.step = Step::Kind;
                self.p.error = None;
                true
            }
            Step::EmbyCredentials => {
                self.p.step = Step::EmbyAddress;
                self.p.field = Field::Address;
                self.p.error = None;
                true
            }
            Step::EmbyAddress => {
                self.p.step = Step::Kind;
                self.p.error = None;
                true
            }
            Step::Plex => {
                self.stage_since = None;
                if matches!(
                    self.p.mac.plex,
                    PlexStep::Start
                        | PlexStep::Opening
                        | PlexStep::Waiting
                        | PlexStep::Loading
                        | PlexStep::Failed
                ) {
                    self.plex_rx = None;
                    self.plex_since = None;
                }
                self.p.error = None;
                let several = self.p.mac.profiles.len() > 1;
                self.p.mac.plex = match self.p.mac.plex {
                    PlexStep::Start => {
                        self.p.step = Step::Kind;
                        PlexStep::Start
                    }
                    PlexStep::Pin | PlexStep::Servers | PlexStep::Loading if several => {
                        PlexStep::Profiles
                    }
                    PlexStep::Pin | PlexStep::Servers | PlexStep::Loading => {
                        self.p.step = Step::Kind;
                        PlexStep::Start
                    }
                    _ => PlexStep::Start,
                };
                true
            }
            // The first start has nowhere to go back to; "Server hinzufügen" closes.
            Step::Kind => !self.p.mac.add,
            _ => false,
        }
    }

    /// The scripted waits of the Emby user list and the Plex steps (the demo has no server).
    fn mac_tick(&mut self, now: f64) {
        if self.backend.is_some() {
            self.live_tick(now);
            return;
        }
        match self.p.step {
            Step::EmbyCredentials if self.p.mac.users.is_none() => {
                let since = *self.stage_since.get_or_insert(now);
                if now - since >= 600.0 {
                    self.p.mac.users = Some(vec!["Paul".into(), "Mama".into(), "Gast".into()]);
                    self.sync();
                }
            }
            Step::Plex => {
                let since = *self.stage_since.get_or_insert(now);
                let el = (now - since).max(0.0);
                match self.p.mac.plex {
                    PlexStep::Opening if el >= 800.0 => {
                        self.p.mac.plex = PlexStep::Waiting;
                        self.p.mac.plex_left = self.plex_total;
                        self.p.code = "K7QM".into();
                        self.stage_since = None;
                    }
                    PlexStep::Waiting => {
                        self.p.mac.plex_left = self.plex_total.saturating_sub((el / 1000.0) as u64);
                        if el >= 3000.0 {
                            self.p.mac.plex = PlexStep::Loading;
                            self.stage_since = None;
                        }
                    }
                    PlexStep::Loading if el >= 800.0 => {
                        self.p.mac.plex = PlexStep::Profiles;
                        self.stage_since = None;
                    }
                    _ => {}
                }
                self.sync();
            }
            _ => {}
        }
    }

    /// The messages of the workers of the real flows: servers found, Emby users, the Plex steps.
    fn live_tick(&mut self, now: f64) {
        if let Some(rx) = &self.found_rx {
            let mut latest = None;
            while let Ok(list) = rx.try_recv() {
                latest = Some(list);
            }
            if let Some(list) = latest {
                let known = self
                    .backend
                    .as_ref()
                    .map(|b| b.known_servers())
                    .unwrap_or_default();
                let except: Vec<Option<&str>> = known.iter().map(|k| Some(k.as_str())).collect();
                let list = swiftly_jellyfin::discovery::shown(&list, &except);
                self.p.mac.found = list
                    .iter()
                    .map(|f| (f.name.clone(), f.short_address()))
                    .collect();
                self.found_full = list.into_iter().map(|f| f.address).collect();
            }
        }
        if let Some(rx) = &self.users_rx
            && let Ok(users) = rx.0.try_recv()
        {
            self.p.mac.users = Some(users);
            self.p.mac.user_pics = self
                .backend
                .as_ref()
                .map(|b| b.emby_user_pictures())
                .unwrap_or_default();
            self.users_rx = None;
        }
        let mut events = Vec::new();
        if let Some(rx) = &self.plex_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                PlexEvent::Open(url) => {
                    self.plex_url = Some(url.clone());
                    self.open = Some(url);
                    self.p.mac.plex = PlexStep::Waiting;
                    self.plex_since = None;
                    self.plex_total = 300;
                }
                PlexEvent::Expiry(secs) => self.plex_total = secs,
                PlexEvent::Pictures(list) => self.p.mac.profile_pics = list,
                PlexEvent::Account(name) => self.p.mac.plex_account = name,
                PlexEvent::Profiles(list) => {
                    self.p.mac.profiles = list;
                    self.plex_rx = None;
                    // One profile (or none) is taken at once; the chooser is for several (`PlexSignInModel`).
                    if self.p.mac.profiles.len() <= 1 {
                        self.p.mac.profile = 0;
                        self.plex_pick("");
                    } else {
                        self.p.mac.plex = PlexStep::Profiles;
                    }
                }
                PlexEvent::Failed(text) => {
                    self.p.mac.plex = PlexStep::Failed;
                    self.p.mac.plex_problem = crate::login_mac::PlexProblem::Other;
                    self.p.error = Some(text);
                    self.plex_rx = None;
                }
                PlexEvent::Expired => {
                    self.p.mac.plex = PlexStep::Failed;
                    self.p.mac.plex_problem = crate::login_mac::PlexProblem::Expired;
                    self.plex_rx = None;
                }
                PlexEvent::Unreachable => {
                    self.p.mac.plex = PlexStep::Failed;
                    self.p.mac.plex_problem = crate::login_mac::PlexProblem::Unreachable;
                    self.plex_rx = None;
                }
            }
        }
        if self.p.step == Step::Plex && self.p.mac.plex == PlexStep::Pin {
            // Digits only, four of them, and the fourth sends the PIN (`pinEntry`).
            let digits: String = self
                .p
                .mac
                .pin
                .chars()
                .filter(char::is_ascii_digit)
                .take(4)
                .collect();
            if digits != self.p.mac.pin {
                self.p.mac.pin = digits;
            }
            if !self.p.mac.pin.is_empty() && self.p.mac.pin_state == PinState::Wrong {
                self.p.mac.pin_state = PinState::Idle;
            }
            if self.p.mac.pin.len() == 4 && self.waiting.is_none() {
                self.check_pin();
            }
        }
        if self.p.mac.plex == PlexStep::Waiting && self.p.step == Step::Plex {
            let since = *self.plex_since.get_or_insert(now);
            self.p.mac.plex_left = self
                .plex_total
                .saturating_sub(((now - since).max(0.0) / 1000.0) as u64);
        }
        self.sync();
    }

    /// Sends the profile (and its PIN) to plex.tv and lists the servers.
    fn plex_pick(&mut self, pin: &str) {
        let Some(b) = self.backend.clone() else {
            return;
        };
        if self.waiting.is_none() {
            self.p.mac.pin_state = if pin.is_empty() {
                PinState::Idle
            } else {
                PinState::Checking
            };
            if pin.is_empty() {
                self.p.mac.plex = PlexStep::Loading;
            }
            self.waiting = Some(Wait::PlexPick(b.plex_pick(self.p.mac.profile, pin)));
        }
    }

    /// The PIN of a protected Plex profile (the demo knows 1234).
    fn check_pin(&mut self) {
        if self.p.mac.pin.chars().count() < 4 {
            return;
        }
        if self.backend.is_some() {
            let pin = self.p.mac.pin.clone();
            self.plex_pick(&pin);
            return;
        }
        if self.p.mac.pin == "1234" {
            self.p.mac.pin_state = PinState::Idle;
            self.p.mac.plex = PlexStep::Servers;
        } else {
            self.p.mac.pin_state = PinState::Wrong;
        }
        self.p.mac.pin.clear();
    }

    /// Opens the sign-in of `kind` as the picker's card would (the "Neu anmelden nötig" row).
    pub fn start_kind(&mut self, kind: login_mac::Kind) {
        // Over the core's flow the kind is an intent: the flow owns the step, the page only draws it.
        if self.flow.is_some() {
            let kind = match kind {
                login_mac::Kind::Jellyfin => swiftly_jellyfin::ServerKind::Jellyfin,
                login_mac::Kind::Emby => swiftly_jellyfin::ServerKind::Emby,
                login_mac::Kind::Plex => swiftly_jellyfin::ServerKind::Plex,
            };
            self.flow_send(swiftly_uniffi::LoginFlowIntent::PickKind { kind });
            return;
        }
        if let Some(i) = login_mac::Kind::ORDER.iter().position(|k| *k == kind) {
            self.pick_kind(i);
        }
    }

    /// Like [`start_kind`](Self::start_kind), with the address the refused account was signed in at: the address field
    /// opens filled in (u7-5 prefill). A kind without an address step (Plex) ignores it.
    pub fn start_kind_at(&mut self, kind: login_mac::Kind, address: Option<&str>) {
        self.start_kind(kind);
        if self.flow.is_some() {
            if let Some(address) = address.filter(|a| !a.is_empty()) {
                self.flow_send(swiftly_uniffi::LoginFlowIntent::EditAddress {
                    text: address.to_owned(),
                });
            }
            return;
        }
        if let Some(address) = address.filter(|a| !a.is_empty())
            && matches!(self.p.step, Step::Address | Step::EmbyAddress)
        {
            self.p.address = address.to_owned();
            // The editor was bound to the empty field on arrival: bind it again to the filled one.
            self.bind_editor();
            self.sync();
        }
    }

    fn pick_kind(&mut self, i: usize) {
        if !self.p.mac.available.get(i).copied().unwrap_or(false) {
            return;
        }
        self.p.error = None;
        self.stage_since = None;
        match Kind::ORDER[i] {
            Kind::Jellyfin => {
                self.p.step = Step::Address;
                self.p.mac.via_picker = true;
                self.p.field = Field::Address;
            }
            Kind::Emby => {
                self.p.step = Step::EmbyAddress;
                self.p.mac.kind = Kind::Emby;
                self.p.mac.via_picker = true;
                self.p.field = Field::Address;
            }
            Kind::Plex => {
                self.p.step = Step::Plex;
                self.p.mac.plex = PlexStep::Start;
            }
        }
        // The address field has the keyboard on arrival (the Mac: `inputField = .address`): bind its editor now, not
        // only with the next frame or the first key.
        if self.wants_text() {
            self.dragging = false;
            self.sync();
        }
    }

    /// The frame `(x, y, w, h)` of the control with `key`, in the page's own coordinates (tests).
    #[doc(hidden)]
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// The text typed into the address field and whether that field has the keyboard (tests).
    #[doc(hidden)]
    pub fn address_state(&self) -> (String, bool) {
        (
            self.p.address.clone(),
            self.p.field == Field::Address && self.p.edit.is_some(),
        )
    }

    /// The page the shell should open in the browser (the Plex sign-in).
    pub fn take_open(&mut self) -> Option<String> {
        self.open.take()
    }

    /// The pointer moved with no button held (hover).
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
    }

    /// The text the user asked to copy (the Quick Connect code); the shell puts it on the clipboard.
    pub fn take_copy(&mut self) -> Option<String> {
        self.copy.take()
    }

    /// Presses the control with `key` as a tap does (tests, goldens).
    #[doc(hidden)]
    pub fn press(&mut self, key: &str) {
        self.tapped(&Action::from(key));
        self.sync();
    }

    /// The text the focused field draws (bullets for a hidden password); `None` while no field has the keyboard (tests).
    #[doc(hidden)]
    pub fn shown_text(&self) -> Option<String> {
        self.p.edit.as_ref().map(|d| d.text.clone())
    }

    /// The Plex step in front.
    pub fn plex_step(&self) -> PlexStep {
        self.p.mac.plex
    }

    /// Advances the countdown; the wait ends with an error text when the code runs out.
    fn tick(&mut self, now: f64) {
        if self.flow.is_some() {
            self.flow_tick(now);
            return;
        }
        self.poll_wait();
        if self.p.mac.share == login_mac::ShareState::Done {
            // "Freigegeben. …", then back after two seconds.
            let since = *self.share_since.get_or_insert(now);
            if now - since >= 2000.0 {
                self.closed = true;
            }
        }
        self.poll_quick(now);
        self.mac_tick(now);
        if self.p.mac.copied {
            let since = *self.copied_at.get_or_insert(now);
            if now - since >= 1400.0 {
                self.copied_at = None;
                self.p.mac.copied = false;
                self.sync();
            }
        }
        // A picture that arrived rebuilds the page (the shared hub counts loads; the app's frame runs the hub itself).
        let stamp = crate::hub::HubSlotExt::stamp(&self.p.mac.hub.0);
        if stamp != self.p.mac.pictures {
            self.p.mac.pictures = stamp;
            self.sync();
        }
    }

    /// Opens the Quick Connect step as the button does (tests, goldens).
    #[doc(hidden)]
    pub fn quick_for_tests(&mut self) {
        self.tapped(&Action::from("quick"));
    }

    /// Marks a kind card as preparing ("Einen Moment …", its mark breathes); `None` clears it.
    pub fn set_kind_busy(&mut self, kind: Option<usize>) {
        self.p.mac.busy = kind;
        self.sync();
    }

    /// Lets the wait run `seconds` further (tests, goldens).
    pub fn skip_wait(&mut self, seconds: u64) {
        self.quick_skew += seconds as f64 * 1000.0;
    }

    /// The taps whose key ends in a number: kind cards, found servers, headers, profiles, servers, users.
    fn tapped_numbered(&mut self, a: &Action) {
        for i in 0..8 {
            let is = |s: &str| *a == Action::from(format!("{s}:{i}").as_str());
            if is("kind") {
                self.pick_kind(i);
            } else if is("adv:del") {
                if i < self.p.mac.headers.len() {
                    self.p.mac.headers.remove(i);
                    self.p.field = Field::Address;
                }
            } else if is("found") {
                if let Some(full) = self
                    .found_full
                    .get(i)
                    .cloned()
                    .or_else(|| self.p.mac.found.get(i).map(|f| f.1.clone()))
                {
                    self.p.address = full;
                    self.connect();
                }
            } else if is("profile") {
                if let Some((_, protected)) = self.p.mac.profiles.get(i).cloned() {
                    self.p.mac.profile = i;
                    self.p.mac.pin.clear();
                    self.p.mac.pin_state = PinState::Idle;
                    self.p.mac.plex = if protected {
                        PlexStep::Pin
                    } else {
                        PlexStep::Servers
                    };
                    self.p.field = Field::Pin;
                    if !protected && self.backend.is_some() {
                        self.plex_pick("");
                    }
                }
            } else if is("server") {
                if let Some(b) = self.backend.clone() {
                    if self.waiting.is_none() && i < self.p.mac.servers.len() {
                        self.p.mac.server_busy = Some(i);
                        self.p.mac.server_failed.retain(|f| *f != i);
                        self.waiting = Some(Wait::PlexFinish(b.plex_finish(i)));
                    }
                } else if let Some((name, _)) = self.p.mac.servers.get(i) {
                    self.signed_in = Some(name.clone());
                    self.closed = true;
                }
            } else if is("user")
                && let Some(u) = self.p.mac.users.as_ref().and_then(|l| l.get(i)).cloned()
            {
                self.p.user = u;
                self.p.field = Field::Password;
            }
        }
    }

    /// The question before an account goes: it stands at the click, or at its row when the keyboard asked.
    fn ask_sign_out(&mut self, i: usize) {
        let (x, y) = self.press_at;
        let row = self.ui.frame_of(format!("out:{i}").as_str());
        let at = match row {
            Some([rx, ry, rw, rh]) if x < rx || x > rx + rw || y < ry || y > ry + rh => {
                (rx + rw / 2.0, ry + rh / 2.0)
            }
            _ => (x, y),
        };
        self.p.sign_out_ask = Some((i, at));
    }

    fn tapped(&mut self, a: &Action) {
        // An open question takes every press: "Abmelden" is the one yes, a click beside the box the no.
        if let Some((i, _)) = self.p.sign_out_ask {
            if *a == Action::from("pick.o.0") {
                self.sign_out = Some(i);
            }
            if *a == Action::from("pick.o.0") || *a == Action::from("pick.o.1") {
                self.p.sign_out_ask = None;
            }
            return;
        }
        if *a == Action::from("place:close") {
            self.close_place = true;
            self.closed = true;
            return;
        }
        if self.flow.is_some() {
            if self.flow_headers_tap(a) {
                return;
            }
            if *a == Action::from("copy") {
                let code = self
                    .flow
                    .as_ref()
                    .and_then(|r| r.state.code.as_ref())
                    .and_then(|c| c.code.clone());
                if let Some(code) = code {
                    self.copy = Some(code);
                    self.p.mac.copied = true;
                    self.copied_at = None;
                    self.sync();
                }
                return;
            }
            if *a == Action::from("back") {
                self.back(0.0);
                return;
            }
            // The page of plex.tv opens only on the user's tap (`LoginDock.primary("Plex öffnen")`).
            if *a == Action::from("plexopen") {
                self.open = self
                    .flow
                    .as_ref()
                    .and_then(|r| r.state.plex_link.as_ref())
                    .map(|l| l.url.clone());
                return;
            }
            for k in ["field:addr", "field:user", "field:pass", "eye"] {
                if *a == Action::from(k) {
                    self.flow_field(k);
                    return;
                }
            }
            if !self.needs_tapped(a) {
                self.flow_key_action(a);
            }
            return;
        }
        // A tap on a header row's name or value field gives that field the keyboard (the older pages had no taps for them,
        // only the new row did: the value field could not be focused, issue 95).
        for i in 0..self.p.mac.headers.len() {
            let field = if *a == Action::from(format!("field:hn{i}").as_str()) {
                Field::HName(i)
            } else if *a == Action::from(format!("field:hv{i}").as_str()) {
                Field::HValue(i)
            } else {
                continue;
            };
            self.p.field = field;
            self.sync();
            return;
        }
        let is = |s: &str| *a == Action::from(s);
        if is("back") {
            self.back(0.0);
        } else if is("field:addr") {
            self.p.field = Field::Address;
        } else if is("field:user") {
            self.p.field = Field::User;
        } else if is("field:pass") {
            self.p.field = Field::Password;
        } else if is("connect") {
            self.connect();
        } else if is("insecure:allow") || is("insecure:decline") {
            self.answer_insecure(is("insecure:allow"));
        } else if is("signin") {
            self.sign_in();
        } else if is("quick") {
            self.p.step = Step::Quick;
            self.p.error = None;
            self.p.left = QuickConnectDeadline::SECONDS;
            self.quick_wait = None;
            self.start_quick();
        } else if is("password") {
            self.p.step = Step::Credentials;
            self.p.error = None;
        } else if is("newcode") {
            self.p.error = None;
            self.p.left = QuickConnectDeadline::SECONDS;
            self.quick_wait = None;
            self.start_quick();
        } else if is("add") {
            self.add_server = true;
        } else if is("adv:toggle") {
            self.p.mac.advanced = !self.p.mac.advanced;
        } else if is("adv:add") {
            self.p.mac.headers.push((String::new(), String::new()));
            self.p.field = Field::HName(self.p.mac.headers.len() - 1);
        } else if is("retry") {
            self.connect();
        } else if is("copy") {
            self.copy = Some(self.p.code.clone());
            self.p.mac.copied = true;
            self.copied_at = None;
        } else if is("plexstart") || is("plexagain") {
            // "Erneut versuchen" / "Neuen Code holen" start the sign-in again (`actions.start`).
            self.p.mac.plex = PlexStep::Opening;
            self.stage_since = None;
            self.p.error = None;
            self.plex_since = None;
            self.plex_rx = self.backend.as_ref().and_then(|b| b.plex_begin());
        } else if is("plexreopen") {
            self.open = self.plex_url.clone();
        } else if is("plexother") {
            // "Anderes Plex-Konto": back to the first page of the sign-in.
            if self.waiting.is_none() {
                self.p.mac.plex = PlexStep::Start;
                self.p.mac.plex_account.clear();
                self.p.mac.server_failed.clear();
            }
        } else if is("plexreload") {
            self.p.mac.server_failed.clear();
            if self
                .p
                .mac
                .profiles
                .get(self.p.mac.profile)
                .is_some_and(|x| x.1)
            {
                self.p.mac.plex = PlexStep::Pin;
                self.p.field = Field::Pin;
            } else {
                self.plex_pick("");
            }
        } else if is("share") {
            self.share_code();
        } else if is("field:share") {
            self.p.field = Field::Share;
        } else if is("pinboxes") {
            self.p.field = Field::Pin;
        } else {
            self.tapped_numbered(a);
        }
        let _ = self.needs_tapped(a);
        for i in 0..self.p.accounts.len() {
            if is(&format!("out:{i}")) {
                self.ask_sign_out(i);
            }
            if is(&format!("acct:{i}")) {
                self.p.active = i;
                self.switched = Some(i);
                self.closed = true;
            }
        }
    }

    crate::form_io!();
}

impl crate::forms::Embeds for LoginScreen {}

/// The two arguments of a countdown text (`%lld:%@`, seconds as two digits).
fn countdown_args(left: u64) -> [swiftly_l10n::Arg; 2] {
    [
        swiftly_l10n::Arg::Int((left / 60) as i64),
        swiftly_l10n::Arg::Str(format!("{:02}", left % 60)),
    ]
}

/// "Läuft ab in 4:59" under the Quick Connect code.
pub(crate) fn expires_in(left: u64) -> String {
    swiftly_vm::login_flow::quick_connect_expires_in(
        &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
        left as i64,
    )
}

/// "Warte auf Freigabe · noch 4:59".
pub(crate) fn waiting_for_approval(left: u64) -> String {
    swiftly_l10n::t_args(
        "Warte auf Freigabe \u{00B7} noch %lld:%@",
        &countdown_args(left),
    )
}

/// "Warte auf Plex · noch 4:59".
pub(crate) fn waiting_for_plex(left: u64) -> String {
    swiftly_l10n::t_args(
        "Warte auf Plex \u{00B7} noch %lld:%@",
        &countdown_args(left),
    )
}

/// The desktop sign-in over the core's flow (`login_flow`): the keyboard and the buttons feed intents, the page draws
/// `LoginFlowState`.
impl LoginScreen {
    /// A screen over the core's flow without a real server: the steps the intents reach by themselves (tests, proofs).
    pub fn flow_scripted(env: Env, cx: Cx, entry: swiftly_uniffi::LoginFlowEntry) -> LoginScreen {
        let mut s = LoginScreen::new(env, cx, Start::Kind);
        s.flow = Some(Box::new(crate::login_flow::FlowRun::new(entry, None)));
        s.sync();
        s
    }

    /// One intent of a test or proof into the flow.
    pub fn flow_send(&mut self, intent: swiftly_uniffi::LoginFlowIntent) {
        if let Some(r) = &mut self.flow {
            r.send(intent);
        }
        self.sync();
    }

    /// Shows or hides the Quick Connect panel beside Who and Password (on by default on the desktop).
    pub fn flow_side_code(&mut self, on: bool) {
        if let Some(r) = &mut self.flow {
            r.set_side_code(on);
        }
        self.sync();
    }

    /// The state the core gave the page.
    pub fn flow_state(&self) -> Option<&swiftly_uniffi::LoginFlowState> {
        self.flow.as_ref().map(|r| &r.state)
    }

    fn flow_sync(&mut self) {
        let Some(r) = self.flow.as_mut() else { return };
        if std::mem::take(&mut r.headers_left) {
            self.p.mac.headers.clear();
            if self.p.mac.advanced {
                self.p.mac.headers.push((String::new(), String::new()));
            }
            if matches!(self.p.field, Field::HName(_) | Field::HValue(_)) {
                self.p.field = Field::Address;
            }
        }
        let st = r.state.clone();
        // The core has handed the session over: "Hallo" stays as it was drawn until the app takes the page away.
        if st.step == swiftly_uniffi::LoginFlowStep::Done && self.p.flow.is_some() {
            return;
        }
        // The keyboard stays in the field the user chose while the step has it (a header row, the name while it is typed),
        // else it goes to the step's first one.
        if let Some(f) = crate::login_flow::field_on(&st, self.p.field) {
            self.p.field = f;
        }
        let mut intents = Vec::new();
        if st.step == swiftly_uniffi::LoginFlowStep::Address {
            if st.address != r.typed[0]
                && st.address != self.p.address
                && self.p.address == r.typed[0]
            {
                self.p.address = st.address.clone();
                r.typed[0] = st.address.clone();
            } else if self.p.address != r.typed[0] {
                r.typed[0] = self.p.address.clone();
                intents.push(swiftly_uniffi::LoginFlowIntent::EditAddress {
                    text: self.p.address.clone(),
                });
            }
        }
        if st.step == swiftly_uniffi::LoginFlowStep::Password {
            if self.p.user != r.typed[1] {
                r.typed[1] = self.p.user.clone();
                intents.push(swiftly_uniffi::LoginFlowIntent::EditUser {
                    text: self.p.user.clone(),
                });
            } else if st.user != self.p.user && st.user != r.typed[1] {
                self.p.user = st.user.clone();
                r.typed[1] = st.user.clone();
            }
            if self.p.password != r.typed[2] {
                r.typed[2] = self.p.password.clone();
                intents.push(swiftly_uniffi::LoginFlowIntent::EditPassword {
                    text: self.p.password.clone(),
                });
            }
        } else if !self.p.password.is_empty() {
            self.p.password.clear();
            r.typed[2].clear();
        }
        if st.step == swiftly_uniffi::LoginFlowStep::Address {
            use swiftly_uniffi::LoginFlowIntent as In;
            // The header rows typed under "Erweitert" go to the core, which sends them with the address check.
            let want = &self.p.mac.headers;
            while r.typed_headers.len() > want.len() {
                let index = (r.typed_headers.len() - 1) as u32;
                r.typed_headers.pop();
                intents.push(In::RemoveHeader { index });
            }
            while r.typed_headers.len() < want.len() {
                r.typed_headers.push((String::new(), String::new()));
                intents.push(In::AddHeader);
            }
            for (i, row) in want.iter().enumerate() {
                if r.typed_headers[i] != *row {
                    r.typed_headers[i] = row.clone();
                    intents.push(In::EditHeader {
                        index: i as u32,
                        name: row.0.clone(),
                        value: row.1.clone(),
                    });
                }
            }
        }
        for i in intents {
            r.send(i);
        }
        // The eye of the password field: with it open the editor shows the typed text instead of bullets.
        if let Some(st) = self.book.state_mut(Field::Password) {
            st.editor.set_password(!r.reveal);
        }
        let view = crate::login_flow::FlowView {
            state: r.state.clone(),
            reveal: r.reveal,
            shift: r.shift(self.flow_now),
            hello_image: r.hello_image.clone(),
            ring: if crate::login_flow::shows_ring(&r.state) {
                (self.flow_now / crate::login_flow::RING_TURN_MS
                    * f64::from(crate::login_flow::RING_STEPS)) as u64 as u8
                    % crate::login_flow::RING_STEPS
            } else {
                0
            },
        };
        self.p.flow = Some(Rc::new(view));
    }

    /// Typing on the PIN page: every digit goes to the core, which checks after the fourth.
    fn flow_pin(&mut self, ev: &TextInputEvent) -> bool {
        use swiftly_uniffi::LoginFlowIntent as In;
        let intents: Vec<In> = match ev {
            TextInputEvent::Text(t) | TextInputEvent::Commit(t) => t
                .chars()
                .filter(char::is_ascii_digit)
                .map(|c| In::PlexPinDigit {
                    digit: c.to_string(),
                })
                .collect(),
            TextInputEvent::Key(swiftly_text::EditKey::Backspace, _) => vec![In::PlexPinDelete],
            _ => return false,
        };
        if let Some(r) = self.flow.as_mut() {
            for i in intents {
                r.send(i);
            }
        }
        self.sync();
        true
    }

    /// "Anmelden" is never dead: the core names what is missing and the keyboard jumps there.
    fn flow_jump(&mut self) {
        if let Some(s) = self.flow_state()
            && s.step == swiftly_uniffi::LoginFlowStep::Password
        {
            if s.user_editable && self.p.user.trim().is_empty() {
                self.p.field = Field::User;
            } else if self.p.password.is_empty() {
                self.p.field = Field::Password;
            }
            self.sync();
        }
    }

    /// The taps of "Erweitert" on the address page (the rows live in the page state, `flow_sync` hands them to the core).
    fn flow_headers_tap(&mut self, a: &Action) -> bool {
        if *a == Action::from("adv:toggle") {
            self.p.mac.advanced = !self.p.mac.advanced;
            // It opens with one empty row, so the first tap already shows where to type.
            if self.p.mac.advanced && self.p.mac.headers.is_empty() {
                self.p.mac.headers.push((String::new(), String::new()));
            }
        } else if *a == Action::from("adv:add") {
            self.p.mac.headers.push((String::new(), String::new()));
            self.p.field = Field::HName(self.p.mac.headers.len() - 1);
        } else {
            for i in 0..self.p.mac.headers.len() {
                if *a == Action::from(format!("adv:del:{i}").as_str()) {
                    self.p.mac.headers.remove(i);
                    self.p.field = Field::Address;
                } else if *a == Action::from(format!("field:hn{i}").as_str()) {
                    self.p.field = Field::HName(i);
                } else if *a == Action::from(format!("field:hv{i}").as_str()) {
                    self.p.field = Field::HValue(i);
                } else {
                    continue;
                }
                self.sync();
                return true;
            }
            return false;
        }
        self.sync();
        true
    }

    /// A row "Neu anmelden nötig" was tapped: the host opens the sign-in of that server ([`Self::take_sign_in_again`]).
    fn needs_tapped(&mut self, a: &Action) -> bool {
        let Some(line) = self
            .p
            .needs_sign_in
            .iter()
            .find(|l| *a == Action::from(format!("needs:{}", l.key).as_str()))
        else {
            return false;
        };
        self.sign_in_row = Some(line.key.clone());
        self.sign_in_again = login_mac::Kind::ORDER
            .into_iter()
            .find(|k| k.shown().starts_with(line.name.as_str()));
        true
    }

    /// A button or row of the flow's page was tapped: its intent goes to the core.
    fn flow_key_action(&mut self, a: &Action) {
        let Some(r) = self.flow.as_mut() else { return };
        let Some(intent) = crate::login_flow::tapped(&r.state, a) else {
            return;
        };
        r.send(intent);
        self.sync();
        if *a == Action::from("signin") {
            self.flow_jump();
        }
    }

    fn flow_field(&mut self, key: &str) {
        match key {
            "field:addr" => self.p.field = Field::Address,
            "field:user" => self.p.field = Field::User,
            "field:pass" => self.p.field = Field::Password,
            _ => {
                if let Some(r) = self.flow.as_mut() {
                    r.reveal = !r.reveal;
                }
            }
        }
        self.sync();
    }

    fn flow_tick(&mut self, now: f64) {
        self.flow_now = now;
        let Some(r) = self.flow.as_mut() else { return };
        let was_wrong = r.state.error.is_some();
        let mut changed = r.pump(now);
        let refused = !was_wrong && r.state.error.is_some();
        if let Some(name) = r.done.take() {
            self.signed_in = Some(name);
        }
        if refused {
            self.flow_jump();
        }
        // What moves by the clock: the ring of a wait and the shake of a refusal.
        let moving = self.flow.as_ref().is_some_and(|r| {
            crate::login_flow::shows_ring(&r.state)
                || self.p.flow.as_ref().is_some_and(|v| v.shift != 0.0)
                || r.shift(now) != 0.0
        });
        changed |= moving;
        if self.p.mac.copied {
            let since = *self.copied_at.get_or_insert(now);
            if now - since >= 1400.0 {
                self.copied_at = None;
                self.p.mac.copied = false;
                changed = true;
            }
        }
        // A picture that arrived rebuilds the page.
        let stamp = crate::hub::HubSlotExt::stamp(&self.p.mac.hub.0);
        if stamp != self.p.mac.pictures {
            self.p.mac.pictures = stamp;
            changed = true;
        }
        if changed {
            self.sync();
        }
    }
}
