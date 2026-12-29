//! What the desktop does when a setting changes, the way the Mac does it (`SettingsRowsFeed.written()`,
//! `AppModel.downloadsAn`, `SettingsSyncRun.swift`):
//!
//! * [`apply_effect`] runs the effects the settings core hands out: switching Downloads off pauses everything,
//!   "Alles entfernen" deletes every stored download, and "Nur über WLAN" / "Nächste Folge laden" reach the
//!   download engine ([`push_download_settings`] sends the stored values once when the engine is built).
//! * [`start_sync`] keeps the synced settings equal to the other devices through the server's display
//!   preferences (the shared runner is `swiftly_vm::StoreSync`): a run when the account changes, every 20 s, and
//!   2 s after a change made here.
//!
//! There is no mobile data on a PC: like the Mac on Wi-Fi or Ethernet, a connection counts as Wi-Fi
//! (`net_watch.rs`), so "Nur über WLAN" never blocks a connected PC but is carried to the engine all the same.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport, Method};
use swiftly_settings::{KeyValueStore, Value};
use swiftly_vm::{
    AccountRef, DownloadsIntent, DownloadsVm, ProfileStore, SettingsEffect, StoreSync, SyncRan,
    stamp_change_for, synced_values,
};

use crate::downloads_screen::Dyn;

/// Whether the downloads are switched on (`downloadsAn`, off until enabled).
pub fn downloads_on(store: &dyn KeyValueStore) -> bool {
    store.get_bool("downloadsAn").unwrap_or(false)
}

/// The Discord presence as stored (`discordAnzeigen`, off until enabled).
pub fn discord_on(store: &dyn KeyValueStore) -> bool {
    store.get_bool("discordAnzeigen").unwrap_or(false)
}

/// The interface size in percent as stored (`oberflaecheGroesse`, 100 until chosen).
pub fn ui_percent(store: &dyn KeyValueStore) -> i64 {
    store.get_int("oberflaecheGroesse").unwrap_or(100)
}

/// "Wi-Fi only" as stored (`nurUeberWLAN`, on at first activation).
pub fn only_over_wlan(store: &dyn KeyValueStore) -> bool {
    store.get_bool("nurUeberWLAN").unwrap_or(true)
}

/// "Load next episode" as stored (`naechsteFolgeLaden`, off by default).
pub fn next_auto(store: &dyn KeyValueStore) -> bool {
    store.get_bool("naechsteFolgeLaden").unwrap_or(false)
}

/// Sends the stored download settings to a freshly built engine (the Mac's `AppModel.init` pushes the same two
/// values into the manager), and pauses everything when the feature is off.
pub fn push_download_settings(vm: &DownloadsVm<Dyn>, store: &dyn KeyValueStore) {
    let _ = vm.send(DownloadsIntent::OnlyOverWlan(only_over_wlan(store)));
    let _ = vm.send(DownloadsIntent::NextAuto(next_auto(store)));
    if !downloads_on(store) {
        let _ = vm.send(DownloadsIntent::PauseAll);
    }
}

/// Runs one effect of the settings core against the download engine.
pub fn apply_effect(vm: &DownloadsVm<Dyn>, store: &dyn KeyValueStore, effect: &SettingsEffect) {
    match effect {
        SettingsEffect::DownloadsSwitched { on: false } => {
            crate::desk::set_downloads_on(false);
            let _ = vm.send(DownloadsIntent::PauseAll);
        }
        SettingsEffect::DownloadsSwitched { on: true } => {
            crate::desk::set_downloads_on(true);
            // Back on: the stored rules go to the engine again (the watcher keeps running on the desktop).
            let _ = vm.send(DownloadsIntent::OnlyOverWlan(only_over_wlan(store)));
        }
        SettingsEffect::DeleteDownloads => {
            let _ = vm.send(DownloadsIntent::DeleteAll);
        }
        // Follow-up: the desktop shell still signs out, removes accounts and disconnects Seerr through its own
        // screens (`suite.rs` `Dest::SignOut`, `live_accounts.rs` `sign_out_account`, `seerr_link.rs`), which also
        // reload the live wiring. This function only sees the download engine and the store, so it cannot do that
        // reload; until the settings tree drives those screens, these effects are logged and left to them.
        SettingsEffect::SignOut
        | SettingsEffect::RemoveAccount
        | SettingsEffect::DisconnectSeerr => {
            eprintln!("settings effect {effect:?}: not handled here, the desktop screens own it");
        }
        // The settings screen runs the check itself (`SettingsScreen::run_effects`).
        SettingsEffect::CheckServer => {}
        SettingsEffect::Changed { key, .. } => match key.as_str() {
            "nurUeberWLAN" => {
                let _ = vm.send(DownloadsIntent::OnlyOverWlan(only_over_wlan(store)));
            }
            "naechsteFolgeLaden" => {
                let _ = vm.send(DownloadsIntent::NextAuto(next_auto(store)));
            }
            _ => {}
        },
    }
}

