//! The Seerr connection behind the Settings page (`SeerrModel.swift`): connect with address, name and password,
//! show the session state, disconnect. The page talks to [`SeerrLink`]; the demo uses [`ScriptedSeerr`], the real app
//! [`LiveSeerr`] over `swiftly-seerr` (the session is kept per server in `settings.json` under `seerr|<server>` and travels with the settings sync, never the password).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use swiftly_jellyfin::OwnHeader;
use swiftly_net::ErrorKind;
use swiftly_seerr::{
    NoCookies, SeerrAccess, SeerrMode, SeerrServerConfig, SeerrSessionState, SignInKind,
    SignInMethod,
};
use swiftly_vm::{
    LinkState, SeerrLinkInfo, SeerrModeRow, SeerrSetupInfo, SeerrSetupVm, SetupEntry,
    SetupMethodRow, SetupPhase,
};

/// The shared transport of the app as an owned value for the client.
pub struct Shared(pub(crate) Arc<crate::net::AppTransport>);

impl swiftly_net::HttpTransport for Shared {
    async fn send(
        &self,
        request: swiftly_net::HttpRequest,
    ) -> Result<swiftly_net::HttpResponse, ErrorKind> {
        self.0.send(request).await
    }
}

/// What the page shows about the connection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeerrConn {
    /// A session is stored.
    pub connected: bool,
    /// The Swiftly Engine answers itself with the account's own token: no connection a person made, so none to end, only
    /// "Adresse ändern" for a Seerr of one's own.
    pub by_engine: bool,
    /// Its address.
    pub address: String,
    /// "Aktiv", "Sitzung abgelaufen" or "Seerr nicht erreichbar" (empty until looked up).
    pub session: String,
    /// A connect is running ("Verbinde…").
    pub busy: bool,
    /// The last error, in German.
    pub error: Option<String>,
}

/// The last check found the stored Seerr session gone and signing in again did not bring it back: the requests side hides
/// until a sign-in works (a stored address alone is no sign-in; the Mac's `SeerrModel.refused`).
static REFUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the requests side is hidden because the stored session is refused.
pub fn session_refused() -> bool {
    REFUSED.load(std::sync::atomic::Ordering::SeqCst)
}

/// Says whether the stored session is refused. An account that has just become active starts with `false`: what Seerr said
/// about the one before is no word about this one.
pub fn set_session_refused(refused: bool) {
    REFUSED.store(refused, std::sync::atomic::Ordering::SeqCst);
}

/// The connection as the Settings page uses it.
pub trait SeerrLink {
    /// The current state (polled every frame; cheap).
    fn state(&self) -> SeerrConn;
    /// The manual sign-in in one of the core's ways (`SeerrSetupVm::sign_in`); the result shows in
    /// [`state`](SeerrLink::state) and [`status`](SeerrLink::status). `name` is the media server name or the Seerr
    /// e-mail; the Plex way needs neither name nor password (the token is the account's).
    fn sign_in(
        &self,
        way: SignInMethod,
        address: &str,
        name: &str,
        password: &str,
        headers: Vec<(String, String)>,
    );
    /// "Adresse ändern": the core asks for the address again. What the Swiftly Engine answers itself goes on meanwhile.
    fn edit_address(&self) {}
    /// Removes the stored session (nothing changes at Seerr itself).
    fn disconnect(&self);
    /// Looks the stored session up again when the page opens (`seerr.lookUp()`), so the row says "Aktiv" or why not.
    fn look_up(&self) {}
    /// What the core's sign-in screen (`SeerrSetupVm`) says for the status row and the mode picker; `None` where the link has
    /// no such screen.
    fn status(&self) -> Option<SeerrStatus> {
        None
    }
    /// Opens the core's screen in `mode`: checks the session, looks for Seerr next to the media server, signs in.
    fn open(&self, _mode: SeerrMode) {}
    /// The mode in force (`seerrModus` of the active server), automatic until a person chose.
    fn mode(&self) -> SeerrMode {
        SeerrMode::Auto
    }
    /// Keeps the mode (`seerrModus` + the server's suffix, synced with the profile).
    fn set_mode(&self, _mode: SeerrMode) {}
    /// Whether the settings show anything of requests: not at a Swiftly Engine where they do not work, or that has not answered yet
    /// ([`Core::requests_in_settings`]).
    fn offered(&self) -> bool {
        true
    }
    /// Automatic mode's one sign-in: the address when the core asked for it, the password when none is stored.
    fn sign_in_auto(&self, _address: &str, _password: &str) {}
}

