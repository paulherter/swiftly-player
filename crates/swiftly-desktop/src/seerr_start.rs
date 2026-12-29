//! The start with a Seerr session an earlier search left on http, next to a media server on https: the silent move to the
//! Seerr on https (the rule is `swiftly_seerr::move_to_https`, the same on every platform), and the Seerr requests that wait
//! until it is decided, however long that takes: before it, none goes out over http. Only Seerr waits, nothing else of the
//! Start page. The same for a session the settings sync brings later ([`Taking`]).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use swiftly_accounts::{SecretRead, SecretStore, load_bundles};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_seerr::{
    MoveEnd, MovedSessions, NoCookies, PasswordVault, RefusedMoves, STRAY_PASSWORDS_CLEARED,
    SeerrAccess, SeerrMode, SeerrServerConfig, SignInKind,
};
use swiftly_settings::{KeyValueStore, StoreError, Value};

use crate::live::Core;
use crate::seerr_link::{LiveSeerr, Shared};

/// What the Seerr requests ask before they go out.
pub struct SeerrStart {
    deciding: tokio::sync::watch::Sender<bool>,
    /// The settings sync is storing a session or where Seerr is, and nobody has looked at it yet.
    taking: tokio::sync::watch::Sender<bool>,
    /// One look at the stored session at a time: an older one must not open what a newer one closed.
    looking: Mutex<()>,
    round: AtomicU64,
    used: AtomicBool,
    /// The sessions the screens were built with and what took their place.
    moved: Arc<MovedSessions>,
}

impl Default for SeerrStart {
    fn default() -> Self {
        Self {
            deciding: tokio::sync::watch::Sender::new(false),
            taking: tokio::sync::watch::Sender::new(false),
            looking: Mutex::new(()),
            round: AtomicU64::new(0),
            used: AtomicBool::new(false),
            moved: Arc::default(),
        }
    }
}

impl SeerrStart {
    /// Requests wait from now on, until [`end`](Self::end) of this round.
    fn begin(&self) -> u64 {
        let round = self.round.fetch_add(1, Ordering::SeqCst) + 1;
        self.used.store(true, Ordering::SeqCst);
        self.deciding.send_replace(true);
        round
    }

    /// What became of an old session, for the screens that were built with it.
    pub(crate) fn keep(&self, old: &SeerrAccess, end: &MoveEnd) {
        self.moved.keep(old, end);
    }

    /// The sessions, for a page that moves one itself.
    pub(crate) fn sessions(&self) -> Arc<MovedSessions> {
        Arc::clone(&self.moved)
    }

    /// Whether no later look took this one's place.
    fn runs(&self, round: u64) -> bool {
        self.round.load(Ordering::SeqCst) == round
    }

    /// The round is decided; a newer one stays closed.
    fn end(&self, round: u64) {
        if self.runs(round) {
            self.deciding.send_replace(false);
        }
    }

    /// This start has nothing to decide.
    fn skip(&self) {
        self.round.fetch_add(1, Ordering::SeqCst);
        self.used.store(false, Ordering::SeqCst);
        self.deciding.send_replace(false);
    }

    /// Returns at once unless a move is being decided or the settings sync is storing a session.
    pub async fn wait(&self) {
        let (mut taking, mut deciding) = (self.taking.subscribe(), self.deciding.subscribe());
        while self.undecided() {
            let _ = taking.wait_for(|on| !*on).await;
            let _ = deciding.wait_for(|on| !*on).await;
        }
    }

    /// Whether it is decided whom the requests go to (tests).
    pub fn is_decided(&self) -> bool {
        !self.undecided()
    }

    /// Whether requests wait now. `taking` is read first: it ends only after `deciding` has begun.
    pub(crate) fn undecided(&self) -> bool {
        let taking = *self.taking.borrow();
        taking || *self.deciding.borrow()
    }

    /// This start decides about a move: the Start page does not hold its other rows back for Seerr.
    pub fn used(&self) -> bool {
        self.used.load(Ordering::SeqCst)
    }
}

/// The transport of the Seerr screens: the app's own, behind the start's decision.
pub struct Seated {
    net: Arc<crate::net::AppTransport>,
    start: Arc<SeerrStart>,
}

