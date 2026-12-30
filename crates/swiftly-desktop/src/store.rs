//! Where the real app keeps its data: secrets (Keychain / Credential Manager, else a 0600 file), settings and small
//! caches as files in the platform config and cache directories.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use swiftly_accounts::{SecretRead, SecretStore};
use swiftly_library::{KeyValue, Store};

/// A directory set by a test in this process (see [`set_config_dir_override`]); it wins over the environment.
static CONFIG_DIR_OVERRIDE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Held while a test sets the override and opens its core, so two tests of one process cannot swap the directory
/// between the two steps.
static OVERRIDE_OPEN: Mutex<()> = Mutex::new(());

/// Points [`config_dir`] at `dir` for the rest of this process (tests that open several cores with their own device
/// ids; changing the environment of a running process is not safe, so they pass the directory here instead).
/// Like `SWIFTLY_CONFIG_DIR` it also turns the system vault off: the secrets go to a file in `dir`.
pub fn set_config_dir_override(dir: &Path) {
    if let Ok(mut slot) = CONFIG_DIR_OVERRIDE.lock() {
        *slot = Some(dir.to_path_buf());
    }
}

/// Sets the override to `dir` and runs `open` (a core that reads the directory while it opens), as one step against
/// other tests of the process doing the same.
pub fn open_in_config_dir<T>(dir: &Path, open: impl FnOnce() -> T) -> T {
    let _one_at_a_time = OVERRIDE_OPEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    set_config_dir_override(dir);
    open()
}

/// Whether a test or the environment chose the config directory (`SWIFTLY_CONFIG_DIR` or the override): the secrets
/// then live in a file there, never in the system vault.
pub(crate) fn config_dir_is_chosen() -> bool {
    CONFIG_DIR_OVERRIDE.lock().is_ok_and(|slot| slot.is_some())
        || std::env::var_os("SWIFTLY_CONFIG_DIR").is_some()
}

/// The directory with the settings: the one a test, `SWIFTLY_CONFIG_DIR` or [`crate::own_dir::choose_for_a_person`] chose,
/// else the profile of the person. A test or a check run that chose none is stopped here (see [`crate::own_dir`]).
pub fn config_dir() -> PathBuf {
    let chosen = CONFIG_DIR_OVERRIDE
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .or_else(|| std::env::var_os("SWIFTLY_CONFIG_DIR").map(PathBuf::from));
    crate::own_dir::allowed(chosen, profile_dir)
}

/// The profile of the person at this computer.
fn profile_dir() -> PathBuf {
    profile_place(if cfg!(any(target_os = "macos", windows)) {
        "Swiftly"
    } else {
        "swiftly"
    })
}

/// The folder of the app somebody built and started without choosing one: beside the profile, never inside it.
pub fn developer_dir() -> PathBuf {
    profile_place("swiftly-dev")
}

/// The folder `name` where this system keeps the settings of a person's apps.
fn profile_place(name: &str) -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support").join(name)
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or(home)
            .join(name)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join(name)
    }
}

/// The directory with the disposable files.
pub fn cache_dir() -> PathBuf {
    match std::env::var_os("SWIFTLY_CACHE_DIR") {
        Some(d) => crate::own_dir::allowed(Some(PathBuf::from(d)), profile_dir),
        None => config_dir().join("cache"),
    }
}

/// Saves a setting. A failed write is logged (`crash::note_error`) instead of dropped; the value stays in memory for this
/// session either way (the store keeps it before it writes). `true` when it reached the disk.
pub fn set_logged<S: swiftly_settings::KeyValueStore + ?Sized>(
    store: &S,
    key: &str,
    value: swiftly_settings::Value,
) -> bool {
    set_logged_with(store, key, value, &mut |what, msg| {
        crate::crash::note_error(what, msg)
    })
}

/// [`set_logged`] with the log sink given (tests).
pub fn set_logged_with<S: swiftly_settings::KeyValueStore + ?Sized>(
    store: &S,
    key: &str,
    value: swiftly_settings::Value,
    log: &mut dyn FnMut(&str, &str),
) -> bool {
    match store.set(key, value) {
        Ok(()) => true,
        Err(e) => {
            log("settings write failed", &format!("{key}: {e:?}"));
            false
        }
    }
}

/// Logs a setting that `result` says was not written; `true` when it was.
pub fn logged(key: &str, result: Result<(), swiftly_settings::StoreError>) -> bool {
    if let Err(e) = &result {
        crate::crash::note_error("settings write failed", &format!("{key}: {e:?}"));
    }
    result.is_ok()
}

/// What a page says instead of a success when the settings file could not be written (`full`: the disk is full).
pub fn not_saved_text(full: bool) -> &'static str {
    if full {
        swiftly_l10n::tr("Nicht genug Speicherplatz.")
    } else {
        swiftly_l10n::tr("Das hat nicht geklappt. Versuch es später noch mal.")
    }
}

