//! The desktop sign-in over the core's flow (`LoginFlowModel`, the same one the Apple and Android shells use): the core
//! owns every step, title, line, note, account and error text; this module only draws `LoginFlowState` and runs the
//! effects the core asks for (network and the secret store), answering with the matching intent. No wording of its own
//! apart from the button labels (catalogue keys).

use crate::browse::wide;
use crate::forms::{self, Fm};
use crate::home::ins;
use crate::live::Core;
use crate::login_mac::{input_row, input_row_with, left, outline, primary, t, warn};
use crate::login_screen::Field;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use swiftly_design::tokens_generated::color;
use swiftly_jellyfin::{LoginCode, QuickConnectState, ServerKind};
use swiftly_layout::{Align, Alignment};
use swiftly_net::ErrorKind;
use swiftly_ui::components::color as paint;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Cx, Env, Node};
use swiftly_uniffi::{
    LoginFlowEffect as E, LoginFlowEntry, LoginFlowError, LoginFlowIntent as I, LoginFlowModel,
    LoginFlowPoll, LoginFlowState, LoginFlowStep as S, ServerCardInfo, WhoUserInfo,
};

/// What the page draws: the core's state plus the one local choice of the eye in the password field.
#[derive(Clone, PartialEq)]
pub struct FlowView {
    /// The core's state.
    pub state: LoginFlowState,
    /// The eye is open (the typed password shows).
    pub reveal: bool,
}

/// The host of one run of the flow.
pub struct FlowRun {
    model: Arc<LoginFlowModel>,
    /// The state the page draws.
    pub state: LoginFlowState,
    core: Option<Arc<Core>>,
    tx: Sender<I>,
    rx: Receiver<I>,
    base: Option<String>,
    kind: ServerKind,
    code: Option<LoginCode>,
    quick_session: Option<swiftly_jellyfin::Session>,
    /// The user name once the core reached `Done`.
    pub done: Option<String>,
    /// The page to open in the browser.
    pub open: Option<String>,
    last_tick: f64,
    /// What the fields held when the core last heard of them: address, user, password.
    pub(crate) typed: [String; 3],
    /// The header rows the core was last told about.
    pub(crate) typed_headers: Vec<(String, String)>,
    /// The eye of the password field.
    pub(crate) reveal: bool,
    /// The address check answered and the public user list ("Wer schaut?") is still on its way.
    pub(crate) users_pending: bool,
    pub(crate) found_rx: Option<Receiver<Vec<swiftly_jellyfin::discovery::FoundServer>>>,
}

fn flow_error(e: &ErrorKind) -> LoginFlowError {
    match e {
        ErrorKind::InvalidServerUrl => LoginFlowError::InvalidServerUrl,
        ErrorKind::NotAuthenticated => LoginFlowError::NotAuthenticated,
        ErrorKind::TwoFactor => LoginFlowError::TwoFactor,
        ErrorKind::Http { status, .. } => LoginFlowError::Http { status: *status },
        ErrorKind::Network { code } => LoginFlowError::Network { code: *code },
        ErrorKind::Certificate(r) => LoginFlowError::Certificate { cause: (*r).into() },
        ErrorKind::QuickConnectExpired => LoginFlowError::QuickConnectExpired,
        ErrorKind::Cancelled => LoginFlowError::Cancelled,
        other => LoginFlowError::Other {
            text: format!("{other:?}"),
        },
    }
}

fn kind_of(product: Option<&str>, expected: ServerKind) -> ServerKind {
    if product.is_some_and(|p| p.contains("Jellyfin")) {
        ServerKind::Jellyfin
    } else {
        expected
    }
}

/// What an address check found: an Engine answers the old public info as "Jellyfin Server" too, so its own
/// answer (`/swiftly/v1/system`, name and version included) decides before the old classifier does.
fn found_kind(
    detected: swiftly_jellyfin::Detected,
    expected: ServerKind,
) -> (ServerKind, Option<String>, Option<String>) {
    let kind = match &detected {
        swiftly_jellyfin::Detected::Engine(_) => ServerKind::Swiftly,
        swiftly_jellyfin::Detected::Classic(info) => {
            kind_of(info.product_name.as_deref(), expected)
        }
    };
    let info = detected.public_info();
    (kind, info.server_name, info.version)
}

impl FlowRun {
    /// Opens the flow. `core` is the real app (`None`: scripted states only, no effect runs).
    pub fn new(entry: LoginFlowEntry, core: Option<Arc<Core>>) -> Self {
        let model = LoginFlowModel::new(entry, swiftly_l10n::current_locale().tag());
        let (tx, rx) = channel();
        let mut run = Self {
            state: model.state(),
            model,
            core,
            tx,
            rx,
            base: None,
            kind: ServerKind::Jellyfin,
            code: None,
            quick_session: None,
            done: None,
            open: None,
            last_tick: 0.0,
            typed: Default::default(),
            typed_headers: Vec::new(),
            reveal: false,
            users_pending: false,
            found_rx: None,
        };
        // The desktop design draws no code panel: Quick Connect is a button under the people ("Wer schaut?") and
        // a quiet line under the fields; the code gets its own page (`set_side_code(true)` still turns the panel on).
        run.effects();
        run
    }

    /// Shows or hides the Quick Connect panel beside Who and Password; runs the effects the switch causes.
    pub fn set_side_code(&mut self, on: bool) {
        self.state = self.model.set_side_code(on);
        self.effects();
    }

    /// The app core the effects run on.
    pub fn core(&self) -> Option<Arc<Core>> {
        self.core.clone()
    }

    /// One intent from the user (or an answer); runs the effects it asks for.
    pub fn send(&mut self, intent: I) {
        self.state = self.model.send(intent);
        self.effects();
    }

