//! The box opacity of the subtitle look (`boxOpacity` in the synced `utAussehen` JSON): an old stored look without the
//! field reads with the box it always had, a value outside the three steps falls back to that step, and the value
//! survives the trip through the profile sync (device store -> server text -> other device's store).

use std::collections::BTreeMap;

use swiftly_settings::sync::{
    DisplayPreferencesCopy, Kind, SyncValue, apply_to_store, collect, fields_for, read_from_store,
    remote_from,
};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_support::SubtitleLook;
use swiftly_support::subtitle::{BoxOpacity, Colour, Position};

/// What a device stored before the field existed (the bytes the former encoder wrote).
const OLD: &[u8] = br#"{"background":true,"colour":"yellow","keepFileStyle":false,"outline":"thin","position":"raised","shadow":true,"size":"huge"}"#;

#[test]
fn an_old_look_without_box_opacity_reads_with_the_default_step() {
    let look = SubtitleLook::read(Some(OLD));
    assert_eq!(look.box_opacity, BoxOpacity::Medium);
    assert_eq!(
        BoxOpacity::Medium.alpha(),
        128,
        "black at 50 %, Apple's caption box"
    );
    // The rest of the old look is kept.
    assert!(look.background && look.shadow && !look.keep_file_style);
    assert_eq!(look.colour, Colour::Yellow);
    assert_eq!(look.position, Position::Raised);
    // Written again, the field appears with the default step.
    assert!(
        String::from_utf8(look.encoded())
            .unwrap()
            .contains(r#""boxOpacity":"medium""#)
    );
}

#[test]
fn a_value_outside_the_steps_falls_back_to_the_default_step() {
    for bad in [
        r#""max""#,
        r#""STRONG""#,
        r#""""#,
        "0",
        "0.5",
        "1",
        "300",
        "-1",
        "null",
        "true",
        "{}",
        "[]",
    ] {
        let json = format!(r#"{{"background":true,"boxOpacity":{bad},"colour":"yellow"}}"#);
        let look = SubtitleLook::read(Some(json.as_bytes()));
        assert_eq!(look.box_opacity, BoxOpacity::Medium, "{bad}");
        // One unreadable field never resets the others.
        assert!(look.background, "{bad}");
        assert_eq!(look.colour, Colour::Yellow, "{bad}");
    }
}

#[test]
fn every_step_is_inside_the_alpha_range_and_round_trips() {
    let mut last = 0;
    for (step, text) in BoxOpacity::ALL
        .into_iter()
        .zip(["light", "medium", "strong"])
    {
        let alpha = step.alpha();
        assert!(alpha > 0 && alpha <= 255, "{step:?}: {alpha}");
        assert!(alpha > last, "steps grow darker in order");
        last = alpha;
        let look = SubtitleLook {
            background: true,
            box_opacity: step,
            ..SubtitleLook::STANDARD
        };
        let bytes = look.encoded();
        assert!(
            String::from_utf8(bytes.clone())
                .unwrap()
                .contains(&format!(r#""boxOpacity":"{text}""#)),
            "{step:?}"
        );
        assert_eq!(SubtitleLook::read(Some(&bytes)), look, "{step:?}");
    }
}

#[test]
fn box_opacity_survives_the_profile_sync_round_trip() {
    for step in BoxOpacity::ALL {
        let look = SubtitleLook {
            background: true,
            box_opacity: step,
            colour: Colour::Yellow,
            ..SubtitleLook::STANDARD
        };
        // Device A holds the look as data under its synced key.
        let a = MemoryStore::new();
        a.set("utAussehen", Value::Data(look.encoded())).unwrap();
        let values = collect("", |key, kind| read_from_store(&a, key, kind));
        assert!(
            matches!(values.get("utAussehen"), Some(SyncValue::Json(_))),
            "{step:?}: the look travels as JSON"
        );

        // A writes its fields into the server's DisplayPreferences; B reads them back.
        let fields = fields_for(&values, 1_700_000_000_000);
        let copy =
            DisplayPreferencesCopy::from_body(br#"{"Id":"swiftly","CustomPrefs":{}}"#).unwrap();
        let body = serde_json_bytes(&copy.merged(&fields));
        let prefs = DisplayPreferencesCopy::from_body(&body)
            .unwrap()
            .custom_prefs();
        let remote = remote_from(&prefs);
        assert!(remote.present(), "{step:?}");

        let b = MemoryStore::new();
        apply_to_store(&b, "", &remote.values).unwrap();
        let back = SubtitleLook::read(b.get_data("utAussehen").as_deref());
        assert_eq!(back.box_opacity, step, "{step:?}");
        assert_eq!(back, look, "{step:?}: the whole look arrives");
    }
}

#[test]
fn an_old_look_from_the_server_arrives_with_the_default_step() {
    let mut prefs = BTreeMap::new();
    prefs.insert(
        "swiftly.utAussehen".to_owned(),
        String::from_utf8(OLD.to_vec()).unwrap(),
    );
    prefs.insert("swiftly.changed".to_owned(), "1700000000000".to_owned());
    let remote = remote_from(&prefs);
    assert_eq!(
        remote.values.get("utAussehen"),
        SyncValue::decode(std::str::from_utf8(OLD).unwrap(), Kind::Json).as_ref()
    );
    let b = MemoryStore::new();
    apply_to_store(&b, "", &remote.values).unwrap();
    let look = SubtitleLook::read(b.get_data("utAussehen").as_deref());
    assert_eq!(look.box_opacity, BoxOpacity::Medium);
    assert_eq!(look.colour, Colour::Yellow);
}

fn serde_json_bytes(v: &impl std::fmt::Display) -> Vec<u8> {
    v.to_string().into_bytes()
}