/// Marks a secrets file whose content is encrypted for the current Windows user (DPAPI).
const DPAPI_MAGIC: &[u8] = b"SWIFTLY-DPAPI1\n";

/// The bytes to write for the secrets file: on Windows encrypted with DPAPI for the current user (the file is then
/// unreadable for other users and other machines); elsewhere, or when DPAPI fails, the plain JSON.
fn seal_secrets(json: &[u8]) -> Vec<u8> {
    #[cfg(windows)]
    if let Some(enc) = dpapi::protect(json) {
        let mut out = DPAPI_MAGIC.to_vec();
        out.extend_from_slice(&enc);
        return out;
    }
    json.to_vec()
}

/// The JSON inside a secrets file: decrypts a DPAPI file, passes a plain (older) file through. `None` when the file
/// is encrypted and cannot be decrypted here.
fn open_secrets(bytes: &[u8]) -> Option<Vec<u8>> {
    match bytes.strip_prefix(DPAPI_MAGIC) {
        None => Some(bytes.to_vec()),
        #[cfg(windows)]
        Some(enc) => dpapi::unprotect(enc),
        #[cfg(not(windows))]
        Some(_) => None,
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData,
    };

    fn run(
        data: &[u8],
        f: unsafe fn(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> i32,
    ) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(data.len()).ok()?,
            pbData: data.as_ptr().cast_mut(),
        };
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: `input` points at `data` for the call; `out` is filled by the API and freed with LocalFree below.
        let ok = unsafe { f(&input, &mut out) };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        // SAFETY: the API returned `cbData` bytes at `pbData`.
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        // SAFETY: `pbData` was allocated by the API (LocalAlloc) and is freed exactly once; `v` is a copy.
        unsafe { LocalFree(out.pbData.cast()) };
        Some(v)
    }

    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: `run` passes pointers that are valid for the call; the optional arguments are null as the API allows.
        run(data, |i, o| unsafe {
            CryptProtectData(
                i,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                o,
            )
        })
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: as in `protect`: valid blob pointers from `run`, optional arguments null.
        run(data, |i, o| unsafe {
            CryptUnprotectData(
                i,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                o,
            )
        })
    }
}

/// Secrets in a JSON file readable by the user only. The place where no system vault is wired (Linux today), and what a
/// vault would not take; encrypted with DPAPI on Windows, plain JSON (mode 0600) elsewhere.
///
/// A file that is there but cannot be read (a disk error, a lock of another program) is not an empty one: its entries are
/// [`SecretRead::Unreadable`], it is never written over, and it is tried again with every use. Changes made meanwhile wait
/// in `<file>.waiting` and join it as soon as it can be read, also after a restart.
///
/// A write that fails (a full disk) leaves the file as it was; the change counts for this run, is logged, and is tried again
/// with the next change and with [`SecretStore::flush`], which says whether it is safe.
pub struct FileSecrets {
    path: PathBuf,
    content: Mutex<Content>,
    writer: swiftly_atomic::LatestWriter,
}

/// What [`FileSecrets`] knows.
struct Content {
    map: BTreeMap<String, String>,
    /// `map` is what the file holds; otherwise only `waiting` is known.
    known: bool,
    /// Changes that did not reach the file (`None`: removed).
    waiting: BTreeMap<String, Option<String>>,
    /// The file of the waiting changes was read, so it may be written.
    waiting_known: bool,
    /// The file of the waiting changes is to be deleted once their file is written.
    waiting_left: bool,
    /// Changes of this store on their way to the file, each with the ticket of its write.
    under_way: BTreeMap<String, (u64, Option<String>)>,
}

/// Logs a secrets file that could not be written (never a name or a value of a secret).
fn note_unwritten(e: &std::io::Error) {
    crate::crash::note_error(
        "secrets write failed",
        &format!("{e}; kept for this run, the file stays as it was"),
    );
}

/// Puts changes that did not reach their file over its content.
fn join(map: &mut BTreeMap<String, String>, changes: BTreeMap<String, Option<String>>) {
    for (name, value) in changes {
        match value {
            Some(value) => map.insert(name, value),
            None => map.remove(&name),
        };
    }
}

/// Reads a secrets file. `None`: it is there but cannot be read now. A damaged one is kept aside, because the next write
/// must not replace the only copy; then it counts as empty.
fn read_secrets<T: serde::de::DeserializeOwned>(path: &Path) -> Option<BTreeMap<String, T>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(BTreeMap::new()),
        Err(_) => return None,
    };
    let content = open_secrets(&bytes)
        .ok_or_else(|| "encrypted for another user or machine".to_string())
        .and_then(|j| serde_json::from_slice(&j).map_err(|e| e.to_string()));
    match content {
        Ok(map) => Some(map),
        Err(e) => {
            let kept = swiftly_atomic::set_aside(path).ok()?;
            crate::crash::note_error(
                "secrets file damaged",
                &format!("{e}; kept as {kept:?}, started empty"),
            );
            Some(BTreeMap::new())
        }
    }
}

