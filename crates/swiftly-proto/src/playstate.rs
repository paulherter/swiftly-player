// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Playback reports: `POST /Sessions/Playing`, `/Playing/Progress`, `/Playing/Stopped` (02 section 4.3).

use serde::{Deserialize, Serialize};

use crate::enums::PlayMethod;
use crate::id::Id;
use crate::ticks::Ticks;

/// `PlaybackStartInfo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlaybackStartInfo {
    pub item_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_source_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_ticks: Option<Ticks>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_session_id: Option<String>,
    #[serde(default)]
    pub can_seek: bool,
    #[serde(default)]
    pub is_paused: bool,
    #[serde(default)]
    pub is_muted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_stream_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_stream_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_level: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_method: Option<PlayMethod>,
}

/// `PlaybackProgressInfo`: the start fields plus the event name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlaybackProgressInfo {
    #[serde(flatten)]
    pub start: PlaybackStartInfo,
    /// `TimeUpdate`, `Pause`, `Unpause`, `VolumeChange`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_name: Option<String>,
}

/// `PlaybackStopInfo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlaybackStopInfo {
    pub item_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_source_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_ticks: Option<Ticks>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_session_id: Option<String>,
    #[serde(default)]
    pub failed: bool,
}
