//! The real app behind the screens: accounts in the secret store, settings in the config directory, the real
//! transport, the sign-in flow, and the pieces every view model needs (`Host`, `AccountRef`, key-value stores).

use crate::login_screen::{Pending, SignInBackend};
use crate::net::AppTransport;
use crate::signin_flows::{self, EmbyFound, PlexEvent, SharedPlex};
use crate::store::{DirStore, FileKeyValue, PlatformSecrets, cache_dir, config_dir};
use futures_executor::ThreadPool;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use swiftly_accounts::{
    Account, AccountBundle, CameFrom, SecretStore, ServerBundles, load_bundles, save_bundles,
};
use swiftly_jellyfin::discovery::FoundServer;
use swiftly_jellyfin::{
    ClientConfig, JellyfinClient, LoginCode, OwnHeader, OwnHeaders, QuickConnectState, ServerKind,
};
use swiftly_library::KeyValue;
use swiftly_net::{ErrorKind, ReqwestTransport, TlsOptions, TransportConfig};
use swiftly_seerr::Seerr;
use swiftly_settings::{JsonFileStore, KeyValueStore, Value};
use swiftly_vm::{AccountRef, Host, Shared, Sleeper, Spawner, SystemClock};

/// Runs view model effects on a small pool; the transport hops to tokio by itself.
struct Pool(ThreadPool);

impl Spawner for Pool {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        use futures_util::FutureExt;
        // A panicking task must not take its worker thread down (the panic hook has already written `crash.log`).
        self.0
            .spawn_ok(std::panic::AssertUnwindSafe(task).catch_unwind().map(drop));
    }
}

/// Sleeps on the tokio runtime.
pub struct TokioSleeper(pub tokio::runtime::Handle);

impl Sleeper for TokioSleeper {
    fn sleep(&self, seconds: f64) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let h = self.0.clone();
        Box::pin(async move {
            // The timer is made inside the runtime: this future is polled on the view model pool, where tokio's
            // `sleep(..)` has no reactor and panics ("there is no reactor running"), which left the search on
            // its skeleton tiles for good.
            let d = std::time::Duration::from_secs_f64(seconds.max(0.0));
            let slept = h.spawn(async move { tokio::time::sleep(d).await }).await;
            // The runtime is gone (the core was dropped): a wait that ends at once would let a timer's loop spin.
            if slept.is_err() {
                std::future::pending::<()>().await;
            }
        })
    }
}

/// The Jellyfin client over the shared transport.
pub type Client = JellyfinClient<Shared<AppTransport>>;

/// Everything the real app owns for its whole run.
pub struct Core {
    /// Taken out in `Drop`, see there.
    rt: Option<tokio::runtime::Runtime>,
    /// The shared transport.
    pub net: Arc<AppTransport>,
    /// Where the accounts live.
    pub secrets: Arc<dyn SecretStore>,
    /// `settings.json` in the config directory.
    pub settings: Arc<JsonFileStore>,
    /// Sorting, filters, search history.
    pub kv: Arc<dyn KeyValue>,
    device_id: String,
    host: Host,
    /// Set when the server refused the active account's token and the account was dropped; the shell takes it once.
    pub(crate) revoked: Arc<std::sync::atomic::AtomicBool>,
    /// The first Seerr requests of a start wait here while the silent move to https is decided.
    pub seerr_start: Arc<crate::seerr_start::SeerrStart>,
    /// Whether requests are on at a Swiftly Engine, and the Engine as the one that answers them.
    pub(crate) seerr_engine: crate::seerr_engine::EngineRequests,
    /// Where the player's addresses lead.
    pub(crate) ways: Arc<crate::stream_way::Ways>,
    /// Which accounts may have video converted, as far as their servers said.
    pub convert_rights: Arc<crate::live_play::ConvertRights>,
    /// The one receiver of a support from another device.
    #[cfg(feature = "share")]
    pub(crate) support: swiftly_licence::receive::OneReceiver<swiftly_vm::Shared<AppTransport>>,
    /// The one giver of the support of this device to others.
    #[cfg(feature = "share")]
    pub(crate) support_giver: swiftly_licence::give::OneGiver<swiftly_vm::Shared<AppTransport>>,
}

/// Drops the active account when `token` is its token (the core rule `sign_out_revoked`: nobody else is touched).
/// `true` when an account was dropped.
pub(crate) fn revoke_active_by_token(secrets: &dyn SecretStore, token: &str) -> bool {
    let mut all = load_bundles(secrets);
    let Some(account) = all.active().map(|b| b.active()) else {
        return false;
    };
    if account.session.access_token != token {
        return false;
    }
    let key = account.account_key();
    if swiftly_accounts::sign_out_revoked(&mut all, &key).is_none() {
        return false;
    }
    crate::sign_out::note_refused(&key);
    save_bundles(secrets, &all);
    true
}

/// A text of the TLS cases; the variable goes before the setting.
fn tls_text(settings: &JsonFileStore, key: &str, env: &str) -> Option<String> {
    std::env::var(env).ok().or_else(|| match settings.get(key) {
        Some(Value::Str(s)) if !s.is_empty() => Some(s),
        _ => None,
    })
}

/// The file with the user's own certificate authority; `None` without one.
fn own_authority(settings: &JsonFileStore) -> Option<std::io::Result<Vec<u8>>> {
    tls_text(settings, "tls.ca", "SWIFTLY_CA_FILE").map(std::fs::read)
}

/// Why the user's own certificate authority, or a part of it, does not count: the kind of the failure or the lines of the
/// transport (`left_out`). Never the path (it names the user) and nothing of the file. `None` when all of it counts.
fn authority_trouble(
    file: Option<std::io::Result<Vec<u8>>>,
    left_out: &[String],
) -> Option<String> {
    match file? {
        Err(e) => Some(format!("the file cannot be opened: {}", e.kind())),
        Ok(_) if left_out.is_empty() => None,
        Ok(_) => Some(left_out.join("\n")),
    }
}

/// The TLS cases read from the settings file (`tls.ca` path to a PEM/DER file, `tls.acceptSelfSigned`, `net.proxy`)
/// or from `SWIFTLY_CA_FILE`, `SWIFTLY_ACCEPT_SELF_SIGNED=1`, `SWIFTLY_PROXY`.
pub(crate) fn tls_options(settings: &JsonFileStore) -> TlsOptions {
    let flag = |key: &str, env: &str| {
        std::env::var(env)
            .map(|v| v == "1")
            .unwrap_or_else(|_| matches!(settings.get(key), Some(Value::Bool(true))))
    };
    let extra_roots = own_authority(settings)
        .and_then(Result::ok)
        .into_iter()
        .collect();
    TlsOptions {
        extra_roots,
        accept_invalid_certs: flag("tls.acceptSelfSigned", "SWIFTLY_ACCEPT_SELF_SIGNED"),
        proxy: tls_text(settings, "net.proxy", "SWIFTLY_PROXY"),
        ..TlsOptions::default()
    }
}

pub(crate) fn new_device_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for _ in 0..2 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

impl Drop for Core {
    /// The core can be dropped late, from the main thread's thread-local destructors while the process exits. On
    /// Windows `ExitProcess` has already killed the runtime's workers by then, and dropping a `Runtime` waits for them
    /// forever (the app hung, unkillable, after the window's close button). `shutdown_background` never waits.
    fn drop(&mut self) {
        if let Some(rt) = self.rt.take() {
            rt.shutdown_background();
        }
    }
}

/// Poster height the rails and grids ask the server for, in points: the Mac's Home rails (`HomeView`: `maxHeight: 600`;
/// its poster grid asks 500, which this covers). The default of the core (360) is a phone's.
pub const TILE_POSTER_HEIGHT: u32 = 600;
/// Width of the landscape tiles' picture (`HomeView`: `landscapeImageURL(width: 1000)`).
pub const TILE_BACKDROP_WIDTH: u32 = 1000;