impl FileSecrets {
    /// Opens (or starts) the file.
    pub fn open(path: PathBuf) -> FileSecrets {
        let store = FileSecrets {
            path,
            content: Mutex::new(Content {
                map: BTreeMap::new(),
                known: false,
                waiting: BTreeMap::new(),
                waiting_known: false,
                waiting_left: false,
                under_way: BTreeMap::new(),
            }),
            writer: swiftly_atomic::LatestWriter::new(),
        };
        if !store.content().known {
            crate::crash::note_error(
                "secrets file unreadable",
                &format!("{:?}; tried again with every use", store.path),
            );
        }
        store
    }

    fn waiting_path(&self) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".waiting");
        self.path.with_file_name(name)
    }

    /// The content, read again while the file could not be read so far.
    fn content(&self) -> std::sync::MutexGuard<'_, Content> {
        let mut c = self
            .content
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if c.known {
            return c;
        }
        if !c.waiting_known
            && let Some(mut stored) = read_secrets::<Option<String>>(&self.waiting_path())
        {
            stored.append(&mut c.waiting);
            c.waiting = stored;
            c.waiting_known = true;
        }
        if c.waiting_known
            && let Some(map) = read_secrets(&self.path)
        {
            c.map = map;
            c.known = true;
            let waiting = std::mem::take(&mut c.waiting);
            if !waiting.is_empty() {
                join(&mut c.map, waiting);
                c.waiting_left = true;
                self.write_joined(&mut c);
            }
        }
        c
    }

    /// Takes over what another store wrote to the file since (a second start of the app), so that a write changes only its own
    /// entries. A file that is gone or cannot be read changes nothing here.
    fn catch_up(&self, c: &mut Content) {
        let Some(mut map) = std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| open_secrets(&bytes))
            .and_then(|json| serde_json::from_slice::<BTreeMap<String, String>>(&json).ok())
        else {
            return;
        };
        let own = c.under_way.iter();
        join(
            &mut map,
            own.map(|(name, (_, value))| (name.clone(), value.clone()))
                .collect(),
        );
        c.map = map;
    }

    /// Writes the file while the lock is held, then deletes the file of the waiting changes: it must never be older than
    /// what it joins.
    fn write_joined(&self, c: &mut Content) {
        let Ok(json) = serde_json::to_vec(&c.map) else {
            return;
        };
        match self
            .writer
            .write(self.writer.ticket(), &self.path, &seal_secrets(&json), true)
        {
            Ok(()) => {
                c.under_way.clear();
                c.waiting_left = std::fs::remove_file(self.waiting_path())
                    .is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound);
            }
            Err(e) => note_unwritten(&e),
        }
    }

    /// Writes the changes that wait for a file nobody can read now. Not over waiting changes nobody could read either; then
    /// these stay in memory.
    fn write_waiting(&self, c: &Content) {
        if c.waiting_known
            && let Ok(json) = serde_json::to_vec(&c.waiting)
            && let Err(e) =
                swiftly_atomic::write_private(&self.waiting_path(), &seal_secrets(&json))
        {
            note_unwritten(&e);
        }
    }

    /// Whether the next start would find what `c` holds.
    fn on_disk(&self, c: &Content) -> bool {
        if !c.known {
            return c.waiting.is_empty()
                || c.waiting_known
                    && read_secrets(&self.waiting_path()).as_ref() == Some(&c.waiting);
        }
        if self.writer.is_clean() && !c.waiting_left {
            return true;
        }
        let (Some(mut map), Some(waiting)) = (
            read_secrets(&self.path),
            read_secrets::<Option<String>>(&self.waiting_path()),
        ) else {
            return false;
        };
        join(&mut map, waiting);
        map == c.map
    }

    /// Changes entries (`None`: removed) in one write. The file is written after the content is let go (a reader never
    /// waits for the disk); no change, no write.
    pub(crate) fn change(&self, changes: &[(&str, Option<&str>)]) {
        let mut c = self.content();
        if !c.known {
            for (name, value) in changes {
                c.waiting
                    .insert((*name).to_owned(), value.map(str::to_owned));
            }
            self.write_waiting(&c);
            return;
        }
        if !c.waiting_left {
            self.catch_up(&mut c);
        }
        let mut changed = false;
        for (name, value) in changes {
            changed |= match value {
                Some(value) => {
                    c.map
                        .insert((*name).to_owned(), (*value).to_owned())
                        .as_deref()
                        != Some(*value)
                }
                None => c.map.remove(*name).is_some(),
            };
        }
        if c.waiting_left {
            self.write_joined(&mut c);
            return;
        }
        if !changed && self.writer.is_clean() {
            return;
        }
        let Ok(json) = serde_json::to_vec(&c.map) else {
            return;
        };
        let ticket = self.writer.ticket();
        for (name, value) in changes {
            c.under_way
                .insert((*name).to_owned(), (ticket, value.map(str::to_owned)));
        }
        drop(c);
        match self
            .writer
            .write(ticket, &self.path, &seal_secrets(&json), true)
        {
            Ok(()) => {
                let mut c = self
                    .content
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                c.under_way.retain(|_, (of, _)| *of > ticket);
            }
            Err(e) => note_unwritten(&e),
        }
    }

    /// The names of all entries; `None` while the file cannot be read.
    pub(crate) fn names(&self) -> Option<Vec<String>> {
        let c = self.content();
        c.known.then(|| c.map.keys().cloned().collect())
    }
}