    /// The clock and the answers that arrived; `true` when the state changed.
    pub fn pump(&mut self, now_ms: f64) -> bool {
        let before = self.state.clone();
        let lists: Vec<_> = self
            .found_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        {
            for list in lists {
                let card = |f: &swiftly_jellyfin::discovery::FoundServer,
                            kind: ServerKind,
                            version: Option<String>| ServerCardInfo {
                    id: f.id.clone(),
                    name: f.name.clone(),
                    https: f.address.starts_with("https://"),
                    address: f.address.clone(),
                    kind,
                    version,
                    reached_local: true,
                    insecure_badge: false,
                };
                if let Some(core) = self.core.clone() {
                    // Discovery only knows name and address: each server is asked who it is (an Engine says "Swiftly Engine"
                    // and its own version), and the card is shown with that answer; a server that does not answer keeps Jellyfin.
                    let tx = self.tx.clone();
                    core.rt().handle().clone().spawn(async move {
                        let mut servers = Vec::new();
                        for f in &list {
                            let found = match core.client(&f.address, ServerKind::Jellyfin) {
                                Ok(c) => c.detect().await.ok(),
                                Err(_) => None,
                            };
                            servers.push(match found {
                                Some(d) => {
                                    let (kind, _, version) = found_kind(d, ServerKind::Jellyfin);
                                    card(f, kind, version)
                                }
                                None => card(f, ServerKind::Jellyfin, None),
                            });
                        }
                        let _ = tx.send(I::Discovered { servers });
                    });
                } else {
                    let servers = list
                        .iter()
                        .map(|f| card(f, ServerKind::Jellyfin, None))
                        .collect();
                    self.send(I::Discovered { servers });
                }
            }
        }
        while let Ok(i) = self.rx.try_recv() {
            match i {
                I::CheckedOk { .. } if self.core.is_some() => self.users_pending = true,
                I::UsersLoaded { .. } | I::CheckedFailed { .. } => self.users_pending = false,
                _ => {}
            }
            self.send(i);
        }
        if self.state.code.is_some() && now_ms - self.last_tick >= 250.0 {
            self.last_tick = now_ms;
            self.send(I::CodeTick {
                now: now_ms / 1000.0,
            });
        }
        // "Found" moves on only once the user list is in: otherwise the core sees no users and skips "Wer schaut?".
        if self.state.step == S::Found && !self.users_pending {
            self.send(I::FoundShown);
        }
        if self.state.step == S::WelcomeIn {
            self.send(I::Shown);
        }
        self.state != before
    }

    fn effects(&mut self) {
        for e in self.model.take_effects() {
            self.run(e);
        }
    }

    fn run(&mut self, effect: E) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let tx = self.tx.clone();
        let rt = core.rt().handle().clone();
        match effect {
            E::CheckAddress {
                mark,
                url,
                kind,
                headers,
            } => {
                self.base = Some(url.clone());
                self.kind = kind;
                // The "Erweitert" headers go to this server's transport before the first request.
                let own: Vec<swiftly_jellyfin::OwnHeader> = headers
                    .iter()
                    .map(|h| swiftly_jellyfin::OwnHeader::new(&h.name, &h.value))
                    .collect();
                crate::live::put_headers(&core, &swiftly_jellyfin::OwnHeaders::cleaned(&own), &url);
                rt.spawn(async move {
                    let client = match core.client(&url, kind) {
                        Ok(c) => c,
                        Err(e) => {
                            let _ = tx.send(I::CheckedFailed {
                                mark,
                                error: flow_error(&e),
                            });
                            return;
                        }
                    };
                    match client.detect().await {
                        Ok(detected) => {
                            let (found, server_name, version) = found_kind(detected, kind);
                            let name = server_name.unwrap_or_else(|| url.clone());
                            let _ = tx.send(I::CheckedOk {
                                mark,
                                kind: found,
                                name,
                                version,
                            });
                            let users = client.public_users().await.unwrap_or_default();
                            let users = users
                                .into_iter()
                                .map(|u| WhoUserInfo {
                                    id: u.id,
                                    name: u.name,
                                    image: None,
                                    passwordless: false,
                                })
                                .collect();
                            let _ = tx.send(I::UsersLoaded { users });
                            let offered = client.quick_connect_enabled().await;
                            let _ = tx.send(I::QuickOffered { offered });
                        }
                        Err(e) => {
                            let _ = tx.send(I::CheckedFailed {
                                mark,
                                error: flow_error(&e),
                            });
                        }
                    }
                });
            }
            E::StoreInsecure { host } => core.store_insecure_host(&host),
            E::Authenticate {
                url,
                user,
                password,
                kind,
            } => {
                rt.spawn(async move {
                    let result = match core.client(&url, kind) {
                        Ok(c) => c.authenticate(&user, &password).await,
                        Err(e) => Err(e),
                    };
                    match result {
                        Ok(s) => {
                            let intent = signed(&s, kind);
                            core.store_session(s);
                            let _ = tx.send(intent);
                        }
                        Err(e) => {
                            let _ = tx.send(I::SignedInFailed {
                                error: flow_error(&e),
                            });
                        }
                    }
                });
            }
            E::StartQuickConnect => {
                let base = self.base.clone().unwrap_or_default();
                rt.spawn(async move {
                    let intent = match core.client(&base, ServerKind::Jellyfin) {
                        Ok(c) => match c.quick_connect_start().await {
                            Ok(code) => I::CodeStartedOk {
                                code: code.code,
                                confidential: code.confidential,
                            },
                            Err(e) => I::CodeStartedFailed {
                                error: flow_error(&e),
                            },
                        },
                        Err(e) => I::CodeStartedFailed {
                            error: flow_error(&e),
                        },
                    };
                    let _ = tx.send(intent);
                });
            }
            E::PollQuickConnect {
                ticket,
                code,
                confidential,
            } => {
                let base = self.base.clone().unwrap_or_default();
                let login = LoginCode { code, confidential };
                self.code = Some(login.clone());
                rt.spawn(async move {
                    let answer = match core.client(&base, ServerKind::Jellyfin) {
                        Ok(c) => match c.quick_connect_ask_again(&login).await {
                            QuickConnectState::Released => LoginFlowPoll::Approved,
                            QuickConnectState::Expired => LoginFlowPoll::Gone,
                            QuickConnectState::Failed => LoginFlowPoll::Net,
                            QuickConnectState::Opened => LoginFlowPoll::Pending,
                        },
                        Err(_) => LoginFlowPoll::Net,
                    };
                    let _ = tx.send(I::CodePolled { ticket, answer });
                });
            }
            E::SignInWithQuickConnect { code, confidential } => {
                let base = self.base.clone().unwrap_or_default();
                let login = LoginCode { code, confidential };
                rt.spawn(async move {
                    let result = match core.client(&base, ServerKind::Jellyfin) {
                        Ok(c) => c.sign_in_with_quick_connect(&login).await,
                        Err(e) => Err(e),
                    };
                    match result {
                        Ok(s) => {
                            let intent = signed(&s, ServerKind::Jellyfin);
                            core.store_session(s);
                            let _ = tx.send(intent);
                        }
                        Err(e) => {
                            let _ = tx.send(I::SignedInFailed {
                                error: flow_error(&e),
                            });
                        }
                    }
                });
            }
            E::StopQuickConnect => {
                self.code = None;
                self.quick_session = None;
            }
            E::Done { user_name, .. } => self.done = Some(user_name),
            // The Plex run (plex.tv PIN, profiles, servers) is not wired on the desktop yet.
            E::StartPlexPin
            | E::SearchPlexServers
            | E::CheckPlexPin
            | E::CheckPlexPinDigits { .. }
            | E::ConnectPlexServer { .. } => {}
        }
    }
}

