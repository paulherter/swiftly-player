//! Search to series on the live data path (ledger A1): Start -> Search -> type -> rest on the series result -> open it ->
//! back. Prints the frame cost (p50/p95/max) of every step and the time until the season list stands after the tap.
//! Hover first (`rest:` prefetch) must have the season list on screen within 500 ms; `SWIFTLY_NO_HOVER=1` skips the
//! hover to show the cold time. The budget is only asserted in an optimised build; needs the fixture server beside the
//! test binary (`cargo build --release -p xtask`).
#![allow(clippy::unwrap_used)]

use crate::page_transition_budget::{labels, start_fixture, tap_label, thread_cpu_ms};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_desktop::a11y_bridge;
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_layout::Size;
use swiftly_ui::{Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;
const BUDGET_MS: f64 = 16.7;
/// 21 December 2025: inside the window of the winter look, so its offer is due in every run, whatever the day.
const WINTER: &str = "1766318400";

struct Loop {
    clock: Instant,
    next: f64,
}

impl Loop {
    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.0
    }

    /// Frames for `ms` milliseconds on a 60 Hz clock; the CPU cost of every frame is returned.
    fn run(&mut self, s: &mut Suite, ms: f64) -> Vec<f64> {
        let end = self.now() + ms;
        let mut out = Vec::new();
        while self.now() < end {
            let wait = self.next - self.now();
            if wait > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(wait / 1000.0));
            }
            let start = self.now();
            let cpu0 = thread_cpu_ms();
            let _ = s.frame(start);
            out.push(thread_cpu_ms() - cpu0);
            self.next = (self.next + STEP).max(start + 0.1);
            if self.next < self.now() {
                self.next = self.now();
            }
        }
        out
    }
}

fn report(what: &str, cpu: &[f64]) -> f64 {
    let mut s = cpu.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: usize| s[(s.len() * q / 100).min(s.len() - 1)];
    println!(
        "{what:<26} frames {:>3}  p50 {:>6.2} ms  p95 {:>6.2} ms  max {:>6.2} ms",
        s.len(),
        p(50),
        p(95),
        s.last().copied().unwrap_or(0.0)
    );
    p(95)
}

fn centre_of(s: &Suite, part: &str) -> Option<(f32, f32)> {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let id = built
        .update
        .nodes
        .iter()
        .find(|(_, x)| x.label().is_some_and(|l| l.contains(part)))
        .map(|(i, _)| i.0)?;
    built.centres.get(&id).copied()
}

/// Runs `test` again in a child process with its own config directory; `true` in the child that must do the work.
fn isolated(test: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return true;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-search-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), test),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .env("SWIFTLY_LOOK_DATE", WINTER)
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
    false
}

/// The real app, signed in at the fixture server at `addr`.
fn signed_in(addr: &str) -> Suite {
    let core = Arc::new(Core::open().unwrap());
    let backend = core.sign_in_backend();
    let wait = Duration::from_secs(30);
    backend.connect(addr).0.recv_timeout(wait).unwrap().unwrap();
    backend
        .password("demo", "demo")
        .0
        .recv_timeout(wait)
        .unwrap()
        .unwrap();
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    Suite::new_live(env, swiftly_desktop::frame_surface::app_cx(), core)
}

