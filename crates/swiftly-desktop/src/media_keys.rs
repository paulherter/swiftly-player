//! Media keys and the system media controls (the volume flyout and lock screen on Windows: SMTC; the desktop media
//! widgets on Linux: MPRIS). The app talks to a thin trait; the player state feeds it through [`MediaSync`], which only
//! calls the system when something changed. Real back ends live behind Cargo features (`system-media`), the in-memory
//! [`MemoryMedia`] serves tests.

use swiftly_vm::PlayerIntent;

/// What the system shows as the playback state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    /// Nothing plays.
    Stopped,
    /// A title is loaded and paused.
    Paused,
    /// A title plays.
    Playing,
}

/// The title card the system shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Metadata {
    /// The id of the title; it names the track on the system's media bus (MPRIS `mpris:trackid`).
    pub item_id: String,
    /// The title's name; an episode's own name (`MPMediaItemPropertyTitle`).
    pub title: String,
    /// The series of an episode (`MPMediaItemPropertyAlbumTitle`).
    pub album: Option<String>,
    /// The episode code of an episode, "S1 · F3" (`MPMediaItemPropertyArtist`).
    pub artist: Option<String>,
    /// Length in seconds, when known.
    pub duration_s: Option<f64>,
    /// The poster as a `file://` address (the system reads it itself); `None` until it is on disk.
    pub cover_url: Option<String>,
}

/// The D-Bus object path of a title's track (MPRIS `mpris:trackid`): `/de/paulherter/swiftly/track/<id>`, every byte that
/// is not an ASCII letter or digit written as `_` and two hex digits, so any server id gives a valid, unique path.
pub fn track_path(item_id: &str) -> String {
    let mut path = String::from("/de/paulherter/swiftly/track/");
    if item_id.is_empty() {
        path.push_str("unknown");
    }
    for b in item_id.bytes() {
        if b.is_ascii_alphanumeric() {
            path.push(char::from(b));
        } else {
            path.push_str(&format!("_{b:02x}"));
        }
    }
    path
}

/// A button on a keyboard, headset or the system flyout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaEvent {
    /// Play (only).
    Play,
    /// Pause (only).
    Pause,
    /// The combined play/pause key.
    Toggle,
    /// Next track: skip forward.
    Next,
    /// Previous track. The player has no "previous episode" (the Mac sets `previousTrackCommand` off), so it is dropped.
    Previous,
    /// Skip by the player's jump distance: `true` forward, `false` back.
    Skip(bool),
    /// The system asks to jump by this many seconds from where the player is (MPRIS `Seek(offset)`): `true` forward.
    SeekBy(bool, f64),
    /// Stop.
    Stop,
    /// The system asks for this position (seconds).
    SeekTo(f64),
    /// The system asks for this playback rate (1.0 is normal speed).
    SetRate(f64),
}

/// The system media controls, as the app needs them.
pub trait SystemMedia {
    /// The title card.
    fn set_metadata(&mut self, meta: &Metadata);
    /// The state and the position (seconds) the system shows and extrapolates from.
    fn set_playback(&mut self, state: PlaybackState, position_s: f64);
    /// The playback speed (1.0 is normal): MPRIS `Rate`, SMTC `PlaybackRate`.
    fn set_rate(&mut self, rate: f64);
    /// Whether a position the system was told goes stale while playing: MPRIS answers `Position` with the last value
    /// it got (clients such as `playerctl` and the desktop widgets read it on demand), so it must be sent again as the
    /// film plays; SMTC and the Mac's now-playing extrapolate from position and rate themselves.
    fn position_goes_stale(&self) -> bool {
        false
    }
    /// Which of the system's "next" and "previous" buttons work (MPRIS `CanGoNext`/`CanGoPrevious`, SMTC
    /// `IsNextEnabled`/`IsPreviousEnabled`), like the Mac's `nextTrackCommand.isEnabled`.
    fn set_navigation(&mut self, next: bool, previous: bool);
    /// Nothing plays any more: the card goes away.
    fn clear(&mut self);
    /// The button presses since the last call.
    fn poll_events(&mut self) -> Vec<MediaEvent>;
}

