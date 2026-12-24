//! The exported Swiftly Engine client (`swiftly-engine-client`): one object, one async method per v1 call that
//! exists today, over the host's HTTP (the same [`CoreTransport`] every other client uses). The records mirror the
//! typed answers of `swiftly-proto` (ids as 32-hex strings, times in milliseconds); nothing here decides anything
//! except [`engine_uses_v1`], which forwards to the one v1-or-Jellyfin decision of the client crate.

use std::collections::HashMap;
use std::sync::Arc;

use swiftly_engine_client::v1;
use swiftly_engine_client::v1::play;
use swiftly_engine_client::{EngineClient, EngineConfig, EngineError, EngineMethod, ItemsQuery};
use swiftly_jellyfin::EngineSystem;
use swiftly_net::ErrorKind;

use crate::error::CoreError;
use crate::transport::CoreTransport;

// ---------------------------------------------------------------- decision

/// One call of the v1 API; the unit of the v1-or-Jellyfin decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineCall {
    /// `GET /system`.
    System,
    /// `POST /auth/login`.
    Login,
    /// `GET /me`.
    Me,
    /// `GET /libraries`.
    Libraries,
    /// `GET /home`.
    Home,
    /// `GET /items`.
    Items,
    /// `GET /items/{id}`.
    Item,
    /// `GET /items/latest` (the new-additions rail per library).
    Latest,
    /// `GET /user-data/{id}`.
    UserDataGet,
    /// `PATCH /user-data/{id}`.
    UserDataPatch,
    /// `POST /playback/plan`.
    PlaybackPlan,
    /// `GET /sync`.
    Sync,
    /// `GET /items/{id}/people`.
    People,
    /// `GET /persons/{id}`.
    Person,
    /// `GET /items/{id}/extras`.
    Extras,
    /// `GET /search`.
    Search,
    /// `POST /playback/capabilities`.
    PlaybackCapabilities,
    /// `POST /playback/prepare`.
    PlaybackPrepare,
    /// `POST /playback/{id}/progress`.
    PlaybackProgress,
    /// `POST /playback/{id}/stop`.
    PlaybackStop,
    /// `GET /playback/bandwidth` and `/playback/bandwidth/last`.
    Bandwidth,
    /// `POST /auth/quick-connect`, `.../poll`, `GET .../{code}`.
    QuickConnect,
    /// `POST /auth/quick-connect/{code}/approve`.
    QuickConnectApprove,
    /// `POST /auth/quick-connect/{code}/deny`.
    QuickConnectDeny,
}

impl From<EngineCall> for EngineMethod {
    fn from(c: EngineCall) -> Self {
        match c {
            EngineCall::System => Self::System,
            EngineCall::Login => Self::Login,
            EngineCall::Me => Self::Me,
            EngineCall::Libraries => Self::Libraries,
            EngineCall::Home => Self::Home,
            EngineCall::Items => Self::Items,
            EngineCall::Item => Self::Item,
            EngineCall::Latest => Self::Latest,
            EngineCall::UserDataGet => Self::UserDataGet,
            EngineCall::UserDataPatch => Self::UserDataPatch,
            EngineCall::PlaybackPlan => Self::PlaybackPlan,
            EngineCall::Sync => Self::Sync,
            EngineCall::People => Self::People,
            EngineCall::Person => Self::Person,
            EngineCall::Extras => Self::Extras,
            EngineCall::Search => Self::Search,
            EngineCall::PlaybackCapabilities => Self::PlaybackCapabilities,
            EngineCall::PlaybackPrepare => Self::PlaybackPrepare,
            EngineCall::PlaybackProgress => Self::PlaybackProgress,
            EngineCall::PlaybackStop => Self::PlaybackStop,
            EngineCall::Bandwidth => Self::Bandwidth,
            EngineCall::QuickConnect => Self::QuickConnect,
            EngineCall::QuickConnectApprove => Self::QuickConnectApprove,
            EngineCall::QuickConnectDeny => Self::QuickConnectDeny,
        }
    }
}

/// Every call, for tables in the hosts.
#[uniffi::export]
pub fn engine_all_calls() -> Vec<EngineCall> {
    vec![
        EngineCall::System,
        EngineCall::Login,
        EngineCall::Me,
        EngineCall::Libraries,
        EngineCall::Home,
        EngineCall::Items,
        EngineCall::Item,
        EngineCall::Latest,
        EngineCall::UserDataGet,
        EngineCall::UserDataPatch,
        EngineCall::PlaybackPlan,
        EngineCall::Sync,
        EngineCall::People,
        EngineCall::Person,
        EngineCall::Extras,
        EngineCall::Search,
        EngineCall::PlaybackCapabilities,
        EngineCall::PlaybackPrepare,
        EngineCall::PlaybackProgress,
        EngineCall::PlaybackStop,
        EngineCall::Bandwidth,
        EngineCall::QuickConnect,
        EngineCall::QuickConnectApprove,
        EngineCall::QuickConnectDeny,
    ]
}

/// The one decision: use v1 for `call`, or keep the Jellyfin path? `product` and `features` are the answer of
/// `GET /swiftly/v1/system` (or `None` / empty when the server is no Engine). Never by version number.
#[uniffi::export]
pub fn engine_uses_v1(product: Option<String>, features: Vec<String>, call: EngineCall) -> bool {
    let system = EngineSystem {
        product,
        features,
        ..EngineSystem::default()
    };
    swiftly_engine_client::uses_v1(&system, call.into())
}

/// The `features[]` word a call needs; `None` = part of the v1 base every Engine has.
#[uniffi::export]
pub fn engine_required_feature(call: EngineCall) -> Option<String> {
    swiftly_engine_client::required_feature(call.into()).map(str::to_owned)
}

// ---------------------------------------------------------------- failures

/// What kind of failure an Engine call had (see [`EngineFailureInfo`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineFailureKind {
    /// A call that needs a sign-in was made without a token.
    NotSignedIn,
    /// The server address or an id is not valid.
    InvalidRequest,
    /// The request did not get through (network, certificate, timeout).
    Transport,
    /// The request was cancelled.
    Cancelled,
    /// The Engine answered with a v1 error body.
    Api,
    /// A non-2xx answer that is no v1 error body (a gateway, a proxy).
    Status,
    /// A 2xx answer that does not decode.
    Decode,
}

impl EngineFailureKind {
    fn word(self) -> &'static str {
        match self {
            Self::NotSignedIn => "not_signed_in",
            Self::InvalidRequest => "invalid_request",
            Self::Transport => "transport",
            Self::Cancelled => "cancelled",
            Self::Api => "api",
            Self::Status => "status",
            Self::Decode => "decode",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "not_signed_in" => Self::NotSignedIn,
            "invalid_request" => Self::InvalidRequest,
            "transport" => Self::Transport,
            "cancelled" => Self::Cancelled,
            "api" => Self::Api,
            "status" => Self::Status,
            "decode" => Self::Decode,
            _ => return None,
        })
    }
}

/// The structured form of a failed Engine call. Async exports can only throw `CoreError`, so the message of the
/// thrown `CoreError.Failed` carries it; [`engine_failure_info`] reads it back.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineFailureInfo {
    /// Which kind of failure.
    pub kind: EngineFailureKind,
    /// HTTP status (`Api`, `Status`), else 0.
    pub status: u16,
    /// The stable v1 `code` word (`not_found`, `cursor_expired`, `capabilities_unknown`, ...), `Api` only.
    pub code: Option<String>,
    /// Developer text for the log; never shown to the user.
    pub text: String,
}

const FAILURE_PREFIX: &str = "engine-failure";

fn failure_message(info: &EngineFailureInfo) -> String {
    format!(
        "{FAILURE_PREFIX}|{}|{}|{}|{}",
        info.kind.word(),
        info.status,
        info.code.as_deref().unwrap_or(""),
        info.text
    )
}

fn failure_info(e: &EngineError) -> EngineFailureInfo {
    let (kind, status, code, text) = match e {
        EngineError::NotSignedIn => (EngineFailureKind::NotSignedIn, 0, None, e.to_string()),
        EngineError::InvalidUrl => (EngineFailureKind::InvalidRequest, 0, None, e.to_string()),
        EngineError::Transport(ErrorKind::Cancelled) => {
            (EngineFailureKind::Cancelled, 0, None, e.to_string())
        }
        EngineError::Transport(_) => (EngineFailureKind::Transport, 0, None, e.to_string()),
        EngineError::Api { status, body, .. } => (
            EngineFailureKind::Api,
            *status,
            Some(body.code.clone()),
            body.message.clone(),
        ),
        EngineError::Status { status, .. } => {
            (EngineFailureKind::Status, *status, None, e.to_string())
        }
        EngineError::Decode(_) => (EngineFailureKind::Decode, 0, None, e.to_string()),
    };
    EngineFailureInfo {
        kind,
        status,
        code,
        text: text.replace(['\n', '\r'], " "),
    }
}

fn fail(e: &EngineError) -> CoreError {
    CoreError::Failed {
        message: failure_message(&failure_info(e)),
    }
}

fn invalid(what: &str) -> CoreError {
    CoreError::Failed {
        message: failure_message(&EngineFailureInfo {
            kind: EngineFailureKind::InvalidRequest,
            status: 0,
            code: None,
            text: format!("invalid {what}"),
        }),
    }
}