/// Tells the core how large the pictures of the tiles must be asked for (once, when the real app starts). The hub still
/// raises a request to the device pixels a picture is drawn at, in steps.
pub fn apply_tile_image_sizes() {
    swiftly_vm::set_tile_image_sizes(TILE_POSTER_HEIGHT, TILE_BACKDROP_WIDTH);
}

impl Core {
    pub(crate) fn rt(&self) -> &tokio::runtime::Runtime {
        match self.rt.as_ref() {
            Some(rt) => rt,
            // Only `drop` takes the runtime out, and nothing runs after it.
            None => unreachable!("the runtime lives as long as the core"),
        }
    }

    /// The transport for the question whether a server is on https: an invalid certificate is no https there, also when the
    /// person lets the app accept one elsewhere. `None` when it cannot start.
    pub(crate) fn strict_net(&self) -> Option<Arc<AppTransport>> {
        let mut tls = tls_options(&self.settings);
        let mut net = &*self.net;
        while let AppTransport::Watched(inner, _) = net {
            net = inner;
        }
        let AppTransport::Real(_, handle) = net else {
            return Some(Arc::clone(&self.net));
        };
        if !tls.accept_invalid_certs {
            return Some(Arc::clone(&self.net));
        }
        tls.accept_invalid_certs = false;
        let real = ReqwestTransport::with_tls(TransportConfig::default(), &tls).ok()?;
        Some(Arc::new(AppTransport::Real(real, handle.clone())))
    }

    /// Opens the stores, starts the runtime and the transport.
    ///
    /// # Errors
    /// Text when the runtime, the settings file or the TLS stack cannot start.
    pub fn open() -> Result<Core, String> {
        Core::open_with(None)
    }

