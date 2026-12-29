//! [`Item`] and its small companions (JellyfinKit/Models.swift:117-504,
//! ItemKind.swift).

// l10n:key-fns text

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Deserializer, Serialize};

use crate::l10n::{Localizer, Source};
use crate::media::MediaSource;
use crate::time::parse_timestamp;

/// A title, season, episode, folder or person as the server lists it
/// (Models.swift:117). Every field except `Id` and `Name` is optional; an
/// entry without them fails to decode (and is dropped by [`crate::Lenient`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Item {
    /// Server-wide unique id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// `Movie`, `Series`, `Season`, `Episode`, `BoxSet` ... (raw, see [`Item::kind`]).
    #[serde(rename = "Type", skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
    /// Library kind (`movies`, `tvshows` ...) on library entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_type: Option<String>,
    /// Year of production.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub production_year: Option<i64>,
    /// Description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    /// Runtime in 100 ns ticks.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub run_time_ticks: Option<i64>,
    /// Series context, for the line under the title in the player (Models.swift:125).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_name: Option<String>,
    /// Episode number.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub index_number: Option<i64>,
    /// Season number.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_index_number: Option<i64>,
    /// Series an episode belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_id: Option<String>,
    /// Season an episode belongs to (Models.swift:130).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_id: Option<String>,
    /// Genre names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genres: Option<Vec<String>>,
    /// Age rating text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official_rating: Option<String>,
    /// Audience rating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub community_rating: Option<f64>,
    /// Number of children. On `Items/Latest` series this counts new episodes, not seasons.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub child_count: Option<i64>,
    /// Episodes under a series, all seasons together (Jellyfin `RecursiveItemCount`); only present when the server sent it.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub recursive_item_count: Option<i64>,
    /// Trailers stored as a file on the server.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub local_trailer_count: Option<i64>,
    /// Tags of the backdrop images.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop_image_tags: Option<Vec<String>>,
    /// Poster tag of the series (episodes only have a 16:9 thumbnail).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_primary_image_tag: Option<String>,
    /// Cast and crew.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub people: Option<Vec<Person>>,
    /// Studios.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub studios: Option<Vec<NameId>>,
    /// Taglines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taglines: Option<Vec<String>>,
    /// Critic rating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critic_rating: Option<f64>,
    /// Remote (web) trailers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_trailers: Option<Vec<MediaUrl>>,
    /// Image type to tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_tags: Option<HashMap<String, String>>,
    /// BlurHash of each picture: image type, then image tag, then the hash (`ImageBlurHashes`). A page paints the blurred
    /// stand-in of a picture from it before the picture itself has arrived.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_blur_hashes: Option<HashMap<String, HashMap<String, String>>>,
    /// Per-user state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_data: Option<UserItemData>,
    /// File versions; absent on list entries, which means "not loaded yet".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_sources: Option<Vec<MediaSource>>,
    /// Backdrop tags of the series, delivered with every episode (Models.swift:151).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_backdrop_image_tags: Option<Vec<String>>,
    /// Which title the parent backdrop belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_backdrop_item_id: Option<String>,
    /// Landscape thumbnail tag of the parent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_thumb_image_tag: Option<String>,
    /// Logo tag of the series.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_logo_image_tag: Option<String>,
    /// Which title the parent thumbnail belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_thumb_item_id: Option<String>,
    /// For a person the birthday, otherwise the premiere date (text as sent).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub premiere_date: Option<String>,
    /// For a person the birthplace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production_locations: Option<Vec<String>>,
    /// `Tmdb`, `Imdb` ... to id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_ids: Option<HashMap<String, String>>,
    /// Language the title was made in; Jellyfin 12 and later (Models.swift:171).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_language: Option<String>,
    /// Kind of an extra; only on `SpecialFeatures` entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_type: Option<String>,
    /// `Video`, `Audio` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    /// `FileSystem` for a title with a file, `Virtual` for a placeholder the server lists without one (a missing movie
    /// or episode); there is nothing to play then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_type: Option<String>,
    /// The name the server sorts by (Models.swift:179).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_name: Option<String>,
    /// When the title came onto the server (ISO 8601 text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_created: Option<String>,
    // ---- Music. Each of these is read on its own: a value of the wrong type empties only that field. ----
    /// Album name of a track (`Album`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub album: Option<String>,
    /// Album a track belongs to (`AlbumId`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub album_id: Option<String>,
    /// Tag of the album's cover, delivered with every track (`AlbumPrimaryImageTag`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub album_primary_image_tag: Option<String>,
    /// Album artist as one line (`AlbumArtist`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub album_artist: Option<String>,
    /// Album artists with ids (`AlbumArtists`); an entry that cannot be read is skipped.
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft_list",
        skip_serializing_if = "Option::is_none"
    )]
    pub album_artists: Option<Vec<NameId>>,
    /// Artist names of a track or album (`Artists`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft_list",
        skip_serializing_if = "Option::is_none"
    )]
    pub artists: Option<Vec<String>>,
    /// Artists with ids (`ArtistItems`); an entry that cannot be read is skipped.
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft_list",
        skip_serializing_if = "Option::is_none"
    )]
    pub artist_items: Option<Vec<NameId>>,
    /// Replay gain in dB (`NormalizationGain`, Jellyfin 10.9 and later).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft_f64",
        skip_serializing_if = "Option::is_none"
    )]
    pub normalization_gain: Option<f64>,
    /// Measured integrated loudness in LUFS (`LUFS`, Jellyfin 10.9 and later): the source of the
    /// gain when the server sends no `NormalizationGain`.
    #[serde(
        rename = "LUFS",
        default,
        deserialize_with = "crate::lenient::soft_f64",
        skip_serializing_if = "Option::is_none"
    )]
    pub lufs: Option<f64>,
    /// Whether the server has lyrics for a track (`HasLyrics`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub has_lyrics: Option<bool>,
    /// The folder, album or playlist above this item (`ParentId`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_id: Option<String>,
    /// Id of this entry inside a playlist (`PlaylistItemId`); removing and moving an entry use it, not the track id, because a track can be in a playlist twice.
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub playlist_item_id: Option<String>,
    /// Container of the file on a list entry (`Container`, `flac`, `mp3`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft",
        skip_serializing_if = "Option::is_none"
    )]
    pub container: Option<String>,
    /// Number of songs under an album or artist (`SongCount`).
    #[serde(
        default,
        deserialize_with = "crate::lenient::soft_whole",
        skip_serializing_if = "Option::is_none"
    )]
    pub song_count: Option<i64>,
}

