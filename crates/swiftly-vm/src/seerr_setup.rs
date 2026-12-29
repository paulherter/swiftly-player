//! The Seerr sign-in and setup screen as one view model: drives the core state machine
//! (`swiftly_seerr::SeerrSetup`), runs the calls over the host's transport and words every state.
//!
//! The host's part is small: pass who the user is (admin or not, the per-server configuration, the
//! stored session, and how to sign in by itself), show [`SeerrSetupInfo`] after each await and store
//! what [`SeerrSetupVm::connection`] and `SeerrSetupInfo::server_config` hand back (the session per
//! profile in the secret store, the configuration per server in the setting `seerrServer`).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swiftly_accounts::SecretStore;

use swiftly_jellyfin::OwnHeader;
use swiftly_l10n::{Arg, Locale, Translator};
use swiftly_net::HttpTransport;
use swiftly_seerr::SeerrClient;
use swiftly_seerr::setup::{check_session, sign_in};

use crate::settings_sync_run::seerr_cookie_name;
use swiftly_seerr::{
    AddressEntry, Attempt, CookieJar, HttpsMove, LinkEvent, LinkReason, MoveEnd, MovedSessions,
    RefusedMoves, Seerr, SeerrAccess, SeerrLink, SeerrMode, SeerrServerConfig, SeerrSetup,
    SetupEvent, SignInCause, SignInKind, SignInMethod, config_at_engine, has_scheme,
    is_leftover_of_search, is_local_address, link::is_seerr_behind, may_sign_in_at_engine,
    may_sign_in_by_itself, move_to_https, same_address,
};

/// A person opened the page: what was refused before is asked again.
struct AskAgain;

impl RefusedMoves for AskAgain {
    fn refused_at(&self) -> Option<String> {
        None
    }
    fn remember(&self, _: &str) {}
}

/// Whose Seerr account this is: the media server profile. Plex servers use their machine id as
/// `server_id` and the Plex home user as `user_id`; the rule is the same for every kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeerrProfile {
    /// The media server (its address, or the Plex machine id).
    pub server_id: String,
    /// The user on that server.
    pub user_id: String,
}

impl SeerrProfile {
    /// The profile of `user_id` on `server_id`.
    pub fn new(server_id: &str, user_id: &str) -> Self {
        Self {
            server_id: server_id.into(),
            user_id: user_id.into(),
        }
    }

    /// The secret-store name of this profile's Seerr cookie: the same scheme the settings sync uses
    /// (`seerr-cookie|<|server>|<server|user>`), so there is one slot per (server, user).
    pub fn cookie_slot(&self) -> String {
        let account_key = crate::account::key_of(&self.server_id, &self.user_id);
        seerr_cookie_name(&format!("|{}", self.server_id), &account_key)
    }

    fn slot(&self) -> String {
        self.cookie_slot()
    }
}

/// The Seerr session stored for exactly this profile; never another profile's. The secret store holds
/// the cookie; the address and gateway headers are the server's `config`. No cookie or no config: none.
pub fn stored_seerr_session(
    store: &dyn SecretStore,
    profile: &SeerrProfile,
    config: Option<&SeerrServerConfig>,
) -> Option<SeerrAccess> {
    let cookie = store.get(&profile.slot()).filter(|c| !c.is_empty())?;
    let config = config?;
    Some(SeerrAccess::new(&config.address, &cookie, &config.headers))
}

fn save_seerr_session(store: &dyn SecretStore, profile: &SeerrProfile, access: &SeerrAccess) {
    if access.cookie.is_empty() {
        store.remove(&profile.slot());
    } else {
        store.set(&profile.slot(), &access.cookie);
    }
}

fn drop_seerr_session(store: &dyn SecretStore, profile: &SeerrProfile) {
    store.remove(&profile.slot());
}

/// The four states of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupPhase {
    /// Show the form.
    NotConnected,
    /// Show loading.
    SigningIn,
    /// Show the cause over the form.
    Failed,
    /// Show the connected row.
    Connected,
}

/// Whether the screen asks for the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupEntry {
    /// Address field (the admin, nothing set up yet or after "Adresse ändern").
    AskAddress,
    /// No address field: the address is set up for this server.
    KnownAddress,
    /// Nothing set up and the user cannot set it up: one sentence.
    NotSetUp,
}

/// One way to sign in, as a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupMethodRow {
    /// Which call.
    pub method: SignInMethod,
    /// The row's title.
    pub title: String,
    /// Label of the first field ("Name", "E-Mail"); none for Plex (the token comes from the Plex sign-in).
    pub user_label: Option<String>,
    /// A password field follows.
    pub needs_password: bool,
    /// The sign-in button needs the password typed. `false` for a Jellyfin account that has no password
    /// (the name alone is enough, the core sends an empty password); the e-mail way always needs one.
    pub password_required: bool,
}

/// What the screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeerrSetupInfo {
    /// Counts up with every change.
    pub version: u64,
    /// The state.
    pub phase: SetupPhase,
    /// Address field or not.
    pub entry: SetupEntry,
    /// The address (set up or connected).
    pub address: Option<String>,
    /// The admin may change the address ("Adresse ändern").
    pub can_edit_address: bool,
    /// The ways to sign in (empty while signing in, connected or not set up).
    pub methods: Vec<SetupMethodRow>,
    /// The loading line.
    pub busy: Option<String>,
    /// The sentence of the failure.
    pub error: Option<String>,
    /// The sentence for [`SetupEntry::NotSetUp`].
    pub not_set_up: Option<String>,
    /// The per-server configuration to store now (set after the admin's first working sign-in).
    pub server_config: Option<String>,
    /// Shown over the form for a user who signed in with Quick Connect: Seerr needs the password
    /// once (typed in the Jellyfin row, never stored).
    pub quick_connect_note: Option<String>,
    /// The stored Seerr address is one of this device, left by a test run, and nothing was found to replace it: the host
    /// deletes it from its settings (and so from the sync). Any other address stays: a Seerr that is not found may be back later.
    pub forget_server_config: bool,
    /// The stored session is for another address than the automatic mode uses: the host disconnects it.
    pub forget_session: bool,
    /// Opening the page moved the stored http session to Seerr on https: the host keeps `connection()` without telling the
    /// settings sync. Every device moves by itself; told, the others would take the address without a cookie.
    pub moved: bool,
}

