//! Offline playback: a downloaded file goes through the same player screen as a streamed title, with `downloaded: true`,
//! a file URL as the address and no plan from the server (reports that cannot be sent wait in `pending.reports`).

use crate::live::Core;
use crate::live_downloads::{downloads_dir, finished, playable};
use crate::live_play::{Prepared, ReadyExtra, read_pending};
use crate::live_server::Server;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use swiftly_downloads::DownloadItem;
use swiftly_playback::endpoints::PlaybackEndpoints;
use swiftly_playback::media_server::MediaServer;
use swiftly_playback::sections::Segment;
use swiftly_playback::trickplay::{DEFAULT_TARGET, Trickplay};
use swiftly_rules::chapter::Chapter;
use swiftly_vm::{AccountRef, DetailServer, DownloadRow, NextEpisode, PlayerSpec, Tile, TileFacts};

/// How long the start of a file waits for what the server adds to it. The file itself needs none of it.
const AROUND_WAIT: Duration = Duration::from_millis(1500);

/// What the server adds to a file on the device: the parts of the player that are not in the file.
#[derive(Default)]
pub(crate) struct Around {
    pub sections: Vec<Segment>,
    pub chapters: Vec<Chapter>,
    pub trickplay: Option<Trickplay>,
    pub extra: ReadyExtra,
}

async fn in_time<T>(work: impl Future<Output = T>) -> Option<T> {
    tokio::time::timeout(AROUND_WAIT, work).await.ok()
}

/// The start of title `id` from its file on the device; `None` when there is no finished file, or it did not open before.
/// A negative `since` asks for the saved position: the one kept here while the server has not heard of it, else the
/// server's, else the one of the download. No plan and no stream is asked for.
pub(crate) async fn prepare_file(
    server: &Server,
    settings: &Arc<swiftly_settings::JsonFileStore>,
    account: &str,
    id: &str,
    since: f64,
) -> Option<Result<Prepared, String>> {
    let (item, file) = playable(&downloads_dir(), account, id)?;
    let source = item.source.as_deref();
    let series = item.series_identifier.as_deref();
    let (now, sections, chapters, trickplay, next, own) = match server {
        Server::Jellyfin(c) => futures_util::join!(
            in_time(DetailServer::item(&**c, id)),
            in_time(PlaybackEndpoints::sections(&**c, id)),
            in_time(PlaybackEndpoints::chapters(&**c, id, source)),
            in_time(PlaybackEndpoints::trickplay(
                &**c,
                id,
                source,
                DEFAULT_TARGET
            )),
            in_time(next_of(&**c, id, series)),
            in_time(server.account_defaults()),
        ),
        Server::Plex(c) => futures_util::join!(
            in_time(DetailServer::item(&**c, id)),
            in_time(MediaServer::sections(&**c, id)),
            in_time(MediaServer::chapter(&**c, id, source)),
            in_time(MediaServer::trickplay(&**c, id, source, DEFAULT_TARGET)),
            in_time(next_of(&**c, id, series)),
            in_time(server.account_defaults()),
        ),
    };
    let now = now.and_then(Result::ok);
    let own = own.flatten();
    let start = if since >= 0.0 {
        since
    } else {
        let unsent = read_pending(settings)
            .iter()
            .any(|m| m.item_id == id && m.account == account);
        match &now {
            Some(i) if !unsent => i
                .user_data
                .as_ref()
                .and_then(|u| u.playback_position_ticks)
                .map_or(0.0, |t| t as f64 / 1e7),
            _ => item.resume_from(),
        }
    };
    let mut spec = match offline_spec(&item, &file, start) {
        Ok(spec) => spec,
        Err(e) => return Some(Err(e)),
    };
    let locale = swiftly_l10n::current_locale();
    let mut around = Around {
        sections: sections
            .filter(|s| !s.is_empty())
            .or_else(|| item.sections.clone())
            .unwrap_or_default(),
        chapters: chapters.unwrap_or_default(),
        trickplay: trickplay.flatten(),
        extra: ReadyExtra {
            account_next: own.as_ref().and_then(|g| g.next_episode_automatic),
            convert_allowed: own.as_ref().and_then(|g| g.convert_allowed),
            ..ReadyExtra::default()
        },
    };
    // The server's next episode, whether it is on the device or not; without an answer the next one on the device stays.
    if let Some(Ok(next)) = next.flatten() {
        around.extra.next_code = next
            .as_ref()
            .and_then(|n| swiftly_vm::episode_code(locale.clone(), n));
        spec.next = next.map(|n| NextEpisode {
            id: n.id,
            title: n.name,
        });
    }
    let head = match &now {
        Some(i) => {
            around.extra.original_language = i.original_language.clone();
            around.extra.season_id = i.season_id.clone();
            around.extra.code = swiftly_vm::episode_code(locale.clone(), i);
            swiftly_vm::player_head(locale, i)
        }
        None => {
            let (head, code) = swiftly_vm::offline_head(locale, &item);
            around.extra.code = code;
            head
        }
    };
    Some(Ok(Prepared::offline(
        settings,
        spec,
        head,
        server.clone(),
        account.to_owned(),
        around,
    )))
}

