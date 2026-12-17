//! The sign-in flow of every server kind as ONE state machine (`CORE-PLAN` 3.3): welcome, address,
//! check, user, password, Quick Connect and the Plex steps are all [`Step`]s, every transition
//! lives in [`LoginFlow::reduce`]. The flow does no network call: it asks for them with
//! [`Effect`]s and the host answers with [`Event`]s. Texts are not in here, only what the screen
//! shows; secrets (the password) are wrapped in [`Secret`], which never prints its value.

use crate::code_wait::{CodeEffect, CodeEvent, CodeWait, PollAnswer, WaitState};
use crate::insecure::insecure_host;
use crate::plex_sign_in::{
    Placeholder, PlexAnswer, PlexPinPrompt, PlexProfileChoice, PlexServerChoice, PlexSignInProblem,
};
use crate::profile_pin::{PinAnswer, PinEffect, PinEvent, ProfilePin};
use crate::server_probe::{ProbeBoard, ProbeEvent};
use swiftly_jellyfin::{
    LoginCode, PublicUser, QuickConnectDeadline, ServerKind, Session, normalize_server_url_string,
    reversed_server_url_string,
};
use swiftly_l10n::{Arg, Locale, Translator, error_text::readable_error};
use swiftly_net::{CertificateReason, ErrorKind, InsecureChoice, SchemeFallback, scheme_fallback};
use swiftly_plex::PlexError;

/// A value that never shows up in `Debug` output or a log line.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secret(String);

impl Secret {
    /// Wraps a value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    /// The value, for the one place that sends it.
    pub fn expose(&self) -> &str {
        &self.0
    }
    /// Nothing typed.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() {
            "Secret(empty)"
        } else {
            "Secret(***)"
        })
    }
}

/// How the flow was opened; the shell draws the header from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// First start: welcome with the app icon.
    FirstRun,
    /// "Add server": welcome without the icon.
    AddServer,
    /// "Add account" on a known server: starts at "who".
    AddAccount {
        /// The server address.
        server: String,
    },
    /// The token of a stored account is gone: sign in again.
    SignInAgain {
        /// The account's user name.
        user: String,
        /// The server address.
        address: String,
        /// The server kind.
        kind: ServerKind,
    },
}

/// A server as a card (found on the network, remembered, or just checked).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerCard {
    /// Stable id.
    pub id: String,
    /// The name the server gave itself.
    pub name: String,
    /// The address.
    pub address: String,
    /// Jellyfin, Emby or Plex.
    pub kind: ServerKind,
    /// The server version.
    pub version: Option<String>,
}

/// What a check of an address found out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedServer {
    /// What kind of server answers.
    pub kind: ServerKind,
    /// Its name.
    pub name: String,
    /// Its version.
    pub version: Option<String>,
}

/// A user in the "who" row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhoUser {
    /// User id.
    pub id: String,
    /// User name.
    pub name: String,
    /// Tag of the picture.
    pub image: Option<String>,
    /// The account has no password: tapping the avatar signs in at once.
    pub passwordless: bool,
}

impl From<PublicUser> for WhoUser {
    fn from(user: PublicUser) -> Self {
        Self {
            id: user.id,
            name: user.name,
            image: user.image_mark,
            passwordless: false,
        }
    }
}

/// Why the password step shows a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordProblem {
    /// 401: name or password wrong.
    Wrong,
    /// The server wants a second factor.
    TwoFactor,
    /// The tap came with an empty name field: the hint asks for it.
    MissingUser,
    /// The tap came with an empty password field: the hint asks for it.
    MissingPassword,
    /// Anything else, with the sentence.
    Other(String),
}

/// The title and the sentence of a certificate problem (catalogue keys).
fn certificate_texts(cause: CertificateReason) -> (&'static str, &'static str) {
    match cause {
        CertificateReason::NotTrusted => (
            // l10n:keep (catalogue keys: the caller translates title and sentence)
            "Unbekanntes Zertifikat",
            "Dem Zertifikat des Servers wird nicht vertraut. Meist ist es selbst erstellt. Nimm im WLAN die http-Adresse oder gib dem Server ein echtes Zertifikat, etwa von Let’s Encrypt.",
        ),
        CertificateReason::Expired => (
            // l10n:keep (catalogue keys: the caller translates title and sentence)
            "Zertifikat abgelaufen",
            "Das Zertifikat des Servers ist abgelaufen. Erneuere es auf dem Server, dann geht es wieder.",
        ),
        CertificateReason::AppliesNotYet => (
            // l10n:keep (catalogue keys: the caller translates title and sentence)
            "Zertifikat gilt noch nicht",
            "Das Zertifikat des Servers gilt noch nicht. Prüf die Uhrzeit auf dem Server und auf deinem Gerät.",
        ),
        CertificateReason::OtherAddress => (
            // l10n:keep (catalogue keys: the caller translates title and sentence)
            "Zertifikat passt nicht",
            "Das Zertifikat des Servers gehört zu einer anderen Adresse. Nimm die Adresse, für die es ausgestellt ist.",
        ),
        CertificateReason::Otherwise => (
            // l10n:keep (catalogue keys: the caller translates title and sentence)
            "Zertifikat nicht akzeptiert",
            "Die sichere Verbindung zum Server kommt nicht zustande. Nimm im WLAN die http-Adresse oder prüf das Zertifikat auf dem Server.",
        ),
    }
}

/// The host of an address as typed or normalised ("jf.example.com", "https://jf.example.com:8920/x"); the address
/// itself when no host can be read.
fn server_host(address: &str) -> String {
    let text = address.trim();
    insecure_host(text)
        .or_else(|| insecure_host(&format!("https://{text}")))
        .unwrap_or_else(|| text.to_owned())
}

/// Seconds as "4:32" (negative counts as 0).
fn mm_ss(seconds: i64) -> String {
    let s = seconds.max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

/// "Läuft ab in 4:59": the line under a Quick Connect code (every shell shows exactly this).
pub fn quick_connect_expires_in(tr: &Translator, seconds_left: i64) -> String {
    let s = seconds_left.max(0);
    tr.t_args(
        "Läuft ab in %lld:%@",
        &[Arg::Int(s / 60), Arg::Str(format!("{:02}", s % 60))],
    )
}

/// What the device offers for typing the profile PIN; decides the idle hint under the dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PinInput {
    /// Touch or keyboard device: no idle hint.
    #[default]
    Plain,
    /// Apple TV remote: OK opens the number pad.
    AppleTvRemote,
    /// Android TV remote or a keyboard: digits go in directly.
    AndroidTvRemote,
}

/// The product name of a kind, as the pages name it.
fn kind_name(kind: ServerKind) -> &'static str {
    match kind {
        ServerKind::Jellyfin => "Jellyfin",
        ServerKind::Emby => "Emby",
        ServerKind::Plex => "Plex",
        ServerKind::Swiftly => "Swiftly",
    }
}

