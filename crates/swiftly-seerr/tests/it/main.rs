//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod api_tests;
mod https_move_tests;
mod seerr_tests;
mod session_owner_tests;
mod setup_tests;
mod stray_tests;
