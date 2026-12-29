//! The desktop toolbar bar (edge glow + small title, Mac `StateBar` / `DetailHeader`) on the pages that had none:
//! Settings pages and the title/person/genre pages, plus its worst cases (long and right-to-left titles, empty pages).
//! PNGs live in `swiftly-ui/tests/golden`; `UPDATE_GOLDENS=1` rewrites them (same tolerance rules as `forms_golden`).

use crate::common;

use std::path::PathBuf;
use swiftly_desktop::detail_screen::DetailScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_desktop::pages_screen::{Kind, PageScreen};
use swiftly_desktop::series_screen::SeriesScreen;
use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_layout::Size;
use swiftly_render::RgbaImage;
use swiftly_ui::{Cx, Env, Idiom};

const FRAME_MS: f64 = 1000.0 / 60.0;
// Icon edges are rasterised through the system libm, so macOS differs from the Linux goldens by a few edge pixels:
// there a difference above 2 levels may touch at most 0.05 % of the pixels (see `forms_golden`).
const TOLERANCE: u8 = if cfg!(target_os = "macos") { 16 } else { 2 };
const MAC_PIXEL_SHARE: f64 = 0.0005;

fn env(w: f32, h: f32) -> Env {
    Env::new(Size::new(w, h), 2.0, Idiom::Desktop)
}

fn check(name: &str, img: &RgbaImage) {
    let path = common::manifest_dir()
        .join("../swiftly-ui/tests/golden")
        .join(format!("{name}.png"));
    if swiftly_test_support::golden_write(&path) {
        img.write_png(&path)
            .unwrap_or_else(|e| panic!("golden {name}: {e}"));
        println!("golden {name}: written");
        return;
    }
    let golden = RgbaImage::read_png(&path).unwrap_or_else(|e| panic!("golden {name}: {e}"));
    assert_eq!(
        (img.width, img.height),
        (golden.width, golden.height),
        "golden {name}: size"
    );
    let (max, share) = img.diff(&golden);
    if let (true, Some(dir)) = (max > 0, std::env::var_os("GOLDEN_ACTUAL_DIR")) {
        let _ = img.write_png(&PathBuf::from(dir).join(format!("{name}.png")));
    }
    let share_ok = !cfg!(target_os = "macos") || max <= 2 || share <= MAC_PIXEL_SHARE;
    assert!(
        max <= TOLERANCE && share_ok,
        "golden {name} differs by {max} ({:.3} % of the pixels)",
        share * 100.0
    );
}

/// Rows `y0..y1` (device pixels) of `img` as a flat slice: the part of the page the bar covers.
fn band(img: &RgbaImage, y0: usize, y1: usize) -> &[u8] {
    &img.pixels[y0 * img.width * 4..y1 * img.width * 4]
}

macro_rules! drive {
    ($s:expr, $now:expr, $to:expr) => {{
        while *$now + FRAME_MS < $to {
            *$now += FRAME_MS;
            let _ = $s.frame(*$now);
        }
        *$now = $to;
        let (list, _) = $s.frame($to);
        $s.render_software(&list)
    }};
}

macro_rules! drag_up {
    ($s:expr, $now:expr, $x:expr, $y0:expr, $dy:expr) => {{
        $s.touch_down($x, $y0, *$now);
        for i in 1..=10 {
            *$now += FRAME_MS;
            $s.touch_move($x, $y0 - $dy * i as f32 / 10.0, *$now);
            let _ = $s.frame(*$now);
        }
        $s.touch_up($x, $y0 - $dy, *$now + FRAME_MS);
    }};
}

/// The page `name` of the settings window in an app window `w` x `h`, scrolled by a drag that starts at its foot. Its head and all
/// that lies above it stay as they were: no edge glow, no title that comes with the scrolling, and no row runs over it.
fn head_stands_still(name: &str, w: f32, h: f32) {
    use swiftly_ui::window_rows::{metric, page_rect};
    let mut s = SettingsScreen::new(env(w, h), Cx::deterministic(), true);
    // The Windows/Linux page, with its Discord row, on every OS (the Mac build has no such row).
    s.set_discord_presence(true);
    s.open_page(name);
    let mut now = 0.0;
    let rest = drive!(s, &mut now, 400.0);
    let page = page_rect(Size::new(w, h));
    drag_up!(
        s,
        &mut now,
        page.x + page.w / 2.0,
        page.max_y() - 10.0,
        180.0
    );
    let to = now + 900.0;
    let scrolled = drive!(s, &mut now, to);
    let off = s.scroll_offsets().last().copied().unwrap_or(0.0);
    assert!(off > 65.0, "{name}: the page scrolled ({off})");
    let head = ((page.y + metric::HEADER) * 2.0) as usize;
    assert_eq!(band(&rest, 0, head), band(&scrolled, 0, head), "{name}");
    assert_ne!(
        band(&rest, head, rest.height),
        band(&scrolled, head, rest.height),
        "{name}: the rows moved"
    );
}

#[test]
fn the_licences_page_has_no_bar() {
    // `LicensesView.swift` in the settings window has the window's head and no `StateBar`. A short window so it scrolls.
    head_stands_still("licences", 1100.0, 290.0);
}

#[test]
fn the_subtitle_page_has_no_bar() {
    // The picture stands still over the rows, so the window has room for both.
    head_stands_still("subtitles", 1100.0, 600.0);
}

