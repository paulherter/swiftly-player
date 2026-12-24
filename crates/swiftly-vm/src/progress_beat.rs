//! The heartbeat of the progress reports: wall-clock spacing instead of a count of ticks.
//!
//! The tick rules (`swiftly_rules::playback_tick`) report after twenty half-second ticks. When the host's tick loop
//! runs late (a busy main thread, a throttled timer), twenty ticks take far longer than ten seconds and the server
//! falls behind: after a crash it holds an old minute. The beat measures real seconds, so a late tick still reports
//! as soon as ten seconds have passed since the last report that went out, and a lost tick costs at most one tick.
//!
//! One state machine, driven by `now` only (seconds on any consistent clock), no I/O.

use swiftly_rules::playback_tick::{PAUSED_HEARTBEAT, REPORT_SPACING, Snapshot, WorkItem};

/// The first progress report follows the start report after this long (seconds), so a server (and every other
/// device watching) sees a real position about two seconds into the film instead of 0 s until the first full
/// spacing has passed.
pub const FIRST_REPORT_SPACING: f64 = 2.0;

/// Where the schedule stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProgressBeat {
    /// No start report went out yet (or the title was replaced): nothing is due.
    Idle,
    /// The start report went out at `last`; the first progress report is due after [`FIRST_REPORT_SPACING`].
    Early {
        /// When the start report was handed to the reporter.
        last: f64,
    },
    /// The server heard from the player at `last`.
    Running {
        /// When the newest start or progress report was handed to the reporter.
        last: f64,
    },
}

impl ProgressBeat {
    /// The start report went out (or an episode switch carried it on).
    pub fn started(&mut self, now: f64) {
        *self = Self::Early { last: now };
    }

    /// Any progress report went out (the ten second one, a pause, a seek, the background report).
    pub fn reported(&mut self, now: f64) {
        if matches!(self, Self::Running { .. } | Self::Early { .. }) {
            *self = Self::Running { last: now };
        }
    }

    /// The title ended or was replaced.
    pub fn stopped(&mut self) {
        *self = Self::Idle;
    }

    /// Ten seconds of wall time passed since the last report: one is due now. A clock that went backwards never
    /// makes one due.
    #[cfg(test)]
    #[must_use]
    pub fn due(&self, now: f64) -> bool {
        self.due_after(now, REPORT_SPACING)
    }

    fn due_after(&self, now: f64, spacing: f64) -> bool {
        match self {
            Self::Idle => false,
            Self::Early { last } | Self::Running { last } => now - last >= spacing,
        }
    }

