//! The accounts of the real app: the list for the profile hub, switching, and signing one account out. All of it goes
//! through `swiftly-accounts` bundles in the secret store (the same bytes the Swift app writes).

use crate::live::Core;
use swiftly_accounts::{ServerBundles, load_bundles, save_bundles};
use swiftly_jellyfin::ServerKind;
use swiftly_seerr::SeerrAccess;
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
                    kind,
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

    /// The address the refused account of `kind` was signed in at, for the sign-in form (u7-5 prefill).
    pub fn sign_in_address(&self, kind: ServerKind) -> Option<String> {
        sign_in_address_of(&*self.secrets, kind)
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
        static CACHE: std::sync::Mutex<Option<(std::time::Instant, String)>> =
            std::sync::Mutex::new(None);
        let mut cache = CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, suffix)) = &*cache
            && at.elapsed() < std::time::Duration::from_secs(1)
        {
            return suffix.clone();
        }
        let entry = self.active_entry();
        let suffix = entry.as_ref().map(|e| e.suffix.clone()).unwrap_or_default();
        if let Some(e) = &entry {
            swiftly_vm::scope_seerr(&*self.settings, &e.suffix, &e.key);
            swiftly_vm::scope_profile_slots(&*self.settings, &e.suffix, &e.key);
        }
        *cache = Some((std::time::Instant::now(), suffix.clone()));
        suffix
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
        }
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

    /// Keeps (or with `None` drops) the active server's Seerr session; the sync carries it to the other devices.
    pub fn seerr_set(&self, access: Option<&SeerrAccess>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        swiftly_vm::store_seerr(&*self.settings, &self.seerr_suffix(), access, now);
    }

    /// The active account's entry.
    pub fn active_entry(&self) -> Option<Entry> {
        self.accounts_list().into_iter().find(|e| e.active)
    }

    /// Makes the account `key` the active one. `false` when it is not stored.
    pub fn switch_account(&self, key: &str) -> bool {
        let Some(e) = self.accounts_list().into_iter().find(|e| e.key == key) else {
            return false;
        };
        let mut all = load_bundles(&*self.secrets);
        let Some(mut bundle) = all.bundle(e.kind).cloned() else {
            return false;
        };
        bundle.switch_to(key);
        all.set(Some(bundle), e.kind);
        all.switch_to(e.kind);
        save_bundles(&*self.secrets, &all);
        true
    }

    /// Removes the account `key`; the next account of its server takes over, else another server, else none is left.
    /// The server is told as well (`removeAndSignOff`: `POST Sessions/Logout` with the account's own token, best effort,
    /// five seconds at most), so the token stops working there.
    pub fn sign_out_account(&self, key: &str) {
        let Some(e) = self.accounts_list().into_iter().find(|e| e.key == key) else {
            return;
        };
        let mut all: ServerBundles = load_bundles(&*self.secrets);
        let session = all
            .bundle(e.kind)
            .and_then(|b| b.account(key))
            .map(|a| a.session.clone());
        // The stored account password for Seerr goes with the account, and its download engine stops.
        crate::live_downloads::retire_shared(None);
        self.seerr_password_forget(&e.server, &e.name);
        let rest = all.bundle(e.kind).and_then(|b| b.removed(key));
        all.set(rest, e.kind);
        save_bundles(&*self.secrets, &all);
        if let Some(session) = session
            && e.kind != ServerKind::Plex
            && let Ok(client) = self.client(&session.server_url, e.kind)
        {
            client.set_session(Some(session));
            self.spawn(async move {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(5), client.sign_off())
                    .await;
            });
        }
    }
}

/// The address stored with the "needs sign-in" state of `kind`, `None` when the core does not know one.
pub(crate) fn sign_in_address_of(
    secrets: &dyn swiftly_accounts::SecretStore,
    kind: ServerKind,
) -> Option<String> {
    load_bundles(secrets)
        .sign_in_hint(kind)
        .map(|h| h.server_url.clone())
        .filter(|a| !a.is_empty())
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
        assert_eq!(
            sign_in_address_of(&store, ServerKind::Emby).as_deref(),
            Some("https://emby.example:8920")
        );
        assert_eq!(sign_in_address_of(&store, ServerKind::Jellyfin), None);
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
