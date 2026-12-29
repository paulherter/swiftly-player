//! What goes with an account that signs out on this device. At once: its Seerr session and what the caches keep of it. After
//! the last account of a server (`swiftly_accounts::is_last_of_server`) also the own headers, everything of Seerr and the
//! pictures of that server. The headers go only after the server has answered, because the sign-out itself needs them to get
//! through; an app that ends before finishes at the next start.
//!
//! Not for an account the server refused: "sign in again" needs the headers.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use swiftly_accounts::{
    Account, SecretStore, ServerBundles, identity_of_address, load_bundles, server_is_unused,
};
use swiftly_jellyfin::ServerKind;
use swiftly_net::Url;
use swiftly_seerr::SeerrAccess;
use swiftly_settings::{JsonFileStore, KeyValueStore, Value};
use swiftly_vm::{AccountRef, Host, SeerrStash, ViewCache};

use crate::live::Core;

/// The accounts whose sign-out is not finished: account key to [`Leaving`] as JSON. Names and addresses, no secret.
const UNFINISHED: &str = "signOutUnfinished";

/// The accounts whose token the server refused since the app began: nobody signed them out, and what is theirs stays.
static REFUSED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Notes that the server refused the token of the account `key`. Before the account leaves the list: a run of the settings sync
/// may end at any moment.
pub(crate) fn note_refused(key: &str) {
    REFUSED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key.to_owned());
}

/// An account on its way out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Leaving {
    /// Its key in the bundles.
    key: String,
    /// The address of its server.
    server: String,
    /// The server's identity in the bundles.
    identity: String,
    /// The suffix of the server's settings.
    suffix: String,
    user_id: String,
    /// Its token, never written down: after an unfinished sign-out nobody knows it.
    #[serde(skip)]
    token: String,
}

impl Leaving {
    pub(crate) fn of(account: &Account, suffix: &str) -> Self {
        Self {
            key: account.account_key(),
            server: account.session.server_url.clone(),
            identity: account.server_identity(),
            suffix: suffix.to_owned(),
            user_id: account.session.user_id.clone(),
            token: account.session.access_token.clone(),
        }
    }

    fn gone<'a>(&'a self, last: bool, others: &'a [Url]) -> crate::old_sign_ins::Gone<'a> {
        crate::old_sign_ins::Gone {
            key: &self.key,
            user_id: &self.user_id,
            server: &self.server,
            last,
            others,
        }
    }
}

fn unfinished(settings: &JsonFileStore) -> BTreeMap<String, String> {
    match settings.get(UNFINISHED) {
        Some(Value::StrMap(all)) => all,
        _ => BTreeMap::new(),
    }
}

/// An account whose sign-out the last run did not finish must not come back with the take-over from the old app: it leaves the
/// old files first.
pub(crate) fn before_the_take_over(secrets: &dyn SecretStore, settings: &JsonFileStore) {
    let waiting = unfinished(settings);
    if waiting.is_empty() {
        return;
    }
    let all = load_bundles(secrets);
    let others = servers(&all);
    for text in waiting.values() {
        if let Ok(leaving) = serde_json::from_str::<Leaving>(text)
            && !all.any_unreadable()
            && !signed_in(&all, &leaving.key)
        {
            // The rest follows with `Traces::finish_all`, which also asks again for a file that could not be written.
            let gone = leaving.gone(false, &others);
            let dir = crate::store::config_dir();
            crate::old_sign_ins::forget_seerr(&dir, &gone, &[], &[]);
            crate::old_sign_ins::forget_account(&dir, &gone);
        }
    }
}

