//! Fields and error words on the wire.

use serde_json::{Value, json};
use swiftly_licence::device::{DeviceClass, DeviceId};
use swiftly_licence::wire::{self, Place, Problem, Proof, Refusal};

fn body(r: &wire::Request) -> Value {
    serde_json::from_str(&r.body).unwrap()
}

#[test]
fn one_purchase_is_an_object_more_are_a_list_of_at_most_four() {
    let apple = |n: usize| Proof::Apple {
        transaction: format!("jws-{n}"),
    };
    let one = body(&wire::approve("ABCD0123", &[apple(0)], None));
    assert_eq!(
        one,
        json!({ "code": "ABCD0123", "proof": { "apple": { "transaction": "jws-0" } } })
    );
    let moved = body(&wire::approve("ABCD0123", &[apple(0)], Some("0a0b")));
    assert_eq!(moved["replace"], "0a0b");
    let many: Vec<Proof> = (0..6).map(apple).collect();
    let many = body(&wire::devices(&many));
    assert_eq!(many["proof"].as_array().map(Vec::len), Some(4));
    let play = Proof::Play {
        json: "{}".into(),
        signature: "sig".into(),
    };
    assert_eq!(
        body(&wire::renew(&[play]))["proof"],
        json!({ "play": { "purchase_json": "{}", "signature": "sig" } })
    );
}

#[test]
fn a_purchase_of_the_website_goes_out_alone_and_never_in_a_list() {
    let web = |n: usize| Proof::Web {
        key: format!("SS2-{n}"),
    };
    let apple = |n: usize| Proof::Apple {
        transaction: format!("jws-{n}"),
    };
    let proof = |list: &[Proof]| body(&wire::devices(list))["proof"].clone();
    assert_eq!(proof(&[web(0)]), json!({ "key": "SS2-0" }));
    assert_eq!(proof(&[web(0), web(1)]), json!({ "key": "SS2-0" }));
    let one = json!({ "apple": { "transaction": "jws-0" } });
    assert_eq!(proof(&[web(0), apple(0)]), one);
    assert_eq!(
        proof(&[apple(0), web(0), apple(1)]),
        json!([one, { "apple": { "transaction": "jws-1" } }])
    );
    // The mark for the daily renewal follows what goes out.
    assert_eq!(
        wire::purchases_mark(&[web(0), apple(0)]),
        wire::purchases_mark(&[apple(0)])
    );
    assert_ne!(
        wire::purchases_mark(&[web(0)]),
        wire::purchases_mark(&[web(1)])
    );
}

#[test]
fn every_error_word_has_its_meaning() {
    let read = |status, v: Value| wire::refusal(status, v.to_string().as_bytes());
    for (status, answer, want) in [
        (404, json!({"error": "unknown_code"}), Problem::UnknownCode),
        (403, json!({"error": "expired"}), Problem::CodeExpired),
        (403, json!({"error": "used"}), Problem::CodeUsed),
        (
            403,
            json!({"error": "seat_taken", "move_after": null}),
            Problem::PlaceTaken { move_after: None },
        ),
        (
            403,
            json!({"error": "seat_wait", "after": 9}),
            Problem::PlaceWait { after: 9 },
        ),
        (
            403,
            json!({"error": "seat_reserved"}),
            Problem::PlaceReserved,
        ),
        (
            403,
            json!({"error": "invalid_proof"}),
            Problem::ProofRefused,
        ),
        (
            403,
            json!({"error": "source_not_accepted"}),
            Problem::SourceNotAccepted,
        ),
        (403, json!({"error": "sandbox"}), Problem::TestPurchase),
        (403, json!({"error": "revoked"}), Problem::Refunded),
        (403, json!({"error": "ended"}), Problem::Ended),
        (403, json!({"error": "removed"}), Problem::Removed),
        (403, json!({"error": "not_allowed"}), Problem::NotAllowed),
        (
            404,
            json!({"error": "unknown_device"}),
            Problem::UnknownDevice,
        ),
        (
            429,
            json!({"error": "rate_limited", "retry_after": 60}),
            Problem::TooManyTries {
                retry_after: Some(60),
            },
        ),
        (500, json!({"error": "internal"}), Problem::Unreachable),
        (503, json!({"error": "unavailable"}), Problem::Unreachable),
        (400, json!({"error": "bad_request"}), Problem::Unexpected),
        (403, json!({"error": "of the future"}), Problem::Unexpected),
    ] {
        assert_eq!(
            read(status, answer.clone()),
            Refusal::Problem(want),
            "{answer}"
        );
    }
    assert_eq!(
        read(403, json!({"error": "clock", "now": 7})),
        Refusal::Clock { now: 7 }
    );
    assert_eq!(
        wire::refusal(502, b"<html>"),
        Refusal::Problem(Problem::Unreachable)
    );
}

