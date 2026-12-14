//! LT-15: digit entry on a remote or keyboard; tunes after a pause.

use crate::model::{Channel, ChannelId, UtcMs};

/// Longest entry.
pub const MAX_DIGITS: usize = 5;
/// Pause after the last digit before the channel is selected.
pub const TIMEOUT_MS: i64 = 1_500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NumberEntry {
    Idle,
    Typing { digits: String, since: UtcMs },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Digit(u8, UtcMs),
    /// The separator key ("."), so a sub-channel such as "5.1" can be typed. Ignored before the
    /// first digit and after a separator was typed.
    Separator(UtcMs),
    /// The clock moved; the host schedules one at `since + TIMEOUT_MS`.
    Tick(UtcMs),
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Show the digits typed so far.
    Show(String),
    Hide,
    Select(ChannelId),
    NoSuchChannel(String),
}

/// `channels` is the zap order of the active group; the first match wins.
pub fn reduce(
    state: &NumberEntry,
    event: Event,
    channels: &[Channel],
) -> (NumberEntry, Vec<Effect>) {
    match (state, event) {
        (NumberEntry::Idle, Event::Digit(d, now)) if d <= 9 => {
            typing(char::from(b'0' + d).to_string(), now)
        }
        (NumberEntry::Typing { digits, .. }, Event::Digit(d, now))
            if d <= 9 && digits.len() < MAX_DIGITS =>
        {
            typing(format!("{digits}{}", char::from(b'0' + d)), now)
        }
        (NumberEntry::Typing { digits, .. }, Event::Separator(now))
            if !digits.contains('.') && digits.len() < MAX_DIGITS =>
        {
            typing(format!("{digits}."), now)
        }
        (NumberEntry::Typing { digits, since }, Event::Tick(now)) if now - since >= TIMEOUT_MS => {
            let effect = match lookup(channels, digits) {
                Some(id) => Effect::Select(id),
                None => Effect::NoSuchChannel(digits.clone()),
            };
            (NumberEntry::Idle, vec![Effect::Hide, effect])
        }
        (NumberEntry::Typing { .. }, Event::Clear) => (NumberEntry::Idle, vec![Effect::Hide]),
        (s, _) => (s.clone(), Vec::new()),
    }
}

fn typing(digits: String, now: UtcMs) -> (NumberEntry, Vec<Effect>) {
    let show = Effect::Show(digits.clone());
    (NumberEntry::Typing { digits, since: now }, vec![show])
}

/// Exact number text first, else the first channel whose number starts with the digits.
pub fn lookup(channels: &[Channel], digits: &str) -> Option<ChannelId> {
    channels
        .iter()
        .find(|c| c.number.text == digits)
        .or_else(|| channels.iter().find(|c| c.number.text.starts_with(digits)))
        .map(|c| c.id.clone())
}
