//! Settings that follow the account (`SettingsSync.swift`): the server's own display
//! preferences under the client name "Swiftly" carry them. One run reads the server copy,
//! decides by the change times (the newer side wins) and either hands the server's values to
//! the host or writes the local ones to the server. The host keeps its values in its own store
//! (UserDefaults, SharedPreferences) and passes them by name, encoded as text (`true`, `5`,
//! `["a","b"]`, JSON).

use std::collections::BTreeMap;
use std::sync::Arc;

use swiftly_jellyfin::OwnHeaders;
use swiftly_net::{HttpRequest, HttpTransport, Method, Url};
use swiftly_settings::sync_state::{
    CloudAvailability, Effect as SyncEffect, Fail, SyncEvent, SyncState, Why, reduce as sync_reduce,
};
use swiftly_sync::{Decision, DisplayPreferencesCopy, SettingsSync, Value};
use swiftly_vm::{AccountRef, Host};

use crate::error::CoreError;
use crate::transport::CoreTransport;

/// What the device has when a run starts (`run_with_seerr`). Times in seconds since 1970. No `Debug`: the connection
/// carries the Seerr cookie.
#[derive(Clone, uniffi::Record)]
pub struct SettingsSyncState {
    /// The current local values by synced name.
    pub local: Vec<SyncSetting>,
    /// When the local values last changed (`None` = never synced).
    pub local_changed: Option<f64>,
    /// The change time of the server's copy that was last seen here. Below zero: since then a sign-out took where Seerr is
    /// and how it is looked for off this device; the run brings them back and sends nothing the device found by itself.
    pub remote_seen: Option<f64>,
    /// The last sync was for another account.
    pub other_account: bool,
    pub now: f64,
    /// This server's connection as stored (JSON, `None` = none).
    pub seerr: Option<String>,
    /// When the connection last changed on this device (`None` = never; below zero: given up or moved to https by the
    /// device itself, which is never written to the server).
    pub seerr_changed: Option<f64>,
}

/// One synced setting: its name (`utSprache`, `startReihen`, ...) and its value as text.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SyncSetting {
    /// The synced name, without a server suffix.
    pub name: String,
    /// The value in the stored text form.
    pub value: String,
}

/// A synced name and whether its value belongs to one server only.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SyncEntry {
    /// The name.
    pub name: String,
    /// The local key carries a server suffix (`startBibliotheken|<server>`).
    pub per_server: bool,
    /// How the value is encoded; hosts read and validate by it instead of keeping their own lists.
    pub kind: SyncKind,
}

/// How a synced value is encoded as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyncKind {
    /// `true` / `false`.
    Bool,
    /// Whole number 0...3600.
    Int,
    /// Text.
    Text,
    /// A JSON array of strings.
    List,
    /// A JSON document kept as text.
    Json,
}

/// What one run did.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SettingsSyncOutcome {
    /// The server's values are newer (or this is another account): write them locally and
    /// remember `changed` (seconds since 1970) as the local change time.
    Apply {
        /// The values to write.
        values: Vec<SyncSetting>,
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
    /// The server refused the write: the account may not save settings.
    ReadOnly,
    /// The server cannot hold display preferences at all.
    NoCapability,
}

/// The FFI case of one run's outcome; `ReadOnly` and `NoCapability` keep their own cases.
pub(crate) fn settings_outcome(o: swiftly_vm::SyncOutcome) -> SettingsSyncOutcome {
    use swiftly_vm::SyncOutcome as O;
    match o {
        O::Apply { values, changed } => SettingsSyncOutcome::Apply {
            values: values
                .into_iter()
                .map(|(name, value)| SyncSetting { name, value })
                .collect(),
            changed,
        },
        O::Pushed { changed } => SettingsSyncOutcome::Pushed { changed },
        O::Nothing => SettingsSyncOutcome::Nothing,
        O::ReadOnly => SettingsSyncOutcome::ReadOnly,
        O::NoCapability => SettingsSyncOutcome::NoCapability,
        O::Unreachable => SettingsSyncOutcome::Unreachable,
    }
}

/// Every setting that is synced.
#[uniffi::export]
pub fn settings_sync_entries() -> Vec<SyncEntry> {
    SettingsSync::ENTRIES
        .iter()
        .map(|e| SyncEntry {
            name: e.name.to_owned(),
            per_server: e.per_server,
            kind: match e.kind {
                swiftly_sync::Kind::Bool => SyncKind::Bool,
                swiftly_sync::Kind::Int => SyncKind::Int,
                swiftly_sync::Kind::Text => SyncKind::Text,
                swiftly_sync::Kind::List => SyncKind::List,
                swiftly_sync::Kind::Json => SyncKind::Json,
            },
        })
        .collect()
}

