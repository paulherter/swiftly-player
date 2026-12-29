//! The device that has the support: looks at a code, asks the owner, connects the device, lists and removes devices.
//! Nothing is connected without [`GiveState::Confirm`]: only a device whose kind was on screen can be confirmed.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use swiftly_accounts::{SecretRead, SecretStore};
use swiftly_net::HttpTransport;

use crate::call::{OnePerApp, Service};
use crate::codes;
use crate::device::{DeviceClass, DeviceKey};
use crate::wire::{self, Connected, Place, Problem, Proof};

/// The name of the note about connected devices; never change.
pub const NOTE_NAME: &str = "support.connected";
/// A renewed purchase is sent at most this often.
pub const RENEW_EVERY: i64 = 86_400;

/// What the sheet shows. `name`: what the device calls itself; without one [`crate::copy::kind`] stands for it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GiveState {
    #[default]
    Idle,
    Looking,
    /// "Connect this device?" `replaces`: every place of its kind is taken, and one of these devices leaves for it. The
    /// owner chooses which ([`Giver::confirm`]); empty = nobody has to.
    Confirm {
        class: DeviceClass,
        name: Option<String>,
        replaces: Vec<Connected>,
    },
    Connecting {
        class: DeviceClass,
        name: Option<String>,
    },
    Done {
        class: DeviceClass,
        name: Option<String>,
    },
    Failed(Problem),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GiveEvent {
    Look,
    Looked(Result<wire::Peeked, Problem>),
    Confirm,
    Answered(Result<(), Problem>),
    Close,
}

/// The only place the sheet state changes.
pub fn reduce_give(state: GiveState, event: GiveEvent) -> GiveState {
    use GiveState as S;
    match (state, event) {
        (_, GiveEvent::Look) => S::Looking,
        (_, GiveEvent::Close) => S::Idle,
        (S::Looking, GiveEvent::Looked(Ok(p))) => match p.seat {
            Place::Free => S::Confirm {
                class: p.platform,
                name: p.name,
                replaces: Vec::new(),
            },
            Place::Taken {
                devices,
                move_after: None,
            } => S::Confirm {
                class: p.platform,
                name: p.name,
                replaces: devices,
            },
            Place::Taken { move_after, .. } => S::Failed(Problem::PlaceTaken { move_after }),
            Place::Wait { after } => S::Failed(Problem::PlaceWait { after }),
            Place::Reserved => S::Failed(Problem::PlaceReserved),
        },
        (S::Looking, GiveEvent::Looked(Err(p))) => S::Failed(p),
        (S::Confirm { class, name, .. }, GiveEvent::Confirm) => S::Connecting { class, name },
        (S::Connecting { class, name }, GiveEvent::Answered(Ok(()))) => S::Done { class, name },
        (S::Connecting { .. }, GiveEvent::Answered(Err(p))) => S::Failed(p),
        (state, _) => state,
    }
}

#[derive(Default)]
struct Held {
    state: GiveState,
    /// Set together with [`GiveState::Confirm`], taken by the confirmation.
    asked: Option<(String, Vec<Proof>)>,
}

/// What this device remembers about sharing.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    /// Devices hang on the purchase of this device, as far as it knows.
    connected: bool,
    /// When the purchase was last sent for them.
    renewed: i64,
    /// Which purchases that were ([`wire::purchases_mark`]), so a new one does not wait for the next day.
    sent: String,
}

/// What the list of connected devices shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Devices {
    #[default]
    Loading,
    /// The newest first. `leaving`: the one being removed right now.
    Shown {
        devices: Vec<Connected>,
        leaving: Option<String>,
    },
    Failed(Problem),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevicesEvent {
    Load,
    /// The answer to the newest question; an older one never gets here.
    Loaded(Result<Vec<Connected>, Problem>),
    Remove(String),
    Removed(String, Result<(), Problem>),
}

/// The only place the list changes.
pub fn reduce_devices(state: Devices, event: DevicesEvent) -> Devices {
    use Devices as S;
    match (state, event) {
        // A list on screen stays there while a newer one is on its way.
        (S::Failed(_), DevicesEvent::Load) => S::Loading,
        (state, DevicesEvent::Loaded(Ok(mut devices))) => {
            devices.sort_by_key(|d| std::cmp::Reverse(d.added));
            let leaving = match state {
                S::Shown { leaving, .. } => leaving,
                _ => None,
            };
            S::Shown { devices, leaving }
        }
        // A list on screen is worth more than the news that a newer one did not come.
        (S::Loading | S::Failed(_), DevicesEvent::Loaded(Err(p))) => S::Failed(p),
        (
            S::Shown {
                devices,
                leaving: None,
            },
            DevicesEvent::Remove(id),
        ) => S::Shown {
            leaving: devices.iter().any(|d| d.device_id == id).then_some(id),
            devices,
        },
        (S::Shown { mut devices, .. }, DevicesEvent::Removed(id, answer)) => {
            if answer.is_ok() {
                devices.retain(|d| d.device_id != id);
            }
            S::Shown {
                devices,
                leaving: None,
            }
        }
        (state, _) => state,
    }
}

