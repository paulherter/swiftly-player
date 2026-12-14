//! `CodeWait` (CORE-PLAN 3.4): the machine lives in `swiftly-model`, below the Jellyfin client, so Quick Connect
//! (`swiftly-jellyfin`) and the Plex PIN poll and the sign-in flow all use the same one.

pub use swiftly_model::code_wait::*;