/// Reads the structured failure out of the `message` of a `CoreError.Failed` thrown by an Engine call; `None` for
/// any other message.
#[uniffi::export]
pub fn engine_failure_info(message: String) -> Option<EngineFailureInfo> {
    let mut parts = message.splitn(5, '|');
    if parts.next()? != FAILURE_PREFIX {
        return None;
    }
    let kind = EngineFailureKind::from_word(parts.next()?)?;
    let status = parts.next()?.parse().ok()?;
    let code = parts.next()?;
    let text = parts.next()?.to_owned();
    Some(EngineFailureInfo {
        kind,
        status,
        code: (!code.is_empty()).then(|| code.to_owned()),
        text,
    })
}

// ---------------------------------------------------------------- records

/// Server health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineHealth {
    /// All fine.
    Ok,
    /// Works with problems.
    Degraded,
    /// Broken.
    Broken,
    /// A value this client does not know.
    Unknown,
}

impl From<v1::HealthStatus> for EngineHealth {
    fn from(s: v1::HealthStatus) -> Self {
        match s {
            v1::HealthStatus::Ok => Self::Ok,
            v1::HealthStatus::Degraded => Self::Degraded,
            v1::HealthStatus::Broken => Self::Broken,
            v1::HealthStatus::Unknown => Self::Unknown,
        }
    }
}

/// `GET /system`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineSystemInfo {
    /// Display name.
    pub name: String,
    /// Server id (32 hex).
    pub server_id: String,
    /// Version text, informational.
    pub version: String,
    /// `"swiftly-engine"`.
    pub product: String,
    /// Version of the v1 interface, informational.
    pub api_version: String,
    /// What this Engine offers; read as a set.
    pub features: Vec<String>,
    /// Requests ("Anfragen") are on.
    pub requests_enabled: bool,
    /// Health.
    pub status: EngineHealth,
}

impl From<v1::System> for EngineSystemInfo {
    fn from(s: v1::System) -> Self {
        Self {
            name: s.name,
            server_id: s.server_id.to_string(),
            version: s.version,
            product: s.product,
            api_version: s.api_version,
            features: s.features,
            requests_enabled: s.requests_enabled,
            status: s.status.into(),
        }
    }
}

/// An account.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineUser {
    /// User id (32 hex).
    pub id: String,
    /// Name.
    pub name: String,
    /// Administrator.
    pub is_admin: bool,
}

impl From<v1::User> for EngineUser {
    fn from(u: v1::User) -> Self {
        Self {
            id: u.id.to_string(),
            name: u.name,
            is_admin: u.is_admin,
        }
    }
}

/// `POST /auth/login`. The token stays inside the client (`EngineModel::token` reads it for the host's secret store).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineLogin {
    /// The account.
    pub user: EngineUser,
    /// Server id (32 hex).
    pub server_id: String,
}

/// `GET /me`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineMe {
    /// The account.
    pub user: EngineUser,
    /// This device's id.
    pub device_id: String,
    /// This device's name in the Engine's list.
    pub device_name: String,
    /// Highest official rating the account may see.
    pub parental_rating: Option<String>,
}

impl From<v1::Me> for EngineMe {
    fn from(m: v1::Me) -> Self {
        Self {
            user: m.user.into(),
            device_id: m.device_id,
            device_name: m.device_name,
            parental_rating: m.parental_rating,
        }
    }
}

/// What a library holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineLibraryKind {
    /// Movies.
    Movies,
    /// Series.
    Shows,
    /// Music.
    Music,
    /// Other videos.
    Videos,
    /// Mixed.
    Mixed,
    /// A value this client does not know.
    Unknown,
}

impl From<v1::LibraryKind> for EngineLibraryKind {
    fn from(k: v1::LibraryKind) -> Self {
        match k {
            v1::LibraryKind::Movies => Self::Movies,
            v1::LibraryKind::Shows => Self::Shows,
            v1::LibraryKind::Music => Self::Music,
            v1::LibraryKind::Videos => Self::Videos,
            v1::LibraryKind::Mixed => Self::Mixed,
            v1::LibraryKind::Unknown => Self::Unknown,
        }
    }
}

/// One library.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineLibrary {
    /// Id (32 hex).
    pub id: String,
    /// Name.
    pub name: String,
    /// Kind.
    pub kind: EngineLibraryKind,
    /// `idle`, `scanning`, `done`, `failed` or `offline`.
    pub scan_state: String,
    /// Revision.
    pub rev: u64,
}

impl From<v1::Library> for EngineLibrary {
    fn from(l: v1::Library) -> Self {
        Self {
            id: l.id.to_string(),
            name: l.name,
            kind: l.kind.into(),
            scan_state: l.scan_state,
            rev: l.rev,
        }
    }
}

/// Item kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineItemKind {
    /// A movie.
    Movie,
    /// A video.
    Video,
    /// A series.
    Series,
    /// A season.
    Season,
    /// An episode.
    Episode,
    /// A collection.
    Collection,
    /// An artist.
    Artist,
    /// An album.
    Album,
    /// A track.
    Track,
    /// A value this client does not know.
    Unknown,
}

impl From<v1::ItemKind> for EngineItemKind {
    fn from(k: v1::ItemKind) -> Self {
        match k {
            v1::ItemKind::Movie => Self::Movie,
            v1::ItemKind::Video => Self::Video,
            v1::ItemKind::Series => Self::Series,
            v1::ItemKind::Season => Self::Season,
            v1::ItemKind::Episode => Self::Episode,
            v1::ItemKind::Collection => Self::Collection,
            v1::ItemKind::Artist => Self::Artist,
            v1::ItemKind::Album => Self::Album,
            v1::ItemKind::Track => Self::Track,
            v1::ItemKind::Unknown => Self::Unknown,
        }
    }
}

/// Play state of one item for the signed-in account.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineUserData {
    /// Watched.
    pub played: bool,
    /// How often.
    pub play_count: u32,
    /// Resume position in milliseconds.
    pub position_ms: i64,
    /// Favourite.
    pub is_favorite: bool,
    /// Unix milliseconds of the last play.
    pub last_played_at: Option<i64>,
    /// Containers only: children not played yet.
    pub unplayed_count: Option<u32>,
}

impl From<v1::UserData> for EngineUserData {
    fn from(u: v1::UserData) -> Self {
        Self {
            played: u.played,
            play_count: u.play_count,
            position_ms: u.position_ms,
            is_favorite: u.is_favorite,
            last_played_at: u.last_played_at,
            unplayed_count: u.unplayed_count,
        }
    }
}

/// `PATCH /user-data/{id}`: only the set fields change. `played` on a series or season marks every episode.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct EngineUserDataPatch {
    /// Watched.
    #[uniffi(default = None)]
    pub played: Option<bool>,
    /// Favourite.
    #[uniffi(default = None)]
    pub is_favorite: Option<bool>,
    /// Resume position in milliseconds.
    #[uniffi(default = None)]
    pub position_ms: Option<i64>,
}

/// One picture of an item; the tag changes whenever the picture does.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineImage {
    /// Cache tag.
    pub tag: String,
    /// Blurhash.
    pub blurhash: Option<String>,
    /// Dominant colour `#rrggbb`.
    pub color: Option<String>,
    /// Width in pixels.
    pub width: Option<u32>,
    /// Height in pixels.
    pub height: Option<u32>,
}

impl From<v1::ImageRef> for EngineImage {
    fn from(i: v1::ImageRef) -> Self {
        Self {
            tag: i.tag,
            blurhash: i.blurhash,
            color: i.color,
            width: i.width,
            height: i.height,
        }
    }
}

/// One media file of an item.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineMediaFile {
    /// Id (32 hex).
    pub id: String,
    /// File name.
    pub name: String,
    /// Bytes.
    pub size: u64,
    /// Container.
    pub container: Option<String>,
    /// Duration in milliseconds.
    pub duration_ms: Option<i64>,
}

impl From<v1::MediaFile> for EngineMediaFile {
    fn from(f: v1::MediaFile) -> Self {
        Self {
            id: f.id.to_string(),
            name: f.name,
            size: f.size,
            container: f.container,
            duration_ms: f.duration_ms,
        }
    }
}

/// One title.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineItem {
    /// Id (32 hex).
    pub id: String,
    /// Library id.
    pub library_id: String,
    /// Kind.
    pub kind: EngineItemKind,
    /// Parent id.
    pub parent_id: Option<String>,
    /// Title.
    pub title: String,
    /// Sort title.
    pub sort_title: String,
    /// Original title.
    pub original_title: Option<String>,
    /// Year.
    pub year: Option<i32>,
    /// Overview.
    pub overview: Option<String>,
    /// Runtime in milliseconds.
    pub runtime_ms: Option<i64>,
    /// Official rating.
    pub official_rating: Option<String>,
    /// Community rating.
    pub community_rating: Option<f64>,
    /// Season number.
    pub season_number: Option<u32>,
    /// Episode number.
    pub episode_number: Option<u32>,
    /// Unix milliseconds the item was added.
    pub added_at: i64,
    /// Unix milliseconds the item changed.
    pub modified_at: i64,
    /// Revision.
    pub rev: u64,
    /// Files.
    pub files: Vec<EngineMediaFile>,
    /// Play state.
    pub user_data: Option<EngineUserData>,
    /// Primary picture.
    pub image: Option<EngineImage>,
    /// Every own picture by kind (`primary`, `backdrop`, `logo`, `thumb`, `banner`, `art`, `disc`).
    pub images: HashMap<String, EngineImage>,
}

