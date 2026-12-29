//! The same way against the real code of the service, running on this Mac with its own test purchases. Not part of a
//! normal run: start an own one and name it (never the shared port 8790, the run moves its clock).
//!
//! `TEILEN_DATEN=<own folder> dev/teilen/start.sh 8791`, then
//! `SWIFTLY_LIVE_SHOP=http://127.0.0.1:8791 cargo test -p swiftly-licence --features give,receive,web-purchase live -- --ignored`

use std::future::Future;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use futures_executor::block_on;
use serde_json::Value;
use swiftly_accounts::{MemorySecretStore, SecretStore};
use swiftly_licence::call::Service;
use swiftly_licence::device::DeviceClass;
use swiftly_licence::give::{GiveState, Giver};
use swiftly_licence::key::Trust;
use swiftly_licence::receive::{ReceiveState, Receiver};
use swiftly_licence::standing::{Lapse, Standing};
use swiftly_licence::target::TEST_KEY;
use swiftly_licence::wire::Proof;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport, Timer};
use swiftly_runtime::clock::SystemClock;

use crate::connect::listed;

/// Plain HTTP to this device, one connection per request.
#[derive(Clone)]
struct Plain;

fn exchange(method: &str, url: &swiftly_net::Url, head: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let host = url.host_str().unwrap();
    assert_eq!(host, "127.0.0.1", "only a service on this device");
    let mut to = TcpStream::connect((host, url.port().unwrap())).unwrap();
    to.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    let target = format!("{}{query}", url.path());
    write!(
        to,
        "{method} {target} HTTP/1.0\r\nHost: {host}\r\nContent-Length: {}\r\n{head}\r\n",
        body.len()
    )
    .unwrap();
    to.write_all(body).unwrap();
    let mut raw = Vec::new();
    to.read_to_end(&mut raw).unwrap();
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let status = String::from_utf8_lossy(&raw[9..12]).parse().unwrap();
    (status, raw[end + 4..].to_vec())
}

impl HttpTransport for Plain {
    fn send(&self, r: HttpRequest) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        let head: String = r
            .headers
            .iter()
            .map(|(n, v)| format!("{n}: {v}\r\n"))
            .collect();
        let (status, body) = exchange("POST", &r.url, &head, r.body.as_deref().unwrap_or(&[]));
        std::future::ready(Ok(HttpResponse::new(status, body)))
    }
}

/// Waiting for the next question is waiting.
struct Wait;
impl Timer for Wait {
    fn sleep(&self, d: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        std::thread::sleep(d);
        Box::pin(std::future::ready(()))
    }
}

fn now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(since.unwrap().as_secs()).unwrap()
}

/// The service and how many seconds its clock and the clocks of the devices are ahead.
struct Live(String, Arc<AtomicI64>);

impl Live {
    fn service(&self) -> Service<Plain> {
        let ahead = Arc::clone(&self.1);
        let wall = Arc::new(move || now() + ahead.load(Ordering::SeqCst));
        Service::new(Plain, &self.0, wall).unwrap()
    }

    fn dev(&self, path: &str) -> Value {
        let url = swiftly_net::Url::parse(&format!("{}{path}", self.0)).unwrap();
        let (status, body) = exchange("GET", &url, "", &[]);
        assert_eq!(status, 200, "{path}");
        serde_json::from_slice(&body).unwrap_or(Value::Null)
    }

    /// A test purchase of the Apple kind. `n` makes it another supporter.
    fn purchase(&self, plan: &str, n: i64) -> Vec<Proof> {
        let made = self.dev(&format!("/dev/beleg?art=apple&plan={plan}&nr={n}"));
        let transaction = made["proof"]["apple"]["transaction"].as_str().unwrap();
        vec![Proof::Apple {
            transaction: transaction.to_owned(),
        }]
    }

    fn device(&self) -> Receiver<Plain> {
        Receiver::new(
            self.service(),
            Arc::new(MemorySecretStore::new()) as Arc<dyn SecretStore>,
            DeviceClass::Windows,
            Some("Test PC"),
            Trust {
                keys: vec![(1, TEST_KEY)],
                test: false,
            },
            Arc::new(SystemClock::new()),
            Arc::new(Wait),
        )
    }
}

#[test]
#[ignore = "needs an own local service, see the top of this file"]
fn live_a_device_is_connected_listed_removed_and_refunded() {
    let address = std::env::var("SWIFTLY_LIVE_SHOP").expect("SWIFTLY_LIVE_SHOP");
    assert!(!address.contains(":8790"), "8790 belongs to everyone");
    let live = Live(address, Arc::default());
    let owner = Giver::new(live.service(), Arc::new(MemorySecretStore::new()));
    let connect = |proof: &[Proof]| {
        let device = live.device();
        let ReceiveState::Showing { code } = block_on(device.open()) else {
            panic!("no code: {:?}", device.state());
        };
        let asked = block_on(owner.look(&code, proof.to_vec()));
        assert!(matches!(asked, GiveState::Confirm { .. }), "{asked:?}");
        let done = block_on(owner.confirm(None));
        assert!(matches!(done, GiveState::Done { .. }), "{done:?}");
        assert_eq!(block_on(device.wait()), ReceiveState::Done);
        assert!(device.standing().unwrap().is_supporter());
        device
    };

    let lifetime = live.purchase("lifetime", now());
    let device = connect(&lifetime);
    let list = listed(&owner, &lifetime);
    assert_eq!(list.len(), 1);
    block_on(owner.remove(&lifetime, &list[0].device_id)).unwrap();
    assert!(listed(&owner, &lifetime).is_empty());
    drop(device);

    let number = now() + 1;
    let monthly = live.purchase("monthly", number);
    let device = connect(&monthly);
    live.dev(&format!(
        "/dev/meldung?art=apple&plan=monthly&nr={number}&was=erstattet"
    ));
    // The next question, 30 days later on both sides.
    live.dev("/dev/schalter?plus=30");
    live.1.store(30 * 86_400, Ordering::SeqCst);
    let after = block_on(device.check());
    live.dev("/dev/schalter?plus=0");
    assert!(
        matches!(
            after,
            Ok(Standing::Lapsed {
                why: Lapse::Refunded,
                ..
            })
        ),
        "{after:?}"
    );
}

/// Moves no clock and removes its device again, so the shared service will do.
#[test]
#[ignore = "needs a local service, see the top of this file"]
fn live_a_name_travels_to_the_question_and_to_the_list() {
    let live = Live(
        std::env::var("SWIFTLY_LIVE_SHOP").expect("SWIFTLY_LIVE_SHOP"),
        Arc::default(),
    );
    let owner = Giver::new(live.service(), Arc::new(MemorySecretStore::new()));
    let proof = live.purchase("lifetime", now());
    let device = live.device();
    let ReceiveState::Showing { code } = block_on(device.open()) else {
        panic!("no code: {:?}", device.state());
    };
    let name = Some("Test PC".to_owned());
    let asked = block_on(owner.look(&code, proof.clone()));
    assert!(
        matches!(&asked, GiveState::Confirm { name: n, .. } if *n == name),
        "{asked:?}"
    );
    let done = block_on(owner.confirm(None));
    assert!(matches!(done, GiveState::Done { .. }), "{done:?}");
    assert_eq!(block_on(device.wait()), ReceiveState::Done);
    let list = listed(&owner, &proof);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, name);
    block_on(owner.remove(&proof, &list[0].device_id)).unwrap();
    assert!(listed(&owner, &proof).is_empty());
}
