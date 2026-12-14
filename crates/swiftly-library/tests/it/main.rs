//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

#[allow(dead_code, unused_imports)]
mod common;

mod anime_rules;
mod client_paths;
mod home_differential;
mod sidebar_order;
mod u6a_class_stale_answers;