#[test]
fn unknown_fields_are_ignored_and_places_are_read() {
    let peek = |seat: Value| {
        wire::parse::<wire::Peeked>(
            json!({ "platform": "windows", "seat": seat, "expires": 1, "new": true })
                .to_string()
                .as_bytes(),
        )
        .map(|p| p.seat)
    };
    assert_eq!(peek(json!({ "state": "free" })), Ok(Place::Free));
    assert_eq!(
        peek(json!({ "state": "wait", "after": 3 })),
        Ok(Place::Wait { after: 3 })
    );
    assert_eq!(peek(json!({ "state": "odd" })), Err(Problem::Unexpected));
}

#[test]
fn printing_a_request_shows_neither_purchase_nor_code() {
    let r = wire::approve(
        "ABCD0123",
        &[Proof::Apple {
            transaction: "secret".into(),
        }],
        None,
    );
    let web = Proof::Web {
        key: "secret".into(),
    };
    let text = format!(
        "{r:?} {:?} {web:?}",
        wire::devices(std::slice::from_ref(&web))
    );
    assert!(
        !text.contains("secret") && !text.contains("ABCD0123"),
        "{text}"
    );
}

#[test]
fn a_purchase_is_recognised_however_often_the_store_signs_it() {
    // {"transactionId":"2000","signedDate":1}, the same with signedDate 2, and transactionId 2001.
    let apple = |payload: &str, signature: &str| {
        let transaction = format!("e30.{payload}.{signature}");
        wire::purchases_mark(&[Proof::Apple { transaction }])
    };
    let first = apple("eyJ0cmFuc2FjdGlvbklkIjoiMjAwMCIsInNpZ25lZERhdGUiOjF9", "a");
    let again = apple("eyJ0cmFuc2FjdGlvbklkIjoiMjAwMCIsInNpZ25lZERhdGUiOjJ9", "b");
    let renewed = apple("eyJ0cmFuc2FjdGlvbklkIjoiMjAwMSIsInNpZ25lZERhdGUiOjJ9", "c");
    assert_eq!(first, again);
    assert_ne!(first, renewed);
    let play = |order: &str, signature: &str| {
        wire::purchases_mark(&[Proof::Play {
            json: format!(r#"{{"orderId":"{order}","acknowledged":false}}"#),
            signature: signature.into(),
        }])
    };
    assert_eq!(play("GPA.1", "a"), play("GPA.1", "b"));
    assert_ne!(play("GPA.1", "a"), play("GPA.2", "a"));
}

#[test]
fn only_a_version_that_takes_no_website_purchase_says_so() {
    let id = DeviceId::from_bytes([1; 16]).unwrap();
    let said = |accepts| {
        body(&wire::open(
            &id,
            DeviceClass::AndroidTv,
            Default::default(),
            accepts,
            None,
        ))["accepts_web"]
            .clone()
    };
    assert_eq!(said(true), Value::Null);
    assert_eq!(said(false), json!(false));
}

#[test]
fn a_device_without_a_name_sends_no_field_for_it() {
    let id = DeviceId::from_bytes([1; 16]).unwrap();
    let said = |name| {
        body(&wire::open(
            &id,
            DeviceClass::Android,
            Default::default(),
            true,
            name,
        ))
    };
    assert!(said(None).as_object().unwrap().get("name").is_none());
    let named = wire::open(
        &id,
        DeviceClass::Android,
        Default::default(),
        true,
        Some("Galaxy Tab S9"),
    );
    assert_eq!(body(&named)["name"], "Galaxy Tab S9");
    assert!(!format!("{named:?}").contains("Galaxy"), "never in a log");
}

#[test]
fn an_app_says_who_asks_only_when_it_is_not_the_player_from_a_store() {
    use wire::{Asker, AskingApp};
    let id = DeviceId::from_bytes([1; 16]).unwrap();
    let said = |app, from_store| {
        let b = body(&wire::open(
            &id,
            DeviceClass::Mac,
            Asker { app, from_store },
            true,
            None,
        ));
        (b["app"].clone(), b["store"].clone())
    };
    use serde_json::{Value, json};
    assert_eq!(said(AskingApp::Player, true), (Value::Null, Value::Null));
    assert_eq!(said(AskingApp::Player, false), (Value::Null, json!(false)));
    assert_eq!(said(AskingApp::Music, true), (json!("music"), Value::Null));
    assert_eq!(
        said(AskingApp::Engine, true),
        (json!("engine"), Value::Null)
    );
}
