// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! WebSocket messages and remote control (02 section 1.6).

use serde::{Deserialize, Serialize};

use crate::id::Id;
use crate::ticks::Ticks;

/// A WebSocket message: `{MessageType, MessageId, Data}`. `ForceKeepAlive` and `KeepAlive`
/// carry a number (seconds) as `Data`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SocketMessage {
    pub message_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// `GeneralCommand` (`POST /Sessions/{id}/Command`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GeneralCommand {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controlling_user_id: Option<Id>,
    #[serde(default)]
    pub arguments: std::collections::BTreeMap<String, String>,
}

/// `PlayRequest` (the `Play` socket message data).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlayRequest {
    pub item_ids: Vec<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_position_ticks: Option<Ticks>,
    /// `PlayNow`, `PlayNext`, `PlayLast`, ...
    pub play_command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_source_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_stream_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_stream_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_index: Option<i32>,
}
