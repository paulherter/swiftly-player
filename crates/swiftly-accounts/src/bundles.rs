use swiftly_jellyfin::ServerKind;

use crate::account::identity_of_address;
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
    /// The servers of each kind whose last account was refused (address and user name, the latest last): every one of
    /// them keeps its own way back, also while another server of the same kind is signed in (F-52).
    hints: [Vec<SignInHint>; 3],
    /// The kind the stored pointer named when that kind could not be read at load: this run uses
    /// another one, but the pointer stays on it until the user picks a kind himself.
    wished: Option<ServerKind>,
    /// The waiting entries of each kind (`<key>.neu`, `<key>.neu.2`, ...) this run may replace: the ones it read, and the free one
    /// it writes to. One an earlier run left behind and nobody can read is not among them.
    waiting: [Vec<u8>; 3],
    /// A waiting entry was there but could not be read or decoded: its accounts are missing here.
    waiting_unread: bool,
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

/// One server that needs a new sign-in, for a list with one row per server ([`ServerBundles::sign_in_rows`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInRow {
    /// The kind of server.
    pub kind: ServerKind,
    /// Where it was signed in; `None` when the store cannot say (an unreadable or damaged entry, an old marker).
    pub hint: Option<SignInHint>,
}

impl SignInRow {
    /// What a list tells this row from the others by. There is one row per server, so the kind and the address are enough,
    /// and the key stays with its server when another row goes.
    pub fn row_key(&self) -> String {
        let address = self.hint.as_ref().map_or("", |h| h.server_url.as_str());
        format!("{:?}|{address}", self.kind)
    }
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
            hints: Default::default(),
            wished: None,
            waiting: Default::default(),
            waiting_unread: false,
        };
        if s.bundle(active).is_none()
            && let Some(first) = s.first_kind()
        {
            s.active_kind = first;
        }
        s
    }

    pub(crate) fn hold(&mut self, kind: ServerKind, why: Held) {
        // A refused token says nothing about the accounts the vault still keeps to itself: as "revoked" the next save
        // would delete them.
        if why == Held::Revoked && self.held(kind) == Some(Held::Unreadable) {
            return;
        }
        self.held[slot(kind)] = Some(why);
    }

    pub(crate) fn held(&self, kind: ServerKind) -> Option<Held> {
        self.held[slot(kind)]
    }

    /// The waiting entries of this kind this run may replace; it writes to the first one. Empty: none.
    pub(crate) fn set_waiting(&mut self, kind: ServerKind, mut entries: Vec<u8>) {
        let mut seen = Vec::new();
        entries.retain(|n| {
            let new = !seen.contains(n);
            seen.push(*n);
            new
        });
        self.waiting[slot(kind)] = entries;
    }

    pub(crate) fn waiting(&self, kind: ServerKind) -> &[u8] {
        &self.waiting[slot(kind)]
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
        match hint {
            Some(h) => self.add_hint(kind, h),
            None => self.hints[slot(kind)].clear(),
        }
    }

    /// Remembers a refused server. One that is signed in with another account needs no way back; one that is already
    /// listed moves to the end. plex.tv signs in without an address, so Plex keeps only the latest.
    pub(crate) fn add_hint(&mut self, kind: ServerKind, hint: SignInHint) {
        if self.signed_in_at(kind, &hint.server_url) {
            return;
        }
        let list = &mut self.hints[slot(kind)];
        if kind == ServerKind::Plex {
            list.clear();
        }
        let id = identity_of_address(&hint.server_url);
        list.retain(|h| identity_of_address(&h.server_url) != id);
        list.push(hint);
    }

    /// The refused servers of a kind, the latest last.
    pub(crate) fn hints(&self, kind: ServerKind) -> &[SignInHint] {
        &self.hints[slot(kind)]
    }

    fn signed_in_at(&self, kind: ServerKind, address: &str) -> bool {
        let id = identity_of_address(address);
        self.bundle(kind).is_some_and(|b| {
            b.accounts()
                .iter()
                .any(|a| identity_of_address(&a.session.server_url) == id)
        })
    }

    /// Every server that needs a new sign-in, one row each, in the fixed kind order.
    pub fn sign_in_rows(&self) -> Vec<SignInRow> {
        let unknown = self.needs_sign_in();
        ALL_KINDS
            .into_iter()
            .flat_map(|kind| {
                let mut rows: Vec<SignInRow> = self
                    .hints(kind)
                    .iter()
                    .map(|h| SignInRow {
                        kind,
                        hint: Some(h.clone()),
                    })
                    .collect();
                if rows.is_empty() && unknown.contains(&kind) {
                    rows.push(SignInRow { kind, hint: None });
                }
                rows
            })
            .collect()
    }

    /// The rows as a list shows them, each with its second line: `label`, then who was signed in and where, as far as it is
    /// known (F-263: the row said only "Jellyfin", nobody could tell whose sign-in was gone). `elsewhere` names the servers
    /// a host keeps signed in outside this store (Android's own list); a row of one of them is done.
    pub fn sign_in_lines(
        &self,
        label: &str,
        elsewhere: &[(ServerKind, String)],
    ) -> Vec<(SignInRow, String)> {
        let mut rows = self.sign_in_rows();
        rows.retain(|r| {
            let Some(hint) = &r.hint else { return true };
            let id = identity_of_address(&hint.server_url);
            !elsewhere
                .iter()
                .any(|(k, url)| slot(*k) == slot(r.kind) && identity_of_address(url) == id)
        });
        rows.into_iter()
            .map(|r| {
                let (user, url) = r
                    .hint
                    .as_ref()
                    .map_or(("", ""), |h| (h.user_name.trim(), h.server_url.trim()));
                let under = [label, user, url]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" \u{b7} ");
                (r, under)
            })
            .collect()
    }

    /// The server refused an account a host has already signed out itself. Unlike [`Self::mark_revoked`] the other
    /// accounts of the kind stay: only the refused server is listed.
    pub fn note_refused(&mut self, kind: ServerKind, hint: Option<SignInHint>) {
        if self.bundle(kind).is_none() {
            self.hold(kind, Held::Revoked);
        }
        if let Some(h) = hint {
            self.add_hint(kind, h);
        }
    }

    /// The user signed in through the row of `address`, perhaps at the server's new address: that row is done. Plex has
    /// one row and signs in without an address, so any Plex sign-in ends it.
    pub fn forget_sign_in(&mut self, kind: ServerKind, address: &str) {
        let id = identity_of_address(address);
        self.hints[slot(kind)]
            .retain(|h| kind != ServerKind::Plex && identity_of_address(&h.server_url) != id);
        if self.hints(kind).is_empty() && self.held(kind) == Some(Held::Revoked) {
            self.held[slot(kind)] = None;
        }
    }

    /// Where a kind that needs a new sign-in was signed in before; `None` when unknown (an unreadable or damaged
    /// entry cannot be read) or when the kind does not need a sign-in.
    pub fn sign_in_hint(&self, kind: ServerKind) -> Option<&SignInHint> {
        if self.held(kind).is_some() && self.bundle(kind).is_none() {
            self.hints[slot(kind)].last()
        } else {
            None
        }
    }

    /// True when the kind the user was using could not be read, so this run shows another one.
    pub fn active_was_unreadable(&self) -> bool {
        self.wished().is_some_and(|k| k != self.active_kind)
    }

    /// True while the vault keeps the stored accounts of some kind to itself (see [`refresh_bundles`](crate::refresh_bundles)).
    pub fn any_unreadable(&self) -> bool {
        self.held.contains(&Some(Held::Unreadable))
    }

    pub(crate) fn miss_waiting(&mut self) {
        self.waiting_unread = true;
    }

    /// True when every stored account is here: no kind is held back, and no entry with waiting accounts was passed over. For
    /// whoever removes what belongs to none of them.
    pub fn is_complete(&self) -> bool {
        !self.any_held() && !self.waiting_unread
    }

    /// True while accounts may be stored that are not in this list: an entry the vault keeps to itself or that is damaged. A
    /// refused server is none, its account is gone.
    pub(crate) fn may_lack_accounts(&self) -> bool {
        self.waiting_unread
            || self
                .held
                .iter()
                .any(|h| matches!(h, Some(Held::Unreadable | Held::Damaged)))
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
        let count = |b: Option<&AccountBundle>| b.map_or(0, |b| b.accounts().len());
        let added = count(bundle.as_ref()) > count(self.bundle(kind));
        // Accounts next to a bundle nobody can read need a waiting entry; without a known free one it is the first.
        if bundle.is_some()
            && self.held(kind) == Some(Held::Unreadable)
            && self.waiting(kind).is_empty()
        {
            self.waiting[slot(kind)].push(1);
        }
        self.bundles[slot(kind)] = bundle;
        // A server with an account again needs no way back; the other refused ones of its kind keep theirs.
        let mut hints = std::mem::take(&mut self.hints[slot(kind)]);
        hints.retain(|h| !self.signed_in_at(kind, &h.server_url));
        if kind == ServerKind::Plex && added {
            hints.clear();
        }
        // The kind's last account was signed out while another of its servers still waits for a sign-in.
        if self.bundle(kind).is_none() && !hints.is_empty() && self.held(kind).is_none() {
            self.held[slot(kind)] = Some(Held::Revoked);
        }
        self.hints[slot(kind)] = hints;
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
