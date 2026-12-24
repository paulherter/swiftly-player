//! What a tap on a home tile does. Continue watching plays at once (the position fetched
//! fresh; no plan falls back to the page), and so does a downloaded title; every other row opens a page, and an episode never
//! gets a page of its own: it opens its series. Sources: `HomeView.launch`/`Rail(direct:)`
//! (iOS), `StartPage.continueWatching` (Android), `launchAsking`/`openIt` (Linux).

/// The home row a tile sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeRail {
    /// "Weiterschauen".
    ContinueWatching,
    /// "Nächste Folge" (Next Up).
    NextUp,
    /// "Geladen", the titles on this device while the server does not answer.
    Downloaded,
    /// Any other row (new movies, new series, recently added, libraries, genres ...).
    Other,
}

/// What the tap does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileTarget {
    /// Start playback of this title.
    Play,
    /// Open the page of this title.
    OpenTitle,
    /// Open the page of the title's series (the tile is an episode).
    OpenSeries,
    /// Open the collection page (a BoxSet lists its movies; it has no detail page of its own).
    OpenCollection,
}

/// Whether the item is a collection (BoxSet): the server type says so; an item that lost its
/// type but still carries the `boxsets` collection type counts too (a library of collections
/// has a real type like `CollectionFolder`, so it is not caught here).
pub fn is_collection(item_type: Option<&str>, collection_type: Option<&str>) -> bool {
    match item_type.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.eq_ignore_ascii_case("BoxSet"),
        None => collection_type.is_some_and(|c| c.trim().eq_ignore_ascii_case("boxsets")),
    }
}

/// The target of a tap. `item_type` is the Jellyfin type; `has_series` whether the item
/// knows its series; `collection_type` the item's `CollectionType` when it has one.
pub fn tile_target(
    rail: HomeRail,
    item_type: Option<&str>,
    has_series: bool,
    collection_type: Option<&str>,
) -> TileTarget {
    if matches!(rail, HomeRail::ContinueWatching | HomeRail::Downloaded) {
        return TileTarget::Play;
    }
    if is_collection(item_type, collection_type) {
        TileTarget::OpenCollection
    } else if item_type == Some("Episode") && has_series {
        TileTarget::OpenSeries
    } else {
        TileTarget::OpenTitle
    }
}

/// Fallback when playing is not possible (no plan): the page the tile would open otherwise.
pub fn page_target(
    item_type: Option<&str>,
    has_series: bool,
    collection_type: Option<&str>,
) -> TileTarget {
    tile_target(HomeRail::Other, item_type, has_series, collection_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use HomeRail::*;
    use TileTarget::*;

    #[test]
    fn continue_watching_plays_whatever_it_is() {
        assert_eq!(
            tile_target(ContinueWatching, Some("Episode"), true, None),
            Play
        );
        assert_eq!(
            tile_target(ContinueWatching, Some("Movie"), false, None),
            Play
        );
    }

    /// Without the server no page can fill; the file on this device plays.
    #[test]
    fn a_downloaded_title_plays_whatever_it_is() {
        assert_eq!(tile_target(Downloaded, Some("Episode"), true, None), Play);
        assert_eq!(tile_target(Downloaded, Some("Movie"), false, None), Play);
    }

    #[test]
    fn next_up_opens_the_series() {
        assert_eq!(tile_target(NextUp, Some("Episode"), true, None), OpenSeries);
    }

    #[test]
    fn no_episode_page() {
        assert_eq!(tile_target(Other, Some("Episode"), true, None), OpenSeries);
        assert_eq!(page_target(Some("Episode"), true, None), OpenSeries);
    }

    #[test]
    fn films_and_series_open_their_own_page() {
        assert_eq!(tile_target(Other, Some("Movie"), false, None), OpenTitle);
        assert_eq!(tile_target(NextUp, Some("Series"), false, None), OpenTitle);
        assert_eq!(tile_target(Other, Some("Episode"), false, None), OpenTitle);
    }

    #[test]
    fn a_collection_opens_the_collection_page() {
        assert_eq!(
            tile_target(Other, Some("BoxSet"), false, None),
            OpenCollection
        );
        assert_eq!(
            tile_target(NextUp, Some("boxset"), false, None),
            OpenCollection
        );
        assert_eq!(
            page_target(Some("BoxSet"), false, Some("boxsets")),
            OpenCollection
        );
        assert_eq!(
            tile_target(ContinueWatching, Some("BoxSet"), false, None),
            Play
        );
    }

    #[test]
    fn a_missing_type_with_boxsets_collection_type_is_a_collection() {
        assert_eq!(
            tile_target(Other, None, false, Some("boxsets")),
            OpenCollection
        );
        assert_eq!(
            tile_target(Other, Some(""), false, Some("BoxSets")),
            OpenCollection
        );
        assert_eq!(tile_target(Other, None, false, Some("movies")), OpenTitle);
        assert_eq!(tile_target(Other, None, false, None), OpenTitle);
        // A library of collections keeps its real type and is no collection.
        assert_eq!(
            tile_target(Other, Some("CollectionFolder"), false, Some("boxsets")),
            OpenTitle
        );
        assert_eq!(
            tile_target(Other, Some("Movie"), false, Some("boxsets")),
            OpenTitle
        );
    }
}
