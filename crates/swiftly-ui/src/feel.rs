//! The Mac app's motion vocabulary and interaction numbers, by their Swift names, so screens use tokens and never
//! literals. The curves are the catalogue's, which takes them from the shared design tokens
//! (`swiftly_design::look_generated::motion`); hover, tooltips and menus come from the A/B/C specs.
//!
//! Every function returns a [`Motion`]; Reduce Motion is applied where the motion is used (`Motion::resolved`).

use crate::anim::Motion;
use swiftly_motion::catalogue::Id;

/// `SwiftlyMotion.quick`: hover and keyboard-focus changes, and every box or menu that closes.
pub fn hover() -> Motion {
    Motion::of(Id::Float)
}
/// `SwiftlyMotion.press`: the press feedback going back; press-in is instant.
pub fn press_release() -> Motion {
    Motion::of(Id::PressRelease)
}
/// `SwiftlyMotion.toggle`: check and active states.
pub fn toggle() -> Motion {
    Motion::of(Id::Toggle)
}
/// `SwiftlyMotion.leap`: expanding sections and the inner pages of a menu.
pub fn leap() -> Motion {
    Motion::of(Id::Leap)
}
/// `Motion.change` (`SwiftlyMotion.standard`): content that changes in place, look colours.
pub fn change() -> Motion {
    Motion::of(Id::Change)
}
/// `SwiftlyMotion.select`: switch knob, segments, alphabet jump.
pub fn select() -> Motion {
    Motion::of(Id::Select)
}
/// `SwiftlyMotion.sheet`: a sheet or the player menu coming in; it leaves with [`sheet_exit`].
pub fn sheet() -> Motion {
    Motion::of(Id::Sheet)
}
/// `Motion.land` (`SwiftlyMotion.land`): something that lands in place.
pub fn land() -> Motion {
    Motion::of(Id::Land)
}
/// `Theme.spring` (`SwiftlyMotion.sheet`): the account picker growing out of the badge.
pub fn account_picker() -> Motion {
    Motion::of(Id::AccountPicker)
}
/// `SwiftlyLook.Motion.page`: sign-in to library.
pub fn page() -> Motion {
    Motion::of(Id::Page)
}
/// `Theme.reveal` (`SwiftlyMotion.standard`): content arriving, neighbours closing a gap.
pub fn reveal() -> Motion {
    Motion::of(Id::Reveal)
}
/// `Theme.timeArrow`: the paging arrows of a row, `easeInOut(0.18)`.
pub fn arrow() -> Motion {
    Motion::of(Id::Arrow)
}
/// `Theme.timePagesPush`: push and pop of detail pages, `easeInOut(0.45)`.
pub fn pages_push() -> Motion {
    Motion::of(Id::PagesPush)
}
/// `timeSectionToOut`: the old section leaves, `easeIn(0.12)`.
pub fn section_out() -> Motion {
    Motion::of(Id::SectionOut)
}
/// `timeSectionFromIn`: the new section arrives, `easeOut(0.22)` after 0.12 s, so both are never visible.
pub fn section_in() -> Motion {
    Motion::of(Id::SectionIn)
}
/// The placeholder pulse: opacity 0.5 to 1, `easeInOut(0.9)` forever, off under Reduce Motion.
pub fn pulse() -> Motion {
    Motion::of(Id::Pulse)
}
/// The Mac tile's picture hover (`SwiftlyMotion.standard`, token `motion.standard`): spring response 0.24, damping 1.0.
pub fn tile_hover() -> Motion {
    Motion::of(Id::TileHover)
}
/// The Mac skeleton's breath (`SwiftlyTokens.Motion.skeleton`, 1.4 s per period): opacity 0.5 to 1, off under Reduce Motion.
pub fn skeleton() -> Motion {
    Motion::of(Id::Skeleton)
}
/// `SwiftUI .default` (bare `withAnimation {}`): spring response 0.55, damping 1.0.
pub fn default_spring() -> Motion {
    Motion::of(Id::Default)
}
/// Player controls fading in (`SwiftlyMotion.select`).
pub fn controls_in() -> Motion {
    Motion::of(Id::ControlsIn)
}
/// Player controls fading out (`SwiftlyMotion.emphasized`).
pub fn controls_out() -> Motion {
    Motion::of(Id::ControlsOut)
}
/// A player layer opening or closing: `easeOut(0.2)`, `Theme.tokenSelect` (`PlayerScreen.swift:318`).
pub fn player_layer() -> Motion {
    Motion::of(Id::PlayerLayer)
}
/// The press of a play or gift button: `easeOut(0.15)`.
pub fn press_fast() -> Motion {
    Motion::of(Id::PressFast)
}
/// `SwiftlyMotion.menu` on the Mac: a box at the click or a drop-down opening; it closes with [`hover`] (`quick`).
pub fn menu() -> Motion {
    Motion::of(Id::Menu)
}
/// `SwiftlyMotion.sheetExit`: a sheet or the player menu leaving.
pub fn sheet_exit() -> Motion {
    Motion::of(Id::SheetExit)
}
/// `SwiftlyMotion.section`: the content of a sidebar section arriving.
pub fn section() -> Motion {
    Motion::of(Id::Section)
}
/// `SwiftlyMotion.blurIn`: the veil above a scrolled page.
pub fn veil() -> Motion {
    Motion::of(Id::Veil)
}
/// A picture fading in over its placeholder (`Shared/Picture.swift`).
pub fn picture() -> Motion {
    Motion::of(Id::Picture)
}
/// The motion of any catalogue entry (screens that need a one-off Mac curve by id).
pub fn of(id: Id) -> Motion {
    Motion::of(id)
}
/// A catalogue entry with a start lag (the staggered rows of the account switch use the curve of the entry, delayed per row).
pub fn of_delayed(id: Id, lag: f64) -> Motion {
    Motion::Curve(id.curve().delayed(lag))
}
/// Placeholder pulse low end of the opacity.
pub const PULSE_LOW: f32 = 0.5;