/// What the player shows right now.
#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    /// The card.
    pub meta: Metadata,
    /// Playing or paused.
    pub playing: bool,
    /// Position in seconds.
    pub position_s: f64,
    /// The playback speed (1.0 is normal): the system extrapolates the position with it between updates.
    pub rate: f64,
    /// A next episode is queued (the system's "next" button works only then, like `nextTrackCommand.isEnabled` on the Mac).
    pub has_next: bool,
}

/// Feeds a [`SystemMedia`] from the player state and turns its button presses into player keys.
pub struct MediaSync<M: SystemMedia> {
    media: M,
    shown: Option<(Metadata, PlaybackState)>,
    has_next: bool,
    /// Position and rate the system was last told and when (player clock, ms): the system extrapolates between updates.
    told: Option<(f64, f64)>,
    told_rate: Option<f64>,
    /// The "next" button state the system was last told.
    told_next: Option<bool>,
    /// Where the player was at the last update (a relative seek from the system starts here).
    position_s: f64,
    /// How long the film is, when known (a relative seek stops at the end).
    duration_s: Option<f64>,
    /// Presses of the play key that came one way and may still come the other way.
    once: OncePerPress,
}

/// The play key of a keyboard can reach the app twice: as a key of the window and through the system's media controls (Windows
/// does both while the window is in front). The two would take each other back and the press would seem lost.
#[derive(Debug, Default)]
struct OncePerPress {
    /// The way of the presses nobody has seen the double of (all from one way) and when they came (ms).
    waiting: Vec<(Way, f64)>,
}

/// How a press of the play key came.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Window,
    System,
}

/// So long (ms) the double of a press may take.
const DOUBLE_MS: f64 = 400.0;

impl OncePerPress {
    /// Whether this press is a new one, not the double of one that came the other way.
    fn is_new(&mut self, way: Way, now: f64) -> bool {
        self.waiting.retain(|(_, at)| now - at < DOUBLE_MS);
        if let Some(i) = self.waiting.iter().position(|(w, _)| *w != way) {
            self.waiting.remove(i);
            return false;
        }
        self.waiting.push((way, now));
        true
    }
}

/// What the system shows for the player's phase: `Some(true)` playing, `Some(false)` paused, `None` no card. The end of a
/// film keeps the player open (controls come back), so it is "Paused" at the end position; "Stopped" and the cleared card
/// come only when the player closes, which the sync sees as no player at all.
pub fn playing_in(phase: swiftly_vm::Phase) -> Option<bool> {
    use swiftly_vm::Phase;
    match phase {
        Phase::Playing => Some(true),
        Phase::Paused | Phase::Ended => Some(false),
        // A stalled stream still means to play; the system shows it as playing until it resumes.
        Phase::Waiting(_) => Some(true),
        // Before the first picture there is nothing to control; after a failure the card goes.
        Phase::Loading | Phase::Failed => None,
    }
}

/// A drift (s) between where the system thinks we are and where we are, past which the position is sent again.
const DRIFT_S: f64 = 2.0;

/// How often (ms) the position is sent again while playing, for a back end whose `Position` goes stale.
const REFRESH_MS: f64 = 1000.0;

impl<M: SystemMedia> MediaSync<M> {
    /// Wraps a back end.
    pub fn new(media: M) -> MediaSync<M> {
        MediaSync {
            media,
            shown: None,
            has_next: false,
            told: None,
            told_rate: None,
            told_next: None,
            position_s: 0.0,
            duration_s: None,
            once: OncePerPress::default(),
        }
    }

    /// The play key was pressed in the window; `false` when the system has already told this press.
    pub fn window_key(&mut self, now: f64) -> bool {
        self.once.is_new(Way::Window, now)
    }

