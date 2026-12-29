//! The files the service is tested with too (`tests/fixtures`, copied from the service): both sides read the same
//! signatures, licences, codes and the same whole flow.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use serde_json::{Map, Value, json};
use swiftly_licence::call::Service;
use swiftly_licence::codes;
use swiftly_licence::device::{DeviceClass, DeviceId, DeviceKey, signed_text};
use swiftly_licence::key::{GRACE_DAYS, Plan, Trust, read};
use swiftly_licence::target::TEST_KEY;
use swiftly_licence::wire::{self, Problem, Proof, Refusal, Request};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};

use crate::keys::public_of;
use crate::shop::{DAY, hex, unhex};

fn file(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn text<'a>(v: &'a Value, field: &str) -> &'a str {
    v[field]
        .as_str()
        .unwrap_or_else(|| panic!("{field} in {v}"))
}

/// Keeps what would be sent.
#[derive(Clone, Default)]
struct Catch(Arc<Mutex<Option<HttpRequest>>>);

impl HttpTransport for Catch {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        *self.0.lock().unwrap() = Some(request);
        std::future::ready(Ok(HttpResponse::new(200, r#"{"ok":true}"#.to_owned())))
    }
}

#[test]
fn requests_are_signed_exactly_as_the_service_expects() {
    let file = file(include_str!("../fixtures/device-signature.json"));
    let key = DeviceKey::from_seed(&unhex(text(&file, "seed")).try_into().unwrap());
    assert_eq!(key.public_hex(), text(&file, "public_key"));
    assert_eq!(key.id().to_hex(), text(&file, "device_id"));
    let first = &file["cases"][0];
    assert_eq!(
        hex(&signed_text(
            text(first, "path"),
            file["server_time"].as_i64().unwrap(),
            text(first, "body").as_bytes()
        )),
        text(&file, "message_hex")
    );
    let mut accepted = 0;
    for c in file["cases"].as_array().unwrap() {
        let headers = &c["headers"];
        let time: i64 = text(headers, wire::HEADER_TIME).parse().unwrap();
        let caught = Catch::default();
        let service =
            Service::new(caught.clone(), "http://localhost:1", Arc::new(move || time)).unwrap();
        let request = Request {
            path: text(c, "path").to_owned().leak(),
            body: text(c, "body").to_owned(),
        };
        block_on(service.call::<wire::Done>(&key, &request)).unwrap();
        let sent = caught.0.lock().unwrap().take().unwrap();
        assert_eq!(sent.url.path(), text(c, "path"));
        assert_eq!(sent.body.as_deref(), Some(text(c, "body").as_bytes()));
        let same = [
            wire::HEADER_DEVICE,
            wire::HEADER_TIME,
            wire::HEADER_SIGNATURE,
        ]
        .iter()
        .all(|name| {
            sent.headers
                .iter()
                .any(|(n, v)| n.eq_ignore_ascii_case(name) && v == text(headers, name))
        });
        // A request refused for its clock is still signed right; one refused for its signature is none of ours.
        assert_eq!(same, c["error"] != "bad_signature", "{}", c["name"]);
        accepted += usize::from(c["error"].is_null());
    }
    assert!(accepted >= 3);
}

#[test]
fn licences_of_the_service_give_the_shared_answers() {
    let file = file(include_str!("../fixtures/pass-licence.json"));
    let trust = Trust {
        keys: vec![(1, public_of(text(&file["public_keys"], "1")))],
        test: false,
    };
    for c in file["cases"].as_array().unwrap() {
        let device = DeviceId::from_hex(text(c, "device_id")).unwrap();
        let key = text(c, "key");
        let got = read(key, &trust, &device, c["now"].as_i64());
        assert_eq!(
            got.as_ref().err().map(|r| r.as_str()),
            c["error"].as_str(),
            "{}",
            c["name"]
        );
        if let Ok(licence) = got {
            assert_eq!(licence.id, text(&file, "licence_id"));
            match licence.plan {
                Plan::Lifetime => assert_eq!((licence.period_end, licence.expires), (None, None)),
                Plan::Monthly | Plan::Yearly => {
                    let end = file["monthly_period_end"].as_i64().unwrap();
                    let expires = file["monthly_expires"].as_i64().unwrap();
                    assert_eq!(licence.expires, Some(expires));
                    // The licence knows days only: the end of the period, rounded up.
                    assert_eq!(licence.period_end, Some((end + DAY - 1) / DAY * DAY));
                    assert_eq!(licence.period_end, Some(expires - GRACE_DAYS * DAY));
                }
            }
        }
        // Neither the key of the test service nor a released app takes any of them.
        let local = Trust {
            keys: vec![(1, TEST_KEY)],
            test: true,
        };
        assert!(read(key, &local, &device, None).is_err());
        assert!(read(key, &Trust::production(), &device, None).is_err());
    }
}

#[test]
fn a_released_app_does_not_know_the_test_key() {
    assert!(Trust::production().keys.iter().all(|(_, k)| *k != TEST_KEY));
    assert!(!Trust::production().test);
}

#[test]
fn codes_are_read_as_the_service_reads_them() {
    let file = file(include_str!("../fixtures/transfer-code.json"));
    assert_eq!(codes::ALPHABET, text(&file, "alphabet"));
    assert_eq!(Some(codes::LENGTH as u64), file["length"].as_u64());
    assert_eq!(codes::display("ABCDEFGH"), text(&file, "display"));
    assert_eq!(codes::qr_text("ABCDEFGH"), text(&file, "qr_url"));
    for c in file["normalize"].as_array().unwrap() {
        assert_eq!(
            codes::normalize(text(c, "input")).as_deref(),
            c["output"].as_str(),
            "{c}"
        );
    }
}

/// `{{name}}` replaced in a whole JSON value.
fn filled(v: &Value, vars: &HashMap<String, Value>) -> Value {
    match v {
        Value::String(s) => match s.strip_prefix("{{").and_then(|s| s.strip_suffix("}}")) {
            Some(name) => vars.get(name).unwrap_or_else(|| panic!("{name}")).clone(),
            None => v.clone(),
        },
        Value::Object(o) => o
            .iter()
            .map(|(k, v)| (k.clone(), filled(v, vars)))
            .collect::<Map<_, _>>()
            .into(),
        Value::Array(a) => a.iter().map(|v| filled(v, vars)).collect(),
        other => other.clone(),
    }
}

/// An answer with exactly the fields of `shape`, with the fixed values where the file names them.
fn answer(step: &Value, vars: &HashMap<String, Value>) -> Value {
    let values = filled(step.get("values").unwrap_or(&Value::Null), vars);
    let mut out = Map::new();
    for (field, kind) in step["shape"].as_object().unwrap() {
        let captured = step["capture"]
            .as_object()
            .and_then(|c| c.iter().find(|(_, from)| *from == field))
            .map(|(name, _)| vars[name].clone());
        let made = || match kind.as_str().unwrap() {
            "string" if field == "platform" => json!("windows"),
            "string" => json!("text"),
            "int" => json!(1_800_000_000),
            "bool" => json!(true),
            "null" => Value::Null,
            "list" => json!([{
                "device_id": vars["new_device"], "platform": "windows", "app": "player", "added": 5, "this": false
            }]),
            // Both places are taken.
            "object" if field == "seat" => {
                json!({ "state": "taken", "move_after": null, "devices": [
                    { "device_id": vars["new_device"], "platform": "windows", "app": "player", "added": 5 },
                    { "device_id": vars["other_device"], "platform": "windows", "app": "player", "added": 6 }
                ]})
            }
            other => panic!("{other} for {field}"),
        };
        let value = values.get(field).cloned().or(captured).unwrap_or_else(made);
        out.insert(field.clone(), value);
    }
    out.into()
}

#[test]
fn the_whole_flow_has_our_requests_and_answers_we_understand() {
    let file = file(include_str!("../fixtures/transfer-flow.json"));
    let device = |n: u8| DeviceKey::from_seed(&[n; 32]).id();
    let (new, other, third) = (device(1), device(2), device(3));
    let owner = [Proof::Apple {
        transaction: "jws".into(),
    }];
    let vars: HashMap<String, Value> = [
        ("owner_proof", json!({ "apple": { "transaction": "jws" } })),
        ("new_device", json!(new.to_hex())),
        ("other_device", json!(other.to_hex())),
        ("third_device", json!(third.to_hex())),
        ("code", json!("ABCD0123")),
        ("code2", json!("WXYZ0123")),
        ("code3", json!("PQRS0123")),
        ("key", json!("SS3-TEXT")),
        ("licence_id", json!("0a".repeat(16))),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let steps = file["steps"].as_array().unwrap();
    assert!(steps.len() >= 20);
    for step in steps {
        let name = text(step, "name");
        let want = filled(&step["request"], &vars);
        let me = match text(step, "device") {
            "other" => &other,
            "third" => &third,
            _ => &new,
        };
        let by_licence = want["proof"].get("licence").is_some();
        let ours = match text(step, "path") {
            // A connected device never asks for these; what the service says to it is still read below.
            _ if by_licence => None,
            "/transfer/open" => Some(wire::open(
                me,
                DeviceClass::Windows,
                wire::Asker::default(),
                true,
                want["name"].as_str(),
            )),
            "/transfer/poll" => Some(wire::poll(text(&want, "code"), me)),
            "/transfer/peek" => Some(wire::peek(text(&want, "code"), &owner)),
            "/transfer/approve" => Some(wire::approve(
                text(&want, "code"),
                &owner,
                want["replace"].as_str(),
            )),
            "/devices" => Some(wire::devices(&owner)),
            "/devices/remove" => Some(wire::remove(&owner, text(&want, "device_id"))),
            "/licence/renew" => Some(wire::renew(&owner)),
            "/licence/status" => Some(wire::status(text(&want, "licence_id"), me)),
            path => panic!("{name}: a path the core does not know: {path}"),
        };
        if let Some(ours) = ours {
            assert_eq!(ours.path, text(step, "path"), "{name}");
            let body: Value = serde_json::from_str(&ours.body).unwrap();
            assert_eq!(body, want, "{name}");
        }
        let said = answer(step, &vars);
        understood(step, &said);
    }
}

/// The answer of one step, read with the type the core reads it with.
fn understood(step: &Value, said: &Value) {
    let name = text(step, "name");
    let bytes = said.to_string();
    let bytes = bytes.as_bytes();
    let status = u16::try_from(step["status"].as_u64().unwrap()).unwrap();
    if status != 200 {
        let want = match text(said, "error") {
            "unknown_code" => Problem::UnknownCode,
            "unknown_device" => Problem::UnknownDevice,
            "not_allowed" => Problem::NotAllowed,
            "seat_taken" => Problem::PlaceTaken { move_after: None },
            word => panic!("{name}: a new word {word}"),
        };
        assert_eq!(
            wire::refusal(status, bytes),
            Refusal::Problem(want),
            "{name}"
        );
        return;
    }
    let read = match text(step, "path") {
        "/transfer/open" => wire::parse::<wire::Opened>(bytes).map(|o| o.code == said["code"]),
        "/transfer/poll" => wire::parse::<wire::Polled>(bytes).map(|p| match p {
            wire::Polled::Waiting { held, .. } => !held && said["state"] == "waiting",
            wire::Polled::Done { key } => key == said["key"],
        }),
        "/transfer/peek" => wire::parse::<wire::Peeked>(bytes).map(|p| {
            p.platform == DeviceClass::Windows
                && match p.seat {
                    wire::Place::Free => said["seat"]["state"] == "free",
                    wire::Place::Taken { devices, .. } => devices.len() == 2,
                    _ => false,
                }
        }),
        "/transfer/approve" | "/devices/remove" => {
            wire::parse::<wire::Done>(bytes).map(|d| said["ok"] == d.ok)
        }
        "/devices" => wire::parse::<wire::DeviceList>(bytes).map(|l| l.devices.len() == 1),
        "/licence/renew" => {
            wire::parse::<wire::Renewed>(bytes).map(|r| said["connected"] == r.connected)
        }
        "/licence/status" => wire::parse::<wire::Status>(bytes).map(|s| match s {
            wire::Status::Active { key } => key == said["key"],
            wire::Status::Removed => said["state"] == "removed",
            _ => false,
        }),
        path => panic!("{name}: {path}"),
    };
    assert_eq!(read, Ok(true), "{name}");
}
