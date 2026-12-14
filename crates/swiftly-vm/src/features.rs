//! The switchable areas of the app ("Funktionen"): Live TV and Downloads.
//!
//! One place decides whether an area exists at all: the settings page "Funktionen" (the switches `liveAktiv` and
//! `downloadsAn`, same keys and defaults as before, so every user keeps what they have). Everything else follows from
//! it: the tab bar ([`crate::app_tabs`]), the Downloads entry of the profile, and the rows of the Start page. The Start
//! page settings only arrange rows: a feature that is off owns no row there, a feature that is on owns the rows named
//! by [`Feature::home_row`].

use swiftly_library::start_order::LIVE_ROW;
use swiftly_settings::{KeyValueStore, Settings, keys};

/// An area of the app that can be switched on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feature {
    /// Live TV: the tab (or slot), the guide, the "Läuft gerade" row.
    LiveTv,
    /// Downloads: the list, the download buttons, the storage settings.
    Downloads,
}

impl Feature {
    /// Every feature, in the order the page lists them.
    pub const ALL: [Self; 2] = [Self::LiveTv, Self::Downloads];

    /// The settings key of its switch (the name every platform uses).
    #[must_use]
    pub fn switch_key(self) -> &'static str {
        match self {
            Self::LiveTv => "liveAktiv",
            Self::Downloads => "downloadsAn",
        }
    }

    /// The row this feature adds to the Start page, if any (an id of the combined order).
    #[must_use]
    pub fn home_row(self) -> Option<&'static str> {
        match self {
            Self::LiveTv => Some(LIVE_ROW),
            Self::Downloads => None,
        }
    }
}

/// Which features are on, read from the stored switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    live_tv: bool,
    downloads: bool,
}

impl Features {
    /// The stored state; a fresh install has Live TV on and Downloads off (the defaults the old pages had).
    pub fn read<S: KeyValueStore>(settings: &Settings<S>) -> Self {
        Self {
            live_tv: settings.get(&keys::LIVE_AKTIV),
            downloads: settings.get(&keys::DOWNLOADS_AN),
        }
    }

    /// Whether the feature is switched on.
    #[must_use]
    pub fn is_on(&self, feature: Feature) -> bool {
        match feature {
            Feature::LiveTv => self.live_tv,
            Feature::Downloads => self.downloads,
        }
    }
}