/// Where the sign-in stands (`CORE-PLAN` 3.3).
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// First page: found servers, accounts that need a sign-in, the three kinds.
    Welcome {
        /// Servers found on the network.
        found: Vec<ServerCard>,
        /// Accounts whose token is gone: (user, address, kind).
        needs_sign_in: Vec<(String, String, ServerKind)>,
        /// The kind the user already chose.
        kind: Option<ServerKind>,
    },
    /// Typing the address.
    Address {
        /// The kind.
        kind: ServerKind,
        /// The text.
        text: String,
    },
    /// An address is being checked.
    Checking {
        /// The kind that is expected.
        kind: ServerKind,
        /// The address asked.
        address: String,
        /// Number of this check; older answers are dropped.
        mark: u64,
    },
    /// The server answered and is shown for a moment.
    Found {
        /// The server.
        card: ServerCard,
    },
    /// Another kind of server answers at that address.
    WrongKind {
        /// What is there.
        found: ServerKind,
        /// The address.
        address: String,
    },
    /// https did not answer, the host is not local: ask before http.
    Insecure {
        /// The host the question is about.
        host: String,
    },
    /// The certificate did not pass; never goes on over http.
    Certificate {
        /// The cause.
        cause: CertificateReason,
        /// The address.
        address: String,
    },
    /// Nothing answered.
    Unreachable {
        /// What failed.
        cause: ErrorKind,
        /// The address.
        address: String,
    },
    /// Who is signing in.
    Who {
        /// The users the server lists.
        users: Vec<WhoUser>,
        /// A user that is preselected.
        preselected: Option<String>,
    },
    /// Name and password.
    Password {
        /// The user name.
        user: String,
        /// The name field may be edited (no list, or "other user").
        user_editable: bool,
        /// The password.
        text: Secret,
        /// The sentence under the field.
        error: Option<PasswordProblem>,
        /// Grows with every wrong password, so the shell shakes again.
        shake: u32,
        /// A sign-in call runs.
        working: bool,
    },
    /// Jellyfin Quick Connect.
    Code {
        /// The code to type on the other device; `None` while it is fetched.
        code: Option<String>,
        /// Seconds left for the ring.
        seconds_left: i64,
    },
    /// Plex: the code or browser page is being fetched.
    PlexOpening,
    /// Plex: waiting for the browser.
    PlexLink(PlexPinPrompt),
    /// Plex: profiles or servers on their way.
    PlexLoading(Placeholder),
    /// Plex Home: who is watching.
    PlexProfiles {
        /// The people.
        profiles: Vec<PlexProfileChoice>,
    },
    /// Plex: the profile is protected.
    PlexPin {
        /// The profile.
        profile: PlexProfileChoice,
        /// The last PIN was wrong.
        wrong: bool,
        /// A check runs.
        checking: bool,
    },
    /// Plex: the servers of the account.
    PlexServers {
        /// The servers; empty = "Kein Server auf diesem Konto".
        servers: Vec<PlexServerChoice>,
        /// One server probes at a time.
        probing: ProbeBoard,
    },
    /// Plex: the flow ended with a problem.
    PlexFailed(PlexSignInProblem),
    /// Signed in; shown for a moment.
    WelcomeIn {
        /// The user's name.
        name: String,
    },
    /// Finished; the session was handed to the host.
    Done,
    /// The host could not store the account it was handed; "Try again" hands it over once more.
    SaveFailed,
    /// A stored account needs its sign-in again.
    SignInAgain {
        /// The user.
        user: String,
        /// The server address.
        address: String,
        /// The kind.
        kind: ServerKind,
    },
}

impl Step {
    /// A stable name for tables and logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Welcome { .. } => "Welcome",
            Self::Address { .. } => "Address",
            Self::Checking { .. } => "Checking",
            Self::Found { .. } => "Found",
            Self::WrongKind { .. } => "WrongKind",
            Self::Insecure { .. } => "Insecure",
            Self::Certificate { .. } => "Certificate",
            Self::Unreachable { .. } => "Unreachable",
            Self::Who { .. } => "Who",
            Self::Password { .. } => "Password",
            // l10n:keep (screen name, not text)
            Self::Code { .. } => "Code",
            Self::PlexOpening => "PlexOpening",
            Self::PlexLink(_) => "PlexLink",
            Self::PlexLoading(_) => "PlexLoading",
            Self::PlexProfiles { .. } => "PlexProfiles",
            Self::PlexPin { .. } => "PlexPin",
            Self::PlexServers { .. } => "PlexServers",
            Self::PlexFailed(_) => "PlexFailed",
            Self::WelcomeIn { .. } => "WelcomeIn",
            Self::Done => "Done",
            Self::SaveFailed => "SaveFailed",
            Self::SignInAgain { .. } => "SignInAgain",
        }
    }
}

/// What the host tells the flow.
#[derive(Debug, Clone)]
pub enum Event {
    /// A kind was picked on the welcome page.
    PickKind(ServerKind),
    /// A found or remembered server was tapped.
    PickFound(ServerCard),
    /// An account that needs a sign-in was tapped.
    PickNeedsSignIn {
        /// The user.
        user: String,
        /// The address.
        address: String,
        /// The kind.
        kind: ServerKind,
    },
    /// Discovery found these.
    Discovered(Vec<ServerCard>),
    /// The address field changed.
    EditAddress(String),
    /// "Connect".
    Connect,
    /// "Header hinzufügen": a new empty row under "Erweitert".
    AddHeader,
    /// A header row changed.
    EditHeader {
        /// The row.
        index: usize,
        /// The header name.
        name: String,
        /// The header value.
        value: String,
    },
    /// "Header entfernen".
    RemoveHeader(usize),
    /// The answer of [`Effect::CheckAddress`].
    Checked {
        /// The number of the check.
        mark: u64,
        /// What came back.
        result: Result<CheckedServer, ErrorKind>,
    },
    /// The 600 ms of the found card are over.
    FoundShown,
    /// "Cancel" while checking.
    Cancel,
    /// Use the other kind (after `WrongKind`).
    SwitchKind,
    /// The answer to the insecure question.
    Answer(bool),
    /// "Try again" (certificate, unreachable, a save that failed).
    Retry,
    /// The host could not store the account of [`Effect::Done`] (the Keychain did not hold it).
    AdoptFailed,
    /// "Other address".
    OtherAddress,
    /// The users of the server.
    UsersLoaded(Vec<WhoUser>),
    /// The server offers Quick Connect.
    QuickOffered(bool),
    /// An avatar was tapped.
    PickUser(String),
    /// "Other user".
    OtherUser,
    /// The name field changed.
    EditUser(String),
    /// The password field changed.
    EditPassword(Secret),
    /// "Sign in".
    SignIn,
    /// The answer of [`Effect::Authenticate`] or the Quick Connect sign-in.
    SignedIn(Result<Session, ErrorKind>),
    /// "Use Quick Connect".
    UseQuickConnect,
    /// The answer of [`Effect::StartQuickConnect`].
    CodeStarted(Result<LoginCode, ErrorKind>),
    /// Seconds left of the code.
    CodeRest(i64),
    /// The code was approved elsewhere.
    CodeApproved(LoginCode),
    /// The code ran out.
    CodeExpired,
    /// The host's clock moved (about once a second). Drives the code wait: the ring, the next poll, the
    /// expiry. Seconds on any steady clock.
    CodeTick(f64),
    /// The answer to [`Effect::PollQuickConnect`].
    CodePolled {
        /// The ticket the poll went out with; an answer with an old one is dropped.
        ticket: u32,
        /// What the server said.
        answer: PollAnswer,
    },
    /// A digit key of the profile PIN.
    PlexPinDigit(char),
    /// Delete key of the profile PIN.
    PlexPinDelete,
    /// The answer to [`Effect::CheckPlexPinDigits`].
    PlexPinAnswered(PinAnswer),
    /// The 400 ms after a wrong PIN are over.
    PlexPinSettled,
    /// Too many failed polls.
    CodeGaveUp,
    /// An answer of the Plex run.
    Plex(PlexAnswer),
    /// The Plex run failed.
    PlexFailed {
        /// What failed.
        error: PlexError,
        /// The sentence for anything without its own case.
        readable: String,
    },
    /// A Plex profile was tapped (id).
    PlexPickProfile(String),
    /// The PIN was entered and goes to be checked.
    PlexSubmitPin,
    /// The answer to the PIN check.
    PlexPinChecked {
        /// The PIN was wrong or refused.
        wrong: bool,
        /// There was a PIN to check (else: refused profile).
        had_pin: bool,
        /// The sentence if the profile was refused.
        refused: String,
    },
    /// A Plex server row was tapped (index).
    PlexTapServer(usize),
    /// The answer of the server probe.
    PlexServerProbed {
        /// The row.
        index: usize,
        /// It answered.
        reachable: bool,
    },
    /// "Other account" on the Plex page.
    PlexOtherAccount,
    /// "Search again" in the empty server list.
    PlexSearchAgain,
    /// Plex signed in and connected a server; the session goes out with `Effect::Done` after the welcome.
    PlexSignedIn(Session),
    /// "Sign in again" was tapped for a stored account.
    Continue,
    /// The welcome animation is over.
    Shown,
    /// The device is (not) online.
    Offline(bool),
    /// One step back.
    Back,
}

