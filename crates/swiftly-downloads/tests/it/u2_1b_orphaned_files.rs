//! u2-1b: finished files that no list entry claims (after a broken `liste.json`) are never invisible:
//! they are offered again when the server item is known, otherwise listed for cleanup. Nothing is deleted silently.

#![allow(clippy::expect_used)]

use crate::common;

use common::*;
use swiftly_downloads::{
    DownloadManagerState, DownloadState, Effect, FileKind, FolderFile, Intent,
};

fn signed_in(stored: Vec<swiftly_downloads::DownloadItem>) -> DownloadManagerState {
    let mut m = DownloadManagerState::new(1_000, false, false, Box::new(Fake));
    let fx = m.handle(Intent::SignIn {
        account: Some("u1".into()),
        stored,
        client: true,
    });
    assert!(
        fx.contains(&Effect::ListFolder),
        "the load asks for the folder listing"
    );
    m.handle(Intent::RunningTransfers(vec![]));
    m
}

fn names(list: &[&str]) -> Intent {
    Intent::FolderListed(list.iter().map(|s| FolderFile::new(*s, 1)).collect())
}

fn sized(list: &[(&str, i64)]) -> Intent {
    Intent::FolderListed(
        list.iter()
            .map(|(name, bytes)| FolderFile::new(*name, *bytes))
            .collect(),
    )
}

fn no_delete(fx: &[Effect]) {
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::DeleteFile { .. })),
        "nothing is deleted without the user's say: {fx:?}"
    );
}

#[test]
fn a_file_without_an_entry_is_offered_by_its_id_and_a_stray_one_is_listed() {
    let mut m = signed_in(vec![]);
    let fx = m.handle(names(&[
        "u1-ra0.mp4",
        "u1-ra0.jpg",
        "u1-ra0.mp4.untertitel",
        "stray.mkv",
        "liste.json",
    ]));
    no_delete(&fx);
    let o = m.orphans();
    assert_eq!(o.recoverable.len(), 1);
    assert_eq!(o.recoverable[0].id, "ra0");
    assert_eq!(o.recoverable[0].file, "u1-ra0.mp4");
    assert_eq!(o.unknown, vec!["stray.mkv".to_owned()]);
}

#[test]
fn files_that_an_entry_claims_are_not_orphans() {
    let mut e = entry("a");
    e.account = "u1".into();
    e.container = Some("mp4".into());
    let file = e.file_name();
    let mut m = signed_in(vec![e]);
    let fx = m.handle(names(&[&file]));
    no_delete(&fx);
    assert!(m.orphans().recoverable.is_empty() && m.orphans().unknown.is_empty());
}

#[test]
fn reclaiming_with_the_server_item_makes_it_a_finished_download_again() {
    let mut m = signed_in(vec![]);
    m.handle(names(&["u1-ra0.mp4"]));
    let mut item = entry("ra0");
    item.account = "u1".into();
    let fx = m.handle(Intent::Reclaim(vec![item, entry("not-offered")]));
    no_delete(&fx);
    assert!(fx.iter().any(|e| matches!(e, Effect::Persist(_))));
    let got = m.item("ra0").expect("back in the list");
    assert_eq!(got.state, DownloadState::Done);
    assert_eq!(
        got.file_name(),
        "u1-ra0.mp4",
        "it points at the file on disk"
    );
    assert!(
        m.item("not-offered").is_none(),
        "only offered files come back"
    );
    assert!(m.orphans().recoverable.is_empty());
}

/// The server item has no size (0), the file on disk has one: the finished row shows the disk size, not "0 bytes".
#[test]
fn a_reclaimed_item_shows_the_size_of_the_file_on_disk() {
    let mut m = signed_in(vec![]);
    m.handle(sized(&[("u1-ra0.mp4", 139_000), ("u1-ra0.jpg", 7)]));
    let mut item = entry("ra0");
    item.account = "u1".into();
    item.bytes = 0;
    m.handle(Intent::Reclaim(vec![item]));
    let got = m.item("ra0").expect("back in the list");
    assert_eq!(got.state, DownloadState::Done);
    assert_eq!(got.loaded, 139_000, "loaded is the on-disk size");
    assert_eq!(got.bytes, 139_000, "a finished row never says 0 bytes");
}

#[test]
fn removing_unknown_files_deletes_exactly_those_and_only_on_request() {
    let mut m = signed_in(vec![]);
    m.handle(names(&["stray.mkv", "x.mp4"]));
    let fx = m.handle(Intent::RemoveUnknownFiles);
    let deleted: Vec<_> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::DeleteFile {
                kind: FileKind::Media,
                name,
            } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deleted, ["stray.mkv", "x.mp4"]);
    assert!(m.orphans().unknown.is_empty());
}

#[test]
fn a_part_file_nobody_owns_is_listed_as_unknown() {
    let mut m = signed_in(vec![]);
    let fx = m.handle(names(&["stray.mkv", "u1-gone.mkv.part", "u1-gone2.part"]));
    no_delete(&fx);
    let o = m.orphans();
    assert!(
        o.recoverable.is_empty(),
        "a partial transfer is never offered as finished"
    );
    assert_eq!(
        o.unknown,
        vec![
            "stray.mkv".to_owned(),
            "u1-gone.mkv.part".to_owned(),
            "u1-gone2.part".to_owned()
        ],
        "leftover partial transfers count as unknown files"
    );
}

#[test]
fn the_part_file_of_a_queued_or_resumable_download_is_never_offered() {
    let mut owned = Vec::new();
    for (id, state) in [
        ("q", DownloadState::Waits),
        ("h", DownloadState::Halted),
        ("l", DownloadState::Loads),
    ] {
        owned.push(with_state(id, state));
    }
    let files: Vec<String> = owned
        .iter()
        .map(|e| format!("{}.part", e.file_name()))
        .collect();
    let mut m = signed_in(owned);
    let list: Vec<&str> = files.iter().map(String::as_str).collect();
    let fx = m.handle(names(&list));
    no_delete(&fx);
    assert!(
        m.orphans().unknown.is_empty() && m.orphans().recoverable.is_empty(),
        "owned .part files stay out of the cleanup list: {:?}",
        m.orphans()
    );
}