/// How a run ended, for `settings_sync_settle`.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum SettleKind {
    /// The server's values were taken.
    Applied,
    /// The device's values were written.
    Pushed,
    /// Nothing to do.
    Nothing,
}

/// What the device's sync bookkeeping does after a run.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SettingsSyncSettle {
    /// The server's values may be written into the settings (applied runs only).
    pub apply_values: bool,
    /// The new change time of the device's values, in milliseconds (`None` = leave it).
    pub write_time: Option<f64>,
    /// Remember the account of this run.
    pub write_account: bool,
    /// Something changed while the answer was on its way: run once more.
    pub again: bool,
}

/// The bookkeeping after a run, one rule for every shell: `changed` is the time (seconds) the run took or wrote,
/// `started` the stored change time (ms) before the run and `current` the one now.
#[uniffi::export]
pub fn settings_sync_settle(
    kind: SettleKind,
    changed: f64,
    started: Option<f64>,
    current: Option<f64>,
) -> SettingsSyncSettle {
    let outcome = match kind {
        SettleKind::Applied => swiftly_vm::Settled::Applied { changed },
        SettleKind::Pushed => swiftly_vm::Settled::Pushed { changed },
        SettleKind::Nothing => swiftly_vm::Settled::Nothing,
    };
    let s = swiftly_vm::settle(outcome, started, current);
    SettingsSyncSettle {
        apply_values: s.apply_values,
        write_time: s.write_time,
        write_account: s.write_account,
        again: s.again,
    }
}

/// Whether the device last synced with another account: its stored change time belongs to that one and must be
/// dropped before this account's first run (`stored` = the stored account key, `None` = never synced).
#[uniffi::export]
pub fn settings_sync_account_switched(stored: Option<String>, account: String) -> bool {
    swiftly_vm::account_switched(stored.as_deref(), &account)
}

/// One move of a per-server setting between the server's slot and a profile's parked copy.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SlotMove {
    /// The key to take the value from (no value there: see `otherwise`).
    pub from: String,
    /// The key to put it under.
    pub to: String,
    /// `from` holds nothing: copy the value of this key to `to`. Nothing there either, or `None`: `to` is cleared.
    pub otherwise: Option<String>,
}

/// One value to copy; `from` keeps its own.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SlotCopy {
    /// The key to read (no value there: nothing happens).
    pub from: String,
    /// The key to put it under.
    pub to: String,
}

/// The store keys the plan depends on ([`settings_sync_slot_keys`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProfileSlotKeys {
    /// Whose values the slots hold.
    pub owner: String,
    /// Set (to `"1"`) once the values from before the update are kept.
    pub kept: String,
    /// Set (to `"1"`) once this profile had the slots.
    pub begun: String,
}

/// How a device makes the settings that belong to one profile the signed-in profile's. In this order: `copies`, `moves`,
/// `owner`, `marks`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProfileSlotPlan {
    /// The values of the whole device from before the update, kept once for the profiles that have none of their own.
    pub copies: Vec<SlotCopy>,
    /// The moves, in order.
    pub moves: Vec<SlotMove>,
    /// Remember this as the owner of the slots (`None` = it already is).
    pub owner: Option<String>,
    /// Set these keys to `"1"`.
    pub marks: Vec<String>,
}

/// The names of the keys to read before [`settings_sync_profile_slots`]. `suffix` as there.
#[uniffi::export]
pub fn settings_sync_slot_keys(suffix: String, account: String) -> ProfileSlotKeys {
    let k = swiftly_vm::profile_slot_keys(&suffix, &account);
    ProfileSlotKeys {
        owner: k.owner,
        kept: k.kept,
        begun: k.begun,
    }
}

/// The core's rule for the profile slots of a server (`suffix` is the per-server key suffix, `|<server>`; empty for the
/// device-wide settings): the shells carry out the plan on their store before they read or write those keys.
/// `stored_owner`, `kept` and `begun` are what the store holds under [`settings_sync_slot_keys`].
#[uniffi::export]
pub fn settings_sync_profile_slots(
    suffix: String,
    stored_owner: Option<String>,
    account: String,
    kept: bool,
    begun: bool,
) -> ProfileSlotPlan {
    slot_plan(swiftly_vm::profile_slot_plan(
        &suffix,
        stored_owner.as_deref(),
        &account,
        kept,
        begun,
    ))
}

