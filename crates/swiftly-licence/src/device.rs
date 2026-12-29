//! The key pair of this installation. The private half lives only in the platform's secure store and never leaves
//! it; the id the service and the licence know is made from the public half, so a copied licence is worth nothing
//! without the key.

use std::fmt;

use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use swiftly_accounts::{SecretRead, SecretStore};
use zeroize::{Zeroize, Zeroizing};

/// The name of the private half in the secure store; never change.
pub const KEY_NAME: &str = "support.deviceKey";

/// 16 bytes made from the public key. Never all zero.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId([u8; 16]);

impl DeviceId {
    /// `None` for all zero.
    pub fn from_bytes(bytes: [u8; 16]) -> Option<Self> {
        (bytes != [0; 16]).then_some(Self(bytes))
    }

    /// From 32 lower-case hex characters.
    pub fn from_hex(text: &str) -> Option<Self> {
        Self::from_bytes(unhex(text)?.as_slice().try_into().ok()?)
    }

    /// The bytes.
    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// 32 lower-case hex characters.
    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({:02x}..)", self.0[0])
    }
}

/// Why there is no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKeyError {
    /// The secure store is locked or broken. A key may exist, so none is made.
    Unreadable,
    /// The store did not keep the new key.
    NotKept,
    /// The system gave no random bytes.
    NoRandom,
}

/// The key pair of this installation. `Debug` never shows the private half.
pub struct DeviceKey(SigningKey);

impl fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceKey({:?})", self.id())
    }
}

impl DeviceKey {
    /// From the 32 private bytes.
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Self(SigningKey::from_bytes(seed))
    }

    /// The key in the store, if there is one.
    pub fn load(store: &dyn SecretStore) -> Result<Option<Self>, DeviceKeyError> {
        match store.read(KEY_NAME) {
            SecretRead::Missing => Ok(None),
            SecretRead::Unreadable => Err(DeviceKeyError::Unreadable),
            SecretRead::Value(text) => {
                let text = Zeroizing::new(text);
                let bytes = unhex(&text).map(Zeroizing::new);
                Ok(bytes
                    .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
                    .map(|mut seed| {
                        let key = Self::from_seed(&seed);
                        seed.zeroize();
                        key
                    }))
            }
        }
    }

    /// The stored key, or a new one that is stored at once. A damaged entry is replaced; a store that cannot be read
    /// is an error, because replacing the key would end the licence that hangs on it.
    pub fn load_or_create(store: &dyn SecretStore) -> Result<Self, DeviceKeyError> {
        if let Some(key) = Self::load(store)? {
            return Ok(key);
        }
        let mut seed = Zeroizing::new([0u8; 32]);
        getrandom::fill(seed.as_mut_slice()).map_err(|_| DeviceKeyError::NoRandom)?;
        store.set(KEY_NAME, &Zeroizing::new(hex(seed.as_slice())));
        let made = Self::from_seed(&seed);
        match Self::load(store)? {
            Some(kept) if kept.id() == made.id() => Ok(kept),
            _ => Err(DeviceKeyError::NotKept),
        }
    }

    /// The public half, 64 hex characters.
    pub fn public_hex(&self) -> String {
        hex(self.0.verifying_key().as_bytes())
    }

    /// The first 16 bytes of SHA-256 over the public half.
    pub fn id(&self) -> DeviceId {
        let digest = Sha256::digest(self.0.verifying_key().as_bytes());
        let mut id = [0u8; 16];
        id.copy_from_slice(&digest[..16]);
        DeviceId(id)
    }

    /// The signature over one request, 128 hex characters.
    pub fn sign(&self, path: &str, time: i64, body: &[u8]) -> String {
        hex(&self.0.sign(&signed_text(path, time, body)).to_bytes())
    }
}

/// What a request signature covers: `"SWD1" 0 path 0 time 0 SHA-256(body)`.
pub fn signed_text(path: &str, time: i64, body: &[u8]) -> Vec<u8> {
    let mut text = b"SWD1\0".to_vec();
    text.extend_from_slice(path.as_bytes());
    text.push(0);
    text.extend_from_slice(time.to_string().as_bytes());
    text.push(0);
    text.extend_from_slice(&Sha256::digest(body));
    text
}

/// What kind of device it is. One place of a support belongs to each kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceClass {
    Iphone,
    Ipad,
    Mac,
    AppleTv,
    Android,
    AndroidTv,
    Linux,
    Windows,
    /// A Swiftly Engine. It has a place of its own, whatever machine it runs on.
    Engine,
}

impl DeviceClass {
    /// Every kind.
    pub const ALL: [Self; 9] = [
        Self::Iphone,
        Self::Ipad,
        Self::Mac,
        Self::AppleTv,
        Self::Android,
        Self::AndroidTv,
        Self::Linux,
        Self::Windows,
        Self::Engine,
    ];

    /// The word on the wire.
    pub fn word(self) -> &'static str {
        match self {
            Self::Iphone => "iphone",
            Self::Ipad => "ipad",
            Self::Mac => "mac",
            Self::AppleTv => "appletv",
            Self::Android => "android",
            Self::AndroidTv => "androidtv",
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Engine => "engine",
        }
    }

    /// From the word on the wire.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.word() == word)
    }

    /// The name of the system. Never shown alone: on screen is the name the device gave itself, or [`crate::copy::kind`].
    fn system(self) -> &'static str {
        match self {
            Self::Iphone => "iPhone",
            Self::Ipad => "iPad",
            Self::Mac => "Mac",
            Self::AppleTv => "Apple TV",
            Self::Android => "Android",
            Self::AndroidTv => "Android TV",
            Self::Linux => "Linux",
            Self::Windows => "Windows",
            Self::Engine => "Swiftly Engine",
        }
    }
}

/// The longest name on screen, in characters.
const NAME_LENGTH: usize = 40;

/// The name another device gave itself (computer name, model), fit for the screen. It comes from outside: one line,
/// nothing invisible, not long. `None` when nothing is left or when it only names a system.
pub fn shown_name(name: &str) -> Option<String> {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let clean: String = name
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !hidden(*c))
        .collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(NAME_LENGTH).collect();
    let short = short.trim_end();
    let says_nothing = short.is_empty()
        || short.eq_ignore_ascii_case("localhost")
        || DeviceClass::ALL
            .iter()
            .any(|c| short.eq_ignore_ascii_case(c.system()));
    (!says_nothing).then(|| short.to_owned())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[a, b]| Some((nibble(*a)? << 4) | nibble(*b)?))
        .collect()
}
