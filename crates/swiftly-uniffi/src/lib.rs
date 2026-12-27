//! The only exported surface of the Swiftly core. Slice 1: a hello surface that proves async
//! calls, cancellation and foreign (Swift-implemented) traits through UniFFI. Slice 2: the
//! home view model (`Core::home_vm`) with the core's own HTTP and the host's stores.

mod accounts;
mod airplay;
mod app_lifecycle;
mod core;
#[cfg(test)]
mod core_words_contract;
mod detail;
mod diagnostics;
mod downloads;
mod engine;
mod engine_ladder;
mod error;
mod gift_flow;
mod hello;
mod home;
mod images;
mod intros;
mod legacy;
mod legacy_bundle;
mod legacy_detail;
mod legacy_downloads;
mod legacy_handoff;
mod legacy_library;
mod legacy_login;
mod legacy_looks;
mod legacy_playback;
mod legacy_player;
mod legacy_plex_detail;
mod legacy_search;
mod legacy_statics;
mod legacy_support;
#[cfg(test)]
mod legacy_support_golden;
mod library;
mod livetv;
mod load_selection;
mod login;
mod login_flow;
mod looks;
mod pages;
mod picture_bars;
mod play_start;
mod player;
mod player_menus;
mod plex_live;
mod plex_route;
mod plex_sign_in;
mod probe;
#[cfg(feature = "profile-sync")]
mod profile_sync;
mod remote;
mod rules;
mod search;
mod seerr;
mod server_admin;
mod settings;
mod settings_sync;
mod settings_tree;
#[cfg(feature = "share")]
mod share;
#[cfg(feature = "share-receive")]
mod share_receive;
mod state;
mod state_more;
mod subtitle_search;
mod sync_play;
mod visual;
pub use state_more::{
    DiscoveryPhaseState, DiscoveryStep, DownloadItemEvent, DownloadItemPhase, DownloadNetwork,
    DownloadPausedBy, DownloadQueuePhase, NextCardEvent, NextCardState, QuickConnectEvent,
    QuickConnectPhase, ServerProbeEvent, ServerProbeState, SettingsSyncEventKind,
    SettingsSyncPhaseState,
};
mod forwarder;
mod report_flow;
mod seerr_admin_screen;
mod seerr_lists_screen;
mod seerr_remote;
mod seerr_screen;
mod seerr_setup_screen;
mod seerr_stray;
#[cfg(test)]
mod seerr_tests;
mod seerr_title_screen;
mod stores;
mod support;
mod takeover;
mod takeover_calls;
mod transport;
mod typed_store;
mod update;
#[cfg(test)]
mod update_tests;