/// What the status row shows: the core's `SeerrLinkInfo` and whether the first attempt has ended (until then the page says
/// "Sucht Seerr…", never a half-way state).
#[derive(Clone, Debug, PartialEq)]
pub struct SeerrStatus {
    /// The core's words and states.
    pub info: SeerrLinkInfo,
    /// The first automatic attempt has ended.
    pub opened: bool,
    /// The last sign-in failed with this sentence.
    pub error: Option<String>,
    /// The core's sign-in form: which address, which ways to sign in.
    pub setup: SeerrSetupInfo,
    /// The active account has a plex.tv token, so "Mit Plex" is offered.
    pub plex: bool,
    /// The form stands in place of the connection the Swiftly Engine answers itself, until a sign-in there worked.
    pub changing: bool,
}

impl SeerrStatus {
    /// The ways to sign in as rows. "Mit Plex" only with a plex.tv token (`SeerrSetupFlow.methods`).
    pub fn ways(&self) -> Vec<&SetupMethodRow> {
        let all = self.setup.methods.iter();
        all.filter(|m| m.method != SignInMethod::Plex || self.plex)
            .collect()
    }

    /// The chosen way, else the first one.
    pub fn way(&self, chosen: Option<SignInMethod>) -> Option<&SetupMethodRow> {
        let ways = self.ways();
        let hit = ways.iter().find(|m| Some(m.method) == chosen);
        hit.or(ways.first()).copied()
    }

    /// Everything `row` needs is typed; `fields` are address, name and password (the address only where the core asks
    /// for it).
    pub fn ready(&self, row: &SetupMethodRow, fields: &[String; 3]) -> bool {
        (self.setup.entry != SetupEntry::AskAddress || !fields[0].is_empty())
            && (row.user_label.is_none() || !fields[1].is_empty())
            && (!row.password_required || !fields[2].is_empty())
    }

    /// A call is on its way: the page shows the loading line in place of the form.
    pub fn working(&self) -> bool {
        !self.opened || self.setup.phase == SetupPhase::SigningIn
    }
}

/// The German word of a session state (`SeerrSettingsView.sessionText`).
pub fn session_word(s: SeerrSessionState) -> &'static str {
    match s {
        SeerrSessionState::Valid => swiftly_l10n::tr("Aktiv"),
        SeerrSessionState::Invalid => swiftly_l10n::tr("Sitzung abgelaufen"),
        SeerrSessionState::Unreachable => swiftly_l10n::tr("Seerr nicht erreichbar"),
    }
}

/// The scripted Seerr of the demo: a password of "falsch" fails, anything else connects.
#[derive(Default)]
pub struct ScriptedSeerr {
    conn: Mutex<SeerrConn>,
    mode: Mutex<Option<SeerrMode>>,
    /// The address set up for the server, if any.
    known: Mutex<Option<String>>,
    plex: bool,
}

impl ScriptedSeerr {
    /// The account has a plex.tv token.
    #[must_use]
    pub fn with_plex(mut self) -> ScriptedSeerr {
        self.plex = true;
        self
    }

    /// The core's form as it opens with the known address; the words and the ways are the core's own.
    fn form(&self) -> SeerrSetupInfo {
        let vm = SeerrSetupVm::new(NoNet, NoCookies, &swiftly_l10n::current_locale().tag());
        let known = self.known.lock().ok().and_then(|g| g.clone());
        let config = known.and_then(|a| SeerrServerConfig::typed(&a, &[]));
        vm.begin(true, config, None);
        vm.info()
    }
}

/// The transport of the scripted form, which never asks anything.
struct NoNet;

impl swiftly_net::HttpTransport for NoNet {
    async fn send(
        &self,
        _: swiftly_net::HttpRequest,
    ) -> Result<swiftly_net::HttpResponse, ErrorKind> {
        Err(ErrorKind::Network { code: -1009 })
    }
}

/// The two rows of the mode picker in the core's words.
fn mode_rows() -> Vec<SeerrModeRow> {
    vec![
        SeerrModeRow {
            mode: SeerrMode::Auto,
            title: swiftly_l10n::tr("Automatisch").into(),
        },
        SeerrModeRow {
            mode: SeerrMode::Manual,
            title: swiftly_l10n::tr("Manuell").into(),
        },
    ]
}

