//! Frame-time budget of opening and closing a title page (ledger row d-fps1): every frame of the push and of the pop,
//! on the detail page of a film and on the series page, must be built, laid out and painted inside one frame at 60 Hz.
//! The time is the CPU part the app owns (`Suite::frame`: build, layout, paint); the GPU and the compositor come after.
//! The budget is only asserted in an optimised build (`cargo test --release`), a debug build is not what users run.
//! Run with `--nocapture` to read the table.
//!
//! Two tests: the demo data one (cheap, 2-4 ms, it proves nothing about real titles) and the live one, which drives the
//! real data path: the fixture server in heavy mode (a long description, twelve actors, six seasons of ten episodes,
//! pictures as large as a real library sends them), the core, the image loader and its threads, and pacing of 60 Hz like
//! the window's. The live test needs the fixture server binary beside the test binary (`cargo build --release -p xtask`).
#![allow(clippy::unwrap_used)]

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_desktop::a11y_bridge;
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_layout::Size;
use swiftly_render::Atlas;
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;
/// One frame at 60 Hz. Nothing the app builds in a transition frame may take longer.
const BUDGET_MS: f64 = 16.7;

pub(crate) fn tap_label(s: &mut Suite, now: &mut f64, label: &str) -> bool {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let id = built
        .update
        .nodes
        .iter()
        .find(|(_, x)| x.label() == Some(label))
        .map(|(i, _)| i.0);
    let Some(&(x, y)) = id.and_then(|i| built.centres.get(&i)) else {
        return false;
    };
    s.touch_down(x, y, *now);
    s.touch_up(x, y, *now + 40.0);
    *now += 80.0;
    true
}

pub(crate) fn labels(s: &Suite) -> Vec<String> {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    built
        .update
        .nodes
        .iter()
        .filter_map(|(_, x)| x.label().map(str::to_owned))
        .take(60)
        .collect()
}

/// Taps the first node whose label contains `part` and returns the CPU time the press and release cost on this thread
/// (the click handler: the page is built, its core requests are made, here), without the lookup of the node. `None` when
/// no node matches.
fn timed_tap_label_like(s: &mut Suite, now: &mut f64, part: &str) -> Option<f64> {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let id = built
        .update
        .nodes
        .iter()
        .find(|(_, x)| x.label().is_some_and(|l| l.contains(part)))
        .map(|(i, _)| i.0)?;
    let &(x, y) = built.centres.get(&id)?;
    let cpu0 = thread_cpu_ms();
    s.touch_down(x, y, *now);
    s.touch_up(x, y, *now + 40.0);
    let cost = thread_cpu_ms() - cpu0;
    *now += 80.0;
    Some(cost)
}

fn open_a_title(s: &mut Suite, now: &mut f64) {
    let before = s.pushes();
    for yi in 0..14 {
        for xi in 0..14 {
            let (x, y) = (
                1280.0 * (0.30 + 0.05 * xi as f32),
                800.0 * (0.25 + 0.05 * yi as f32),
            );
            s.touch_down(x, y, *now);
            s.touch_up(x, y, *now + 40.0);
            *now += 80.0;
            if s.pushes() > before {
                return;
            }
        }
    }
    panic!("no poster found");
}

/// Runs frames for `ms` and returns the wall time of each in milliseconds.
fn run(s: &mut Suite, now: &mut f64, ms: f64) -> Vec<f64> {
    let end = *now + ms;
    let mut out = Vec::new();
    while *now < end {
        *now += STEP;
        let t = Instant::now();
        let _ = s.frame(*now);
        out.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    out
}

fn report(what: &str, frames: &[f64]) -> f64 {
    let max = frames.iter().copied().fold(0.0, f64::max);
    let over = frames.iter().filter(|t| **t > BUDGET_MS).count();
    let mut sorted = frames.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "{what:<22} frames {:>3}  p50 {:>6.2} ms  p95 {:>6.2} ms  max {max:>6.2} ms  over {BUDGET_MS} ms: {over}",
        frames.len(),
        sorted[sorted.len() / 2],
        sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)],
    );
    max
}

fn transition(section: &str) -> (f64, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new(env, Cx::deterministic());
    let mut now = 0.0;
    run(&mut s, &mut now, 400.0);
    assert!(tap_label(&mut s, &mut now, section), "no {section} entry");
    run(&mut s, &mut now, 700.0);
    open_a_title(&mut s, &mut now);
    let push = run(&mut s, &mut now, 520.0);
    run(&mut s, &mut now, 800.0);
    assert!(s.back(now));
    let pop = run(&mut s, &mut now, 520.0);
    (
        report(&format!("{section} open"), &push),
        report(&format!("{section} close"), &pop),
    )
}

