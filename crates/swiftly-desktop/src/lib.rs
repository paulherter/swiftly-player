//! Desktop shell of the shared Swiftly Rust UI: a winit window with a wgpu surface (`app`), the window-independent
//! input and frame core (`shell`), the gate G1 demo (`demo`), wheel and touchpad scrolling (`wheel`), frame statistics
//! (`stats`) and a headless renderer for smoke tests (`headless`).

#![deny(missing_docs)]

/// The crate directory the unit tests that read the source tree start from: `CARGO_MANIFEST_DIR` at run time (set by
/// cargo; set by hand for the macOS test executables cross-built elsewhere), else the compiled-in path.
#[cfg(test)]
pub(crate) fn manifest_dir() -> std::path::PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR").map_or_else(
        || std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        std::path::PathBuf::from,
    )
}

// Every unit test gets a folder of its own before the first one runs.
#[cfg(test)]
swiftly_test_support::own_test_profile!(crate::store::set_config_dir_override);

pub mod a11y_bridge;
#[cfg(feature = "window")]
pub mod app;
pub mod app_icon;
pub mod art;
pub mod autoplay;
pub mod browse;
pub mod browser_open;
pub mod build_info;
pub mod caption_box;
pub mod cli;
mod come_back;
pub mod crash;
pub mod deep_link;
pub mod delete_sheet;
pub mod demo;
pub mod desk;
pub mod detail_screen;
pub mod device_language;
pub mod discord_link;
#[cfg(all(feature = "mpv", any(target_os = "linux", windows)))]
#[cfg_attr(windows, path = "win_gpu_video.rs")]
pub mod dmabuf_import;
pub mod downloads_screen;
pub mod dump;
pub mod effects;
pub mod elsewhere;
pub mod field_book;
pub mod focus_scene;
pub mod forms;
pub mod frame_surface;
pub mod glyph_swap;
pub mod headless;
pub mod home;
pub mod home_choices;
pub mod home_data;
pub(crate) mod home_notice;
pub mod hub;
pub mod ime;
#[cfg(all(feature = "window", windows))]
mod keep_awake;
#[cfg(all(
    feature = "window",
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
#[path = "keep_awake_linux.rs"]
mod keep_awake;
pub mod latency;
mod later_plate;
pub mod legacy_import;
pub(crate) mod letter_strip;
pub mod library_screen;
pub mod link_route;
pub mod live;
pub mod live_accounts;
pub mod live_downloads;
pub mod live_offline;
pub mod live_page;
pub mod live_person;
pub mod live_play;
mod live_search;
pub mod live_server;
mod live_shuffle;
pub mod live_tv;
pub mod load_panel;
pub mod load_sheets;
pub mod local_address;
pub mod local_clock;
pub mod login_flow;
pub mod login_mac;
pub mod login_screen;
pub mod look_glow;
pub mod looks_panel;
pub mod management_hub;
pub mod media_keys;
pub mod mini_player;
pub mod nav_machine;
pub mod net;
pub mod net_watch;
mod old_app_plist;
pub mod old_app_settings;
mod old_app_stops;
mod old_app_tracks;
mod old_sign_ins;
pub mod os_media;
pub mod own_dir;
mod own_headers_kept;
mod page_recede;
pub mod pages_screen;
pub(crate) mod player_backdrop;
pub mod player_card;
mod player_change;
pub mod player_glyphs;
pub mod player_host;
pub(crate) mod player_menu_box;
mod player_recede;
pub mod player_screen;
mod player_scrub;
pub mod profile_menu;
pub mod quit_guard;
pub mod remote_player;
pub mod report_sheet;
#[cfg(feature = "window")]
pub mod resize_latency;
pub mod script;
pub mod search_screen;
pub mod seerr_desk;
pub mod seerr_engine;
pub mod seerr_flow;
pub mod seerr_link;
pub mod seerr_start;
pub mod series_screen;
pub mod server_admin_link;
pub mod server_admin_pages;
pub mod server_check;
pub mod settings_pages;
pub mod settings_request;
pub mod settings_run;
pub mod settings_screen;
#[cfg(feature = "share")]
mod share_fan;
#[cfg(feature = "share")]
pub mod share_give;
#[cfg(feature = "share")]
pub mod share_link;
#[cfg(feature = "share")]
pub mod share_window;
pub mod shell;
pub mod sidebar_width;
mod sign_out;
pub mod signin_flows;
pub mod signin_run;
pub mod single_instance;
pub mod skip_fill;
pub mod snow;
pub mod stats;
pub mod store;
pub mod stream_relay;
pub mod stream_way;
pub mod subtitle_style;
pub mod suite;
pub mod support_card;
pub mod support_key;
pub mod switch_stage;
#[cfg(feature = "window")]
pub mod system_motion;
#[doc(hidden)]
pub mod testdir;
pub mod tile_menu;
pub mod title_data;
mod title_fade;
mod title_logo;
pub mod title_target;
pub mod together;
pub mod together_socket;
pub mod together_ui;
#[cfg(all(
    feature = "window",
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
pub mod toplevel_icon;
pub mod trick_preview;
pub mod ui_thread;
pub mod update_check;
mod vault_secrets;
#[cfg(feature = "mpv")]
pub mod video_demo;
pub mod whats_new_sheet;
pub mod wheel;
pub mod who_cover;
#[cfg(all(feature = "window", target_os = "windows"))]
pub mod win_backdrop;
#[cfg(feature = "window")]
pub mod win_dark;
#[cfg(feature = "window")]
pub mod win_shell;
#[cfg(feature = "window")]
pub mod window_extras;
#[cfg(feature = "window")]
pub mod window_rules;
#[cfg(all(
    feature = "window",
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
pub mod window_shadow;
pub mod window_strip;