impl From<v1::Item> for EngineItem {
    fn from(i: v1::Item) -> Self {
        Self {
            id: i.id.to_string(),
            library_id: i.library_id.to_string(),
            kind: i.kind.into(),
            parent_id: i.parent_id.map(|p| p.to_string()),
            title: i.title,
            sort_title: i.sort_title,
            original_title: i.original_title,
            year: i.year,
            overview: i.overview,
            runtime_ms: i.runtime_ms,
            official_rating: i.official_rating,
            community_rating: i.community_rating,
            season_number: i.season_number,
            episode_number: i.episode_number,
            added_at: i.added_at,
            modified_at: i.modified_at,
            rev: i.rev,
            files: i.files.into_iter().map(Into::into).collect(),
            user_data: i.user_data.map(Into::into),
            image: i.image.map(Into::into),
            images: i.images.into_iter().map(|(k, v)| (k, v.into())).collect(),
        }
    }
}

/// New items of one library.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineLatestRow {
    /// Library id.
    pub library_id: String,
    /// Library name.
    pub name: String,
    /// Items.
    pub items: Vec<EngineItem>,
}

/// `GET /home`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineHome {
    /// Continue watching.
    pub continue_watching: Vec<EngineItem>,
    /// Next up.
    pub next_up: Vec<EngineItem>,
    /// Latest per library.
    pub latest: Vec<EngineLatestRow>,
}

impl From<v1::Home> for EngineHome {
    fn from(h: v1::Home) -> Self {
        Self {
            continue_watching: h.continue_watching.into_iter().map(Into::into).collect(),
            next_up: h.next_up.into_iter().map(Into::into).collect(),
            latest: h
                .latest
                .into_iter()
                .map(|r| EngineLatestRow {
                    library_id: r.library_id.to_string(),
                    name: r.name,
                    items: r.items.into_iter().map(Into::into).collect(),
                })
                .collect(),
        }
    }
}

/// Filters of `GET /items`; every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct EngineItemsQuery {
    /// Only this library (32 hex).
    #[uniffi(default = None)]
    pub library_id: Option<String>,
    /// Only children of this item (32 hex).
    #[uniffi(default = None)]
    pub parent_id: Option<String>,
    /// Item kind, snake_case (`"movie"`).
    #[uniffi(default = None)]
    pub kind: Option<String>,
    /// Free text.
    #[uniffi(default = None)]
    pub search: Option<String>,
    /// Include descendants.
    #[uniffi(default = None)]
    pub recursive: Option<bool>,
    /// Only favourites.
    #[uniffi(default = None)]
    pub favorite: Option<bool>,
    /// Opaque cursor of the last page.
    #[uniffi(default = None)]
    pub cursor: Option<String>,
    /// Page size.
    #[uniffi(default = None)]
    pub limit: Option<u32>,
}

/// One page of `GET /items`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineItemPage {
    /// Items.
    pub items: Vec<EngineItem>,
    /// Cursor of the next page; `None` on the last.
    pub next_cursor: Option<String>,
    /// Total count.
    pub total: u64,
}

/// How a file is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EnginePlayMethod {
    /// The file as it is.
    DirectPlay,
    /// Container changed.
    DirectStream,
    /// Audio changed.
    RemuxAudio,
    /// Transcoded.
    Transcode,
    /// The player has to handle it itself.
    NeedsPlayer,
    /// A value this client does not know.
    Unknown,
}

impl From<play::PlayMethod> for EnginePlayMethod {
    fn from(m: play::PlayMethod) -> Self {
        match m {
            play::PlayMethod::DirectPlay => Self::DirectPlay,
            play::PlayMethod::DirectStream => Self::DirectStream,
            play::PlayMethod::RemuxAudio => Self::RemuxAudio,
            play::PlayMethod::Transcode => Self::Transcode,
            play::PlayMethod::NeedsPlayer => Self::NeedsPlayer,
            play::PlayMethod::Unknown => Self::Unknown,
        }
    }
}

/// What a player can do (`POST /playback/plan`).
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct EngineCapabilities {
    /// Containers.
    #[uniffi(default = [])]
    pub containers: Vec<String>,
    /// Video codecs.
    #[uniffi(default = [])]
    pub video_codecs: Vec<String>,
    /// Audio codecs.
    #[uniffi(default = [])]
    pub audio_codecs: Vec<String>,
    /// Subtitle formats.
    #[uniffi(default = [])]
    pub subtitles: Vec<String>,
    /// Tallest picture.
    #[uniffi(default = None)]
    pub max_height: Option<u32>,
    /// Highest bitrate in bits per second.
    #[uniffi(default = None)]
    pub max_bitrate: Option<u64>,
    /// HDR.
    #[uniffi(default = false)]
    pub hdr: bool,
    /// Dolby Vision.
    #[uniffi(default = false)]
    pub dv: bool,
    /// Media Source Extensions (web players).
    #[uniffi(default = false)]
    pub mse: bool,
    /// Software video decoding.
    #[uniffi(default = false)]
    pub sw_video: bool,
    /// Audio decoding in WebAssembly.
    #[uniffi(default = false)]
    pub wasm_audio: bool,
    /// Tallest picture decoded in software.
    #[uniffi(default = None)]
    pub max_sw_height: Option<u32>,
}

impl From<EngineCapabilities> for play::Capabilities {
    fn from(c: EngineCapabilities) -> Self {
        Self {
            containers: c.containers,
            video_codecs: c.video_codecs,
            audio_codecs: c.audio_codecs,
            subtitles: c.subtitles,
            max_height: c.max_height,
            max_bitrate: c.max_bitrate,
            hdr: c.hdr,
            dv: c.dv,
            mse: c.mse,
            sw_video: c.sw_video,
            wasm_audio: c.wasm_audio,
            max_sw_height: c.max_sw_height,
        }
    }
}

/// `POST /playback/plan` request.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct EnginePlanRequest {
    /// The title (32 hex).
    pub item_id: String,
    /// A specific file (32 hex).
    #[uniffi(default = None)]
    pub file_id: Option<String>,
    /// Session of an earlier plan, kept for a re-plan.
    #[uniffi(default = None)]
    pub play_session_id: Option<String>,
    /// Id of capabilities the Engine already knows.
    #[uniffi(default = None)]
    pub capabilities_id: Option<String>,
    /// The capabilities, sent the first time (or after `capabilities_unknown`).
    #[uniffi(default = None)]
    pub capabilities: Option<EngineCapabilities>,
    /// Start position in milliseconds.
    #[uniffi(default = None)]
    pub start_ms: Option<i64>,
    /// Chosen audio stream index.
    #[uniffi(default = None)]
    pub audio_index: Option<u32>,
    /// Chosen subtitle stream index.
    #[uniffi(default = None)]
    pub subtitle_index: Option<u32>,
    /// Bitrate cap in kbit/s.
    #[uniffi(default = None)]
    pub max_bitrate_kbps: Option<u32>,
}

/// One stream of the planned file.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePlanStream {
    /// Index.
    pub index: u32,
    /// `video`, `audio` or `subtitle`.
    pub kind: String,
    /// Codec.
    pub codec: Option<String>,
    /// Language.
    pub language: Option<String>,
    /// Title.
    pub title: Option<String>,
    /// Default stream.
    pub is_default: bool,
}

/// What a skippable segment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineSegmentKind {
    /// Intro.
    Intro,
    /// Recap.
    Recap,
    /// Outro.
    Outro,
    /// Preview.
    Preview,
    /// Commercial.
    Commercial,
    /// A value this client does not know.
    Unknown,
}

impl From<play::SegmentKind> for EngineSegmentKind {
    fn from(k: play::SegmentKind) -> Self {
        match k {
            play::SegmentKind::Intro => Self::Intro,
            play::SegmentKind::Recap => Self::Recap,
            play::SegmentKind::Outro => Self::Outro,
            play::SegmentKind::Preview => Self::Preview,
            play::SegmentKind::Commercial => Self::Commercial,
            play::SegmentKind::Unknown => Self::Unknown,
        }
    }
}

/// A skippable segment.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePlanSegment {
    /// Kind.
    pub kind: EngineSegmentKind,
    /// Start in milliseconds.
    pub start_ms: i64,
    /// End in milliseconds.
    pub end_ms: i64,
}

/// A chapter.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePlanChapter {
    /// Start in milliseconds.
    pub start_ms: i64,
    /// Name.
    pub name: Option<String>,
}

/// Trickplay thumbnails.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePlanTrickplay {
    /// Thumbnail width.
    pub width: u32,
    /// Thumbnail height.
    pub height: u32,
    /// Thumbnails per tile, horizontally.
    pub tile_width: u32,
    /// Thumbnails per tile, vertically.
    pub tile_height: u32,
    /// Number of thumbnails.
    pub thumbnail_count: u32,
    /// Milliseconds between thumbnails.
    pub interval_ms: u32,
    /// Address template of a tile.
    pub url_template: String,
}

/// An optimised or alternative version.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePlanVersion {
    /// Id.
    pub id: String,
    /// Kind.
    pub kind: String,
    /// Height.
    pub height: Option<u32>,
    /// Bitrate in kbit/s.
    pub bitrate_kbps: Option<u32>,
}

