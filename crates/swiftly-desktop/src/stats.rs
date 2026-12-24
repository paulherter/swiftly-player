//! Frame statistics for `--stats`: CPU time per frame, the interval between frames while the UI animates, dropped frames.

/// Seconds between two reports.
pub const REPORT_EVERY_MS: f64 = 5000.0;

/// The length of one window: [`REPORT_EVERY_MS`], or `SWIFTLY_STATS_MS` when a finer timeline is wanted.
fn report_every_ms() -> f64 {
    static EVERY: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        std::env::var("SWIFTLY_STATS_MS")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v >= 100.0)
            .unwrap_or(REPORT_EVERY_MS)
    })
}

/// `SWIFTLY_DESKTOP_TRACE=1`: prints how long a step of the start took (the start-up is measured with these lines).
pub fn phase(label: &str, since: std::time::Instant) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("SWIFTLY_DESKTOP_TRACE").is_some()) {
        eprintln!(
            "swiftly-desktop: start step {label}: {:.1} ms",
            since.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// A frame is counted as dropped when it comes later than this many refresh periods after the previous one.
const LATE_FACTOR: f64 = 1.5;

/// `p` (0 to 1) percentile of an ascending list (nearest rank). 0 for an empty list.
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (p * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted[(rank - 1).min(sorted.len() - 1)]
}

/// Redraws the video asked for (a new picture of the film arrived), counted by the window's event loop.
/// Times the interface tree was laid out and painted anew (a redraw that reused the held picture does not count).
pub static UI_BUILDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Redraws the engine asked for
pub static VIDEO_WAKES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Collects frame times and prints a line every [`REPORT_EVERY_MS`].
#[derive(Debug)]
pub struct FrameStats {
    reasons: std::collections::BTreeMap<&'static str, u64>,
    wakes_seen: u64,
    builds_seen: u64,
    period_ms: f64,
    cpu: Vec<f64>,
    intervals: Vec<f64>,
    dropped: u64,
    total_frames: u64,
    total_dropped: u64,
    window_start: f64,
    last_start: Option<f64>,
    /// The slowest frame of the window with its phases: (cpu, layout, draw prelude, render, present).
    worst: Option<(f64, [f64; 4])>,
}

impl FrameStats {
    /// Statistics for a display with a refresh period of `period_ms`.
    pub fn new(period_ms: f64, now: f64) -> FrameStats {
        FrameStats {
            reasons: Default::default(),
            wakes_seen: 0,
            builds_seen: 0,
            period_ms: period_ms.max(1.0),
            cpu: vec![],
            intervals: vec![],
            dropped: 0,
            total_frames: 0,
            total_dropped: 0,
            window_start: now,
            last_start: None,
            worst: None,
        }
    }

    /// One frame that started at `start_ms`, took `cpu_ms` to build, draw and submit, and was asked for by the previous
    /// frame (`continuous`) or by an input event. Only continuous frames count for the interval and dropped frames.
    pub fn record(&mut self, start_ms: f64, cpu_ms: f64, continuous: bool) {
        self.cpu.push(cpu_ms);
        self.total_frames += 1;
        if let (true, Some(prev)) = (continuous, self.last_start) {
            let dt = start_ms - prev;
            self.intervals.push(dt);
            if dt > LATE_FACTOR * self.period_ms {
                let missed = (dt / self.period_ms).round() as u64 - 1;
                self.dropped += missed;
                self.total_dropped += missed;
            }
        }
        self.last_start = Some(start_ms);
    }

    /// Where the frame just recorded spent its time: building and painting the interface, the draw prelude (video, uploads of
    /// the pictures that arrived), the render pass and the hand-over to the presenter.
    pub fn record_phases(
        &mut self,
        cpu_ms: f64,
        layout: f64,
        prelude: f64,
        render: f64,
        present: f64,
    ) {
        if self.worst.is_none_or(|(c, _)| cpu_ms > c) {
            self.worst = Some((cpu_ms, [layout, prelude, render, present]));
        }
    }

    /// The line to print when [`REPORT_EVERY_MS`] have passed since the last one, and the new window starts.
    pub fn report(&mut self, now: f64) -> Option<String> {
        let span = now - self.window_start;
        if span < report_every_ms() {
            return None;
        }
        let mut line = self.line(span);
        let p = swiftly_ui::probe::take();
        if p.rebuilds > 0 {
            line.push_str(&format!(
                " | tree rebuilds={} (view {:.1} reconcile {:.1} layout {:.1} apply {:.1} rest {:.1} ms) paint {:.1} ms",
                p.rebuilds, p.rebuild_ms[0], p.rebuild_ms[1], p.rebuild_ms[2], p.rebuild_ms[3], p.rebuild_ms[4], p.paint_ms
            ));
        }
        self.wakes_seen = VIDEO_WAKES.load(std::sync::atomic::Ordering::Relaxed);
        self.builds_seen = UI_BUILDS.load(std::sync::atomic::Ordering::Relaxed);
        self.cpu.clear();
        self.intervals.clear();
        self.dropped = 0;
        self.window_start = now;
        self.reasons.clear();
        self.worst = None;
        Some(line)
    }

    /// What asked for the frame after the one just drawn (`more` false: nothing, an input or a wake started the next).
    pub fn why(&mut self, reason: &'static str, more: bool) {
        *self
            .reasons
            .entry(if more { reason } else { "-" })
            .or_default() += 1;
    }

    /// When the next report is due.
    pub fn next_report_ms(&self) -> f64 {
        self.window_start + report_every_ms()
    }

    /// Totals since the start, for the line printed on exit.
    pub fn totals(&self) -> String {
        format!(
            "stats total frames={} dropped={}",
            self.total_frames, self.total_dropped
        )
    }

    fn line(&self, span_ms: f64) -> String {
        let secs = span_ms / 1000.0;
        if self.cpu.is_empty() {
            return format!("stats {secs:.1}s frames=0 (idle: nothing was redrawn)");
        }
        let mut cpu = self.cpu.clone();
        cpu.sort_by(f64::total_cmp);
        let mut iv = self.intervals.clone();
        iv.sort_by(f64::total_cmp);
        let wakes = VIDEO_WAKES.load(std::sync::atomic::Ordering::Relaxed);
        let mut s = format!(
            "stats {secs:.1}s frames={} ui-builds={} video-wakes={} cpu_ms p50={:.2} p99={:.2} max={:.2}",
            cpu.len(),
            UI_BUILDS
                .load(std::sync::atomic::Ordering::Relaxed)
                .saturating_sub(self.builds_seen),
            wakes.saturating_sub(self.wakes_seen),
            percentile(&cpu, 0.5),
            percentile(&cpu, 0.99),
            cpu.last().copied().unwrap_or(0.0),
        );
        if iv.is_empty() {
            s.push_str(" | no continuous frames");
        } else {
            s.push_str(&format!(
                " | interval_ms p50={:.2} p99={:.2} max={:.2} (period {:.2}) | dropped={}",
                percentile(&iv, 0.5),
                percentile(&iv, 0.99),
                iv.last().copied().unwrap_or(0.0),
                self.period_ms,
                self.dropped,
            ));
        }
        if let Some((cpu, [layout, prelude, render, present])) = self.worst {
            s.push_str(&format!(
                " | worst {cpu:.2}: layout {layout:.2} prelude {prelude:.2} render {render:.2} present {present:.2}"
            ));
        }
        if !self.reasons.is_empty() {
            let list: Vec<String> = self
                .reasons
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            s.push_str(&format!(" | next frame asked by: {}", list.join(" ")));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_use_the_nearest_rank() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&v, 0.5), 50.0);
        assert_eq!(percentile(&v, 0.99), 99.0);
        assert_eq!(percentile(&v, 1.0), 100.0);
        assert_eq!(percentile(&[], 0.5), 0.0);
    }

    #[test]
    fn a_late_frame_counts_the_periods_it_missed() {
        let mut s = FrameStats::new(8.0, 0.0);
        s.record(0.0, 1.0, true);
        s.record(8.0, 1.0, true);
        s.record(32.0, 1.0, true); // 24 ms = 3 periods: 2 missed
        s.record(40.0, 5.0, true);
        let line = s.report(5000.0).unwrap_or_default();
        assert!(line.contains("frames=4"), "{line}");
        assert!(line.contains("dropped=2"), "{line}");
        assert!(line.contains("max=5.00"), "{line}");
        assert!(s.report(5001.0).is_none());
    }

    #[test]
    fn an_idle_window_says_so() {
        let mut s = FrameStats::new(16.7, 0.0);
        assert!(s.report(4000.0).is_none());
        let line = s.report(5000.0).unwrap_or_default();
        assert!(line.contains("frames=0"), "{line}");
    }

    #[test]
    fn frames_from_input_do_not_count_for_the_interval() {
        let mut s = FrameStats::new(8.0, 0.0);
        s.record(0.0, 1.0, false);
        s.record(500.0, 1.0, false);
        let line = s.report(5000.0).unwrap_or_default();
        assert!(line.contains("no continuous frames"), "{line}");
        assert!(!line.contains("dropped"));
    }
}

/// A timer for one named step of a frame (`SWIFTLY_FRAME_TRACE=1`): prints `spantrace <name> ms=..` when it drops, with
/// the nesting depth, so the frame trace can say which function the milliseconds of a frame went to. Free without the trace.
pub struct Span {
    name: &'static str,
    at: std::time::Instant,
}

thread_local! {
    static SPAN_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Starts the timer of the step `name` (`None` without `SWIFTLY_FRAME_TRACE`).
pub fn span(name: &'static str) -> Option<Span> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(FrameTrace::wanted) {
        return None;
    }
    SPAN_DEPTH.with(|d| d.set(d.get() + 1));
    Some(Span {
        name,
        at: std::time::Instant::now(),
    })
}

impl Drop for Span {
    fn drop(&mut self) {
        let depth = SPAN_DEPTH.with(|d| {
            let v = d.get();
            d.set(v.saturating_sub(1));
            v
        });
        let ms = self.at.elapsed().as_secs_f64() * 1000.0;
        if ms >= 0.2 {
            eprintln!(
                "spantrace {:indent$}{} ms={ms:.2}",
                "",
                self.name,
                indent = depth.saturating_sub(1) * 2
            );
        }
    }
}

/// One line per presented frame (`SWIFTLY_FRAME_TRACE=1`): what the frame spent on the interface build (rebuilds of the
/// view and their time), on texture uploads (count, bytes, time), on the draw and on the hand-over to the presenter, and
/// the time since the previous frame. For finding the frames that make a gap while a page opens.
#[derive(Debug, Default)]
pub struct FrameTrace {
    prev_at: Option<f64>,
    rebuilds: (u64, f64),
    uploads: (u64, u64, f64),
}

impl FrameTrace {
    /// Whether the trace was asked for.
    pub fn wanted() -> bool {
        std::env::var_os("SWIFTLY_FRAME_TRACE").is_some()
    }

    /// The line of the frame drawn at `now` ms (app clock): `ui` is the whole interface step of the frame (build, layout and
    /// paint of the tree), `prelude`, `render` and `present` the phases of the draw.
    pub fn line(&mut self, now: f64, ui: f64, prelude: f64, render: f64, present: f64) -> String {
        let rb = swiftly_ui::probe::totals();
        let up = swiftly_render::upload_totals();
        let gap = self.prev_at.map_or(0.0, |p| now - p);
        let line = format!(
            "frametrace t={now:.1} gap={gap:.1} ui={ui:.2} rebuilds={} rebuild_ms={:.2} uploads={} upload_bytes={} upload_ms={:.2} prelude={prelude:.2} render={render:.2} present={present:.2}",
            rb.0 - self.rebuilds.0,
            rb.1 - self.rebuilds.1,
            up.0 - self.uploads.0,
            up.1 - self.uploads.1,
            up.2 - self.uploads.2,
        );
        self.prev_at = Some(now);
        self.rebuilds = rb;
        self.uploads = up;
        line
    }
}
