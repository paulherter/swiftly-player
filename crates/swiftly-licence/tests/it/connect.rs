//! Both sides against the stand-in service: the cases of the plan ("Fertig, wenn", point 2).

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use futures_executor::block_on;
use futures_util::FutureExt;
use swiftly_accounts::{MemorySecretStore, SecretRead, SecretStore};
use swiftly_licence::call::Service;
use swiftly_licence::copy;
use swiftly_licence::device::{DeviceClass, KEY_NAME, shown_name};
use swiftly_licence::give::{Devices, GiveState, Giver, NOTE_NAME};
use swiftly_licence::receive::{LICENCE_NAME, OneReceiver, ReceiveState, Receiver};
use swiftly_licence::standing::{Lapse, Standing};
use swiftly_licence::wire::{Again, Connected, Problem, Proof};
use swiftly_net::Timer;
use swiftly_runtime::clock::{Clock, FakeClock};

use crate::shop::{DAY, Shop, end_with_grace, licence, trust};

const START: i64 = 1_798_000_000;

type Hook = Box<dyn Fn() + Send + Sync>;

/// Sleeping moves the clock of the device and of the service, then lets the test act.
struct Sleep {
    clock: FakeClock,
    shop: Shop,
    then: std::sync::Mutex<Option<Hook>>,
}

impl Timer for Sleep {
    fn sleep(&self, d: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        self.clock.advance(d);
        self.shop.with(|i| i.now += d.as_secs() as i64);
        if let Some(f) = self.then.lock().unwrap().as_ref() {
            f();
        }
        Box::pin(std::future::ready(()))
    }
}

struct World {
    shop: Shop,
}

struct NewDevice {
    run: Receiver<Shop>,
    store: Arc<MemorySecretStore>,
    sleep: Arc<Sleep>,
    /// Seconds the clock of this device is wrong.
    off: Arc<AtomicI64>,
}

impl World {
    fn new() -> Self {
        let shop = Shop::default();
        shop.with(|i| i.now = START);
        Self { shop }
    }

    /// The wall clock of a device that is `off` seconds wrong.
    fn service(&self, off: i64) -> Service<Shop> {
        self.service_with(&Arc::new(AtomicI64::new(off)))
    }

    fn service_with(&self, off: &Arc<AtomicI64>) -> Service<Shop> {
        let (shop, off) = (self.shop.clone(), Arc::clone(off));
        let wall = Arc::new(move || shop.with(|i| i.now) + off.load(Ordering::SeqCst));
        Service::new(self.shop.clone(), "http://localhost:8790", wall).unwrap()
    }

    fn device_with(
        &self,
        class: DeviceClass,
        store: Arc<MemorySecretStore>,
        off: i64,
    ) -> NewDevice {
        self.device_named(None, class, store, off)
    }

    fn device_named(
        &self,
        name: Option<&str>,
        class: DeviceClass,
        store: Arc<MemorySecretStore>,
        off: i64,
    ) -> NewDevice {
        let clock = FakeClock::new();
        let sleep = Arc::new(Sleep {
            clock: clock.clone(),
            shop: self.shop.clone(),
            then: Default::default(),
        });
        let off = Arc::new(AtomicI64::new(off));
        let run = Receiver::new(
            self.service_with(&off),
            Arc::clone(&store) as Arc<dyn SecretStore>,
            class,
            name,
            trust(),
            Arc::new(clock) as Arc<dyn Clock>,
            Arc::clone(&sleep) as Arc<dyn Timer>,
        );
        NewDevice {
            run,
            store,
            sleep,
            off,
        }
    }

    fn device(&self, class: DeviceClass) -> NewDevice {
        self.device_with(class, Arc::new(MemorySecretStore::new()), 0)
    }

    fn owner(&self) -> Giver<Shop> {
        Giver::new(self.service(0), Arc::new(MemorySecretStore::new()))
    }

    fn pass(&self, seconds: i64) {
        self.shop.with(|i| i.now += seconds);
    }

    /// The whole way for one device.
    fn connect(&self, owner: &Giver<Shop>, device: &NewDevice, name: &str) {
        let code = device.code();
        assert!(matches!(
            block_on(owner.look(&code, apple(name))),
            GiveState::Confirm { .. }
        ));
        assert!(matches!(
            block_on(owner.confirm(None)),
            GiveState::Done { .. }
        ));
        assert_eq!(block_on(device.run.wait()), ReceiveState::Done);
    }
}

impl NewDevice {
    fn code(&self) -> String {
        match block_on(self.run.open()) {
            ReceiveState::Showing { code } => code,
            other => panic!("no code: {other:?}"),
        }
    }

    fn supporter(&self) -> bool {
        self.run.standing().unwrap().is_supporter()
    }

    fn lapse(&self) -> Option<Lapse> {
        match self.run.standing().unwrap() {
            Standing::Lapsed { why, .. } => Some(why),
            _ => None,
        }
    }

    fn check(&self) {
        block_on(self.run.check()).unwrap();
    }

    /// One start of the app: whether the service was asked.
    fn asks(&self, w: &World) -> bool {
        let before = w.shop.calls("/licence/status");
        self.check();
        w.shop.calls("/licence/status") > before
    }

    /// Two starts on each of `days` days; the days (from 1) on which the service was asked. Never twice on one.
    fn asked_on(&self, w: &World, days: i64) -> Vec<i64> {
        let mut asked = Vec::new();
        for day in 1..=days {
            w.pass(DAY);
            if self.asks(w) {
                asked.push(day);
            }
            assert!(!self.asks(w), "asked twice on day {day}");
        }
        asked
    }
}

fn apple(name: &str) -> Vec<Proof> {
    vec![Proof::Apple {
        transaction: name.into(),
    }]
}

/// The list as the service has it now.
pub fn listed<T: swiftly_net::HttpTransport>(owner: &Giver<T>, proof: &[Proof]) -> Vec<Connected> {
    match block_on(owner.load(proof)) {
        Devices::Shown { devices, .. } => devices,
        other => panic!("no list: {other:?}"),
    }
}

fn confirm(class: DeviceClass) -> GiveState {
    GiveState::Confirm {
        class,
        name: None,
        replaces: Vec::new(),
    }
}

