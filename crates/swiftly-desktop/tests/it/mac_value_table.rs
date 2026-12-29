//! The value table of the desktop motion, pinned on both sides. One side is read from today's app (`Packages/SwiftlyDesign`,
//! `Sources/Shared`, the Swift text must still be there); the other is the value the Rust code runs with. If either side
//! moves, this fails: a change of the app must be taken over on purpose, and a desktop value cannot drift away from it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use swiftly_motion::catalogue::Id;
use swiftly_motion::curve::{Curve, Ease};
use swiftly_motion::profile::{Glide, Os, ScrollTuning};
use swiftly_motion::{scroll, swift_tokens, tuning};
use swiftly_ui::feel;
use swiftly_ui::nav::tuning as nav;

fn app(file: &str) -> String {
    let root = common::manifest_dir().join("../..");
    std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The app's side: (file, text that must stand in it). Everything the desktop page, panel and section motion copies.
const APP_TEXT: &[(&str, &str)] = &[
    // The roles and their numbers: one table for every device (`SwiftlyMotion.look(for:)`).
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let quick = MotionRole(name: \"motion.quick\", kind: .spring, response: 0.12, damping: 1.0, exit: nil, scale: nil, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let press = MotionRole(name: \"motion.press\", kind: .spring, response: 0.14, damping: 1.0, exit: 0.14, scale: nil, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let leap = MotionRole(name: \"motion.leap\", kind: .spring, response: 0.22, damping: 1.0, exit: nil, scale: nil, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let standard = MotionRole(name: \"motion.standard\", kind: .spring, response: 0.24, damping: 1.0, exit: nil, scale: nil, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let section = MotionRole(name: \"motion.section\", kind: .spring, response: 0.2, damping: 1.0, exit: nil, scale: 0.995, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let sheet = MotionRole(name: \"motion.sheet\", kind: .spring, response: 0.38, damping: 1.0, exit: 0.21, scale: nil, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let page = MotionRole(name: \"motion.page\", kind: .spring, response: 0.18, damping: 1.0, exit: nil, scale: nil, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let push = MotionRole(name: \"motion.push\", kind: .spring, response: 0.3, damping: 1.0, exit: nil, scale: nil, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "static let menu = MotionRole(name: \"motion.menu\", kind: .spring, response: 0.22, damping: 1.0, exit: nil, scale: 0.94, curve: nil, duration: 0.0",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensLook.generated.swift",
        "desktop: MotionOverride(response: 0.16, scale: 0.96)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/SwiftlyMotion.swift",
        "case .sheet: return L.sheet",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/SwiftlyMotion.swift",
        "public static let quick = animation(.quick)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/SwiftlyMotion.swift",
        "public static let press = animation(.press)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/SwiftlyMotion.swift",
        "public static let sheetExit = animation(.sheet, exit: true)",
    ),
    // Less motion: the design's ease-out in 0.14 s, no travel.
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/SwiftlyMotion.swift",
        "public static let reducedFade: Animation = easeOut(SwiftlyTokens.Motion.reduced.response)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Tokens.generated.swift",
        "static let reduced = MotionToken(response: 0.14, damping: 1.0)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokensPending.swift",
        "static let curveEaseOut = (x1: 0.23, y1: 1.0, x2: 0.32, y2: 1.0)",
    ),
    // A page opens over the ground and closes by fading; nothing slides (`SwiftlyMacPush`).
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/ZoomTransition.swift",
        "static let seconds = SwiftlyLook.Motion.push.response * slow",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/ZoomTransition.swift",
        "static let out = SwiftlyLook.Motion.page.response * slow",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/ZoomTransition.swift",
        "static var fadeIn: Animation { SwiftlyMotion.easeOut(seconds).delay(rest) }",
    ),
    // Only pages over one standing ground (Music) begin earlier; the Player waits for the whole way out.
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/ZoomTransition.swift",
        "static var rest: Double { SwiftlyMacPush.groundStands ? out - lap : out }",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/ZoomTransition.swift",
        "UIView.animate(withDuration: SwiftlyMacZoom.out, delay: 0, options: .curveEaseOut)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/ZoomTransition.swift",
        "UIView.animate(withDuration: SwiftlyMacZoom.seconds, delay: 0, options: .curveEaseInOut)",
    ),
    // The names the pages use.
    (
        "Sources/Shared/Transitions.swift",
        "motionReduced ? fadeReduced : SwiftlyMotion.sheet",
    ),
    (
        "Sources/Shared/Style.swift",
        "motionReduced ? fadeReduced : SwiftlyMotion.leap",
    ),
    (
        "Sources/Shared/Style.swift",
        "motionReduced ? fadeReduced : SwiftlyMotion.section",
    ),
    (
        "Sources/Shared/Style.swift",
        "static let pressRelease: Animation = SwiftlyMotion.press",
    ),
    ("Sources/Shared/Motion.swift", "role(.standard, mac:"),
    (
        "Sources/Shared/Picture.swift",
        "withAnimation(SwiftlyMotion.easeOut(Self.fadeDuration)",
    ),
    // Hover, press and menus.
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/Tile.swift",
        "public static let padHoverScale: CGFloat = 1.025",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Tokens.generated.swift",
        "static let pressedScale = CGFloat(0.97)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Tokens.generated.swift",
        "static let pressedOpacity = CGFloat(1.0)",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/Button.swift",
        "if shown { return SwiftlyPartsTheme.washPressed * 1.6 }",
    ),
    (
        "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/Sheet.swift",
        ".animation(opened ? SwiftlyMotion.menu : SwiftlyMotion.quick, value: opened)",
    ),
    // The paging arrows and the old section fade: the times the app keeps for its desktop windows.
    (
        "Packages/JellyfinKit/Sources/JellyfinKit/FadeTimes.swift",
        "public static let arrows = 0.18",
    ),
    (
        "Packages/JellyfinKit/Sources/JellyfinKit/FadeTimes.swift",
        "public static let pageToOut = 0.12",
    ),
    (
        "Packages/JellyfinKit/Sources/JellyfinKit/FadeTimes.swift",
        "public static let pageFromIn = 0.22",
    ),
];