impl SeerrLink for ScriptedSeerr {
    fn status(&self) -> Option<SeerrStatus> {
        let conn = self.state();
        let mode = self.mode();
        let (state, status, detail) = if conn.connected {
            (
                LinkState::SignedIn,
                swiftly_l10n::tr("Angemeldet").to_owned(),
                None,
            )
        } else if mode == SeerrMode::Manual {
            (
                LinkState::Manual,
                swiftly_l10n::tr("Nicht angemeldet").to_owned(),
                None,
            )
        } else {
            (
                LinkState::NeedsAddress,
                swiftly_l10n::tr("Seerr nicht gefunden").to_owned(),
                Some(swiftly_l10n::tr("Swiftly hat bei deinem Server kein Seerr gefunden. Gib die Adresse ein, danach meldet Swiftly dich mit deinem Jellyfin-Konto an.").to_owned()),
            )
        };
        Some(SeerrStatus {
            info: SeerrLinkInfo {
                asks_address: state == LinkState::NeedsAddress,
                asks_password: state == LinkState::NeedsAddress,
                state,
                mode,
                user: None,
                status,
                detail,
                address: conn.connected.then(|| conn.address.clone()),
                modes: mode_rows(),
            },
            opened: true,
            error: conn.error,
            setup: self.form(),
            plex: self.plex,
            changing: false,
        })
    }
    fn mode(&self) -> SeerrMode {
        self.mode
            .lock()
            .ok()
            .and_then(|g| *g)
            .unwrap_or(SeerrMode::Auto)
    }
    fn set_mode(&self, mode: SeerrMode) {
        if let Ok(mut g) = self.mode.lock() {
            *g = Some(mode);
        }
    }
    fn sign_in_auto(&self, address: &str, password: &str) {
        self.sign_in(SignInMethod::Jellyfin, address, "", password, vec![]);
    }
    fn state(&self) -> SeerrConn {
        self.conn.lock().map(|g| g.clone()).unwrap_or_default()
    }
    fn sign_in(
        &self,
        _way: SignInMethod,
        address: &str,
        _name: &str,
        password: &str,
        _headers: Vec<(String, String)>,
    ) {
        let mut known = self
            .known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut s = self
            .conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if password == "falsch" {
            s.error = Some(swiftly_l10n::tr("Name oder Passwort stimmen nicht.").into());
        } else {
            // As in the core: a set up address counts, the typed one only without it.
            let at = known.clone().unwrap_or_else(|| {
                swiftly_seerr::Seerr::address(address).unwrap_or_else(|| address.to_owned())
            });
            *known = Some(at.clone());
            *s = SeerrConn {
                connected: true,
                by_engine: false,
                address: at,
                session: swiftly_l10n::tr("Aktiv").into(),
                busy: false,
                error: None,
            };
        }
    }
    fn edit_address(&self) {
        if let Ok(mut g) = self.known.lock() {
            *g = None;
        }
    }
    fn disconnect(&self) {
        *self
            .conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = SeerrConn::default();
    }
}

/// Seerr over the real transport; the stored session lives in the settings file.
pub struct LiveSeerr {
    core: Arc<crate::live::Core>,
    now: Arc<Mutex<SeerrConn>>,
    /// The core's sign-in screen of the page that is open, and whether its first run has ended.
    setup: Mutex<Option<Setup>>,
}

/// One opening of the core's screen.
struct Setup {
    vm: Arc<SeerrSetupVm<Shared, NoCookies>>,
    opened: Arc<AtomicBool>,
    /// The account has a plex.tv token (read once: the page asks every frame).
    plex: bool,
    /// "Adresse ändern" next to what the Swiftly Engine answers itself. Opening the page again takes it back.
    changing: Arc<AtomicBool>,
}

impl LiveSeerr {
    /// Reads the stored session and checks it in the background.
    pub fn new(core: Arc<crate::live::Core>) -> LiveSeerr {
        let now = Arc::new(Mutex::new(SeerrConn::default()));
        let stored = core.seerr_stored();
        let link = LiveSeerr {
            core,
            now,
            setup: Mutex::new(None),
        };
        link.check(stored);
        link
    }

    /// Shows the stored session as connected and asks Seerr in the background whether it still works.
    fn check(&self, stored: Option<SeerrAccess>) {
        if LiveSeerr::engine_answers(&self.core, &self.now) {
            return;
        }
        let Some(access) = stored else { return };
        REFUSED.store(false, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut s) = self.now.lock() {
            *s = SeerrConn {
                connected: true,
                address: access.address.clone(),
                ..SeerrConn::default()
            };
        }
        let (out, core) = (Arc::clone(&self.now), Arc::clone(&self.core));
        let owner = core.active_entry().map(|e| e.key);
        self.core.spawn(async move {
            // The start may still be deciding; the session it settles on is the one to check.
            core.seerr_start.wait().await;
            // Again when another session took the place of the one that was asked about.
            for _ in 0..3 {
                if LiveSeerr::check_once(&core, owner.as_deref(), &out).await {
                    return;
                }
            }
        });
    }

