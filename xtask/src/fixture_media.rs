//! The media side of `cargo xtask fixture-server` for the playback bench (`Werkzeuge/wiedergabe-pruefstand.sh`): real files
//! made by `Werkzeuge/pruefstand-medien.py` in the folder named by `SWIFTLY_FIXTURE_MEDIA_DIR`. Titles `bm-*` get an item, a
//! `PlaybackInfo`, the stream and download endpoints (the byte ranges are cut in `fixture_server::serve`) and external subtitle
//! files. Without the variable nothing here answers, so every older answer stays byte identical.

use crate::fixture_server::Reply;
use std::path::PathBuf;

fn dir() -> Option<PathBuf> {
    std::env::var_os("SWIFTLY_FIXTURE_MEDIA_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
}

fn read(dir: &std::path::Path, name: &str) -> Option<Vec<u8>> {
    // Names come from the URL: no path tricks out of the folder.
    if name.contains('/') || name.contains("..") {
        return None;
    }
    std::fs::read(dir.join(name))
        .ok()
        .or_else(|| extra_episode_file(dir, name, many_episodes()))
}

/// The 404 of a bench file that cannot be read, with the reason in the body and on stderr: a link that points nowhere
/// (the folder it points into was cleaned away) looks like any other missing title otherwise, and the player simply never
/// opens.
fn missing(dir: &std::path::Path, name: &str) -> Reply {
    let path = dir.join(name);
    let why = match std::fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_symlink() => format!(
            "{} is a dangling link to {}",
            path.display(),
            std::fs::read_link(&path).map_or_else(|_| "?".into(), |t| t.display().to_string())
        ),
        Ok(_) => format!("{} cannot be read", path.display()),
        Err(_) => format!("{} does not exist", path.display()),
    };
    eprintln!("fixture: bench file missing: {why}");
    Reply(404, "text/plain", why.into_bytes())
}

/// `SWIFTLY_FIXTURE_MANY_EPISODES=1`: season 1 of the bench series holds twelve episodes (a strip that has to scroll),
/// season 2 two, and a season 0 holds one special (`bm-ep15`, "Special 1"; real Jellyfin lists specials first).
/// The episodes 5 to 15 have no media of their own; their files are the first episode's with the id and the number
/// changed (the bench media script makes only four). `bm-ep13` is S1E11, `bm-ep14` is S1E12 (so S1E12 is followed by S2E1).
fn many_episodes() -> bool {
    std::env::var_os("SWIFTLY_FIXTURE_MANY_EPISODES").is_some()
}

/// `SWIFTLY_FIXTURE_EPISODE_CHAPTERS=1`: every bench episode carries three chapters (a bar split in pieces, the player
/// panel's "Folgen | Kapitel" tabs). Off by default: the bench media script writes none and the plain runs measure a bar
/// without chapters. A run that changes episodes (the menus scenario starts episode 2 and 3) needs them on every episode.
fn episode_chapters() -> bool {
    std::env::var_os("SWIFTLY_FIXTURE_EPISODE_CHAPTERS").is_some()
}

fn with_chapters(id: &str, json: String, on: bool) -> String {
    if !on || !id.starts_with("bm-ep") || json.contains("\"Chapters\"") {
        return json;
    }
    json.replacen(
        r#""Type": "Episode","#,
        r#""Type": "Episode", "Chapters": [{"Name": "Anfang", "StartPositionTicks": 0}, {"Name": "Mitte", "StartPositionTicks": 30000000}, {"Name": "Ende", "StartPositionTicks": 80000000}],"#,
        1,
    )
}

/// The id of the season-0 special of the many-episodes series.
const SPECIAL_EP: u32 = 15;