#[test]
fn a_device_is_connected_after_the_owner_saw_its_kind_and_said_yes() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Windows));
    let code = pc.code();
    assert!(!pc.supporter());
    assert_eq!(
        block_on(owner.look(
            &format!("https://swiftlyplayer.com/t#{code}"),
            apple("apple-1")
        )),
        confirm(DeviceClass::Windows)
    );
    // Looking connects nothing.
    assert_eq!(w.shop.calls("/transfer/approve"), 0);
    assert_eq!(
        block_on(owner.confirm(None)),
        GiveState::Done {
            class: DeviceClass::Windows,
            name: None,
        }
    );
    assert_eq!(block_on(pc.run.wait()), ReceiveState::Done);
    assert!(pc.supporter());
    // Flight mode, years later, after a restart.
    w.shop.with(|i| i.offline = true);
    w.pass(5 * 365 * DAY);
    let again = w.device_with(DeviceClass::Windows, Arc::clone(&pc.store), 0);
    again.check();
    assert!(again.supporter());
}

#[test]
fn confirming_without_a_question_on_screen_does_nothing() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    assert_eq!(block_on(owner.confirm(None)), GiveState::Idle);
    let code = pc.code();
    block_on(owner.look(&code, apple("apple-1")));
    owner.close();
    assert_eq!(block_on(owner.confirm(None)), GiveState::Idle);
    assert_eq!(w.shop.calls("/transfer/approve"), 0);
}

#[test]
fn a_page_that_stays_open_shows_the_next_code() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    let first = pc.code();
    let ReceiveState::Showing { code: next } = block_on(pc.run.wait_or_renew()) else {
        panic!("no new code");
    };
    assert_ne!(first, next);
    assert_eq!(pc.run.left(), Some(Duration::from_secs(300)));
    assert!(matches!(
        block_on(owner.look(&next, apple("apple-1"))),
        GiveState::Confirm { .. }
    ));
    assert!(matches!(
        block_on(owner.confirm(None)),
        GiveState::Done { .. }
    ));
    assert_eq!(block_on(pc.run.wait_or_renew()), ReceiveState::Done);
}

#[test]
fn a_scanned_code_waits_while_its_owner_buys() {
    let w = World::new();
    let (owner, pc) = (Arc::new(w.owner()), w.device(DeviceClass::Windows));
    let code = pc.code();
    assert_eq!(block_on(owner.hold("nope")), Err(Problem::NotACode));
    assert_eq!(block_on(owner.hold("ZZZZ-ZZZZ")), Err(Problem::UnknownCode));
    assert_eq!(block_on(owner.hold(&code)), Ok(DeviceClass::Windows));
    assert_eq!(owner.state(), GiveState::Idle);
    // Without a purchase the code gets no further.
    assert_eq!(
        block_on(owner.look(&code, vec![])),
        GiveState::Failed(Problem::NoPurchase)
    );
    // The computer waits all the while. After twenty minutes the purchase is through.
    let (shop, buyer, bought) = (w.shop.clone(), Arc::clone(&owner), code.clone());
    let paid = shop.with(|i| i.now) + 1200;
    *pc.sleep.then.lock().unwrap() = Some(Box::new(move || {
        if shop.with(|i| i.now) != paid {
            return;
        }
        shop.sell("apple-1", None);
        // The phone is a device of its own: its answers do not run inside the computer's waiting.
        std::thread::scope(|phone| {
            phone.spawn(|| {
                assert!(matches!(
                    block_on(buyer.look(&bought, apple("apple-1"))),
                    GiveState::Confirm { .. }
                ));
                assert!(matches!(
                    block_on(buyer.confirm(None)),
                    GiveState::Done { .. }
                ));
            });
        });
    }));
    assert_eq!(block_on(pc.run.wait_or_renew()), ReceiveState::Done);
    assert_eq!(
        w.shop.calls("/transfer/open"),
        1,
        "the scanned code was thrown away"
    );
}

#[test]
fn a_code_runs_out_after_five_minutes_on_both_sides() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    let code = pc.code();
    assert_eq!(pc.run.left(), Some(Duration::from_secs(300)));
    assert_eq!(
        block_on(pc.run.wait()),
        ReceiveState::Failed(Problem::CodeExpired)
    );
    assert_eq!(
        block_on(owner.look(&code, apple("apple-1"))),
        GiveState::Failed(Problem::CodeExpired)
    );
    assert!(!pc.supporter());
    // A new code works.
    w.connect(&owner, &pc, "apple-1");
}

#[test]
fn a_code_counts_once() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    w.shop.sell("apple-2", None);
    let pc = w.device(DeviceClass::Linux);
    let (one, two) = (w.owner(), w.owner());
    let code = pc.code();
    block_on(one.look(&code, apple("apple-1")));
    block_on(two.look(&code, apple("apple-2")));
    assert!(matches!(
        block_on(one.confirm(None)),
        GiveState::Done { .. }
    ));
    assert_eq!(
        block_on(two.confirm(None)),
        GiveState::Failed(Problem::CodeUsed)
    );
}

#[test]
fn guessing_codes_ends_in_a_pause() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let owner = w.owner();
    for i in 0..10 {
        assert_eq!(
            block_on(owner.look(&format!("ZZZZ000{i}"), apple("apple-1"))),
            GiveState::Failed(Problem::UnknownCode)
        );
    }
    assert_eq!(
        block_on(owner.look("ZZZZZZZZ", apple("apple-1"))),
        GiveState::Failed(Problem::TooManyTries {
            retry_after: Some(600)
        })
    );
    // What is no code is not even asked.
    let before = w.shop.calls("/transfer/peek");
    assert_eq!(
        block_on(owner.look("hello", apple("apple-1"))),
        GiveState::Failed(Problem::NotACode)
    );
    assert_eq!(w.shop.calls("/transfer/peek"), before);
}

#[test]
fn a_purchase_that_does_not_count_connects_nothing() {
    let w = World::new();
    w.shop.sell("refunded", None);
    w.shop.change("refunded", |p| p.refunded = true);
    w.shop.sell("sandbox", None);
    w.shop.change("sandbox", |p| p.sandbox = true);
    w.shop.sell("over", Some(START - 1));
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    let code = pc.code();
    for (name, want) in [
        ("made-up", Problem::ProofRefused),
        ("refunded", Problem::Refunded),
        ("sandbox", Problem::TestPurchase),
        ("over", Problem::Ended),
    ] {
        assert_eq!(
            block_on(owner.look(&code, apple(name))),
            GiveState::Failed(want),
            "{name}"
        );
    }
    assert_eq!(
        block_on(owner.look(&code, Vec::new())),
        GiveState::Failed(Problem::NoPurchase)
    );
    assert!(!pc.supporter());
}

