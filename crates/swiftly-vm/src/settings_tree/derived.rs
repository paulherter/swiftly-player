//! Merged pickers of the settings tree and their lossless mapping onto the stored keys.
//! No stored key is renamed; `to_keys(from_keys(k), k) == k` for every stored state.

use swiftly_rules::playback_selection::BITRATE_LEVELS;

/// The two keys behind "Qualität" (`immerDirectPlay`, `bitratenGrenze`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityKeys {
    /// Always Direct Play.
    pub direct_play: bool,
    /// Bitrate limit in Mbit/s, 0 = unlimited.
    pub limit_mbit: i64,
}

/// "Qualität".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// The original file, the server never converts.
    Original,
    /// The server converts when needed, no limit.
    Automatic,
    /// The server converts above this many Mbit/s.
    Mbit(i64),
}

impl Quality {
    const PRESETS: [Quality; 7] = [
        Quality::Original,
        Quality::Automatic,
        Quality::Mbit(80),
        Quality::Mbit(40),
        Quality::Mbit(20),
        Quality::Mbit(8),
        Quality::Mbit(4),
    ];

    /// The picker value of the stored pair.
    pub fn from_keys(k: &QualityKeys) -> Self {
        if k.direct_play {
            Self::Original
        } else if k.limit_mbit <= 0 {
            Self::Automatic
        } else {
            Self::Mbit(k.limit_mbit)
        }
    }

    /// Like [`Self::from_keys`]; an account that cannot have video converted always reads as Original.
    pub fn from_keys_for(k: &QualityKeys, can_convert: bool) -> Self {
        if can_convert {
            Self::from_keys(k)
        } else {
            Self::Original
        }
    }

    /// The pair to store. Original keeps the limit that was stored, so switching back restores it.
    pub fn to_keys(self, prev: &QualityKeys) -> QualityKeys {
        match self {
            Self::Original => QualityKeys {
                direct_play: true,
                limit_mbit: prev.limit_mbit,
            },
            Self::Automatic => QualityKeys {
                direct_play: false,
                limit_mbit: 0,
            },
            Self::Mbit(n) => QualityKeys {
                direct_play: false,
                limit_mbit: n,
            },
        }
    }

    /// The offered values; a server that cannot convert offers Original only.
    pub fn options(can_convert: bool) -> Vec<Quality> {
        if can_convert {
            Self::PRESETS.to_vec()
        } else {
            vec![Self::Original]
        }
    }

    /// [`Self::options`] plus the current value when it is none of the presets (a stored limit stays selectable).
    pub fn options_with(can_convert: bool, current: Quality) -> Vec<Quality> {
        let mut all = Self::options(can_convert);
        if !all.contains(&current) {
            all.push(current);
        }
        all
    }

    /// The stored value of an option in the tree.
    pub fn value(self) -> String {
        match self {
            Self::Original => "original".to_owned(),
            Self::Automatic => "auto".to_owned(),
            Self::Mbit(n) => n.to_string(),
        }
    }

    /// Reads [`Self::value`]; only the known limits of the player rules are accepted.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "original" => Some(Self::Original),
            "auto" => Some(Self::Automatic),
            n => n
                .parse::<i64>()
                .ok()
                .filter(|v| *v > 0 && BITRATE_LEVELS.contains(v))
                .map(Self::Mbit),
        }
    }
}

/// "Sprungweite": the back and forward seconds as one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkipPair {
    /// Seconds back (`zurueckSek`).
    pub back: i64,
    /// Seconds forward (`vorSek`).
    pub forward: i64,
}

impl SkipPair {
    /// The offered pairs. 10/30 was the default up to 1.1.1, 60 s its longest skip.
    pub const PRESETS: [SkipPair; 6] = [
        SkipPair {
            back: 10,
            forward: 10,
        },
        SkipPair {
            back: 15,
            forward: 15,
        },
        SkipPair {
            back: 5,
            forward: 15,
        },
        SkipPair {
            back: 10,
            forward: 30,
        },
        SkipPair {
            back: 30,
            forward: 30,
        },
        SkipPair {
            back: 60,
            forward: 60,
        },
    ];

