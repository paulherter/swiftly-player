//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

// Every test gets a folder of its own before the first one runs.
swiftly_test_support::own_test_profile!(swiftly_desktop::store::set_config_dir_override);

mod golden;
mod live;
