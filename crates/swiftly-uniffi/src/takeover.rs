//! The takeover card ("Wo weiterschauen?"): the host polls `/Sessions` every few seconds and hands the
//! answer over; the model keeps what can be taken over here, moves the card (badge, choice, running,
//! failed) and tells the host what to draw. The host fetches the position and starts its player, then
//! reports the outcome. Also the two pure rules the host needs around a handover.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swiftly_jellyfin::RemoteSession;
use swiftly_l10n::Locale;
use swiftly_playback::handoff_flow::{
    Effect as FlowEffect, Event as FlowEvent, Flow, reduce as reduce_flow,
};
use swiftly_playback::takeover::{self, DevicesKind, TakeoverEvent};
use swiftly_vm::{SharedVm, TakeoverPart, TakeoverRow};

use crate::error::CoreError;

/// Which device, guessed from program and name (the symbol stays with the platform).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TakeoverDevice {
    /// Phone.
    Phone,
    /// Tablet.
    Tablet,
    /// Computer.
    Computer,
    /// TV.
    Tv,
    /// Unknown.
    Unknown,
}

/// One session that can be taken over.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TakeoverRowInfo {
    /// Session id.
    pub id: String,
    /// The device's name.
    pub device: String,
    /// Kind of device, for the symbol.
    pub kind: TakeoverDevice,
    /// "Series · S1E2" or the device's name.
    pub title: String,
}

pub(crate) fn device_of(kind: DevicesKind) -> TakeoverDevice {
    match kind {
        DevicesKind::Phone => TakeoverDevice::Phone,
        DevicesKind::Tablet => TakeoverDevice::Tablet,
        DevicesKind::Computer => TakeoverDevice::Computer,
        DevicesKind::Tv => TakeoverDevice::Tv,
        DevicesKind::Unknown => TakeoverDevice::Unknown,
    }
}

pub(crate) fn kind_of(device: TakeoverDevice) -> DevicesKind {
    match device {
        TakeoverDevice::Phone => DevicesKind::Phone,
        TakeoverDevice::Tablet => DevicesKind::Tablet,
        TakeoverDevice::Computer => DevicesKind::Computer,
        TakeoverDevice::Tv => DevicesKind::Tv,
        TakeoverDevice::Unknown => DevicesKind::Unknown,
    }
}

fn row_info(r: TakeoverRow) -> TakeoverRowInfo {
    TakeoverRowInfo {
        id: r.id,
        device: r.device,
        kind: device_of(r.kind),
        title: r.title,
    }
}

/// What the card draws.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TakeoverCard {
    /// Nothing to take over.
    Hidden,
    /// The badge; a tap takes the only session or opens the choice.
    Badge {
        /// The offered sessions.
        rows: Vec<TakeoverRowInfo>,
    },
    /// The choice among several.
    Choosing {
        /// The offered sessions.
        rows: Vec<TakeoverRowInfo>,
    },
    /// A handover runs: fetch the position, start the player, then report `succeeded` or `failed`.
    Taking {
        /// The chosen session.
        row: TakeoverRowInfo,
    },
    /// It failed; the message stays until `cancelled`.
    Failed {
        /// The message.
        message: String,
    },
}

/// The card with its version (redraw when it changes).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TakeoverState {
    /// Counts up with every change.
    pub version: u64,
    /// The card.
    pub card: TakeoverCard,
}

/// The takeover model of one signed-in user on this device.
#[derive(uniffi::Object)]
pub struct TakeoverModel {
    locale: Locale,
    vm: Mutex<SharedVm>,
}

impl TakeoverModel {
    pub(crate) fn build(locale: &str, own_device_id: &str, own_user_id: &str) -> Arc<Self> {
        Arc::new(Self {
            locale: Locale::parse(locale),
            vm: Mutex::new(SharedVm::new(
                Locale::parse(locale),
                None,
                own_device_id,
                own_user_id,
            )),
        })
    }

