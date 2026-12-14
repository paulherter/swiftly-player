//! "Übergeben an …" for a live channel: one explicit state and one transition function.
//!
//! A channel has no position, so only the channel id goes out; the other device builds its own plan. The server
//! must be able to command another session: Jellyfin/Emby can (`PlayNow` with the channel's item id), Plex cannot
//! from here, so a Plex channel (or none) is [`LiveHandoffState::Unavailable`] and the shell hides the action.

use swiftly_livetv::TuneRef;

use crate::player_menu::{HandoffDevice, HandoffInput};

/// The kind of server a channel is tuned through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveHandoffSource {
    /// Jellyfin or Emby.
    Jellyfin,
    /// Plex.
    Plex,
    /// A Swiftly Engine: it has no "play now" for a channel yet, so the hand-over is hidden.
    Engine,
}

impl LiveHandoffSource {
    /// The source of a channel's tune reference.
    #[must_use]
    pub fn of(tune: &TuneRef) -> Self {
        match tune {
            TuneRef::Jellyfin { .. } => Self::Jellyfin,
            TuneRef::Plex { .. } => Self::Plex,
            TuneRef::Engine { .. } => Self::Engine,
        }
    }

    fn can_hand_over(self) -> bool {
        matches!(self, Self::Jellyfin)
    }
}

/// Where the hand-over of the channel on air stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveHandoffState {
    /// The channel on air cannot be handed over (Plex, or none): the shell offers no action.
    Unavailable,
    /// Can be handed over; nothing running.
    Idle,
    /// This device (takeover session id) is taking the channel over.
    Handing {
        /// Takeover session id of the device.
        device_id: String,
    },
    /// The device was told to play the channel.
    Sent {
        /// The device's name.
        name: String,
    },
    /// The device could not be told.
    Failed {
        /// The sentence to show (already translated by the server call).
        reason: String,
    },
}

/// What happens to the hand-over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveHandoffEvent {
    /// The channel on air changed (`None`: nothing is tuned).
    Tuned(Option<LiveHandoffSource>),
    /// The user chose a device for this channel.
    Choose {
        /// The channel on air.
        channel_id: String,
        /// Takeover session id of the device.
        device_id: String,
    },
    /// The device accepted.
    Delivered {
        /// The device's name.
        name: String,
    },
    /// The device or the server refused.
    Refused {
        /// The sentence to show.
        reason: String,
    },
    /// The result was seen.
    Dismiss,
}

/// What the host does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveHandoffEffect {
    /// Tell the device to play the channel (id only, no position).
    Deliver {
        /// The channel.
        channel_id: String,
        /// Takeover session id of the device.
        device_id: String,
    },
}

/// The one place where the hand-over changes state.
#[must_use]
pub fn live_handoff_next(
    state: &LiveHandoffState,
    event: LiveHandoffEvent,
) -> (LiveHandoffState, Option<LiveHandoffEffect>) {
    use LiveHandoffState as S;
    let same = || (state.clone(), None);
    match (state, event) {
        // A running hand-over is decided by its answer, whatever is tuned meanwhile.
        (S::Handing { .. }, LiveHandoffEvent::Tuned(_)) => same(),
        (_, LiveHandoffEvent::Tuned(Some(s))) if s.can_hand_over() => match state {
            S::Unavailable | S::Sent { .. } | S::Failed { .. } => (S::Idle, None),
            _ => same(),
        },
        (_, LiveHandoffEvent::Tuned(_)) => (S::Unavailable, None),
        (
            S::Idle | S::Sent { .. } | S::Failed { .. },
            LiveHandoffEvent::Choose {
                channel_id,
                device_id,
            },
        ) => (
            S::Handing {
                device_id: device_id.clone(),
            },
            Some(LiveHandoffEffect::Deliver {
                channel_id,
                device_id,
            }),
        ),
        (S::Handing { .. }, LiveHandoffEvent::Delivered { name }) => (S::Sent { name }, None),
        (S::Handing { .. }, LiveHandoffEvent::Refused { reason }) => (S::Failed { reason }, None),
        (S::Sent { .. } | S::Failed { .. }, LiveHandoffEvent::Dismiss) => (S::Idle, None),
        _ => same(),
    }
}

impl LiveHandoffState {
    /// The device list for the player's "Übergeben an …" level: the device being handed to shows its spinner.
    #[must_use]
    pub fn menu_input(&self, devices: Vec<HandoffDevice>) -> HandoffInput {
        match self {
            Self::Handing { device_id } => HandoffInput::Handing {
                devices,
                busy: device_id.clone(),
            },
            _ => HandoffInput::Devices(devices),
        }
    }
}