fn signed(s: &swiftly_jellyfin::Session, kind: ServerKind) -> I {
    I::SignedInOk {
        access_token: s.access_token.clone(),
        user_id: s.user_id.clone(),
        user_name: s.user_name.clone(),
        server_url: s.server_url.clone(),
        kind,
        account_key: None,
    }
}

/// The field that has the keyboard on this step.
pub(crate) fn field_of(s: &LoginFlowState) -> Option<Field> {
    match s.step {
        S::Address => Some(Field::Address),
        S::Password if s.user_editable && s.user.trim().is_empty() => Some(Field::User),
        S::Password => Some(Field::Password),
        _ => None,
    }
}

fn card(cx: &Cx, icons: &Icons, f: &Fm, key: &str, title: &str, sub: &str, symbol: &str) -> Node {
    let rows = vec![
        left(t(
            cx,
            title,
            15.0,
            600,
            color::TEXT_PRIMARY,
            2,
            swiftly_text::Align::Start,
        )),
        left(t(
            cx,
            sub,
            12.0,
            400,
            color::TEXT_TERTIARY,
            2,
            swiftly_text::Align::Start,
        )),
    ];
    let inner = Node::hstack(
        Align::Center,
        Some(12.0),
        vec![
            icons
                .node(symbol, 17.0, false, paint(color::TEXT_SECONDARY))
                .frame(Some(24.0), None, Alignment::CENTER),
            Node::vstack(Align::Start, Some(2.0), rows),
        ],
    )
    .padding(ins(14.0, 14.0, 14.0, 14.0));
    let n = wide(inner, Alignment::LEADING).background(
        Node::rect(paint(color::SURFACE_CONTROL), 10.0),
        Alignment::CENTER,
    );
    forms::tappable(n, f, key, 10.0)
}

/// The code as one box per digit, in two groups of three (the design's Quick Connect code).
fn code_boxes(cx: &Cx, code: &str) -> Node {
    code_boxes_sized(cx, code, 34.0, 46.0, 60.0)
}

fn code_boxes_sized(cx: &Cx, code: &str, font: f32, w: f32, h: f32) -> Node {
    let digit = |c: char| {
        t(
            cx,
            &c.to_string(),
            font,
            600,
            color::TEXT_PRIMARY,
            1,
            swiftly_text::Align::Center,
        )
        .frame(Some(w), Some(h), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_CONTROL), 12.0),
            Alignment::CENTER,
        )
    };
    let chars: Vec<char> = code.chars().collect();
    let half = chars.len().div_ceil(2);
    let group = |part: &[char]| {
        Node::hstack(
            Align::Center,
            Some(8.0),
            part.iter().map(|c| digit(*c)).collect(),
        )
    };
    // The design: boxes 8 apart, the two halves 8 + 6 + 8 apart (`.code .gap`).
    Node::hstack(
        Align::Center,
        Some(22.0),
        vec![group(&chars[..half]), group(&chars[half..])],
    )
}

/// A server product's tile on the welcome page: its original wordmark centred on the control surface.
fn kind_tile(
    icons: &Icons,
    f: &Fm,
    index: usize,
    kind: ServerKind,
    height: f32,
    mark_height: f32,
) -> Node {
    let mark = match crate::app_icon::brand_rgba(kind) {
        Some((rgba, w, h)) => {
            let mw = mark_height * w as f32 / h as f32;
            icons.picture_box(
                &format!("brand.{}", kind_name(kind)),
                &rgba,
                w,
                h,
                mw,
                mark_height,
            )
        }
        None => Node::fixed(mark_height, mark_height),
    };
    let tile = wide(
        mark.frame(None, Some(height), Alignment::CENTER),
        Alignment::CENTER,
    )
    .background(
        Node::rect(paint(color::SURFACE_CONTROL), 12.0),
        Alignment::CENTER,
    );
    let tile = tile.a11y_label(swiftly_ui::a11y::Role::Button, kind_name(kind));
    forms::tappable(tile, f, &format!("kind:{index}"), 12.0)
}

fn kind_name(k: ServerKind) -> &'static str {
    match k {
        ServerKind::Jellyfin => "Jellyfin",
        ServerKind::Emby => "Emby",
        ServerKind::Plex => "Plex",
        ServerKind::Swiftly => "Swiftly",
    }
}