    /// Like [`Core::open`], but with `mock` as the transport (tests: a scripted Jellyfin, Emby or Plex server).
    ///
    /// # Errors
    /// Text when the runtime or the settings file cannot start.
    pub fn open_with(mock: Option<swiftly_net::MockTransport>) -> Result<Core, String> {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        // A damaged settings file is set aside and the app starts with defaults (accounts live in the secret store).
        // The device's time zone for the guide, once at start.
        crate::live_tv::install_time_zone();
        let t_step = std::time::Instant::now();
        let (settings, recovered) = JsonFileStore::open_or_recover(dir.join("settings.json"))
            .map_err(|e| format!("settings: {e}"))?;
        crate::stats::phase("core: settings file", t_step);
        if let Some(r) = recovered {
            crate::crash::note_error("settings recovered", &r.line());
        }
        let settings = Arc::new(settings);
        crate::store::close_to_others(&dir);
        let kv = Arc::new(FileKeyValue::open(dir.join("library.json")));
        // First start after the old Windows/Linux app: take over what it kept, once (read only on its files). Before anything
        // reads a setting, so that it counts from this start on.
        let secrets: Arc<PlatformSecrets> = Arc::new(PlatformSecrets::new());
        // Sessions and own headers leave the settings file for the place of the accounts. What it does not take now stays
        // where it is and counts; the next start tries again.
        let place = crate::store::Protected(Arc::<PlatformSecrets>::clone(&secrets));
        let stayed = settings.protect(Arc::new(place), swiftly_vm::is_protected_setting);
        if stayed > 0 {
            crate::crash::note_error("settings not moved", &format!("{stayed} stay in the file"));
        }
        let mock_is_none = mock.is_none();
        let t_step = std::time::Instant::now();
        if mock_is_none {
            crate::sign_out::before_the_take_over(secrets.as_ref(), &settings);
            crate::legacy_import::run_at_start(secrets.as_ref(), &settings);
            #[cfg(feature = "supporter-key")]
            crate::legacy_import::take_key(&settings);
            crate::legacy_import::take_settings(secrets.as_ref(), &settings, &*kv);
        }
        crate::live_play::track_texts_to_tables(&settings);
        crate::stats::phase("core: import from the old app", t_step);
        crate::desk::set_ui_percent(crate::settings_run::ui_percent(&*settings));
        // The core's own switches (empty series, delete lock) count from the first list on, not from the settings page.
        swiftly_vm::apply_stored_settings(&swiftly_settings::Settings::new(
            crate::settings_screen::Mem::shared(
                Arc::clone(&settings) as Arc<dyn swiftly_settings::KeyValueStore>
            ),
        ));
        let t_step = std::time::Instant::now();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("swiftly-net")
            .build()
            .map_err(|e| format!("runtime: {e}"))?;
        crate::stats::phase("core: network runtime", t_step);
        if mock_is_none {
            rt.spawn(crate::net_watch::report_moves());
            apply_tile_image_sizes();
        }
        let t_step = std::time::Instant::now();
        let net0 = match (mock, crate::net::host_http()) {
            (Some(m), _) => AppTransport::Mock(m),
            (None, Some(h)) => AppTransport::Host(h, rt.handle().clone()),
            (None, None) => {
                let real =
                    ReqwestTransport::with_tls(TransportConfig::default(), &tls_options(&settings))
                        .map_err(|e| format!("network: {e:?}"))?;
                if let Some(why) = authority_trouble(own_authority(&settings), real.left_out()) {
                    crate::crash::note_error("own certificate left out", &why);
                }
                AppTransport::Real(real, rt.handle().clone())
            }
        };
        crate::stats::phase("core: TLS stack and transport", t_step);
        if !crate::own_headers_kept::load(&*settings) {
            let settings = Arc::clone(&settings);
            rt.spawn(async move {
                while !crate::own_headers_kept::catch_up(&*settings) {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                }
            });
        }
        let device_id = match settings.get("device.id") {
            Some(Value::Str(s)) if !s.is_empty() => s,
            _ => {
                let id = new_device_id();
                crate::store::set_logged(&*settings, "device.id", Value::Str(id.clone()));
                id
            }
        };
        let t_step = std::time::Instant::now();
        let pool = ThreadPool::builder()
            .pool_size(2)
            .create()
            .map_err(|e| format!("pool: {e}"))?;
        let host = Host {
            spawner: Arc::new(Pool(pool)),
            clock: Arc::new(SystemClock),
            store: Arc::new(DirStore(cache_dir().join("home"))),
            locale: swiftly_l10n::current_locale(),
            device_name: device_name(),
            client_version: env!("CARGO_PKG_VERSION").into(),
            // The stored lists, titles and series structures (as the other hosts keep them): a page opens complete from the
            // tile it was opened from. Scripted runs keep the plain, cache-less core their tests are written for.
            zone: swiftly_vm::system_zone(),
            cache: if mock_is_none {
                swiftly_vm::ViewCache::open_in(Some(&cache_dir()), |why| {
                    eprintln!("swiftly-desktop: {why}")
                })
            } else {
                None
            },
        };
        crate::stats::phase("core: thread pool, host and cache file", t_step);
        // A 401 on the active account's token anywhere (a page, playback, a download) ends in the one revoked state.
        let revoked = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let net = {
            let secrets: Arc<dyn SecretStore> =
                Arc::<crate::store::PlatformSecrets>::clone(&secrets);
            let flag = Arc::clone(&revoked);
            Arc::new(AppTransport::Watched(
                Box::new(net0),
                Arc::new(move |token: &str| {
                    if revoke_active_by_token(&*secrets, token) {
                        flag.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                }),
            ))
        };
        let core = Core {
            revoked,
            seerr_start: Arc::default(),
            seerr_engine: Default::default(),
            convert_rights: Arc::default(),
            ways: Arc::new(crate::stream_way::Ways::new(
                Arc::clone(&net),
                rt.handle().clone(),
            )),
            #[cfg(feature = "share")]
            support: Default::default(),
            #[cfg(feature = "share")]
            support_giver: Default::default(),
            net,
            secrets,
            settings,
            kv,
            device_id,
            host,
            rt: Some(rt),
        };
        // A sign-out the last run did not get to finish.
        crate::sign_out::Traces::of(&core).finish_all();
        Ok(core)
    }

    /// The same core under another device name: two of them on one machine are two devices for the server.
    pub fn named_as(mut self, name: &str) -> Core {
        name.clone_into(&mut self.host.device_name);
        self
    }

    /// A client for `account` with its session set.
    pub fn client_for(&self, account: &AccountRef) -> Result<Client, ErrorKind> {
        let cfg = ClientConfig::new(
            &account.device_id,
            &self.host.device_name,
            &self.host.client_version,
        )
        .kind(account.server_kind);
        let client = JellyfinClient::new(Shared(Arc::clone(&self.net)), &account.base_url, cfg)?;
        client.set_session(Some(swiftly_jellyfin::Session {
            access_token: account.token.clone(),
            user_id: account.user_id.clone(),
            user_name: String::new(),
            server_url: account.base_url.clone(),
            kind: account.server_kind,
        }));
        Ok(client)
    }

    /// A handle of the network runtime (downloads run on it).
    pub fn handle(&self) -> tokio::runtime::Handle {
        self.rt().handle().clone()
    }

    /// A handle to the network runtime, for worker threads that block on a request.
    pub fn runtime_handle(&self) -> tokio::runtime::Handle {
        self.rt().handle().clone()
    }

    /// Runs a future on the network runtime.
    pub fn spawn(&self, fut: impl Future<Output = ()> + Send + 'static) {
        self.rt().spawn(fut);
    }

    /// The host of every view model.
    pub fn host(&self) -> Host {
        self.host.clone()
    }

    /// The sleeper of the search debounce.
    pub fn sleeper(&self) -> Arc<dyn Sleeper> {
        Arc::new(TokioSleeper(self.rt().handle().clone()))
    }

    /// The scripted transport of the tests is in use: nothing here talks to a real server.
    pub fn is_scripted(&self) -> bool {
        match &*self.net {
            AppTransport::Watched(inner, _) => matches!(**inner, AppTransport::Mock(_)),
            other => matches!(other, AppTransport::Mock(_)),
        }
    }

    /// The display name of the signed-in user, as the server names it (excluded from "mit A und B").
    pub fn account_name(&self) -> Option<String> {
        let bundles = load_bundles(&*self.secrets);
        let name = bundles.active()?.active().session.user_name.clone();
        (!name.is_empty()).then_some(name)
    }

    /// The active stored account, if there is one.
    pub fn account(&self) -> Option<AccountRef> {
        let bundles = load_bundles(&*self.secrets);
        let account = bundles.active()?.active();
        let (s, plex) = (&account.session, account.plex.as_ref());
        Some(AccountRef {
            base_url: s.server_url.clone(),
            user_id: s.user_id.clone(),
            token: s.access_token.clone(),
            server_kind: s.kind,
            device_id: self.device_id.clone(),
            plex_machine_id: plex.map(|p| p.machine_identifier.clone()),
            plex_account_token: plex.map(|p| p.account_token.clone()),
            plex_is_local: plex.map(|p| p.is_local),
        })
    }

    /// Who asks plex.tv and the Plex server.
    pub(crate) fn plex_identity(&self) -> swiftly_plex::PlexIdentity {
        let platform = if cfg!(target_os = "macos") {
            "macOS"
        } else if cfg!(windows) {
            "Windows"
        } else {
            "Linux"
        };
        swiftly_plex::PlexIdentity::new(
            &self.device_id,
            &self.host.client_version,
            platform,
            "PC",
            &self.host.device_name,
        )
    }

    /// The timer of the Plex address choice.
    pub(crate) fn plex_sleep(&self) -> swiftly_plex::Sleep {
        let sleeper = self.sleeper();
        Arc::new(move |d: std::time::Duration| sleeper.sleep(d.as_secs_f64()))
    }

    /// Forgets all accounts (sign out).
    pub fn sign_out(&self) {
        crate::live_downloads::retire_shared(None);
        let traces = crate::sign_out::Traces::of(self);
        let before = load_bundles(&*self.secrets);
        let leaving: Vec<_> = self
            .accounts_list()
            .iter()
            .filter_map(|e| {
                self.seerr_password_forget(&e.server, &e.name);
                let account = before.bundle(e.kind)?.account(&e.key)?;
                Some(crate::sign_out::Leaving::of(account, &e.suffix))
            })
            .inspect(|l| traces.begin(l))
            .collect();
        save_bundles(
            &*self.secrets,
            &ServerBundles::new(Vec::new(), ServerKind::Jellyfin),
        );
        for l in &leaving {
            traces.finish(l, crate::own_headers_kept::changes());
        }
    }

    /// The backend of the sign-in screen.
    pub fn sign_in_backend(self: &Arc<Self>) -> Rc<dyn SignInBackend> {
        Rc::new(Backend {
            core: Arc::clone(self),
            state: Arc::new(Mutex::new(Flow::default())),
        })
    }

    /// The user said "Verbinden" to plain http on a public host: remember it for that host (`StoreInsecure`).
    pub(crate) fn store_insecure_host(&self, host: &str) {
        let raw = swiftly_vm::choice_put(
            &insecure_store(&self.settings),
            &format!("http://{host}"),
            swiftly_net::InsecureChoice::Allow,
        );
        crate::store::set_logged(
            &*self.settings,
            swiftly_settings::keys::UNSICHERE_SERVER.name,
            Value::Str(raw),
        );
    }

    pub(crate) fn client(
        &self,
        base: &str,
        kind: ServerKind,
    ) -> Result<JellyfinClient<Shared<AppTransport>>, ErrorKind> {
        let cfg = ClientConfig::new(
            &self.device_id,
            &self.host.device_name,
            &self.host.client_version,
        )
        .kind(kind);
        JellyfinClient::new(Shared(Arc::clone(&self.net)), base, cfg)
    }

    /// Whether there is an active account that is still there after a restart. The app must not open on a sign-in only the
    /// memory holds (a full disk): the next start would ask for it again without a word.
    pub(crate) fn account_is_kept(&self) -> bool {
        self.account().is_some() && self.secrets.flush()
    }

    /// `name` of the account just stored, or the sentence that it could not be kept.
    fn kept(&self, name: String) -> Result<String, String> {
        if self.account_is_kept() {
            Ok(name)
        } else {
            Err(swiftly_l10n::tr("Deine Anmeldung ließ sich nicht speichern.").to_owned())
        }
    }

    /// `session` as it is recorded ([`swiftly_accounts::settle_session`]), its headers kept. Where the transport follows
    /// the way to the new address without the access, the old one would be of no use: the session keeps the new one.
    pub(crate) fn settled_session(
        &self,
        session: swiftly_jellyfin::Session,
        came: Option<&CameFrom>,
    ) -> swiftly_jellyfin::Session {
        let at = session.server_url.clone();
        let url = |address: &str| swiftly_net::Url::parse(address).ok();
        let came = came.filter(|c| {
            url(&c.asked).zip(url(&at)).is_some_and(|(asked, new)| {
                swiftly_net::same_server(&asked, &new, self.net.certificate_counts(&new))
            })
        });
        let all = load_bundles(&*self.secrets);
        let session = swiftly_accounts::settle_session(&all, session, came, None);
        if session.server_url != at
            && came.is_some_and(|c| !c.typed.is_empty())
            && let Some(url) = url(&session.server_url)
        {
            let now = OwnHeaders::registered(&url);
            crate::own_headers_kept::keep(&*self.settings, &now, &url);
        }
        session
    }

    pub(crate) fn store_session(&self, session: swiftly_jellyfin::Session) {
        self.store_account(Account::new(session));
    }

    /// Records `account` in the bundle of its kind and makes it the active one.
    pub(crate) fn store_account(&self, account: Account) {
        let kind = account.session.kind;
        let (server, user, key) = (
            account.session.server_url.clone(),
            account.session.user_id.clone(),
            account.account_key(),
        );
        let existing = load_bundles(&*self.secrets).bundle(kind).cloned();
        let (bundle, _) = AccountBundle::record_in(account, existing);
        let mut all = load_bundles(&*self.secrets);
        all.set(Some(bundle), kind);
        all.switch_to(kind);
        save_bundles(&*self.secrets, &all);
        // After it is stored: a sign-out that is still ending looks once more whether the account is back.
        if let Some(cache) = self.host().cache {
            cache.signed_in(&server, &user, &key);
        }
    }
}

use std::rc::Rc;

/// The name this machine reports to the server. A Linux session rarely exports `HOSTNAME`, so the kernel is asked: with
/// the shared fallback every Linux machine was "Desktop", and two of one person counted as the same device after a
/// reinstall (`is_own_old_session`), so neither was offered to the other.
fn device_name() -> String {
    own_name().unwrap_or_else(|| "Desktop".into())
}

/// What this machine calls itself, if it does.
pub(crate) fn own_name() -> Option<String> {
    let kernel = || std::fs::read_to_string("/proc/sys/kernel/hostname").ok();
    ["SWIFTLY_DEVICE_NAME", "HOSTNAME", "COMPUTERNAME"]
        .into_iter()
        .find_map(|key| named(std::env::var(key).ok()))
        .or_else(|| named(kernel()))
}

/// `name` without the white space around it, if anything is left.
fn named(name: Option<String>) -> Option<String> {
    let name = name?.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

#[derive(Default)]
struct Flow {
    base: Option<String>,
    code: Option<LoginCode>,
    kind: ServerKind,
    headers: Vec<OwnHeader>,
    /// The address the last check asked, when its own server answered from another one.
    came: Option<CameFrom>,
    /// The picture addresses of the Emby users the last list held (`emby_user_pictures`).
    user_pictures: Vec<Option<String>>,
    plex: SharedPlex,
    /// The open `InsecureServer` question and the http address it is about.
    insecure: Option<(swiftly_vm::InsecurePrompt, String, String)>,
}

struct Backend {
    core: Arc<Core>,
    state: Arc<Mutex<Flow>>,
}

/// The line for a failed step: the core's `readableError`, the same sentences as the Mac.
pub(crate) fn say(e: &ErrorKind) -> String {
    swiftly_l10n::error_text::readable_error(
        &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
        e,
    )
}

/// The line for a failed address check (`AppModel.connectionError`).
/// What is said when the server answers under another name: nothing goes on there without the user's word.
pub(crate) fn moved_say(address: &str) -> String {
    let refused = ErrorKind::Http {
        status: swiftly_vm::login_flow::MOVED_STATUS,
        body: None,
    };
    connection_say(&refused, address)
}

fn connection_say(e: &ErrorKind, address: &str) -> String {
    swiftly_vm::connection_error_text(
        &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
        e,
        address,
    )
}

impl Backend {
    fn spawn<T: Send + 'static>(
        &self,
        fut: impl Future<Output = T> + Send + 'static,
    ) -> Pending<T> {
        let (tx, rx) = Pending::channel();
        self.core.rt().spawn(async move {
            let _ = tx.send(fut.await);
        });
        rx
    }
    fn came(&self) -> Option<CameFrom> {
        self.state.lock().ok()?.came.clone()
    }
    fn base(&self) -> Option<String> {
        self.state.lock().ok()?.base.clone()
    }
    fn kind(&self) -> ServerKind {
        self.state.lock().map(|s| s.kind).unwrap_or_default()
    }
    fn device(&self) -> (String, String, String) {
        (
            self.core.device_id.clone(),
            self.core.host.device_name.clone(),
            self.core.host.client_version.clone(),
        )
    }
    fn identity(&self) -> swiftly_plex::PlexIdentity {
        self.core.plex_identity()
    }
    fn plex_sleep(&self) -> swiftly_plex::Sleep {
        self.core.plex_sleep()
    }
}

/// The stored answers to "connect over http anyway?" (`unsichereServer`, per server, on this device).
fn insecure_store(settings: &JsonFileStore) -> String {
    match settings.get(swiftly_settings::keys::UNSICHERE_SERVER.name) {
        Some(Value::Str(s)) => s,
        _ => String::new(),
    }
}

pub(crate) fn put_headers(core: &Core, headers: &[OwnHeader], address: &str) {
    if let Ok(url) = swiftly_net::Url::parse(address) {
        crate::own_headers_kept::keep(&*core.settings, headers, &url);
    }
}

impl SignInBackend for Backend {
    fn flow_core(&self) -> Option<Arc<Core>> {
        Some(Arc::clone(&self.core))
    }
    fn take_insecure(&self) -> Option<swiftly_vm::InsecurePrompt> {
        self.state
            .lock()
            .ok()?
            .insecure
            .as_ref()
            .map(|(p, _, _)| p.clone())
    }
    fn insecure_answer(&self, typed: &str, allow: bool) -> Pending<Result<String, String>> {
        let pending = self.state.lock().ok().and_then(|mut s| s.insecure.take());
        if let Some((_, url, first_reason)) = pending {
            let raw = swiftly_vm::choice_put(
                &insecure_store(&self.core.settings),
                &url,
                if allow {
                    swiftly_net::InsecureChoice::Allow
                } else {
                    swiftly_net::InsecureChoice::Decline
                },
            );
            crate::store::set_logged(
                &*self.core.settings,
                swiftly_settings::keys::UNSICHERE_SERVER.name,
                Value::Str(raw),
            );
            // Cancel: back to the address with the first reason; a check again would only ask again.
            if !allow {
                return self.spawn(async move { Err(first_reason) });
            }
        }
        // Allow: the same check again, now over http.
        self.connect(typed)
    }
    fn connect(&self, typed: &str) -> Pending<Result<String, String>> {
        let core = Arc::clone(&self.core);
        let state = Arc::clone(&self.state);
        let typed = typed.to_owned();
        let headers = self
            .state
            .lock()
            .map(|s| s.headers.clone())
            .unwrap_or_default();
        self.spawn(async move {
            // The core's probe (`AccountsHost.linkUp`): as typed, the other scheme only for an address typed without
            // one; the reason of the FIRST attempt is the one shown; the headers of an address that did not answer
            // are taken back.
            let first = swiftly_jellyfin::normalize_server_url_string(&typed)
                .ok_or_else(|| say(&ErrorKind::InvalidServerUrl))?;
            let mut candidates = vec![first];
            if !typed.contains("://")
                && let Some(other) = swiftly_jellyfin::reversed_server_url_string(&candidates[0])
            {
                candidates.push(other);
            }
            let cleaned = OwnHeaders::cleaned(&headers);
            let mut shown: Option<String> = None;
            for (index, address) in candidates.iter().cloned().enumerate() {
                let url = swiftly_net::Url::parse(&address).ok();
                let before = url.as_ref().map(OwnHeaders::registered);
                if !cleaned.is_empty() {
                    put_headers(&core, &cleaned, &address);
                }
                let answer = match core.client(&address, ServerKind::Jellyfin) {
                    Ok(c) => c.check_reachability_moved().await,
                    Err(e) => Err(e),
                };
                match answer {
                    Ok((_, moved)) => {
                        if moved.as_ref().is_some_and(|m| m.ask) {
                            if !cleaned.is_empty() {
                                put_headers(&core, &before.unwrap_or_default(), &address);
                            }
                            return Err(moved_say(&address));
                        }
                        let came = moved.as_ref().filter(|m| m.own).map(|_| CameFrom {
                            asked: address.clone(),
                            typed: cleaned.clone(),
                        });
                        let address = crate::own_headers_kept::settled(
                            &*core.settings,
                            &address,
                            moved.as_ref(),
                            !cleaned.is_empty(),
                            before,
                        );
                        if let Ok(mut s) = state.lock() {
                            s.base = Some(address.clone());
                            s.kind = ServerKind::Jellyfin;
                            s.came = came;
                        }
                        return Ok(address);
                    }
                    Err(e) => {
                        if let (Some(u), Some(b), false) =
                            (url.as_ref(), before, cleaned.is_empty())
                        {
                            crate::own_headers_kept::keep(&*core.settings, &b, u);
                        }
                        shown.get_or_insert_with(|| connection_say(&e, &address));
                        // u7-9: http only on the local network or after the stored answer; a public host
                        // that never answered asks first (nothing goes over http before the answer).
                        let next = candidates.get(index + 1);
                        let next_host = next
                            .and_then(|n| swiftly_vm::insecure_host(n))
                            .unwrap_or_default();
                        let stored = next.and_then(|n| {
                            swiftly_vm::choice_get(&insecure_store(&core.settings), n)
                        });
                        let decision = swiftly_net::scheme_fallback(&e, &next_host, stored);
                        if decision == swiftly_net::SchemeFallback::AskInsecure
                            && let Some(n) = next
                        {
                            let prompt = swiftly_vm::insecure_prompt_text(
                                &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
                                &next_host,
                            );
                            if let Ok(mut s) = state.lock() {
                                s.insecure =
                                    Some((prompt, n.clone(), shown.clone().unwrap_or_default()));
                            }
                            return Err(shown.unwrap_or_default());
                        }
                        let go_on = !next_host.is_empty()
                            && decision == swiftly_net::SchemeFallback::TryHttp;
                        if !go_on {
                            break;
                        }
                    }
                }
            }
            Err(shown.unwrap_or_else(|| say(&ErrorKind::InvalidServerUrl)))
        })
    }