    /// At a Swiftly Engine that said whether it has requests, nothing else is asked: off, nothing is connected, and no stored
    /// session or password is tried or given up; on, the Engine takes the account's own token. `false`: the stored session counts.
    fn engine_answers(core: &crate::live::Core, out: &Mutex<SeerrConn>) -> bool {
        let conn = if !core.requests_offered() {
            SeerrConn::default()
        } else if let Some(own) = core.seerr_at_engine() {
            SeerrConn {
                connected: true,
                by_engine: true,
                address: own.address,
                session: session_word(SeerrSessionState::Valid).into(),
                ..SeerrConn::default()
            }
        } else {
            return false;
        };
        REFUSED.store(false, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut s) = out.lock()
            && !s.busy
        {
            *s = conn;
        }
        true
    }

    /// The active account and the session to go on with, read now. `None`: another account is active (it has its own
    /// check), or this one is not signed in to Seerr any more, and then nothing is shown as connected.
    fn still(
        core: &crate::live::Core,
        owner: Option<&str>,
        out: &Mutex<SeerrConn>,
    ) -> Option<(Option<crate::live_accounts::Entry>, SeerrAccess)> {
        let (account, stored) = core.seerr_now();
        if account.as_ref().map(|e| e.key.as_str()) != owner {
            return None;
        }
        if stored.is_none()
            && let Ok(mut s) = out.lock()
            && !s.busy
        {
            *s = SeerrConn::default();
        }
        Some((account, stored?))
    }

    /// At a Swiftly Engine that offers requests, a Seerr of one's own is asked whether its session is still good, without a page:
    /// refused, the Engine answers from then on. Asked again until there was an answer.
    pub(crate) async fn prove(core: &Arc<crate::live::Core>) {
        core.seerr_start.wait().await;
        if core.seerr_unproven().is_none() {
            return;
        }
        let owner = core.active_entry().map(|e| e.key);
        let _ = LiveSeerr::check_once(core, owner.as_deref(), &Mutex::default()).await;
    }

    /// Asks about the stored session once and shows the answer. `false`: another session was stored meanwhile, nothing of
    /// the answer was kept.
    async fn check_once(
        core: &Arc<crate::live::Core>,
        owner: Option<&str>,
        out: &Mutex<SeerrConn>,
    ) -> bool {
        if LiveSeerr::engine_answers(core, out) {
            return true;
        }
        // Not moved at the start (no answer then): tried again here, without a word.
        let moved = match crate::seerr_start::Move::needed(core) {
            Some(job) => job.run().await,
            None => None,
        };
        // Read after every wait: the password of one account must never meet the session of another.
        let Some((account, access)) = LiveSeerr::still(core, owner, out) else {
            return true;
        };
        if moved.as_ref() == Some(&access) {
            REFUSED.store(false, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut s) = out.lock() {
                s.connected = true;
                s.session = session_word(SeerrSessionState::Valid).into();
                s.address = access.address;
            }
            return true;
        }
        // The stored session is checked; when it ran out, Seerr signs in by itself with the account's stored
        // password (read only now). A refused password is deleted and the form asks once by hand.
        let account = account.filter(|e| e.kind != swiftly_jellyfin::ServerKind::Plex);
        let config = LiveSeerr::config_of(core);
        // Behind the start's decision: a session whose Seerr is on https is not asked about over http.
        let media_user = account
            .as_ref()
            .and_then(|e| core.seerr_media_user(e))
            .unwrap_or_default();
        let (end, whose) = swiftly_seerr::auto_sign_in_for(
            &crate::seerr_start::Seated::of(core),
            &NoCookies,
            &access.address,
            account.as_ref().map_or("", |e| e.name.as_str()),
            &media_user,
            Some(access.clone()),
            || {
                let e = account.as_ref()?;
                // A Seerr account of its own: the page asks, instead of another account taking its place.
                if core.seerr_own_account(e, &access.address) {
                    return None;
                }
                // Not over http when the media server is on https, unless a person typed the address. Next to a Swiftly
                // Engine only to the Engine or a typed address.
                let may = if core.lives_at_engine(e) {
                    swiftly_seerr::may_sign_in_at_engine(
                        &e.server,
                        config.as_ref(),
                        &access.address,
                    )
                } else {
                    swiftly_seerr::may_sign_in_by_itself(
                        Some(&e.server),
                        config.as_ref(),
                        &access.address,
                    )
                };
                may.then(|| core.seerr_password(&e.server, &e.name))
                    .flatten()
            },
            // The person's own headers for Seerr: without them a gateway in front refuses, and the password would be deleted.
            &access.headers,
        )
        .await;
        // The answer is about `access`: another account, a disconnect or another session leaves it behind.
        match LiveSeerr::still(core, owner, out) {
            None => return true,
            Some((_, now)) if now != access => return false,
            Some(_) => {}
        }
        if let Some(e) = &account {
            core.seerr_owner_learn(e, whose);
        }
        let refused = !matches!(
            &end,
            swiftly_seerr::AutoSignIn::SignedIn(_) | swiftly_seerr::AutoSignIn::Unreachable
        );
        let (word, shown) = match end {
            swiftly_seerr::AutoSignIn::SignedIn(a) => {
                if a != access {
                    core.seerr_set_by_app(&a);
                }
                core.seerr_engine.heard(&a, true);
                (swiftly_l10n::tr("Aktiv"), a.address)
            }
            swiftly_seerr::AutoSignIn::Refused => {
                if let Some(e) = &account {
                    core.seerr_password_forget(&e.server, &e.name);
                }
                (
                    session_word(SeerrSessionState::Invalid),
                    access.address.clone(),
                )
            }
            swiftly_seerr::AutoSignIn::Unreachable => (
                session_word(SeerrSessionState::Unreachable),
                access.address.clone(),
            ),
            _ => (
                session_word(SeerrSessionState::Invalid),
                access.address.clone(),
            ),
        };
        if refused {
            core.seerr_engine.heard(&access, false);
            // Next to a Swiftly Engine that has requests, that one answers now; the stored connection stays.
            if LiveSeerr::engine_answers(core, out) {
                return true;
            }
        }
        REFUSED.store(refused, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut s) = out.lock() {
            s.session = word.into();
            s.address = shown;
            s.connected = !refused;
        }
        true
    }
}

