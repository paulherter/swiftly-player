//! Whose Seerr passwords this device may hold: the accounts of the stored bundles, for
//! [`swiftly_seerr::clear_stray_passwords`].

use swiftly_accounts::{ServerBundles, identity_of_address};
use swiftly_jellyfin::ServerKind;
use swiftly_seerr::PasswordOwner;

/// Every signed-in account a Seerr password may belong to; `None` while the list is not known to be complete (an entry
/// could not be read, or a server waits for a new sign-in and its password with it).
///
/// Apple names a Plex server by its machine, the other hosts by its address: such an account is an owner under both.
pub fn seerr_password_owners(all: &ServerBundles) -> Option<Vec<PasswordOwner>> {
    if !all.is_complete() || !all.sign_in_rows().is_empty() {
        return None;
    }
    let mut owners = Vec::new();
    for kind in all.kinds() {
        for account in all.bundle(kind)?.accounts() {
            let session = &account.session;
            // A Plex profile may have no name; it has no password for Seerr either.
            if kind == ServerKind::Plex && session.user_name.trim().is_empty() {
                continue;
            }
            let mut add = |server: String| {
                owners.push(PasswordOwner {
                    server,
                    user: session.user_name.clone(),
                });
            };
            add(session.server_url.clone());
            let identity = account.server_identity();
            if identity != identity_of_address(&session.server_url) {
                add(identity);
            }
        }
    }
    Some(owners)
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_accounts::{
        Account, AccountBundle, MemorySecretStore, SecretRead, SecretStore, bundle_storage_key,
        load_bundles, save_bundles,
    };
    use swiftly_jellyfin::Session;

    fn account(kind: ServerKind, server: &str, user: &str) -> Account {
        Account::new(Session {
            access_token: "t".into(),
            user_id: format!("id-{user}"),
            user_name: user.into(),
            server_url: server.into(),
            kind,
        })
    }

    fn bundles(all: &[Account]) -> ServerBundles {
        let mut out = ServerBundles::default();
        for a in all {
            let kind = a.session.kind;
            let (one, _) = AccountBundle::record_in(a.clone(), out.bundle(kind).cloned());
            out.set(Some(one), kind);
        }
        out
    }

    fn names(all: &ServerBundles) -> Option<Vec<String>> {
        Some(
            seerr_password_owners(all)?
                .into_iter()
                .map(|o| format!("{} {}", o.server, o.user))
                .collect(),
        )
    }

    /// Every account of every kind counts, not only the active one; a Plex profile without a name does not stop the round.
    #[test]
    fn every_account_of_every_kind_is_an_owner() {
        let all = bundles(&[
            account(ServerKind::Jellyfin, "https://a.example", "Anna"),
            account(ServerKind::Jellyfin, "https://b.example", "ben"),
            account(ServerKind::Emby, "https://c.example", "cem"),
            account(ServerKind::Plex, "https://d.example", ""),
        ]);
        let mut got = names(&all).unwrap();
        got.sort();
        assert_eq!(
            got,
            [
                "https://a.example Anna",
                "https://b.example ben",
                "https://c.example cem"
            ]
        );
        assert_eq!(names(&ServerBundles::default()), Some(vec![]));
    }

    /// A vault that keeps one kind's accounts to itself.
    struct Locked(MemorySecretStore, &'static str);
    impl SecretStore for Locked {
        fn get(&self, name: &str) -> Option<String> {
            (name != self.1).then(|| self.0.get(name)).flatten()
        }
        fn read(&self, name: &str) -> SecretRead {
            if name == self.1 {
                SecretRead::Unreadable
            } else {
                self.0.read(name)
            }
        }
        fn set(&self, name: &str, value: &str) {
            self.0.set(name, value);
        }
        fn remove(&self, name: &str) {
            self.0.remove(name);
        }
    }

    /// One locked kind next to a readable one: the list is not complete, also not once somebody signed in there meanwhile
    /// (red without `is_complete`: that kind has accounts again, but not all of them).
    #[test]
    fn one_locked_bundle_makes_the_list_unknown() {
        let store = MemorySecretStore::new();
        save_bundles(
            &store,
            &bundles(&[
                account(ServerKind::Jellyfin, "https://a.example", "Anna"),
                account(ServerKind::Emby, "https://c.example", "cem"),
            ]),
        );
        let mut all = load_bundles(&Locked(store, bundle_storage_key(ServerKind::Emby)));
        assert!(all.bundle(ServerKind::Jellyfin).is_some());
        assert_eq!(names(&all), None);
        swiftly_accounts::add_account(
            &mut all,
            account(ServerKind::Emby, "https://c.example", "dora"),
        );
        assert!(all.bundle(ServerKind::Emby).is_some());
        assert_eq!(names(&all), None);
    }

    /// A refused account waits for its new sign-in: its password is not a stranger's.
    #[test]
    fn a_server_waiting_for_a_new_sign_in_makes_the_list_unknown() {
        let mut all = bundles(&[account(ServerKind::Jellyfin, "https://a.example", "Anna")]);
        all.note_refused(
            ServerKind::Jellyfin,
            Some(swiftly_accounts::SignInHint {
                server_url: "https://b.example".into(),
                user_name: "ben".into(),
            }),
        );
        assert_eq!(names(&all), None);
    }

    /// Apple keeps a Plex account's password under the server's machine, not its address (`Session.serverIdentity`); the
    /// other hosts use the address. Both are the account's own, a stranger's on that machine is not.
    #[test]
    fn a_plex_password_under_the_machine_or_the_address_is_the_accounts_own() {
        struct Vault(std::cell::RefCell<Vec<String>>);
        impl swiftly_seerr::PasswordVault for Vault {
            fn cleared(&self) -> bool {
                false
            }
            fn set_cleared(&self) {}
            fn names(&self) -> Option<Vec<String>> {
                Some(self.0.borrow().clone())
            }
            fn remove(&self, name: &str) -> bool {
                self.0.borrow_mut().retain(|n| n != name);
                true
            }
        }
        let mut plex = account(
            ServerKind::Plex,
            "https://1-2-3-4.abc.plex.direct:32400",
            "Paula",
        );
        plex.plex =
            serde_json::from_str(r#"{"machineIdentifier":"AbC123","accountToken":"t"}"#).ok();
        assert!(plex.plex.is_some());
        let all = bundles(&[plex]);
        let own = [
            swiftly_seerr::password_slot("plex:AbC123", "Paula"),
            swiftly_seerr::password_slot("https://1-2-3-4.abc.plex.direct:32400", "Paula"),
        ];
        let mut names = own.to_vec();
        names.push(swiftly_seerr::password_slot("plex:AbC123", "somebody"));
        let vault = Vault(names.into());
        assert!(swiftly_seerr::clear_stray_passwords(&vault, || {
            seerr_password_owners(&all)
        }));
        assert_eq!(*vault.0.borrow(), own);
    }

    /// An account signed in while the vault was locked waits beside the bundle; when that entry cannot be read or decoded, the
    /// list lacks it although the bundle itself is fine.
    #[test]
    fn a_waiting_entry_nobody_can_read_makes_the_list_unknown() {
        for (text, locked) in [("{", ""), ("{}", "konten.neu.2")] {
            let store = MemorySecretStore::new();
            save_bundles(
                &store,
                &bundles(&[account(ServerKind::Jellyfin, "https://a.example", "Anna")]),
            );
            store.set("konten.neu.2", text);
            let mut all = load_bundles(&Locked(store, locked));
            assert!(all.bundle(ServerKind::Jellyfin).is_some());
            assert_eq!(names(&all), None, "{text}");
            // Reading again does not forget it; without the entry the list is whole.
            let store = MemorySecretStore::new();
            save_bundles(&store, &all);
            store.set("konten.neu.2", text);
            swiftly_accounts::refresh_bundles(&Locked(store, locked), &mut all);
            assert_eq!(names(&all), None, "{text}");
            let store = MemorySecretStore::new();
            save_bundles(&store, &all);
            swiftly_accounts::refresh_bundles(&store, &mut all);
            assert_eq!(names(&all).map(|n| n.len()), Some(1));
        }
    }
}
