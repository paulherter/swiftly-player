//! The crate's integration tests as one test binary: every file in this folder is a module below
//! (`Werkzeuge/check-test-mods.py` fails on a file that is not listed here).

mod cache;
mod golden;
mod held;
mod loader;
mod of_a_server;
mod pipeline;
mod robust;
mod selection;
mod server_image;
mod tone_blurhash;
mod waker;
