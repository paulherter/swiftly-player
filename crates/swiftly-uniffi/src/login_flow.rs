//! The sign-in flow for the shells (CORE-PLAN sections 3.3 and 9): `swiftly_vm::login_flow::LoginFlow` behind
//! one object. The shell draws [`LoginFlowState`], sends [`LoginFlowIntent`]s (what the user does and what the
//! effects it runs came back with) and runs the [`LoginFlowEffect`]s it takes after each intent. Secrets (the
//! password, the PIN digits, the token) travel only inside intents and effects, never inside the state.
#![allow(clippy::module_name_repetitions)]

use std::sync::{Arc, Mutex, PoisonError};

use swiftly_jellyfin::{LoginCode, QuickConnectDeadline, ServerKind, Session};
use swiftly_l10n::{Locale, Translator};
use swiftly_model::code_wait::PollAnswer;
use swiftly_net::{CertificateReason, ErrorKind, ServerMove};
use swiftly_vm::ServerProbe;
use swiftly_vm::login_flow::{
    CheckedServer, Effect, Entry, Event, LoginFlow, PLEX_WAIT_SECONDS, PasswordProblem, PinInput,
    Secret, ServerCard, Step, WhoUser,
};
use swiftly_vm::plex_sign_in::{PlexAnswer, PlexProfileChoice, PlexServerChoice};
use swiftly_vm::profile_pin::PinAnswer;

/// How the flow was opened.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LoginFlowEntry {
    FirstRun,
    AddServer,
    AddAccount {
        server: String,
        kind: ServerKind,
    },
    SignInAgain {
        user: String,
        address: String,
        kind: ServerKind,
    },
}

/// Where the sign-in stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LoginFlowStep {
    Welcome,
    Address,
    Checking,
    Found,
    WrongKind,
    Insecure,
    Certificate,
    Unreachable,
    Who,
    Password,
    Code,
    PlexOpening,
    PlexLink,
    PlexLoading,
    PlexProfiles,
    PlexPin,
    PlexServers,
    PlexFailed,
    WelcomeIn,
    Done,
    SignInAgain,
    SaveFailed,
}

/// Why a certificate did not pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LoginFlowCertificate {
    NotTrusted,
    Expired,
    AppliesNotYet,
    OtherAddress,
    Otherwise,
}

impl From<CertificateReason> for LoginFlowCertificate {
    fn from(r: CertificateReason) -> Self {
        match r {
            CertificateReason::NotTrusted => Self::NotTrusted,
            CertificateReason::Expired => Self::Expired,
            CertificateReason::AppliesNotYet => Self::AppliesNotYet,
            CertificateReason::OtherAddress => Self::OtherAddress,
            CertificateReason::Otherwise => Self::Otherwise,
        }
    }
}

impl From<LoginFlowCertificate> for CertificateReason {
    fn from(r: LoginFlowCertificate) -> Self {
        match r {
            LoginFlowCertificate::NotTrusted => Self::NotTrusted,
            LoginFlowCertificate::Expired => Self::Expired,
            LoginFlowCertificate::AppliesNotYet => Self::AppliesNotYet,
            LoginFlowCertificate::OtherAddress => Self::OtherAddress,
            LoginFlowCertificate::Otherwise => Self::Otherwise,
        }
    }
}

/// Why a call of an effect failed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LoginFlowError {
    InvalidServerUrl,
    NotAuthenticated,
    TwoFactor,
    Http { status: u16 },
    Network { code: i32 },
    Certificate { cause: LoginFlowCertificate },
    QuickConnectExpired,
    Cancelled,
    Other { text: String },
}

impl From<LoginFlowError> for ErrorKind {
    fn from(e: LoginFlowError) -> Self {
        match e {
            LoginFlowError::InvalidServerUrl => Self::InvalidServerUrl,
            LoginFlowError::NotAuthenticated => Self::NotAuthenticated,
            LoginFlowError::TwoFactor => Self::TwoFactor,
            LoginFlowError::Http { status } => Self::Http { status, body: None },
            LoginFlowError::Network { code } => Self::Network { code },
            LoginFlowError::Certificate { cause } => Self::Certificate(cause.into()),
            LoginFlowError::QuickConnectExpired => Self::QuickConnectExpired,
            LoginFlowError::Cancelled => Self::Cancelled,
            LoginFlowError::Other { text } => Self::Decoding(text),
        }
    }
}

/// A server as a card.
/// One header row of "Erweitert".
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoginFlowHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerCardInfo {
    pub id: String,
    pub name: String,
    pub address: String,
    pub kind: ServerKind,
    pub version: Option<String>,
    /// Reached over the local network (`http://` on a private address) rather than the internet.
    pub reached_local: bool,
    pub https: bool,
    /// The address is plain http on a public host that the user allowed: the card carries the badge.
    pub insecure_badge: bool,
    // Unique within the list of found servers, see [`WhoUserInfo`].
    #[uniffi(default = "")]
    pub row_key: String,
}

fn is_local_host(address: &str) -> bool {
    let host = address
        .split("://")
        .nth(1)
        .unwrap_or(address)
        .split(['/', ':'])
        .next()
        .unwrap_or_default();
    host.ends_with(".local")
        || host == "localhost"
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host
            .strip_prefix("172.")
            .and_then(|r| r.split('.').next())
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (16..32).contains(&n))
}

impl From<&ServerCard> for ServerCardInfo {
    fn from(c: &ServerCard) -> Self {
        let https = c.address.starts_with("https://");
        Self {
            id: c.id.clone(),
            name: c.name.clone(),
            address: c.address.clone(),
            kind: c.kind,
            version: c.version.clone(),
            reached_local: is_local_host(&c.address),
            https,
            insecure_badge: !https && !is_local_host(&c.address),
            row_key: c.id.clone(),
        }
    }
}

impl From<ServerCardInfo> for ServerCard {
    fn from(c: ServerCardInfo) -> Self {
        Self {
            id: c.id,
            name: c.name,
            address: c.address,
            kind: c.kind,
            version: c.version,
        }
    }
}

/// A user of the "who" row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WhoUserInfo {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
    pub passwordless: bool,
    // Unique within its list: a repeated id gets a key of its own. The core fills it in the state; an intent leaves it empty.
    #[uniffi(default = "")]
    pub row_key: String,
}

/// What the Plex link page shows.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoginPlexLink {
    pub url: String,
    pub code: Option<String>,
    pub seconds_left: Option<i64>,
}

/// A Plex Home profile.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoginPlexProfile {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
    pub protected: bool,
    // Unique within its list: a repeated id gets a key of its own. The core fills it in the state; an intent leaves it empty.
    #[uniffi(default = "")]
    pub row_key: String,
}

/// A Plex server row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoginPlexServer {
    pub id: String,
    pub name: String,
    pub shared_by: Option<String>,
    pub local: bool,
    pub online: bool,
    // Unique within its list: a repeated id gets a key of its own. The core fills it in the state; an intent leaves it empty.
    #[uniffi(default = "")]
    pub row_key: String,
    // Being tried right now: the row shows its spinner and "Verbinden…". The core fills both marks in the state.
    #[uniffi(default = false)]
    pub connecting: bool,
    // The last try got no answer: the row says so, a tap tries again.
    #[uniffi(default = false)]
    pub unreachable: bool,
}

/// The wait for a code (Quick Connect on the code page or beside the list on a TV).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CodeWaitPart {
    /// `None` while a new one is fetched.
    pub code: Option<String>,
    pub seconds_left: i64,
    /// 1.0 = full ring, 0.0 = empty.
    pub fraction: f64,
    /// The polls failed too often: show the button for a new code.
    pub gave_up: bool,
    /// The hint line under the code ("Öffne Jellyfin auf einem anderen Gerät ...").
    pub hint: String,
    /// The countdown as text, "Noch 4:32"; refresh it with every clock tick.
    pub remaining: String,
    /// "Läuft ab in 4:32" under the code; refresh it with every clock tick.
    pub expires_in: String,
    /// The wait line with the countdown in it, "Warte auf Freigabe · noch 4:32".
    pub wait_line: String,
}