    /// One tick: does a progress report go out now? This is the **only** place that decides it.
    ///
    /// The tick rules keep their own count of twenty half-second ticks (`since_message`). That count and this beat
    /// ran side by side: with ticks of 0.6 s the beat reported at 10.2 s, the count at 12 s, and the server got two
    /// reports 1.8 s apart. The count is held at zero here, so what remains of the rules' report is the one they ask
    /// for outright (the tracks went out after an episode switch: the next report carries them at once). Everything
    /// regular comes from the wall clock, and only while a picture shows (a title that has no first frame yet, such as
    /// the one an episode switch has just started, reports no position).
    #[must_use]
    pub fn progress_due(&self, job: &WorkItem, snap: &mut Snapshot, now: f64) -> bool {
        snap.since_message = 0.0;
        if job.start_report {
            return false;
        }
        job.progress_report
            || (snap.start_reported
                && snap.first_image_present
                && snap.duration > 0.0
                && self.due_after(
                    now,
                    if snap.running {
                        // The first one comes early; a paused title keeps its long heartbeat (the pause itself
                        // reports at once).
                        if matches!(self, Self::Early { .. }) {
                            FIRST_REPORT_SPACING
                        } else {
                            REPORT_SPACING
                        }
                    } else {
                        PAUSED_HEARTBEAT
                    },
                ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_due_before_the_start_report() {
        assert!(!ProgressBeat::Idle.due(1e9));
    }

    #[test]
    fn due_after_ten_seconds_and_reset_by_any_report() {
        let mut b = ProgressBeat::Idle;
        b.started(100.0);
        b.reported(100.0);
        assert!(!b.due(109.9));
        assert!(b.due(110.0));
        b.reported(104.0);
        assert!(!b.due(110.0));
        assert!(b.due(114.0));
    }

    fn shown() -> Snapshot {
        Snapshot {
            first_image_present: true,
            start_reported: true,
            duration: 3600.0,
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_tick_count_never_reports_on_its_own_and_the_beat_decides() {
        let mut b = ProgressBeat::Idle;
        b.started(0.0);
        let job = WorkItem::default();
        let mut snap = shown();
        // Ticks of 0.6 s: due at 10.2 s, not again at 12 s (twenty counted ticks).
        let mut at = Vec::new();
        let mut t = 0.0;
        while t < 40.0 {
            t += 0.6;
            // The rules count half seconds; the count must not matter.
            snap.since_message += 0.5;
            if b.progress_due(&job, &mut snap, t) {
                b.reported(t);
                at.push(t);
            }
        }
        assert!(at.windows(2).all(|w| w[1] - w[0] >= 10.0), "{at:?}");
        // The first report is early (2.4 s), then every ten seconds or a little more.
        assert_eq!(at.len(), 4, "{at:?}");
    }

    /// The engine showed position 0 s 15 s into a film and 20 s at 35 s: the first progress report came a full ten
    /// seconds after the start report. Now it follows about two seconds after, then the normal spacing resumes.
    #[test]
    fn the_first_progress_report_follows_the_start_report_after_two_seconds() {
        let mut b = ProgressBeat::Idle;
        b.started(100.0);
        let job = WorkItem::default();
        let mut snap = shown();
        assert!(!b.progress_due(&job, &mut snap, 101.9));
        assert!(b.progress_due(&job, &mut snap, 102.0));
        b.reported(102.0);
        assert!(!b.progress_due(&job, &mut snap, 111.9));
        assert!(b.progress_due(&job, &mut snap, 112.0));
        // Paused from the start: no early report, the long heartbeat applies.
        let mut c = ProgressBeat::Idle;
        c.started(0.0);
        snap.running = false;
        assert!(!c.progress_due(&job, &mut snap, 5.0));
    }

    #[test]
    fn a_report_the_rules_ask_for_outright_still_goes_out() {
        let b = ProgressBeat::Idle;
        let job = WorkItem {
            progress_report: true,
            ..WorkItem::default()
        };
        assert!(b.progress_due(&job, &mut shown(), 1.0));
    }

    #[test]
    fn no_beat_report_before_the_first_picture_of_a_switched_title() {
        let mut b = ProgressBeat::Idle;
        b.started(100.0);
        let mut snap = Snapshot {
            first_image_present: false,
            start_reported: true,
            ..Snapshot::default()
        };
        assert!(!b.progress_due(&WorkItem::default(), &mut snap, 500.0));
        snap.first_image_present = true;
        snap.duration = 3600.0;
        assert!(b.progress_due(&WorkItem::default(), &mut snap, 500.0));
    }

    #[test]
    fn a_backwards_clock_is_never_due_and_stopped_is_idle() {
        let mut b = ProgressBeat::Idle;
        b.started(100.0);
        assert!(!b.due(50.0));
        b.stopped();
        assert!(!b.due(1e9));
        b.reported(5.0);
        assert_eq!(b, ProgressBeat::Idle);
    }

    /// u9a-3: ten minutes paused. The host asks the core how long to wait after every tick; the title must not be
    /// polled every 250 ms and the server hears at most one report (the pause itself goes out from the state change,
    /// not from here).
    #[test]
    fn paused_for_minutes_means_no_fast_ticks_and_at_most_one_report() {
        use swiftly_rules::playback_tick::{self, Reading};
        let mut b = ProgressBeat::Idle;
        b.started(0.0);
        let mut snap = shown();
        snap.tracks_set = true;
        let paused = Reading {
            duration: 3600.0,
            position: 100.0,
            good_point: 100.0,
            shows_image: true,
            seeks_to_start: false,
            running: false,
            has_audio_tracks: true,
        };
        let (mut t, mut ticks, mut reports) = (1000.0_f64, 0, 0);
        let end = t + 600.0;
        let mut shortest = f64::MAX;
        while t < end {
            let job = playback_tick::compute(&mut snap, &paused, false, false, t, t);
            if b.progress_due(&job, &mut snap, t) {
                b.reported(t);
                reports += 1;
            }
            ticks += 1;
            let wait = playback_tick::tick_after(&snap, t).as_secs_f64();
            shortest = shortest.min(wait);
            t += wait;
        }
        assert!(
            shortest >= 1.0,
            "a paused title is polled every {shortest} s"
        );
        assert!(ticks <= 600, "{ticks} ticks in ten paused minutes");
        assert!(
            reports <= 1,
            "{reports} progress reports in ten paused minutes"
        );
        assert!(
            playback_tick::is_idle(&snap, t),
            "ten paused minutes are idle"
        );
    }

    /// u9a-3: the paused keep-alive. The pause itself is reported from the state change (`reported` at the pause);
    /// after `PAUSED_HEARTBEAT` seconds one more report is due, and again after the next `PAUSED_HEARTBEAT`.
    /// Fake clock: `now` is passed in, nothing sleeps.
    #[test]
    fn a_held_pause_is_due_again_exactly_every_paused_heartbeat() {
        use swiftly_rules::playback_tick::{self, Reading};
        let mut b = ProgressBeat::Idle;
        b.started(0.0);
        let mut snap = shown();
        snap.tracks_set = true;
        let paused = Reading {
            duration: 3600.0,
            position: 100.0,
            good_point: 100.0,
            shows_image: true,
            seeks_to_start: false,
            running: false,
            has_audio_tracks: true,
        };
        let pause_at = 1000.0_f64;
        b.reported(pause_at);
        let mut due_at = Vec::new();
        let mut t = pause_at;
        while t < pause_at + 2.0 * PAUSED_HEARTBEAT + 5.0 {
            t += 1.0;
            let job = playback_tick::compute(&mut snap, &paused, false, false, t, t);
            if b.progress_due(&job, &mut snap, t) {
                b.reported(t);
                due_at.push(t - pause_at);
            }
        }
        assert_eq!(
            due_at,
            vec![PAUSED_HEARTBEAT, 2.0 * PAUSED_HEARTBEAT],
            "keep-alives at 900 s and 1800 s of pause, none before"
        );
        // 899 s after a report nothing is due, 900 s after it is.
        let mut c = ProgressBeat::Idle;
        c.started(0.0);
        c.reported(pause_at);
        let mut snap = Snapshot {
            running: false,
            ..shown()
        };
        assert!(!c.progress_due(&WorkItem::default(), &mut snap, pause_at + 899.0));
        assert!(c.progress_due(&WorkItem::default(), &mut snap, pause_at + 900.0));
    }
}
