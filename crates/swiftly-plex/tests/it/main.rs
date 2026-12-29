//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

#[allow(dead_code, unused_imports)]
mod common;

mod another_servers_answer;
mod golden;
mod hollow_series;
mod live_pms;
mod livetv;
mod media_server_paths;
mod plex_tests;
mod server_tests;
mod session;
mod shared_route;
mod u6b_4g_library_hearts;
mod u6b_4h_shared_hearts;
mod watchlist;
mod watchlist_budget;
