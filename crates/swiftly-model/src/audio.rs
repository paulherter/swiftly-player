//! The sound of a track: what the server says about its audio stream (`MediaSources`, `MediaStreams`), as one small value.
//! Port of `Tonformat` and the lossless rule of `Abspielregel.swift` of the old music app.

use crate::item::Item;

/// Container, codec and numbers of the audio stream of a track. Every part is optional: a server that does not know a
/// number leaves it out, and a player then tries the file directly instead of guessing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioFormat {
    /// Container of the file (`flac`, `mp3`, `m4a`).
    pub container: Option<String>,
    /// Codec of the audio stream (`flac`, `aac`, `opus`).
    pub codec: Option<String>,
    /// Bits per sample, for lossless files.
    pub bit_depth: Option<i64>,
    /// Samples per second in hertz.
    pub sample_rate: Option<i64>,
    /// Bitrate in bits per second: the stream's, else the file's.
    pub bit_rate: Option<i64>,
    /// Audio channels.
    pub channels: Option<i64>,
}

impl AudioFormat {
    /// Whether the codec (else the container) is lossless: the rule of `Abspielregel.istVerlustfrei`.
    pub fn is_lossless(&self) -> bool {
        let codec = self.codec.as_deref().unwrap_or("").to_ascii_lowercase();
        let container = self.container.as_deref().unwrap_or("").to_ascii_lowercase();
        if matches!(
            codec.as_str(),
            "flac" | "alac" | "ape" | "wavpack" | "wv" | "tta" | "dsd" | "dsf" | "dff"
        ) || codec.starts_with("pcm")
        {
            return true;
        }
        codec.is_empty()
            && matches!(
                container.as_str(),
                "flac" | "wav" | "wave" | "aif" | "aiff" | "aifc" | "ape" | "wv" | "dsf" | "dff"
            )
    }

    /// Bitrate in kbit/s, rounded; `None` for zero or unknown.
    pub fn kilobits(&self) -> Option<i64> {
        self.bit_rate.filter(|b| *b > 0).map(|b| (b + 500) / 1000)
    }
}

impl Item {
    /// The audio format of a track from its first file version: the first `Audio` stream of the first `MediaSource`, the
    /// file's container and bitrate where the stream has none. A list entry without `MediaSources` still gives its own
    /// `Container`. `None` when the server told nothing at all.
    pub fn audio_format(&self) -> Option<AudioFormat> {
        let source = self.media_sources.as_ref().and_then(|s| s.first());
        let stream = source.and_then(|s| {
            s.media_streams.iter().flatten().find(|m| {
                m.type_
                    .as_deref()
                    // l10n:keep (Jellyfin stream type word (protocol vocabulary))
                    .is_some_and(|t| t.eq_ignore_ascii_case("Audio"))
            })
        });
        let format = AudioFormat {
            container: source
                .and_then(|s| s.container.clone())
                .or_else(|| self.container.clone()),
            codec: stream.and_then(|m| m.codec.clone()),
            bit_depth: stream.and_then(|m| m.bit_depth),
            sample_rate: stream.and_then(|m| m.sample_rate),
            bit_rate: stream
                .and_then(|m| m.bit_rate)
                .or_else(|| source.and_then(|s| s.bitrate)),
            channels: stream.and_then(|m| m.channels),
        };
        (format != AudioFormat::default()).then_some(format)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(json: &str) -> Item {
        serde_json::from_str(json).expect("track")
    }

    #[test]
    fn music_fields_and_format_of_a_flac_track() {
        let t = track(
            r#"{"Id":"t1","Name":"Song","Type":"Audio","Album":"Record","AlbumId":"a1","AlbumArtist":"Band",
            "AlbumArtists":[{"Name":"Band","Id":"ar1"}],"Artists":["Band","Guest"],
            "ArtistItems":[{"Name":"Band","Id":"ar1"},{"Name":"Guest","Id":"ar2"}],
            "IndexNumber":3,"ParentIndexNumber":2,"ProductionYear":2019,"NormalizationGain":-7.25,
            "PlaylistItemId":"p9","HasLyrics":true,"RunTimeTicks":2450000000,
            "MediaSources":[{"Id":"t1","Container":"flac","Bitrate":1411200,
              "MediaStreams":[{"Type":"Audio","Codec":"flac","BitDepth":24,"SampleRate":96000,"Channels":2,"BitRate":1411200}]}]}"#,
        );
        assert_eq!(t.album.as_deref(), Some("Record"));
        assert_eq!(t.album_id.as_deref(), Some("a1"));
        assert_eq!(t.album_artist.as_deref(), Some("Band"));
        assert_eq!(t.album_artists.as_ref().map(Vec::len), Some(1));
        assert_eq!(
            t.artists.as_deref(),
            Some(&["Band".to_owned(), "Guest".to_owned()][..])
        );
        assert_eq!(
            t.artist_items.as_ref().and_then(|a| a[1].id.as_deref()),
            Some("ar2")
        );
        assert_eq!((t.index_number, t.parent_index_number), (Some(3), Some(2)));
        assert_eq!(t.production_year, Some(2019));
        assert_eq!(t.normalization_gain, Some(-7.25));
        assert_eq!(t.playlist_item_id.as_deref(), Some("p9"));
        assert_eq!(t.has_lyrics, Some(true));
        let f = t.audio_format().expect("format");
        assert_eq!(f.container.as_deref(), Some("flac"));
        assert_eq!(f.codec.as_deref(), Some("flac"));
        assert_eq!(
            (f.bit_depth, f.sample_rate, f.channels),
            (Some(24), Some(96_000), Some(2))
        );
        assert_eq!(f.kilobits(), Some(1411));
        assert!(f.is_lossless());
    }

