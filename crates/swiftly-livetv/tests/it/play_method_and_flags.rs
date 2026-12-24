//! A6 and A7: how a live stream says direct play or transcode, and which flags a program card prints.

use swiftly_livetv::{PlayMethod, Program, TuneFailure};

#[test]
fn jellyfin_reasons_map_to_one_text_key() {
    let key = |r: &str| PlayMethod::from_jellyfin_reasons(r);
    let t = |k: &str| PlayMethod::Transcode {
        reason_key: k.to_owned(),
    };
    assert_eq!(key("VideoCodecNotSupported"), t("Video wird umgewandelt"));
    assert_eq!(key("AudioCodecNotSupported"), t("Ton wird umgewandelt"));
    assert_eq!(
        key("VideoCodecNotSupported,AudioChannelsNotSupported"),
        t("Video und Ton werden umgewandelt")
    );
    assert_eq!(
        key("ContainerNotSupported"),
        t("Container wird umgewandelt")
    );
    assert_eq!(
        key("ContainerBitrateExceedsLimit"),
        t("Bitrate zu hoch, wird umgewandelt")
    );
    // Nothing named, or something unknown: the generic text.
    assert_eq!(key(""), t("Wird umgewandelt"));
    assert_eq!(key("SomethingNew"), t("Wird umgewandelt"));
}

#[test]
fn plex_decisions_map_to_a_method() {
    let d = PlayMethod::from_plex_decisions;
    assert_eq!(d(Some("copy"), Some("copy")), PlayMethod::DirectPlay);
    assert_eq!(d(Some("directplay"), None), PlayMethod::DirectPlay);
    assert_eq!(
        d(Some("transcode"), Some("copy")),
        PlayMethod::Transcode {
            reason_key: "Video wird umgewandelt".into()
        }
    );
    assert_eq!(
        d(Some("copy"), Some("transcode")),
        PlayMethod::Transcode {
            reason_key: "Ton wird umgewandelt".into()
        }
    );
    assert_eq!(
        d(Some("transcode"), Some("transcode")),
        PlayMethod::Transcode {
            reason_key: "Video und Ton werden umgewandelt".into()
        }
    );
}

#[test]
fn direct_play_has_a_text_key_too() {
    assert_eq!(PlayMethod::DirectPlay.text_key(), "Direkt abgespielt");
    assert_eq!(
        PlayMethod::from_jellyfin_reasons("AudioCodecNotSupported").text_key(),
        "Ton wird umgewandelt"
    );
}

#[test]
fn flags_are_text_keys_in_a_fixed_order() {
    let mut p = Program::new("p", "c", 0, 10, "Show");
    assert!(p.flag_keys().is_empty());
    p.is_live = true;
    p.is_premiere = true;
    p.is_repeat = true;
    p.is_hd = true;
    assert_eq!(p.flag_keys(), ["Live", "Neu", "Wiederholung", "HD"]);
}

#[test]
fn tuner_busy_carries_the_end_button_state() {
    let busy = TuneFailure::TunerBusy {
        holder: Some("One Show".into()),
        can_end: true,
    };
    assert_ne!(
        busy,
        TuneFailure::TunerBusy {
            holder: Some("One Show".into()),
            can_end: false
        }
    );
}

#[test]
fn end_failures_have_short_text_keys() {
    use swiftly_livetv::EndFailure;
    assert_eq!(
        EndFailure::NotOnThisServer.text_key(),
        "Auf diesem Server kannst du den anderen Stream nicht beenden."
    );
    assert_eq!(
        EndFailure::Failed.text_key(),
        "Der andere Stream ließ sich nicht beenden."
    );
}
