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
const TOLERANCE: u8 = if cfg!(target_os = "macos") { 16 } else { 12 };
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

#[test]
fn the_licences_page_has_no_bar() {
    // `LicensesView.swift` in the profile's right column (F-346: the list stays beside it): its own head and no `StateBar`: no edge
    // glow appears. A short window so it scrolls. The glow would span the whole column; the cards stop 28 before its end, so the
    // strip right of 1074 pt (2148 px) shows only the page ground.
    let mut s = SettingsScreen::new(env(1100.0, 290.0), Cx::deterministic(), true);
    // The Windows/Linux page, with its Discord row, on every OS (the Mac build has no such row).
    s.set_discord_presence(true);
    s.open_page("licences");
    let mut now = 0.0;
    let rest = drive!(s, &mut now, 400.0);
    drag_up!(s, &mut now, 550.0, 270.0, 240.0);
    let to = now + 900.0;
    let scrolled = drive!(s, &mut now, to);
    // The list beside the page comes first.
    let off = s.scroll_offsets().last().copied().unwrap_or(0.0);
    assert!(off > 65.0, "the page scrolled ({off})");
    let right = |img: &RgbaImage| -> Vec<u8> {
        (0..104)
            .flat_map(|y| {
                let row = y * img.width * 4;
                img.pixels[row + 2148 * 4..row + img.width * 4].to_vec()
            })
            .collect()
    };
    assert_eq!(
        right(&rest),
        right(&scrolled),
        "no glow over the page ground"
    );
}

#[test]
fn the_subtitle_page_has_no_bar() {
    // The page's own header stays put, what is under it in the right column scrolls (x = 900 is over it).
    // Beside the list the page is one column: the picture stands still over the rows, so the window has room for both.
    let mut s = SettingsScreen::new(env(1100.0, 600.0), Cx::deterministic(), true);
    s.set_discord_presence(true);
    s.open_page("subtitles");
    let mut now = 0.0;
    let rest = drive!(s, &mut now, 400.0);
    drag_up!(s, &mut now, 900.0, 580.0, 240.0);
    let to = now + 900.0;
    let scrolled = drive!(s, &mut now, to);
    // The list beside the page comes first.
    let off = s.scroll_offsets().last().copied().unwrap_or(0.0);
    assert!(off > 65.0, "the settings column scrolled ({off})");
    assert_eq!(band(&rest, 0, 100), band(&scrolled, 0, 100));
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

/// Glyph boxes (x0, x1, y1) of the glyphs whose vertical centre lies in `band`, in a frame at scale 1.
fn bar_glyphs(
    list: &swiftly_render::DrawList,
    band: std::ops::RangeInclusive<f32>,
) -> Vec<(f32, f32, f32)> {
    list.quads()
        .iter()
        .filter(|q| {
            q.kind == swiftly_render::QuadKind::Glyph && band.contains(&(q.rect.y + q.rect.h / 2.0))
        })
        .map(|q| (q.rect.x, q.rect.x + q.rect.w, q.rect.y + q.rect.h))
        .collect()
}

/// Boxes (x0, x1, y0, y1) of the glyphs of the bar's title, taken by their place in the picture and not by their height: the bar draws its
/// veil (bands over the whole width), then the title, then the back disc. A heading of the page under the bar is drawn before the
/// veil, so it never counts, wherever it stands.
fn bar_title(list: &swiftly_render::DrawList, w: f32) -> Vec<(f32, f32, f32, f32)> {
    use swiftly_render::QuadKind::{ColorGlyph, Glyph, Gradient};
    let quads = list.quads();
    let Some(veil) = quads
        .iter()
        .rposition(|q| q.kind == Gradient && q.rect.x == 0.0 && q.rect.w == w)
    else {
        // No bar, so no title either: `title_fault` says so.
        return Vec::new();
    };
    quads[veil + 1..]
        .iter()
        .take_while(|q| matches!(q.kind, Glyph | ColorGlyph))
        .map(|q| (q.rect.x, q.rect.x + q.rect.w, q.rect.y, q.rect.y + q.rect.h))
        .collect()
}

/// What is wrong with the bar's title in a window `w` wide, `None` when it stands on one line between the two discs.
fn title_fault(g: &[(f32, f32, f32, f32)], w: f32) -> Option<String> {
    if !g
        .iter()
        .any(|g| (40.0..=56.0).contains(&f32::midpoint(g.2, g.3)))
    {
        return Some("the small title shows once the page scrolled".to_owned());
    }
    let left = g.iter().fold(f32::MAX, |a, g| a.min(g.0));
    let right = g.iter().fold(0.0_f32, |a, g| a.max(g.1));
    if left < 68.0 - 1.0 {
        return Some(format!("starts at {left}, over the back disc"));
    }
    if right > w - 68.0 + 1.0 {
        return Some(format!("ends at {right}, over the share disc"));
    }
    if g.iter().any(|g| g.2 < 0.0 || g.3 > 95.0) {
        return Some("one line, inside the 95 pt bar".to_owned());
    }
    None
}

#[test]
fn long_arabic_and_cjk_titles_stay_between_the_discs() {
    // break-ui for the new bar. Reworked with the Catalyst port: the Catalyst app has no history arrows (a page has its own back disc,
    // 40 wide at 26), so the title is one line between the back disc and the share disc: 12 clear of each (78 either side), inside
    // the 108 pt bar (`2 x TOP_CENTER`). Nothing is drawn over the discs.
    // All titles in the language of the run; the longest also in Russian, where the long heading of the page ("Дополнительно")
    // stands under the bar and was once taken for the title.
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
            let g = bar_title(&list, w);
            assert_eq!(
                title_fault(&g, w),
                None,
                "{title} ({w} pt, Russian: {russian})"
            );
            // The check itself: the same title moved over a disc is a fault, on either side.
            let left = g.iter().fold(f32::MAX, |a, g| a.min(g.0));
            let right = g.iter().fold(0.0_f32, |a, g| a.max(g.1));
            let moved =
                |by: f32| -> Vec<_> { g.iter().map(|g| (g.0 + by, g.1 + by, g.2, g.3)).collect() };
            let over_back =
                title_fault(&moved(66.0 - left), w).expect("a title over the back disc is a fault");
            assert!(over_back.contains("back disc"), "{over_back}");
            let over_share = title_fault(&moved(w - 66.0 - right), w)
                .expect("a title over the share disc is a fault");
            assert!(over_share.contains("share disc"), "{over_share}");
        }
    }
}

#[test]
fn a_short_person_name_is_not_cut_in_the_bar() {
    // "Mara Brandt" has room in a 1100 pt window: the Mac shows it whole (the tail ellipsis is only for names that do not fit).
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
    let g = bar_glyphs(&list, 0.0..=52.0);
    let right = g.iter().fold(0.0_f32, |a, g| a.max(g.1));
    assert!(right > 94.0 + 60.0, "the name reaches {right}: cut short");
}
