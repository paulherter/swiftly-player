// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Live TV for people (`/swiftly/v1/livetv/...`, LIVE-3): the channel line-up, groups, favourites,
//! the guide, one programme, and the play plan of a channel. Same rules as `v1`: camelCase fields,
//! snake_case enum values, ids as 32 hex digits, times in milliseconds since 1970, absent
//! optional fields are omitted. A client ignores enum values it does not know (`Unknown`).
//!
//! Admin routes (`/admin/livetv/...`) are not typed here; they speak plain JSON.

use serde::{Deserialize, Serialize};

use crate::v1::Id;
use crate::v1::play::{Capabilities, PlanResponse, PlayMethod};

/// What is known about a channel's stream. Absent: nothing is known against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum StreamHealth {
    /// The stream did not answer at the last check. Every entry of the channel is dead.
    Dead,
    /// The stream answers only in one country (the channel's best entry is geo-blocked).
    Geo,
    #[serde(other)]
    Unknown,
}

/// What a guide entry is, from the categories of the guide data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ProgramKind {
    Movie,
    Series,
    News,
    Sports,
    Kids,
    Other,
    #[serde(other)]
    Unknown,
}

/// `GET /livetv`: whether to show the Live TV tab, and what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveInfo {
    /// At least one channel this person may see. False: hide the tab.
    pub enabled: bool,
    pub channels: u32,
    pub groups: u32,
    pub favorites: u32,
    /// Earliest start and latest end of any programme in the guide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide_from_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide_to_ms: Option<i64>,
}

/// One programme of the guide. The guide lists leave `overview` out; the detail route has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveProgram {
    pub id: Id,
    /// The channel's id in the line-up (not an alternate's).
    pub channel_id: Id,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    pub start_ms: i64,
    pub end_ms: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    pub kind: ProgramKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<i32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_new: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_repeat: bool,
}

/// Another stream of the same channel (the same guide id or name from a second source).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveAlternate {
    /// Pass it as `sourceId` of the plan to play this one.
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<StreamHealth>,
}

/// A channel of the line-up. Duplicates are already collapsed: one channel, its other streams
/// under `alternates`. `id` is stable: it does not change when a stream dies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveChannel {
    pub id: Id,
    /// Channel number as the playlist writes it (`"1"`, `"5.1"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub name: String,
    /// Path of the logo (with `?tag=`), relative to the server; absent when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_tag: Option<String>,
    /// A channel may be in several groups (`group-title="News;Kids"`).
    #[serde(default)]
    pub groups: Vec<String>,
    pub favorite: bool,
    /// On air at the moment of the request. Absent without guide data or with `now=false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<LiveProgram>,
    /// The programme after `now`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<LiveProgram>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<StreamHealth>,
    /// The other streams of this channel, in play order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternates: Vec<LiveAlternate>,
    /// An own channel made from the library: it is played with `POST /livetv/channels/{id}/play`
    /// (the programme on air, at the right place), not with `POST /livetv/plan`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
}

/// `GET /livetv/channels`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveChannelPage {
    pub items: Vec<LiveChannel>,
    /// Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// All channels that match, not only this page.
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveGroup {
    /// The name as the playlist writes it; also the `group` filter value.
    pub name: String,
    pub channels: u32,
}

/// `GET /livetv/groups`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveGroupList {
    pub groups: Vec<LiveGroup>,
    pub favorites: u32,
    /// All channels, whatever the group.
    pub total: u32,
}

/// One row of the guide: a channel and its programmes inside the window, by start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveGuideRow {
    /// Without `now` and `next`: the row's programmes say it.
    pub channel: LiveChannel,
    pub programs: Vec<LiveProgram>,
}

/// `GET /livetv/guide`: a time window, paged by channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveGuidePage {
    pub from_ms: i64,
    pub to_ms: i64,
    pub rows: Vec<LiveGuideRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub total: u32,
}

/// `GET /livetv/programs/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveProgramDetail {
    pub program: LiveProgram,
    pub channel: LiveChannel,
    /// On air at the moment of the request.
    pub on_air: bool,
}

/// `POST /livetv/plan`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LivePlanRequest {
    /// A channel id; the id of an alternate works too (it then asks for that stream).
    pub channel_id: Id,
    /// Play this alternate (an id from `alternates`) instead of the best stream.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<Id>,
}

/// The answer: where to play. The engine passes the station's bytes through; nothing is
/// transcoded. Close the stream with `DELETE /livetv/streams/{streamId}` when the player stops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LivePlan {
    /// 32 hex digits; names this open stream (`DELETE /livetv/streams/{streamId}`).
    pub stream_id: String,
    pub method: PlayMethod,
    /// Signed, scoped to this open stream, no device token inside. Valid until `expiresAt`.
    pub url: String,
    pub expires_at: i64,
    /// `mpegts` (one endless transport stream) or `hls` (a playlist).
    pub container: String,
    /// Always true: there is no end and no seeking.
    pub is_live: bool,
    /// The stream that was picked (the channel's own id or one of its alternates).
    pub source_id: Id,
    pub channel: LiveChannel,
}

/// `POST /livetv/channels/{id}/play`: how the player wants to play the programme on air. The
/// fields are those of `PlanRequest` without the item and the start (the server picks both).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnPlayRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Capabilities>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_index: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_index: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub burn_subtitle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bitrate_kbps: Option<u32>,
}

/// What an own channel shows in a time span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum OwnSlotKind {
    /// A title of the library.
    Item,
    /// A filler title between two programmes.
    Filler,
    /// Nothing to play: a pause (no filler is set up).
    Pause,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnSlot {
    pub kind: OwnSlotKind,
    pub start_ms: i64,
    pub end_ms: i64,
    /// The library item that plays; absent in a pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<Id>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<u32>,
}

/// The answer of `POST /livetv/channels/{id}/play`: the programme on air with the engine's normal
/// play plan for its item, started `offsetMs` into it. When `switchAtMs` has come, ask again: the
/// next programme follows without a gap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnPlay {
    pub channel_id: Id,
    pub slot: OwnSlot,
    /// How far into the item the programme is (now minus the slot start); the plan's `startMs`.
    pub offset_ms: i64,
    /// When this programme ends (Unix ms); the same as `slot.endMs`.
    pub switch_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<OwnSlot>,
    /// The play plan of the item. Absent during a pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<PlanResponse>,
}
