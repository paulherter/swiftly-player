use std::sync::Arc;
use std::time::Duration;

use async_compat::Compat;
use futures_util::FutureExt;
use swiftly_images::{MemoryPressure, TrimLevel};
use swiftly_l10n::Locale;
use swiftly_vm::{AccountRef, HomePrefs, Host, SeriesSpec, SystemClock, Tile};

use crate::detail::{DetailVm, SeriesVm, item_of};
use crate::error::CoreError;
use crate::hello::HelloVm;
use crate::home::HomeVm;
use crate::library::{LibraryVm, TextKeys};
use crate::probe::{EngineProbe, PlayerProbe};
use crate::search::{SearchVm, TokioSleeper};
use crate::server_admin::{ServerAdminVm, ServerLogsVm};
use crate::stores::{Blobs, KeyValueStore, SecretStore};
use crate::subtitle_search::SubtitleSearchVm;
use crate::transport::{CoreTransport, HttpClient};

mod runtime;
mod spawner;
use runtime::CoreRuntime;
use spawner::CoreSpawner;

/// The version the app told the core (`Core::set_client_version`).
static CLIENT_VERSION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// What the core needs from the host platform (paths, locale, device name, log, ...).
#[uniffi::export(with_foreign)]
pub trait Platform: Send + Sync {
    /// The name the server lists this device under.
    fn device_name(&self) -> String;
    /// One log line. Never contains a secret.
    fn log(&self, line: String);
    /// A directory the core may keep disposable files in (the entity cache database, the image
    /// plate): Apple `Caches/`, Android `cacheDir`, desktop the XDG/AppData cache directory.
    /// The OS may clear it at any time; the core rebuilds what is gone. `None`: keep everything
    /// in memory (nothing survives a launch).
    fn cache_dir(&self) -> Option<String>;
}

/// The device's time zone, for the guide ruler, day cuts and program times. Optional; install it with
/// [`Core::set_time_zone`]. Without it the core counts UTC.
#[uniffi::export(with_foreign)]
pub trait TimeZoneSource: Send + Sync {
    /// Minutes the local clock is ahead of UTC at the instant `utc_ms` (milliseconds since 1970), DST included.
    /// Apple: `TimeZone.current.secondsFromGMT(for: Date(timeIntervalSince1970: Double(utcMs) / 1000)) / 60`;
    /// Android: `ZoneId.systemDefault().rules.getOffset(Instant.ofEpochMilli(utcMs)).totalSeconds / 60`.
    fn offset_minutes(&self, utc_ms: i64) -> i32;
}

struct HostZone(Arc<dyn TimeZoneSource>);

impl swiftly_livetv::time::ZoneOffset for HostZone {
    fn offset_minutes(&self, utc_ms: i64) -> i32 {
        self.0.offset_minutes(utc_ms)
    }
}

/// The system's names of languages, for track lists: Swift names a track language with the device's language
/// (`Locale.localizedString(forLanguageCode:)`: an English user reads "German", not "Deutsch"). Optional; install
/// it with [`Core::set_language_names`]. Without it, or when it answers `None`, the core's built-in table of the
/// ISO 639-1/639-2 names in German, English and Russian answers.
#[uniffi::export(with_foreign)]
pub trait LanguageNames: Send + Sync {
    /// The name of the language `code` (ISO 639-1/-2 code or a tag such as `pt-br`, lower case) in the interface
    /// language `language` (`de`, `en`, `ru`), `None` if the system has none. Apple: `Locale(identifier:
    /// language).localizedString(forLanguageCode: code)`; Android: `java.util.Locale.getDisplayLanguage`.
    fn language_name(&self, code: String, language: String) -> Option<String>;
    /// Whether the system knows the code at all (`Locale(identifier: "en").localizedString(forLanguageCode:) != nil`).
    fn knows_language(&self, code: String) -> bool;
}

struct HostNames(Arc<dyn LanguageNames>);

impl swiftly_vm::NameSource for HostNames {
    fn name(&self, code: &str, language: &str) -> Option<String> {
        self.0.language_name(code.to_owned(), language.to_owned())
    }
    fn knows(&self, code: &str) -> bool {
        self.0.knows_language(code.to_owned())
    }
}

/// What the core knows about the server of an account beyond its kind. Today only the Swiftly Engine
/// fills it; every other server reads as the default (requests on, no features).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ServerFacts {
    /// The Engine's admin switch "Anfragen". When false the shells hide the Requests tab, row and search results.
    /// True when the server says nothing and for every non-Engine server.
    #[uniffi(default = true)]
    pub requests_enabled: bool,
    /// The Engine's `features[]` from its last answer.
    pub features: Vec<String>,
    /// False for a Swiftly Engine that has not answered yet: then `requests_enabled` is a guess, and the shells do not offer
    /// the "Anfragen" switch on it. True for every other server.
    #[uniffi(default = true)]
    pub requests_known: bool,
}

impl Default for ServerFacts {
    fn default() -> Self {
        Self {
            requests_enabled: true,
            features: Vec::new(),
            requests_known: true,
        }
    }
}

/// The key of an address in the facts table: lower case, no trailing slash.
fn facts_key(base_url: &str) -> String {
    base_url.to_lowercase().trim_end_matches('/').to_string()
}

/// Everything `legacy_home` takes besides the account and the language (one record, see the note there).
#[derive(uniffi::Record, Clone, Debug)]
pub struct LegacyHomeOptions {
    pub disconnected: bool,
    /// The stored rail order (names).
    pub stored: Vec<String>,
    /// The hidden rails (names).
    pub hidden: Vec<String>,
    pub film_library: String,
    pub series_library: String,
    pub genres: Vec<String>,
    pub as_chips: bool,
    /// The stored choice of own library rows (JSON of `StartLibraries`).
    pub libraries: String,
    /// Setting `naechsteWiederschauen` off: leave rewatched series out of "next episode".
    pub next_up_skip_rewatched: bool,
    /// Setting `naechsteMaxTage`; `None` = Jellyfin Web's 365.
    pub next_up_max_days: Option<i64>,
    /// The libraries switched off (`bibliothekenAus`).
    pub libraries_off: Vec<String>,
    /// Setting `weiterschauenEineReihe`: Continue Watching and Next Up as one row.
    pub one_row: bool,
    /// The titles downloaded to this device, newest first, each as the server's item JSON; the first row while the
    /// server does not answer.
    pub downloaded: Vec<String>,
}

/// What `legacy_library_page` takes besides the account and the language.
#[derive(uniffi::Record, Clone, Debug)]
pub struct LegacyLibraryPageRequest {
    pub library: String,
    pub art: String,
    pub sorting: String,
    pub filter: String,
    pub since: i64,
    pub count: i64,
}

/// **Call once at start, before the first text**, with the language the app's own interface runs in (Apple:
/// `Bundle.main.preferredLocalizations.first`, Android: `Texts.language`). Every core text that is not handed a locale
/// (Seerr errors, sign-in, rule descriptions, library names) follows it; unset, the core spoke German (its key language)
/// in every app but the desktop, which already did this (A21). Returns the language the core now uses.
#[uniffi::export]
pub fn set_app_language(tag: Option<String>) -> String {
    swiftly_l10n::set_device_locale(tag.as_deref()).tag()
}

/// The entry point of the core. One per app.
#[derive(uniffi::Object)]
pub struct Core {
    platform: Arc<dyn Platform>,
    secrets: Arc<dyn SecretStore>,
    blobs: Arc<Blobs>,
    store: Arc<dyn KeyValueStore>,
    /// The runtime of the view model effects: an owned multi-thread runtime, or (if it could not
    /// be built) the handle of the `async-compat` one.
    runtime: Option<Arc<CoreRuntime>>,
    fallback: Option<tokio::runtime::Handle>,
    pub(crate) transport: CoreTransport,
    pressure: Arc<MemoryPressure>,
    /// The entity cache every view model paints from first (SQLite in `Platform.cache_dir()`,
    /// in memory when the host gives no directory).
    cache: Option<swiftly_vm::ViewCache>,
    /// Counts "the account's lists went stale" for the hosts that draw their own pages (`lists_stale_after`).
    stale: Option<Arc<swiftly_vm::StaleLists>>,
    /// Where the settings sync of the active account is: the one copy the settings page reads.
    pub(crate) sync: std::sync::Mutex<crate::settings_sync::SyncStateInfo>,
    /// What the Engines at the known addresses said last (`/swiftly/v1/system`), by address.
    facts: std::sync::Mutex<std::collections::HashMap<String, ServerFacts>>,
    /// The one model that connects devices to the support of this one.
    #[cfg(feature = "share")]
    pub(crate) support_giver: swiftly_licence::give::OneGiver<crate::transport::ForeignTransport>,
    /// The one receiver of a support from another device.
    #[cfg(feature = "share-receive")]
    pub(crate) support_receiver:
        swiftly_licence::receive::OneReceiver<crate::transport::ForeignTransport>,
}

impl Core {
    /// The host's secure store, for the exports that live in their own file.
    #[cfg(feature = "share")]
    pub(crate) fn secrets_handle(&self) -> Arc<dyn SecretStore> {
        Arc::clone(&self.secrets)
    }

    /// What the host calls this device, for the exports that live in their own file.
    #[cfg(feature = "share-receive")]
    pub(crate) fn device_name_of_host(&self) -> String {
        self.platform.device_name()
    }

    /// The host-backed transport, for the exports that live in their own file.
    pub(crate) fn transport_handle(&self) -> CoreTransport {
        self.transport.clone()
    }

    /// The registry the core's caches join, so one host call trims them all.
    pub fn pressure(&self) -> Arc<MemoryPressure> {
        Arc::clone(&self.pressure)
    }
}