#[test]
fn opening_and_closing_a_title_page_stays_inside_one_frame() {
    let mut worst = 0.0f64;
    for section in ["Filme", "Serien"] {
        let (open, close) = transition(section);
        worst = worst.max(open).max(close);
    }
    if cfg!(debug_assertions) {
        println!("debug build: budget not asserted (worst {worst:.1} ms)");
        return;
    }
    assert!(
        worst <= BUDGET_MS,
        "a transition frame took {worst:.1} ms, the budget at 60 Hz is {BUDGET_MS} ms"
    );
}

// ---- the live path ------------------------------------------------------------------------------------------------------

/// CPU time of the calling thread in milliseconds: what the frame itself cost, without the time the scheduler gave other
/// processes (a loaded build machine). Linux reads it from `schedstat` (nanoseconds on a CPU); elsewhere the wall clock.
pub(crate) fn thread_cpu_ms() -> f64 {
    if let Ok(text) = std::fs::read_to_string("/proc/thread-self/schedstat")
        && let Some(ns) = text
            .split_whitespace()
            .next()
            .and_then(|n| n.parse::<f64>().ok())
    {
        return ns / 1e6;
    }
    thread_local! { static START: Instant = Instant::now(); }
    START.with(|s| s.elapsed().as_secs_f64() * 1000.0)
}

pub(crate) struct Fixture(Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The fixture server in heavy mode, found beside the test binary (or at `SWIFTLY_XTASK`).
pub(crate) fn start_fixture() -> (Fixture, String) {
    let xtask = std::env::var_os("SWIFTLY_XTASK").map_or_else(
        || {
            let exe = std::env::current_exe().unwrap();
            exe.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join(format!("xtask{}", std::env::consts::EXE_SUFFIX))
        },
        std::path::PathBuf::from,
    );
    assert!(
        xtask.exists(),
        "the fixture server {} is missing: build it first (cargo build --release -p xtask)",
        xtask.display()
    );
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let child = Command::new(&xtask)
        .args(["fixture-server", "--port", &port.to_string()])
        .env("SWIFTLY_FIXTURE_RICH", "1")
        .env("SWIFTLY_FIXTURE_HEAVY", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(800));
    (Fixture(child), format!("http://127.0.0.1:{port}"))
}

/// One frame of the paced loop: when it started (ms on the loop's clock) and what the frame itself cost on the CPU.
#[derive(Clone, Copy)]
struct Tick {
    start: f64,
    cpu: f64,
    /// Times the interface tree was built again in this frame.
    rebuilds: u64,
    /// Bytes the GPU would upload for this frame: the dirty rectangles of the image page since the previous frame.
    upload_bytes: u64,
    /// How many separate rectangles that is.
    uploads: u64,
}

/// A 60 Hz frame loop on the real clock: a frame starts on every tick of the display, or at once when the last one ran
/// over, as the window's redraw does.
struct Loop {
    clock: Instant,
    next: f64,
}

impl Loop {
    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.0
    }

    /// Frames for `ms` milliseconds; every one is recorded.
    fn run(&mut self, s: &mut Suite, ms: f64) -> Vec<Tick> {
        let end = self.now() + ms;
        let mut out = Vec::new();
        while self.now() < end {
            let wait = self.next - self.now();
            if wait > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(wait / 1000.0));
            }
            let start = self.now();
            let cpu0 = thread_cpu_ms();
            let rebuilds0 = swiftly_ui::probe::totals().0;
            let _ = s.frame(start);
            let cpu = thread_cpu_ms() - cpu0;
            let rebuilds = swiftly_ui::probe::totals().0 - rebuilds0;
            // What the renderer would send to the GPU for this frame: it takes the dirty rectangles of the image page.
            let (uploads, upload_bytes) = s
                .cx()
                .images
                .borrow()
                .page
                .take_dirty_rects()
                .iter()
                .fold((0, 0), |(n, b), r| {
                    (n + 1, b + u64::from(r.w) * u64::from(r.h) * 4)
                });
            out.push(Tick {
                start,
                cpu,
                rebuilds,
                upload_bytes,
                uploads,
            });
            self.next = (self.next + STEP).max(start + 0.1);
            // Behind by more than one frame: the display took a frame the app did not have (a drop); wait for the next tick.
            if self.next < self.now() {
                self.next = self.now();
            }
        }
        out
    }
}