/// What the host runs.
#[derive(Debug, Clone)]
pub enum Effect {
    /// Ask the server who it is; answer with [`Event::Checked`].
    CheckAddress {
        /// The check number.
        mark: u64,
        /// The address.
        url: String,
        /// The kind expected.
        kind: ServerKind,
        /// The headers typed under "Erweitert" (blank names left out), sent to this server only.
        headers: Vec<(String, String)>,
    },
    /// Remember that this host may be used over http.
    StoreInsecure {
        /// The host.
        host: String,
    },
    /// Sign in with name and password (empty password for a passwordless user).
    Authenticate {
        /// The address.
        url: String,
        /// The user.
        user: String,
        /// The password.
        password: Secret,
        /// The server kind (Jellyfin or Emby), so the host needs no state of its own.
        kind: ServerKind,
    },
    /// Ask for a Quick Connect code.
    StartQuickConnect,
    /// Sign in with an approved code.
    SignInWithQuickConnect(LoginCode),
    /// Ask whether the code is approved; answer with [`Event::CodePolled`] and this ticket.
    PollQuickConnect {
        /// The ticket of this poll.
        ticket: u32,
        /// The code to ask about.
        code: LoginCode,
    },
    /// Stop asking (and drop a code request in flight): the user left the code.
    StopQuickConnect,
    /// Start the Plex PIN run.
    StartPlexPin,
    /// Fetch the Plex server list again.
    SearchPlexServers,
    /// Check the PIN of the open profile.
    CheckPlexPin,
    /// Check these four digits as the PIN of the open profile; answer with [`Event::PlexPinAnswered`].
    CheckPlexPinDigits(Secret),
    /// Probe and connect the Plex server in that row.
    ConnectPlexServer {
        /// The row.
        index: usize,
    },
    /// Signed in; the host adopts the session.
    Done(Session),
}

/// The sign-in flow.
#[derive(Debug, Clone)]
pub struct LoginFlow {
    step: Step,
    entry: Entry,
    trail: Vec<Step>,
    banner_offline: bool,
    checks: u64,
    explicit_scheme: bool,
    tried_reverse: bool,
    allowed_hosts: Vec<String>,
    pending_http: Option<String>,
    users: Vec<WhoUser>,
    quick_offered: bool,
    preset_user: Option<String>,
    address: String,
    /// The server the last check found, kept for the pages after it (who, password).
    checked_server: Option<ServerCard>,
    /// The rows under "Erweitert" (name, value); blank names are not sent.
    headers: Vec<(String, String)>,
    kind: ServerKind,
    session: Option<Session>,
    account: Option<String>,
    last_profiles: Option<Vec<PlexProfileChoice>>,
    found_cards: Vec<ServerCard>,
    locale: Locale,
    side_code: bool,
    code_wait: CodeWait,
    code_login: Option<LoginCode>,
    code_asked: bool,
    code_driven: bool,
    code_gave_up: bool,
    /// The sentence for the last failed Quick Connect start (the shell shows it under the page it lands on).
    code_problem: Option<String>,
    clock: f64,
    /// The host has sent its clock at least once; without it a new code waits for the first tick to start its 5 minutes.
    clock_known: bool,
    /// A code arrived while no clock was known: its wait starts at the next tick.
    code_unanchored: bool,
    pin: ProfilePin,
    pin_input: PinInput,
}

/// What the code on screen shows: on the phone the code page, on TV the field beside the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodePart {
    /// The code; `None` while a new one is fetched.
    pub code: Option<String>,
    /// Seconds left for the ring.
    pub seconds_left: i64,
    /// The polls failed too often: show the button for a new code.
    pub gave_up: bool,
}

/// What the profile PIN shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinPart {
    /// Dots that are on.
    pub filled: usize,
    /// Grows with every wrong PIN, so the shell shakes again.
    pub shake: u32,
    /// The server's lockout sentence.
    pub locked: Option<String>,
}

fn url_of(text: &str) -> String {
    normalize_server_url_string(text).unwrap_or_else(|| text.to_owned())
}

impl LoginFlow {
    /// Opens the flow in German texts; the first effects (an account's address check) come with it.
    pub fn start(entry: Entry) -> (Self, Vec<Effect>) {
        Self::start_in(entry, Locale::parse("de"))
    }

    /// Opens the flow with the app language.
    pub fn start_in(entry: Entry, locale: Locale) -> (Self, Vec<Effect>) {
        let mut flow = Self {
            step: Step::Welcome {
                found: Vec::new(),
                needs_sign_in: Vec::new(),
                kind: None,
            },
            entry: entry.clone(),
            trail: Vec::new(),
            banner_offline: false,
            checks: 0,
            explicit_scheme: false,
            tried_reverse: false,
            allowed_hosts: Vec::new(),
            pending_http: None,
            users: Vec::new(),
            quick_offered: false,
            preset_user: None,
            address: String::new(),
            checked_server: None,
            headers: Vec::new(),
            kind: ServerKind::Jellyfin,
            session: None,
            account: None,
            last_profiles: None,
            found_cards: Vec::new(),
            locale,
            side_code: false,
            code_wait: CodeWait::new(QuickConnectDeadline::TICK as f64),
            code_login: None,
            code_asked: false,
            code_driven: false,
            code_gave_up: false,
            code_problem: None,
            clock: 0.0,
            clock_known: false,
            code_unanchored: false,
            pin: ProfilePin::new(),
            pin_input: PinInput::Plain,
        };
        let mut effects = Vec::new();
        match entry {
            Entry::FirstRun | Entry::AddServer => {}
            Entry::AddAccount { server } => {
                effects = flow.check(ServerKind::Jellyfin, &server, true);
            }
            Entry::SignInAgain {
                user,
                address,
                kind,
            } => {
                flow.step = Step::SignInAgain {
                    user,
                    address,
                    kind,
                };
            }
        }
        (flow, effects)
    }

    /// Hosts that were allowed over http earlier (read from the settings by the host).
    pub fn allow_http_hosts(&mut self, hosts: impl IntoIterator<Item = String>) {
        self.allowed_hosts.extend(hosts);
    }

    /// The step on screen.
    pub fn step(&self) -> &Step {
        &self.step
    }

    /// The device is offline: the step stays, a banner shows.
    pub fn banner_offline(&self) -> bool {
        self.banner_offline
    }

    /// How the flow was opened.
    pub fn entry(&self) -> &Entry {
        &self.entry
    }

    /// The server kind the flow is about (chosen on the welcome page, or the one of the address checked last).
    pub fn kind(&self) -> ServerKind {
        self.kind
    }

