use swiftly_jellyfin::ServerKind;

use crate::bundle::AccountBundle;
use crate::store::kind_name;

/// Where the pointer to the current kind is kept.
pub const POINTER_KEY: &str = "aktiveArt";

pub(crate) const ALL_KINDS: [ServerKind; 3] =
    [ServerKind::Jellyfin, ServerKind::Emby, ServerKind::Plex];

/// Where the bundle of a kind is kept: `konten` stays the Jellyfin bundle.
pub fn bundle_storage_key(kind: ServerKind) -> &'static str {
    match kind {
        // Swiftly Engine accounts live in the Jellyfin bundle; their session blob carries `kind`.
        ServerKind::Jellyfin | ServerKind::Swiftly => "konten",
        ServerKind::Emby => "konten.emby",
        ServerKind::Plex => "konten.plex",
    }
}

/// One bundle of accounts per kind of server, and which kind is current (`ServerBundles`).
#[derive(Debug, Clone, PartialEq)]
pub struct ServerBundles {
    bundles: [Option<AccountBundle>; 3],
    active_kind: ServerKind,
    held: [Option<Held>; 3],
    /// Where a revoked kind was signed in (address and user name), so the sign-in form opens prefilled.
    hints: [Option<SignInHint>; 3],
    /// The kind the stored pointer named when that kind could not be read at load: this run uses
    /// another one, but the pointer stays on it until the user picks a kind himself.
    wished: Option<ServerKind>,
}

/// Where a kind that needs a new sign-in was signed in before: the address and user name of its last account
/// (neither is secret). The shells open the sign-in form with the address filled in (u7-5 prefill).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SignInHint {
    /// The server address of the last account.
    pub server_url: String,
    /// The user name of the last account (may be empty when unknown).
    pub user_name: String,
}

/// What the start of an app finds in the store: the one decision every shell routes by (u7-5 round 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartState {
    /// At least one account can be used: the app opens on it.
    SignedIn,
    /// Nobody can be used, but the store knows servers that need a new sign-in (a refused token, an unreadable or
    /// damaged entry): the shell opens the accounts page with the notice and one row per server, never first run.
    NeedsSignIn(Vec<ServerKind>),
    /// Nothing stored: first run, the server picker.
    FirstRun,
}

/// Why a stored bundle is not in memory although the store has an entry for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// The vault would not hand it out (locked, Keystore error).
    Unreadable,
    /// The text could not be decoded; a copy was set aside.
    Damaged,
    /// The server refused the token of the last account of this kind (401): nothing is stored any more, but the
    /// server stays listed as "Neu anmelden nötig" until the user signs in again (u7-5b).
    Revoked,
}

fn slot(kind: ServerKind) -> usize {
    // Swiftly Engine shares the Jellyfin slot.
    let kind = if kind == ServerKind::Swiftly {
        ServerKind::Jellyfin
    } else {
        kind
    };
    ALL_KINDS.iter().position(|k| *k == kind).unwrap_or(0)
}

impl Default for ServerBundles {
    fn default() -> Self {
        Self::new(Vec::new(), ServerKind::Jellyfin)
    }
}

impl ServerBundles {
    /// From bundles and the wished current kind; falls back to the first kind that has one.
    pub fn new(found: Vec<(ServerKind, AccountBundle)>, active: ServerKind) -> Self {
        let mut bundles = [None, None, None];
        for (k, b) in found {
            bundles[slot(k)] = Some(b);
        }
        let mut s = Self {
            bundles,
            active_kind: active,
            held: [None; 3],
            hints: [None, None, None],
            wished: None,
        };
        if s.bundle(active).is_none()
            && let Some(first) = s.first_kind()
        {
            s.active_kind = first;
        }
        s
    }

    pub(crate) fn hold(&mut self, kind: ServerKind, why: Held) {
        self.held[slot(kind)] = Some(why);
    }

    pub(crate) fn held(&self, kind: ServerKind) -> Option<Held> {
        self.held[slot(kind)]
    }

    /// True when this kind lost its last account because the server refused the token.
    pub fn revoked(&self, kind: ServerKind) -> bool {
        self.held(kind) == Some(Held::Revoked) && self.bundle(kind).is_none()
    }

    pub(crate) fn wish(&mut self, kind: ServerKind) {
        if self.held(kind).is_some() && self.bundle(kind).is_none() {
            self.wished = Some(kind);
        }
    }

    /// The kind the stored pointer must keep naming: the one that was in use but could not be read
    /// (`None` once the user chose a kind or signed in to it again).
    pub(crate) fn wished(&self) -> Option<ServerKind> {
        self.wished.filter(|k| self.bundle(*k).is_none())
    }

