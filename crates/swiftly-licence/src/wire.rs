//! The wire format of the service: paths, fields and error words. **Everything the service decides about its format
//! is in this file**, so a change there is a change here and nowhere else.
//! Binding description: `Gemeinsam/plan-2212/teilen-schnittstelle.md`. Times are Unix seconds.

use serde::Deserialize;
use serde::de::DeserializeOwned;

#[cfg(any(feature = "give", feature = "receive"))]
use crate::device::DeviceClass;
#[cfg(feature = "receive")]
use crate::device::DeviceId;
#[cfg(any(feature = "give", feature = "receive"))]
use serde_json::{Value, json};

/// Header fields of a signed request.
pub const HEADER_DEVICE: &str = "X-Swiftly-Device";
pub const HEADER_TIME: &str = "X-Swiftly-Time";
pub const HEADER_SIGNATURE: &str = "X-Swiftly-Signature";

/// One request: POST `body` (JSON) to `path`.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub path: &'static str,
    pub body: String,
}

/// The body can carry a purchase or the code, so `Debug` shows the path only.
impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Request({})", self.path)
    }
}

/// Why a step did not work. Every case has its own text or its own next step on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Not a code at all (typed or scanned here).
    NotACode,
    UnknownCode,
    CodeExpired,
    CodeUsed,
    /// Two devices of this kind have the places. `move_after`: when one may be replaced again; `None` = now.
    PlaceTaken {
        move_after: Option<i64>,
    },
    /// This kind of device changed too often; possible again at `after`.
    PlaceWait {
        after: i64,
    },
    /// A device of this kind gets the support through its own store account.
    PlaceReserved,
    /// This device has no purchase of its own; nothing was asked.
    NoPurchase,
    /// The version of Swiftly on the other device takes no purchase of this kind.
    SourceNotAccepted,
    /// The purchase does not count (wrong signature, app or product, or a licence that proves nothing).
    ProofRefused,
    /// A test purchase at the real service.
    TestPurchase,
    Refunded,
    Ended,
    /// This device was taken off the list.
    Removed,
    /// Only the device with the purchase may do this.
    NotAllowed,
    /// The device to remove is not on the list any more.
    UnknownDevice,
    TooManyTries {
        retry_after: Option<i64>,
    },
    /// No network, no answer in time, or the service is broken. Never takes a support away.
    Unreachable,
    /// The secure store of this device could not be used.
    SecureStore,
    /// The device clock is wrong and correcting it did not help.
    Clock,
    /// An answer this version does not understand.
    Unexpected,
}

/// What helps the owner on after a problem with a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Again {
    /// The same code once more: nothing was wrong with it.
    SameCode,
    /// Another code; the one in the field is worth nothing any more.
    NewCode,
    /// Trying again changes nothing.
    Never,
}

impl Problem {
    /// The rule for every app: a "try again" button, an empty field, or neither.
    pub fn again(self) -> Again {
        match self {
            Self::Unreachable
            | Self::Unexpected
            | Self::Clock
            | Self::ProofRefused
            | Self::NotAllowed
            | Self::TooManyTries { .. }
            | Self::PlaceTaken {
                move_after: None, ..
            } => Again::SameCode,
            Self::NotACode | Self::UnknownCode | Self::CodeExpired | Self::CodeUsed => {
                Again::NewCode
            }
            Self::PlaceTaken { .. }
            | Self::PlaceWait { .. }
            | Self::PlaceReserved
            | Self::NoPurchase
            | Self::SourceNotAccepted
            | Self::TestPurchase
            | Self::Refunded
            | Self::Ended
            | Self::Removed
            | Self::UnknownDevice
            | Self::SecureStore => Again::Never,
        }
    }
}

/// An answer that is not 2xx, as far as it matters to [`crate::call`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The time in the request was too far off; the service names its own.
    Clock {
        now: i64,
    },
    Problem(Problem),
}

/// The error words of the service. The variant's name in snake case is the word.
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum ErrorWord {
    Clock,
    UnknownCode,
    Expired,
    Used,
    SeatTaken,
    SeatWait,
    SeatReserved,
    SourceNotAccepted,
    InvalidProof,
    Sandbox,
    Revoked,
    Ended,
    Removed,
    NotAllowed,
    UnknownDevice,
    RateLimited,
    /// No word, or one this version does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ErrorBody {
    error: ErrorWord,
    now: Option<i64>,
    move_after: Option<i64>,
    after: Option<i64>,
    retry_after: Option<i64>,
}