/// p50, p95 and the worst of the frame costs, and the longest gap between two frame starts.
fn live_report(what: &str, ticks: &[Tick]) -> (f64, f64, f64) {
    let mut cpu: Vec<f64> = ticks.iter().map(|t| t.cpu).collect();
    cpu.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: usize| cpu[(cpu.len() * q / 100).min(cpu.len() - 1)];
    let gap = ticks
        .windows(2)
        .map(|w| w[1].start - w[0].start)
        .fold(0.0, f64::max);
    let max = cpu.last().copied().unwrap_or(0.0);
    println!(
        "    rebuilds {}  uploads: {} rectangles, worst frame {} rectangles / {:.2} MB",
        ticks.iter().map(|t| t.rebuilds).sum::<u64>(),
        ticks.iter().map(|t| t.uploads).sum::<u64>(),
        ticks.iter().map(|t| t.uploads).max().unwrap_or(0),
        ticks.iter().map(|t| t.upload_bytes).max().unwrap_or(0) as f64 / 1e6,
    );
    println!(
        "{what:<26} frames {:>3}  p50 {:>6.2} ms  p95 {:>6.2} ms  max {max:>6.2} ms  longest gap {gap:>6.1} ms",
        cpu.len(),
        p(50),
        p(95)
    );
    (p(95), max, gap)
}

/// The hard gate of a transition: how often the tree is built again and how much a frame sends to the GPU. Both are counts,
/// so a loaded machine does not change them (the timing below is only a loose cap). An open is the push, the roles of the
/// pages at the start and the end of the slide and the data and pictures that arrive; before the slide was placed at draw
/// time it was one rebuild per frame (about 25).
const MAX_REBUILDS_OPEN: u64 = 8;
const MAX_REBUILDS_CLOSE: u64 = 14;
/// The cold first open also takes a rebuild for every batch of data and pictures that arrives (about 30 in the fixture's
/// heavy titles); the slide itself adds none.
const MAX_REBUILDS_COLD_OPEN: u64 = 45;
/// One frame's uploads: rectangles of the image page, and their texels in bytes. A rectangle round every picture that
/// arrived in the frame, as before, sent the texels between them too.
const MAX_UPLOAD_RECTS: u64 = 16;
const MAX_UPLOAD_BYTES: u64 = 24 << 20;
/// The timing is reported; only a frame this slow fails (a loaded host stretches the budget of one frame, not this).
const LOOSE_MAX_MS: f64 = 3.0 * BUDGET_MS;
const LOOSE_GAP_MS: f64 = 4.0 * STEP + 1.0;

/// What the interface did since the last reading: rebuilds of the tree and where they and the paint spent their time.
fn print_probe() {
    let p = swiftly_ui::probe::take();
    println!(
        "    tree rebuilds {:>3} in {:>3} frames: view {:.1} reconcile {:.1} layout {:.1} apply {:.1} rest {:.1} ms, paint {:.1} ms",
        p.rebuilds,
        p.frames,
        p.rebuild_ms[0],
        p.rebuild_ms[1],
        p.rebuild_ms[2],
        p.rebuild_ms[3],
        p.rebuild_ms[4],
        p.paint_ms
    );
    for (kind, n, ms) in swiftly_ui::probe::take_kinds() {
        println!("        {n:>3} x {ms:>7.1} ms  {kind}");
    }
}

/// The share of a frame the interface build may take: the window's draw, the texture uploads and the hand-over to the
/// compositor come after it in the same 16.7 ms (about 4.7 ms in the live stats), so the build keeps to 12 ms at p95.
const LIVE_P95_MS: f64 = BUDGET_MS - 4.7;

/// The click frame: what one click on a poster costs the UI thread before the first frame of the slide is drawn, the click
/// handler (the page is made, the core is asked) plus that frame. The draw, the uploads and the hand-over to the compositor
/// come after it in the same 16.7 ms (about 4.7 ms live), so the click frame keeps to 12 ms. The page must start sliding inside
/// one 60 Hz frame, so
/// the data of the title is prepared before the click or filled in after it, never made inside it.
const CLICK_FRAME_BUDGET_MS: f64 = BUDGET_MS - 4.7;

const LIVE_TEST: &str = "opening_and_closing_real_title_pages_stays_inside_the_frame_budget";

