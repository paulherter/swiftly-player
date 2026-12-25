//! Swiftly Engine detection: `GET {base}/swiftly/v1/system` first, then the old Jellyfin/Emby classifier.
//!
//! The Engine names itself with `product == "swiftly-engine"` and lists what it can do in `features[]`.
//! The core reads the list and never compares version numbers: a feature is there or it is not.

use std::time::Duration;

use serde::Deserialize;
use swiftly_model::PublicSystemInfo;
use swiftly_net::{ErrorKind, HttpTransport, ServerMove};

use crate::client::{JellyfinClient, Query};
use crate::session::ServerKind;

/// Longest time the Engine question may take before the old classifier takes over.
pub const ENGINE_PROBE_DEADLINE: Duration = Duration::from_secs(3);

/// The `product` an Engine answers with.
pub const ENGINE_PRODUCT: &str = "swiftly-engine";

/// `GET /swiftly/v1/system`. Every field is optional so an answer of another shape never fails the decode.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSystem {
    /// `"swiftly-engine"` on an Engine.
    #[serde(default)]
    pub product: Option<String>,
    /// Version of the v1 interface, informational.
    #[serde(default)]
    pub api_version: Option<String>,
    /// What this Engine offers (`"play-plan"`, `"requests"`, ...). Read as a set, never by version.
    #[serde(default)]
    pub features: Vec<String>,
    /// Display name.
    #[serde(default)]
    pub name: Option<String>,
    /// Server id.
    #[serde(default)]
    pub server_id: Option<String>,
    /// Version text of the server, informational.
    #[serde(default)]
    pub version: Option<String>,
    /// The admin switch "Anfragen"; missing means on.
    #[serde(default)]
    pub requests_enabled: Option<bool>,
}

impl EngineSystem {
    /// Is this answer an Engine's?
    pub fn is_engine(&self) -> bool {
        self.product.as_deref() == Some(ENGINE_PRODUCT)
    }

    /// Whether the shells show the Requests tab, row and search results. Default true.
    pub fn requests_on(&self) -> bool {
        self.requests_enabled.unwrap_or(true)
    }

    /// Whether the Engine lists `feature`.
    pub fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }
}

/// What the address check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detected {
    /// A Swiftly Engine answered `/swiftly/v1/system`.
    Engine(EngineSystem),
    /// No Engine; the old public-info answer (Jellyfin or Emby).
    Classic(PublicSystemInfo),
}

impl Detected {
    /// The kind of server found: Swiftly for an Engine, Jellyfin where the public info says so, else Emby.
    pub fn kind(&self) -> ServerKind {
        match self {
            Self::Engine(_) => ServerKind::Swiftly,
            Self::Classic(info) if info.looks_like_jellyfin() => ServerKind::Jellyfin,
            Self::Classic(_) => ServerKind::Emby,
        }
    }

    /// The public info of the server; for an Engine built from its own answer.
    pub fn public_info(&self) -> PublicSystemInfo {
        match self {
            Self::Classic(info) => info.clone(),
            Self::Engine(e) => PublicSystemInfo {
                server_name: e.name.clone(),
                version: e.version.clone(),
                id: e.server_id.clone(),
                product_name: e.product.clone(),
            },
        }
    }
}

impl<T: HttpTransport> JellyfinClient<T> {
    /// `GET swiftly/v1/system` with the short probe timeout. `Ok` for any 200 JSON answer;
    /// check [`EngineSystem::is_engine`].
    pub async fn engine_system(&self) -> Result<EngineSystem, ErrorKind> {
        self.engine_system_moved().await.map(|(system, _)| system)
    }

    async fn engine_system_moved(&self) -> Result<(EngineSystem, Option<ServerMove>), ErrorKind> {
        let mut req = self.get("swiftly/v1/system", &Query::new())?;
        req.timeout = Some(ENGINE_PROBE_DEADLINE);
        self.send_moved(req).await
    }

    /// The address check: the Engine question first (3 s), then the old classifier.
    ///
    /// # Errors
    /// The error of the old check when the Engine did not answer and the public info failed too.
    pub async fn detect(&self) -> Result<Detected, ErrorKind> {
        self.detect_moved().await.map(|(found, _)| found)
    }

    /// Like [`Self::detect`], with the address the server has moved to (`None`: it answers where it was asked).
    ///
    /// # Errors
    /// As [`Self::detect`].
    pub async fn detect_moved(&self) -> Result<(Detected, Option<ServerMove>), ErrorKind> {
        if let Ok((system, moved)) = self.engine_system_moved().await
            && system.is_engine()
        {
            return Ok((Detected::Engine(system), moved));
        }
        let (info, moved) = self.check_reachability_moved().await?;
        Ok((Detected::Classic(info), moved))
    }
}
