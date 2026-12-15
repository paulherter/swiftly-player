//! `ImageSelection.swift`: which image a tile shows, as a rule that is the same everywhere.

use crate::address::{ImageAddress, ImageKind, ImageMetric};
use swiftly_jellyfin::ServerKind;
use swiftly_model::{Item, switches};
use swiftly_rules::row_image::{LandscapeStep, landscape_steps};
use url::Url;

/// The landscape pick: the address and which step of the chain applied (goes to the log if a
/// tile stays empty after all). The step names are the German log texts of the Swift code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landscape {
    /// Where to load it.
    pub url: Url,
    /// Which step applied.
    pub source: &'static str,
}

/// The first tag of a list, if any (`tags?.first`).
fn first_tag(tags: &Option<Vec<String>>) -> Option<&str> {
    tags.as_ref()?.first().map(String::as_str)
}

/// The image rules (`ImageSelection`).
pub struct ImageSelection;

impl ImageSelection {
    /// The landscape image of a "continue watching" tile.
    ///
    /// A chain, each step taken only if its **tag** is present (the tag proves the image
    /// exists; without it the code would guess and collect 404s). An episode never has its
    /// own backdrop, the series' arrives as `ParentBackdropImageTags`. Plex gets a 16:9 box
    /// to fill instead of a width limit, and two extra steps at the end.
    pub fn landscape(item: &Item, addresses: &ImageAddress, width: i64) -> Option<Landscape> {
        let plex = addresses.kind == ServerKind::Plex;
        let mass = if plex {
            ImageMetric::Filling {
                wide: width,
                up: width.saturating_mul(9) / 16,
            }
        } else {
            ImageMetric::AtMostWide(width)
        };
        let attempt = |source: &'static str,
                       id: Option<&str>,
                       art: ImageKind,
                       mark: Option<&str>|
         -> Option<Landscape> {
            let url = addresses.construct(id?, art, Some(mark?), mass)?;
            Some(Landscape { url, source })
        };
        let tag = |key: &str| item.image_tags.as_ref()?.get(key).map(String::as_str);
        let series = item.series_id.as_deref();

        // The order of the steps is the rule (`swiftly_rules::row_image`); only the address of each
        // step is built here.
        landscape_steps(plex, series.is_some())
            .into_iter()
            .find_map(|step| {
                let source = step.source();
                match step {
                    LandscapeStep::SeriesBackdrop => attempt(
                        source,
                        item.parent_backdrop_item_id.as_deref().or(series),
                        ImageKind::Background,
                        first_tag(&item.parent_backdrop_image_tags),
                    ),
                    LandscapeStep::OwnBackdrop => attempt(
                        source,
                        Some(&item.id),
                        ImageKind::Background,
                        first_tag(&item.backdrop_image_tags),
                    ),
                    LandscapeStep::SeriesThumb => attempt(
                        source,
                        item.parent_thumb_item_id.as_deref().or(series),
                        ImageKind::Preview,
                        item.parent_thumb_image_tag.as_deref(),
                    ),
                    LandscapeStep::OwnThumb => {
                        attempt(source, Some(&item.id), ImageKind::Preview, tag("Thumb"))
                    }
                    // The still of an episode: weaker as a cover, hence late, but still an image.
                    LandscapeStep::EpisodeStill => {
                        attempt(source, Some(&item.id), ImageKind::Poster, tag("Primary"))
                    }
                    // Plex only: the poster cut to 16:9 by the server (series poster for an episode).
                    LandscapeStep::PosterCut => {
                        let (id, mark) = if series.is_some() {
                            (series, item.series_primary_image_tag.as_deref())
                        } else {
                            (Some(item.id.as_str()), tag("Primary"))
                        };
                        attempt(source, id, ImageKind::Poster, mark)
                    }
                    // Plex only: the current background the server keeps without naming it.
                    LandscapeStep::BackdropWithoutTag => {
                        let id = series.unwrap_or(&item.id);
                        let url = addresses.construct(id, ImageKind::Background, None, mass)?;
                        Some(Landscape { url, source })
                    }
                }
            })
    }

