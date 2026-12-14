// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::fmt;
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A 128-bit id. Shown as 32 lower-case hex digits (Jellyfin "N" format); read with or without
/// dashes, braces and in any case. This type only parses and displays: item ids are random
/// (UUID v7, made by `engine-db`) and never computed from a name or a path.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Id([u8; 16]);

/// An id string was not 32 hex digits (after removing dashes and braces).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseIdError(String);

impl fmt::Display for ParseIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a 128-bit id: {:?}", self.0)
    }
}

impl std::error::Error for ParseIdError {}

impl Id {
    /// The all-zero id (Jellyfin's `Guid.Empty`).
    pub const NIL: Id = Id([0; 16]);

    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Id(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Parses 32 hex digits; dashes (`8-4-4-4-12`) and one pair of braces are accepted, case is ignored.
    pub fn from_hex(text: &str) -> Result<Self, ParseIdError> {
        let trimmed = text
            .strip_prefix('{')
            .and_then(|t| t.strip_suffix('}'))
            .unwrap_or(text);
        let mut nibbles = [0u8; 32];
        let mut count = 0;
        for c in trimmed.chars() {
            if c == '-' {
                continue;
            }
            let value = c
                .to_digit(16)
                .ok_or_else(|| ParseIdError(text.to_owned()))?;
            let slot = nibbles
                .get_mut(count)
                .ok_or_else(|| ParseIdError(text.to_owned()))?;
            *slot = value as u8;
            count += 1;
        }
        if count != 32 {
            return Err(ParseIdError(text.to_owned()));
        }
        let mut bytes = [0u8; 16];
        let (pairs, _) = nibbles.as_chunks::<2>();
        for (byte, [high, low]) in bytes.iter_mut().zip(pairs) {
            *byte = (high << 4) | low;
        }
        Ok(Id(bytes))
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({self})")
    }
}

impl FromStr for Id {
    type Err = ParseIdError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Id::from_hex(s)
    }
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct IdVisitor;
        impl Visitor<'_> for IdVisitor {
            type Value = Id;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a 32-digit hex id")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Id, E> {
                Id::from_hex(v).map_err(E::custom)
            }
        }
        deserializer.deserialize_str(IdVisitor)
    }
}

/// In the OpenAPI document an id is a plain 32-digit hex string.
#[cfg(feature = "openapi")]
impl utoipa::PartialSchema for Id {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .description(Some("128-bit id as 32 lower-case hex digits"))
            .into()
    }
}

#[cfg(feature = "openapi")]
impl utoipa::ToSchema for Id {}
