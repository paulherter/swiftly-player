//! The licence bound to this device (`SS3-...`), checked offline. The shop checks the same vectors
//! (`tests/fixtures/ss3-vectors.json`).
//!
//! Before Base32: version (3), flags (bit 0 test, bits 4-7 id of the signing key), app (1 Swiftly), plan (1 monthly, 3 yearly,
//! 2 lifetime), source (1 website, 2 Apple, 3 Google Play), purchase day (2 bytes, big endian), last day (2 bytes,
//! 0 = never; monthly = period end + grace), licence id (16), device id (16), name (UTF-8, 0 to 48 bytes), then the
//! Ed25519 signature over "SS3" and everything before it.

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use swiftly_support::base32;

use crate::device::{DeviceId, hex};
use crate::target::PRODUCTION_KEYS;

const HEAD: usize = 41;
const SIGNATURE: usize = 64;
const MAX_NAME: usize = 48;
const MAX_TEXT: usize = 400;
const DAY: i64 = 86_400;
const APP_SWIFTLY: u8 = 1;
/// Days a monthly licence outlives its paid period.
pub const GRACE_DAYS: i64 = 10;

/// Which licences this build takes.
#[derive(Debug, Clone)]
pub struct Trust {
    /// Signing keys by id.
    pub keys: Vec<(u8, [u8; 32])>,
    /// Licences of test purchases count (tests and proof builds only).
    pub test: bool,
}

impl Trust {
    /// What a released app takes.
    pub fn production() -> Self {
        Self {
            keys: PRODUCTION_KEYS.to_vec(),
            test: false,
        }
    }
}

/// Why a licence was refused; `as_str` is the word of the shared vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Malformed,
    UnknownKey,
    BadSignature,
    /// Made for another device.
    Device,
    Test,
    /// Bought in a way this build does not take.
    Source,
    Expired,
}

impl Reason {
    /// The word of the shared vectors.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::UnknownKey => "unknown_key",
            Self::BadSignature => "bad_signature",
            Self::Device => "device",
            Self::Test => "test",
            Self::Source => "source",
            Self::Expired => "expired",
        }
    }
}

/// What was bought.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plan {
    Monthly,
    Yearly,
    Lifetime,
}

/// A licence whose signature, layout and device are right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Licence {
    /// 32 hex characters.
    pub id: String,
    pub plan: Plan,
    /// The purchase day.
    pub since: i64,
    /// The end of the paid period (a subscription), rounded up to the day.
    pub period_end: Option<i64>,
    /// When it stops counting (a subscription: period end and grace).
    pub expires: Option<i64>,
}

/// Reads a licence for `device`. With `now` one that has run out is refused.
pub fn read(
    text: &str,
    trust: &Trust,
    device: &DeviceId,
    now: Option<i64>,
) -> Result<Licence, Reason> {
    let bytes = text.trim().as_bytes();
    if bytes.len() > MAX_TEXT
        || !bytes
            .get(..4)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"SS3-"))
    {
        return Err(Reason::Malformed);
    }
    let raw = base32::decode(&bytes[4..]).ok_or(Reason::Malformed)?;
    if raw.len() < HEAD + SIGNATURE || raw[0] != 3 {
        return Err(Reason::Malformed);
    }
    let (payload, signature) = raw.split_at(raw.len() - SIGNATURE);
    let key_id = payload[1] >> 4;
    let (_, public) = trust
        .keys
        .iter()
        .find(|(id, _)| *id == key_id)
        .ok_or(Reason::UnknownKey)?;
    let mut message = b"SS3".to_vec();
    message.extend_from_slice(payload);
    let genuine = VerifyingKey::from_bytes(public)
        .ok()
        .zip(Signature::from_slice(signature).ok())
        .is_some_and(|(key, sig)| key.verify(&message, &sig).is_ok());
    if !genuine {
        return Err(Reason::BadSignature);
    }
    let plan = match payload[3] {
        1 => Plan::Monthly,
        2 => Plan::Lifetime,
        3 => Plan::Yearly,
        _ => return Err(Reason::Malformed),
    };
    let day = |at: usize| i64::from(u16::from_be_bytes([payload[at], payload[at + 1]])) * DAY;
    let last = day(7);
    let name = &payload[HEAD..];
    if payload[2] != APP_SWIFTLY
        || name.len() > MAX_NAME
        || std::str::from_utf8(name).is_err()
        || (plan == Plan::Lifetime) == (last > 0)
    {
        return Err(Reason::Malformed);
    }
    // `DeviceId` is never all zero, so a licence without a device matches none.
    if payload[25..41] != device.as_bytes()[..] {
        return Err(Reason::Device);
    }
    if payload[1] & 1 != 0 && !trust.test {
        return Err(Reason::Test);
    }
    match payload[4] {
        1 if cfg!(feature = "web-purchase") => {}
        2 | 3 => {}
        1 => return Err(Reason::Source),
        _ => return Err(Reason::Malformed),
    }
    let expires = (last > 0).then_some(last);
    if let (Some(now), Some(end)) = (now, expires)
        && now >= end
    {
        return Err(Reason::Expired);
    }
    Ok(Licence {
        id: hex(&payload[9..25]),
        plan,
        since: day(5),
        period_end: expires.map(|e| e - GRACE_DAYS * DAY),
        expires,
    })
}
