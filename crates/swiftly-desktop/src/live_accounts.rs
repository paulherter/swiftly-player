//! The accounts of the real app: the list for the profile hub, switching, and signing one account out. All of it goes
//! through `swiftly-accounts` bundles in the secret store (the same bytes the Swift app writes).

use crate::live::Core;
use std::sync::Arc;
use swiftly_accounts::{ServerBundles, load_bundles, save_bundles, save_or_put_back};
use swiftly_jellyfin::ServerKind;
use swiftly_seerr::{SeerrAccess, SessionOwner};
use swiftly_settings::{KeyValueStore, Value};
use swiftly_vm::Capabilities;

/// One stored account as the screens show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `Account.accountKey`, the identity inside the bundles.
    pub key: String,
    /// The user name.
    pub name: String,
    /// The server address.
    pub server: String,
    /// The kind of server.
    pub kind: ServerKind,
    /// Per-server settings suffix (`Session.serverSuffix`).
    pub suffix: String,
    /// The account in use.
    pub active: bool,
}

impl Entry {
    /// The server part of a per-server settings key (`Session.serverSuffix` without the `|` the sync keys carry): the one
    /// every `server_key(name, server)` reader and writer takes. Handing `suffix` itself to the settings page stored its
    /// per-server values under `name||server`, where the Start page (reading `name|server`) never looked.
    pub fn server_part(&self) -> &str {
        self.suffix.trim_start_matches('|')
    }
}

/// The picture address of one account (see [`Core::avatar_address`]); pure, so it is tested without a secret store.
pub fn avatar_address_of(
    kind: ServerKind,
    server_url: &str,
    token: &str,
    user_id: &str,
    plex_picture: Option<&str>,
) -> Option<String> {
    if kind == ServerKind::Plex {
        return plex_picture.map(str::to_owned);
    }
    let base = swiftly_images::Url::parse(server_url).ok()?;
    swiftly_images::ImageAddress::new(base, Some(token.to_owned()), kind)
        .user(user_id, None, i64::from(crate::hub::AVATAR_EDGE))
        .map(|u| u.to_string())
}

/// The name of a kind of server as the user knows it.
pub fn server_name(kind: ServerKind) -> &'static str {
    match kind {
        ServerKind::Jellyfin => "Jellyfin",
        ServerKind::Emby => "Emby",
        ServerKind::Plex => "Plex",
        ServerKind::Swiftly => "Swiftly",
    }
}

/// What a kind of server can do (`ServerCapability` sets: Jellyfin everything, Emby and Plex neither Seerr nor the
/// settings sync).
pub fn capabilities_of(kind: ServerKind) -> Capabilities {
    match kind {
        ServerKind::Jellyfin | ServerKind::Swiftly => Capabilities::ALL,
        ServerKind::Emby | ServerKind::Plex => Capabilities {
            seerr: false,
            settings_sync: false,
            downloads: true,
        },
    }
}

/// The active account's Seerr suffix, looked up at most once a second ([`Core::seerr_suffix`]).
static SUFFIX: std::sync::Mutex<Option<(std::time::Instant, String)>> = std::sync::Mutex::new(None);

impl Core {
    /// Every stored account of every kind of server, in bundle order.
    pub fn accounts_list(&self) -> Vec<Entry> {
        let all = load_bundles(&*self.secrets);
        let mut out = Vec::new();
        for kind in all.kinds() {
            let Some(bundle) = all.bundle(kind) else {
                continue;
            };
            for a in bundle.accounts() {
                let key = a.account_key();
                let suffix = match (&a.plex, kind) {
                    (Some(p), ServerKind::Plex) => format!("|plex:{}", p.machine_identifier),
                    _ => format!("|{}", a.session.server_url),
                };
                out.push(Entry {
                    active: kind == all.active_kind() && key == bundle.active_id(),
                    name: a.session.user_name.clone(),
                    server: a.session.server_url.clone(),
                    // A Swiftly Engine account lies in the Jellyfin bundle; only its session says what it is.
                    kind: if a.session.kind == ServerKind::Swiftly {
                        ServerKind::Swiftly
                    } else {
                        kind
                    },
                    suffix,
                    key,
                });
            }
        }
        out
    }