/// The profile PIN.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProfilePinPart {
    pub filled: u32,
    /// Grows with every wrong PIN, so the shell shakes again.
    pub shake: u32,
    /// The server's lockout sentence.
    pub locked: Option<String>,
    pub wrong: bool,
    pub checking: bool,
    /// The line under the dots, ready to show: wrong-PIN sentence, "Wird geprüft…" or the device's idle hint; empty = none.
    pub hint: String,
}

/// How the device types the profile PIN (decides the idle hint).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LoginPinInput {
    /// Touch or keyboard device: no idle hint.
    Plain,
    /// Apple TV remote.
    AppleTvRemote,
    /// Android TV remote or keyboard.
    AndroidTvRemote,
}

/// "Läuft ab in 4:59" under a Quick Connect code, in the given app language.
#[uniffi::export]
pub fn quick_connect_expires_in(seconds_left: i64, locale: String) -> String {
    swiftly_vm::login_flow::quick_connect_expires_in(
        &Translator::new(Locale::parse(&locale)),
        seconds_left,
    )
}

/// What the shell draws.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LoginFlowState {
    pub step: LoginFlowStep,
    pub entry: LoginFlowEntry,
    /// The header text of the step.
    pub title: String,
    /// The sentence under the title (what the page asks for or why it stopped), when the step has one.
    pub line: Option<String>,
    /// The small quiet text of the page (the wait state, the promise about the password), when it has one.
    pub note: Option<String>,
    /// The intro above the "Erweitert" header rows (only on the address page).
    pub headers_intro: Option<String>,
    /// The Plex account whose profiles or servers are shown.
    pub account: Option<String>,
    pub address: String,
    pub user: String,
    /// How many characters the password has (the text itself never leaves the core).
    pub password_length: u32,
    /// The sentence under the password field.
    pub error: Option<String>,
    pub two_factor: bool,
    /// Grows with every wrong password, so the shell shakes again.
    pub shake: u32,
    pub working: bool,
    pub server_card: Option<ServerCardInfo>,
    pub found: Vec<ServerCardInfo>,
    pub public_users: Vec<WhoUserInfo>,
    pub preselected_user: Option<String>,
    pub user_editable: bool,
    pub wrong_kind: Option<ServerKind>,
    pub insecure_host: Option<String>,
    pub certificate: Option<LoginFlowCertificate>,
    /// The host of the server whose certificate did not pass, while `certificate` is set.
    pub certificate_host: Option<String>,
    pub code: Option<CodeWaitPart>,
    /// The page shows its "Quick Connect" button: the server has it switched on and no code stands on the page yet.
    pub quick_connect: bool,
    pub plex_link: Option<LoginPlexLink>,
    pub profiles: Vec<LoginPlexProfile>,
    /// Empty on `PlexServers`: the account has no server. `title` and `line` say so; the page is a problem card with
    /// "Noch mal suchen" (`PlexSearchAgain`) and "Anderes Plex-Konto" (`PlexOtherAccount`).
    pub servers: Vec<LoginPlexServer>,
    pub pin: Option<ProfilePinPart>,
    pub banner_offline: bool,
    pub can_connect: bool,
    pub can_sign_in: bool,
    /// The kind chosen on the welcome page, or the one that is expected.
    pub kind: Option<ServerKind>,
    /// Only on `Checking`: the server answered under another name. The page asks whether to go there, before any name or
    /// password (`AnswerMove`); until then the flow waits.
    pub moved: Option<ServerMoveInfo>,
}

/// The address a server answers under now, when it is another one than the address that was asked.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerMoveInfo {
    /// The address that was asked.
    pub from: String,
    /// The address that answered.
    pub to: String,
    /// Another name: ask the user first. `false`: the same name, the new address is simply used from now on.
    pub ask: bool,
    /// The user's own headers of the old address may be set down for the new one, too. `false`: they stay behind.
    pub own_headers: bool,
}

impl From<ServerMove> for ServerMoveInfo {
    fn from(m: ServerMove) -> Self {
        Self {
            from: m.from,
            to: m.to,
            ask: m.ask,
            own_headers: m.own,
        }
    }
}

/// What the user did, and what the effects came back with.
#[derive(Clone, uniffi::Enum)]
pub enum LoginFlowIntent {
    PickKind {
        kind: ServerKind,
    },
    PickFound {
        card: ServerCardInfo,
    },
    Discovered {
        servers: Vec<ServerCardInfo>,
    },
    EditAddress {
        text: String,
    },
    /// "Header hinzufügen" under "Erweitert".
    AddHeader,
    /// A header row changed.
    EditHeader {
        index: u32,
        name: String,
        value: String,
    },
    /// "Header entfernen".
    RemoveHeader {
        index: u32,
    },
    Connect,
    CheckedOk {
        mark: u64,
        kind: ServerKind,
        name: String,
        version: Option<String>,
    },
    CheckedFailed {
        mark: u64,
        error: LoginFlowError,
    },
    FoundShown,
    Cancel,
    SwitchKind,
    Answer {
        allow: bool,
    },
    Retry,
    OtherAddress,
    UsersLoaded {
        users: Vec<WhoUserInfo>,
    },
    QuickOffered {
        offered: bool,
    },
    PickUser {
        id: String,
    },
    OtherUser,
    EditUser {
        text: String,
    },
    EditPassword {
        text: String,
    },
    SignIn,
    /// Password or Quick Connect sign-in worked. Send the REAL session: token and user id of the stored account
    /// (`SignedIn.account` of the accounts model) and its `account_key`; they come back in `Done`.
    SignedInOk {
        access_token: String,
        user_id: String,
        user_name: String,
        server_url: String,
        kind: ServerKind,
        /// The key of the account the accounts model stored (`AccountInfo.key`), if it did.
        account_key: Option<String>,
    },
    SignedInFailed {
        error: LoginFlowError,
    },
    UseQuickConnect,
    CodeStartedOk {
        code: String,
        confidential: String,
    },
    CodeStartedFailed {
        error: LoginFlowError,
    },
    /// The host's steady clock (seconds), about once a second: drives the ring, the next poll and the expiry.
    CodeTick {
        now: f64,
    },
    CodePolled {
        ticket: u32,
        answer: LoginFlowPoll,
    },
    /// The user taps the found server card to go on at once (the same as the end of the 600 ms: `FoundShown`).
    FoundContinue,
    /// The answer of `StartPlexPin`, `SearchPlexServers` and `CheckPlexPin`: what the Plex run found.
    PlexAnswered {
        answer: LoginPlexAnswer,
    },
    /// The answer of `CheckPlexPinDigits`.
    PlexPinAnswered {
        answer: LoginPinAnswer,
    },
    /// The answer of `ConnectPlexServer`: the server answered and the account is stored. Ends in `Done`.
    PlexConnected {
        access_token: String,
        user_id: String,
        user_name: String,
        server_url: String,
        account_key: Option<String>,
    },
    PlexPinDigit {
        digit: String,
    },
    PlexPinDelete,
    PlexPinSettled,
    PlexPickProfile {
        id: String,
    },
    PlexTapServer {
        index: u32,
    },
    PlexServerProbed {
        index: u32,
        reachable: bool,
    },
    PlexOtherAccount,
    PlexSearchAgain,
    Continue,
    Shown,
    /// The host read the stored account back and found nothing.
    AdoptFailed,
    Offline {
        offline: bool,
    },
    Back,
    /// The seconds of `WatchPlexWait` are over; its ticket. Send it always, an old ticket does nothing.
    PlexOverdue {
        ticket: u32,
    },
    /// Instead of `CheckedOk` when the check says the server has moved (`ServerCheck.moved`, `moved` in the Android JSON).
    /// `to`: the new address. The same name goes on by itself; for another one `LoginFlowState.moved` is set and waits for
    /// `AnswerMove` when the page draws that question (`set_move_question`); else the check ends on `Unreachable`.
    CheckedMoved {
        mark: u64,
        kind: ServerKind,
        name: String,
        version: Option<String>,
        to: String,
    },
    /// The answer to `LoginFlowState.moved`. `true`: the new address is checked (a new `CheckAddress` effect). `false`: back
    /// to the address entry.
    AnswerMove {
        take: bool,
    },
}