    /// Kinds whose stored accounts exist but could not be read at load (vault error or damaged
    /// text): the user must sign in to them again. In the fixed kind order.
    pub fn needs_sign_in(&self) -> Vec<ServerKind> {
        ALL_KINDS
            .into_iter()
            .filter(|k| self.held(*k).is_some() && self.bundle(*k).is_none())
            .collect()
    }

    /// The start decision (see [`StartState`]).
    pub fn start_state(&self) -> StartState {
        if !self.is_empty() {
            return StartState::SignedIn;
        }
        match self.needs_sign_in() {
            kinds if kinds.is_empty() => StartState::FirstRun,
            kinds => StartState::NeedsSignIn(kinds),
        }
    }

    /// The server refused the token of this kind's last account somewhere the shell cannot reach the bundle (a host
    /// that keeps its own copy): the kind loses its bundle and stays listed as "Neu anmelden nötig" (u7-5).
    pub fn mark_revoked(&mut self, kind: ServerKind, hint: Option<SignInHint>) {
        self.set(None, kind);
        self.hold(kind, Held::Revoked);
        self.set_hint(kind, hint);
    }

    pub(crate) fn set_hint(&mut self, kind: ServerKind, hint: Option<SignInHint>) {
        self.hints[slot(kind)] = hint;
    }

    /// Where a kind that needs a new sign-in was signed in before; `None` when unknown (an unreadable or damaged
    /// entry cannot be read) or when the kind does not need a sign-in.
    pub fn sign_in_hint(&self, kind: ServerKind) -> Option<&SignInHint> {
        if self.held(kind).is_some() && self.bundle(kind).is_none() {
            self.hints[slot(kind)].as_ref()
        } else {
            None
        }
    }

    /// True when the kind the user was using could not be read, so this run shows another one.
    pub fn active_was_unreadable(&self) -> bool {
        self.wished().is_some_and(|k| k != self.active_kind)
    }

    pub(crate) fn any_held(&self) -> bool {
        self.held.iter().any(Option::is_some)
    }

    fn first_kind(&self) -> Option<ServerKind> {
        ALL_KINDS.into_iter().find(|k| self.bundle(*k).is_some())
    }

    /// True when no kind has a bundle.
    pub fn is_empty(&self) -> bool {
        self.first_kind().is_none()
    }

    /// The current kind.
    pub fn active_kind(&self) -> ServerKind {
        self.active_kind
    }

    /// The bundle of the current kind.
    pub fn active(&self) -> Option<&AccountBundle> {
        self.bundle(self.active_kind)
    }

    /// The bundle of one kind.
    pub fn bundle(&self, kind: ServerKind) -> Option<&AccountBundle> {
        self.bundles[slot(kind)].as_ref()
    }

    /// Kinds that have accounts, in the fixed order.
    pub fn kinds(&self) -> Vec<ServerKind> {
        ALL_KINDS
            .into_iter()
            .filter(|k| self.bundle(*k).is_some())
            .collect()
    }

    /// Replaces (or with `None` removes) one bundle; if the current kind loses its bundle,
    /// another kind with accounts takes over.
    pub fn set(&mut self, bundle: Option<AccountBundle>, kind: ServerKind) {
        // A kind that has an account again is no longer "Neu anmelden nötig": a stale Revoked hold would put the
        // server back on that list (and keep the stored pointer) when its new last account is removed normally.
        if bundle.is_some() && self.held(kind) == Some(Held::Revoked) {
            self.held[slot(kind)] = None;
        }
        if bundle.is_some() {
            self.hints[slot(kind)] = None;
        }
        self.bundles[slot(kind)] = bundle;
        if self.bundle(self.active_kind).is_none()
            && let Some(other) = self.first_kind()
        {
            self.active_kind = other;
        }
    }

    /// Makes a kind current; ignored when it has no bundle.
    pub fn switch_to(&mut self, kind: ServerKind) {
        if self.bundle(kind).is_some() {
            self.active_kind = kind;
            self.wished = None;
        }
    }

    /// Reads from stored bytes by key. An entry that cannot be decoded counts as missing.
    pub fn load(read: impl Fn(&str) -> Option<Vec<u8>>) -> Self {
        let found = ALL_KINDS
            .into_iter()
            .filter_map(|k| {
                let data = read(bundle_storage_key(k))?;
                Some((k, serde_json::from_slice::<AccountBundle>(&data).ok()?))
            })
            .collect();
        let pointer = read(POINTER_KEY)
            .and_then(|d| String::from_utf8(d).ok())
            .and_then(|t| ALL_KINDS.into_iter().find(|k| kind_name(*k) == t));
        Self::new(found, pointer.unwrap_or(ServerKind::Jellyfin))
    }
}