/// The synced values by name as they are stored now (what a run compares).
fn snapshot(store: &dyn KeyValueStore, suffix: &str) -> HashMap<String, String> {
    synced_values(store, suffix).into_iter().collect()
}

/// What the loop learns when it looks at the store: `true` when the synced values differ from the last look.
/// The first look is the baseline and counts as no change.
#[derive(Default)]
pub struct Watch {
    last: Option<HashMap<String, String>>,
}

impl Watch {
    /// Looks at the store; returns whether the user changed a synced value since the last look.
    pub fn changed(&mut self, store: &dyn KeyValueStore, suffix: &str) -> bool {
        let now = snapshot(store, suffix);
        let changed = self.last.as_ref().is_some_and(|l| *l != now);
        self.last = Some(now);
        changed
    }

    /// [`Self::changed`] next to a sign-out or a new sign-in: what the sign-out itself took away is no change of the person's.
    fn changed_but_for_a_sign_out(&mut self, store: &dyn KeyValueStore, suffix: &str) -> bool {
        let now = snapshot(store, suffix);
        if let Some(last) = &mut self.last {
            last.retain(|name, _| {
                now.contains_key(name)
                    || !["seerrServer", "seerrModus", "droppedneedleServer"].contains(&&**name)
            });
        }
        self.changed(store, suffix)
    }

    /// Takes the current values as the baseline (after a run wrote values into the store, or the account changed).
    pub fn rebase(&mut self, store: &dyn KeyValueStore, suffix: &str) {
        self.last = Some(snapshot(store, suffix));
    }
}

/// The seconds between two runs while the app runs (`SettingsSyncRun.pollEvery`).
pub const POLL: Duration = Duration::from_secs(20);
/// The wait after a local change (`request(after: .seconds(2))`).
pub const AFTER_CHANGE: Duration = Duration::from_secs(2);

fn now_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

static SYNC: OnceLock<()> = OnceLock::new();
static RUNNING: Mutex<bool> = Mutex::new(false);

/// Starts the one thread that keeps the synced settings equal across devices for the active account. Safe to call
/// again (it starts once). Only Jellyfin accounts have display preferences.
pub fn start_sync(core: Arc<crate::live::Core>) {
    SYNC.get_or_init(|| {
        std::thread::spawn(move || sync_loop(&core));
    });
}

/// An account the loop syncs: its access, and its own settings wherever they are at the moment.
struct Synced {
    account: AccountRef,
    suffix: String,
    key: String,
    mine: ProfileStore,
}

/// The last look at each profile, by account key.
#[derive(Default)]
struct Watches(HashMap<String, Watch>);

impl Watches {
    fn of(&mut self, who: &Synced) -> &mut Watch {
        self.0.entry(who.key.clone()).or_default()
    }

    /// Whether `who` changed a synced value since the last look at that profile.
    fn changed(&mut self, who: &Synced) -> bool {
        self.of(who).changed(&who.mine, &who.suffix)
    }
}

