//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod fallback_matrix;
mod layer;
mod local_services;
mod loopback;
mod plain_http_port;
mod redirect_to_plain_http;
mod security_loopback;
mod test_hook_release_guard;