impl SecretStore for FileSecrets {
    fn get(&self, name: &str) -> Option<String> {
        match self.read(name) {
            SecretRead::Value(v) => Some(v),
            SecretRead::Missing | SecretRead::Unreadable => None,
        }
    }
    fn read(&self, name: &str) -> SecretRead {
        let c = self.content();
        let value = if c.known {
            c.map.get(name).cloned()
        } else {
            match c.waiting.get(name) {
                Some(changed) => changed.clone(),
                None => return SecretRead::Unreadable,
            }
        };
        value.map_or(SecretRead::Missing, SecretRead::Value)
    }
    fn set(&self, name: &str, value: &str) {
        self.change(&[(name, Some(value))]);
    }
    fn remove(&self, name: &str) {
        self.change(&[(name, None)]);
    }
    fn names(&self) -> Option<Vec<String>> {
        FileSecrets::names(self)
    }
    fn flush(&self) -> bool {
        let mut c = self.content();
        if self.on_disk(&c) {
            return true;
        }
        if c.known {
            if !c.waiting_left {
                self.catch_up(&mut c);
            }
            self.write_joined(&mut c);
        } else {
            self.write_waiting(&c);
        }
        self.on_disk(&c)
    }
}

static SECRET_BACKEND: std::sync::OnceLock<std::sync::Arc<dyn SecretStore>> =
    std::sync::OnceLock::new();

/// Registers the platform vault (Android Keystore through the Kotlin `SecretStore`); `PlatformSecrets` then uses it
/// for every read and write and keeps no file.
pub fn set_secret_backend(b: std::sync::Arc<dyn SecretStore>) {
    let _ = SECRET_BACKEND.set(b);
}

/// The system vault where there is one (macOS Keychain, Windows Credential Manager), with the private file for what it does
/// not take (`crate::vault_secrets`); the file alone elsewhere.
pub struct PlatformSecrets {
    own: Box<dyn SecretStore>,
}

static VAULT_FALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a secret had to be written to the private file because the system vault refused. The UI can show a hint
/// (once) when this is true.
pub fn vault_fallback_used() -> bool {
    VAULT_FALLBACK.load(std::sync::atomic::Ordering::Relaxed)
}

/// Records the fallback and logs it once per run (never the value). Returns whether this call was the first.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn note_vault_fallback(name: &str, reason: &str) -> bool {
    let first = !VAULT_FALLBACK.swap(true, std::sync::atomic::Ordering::Relaxed);
    if first {
        eprintln!(
            "swiftly-desktop: the system vault refused the secret {name:?} ({reason}); it is kept in the private secrets.json instead"
        );
    }
    first
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
const SERVICE: &str = "de.swiftly.player";

impl PlatformSecrets {
    /// The store for this machine.
    pub fn new() -> PlatformSecrets {
        let file = FileSecrets::open(config_dir().join("secrets.json"));
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if SECRET_BACKEND.get().is_none() && Self::uses_vault() {
            return PlatformSecrets {
                own: Box::new(crate::vault_secrets::VaultSecrets::new(SystemVault, file)),
            };
        }
        PlatformSecrets {
            own: Box::new(file),
        }
    }
    /// Whether a system vault is in use on this build.
    pub fn uses_vault() -> bool {
        SECRET_BACKEND.get().is_some()
            || cfg!(any(target_os = "macos", target_os = "windows")) && !config_dir_is_chosen()
    }
}

impl Default for PlatformSecrets {
    fn default() -> Self {
        Self::new()
    }
}

/// The Windows Credential Manager holds at most 2560 bytes per entry (1280 characters, the keyring crate stores UTF-16),
/// and the account list is longer than that with a few sign-ins. Longer values go into numbered entries; the main entry
/// then holds only this marker and the part count.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const CHUNK_CHARS: usize = 900;
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const CHUNK_MARK: &str = "\u{1}swiftly-chunks:";

/// Splits a value into parts of at most `CHUNK_CHARS` characters (never inside a character).
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn split_value(value: &str) -> Vec<String> {
    let chars: Vec<char> = value.chars().collect();
    chars
        .chunks(CHUNK_CHARS)
        .map(|c| c.iter().collect())
        .collect()
}

/// The part count when `stored` is a chunk marker.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn chunk_count(stored: &str) -> Option<usize> {
    stored.strip_prefix(CHUNK_MARK)?.parse().ok()
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn part_name(name: &str, i: usize) -> String {
    format!("{name}#{i}")
}