fn web(name: &str) -> Vec<Proof> {
    vec![Proof::Web { key: name.into() }]
}

#[test]
fn a_purchase_of_the_website_connects_lists_and_removes_devices() {
    let w = World::new();
    w.shop.sell("web-1", None);
    // An iPhone as well: the App Store knows nothing of this purchase.
    let (owner, phone, pc) = (
        w.owner(),
        w.device(DeviceClass::Iphone),
        w.device(DeviceClass::Windows),
    );
    for (device, class) in [(&phone, DeviceClass::Iphone), (&pc, DeviceClass::Windows)] {
        let code = device.code();
        assert_eq!(block_on(owner.look(&code, web("web-1"))), confirm(class));
        assert_eq!(
            block_on(owner.confirm(None)),
            GiveState::Done { class, name: None }
        );
        assert_eq!(block_on(device.run.wait()), ReceiveState::Done);
        assert!(device.supporter());
    }
    let list = listed(&owner, &web("web-1"));
    assert_eq!(list.len(), 2);
    let gone = list
        .iter()
        .find(|d| d.platform == DeviceClass::Windows)
        .unwrap();
    block_on(owner.remove(&web("web-1"), &gone.device_id)).unwrap();
    assert_eq!(listed(&owner, &web("web-1")).len(), 1);
}

#[test]
fn a_purchase_of_the_website_that_does_not_count_connects_nothing() {
    let w = World::new();
    w.shop.sell("web-refunded", None);
    w.shop.change("web-refunded", |p| p.refunded = true);
    w.shop.sell("web-over", Some(START - 1));
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    let code = pc.code();
    for (name, want) in [
        ("web-made-up", Problem::ProofRefused),
        ("web-refunded", Problem::Refunded),
        ("web-over", Problem::Ended),
    ] {
        assert_eq!(
            block_on(owner.look(&code, web(name))),
            GiveState::Failed(want),
            "{name}"
        );
    }
    assert_eq!(w.shop.calls("/transfer/approve"), 0);
    assert!(!pc.supporter());
}

#[test]
fn a_store_purchase_speaks_before_one_of_the_website() {
    let w = World::new();
    w.shop.sell("web-1", None);
    w.shop.sell("play-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    let play = vec![Proof::Play {
        json: "play-1".into(),
        signature: "s".into(),
    }];
    let both = [web("web-1"), play.clone()].concat();
    let code = pc.code();
    assert_eq!(
        block_on(owner.look(&code, both)),
        confirm(DeviceClass::Linux)
    );
    block_on(owner.confirm(None));
    assert_eq!(listed(&owner, &play).len(), 1);
    assert!(listed(&owner, &web("web-1")).is_empty());
}

#[test]
fn one_running_purchase_among_several_is_enough() {
    let w = World::new();
    w.shop.sell("over", Some(START - 1));
    w.shop.sell("lifetime", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    let code = pc.code();
    let both = [apple("over"), apple("lifetime")].concat();
    assert_eq!(
        block_on(owner.look(&code, both)),
        confirm(DeviceClass::Linux)
    );
}

/// The devices the question offers to replace.
fn offered(state: &GiveState) -> Vec<String> {
    match state {
        GiveState::Confirm { replaces, .. } => {
            replaces.iter().map(|d| d.device_id.clone()).collect()
        }
        other => panic!("no question: {other:?}"),
    }
}

#[test]
fn a_second_device_of_a_kind_connects_without_a_choice() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let owner = w.owner();
    let (one, two) = (
        w.device(DeviceClass::Windows),
        w.device(DeviceClass::Windows),
    );
    w.connect(&owner, &one, "apple-1");
    let code = two.code();
    assert_eq!(
        block_on(owner.look(&code, apple("apple-1"))),
        confirm(DeviceClass::Windows)
    );
    assert!(matches!(
        block_on(owner.confirm(None)),
        GiveState::Done { .. }
    ));
    assert_eq!(block_on(two.run.wait()), ReceiveState::Done);
    w.pass(30 * DAY);
    one.check();
    assert!(one.supporter() && two.supporter());
    assert_eq!(listed(&owner, &apple("apple-1")).len(), 2);
}

#[test]
fn the_owner_chooses_which_device_the_third_one_replaces() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let owner = w.owner();
    let windows = || w.device(DeviceClass::Windows);
    let (one, two, three, four, five) = (windows(), windows(), windows(), windows(), windows());
    w.connect(&owner, &one, "apple-1");
    w.pass(DAY);
    w.connect(&owner, &two, "apple-1");
    // Another kind is never offered.
    w.connect(&owner, &w.device(DeviceClass::Linux), "apple-1");
    w.pass(DAY);

    let asked = block_on(owner.look(&three.code(), apple("apple-1")));
    let choice = offered(&asked);
    assert_eq!(choice.len(), 2);
    // Without a choice from this list nothing is sent and the question stays.
    let sent = w.shop.calls("/transfer/approve");
    assert_eq!(block_on(owner.confirm(None)), asked);
    assert_eq!(block_on(owner.confirm(Some("somebody"))), asked);
    assert_eq!(w.shop.calls("/transfer/approve"), sent);
    let moved = w.shop.with(|i| i.now);
    // The answer gets lost: asked again, the same device leaves and no other.
    w.shop.with(|i| i.lose_next_answer = true);
    assert!(matches!(
        block_on(owner.confirm(Some(&choice[1]))),
        GiveState::Done { .. }
    ));
    assert_eq!(block_on(three.run.wait()), ReceiveState::Done);
    // The device before hears of it at its next question; the one not chosen lives on.
    assert!(two.supporter());
    w.pass(28 * DAY);
    for device in [&one, &two, &three] {
        device.check();
    }
    w.pass(DAY);
    two.check();
    assert_eq!(two.lapse(), Some(Lapse::Removed));
    assert!(one.supporter() && three.supporter());

    // Each place moves once in 30 days: one more goes, the next has to wait, and the date is named.
    let choice = offered(&block_on(owner.look(&four.code(), apple("apple-1"))));
    assert_eq!(
        choice[0],
        listed(&owner, &apple("apple-1")).last().unwrap().device_id
    );
    block_on(owner.confirm(Some(&choice[0])));
    assert_eq!(
        block_on(owner.look(&five.code(), apple("apple-1"))),
        GiveState::Failed(Problem::PlaceTaken {
            move_after: Some(moved + 30 * DAY)
        })
    );
    w.pass(DAY);
    let choice = offered(&block_on(owner.look(&five.code(), apple("apple-1"))));
    assert!(matches!(
        block_on(owner.confirm(Some(&choice[0]))),
        GiveState::Done { .. }
    ));
}