/// Reads an answer that is not 2xx.
pub fn refusal(status: u16, body: &[u8]) -> Refusal {
    let e: ErrorBody = serde_json::from_slice(body).unwrap_or_default();
    if status >= 500 {
        return Refusal::Problem(Problem::Unreachable);
    }
    Refusal::Problem(match e.error {
        ErrorWord::Clock => match e.now {
            Some(now) => return Refusal::Clock { now },
            None => Problem::Clock,
        },
        ErrorWord::UnknownCode => Problem::UnknownCode,
        ErrorWord::Expired => Problem::CodeExpired,
        ErrorWord::Used => Problem::CodeUsed,
        ErrorWord::SeatTaken => Problem::PlaceTaken {
            move_after: e.move_after,
        },
        ErrorWord::SeatWait => Problem::PlaceWait {
            after: e.after.unwrap_or(0),
        },
        ErrorWord::SeatReserved => Problem::PlaceReserved,
        ErrorWord::SourceNotAccepted => Problem::SourceNotAccepted,
        ErrorWord::InvalidProof => Problem::ProofRefused,
        ErrorWord::Sandbox => Problem::TestPurchase,
        ErrorWord::Revoked => Problem::Refunded,
        ErrorWord::Ended => Problem::Ended,
        ErrorWord::Removed => Problem::Removed,
        ErrorWord::NotAllowed => Problem::NotAllowed,
        ErrorWord::UnknownDevice => Problem::UnknownDevice,
        ErrorWord::RateLimited => Problem::TooManyTries {
            retry_after: e.retry_after,
        },
        ErrorWord::Other if status == 429 => Problem::TooManyTries {
            retry_after: e.retry_after,
        },
        ErrorWord::Other => Problem::Unexpected,
    })
}

/// Reads a 2xx answer. Fields this version does not know are ignored.
pub fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Problem> {
    serde_json::from_slice(body).map_err(|_| Problem::Unexpected)
}

#[cfg(any(feature = "give", feature = "receive"))]
fn request(path: &'static str, body: &Value) -> Request {
    Request {
        path,
        body: body.to_string(),
    }
}

/// `{ok: true}`.
#[derive(Deserialize)]
pub struct Done {
    pub ok: bool,
}

// MARK: The device that has the support

/// Someone scanned a code and is about to buy: it waits for them. Needs no purchase.
#[cfg(feature = "give")]
pub fn hold(code: &str) -> Request {
    request("/transfer/hold", &json!({ "code": code }))
}

#[cfg(feature = "give")]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Waits {
    #[serde(deserialize_with = "class")]
    pub platform: DeviceClass,
}

/// What shows that this device has the support. It is sent and forgotten, on both sides.
#[cfg(feature = "give")]
#[derive(Clone, PartialEq, Eq)]
pub enum Proof {
    /// StoreKit 2 `jwsRepresentation`.
    Apple { transaction: String },
    /// Play Billing `originalJson` and `signature`.
    Play { json: String, signature: String },
    /// A key bought on the website (`SS1`, `SS2`).
    #[cfg(feature = "web-purchase")]
    Web { key: String },
}

/// The middle part of a signed store text (Base64 for addresses, without padding).
#[cfg(feature = "give")]
fn base64url(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut buffer, mut bits) = (Vec::new(), 0u32, 0);
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        buffer = (buffer << 6 | u32::from(value)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits & 0xff) as u8);
        }
    }
    Some(out)
}

#[cfg(feature = "give")]
impl std::fmt::Debug for Proof {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Proof(..)")
    }
}

#[cfg(feature = "give")]
impl Proof {
    /// The number the store gave this purchase (every renewal of a plan has its own); the whole text when it cannot be
    /// read.
    fn number(&self) -> String {
        let field =
            |v: Option<Value>, name: &str| v.and_then(|v| v.get(name)?.as_str().map(str::to_owned));
        match self {
            Self::Apple { transaction } => {
                let payload = transaction.split('.').nth(1).and_then(base64url);
                let read = payload.and_then(|p| serde_json::from_slice(&p).ok());
                field(read, "transactionId").unwrap_or_else(|| transaction.clone())
            }
            Self::Play { json, .. } => {
                field(serde_json::from_str(json).ok(), "orderId").unwrap_or_else(|| json.clone())
            }
            #[cfg(feature = "web-purchase")]
            Self::Web { key } => key.clone(),
        }
    }

