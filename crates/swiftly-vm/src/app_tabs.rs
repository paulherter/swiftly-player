//! The app's tab layout as ONE state.
//!
//! The list of tabs and the number on the Downloads tab (or, with Live TV, on the profile
//! picture) come from here; the shells only draw them. The logic of the Swift
//! `Region.visibleOnes(downloads:wide:watchlist:hidden:)` (`Sources/Shared/Style.swift:2225`) lives
//! here for the case without Live TV and is pinned by a golden in `tests/app_tabs.rs`.
//!
//! * Live TV off or unavailable: [`TabLayout::Standard`], the tabs as they were before.
//! * Live TV on (the server offers it AND the user's setting `liveAktiv` is on):
//!   [`TabLayout::WithLiveTv`], the Live TV tab takes the slot of Downloads, Downloads open from
//!   the profile and the profile picture carries the count.
//!
//! One [`reduce`] takes an input change and returns the next state; the selected tab is kept
//! when it still exists, a selected Downloads tab moves to [`AppTab::Profile`], any other tab
//! that vanished falls back to [`AppTab::Start`].
//!
//! The settings key `liveAktiv` (default on, synced) is the source of [`TabInputs::live_enabled`]:
//! [`live_enabled_from`] reads it and [`with_live_setting`] fills the inputs; a host feeds a change
//! of the key back as `TabsIntent::LiveEnabled(live_enabled_from(&settings))`. [`reduce`] itself
//! stays pure and never reads a store.

use std::collections::BTreeSet;

use swiftly_livetv::GuideFailure;
use swiftly_settings::{KeyValueStore, Settings, keys};

/// A place of the app's main navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppTab {
    /// Home.
    Start,
    /// Movie libraries.
    Movies,
    /// Series libraries.
    Series,
    /// The watchlist (a tab in the wide layout only).
    Watchlist,
    /// The download list: a tab without Live TV, a page inside the profile with it.
    Downloads,
    /// Live TV: takes the slot of Downloads.
    LiveTv,
    /// Search, always the last tab.
    Search,
    /// The profile page. It is never a tab of the bar; it is where a moved Downloads opens from.
    Profile,
}

/// How many titles are queued or loading (`StoragePart::active` of the downloads view model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ActiveDownloads(pub u32);

/// Everything the tab layout depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabInputs {
    /// The server offers Live TV (from `LiveSource::availability`, re-read on server switch and
    /// sign-in).
    pub live_available: bool,
    /// The user's setting `liveAktiv` (default on).
    pub live_enabled: bool,
    /// The wide layout (sidebar): the only one with a watchlist tab.
    pub wide: bool,
    /// The watchlist is switched on in Appearance.
    pub watchlist: bool,
    /// Downloads are switched on (`downloadsAn`).
    pub downloads_on: bool,
    /// Tabs the user hid.
    pub hidden: BTreeSet<AppTab>,
    /// Titles queued or loading.
    pub active_downloads: ActiveDownloads,
}

impl Default for TabInputs {
    /// The app's defaults: no Live TV known yet, `liveAktiv` on, narrow, watchlist on, downloads off.
    fn default() -> Self {
        Self {
            live_available: false,
            live_enabled: true,
            wide: false,
            watchlist: true,
            downloads_on: false,
            hidden: BTreeSet::new(),
            active_downloads: ActiveDownloads(0),
        }
    }
}

/// Which tab set is in use and where the download count shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabLayout {
    /// Without Live TV: the Downloads tab (when downloads are on and not hidden) carries the count.
    Standard {
        /// Running or queued titles while there are any and the Downloads tab is in the bar.
        downloads_badge: Option<u32>,
    },
    /// With Live TV: Live TV in the Downloads slot, the count on the profile picture.
    WithLiveTv {
        /// Running or queued titles while there are any and downloads are on.
        profile_badge: Option<u32>,
    },
}

/// What changes the layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabsIntent {
    /// The server offers Live TV or not.
    LiveAvailability(bool),
    /// The setting `liveAktiv`.
    LiveEnabled(bool),
    /// Wide layout or not.
    Wide(bool),
    /// The watchlist setting.
    Watchlist(bool),
    /// The downloads setting.
    DownloadsOn(bool),
    /// The hidden tabs, replaced as a whole.
    Hidden(BTreeSet<AppTab>),
    /// The number of queued or loading titles.
    ActiveDownloads(ActiveDownloads),
    /// The user picks a tab (or the profile).
    Select(AppTab),
}

/// Inputs, the layout derived from them and the selected tab. Only [`reduce`] changes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppTabsState {
    inputs: TabInputs,
    layout: TabLayout,
    selected: AppTab,
}

impl AppTabsState {
    /// The state for the given inputs, with [`AppTab::Start`] selected.
    #[must_use]
    pub fn new(inputs: TabInputs) -> Self {
        let layout = layout_for(&inputs);
        Self {
            inputs,
            layout,
            selected: AppTab::Start,
        }
    }

    /// The tabs of the bar, in order. Never contains [`AppTab::Profile`].
    #[must_use]
    pub fn tabs(&self) -> Vec<AppTab> {
        tabs_for(&self.inputs)
    }

    /// The layout (and with it where the download count shows).
    #[must_use]
    pub fn layout(&self) -> TabLayout {
        self.layout
    }

    /// The selected tab: one of [`Self::tabs`] or [`AppTab::Profile`].
    #[must_use]
    pub fn selected(&self) -> AppTab {
        self.selected
    }

    /// The inputs the state was derived from.
    #[must_use]
    pub fn inputs(&self) -> &TabInputs {
        &self.inputs
    }
}

