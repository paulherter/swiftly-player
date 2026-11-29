//! One run of the settings sync, for every host that is written in Rust: the Mac and the phones reach it through the
//! uniffi model (`SettingsSyncModel`), the Linux and Windows app calls it directly. The server's own display
//! preferences under the client name "Swiftly" carry the settings; the newer side wins as a whole set.
//!
//! * [`SettingsSyncCore::round`] is the exchange with the server (fetch, decide, write), over plain text values.
//! * [`StoreSync::run`] is the host side for a [`KeyValueStore`]: it reads the synced keys of the store, runs a round
//!   and writes what the server sent back into the store, with the same bookkeeping keys as `SettingsSyncRun.swift`.

use std::collections::BTreeMap;
use std::sync::Arc;

use swiftly_jellyfin::OwnHeaders;
use swiftly_net::{ErrorKind, HttpRequest, HttpTransport, Method, Url};
use swiftly_settings::KeyValueStore;
use swiftly_sync::{Decision, DisplayPreferencesCopy, SettingsSync, Value};

use crate::{AccountRef, Host};

/// What the settings part of a round did.
#[derive(Debug, Clone, PartialEq)]
pub enum SyncOutcome {
    /// The server's values are newer (or this is another account): write them locally and remember `changed`
    /// (seconds since 1970) as the local change time. Values are `(synced name, stored text)`.
    Apply {
        /// The values to write.
        values: Vec<(String, String)>,
        /// The server's change time.
        changed: f64,
    },
    /// The local values were written to the server; remember `changed` as the change time.
    Pushed {
        /// The change time that was written.
        changed: f64,
    },
    /// Both sides agree.
    Nothing,
    /// The server did not answer; try again later.
    Unreachable,
}

/// What the Seerr part of a round did.
#[derive(Debug, Clone, PartialEq)]
pub enum SeerrOutcome {
    /// Nothing to do.
    Nothing,
    /// Take the server's connection (JSON, empty text = disconnected).
    Adopt {
        /// The connection.
        access: String,
        /// Its change time (seconds since 1970).
        changed: f64,
    },
    /// The device's connection was written.
    Pushed {
        /// Its change time.
        changed: f64,
    },
}

/// A round: the settings, the server's change time and the Seerr part.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRound {
    /// The settings part.
    pub settings: SyncOutcome,
    /// The change time of the server's copy (seconds since 1970, `0` = none).
    pub remote_changed: f64,
    /// The Seerr part.
    pub seerr: SeerrOutcome,
}

/// The exchange with one account's server.
pub struct SettingsSyncCore<T: HttpTransport> {
    transport: Arc<T>,
    base: String,
    user_id: String,
    headers: Vec<(String, String)>,
}

