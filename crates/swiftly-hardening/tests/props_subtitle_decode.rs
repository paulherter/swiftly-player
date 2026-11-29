//! `decode_text` (subtitle files as UTF-8): never panics on any bytes, and umlauts survive every encoding a
//! subtitle file is stored in (u5-3: a Latin-1 SRT lost them to U+FFFD). The same property runs under cargo-fuzz
//! (`fuzz/fuzz_targets/subtitle_decode.rs`).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use proptest::prelude::*;
use swiftly_playback::subtitle_cues::decode_text;

fn umlaut_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            Just('ä'),
            Just('ö'),
            Just('ü'),
            Just('Ä'),
            Just('Ö'),
            Just('Ü'),
            Just('ß'),
            Just('é'),
            "[a-z ]".prop_map(|s| s.chars().next().unwrap_or('a'))
        ],
        0..60,
    )
    .prop_map(|v| v.into_iter().collect())
}

proptest! {
    #[test]
    fn any_bytes_decode_without_panic(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let text = decode_text(&bytes);
        prop_assert!(std::str::from_utf8(text.as_bytes()).is_ok());
    }

    #[test]
    fn umlauts_survive_every_encoding(s in umlaut_text()) {
        prop_assert_eq!(decode_text(s.as_bytes()), s.clone());
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice(s.as_bytes());
        prop_assert_eq!(decode_text(&bom), s.clone());
        let mut le = vec![0xFF, 0xFE];
        le.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        prop_assert_eq!(decode_text(&le), s.clone());
        let mut be = vec![0xFE, 0xFF];
        be.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
        prop_assert_eq!(decode_text(&be), s.clone());
        // Latin-1: a lone high byte makes it invalid UTF-8, so it is read as Windows-1252.
        let latin1: Vec<u8> = s.chars().map(|c| c as u8).collect();
        prop_assert_eq!(decode_text(&latin1), s);
    }
}
