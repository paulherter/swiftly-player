//! The multi-track film of `cargo xtask fixture-server`: "Mehrspur-Film" (`g2`), a real 4 s MKV with two audio tracks
//! (English 440 Hz, German 880 Hz) and one embedded SRT, plus an external German SRT next to it. Like a Jellyfin server
//! counts them, the stream indexes run video 0, audio 1 and 2, embedded subtitle 3, external subtitle 4: the external
//! file comes after the embedded one, so a player that numbers its own tracks differently shows the shift.
//!
//! Beside it "Vielspur-Film" (`g3`), a real 6 s MKV with four sound tracks in four codecs (AC-3 French, E-AC-3 English,
//! AAC German, DTS Spanish; each its own pitch): the title for the audio menu of a device that cannot decode every codec;
//! and "Dolby-Film" (`g4`), a real 6 s MKV whose only sound track is AC-3. "Mitte-Film" (`g6`), a real 12 s MKV with AC-3
//! 5.1, has its voice in the centre channel only.
//!
//! Reachable by id (`g2` to `g6`) and by a search for the name; in no list, so every older answer stays byte identical.

use crate::fixture_server::Reply;

pub(crate) const ID: &str = "g2";
pub(crate) const NAME: &str = "Mehrspur-Film";
const SOURCE: &str = "src-g2";
const MKV: &[u8] = include_bytes!("../assets/fixture-multitrack.mkv");
const TICKS: i64 = 40_000_000;

/// A real MKV served under one title, without any list entry (like `g2`): the sound-track fixtures of the audio menu runs.
struct SoundTitle {
    id: &'static str,
    name: &'static str,
    source: &'static str,
    mkv: &'static [u8],
    ticks: i64,
    overview: &'static str,
    /// The `MediaStreams` array.
    streams: &'static str,
}

const MANY: SoundTitle = SoundTitle {
    id: "g3",
    name: "Vielspur-Film",
    source: "src-g3",
    mkv: include_bytes!("../assets/fixture-multiaudio.mkv"),
    ticks: 60_000_000,
    overview: "Vier Tonspuren in vier Codecs (AC-3, E-AC-3, AAC, DTS). Zum Wählen von Hand.",
    streams: r#"[{"Type":"Video","Codec":"h264","Index":0,"Width":320,"Height":180},{"Type":"Audio","Codec":"ac3","Channels":2,"Index":1,"Language":"fra","DisplayTitle":"Francais (AC-3)","IsDefault":true},{"Type":"Audio","Codec":"eac3","Channels":2,"Index":2,"Language":"eng","DisplayTitle":"English (E-AC-3)"},{"Type":"Audio","Codec":"aac","Channels":2,"Index":3,"Language":"deu","DisplayTitle":"Deutsch (AAC)"},{"Type":"Audio","Codec":"dts","Channels":2,"Index":4,"Language":"spa","DisplayTitle":"Espanol (DTS)"}]"#,
};

const AC3_ONLY: SoundTitle = SoundTitle {
    id: "g4",
    name: "Dolby-Film",
    source: "src-g4",
    mkv: include_bytes!("../assets/fixture-ac3only.mkv"),
    ticks: 60_000_000,
    overview: "Ein MKV mit genau einer Tonspur, AC-3 (Dolby Digital). Zum Wählen von Hand.",
    streams: r#"[{"Type":"Video","Codec":"h264","Index":0,"Width":320,"Height":180},{"Type":"Audio","Codec":"ac3","Channels":2,"Index":1,"Language":"fra","DisplayTitle":"Francais (AC-3)","IsDefault":true}]"#,
};

/// "Untertitel-Film" (`g5`): a real 120 s MKV with one AAC track and an embedded SRT (`E<n> t=<start s>`), plus an external SRT
/// (`X<n> t=<start s>`); both have a 2.5 s cue every 5 s, each cue names its own start, so a shown cue tells how far the
/// subtitle clock is from the playback position (seek / sync runs).
const SUBS: SoundTitle = SoundTitle {
    id: "g5",
    name: "Untertitel-Film",
    source: "src-g5",
    mkv: include_bytes!("../assets/fixture-subs.mkv"),
    ticks: 1_200_000_000,
    overview: "Ein MKV, 120 Sekunden, ein SRT eingebettet und eines extern, alle 5 Sekunden ein Satz mit seiner Startzeit. Zum Prüfen des Gleichlaufs.",
    streams: r#"[{"Type":"Video","Codec":"h264","Index":0,"Width":320,"Height":180},{"Type":"Audio","Codec":"aac","Channels":1,"Index":1,"Language":"eng","DisplayTitle":"English (AAC)","IsDefault":true},{"Type":"Subtitle","Codec":"subrip","Index":2,"Language":"eng","DisplayTitle":"English (eingebettet)","IsExternal":false,"IsTextSubtitleStream":true,"DeliveryMethod":"Embed"},{"Type":"Subtitle","Codec":"srt","Index":3,"Language":"deu","DisplayTitle":"Deutsch (extern)","IsExternal":true,"IsTextSubtitleStream":true,"SupportsExternalStream":true,"DeliveryMethod":"External","DeliveryUrl":"/Videos/g5/src-g5/Subtitles/3/0/Stream.srt"}]"#,
};

