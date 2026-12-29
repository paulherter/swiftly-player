//! What Start needs of the core's support records: the first launch, the watched seconds, "Was ist neu" and the gift
//! looks. Windows and Linux sell nothing and ask for nothing, so there is no support card here.
//!
//! Launch time and watched seconds live in the settings file under the core's keys, so they survive a restart.

use std::sync::Arc;
use swiftly_l10n::whats_new::{LAST_SEEN_KEY, WhatsNewDecision, WhatsNewEntry, bundled, decide};
use swiftly_settings::{JsonFileStore, KeyValueStore, StoreError, Value};
use swiftly_support::gift_flow::{
    GiftEval, GiftEvaluation, GiftFlow, WhatsNewDue, evaluate, gift_due,
};
use swiftly_support::look::Look;
use swiftly_support::look_store::LookStore;
use swiftly_support::support::{SupportStore, WatchTimeCounter, WatchTimeFeed};
use swiftly_support::time::{Calendar, Timestamp};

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
    fn is_unreadable(&self, key: &str) -> bool {
        self.0.is_unreadable(key)
    }
}

/// The stored records and the playback counter.
pub struct SupportCard {
    store: SupportStore<Shared>,
    counter: WatchTimeCounter,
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

    /// "Was ist neu" of `version` whenever it is asked for (the row under "Hilfe"), with the gift it can still hand out;
    /// `None`: no entry ships for this version.
    pub fn whats_new(
        &self,
        version: &str,
        now: Timestamp,
    ) -> Option<(WhatsNewEntry, Option<Look>)> {
        let entry = bundled(version)?;
        let looks = LookStore::load(Shared(Arc::clone(&self.settings)));
        let gift = entry
            .gift_look_id()
            .map(Look::with_id)
            .filter(|l| l.is_gift && gift_due(l, looks.state().owned(), now, Calendar::UTC));
        Some((entry, gift))
    }

    /// "Hol ihn dir": the gift is picked up for good the moment it is pressed, and the app turns to the look
    /// (`GiftFlow.grab`, `LookStore.claim`).
    pub fn claim_gift(&self, look: &Look) {
        let mut store = LookStore::load(Shared(Arc::clone(&self.settings)));
        let _ = store.claim(look);
        crate::look_glow::apply(&store);
    }

    /// One observation of the player (call while it is open).
    pub fn feed(&mut self, playing: bool, now: Timestamp) {
        self.counter.playback_progress(playing, now);
        if self.counter.needs_save() {
            let _ = self.store.save(&mut self.counter);
        }
    }

    /// Whether this device has the support.
    #[cfg(feature = "share")]
    pub fn supports(&self) -> bool {
        self.store.status().is_supporter()
    }

    /// Whether the rare support hint is due on Start now (`SupportModel.evaluate`, the rules are the core's
    /// [`SupportPrompt`]). It is noted the moment it appears: closing it needs no answer, the next one is 60 days away.
    #[cfg(feature = "share")]
    pub fn ask_due(&self, now: Timestamp, playing: bool, seconds_since_launch: f64) -> bool {
        use swiftly_support::support::{PromptContext, SupportPlatform, SupportPrompt};
        let mut history = self.store.prompt_history();
        let due = SupportPrompt::decide(
            &PromptContext {
                now,
                status: self.store.status(),
                usage: self.store.usage(),
                history: &history,
                is_playing: playing,
                seconds_since_launch,
                platform: if cfg!(windows) {
                    SupportPlatform::Windows
                } else {
                    SupportPlatform::Linux
                },
            },
            Calendar::UTC,
        )
        .shows_card;
        if due {
            history.record_notice_shown(now);
            let _ = self.store.set_prompt_history(&history);
        }
        due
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

    const NOW: Timestamp = 1_790_000_000.0;

    /// One start of `version` on the settings file of `dir`: the title of the "Was ist neu" sheet that comes up, if any.
    fn started(dir: &std::path::Path, version: &str) -> Option<String> {
        let settings = Arc::new(JsonFileStore::open(dir.join("s.json")).expect("store"));
        let card = SupportCard::new(settings, NOW);
        let (out, entry) = card.gift_evaluate(version, NOW, 3.0, false, &GiftFlow::default());
        match out.outcome {
            swiftly_support::gift_flow::GiftOutcome::WhatsNew { .. } => {
                Some(entry.expect("a sheet has its entry").title.en)
            }
            _ => None,
        }
    }

    fn dir(name: &str) -> crate::testdir::TestDir {
        crate::testdir::TestDir::new(&format!("swiftly-whats-new-{name}"))
    }

    #[test]
    fn an_update_from_1_1_1_shows_the_sheet_once() {
        let dir = dir("update");
        // A fresh install of 1.1.1 stays quiet and notes its version.
        assert_eq!(started(&dir, "1.1.1"), None);
        assert_eq!(
            started(&dir, "1.2.0").as_deref(),
            Some("Live TV and a new design")
        );
        assert_eq!(started(&dir, "1.2.0"), None, "the next start");
        assert_eq!(started(&dir, "1.2.0"), None, "and the one after");
    }

    /// A beta of 1.2.0 without the file noted 1.2.0 as seen: the finished version has nothing to tell there, and a fresh
    /// install neither.
    #[test]
    fn a_beta_of_1_2_0_and_a_fresh_install_show_nothing() {
        let dir_beta = dir("beta");
        assert_eq!(started(&dir_beta, "1.1.1"), None);
        let settings = Arc::new(JsonFileStore::open(dir_beta.join("s.json")).expect("store"));
        settings
            .set(LAST_SEEN_KEY, Value::Str("1.2.0".to_owned()))
            .expect("noted by the beta");
        drop(settings);
        assert_eq!(started(&dir_beta, "1.2.0"), None);
        assert_eq!(started(&dir_beta, "1.2.0"), None);
        let dir_fresh = dir("fresh");
        assert_eq!(started(&dir_fresh, "1.2.0"), None);
        assert_eq!(started(&dir_fresh, "1.2.0"), None);
    }
}