/// Identity is the id only, as in Swift (Models.swift:404).
impl Hash for Item {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl Item {
    /// An entry made of the bare minimum (Models.swift:344); use struct update
    /// syntax for more.
    pub fn new(id: impl Into<String>, name: impl Into<String>, type_: Option<&str>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            type_: type_.map(Into::into),
            ..Self::default()
        }
    }

    /// Names of the directors (Models.swift:231).
    pub fn direction(&self) -> Vec<&str> {
        self.people
            .iter()
            .flatten()
            .filter(|p| p.type_.as_deref() == Some("Director"))
            .map(|p| p.name.as_str())
            .collect()
    }

    /// Cast in order, without crew (Models.swift:236).
    pub fn actors(&self) -> Vec<&Person> {
        self.people
            .iter()
            .flatten()
            .filter(|p| p.is_cast())
            .collect()
    }

    /// Series, season or collection; has no media file of its own (Models.swift:241).
    pub fn is_container(&self) -> bool {
        matches!(
            self.type_.as_deref().unwrap_or(""),
            "Series" | "Season" | "BoxSet" | "Folder" | "CollectionFolder"
        )
    }

    /// A library of books or photos: the player shows neither, on no server. Only these named kinds: a mixed library
    /// comes without a kind and home videos have their own, both stay.
    pub fn is_books_or_photos(&self) -> bool {
        self.collection_type
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case("books") || c.eq_ignore_ascii_case("photos"))
    }

    /// "S1 · F3" (Models.swift:251), German source text. See [`Item::episode_code_with`].
    pub fn episode_code(&self) -> Option<String> {
        self.episode_code_with(&Source)
    }

    /// As [`Item::episode_code`] through a localizer. Key `"S%lld · F%lld"`
    /// with `[season, episode]`; `None` unless both numbers exist.
    pub fn episode_code_with(&self, l: &dyn Localizer) -> Option<String> {
        let (season, episode) = (self.parent_index_number?, self.index_number?);
        Some(l.text("S%lld · F%lld", &[season, episode]))
    }

    /// Fraction already watched, 0 to 1, for progress bars (Models.swift:261). The server's own percentage when it sends
    /// one; a server that sends only the resume position (and the item its runtime) still gets the bar from the two.
    pub fn watched_share(&self) -> Option<f64> {
        let data = self.user_data.as_ref()?;
        let percent = data.played_percentage.or_else(|| {
            let (position, total) = (data.playback_position_ticks?, self.run_time_ticks?);
            (total > 0).then(|| (position as f64 / total as f64 * 100.0).min(100.0))
        })?;
        (percent > 0.0).then(|| percent / 100.0)
    }

    /// Whether the user has played it (Models.swift:266).
    pub fn is_watched(&self) -> bool {
        self.user_data
            .as_ref()
            .and_then(|d| d.played)
            .unwrap_or(false)
    }

    /// Second line for "Recently added" (Models.swift:273), German source text.
    pub fn new_arrivals_row(&self) -> Option<String> {
        self.new_arrivals_row_with(&Source)
    }

    /// As [`Item::new_arrivals_row`] through a localizer. Keys `"Staffel %lld"`,
    /// `"Folge %lld"`, `"%lld Staffeln"`.
    pub fn new_arrivals_row_with(&self, l: &dyn Localizer) -> Option<String> {
        use swiftly_rules::info_line::{ArrivalsLine, arrivals_line};
        match arrivals_line(
            self.type_.as_deref(),
            self.parent_index_number,
            self.index_number,
            self.child_count,
            self.production_year,
        ) {
            ArrivalsLine::Season(n) => Some(l.text("Staffel %lld", &[n])),
            ArrivalsLine::Episode(n) => Some(l.text("Folge %lld", &[n])),
            ArrivalsLine::Seasons(n) => Some(l.text("%lld Staffeln", &[n])),
            ArrivalsLine::Year(y) => Some(y.to_string()),
            ArrivalsLine::Name => Some(self.name.clone()),
            ArrivalsLine::Empty => None,
        }
    }

    /// A series the server still lists but that has no seasons or no episodes left (its files were deleted, or the
    /// series manager added it before any file arrived), or that is only a placeholder without a file
    /// (`LocationType: Virtual`). Only a stated count of 0 counts: a missing count means "not asked", never "empty".
    /// `RecursiveItemCount` is Jellyfin's episode count (Plex: `leafCount`); the server leaves placeholder episodes
    /// ("missing") out of it unless the user asked to see them. Any sign of an episode outweighs a 0 (F-598): the two
    /// counts are worked out separately and one can be wrong.
    pub fn is_hollow_series(&self) -> bool {
        self.type_.as_deref() == Some("Series")
            && (self.location_type.as_deref() == Some("Virtual")
                || (self.child_count == Some(0) || self.recursive_item_count == Some(0))
                    && !self.has_sign_of_episodes())
    }

    /// The server names episodes of this title in some field: a count, unwatched ones, or progress. `Played` is no sign:
    /// Jellyfin calls a series without episodes watched.
    fn has_sign_of_episodes(&self) -> bool {
        self.recursive_item_count.is_some_and(|n| n > 0)
            || self.user_data.as_ref().is_some_and(|d| {
                d.unplayed_item_count.is_some_and(|n| n > 0)
                    || d.played_percentage.is_some_and(|p| p > 0.0)
                    || d.playback_position_ticks.is_some_and(|t| t > 0)
            })
    }

    /// A season the server lists but that holds no episode: the stated count is 0 (Jellyfin `ChildCount` /
    /// `RecursiveItemCount` of a season: its episodes; Plex `leafCount`). A missing count never counts as empty.
    pub fn is_hollow_season(&self) -> bool {
        self.type_.as_deref() == Some("Season")
            && (self.child_count == Some(0) || self.recursive_item_count == Some(0))
    }

    /// An episode (or season) the server lists without a file (`LocationType: Virtual`): it is known from the metadata
    /// but not on disk, so it shows dimmed and never plays.
    pub fn is_missing_placeholder(&self) -> bool {
        self.location_type.as_deref() == Some("Virtual")
    }

    /// "S1 • F3 • 21 Jump Street"; for a film the year (Models.swift:310),
    /// German source text.
    pub fn context_line(&self) -> Option<String> {
        self.context_line_with(&Source)
    }

    /// As [`Item::context_line`] through a localizer. Keys `"S%lld"`, `"F%lld"`.
    pub fn context_line_with(&self, l: &dyn Localizer) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(season) = self.parent_index_number {
            parts.push(l.text("S%lld", &[season]));
        }
        if let Some(episode) = self.index_number {
            parts.push(l.text("F%lld", &[episode]));
        }
        if let Some(series) = &self.series_name {
            parts.push(series.clone());
        }
        if parts.is_empty()
            && self.type_.as_deref() == Some("Movie")
            && let Some(year) = self.production_year
        {
            parts.push(year.to_string());
        }
        (!parts.is_empty()).then(|| parts.join(" • "))
    }

    /// Runtime in seconds; Jellyfin counts in 100 ns ticks (Models.swift:320).
    pub fn runtime_seconds(&self) -> Option<f64> {
        self.run_time_ticks.map(|t| t as f64 / 10_000_000.0)
    }

    /// A provisional series built from what an episode carries anyway
    /// (Models.swift:338). `None` if the episode names no series.
    pub fn pre_common_series(episode: &Item) -> Option<Item> {
        let id = episode.series_id.clone()?;
        let name = episode.series_name.clone()?;
        Some(Item::new(id, name, Some("Series")))
    }

    /// The interface-level kind (ItemKind.swift:31).
    pub fn kind(&self) -> ItemKind {
        ItemKind::from_type(self.type_.as_deref())
    }
}

