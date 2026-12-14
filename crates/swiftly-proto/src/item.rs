// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `BaseItemDto` and what hangs off it (02 section 3.2, 3.5).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::enums::{BaseItemKind, CollectionType, LocationType, MediaType};
use crate::id::Id;
use crate::media::{ChapterInfo, MediaSourceInfo, MediaStream};
use crate::ticks::Ticks;

/// Geometry of one trickplay set (`TrickplayInfoDto`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TrickplayInfoDto {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub thumbnail_count: u32,
    pub interval: u32,
    pub bandwidth: u64,
}

/// The item DTO: fields clients really read (the Alpha minimum plus Seerr's fields). Every
/// field except `Id`, `Name` and `Type` is optional and omitted when absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BaseItemDto {
    pub id: Id,
    pub name: String,
    #[serde(rename = "Type")]
    pub kind: BaseItemKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    /// ISO 8601 UTC, see [`crate::time::format_unix_ms`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premiere_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official_rating: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taglines: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genres: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub community_rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critic_rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub production_year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_number: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_number_end: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_index_number: Option<i32>,
    /// Specials only: where the episode airs (Jellyfin names).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airs_before_season_number: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airs_before_episode_number: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airs_after_season_number: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_time_ticks: Option<Ticks>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_folder: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<Vec<BaseItemPerson>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studios: Option<Vec<NameGuidPair>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_count: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recursive_item_count: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_trailer_count: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special_feature_count: Option<i32>,
    /// Music: the album of a track, the artists, and the album's primary image tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_artists: Option<Vec<NameGuidPair>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artists: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_items: Option<Vec<NameGuidPair>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_primary_image_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season_id: Option<Id>,
    /// Seerr: any subtitle stream in any source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_subtitles: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
    #[serde(default, rename = "IsHD", skip_serializing_if = "Option::is_none")]
    pub is_hd: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<MediaType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_type: Option<LocationType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection_type: Option<CollectionType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_delete: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_download: Option<bool>,
    /// Image type name to tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_tags: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_image_tags: Option<Vec<String>>,
    /// Image type name to (tag to blur hash).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_blur_hashes: Option<BTreeMap<String, BTreeMap<String, String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_image_aspect_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_primary_image_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_backdrop_image_tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_backdrop_item_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_thumb_image_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_thumb_item_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_logo_image_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_logo_item_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_primary_image_item_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_primary_image_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_data: Option<UserItemDataDto>,
    /// The place of this item in a playlist (what move and remove name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_item_id: Option<String>,
    /// Provider name (`Tmdb`, `Imdb`, `Tvdb`) to id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_ids: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub production_locations: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_trailers: Option<Vec<MediaUrl>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_sources: Option<Vec<MediaSourceInfo>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_streams: Option<Vec<MediaStream>>,
    /// Scrub previews: media source id, then width, then the sheet geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trickplay: Option<
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, TrickplayInfoDto>>,
    >,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapters: Option<Vec<ChapterInfo>>,
}

/// `BaseItemPerson`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BaseItemPerson {
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// `Actor`, `Director`, `Writer`, `Producer`, `GuestStar`.
    #[serde(rename = "Type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_image_tag: Option<String>,
}

/// `NameGuidPair` (studios, genre items).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NameGuidPair {
    pub name: String,
    pub id: Id,
}

/// `MediaUrl` (remote trailers).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaUrl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `UserItemDataDto`. `Key` is the item's `content_key`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserItemDataDto {
    #[serde(default)]
    pub playback_position_ticks: Ticks,
    #[serde(default)]
    pub play_count: i32,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub played: bool,
    pub key: String,
    pub item_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub likes: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played_percentage: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unplayed_item_count: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played_date: Option<String>,
}

/// `BaseItemDtoQueryResult` and every other `{Items, TotalRecordCount, StartIndex}` page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct QueryResult<T> {
    pub items: Vec<T>,
    pub total_record_count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_index: Option<i64>,
}

/// A page of items (`GET /Items`, `/Shows/{id}/Seasons`, ...).
pub type ItemsResponse = QueryResult<BaseItemDto>;