    /// The back end (tests).
    pub fn media(&self) -> &M {
        &self.media
    }

    /// Call once per frame with the player state (`None`: no player open) and the clock in ms.
    pub fn update(&mut self, now: Option<&NowPlaying>, clock_ms: f64) {
        let Some(n) = now else {
            if self.shown.take().is_some() {
                self.media.clear();
                self.told = None;
                self.told_rate = None;
                self.told_next = None;
            }
            return;
        };
        self.has_next = n.has_next;
        self.position_s = n.position_s;
        self.duration_s = n.meta.duration_s;
        // "Next" works only with a queued next episode; there is no "previous" (the Mac's remote command centre has none).
        if self.told_next != Some(n.has_next) {
            self.media.set_navigation(n.has_next, false);
            self.told_next = Some(n.has_next);
        }
        let state = if n.playing {
            PlaybackState::Playing
        } else {
            PlaybackState::Paused
        };
        let changed_card = self.shown.as_ref().is_none_or(|(m, _)| *m != n.meta);
        let changed_state = self.shown.as_ref().is_none_or(|(_, s)| *s != state);
        if changed_card {
            self.media.set_metadata(&n.meta);
        }
        // Only a sane speed is told; anything else stands for normal speed.
        let rate = if n.rate.is_finite() && n.rate > 0.0 {
            n.rate
        } else {
            1.0
        };
        let changed_rate = self.told_rate != Some(rate);
        if changed_rate {
            self.media.set_rate(rate);
        }
        let told_rate = self.told_rate.unwrap_or(rate);
        let drifted = self.told.is_none_or(|(pos, at)| {
            let expected = if state == PlaybackState::Playing {
                pos + (clock_ms - at) / 1000.0 * told_rate
            } else {
                pos
            };
            (expected - n.position_s).abs() > DRIFT_S
        });
        // A back end that does not extrapolate gets the position again every second while playing.
        let stale = state == PlaybackState::Playing
            && self.media.position_goes_stale()
            && self.told.is_some_and(|(_, at)| clock_ms - at >= REFRESH_MS);
        // A new speed re-anchors the position: the system extrapolates from the last one it got.
        if changed_card || changed_state || changed_rate || drifted || stale {
            self.media.set_playback(state, n.position_s);
            self.told = Some((n.position_s, clock_ms));
        }
        self.told_rate = Some(rate);
        self.shown = Some((n.meta.clone(), state));
    }

    /// The pressed buttons as player intents (the player only knows a play/pause toggle, so a Play while playing and a
    /// Pause while paused are dropped). `now` is the clock in ms.
    pub fn intents(&mut self, now: f64) -> Vec<PlayerIntent> {
        let mut playing = self
            .shown
            .as_ref()
            .is_some_and(|(_, s)| *s == PlaybackState::Playing);
        let has_next = self.has_next;
        let (from, end) = (self.position_s, self.duration_s);
        let once = &mut self.once;
        self.media
            .poll_events()
            .into_iter()
            .filter(|e| {
                !matches!(e, MediaEvent::Play | MediaEvent::Pause | MediaEvent::Toggle)
                    || once.is_new(Way::System, now)
            })
            .filter_map(|e| match e {
                // The offset the system asked for, not the player's own jump distance.
                MediaEvent::SeekBy(forward, secs) if secs.is_finite() && secs > 0.0 => {
                    let to = if forward { from + secs } else { from - secs };
                    let to = end.map_or(to, |d| to.min(d));
                    Some(PlayerIntent::SeekTo(to.max(0.0)))
                }
                e => {
                    let intent = intent_for(e, playing, has_next);
                    // Two presses in one go: the second one meets what the first one asked for.
                    playing ^= matches!(intent, Some(PlayerIntent::TogglePlay));
                    intent
                }
            })
            .collect()
    }
}