/// The kind of a title in terms the interface can switch over
/// (JellyfinKit/ItemKind.swift:6). Unknown server strings are [`ItemKind::Other`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// `Movie`
    Movie,
    /// `Series`
    Series,
    /// `Season`
    Season,
    /// `Episode`
    Episode,
    /// `BoxSet`
    Collection,
    /// `Playlist`
    Playlist,
    /// Libraries and plain folders (`CollectionFolder`, `UserView`, `Folder`).
    Folder,
    /// Anything else, including `None`.
    Other,
}

impl ItemKind {
    /// Map the server's `Type` string (ItemKind.swift:17).
    pub fn from_type(type_: Option<&str>) -> Self {
        match type_ {
            Some("Movie") => Self::Movie,
            Some("Series") => Self::Series,
            Some("Season") => Self::Season,
            Some("Episode") => Self::Episode,
            Some("BoxSet") => Self::Collection,
            // l10n:keep (Jellyfin item type word (protocol vocabulary))
            Some("Playlist") => Self::Playlist,
            Some("CollectionFolder" | "UserView" | "Folder") => Self::Folder,
            _ => Self::Other,
        }
    }
}

/// Per-user state of an item (Models.swift:408).
///
/// **A rewatch in progress counts as in progress, not as watched.** Jellyfin keeps `Played` when a watched title is
/// started again and stores the position beside it (measured 10.12.2026: Played true, position 1646 s, PlayCount 2), so
/// every screen showed the watched check and no way back to the progress. Plex and the Apple TV app show such a title as in
/// progress; a position therefore wins over `Played` here, once, for every screen and OS.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", from = "UserItemDataWire")]
pub struct UserItemData {
    /// Resume position in ticks.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub playback_position_ticks: Option<i64>,
    /// Watched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<bool>,
    /// Favourite.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_favorite: Option<bool>,
    /// Watched percentage, limited to 0..=100 on decoding (Models.swift:455-472):
    /// the tiles turn it into an integer and a broken server runtime used to
    /// crash them. A non-finite value becomes `None`.
    #[serde(
        default,
        deserialize_with = "clamp_percentage",
        skip_serializing_if = "Option::is_none"
    )]
    pub played_percentage: Option<f64>,
    /// How many episodes of a series are still unwatched (Models.swift:413).
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub unplayed_item_count: Option<i64>,
    /// `LastPlayedDate` as the server sends it, text (Models.swift:419).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_played_date: Option<String>,
}

