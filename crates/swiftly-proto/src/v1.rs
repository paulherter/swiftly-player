// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Wire DTOs of the Swiftly API (`/swiftly/v1`, ARCHITECTURE.md 2.7a).
//!
//! Rules: camelCase fields, snake_case enum values, ids as 32 hex digits, times and durations in
//! milliseconds. Absent optional fields are omitted. Cursors are opaque strings: a client stores
//! and returns them and never reads them.

use serde::{Deserialize, Serialize};

pub mod play;

pub use crate::id::Id;
pub use crate::ticks::Ticks;

/// Every error body: `{code, message, requestId}`. `code` is a stable snake_case word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub request_id: String,
}

/// One start-check or runtime problem, with a plain fix line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// Stable id like `ZC-02`.
    pub id: String,
    pub severity: Severity,
    pub message: String,
    pub fix: String,
}

/// What anyone may see of a problem: its id and severity, never paths or error text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PublicProblem {
    pub id: String,
    pub severity: Severity,
}

impl From<&Problem> for PublicProblem {
    fn from(p: &Problem) -> Self {
        PublicProblem {
            id: p.id.clone(),
            severity: p.severity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Information only: never makes the server `Degraded`.
    Info,
    Warning,
    Error,
    /// A value this client does not know yet (a newer server).
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Ok,
    Degraded,
    Broken,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub status: HealthStatus,
    pub problems: Vec<PublicProblem>,
}

/// `GET /system/health` (admin): the full problems with their fix lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct AdminHealth {
    pub status: HealthStatus,
    pub problems: Vec<Problem>,
    /// One line about the metadata job, like `tmdb: off, pending: 12`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<String>,
    /// The traffic lights of the health page: database, disk, backup, jobs, watchdog, caches,
    /// outside connections (SEC-83, SEC-84).
    #[serde(default)]
    pub lights: Vec<Light>,
}

/// One line of the admin health page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Light {
    pub id: String,
    pub status: HealthStatus,
    /// One plain line: what is measured and the value.
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct System {
    pub name: String,
    pub server_id: Id,
    pub version: String,
    /// Always `"swiftly-engine"`: lets a client tell this server from a Jellyfin one.
    pub product: String,
    pub api_version: String,
    /// Optional capabilities a client may rely on (see `engine_api_swiftly::features`).
    pub features: Vec<String>,
    /// No admin exists yet: `POST /setup` is open (LOCAL only).
    pub setup_required: bool,
    /// The first admin exists but the setup wizard was not finished: the browser resumes at step 2.
    #[serde(default)]
    pub setup_pending: bool,
    /// Requests ("Anfragen") are on: a Seerr is connected and the admin did not switch them off.
    /// When false an app hides every request tab, button, menu entry and search hit.
    #[serde(default)]
    pub requests_enabled: bool,
    pub started_at: i64,
    pub status: HealthStatus,
    pub problems: Vec<PublicProblem>,
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    pub username: String,
    #[serde(default)]
    pub password: Option<crate::auth::RedactedString>,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub client: Option<String>,
    #[serde(default)]
    pub client_version: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LoginResponse {
    pub token: crate::auth::RedactedString,
    pub user: User,
    pub server_id: Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: Id,
    pub name: String,
    pub is_admin: bool,
}

/// One account on the login screen (`GET /auth/users`, LOCAL only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PublicUser {
    pub id: Id,
    pub name: String,
    pub has_password: bool,
    pub has_pin: bool,
}

/// `GET /me`: the signed-in account and the device behind the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Me {
    pub user: User,
    pub device_id: String,
    pub device_name: String,
    /// Highest official rating the account may see; `None` = no limit.
    pub parental_rating: Option<String>,
}

/// `POST /auth/quick-connect`: who asks. Every field is optional; the body may be empty.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct QuickConnectRequest {
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub client: Option<String>,
    #[serde(default)]
    pub client_version: Option<String>,
}

/// The answer to initiate: `code` and `qr` go on screen, `secret` stays on the requesting device.
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct QuickConnectStart {
    pub code: String,
    pub secret: crate::auth::RedactedString,
    /// Unix milliseconds; the code dies then (5 minutes after initiate).
    pub expires_at: i64,
    /// `swiftly://quickconnect?server=<origin>&code=<code>` for the Player's scanner.
    pub qr: String,
}

/// `POST /auth/quick-connect/poll`: the long poll. 200 with a `LoginResponse` once approved,
/// 204 when the wait ended without an answer (ask again), 404 for an unknown or dead code.
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct QuickConnectPoll {
    pub secret: crate::auth::RedactedString,
}

