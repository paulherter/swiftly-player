//! The intros before a title for the shells (`swiftly_vm::intros`).

use std::sync::{Arc, Mutex, PoisonError};

use swiftly_playback::device_profile::Flavour;
use swiftly_vm::{AccountRef, Host};

use crate::error::CoreError;
use crate::play_start::{PlanOnly, plan_ready};
use crate::transport::ForeignTransport;

/// One intro and how to play it; `plan` is always [`PlanOnly::Ready`].
#[derive(uniffi::Record, Clone, Debug)]
pub struct IntroClip {
    pub item_id: String,
    pub plan: PlanOnly,
}

pub(crate) async fn intro_clips(
    transport: &ForeignTransport,
    host: &Host,
    account: &AccountRef,
    item_id: &str,
    hardware_av1: bool,
    max_bitrate: i64,
) -> Result<Vec<IntroClip>, CoreError> {
    let flavour = if cfg!(target_os = "android") {
        Flavour::Media3
    } else {
        Flavour::Aether
    };
    Ok(swiftly_vm::intro_plans(
        Arc::new(transport.clone()),
        host,
        account,
        item_id,
        flavour,
        hardware_av1,
        max_bitrate,
    )
    .await
    .map_err(CoreError::from)?
    .into_iter()
    .map(|i| IntroClip {
        item_id: i.item_id,
        plan: plan_ready(&i.plan),
    })
    .collect())
}

/// Whether a start asks for intros at all.
#[uniffi::export]
pub fn asks_for_intros(start_at: f64, on_device: bool, shared: bool) -> bool {
    swiftly_vm::asks_for_intros(start_at, on_device, shared)
}

/// How long the shell waits for the intros before it opens the film without them.
#[uniffi::export]
pub fn intro_wait_seconds() -> f64 {
    swiftly_vm::INTRO_WAIT_SECONDS
}

/// Gives up an intro that stands still. The clock is any steady one, in seconds.
#[derive(uniffi::Object)]
pub struct IntroPatience(Mutex<swiftly_vm::IntroPatience>);

#[uniffi::export]
impl IntroPatience {
    #[uniffi::constructor]
    pub fn new(now: f64) -> Self {
        Self(Mutex::new(swiftly_vm::IntroPatience::new(now)))
    }

    /// `held`: the viewer or the app paused it, so standing still is no fault.
    pub fn is_over(&self, position: f64, now: f64, held: bool) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_over(position, now, held)
    }
}