/// `POST /playback/plan` answer: how to play a file, with segments, trickplay and chapters.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EnginePlan {
    /// Play session id.
    pub play_session_id: String,
    /// Capabilities id, to send next time instead of the capabilities.
    pub capabilities_id: String,
    /// How it is played.
    pub method: EnginePlayMethod,
    /// Where to play from (relative to the Engine address or absolute).
    pub url: String,
    /// Unix milliseconds the address expires.
    pub expires_at: i64,
    /// Reasons for the method, as snake_case words.
    pub reasons: Vec<String>,
    /// Chosen audio index.
    pub audio_index: Option<u32>,
    /// File id (32 hex).
    pub file_id: String,
    /// Container.
    pub container: String,
    /// Duration in milliseconds.
    pub duration_ms: Option<i64>,
    /// Start in milliseconds.
    pub start_ms: i64,
    /// Streams.
    pub streams: Vec<EnginePlanStream>,
    /// A line for the user, if the Engine has one.
    pub message: Option<String>,
    /// An optimised version is used.
    pub optimized: bool,
    /// Versions.
    pub versions: Vec<EnginePlanVersion>,
    /// Quality ladder address.
    pub ladder_url: Option<String>,
    /// Skippable segments.
    pub segments: Vec<EnginePlanSegment>,
    /// Trickplay.
    pub trickplay: Option<EnginePlanTrickplay>,
    /// Chapters.
    pub chapters: Vec<EnginePlanChapter>,
}

impl From<play::PlanResponse> for EnginePlan {
    fn from(p: play::PlanResponse) -> Self {
        Self {
            play_session_id: p.play_session_id,
            capabilities_id: p.capabilities_id,
            method: p.method.into(),
            url: p.url,
            expires_at: p.expires_at,
            reasons: p
                .reasons
                .into_iter()
                .map(|r| {
                    serde_json::to_value(r)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_else(|| "unknown".to_owned())
                })
                .collect(),
            audio_index: p.audio_index,
            file_id: p.file_id.to_string(),
            container: p.container,
            duration_ms: p.duration_ms,
            start_ms: p.start_ms,
            streams: p
                .streams
                .into_iter()
                .map(|s| EnginePlanStream {
                    index: s.index,
                    kind: s.kind,
                    codec: s.codec,
                    language: s.language,
                    title: s.title,
                    is_default: s.is_default,
                })
                .collect(),
            message: p.message,
            optimized: p.optimized,
            versions: p
                .versions
                .into_iter()
                .map(|v| EnginePlanVersion {
                    id: v.id,
                    kind: v.kind,
                    height: v.height,
                    bitrate_kbps: v.bitrate_kbps,
                })
                .collect(),
            ladder_url: p.ladder_url,
            segments: p
                .segments
                .into_iter()
                .map(|s| EnginePlanSegment {
                    kind: s.kind.into(),
                    start_ms: s.start_ms,
                    end_ms: s.end_ms,
                })
                .collect(),
            trickplay: p.trickplay.map(|t| EnginePlanTrickplay {
                width: t.width,
                height: t.height,
                tile_width: t.tile_width,
                tile_height: t.tile_height,
                thumbnail_count: t.thumbnail_count,
                interval_ms: t.interval_ms,
                url_template: t.url_template,
            }),
            chapters: p
                .chapters
                .into_iter()
                .map(|c| EnginePlanChapter {
                    start_ms: c.start_ms,
                    name: c.name,
                })
                .collect(),
        }
    }
}

/// One change of `GET /sync`.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
#[allow(clippy::large_enum_variant)] // a uniffi enum: its shape is the foreign API, short-lived values
pub enum EngineChange {
    /// An item was added or changed.
    Item {
        /// The item.
        item: EngineItem,
    },
    /// An item is gone.
    ItemRemoved {
        /// Item id.
        id: String,
        /// Library id.
        library_id: String,
    },
    /// Play state changed.
    UserData {
        /// Item id.
        item_id: String,
        /// New state.
        data: EngineUserData,
    },
    /// A library was added or changed.
    Library {
        /// The library.
        library: EngineLibrary,
    },
    /// A library is gone.
    LibraryRemoved {
        /// Library id.
        id: String,
    },
    /// A change kind this client does not know: skip it.
    Unknown,
}

impl From<v1::Change> for EngineChange {
    fn from(c: v1::Change) -> Self {
        match c {
            v1::Change::Item { item } => Self::Item { item: item.into() },
            v1::Change::ItemRemoved { id, library_id } => Self::ItemRemoved {
                id: id.to_string(),
                library_id: library_id.to_string(),
            },
            v1::Change::UserData { item_id, data } => Self::UserData {
                item_id: item_id.to_string(),
                data: data.into(),
            },
            v1::Change::Library { library } => Self::Library {
                library: library.into(),
            },
            v1::Change::LibraryRemoved { id } => Self::LibraryRemoved { id: id.to_string() },
            v1::Change::Unknown => Self::Unknown,
        }
    }
}

/// `GET /sync`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineSyncPage {
    /// Changes since the cursor.
    pub changes: Vec<EngineChange>,
    /// The cursor to store (opaque).
    pub cursor: String,
    /// Ask again right away.
    pub has_more: bool,
}

/// A cast or crew entry of a title.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePerson {
    /// Person id (32 hex).
    pub id: String,
    /// Name.
    pub name: String,
    /// `actor`, `director`, `writer`, `producer`, `artist`.
    pub kind: String,
    /// The role played.
    pub role: Option<String>,
    /// Set when a portrait exists (its cache tag).
    pub image_tag: Option<String>,
}

impl From<v1::Person> for EnginePerson {
    fn from(p: v1::Person) -> Self {
        Self {
            id: p.id.to_string(),
            name: p.name,
            kind: p.kind,
            role: p.role,
            image_tag: p.image_tag,
        }
    }
}

/// `GET /persons/{id}`: a person and the visible titles they are credited on.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EnginePersonDetail {
    /// Person id (32 hex).
    pub id: String,
    /// Name.
    pub name: String,
    /// Biography.
    pub overview: Option<String>,
    /// Birth date, Unix milliseconds.
    pub birth_date: Option<i64>,
    /// Portrait cache tag.
    pub image_tag: Option<String>,
    /// The titles.
    pub credits: Vec<EngineItem>,
}

impl From<v1::PersonDetail> for EnginePersonDetail {
    fn from(p: v1::PersonDetail) -> Self {
        Self {
            id: p.id.to_string(),
            name: p.name,
            overview: p.overview,
            birth_date: p.birth_date,
            image_tag: p.image_tag,
            credits: p.credits.into_iter().map(Into::into).collect(),
        }
    }
}

/// What an extra is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineExtraKind {
    /// Trailer.
    Trailer,
    /// Behind the scenes.
    BehindTheScenes,
    /// Deleted scene.
    DeletedScene,
    /// Featurette.
    Featurette,
    /// Interview.
    Interview,
    /// Scene.
    Scene,
    /// Short.
    Short,
    /// Clip.
    Clip,
    /// Other.
    Other,
    /// A value this client does not know.
    Unknown,
}

impl From<v1::ExtraKind> for EngineExtraKind {
    fn from(k: v1::ExtraKind) -> Self {
        match k {
            v1::ExtraKind::Trailer => Self::Trailer,
            v1::ExtraKind::BehindTheScenes => Self::BehindTheScenes,
            v1::ExtraKind::DeletedScene => Self::DeletedScene,
            v1::ExtraKind::Featurette => Self::Featurette,
            v1::ExtraKind::Interview => Self::Interview,
            v1::ExtraKind::Scene => Self::Scene,
            v1::ExtraKind::Short => Self::Short,
            v1::ExtraKind::Clip => Self::Clip,
            v1::ExtraKind::Other => Self::Other,
            v1::ExtraKind::Unknown => Self::Unknown,
        }
    }
}

/// A trailer, featurette or other extra; its id plays through the normal playback calls.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineExtra {
    /// Id (32 hex).
    pub id: String,
    /// What it is.
    pub kind: EngineExtraKind,
    /// Title.
    pub title: String,
    /// Length in milliseconds.
    pub runtime_ms: Option<i64>,
    /// Picture.
    pub image: Option<EngineImage>,
}

impl From<v1::Extra> for EngineExtra {
    fn from(e: v1::Extra) -> Self {
        Self {
            id: e.id.to_string(),
            kind: e.kind.into(),
            title: e.title,
            runtime_ms: e.runtime_ms,
            image: e.image.map(Into::into),
        }
    }
}

/// A person found by `GET /search`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePersonHit {
    /// Person id (32 hex).
    pub id: String,
    /// Name.
    pub name: String,
}

/// `GET /search`: hits grouped by kind, best first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineSearchResults {
    /// Movies.
    pub movies: Vec<EngineItem>,
    /// Series.
    pub series: Vec<EngineItem>,
    /// Episodes.
    pub episodes: Vec<EngineItem>,
    /// Music.
    pub music: Vec<EngineItem>,
    /// People.
    pub people: Vec<EnginePersonHit>,
}

impl From<play::SearchResults> for EngineSearchResults {
    fn from(r: play::SearchResults) -> Self {
        let items = |v: Vec<v1::Item>| v.into_iter().map(EngineItem::from).collect();
        Self {
            movies: items(r.movies),
            series: items(r.series),
            episodes: items(r.episodes),
            music: items(r.music),
            people: r
                .people
                .into_iter()
                .map(|p| EnginePersonHit {
                    id: p.id.to_string(),
                    name: p.name,
                })
                .collect(),
        }
    }
}

/// `POST /playback/prepare`: the warmed-up session the plan can reuse.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EnginePrepared {
    /// Play session id.
    pub play_session_id: String,
    /// The file chosen (32 hex).
    pub file_id: String,
}

