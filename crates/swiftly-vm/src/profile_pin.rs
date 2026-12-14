//! `ProfilePin` (CORE-PLAN 3.5): entering the four digits of a protected Plex profile.
//!
//! `Entering` (max 4 digits) -> `Checking` on the 4th digit -> `Ok` | `Wrong{shake}` | `Locked{text}`. A wrong
//! PIN shakes and goes back to an empty entry when the shell reports the 400 ms pause (`Settled`). A lockout shows
//! the server's own sentence and stays until the user leaves. The digits are never in `Debug` output.

/// The digits of a PIN: `Debug` shows nothing.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct PinText(String);

impl PinText {
    /// The digits, for the check request only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for PinText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PinText(****)")
    }
}

/// How many digits a profile PIN has.
pub const PIN_LENGTH: usize = 4;

/// Where the entry stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinState {
    /// Typing; `filled` dots are on.
    Entering {
        /// Digits typed.
        filled: usize,
    },
    /// The PIN is being checked.
    Checking,
    /// Accepted.
    Ok,
    /// Refused; `shake` grows with every wrong PIN so the shell shakes again.
    Wrong {
        /// How many wrong PINs so far.
        shake: u32,
    },
    /// The server locked the profile for a while; its sentence.
    Locked {
        /// The server's text.
        text: String,
    },
}

/// What the server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinAnswer {
    /// Right.
    Ok,
    /// Wrong.
    Wrong,
    /// Too many tries, with the server's text.
    Locked(String),
}

/// Input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinEvent {
    /// A key; anything but an ASCII digit is ignored.
    Digit(char),
    /// Delete the last digit.
    Delete,
    /// The answer of the check.
    Answer(PinAnswer),
    /// The 400 ms after a wrong PIN are over.
    Settled,
}

/// What the host does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinEffect {
    /// Check this PIN with the server.
    Check(PinText),
}

/// The machine.
#[derive(Debug, Clone)]
pub struct ProfilePin {
    digits: PinText,
    state: PinState,
    shakes: u32,
}

impl Default for ProfilePin {
    fn default() -> Self {
        Self::new()
    }
}

impl ProfilePin {
    /// An empty entry.
    pub fn new() -> Self {
        Self {
            digits: PinText::default(),
            state: PinState::Entering { filled: 0 },
            shakes: 0,
        }
    }

    /// The state.
    pub fn state(&self) -> &PinState {
        &self.state
    }

    /// Dots to draw as filled.
    pub fn filled(&self) -> usize {
        self.digits.0.len()
    }

    /// How many wrong PINs so far.
    pub fn shake(&self) -> u32 {
        self.shakes
    }

    /// The one place that moves the entry.
    pub fn reduce(&mut self, event: PinEvent) -> Option<PinEffect> {
        match (&self.state, event) {
            (PinState::Entering { .. }, PinEvent::Digit(c)) if c.is_ascii_digit() => {
                self.digits.0.push(c);
                if self.digits.0.len() >= PIN_LENGTH {
                    self.state = PinState::Checking;
                    Some(PinEffect::Check(self.digits.clone()))
                } else {
                    self.state = PinState::Entering {
                        filled: self.digits.0.len(),
                    };
                    None
                }
            }
            (PinState::Entering { .. }, PinEvent::Delete) => {
                self.digits.0.pop();
                self.state = PinState::Entering {
                    filled: self.digits.0.len(),
                };
                None
            }
            (PinState::Checking, PinEvent::Answer(answer)) => {
                match answer {
                    PinAnswer::Ok => self.state = PinState::Ok,
                    PinAnswer::Wrong => {
                        self.shakes += 1;
                        self.state = PinState::Wrong { shake: self.shakes };
                    }
                    PinAnswer::Locked(text) => self.state = PinState::Locked { text },
                }
                None
            }
            (PinState::Wrong { .. }, PinEvent::Settled) => {
                self.digits = PinText::default();
                self.state = PinState::Entering { filled: 0 };
                None
            }
            _ => None,
        }
    }
}
