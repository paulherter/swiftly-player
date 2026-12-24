//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod async_exports;
mod legacy_reason;
mod panic_boundary;
mod runtime;
mod u7_2_cert_fallback_plain_http;
