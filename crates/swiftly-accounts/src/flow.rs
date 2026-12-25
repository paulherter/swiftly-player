//! Account flows on the stored bundles: signing out a revoked account (`AppModel.signOutRevoked`,
//! AppModel.swift:2709) and adding an account (`AppModel.sessionAdopt`, :1174-1217). Pure
//! functions on [`ServerBundles`]; the host reads and writes the secret store around them.

use swiftly_jellyfin::{OwnHeader, OwnHeaders, ServerKind, Session};
use swiftly_net::{ServerMove, Url};

use crate::{Account, ServerBundles, identity_of_address};

/// What happened when a revoked account was signed out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedOutcome {
    /// The user name of the account that was dropped.
    pub dropped_name: String,
    /// The user name of the account that is active now; `None` when none is left (back to the
    /// server sign-in).
    pub now_name: Option<String>,
    /// The key of the account that is active now.
    pub now_key: Option<String>,
}

/// Drops the account `checked_key` whose token the server no longer accepts.
///
/// **Only if this account is still the active one.** The check can be slow; whoever switched
/// to another account in the meantime would otherwise be signed out by its result. Returns
/// `None` (and changes nothing) when `checked_key` is not the active account. Otherwise the next
/// account of the same server takes over, else another server, else none is left.
pub fn sign_out_revoked(all: &mut ServerBundles, checked_key: &str) -> Option<RevokedOutcome> {
    let kind = all.active_kind();
    let bundle = all.active()?;
    if bundle.active_id() != checked_key {
        return None;
    }
    let dropped_name = bundle.active().session.user_name.clone();
    let dropped_url = bundle.active().session.server_url.clone();
    let rest = bundle.removed(checked_key);
    all.set(rest, kind);
    if all.bundle(kind).is_none() {
        all.hold(kind, crate::bundles::Held::Revoked);
    }
    // Also while another server of this kind takes over: the refused one keeps its own way back.
    all.add_hint(
        kind,
        crate::SignInHint {
            server_url: dropped_url,
            user_name: dropped_name.clone(),
        },
    );
    let now = all.active().map(|b| b.active());
    Some(RevokedOutcome {
        dropped_name,
        now_name: now.map(|a| a.session.user_name.clone()),
        now_key: now.map(Account::account_key),
    })
}

/// Whether nobody on this device needs the server any more: what is kept for the server as a whole (own headers, the Seerr
/// set up there, its pictures) may go. `identity` is its [`Account::server_identity`], `address` its address.
///
/// Three things say no: another account there (whatever its kind, and however its address is written), a refused account that
/// waits for its new sign-in there, which still needs the headers, and a list that may not be complete because the vault kept
/// an entry to itself.
#[must_use]
pub fn server_is_unused(all: &ServerBundles, identity: &str, address: &str) -> bool {
    let address = identity_of_address(address);
    let is_it = |a: &str| identity_of_address(a) == address;
    !all.may_lack_accounts()
        && !all
            .kinds()
            .into_iter()
            .filter_map(|k| all.bundle(k))
            .flat_map(|b| b.accounts().iter())
            .any(|a| a.server_identity() == identity || is_it(&a.session.server_url))
        && all
            .sign_in_rows()
            .iter()
            .all(|row| row.hint.as_ref().is_some_and(|h| !is_it(&h.server_url)))
}

/// Whether the stored account `key` is the last one of its server, so that signing it out leaves
/// [`server_is_unused`]. One rule for every device; ask it before the account is removed. `false` for an unknown key.
#[must_use]
pub fn is_last_of_server(all: &ServerBundles, key: &str) -> bool {
    let found = all.kinds().into_iter().find_map(|kind| {
        let bundle = all.bundle(kind)?;
        Some((kind, bundle.account(key)?.clone(), bundle.removed(key)))
    });
    let Some((kind, account, rest)) = found else {
        return false;
    };
    let mut after = all.clone();
    after.set(rest, kind);
    server_is_unused(
        &after,
        &account.server_identity(),
        &account.session.server_url,
    )
}

/// What adding an account did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddOutcome {
    /// There already was a bundle of this kind, so this was a switch between accounts (the
    /// caller cleans up and reloads) and not a first sign-in.
    pub was_switch: bool,
    /// The new account lives at a server none of the stored accounts belongs to.
    pub new_server: bool,
}

