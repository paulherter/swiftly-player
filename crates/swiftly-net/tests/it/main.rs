//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod fallback_matrix;
mod layer;
mod local_services;
mod loopback;
mod own_roots;
mod plain_http_port;
mod redirect_address;
mod redirect_content;
mod redirect_cookies;
mod redirect_own_server;
mod redirect_time;
mod redirect_to_plain_http;
mod security_loopback;
mod sign_in_cookies;
mod test_hook_release_guard;