/// The server's per-user state as sent; read through `UserItemData`, which settles a rewatch.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserItemDataWire {
    /// Resume position in ticks.
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub playback_position_ticks: Option<i64>,
    /// Watched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<bool>,
    /// Favourite.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_favorite: Option<bool>,
    /// Watched percentage, limited to 0..=100 on decoding (Models.swift:455-472):
    /// the tiles turn it into an integer and a broken server runtime used to
    /// crash them. A non-finite value becomes `None`.
    #[serde(
        default,
        deserialize_with = "clamp_percentage",
        skip_serializing_if = "Option::is_none"
    )]
    pub played_percentage: Option<f64>,
    /// How many episodes of a series are still unwatched (Models.swift:413).
    #[serde(
        default,
        deserialize_with = "crate::lenient::whole_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub unplayed_item_count: Option<i64>,
    /// `LastPlayedDate` as the server sends it, text (Models.swift:419).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_played_date: Option<String>,
}

fn clamp_percentage<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.and_then(|v| v.is_finite().then(|| v.clamp(0.0, 100.0))))
}

impl From<UserItemDataWire> for UserItemData {
    fn from(w: UserItemDataWire) -> Self {
        let resuming = w.playback_position_ticks.is_some_and(|t| t > 0);
        Self {
            playback_position_ticks: w.playback_position_ticks,
            played: if resuming && w.played == Some(true) {
                Some(false)
            } else {
                w.played
            },
            is_favorite: w.is_favorite,
            played_percentage: w.played_percentage,
            unplayed_item_count: w.unplayed_item_count,
            last_played_date: w.last_played_date,
        }
    }
}