    fn json(&self) -> Value {
        match self {
            Self::Apple { transaction } => json!({ "apple": { "transaction": transaction } }),
            Self::Play { json, signature } => {
                json!({ "play": { "purchase_json": json, "signature": signature } })
            }
            #[cfg(feature = "web-purchase")]
            Self::Web { key } => json!({ "key": key }),
        }
    }
}

/// Which purchases these are, as a digest: the same purchases give the same mark in any order, however often the store
/// signs them anew. Kept on this device only.
#[cfg(feature = "give")]
pub fn purchases_mark(list: &[Proof]) -> String {
    use sha2::{Digest, Sha256};
    let mut numbers: Vec<String> = sent(list).into_iter().map(Proof::number).collect();
    numbers.sort();
    crate::device::hex(&Sha256::digest(numbers.join("\n").as_bytes())[..16])
}

/// The most purchases one request may carry.
#[cfg(feature = "give")]
pub const MAX_PROOFS: usize = 4;

/// What of these purchases goes out. The service takes several purchases of a store, but a purchase of the website
/// only alone: with a store purchase at hand that one speaks, else the first of the website.
#[cfg(feature = "give")]
fn sent(list: &[Proof]) -> Vec<&Proof> {
    #[cfg(feature = "web-purchase")]
    {
        let store: Vec<&Proof> = list
            .iter()
            .filter(|p| !matches!(p, Proof::Web { .. }))
            .collect();
        if store.is_empty() {
            list.iter().take(1).collect()
        } else {
            store
        }
    }
    #[cfg(not(feature = "web-purchase"))]
    list.iter().collect()
}

/// All current purchases of this device: one as an object, more as a list.
#[cfg(feature = "give")]
fn proofs(list: &[Proof]) -> Value {
    match sent(list).as_slice() {
        [one] => one.json(),
        many => many.iter().take(MAX_PROOFS).map(|p| p.json()).collect(),
    }
}

/// Which device stands behind this code?
#[cfg(feature = "give")]
pub fn peek(code: &str, proof: &[Proof]) -> Request {
    request(
        "/transfer/peek",
        &json!({ "code": code, "proof": proofs(proof) }),
    )
}

/// Connect it. `replace`: the device that leaves for it, when every place of its kind is taken.
#[cfg(feature = "give")]
pub fn approve(code: &str, proof: &[Proof], replace: Option<&str>) -> Request {
    let mut body = json!({ "code": code, "proof": proofs(proof) });
    if let Some(device) = replace {
        body["replace"] = device.into();
    }
    request("/transfer/approve", &body)
}

#[cfg(feature = "give")]
pub fn devices(proof: &[Proof]) -> Request {
    request("/devices", &json!({ "proof": proofs(proof) }))
}

#[cfg(feature = "give")]
pub fn remove(proof: &[Proof], device: &str) -> Request {
    request(
        "/devices/remove",
        &json!({ "proof": proofs(proof), "device_id": device }),
    )
}

/// The purchase was renewed; connected devices live on.
#[cfg(feature = "give")]
pub fn renew(proof: &[Proof]) -> Request {
    request("/licence/renew", &json!({ "proof": proofs(proof) }))
}

#[cfg(feature = "give")]
#[derive(Deserialize)]
pub struct Renewed {
    /// How many devices hang on the purchase.
    pub connected: u32,
}

#[cfg(feature = "give")]
fn class<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DeviceClass, D::Error> {
    let word = String::deserialize(d)?;
    DeviceClass::from_word(&word).ok_or_else(|| serde::de::Error::custom("unknown platform"))
}

/// The name the device gave itself, fit for the screen; anything else is no name.
#[cfg(feature = "give")]
fn name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_str().and_then(crate::device::shown_name))
}

