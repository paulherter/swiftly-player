//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod f142_change_not_written;
mod f15_second_start_while_locked;
mod f15_sign_in_while_locked;
mod f52_every_refused_server;
mod pv_bundle_corruption;
mod store_held_back;
mod u7_1_unreadable_bundle_deleted;
mod u7_1b_unreadable_active_kind;
mod u7_5_prefill_address;
mod u7_5b_revoked_state;
mod u7_5r2_start_state;
