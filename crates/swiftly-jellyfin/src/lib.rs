//! Jellyfin and Emby client of the Swiftly core, ported from `Packages/JellyfinKit`.
//!
//! [`JellyfinClient`] is generic over [`swiftly_net::HttpTransport`], so tests run against
//! the mock and the app against reqwest. Every request builder cites the Swift line it
//! mirrors; the tests in `tests/request_golden.rs` assert the exact address, query string,
//! headers and body of each call.
#![deny(missing_docs)]

mod address;
mod client;
mod device_kind;
pub mod discovery;
mod discovery_phase;
mod emby;
mod endpoints;
mod engine;
mod extras;
mod livetv;
mod login;
mod music;
mod music_connect;
mod own_headers;
mod pending;
mod query;
mod quick_phase;
mod quick_share;
mod quick_wait;
mod remote_subtitles;
mod reporting;
mod server_admin;
mod server_url;
mod session;
mod sessions;

pub use address::{ADDRESS_CHECK_DEADLINE, CheckMark, CheckState};
pub use client::{ClientConfig, JellyfinClient, authorization_value};
pub use device_kind::DeviceKind;
pub use discovery::{DatagramSocket, FoundServer};
pub use discovery_phase::{DiscoveryEvent, DiscoveryPhase};
pub use emby::{
    EmbyAttempt, EmbyProblem, PrefsReply, classify_attempt as emby_classify_attempt,
    classify_failure as emby_classify_failure, classify_prefs_status, display_preferences_path,
    not_emby_jellyfin, rewrite_path as emby_rewrite, sign_in_header as emby_sign_in_header,
    token_name,
};
pub use endpoints::ItemsQuery;
pub use engine::{Detected, ENGINE_PROBE_DEADLINE, ENGINE_PRODUCT, EngineSystem};
pub use extras::{DownloadConversion, Watcher};
pub use livetv::{OPEN_RETRY_AFTER_CLOSE, OpenError};
pub use login::{LoginCode, PublicUser, QuickConnectDeadline, QuickConnectState};
pub use music::{
    ALBUM_FIELDS, ARTIST_FIELDS, ArtistsQuery, DIRECT_CODECS, DIRECT_CONTAINERS,
    FILTER_IS_FAVORITE, FILTER_IS_PLAYED, FILTER_IS_UNPLAYED, FavoriteHold, LyricLine, Lyrics,
    LyricsMetadata, PLAYLIST_CHUNK, ServerDecision, TRACK_FIELDS, TRANSCODE_CODEC, TRANSCODE_KBIT,
    audio_device_profile, can_play_direct, transcode_bitrate, transcode_bitrate_with_server,
};
pub use music_connect::{
    MUSIC_COMMANDS, MusicSession, QueueEntry, RemoteRequest, SESSIONS_ACTIVE_WITHIN,
};
pub use own_headers::{OwnHeader, OwnHeaders};
pub use pending::{PendingReport, PostReportOutput, PostReportRules};
pub use query::{HELD_TOKEN, encode_query_value, image_key, without_secret, without_token};
pub use quick_phase::{QuickEvent, QuickPhase};
pub use quick_wait::{QuickConnectWait, WaitClock, WaitEvent, WaitStep};
pub use remote_subtitles::RemoteSubtitle;
pub use reporting::{PlayMethod, ReportPlan, TrackIndices, seconds_from_ticks, ticks_from_seconds};
pub use server_admin::{
    ACTIVE_WITHIN_SECONDS, DiskUse, LOG_LIMIT, PlayingItem, ResolutionCounts, ResolutionFilter,
    ServerCounts, ServerDisk, ServerLoad, ServerLogFile, ServerStream, ServerSystem, ServerTask,
    StreamTrack, StreamTranscoding, TitleAddition,
};
pub use server_url::{
    ZonedAddress, is_home_network, is_ipv6, normalize as normalize_server_url,
    normalize_string as normalize_server_url_string, normalize_zoned as normalize_server_url_zoned,
    reversed as reversed_server_url, reversed_string as reversed_server_url_string,
};
pub use session::{ServerKind, Session};
pub use sessions::{
    ForeignCommand, HINT_HEADER, RemoteCommand, RemoteSession, RemoteSessionPlayState,
    SUPPORTED_COMMANDS, SocketMessage, set_swiftly_connect,
};