/// Whether a place for the kind of the new device is still free.
#[cfg(feature = "give")]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Place {
    Free,
    /// Every place has a device; the owner chooses which of `devices` leaves, from `move_after` on (`None` = now).
    Taken {
        devices: Vec<Connected>,
        move_after: Option<i64>,
    },
    Wait {
        after: i64,
    },
    Reserved,
}

#[cfg(feature = "give")]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Peeked {
    #[serde(deserialize_with = "class")]
    pub platform: DeviceClass,
    #[serde(default, deserialize_with = "name")]
    pub name: Option<String>,
    pub seat: Place,
}

/// The app on a device that gets the support. Player and Music on one computer are two devices to the service.
#[cfg(any(feature = "give", feature = "receive"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskingApp {
    Player,
    Music,
    Engine,
}

/// A word nobody knows here is no reason to lose the list.
#[cfg(feature = "give")]
fn app<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<AskingApp>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(match value.as_str() {
        Some("player") => Some(AskingApp::Player),
        Some("music") => Some(AskingApp::Music),
        Some("engine") => Some(AskingApp::Engine),
        _ => None,
    })
}

/// One connected device.
#[cfg(feature = "give")]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Connected {
    pub device_id: String,
    #[serde(deserialize_with = "class")]
    pub platform: DeviceClass,
    #[serde(default, deserialize_with = "name")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "app")]
    pub app: Option<AskingApp>,
    pub added: i64,
}

#[cfg(feature = "give")]
#[derive(Deserialize)]
pub struct DeviceList {
    pub devices: Vec<Connected>,
}

// MARK: The device that gets the support

/// Which app asks, and whether its store would bring it a purchase by itself.
#[cfg(feature = "receive")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asker {
    pub app: AskingApp,
    /// `false` for an app from the website on a device whose store sells Swiftly.
    pub from_store: bool,
}

#[cfg(feature = "receive")]
impl Default for Asker {
    fn default() -> Self {
        Self {
            app: AskingApp::Player,
            from_store: true,
        }
    }
}

/// `name`: what this device calls itself ([`crate::device::shown_name`]); left out when there is none.
#[cfg(feature = "receive")]
pub fn open(
    device: &DeviceId,
    class: DeviceClass,
    asker: Asker,
    accepts_web: bool,
    name: Option<&str>,
) -> Request {
    let mut body = json!({ "device_id": device.to_hex(), "platform": class.word() });
    match asker.app {
        AskingApp::Player => {}
        AskingApp::Music => body["app"] = "music".into(),
        AskingApp::Engine => body["app"] = "engine".into(),
    }
    if !asker.from_store {
        body["store"] = false.into();
    }
    // Said only by a version that cannot use such a purchase, so that no place is taken for nothing.
    if !accepts_web {
        body["accepts_web"] = false.into();
    }
    if let Some(name) = name {
        body["name"] = name.into();
    }
    request("/transfer/open", &body)
}

#[cfg(feature = "receive")]
#[derive(Deserialize)]
pub struct Opened {
    pub code: String,
    pub expires: i64,
    pub now: i64,
}

#[cfg(feature = "receive")]
pub fn poll(code: &str, device: &DeviceId) -> Request {
    request(
        "/transfer/poll",
        &json!({ "code": code, "device_id": device.to_hex() }),
    )
}

/// The licence itself says plan, end and id, and it is signed; the plain copies in the answer are not read.
#[cfg(feature = "receive")]
#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Polled {
    /// `held`: someone has scanned the code and is buying. It then lives from `now` until `expires`.
    Waiting {
        #[serde(default)]
        held: bool,
        expires: Option<i64>,
        now: Option<i64>,
    },
    Done {
        key: String,
    },
}

#[cfg(feature = "receive")]
pub fn status(licence: &str, device: &DeviceId) -> Request {
    request(
        "/licence/status",
        &json!({ "licence_id": licence, "device_id": device.to_hex() }),
    )
}

#[cfg(feature = "receive")]
#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Status {
    Active { key: String },
    Ended,
    Revoked,
    Removed,
    Unknown,
}

/// A connected device takes itself off the list; its licence proves it together with the signature.
#[cfg(feature = "receive")]
pub fn leave(key: &str, device: &DeviceId) -> Request {
    request(
        "/devices/remove",
        &json!({ "proof": { "licence": key }, "device_id": device.to_hex() }),
    )
}