    /// The kinds of server whose saved accounts exist but could not be read at this start (u7-1b): the user signs in
    /// to them again. Their entries stay in the store untouched (a healthy bundle is never replaced).
    pub fn needs_sign_in(&self) -> Vec<ServerKind> {
        load_bundles(&*self.secrets).needs_sign_in()
    }

    /// Every server that needs a new sign-in, one row each: two refused servers of one kind are two rows (F-52).
    pub fn sign_in_rows(&self) -> Vec<swiftly_accounts::SignInRow> {
        load_bundles(&*self.secrets).sign_in_rows()
    }

    /// The second line of each of those rows, from the core.
    pub fn sign_in_lines(&self) -> Vec<(swiftly_accounts::SignInRow, String)> {
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        load_bundles(&*self.secrets)
            .sign_in_lines(&swiftly_l10n::error_text::needs_sign_in_label(&tr), &[])
    }

    /// The user signed in through the row of `address`: it is done, also when the server has another address now.
    pub fn forget_sign_in(&self, kind: ServerKind, address: &str) {
        let mut all = load_bundles(&*self.secrets);
        all.forget_sign_in(kind, address);
        save_bundles(&*self.secrets, &all);
    }

    /// The sentence over the rows of the accounts page: the notice of the start, else that a sign-in no longer counts.
    pub fn sign_in_notice(&self) -> Option<String> {
        self.unreadable_notice().or_else(|| {
            let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
            swiftly_l10n::error_text::needs_sign_in_notice(
                &tr,
                !self.sign_in_rows().is_empty(),
                &[],
            )
        })
    }

