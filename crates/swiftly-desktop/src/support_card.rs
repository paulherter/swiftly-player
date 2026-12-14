//! The support card at the end of Start (`MacSupportCard`, shown when `SupportModel.cardVisible`): the rules, the stored
//! records and the copy are the core's (`swiftly-support`); this holds the desktop's state around them.
//!
//! Launch time and watched seconds live in the settings file under the core's keys, so they survive a restart.
//! "Unterstützen" opens the supporter web page (no in-app purchase on Windows and Linux), "Nicht jetzt" hides the card
//! once shown, it rests for 60 days (`SupportPromptHistory::record_notice_shown`).

use std::sync::Arc;
use swiftly_l10n::whats_new::{LAST_SEEN_KEY, WhatsNewDecision, WhatsNewEntry, bundled, decide};
use swiftly_settings::{JsonFileStore, KeyValueStore, StoreError, Value};
use swiftly_support::gift_flow::{GiftEval, GiftEvaluation, GiftFlow, WhatsNewDue, evaluate};
use swiftly_support::look::Look;
use swiftly_support::look_store::LookStore;
use swiftly_support::support::{
    PromptContext, SupportPlatform, SupportPrompt, SupportStore, WatchTimeCounter, WatchTimeFeed,
};
use swiftly_support::time::{Calendar, Timestamp};

/// The page "Unterstützen" opens.
pub const SUPPORTER_PAGE: &str = crate::effects::SUPPORT_URL;

/// The settings file as the core's store.
#[derive(Clone)]
pub struct Shared(pub Arc<JsonFileStore>);

impl KeyValueStore for Shared {
    fn get(&self, key: &str) -> Option<Value> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        self.0.set(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.0.remove(key)
    }
    fn keys(&self) -> Vec<String> {
        self.0.keys()
    }
}

/// Where the card stands: the stored records and the playback counter.
pub struct SupportCard {
    store: SupportStore<Shared>,
    counter: WatchTimeCounter,
    /// The clock reading (seconds) the app started at.
    launched: Timestamp,
    /// The settings file, which also holds the version whose "Was ist neu" sheet was seen.
    settings: Arc<JsonFileStore>,
    /// The app ran before this start (a first launch was on record): tells a fresh install from an update.
    used_before: bool,
}

impl SupportCard {
    /// Opens the records and notes this start (the first one is remembered as the first launch).
    pub fn new(settings: Arc<JsonFileStore>, now: Timestamp) -> SupportCard {
        let store = SupportStore::new(Shared(Arc::clone(&settings)));
        let used_before = store.usage().first_launch.is_some();
        let _ = store.record_launch(now);
        let counter = WatchTimeCounter::new(store.usage().watched_seconds);
        SupportCard {
            store,
            counter,
            launched: now,
            settings,
            used_before,
        }
    }

    /// **What comes up a moment after Start** (`GiftFlow.evaluate`): "Was ist neu" once per version after an update, which
    /// carries the gift when the file has one, else the gift offer once in its season. The core decides
    /// (`whats_new::decide`, `gift_flow::evaluate`); this stores what it says: the version as seen, the offer as made.
    /// Returns the evaluation and the entry for `version`.
    pub fn gift_evaluate(
        &self,
        version: &str,
        now: Timestamp,
        seconds_on_home: f64,
        blocked: bool,
        flow: &GiftFlow,
    ) -> (GiftEvaluation, Option<WhatsNewEntry>) {
        let last = match self.settings.get(LAST_SEEN_KEY) {
            Some(Value::Str(v)) => Some(v),
            _ => None,
        };
        let entry = bundled(version);
        let due = match decide(last.as_deref(), self.used_before, version, entry.is_some()) {
            WhatsNewDecision::Show => WhatsNewDue::Show,
            WhatsNewDecision::MarkSeen => WhatsNewDue::MarkSeen,
            WhatsNewDecision::Nothing => WhatsNewDue::Nothing,
        };
        let looks = LookStore::load(Shared(Arc::clone(&self.settings)));
        let input = GiftEval {
            now,
            stage_open: flow.presented(),
            big_ask_shown: flow.big_ask_shown(),
            home_ready: true,
            blocked,
            seconds_on_home,
            whats_new: due,
            whats_new_gift: entry
                .as_ref()
                .and_then(|e| e.gift_look_id())
                .map(Look::with_id)
                .filter(|l| l.is_gift),
            owned: looks.state().owned().clone(),
            offered: looks.offered(),
        };
        let out = evaluate(&input, &Look::ALL, Calendar::UTC);
        if out.mark_seen {
            let _ = self
                .settings
                .set(LAST_SEEN_KEY, Value::Str(version.to_owned()));
        }
        if let Some(look) = &out.mark_offered {
            let _ = looks.mark_offered(look, now, Calendar::UTC);
        }
        (out, entry)
    }