/// The person's round face of the password page: the design's gradient pair by name, the initial in 38 % of the size.
fn face(cx: &Cx, name: &str, size: f32) -> Node {
    const PAIRS: [(u32, u32); 8] = [
        (0x007A_7FFF, 0x004A_4EFF),
        (0x286E_A1FF, 0x0541_66FF),
        (0x675E_A1FF, 0x3C34_67FF),
        (0x8D50_82FF, 0x572A_50FF),
        (0x9C4D_51FF, 0x6228_2BFF),
        (0x925A_1BFF, 0x5B31_00FF),
        (0x6E6D_14FF, 0x4140_00FF),
        (0x2E7A_4CFF, 0x0A4A_27FF),
    ];
    let mut h: u64 = 0;
    for ch in name.chars() {
        h = (h * 31 + u64::from(u32::from(ch))) % 1_000_003;
    }
    let (a, b) = PAIRS[(h % 8) as usize];
    let (a, b) = (
        swiftly_render::Color::from_rgba8(a),
        swiftly_render::Color::from_rgba8(b),
    );
    let initial: String = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let disc = Node::rect(a, size / 2.0).paint(swiftly_ui::Paint::Linear {
        gradient: swiftly_render::LinearGradient {
            start: a,
            end: b,
            from: [0.0, 0.0],
            to: [1.0, 1.0],
        },
        radius: size / 2.0,
    });
    t(
        cx,
        &initial,
        (size * 0.38).round(),
        600,
        color::TEXT_PRIMARY,
        1,
        swiftly_text::Align::Center,
    )
    .frame(Some(size), Some(size), Alignment::CENTER)
    .background(disc, Alignment::CENTER)
}

/// The design's server chip (`pill`): a round plate with the server symbol and the server's name, on the control surface.
fn server_chip(cx: &Cx, icons: &Icons, name: &str) -> Node {
    let plate = icons
        .node("hard-drives", 14.0, false, paint(color::TEXT_SECONDARY))
        .frame(Some(24.0), Some(24.0), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_RAISED), 12.0),
            Alignment::CENTER,
        );
    Node::hstack(
        Align::Center,
        Some(8.0),
        vec![
            plate,
            t(
                cx,
                name,
                13.0,
                500,
                color::TEXT_PRIMARY,
                2,
                swiftly_text::Align::Start,
            ),
        ],
    )
    .padding(ins(3.0, 14.0, 3.0, 3.0))
    .background(
        Node::rect(paint(color::SURFACE_CONTROL), 15.0),
        Alignment::CENTER,
    )
}

/// The design's `kpill`: the product's wordmark on a round control plate.
fn kind_pill(icons: &Icons, kind: ServerKind) -> Node {
    let mark = match crate::app_icon::brand_rgba(kind) {
        Some((rgba, w, h)) => {
            let mh = 14.0;
            icons.picture_box(
                &format!("brand.{}", kind_name(kind)),
                &rgba,
                w,
                h,
                mh * w as f32 / h as f32,
                mh,
            )
        }
        None => Node::fixed(14.0, 14.0),
    };
    mark.padding(ins(0.0, 12.0, 0.0, 12.0))
        .frame(None, Some(30.0), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_CONTROL), 15.0),
            Alignment::CENTER,
        )
}

/// The design's `problemCard`: a plate with the info mark and the server's name, the explanation under it.
fn problem_card(cx: &Cx, icons: &Icons, name: &str, text: &str) -> Node {
    let plate = icons
        .node("info", 24.0, false, paint(color::TEXT_SECONDARY))
        .frame(Some(52.0), Some(52.0), Alignment::CENTER)
        .background(
            Node::rect(paint(color::SURFACE_RAISED), 14.0),
            Alignment::CENTER,
        );
    let top = Node::hstack(
        Align::Center,
        Some(14.0),
        vec![
            plate,
            left(t(
                cx,
                name,
                17.0,
                600,
                color::TEXT_PRIMARY,
                2,
                swiftly_text::Align::Start,
            )),
        ],
    );
    let inner = Node::vstack(
        Align::Start,
        Some(14.0),
        vec![
            left(top),
            left(t(
                cx,
                text,
                15.0,
                400,
                color::TEXT_SECONDARY,
                8,
                swiftly_text::Align::Start,
            )),
        ],
    )
    .padding(ins(16.0, 16.0, 16.0, 16.0));
    wide(inner, Alignment::LEADING).background(
        Node::rect(paint(color::SURFACE_GROUP), 16.0),
        Alignment::CENTER,
    )
}

/// The Quick Connect panel beside "Wer schaut?" and the password: the code in boxes, what to do with it, the wait.
fn side_panel(cx: &Cx, f: &Fm, s: &LoginFlowState) -> Option<Node> {
    let c = s.code.as_ref()?;
    let left_s = c.seconds_left.max(0) as u64;
    let mut rows = vec![
        left(t(cx, swiftly_l10n::tr("Dein Code"), 17.0, 600, color::TEXT_PRIMARY, 1, swiftly_text::Align::Start)),
        left(t(
            cx,
            swiftly_l10n::tr("Gib diesen Code in Jellyfin auf einem Ger\u{00E4}t ein, an dem du schon angemeldet bist."),
            13.0,
            400,
            color::TEXT_SECONDARY,
            4,
            swiftly_text::Align::Start,
        ))
        .padding(ins(6.0, 0.0, 0.0, 0.0)),
    ];
    match &c.code {
        Some(code) => {
            rows.push(
                left(crate::login_screen::code_ring(
                    f,
                    code_boxes_sized(cx, code, 28.0, 40.0, 52.0),
                    left_s,
                ))
                .padding(ins(16.0, 0.0, 0.0, 0.0)),
            );
            rows.push(
                left(crate::home::tabular_text(
                    cx,
                    &c.wait_line,
                    swiftly_design::TextStyle {
                        size: 13.0,
                        weight: 400,
                        tracking: 0.0,
                        uppercase: false,
                    },
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ))
                .padding(ins(14.0, 0.0, 0.0, 0.0)),
            );
        }
        None => rows.push(
            left(t(
                cx,
                swiftly_l10n::tr("Code wird geholt"),
                13.0,
                400,
                color::TEXT_TERTIARY,
                1,
                swiftly_text::Align::Start,
            ))
            .padding(ins(16.0, 0.0, 0.0, 0.0)),
        ),
    }
    let inner = Node::vstack(Align::Start, Some(0.0), rows)
        .padding(ins(22.0, 22.0, 22.0, 22.0))
        .frame(Some(330.0), None, Alignment::TOP_LEADING);
    Some(inner.background(
        Node::rect(paint(color::SURFACE_GROUP), 16.0),
        Alignment::CENTER,
    ))
}