fn slot_plan(plan: swiftly_vm::SlotPlan) -> ProfileSlotPlan {
    ProfileSlotPlan {
        copies: plan
            .copies
            .into_iter()
            .map(|(from, to)| SlotCopy { from, to })
            .collect(),
        moves: plan
            .moves
            .into_iter()
            .map(|m| SlotMove {
                from: m.from,
                to: m.to,
                otherwise: m.otherwise,
            })
            .collect(),
        owner: plan.owner,
        marks: plan.marks,
    }
}

/// An account that is signed in on this device.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SlotAccount {
    /// Its account key, as [`settings_sync_profile_slots`] gets it.
    pub key: String,
    /// The suffix of its server's settings, `|<server>`.
    pub suffix: String,
}

/// The settings of one group and the signed-in accounts they belong to.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct InheritGroup {
    /// Empty for the device-wide settings, else `|<server>`.
    pub suffix: String,
    /// Its accounts, the one that holds the slots of an old version first.
    pub accounts: Vec<String>,
}

/// The groups to settle at the start of the app, before the first [`settings_sync_profile_slots`]. `active` is the account in
/// front. For each one whose `kept` key ([`settings_sync_slot_keys`]) holds nothing, carry out [`settings_sync_inherit_plan`].
#[uniffi::export]
pub fn settings_sync_inherit_groups(
    active: String,
    accounts: Vec<SlotAccount>,
) -> Vec<InheritGroup> {
    let accounts: Vec<swiftly_vm::SlotAccount> = accounts
        .into_iter()
        .map(|a| swiftly_vm::SlotAccount {
            key: a.key,
            suffix: a.suffix,
        })
        .collect();
    swiftly_vm::inherit_groups(&active, &accounts)
        .into_iter()
        .map(|g| InheritGroup {
            suffix: g.suffix,
            accounts: g.accounts,
        })
        .collect()
}

/// The first start after an update, for one group: every signed-in profile gets a copy of what applied to all of them until
/// then. **A copy is left out when its `to` holds a value already.** `stored_owner` is what the store holds under `owner`.
#[uniffi::export]
pub fn settings_sync_inherit_plan(
    suffix: String,
    stored_owner: Option<String>,
    accounts: Vec<String>,
) -> ProfileSlotPlan {
    slot_plan(swiftly_vm::inherit_plan(
        &suffix,
        stored_owner.as_deref(),
        &accounts,
    ))
}

/// The synced settings of one account.
#[derive(uniffi::Object)]
pub struct SettingsSyncModel {
    core: swiftly_vm::SettingsSyncCore<CoreTransport>,
    transport: CoreTransport,
    base: String,
    user_id: String,
    headers: Vec<(String, String)>,
}

impl SettingsSyncModel {
    async fn run_once(
        &self,
        local: Vec<SyncSetting>,
        local_changed: Option<f64>,
        other_account: bool,
        now: f64,
    ) -> SettingsSyncOutcome {
        let Some(get) = self.request(Method::Get, None) else {
            return SettingsSyncOutcome::Unreachable;
        };
        let copy = match self.transport.send(get).await {
            Ok(a) if a.is_success() => DisplayPreferencesCopy::from_body(&a.body),
            _ => None,
        };
        let Some(copy) = copy else {
            return SettingsSyncOutcome::Unreachable;
        };
        let remote = SettingsSync::remote(&copy.custom_prefs());
        match SettingsSync::decide(&remote, local_changed, other_account) {
            Decision::Nothing => SettingsSyncOutcome::Nothing,
            Decision::Apply => SettingsSyncOutcome::Apply {
                values: remote
                    .values
                    .iter()
                    .map(|(name, v)| SyncSetting {
                        name: name.clone(),
                        value: v.encoded(),
                    })
                    .collect(),
                changed: remote.changed.unwrap_or(now),
            },
            Decision::Push => {
                let values: BTreeMap<String, Value> = local
                    .iter()
                    .filter_map(|s| {
                        let entry = SettingsSync::ENTRIES.iter().find(|e| e.name == s.name)?;
                        Some((s.name.clone(), Value::decode(&s.value, entry.kind)?))
                    })
                    .collect();
                let changed = SettingsSync::change_time(now, remote.changed);
                let body = copy.merged(&SettingsSync::fields(&values, changed));
                let Some(post) = self.request(Method::Post, Some(body)) else {
                    return SettingsSyncOutcome::Unreachable;
                };
                let answer = self.transport.send(post).await;
                match answer.and_then(|a| a.of_server(Method::Post, &[])) {
                    Ok(a) if a.is_success() => SettingsSyncOutcome::Pushed { changed },
                    _ => SettingsSyncOutcome::Unreachable,
                }
            }
        }
    }