    fn vm(&self) -> MutexGuard<'_, SharedVm> {
        self.vm.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl TakeoverModel {
    /// A `/Sessions` answer (the JSON array) arrived at `now` (seconds since 1970). An unreadable answer
    /// is an error and leaves the card as it is.
    pub fn polled(&self, sessions_json: Vec<u8>, now: f64) -> Result<(), CoreError> {
        let sessions: Vec<RemoteSession> =
            serde_json::from_slice(&sessions_json).map_err(|e| CoreError::Failed {
                message: e.to_string(),
            })?;
        self.vm().sessions_polled(&sessions, now);
        Ok(())
    }

    /// The badge was tapped.
    pub fn tapped(&self) {
        self.vm().takeover_event(TakeoverEvent::Tapped);
    }

    /// A row of the choice card was picked (session id).
    pub fn selected(&self, session_id: String) {
        self.vm()
            .takeover_event(TakeoverEvent::Selected(session_id));
    }

    /// Scrim, "Abbrechen" or the failure message was dismissed.
    pub fn cancelled(&self) {
        self.vm().takeover_event(TakeoverEvent::Cancelled);
    }

    /// The handover started playing here.
    pub fn succeeded(&self) {
        self.vm().takeover_event(TakeoverEvent::Succeeded);
    }

    /// The handover failed; `message` is shown.
    pub fn failed(&self, message: String) {
        self.vm().takeover_event(TakeoverEvent::Failed(message));
    }

    /// Polling stopped (sign-out, view gone); the card goes.
    pub fn finished(&self) {
        self.vm().takeover_event(TakeoverEvent::Finished);
    }

    /// The signed-in account changed: the card starts over for `user_id` on `device_id` (hidden until a
    /// session of that user is polled).
    pub fn rebind(&self, device_id: String, user_id: String) {
        let mut g = self.vm();
        *g = SharedVm::new(self.locale.clone(), None, &device_id, &user_id);
    }

    /// What the card draws now.
    pub fn state(&self) -> TakeoverState {
        let (version, part) = self.vm().takeover();
        let card = match part {
            TakeoverPart::Hidden => TakeoverCard::Hidden,
            TakeoverPart::Badge { rows } => TakeoverCard::Badge {
                rows: rows.into_iter().map(row_info).collect(),
            },
            TakeoverPart::Choosing { rows } => TakeoverCard::Choosing {
                rows: rows.into_iter().map(row_info).collect(),
            },
            TakeoverPart::Taking { row } => TakeoverCard::Taking { row: row_info(row) },
            TakeoverPart::Failed { message } => TakeoverCard::Failed { message },
        };
        TakeoverState { version, card }
    }
}

/// What the host reports to the hand-over flow (see `swiftly_playback::handoff_flow`).
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HandoffEvent {
    /// Polling starts.
    Start,
    /// Polling stops.
    Finish,
    /// The timer fired.
    Tick { player_runs: bool, signed_in: bool },
    /// The `/Sessions` answer (JSON array) arrived at `now` (seconds since 1970).
    Answered { sessions_json: Vec<u8>, now: f64 },
    /// The sessions request failed.
    AskFailed { error: String },
    /// The user chose an offered session.
    Adopt { session_id: String },
    /// Plan, saved item and fresh sessions arrived.
    Prepared {
        plan: bool,
        saved_before: Option<i64>,
        fresh_point: Option<f64>,
    },
    /// The hint was sent (`error` set if it failed).
    HintDone { error: Option<String> },
    /// The stop was accepted.
    StopAccepted,
    /// The stop failed.
    StopFailed { text: String },
    /// The item's saved position (ticks) was read.
    Position { ticks: Option<i64> },
}

/// What the host does next.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HandoffEffect {
    /// Request all sessions.
    Ask,
    /// Report the capabilities again.
    ReportCapabilities,
    /// These sessions can be taken over (most recent first); empty clears the badge.
    Offer { session_ids: Vec<String> },
    /// These sessions were offered by the answer before and are not any more: their playback ended, or the session left
    /// the server. A host that shows one of them in a player closes it. Only an answer names sessions here, a failed
    /// poll does not.
    Ended {
        /// The sessions that are gone from the offer.
        session_ids: Vec<String>,
    },
    /// The last answer is the list for "play on".
    PublishSessions,
    /// Preload the images of these sessions' items.
    Preload { session_ids: Vec<String> },
    /// Write to the log.
    Log { line: String },
    /// Fetch plan, saved item and sessions of the item.
    Prepare { item_id: String },
    /// Send the takeover hint.
    SendHint { session_id: String },
    /// Tell the session to stop.
    SendStop { session_id: String },
    /// Sleep 100 ms, read the item's saved position, report `Position`.
    ReadPosition { item_id: String },
    /// Start here.
    Play {
        item_id: String,
        since: f64,
        position_unreported: bool,
        session_point: f64,
    },
    /// Show that no plan came.
    NoPlan,
    /// Show this error.
    ShowError { text: String },
}