    /// The shell asks once: did the server refuse the active token since last asked (then the account was dropped, the
    /// server is listed as "Neu anmelden nötig" and the shell opens the accounts page, u7-5b).
    pub fn take_revoked(&self) -> bool {
        self.revoked
            .swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// The session check of the start (like `Kern.sessionApplies` on Apple/Android): asks the server once whether the
    /// active token still applies. Only a 401 counts (the transport reports it like any other 401); no network or a 403
    /// leaves everything as it is. Runs in the background, the answer comes through [`take_revoked`](Self::take_revoked).
    pub fn check_session(&self) {
        let Some(account) = self.account() else {
            return;
        };
        if account.server_kind == ServerKind::Plex {
            return;
        }
        let Ok(client) = self.client_for(&account) else {
            return;
        };
        self.spawn(async move {
            let _ = client.session_applies_still().await;
        });
    }

    /// At the start: a stored Plex address on http outside the home network is chosen anew, because the server may have
    /// https by now. Runs in the background and keeps the new address in the saved account, so the next start uses it.
    /// Nothing found, or no plex.tv: the stored one stays.
    pub fn leave_public_http(&self) {
        let all = load_bundles(&*self.secrets);
        let Some(account) = all.active().map(|b| b.active().clone()) else {
            return;
        };
        let stored = account.session.server_url.clone();
        let Some(plex) = account.plex.clone().filter(|p| p.on_public_http(&stored)) else {
            return;
        };
        let key = account.account_key();
        let (net, secrets) = (Arc::clone(&self.net), Arc::clone(&self.secrets));
        let (identity, sleep) = (self.plex_identity(), self.plex_sleep());
        self.spawn(async move {
            let Some((chosen, token)) =
                crate::signin_flows::plex_address(net, identity, &sleep, &plex).await
            else {
                return;
            };
            let mut all = load_bundles(&*secrets);
            let Some(mut bundle) = all.bundle(ServerKind::Plex).cloned() else {
                return;
            };
            // Signed out or moved in the meantime: nothing to change.
            let Some(mut account) = bundle
                .account(&key)
                .filter(|a| a.session.server_url == stored)
                .cloned()
            else {
                return;
            };
            let before = bundle.active_id().to_owned();
            account.plex = account.plex.map(|p| p.moved(&chosen));
            account.session.server_url = chosen.uri;
            account.session.access_token = token;
            bundle.record(account);
            bundle.switch_to(&before);
            all.set(Some(bundle), ServerKind::Plex);
            save_bundles(&*secrets, &all);
        });
    }

    /// The one-time notice for those accounts, in the language of the system: names every server. `None` when every
    /// saved account could be read.
    pub fn unreadable_notice(&self) -> Option<String> {
        let kinds = self.needs_sign_in();
        if kinds.is_empty() {
            return None;
        }
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        let all = load_bundles(&*self.secrets);
        let (revoked, unreadable): (Vec<ServerKind>, Vec<ServerKind>) =
            kinds.into_iter().partition(|k| all.revoked(*k));
        let names: Vec<&str> = unreadable.iter().map(|k| server_name(*k)).collect();
        swiftly_l10n::error_text::needs_sign_in_notice(&tr, !revoked.is_empty(), &names)
    }

    /// The start decision of the stored accounts (the core's [`StartState`](swiftly_accounts::StartState)).
    pub fn start_state(&self) -> swiftly_accounts::StartState {
        load_bundles(&*self.secrets).start_state()
    }

    /// The profile picture address of the stored account `key` (`AppModel.userImageURL(for:)`): `Users/{id}/Images/Primary`
    /// of the account's own server at 480 px with its token, built by the core's `ImageAddress`. Plex keeps the plex.tv
    /// address from sign-in. `None` for an unknown account, a Plex account without a picture or an unusable address.
    pub fn avatar_address(&self, key: &str) -> Option<String> {
        let all = load_bundles(&*self.secrets);
        let account = all
            .kinds()
            .into_iter()
            .find_map(|kind| all.bundle(kind).and_then(|b| b.account(key)))?;
        avatar_address_of(
            account.session.kind,
            &account.session.server_url,
            &account.session.access_token,
            &account.session.user_id,
            account.plex.as_ref().and_then(|p| p.user_image.as_deref()),
        )
    }

    /// The per-server suffix of the active account (the Seerr session is kept per server and profile); empty without an
    /// account. Also makes the server's Seerr slot the active profile's (`swiftly_vm::scope_seerr`), so a profile never
    /// reads or writes another profile's session. Looked up at most once a second: screens ask every frame and the
    /// accounts sit in the secret store.
    pub fn seerr_suffix(&self) -> String {
        let mut cache = SUFFIX
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, suffix)) = &*cache
            && at.elapsed() < std::time::Duration::from_secs(1)
        {
            return suffix.clone();
        }
        let suffix = self.seerr_suffix_read();
        *cache = Some((std::time::Instant::now(), suffix.clone()));
        suffix
    }

    /// Looked up again now: another account may have become active within the second.
    ///
    /// Read and brought to the front under one lock: a thread that still saw the profile before must not bring it back after
    /// the pages have switched (F-405).
    pub(crate) fn seerr_suffix_renew(&self) {
        let mut cache = SUFFIX
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *cache = Some((std::time::Instant::now(), self.seerr_suffix_read()));
    }

    /// The active account and its Seerr session, both read now: after an answer another one may be active.
    pub(crate) fn seerr_now(&self) -> (Option<Entry>, Option<SeerrAccess>) {
        self.seerr_suffix_renew();
        (self.active_entry(), self.seerr_stored())
    }

    /// The plex.tv token of the active account; `None` for every other kind of server.
    pub(crate) fn plex_account_token(&self) -> Option<String> {
        let all = load_bundles(&*self.secrets);
        let plex = all.active()?.active().plex.clone()?;
        Some(plex.account_token).filter(|t| !t.is_empty())
    }

    /// The first start after an update: every signed-in profile keeps what applied to the whole device before (F-395). Before
    /// anything reads or moves a profile's settings.
    pub(crate) fn inherit_profile_slots(&self) {
        let list = self.accounts_list();
        let Some(active) = list.iter().find(|e| e.active) else {
            return;
        };
        let accounts: Vec<swiftly_vm::SlotAccount> = list
            .iter()
            .map(|e| swiftly_vm::SlotAccount {
                key: e.key.clone(),
                suffix: e.suffix.clone(),
            })
            .collect();
        swiftly_vm::inherit_profile_slots(&*self.settings, &active.key, &accounts);
    }

    fn seerr_suffix_read(&self) -> String {
        let entry = self.active_entry();
        let suffix = entry.as_ref().map(|e| e.suffix.clone()).unwrap_or_default();
        self.seerr_engine
            .follow(entry.as_ref(), || self.account().map(|a| a.token));
        if let Some(e) = &entry {
            swiftly_vm::scope_seerr(&*self.settings, &e.suffix, &e.key);
            // Before the times: they hand slots without an owner to one account only (F-395, F-405).
            self.inherit_profile_slots();
            swiftly_vm::scope_sync_times(&*self.settings, &e.suffix, &e.key);
            swiftly_vm::scope_profile_slots(&*self.settings, &e.suffix, &e.key);
            // The delete lock and the other switches the core keeps are this profile's from now on (F-411).
            self.load_core_switches();
        }
        suffix
    }

    /// Hands the core the switches it keeps itself, as they are stored for the profile in front.
    pub(crate) fn load_core_switches(&self) {
        swiftly_vm::load_core_switches(&swiftly_settings::Settings::new(
            crate::settings_screen::Mem::shared(
                Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>
            ),
        ));
    }

    /// The Seerr session of the active account's server (taken over from the server's other devices by the settings
    /// sync, see `swiftly_vm::StoreSync`). A session kept under the old single key is moved to its server once; it
    /// carries no change time, so whatever the server says about Seerr wins over it.
    pub fn seerr_stored(&self) -> Option<SeerrAccess> {
        let suffix = self.seerr_suffix();
        if let Some(access) = swiftly_vm::stored_seerr(&*self.settings, &suffix) {
            return Some(access);
        }
        let legacy = match self.settings.get("seerr") {
            Some(Value::Data(d)) => serde_json::from_slice::<SeerrAccess>(&d).ok()?,
            _ => return None,
        };
        swiftly_vm::store_seerr(&*self.settings, &suffix, Some(&legacy), 0.0);
        let _ = self.settings.remove("seerr");
        Some(legacy)
    }

    /// The vault name of one account's password for the automatic Seerr sign-in (the core's slot, the same on every host).
    fn seerr_password_slot(server: &str, user: &str) -> String {
        swiftly_seerr::password_slot(&swiftly_accounts::identity_of_address(server), user)
    }

    /// Keeps the account's password in the secret store at the password sign-in, so Seerr signs in without asking.
    /// Never in the settings, the settings sync or a log.
    pub fn seerr_password_remember(&self, server: &str, user: &str, password: &str) {
        if !password.is_empty() && !user.is_empty() {
            self.secrets
                .set(&Self::seerr_password_slot(server, user), password);
            self.seerr_move_retry(server, user);
        }
    }

    /// Where the silent move to https keeps that Seerr refused this account.
    pub(crate) fn seerr_move_slot(server: &str, user: &str) -> String {
        swiftly_seerr::move_refused_slot(&swiftly_accounts::identity_of_address(server), user)
    }

    /// The password was saved again, or the Seerr page opened: the next start tries the move again.
    pub fn seerr_move_retry(&self, server: &str, user: &str) {
        let _ = self.settings.remove(&Self::seerr_move_slot(server, user));
    }

    /// The stored password of one account, read only when a Seerr sign-in is needed.
    pub fn seerr_password(&self, server: &str, user: &str) -> Option<String> {
        self.secrets.get(&Self::seerr_password_slot(server, user))
    }

    /// Deletes it: sign-out, Seerr disconnect, or Seerr refused it.
    pub fn seerr_password_forget(&self, server: &str, user: &str) {
        self.secrets
            .remove(&Self::seerr_password_slot(server, user));
    }

    /// Whether the active account `e` uses another Seerr account than its own, or a session is stored of which nobody knows
    /// whose it is: the media server account then does not sign in to the Seerr at `address` by itself. Requests a Swiftly
    /// Engine answers itself are the account's either way.
    pub(crate) fn seerr_own_account(&self, e: &Entry, address: &str) -> bool {
        if self.lives_at_engine(e) && swiftly_seerr::same_address(&e.server, address) {
            return false;
        }
        let slot = Self::seerr_own_account_slot(&e.server, &e.name);
        match self.settings.get(&slot) {
            Some(Value::Bool(own)) => own,
            _ => self.seerr_owner_open(e),
        }
    }

    /// Nobody noted whose Seerr account the stored session of `e` is (one from an earlier version). The last answer Seerr gave it
    /// may say so, and that is kept then; else `true`. `false` without a session: a new device signs in as ever.
    fn seerr_owner_open(&self, e: &Entry) -> bool {
        let Some(media_user) = self.seerr_media_user(e) else {
            return false;
        };
        let Some(session) = self.seerr_stored().filter(|s| !s.cookie.is_empty()) else {
            return false;
        };
        let owner = self.host().cache.map_or_else(Default::default, |cache| {
            let (address, cookie) = (&session.address, &session.cookie);
            swiftly_vm::SeerrStash::owner_of(&cache, address, cookie, &media_user)
        });
        self.seerr_owner_learn(e, owner);
        owner != SessionOwner::MediaAccount
    }

    /// The user id Seerr would know `e` by. `None` for a server it does not know people of by one: only Jellyfin, and no Swiftly
    /// Engine, which answers requests as the account itself. There everything goes as ever.
    pub(crate) fn seerr_media_user(&self, e: &Entry) -> Option<String> {
        if e.kind != ServerKind::Jellyfin || self.lives_at_engine(e) {
            return None;
        }
        let all = load_bundles(&*self.secrets);
        let user = all.bundle(e.kind)?.account(&e.key)?.session.user_id.clone();
        Some(user).filter(|id| !id.is_empty())
    }

    /// Seerr said whose account the stored session of `e` is. Kept once: what a sign-in noted stands, and an answer that does not
    /// say it changes nothing.
    pub(crate) fn seerr_owner_learn(&self, e: &Entry, owner: SessionOwner) {
        let slot = Self::seerr_own_account_slot(&e.server, &e.name);
        if owner != SessionOwner::Unknown && self.settings.get(&slot).is_none() {
            self.seerr_own_account_set(e, owner == SessionOwner::Another);
        }
    }

    /// Notes whose Seerr account the session of `e` is: `true` another one than the media server account's own.
    pub(crate) fn seerr_own_account_set(&self, e: &Entry, own: bool) {
        let slot = Self::seerr_own_account_slot(&e.server, &e.name);
        crate::store::set_logged(&*self.settings, &slot, Value::Bool(own));
    }

    /// Forgets it, at "disconnect" and a sign-out.
    pub(crate) fn seerr_own_account_forget(&self, e: &Entry) {
        let slot = Self::seerr_own_account_slot(&e.server, &e.name);
        crate::store::logged(&slot, self.settings.remove(&slot));
    }

    /// The app is about to store `access` by itself. With another cookie than the stored one the media server account signed in;
    /// what is noted already stands.
    fn seerr_signed_in_by_itself(&self, access: &SeerrAccess) {
        if self
            .seerr_stored()
            .is_none_or(|old| old.cookie != access.cookie)
            && let Some(e) = self.active_entry()
        {
            self.seerr_owner_learn(&e, SessionOwner::MediaAccount);
        }
    }

    /// Where it is noted for `e`, if Seerr can say it anew: only then may the settings sync forget it. Elsewhere (Plex) the media
    /// server account would sign in by itself again and take the other one's place.
    pub(crate) fn seerr_owner_mark(&self, e: &Entry) -> Option<String> {
        self.seerr_media_user(e)?;
        Some(Self::seerr_own_account_slot(&e.server, &e.name))
    }

    fn seerr_own_account_slot(server: &str, user: &str) -> String {
        swiftly_seerr::own_account_slot(&swiftly_accounts::identity_of_address(server), user)
    }

    /// Keeps (or with `None` drops) the active server's Seerr session; the sync carries it to the other devices.
    pub fn seerr_set(&self, access: Option<&SeerrAccess>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        swiftly_vm::change_seerr(&*self.settings, &self.seerr_suffix(), access, now);
    }

    /// [`Self::seerr_set`] for a session the app made by itself. While the server's Seerr settings are awaited (before the first
    /// answer, or after a sign-out took them off this device), the session is noted as the app's own doing: the settings sync then lets the server's
    /// connection win. A sign-in again to a Seerr a person connected stays the person's.
    pub(crate) fn seerr_set_by_app(&self, access: &SeerrAccess) {
        self.seerr_signed_in_by_itself(access);
        let time = format!("seerrSyncTime{}", self.seerr_suffix());
        let by_person = matches!(self.settings.get(&time), Some(Value::Double(ms)) if ms > 0.0)
            && self
                .seerr_stored()
                .is_some_and(|old| swiftly_seerr::same_address(&old.address, &access.address));
        let awaited = self.active_entry().is_some_and(|e| {
            let store: Arc<dyn KeyValueStore> =
                Arc::<swiftly_settings::JsonFileStore>::clone(&self.settings);
            swiftly_vm::seerr_settings_gone(&swiftly_vm::ProfileStore::new(
                store, &e.suffix, &e.key,
            ))
        });
        if !awaited || by_person {
            return self.seerr_set(Some(access));
        }
        // Below zero from the start: a run of the sync may read it at any moment.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        let own_doing = Value::Double(-(now * 1000.0).round());
        crate::store::set_logged(&*self.settings, &time, own_doing);
        self.seerr_moved(access);
    }

    /// Whether a person disconnected Seerr, here or on another device, and nobody has signed in since: then nothing connects by
    /// itself. A session the app gave up leaves a time below zero instead.
    pub(crate) fn seerr_disconnected(&self) -> bool {
        let time = format!("seerrSyncTime{}", self.seerr_suffix());
        self.seerr_stored().is_none()
            && matches!(self.settings.get(&time), Some(Value::Double(ms)) if ms > 0.0)
    }

    /// Keeps the session of the silent move to https here only, see [`swiftly_vm::move_seerr`].
    pub(crate) fn seerr_moved(&self, access: &SeerrAccess) {
        self.seerr_signed_in_by_itself(access);
        swiftly_vm::move_seerr(&*self.settings, &self.seerr_suffix(), access);
    }

    /// Drops the active server's Seerr session here only, see [`swiftly_vm::drop_seerr`]. The password stays. Nobody knows whose
    /// account it was: noted, or this device would look like a new one from now on and sign in by itself.
    pub(crate) fn seerr_drop(&self) {
        if let Some(e) = self.active_entry()
            && self.seerr_own_account(&e, "")
        {
            self.seerr_own_account_set(&e, true);
        }
        swiftly_vm::drop_seerr(&*self.settings, &self.seerr_suffix());
    }

    /// The active account's entry.
    pub fn active_entry(&self) -> Option<Entry> {
        self.accounts_list().into_iter().find(|e| e.active)
    }

    /// The active account as the settings sync needs it: its entry and its access, from one and the same account. `None` also
    /// when it changed between the two reads; the sync looks again soon.
    pub(crate) fn active_for_sync(&self) -> Option<(Entry, swiftly_vm::AccountRef)> {
        let account = self.account()?;
        let entry = self.active_entry()?;
        (entry.server == account.base_url
            && entry.kind == account.server_kind
            && entry.key.ends_with(&format!("|{}", account.user_id)))
        .then_some((entry, account))
    }

    /// Makes the account `key` the active one. `false` when it is not stored or the choice could not be written (a full disk):
    /// then the account before stays, as on iPhone.
    pub fn switch_account(&self, key: &str) -> bool {
        let Some(e) = self.accounts_list().into_iter().find(|e| e.key == key) else {
            return false;
        };
        let before = load_bundles(&*self.secrets);
        let mut all = before.clone();
        let Some(mut bundle) = all.bundle(e.kind).cloned() else {
            return false;
        };
        bundle.switch_to(key);
        all.set(Some(bundle), e.kind);
        all.switch_to(e.kind);
        save_or_put_back(&*self.secrets, &before, &all)
    }

    /// Removes the account `key`; the next account of its server takes over, else another server, else none is left.
    /// The server is told as well (`removeAndSignOff`: `POST Sessions/Logout` with the account's own token, best effort,
    /// five seconds at most), so the token stops working there.
    ///
    /// `false` when the change could not be written (a full disk): then everything stays as it was, here and at the server.
    /// Otherwise the account would be gone now and signed in again after a restart, without anyone knowing.
    pub fn sign_out_account(&self, key: &str) -> bool {
        let Some(e) = self.accounts_list().into_iter().find(|e| e.key == key) else {
            return true;
        };
        let mut all: ServerBundles = load_bundles(&*self.secrets);
        let session = all
            .bundle(e.kind)
            .and_then(|b| b.account(key))
            .map(|a| a.session.clone());
        let before = load_bundles(&*self.secrets);
        let leaving = all
            .bundle(e.kind)
            .and_then(|b| b.account(key))
            .map(|a| crate::sign_out::Leaving::of(a, &e.suffix));
        let traces = crate::sign_out::Traces::of(self);
        if e.active {
            // Its Seerr session is in its server's slot from here on.
            self.seerr_suffix_renew();
            let _ = self.seerr_stored();
        }
        if let Some(leaving) = &leaving {
            traces.begin(leaving);
        }
        let password = self.seerr_password(&e.server, &e.name);
        // The stored account password for Seerr goes with the account.
        self.seerr_password_forget(&e.server, &e.name);
        let rest = all.bundle(e.kind).and_then(|b| b.removed(key));
        all.set(rest, e.kind);
        if !save_or_put_back(&*self.secrets, &before, &all) {
            if let Some(password) = password {
                self.secrets
                    .set(&Self::seerr_password_slot(&e.server, &e.name), &password);
            }
            if let Some(leaving) = &leaving {
                traces.end(leaving);
            }
            return false;
        }
        // Its download engine stops.
        crate::live_downloads::retire_shared(None);
        if let Some(leaving) = &leaving {
            traces.clear_account(&all, leaving);
        }
        let _ = self
            .settings
            .remove(&Self::seerr_move_slot(&e.server, &e.name));
        self.seerr_own_account_forget(&e);
        let client = session
            .filter(|_| e.kind != ServerKind::Plex)
            .and_then(|session| {
                let client = self.client(&session.server_url, e.kind).ok()?;
                client.set_session(Some(session));
                Some(client)
            });
        let headers_seen = crate::own_headers_kept::changes();
        self.spawn(async move {
            if let Some(client) = client {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(5), client.sign_off())
                    .await;
            }
            if let Some(leaving) = leaving {
                let _ = tokio::task::spawn_blocking(move || traces.finish(&leaving, headers_seen))
                    .await;
            }
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_address_is_the_one_the_core_kept_for_a_refused_server() {
        let store = swiftly_accounts::MemorySecretStore::new();
        let mut all = ServerBundles::default();
        all.mark_revoked(
            ServerKind::Emby,
            Some(swiftly_accounts::SignInHint {
                server_url: "https://emby.example:8920".into(),
                user_name: "ben".into(),
            }),
        );
        save_bundles(&store, &all);
        let rows = load_bundles(&store).sign_in_rows();
        assert_eq!(rows.len(), 1, "Jellyfin was not refused");
        assert_eq!(rows[0].kind, ServerKind::Emby);
        assert_eq!(
            rows[0].hint.as_ref().map(|h| h.server_url.as_str()),
            Some("https://emby.example:8920")
        );
    }

    #[test]
    fn the_user_picture_address_is_the_cores_480_edge_with_the_token() {
        let got = avatar_address_of(
            ServerKind::Jellyfin,
            "https://jf.example.de",
            "TOK",
            "u9",
            None,
        );
        let base = swiftly_images::Url::parse("https://jf.example.de").expect("url");
        let want =
            swiftly_images::ImageAddress::new(base, Some("TOK".into()), ServerKind::Jellyfin)
                .user("u9", None, 480)
                .map(|u| u.to_string());
        assert_eq!(got, want);
        let got = got.expect("address");
        assert!(got.contains("/Users/u9/Images/Primary"), "{got}");
        assert!(
            got.contains("fillWidth=480")
                && got.contains("fillHeight=480")
                && got.contains("quality=90")
        );
        assert!(got.contains("ApiKey=TOK"), "{got}");
    }

    #[test]
    fn plex_keeps_the_plex_tv_address_and_a_bad_server_has_none() {
        assert_eq!(
            avatar_address_of(
                ServerKind::Plex,
                "https://p",
                "t",
                "1",
                Some("https://plex.tv/u/1.png")
            ),
            Some("https://plex.tv/u/1.png".into())
        );
        assert_eq!(
            avatar_address_of(ServerKind::Plex, "https://p", "t", "1", None),
            None
        );
        assert_eq!(
            avatar_address_of(ServerKind::Jellyfin, "not a url", "t", "1", None),
            None
        );
    }
}

#[cfg(test)]
mod server_part_tests {
    use super::*;

    #[test]
    fn the_server_part_has_no_leading_bar() {
        let entry = |suffix: &str| Entry {
            key: "k".into(),
            name: "n".into(),
            server: "http://h:1".into(),
            kind: ServerKind::Jellyfin,
            suffix: suffix.into(),
            active: true,
        };
        assert_eq!(entry("|http://h:1").server_part(), "http://h:1");
        assert_eq!(entry("|plex:abc").server_part(), "plex:abc");
        assert_eq!(
            swiftly_settings::server_key("startReihenfolge", entry("|http://h:1").server_part()),
            "startReihenfolge|http://h:1"
        );
    }
}
