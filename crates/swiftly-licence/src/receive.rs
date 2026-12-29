//! The device that gets the support: shows a code, waits for the confirmation, keeps the licence and asks now and
//! then whether it still counts.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use swiftly_accounts::{SecretRead, SecretStore};
use swiftly_net::{HttpTransport, Timer};
use swiftly_runtime::Clock;

use crate::call::{OnePerApp, Service};
use crate::codes;
use crate::device::{DeviceClass, DeviceId, DeviceKey};
use crate::key::{self, Licence, Trust};
use crate::standing::{Answer, Event, Lapse, Standing, honest_now, reduce};
use crate::wire::{self, Asker, Problem};

/// The name of the licence in the secure store; never change.
pub const LICENCE_NAME: &str = "support.licence";
/// The gap between two polls.
pub const POLL_EVERY: Duration = Duration::from_secs(3);

/// What the screen with the code shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ReceiveState {
    #[default]
    Idle,
    /// Asking for a code.
    Opening,
    /// The code (8 characters) is on screen.
    Showing {
        code: String,
    },
    /// This device has the support now.
    Done,
    Failed(Problem),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiveEvent {
    Open,
    Opened(Result<String, Problem>),
    /// The code on screen ran out and this one takes its place.
    Renewed(String),
    Finished(Result<(), Problem>),
    Close,
}

/// The only place the screen state changes.
pub fn reduce_receive(state: ReceiveState, event: ReceiveEvent) -> ReceiveState {
    use ReceiveState as S;
    match (state, event) {
        (_, ReceiveEvent::Open) => S::Opening,
        (_, ReceiveEvent::Close) => S::Idle,
        (S::Opening, ReceiveEvent::Opened(Ok(code))) => S::Showing { code },
        (S::Opening, ReceiveEvent::Opened(Err(p))) => S::Failed(p),
        (S::Showing { .. }, ReceiveEvent::Renewed(code)) => S::Showing { code },
        (S::Showing { .. }, ReceiveEvent::Finished(Ok(()))) => S::Done,
        (S::Showing { .. }, ReceiveEvent::Finished(Err(p))) => S::Failed(p),
        (state, _) => state,
    }
}

/// What the secure store keeps.
#[derive(Default, Serialize, Deserialize)]
struct Record {
    /// The licence text; gone when the device was removed.
    key: Option<String>,
    standing: Standing,
    /// The latest time this device has seen.
    seen: i64,
}

struct Open {
    code: String,
    started: Duration,
    life: Duration,
}

#[derive(Default)]
struct Held {
    state: ReceiveState,
    open: Option<Open>,
}

/// The app's one [`Receiver`]: two of them would not know of each other's code and questions.
pub type OneReceiver<T> = OnePerApp<Receiver<T>>;

/// One per app ([`OneReceiver`]). No lock is held while a request is under way.
pub struct Receiver<T> {
    service: Service<T>,
    store: Arc<dyn SecretStore>,
    class: DeviceClass,
    asker: Asker,
    /// What this device calls itself. It can be personal: sent when a code is asked for, never logged.
    name: Option<String>,
    trust: Trust,
    clock: Arc<dyn Clock>,
    timer: Arc<dyn Timer>,
    held: Mutex<Held>,
    /// Raised by every step that makes an older wait stale.
    turn: AtomicU64,
    /// One writer of the record at a time.
    record: Mutex<()>,
}

impl<T: HttpTransport> Receiver<T> {
    /// `name`: what the device calls itself (computer name, model); one that says nothing is not sent.
    pub fn new(
        service: Service<T>,
        store: Arc<dyn SecretStore>,
        class: DeviceClass,
        name: Option<&str>,
        trust: Trust,
        clock: Arc<dyn Clock>,
        timer: Arc<dyn Timer>,
    ) -> Self {
        Self {
            service,
            store,
            class,
            asker: Asker::default(),
            name: name.and_then(crate::device::shown_name),
            trust,
            clock,
            timer,
            held: Mutex::default(),
            turn: AtomicU64::new(0),
            record: Mutex::new(()),
        }
    }