/// `POST /playback/{id}/progress`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineProgress {
    /// Position in milliseconds.
    pub position_ms: i64,
    /// Paused right now.
    #[uniffi(default = false)]
    pub paused: bool,
    /// Chosen audio stream index.
    #[uniffi(default = None)]
    pub audio_index: Option<i32>,
    /// Chosen subtitle stream index.
    #[uniffi(default = None)]
    pub subtitle_index: Option<i32>,
}

/// The result of a bandwidth test: the host reads `kbps`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineBandwidthTest {
    /// Bytes received.
    pub bytes: u64,
    /// Time the download took, in milliseconds.
    pub elapsed_ms: u64,
    /// Speed in kbit/s (0 when nothing arrived).
    pub kbps: u32,
}

/// `POST /auth/quick-connect`: `code` and `qr` go on screen; `secret` stays on this device for the poll.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineQuickConnectStart {
    /// The code to show.
    pub code: String,
    /// The secret of this request (never shown, never sent anywhere but the poll).
    pub secret: String,
    /// When the code dies, Unix milliseconds.
    pub expires_at: i64,
    /// `swiftly://quickconnect?...` for a scanner.
    pub qr: String,
}

/// `GET /auth/quick-connect/{code}`: what the approving device shows before it decides.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineQuickConnectInfo {
    /// The code.
    pub code: String,
    /// Client name of the asking device.
    pub client: String,
    /// Device name of the asking device.
    pub device_name: String,
    /// Client version of the asking device.
    pub client_version: String,
    /// Already approved.
    pub approved: bool,
    /// When the code dies, Unix milliseconds.
    pub expires_at: i64,
}

// ---------------------------------------------------------------- object

fn parse_id(text: &str, what: &str) -> Result<v1::Id, CoreError> {
    text.parse().map_err(|_| invalid(what))
}

fn parse_opt_id(text: Option<&str>, what: &str) -> Result<Option<v1::Id>, CoreError> {
    text.map(|t| parse_id(t, what)).transpose()
}

/// The client of one Swiftly Engine: one async method per v1 call. A failed call throws `CoreError.Failed` whose
/// message [`engine_failure_info`] turns into an [`EngineFailureInfo`] (status, v1 `code`).
#[derive(uniffi::Object)]
pub struct EngineModel {
    client: EngineClient<CoreTransport>,
}

impl EngineModel {
    pub(crate) fn build(
        transport: CoreTransport,
        base_url: &str,
        config: EngineConfig,
    ) -> Result<Arc<Self>, CoreError> {
        let client = EngineClient::new(transport, base_url, config).map_err(|e| fail(&e))?;
        Ok(Arc::new(Self { client }))
    }
}

#[uniffi::export]
impl EngineModel {
    /// The bearer token of the sign-in (for the host's secret store).
    pub fn token(&self) -> Option<String> {
        self.client.token()
    }

    /// Sets or clears the bearer token (a stored sign-in).
    pub fn set_token(&self, token: Option<String>) {
        self.client.set_token(token);
    }

    /// `GET /system`: needs no sign-in.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn system(&self) -> Result<EngineSystemInfo, CoreError> {
        self.client
            .system()
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `POST /auth/login`: keeps the token for the calls that follow.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn login(
        &self,
        username: String,
        password: Option<String>,
    ) -> Result<EngineLogin, CoreError> {
        let out = self
            .client
            .login(&username, password.as_deref())
            .await
            .map_err(|e| fail(&e))?;
        Ok(EngineLogin {
            user: out.user.into(),
            server_id: out.server_id.to_string(),
        })
    }

