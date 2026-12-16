//! Two device switches that the core reads where no settings store is at hand (decoding a server list, the
//! delete flow). The settings view model owns them: it writes them when a switch changes and when it starts.
//! Everything that filters or offers by these switches asks here, so no host decides on its own.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::Item;

static HIDE_EMPTY_SERIES: AtomicBool = AtomicBool::new(true);
static SERVER_DELETE_LOCKED: AtomicBool = AtomicBool::new(false);
static EPISODE_IMAGES_IN_LISTS: AtomicBool = AtomicBool::new(false);
static SHOW_MISSING_EPISODES: AtomicBool = AtomicBool::new(false);
static LANDSCAPE_COLLECTIONS: AtomicBool = AtomicBool::new(false);

/// "Sammlungen im Querformat" is on: collection tiles ask for the landscape picture (Backdrop or Thumb) of the collection.
/// Off unless switched on.
pub fn landscape_collections() -> bool {
    LANDSCAPE_COLLECTIONS.load(Ordering::Relaxed)
}

/// Sets "Sammlungen im Querformat".
pub fn set_landscape_collections(on: bool) {
    LANDSCAPE_COLLECTIONS.store(on, Ordering::Relaxed);
}

/// "Folgenbild in Listen" is on: an episode in a list tile shows its own image instead of the series poster. Off
/// unless switched on. Only the portrait choice follows it (`swiftly_images::Selection::portrait`); landscape tiles
/// already show the episode's own image.
pub fn episode_images_in_lists() -> bool {
    EPISODE_IMAGES_IN_LISTS.load(Ordering::Relaxed)
}

/// Sets "Folgenbild in Listen".
pub fn set_episode_images_in_lists(on: bool) {
    EPISODE_IMAGES_IN_LISTS.store(on, Ordering::Relaxed);
}

/// "Fehlende Folgen zeigen" is on: the season and episode lists of a series ask the server for the placeholders it
/// knows without a file (`LocationType: Virtual`) too. Off unless switched on. Only the lists a page shows follow it;
/// everything that plays or picks "the next episode" keeps asking for real episodes.
pub fn shows_missing_episodes() -> bool {
    SHOW_MISSING_EPISODES.load(Ordering::Relaxed)
}

/// Sets "Fehlende Folgen zeigen".
pub fn set_show_missing_episodes(on: bool) {
    SHOW_MISSING_EPISODES.store(on, Ordering::Relaxed);
}

/// Series without episodes stay out of every list (libraries, home rows, search). On unless switched off.
pub fn hides_empty_series() -> bool {
    HIDE_EMPTY_SERIES.load(Ordering::Relaxed)
}

/// Sets "Leere Serien ausblenden".
pub fn set_hide_empty_series(on: bool) {
    HIDE_EMPTY_SERIES.store(on, Ordering::Relaxed);
}

/// "Löschen vom Server sperren" is on: no "Vom Server löschen" action is offered or runs.
pub fn server_delete_locked() -> bool {
    SERVER_DELETE_LOCKED.load(Ordering::Relaxed)
}

/// Sets "Löschen vom Server sperren".
pub fn set_server_delete_locked(on: bool) {
    SERVER_DELETE_LOCKED.store(on, Ordering::Relaxed);
}

/// The one place that applies "Leere Serien ausblenden" to a list: drops the series that [`Item::is_hollow_series`] names,
/// unless the device switched the rule off. Every list a server returns (Jellyfin, Emby, Plex) goes through this.
pub fn without_hollow_series(mut items: Vec<Item>) -> Vec<Item> {
    if hides_empty_series() {
        items.retain(|i| !i.is_hollow_series());
    }
    items
}

/// The one place that keeps seasons without episodes out of a series' season list: drops the seasons that
/// [`Item::is_hollow_season`] names. Follows the same device rule as the series lists ("Leere Serien ausblenden", on by
/// default). While "Fehlende Folgen zeigen" is on, the list is left alone: the placeholders are the content.
pub fn without_hollow_seasons(mut items: Vec<Item>) -> Vec<Item> {
    if hides_empty_series() && !shows_missing_episodes() {
        items.retain(|i| !i.is_hollow_season());
    }
    items
}