/// One person of "Wer schaut?" (`avBtn`): an 80 round face with the name under it; `None` is the "Andere Person" plate.
fn who_cell(cx: &Cx, icons: &Icons, f: &Fm, key: &str, name: &str, plus: bool, width: f32) -> Node {
    let face_node = if plus {
        icons
            .node("plus", 26.0, false, paint(color::TEXT_SECONDARY))
            .frame(Some(80.0), Some(80.0), Alignment::CENTER)
            .background(
                Node::rect(paint(color::SURFACE_CONTROL), 40.0),
                Alignment::CENTER,
            )
    } else {
        face(cx, name, 80.0)
    };
    let n = Node::vstack(
        Align::Center,
        Some(8.0),
        vec![
            face_node,
            t(
                cx,
                name,
                13.0,
                500,
                color::TEXT_SECONDARY,
                2,
                swiftly_text::Align::Center,
            ),
        ],
    )
    .padding(ins(10.0, 4.0, 10.0, 4.0))
    .frame(Some(width), None, Alignment::TOP);
    forms::tappable(n, f, key, 14.0).hover_surface(paint(color::SURFACE_PRESSED), 14.0)
}

/// The desktop picture of the core's step.
#[allow(clippy::too_many_arguments)] // one value per field of the screen, grouping them would only move the list
pub(crate) fn view(
    v: &FlowView,
    p_edit: Option<&swiftly_text::Display>,
    user: &str,
    password: &str,
    address: &str,
    field: Field,
    advanced: Node,
    env: &Env,
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
) -> Node {
    let s = &v.state;
    let mut b: Vec<Node> = Vec::new();
    let pad = |n: Node, top: f32| n.padding(ins(top, 0.0, 0.0, 0.0));
    if let (Some(l), false) = (&s.line, matches!(s.step, S::Certificate | S::Code)) {
        b.push(pad(
            left(t(
                cx,
                l,
                15.0,
                400,
                color::TEXT_SECONDARY,
                6,
                swiftly_text::Align::Start,
            )),
            4.0,
        ));
    }
    let text_row =
        |cx: &Cx, key: &str, sym: &str, ph: &str, val: &str, secret: bool, field_on: bool| {
            input_row(cx, icons, f, key, sym, ph, val, secret, field_on, p_edit)
        };
    match s.step {
        S::Welcome => {
            b.push(pad(
                kind_tile(icons, f, 0, ServerKind::Jellyfin, 120.0, 46.0),
                14.0,
            ));
            b.push(pad(
                Node::hstack(
                    Align::Center,
                    Some(12.0),
                    vec![
                        kind_tile(icons, f, 1, ServerKind::Plex, 112.0, 35.0),
                        kind_tile(icons, f, 2, ServerKind::Emby, 112.0, 38.0),
                    ],
                ),
                12.0,
            ));
            for (i, c) in s.found.iter().enumerate() {
                b.push(pad(
                    card(
                        cx,
                        icons,
                        f,
                        &format!("found:{i}"),
                        &c.name,
                        &c.address,
                        "wifi-high",
                    ),
                    10.0,
                ));
            }
            for (i, n) in s.needs_sign_in.iter().enumerate() {
                b.push(pad(
                    card(
                        cx,
                        icons,
                        f,
                        &format!("again:{i}"),
                        &n.user,
                        &n.address,
                        "user",
                    ),
                    10.0,
                ));
            }
        }
        S::Address => {
            b.push(pad(
                text_row(
                    cx,
                    "field:addr",
                    "globe",
                    "192.168.1.5:8096",
                    address,
                    false,
                    field == Field::Address,
                ),
                20.0,
            ));
            b.push(pad(advanced, 8.0));
            b.push(pad(
                primary(
                    cx,
                    icons,
                    f,
                    "connect",
                    swiftly_l10n::tr("Verbinden"),
                    s.can_connect,
                ),
                24.0,
            ));
        }
        S::Checking => {
            b.push(pad(
                primary(
                    cx,
                    icons,
                    f,
                    "none",
                    swiftly_l10n::tr("Moment\u{2026}"),
                    false,
                ),
                24.0,
            ));
            b.push(pad(
                outline(cx, icons, f, "cancel", swiftly_l10n::tr("Abbrechen"), "x"),
                10.0,
            ));
        }
        S::Found => {
            if let Some(c) = &s.server_card {
                b.push(pad(
                    card(cx, icons, f, "none", &c.name, &c.address, "check"),
                    18.0,
                ));
            }
        }
        S::WrongKind => {
            b.push(pad(
                primary(cx, icons, f, "switch", swiftly_l10n::tr("Weiter"), true),
                24.0,
            ));
            b.push(pad(
                outline(
                    cx,
                    icons,
                    f,
                    "other",
                    swiftly_l10n::tr("Andere Adresse"),
                    "pencil-simple",
                ),
                10.0,
            ));
        }
        S::Insecure => {
            b.push(pad(
                primary(
                    cx,
                    icons,
                    f,
                    "insecure:decline",
                    swiftly_l10n::tr("Abbrechen"),
                    true,
                ),
                24.0,
            ));
            b.push(pad(
                outline(
                    cx,
                    icons,
                    f,
                    "insecure:allow",
                    swiftly_l10n::tr("Verbinden"),
                    "lock-open",
                ),
                10.0,
            ));
        }
        S::Certificate => {
            // The design: the product chip, the title, a card with the server's name and the explanation, the buttons.
            b.push(left(kind_pill(
                icons,
                s.kind.unwrap_or(ServerKind::Jellyfin),
            )));
            b.push(pad(
                left(t(
                    cx,
                    &s.title,
                    30.0,
                    700,
                    color::TEXT_PRIMARY,
                    2,
                    swiftly_text::Align::Start,
                )),
                20.0,
            ));
            let host = s
                .certificate_host
                .clone()
                .unwrap_or_else(|| s.address.clone());
            let text = s
                .error
                .clone()
                .or_else(|| s.line.clone())
                .unwrap_or_default();
            b.push(pad(problem_card(cx, icons, &host, &text), 28.0));
            b.push(pad(
                primary(
                    cx,
                    icons,
                    f,
                    "retry",
                    swiftly_l10n::tr("Noch mal versuchen"),
                    true,
                ),
                24.0,
            ));
            b.push(pad(
                wide(
                    forms::tappable(
                        t(
                            cx,
                            swiftly_l10n::tr("Adresse ändern"),
                            15.0,
                            500,
                            color::ACCENT_SELECTION,
                            1,
                            swiftly_text::Align::Center,
                        )
                        .padding(ins(0.0, 10.0, 0.0, 10.0))
                        .frame(None, Some(32.0), Alignment::CENTER),
                        f,
                        "other",
                        10.0,
                    ),
                    Alignment::CENTER,
                ),
                8.0,
            ));
        }
        S::Unreachable => {
            if let Some(e) = &s.error {
                b.push(pad(warn(cx, e), 10.0));
            }
            b.push(pad(
                primary(
                    cx,
                    icons,
                    f,
                    "retry",
                    swiftly_l10n::tr("Noch mal versuchen"),
                    true,
                ),
                24.0,
            ));
            // The design's text button "Adresse ändern" (accent, no plate).
            b.push(pad(
                wide(
                    forms::tappable(
                        t(
                            cx,
                            swiftly_l10n::tr("Adresse ändern"),
                            15.0,
                            500,
                            color::ACCENT_SELECTION,
                            1,
                            swiftly_text::Align::Center,
                        )
                        .padding(ins(0.0, 10.0, 0.0, 10.0))
                        .frame(None, Some(32.0), Alignment::CENTER),
                        f,
                        "other",
                        10.0,
                    ),
                    Alignment::CENTER,
                ),
                8.0,
            ));
        }
        S::Who => {
            // The design: the server chip, the title, the people as a grid of four with "Andere Person" last, then Quick Connect.
            let chip_name = s
                .server_card
                .as_ref()
                .map_or(s.address.as_str(), |c| c.name.as_str());
            b.push(left(server_chip(cx, icons, chip_name)));
            b.push(pad(
                left(t(
                    cx,
                    &s.title,
                    30.0,
                    700,
                    color::TEXT_PRIMARY,
                    2,
                    swiftly_text::Align::Start,
                )),
                20.0,
            ));
            let cell = ((f.col - 24.0) / 4.0).floor();
            let mut cells: Vec<Node> = s
                .public_users
                .iter()
                .enumerate()
                .map(|(i, u)| who_cell(cx, icons, f, &format!("user:{i}"), &u.name, false, cell))
                .collect();
            cells.push(who_cell(
                cx,
                icons,
                f,
                "otheruser",
                swiftly_l10n::tr("Andere Person"),
                true,
                cell,
            ));
            let mut rows = Vec::new();
            while !cells.is_empty() {
                let rest = cells.split_off(cells.len().min(4));
                rows.push(left(Node::hstack(
                    Align::Start,
                    Some(8.0),
                    std::mem::replace(&mut cells, rest),
                )));
            }
            b.push(pad(Node::vstack(Align::Start, Some(8.0), rows), 28.0));
            if !matches!(s.kind, Some(ServerKind::Emby | ServerKind::Plex)) && s.code.is_none() {
                b.push(pad(
                    outline(
                        cx,
                        icons,
                        f,
                        "quick",
                        swiftly_l10n::tr("Mit Quick Connect anmelden"),
                        "quick-connect",
                    ),
                    24.0,
                ));
            }
        }
        S::Password => {
            if !s.user_editable && !s.user.is_empty() {
                // The chosen person: a large face and the name centred above the field (the title row stays empty).
                let chip_name = s
                    .server_card
                    .as_ref()
                    .map_or(s.address.as_str(), |c| c.name.as_str());
                b.push(wide(server_chip(cx, icons, chip_name), Alignment::CENTER));
                b.push(pad(wide(face(cx, &s.user, 96.0), Alignment::CENTER), 24.0));
                b.push(pad(
                    wide(
                        t(
                            cx,
                            &s.user,
                            30.0,
                            700,
                            color::TEXT_PRIMARY,
                            2,
                            swiftly_text::Align::Center,
                        ),
                        Alignment::CENTER,
                    ),
                    16.0,
                ));
            }
            if s.user_editable {
                b.push(pad(
                    text_row(
                        cx,
                        "field:user",
                        "user",
                        swiftly_l10n::tr("Benutzername"),
                        user,
                        false,
                        field == Field::User,
                    ),
                    18.0,
                ));
            }
            let shown: String = if v.reveal {
                password.to_owned()
            } else {
                "\u{2022}".repeat(s.password_length as usize)
            };
            // The eye sits inside the field at its trailing edge (the lock stays the leading symbol), as in the design.
            let eye = forms::tappable(
                icons
                    .node(
                        if v.reveal { "eye-slash" } else { "eye" },
                        17.0,
                        false,
                        paint(color::TEXT_TERTIARY),
                    )
                    .frame(Some(28.0), Some(28.0), Alignment::CENTER)
                    .a11y_label(
                        swiftly_ui::a11y::Role::Button,
                        if v.reveal {
                            swiftly_l10n::tr("Passwort verbergen")
                        } else {
                            swiftly_l10n::tr("Passwort zeigen")
                        },
                    ),
                f,
                "eye",
                8.0,
            );
            b.push(pad(
                input_row_with(
                    cx,
                    icons,
                    f,
                    "field:pass",
                    "lock",
                    swiftly_l10n::tr("Passwort"),
                    &shown,
                    !v.reveal,
                    field == Field::Password,
                    p_edit,
                    Some(eye),
                ),
                10.0,
            ));
            if let Some(e) = &s.error {
                b.push(pad(
                    left(t(
                        cx,
                        e,
                        13.0,
                        400,
                        color::STATE_ERROR,
                        3,
                        swiftly_text::Align::Start,
                    )),
                    8.0,
                ));
            }
            b.push(pad(
                primary(
                    cx,
                    icons,
                    f,
                    "signin",
                    swiftly_l10n::tr("Anmelden"),
                    s.can_sign_in,
                ),
                20.0,
            ));
            if s.user_editable && s.code.is_some() {
                // The side panel carries Quick Connect.
            } else if s.user_editable {
                // Typing a name has no list to go back to: Quick Connect is the quiet centred line under "Anmelden" (the design's "whoNone").
                b.push(pad(
                    wide(
                        forms::tappable(
                            t(
                                cx,
                                swiftly_l10n::tr("Mit Quick Connect anmelden"),
                                15.0,
                                500,
                                color::ACCENT_SELECTION,
                                1,
                                swiftly_text::Align::Center,
                            )
                            .padding(ins(0.0, 10.0, 0.0, 10.0))
                            .frame(None, Some(32.0), Alignment::CENTER),
                            f,
                            "quick",
                            10.0,
                        ),
                        Alignment::CENTER,
                    ),
                    8.0,
                ));
            } else {
                b.push(pad(
                    wide(
                        forms::tappable(
                            t(
                                cx,
                                swiftly_l10n::tr("Andere Person"),
                                15.0,
                                500,
                                color::ACCENT_SELECTION,
                                1,
                                swiftly_text::Align::Center,
                            )
                            .padding(ins(0.0, 10.0, 0.0, 10.0))
                            .frame(None, Some(32.0), Alignment::CENTER),
                            f,
                            "back",
                            10.0,
                        ),
                        Alignment::CENTER,
                    ),
                    8.0,
                ));
            }
        }
        S::Code => {
            if let Some(c) = &s.code {
                let code = c.code.clone().unwrap_or_default();
                let left_s = c.seconds_left.max(0) as u64;
                // The design's page is centred (chip, title, sentence, code, wait line); the page layout centres the block.
                let chip_name = s
                    .server_card
                    .as_ref()
                    .map_or(s.address.as_str(), |c| c.name.as_str());
                b.push(wide(server_chip(cx, icons, chip_name), Alignment::CENTER));
                b.push(pad(
                    wide(
                        t(
                            cx,
                            &s.title,
                            30.0,
                            700,
                            color::TEXT_PRIMARY,
                            2,
                            swiftly_text::Align::Center,
                        ),
                        Alignment::CENTER,
                    ),
                    20.0,
                ));
                if let Some(l) = &s.line {
                    b.push(pad(
                        wide(
                            t(
                                cx,
                                l,
                                15.0,
                                400,
                                color::TEXT_SECONDARY,
                                6,
                                swiftly_text::Align::Center,
                            ),
                            Alignment::CENTER,
                        ),
                        8.0,
                    ));
                }
                b.push(pad(
                    wide(
                        crate::login_screen::code_ring(f, code_boxes(cx, &code), left_s),
                        Alignment::CENTER,
                    ),
                    28.0,
                ));
                b.push(pad(
                    wide(
                        Node::hstack(
                            Align::Center,
                            Some(9.0),
                            vec![
                                Node::rect(paint(color::ACCENT_SELECTION), 4.0).frame(
                                    Some(8.0),
                                    Some(8.0),
                                    Alignment::CENTER,
                                ),
                                crate::home::tabular_text(
                                    cx,
                                    &c.wait_line,
                                    swiftly_design::TextStyle {
                                        size: 12.0,
                                        weight: 400,
                                        tracking: 0.0,
                                        uppercase: false,
                                    },
                                    color::TEXT_SECONDARY,
                                    Some(1),
                                    swiftly_text::Align::Start,
                                ),
                            ],
                        ),
                        Alignment::CENTER,
                    ),
                    16.0,
                ));
                b.push(pad(
                    outline(
                        cx,
                        icons,
                        f,
                        "copy",
                        swiftly_l10n::tr("Code kopieren"),
                        "copy",
                    ),
                    24.0,
                ));
                if c.gave_up {
                    b.push(pad(
                        primary(
                            cx,
                            icons,
                            f,
                            "newcode",
                            swiftly_l10n::tr("Neuer Code"),
                            true,
                        ),
                        20.0,
                    ));
                }
            }
            if let Some(e) = &s.error {
                b.push(pad(warn(cx, e), 10.0));
            }
        }
        S::PlexLink => {
            if let Some(l) = &s.plex_link {
                if let Some(code) = &l.code {
                    b.push(pad(
                        left(t(
                            cx,
                            code,
                            44.0,
                            700,
                            color::TEXT_PRIMARY,
                            1,
                            swiftly_text::Align::Start,
                        )),
                        22.0,
                    ));
                }
                b.push(pad(
                    left(t(
                        cx,
                        &l.url,
                        13.0,
                        400,
                        color::TEXT_TERTIARY,
                        2,
                        swiftly_text::Align::Start,
                    )),
                    8.0,
                ));
            }
        }
        S::PlexProfiles => {
            for (i, pr) in s.profiles.iter().enumerate() {
                b.push(pad(
                    card(cx, icons, f, &format!("profile:{i}"), &pr.name, "", "user"),
                    10.0,
                ));
            }
        }
        S::PlexServers => {
            for (i, sv) in s.servers.iter().enumerate() {
                b.push(pad(
                    card(
                        cx,
                        icons,
                        f,
                        &format!("server:{i}"),
                        &sv.name,
                        sv.shared_by.as_deref().unwrap_or(""),
                        "hard-drives",
                    ),
                    10.0,
                ));
            }
        }
        S::PlexFailed | S::SaveFailed | S::SignInAgain => {
            if let Some(e) = &s.error {
                b.push(pad(warn(cx, e), 10.0));
            }
            b.push(pad(
                primary(
                    cx,
                    icons,
                    f,
                    "retry",
                    swiftly_l10n::tr("Erneut versuchen"),
                    true,
                ),
                24.0,
            ));
        }
        S::PlexOpening | S::PlexLoading | S::PlexPin | S::WelcomeIn | S::Done => {}
    }
    if let (Some(n), false) = (&s.note, matches!(s.step, S::Code | S::Certificate)) {
        b.push(pad(
            left(t(
                cx,
                n,
                12.0,
                400,
                color::TEXT_TERTIARY,
                4,
                swiftly_text::Align::Start,
            )),
            14.0,
        ));
    }
    let person_page = s.step == S::Password && !s.user_editable && !s.user.is_empty();
    let own_title = person_page
        || matches!(s.step, S::Who | S::Certificate)
        || (s.step == S::Code && s.code.is_some());
    // The glow of the design: bright while the first pages ask or wait, soft elsewhere.
    let glow = if matches!(s.step, S::Welcome | S::Checking | S::Code | S::WelcomeIn) {
        320
    } else {
        200
    };
    let side = if matches!(s.step, S::Who | S::Password) {
        side_panel(cx, f, s)
    } else {
        None
    };
    forms::flow_page_mid(
        cx,
        icons,
        env,
        f,
        if own_title { "" } else { &s.title },
        b,
        s.entry == LoginFlowEntry::FirstRun,
        glow,
        side,
        s.step == S::Code && s.code.is_some(),
    )
}