/// Seconds a picture takes to fade in over its placeholder ([`picture`]).
pub const PICTURE_SECONDS: f64 = swiftly_design::look_generated::motion::SELECT.response;
/// Seconds of `timeArrow`.
pub const ARROW_SECONDS: f64 = 0.18;
/// Seconds of `timePagesPush`.
pub const PAGES_PUSH_SECONDS: f64 = 0.45;
/// Seconds of the placeholder pulse.
pub const PULSE_SECONDS: f64 = 0.9;

// ---- Hover, press, focus -------------------------------------------------------------------------------------------

/// Scale of a tile, card or button under the pointer (`swiftlyHoverGrow`: the whole view, picture and caption together).
/// Source: `SwiftlyDesign/Parts/Tile.swift` `padHoverScale`, known.
pub const HOVER_TILE_SCALE: f32 = 1.025;
/// Alpha of the white wash under a pointer on a control that does not grow (tabs, small glyphs, glass).
/// Source: `SwiftlyDesign/SwiftlyMotion.swift` `MacHoverWash`, known.
pub const HOVER_WASH_ALPHA: f32 = 0.07;
/// Alpha of the white hover/pressed-row/focus surface (`Theme.hoverArea`). Source: `colour/hoverArea`, known.
pub const HOVER_SURFACE_ALPHA: f32 = 0.06;
/// Corner radius of the hover surface of rows and buttons; sidebar rows use [`SIDEBAR_HOVER_RADIUS`]. Source: D section 5.
pub const HOVER_SURFACE_RADIUS: f32 = 10.0;
/// Corner radius of the sidebar row hover surface. Source: D section 5, known.
pub const SIDEBAR_HOVER_RADIUS: f32 = crate::corner::SIDE_ROW;
/// Milliseconds the pointer rests on a tile before it asks the server (prefetch hint). Source: `MacComponents.swift:441-446`, known.
pub const HOVER_REST_MS: f64 = 150.0;
/// Scale of a pressed button or tile (`SwiftlyTokens.State.pressedScale`); it does not dim (`pressedOpacity` is 1).
pub const PRESS_BUTTON_SCALE: f64 = 0.97;
/// Opacity of the primary button while pressed (`SwiftlyTokens.State.pressedPrimary`).
pub const PRESS_PRIMARY_OPACITY: f64 = 0.75;
/// Opacity of an action-row field's glyph and word while pressed (`SwiftlyTokens.State.pressedDim`).
pub const PRESS_FIELD_OPACITY: f64 = 0.55;
/// Opacity of a `PressText` while pressed. Source: `Shared/Style.swift:105-112`, known.
pub const PRESS_TEXT_OPACITY: f64 = 0.6;
/// Alpha of the surface of a row under the pointer; pressed it is [`PRESS_ROW_GAIN`] times as strong.
/// Source: `SwiftlyDesign/Parts/Button.swift` `SwiftlyWashPressStyle`, known.
pub const PRESS_ROW_ALPHA: f32 = 0.06;
/// How much stronger the surface of a pressed row is than under the pointer. Source: `SwiftlyWashPressStyle.wash`, known.
pub const PRESS_ROW_GAIN: f64 = 1.6;
/// Alpha of the surface of a held row of a settings list: the wash of the row and the veil of the button around it, each
/// `surface.hover`. Source: `SwiftlyDesign/Parts/Row.swift` (`lit`, `SwiftlyRowPressStyle.veil`), known.
pub const PRESS_LIST_ROW_ALPHA: f32 =
    1.0 - (1.0 - HOVER_SURFACE_ALPHA) * (1.0 - HOVER_SURFACE_ALPHA);