    /// Another app than the Player, or one that its store does not know.
    pub fn asking(mut self, asker: Asker) -> Self {
        self.asker = asker;
        self
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn step(&self, event: ReceiveEvent) -> ReceiveState {
        let mut held = self.held();
        held.state = reduce_receive(std::mem::take(&mut held.state), event);
        held.state.clone()
    }

    fn device(&self) -> Result<DeviceKey, Problem> {
        DeviceKey::load_or_create(self.store.as_ref()).map_err(|_| Problem::SecureStore)
    }

    /// The licence in `text` if it is genuine and for `device`; its end is judged by [`reduce`].
    fn licence(&self, text: &str, device: &DeviceId) -> Option<Licence> {
        key::read(text, &self.trust, device, None).ok()
    }

    /// Reads the record, lets `event` act on it and stores it when something changed.
    ///
    /// A licence that cannot be read (signed with a key this version does not know, damaged, or for another device)
    /// does not count while that is so, and stays where it is: a newer version may read it. Only a removal and
    /// [`Self::leave`] delete one.
    fn update(&self, event: impl FnOnce(&mut Record) -> Event) -> Result<Standing, Problem> {
        let _one = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        let text = match self.store.read(LICENCE_NAME) {
            SecretRead::Unreadable => return Err(Problem::SecureStore),
            SecretRead::Missing => None,
            SecretRead::Value(text) => Some(text),
        };
        let mut record: Record = text
            .as_deref()
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or_default();
        let device = match DeviceKey::load(self.store.as_ref()) {
            Err(_) => return Err(Problem::SecureStore),
            Ok(device) => device.map(|d| d.id()),
        };
        // The stored state alone proves nothing: the signed licence and the key of this device do.
        let genuine = |record: &Record| self.licence(record.key.as_deref()?, device.as_ref()?);
        let now = honest_now(self.service.wall(), &mut record.seen);
        if let Some(licence) = genuine(&record) {
            record.standing = reduce(
                std::mem::take(&mut record.standing),
                Event::Loaded(licence),
                now,
            );
        }
        let event = event(&mut record);
        let left = event == Event::Left;
        // The event may have set the clock right.
        let now = honest_now(self.service.wall(), &mut record.seen);
        record.standing = reduce(std::mem::take(&mut record.standing), event, now);
        let removed = matches!(
            record.standing,
            Standing::Lapsed {
                why: Lapse::Removed,
                ..
            }
        );
        if left || removed {
            record.key = None;
        }
        let shown = if record.standing.is_supporter() && genuine(&record).is_none() {
            Standing::None
        } else {
            record.standing.clone()
        };
        // Nothing to keep; a record this version cannot read stays for one that can.
        if record.standing == Standing::None && !left {
            return Ok(shown);
        }
        let new = serde_json::to_string(&record).map_err(|_| Problem::SecureStore)?;
        if text.as_deref() != Some(new.as_str()) {
            self.store.set(LICENCE_NAME, &new);
            if self.store.get(LICENCE_NAME).as_deref() != Some(new.as_str()) {
                return Err(Problem::SecureStore);
            }
        }
        Ok(shown)
    }

    /// Whether this device has the support by a licence; `None` also while the stored one cannot be proven (what the
    /// app does with that says [`crate::hold`]). An error means the secure store could not be read: keep what
    /// was known before.
    pub fn standing(&self) -> Result<Standing, Problem> {
        self.update(|_| Event::Tick)
    }

    pub fn state(&self) -> ReceiveState {
        self.held().state.clone()
    }

    /// Time left for the code on screen.
    pub fn left(&self) -> Option<Duration> {
        self.held().open.as_ref().map(|o| {
            o.life
                .saturating_sub(self.clock.now().saturating_sub(o.started))
        })
    }

    /// Asks for a new code; the one before is void.
    pub async fn open(&self) -> ReceiveState {
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        self.held().open = None;
        self.step(ReceiveEvent::Open);
        let opened = self.ask_code().await;
        if self.turn.load(Ordering::SeqCst) != turn {
            return self.state();
        }
        let opened = opened.map(|(code, life)| {
            self.held().open = Some(Open {
                code: code.clone(),
                started: self.clock.now(),
                life,
            });
            code
        });
        self.step(ReceiveEvent::Opened(opened))
    }

    async fn ask_code(&self) -> Result<(String, Duration), Problem> {
        let device = self.device()?;
        let answer: wire::Opened = self
            .service
            .call(
                &device,
                &wire::open(
                    &device.id(),
                    self.class,
                    self.asker,
                    cfg!(feature = "web-purchase"),
                    self.name.as_deref(),
                ),
            )
            .await?;
        let code = codes::normalize(&answer.code).ok_or(Problem::Unexpected)?;
        // Both times come from the service, so a wrong device clock does not shorten the code.
        let life = u64::try_from(answer.expires.saturating_sub(answer.now)).unwrap_or(0);
        Ok((code, Duration::from_secs(life)))
    }

    /// Waits until the code on screen is confirmed, runs out or is closed.
    pub async fn wait(&self) -> ReceiveState {
        self.wait_for(false).await
    }

    /// The same for a page that stays open: a code that ran out is replaced by a new one, which this answers with
    /// ([`ReceiveState::Showing`]). Call it again for as long as it does.
    pub async fn wait_or_renew(&self) -> ReceiveState {
        self.wait_for(true).await
    }

    async fn wait_for(&self, renew: bool) -> ReceiveState {
        let turn = self.turn.load(Ordering::SeqCst);
        let Some((code, mut ends)) = self
            .held()
            .open
            .as_ref()
            .map(|o| (o.code.clone(), o.started.saturating_add(o.life)))
        else {
            return self.state();
        };
        let device = match self.device() {
            Ok(d) => d,
            Err(p) => return self.step(ReceiveEvent::Finished(Err(p))),
        };
        let end = loop {
            self.timer.sleep(POLL_EVERY).await;
            if self.turn.load(Ordering::SeqCst) != turn {
                return self.state();
            }
            // Asked once more after the end: a confirmation in the last second still counts.
            let over = self.clock.now() >= ends;
            match self
                .service
                .call::<wire::Polled>(&device, &wire::poll(&code, &device.id()))
                .await
            {
                Ok(wire::Polled::Done { key }) => break self.accept(&key, &device),
                Ok(wire::Polled::Waiting {
                    held: true,
                    expires: Some(expires),
                    now: Some(now),
                }) if expires > now => {
                    // Someone is buying: the code lives on, by the times of the service.
                    let left = u64::try_from(expires - now).unwrap_or(0);
                    ends = self.clock.now().saturating_add(Duration::from_secs(left));
                    if let Some(open) = self.held().open.as_mut().filter(|o| o.code == code) {
                        open.life = ends.saturating_sub(open.started);
                    }
                }
                Ok(wire::Polled::Waiting { .. }) if over => break Err(Problem::CodeExpired),
                Err(Problem::Unreachable | Problem::TooManyTries { .. }) if over => {
                    break Err(Problem::CodeExpired);
                }
                // A lost answer does not end the wait.
                Ok(wire::Polled::Waiting { .. })
                | Err(Problem::Unreachable | Problem::TooManyTries { .. }) => {}
                Err(p) => break Err(p),
            }
        };
        if self.turn.load(Ordering::SeqCst) != turn {
            return self.state();
        }
        if renew && end == Err(Problem::CodeExpired) {
            // The old code stays on screen until the new one is there.
            let next = self.ask_code().await;
            if self.turn.load(Ordering::SeqCst) != turn {
                return self.state();
            }
            return match next {
                Ok((code, life)) => {
                    self.held().open = Some(Open {
                        code: code.clone(),
                        started: self.clock.now(),
                        life,
                    });
                    self.step(ReceiveEvent::Renewed(code))
                }
                Err(p) => {
                    self.held().open = None;
                    self.step(ReceiveEvent::Finished(Err(p)))
                }
            };
        }
        self.held().open = None;
        self.step(ReceiveEvent::Finished(end))
    }

    /// Keeps a licence that just arrived, if it is genuine and for this device.
    fn accept(&self, text: &str, device: &DeviceKey) -> Result<(), Problem> {
        let licence = self
            .licence(text, &device.id())
            .ok_or(Problem::Unexpected)?;
        let standing = self.update(|record| {
            record.key = Some(text.to_owned());
            // The service just gave it out, so an older, wrong time of this device does not count.
            record.seen = self.service.wall();
            Event::Connected(licence)
        })?;
        // A licence that is over the moment it arrives: this device lives in the future.
        if standing.is_supporter() {
            Ok(())
        } else {
            Err(Problem::Clock)
        }
    }

    /// The screen was closed.
    pub fn close(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
        self.held().open = None;
        self.step(ReceiveEvent::Close);
    }

    /// At start: asks the service whether the licence still counts, when it is time ([`Standing::due`]). Without an
    /// answer nothing changes.
    pub async fn check(&self) -> Result<Standing, Problem> {
        let mut seen = 0;
        let standing = self.update(|record| {
            seen = record.seen;
            Event::Tick
        })?;
        let at = self.service.wall();
        let now = honest_now(at, &mut seen);
        let Some(licence) = standing.due(at, now).map(str::to_owned) else {
            return Ok(standing);
        };
        let device = self.device()?;
        let answer = self
            .service
            .call::<wire::Status>(&device, &wire::status(&licence, &device.id()))
            .await;
        self.update(|record| {
            let answer = match answer {
                Ok(wire::Status::Active { key }) => match self
                    .licence(&key, &device.id())
                    .filter(|fresh| fresh.id == licence)
                {
                    // Connected anew while the question was under way: the newer licence stays.
                    Some(fresh) if record.standing.licence() != Some(licence.as_str()) => {
                        Answer::Active(fresh)
                    }
                    Some(fresh) => {
                        record.key = Some(key);
                        record.seen = self.service.wall();
                        Answer::Active(fresh)
                    }
                    None => Answer::Silent,
                },
                Ok(wire::Status::Ended) => Answer::Ended,
                Ok(wire::Status::Revoked) => Answer::Refunded,
                Ok(wire::Status::Removed) => Answer::Removed,
                Ok(wire::Status::Unknown) => Answer::Unknown,
                Err(_) => Answer::Silent,
            };
            Event::Answered {
                licence,
                answer,
                at,
            }
        })
    }

    /// Takes this device off the list and gives the support back. Needs the service, so the place is really free.
    pub async fn leave(&self) -> Result<Standing, Problem> {
        let device = self.device()?;
        let mut text = None;
        self.update(|record| {
            text = record.key.clone();
            Event::Tick
        })?;
        if let Some(text) = text {
            match self
                .service
                .call::<wire::Done>(&device, &wire::leave(&text, &device.id()))
                .await
            {
                // Gone already is as good as gone now.
                Ok(_) | Err(Problem::UnknownDevice | Problem::Removed) => {}
                Err(p) => return Err(p),
            }
        }
        self.update(|_| Event::Left)
    }
}