/// The intent of a tapped button key (`None`: not a flow key).
pub(crate) fn tapped(s: &LoginFlowState, key: &str) -> Option<Vec<I>> {
    let idx = |p: &str| key.strip_prefix(p).and_then(|n| n.parse::<usize>().ok());
    Some(match key {
        "connect" => vec![I::Connect],
        "cancel" => vec![I::Cancel],
        "switch" => vec![I::SwitchKind],
        "other" => vec![I::OtherAddress],
        "retry" => vec![I::Retry],
        "insecure:allow" => vec![I::Answer { allow: true }],
        "insecure:decline" => vec![I::Answer { allow: false }],
        "otheruser" => vec![I::OtherUser],
        "signin" => vec![I::SignIn],
        "quick" => vec![I::UseQuickConnect],
        "newcode" => vec![I::UseQuickConnect],
        "back" => vec![I::Back],
        _ => {
            if let Some(i) = idx("kind:") {
                let k = [ServerKind::Jellyfin, ServerKind::Plex, ServerKind::Emby]
                    .get(i)
                    .copied()?;
                vec![I::PickKind { kind: k }]
            } else if let Some(i) = idx("found:") {
                vec![I::PickFound {
                    card: s.found.get(i)?.clone(),
                }]
            } else if let Some(i) = idx("again:") {
                let n = s.needs_sign_in.get(i)?;
                vec![I::PickNeedsSignIn {
                    user: n.user.clone(),
                    address: n.address.clone(),
                    kind: n.kind,
                }]
            } else if let Some(i) = idx("user:") {
                vec![I::PickUser {
                    id: s.public_users.get(i)?.id.clone(),
                }]
            } else if let Some(i) = idx("profile:") {
                vec![I::PlexPickProfile {
                    id: s.profiles.get(i)?.id.clone(),
                }]
            } else {
                vec![I::PlexTapServer {
                    index: idx("server:")? as u32,
                }]
            }
        }
    })
}

