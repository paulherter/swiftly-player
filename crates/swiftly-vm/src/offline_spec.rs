//! The one offline play spec: what a downloaded title needs to play without a server, including the next finished
//! episode of the same series (the end of the file starts it). Every shell asks here (desktop directly, Apple and
//! Android through uniffi); none builds a spec of its own.

use crate::player::{NextEpisode, PlayerSpec};
use std::path::Path;
use swiftly_downloads::{DownloadItem, DownloadRules};
use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_playback::player_state::EngineRequest;
use swiftly_rules::buffer_level::BufferLevel;

/// The next finished download of the same series after `id` in `list` (core rule [`DownloadRules::episode_post`]).
#[must_use]
pub fn offline_next<'a>(id: &str, list: &'a [DownloadItem]) -> Option<&'a DownloadItem> {
    DownloadRules::episode_post(id, list)
}

/// The subtitle files that were downloaded with the title (`<file>.untertitel/<index>.<ext>`), as the external tracks of
/// the engine request: the stream entries the track list is built from and the files themselves (local paths).
fn downloaded_subtitles(
    item: &DownloadItem,
    file: &Path,
) -> (
    Vec<swiftly_model::MediaStream>,
    Vec<swiftly_playback::track_mapping::SubtitleFile>,
) {
    let folder = file.with_file_name(item.subtitle_folder_name());
    let mut found: Vec<(i64, String, std::path::PathBuf)> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (index, ext) = name.split_once('.')?;
            Some((
                index.parse::<i64>().ok()?,
                ext.to_ascii_lowercase(),
                e.path(),
            ))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    let streams = crate::subtitle_sidecar::streams(&folder);
    let files = found
        .into_iter()
        .map(
            |(index, ext, path)| swiftly_playback::track_mapping::SubtitleFile {
                index,
                address: path.to_string_lossy().into_owned(),
                attribute: Some(ext),
            },
        )
        .collect();
    (streams, files)
}

/// The spec for the downloaded `item` in `file`, with `next` from the downloads `list`; pure, so it can be tested
/// without a server.
///
/// # Errors
/// Text when the path of the file is not a valid file address.
pub fn offline_player_spec(
    item: &DownloadItem,
    list: &[DownloadItem],
    file: &Path,
    since: f64,
) -> Result<PlayerSpec, String> {
    let url = swiftly_images::Url::from_file_path(file)
        .map_err(|()| swiftly_l10n::tr("Der Pfad der Datei ist nicht gültig.").to_owned())?;
    let runtime = item.runtime_ticks.map_or(0.0, |t| t as f64 / 1e7);
    let (streams, subtitle_files) = downloaded_subtitles(item, file);
    Ok(PlayerSpec {
        item_id: item.id.clone(),
        title: item.title.clone(),
        plan: ReportPlan {
            play_session_id: None,
            media_source_id: item.source.clone(),
            method: PlayMethod::DirectPlay,
        },
        request: EngineRequest {
            // Empty like the Mac's file request: a file on the device has no server description, so the engine's own
            // audio tracks fill the list (the subtitles come from the download's `info.json`).
            item_id: String::new(),
            streams,
            runtime,
            subtitle_files,
            url: url.to_string(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        start_at: since,
        audio_index: None,
        subtitle_index: -1,
        next: offline_next(&item.id, list).map(|n| NextEpisode {
            id: n.id.clone(),
            title: n.title.clone(),
        }),
        series_id: item.series_identifier.clone(),
        track_title: None,
        downloaded: true,
        playback: crate::player::Playback::Vod,
    })
}

/// The spec as JSON for the shells that build their own engine request (Apple): the file address, what the plan
/// needs (`container`, `source`, `videoCodec`) and the id of the next finished episode (`""` when none). `entry` is the
/// download's list entry, `list` the downloads list (`liste.json`), `path` the file. Empty text when `entry` is unreadable.
#[must_use]
pub fn offline_spec_json(entry: &str, list: &str, path: &str) -> String {
    let Ok(item) = serde_json::from_str::<DownloadItem>(entry) else {
        return String::new();
    };
    let all = swiftly_downloads::decode_list(list.as_bytes()).unwrap_or_default();
    serde_json::json!({
        "url": crate::legacy_playback::file_url(path),
        "container": item.container,
        "source": item.source,
        "videoCodec": item.video_codec,
        "next": offline_next(&item.id, &all).map(|n| n.id.clone()).unwrap_or_default(),
    })
    .to_string()
}