/// Keeps the Seerr answers of everybody who is here ([`SeerrStash::keep_only`]): of the accounts of a Swiftly Engine, and of the
/// sessions in the settings, parked ones included. While something of that cannot be read, everything stays.
pub(crate) fn keep_seerr_answers(
    secrets: &dyn SecretStore,
    settings: &JsonFileStore,
    cache: &ViewCache,
) {
    SeerrStash::keep_only(cache, || {
        let all = load_bundles(secrets);
        let sessions = seerr_sessions(settings);
        if all.any_unreadable() || sessions.iter().any(|key| settings.is_unreadable(key)) {
            return None;
        }
        let stored: Vec<String> = sessions
            .iter()
            .filter_map(|key| match settings.get(key)? {
                Value::Data(data) => String::from_utf8(data).ok(),
                _ => None,
            })
            .collect();
        Some(SeerrStash::sessions_of(&all, &stored))
    });
}

/// What is kept for the account goes, and nothing of it is kept from now on. Unless it signed in again while the sign-out ran: a
/// sign-in stores the account first and opens its cache then, so one of the two sees the other.
fn close_cache(cache: &ViewCache, secrets: &dyn SecretStore, account: &AccountRef, key: &str) {
    cache.signed_out(account, key);
    if signed_in(&load_bundles(secrets), key) {
        cache.signed_in(&account.base_url, &account.user_id, key);
    }
}

/// The names of the Seerr sessions in the settings.
fn seerr_sessions(settings: &JsonFileStore) -> Vec<String> {
    settings
        .keys()
        .into_iter()
        .filter(|key| ["seerr", "seerrParked"].contains(&key.split('|').next().unwrap_or(key)))
        .collect()
}

/// The places an account leaves something in.
#[derive(Clone)]
pub(crate) struct Traces {
    settings: Arc<JsonFileStore>,
    secrets: Arc<dyn SecretStore>,
    host: Host,
}

impl Traces {
    pub(crate) fn of(core: &Core) -> Self {
        Self {
            settings: Arc::clone(&core.settings),
            secrets: Arc::clone(&core.secrets),
            host: core.host(),
        }
    }

    fn unfinished(&self) -> BTreeMap<String, String> {
        unfinished(&self.settings)
    }

    fn change_unfinished(&self, change: impl FnOnce(&mut BTreeMap<String, String>)) {
        let mut all = self.unfinished();
        change(&mut all);
        let kept = if all.is_empty() {
            self.settings.remove(UNFINISHED)
        } else {
            self.settings.set(UNFINISHED, Value::StrMap(all))
        };
        crate::store::logged(UNFINISHED, kept);
    }