#[cfg(test)]
mod race_tests {
    use super::*;

    /// an Engine showed "Jellyfin" and a stranger's version: its own name and version win, whatever kind was picked.
    #[test]
    fn an_engine_is_found_as_swiftly_with_its_own_name_and_version() {
        let engine: swiftly_jellyfin::EngineSystem = serde_json::from_str(
            r#"{"product":"swiftly-engine","name":"Swiftly Engine","version":"0.1.0-rc.1.111"}"#,
        )
        .unwrap();
        for picked in [ServerKind::Swiftly, ServerKind::Jellyfin, ServerKind::Emby] {
            let (kind, name, version) =
                found_kind(swiftly_jellyfin::Detected::Engine(engine.clone()), picked);
            assert_eq!(kind, ServerKind::Swiftly);
            assert_eq!(name.as_deref(), Some("Swiftly Engine"));
            assert_eq!(version.as_deref(), Some("0.1.0-rc.1.111"));
        }
    }

    /// The server answered, the user list is still on its way: the Found card must wait for it, so "Wer schaut?"
    /// shows (the core moves on at once and would otherwise see an empty list and open the password page).
    #[test]
    fn found_waits_for_the_user_list_before_who() {
        let mut run = FlowRun::new(LoginFlowEntry::FirstRun, None);
        run.send(I::PickKind {
            kind: ServerKind::Jellyfin,
        });
        run.send(I::EditAddress {
            text: "127.0.0.1:18096".into(),
        });
        run.send(I::Connect);
        let mark = 1;
        // Stand-in for the live path: the shell had a core when the check answered.
        run.users_pending = true;
        run.tx
            .send(I::CheckedOk {
                mark,
                kind: ServerKind::Jellyfin,
                name: "Kino".into(),
                version: None,
            })
            .unwrap();
        run.pump(0.0);
        assert_eq!(
            run.state.step,
            S::Found,
            "still the card while the users load"
        );
        run.tx
            .send(I::UsersLoaded {
                users: vec![
                    WhoUserInfo {
                        id: "u1".into(),
                        name: "demo".into(),
                        image: None,
                        passwordless: false,
                    },
                    WhoUserInfo {
                        id: "u2".into(),
                        name: "anna".into(),
                        image: None,
                        passwordless: false,
                    },
                ],
            })
            .unwrap();
        run.pump(1.0);
        assert_eq!(run.state.step, S::Who, "the list is in: Wer schaut?");
    }
}
