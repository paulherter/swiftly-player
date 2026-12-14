//! Guard (class "one engine per account"): building, switching and rebuilding accounts any number of times leaves
//! exactly one live download engine per (folder, account), and none after shutdown. Engines are counted through the
//! debug registry, not through the map `build_with` keeps for itself.

use std::sync::Arc;
use swiftly_desktop::live_downloads::{Resolver, build, open_engine_count, shutdown};
use swiftly_desktop::testdir::TestDir;

#[test]
fn one_live_engine_per_folder_and_account() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let dir = TestDir::path_only("swiftly-pv-engines");
    let other_dir = TestDir::path_only("swiftly-pv-engines-b");
    let make = |dir: &std::path::Path, account: &str| {
        let resolver: Resolver = Arc::new(|_, _, _, _| Err("no server".to_owned()));
        build(dir.to_path_buf(), account, rt.handle().clone(), resolver)
    };
    let mut keep = Vec::new();
    for round in 0..8 {
        // Switch to another account and back, rebuild the same account twice in a row, use a second folder.
        keep.push(make(&dir, "acc"));
        keep.push(make(&dir, "other"));
        keep.push(make(&dir, "acc"));
        keep.push(make(&dir, "acc"));
        keep.push(make(&other_dir, "acc"));
        for (d, a) in [(&*dir, "acc"), (&*dir, "other"), (&*other_dir, "acc")] {
            assert_eq!(
                open_engine_count(d, a),
                1,
                "round {round}: engines for {a} in {d:?}"
            );
        }
    }
    for (d, a) in [(&*dir, "acc"), (&*dir, "other"), (&*other_dir, "acc")] {
        shutdown(d, a);
        assert_eq!(open_engine_count(d, a), 0, "after shutdown: {a} in {d:?}");
    }
}
