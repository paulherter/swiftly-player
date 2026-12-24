//! The "Untertitel" settings page on the desktop: rendered once so the picture can be read (set `SWIFTLY_TEST_PNG_DIR`).

use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

#[test]
fn the_subtitle_look_page_renders_with_the_preview_standing_on_its_bottom_gap() {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = SettingsScreen::new(env, Cx::deterministic(), true);
    s.open_page("subtitles");
    let mut now = 0.0;
    for _ in 0..40 {
        now += 1000.0 / 60.0;
        let _ = s.frame(now);
    }
    let (list, _) = s.frame(now + 1.0);
    let img = s.render_software(&list);
    assert_eq!((img.width, img.height), (1280, 800));
    if let Some(dir) = std::env::var_os("SWIFTLY_TEST_PNG_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        img.write_png(&std::path::PathBuf::from(dir).join("subtitle-look-page.png"))
            .unwrap();
    }
    // The preview text: two white lines; its outline copies sit right around it (they once wrapped into a second line).
    let px = |x: usize, y: usize| {
        [
            img.pixels[(y * img.width + x) * 4],
            img.pixels[(y * img.width + x) * 4 + 1],
            img.pixels[(y * img.width + x) * 4 + 2],
        ]
    };
    // The picture stands at the left of the right column, beside the profile's list (F-346), and ends above 400: the rows of
    // the page stand under it (F-360).
    let rows = |test: &dyn Fn([u8; 3]) -> bool| -> Option<(usize, usize)> {
        let hit: Vec<usize> = (100..400)
            .filter(|y| (450..866).any(|x| test(px(x, *y))))
            .collect();
        Some((*hit.first()?, *hit.last()?))
    };
    let white = rows(&|p| p.iter().all(|c| *c > 235)).expect("preview text");
    let black = rows(&|p| p.iter().all(|c| *c < 6)).expect("outline");
    eprintln!("white rows {white:?}, black rows {black:?}");
    // Two short lines (the Apple sample), not a wrapped third. In Onest, the default face since 18.12., the two lines span
    // 76 px; a third line would make them over 120.
    assert!(
        white.1 - white.0 < 100,
        "two lines of text, not three ({white:?})"
    );
    assert!(
        black.0 + 4 >= white.0 && black.1 <= white.1 + 4,
        "the outline hugs the text: white {white:?}, black {black:?}"
    );
}

fn open_subtitles(w: f32, h: f32, scale: f32) -> SettingsScreen {
    let env = Env::new(Size::new(w, h), scale, Idiom::Desktop);
    let mut s = SettingsScreen::new(env, Cx::deterministic(), true);
    s.open_page("subtitles");
    let mut now = 0.0;
    for _ in 0..40 {
        now += 1000.0 / 60.0;
        let _ = s.frame(now);
    }
    let _ = s.frame(now + 1.0);
    s
}

/// F-360: the page is about 800 pt wide beside the profile's list, too narrow for two columns of 420. As on the Mac the
/// picture then stands over the rows, and the strips of Größe, Farbe, Rand and Position all stay beside their titles; squeezed
/// into a second column, Größe and Rand slid under theirs and the other two did not. In a wide window there are two columns.
#[test]
fn the_page_is_one_column_where_two_do_not_fit() {
    let narrow = open_subtitles(1220.5, 640.0, 1.25);
    let wide = open_subtitles(1920.0, 1080.0, 1.0);
    let at = |s: &SettingsScreen, k: &str| s.frame_of(k).unwrap_or_else(|| panic!("{k}"));
    for (s, name) in [(&narrow, "narrow"), (&wide, "wide")] {
        // Beside its title a strip ends at the card's right edge, under it it starts at the left one.
        let ends = [
            "sub.size.3",
            "sub.colour.2",
            "sub.outline.2",
            "sub.position.1",
        ]
        .map(|k| {
            let [x, _, w, _] = at(s, k);
            x + w
        });
        assert!(
            ends.iter().all(|e| (e - ends[0]).abs() < 1.0),
            "{name}: a strip slid under its title: {ends:?}"
        );
    }
    // One column: the group starts at the page's left margin, under the picture; two columns: right of the picture.
    let list = 420.0;
    let (n, w) = (at(&narrow, "sub.file"), at(&wide, "sub.file"));
    assert!((n[0] - list - 28.0).abs() < 2.0, "one column: {n:?}");
    assert!(w[0] > list + 28.0 + 420.0, "two columns: {w:?}");
    // The picture is 420 wide and 16:9, the rows begin under it.
    assert!(at(&narrow, "sub.style")[1] > 420.0 * 9.0 / 16.0);
}

/// The sample picture has its room from the start: a page filled with posters and icons no longer takes it away.
#[test]
fn the_preview_picture_survives_a_full_image_page() {
    let cx = swiftly_desktop::frame_surface::app_cx();
    let block = vec![40_u8; 256 * 256 * 4];
    while cx.add_image(256, 256, &block).is_some() {}
    let small = vec![40_u8; 8 * 8 * 4];
    while cx.add_image(8, 8, &small).is_some() {}
    assert!(
        swiftly_desktop::settings_pages::preview_picture(&cx).is_some(),
        "no room for the preview picture on a full page"
    );
}