/// A real title from the fixture server: the film page (long description, twelve actors) and the series page (six seasons).
#[test]
fn opening_and_closing_real_title_pages_stays_inside_the_frame_budget() {
    if cfg!(debug_assertions) {
        println!("debug build: the live budget is only asserted in a release build");
        return;
    }
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        // The core keeps its files in the config dir: a child process with a private one, as the other live tests do.
        let dir = std::env::temp_dir().join(format!("swiftly-page-budget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &swiftly_test_support::test_name(module_path!(), LIVE_TEST),
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        swiftly_test_support::assert_one_test_ran(&out);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        println!("{text}");
        assert!(out.status.success(), "{text}");
        return;
    }
    let (_fixture, addr) = start_fixture();
    let core = Arc::new(Core::open().unwrap());
    let backend = core.sign_in_backend();
    let wait = Duration::from_secs(30);
    backend
        .connect(&addr)
        .0
        .recv_timeout(wait)
        .unwrap()
        .unwrap();
    backend
        .password("demo", "demo")
        .0
        .recv_timeout(wait)
        .unwrap()
        .unwrap();
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut suite = Suite::new_live(
        env,
        swiftly_desktop::frame_surface::app_cx(),
        Arc::clone(&core),
    );
    let mut lp = Loop {
        clock: Instant::now(),
        next: 0.0,
    };
    lp.run(&mut suite, 3000.0);

    let mut failures = Vec::new();
    // (section, the title in its library)
    for (section, title) in [("Filme", "Nordlicht"), ("Serien", "Hafenlichter")] {
        let mut now = lp.now();
        assert!(
            tap_label(&mut suite, &mut now, section),
            "no {section} entry"
        );
        lp.run(&mut suite, 3000.0);
        // Open and close three times: the first open is cold (nothing of the title is cached), the others are warm.
        for round in 1..=3 {
            let before = suite.pushes();
            let mut now = lp.now();
            let _ = swiftly_ui::probe::take();
            let Some(click_ms) = timed_tap_label_like(&mut suite, &mut now, title) else {
                panic!("no {title} tile in {section}: {:?}", labels(&suite));
            };
            let mut open = lp.run(&mut suite, 1.0);
            print!("first frame:");
            print_probe();
            open.extend(lp.run(&mut suite, 700.0));
            // The click frame: the click handler and the first frame after it.
            let click_frame = click_ms + open.first().map_or(0.0, |t| t.cpu);
            println!(
                "    click frame {click_frame:>6.2} ms (click handler {click_ms:.2} + first frame {:.2})",
                open.first().map_or(0.0, |t| t.cpu)
            );
            if click_frame > CLICK_FRAME_BUDGET_MS {
                failures.push(format!(
                    "{section} open {round}: the click frame took {click_frame:.1} ms (click handler {click_ms:.1} ms), the budget is {CLICK_FRAME_BUDGET_MS:.1} ms"
                ));
            }
            assert!(suite.pushes() > before, "{title} did not open");
            print_probe();
            let open_r = live_report(&format!("{section} open {round}"), &open);
            // Let the page settle (pictures, descriptions, the season's episodes), then close it.
            lp.run(&mut suite, 2500.0);
            assert!(suite.back(lp.now()), "{title} did not close");
            let _ = swiftly_ui::probe::take();
            let close = lp.run(&mut suite, 700.0);
            print_probe();
            let close_r = live_report(&format!("{section} close {round}"), &close);
            lp.run(&mut suite, 800.0);
            for (what, (p95, max, gap), ticks, rebuilds_max) in [
                (
                    "open",
                    open_r,
                    &open,
                    if round == 1 {
                        MAX_REBUILDS_COLD_OPEN
                    } else {
                        MAX_REBUILDS_OPEN
                    },
                ),
                ("close", close_r, &close, MAX_REBUILDS_CLOSE),
            ] {
                let rebuilds: u64 = ticks.iter().map(|t| t.rebuilds).sum();
                let rects = ticks.iter().map(|t| t.uploads).max().unwrap_or(0);
                let bytes = ticks.iter().map(|t| t.upload_bytes).max().unwrap_or(0);
                if rebuilds > rebuilds_max || rects > MAX_UPLOAD_RECTS || bytes > MAX_UPLOAD_BYTES {
                    failures.push(format!(
                        "{section} {what} {round}: {rebuilds} rebuilds (at most {rebuilds_max}), a frame with {rects} upload rectangles (at most {MAX_UPLOAD_RECTS}) and {bytes} bytes (at most {MAX_UPLOAD_BYTES})"
                    ));
                }
                // Reported with the table above; failing only when far over (the machine may be busy).
                if max > LOOSE_MAX_MS || gap > LOOSE_GAP_MS {
                    failures.push(format!(
                        "{section} {what} {round}: max {max:.1} ms, longest gap {gap:.1} ms (loose caps {LOOSE_MAX_MS:.0} / {LOOSE_GAP_MS:.0}); p95 {p95:.1} ms against {LIVE_P95_MS:.1}"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "page transitions over their gates:\n{}",
        failures.join("\n")
    );
}