pub use accounts::{
    AccountDefaultsInfo, AccountInfo, AccountsModel, PublicUserInfo, QuickCode,
    QuickConnectListener, QuickEnd, RevokedInfo, ServerCheck, SignInFrom, SignInHint, SignedIn,
};
pub use core::{Core, Platform};
pub use detail::{
    DetailEffect, DetailIntent, DetailOptions, DetailVm, EpisodesPart, MorePart, PlayOnDevice,
    SeriesEffect, SeriesIntent, SeriesOptions, SeriesVm,
};
pub use diagnostics::{
    DiscordAction, DiscordDisplayInfo, DiscordPresenceModel, DiscordReading, DiscordSocketEnv,
    DiscordSocketPlatform, DiscordStep, LogLinkAnswer, LogLinkModel, LogRingModel, LogoMeasurement,
    LogoSize, MarksFrame, log_redact, log_share_text, title_marks_density_factor,
    title_marks_is_dark, title_marks_measure, title_marks_size,
};
pub use downloads::{
    DownloadHost, DownloadRequest, DownloadsIntent, DownloadsVm, RunningTransferInfo,
};
pub use engine::{
    EngineBandwidthTest, EngineCall, EngineCapabilities, EngineChange, EngineExtra,
    EngineExtraKind, EngineFailureInfo, EngineFailureKind, EngineHealth, EngineHome, EngineImage,
    EngineItem, EngineItemKind, EngineItemPage, EngineItemsQuery, EngineLatestRow, EngineLibrary,
    EngineLibraryKind, EngineLogin, EngineMe, EngineMediaFile, EngineModel, EnginePerson,
    EnginePersonDetail, EnginePersonHit, EnginePlan, EnginePlanChapter, EnginePlanRequest,
    EnginePlanSegment, EnginePlanStream, EnginePlanTrickplay, EnginePlanVersion, EnginePlayMethod,
    EnginePrepared, EngineProgress, EngineQuickConnectInfo, EngineQuickConnectStart,
    EngineSearchResults, EngineSegmentKind, EngineSyncPage, EngineSystemInfo, EngineUser,
    EngineUserData, EngineUserDataPatch, engine_all_calls, engine_failure_info,
    engine_required_feature, engine_uses_v1,
};
pub use engine_ladder::{
    EngineLadderAction, EngineLadderConfig, EngineLadderInput, EngineLadderState, EngineLadderStep,
    EngineSwitchDirection, EngineSwitchReason, engine_ladder_default_config, engine_ladder_start,
    engine_ladder_step,
};
pub use error::CoreError;
pub use gift_flow::{
    GiftEvalInput, GiftEvaluationInfo, GiftFlowModel, GiftOutcomeInfo, GiftStageInfo, gift_claim_ms,
};
pub use hello::{HelloChange, HelloIntent, HelloState, HelloVm};
pub use home::HomeVm;
pub use images::{ImageDevice, ImageLoader, ImagePixels, ImagePriority, ImageSlot, ImageStats};
pub use library::{LibrarySpec, LibraryVm};
pub use login::{
    DatagramHost, DiscoverInterface, DiscoverTiming, FoundServerInfo, LoginModel, LoginScreenKind,
    LoginState, ServerReminderInfo, discover, discover_parse, discover_probe, discover_targets,
    discover_timing,
};
pub use login_flow::{
    CodeWaitPart, LoginFlowCertificate, LoginFlowEffect, LoginFlowEntry, LoginFlowError,
    LoginFlowIntent, LoginFlowModel, LoginFlowPoll, LoginFlowState, LoginFlowStep, LoginPinAnswer,
    LoginPinInput, LoginPlexAnswer, LoginPlexLink, LoginPlexProfile, LoginPlexServer,
    ProfilePinPart, ServerCardInfo, WhoUserInfo, quick_connect_expires_in,
};
pub use looks::{
    LookAccentInfo, LookEffectContext, LookEffectPage, LookInfo, LookKeep, LookModel,
    LookPaletteInfo, LookSelectionInfo, SubtitleColour, SubtitleLookInfo, SubtitleOption,
    SubtitleOutline, SubtitlePosition, SubtitleSize, SubtitleStyleChoice, SupportDecision,
    SupportModel, SupportPlatformKind, SupportStatusInfo, look_bat_block, look_bat_wait,
    look_catalog, look_dock_icon_name, look_effect_details, look_gift_offer_id, look_icon_change,
    look_info, look_palette, look_profile_row_shows, look_season_active, look_selection_read,
    look_selection_write, subtitle_look_is_standard, subtitle_look_mpv_options,
    subtitle_look_preview_points, subtitle_look_read, subtitle_look_sentence_keys,
    subtitle_look_standard, subtitle_look_text_scale_percent, subtitle_look_vlc_options,
    subtitle_look_write,
};
pub use pages::{
    DateText, PersonInfo, PersonModel, PersonPage, PlaylistEmptyText, PlaylistModel, PlaylistPage,
    seerr_cast_person,
};
pub use picture_bars::{BarReader, PictureBars, PictureZoom, picture_zoom};
pub use player::{PlayerEngine, PlayerIntent, PlayerStart, PlayerVm};
pub use seerr::{
    SeerrConnection, SeerrCookieJar, SeerrModel, SeerrMoveStart, SeerrMoved, own_header_name_suits,
    own_headers_cleaned, own_headers_of, set_own_headers,
};
pub use settings_sync::{
    CloudRanInfo, CloudSyncModel, InheritGroup, ProfileSlotKeys, ProfileSlotPlan, SeerrSyncOutcome,
    SettingsSyncModel, SettingsSyncOutcome, SettingsSyncRound, SettingsSyncSettle, SettleKind,
    SlotAccount, SlotCopy, SlotMove, SyncEntry, SyncEventInfo, SyncFailInfo, SyncKind, SyncReduced,
    SyncSetting, SyncStateInfo, SyncWhyInfo, settings_sync_account_switched, settings_sync_entries,
    settings_sync_event, settings_sync_inherit_groups, settings_sync_inherit_plan,
    settings_sync_profile_slots, settings_sync_settle, settings_sync_slot_keys,
};
pub use settings_tree::{
    SettingsAccountCard, SettingsAddable, SettingsAppFacts, SettingsAppFactsNow, SettingsIdName,
    SettingsPage, SettingsPageLoad, SettingsReorderItem, SettingsRowControl, SettingsShowsOn,
    SettingsSyncLine, SettingsTreeInput, SettingsTreeRow, SettingsTreeSection, settings_addable,
    settings_tree_input,
};
pub use state::{
    AccountSessionEvent, AccountSessionPart, AccountSessionState, AccountSignInMethod,
    ControlsStage, LoadFailKind, LoadPart, LoadState, PlayerResume, PlayerStageState,
    PlayerSurface, PlayerSurfaceEvent, SeekChainState, SeekSide,
};
pub use sync_play::{
    SyncPlayCurrent, SyncPlayGroupRow, SyncPlayHost, SyncPlayModel, SyncPlayPage, SyncPlayPlayer,
    SyncPlayStep,
};
pub use visual::{
    LicenseEntry, MoodMesh, MoodPoint, ToneGridPoint, detail_mood_mesh, licenses_for_platform,
    mood_mesh, mood_noise_tile, picture_tones, tone_grid,
};
// Types of the engine seam, for tests and tools that implement a host engine.
pub use forwarder::{
    ForwardAction, ForwardBacklog, ForwardRequest, ForwardTarget, StreamForwardHost,
    StreamForwarder, audio_output_should_rebuild, forward_find_head_end, forward_method_allowed,
    forward_request, forward_response_head,
};
pub use player::{
    PlayerBuffer, PlayerEngineEvent, PlayerEngineState, PlayerLoad, PlayerMethod,
    PlayerPictureMode, PlayerPip, PlayerRect, PlayerStream, PlayerSubtitleRoute,
};
pub use probe::{
    EngineEvent, EngineLoad, EngineProbe, EngineState, PlayerProbe, ProbeReport, SubtitleRoute,
};
pub use remote::{
    RemoteChannel, RemoteCommandKind, RemoteEvent, RemoteListener, RemotePlayOrder, SocketFailure,
    WebSocketLink,
};
pub use rules::{
    HostSubtitleFile, HostTrack, HostTrackMapping, SubtitleCueIndex, apply_stored_settings,
    audio_is_original, audio_label_with_original, map_host_tracks, matching_next_version,
    migrate_subtitle_auto,
};
pub use search::SearchVm;
pub use seerr_screen::{
    SeerrCastInfo, SeerrDiscoverInfo, SeerrPageInfo, SeerrScreen, SeerrSeasonInfo, SeerrTileInfo,
};
pub use settings::{SettingsFacts, SettingsHomeEdit, SettingsIntent, SettingsPlatform, SettingsVm};
pub use stores::{
    CloudAvailabilityInfo, CloudBlobInfo, CloudStore, KeyValueStore, SecretError, SecretStore,
};
pub use support::{
    WhatsNewAction, WhatsNewLine, WhatsNewSheet, readable_network_error, version_is_newer,
    whats_new_decide, whats_new_sheet,
};
pub use takeover::{
    HandoffEffect, HandoffEvent, HandoffFlowModel, TakeoverCard, TakeoverDevice, TakeoverModel,
    TakeoverRowInfo, TakeoverState, takeover_is_handoff, takeover_start_point,
};
pub use transport::{
    ForeignTransport, HttpClient, HttpFailure, NetHeader, NetMethod, NetRequest, NetResponse,
};

uniffi::setup_scaffolding!();
pub use seerr_admin_screen::{SeerrAdminScreen, SeerrRequestDetail};
pub use seerr_lists_screen::{
    LibraryFailure, SeerrHub, SeerrLibrary, SeerrListsScreen, SeerrMenuEntry, SeerrMenuKind,
};
pub use seerr_title_screen::{SeerrRequestResult, SeerrTitleScreen};