/// Records `account` as the active one of its kind (`ServerBundles` + `AccountBundle.record_in`).
/// The same account (same key) is replaced in place.
pub fn add_account(all: &mut ServerBundles, account: Account) -> AddOutcome {
    let kind: ServerKind = account.session.kind;
    let identity = account.server_identity();
    let new_server = !all
        .kinds()
        .into_iter()
        .filter_map(|k| all.bundle(k))
        .flat_map(|b| b.accounts().iter())
        .any(|a| a.server_identity() == identity);
    let (bundle, was_switch) = crate::AccountBundle::record_in(account, all.bundle(kind).cloned());
    all.set(Some(bundle), kind);
    all.switch_to(kind);
    AddOutcome {
        was_switch,
        new_server,
    }
}

/// The address check that led to a sign-in, when the server answered it from another address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameFrom {
    /// The address that was asked.
    pub asked: String,
    /// The own headers typed for this check; empty when none were.
    pub typed: Vec<OwnHeader>,
}

/// The session as it is recorded. What the device keeps for an account (downloads, settings per server) hangs on its address,
/// so a sign-in the check has just led from a known address of the own server to a new one stays with the known address.
/// Everything else, a first sign-in above all, keeps the address it was made at.
///
/// So does someone who is known at the new address and not at the old one: two accounts of one server can stand under both.
///
/// Known is an address with an account or with a refused one in `all`, and `entry`: the address of the row the sign-in was
/// opened from, for a host that keeps those rows itself. Headers typed for the check are registered under the recorded
/// address too; the host stores the table afterwards.
pub fn settle_session(
    all: &ServerBundles,
    mut session: Session,
    came: Option<&CameFrom>,
    entry: Option<&str>,
) -> Session {
    let known = came.and_then(|c| {
        ServerMove::between(&c.asked, &session.server_url).filter(|m| m.own && !m.ask)?;
        let address = known_address(all, session.kind, &c.asked, entry)?;
        let of_the_row =
            entry.is_some_and(|e| identity_of_address(e) == identity_of_address(&address));
        if !of_the_row
            && knows(all, &session, &session.server_url)
            && !knows(all, &session, &address)
        {
            return None;
        }
        Some((address, OwnHeaders::cleaned(&c.typed)))
    });
    if let Some((address, typed)) = known {
        if let (false, Ok(url)) = (typed.is_empty(), Url::parse(&address)) {
            OwnHeaders::set_down(&typed, &url);
        }
        session.server_url = address;
    }
    session
}

/// Whether the person of `session` has an account at `address`, or had one that was refused.
fn knows(all: &ServerBundles, session: &Session, address: &str) -> bool {
    let id = identity_of_address(address);
    let mut accounts = all
        .bundle(session.kind)
        .into_iter()
        .flat_map(|b| b.accounts())
        .map(|a| &a.session);
    accounts.any(|s| s.user_id == session.user_id && identity_of_address(&s.server_url) == id)
        || all
            .hints(session.kind)
            .iter()
            .any(|h| h.user_name == session.user_name && identity_of_address(&h.server_url) == id)
}

