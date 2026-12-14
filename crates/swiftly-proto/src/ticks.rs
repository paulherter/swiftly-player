// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use serde::{Deserialize, Serialize};

/// A time in 100 ns units, as Jellyfin sends `RunTimeTicks` and `PlaybackPositionTicks`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Ticks(pub i64);

impl Ticks {
    pub const PER_SECOND: i64 = 10_000_000;
    pub const PER_MILLISECOND: i64 = 10_000;

    pub const fn from_ms(ms: i64) -> Self {
        Ticks(ms.saturating_mul(Self::PER_MILLISECOND))
    }

    pub const fn from_secs(secs: i64) -> Self {
        Ticks(secs.saturating_mul(Self::PER_SECOND))
    }

    /// Whole milliseconds, rounded towards zero.
    pub const fn as_ms(self) -> i64 {
        self.0 / Self::PER_MILLISECOND
    }

    pub const fn as_secs_f64(self) -> f64 {
        self.0 as f64 / Self::PER_SECOND as f64
    }
}