impl Seated {
    /// The transport of `core`'s Seerr screens.
    pub fn of(core: &Core) -> Self {
        Self {
            net: Arc::clone(&core.net),
            start: Arc::clone(&core.seerr_start),
        }
    }
}

impl HttpTransport for Seated {
    async fn send(&self, mut request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        self.start.wait().await;
        let limit = || tokio::time::sleep(swiftly_seerr::MOVE_WAIT);
        let verdict = self.start.moved.settle(&mut request, limit).await?;
        verdict.of(self.net.send(request).await)
    }
}

/// The refused address in the device's settings.
struct RefusedInSettings {
    core: Arc<Core>,
    slot: String,
}

impl RefusedMoves for RefusedInSettings {
    fn refused_at(&self) -> Option<String> {
        match self.core.settings.get(&self.slot) {
            Some(Value::Str(at)) => Some(at),
            _ => None,
        }
    }
    fn remember(&self, address: &str) {
        let _ = self
            .core
            .settings
            .set(&self.slot, Value::Str(address.to_owned()));
    }
}

/// The session to move and what the move needs of the active account.
pub(crate) struct Move {
    core: Arc<Core>,
    old: SeerrAccess,
    media: String,
    user: String,
    /// The key of the account in the bundles.
    account: String,
    plex_token: Option<String>,
    config_key: String,
    /// The media server is a Swiftly Engine: the session gives way to it.
    engine: bool,
    /// The person uses a Seerr account of its own there: only the session itself moves.
    own_account: bool,
}

impl Move {
    /// `None` when the active account has nothing to move.
    pub(crate) fn needed(core: &Arc<Core>) -> Option<Move> {
        let (account, old) = core.seerr_now();
        let (account, old) = (account?, old?);
        let suffix = &account.suffix;
        let config_key = format!("seerrServer{suffix}");
        let config = match core.settings.get(&config_key) {
            Some(Value::Data(d)) => SeerrServerConfig::from_json(&d),
            _ => None,
        };
        let mode = match core.settings.get(&format!("seerrModus{suffix}")) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        };
        let mode = SeerrMode::from_setting(mode.as_deref());
        let (media, config) = (&account.server, config.as_ref());
        let engine = core.lives_at_engine(&account);
        // Requests are off there: nothing to go to, and nothing is given up for it.
        if engine && core.seerr_engine.said() == Some(false) {
            return None;
        }
        let needed = if engine {
            swiftly_seerr::needs_engine_move(mode, media, config, &old.address)
        } else {
            swiftly_seerr::needs_https_move(mode, Some(media), config, &old.address)
        };
        needed.then(|| Move {
            core: Arc::clone(core),
            // The Engine answers with the account itself.
            own_account: !engine && core.seerr_own_account(&account, &old.address),
            old,
            plex_token: core.plex_account_token(),
            account: account.key,
            media: account.server,
            user: account.name,
            config_key,
            engine,
        })
    }

    /// The session on https, stored. `None`: nothing changed, or the session was given up (the password stays, and the
    /// Seerr page asks).
    pub(crate) async fn run(self) -> Option<SeerrAccess> {
        let core = &self.core;
        let refused = RefusedInSettings {
            slot: Core::seerr_move_slot(&self.media, &self.user),
            core: Arc::clone(core),
        };
        let config = LiveSeerr::config_of(core);
        // The Engine is the account's own server and is asked the way the app always asks it.
        let net = Shared(if self.engine {
            Arc::clone(&core.net)
        } else {
            core.strict_net()?
        });
        let deciding = core.seerr_start.moved.begin(&self.old);
        // The rule asks only a Seerr on https or the Engine itself, so neither goes anywhere else.
        let credentials = || {
            if self.own_account {
                return None;
            }
            if let Some(token) = self.plex_token.clone() {
                return Some(SignInKind::Plex { token });
            }
            let password = core.seerr_password(&self.media, &self.user)?;
            Some(SignInKind::Jellyfin {
                user: self.user.clone(),
                password,
            })
        };
        let end = if self.engine && core.seerr_engine.said() == Some(true) {
            // The Engine takes the account's own token: nobody signs in there, and the found session goes.
            MoveEnd::SignInAgain
        } else if self.engine {
            swiftly_seerr::move_to_engine(&net, &NoCookies, &self.media, &refused, credentials)
                .await
        } else {
            swiftly_seerr::move_to_https(
                &net,
                &NoCookies,
                &self.media,
                config.as_ref(),
                &self.old,
                &refused,
                credentials,
            )
            .await
        };
        if self.engine {
            core.seerr_start.moved.note_engine_move(&self.media, &end);
        }
        deciding.end(&end);
        // Another account, a sign-in by hand or a disconnect came in between.
        let (account, stored) = core.seerr_now();
        if account.is_none_or(|e| e.key != self.account) || stored.as_ref() != Some(&self.old) {
            return None;
        }
        let moved = match end {
            MoveEnd::Moved(moved) => moved,
            // An Engine that has not said whether it has requests takes nothing away.
            MoveEnd::SignInAgain if self.engine && core.seerr_engine.said() != Some(true) => {
                return None;
            }
            MoveEnd::SignInAgain => {
                core.seerr_drop();
                return None;
            }
            MoveEnd::Waits(_) | MoveEnd::Stays => return None,
        };
        let config = moved.config.to_json().into_bytes();
        crate::store::set_logged(&*core.settings, &self.config_key, Value::Data(config));
        core.seerr_moved(&moved.access);
        Some(moved.access)
    }
}