    /// Notes that `leaving` signs out, before it does.
    pub(crate) fn begin(&self, leaving: &Leaving) {
        REFUSED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&leaving.key);
        if let Ok(text) = serde_json::to_string(leaving) {
            self.change_unfinished(|all| drop(all.insert(leaving.key.clone(), text)));
        }
    }

    /// The account stays after all, or nothing is left to do.
    pub(crate) fn end(&self, leaving: &Leaving) {
        self.change_unfinished(|all| drop(all.remove(&leaving.key)));
    }

    /// What goes at once; `all` are the accounts without `leaving`. `false`: a file of the old app could not be written, ask
    /// again at the next start.
    pub(crate) fn clear_account(&self, all: &ServerBundles, leaving: &Leaving) -> bool {
        let last = server_is_unused(all, &leaving.identity, &leaving.server);
        let slot = swiftly_vm::seerr_key(&leaving.suffix);
        let parked = format!("seerrParked{}|{}", leaving.suffix, leaving.key);
        let mut cookies = Vec::new();
        for key in [slot, parked] {
            if (last || self.owns(&key, leaving))
                && let Some(access) = self.session(&key)
            {
                if let Some(cache) = &self.host.cache {
                    SeerrStash::forget(cache, &access.address, &access.cookie);
                }
                cookies.push(access.cookie);
            }
        }
        swiftly_vm::forget_seerr(&*self.settings, &leaving.suffix, &leaving.key, last);
        let cleared = self.clear_old_app(all, leaving, last, &cookies);
        if last {
            self.secrets
                .remove(&swiftly_seerr::legacy_password_slot(&identity_of_address(
                    &leaving.server,
                )));
        }
        let account = AccountRef {
            base_url: leaving.server.clone(),
            user_id: leaving.user_id.clone(),
            token: leaving.token.clone(),
            server_kind: ServerKind::Jellyfin,
            device_id: String::new(),
            plex_machine_id: None,
            plex_account_token: None,
            plex_is_local: None,
        };
        if let Some(cache) = &self.host.cache {
            close_cache(cache, &*self.secrets, &account, &leaving.key);
            keep_seerr_answers(&*self.secrets, &self.settings, cache);
        }
        for key in [account.key(), leaving.key.clone()] {
            swiftly_library::HomeStore::delete(&*self.host.store, &key);
        }
        cleared
    }

    /// The Seerr session under `key`.
    fn session(&self, key: &str) -> Option<SeerrAccess> {
        match self.settings.get(key)? {
            Value::Data(data) => serde_json::from_slice(&data).ok(),
            _ => None,
        }
    }

    /// What the files of the old app hold of the account; `cookies` are the Seerr sessions it had here.
    fn clear_old_app(
        &self,
        all: &ServerBundles,
        leaving: &Leaving,
        last: bool,
        cookies: &[String],
    ) -> bool {
        let (dir, others) = (crate::store::config_dir(), servers(all));
        let gone = leaving.gone(last, &others);
        let sessions = seerr_sessions(&self.settings);
        // Is one of the others' sessions unreadable now, nobody can say that the old one is not theirs.
        let sure = !sessions.iter().any(|key| self.settings.is_unreadable(key));
        let kept: Vec<String> = sessions
            .iter()
            .filter_map(|key| Some(self.session(key)?.cookie))
            .collect();
        let seerr = sure && crate::old_sign_ins::forget_seerr(&dir, &gone, cookies, &kept);
        // The accounts last: they say whose session it was.
        seerr && crate::old_sign_ins::forget_account(&dir, &gone)
    }

    /// Whether the session under `key` is `leaving`'s: its own parked one, or the slot while it holds it.
    fn owns(&self, key: &str, leaving: &Leaving) -> bool {
        key.starts_with("seerrParked")
            || self
                .settings
                .get_string(&format!("seerrOwner{}", leaving.suffix))
                .as_deref()
                == Some(&*leaving.key)
    }

    /// The rest, after the server's answer or at the next start: what the server as a whole left here, if nobody needs it.
    /// `headers_seen`: the count of [`crate::own_headers_kept::changes`] at the sign-out. Did somebody set headers since, a
    /// sign-in is under way, and the next start decides.
    pub(crate) fn finish(&self, leaving: &Leaving, headers_seen: u64) {
        let all = load_bundles(&*self.secrets);
        if signed_in(&all, &leaving.key) {
            self.end(leaving);
            return;
        }
        if all.any_unreadable() {
            return;
        }
        // Once more: an answer that was on its way may have come after the first time.
        let cleared = self.clear_account(&all, leaving);
        if let Some(cache) = &self.host.cache {
            cache.entity_cache().empty_log();
        }
        if server_is_unused(&all, &leaving.identity, &leaving.server) {
            self.forget_passwords(leaving);
            if crate::own_headers_kept::changes() != headers_seen {
                return;
            }
            let others = servers(&all);
            if let Ok(server) = Url::parse(&leaving.server)
                && !(crate::own_headers_kept::forget(&*self.settings, &server, &others)
                    && crate::old_sign_ins::forget_headers(
                        &crate::store::config_dir(),
                        &server,
                        &others,
                    ))
            {
                return;
            }
            swiftly_images::keep_pictures_of(&crate::live::image_folder(), &others);
            let _ = std::fs::remove_dir_all(crate::store::cache_dir().join("nowplaying"));
        }
        if cleared && self.settings.flush().is_ok() && self.secrets.flush() {
            self.end(leaving);
        }
    }

    /// The Seerr passwords of everybody who was signed in at the server once: a refused account whose place somebody else took
    /// never signs out itself.
    fn forget_passwords(&self, leaving: &Leaving) {
        let server = identity_of_address(&leaving.server);
        let names = self.secrets.names().unwrap_or_default();
        // Looked at after the names: a password that a sign-in saves meanwhile is not among them.
        let all = load_bundles(&*self.secrets);
        if !server_is_unused(&all, &leaving.identity, &leaving.server) {
            return;
        }
        for name in names {
            let user = name
                .strip_prefix("seerr|")
                .and_then(|rest| rest.strip_prefix(&*server)?.strip_prefix('|'))
                .and_then(|rest| rest.rsplit_once('|'));
            if user.is_some_and(|(user, _)| swiftly_seerr::password_slot(&server, user) == name) {
                self.secrets.remove(&name);
            }
        }
    }

    /// Finishes at the start what the last run did not get to.
    pub(crate) fn finish_all(&self) {
        for (_, text) in self.unfinished() {
            if let Ok(leaving) = serde_json::from_str::<Leaving>(&text) {
                self.finish(&leaving, crate::own_headers_kept::changes());
            }
        }
    }
}