/// `asked` as it is written where it is known.
fn known_address(
    all: &ServerBundles,
    kind: ServerKind,
    asked: &str,
    entry: Option<&str>,
) -> Option<String> {
    let id = identity_of_address(asked);
    let accounts = all.bundle(kind).into_iter().flat_map(|b| b.accounts());
    accounts
        .map(|a| a.session.server_url.as_str())
        .chain(all.hints(kind).iter().map(|h| h.server_url.as_str()))
        .chain(entry)
        .find(|address| identity_of_address(address) == id)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(user: &str, server: &str, kind: ServerKind) -> Account {
        Account::new(Session {
            access_token: format!("t-{user}"),
            user_id: format!("id-{user}"),
            user_name: user.into(),
            server_url: server.into(),
            kind,
        })
    }

    fn with(accounts: &[Account]) -> ServerBundles {
        let mut all = ServerBundles::default();
        for a in accounts {
            add_account(&mut all, a.clone());
        }
        all
    }

    /// Several people on a server, its address written in two ways, and a second server.
    #[test]
    fn the_last_account_of_a_server_is_found() {
        let jf = ServerKind::Jellyfin;
        let anna = account("anna", "https://a.example", jf);
        let ben = account("ben", "https://A.example/", jf);
        let cleo = account("cleo", "https://c.example", ServerKind::Emby);
        let all = with(&[anna.clone(), ben.clone(), cleo.clone()]);
        assert!(!is_last_of_server(&all, &anna.account_key()));
        assert!(!is_last_of_server(&all, &ben.account_key()));
        assert!(is_last_of_server(&all, &cleo.account_key()));
        assert!(!is_last_of_server(&all, "nobody"));
        let all = with(&[ben.clone(), cleo]);
        assert!(is_last_of_server(&all, &ben.account_key()));
        assert_eq!(all.bundle(jf).map(|b| b.accounts().len()), Some(1));
    }

    /// A refused account comes back through "sign in again", which needs what is kept for its server.
    #[test]
    fn a_server_that_waits_for_a_new_sign_in_is_not_unused() {
        let jf = ServerKind::Jellyfin;
        let refused = account("anna", "https://a.example", jf);
        let other = account("ben", "https://b.example", jf);
        let mut all = with(&[other.clone(), refused.clone()]);
        assert!(sign_out_revoked(&mut all, &refused.account_key()).is_some());
        assert!(!server_is_unused(
            &all,
            &refused.server_identity(),
            "https://a.example"
        ));
        assert!(is_last_of_server(&all, &other.account_key()));
        // Refused without a word where: it could be any server.
        all.set(None, jf);
        all.mark_revoked(jf, None);
        assert!(!server_is_unused(
            &all,
            "https://b.example",
            "https://b.example"
        ));
    }

    /// A vault that fails says nothing about who is signed in.
    #[test]
    fn a_list_with_gaps_makes_no_account_the_last() {
        struct Locked(crate::MemorySecretStore);
        impl crate::SecretStore for Locked {
            fn get(&self, name: &str) -> Option<String> {
                self.0.get(name)
            }
            fn read(&self, name: &str) -> crate::SecretRead {
                if name == crate::bundle_storage_key(ServerKind::Emby) {
                    return crate::SecretRead::Unreadable;
                }
                self.0
                    .get(name)
                    .map_or(crate::SecretRead::Missing, crate::SecretRead::Value)
            }
            fn set(&self, name: &str, value: &str) {
                self.0.set(name, value);
            }
            fn remove(&self, name: &str) {
                self.0.remove(name);
            }
        }
        let anna = account("anna", "https://a.example", ServerKind::Jellyfin);
        let store = crate::MemorySecretStore::new();
        crate::save_bundles(&store, &with(std::slice::from_ref(&anna)));
        let whole = crate::load_bundles(&store);
        assert!(is_last_of_server(&whole, &anna.account_key()));
        let gaps = crate::load_bundles(&Locked(store));
        assert!(!is_last_of_server(&gaps, &anna.account_key()));
    }

    fn came(asked: &str, typed: &[OwnHeader]) -> CameFrom {
        CameFrom {
            asked: asked.into(),
            typed: typed.to_vec(),
        }
    }

    fn headers(at: &str) -> Vec<OwnHeader> {
        OwnHeaders::registered(&Url::parse(at).unwrap())
    }

    /// Signed in again where the server answers now: the account is the one it was.
    #[test]
    fn a_known_address_stays_when_the_server_answers_from_a_new_one() {
        let (jf, old, new) = (
            ServerKind::Jellyfin,
            "http://known.test:8096",
            "https://known.test",
        );
        let anna = account("anna", old, jf);
        let mut refused = with(std::slice::from_ref(&anna));
        sign_out_revoked(&mut refused, &anna.account_key()).unwrap();
        let again = account("anna", new, jf).session;
        // The address is typed anew, so it need not be written as it is stored.
        let from = came("http://KNOWN.test:8096/", &[]);
        let s = settle_session(&refused, again.clone(), Some(&from), None);
        assert_eq!(s.access_token, again.access_token);
        assert_eq!(Account::new(s).account_key(), anna.account_key());
        // A host that keeps the refused rows itself says which one it was.
        let none = ServerBundles::default();
        let s = settle_session(&none, again, Some(&came(old, &[])), Some(old));
        assert_eq!(s.server_url, old);
    }

    #[test]
    fn a_second_person_is_no_second_server() {
        let (jf, old, new) = (
            ServerKind::Jellyfin,
            "http://second.test:8096",
            "https://second.test",
        );
        let mut all = with(&[account("anna", old, jf)]);
        let ben = account("ben", new, jf).session;
        let ben = settle_session(&all, ben, Some(&came(old, &[])), None);
        assert!(!add_account(&mut all, Account::new(ben)).new_server);
        let accounts = all.bundle(jf).unwrap().accounts();
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].server_identity(), accounts[1].server_identity());
    }

    #[test]
    fn everything_else_keeps_the_address_it_was_made_at() {
        let (jf, old, new) = (
            ServerKind::Jellyfin,
            "http://first.test",
            "https://first.test",
        );
        let known = with(&[account("anna", old, jf)]);
        let none = ServerBundles::default();
        let url = |all: &ServerBundles, at: &str, kind, from: Option<&str>, entry| {
            let from = from.map(|f| came(f, &[]));
            settle_session(all, account("anna", at, kind).session, from.as_ref(), entry).server_url
        };
        // First sign-in.
        assert_eq!(url(&none, new, jf, Some(old), None), new);
        // The check saw no move.
        assert_eq!(url(&known, new, jf, None, Some(old)), new);
        // The row is another server's, or the known one is of another kind.
        let other = Some("http://other.test");
        assert_eq!(url(&none, new, jf, Some(old), other), new);
        assert_eq!(url(&known, new, ServerKind::Emby, Some(old), None), new);
        // Known on another port than the one that was asked.
        let port = with(&[account("anna", "http://first.test:8096", jf)]);
        assert_eq!(url(&port, new, jf, Some(old), None), new);
        assert_eq!(
            url(&port, new, jf, Some("http://first.test:8096"), None),
            "http://first.test:8096"
        );
        // Another name, and another port without https, are not the own server.
        for at in ["https://second.test", "http://first.test:8097"] {
            assert_eq!(url(&known, at, jf, Some(old), Some(old)), at);
        }
        // Never from https back to http.
        let safe = with(&[account("anna", new, jf)]);
        assert_eq!(url(&safe, old, jf, Some(new), None), old);
    }

    /// One server under both addresses: everyone keeps the account they have, somebody new joins the asked one.
    #[test]
    fn two_accounts_of_one_server_under_both_addresses_stay_apart() {
        let (jf, old, new) = (
            ServerKind::Jellyfin,
            "http://both.test",
            "https://both.test",
        );
        let (anna, ben) = (account("anna", old, jf), account("ben", new, jf));
        let mut all = with(&[anna.clone(), ben.clone()]);
        let at = |all: &ServerBundles, user: &str, entry| {
            let s = account(user, new, jf).session;
            settle_session(all, s, Some(&came(old, &[])), entry).server_url
        };
        assert_eq!(at(&all, "anna", None), old);
        assert_eq!(at(&all, "ben", None), new);
        assert_eq!(at(&all, "cleo", None), old);
        // Refused, they are known by their rows.
        sign_out_revoked(&mut all, &ben.account_key()).unwrap();
        assert_eq!(at(&all, "ben", None), new);
        sign_out_revoked(&mut all, &anna.account_key()).unwrap();
        assert_eq!(
            (at(&all, "anna", None), at(&all, "ben", None)),
            (old.into(), new.into())
        );
        // The row that was opened decides.
        assert_eq!(at(&all, "ben", Some(old)), old);
        // The same person under both: the asked one.
        let twice = with(&[anna, account("anna", new, jf)]);
        assert_eq!(at(&twice, "anna", None), old);
    }

    /// Headers typed for the check stand where the account is recorded, stored ones stay, a foreign server gets none.
    #[test]
    fn own_headers_stand_where_the_account_is_recorded() {
        let (jf, old, new) = (
            ServerKind::Jellyfin,
            "http://gate.test",
            "https://gate.test",
        );
        let all = with(&[account("anna", old, jf)]);
        let sign = |at: &str, typed: &[OwnHeader]| {
            let s = account("anna", at, jf).session;
            settle_session(&all, s, Some(&came(old, typed)), None).server_url
        };
        let stored = [OwnHeader::new("X-Gate", "stored")];
        let typed = [OwnHeader::new("X-Gate", "typed")];
        OwnHeaders::set_down(&stored, &Url::parse(old).unwrap());
        assert_eq!(sign(new, &[]), old);
        assert_eq!(headers(old), stored);
        let foreign = "https://elsewhere.test";
        assert_eq!(sign(foreign, &typed), foreign);
        assert!(headers(foreign).is_empty());
        assert_eq!(headers(old), stored);
        assert_eq!(sign(new, &typed), old);
        assert_eq!(headers(old), typed);
        OwnHeaders::set_down(&[], &Url::parse(old).unwrap());
    }

    #[test]
    fn revoked_active_account_is_dropped_and_the_next_takes_over() {
        let (anna, ben) = (
            account("Anna", "http://a:8096", ServerKind::Jellyfin),
            account("Ben", "http://a:8096", ServerKind::Jellyfin),
        );
        let mut all = with(&[anna.clone(), ben.clone()]);
        let out = sign_out_revoked(&mut all, &ben.account_key()).unwrap();
        assert_eq!(out.dropped_name, "Ben");
        assert_eq!(out.now_name.as_deref(), Some("Anna"));
        assert_eq!(all.active().unwrap().accounts().len(), 1);
    }

    #[test]
    fn revoked_answer_for_a_switched_away_account_changes_nothing() {
        let (anna, ben) = (
            account("Anna", "http://a:8096", ServerKind::Jellyfin),
            account("Ben", "http://a:8096", ServerKind::Jellyfin),
        );
        let mut all = with(&[anna.clone(), ben]);
        let before = all.clone();
        assert!(sign_out_revoked(&mut all, &anna.account_key()).is_none());
        assert_eq!(
            all.active().unwrap().accounts(),
            before.active().unwrap().accounts()
        );
        assert_eq!(
            all.active().unwrap().active_id(),
            before.active().unwrap().active_id()
        );
    }

    #[test]
    fn the_last_account_leaves_nobody_signed_in() {
        let anna = account("Anna", "http://a:8096", ServerKind::Jellyfin);
        let mut all = with(std::slice::from_ref(&anna));
        let out = sign_out_revoked(&mut all, &anna.account_key()).unwrap();
        assert_eq!((out.now_name, out.now_key), (None, None));
        assert!(all.is_empty());
    }

    #[test]
    fn after_the_last_one_of_a_kind_another_server_takes_over() {
        let jelly = account("Anna", "http://a:8096", ServerKind::Jellyfin);
        let emby = account("Eva", "http://e:8096", ServerKind::Emby);
        let mut all = with(&[jelly, emby.clone()]);
        assert_eq!(all.active_kind(), ServerKind::Emby);
        let out = sign_out_revoked(&mut all, &emby.account_key()).unwrap();
        assert_eq!(out.now_name.as_deref(), Some("Anna"));
        assert_eq!(all.active_kind(), ServerKind::Jellyfin);
    }

    #[test]
    fn adding_tells_first_sign_in_from_switch_and_new_server() {
        let mut all = ServerBundles::default();
        let first = add_account(
            &mut all,
            account("Anna", "http://a:8096", ServerKind::Jellyfin),
        );
        assert_eq!((first.was_switch, first.new_server), (false, true));
        let same_server = add_account(
            &mut all,
            account("Ben", "http://A:8096/", ServerKind::Jellyfin),
        );
        assert_eq!(
            (same_server.was_switch, same_server.new_server),
            (true, false)
        );
        let other = add_account(
            &mut all,
            account("Cem", "http://b:8096", ServerKind::Jellyfin),
        );
        assert_eq!((other.was_switch, other.new_server), (true, true));
        assert_eq!(all.active().unwrap().active().session.user_name, "Cem");
    }

    #[test]
    fn adding_the_same_account_again_replaces_it() {
        let mut all = ServerBundles::default();
        add_account(
            &mut all,
            account("Anna", "http://a:8096", ServerKind::Jellyfin),
        );
        add_account(
            &mut all,
            account("Anna", "http://a:8096", ServerKind::Jellyfin),
        );
        assert_eq!(all.active().unwrap().accounts().len(), 1);
    }
}
