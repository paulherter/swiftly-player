//! Storage the host implements: Keychain and `UserDefaults` on Apple (ARCHITECTURE.md D3,
//! Storage). Trait methods are synchronous and may be called from any thread.

use std::sync::Arc;

use swiftly_library::Store;

/// Why a secret could not be read.
#[derive(Debug, uniffi::Error)]
pub enum SecretError {
    /// The vault failed; the secret may exist.
    Unreadable {
        /// A developer-readable description.
        detail: String,
    },
    /// The vault failed while writing; the old value is unchanged.
    Unwritable {
        /// A developer-readable description.
        detail: String,
    },
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable { detail } => write!(f, "secret store unreadable: {detail}"),
            Self::Unwritable { detail } => write!(f, "secret store unwritable: {detail}"),
        }
    }
}

impl std::error::Error for SecretError {}

impl From<uniffi::UnexpectedUniFFICallbackError> for SecretError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Unreadable { detail: e.reason }
    }
}

/// Secrets (access tokens). Apple: Keychain, service `de.paulherter.swiftly`.
#[uniffi::export(with_foreign)]
pub trait SecretStore: Send + Sync {
    /// The secret under `name`, `None` if there is none. When the vault itself fails (locked
    /// Keychain, Android Keystore error) the host throws [`SecretError::Unreadable`] instead of
    /// answering `None`: "unreadable" must never look like "no accounts".
    fn get(&self, name: String) -> Result<Option<String>, SecretError>;
    /// Stores (replaces) a secret. A vault that fails (Keystore error) throws
    /// [`SecretError::Unwritable`] instead of crashing the core; the old value then stays.
    fn set(&self, name: String, value: String) -> Result<(), SecretError>;
    /// Removes a secret; a missing one is fine. A vault that fails throws [`SecretError::Unwritable`]: the secret is still
    /// there, and a sign-out must not look done.
    fn remove(&self, name: String) -> Result<(), SecretError>;
}

/// Small values by key, as bytes. Apple: `UserDefaults`. The home page snapshot lives here,
/// one value per account.
#[uniffi::export(with_foreign)]
pub trait KeyValueStore: Send + Sync {
    /// The bytes under `key`, `None` if never set.
    fn get(&self, key: String) -> Option<Vec<u8>>;
    /// Stores (replaces) the bytes under `key`.
    fn set(&self, key: String, value: Vec<u8>);
    /// Removes `key`; a missing one is fine.
    fn remove(&self, key: String);
}

/// The host's key-value store as the named blobs `swiftly-library` persists.
pub(crate) struct Blobs(pub(crate) Arc<dyn KeyValueStore>);

impl Store for Blobs {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.0.get(name.to_owned())
    }
    fn write(&self, name: &str, data: &[u8]) {
        self.0.set(name.to_owned(), data.to_vec());
    }
    fn remove(&self, name: &str) {
        self.0.remove(name.to_owned());
    }
}

/// What the cloud of a device can do right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CloudAvailabilityInfo {
    /// Usable.
    On,
    /// The user switched it off in the system settings.
    Off,
    /// This device has none.
    NoCloud,
}

/// The settings as the cloud holds them: the `swiftly.*` fields as text, exactly the `CustomPrefs` of the display preferences.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct CloudBlobInfo {
    /// Field name to text.
    pub fields: std::collections::HashMap<String, String>,
}

/// The cloud copy of the settings for servers that cannot hold them (Plex): iCloud key-value store on Apple, the app
/// folder of Google Drive on Android. Methods are synchronous and may be called from any thread.
#[uniffi::export(with_foreign)]
pub trait CloudStore: Send + Sync {
    /// The blob in the cloud, `None` when nothing was written yet.
    fn read(&self) -> Option<CloudBlobInfo>;
    /// Writes the blob; `false` when it did not arrive.
    fn write(&self, blob: CloudBlobInfo) -> bool;
    /// Whether the cloud can be used.
    fn available(&self) -> CloudAvailabilityInfo;
    /// The id of the cloud's account (Plex account id).
    fn account_id(&self) -> Option<String>;
}

/// The host's cloud as the core's [`swiftly_settings::cloud::CloudStore`].
pub(crate) struct CloudAdapter(pub(crate) Arc<dyn CloudStore>);

impl swiftly_settings::cloud::CloudStore for CloudAdapter {
    fn read(&self) -> Option<swiftly_settings::cloud::CloudBlob> {
        self.0.read().map(|b| swiftly_settings::cloud::CloudBlob {
            fields: b.fields.into_iter().collect(),
        })
    }
    fn write(&self, blob: &swiftly_settings::cloud::CloudBlob) -> bool {
        self.0.write(CloudBlobInfo {
            fields: blob.fields.clone().into_iter().collect(),
        })
    }
    fn available(&self) -> swiftly_settings::cloud::CloudState {
        use swiftly_settings::cloud::CloudState as S;
        match self.0.available() {
            CloudAvailabilityInfo::On => S::On,
            CloudAvailabilityInfo::Off => S::Off,
            CloudAvailabilityInfo::NoCloud => S::NoCloud,
        }
    }
    fn account_id(&self) -> Option<String> {
        self.0.account_id()
    }
}