/// The player intent a media event stands for. `playing` is the state the player is in now, `has_next` whether a next
/// episode is queued.
pub fn intent_for(e: MediaEvent, playing: bool, has_next: bool) -> Option<PlayerIntent> {
    match e {
        MediaEvent::Toggle => Some(PlayerIntent::TogglePlay),
        MediaEvent::Play if !playing => Some(PlayerIntent::TogglePlay),
        MediaEvent::Pause if playing => Some(PlayerIntent::TogglePlay),
        // Stop ends the playback (the player closes and reports the stop); the card then goes and the system shows
        // "Stopped" (MPRIS `PlaybackStatus`, SMTC `Stopped`), not a paused title.
        MediaEvent::Stop => Some(PlayerIntent::Close),
        MediaEvent::Next if has_next => Some(PlayerIntent::NextEpisode),
        MediaEvent::Skip(true) => Some(PlayerIntent::Forward),
        MediaEvent::Skip(false) => Some(PlayerIntent::Back),
        MediaEvent::SeekTo(s) if s.is_finite() && s >= 0.0 => Some(PlayerIntent::SeekTo(s)),
        // The player offers a few fixed speeds: the system's request lands on the nearest one.
        MediaEvent::SetRate(r) if r.is_finite() && r > 0.0 => {
            Some(PlayerIntent::Tempo(nearest_tempo(r)))
        }
        _ => None,
    }
}

/// The speed the player offers that is closest to `rate`.
pub fn nearest_tempo(rate: f64) -> f32 {
    let mut best = crate::player_screen::TEMPOS[0];
    for t in crate::player_screen::TEMPOS {
        if (f64::from(t) - rate).abs() < (f64::from(best) - rate).abs() {
            best = t;
        }
    }
    best
}

/// The slowest and fastest speed the player offers.
pub fn tempo_range() -> (f64, f64) {
    let t = crate::player_screen::TEMPOS;
    let lo = t.iter().copied().fold(f32::MAX, f32::min);
    let hi = t.iter().copied().fold(f32::MIN, f32::max);
    (f64::from(lo), f64::from(hi))
}