    fn password(&self, user: &str, password: &str) -> Pending<Result<String, String>> {
        let (core, base, kind) = (Arc::clone(&self.core), self.base(), self.kind());
        let (user, password) = (user.to_owned(), password.to_owned());
        let came = self.came();
        self.spawn(async move {
            let base = base.ok_or(swiftly_l10n::tr("Erst die Serveradresse eingeben."))?;
            let client = core.client(&base, kind).map_err(|e| say(&e))?;
            let session = client
                .authenticate(&user, &password)
                .await
                .map_err(|e| say(&e))?;
            let session = core.settled_session(session, came.as_ref());
            let name = session.user_name.clone();
            if kind != ServerKind::Plex {
                core.seerr_password_remember(&session.server_url, &name, &password);
            }
            core.store_session(session);
            core.kept(name)
        })
    }

    fn quick_start(&self) -> Pending<Result<String, String>> {
        let (core, base, state) = (Arc::clone(&self.core), self.base(), Arc::clone(&self.state));
        self.spawn(async move {
            let base = base.ok_or(swiftly_l10n::tr("Erst die Serveradresse eingeben."))?;
            let client = core
                .client(&base, ServerKind::Jellyfin)
                .map_err(|e| say(&e))?;
            let code = client.quick_connect_start().await.map_err(|e| say(&e))?;
            let shown = code.code.clone();
            if let Ok(mut s) = state.lock() {
                s.code = Some(code);
            }
            Ok(shown)
        })
    }

