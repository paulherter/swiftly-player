//! "Ich bin schon Unterstützer" on Windows and Linux: this device shows a QR code and a short code, a phone with the
//! support confirms, and the looks open here as well. Rules, states and problem texts are `swiftly-licence`; the page
//! talks to [`ConnectLink`], the real app to [`LiveConnect`] over the Core runtime. Only with the feature `share`.

use std::sync::{Arc, Mutex, PoisonError};

use swiftly_licence::call::Service;
use swiftly_licence::codes;
use swiftly_licence::copy::{self, Sentence};
use swiftly_licence::device::DeviceClass;
use swiftly_licence::hold::{self, HOLD_NAME, Hold, Step};
use swiftly_licence::key::Plan;
use swiftly_licence::receive::{ReceiveState, Receiver};
use swiftly_licence::standing::Standing;
use swiftly_licence::target;
use swiftly_net::TokioTimer;
use swiftly_runtime::SystemClock;
use swiftly_settings::{KeyValueStore, Value};
use swiftly_support::support::{Source, SupportPlan, SupportStatus, SupportStore};
use swiftly_vm::Shared;

use crate::live::Core;
use crate::net::AppTransport;

/// Where connecting stands. One look per case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ConnectStep {
    /// The page shows its normal content.
    #[default]
    Closed,
    /// The code is on its way.
    Opening,
    /// The code is on screen.
    Showing {
        /// `ABCDEFGH`.
        code: String,
        /// What the QR code carries.
        link: String,
        /// Seconds left.
        left: u64,
    },
    /// Connected.
    Done,
    /// It did not work, and why.
    Failed(String),
}

/// What the support page shows about connecting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectState {
    /// Where connecting stands.
    pub step: ConnectStep,
    /// Why a support this device had by connecting ended.
    pub ended: Option<String>,
}

/// Connecting as the support page uses it.
pub trait ConnectLink {
    /// The current state (polled every frame; cheap).
    fn state(&self) -> ConnectState;
    /// Asks for a code; the one before is void.
    fn open(&self);
    /// The page was left.
    fn close(&self);
}

/// No network (the demo, goldens): a fixed state.
#[derive(Default)]
pub struct ScriptedConnect(pub Arc<Mutex<ConnectState>>);

