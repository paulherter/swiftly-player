//! The host of the sign-in over the core's flow (`LoginFlowModel`, the one the Apple and Android shells use), as
//! `Sources/Shared/LoginFlowRun.swift` does it: the core owns every step, text and transition; this module only runs the
//! effects the core asks for (network, secret store, plex.tv) and answers with the matching intent. It draws nothing.

use crate::live::Core;
use crate::signin_flows::{self, SharedPlex};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use swiftly_accounts::CameFrom;
use swiftly_jellyfin::discovery::FoundServer;
use swiftly_jellyfin::{LoginCode, OwnHeader, OwnHeaders, QuickConnectState, ServerKind};
use swiftly_net::ErrorKind;
use swiftly_plex::PlexError;
use swiftly_uniffi::{
    LoginFlowEffect as E, LoginFlowEntry, LoginFlowError, LoginFlowIntent as I, LoginFlowModel,
    LoginFlowPoll, LoginFlowState, LoginFlowStep as S, LoginPinAnswer, LoginPlexAnswer,
    LoginPlexProfile, LoginPlexServer, ServerCardInfo, WhoUserInfo,
};

/// How long the found server card stands before the page moves on by itself (`LoginFoundPage`).
const FOUND_SHOWN_MS: f64 = 700.0;
/// How long "Hallo" stands before the app opens (`LoginHelloPage`).
const HELLO_SHOWN_MS: f64 = 1200.0;
/// How long a refused PIN shakes before the cells are empty again (`LoginPlexPinPage`).
const PIN_SETTLED_MS: f64 = 450.0;
/// After this the shake's spring rests.
const SHAKE_SECONDS: f64 = 0.8;
/// The life of a plex.tv code when plex.tv does not say one.
const PLEX_CODE_SECONDS: i64 = 900;

/// The host of one run of the flow.
pub struct FlowRun {
    model: Arc<LoginFlowModel>,
    /// The state the page draws.
    pub state: LoginFlowState,
    core: Option<Arc<Core>>,
    tx: Sender<I>,
    rx: Receiver<I>,
    base: Option<String>,
    /// The address the last check asked and the headers typed for it.
    asked: Option<CameFrom>,
    /// The same, once the own server answered from another address.
    came: Option<CameFrom>,
    /// The user name once the core reached `Done` and the account could be read back.
    pub done: Option<String>,
    /// The own picture of the account that just signed in (`AccountsHost.activeAccountImage`), for "Hallo".
    pub(crate) hello_image: Option<String>,
    last_tick: f64,
    /// The address check answered and the public user list ("Wer schaut?") is still on its way.
    users_pending: bool,
    pub(crate) found_rx: Option<Receiver<Vec<FoundServer>>>,
    /// Since when the step in front stands (its pages move on by the clock).
    since: (S, f64),
    /// The refused PIN whose shake is running: the core's counter and when it began.
    pin_shake: (u32, f64),
    /// The last shake a refusal started: the core's two counters (field, PIN) and when it began.
    shake: ((u32, u32), f64),
    plex: PlexRun,
    /// What the fields held when the core last heard of them: address, user, password.
    pub(crate) typed: [String; 3],
    /// The header rows the core was last told about.
    pub(crate) typed_headers: Vec<(String, String)>,
    /// The core left the typed headers behind with the old address: the page empties its rows.
    pub(crate) headers_left: bool,
    /// The eye of the password field.
    pub(crate) reveal: bool,
}

/// What the plex.tv part refers to between its effects.
struct PlexRun {
    state: SharedPlex,
    /// The answers of this round (one code and what follows from it). A new round gets a new pair, so a late answer of
    /// an earlier code never reaches the page.
    tx: Sender<I>,
    rx: Receiver<I>,
    /// What runs for this round; ended with it.
    tasks: Vec<tokio::task::JoinHandle<()>>,
    profile: Option<String>,
    /// The countdown of the code: until when it lives (page clock) and the seconds last told.
    until: Option<f64>,
    told: i64,
}