    /// The image for the head of a page: only what is really landscape. Own backdrop, the
    /// series', then the thumbnails. If nothing comes out, the app keeps searching (episode,
    /// then poster); that needs a query and is not done here.
    pub fn header(item: &Item, addresses: &ImageAddress, width: i64) -> Option<Url> {
        let mass = ImageMetric::AtMostWide(width);
        let series = item.series_id.as_deref();
        let chain: [(Option<&str>, ImageKind, Option<&str>); 4] = [
            (
                Some(&item.id),
                ImageKind::Background,
                first_tag(&item.backdrop_image_tags),
            ),
            (
                item.parent_backdrop_item_id.as_deref().or(series),
                ImageKind::Background,
                first_tag(&item.parent_backdrop_image_tags),
            ),
            (
                Some(&item.id),
                ImageKind::Preview,
                item.image_tags
                    .as_ref()
                    .and_then(|t| t.get("Thumb"))
                    .map(String::as_str),
            ),
            (
                item.parent_thumb_item_id.as_deref().or(series),
                ImageKind::Preview,
                item.parent_thumb_image_tag.as_deref(),
            ),
        ];
        chain
            .into_iter()
            .find_map(|(id, art, mark)| addresses.construct(id?, art, Some(mark?), mass))
    }

    /// The landscape picture of a collection tile: its own Backdrop, else its own Thumb. A collection has no parent, so
    /// nothing else is tried; `None` keeps the poster tile's picture (the caller never guesses a path).
    pub fn collection_landscape(item: &Item, addresses: &ImageAddress, width: i64) -> Option<Url> {
        let mass = ImageMetric::AtMostWide(width);
        let backdrop =
            first_tag(&item.backdrop_image_tags).map(|mark| (ImageKind::Background, mark));
        let thumb = item
            .image_tags
            .as_ref()
            .and_then(|t| t.get("Thumb"))
            .map(|mark| (ImageKind::Preview, mark.as_str()));
        [backdrop, thumb]
            .into_iter()
            .flatten()
            .find_map(|(art, mark)| addresses.construct(&item.id, art, Some(mark), mass))
    }

    /// The head image with fallback: [`header`](Self::header), else for a series the landscape
    /// image of the episode that plays next (or the first), else the poster at head size.
    /// Fetching the episode stays with the caller; this only decides which image applies.
    pub fn header_with_fallback(
        item: &Item,
        episode: Option<&Item>,
        addresses: &ImageAddress,
        width: i64,
    ) -> Option<Url> {
        if let Some(url) = Self::header(item, addresses, width) {
            return Some(url);
        }
        if item.type_.as_deref() == Some("Series")
            && let Some(episode) = episode
            && let Some(hit) = Self::landscape(episode, addresses, width)
        {
            return Some(hit.url);
        }
        // Only a poster the server is known to have (a tag names it): a head image built from a guess would be a
        // broken picture for a title with no image at all, where the page shows its placeholder instead.
        Self::portrait_of(
            item,
            addresses,
            width,
            false,
            switches::episode_images_in_lists(),
        )
    }

    /// The logo of a title; for episodes, the series'. `None` if the server has none.
    pub fn logo(item: &Item, addresses: &ImageAddress, max_height: i64) -> Option<Url> {
        let (id, mark) = if let (Some(series), Some(mark)) = (
            item.series_id.as_deref(),
            item.parent_logo_image_tag.as_deref(),
        ) {
            (series, mark)
        } else {
            let mark = item.image_tags.as_ref()?.get("Logo")?;
            (item.id.as_str(), mark.as_str())
        };
        addresses.construct(
            id,
            ImageKind::Logo,
            Some(mark),
            ImageMetric::AtMostHigh(max_height),
        )
    }

    /// The portrait poster of a 2:3 tile. For an episode, the series poster (its own image is
    /// a 16:9 still and would be cropped beyond recognition).
    ///
    /// A poster-bearing title (film, series, season; a box set without a poster gets the mosaic of its
    /// first titles instead) that names no `Primary` tag still gets the
    /// untagged address: titles that a catalog plugin fills in, or an endpoint that leaves `ImageTags` out,
    /// have an image the server serves without a tag (the tag only keeps caches honest). Every grid, row and
    /// card asks this one function, so a title never shows in the library and lacks its poster on home.
    pub fn portrait(item: &Item, addresses: &ImageAddress, max_height: i64) -> Option<Url> {
        Self::portrait_of(
            item,
            addresses,
            max_height,
            true,
            switches::episode_images_in_lists(),
        )
    }

    /// [`portrait`](Self::portrait) with "Folgenbild in Listen" given instead of read from the device switch.
    pub fn portrait_with_episode_image(
        item: &Item,
        addresses: &ImageAddress,
        max_height: i64,
        episode_image: bool,
    ) -> Option<Url> {
        Self::portrait_of(item, addresses, max_height, true, episode_image)
    }