impl ConnectLink for ScriptedConnect {
    fn state(&self) -> ConnectState {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
    fn open(&self) {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        now.step = ConnectStep::Showing {
            code: "ABCDEFGH".to_owned(),
            link: codes::qr_text("ABCDEFGH"),
            left: 272,
        };
    }
    fn close(&self) {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        now.step = ConnectStep::Closed;
    }
}

type Run = Receiver<Shared<AppTransport>>;

const CLASS: DeviceClass = if cfg!(target_os = "windows") {
    DeviceClass::Windows
} else {
    DeviceClass::Linux
};

fn run(core: &Core) -> Option<Arc<Run>> {
    let address = target::address();
    core.support.get(&address, || {
        let wall = Arc::new(|| crate::support_key::wall_ms() / 1000);
        let service = Service::new(Shared(Arc::clone(&core.net)), &address, wall)?;
        Some(Receiver::new(
            service,
            Arc::clone(&core.secrets),
            CLASS,
            crate::live::own_name().as_deref(),
            target::trust(),
            Arc::new(SystemClock::new()),
            Arc::new(TokioTimer),
        ))
    })
}

/// What the settings say about where the support comes from.
pub(crate) fn held<S: KeyValueStore>(store: &S) -> Hold {
    Hold::parse(&store.get_string(HOLD_NAME).unwrap_or_default())
}

fn sentence(s: Sentence) -> String {
    // The sentences of this side carry no day.
    swiftly_l10n::t(s.key)
}

/// Brings the status every other part of the app reads (looks, icons, cards) in line with the licence; the rule is the
/// core's ([`hold::follow`]). A key pasted on this device keeps counting by itself.
pub fn carry<S: KeyValueStore + Clone>(store: &S, standing: &Standing, now_ms: i64) {
    let support = SupportStore::new(store.clone());
    let before = held(store);
    let (hold, step) = hold::follow(before, standing, now_ms / 1000);
    if hold != before {
        let _ = store.set(HOLD_NAME, Value::Str(hold.text()));
    }
    match step {
        Step::Stay => {}
        Step::Grant { plan, since } => {
            let _ = support.set_status(SupportStatus::Supporter {
                source: Source::Key,
                since: Some(since as f64),
            });
            let _ = support.set_plan(Some(match plan {
                Plan::Monthly => SupportPlan::Monthly,
                Plan::Yearly => SupportPlan::Yearly,
                Plan::Lifetime => SupportPlan::Lifetime,
            }));
        }
        Step::Withdraw => {
            let _ = support.set_status(SupportStatus::None);
            let _ = support.set_plan(None);
            // Gives it back when a pasted key still counts.
            crate::support_key::opening(store, now_ms);
        }
    }
}

/// At start, in the background: asks whether the support still counts, when it is time, and follows the answer.
/// Nothing happens on a device that was never connected.
pub fn check_at_start(core: &Core) {
    let Some(run) = run(core) else { return };
    let store = crate::support_card::Shared(Arc::clone(&core.settings));
    // An error means the secure store could not be read: what was known before stays.
    if let Ok(standing) = run.standing() {
        carry(&store, &standing, crate::support_key::wall_ms());
        if standing != Standing::None {
            core.spawn(async move {
                if let Ok(standing) = run.check().await {
                    carry(&store, &standing, crate::support_key::wall_ms());
                }
            });
        }
    }
}

/// The real thing over the Core runtime. Dropping it (the screen goes) ends the wait.
pub struct LiveConnect {
    core: Arc<Core>,
    run: Option<Arc<Run>>,
    ended: Option<String>,
}

impl LiveConnect {
    /// Connecting for this device.
    pub fn new(core: Arc<Core>) -> LiveConnect {
        let run = run(&core);
        let lost = held(&crate::support_card::Shared(Arc::clone(&core.settings))) == Hold::Lost;
        let ended = run
            .as_ref()
            .and_then(|r| r.standing().ok())
            .and_then(|s| match s {
                Standing::Lapsed { why, .. } => Some(sentence(copy::lapse(why))),
                Standing::None if lost => Some(sentence(copy::lost())),
                _ => None,
            });
        LiveConnect { core, run, ended }
    }
}

impl ConnectLink for LiveConnect {
    fn state(&self) -> ConnectState {
        let Some(run) = &self.run else {
            return ConnectState::default();
        };
        let step = match run.state() {
            ReceiveState::Idle => ConnectStep::Closed,
            ReceiveState::Opening => ConnectStep::Opening,
            ReceiveState::Showing { code } => ConnectStep::Showing {
                link: codes::qr_text(&code),
                left: run.left().unwrap_or_default().as_secs(),
                code,
            },
            ReceiveState::Done => ConnectStep::Done,
            ReceiveState::Failed(problem) => {
                ConnectStep::Failed(sentence(copy::receiving(problem)))
            }
        };
        ConnectState {
            step,
            ended: self.ended.clone(),
        }
    }

    fn open(&self) {
        let Some(run) = self.run.clone() else { return };
        let store = crate::support_card::Shared(Arc::clone(&self.core.settings));
        self.core.spawn(async move {
            // The status follows the licence even when the page was left in the last second.
            let mut now = run.open().await;
            if matches!(now, ReceiveState::Showing { .. }) {
                while matches!(now, ReceiveState::Showing { .. }) {
                    now = run.wait_or_renew().await;
                }
                if let Ok(standing) = run.standing() {
                    carry(&store, &standing, crate::support_key::wall_ms());
                }
            }
        });
    }

