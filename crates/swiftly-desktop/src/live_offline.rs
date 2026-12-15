//! Offline playback: a downloaded file goes through the same player screen as a streamed title, with `downloaded: true`,
//! a file URL as the address and no plan from the server (reports that cannot be sent wait in `pending.reports`).

use crate::live::Core;
use crate::live_downloads::{downloads_dir, finished};
use crate::live_play::Prepared;
use crate::login_screen::Pending;
use std::path::Path;
use swiftly_downloads::DownloadItem;
use swiftly_vm::{AccountRef, PlayerSpec};

/// The spec for a downloaded file: the core builds it ([`swiftly_vm::offline_player_spec`]) from the `liste.json` next to
/// the file; the shell builds nothing of its own.
pub fn offline_spec(item: &DownloadItem, file: &Path, since: f64) -> Result<PlayerSpec, String> {
    let list = file
        .parent()
        .map(crate::live_downloads::read_list)
        .unwrap_or_default();
    swiftly_vm::offline_player_spec(item, &list, file, since)
}

/// "S1 · E3" in the app language; empty without season and episode.
pub(crate) fn episode_tag(
    season: Option<impl Into<i64>>,
    episode: Option<impl Into<i64>>,
) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => swiftly_l10n::t_args(
            "S%lld · F%lld",
            &[
                swiftly_l10n::Arg::Int(s.into()),
                swiftly_l10n::Arg::Int(e.into()),
            ],
        ),
        _ => String::new(),
    }
}

/// Everything the player needs for the finished download `id`, from `liste.json` and the file; no network.
///
/// # Errors
/// Text when the title is not (or no longer) on the device.
pub fn prepare_offline(core: &Core, account: &AccountRef, id: &str) -> Result<Prepared, String> {
    let (item, file) = finished(&downloads_dir(), &account.key(), id).ok_or(swiftly_l10n::tr(
        "Dieser Titel liegt nicht mehr auf dem Gerät.",
    ))?;
    let spec = offline_spec(&item, &file, item.resume_from())?;
    let second = episode_tag(item.season, item.episode);
    // Whatever the account's kind: the reports of the stop go to that server (Jellyfin `ClientReporter`, Plex timeline).
    let server = core.server_for(account).map_err(|e| crate::live::say(&e))?;
    Ok(Prepared::offline(
        core,
        spec,
        (item.title.clone(), second),
        server,
        account.key(),
    ))
}

/// The same as [`prepare_offline`], as the pending value the suite polls.
pub fn pending_offline(
    core: &Core,
    account: &AccountRef,
    id: &str,
) -> Pending<Result<Prepared, String>> {
    let (tx, rx) = Pending::channel();
    let _ = tx.send(prepare_offline(core, account, id));
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_downloads::Art;

    #[test]
    fn spec_points_at_the_file_without_a_plan() {
        let mut item = DownloadItem::new("e1", "acc", Art::Film, "Der lange Weg", 10, 1.0);
        item.runtime_ticks = Some(36_000_000_000);
        let dir = std::env::temp_dir();
        let spec = offline_spec(&item, &dir.join("acc-e1.mkv"), 12.5).unwrap();
        assert!(spec.downloaded);
        assert!(
            spec.request.url.starts_with("file://") && spec.request.url.ends_with("acc-e1.mkv")
        );
        assert_eq!(spec.plan.play_session_id, None);
        assert_eq!(spec.request.runtime, 3600.0);
        assert_eq!(spec.start_at, 12.5);
    }
}

#[cfg(test)]
mod subtitle_tests {
    use super::*;
    use swiftly_downloads::Art;

    #[test]
    fn subtitles_downloaded_with_the_title_are_in_the_offline_spec() {
        let dir = std::env::temp_dir().join(format!("swiftly-offline-subs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut item = DownloadItem::new("m1", "acc", Art::Film, "Film", 10, 1.0);
        item.container = Some("mkv".into());
        let file = dir.join(item.file_name());
        let folder = dir.join(item.subtitle_folder_name());
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&file, b"x").unwrap();
        std::fs::write(
            folder.join("3.srt"),
            b"1\n00:00:01,000 --> 00:00:02,000\nHi\n",
        )
        .unwrap();
        std::fs::write(folder.join("5.ass"), b"[Script Info]\n").unwrap();
        std::fs::write(folder.join("info.json"), r#"[{"index":3,"language":"eng","codec":"subrip"},{"index":5,"language":"ger","title":"Signs","codec":"ass","forced":true}]"#).unwrap();
        let spec = offline_spec(&item, &file, 0.0).unwrap();
        let files: Vec<_> = spec
            .request
            .subtitle_files
            .iter()
            .map(|f| {
                (
                    f.index,
                    f.address.rsplit('/').next().unwrap_or_default().to_owned(),
                )
            })
            .collect();
        assert_eq!(
            files,
            vec![(3, "3.srt".to_owned()), (5, "5.ass".to_owned())]
        );
        assert!(
            spec.request.item_id.is_empty(),
            "a file has no server description: the engine's audio tracks fill the list"
        );
        let tracks: Vec<_> = spec
            .request
            .streams
            .iter()
            .map(|s| (s.index, s.codec.clone().unwrap_or_default(), s.is_external))
            .collect();
        assert_eq!(
            tracks,
            vec![
                (Some(3), "subrip".to_owned(), Some(true)),
                (Some(5), "ass".to_owned(), Some(true))
            ]
        );
        let named: Vec<_> = spec
            .request
            .streams
            .iter()
            .map(|s| {
                (
                    s.language.clone().unwrap_or_default(),
                    s.title.clone(),
                    s.is_forced,
                )
            })
            .collect();
        assert_eq!(
            named,
            vec![
                ("eng".to_owned(), None, Some(false)),
                ("ger".to_owned(), Some("Signs".to_owned()), Some(true))
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod next_episode_tests {
    use super::*;
    use swiftly_downloads::{Art, DownloadState, encode_list};

    fn episode(id: &str, number: i64) -> DownloadItem {
        let mut e = DownloadItem::new(id, "acc", Art::Episode, id, 10, 1.0);
        e.series_identifier = Some("serie".into());
        e.season = Some(1);
        e.episode = Some(number);
        e.container = Some("mkv".into());
        e.state = DownloadState::Done;
        e
    }

    /// u1-8d-b: the episode that plays from the device names the next downloaded episode, so the end of the file starts
    /// it (the player only chains when `spec.next` is set). Today `offline_spec` always sets `next: None`.
    #[test]
    fn a_downloaded_episode_hands_over_to_the_next_downloaded_one() {
        let dir = std::env::temp_dir().join(format!("swiftly-offline-next-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let list = [episode("e3", 3), episode("e1", 1), episode("e2", 2)];
        std::fs::write(dir.join("liste.json"), encode_list(&list).unwrap()).unwrap();
        let first = &list[1];
        let spec = offline_spec(first, &dir.join(first.file_name()), 0.0).unwrap();
        assert_eq!(spec.next.as_ref().map(|n| n.id.as_str()), Some("e2"));
        let last = &list[0];
        let spec = offline_spec(last, &dir.join(last.file_name()), 0.0).unwrap();
        assert!(spec.next.is_none(), "nothing follows the last download");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
