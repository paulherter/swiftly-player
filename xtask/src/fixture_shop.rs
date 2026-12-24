//! A test shop for supporter keys in the fixture server, switched on by `SWIFTLY_FIXTURE_KEY_SHOP=1`. An app of a debug build
//! asks it with `SWIFTLY_KEY_SHOP=http://127.0.0.1:PORT`. No shop but this one knows its key, no release build takes one.
//!
//! - `GET /fixture/key?days=N`: a monthly key that runs out in N days (0: today, already over; may be negative).
//! - `POST /license` (`id=<licence>`): the licence runs on, with a key for 40 more days. `SWIFTLY_FIXTURE_KEY_STATE=ended`
//!   or `=revoked` answers that instead.

use crate::fixture_server::Reply;
use ed25519_dalek::{Signer, SigningKey};
use std::time::{SystemTime, UNIX_EPOCH};

/// Public knowledge: the test shop of the shop's own project signs with it too. Its public half is
/// `supporter_keeper::TEST_SHOP_KEY_BASE64`.
const SEED: &[u8; 32] = b"swiftly-dev-only-signing-key-00!";
const LICENCE: [u8; 16] = *b"walk-through-001";

fn today() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs() / 86_400).unwrap_or(0))
}

pub(crate) fn answer(method: &str, target: &str, body: &str) -> Option<Reply> {
    if std::env::var("SWIFTLY_FIXTURE_KEY_SHOP").as_deref() != Ok("1") {
        return None;
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    match (method, path) {
        ("GET", "/fixture/key") => {
            let days = query.strip_prefix("days=").map_or(Ok(0), str::parse::<i64>);
            Some(match days {
                Ok(days) => Reply(200, "text/plain", key(today(), days).into_bytes()),
                Err(_) => Reply(400, "text/plain", b"days=<number>".to_vec()),
            })
        }
        ("POST", "/license") => {
            let state = std::env::var("SWIFTLY_FIXTURE_KEY_STATE").unwrap_or_default();
            let text = match state.as_str() {
                _ if body != format!("id={}", hex(&LICENCE)) => r#"{"state":"unknown"}"#.to_owned(),
                "ended" | "revoked" => format!(r#"{{"state":"{state}"}}"#),
                _ => format!(r#"{{"state":"active","key":"{}"}}"#, key(today(), 40)),
            };
            Some(Reply(200, "application/json", text.into_bytes()))
        }
        _ => None,
    }
}

/// A monthly key of Swiftly (`swiftly-support/src/supporter_key.rs` describes the layout).
fn key(today: i64, days: i64) -> String {
    let day = |d: i64| u16::try_from(d).unwrap_or(1).to_be_bytes();
    let mut payload = vec![2, 0, 1, 1];
    payload.extend(day((today + days.min(0) - 30).max(1)));
    payload.extend(day((today + days).max(1)));
    payload.extend(LICENCE);
    let message = [b"SS2", payload.as_slice()].concat();
    payload.extend(SigningKey::from_bytes(SEED).sign(&message).to_bytes());
    format!("SS2-{}", base32(&payload))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn base32(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    for five in bytes.chunks(5) {
        let mut block = [0; 8];
        block[3..3 + five.len()].copy_from_slice(five);
        let bits = u64::from_be_bytes(block);
        for i in 0..(five.len() * 8).div_ceil(5) {
            out.push(char::from(LETTERS[(bits >> (35 - 5 * i)) as usize & 31]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_support::supporter_keeper::TEST_SHOP_KEY_BASE64;
    use swiftly_support::supporter_key::{APP_SWIFTLY, Failure, decode_public_key, read, verify};

    #[test]
    fn the_core_takes_the_keys_of_the_test_shop() {
        let public = decode_public_key(TEST_SHOP_KEY_BASE64).unwrap();
        let (day, ms) = (20_809, 86_400_000);
        let check = |k: &str| verify(k, &public, APP_SWIFTLY, false, day * ms + 1);
        assert_eq!(
            check(&key(day, 0)).unwrap_err(),
            Failure::Expired,
            "over today"
        );
        let fresh = check(&key(day, 40)).unwrap();
        assert_eq!(fresh.expires_at_ms, Some((day + 40) * ms));
        // The question of the app finds the same licence.
        let old = read(&key(day, 0), &public, APP_SWIFTLY, false).unwrap();
        assert_eq!((&old.id, old.id.as_str()), (&fresh.id, &*hex(&LICENCE)));
        // The real shop's key never fits.
        let real = swiftly_support::supporter_key::public_key();
        assert!(read(&key(day, 40), &real, APP_SWIFTLY, false).is_err());
    }
}