    /// The title above the page (catalogue keys only).
    pub fn title(&self, tr: &Translator) -> String {
        match &self.step {
            Step::Welcome { .. } if self.entry == Entry::AddServer => tr.t("Server hinzufügen"),
            Step::Welcome { .. } => tr.t("Welchen Server hast du?"),
            Step::Address { .. } => tr.t("Wo steht dein Server?"),
            Step::Checking { .. } => tr.t("Server wird geprüft"),
            Step::Found { .. } => tr.t("Server gefunden"),
            Step::WrongKind { found, .. } => tr.t(match found {
                ServerKind::Jellyfin => "Dein Server nutzt Jellyfin",
                ServerKind::Swiftly => "Dein Server nutzt Swiftly",
                ServerKind::Emby => "Dein Server nutzt Emby",
                ServerKind::Plex => "Dein Server nutzt Plex",
            }),
            Step::Insecure { .. } => tr.t("Verbindung ist nicht verschlüsselt"),
            Step::Certificate { cause, .. } => tr.t(certificate_texts(*cause).0),
            // The server answered, with an error status: that is not "unreachable".
            Step::Unreachable {
                cause: ErrorKind::Http { .. },
                ..
            } => tr.t("Der Server hat die Anfrage abgelehnt"),
            Step::Unreachable { .. } => tr.t("Server ist nicht erreichbar"),
            Step::Who { .. } if matches!(self.entry, Entry::AddAccount { .. }) => {
                tr.t("Wer kommt dazu?")
            }
            Step::Who { .. } => tr.t("Wer schaut?"),
            Step::Password {
                user,
                user_editable: false,
                ..
            } if !user.is_empty() => user.clone(),
            Step::Password { .. } | Step::SignInAgain { .. } | Step::SaveFailed => tr.t("Anmelden"),
            Step::Code { .. } => tr.t("Dein Code"),
            Step::PlexOpening | Step::PlexLink(_) => tr.t("Bei Plex anmelden"),
            Step::PlexFailed(problem) => problem.texts(tr).0,
            Step::PlexLoading(Placeholder::Profiles) | Step::PlexProfiles { .. } => {
                tr.t("Wer schaut?")
            }
            Step::PlexLoading(Placeholder::Servers) | Step::PlexServers { .. } => {
                tr.t("Welcher Server?")
            }
            Step::PlexPin { profile, .. } => profile.name.clone(),
            Step::WelcomeIn { name } => tr.t_args("Hallo, %@", &[Arg::Str(name.clone())]),
            Step::Done => String::new(),
        }
    }

    /// The sentence under the title: what the page asks for or why it stopped (catalogue keys only).
    pub fn line(&self, tr: &Translator) -> Option<String> {
        match &self.step {
            Step::Welcome { .. } if self.entry == Entry::AddServer => {
                Some(tr.t("Deine anderen Server bleiben angemeldet."))
            }
            Step::WrongKind { found, .. } => {
                let chose = kind_name(self.kind);
                Some(match found {
                    ServerKind::Plex => tr.t_args(
                        "Du hast %1$@ gewählt, unter dieser Adresse läuft aber Plex. Bei Plex meldest du dich mit deinem Plex-Konto an.",
                        &[Arg::Str(chose.into())],
                    ),
                    other => tr.t_args(
                        "Du hast %1$@ gewählt, unter dieser Adresse läuft aber %2$@. Du meldest dich dort genauso mit Name und Passwort an.",
                        &[Arg::Str(chose.into()), Arg::Str(kind_name(*other).into())],
                    ),
                })
            }
            Step::Insecure { host } => Some(tr.t_args(
                "%@ nutzt nur http. Dein Passwort geht dann ungeschützt durchs Netz.",
                &[Arg::Str(host.clone())],
            )),
            Step::Certificate { cause, .. } => Some(tr.t(certificate_texts(*cause).1)),
            Step::Unreachable { cause: ErrorKind::Http { status, .. }, .. } => Some(tr.t_args(
                "Er antwortet mit Fehler %@. Prüf die Adresse oder versuch es später noch mal.",
                &[Arg::Str(status.to_string())],
            )),
            Step::Unreachable { .. } => Some(tr.t(
                "Unter dieser Adresse antwortet gerade nichts. Prüf, ob der Server an ist und ob dein Gerät im selben Netz ist.",
            )),
            Step::Code { .. } => Some(tr.t(
                "Öffne Jellyfin auf einem anderen Gerät und gib ihn unter Profil › Quick Connect ein.",
            )),
            Step::PlexLink(p) if p.code.is_some() => {
                Some(tr.t("Oder gib ihn am Laptop auf plex.tv/link ein."))
            }
            Step::PlexFailed(problem) => Some(problem.texts(tr).1),
            Step::PlexPin { .. } => Some(tr.t("PIN eingeben")),
            _ => None,
        }
    }

    /// The small quiet text of the page: the wait state or the promise about the password.
    pub fn note(&self, tr: &Translator) -> Option<String> {
        match &self.step {
            Step::Code { code, .. } => Some(tr.t(if code.is_some() {
                "Warte auf Freigabe"
            } else {
                "Code wird geholt"
            })),
            Step::PlexOpening | Step::PlexLink(_) => Some(tr.t("Dein Passwort sieht Swiftly nie.")),
            // Which server the certificate belongs to, so the card never leaves the person guessing.
            Step::Certificate { address, .. } => {
                Some(tr.t_args("Zertifikat von %@", &[Arg::Str(server_host(address))]))
            }
            _ => None,
        }
    }

    /// The intro above the "Erweitert" header rows on the address page (the sign-in wording; Settings has its own).
    pub fn headers_intro(&self, tr: &Translator) -> Option<String> {
        matches!(self.step, Step::Address { .. }).then(|| {
            tr.t("Nur nötig, wenn vor deinem Server noch ein Dienst sitzt, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse.")
        })
    }

    /// The server the last check found (name, address), for the chip on the pages after the check.
    pub fn checked_server(&self) -> Option<&ServerCard> {
        self.checked_server.as_ref()
    }

    /// The host of the server whose certificate did not pass; `None` on every other step.
    pub fn certificate_host(&self) -> Option<String> {
        match &self.step {
            Step::Certificate { address, .. } => Some(server_host(address)),
            _ => None,
        }
    }

    /// The Plex account whose profiles or servers are shown (the design's kind capsule).
    pub fn account(&self) -> Option<&str> {
        self.account.as_deref()
    }

    /// The sentence for a failed call; none for a cancelled one.
    fn problem_text(&self, error: &ErrorKind) -> Option<String> {
        let text = match error {
            // Jellyfin answers 401 when Quick Connect is switched off; no password is involved.
            ErrorKind::Http {
                status: 401 | 403, ..
            } => self.text_of(&ErrorKind::Transport(
                swiftly_net::TransportReason::QuickConnectDisabled,
            )),
            other => self.text_of(other),
        };
        (!text.is_empty()).then_some(text)
    }

    fn text_of(&self, error: &ErrorKind) -> String {
        readable_error(&Translator::new(self.locale.clone()), error)
    }

    /// Moves forward; the step left is remembered when the arrow can return to it.
    fn go(&mut self, next: Step) {
        let left = std::mem::replace(&mut self.step, next);
        let keep = match &left {
            Step::Welcome { .. }
            | Step::Address { .. }
            | Step::Who { .. }
            | Step::Password { .. } => true,
            Step::PlexProfiles { profiles } => profiles.len() > 1,
            _ => false,
        };
        if keep {
            self.trail.push(left);
        }
    }

