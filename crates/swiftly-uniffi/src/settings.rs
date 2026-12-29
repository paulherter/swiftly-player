//! The exported settings view model (`swiftly_vm::SettingsVm`). The values live in the host's
//! key-value store (typed values are packed as bytes, see `TypedStore`); the effects the vm
//! raises are queued for the host (`take_effects`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use swiftly_l10n::Locale;
use swiftly_settings::{KeyValueStore as TypedKv, StoreError, Value};
use swiftly_vm::{
    Capabilities, Change, Confirm, Platform as VmPlatform, Rejected, RowControl, SettingsContext,
    SettingsEffect, SettingsIntent as VmIntent,
};

use crate::error::CoreError;
use crate::stores::KeyValueStore;
pub(crate) use crate::typed_store::TypedStore;

/// A stored setting value as the host (`UserDefaults`) holds it.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum SettingValue {
    Bool { value: bool },
    Int { value: i64 },
    Double { value: f64 },
    Text { value: String },
    Data { value: Vec<u8> },
    List { value: Vec<String> },
    Map { value: HashMap<String, String> },
}

/// Typed settings the host stores natively. Apple: `UserDefaults` (standard or the app-group
/// suite), the same keys and types the `@AppStorage` screens use, so core and screens share values.
#[uniffi::export(with_foreign)]
pub trait SettingsStore: Send + Sync {
    fn get(&self, key: String) -> Option<SettingValue>;
    fn set(&self, key: String, value: SettingValue);
    fn remove(&self, key: String);
    /// Every key the host holds (the vm lists them for settings sync).
    fn keys(&self) -> Vec<String>;
}

impl From<SettingValue> for Value {
    fn from(v: SettingValue) -> Self {
        match v {
            SettingValue::Bool { value } => Self::Bool(value),
            SettingValue::Int { value } => Self::Int(value),
            SettingValue::Double { value } => Self::Double(value),
            SettingValue::Text { value } => Self::Str(value),
            SettingValue::Data { value } => Self::Data(value),
            SettingValue::List { value } => Self::StrList(value),
            SettingValue::Map { value } => Self::StrMap(value.into_iter().collect()),
        }
    }
}

impl From<&Value> for SettingValue {
    fn from(v: &Value) -> Self {
        match v {
            Value::Bool(value) => Self::Bool { value: *value },
            Value::Int(value) => Self::Int { value: *value },
            Value::Double(value) => Self::Double { value: *value },
            Value::Str(value) => Self::Text {
                value: value.clone(),
            },
            Value::Data(value) => Self::Data {
                value: value.clone(),
            },
            Value::StrList(value) => Self::List {
                value: value.clone(),
            },
            Value::StrMap(value) => Self::Map {
                value: value.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            },
        }
    }
}

/// What the vm reads and writes: the byte store (packed) or the host's typed store.
pub(crate) enum Backing {
    Packed(TypedStore),
    Native(Arc<dyn SettingsStore>),
}

impl TypedKv for Backing {
    fn get(&self, key: &str) -> Option<Value> {
        match self {
            Self::Packed(s) => s.get(key),
            Self::Native(s) => s.get(key.to_owned()).map(Value::from),
        }
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        match self {
            Self::Packed(s) => s.set(key, value),
            Self::Native(s) => {
                if matches!(value, Value::Double(d) if !d.is_finite()) {
                    return Err(StoreError::Unsupported(format!(
                        "{key}: not a finite number"
                    )));
                }
                s.set(key.to_owned(), SettingValue::from(&value));
                Ok(())
            }
        }
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        match self {
            Self::Packed(s) => s.remove(key),
            Self::Native(s) => {
                s.remove(key.to_owned());
                Ok(())
            }
        }
    }
    fn keys(&self) -> Vec<String> {
        match self {
            Self::Packed(s) => s.keys(),
            Self::Native(s) => s.keys(),
        }
    }
}

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPlatform {
    Phone,
    Tablet,
    Desktop,
    Tv,
}