    fn close(&self) {
        if let Some(run) = &self.run {
            run.close();
        }
    }
}

impl Drop for LiveConnect {
    fn drop(&mut self) {
        self.close();
    }
}

/// The dark runs of a QR code: per row the lengths of light and dark in turn, beginning with light. `None` when the
/// text does not fit.
pub fn qr_rows(text: &str) -> Option<Vec<Vec<i32>>> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let row = |y: i32| {
        let (mut runs, mut dark) = (vec![0], false);
        for x in 0..code.size() {
            if code.get_module(x, y) != dark {
                dark = !dark;
                runs.push(0);
            }
            if let Some(last) = runs.last_mut() {
                *last += 1;
            }
        }
        runs
    };
    Some((0..code.size()).map(row).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_screen::Mem;
    use swiftly_licence::standing::Lapse;
    use swiftly_settings::MemoryStore;

    fn supporter(store: &Mem) -> bool {
        SupportStore::new(store.clone()).status().is_supporter()
    }

    #[test]
    fn the_status_follows_the_licence_and_silence_changes_nothing() {
        let store = Mem::shared(Arc::new(MemoryStore::new()));
        carry(&store, &Standing::None, 0);
        assert!(!supporter(&store));
        let active = Standing::Active {
            licence: "a".into(),
            plan: Plan::Monthly,
            since: 1_798_000_000,
            period_end: None,
            expires: None,
            answered: 0,
            tried: 0,
        };
        carry(&store, &active, 0);
        assert!(supporter(&store));
        assert_eq!(
            SupportStore::new(store.clone()).plan(),
            Some(SupportPlan::Monthly)
        );
        carry(&store, &Standing::None, 0);
        assert!(supporter(&store));
        let lapsed = Standing::Lapsed {
            licence: "a".into(),
            plan: Plan::Monthly,
            why: Lapse::Refunded,
            answered: 0,
            tried: 0,
        };
        carry(&store, &lapsed, 0);
        assert!(!supporter(&store));
    }

    #[test]
    fn a_support_without_its_licence_ends_after_the_days_of_grace() {
        const START: i64 = 1_798_000_000_000;
        const DAY: i64 = 86_400_000;
        let store = Mem::shared(Arc::new(MemoryStore::new()));
        let active = Standing::Active {
            licence: "a".into(),
            plan: Plan::Lifetime,
            since: 1_798_000_000,
            period_end: None,
            expires: None,
            answered: 0,
            tried: 0,
        };
        carry(&store, &active, START);
        // The key ring is new, or the settings came from another device: the licence is not there.
        for day in 1..=10 {
            carry(&store, &Standing::None, START + day * DAY);
            assert!(supporter(&store), "day {day}");
        }
        carry(&store, &Standing::None, START + 11 * DAY);
        assert!(!supporter(&store));
        assert_eq!(held(&store), Hold::Lost);
        // Connected anew.
        carry(&store, &active, START + 12 * DAY);
        assert!(supporter(&store));
    }

    /// The monthly key of the test pair (`swiftly-support/tests/it/supporter_key.rs`); it ran out on 2026-11-18.
    const RUN_OUT: &str = "SS2-AIAACAKRBBISOAAREIZUIVLGO6EJTKV3ZTO65722N7B2WICNF3VXWHLLDQOVVU6UNFIEFEBC2EJZ7HTDYFTQ63RSH5W55ZLFZZL5AY2GQEBGUIFKT5DSDMC7WI4FHJSAAXDLBFOKR2DH2NC5565OHLIP";

    #[test]
    fn a_key_that_ran_out_does_not_end_the_support_from_another_device() {
        const NOW: i64 = 1_798_000_000_000;
        let store = Mem::shared(Arc::new(MemoryStore::new()));
        store
            .set("support.key", Value::Str(RUN_OUT.to_owned()))
            .unwrap();
        // The key is read and is over: without another device there is no support.
        SupportStore::new(store.clone())
            .set_status(SupportStatus::Supporter {
                source: Source::Key,
                since: None,
            })
            .unwrap();
        crate::support_key::opening(&store, NOW);
        assert!(!supporter(&store), "the test key is the expired one");
        let active = Standing::Active {
            licence: "a".into(),
            plan: Plan::Lifetime,
            since: 1_798_000_000,
            period_end: None,
            expires: None,
            answered: 0,
            tried: 0,
        };
        carry(&store, &active, NOW);
        // Opening the support page, again and again.
        for _ in 0..2 {
            crate::support_key::opening(&store, NOW);
            assert!(supporter(&store));
        }
        let lapsed = Standing::Lapsed {
            licence: "a".into(),
            plan: Plan::Lifetime,
            why: Lapse::Removed,
            answered: 0,
            tried: 0,
        };
        carry(&store, &lapsed, NOW);
        assert!(!supporter(&store));
    }

    #[test]
    fn a_support_of_this_device_itself_is_not_touched_by_a_missing_licence() {
        let store = Mem::shared(Arc::new(MemoryStore::new()));
        SupportStore::new(store.clone())
            .set_status(SupportStatus::Supporter {
                source: Source::Key,
                since: None,
            })
            .unwrap();
        for day in 0..100 {
            carry(
                &store,
                &Standing::None,
                1_798_000_000_000 + day * 86_400_000,
            );
        }
        assert!(supporter(&store));
    }

    #[test]
    fn the_qr_code_has_its_corners_and_whole_rows() {
        let rows = qr_rows(&codes::qr_text("ABCDEFGH")).unwrap_or_default();
        assert_eq!(rows.len(), 29);
        assert!(rows.iter().all(|r| r.iter().sum::<i32>() == 29));
        // The finder pattern at the top left begins with 7 dark modules.
        assert_eq!(rows[0][..2], [0, 7]);
        assert_eq!(rows[1][..4], [0, 1, 5, 1]);
    }
}
