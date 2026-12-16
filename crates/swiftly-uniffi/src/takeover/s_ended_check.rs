//! A session that was offered and is no longer (its playback ended, or the session left the server) is named in an
//! `Ended` effect, so a host that shows that session's player closes it. A failed poll names nothing: the answer is
//! missing, the playback is not known to have ended.
use super::*;

const T0: f64 = 1_700_000_000.0;

fn android(playing: bool) -> Vec<u8> {
    let mut s = serde_json::json!({
        "Id": "s1", "UserId": "u1", "DeviceId": "android", "DeviceName": "Pixel",
        "Client": "Swiftly Player", "SupportsRemoteControl": true,
        "LastActivityDate": "2023-11-14T22:13:10Z"
    });
    if playing {
        s["NowPlayingItem"] = serde_json::json!({"Id": "m1", "Name": "Film", "Type": "Movie"});
    }
    serde_json::to_vec(&serde_json::json!([s])).unwrap()
}

fn poll(m: &HandoffFlowModel, body: Vec<u8>, at: f64) -> Vec<HandoffEffect> {
    m.step(HandoffEvent::Tick {
        player_runs: false,
        signed_in: true,
    })
    .unwrap();
    m.step(HandoffEvent::Answered {
        sessions_json: body,
        now: at,
    })
    .unwrap()
}

fn ended(fx: &[HandoffEffect]) -> Vec<String> {
    fx.iter()
        .filter_map(|e| match e {
            HandoffEffect::Ended { session_ids } => Some(session_ids.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn the_session_that_stopped_playing_is_named_as_ended() {
    let m = HandoffFlowModel::build("iphone-ended", "u1");
    m.step(HandoffEvent::Start).unwrap();

    let fx = poll(&m, android(true), T0);
    assert!(ended(&fx).is_empty(), "still playing: {fx:?}");
    let fx = poll(&m, android(true), T0 + 5.0);
    assert!(ended(&fx).is_empty(), "still playing: {fx:?}");

    let fx = poll(&m, android(false), T0 + 10.0);
    assert_eq!(ended(&fx), ["s1"], "playback ended: {fx:?}");

    let fx = poll(&m, android(false), T0 + 15.0);
    assert!(ended(&fx).is_empty(), "named once: {fx:?}");
}

#[test]
fn a_failed_poll_does_not_end_anything() {
    let m = HandoffFlowModel::build("iphone-failed", "u1");
    m.step(HandoffEvent::Start).unwrap();
    poll(&m, android(true), T0);

    m.step(HandoffEvent::Tick {
        player_runs: false,
        signed_in: true,
    })
    .unwrap();
    let fx = m
        .step(HandoffEvent::AskFailed {
            error: "offline".into(),
        })
        .unwrap();
    assert!(ended(&fx).is_empty(), "{fx:?}");

    let fx = poll(&m, android(true), T0 + 10.0);
    assert!(ended(&fx).is_empty(), "{fx:?}");
}