    /// The pair of the stored keys.
    pub fn from_keys(back: i64, forward: i64) -> Self {
        Self { back, forward }
    }

    /// The keys to store, `(zurueckSek, vorSek)`.
    pub fn to_keys(self) -> (i64, i64) {
        (self.back, self.forward)
    }

    /// The presets plus the stored pair when it is none of them.
    pub fn options_with(current: SkipPair) -> Vec<SkipPair> {
        let mut all = Self::PRESETS.to_vec();
        if !all.contains(&current) {
            all.push(current);
        }
        all
    }

    /// The stored value of an option, `10/10`.
    pub fn value(self) -> String {
        format!("{}/{}", self.back, self.forward)
    }

    /// Reads [`Self::value`].
    pub fn parse(s: &str) -> Option<Self> {
        let (b, f) = s.split_once('/')?;
        Some(Self {
            back: b.parse().ok()?,
            forward: f.parse().ok()?,
        })
    }
}

/// The keys behind "Untertitel" (`utSprache`, `utAuto`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleKeys {
    /// Wanted language, empty = none chosen.
    pub language: String,
    /// Automatic subtitles.
    pub auto: bool,
}

/// "Untertitel".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubtitleChoice {
    /// No automatic subtitles.
    Off,
    /// Automatic, in the device language.
    Automatic,
    /// Automatic, in this language.
    Language(String),
}

impl SubtitleChoice {
    /// The choice of the stored pair.
    pub fn from_keys(k: &SubtitleKeys) -> Self {
        match (k.auto, k.language.is_empty()) {
            (false, _) => Self::Off,
            (true, true) => Self::Automatic,
            (true, false) => Self::Language(k.language.clone()),
        }
    }

    /// The pair to store. Off keeps the language; choosing a language switches automatic on.
    pub fn to_keys(&self, prev: &SubtitleKeys) -> SubtitleKeys {
        match self {
            Self::Off => SubtitleKeys {
                language: prev.language.clone(),
                auto: false,
            },
            Self::Automatic => SubtitleKeys {
                language: String::new(),
                auto: true,
            },
            Self::Language(l) => SubtitleKeys {
                language: l.clone(),
                auto: true,
            },
        }
    }

    /// The stored value of an option: `off`, `auto` or `lang:<code>`.
    pub fn value(&self) -> String {
        match self {
            Self::Off => "off".to_owned(),
            Self::Automatic => "auto".to_owned(),
            Self::Language(l) => format!("lang:{l}"),
        }
    }

    /// Reads [`Self::value`].
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "off" => Some(Self::Off),
            "auto" => Some(Self::Automatic),
            _ => s
                .strip_prefix("lang:")
                .filter(|l| !l.is_empty())
                .map(|l| Self::Language(l.to_owned())),
        }
    }
}

/// The keys behind "Gesehenes wieder anbieten" (`naechsteWiederschauen`, `naechsteMaxTage`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewatchKeys {
    /// Watched series are offered again.
    pub offered: bool,
    /// Days a series stays in "Nächste Folge" (0..=1000).
    pub max_days: i64,
}

/// "Gesehenes wieder anbieten" with "Ausblenden nach".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewatchChoice {
    /// Offer watched titles again.
    pub offered: bool,
    /// Hide after this many days; [`Self::NEVER_HIDE_DAYS`] reads as "Nie".
    pub days: i64,
}

impl RewatchChoice {
    /// Jellyfin Web's maximum, shown as "Nie".
    pub const NEVER_HIDE_DAYS: i64 = 1000;

    /// The choice of the stored pair (days clamped to 0..=1000).
    pub fn from_keys(k: &RewatchKeys) -> Self {
        Self {
            offered: k.offered,
            days: k.max_days.clamp(0, Self::NEVER_HIDE_DAYS),
        }
    }

    /// The pair to store.
    pub fn to_keys(self) -> RewatchKeys {
        RewatchKeys {
            offered: self.offered,
            max_days: self.days,
        }
    }
}