#[uniffi::export]
impl Core {
    /// Starts a "Problem melden" report on `flow` for a library item (film, series or episode; `seconds` is the
    /// player's position): the core reads the item, finds its TMDB id (an episode: its series') and fills the
    /// place. `false` when the title has no TMDB id or cannot be read, so the host shows nothing.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn report_start_item(
        &self,
        flow: Arc<crate::report_flow::ReportIssueFlow>,
        account: AccountRef,
        locale: String,
        item_id: String,
        seconds: Option<f64>,
    ) -> Result<bool, CoreError> {
        let transport = Arc::new(self.transport.clone());
        let client = swiftly_vm::account_client(&transport, &self.host(&locale)?, &account)
            .map_err(CoreError::from)?;
        let Some(place) = swiftly_vm::place_of_item(&client, &item_id, seconds).await else {
            return Ok(false);
        };
        flow.start_place(place);
        Ok(true)
    }

    /// Prepares "Vom Server löschen" on `screen` for a library item (film, series or episode: its series): the core
    /// reads the item, finds its TMDB id and file size and asks Seerr which versions it knows. `None` when the
    /// item has no TMDB id, Seerr does not know it, or this account / device may not delete.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn delete_prepare_item(
        &self,
        screen: Arc<crate::seerr_admin_screen::SeerrAdminScreen>,
        account: AccountRef,
        locale: String,
        item_id: String,
    ) -> Result<Option<swiftly_vm::SeerrDeleteInfo>, CoreError> {
        let transport = Arc::new(self.transport.clone());
        let client = swiftly_vm::account_client(&transport, &self.host(&locale)?, &account)
            .map_err(CoreError::from)?;
        let language = locale.split(['-', '_']).next().unwrap_or("de").to_owned();
        let Some((place, size)) =
            swiftly_vm::delete_place_of_item(&client, &item_id, &language).await
        else {
            return Ok(None);
        };
        // The core's rule for every host: when the delete is done, the account's lists (Home's Continue Watching and
        // Next Up among them) are stale and every open screen reloads; the title itself leaves the cache.
        if let Some(cache) = self.cache.clone() {
            let (account, id) = (account.clone(), item_id.clone());
            screen.set_on_deleted(Arc::new(move || {
                cache.apply_event(
                    &account,
                    &swiftly_cache::Invalidation::LibraryChanged {
                        added: Vec::new(),
                        updated: Vec::new(),
                        removed: vec![id.clone()],
                    },
                );
                cache.lists_changed(&account);
            }));
        }
        screen
            .delete_prepare(place.art, place.tmdb, place.title, size, None)
            .await
    }

    /// A core over the host's platform, secret store and key-value store.
    #[uniffi::constructor]
    pub fn new(
        platform: Arc<dyn Platform>,
        secrets: Arc<dyn SecretStore>,
        store: Arc<dyn KeyValueStore>,
        http: Arc<dyn HttpClient>,
    ) -> Arc<Self> {
        // A panic message can carry text from a server or a URL: it goes to the host log scrubbed, never raw.
        // Unwinding stays on, so UniFFI's catch_unwind still turns the panic into an error for the host.
        let log_sink = Arc::clone(&platform);
        swiftly_net::redact::install_panic_hook(move |line| log_sink.log(line));
        platform.log("core: created".to_owned());
        let cache = open_cache(&*platform);
        let stale = cache.as_ref().map(swiftly_vm::StaleLists::watch);
        let runtime = match CoreRuntime::new(runtime::worker_count()) {
            Ok(r) => Some(Arc::new(r)),
            Err(e) => {
                platform.log(format!(
                    "core: own runtime failed ({e}), using the shared one"
                ));
                None
            }
        };
        // The handle of the async-compat runtime: entering `Compat` makes it the current one.
        let fallback = Compat::new(async { tokio::runtime::Handle::current() }).now_or_never();
        Arc::new(Self {
            platform,
            secrets,
            blobs: Arc::new(Blobs(Arc::clone(&store))),
            store,
            runtime,
            fallback,
            transport: CoreTransport::new(http),
            pressure: Arc::new(MemoryPressure::new()),
            cache,
            stale,
            sync: std::sync::Mutex::new(crate::settings_sync::SyncStateInfo::Off),
            facts: std::sync::Mutex::default(),
            #[cfg(feature = "share")]
            support_giver: Default::default(),
            #[cfg(feature = "share-receive")]
            support_receiver: Default::default(),
        })
    }

    /// The saved accounts and every way to add one. `device_id` is the stable id of this
    /// installation that the account references carry.
    pub fn accounts_model(
        &self,
        device_id: String,
        locale: String,
    ) -> Result<Arc<crate::accounts::AccountsModel>, CoreError> {
        Ok(crate::accounts::AccountsModel::build(
            Arc::clone(&self.secrets),
            self.transport.foreign().clone(),
            self.host(&locale)?,
            device_id,
            &locale,
        ))
    }

    /// The sign-in screen over the byte store (see [`crate::login::LoginModel`]).
    pub fn login_model(
        &self,
        accounts: Arc<crate::accounts::AccountsModel>,
        locale: String,
    ) -> Arc<crate::login::LoginModel> {
        crate::login::LoginModel::over_packed(accounts, Arc::clone(&self.store), &locale)
    }

    /// The sign-in screen over the host's typed store (`UserDefaults`: `letzterServer`, `serverNamenCache`).
    pub fn login_model_native(
        &self,
        accounts: Arc<crate::accounts::AccountsModel>,
        store: Arc<dyn crate::settings::SettingsStore>,
        locale: String,
    ) -> Arc<crate::login::LoginModel> {
        crate::login::LoginModel::over_native(accounts, store, &locale)
    }

    /// The control channel of an account (remote commands, play orders, takeover hints and
    /// SyncPlay messages) over the host's WebSocket. Nothing connects before `start`.
    pub fn remote_channel(
        &self,
        account: AccountRef,
        link: Arc<dyn crate::remote::WebSocketLink>,
        listener: Arc<dyn crate::remote::RemoteListener>,
    ) -> Result<Arc<crate::remote::RemoteChannel>, CoreError> {
        Ok(crate::remote::RemoteChannel::build(
            link,
            listener,
            self.host("en")?,
            account,
            crate::remote::Timing::default(),
        ))
    }

    /// `POST Sessions/Capabilities/Full`: the host calls it when the control channel reports `connected`, so the
    /// session can be controlled and other devices offer "continue here" (`reportCapabilities` of the old core).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn report_capabilities(&self, account: AccountRef) -> Result<(), CoreError> {
        // One owner for every caller of the report (connect, poll answer, takeover list): a second one
        // right behind the first is a duplicate.
        let gate = swiftly_playback::takeover::shared_gate(&format!(
            "{}|{}",
            account.user_id, account.device_id
        ));
        let due = gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .connect(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0.0, |d| d.as_secs_f64()),
            );
        if !due {
            return Ok(());
        }
        let client = swiftly_vm::account_client(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        )?;
        client.report_capabilities().await.map_err(CoreError::from)
    }

    /// Swiftly Connect on or off for this device: every following report says it. Set before the first one.
    pub fn set_swiftly_connect(&self, on: bool) {
        swiftly_jellyfin::set_swiftly_connect(on);
    }

    /// The report right after the switch was moved: it must go out even when one was sent a moment ago.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn report_capabilities_now(&self, account: AccountRef) -> Result<(), CoreError> {
        let client = swiftly_vm::account_client(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        )?;
        client.report_capabilities().await.map_err(CoreError::from)
    }

    /// The Plex play check of an account (state machine over the decision call); an error when the
    /// account is not a Plex account.
    pub fn plex_play_check(
        &self,
        account: AccountRef,
    ) -> Result<Arc<crate::plex_live::PlexPlayCheckModel>, CoreError> {
        let client = swiftly_vm::plex_client_for(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        )?
        .ok_or_else(|| CoreError::Failed {
            message: "not a Plex account".to_owned(),
        })?;
        Ok(crate::plex_live::PlexPlayCheckModel::new(Arc::new(
            crate::plex_live::ClientAsker(client),
        )))
    }

    /// The Plex notifications socket address (`ws`/`wss`, token in the query) of a Plex account;
    /// `None` when it is not one. The host owns the socket and feeds frames to a `PlexChangeFeed`.
    pub fn plex_notifications_url(&self, account: AccountRef) -> Result<Option<String>, CoreError> {
        let client = swiftly_vm::plex_client_for(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        )?;
        Ok(client
            .and_then(|c| c.notifications_url())
            .map(|u| u.to_string()))
    }

    /// The SyncPlay session of an account over the server calls of the core. Feed it the
    /// `SyncPlay` messages of the `RemoteChannel`; `host` moves the player.
    pub fn sync_play_model(
        &self,
        account: AccountRef,
        locale: String,
        self_name: Option<String>,
        host: Arc<dyn crate::sync_play::SyncPlayHost>,
    ) -> Result<Arc<crate::sync_play::SyncPlayModel>, CoreError> {
        crate::sync_play::SyncPlayModel::build(
            self.transport.clone(),
            self.host(&locale)?,
            &account,
            self_name,
            host,
        )
    }

    /// Settings that follow the account: one run reads the server copy and either hands its
    /// values to the host or writes the local ones.
    pub fn settings_sync_model(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<crate::settings_sync::SettingsSyncModel>, CoreError> {
        crate::settings_sync::SettingsSyncModel::build(
            self.transport.clone(),
            &self.host(&locale)?,
            &account,
        )
    }

    /// The servers this device has stored as Swiftly Engines: accounts of that kind and servers recognised since. Call it
    /// before a [`SeerrHub`](crate::seerr_lists_screen::SeerrHub) is made: a Seerr address typed next to a Plex server may be
    /// one of them, and "Vom Server löschen" goes by that from the first moment.
    pub fn seerr_note_engines(&self, addresses: Vec<String>) {
        for address in &addresses {
            self.transport.moved.note_server(address, true);
        }
    }

    /// A Seerr connection (address, session cookie, own headers) to search and request through.
    pub fn seerr_model(
        &self,
        connection: crate::seerr::SeerrConnection,
        jar: Option<Arc<dyn crate::seerr::SeerrCookieJar>>,
    ) -> Arc<crate::seerr::SeerrModel> {
        let stash = self.cache.clone().map(|cache| {
            swiftly_vm::SeerrStash::for_connection(cache, &connection.address, &connection.cookie)
        });
        let platform = Arc::clone(&self.platform);
        let log: swiftly_seerr::SeerrLog =
            Arc::new(move |line: &str| platform.log(line.to_owned()));
        crate::seerr::SeerrModel::build_stashed(
            self.transport.clone(),
            connection,
            jar,
            stash,
            Some(log),
        )
    }

    /// The Seerr sign-in and setup screen (three ways in, the address asked once per server of the admin only).
    pub fn seerr_setup(
        &self,
        locale: String,
        jar: Option<Arc<dyn crate::seerr::SeerrCookieJar>>,
    ) -> Arc<crate::seerr_setup_screen::SeerrSetupScreen> {
        crate::seerr_setup_screen::SeerrSetupScreen::build(self.transport.clone(), jar, &locale)
    }

    /// The silent move at the start (`swiftly_seerr::move_to_https`): for a session an earlier search left on http next to
    /// a media server on https, what the host does with it ([`SeerrMoveEnd`](crate::seerr::SeerrMoveEnd)). From then on no
    /// request of this core uses the session over http when Seerr is on https, also not from a screen built before. The
    /// password is only read here, never deleted; a refused account is not tried again before [`Core::seerr_move_retry`].
    /// Next to a Swiftly Engine (`media_is_engine`) the session of a Seerr the search had found gives way to the Engine
    /// instead (`swiftly_seerr::move_to_engine`), with the same ends.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn seerr_move_to_https(
        &self,
        start: crate::seerr::SeerrMoveStart,
        secret: Option<Arc<dyn crate::seerr::SeerrPasswordSource>>,
        jar: Option<Arc<dyn crate::seerr::SeerrCookieJar>>,
    ) -> Result<crate::seerr::SeerrMoveEnd, CoreError> {
        use crate::seerr::SeerrMoveEnd as End;
        let crate::seerr::SeerrMoveStart {
            server,
            mode,
            media_address,
            config,
            stored,
            user,
            plex_token,
            media_is_engine,
        } = start;
        let config = config.and_then(|c| swiftly_seerr::SeerrServerConfig::from_json(c.as_bytes()));
        let Some(media) = media_address.filter(|m| {
            if media_is_engine {
                swiftly_seerr::needs_engine_move(mode, m, config.as_ref(), &stored.address)
            } else {
                swiftly_seerr::needs_https_move(mode, Some(m), config.as_ref(), &stored.address)
            }
        }) else {
            return Ok(End::Unchanged);
        };
        let stored =
            swiftly_seerr::SeerrAccess::new(&stored.address, &stored.cookie, &stored.headers);
        let refused = crate::seerr::RefusedInStore {
            store: Arc::clone(&self.store),
            slot: swiftly_seerr::move_refused_slot(&server, user.as_deref().unwrap_or_default()),
        };
        // Every page that asks with the old session waits for the end, whether or not its host holds it back.
        let deciding = self.transport.moved.begin(&stored);
        let jar = crate::seerr::JarAdapter(jar);
        let credentials = move || {
            if let (Some(user), Some(secret)) = (user, secret)
                && let Some(password) = secret.password()
            {
                return Some(swiftly_seerr::SignInKind::Jellyfin { user, password });
            }
            plex_token.map(|token| swiftly_seerr::SignInKind::Plex { token })
        };
        let end = if media_is_engine {
            swiftly_seerr::move_to_engine(&self.transport, &jar, &media, &refused, credentials)
                .await
        } else {
            swiftly_seerr::move_to_https(
                &self.transport,
                &jar,
                &media,
                config.as_ref(),
                &stored,
                &refused,
                credentials,
            )
            .await
        };
        if media_is_engine {
            self.transport.moved.note_engine_move(&media, &end);
        }
        deciding.end(&end);
        Ok(match end {
            swiftly_seerr::MoveEnd::Moved(moved) => End::Moved {
                session: crate::seerr::SeerrMoved {
                    connection: moved.access.into(),
                    server_config: moved.config.to_json(),
                },
            },
            swiftly_seerr::MoveEnd::SignInAgain => End::SignInAgain,
            swiftly_seerr::MoveEnd::Waits(_) | swiftly_seerr::MoveEnd::Stays => End::Unchanged,
        })
    }

    /// The account's password was saved again, or the Seerr page opened: the next start tries the move again.
    pub fn seerr_move_retry(&self, server: String, user: String) {
        self.store
            .remove(swiftly_seerr::move_refused_slot(&server, &user));
    }

    /// Clears, once per device, the Seerr passwords stored under names of nobody signed in here, for the host
    /// that keeps its accounts as one text (Android); `true` when the device is done.
    pub fn clear_stray_seerr_passwords(
        &self,
        names: Arc<dyn crate::seerr_stray::SeerrPasswordNames>,
        accounts: Arc<dyn crate::seerr_stray::SeerrAccountsText>,
    ) -> bool {
        crate::seerr_stray::clear(
            names,
            &crate::stores::Blobs(Arc::clone(&self.store)),
            || swiftly_vm::seerr_password_owners(&crate::legacy_bundle::read(&accounts.text()?)),
        )
    }

    /// [`AccountsModel::keep_seerr_answers`](crate::accounts::AccountsModel::keep_seerr_answers) for the host that keeps its
    /// accounts as one text (Android).
    pub fn keep_seerr_answers(
        &self,
        names: Arc<dyn crate::seerr_stray::SeerrPasswordNames>,
        accounts: Arc<dyn crate::seerr_stray::SeerrAccountsText>,
    ) -> bool {
        let secrets = crate::accounts::SecretsAdapter::new(Arc::clone(&self.secrets));
        crate::seerr_stray::keep_answers(self.cache.as_ref(), &*names, &secrets, || {
            Some(crate::legacy_bundle::read(&accounts.text()?))
        })
    }

    /// Whose account the stored session is, by the last answer Seerr gave it, without asking anything
    /// (`swiftly_vm::SeerrStash::owner_of`). `media_user`: the id of the Jellyfin account on this device.
    pub fn seerr_session_owner(
        &self,
        connection: crate::seerr::SeerrConnection,
        media_user: String,
    ) -> swiftly_seerr::SessionOwner {
        self.cache.as_ref().map_or_else(Default::default, |cache| {
            swiftly_vm::SeerrStash::owner_of(
                cache,
                &connection.address,
                &connection.cookie,
                &media_user,
            )
        })
    }

    /// Signs in to a Seerr with the Jellyfin user and returns the connection to store
    /// (`seerr|<account>`). `typed` is what the user typed; schemes and ports are tried.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn seerr_sign_in(
        &self,
        typed: String,
        user: String,
        password: String,
        headers: Vec<swiftly_jellyfin::OwnHeader>,
        jar: Option<Arc<dyn crate::seerr::SeerrCookieJar>>,
    ) -> Result<crate::seerr::SeerrConnection, CoreError> {
        crate::seerr::SeerrModel::sign_in(
            self.transport.clone(),
            jar,
            &typed,
            &user,
            &password,
            &headers,
        )
        .await
    }

    /// Automatic Seerr sign-in with the Jellyfin account's own credentials: keeps a valid stored
    /// session, else signs in with `user` and the password from `secret` (the host's Keychain).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn seerr_auto_sign_in(
        &self,
        typed: String,
        user: String,
        stored: Option<crate::seerr::SeerrConnection>,
        secret: Arc<dyn crate::seerr::SeerrPasswordSource>,
        headers: Vec<swiftly_jellyfin::OwnHeader>,
        jar: Option<Arc<dyn crate::seerr::SeerrCookieJar>>,
    ) -> Result<crate::seerr::SeerrAutoState, CoreError> {
        Ok(crate::seerr::SeerrModel::auto_sign_in(
            self.transport.clone(),
            jar,
            &typed,
            &user,
            stored,
            secret,
            &headers,
        )
        .await)
    }

    /// The page of a person (cast entry); `origin` is the title the tap came from.
    pub fn person_model(
        &self,
        account: AccountRef,
        locale: String,
        person: crate::pages::PersonInfo,
        origin: Option<String>,
    ) -> Result<Arc<crate::pages::PersonModel>, CoreError> {
        crate::pages::PersonModel::build(
            self.transport.clone(),
            &self.host(&locale)?,
            &account,
            person,
            origin,
        )
    }

    /// The page of a video playlist; `art` is the section it was opened from.
    pub fn playlist_model(
        &self,
        account: AccountRef,
        locale: String,
        playlist: Tile,
        art: Option<String>,
    ) -> Result<Arc<crate::pages::PlaylistModel>, CoreError> {
        crate::pages::PlaylistModel::build(
            self.transport.clone(),
            &self.host(&locale)?,
            &account,
            &playlist,
            art,
        )
    }

    /// Awaits a short sleep on the async runtime, then answers with the device name.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn ping(&self, n: u32) -> Result<String, CoreError> {
        tokio::time::sleep(Duration::from_millis(2)).await;
        let device = self.platform.device_name();
        self.platform.log(format!("core: ping {n}"));
        Ok(format!("pong {n} from {device}"))
    }

    /// The picture sizes (points) tiles ask the server for: poster height and backdrop width. A host whose
    /// tiles are larger than a phone's (Apple TV: 600 and 900) calls this once after creating the core; `0`
    /// keeps the default (360 and 640).
    pub fn set_tile_image_sizes(&self, poster_height: u32, backdrop_width: u32) {
        swiftly_vm::set_tile_image_sizes(poster_height, backdrop_width);
    }

    /// Tells the core this device is a TV (Apple TV, Android TV); process-wide. Call once after creating the core on a
    /// TV. There the genres are always their own rows (the chip form does not exist), also when the stored or synced
    /// setting `genreChips` is on; the stored value stays untouched. Phones, tablets and desktops never call it.
    pub fn set_device_is_tv(&self, tv: bool) {
        swiftly_vm::set_device_is_tv(tv);
    }

    /// The app's own version for the `Version=` of the `Authorization` header (the server's device list
    /// shows it); process-wide. Call once after creating the core. Without it the core's crate version is sent.
    pub fn set_client_version(&self, version: String) {
        *CLIENT_VERSION
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(version);
    }

    /// The device's time zone (process-wide; `None` goes back to UTC). Call once after creating the core, before the
    /// first Live TV screen; the zone is asked at every use, so a zone or DST change is followed without a new call.
    pub fn set_time_zone(&self, zone: Option<Arc<dyn TimeZoneSource>>) {
        swiftly_vm::set_zone_source(zone.map(|z| {
            Arc::new(HostZone(z)) as Arc<dyn swiftly_livetv::time::ZoneOffset + Send + Sync>
        }));
    }

    /// The system's language names for track lists and file lines (process-wide; `None` removes it again and
    /// leaves the built-in table). Call once after creating the core, before the first player opens.
    pub fn set_language_names(&self, names: Option<Arc<dyn LanguageNames>>) {
        swiftly_vm::set_name_source(
            names.map(|n| Arc::new(HostNames(n)) as Arc<dyn swiftly_vm::NameSource>),
        );
    }

    /// The name of a language code in the interface language as the track lists show it (`TrackLabel.language`,
    /// capitalised, "Unbekannt" for undetermined, an unknown code in capitals), through the installed names or
    /// the built-in table. For hosts that draw their own track rows.
    pub fn track_language(&self, raw: Option<String>, locale: String) -> Option<String> {
        swiftly_playback::track_label::language(
            raw.as_deref(),
            &swiftly_vm::LabelWords::new(swiftly_l10n::Locale::parse(&locale)),
        )
    }

    /// The host reports memory pressure (iOS memory warning, Android `onTrimMemory`): `0` keeps a quarter of the
    /// image memory, anything else drops all rebuildable memory. Disk caches stay. Answers how many caches reacted.
    /// Safe to call from any thread at any time; no lock is held while a cache trims.
    pub fn memory_warning(&self, level: u8) -> u32 {
        let reached = self.pressure.warn(TrimLevel::from_code(level));
        self.platform.log(format!(
            "core: memory warning level {level}, {reached} caches trimmed"
        ));
        u32::try_from(reached).unwrap_or(u32::MAX)
    }

    /// Whether the host's secret store has a secret under `name` (the value never crosses).
    pub fn has_secret(&self, name: String) -> bool {
        matches!(self.secrets.get(name), Ok(Some(_)))
    }

    pub fn hello_vm(&self) -> Arc<HelloVm> {
        HelloVm::new(Arc::clone(&self.platform))
    }

    /// Starts a player session over a Swift-implemented engine.
    pub fn player_probe(&self, engine: Arc<dyn EngineProbe>) -> Arc<PlayerProbe> {
        PlayerProbe::new(engine, Arc::clone(&self.platform))
    }

    /// The home page of an account (signed in; use `AccountSwitched` for the next one). HTTP is
    /// the host's (URLSession on Apple); the page snapshot goes to the host's
    /// key-value store. Nothing loads before `HomeIntent::Load`.
    pub fn home_vm(&self, account: AccountRef, locale: String) -> Result<Arc<HomeVm>, CoreError> {
        self.home_vm_with(account, locale, HomePrefs::default())
    }

    /// As `home_vm` with the home page settings (separate new rows, genre rows).
    pub fn home_vm_with(
        &self,
        account: AccountRef,
        locale: String,
        prefs: HomePrefs,
    ) -> Result<Arc<HomeVm>, CoreError> {
        let host = self.host(&locale)?;
        let vm =
            swiftly_vm::HomeVm::new(Arc::new(self.transport.clone()), host, prefs, Some(account))?;
        Ok(HomeVm::wrap(vm))
    }

    /// The grid of a library, collection or genre. Nothing loads before `LibraryIntent::Load`.
    pub fn library_vm(
        &self,
        account: AccountRef,
        locale: String,
        spec: crate::library::LibrarySpec,
    ) -> Result<Arc<LibraryVm>, CoreError> {
        let kv = Arc::new(TextKeys(Arc::clone(&self.blobs.0)));
        let vm = swiftly_vm::LibraryVm::new(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            kv,
            spec.into(),
            Some(account),
        )?;
        Ok(LibraryVm::wrap(vm))
    }

    /// Stores the order a library opens in before its page exists (a jump from elsewhere asks for one order):
    /// `sortierung.<remember_name>`, the key the library's `LibraryVm` reads when it loads.
    pub fn remember_library_sorting(
        &self,
        remember_name: String,
        sorting: swiftly_library::library_filter::Sorting,
    ) {
        let kv = TextKeys(Arc::clone(&self.blobs.0));
        swiftly_library::LibraryState::remember(sorting, &remember_name, &kv);
    }

    /// Live TV of a signed-in account: the guide, the channel list and the availability check over one
    /// shared source and guide cache. The core builds the playback profile the server gets when a channel
    /// opens (Jellyfin and Emby; Plex ignores it) from `max_streaming_bitrate` (zero or less: no limit).
    /// Nothing loads before the first `Open` intent.
    pub fn live_tv(
        &self,
        account: AccountRef,
        locale: String,
        max_streaming_bitrate: i64,
    ) -> Result<Arc<crate::livetv::LiveTv>, CoreError> {
        crate::livetv::LiveTv::build(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            &account,
            max_streaming_bitrate,
            &locale,
            Arc::clone(&self.blobs.0),
            {
                let platform = Arc::clone(&self.platform);
                Arc::new(move |line: &str| platform.log(line.to_owned()))
            },
        )
    }

    /// Search with recent terms per account.
    pub fn search_vm(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<SearchVm>, CoreError> {
        let kv = Arc::new(TextKeys(Arc::clone(&self.blobs.0)));
        let vm = swiftly_vm::SearchVm::new(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            Arc::new(TokioSleeper),
            kv,
            Some(account),
        )?;
        Ok(SearchVm::wrap(vm))
    }

    /// The client of one Swiftly Engine at `base_url` (calls under `/swiftly/v1`), over the host's HTTP. Check
    /// `engine_uses_v1` with the answer of `system()` before routing a call to it.
    pub fn engine_model(
        &self,
        base_url: String,
        device_id: String,
        device_name: String,
        client: String,
        client_version: String,
    ) -> Result<Arc<crate::engine::EngineModel>, CoreError> {
        crate::engine::EngineModel::build(
            self.transport.clone(),
            &base_url,
            swiftly_engine_client::EngineConfig {
                device_id,
                device_name,
                client,
                client_version,
            },
        )
    }

    /// The subtitle search of one title (`subtitle_language`: the settings value `utSprache`). Asks the server's
    /// subtitle providers and lets the server download a hit; nothing is sent before the first `Search` intent.
    /// A Plex account is refused (check `subtitle_search_offered` first and hide the entry).
    pub fn subtitle_search_vm(
        &self,
        account: AccountRef,
        locale: String,
        item_id: String,
        subtitle_language: String,
    ) -> Result<Arc<SubtitleSearchVm>, CoreError> {
        let vm = swiftly_vm::SubtitleSearchVm::new(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            Arc::new(TokioSleeper),
            &account,
            &item_id,
            &subtitle_language,
        )?;
        Ok(SubtitleSearchVm::wrap(vm))
    }

    /// The server page of a Jellyfin account (counts, running tasks, streams, load, drives, scan and restart). Send
    /// `Start` when the page is on screen and `Stop` when it left; nothing is read before. Other accounts are refused
    /// (check `SeerrHub::profile_entry` first and show no row).
    pub fn server_admin_vm(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<ServerAdminVm>, CoreError> {
        let vm = swiftly_vm::ServerAdminVm::new(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            Arc::new(TokioSleeper),
            &account,
        )?;
        Ok(ServerAdminVm::wrap(vm))
    }

    /// The log files of a Jellyfin account's server. Nothing is read before the first `Load`.
    pub fn server_logs_vm(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<ServerLogsVm>, CoreError> {
        let vm = swiftly_vm::ServerLogsVm::new(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            &account,
        )?;
        Ok(ServerLogsVm::wrap(vm))
    }

    /// A movie or episode page, started from the tile that was tapped.
    pub fn detail_vm(
        &self,
        account: AccountRef,
        locale: String,
        tile: Tile,
    ) -> Result<Arc<DetailVm>, CoreError> {
        let vm = swiftly_vm::DetailVm::new(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            item_of(&tile),
            Some(account),
        )?;
        Ok(DetailVm::wrap(vm))
    }

    /// The report queue of the player screens for one account (`account_key`: how the app files
    /// stops that did not get through, `ServerSession.storageAccount`). Keep it as long as the
    /// account is signed in.
    pub fn play_reporter(
        &self,
        account: AccountRef,
        locale: String,
        account_key: String,
    ) -> Result<Arc<crate::player::PlayReporter>, CoreError> {
        crate::player::PlayReporter::build(
            self.transport.foreign(),
            &self.host(&locale)?,
            &self.store,
            &account,
            &account_key,
        )
    }

    /// The player of one title over a host engine (AetherDriver, AVPlayer, VLC). Reports go to
    /// the server through the host's HTTP; nothing loads before `PlayerVm::start`.
    pub fn player_vm(
        &self,
        account: AccountRef,
        locale: String,
        start: crate::player::PlayerStart,
        prefs: swiftly_vm::PlayerPrefs,
        engine: Arc<dyn crate::player::PlayerEngine>,
    ) -> Result<Arc<crate::player::PlayerVm>, CoreError> {
        let key = account.user_id.clone();
        self.player_vm_keyed(account, key, locale, start, prefs, engine)
    }

    /// `player_vm` with the key the app files this account's unsent stops under
    /// (`ServerSession.storageAccount`; `player_vm` takes the user id, which is only the same for
    /// Jellyfin and Emby). The screens use this one.
    pub fn player_vm_keyed(
        &self,
        account: AccountRef,
        account_key: String,
        locale: String,
        start: crate::player::PlayerStart,
        prefs: swiftly_vm::PlayerPrefs,
        engine: Arc<dyn crate::player::PlayerEngine>,
    ) -> Result<Arc<crate::player::PlayerVm>, CoreError> {
        crate::player::PlayerVm::build(
            self.transport.foreign(),
            &self.host(&locale)?,
            &self.store,
            &self.platform,
            &account,
            &account_key,
            start,
            prefs,
            engine,
            None,
        )
    }

    /// `player_vm_keyed` whose reports go through the queue of the app's own `PlayReporter`: one stop lock and
    /// one order for the core's start/progress reports and the app's stop, so a stop is never sent twice and a
    /// late progress after it is dropped.
    pub fn player_vm_shared(
        &self,
        owner: crate::player::PlayerAccount,
        start: crate::player::PlayerStart,
        prefs: swiftly_vm::PlayerPrefs,
        engine: Arc<dyn crate::player::PlayerEngine>,
        reporter: Arc<crate::player::PlayReporter>,
    ) -> Result<Arc<crate::player::PlayerVm>, CoreError> {
        crate::player::PlayerVm::build(
            self.transport.foreign(),
            &self.host(&owner.locale)?,
            &self.store,
            &self.platform,
            &owner.account,
            &owner.key,
            start,
            prefs,
            engine,
            Some(reporter.shared_desk()),
        )
    }

    /// The play plan of a title for the player screens: the start (profile of the engine,
    /// version, resume, starting tracks, sections, chapters, trickplay), the versions to choose
    /// from, or the reason there is nothing to play.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn play_plan(
        &self,
        account: AccountRef,
        locale: String,
        request: crate::play_start::PlayPlanRequest,
    ) -> Result<crate::play_start::PlayPlanAnswer, CoreError> {
        crate::play_start::play_plan(
            self.transport.foreign(),
            &self.host(&locale)?,
            &self.store,
            &account,
            request,
        )
        .await
    }

    /// The whole home page as one JSON document with German keys, in the shape the Android
    /// Compose code has always parsed (`Kern.home`): all rails with all their tiles. Same loader
    /// and text rules as `HomeVm`; the Android adapter returns this string unchanged.
    /// The options travel as one record: an exported function with more than eight FFI arguments
    /// put the rest on the stack, where JNA on arm64 read them wrong (`Werkzeuge/ffi-arity-check.py`).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_home(
        &self,
        account: AccountRef,
        locale: String,
        options: LegacyHomeOptions,
    ) -> Result<String, CoreError> {
        let args = swiftly_vm::LegacyHomeArgs {
            libraries_off: options.libraries_off,
            next_up_skip_rewatched: options.next_up_skip_rewatched,
            next_up_max_days: options.next_up_max_days,
            one_row: options.one_row,
            downloaded: options.downloaded,
            disconnected: options.disconnected,
            stored: options.stored,
            from: options.hidden,
            film_library: options.film_library,
            series_library: options.series_library,
            genres: options.genres,
            as_chips: options.as_chips,
            tv: swiftly_vm::device_is_tv(),
            libraries: options.libraries.into_bytes(),
        };
        let transport = Arc::new(self.transport.clone());
        Ok(swiftly_vm::legacy_home_json(&transport, &self.host(&locale)?, &account, &args).await?)
    }

    /// One page of a library as the old `Kern.libraryPage` answered it (`titel`, `gesamt`).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_library_page(
        &self,
        account: AccountRef,
        locale: String,
        request: LegacyLibraryPageRequest,
    ) -> Result<String, CoreError> {
        let args = swiftly_vm::LegacyPageArgs {
            library: request.library,
            art: request.art,
            sorting: request.sorting,
            filter: request.filter,
            genre: String::new(),
            since: request.since,
            count: request.count,
        };
        self.run_legacy_library(account, &locale, swiftly_vm::LegacyLibraryCall::Page, &args)
            .await
    }

    /// The watchlist page as the old `Kern.watchlist` answered it.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_watchlist(
        &self,
        account: AccountRef,
        locale: String,
        genre: String,
        sorting: String,
        since: i64,
        count: i64,
    ) -> Result<String, CoreError> {
        let args = swiftly_vm::LegacyPageArgs {
            sorting,
            genre,
            since,
            count,
            ..Default::default()
        };
        self.run_legacy_library(
            account,
            &locale,
            swiftly_vm::LegacyLibraryCall::Watchlist,
            &args,
        )
        .await
    }

    /// The titles of a genre as the old `Kern.genre` answered it.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_genre(
        &self,
        account: AccountRef,
        locale: String,
        name: String,
    ) -> Result<String, CoreError> {
        self.run_legacy_library(
            account,
            &locale,
            swiftly_vm::LegacyLibraryCall::Genre(name),
            &swiftly_vm::LegacyPageArgs::default(),
        )
        .await
    }

    /// One page of a genre, most recently added first, with the server's total (`titel`, `gesamt`).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_genre_page(
        &self,
        account: AccountRef,
        locale: String,
        name: String,
        since: i64,
        count: i64,
    ) -> Result<String, CoreError> {
        let args = swiftly_vm::LegacyPageArgs {
            since,
            count,
            ..Default::default()
        };
        self.run_legacy_library(
            account,
            &locale,
            swiftly_vm::LegacyLibraryCall::GenrePage(name),
            &args,
        )
        .await
    }

    /// `Kern.can`: whether the account's kind has the capability (`ServerCapability` raw value, e.g. `syncPlay`).
    pub fn legacy_can(&self, kind: swiftly_jellyfin::ServerKind, capability: String) -> bool {
        swiftly_vm::capabilities_for(kind).iter().any(|c| {
            let name = format!("{c:?}");
            let mut chars = name.chars();
            chars
                .next()
                .is_some_and(|f| format!("{}{}", f.to_lowercase(), chars.as_str()) == capability)
        })
    }

    /// What the core last learned about this account's server: `requests_enabled` is true until an Engine says
    /// otherwise. Cheap and offline; `probe_server` refreshes it.
    pub fn server_facts(&self, account: AccountRef) -> ServerFacts {
        self.facts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&facts_key(&account.base_url))
            .cloned()
            .unwrap_or_else(|| ServerFacts {
                requests_known: account.server_kind != swiftly_jellyfin::ServerKind::Swiftly,
                ..ServerFacts::default()
            })
    }

    /// Asks a Swiftly Engine for `/swiftly/v1/system` and keeps the answer; call it when the app connects and on
    /// every reconnect. Other servers are not asked and read as the default. A failed question keeps the last
    /// answer (a flaky network must not flip the Requests tab).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn probe_server(&self, account: AccountRef) -> Result<ServerFacts, CoreError> {
        if account.server_kind != swiftly_jellyfin::ServerKind::Swiftly {
            return Ok(ServerFacts::default());
        }
        let client = swiftly_vm::make_client(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        )?;
        if let Some(system) = client.engine_system().await {
            let facts = ServerFacts {
                requests_enabled: system.requests_on(),
                features: system.features,
                requests_known: true,
            };
            self.facts
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(facts_key(&account.base_url), facts);
        }
        Ok(self.server_facts(account))
    }

    /// `Kern.serverName`: the server's public name.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_server_name(&self, account: AccountRef) -> Result<String, CoreError> {
        let client = swiftly_vm::make_client(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        )?;
        Ok(client
            .public_system_info()
            .await?
            .server_name
            .unwrap_or_default())
    }

    /// `Kern.accountDefaults`: `nextAutomatic|downloadRight|convertAllowed|qualitySelectable` (`1`, `0` or empty; `|||1` without
    /// an answer).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_account_defaults(&self, account: AccountRef) -> Result<String, CoreError> {
        let text = |v: Option<bool>| v.map_or("", |b| if b { "1" } else { "0" });
        let Ok(client) = swiftly_vm::make_client(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        ) else {
            return Ok("|||1".into());
        };
        let Some(g) = client.account_defaults().await else {
            return Ok("|||1".into());
        };
        Ok(format!(
            "{}|{}|{}|{}",
            text(g.next_episode_automatic),
            text(g.downloads_allowed),
            text(g.convert_allowed),
            if g.download_quality_selectable() {
                "1"
            } else {
                "0"
            }
        ))
    }

    /// `Policy.IsAdministrator` of the signed-in account (`GET Users/{id}`), the input of `SeerrHub::profile_entry`.
    /// False for Plex, so the Profile entry then shows no server section. No answer (offline, a sign-in the server refuses) is an
    /// error and not a "no": the Apple app remembers an answer per account, and a "no" from the time of the refusal stood there
    /// after the new sign-in until the next launch.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn is_administrator(&self, account: AccountRef) -> Result<bool, CoreError> {
        let Ok(client) = swiftly_vm::make_client(
            &Arc::new(self.transport.clone()),
            &self.host("en")?,
            &account,
        ) else {
            return Ok(false);
        };
        let answer = client.account_defaults().await;
        answer
            .map(|g| g.is_administrator.unwrap_or(false))
            .ok_or_else(|| CoreError::Failed {
                message: "no answer".to_owned(),
            })
    }

    /// The genre names as the old `Kern.genres` answered it.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_genres(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<String, CoreError> {
        self.run_legacy_library(
            account,
            &locale,
            swiftly_vm::LegacyLibraryCall::Genres,
            &swiftly_vm::LegacyPageArgs::default(),
        )
        .await
    }

    /// The flat result list of the old `Kern.search` (movies and series, each work once, the hit line under the poster).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn legacy_search(
        &self,
        account: AccountRef,
        locale: String,
        term: String,
        libraries_off: Vec<String>,
    ) -> Result<String, CoreError> {
        let transport = Arc::new(self.transport.clone());
        swiftly_vm::legacy_search_json(
            &transport,
            &self.host(&locale)?,
            &account,
            &term,
            &libraries_off,
        )
        .await
        .map_err(|e| CoreError::page(&e))
    }

    /// Title, series and person pages of an account as the old `Kern` answered them. Make a new one after an
    /// account switch.
    pub fn legacy_detail(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<crate::legacy_detail::LegacyDetail>, CoreError> {
        let transport = Arc::new(self.transport.clone());
        let inner = swiftly_vm::LegacyDetail::new(&transport, &self.host(&locale)?, &account)?;
        Ok(crate::legacy_detail::LegacyDetail::new(inner))
    }

    /// Title, series and person pages of a Plex account (same answers as [`Self::legacy_detail`]).
    pub fn legacy_plex_detail(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<crate::legacy_plex_detail::LegacyPlexDetail>, CoreError> {
        let transport = Arc::new(self.transport.clone());
        let inner = swiftly_vm::LegacyPlexDetail::new(&transport, &self.host(&locale)?, &account)?;
        Ok(crate::legacy_plex_detail::LegacyPlexDetail::new(inner))
    }

    /// The open title of an account as the old `Kern` kept it (plan, tracks, chapters, trickplay). Make a new one after
    /// an account switch.
    pub fn legacy_playback(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<crate::legacy_playback::LegacyPlayback>, CoreError> {
        let transport = Arc::new(self.transport.clone());
        let host = self.host(&locale)?;
        // Stops that did not get through go back to the app in the answer (it stores them), not into the core's store.
        let desk = crate::player::report_desk_with(
            self.transport.foreign(),
            &host,
            &account,
            &account.user_id,
            0.0,
            Arc::new(crate::legacy_playback::NoPending),
        )?;
        let inner = swiftly_vm::LegacyPlayback::new(&transport, &host, &account, Arc::new(desk))?;
        Ok(crate::legacy_playback::LegacyPlayback::new(inner))
    }

    /// The library section state of an account (`sectionOffering`, `sectionPage`, collections, playlists), as the old
    /// `Kern` kept it. Make a new one after an account switch.
    pub fn legacy_library(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Result<Arc<crate::legacy_library::LegacyLibrary>, CoreError> {
        let transport = Arc::new(self.transport.clone());
        let inner = swiftly_vm::LegacySection::new(&transport, &self.host(&locale)?, &account)?;
        Ok(crate::legacy_library::LegacyLibrary::new(inner))
    }

    /// The plan of a title alone: one `PlaybackInfo` request with the Aether profile
    /// (`JellyfinClient.playbackPlan`), without resume, tracks, next episode or extras.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn play_plan_only(
        &self,
        account: AccountRef,
        locale: String,
        request: crate::play_start::PlanOnlyRequest,
    ) -> Result<crate::play_start::PlanOnly, CoreError> {
        crate::play_start::play_plan_only(
            self.transport.foreign(),
            &self.host(&locale)?,
            &account,
            &request,
        )
        .await
    }

    /// The skip sections (intro, recap, outro ...) of a title; empty when the server knows none.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn play_sections(
        &self,
        account: AccountRef,
        locale: String,
        item_id: String,
    ) -> Result<Vec<crate::player::PlayerSection>, CoreError> {
        crate::play_start::play_sections(
            self.transport.foreign(),
            &self.host(&locale)?,
            &account,
            &item_id,
        )
        .await
    }

    /// The preview sheets (trickplay) of a version; `None` when the server has none.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn play_trickplay(
        &self,
        account: AccountRef,
        locale: String,
        item_id: String,
        source: Option<String>,
    ) -> Result<Option<crate::player::PlayerTrickplay>, CoreError> {
        crate::play_start::play_trickplay(
            self.transport.foreign(),
            &self.host(&locale)?,
            &account,
            &item_id,
            source.as_deref(),
        )
        .await
    }

    /// The chapters of a title, cleaned for the bar.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn play_chapters(
        &self,
        account: AccountRef,
        locale: String,
        item_id: String,
        source: Option<String>,
    ) -> Result<Vec<crate::player::PlayerChapter>, CoreError> {
        crate::play_start::play_chapters(
            self.transport.foreign(),
            &self.host(&locale)?,
            &account,
            &item_id,
            source.as_deref(),
        )
        .await
    }

    /// The settings screens; values live in the host's key-value store.
    pub fn settings_vm(
        &self,
        locale: String,
        facts: crate::settings::SettingsFacts,
    ) -> Arc<crate::settings::SettingsVm> {
        crate::settings::SettingsVm::new(Arc::clone(&self.store), &locale, facts)
    }

    /// The settings screens over the host's typed store (`UserDefaults`): the core and the
    /// `@AppStorage` screens read and write the same keys.
    pub fn settings_vm_native(
        &self,
        store: Arc<dyn crate::settings::SettingsStore>,
        locale: String,
        facts: crate::settings::SettingsFacts,
    ) -> Arc<crate::settings::SettingsVm> {
        crate::settings::SettingsVm::native(store, &locale, facts)
    }

    /// The address a title is downloaded from (`quality`: `original`, `hd1080`, `hd720`, `sd480`;
    /// `audio_index` cuts the file to one audio track). Same rules as the desktop shell: the plain
    /// stream address for the original, a converting stream otherwise, and an explicit "downloads
    /// not allowed" gives the 403 the server would. Pure: no request is made. A host answers
    /// `DownloadHost::request_address` with it.
    pub fn download_address(
        &self,
        account: AccountRef,
        locale: String,
        id: String,
        source: Option<String>,
        quality: String,
        audio_index: Option<i64>,
    ) -> Result<String, CoreError> {
        use swiftly_jellyfin::{ClientConfig, DownloadConversion, JellyfinClient, Session};
        use swiftly_rules::download_quality::DownloadQuality;
        let host = self.host(&locale)?;
        let config = ClientConfig::new(&account.device_id, &host.device_name, &host.client_version)
            .kind(account.server_kind);
        let client = JellyfinClient::new(
            swiftly_vm::Shared(Arc::new(self.transport.foreign().clone())),
            &account.base_url,
            config,
        )?;
        client.set_session(Some(Session {
            access_token: account.token.clone(),
            user_id: account.user_id.clone(),
            user_name: String::new(),
            server_url: account.base_url.clone(),
            kind: account.server_kind,
        }));
        let level = DownloadQuality::from_raw_value(&quality).unwrap_or(DownloadQuality::Original);
        let conversion = (|| {
            Some(DownloadConversion {
                video_bitrate: level.image_bitrate()?,
                audio_bitrate: level.audio_bitrate()?,
                height: level.height()?,
                width: level.width()?,
                channels: level.audio_channels()?,
            })
        })();
        let url = client.download_url(&id, source.as_deref(), conversion, audio_index)?;
        Ok(url.to_string())
    }

    /// The downloads list over the host's transfer layer. Send `SignIn` to load the list.
    pub fn downloads_vm(
        &self,
        host: Arc<dyn crate::downloads::DownloadHost>,
        locale: String,
        only_over_wlan: bool,
        next_auto: bool,
    ) -> Arc<crate::downloads::DownloadsVm> {
        crate::downloads::DownloadsVm::new(
            host,
            Arc::clone(&self.store),
            Arc::clone(&self.platform),
            &locale,
            only_over_wlan,
            next_auto,
        )
    }

    /// The series behind a tile that is being pressed (a series tile: its own id; an episode tile: its series' id) is
    /// asked ahead (seasons, where the viewer is, the first episodes), so the page that opens a moment later has its
    /// season picker and episode rows in frame 1. Nothing happens for a series that is already stored or on its way.
    pub fn warm_series(&self, account: AccountRef, locale: String, series_id: String) {
        if let Ok(host) = self.host(&locale) {
            swiftly_vm::warm_series_ids(
                &Arc::new(self.transport.clone()),
                &host,
                &account,
                &[series_id],
            );
        }
    }

    /// The address of the head picture the page of a tile will ask for (same size and quality as the page itself), known
    /// from the tile's marks and the stored copy of the title. The host starts that download on finger-down, so the
    /// picture is on its way and the server has resized it by the time the page is there. `None` when nothing names a
    /// head picture yet.
    pub fn head_picture_ahead(
        &self,
        account: AccountRef,
        locale: String,
        tile: Tile,
    ) -> Option<String> {
        let host = self.host(&locale).ok()?;
        swiftly_vm::head_picture_ahead(
            &Arc::new(self.transport.clone()),
            &host,
            &account,
            item_of(&tile),
        )
    }

    /// A series page, started from the tile that was tapped.
    pub fn series_vm(
        &self,
        account: AccountRef,
        locale: String,
        tile: Tile,
        spec: SeriesSpec,
    ) -> Result<Arc<SeriesVm>, CoreError> {
        let vm = swiftly_vm::SeriesVm::new(
            Arc::new(self.transport.clone()),
            self.host(&locale)?,
            item_of(&tile),
            spec,
            Some(account),
        )?;
        Ok(SeriesVm::wrap(vm))
    }

    /// A message from the account's WebSocket (`RemoteEvent::Unreadable` carries texts the channel
    /// does not use; the host may also pass every raw message): `LibraryChanged` and
    /// `UserDataChanged` mark the cached lists and titles stale and the open screens refresh.
    /// Anything else is ignored.
    pub fn cache_event(&self, account: AccountRef, message: String) {
        if let (Some(cache), Some(event)) = (&self.cache, swiftly_cache::parse_ws(&message)) {
            cache.apply_event(&account, &event);
        }
    }

    /// The polling fallback: the host calls this on a timer while its WebSocket is down (or when
    /// the app returns to the front); every cached list of the account is marked stale and the
    /// open screens refresh.
    pub fn cache_lists_changed(&self, account: AccountRef) {
        if let Some(cache) = &self.cache {
            cache.lists_changed(&account);
        }
    }

    /// Where the count of "the account's lists went stale" stands. The core reloads its own Home and library grids when
    /// the server socket reports a change from another device, after a link that really dropped and after a delete; a
    /// host that draws its pages itself reads this count when its page opens and then waits with `lists_stale_after`.
    /// `0` when the core has no cache.
    pub fn lists_stale_version(&self, account: AccountRef) -> u64 {
        self.stale.as_ref().map_or(0, |s| s.version(&account))
    }

    /// Resolves with the new count once the account's lists went stale after `seen` (at once if they already did;
    /// a burst answers once). Cancelling the call ends the wait. The host then reloads its page and keeps the rows
    /// on screen meanwhile.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn lists_stale_after(
        &self,
        account: AccountRef,
        seen: u64,
    ) -> Result<u64, CoreError> {
        Ok(match &self.stale {
            Some(stale) => stale.after(&account, seen).await,
            None => std::future::pending().await,
        })
    }

    /// Deletes everything cached for the account (sign-out, removed account), voids the answers that were still on their
    /// way and keeps nothing a page of it loads after that, until the account signs in again.
    pub fn cache_forget(&self, account: AccountRef) {
        if let Some(cache) = &self.cache {
            cache.signed_out(&account, &account.key());
        }
    }

    /// The account is signed in (again) and stored: what its pages load is kept again ([`Self::cache_forget`]). For the host that
    /// keeps its accounts itself (Android); a Plex sign-in may bring the token that signed out.
    pub fn cache_signed_in(&self, account: AccountRef) {
        if let Some(cache) = &self.cache {
            cache.signed_in(&account.base_url, &account.user_id, &account.key());
        }
    }

    /// Bytes the cache database holds (settings screen, tests).
    pub fn cache_disk_bytes(&self) -> u64 {
        self.cache
            .as_ref()
            .map_or(0, |c| c.entity_cache().disk_bytes())
    }

    /// Everything the core keeps in `Platform.cache_dir()` for the settings line "Cache": the
    /// cache database plus the picture plate (`images/`). Plain (blocking) file sizes, 0 when
    /// there is no cache directory.
    pub fn cache_size_bytes(&self) -> u64 {
        let plate = self.platform.cache_dir().map_or(0, |dir| {
            dir_size(&std::path::Path::new(&dir).join("images"))
        });
        self.cache_disk_bytes() + plate
    }

    /// The picture loader: memory cache, disk plate in `cache_dir` (the host's `Platform.cache_dir()`,
    /// `None` keeps everything in memory), fetch through the host's HTTP. One per app; a memory warning
    /// reaches it through `memory_warning`.
    pub fn image_loader(
        &self,
        cache_dir: Option<String>,
        device: crate::images::ImageDevice,
    ) -> Arc<crate::images::ImageLoader> {
        let loader =
            crate::images::ImageLoader::build(self.transport.foreign().clone(), cache_dir, device);
        self.pressure.register(&loader.trim_sink());
        loader
    }

    /// The look state (selection, gifts, try-on, effects switch) over the host's key-value store.
    pub fn look_model(&self) -> Arc<crate::looks::LookModel> {
        crate::looks::LookModel::build(Arc::clone(&self.store))
    }

    /// The takeover card of a signed-in user on this device.
    pub fn takeover_model(
        &self,
        account: AccountRef,
        locale: String,
    ) -> Arc<crate::takeover::TakeoverModel> {
        crate::takeover::TakeoverModel::build(&locale, &account.device_id, &account.user_id)
    }

    /// The server calls of "continue here" and "play on" (Jellyfin accounts).
    pub fn takeover_calls(
        &self,
        account: AccountRef,
    ) -> Result<Arc<crate::takeover_calls::TakeoverCalls>, CoreError> {
        Ok(crate::takeover_calls::TakeoverCalls::build(
            self.transport.clone(),
            self.host("en")?,
            account,
        ))
    }

    /// The polling and hand-over flow of a signed-in user on this device.
    pub fn handoff_flow(&self, account: AccountRef) -> Arc<crate::takeover::HandoffFlowModel> {
        crate::takeover::HandoffFlowModel::build(&account.device_id, &account.user_id)
    }

    /// The support state (status, watch time, prompt history) over the host's key-value store.
    pub fn support_model(&self) -> Arc<crate::looks::SupportModel> {
        crate::looks::SupportModel::build(Arc::clone(&self.store))
    }
}

