//! The multi-track film of `cargo xtask fixture-server`: "Mehrspur-Film" (`g2`), a real 4 s MKV with two audio tracks
//! (English 440 Hz, German 880 Hz) and one embedded SRT, plus an external German SRT next to it. Like a Jellyfin server
//! counts them, the stream indexes run video 0, audio 1 and 2, embedded subtitle 3, external subtitle 4: the external
//! file comes after the embedded one, so a player that numbers its own tracks differently shows the shift.
//!
//! Reachable by id (`g2`) and by a search for its name; in no list, so every older answer stays byte identical.

use crate::fixture_server::Reply;

pub(crate) const ID: &str = "g2";
pub(crate) const NAME: &str = "Mehrspur-Film";
const SOURCE: &str = "src-g2";
const MKV: &[u8] = include_bytes!("../assets/fixture-multitrack.mkv");
const TICKS: i64 = 40_000_000;

fn streams() -> String {
    format!(
        r#"[{{"Type":"Video","Codec":"h264","Index":0,"Width":320,"Height":180}},{{"Type":"Audio","Codec":"aac","Channels":1,"Index":1,"Language":"eng","DisplayTitle":"English (440 Hz Ton)","IsDefault":true}},{{"Type":"Audio","Codec":"aac","Channels":1,"Index":2,"Language":"deu","DisplayTitle":"Deutsch (880 Hz Ton)"}},{{"Type":"Subtitle","Codec":"subrip","Index":3,"Language":"eng","DisplayTitle":"English (eingebettet)","IsExternal":false,"IsTextSubtitleStream":true,"DeliveryMethod":"Embed"}},{{"Type":"Subtitle","Codec":"srt","Index":4,"Language":"deu","DisplayTitle":"Deutsch (extern)","IsExternal":true,"IsTextSubtitleStream":true,"SupportsExternalStream":true,"DeliveryMethod":"External","DeliveryUrl":"/Videos/{ID}/{SOURCE}/Subtitles/4/0/Stream.srt"}}]"#
    )
}

fn sources() -> String {
    format!(
        r#"[{{"Id":"{SOURCE}","Name":"Mehrspur","Container":"mkv","Size":{},"SupportsDirectPlay":true,"SupportsDirectStream":true,"RunTimeTicks":{TICKS},"MediaStreams":{}}}]"#,
        MKV.len(),
        streams()
    )
}

/// The item as `Items/g2` answers it.
pub(crate) fn movie() -> String {
    format!(
        r#"{{"Id":"{ID}","Name":"{NAME}","Type":"Movie","ProductionYear":2024,"RunTimeTicks":{TICKS},"Overview":"Zwei Tonspuren, ein eingebetteter und ein externer Untertitel. Zum Wählen von Hand.","Genres":["Drama"],"ImageTags":{{"Primary":"pg2"}},"BackdropImageTags":["bg2"],"MediaSources":{},"UserData":{{"Played":false}}}}"#,
        sources()
    )
}

pub(crate) fn playback_info() -> String {
    format!(
        r#"{{"MediaSources":{},"PlaySessionId":"fx-session"}}"#,
        sources()
    )
}

/// Whether a search term (as typed, at least three letters) is the start of the title.
pub(crate) fn matches_search(term: &str) -> bool {
    let term = term.trim().to_lowercase();
    term.chars().count() >= 3 && NAME.to_lowercase().starts_with(&term)
}

/// The routes of the title; `None` for every other path.
pub(crate) fn answer(path: &str) -> Option<Reply> {
    if path == "/Items/g2/PlaybackInfo" {
        return Some(Reply(200, "application/json", playback_info().into_bytes()));
    }
    if path.starts_with("/Videos/g2/") && path.contains("/Subtitles/") {
        let srt = b"1\n00:00:00,500 --> 00:00:02,500\nExtern: Untertitel aus der .srt-Datei\n\n2\n00:00:02,500 --> 00:00:03,900\nExternal subtitle file\n";
        return Some(Reply(200, "application/x-subrip", srt.to_vec()));
    }
    if path.starts_with("/Videos/g2/") && (path.ends_with("/stream") || path.contains("/stream.")) {
        return Some(Reply(200, "video/x-matroska", MKV.to_vec()));
    }
    None
}
