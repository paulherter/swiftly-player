//! What a server adapter answers beyond the model types: the same shapes for every family.

use crate::model::{Channel, TunerInfo, UtcMs};

/// Whether Live TV works for this user, and what the guide covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Availability {
    /// Live TV is on for the server and this user.
    pub enabled: bool,
    pub tuner: TunerInfo,
    /// The first and the last instant the server has guide data for.
    pub guide_days: (UtcMs, UtcMs),
}

/// One page of the channel list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPage {
    pub channels: Vec<Channel>,
    /// Index of the first channel of the page in the server's order.
    pub start: u32,
    /// All channels the server has, when it says.
    pub total: Option<u32>,
}
