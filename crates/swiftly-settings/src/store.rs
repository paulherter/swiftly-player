//! The `KeyValueStore` trait and its two Rust implementations.
//!
//! On Apple the app-group `UserDefaults` implements the trait, so `@AppStorage` views and
//! the core share the same values. Everywhere else the [`JsonFileStore`] is used.

use crate::protect::{Guard, MARK, ProtectedPlace};
use crate::value::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

/// A store failure.
#[derive(Debug)]
pub enum StoreError {
    /// Reading or writing the file failed.
    Io(std::io::Error),
    /// The file is not a JSON object; it is left untouched.
    Corrupt(String),
    /// The value cannot be stored (a non-finite number).
    Unsupported(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "settings file: {e}"),
            Self::Corrupt(m) => write!(f, "settings file is damaged: {m}"),
            Self::Unsupported(m) => write!(f, "value cannot be stored: {m}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl StoreError {
    /// The file could not be written because the disk (or the person's share of it) is full.
    pub fn is_disk_full(&self) -> bool {
        use std::io::ErrorKind::{QuotaExceeded, StorageFull};
        matches!(self, Self::Io(e) if matches!(e.kind(), StorageFull | QuotaExceeded))
    }
}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// A flat store of typed values by string key. Methods take `&self` so one store can be
/// shared between threads (`UserDefaults` is thread-safe too).
pub trait KeyValueStore: Send + Sync {
    /// The value for a key, or `None` if it was never set.
    fn get(&self, key: &str) -> Option<Value>;
    /// Sets a value.
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError>;
    /// Removes a key (`removeObject(forKey:)`); a missing key is not an error.
    fn remove(&self, key: &str) -> Result<(), StoreError>;
    /// Every key that is set, sorted.
    fn keys(&self) -> Vec<String>;
    /// Whether there may be a value under `key` that the store cannot read now (a vault that fails). [`get`](Self::get) then
    /// says `None`, which must not be taken for "nothing stored": do not move, replace or sync it away.
    fn is_unreadable(&self, _key: &str) -> bool {
        false
    }