impl<T: HttpTransport + 'static> SettingsSyncCore<T> {
    /// The exchange for `account` over `transport`.
    ///
    /// # Errors
    /// The client for the account could not be built.
    pub fn new(transport: &Arc<T>, host: &Host, account: &AccountRef) -> Result<Self, ErrorKind> {
        let client = crate::account_client(transport, host, account)?;
        let mut headers: Vec<(String, String)> = Url::parse(&account.base_url)
            .ok()
            .map(|u| {
                OwnHeaders::of(&u)
                    .into_iter()
                    .map(|h| (h.name, h.value))
                    .collect()
            })
            .unwrap_or_default();
        headers.push(("Authorization".into(), client.authorization_header()));
        headers.push(("Accept".into(), "application/json".into()));
        Ok(Self {
            transport: Arc::clone(transport),
            base: account.base_url.trim_end_matches('/').to_owned(),
            user_id: account.user_id.clone(),
            headers,
        })
    }

    fn request(&self, method: Method, body: Option<Vec<u8>>) -> Option<HttpRequest> {
        let url = Url::parse(&format!(
            "{}/DisplayPreferences/{}?userId={}&client={}",
            self.base,
            SettingsSync::DISPLAY_ID,
            self.user_id,
            SettingsSync::CLIENT_NAME
        ))
        .ok()?;
        let mut req = HttpRequest::new(method, url);
        for (n, v) in &self.headers {
            req.set_header(n, v);
        }
        if let Some(b) = body {
            req.set_header("Content-Type", "application/json");
            req.body = Some(b);
        }
        Some(req)
    }

    async fn post(&self, body: Vec<u8>) -> bool {
        let Some(post) = self.request(Method::Post, Some(body)) else {
            return false;
        };
        matches!(self.transport.send(post).await, Ok(a) if a.is_success())
    }

    /// One run that also carries the Seerr connection: `local` are the current local values (synced name, text),
    /// `local_changed` when they last changed (`None` = never synced), `remote_seen` the server's change time at the
    /// last run, `other_account` whether the last sync was for another account, `now` seconds since 1970, `seerr`
    /// this server's connection as stored (JSON, `None` = none) and `seerr_changed` when it last changed here.
    #[allow(clippy::too_many_arguments)]
    pub async fn round(
        &self,
        local: &[(String, String)],
        local_changed: Option<f64>,
        remote_seen: Option<f64>,
        other_account: bool,
        now: f64,
        seerr: Option<&str>,
        seerr_changed: Option<f64>,
    ) -> SyncRound {
        use swiftly_seerr::SeerrAccess;
        use swiftly_sync::settings::SeerrStep;
        let unreachable = || SyncRound {
            settings: SyncOutcome::Unreachable,
            remote_changed: 0.0,
            seerr: SeerrOutcome::Nothing,
        };
        let Some(get) = self.request(Method::Get, None) else {
            return unreachable();
        };
        let copy = match self.transport.send(get).await {
            Ok(a) if a.is_success() => DisplayPreferencesCopy::from_body(&a.body),
            _ => None,
        };
        let Some(copy) = copy else {
            return unreachable();
        };
        let prefs = copy.custom_prefs();
        let access: Option<SeerrAccess> = seerr
            .filter(|t| !t.is_empty())
            .and_then(|t| serde_json::from_str(t).ok());
        let mut seerr_out = SeerrOutcome::Nothing;
        let mut seerr_fields = BTreeMap::new();
        match SettingsSync::seerr_step(&prefs, seerr_changed, access.is_some()) {
            SeerrStep::Adopt(theirs, changed) => {
                seerr_out = SeerrOutcome::Adopt {
                    access: theirs
                        .and_then(|a| serde_json::to_string(&a).ok())
                        .unwrap_or_default(),
                    changed,
                };
            }
            SeerrStep::Push => {
                let stamp = seerr_changed.unwrap_or(now);
                seerr_out = SeerrOutcome::Pushed { changed: stamp };
                seerr_fields = SettingsSync::seerr_fields(access.as_ref(), stamp);
            }
            SeerrStep::Nothing => {}
        }
        let remote = SettingsSync::remote(&prefs);
        let remote_changed = remote.changed.unwrap_or(0.0);
        let decision =
            SettingsSync::decide_with_history(&remote, local_changed, remote_seen, other_account);
        let done = |settings| SyncRound {
            settings,
            remote_changed,
            seerr: seerr_out.clone(),
        };
        // Each write replaces all of CustomPrefs from the copy: Seerr goes alone only without a push.
        if decision != Decision::Push
            && !seerr_fields.is_empty()
            && !self.post(copy.merged(&seerr_fields)).await
        {
            return unreachable();
        }
        match decision {
            Decision::Apply => done(SyncOutcome::Apply {
                values: remote
                    .values
                    .iter()
                    .map(|(name, v)| (name.clone(), v.encoded()))
                    .collect(),
                changed: remote_changed,
            }),
            Decision::Nothing => done(SyncOutcome::Nothing),
            Decision::Push => {
                let values: BTreeMap<String, Value> = local
                    .iter()
                    .filter_map(|(name, text)| {
                        let entry = SettingsSync::ENTRIES.iter().find(|e| e.name == name)?;
                        Some((name.clone(), Value::decode(text, entry.kind)?))
                    })
                    .collect();
                // Nothing of the device's own to write: only the connection travels, if there is one.
                if values.is_empty() {
                    if !seerr_fields.is_empty() && !self.post(copy.merged(&seerr_fields)).await {
                        return unreachable();
                    }
                    return done(SyncOutcome::Nothing);
                }
                let stamp =
                    local_changed.unwrap_or_else(|| SettingsSync::change_time(now, remote_seen));
                let mut fields = SettingsSync::fields(&values, stamp);
                fields.extend(seerr_fields);
                if self.post(copy.merged(&fields)).await {
                    done(SyncOutcome::Pushed { changed: stamp })
                } else {
                    unreachable()
                }
            }
        }
    }
}