#[test]
fn the_title_bar_does_not_show_at_rest() {
    let mut s = SettingsScreen::new(env(1100.0, 330.0), Cx::deterministic(), true);
    let mut now = 0.0;
    let a = drive!(s, &mut now, 400.0);
    let to = now + 300.0;
    let b = drive!(s, &mut now, to);
    assert_eq!(band(&a, 0, 104), band(&b, 0, 104));
}

#[test]
fn title_pages_show_the_bar_when_scrolled_in_the_demo_too() {
    // Regression: the demo host read the root list's scroll (always 0), so the bar never showed in the goldens.
    let mut now = 0.0;
    let mut p = PageScreen::new(
        env(1100.0, 400.0),
        Cx::deterministic(),
        Kind::Person,
        Scenario::Ready,
    );
    p.set_scroll_tuning(swiftly_motion::ScrollTuning::for_os(
        swiftly_motion::Os::Linux,
    ));
    let _ = p.frame(0.0);
    p.open(0.0);
    let rest = drive!(p, &mut now, 1200.0);
    drag_up!(p, &mut now, 550.0, 360.0, 300.0);
    let to = now + 900.0;
    let scrolled = drive!(p, &mut now, to);
    assert_ne!(
        band(&rest, 0, 100),
        band(&scrolled, 0, 100),
        "person page: no bar when scrolled"
    );
    check("person_desktop_scrolled", &scrolled);
    let mut d = DetailScreen::new(env(1100.0, 400.0), Cx::deterministic(), Scenario::Ready);
    let mut now = 0.0;
    let _ = d.frame(0.0);
    d.open(0.0);
    let rest = drive!(d, &mut now, 1200.0);
    drag_up!(d, &mut now, 550.0, 360.0, 300.0);
    let to = now + 900.0;
    let scrolled = drive!(d, &mut now, to);
    assert_ne!(
        band(&rest, 0, 100),
        band(&scrolled, 0, 100),
        "detail page: no bar when scrolled"
    );
    let mut v = SeriesScreen::new(env(1100.0, 400.0), Cx::deterministic(), Scenario::Ready);
    let mut now = 0.0;
    let _ = v.frame(0.0);
    v.open(0.0);
    let rest = drive!(v, &mut now, 1200.0);
    drag_up!(v, &mut now, 550.0, 360.0, 300.0);
    let to = now + 900.0;
    let scrolled = drive!(v, &mut now, to);
    assert_ne!(
        band(&rest, 0, 100),
        band(&scrolled, 0, 100),
        "series page: no bar when scrolled"
    );
}

/// The words a page still draws in the band of the window's top row once it scrolled: none. The row stands there with the search
/// field in the middle, so no small title comes (`DetailHeader` and `SubpageHeader` with `pushedTopRow`). What scrolled under
/// the row lies under the veil: only glyphs drawn after the veil count.
#[allow(clippy::expect_used)] // a test helper outside a #[test] function
fn over_the_veil(list: &swiftly_render::DrawList, w: f32) -> usize {
    use swiftly_render::QuadKind::{ColorGlyph, Glyph, Gradient};
    let quads = list.quads();
    let veil = quads
        .iter()
        .rposition(|q| q.kind == Gradient && q.rect.x == 0.0 && q.rect.w == w)
        .expect("the veil under the top row");
    quads[veil + 1..]
        .iter()
        .filter(|q| matches!(q.kind, Glyph | ColorGlyph))
        .count()
}

#[test]
fn a_scrolled_page_writes_nothing_into_the_top_row() {
    // break-ui: the longest titles, right-to-left and CJK, in both a wide and a narrow window; the longest also in Russian.
    for (w, h) in [(1100.0_f32, 400.0_f32), (720.0, 400.0)] {
        for (i, russian) in (0..9).map(|i| (i, false)).chain([(0, true)]) {
            let _language = russian.then(|| common::ThreadLanguage::set("ru"));
            let title = swiftly_desktop::browse::worst_title(i);
            let mut d = DetailScreen::overlay_for(
                Env::new(Size::new(w, h), 1.0, Idiom::Desktop),
                Cx::deterministic(),
                Scenario::Worst,
                ("m1", title),
            );
            let mut now = 0.0;
            let _ = d.frame(0.0);
            d.open(0.0);
            let _ = drive!(d, &mut now, 1200.0);
            drag_up!(d, &mut now, w / 2.0, 360.0, 330.0);
            let to = now + 900.0;
            let _ = drive!(d, &mut now, to);
            let (list, _) = d.frame(to + 1.0);
            assert_eq!(
                over_the_veil(&list, w),
                0,
                "{title} ({w} pt, Russian: {russian})"
            );
        }
    }
    let (w, h) = (1100.0_f32, 400.0_f32);
    let mut p = PageScreen::new(
        Env::new(Size::new(w, h), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        Kind::Person,
        Scenario::Ready,
    );
    let mut now = 0.0;
    let _ = p.frame(0.0);
    p.open(0.0);
    let _ = drive!(p, &mut now, 1200.0);
    drag_up!(p, &mut now, w / 2.0, 360.0, 330.0);
    let to = now + 900.0;
    let _ = drive!(p, &mut now, to);
    let (list, _) = p.frame(to + 1.0);
    assert_eq!(over_the_veil(&list, w), 0, "a person's name");
}
