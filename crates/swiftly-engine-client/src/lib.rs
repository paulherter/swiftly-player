//! Client of the Swiftly Engine v1 API (`/swiftly/v1`), typed with the vendored `swiftly-proto`.
//!
//! * [`EngineClient`] is generic over [`swiftly_net::HttpTransport`]: one method per endpoint.
//! * [`uses_v1`] is the one place that decides, per method, whether v1 or the Jellyfin path is used.
//!   Detection itself stays in `swiftly-jellyfin` (`detect`, [`swiftly_jellyfin::EngineSystem`]).
#![deny(missing_docs)]

mod client;
mod error;
pub mod livetv;
pub mod map;
mod support;

pub use client::{EngineClient, EngineConfig, ItemsQuery};
pub use error::{ApiCode, EngineError};
pub use support::{EngineMethod, required_feature, uses_v1};
pub use swiftly_proto::v1;
