//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

#[allow(dead_code, unused_imports)]
mod common;

mod fuzz_parsers;
mod known_findings;
mod login_states;
mod no_periodic_work_while_paused;
mod oracle;
mod oracle_counter;
mod oracle_description;
mod oracle_downloads;
mod oracle_episode_switch;
mod oracle_episodes;
mod oracle_images;
mod oracle_l10n_sweep;
mod oracle_log_redaction;
mod oracle_login;
mod oracle_model_decode;
mod oracle_ordering;
mod oracle_play_display;
mod oracle_playback_c;
mod oracle_playback_g;
mod oracle_playback_tick;
mod oracle_requests;
mod oracle_requests_plex;
mod oracle_rules;
mod oracle_search_keys;
mod oracle_settings;
mod oracle_syncplay;
mod oracle_text_c;
mod oracle_title_marks;
mod oracle_tracks;
mod oracle_urls;
mod props_accounts;
mod props_cache;
mod props_downloads;
mod props_library;
mod props_numbers;
mod props_player;
mod props_subtitle_decode;
mod props_sync;
mod soak_short;
mod soak_watchdog;
mod u5_11_menu_tick_equals_engine;
