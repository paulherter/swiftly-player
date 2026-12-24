//! A short soak (default 8 s, `HARDENING_SOAK_SECS` for more). Leaks of threads, tasks and fds
//! are always judged; the memory trend only when the run is long enough for a warm-up.
//!
//! The soak runs as its own process (the `soak` binary): its leak checks count every thread and fd of the
//! process, and the other tests of this binary run in parallel in the same process, so their threads would
//! count as leaks of the soak.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::process::Command;

#[test]
fn soak_short() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_soak"));
    if std::env::var_os("HARDENING_SOAK_SECS").is_none() {
        cmd.env("HARDENING_SOAK_SECS", "8");
    }
    let out = cmd.output().expect("start the soak binary");
    let text = String::from_utf8_lossy(&out.stdout);
    println!("{text}");
    eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "soak failed:\n{text}");
    let max_tiles = text
        .split_whitespace()
        .find_map(|w| w.strip_prefix("max_tiles="))
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0);
    assert!(max_tiles > 60, "paging never went beyond the first page");
}
