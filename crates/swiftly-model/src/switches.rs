//! Two device switches that the core reads where no settings store is at hand (decoding a server list, the
//! delete flow). The settings view model owns them: it writes them when a switch changes and when it starts.
//! Everything that filters or offers by these switches asks here, so no host decides on its own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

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
    change(&LANDSCAPE_COLLECTIONS, on, ListSwitch::LandscapeCollections);
}

/// "Folgenbild in Listen" is on: an episode in a list tile shows its own image instead of the series poster. Off
/// unless switched on. Only the portrait choice follows it (`swiftly_images::Selection::portrait`); landscape tiles
/// already show the episode's own image.
pub fn episode_images_in_lists() -> bool {
    EPISODE_IMAGES_IN_LISTS.load(Ordering::Relaxed)
}

/// A switch that changes what a loaded list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListSwitch {
    /// "Leere Serien ausblenden": the answers of the server are sifted, so a list has to be asked for again.
    HollowSeries,
    /// "Fehlende Folgen zeigen": part of the question to the server.
    MissingEpisodes,
    /// "Folgenbild in Listen": only the choice of the picture.
    EpisodeImages,
    /// "Sammlungen im Querformat": only the choice of the picture.
    LandscapeCollections,
}

struct Watch {
    alive: Box<dyn Fn() -> bool + Send + Sync>,
    told: Box<dyn Fn(ListSwitch) + Send + Sync>,
}

fn watches() -> std::sync::MutexGuard<'static, Vec<Arc<Watch>>> {
    static WATCHES: Mutex<Vec<Arc<Watch>>> = Mutex::new(Vec::new());
    WATCHES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Calls `told` with `page` after every change of a [`ListSwitch`], for as long as the page lives (F-426). The pages that
/// are gone leave the list with every new one.
pub fn watch_lists<P: Send + Sync + 'static>(
    page: Weak<P>,
    told: impl Fn(&Arc<P>, ListSwitch) + Send + Sync + 'static,
) {
    let alive = Weak::clone(&page);
    let watch = Watch {
        alive: Box::new(move || alive.strong_count() > 0),
        told: Box::new(move |switch| {
            if let Some(page) = page.upgrade() {
                told(&page, switch);
            }
        }),
    };
    let mut all = watches();
    all.retain(|w| (w.alive)());
    all.push(Arc::new(watch));
}

/// Writes a list switch; the same value again tells nobody.
fn change(cell: &AtomicBool, on: bool, switch: ListSwitch) {
    if cell.swap(on, Ordering::Relaxed) == on {
        return;
    }
    // A copy for the calls: a page may start to watch, or go, meanwhile.
    let all = watches().clone();
    for watch in all {
        (watch.told)(switch);
    }
}

/// Sets "Folgenbild in Listen".
pub fn set_episode_images_in_lists(on: bool) {
    change(&EPISODE_IMAGES_IN_LISTS, on, ListSwitch::EpisodeImages);
}

/// "Fehlende Folgen zeigen" is on: the season and episode lists of a series ask the server for the placeholders it
/// knows without a file (`LocationType: Virtual`) too. Off unless switched on. Only the lists a page shows follow it;
/// everything that plays or picks "the next episode" keeps asking for real episodes.
pub fn shows_missing_episodes() -> bool {
    SHOW_MISSING_EPISODES.load(Ordering::Relaxed)
}

/// Sets "Fehlende Folgen zeigen".
pub fn set_show_missing_episodes(on: bool) {
    change(&SHOW_MISSING_EPISODES, on, ListSwitch::MissingEpisodes);
}

/// Series without episodes stay out of every list (libraries, home rows, search). On unless switched off.
pub fn hides_empty_series() -> bool {
    HIDE_EMPTY_SERIES.load(Ordering::Relaxed)
}

/// Sets "Leere Serien ausblenden".
pub fn set_hide_empty_series(on: bool) {
    change(&HIDE_EMPTY_SERIES, on, ListSwitch::HollowSeries);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A page that is closed leaves the list with the next page that opens, not only with the next change of a switch.
    #[test]
    fn a_closed_page_leaves_the_watches() {
        let closed = Arc::new(());
        watch_lists(Arc::downgrade(&closed), |_, _| {});
        let held = watches().len();
        drop(closed);
        let open = Arc::new(());
        watch_lists(Arc::downgrade(&open), |_, _| {});
        assert_eq!(
            watches().len(),
            held,
            "the new one took the place of the closed one"
        );
    }
}
