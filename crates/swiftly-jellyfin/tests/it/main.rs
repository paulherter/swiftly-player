//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod another_servers_answer;
mod check_u6b_3_emby_list_paths;
mod emby_endpoint_allow_list;
mod engine_detection;
mod engine_starting;
mod extras_tests;
mod hollow_fields;
mod lean_tiles;
mod livetv_golden;
mod livetv_groups;
mod missing_episodes;
mod remote_subtitles;
mod request_golden;
mod server_admin;
mod u1_8_next_episode_order;
mod u7_2b_typed_scheme;
mod u7_4_forbidden_is_not_revoked;
mod wrong_password_plain_401;