/// Bookkeeping keys of the device (the names of `SettingsSyncRun.swift`).
pub mod keys {
    /// The switch ("Auf allen Geräten gleich"), on by default.
    pub const ON: &str = "einstellungenSync";
    /// When the synced values last changed here or were taken from the server (milliseconds).
    pub const TIME: &str = "einstellungenSyncZeit";
    /// The account key of the last sync.
    pub const ACCOUNT: &str = "einstellungenSyncKonto";
    /// The server's change time at the last run (milliseconds).
    pub const REMOTE: &str = "einstellungenSyncServer";
    /// The account key of the account the waiting (not yet synced) change was made on.
    pub const SET_BY: &str = "einstellungenSyncVorKonto";
}

/// What a store run did (for the log and the tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// The switch is off.
    Off,
    /// The server did not answer.
    Unreachable,
    /// The server's values went into the store.
    Applied,
    /// The device's values went to the server.
    Pushed,
    /// Both sides agree.
    Nothing,
}

/// The synced values of the store by synced name, as stored text.
pub fn synced_values(store: &dyn KeyValueStore, suffix: &str) -> Vec<(String, String)> {
    swiftly_settings::sync::collect(suffix, |key, kind| {
        swiftly_settings::sync::read_from_store(store, key, kind)
    })
    .into_iter()
    .map(|(n, v)| (n, v.encoded()))
    .collect()
}

/// Notes that the user changed a synced value now: the time every run compares. Never earlier than the server's.
pub fn stamp_change(store: &dyn KeyValueStore, now_seconds: f64) {
    let remote = millis(store, keys::REMOTE).map(|ms| ms / 1000.0);
    let stamp = SettingsSync::change_time(now_seconds, remote);
    let _ = store.set(keys::TIME, swiftly_settings::Value::Double(stamp * 1000.0));
}

/// [`stamp_change`] for a change made while `account_key` was signed in: the change waits for that account's sync and is
/// never written into another account's server copy (u4-13).
pub fn stamp_change_for(store: &dyn KeyValueStore, account_key: &str, now_seconds: f64) {
    let _ = store.set(
        keys::SET_BY,
        swiftly_settings::Value::Str(account_key.to_owned()),
    );
    stamp_change(store, now_seconds);
}

/// Where the change stamp of the waiting change of `owner` is parked while another account is signed in.
fn parked_time_key(owner: &str) -> String {
    format!("{}Parked|{owner}", keys::TIME)
}

/// Gives a change that waits to sync back to the account it was made on (u4-13), like `scope_seerr` does for the Seerr
/// session. A foreign waiting change has its stamp parked and, before the profile slots are scoped, its values assigned
/// to its account, so `scope_profile_slots` parks them too. This account's own parked stamp comes back. Call before
/// `scope_profile_slots`.
fn scope_waiting_change(store: &dyn KeyValueStore, suffix: &str, account_key: &str) {
    if let Some(by) = store
        .get_string(keys::SET_BY)
        .filter(|b| !b.is_empty() && b != account_key)
    {
        let mut groups = vec![""];
        if !suffix.is_empty() {
            groups.push(suffix);
        }
        for group in groups {
            let owner_key = slots_owner_key(group);
            if store.get_string(&owner_key).is_none() {
                let _ = store.set(&owner_key, swiftly_settings::Value::Str(by.clone()));
            }
        }
        move_value(store, keys::TIME, &parked_time_key(&by));
        let _ = store.remove(keys::SET_BY);
    }
    let parked = parked_time_key(account_key);
    if store.get(keys::TIME).is_none() && store.get(&parked).is_some() {
        move_value(store, &parked, keys::TIME);
        let _ = store.set(
            keys::SET_BY,
            swiftly_settings::Value::Str(account_key.to_owned()),
        );
    }
}