impl UserItemData {
    /// When last played, seconds since 1970 UTC, for "newer state wins"
    /// (Models.swift:439).
    pub fn last_play(&self) -> Option<f64> {
        parse_timestamp(self.last_played_date.as_deref()?)
    }
}

/// A contributor (Models.swift:476). `role` is the role in the film, `type_`
/// the function (Actor, Director, Writer ...).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Person {
    /// Person id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Role played.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Function: `Actor`, `Director` ...
    #[serde(rename = "Type", skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
    /// Tag of the portrait.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_image_tag: Option<String>,
}

impl Person {
    /// Whether this is a cast member (Models.swift:491).
    pub fn is_cast(&self) -> bool {
        self.type_.as_deref() == Some("Actor")
    }
}

/// Reads an id that a server sends as a string or as a number (Emby: `NameLongIdPair.Id` is an int64).
fn string_or_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Text(String),
        Number(i64),
        Unsigned(u64),
    }
    Ok(Option::<Id>::deserialize(d)?.map(|id| match id {
        Id::Text(t) => t,
        Id::Number(n) => n.to_string(),
        Id::Unsigned(n) => n.to_string(),
    }))
}

/// An id and a name, both optional (Models.swift:494).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NameId {
    /// Id. Jellyfin sends a string, Emby a number for studios and genres.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "string_or_number"
    )]
    pub id: Option<String>,
    /// Name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A trailer link (Models.swift:500).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaUrl {
    /// Address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}