fn sync_loop(core: &Arc<crate::live::Core>) {
    let store: Arc<dyn KeyValueStore> =
        Arc::<swiftly_settings::JsonFileStore>::clone(&core.settings);
    // The last look at each profile: only a change of its own values counts, not the switch to other ones (F-405).
    let mut watch = Watches::default();
    let mut account_seen: Option<String> = None;
    let mut next_run = Instant::now();
    // The account the loop last ran for, and whether a change of it still waits for its push.
    let mut previous: Option<Synced> = None;
    let mut pending = false;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let Some((entry, account)) = core.active_for_sync() else {
            if core.account().is_none() {
                account_seen = None;
            }
            continue;
        };
        // Only Jellyfin accounts have display preferences on the server.
        if !entry.kind.is_jellyfin_wire() {
            continue;
        }
        let active = Synced {
            account,
            mine: ProfileStore::new(Arc::clone(&store), &entry.suffix, &entry.key),
            suffix: entry.suffix.clone(),
            key: entry.key.clone(),
        };
        if account_seen.as_deref() != Some(entry.key.as_str()) {
            // The pages do this as well; whoever comes first.
            core.seerr_suffix_renew();
            // Looked at before the run below, which may wait long for the server: what the new profile changes meanwhile counts.
            // Is it back after its sign-out, its Seerr settings are gone, and the run brings them.
            let changed = watch
                .of(&active)
                .changed_but_for_a_sign_out(&active.mine, &active.suffix);
            // A change made just before the switch (up to AFTER_CHANGE ago, or too fresh to be stamped) is pushed for
            // the account it belongs to before the new one takes over (u4-6).
            if let Some(leaving) = previous.take()
                && account_seen.is_some()
            {
                // Signed out: a change waits for its return. Its access is gone, and a run would bring its Seerr back.
                let stays = core.accounts_list().iter().any(|e| e.key == leaving.key);
                let fresh = if stays {
                    watch.changed(&leaving)
                } else {
                    watch
                        .of(&leaving)
                        .changed_but_for_a_sign_out(&leaving.mine, &leaving.suffix)
                };
                if fresh {
                    stamp_change_for(&store, &leaving.key, now_seconds());
                }
                if stays && (fresh || pending) {
                    run_account(core, &store, &leaving, &mut watch);
                }
            }
            if changed {
                stamp_change_for(&store, &active.key, now_seconds());
            }
            pending = changed;
            account_seen = Some(entry.key.clone());
            next_run = Instant::now();
        } else if watch.changed(&active) {
            stamp_change_for(&store, &active.key, now_seconds());
            pending = true;
            next_run = Instant::now() + AFTER_CHANGE;
        }
        if Instant::now() >= next_run {
            next_run = Instant::now() + POLL;
            pending = false;
            run_account(core, &store, &active, &mut watch);
        }
        previous = Some(active);
    }
}

/// The network of one run. It keeps the server's settings as they were read, see [`Seerr::complete`].
struct Heard {
    net: Arc<crate::net::AppTransport>,
    answer: Mutex<Option<Vec<u8>>>,
}

impl HttpTransport for Heard {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let reads = request.method == Method::Get;
        let answer = self.net.send(request).await;
        if let Ok(read) = &answer
            && reads
        {
            *self.answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(read.body.clone());
        }
        answer
    }
}

/// What a profile has stored about Seerr: the session, where Seerr is and the mode.
struct Seerr([Option<Value>; 3]);

impl Seerr {
    fn key(name: &str, who: &Synced) -> String {
        format!("{name}{}", who.suffix)
    }

    fn of(who: &Synced) -> Self {
        Self(["seerr", "seerrServer", "seerrModus"].map(|n| who.mine.get(&Self::key(n, who))))
    }

    /// When the session last changed (milliseconds; below zero: the app's own doing).
    fn time(who: &Synced) -> Option<f64> {
        match who.mine.get(&Self::key("seerrSyncTime", who)) {
            Some(Value::Double(ms)) => Some(ms),
            _ => None,
        }
    }

    /// A run stores the session it brings also when the values of the same answer have to wait, because somebody changed a
    /// setting here meanwhile. Without the address nobody knows that the session has to move, so it takes the address and
    /// the mode of its answer now. `self` is from before the run: what somebody chose here stays.
    fn complete(&self, who: &Synced, ran: SyncRan, answer: &[u8]) {
        let now = Self::of(who);
        if now.0[0].is_none() || now.0[0] == self.0[0] {
            return;
        }
        let Some(copy) = swiftly_sync::DisplayPreferencesCopy::from_body(answer) else {
            return;
        };
        let theirs = copy.custom_prefs();
        let gone = swiftly_vm::seerr_settings_gone(&who.mine);
        for (at, name) in [(1, "seerrServer"), (2, "seerrModus")] {
            // Entered here before the server's settings were taken: it is still to be sent.
            let entered = gone && now.0[at].as_ref().is_some_and(|v| by_hand(name, v));
            let waits = ran == SyncRan::Nothing && now.0[at] == self.0[at] && !entered;
            let Some(text) = theirs.get(&format!("swiftly.{name}")) else {
                continue;
            };
            if now.0[at].is_none() || waits {
                let value = if at == 1 {
                    Value::Data(text.clone().into_bytes())
                } else {
                    Value::Str(text.clone())
                };
                let key = Self::key(name, who);
                crate::store::logged(&key, who.mine.set(&key, value));
            }
        }
    }
}

