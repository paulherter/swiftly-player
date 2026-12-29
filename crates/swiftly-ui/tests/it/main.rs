//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

#[allow(dead_code, unused_imports)]
mod common;

mod animation_catalogue;
mod bench;
mod focus_plan;
mod image_stills;
mod interact;
mod pixel_snap;
mod round_clip;
mod scrollbar;
mod text_fit;
mod transitions;
mod turned;
mod ui;
mod wheel_sideways;