impl LiveSeerr {
    /// The settings key of one per-server value (`seerrServer`, `seerrModus` + the suffix with its `|`).
    fn key(&self, base: &str) -> String {
        format!("{base}{}", self.core.seerr_suffix())
    }

    /// Where Seerr is for the active server, as stored.
    pub(crate) fn config_of(core: &crate::live::Core) -> Option<SeerrServerConfig> {
        use swiftly_settings::{KeyValueStore, Value};
        let key = format!("seerrServer{}", core.seerr_suffix());
        match core.settings.get(&key) {
            Some(Value::Data(d)) => SeerrServerConfig::from_json(&d),
            _ => None,
        }
    }

    /// Takes over what the core's screen ended with: a found or typed address for the server, a dropped one, the session.
    /// A session on http the opened page moved or gave up goes as at the start: the settings sync is not told, and the
    /// screens built with it do not go on over http. `by_hand`: a person signed in, the page did not just open.
    fn keep(
        core: &crate::live::Core,
        vm: &SeerrSetupVm<Shared, NoCookies>,
        key: &str,
        by_hand: bool,
    ) {
        use swiftly_settings::{KeyValueStore, Value};
        let info = vm.info();
        if let Some(json) = info.server_config {
            crate::store::set_logged(&*core.settings, key, Value::Data(json.into_bytes()));
        }
        if info.forget_server_config {
            crate::store::logged(key, core.settings.remove(key));
        }
        // Opened with the Engine's own session: a refusal there says nothing about the stored one.
        if info.forget_session && core.seerr_at_engine().is_none() {
            core.seerr_drop();
        }
        if let Some((old, end)) = vm.left() {
            core.seerr_start.keep(&old, &end);
        }
        if let Some(access) = vm.connection()
            && core.seerr_stored().as_ref() != Some(&access)
            && !core.seerr_is_engines(&access)
        {
            if info.moved {
                core.seerr_moved(&access);
            } else if by_hand {
                core.seerr_set(Some(&access));
            } else {
                core.seerr_set_by_app(&access);
            }
        }
    }

    /// The core's screen of the open page.
    fn screen(&self) -> Option<Arc<SeerrSetupVm<Shared, NoCookies>>> {
        let g = self.setup.lock().ok()?;
        g.as_ref().map(|s| Arc::clone(&s.vm))
    }

