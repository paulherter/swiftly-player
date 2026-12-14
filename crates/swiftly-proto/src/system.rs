// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `/System/Info/Public` and `/System/Info`.

use serde::{Deserialize, Serialize};

use crate::id::Id;

/// `PublicSystemInfo`: what clients read before sign-in. `ProductName` must be
/// `"Jellyfin Server"` and `Version` a 10.x string (see [`crate::JELLYFIN_COMPAT_LEVEL`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PublicSystemInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_address: Option<String>,
    pub server_name: String,
    pub version: String,
    pub product_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operating_system: Option<String>,
    pub id: Id,
    pub startup_wizard_completed: bool,
}

/// `SystemInfo` (admin view): the public fields plus paths and capabilities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SystemInfo {
    #[serde(flatten)]
    pub public: PublicSystemInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operating_system_display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_name: Option<String>,
    #[serde(default)]
    pub has_pending_restart: bool,
    #[serde(default)]
    pub is_shutting_down: bool,
    #[serde(default)]
    pub supports_library_monitor: bool,
    #[serde(default)]
    pub web_socket_port_number: i32,
    #[serde(default)]
    pub completed_installations: Vec<serde_json::Value>,
    #[serde(default)]
    pub can_self_restart: bool,
    #[serde(default)]
    pub can_launch_web_browser: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program_data_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items_by_name_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal_metadata_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcoding_temp_path: Option<String>,
    #[serde(default)]
    pub has_update_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_architecture: Option<String>,
}