/// The states of the status row, for the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// Looking for Seerr / signing in.
    Detecting,
    /// Signed in.
    SignedIn,
    /// Automatic mode ended without a session.
    Failed,
    /// Seerr is found, but no password of the media server account is stored: the page asks for it once.
    NeedsPassword,
    /// Automatic mode found no Seerr next to the media server: the page asks for the address (and the password, when none is stored).
    NeedsAddress,
    /// Seerr does not answer.
    Unreachable,
    /// Manual mode, not signed in.
    Manual,
}

/// One mode of the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeerrModeRow {
    /// Which mode.
    pub mode: SeerrMode,
    /// The row's title.
    pub title: String,
}

/// What the status row and the mode picker show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeerrLinkInfo {
    /// Automatic mode asks for the Seerr address on the page (none found, or the typed one failed).
    pub asks_address: bool,
    /// Automatic mode asks for the media server password on the page (none stored, or Seerr refused it).
    pub asks_password: bool,
    /// The state.
    pub state: LinkState,
    /// The mode in force.
    pub mode: SeerrMode,
    /// The Seerr account's name when signed in.
    pub user: Option<String>,
    /// The status line ("Angemeldet als X", "Nicht angemeldet", ...).
    pub status: String,
    /// Why, in one sentence, when it did not work.
    pub detail: Option<String>,
    /// The Seerr address when signed in, and the one the password goes to while the page asks for it
    /// ([`asks_password`](Self::asks_password)): the page shows it next to the field.
    pub address: Option<String>,
    /// The two modes.
    pub modes: Vec<SeerrModeRow>,
}

/// The sentence of a failed sign-in.
pub fn cause_text(t: &Translator, cause: &SignInCause) -> String {
    use SignInMethod as M;
    match cause {
        SignInCause::BadAddress => t.t("Das ist keine gültige Adresse."),
        SignInCause::Unreachable => t.t("Seerr antwortet nicht. Stimmt die Adresse?"),
        SignInCause::Certificate => t.t("Dem Zertifikat wird nicht vertraut."),
        SignInCause::LoginPage => {
            t.t("Vor Seerr sitzt eine Anmeldeseite. Unter Erweitert kannst du Header setzen.")
        }
        SignInCause::NoSeerr => t.t("Unter dieser Adresse antwortet kein Seerr."),
        SignInCause::Wrong(M::Jellyfin) => t.t("Name oder Passwort stimmen nicht."),
        SignInCause::Wrong(M::Local) => t.t("E-Mail oder Passwort stimmen nicht."),
        SignInCause::Wrong(M::Plex) => {
            t.t("Plex hat die Anmeldung nicht angenommen. Melde dich bei Plex neu an.")
        }
        SignInCause::NoAccess(M::Plex) => {
            t.t("Dein Plex-Konto hat bei Seerr keinen Zugang. Frag die Person, die Seerr verwaltet.")
        }
        SignInCause::NoAccess(_) => {
            t.t("Dein Konto hat bei Seerr keinen Zugang. Frag die Person, die Seerr verwaltet.")
        }
        SignInCause::Disabled(M::Jellyfin) => {
            t.t("Bei diesem Seerr ist die Anmeldung mit Jellyfin abgeschaltet.")
        }
        SignInCause::Disabled(M::Local) => {
            t.t("Bei diesem Seerr ist die Anmeldung mit E-Mail und Passwort abgeschaltet.")
        }
        SignInCause::Disabled(M::Plex) => {
            t.t("Bei diesem Seerr ist die Anmeldung mit Plex abgeschaltet.")
        }
        SignInCause::NotViaMediaServer => t.t(
            "Seerr kennt dein Jellyfin-Konto nicht. Melde dich mit E-Mail und Passwort deines Seerr-Kontos an, oder mit Plex.",
        ),
        SignInCause::MediaServerUnreachable => {
            t.t("Seerr erreicht seinen eigenen Medienserver nicht.")
        }
        SignInCause::NoSession => t.t("Seerr hat keine Sitzung mitgegeben."),
        SignInCause::SessionLost => t.t("Bitte neu anmelden"),
        SignInCause::ServerError(status) => t.t_args(
            "Seerr meldet einen Fehler (%lld).",
            &[Arg::Int(i64::from(*status))],
        ),
    }
}

struct Inner {
    state: SeerrSetup,
    /// The per-server configuration in force (headers for the calls).
    config: Option<SeerrServerConfig>,
    /// Set after the admin typed the address and it worked: the host stores it per server.
    to_store: Option<SeerrServerConfig>,
    /// The media server profile this screen belongs to (when opened with `open_profile`).
    profile: Option<SeerrProfile>,
    /// The profile signed in without a password, so Seerr needs it once.
    quick_connect: bool,
    /// The status row's state (see `swiftly_seerr::link`).
    link: SeerrLink,
    /// Who finds Seerr and signs in.
    mode: SeerrMode,
    /// The media server's address, where the host gave it (`start_linked`).
    media_address: Option<String>,
    /// The media server is a Swiftly Engine (see [`SeerrSetupVm::set_engine`]).
    engine: bool,
    /// The person signed in to Seerr with a Seerr account of its own (see [`SeerrSetupVm::set_own_account`]).
    own_account: bool,
    /// The page of the last [`SeerrSetupVm::start_linked`] is for such an account: it asks for no password of the media server.
    asks_own: bool,
    /// The host holds a password of the media server account for the automatic sign-in (read at the start of the page).
    has_password: bool,
    /// The stored address is a stray one of this device: the host deletes it.
    forget_server_config: bool,
    /// The stored session belongs to another address than the one the automatic mode uses: the host deletes it.
    forget_session: bool,
    /// The http session an earlier search left and what opening the page made of it (see [`SeerrSetupVm::left`]).
    left: Option<(SeerrAccess, MoveEnd)>,
    /// What the search found while Seerr did not answer at its old address: kept for the server only once a person signed in
    /// there (see [`SeerrSetupVm::offer_other`]).
    offered: Option<SeerrServerConfig>,
    /// The page offers another address because Seerr does not answer at its own: the status says so.
    offers: bool,
    /// The form is open next to a session that still works ([`SeerrSetupVm::edit_address`]): the status row stays its own until a
    /// sign-in replaces it.
    standing: bool,
    version: u64,
}

/// What the search found, with the server's own headers where it is the address that was stored already.
fn with_headers_kept(
    mut found: SeerrServerConfig,
    stored: Option<&SeerrServerConfig>,
) -> SeerrServerConfig {
    if let Some(stored) = stored
        && same_address(&stored.address, &found.address)
    {
        found.headers.clone_from(&stored.headers);
    }
    found
}