/// A click into the search field on Start leaves the tab on Start until something is typed. The offer "Ein Look für dich"
/// came over it 3 s later, took the focus and swallowed the words; it waits until Start is quiet again.
#[test]
fn the_look_offer_does_not_cover_a_search_that_was_just_started() {
    if cfg!(debug_assertions) {
        println!("debug build: the fixture server is only looked for beside a release build");
        return;
    }
    if !isolated("the_look_offer_does_not_cover_a_search_that_was_just_started") {
        return;
    }
    let (_fixture, addr) = start_fixture();
    let mut suite = signed_in(&addr);
    let mut lp = Loop {
        clock: Instant::now(),
        next: 0.0,
    };
    let offered = |s: &Suite| labels(s).iter().any(|l| l.starts_with("Ein Look für dich"));
    lp.run(&mut suite, 1500.0);
    let mut now = lp.now();
    assert!(tap_label(&mut suite, &mut now, "Suche"), "no Suche entry");
    lp.run(&mut suite, 5000.0);
    assert!(!offered(&suite), "the offer covers the search");
    suite.type_text("Hafen");
    lp.run(&mut suite, 1500.0);
    assert!(
        centre_of(&suite, "Hafenlichter").is_some(),
        "no result: {:?}",
        labels(&suite)
    );
    // Back on Start and quiet: now it comes.
    let now = lp.now();
    assert!(suite.goto_tab(0, now));
    lp.run(&mut suite, 5000.0);
    assert!(
        offered(&suite),
        "the offer never came: {:?}",
        labels(&suite)
    );
}

#[test]
fn search_to_series_stays_smooth_and_the_season_list_is_fast() {
    if cfg!(debug_assertions) {
        println!("debug build: only asserted in a release build");
        return;
    }
    if !isolated("search_to_series_stays_smooth_and_the_season_list_is_fast") {
        return;
    }
    let (_fixture, addr) = start_fixture();
    let mut suite = signed_in(&addr);
    let mut lp = Loop {
        clock: Instant::now(),
        next: 0.0,
    };
    lp.run(&mut suite, 3000.0);

    let mut all = Vec::new();
    let mut now = lp.now();
    assert!(tap_label(&mut suite, &mut now, "Suche"), "no Suche entry");
    let to_search = lp.run(&mut suite, 700.0);
    report("start -> search", &to_search);
    all.extend(to_search);
    suite.type_text("Hafen");
    let typing = lp.run(&mut suite, 1500.0);
    report("typing + results", &typing);
    all.extend(typing);
    let (x, y) = centre_of(&suite, "Hafenlichter")
        .unwrap_or_else(|| panic!("no result: {:?}", labels(&suite)));
    if std::env::var_os("SWIFTLY_NO_HOVER").is_none() {
        suite.pointer_move(x, y, lp.now());
        let hover = lp.run(&mut suite, 600.0);
        report("rest on the result", &hover);
        all.extend(hover);
    }
    let before = suite.pushes();
    let mut now = lp.now();
    suite.touch_down(x, y, now);
    suite.touch_up(x, y, now + 40.0);
    now += 80.0;
    let _ = now;
    let tapped = Instant::now();
    let mut seasons_ms = None;
    let mut open = Vec::new();
    while tapped.elapsed() < Duration::from_millis(4000) {
        open.extend(lp.run(&mut suite, 50.0));
        if seasons_ms.is_none()
            && suite.pushes() > before
            && labels_all(&suite).iter().any(|l| l.contains("Folge"))
        {
            seasons_ms = Some(tapped.elapsed().as_secs_f64() * 1000.0);
        }
        if seasons_ms.is_some() && tapped.elapsed() > Duration::from_millis(900) {
            break;
        }
    }
    assert!(suite.pushes() > before, "the series did not open");
    report("series open", &open);
    all.extend(open);
    println!("TIME until the season list stands: {:?} ms", seasons_ms);
    assert!(suite.back(lp.now()));
    let close = lp.run(&mut suite, 900.0);
    report("series close", &close);
    all.extend(close);
    let p95 = report("whole run", &all);
    assert!(p95 < BUDGET_MS - 4.7, "p95 {p95:.1} ms is over the budget");
    let t = seasons_ms.expect("the season list never stood");
    if std::env::var_os("SWIFTLY_NO_HOVER").is_none() {
        assert!(
            t < 500.0,
            "the season list took {t:.0} ms with a hover before"
        );
    }
}

fn labels_all(s: &Suite) -> Vec<String> {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    built
        .update
        .nodes
        .iter()
        .filter_map(|(_, x)| x.label().map(str::to_owned))
        .collect()
}