impl Default for PlexRun {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            state: SharedPlex::default(),
            tx,
            rx,
            tasks: Vec::new(),
            profile: None,
            until: None,
            told: 0,
        }
    }
}

impl PlexRun {
    /// Ends the round: the user left the Plex pages or asked for a new code.
    fn stop(&mut self) {
        *self = Self::default();
    }

    /// The page moved on (back, another profile, a new search): what is still on its way ends and is not heard any more.
    fn drop_answers(&mut self) {
        for t in self.tasks.drain(..) {
            t.abort();
        }
        (self.tx, self.rx) = channel();
    }
}

impl Drop for PlexRun {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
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

/// An Engine whose address was given under "Jellyfin" stays a Jellyfin server, as in the Mac app: it speaks that API, so
/// there is nothing to ask. Its own name and version are shown all the same.
fn kept_kind(found: ServerKind, picked: ServerKind) -> ServerKind {
    if found == ServerKind::Swiftly && picked == ServerKind::Jellyfin {
        picked
    } else {
        found
    }
}

fn plex_error(e: &PlexError) -> LoginPlexAnswer {
    match e {
        PlexError::PinExpired => LoginPlexAnswer::Expired,
        PlexError::Request(ErrorKind::Network { .. }) => LoginPlexAnswer::Unreachable,
        PlexError::Request(k) => LoginPlexAnswer::Error {
            error: flow_error(k),
        },
        other => LoginPlexAnswer::Failed {
            text: signin_flows::plex_text(other),
        },
    }
}

fn is_plex(step: S) -> bool {
    matches!(
        step,
        S::PlexOpening
            | S::PlexLink
            | S::PlexLoading
            | S::PlexProfiles
            | S::PlexPin
            | S::PlexServers
            | S::PlexFailed
    )
}

impl FlowRun {
    /// Opens the flow. `core` is the real app (`None`: scripted states only, no effect runs).
    pub fn new(entry: LoginFlowEntry, core: Option<Arc<Core>>) -> Self {
        let model = LoginFlowModel::new(entry, swiftly_l10n::current_locale().tag());
        let (tx, rx) = channel();
        let state = model.state();
        let mut run = Self {
            since: (state.step, 0.0),
            state,
            model,
            tx,
            rx,
            base: None,
            asked: None,
            came: None,
            done: None,
            hello_image: None,
            last_tick: 0.0,
            users_pending: false,
            found_rx: None,
            pin_shake: (0, 0.0),
            shake: ((0, 0), f64::NEG_INFINITY),
            typed: Default::default(),
            typed_headers: Vec::new(),
            headers_left: false,
            reveal: false,
            plex: PlexRun::default(),
            core,
        };
        run.effects();
        run
    }

    /// One intent from the user (or an answer); runs the effects it asks for.
    pub fn send(&mut self, intent: I) {
        match &intent {
            I::PlexPickProfile { id } => {
                self.plex.drop_answers();
                self.plex.profile = Some(id.clone());
            }
            I::Back if is_plex(self.state.step) => self.plex.drop_answers(),
            I::PlexOtherAccount => {
                self.plex.stop();
            }
            _ => {}
        }
        let before = self.state.step;
        let moved = match &intent {
            I::CheckedMoved { to, .. } => {
                swiftly_net::ServerMove::between(&self.state.address, to).map(|m| m.own)
            }
            _ => None,
        };
        let mut left = matches!(&intent, I::AnswerMove { take: true })
            && self.state.moved.as_ref().is_some_and(|m| !m.own_headers);
        self.state = self.model.send(intent);
        if let Some(own) = moved
            && before == S::Checking
            && self.state.step == S::Found
            && let Some(card) = &self.state.server_card
        {
            // The code of the other device is asked for where the server answers now.
            self.base = Some(card.address.clone());
            self.came = self.asked.clone().filter(|_| own);
            left = !own;
        }
        if left && !self.typed_headers.is_empty() {
            self.typed_headers.clear();
            self.headers_left = true;
        }
        self.effects();
        if self.state.step == S::WelcomeIn && before != S::WelcomeIn {
            self.hello_image = self
                .core
                .as_ref()
                .and_then(|c| c.avatar_address(&c.active_entry()?.key));
        }
        if !is_plex(self.state.step) {
            self.plex.stop();
        }
    }