/// The store key of a server's Seerr session (`seerr|<server>`; the suffix is the account's per-server suffix).
pub fn seerr_key(suffix: &str) -> String {
    format!("seerr{suffix}")
}

/// The store key of the time (ms since 1970) the server's Seerr session last changed on this device.
fn seerr_time_key(suffix: &str) -> String {
    format!("seerrSyncTime{suffix}")
}

/// The profile that owns the session in the server's slot (`account_key`); absent until the first start after the update.
fn seerr_owner_key(suffix: &str) -> String {
    format!("seerrOwner{suffix}")
}

/// Where a profile's session waits while another profile of the same server is signed in (`session`, `time`).
fn seerr_parked_keys(suffix: &str, owner: &str) -> (String, String) {
    (
        format!("seerrParked{suffix}|{owner}"),
        format!("seerrParkedTime{suffix}|{owner}"),
    )
}

/// Makes the server's Seerr slot the slot of the profile `account_key`. A Seerr session belongs to the profile that signed
/// in to it, never to the server's other profiles: when another profile owned the slot, its session (and change time) is
/// parked under its own key and this profile's parked one (if any) is loaded; so no run, push or read ever sees the
/// other profile's cookie. A slot without an owner (a value from before profiles were told apart) goes to the profile
/// signed in at the first start after the update. Idempotent; call it before every read or write of the slot.
pub fn scope_seerr(store: &dyn KeyValueStore, suffix: &str, account_key: &str) {
    let owner_key = seerr_owner_key(suffix);
    let owner = store.get_string(&owner_key);
    if owner.as_deref() == Some(account_key) {
        return;
    }
    let (slot, time) = (seerr_key(suffix), seerr_time_key(suffix));
    if let Some(previous) = owner {
        let (p_slot, p_time) = seerr_parked_keys(suffix, &previous);
        move_value(store, &slot, &p_slot);
        move_value(store, &time, &p_time);
        let (n_slot, n_time) = seerr_parked_keys(suffix, account_key);
        move_value(store, &n_slot, &slot);
        move_value(store, &n_time, &time);
    }
    let _ = store.set(
        &owner_key,
        swiftly_settings::Value::Str(account_key.to_owned()),
    );
}

/// Owner key of the profile slots: one per server (`profileSlotsOwner|<server>`) for the per-server settings and one
/// for the whole device (`profileSlotsOwner`) for the device-wide ones. An empty `suffix` means the device-wide group.
fn slots_owner_key(suffix: &str) -> String {
    format!("profileSlotsOwner{suffix}")
}

/// What it takes to make `account_key` the owner of the profile slots of one group: `suffix` empty = the device-wide
/// profile settings (taste: languages, subtitle style, next-up, rating display ...), else the per-server ones of that
/// server. Returns `(from, to)` moves (a `from` without a value clears `to`) and the owner to write (`None` = already the
/// owner). A slot without an owner (a value from before profiles were told apart) goes to the first profile that asks.
/// Device-owned entries (`Owner::Device`) are in no group: they keep one owner key, the device.
pub fn profile_slot_plan(
    suffix: &str,
    owner: Option<&str>,
    account_key: &str,
) -> (Vec<(String, String)>, Option<String>) {
    if owner == Some(account_key) {
        return (Vec::new(), None);
    }
    let mut moves = Vec::new();
    if let Some(previous) = owner.filter(|o| !o.is_empty()) {
        for name in swiftly_settings::sync::profile_names(!suffix.is_empty()) {
            let slot = format!("{name}{suffix}");
            moves.push((slot.clone(), format!("{name}Parked{suffix}|{previous}")));
            moves.push((format!("{name}Parked{suffix}|{account_key}"), slot));
        }
    }
    (moves, Some(account_key.to_owned()))
}