/// "Mitte-Film" (`g6`): the stand-in for the voice is a 1 kHz tone, half a second on and half a second off, in the centre
/// channel alone; the other channels carry a low, steady hum. Without the tone the mix to two speakers lost the centre.
const CENTRE: SoundTitle = SoundTitle {
    id: "g6",
    name: "Mitte-Film",
    source: "src-g6",
    mkv: include_bytes!("../assets/fixture-center51.mkv"),
    ticks: 120_000_000,
    overview: "Ein MKV mit 5.1-Ton. Die Stimme, hier ein Piepton jede Sekunde, liegt nur in der Mitte, sonst brummt es leise.",
    streams: r#"[{"Type":"Video","Codec":"h264","Index":0,"Width":320,"Height":180},{"Type":"Audio","Codec":"ac3","Channels":6,"ChannelLayout":"5.1","Index":1,"Language":"deu","DisplayTitle":"Deutsch 5.1 (AC-3)","IsDefault":true}]"#,
};

/// The external SRT of `g5`: cue `n` runs `5n` .. `5n + 2.5` s and reads `X<n> t=<5n>`.
fn subs_srt() -> Vec<u8> {
    let ts = |ms: u32| {
        format!(
            "{:02}:{:02}:{:02},{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    };
    (0..24u32)
        .map(|n| {
            format!(
                "{}\n{} --> {}\nX{n} t={}\n\n",
                n + 1,
                ts(5000 * n),
                ts(5000 * n + 2500),
                5 * n
            )
        })
        .collect::<String>()
        .into_bytes()
}

const SOUND_TITLES: [&SoundTitle; 4] = [&MANY, &AC3_ONLY, &SUBS, &CENTRE];

impl SoundTitle {
    fn sources(&self) -> String {
        format!(
            r#"[{{"Id":"{}","Name":"Tonspuren","Container":"mkv","Size":{},"SupportsDirectPlay":true,"SupportsDirectStream":true,"RunTimeTicks":{},"MediaStreams":{}}}]"#,
            self.source,
            self.mkv.len(),
            self.ticks,
            self.streams
        )
    }

    /// The item as `Items/<id>` answers it.
    fn movie(&self) -> String {
        format!(
            r#"{{"Id":"{}","Name":"{}","Type":"Movie","ProductionYear":2024,"RunTimeTicks":{},"Overview":"{}","Genres":["Drama"],"ImageTags":{{"Primary":"p{}"}},"BackdropImageTags":["b{}"],"MediaSources":{},"UserData":{{"Played":false}}}}"#,
            self.id,
            self.name,
            self.ticks,
            self.overview,
            self.id,
            self.id,
            self.sources()
        )
    }
}

/// The item as `Items/<id>` answers it, for the id of one of the sound-track titles.
pub(crate) fn sound_title(id: &str) -> Option<String> {
    SOUND_TITLES.iter().find(|t| t.id == id).map(|t| t.movie())
}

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

/// The titles a search term finds (as typed, at least three letters: the start of a name).
pub(crate) fn search(term: &str) -> Vec<String> {
    let mut found = Vec::new();
    if matches_search(term) {
        found.push(movie());
    }
    let term = term.trim().to_lowercase();
    if term.chars().count() >= 3 {
        for t in SOUND_TITLES {
            if t.name.to_lowercase().starts_with(&term) {
                found.push(t.movie());
            }
        }
    }
    found
}

/// The routes of the title; `None` for every other path.
pub(crate) fn answer(path: &str) -> Option<Reply> {
    if path == "/Items/g2/PlaybackInfo" {
        return Some(Reply(200, "application/json", playback_info().into_bytes()));
    }
    for t in SOUND_TITLES {
        if path == format!("/Items/{}/PlaybackInfo", t.id) {
            let body = format!(
                r#"{{"MediaSources":{},"PlaySessionId":"fx-session"}}"#,
                t.sources()
            );
            return Some(Reply(200, "application/json", body.into_bytes()));
        }
        if path.starts_with(&format!("/Videos/{}/", t.id))
            && (path.ends_with("/stream") || path.contains("/stream."))
        {
            return Some(Reply(200, "video/x-matroska", t.mkv.to_vec()));
        }
    }
    if path.starts_with("/Videos/g5/") && path.contains("/Subtitles/") {
        return Some(Reply(200, "application/x-subrip", subs_srt()));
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