    /// "Hol ihn dir": the gift is picked up for good the moment it is pressed, and the app turns to the look
    /// (`GiftFlow.grab`, `LookStore.claim`).
    pub fn claim_gift(&self, look: &Look) {
        let mut store = LookStore::load(Shared(Arc::clone(&self.settings)));
        let _ = store.claim(look);
        crate::look_glow::apply(&store);
    }

    /// The platform the rules know this build as. The desktop has no support sheet (there is no in-app purchase here,
    /// the card and the settings row open the supporter web page), so it asks like Apple TV: the card, never the sheet.
    /// Rules for a sheet that does not exist would only hide the card after the seventh day.
    fn platform() -> SupportPlatform {
        SupportPlatform::AppleTv
    }

    /// Whether the notice is due now (the core's rule: 14 days after the first launch, then every 60 days; never
    /// while a video plays, never in the first minute, never for supporters).
    pub fn due(&self, playing: bool, now: Timestamp) -> bool {
        let history = self.store.prompt_history();
        let context = PromptContext {
            now,
            status: self.store.status(),
            usage: self.store.usage(),
            history: &history,
            is_playing: playing,
            seconds_since_launch: now - self.launched,
            platform: Self::platform(),
        };
        SupportPrompt::decide(&context, Calendar::UTC).shows_card
    }

    /// The notice appeared: the next one comes 60 days later at the earliest.
    pub fn shown(&self, now: Timestamp) {
        let mut history = self.store.prompt_history();
        history.record_notice_shown(now);
        let _ = self.store.set_prompt_history(&history);
    }

    /// One observation of the player (call while it is open).
    pub fn feed(&mut self, playing: bool, now: Timestamp) {
        self.counter.playback_progress(playing, now);
        if self.counter.needs_save() {
            let _ = self.store.save(&mut self.counter);
        }
    }

    /// The player closed: the time counted so far is stored.
    pub fn stopped(&mut self, now: Timestamp) {
        self.counter.playback_stopped(now);
        let _ = self.store.save(&mut self.counter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_support::time::DAY;

    fn card(dir: &std::path::Path, now: f64) -> SupportCard {
        SupportCard::new(
            Arc::new(JsonFileStore::open(dir.join("s.json")).expect("store")),
            now,
        )
    }

    #[test]
    fn the_notice_waits_for_fourteen_days_and_a_quiet_minute_then_rests_sixty_days() {
        let dir = std::env::temp_dir().join(format!("support-card-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let t0 = 1_800_000_000.0;
        let c = card(&dir, t0);
        assert!(!c.due(false, t0 + 13.0 * DAY));
        // Day 14, quiet: due; not while a video plays.
        assert!(c.due(false, t0 + 14.0 * DAY));
        assert!(!c.due(true, t0 + 14.0 * DAY));
        c.shown(t0 + 14.0 * DAY);
        assert!(!c.due(false, t0 + 15.0 * DAY));
        assert!(c.due(false, t0 + 74.0 * DAY));
        // The record survives a restart; the first launch stays the first.
        let again = card(&dir, t0 + 50.0 * DAY);
        assert!(!again.due(false, t0 + 50.0 * DAY + 120.0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