    /// The screen ended with a session: the page and the requests side show it.
    fn signed_in(
        core: &crate::live::Core,
        vm: &SeerrSetupVm<Shared, NoCookies>,
        now: &Mutex<SeerrConn>,
    ) {
        let Some(access) = vm.connection() else {
            return;
        };
        REFUSED.store(false, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut s) = now.lock() {
            *s = SeerrConn {
                connected: true,
                by_engine: core.seerr_is_engines(&access),
                address: access.address,
                session: fresh_session_word(&core.settings).into(),
                busy: false,
                error: None,
            };
        }
    }
}

impl SeerrLink for LiveSeerr {
    fn status(&self) -> Option<SeerrStatus> {
        let g = self.setup.lock().ok()?;
        let setup = g.as_ref()?;
        let conn = self.state();
        let form = setup.vm.info();
        let opened = setup.opened.load(Ordering::SeqCst);
        let mut info = setup.vm.link_info();
        // Nobody types a password for an address the page does not show: it stands in the line above the field.
        if info.asks_password
            && let Some(address) = &info.address
        {
            info.detail = Some(match info.detail.take() {
                Some(why) => format!("{why} {address}"),
                None => address.clone(),
            });
        }
        Some(SeerrStatus {
            info,
            opened,
            error: form.error.clone().or(conn.error),
            // Over as soon as a Seerr of one's own took over. Asked for while the page was still looking, it waits for that.
            changing: conn.by_engine
                && (!opened || form.phase != SetupPhase::Connected)
                && setup.changing.load(Ordering::SeqCst),
            setup: form,
            plex: setup.plex,
        })
    }
    fn mode(&self) -> SeerrMode {
        use swiftly_settings::{KeyValueStore, Value};
        let v = match self.core.settings.get(&self.key("seerrModus")) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        };
        SeerrMode::from_setting(v.as_deref())
    }
    fn set_mode(&self, mode: SeerrMode) {
        use swiftly_settings::Value;
        crate::store::set_logged(
            &*self.core.settings,
            &self.key("seerrModus"),
            Value::Str(mode.setting().to_owned()),
        );
    }
    fn open(&self, mode: SeerrMode) {
        let vm = SeerrSetupVm::new(
            Shared(Arc::clone(&self.core.net)),
            NoCookies,
            &swiftly_l10n::current_locale().tag(),
        );
        let vm = vm.with_sessions(self.core.seerr_start.sessions());
        let vm = Arc::new(vm.with_strict(self.core.strict_net().map(Shared)));
        let opened = Arc::new(AtomicBool::new(false));
        let changing = Arc::new(AtomicBool::new(false));
        if let Ok(mut g) = self.setup.lock() {
            *g = Some(Setup {
                vm: Arc::clone(&vm),
                opened: Arc::clone(&opened),
                plex: self.core.plex_account_token().is_some(),
                changing: Arc::clone(&changing),
            });
        }
        let owner = self.core.active_entry();
        if let Some(e) = &owner {
            self.core.seerr_move_retry(&e.server, &e.name);
        }
        let owner = owner.map(|e| e.key);
        let (core, now) = (Arc::clone(&self.core), Arc::clone(&self.now));
        self.core.spawn(async move {
            // Once more when the stored session changed while Seerr was answering (the silent move, another device).
            for _ in 0..2 {
                let (account, _) = core.seerr_now();
                if account.as_ref().map(|e| &e.key) != owner.as_ref() || !core.requests_offered() {
                    break;
                }
                let stored = core.seerr_access();
                let config = LiveSeerr::config_of(&core);
                let media = account.as_ref().map(|e| e.server.clone());
                let engine = account.as_ref().is_some_and(|e| core.lives_at_engine(e));
                // The core itself knows which requests a Swiftly Engine answers.
                let own = account
                    .as_ref()
                    .is_some_and(|e| core.seerr_own_account(e, ""));
                let auto_account = account.filter(|e| e.kind != swiftly_jellyfin::ServerKind::Plex);
                let disconnected = core.seerr_disconnected();
                let auto = {
                    let core = Arc::clone(&core);
                    move || {
                        let e = auto_account.filter(|_| !disconnected)?;
                        let password = core.seerr_password(&e.server, &e.name)?;
                        Some(SignInKind::Jellyfin {
                            user: e.name,
                            password,
                        })
                    }
                };
                let read = stored.clone();
                vm.set_engine(engine);
                vm.set_own_account(own);
                vm.start_linked(mode, media.as_deref(), true, config, stored, auto)
                    .await;
                // What the page ended with counts only for the account and the session it was opened with.
                let account = core.seerr_now().0;
                let still =
                    core.seerr_access() == read && core.seerr_disconnected() == disconnected;
                if account.map(|e| e.key) == owner && still {
                    let key = format!("seerrServer{}", core.seerr_suffix());
                    LiveSeerr::keep(&core, &vm, &key, false);
                    LiveSeerr::signed_in(&core, &vm, &now);
                    break;
                }
            }
            // Asked for while the page was still looking.
            if changing.load(Ordering::SeqCst) {
                vm.edit_address();
            }
            opened.store(true, Ordering::SeqCst);
        });
    }
    fn offered(&self) -> bool {
        self.core.requests_in_settings()
    }
    fn sign_in_auto(&self, address: &str, password: &str) {
        let Some(vm) = self.screen() else {
            return;
        };
        let (typed, password) = (address.to_owned(), password.to_owned());
        let core = Arc::clone(&self.core);
        let key = self.key("seerrServer");
        let account = core.active_entry();
        let now = Arc::clone(&self.now);
        self.core.spawn(async move {
            let Some(e) = account else { return };
            // The stored password when the page did not ask for one.
            let word = if password.is_empty() {
                core.seerr_password(&e.server, &e.name).unwrap_or_default()
            } else {
                password.clone()
            };
            vm.sign_in(
                &typed,
                &[],
                SignInKind::Jellyfin {
                    user: e.name.clone(),
                    password: word.clone(),
                },
            )
            .await;
            // Another account is active by now: the answer is not for it.
            if core.seerr_now().0.is_none_or(|now| now.key != e.key) {
                return;
            }
            if vm.connection().is_some() {
                core.seerr_password_remember(&e.server, &e.name, &word);
                core.seerr_own_account_set(&e, false);
                LiveSeerr::keep(&core, &vm, &key, true);
                LiveSeerr::signed_in(&core, &vm, &now);
            }
        });
    }
    fn state(&self) -> SeerrConn {
        self.now.lock().map(|g| g.clone()).unwrap_or_default()
    }
    fn sign_in(
        &self,
        way: SignInMethod,
        address: &str,
        name: &str,
        password: &str,
        headers: Vec<(String, String)>,
    ) {
        let Some(vm) = self.screen() else { return };
        if let Ok(mut s) = self.now.lock() {
            if s.busy {
                return;
            }
            s.busy = true;
            s.error = None;
        }
        let (core, now) = (Arc::clone(&self.core), Arc::clone(&self.now));
        let (typed, name, password) = (address.to_owned(), name.to_owned(), password.to_owned());
        let headers: Vec<OwnHeader> = headers.iter().map(|(n, v)| OwnHeader::new(n, v)).collect();
        let key = self.key("seerrServer");
        let account = core.active_entry();
        self.core.spawn(async move {
            let kind = match way {
                SignInMethod::Jellyfin => SignInKind::Jellyfin {
                    user: name.clone(),
                    password: password.clone(),
                },
                SignInMethod::Local => SignInKind::Local {
                    email: name.clone(),
                    password: password.clone(),
                },
                SignInMethod::Plex => SignInKind::Plex {
                    token: core.plex_account_token().unwrap_or_default(),
                },
            };
            vm.sign_in(&typed, &headers, kind).await;
            // Another account is active by now: the answer is not for it.
            let same = core.seerr_now().0.map(|e| e.key) == account.as_ref().map(|e| e.key.clone());
            if same && vm.connection().is_some() {
                // Signed in with this very media server account: keep its password for the silent sign-in later. Another
                // name's would never be used, nor deleted by "Verbindung trennen".
                if let (SignInMethod::Jellyfin, Some(e)) = (way, &account)
                    && swiftly_seerr::is_account_name(&e.name, &name)
                {
                    core.seerr_password_remember(&e.server, &e.name, &password);
                }
                if let Some(e) = &account {
                    // Another name's Jellyfin account is not this one's either.
                    let others = way == SignInMethod::Jellyfin
                        && !swiftly_seerr::is_account_name(&e.name, &name);
                    core.seerr_own_account_set(e, way == SignInMethod::Local || others);
                }
                LiveSeerr::keep(&core, &vm, &key, true);
                LiveSeerr::signed_in(&core, &vm, &now);
            }
            if let Ok(mut s) = now.lock() {
                s.busy = false;
            }
        });
    }
    fn edit_address(&self) {
        let Ok(g) = self.setup.lock() else { return };
        let Some(setup) = g.as_ref() else { return };
        if self.state().by_engine {
            setup.changing.store(true, Ordering::SeqCst);
        }
        setup.vm.edit_address();
    }
    fn look_up(&self) {
        let stored = self.core.seerr_stored();
        // Not while a sign-in runs: it would overwrite the answer.
        if !self.now.lock().is_ok_and(|s| s.busy) {
            self.check(stored);
        }
    }
    fn disconnect(&self) {
        // The core's screen goes back to its form, with the address it knows.
        if let Some(vm) = self.screen() {
            vm.disconnect();
        }
        if let Some(e) = self.core.active_entry() {
            self.core.seerr_password_forget(&e.server, &e.name);
            self.core.seerr_own_account_forget(&e);
        }
        self.core.seerr_set(None);
        if let Ok(mut s) = self.now.lock() {
            *s = SeerrConn::default();
        }
        // A Swiftly Engine answers again from now on.
        if LiveSeerr::engine_answers(&self.core, &self.now) {
            self.open(self.mode());
        }
    }
}