/// What the Plex run found (the answer of the Plex effects). An empty server list is the "no server" page.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LoginPlexAnswer {
    /// The browser page or code; later beats carry only `seconds_left`.
    Waiting {
        url: Option<String>,
        code: Option<String>,
        seconds_left: i64,
    },
    Profiles {
        account: Option<String>,
        profiles: Vec<LoginPlexProfile>,
    },
    Servers {
        account: Option<String>,
        servers: Vec<LoginPlexServer>,
    },
    /// plex.tv did not answer.
    Unreachable,
    /// The code ran out.
    Expired,
    Failed {
        text: String,
    },
    /// A Plex call failed: the core picks the sentence from the kind (no connection, 401, 5xx ...).
    Error {
        error: LoginFlowError,
    },
}

/// What plex.tv said to a profile PIN.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LoginPinAnswer {
    Ok,
    Wrong,
    /// Too many tries, with the server's sentence.
    Locked {
        text: String,
    },
}

/// What the server said to one poll of the code.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum LoginFlowPoll {
    Pending,
    Approved,
    Gone,
    Net,
    RateLimited { retry_after: f64 },
}

/// What the host runs; answer with the matching intent.
#[derive(Clone, uniffi::Enum)]
pub enum LoginFlowEffect {
    CheckAddress {
        mark: u64,
        url: String,
        kind: ServerKind,
        /// The headers typed under "Erweitert" (blank names left out), for this server only.
        headers: Vec<LoginFlowHeader>,
    },
    StoreInsecure {
        host: String,
    },
    /// Name and password (Jellyfin and Emby; `kind` says which).
    Authenticate {
        url: String,
        user: String,
        password: String,
        kind: ServerKind,
    },
    StartQuickConnect,
    SignInWithQuickConnect {
        code: String,
        confidential: String,
    },
    PollQuickConnect {
        ticket: u32,
        code: String,
        confidential: String,
    },
    StopQuickConnect,
    StartPlexPin,
    SearchPlexServers,
    CheckPlexPin,
    CheckPlexPinDigits {
        digits: String,
    },
    ConnectPlexServer {
        index: u32,
    },
    /// Signed in: adopt the session. The values are the ones the shell sent with the sign-in intent (the real token
    /// and user id of the stored account); `account_key` names the stored account to make active.
    Done {
        access_token: String,
        user_id: String,
        user_name: String,
        server_url: String,
        kind: ServerKind,
        account_key: Option<String>,
    },
    /// A Plex step waits for an answer: after `seconds` send `PlexOverdue` with this ticket, so no wait is endless.
    /// Comes after the effect that asks.
    WatchPlexWait {
        ticket: u32,
        seconds: u32,
    },
}

impl From<Effect> for LoginFlowEffect {
    fn from(e: Effect) -> Self {
        match e {
            Effect::CheckAddress {
                mark,
                url,
                kind,
                headers,
            } => Self::CheckAddress {
                mark,
                url,
                kind,
                headers: headers
                    .into_iter()
                    .map(|(name, value)| LoginFlowHeader { name, value })
                    .collect(),
            },
            Effect::StoreInsecure { host } => Self::StoreInsecure { host },
            Effect::Authenticate {
                url,
                user,
                password,
                kind,
            } => Self::Authenticate {
                url,
                user,
                password: password.expose().to_owned(),
                kind,
            },
            Effect::StartQuickConnect => Self::StartQuickConnect,
            Effect::SignInWithQuickConnect(c) => Self::SignInWithQuickConnect {
                code: c.code,
                confidential: c.confidential,
            },
            Effect::PollQuickConnect { ticket, code } => Self::PollQuickConnect {
                ticket,
                code: code.code,
                confidential: code.confidential,
            },
            Effect::StopQuickConnect => Self::StopQuickConnect,
            Effect::StartPlexPin => Self::StartPlexPin,
            Effect::SearchPlexServers => Self::SearchPlexServers,
            Effect::CheckPlexPin => Self::CheckPlexPin,
            Effect::CheckPlexPinDigits(s) => Self::CheckPlexPinDigits {
                digits: s.expose().to_owned(),
            },
            Effect::ConnectPlexServer { index } => Self::ConnectPlexServer {
                index: index as u32,
            },
            Effect::Done(s) => Self::Done {
                access_token: s.access_token,
                user_id: s.user_id,
                user_name: s.user_name,
                server_url: s.server_url,
                kind: s.kind,
                account_key: None,
            },
        }
    }
}

fn profile_in(p: LoginPlexProfile) -> PlexProfileChoice {
    PlexProfileChoice {
        id: p.id,
        name: p.name,
        image: p.image,
        protected: p.protected,
    }
}

fn server_in(p: LoginPlexServer) -> PlexServerChoice {
    PlexServerChoice {
        id: p.id,
        name: p.name,
        shared_by: p.shared_by,
        local: p.local,
        online: p.online,
    }
}

fn who_in(u: WhoUserInfo) -> WhoUser {
    WhoUser {
        id: u.id,
        name: u.name,
        image: u.image,
        passwordless: u.passwordless,
    }
}

/// One row per entry, each with the `row_key` its list needs (`unique_keys` over the ids).
fn keyed<T, R>(rows: &[T], id: fn(&T) -> &str, out: fn(&T, String) -> R) -> Vec<R> {
    let keys = swiftly_vm::unique_keys(rows.iter().map(|r| id(r).to_owned()).collect());
    rows.iter().zip(keys).map(|(r, key)| out(r, key)).collect()
}

fn who_out(u: &WhoUser, row_key: String) -> WhoUserInfo {
    WhoUserInfo {
        id: u.id.clone(),
        name: u.name.clone(),
        image: u.image.clone(),
        passwordless: u.passwordless,
        row_key,
    }
}