/// Whether a person entered `value` for the setting `name` of Seerr.
fn by_hand(name: &str, value: &Value) -> bool {
    let text = match value {
        Value::Data(bytes) => String::from_utf8_lossy(bytes),
        Value::Str(text) => text.into(),
        _ => return false,
    };
    swiftly_vm::seerr_setting_is_by_hand(name, &text)
}

/// One run for `who`, which may be the one just left, on the app's runtime (blocking the sync thread only).
fn run_account(
    core: &Arc<crate::live::Core>,
    store: &Arc<dyn KeyValueStore>,
    who: &Synced,
    watch: &mut Watches,
) {
    {
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        if *running {
            return;
        }
        *running = true;
    }
    let net = Arc::new(Heard {
        net: Arc::clone(&core.net),
        answer: Mutex::default(),
    });
    if let Ok(sync) = swiftly_vm::SettingsSyncCore::new(&net, &core.host(), &who.account) {
        let before = Seerr::of(who);
        let time_before = Seerr::time(who);
        // A Seerr session the run brings is not used before it is decided whether it moves to https.
        let taking = crate::seerr_start::Taking::new(core, store, &who.suffix);
        let into: Arc<dyn KeyValueStore> = Arc::<crate::seerr_start::Taking>::clone(&taking);
        let entry = core.accounts_list().into_iter().find(|e| e.key == who.key);
        let run = StoreSync::new(sync, into, &who.suffix, &who.key)
            .in_place()
            .owner_noted_at(entry.and_then(|e| core.seerr_owner_mark(&e)));
        let handle = core.handle();
        crate::ui_thread::assert_not_ui_thread("settings sync");
        let ran = handle.block_on(run.run(now_seconds()));
        if ran == SyncRan::Applied {
            // What the server wrote into the store is not a change of the user's.
            watch.of(who).rebase(&who.mine, &who.suffix);
            // Reads the stored values of whoever is in front now, also when `who` was left meanwhile (F-411).
            core.load_core_switches();
        }
        let answer = net
            .answer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(answer) = answer {
            before.complete(who, ran, &answer);
        }
        crate::sign_out::clear_late(core, &who.key, &who.suffix);
        taking.decide(core);
        // Disconnected on another device: as after a disconnect here, nothing signs in by itself any more, and the next
        // sign-in is no longer the one with an own Seerr account.
        let time = Seerr::time(who);
        let disconnected = time != time_before && time.is_some_and(|ms| ms > 0.0);
        if disconnected
            && Seerr::of(who).0[0].is_none()
            && let Some(entry) = core.accounts_list().iter().find(|e| e.key == who.key)
        {
            core.seerr_own_account_forget(entry);
            core.seerr_password_forget(&entry.server, &entry.name);
        }
    }
    *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_settings::MemoryStore;

    /// Signed out and in again without a restart: the Seerr settings the sign-out took are no change of the person's, which
    /// would go to the server as the newer side. A setting changed meanwhile is one.
    #[test]
    fn what_a_sign_out_took_is_no_change_of_the_one_who_is_back() {
        let suffix = "|https://home.example.de";
        let store = MemoryStore::new();
        let mode = format!("seerrModus{suffix}");
        store.set(&mode, Value::Str("manual".into())).expect("mode");
        store.set("vorSek", Value::Int(30)).expect("setting");
        let mut watch = Watch::default();
        assert!(!watch.changed(&store, suffix), "the first look");
        store.remove(&mode).expect("sign-out");
        assert!(!watch.changed_but_for_a_sign_out(&store, suffix));
        assert!(!watch.changed(&store, suffix));
        store.set("vorSek", Value::Int(10)).expect("setting");
        assert!(watch.changed_but_for_a_sign_out(&store, suffix));
    }
}
