// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Wire forms of the playback decision (ARCHITECTURE.md 2.7a): what a player can do, what the
//! server answers. Only types here; the decision logic lives behind `PlaybackDecider` in
//! `engine-core`.

use serde::{Deserialize, Serialize};

use super::Id;

/// What a player can decode and show. Lists are lower-case words (`mp4`, `h264`, `aac`, `srt`);
/// the server sorts and de-duplicates them before it hashes the profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    #[serde(default)]
    pub containers: Vec<String>,
    #[serde(default)]
    pub video_codecs: Vec<String>,
    #[serde(default)]
    pub audio_codecs: Vec<String>,
    /// Subtitle formats the player renders itself (`vtt`, `srt`, `ass`, `pgs`).
    #[serde(default)]
    pub subtitles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bitrate: Option<u64>,
    #[serde(default)]
    pub hdr: bool,
    #[serde(default)]
    pub dv: bool,
    /// The browser can run Media Source Extensions (HLS through a script).
    #[serde(default)]
    pub mse: bool,
    /// The browser decodes video in software when no hardware decoder takes the codec.
    #[serde(default)]
    pub sw_video: bool,
    /// The browser can decode audio the platform lacks (side audio in WASM).
    #[serde(default)]
    pub wasm_audio: bool,
    /// Tallest picture the browser decodes in software.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_sw_height: Option<u32>,
}

impl Capabilities {
    /// Lower-case, sorted, without duplicates: equal profiles hash equal.
    pub fn normalised(mut self) -> Capabilities {
        for list in [
            &mut self.containers,
            &mut self.video_codecs,
            &mut self.audio_codecs,
            &mut self.subtitles,
        ] {
            for w in list.iter_mut() {
                *w = w.trim().to_ascii_lowercase();
            }
            list.retain(|w| !w.is_empty() && w.len() <= 32);
            list.sort();
            list.dedup();
            list.truncate(64);
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PlayMethod {
    DirectPlay,
    DirectStream,
    RemuxAudio,
    Transcode,
    /// The server cannot make this playable for the player: it needs another player.
    NeedsPlayer,
    #[serde(other)]
    Unknown,
}

/// Why the method is not Direct Play (or what made it so).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    ContainerUnsupported,
    VideoCodecUnsupported,
    AudioCodecUnsupported,
    ResolutionTooHigh,
    BitrateTooHigh,
    HdrUnsupported,
    NoTranscoder,
    /// The file needs a video conversion and the admin has turned transcoding off.
    TranscodingOff,
    /// An audio track other than the first one is chosen: a `<video>` cannot switch tracks.
    AudioTrackSelected,
    /// The chosen text subtitle has to be pulled out of the file.
    SubtitleExtraction,
    /// The chosen image subtitle is burned into the picture.
    SubtitleBurnIn,
    /// The file has not been read yet: nothing is known about its streams.
    NotProbed,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CapabilitiesId {
    pub capabilities_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PrepareRequest {
    pub item_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PrepareResponse {
    pub play_session_id: String,
    pub file_id: Id,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanRequest {
    pub item_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<Id>,
    /// A session from `/playback/prepare`; else the plan starts one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Capabilities>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_index: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_index: Option<u32>,
    /// What the client's line carries, in kbit/s. At or below 10000 the plan serves the
    /// optimized version (an HLS ladder) when the file has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bitrate_kbps: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanFont {
    pub index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanStream {
    pub index: u32,
    /// `video`, `audio` or `subtitle`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanResponse {
    pub play_session_id: String,
    pub capabilities_id: String,
    pub method: PlayMethod,
    /// Signed, short-lived, scoped to this play session. No device token inside (SEC-41).
    pub url: String,
    pub expires_at: i64,
    pub reasons: Vec<Reason>,
    /// Stream index of the audio track the plan plays (the user's choice, else the best the client
    /// decodes). A client that asked for none passes this to the stream.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_index: Option<u32>,
    pub file_id: Id,
    pub container: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    pub start_ms: i64,
    pub streams: Vec<PlanStream>,
    /// Fonts attached to the file (MKV attachments), for a player that draws ASS itself. Served
    /// at `/play/{id}/fonts/{index}?sig=`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<PlanFont>,
    /// Text the client may show next to the reasons (only when something needs saying, e.g.
    /// `transcoding_off`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// `url` is the master playlist of an optimized version (HLS ladder), not the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optimized: bool,
    /// The versions of this file a player can switch between: the original and the pre-made levels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<PlanVersion>,
    /// One master playlist with the original (copy remux) and the optimized levels, for a player
    /// whose own ABR switches between them. Present when the file has a ready ladder and the
    /// client's line is under 30 Mbit/s (`maxBitrateKbps`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ladder_url: Option<String>,
    /// Skippable parts of the file (intro, recap, outro, ...), ordered by start. Always present;
    /// empty when none were found.
    #[serde(default)]
    pub segments: Vec<PlanSegment>,
    /// The preview-thumbnail sheets of the file, when the server made them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trickplay: Option<PlanTrickplay>,
    /// Chapter marks of the file, ordered by start. Always present; empty when none exist.
    #[serde(default)]
    pub chapters: Vec<PlanChapter>,
}

/// What kind of part a [`PlanSegment`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    Intro,
    Recap,
    Outro,
    Preview,
    Commercial,
    #[serde(other)]
    Unknown,
}

/// A part of the file a player can skip (`startMs`..`endMs`, in the file's own time).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanSegment {
    pub kind: SegmentKind,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// Preview thumbnails: `tileWidth x tileHeight` tiles of `width x height` pixels per sheet, one
/// tile every `intervalMs`. Sheet `n` is `urlTemplate` with `{index}` replaced by `n`; fetch it
/// with the same credentials as any other API call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanTrickplay {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub thumbnail_count: u32,
    pub interval_ms: u32,
    pub url_template: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanChapter {
    pub start_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// One version of a file in a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanVersion {
    /// `original` or the level folder (`720p`).
    pub id: String,
    /// `original` or `optimized`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Declared rate of the version in kbit/s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate_kbps: Option<u32>,
}

/// `GET /playback/bandwidth` answers with bytes; this is what `GET /playback/bandwidth/last` says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct BandwidthLast {
    /// The speed of the caller's last test in kbit/s, if one is younger than a week.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kbps: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProgressRequest {
    pub position_ms: i64,
    #[serde(default)]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_index: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct StopRequest {
    pub position_ms: i64,
}

/// `GET /search`: hits grouped by kind, best first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub movies: Vec<super::Item>,
    pub series: Vec<super::Item>,
    pub episodes: Vec<super::Item>,
    pub music: Vec<super::Item>,
    pub people: Vec<PersonHit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonHit {
    pub id: Id,
    pub name: String,
}