    fn back(&mut self) {
        if matches!(self.step, Step::Checking { .. }) {
            self.checks += 1;
        }
        // A failed save is no dead end: back leaves the sign-in that could not be kept and starts over at the server
        // choice. The steps between (code, password) belong to the
        // sign-in that is dropped, so they are not walked back one by one.
        if matches!(self.step, Step::SaveFailed) {
            // The trail was cleared when the sign-in went through, so this opens the flow afresh, keeping the servers found.
            let (mut fresh, _) = Self::start_in(self.entry.clone(), self.locale.clone());
            fresh.found_cards = self.found_cards.clone();
            if let Step::Welcome { found, .. } = &mut fresh.step {
                *found = fresh.found_cards.clone();
            }
            *self = fresh;
            return;
        }
        if matches!(self.step, Step::WelcomeIn { .. } | Step::Done) {
            return;
        }
        if let Some(mut earlier) = self.trail.pop() {
            if let Step::Welcome { found, .. } = &mut earlier {
                *found = self.found_cards.clone();
            }
            self.step = earlier;
        }
    }

    fn check(&mut self, kind: ServerKind, address: &str, explicit: bool) -> Vec<Effect> {
        let url = url_of(address);
        self.kind = kind;
        self.address = url.clone();
        self.explicit_scheme = explicit;
        self.tried_reverse = false;
        self.pending_http = None;
        self.begin_check(kind, url)
    }

    /// The header rows that are sent: a row with a blank name is only a place to type.
    fn sent_headers(&self) -> Vec<(String, String)> {
        self.headers
            .iter()
            .filter(|(n, _)| !n.trim().is_empty())
            .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
            .collect()
    }

    /// The rows under "Erweitert" as typed (including empty ones).
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    fn begin_check(&mut self, kind: ServerKind, url: String) -> Vec<Effect> {
        self.checks += 1;
        let mark = self.checks;
        self.go(Step::Checking {
            kind,
            address: url.clone(),
            mark,
        });
        let headers = self.sent_headers();
        vec![Effect::CheckAddress {
            mark,
            url,
            kind,
            headers,
        }]
    }

    fn password_step(user: String, editable: bool) -> Step {
        Step::Password {
            user,
            user_editable: editable,
            text: Secret::default(),
            error: None,
            shake: 0,
            working: false,
        }
    }

    fn return_to_address(&mut self) {
        let mut found = None;
        while let Some(step) = self.trail.pop() {
            if matches!(step, Step::Address { .. }) {
                found = Some(step);
                break;
            }
        }
        self.step = found.unwrap_or(Step::Address {
            kind: self.kind,
            text: self.address.clone(),
        });
    }

    /// Layouts with the code panel beside "Who" and the password (TV, desktop, tablet): no page of its own, no key
    /// to press. The panel exists only while the server offers Quick Connect (Jellyfin). Returns the effects the
    /// switch causes (a code asked for when the flow already stands on one of those steps, a stop when it is off).
    pub fn set_side_code(&mut self, on: bool) -> Vec<Effect> {
        self.side_code = on;
        let mut effects = Vec::new();
        self.settle_code(&mut effects);
        effects
    }

    /// The side panel is on screen: asked for by the layout, offered by the server, on one of its steps.
    fn side_active(&self) -> bool {
        self.side_code
            && self.quick_offered
            && self.kind.is_jellyfin_wire()
            && matches!(self.step, Step::Who { .. } | Step::Password { .. })
    }

    fn code_active(&self) -> bool {
        matches!(self.step, Step::Code { .. }) || self.side_active()
    }

    /// The code on screen, if this step has one.
    pub fn code_part(&self) -> Option<CodePart> {
        if !self.code_active() {
            return None;
        }
        Some(match &self.step {
            Step::Code { code, seconds_left } => CodePart {
                code: code.clone(),
                seconds_left: *seconds_left,
                gave_up: self.code_gave_up,
            },
            _ => CodePart {
                code: self.code_wait.code().map(str::to_owned),
                seconds_left: if self.code_wait.is_waiting() {
                    self.code_wait.seconds_left(self.clock)
                } else {
                    QuickConnectDeadline::SECONDS as i64
                },
                gave_up: self.code_gave_up,
            },
        })
    }

    /// Why the last Quick Connect start failed, by its HTTP or network kind; cleared when a code is asked for again.
    pub fn code_problem(&self) -> Option<&str> {
        self.code_problem.as_deref()
    }

    /// The sentence that tells where to type the code (the Quick Connect panel's hint line).
    pub fn code_hint(&self, tr: &Translator) -> String {
        tr.t("Öffne Jellyfin auf einem anderen Gerät und gib ihn unter Profil › Quick Connect ein.")
    }

    /// "Noch 4:32": the time left of the code as text, to refresh with every clock tick.
    pub fn code_remaining(&self, tr: &Translator, seconds_left: i64) -> String {
        tr.t_args("Noch %@", &[Arg::Str(mm_ss(seconds_left))])
    }

    /// "Warte auf Freigabe · noch 4:32": the wait line of the panel with the countdown in it.
    pub fn code_wait_line(&self, tr: &Translator, seconds_left: i64) -> String {
        tr.t_args(
            "%1$@ · noch %2$@",
            &[
                Arg::Str(tr.t("Warte auf Freigabe")),
                Arg::Str(mm_ss(seconds_left)),
            ],
        )
    }

    /// Tells the flow how this device types the PIN (default: [`PinInput::Plain`]).
    pub fn set_pin_input(&mut self, input: PinInput) {
        self.pin_input = input;
    }

    /// The line under the PIN dots, ready to show: the wrong-PIN sentence, "Wird geprüft…", or the idle hint of the
    /// device; empty when nothing is to be said (also while the server's lockout sentence is shown).
    pub fn pin_hint(&self, tr: &Translator) -> String {
        let Step::PlexPin {
            wrong, checking, ..
        } = &self.step
        else {
            return String::new();
        };
        if self.pin_part().is_some_and(|p| p.locked.is_some()) {
            return String::new();
        }
        if *wrong {
            return tr.t("Die PIN passt nicht. Versuchs noch mal.");
        }
        if *checking {
            return tr.t("Wird geprüft…");
        }
        match self.pin_input {
            PinInput::Plain => String::new(),
            PinInput::AppleTvRemote => tr.t("OK öffnet die Ziffern."),
            PinInput::AndroidTvRemote => tr.t("Ziffern mit der Fernbedienung oder der Tastatur."),
        }
    }

    /// The profile PIN on screen, on the PIN step.
    pub fn pin_part(&self) -> Option<PinPart> {
        matches!(self.step, Step::PlexPin { .. }).then(|| PinPart {
            filled: self.pin.filled(),
            shake: self.pin.shake(),
            locked: match self.pin.state() {
                crate::profile_pin::PinState::Locked { text } => Some(text.clone()),
                _ => None,
            },
        })
    }

    /// The one place that moves the flow.
    pub fn reduce(&mut self, event: Event) -> Vec<Effect> {
        let mut effects = self.reduce_step(event);
        self.settle_code(&mut effects);
        effects
    }

    /// Leaving the code (or its side field) stops the wait: a late answer is dropped, the host stops asking.
    fn settle_code(&mut self, effects: &mut Vec<Effect>) {
        if !self.code_active() && (self.code_wait.is_waiting() || self.code_asked) {
            let polling = self.code_driven || self.code_asked;
            self.code_wait.reduce(CodeEvent::Cancel);
            self.code_login = None;
            self.code_asked = false;
            self.code_gave_up = false;
            if polling {
                effects.push(Effect::StopQuickConnect);
            }
        } else if self.side_active()
            && !self.code_asked
            && !self.code_gave_up
            && matches!(
                self.code_wait.state(),
                WaitState::Fresh | WaitState::Cancelled
            )
        {
            self.code_asked = true;
            effects.push(Effect::StartQuickConnect);
        }
    }