    fn quick_poll(&self) -> Pending<signin_flows::QuickAnswer> {
        use signin_flows::QuickAnswer;
        let (core, base, state) = (Arc::clone(&self.core), self.base(), Arc::clone(&self.state));
        let came = self.came();
        self.spawn(async move {
            let Some(base) = base else {
                return QuickAnswer::Failed;
            };
            let Some(code) = state.lock().ok().and_then(|s| s.code.clone()) else {
                return QuickAnswer::Failed;
            };
            let Ok(client) = core.client(&base, ServerKind::Jellyfin) else {
                return QuickAnswer::Failed;
            };
            match client.quick_connect_ask_again(&code).await {
                QuickConnectState::Released => {
                    match client.sign_in_with_quick_connect(&code).await {
                        Ok(session) => {
                            let name = session.user_name.clone();
                            core.store_session(core.settled_session(session, came.as_ref()));
                            match core.kept(name) {
                                Ok(name) => QuickAnswer::SignedIn(name),
                                Err(why) => QuickAnswer::SignInFailed(why),
                            }
                        }
                        Err(e) => QuickAnswer::SignInFailed(say(&e)),
                    }
                }
                QuickConnectState::Expired => QuickAnswer::Expired,
                QuickConnectState::Failed => QuickAnswer::Failed,
                QuickConnectState::Opened => QuickAnswer::Waiting,
            }
        })
    }

    fn quick_share(&self, code: &str) -> Pending<Result<(), String>> {
        let (core, code) = (Arc::clone(&self.core), code.to_owned());
        self.spawn(async move {
            let account = core
                .account()
                .ok_or_else(|| say(&ErrorKind::NotAuthenticated))?;
            let client = core.client_for(&account).map_err(|e| say(&e))?;
            // No password was typed here: a 401 is a sign-in that ended.
            client.quick_connect_share(&code).await.map_err(|e| {
                swiftly_l10n::error_text::page_error(
                    &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
                    &e,
                )
            })
        })
    }

    fn quick_offered(&self) -> Pending<bool> {
        let (core, base) = (Arc::clone(&self.core), self.base());
        self.spawn(async move {
            let Some(base) = base else { return false };
            match core.client(&base, ServerKind::Jellyfin) {
                Ok(c) => c.quick_connect_enabled().await,
                Err(_) => false,
            }
        })
    }

    fn set_headers(&self, headers: &[(String, String)]) {
        if let Ok(mut s) = self.state.lock() {
            s.headers = OwnHeaders::cleaned(
                &headers
                    .iter()
                    .map(|(n, v)| OwnHeader::new(n, v))
                    .collect::<Vec<_>>(),
            );
        }
    }

    fn known_servers(&self) -> Vec<String> {
        self.core
            .accounts_list()
            .into_iter()
            .filter(|e| e.kind != ServerKind::Plex)
            .map(|e| e.server)
            .collect()
    }

    fn discover(&self) -> Option<std::sync::mpsc::Receiver<Vec<FoundServer>>> {
        Some(signin_flows::discover())
    }

    fn emby_connect(&self, typed: &str) -> Pending<Result<EmbyFound, String>> {
        let (core, state, device, typed) = (
            Arc::clone(&self.core),
            Arc::clone(&self.state),
            self.device(),
            typed.to_owned(),
        );
        let headers = self
            .state
            .lock()
            .map(|s| s.headers.clone())
            .unwrap_or_default();
        self.spawn(async move {
            for address in Seerr::both_schemes(&typed) {
                put_headers(&core, &headers, &address);
            }
            let found = signin_flows::emby_connect(Arc::clone(&core.net), &device, &typed).await?;
            // The headers of a server that has moved went along to its new address.
            if let Ok(url) = swiftly_net::Url::parse(&found.address)
                && let now = OwnHeaders::registered(&url)
                && !now.is_empty()
            {
                crate::own_headers_kept::keep(&*core.settings, &now, &url);
            }
            if let Ok(mut s) = state.lock() {
                s.base = Some(found.address.clone());
                s.kind = ServerKind::Emby;
                s.came = found.asked.clone().map(|asked| CameFrom {
                    asked,
                    typed: OwnHeaders::cleaned(&headers),
                });
            }
            Ok(found)
        })
    }