    #[test]
    fn a_bad_music_field_empties_only_that_field() {
        let t = track(
            r#"{"Id":"t1","Name":"Song","Type":"Audio","Album":7,"AlbumId":null,"AlbumArtists":"x",
            "Artists":["A",5],"ArtistItems":[{"Id":"1","Name":"A"},"junk"],"NormalizationGain":"loud",
            "PlaylistItemId":{"a":1},"HasLyrics":"yes","SongCount":1.5,
            "MediaSources":[{"Bitrate":"fast","MediaStreams":[{"Type":"Audio","Codec":"mp3","BitRate":[1],"SampleRate":"44100"}]}]}"#,
        );
        assert_eq!(t.id, "t1");
        assert_eq!(t.album, None);
        assert_eq!(t.album_artists, None);
        assert_eq!(t.artists, Some(vec!["A".to_owned()]));
        assert_eq!(t.artist_items.as_ref().map(Vec::len), Some(1));
        assert_eq!(t.normalization_gain, None);
        assert_eq!(t.playlist_item_id, None);
        assert_eq!(t.has_lyrics, None);
        assert_eq!(t.song_count, None);
        let f = t.audio_format().expect("format");
        assert_eq!(f.codec.as_deref(), Some("mp3"));
        assert_eq!((f.bit_rate, f.sample_rate), (None, None));
        assert!(!f.is_lossless());
    }

    #[test]
    fn format_falls_back_to_the_list_entry_and_to_the_file_bitrate() {
        let t = track(r#"{"Id":"t","Name":"n","Container":"ogg"}"#);
        let f = t.audio_format().expect("container only");
        assert_eq!(f.container.as_deref(), Some("ogg"));
        assert_eq!(f.codec, None);
        let t = track(
            r#"{"Id":"t","Name":"n","MediaSources":[{"Container":"mp3","Bitrate":320000,"MediaStreams":[{"Type":"Video"},{"Type":"Audio","Codec":"mp3"}]}]}"#,
        );
        assert_eq!(t.audio_format().expect("format").bit_rate, Some(320_000));
        assert_eq!(track(r#"{"Id":"t","Name":"n"}"#).audio_format(), None);
    }

    #[test]
    fn lossless_rule_matches_the_old_app() {
        let f = |c: &str, k: &str| AudioFormat {
            codec: (!c.is_empty()).then(|| c.to_owned()),
            container: (!k.is_empty()).then(|| k.to_owned()),
            ..AudioFormat::default()
        };
        assert!(f("pcm_s24le", "wav").is_lossless());
        assert!(f("alac", "m4a").is_lossless());
        assert!(f("", "aiff").is_lossless());
        assert!(!f("aac", "m4a").is_lossless());
        assert!(!f("", "mp3").is_lossless());
        assert!(!f("opus", "ogg").is_lossless());
    }
}
