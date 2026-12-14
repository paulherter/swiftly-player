//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

#[allow(dead_code, unused_imports)]
mod common;

mod json_compat;
mod load_selection;
mod manager;
mod pv_engines_state_machine;
mod rules;
mod u1_8d_offline_order;
mod u2_11_address_trouble;
mod u2_11b_second_outage;
mod u2_14_start_is_event_driven;
mod u2_1b_orphaned_files;
mod u2_2b_server_dies_in_queue;