    /// [`portrait`](Self::portrait); with `guess` off only an image the item names by its poster tag (so the server has it).
    /// Order: the tagged `Primary`, the series poster for an episode, the named fallbacks, then the guess.
    fn portrait_of(
        item: &Item,
        addresses: &ImageAddress,
        max_height: i64,
        guess: bool,
        episode_image: bool,
    ) -> Option<Url> {
        let series = item.series_id.as_deref();
        let jellyfin_like = addresses.kind != ServerKind::Plex;
        let own_episode_image = episode_image
            .then(|| {
                (item.type_.as_deref() == Some("Episode"))
                    .then(|| item.image_tags.as_ref()?.get("Primary"))
                    .flatten()
            })
            .flatten();
        let (id, mark) = if let Some(mark) = own_episode_image {
            // "Folgenbild in Listen": the episode's own tagged picture instead of the series poster; without a tag
            // the usual order below applies.
            (item.id.as_str(), Some(mark.as_str()))
        } else if let (Some(series), Some(mark)) =
            (series, item.series_primary_image_tag.as_deref())
        {
            (series, Some(mark))
        } else if let (true, true, Some(series), Some("Episode")) =
            (guess, jellyfin_like, series, item.type_.as_deref())
        {
            // An episode that names its series but not the series' poster tag (a catalog plugin, an endpoint that
            // leaves the field out): the series poster, untagged. Its own image is a 16:9 still.
            (series, None)
        } else if let Some(mark) = item.image_tags.as_ref().and_then(|t| t.get("Primary")) {
            (item.id.as_str(), Some(mark.as_str()))
        } else if let Some(hit) = Self::named_fallback(item, guess && jellyfin_like) {
            // No poster tag, but the server names another picture: jellyfin-web's order (`cardBuilder.js:372-387`).
            // A named picture beats a guessed one (the guess may be a 404).
            return addresses.construct(
                hit.0,
                hit.1,
                Some(hit.2),
                ImageMetric::AtMostHigh(max_height),
            );
        } else if guess
            && jellyfin_like
            && matches!(
                item.type_.as_deref(),
                Some(
                    "Movie"
                        | "Series"
                        | "Season"
                        | "Episode"
                        | "BoxSet"
                        | "Video"
                        | "MusicVideo"
                        | "Trailer"
                        | "Playlist"
                        | "MusicAlbum"
                        | "MusicArtist"
                        | "Audio"
                        | "AudioBook"
                        | "Book"
                        | "Photo"
                        | "PhotoAlbum"
                        | "Program"
                        | "LiveTvChannel"
                )
            )
        {
            // Last: the untagged `Primary`, for media types only (folders, views, people and genres often have
            // none, jellyfin-web shows their placeholder).
            (item.id.as_str(), None)
        } else {
            return None;
        };
        addresses.construct(
            id,
            ImageKind::Poster,
            mark,
            ImageMetric::AtMostHigh(max_height),
        )
    }

    /// The pictures the server names besides a `Primary` tag, in jellyfin-web's order: the item's own Backdrop,
    /// its own Thumb, the parent's Thumb, the parent's Backdrop. `(item id, kind, tag)`; only with `enabled`.
    fn named_fallback(item: &Item, enabled: bool) -> Option<(&str, ImageKind, &str)> {
        if !enabled {
            return None;
        }
        let own = item.id.as_str();
        first_tag(&item.backdrop_image_tags)
            .map(|t| (own, ImageKind::Background, t))
            .or_else(|| {
                let t = item.image_tags.as_ref()?.get("Thumb")?;
                Some((own, ImageKind::Preview, t.as_str()))
            })
            .or_else(|| {
                let id = item.parent_thumb_item_id.as_deref()?;
                Some((
                    id,
                    ImageKind::Preview,
                    item.parent_thumb_image_tag.as_deref()?,
                ))
            })
            .or_else(|| {
                let id = item.parent_backdrop_item_id.as_deref()?;
                Some((
                    id,
                    ImageKind::Background,
                    first_tag(&item.parent_backdrop_image_tags)?,
                ))
            })
    }

    /// Default widths and heights of the Swift signatures.
    pub const LANDSCAPE_WIDTH: i64 = 600;
    /// Default width of [`header`](Self::header).
    pub const HEADER_WIDTH: i64 = 1200;
    /// Default height of [`logo`](Self::logo).
    pub const LOGO_HEIGHT: i64 = 240;
    /// Default height of [`portrait`](Self::portrait).
    pub const PORTRAIT_HEIGHT: i64 = 480;
}
