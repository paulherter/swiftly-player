//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod f55_line_follows_the_player;
mod mpv_close;
mod mpv_cycles;
mod mpv_eof;
mod mpv_no_audio_daemon;
mod mpv_parallel_new;
mod mpv_seek;
mod mpv_ui_never_waits;
mod mpv_zoom;
mod pv_subtitle_load_never_blocks_tracks;
mod pv_track_mapping;
mod u5_10_dead_sidecar_delays_later_files;
mod u5_1_failed_sidecar_shifts_ids;
mod u5_3_latin1_srt_loses_umlauts;
mod u5_5_dead_sidecar_blocks_worker;
mod u5_7_ab_bench;
mod u5_7_chain_rule_only_over_http;
mod vod_unchanged;
