//! The saved subtitle look (`utAussehen`) as the numbers the engine draws with. One mapping for Windows and Linux:
//! the text is `picture height * 0.0625 * 0.78 * size step` tall (the Apple overlay's rule), the outline is a share
//! of the text, the bottom margin is 16 points plus 7 % of the height when raised.

use swiftly_playback::engine::SubtitleTextStyle;
use swiftly_support::subtitle::{
    BoxOpacity, Colour, Outline, Position, Size, Style, SubtitleLook, base_scale,
};

/// The family libass finds in the bundled `Inter-SemiBold.ttf` (the same file the Apple apps ship).
pub const FONT: &str = "Inter 18pt SemiBold";

/// The short side of the screen in points as the app was told (`SwiftlyApp`'s `NSScreen`/`UIScreen` bounds): 0 until known.
static SCREEN_MIN_PT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Tells the style the size of the monitor the window is on (logical points).
pub fn set_screen_pt(width: f32, height: f32) {
    let short = width.min(height).max(0.0);
    SCREEN_MIN_PT.store(short.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// What the sample text on the subtitle page is sized against (`SubtitleStyle.previewHeight`: the screen's short side, so
/// "Normal" is as big on the page as in the player). `SWIFTLY_SCREEN_PT=WxH` names a screen for the live pictures, whose
/// virtual screen is the window; without a known screen the window's own height stands in.
pub fn screen_pt(window_w: f32, window_h: f32) -> f64 {
    if let Some((w, h)) = std::env::var("SWIFTLY_SCREEN_PT")
        .ok()
        .and_then(|v| v.split_once('x').map(|(a, b)| (a.to_owned(), b.to_owned())))
        .and_then(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?)))
    {
        return w.min(h);
    }
    let known = f32::from_bits(SCREEN_MIN_PT.load(std::sync::atomic::Ordering::Relaxed));
    sample_height(known, crate::desk::ui_factor(), window_w.min(window_h))
}

/// The height the sample text is sized against, in the points of its page: the short side of the screen (`known`, 0 until the
/// window is on one), or the window's (`window`, already in the page's points). The page is drawn `factor` larger (the chosen
/// interface size) and the player's subtitle is not, so the screen counts that much less.
fn sample_height(known: f32, factor: f32, window: f32) -> f64 {
    if known > 1.0 {
        f64::from(known / factor.max(0.1))
    } else {
        f64::from(window)
    }
}

/// A monitor of `px` pixels in the points of a window drawn at `scale`. The window's own scale, not the monitor's: Wayland
/// rounds the monitor's up (2 on a screen at 150 %).
pub fn monitor_pt(px: (u32, u32), scale: f64) -> (f32, f32) {
    let k = scale.max(0.1);
    ((f64::from(px.0) / k) as f32, (f64::from(px.1) / k) as f32)
}

/// The height in points of the picture on screen: the source (aspect `source`, if known) fitted into a window of
/// `window` points; the whole window height when the source is not known yet. Letterbox bars are not part of it.
pub fn picture_pt(window: (f32, f32), source: Option<(u32, u32)>) -> f64 {
    let (w, h) = (f64::from(window.0.max(1.0)), f64::from(window.1.max(1.0)));
    match source {
        Some((sw, sh)) if sw > 0 && sh > 0 => h.min(w * f64::from(sh) / f64::from(sw)),
        _ => h,
    }
}

/// The part of the picture that is on screen, in points of a window of `window` points: x, y, width and height. Fitted,
/// the picture stands in the middle and the bars beside it are not part of it; filled (or while the source size is not
/// known) it reaches every edge, so the window's own edges count. All of a subtitle line is measured from this
/// (`visible` in `SubtitleOverlay.show`).
pub fn visible_picture(
    window: (f32, f32),
    source: Option<(u32, u32)>,
    fill: bool,
) -> (f32, f32, f32, f32) {
    match source {
        Some((sw, sh)) if !fill && sw > 0 && sh > 0 => {
            let h = picture_pt(window, source) as f32;
            let w = (h * sw as f32 / sh as f32).min(window.0);
            ((window.0 - w) / 2.0, (window.1 - h) / 2.0, w, h)
        }
        _ => (0.0, 0.0, window.0, window.1),
    }
}

/// **"Wie im System"** (`SubtitleOverlay.systemLook`): the look the system's caption settings give. Neither Linux nor
/// Windows lets an app read a caption look (Windows has only the Settings page for its own players, GNOME and KDE have
/// none), so the desktop takes the Windows "Default" caption style, which is also Apple's default: normal size, white,
/// no edge and no shadow, on a box of black at 50 %. The position stays the saved one. Documented difference from Apple,
/// where the system look is read live.
pub fn system_look(saved: &SubtitleLook) -> SubtitleLook {
    SubtitleLook {
        size: Size::Normal,
        colour: Colour::White,
        outline: Outline::Off,
        shadow: false,
        background: true,
        box_opacity: BoxOpacity::Medium,
        ..*saved
    }
}

/// The look that is drawn: the saved one, or the system's when the style says so.
pub fn effective_look(saved: &SubtitleLook) -> SubtitleLook {
    if saved.style == Style::System {
        system_look(saved)
    } else {
        *saved
    }
}