/// The setting `liveAktiv` (default on).
#[must_use]
pub fn live_enabled_from<S: KeyValueStore>(settings: &Settings<S>) -> bool {
    settings.get(&keys::LIVE_AKTIV)
}

/// The inputs with `live_enabled` read from the setting `liveAktiv`.
#[must_use]
pub fn with_live_setting<S: KeyValueStore>(
    mut inputs: TabInputs,
    settings: &Settings<S>,
) -> TabInputs {
    inputs.live_enabled = live_enabled_from(settings);
    inputs
}

/// Live TV is on for this user: the server offers it AND the setting is on.
fn live_on(inputs: &TabInputs) -> bool {
    inputs.live_available && inputs.live_enabled
}

/// The tab list for the inputs.
///
/// Without Live TV this is `Region.visibleOnes`: Start, Movies, Series, the watchlist when wide
/// and switched on, Downloads when downloads are on, Search, minus the hidden ones. With Live TV
/// the Downloads slot holds Live TV instead, whether or not downloads are on.
#[must_use]
pub fn tabs_for(inputs: &TabInputs) -> Vec<AppTab> {
    let mut list = vec![AppTab::Start, AppTab::Movies, AppTab::Series];
    if inputs.wide && inputs.watchlist {
        list.push(AppTab::Watchlist);
    }
    if live_on(inputs) {
        list.push(AppTab::LiveTv);
    } else if inputs.downloads_on {
        list.push(AppTab::Downloads);
    }
    list.push(AppTab::Search);
    list.retain(|t| !inputs.hidden.contains(t));
    list
}

/// The layout for the inputs, with the count where it shows.
#[must_use]
pub fn layout_for(inputs: &TabInputs) -> TabLayout {
    let count = Some(inputs.active_downloads.0).filter(|n| *n > 0);
    if live_on(inputs) {
        TabLayout::WithLiveTv {
            profile_badge: count.filter(|_| inputs.downloads_on),
        }
    } else {
        let tab_shown = inputs.downloads_on && !inputs.hidden.contains(&AppTab::Downloads);
        TabLayout::Standard {
            downloads_badge: count.filter(|_| tab_shown),
        }
    }
}

/// The tab a wish ends up on: itself when the bar offers it (or it is the profile), Downloads
/// inside the profile when Live TV took its slot, otherwise Start (the first tab of the bar when
/// Start is hidden, the profile when the bar is empty).
fn resolve(inputs: &TabInputs, wish: AppTab) -> AppTab {
    let tabs = tabs_for(inputs);
    if wish == AppTab::Profile || tabs.contains(&wish) {
        wish
    } else if wish == AppTab::Downloads && live_on(inputs) && inputs.downloads_on {
        AppTab::Profile
    } else {
        tabs.first().copied().unwrap_or(AppTab::Profile)
    }
}

/// Applies one change: updates the input, derives the layout and keeps or moves the selection.
#[must_use]
pub fn reduce(state: AppTabsState, intent: TabsIntent) -> AppTabsState {
    let AppTabsState {
        mut inputs,
        selected,
        ..
    } = state;
    let wish = match intent {
        TabsIntent::LiveAvailability(v) => {
            inputs.live_available = v;
            selected
        }
        TabsIntent::LiveEnabled(v) => {
            inputs.live_enabled = v;
            selected
        }
        TabsIntent::Wide(v) => {
            inputs.wide = v;
            selected
        }
        TabsIntent::Watchlist(v) => {
            inputs.watchlist = v;
            selected
        }
        TabsIntent::DownloadsOn(v) => {
            inputs.downloads_on = v;
            selected
        }
        TabsIntent::Hidden(set) => {
            inputs.hidden = set;
            selected
        }
        TabsIntent::ActiveDownloads(n) => {
            inputs.active_downloads = n;
            selected
        }
        TabsIntent::Select(tab) => tab,
    };
    AppTabsState {
        layout: layout_for(&inputs),
        selected: resolve(&inputs, wish),
        inputs,
    }
}

/// Where the last known "the server offers Live TV" is kept (one small value per server and user). A host
/// store with plain bytes fits; the value survives a restart, so a cold start offline still knows.
pub trait OfferStore {
    /// The bytes under `key`, `None` if never set.
    fn get(&self, key: &str) -> Option<Vec<u8>>;
    /// Stores (replaces) the bytes under `key`.
    fn set(&self, key: &str, value: Vec<u8>);
}

/// The scope the remembered Live TV answer is kept under: server and user. Live TV is a right of the
/// user (Jellyfin `EnableLiveTvAccess`), so a second profile on the same server must not read the
/// first one's answer when the server cannot be reached.
pub fn live_offer_scope(server: &str, user_id: &str) -> String {
    format!("{server}#{user_id}")
}

/// Whether the server offers Live TV, given the answer of the availability check.
///
/// A real answer (offered, or "no Live TV" / "needs Premiere") is stored for the server and used.
/// While the server cannot be reached (offline, server error, unreadable answer) the last stored
/// answer for that server stands, so the Live TV tab and the cached guide stay reachable on a cold
/// start; a server never seen before counts as "no Live TV".
pub fn resolve_live_offer(
    store: &dyn OfferStore,
    server: &str,
    outcome: &Result<bool, GuideFailure>,
) -> bool {
    let key = format!("liveTvOffered.{server}");
    let known = |v: bool| {
        store.set(&key, vec![u8::from(v)]);
        v
    };
    match outcome {
        Ok(v) => known(*v),
        Err(GuideFailure::NoLiveTv | GuideFailure::NeedsPremiere) => known(false),
        Err(
            GuideFailure::Offline
            | GuideFailure::Server
            | GuideFailure::Unreadable
            | GuideFailure::SessionExpired,
        ) => store.get(&key).is_some_and(|b| b.first() == Some(&1)),
    }
}