    fn emby_users(&self) -> Pending<Vec<String>> {
        let (core, device, base, state) = (
            Arc::clone(&self.core),
            self.device(),
            self.base(),
            Arc::clone(&self.state),
        );
        self.spawn(async move {
            let users = match base {
                Some(b) => {
                    signin_flows::emby_users_with_pictures(Arc::clone(&core.net), &device, &b).await
                }
                None => Vec::new(),
            };
            if let Ok(mut s) = state.lock() {
                s.user_pictures = users.iter().map(|u| u.1.clone()).collect();
            }
            users.into_iter().map(|u| u.0).collect()
        })
    }

    fn emby_user_pictures(&self) -> Vec<Option<String>> {
        self.state
            .lock()
            .map(|s| s.user_pictures.clone())
            .unwrap_or_default()
    }

    fn plex_begin(&self) -> Option<std::sync::mpsc::Receiver<PlexEvent>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let (core, identity, sleep, plex) = (
            Arc::clone(&self.core),
            self.identity(),
            self.plex_sleep(),
            Arc::clone(&self.state.lock().ok()?.plex),
        );
        *plex.lock().ok()? = Default::default();
        self.core.rt().spawn(async move {
            let svc = signin_flows::plex_service(identity, Arc::clone(&core.net));
            let pause = std::time::Duration::from_secs(1);
            signin_flows::plex_sign_in(
                &svc,
                &sleep,
                pause,
                std::time::Duration::from_secs(300),
                &plex,
                &tx,
            )
            .await;
        });
        Some(rx)
    }

    fn plex_pick(&self, index: usize, pin: &str) -> Pending<Result<Vec<(String, String)>, String>> {
        let (core, identity, pin) = (Arc::clone(&self.core), self.identity(), pin.to_owned());
        let Some(plex) = self.state.lock().ok().map(|s| Arc::clone(&s.plex)) else {
            return Pending::channel().1;
        };
        self.spawn(async move {
            let svc = signin_flows::plex_service(identity, Arc::clone(&core.net));
            signin_flows::plex_pick(&svc, &plex, index, &pin).await
        })
    }

    fn plex_finish(&self, index: usize) -> Pending<Result<String, String>> {
        let (core, identity, sleep) = (Arc::clone(&self.core), self.identity(), self.plex_sleep());
        let Some(plex) = self.state.lock().ok().map(|s| Arc::clone(&s.plex)) else {
            return Pending::channel().1;
        };
        self.spawn(async move {
            let (s, name) =
                signin_flows::plex_finish(Arc::clone(&core.net), &identity, &sleep, &plex, index)
                    .await?;
            core.store_account(Account {
                session: s.session,
                plex: s.plex,
            });
            core.kept(name)
        })
    }
}

/// The folder of the stored pictures.
pub(crate) fn image_folder() -> std::path::PathBuf {
    cache_dir().join("images")
}

/// The disk cache of the pictures: `cache/images` with the Swift limit of the device (512 MB, 256 MB on tv). Old files
/// beyond the limit are cleaned up in the background, oldest use first, like the Swift `ImageStore` at launch.
pub fn image_disk_cache(device: swiftly_images::Device) -> Arc<dyn swiftly_images::DiskCache> {
    let plate = Arc::new(swiftly_images::FolderPlate::new(
        image_folder(),
        device.disk_limit(),
    ));
    let cleaner = Arc::clone(&plate);
    std::thread::spawn(move || {
        swiftly_images::DiskCache::clean_up(&*cleaner);
    });
    crate::later_plate::later(plate)
}

/// What the screens read when they are built for the real app. The screens are built on the UI thread; the demo
/// constructors check `current()` where they would build the scripted view model.
pub struct Wiring {
    /// The app core.
    pub core: Arc<Core>,
    /// The signed-in account.
    pub account: AccountRef,
    /// The shared image hub (created by the shell with the 4096 page).
    pub hub: Rc<crate::hub::ImageHub>,
    /// Item type of the title about to be pushed (`Movie`, `Series`, `Episode`...).
    pub next_kind: std::cell::RefCell<String>,
    /// Id and name of the title about to be pushed (series pages read it).
    pub last_title: std::cell::RefCell<(String, String)>,
    /// The tile the page about to be pushed was opened from: the page's seed (resume point, watched state, marks) is made
    /// of it by the core (`swiftly_vm::page_seed`), so the first frame already words the Play button right.
    pub seed_tile: std::cell::RefCell<Option<swiftly_vm::Tile>>,
    /// Where the series page about to be pushed starts (the season of the episode or season tile that was tapped).
    pub next_spec: std::cell::RefCell<swiftly_vm::SeriesSpec>,
    /// Full titles fetched ahead while the pointer rested on their tile (the Mac's `SeriesCache.prefetch`): a page that
    /// opens on one starts from the whole title, not from the tile's name.
    pub ahead: Arc<std::sync::Mutex<std::collections::HashMap<String, swiftly_model::Item>>>,
    /// What the server says about the account's right to download (the Mac's `AppModel.downloadPermission`), asked
    /// once by [`Wiring::ask_download_right`]; unknown until the answer arrives.
    pub download_right: Arc<std::sync::Mutex<swiftly_rules::download_right::DownloadPermission>>,
    /// Whether the server rebuilds files for this account (`AppModel.downloadQualitySelectable`): without it the download
    /// sheets offer the original only. True until the server says otherwise.
    smaller_versions: Arc<std::sync::atomic::AtomicBool>,
    /// Whether the server may convert video for the account (`AppModel.convertAllowed`), from the same answer.
    pub convert_right: Arc<std::sync::Mutex<Option<bool>>>,
    pub(crate) asked_right: std::cell::Cell<bool>,
    together: std::cell::OnceCell<Option<Arc<crate::together::Hub>>>,
    /// Ends the sending of kept stops with the account's wiring (see [`send_kept_stops`]).
    _kept_stops: Arc<()>,
}

/// Sends the stops the server has not heard of (watched without network): at once, and again every 20 seconds while some
/// are left, so they go out when the server is back. Asks nothing when none are left.
fn send_kept_stops(core: &Core, account: &AccountRef) -> Arc<()> {
    let alive = Arc::new(());
    if core.is_scripted() {
        return alive;
    }
    if let Ok(server) = core.server_for(account) {
        let (watch, settings, key) = (
            Arc::downgrade(&alive),
            Arc::clone(&core.settings),
            account.key(),
        );
        core.spawn(async move {
            while watch.strong_count() > 0 {
                crate::live_play::submit_pending(&server, &settings, &key).await;
                tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            }
        });
    }
    alive
}

thread_local! {
    static CURRENT: std::cell::RefCell<Option<Rc<Wiring>>> = const { std::cell::RefCell::new(None) };
}

/// The wiring of the real app on this thread, `None` in the demo.
pub fn current() -> Option<Rc<Wiring>> {
    CURRENT.with(|c| c.borrow().clone())
}

/// The saved bool setting `key` of the real app; `default` in the demo (no wiring).
fn flag(key: &swiftly_settings::Key<bool>) -> bool {
    current().is_none_or(|w| {
        swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(std::sync::Arc::<
            swiftly_settings::JsonFileStore,
        >::clone(
            &w.core.settings
        )))
        .get(key)
    })
}

/// Settings > Aussehen > "Fortschritt auf Kacheln" (`fortschritt`): whether posters and stills draw their progress bar.
pub fn progress_on_tiles() -> bool {
    flag(&swiftly_settings::keys::FORTSCHRITT)
}

/// Settings > Aussehen > "Alphabetische Suche in Listen" (`alphabetAn`): whether the library lists show the letter strip.
pub fn alphabet_shown() -> bool {
    flag(&swiftly_settings::keys::ALPHABET_AN)
}

/// Settings > Aussehen > "Titel als Logo" (`titelAlsLogo`): whether the title page draws the server's logo picture
/// instead of the title text (`TitleMark.swift`); without a logo on the server the text stays.
pub fn title_logo_shown() -> bool {
    flag(&swiftly_settings::keys::TITEL_ALS_LOGO)
}