/// Whether `new` would take the server from https to http. The search alone never does that to a stored address.
fn leaves_https(old: Option<&SeerrServerConfig>, new: &str) -> bool {
    old.is_some_and(|c| has_scheme(&c.address, "https")) && has_scheme(new, "http")
}

/// The configuration for the calls, with the person's own headers of the session where it has none of its own.
fn with_headers_of(
    config: Option<SeerrServerConfig>,
    session: Option<&SeerrAccess>,
) -> Option<SeerrServerConfig> {
    config.map(|mut config| {
        if let Some(session) = session
            && config.headers.is_empty()
        {
            config.headers = session.headers_for(&config.address).to_vec();
        }
        config
    })
}

/// The Seerr sign-in screen. All methods take `&self`: the state sits behind a lock that is never held
/// across a call to Seerr.
pub struct SeerrSetupVm<T: HttpTransport, J: CookieJar> {
    transport: T,
    /// See [`with_strict`](Self::with_strict).
    strict: Option<T>,
    /// See [`with_sessions`](Self::with_sessions).
    sessions: Arc<MovedSessions>,
    jar: J,
    words: Translator,
    secrets: Option<Arc<dyn SecretStore>>,
    inner: Mutex<Inner>,
}

impl<T: HttpTransport, J: CookieJar> SeerrSetupVm<T, J> {
    /// A screen over a transport and the platform's cookie jar (`NoCookies` where there is none).
    pub fn new(transport: T, jar: J, locale: &str) -> Self {
        Self {
            transport,
            strict: None,
            sessions: Arc::default(),
            jar,
            words: Translator::new(Locale::parse(locale)),
            secrets: None,
            inner: Mutex::new(Inner {
                state: SeerrSetup::new(),
                config: None,
                to_store: None,
                profile: None,
                quick_connect: false,
                link: SeerrLink::new(),
                mode: SeerrMode::Auto,
                media_address: None,
                engine: false,
                own_account: false,
                asks_own: false,
                has_password: false,
                forget_server_config: false,
                forget_session: false,
                left: None,
                offered: None,
                offers: false,
                standing: false,
                version: 0,
            }),
        }
    }

    /// The transport for the question whether Seerr is on https, for a host whose own one may take an invalid certificate:
    /// that is no https there.
    #[must_use]
    pub fn with_strict(mut self, transport: Option<T>) -> Self {
        self.strict = transport;
        self
    }

    /// The host's list of moved sessions: while this page moves one, the requests of the other pages with it wait.
    #[must_use]
    pub fn with_sessions(mut self, sessions: Arc<MovedSessions>) -> Self {
        self.sessions = sessions;
        self
    }

    /// The media server of the next [`start_linked`](Self::start_linked) is a Swiftly Engine: it answers requests itself, so
    /// the automatic mode uses it and looks for nothing else. Only a Seerr whose address a person typed comes before it.
    pub fn set_engine(&self, engine: bool) {
        self.lock().engine = engine;
    }

    /// The person last signed in to Seerr with a Seerr account of its own ([`swiftly_seerr::own_account_slot`]): the next
    /// [`start_linked`](Self::start_linked) does not sign in by itself with the media server account when the session has
    /// ended, and the status is "Nicht angemeldet". A Swiftly Engine's own requests are the account's either way.
    pub fn set_own_account(&self, own: bool) {
        self.lock().own_account = own;
    }

    /// Keeps the session in the host's secret store, one slot per (server, user).
    #[must_use]
    pub fn with_secrets(mut self, secrets: Arc<dyn SecretStore>) -> Self {
        self.secrets = Some(secrets);
        self
    }

    /// Opens the screen for one media server profile. The state starts over: the stored session of
    /// exactly this (server, user) is used, or the sign-in shows. A previous profile's session is
    /// never kept. `quick_connect`: the profile signed in without a password. Returns like [`start`](Self::start).
    pub async fn open_profile(
        &self,
        profile: &SeerrProfile,
        is_admin: bool,
        config: Option<SeerrServerConfig>,
        quick_connect: bool,
        auto: impl FnOnce() -> Option<SignInKind> + Send,
    ) -> bool {
        let stored = self
            .secrets
            .as_ref()
            .and_then(|s| stored_seerr_session(&**s, profile, config.as_ref()));
        {
            let mut g = self.lock();
            g.state = SeerrSetup::new();
            g.to_store = None;
            g.config = None;
            g.profile = Some(profile.clone());
            g.quick_connect = quick_connect;
            g.version += 1;
        }
        self.start(is_admin, config, stored, auto).await
    }

    /// Seerr refused the session after the connect (401/403): the sign-in shows again and the stored
    /// session is gone. `false` when nothing was connected.
    pub fn session_lost(&self) -> bool {
        let moved = self.apply(SetupEvent::SessionLost);
        if moved {
            self.forget_stored();
            self.apply_link(LinkEvent::Failed(LinkReason::Refused(
                SignInCause::SessionLost,
            )));
        }
        moved
    }

    /// Removes this profile's stored session (no-op without a bound profile or store).
    fn forget_stored(&self) {
        let profile = self.lock().profile.clone();
        if let (Some(store), Some(profile)) = (&self.secrets, profile) {
            drop_seerr_session(&**store, &profile);
        }
    }

    /// Stores the session of the connected profile.
    fn remember(&self) {
        // Two statements: the guard of the first must be gone before `connection()` locks again.
        let profile = self.lock().profile.clone();
        let access = self.connection();
        if let (Some(store), Some(profile), Some(access)) = (&self.secrets, profile, access) {
            save_seerr_session(&**store, &profile, &access);
        }
    }

    /// Signs out of Seerr: clears the stored session and the screen first, then posts
    /// `auth/logout`. A server that fails or never answers changes nothing about the local clear.
    pub async fn sign_out(&self) {
        let access = self.connection();
        self.disconnect();
        self.forget_stored();
        if let Some(access) = access {
            // The answer does not matter: the session is already gone here.
            let _ = SeerrClient::<T, J>::logout(&self.transport, &access).await;
        }
    }