/// `GET /auth/quick-connect/{code}`: what the approving device shows before it decides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct QuickConnectInfo {
    pub code: String,
    pub client: String,
    pub device_name: String,
    pub client_version: String,
    pub approved: bool,
    pub expires_at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SetupRequest {
    pub username: String,
    pub password: crate::auth::RedactedString,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LibraryKind {
    Movies,
    Shows,
    Music,
    Videos,
    Mixed,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub id: Id,
    pub name: String,
    pub kind: LibraryKind,
    /// `idle`, `scanning`, `done`, `failed` or `offline`.
    pub scan_state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scan_at: Option<i64>,
    pub rev: u64,
    /// Files handled so far while scanning, when the total is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_done: Option<u64>,
    /// Files found in this scan, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LibraryList {
    pub libraries: Vec<Library>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Movie,
    Video,
    Series,
    Season,
    Episode,
    Collection,
    Artist,
    Album,
    Track,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct MediaFile {
    pub id: Id,
    pub name: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    /// Whole-file bitrate in bits per second (probed). Only the detail call fills it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<i64>,
    /// The version name of a file that shares its title with others (`1080p`, `Director's Cut`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_label: Option<String>,
    /// Video, audio and subtitle streams of this file, in `index` order (probed streams first,
    /// then subtitle files next to the video). Only the detail call fills it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub streams: Vec<Stream>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    #[serde(other)]
    Unknown,
}

/// One stream of a file, what a detail page shows (the values equal Jellyfin's `MediaStreams`).
/// `index` is global over all stream kinds of the file and is what the playback calls take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    pub index: u32,
    pub kind: StreamKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// ISO language code as stored (`eng`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The stream's own title tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A ready line like `English - EAC3 - 5.1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_title: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
    /// A subtitle file next to the video.
    pub is_external: bool,
    pub is_hearing_impaired: bool,
    /// Subtitles only: text (not a picture format).
    pub is_text: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_rate: Option<f64>,
    /// Bits per second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    /// Video: `SDR`, `HDR10`, `HDR10Plus`, `HLG`, `DOVI`, `DOVIWithHDR10` ... (Jellyfin's `VideoRangeType`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dv_profile: Option<u32>,
    /// Audio: channel count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    /// Audio: `stereo`, `5.1`, `7.1` ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_layout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    /// Video: ffprobe's `color_transfer` (`smpte2084`, `arib-std-b67`, `bt709` ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_transfer: Option<String>,
    /// Video: ffprobe's `color_primaries` (`bt2020`, `bt709` ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_primaries: Option<String>,
}

// `MediaFile` is `Eq`; the floats here are probed values, never NaN.
impl Eq for Stream {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct UserData {
    pub played: bool,
    pub play_count: u32,
    pub position_ms: i64,
    pub is_favorite: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played_at: Option<i64>,
    /// Containers only: children not played yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unplayed_count: Option<u32>,
}

/// `PATCH /user-data/{itemId}`: only the named fields change. `played` on a series or season
/// marks every episode.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UserDataPatch {
    #[serde(default)]
    pub played: Option<bool>,
    #[serde(default)]
    pub is_favorite: Option<bool>,
    #[serde(default)]
    pub position_ms: Option<i64>,
}

/// New items of one library for the home screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LatestRow {
    pub library_id: Id,
    pub name: String,
    pub items: Vec<Item>,
}

/// `GET /home`: continue watching, next up and the latest items per library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Home {
    pub continue_watching: Vec<Item>,
    pub next_up: Vec<Item>,
    pub latest: Vec<LatestRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: Id,
    pub library_id: Id,
    pub kind: ItemKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Id>,
    pub title: String,
    pub sort_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official_rating: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub community_rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season_number: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<u32>,
    pub added_at: i64,
    pub modified_at: i64,
    pub rev: u64,
    pub files: Vec<MediaFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_data: Option<UserData>,
    /// The primary picture (poster or cover); load it from `GET /images/{id}/primary?tag=`.
    /// Absent when the item has none of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageRef>,
    /// Every own picture by kind (`primary`, `backdrop`, `logo`, `thumb`, `banner`, `art`,
    /// `disc`); the first of each kind.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub images: std::collections::BTreeMap<String, ImageRef>,
    /// The collections (box sets) this title belongs to, A to Z. Only the detail call fills it;
    /// absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<CollectionRef>,
    /// Genre names. Only the detail call fills it; absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    /// Studio names with their stable ids (the ids equal the Jellyfin route's `Studios[].Id`).
    /// Only the detail call fills it; absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub studios: Vec<StudioRef>,
    /// Fields an administrator edited by hand (`title`, `sort_title`, `overview`, `year`,
    /// `genres`, `community_rating`, ...); refreshes leave them alone. Only the detail call
    /// fills it, and only for administrators.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked_fields: Vec<String>,
    /// First air or release date, unix ms (Jellyfin `PremiereDate`). Detail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premiere_at: Option<i64>,
    /// `Tmdb`, `Imdb`, `Tvdb`, `MusicBrainz` → id, the same keys as Jellyfin `ProviderIds`. Detail only.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub provider_ids: std::collections::BTreeMap<String, String>,
    /// Detail only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taglines: Vec<String>,
    /// Containers (series, season, album ...): direct children. Detail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_count: Option<u32>,
    /// Containers: all playable items below (a series' episodes). Detail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recursive_item_count: Option<u32>,
    /// Local trailers next to the item (Jellyfin `LocalTrailerCount`). Detail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_trailer_count: Option<u32>,
    /// Jellyfin `LocationType`; the engine only lists items that exist on disk, so `FileSystem`.
    /// Detail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_type: Option<String>,
}