/// The flow event of an intent.
fn event_of(intent: LoginFlowIntent) -> Event {
    use LoginFlowIntent as I;
    match intent {
        I::PickKind { kind } => Event::PickKind(kind),
        I::PickFound { card } => Event::PickFound(card.into()),
        I::Discovered { servers } => {
            Event::Discovered(servers.into_iter().map(Into::into).collect())
        }
        I::EditAddress { text } => Event::EditAddress(text),
        I::AddHeader => Event::AddHeader,
        I::EditHeader { index, name, value } => Event::EditHeader {
            index: index as usize,
            name,
            value,
        },
        I::RemoveHeader { index } => Event::RemoveHeader(index as usize),
        I::Connect => Event::Connect,
        I::CheckedOk {
            mark,
            kind,
            name,
            version,
        } => Event::Checked {
            mark,
            result: Ok(CheckedServer {
                kind,
                name,
                version,
            }),
        },
        I::CheckedFailed { mark, error } => Event::Checked {
            mark,
            result: Err(error.into()),
        },
        I::CheckedMoved {
            mark,
            kind,
            name,
            version,
            to,
        } => Event::CheckedMoved {
            mark,
            server: CheckedServer {
                kind,
                name,
                version,
            },
            to,
        },
        I::AnswerMove { take } => Event::AnswerMove(take),
        I::FoundShown => Event::FoundShown,
        I::Cancel => Event::Cancel,
        I::SwitchKind => Event::SwitchKind,
        I::Answer { allow } => Event::Answer(allow),
        I::Retry => Event::Retry,
        I::OtherAddress => Event::OtherAddress,
        I::UsersLoaded { users } => Event::UsersLoaded(users.into_iter().map(who_in).collect()),
        I::QuickOffered { offered } => Event::QuickOffered(offered),
        I::PickUser { id } => Event::PickUser(id),
        I::OtherUser => Event::OtherUser,
        I::EditUser { text } => Event::EditUser(text),
        I::EditPassword { text } => Event::EditPassword(Secret::new(text)),
        I::SignIn => Event::SignIn,
        I::SignedInOk {
            access_token,
            user_id,
            user_name,
            server_url,
            kind,
            ..
        } => Event::SignedIn(Ok(Session {
            access_token,
            user_id,
            user_name,
            server_url,
            kind,
        })),
        I::SignedInFailed { error } => Event::SignedIn(Err(error.into())),
        I::UseQuickConnect => Event::UseQuickConnect,
        I::CodeStartedOk { code, confidential } => {
            Event::CodeStarted(Ok(LoginCode { code, confidential }))
        }
        I::CodeStartedFailed { error } => Event::CodeStarted(Err(error.into())),
        I::CodeTick { now } => Event::CodeTick(now),
        I::CodePolled { ticket, answer } => Event::CodePolled {
            ticket,
            answer: match answer {
                LoginFlowPoll::Pending => PollAnswer::Pending,
                LoginFlowPoll::Approved => PollAnswer::Approved,
                LoginFlowPoll::Gone => PollAnswer::Gone,
                LoginFlowPoll::Net => PollAnswer::Net,
                LoginFlowPoll::RateLimited { retry_after } => {
                    PollAnswer::RateLimited { retry_after }
                }
            },
        },
        I::FoundContinue => Event::FoundShown,
        I::PlexAnswered { answer } => Event::Plex(match answer {
            LoginPlexAnswer::Waiting {
                url,
                code,
                seconds_left,
            } => PlexAnswer::Waiting {
                url,
                code,
                seconds_left,
            },
            LoginPlexAnswer::Profiles { account, profiles } => PlexAnswer::Profiles {
                account,
                profiles: profiles.into_iter().map(profile_in).collect(),
            },
            LoginPlexAnswer::Servers { account, servers } => PlexAnswer::Servers {
                account,
                profile: None,
                servers: servers.into_iter().map(server_in).collect(),
            },
            LoginPlexAnswer::Unreachable => PlexAnswer::PlexUnreachable,
            LoginPlexAnswer::Expired => PlexAnswer::Expired,
            LoginPlexAnswer::Failed { text } => PlexAnswer::Failed(text),
            LoginPlexAnswer::Error { error } => PlexAnswer::Error(error.into()),
        }),
        I::PlexPinAnswered { answer } => Event::PlexPinAnswered(match answer {
            LoginPinAnswer::Ok => PinAnswer::Ok,
            LoginPinAnswer::Wrong => PinAnswer::Wrong,
            LoginPinAnswer::Locked { text } => PinAnswer::Locked(text),
        }),
        I::PlexConnected {
            access_token,
            user_id,
            user_name,
            server_url,
            ..
        } => Event::PlexSignedIn(Session {
            access_token,
            user_id,
            user_name,
            server_url,
            kind: ServerKind::Plex,
        }),
        I::PlexPinDigit { digit } => Event::PlexPinDigit(digit.chars().next().unwrap_or(' ')),
        I::PlexPinDelete => Event::PlexPinDelete,
        I::PlexPinSettled => Event::PlexPinSettled,
        I::PlexPickProfile { id } => Event::PlexPickProfile(id),
        I::PlexTapServer { index } => Event::PlexTapServer(index as usize),
        I::PlexServerProbed { index, reachable } => Event::PlexServerProbed {
            index: index as usize,
            reachable,
        },
        I::PlexOtherAccount => Event::PlexOtherAccount,
        I::PlexSearchAgain => Event::PlexSearchAgain,
        I::Continue => Event::Continue,
        I::Shown => Event::Shown,
        I::AdoptFailed => Event::AdoptFailed,
        I::Offline { offline } => Event::Offline(offline),
        I::Back => Event::Back,
        I::PlexOverdue { ticket } => Event::PlexOverdue(ticket),
    }
}

fn entry_in(e: LoginFlowEntry) -> Entry {
    match e {
        LoginFlowEntry::FirstRun => Entry::FirstRun,
        LoginFlowEntry::AddServer => Entry::AddServer,
        LoginFlowEntry::AddAccount { server, kind } => Entry::AddAccount { server, kind },
        LoginFlowEntry::SignInAgain {
            user,
            address,
            kind,
        } => Entry::SignInAgain {
            user,
            address,
            kind,
        },
    }
}

fn entry_out(e: &Entry) -> LoginFlowEntry {
    match e {
        Entry::FirstRun => LoginFlowEntry::FirstRun,
        Entry::AddServer => LoginFlowEntry::AddServer,
        Entry::AddAccount { server, kind } => LoginFlowEntry::AddAccount {
            server: server.clone(),
            kind: *kind,
        },
        Entry::SignInAgain {
            user,
            address,
            kind,
        } => LoginFlowEntry::SignInAgain {
            user: user.clone(),
            address: address.clone(),
            kind: *kind,
        },
    }
}

struct Inner {
    /// The stored account the shell named with the sign-in answer; handed back with `Done`.
    account_key: Option<String>,
    flow: LoginFlow,
    effects: Vec<LoginFlowEffect>,
    translator: Translator,
}

/// The sign-in flow of one run of the login screens.
#[derive(uniffi::Object)]
pub struct LoginFlowModel {
    inner: Mutex<Inner>,
}

impl LoginFlowModel {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl LoginFlowModel {
    /// Opens the flow; the first effects (a started discovery, a stored account) wait in `take_effects`.
    #[uniffi::constructor]
    pub fn new(entry: LoginFlowEntry, locale: String) -> Arc<Self> {
        let locale = Locale::parse(&locale);
        let (mut flow, effects) = LoginFlow::start_in(entry_in(entry), locale.clone());
        let mut effects: Vec<LoginFlowEffect> = effects.into_iter().map(Into::into).collect();
        effects.extend(plex_watch(&mut flow));
        Arc::new(Self {
            inner: Mutex::new(Inner {
                account_key: None,
                flow,
                effects,
                translator: Translator::new(locale),
            }),
        })
    }

    /// Tells the flow how this device types the profile PIN (once, after `new`).
    pub fn set_pin_input(&self, input: LoginPinInput) {
        self.lock().flow.set_pin_input(match input {
            LoginPinInput::Plain => PinInput::Plain,
            LoginPinInput::AppleTvRemote => PinInput::AppleTvRemote,
            LoginPinInput::AndroidTvRemote => PinInput::AndroidTvRemote,
        });
    }

    /// The state to draw.
    pub fn state(&self) -> LoginFlowState {
        let g = self.lock();
        state_of(&g.flow, &g.translator)
    }

    /// One intent; returns the new state.
    pub fn send(&self, intent: LoginFlowIntent) -> LoginFlowState {
        let mut g = self.lock();
        match &intent {
            LoginFlowIntent::SignedInOk {
                account_key: Some(key),
                ..
            }
            | LoginFlowIntent::PlexConnected {
                account_key: Some(key),
                ..
            } => g.account_key = Some(key.clone()),
            _ => {}
        }
        let effects = g.flow.reduce(event_of(intent));
        let key = g.account_key.clone();
        g.effects
            .extend(effects.into_iter().map(|e| match LoginFlowEffect::from(e) {
                LoginFlowEffect::Done {
                    access_token,
                    user_id,
                    user_name,
                    server_url,
                    kind,
                    ..
                } => LoginFlowEffect::Done {
                    access_token,
                    user_id,
                    user_name,
                    server_url,
                    kind,
                    account_key: key.clone(),
                },
                other => other,
            }));
        let watch = plex_watch(&mut g.flow);
        g.effects.extend(watch);
        state_of(&g.flow, &g.translator)
    }