/// Makes the profile-owned settings the ones of the profile `account_key`, the way `scope_seerr` does for the Seerr
/// session: the previous profile's values are parked under its own key and this profile's parked ones are loaded. Both
/// groups (device-wide and, with a non-empty `suffix`, the server's). Idempotent; call it before every read or write of
/// these keys (the sync run does).
pub fn scope_profile_slots(store: &dyn KeyValueStore, suffix: &str, account_key: &str) {
    let mut groups = vec![""];
    if !suffix.is_empty() {
        groups.push(suffix);
    }
    for group in groups {
        let owner_key = slots_owner_key(group);
        let owner = store.get_string(&owner_key);
        let (moves, next) = profile_slot_plan(group, owner.as_deref(), account_key);
        for (from, to) in moves {
            move_value(store, &from, &to);
        }
        if let Some(next) = next {
            let _ = store.set(&owner_key, swiftly_settings::Value::Str(next));
        }
    }
}

/// Moves a value to another key (removing `to` when `from` holds nothing).
fn move_value(store: &dyn KeyValueStore, from: &str, to: &str) {
    match store.get(from) {
        Some(v) => {
            let _ = store.set(to, v);
            let _ = store.remove(from);
        }
        None => {
            let _ = store.remove(to);
        }
    }
}

/// The Seerr session this device keeps for a server, if any.
pub fn stored_seerr(store: &dyn KeyValueStore, suffix: &str) -> Option<swiftly_seerr::SeerrAccess> {
    match store.get(&seerr_key(suffix))? {
        swiftly_settings::Value::Data(d) => serde_json::from_slice(&d).ok(),
        _ => None,
    }
}

/// Keeps (or, with `None`, drops) a server's Seerr session and stamps the change, so the next sync run carries it to the
/// server's other devices (or takes the disconnect there). Every write of the session goes through here.
pub fn store_seerr(
    store: &dyn KeyValueStore,
    suffix: &str,
    access: Option<&swiftly_seerr::SeerrAccess>,
    now_seconds: f64,
) {
    let key = seerr_key(suffix);
    match access.and_then(|a| serde_json::to_vec(a).ok()) {
        Some(data) => {
            let _ = store.set(&key, swiftly_settings::Value::Data(data));
        }
        None => {
            let _ = store.remove(&key);
        }
    }
    let _ = store.set(
        &seerr_time_key(suffix),
        swiftly_settings::Value::Double((now_seconds * 1000.0).round()),
    );
}

/// The settings sync of one account over a [`KeyValueStore`].
pub struct StoreSync<T: HttpTransport> {
    core: SettingsSyncCore<T>,
    store: Arc<dyn KeyValueStore>,
    suffix: String,
    account_key: String,
}

fn millis(store: &dyn KeyValueStore, key: &str) -> Option<f64> {
    match store.get(key)? {
        swiftly_settings::Value::Double(d) => Some(d),
        #[allow(clippy::cast_precision_loss)]
        swiftly_settings::Value::Int(i) => Some(i as f64),
        _ => None,
    }
}