    /// `GET /me`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn me(&self) -> Result<EngineMe, CoreError> {
        self.client.me().await.map(Into::into).map_err(|e| fail(&e))
    }

    /// `GET /libraries`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn libraries(&self) -> Result<Vec<EngineLibrary>, CoreError> {
        let list = self.client.libraries().await.map_err(|e| fail(&e))?;
        Ok(list.libraries.into_iter().map(Into::into).collect())
    }

    /// `GET /home`: continue watching, next up and the latest rows.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn home(&self, limit: Option<u32>) -> Result<EngineHome, CoreError> {
        self.client
            .home(limit)
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `GET /items`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn items(&self, query: EngineItemsQuery) -> Result<EngineItemPage, CoreError> {
        let q = ItemsQuery {
            library_id: parse_opt_id(query.library_id.as_deref(), "library id")?,
            parent_id: parse_opt_id(query.parent_id.as_deref(), "parent id")?,
            kind: query.kind,
            search: query.search,
            recursive: query.recursive,
            favorite: query.favorite,
            cursor: query.cursor,
            limit: query.limit,
        };
        let page = self.client.items(&q).await.map_err(|e| fail(&e))?;
        Ok(EngineItemPage {
            items: page.items.into_iter().map(Into::into).collect(),
            next_cursor: page.next_cursor,
            total: page.total,
        })
    }

    /// `GET /items/{id}`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn item(&self, id: String) -> Result<EngineItem, CoreError> {
        let id = parse_id(&id, "item id")?;
        self.client
            .item(&id)
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `GET /user-data/{id}`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn user_data(&self, id: String) -> Result<EngineUserData, CoreError> {
        let id = parse_id(&id, "item id")?;
        self.client
            .user_data(&id)
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `PATCH /user-data/{id}`: only the set fields change; answers the new state.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn patch_user_data(
        &self,
        id: String,
        patch: EngineUserDataPatch,
    ) -> Result<EngineUserData, CoreError> {
        let id = parse_id(&id, "item id")?;
        let patch = v1::UserDataPatch {
            played: patch.played,
            is_favorite: patch.is_favorite,
            position_ms: patch.position_ms,
        };
        self.client
            .patch_user_data(&id, &patch)
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `POST /playback/plan`: how to play a file, with segments, trickplay and chapters.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playback_plan(&self, request: EnginePlanRequest) -> Result<EnginePlan, CoreError> {
        let req = play::PlanRequest {
            item_id: parse_id(&request.item_id, "item id")?,
            file_id: parse_opt_id(request.file_id.as_deref(), "file id")?,
            play_session_id: request.play_session_id,
            capabilities_id: request.capabilities_id,
            capabilities: request.capabilities.map(Into::into),
            start_ms: request.start_ms,
            audio_index: request.audio_index,
            subtitle_index: request.subtitle_index,
            max_bitrate_kbps: request.max_bitrate_kbps,
        };
        self.client
            .playback_plan(&req)
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `GET /sync`: changes since `since` (opaque; `None` = full sync). The failure code `cursor_expired` means
    /// start a full sync.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn sync(
        &self,
        since: Option<String>,
        limit: Option<u32>,
    ) -> Result<EngineSyncPage, CoreError> {
        let page = self
            .client
            .sync(since.as_deref(), limit)
            .await
            .map_err(|e| fail(&e))?;
        Ok(EngineSyncPage {
            changes: page.changes.into_iter().map(Into::into).collect(),
            cursor: page.cursor,
            has_more: page.has_more,
        })
    }
    /// `GET /items/{id}/people`: cast and crew.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn people(&self, id: String) -> Result<Vec<EnginePerson>, CoreError> {
        let id = parse_id(&id, "item id")?;
        let page = self.client.people(&id).await.map_err(|e| fail(&e))?;
        Ok(page.people.into_iter().map(Into::into).collect())
    }

    /// `GET /persons/{id}`: one person with their credits.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn person(&self, id: String) -> Result<EnginePersonDetail, CoreError> {
        let id = parse_id(&id, "person id")?;
        self.client
            .person(&id)
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `GET /items/{id}/extras`: trailers first.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn extras(&self, id: String) -> Result<Vec<EngineExtra>, CoreError> {
        let id = parse_id(&id, "item id")?;
        let list = self.client.extras(&id).await.map_err(|e| fail(&e))?;
        Ok(list.items.into_iter().map(Into::into).collect())
    }

    /// `GET /search`: hits grouped by kind. `kinds` narrows the groups (snake_case words); empty = all.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn search(
        &self,
        query: String,
        kinds: Vec<String>,
        limit: Option<u32>,
    ) -> Result<EngineSearchResults, CoreError> {
        self.client
            .search(&query, &kinds, limit)
            .await
            .map(Into::into)
            .map_err(|e| fail(&e))
    }

    /// `POST /playback/capabilities`: sends the profile once; answers the id later plans carry.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playback_capabilities(
        &self,
        capabilities: EngineCapabilities,
    ) -> Result<String, CoreError> {
        self.client
            .playback_capabilities(&capabilities.into())
            .await
            .map(|c| c.capabilities_id)
            .map_err(|e| fail(&e))
    }

    /// `POST /playback/prepare`: warms a file up while the detail page is open.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playback_prepare(
        &self,
        item_id: String,
        file_id: Option<String>,
    ) -> Result<EnginePrepared, CoreError> {
        let req = play::PrepareRequest {
            item_id: parse_id(&item_id, "item id")?,
            file_id: parse_opt_id(file_id.as_deref(), "file id")?,
        };
        let out = self
            .client
            .playback_prepare(&req)
            .await
            .map_err(|e| fail(&e))?;
        Ok(EnginePrepared {
            play_session_id: out.play_session_id,
            file_id: out.file_id.to_string(),
        })
    }

    /// `POST /playback/{playSessionId}/progress`: position report, about every 10 seconds.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playback_progress(
        &self,
        play_session_id: String,
        progress: EngineProgress,
    ) -> Result<(), CoreError> {
        let req = play::ProgressRequest {
            position_ms: progress.position_ms,
            paused: progress.paused,
            audio_index: progress.audio_index,
            subtitle_index: progress.subtitle_index,
        };
        self.client
            .playback_progress(&play_session_id, &req)
            .await
            .map_err(|e| fail(&e))
    }

    /// `POST /playback/{playSessionId}/stop`: the final position.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playback_stop(
        &self,
        play_session_id: String,
        position_ms: i64,
    ) -> Result<(), CoreError> {
        self.client
            .playback_stop(&play_session_id, &play::StopRequest { position_ms })
            .await
            .map_err(|e| fail(&e))
    }

    /// `GET /playback/bandwidth`: downloads the test bytes and times them.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn bandwidth_test(&self) -> Result<EngineBandwidthTest, CoreError> {
        let start = std::time::Instant::now();
        let bytes = self
            .client
            .bandwidth_download()
            .await
            .map_err(|e| fail(&e))?;
        let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        let bits = u64::try_from(bytes).unwrap_or(u64::MAX).saturating_mul(8);
        // bits per millisecond = kbit/s.
        let kbps = u32::try_from(bits / elapsed_ms.max(1)).unwrap_or(u32::MAX);
        Ok(EngineBandwidthTest {
            bytes: u64::try_from(bytes).unwrap_or(u64::MAX),
            elapsed_ms,
            kbps,
        })
    }

    /// `GET /playback/bandwidth/last`: the speed of this account's last test in kbit/s, if a young one exists.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn bandwidth_last(&self) -> Result<Option<u32>, CoreError> {
        self.client
            .bandwidth_last()
            .await
            .map(|b| b.kbps)
            .map_err(|e| fail(&e))
    }

    /// `POST /auth/quick-connect`: this device asks for a code. Needs no sign-in.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_start(&self) -> Result<EngineQuickConnectStart, CoreError> {
        let out = self
            .client
            .quick_connect_start()
            .await
            .map_err(|e| fail(&e))?;
        Ok(EngineQuickConnectStart {
            code: out.code,
            secret: out.secret.expose().to_owned(),
            expires_at: out.expires_at,
            qr: out.qr,
        })
    }

    /// `POST /auth/quick-connect/poll`: the long poll. `Some` once approved (the token is kept, like `login`);
    /// `None` = the wait ended without an answer, ask again. An unknown or dead code fails with `not_found`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_poll(
        &self,
        secret: String,
    ) -> Result<Option<EngineLogin>, CoreError> {
        let out = self
            .client
            .quick_connect_poll(&secret)
            .await
            .map_err(|e| fail(&e))?;
        Ok(out.map(|o| EngineLogin {
            user: o.user.into(),
            server_id: o.server_id.to_string(),
        }))
    }

    /// `GET /auth/quick-connect/{code}`: what the approving device shows.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_info(
        &self,
        code: String,
    ) -> Result<EngineQuickConnectInfo, CoreError> {
        let i = self
            .client
            .quick_connect_info(&code)
            .await
            .map_err(|e| fail(&e))?;
        Ok(EngineQuickConnectInfo {
            code: i.code,
            client: i.client,
            device_name: i.device_name,
            client_version: i.client_version,
            approved: i.approved,
            expires_at: i.expires_at,
        })
    }

    /// `POST /auth/quick-connect/{code}/approve`: let the device behind `code` in. Needs sign-in. A dead,
    /// unknown, approved or malformed code fails with `not_found` (404); no sign-in fails with 401.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_approve(&self, code: String) -> Result<(), CoreError> {
        self.client
            .quick_connect_approve(&code)
            .await
            .map_err(|e| fail(&e))
    }

    /// `POST /auth/quick-connect/{code}/deny`: refuse the device behind `code`. Same answers as approve.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_deny(&self, code: String) -> Result<(), CoreError> {
        self.client
            .quick_connect_deny(&code)
            .await
            .map_err(|e| fail(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{HttpClient, HttpFailure, NetMethod, NetRequest, NetResponse};
    use std::sync::Mutex;

    /// A host that answers by path suffix and records what it was asked.
    struct Host {
        routes: Vec<(&'static str, u16, String)>,
        seen: Mutex<Vec<NetRequest>>,
        fail: Option<HttpFailure>,
    }

    impl Host {
        fn new(routes: Vec<(&'static str, u16, String)>) -> Arc<Self> {
            Arc::new(Self {
                routes,
                seen: Mutex::new(vec![]),
                fail: None,
            })
        }
    }

    #[async_trait::async_trait]
    impl HttpClient for Host {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            let url = request.url.clone();
            self.seen.lock().unwrap().push(request);
            if let Some(HttpFailure::Cancelled) = self.fail {
                return Err(HttpFailure::Cancelled);
            }
            let path = url.split('?').next().unwrap_or("").to_owned();
            let (_, status, body) = self
                .routes
                .iter()
                .find(|(suffix, ..)| path.ends_with(suffix))
                .cloned()
                .unwrap_or((
                    "",
                    404,
                    r#"{"code":"not_found","message":"no route","requestId":"r"}"#.to_owned(),
                ));
            Ok(NetResponse {
                status,
                headers: vec![],
                body: body.into_bytes(),
                url: None,
            })
        }
    }

    fn fixture(name: &str) -> String {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../swiftly-proto/tests/fixtures/v1")
            .join(format!("{name}.json"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    const MOVIE: &str = "00000000000000000000000000001007";

    fn model(host: &Arc<Host>) -> Arc<EngineModel> {
        let http: Arc<dyn HttpClient> = Arc::<Host>::clone(host);
        EngineModel::build(
            CoreTransport::new(http),
            "http://engine.test:18100",
            EngineConfig {
                device_id: "dev-1".into(),
                device_name: "Test Phone".into(),
                client: "Swiftly Player".into(),
                client_version: "1.1.2".into(),
            },
        )
        .unwrap()
    }

    fn run<T>(f: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    }

    #[test]
    fn the_decision_is_the_client_crates() {
        let features = vec!["play-plan".to_owned()];
        let engine = Some("swiftly-engine".to_owned());
        assert!(engine_uses_v1(
            engine.clone(),
            features.clone(),
            EngineCall::PlaybackPlan
        ));
        // Sync needs its feature word; the Engine here does not list it.
        assert!(!engine_uses_v1(
            engine.clone(),
            features.clone(),
            EngineCall::Sync
        ));
        assert!(engine_uses_v1(engine, vec![], EngineCall::Items));
        // No Engine: never v1, whatever the feature list says.
        assert!(!engine_uses_v1(
            Some("jellyfin".into()),
            features.clone(),
            EngineCall::Items
        ));
        assert!(!engine_uses_v1(None, features, EngineCall::PlaybackPlan));
    }

    #[test]
    fn every_call_maps_to_a_method_and_back_to_the_table() {
        let calls = engine_all_calls();
        assert_eq!(calls.len(), EngineMethod::ALL.len());
        for (call, method) in calls.into_iter().zip(EngineMethod::ALL) {
            assert_eq!(EngineMethod::from(call), method);
            assert_eq!(
                engine_required_feature(call).as_deref(),
                swiftly_engine_client::required_feature(method)
            );
        }
        assert_eq!(
            engine_required_feature(EngineCall::Sync).as_deref(),
            Some("sync")
        );
    }

    #[test]
    fn system_needs_no_token_and_maps_the_answer() {
        let host = Host::new(vec![("/system", 200, fixture("system"))]);
        let m = model(&host);
        let s = run(m.system()).unwrap();
        assert_eq!(s.product, "swiftly-engine");
        assert_eq!(s.status, EngineHealth::Ok);
        assert!(s.features.iter().any(|f| f == "play-plan"));
        let seen = host.seen.lock().unwrap();
        assert_eq!(seen[0].url, "http://engine.test:18100/swiftly/v1/system");
        assert!(
            seen[0]
                .headers
                .iter()
                .all(|h| !h.name.eq_ignore_ascii_case("authorization"))
        );
    }

    #[test]
    fn a_signed_in_call_without_a_token_fails_before_the_host_is_asked() {
        let host = Host::new(vec![]);
        let m = model(&host);
        let Err(CoreError::Failed { message }) = run(m.me()) else {
            panic!("expected a failure");
        };
        let info = engine_failure_info(message).unwrap();
        assert_eq!(info.kind, EngineFailureKind::NotSignedIn);
        assert!(host.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn login_keeps_the_token_and_the_next_call_sends_it() {
        let host = Host::new(vec![
            ("/auth/login", 200, fixture("auth-login")),
            ("/me", 200, fixture("me")),
        ]);
        let m = model(&host);
        let out = run(m.login("paul".into(), Some("secret".into()))).unwrap();
        assert_eq!(out.server_id.len(), 32);
        let token = m.token().expect("token kept");
        let me = run(m.me()).unwrap();
        assert!(!me.device_id.is_empty());
        let seen = host.seen.lock().unwrap();
        assert!(matches!(seen[0].method, NetMethod::Post));
        let auth = seen[1]
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("authorization"))
            .expect("bearer header");
        assert_eq!(auth.value, format!("Bearer {token}"));
    }

    #[test]
    fn patch_user_data_goes_out_as_a_patch_with_only_the_set_fields() {
        let host = Host::new(vec![(
            "/00000000000000000000000000001007",
            200,
            fixture("user-data-patched"),
        )]);
        let m = model(&host);
        m.set_token(Some("tok".into()));
        let out = run(m.patch_user_data(
            MOVIE.into(),
            EngineUserDataPatch {
                is_favorite: Some(true),
                ..EngineUserDataPatch::default()
            },
        ))
        .unwrap();
        let _ = out;
        let seen = host.seen.lock().unwrap();
        assert!(matches!(seen[0].method, NetMethod::Patch));
        assert!(
            seen[0]
                .url
                .ends_with(&format!("/swiftly/v1/user-data/{MOVIE}"))
        );
        let body: serde_json::Value =
            serde_json::from_slice(seen[0].body.as_ref().unwrap()).unwrap();
        // Unset fields go out as null, which the Engine reads as "not set".
        assert_eq!(body["isFavorite"], true);
        assert!(body["played"].is_null() && body["positionMs"].is_null());
    }

    #[test]
    fn an_api_error_keeps_status_and_code() {
        let host = Host::new(vec![(
            "/sync",
            410,
            r#"{"code":"cursor_expired","message":"too old","requestId":"r1"}"#.to_owned(),
        )]);
        let m = model(&host);
        m.set_token(Some("tok".into()));
        let Err(CoreError::Failed { message }) = run(m.sync(Some("old".into()), None)) else {
            panic!("expected a failure");
        };
        let info = engine_failure_info(message).unwrap();
        assert_eq!(info.kind, EngineFailureKind::Api);
        assert_eq!(info.status, 410);
        assert_eq!(info.code.as_deref(), Some("cursor_expired"));
        assert_eq!(info.text, "too old");
        let seen = host.seen.lock().unwrap();
        assert!(seen[0].url.contains("since=old"));
    }

    #[test]
    fn a_cancelled_host_call_is_a_cancelled_failure() {
        let host = Arc::new(Host {
            routes: vec![],
            seen: Mutex::new(vec![]),
            fail: Some(HttpFailure::Cancelled),
        });
        let m = model(&host);
        let Err(CoreError::Failed { message }) = run(m.system()) else {
            panic!("expected a failure");
        };
        assert_eq!(
            engine_failure_info(message).unwrap().kind,
            EngineFailureKind::Cancelled
        );
    }

    #[test]
    fn a_bad_id_is_refused_before_any_request() {
        let host = Host::new(vec![]);
        let m = model(&host);
        m.set_token(Some("tok".into()));
        let Err(CoreError::Failed { message }) = run(m.item("not-an-id".into())) else {
            panic!("expected a failure");
        };
        assert_eq!(
            engine_failure_info(message).unwrap().kind,
            EngineFailureKind::InvalidRequest
        );
        assert!(host.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn a_bad_server_address_is_refused() {
        let http: Arc<dyn HttpClient> = Host::new(vec![]);
        let err = EngineModel::build(
            CoreTransport::new(http),
            "ftp://x",
            EngineConfig {
                device_id: String::new(),
                device_name: String::new(),
                client: String::new(),
                client_version: String::new(),
            },
        );
        assert!(matches!(err, Err(CoreError::Failed { .. })));
    }

    #[test]
    fn failure_text_round_trips_even_with_a_separator_in_it() {
        let info = EngineFailureInfo {
            kind: EngineFailureKind::Api,
            status: 400,
            code: Some("invalid_request".into()),
            text: "a|b|c".into(),
        };
        assert_eq!(engine_failure_info(failure_message(&info)), Some(info));
        assert_eq!(engine_failure_info("something else".into()), None);
    }

    #[test]
    fn items_and_home_map_a_recorded_answer() {
        let host = Host::new(vec![
            ("/items", 200, fixture("items")),
            ("/home", 200, fixture("home")),
        ]);
        let m = model(&host);
        m.set_token(Some("tok".into()));
        let page = run(m.items(EngineItemsQuery {
            library_id: Some(MOVIE.into()),
            limit: Some(5),
            ..EngineItemsQuery::default()
        }))
        .unwrap();
        assert!(page.total as usize >= page.items.len());
        assert!(page.items.iter().all(|i| i.id.len() == 32));
        let home = run(m.home(Some(3))).unwrap();
        let _ = home;
        let seen = host.seen.lock().unwrap();
        assert!(seen[0].url.contains("libraryId=") && seen[0].url.contains("limit=5"));
        assert!(seen[1].url.contains("limit=3"));
    }

    #[test]
    fn playback_plan_sends_the_request_and_maps_the_plan() {
        let host = Host::new(vec![("/playback/plan", 200, fixture("playback-plan"))]);
        let m = model(&host);
        m.set_token(Some("tok".into()));
        let plan = run(m.playback_plan(EnginePlanRequest {
            item_id: MOVIE.into(),
            start_ms: Some(1500),
            capabilities: Some(EngineCapabilities {
                containers: vec!["mkv".into()],
                ..EngineCapabilities::default()
            }),
            ..EnginePlanRequest::default()
        }))
        .unwrap();
        assert_eq!(plan.file_id.len(), 32);
        assert!(!plan.play_session_id.is_empty());
        let seen = host.seen.lock().unwrap();
        assert!(matches!(seen[0].method, NetMethod::Post));
        let body: serde_json::Value =
            serde_json::from_slice(seen[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(body["itemId"], MOVIE);
        assert_eq!(body["startMs"], 1500);
        assert_eq!(body["capabilities"]["containers"][0], "mkv");
    }

    #[test]
    fn sync_maps_every_change_of_a_recorded_page() {
        let host = Host::new(vec![("/sync", 200, fixture("sync"))]);
        let m = model(&host);
        m.set_token(Some("tok".into()));
        let page = run(m.sync(None, Some(50))).unwrap();
        assert!(!page.cursor.is_empty());
        assert!(!page.changes.is_empty());
        assert!(
            page.changes
                .iter()
                .all(|c| !matches!(c, EngineChange::Unknown))
        );
        let seen = host.seen.lock().unwrap();
        assert!(seen[0].url.contains("limit=50") && !seen[0].url.contains("since="));
    }

    #[test]
    fn libraries_and_item_map_recorded_answers() {
        let host = Host::new(vec![
            ("/libraries", 200, fixture("libraries")),
            ("/00000000000000000000000000001007", 200, fixture("item")),
        ]);
        let m = model(&host);
        m.set_token(Some("tok".into()));
        let libs = run(m.libraries()).unwrap();
        assert!(!libs.is_empty());
        let item = run(m.item(MOVIE.into())).unwrap();
        assert_eq!(item.id.len(), 32);
        assert!(!item.title.is_empty());
    }

    // ---- the calls added for the Player

    const PERSON: &str = "00000000000000000000000000002001";

    fn item_json() -> serde_json::Value {
        serde_json::from_str(&fixture("item")).unwrap()
    }

    fn signed_in(host: &Arc<Host>) -> Arc<EngineModel> {
        let m = model(host);
        m.set_token(Some("tok".into()));
        m
    }

    fn body_of(host: &Arc<Host>, n: usize) -> serde_json::Value {
        serde_json::from_slice(host.seen.lock().unwrap()[n].body.as_ref().unwrap()).unwrap()
    }

    #[test]
    fn the_new_calls_follow_the_decision_table() {
        let engine = Some("swiftly-engine".to_owned());
        assert!(engine_uses_v1(engine.clone(), vec![], EngineCall::Search));
        assert!(engine_uses_v1(engine.clone(), vec![], EngineCall::Person));
        assert!(!engine_uses_v1(
            engine.clone(),
            vec![],
            EngineCall::PlaybackProgress
        ));
        assert!(engine_uses_v1(
            engine.clone(),
            vec!["play-plan".into()],
            EngineCall::PlaybackProgress
        ));
        assert!(engine_uses_v1(
            engine.clone(),
            vec!["quick-connect".into()],
            EngineCall::QuickConnect
        ));
        assert!(!engine_uses_v1(
            engine,
            vec!["quick-connect".into()],
            EngineCall::Bandwidth
        ));
        assert_eq!(
            engine_required_feature(EngineCall::Bandwidth).as_deref(),
            Some("bandwidth-test")
        );
        assert_eq!(engine_required_feature(EngineCall::People), None);
    }

    #[test]
    fn quick_connect_start_poll_and_info() {
        let start = serde_json::json!({"code": "123456", "secret": "s3cret", "expiresAt": 5, "qr": "swiftly://quickconnect?code=123456"});
        let info = serde_json::json!({"code": "123456", "client": "Swiftly Player", "deviceName": "TV",
            "clientVersion": "1", "approved": true, "expiresAt": 5});
        let host = Host::new(vec![
            ("/auth/quick-connect/poll", 200, fixture("auth-login")),
            ("/auth/quick-connect/123456", 200, info.to_string()),
            ("/auth/quick-connect", 200, start.to_string()),
        ]);
        let m = model(&host);
        let s = run(m.quick_connect_start()).unwrap();
        assert_eq!(
            (s.code.as_str(), s.secret.as_str(), s.expires_at),
            ("123456", "s3cret", 5)
        );
        assert!(s.qr.starts_with("swiftly://quickconnect"));
        assert_eq!(body_of(&host, 0)["deviceName"], "Test Phone");
        let login = run(m.quick_connect_poll(s.secret)).unwrap().unwrap();
        assert_eq!(login.user.name, "alice");
        assert_eq!(m.token().as_deref(), Some("fixture-token"));
        assert_eq!(body_of(&host, 1)["secret"], "s3cret");
        let i = run(m.quick_connect_info("123456".into())).unwrap();
        assert!(i.approved);
        assert_eq!(i.device_name, "TV");
    }

    #[test]
    fn quick_connect_poll_204_is_none_and_404_keeps_its_code() {
        let host = Host::new(vec![("/auth/quick-connect/poll", 204, String::new())]);
        let m = model(&host);
        assert!(run(m.quick_connect_poll("s".into())).unwrap().is_none());
        let host = Host::new(vec![("/auth/quick-connect/poll", 404, fixture("error"))]);
        let m = model(&host);
        let CoreError::Failed { message } = run(m.quick_connect_poll("s".into())).unwrap_err()
        else {
            panic!("wrong error")
        };
        let info = engine_failure_info(message).unwrap();
        assert_eq!((info.kind, info.status), (EngineFailureKind::Api, 404));
        assert_eq!(info.code.as_deref(), Some("not_found"));
    }

    #[test]
    fn quick_connect_approve_and_deny_204_404_and_401() {
        for deny in [false, true] {
            let verb = if deny { "deny" } else { "approve" };
            let path: &'static str =
                Box::leak(format!("/auth/quick-connect/123456/{verb}").into_boxed_str());
            let call = |m: &EngineModel, code: &str| {
                if deny {
                    run(m.quick_connect_deny(code.into()))
                } else {
                    run(m.quick_connect_approve(code.into()))
                }
            };
            let host = Host::new(vec![(path, 204, String::new())]);
            let m = signed_in(&host);
            call(&m, "123456").unwrap();
            let seen = host.seen.lock().unwrap();
            assert!(seen[0].url.as_str().ends_with(&path[1..]));
            assert!(seen[0].body.is_none());
            drop(seen);
            // A dead, unknown, approved or malformed code is 404 with its code kept.
            for code in ["123456", "12ab"] {
                let route: &'static str =
                    Box::leak(format!("/auth/quick-connect/{code}/{verb}").into_boxed_str());
                let host = Host::new(vec![(route, 404, fixture("error"))]);
                let m = signed_in(&host);
                let CoreError::Failed { message } = call(&m, code).unwrap_err() else {
                    panic!("wrong error")
                };
                let info = engine_failure_info(message).unwrap();
                assert_eq!((info.kind, info.status), (EngineFailureKind::Api, 404));
                assert_eq!(info.code.as_deref(), Some("not_found"));
            }
            // Without a sign-in nothing is sent.
            let host = Host::new(vec![]);
            let m = model(&host);
            let CoreError::Failed { message } = call(&m, "123456").unwrap_err() else {
                panic!("wrong error")
            };
            assert_eq!(
                engine_failure_info(message).unwrap().kind,
                EngineFailureKind::NotSignedIn
            );
            // A 401 from the server keeps its status.
            let route: &'static str = Box::leak(format!("/123456/{verb}").into_boxed_str());
            let host = Host::new(vec![(route, 401, fixture("error"))]);
            let m = signed_in(&host);
            let CoreError::Failed { message } = call(&m, "123456").unwrap_err() else {
                panic!("wrong error")
            };
            assert_eq!(engine_failure_info(message).unwrap().status, 401);
        }
    }

    #[test]
    fn people_person_and_extras_map_their_answers() {
        let people = serde_json::json!({"people": [{"id": PERSON, "name": "Ada", "kind": "actor", "role": "Eve"}]});
        let person = serde_json::json!({"id": PERSON, "name": "Ada", "birthDate": 7, "credits": [item_json()]});
        let extras = serde_json::json!({"items": [{"id": "00000000000000000000000000003001", "kind": "trailer",
            "title": "T", "runtimeMs": 5}]});
        let host = Host::new(vec![
            ("/people", 200, people.to_string()),
            ("/extras", 200, extras.to_string()),
            (PERSON, 200, person.to_string()),
        ]);
        let m = signed_in(&host);
        let p = run(m.people(MOVIE.into())).unwrap();
        assert_eq!(
            (p[0].name.as_str(), p[0].role.as_deref()),
            ("Ada", Some("Eve"))
        );
        let d = run(m.person(PERSON.into())).unwrap();
        assert_eq!((d.birth_date, d.credits.len()), (Some(7), 1));
        assert_eq!(d.credits[0].id, MOVIE);
        let e = run(m.extras(MOVIE.into())).unwrap();
        assert_eq!(
            (e[0].kind, e[0].runtime_ms),
            (EngineExtraKind::Trailer, Some(5))
        );
        let seen = host.seen.lock().unwrap();
        assert!(
            seen[0]
                .url
                .ends_with(&format!("/swiftly/v1/items/{MOVIE}/people"))
        );
        assert!(
            seen[1]
                .url
                .ends_with(&format!("/swiftly/v1/persons/{PERSON}"))
        );
        assert!(
            seen[2]
                .url
                .ends_with(&format!("/swiftly/v1/items/{MOVIE}/extras"))
        );
    }

    #[test]
    fn search_sends_the_query_and_maps_the_groups() {
        let answer = serde_json::json!({"movies": [item_json()], "series": [], "episodes": [], "music": [],
            "people": [{"id": PERSON, "name": "Ada"}]});
        let host = Host::new(vec![("/search", 200, answer.to_string())]);
        let m = signed_in(&host);
        let r = run(m.search("ada".into(), vec!["movie".into()], Some(5))).unwrap();
        assert_eq!((r.movies.len(), r.people[0].name.as_str()), (1, "Ada"));
        let seen = host.seen.lock().unwrap();
        assert!(
            seen[0]
                .url
                .ends_with("/swiftly/v1/search?q=ada&kinds=movie&limit=5"),
            "{}",
            seen[0].url
        );
    }

    #[test]
    fn capabilities_and_prepare_answer_their_ids() {
        let host = Host::new(vec![
            (
                "/playback/capabilities",
                200,
                r#"{"capabilitiesId":"abc"}"#.to_owned(),
            ),
            (
                "/playback/prepare",
                200,
                format!(r#"{{"playSessionId":"ps-1","fileId":"{MOVIE}"}}"#),
            ),
        ]);
        let m = signed_in(&host);
        let caps = EngineCapabilities {
            containers: vec!["mp4".into()],
            hdr: true,
            ..EngineCapabilities::default()
        };
        assert_eq!(run(m.playback_capabilities(caps)).unwrap(), "abc");
        assert_eq!(body_of(&host, 0)["containers"][0], "mp4");
        let p = run(m.playback_prepare(MOVIE.into(), None)).unwrap();
        assert_eq!(
            (p.play_session_id.as_str(), p.file_id.as_str()),
            ("ps-1", MOVIE)
        );
        assert_eq!(body_of(&host, 1)["itemId"], MOVIE);
    }

    #[test]
    fn progress_and_stop_post_to_the_session() {
        let host = Host::new(vec![
            ("/playback/ps-1/progress", 204, String::new()),
            ("/playback/ps-1/stop", 204, String::new()),
        ]);
        let m = signed_in(&host);
        run(m.playback_progress(
            "ps-1".into(),
            EngineProgress {
                position_ms: 12_000,
                paused: true,
                audio_index: Some(2),
                subtitle_index: None,
            },
        ))
        .unwrap();
        run(m.playback_stop("ps-1".into(), 99_000)).unwrap();
        let b = body_of(&host, 0);
        assert_eq!(
            (
                b["positionMs"].as_i64(),
                b["paused"].as_bool(),
                b["audioIndex"].as_i64()
            ),
            (Some(12_000), Some(true), Some(2))
        );
        assert_eq!(body_of(&host, 1)["positionMs"], 99_000);
        let seen = host.seen.lock().unwrap();
        assert!(
            matches!(seen[0].method, NetMethod::Post) && matches!(seen[1].method, NetMethod::Post)
        );
    }

    #[test]
    fn a_failed_progress_keeps_status_and_code() {
        let host = Host::new(vec![("/playback/gone/progress", 404, fixture("error"))]);
        let m = signed_in(&host);
        let CoreError::Failed { message } = run(m.playback_progress(
            "gone".into(),
            EngineProgress {
                position_ms: 0,
                paused: false,
                audio_index: None,
                subtitle_index: None,
            },
        ))
        .unwrap_err() else {
            panic!("wrong error")
        };
        assert_eq!(
            engine_failure_info(message).unwrap().code.as_deref(),
            Some("not_found")
        );
    }

    #[test]
    fn bandwidth_test_counts_bytes_and_last_reads_the_speed() {
        let host = Host::new(vec![
            (
                "/playback/bandwidth/last",
                200,
                r#"{"kbps":42000}"#.to_owned(),
            ),
            ("/playback/bandwidth", 200, "x".repeat(2048)),
        ]);
        let m = signed_in(&host);
        let t = run(m.bandwidth_test()).unwrap();
        assert_eq!(t.bytes, 2048);
        assert!(t.kbps > 0);
        assert_eq!(run(m.bandwidth_last()).unwrap(), Some(42_000));
    }

    #[test]
    fn a_bad_id_in_a_new_call_is_refused_before_any_request() {
        let host = Host::new(vec![]);
        let m = signed_in(&host);
        assert!(run(m.people("nope".into())).is_err());
        assert!(run(m.person("nope".into())).is_err());
        assert!(run(m.extras("nope".into())).is_err());
        assert!(run(m.playback_prepare("nope".into(), None)).is_err());
        assert!(host.seen.lock().unwrap().is_empty());
    }
}