#[test]
fn a_place_taken_in_between_is_not_replaced_unasked() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (one, two) = (w.owner(), w.owner());
    let linux = || w.device(DeviceClass::Linux);
    let (first, a, b) = (linux(), linux(), linux());
    w.connect(&one, &first, "apple-1");
    let (code_a, code_b) = (a.code(), b.code());
    block_on(one.look(&code_a, apple("apple-1")));
    block_on(two.look(&code_b, apple("apple-1")));
    assert!(matches!(
        block_on(two.confirm(None)),
        GiveState::Done { .. }
    ));
    assert_eq!(
        block_on(one.confirm(None)),
        GiveState::Failed(Problem::PlaceTaken { move_after: None })
    );
}

#[test]
fn a_kind_that_has_it_through_the_store_is_not_connected() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, ipad) = (w.owner(), w.device(DeviceClass::Ipad));
    let code = ipad.code();
    assert_eq!(
        block_on(owner.look(&code, apple("apple-1"))),
        GiveState::Failed(Problem::PlaceReserved)
    );
}

#[test]
fn removing_a_device_frees_the_place_at_once() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let owner = w.owner();
    let (old, new) = (w.device(DeviceClass::Linux), w.device(DeviceClass::Linux));
    w.connect(&owner, &old, "apple-1");
    let list = listed(&owner, &apple("apple-1"));
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].platform, DeviceClass::Linux);
    block_on(owner.remove(&apple("apple-1"), &list[0].device_id)).unwrap();
    // Someone else was faster: still fine.
    block_on(owner.remove(&apple("apple-1"), &list[0].device_id)).unwrap();
    w.pass(30 * DAY);
    old.check();
    assert_eq!(old.lapse(), Some(Lapse::Removed));
    assert!(!old.store.get(LICENCE_NAME).unwrap().contains("SS3-"));
    w.connect(&owner, &new, "apple-1");
    // With both places taken, one removed makes room for the next without a question.
    let (other, next) = (w.device(DeviceClass::Linux), w.device(DeviceClass::Linux));
    w.connect(&owner, &other, "apple-1");
    let last = listed(&owner, &apple("apple-1")).remove(0).device_id;
    block_on(owner.remove(&apple("apple-1"), &last)).unwrap();
    assert_eq!(
        block_on(owner.look(&next.code(), apple("apple-1"))),
        confirm(DeviceClass::Linux)
    );
    owner.close();
    // The removed device does not ask any more, and a new connection brings it back.
    let asked = w.shop.calls("/licence/status");
    w.pass(90 * DAY);
    old.check();
    assert_eq!(w.shop.calls("/licence/status"), asked);
}

#[test]
fn a_connected_device_can_leave() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    w.shop.with(|i| i.offline = true);
    assert_eq!(block_on(pc.run.leave()), Err(Problem::Unreachable));
    assert!(pc.supporter());
    w.shop.with(|i| i.offline = false);
    assert_eq!(block_on(pc.run.leave()), Ok(Standing::None));
    assert!(listed(&owner, &apple("apple-1")).is_empty());
}

#[test]
fn a_copied_licence_is_worth_nothing() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    let text = pc.store.get(LICENCE_NAME).unwrap();
    // Without any device key, and with that of another device.
    for own_key in [false, true] {
        let other = w.device(DeviceClass::Linux);
        if own_key {
            other.code();
            assert_ne!(other.store.get(KEY_NAME), pc.store.get(KEY_NAME));
        }
        other.store.set(LICENCE_NAME, &text);
        assert!(!other.supporter());
    }
}

/// The stored record with another licence text in it.
fn with_key(record: &str, change: impl Fn(&str) -> String) -> String {
    let mut v: serde_json::Value = serde_json::from_str(record).unwrap();
    let key = v["key"].as_str().unwrap().to_owned();
    v["key"] = change(&key).into();
    v.to_string()
}

#[test]
fn a_licence_that_cannot_be_read_does_not_count_and_is_never_deleted() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    let good = pc.store.get(LICENCE_NAME).unwrap();
    let device = swiftly_licence::device::DeviceKey::load(pc.store.as_ref())
        .unwrap()
        .unwrap()
        .id()
        .to_hex();
    // Signed with a key this version does not know yet, damaged, for another device.
    let texts = [
        licence(2, "apple-1", &device, None, false),
        "SS3-DAMAGED".to_owned(),
        licence(1, "apple-1", &"ab".repeat(16), None, false),
    ];
    for text in texts {
        pc.store
            .set(LICENCE_NAME, &with_key(&good, |_| text.clone()));
        assert!(!pc.supporter(), "{text}");
        w.pass(40 * DAY);
        pc.check();
        assert!(!pc.supporter(), "{text}");
        assert!(
            pc.store.get(LICENCE_NAME).unwrap().contains(&text),
            "{text} was deleted"
        );
        // The version that can read it finds everything as it was.
        let kept = pc.store.get(LICENCE_NAME).unwrap();
        let key = serde_json::from_str::<serde_json::Value>(&good).unwrap()["key"].clone();
        pc.store.set(
            LICENCE_NAME,
            &with_key(&kept, |_| key.as_str().unwrap().to_owned()),
        );
        assert!(pc.supporter(), "{text}");
    }
    // A record of a later version, in a form this one does not know.
    pc.store.set(LICENCE_NAME, "{\"later\":true}");
    assert!(!pc.supporter());
    pc.check();
    assert_eq!(
        pc.store.get(LICENCE_NAME).as_deref(),
        Some("{\"later\":true}")
    );
    // Connecting anew works in any case.
    w.connect(&owner, &pc, "apple-1");
    assert!(pc.supporter());
}

