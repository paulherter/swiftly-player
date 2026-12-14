//! Typed settings over the host's byte store: one tag byte, then the payload.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use swiftly_settings::{KeyValueStore as TypedKv, StoreError, Value};

use crate::stores::KeyValueStore;

const PREFIX: &str = "setting.";
const INDEX: &str = "setting.index";

/// Typed settings over the byte store: one tag byte, then the payload.
pub(crate) struct TypedStore {
    kv: Arc<dyn KeyValueStore>,
    keys: Mutex<Option<Vec<String>>>,
}

impl TypedStore {
    pub(crate) fn new(kv: Arc<dyn KeyValueStore>) -> Self {
        Self {
            kv,
            keys: Mutex::new(None),
        }
    }

    fn index(&self) -> Vec<String> {
        if let Some(known) = self
            .keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return known;
        }
        // The store is foreign code: read it without holding the lock.
        let loaded: Vec<String> = self
            .kv
            .get(INDEX.to_owned())
            .and_then(|b| String::from_utf8(b).ok())
            .map(|t| t.lines().map(str::to_owned).collect())
            .unwrap_or_default();
        let mut guard = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        guard.get_or_insert(loaded).clone()
    }

    fn save_index(&self, keys: Vec<String>) {
        self.kv.set(INDEX.to_owned(), keys.join("\n").into_bytes());
        *self.keys.lock().unwrap_or_else(PoisonError::into_inner) = Some(keys);
    }
}

fn encode(value: &Value) -> Vec<u8> {
    let (tag, body): (u8, Vec<u8>) = match value {
        Value::Bool(b) => (b'b', vec![u8::from(*b)]),
        Value::Int(i) => (b'i', i.to_le_bytes().to_vec()),
        Value::Double(d) => (b'd', d.to_le_bytes().to_vec()),
        Value::Str(s) => (b's', s.as_bytes().to_vec()),
        Value::Data(d) => (b'x', d.clone()),
        Value::StrList(l) => (b'l', l.join("\u{1f}").into_bytes()),
        Value::StrMap(m) => (
            b'm',
            m.iter()
                .map(|(k, v)| format!("{k}\u{1e}{v}"))
                .collect::<Vec<_>>()
                .join("\u{1f}")
                .into_bytes(),
        ),
    };
    let mut out = vec![tag];
    out.extend(body);
    out
}

fn decode(bytes: &[u8]) -> Option<Value> {
    let (tag, body) = bytes.split_first()?;
    let text = || String::from_utf8(body.to_vec()).ok();
    Some(match tag {
        b'b' => Value::Bool(*body.first()? != 0),
        b'i' => Value::Int(i64::from_le_bytes(body.try_into().ok()?)),
        b'd' => Value::Double(f64::from_le_bytes(body.try_into().ok()?)),
        b's' => Value::Str(text()?),
        b'x' => Value::Data(body.to_vec()),
        b'l' => {
            let t = text()?;
            Value::StrList(if t.is_empty() {
                Vec::new()
            } else {
                t.split('\u{1f}').map(str::to_owned).collect()
            })
        }
        b'm' => {
            let t = text()?;
            let mut map = BTreeMap::new();
            for pair in t.split('\u{1f}').filter(|p| !p.is_empty()) {
                let (k, v) = pair.split_once('\u{1e}')?;
                map.insert(k.to_owned(), v.to_owned());
            }
            Value::StrMap(map)
        }
        _ => return None,
    })
}

impl TypedKv for TypedStore {
    fn get(&self, key: &str) -> Option<Value> {
        decode(&self.kv.get(format!("{PREFIX}{key}"))?)
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        self.kv.set(format!("{PREFIX}{key}"), encode(&value));
        let mut keys = self.index();
        if !keys.iter().any(|k| k == key) {
            keys.push(key.to_owned());
            keys.sort();
            self.save_index(keys);
        }
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.kv.remove(format!("{PREFIX}{key}"));
        let mut keys = self.index();
        if keys.iter().any(|k| k == key) {
            keys.retain(|k| k != key);
            self.save_index(keys);
        }
        Ok(())
    }
    fn keys(&self) -> Vec<String> {
        self.index()
    }
}
