//! What the server wants shown before a title (`Items/{id}/Intros`: prerolls and cinema mode plugins), planned and
//! ready to play. The hosts show the clips in front of their player; what is asked for, what is left out and when an
//! intro is given up is decided here.

use std::sync::Arc;

use swiftly_jellyfin::JellyfinClient;
use swiftly_net::{ErrorKind, HttpTransport};
use swiftly_playback::device_profile::{DeviceProfile, Flavour};
use swiftly_playback::dolby_vision::HostDecoders;
use swiftly_playback::playback_plan::PlaybackPlan;

/// How long a host waits for the intros before it opens the film without them.
pub const INTRO_WAIT_SECONDS: f64 = 3.0;

/// How long an intro may stand still before it is given up.
pub const INTRO_STILL_SECONDS: f64 = 10.0;

/// Whether a start asks for intros at all. Whoever resumes wants to go on, a file on the device must not wait for a
/// server, and a group or a hand-over runs on a clock an intro would break.
pub fn asks_for_intros(start_at: f64, on_device: bool, shared: bool) -> bool {
    !on_device && !shared && start_at < 1.0
}

/// One intro and how to play it.
#[derive(Debug, Clone, PartialEq)]
pub struct Intro {
    /// The clip's item id.
    pub item_id: String,
    /// The clip's name on the server.
    pub name: String,
    /// The plan; always [`PlaybackPlan::is_lossless`].
    pub plan: PlaybackPlan,
}

/// The intros of a title in the server's order. Empty for anything but a movie or an episode, on Plex (which hands its
/// preroll out through a play queue), and when the server fails: an intro never stands in the way of the film. A clip the
/// server would have to transcode is left out.
///
/// # Errors
/// [`ErrorKind::InvalidServerUrl`] if the account's address is not an http(s) address.
pub async fn intro_plans<T: HttpTransport + 'static>(
    transport: Arc<T>,
    host: &crate::host::Host,
    account: &crate::account::AccountRef,
    item_id: &str,
    flavour: Flavour,
    hardware_av1: bool,
    max_bitrate: i64,
) -> Result<Vec<Intro>, ErrorKind> {
    let (client, _) = crate::detail::clients(&transport, host, Some(account))?;
    let Some(client) = client else {
        return Ok(Vec::new());
    };
    Ok(intros_of(
        &client,
        item_id,
        flavour,
        HostDecoders::av1(hardware_av1),
        max_bitrate,
    )
    .await)
}

/// [`intro_plans`] for a host that holds the client itself.
pub async fn intros_of<T: HttpTransport>(
    client: &JellyfinClient<T>,
    item_id: &str,
    flavour: Flavour,
    decoders: HostDecoders,
    max_bitrate: i64,
) -> Vec<Intro> {
    let (item, clips) =
        futures_util::future::join(client.item(item_id), client.intros(item_id)).await;
    let title = item
        .ok()
        .is_some_and(|i| matches!(i.type_.as_deref(), Some("Movie" | "Episode")));
    if !title {
        return Vec::new();
    }
    let mut out = Vec::new();
    for clip in clips.unwrap_or_default() {
        let plan = crate::detail::fetch_plan_for(
            client,
            &clip.id,
            DeviceProfile::for_flavour(flavour, max_bitrate),
            None,
            Some((flavour, decoders)),
        )
        .await;
        if let Ok(Some(plan)) = plan
            && plan.is_lossless()
        {
            out.push(Intro {
                item_id: clip.id,
                name: clip.name,
                plan,
            });
        }
    }
    out
}

/// Gives up an intro that stands still for [`INTRO_STILL_SECONDS`].
#[derive(Debug, Clone, Copy)]
pub struct IntroPatience {
    position: f64,
    moved_at: f64,
}

impl IntroPatience {
    /// Starts to count at `now` (seconds on any steady clock).
    pub fn new(now: f64) -> Self {
        Self {
            position: 0.0,
            moved_at: now,
        }
    }

    /// Whether the intro is given up. `held`: the viewer or the app paused it, so standing still is no fault.
    pub fn is_over(&mut self, position: f64, now: f64, held: bool) -> bool {
        if held || position > self.position {
            self.position = self.position.max(position);
            self.moved_at = now;
        }
        now - self.moved_at >= INTRO_STILL_SECONDS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_streamed_start_from_the_beginning_asks() {
        assert!(asks_for_intros(0.0, false, false));
        assert!(!asks_for_intros(600.0, false, false), "resuming");
        assert!(!asks_for_intros(0.0, true, false), "a download");
        assert!(!asks_for_intros(0.0, false, true), "a group");
    }

    #[test]
    fn an_intro_that_stands_still_is_given_up_but_not_one_that_is_paused() {
        let mut p = IntroPatience::new(0.0);
        assert!(!p.is_over(0.0, 9.0, false));
        assert!(!p.is_over(1.0, 9.5, false), "it plays");
        assert!(!p.is_over(1.0, 60.0, true), "paused");
        assert!(!p.is_over(1.0, 69.0, false));
        assert!(p.is_over(1.0, 70.0, false));
    }
}
