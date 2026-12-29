//! The Seerr sign-in and setup screen for the hosts: one state (not connected / signing in / failed /
//! connected), three ways in (Jellyfin account, Seerr e-mail account, Plex token), the address asked once
//! per server of the admin only. State, words and calls are the core's (`swiftly_vm::SeerrSetupVm`); a host
//! forwards the fields and redraws after each await.
//!
//! The host stores two things: `connection()` per profile in its secret store (`seerr|<account>`), and
//! `SeerrSetupInfo::server_config` per server in the setting `seerrServer` (synced, per server) and passes
//! it back as `config` on the next `start` of any profile of that server.
#![allow(clippy::module_name_repetitions)]

use std::sync::Arc;

use swiftly_jellyfin::OwnHeader;
use swiftly_seerr::{
    MovedSessions, SeerrAccess, SeerrMode, SeerrServerConfig, SignInKind, SignInMethod,
};
use swiftly_vm::{
    LinkState, SeerrLinkInfo, SeerrModeRow, SeerrSetupInfo, SeerrSetupVm, SetupEntry,
    SetupMethodRow, SetupPhase,
};

use crate::error::CoreError;
use crate::seerr::{JarAdapter, SeerrConnection, SeerrCookieJar, SeerrPasswordSource};
use crate::transport::CoreTransport;

#[uniffi::remote(Enum)]
pub enum SignInMethod {
    Jellyfin,
    Local,
    Plex,
}

/// Who finds Seerr and signs in: `Auto` is the default.
#[uniffi::remote(Enum)]
pub enum SeerrMode {
    Auto,
    Manual,
}

#[uniffi::remote(Enum)]
pub enum LinkState {
    Detecting,
    SignedIn,
    Failed,
    NeedsPassword,
    NeedsAddress,
    Unreachable,
    Manual,
}

#[uniffi::remote(Record)]
pub struct SeerrModeRow {
    pub mode: SeerrMode,
    pub title: String,
}

#[uniffi::remote(Record)]
pub struct SeerrLinkInfo {
    pub asks_address: bool,
    pub asks_password: bool,
    pub state: LinkState,
    pub mode: SeerrMode,
    pub user: Option<String>,
    pub status: String,
    pub detail: Option<String>,
    pub address: Option<String>,
    pub modes: Vec<SeerrModeRow>,
}

/// What opens the settings page in a mode (`SeerrSetupScreen::start_linked`). No `Debug`: it carries the plex.tv token.
#[derive(uniffi::Record, Clone)]
pub struct SeerrLinkStart {
    pub mode: SeerrMode,
    /// Where the media server lives; Seerr is looked for next to it.
    pub media_address: Option<String>,
    pub is_admin: bool,
    /// The setting `seerrServer`.
    pub config: Option<String>,
    /// The profile's stored session.
    pub stored: Option<SeerrConnection>,
    /// The media server account's name.
    pub user: Option<String>,
    pub plex_token: Option<String>,
    /// The media server is a Swiftly Engine: it answers requests itself, nothing is looked for next to it.
    #[uniffi(default = false)]
    pub media_is_engine: bool,
    /// The person signed in to Seerr with a Seerr account of its own (`swiftly_seerr::own_account_slot`): the media server
    /// account does not sign in by itself.
    #[uniffi(default = false)]
    pub own_account: bool,
}

/// The mode stored in the setting `seerrModus` (`None` or anything unknown: automatic).
#[uniffi::export]
pub fn seerr_mode_from_setting(value: Option<String>) -> SeerrMode {
    SeerrMode::from_setting(value.as_deref())
}

/// The value to store for a mode.
#[uniffi::export]
pub fn seerr_mode_setting(mode: SeerrMode) -> String {
    mode.setting().to_string()
}

#[uniffi::remote(Enum)]
pub enum SetupPhase {
    NotConnected,
    SigningIn,
    Failed,
    Connected,
}

#[uniffi::remote(Enum)]
pub enum SetupEntry {
    AskAddress,
    KnownAddress,
    NotSetUp,
}

#[uniffi::remote(Record)]
pub struct SetupMethodRow {
    pub method: SignInMethod,
    pub title: String,
    pub user_label: Option<String>,
    pub needs_password: bool,
    pub password_required: bool,
}

#[uniffi::remote(Record)]
pub struct SeerrSetupInfo {
    pub version: u64,
    pub phase: SetupPhase,
    pub entry: SetupEntry,
    pub address: Option<String>,
    pub can_edit_address: bool,
    pub methods: Vec<SetupMethodRow>,
    pub busy: Option<String>,
    pub error: Option<String>,
    pub not_set_up: Option<String>,
    pub server_config: Option<String>,
    pub quick_connect_note: Option<String>,
    pub forget_server_config: bool,
    pub forget_session: bool,
    pub moved: bool,
}

/// The Seerr sign-in and setup screen.
#[derive(uniffi::Object)]
pub struct SeerrSetupScreen {
    vm: SeerrSetupVm<CoreTransport, JarAdapter>,
    /// What became of the http sessions of this run; every request of the core asks here.
    moved: Arc<MovedSessions>,
}

impl SeerrSetupScreen {
    pub(crate) fn build(
        transport: CoreTransport,
        jar: Option<Arc<dyn SeerrCookieJar>>,
        locale: &str,
    ) -> Arc<Self> {
        Arc::new(Self {
            moved: Arc::clone(&transport.moved),
            vm: SeerrSetupVm::new(transport.clone(), JarAdapter(jar), locale)
                .with_sessions(Arc::clone(&transport.moved)),
        })
    }
}

