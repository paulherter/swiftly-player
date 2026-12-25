//! The own headers of all servers between two starts: the table of `swiftly_jellyfin::OwnHeaders` in the settings, whose
//! store keeps it in the protected place (`swiftly_vm::is_protected_setting`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use swiftly_jellyfin::{OwnHeader, OwnHeaders};
use swiftly_net::{ServerMove, Url};
use swiftly_settings::{KeyValueStore, Value};
use swiftly_vm::OWN_HEADERS_KEY;

/// While the stored table could not be read: the servers whose headers were set in this run. What is stored stays untouched
/// until it can be read and both are joined.
static UNREAD: Mutex<Option<Vec<Url>>> = Mutex::new(None);

static CHANGES: AtomicU64 = AtomicU64::new(0);

fn unread() -> std::sync::MutexGuard<'static, Option<Vec<Url>>> {
    UNREAD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How often somebody set headers in this run: who takes them away later looks whether they are still the same ones.
pub(crate) fn changes() -> u64 {
    CHANGES.load(Ordering::SeqCst)
}

/// Registers the stored table at the start. `false`: it is there but cannot be read now, see [`catch_up`].
pub(crate) fn load(settings: &dyn KeyValueStore) -> bool {
    let mut unread = unread();
    if let Some(Value::Str(table)) = settings.get(OWN_HEADERS_KEY) {
        *unread = None;
        OwnHeaders::load(Some(&table));
        return true;
    }
    if settings.is_unreadable(OWN_HEADERS_KEY) {
        *unread = Some(Vec::new());
        return false;
    }
    *unread = None;
    true
}

/// Joins the stored table with what was set meanwhile, once it can be read. `true` when nothing is outstanding.
pub(crate) fn catch_up<S: KeyValueStore + ?Sized>(settings: &S) -> bool {
    let mut unread = unread();
    let Some(changed) = &*unread else {
        return true;
    };
    let stored = settings.get(OWN_HEADERS_KEY);
    if stored.is_none() && settings.is_unreadable(OWN_HEADERS_KEY) {
        return false;
    }
    if let Some(Value::Str(table)) = stored {
        OwnHeaders::join(&table, changed);
    }
    let changed = !changed.is_empty();
    *unread = None;
    drop(unread);
    if changed {
        save(settings);
    }
    true
}

/// Registers the headers for the server at `base` (the transport adds them to every request to that server; an empty list
/// takes the server out) and keeps the table of all servers.
pub(crate) fn keep<S: KeyValueStore + ?Sized>(settings: &S, headers: &[OwnHeader], base: &Url) {
    CHANGES.fetch_add(1, Ordering::SeqCst);
    OwnHeaders::set_down(headers, base);
    if let Some(changed) = &mut *unread() {
        changed.push(base.clone());
    }
    if catch_up(settings) {
        save(settings);
    } else {
        crate::crash::note_error(
            "settings write failed",
            "the own headers cannot be read now",
        );
    }
}

/// [`OwnHeaders::settled`] after a check of `asked`, with what it changed kept.
pub(crate) fn settled<S: KeyValueStore + ?Sized>(
    settings: &S,
    asked: &str,
    moved: Option<&ServerMove>,
    typed: bool,
    before: Option<Vec<OwnHeader>>,
) -> String {
    let held: Vec<(Url, Vec<OwnHeader>)> = [Some(asked), moved.map(|m| m.to.as_str())]
        .into_iter()
        .flatten()
        .filter_map(|address| Url::parse(address).ok())
        .map(|url| (url.clone(), OwnHeaders::registered(&url)))
        .collect();
    let address = OwnHeaders::settled(asked, moved, typed, before);
    for (url, was) in held {
        let now = OwnHeaders::registered(&url);
        if now != was {
            keep(settings, &now, &url);
        }
    }
    address
}

/// Forgets the headers of a server nobody needs any more; `others` are the servers still in use. `false` while the stored
/// table cannot be read: ask again at a later start.
pub(crate) fn forget(settings: &dyn KeyValueStore, server: &Url, others: &[Url]) -> bool {
    if !catch_up(settings) {
        return false;
    }
    if OwnHeaders::forget_server(server, others) {
        return save(settings);
    }
    true
}

/// Without any headers there is no entry: its presence alone says that there are some (`crate::local_address`).
fn save<S: KeyValueStore + ?Sized>(settings: &S) -> bool {
    if OwnHeaders::is_empty() {
        crate::store::logged(OWN_HEADERS_KEY, settings.remove(OWN_HEADERS_KEY))
    } else {
        crate::store::set_logged(settings, OWN_HEADERS_KEY, Value::Str(OwnHeaders::store()))
    }
}