/// The word next to the session right after a sign-in: "Aktiv", or why it will be gone with the next start (the settings
/// file could not be written).
fn fresh_session_word(settings: &swiftly_settings::JsonFileStore) -> &'static str {
    match settings.flush() {
        Ok(()) => swiftly_l10n::tr("Aktiv"),
        Err(e) => crate::store::not_saved_text(e.is_disk_full()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sign_in(s: &ScriptedSeerr, way: SignInMethod, password: &str) {
        s.sign_in(way, "seerr.example.de", "tester", password, vec![]);
    }

    /// `SeerrSetupFlow.methods` and `SeerrSettingsView.ready`.
    #[test]
    fn plex_is_offered_with_its_token_only_and_each_way_says_what_it_needs() {
        let ways = |s: &ScriptedSeerr| -> Vec<SignInMethod> {
            let status = s.status().unwrap();
            status.ways().iter().map(|m| m.method).collect()
        };
        use SignInMethod::{Jellyfin, Local, Plex};
        assert_eq!(ways(&ScriptedSeerr::default()), [Jellyfin, Local]);
        let s = ScriptedSeerr::default().with_plex();
        assert_eq!(ways(&s), [Jellyfin, Local, Plex]);

        let status = s.status().unwrap();
        let ready = |way, fields: [&str; 3]| {
            let row = status.way(Some(way)).unwrap();
            status.ready(row, &fields.map(str::to_owned))
        };
        assert!(ready(Jellyfin, ["a.de", "tester", ""]), "no password there");
        assert!(!ready(Local, ["a.de", "a@b.de", ""]));
        assert!(ready(Local, ["a.de", "a@b.de", "x"]));
        assert!(ready(Plex, ["a.de", "", ""]));
        assert!(!ready(Plex, ["", "", ""]), "the address is asked for");
        // Without a token the Plex way falls back to the first one.
        let plain = ScriptedSeerr::default().status().unwrap();
        assert_eq!(plain.way(Some(Plex)).unwrap().method, Jellyfin);
    }

    #[test]
    fn a_session_that_was_not_written_is_not_called_active() {
        use swiftly_settings::{JsonFileStore, KeyValueStore, Value};
        let dir = crate::testdir::TestDir::new("swiftly-seerr-unsaved");
        let file = dir.join("settings.json");
        let settings = JsonFileStore::open(&file).unwrap();
        assert_eq!(fresh_session_word(&settings), swiftly_l10n::tr("Aktiv"));
        // A folder in the file's place: every write fails.
        std::fs::create_dir(&file).unwrap();
        assert!(settings.set("seerr", Value::Bool(true)).is_err());
        assert_eq!(
            fresh_session_word(&settings),
            crate::store::not_saved_text(false)
        );
        // Room again: the asking writes it.
        std::fs::remove_dir(&file).unwrap();
        assert_eq!(fresh_session_word(&settings), swiftly_l10n::tr("Aktiv"));
        let again = JsonFileStore::open(&file).unwrap();
        assert_eq!(again.get("seerr"), Some(Value::Bool(true)));
    }

    #[test]
    fn scripted_connect_fails_then_works_then_disconnects() {
        let s = ScriptedSeerr::default();
        sign_in(&s, SignInMethod::Jellyfin, "falsch");
        assert!(!s.state().connected);
        assert!(s.state().error.is_some());
        sign_in(&s, SignInMethod::Jellyfin, "richtig");
        assert!(s.state().connected);
        assert_eq!(s.state().session, "Aktiv");
        s.disconnect();
        assert_eq!(s.state(), SeerrConn::default());
    }
}