    /// Counts every state change and every profile switch; an answer that arrives after it moved is stale.
    fn version(&self) -> u64 {
        self.lock().version
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The only way the status row moves; `false` when the machine refused the event.
    fn apply_link(&self, event: LinkEvent) -> bool {
        let mut g = self.lock();
        match g.link.clone().transition(event) {
            Ok(next) => {
                g.link = next;
                g.version += 1;
                true
            }
            Err(_) => false,
        }
    }

    /// After a run ended: the status row says what the sign-in state says. A connected session is asked for the
    /// name Seerr shows for the account.
    async fn settle_link(&self) {
        let (state, mode, asks_own) = {
            let g = self.lock();
            (g.state.clone(), g.mode, g.asks_own)
        };
        let event = match state {
            SeerrSetup::Connected { access, .. } => {
                let user = SeerrClient::<T, J>::user_name(&self.transport, &access)
                    .await
                    .unwrap_or_default();
                LinkEvent::Signed { user }
            }
            SeerrSetup::Failed { cause, .. } => LinkEvent::of_cause(cause),
            SeerrSetup::Impossible { .. } => LinkEvent::Failed(LinkReason::NoPassword),
            SeerrSetup::NotConnected { entry } => match (mode, entry) {
                (SeerrMode::Manual, _) => LinkEvent::Begin(SeerrMode::Manual),
                // "Nicht angemeldet": the media server's password is not what is missing.
                (SeerrMode::Auto, AddressEntry::Known { .. }) if asks_own => {
                    LinkEvent::Begin(SeerrMode::Manual)
                }
                (SeerrMode::Auto, AddressEntry::Known { .. }) => {
                    LinkEvent::Failed(LinkReason::NoPassword)
                }
                (SeerrMode::Auto, _) => LinkEvent::Failed(LinkReason::NotFound),
            },
            SeerrSetup::SigningIn { .. } => return,
        };
        self.apply_link(event);
    }

    /// What the settings page's status row shows.
    pub fn link_info(&self) -> SeerrLinkInfo {
        let g = self.lock();
        let t = &self.words;
        let (state, user, status, detail) = match &g.link {
            SeerrLink::Detecting => (LinkState::Detecting, None, t.t("Sucht Seerr…"), None),
            SeerrLink::SignedIn { user } => (
                LinkState::SignedIn,
                Some(user.clone()).filter(|u| !u.is_empty()),
                if user.is_empty() {
                    t.t("Angemeldet")
                } else {
                    t.t_args("Angemeldet als %@", &[Arg::Str(user.clone())])
                },
                None,
            ),
            // Automatic mode: the status line says the one thing that is wrong (the page adds the one field or button it needs).
            SeerrLink::Unreachable if g.mode == SeerrMode::Auto => {
                (LinkState::Unreachable, None, t.t("Seerr antwortet nicht"), None)
            }
            SeerrLink::Unreachable => (
                LinkState::Unreachable,
                None,
                t.t("Server nicht erreichbar"),
                Some(cause_text(t, &SignInCause::Unreachable)),
            ),
            SeerrLink::Manual => (LinkState::Manual, None, t.t("Nicht angemeldet"), None),
            SeerrLink::Failed(reason) => match reason {
                LinkReason::NoPassword => (
                    LinkState::NeedsPassword,
                    None,
                    if g.offers {
                        t.t("Seerr antwortet nicht")
                    } else {
                        t.t("Passwort nötig")
                    },
                    Some(t.t("Seerr braucht einmal dein Jellyfin-Passwort. Gib es hier ein, danach meldet Swiftly dich selbst an.")),
                ),
                LinkReason::NotFound => (
                    LinkState::NeedsAddress,
                    None,
                    t.t("Seerr nicht gefunden"),
                    Some(t.t("Swiftly hat bei deinem Server kein Seerr gefunden. Gib die Adresse ein, danach meldet Swiftly dich mit deinem Jellyfin-Konto an.")),
                ),
                LinkReason::Refused(SignInCause::Wrong(_)) => {
                    (LinkState::Failed, None, t.t("Passwort stimmt nicht"), None)
                }
                LinkReason::Disconnected => (
                    LinkState::Failed,
                    None,
                    t.t("Nicht angemeldet"),
                    Some(t.t("Du hast die Verbindung getrennt. Mit „Erneut versuchen“ meldet Swiftly dich wieder an.")),
                ),
                LinkReason::Refused(cause) => {
                    (LinkState::Failed, None, t.t("Nicht angemeldet"), Some(cause_text(t, cause)))
                }
            },
        };
        let automatic =
            g.mode == SeerrMode::Auto && !matches!(g.state, SeerrSetup::Connected { .. });
        let asks_address = automatic && matches!(g.state.entry(), AddressEntry::Ask);
        let asks_password = automatic
            && (!g.has_password
                || matches!(
                    g.link,
                    SeerrLink::Failed(
                        LinkReason::NoPassword | LinkReason::Refused(SignInCause::Wrong(_))
                    )
                ));
        let address = match &g.state {
            SeerrSetup::Connected { access, .. } => Some(access.address.clone()),
            // Nobody types a password for an address the page does not show.
            state if asks_password => match state.entry() {
                AddressEntry::Known { address, .. } => Some(address.clone()),
                _ => None,
            },
            _ => None,
        };
        SeerrLinkInfo {
            asks_address,
            asks_password,
            state,
            mode: g.mode,
            user,
            status,
            detail,
            address,
            modes: vec![
                SeerrModeRow {
                    mode: SeerrMode::Auto,
                    title: t.t("Automatisch"),
                },
                SeerrModeRow {
                    mode: SeerrMode::Manual,
                    title: t.t("Manuell"),
                },
            ],
        }
    }

    /// The only way the state moves; `false` when the machine refused the event.
    fn apply(&self, event: SetupEvent) -> bool {
        let mut g = self.lock();
        match g.state.clone().transition(event) {
            Ok(next) => {
                g.state = next;
                g.version += 1;
                true
            }
            Err(_) => false,
        }
    }

    /// The first, synchronous part of opening the screen, so the first `info()` is right: the entry
    /// (address row or not) and "looking up the stored session". Returns whether a session is looked up.
    pub fn begin(
        &self,
        is_admin: bool,
        config: Option<SeerrServerConfig>,
        stored: Option<SeerrAccess>,
    ) -> bool {
        let looking = stored.is_some();
        {
            let mut g = self.lock();
            g.config = with_headers_of(config.clone(), stored.as_ref());
            g.to_store = None;
            g.left = None;
            g.offered = None;
            g.offers = false;
            g.standing = false;
        }
        self.apply(SetupEvent::Begin {
            is_admin,
            config,
            stored,
        }) && looking
    }

    /// Opens the screen to the end: looks the stored session up, else signs in by itself when the
    /// per-server address is known and `auto` yields the media server account's credentials (the host
    /// reads its secret store there, only now). Stops in `NotConnected` when `auto` has nothing.
    /// Returns `true` when Seerr refused the password `auto` gave: the host then deletes it, and the
    /// form shows so the user types it once by hand (which the host remembers again).
    pub async fn start(
        &self,
        is_admin: bool,
        config: Option<SeerrServerConfig>,
        stored: Option<SeerrAccess>,
        auto: impl FnOnce() -> Option<SignInKind> + Send,
    ) -> bool {
        self.lock().media_address = None;
        let refused = self.start_core(is_admin, config, stored, auto).await;
        self.settle_link().await;
        refused
    }

    /// Like [`start`](Self::start) for the settings page: in [`SeerrMode::Auto`] with no address set up for the
    /// server, Seerr is looked for next to the media server (`media_address`, see `swiftly_seerr::link`) and, when
    /// found, the address is kept for the server (`SeerrSetupInfo::server_config`) so every profile uses it; in
    /// [`SeerrMode::Manual`] everyone may type the address. The status row ([`link_info`](Self::link_info)) is
    /// settled at the end.
    ///
    /// With a media server on https nothing is signed in by itself over http ([`may_sign_in_by_itself`]). An http
    /// session an earlier search left ([`is_leftover_of_search`]) goes the way of the silent move at the start
    /// ([`move_to_https`]): Seerr on https takes it over; it is given up only when Seerr there says no; while Seerr is down it
    /// stays stored; and where Seerr is not on https it goes on as it is. In the manual mode it stays: the person chose the
    /// address there.
    ///
    /// What became of such a session is in [`left`](Self::left).
    ///
    /// A Seerr that does not answer has given no verdict: the stored session, the address and its headers stay. The automatic
    /// mode then looks whether Seerr is somewhere else and offers that: the page shows the address and asks for the password.
    ///
    /// Next to a Swiftly Engine ([`set_engine`](Self::set_engine)) the address is the Engine's own, and a session of a Seerr
    /// the search had found goes ([`SeerrSetupInfo::forget_session`]); that Seerr is not asked any more.
    pub async fn start_linked(
        &self,
        mode: SeerrMode,
        media_address: Option<&str>,
        is_admin: bool,
        config: Option<SeerrServerConfig>,
        stored: Option<SeerrAccess>,
        auto: impl FnOnce() -> Option<SignInKind> + Send,
    ) -> bool {
        let engine = media_address.filter(|_| self.lock().engine);
        // An address the search stored is the Engine's own from now on, for the other devices too.
        let before = config.clone();
        let config = match engine {
            Some(engine) if mode == SeerrMode::Auto => config_at_engine(engine, config),
            _ => config,
        };
        let replaced = config.clone().filter(|_| config != before);
        // Whether signing in at the address would take the media server account where the person uses another one.
        let own_account = self.lock().own_account;
        let asks_own = |c: Option<&SeerrServerConfig>| {
            own_account
                && !engine.is_some_and(|e| {
                    c.map_or(mode == SeerrMode::Auto, |c| same_address(&c.address, e))
                })
        };
        let own = asks_own(config.as_ref());
        // Read once, up front: the page must know whether it has to ask for the password.
        let credentials = if own && engine.is_none() {
            None
        } else {
            auto()
        };
        {
            let mut g = self.lock();
            g.mode = mode;
            g.media_address = media_address.map(str::to_owned);
            g.asks_own = own;
            g.has_password = credentials.is_some() && !own;
            g.version += 1;
        }
        self.apply_link(LinkEvent::Begin(mode));
        let old = stored.clone().filter(|a| {
            mode == SeerrMode::Auto
                && engine.is_none()
                && is_leftover_of_search(media_address, config.as_ref(), &a.address)
        });
        let had = stored.clone();
        let mut given_up = false;
        if let (Some(old), Some(media)) = (&old, media_address) {
            let net = self.strict.as_ref().unwrap_or(&self.transport);
            let deciding = self.sessions.begin(old);
            // The session alone: signing in with the account is this page's own step below.
            let end = move_to_https(
                net,
                &self.jar,
                media,
                config.as_ref(),
                old,
                &AskAgain,
                || None,
            )
            .await;
            // The account may still sign in below; until then the others go on with the old session on https.
            deciding.end(&match &end {
                MoveEnd::Moved(moved) => MoveEnd::Waits(moved.access.clone()),
                other => other.clone(),
            });
            match end {
                MoveEnd::Moved(HttpsMove { access, .. }) | MoveEnd::Waits(access) => {
                    let refused = self
                        .start_on_https(is_admin, access.clone(), credentials)
                        .await;
                    self.settle_left(old, MoveEnd::Waits(access));
                    return refused;
                }
                MoveEnd::SignInAgain => given_up = true,
                MoveEnd::Stays => {}
            }
        }
        let stored = stored.filter(|_| !given_up);
        let allowed = |c: &SeerrServerConfig| match engine {
            Some(engine) => may_sign_in_at_engine(engine, Some(c), &c.address),
            None => may_sign_in_by_itself(media_address, Some(c), &c.address),
        };
        let blocked =
            mode == SeerrMode::Auto && config.as_ref().is_some_and(|c| c.trusted() && !allowed(c));
        // A session the search would not come back to: one of an http address an earlier search found, one an older version
        // stored without saying where the address came from, or one of another address than the server has now (found, or typed
        // by another profile). It is asked first, at its own address, and never lost unseen. Next to a Swiftly Engine one of a
        // Seerr the search found gives way to the Engine.
        let on_http = media_address.is_some_and(|m| has_scheme(m, "http"));
        let elsewhere = config.as_ref().is_some_and(|c| {
            (engine.is_none() || !c.is_found())
                && stored
                    .as_ref()
                    .is_some_and(|a| !same_address(&c.address, &a.address))
        });
        let unsure = mode == SeerrMode::Auto
            && (blocked || elsewhere || !config.as_ref().is_some_and(SeerrServerConfig::trusted));
        // An address of this device is what a test run left in the sync, unless the media server runs here too.
        let here = on_http && media_address.is_some_and(is_local_address);
        let stray = |address: &str| is_local_address(address) && !here;
        // Whether the stored session got no answer, and what the search found on https since then.
        let mut unanswered = false;
        let mut searched = None;
        if unsure && let Some(session) = stored.clone().filter(|a| !stray(&a.address)) {
            let known = config.clone().filter(|c| !elsewhere && !stray(&c.address));
            self.start_core(is_admin || known.is_none(), known, stored.clone(), || None)
                .await;
            // Still good: nothing to change. No answer: no verdict.
            let (works, silent) = match &self.lock().state {
                SeerrSetup::Connected { .. } => (true, false),
                SeerrSetup::Failed { .. } => (false, true),
                _ => (false, false),
            };
            unanswered = silent;
            // Something else takes over from a silent one by itself only where the rules say so: a Swiftly Engine, which answers
            // requests itself, and next to a server on https a Seerr on https from one on http. An address a person typed for
            // the server comes before both.
            let typed = config.as_ref().is_some_and(SeerrServerConfig::is_typed);
            let to_https = !on_http && has_scheme(&session.address, "http");
            let looks = silent && !typed && engine.is_none() && to_https;
            if looks {
                searched = self.find(media_address).await;
            }
            let gives_way = !typed && (engine.is_some() || searched.is_some());
            if works || (silent && !gives_way) {
                // Looked for a moment ago, and nothing was there.
                if silent && !looks {
                    self.offer_other(
                        media_address,
                        is_admin,
                        config.as_ref(),
                        Some(&session),
                        &session.address,
                    )
                    .await;
                }
                {
                    let mut g = self.lock();
                    g.forget_server_config = false;
                    g.forget_session = false;
                }
                if let Some(old) = &old {
                    self.settle_left(old, MoveEnd::Stays);
                }
                self.settle_link().await;
                return false;
            }
        }
        // An address of unknown origin that Seerr answers at: the page asks for the password there, nothing goes by itself.
        let mut confirm = None;
        let had_stored = stored.clone();
        let (is_admin, config, found, dropped_config) = match (mode, config) {
            (SeerrMode::Manual, config) => (true, config, None, false),
            (SeerrMode::Auto, Some(config)) if config.trusted() && !blocked => {
                (is_admin, Some(config), replaced, false)
            }
            (SeerrMode::Auto, untrusted) => {
                if searched.is_none() {
                    searched = self.find(media_address).await;
                }
                let mut config = searched.map(|found| with_headers_kept(found, untrusted.as_ref()));
                // A stored https address of unknown origin is asked before the search takes the server to http. Silent, it
                // stays the server's all the same: only this profile goes on where Seerr was found.
                let mut stores = true;
                if engine.is_none()
                    && let Some(old) = untrusted.as_ref().filter(|c| !stray(&c.address))
                    && config
                        .as_ref()
                        .is_some_and(|c| leaves_https(Some(old), &c.address))
                {
                    stores = false;
                    // The header for its gateway may stand in the ended session alone. Without it the gateway refuses, and the
                    // password would go to http by itself.
                    let headers = with_headers_of(Some(old.clone()), had.as_ref())
                        .map_or_else(Vec::new, |c| c.headers);
                    if is_seerr_behind(&self.transport, &old.address, &headers).await {
                        config = Some(old.clone());
                        confirm = SeerrServerConfig::typed(&old.address, &old.headers);
                    }
                }
                // Nothing found is no verdict: Seerr may be down, and other profiles still use the stored address and its
                // headers. Only a stray address of this device goes.
                let dropped = config.is_none() && untrusted.is_some_and(|c| stray(&c.address));
                // Not found: every user is asked for the address, not only the admin.
                (
                    is_admin || config.is_none(),
                    config.clone(),
                    config.filter(|_| stores),
                    dropped,
                )
            }
        };
        let dropped_session = mode == SeerrMode::Auto
            && had_stored.is_some_and(|a| {
                !config
                    .as_ref()
                    .is_some_and(|c| same_address(&c.address, &a.address))
            });
        // The automatic mode uses only an address it found or a person typed, and a session only for that address.
        let stored = match (mode, &config) {
            (SeerrMode::Auto, config) => stored.filter(|a| {
                config
                    .as_ref()
                    .is_some_and(|c| same_address(&c.address, &a.address))
            }),
            _ => stored,
        };
        // The search may have found another address than the stored one (the Engine itself).
        let own = asks_own(config.as_ref());
        let credentials = credentials
            .filter(|_| !own && confirm.is_none() && config.as_ref().is_none_or(allowed));
        {
            let mut g = self.lock();
            g.asks_own = own;
            g.has_password =
                confirm.is_none() && (g.has_password || (credentials.is_some() && !own));
        }
        let known = config.is_some();
        let asked = config.clone();
        // A session given up a moment ago still knows the headers for its host.
        let config = with_headers_of(config, had.as_ref());
        let refused = self
            .start_core(is_admin, config, stored, move || credentials)
            .await;
        {
            let mut g = self.lock();
            // Found while the stored session got no answer: the server's address changes only with a sign-in there.
            let signed_in = matches!(g.state, SeerrSetup::Connected { .. });
            if unanswered && !signed_in {
                g.offers = found.is_some();
                g.offered = found;
            } else if let Some(found) = found {
                g.to_store = Some(found);
            }
            if confirm.is_some() && !signed_in {
                g.offered = confirm;
            }
            g.forget_server_config = dropped_config;
            // A session that got no answer goes only when a new one is there. Seerr went away between the two questions: the
            // next opening asks again.
            g.forget_session = (dropped_session && (!unanswered || signed_in))
                || (given_up && known && !g.state.is_silent());
        }
        let silent = matches!(
            self.lock().state,
            SeerrSetup::Failed {
                cause: SignInCause::Unreachable | SignInCause::NoSeerr,
                ..
            }
        );
        if mode == SeerrMode::Auto
            && silent
            && let Some(asked) = asked
        {
            self.offer_other(
                media_address,
                is_admin,
                Some(&asked),
                had.as_ref(),
                &asked.address,
            )
            .await;
        }
        if let Some(old) = &old {
            let end = if given_up {
                MoveEnd::SignInAgain
            } else {
                MoveEnd::Stays
            };
            self.settle_left(old, end);
        }
        self.settle_link().await;
        refused
    }

    /// Seerr does not answer at `silent_at`, where the page asked it: where it is now, at the address the server has by now
    /// (`config`) or where the search finds it. That is only offered: the page shows the address and asks for the password.
    /// Nothing is signed in or stored by itself, and nothing is forgotten, because the old one may just be down. Next to a
    /// Swiftly Engine nothing is looked for.
    async fn offer_other(
        &self,
        media_address: Option<&str>,
        is_admin: bool,
        config: Option<&SeerrServerConfig>,
        session: Option<&SeerrAccess>,
        silent_at: &str,
    ) {
        let seen = self.version();
        let mut other = None;
        if let Some(c) = config
            && c.trusted()
            && !same_address(&c.address, silent_at)
            && may_sign_in_by_itself(media_address, Some(c), &c.address)
            && is_seerr_behind(&self.transport, &c.address, &c.headers).await
        {
            other = Some(c.clone());
        }
        let engine = self.lock().engine;
        if other.is_none() && !engine {
            let found = self.find(media_address).await;
            other = found.filter(|f| !same_address(&f.address, silent_at));
        }
        // Another profile or a sign-in meanwhile: the answer is not for it.
        if self.version() != seen {
            return;
        }
        let Some(other) = other else {
            return;
        };
        // An address a person typed for the server stays the server's, and so does one on https next to a find on http; only
        // this profile's session is elsewhere then.
        let keep = config != Some(&other)
            && !config.is_some_and(SeerrServerConfig::is_typed)
            && !leaves_https(config, &other.address);
        let offer = with_headers_of(Some(other.clone()), session);
        self.begin(is_admin, offer, None);
        let mut g = self.lock();
        g.offered = keep.then_some(other);
        g.offers = true;
    }

    /// Keeps what opening the page made of the http session `old`; `end` where the screen came to no verdict of its own.
    fn settle_left(&self, old: &SeerrAccess, end: MoveEnd) {
        let mut g = self.lock();
        let moved = match &g.state {
            SeerrSetup::Connected { access, .. } if has_scheme(&access.address, "https") => {
                SeerrServerConfig::found(&access.address).map(|config| {
                    MoveEnd::Moved(HttpsMove {
                        access: access.clone(),
                        config,
                    })
                })
            }
            _ => None,
        };
        let end = match moved {
            Some(moved) => moved,
            None if g.forget_session => MoveEnd::SignInAgain,
            None => end,
        };
        g.left = Some((old.clone(), end));
    }

    /// The http session an earlier search left and what opening the page made of it, for
    /// [`MovedSessions`](swiftly_seerr::MovedSessions): the pages built with it do not go on over http. `None` when there was
    /// none, and after a sign-in by hand.
    pub fn left(&self) -> Option<(SeerrAccess, MoveEnd)> {
        self.lock().left.clone()
    }

    /// Goes on with the old session at the address of Seerr on https. Kept there once Seerr takes it; forgotten once Seerr
    /// says no; no answer changes nothing in the store.
    async fn start_on_https(
        &self,
        is_admin: bool,
        access: SeerrAccess,
        credentials: Option<SignInKind>,
    ) -> bool {
        let config = SeerrServerConfig::found(&access.address);
        let refused = self
            .start_core(is_admin, config.clone(), Some(access), move || credentials)
            .await;
        {
            let mut g = self.lock();
            if matches!(g.state, SeerrSetup::Connected { .. }) {
                g.to_store = config;
            }
            g.forget_server_config = false;
            g.forget_session = !g.state.is_silent();
        }
        self.settle_link().await;
        refused
    }

    /// The Seerr next to the media server, as the configuration to keep. A Swiftly Engine is that itself.
    async fn find(&self, media_address: Option<&str>) -> Option<SeerrServerConfig> {
        if self.lock().engine {
            return SeerrServerConfig::found(media_address?);
        }
        let found = swiftly_seerr::link::detect(&self.transport, media_address?).await?;
        SeerrServerConfig::found(&found)
    }

    async fn start_core(
        &self,
        is_admin: bool,
        config: Option<SeerrServerConfig>,
        stored: Option<SeerrAccess>,
        auto: impl FnOnce() -> Option<SignInKind> + Send,
    ) -> bool {
        let looked_up = stored.clone();
        if self.begin(is_admin, config, stored)
            && let Some(access) = looked_up
        {
            let seen = self.version();
            let state = check_session::<T, J>(&self.transport, &access).await;
            // A profile switch while Seerr was answering: the answer belongs to the old profile.
            if self.version() != seen {
                return false;
            }
            self.apply(SetupEvent::Checked { state, access });
            // Seerr said no (401/403): the session is dead. An unreachable Seerr is no verdict.
            if matches!(self.lock().state, SeerrSetup::NotConnected { .. }) {
                self.forget_stored();
            }
        }
        let known = match self.lock().state.clone() {
            SeerrSetup::NotConnected {
                entry: AddressEntry::Known { address, .. },
            } => Some(address),
            _ => None,
        };
        let quick_connect = self.lock().quick_connect;
        if quick_connect && known.is_some() {
            // No password exists for this user: say why, ask for it once (never stored).
            self.apply(SetupEvent::NoMediaPassword);
            return false;
        }
        if let Some(address) = known
            && let Some(kind) = auto()
        {
            let password = matches!(kind, SignInKind::Jellyfin { .. });
            self.run(Attempt::Automatic, &address, kind).await;
            return password
                && matches!(
                    self.lock().state,
                    SeerrSetup::Failed {
                        cause: SignInCause::NotViaMediaServer | SignInCause::Wrong(_),
                        ..
                    }
                );
        }
        false
    }

    /// The user signs in. The address comes from the per-server configuration when there is one (the
    /// typed text and `headers` are then ignored); the admin's first sign-in uses what was typed.
    pub async fn sign_in(&self, typed: &str, headers: &[OwnHeader], kind: SignInKind) {
        {
            let mut g = self.lock();
            g.left = None;
            // Said when the page opened; what is stored after a sign-in is the new address and session.
            g.forget_server_config = false;
            g.forget_session = false;
        }
        self.sign_in_core(typed, headers, kind).await;
        let failed = self.connection().is_none();
        // The form says what went wrong; the session it was opened next to still answers.
        if failed && self.lock().standing {
            return;
        }
        self.lock().standing = false;
        self.settle_link().await;
    }

    async fn sign_in_core(&self, typed: &str, headers: &[OwnHeader], kind: SignInKind) {
        let entry = self.lock().state.entry().clone();
        match entry {
            AddressEntry::NotSetUp => {}
            AddressEntry::Known { address, .. } => {
                self.run(Attempt::By(kind.method()), &address, kind).await;
            }
            AddressEntry::Ask => {
                if Seerr::addresses(typed).is_empty() {
                    self.apply(SetupEvent::Try(Attempt::By(kind.method())));
                    self.apply(SetupEvent::Failed(SignInCause::BadAddress));
                    return;
                }
                self.lock().config = SeerrServerConfig::typed(typed, headers);
                self.run(Attempt::By(kind.method()), typed, kind).await;
            }
        }
    }

    async fn run(&self, attempt: Attempt, typed: &str, kind: SignInKind) {
        if !self.apply(SetupEvent::Try(attempt)) {
            return;
        }
        let (asked, headers) = {
            let g = self.lock();
            (
                matches!(
                    &g.state,
                    SeerrSetup::SigningIn {
                        entry: AddressEntry::Ask,
                        ..
                    }
                ),
                g.config
                    .as_ref()
                    .map(|c| c.headers.clone())
                    .unwrap_or_default(),
            )
        };
        let seen = self.version();
        let result = sign_in(&self.transport, &self.jar, typed, &kind, &headers).await;
        // A profile switch while Seerr was answering: drop the late answer, never store it for the new profile.
        if self.version() != seen {
            return;
        }
        match result {
            Ok(access) => {
                {
                    let mut g = self.lock();
                    // Typed just now, or signed in to by hand where it does not go by itself: the person's choice
                    // from here on, so an ended session does not ask again.
                    let chosen = attempt != Attempt::Automatic
                        && !may_sign_in_by_itself(
                            g.media_address.as_deref(),
                            g.config.as_ref(),
                            &access.address,
                        );
                    let offered = g.offered.take();
                    if asked || chosen {
                        g.to_store = Some(SeerrServerConfig::of(&access));
                    } else if let Some(offered) = offered {
                        g.to_store = Some(offered);
                    }
                }
                self.apply(SetupEvent::Signed(access));
                self.remember();
            }
            Err(cause) => {
                self.apply(SetupEvent::Failed(cause));
            }
        }
    }

    /// "Adresse ändern": the form for another address. Next to a session that works nothing is disconnected: the host keeps it, and
    /// only a sign-in that worked takes its place.
    pub fn edit_address(&self) -> bool {
        let standing = self.connection().is_some();
        let moved = self.apply(SetupEvent::EditAddress);
        if moved && standing {
            self.lock().standing = true;
        }
        moved
    }

    /// "Trennen": back to the form; the platform cookies of the address are forgotten here. The host deletes its stored session.
    pub fn disconnect(&self) -> bool {
        // A still-valid cookie in the platform store would stop Seerr from issuing a new session at the next sign-in.
        if let Some(access) = self.connection()
            && let Ok(url) = swiftly_net::Url::parse(&access.address)
        {
            self.jar.forget(&url);
        }
        let moved = self.apply(SetupEvent::Disconnect);
        if moved {
            self.forget_stored();
            let mode = self.lock().mode;
            self.apply_link(LinkEvent::Disconnect(mode));
        }
        moved
    }

    /// The session to keep once connected.
    pub fn connection(&self) -> Option<SeerrAccess> {
        match &self.lock().state {
            SeerrSetup::Connected { access, .. } => Some(access.clone()),
            _ => None,
        }
    }

    /// What the screen shows.
    pub fn info(&self) -> SeerrSetupInfo {
        let g = self.lock();
        let t = &self.words;
        let (phase, entry) = match &g.state {
            SeerrSetup::NotConnected { entry } | SeerrSetup::Impossible { entry, .. } => {
                (SetupPhase::NotConnected, entry)
            }
            SeerrSetup::SigningIn { entry, .. } => (SetupPhase::SigningIn, entry),
            SeerrSetup::Failed { entry, .. } => (SetupPhase::Failed, entry),
            SeerrSetup::Connected { entry, .. } => (SetupPhase::Connected, entry),
        };
        let (entry_kind, known, can_edit_address) = match entry {
            AddressEntry::Ask => (SetupEntry::AskAddress, None, false),
            AddressEntry::Known { address, editable } => {
                (SetupEntry::KnownAddress, Some(address.clone()), *editable)
            }
            AddressEntry::NotSetUp => (SetupEntry::NotSetUp, None, false),
        };
        let address = match &g.state {
            SeerrSetup::Connected { access, .. } => Some(access.address.clone()),
            _ => known,
        };
        let forms = matches!(phase, SetupPhase::NotConnected | SetupPhase::Failed)
            && entry_kind != SetupEntry::NotSetUp;
        SeerrSetupInfo {
            version: g.version,
            phase,
            entry: entry_kind,
            address,
            can_edit_address,
            methods: if forms {
                vec![
                    SetupMethodRow {
                        method: SignInMethod::Jellyfin,
                        title: t.t("Mit Jellyfin-Konto"),
                        user_label: Some(t.t("Name")),
                        needs_password: true,
                        password_required: false,
                    },
                    SetupMethodRow {
                        method: SignInMethod::Local,
                        title: t.t("Mit E-Mail und Passwort"),
                        user_label: Some(t.t("E-Mail")),
                        needs_password: true,
                        password_required: true,
                    },
                    SetupMethodRow {
                        method: SignInMethod::Plex,
                        title: t.t("Mit Plex"),
                        user_label: None,
                        needs_password: false,
                        password_required: false,
                    },
                ]
            } else {
                Vec::new()
            },
            busy: match &g.state {
                SeerrSetup::SigningIn {
                    attempt: Attempt::Session,
                    ..
                } => Some(t.t("Prüfe die Anmeldung…")),
                SeerrSetup::SigningIn { .. } => Some(t.t("Melde an…")),
                _ => None,
            },
            error: match &g.state {
                SeerrSetup::Failed { cause, .. } => Some(cause_text(t, cause)),
                _ => None,
            },
            not_set_up: (entry_kind == SetupEntry::NotSetUp).then(|| {
                t.t("Seerr ist für diesen Server noch nicht eingerichtet. Das kann nur, wer den Server verwaltet.")
            }),
            server_config: g.to_store.as_ref().map(SeerrServerConfig::to_json),
            forget_server_config: g.forget_server_config,
            forget_session: g.forget_session,
            moved: matches!(g.state, SeerrSetup::Connected { .. })
                && matches!(g.left, Some((_, MoveEnd::Moved(_)))),
            quick_connect_note: (forms && g.quick_connect).then(|| {
                t.t("Mit Quick Connect angemeldet: Seerr braucht einmal dein Passwort.")
            }),
        }
    }
}
