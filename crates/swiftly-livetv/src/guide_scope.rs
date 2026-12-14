//! Whether a guide request covers one channel list or the whole lineup.

use serde::{Deserialize, Serialize};

/// How a server answers a guide request: Jellyfin/Emby per channel list, Plex for the whole lineup.
/// A caller fetches a `Global` window once and marks every channel page of it as loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuideScope {
    PerChannel,
    Global,
}