fn signed_in(all: &ServerBundles, key: &str) -> bool {
    all.kinds()
        .into_iter()
        .filter_map(|kind| all.bundle(kind))
        .any(|b| b.account(key).is_some())
}

/// The servers somebody is signed in on or may sign in to again.
fn servers(all: &ServerBundles) -> Vec<Url> {
    let signed_in = all
        .kinds()
        .into_iter()
        .filter_map(|kind| all.bundle(kind))
        .flat_map(|b| b.accounts().iter())
        .map(|a| a.session.server_url.clone());
    let waiting = all
        .sign_in_rows()
        .into_iter()
        .filter_map(|row| Some(row.hint?.server_url));
    signed_in
        .chain(waiting)
        .filter_map(|address| Url::parse(&address).ok())
        .collect()
}

/// The settings sync brought something for an account that signed out meanwhile: it goes again.
pub(crate) fn clear_late(core: &Core, key: &str, suffix: &str) {
    clear_signed_out(&*core.secrets, &*core.settings, key, suffix);
}

/// [`clear_late`] on the two stores. An account the server refused keeps its Seerr for the new sign-in.
fn clear_signed_out(
    secrets: &dyn SecretStore,
    settings: &dyn KeyValueStore,
    key: &str,
    suffix: &str,
) {
    let all = load_bundles(secrets);
    let refused = REFUSED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(key);
    if refused || signed_in(&all, key) || all.any_unreadable() {
        return;
    }
    // The server part of an account key is its identity.
    let identity = key.rsplit_once('|').map_or(key, |(server, _)| server);
    let last = server_is_unused(&all, identity, suffix.trim_start_matches('|'));
    swiftly_vm::forget_seerr(settings, suffix, key, last);
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_accounts::{MemorySecretStore, add_account, save_bundles};
    use swiftly_jellyfin::Session;
    use swiftly_settings::MemoryStore;

    fn account(who: &str, server: &str) -> Account {
        Account::new(Session {
            access_token: format!("token-{who}"),
            user_id: who.into(),
            user_name: who.into(),
            server_url: server.into(),
            kind: ServerKind::Jellyfin,
        })
    }

    /// `who` in front at `server`, beside `others`, with a Seerr session, its address and the mode.
    fn with_seerr(who: &Account, others: &[&str]) -> (MemorySecretStore, MemoryStore, String) {
        let (secrets, settings) = (MemorySecretStore::new(), MemoryStore::new());
        let server = &who.session.server_url;
        let mut all = ServerBundles::new(Vec::new(), ServerKind::Jellyfin);
        for other in others {
            add_account(&mut all, account(other, server));
        }
        add_account(&mut all, who.clone());
        save_bundles(&secrets, &all);
        let suffix = format!("|{server}");
        let access = SeerrAccess::new("https://seerr.example.de", "connect.sid=made-up", &[]);
        swiftly_vm::store_seerr(&settings, &suffix, Some(&access), 1.0);
        for (name, value) in [
            ("seerrOwner", who.account_key()),
            ("seerrServer", "made-up-address".to_owned()),
            ("seerrModus", "made-up-mode".to_owned()),
        ] {
            let key = format!("{name}{suffix}");
            settings.set(&key, Value::Str(value)).expect("set");
        }
        (secrets, settings, suffix)
    }

    /// The token runs out while the settings sync is on its way: the session, the address and the mode of Seerr wait for the
    /// new sign-in, also when somebody else is signed in at the same server.
    #[test]
    fn a_refused_account_keeps_its_seerr_after_a_run_of_the_sync() {
        for (server, others) in [
            ("https://refused-alone.example.de", &[][..]),
            ("https://refused-of-two.example.de", &["ben"][..]),
        ] {
            let who = account("anna", server);
            let (secrets, settings, suffix) = with_seerr(&who, others);
            let before = settings.keys();
            assert!(crate::live::revoke_active_by_token(&secrets, "token-anna"));
            clear_signed_out(&secrets, &settings, &who.account_key(), &suffix);
            assert_eq!(settings.keys(), before, "{server}");
        }
    }

    /// The sign-out still ends (it read the accounts before) while the same person signs in again: their cache stays in use.
    #[test]
    fn a_sign_in_during_the_end_of_a_sign_out_keeps_its_cache() {
        let cache = swiftly_cache::EntityCache::in_memory(swiftly_cache::CacheConfig::default())
            .map(ViewCache::new)
            .expect("cache");
        let who = account("anna", "https://back.example.de");
        let (session, key) = (&who.session, who.account_key());
        let reference = AccountRef {
            base_url: session.server_url.clone(),
            user_id: session.user_id.clone(),
            token: session.access_token.clone(),
            server_kind: ServerKind::Jellyfin,
            device_id: String::new(),
            plex_machine_id: None,
            plex_account_token: None,
            plex_is_local: None,
        };
        let stores = || {
            let (entities, scope) = (cache.entity_cache(), ViewCache::scope(&reference));
            let row = ("film".to_owned(), b"{}".to_vec());
            let _ = entities.put_entities(&entities.ticket(&scope), "tile", &[row]);
            entities.get_entity(&scope, "tile", "film").is_some()
        };
        let secrets = MemorySecretStore::new();
        close_cache(&cache, &secrets, &reference, &key);
        assert!(!stores(), "signed out");
        let mut all = ServerBundles::new(Vec::new(), ServerKind::Jellyfin);
        add_account(&mut all, who.clone());
        save_bundles(&secrets, &all);
        close_cache(&cache, &secrets, &reference, &key);
        assert!(stores(), "signed in again");
    }

    /// Signed out while the sync is on its way: the session it brought goes again, the address only with the last account.
    #[test]
    fn a_signed_out_account_leaves_no_seerr_behind() {
        for (server, others) in [
            ("https://left-alone.example.de", &[][..]),
            ("https://left-of-two.example.de", &["ben"][..]),
        ] {
            let who = account("anna", server);
            let (secrets, settings, suffix) = with_seerr(&who, others);
            let mut all = load_bundles(&secrets);
            let rest = all
                .bundle(ServerKind::Jellyfin)
                .and_then(|b| b.removed(&who.account_key()));
            all.set(rest, ServerKind::Jellyfin);
            save_bundles(&secrets, &all);
            clear_signed_out(&secrets, &settings, &who.account_key(), &suffix);
            assert_eq!(settings.get(&swiftly_vm::seerr_key(&suffix)), None);
            let address = settings.get(&format!("seerrServer{suffix}"));
            assert_eq!(address.is_some(), !others.is_empty(), "{server}");
        }
    }
}