impl<T: HttpTransport + 'static> StoreSync<T> {
    /// The sync of the account `account_key` (`Session.accountKey`) whose per-server keys carry `suffix`.
    pub fn new(
        core: SettingsSyncCore<T>,
        store: Arc<dyn KeyValueStore>,
        suffix: &str,
        account_key: &str,
    ) -> Self {
        Self {
            core,
            store,
            suffix: suffix.to_owned(),
            account_key: account_key.to_owned(),
        }
    }

    /// One run; `now` is seconds since 1970.
    pub async fn run(&self, now: f64) -> Ran {
        let store = &*self.store;
        if store.get_bool(keys::ON) == Some(false) {
            return Ran::Off;
        }
        let other = store.get_string(keys::ACCOUNT).as_deref() != Some(self.account_key.as_str());
        // The stamp belongs to the account that left: this account starts without a change of its own.
        if account_switched(
            store.get_string(keys::ACCOUNT).as_deref(),
            &self.account_key,
        ) {
            let _ = store.remove(keys::TIME);
        }
        scope_waiting_change(store, &self.suffix, &self.account_key);
        let started = millis(store, keys::TIME);
        scope_seerr(store, &self.suffix, &self.account_key);
        scope_profile_slots(store, &self.suffix, &self.account_key);
        let local_before = synced_values(store, &self.suffix);
        // The Seerr session of this server travels with the settings: taken over from the server's other devices,
        // written when this one connected last.
        let seerr_before = stored_seerr(store, &self.suffix);
        let seerr_json = seerr_before
            .as_ref()
            .and_then(|a| serde_json::to_string(a).ok());
        let seerr_changed = millis(store, &seerr_time_key(&self.suffix)).map(|ms| ms / 1000.0);
        let round = self
            .core
            .round(
                &synced_values(store, &self.suffix),
                started.map(|ms| ms / 1000.0),
                millis(store, keys::REMOTE).map(|ms| ms / 1000.0),
                other,
                now,
                seerr_json.as_deref(),
                seerr_changed,
            )
            .await;
        // Not when the user connected or disconnected while the answer was on its way.
        if stored_seerr(store, &self.suffix) == seerr_before {
            match &round.seerr {
                SeerrOutcome::Adopt { access, changed } => {
                    let adopted = serde_json::from_str(access).ok();
                    store_seerr(store, &self.suffix, adopted.as_ref(), *changed);
                }
                SeerrOutcome::Pushed { changed } => {
                    let _ = store.set(
                        &seerr_time_key(&self.suffix),
                        swiftly_settings::Value::Double((changed * 1000.0).round()),
                    );
                }
                SeerrOutcome::Nothing => {}
            }
        }
        if round.remote_changed > 0.0 {
            let _ = store.set(
                keys::REMOTE,
                swiftly_settings::Value::Double(round.remote_changed * 1000.0),
            );
        }
        match round.settings {
            SyncOutcome::Unreachable => Ran::Unreachable,
            SyncOutcome::Apply { values, changed } => {
                let current = millis(store, keys::TIME);
                // Edited here while the answer was on its way by a shell that does not stamp at the edit: stamp it
                // now, so the run after this one sends it instead of the server's older value coming back.
                if current == started && synced_values(store, &self.suffix) != local_before {
                    stamp_change(store, now);
                    return Ran::Nothing;
                }
                let step = settle(Settled::Applied { changed }, started, current);
                if !step.apply_values {
                    return Ran::Nothing;
                }
                let typed: BTreeMap<String, swiftly_settings::sync::SyncValue> = values
                    .iter()
                    .filter_map(|(name, text)| {
                        let entry = swiftly_settings::sync::ENTRIES
                            .iter()
                            .find(|e| e.name == name)?;
                        Some((
                            name.clone(),
                            swiftly_settings::sync::SyncValue::decode(text, entry.kind)?,
                        ))
                    })
                    .collect();
                let _ = swiftly_settings::sync::apply_to_store(store, &self.suffix, &typed);
                self.remember(&step);
                Ran::Applied
            }
            SyncOutcome::Pushed { changed } => {
                let step = settle(
                    Settled::Pushed { changed },
                    started,
                    millis(store, keys::TIME),
                );
                self.remember(&step);
                let _ = store.set(
                    keys::REMOTE,
                    swiftly_settings::Value::Double(changed * 1000.0),
                );
                Ran::Pushed
            }
            SyncOutcome::Nothing => {
                let step = settle(Settled::Nothing, started, millis(store, keys::TIME));
                self.remember(&step);
                Ran::Nothing
            }
        }
    }

    /// Carries out what [`settle`] decided.
    fn remember(&self, step: &Settle) {
        let store = &*self.store;
        if let Some(ms) = step.write_time {
            let _ = store.set(keys::TIME, swiftly_settings::Value::Double(ms));
        }
        if step.write_account {
            let _ = store.set(
                keys::ACCOUNT,
                swiftly_settings::Value::Str(self.account_key.clone()),
            );
        }
    }
}