#[uniffi::export]
impl SeerrSetupScreen {
    /// What the screen shows; poll it after every await.
    pub fn info(&self) -> SeerrSetupInfo {
        self.vm.info()
    }

    /// Opens the screen. `config` is the per-server setting `seerrServer` (JSON, `None` = not set up),
    /// `stored` this profile's session. When no session works and the address is known, Seerr is signed
    /// in by itself: with the media server account (`user` plus the password of `secret`, read only then),
    /// else with `plex_token` of a Plex account. Otherwise the form shows.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn start(
        &self,
        is_admin: bool,
        config: Option<String>,
        stored: Option<SeerrConnection>,
        user: Option<String>,
        secret: Option<Arc<dyn SeerrPasswordSource>>,
        plex_token: Option<String>,
    ) -> Result<(), CoreError> {
        let config = config.and_then(|c| SeerrServerConfig::from_json(c.as_bytes()));
        let stored = stored.map(|c| SeerrAccess::new(&c.address, &c.cookie, &c.headers));
        let store = secret.clone();
        let refused = self
            .vm
            .start(is_admin, config, stored, move || {
                if let (Some(user), Some(secret)) = (user, secret)
                    && let Some(password) = secret.password()
                {
                    return Some(SignInKind::Jellyfin { user, password });
                }
                plex_token.map(|token| SignInKind::Plex { token })
            })
            .await;
        // Seerr refused the stored password: delete it; the form shows and the next typed one is remembered.
        if refused && let Some(store) = store {
            store.forget();
        }
        Ok(())
    }

    /// What the settings page's status row and mode picker show; poll it after every await.
    pub fn link(&self) -> SeerrLinkInfo {
        self.vm.link_info()
    }

    /// Opens the settings page in a mode. Automatic: with no address set up for the server, Seerr is looked for
    /// next to the media server (`media_address`) and, when found, handed back in `info().server_config` to
    /// store per server; the media server account (`user` plus the password of `secret`) signs in by itself.
    /// Manual: everyone may type the address and the login. Afterwards `link()` has the status. An http session that moved to
    /// https here is followed by every screen of the core that was built with it; `info().moved` tells the host to keep the
    /// new one without telling the settings sync.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn start_linked(
        &self,
        start: SeerrLinkStart,
        secret: Option<Arc<dyn SeerrPasswordSource>>,
    ) -> Result<(), CoreError> {
        let SeerrLinkStart {
            mode,
            media_address,
            is_admin,
            config,
            stored,
            user,
            plex_token,
            media_is_engine,
            own_account,
        } = start;
        self.vm.set_engine(media_is_engine);
        self.vm.set_own_account(own_account);
        let config = config.and_then(|c| SeerrServerConfig::from_json(c.as_bytes()));
        let stored = stored.map(|c| SeerrAccess::new(&c.address, &c.cookie, &c.headers));
        let store = secret.clone();
        let refused = self
            .vm
            .start_linked(
                mode,
                media_address.as_deref(),
                is_admin,
                config,
                stored,
                move || {
                    if let (Some(user), Some(secret)) = (user, secret)
                        && let Some(password) = secret.password()
                    {
                        return Some(SignInKind::Jellyfin { user, password });
                    }
                    plex_token.map(|token| SignInKind::Plex { token })
                },
            )
            .await;
        if let Some((old, end)) = self.vm.left() {
            self.moved.keep(&old, &end);
        }
        if refused && let Some(store) = store {
            store.forget();
        }
        Ok(())
    }

    /// Signs in with the media server's Jellyfin (or Emby) account. `typed` is only used for the admin's
    /// first sign-in of a server; `headers` are the gateway headers typed under Advanced.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn sign_in_jellyfin(
        &self,
        typed: String,
        headers: Vec<OwnHeader>,
        user: String,
        password: String,
    ) -> Result<(), CoreError> {
        self.vm
            .sign_in(&typed, &headers, SignInKind::Jellyfin { user, password })
            .await;
        Ok(())
    }

    /// Signs in with a Seerr account of its own (e-mail and password).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn sign_in_local(
        &self,
        typed: String,
        headers: Vec<OwnHeader>,
        email: String,
        password: String,
    ) -> Result<(), CoreError> {
        self.vm
            .sign_in(&typed, &headers, SignInKind::Local { email, password })
            .await;
        Ok(())
    }

    /// Signs in with a Plex account (the plex.tv token of the Plex sign-in).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn sign_in_plex(
        &self,
        typed: String,
        headers: Vec<OwnHeader>,
        token: String,
    ) -> Result<(), CoreError> {
        self.vm
            .sign_in(&typed, &headers, SignInKind::Plex { token })
            .await;
        Ok(())
    }

    /// The admin wants to change the address ("Adresse ändern").
    pub fn edit_address(&self) -> bool {
        self.vm.edit_address()
    }

    /// "Trennen": the platform cookies of the address are forgotten here; the host deletes its stored session.
    pub fn disconnect(&self) -> bool {
        self.vm.disconnect()
    }

    /// The session to keep (per profile) once connected.
    pub fn connection(&self) -> Option<SeerrConnection> {
        self.vm.connection().map(SeerrConnection::from)
    }
}