/// Makes `w` the wiring of this thread (`None`: back to the demo).
pub fn install(w: Option<Rc<Wiring>>) {
    CURRENT.with(|c| *c.borrow_mut() = w);
}

/// Whether the account's server has the Jellyfin-only parts: SyncPlay, the remote control socket, the other devices'
/// sessions. The Mac runs them for servers that can (`can(.remoteControl)`, `.syncPlay`); a Plex server cannot, and
/// the pollers would only fill its log with routes it does not have.
fn runs_hub(kind: ServerKind) -> bool {
    kind != ServerKind::Plex
}

impl Wiring {
    /// The wiring of a signed-in account over `core`.
    pub fn new(core: Arc<Core>, account: AccountRef, hub: Rc<crate::hub::ImageHub>) -> Self {
        let kept_stops = send_kept_stops(&core, &account);
        core.convert_rights.forget(&account.key());
        Self {
            _kept_stops: kept_stops,
            core,
            account,
            hub,
            next_kind: Default::default(),
            last_title: Default::default(),
            seed_tile: Default::default(),
            next_spec: Default::default(),
            ahead: Default::default(),
            download_right: Arc::new(std::sync::Mutex::new(
                swiftly_rules::download_right::DownloadPermission::Unknown,
            )),
            smaller_versions: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            convert_right: Arc::default(),
            asked_right: std::cell::Cell::new(false),
            together: std::cell::OnceCell::new(),
        }
    }

    /// Watching together, the remote control and the other devices of this account. Built and started on the first
    /// ask; `None` for the scripted transport of the tests.
    pub fn together(&self) -> Option<Arc<crate::together::Hub>> {
        self.together
            .get_or_init(|| {
                if self.core.is_scripted() || !runs_hub(self.account.server_kind) {
                    return None;
                }
                let name = self.core.account_name();
                let hub =
                    crate::together::Hub::new(&self.core, &self.account, name.as_deref()).ok()?;
                hub.start();
                Some(Arc::new(hub))
            })
            .clone()
    }

    /// A bool of the settings file, `default` when unset.
    fn flag(&self, key: &str, default: bool) -> bool {
        use swiftly_settings::KeyValueStore;
        self.core.settings.get_bool(key).unwrap_or(default)
    }

    /// The "Gesehen von" setting (`AppModel.watchersShown`, key `gesehenVonAn`, on by default).
    pub fn watchers_shown(&self) -> bool {
        self.flag("gesehenVonAn", true)
    }

    /// The watchlist setting (`AppModel.watchlistShown`, key `merklisteAn`, on by default).
    pub fn watchlist_shown(&self) -> bool {
        self.flag("merklisteAn", true)
    }

    /// Whether a download button appears at all (`AppModel.downloadButtonShow`): the switch (`downloadsAn`, off by
    /// default) and the account's right, decided by `DownloadPermission.offer`.
    pub fn download_button(&self) -> bool {
        let right = *self
            .download_right
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        swiftly_rules::download_right::DownloadPermission::offer(
            right,
            self.flag("downloadsAn", false),
        )
    }