/// Puts a value together from the entries of the vault that `entry` reads. A part that is not there although the main
/// entry counts it is a broken value, not a missing one.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn joined_value(name: &str, entry: impl Fn(&str) -> SecretRead) -> SecretRead {
    let head = match entry(name) {
        SecretRead::Value(head) => head,
        other => return other,
    };
    let Some(n) = chunk_count(&head) else {
        return SecretRead::Value(head);
    };
    let mut out = String::new();
    for i in 0..n {
        match entry(&part_name(name, i)) {
            SecretRead::Value(part) => out.push_str(&part),
            SecretRead::Missing | SecretRead::Unreadable => return SecretRead::Unreadable,
        }
    }
    SecretRead::Value(out)
}

/// Only "no such entry" is missing: a locked, broken or refusing vault says nothing about what it holds.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn vault_answer(answer: keyring::Result<String>) -> SecretRead {
    match answer {
        Ok(value) => SecretRead::Value(value),
        Err(keyring::Error::NoEntry) => SecretRead::Missing,
        Err(_) => SecretRead::Unreadable,
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn vault_entry(name: &str) -> SecretRead {
    vault_answer(keyring::Entry::new(SERVICE, name).and_then(|e| e.get_password()))
}

/// Deletes one entry; whether it is gone.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn vault_delete(name: &str) -> bool {
    matches!(
        keyring::Entry::new(SERVICE, name).and_then(|e| e.delete_credential()),
        Ok(()) | Err(keyring::Error::NoEntry)
    )
}

/// Removes an entry with its parts; whether nothing of it is left. The main entry goes last: while it stands, a later try
/// still knows the parts.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn vault_remove(name: &str) -> bool {
    let parts = match vault_entry(name) {
        SecretRead::Missing => return true,
        SecretRead::Unreadable => return false,
        SecretRead::Value(head) => chunk_count(&head).unwrap_or(0),
    };
    let mut gone = true;
    for i in 0..parts {
        gone &= vault_delete(&part_name(name, i));
    }
    gone && vault_delete(name)
}

/// The Keychain or the Credential Manager.
#[cfg(any(target_os = "macos", target_os = "windows"))]
struct SystemVault;

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl crate::vault_secrets::Vault for SystemVault {
    fn read(&self, name: &str) -> SecretRead {
        joined_value(name, vault_entry)
    }
    fn write(&self, name: &str, value: &str) -> bool {
        vault_set(name, value)
    }
    fn remove(&self, name: &str) -> bool {
        vault_remove(name)
    }
    #[cfg(windows)]
    fn seerr_names(&self) -> Option<Vec<String>> {
        credentials::seerr_names()
    }
    fn refused(&self, name: &str) {
        note_vault_fallback(name, "it cannot be read or written now");
    }
}