/// The look the engine draws. `picture_pt` is the picture's height in points ([`picture_pt`]): the 16 point margin
/// is measured above the picture's bottom edge at the window's UI scale.
pub fn style_of(saved: &SubtitleLook, picture_pt: f64) -> SubtitleTextStyle {
    let look = &effective_look(saved);
    SubtitleTextStyle {
        font: FONT.to_owned(),
        text_share: base_scale::PICTURE_SHARE * look.text_scale_percent(base_scale::DESKTOP) as f64
            / 100.0,
        colour: look.colour.rgb(),
        outline_em: look.outline.thickness() as f64 / 100.0,
        shadow: look.shadow,
        background: look.background,
        box_alpha: look.box_opacity.alpha(),
        margin_px: 16.0,
        picture_pt,
        margin_share: if look.position == Position::Raised {
            0.07
        } else {
            0.0
        },
        keep_file_style: look.keep_file_style,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_support::subtitle::{Colour, Outline, Size};

    /// F-303: the sample is sized against the screen like the Mac's (`previewHeight`): 54.45 pt on a screen 1117 high, whatever
    /// the window. Only a window that is on no screen yet stands in for it.
    #[test]
    fn the_sample_is_sized_against_the_screen_not_the_window() {
        let look = SubtitleLook::default();
        let points = |screen: f64| look.preview_points(screen, base_scale::IPAD_MAC);
        let mac = monitor_pt((3456, 2234), 2.0);
        assert_eq!(mac, (1728.0, 1117.0));
        assert!((points(sample_height(mac.1, 1.0, 868.0)) - 54.45).abs() < 0.01);
        assert!((points(sample_height(0.0, 1.0, 868.0)) - 42.315).abs() < 0.01);
        // 4K at 150 %: 1440 points, not the 1080 of a rounded scale.
        assert_eq!(monitor_pt((3840, 2160), 1.5), (2560.0, 1440.0));
        // A larger interface draws the page larger, the subtitle in the player stays.
        assert!((sample_height(1000.0, 1.25, 868.0) - 800.0).abs() < 0.01);
    }

    #[test]
    fn the_default_look_is_the_apple_default() {
        let s = style_of(&SubtitleLook::STANDARD, 0.0);
        assert!((s.text_share - 0.0625 * 0.78).abs() < 1e-9);
        assert_eq!(
            (
                s.colour,
                s.outline_em,
                s.shadow,
                s.background,
                s.margin_share
            ),
            (0xFFFFFF, 0.03, false, true, 0.0)
        );
        assert!(s.keep_file_style);
    }

    #[test]
    fn the_default_box_is_black_at_half() {
        assert_eq!(style_of(&SubtitleLook::STANDARD, 0.0).box_alpha, 128);
    }

    #[test]
    fn like_the_system_ignores_the_own_look_but_keeps_the_position() {
        let own = SubtitleLook {
            size: Size::Huge,
            colour: Colour::Yellow,
            outline: Outline::Thin,
            shadow: true,
            position: Position::Raised,
            style: Style::System,
            ..SubtitleLook::default()
        };
        let s = style_of(&own, 0.0);
        assert_eq!(
            (
                s.colour,
                s.outline_em,
                s.shadow,
                s.background,
                s.margin_share
            ),
            (0xFFFFFF, 0.0, false, true, 0.07)
        );
        assert!((s.text_share - 0.0625 * 0.78).abs() < 1e-9);
        // The own look is untouched when the style is "Eigener".
        let own = SubtitleLook {
            style: Style::Own,
            ..own
        };
        assert_eq!(effective_look(&own), own);
    }

    #[test]
    fn every_field_of_the_look_reaches_the_style() {
        let look = SubtitleLook {
            size: Size::Huge,
            colour: Colour::Yellow,
            outline: Outline::Thin,
            shadow: true,
            background: true,
            position: Position::Raised,
            keep_file_style: false,
            ..SubtitleLook::default()
        };
        let s = style_of(&look, 0.0);
        assert!(
            (s.text_share - 0.0625 * 1.13).abs() < 1e-9,
            "113 percent on the desktop base: {}",
            s.text_share
        );
        assert_eq!(
            (s.colour, s.outline_em, s.shadow, s.background),
            (0xFFE45C, 0.02, true, true)
        );
        assert_eq!(
            (s.margin_px, s.margin_share, s.keep_file_style),
            (16.0, 0.07, false)
        );
    }

    #[test]
    fn the_picture_height_is_the_fitted_source_in_points() {
        assert_eq!(picture_pt((1280.0, 720.0), None), 720.0);
        assert_eq!(picture_pt((1280.0, 720.0), Some((1920, 1080))), 720.0);
        // 2.39:1 in a 16:9 window: bars above and below, the picture is 1280 / 2.39 tall.
        assert!((picture_pt((1280.0, 720.0), Some((1912, 800))) - 535.6).abs() < 0.1);
        // A tall window: the picture is as wide as the window.
        assert_eq!(picture_pt((500.0, 2000.0), Some((1000, 500))), 250.0);
        assert_eq!(style_of(&SubtitleLook::STANDARD, 535.6).picture_pt, 535.6);
    }

    #[test]
    fn the_visible_picture_is_the_fitted_one_or_the_window() {
        let window = (1600.0, 900.0);
        assert_eq!(
            visible_picture(window, Some((1440, 1080)), false),
            (200.0, 0.0, 1200.0, 900.0)
        );
        assert_eq!(
            visible_picture((1280.0, 800.0), Some((1920, 1080)), false),
            (0.0, 40.0, 1280.0, 720.0)
        );
        for (source, fill) in [
            (Some((1440, 1080)), true),
            (None, false),
            (Some((0, 0)), false),
        ] {
            assert_eq!(
                visible_picture(window, source, fill),
                (0.0, 0.0, 1600.0, 900.0)
            );
        }
    }
}