struct FlowInner {
    flow: Flow,
    own_device_id: String,
    own_user_id: String,
    known: Vec<RemoteSession>,
    gate: Arc<Mutex<swiftly_playback::takeover::ReportGate>>,
}

/// The polling and hand-over flow as one explicit state machine; the host runs the network and the
/// player and feeds the results back as events.
#[derive(uniffi::Object)]
pub struct HandoffFlowModel {
    inner: Mutex<FlowInner>,
}

impl HandoffFlowModel {
    pub(crate) fn build(own_device_id: &str, own_user_id: &str) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(FlowInner {
                flow: Flow::Stopped,
                own_device_id: own_device_id.into(),
                own_user_id: own_user_id.into(),
                known: vec![],
                gate: swiftly_playback::takeover::shared_gate(&format!(
                    "{own_user_id}|{own_device_id}"
                )),
            }),
        })
    }
}

fn ids(list: &[RemoteSession]) -> Vec<String> {
    list.iter().map(|s| s.id.clone()).collect()
}

#[uniffi::export]
impl HandoffFlowModel {
    /// Feed one event; returns what to do now. Events that do not fit the state return nothing.
    pub fn step(&self, event: HandoffEvent) -> Result<Vec<HandoffEffect>, CoreError> {
        let mut g = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let ev = match event {
            HandoffEvent::Start => FlowEvent::Start,
            HandoffEvent::Finish => FlowEvent::Finish,
            HandoffEvent::Tick {
                player_runs,
                signed_in,
            } => FlowEvent::Tick {
                player_runs,
                signed_in,
            },
            // An answer that is not a list counts as a failed poll: the flow must leave `Asking`, or no later
            // tick would ever ask again. One session that does not read is dropped, the others stay.
            HandoffEvent::Answered { sessions_json, now } => {
                match serde_json::from_slice::<Vec<serde_json::Value>>(&sessions_json) {
                    Ok(rows) => FlowEvent::Answered {
                        sessions: rows
                            .into_iter()
                            .filter_map(|r| serde_json::from_value::<RemoteSession>(r).ok())
                            .collect(),
                        now,
                    },
                    Err(e) => FlowEvent::AskFailed(format!("unreadable sessions answer: {e}")),
                }
            }
            HandoffEvent::AskFailed { error } => FlowEvent::AskFailed(error),
            HandoffEvent::Adopt { session_id } => match g.known.iter().find(|s| s.id == session_id)
            {
                Some(s) => FlowEvent::Adopt(Box::new(s.clone())),
                None => return Ok(vec![]),
            },
            HandoffEvent::Prepared {
                plan,
                saved_before,
                fresh_point,
            } => FlowEvent::Prepared {
                plan,
                saved_before,
                fresh_point,
            },
            HandoffEvent::HintDone { error } => FlowEvent::HintDone { error },
            HandoffEvent::StopAccepted => FlowEvent::StopAccepted,
            HandoffEvent::StopFailed { text } => FlowEvent::StopFailed(text),
            HandoffEvent::Position { ticks } => FlowEvent::Position(ticks),
        };
        let answered_at = match &ev {
            FlowEvent::Answered { now, .. } => Some(*now),
            _ => None,
        };
        let state = std::mem::replace(&mut g.flow, Flow::Stopped);
        let (next, effects) = reduce_flow(state, ev, &g.own_device_id, &g.own_user_id);
        g.flow = next;
        let mut out = Vec::with_capacity(effects.len());
        for e in effects {
            let mapped = match e {
                FlowEffect::ReportCapabilities
                    if !answered_at.is_some_and(|now| {
                        g.gate
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .due(true, now)
                    }) =>
                {
                    continue;
                }
                FlowEffect::Ask => HandoffEffect::Ask,
                FlowEffect::ReportCapabilities => HandoffEffect::ReportCapabilities,
                FlowEffect::Offer(list) => {
                    let gone = if answered_at.is_some() {
                        let now = ids(&list);
                        ids(&g.known)
                            .into_iter()
                            .filter(|id| !now.contains(id))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    g.known = list.clone();
                    if !gone.is_empty() {
                        out.push(HandoffEffect::Ended { session_ids: gone });
                    }
                    HandoffEffect::Offer {
                        session_ids: ids(&list),
                    }
                }
                FlowEffect::PublishSessions(_) => HandoffEffect::PublishSessions,
                FlowEffect::Preload(list) => HandoffEffect::Preload {
                    session_ids: ids(&list),
                },
                FlowEffect::Log(line) => HandoffEffect::Log { line },
                FlowEffect::Prepare { item_id } => HandoffEffect::Prepare { item_id },
                FlowEffect::SendHint { session_id } => HandoffEffect::SendHint { session_id },
                FlowEffect::SendStop { session_id } => HandoffEffect::SendStop { session_id },
                FlowEffect::ReadPosition { item_id } => HandoffEffect::ReadPosition { item_id },
                FlowEffect::Play {
                    item_id,
                    since,
                    position_unreported,
                    session_point,
                } => HandoffEffect::Play {
                    item_id,
                    since,
                    position_unreported,
                    session_point,
                },
                FlowEffect::NoPlan => HandoffEffect::NoPlan,
                FlowEffect::ShowError(text) => HandoffEffect::ShowError { text },
            };
            out.push(mapped);
        }
        Ok(out)
    }

    /// The signed-in account changed: the flow now judges sessions for `user_id` on `device_id`. What was
    /// offered for the old account is dropped (returned as an empty `Offer`), a running hand-over is
    /// abandoned, and a started flow keeps polling (`quiet`). The one place where the owner changes.
    pub fn rebind(&self, device_id: String, user_id: String) -> Vec<HandoffEffect> {
        let mut g = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        g.own_device_id = device_id;
        g.own_user_id = user_id;
        g.known.clear();
        if !matches!(g.flow, Flow::Stopped) {
            g.flow = Flow::Quiet { last_reason: None };
        }
        vec![HandoffEffect::Offer {
            session_ids: vec![],
        }]
    }

    /// A short name of the state, for the log and tests.
    pub fn phase(&self) -> String {
        let g = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        match g.flow {
            Flow::Stopped => "stopped",
            Flow::Quiet { .. } => "quiet",
            Flow::Asking { .. } => "asking",
            Flow::Preparing(_) => "preparing",
            Flow::Hinting(_) => "hinting",
            Flow::Stopping(_) => "stopping",
            Flow::Settling { .. } => "settling",
        }
        .into()
    }
}

/// Whether a stop belongs to a takeover: `hint_pre` is the seconds since the hint (`None` without one).
/// Only then does the picture go off as a card.
#[uniffi::export]
pub fn takeover_is_handoff(hint_pre: Option<f64>) -> bool {
    takeover::is_handoff(hint_pre)
}

/// Where the taken-over title starts, in seconds: `session` from the freshest session query,
/// `saved_before` and `saved_afterwards` the item's `PlaybackPositionTicks` before and after the other
/// device stopped.
#[uniffi::export]
pub fn takeover_start_point(
    session: f64,
    saved_before: Option<i64>,
    saved_afterwards: Option<i64>,
) -> f64 {
    takeover::start_point(session, saved_before, saved_afterwards)
}

#[cfg(test)]
mod s_cap1_check;

#[cfg(test)]
mod s_ended_check;

#[cfg(test)]
mod tests {
    use super::*;