    /// Layouts with the Quick Connect panel beside "Wer schaut?" and the password (TV, desktop, tablet) switch it on
    /// once; the code then comes in `LoginFlowState.code` on those steps (Jellyfin with Quick Connect on) and the
    /// effects (`StartQuickConnect`, `PollQuickConnect`, `StopQuickConnect`) wait in `take_effects`.
    pub fn set_side_code(&self, on: bool) -> LoginFlowState {
        let mut g = self.lock();
        let effects = g.flow.set_side_code(on);
        g.effects.extend(effects.into_iter().map(Into::into));
        state_of(&g.flow, &g.translator)
    }

    /// A page that draws the question of `LoginFlowState.moved` and answers it with `AnswerMove` switches it on once. Off at
    /// first: a server that answers under another name (`CheckedMoved`) then ends the check on `Unreachable`, with a title
    /// and a line; nothing goes to the new address, and "Andere Adresse" leads back to the typed one.
    pub fn set_move_question(&self, on: bool) -> LoginFlowState {
        let mut g = self.lock();
        g.flow.set_move_question(on);
        state_of(&g.flow, &g.translator)
    }

    /// What the host must run now; empties the list.
    pub fn take_effects(&self) -> Vec<LoginFlowEffect> {
        std::mem::take(&mut self.lock().effects)
    }
}

/// The end of a Plex wait that has just begun, for the host's clock.
fn plex_watch(flow: &mut LoginFlow) -> Option<LoginFlowEffect> {
    flow.take_plex_watch()
        .map(|ticket| LoginFlowEffect::WatchPlexWait {
            ticket,
            seconds: PLEX_WAIT_SECONDS,
        })
}

fn state_of(flow: &LoginFlow, tr: &Translator) -> LoginFlowState {
    let mut s = LoginFlowState {
        step: LoginFlowStep::Welcome,
        entry: entry_out(flow.entry()),
        title: flow.title(tr),
        line: flow.line(tr),
        note: flow.note(tr),
        headers_intro: flow.headers_intro(tr),
        account: flow.account().map(str::to_owned),
        address: String::new(),
        user: String::new(),
        password_length: 0,
        error: None,
        two_factor: false,
        shake: 0,
        working: false,
        server_card: None,
        found: Vec::new(),
        public_users: Vec::new(),
        preselected_user: None,
        user_editable: false,
        wrong_kind: None,
        insecure_host: None,
        certificate: None,
        certificate_host: None,
        code: flow.code_part().map(|c| CodeWaitPart {
            fraction: (c.seconds_left as f64 / QuickConnectDeadline::SECONDS as f64)
                .clamp(0.0, 1.0),
            code: c.code,
            seconds_left: c.seconds_left,
            gave_up: c.gave_up,
            hint: flow.code_hint(tr),
            remaining: flow.code_remaining(tr, c.seconds_left),
            expires_in: swiftly_vm::login_flow::quick_connect_expires_in(tr, c.seconds_left),
            wait_line: flow.code_wait_line(tr, c.seconds_left),
        }),
        quick_connect: flow.offers_code(),
        plex_link: None,
        profiles: Vec::new(),
        servers: Vec::new(),
        pin: flow.pin_part().map(|p| ProfilePinPart {
            filled: p.filled as u32,
            shake: p.shake,
            locked: p.locked,
            wrong: false,
            checking: false,
            hint: String::new(),
        }),
        banner_offline: flow.banner_offline(),
        can_connect: false,
        can_sign_in: false,
        kind: None,
        moved: flow.moved().cloned().map(Into::into),
    };
    match flow.step() {
        Step::Welcome { found, kind } => {
            s.step = LoginFlowStep::Welcome;
            s.found = keyed(
                found,
                |c| c.id.as_str(),
                |c, row_key| ServerCardInfo {
                    row_key,
                    ..c.into()
                },
            );
            s.kind = *kind;
        }
        Step::Address { kind, text } => {
            s.step = LoginFlowStep::Address;
            s.kind = Some(*kind);
            s.can_connect = !text.trim().is_empty() && !flow.banner_offline();
            s.address.clone_from(text);
        }
        Step::Checking { kind, address, .. } => {
            s.step = LoginFlowStep::Checking;
            s.kind = Some(*kind);
            s.address.clone_from(address);
            s.working = true;
        }
        Step::Found { card } => {
            s.step = LoginFlowStep::Found;
            s.address.clone_from(&card.address);
            s.kind = Some(card.kind);
            s.server_card = Some(card.into());
        }
        Step::WrongKind { found, address } => {
            s.step = LoginFlowStep::WrongKind;
            s.kind = Some(flow.kind());
            s.wrong_kind = Some(*found);
            s.address.clone_from(address);
        }
        Step::Insecure { host } => {
            s.step = LoginFlowStep::Insecure;
            s.kind = Some(flow.kind());
            s.insecure_host = Some(host.clone());
        }
        Step::Certificate { cause, address } => {
            s.step = LoginFlowStep::Certificate;
            s.kind = Some(flow.kind());
            s.certificate = Some((*cause).into());
            s.certificate_host = flow.certificate_host();
            s.address.clone_from(address);
        }
        Step::Unreachable { address, cause } => {
            s.step = LoginFlowStep::Unreachable;
            s.kind = Some(flow.kind());
            s.address.clone_from(address);
            // The cause as a sentence (refused or unknown host: "no server reachable at this address").
            s.error =
                Some(swiftly_l10n::error_text::readable_error(tr, cause)).filter(|t| !t.is_empty());
        }
        Step::Who { users, preselected } => {
            s.step = LoginFlowStep::Who;
            s.kind = Some(flow.kind());
            s.server_card = flow.checked_server().map(Into::into);
            s.public_users = keyed(users, |u| u.id.as_str(), who_out);
            s.preselected_user.clone_from(preselected);
        }
        Step::Password {
            user,
            user_editable,
            text,
            error,
            shake,
            working,
        } => {
            s.step = LoginFlowStep::Password;
            s.kind = Some(flow.kind());
            s.server_card = flow.checked_server().map(Into::into);
            s.user.clone_from(user);
            s.user_editable = *user_editable;
            s.password_length = text.expose().chars().count() as u32;
            s.shake = *shake;
            s.working = *working;
            s.can_sign_in = !user.trim().is_empty() && !*working;
            s.two_factor = matches!(error, Some(PasswordProblem::TwoFactor));
            s.error = error.as_ref().map(|e| match e {
                PasswordProblem::Wrong => {
                    tr.t("Das Passwort passt nicht. Groß- und Kleinschreibung zählt.")
                }
                PasswordProblem::TwoFactor => {
                    tr.t("Dein Server verlangt eine Zwei-Faktor-Bestätigung.")
                }
                PasswordProblem::MissingUser => tr.t("Gib noch deinen Benutzernamen ein."),
                PasswordProblem::MissingPassword => tr.t("Gib noch dein Passwort ein."),
                PasswordProblem::Other(text) => text.clone(),
            });
        }
        Step::Code { .. } => {
            s.step = LoginFlowStep::Code;
            // The server chip of the code page names the server.
            s.server_card = flow.checked_server().map(Into::into);
        }
        Step::PlexOpening => s.step = LoginFlowStep::PlexOpening,
        Step::PlexLink(p) => {
            s.step = LoginFlowStep::PlexLink;
            s.plex_link = Some(LoginPlexLink {
                url: p.url.clone(),
                code: p.code.clone(),
                seconds_left: p.seconds_left,
            });
        }
        Step::PlexLoading(_) => s.step = LoginFlowStep::PlexLoading,
        Step::PlexProfiles { profiles } => {
            s.step = LoginFlowStep::PlexProfiles;
            s.profiles = keyed(profiles, |p| p.id.as_str(), profile_out);
        }
        Step::PlexPin {
            profile,
            wrong,
            checking,
        } => {
            s.step = LoginFlowStep::PlexPin;
            s.profiles = vec![profile_out(profile, profile.id.clone())];
            if let Some(p) = &mut s.pin {
                p.wrong = *wrong;
                p.checking = *checking;
                p.hint = flow.pin_hint(tr);
            }
        }
        Step::PlexServers { servers, probing } => {
            s.step = LoginFlowStep::PlexServers;
            s.servers = keyed(servers, |s| s.id.as_str(), server_out);
            for (row, probe) in s.servers.iter_mut().zip(probing.probes()) {
                row.connecting = probe.probing();
                row.unreachable = *probe == ServerProbe::Unreachable;
            }
        }
        Step::PlexFailed(problem) => {
            s.step = LoginFlowStep::PlexFailed;
            s.error = Some(problem.texts(tr).1);
        }
        Step::WelcomeIn { name } => {
            s.step = LoginFlowStep::WelcomeIn;
            s.user.clone_from(name);
        }
        Step::Done => s.step = LoginFlowStep::Done,
        Step::SaveFailed => {
            s.step = LoginFlowStep::SaveFailed;
            s.error = Some(tr.t("Deine Anmeldung ließ sich nicht speichern."));
        }
        Step::SignInAgain {
            user,
            address,
            kind,
        } => {
            s.step = LoginFlowStep::SignInAgain;
            s.user.clone_from(user);
            s.address.clone_from(address);
            s.kind = Some(*kind);
        }
    }
    if s.error.is_none() {
        s.error = flow.code_problem().map(str::to_owned);
    }
    s
}

fn profile_out(p: &PlexProfileChoice, row_key: String) -> LoginPlexProfile {
    LoginPlexProfile {
        id: p.id.clone(),
        name: p.name.clone(),
        image: p.image.clone(),
        protected: p.protected,
        row_key,
    }
}

fn server_out(p: &PlexServerChoice, row_key: String) -> LoginPlexServer {
    LoginPlexServer {
        id: p.id.clone(),
        name: p.name.clone(),
        shared_by: p.shared_by.clone(),
        local: p.local,
        online: p.online,
        row_key,
        connecting: false,
        unreachable: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Arc<LoginFlowModel> {
        LoginFlowModel::new(LoginFlowEntry::FirstRun, "de".into())
    }

    #[test]
    fn the_headers_intro_comes_from_the_catalogue_on_the_address_page_only() {
        for (tag, start) in [
            ("de", "Nur nötig, wenn vor deinem Server"),
            ("en", "Only needed if another service"),
        ] {
            let m = LoginFlowModel::new(LoginFlowEntry::FirstRun, tag.into());
            assert_eq!(m.state().headers_intro, None);
            let s = m.send(LoginFlowIntent::PickKind {
                kind: ServerKind::Jellyfin,
            });
            assert_eq!(s.step, LoginFlowStep::Address);
            let text = s.headers_intro.expect("intro on the address page");
            assert!(text.starts_with(start), "{tag}: {text}");
        }
    }

    #[test]
    fn the_move_question_switch_reaches_the_flow() {
        for asks in [false, true] {
            let m = LoginFlowModel::new(LoginFlowEntry::FirstRun, "de".into());
            m.set_move_question(asks);
            m.send(LoginFlowIntent::PickKind {
                kind: ServerKind::Jellyfin,
            });
            m.send(LoginFlowIntent::EditAddress {
                text: "http://box.test:8096".into(),
            });
            m.send(LoginFlowIntent::Connect);
            let s = m.send(LoginFlowIntent::CheckedMoved {
                mark: 1,
                kind: ServerKind::Jellyfin,
                name: "Home".into(),
                version: None,
                to: "https://tv.other.test".into(),
            });
            assert_eq!(s.moved.is_some(), asks);
            if asks {
                assert_eq!(s.step, LoginFlowStep::Checking);
            } else {
                assert_eq!(s.step, LoginFlowStep::Unreachable);
                assert!(!s.title.is_empty() && s.line.is_some());
                let back = m.send(LoginFlowIntent::OtherAddress);
                assert_eq!(back.address, "http://box.test:8096");
            }
        }
    }

    #[test]
    fn the_side_code_switch_reaches_the_flow_and_asks_for_a_code_at_who() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Jellyfin,
        });
        m.send(LoginFlowIntent::EditAddress {
            text: "jf.example.com".into(),
        });
        m.send(LoginFlowIntent::Connect);
        let mark = m
            .take_effects()
            .into_iter()
            .find_map(|e| match e {
                LoginFlowEffect::CheckAddress { mark, .. } => Some(mark),
                _ => None,
            })
            .expect("a check effect");
        m.send(LoginFlowIntent::CheckedOk {
            mark,
            kind: ServerKind::Jellyfin,
            name: "Home".into(),
            version: None,
        });
        m.send(LoginFlowIntent::UsersLoaded {
            users: ["anna", "ben"]
                .map(|n| WhoUserInfo {
                    id: n.into(),
                    name: n.into(),
                    image: None,
                    passwordless: false,
                    row_key: String::new(),
                })
                .to_vec(),
        });
        m.send(LoginFlowIntent::QuickOffered { offered: true });
        let s = m.set_side_code(true);
        assert!(s.code.is_none());
        m.send(LoginFlowIntent::FoundShown);
        assert!(m.set_side_code(false).quick_connect, "the button");
        assert!(!m.set_side_code(true).quick_connect, "the panel instead");
        let s = m.state();
        assert_eq!(s.step, LoginFlowStep::Who);
        assert!(s.code.is_some(), "the panel is there at Who");
        assert_eq!(s.kind, Some(ServerKind::Jellyfin));
        let code = s.code.as_ref().expect("code part");
        assert!(code.hint.starts_with("Öffne Jellyfin"), "{}", code.hint);
        assert_eq!(code.remaining, "Noch 5:00");
        assert_eq!(code.wait_line, "Warte auf Freigabe · noch 5:00");
        assert!(
            m.take_effects()
                .iter()
                .any(|e| matches!(e, LoginFlowEffect::StartQuickConnect))
        );
    }

    #[test]
    fn the_flow_starts_on_the_welcome_page_without_a_secret_in_the_state() {
        let m = model();
        let s = m.state();
        assert_eq!(s.step, LoginFlowStep::Welcome);
        assert_eq!(s.password_length, 0);
    }

    #[test]
    fn an_address_is_checked_by_an_effect_and_a_wrong_kind_answer_is_shown() {
        let m = model();
        m.take_effects();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Jellyfin,
        });
        m.send(LoginFlowIntent::EditAddress {
            text: "192.168.1.5:8096".into(),
        });
        let s = m.send(LoginFlowIntent::Connect);
        assert_eq!(s.step, LoginFlowStep::Checking);
        let mark = m
            .take_effects()
            .into_iter()
            .find_map(|e| match e {
                LoginFlowEffect::CheckAddress { mark, .. } => Some(mark),
                _ => None,
            })
            .expect("a check effect");
        let s = m.send(LoginFlowIntent::CheckedOk {
            mark,
            kind: ServerKind::Emby,
            name: "Home".into(),
            version: None,
        });
        assert_eq!(s.step, LoginFlowStep::WrongKind);
        assert_eq!(s.wrong_kind, Some(ServerKind::Emby));
        // "Andere Adresse" on that page, the way the shell presses it: back to the address page, the typed text kept.
        let s = m.send(LoginFlowIntent::OtherAddress);
        assert_eq!(s.step, LoginFlowStep::Address);
        assert_eq!(s.kind, Some(ServerKind::Jellyfin));
        assert!(s.address.contains("192.168.1.5:8096"), "{}", s.address);
    }

    #[test]
    fn a_certificate_cause_reaches_the_shell() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Jellyfin,
        });
        m.send(LoginFlowIntent::EditAddress {
            text: "https://media.example.org".into(),
        });
        m.send(LoginFlowIntent::Connect);
        let mark = m
            .take_effects()
            .into_iter()
            .find_map(|e| match e {
                LoginFlowEffect::CheckAddress { mark, .. } => Some(mark),
                _ => None,
            })
            .expect("a check effect");
        let s = m.send(LoginFlowIntent::CheckedFailed {
            mark,
            error: LoginFlowError::Certificate {
                cause: LoginFlowCertificate::Expired,
            },
        });
        assert_eq!(s.step, LoginFlowStep::Certificate);
        assert_eq!(s.certificate, Some(LoginFlowCertificate::Expired));
        assert_eq!(s.kind, Some(ServerKind::Jellyfin));
    }

    #[test]
    fn an_unreachable_server_page_says_why() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Jellyfin,
        });
        m.send(LoginFlowIntent::EditAddress {
            text: "http://nas.example.com".into(),
        });
        m.send(LoginFlowIntent::Connect);
        let mark = m
            .take_effects()
            .into_iter()
            .find_map(|e| match e {
                LoginFlowEffect::CheckAddress { mark, .. } => Some(mark),
                _ => None,
            })
            .expect("a check effect");
        let s = m.send(LoginFlowIntent::CheckedFailed {
            mark,
            error: LoginFlowError::Network { code: -1004 },
        });
        assert_eq!(s.step, LoginFlowStep::Unreachable);
        assert_eq!(s.kind, Some(ServerKind::Jellyfin));
        assert_eq!(
            s.error.as_deref(),
            Some("Unter dieser Adresse ist kein Server erreichbar.")
        );
    }

    #[test]
    fn the_password_never_appears_in_the_state() {
        let m = model();
        let s = m.send(LoginFlowIntent::EditPassword {
            text: "hunter2".into(),
        });
        assert!(!format!("{s:?}").contains("hunter2"));
    }

    #[test]
    fn plex_runs_through_the_intents_and_done_names_the_stored_account() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Plex,
        });
        assert!(
            m.take_effects()
                .iter()
                .any(|e| matches!(e, LoginFlowEffect::StartPlexPin))
        );
        let s = m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Waiting {
                url: Some("https://app.plex.tv/auth".into()),
                code: Some("AB12".into()),
                seconds_left: 300,
            },
        });
        assert_eq!(s.step, LoginFlowStep::PlexLink);
        let s = m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Servers {
                account: Some("paul".into()),
                servers: vec![LoginPlexServer {
                    id: "s".into(),
                    name: "Home".into(),
                    shared_by: None,
                    local: true,
                    online: true,
                    row_key: String::new(),
                    connecting: false,
                    unreachable: false,
                }],
            },
        });
        assert_eq!(s.step, LoginFlowStep::PlexServers);
        m.send(LoginFlowIntent::PlexTapServer { index: 0 });
        assert!(
            m.take_effects()
                .iter()
                .any(|e| matches!(e, LoginFlowEffect::ConnectPlexServer { index: 0 }))
        );
        let s = m.send(LoginFlowIntent::PlexConnected {
            access_token: "tok".into(),
            user_id: "7".into(),
            user_name: "paul".into(),
            server_url: "https://plex.example".into(),
            account_key: Some("plex|7".into()),
        });
        assert_eq!(s.step, LoginFlowStep::WelcomeIn);
        m.send(LoginFlowIntent::Shown);
        let done = m.take_effects();
        assert!(matches!(
            done.as_slice(),
            [LoginFlowEffect::Done { access_token, user_id, kind: ServerKind::Plex, account_key: Some(k), .. }]
                if access_token == "tok" && user_id == "7" && k == "plex|7"
        ));
    }

    #[test]
    fn a_plex_pin_answer_and_a_failure_reach_the_flow() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Plex,
        });
        let s = m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Expired,
        });
        assert_eq!(s.step, LoginFlowStep::PlexFailed);
        let s = m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Profiles {
                account: None,
                profiles: vec![LoginPlexProfile {
                    id: "b".into(),
                    name: "b".into(),
                    image: None,
                    protected: true,
                    row_key: String::new(),
                }],
            },
        });
        assert_eq!(s.step, LoginFlowStep::PlexProfiles);
        m.send(LoginFlowIntent::PlexPickProfile { id: "b".into() });
        for d in ["1", "2", "3", "4"] {
            m.send(LoginFlowIntent::PlexPinDigit { digit: d.into() });
        }
        assert!(m.take_effects().iter().any(
            |e| matches!(e, LoginFlowEffect::CheckPlexPinDigits { digits } if digits == "1234")
        ));
        let s = m.send(LoginFlowIntent::PlexPinAnswered {
            answer: LoginPinAnswer::Wrong,
        });
        assert!(s.pin.is_some_and(|p| p.wrong));
        // The cells empty after the shake, the sentence stays until the next digit.
        let p = m.send(LoginFlowIntent::PlexPinSettled).pin.unwrap();
        assert_eq!(
            (p.filled, p.wrong, p.hint.as_str()),
            (0, true, "Die PIN passt nicht. Versuchs noch mal.")
        );
        let p = m
            .send(LoginFlowIntent::PlexPinDigit { digit: "1".into() })
            .pin
            .unwrap();
        assert_eq!((p.filled, p.wrong), (1, false));
    }

    /// A server that names the same user, profile or server twice: every row has a key of its own, the first keeps the id.
    #[test]
    fn a_repeated_id_gets_a_row_key_of_its_own() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Jellyfin,
        });
        m.send(LoginFlowIntent::EditAddress {
            text: "192.168.0.2".into(),
        });
        m.send(LoginFlowIntent::Connect);
        let mark = m
            .take_effects()
            .into_iter()
            .find_map(|e| match e {
                LoginFlowEffect::CheckAddress { mark, .. } => Some(mark),
                _ => None,
            })
            .expect("a check effect");
        m.send(LoginFlowIntent::CheckedOk {
            mark,
            kind: ServerKind::Jellyfin,
            name: "Home".into(),
            version: None,
        });
        m.send(LoginFlowIntent::UsersLoaded {
            users: ["anna", "ben", "anna"]
                .map(|n| WhoUserInfo {
                    id: n.into(),
                    name: n.into(),
                    image: None,
                    passwordless: false,
                    row_key: String::new(),
                })
                .to_vec(),
        });
        let s = m.send(LoginFlowIntent::FoundShown);
        assert_eq!(s.step, LoginFlowStep::Who);
        let rows = s.public_users.iter().map(|u| (&*u.id, &*u.row_key));
        assert_eq!(
            rows.collect::<Vec<_>>(),
            [("anna", "anna"), ("ben", "ben"), ("anna", "anna#2")]
        );

        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Plex,
        });
        let s = m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Profiles {
                account: None,
                profiles: ["a", "a"]
                    .map(|id| LoginPlexProfile {
                        id: id.into(),
                        name: id.into(),
                        image: None,
                        protected: false,
                        row_key: String::new(),
                    })
                    .into(),
            },
        });
        let keys: Vec<_> = s.profiles.iter().map(|p| &*p.row_key).collect();
        assert_eq!(keys, ["a", "a#2"]);
        let s = m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Servers {
                account: None,
                servers: ["s", "s"]
                    .map(|id| LoginPlexServer {
                        id: id.into(),
                        name: id.into(),
                        shared_by: None,
                        local: true,
                        online: true,
                        row_key: String::new(),
                        connecting: false,
                        unreachable: false,
                    })
                    .into(),
            },
        });
        let keys: Vec<_> = s.servers.iter().map(|p| &*p.row_key).collect();
        assert_eq!(keys, ["s", "s#2"]);
    }

    /// A tapped server row shows that it is tried, then that it did not answer; another tap tries again.
    #[test]
    fn a_plex_server_row_carries_connecting_and_unreachable() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Plex,
        });
        let server = |id: &str| LoginPlexServer {
            id: id.into(),
            name: id.into(),
            shared_by: None,
            local: true,
            online: true,
            row_key: String::new(),
            connecting: false,
            unreachable: false,
        };
        let marks = |s: &LoginFlowState| -> Vec<_> {
            s.servers
                .iter()
                .map(|p| (p.connecting, p.unreachable))
                .collect()
        };
        let s = m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Servers {
                account: None,
                servers: vec![server("a"), server("b")],
            },
        });
        assert_eq!(marks(&s), [(false, false), (false, false)]);
        let s = m.send(LoginFlowIntent::PlexTapServer { index: 1 });
        assert_eq!(marks(&s), [(false, false), (true, false)]);
        let s = m.send(LoginFlowIntent::PlexServerProbed {
            index: 1,
            reachable: false,
        });
        assert_eq!(marks(&s), [(false, false), (false, true)]);
        let s = m.send(LoginFlowIntent::PlexTapServer { index: 1 });
        assert_eq!(marks(&s), [(false, false), (true, false)]);
    }

    /// A Plex account without a server: the page says so in the core's words and has two ways on.
    #[test]
    fn a_plex_account_without_a_server_says_so() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Plex,
        });
        let empty = || LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Servers {
                account: Some("a@b.c".into()),
                servers: Vec::new(),
            },
        };
        let s = m.send(empty());
        assert_eq!(s.step, LoginFlowStep::PlexServers);
        assert!(s.servers.is_empty());
        assert_eq!(s.title, "Kein Server auf diesem Konto");
        assert_eq!(
            s.line.as_deref(),
            Some(
                "Richte Plex Media Server ein oder lass dir einen freigeben. Danach hier noch mal suchen."
            )
        );
        assert_eq!(
            m.send(LoginFlowIntent::PlexSearchAgain).step,
            LoginFlowStep::PlexLoading
        );
        m.send(empty());
        assert_eq!(
            m.send(LoginFlowIntent::PlexOtherAccount).step,
            LoginFlowStep::PlexOpening
        );
    }

    /// A shell whose Plex answer never comes: the wait ends on the problem page, and "try again" asks again.
    #[test]
    fn a_plex_wait_without_an_answer_ends_on_the_problem_page() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Plex,
        });
        m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Waiting {
                url: Some("u".into()),
                code: Some("AB12".into()),
                seconds_left: 300,
            },
        });
        m.send(LoginFlowIntent::PlexAnswered {
            answer: LoginPlexAnswer::Profiles {
                account: None,
                profiles: ["a", "b"]
                    .map(|id| LoginPlexProfile {
                        id: id.into(),
                        name: id.into(),
                        image: None,
                        protected: false,
                        row_key: String::new(),
                    })
                    .into(),
            },
        });
        m.take_effects();
        let s = m.send(LoginFlowIntent::PlexPickProfile { id: "a".into() });
        assert_eq!(s.step, LoginFlowStep::PlexLoading);
        let effects = m.take_effects();
        let [
            LoginFlowEffect::SearchPlexServers,
            LoginFlowEffect::WatchPlexWait { ticket, seconds },
        ] = effects.as_slice()
        else {
            panic!("{} effects", effects.len());
        };
        assert_eq!(*seconds, PLEX_WAIT_SECONDS);
        let s = m.send(LoginFlowIntent::PlexOverdue { ticket: *ticket });
        assert_eq!(s.step, LoginFlowStep::PlexFailed);
        assert!(s.error.is_some_and(|e| !e.is_empty()));
        let s = m.send(LoginFlowIntent::PlexSearchAgain);
        assert_eq!(s.step, LoginFlowStep::PlexLoading);
        assert!(matches!(
            m.take_effects().as_slice(),
            [LoginFlowEffect::SearchPlexServers, LoginFlowEffect::WatchPlexWait { ticket: next, .. }]
                if next != ticket
        ));
    }

    #[test]
    fn a_password_sign_in_hands_the_real_session_and_account_back_in_done() {
        let m = model();
        m.send(LoginFlowIntent::PickKind {
            kind: ServerKind::Emby,
        });
        m.send(LoginFlowIntent::EditAddress {
            text: "https://emby.example".into(),
        });
        m.send(LoginFlowIntent::Connect);
        let mark = m
            .take_effects()
            .into_iter()
            .find_map(|e| match e {
                LoginFlowEffect::CheckAddress { mark, .. } => Some(mark),
                _ => None,
            })
            .expect("a check effect");
        m.send(LoginFlowIntent::CheckedOk {
            mark,
            kind: ServerKind::Emby,
            name: "E".into(),
            version: None,
        });
        m.send(LoginFlowIntent::UsersLoaded { users: Vec::new() });
        let s = m.send(LoginFlowIntent::FoundContinue);
        assert_eq!(s.step, LoginFlowStep::Password);
        m.send(LoginFlowIntent::EditUser {
            text: "anna".into(),
        });
        m.send(LoginFlowIntent::EditPassword { text: "pw".into() });
        m.send(LoginFlowIntent::SignIn);
        assert!(m.take_effects().iter().any(|e| matches!(
            e,
            LoginFlowEffect::Authenticate { kind: ServerKind::Emby, user, .. } if user == "anna"
        )));
        m.send(LoginFlowIntent::SignedInOk {
            access_token: "real".into(),
            user_id: "u1".into(),
            user_name: "anna".into(),
            server_url: "https://emby.example".into(),
            kind: ServerKind::Emby,
            account_key: Some("emby|u1".into()),
        });
        m.send(LoginFlowIntent::Shown);
        assert!(matches!(
            m.take_effects().as_slice(),
            [LoginFlowEffect::Done { access_token, user_id, account_key: Some(k), .. }]
                if access_token == "real" && user_id == "u1" && k == "emby|u1"
        ));
    }

    #[test]
    fn the_offline_banner_follows_the_host() {
        let m = model();
        assert!(
            m.send(LoginFlowIntent::Offline { offline: true })
                .banner_offline
        );
        assert!(
            !m.send(LoginFlowIntent::Offline { offline: false })
                .banner_offline
        );
    }
}

