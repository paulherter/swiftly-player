#![no_main]
//! `subtitle_cues::decode_text` on raw bytes (UTF-8, BOM, UTF-16, Latin-1, garbage): never panics, and the umlaut
//! text built from the same bytes survives every encoding it is stored in.
use libfuzzer_sys::fuzz_target;
use swiftly_playback::subtitle_cues::decode_text;

const UMLAUTS: &str = "äöüÄÖÜß Größe Straße";

fuzz_target!(|data: &[u8]| {
    // A String is valid UTF-8 by type; the call must simply return.
    let text = decode_text(data);
    assert!(std::str::from_utf8(text.as_bytes()).is_ok());
    // Round trip: the fuzzed bytes as a prefix, umlauts after a newline, in each encoding.
    let latin1: Vec<u8> = UMLAUTS.chars().map(|c| c as u8).collect();
    let mut a = b"\n".to_vec();
    a.extend_from_slice(&latin1);
    if std::str::from_utf8(data).is_err() && !data.starts_with(&[0xEF, 0xBB, 0xBF]) && !data.starts_with(&[0xFF, 0xFE]) && !data.starts_with(&[0xFE, 0xFF]) {
        let mut raw = data.to_vec();
        raw.extend_from_slice(&a);
        assert!(decode_text(&raw).ends_with(UMLAUTS));
    }
    assert_eq!(decode_text(UMLAUTS.as_bytes()), UMLAUTS);
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(UMLAUTS.as_bytes());
    assert_eq!(decode_text(&bom), UMLAUTS);
});
