//! The retune cap (rule 9/10): 3 losses on one channel within 120 s mean the source is down. A successful
//! retune alone does not reset the count; 30 s of stable playback does. A stale stream (404 after a long
//! pause) is retuned like any other loss.
use swiftly_livetv::live_session::{
    CloseVia, Ctx, LiveSession, Phase, Playing, SessionEffect, SessionEvent,
};
use swiftly_livetv::{
    ChannelId, CloseRef, LiveLostCause, LiveStreamHandle, SecretUrl, SeekInfo, TuneFailure,
};

fn handle(g: u64) -> LiveStreamHandle {
    LiveStreamHandle {
        channel: ChannelId("a".into()),
        generation: g,
        close: CloseRef::Jellyfin {
            item_id: "a".into(),
            live_stream_id: format!("ls{g}"),
            play_session_id: "p".into(),
            media_source_id: "m".into(),
        },
        url: SecretUrl::new("http://x/?ApiKey=k"),
        container: None,
        seekable: SeekInfo::SinceTuneIn,
        tracks: vec![],
        method: swiftly_livetv::PlayMethod::DirectPlay,
    }
}

fn playing(g: u64, since: i64, losses: &[i64]) -> LiveSession {
    LiveSession::from(Phase::Playing(Playing {
        handle: handle(g),
        since,
        losses: losses.to_vec(),
        start_acked: false,
        previous: None,
        awaiting: vec![],
    }))
}

fn lose(s: &LiveSession, now: i64, fresh: u64) -> (LiveSession, Vec<SessionEffect>) {
    s.reduce(
        SessionEvent::EngineLost(LiveLostCause::Network),
        Ctx { now, fresh },
    )
}

#[test]
fn thirty_seconds_of_stable_playback_reset_the_loss_count() {
    // Two losses, then the stream plays since 20 s; the third loss comes 31 s later.
    let (next, _) = lose(&playing(3, 20_000, &[10_000, 15_000]), 51_000, 4);
    match next.phase() {
        Phase::Retuning { losses, .. } => assert_eq!(losses, &vec![51_000]),
        other => panic!("expected a retune, got {other:?}"),
    }
}

#[test]
fn less_than_thirty_seconds_do_not_reset_it() {
    let (next, _) = lose(&playing(3, 20_000, &[10_000, 15_000]), 49_000, 4);
    assert!(
        matches!(
            next.phase(),
            Phase::Failed {
                cause: TuneFailure::SourceDown,
                ..
            }
        ),
        "{:?}",
        next.phase()
    );
}

#[test]
fn a_successful_retune_alone_does_not_reset_the_count() {
    let (r, _) = lose(&playing(1, 0, &[10_000]), 20_000, 2);
    let (r, _) = r.reduce(
        SessionEvent::Closed { generation: 1 },
        Ctx {
            now: 20_010,
            fresh: 9,
        },
    );
    let (r, _) = r.reduce(
        SessionEvent::Opened(handle(2)),
        Ctx {
            now: 21_000,
            fresh: 9,
        },
    );
    // Lost again 5 s after the retune worked: the third loss within 120 s.
    let (r, _) = lose(&r, 26_000, 3);
    assert!(
        matches!(
            r.phase(),
            Phase::Failed {
                cause: TuneFailure::SourceDown,
                ..
            }
        ),
        "{:?}",
        r.phase()
    );
}

#[test]
fn a_stale_stream_is_closed_and_the_same_channel_is_opened_after_the_close() {
    let (r, fx) = playing(1, 0, &[]).reduce(
        SessionEvent::EngineLost(LiveLostCause::StaleId),
        Ctx {
            now: 90_000,
            fresh: 2,
        },
    );
    assert!(fx.iter().any(|e| matches!(
        e,
        SessionEffect::Close {
            generation: 1,
            via: CloseVia::LiveStreams,
            ..
        }
    )));
    assert!(
        !fx.iter().any(|e| matches!(e, SessionEffect::Open { .. })),
        "the open waits for the close"
    );
    let (_, fx) = r.reduce(
        SessionEvent::Closed { generation: 1 },
        Ctx {
            now: 90_020,
            fresh: 9,
        },
    );
    assert!(fx.iter().any(|e| matches!(
        e,
        SessionEffect::Open { channel, generation: 2, .. } if channel.0 == "a"
    )));
}