#[test]
fn an_answer_about_the_licence_before_does_not_end_the_new_one() {
    let w = World::new();
    w.shop.sell("old", None);
    w.shop.sell("new", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "old");
    let list = listed(&owner, &apple("old"));
    block_on(owner.remove(&apple("old"), &list[0].device_id)).unwrap();
    w.pass(30 * DAY);
    // While the question about "old" is under way, the device is connected with "new".
    let new = {
        let other = w.device_with(DeviceClass::Linux, Arc::new(copy_of(&pc.store)), 0);
        w.connect(&owner, &other, "new");
        other.store.get(LICENCE_NAME).unwrap()
    };
    let store = Arc::clone(&pc.store);
    let text = new.clone();
    w.shop.with(|i| {
        i.meanwhile = Some(Box::new(move || store.set(LICENCE_NAME, &text)));
    });
    pc.check();
    assert!(pc.supporter(), "\"removed\" was about the licence before");
    assert_eq!(pc.lapse(), None);
}

#[test]
fn an_app_has_one_receiver_per_service() {
    let w = World::new();
    let one = OneReceiver::default();
    let make = || Some(w.device(DeviceClass::Linux).run);
    let first = one.get("a", make).unwrap();
    assert!(Arc::ptr_eq(&first, &one.get("a", || None).unwrap()));
    assert!(!Arc::ptr_eq(&first, &one.get("b", make).unwrap()));
}

fn copy_of(store: &MemorySecretStore) -> MemorySecretStore {
    let copy = MemorySecretStore::new();
    for name in [KEY_NAME, LICENCE_NAME] {
        if let Some(text) = store.get(name) {
            copy.set(name, &text);
        }
    }
    copy
}

#[test]
fn a_photographed_code_gives_the_licence_to_nobody_else() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc, thief) = (
        w.owner(),
        w.device(DeviceClass::Linux),
        w.device(DeviceClass::Linux),
    );
    let code = pc.code();
    block_on(owner.look(&code, apple("apple-1")));
    block_on(owner.confirm(None));
    // The thief asks for the code of the other device with its own key.
    let key = swiftly_licence::device::DeviceKey::load_or_create(thief.store.as_ref()).unwrap();
    let asked = block_on(w.service(0).call::<swiftly_licence::wire::Polled>(
        &key,
        &swiftly_licence::wire::poll(&code, &key.id()),
    ));
    assert!(matches!(asked, Err(Problem::UnknownCode)));
    assert_eq!(block_on(pc.run.wait()), ReceiveState::Done);
}

#[test]
fn a_dead_service_takes_nothing_away_and_says_so_when_connecting() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc, tv) = (
        w.owner(),
        w.device(DeviceClass::Linux),
        w.device(DeviceClass::AndroidTv),
    );
    w.connect(&owner, &pc, "apple-1");
    w.pass(30 * DAY);
    for off in [true, false] {
        w.shop.with(|i| {
            i.offline = off;
            i.unavailable = !off;
        });
        pc.check();
        assert!(pc.supporter());
        assert_eq!(
            block_on(tv.run.open()),
            ReceiveState::Failed(Problem::Unreachable)
        );
        assert_eq!(
            block_on(owner.look("ABCD0001", apple("apple-1"))),
            GiveState::Failed(Problem::Unreachable)
        );
        w.pass(DAY);
    }
}

#[test]
fn a_redirect_is_no_answer_of_the_service() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    w.pass(30 * DAY);
    for status in [301, 302, 303, 307, 308] {
        w.shop.with(|i| i.redirect = Some(status));
        assert_eq!(
            block_on(owner.look("ABCD0001", apple("apple-1"))),
            GiveState::Failed(Problem::Unreachable),
            "{status}"
        );
        pc.check();
        assert!(pc.supporter(), "{status}");
    }
}

#[test]
fn a_lost_answer_to_the_confirmation_is_asked_again() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    let code = pc.code();
    block_on(owner.look(&code, apple("apple-1")));
    w.shop.with(|i| i.lose_next_answer = true);
    assert!(matches!(
        block_on(owner.confirm(None)),
        GiveState::Done { .. }
    ));
    assert_eq!(w.shop.calls("/transfer/approve"), 2);
    // The same for the licence on its way to the new device.
    w.shop.with(|i| i.lose_next_answer = true);
    assert_eq!(block_on(pc.run.wait()), ReceiveState::Done);
}

#[test]
fn a_monthly_plan_runs_out_after_its_grace_and_comes_back_with_the_renewal() {
    let w = World::new();
    let end = START + 30 * DAY;
    w.shop.sell("month", Some(end));
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "month");
    w.shop.with(|i| i.offline = true);
    // Paid until `end`, then the grace.
    w.shop.with(|i| i.now = end_with_grace(end) - 1);
    assert!(pc.supporter());
    w.pass(1);
    assert_eq!(pc.lapse(), Some(Lapse::Expired));
    // The service agrees; the licence stays and is asked for again.
    w.shop.with(|i| i.offline = false);
    pc.check();
    assert_eq!(pc.lapse(), Some(Lapse::Expired));
    // Renewed late: the owner opens the app, then the connected device asks.
    let next = w.shop.with(|i| i.now) + 30 * DAY;
    w.shop.change("month", |p| p.period_end = Some(next));
    assert!(block_on(owner.renew(&apple("month"))));
    w.pass(DAY);
    pc.check();
    assert!(pc.supporter());
}

#[test]
fn a_renewal_in_time_is_not_noticed_at_all() {
    let w = World::new();
    w.shop.sell("month", Some(START + 30 * DAY));
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "month");
    for day in 1..=365 {
        w.pass(DAY);
        // The store renews at the end of every 30 days.
        let paid = START + (day / 30 + 1) * 30 * DAY;
        w.shop.change("month", |p| p.period_end = Some(paid));
        assert!(pc.supporter(), "day {day}");
        pc.check();
        assert!(pc.supporter(), "day {day}");
    }
    // About once per period, not once per day.
    let asked = w.shop.calls("/licence/status");
    assert!((12..=15).contains(&asked), "{asked}");
}

#[test]
fn a_refund_ends_it_at_the_next_question_and_can_be_taken_back() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    w.shop.change("apple-1", |p| p.refunded = true);
    pc.check();
    w.pass(30 * DAY - 1);
    pc.check();
    assert!(pc.supporter(), "the last answer still holds");
    w.pass(1);
    pc.check();
    assert_eq!(pc.lapse(), Some(Lapse::Refunded));
    w.shop.change("apple-1", |p| p.refunded = false);
    w.pass(DAY);
    pc.check();
    assert!(pc.supporter());
}

#[test]
fn a_clock_turned_back_does_not_bring_a_plan_back() {
    let w = World::new();
    let end = START + 30 * DAY;
    w.shop.sell("month", Some(end));
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "month");
    w.shop.with(|i| {
        i.offline = true;
        i.now = end + 20 * DAY;
    });
    assert!(!pc.supporter());
    w.shop.with(|i| i.now = START);
    assert!(!pc.supporter());
}