#[derive(Default)]
struct HeldDevices {
    state: Devices,
    /// Raised by every question and by everything that changes the list itself: an answer from before is dropped.
    turn: u64,
}

/// The app's one [`Giver`]: a second one would not know what the first asked.
pub type OneGiver<T> = OnePerApp<Giver<T>>;

/// Nothing is asked without a purchase: the service could only answer that the request is wrong.
fn bought(proof: &[Proof]) -> Result<(), Problem> {
    if proof.is_empty() {
        Err(Problem::NoPurchase)
    } else {
        Ok(())
    }
}

/// One per app. No lock is held while a request is under way.
pub struct Giver<T> {
    service: Service<T>,
    store: Arc<dyn SecretStore>,
    held: Mutex<Held>,
    turn: AtomicU64,
    devices: Mutex<HeldDevices>,
}

impl<T: HttpTransport> Giver<T> {
    pub fn new(service: Service<T>, store: Arc<dyn SecretStore>) -> Self {
        Self {
            service,
            store,
            held: Mutex::default(),
            turn: AtomicU64::new(0),
            devices: Mutex::default(),
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn device(&self) -> Result<DeviceKey, Problem> {
        DeviceKey::load_or_create(self.store.as_ref()).map_err(|_| Problem::SecureStore)
    }

    pub fn state(&self) -> GiveState {
        self.held().state.clone()
    }

    /// Looks at the device behind a typed, scanned or opened code. `proof`: all current purchases of this device.
    pub async fn look(&self, text: &str, proof: Vec<Proof>) -> GiveState {
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut held = self.held();
            held.asked = None;
            held.state = reduce_give(std::mem::take(&mut held.state), GiveEvent::Look);
        }
        let code = codes::from_text(text).ok_or(Problem::NotACode);
        let looked = match (&code, &bought(&proof)) {
            (Err(p), _) | (_, Err(p)) => Err(*p),
            (Ok(code), Ok(())) => self.peek(code, &proof).await,
        };
        let mut held = self.held();
        if self.turn.load(Ordering::SeqCst) == turn {
            held.state = reduce_give(std::mem::take(&mut held.state), GiveEvent::Looked(looked));
            if let (GiveState::Confirm { .. }, Ok(code)) = (&held.state, code) {
                held.asked = Some((code, proof));
            }
        }
        held.state.clone()
    }

    /// Someone without a purchase scanned a code: it waits for half an hour while they buy, then [`Self::look`] goes on
    /// with the same text. Answers with the kind of the device. The state of the sheet stays as it is.
    pub async fn hold(&self, text: &str) -> Result<DeviceClass, Problem> {
        let code = codes::from_text(text).ok_or(Problem::NotACode)?;
        self.service
            .call::<wire::Waits>(&self.device()?, &wire::hold(&code))
            .await
            .map(|w| w.platform)
    }

    async fn peek(&self, code: &str, proof: &[Proof]) -> Result<wire::Peeked, Problem> {
        self.service
            .call(&self.device()?, &wire::peek(code, proof))
            .await
    }

    /// The owner said yes to what [`GiveState::Confirm`] shows; `replace` is the id of the device they chose from its
    /// list. In any other state nothing happens, nor while a choice is missing. Answers with what came of it, also when
    /// the sheet was closed meanwhile: the device is connected all the same.
    pub async fn confirm(&self, replace: Option<&str>) -> GiveState {
        let (turn, code, proof, replace, asked) = {
            let mut held = self.held();
            let GiveState::Confirm { replaces, .. } = &held.state else {
                return held.state.clone();
            };
            let replace = replaces
                .iter()
                .map(|d| d.device_id.clone())
                .find(|id| Some(id.as_str()) == replace);
            if replace.is_none() && !replaces.is_empty() {
                return held.state.clone();
            }
            let Some((code, proof)) = held.asked.take() else {
                return held.state.clone();
            };
            held.state = reduce_give(std::mem::take(&mut held.state), GiveEvent::Confirm);
            let turn = self.turn.load(Ordering::SeqCst);
            (turn, code, proof, replace, held.state.clone())
        };
        let replace = replace.as_deref();
        let mut answer = self.approve(&code, &proof, replace).await;
        if answer == Err(Problem::Unreachable) {
            // The answer may have been lost after the device was connected; asking again is safe.
            answer = self.approve(&code, &proof, replace).await;
        }
        if answer.is_ok() {
            self.note(|n| n.connected = true);
            // A list asked for before does not know this device.
            self.list().turn += 1;
        }
        let outcome = reduce_give(asked, GiveEvent::Answered(answer));
        let mut held = self.held();
        if self.turn.load(Ordering::SeqCst) == turn {
            held.state = outcome.clone();
        }
        outcome
    }

    async fn approve(
        &self,
        code: &str,
        proof: &[Proof],
        replace: Option<&str>,
    ) -> Result<(), Problem> {
        self.service
            .call::<wire::Done>(&self.device()?, &wire::approve(code, proof, replace))
            .await
            .and_then(|d| {
                if d.ok {
                    Ok(())
                } else {
                    Err(Problem::Unexpected)
                }
            })
    }

    /// The sheet was closed or the owner said no.
    pub fn close(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
        let mut held = self.held();
        held.asked = None;
        held.state = GiveState::Idle;
    }

    fn list(&self) -> MutexGuard<'_, HeldDevices> {
        self.devices.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The list as it stands. A host shows this, never the answer of a single call: answers overtake each other.
    pub fn devices(&self) -> Devices {
        self.list().state.clone()
    }

    fn step_devices(&self, event: DevicesEvent) -> Devices {
        let mut list = self.list();
        list.state = reduce_devices(std::mem::take(&mut list.state), event);
        list.state.clone()
    }

    /// [`Self::load`] is about to be called: "try again" shows at once that something happens.
    pub fn loading(&self) -> Devices {
        self.step_devices(DevicesEvent::Load)
    }

    /// Reads the list anew. The newest call counts, whatever order the answers come in.
    pub async fn load(&self, proof: &[Proof]) -> Devices {
        let turn = {
            let mut list = self.list();
            list.turn += 1;
            list.turn
        };
        self.step_devices(DevicesEvent::Load);
        let answer = self.ask_devices(proof).await;
        let some = answer.as_ref().ok().map(|devices| !devices.is_empty());
        let (state, newest) = {
            let mut list = self.list();
            let newest = list.turn == turn;
            if newest {
                list.state = reduce_devices(
                    std::mem::take(&mut list.state),
                    DevicesEvent::Loaded(answer),
                );
            }
            (list.state.clone(), newest)
        };
        if let (true, Some(some)) = (newest, some) {
            self.note(|n| n.connected = some);
        }
        state
    }

    async fn ask_devices(&self, proof: &[Proof]) -> Result<Vec<Connected>, Problem> {
        bought(proof)?;
        self.service
            .call::<wire::DeviceList>(&self.device()?, &wire::devices(proof))
            .await
            .map(|list| list.devices)
    }

    /// [`Self::remove`] is about to be called for `device`. `false`: one is being removed already, so nothing more is
    /// to be done.
    pub fn removing(&self, device: &str) -> bool {
        let mut list = self.list();
        let before = list.state.clone();
        list.state = reduce_devices(
            std::mem::take(&mut list.state),
            DevicesEvent::Remove(device.to_owned()),
        );
        list.state != before
    }

    /// Takes a device off the list; its place is free at once.
    pub async fn remove(&self, proof: &[Proof], device: &str) -> Result<(), Problem> {
        let answer = match self.ask_remove(proof, device).await {
            // Gone is gone.
            Err(Problem::UnknownDevice) => Ok(()),
            other => other,
        };
        let mut list = self.list();
        if answer.is_ok() {
            // A list asked for before still has it.
            list.turn += 1;
        }
        list.state = reduce_devices(
            std::mem::take(&mut list.state),
            DevicesEvent::Removed(device.to_owned(), answer),
        );
        answer
    }

    async fn ask_remove(&self, proof: &[Proof], device: &str) -> Result<(), Problem> {
        bought(proof)?;
        self.service
            .call::<wire::Done>(&self.device()?, &wire::remove(proof, device))
            .await
            .map(|_| ())
    }

    /// At start, for a monthly plan or more than one purchase: sends the current purchases so that connected devices
    /// live on, at most once a day; a new purchase or a renewed plan goes out at once. Someone who never connected a device sends nothing. Says whether the
    /// service took it.
    pub async fn renew(&self, proof: &[Proof]) -> bool {
        let Some(note) = self.read_note() else {
            return false;
        };
        let now = self.service.wall();
        // A time far in the future comes from a clock that was wrong then.
        let waited = note.renewed.saturating_sub(now) >= RENEW_EVERY
            || now >= note.renewed.saturating_add(RENEW_EVERY);
        let mark = wire::purchases_mark(proof);
        if !note.connected || proof.is_empty() || !(waited || note.sent != mark) {
            return false;
        }
        let Ok(device) = self.device() else {
            return false;
        };
        let answer = self
            .service
            .call::<wire::Renewed>(&device, &wire::renew(proof))
            .await;
        // A refusal counts as well: the same purchase is not sent again and again.
        self.note(|n| {
            n.renewed = now;
            n.sent = mark;
            if let Ok(answer) = &answer {
                n.connected = answer.connected > 0;
            }
        });
        answer.is_ok()
    }

    /// `None`: the store could not be read just now. That says nothing about connected devices; the next start asks again.
    fn read_note(&self) -> Option<Note> {
        match self.store.read(NOTE_NAME) {
            SecretRead::Missing => Some(Note::default()),
            SecretRead::Unreadable => None,
            // A damaged note forgot whether devices hang on this purchase, so the service is asked.
            SecretRead::Value(text) => Some(serde_json::from_str(&text).unwrap_or_else(|_| Note {
                connected: true,
                ..Note::default()
            })),
        }
    }

    fn note(&self, change: impl FnOnce(&mut Note)) {
        let Some(mut note) = self.read_note() else {
            return;
        };
        change(&mut note);
        if let Ok(text) = serde_json::to_string(&note) {
            self.store.set(NOTE_NAME, &text);
        }
    }
}