    /// Whether a download may be a smaller version (`AppModel.downloadQualitySelectable`).
    pub fn smaller_versions(&self) -> bool {
        self.smaller_versions
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether Play on title `id` takes the file on this device.
    pub fn plays_file(&self, id: &str) -> bool {
        crate::live_downloads::playable(
            &crate::live_downloads::downloads_dir(),
            &self.account.key(),
            id,
        )
        .is_some()
    }

    /// Whether a copy of title `id` is on this device or queued (such a title offers no "Laden").
    pub fn on_device(&self, id: &str) -> bool {
        crate::live_downloads::on_device(
            &crate::live_downloads::downloads_dir(),
            &self.account.key(),
            id,
        )
    }

    /// Asks the server once for the account's rights to download and to have video converted (`GET Users/{id}`); a failed
    /// answer stays unknown.
    pub fn ask_download_right(&self) {
        if self.asked_right.replace(true) {
            return;
        }
        let Ok(server) = self.core.server_for(&self.account) else {
            return;
        };
        let cell = Arc::clone(&self.download_right);
        let smaller = Arc::clone(&self.smaller_versions);
        let convert = Arc::clone(&self.convert_right);
        let (rights, key) = (Arc::clone(&self.core.convert_rights), self.account.key());
        self.core.spawn(async move {
            if let Some(gift) = server.account_defaults().await {
                smaller.store(
                    gift.download_quality_selectable(),
                    std::sync::atomic::Ordering::Relaxed,
                );
                *cell
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    gift.download_permission();
                rights.learn(&key, gift.convert_allowed);
                *convert
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = gift.convert_allowed;
            }
        });
    }

    /// A stand-in `Item` for a tapped tile; the view model loads the full title itself.
    pub fn stand_in(&self, id: &str, name: &str) -> swiftly_model::Item {
        let fetched = self.ahead.lock().ok().and_then(|a| a.get(id).cloned());
        // The tile that was tapped wins over the title fetched ahead (older than the tile): the core's one rule.
        if let Some(tile) = self.seed_tile.borrow().as_ref().filter(|t| t.id == id) {
            return swiftly_vm::page_seed(tile, fetched);
        }
        if let Some(item) = fetched {
            return item;
        }
        let kind = self.next_kind.borrow().clone();
        let kind = if kind.is_empty() {
            "Movie".to_owned()
        } else {
            kind
        };
        bare_item(id, name, &kind)
    }
}

/// An `Item` that knows only its id, name and kind. The field names are the server's, never words of the app's language.
fn bare_item(id: &str, name: &str, kind: &str) -> swiftly_model::Item {
    // l10n:keep the server's field names
    let json = serde_json::json!({ "Id": id, "Name": name, "Type": kind });
    serde_json::from_value(json).unwrap_or_else(|e| panic!("stand-in: {e}"))
}

/// Signs in once and stores the account (test runs: the app then starts on Home). Returns the server address.
///
/// # Errors
/// Text of the failed step.
pub fn autologin(address: &str, user: &str, password: &str) -> Result<String, String> {
    let core = Arc::new(Core::open()?);
    if core.account().is_some() {
        return Ok("account already stored".into());
    }
    let backend = core.sign_in_backend();
    let wait = std::time::Duration::from_secs(30);
    let found = backend
        .connect(address)
        .0
        .recv_timeout(wait)
        .map_err(|_| "address check timed out".to_owned())??;
    backend
        .password(user, password)
        .0
        .recv_timeout(wait)
        .map_err(|_| "sign-in timed out".to_owned())??;
    Ok(found)
}

/// The headless smoke run: sign in, load Home, open the first title, load one picture. One line per step. Uses the
/// config directory of `SWIFTLY_CONFIG_DIR` (a temporary one in the tests) and stores the account like the app.
///
/// # Errors
/// The step that failed, as text.
pub fn smoke(address: &str, user: &str, password: &str) -> Result<String, String> {
    use std::time::{Duration, Instant};
    use swiftly_vm::{DetailIntent, HomeIntent, Status};
    let core = Arc::new(Core::open()?);
    let backend = core.sign_in_backend();
    let wait = |what: &str| Duration::from_secs(if what == "pic" { 20 } else { 30 });
    let mut out = Vec::new();
    let t = Instant::now();
    let found = backend
        .connect(address)
        .0
        .recv_timeout(wait("net"))
        .map_err(|_| "address check timed out".to_owned())??;
    out.push(format!(
        "address ok: {found} ({} ms)",
        t.elapsed().as_millis()
    ));
    let name = backend
        .password(user, password)
        .0
        .recv_timeout(wait("net"))
        .map_err(|_| "sign-in timed out".to_owned())??;
    out.push(format!(
        "signed in as {name}, account stored: {}",
        core.account().is_some()
    ));
    let account = core.account().ok_or("account not stored")?;
    let cx = swiftly_ui::Cx::deterministic();
    let device = swiftly_images::Device::Mac;
    let loader = swiftly_images::ImageLoader::new(
        Arc::clone(&core.net),
        Some(image_disk_cache(device)),
        device,
    );
    let hub = crate::hub::ImageHub::new(Box::new(loader), &cx, 1.0, device);
    let w = Rc::new(Wiring::new(Arc::clone(&core), account, Rc::clone(&hub)));
    install(Some(Rc::clone(&w)));
    let vm = crate::home_data::home_vm(crate::home_data::Scenario::Ready);
    vm.send(HomeIntent::Load);
    let t = Instant::now();
    loop {
        let s = vm.status();
        if matches!(s.status, Status::Ready | Status::Offline) && !s.preview && !s.refreshing {
            break;
        }
        if t.elapsed() > wait("net") {
            return Err("home did not settle".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let rails = vm.rails();
    let tiles: usize = rails.rails.iter().map(|r| r.tiles.len()).sum();
    out.push(format!(
        "home {:?}: {} rails, {tiles} tiles ({} ms)",
        vm.status().status,
        rails.rails.len(),
        t.elapsed().as_millis()
    ));
    let tile = rails
        .rails
        .iter()
        .flat_map(|r| r.tiles.iter())
        .find(|t| t.facts.kind.as_deref() != Some("Series"))
        .or_else(|| rails.rails.iter().flat_map(|r| r.tiles.iter()).next())
        .cloned()
        .ok_or("home has no titles")?;
    *w.next_kind.borrow_mut() = tile.facts.kind.clone().unwrap_or_default();
    let detail =
        crate::title_data::detail_vm_for(crate::home_data::Scenario::Ready, &tile.id, &tile.title);
    detail.send(DetailIntent::Load);
    let t = Instant::now();
    while !detail.bottom().ready {
        if t.elapsed() > wait("net") {
            return Err("detail did not settle".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    out.push(format!(
        "detail \"{}\": {} ({} ms)",
        detail.hero().title,
        detail.hero().secondary_line,
        t.elapsed().as_millis()
    ));
    let image = tile
        .image
        .clone()
        .or_else(|| detail.hero().image.clone())
        .ok_or("no picture address")?;
    let t = Instant::now();
    let owner = std::rc::Rc::new(std::cell::RefCell::new(None));
    loop {
        hub.begin_build();
        let slot = hub.slot(
            Some(&image),
            116.0,
            174.0,
            swiftly_images::Priority::Visible,
        );
        hub.after_build(&std::rc::Rc::downgrade(&owner));
        hub.frame(t.elapsed().as_secs_f64() * 1000.0);
        match slot {
            crate::hub::RemoteSlot::Ready { .. } => {
                out.push(format!(
                    "picture decoded and placed ({} ms)",
                    t.elapsed().as_millis()
                ));
                break;
            }
            crate::hub::RemoteSlot::Failed => return Err("picture failed to load".into()),
            crate::hub::RemoteSlot::Loading => {}
        }
        if t.elapsed() > wait("pic") {
            return Err("picture timed out".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(out.join("\n"))
}

#[cfg(test)]
mod say_tests {
    use super::*;

    #[test]
    fn a_tapped_tile_has_its_stand_in_in_every_language() {
        for lang in ["de", "en", "ru"] {
            swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(lang)));
            let item = bare_item("m1", "Nordlicht", "Movie");
            assert_eq!((item.id.as_str(), item.name.as_str()), ("m1", "Nordlicht"));
        }
    }

    #[test]
    fn failed_steps_read_like_the_cores_readable_error() {
        let http = |status| ErrorKind::Http { status, body: None };
        assert_eq!(say(&http(401)), "Benutzername oder Passwort stimmt nicht.");
        assert_eq!(say(&http(403)), "Dieses Konto darf das nicht.");
        assert_eq!(say(&http(500)), "Der Server hat einen Fehler gemeldet.");
        assert!(
            say(&ErrorKind::TwoFactor)
                .starts_with("Dein Server verlangt eine Zwei-Faktor-Bestätigung.")
        );
        assert_eq!(
            say(&ErrorKind::InvalidServerUrl),
            "Die Adresse konnte nicht gelesen werden."
        );
        // A timeout is not "kein Jellyfin": it names the connection.
        assert!(!say(&ErrorKind::Network { code: -1001 }).contains("kein Jellyfin"));
    }
}

#[cfg(test)]
mod tests {
    /// An empty variable or the kernel file's line break is no name.
    #[test]
    fn a_device_name_is_trimmed_and_never_empty() {
        assert_eq!(super::named(Some("  pc\n".into())).as_deref(), Some("pc"));
        assert_eq!(super::named(Some(" \n".into())), None);
        assert_eq!(super::named(None), None);
        assert!(!super::device_name().is_empty());
    }

    /// The log says why the user's own certificate does not count, without the path and without anything of the file.
    #[test]
    fn a_certificate_that_is_left_out_is_named_without_its_place() {
        let why = |file, left_out: &[&str]| {
            let lines: Vec<String> = left_out.iter().map(|l| (*l).to_owned()).collect();
            super::authority_trouble(file, &lines)
        };
        let path = std::env::temp_dir().join("made-up-person/made-up.pem");
        let missing = why(Some(std::fs::read(&path)), &[]).unwrap_or_default();
        assert!(missing.starts_with("the file cannot be opened: "));
        assert!(!missing.contains("made-up"), "{missing}");
        let read = || Some(Ok(b"made-up".to_vec()));
        let broken = why(read(), &["certificate 2 cannot be read"]);
        assert_eq!(broken.as_deref(), Some("certificate 2 cannot be read"));
        assert_eq!(why(read(), &[]), None);
        assert_eq!(why(None, &[]), None, "no file is named");
    }

    #[test]
    fn a_plex_account_runs_no_jellyfin_pollers() {
        assert!(!super::runs_hub(super::ServerKind::Plex));
        assert!(super::runs_hub(super::ServerKind::Jellyfin));
        assert!(super::runs_hub(super::ServerKind::Emby));
    }

    use super::*;

    /// The view model pool is no tokio thread; the search debounce is polled there (it panicked: no reactor).
    #[test]
    fn the_sleeper_works_when_polled_outside_the_runtime() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap_or_else(|e| panic!("runtime: {e}"));
        let sleeper = TokioSleeper(rt.handle().clone());
        let started = std::time::Instant::now();
        futures_executor::block_on(sleeper.sleep(0.05));
        assert!(started.elapsed() >= std::time::Duration::from_millis(45));
    }

    /// A timer that outlives the core's runtime stands still; it used to run without a pause and took a whole processor.
    #[test]
    fn a_wait_does_not_end_at_once_when_the_runtime_is_gone() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap_or_else(|e| panic!("runtime: {e}"));
        let sleeper = TokioSleeper(rt.handle().clone());
        rt.shutdown_background();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            futures_executor::block_on(sleeper.sleep(60.0));
            let _ = tx.send(());
        });
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(500))
                .is_err()
        );
    }

    /// A panicking task must not kill the pool: the next task still runs.
    #[test]
    fn a_panicking_task_does_not_take_the_pool_down() {
        let pool = Pool(
            ThreadPool::builder()
                .pool_size(1)
                .create()
                .unwrap_or_else(|e| panic!("{e}")),
        );
        pool.spawn(Box::pin(async { panic!("boom") }));
        let (tx, rx) = std::sync::mpsc::channel();
        pool.spawn(Box::pin(async move {
            let _ = tx.send(());
        }));
        assert!(rx.recv_timeout(std::time::Duration::from_secs(5)).is_ok());
    }
}
