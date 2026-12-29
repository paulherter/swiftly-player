//! The device key, the code and the licence text.

use serde_json::Value;
use swiftly_accounts::{MemorySecretStore, SecretRead, SecretStore};
use swiftly_licence::codes;
use swiftly_licence::device::{DeviceClass, DeviceId, DeviceKey, DeviceKeyError, KEY_NAME};
use swiftly_licence::key::{Reason, Trust, read};
use swiftly_licence::wire::AskingApp;

use crate::shop::{self, DAY};

const DEVICE: &str = "00112233445566778899aabbccddeeff";

#[test]
fn the_shared_vectors_give_the_shared_answers() {
    let file: Value = serde_json::from_str(include_str!("../fixtures/ss3-vectors.json")).unwrap();
    let public = file["public_keys"][0].as_str().unwrap();
    let key = public_of(public);
    let cases = file["cases"].as_array().unwrap();
    assert!(cases.len() >= 10);
    for c in cases {
        let trust = Trust {
            keys: vec![(0, key)],
            test: c["allow_test"].as_bool().unwrap(),
        };
        let got = match DeviceId::from_hex(c["device_id"].as_str().unwrap()) {
            Some(d) => read(c["key"].as_str().unwrap(), &trust, &d, c["now"].as_i64())
                .err()
                .map(Reason::as_str),
            // An all-zero id cannot even be made.
            None => Some("device"),
        };
        assert_eq!(got, c["error"].as_str(), "{}", c["name"]);
    }
}

/// Base64 of 32 bytes, for the fixture only.
pub fn public_of(text: &str) -> [u8; 32] {
    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bits: String = text
        .trim_end_matches('=')
        .chars()
        .map(|c| format!("{:06b}", LETTERS.find(c).unwrap()))
        .collect();
    let bytes: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&bits[8 * i..8 * i + 8], 2).unwrap())
        .collect();
    bytes.try_into().unwrap()
}

#[test]
fn a_licence_signed_with_the_old_key_is_refused() {
    let device = DeviceId::from_hex(DEVICE).unwrap();
    let old = shop::licence(0, "apple-1", DEVICE, None, false);
    assert_eq!(
        read(&old, &shop::trust(), &device, None),
        Err(Reason::UnknownKey)
    );
    let new = shop::licence(1, "apple-1", DEVICE, None, false);
    assert!(read(&new, &shop::trust(), &device, None).is_ok());
    // A released app takes nothing from this shop: it has no key for number 1 yet, and later the real one.
    assert!(matches!(
        read(&new, &Trust::production(), &device, None),
        Err(Reason::UnknownKey | Reason::BadSignature)
    ));
    assert!(Trust::production().keys.iter().all(|(id, _)| *id != 0));
}

#[test]
fn a_licence_of_a_test_purchase_does_not_count_in_a_released_app() {
    let device = DeviceId::from_hex(DEVICE).unwrap();
    let text = shop::licence(1, "apple-1", DEVICE, None, true);
    assert_eq!(
        read(&text, &shop::trust(), &device, None),
        Err(Reason::Test)
    );
}

#[test]
fn every_changed_character_breaks_the_licence() {
    let device = DeviceId::from_hex(DEVICE).unwrap();
    let text = shop::licence(1, "apple-1", DEVICE, Some(20_800 * DAY), false);
    for at in 4..text.len() {
        let mut bytes = text.clone().into_bytes();
        bytes[at] = if bytes[at] == b'A' { b'B' } else { b'A' };
        let changed = String::from_utf8(bytes).unwrap();
        assert!(
            read(&changed, &shop::trust(), &device, None).is_err(),
            "character {at}"
        );
    }
}

#[test]
fn the_device_key_is_made_once_and_kept() {
    let store = MemorySecretStore::new();
    assert!(DeviceKey::load(&store).unwrap().is_none());
    let first = DeviceKey::load_or_create(&store).unwrap();
    let again = DeviceKey::load_or_create(&store).unwrap();
    assert_eq!(first.public_hex(), again.public_hex());
    assert_ne!(
        first.id(),
        DeviceKey::load_or_create(&MemorySecretStore::new())
            .unwrap()
            .id()
    );
}

#[test]
fn printing_a_key_never_shows_the_private_half() {
    let store = MemorySecretStore::new();
    let key = DeviceKey::load_or_create(&store).unwrap();
    let private = store.get(KEY_NAME).unwrap();
    assert!(!format!("{key:?}").contains(&private[..8]));
}

/// A locked Keychain, or one that forgets.
struct Broken(SecretRead);
impl SecretStore for Broken {
    fn get(&self, _: &str) -> Option<String> {
        None
    }
    fn read(&self, _: &str) -> SecretRead {
        self.0.clone()
    }
    fn set(&self, _: &str, _: &str) {
        assert_ne!(
            self.0,
            SecretRead::Unreadable,
            "an unreadable key was replaced"
        );
    }
    fn remove(&self, _: &str) {}
}

#[test]
fn a_locked_store_never_gets_a_new_key() {
    assert_eq!(
        DeviceKey::load_or_create(&Broken(SecretRead::Unreadable)).err(),
        Some(DeviceKeyError::Unreadable)
    );
    assert_eq!(
        DeviceKey::load_or_create(&Broken(SecretRead::Missing)).err(),
        Some(DeviceKeyError::NotKept)
    );
}

#[test]
fn the_id_and_the_signature_are_the_agreed_ones() {
    // RFC 8032, test 1: the seed and its public key.
    let seed = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
    let store = MemorySecretStore::new();
    store.set(KEY_NAME, seed);
    let key = DeviceKey::load_or_create(&store).unwrap();
    assert_eq!(
        key.public_hex(),
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    );
    // The first 16 bytes of SHA-256 over that public key.
    assert_eq!(key.id().to_hex(), "21fe31dfa154a261626bf854046fd227");
}

#[test]
fn a_code_is_read_however_it_is_typed_but_only_from_our_link() {
    for text in [
        "ABCD0123",
        "abcd-0123",
        " ab cd o1 23 ",
        "ABCD-OI23",
        "https://swiftlyplayer.com/t#ABCD0123",
        "swiftly://t#ABCD0123",
    ] {
        assert_eq!(
            codes::from_text(text).as_deref(),
            Some("ABCD0123"),
            "{text}"
        );
    }
    for text in [
        "",
        "ABCD012",
        "ABCD01234",
        "ABCD012U",
        "https://example.com/t#ABCD0123",
        "https://swiftlyplayer.com/supporter",
        "swiftly://play#ABCD0123",
        "swiftly://t#",
    ] {
        assert_eq!(codes::from_text(text), None, "{text}");
    }
    assert_eq!(codes::display("ABCD0123"), "ABCD-0123");
    assert_eq!(
        codes::from_text(&codes::qr_text("ABCD0123")).as_deref(),
        Some("ABCD0123")
    );
    // The camera opens the app that shows the code.
    let of = |app| codes::qr_text_of(app, "ABCD0123");
    assert_eq!(of(AskingApp::Player), codes::qr_text("ABCD0123"));
    assert_eq!(
        of(AskingApp::Music),
        "https://swiftlyplayer.com/t/music#ABCD0123"
    );
    assert_eq!(
        codes::from_text(&of(AskingApp::Music)).as_deref(),
        Some("ABCD0123")
    );
}

#[test]
fn every_kind_of_device_has_its_word() {
    for c in DeviceClass::ALL {
        assert_eq!(DeviceClass::from_word(c.word()), Some(c));
    }
    assert_eq!(DeviceClass::from_word("fridge"), None);
}