/// Scale of a held row of a settings list under the pointer. Source: `SwiftlyDesign/Parts/Row.swift` `RowFace`, known.
pub const PRESS_LIST_ROW_SCALE: f64 = 0.985;
/// Opacity of a disabled control. Source: estimated (the Mac code dims per control; measure and split when known).
pub const DISABLED_OPACITY: f64 = 0.4;
/// Width (pt) of the keyboard focus ring. Source: estimated (the Mac replaces the ring by the hover surface; Windows and
/// Linux need a visible ring for keyboard users).
pub const FOCUS_RING_WIDTH: f32 = 2.0;

// ---- Tooltips and menus ---------------------------------------------------------------------------------------------

/// Seconds of hover before a tooltip shows. Source: `PlayerLayers.swift:97` "tooltip after 0.5 hover" (C section C3), known.
pub const TOOLTIP_DELAY_MS: f64 = 500.0;
/// Seconds of rest before a native `.help` tag shows on the Mac: `NSInitialToolTipDelay`, 1000 ms by default (Macworld, "Make tooltips
/// appear faster"; community source, other posts say 1500 or 2000). The player's own tooltip uses [`TOOLTIP_DELAY_MS`].
pub const NATIVE_TOOLTIP_DELAY_MS: f64 = 1000.0;
/// Separates label and key in a tooltip text: the Mac player's keyed tooltip (`draw_key_tooltip` in `ui.rs`).
pub const TOOLTIP_KEY_SEP: char = '\u{1f}';
/// Tooltip font size and weight: 12 medium. Source: C spec `IconButton`, known.
pub const TOOLTIP_FONT: (f32, u16) = (12.0, 500);
/// Tooltip padding (horizontal, vertical). Source: C spec, known.
pub const TOOLTIP_PAD: (f32, f32) = (9.0, 5.0);
/// Tooltip corner radius. Source: C spec, known.
pub const TOOLTIP_RADIUS: f32 = 7.0;
/// Tooltip offset from the top left of its anchor: x 4, and 10 pt above the anchor's bottom edge (the Mac's `y 46` on a
/// 56 pt button). Source: C spec `offset (4,46)`, generalised.
pub const TOOLTIP_OFFSET: (f32, f32) = (4.0, -10.0);
/// Shadow of a raised panel: black 0.5, radius 9, y 6. Source: `PlayerLayers.swift:114`, known.
pub const PANEL_SHADOW: (f32, f32, f32) = (0.5, 9.0, 6.0);
/// Scale a drop-down grows from about the corner that touches its button, and shrinks back to.
/// Source: `SwiftlyDesign/Parts/MenuHost.swift`, known.
pub const PANEL_EXPAND_SCALE: f32 = 0.94;
/// Scale a box at the click grows from about the point of the click; closing it only fades.
/// Source: `motion.menu` on the desktop, `SwiftlyDesign/Parts/Sheet.swift` `MenuAtPointer`, known.
pub const BOX_EXPAND_SCALE: f32 = 0.96;
/// Width of the choice dropdown (season, filter, sort). Source: `MacComponents.swift:1375-1470`, known.
pub const DROPDOWN_WIDTH: f32 = 190.0;
/// Corner radius of a menu or dropdown panel. Source: estimated (Mac `leap` panels use 12; native menus 10).
pub const MENU_RADIUS: f32 = 12.0;
/// Corner radius of a lit row in such a panel: its rows are 28 high, the soft 16 of a full row would make them pills.
pub const MENU_ITEM_RADIUS: f32 = crate::corner::SMALL;
/// Height of one menu row. Source: estimated from the native menu (AppKit rows are 22 pt, ours 28 for pointer + touch).
pub const MENU_ROW_HEIGHT: f32 = 28.0;
/// Gap between a menu and its button. Source: `MacComponents.swift:1375` "y 38" on a 34 pt chip, so 4 pt.
pub const MENU_GAP: f32 = 4.0;
/// Margin kept between a menu and the window edge. Source: estimated.
pub const MENU_EDGE_MARGIN: f32 = 8.0;