    pub(crate) fn build(
        transport: CoreTransport,
        host: &Host,
        account: &AccountRef,
    ) -> Result<Arc<Self>, CoreError> {
        let shared = Arc::new(transport.clone());
        let core = swiftly_vm::SettingsSyncCore::new(&shared, host, account)?;
        let client = swiftly_vm::account_client(&shared, host, account)?;
        let headers = vec![
            ("Authorization".into(), client.authorization_header()),
            ("Accept".into(), "application/json".into()),
        ];
        Ok(Arc::new(Self {
            core,
            transport,
            base: account.base_url.trim_end_matches('/').to_owned(),
            user_id: account.user_id.clone(),
            headers,
        }))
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
        OwnHeaders::apply(&mut req);
        if let Some(b) = body {
            req.set_header("Content-Type", "application/json");
            req.body = Some(b);
        }
        Some(req)
    }
}

#[uniffi::export]
impl SettingsSyncModel {
    /// One run. `local` are the current local values by synced name, `local_changed` the time
    /// the local values last changed (`None` = never synced), `other_account` whether the last
    /// sync was for another account, `now` seconds since 1970.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn run(
        &self,
        local: Vec<SyncSetting>,
        local_changed: Option<f64>,
        other_account: bool,
        now: f64,
    ) -> Result<SettingsSyncOutcome, CoreError> {
        Ok(self
            .run_once(local, local_changed, other_account, now)
            .await)
    }

    /// One run that also carries the Seerr connection, like the old Android facade
    /// (`settingsSyncRun`). The connection travels in the same write as the settings when those are pushed, alone
    /// otherwise.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn run_with_seerr(
        &self,
        state: SettingsSyncState,
    ) -> Result<SettingsSyncRound, CoreError> {
        Ok(self
            .round(
                state.local,
                state.local_changed,
                state.remote_seen,
                state.other_account,
                state.now,
                state.seerr,
                state.seerr_changed,
            )
            .await)
    }
}

/// What the Seerr part of a run did.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SeerrSyncOutcome {
    /// Nothing to do.
    Nothing,
    /// Take the server's connection (`access` is the JSON, empty text = disconnected) and
    /// remember `changed` (seconds since 1970) as its change time.
    Adopt { access: String, changed: f64 },
    /// The device's connection was written; remember `changed`.
    Pushed { changed: f64 },
}

/// A run of the settings and the Seerr connection together.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsSyncRound {
    /// The settings part.
    pub settings: SettingsSyncOutcome,
    /// The change time of the server's copy (seconds since 1970, `0` = none), to remember.
    pub remote_changed: f64,
    /// The Seerr part.
    pub seerr: SeerrSyncOutcome,
}

impl SettingsSyncModel {
    #[allow(clippy::too_many_arguments)]
    async fn round(
        &self,
        local: Vec<SyncSetting>,
        local_changed: Option<f64>,
        remote_seen: Option<f64>,
        other_account: bool,
        now: f64,
        seerr: Option<String>,
        seerr_changed: Option<f64>,
    ) -> SettingsSyncRound {
        use swiftly_vm::SeerrOutcome;
        let local: Vec<(String, String)> = local.into_iter().map(|s| (s.name, s.value)).collect();
        let round = self
            .core
            .round(
                &local,
                local_changed,
                remote_seen,
                other_account,
                now,
                seerr.as_deref(),
                seerr_changed,
            )
            .await;
        SettingsSyncRound {
            settings: settings_outcome(round.settings),
            remote_changed: round.remote_changed,
            seerr: match round.seerr {
                SeerrOutcome::Nothing => SeerrSyncOutcome::Nothing,
                SeerrOutcome::Adopt { access, changed } => {
                    SeerrSyncOutcome::Adopt { access, changed }
                }
                SeerrOutcome::Pushed { changed } => SeerrSyncOutcome::Pushed { changed },
            },
        }
    }
}

// MARK: sync state (CORE-PLAN 3.2)

/// Why the sync cannot run at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyncWhyInfo {
    ReadOnlyUser,
    NoCapability,
    CloudOff,
    NoCloud,
}

/// What went wrong in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyncFailInfo {
    Net,
    ReadOnly,
}

/// Where the sync of the active account is (seconds are since 1970).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum SyncStateInfo {
    Off,
    Running { since: f64, failures: u32 },
    Idle { last: Option<f64> },
    Failed { failures: u32, retry_at: f64 },
    Unavailable { why: SyncWhyInfo },
}

