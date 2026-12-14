// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Users and sign-in (02 section 2).

use serde::{Deserialize, Serialize};

use std::fmt;

use crate::id::Id;

/// A string that is a secret (password, access token). `Debug` and `Display` print `***`; the wire form is the
/// plain string. Read it with [`RedactedString::expose`] only where it must be compared, stored or sent.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RedactedString(String);

impl RedactedString {
    /// Wraps a secret.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The real value.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for RedactedString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

impl fmt::Display for RedactedString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

impl From<String> for RedactedString {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// Body of `POST /Users/AuthenticateByName`. Seerr sends `{Username, Pw}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AuthenticateUserByName {
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pw: Option<RedactedString>,
}

/// `AuthenticationResult`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AuthenticationResult {
    pub user: UserDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_info: Option<SessionInfoDto>,
    pub access_token: RedactedString,
    pub server_id: Id,
}

/// `UserDto`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserDto {
    pub name: String,
    pub server_id: Id,
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_image_tag: Option<String>,
    pub has_password: bool,
    pub has_configured_password: bool,
    pub has_configured_easy_password: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_login_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<UserConfiguration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<UserPolicy>,
}

fn default_subtitle_mode() -> String {
    "Default".to_owned()
}

fn default_sync_play() -> String {
    "CreateAndJoinGroups".to_owned()
}

fn default_true() -> bool {
    true
}

/// `UserConfiguration`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserConfiguration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_language_preference: Option<String>,
    #[serde(default)]
    pub play_default_audio_track: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_language_preference: Option<String>,
    #[serde(default)]
    pub display_missing_episodes: bool,
    #[serde(default)]
    pub grouped_folders: Vec<Id>,
    /// `Default`, `Always`, `OnlyForced`, `None`, `Smart`. Always sent: the Kotlin SDK needs it.
    #[serde(default = "default_subtitle_mode")]
    pub subtitle_mode: String,
    #[serde(default)]
    pub display_collections_view: bool,
    #[serde(default)]
    pub enable_local_password: bool,
    #[serde(default)]
    pub ordered_views: Vec<Id>,
    #[serde(default)]
    pub latest_items_excludes: Vec<Id>,
    #[serde(default)]
    pub my_media_excludes: Vec<Id>,
    #[serde(default)]
    pub hide_played_in_latest: bool,
    #[serde(default)]
    pub remember_audio_selections: bool,
    #[serde(default)]
    pub remember_subtitle_selections: bool,
    #[serde(default)]
    pub enable_next_episode_auto_play: bool,
}

impl Default for UserConfiguration {
    fn default() -> Self {
        Self {
            audio_language_preference: None,
            play_default_audio_track: false,
            subtitle_language_preference: None,
            display_missing_episodes: false,
            grouped_folders: Vec::new(),
            subtitle_mode: default_subtitle_mode(),
            display_collections_view: false,
            enable_local_password: false,
            ordered_views: Vec::new(),
            latest_items_excludes: Vec::new(),
            my_media_excludes: Vec::new(),
            hide_played_in_latest: false,
            remember_audio_selections: false,
            remember_subtitle_selections: false,
            enable_next_episode_auto_play: false,
        }
    }
}

/// `UserPolicy`. Seerr needs `IsAdministrator` for the first admin sign-in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserPolicy {
    pub is_administrator: bool,
    #[serde(default)]
    pub is_hidden: bool,
    #[serde(default)]
    pub is_disabled: bool,
    #[serde(default)]
    pub enable_all_folders: bool,
    #[serde(default)]
    pub enabled_folders: Vec<Id>,
    #[serde(default)]
    pub enable_all_devices: bool,
    #[serde(default)]
    pub enable_media_playback: bool,
    #[serde(default)]
    pub enable_audio_playback_transcoding: bool,
    #[serde(default)]
    pub enable_video_playback_transcoding: bool,
    #[serde(default)]
    pub enable_playback_remuxing: bool,
    #[serde(default)]
    pub enable_content_downloading: bool,
    #[serde(default)]
    pub enable_remote_access: bool,
    #[serde(default)]
    pub enable_live_tv_access: bool,
    #[serde(default)]
    pub enable_live_tv_management: bool,
    #[serde(default)]
    pub enable_content_deletion: bool,
    #[serde(default)]
    pub enable_user_preference_access: bool,
    // Jellyfin's `UserPolicy` defaults; the Kotlin SDK needs every one of these.
    #[serde(default)]
    pub enable_remote_control_of_other_users: bool,
    #[serde(default = "default_true")]
    pub enable_shared_device_control: bool,
    #[serde(default)]
    pub force_remote_source_transcoding: bool,
    #[serde(default = "default_true")]
    pub enable_sync_transcoding: bool,
    #[serde(default = "default_true")]
    pub enable_media_conversion: bool,
    #[serde(default = "default_true")]
    pub enable_all_channels: bool,
    #[serde(default)]
    pub invalid_login_attempt_count: i32,
    #[serde(default = "default_true")]
    pub enable_public_sharing: bool,
    #[serde(default)]
    pub enable_collection_management: bool,
    #[serde(default)]
    pub enable_subtitle_management: bool,
    #[serde(default)]
    pub enable_lyric_management: bool,
    #[serde(default)]
    pub login_attempts_before_lockout: i32,
    #[serde(default)]
    pub max_active_sessions: i32,
    #[serde(default)]
    pub remote_client_bitrate_limit: i32,
    /// Jellyfin `UnratedItem` names (`Movie`, `Series`, ...) hidden while they have no rating.
    #[serde(default)]
    pub block_unrated_items: Vec<String>,
    pub authentication_provider_id: String,
    pub password_reset_provider_id: String,
    /// `CreateAndJoinGroups`, `JoinGroups`, `None`; always sent (Jellyfin's default is `CreateAndJoinGroups`).
    #[serde(default = "default_sync_play")]
    pub sync_play_access: String,
}

/// `SessionInfoDto` (the fields clients read from the sign-in answer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SessionInfoDto {
    pub id: String,
    pub user_id: Id,
    pub user_name: String,
    pub client: String,
    pub device_id: String,
    pub device_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_end_point: Option<String>,
    /// Always sent (the Kotlin SDK needs it).
    pub last_activity_date: String,
    pub last_playback_check_in: String,
    #[serde(default)]
    pub has_custom_device_name: bool,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub supports_media_control: bool,
    #[serde(default)]
    pub supports_remote_control: bool,
    pub server_id: Id,
    #[serde(default)]
    pub playable_media_types: Vec<String>,
    #[serde(default)]
    pub supported_commands: Vec<String>,
}

#[cfg(feature = "openapi")]
impl utoipa::PartialSchema for RedactedString {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .into()
    }
}

#[cfg(feature = "openapi")]
impl utoipa::ToSchema for RedactedString {}