impl Core {
    async fn run_legacy_library(
        &self,
        account: AccountRef,
        locale: &str,
        call: swiftly_vm::LegacyLibraryCall,
        args: &swiftly_vm::LegacyPageArgs,
    ) -> Result<String, CoreError> {
        let transport = Arc::new(self.transport.clone());
        swiftly_vm::legacy_library_json(&transport, &self.host(locale)?, &account, call, args)
            .await
            .map_err(|e| CoreError::page(&e))
    }

    pub(crate) fn host(&self, locale: &str) -> Result<Host, CoreError> {
        let spawner = match (&self.runtime, &self.fallback) {
            (Some(owned), _) => CoreSpawner {
                handle: owned.handle().clone(),
                _owner: Some(Arc::clone(owned)),
            },
            (None, Some(handle)) => CoreSpawner {
                handle: handle.clone(),
                _owner: None,
            },
            (None, None) => {
                return Err(CoreError::Failed {
                    message: "the async runtime is not available".to_owned(),
                });
            }
        };
        Ok(Host {
            spawner: Arc::new(spawner),
            clock: Arc::new(SystemClock),
            store: Arc::clone(&self.blobs) as _,
            locale: Locale::parse(locale),
            device_name: self.platform.device_name(),
            client_version: CLIENT_VERSION
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned()),
            zone: swiftly_vm::system_zone(),
            cache: self.cache.clone(),
        })
    }
}