fn extra_episode_file(dir: &std::path::Path, name: &str, many: bool) -> Option<Vec<u8>> {
    let rest = name.strip_prefix("bm-ep")?;
    let (digits, ext) = rest.split_once('.')?;
    let n: u32 = digits.parse().ok()?;
    if !many || !(5..=15).contains(&n) {
        return None;
    }
    let bytes = std::fs::read(dir.join(format!("bm-ep1.{ext}"))).ok()?;
    if !ext.ends_with("json") {
        return Some(bytes);
    }
    let text = String::from_utf8(bytes)
        .ok()?
        .replace("bm-ep1", &format!("bm-ep{n}"));
    if n == SPECIAL_EP {
        // The special: season 0, number 1.
        let text = text
            .replace("Bench Episode 1", "Special 1")
            .replace(r#""SeasonId": "bm-s1""#, r#""SeasonId": "bm-s0""#)
            .replace(r#""ParentIndexNumber": 1"#, r#""ParentIndexNumber": 0"#);
        return Some(text.into_bytes());
    }
    let number = n - 2;
    let text = text
        .replace("Bench Episode 1", &format!("Bench Episode {n}"))
        .replace(
            r#""IndexNumber": 1"#,
            &format!(r#""IndexNumber": {number}"#),
        );
    Some(text.into_bytes())
}

/// The integer after `"<key>":` in an item's JSON text (the fixture has no JSON parser; the media script writes plain
/// numbers).
fn number_of(text: &str, key: &str) -> Option<i64> {
    let rest = text[text.find(&format!("\"{key}\""))? + key.len() + 2..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// The season number in `"SeasonId": "bm-sN"`.
fn season_of_id(text: &str) -> Option<i64> {
    let rest = &text[text.find("\"SeasonId\"")? + 10..];
    let at = rest.find("bm-s")? + 4;
    let digits: String = rest[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// The bench series' episode ids in (season, number) order, read from the items the server serves, so a list never
/// contradicts an item (a media folder that already holds `bm-ep5` as S2E3 keeps it in season 2). `season` is the
/// `seasonId` of the request (`bm-s1`, `bm-s2`); other values list nothing.
fn episode_ids(
    item: &dyn Fn(&str) -> Option<String>,
    many: bool,
    season: Option<&str>,
) -> Vec<String> {
    let wanted = match season {
        None => None,
        Some(s) => match s.strip_prefix("bm-s").and_then(|n| n.parse::<i64>().ok()) {
            Some(n) => Some(n),
            None => return Vec::new(),
        },
    };
    let last = if many { SPECIAL_EP } else { 4 };
    let mut found: Vec<((i64, i64, u32), String)> = (1..=last)
        .filter_map(|n| {
            let id = format!("bm-ep{n}");
            let text = item(&id)?;
            let of_season = number_of(&text, "ParentIndexNumber")
                .or_else(|| season_of_id(&text))
                .unwrap_or(1);
            let number = number_of(&text, "IndexNumber").unwrap_or(0);
            wanted
                .is_none_or(|w| w == of_season)
                .then_some(((of_season, number, n), id))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, id)| id).collect()
}

/// An episode of the bench series carries a still, like every episode a real server holds (the bench media script
/// writes none).
fn with_still(id: &str, json: String) -> String {
    if !id.starts_with("bm-ep") || json.contains("\"ImageTags\"") {
        return json;
    }
    json.replacen(
        r#""Type": "Episode","#,
        &format!(r#""Type": "Episode", "ImageTags": {{"Primary": "p{id}"}},"#),
        1,
    )
}

/// With many episodes the strip needs cards in every state: episode 5 is watched, 7 is 40 % in and 8 is 75 % in (the
/// episodes 1 and 2 stay as the bench media script wrote them, so the plain bench runs do not change).
fn with_progress(id: &str, json: String, many: bool) -> String {
    const UNSEEN: &str = r#""UserData": {"PlaybackPositionTicks": 0, "Played": false}"#;
    let (share, played) = match id {
        "bm-ep5" => (0.0, true),
        "bm-ep7" => (0.4, false),
        "bm-ep8" => (0.75, false),
        _ => return json,
    };
    let run: Option<f64> = json
        .split(r#""RunTimeTicks": "#)
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|digits| digits.parse().ok());
    let Some(run) = run.filter(|_| many && json.contains(UNSEEN)) else {
        return json;
    };
    // A tick count stays far below 2^53, so the float is exact.
    let position = (run * share).round() as u64;
    json.replacen(
        UNSEEN,
        // A real server sends the share too (`PlayedPercentage`); the app's progress bar reads it.
        &format!(
            r#""UserData": {{"PlaybackPositionTicks": {position}, "PlayedPercentage": {:.1}, "Played": {played}}}"#,
            share * 100.0
        ),
        1,
    )
}

/// The subtitle a client asks for. Like the real server, an ASS / SSA track asked for as `.srt` (the app does that when
/// "keep the file's style" is off) comes back as its own text converted to SRT (`<id>.sub<index>.srt`, made by the
/// media script), not as the plain SRT track of another stream.
fn subtitle_file(dir: &std::path::Path, id: &str, index: &str, ext: &str) -> Option<Vec<u8>> {
    if ext == "srt"
        && let Some(converted) = read(dir, &format!("{id}.sub{index}.srt"))
    {
        return Some(converted);
    }
    read(dir, &format!("cues.{ext}"))
}

fn kind_of(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or("") {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "ts" => "video/mp2t",
        "avi" => "video/x-msvideo",
        "srt" => "application/x-subrip",
        "ass" | "ssa" => "text/x-ssa",
        "vtt" => "text/vtt",
        _ => "application/octet-stream",
    }
}

fn json(body: Vec<u8>) -> Reply {
    Reply(200, "application/json", body)
}

fn series_item(dir: &std::path::Path) -> Option<String> {
    let _ = dir;
    Some(r#"{"Id":"bm-series","Name":"Bench Series","Type":"Series","ChildCount":2,"UserData":{"UnplayedItemCount":4,"Played":false}}"#.into())
}

fn season_item(n: u32, name: &str) -> String {
    format!(
        r#"{{"Id":"bm-s{n}","Name":"{name}","Type":"Season","IndexNumber":{n},"SeriesId":"bm-series","SeriesName":"Bench Series","ChildCount":2}}"#
    )
}

/// The answer for a `bm-*` request, or `None` (the caller goes on with the older routes).
pub(crate) fn answer(path: &str, query: &str) -> Option<Reply> {
    answer_in(&dir()?, path, query)
}

fn answer_in(dir: &std::path::Path, path: &str, query: &str) -> Option<Reply> {
    let dir = dir.to_path_buf();
    let param = |k: &str| {
        query.split('&').find_map(|p| {
            p.split_once('=')
                .filter(|(n, _)| *n == k)
                .map(|(_, v)| v.to_owned())
        })
    };
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let list = |items: Vec<String>| {
        let n = items.len();
        json(
            format!(
                r#"{{"Items":[{}],"TotalRecordCount":{n},"StartIndex":0}}"#,
                items.join(",")
            )
            .into_bytes(),
        )
    };
    let item = |id: &str| {
        read(&dir, &format!("{id}.item.json"))
            .map(|b| with_still(id, String::from_utf8_lossy(&b).into_owned()))
            .map(|json| with_progress(id, json, many_episodes()))
            .map(|json| with_chapters(id, json, episode_chapters()))
    };
    match parts.as_slice() {
        // Item detail: /Users/<u>/Items/<id> and /Items/<id>.
        [.., "Items", id] if id.starts_with("bm-") => {
            if *id == "bm-series" {
                return series_item(&dir).map(|s| json(s.into_bytes()));
            }
            Some(item(id).map_or_else(
                || missing(&dir, &format!("{id}.item.json")),
                |s| json(s.into_bytes()),
            ))
        }
        [.., "Items"] if param("ids").is_some_and(|ids| ids.starts_with("bm-")) => {
            let ids = param("ids").unwrap_or_default();
            Some(list(ids.split(',').filter_map(&item).collect()))
        }
        ["Items", id, "PlaybackInfo"] if id.starts_with("bm-") => Some(
            read(&dir, &format!("{id}.info.json"))
                .map_or_else(|| missing(&dir, &format!("{id}.info.json")), json),
        ),
        ["Shows", "bm-series", "Seasons"] => {
            let mut seasons = vec![season_item(1, "Staffel 1"), season_item(2, "Staffel 2")];
            if many_episodes() {
                // Like real Jellyfin: the specials season comes first.
                seasons.insert(0, season_item(0, "Specials"));
            }
            Some(list(seasons))
        }
        // Like a real server: with `seasonId` the episodes of that season, without it all of them, in season and
        // number order as the served items say (a file on disk keeps its own season and number).
        ["Shows", "bm-series", "Episodes"] => {
            let season = param("seasonId").or_else(|| param("SeasonId"));
            let ids = episode_ids(&|id| item(id), many_episodes(), season.as_deref());
            Some(list(ids.iter().filter_map(|i| item(i)).collect()))
        }
        ["Shows", "NextUp"] if param("seriesId").as_deref() == Some("bm-series") => {
            Some(list(item("bm-ep2").into_iter().collect()))
        }
        ["Videos", id, last]
            if id.starts_with("bm-") && (*last == "stream" || last.starts_with("stream.")) =>
        {
            let media = String::from_utf8(read(&dir, &format!("{id}.media"))?).ok()?;
            // A server remux down to one audio track (the built download): a file written to a pipe, no duration in its header.
            let single = param("audioStreamIndex")
                .or_else(|| param("AudioStreamIndex"))
                .filter(|_| last.contains(".mkv") && param("static").as_deref() == Some("false"));
            let file = single
                .map(|n| format!("{id}.a{n}.mkv"))
                .filter(|f| dir.join(f).is_file())
                .unwrap_or(media);
            let kind = kind_of(&file);
            Some(read(&dir, &file).map_or_else(
                || Reply(404, "text/plain", Vec::new()),
                |b| Reply(200, kind, b),
            ))
        }
        ["Items", id, "Download"] | ["Items", id, "File"] if id.starts_with("bm-") => {
            let media = String::from_utf8(read(&dir, &format!("{id}.media"))?).ok()?;
            let kind = kind_of(&media);
            Some(read(&dir, &media).map_or_else(
                || Reply(404, "text/plain", Vec::new()),
                |b| Reply(200, kind, b),
            ))
        }
        ["Videos", id, _, "Subtitles", index, .., last] if id.starts_with("bm-") => {
            let ext = last.rsplit('.').next().unwrap_or("srt");
            let kind = kind_of(&format!("x.{ext}"));
            Some(subtitle_file(&dir, id, index, ext).map_or_else(
                || Reply(404, "text/plain", Vec::new()),
                |b| Reply(200, kind, b),
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{answer_in, subtitle_file};

    #[test]
    fn a_dangling_link_answers_404_and_names_the_link() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/fixture-media-dangling");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            dir.join("gone/bm-ep1.item.json"),
            dir.join("bm-ep1.item.json"),
        )
        .unwrap();
        let reply = answer_in(&dir, "/Items/bm-ep1", "userId=u1").expect("answered");
        assert_eq!(reply.0, 404);
        let why = String::from_utf8(reply.2).unwrap();
        #[cfg(unix)]
        assert!(
            why.contains("dangling link") && why.contains("gone/bm-ep1.item.json"),
            "{why}"
        );
        let none = answer_in(&dir, "/Items/bm-ep9", "userId=u1").expect("answered");
        assert!(
            String::from_utf8(none.2)
                .unwrap()
                .contains("does not exist")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_bench_series_has_two_seasons_with_two_episodes_each() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/fixture-media-seasons");
        std::fs::create_dir_all(&dir).unwrap();
        for n in 1..=4 {
            let season = if n <= 2 { 1 } else { 2 };
            std::fs::write(
                dir.join(format!("bm-ep{n}.item.json")),
                format!(r#"{{"Id":"bm-ep{n}","Type":"Episode","SeasonId":"bm-s{season}"}}"#),
            )
            .unwrap();
        }
        let body = |path: &str, query: &str| {
            String::from_utf8(answer_in(&dir, path, query).expect("answered").2).unwrap()
        };
        let seasons = body("/Shows/bm-series/Seasons", "userId=u1");
        assert!(seasons.contains(r#""Id":"bm-s1""#) && seasons.contains(r#""Id":"bm-s2""#));
        let two = body("/Shows/bm-series/Episodes", "seasonId=bm-s2");
        assert!(two.contains("bm-ep3") && two.contains("bm-ep4") && !two.contains("bm-ep1"));
        let one = body("/Shows/bm-series/Episodes", "seasonId=bm-s1");
        assert!(one.contains("bm-ep1") && !one.contains("bm-ep3"));
        assert!(body("/Shows/bm-series/Episodes", "").contains("bm-ep4"));
        assert!(body("/Shows/bm-series/Episodes", "seasonId=nope").contains(r#""Items":[]"#));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn season_lists_follow_the_served_items_and_never_contradict_them() {
        use super::episode_ids;
        let ep = |id: &str, season: i64, number: i64| {
            format!(
                r#"{{"Id": "{id}", "SeasonId": "bm-s{season}", "ParentIndexNumber": {season}, "IndexNumber": {number}}}"#
            )
        };
        // The synthesized case: ids 5..12 are season 1 (the later ids exist in the file-based test below), numbers 3..10, no gap.
        let synth = |id: &str| {
            let n: i64 = id.strip_prefix("bm-ep")?.parse().ok()?;
            Some(match n {
                1 | 2 => ep(id, 1, n),
                3 | 4 => ep(id, 2, n - 2),
                5..=12 => ep(id, 1, n - 2),
                _ => return None,
            })
        };
        let one = episode_ids(&synth, true, Some("bm-s1"));
        assert_eq!(one.len(), 10, "{one:?}");
        for (i, id) in one.iter().enumerate() {
            let t = synth(id).unwrap();
            assert_eq!(super::number_of(&t, "ParentIndexNumber"), Some(1), "{id}");
            assert_eq!(
                super::number_of(&t, "IndexNumber"),
                Some(i as i64 + 1),
                "{id}"
            );
        }
        // A folder that already holds bm-ep5..8 as S2E3..6 keeps them in season 2, in order.
        let on_disk = |id: &str| match id {
            "bm-ep5" => Some(ep(id, 2, 3)),
            "bm-ep6" => Some(ep(id, 2, 4)),
            "bm-ep7" => Some(ep(id, 2, 5)),
            "bm-ep8" => Some(ep(id, 2, 6)),
            _ => synth(id),
        };
        let one = episode_ids(&on_disk, true, Some("bm-s1"));
        assert_eq!(
            one,
            [
                "bm-ep1", "bm-ep2", "bm-ep9", "bm-ep10", "bm-ep11", "bm-ep12"
            ]
        );
        let two = episode_ids(&on_disk, true, Some("bm-s2"));
        assert_eq!(
            two,
            ["bm-ep3", "bm-ep4", "bm-ep5", "bm-ep6", "bm-ep7", "bm-ep8"]
        );
        let all = episode_ids(&on_disk, true, None);
        assert_eq!(all.len(), 12);
        assert_eq!(&all[..2], ["bm-ep1", "bm-ep2"]);
        // A season-0 special is listed before season 1 and answers to `bm-s0`.
        let with_special = |id: &str| {
            if id == "bm-ep15" {
                Some(ep(id, 0, 1))
            } else {
                on_disk(id)
            }
        };
        let everything = episode_ids(&with_special, true, None);
        assert_eq!(everything[0], "bm-ep15", "{everything:?}");
        assert_eq!(episode_ids(&with_special, true, Some("bm-s0")), ["bm-ep15"]);
        assert!(episode_ids(&on_disk, true, Some("nope")).is_empty());
        assert_eq!(
            episode_ids(&on_disk, false, None),
            ["bm-ep1", "bm-ep2", "bm-ep3", "bm-ep4"]
        );
    }

    #[test]
    fn many_episodes_hold_a_season_zero_special_and_s1e12_before_s2e1() {
        use super::{episode_ids, extra_episode_file, number_of};
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/fixture-media-special");
        std::fs::create_dir_all(&dir).unwrap();
        let base = |n: i64, season: i64| {
            format!(
                r#"{{"Id": "bm-ep{n}", "Name": "Bench Episode {n}", "Type": "Episode", "SeasonId": "bm-s{season}", "ParentIndexNumber": {season}, "IndexNumber": {}}}"#,
                if n <= 2 { n } else { n - 2 }
            )
        };
        std::fs::write(dir.join("bm-ep1.item.json"), base(1, 1)).unwrap();
        std::fs::write(dir.join("bm-ep2.item.json"), base(2, 1)).unwrap();
        std::fs::write(dir.join("bm-ep3.item.json"), base(3, 2)).unwrap();
        std::fs::write(dir.join("bm-ep4.item.json"), base(4, 2)).unwrap();
        let item = |id: &str| {
            let name = format!("{id}.item.json");
            std::fs::read(dir.join(&name))
                .ok()
                .or_else(|| extra_episode_file(&dir, &name, true))
                .and_then(|b| String::from_utf8(b).ok())
        };
        let special = item("bm-ep15").expect("special");
        assert_eq!(
            number_of(&special, "ParentIndexNumber"),
            Some(0),
            "{special}"
        );
        assert_eq!(number_of(&special, "IndexNumber"), Some(1), "{special}");
        assert!(special.contains("Special 1") && special.contains(r#""SeasonId": "bm-s0""#));
        let last = item("bm-ep14").expect("S1E12");
        assert_eq!(number_of(&last, "ParentIndexNumber"), Some(1), "{last}");
        assert_eq!(number_of(&last, "IndexNumber"), Some(12), "{last}");
        let all = episode_ids(&item, true, None);
        assert_eq!(all.len(), 15, "{all:?}");
        // Specials first, then S1E1..E12 in number order, then S2.
        assert_eq!(all[0], "bm-ep15");
        assert_eq!(all[12], "bm-ep14", "{all:?}");
        assert_eq!(&all[13..], ["bm-ep3", "bm-ep4"]);
        assert_eq!(episode_ids(&item, true, Some("bm-s0")), ["bm-ep15"]);
        // Every name is unique.
        let mut names: Vec<String> = all
            .iter()
            .map(|id| {
                let t = item(id).unwrap();
                t.split(r#""Name": ""#)
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 15);
        // Off by default: no extra files.
        assert!(extra_episode_file(&dir, "bm-ep15.item.json", false).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bench_episodes_carry_a_still_and_many_episodes_make_extra_files() {
        use super::{extra_episode_file, with_chapters, with_progress, with_still};
        let one =
            r#"{"Id": "bm-ep1", "Name": "Bench Episode 1", "Type": "Episode", "IndexNumber": 1}"#;
        let tagged = with_still("bm-ep1", one.to_owned());
        assert!(
            tagged.contains(r#""ImageTags": {"Primary": "pbm-ep1"}"#),
            "{tagged}"
        );
        // Chapters only on request, only on episodes, and never twice.
        assert_eq!(with_chapters("bm-ep1", one.to_owned(), false), one);
        let chaptered = with_chapters("bm-ep2", one.to_owned(), true);
        assert!(
            chaptered.contains(r#""Chapters": [{"Name": "Anfang""#),
            "{chaptered}"
        );
        assert_eq!(with_chapters("bm-ep2", chaptered.clone(), true), chaptered);
        assert_eq!(with_chapters("bm-h264", one.to_owned(), true), one);
        // Not twice, and only episodes.
        assert_eq!(with_still("bm-ep1", tagged.clone()), tagged);
        assert_eq!(with_still("bm-h264", one.to_owned()), one);
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/fixture-media-many");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bm-ep1.item.json"), one).unwrap();
        // Off by default: no file for episode 7.
        assert!(extra_episode_file(&dir, "bm-ep7.item.json", false).is_none());
        let seven =
            String::from_utf8(extra_episode_file(&dir, "bm-ep7.item.json", true).unwrap()).unwrap();
        assert!(
            seven.contains(r#""Id": "bm-ep7""#)
                && seven.contains("Bench Episode 7")
                && seven.contains(r#""IndexNumber": 5"#),
            "{seven}"
        );
        assert!(extra_episode_file(&dir, "bm-ep16.item.json", true).is_none());
        // Progress and the watched mark only with many episodes, and only on the named ones.
        let unseen = r#"{"Id": "bm-ep7", "RunTimeTicks": 100000000, "UserData": {"PlaybackPositionTicks": 0, "Played": false}}"#;
        let part = with_progress("bm-ep7", unseen.to_owned(), true);
        assert!(
            part.contains(r#""PlaybackPositionTicks": 40000000, "PlayedPercentage": 40.0"#),
            "{part}"
        );
        let seen = with_progress("bm-ep5", unseen.to_owned(), true);
        assert!(seen.contains(r#""Played": true"#), "{seen}");
        assert_eq!(with_progress("bm-ep7", unseen.to_owned(), false), unseen);
        assert_eq!(with_progress("bm-ep6", unseen.to_owned(), true), unseen);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_ass_track_asked_for_as_srt_comes_back_as_its_own_text() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/fixture-media-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cues.srt"), "plain srt").unwrap();
        std::fs::write(dir.join("cues.ass"), "plain ass").unwrap();
        std::fs::write(dir.join("bm-x.sub3.srt"), "ass as srt").unwrap();
        assert_eq!(
            subtitle_file(&dir, "bm-x", "3", "srt").unwrap(),
            b"ass as srt"
        );
        assert_eq!(
            subtitle_file(&dir, "bm-x", "2", "srt").unwrap(),
            b"plain srt"
        );
        assert_eq!(
            subtitle_file(&dir, "bm-x", "3", "ass").unwrap(),
            b"plain ass"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