/// What happens to the sync.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum SyncEventInfo {
    SwitchOn {
        now: f64,
    },
    SwitchOff,
    Tick {
        now: f64,
    },
    LocalChange {
        now: f64,
    },
    Foreground {
        now: f64,
    },
    Retry {
        now: f64,
    },
    Pulled {
        now: f64,
        first_on_device: bool,
    },
    Pushed {
        now: f64,
    },
    Agreed {
        now: f64,
    },
    Failed {
        now: f64,
        fail: SyncFailInfo,
    },
    Capability {
        available: bool,
        stored_on: bool,
        last: Option<f64>,
    },
    Cloud {
        now_state: crate::stores::CloudAvailabilityInfo,
        stored_on: bool,
        last: Option<f64>,
    },
    AccountSwitched {
        stored_on: bool,
        last: Option<f64>,
    },
}

fn why_in(w: SyncWhyInfo) -> Why {
    match w {
        SyncWhyInfo::ReadOnlyUser => Why::ReadOnlyUser,
        SyncWhyInfo::NoCapability => Why::NoCapability,
        SyncWhyInfo::CloudOff => Why::CloudOff,
        SyncWhyInfo::NoCloud => Why::NoCloud,
    }
}

fn why_out(w: Why) -> SyncWhyInfo {
    match w {
        Why::ReadOnlyUser => SyncWhyInfo::ReadOnlyUser,
        Why::NoCapability => SyncWhyInfo::NoCapability,
        Why::CloudOff => SyncWhyInfo::CloudOff,
        Why::NoCloud => SyncWhyInfo::NoCloud,
    }
}

impl From<SyncStateInfo> for SyncState {
    fn from(s: SyncStateInfo) -> Self {
        match s {
            SyncStateInfo::Off => Self::Off,
            SyncStateInfo::Running { since, failures } => Self::Running { since, failures },
            SyncStateInfo::Idle { last } => Self::Idle { last },
            SyncStateInfo::Failed { failures, retry_at } => Self::Failed { failures, retry_at },
            SyncStateInfo::Unavailable { why } => Self::Unavailable { why: why_in(why) },
        }
    }
}

impl From<SyncState> for SyncStateInfo {
    fn from(s: SyncState) -> Self {
        match s {
            SyncState::Off => Self::Off,
            SyncState::Running { since, failures } => Self::Running { since, failures },
            SyncState::Idle { last } => Self::Idle { last },
            SyncState::Failed { failures, retry_at } => Self::Failed { failures, retry_at },
            SyncState::Unavailable { why } => Self::Unavailable { why: why_out(why) },
        }
    }
}

impl From<SyncEventInfo> for SyncEvent {
    fn from(e: SyncEventInfo) -> Self {
        use crate::stores::CloudAvailabilityInfo as A;
        match e {
            SyncEventInfo::SwitchOn { now } => Self::SwitchOn { now },
            SyncEventInfo::SwitchOff => Self::SwitchOff,
            SyncEventInfo::Tick { now } => Self::Tick { now },
            SyncEventInfo::LocalChange { now } => Self::LocalChange { now },
            SyncEventInfo::Foreground { now } => Self::Foreground { now },
            SyncEventInfo::Retry { now } => Self::Retry { now },
            SyncEventInfo::Pulled {
                now,
                first_on_device,
            } => Self::Pulled {
                now,
                first_on_device,
            },
            SyncEventInfo::Pushed { now } => Self::Pushed { now },
            SyncEventInfo::Agreed { now } => Self::Agreed { now },
            SyncEventInfo::Failed { now, fail } => Self::Failed {
                now,
                fail: match fail {
                    SyncFailInfo::Net => Fail::Net,
                    SyncFailInfo::ReadOnly => Fail::ReadOnly,
                },
            },
            SyncEventInfo::Capability {
                available,
                stored_on,
                last,
            } => Self::Capability {
                available,
                stored_on,
                last,
            },
            SyncEventInfo::Cloud {
                now_state,
                stored_on,
                last,
            } => Self::Cloud {
                now_state: match now_state {
                    A::On => CloudAvailability::On,
                    A::Off => CloudAvailability::Off,
                    A::NoCloud => CloudAvailability::NoCloud,
                },
                stored_on,
                last,
            },
            SyncEventInfo::AccountSwitched { stored_on, last } => {
                Self::AccountSwitched { stored_on, last }
            }
        }
    }
}

/// The one place the sync state changes. Returns the new state and whether the shell shows the toast
/// "Einstellungen von deinem Server geholt".
#[uniffi::export]
pub fn settings_sync_event(state: SyncStateInfo, event: SyncEventInfo) -> SyncReduced {
    let (next, effect) = sync_reduce(state.into(), event.into());
    SyncReduced {
        state: next.into(),
        toast: effect == SyncEffect::ToastFromServer,
    }
}

/// The new sync state and the one thing the shell does besides drawing it.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SyncReduced {
    pub state: SyncStateInfo,
    /// Show "Einstellungen von deinem Server geholt".
    pub toast: bool,
}

