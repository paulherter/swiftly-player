//! Clears, once per device, the Seerr passwords earlier versions kept under names of nobody signed in here.
//!
//! Until F-171 a password typed in the Seerr form was kept under the typed name. Under another name than the account's
//! nothing ever read it, and neither "disconnect" nor the sign-out removed it. The host lists the names of its secure store
//! and removes one; which of them go is decided here, the same on every platform.
//!
//! When in doubt everything stays: names or accounts that cannot be read right now, or no account at all, end the round
//! without a removal, and the next start tries again. Nothing here logs or returns a name.

/// First part of every name Seerr keeps something under.
const PREFIX: &str = "seerr|";
/// Last part of a password's name ([`password_slot`](crate::password_slot)). Sessions end otherwise and are never touched.
const SUFFIX: &str = "|passwort";

/// Where the host remembers that this device is done. Belongs to the device: never synced.
pub const STRAY_PASSWORDS_CLEARED: &str = "seerrStrayPasswordsCleared";

/// The host's secure store, as far as clearing needs it. It hands out names only, never a value.
pub trait PasswordVault {
    /// Whether this device is done ([`STRAY_PASSWORDS_CLEARED`]).
    fn cleared(&self) -> bool;
    /// Remembers it.
    fn set_cleared(&self);
    /// The names in the store, more than ours is fine. `None` when they cannot be listed completely: locked, unreadable, or
    /// a store that has no list.
    fn names(&self) -> Option<Vec<String>>;
    /// Removes one entry; `false` when it is still there.
    fn remove(&self, name: &str) -> bool;
}

/// A signed-in account a password may belong to.
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordOwner {
    /// The media server's address.
    pub server: String,
    /// The account's name there.
    pub user: String,
}

/// Removes every Seerr password that belongs to none of the accounts `own` names; `true` when the device is done.
///
/// `own` is asked after the names were listed, so a password saved by a sign-in meanwhile is never among them. It answers
/// `None` when not every stored account could be read.
pub fn clear_stray_passwords(
    vault: &(impl PasswordVault + ?Sized),
    own: impl FnOnce() -> Option<Vec<PasswordOwner>>,
) -> bool {
    if vault.cleared() {
        return true;
    }
    let Some(names) = vault.names() else {
        return false;
    };
    let Some(own) = own() else {
        return false;
    };
    // An account without a name or address cannot be told from a stray one.
    if own.is_empty()
        || own
            .iter()
            .any(|o| server_of(&o.server).is_empty() || user_of(&o.user).is_empty())
    {
        return false;
    }
    let mut all_gone = true;
    for name in names.iter().filter(|n| is_stray(n, &own)) {
        all_gone &= vault.remove(name);
    }
    if all_gone {
        vault.set_cleared();
    }
    all_gone
}

fn is_stray(name: &str, own: &[PasswordOwner]) -> bool {
    let Some(rest) = name
        .strip_prefix(PREFIX)
        .and_then(|n| n.strip_suffix(SUFFIX))
    else {
        return false;
    };
    match rest.split_once('|') {
        Some((server, user)) => !own.iter().any(|o| {
            server_of(&o.server) == server_of(server) && user_of(&o.user) == user_of(user)
        }),
        // One password per server, as the first version kept it: whose it was is unknown, so it stays with a server in use.
        None => !own.iter().any(|o| server_of(&o.server) == server_of(rest)),
    }
}

fn server_of(address: &str) -> String {
    address
        .trim()
        .to_lowercase()
        .trim_end_matches('/')
        .to_owned()
}

fn user_of(name: &str) -> String {
    name.trim().to_lowercase()
}