/// Bytes of all files below `dir` (0 when it does not exist); links are not followed.
fn dir_size(dir: &std::path::Path) -> u64 {
    let Ok(read) = std::fs::read_dir(dir) else {
        return 0;
    };
    read.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

/// Opens `core-cache.sqlite` in the platform's cache directory. A file that cannot be opened is
/// replaced by the cache itself; if even that fails (read-only disk) the cache lives in memory.
fn open_cache(platform: &dyn Platform) -> Option<swiftly_vm::ViewCache> {
    let dir = platform.cache_dir().map(std::path::PathBuf::from);
    swiftly_vm::ViewCache::open_in(dir.as_deref(), |why| platform.log(why))
}

#[cfg(test)]
mod size_tests {
    #[test]
    fn dir_size_sums_nested_files() {
        let d = std::env::temp_dir().join(format!("swiftly-size-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("x"), [0u8; 10]).unwrap();
        std::fs::write(d.join("a/b/y"), [0u8; 5]).unwrap();
        assert_eq!(super::dir_size(&d), 15);
        assert_eq!(super::dir_size(&d.join("none")), 0);
        std::fs::remove_dir_all(&d).unwrap();
    }
}

#[cfg(test)]
mod stale_tests {
    use super::*;
    use crate::stores::{KeyValueStore, SecretStore};
    use crate::transport::{HttpClient, HttpFailure, NetRequest, NetResponse};
    use swiftly_jellyfin::ServerKind;

    struct Quiet;
    impl Platform for Quiet {
        fn device_name(&self) -> String {
            "test".to_owned()
        }
        fn log(&self, _line: String) {}
        fn cache_dir(&self) -> Option<String> {
            None
        }
    }
    struct Empty;
    impl SecretStore for Empty {
        fn get(&self, _name: String) -> Result<Option<String>, crate::stores::SecretError> {
            Ok(None)
        }
        fn set(&self, _name: String, _value: String) -> Result<(), crate::stores::SecretError> {
            Ok(())
        }
        fn remove(&self, _name: String) -> Result<(), crate::stores::SecretError> {
            Ok(())
        }
    }
    impl KeyValueStore for Empty {
        fn get(&self, _key: String) -> Option<Vec<u8>> {
            None
        }
        fn set(&self, _key: String, _value: Vec<u8>) {}
        fn remove(&self, _key: String) {}
    }
    struct Offline;
    #[async_trait::async_trait]
    impl HttpClient for Offline {
        async fn send(&self, _r: NetRequest) -> Result<NetResponse, HttpFailure> {
            Err(HttpFailure::Network { code: -1009 })
        }
    }

    /// The user's own data; a refused sign-in gets 401.
    struct People;
    #[async_trait::async_trait]
    impl HttpClient for People {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            let refused = r.headers.iter().any(|h| h.value.contains("EXPIRED"));
            let admin = r.url.contains("lena");
            Ok(NetResponse {
                status: if refused { 401 } else { 200 },
                headers: vec![],
                body: format!(r#"{{"Policy":{{"IsAdministrator":{admin}}}}}"#).into_bytes(),
                url: Some(r.url),
            })
        }
    }

    /// Green: `cargo test -p swiftly-uniffi a_refused_sign_in_is_no_answer`. Red: the same with
    /// `.unwrap_or(false)` over the whole answer in `is_administrator`.
    #[tokio::test]
    async fn a_refused_sign_in_is_no_answer_about_the_administrator() {
        let core = |http| {
            Core::new(
                Arc::new(Quiet),
                Arc::new(Empty),
                Arc::new(Memory::default()),
                http,
            )
        };
        let people = core(Arc::new(People) as Arc<dyn HttpClient>);
        let expired = AccountRef {
            token: "EXPIRED".into(),
            ..account("lena")
        };
        assert!(people.is_administrator(expired).await.is_err());
        assert!(people.is_administrator(account("lena")).await.unwrap());
        assert!(!people.is_administrator(account("mara")).await.unwrap());
        let offline = core(Arc::new(Offline) as Arc<dyn HttpClient>);
        assert!(offline.is_administrator(account("lena")).await.is_err());
    }

    fn account(user: &str) -> AccountRef {
        AccountRef {
            base_url: "https://one.example".into(),
            user_id: user.into(),
            token: "TOKEN".into(),
            server_kind: ServerKind::Jellyfin,
            device_id: "d".into(),
            plex_machine_id: None,
            plex_account_token: None,
            plex_is_local: None,
        }
    }

    /// Records every request; answers 204.
    #[derive(Default)]
    struct Tape(std::sync::Mutex<Vec<(String, String)>>);
    #[async_trait::async_trait]
    impl HttpClient for Tape {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            let body = String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()).into_owned();
            self.0.lock().unwrap().push((r.url, body));
            Ok(NetResponse {
                status: 204,
                headers: vec![],
                body: vec![],
                url: None,
            })
        }
    }

    /// A key-value store in memory.
    #[derive(Default)]
    struct Memory(std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>);
    impl KeyValueStore for Memory {
        fn get(&self, key: String) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(&key).cloned()
        }
        fn set(&self, key: String, value: Vec<u8>) {
            self.0.lock().unwrap().insert(key, value);
        }
        fn remove(&self, key: String) {
            self.0.lock().unwrap().remove(&key);
        }
    }

    /// A jump into a library stores its order under the key the library page reads, through the core.
    #[test]
    fn a_jump_stores_the_library_order_under_the_pages_key() {
        use swiftly_library::SortingExt;
        use swiftly_library::library_filter::Sorting;
        let kv = Arc::new(Memory::default());
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::clone(&kv) as Arc<dyn KeyValueStore>,
            Arc::new(Offline),
        );
        core.remember_library_sorting("filme".into(), Sorting::Latest);
        let stored = kv
            .get("sortierung.filme".into())
            .map(|b| String::from_utf8(b).unwrap());
        assert_eq!(stored.as_deref(), Some(Sorting::Latest.raw_value()));
        let state = swiftly_library::LibraryState::new(Some("filme"), &TextKeys(kv));
        assert_eq!(state.sorting, Sorting::Latest);
    }

    /// Signed out and in again within one run, with the same token (Plex): what the account loads is kept again.
    #[test]
    fn an_account_that_is_back_with_the_same_token_is_kept_again() {
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Empty),
            Arc::new(Offline),
        );
        let who = AccountRef {
            base_url: "https://media.test".into(),
            user_id: "u1".into(),
            token: "the same".into(),
            server_kind: ServerKind::Plex,
            device_id: "d".into(),
            plex_machine_id: None,
            plex_account_token: None,
            plex_is_local: None,
        };
        let stores = || {
            let cache = core.cache.as_ref().expect("cache").entity_cache();
            let scope = swiftly_vm::ViewCache::scope(&who);
            let row = ("film".to_owned(), b"{}".to_vec());
            let _ = cache.put_entities(&cache.ticket(&scope), "tile", &[row]);
            cache.get_entity(&scope, "tile", "film").is_some()
        };
        assert!(stores());
        core.cache_forget(who.clone());
        assert!(!stores());
        core.cache_signed_in(who.clone());
        assert!(stores());
    }

    /// The settings page reads the sync state from the core: nothing but the facts the shell knows goes in.
    #[test]
    fn the_settings_tree_reads_the_cores_own_sync_state() {
        use crate::settings_sync::{SyncEventInfo, SyncStateInfo};
        use crate::settings_tree::{SettingsAddable, SettingsAppFactsNow, SettingsSyncLine};
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Empty),
            Arc::new(Tape::default()),
        );
        let facts = || SettingsAppFactsNow {
            kind: ServerKind::Jellyfin,
            live_tv: false,
            look: swiftly_vm::settings_tree::LookCardPart::NoLook,
            account_name: "Anna".into(),
            is_administrator: false,
            hub: None,
            downloads_running: 0,
            version: "Swiftly Player 1.1.2".into(),
            supporter: false,
            cloud_available: true,
            addable: SettingsAddable {
                loaded: false,
                offline: false,
                libraries: vec![],
                genres: vec![],
                collections: vec![],
            },
            seerr: None,
            disk_total_bytes: 0,
            several_servers: false,
            new_layout: false,
        };
        assert_eq!(core.sync_state(), SyncStateInfo::Off);
        assert_eq!(
            core.settings_tree_input_now(facts(), "en".into()).sync,
            SettingsSyncLine::Off
        );
        let on = core.sync_event(SyncEventInfo::SwitchOn { now: 10.0 });
        assert!(matches!(on.state, SyncStateInfo::Running { .. }));
        assert_eq!(core.sync_state(), on.state);
        assert_eq!(
            core.settings_tree_input_now(facts(), "en".into()).sync,
            SettingsSyncLine::Running
        );
        core.sync_event(SyncEventInfo::Agreed { now: 20.0 });
        assert!(matches!(
            core.settings_tree_input_now(facts(), "en".into()).sync,
            SettingsSyncLine::Idle { .. }
        ));
    }

    struct NoEngine;
    impl crate::PlayerEngine for NoEngine {
        fn load(&self, _: crate::PlayerLoad) {}
        fn play(&self) {}
        fn pause(&self) {}
        fn seek(&self, _: f64) {}
        fn set_rate(&self, _: f32) {}
        fn set_volume(&self, _: u8) {}
        fn set_audio_delay(&self, _: i32) {}
        fn set_subtitle_delay(&self, _: i32) {}
        fn select_audio(&self, _: i32) -> bool {
            true
        }
        fn select_subtitle(&self, _: i32) -> crate::PlayerSubtitleRoute {
            crate::PlayerSubtitleRoute::Cues
        }
        fn set_fill(&self, _: bool) {}
        fn set_picture(&self, _: crate::PlayerPictureMode) {}
        fn place(&self, _: crate::PlayerRect) {}
        fn stop(&self, _: bool) {}
        fn pip(&self, _: crate::PlayerPip) {}
        fn live_edge(&self) {}
    }

    /// A restart keeps the channel watched last: what a tune stored for this server (the session store's record) is the
    /// channel list's last channel when Live TV is built again from the same store, so the guide opens on it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_restart_keeps_the_channel_watched_last() {
        let kv = Arc::new(Memory::default());
        kv.set(
            "liveSession.last.https://one.example".into(),
            br#"{"last":"ch7"}"#.to_vec(),
        );
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::clone(&kv) as Arc<dyn KeyValueStore>,
            Arc::new(Offline),
        );
        let tv = core.live_tv(account("u1"), "de".into(), 0).unwrap();
        let vm = tv.live_tv_vm(
            Arc::new(NoEngine),
            swiftly_vm::PlayerPrefs {
                back_seconds: 10,
                forward_seconds: 10,
                auto_skip: false,
                next_automatic: false,
                network_favorable: true,
                direct_play: true,
                bitrate_limit: 0,
                convert_allowed: true,
            },
            "s1".into(),
            crate::livetv::AppTabInputs {
                live_available: true,
                live_enabled: true,
                wide: false,
                watchlist: true,
                downloads_on: true,
                hidden: vec![],
                active_downloads: 0,
            },
            vec![],
            vec![],
        );
        let channels = vm.channels();
        let tune = |id: &str| swiftly_livetv::TuneRef::Jellyfin {
            item_id: id.to_owned(),
        };
        channels.loaded_for_test(vec![
            swiftly_livetv::Channel::new("ch1", "101", "One", tune("ch1")),
            swiftly_livetv::Channel::new("ch7", "107", "Seven", tune("ch7")),
        ]);
        assert_eq!(
            channels.last_channel().map(|c| c.id),
            Some("ch7".to_owned())
        );
    }

    /// Answers one channel and counts how often the list was asked for.
    #[derive(Default)]
    struct Lineup(std::sync::atomic::AtomicUsize);
    #[async_trait::async_trait]
    impl HttpClient for Lineup {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            let list = r.url.contains("/LiveTv/Channels");
            if list {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            let body = if list {
                r#"{"Items":[{"Id":"c1","Name":"One","ChannelNumber":"1","Type":"TvChannel"}],"TotalRecordCount":1}"#
            } else {
                r#"{"Items":[],"TotalRecordCount":0}"#
            };
            Ok(NetResponse {
                status: 200,
                headers: vec![],
                body: body.as_bytes().to_vec(),
                url: None,
            })
        }
    }

    /// Runs view model work on the test's runtime, whose clock is paused.
    struct TestSpawner;
    impl swiftly_vm::Spawner for TestSpawner {
        fn spawn(&self, task: std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>) {
            drop(tokio::spawn(task));
        }
    }
    struct TestTime(tokio::time::Instant);
    impl swiftly_vm::Clock for TestTime {
        fn now(&self) -> f64 {
            1_800_000_000.0 + self.0.elapsed().as_secs_f64()
        }
    }

    /// Every app over these bindings loads the channel list again every five minutes while it is in sight.
    #[tokio::test(start_paused = true)]
    async fn the_channel_list_loads_again_every_five_minutes() {
        use crate::livetv::LiveChannelsIntent as Do;
        use std::sync::atomic::Ordering;
        let http = Arc::new(Lineup::default());
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Empty),
            Arc::clone(&http) as Arc<dyn HttpClient>,
        );
        let mut host = core.host("de").unwrap();
        host.spawner = Arc::new(TestSpawner);
        host.clock = Arc::new(TestTime(tokio::time::Instant::now()));
        let tv = crate::livetv::LiveTv::build(
            Arc::new(core.transport.clone()),
            host,
            &account("u1"),
            0,
            "de",
            Arc::clone(&core.blobs.0),
            Arc::new(|_: &str| {}),
        )
        .unwrap();
        let channels = tv.channels_vm(vec![], vec![]);
        let asked = || http.0.load(Ordering::SeqCst);
        let pass = |seconds| tokio::time::sleep(std::time::Duration::from_secs(seconds));
        channels.send(Do::Open);
        channels.send(Do::Visible { on: true });
        pass(290).await;
        assert_eq!(asked(), 1, "one load when the page opens");
        // Nobody reads the list meanwhile: the core does not wait for the app to pick anything up.
        pass(80).await;
        assert_eq!(asked(), 2, "again after five minutes");
        channels.send(Do::Visible { on: false });
        pass(900).await;
        assert_eq!(asked(), 2, "not while it is out of sight");
        channels.send(Do::Visible { on: true });
        pass(70).await;
        assert_eq!(asked(), 3, "again once it is back in sight");
    }

    /// Live TV as one start of the app builds it from what the app stored.
    fn live_channels(
        server: ServerKind,
        favourites: Vec<String>,
        hidden: Vec<String>,
    ) -> Arc<crate::livetv::LiveChannelsVm> {
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Empty),
            Arc::new(Offline),
        );
        let account = AccountRef {
            server_kind: server,
            plex_machine_id: (server == ServerKind::Plex).then(|| "m1".into()),
            ..account("u1")
        };
        let tv = core.live_tv(account, "de".into(), 0).unwrap();
        let vm = tv.live_tv_vm(
            Arc::new(NoEngine),
            swiftly_vm::PlayerPrefs {
                back_seconds: 10,
                forward_seconds: 10,
                auto_skip: false,
                next_automatic: false,
                network_favorable: true,
                direct_play: true,
                bitrate_limit: 0,
                convert_allowed: true,
            },
            "s1".into(),
            crate::livetv::AppTabInputs {
                live_available: true,
                live_enabled: true,
                wide: false,
                watchlist: true,
                downloads_on: true,
                hidden: vec![],
                active_downloads: 0,
            },
            favourites,
            hidden,
        );
        let channels = vm.channels();
        channels.loaded_for_test(
            ["ch1", "ch2"]
                .map(|id| {
                    swiftly_livetv::Channel::new(
                        id,
                        "1",
                        id,
                        swiftly_livetv::TuneRef::Jellyfin {
                            item_id: id.to_owned(),
                        },
                    )
                })
                .to_vec(),
        );
        channels
    }

    /// A hidden channel is found again: the menu of any other channel opens "Sender bearbeiten", and that page has it with its
    /// switch off.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_single_hidden_channel_is_reached_from_the_menu_of_another() {
        use crate::livetv::{LiveChannelsIntent as I, page::LiveChannelAction as A};
        use crate::player_menus::PlayerMenuSystem as S;
        let channels = live_channels(ServerKind::Jellyfin, vec![], vec!["ch2".into()]);
        for system in [S::Apple, S::Android, S::Desktop] {
            let menu = channels.channel_menu("ch1".into(), false, false, system);
            let last = menu.last().unwrap();
            assert_eq!(
                (last.action, last.label.as_str()),
                (A::Edit, "Sender bearbeiten")
            );
        }
        let shown = || -> Vec<(String, bool)> {
            channels
                .edit_list()
                .into_iter()
                .map(|e| (e.channel.id, e.shown))
                .collect()
        };
        assert_eq!(shown(), [("ch1".into(), true), ("ch2".into(), false)]);
        channels.send(I::Hide {
            channel_id: "ch2".into(),
            hidden: false,
        });
        assert_eq!(shown(), [("ch1".into(), true), ("ch2".into(), true)]);
    }

    /// F-444: the player asks for the row of its channel, which the chosen group need not list.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_row_of_a_channel_does_not_depend_on_the_group() {
        use crate::livetv::LiveChannelsIntent as I;
        let channels = live_channels(ServerKind::Plex, vec!["ch1".into()], vec![]);
        channels.send(I::Group {
            id: "favourites".into(),
        });
        let listed: Vec<String> = channels
            .rows(0, 10)
            .into_iter()
            .map(|r| r.channel.id)
            .collect();
        assert_eq!(listed, ["ch1"]);
        assert_eq!(channels.row_of("ch2".into()).unwrap().channel.name, "ch2");
        assert!(channels.row_of("gone".into()).is_none());
    }

    /// Hidden channels and the favourites of a Plex server outlive a restart: a shell sends the intent, takes the effects,
    /// stores the lists and hands them to the next start.
    #[tokio::test(flavor = "multi_thread")]
    async fn hidden_channels_and_plex_favourites_outlive_a_restart() {
        use crate::livetv::{LiveChannelsEffect as E, LiveChannelsIntent as I};
        let first = live_channels(ServerKind::Plex, vec![], vec![]);
        let seen = first.version();
        first.send(I::ToggleFavourite {
            channel_id: "ch1".into(),
        });
        first.send(I::Hide {
            channel_id: "ch2".into(),
            hidden: true,
        });
        assert!(
            first.version() > seen,
            "a shell that waits for the bell comes"
        );
        let (mut favourites, mut hidden) = (vec![], vec![]);
        for e in first.take_effects() {
            match e {
                E::SaveLocalFavourites { channel_ids } => favourites = channel_ids,
                E::SaveHidden { channel_ids } => hidden = channel_ids,
                _ => {}
            }
        }
        let next = live_channels(ServerKind::Plex, favourites, hidden);
        let ids = |v: Vec<crate::livetv::LiveChannelCard>| -> Vec<String> {
            v.into_iter().map(|c| c.id).collect()
        };
        assert_eq!(ids(next.hidden_channels()), ["ch2"]);
        assert_eq!(ids(next.mini_list("favourites".into())), ["ch1"]);
    }

    /// A favourite the server refuses: the flag goes back and the shell gets the finished sentence, once.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_refused_live_favourite_brings_its_sentence_to_the_shell() {
        use crate::livetv::{LiveChannelsEffect, LiveChannelsIntent};
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Empty),
            Arc::new(Offline),
        );
        let tv = core.live_tv(account("u1"), "de".into(), 0).unwrap();
        let vm = tv.live_tv_vm(
            Arc::new(NoEngine),
            swiftly_vm::PlayerPrefs {
                back_seconds: 10,
                forward_seconds: 10,
                auto_skip: false,
                next_automatic: false,
                network_favorable: true,
                direct_play: true,
                bitrate_limit: 0,
                convert_allowed: true,
            },
            "s1".into(),
            crate::livetv::AppTabInputs {
                live_available: true,
                live_enabled: true,
                wide: false,
                watchlist: true,
                downloads_on: true,
                hidden: vec![],
                active_downloads: 0,
            },
            vec![],
            vec![],
        );
        let channels = vm.channels();
        channels.loaded_for_test(vec![swiftly_livetv::Channel::new(
            "ch1",
            "101",
            "One",
            swiftly_livetv::TuneRef::Jellyfin {
                item_id: "ch1".to_owned(),
            },
        )]);
        channels.take_effects();
        channels.send(LiveChannelsIntent::ToggleFavourite {
            channel_id: "ch1".to_owned(),
        });
        let told = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let mut seen = 0;
            loop {
                let told: Vec<_> = channels
                    .take_effects()
                    .into_iter()
                    .filter(|e| matches!(e, LiveChannelsEffect::FavouriteRolledBack { .. }))
                    .collect();
                if !told.is_empty() {
                    return told;
                }
                seen = channels.changed(seen).await.unwrap().version;
            }
        })
        .await
        .expect("the refusal rang the bell");
        assert_eq!(
            told,
            [LiveChannelsEffect::FavouriteRolledBack {
                channel_id: "ch1".to_owned(),
                message: "Das hat nicht geklappt.".to_owned(),
            }]
        );
        assert!(channels.take_effects().is_empty(), "told once");
    }

    /// The live player reports through the real reporter: one `Start` with the stream id, and the server's answer
    /// reaches the caller (that answer is the session's `StartAcked`).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_live_start_reaches_the_server_with_its_stream_id_and_is_acknowledged() {
        use swiftly_jellyfin::{PlayMethod, ReportPlan};
        use swiftly_vm::{ReportKind, ReportMessage, ReportOutcome};
        let tape = Arc::new(Tape::default());
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Empty),
            Arc::<Tape>::clone(&tape),
        );
        let tv = core.live_tv(account("u1"), "de".into(), 0).unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel();
        tv.player_reporter().report_acked(
            ReportMessage {
                kind: ReportKind::Start,
                item_id: "ch1".into(),
                plan: ReportPlan {
                    play_session_id: None,
                    media_source_id: None,
                    method: PlayMethod::Transcode,
                },
                seconds: 0.0,
                tracks: swiftly_jellyfin::TrackIndices {
                    audio: None,
                    subtitle: None,
                },
                runtime_ms: None,
                live_stream_id: Some("LS-1".into()),
            },
            Box::new(move |o| {
                let _ = tx.send(o);
            }),
        );
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(5), rx)
            .await
            .expect("the start was never answered")
            .unwrap();
        assert_eq!(outcome, ReportOutcome::Sent);
        let seen = tape.0.lock().unwrap().clone();
        let starts: Vec<_> = seen
            .iter()
            .filter(|(u, b)| u.ends_with("/Sessions/Playing") && b.contains("LS-1"))
            .collect();
        assert_eq!(starts.len(), 1, "{seen:?}");
        assert!(starts[0].1.contains("LiveStreamId"));
    }

    /// Seerr on https that refuses the account and the old session: how often it was signed in to, and what came over http.
    #[derive(Default)]
    struct Refusing(
        std::sync::atomic::AtomicUsize,
        std::sync::atomic::AtomicUsize,
    );
    #[async_trait::async_trait]
    impl HttpClient for Refusing {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            let sign_in = r.url.ends_with("/auth/jellyfin");
            if sign_in {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            if r.url.starts_with("http://") {
                self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            let refused = sign_in || r.url.ends_with("/auth/me");
            Ok(NetResponse {
                status: if refused { 401 } else { 200 },
                headers: vec![],
                body: br#"{"version":"2.0.0"}"#.to_vec(),
                url: Some(r.url),
            })
        }
    }

    /// The account's password; `forget` counts as a loss.
    #[derive(Default)]
    struct Password(std::sync::atomic::AtomicBool);
    impl crate::seerr::SeerrPasswordSource for Password {
        fn password(&self) -> Option<String> {
            Some("made-up".into())
        }
        fn remember(&self, _: String) {}
        fn forget(&self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// Android's account list as one text. Unknown, damaged and empty lists remove nothing; a whole one clears once, and the
    /// device remembers it.
    #[test]
    fn stray_seerr_passwords_go_once_and_only_with_a_whole_account_list() {
        use crate::seerr_stray::{SeerrAccountsText, SeerrPasswordNames, replica};
        struct Text(Option<String>);
        impl SeerrAccountsText for Text {
            fn text(&self) -> Option<String> {
                self.0.clone()
            }
        }
        let kv = Arc::new(Memory::default());
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::clone(&kv) as Arc<dyn KeyValueStore>,
            Arc::new(Refusing::default()) as Arc<dyn HttpClient>,
        );
        let names = Arc::new(replica::Names::new("anna"));
        let clear = |text: Option<&str>| {
            core.clear_stray_seerr_passwords(
                Arc::clone(&names) as Arc<dyn SeerrPasswordNames>,
                Arc::new(Text(text.map(str::to_owned))),
            )
        };
        let session = format!(
            r#"{{"accessToken":"t","userID":"1","userName":"Anna","serverURL":"{}"}}"#,
            replica::HOME
        );
        let whole = crate::legacy_bundle::legacy_bundle_record(session, String::new());
        assert!(whole.contains("Anna"), "{whole}");
        let damaged = r#"{"konten":"{","aktiveArt":"jellyfin"}"#;
        for text in [None, Some(""), Some("{"), Some(damaged)] {
            assert!(!clear(text), "{text:?}");
            assert_eq!(names.count(), 2, "{text:?}");
        }
        assert!(clear(Some(&whole)));
        assert_eq!(
            *names.0.lock().unwrap(),
            [swiftly_seerr::password_slot(replica::HOME, "anna")]
        );
        assert!(
            kv.get(swiftly_seerr::STRAY_PASSWORDS_CLEARED.into())
                .is_some()
        );
        assert!(clear(None), "done: asks nobody again");
    }

    /// The silent move keeps the password of a refused account and asks again only after `seerr_move_retry`. What it
    /// stores is the address, nothing of the password. The old session is given up: no request takes it over http again.
    /// Green: `cargo test -p swiftly-uniffi a_refused_https_move`. Red: the same after
    /// `perl -pi -e 's/refused\.remember\(&address\)/()/' crates/swiftly-seerr/src/https_move.rs`, or after
    /// `perl -pi -e 's/^\s*deciding\.end\(&end\);//' crates/swiftly-uniffi/src/core.rs`.
    #[tokio::test]
    async fn a_refused_https_move_keeps_the_password_and_waits_for_the_retry() {
        use std::sync::atomic::Ordering::SeqCst;
        let (kv, net, secret) = (
            Arc::new(Memory::default()),
            Arc::new(Refusing::default()),
            Arc::new(Password::default()),
        );
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::clone(&kv) as Arc<dyn KeyValueStore>,
            Arc::clone(&net) as Arc<dyn HttpClient>,
        );
        core.seerr_note_engines(vec!["https://engine.example.de".into()]);
        assert_eq!(
            core.transport.moved.is_engine("https://ENGINE.example.de/"),
            Some(true)
        );
        let http = "http://media.example.de:5055";
        let start = || {
            core.seerr_move_to_https(
                crate::seerr::SeerrMoveStart {
                    server: "https://media.example.de".into(),
                    mode: swiftly_seerr::SeerrMode::Auto,
                    media_address: Some("https://media.example.de".into()),
                    config: swiftly_seerr::SeerrServerConfig::found(http).map(|c| c.to_json()),
                    stored: crate::seerr::SeerrConnection {
                        address: http.into(),
                        cookie: "connect.sid=alt".into(),
                        headers: vec![],
                    },
                    user: Some("Tester".into()),
                    plex_token: None,
                    media_is_engine: false,
                },
                Some(Arc::clone(&secret) as Arc<dyn crate::seerr::SeerrPasswordSource>),
                None,
            )
        };
        let end = crate::seerr::SeerrMoveEnd::SignInAgain;
        assert_eq!(start().await.unwrap(), end);
        assert_eq!(start().await.unwrap(), end);
        let old = crate::seerr::SeerrConnection {
            address: http.into(),
            cookie: "connect.sid=alt".into(),
            headers: vec![],
        };
        let _ = core.seerr_model(old, None).applies().await;
        assert_eq!(net.1.load(SeqCst), 0, "nothing over http");
        assert_eq!(net.0.load(SeqCst), 1, "asked once");
        assert!(!secret.0.load(SeqCst), "the password stays");
        let slot = swiftly_seerr::move_refused_slot("https://media.example.de", "tester");
        assert_eq!(
            kv.get(slot).as_deref(),
            Some(b"https://media.example.de:5055".as_slice())
        );
        core.seerr_move_retry("https://media.example.de".into(), "tester".into());
        assert_eq!(start().await.unwrap(), end);
        assert_eq!(net.0.load(SeqCst), 2);
    }

    /// Seerr on https does not know the old session, and the sign-in there gets no answer: the check of the session tells the
    /// host "no answer", so nothing leaves the screen. A clear refusal afterwards ends it.
    /// Green: `cargo test -p swiftly-uniffi a_move_without_an_answer`. Red: the same after
    /// `perl -pi -e 's/verdict\.of\(answer\)/let _ = verdict;\n        answer/' crates/swiftly-uniffi/src/transport.rs`.
    #[tokio::test]
    async fn a_move_without_an_answer_does_not_end_the_session() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        /// The sign-in is answered only when `0` is set; everything else as [`Refusing`] does.
        #[derive(Default)]
        struct Silent(AtomicBool, Refusing);
        #[async_trait::async_trait]
        impl HttpClient for Silent {
            async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
                if r.url.ends_with("/auth/jellyfin") && !self.0.load(SeqCst) {
                    return Err(HttpFailure::Network { code: -1001 });
                }
                self.1.send(r).await
            }
        }
        let net = Arc::new(Silent::default());
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Memory::default()),
            Arc::clone(&net) as Arc<dyn HttpClient>,
        );
        let http = "http://media.example.de:5055";
        let old = || crate::seerr::SeerrConnection {
            address: http.into(),
            cookie: "connect.sid=alt".into(),
            headers: vec![],
        };
        let start = || {
            core.seerr_move_to_https(
                crate::seerr::SeerrMoveStart {
                    server: "https://media.example.de".into(),
                    mode: swiftly_seerr::SeerrMode::Auto,
                    media_address: Some("https://media.example.de".into()),
                    config: swiftly_seerr::SeerrServerConfig::found(http).map(|c| c.to_json()),
                    stored: old(),
                    user: Some("Tester".into()),
                    plex_token: None,
                    media_is_engine: false,
                },
                Some(Arc::new(Password::default()) as Arc<dyn crate::seerr::SeerrPasswordSource>),
                None,
            )
        };
        assert_eq!(
            start().await.unwrap(),
            crate::seerr::SeerrMoveEnd::Unchanged
        );
        let model = core.seerr_model(old(), None);
        assert_eq!(
            model.applies().await.unwrap(),
            swiftly_seerr::SeerrSessionState::Unreachable
        );
        net.0.store(true, SeqCst);
        assert_eq!(
            start().await.unwrap(),
            crate::seerr::SeerrMoveEnd::SignInAgain
        );
        assert_eq!(net.1.1.load(SeqCst), 0, "nothing over http");
    }

    /// Seerr on https that takes the old session; what still came over http.
    #[derive(Default)]
    struct Taking(std::sync::Mutex<Vec<String>>);
    #[async_trait::async_trait]
    impl HttpClient for Taking {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            self.0.lock().unwrap().push(r.url.clone());
            Ok(NetResponse {
                status: 200,
                headers: vec![],
                body: br#"{"version":"2.0.0","id":1,"displayName":"Lena"}"#.to_vec(),
                url: Some(r.url),
            })
        }
    }

    /// Seerr on http and maybe on https; https answers whether Seerr is there only when it is let go. What came in.
    struct SlowHttps(
        bool,
        std::sync::Mutex<Vec<String>>,
        tokio::sync::watch::Sender<bool>,
    );
    #[async_trait::async_trait]
    impl HttpClient for SlowHttps {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            self.1.lock().unwrap().push(r.url.clone());
            if r.url.starts_with("https://") {
                let _ = self.2.subscribe().wait_for(|go| *go).await;
                if !self.0 {
                    return Err(HttpFailure::Network { code: -1004 });
                }
            }
            Ok(NetResponse {
                status: 200,
                headers: vec![],
                body: br#"{"version":"2.0.0","id":1,"displayName":"Lena"}"#.to_vec(),
                url: Some(r.url),
            })
        }
    }

    /// Many pages ask Seerr at the start, none of them waits by itself: while the move is being decided nothing goes out over
    /// http. Then they ask where it ended: on https, or, without Seerr there, over http as before. The same while the opened
    /// Seerr page moves the session.
    /// Green: `cargo test -p swiftly-uniffi the_requests_of_a_start`. Red: the same after
    /// `perl -pi -e 's/if self\.decides\(request\)/if false/' crates/swiftly-seerr/src/https_move.rs`.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_requests_of_a_start_wait_for_the_move() {
        for (on_https, page) in [(true, false), (false, false), (true, true), (false, true)] {
            let go = tokio::sync::watch::Sender::new(false);
            let net = Arc::new(SlowHttps(on_https, std::sync::Mutex::default(), go));
            let core = Core::new(
                Arc::new(Quiet),
                Arc::new(Empty),
                Arc::new(Memory::default()),
                Arc::clone(&net) as Arc<dyn HttpClient>,
            );
            let http = "http://media.example.de:5055";
            let old = || crate::seerr::SeerrConnection {
                address: http.into(),
                cookie: "connect.sid=alt".into(),
                headers: vec![],
            };
            let (mode, media) = (swiftly_seerr::SeerrMode::Auto, "https://media.example.de");
            let config = swiftly_seerr::SeerrServerConfig::found(http).map(|c| c.to_json());
            let moving = {
                let (core, stored) = (Arc::clone(&core), old());
                tokio::spawn(async move {
                    if page {
                        let start = crate::seerr_setup_screen::SeerrLinkStart {
                            mode,
                            media_address: Some(media.into()),
                            is_admin: false,
                            config,
                            stored: Some(stored),
                            user: Some("tester".into()),
                            plex_token: None,
                            media_is_engine: false,
                            own_account: false,
                        };
                        let page = core.seerr_setup("de".into(), None);
                        page.start_linked(start, None).await.unwrap();
                    } else {
                        let start = crate::seerr::SeerrMoveStart {
                            server: media.into(),
                            mode,
                            media_address: Some(media.into()),
                            config,
                            stored,
                            user: Some("tester".into()),
                            plex_token: None,
                            media_is_engine: false,
                        };
                        core.seerr_move_to_https(start, None, None).await.unwrap();
                    }
                })
            };
            while net.1.lock().unwrap().is_empty() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            let pages: Vec<_> = (0..12)
                .map(|n| {
                    let model = core.seerr_model(old(), None);
                    tokio::spawn(async move {
                        if n % 2 == 0 {
                            let _ = model.applies().await;
                        } else {
                            let _ = model.detail("movie".into(), n).await;
                        }
                    })
                })
                .collect();
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            let over_http = || {
                let seen = net.1.lock().unwrap();
                seen.iter().filter(|u| u.starts_with("http://")).count()
            };
            // Let go before the assertion, so a red run ends too.
            let early = over_http();
            net.2.send_replace(true);
            assert_eq!(early, 0, "over http while the move was being decided");
            moving.await.unwrap();
            for page in pages {
                page.await.unwrap();
            }
            assert_eq!(over_http() == 0, on_https, "{:?}", net.1.lock().unwrap());
        }
    }

    /// The Seerr page moves the session: a page built before with the old one asks over https from then on.
    /// Green: `cargo test -p swiftly-uniffi an_open_page_follows`. Red: the same after
    /// `perl -pi -e 's/self\.moved\.keep.*//' crates/swiftly-uniffi/src/seerr_setup_screen.rs`.
    #[tokio::test]
    async fn an_open_page_follows_the_move_of_the_seerr_page() {
        let net = Arc::new(Taking::default());
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Memory::default()),
            Arc::clone(&net) as Arc<dyn HttpClient>,
        );
        let http = "http://media.example.de:5055";
        let old = || crate::seerr::SeerrConnection {
            address: http.into(),
            cookie: "connect.sid=alt".into(),
            headers: vec![],
        };
        let open = core.seerr_model(old(), None);
        let page = core.seerr_setup("de".into(), None);
        let start = crate::seerr_setup_screen::SeerrLinkStart {
            mode: swiftly_seerr::SeerrMode::Auto,
            media_address: Some("https://media.example.de".into()),
            is_admin: false,
            config: swiftly_seerr::SeerrServerConfig::found(http).map(|c| c.to_json()),
            stored: Some(old()),
            user: Some("tester".into()),
            plex_token: None,
            media_is_engine: false,
            own_account: false,
        };
        page.start_linked(start, None).await.unwrap();
        assert!(page.info().moved);
        net.0.lock().unwrap().clear();
        let _ = open.applies().await;
        let seen = net.0.lock().unwrap().clone();
        assert!(
            !seen.is_empty() && seen.iter().all(|u| u.starts_with("https://")),
            "{seen:?}"
        );
    }

    /// What a host that draws its own pages does: read the count, wait for more, reload. The socket's messages, the
    /// polling fallback and the delete all reach it through the exported object, and only for their own account.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_host_hears_the_lists_of_its_account_go_stale() {
        let core = Core::new(
            Arc::new(Quiet),
            Arc::new(Empty),
            Arc::new(Empty),
            Arc::new(Offline),
        );
        let (mine, other) = (account("u1"), account("u2"));
        let seen = core.lists_stale_version(mine.clone());
        let waiting = {
            let (core, mine) = (Arc::clone(&core), mine.clone());
            tokio::spawn(async move { core.lists_stale_after(mine, seen).await.unwrap() })
        };
        // Another account's message and a message that touches no list move nothing.
        core.cache_event(
            other.clone(),
            r#"{"MessageType":"UserDataChanged","Data":{"UserDataList":[{"ItemId":"a"}]}}"#.into(),
        );
        core.cache_event(mine.clone(), r#"{"MessageType":"KeepAlive"}"#.into());
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!waiting.is_finished(), "nothing of this account happened");
        assert_eq!(core.lists_stale_version(mine.clone()), seen);

        core.cache_event(
            mine.clone(),
            r#"{"MessageType":"UserDataChanged","Data":{"UserDataList":[{"ItemId":"a"}]}}"#.into(),
        );
        let now = waiting.await.unwrap();
        assert!(now > seen);
        // The polling fallback and the library change count as well; a wait from the newest count parks again.
        core.cache_lists_changed(mine.clone());
        core.cache_event(
            mine.clone(),
            r#"{"MessageType":"LibraryChanged","Data":{"ItemsRemoved":["b"]}}"#.into(),
        );
        assert!(core.lists_stale_after(mine.clone(), now).await.unwrap() > now);
        let newest = core.lists_stale_version(mine.clone());
        let parked = tokio::time::timeout(
            std::time::Duration::from_millis(50),
            core.lists_stale_after(mine, newest),
        )
        .await;
        assert!(parked.is_err());
    }
}