#[test]
fn a_device_with_a_wrong_clock_connects_and_its_code_lives_as_long() {
    let w = World::new();
    w.shop.sell("month", Some(START + 30 * DAY));
    let owner = w.owner();
    // A TV that woke up in 1970.
    let tv = w.device_with(
        DeviceClass::AndroidTv,
        Arc::new(MemorySecretStore::new()),
        -START,
    );
    w.connect(&owner, &tv, "month");
    assert!(tv.supporter());
    // The time is asked for once, not with every request.
    assert_eq!(w.shop.calls("/transfer/open"), 2);
    assert_eq!(w.shop.calls("/transfer/poll"), 1);
}

#[test]
fn closing_the_screen_ends_the_wait() {
    let w = World::new();
    let pc = w.device(DeviceClass::Linux);
    pc.code();
    let run = Arc::new(pc.run);
    let closing = Arc::clone(&run);
    *pc.sleep.then.lock().unwrap() = Some(Box::new(move || closing.close()));
    assert_eq!(block_on(run.wait()), ReceiveState::Idle);
    assert_eq!(w.shop.calls("/transfer/poll"), 0);
    *pc.sleep.then.lock().unwrap() = None;
}

/// A secure store that is locked for a while; what is in it stays.
#[derive(Default)]
struct Locking {
    inner: MemorySecretStore,
    locked: std::sync::atomic::AtomicBool,
}

impl SecretStore for Locking {
    fn get(&self, name: &str) -> Option<String> {
        match self.read(name) {
            SecretRead::Value(v) => Some(v),
            _ => None,
        }
    }
    fn read(&self, name: &str) -> SecretRead {
        // Only the note: the key of the device has its own test.
        if name == NOTE_NAME && self.locked.load(Ordering::SeqCst) {
            SecretRead::Unreadable
        } else {
            self.inner.read(name)
        }
    }
    fn set(&self, name: &str, value: &str) {
        self.inner.set(name, value);
    }
    fn remove(&self, name: &str) {
        self.inner.remove(name);
    }
}

#[test]
fn a_store_that_cannot_be_read_never_forgets_the_connected_devices() {
    let w = World::new();
    w.shop.sell("month", Some(START + 60 * DAY));
    let store = Arc::new(Locking::default());
    let owner = Giver::new(w.service(0), Arc::clone(&store) as Arc<dyn SecretStore>);
    let pc = w.device(DeviceClass::Linux);
    w.connect(&owner, &pc, "month");
    assert!(block_on(owner.renew(&apple("month"))));
    let before = store.inner.get(NOTE_NAME);
    w.pass(DAY);
    store.locked.store(true, Ordering::SeqCst);
    assert!(!block_on(owner.renew(&apple("month"))));
    assert_eq!(listed(&owner, &apple("month")).len(), 1);
    assert_eq!(
        store.inner.get(NOTE_NAME),
        before,
        "nothing written over it"
    );
    // The next start can read again.
    store.locked.store(false, Ordering::SeqCst);
    assert!(block_on(owner.renew(&apple("month"))));
}

#[test]
fn a_damaged_note_asks_the_service_instead_of_forgetting() {
    let w = World::new();
    w.shop.sell("month", Some(START + 60 * DAY));
    let store = Arc::new(MemorySecretStore::new());
    let owner = Giver::new(w.service(0), Arc::clone(&store) as Arc<dyn SecretStore>);
    store.set(NOTE_NAME, "{\"connec");
    assert!(block_on(owner.renew(&apple("month"))));
    // Nothing hangs on it, says the service: from now on it stays quiet.
    w.pass(DAY);
    assert!(!block_on(owner.renew(&apple("month"))));
}

#[test]
fn a_sheet_closed_while_connecting_still_hears_what_came_of_it() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (Arc::new(w.owner()), w.device(DeviceClass::Linux));
    block_on(owner.look(&pc.code(), apple("apple-1")));
    let closing = Arc::clone(&owner);
    w.shop
        .with(|i| i.meanwhile = Some(Box::new(move || closing.close())));
    assert!(matches!(
        block_on(owner.confirm(None)),
        GiveState::Done { .. }
    ));
    assert_eq!(
        owner.state(),
        GiveState::Idle,
        "the closed sheet stays closed"
    );
    assert_eq!(listed(&owner, &apple("apple-1")).len(), 1);
}

#[test]
fn an_older_answer_never_brings_a_removed_device_back() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (Arc::new(w.owner()), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    let list = listed(&owner, &apple("apple-1"));
    let id = list[0].device_id.clone();
    // The list is read; before its answer arrives the device is removed.
    let (other, gone) = (Arc::clone(&owner), id.clone());
    w.shop.with(|i| {
        i.late = Some(Box::new(move || {
            assert!(other.removing(&gone));
            assert!(!other.removing(&gone), "one tap is enough");
            // Inside the answer to the list, so not with `block_on`; the shop answers at once.
            let answer = other.remove(&apple("apple-1"), &gone).now_or_never();
            assert_eq!(answer, Some(Ok(())));
        }));
    });
    let empty = Devices::Shown {
        devices: Vec::new(),
        leaving: None,
    };
    assert_eq!(block_on(owner.load(&apple("apple-1"))), empty);
    assert_eq!(owner.devices(), empty);
}

#[test]
fn a_list_on_screen_outlives_a_failed_question_and_trying_again_shows() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.shop.with(|i| i.offline = true);
    let failed = Devices::Failed(Problem::Unreachable);
    assert_eq!(block_on(owner.load(&apple("apple-1"))), failed);
    assert_eq!(owner.loading(), Devices::Loading);
    assert_eq!(block_on(owner.load(&apple("apple-1"))), failed);
    w.shop.with(|i| i.offline = false);
    w.connect(&owner, &pc, "apple-1");
    let id = listed(&owner, &apple("apple-1"))[0].device_id.clone();
    w.shop.with(|i| i.offline = true);
    assert!(matches!(owner.loading(), Devices::Shown { .. }));
    assert_eq!(listed(&owner, &apple("apple-1")).len(), 1);
    // A removal that did not arrive leaves the row, ready to be tapped again.
    assert!(owner.removing(&id));
    assert!(matches!(owner.devices(), Devices::Shown { leaving: Some(l), .. } if l == id));
    assert_eq!(
        block_on(owner.remove(&apple("apple-1"), &id)),
        Err(Problem::Unreachable)
    );
    assert!(
        matches!(owner.devices(), Devices::Shown { devices, leaving: None } if devices.len() == 1)
    );
}