/// A `file://` address of a local path (the system's media widgets read the poster themselves). Windows paths become
/// `file:///C:/…`; everything outside letters, digits and `-._~/:` is percent-encoded.
pub fn file_url(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if text.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

enum PosterState {
    Idle,
    Loading,
    Ready(String),
    Failed,
}

/// The poster of the playing title as a file on disk: fetched once on a worker thread (`source` blocks), written next
/// to the caches, then handed out as a `file://` address. One enum, `Idle → Loading → Ready | Failed`.
pub struct Poster {
    source: crate::player_card::StillSource,
    dir: std::path::PathBuf,
    name: String,
    state: std::sync::Arc<std::sync::Mutex<PosterState>>,
}

impl Poster {
    /// For a source; nothing is fetched before the first [`url`](Self::url). `name` is the file name (one per title).
    pub fn new(
        source: crate::player_card::StillSource,
        dir: std::path::PathBuf,
        name: &str,
    ) -> Poster {
        Poster {
            source,
            dir,
            name: name.to_owned(),
            state: std::sync::Arc::new(std::sync::Mutex::new(PosterState::Idle)),
        }
    }

    /// The address once the file is on disk; starts the fetch on the first call.
    pub fn url(&self) -> Option<String> {
        let mut g = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &*g {
            PosterState::Ready(u) => return Some(u.clone()),
            PosterState::Loading | PosterState::Failed => return None,
            PosterState::Idle => *g = PosterState::Loading,
        }
        drop(g);
        let (state, source, dir, name) = (
            std::sync::Arc::clone(&self.state),
            std::sync::Arc::clone(&self.source),
            self.dir.clone(),
            self.name.clone(),
        );
        std::thread::spawn(move || {
            let done = source()
                .filter(|b| !b.is_empty())
                .and_then(|bytes| {
                    // Only the poster of the playing title stays on disk.
                    if let Ok(old) = std::fs::read_dir(&dir) {
                        for e in old
                            .flatten()
                            .filter(|e| e.file_name().to_string_lossy().starts_with("nowplaying-"))
                        {
                            let _ = std::fs::remove_file(e.path());
                        }
                    }
                    std::fs::create_dir_all(&dir).ok()?;
                    let path = dir.join(&name);
                    swiftly_atomic::write(&path, &bytes).ok()?;
                    Some(file_url(&path))
                })
                .map_or(PosterState::Failed, PosterState::Ready);
            *state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = done;
        });
        None
    }
}

/// A back end in memory: records what the app set, and lets a test press buttons.
#[derive(Debug, Default)]
pub struct MemoryMedia {
    /// The card now shown.
    pub metadata: Option<Metadata>,
    /// The last state and position set.
    pub playback: Option<(PlaybackState, f64)>,
    /// The last (next, previous) buttons set.
    pub navigation: Option<(bool, bool)>,
    /// The last rate set and how many times it was set.
    pub rate: Option<(f64, u32)>,
    /// Whether this back end lets the position go stale (see [`SystemMedia::position_goes_stale`]).
    pub stale_position: bool,
    /// How many times each setter was called: metadata, playback, clear.
    pub calls: (u32, u32, u32),
    queued: Vec<MediaEvent>,
}

impl MemoryMedia {
    /// A button press to be returned by the next `poll_events`.
    pub fn press(&mut self, e: MediaEvent) {
        self.queued.push(e);
    }
}

impl SystemMedia for MemoryMedia {
    fn set_metadata(&mut self, meta: &Metadata) {
        self.metadata = Some(meta.clone());
        self.calls.0 += 1;
    }
    fn set_playback(&mut self, state: PlaybackState, position_s: f64) {
        self.playback = Some((state, position_s));
        self.calls.1 += 1;
    }
    fn set_rate(&mut self, rate: f64) {
        self.rate = Some((rate, self.rate.map_or(0, |(_, n)| n) + 1));
    }
    fn position_goes_stale(&self) -> bool {
        self.stale_position
    }
    fn set_navigation(&mut self, next: bool, previous: bool) {
        self.navigation = Some((next, previous));
    }
    fn clear(&mut self) {
        self.navigation = None;
        self.metadata = None;
        self.playback = None;
        self.rate = None;
        self.calls.2 += 1;
    }
    fn poll_events(&mut self) -> Vec<MediaEvent> {
        std::mem::take(&mut self.queued)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(playing: bool, pos: f64) -> NowPlaying {
        NowPlaying {
            meta: Metadata {
                item_id: "e1".into(),
                title: "Pilot".into(),
                album: Some("The Lighthouse".into()),
                artist: Some("S1 · F1".into()),
                duration_s: Some(2600.0),
                cover_url: None,
            },
            playing,
            position_s: pos,
            rate: 1.0,
            has_next: false,
        }
    }

    fn at_rate(playing: bool, pos: f64, rate: f64) -> NowPlaying {
        NowPlaying {
            rate,
            ..now(playing, pos)
        }
    }

    #[test]
    fn a_track_gets_a_real_object_path() {
        assert_eq!(track_path("ab12"), "/de/paulherter/swiftly/track/ab12");
        assert_eq!(
            track_path("a-b/ü"),
            "/de/paulherter/swiftly/track/a_2db_2f_c3_bc"
        );
        assert_eq!(track_path(""), "/de/paulherter/swiftly/track/unknown");
        assert_ne!(track_path("x"), "/");
    }

    #[test]
    fn a_film_after_an_episode_sends_a_whole_new_card_and_a_stop_clears_it() {
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 0.0)), 0.0);
        let film = NowPlaying {
            meta: Metadata {
                item_id: "m1".into(),
                title: "Der Film".into(),
                album: None,
                artist: None,
                duration_s: Some(5400.0),
                cover_url: Some("file:///tmp/nowplaying-film.img".into()),
            },
            ..now(true, 0.0)
        };
        s.update(Some(&film), 5000.0);
        // No field of the episode's card is carried along, and the cover travels with the card.
        assert_eq!(s.media().metadata.as_ref(), Some(&film.meta));
        assert_eq!(s.media().calls.0, 2);
        s.update(None, 6000.0);
        assert_eq!(s.media().metadata, None);
        assert_eq!(s.media().calls.2, 1);
    }

    #[test]
    fn an_ended_film_stays_paused_at_its_end_until_the_player_closes() {
        use swiftly_vm::Phase;
        assert_eq!(playing_in(Phase::Playing), Some(true));
        assert_eq!(playing_in(Phase::Paused), Some(false));
        assert_eq!(playing_in(Phase::Ended), Some(false));
        assert_eq!(playing_in(Phase::Loading), None);
        assert_eq!(playing_in(Phase::Failed), None);
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 2590.0)), 0.0);
        // The film ends: Paused at the end position, the card stays (no clear).
        s.update(Some(&now(false, 2600.0)), 10_000.0);
        assert_eq!(s.media().playback, Some((PlaybackState::Paused, 2600.0)));
        assert!(s.media().metadata.is_some());
        assert_eq!(s.media().calls.2, 0, "the end does not clear the card");
        // Seconds later with the controls still up: nothing more is said.
        s.update(Some(&now(false, 2600.0)), 20_000.0);
        assert_eq!(s.media().calls, (1, 2, 0));
        // Closing the player is the Stop: the card is cleared, once.
        s.update(None, 30_000.0);
        assert_eq!(s.media().metadata, None);
        assert_eq!(s.media().calls.2, 1);
    }

    #[test]
    fn the_reported_rate_follows_the_player_speed() {
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 0.0)), 0.0);
        assert_eq!(s.media().rate, Some((1.0, 1)));
        // The same speed is not told again.
        s.update(Some(&now(true, 1.0)), 1000.0);
        assert_eq!(s.media().rate, Some((1.0, 1)));
        // The player goes to 1.5x: the system hears it, and the position is anchored again.
        let before = s.media().calls.1;
        s.update(Some(&at_rate(true, 2.0, 1.5)), 2000.0);
        assert_eq!(s.media().rate, Some((1.5, 2)));
        assert_eq!(s.media().calls.1, before + 1);
        // At 1.5x the position moves 1.5 s per second: no drift, no new position.
        s.update(Some(&at_rate(true, 3.5, 1.5)), 3000.0);
        assert_eq!(s.media().calls.1, before + 1);
        // 2x, then back to normal, and a broken value counts as normal.
        s.update(Some(&at_rate(true, 5.0, 2.0)), 4000.0);
        assert_eq!(s.media().rate, Some((2.0, 3)));
        s.update(Some(&at_rate(true, 9.0, f64::NAN)), 6000.0);
        assert_eq!(s.media().rate, Some((1.0, 4)));
        // Closing the player clears the card and the rate.
        s.update(None, 7000.0);
        assert_eq!(s.media().rate, None);
    }

    #[test]
    fn a_rate_request_from_the_system_lands_on_a_speed_the_player_offers() {
        assert_eq!(tempo_range(), (0.75, 2.0));
        assert_eq!(nearest_tempo(1.3), 1.25);
        assert_eq!(nearest_tempo(0.1), 0.75);
        assert_eq!(nearest_tempo(8.0), 2.0);
        assert_eq!(
            intent_for(MediaEvent::SetRate(1.5), true, false),
            Some(PlayerIntent::Tempo(1.5))
        );
        assert_eq!(intent_for(MediaEvent::SetRate(0.0), true, false), None);
        assert_eq!(
            intent_for(MediaEvent::SetRate(f64::NAN), false, false),
            None
        );
    }

    #[test]
    fn the_system_is_told_only_what_changed() {
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 0.0)), 0.0);
        assert_eq!(s.media().calls, (1, 1, 0));
        // One second of normal play: nothing new to say.
        s.update(Some(&now(true, 1.0)), 1000.0);
        s.update(Some(&now(true, 2.0)), 2000.0);
        assert_eq!(s.media().calls, (1, 1, 0));
        // Pause: the state changes.
        s.update(Some(&now(false, 2.0)), 2100.0);
        assert_eq!(s.media().playback, Some((PlaybackState::Paused, 2.0)));
        assert_eq!(s.media().calls, (1, 2, 0));
        // A seek jumps the position.
        s.update(Some(&now(false, 600.0)), 2200.0);
        assert_eq!(s.media().calls, (1, 3, 0));
        // Closing the player clears the card, once.
        s.update(None, 2300.0);
        s.update(None, 2400.0);
        assert_eq!(s.media().calls, (1, 3, 1));
        assert_eq!(s.media().metadata, None);
    }

    #[test]
    fn a_position_that_goes_stale_is_sent_again_every_second_of_play() {
        // MPRIS answers `Position` with the last value it got (measured: 0 at 15 s into a film).
        let mut s = MediaSync::new(MemoryMedia {
            stale_position: true,
            ..MemoryMedia::default()
        });
        s.update(Some(&now(true, 0.0)), 0.0);
        assert_eq!(s.media().calls, (1, 1, 0));
        s.update(Some(&now(true, 0.5)), 500.0);
        assert_eq!(s.media().calls, (1, 1, 0));
        s.update(Some(&now(true, 1.0)), 1000.0);
        assert_eq!(s.media().playback, Some((PlaybackState::Playing, 1.0)));
        s.update(Some(&now(true, 2.0)), 2000.0);
        assert_eq!(s.media().playback, Some((PlaybackState::Playing, 2.0)));
        assert_eq!(s.media().calls, (1, 3, 0));
        // Paused: the position stands still, nothing to send.
        s.update(Some(&now(false, 2.0)), 2100.0);
        s.update(Some(&now(false, 2.0)), 5000.0);
        assert_eq!(s.media().calls, (1, 4, 0));
    }

    #[test]
    fn a_relative_seek_from_the_system_keeps_its_offset() {
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 100.0)), 0.0);
        for e in [
            MediaEvent::SeekBy(true, 10.0),
            MediaEvent::SeekBy(false, 400.0),
            MediaEvent::SeekBy(true, 9999.0),
            MediaEvent::SeekBy(true, f64::NAN),
        ] {
            s.media.press(e);
        }
        // Forward 10 s from 100 s; back past the start stops at 0; forward past the end stops at the length.
        assert_eq!(
            s.intents(0.0),
            vec![
                PlayerIntent::SeekTo(110.0),
                PlayerIntent::SeekTo(0.0),
                PlayerIntent::SeekTo(2600.0)
            ]
        );
    }

    /// Windows tells one press of the keyboard's play key twice, in either order, also when it is pressed quickly.
    #[test]
    fn one_press_of_the_play_key_counts_once() {
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 0.0)), 0.0);
        assert!(s.window_key(1000.0));
        s.media.press(MediaEvent::Pause);
        assert!(s.intents(1010.0).is_empty(), "the double");
        s.media.press(MediaEvent::Pause);
        assert_eq!(s.intents(1100.0), vec![PlayerIntent::TogglePlay]);
        assert!(!s.window_key(1105.0), "the double, the other way round");
        // One way alone counts every time.
        assert!(s.window_key(1200.0) && s.window_key(1250.0));
        assert!(s.window_key(2000.0));
        s.media.press(MediaEvent::Pause);
        assert_eq!(s.intents(3000.0), vec![PlayerIntent::TogglePlay]);
        s.media.press(MediaEvent::Pause);
        s.media.press(MediaEvent::Play);
        assert_eq!(s.intents(4000.0).len(), 2, "off and on again");
    }

    #[test]
    fn buttons_become_player_intents() {
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 0.0)), 0.0);
        for e in [
            MediaEvent::Play,
            MediaEvent::Pause,
            MediaEvent::Toggle,
            MediaEvent::Next,
            MediaEvent::Previous,
            MediaEvent::Skip(true),
            MediaEvent::Skip(false),
            MediaEvent::SeekTo(5.0),
            MediaEvent::SeekTo(-1.0),
        ] {
            s.media.press(e);
        }
        // Playing: Play is dropped, Pause toggles; no next episode: Next is dropped; Previous never exists.
        assert_eq!(
            s.intents(0.0),
            vec![
                PlayerIntent::TogglePlay,
                PlayerIntent::TogglePlay,
                PlayerIntent::Forward,
                PlayerIntent::Back,
                PlayerIntent::SeekTo(5.0)
            ]
        );
        assert!(s.intents(0.0).is_empty());
        // With a next episode queued the system's Next works.
        let mut with_next = now(true, 0.0);
        with_next.has_next = true;
        s.update(Some(&with_next), 100.0);
        s.media.press(MediaEvent::Next);
        assert_eq!(s.intents(0.0), vec![PlayerIntent::NextEpisode]);
    }

    #[test]
    fn local_paths_become_file_addresses() {
        assert_eq!(
            file_url(std::path::Path::new("C:\\Users\\Paul Herter\\a.jpg")),
            "file:///C:/Users/Paul%20Herter/a.jpg"
        );
        assert_eq!(
            file_url(std::path::Path::new("/data/app/swiftly/x.jpg")),
            "file:///data/app/swiftly/x.jpg"
        );
    }

    #[test]
    fn the_poster_is_fetched_once_and_written_to_disk() {
        let dir = std::env::temp_dir().join(format!("swiftly-poster-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let c = std::sync::Arc::clone(&calls);
        let source: crate::player_card::StillSource = std::sync::Arc::new(move || {
            c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Some(vec![1, 2, 3])
        });
        let p = Poster::new(source, dir.clone(), "nowplaying-a.jpg");
        let mut url = p.url();
        for _ in 0..200 {
            if url.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            url = p.url();
        }
        assert!(url.is_some_and(|u| u.starts_with("file://") && u.ends_with("nowplaying-a.jpg")));
        assert_eq!(
            std::fs::read(dir.join("nowplaying-a.jpg")).unwrap(),
            vec![1, 2, 3]
        );
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn next_is_enabled_only_with_a_queued_episode_and_previous_never() {
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 1.0)), 0.0);
        assert_eq!(
            s.media().navigation,
            Some((false, false)),
            "a film: no buttons"
        );
        let mut n = now(true, 2.0);
        n.has_next = true;
        s.update(Some(&n), 1000.0);
        assert_eq!(s.media().navigation, Some((true, false)));
        s.update(None, 2000.0);
        assert_eq!(s.media().navigation, None, "cleared with the card");
    }

    #[test]
    fn stop_closes_even_when_the_card_is_gone() {
        // After the end the card is cleared; a Stop that still arrives must close the player.
        let mut s = MediaSync::new(MemoryMedia::default());
        s.update(Some(&now(true, 1.0)), 0.0);
        s.update(None, 100.0);
        s.media.press(MediaEvent::Stop);
        assert_eq!(s.intents(0.0), vec![PlayerIntent::Close]);
    }

    #[test]
    fn intent_for_respects_the_state() {
        assert_eq!(
            intent_for(MediaEvent::Play, false, false),
            Some(PlayerIntent::TogglePlay)
        );
        assert_eq!(intent_for(MediaEvent::Play, true, false), None);
        for playing in [true, false] {
            assert_eq!(
                intent_for(MediaEvent::Stop, playing, false),
                Some(PlayerIntent::Close),
                "Stop closes the player, so the system shows Stopped instead of Paused"
            );
        }
        assert_eq!(intent_for(MediaEvent::Pause, false, false), None);
        assert_eq!(intent_for(MediaEvent::SeekTo(f64::NAN), true, false), None);
    }
}