#[test]
fn the_apps_side_of_the_table_is_still_in_the_sources() {
    for (file, text) in APP_TEXT {
        assert!(
            app(file).contains(text),
            "{file} no longer contains `{text}`: take the new value of the app over (table and Rust)"
        );
    }
}

fn spring(id: Id) -> (f64, f64) {
    let s = id
        .curve()
        .as_spring()
        .unwrap_or_else(|| panic!("{id:?} is not a spring"));
    (round(s.stiffness), round(s.damping))
}

/// A role's `(stiffness, damping)`, read from the Swift token source, not copied.
fn token(name: &str) -> (f64, f64) {
    let (k, c) = swift_tokens::motion_token(&swift_tokens::token_source(), name)
        .unwrap_or_else(|| panic!("token {name} in the token source"))
        .spring();
    (round(k), round(c))
}

/// The `(stiffness, damping)` of a response in seconds without overshoot.
fn settled(response: f64) -> (f64, f64) {
    let w = std::f64::consts::TAU / response;
    (round(w * w), round(2.0 * w))
}

/// Six decimals: the two sides work the same numbers out in a different order.
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// Pages open and close as `SwiftlyMacZoom` does: 0.18 s to the ground, then the content in 0.3 s; closing 0.3 s.
#[test]
fn a_page_opens_over_the_ground_and_closes_by_fading() {
    assert_eq!(Id::TitleGround.curve(), Curve::tween(Ease::Out, 0.18));
    assert_eq!(
        Id::TitleContent.curve(),
        Curve::tween(Ease::DesignOut, 0.3).delayed(0.18)
    );
    assert_eq!(Id::TitleClose.curve(), Curve::tween(Ease::InOut, 0.3));
    // Sign-in to library is a spring of the same 0.18 s (`SwiftlyLook.Motion.page`).
    assert_eq!(spring(Id::Page), settled(0.18));
}

/// The page stack itself (`Nav`) has no counterpart in the app's window. Its numbers are held so none changes by accident.
#[test]
fn the_page_stack_and_the_layer_below() {
    assert_eq!(nav::DESKTOP_PUSH_SECONDS, 0.45);
    assert_eq!(nav::DESKTOP_BELOW_SHIFT, 0.30);
    assert_eq!(nav::DESKTOP_DIM, 0.28);
    assert_eq!(nav::DESKTOP_EDGE_WIDTH, 28.0);
    assert_eq!(nav::DESKTOP_EDGE_ALPHA, 0.45);
    let c = Id::PagesPush.curve();
    assert_eq!(c.settle_seconds(), 0.45);
    // easeInOut (0.42, 0, 0.58, 1): half the distance in half the time, and no overshoot.
    assert!(
        (c.progress(0.225) - 0.5).abs() < 0.01,
        "{}",
        c.progress(0.225)
    );
    assert!(c.progress(0.45) <= 1.0 + 1e-9);
}

