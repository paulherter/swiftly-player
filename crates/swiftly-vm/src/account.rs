use std::fmt;

use swiftly_jellyfin::ServerKind;

/// The account a view model works for. The host reads the token from its secret store and
/// passes it in; the core never stores it.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountRef {
    /// Server address as the user typed it.
    pub base_url: String,
    /// The user id on that server.
    pub user_id: String,
    /// The access token. Never logged: `Debug` hides it.
    pub token: String,
    /// Jellyfin or Emby.
    pub server_kind: ServerKind,
    /// Stable id of this installation.
    pub device_id: String,
    /// Plex only: the machine id of the server (what stays when its address moves).
    pub plex_machine_id: Option<String>,
    /// Plex only: the plex.tv token, needed to ask for the server's addresses again. Never
    /// logged: `Debug` hides it.
    pub plex_account_token: Option<String>,
    /// Plex only: whether `base_url` is in the server's home network, as plex.tv said when it was chosen. `None`: not known,
    /// then the address itself decides ([`Self::is_at_home`]).
    pub plex_is_local: Option<bool>,
}

impl AccountRef {
    /// The key everything remembered per account is filed under across devices (`Session.accountKey`,
    /// the accounts crate's `Account::account_key`): kind prefix, server identity (Plex: the machine) and
    /// user id. The remembered tracks of a series use it, so every platform finds the same entry.
    pub fn storage_key(&self) -> String {
        let (prefix, identity) = match (self.server_kind, &self.plex_machine_id) {
            (ServerKind::Plex, Some(m)) => ("plex:", m.clone()),
            (ServerKind::Plex, None) => (
                "plex:",
                self.base_url
                    .to_lowercase()
                    .trim_end_matches('/')
                    .to_string(),
            ),
            (kind, _) => (
                if kind == ServerKind::Emby {
                    "emby:"
                } else {
                    ""
                },
                self.base_url
                    .to_lowercase()
                    .trim_end_matches('/')
                    .to_string(),
            ),
        };
        format!("{prefix}{identity}|{}", self.user_id)
    }

    /// Whether the address counts as the home network, where http is used as it is. A private address or home name does when
    /// the account does not say.
    pub(crate) fn is_at_home(&self) -> bool {
        self.plex_is_local.unwrap_or_else(|| {
            swiftly_net::Url::parse(&self.base_url)
                .ok()
                .and_then(|u| u.host_str().map(swiftly_net::starts_on_http))
                .unwrap_or(false)
        })
    }

    /// The key of the stored home page preview: address and user, no token
    /// (`Session.accountKey`).
    pub fn key(&self) -> String {
        key_of(&self.base_url, &self.user_id)
    }
}

/// The key of an account from its address as typed and its user id. Everything that is kept per account (the cache
/// scope, the short-term memory of the pages) takes it from here, so an event for the account finds that memory.
pub(crate) fn key_of(base_url: &str, user_id: &str) -> String {
    format!("{base_url}|{user_id}")
}

impl fmt::Debug for AccountRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountRef")
            .field("base_url", &self.base_url)
            .field("user_id", &self.user_id)
            .field("token", &"<hidden>")
            .field("server_kind", &self.server_kind)
            .finish_non_exhaustive()
    }
}