// MARK: cloud sync (Plex and other servers that cannot hold the settings)

/// What a cloud run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CloudRanInfo {
    Off,
    Unavailable {
        cloud: crate::stores::CloudAvailabilityInfo,
    },
    Unreachable,
    Applied,
    Pushed,
    Nothing,
}

/// The settings sync of one account over the host's cloud.
#[derive(uniffi::Object)]
pub struct CloudSyncModel {
    sync: swiftly_vm::CloudSync,
}

#[uniffi::export]
impl CloudSyncModel {
    /// The sync of `account_key` (per-server keys carry `suffix`) through `cloud`; values live in `store`.
    #[uniffi::constructor]
    pub fn new(
        cloud: Arc<dyn crate::stores::CloudStore>,
        store: Arc<dyn crate::stores::KeyValueStore>,
        suffix: String,
        account_key: String,
    ) -> Arc<Self> {
        Arc::new(Self {
            sync: swiftly_vm::CloudSync::new(
                Arc::new(crate::stores::CloudAdapter(cloud)),
                Arc::new(crate::settings::TypedStore::new(store)),
                &suffix,
                &account_key,
            ),
        })
    }

    /// One run; `now` is seconds since 1970.
    pub fn run(&self, now: f64) -> CloudRanInfo {
        use swiftly_settings::cloud::CloudState as S;
        use swiftly_vm::CloudRan as R;
        let avail = |s: S| match s {
            S::On => crate::stores::CloudAvailabilityInfo::On,
            S::Off => crate::stores::CloudAvailabilityInfo::Off,
            S::NoCloud => crate::stores::CloudAvailabilityInfo::NoCloud,
        };
        match self.sync.run(now) {
            R::Off => CloudRanInfo::Off,
            R::Unavailable(c) => CloudRanInfo::Unavailable { cloud: avail(c) },
            R::Unreachable => CloudRanInfo::Unreachable,
            R::Applied => CloudRanInfo::Applied,
            R::Pushed => CloudRanInfo::Pushed,
            R::Nothing => CloudRanInfo::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_exported_entries_equal_the_settings_crate_list() {
        use swiftly_settings::sync::{ENTRIES, Kind};
        let got = settings_sync_entries();
        assert_eq!(got.len(), ENTRIES.len());
        for (g, e) in got.iter().zip(ENTRIES.iter()) {
            assert_eq!(g.name, e.name);
            assert_eq!(g.per_server, e.per_server, "{}", e.name);
            let kind = match e.kind {
                Kind::Bool => SyncKind::Bool,
                Kind::Int => SyncKind::Int,
                Kind::Text => SyncKind::Text,
                Kind::List => SyncKind::List,
                Kind::Json => SyncKind::Json,
            };
            assert_eq!(g.kind, kind, "{}", e.name);
        }
    }

    #[test]
    fn a_read_only_account_and_a_server_without_the_capability_have_their_own_cases() {
        use swiftly_vm::SyncOutcome;
        assert_eq!(
            settings_outcome(SyncOutcome::ReadOnly),
            SettingsSyncOutcome::ReadOnly
        );
        assert_eq!(
            settings_outcome(SyncOutcome::NoCapability),
            SettingsSyncOutcome::NoCapability
        );
        assert_eq!(
            settings_outcome(SyncOutcome::Nothing),
            SettingsSyncOutcome::Nothing
        );
    }

    #[test]
    fn the_state_machine_is_the_core_one() {
        let first = settings_sync_event(SyncStateInfo::Off, SyncEventInfo::SwitchOn { now: 10.0 });
        assert!(matches!(first.state, SyncStateInfo::Running { .. }));
        assert!(!first.toast);
        let state = settings_sync_event(
            first.state,
            SyncEventInfo::Failed {
                now: 11.0,
                fail: SyncFailInfo::ReadOnly,
            },
        )
        .state;
        assert_eq!(
            state,
            SyncStateInfo::Unavailable {
                why: SyncWhyInfo::ReadOnlyUser
            }
        );
    }

    use super::*;
    use crate::transport::{HttpClient, HttpFailure, NetRequest, NetResponse};
    use std::sync::Mutex;
    use swiftly_jellyfin::ServerKind;
    use swiftly_l10n::Locale;
    use swiftly_vm::{Spawner, SystemClock};

    struct Spawn;
    impl Spawner for Spawn {
        fn spawn(&self, task: std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>) {
            drop(tokio::spawn(task));
        }
    }
    struct NoStore;
    impl swiftly_library::Store for NoStore {
        fn read(&self, _: &str) -> Option<Vec<u8>> {
            None
        }
        fn write(&self, _: &str, _: &[u8]) {}
        fn remove(&self, _: &str) {}
    }

    /// A server holding one display-preferences document.
    struct Server {
        doc: Mutex<String>,
        posts: Mutex<Vec<String>>,
    }
    #[async_trait::async_trait]
    impl HttpClient for Server {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            assert!(
                r.url
                    .contains("DisplayPreferences/swiftly?userId=u1&client=Swiftly"),
                "{}",
                r.url
            );
            let body = if let Some(raw) = r.body {
                let b = String::from_utf8(raw).unwrap();
                self.posts.lock().unwrap().push(b);
                String::new()
            } else {
                self.doc.lock().unwrap().clone()
            };
            Ok(NetResponse {
                status: 200,
                headers: vec![],
                body: body.into_bytes(),
                url: None,
            })
        }
    }

    fn model(doc: &str) -> (Arc<SettingsSyncModel>, Arc<Server>) {
        let server = Arc::new(Server {
            doc: Mutex::new(doc.into()),
            posts: Mutex::default(),
        });
        let host = Host {
            spawner: Arc::new(Spawn),
            clock: Arc::new(SystemClock),
            store: Arc::new(NoStore),
            locale: Locale::parse("en"),
            device_name: "t".into(),
            client_version: "1".into(),
            zone: swiftly_vm::utc_zone(),
            cache: None,
        };
        let account = AccountRef {
            base_url: "https://s.example".into(),
            user_id: "u1".into(),
            token: "t".into(),
            server_kind: ServerKind::Jellyfin,
            device_id: "d".into(),
            plex_machine_id: None,
            plex_account_token: None,
            plex_is_local: None,
        };
        let t = CoreTransport::new(Arc::clone(&server) as Arc<dyn HttpClient>);
        (
            SettingsSyncModel::build(t, &host, &account).unwrap(),
            server,
        )
    }

    fn local() -> Vec<SyncSetting> {
        vec![
            SyncSetting {
                name: "tonSprache".into(),
                value: "de".into(),
            },
            SyncSetting {
                name: "vorSek".into(),
                value: "30".into(),
            },
        ]
    }

    #[tokio::test]
    async fn an_empty_server_gets_the_local_values_and_keeps_the_rest_of_its_document() {
        let (m, server) = model(r#"{"Id":"x","CustomPrefs":{"other":"keep"}}"#);
        let out = m.run(local(), Some(900.0), false, 1000.0).await.unwrap();
        assert!(matches!(out, SettingsSyncOutcome::Pushed { .. }), "{out:?}");
        let post = server.posts.lock().unwrap()[0].clone();
        assert!(
            post.contains("\"swiftly.tonSprache\":\"de\"")
                && post.contains("\"swiftly.vorSek\":\"30\"")
                && post.contains("\"other\":\"keep\""),
            "{post}"
        );
    }

    #[tokio::test]
    async fn newer_server_values_come_back_older_ones_are_overwritten() {
        let doc = r#"{"CustomPrefs":{"swiftly.tonSprache":"fr","swiftly.changed":"5000000"}}"#;
        let (m, server) = model(doc);
        match m.run(local(), Some(1000.0), false, 9000.0).await.unwrap() {
            SettingsSyncOutcome::Apply { values, changed } => {
                assert_eq!(
                    values,
                    vec![SyncSetting {
                        name: "tonSprache".into(),
                        value: "fr".into()
                    }]
                );
                assert!((changed - 5000.0).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        assert!(server.posts.lock().unwrap().is_empty());
        let out = m.run(local(), Some(6000.0), false, 9000.0).await.unwrap();
        assert!(matches!(out, SettingsSyncOutcome::Pushed { .. }), "{out:?}");
        assert_eq!(
            m.run(local(), Some(5000.0), false, 9000.0).await.unwrap(),
            SettingsSyncOutcome::Nothing
        );
    }

    const ACCESS: &str = r#"{"adresse":"https://seerr.example","keks":"connect.sid=abc"}"#;

    #[tokio::test]
    async fn the_connection_travels_in_the_same_write_as_pushed_settings() {
        let (m, server) = model(r#"{"CustomPrefs":{}}"#);
        let r = m
            .run_with_seerr(SettingsSyncState {
                local: local(),
                local_changed: Some(900.0),
                remote_seen: None,
                other_account: false,
                now: 1000.0,
                seerr: Some(ACCESS.into()),
                seerr_changed: None,
            })
            .await
            .unwrap();
        assert!(
            matches!(r.settings, SettingsSyncOutcome::Pushed { .. }),
            "{r:?}"
        );
        assert_eq!(r.seerr, SeerrSyncOutcome::Pushed { changed: 1000.0 });
        let posts = server.posts.lock().unwrap().clone();
        assert_eq!(posts.len(), 1, "{posts:?}");
        assert!(
            posts[0].contains("swiftly.seerrChanged")
                && posts[0].contains("https://seerr.example")
                && !posts[0].contains("connect.sid=abc")
                && posts[0].contains("swiftly.tonSprache"),
            "{}",
            posts[0]
        );
    }

    #[tokio::test]
    async fn a_newer_server_connection_is_adopted_and_nothing_is_written() {
        let doc = r#"{"CustomPrefs":{"swiftly.seerr":"{\"adresse\":\"https://seerr.example\",\"keks\":\"connect.sid=abc\"}","swiftly.seerrChanged":"9000000","swiftly.tonSprache":"fr","swiftly.changed":"5000000"}}"#;
        let (m, server) = model(doc);
        let r = m
            .run_with_seerr(SettingsSyncState {
                local: local(),
                local_changed: Some(5000.0),
                remote_seen: Some(5000.0),
                other_account: false,
                now: 9999.0,
                seerr: None,
                seerr_changed: Some(1000.0),
            })
            .await
            .unwrap();
        match r.seerr {
            SeerrSyncOutcome::Adopt { access, changed } => {
                assert!(access.contains("connect.sid=abc"), "{access}");
                assert!((changed - 9000.0).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(r.settings, SettingsSyncOutcome::Nothing);
        assert!((r.remote_changed - 5000.0).abs() < 1e-9);
        assert!(server.posts.lock().unwrap().is_empty());
    }

    /// F-577, the way of the Apple apps. Red: `cargo test -p swiftly-uniffi the_device_keeps_its_session` after
    /// `perl -pi -e 's/\.map\(\|a\| a\.keeping_session_of.*//' crates/swiftly-vm/src/settings_sync_run.rs`.
    #[tokio::test]
    async fn the_device_keeps_its_session_when_another_one_signed_in() {
        for (theirs, headers, cookie) in [
            ("https://seerr.example", "", "connect.sid=abc"),
            (
                "https://seerr.example",
                r#",\"koepfe\":[{\"name\":\"X-Gate\",\"wert\":\"made-up\"}]"#,
                "connect.sid=abc",
            ),
            ("https://other.example", "", ""),
        ] {
            let doc = format!(
                r#"{{"CustomPrefs":{{"swiftly.seerr":"{{\"adresse\":\"{theirs}\",\"keks\":\"\"{headers}}}","swiftly.seerrChanged":"9000000"}}}}"#
            );
            let (m, _) = model(&doc);
            let r = m
                .run_with_seerr(SettingsSyncState {
                    local: Vec::new(),
                    local_changed: None,
                    remote_seen: Some(5000.0),
                    other_account: false,
                    now: 9999.0,
                    seerr: Some(ACCESS.into()),
                    seerr_changed: Some(1000.0),
                })
                .await
                .unwrap();
            let SeerrSyncOutcome::Adopt { access, .. } = r.seerr else {
                panic!("{:?}", r.seerr);
            };
            let got: swiftly_seerr::SeerrAccess = serde_json::from_str(&access).unwrap();
            assert_eq!(got.address, theirs);
            assert_eq!(got.cookie, cookie, "{theirs}");
            assert_eq!(got.headers.len(), usize::from(!headers.is_empty()));
        }
    }

    #[tokio::test]
    async fn the_connection_goes_alone_when_the_settings_agree() {
        let doc = r#"{"CustomPrefs":{"swiftly.tonSprache":"de","swiftly.changed":"5000000","swiftly.seerr":"","swiftly.seerrChanged":"1000000"}}"#;
        let (m, server) = model(doc);
        let r = m
            .run_with_seerr(SettingsSyncState {
                local: local(),
                local_changed: Some(5000.0),
                remote_seen: Some(5000.0),
                other_account: false,
                now: 9999.0,
                seerr: Some(ACCESS.into()),
                seerr_changed: Some(2000.0),
            })
            .await
            .unwrap();
        assert_eq!(r.settings, SettingsSyncOutcome::Nothing);
        assert_eq!(r.seerr, SeerrSyncOutcome::Pushed { changed: 2000.0 });
        let posts = server.posts.lock().unwrap().clone();
        assert_eq!(posts.len(), 1);
        assert!(
            posts[0].contains("https://seerr.example")
                && !posts[0].contains("connect.sid=abc")
                && posts[0].contains("\"swiftly.tonSprache\":\"de\""),
            "{}",
            posts[0]
        );
    }
}