    fn sessions(user: &str, device: &str, activity: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!([{
            "Id": "s1", "UserId": user, "DeviceId": device, "DeviceName": "Wohnzimmer TV",
            "Client": "Swiftly Player", "SupportsRemoteControl": true,
            "LastActivityDate": activity,
            "NowPlayingItem": {"Id":"i","Name":"Folge","Type":"Episode","SeriesName":"Serie"},
            "PlayState": {"IsPaused": false}
        }]))
        .unwrap_or_default()
    }

    #[test]
    fn a_session_of_the_same_user_becomes_a_badge_and_a_tap_starts_the_handover() {
        let m = TakeoverModel::build("de", "own", "u1");
        assert_eq!(m.state().card, TakeoverCard::Hidden);
        let now = 1_700_000_000.0;
        m.polled(sessions("u1", "other", "2023-11-14T22:13:00Z"), now)
            .unwrap();
        let TakeoverCard::Badge { rows } = m.state().card else {
            panic!("no badge")
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].device, "Wohnzimmer TV");
        let v = m.state().version;
        m.tapped();
        assert!(matches!(m.state().card, TakeoverCard::Taking { .. }));
        assert!(m.state().version > v);
        m.failed("nicht erreichbar".into());
        assert_eq!(
            m.state().card,
            TakeoverCard::Failed {
                message: "nicht erreichbar".into()
            }
        );
        m.cancelled();
        m.finished();
        assert_eq!(m.state().card, TakeoverCard::Hidden);
    }

    #[test]
    fn our_own_device_other_users_and_broken_answers_offer_nothing() {
        let m = TakeoverModel::build("de", "own", "u1");
        let now = 1_700_000_000.0;
        m.polled(sessions("u1", "own", "2023-11-14T22:13:00Z"), now)
            .unwrap();
        m.polled(sessions("u2", "other", "2023-11-14T22:13:00Z"), now)
            .unwrap();
        assert_eq!(m.state().card, TakeoverCard::Hidden);
        assert!(m.polled(b"nope".to_vec(), now).is_err());
    }

    #[test]
    fn the_flow_polls_offers_and_hands_over() {
        let m = HandoffFlowModel::build("own", "u1");
        assert_eq!(m.phase(), "stopped");
        m.step(HandoffEvent::Start).unwrap();
        let fx = m
            .step(HandoffEvent::Tick {
                player_runs: false,
                signed_in: true,
            })
            .unwrap();
        assert_eq!(fx, vec![HandoffEffect::Ask]);
        let answer = sessions("u1", "other", "2023-11-14T22:13:00Z");
        let fx = m
            .step(HandoffEvent::Answered {
                sessions_json: answer,
                now: 1_700_000_000.0,
            })
            .unwrap();
        assert!(fx.contains(&HandoffEffect::Offer {
            session_ids: vec!["s1".into()]
        }));
        assert!(
            m.step(HandoffEvent::Adopt {
                session_id: "nope".into()
            })
            .unwrap()
            .is_empty()
        );
        let fx = m
            .step(HandoffEvent::Adopt {
                session_id: "s1".into(),
            })
            .unwrap();
        assert_eq!(
            fx,
            vec![HandoffEffect::Prepare {
                item_id: "i".into()
            }]
        );
        assert_eq!(m.phase(), "preparing");
        // An answer outside a poll changes nothing.
        assert!(
            m.step(HandoffEvent::Answered {
                sessions_json: b"nope".to_vec(),
                now: 0.0
            })
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn after_an_account_switch_the_flow_offers_for_the_new_user_only() {
        let m = HandoffFlowModel::build("own", "u1");
        m.step(HandoffEvent::Start).unwrap();
        let tick = || HandoffEvent::Tick {
            player_runs: false,
            signed_in: true,
        };
        let offers = |m: &HandoffFlowModel, user: &str| -> Vec<HandoffEffect> {
            assert_eq!(m.step(tick()).unwrap(), vec![HandoffEffect::Ask]);
            m.step(HandoffEvent::Answered {
                sessions_json: sessions(user, "other", "2023-11-14T22:13:00Z"),
                now: 1_700_000_000.0,
            })
            .unwrap()
        };
        let one = HandoffEffect::Offer {
            session_ids: vec!["s1".into()],
        };
        assert!(offers(&m, "u1").contains(&one));
        // Switch to the second account: the sessions of u2 are offered, those of u1 are not.
        m.rebind("own".into(), "u2".into());
        assert_eq!(m.phase(), "quiet");
        assert!(!offers(&m, "u1").contains(&one));
        assert!(offers(&m, "u2").contains(&one));
        // The offers of the old account are gone at the switch.
        m.rebind("own".into(), "u1".into());
        assert!(matches!(
            m.step(HandoffEvent::Adopt {
                session_id: "s1".into()
            })
            .unwrap()
            .as_slice(),
            []
        ));
    }

    #[test]
    fn after_an_account_switch_the_card_model_offers_for_the_new_user_only() {
        let m = TakeoverModel::build("de", "own", "u1");
        let now = 1_700_000_000.0;
        m.polled(sessions("u1", "other", "2023-11-14T22:13:00Z"), now)
            .unwrap();
        assert!(matches!(m.state().card, TakeoverCard::Badge { .. }));
        m.rebind("own".into(), "u2".into());
        assert_eq!(m.state().card, TakeoverCard::Hidden);
        m.polled(sessions("u1", "other", "2023-11-14T22:13:00Z"), now)
            .unwrap();
        assert_eq!(m.state().card, TakeoverCard::Hidden);
        m.polled(sessions("u2", "other", "2023-11-14T22:13:00Z"), now)
            .unwrap();
        assert!(matches!(m.state().card, TakeoverCard::Badge { .. }));
    }

    #[test]
    fn an_unreadable_answer_ends_the_poll_and_the_next_tick_asks_again() {
        let m = HandoffFlowModel::build("own", "u1");
        m.step(HandoffEvent::Start).unwrap();
        let tick = || HandoffEvent::Tick {
            player_runs: false,
            signed_in: true,
        };
        assert_eq!(m.step(tick()).unwrap(), vec![HandoffEffect::Ask]);
        let fx = m
            .step(HandoffEvent::Answered {
                sessions_json: b"<html>gateway</html>".to_vec(),
                now: 0.0,
            })
            .unwrap();
        assert!(fx.contains(&HandoffEffect::Offer {
            session_ids: vec![]
        }));
        assert_eq!(m.phase(), "quiet");
        assert_eq!(m.step(tick()).unwrap(), vec![HandoffEffect::Ask]);
    }

    #[test]
    fn one_session_that_does_not_read_does_not_cost_the_others() {
        let m = HandoffFlowModel::build("own", "u1");
        m.step(HandoffEvent::Start).unwrap();
        m.step(HandoffEvent::Tick {
            player_runs: false,
            signed_in: true,
        })
        .unwrap();
        let good = serde_json::from_slice::<Vec<serde_json::Value>>(&sessions(
            "u1",
            "other",
            "2023-11-14T22:13:00Z",
        ))
        .unwrap();
        let mut rows = vec![serde_json::json!({"Id": 7})];
        rows.extend(good);
        let fx = m
            .step(HandoffEvent::Answered {
                sessions_json: serde_json::to_vec(&rows).unwrap(),
                now: 1_700_000_000.0,
            })
            .unwrap();
        assert!(fx.contains(&HandoffEffect::Offer {
            session_ids: vec!["s1".into()]
        }));
    }

    #[test]
    fn the_rules_around_a_handover() {
        assert!(takeover_is_handoff(Some(1.0)));
        assert!(!takeover_is_handoff(Some(5.0)));
        assert!(!takeover_is_handoff(None));
        assert!(
            (takeover_start_point(100.0, Some(10_000_000), Some(1_200_000_000)) - 120.0).abs()
                < 1e-9
        );
        assert!((takeover_start_point(100.0, None, None) - 100.0).abs() < 1e-9);
    }
}