    /// The app core the effects run on.
    pub fn core(&self) -> Option<Arc<Core>> {
        self.core.clone()
    }

    /// Shows or hides the Quick Connect panel of the core beside Who and Password (off: the design draws none).
    pub fn set_side_code(&mut self, on: bool) {
        self.state = self.model.set_side_code(on);
        self.effects();
    }

    /// How far the refused field or the PIN cells stand aside at `now_ms` (`SwiftlyShakeEffect`: two swings of 8 points on
    /// the spring `motion.shake`, response 0.4 without overshoot).
    pub(crate) fn shift(&self, now_ms: f64) -> f32 {
        let t = (now_ms - self.shake.1) / 1000.0;
        if !(0.0..SHAKE_SECONDS).contains(&t) {
            return 0.0;
        }
        let w = std::f64::consts::TAU / 0.4 * t;
        let amount = 1.0 - (1.0 + w) * (-w).exp();
        (8.0 * (amount * std::f64::consts::PI * 4.0).sin()) as f32
    }

    /// Something is still on its way or the page moves on by the clock: the window keeps asking for frames.
    pub fn pending(&self) -> bool {
        self.done.is_none()
            && (self.core.is_some()
                || self.state.code.is_some()
                || matches!(self.state.step, S::Found | S::WelcomeIn)
                || self
                    .state
                    .pin
                    .as_ref()
                    .is_some_and(|p| p.wrong && p.filled > 0))
    }