    /// Whether a key is set.
    fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    /// A string, or `None` if unset or of another type.
    fn get_string(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    /// A bool, or `None` if unset or of another type.
    fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            Value::Bool(b) => Some(b),
            _ => None,
        }
    }
    /// An integer, or `None` if unset or of another type.
    fn get_int(&self, key: &str) -> Option<i64> {
        match self.get(key)? {
            Value::Int(i) => Some(i),
            _ => None,
        }
    }
    /// A double, or `None` if unset or of another type.
    fn get_double(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            Value::Double(d) => Some(d),
            _ => None,
        }
    }
    /// Data, or `None` if unset or of another type.
    fn get_data(&self, key: &str) -> Option<Vec<u8>> {
        match self.get(key)? {
            Value::Data(d) => Some(d),
            _ => None,
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A store in memory; for tests and for platforms that persist elsewhere.
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: Mutex<BTreeMap<String, Value>>,
}

impl MemoryStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl KeyValueStore for MemoryStore {
    fn get(&self, key: &str) -> Option<Value> {
        lock(&self.values).get(key).cloned()
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        if matches!(value, Value::Double(d) if !d.is_finite()) {
            return Err(StoreError::Unsupported(format!(
                "{key}: not a finite number"
            )));
        }
        lock(&self.values).insert(key.to_owned(), value);
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        lock(&self.values).remove(key);
        Ok(())
    }
    fn keys(&self) -> Vec<String> {
        lock(&self.values).keys().cloned().collect()
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard Base64 with padding.
pub(crate) fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes standard Base64; `None` for invalid input.
pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let bytes: Vec<u8> = text.bytes().filter(|b| *b != b'=').collect();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, b) in chunk.iter().enumerate() {
            let v = B64.iter().position(|c| c == b)? as u32;
            n |= v << (18 - 6 * i);
        }
        for i in 0..chunk.len().saturating_sub(1) {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

/// The JSON form of a value: natural JSON for bool, number, string, string array and
/// string map; data is `{"$data": "<base64>"}`.
pub fn value_to_json(value: &Value) -> Result<serde_json::Value, StoreError> {
    use serde_json::Value as J;
    Ok(match value {
        Value::Bool(b) => J::Bool(*b),
        Value::Int(i) => J::from(*i),
        Value::Double(d) => J::Number(
            serde_json::Number::from_f64(*d)
                .ok_or_else(|| StoreError::Unsupported("not a finite number".into()))?,
        ),
        Value::Str(s) => J::String(s.clone()),
        Value::Data(d) => {
            let mut m = serde_json::Map::new();
            m.insert("$data".into(), J::String(base64_encode(d)));
            J::Object(m)
        }
        Value::StrList(l) => J::Array(l.iter().cloned().map(J::String).collect()),
        Value::StrMap(m) => J::Object(
            m.iter()
                .map(|(k, v)| (k.clone(), J::String(v.clone())))
                .collect(),
        ),
    })
}

/// Reads the JSON form back; `None` for shapes we do not store (they are kept as they are).
pub fn value_from_json(json: &serde_json::Value) -> Option<Value> {
    use serde_json::Value as J;
    match json {
        J::Bool(b) => Some(Value::Bool(*b)),
        J::Number(n) => n
            .as_i64()
            .map(Value::Int)
            .or_else(|| n.as_f64().map(Value::Double)),
        J::String(s) => Some(Value::Str(s.clone())),
        J::Array(a) => a
            .iter()
            .map(|x| x.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .map(Value::StrList),
        J::Object(o) => {
            if o.len() == 1
                && let Some(J::String(b)) = o.get("$data")
            {
                return base64_decode(b).map(Value::Data);
            }
            o.iter()
                .map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                .collect::<Option<BTreeMap<_, _>>>()
                .map(Value::StrMap)
        }
        J::Null => None,
    }
}

/// What [`JsonFileStore::open_or_recover`] did about a damaged file.
#[derive(Debug)]
pub struct Recovered {
    /// Why the file could not be read.
    pub reason: String,
    /// Where the damaged file was kept, or why it could not be moved (the next write then replaces it).
    pub kept: std::io::Result<PathBuf>,
}

impl Recovered {
    /// One log line: what was wrong and where the copy is.
    pub fn line(&self) -> String {
        match &self.kept {
            Ok(to) => format!(
                "settings file is damaged ({}); kept as {} and started with defaults",
                self.reason,
                to.display()
            ),
            Err(e) => format!(
                "settings file is damaged ({}); could not keep a copy ({e}), started with defaults",
                self.reason
            ),
        }
    }
}

#[derive(Debug, Default)]
struct FileState {
    values: BTreeMap<String, Value>,
    /// Entries of a shape we do not model; written back unchanged.
    foreign: BTreeMap<String, serde_json::Value>,
}

/// A store in one JSON file, written through on every change (atomically: temp file,
/// then rename). Used on Android and the desktop; one-time importers fill it from
/// SharedPreferences and today's desktop files.
#[derive(Debug)]
pub struct JsonFileStore {
    path: PathBuf,
    state: Mutex<FileState>,
    /// Writes the file after the state's lock is let go (see [`swiftly_atomic::LatestWriter`]).
    writer: swiftly_atomic::LatestWriter,
    /// Where the values that do not belong in the file are kept, once [`JsonFileStore::protect`] named the place.
    guard: OnceLock<Guard>,
}

impl JsonFileStore {
    /// Opens the file; a missing file is an empty store. A file that is not a JSON object
    /// is an error and stays untouched.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref().to_path_buf();
        let _ = swiftly_atomic::make_private(&path);
        let mut state = FileState::default();
        match std::fs::read(&path) {
            Ok(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => {}
            Ok(bytes) => {
                // A byte that is not UTF-8 is damage like any other (so `open_or_recover` sets the file aside).
                let text = String::from_utf8(bytes)
                    .map_err(|e| StoreError::Corrupt(format!("not UTF-8: {e}")))?;
                let json: serde_json::Value =
                    serde_json::from_str(&text).map_err(|e| StoreError::Corrupt(e.to_string()))?;
                let serde_json::Value::Object(map) = json else {
                    return Err(StoreError::Corrupt("top level is not an object".into()));
                };
                for (k, v) in map {
                    match value_from_json(&v) {
                        Some(value) => {
                            state.values.insert(k, value);
                        }
                        None => {
                            state.foreign.insert(k, v);
                        }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(Self {
            path,
            state: Mutex::new(state),
            writer: swiftly_atomic::LatestWriter::new(),
            guard: OnceLock::new(),
        })
    }

    /// Like [`JsonFileStore::open`], but a damaged file is no dead end: it is moved aside to
    /// `<name>.broken-<time>` and the store starts empty (the defaults), so the app still starts.
    /// The second value says what happened, for one log line; `None` when the file was fine.
    ///
    /// # Errors
    /// Only a file that cannot be read at all (permissions, a failing disk).
    pub fn open_or_recover(
        path: impl AsRef<Path>,
    ) -> Result<(Self, Option<Recovered>), StoreError> {
        let path = path.as_ref();
        match Self::open(path) {
            Ok(store) => Ok((store, None)),
            Err(StoreError::Corrupt(reason)) => {
                let kept = swiftly_atomic::set_aside(path);
                let store = Self {
                    path: path.to_path_buf(),
                    state: Mutex::new(FileState::default()),
                    writer: swiftly_atomic::LatestWriter::new(),
                    guard: OnceLock::new(),
                };
                Ok((store, Some(Recovered { reason, kept })))
            }
            Err(e) => Err(e),
        }
    }

    /// The file this store writes to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether everything set so far is in the file: a write that failed (a full disk) is tried once more. Ask before telling
    /// the person that something is kept, when the values were set by code that does not pass the error on.
    ///
    /// # Errors
    /// The file still cannot be written; the values count for this run only.
    pub fn flush(&self) -> Result<(), StoreError> {
        if self.writer.is_clean() {
            return Ok(());
        }
        let rendered = self.render(&lock(&self.state))?;
        self.write_out(rendered)
    }

    /// The file's content for `state` and its write ticket; call with the state's lock held.
    fn render(&self, state: &FileState) -> Result<(u64, String), StoreError> {
        let mut map = serde_json::Map::new();
        for (k, v) in &state.foreign {
            map.insert(k.clone(), v.clone());
        }
        for (k, v) in &state.values {
            map.insert(k.clone(), value_to_json(v)?);
        }
        let text = serde_json::to_string_pretty(&serde_json::Value::Object(map))
            .map_err(|e| StoreError::Corrupt(e.to_string()))?;
        Ok((self.writer.ticket(), text))
    }

    /// Writes what [`Self::render`] built. Call after the state's lock is let go: the disk (an `fsync`) may take a long
    /// while, and a reader of the store must not wait for it.
    fn write_out(&self, (ticket, text): (u64, String)) -> Result<(), StoreError> {
        self.writer
            .write(ticket, &self.path, text.as_bytes(), true)?;
        Ok(())
    }

    /// From now on the values of the keys `covers` names live in `place`. What stands in the file goes there first;
    /// a value the place does not take stays in the file and counts, and the next call tries again.
    /// Returns how many stayed. Only the first call names the place.
    pub fn protect(&self, place: Arc<dyn ProtectedPlace>, covers: fn(&str) -> bool) -> usize {
        let guard = self.guard.get_or_init(|| Guard::new(place, covers));
        let open: Vec<String> = lock(&self.state)
            .values
            .iter()
            .filter(|(key, value)| (guard.covers)(key) && !is_mark(value))
            .map(|(key, _)| key.clone())
            .collect();
        let mut stayed = 0;
        for key in open {
            let _turn = guard.turn();
            let Some(value) = self.in_file(&key).filter(|v| !is_mark(v)) else {
                continue;
            };
            let Ok(text) = value_to_json(&value).map(|json| json.to_string()) else {
                continue;
            };
            if !guard.set(&key, value, &text) || self.set_in_file(&key, mark()).is_err() {
                stayed += 1;
            }
        }
        stayed
    }

    fn guard_of(&self, key: &str) -> Option<&Guard> {
        self.guard.get().filter(|g| (g.covers)(key))
    }

    /// What the file holds under `key`, [`MARK`] included.
    fn in_file(&self, key: &str) -> Option<Value> {
        lock(&self.state).values.get(key).cloned()
    }

    fn set_in_file(&self, key: &str, value: Value) -> Result<(), StoreError> {
        let rendered = {
            let mut state = lock(&self.state);
            // A value the store already holds (and the file already shows) needs no write: the start of the app sets a
            // dozen defaults it has stored before, and each write is a flushed file.
            if state.values.get(key) == Some(&value)
                && !state.foreign.contains_key(key)
                && self.writer.is_clean()
            {
                return Ok(());
            }
            state.foreign.remove(key);
            state.values.insert(key.to_owned(), value);
            self.render(&state)?
        };
        self.write_out(rendered)
    }

    fn remove_in_file(&self, key: &str) -> Result<(), StoreError> {
        let rendered = {
            let mut state = lock(&self.state);
            let had = state.values.remove(key).is_some() | state.foreign.remove(key).is_some();
            if !had {
                return Ok(());
            }
            self.render(&state)?
        };
        self.write_out(rendered)
    }

    fn set_protected(
        &self,
        guard: &Guard,
        key: &str,
        value: Value,
        text: &str,
    ) -> Result<(), StoreError> {
        let _turn = guard.turn();
        let before = self.in_file(key);
        if before.as_ref().is_some_and(is_mark) && guard.keeps(key, &value) {
            return Ok(());
        }
        // The mark first: a value nobody finds could not be removed either.
        let marked = match &before {
            Some(_) => Ok(()),
            None => self.set_in_file(key, mark()),
        };
        if guard.set(key, value.clone(), text) {
            return marked.and_then(|()| self.set_in_file(key, mark()));
        }
        if before.as_ref().is_some_and(|v| !is_mark(v)) {
            // As before the move: the file keeps it until the place works.
            return self.set_in_file(key, value);
        }
        Err(StoreError::Io(std::io::Error::other(
            "the protected place did not take the value",
        )))
    }
}

fn mark() -> Value {
    Value::Str(MARK.to_owned())
}

fn is_mark(value: &Value) -> bool {
    matches!(value, Value::Str(s) if s == MARK)
}

impl KeyValueStore for JsonFileStore {
    fn get(&self, key: &str) -> Option<Value> {
        let value = self.in_file(key)?;
        match self.guard_of(key) {
            Some(guard) if is_mark(&value) => guard.read(key).ok().flatten(),
            _ => Some(value),
        }
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        let json = value_to_json(&value)?;
        match self.guard_of(key) {
            Some(guard) => self.set_protected(guard, key, value, &json.to_string()),
            None => self.set_in_file(key, value),
        }
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        if let Some(guard) = self.guard_of(key)
            && self.in_file(key).is_some()
        {
            let _turn = guard.turn();
            // The mark last: a start in between still knows that there is something to remove.
            guard.remove(key);
            return self.remove_in_file(key);
        }
        self.remove_in_file(key)
    }
    fn keys(&self) -> Vec<String> {
        lock(&self.state).values.keys().cloned().collect()
    }
    fn is_unreadable(&self, key: &str) -> bool {
        self.guard_of(key).is_some_and(|guard| {
            self.in_file(key).is_some_and(|v| is_mark(&v)) && guard.read(key).is_err()
        })
    }
}
