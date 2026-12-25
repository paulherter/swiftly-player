//! The large button of a title page on the desktop in the states the Mac app shows it in, measured on its pictures.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::detail_screen::DetailScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_desktop::series_screen::SeriesScreen;
use swiftly_layout::Size;
use swiftly_render::RgbaImage;
use swiftly_ui::{Cx, Env, Idiom};

const SCALE: f32 = 2.0;

fn env() -> Env {
    Env::new(Size::new(1280.0, 800.0), SCALE, Idiom::Desktop)
}

/// A series page that has settled: the button's frame in pixels and the picture.
fn series(scenario: Scenario) -> (SeriesScreen, [usize; 4], RgbaImage) {
    let mut s = SeriesScreen::new(env(), Cx::deterministic(), scenario);
    s.open(0.0);
    let mut now = 0.0;
    for _ in 0..80 {
        now += 16.0;
        let _ = s.frame(now);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let (list, _) = s.frame(now + 16.0);
    let img = s.render_software(&list);
    let at = s.frame_of("play").expect("the button");
    let px = at.map(|v| (v * SCALE).round() as usize);
    (s, px, img)
}

/// The columns of the button (from its left edge) that hold something darker than its white fill.
fn dark_columns(img: &RgbaImage, [x, y, w, h]: [usize; 4]) -> Vec<usize> {
    (40..w - 40)
        .filter(|dx| (y + 20..y + h - 20).any(|y| img.pixel(x + dx, y)[0] < 128))
        .collect()
}

/// While a series loads the button is white with the triangle alone (`series_desktop_loading`: the triangle is 12 pt wide and
/// stands 5.75 pt left of the middle); a screen reader still hears that it loads.
#[test]
fn a_loading_series_has_a_button_without_a_word() {
    let (s, at, img) = series(Scenario::Loading);
    assert!(!s.vm().button().label_ready);
    let dark = dark_columns(&img, at);
    let (from, to) = (*dark.first().expect("a triangle"), *dark.last().unwrap());
    assert!(to - from <= 32, "only the triangle: {from}..{to}");
    let middle = (from + to) as f32 / 2.0 - at[2] as f32 / 2.0;
    assert!(
        (middle + 11.5).abs() <= 3.0,
        "the triangle stands {middle} px from the middle"
    );
    let said = format!("{:?}", s.a11y_nodes());
    assert!(said.contains(swiftly_l10n::tr("Lädt…")), "{said}");

    // With the label known the word is there.
    let (s, at, img) = series(Scenario::Ready);
    assert!(s.vm().button().label_ready);
    let dark = dark_columns(&img, at);
    assert!(dark.last().unwrap() - dark[0] > 100, "{dark:?}");
}

/// A series without an episode to play has the grey button with quiet words (`series_desktop_offline`: 26, 26, 29 under 154);
/// a film's button is white from the first frame, also before it can play.
#[test]
fn a_series_without_an_episode_has_a_grey_button() {
    let near = |is: [u8; 4], want: [u8; 3]| {
        is.iter()
            .zip(want)
            .all(|(a, b)| (i16::from(*a) - i16::from(b)).abs() <= 3)
    };
    let (s, [x, y, w, h], img) = series(Scenario::Offline);
    assert!(!s.vm().button().enabled);
    let fill = img.pixel(x + 60, y + h / 2);
    assert!(near(fill, [26, 26, 29]), "the fill: {fill:?}");
    let word = (x + 40..x + w - 40)
        .flat_map(|x| (y + 20..y + h - 20).map(move |y| (x, y)))
        .map(|(x, y)| img.pixel(x, y)[0])
        .max()
        .unwrap();
    assert!((145..=160).contains(&word), "the words: {word}");

    let mut film = DetailScreen::new(env(), Cx::deterministic(), Scenario::Loading);
    film.open(0.0);
    let mut now = 0.0;
    for _ in 0..80 {
        now += 16.0;
        let _ = film.frame(now);
    }
    let (list, _) = film.frame(now + 16.0);
    let img = film.render_software(&list);
    let [x, y, _, h] = film
        .frame_of("play")
        .expect("the film's button")
        .map(|v| (v * SCALE).round() as usize);
    let fill = img.pixel(x + 60, y + h / 2);
    assert!(fill.iter().all(|v| *v >= 240), "a film: {fill:?}");
}