/// The episode after `id`; `None` for a title without a series. A shuffled run goes along its own order.
async fn next_of<S: DetailServer>(
    server: &S,
    id: &str,
    series: Option<&str>,
) -> Option<Result<Option<swiftly_model::Item>, swiftly_net::ErrorKind>> {
    if let Some(given) = crate::live_shuffle::after(id) {
        return Some(Ok(given));
    }
    match series {
        Some(series) => Some(server.episode_post(id, series).await),
        None => None,
    }
}

/// The tile a download opens its title page from: what the page shows before the server answers, or without one.
pub fn title_tile(item: &DownloadItem) -> Tile {
    let it = item.as_item();
    let small = |n: Option<i64>| n.and_then(|n| i32::try_from(n).ok());
    Tile {
        id: it.id.clone(),
        row_key: it.id.clone(),
        title: it.name.clone(),
        subtitle: None,
        progress: None,
        image: None,
        badges: Vec::new(),
        remaining: None,
        facts: TileFacts {
            kind: it.type_.clone(),
            name: it.name.clone(),
            series_id: it.series_id.clone(),
            season_number: small(item.season),
            episode_number: small(item.episode),
            position_ticks: (item.resume_from() > 0.0)
                .then_some(item.point_ticks)
                .flatten(),
            run_time_ticks: item.runtime_ticks,
            ..TileFacts::default()
        },
    }
}

/// The tile a series in Downloads opens its series page from (`DownloadsView.rowFor`: the id and the name, nothing else).
pub fn series_tile(row: &DownloadRow) -> Tile {
    let id = row.id.strip_prefix("serie-").unwrap_or(&row.id);
    Tile {
        id: id.to_owned(),
        row_key: id.to_owned(),
        title: row.title.clone(),
        subtitle: None,
        progress: None,
        image: None,
        badges: Vec::new(),
        remaining: None,
        facts: TileFacts {
            kind: Some("Series".to_owned()),
            name: row.title.clone(),
            ..TileFacts::default()
        },
    }
}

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
    let (head, code) = swiftly_vm::offline_head(swiftly_l10n::current_locale(), &item);
    // Whatever the account's kind: the reports of the stop go to that server (Jellyfin `ClientReporter`, Plex timeline).
    let server = core.server_for(account).map_err(|e| crate::live::say(&e))?;
    Ok(Prepared::offline(
        &core.settings,
        spec,
        head,
        server,
        account.key(),
        Around {
            sections: item.sections.clone().unwrap_or_default(),
            extra: ReadyExtra {
                code,
                ..ReadyExtra::default()
            },
            ..Around::default()
        },
    ))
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