/// What the host knows that the store does not; send a new one whenever it changes.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SettingsFacts {
    pub platform: SettingsPlatform,
    pub seerr: bool,
    pub settings_sync: bool,
    pub downloads: bool,
    pub server: String,
    /// Name and version of the connected server, when known.
    pub server_name: Option<String>,
    pub server_version: Option<String>,
    pub can_convert: bool,
    pub watchers_plugin: bool,
    pub landscape_lock_possible: bool,
    pub seerr_connected: bool,
    pub own_headers: u32,
    pub subtitle_look_summary: String,
    pub stored_downloads: u32,
    pub stored_bytes: i64,
    pub account_next_auto: Option<bool>,
    /// The account's libraries (id, name, collection type), for the libraries page.
    pub libraries: Vec<SettingsLibrary>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct SettingsLibrary {
    pub id: String,
    pub name: String,
    /// The server's collection type (`movies`, `tvshows`, `mixed`, ...).
    pub kind: String,
}

/// One switch of the libraries page.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct SettingsLibraryRow {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub enabled: bool,
}

/// A group of the libraries page; `kind` is `movies`, `tvshows` or `mixed`.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct SettingsLibrarySection {
    pub kind: String,
    pub rows: Vec<SettingsLibraryRow>,
}

impl From<SettingsFacts> for SettingsContext {
    fn from(f: SettingsFacts) -> Self {
        Self {
            platform: match f.platform {
                SettingsPlatform::Phone => VmPlatform::Phone,
                SettingsPlatform::Tablet => VmPlatform::Tablet,
                SettingsPlatform::Desktop => VmPlatform::Desktop,
                SettingsPlatform::Tv => VmPlatform::Tv,
            },
            capabilities: Capabilities {
                seerr: f.seerr,
                settings_sync: f.settings_sync,
                downloads: f.downloads,
            },
            server: f.server,
            server_name: f.server_name,
            server_version: f.server_version,
            can_convert: f.can_convert,
            watchers_plugin: f.watchers_plugin,
            landscape_lock_possible: f.landscape_lock_possible,
            seerr_connected: f.seerr_connected,
            own_headers: f.own_headers as usize,
            subtitle_look_summary: f.subtitle_look_summary,
            stored_downloads: f.stored_downloads as usize,
            stored_bytes: f.stored_bytes,
            account_next_auto: f.account_next_auto,
            // Apple (AVPlayer window) and Android (Media3 load control) read the buffer level.
            buffer_level_honoured: true,
            // Only the Android apps have ever offered the third level.
            very_bad_buffer_offered: cfg!(target_os = "android"),
            title_logo_honoured: true,
            libraries: f
                .libraries
                .into_iter()
                .map(|l| swiftly_model::Item {
                    id: l.id,
                    name: l.name,
                    collection_type: Some(l.kind),
                    ..swiftly_model::Item::default()
                })
                .collect(),
            ..Self::default()
        }
    }
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct SettingsOption {
    pub value: String,
    pub label: String,
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum SettingsControl {
    Switch {
        on: bool,
    },
    Choice {
        selected: String,
        shown: String,
        options: Vec<SettingsOption>,
    },
    Info {
        value: String,
    },
    Link {
        value: Option<String>,
    },
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SettingsRow {
    pub key: String,
    pub title_key: String,
    pub title: String,
    pub under: Option<String>,
    pub control: SettingsControl,
    pub enabled: bool,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SettingsSection {
    pub title_key: String,
    pub title: String,
    pub rows: Vec<SettingsRow>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SettingsSections {
    pub version: u64,
    pub sections: Vec<SettingsSection>,
}

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsConfirm {
    DisableDownloads,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct SettingsStatus {
    pub version: u64,
    pub confirm: Option<SettingsConfirm>,
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum SettingsIntent {
    SetSwitch {
        key: String,
        on: bool,
    },
    SetChoice {
        key: String,
        value: String,
    },
    ConfirmDisableDownloads {
        delete: bool,
    },
    CancelConfirm,
    Facts {
        facts: SettingsFacts,
    },
    Reload,
    SetLibrary {
        id: String,
        on: bool,
    },
    /// "Alle aus" / "Alle ein" of a group (`movies`, `tvshows`, `mixed`).
    SetLibraryGroup {
        kind: String,
        on: bool,
    },
    /// A row of the tree that runs something (`Action` rows).
    Action {
        key: String,
    },
    /// The answer to a question of the tree.
    Confirm {
        kind: swiftly_vm::settings_tree::ConfirmKind,
        yes: bool,
    },
    ResetHome,
    CheckServer,
    /// The answer to the `CheckServer` effect.
    ServerChecked {
        reachable: bool,
        name: Option<String>,
        version: Option<String>,
    },
    /// Move a Home row up (-1) or down (+1).
    MoveRow {
        key: String,
        delta: i32,
    },
    /// Edit the Home rows or genres: add, remove, move, drop.
    Home {
        edit: SettingsHomeEdit,
    },
}

/// An edit of the Home rows (`SettingsIntent::Home`); ids are the row ids of the `Reorder` control
/// (`StartRail` raw values or `library:<id>`).
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum SettingsHomeEdit {
    /// Move a row up (-1) or down (+1) among the shown ones.
    Shift { id: String, delta: i32 },
    /// Drop a row onto another (the dragged one takes its place).
    Drop { source: String, onto: String },
    /// Add a library or collection as a row.
    AddLibrary {
        id: String,
        name: String,
        collection: bool,
    },
    /// Remove a chosen library or collection by its server id.
    RemoveLibrary { id: String },
    /// Add a genre row.
    AddGenre { name: String },
    /// Remove a genre row.
    RemoveGenre { name: String },
    /// Drop a genre onto another.
    DropGenre { source: String, onto: String },
}

impl From<SettingsHomeEdit> for swiftly_vm::HomeEdit {
    fn from(e: SettingsHomeEdit) -> Self {
        match e {
            SettingsHomeEdit::Shift { id, delta } => Self::Shift { id, delta },
            SettingsHomeEdit::Drop { source, onto } => Self::Drop { source, onto },
            SettingsHomeEdit::AddLibrary {
                id,
                name,
                collection,
            } => Self::AddLibrary(swiftly_library::start_libraries::StartLibrary::new(
                &id, &name, collection,
            )),
            SettingsHomeEdit::RemoveLibrary { id } => Self::RemoveLibrary(id),
            SettingsHomeEdit::AddGenre { name } => Self::AddGenre(name),
            SettingsHomeEdit::RemoveGenre { name } => Self::RemoveGenre(name),
            SettingsHomeEdit::DropGenre { source, onto } => Self::DropGenre { source, onto },
        }
    }
}

/// What the host must do after a change.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum SettingsEffectOut {
    Changed {
        key: String,
        synced: bool,
    },
    DownloadsSwitched {
        on: bool,
    },
    DeleteDownloads,
    /// Sign the active account out (server logout, clear locally). Settings stay.
    SignOut,
    /// Remove the account the confirmed row belongs to. Settings stay.
    RemoveAccount,
    /// Disconnect Seerr (logout, drop the session). The tree already shows it as not connected.
    DisconnectSeerr,
    /// Ask the server and answer with `SettingsIntent::ServerChecked`.
    CheckServer,
}

/// Bit of `Change.parts`: the sections.
#[uniffi::export]
pub fn part_settings_sections() -> u32 {
    swiftly_vm::settings_part::SECTIONS
}

/// Bit of `Change.parts`: the pending question.
#[uniffi::export]
pub fn part_settings_status() -> u32 {
    swiftly_vm::settings_part::STATUS
}

type Effects = Arc<Mutex<Vec<SettingsEffectOut>>>;

#[derive(uniffi::Object)]
pub struct SettingsVm {
    pub(crate) vm: swiftly_vm::SettingsVm<Backing>,
    effects: Effects,
}

impl SettingsVm {
    pub(crate) fn new(kv: Arc<dyn KeyValueStore>, locale: &str, facts: SettingsFacts) -> Arc<Self> {
        Self::with_backing(Backing::Packed(TypedStore::new(kv)), locale, facts)
    }

    pub(crate) fn native(
        store: Arc<dyn SettingsStore>,
        locale: &str,
        facts: SettingsFacts,
    ) -> Arc<Self> {
        // What the start does (`apply_stored_settings`), repeated here for a host that never called it; idempotent.
        crate::rules::apply_stored_on(Backing::Native(Arc::clone(&store)));
        Self::with_backing(Backing::Native(store), locale, facts)
    }

    fn with_backing(backing: Backing, locale: &str, facts: SettingsFacts) -> Arc<Self> {
        let effects: Effects = Arc::default();
        let sink = Arc::clone(&effects);
        let vm = swiftly_vm::SettingsVm::new(
            backing,
            Locale::parse(locale),
            facts.into(),
            move |effect| {
                sink.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(match effect {
                        SettingsEffect::Changed { key, synced } => {
                            SettingsEffectOut::Changed { key, synced }
                        }
                        SettingsEffect::DownloadsSwitched { on } => {
                            SettingsEffectOut::DownloadsSwitched { on }
                        }
                        SettingsEffect::DeleteDownloads => SettingsEffectOut::DeleteDownloads,
                        SettingsEffect::SignOut => SettingsEffectOut::SignOut,
                        SettingsEffect::RemoveAccount => SettingsEffectOut::RemoveAccount,
                        SettingsEffect::DisconnectSeerr => SettingsEffectOut::DisconnectSeerr,
                        SettingsEffect::CheckServer => SettingsEffectOut::CheckServer,
                    });
            },
        );
        Arc::new(Self { vm, effects })
    }
}

#[uniffi::export]
impl SettingsVm {
    pub fn version(&self) -> u64 {
        self.vm.version()
    }

    pub fn sections(&self) -> SettingsSections {
        let part = self.vm.sections();
        SettingsSections {
            version: part.version,
            sections: part
                .sections
                .iter()
                .map(|s| SettingsSection {
                    title_key: s.title_key.to_owned(),
                    title: s.title.clone(),
                    rows: s
                        .rows
                        .iter()
                        .map(|r| SettingsRow {
                            key: r.key.to_owned(),
                            title_key: r.title_key.to_owned(),
                            title: r.title.clone(),
                            under: r.under.clone(),
                            enabled: r.enabled,
                            control: match &r.control {
                                RowControl::Switch { on } => SettingsControl::Switch { on: *on },
                                RowControl::Choice {
                                    selected,
                                    shown,
                                    options,
                                } => SettingsControl::Choice {
                                    selected: selected.clone(),
                                    shown: shown.clone(),
                                    options: options
                                        .iter()
                                        .map(|o| SettingsOption {
                                            value: o.value.clone(),
                                            label: o.label.clone(),
                                        })
                                        .collect(),
                                },
                                RowControl::Info { value } => SettingsControl::Info {
                                    value: value.clone(),
                                },
                                RowControl::Link { value } => SettingsControl::Link {
                                    value: value.clone(),
                                },
                            },
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// The names of the chosen libraries and collections as the Home page resolved them (the store keeps only ids), for
    /// the rows of Settings > Startseite; without a name a row is not listed. The same call as on `HomeVm`.
    pub fn set_start_libraries(&self, choice: Vec<crate::home::HomeLibraryChoice>) {
        self.vm.set_start_libraries(
            choice
                .into_iter()
                .map(|c| swiftly_library::StartLibrary::new(&c.id, &c.name, c.collection))
                .collect(),
        );
    }

    /// The libraries page: groups of switches (empty when there are fewer than two libraries to switch).
    pub fn library_toggles(&self) -> Vec<SettingsLibrarySection> {
        self.vm
            .library_toggles()
            .into_iter()
            .map(|s| SettingsLibrarySection {
                kind: match s.kind {
                    swiftly_library::ScopeKind::Movies => "movies",
                    swiftly_library::ScopeKind::Shows => "tvshows",
                    swiftly_library::ScopeKind::Mixed => "mixed",
                }
                .to_owned(),
                rows: s
                    .rows
                    .into_iter()
                    .map(|r| SettingsLibraryRow {
                        id: r.id,
                        name: r.name,
                        on: r.on,
                        enabled: r.enabled,
                    })
                    .collect(),
            })
            .collect()
    }

    pub fn status(&self) -> SettingsStatus {
        let part = self.vm.status();
        SettingsStatus {
            version: part.version,
            confirm: part
                .confirm
                .map(|Confirm::DisableDownloads| SettingsConfirm::DisableDownloads),
        }
    }

    /// An intent. A refused one (unknown, hidden or dimmed row, value not offered) throws and
    /// changes nothing.
    pub fn send(&self, intent: SettingsIntent) -> Result<(), CoreError> {
        let intent = match intent {
            SettingsIntent::SetSwitch { key, on } => VmIntent::SetSwitch { key, on },
            SettingsIntent::SetChoice { key, value } => VmIntent::SetChoice { key, value },
            SettingsIntent::ConfirmDisableDownloads { delete } => {
                VmIntent::ConfirmDisableDownloads { delete }
            }
            SettingsIntent::CancelConfirm => VmIntent::CancelConfirm,
            SettingsIntent::Facts { facts } => VmIntent::Context(Box::new(facts.into())),
            SettingsIntent::Reload => VmIntent::Reload,
            SettingsIntent::Action { key } => VmIntent::Action { key },
            SettingsIntent::Confirm { kind, yes } => VmIntent::Confirm { kind, yes },
            SettingsIntent::ResetHome => VmIntent::ResetHome,
            SettingsIntent::CheckServer => VmIntent::CheckServer,
            SettingsIntent::ServerChecked {
                reachable,
                name,
                version,
            } => VmIntent::ServerChecked {
                reachable,
                name,
                version,
            },
            SettingsIntent::MoveRow { key, delta } => VmIntent::MoveRow { key, delta },
            SettingsIntent::Home { edit } => VmIntent::Home(edit.into()),
            SettingsIntent::SetLibrary { id, on } => VmIntent::SetLibrary { id, on },
            SettingsIntent::SetLibraryGroup { kind, on } => VmIntent::SetLibraryGroup {
                kind: match kind.as_str() {
                    "tvshows" => swiftly_library::ScopeKind::Shows,
                    "mixed" => swiftly_library::ScopeKind::Mixed,
                    _ => swiftly_library::ScopeKind::Movies,
                },
                on,
            },
        };
        self.vm.send(intent).map_err(|rejected| CoreError::Failed {
            message: match rejected {
                Rejected::UnknownKey => "unknown setting".to_owned(),
                Rejected::NotAllowed => "setting not allowed".to_owned(),
                Rejected::InvalidValue => "invalid value".to_owned(),
                Rejected::Store(m) => m,
            },
        })
    }

    /// What the host must do; empties the list.
    pub fn take_effects(&self) -> Vec<SettingsEffectOut> {
        std::mem::take(&mut self.effects.lock().unwrap_or_else(PoisonError::into_inner))
    }

    #[uniffi::method(async_runtime = "tokio")]
    pub async fn changed(&self, seen: u64) -> Result<Change, CoreError> {
        Ok(self.vm.changed(seen).await)
    }
}

/// The off list that counts for the account's libraries: empty when it would switch off every library there is (the
/// app is never empty), else the ids of the libraries that are off. Hosts pass this to the screens, never their own copy.
#[uniffi::export]
pub fn effective_libraries_off(libraries: Vec<SettingsLibrary>, off: Vec<String>) -> Vec<String> {
    let views: Vec<swiftly_model::Item> = libraries
        .into_iter()
        .map(|l| swiftly_model::Item {
            id: l.id,
            name: l.name,
            collection_type: Some(l.kind),
            ..swiftly_model::Item::default()
        })
        .collect();
    swiftly_library::LibraryScope::effective_off(&views, &off)
}