/// Whether the device last synced with another account (so its change stamp belongs to that one and must be dropped
/// before this account's first run). A device that never synced (`stored` is `None`) keeps its stamp.
pub fn account_switched(stored: Option<&str>, account: &str) -> bool {
    stored.is_some_and(|s| !s.is_empty() && s != account)
}

/// How a settings run ended, for [`settle`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Settled {
    /// The server's values were (to be) taken; `changed` is the server's change time in seconds.
    Applied {
        /// The server's change time (seconds).
        changed: f64,
    },
    /// The device's values went to the server with this change time (seconds).
    Pushed {
        /// The change time written (seconds).
        changed: f64,
    },
    /// Both sides agree, or there was nothing to write.
    Nothing,
}

/// What the device's sync bookkeeping does after a run. The store runner and the Apple and Android shells all use
/// it; no shell keeps a copy of these rules.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Settle {
    /// The synced values may be written into the store (applied runs only).
    pub apply_values: bool,
    /// The new change time of the device's values, in milliseconds.
    pub write_time: Option<f64>,
    /// Remember the account of this run.
    pub write_account: bool,
    /// Something changed while the answer was on its way: run once more.
    pub again: bool,
}

/// The bookkeeping after a run. `started` is the change time before the run, `current` the one now: a user change that
/// stamped in between must survive (a push answer never sets the stamp back over it, an apply never overwrites it).
pub fn settle(outcome: Settled, started: Option<f64>, current: Option<f64>) -> Settle {
    let edited = current != started;
    match outcome {
        Settled::Applied { changed } => {
            if edited {
                return Settle {
                    again: true,
                    ..Settle::default()
                };
            }
            Settle {
                apply_values: true,
                write_time: Some(changed * 1000.0),
                write_account: true,
                ..Settle::default()
            }
        }
        Settled::Pushed { changed } => Settle {
            write_time: (!edited).then_some(changed * 1000.0),
            write_account: true,
            again: edited,
            ..Settle::default()
        },
        Settled::Nothing => Settle {
            write_account: true,
            ..Settle::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use swiftly_net::HttpResponse;
    use swiftly_settings::{MemoryStore, Value as Stored};

    #[test]
    fn a_push_answer_never_sets_back_a_stamp_made_during_the_push() {
        let step = settle(Settled::Pushed { changed: 1.0 }, Some(1000.0), Some(1500.0));
        assert_eq!(step.write_time, None);
        assert!(step.again && step.write_account);
        let step = settle(Settled::Pushed { changed: 1.0 }, Some(1000.0), Some(1000.0));
        assert_eq!(step.write_time, Some(1000.0));
        assert!(!settle(Settled::Applied { changed: 2.0 }, Some(1.0), Some(2.0)).apply_values);
        assert!(account_switched(Some("a"), "b") && !account_switched(None, "b"));
    }

    /// A server that keeps one display-preferences document, like Jellyfin does.
    struct Server(Mutex<Vec<u8>>);

    impl HttpTransport for Server {
        async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            assert!(
                r.url
                    .as_str()
                    .contains("DisplayPreferences/swiftly?userId=u1&client=Swiftly"),
                "{}",
                r.url
            );
            let mut doc = self.0.lock().unwrap();
            if let Some(body) = r.body {
                *doc = body;
                return Ok(HttpResponse::new(204, Vec::new()));
            }
            Ok(HttpResponse::new(200, doc.clone()))
        }
    }

    fn device(server: &Arc<Server>) -> (Arc<MemoryStore>, StoreSync<Server>) {
        let store = Arc::new(MemoryStore::new());
        let core = SettingsSyncCore {
            transport: Arc::clone(server),
            base: "https://server.test".into(),
            user_id: "u1".into(),
            headers: Vec::new(),
        };
        let sync = StoreSync::new(
            core,
            Arc::<MemoryStore>::clone(&store),
            "https://server.test",
            "acct",
        );
        (store, sync)
    }

    #[test]
    fn a_change_on_the_desktop_reaches_the_server_and_comes_back_to_another_device() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (desktop, desktop_run) = device(&server);
        let (phone, phone_run) = device(&server);

        desktop.set("utSprache", Stored::Str("fr".into())).unwrap();
        desktop.set("zurueckSek", Stored::Int(15)).unwrap();
        stamp_change(&*desktop, 1000.0);
        let ran = futures_executor::block_on(desktop_run.run(1001.0));
        assert_eq!(ran, Ran::Pushed);
        let doc = String::from_utf8(server.0.lock().unwrap().clone()).unwrap();
        assert!(
            doc.contains("swiftly.utSprache") && doc.contains("\"fr\""),
            "{doc}"
        );
        assert!(doc.contains("swiftly.zurueckSek"), "{doc}");

        // The other device has nothing of its own yet and takes the server's set.
        let ran = futures_executor::block_on(phone_run.run(1100.0));
        assert_eq!(ran, Ran::Applied);
        assert_eq!(phone.get_string("utSprache").as_deref(), Some("fr"));
        assert_eq!(phone.get_int("zurueckSek"), Some(15));

        // The phone changes one value later; the desktop takes it on its next run.
        phone.set("zurueckSek", Stored::Int(30)).unwrap();
        stamp_change(&*phone, 2000.0);
        assert_eq!(
            futures_executor::block_on(phone_run.run(2001.0)),
            Ran::Pushed
        );
        assert_eq!(
            futures_executor::block_on(desktop_run.run(2100.0)),
            Ran::Applied
        );
        assert_eq!(desktop.get_int("zurueckSek"), Some(30));
        // Both sides agree now.
        assert_eq!(
            futures_executor::block_on(desktop_run.run(2200.0)),
            Ran::Nothing
        );
    }

    #[test]
    fn the_switch_off_stops_the_run() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (store, run) = device(&server);
        store.set(keys::ON, Stored::Bool(false)).unwrap();
        assert_eq!(futures_executor::block_on(run.run(1.0)), Ran::Off);
        assert_eq!(
            server.0.lock().unwrap().as_slice(),
            br#"{"CustomPrefs":{}}"#
        );
    }

    fn session(address: &str) -> swiftly_seerr::SeerrAccess {
        swiftly_seerr::SeerrAccess::new(address, "connect.sid=abc", &[])
    }

    #[test]
    fn a_seerr_session_of_the_phone_is_taken_over_without_a_sign_in() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (desktop, desktop_run) = device(&server);
        let suffix = "https://server.test";

        // Nothing anywhere: nothing is stored, nothing is written.
        futures_executor::block_on(desktop_run.run(500.0));
        assert!(stored_seerr(&*desktop, suffix).is_none());

        store_seerr(
            &*phone,
            suffix,
            Some(&session("https://seerr.test")),
            1000.0,
        );
        futures_executor::block_on(phone_run.run(1001.0));
        futures_executor::block_on(desktop_run.run(1100.0));
        assert_eq!(
            stored_seerr(&*desktop, suffix),
            Some(session("https://seerr.test"))
        );

        // Disconnected on the desktop later: the phone drops it on its next run.
        store_seerr(&*desktop, suffix, None, 2000.0);
        futures_executor::block_on(desktop_run.run(2001.0));
        futures_executor::block_on(phone_run.run(2100.0));
        assert!(stored_seerr(&*phone, suffix).is_none());
    }

    #[test]
    fn the_newer_seerr_connection_wins_on_both_devices() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (desktop, desktop_run) = device(&server);
        let suffix = "https://server.test";
        store_seerr(
            &*phone,
            suffix,
            Some(&session("https://seerr.test")),
            1000.0,
        );
        futures_executor::block_on(phone_run.run(1001.0));
        // The desktop already holds its own, newer connection: it wins and goes to the server.
        store_seerr(
            &*desktop,
            suffix,
            Some(&session("https://other.test")),
            3000.0,
        );
        futures_executor::block_on(desktop_run.run(3001.0));
        futures_executor::block_on(phone_run.run(3100.0));
        assert_eq!(
            stored_seerr(&*phone, suffix),
            Some(session("https://other.test"))
        );
    }
}