#[cfg(test)]
mod add_account_tests {
    use super::*;

    /// F-270: "Konto hinzufügen" on Plex waits for plex.tv from the first page on, and that wait must have an end.
    #[test]
    fn a_plex_account_added_from_the_profile_asks_for_its_link_and_watches_the_wait() {
        let entry = LoginFlowEntry::AddAccount {
            server: "http://plex.example:32400".into(),
            kind: ServerKind::Plex,
        };
        let flow = LoginFlowModel::new(entry.clone(), "de".into());
        assert_eq!(flow.state().entry, entry);
        assert_eq!(flow.state().step, LoginFlowStep::PlexOpening);
        let effects = flow.take_effects();
        assert!(
            matches!(
                effects.as_slice(),
                [
                    LoginFlowEffect::StartPlexPin,
                    LoginFlowEffect::WatchPlexWait { .. }
                ]
            ),
            "{} effects",
            effects.len()
        );
    }

    /// F-286: "Weiter" on the found card waits for the list of people like the end of its time does.
    #[test]
    fn continue_on_the_found_card_waits_for_the_list() {
        let flow = LoginFlowModel::new(
            LoginFlowEntry::AddAccount {
                server: "http://one.example:8096".into(),
                kind: ServerKind::Emby,
            },
            "de".into(),
        );
        flow.send(LoginFlowIntent::CheckedOk {
            mark: 1,
            kind: ServerKind::Emby,
            name: "Kino".into(),
            version: None,
        });
        let s = flow.send(LoginFlowIntent::FoundContinue);
        assert_eq!(s.step, LoginFlowStep::Found);
        let s = flow.send(LoginFlowIntent::UsersLoaded { users: Vec::new() });
        assert_eq!(s.step, LoginFlowStep::Password);
    }
}