#[test]
fn panels_sheets_menus_and_the_section_switch() {
    for (id, name) in [
        (Id::Leap, "leap"),
        (Id::Sheet, "sheet"),
        (Id::AccountPicker, "sheet"),
        (Id::Reveal, "standard"),
        (Id::Change, "standard"),
        (Id::Select, "select"),
        (Id::Land, "emphasizedLand"),
        (Id::ArrivalStack, "emphasized"),
        (Id::Section, "section"),
        (Id::Float, "quick"),
        (Id::PressRelease, "press"),
        (Id::TileHover, "standard"),
    ] {
        assert_eq!(spring(id), token(name), "{id:?} is not motion.{name}");
        // Damping 1: no overshoot anywhere, c = 2 sqrt(k).
        let (k, c) = spring(id);
        assert!((c - 2.0 * k.sqrt()).abs() < 1e-3, "{id:?}: {k} {c}");
    }
    // In a desktop window a menu opens with a response of 0.16 s; a sheet leaves with 0.21 s.
    assert_eq!(spring(Id::Menu), settled(0.16));
    assert_eq!(spring(Id::SheetExit), settled(0.21));
    // The old fade of two sections: a change of section runs on `Section` alone, the rows are held until they are removed.
    assert_eq!(Id::SectionOut.curve().settle_seconds(), 0.12);
    let e = Id::SectionIn.entry();
    assert_eq!(
        (e.delay, Id::SectionIn.curve().settle_seconds()),
        (0.12, 0.22 + 0.12)
    );
    assert_eq!(Id::Arrow.curve().settle_seconds(), 0.18);
    // The panel in and out of the settings page uses the AppKit sheet time (0.2 s) on the desktop.
    assert_eq!(Id::SheetNative.curve().settle_seconds(), 0.2);
}

#[test]
fn hover_press_pictures_and_less_motion() {
    assert_eq!(feel::HOVER_TILE_SCALE, 1.025);
    assert_eq!(feel::PRESS_BUTTON_SCALE, 0.97);
    assert_eq!(feel::PRESS_ROW_GAIN, 1.6);
    // A drop-down grows from 0.94 about its button, a box at the click from 0.96 about the click.
    assert_eq!(feel::PANEL_EXPAND_SCALE, 0.94);
    assert_eq!(feel::BOX_EXPAND_SCALE, 0.96);
    // A picture dissolves in the length of `motion.select`; less motion is the same bezier in 0.14 s.
    assert_eq!(Id::Picture.curve(), Curve::tween(Ease::DesignOut, 0.2));
    assert_eq!(Id::Reduced.curve(), Curve::tween(Ease::DesignOut, 0.14));
}

#[test]
fn scroll_feel_of_the_desktop() {
    // The Mac has no scroll code of its own (plain ScrollView, AppKit momentum); these are the documented public values of that
    // feel: WebKit's re-creation of the AppKit curve, Chromium's Windows notch, UIKit's rubber band. Community grade, not Mac source.
    let w = ScrollTuning::for_os(Os::Windows);
    assert_eq!(w.release, Glide::MacTrackpad);
    assert_eq!(
        (
            tuning::MAC_MOMENTUM_DECAY_FAST,
            tuning::MAC_MOMENTUM_DECAY_SLOW
        ),
        (0.975, 0.91)
    );
    assert_eq!(
        (
            tuning::MAC_MOMENTUM_SLOW_BELOW,
            tuning::MAC_MOMENTUM_STEP_MS
        ),
        (250.0, 8.0)
    );
    assert_eq!(w.velocity_stale_ms, 100.0);
    assert_eq!(w.min_fling_speed, 120.0);
    assert_eq!(w.notch_px, 100.0);
    assert_eq!(w.notch_smoothing_ms, 140.0);
    assert_eq!(w.touchpad_gain, 1.0);
    // Windows and Linux desktop apps never bounce; the Mac and touch do.
    assert!(!w.rubber_band && !w.rail_snaps);
    assert!(ScrollTuning::for_os(Os::MacOs).rubber_band && ScrollTuning::touch().rubber_band);
    assert_eq!(tuning::RUBBER_COEFFICIENT, 0.55);
    assert_eq!(tuning::BACK_SETTLE_SECONDS, 0.45);
    // The rubber band at 100 pt past the edge of a 800 pt viewport: (1 - 1 / (100 x 0.55 / 800 + 1)) x 800 = 51.46 pt.
    assert!(
        (scroll::rubber_band(100.0, 800.0) - 51.46).abs() < 0.1,
        "{}",
        scroll::rubber_band(100.0, 800.0)
    );
    // A poster rail pages with the curve of arriving content (`Theme.reveal`): `motion.standard`, response 0.24.
    assert_eq!(spring(Id::Reveal), token("standard"));
}
