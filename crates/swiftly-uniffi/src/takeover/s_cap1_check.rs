//! s-cap1: a server that never lists our own session (socket down, session filtered) made the poll
//! answer "own session missing" every tick, and each answer sent `POST Sessions/Capabilities/Full` again.
use super::*;

const T0: f64 = 1_700_000_000.0;

fn other_only() -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!([{
        "Id": "s1", "UserId": "u1", "DeviceId": "other", "DeviceName": "TV",
        "Client": "Swiftly Player", "SupportsRemoteControl": true,
        "LastActivityDate": "2023-11-14T22:13:00Z"
    }]))
    .unwrap()
}

/// Runs `ticks` poll rounds, 5 s apart, and counts the capability reports the host would send.
fn reports_in(ticks: u32) -> usize {
    // The report gate is shared per user and device in the process, so each run gets its own device.
    static RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let device = format!(
        "own-{}",
        RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let m = HandoffFlowModel::build(&device, "u1");
    m.step(HandoffEvent::Start).unwrap();
    let mut reports = 0;
    for i in 0..ticks {
        m.step(HandoffEvent::Tick {
            player_runs: false,
            signed_in: true,
        })
        .unwrap();
        let fx = m
            .step(HandoffEvent::Answered {
                sessions_json: other_only(),
                now: T0 + f64::from(i) * 5.0,
            })
            .unwrap();
        reports += fx
            .iter()
            .filter(|e| **e == HandoffEffect::ReportCapabilities)
            .count();
    }
    reports
}

#[test]
fn a_server_that_never_lists_us_gets_at_most_one_capabilities_report_per_minute() {
    // 12 rounds = 60 s of polling against a server that keeps answering without our session.
    let n = reports_in(12);
    assert!(
        n <= 1,
        "{n} capability reports in 60 s of polling, want at most 1"
    );
}

#[test]
fn the_first_missing_own_session_is_still_reported() {
    assert_eq!(reports_in(1), 1);
}