/// Opens the gate of its round when it goes, also when the move ended in a panic.
struct Opens(Arc<SeerrStart>, u64);

impl Drop for Opens {
    fn drop(&mut self) {
        self.0.end(self.1);
    }
}

/// The secret store and the settings of this device, for clearing old passwords.
struct Stored<'a>(&'a dyn SecretStore, &'a dyn KeyValueStore);

impl PasswordVault for Stored<'_> {
    fn cleared(&self) -> bool {
        self.1.get(STRAY_PASSWORDS_CLEARED) == Some(Value::Bool(true))
    }
    fn set_cleared(&self) {
        crate::store::set_logged(self.1, STRAY_PASSWORDS_CLEARED, Value::Bool(true));
    }
    fn names(&self) -> Option<Vec<String>> {
        self.0.names()
    }
    fn remove(&self, name: &str) -> bool {
        self.0.remove(name);
        self.0.flush() && self.0.read(name) == SecretRead::Missing
    }
}

/// Once per device: the Seerr passwords stored under names of nobody signed in here go. The rule is
/// `swiftly_seerr::clear_stray_passwords`; `true` when the device is done.
pub(crate) fn clear_stray_passwords(
    secrets: &Arc<dyn SecretStore>,
    settings: &dyn KeyValueStore,
) -> bool {
    swiftly_seerr::clear_stray_passwords(&Stored(&**secrets, settings), || {
        swiftly_vm::seerr_password_owners(&load_bundles(&**secrets))
    })
}

/// The settings as one run of the settings sync writes them. The session arrives there before the address and the mode that
/// say whether it has to move, so from the first of them on every Seerr request waits, until [`decide`](Self::decide).
pub(crate) struct Taking {
    store: Arc<dyn KeyValueStore>,
    start: Arc<SeerrStart>,
    keys: [String; 3],
}

impl Taking {
    /// For the account whose per-server keys carry `suffix`.
    pub(crate) fn new(core: &Core, store: &Arc<dyn KeyValueStore>, suffix: &str) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::clone(store),
            start: Arc::clone(&core.seerr_start),
            keys: ["seerr", "seerrServer", "seerrModus"].map(|name| format!("{name}{suffix}")),
        })
    }

    /// The run is over: what it stored is looked at as at the start, then the requests go on.
    pub(crate) fn decide(&self, core: &Arc<Core>) {
        if !*self.start.taking.borrow() {
            return;
        }
        look(core, false);
        self.start.taking.send_replace(false);
    }
}