#[test]
fn a_device_that_takes_no_website_purchase_is_said_before_a_place_is_gone() {
    let w = World::new();
    w.shop.sell("web-1", None);
    w.shop.sell("play-1", None);
    let (owner, tv) = (w.owner(), w.device(DeviceClass::AndroidTv));
    w.shop.with(|i| i.no_web = true);
    let code = tv.code();
    assert_eq!(
        block_on(owner.look(&code, web("web-1"))),
        GiveState::Failed(Problem::SourceNotAccepted)
    );
    assert!(listed(&owner, &web("web-1")).is_empty());
    // The same code still works with a purchase of the store.
    let play = vec![Proof::Play {
        json: "play-1".into(),
        signature: "s".into(),
    }];
    assert_eq!(
        block_on(owner.look(&code, play)),
        confirm(DeviceClass::AndroidTv)
    );
}

#[test]
fn without_a_purchase_nothing_is_asked_and_the_reason_is_named() {
    let w = World::new();
    let owner = w.owner();
    assert_eq!(
        block_on(owner.look("ABCD0001", Vec::new())),
        GiveState::Failed(Problem::NoPurchase)
    );
    assert_eq!(
        block_on(owner.load(&[])),
        Devices::Failed(Problem::NoPurchase)
    );
    assert_eq!(
        block_on(owner.remove(&[], "0123")),
        Err(Problem::NoPurchase)
    );
    assert!(w.shop.with(|i| i.calls.is_empty()));
}

#[test]
fn a_device_is_called_by_the_name_it_gave_itself() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Windows));
    // The service does not know which characters can fool; both ends of the way look.
    w.shop
        .with(|i| i.name = Some("Wohn\u{202e}zimmer\n PC".into()));
    let code = pc.code();
    let name = Some("Wohnzimmer PC".to_owned());
    let class = DeviceClass::Windows;
    assert_eq!(
        block_on(owner.look(&code, apple("apple-1"))),
        GiveState::Confirm {
            class,
            name: name.clone(),
            replaces: Vec::new()
        }
    );
    assert_eq!(
        block_on(owner.confirm(None)),
        GiveState::Done {
            class,
            name: name.clone()
        }
    );
    let list = listed(&owner, &apple("apple-1"));
    assert_eq!(list[0].name, name);
}

#[test]
fn a_device_sends_its_name_as_one_clean_line() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let own = Some("Test\u{202e} device\n 1");
    let tablet = w.device_named(own, DeviceClass::Android, Arc::default(), 0);
    let owner = w.owner();
    let asked = block_on(owner.look(&tablet.code(), apple("apple-1")));
    assert!(
        matches!(&asked, GiveState::Confirm { name: Some(n), .. } if n == "Test device 1"),
        "{asked:?}"
    );
    // The asking side cleans as well, so the request itself is looked at.
    w.shop
        .with(|i| assert_eq!(i.said.as_deref(), Some("Test device 1")));
}

#[test]
fn the_question_names_the_kind_whatever_the_device_calls_itself() {
    let tr = str::to_owned;
    for class in DeviceClass::ALL {
        let kind = copy::kind(class);
        assert_eq!(copy::asked(class, None, tr), kind);
        assert_eq!(copy::asked(class, Some(kind), tr), kind);
        let claims = shown_name(&format!("Marias iPhone {}", "x".repeat(200))).unwrap();
        let line = copy::asked(class, Some(&claims), tr);
        assert_eq!(line, format!("{kind} \u{b7} {claims}"));
        assert_eq!(copy::called(class, Some(&claims), tr), claims);
    }
    assert_eq!(copy::kind(DeviceClass::Android), "Android-Gerät");
}

#[test]
fn a_list_says_which_app_a_device_is() {
    let list = r#"{"devices":[
        {"device_id":"a","platform":"windows","name":"PC","app":"player","added":1},
        {"device_id":"b","platform":"windows","name":"PC","app":"music","added":2},
        {"device_id":"c","platform":"engine","app":"engine","added":3},
        {"device_id":"d","platform":"linux","name":"Tux","added":4},
        {"device_id":"e","platform":"linux","app":"later","added":5}
    ]}"#;
    let list: swiftly_licence::wire::DeviceList = serde_json::from_str(list).unwrap();
    let names: Vec<_> = list
        .devices
        .iter()
        .map(|d| copy::listed(d, str::to_owned))
        .collect();
    assert_eq!(
        names,
        [
            "PC \u{b7} Swiftly Player",
            "PC \u{b7} Swiftly Music",
            "Server",
            "Tux",
            "Computer"
        ]
    );
}

#[test]
fn a_name_that_says_nothing_is_no_name() {
    for nothing in [
        "",
        "  \n",
        "\u{200b}",
        "Android",
        "windows",
        "LINUX",
        "localhost",
    ] {
        assert_eq!(shown_name(nothing), None, "{nothing:?}");
    }
    assert_eq!(shown_name("Pixel 9").as_deref(), Some("Pixel 9"));
    assert_eq!(shown_name(&"a".repeat(300)).unwrap().len(), 40);
    for class in DeviceClass::ALL {
        assert_eq!(
            shown_name(copy::kind(class)).as_deref(),
            Some(copy::kind(class))
        );
    }
}

#[test]
fn a_problem_says_whether_the_same_code_a_new_one_or_nothing_helps() {
    use Again::{Never, NewCode, SameCode};
    let taken = |move_after| Problem::PlaceTaken { move_after };
    for (problem, again) in [
        (Problem::Unreachable, SameCode),
        (Problem::ProofRefused, SameCode),
        (taken(None), SameCode),
        (Problem::UnknownCode, NewCode),
        (Problem::CodeExpired, NewCode),
        (Problem::CodeUsed, NewCode),
        (taken(Some(2)), Never),
        (Problem::Refunded, Never),
    ] {
        assert_eq!(problem.again(), again, "{problem:?}");
    }
}