    /// A code arrived: the wait starts at the host's clock.
    fn code_arrived(&mut self, code: LoginCode) {
        let now = self.clock;
        self.code_unanchored = !self.clock_known;
        self.code_wait.reduce(CodeEvent::Started {
            code: code.code.clone(),
            now,
            expires_at: now + QuickConnectDeadline::SECONDS as f64,
        });
        self.code_login = Some(code);
        self.code_gave_up = false;
    }

    /// The code ran out or is gone: a new one is asked for.
    fn code_renewed(&mut self) -> Vec<Effect> {
        self.code_login = None;
        if let Step::Code { code, seconds_left } = &mut self.step {
            *code = None;
            *seconds_left = QuickConnectDeadline::SECONDS as i64;
        }
        self.code_asked = true;
        vec![Effect::StartQuickConnect]
    }

    fn reduce_step(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::CodeTick(now) => {
                let before = self.clock;
                self.clock = now;
                self.clock_known = true;
                if !self.code_active() {
                    return Vec::new();
                }
                if std::mem::take(&mut self.code_unanchored)
                    && let Some(code) = &self.code_login
                {
                    // The code came before any clock value: its 5 minutes start now, at the host's first time
                    // (the poll schedule keeps its arrival anchor, so the first poll is due at once).
                    self.code_wait.reduce(CodeEvent::Started {
                        code: code.code.clone(),
                        now: before,
                        expires_at: now + QuickConnectDeadline::SECONDS as f64,
                    });
                }
                self.code_driven = true;
                let effect = self.code_wait.reduce(CodeEvent::Tick { now });
                if let Step::Code { seconds_left, .. } = &mut self.step
                    && self.code_wait.is_waiting()
                {
                    *seconds_left = self.code_wait.seconds_left(now);
                }
                match (effect, self.code_login.clone()) {
                    (Some(CodeEffect::Poll { ticket }), Some(code)) => {
                        return vec![Effect::PollQuickConnect { ticket, code }];
                    }
                    (Some(CodeEffect::NewCode), _) => return self.code_renewed(),
                    _ => {}
                }
                if *self.code_wait.state() == WaitState::Expired && self.code_login.is_some() {
                    // the second expiry within a minute: no new code, the old one is dead
                    self.code_login = None;
                    self.code_gave_up = true;
                }
            }
            Event::CodePolled { ticket, answer } => {
                if !self.code_active() {
                    return Vec::new();
                }
                let effect = self.code_wait.reduce(CodeEvent::Answer {
                    ticket,
                    now: self.clock,
                    answer,
                });
                match self.code_wait.state() {
                    WaitState::Approved => {
                        if let Some(code) = self.code_login.clone() {
                            return vec![Effect::SignInWithQuickConnect(code)];
                        }
                    }
                    WaitState::GaveUp => {
                        self.code_login = None;
                        if matches!(self.step, Step::Code { .. }) {
                            return self.reduce_step(Event::CodeGaveUp);
                        }
                        self.code_gave_up = true;
                    }
                    _ if effect == Some(CodeEffect::NewCode) => return self.code_renewed(),
                    _ => {}
                }
            }
            Event::PlexPinDigit(c) => return self.pin_event(PinEvent::Digit(c)),
            Event::PlexPinDelete => return self.pin_event(PinEvent::Delete),
            Event::PlexPinAnswered(answer) => return self.pin_event(PinEvent::Answer(answer)),
            Event::PlexPinSettled => return self.pin_event(PinEvent::Settled),
            event => return self.reduce_plain(event),
        }
        Vec::new()
    }

    fn pin_event(&mut self, event: PinEvent) -> Vec<Effect> {
        if !matches!(self.step, Step::PlexPin { .. }) {
            return Vec::new();
        }
        let answered = match &event {
            PinEvent::Answer(a) => Some(a.clone()),
            _ => None,
        };
        let settled = event == PinEvent::Settled;
        let effect = self.pin.reduce(event);
        if let Some(PinEffect::Check(pin)) = effect
            && let Step::PlexPin {
                checking, wrong, ..
            } = &mut self.step
        {
            *checking = true;
            *wrong = false;
            return vec![Effect::CheckPlexPinDigits(Secret::new(pin.expose()))];
        }
        match answered {
            Some(PinAnswer::Ok) => {
                return self.reduce_plain(Event::PlexPinChecked {
                    wrong: false,
                    had_pin: true,
                    refused: String::new(),
                });
            }
            Some(PinAnswer::Wrong) => {
                return self.reduce_plain(Event::PlexPinChecked {
                    wrong: true,
                    had_pin: true,
                    refused: String::new(),
                });
            }
            Some(PinAnswer::Locked(_)) => {
                if let Step::PlexPin { checking, .. } = &mut self.step {
                    *checking = false;
                }
            }
            None => {}
        }
        if settled && let Step::PlexPin { wrong, .. } = &mut self.step {
            *wrong = false;
        }
        Vec::new()
    }

    fn reduce_plain(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Offline(offline) => self.banner_offline = offline,
            Event::Back => self.back(),
            Event::Discovered(list) => {
                for card in list {
                    if !self.found_cards.iter().any(|c| c.id == card.id) {
                        self.found_cards.push(card);
                    }
                }
                if let Step::Welcome { found, .. } = &mut self.step {
                    *found = self.found_cards.clone();
                }
            }
            Event::PickKind(kind) => {
                self.kind = kind;
                if kind == ServerKind::Plex {
                    self.go(Step::PlexOpening);
                    return vec![Effect::StartPlexPin];
                }
                self.go(Step::Address {
                    kind,
                    text: String::new(),
                });
            }
            Event::PickFound(card) => {
                if matches!(self.step, Step::Welcome { .. }) {
                    self.preset_user = None;
                    return self.check(card.kind, &card.address, true);
                }
            }
            Event::PickNeedsSignIn {
                user,
                address,
                kind,
            } => {
                if matches!(self.step, Step::Welcome { .. }) {
                    self.preset_user = Some(user).filter(|u| !u.is_empty());
                    return self.check(kind, &address, true);
                }
            }
            Event::Continue => {
                if let Step::SignInAgain {
                    user,
                    address,
                    kind,
                } = self.step.clone()
                {
                    // An unknown name (the marker keeps the server, not the user) stays editable.
                    self.preset_user = Some(user).filter(|u| !u.is_empty());
                    return self.check(kind, &address, true);
                }
            }
            Event::EditAddress(text) => {
                if let Step::Address { text: current, .. } = &mut self.step {
                    *current = text;
                }
            }
            Event::AddHeader => self.headers.push((String::new(), String::new())),
            Event::EditHeader { index, name, value } => {
                if let Some(row) = self.headers.get_mut(index) {
                    *row = (name, value);
                }
            }
            Event::RemoveHeader(index) => {
                if index < self.headers.len() {
                    self.headers.remove(index);
                }
            }
            Event::Connect => {
                if let Step::Address { kind, text } = self.step.clone() {
                    if text.trim().is_empty() {
                        return Vec::new();
                    }
                    let explicit = text.contains("://");
                    return self.check(kind, text.trim(), explicit);
                }
            }
            Event::Cancel => {
                if matches!(self.step, Step::Checking { .. }) {
                    self.back();
                }
            }
            Event::Checked { mark, result } => return self.checked(mark, result),
            Event::SwitchKind => {
                if let Step::WrongKind { found, address } = self.step.clone() {
                    self.kind = found;
                    self.tried_reverse = false;
                    return self.begin_check(found, address);
                }
            }
            Event::Answer(allow) => {
                if let (Step::Insecure { host }, Some(http)) =
                    (self.step.clone(), self.pending_http.take())
                {
                    if allow {
                        self.allowed_hosts.push(host.clone());
                        self.tried_reverse = true;
                        let mut effects = vec![Effect::StoreInsecure { host }];
                        effects.extend(self.begin_check(self.kind, http));
                        return effects;
                    }
                    self.return_to_address();
                }
            }
            Event::Retry => match self.step.clone() {
                Step::SaveFailed => {
                    self.step = Step::Done;
                    return self.session.clone().map(Effect::Done).into_iter().collect();
                }
                Step::Certificate { address, .. } | Step::Unreachable { address, .. } => {
                    return self.begin_check(self.kind, address);
                }
                _ => {}
            },
            Event::OtherAddress => {
                if matches!(
                    self.step,
                    Step::Certificate { .. } | Step::Unreachable { .. }
                ) {
                    self.return_to_address();
                }
            }
            Event::FoundShown => {
                if matches!(self.step, Step::Found { .. }) {
                    let preset = self.preset_user.clone();
                    if self.users.is_empty() {
                        self.go(Self::password_step(
                            preset.clone().unwrap_or_default(),
                            preset.is_none(),
                        ));
                    } else if let Some(user) = preset {
                        self.go(Self::password_step(user, false));
                    } else {
                        self.go(Step::Who {
                            users: self.users.clone(),
                            preselected: (self.users.len() == 1).then(|| self.users[0].id.clone()),
                        });
                    }
                }
            }
            Event::UsersLoaded(users) => {
                self.users = users.clone();
                if let Step::Who {
                    users: shown,
                    preselected,
                } = &mut self.step
                {
                    *preselected = (users.len() == 1).then(|| users[0].id.clone());
                    *shown = users;
                }
            }
            Event::QuickOffered(offered) => self.quick_offered = offered,
            Event::PickUser(id) => {
                if matches!(self.step, Step::Who { .. }) {
                    let Some(picked) = self.users.iter().find(|u| u.id == id).cloned() else {
                        return Vec::new();
                    };
                    let mut next = Self::password_step(picked.name.clone(), false);
                    if picked.passwordless {
                        if let Step::Password { working, .. } = &mut next {
                            *working = true;
                        }
                        self.go(next);
                        return vec![Effect::Authenticate {
                            url: self.address.clone(),
                            user: picked.name,
                            password: Secret::default(),
                            kind: self.kind,
                        }];
                    }
                    self.go(next);
                }
            }
            Event::OtherUser => {
                if matches!(self.step, Step::Who { .. }) {
                    self.go(Self::password_step(String::new(), true));
                }
            }
            Event::EditUser(name) => {
                if let Step::Password {
                    user,
                    user_editable: true,
                    error,
                    ..
                } = &mut self.step
                {
                    *user = name;
                    *error = None;
                }
            }
            Event::EditPassword(secret) => {
                if let Step::Password { text, error, .. } = &mut self.step {
                    *text = secret;
                    *error = None;
                }
            }
            Event::SignIn => {
                if let Step::Password {
                    user,
                    text,
                    working,
                    error,
                    ..
                } = &mut self.step
                {
                    if *working {
                        return Vec::new();
                    }
                    // An empty field is never a dead button: the page says what is missing (the shell jumps into it).
                    if user.trim().is_empty() {
                        *error = Some(PasswordProblem::MissingUser);
                        return Vec::new();
                    }
                    if text.is_empty() {
                        *error = Some(PasswordProblem::MissingPassword);
                        return Vec::new();
                    }
                    *working = true;
                    *error = None;
                    return vec![Effect::Authenticate {
                        url: self.address.clone(),
                        user: user.trim().to_owned(),
                        password: text.clone(),
                        kind: self.kind,
                    }];
                }
            }
            Event::SignedIn(result) => return self.signed_in(result),
            Event::UseQuickConnect => {
                self.code_problem = None;
                if self.side_active() {
                    // The button beside the list: only a code that died gets asked for again.
                    if self.code_gave_up && !self.code_asked {
                        self.code_gave_up = false;
                        self.code_asked = true;
                        return vec![Effect::StartQuickConnect];
                    }
                    return Vec::new();
                }
                if self.quick_offered
                    && self.kind.is_jellyfin_wire()
                    && matches!(
                        self.step,
                        Step::Who { .. } | Step::Password { working: false, .. }
                    )
                {
                    self.go(Step::Code {
                        code: None,
                        seconds_left: QuickConnectDeadline::SECONDS as i64,
                    });
                    self.code_asked = true;
                    return vec![Effect::StartQuickConnect];
                }
            }
            Event::CodeStarted(result) => {
                self.code_asked = false;
                if result.is_ok() {
                    self.code_problem = None;
                }
                if matches!(self.step, Step::Code { .. }) {
                    match result {
                        Ok(code) => {
                            self.step = Step::Code {
                                code: Some(code.code.clone()),
                                seconds_left: QuickConnectDeadline::SECONDS as i64,
                            };
                            self.code_arrived(code);
                        }
                        Err(error) => {
                            self.back();
                            self.code_problem = self.problem_text(&error);
                        }
                    }
                } else if self.code_active() {
                    match result {
                        Ok(code) => self.code_arrived(code),
                        // beside the list a failed request is not a dead end: the button asks again
                        Err(error) => {
                            self.code_gave_up = true;
                            self.code_problem = self.problem_text(&error);
                        }
                    }
                }
            }
            Event::CodeRest(seconds) => {
                if let Step::Code { seconds_left, .. } = &mut self.step {
                    *seconds_left = seconds;
                }
            }
            Event::CodeApproved(code) => {
                if matches!(self.step, Step::Code { .. }) {
                    return vec![Effect::SignInWithQuickConnect(code)];
                }
            }
            Event::CodeExpired => {
                if matches!(self.step, Step::Code { .. }) {
                    self.step = Step::Code {
                        code: None,
                        seconds_left: QuickConnectDeadline::SECONDS as i64,
                    };
                    return vec![Effect::StartQuickConnect];
                }
            }
            Event::CodeGaveUp => {
                if matches!(self.step, Step::Code { .. }) {
                    let text = self.text_of(&ErrorKind::QuickConnectExpired);
                    let mut next = Self::password_step(String::new(), true);
                    if let Step::Password { error, .. } = &mut next {
                        *error = Some(PasswordProblem::Other(text));
                    }
                    self.step = next;
                }
            }
            Event::Shown => {
                if matches!(self.step, Step::WelcomeIn { .. }) {
                    self.step = Step::Done;
                    // Kept (not taken): "Try again" after a failed save hands it over once more.
                    return self.session.clone().map(Effect::Done).into_iter().collect();
                }
            }
            Event::AdoptFailed => {
                if matches!(self.step, Step::Done) {
                    self.step = Step::SaveFailed;
                }
            }
            plex => return self.plex(plex),
        }
        Vec::new()
    }

    fn checked(&mut self, mark: u64, result: Result<CheckedServer, ErrorKind>) -> Vec<Effect> {
        let Step::Checking {
            kind,
            address,
            mark: current,
        } = self.step.clone()
        else {
            return Vec::new();
        };
        if mark != current {
            return Vec::new();
        }
        match result {
            Ok(info) if info.kind == kind => {
                let card = ServerCard {
                    id: address.clone(),
                    name: info.name,
                    address: address.clone(),
                    kind,
                    version: info.version,
                };
                self.checked_server = Some(card.clone());
                self.step = Step::Found { card };
                self.address = address;
            }
            Ok(info) => {
                self.step = Step::WrongKind {
                    found: info.kind,
                    address,
                };
            }
            Err(ErrorKind::Certificate(cause)) => {
                // Never http after a failed TLS handshake.
                self.step = Step::Certificate { cause, address };
            }
            Err(error) => {
                let alternate = (!self.explicit_scheme && !self.tried_reverse)
                    .then(|| reversed_server_url_string(&address))
                    .flatten();
                if let Some(http) = alternate {
                    let host = insecure_host(&http).unwrap_or_default();
                    let stored = self
                        .allowed_hosts
                        .contains(&host)
                        .then_some(InsecureChoice::Allow);
                    match scheme_fallback(&error, &host, stored) {
                        SchemeFallback::TryHttp => {
                            self.tried_reverse = true;
                            return self.begin_check(kind, http);
                        }
                        SchemeFallback::AskInsecure => {
                            self.pending_http = Some(http);
                            self.step = Step::Insecure { host };
                            return Vec::new();
                        }
                        SchemeFallback::Stop => {}
                    }
                }
                self.step = Step::Unreachable {
                    cause: error,
                    address,
                };
            }
        }
        Vec::new()
    }

    fn signed_in(&mut self, result: Result<Session, ErrorKind>) -> Vec<Effect> {
        let problem = result.as_ref().err().and_then(|e| self.problem_text(e));
        let side_approved = self.side_active() && *self.code_wait.state() == WaitState::Approved;
        match (&mut self.step, result) {
            (Step::Password { working: true, .. } | Step::Code { .. }, Ok(session)) => {
                let name = session.user_name.clone();
                self.session = Some(session);
                self.trail.clear();
                self.step = Step::WelcomeIn { name };
            }
            (
                Step::Password {
                    working,
                    error,
                    shake,
                    ..
                },
                Err(e),
            ) if *working => {
                *working = false;
                *error = Some(match &e {
                    ErrorKind::TwoFactor => PasswordProblem::TwoFactor,
                    ErrorKind::Http {
                        status: 401 | 403, ..
                    } => {
                        *shake += 1;
                        PasswordProblem::Wrong
                    }
                    other => PasswordProblem::Other(readable_error(
                        &Translator::new(self.locale.clone()),
                        other,
                    )),
                });
            }
            (Step::Code { .. }, Err(_)) => self.back(),
            // The code beside the list (TV, desktop, tablet) has no page of its own: its approval signs in while the
            // flow stands on "Who" or on an idle password page. The session ends the flow there too; a refused
            // sign-in drops the dead code and offers a new one instead of leaving the panel on "getting a code".
            (Step::Who { .. } | Step::Password { working: false, .. }, Ok(session))
                if side_approved =>
            {
                let name = session.user_name.clone();
                self.session = Some(session);
                self.trail.clear();
                self.code_login = None;
                self.code_asked = false;
                self.step = Step::WelcomeIn { name };
            }
            (Step::Who { .. } | Step::Password { working: false, .. }, Err(_)) if side_approved => {
                self.code_login = None;
                self.code_wait.reduce(CodeEvent::Cancel);
                self.code_gave_up = true;
                self.code_problem = problem;
            }
            _ => {}
        }
        Vec::new()
    }

    fn plex(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Plex(answer) => return self.plex_answer(answer),
            Event::PlexSignedIn(session) => {
                if matches!(
                    self.step,
                    Step::PlexServers { .. } | Step::PlexLoading(_) | Step::PlexProfiles { .. }
                ) {
                    let name = self
                        .account
                        .clone()
                        .unwrap_or_else(|| session.user_name.clone());
                    self.session = Some(session);
                    self.trail.clear();
                    self.step = Step::WelcomeIn { name };
                }
            }
            Event::PlexFailed { error, readable } => {
                self.step = match PlexSignInProblem::from_error(&error, || readable) {
                    Some(problem) => Step::PlexFailed(problem),
                    None => Step::PlexServers {
                        servers: Vec::new(),
                        probing: ProbeBoard::new(0),
                    },
                };
            }
            Event::PlexPickProfile(id) => {
                if let Step::PlexProfiles { profiles } = &self.step
                    && let Some(p) = profiles.iter().find(|p| p.id == id).cloned()
                {
                    {
                        if p.protected {
                            self.pin = ProfilePin::new();
                            self.go(Step::PlexPin {
                                profile: p,
                                wrong: false,
                                checking: false,
                            });
                        } else {
                            self.go(Step::PlexLoading(Placeholder::Servers));
                        }
                    }
                }
            }
            Event::PlexSubmitPin => {
                if let Step::PlexPin {
                    checking, wrong, ..
                } = &mut self.step
                    && !*checking
                {
                    *checking = true;
                    *wrong = false;
                    return vec![Effect::CheckPlexPin];
                }
            }
            Event::PlexPinChecked {
                wrong,
                had_pin,
                refused,
            } => {
                if wrong && !had_pin {
                    self.step = Step::PlexFailed(PlexSignInProblem::Other(refused));
                } else if let Step::PlexPin {
                    checking, wrong: w, ..
                } = &mut self.step
                {
                    *checking = false;
                    if wrong {
                        *w = true;
                    } else {
                        self.go(Step::PlexLoading(Placeholder::Servers));
                    }
                }
            }
            Event::PlexTapServer(i) => {
                if let Step::PlexServers { probing, .. } = &mut self.step
                    && probing.tap(i)
                {
                    return vec![Effect::ConnectPlexServer { index: i }];
                }
            }
            Event::PlexServerProbed { index, reachable } => {
                if let Step::PlexServers { probing, .. } = &mut self.step {
                    let event = if reachable {
                        ProbeEvent::Answered
                    } else {
                        ProbeEvent::AllFailed
                    };
                    probing.apply(index, event);
                }
            }
            Event::PlexOtherAccount => {
                self.trail.truncate(1);
                self.last_profiles = None;
                self.account = None;
                self.step = Step::PlexOpening;
                return vec![Effect::StartPlexPin];
            }
            Event::PlexSearchAgain => {
                self.step = Step::PlexLoading(Placeholder::Servers);
                return vec![Effect::SearchPlexServers];
            }
            _ => {}
        }
        Vec::new()
    }

    fn plex_answer(&mut self, answer: PlexAnswer) -> Vec<Effect> {
        match answer {
            PlexAnswer::Waiting {
                url,
                code,
                seconds_left,
            } => {
                let seconds = (seconds_left > 0).then_some(seconds_left);
                if let Some(url) = url {
                    if matches!(self.step, Step::PlexOpening | Step::PlexLink(_)) {
                        self.step = Step::PlexLink(PlexPinPrompt {
                            url,
                            code,
                            seconds_left: seconds,
                        });
                    }
                } else if let (Step::PlexLink(prompt), Some(s)) = (&mut self.step, seconds) {
                    prompt.seconds_left = Some(s);
                }
            }
            PlexAnswer::Profiles { account, profiles } => {
                if account.is_some() {
                    self.account = account;
                }
                self.last_profiles = Some(profiles.clone());
                self.step = Step::PlexProfiles { profiles };
            }
            PlexAnswer::Servers {
                account, servers, ..
            } => {
                if account.is_some() {
                    self.account = account;
                }
                let probing = ProbeBoard::new(servers.len());
                self.step = Step::PlexServers { servers, probing };
            }
            PlexAnswer::PlexUnreachable => {
                self.step = Step::PlexFailed(PlexSignInProblem::PlexUnreachable)
            }
            PlexAnswer::Expired => self.step = Step::PlexFailed(PlexSignInProblem::Expired),
            PlexAnswer::Error(error) => {
                let tr = Translator::new(self.locale.clone());
                self.step = Step::PlexFailed(PlexSignInProblem::from_kind(&error, &tr));
            }
            PlexAnswer::Failed(message) => {
                self.step = Step::PlexFailed(PlexSignInProblem::Other(message))
            }
            PlexAnswer::Done => {
                let name = self.account.clone().unwrap_or_else(|| "Plex".into());
                self.trail.clear();
                self.step = Step::WelcomeIn { name };
            }
        }
        Vec::new()
    }
}