impl KeyValueStore for Taking {
    fn get(&self, key: &str) -> Option<Value> {
        self.store.get(key)
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        if self.keys.iter().any(|k| k == key) && self.store.get(key).as_ref() != Some(&value) {
            self.start.taking.send_replace(true);
        }
        self.store.set(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.store.remove(key)
    }
    fn keys(&self) -> Vec<String> {
        self.store.keys()
    }
    fn is_unreadable(&self, key: &str) -> bool {
        self.store.is_unreadable(key)
    }
}

/// The app starts or another account becomes active; call it before anything of Seerr is built.
pub fn start(core: &Arc<Core>) {
    core.seerr_suffix_renew();
    clear_left_over(core);
    look(core, true);
}

/// What an earlier version left of people who signed out goes. At every start, also with nobody signed in.
pub(crate) fn clear_left_over(core: &Arc<Core>) {
    let (secrets, settings) = (Arc::clone(&core.secrets), Arc::clone(&core.settings));
    let cache = core.host().cache;
    core.spawn(async move {
        clear_stray_passwords(&secrets, &*settings);
        if let Some(cache) = cache {
            crate::sign_out::keep_seerr_answers(&*secrets, &settings, &cache);
        }
    });
}

/// Decides about the stored session of the account in front. `fresh`: for a start; without a move nothing waits any more
/// then. After a sync a move that is still under way goes on.
pub(crate) fn look(core: &Arc<Core>, fresh: bool) {
    let _one = core
        .seerr_start
        .looking
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if core.account_at_engine() && (fresh || core.seerr_engine.said().is_none()) {
        // A Swiftly Engine first says whether it has requests at all; until then none goes out, not to a Seerr either.
        let round = core.seerr_start.begin();
        let opens = Opens(Arc::clone(&core.seerr_start), round);
        let core = Arc::clone(core);
        Arc::clone(&core).spawn(async move {
            let _ = tokio::time::timeout(swiftly_seerr::MOVE_WAIT, core.requests_ask()).await;
            if !core.seerr_start.runs(round) {
                return;
            }
            match Move::needed(&core) {
                Some(job) => drop(job.run().await),
                None => core.seerr_start.used.store(false, Ordering::SeqCst),
            }
            drop(opens);
            LiveSeerr::prove(&core).await;
        });
        return;
    }
    let Some(job) = Move::needed(core) else {
        if fresh {
            core.seerr_start.skip();
        }
        return;
    };
    let round = core.seerr_start.begin();
    let opens = Opens(Arc::clone(&core.seerr_start), round);
    core.spawn(async move {
        let _opens = opens;
        let _ = job.run().await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::FileSecrets;
    use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
    use swiftly_jellyfin::{ServerKind, Session};
    use swiftly_seerr::password_slot;

    /// Linux keeps the secrets in its private file: a damaged or unreadable one, or one without an account, loses nothing;
    /// a whole one loses the stranger's password only, and that survives a restart.
    #[test]
    fn stray_seerr_passwords_go_from_the_private_file() {
        const HOME: &str = "https://media.example";
        let dir = std::env::temp_dir().join(format!("swiftly-stray-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secrets.json");
        let open = || -> Arc<dyn SecretStore> { Arc::new(FileSecrets::open(path.clone())) };
        let settings = swiftly_settings::MemoryStore::default();
        let (own, stray) = (password_slot(HOME, "anna"), password_slot(HOME, "somebody"));
        let secrets = open();
        secrets.set(&own, "1");
        secrets.set(&stray, "2");
        assert!(!clear_stray_passwords(&secrets, &settings), "no account");

        let mut all = ServerBundles::default();
        add_account(
            &mut all,
            Account::new(Session {
                access_token: "t".into(),
                user_id: "1".into(),
                user_name: "Anna".into(),
                server_url: format!("{HOME}/"),
                kind: ServerKind::Jellyfin,
            }),
        );
        save_bundles(&*secrets, &all);
        // A directory in the file's place cannot be read.
        let away = dir.join("away.json");
        std::fs::rename(&path, &away).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(!clear_stray_passwords(&open(), &settings), "unreadable");
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(&away, &path).unwrap();
        assert_eq!(open().get(&stray).as_deref(), Some("2"));

        assert!(clear_stray_passwords(&open(), &settings));
        assert_eq!(open().read(&stray), SecretRead::Missing);
        assert_eq!(open().get(&own).as_deref(), Some("1"));
        assert!(!load_bundles(&*open()).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