    /// The servers the network search found, asked who they are; the ones the app already has are left out.
    fn found(&self, list: Vec<FoundServer>) {
        let card = |f: &FoundServer, kind: ServerKind, version: Option<String>| ServerCardInfo {
            id: f.id.clone(),
            name: f.name.clone(),
            https: f.address.starts_with("https://"),
            address: f.address.clone(),
            kind,
            version,
            reached_local: true,
            insecure_badge: false,
            row_key: String::new(),
        };
        let tx = self.tx.clone();
        let Some(core) = self.core.clone() else {
            let servers = list
                .iter()
                .map(|f| card(f, ServerKind::Jellyfin, None))
                .collect();
            let _ = tx.send(I::Discovered { servers });
            return;
        };
        let known: Vec<String> = core
            .accounts_list()
            .iter()
            .filter(|e| e.kind != ServerKind::Plex)
            .map(|e| swiftly_accounts::identity_of_address(&e.server))
            .collect();
        // Discovery only knows name and address: each server is asked who it is (an Engine says "Swiftly Engine" and its own
        // version), and the card is shown with that answer; a server that does not answer keeps Jellyfin.
        core.rt().handle().clone().spawn(async move {
            let mut servers = Vec::new();
            for f in &list {
                if known.contains(&swiftly_accounts::identity_of_address(&f.address)) {
                    continue;
                }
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
    }

    /// The clock and the answers that arrived; `true` when the state changed.
    pub fn pump(&mut self, now_ms: f64) -> bool {
        let before = self.state.clone();
        let lists: Vec<_> = self
            .found_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for list in lists {
            self.found(list);
        }
        while let Ok(i) = self.rx.try_recv().or_else(|_| self.plex.rx.try_recv()) {
            match &i {
                I::CheckedOk { .. } if self.core.is_some() => self.users_pending = true,
                I::UsersLoaded { .. } | I::CheckedFailed { .. } => self.users_pending = false,
                I::PlexAnswered {
                    answer:
                        LoginPlexAnswer::Waiting {
                            url: Some(_),
                            seconds_left,
                            ..
                        },
                } => {
                    self.plex.until = Some(now_ms + *seconds_left as f64 * 1000.0);
                    self.plex.told = *seconds_left;
                }
                _ => {}
            }
            let moved = matches!(&i, I::CheckedMoved { .. });
            self.send(i);
            // The people are asked for only when the check goes on under the new address.
            self.users_pending |= moved && self.core.is_some() && self.state.step == S::Found;
        }
        if self.state.code.is_some() && now_ms - self.last_tick >= 250.0 {
            self.last_tick = now_ms;
            self.send(I::CodeTick {
                now: now_ms / 1000.0,
            });
        }
        if self.state.step == S::PlexLink
            && let Some(until) = self.plex.until
        {
            let left = ((until - now_ms) / 1000.0).ceil().max(0.0) as i64;
            if left != self.plex.told {
                self.plex.told = left;
                self.send(I::PlexAnswered {
                    answer: LoginPlexAnswer::Waiting {
                        url: None,
                        code: None,
                        seconds_left: left,
                    },
                });
            }
        }
        let counts = (
            self.state.shake,
            self.state.pin.as_ref().map_or(0, |p| p.shake),
        );
        if counts != self.shake.0 {
            // A counter that fell belongs to a new page, not to a refusal.
            let refused = counts.0 > self.shake.0.0 || counts.1 > self.shake.0.1;
            self.shake = (counts, if refused { now_ms } else { f64::NEG_INFINITY });
        }
        if self.since.0 != self.state.step {
            self.since = (self.state.step, now_ms);
        }
        let stood = now_ms - self.since.1;
        // "Found" moves on only once the user list is in: otherwise the core sees no users and skips "Wer schaut?".
        if self.state.step == S::Found && !self.users_pending && stood >= FOUND_SHOWN_MS {
            self.send(I::FoundShown);
        }
        if self.state.step == S::WelcomeIn && stood >= HELLO_SHOWN_MS {
            self.send(I::Shown);
        }
        if let Some(pin) = &self.state.pin {
            if pin.shake != self.pin_shake.0 {
                self.pin_shake = (pin.shake, now_ms);
            } else if pin.wrong && pin.filled > 0 && now_ms - self.pin_shake.1 >= PIN_SETTLED_MS {
                self.pin_shake.1 = f64::INFINITY;
                self.send(I::PlexPinSettled);
            }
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
            // Without an app behind it the scripted flow ends where the core says it does.
            if let E::Done { user_name, .. } = effect {
                self.done = Some(user_name);
            }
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
                let own: Vec<OwnHeader> = headers
                    .iter()
                    .map(|h| OwnHeader::new(&h.name, &h.value))
                    .collect();
                self.came = None;
                self.asked = Some(CameFrom {
                    asked: url.clone(),
                    typed: OwnHeaders::cleaned(&own),
                });
                rt.spawn(async move { check(&core, &tx, mark, url, kind, own).await });
            }
            E::StoreInsecure { host } => core.store_insecure_host(&host),
            E::Authenticate {
                url,
                user,
                password,
                kind,
            } => {
                let came = self.came.clone();
                rt.spawn(async move {
                    let result = match core.client(&url, kind) {
                        Ok(c) => c.authenticate(&user, &password).await,
                        Err(e) => Err(e),
                    };
                    let result = result.map(|s| core.settled_session(s, came.as_ref()));
                    if let Ok(s) = &result {
                        // The same password opens Seerr later without asking again (`AccountsHost.signIn`).
                        core.seerr_password_remember(&s.server_url, &s.user_name, &password);
                    }
                    signed_in(&core, &tx, result, kind);
                });
            }
            E::StartQuickConnect => {
                let base = self.base.clone().unwrap_or_default();
                rt.spawn(async move {
                    let started = match core.client(&base, ServerKind::Jellyfin) {
                        Ok(c) => c.quick_connect_start().await,
                        Err(e) => Err(e),
                    };
                    let _ = tx.send(match started {
                        Ok(code) => I::CodeStartedOk {
                            code: code.code,
                            confidential: code.confidential,
                        },
                        Err(e) => I::CodeStartedFailed {
                            error: flow_error(&e),
                        },
                    });
                });
            }
            E::PollQuickConnect {
                ticket,
                code,
                confidential,
            } => {
                let base = self.base.clone().unwrap_or_default();
                let login = LoginCode { code, confidential };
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
                let kind = self.state.kind.unwrap_or(ServerKind::Jellyfin);
                let came = self.came.clone();
                rt.spawn(async move {
                    let result = match core.client(&base, kind) {
                        Ok(c) => c.sign_in_with_quick_connect(&login).await,
                        Err(e) => Err(e),
                    };
                    let result = result.map(|s| core.settled_session(s, came.as_ref()));
                    signed_in(&core, &tx, result, kind);
                });
            }
            // The core drops the answers of a code it no longer waits for (their ticket is old).
            E::StopQuickConnect => {}
            E::Done { user_name, .. } => {
                // The app opens only when the stored account is safe and can be read back; else the core shows "could not
                // save", and "Try again" writes it once more.
                if core.account_is_kept() {
                    self.done = Some(user_name);
                } else {
                    let _ = tx.send(I::AdoptFailed);
                }
            }
            E::StartPlexPin => self.plex_start(&core),
            E::SearchPlexServers => {
                self.plex.drop_answers();
                let (plex, profile) = (Arc::clone(&self.plex.state), self.plex.profile.clone());
                let tx = self.plex.tx.clone();
                self.plex.tasks.push(rt.spawn(async move {
                    let answer = plex_search(&core, &plex, profile.as_deref(), None)
                        .await
                        .unwrap_or_else(|e| plex_error(&e));
                    let _ = tx.send(I::PlexAnswered { answer });
                }));
            }
            // The digits come with `CheckPlexPinDigits`.
            E::CheckPlexPin => {}
            E::CheckPlexPinDigits { digits } => {
                let (plex, profile) = (Arc::clone(&self.plex.state), self.plex.profile.clone());
                let tx = self.plex.tx.clone();
                self.plex.tasks.push(rt.spawn(async move {
                    let end = plex_switch(&core, &plex, profile.as_deref(), Some(&digits)).await;
                    let _ = tx.send(match end {
                        Ok(()) => I::PlexPinAnswered {
                            answer: LoginPinAnswer::Ok,
                        },
                        Err(PlexError::ProfilePinWrong) => I::PlexPinAnswered {
                            answer: LoginPinAnswer::Wrong,
                        },
                        // Not checked at all (no network, plex.tv down): that is no wrong PIN.
                        Err(e) => I::PlexAnswered {
                            answer: plex_error(&e),
                        },
                    });
                }));
            }
            // Comes after the effect that asks, so the end of the wait belongs to the same round.
            E::WatchPlexWait { ticket, seconds } => {
                let end = core.plex_sleep()(Duration::from_secs(u64::from(seconds)));
                let tx = self.plex.tx.clone();
                self.plex.tasks.push(rt.spawn(async move {
                    end.await;
                    let _ = tx.send(I::PlexOverdue { ticket });
                }));
            }
            E::ConnectPlexServer { index } => {
                let plex = Arc::clone(&self.plex.state);
                let tx = self.plex.tx.clone();
                self.plex.tasks.push(rt.spawn(async move {
                    let done = signin_flows::plex_finish(
                        Arc::clone(&core.net),
                        &core.plex_identity(),
                        &core.plex_sleep(),
                        &plex,
                        index as usize,
                    )
                    .await;
                    let _ = tx.send(match done {
                        Ok((s, name)) => {
                            let answer = I::PlexConnected {
                                access_token: s.session.access_token.clone(),
                                user_id: s.session.user_id.clone(),
                                user_name: name,
                                server_url: s.session.server_url.clone(),
                                account_key: None,
                            };
                            core.store_account(swiftly_accounts::Account {
                                session: s.session,
                                plex: s.plex,
                            });
                            answer
                        }
                        Err(_) => I::PlexServerProbed {
                            index,
                            reachable: false,
                        },
                    });
                }));
            }
        }
    }

    /// The short code and the plex.tv/link page; then the wait for the confirmation, the profiles and the servers.
    fn plex_start(&mut self, core: &Arc<Core>) {
        self.plex.stop();
        let (core, plex, tx) = (
            Arc::clone(core),
            Arc::clone(&self.plex.state),
            self.plex.tx.clone(),
        );
        let rt = core.rt().handle().clone();
        self.plex.tasks.push(rt.spawn(async move {
            let run = async {
                let svc = signin_flows::plex_service(core.plex_identity(), Arc::clone(&core.net));
                let pin = svc.start_pin(false).await?;
                let seconds = pin
                    .expires_in
                    .filter(|s| *s > 0)
                    .unwrap_or(PLEX_CODE_SECONDS);
                let page = svc
                    .link_page()
                    .or_else(|| svc.auth_url(&pin, None))
                    .ok_or(PlexError::Request(ErrorKind::InvalidServerUrl))?;
                let _ = tx.send(I::PlexAnswered {
                    answer: LoginPlexAnswer::Waiting {
                        url: Some(page.to_string()),
                        code: Some(pin.code.clone()),
                        seconds_left: seconds,
                    },
                });
                let token = svc
                    .await_token(
                        &pin,
                        Duration::from_secs(1),
                        Duration::from_secs(seconds as u64),
                        &core.plex_sleep(),
                    )
                    .await?;
                let users = svc.home_users(&token).await?;
                let account = match svc.validate(&token).await? {
                    swiftly_plex::TokenState::Valid(a) => Some(a),
                    _ => None,
                };
                let name = account.as_ref().map(|a| a.title.clone());
                let profiles: Vec<LoginPlexProfile> = users
                    .iter()
                    .map(|u| LoginPlexProfile {
                        id: u.uuid.clone(),
                        name: u.title.clone(),
                        image: u.thumb.clone(),
                        protected: u.is_protected,
                        row_key: String::new(),
                    })
                    .collect();
                if let Ok(mut s) = plex.lock() {
                    s.signed_in(token, users, account);
                }
                if profiles.len() > 1 {
                    return Ok(LoginPlexAnswer::Profiles {
                        account: name,
                        profiles,
                    });
                }
                plex_search(&core, &plex, None, name).await
            };
            let answer = run.await.unwrap_or_else(|e: PlexError| plex_error(&e));
            let _ = tx.send(I::PlexAnswered { answer });
        }));
    }
}

/// Switches to the Plex Home profile `id` (once; `pin` for a protected one).
async fn plex_switch(
    core: &Core,
    plex: &SharedPlex,
    id: Option<&str>,
    pin: Option<&str>,
) -> Result<(), PlexError> {
    let Some((at, user, account_token)) =
        id.and_then(|id| plex.lock().ok().and_then(|s| s.profile_to_switch(id)))
    else {
        return Ok(());
    };
    let svc = signin_flows::plex_service(core.plex_identity(), Arc::clone(&core.net));
    let token = svc.switch_user(&user, pin, &account_token).await?;
    if let Ok(mut s) = plex.lock() {
        s.switched(at, token);
    }
    Ok(())
}

/// The servers of the chosen profile (an unprotected one is switched to first).
async fn plex_search(
    core: &Core,
    plex: &SharedPlex,
    profile: Option<&str>,
    account: Option<String>,
) -> Result<LoginPlexAnswer, PlexError> {
    plex_switch(core, plex, profile, None).await?;
    let token = plex.lock().map(|s| s.server_token()).unwrap_or_default();
    let svc = signin_flows::plex_service(core.plex_identity(), Arc::clone(&core.net));
    let servers = svc.servers(&token).await?;
    let shown = servers
        .iter()
        .map(|s| LoginPlexServer {
            id: s.machine_identifier.clone(),
            name: s.name.clone(),
            shared_by: (!s.owned).then(|| {
                s.source_title
                    .clone()
                    .unwrap_or_else(|| swiftly_l10n::tr("einem anderen Konto").to_owned())
            }),
            local: s.connections.iter().any(|c| c.is_local),
            online: s.presence,
            row_key: String::new(),
            connecting: false,
            unreachable: false,
        })
        .collect();
    if let Ok(mut s) = plex.lock() {
        s.set_servers(servers);
    }
    Ok(LoginPlexAnswer::Servers {
        account,
        servers: shown,
    })
}

/// The address check: who answers, the people who may sign in there and whether Quick Connect is offered.
async fn check(
    core: &Core,
    tx: &Sender<I>,
    mark: u64,
    url: String,
    kind: ServerKind,
    headers: Vec<OwnHeader>,
) {
    // The "Erweitert" headers go to this server's transport before the first request, and come off again if it fails.
    let own = OwnHeaders::cleaned(&headers);
    let before = swiftly_net::Url::parse(&url)
        .map(|u| OwnHeaders::registered(&u))
        .unwrap_or_default();
    if !own.is_empty() {
        crate::live::put_headers(core, &own, &url);
    }
    let asked = match core.client(&url, kind) {
        Ok(client) => client
            .detect_moved()
            .await
            .map(|(d, moved)| (client, d, moved)),
        Err(e) => Err(e),
    };
    let (client, detected, moved) = match asked {
        Ok(x) => x,
        Err(e) => {
            if !own.is_empty() {
                crate::live::put_headers(core, &before, &url);
            }
            let _ = tx.send(I::CheckedFailed {
                mark,
                error: flow_error(&e),
            });
            return;
        }
    };
    let (found, server_name, version) = found_kind(detected, kind);
    let found = kept_kind(found, kind);
    let name = server_name.unwrap_or_else(|| {
        swiftly_net::Url::parse(&url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_else(|| url.clone())
    });
    let Some(moved) = moved else {
        let _ = tx.send(I::CheckedOk {
            mark,
            kind: found,
            name,
            version,
        });
        return people(tx, &client).await;
    };
    let address = crate::own_headers_kept::settled(
        &*core.settings,
        &url,
        Some(&moved),
        !own.is_empty(),
        Some(before.clone()),
    );
    if moved.ask && !own.is_empty() {
        crate::live::put_headers(core, &before, &url);
    }
    let _ = tx.send(I::CheckedMoved {
        mark,
        kind: found,
        name,
        version,
        to: moved.to,
    });
    // Under another name nothing more is asked until the user has decided.
    if !moved.ask
        && let Ok(client) = core.client(&address, kind)
    {
        people(tx, &client).await;
    }
}

/// The people who may sign in at the checked server, and whether it offers Quick Connect.
async fn people(tx: &Sender<I>, client: &crate::live::Client) {
    let users = client.public_users().await.unwrap_or_default();
    let users = users
        .iter()
        .map(|u| WhoUserInfo {
            image: client.user_image(u, 480).map(|a| a.to_string()),
            id: u.id.clone(),
            name: u.name.clone(),
            passwordless: false,
            row_key: String::new(),
        })
        .collect();
    let _ = tx.send(I::UsersLoaded { users });
    let offered = client.quick_connect_enabled().await;
    let _ = tx.send(I::QuickOffered { offered });
}

/// Stores the session of a sign-in that worked and tells the flow; a refused one tells it why.
fn signed_in(
    core: &Core,
    tx: &Sender<I>,
    result: Result<swiftly_jellyfin::Session, ErrorKind>,
    kind: ServerKind,
) {
    let _ = tx.send(match result {
        Ok(s) => {
            let intent = I::SignedInOk {
                access_token: s.access_token.clone(),
                user_id: s.user_id.clone(),
                user_name: s.user_name.clone(),
                server_url: s.server_url.clone(),
                kind,
                account_key: None,
            };
            core.store_session(s);
            intent
        }
        Err(e) => I::SignedInFailed {
            error: flow_error(&e),
        },
    });
}

#[cfg(test)]
mod race_tests {
    use super::*;

    /// A code can be asked for again and again (expired, another account, left and come back): only the newest round may
    /// speak, a late answer of an earlier one would throw the page of the new code away.
    #[test]
    fn a_new_plex_code_silences_every_round_before() {
        let mut run = FlowRun::new(LoginFlowEntry::FirstRun, None);
        run.send(I::PickKind {
            kind: ServerKind::Plex,
        });
        let code = |text: &str| I::PlexAnswered {
            answer: LoginPlexAnswer::Waiting {
                url: Some("https://plex.tv/link".into()),
                code: Some(text.into()),
                seconds_left: 900,
            },
        };
        for (n, text) in ["AAAA", "BBBB", "CCCC"].into_iter().enumerate() {
            run.plex.tx.send(code(text)).unwrap();
            run.pump(n as f64 * 1000.0);
            let shown = run.state.plex_link.as_ref().and_then(|l| l.code.clone());
            assert_eq!(shown.as_deref(), Some(text));
            let late = run.plex.tx.clone();
            run.send(I::PlexOtherAccount);
            assert_eq!(run.state.step, S::PlexOpening);
            let _ = late.send(I::PlexAnswered {
                answer: LoginPlexAnswer::Expired,
            });
            run.pump(n as f64 * 1000.0 + 500.0);
            assert_eq!(
                run.state.step,
                S::PlexOpening,
                "the round of {text} is over"
            );
        }
    }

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

    #[test]
    fn an_engine_given_as_jellyfin_stays_jellyfin() {
        let found = ServerKind::Swiftly;
        assert_eq!(kept_kind(found, ServerKind::Jellyfin), ServerKind::Jellyfin);
        assert_eq!(kept_kind(found, ServerKind::Swiftly), ServerKind::Swiftly);
        assert_eq!(kept_kind(found, ServerKind::Emby), ServerKind::Swiftly);
        assert_eq!(
            kept_kind(ServerKind::Emby, ServerKind::Jellyfin),
            ServerKind::Emby
        );
    }

    /// The answer to the question about another name reaches the core, once a page draws it (the switch is on): yes goes on
    /// with the new address and without the typed headers, no goes back to the old one with them.
    #[test]
    fn the_answer_about_another_name_goes_through() {
        for take in [true, false] {
            let mut run = FlowRun::new(LoginFlowEntry::FirstRun, None);
            run.state = run.model.set_move_question(true);
            run.send(I::PickKind {
                kind: ServerKind::Jellyfin,
            });
            run.send(I::EditAddress {
                text: "http://a.test".into(),
            });
            run.typed_headers.push(("X-Tor".into(), "auf".into()));
            run.send(I::AddHeader);
            run.send(I::Connect);
            run.send(I::CheckedMoved {
                mark: 1,
                kind: ServerKind::Jellyfin,
                name: "Kino".into(),
                version: None,
                to: "https://b.test".into(),
            });
            let asked = run.state.moved.clone().map(|m| m.to);
            assert_eq!(asked.as_deref(), Some("https://b.test"));
            assert!(!run.headers_left);
            run.send(I::AnswerMove { take });
            assert_eq!(run.headers_left, take);
            let (step, address) = if take {
                (S::Checking, "https://b.test")
            } else {
                (S::Address, "http://a.test")
            };
            assert_eq!(
                (run.state.step, run.state.address.as_str()),
                (step, address)
            );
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
                        row_key: String::new(),
                    },
                    WhoUserInfo {
                        id: "u2".into(),
                        name: "anna".into(),
                        image: None,
                        passwordless: false,
                        row_key: String::new(),
                    },
                ],
            })
            .unwrap();
        run.pump(FOUND_SHOWN_MS);
        assert_eq!(run.state.step, S::Who, "the list is in: Wer schaut?");
    }
}