/// A studio of a title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct StudioRef {
    pub id: Id,
    pub name: String,
}

/// `GET /items/latest`: the newest additions, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LatestPage {
    pub items: Vec<Item>,
}

/// A collection (box set) a title belongs to. Open it with `GET /items?collection={id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CollectionRef {
    pub id: Id,
    pub title: String,
}

/// One picture of an item. The tag changes whenever the picture does, so a URL that carries it
/// can be cached forever.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ImageRef {
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blurhash: Option<String>,
    /// Dominant colour as `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

/// Cast or crew entry of a title. The portrait is `/items/{id}/images/primary` with the person id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: Id,
    pub name: String,
    /// `actor`, `director`, `writer`, `producer`, `artist`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Set when a portrait exists (use it as the picture's cache tag).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_tag: Option<String>,
}

/// `GET /items/{id}/people`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeoplePage {
    pub people: Vec<Person>,
}

/// `GET /persons/{id}`: one person with the visible titles they are credited on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonDetail {
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    /// Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_date: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_tag: Option<String>,
    pub credits: Vec<Item>,
}

/// What an extra is (`GET /items/{id}/extras`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExtraKind {
    Trailer,
    BehindTheScenes,
    DeletedScene,
    Featurette,
    Interview,
    Scene,
    Short,
    Clip,
    Other,
    #[serde(other)]
    Unknown,
}

/// A trailer, featurette or other extra of a movie or series. `id` plays through the normal
/// playback routes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Extra {
    pub id: Id,
    pub kind: ExtraKind,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageRef>,
}

/// The extras of one item, trailers first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExtraList {
    pub items: Vec<Extra>,
}

/// One entry of the A-Z strip: a letter ("#" for digits and symbols) and the position of its first title in the
/// list `GET /items` pages through (sort title order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LetterEntry {
    pub letter: String,
    /// Offset of the first title with this letter (the `o<n>` cursor of `GET /items`).
    pub first: u64,
}

/// `GET /items/letters`: the A-Z strip of a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LetterIndex {
    /// Whether the list is worth a strip (the Player's rule: enough titles, at least two letters).
    pub shown: bool,
    pub total: u64,
    pub entries: Vec<LetterEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemPage {
    pub items: Vec<Item>,
    /// Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
// Payload types are fixed by the contract; boxing would change them.
#[allow(clippy::large_enum_variant)]
pub enum Change {
    Item {
        item: Item,
    },
    ItemRemoved {
        id: Id,
        library_id: Id,
    },
    UserData {
        item_id: Id,
        data: UserData,
    },
    Library {
        library: Library,
    },
    LibraryRemoved {
        id: Id,
    },
    /// A change kind this client does not know yet: skip it.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SyncPage {
    pub changes: Vec<Change>,
    pub cursor: String,
    pub has_more: bool,
}

/// `POST /admin/items/{id}/identify/search`: look for the right title. Both fields default to
/// the item's own title and year.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdentifySearchRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
}

/// One title the provider offers for a wrong match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdentifyCandidate {
    /// `tmdb`.
    pub provider: String,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdentifyCandidates {
    pub candidates: Vec<IdentifyCandidate>,
}

/// `POST /admin/items/{id}/identify`: match the item to this candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdentifyRequest {
    /// Defaults to `tmdb`.
    #[serde(default)]
    pub provider: Option<String>,
    pub id: String,
}

/// `PATCH /admin/items/{id}`: change fields by hand. Every field that is sent is written and
/// locked against later refreshes; fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemEditRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub sort_title: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub genres: Option<Vec<String>>,
    /// 0 to 10.
    #[serde(default)]
    pub community_rating: Option<f64>,
}

/// One picture the provider offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct RemoteImageOffer {
    /// `primary`, `backdrop` or `logo`.
    pub kind: String,
    /// Send this text back to `POST /admin/items/{id}/remote-images`.
    pub url: String,
    pub thumb_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub votes: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct RemoteImageList {
    pub images: Vec<RemoteImageOffer>,
}

/// `POST /admin/items/{id}/remote-images`: use one of the offered pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SetRemoteImageRequest {
    pub kind: String,
    pub url: String,
}