#[test]
fn someone_who_never_connected_a_device_sends_no_purchase_at_start() {
    let w = World::new();
    w.shop.sell("month", Some(START + 30 * DAY));
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    assert!(!block_on(owner.renew(&apple("month"))));
    assert_eq!(w.shop.calls("/licence/renew"), 0);
    w.connect(&owner, &pc, "month");
    assert!(block_on(owner.renew(&apple("month"))));
    assert!(!block_on(owner.renew(&apple("month"))), "once a day");
    w.pass(DAY);
    assert!(block_on(owner.renew(&apple("month"))));
    // The last device is gone: nothing more is sent.
    block_on(pc.run.leave()).unwrap();
    w.pass(DAY);
    assert!(block_on(owner.renew(&apple("month"))));
    w.pass(DAY);
    assert!(!block_on(owner.renew(&apple("month"))));
}

#[test]
fn a_connected_device_asks_every_30_days_and_after_silence_every_day() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    assert_eq!(pc.asked_on(&w, 65), [30, 60]);
    // Day 65 on: the service is off for the next question and stays off for 5 days.
    assert!(pc.asked_on(&w, 24).is_empty());
    w.shop.with(|i| i.unavailable = true);
    assert_eq!(pc.asked_on(&w, 5), [1, 2, 3, 4, 5]);
    assert!(pc.supporter());
    w.shop.with(|i| i.unavailable = false);
    assert_eq!(pc.asked_on(&w, 32), [1, 31]);
}

#[test]
fn a_monthly_plan_without_a_renewal_is_asked_about_daily_at_its_end() {
    let w = World::new();
    // Whole days, so that the end of the period is not rounded.
    let end = (START / DAY + 30) * DAY;
    w.shop.sell("month", Some(end));
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "month");
    w.shop.with(|i| i.now = end - DAY - 60);
    assert!(
        pc.asked_on(&w, 1).is_empty(),
        "a minute before the last 10 days"
    );
    let daily: Vec<i64> = (1..=15).collect();
    // Into the days after the end, too: a late renewal brings it back.
    assert_eq!(pc.asked_on(&w, 15), daily);
    assert_eq!(pc.lapse(), Some(Lapse::Expired));
    let next = w.shop.with(|i| i.now) + 30 * DAY;
    w.shop.change("month", |p| p.period_end = Some(next));
    assert_eq!(pc.asked_on(&w, 10), [1]);
    assert!(pc.supporter());
}

#[test]
fn after_a_refund_it_asks_once_a_day() {
    let w = World::new();
    w.shop.sell("apple-1", None);
    let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
    w.connect(&owner, &pc, "apple-1");
    w.shop.change("apple-1", |p| p.refunded = true);
    w.pass(29 * DAY);
    assert_eq!(pc.asked_on(&w, 4), [1, 2, 3, 4]);
    assert_eq!(pc.lapse(), Some(Lapse::Refunded));
}

#[test]
fn a_wrong_clock_asks_once_and_takes_nothing_away() {
    for wrong in [-400 * DAY, 400 * DAY] {
        let w = World::new();
        w.shop.sell("apple-1", None);
        let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
        w.connect(&owner, &pc, "apple-1");
        // The clock is wrong from now on.
        pc.off.store(wrong, Ordering::SeqCst);
        assert_eq!(pc.asked_on(&w, 32), [1, 31], "{wrong}");
        // And right again.
        pc.off.store(0, Ordering::SeqCst);
        assert_eq!(pc.asked_on(&w, 32), [1, 31], "{wrong}");
        // Wrong while the service is away: still once a day.
        w.shop.with(|i| i.unavailable = true);
        pc.off.store(wrong, Ordering::SeqCst);
        assert_eq!(pc.asked_on(&w, 3), [1, 2, 3], "{wrong}");
        assert!(pc.supporter(), "{wrong}");
    }
}

#[test]
fn a_monthly_plan_survives_a_wrong_clock_once_the_service_answers() {
    for wrong in [-400 * DAY, 400 * DAY] {
        let w = World::new();
        w.shop.sell("month", Some(START + 30 * DAY));
        let (owner, pc) = (w.owner(), w.device(DeviceClass::Linux));
        w.connect(&owner, &pc, "month");
        pc.off.store(wrong, Ordering::SeqCst);
        assert!(pc.asks(&w), "{wrong}");
        assert!(!pc.asks(&w), "{wrong}");
        pc.off.store(0, Ordering::SeqCst);
        assert!(pc.asks(&w), "{wrong}");
        assert!(pc.supporter(), "{wrong}");
        assert!(!pc.asks(&w), "{wrong}");
    }
}

#[test]
fn a_purchase_is_sent_for_renewal_once_a_day_even_when_refused_or_with_a_wrong_clock() {
    let w = World::new();
    w.shop.sell("month", Some(START + 30 * DAY));
    let off = Arc::new(AtomicI64::new(0));
    let owner = Giver::new(w.service_with(&off), Arc::new(MemorySecretStore::new()));
    w.connect(&owner, &w.device(DeviceClass::Linux), "month");
    let sends = || {
        let before = w.shop.calls("/licence/renew");
        block_on(owner.renew(&apple("month")));
        w.shop.calls("/licence/renew") > before
    };
    let twice = |what: &str| {
        assert!(sends(), "{what}");
        assert!(!sends(), "{what}, again");
    };
    twice("first");
    w.pass(DAY);
    w.shop.with(|i| i.unavailable = true);
    twice("no answer");
    w.shop.with(|i| i.unavailable = false);
    for wrong in [-400 * DAY, 0, 400 * DAY, 0] {
        off.store(wrong, Ordering::SeqCst);
        twice("clock moved");
    }
    w.pass(DAY);
    w.shop.change("month", |p| p.refunded = true);
    twice("refused");
}

#[test]
fn a_new_purchase_does_not_wait_for_the_next_day() {
    let w = World::new();
    w.shop.sell("month", Some(START + 30 * DAY));
    w.shop.sell("forever", None);
    let owner = w.owner();
    w.connect(&owner, &w.device(DeviceClass::Linux), "month");
    // Refused today: the plan was refunded.
    w.shop.change("month", |p| p.refunded = true);
    assert!(!block_on(owner.renew(&apple("month"))));
    assert_eq!(w.shop.calls("/licence/renew"), 1);
    // Bought anew a minute later: sent at once, then not again.
    w.pass(60);
    let both = [apple("forever"), apple("month")].concat();
    block_on(owner.renew(&both));
    assert_eq!(w.shop.calls("/licence/renew"), 2);
    let turned = [apple("month"), apple("forever")].concat();
    block_on(owner.renew(&turned));
    assert_eq!(w.shop.calls("/licence/renew"), 2);
}
