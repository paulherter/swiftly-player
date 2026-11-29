//! **Subtitles stay above the controls** (`SubtitleOverlay.lift` on Apple, r12-r8 on Android phone and TV).
//!
//! While the bottom controls are on screen the lowest subtitle line must stay clear of the seek bar. The rule is one
//! number: how far from the bottom edge of the picture the subtitles must stand. A shell measures where its controls
//! start (`controls_top`, from the picture's top edge), and moves the subtitles there with the controls' own curve.

/// The distance from the picture's bottom edge that keeps the subtitles above the controls: `spacing` above their top edge.
/// `base_margin` is the margin the look gives without controls (16 pt, or the raised step); the larger of the two wins, so
/// controls that are lower than the subtitles already stand never move them. `controls_top` below the picture (or not
/// measured yet, `None`) gives the base margin.
#[must_use]
pub fn subtitle_bottom_margin(
    base_margin: f64,
    picture_height: f64,
    controls_top: Option<f64>,
    spacing: f64,
) -> f64 {
    match controls_top {
        Some(top) if top <= picture_height => base_margin.max(picture_height - top + spacing),
        _ => base_margin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_visible_push_the_subtitles_above_the_bar() {
        // 1080 high, bar starts at 960: the subtitles stand 120 + 8 from the bottom, not at the 16 of the look.
        assert_eq!(
            subtitle_bottom_margin(16.0, 1080.0, Some(960.0), 8.0),
            128.0
        );
    }

    #[test]
    fn controls_hidden_or_unmeasured_keep_the_base_margin() {
        assert_eq!(subtitle_bottom_margin(16.0, 1080.0, None, 8.0), 16.0);
        assert_eq!(
            subtitle_bottom_margin(16.0, 1080.0, Some(1200.0), 8.0),
            16.0
        );
    }

    #[test]
    fn a_raised_look_that_is_already_higher_stays() {
        assert_eq!(
            subtitle_bottom_margin(200.0, 1080.0, Some(960.0), 8.0),
            200.0
        );
    }

    // Same number as the Apple rule: lift = max(0, contentBottom - (controlsTop - spacing)) from a margin of 16.
    #[test]
    fn matches_the_apple_lift_formula() {
        let (h, top, spacing, base) = (900.0_f64, 780.0_f64, 12.0_f64, 16.0_f64);
        let content_bottom = h - base;
        let apple_lift = (content_bottom - (top - spacing)).max(0.0);
        assert_eq!(
            subtitle_bottom_margin(base, h, Some(top), spacing),
            base + apple_lift
        );
    }
}