/// The name of ours in a target of the Credential Manager, which the keyring crate writes as `<name>.<service>`; `None` for
/// what other programs keep there.
#[cfg_attr(not(windows), allow(dead_code))]
fn name_of_target<'a>(target: &'a str, service: &str) -> Option<&'a str> {
    target.strip_suffix(service)?.strip_suffix('.')
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod credentials {
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredEnumerateW, CredFree,
    };

    /// The names of our Seerr entries, never their values; `None` when the Credential Manager cannot be read. It is asked for
    /// the prefix only, so nothing of other programs is even listed.
    pub(super) fn seerr_names() -> Option<Vec<String>> {
        let filter: Vec<u16> = "seerr|*".encode_utf16().chain([0]).collect();
        let mut count = 0u32;
        let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `filter` ends with a zero and lives for the call; `count` and `list` are filled by the API.
        if unsafe { CredEnumerateW(filter.as_ptr(), 0, &mut count, &mut list) } == 0 {
            // SAFETY: reads this thread's error code, right after the call.
            return (unsafe { GetLastError() } == ERROR_NOT_FOUND).then(Vec::new);
        }
        if list.is_null() {
            return None;
        }
        // SAFETY: the API returned `count` pointers at `list`, each to a credential that is valid until CredFree.
        let entries = unsafe { std::slice::from_raw_parts(list, count as usize) };
        let names = entries
            .iter()
            .filter_map(|e| {
                // SAFETY: as above.
                let entry = unsafe { &**e };
                if entry.Type != CRED_TYPE_GENERIC || entry.TargetName.is_null() {
                    return None;
                }
                // SAFETY: `TargetName` ends with a zero.
                let target = unsafe { wide_text(entry.TargetName) };
                super::name_of_target(&target, super::SERVICE).map(str::to_owned)
            })
            .collect();
        // SAFETY: `list` was allocated by the API and is freed exactly once; `names` holds copies.
        unsafe { CredFree(list.cast()) };
        Some(names)
    }

    /// # Safety
    /// `text` points at UTF-16 that ends with a zero.
    unsafe fn wide_text(text: *const u16) -> String {
        let mut len = 0;
        // SAFETY: stops at the closing zero.
        while unsafe { *text.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` units were just read.
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) })
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn vault_set(name: &str, value: &str) -> bool {
    let write = |n: &str, v: &str| -> bool {
        match keyring::Entry::new(SERVICE, n).and_then(|e| e.set_password(v)) {
            Ok(()) => true,
            Err(e) => {
                eprintln!(
                    "swiftly-desktop: system vault write of {n:?} ({} chars) failed: {e:?}",
                    v.chars().count()
                );
                false
            }
        }
    };
    let parts = split_value(value);
    if parts.len() <= 1 {
        // Drop parts of an earlier longer value, then write the value itself.
        vault_remove(name);
        return write(name, value);
    }
    vault_remove(name);
    for (i, p) in parts.iter().enumerate() {
        if !write(&part_name(name, i), p) {
            vault_remove_parts(name, i);
            return false;
        }
    }
    if write(name, &format!("{CHUNK_MARK}{}", parts.len())) {
        true
    } else {
        vault_remove_parts(name, parts.len());
        false
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn vault_remove_parts(name: &str, n: usize) {
    for i in 0..n {
        vault_delete(&part_name(name, i));
    }
}

impl PlatformSecrets {
    /// The vault of the host where one is registered, else this machine's own.
    fn store(&self) -> &dyn SecretStore {
        match SECRET_BACKEND.get() {
            Some(host) => &**host,
            None => &*self.own,
        }
    }
}

impl SecretStore for PlatformSecrets {
    fn get(&self, name: &str) -> Option<String> {
        self.store().get(name)
    }
    fn read(&self, name: &str) -> SecretRead {
        self.store().read(name)
    }
    fn set(&self, name: &str, value: &str) {
        self.store().set(name, value);
    }
    fn remove(&self, name: &str) {
        self.store().remove(name);
    }
    fn names(&self) -> Option<Vec<String>> {
        self.store().names()
    }
    fn flush(&self) -> bool {
        self.store().flush()
    }
}

/// The secret store as the place for the settings that do not belong in the readable file.
pub(crate) struct Protected(pub(crate) std::sync::Arc<PlatformSecrets>);

impl swiftly_settings::ProtectedPlace for Protected {
    fn read(&self, name: &str) -> swiftly_settings::ProtectedRead {
        use swiftly_settings::ProtectedRead;
        match self.0.read(name) {
            SecretRead::Missing => ProtectedRead::Missing,
            SecretRead::Value(text) => ProtectedRead::Value(text),
            SecretRead::Unreadable => ProtectedRead::Unreadable,
        }
    }
    fn set(&self, name: &str, text: &str) -> bool {
        self.0.set(name, text);
        self.0.flush()
    }
    fn remove(&self, name: &str) {
        self.0.remove(name);
        let _ = self.0.flush();
    }
}

/// Makes the settings and what lies beside them (copies kept of a damaged file, a temp file a crash left, the sign-ins of the
/// old app) readable by the person only.
pub(crate) fn close_to_others(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = ["settings.json", "library.json", "secrets.json"]
            .iter()
            .any(|f| name.to_string_lossy().starts_with(f))
            || crate::old_sign_ins::FILES.iter().any(|f| name == *f);
        if ours && entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = swiftly_atomic::make_private(&entry.path());
        }
    }
}

#[cfg(test)]
mod chunk_tests {
    use super::*;

    /// The secrets file round trip: what is written is not readable JSON on Windows (DPAPI), reads back equal, and a
    /// plain file of an older version is still read.
    #[test]
    fn the_secrets_file_round_trips_and_older_plain_files_still_open() {
        let json = br#"{"konten":"tok-secret"}"#;
        let sealed = seal_secrets(json);
        if cfg!(windows) {
            assert!(sealed.starts_with(DPAPI_MAGIC));
            assert!(!sealed.windows(10).any(|w| w == b"tok-secret"));
        }
        assert_eq!(open_secrets(&sealed).as_deref(), Some(&json[..]));
        assert_eq!(open_secrets(json).as_deref(), Some(&json[..]));
    }

    /// Only targets written for this app are ours, also when another program uses our prefix.
    #[test]
    fn a_target_of_another_program_has_no_name_of_ours() {
        let slot = swiftly_seerr::password_slot("https://media.example", "an.na");
        let ours = "de.swiftly.player";
        assert_eq!(
            name_of_target(&format!("{slot}.{ours}"), ours),
            Some(slot.as_str())
        );
        for other in ["seerr|x|y|passwort", "seerr|x|y|passwort.other", ours] {
            assert_eq!(name_of_target(other, ours), None, "{other}");
        }
    }

    #[test]
    fn long_values_split_and_rejoin() {
        let v: String = "äöü€x".repeat(700);
        let parts = split_value(&v);
        assert!(parts.len() > 1);
        assert!(parts.iter().all(|p| p.chars().count() <= CHUNK_CHARS));
        assert_eq!(parts.concat(), v);
        assert_eq!(
            chunk_count(&format!("{CHUNK_MARK}{}", parts.len())),
            Some(parts.len())
        );
        assert_eq!(chunk_count("plain"), None);
    }

    #[test]
    fn a_value_with_a_part_that_cannot_be_had_is_not_missing() {
        let vault = |second: SecretRead| {
            joined_value("a", move |name| match name {
                "a" => SecretRead::Value(format!("{CHUNK_MARK}2")),
                "a#0" => SecretRead::Value("x".into()),
                _ => second.clone(),
            })
        };
        assert_eq!(
            vault(SecretRead::Value("y".into())),
            SecretRead::Value("xy".into())
        );
        assert_eq!(vault(SecretRead::Unreadable), SecretRead::Unreadable);
        assert_eq!(vault(SecretRead::Missing), SecretRead::Unreadable);
        assert_eq!(
            joined_value("a", |_| SecretRead::Missing),
            SecretRead::Missing
        );
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    #[test]
    fn only_no_entry_of_the_system_vault_is_missing() {
        use keyring::Error;
        assert_eq!(vault_answer(Err(Error::NoEntry)), SecretRead::Missing);
        for e in [
            Error::NoStorageAccess("locked".into()),
            Error::PlatformFailure("busy".into()),
            Error::BadEncoding(vec![0xFF]),
        ] {
            assert_eq!(vault_answer(Err(e)), SecretRead::Unreadable);
        }
    }
}

/// Blobs (home page preview, small caches) as files in a directory.
pub struct DirStore(pub PathBuf);

impl DirStore {
    fn file(&self, name: &str) -> PathBuf {
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.0.join(safe)
    }
}

impl Store for DirStore {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.file(name)).ok()
    }
    fn write(&self, name: &str, data: &[u8]) {
        let p = self.file(name);
        let _ = swiftly_atomic::write(&p, data);
    }
    fn remove(&self, name: &str) {
        let _ = std::fs::remove_file(self.file(name));
    }
}

/// String settings (`sortierung.*`, `filter.*`, search history) in one JSON file.
pub struct FileKeyValue {
    path: PathBuf,
    map: Mutex<BTreeMap<String, String>>,
    writer: swiftly_atomic::LatestWriter,
}

impl FileKeyValue {
    /// Opens (or starts) the file.
    pub fn open(path: PathBuf) -> FileKeyValue {
        let map = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        FileKeyValue {
            path,
            map: Mutex::new(map),
            writer: swiftly_atomic::LatestWriter::new(),
        }
    }
}

impl KeyValue for FileKeyValue {
    fn get(&self, key: &str) -> Option<String> {
        self.map.lock().ok()?.get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) {
        let built = {
            let mut g = self
                .map
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // The same value again (the start sets its sort and filter defaults every time) needs no flushed file.
            if g.get(key).is_some_and(|v| v == value) && self.writer.is_clean() {
                return;
            }
            g.insert(key.into(), value.into());
            serde_json::to_vec(&*g)
                .ok()
                .map(|b| (self.writer.ticket(), b))
        };
        // Written after the map is let go, so a reader never waits for the disk.
        if let Some((ticket, b)) = built {
            let _ = self.writer.write(ticket, &self.path, &b, true);
        }
    }
}

#[cfg(test)]
mod fallback_tests {
    use super::*;

    #[test]
    fn the_vault_fallback_is_announced_once() {
        assert!(note_vault_fallback("token", "test"));
        assert!(vault_fallback_used());
        assert!(!note_vault_fallback("token", "test"));
    }
}

#[cfg(test)]
mod set_logged_tests {
    use super::*;
    use swiftly_settings::{JsonFileStore, KeyValueStore, Value};

    /// A write that fails is reported with the key, and the value is still there for this session.
    #[test]
    fn a_failed_settings_write_is_logged_and_the_value_stays_in_memory() {
        let dir = std::env::temp_dir().join(format!("swiftly-set-logged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let store = JsonFileStore::open(&path).unwrap();
        // The file's place is taken by a directory afterwards: the write cannot succeed.
        std::fs::create_dir(&path).unwrap();
        let mut seen = Vec::new();
        let ok = set_logged_with(
            &store,
            "playerLautstaerke",
            Value::Double(0.4),
            &mut |w, m| seen.push((w.to_owned(), m.to_owned())),
        );
        assert!(!ok);
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!(seen[0].1.starts_with("playerLautstaerke"), "{seen:?}");
        assert_eq!(store.get("playerLautstaerke"), Some(Value::Double(0.4)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod damaged_secrets_tests {
    use super::*;

    /// A damaged secrets file is kept aside before the first write can replace it.
    #[test]
    fn a_damaged_secrets_file_is_kept_and_the_store_starts_empty() {
        let dir =
            std::env::temp_dir().join(format!("swiftly-secrets-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secrets.json");
        std::fs::write(&path, "{\"token\":\"abc").unwrap();
        let secrets = FileSecrets::open(path.clone());
        assert_eq!(secrets.get("token"), None);
        secrets.set("token", "new");
        let copy = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("secrets.json.broken-")
            })
            .expect("a copy of the damaged file");
        assert_eq!(
            std::fs::read_to_string(copy.path()).unwrap(),
            "{\"token\":\"abc"
        );
        assert_eq!(FileSecrets::open(path).get("token").as_deref(), Some("new"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod unwritten_secrets_tests {
    use super::*;

    /// A store whose file holds `a`, and then a directory in the place of the file: every write fails.
    fn broken(name: &str) -> (crate::testdir::TestDir, PathBuf, FileSecrets) {
        let dir = crate::testdir::TestDir::new(&format!("swiftly-secrets-{name}"));
        let path = dir.join("secrets.json");
        let secrets = FileSecrets::open(path.clone());
        secrets.set("a", "1");
        assert!(secrets.flush());
        std::fs::rename(&path, dir.join("away")).unwrap();
        std::fs::create_dir(&path).unwrap();
        (dir, path, secrets)
    }

    #[test]
    fn a_change_that_did_not_reach_the_disk_is_told_and_tried_again() {
        let (dir, path, secrets) = broken("retry");
        secrets.set("b", "2");
        assert_eq!(secrets.get("b").as_deref(), Some("2"), "for this run");
        assert!(!secrets.flush());
        // There is room again.
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(dir.join("away"), &path).unwrap();
        assert_eq!(FileSecrets::open(path.clone()).get("b"), None);
        assert!(secrets.flush());
        let next = FileSecrets::open(path);
        assert_eq!(next.get("a").as_deref(), Some("1"));
        assert_eq!(next.get("b").as_deref(), Some("2"));
    }

    /// Two stores over one file, as after a second start of the app: a write of one keeps what the other wrote.
    #[test]
    fn a_second_store_over_the_file_loses_nothing() {
        let dir = crate::testdir::TestDir::new("swiftly-secrets-second");
        let path = dir.join("secrets.json");
        let first = FileSecrets::open(path.clone());
        first.set("a", "1");
        first.set("gone", "1");
        let second = FileSecrets::open(path.clone());
        second.set("b", "2");
        second.set("a", "2");
        second.remove("gone");
        first.set("c", "3");
        let now = FileSecrets::open(path.clone());
        let all = ["a", "b", "c", "gone"].map(|n| now.get(n));
        let want = [Some("2"), Some("2"), Some("3"), None];
        assert_eq!(all, want.map(|v| v.map(str::to_owned)));

        // A change of its own that did not reach the disk still counts over the file.
        std::fs::rename(&path, dir.join("away")).unwrap();
        std::fs::create_dir(&path).unwrap();
        first.set("a", "4");
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(dir.join("away"), &path).unwrap();
        second.set("b", "5");
        assert!(first.flush());
        let now = FileSecrets::open(path);
        assert_eq!(now.get("a").as_deref(), Some("4"));
        assert_eq!(now.get("b").as_deref(), Some("5"));
    }

    #[test]
    fn a_change_taken_back_leaves_nothing_unsaved() {
        let (dir, path, secrets) = broken("back");
        secrets.set("b", "2");
        secrets.remove("b");
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(dir.join("away"), &path).unwrap();
        assert!(secrets.flush());
    }

    /// The old content stays when the new one cannot be written beside it.
    #[cfg(unix)]
    #[test]
    fn a_failed_write_keeps_the_old_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::testdir::TestDir::new("swiftly-secrets-old");
        let path = dir.join("secrets.json");
        let secrets = FileSecrets::open(path.clone());
        secrets.set("a", "1");
        let mode = |m| std::fs::set_permissions(&*dir, PermissionsExt::from_mode(m)).unwrap();
        mode(0o500);
        secrets.set("a", "2");
        let safe = secrets.flush();
        let old = FileSecrets::open(path.clone()).get("a");
        mode(0o700);
        assert!(!safe);
        assert_eq!(old.as_deref(), Some("1"));
        assert!(secrets.flush());
        assert_eq!(FileSecrets::open(path).get("a").as_deref(), Some("2"));
    }

    /// The file cannot be read and what waits for it cannot be written either.
    #[test]
    fn waiting_changes_that_did_not_reach_the_disk_are_told() {
        let dir = crate::testdir::TestDir::new("swiftly-secrets-waiting-full");
        let path = dir.join("secrets.json");
        std::fs::create_dir(&path).unwrap();
        let secrets = FileSecrets::open(path);
        assert!(secrets.flush(), "nothing was changed");
        secrets.set("a", "1");
        assert!(secrets.flush(), "it waits in its own file");
        let waiting = dir.join("secrets.json.waiting");
        std::fs::remove_file(&waiting).unwrap();
        std::fs::create_dir(&waiting).unwrap();
        secrets.set("b", "2");
        assert!(!secrets.flush());
        std::fs::remove_dir(&waiting).unwrap();
        assert!(secrets.flush());
    }
}
