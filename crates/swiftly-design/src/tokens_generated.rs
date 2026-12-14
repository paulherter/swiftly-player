// @generated. Do not edit by hand.
//! Semantic tokens, named by role. Same values as `Tokens.generated.swift` and `Tokens.kt`.
//!
//! `color` is one value for every layout set; `touch`, `desktop` and `tv` hold spacing, radius, size, state,
//! type, motion and shadow tokens (the iPhone value is the base, the other sets override it).

/// Colours, one value for every layout set (the app is dark only).
pub mod color {
    /// `surface.base`.
    pub const SURFACE_BASE: crate::types::Colour = crate::types::Colour { r: 0.039215688, g: 0.039215688, b: 0.043137256, a: 1.0, rgba8: 0x0A0A0BFF };
    /// `surface.group`.
    pub const SURFACE_GROUP: crate::types::Colour = crate::types::Colour { r: 0.07450981, g: 0.07450981, b: 0.078431375, a: 1.0, rgba8: 0x131314FF };
    /// `surface.control`.
    pub const SURFACE_CONTROL: crate::types::Colour = crate::types::Colour { r: 0.101960786, g: 0.101960786, b: 0.10980392, a: 1.0, rgba8: 0x1A1A1CFF };
    /// `surface.raised`.
    pub const SURFACE_RAISED: crate::types::Colour = crate::types::Colour { r: 0.13725491, g: 0.13725491, b: 0.14901961, a: 1.0, rgba8: 0x232326FF };
    /// `surface.pressed`.
    pub const SURFACE_PRESSED: crate::types::Colour = crate::types::Colour { r: 0.17254902, g: 0.17254902, b: 0.1882353, a: 1.0, rgba8: 0x2C2C30FF };
    /// `surface.selected`.
    pub const SURFACE_SELECTED: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.078431375, rgba8: 0xFFFFFF14 };
    /// `surface.translucent`.
    pub const SURFACE_TRANSLUCENT: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.078431375, rgba8: 0xFFFFFF14 };
    /// `surface.hover`.
    pub const SURFACE_HOVER: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.05882353, rgba8: 0xFFFFFF0F };
    /// `surface.focus`.
    pub const SURFACE_FOCUS: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.12156863, rgba8: 0xFFFFFF1F };
    /// `surface.overlay`.
    pub const SURFACE_OVERLAY: crate::types::Colour = crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.5019608, rgba8: 0x00000080 };
    /// `surface.mark`.
    pub const SURFACE_MARK: crate::types::Colour = crate::types::Colour { r: 0.09019608, g: 0.09411765, b: 0.105882354, a: 1.0, rgba8: 0x17181BFF };
    /// `text.primary`.
    pub const TEXT_PRIMARY: crate::types::Colour = crate::types::Colour { r: 0.9607843, g: 0.9607843, b: 0.96862745, a: 1.0, rgba8: 0xF5F5F7FF };
    /// `text.secondary`.
    pub const TEXT_SECONDARY: crate::types::Colour = crate::types::Colour { r: 0.7058824, g: 0.7058824, b: 0.7254902, a: 1.0, rgba8: 0xB4B4B9FF };
    /// `text.tertiary`.
    pub const TEXT_TERTIARY: crate::types::Colour = crate::types::Colour { r: 0.6039216, g: 0.6039216, b: 0.6117647, a: 1.0, rgba8: 0x9A9A9CFF };
    /// `text.on-accent`.
    pub const TEXT_ON_ACCENT: crate::types::Colour = crate::types::Colour { r: 0.023529412, g: 0.07058824, b: 0.07058824, a: 1.0, rgba8: 0x061212FF };
    /// `accent.selection`.
    pub const ACCENT_SELECTION: crate::types::Colour = crate::types::Colour { r: 0.3137255, g: 0.8352941, b: 0.85490197, a: 1.0, rgba8: 0x50D5DAFF };
    /// `accent.selection-light`.
    pub const ACCENT_SELECTION_LIGHT: crate::types::Colour = crate::types::Colour { r: 0.47843137, g: 0.9019608, b: 0.91764706, a: 1.0, rgba8: 0x7AE6EAFF };
    /// `accent.selection-quiet`.
    pub const ACCENT_SELECTION_QUIET: crate::types::Colour = crate::types::Colour { r: 0.06666667, g: 0.20392157, b: 0.20784314, a: 1.0, rgba8: 0x113435FF };
    /// `border.hairline`.
    pub const BORDER_HAIRLINE: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.101960786, rgba8: 0xFFFFFF1A };
    /// `border.edge`.
    pub const BORDER_EDGE: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.078431375, rgba8: 0xFFFFFF14 };
    /// `border.tile`.
    pub const BORDER_TILE: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.078431375, rgba8: 0xFFFFFF14 };
    /// `state.warning`.
    pub const STATE_WARNING: crate::types::Colour = crate::types::Colour { r: 0.9098039, g: 0.5137255, b: 0.22745098, a: 1.0, rgba8: 0xE8833AFF };
    /// `state.error`.
    pub const STATE_ERROR: crate::types::Colour = crate::types::Colour { r: 0.9372549, g: 0.39607844, b: 0.40392157, a: 1.0, rgba8: 0xEF6567FF };
    /// `state.focus-fill`.
    pub const STATE_FOCUS_FILL: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 1.0, rgba8: 0xFFFFFFFF };
    /// `scrim.button`.
    pub const SCRIM_BUTTON: crate::types::Colour = crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.4, rgba8: 0x00000066 };
    /// `scrim.glass`.
    pub const SCRIM_GLASS: crate::types::Colour = crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.18039216, rgba8: 0x0000002E };
    /// `scrim.glass-edge`.
    pub const SCRIM_GLASS_EDGE: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.101960786, rgba8: 0xFFFFFF1A };
    /// `ring.track`.
    pub const RING_TRACK: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.3019608, rgba8: 0xFFFFFF4D };
    /// `ring.progress`.
    pub const RING_PROGRESS: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.18039216, rgba8: 0xFFFFFF2E };
    /// `badge.resolution`.
    pub const BADGE_RESOLUTION: crate::types::Colour = crate::types::Colour { r: 0.49411765, g: 0.23137255, b: 0.7176471, a: 1.0, rgba8: 0x7E3BB7FF };
    /// `badge.range`.
    pub const BADGE_RANGE: crate::types::Colour = crate::types::Colour { r: 0.47058824, g: 0.29803923, b: 0.15686275, a: 1.0, rgba8: 0x784C28FF };
    /// `badge.video`.
    pub const BADGE_VIDEO: crate::types::Colour = crate::types::Colour { r: 0.24705882, g: 0.29803923, b: 0.6156863, a: 1.0, rgba8: 0x3F4C9DFF };
    /// `badge.audio`.
    pub const BADGE_AUDIO: crate::types::Colour = crate::types::Colour { r: 0.23137255, g: 0.23137255, b: 0.2509804, a: 1.0, rgba8: 0x3B3B40FF };
    /// `music.mini-sheen`.
    pub const MUSIC_MINI_SHEEN: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.05882353, rgba8: 0xFFFFFF0F };
    /// `music.hairline`.
    pub const MUSIC_HAIRLINE: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.23921569, rgba8: 0xFFFFFF3D };
    /// `music.cover-edge`.
    pub const MUSIC_COVER_EDGE: crate::types::Colour = crate::types::Colour { r: 1.0, g: 1.0, b: 1.0, a: 0.078431375, rgba8: 0xFFFFFF14 };
}

/// Tokens of the `desktop` layout set.
pub mod desktop {
    /// `space.xs`.
    pub const SPACE_XS: f32 = 4.0;
    /// `space.sm`.
    pub const SPACE_SM: f32 = 8.0;
    /// `space.md`.
    pub const SPACE_MD: f32 = 12.0;
    /// `space.lg`.
    pub const SPACE_LG: f32 = 16.0;
    /// `space.xl`.
    pub const SPACE_XL: f32 = 24.0;
    /// `space.page`.
    pub const SPACE_PAGE: f32 = 36.0;
    /// `space.content-top`.
    pub const SPACE_CONTENT_TOP: f32 = 56.0;
    /// `space.sidebar-top`.
    pub const SPACE_SIDEBAR_TOP: f32 = 52.0;
    /// `space.tile-gap`.
    pub const SPACE_TILE_GAP: f32 = 16.0;
    /// `space.rail-gap`.
    pub const SPACE_RAIL_GAP: f32 = 40.0;
    /// `space.value-gap`.
    pub const SPACE_VALUE_GAP: f32 = 44.0;
    /// `space.sheet-inset`.
    pub const SPACE_SHEET_INSET: f32 = 24.0;
    /// `space.grid-row`.
    pub const SPACE_GRID_ROW: f32 = 24.0;
    /// `space.group-top`.
    pub const SPACE_GROUP_TOP: f32 = 20.0;
    /// `space.card-gap`.
    pub const SPACE_CARD_GAP: f32 = 16.0;
    /// `space.row-pad-v`.
    pub const SPACE_ROW_PAD_V: f32 = 14.0;
    /// `space.row-pad-h`.
    pub const SPACE_ROW_PAD_H: f32 = 18.0;
    /// `radius.small`.
    pub const RADIUS_SMALL: f32 = 8.0;
    /// `radius.control`.
    pub const RADIUS_CONTROL: f32 = 12.0;
    /// `radius.tile`.
    pub const RADIUS_TILE: f32 = 12.0;
    /// `radius.field`.
    pub const RADIUS_FIELD: f32 = 8.0;
    /// `radius.panel`.
    pub const RADIUS_PANEL: f32 = 12.0;
    /// `radius.card`.
    pub const RADIUS_CARD: f32 = 14.0;
    /// `radius.area`.
    pub const RADIUS_AREA: f32 = 26.0;
    /// `radius.sheet`.
    pub const RADIUS_SHEET: f32 = 47.0;
    /// `radius.pill`.
    pub const RADIUS_PILL: f32 = 999.0;
    /// `radius.button`.
    pub const RADIUS_BUTTON: f32 = 16.0;
    /// `size.control-height`.
    pub const SIZE_CONTROL_HEIGHT: f32 = 28.0;
    /// `size.primary-height`.
    pub const SIZE_PRIMARY_HEIGHT: f32 = 32.0;
    /// `size.row-height`.
    pub const SIZE_ROW_HEIGHT: f32 = 52.0;
    /// `size.chip-height`.
    pub const SIZE_CHIP_HEIGHT: f32 = 32.0;
    /// `size.guide-row`.
    pub const SIZE_GUIDE_ROW: f32 = 64.0;
    /// `size.guide-channel-column`.
    pub const SIZE_GUIDE_CHANNEL_COLUMN: f32 = 184.0;
    /// `size.guide-channel-column-narrow`.
    pub const SIZE_GUIDE_CHANNEL_COLUMN_NARROW: f32 = 72.0;
    /// `size.guide-ruler`.
    pub const SIZE_GUIDE_RULER: f32 = 32.0;
    /// `size.guide-points-per-minute`.
    pub const SIZE_GUIDE_POINTS_PER_MINUTE: f32 = 6.0;
    /// `size.now-line`.
    pub const SIZE_NOW_LINE: f32 = 2.0;
    /// `size.poster-width`.
    pub const SIZE_POSTER_WIDTH: f32 = 150.0;
    /// `size.poster-height`.
    pub const SIZE_POSTER_HEIGHT: f32 = 225.0;
    /// `size.landscape-width`.
    pub const SIZE_LANDSCAPE_WIDTH: f32 = 280.0;
    /// `size.landscape-height`.
    pub const SIZE_LANDSCAPE_HEIGHT: f32 = 158.0;
    /// `size.hero-height`.
    pub const SIZE_HERO_HEIGHT: f32 = 454.0;
    /// `size.progress-height`.
    pub const SIZE_PROGRESS_HEIGHT: f32 = 4.0;
    /// `size.read-width`.
    pub const SIZE_READ_WIDTH: f32 = 700.0;
    /// `size.form-width`.
    pub const SIZE_FORM_WIDTH: f32 = 420.0;
    /// `size.sidebar-row-height`.
    pub const SIZE_SIDEBAR_ROW_HEIGHT: f32 = 32.0;
    /// `size.hero-play-height`.
    pub const SIZE_HERO_PLAY_HEIGHT: f32 = 56.0;
    /// `size.hero-play-width`.
    pub const SIZE_HERO_PLAY_WIDTH: f32 = 280.0;
    /// `size.sidebar-width`.
    pub const SIZE_SIDEBAR_WIDTH: f32 = 220.0;
    /// `size.toolbar-height`.
    pub const SIZE_TOOLBAR_HEIGHT: f32 = 52.0;
    /// `state.pressed-scale`.
    pub const STATE_PRESSED_SCALE: f32 = 0.97;
    /// `state.pressed-opacity`.
    pub const STATE_PRESSED_OPACITY: f32 = 1.0;
    /// `state.hover-scale`.
    pub const STATE_HOVER_SCALE: f32 = 1.04;
    /// `state.disabled-opacity`.
    pub const STATE_DISABLED_OPACITY: f32 = 0.4;
    /// `title.large`.
    pub const TEXT_TITLE_LARGE: crate::types::TextStyle = crate::types::TextStyle { size: 26.0, weight: 700, tracking: -0.53, uppercase: false };
    /// `title.subpage`.
    pub const TEXT_TITLE_SUBPAGE: crate::types::TextStyle = crate::types::TextStyle { size: 28.0, weight: 700, tracking: -0.53, uppercase: false };
    /// `title.detail`.
    pub const TEXT_TITLE_DETAIL: crate::types::TextStyle = crate::types::TextStyle { size: 44.0, weight: 800, tracking: -1.2, uppercase: false };
    /// `heading.section`.
    pub const TEXT_HEADING_SECTION: crate::types::TextStyle = crate::types::TextStyle { size: 22.0, weight: 700, tracking: -0.484, uppercase: false };
    /// `heading.rail`.
    pub const TEXT_HEADING_RAIL: crate::types::TextStyle = crate::types::TextStyle { size: 20.0, weight: 600, tracking: -0.33, uppercase: false };
    /// `heading.category`.
    pub const TEXT_HEADING_CATEGORY: crate::types::TextStyle = crate::types::TextStyle { size: 17.0, weight: 600, tracking: -0.22, uppercase: false };
    /// `label.row-title`.
    pub const TEXT_LABEL_ROW_TITLE: crate::types::TextStyle = crate::types::TextStyle { size: 15.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `label.button`.
    pub const TEXT_LABEL_BUTTON: crate::types::TextStyle = crate::types::TextStyle { size: 15.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `body.default`.
    pub const TEXT_BODY_DEFAULT: crate::types::TextStyle = crate::types::TextStyle { size: 15.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `label.tile`.
    pub const TEXT_LABEL_TILE: crate::types::TextStyle = crate::types::TextStyle { size: 13.0, weight: 500, tracking: 0.0, uppercase: false };
    /// `label.tile-caption`.
    pub const TEXT_LABEL_TILE_CAPTION: crate::types::TextStyle = crate::types::TextStyle { size: 14.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `label.bar-title`.
    pub const TEXT_LABEL_BAR_TITLE: crate::types::TextStyle = crate::types::TextStyle { size: 14.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `caption.small`.
    pub const TEXT_CAPTION_SMALL: crate::types::TextStyle = crate::types::TextStyle { size: 12.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `overline.group`.
    pub const TEXT_OVERLINE_GROUP: crate::types::TextStyle = crate::types::TextStyle { size: 11.0, weight: 600, tracking: 1.54, uppercase: true };
    /// `overline.badge`.
    pub const TEXT_OVERLINE_BADGE: crate::types::TextStyle = crate::types::TextStyle { size: 10.0, weight: 600, tracking: 1.0, uppercase: false };
    /// `motion.instant`.
    pub const MOTION_INSTANT: crate::types::Curve = crate::types::Curve::Linear(0.0);
    /// `motion.quick`.
    pub const MOTION_QUICK: crate::types::Curve = crate::types::Curve::EaseOut(0.12);
    /// `motion.toggle`.
    pub const MOTION_TOGGLE: crate::types::Curve = crate::types::Curve::EaseOut(0.15);
    /// `motion.leap`.
    pub const MOTION_LEAP: crate::types::Curve = crate::types::Curve::Snappy(0.22);
    /// `motion.select`.
    pub const MOTION_SELECT: crate::types::Curve = crate::types::Curve::EaseOut(0.2);
    /// `motion.standard`.
    pub const MOTION_STANDARD: crate::types::Curve = crate::types::Curve::EaseOut(0.24);
    /// `motion.section`.
    pub const MOTION_SECTION: crate::types::Curve = crate::types::Curve::EaseOut(0.2);
    /// `motion.section` start scale.
    pub const MOTION_SECTION_SCALE: f32 = 0.996;
    /// `motion.emphasized`.
    pub const MOTION_EMPHASIZED: crate::types::Curve = crate::types::Curve::Drawer(0.32);
    /// `motion.emphasized-land`.
    pub const MOTION_EMPHASIZED_LAND: crate::types::Curve = crate::types::Curve::EaseOut(0.3);
    /// `motion.reduced`.
    pub const MOTION_REDUCED: crate::types::Curve = crate::types::Curve::EaseOut(0.14);
    /// `motion.page`.
    pub const MOTION_PAGE: crate::types::Curve = crate::types::Curve::EaseOut(0.18);
    /// `motion.push`.
    pub const MOTION_PUSH: crate::types::Curve = crate::types::Curve::Drawer(0.3);
    /// `motion.press`.
    pub const MOTION_PRESS: crate::types::Curve = crate::types::Curve::EaseOut(0.14);
    /// `motion.sheet`.
    pub const MOTION_SHEET: crate::types::Curve = crate::types::Curve::Drawer(0.32);
    /// `shadow.tooltip`.
    pub const SHADOW_TOOLTIP: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.5019608, rgba8: 0x00000080 }, blur: 9.0, y: 6.0, scales_with_rest: false };
    /// `shadow.small`.
    pub const SHADOW_SMALL: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.2509804, rgba8: 0x00000040 }, blur: 6.0, y: 4.0, scales_with_rest: false };
    /// `shadow.card`.
    pub const SHADOW_CARD: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.6, rgba8: 0x00000099 }, blur: 17.0, y: 14.0, scales_with_rest: true };
    /// `shadow.sheet`.
    pub const SHADOW_SHEET: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.4509804, rgba8: 0x00000073 }, blur: 48.0, y: 16.0, scales_with_rest: false };
    /// `shadow.gift`.
    pub const SHADOW_GIFT: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0627451, g: 0.0627451, b: 0.0627451, a: 0.5019608, rgba8: 0x10101080 }, blur: 28.0, y: 12.0, scales_with_rest: false };
}

/// Tokens of the `touch` layout set.
pub mod touch {
    /// `space.xs`.
    pub const SPACE_XS: f32 = 4.0;
    /// `space.sm`.
    pub const SPACE_SM: f32 = 8.0;
    /// `space.md`.
    pub const SPACE_MD: f32 = 12.0;
    /// `space.lg`.
    pub const SPACE_LG: f32 = 16.0;
    /// `space.xl`.
    pub const SPACE_XL: f32 = 24.0;
    /// `space.page`.
    pub const SPACE_PAGE: f32 = 20.0;
    /// `space.page-wide`.
    pub const SPACE_PAGE_WIDE: f32 = 28.0;
    /// `space.header-top`.
    pub const SPACE_HEADER_TOP: f32 = 32.0;
    /// `space.tile-gap`.
    pub const SPACE_TILE_GAP: f32 = 12.0;
    /// `space.rail-gap`.
    pub const SPACE_RAIL_GAP: f32 = 40.0;
    /// `space.value-gap`.
    pub const SPACE_VALUE_GAP: f32 = 44.0;
    /// `space.sheet-inset`.
    pub const SPACE_SHEET_INSET: f32 = 24.0;
    /// `space.grid-row`.
    pub const SPACE_GRID_ROW: f32 = 32.0;
    /// `space.group-top`.
    pub const SPACE_GROUP_TOP: f32 = 48.0;
    /// `space.card-gap`.
    pub const SPACE_CARD_GAP: f32 = 32.0;
    /// `space.block-gap`.
    pub const SPACE_BLOCK_GAP: f32 = 20.0;
    /// `space.action-gap`.
    pub const SPACE_ACTION_GAP: f32 = 16.0;
    /// `space.row-pad-v`.
    pub const SPACE_ROW_PAD_V: f32 = 14.0;
    /// `space.row-pad-h`.
    pub const SPACE_ROW_PAD_H: f32 = 18.0;
    /// `radius.small`.
    pub const RADIUS_SMALL: f32 = 8.0;
    /// `radius.control`.
    pub const RADIUS_CONTROL: f32 = 12.0;
    /// `radius.tile`.
    pub const RADIUS_TILE: f32 = 12.0;
    /// `radius.field`.
    pub const RADIUS_FIELD: f32 = 12.0;
    /// `radius.card`.
    pub const RADIUS_CARD: f32 = 26.0;
    /// `radius.area`.
    pub const RADIUS_AREA: f32 = 26.0;
    /// `radius.sheet`.
    pub const RADIUS_SHEET: f32 = 47.0;
    /// `radius.pill`.
    pub const RADIUS_PILL: f32 = 999.0;
    /// `radius.button`.
    pub const RADIUS_BUTTON: f32 = 16.0;
    /// `size.control-height`.
    pub const SIZE_CONTROL_HEIGHT: f32 = 44.0;
    /// `size.primary-height`.
    pub const SIZE_PRIMARY_HEIGHT: f32 = 52.0;
    /// `size.row-height`.
    pub const SIZE_ROW_HEIGHT: f32 = 60.0;
    /// `size.chip-height`.
    pub const SIZE_CHIP_HEIGHT: f32 = 32.0;
    /// `size.guide-row`.
    pub const SIZE_GUIDE_ROW: f32 = 76.0;
    /// `size.guide-channel-column`.
    pub const SIZE_GUIDE_CHANNEL_COLUMN: f32 = 112.0;
    /// `size.guide-ruler`.
    pub const SIZE_GUIDE_RULER: f32 = 28.0;
    /// `size.guide-points-per-minute`.
    pub const SIZE_GUIDE_POINTS_PER_MINUTE: f32 = 5.0;
    /// `size.now-line`.
    pub const SIZE_NOW_LINE: f32 = 2.0;
    /// `size.poster-width`.
    pub const SIZE_POSTER_WIDTH: f32 = 116.0;
    /// `size.poster-height`.
    pub const SIZE_POSTER_HEIGHT: f32 = 174.0;
    /// `size.landscape-width`.
    pub const SIZE_LANDSCAPE_WIDTH: f32 = 280.0;
    /// `size.landscape-height`.
    pub const SIZE_LANDSCAPE_HEIGHT: f32 = 158.0;
    /// `size.hero-height`.
    pub const SIZE_HERO_HEIGHT: f32 = 350.0;
    /// `size.progress-height`.
    pub const SIZE_PROGRESS_HEIGHT: f32 = 4.0;
    /// `size.button-progress`.
    pub const SIZE_BUTTON_PROGRESS: f32 = 3.0;
    /// `size.read-width`.
    pub const SIZE_READ_WIDTH: f32 = 700.0;
    /// `size.form-width`.
    pub const SIZE_FORM_WIDTH: f32 = 420.0;
    /// `music.mini-tint-alpha`.
    pub const MUSIC_MINI_TINT_ALPHA: f32 = 0.62;
    /// `music.mini-blur`.
    pub const MUSIC_MINI_BLUR: f32 = 30.0;
    /// `music.mini-sheen-height`.
    pub const MUSIC_MINI_SHEEN_HEIGHT: f32 = 28.0;
    /// `music.hairline-width`.
    pub const MUSIC_HAIRLINE_WIDTH: f32 = 0.5;
    /// `music.cover-edge-width`.
    pub const MUSIC_COVER_EDGE_WIDTH: f32 = 0.5;
    /// `music.sheet-inset`.
    pub const MUSIC_SHEET_INSET: f32 = 35.0;
    /// `music.cover-size`.
    pub const MUSIC_COVER_SIZE: f32 = 323.0;
    /// `music.sheet-cover-to-info`.
    pub const MUSIC_SHEET_COVER_TO_INFO: f32 = 32.0;
    /// `music.sheet-block-gap`.
    pub const MUSIC_SHEET_BLOCK_GAP: f32 = 12.0;
    /// `music.start-grid-tile`.
    pub const MUSIC_START_GRID_TILE: f32 = 56.0;
    /// `music.start-grid-gap`.
    pub const MUSIC_START_GRID_GAP: f32 = 8.0;
    /// `music.button-radius`.
    pub const MUSIC_BUTTON_RADIUS: f32 = 16.0;
    /// `music.button-height`.
    pub const MUSIC_BUTTON_HEIGHT: f32 = 52.0;
    /// `music.mini-glyph-size`.
    pub const MUSIC_MINI_GLYPH_SIZE: f32 = 18.0;
    /// `music.mini-glyph-gap`.
    pub const MUSIC_MINI_GLYPH_GAP: f32 = 26.67;
    /// `music.mini-hit`.
    pub const MUSIC_MINI_HIT: f32 = 44.0;
    /// `music.mini-inset`.
    pub const MUSIC_MINI_INSET: f32 = 8.0;
    /// `music.progress-height`.
    pub const MUSIC_PROGRESS_HEIGHT: f32 = 2.0;
    /// `music.sheet-bounce`.
    pub const MUSIC_SHEET_BOUNCE: f32 = 0.14;
    /// `music.sheet-rest-rate-from`.
    pub const MUSIC_SHEET_REST_RATE_FROM: f32 = 6.0;
    /// `music.sheet-rest-rate-to`.
    pub const MUSIC_SHEET_REST_RATE_TO: f32 = 12.0;
    /// `music.sheet-velocity-cap`.
    pub const MUSIC_SHEET_VELOCITY_CAP: f32 = 20.0;
    /// `music.sheet-rubber`.
    pub const MUSIC_SHEET_RUBBER: f32 = 0.55;
    /// `state.pressed-scale`.
    pub const STATE_PRESSED_SCALE: f32 = 0.97;
    /// `state.pressed-opacity`.
    pub const STATE_PRESSED_OPACITY: f32 = 1.0;
    /// `state.disabled-opacity`.
    pub const STATE_DISABLED_OPACITY: f32 = 0.4;
    /// `title.large`.
    pub const TEXT_TITLE_LARGE: crate::types::TextStyle = crate::types::TextStyle { size: 28.0, weight: 700, tracking: -0.59, uppercase: false };
    /// `title.subpage`.
    pub const TEXT_TITLE_SUBPAGE: crate::types::TextStyle = crate::types::TextStyle { size: 28.0, weight: 700, tracking: -0.59, uppercase: false };
    /// `heading.section`.
    pub const TEXT_HEADING_SECTION: crate::types::TextStyle = crate::types::TextStyle { size: 22.0, weight: 700, tracking: -0.4, uppercase: false };
    /// `heading.rail`.
    pub const TEXT_HEADING_RAIL: crate::types::TextStyle = crate::types::TextStyle { size: 20.0, weight: 600, tracking: -0.33, uppercase: false };
    /// `heading.category`.
    pub const TEXT_HEADING_CATEGORY: crate::types::TextStyle = crate::types::TextStyle { size: 17.0, weight: 600, tracking: -0.22, uppercase: false };
    /// `label.row-title`.
    pub const TEXT_LABEL_ROW_TITLE: crate::types::TextStyle = crate::types::TextStyle { size: 15.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `label.button`.
    pub const TEXT_LABEL_BUTTON: crate::types::TextStyle = crate::types::TextStyle { size: 15.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `body.default`.
    pub const TEXT_BODY_DEFAULT: crate::types::TextStyle = crate::types::TextStyle { size: 15.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `label.tile`.
    pub const TEXT_LABEL_TILE: crate::types::TextStyle = crate::types::TextStyle { size: 13.0, weight: 500, tracking: 0.0, uppercase: false };
    /// `caption.small`.
    pub const TEXT_CAPTION_SMALL: crate::types::TextStyle = crate::types::TextStyle { size: 12.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `overline.group`.
    pub const TEXT_OVERLINE_GROUP: crate::types::TextStyle = crate::types::TextStyle { size: 11.0, weight: 600, tracking: 1.54, uppercase: true };
    /// `overline.badge`.
    pub const TEXT_OVERLINE_BADGE: crate::types::TextStyle = crate::types::TextStyle { size: 10.0, weight: 600, tracking: 1.0, uppercase: false };
    /// `body.large`.
    pub const TEXT_BODY_LARGE: crate::types::TextStyle = crate::types::TextStyle { size: 17.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `caption.default`.
    pub const TEXT_CAPTION_DEFAULT: crate::types::TextStyle = crate::types::TextStyle { size: 13.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `label.control`.
    pub const TEXT_LABEL_CONTROL: crate::types::TextStyle = crate::types::TextStyle { size: 15.0, weight: 500, tracking: 0.0, uppercase: false };
    /// `label.pill`.
    pub const TEXT_LABEL_PILL: crate::types::TextStyle = crate::types::TextStyle { size: 13.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `label.banner`.
    pub const TEXT_LABEL_BANNER: crate::types::TextStyle = crate::types::TextStyle { size: 14.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `glyph.badge`.
    pub const TEXT_GLYPH_BADGE: crate::types::TextStyle = crate::types::TextStyle { size: 11.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.inline`.
    pub const TEXT_GLYPH_INLINE: crate::types::TextStyle = crate::types::TextStyle { size: 13.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.row`.
    pub const TEXT_GLYPH_ROW: crate::types::TextStyle = crate::types::TextStyle { size: 16.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.control-small`.
    pub const TEXT_GLYPH_CONTROL_SMALL: crate::types::TextStyle = crate::types::TextStyle { size: 18.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.control`.
    pub const TEXT_GLYPH_CONTROL: crate::types::TextStyle = crate::types::TextStyle { size: 20.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.bar`.
    pub const TEXT_GLYPH_BAR: crate::types::TextStyle = crate::types::TextStyle { size: 22.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.tile`.
    pub const TEXT_GLYPH_TILE: crate::types::TextStyle = crate::types::TextStyle { size: 24.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.action`.
    pub const TEXT_GLYPH_ACTION: crate::types::TextStyle = crate::types::TextStyle { size: 28.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.empty`.
    pub const TEXT_GLYPH_EMPTY: crate::types::TextStyle = crate::types::TextStyle { size: 34.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `glyph.hero`.
    pub const TEXT_GLYPH_HERO: crate::types::TextStyle = crate::types::TextStyle { size: 64.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `motion.instant`.
    pub const MOTION_INSTANT: crate::types::Curve = crate::types::Curve::Linear(0.0);
    /// `motion.quick`.
    pub const MOTION_QUICK: crate::types::Curve = crate::types::Curve::EaseOut(0.12);
    /// `motion.toggle`.
    pub const MOTION_TOGGLE: crate::types::Curve = crate::types::Curve::EaseOut(0.15);
    /// `motion.leap`.
    pub const MOTION_LEAP: crate::types::Curve = crate::types::Curve::Snappy(0.22);
    /// `motion.select`.
    pub const MOTION_SELECT: crate::types::Curve = crate::types::Curve::EaseOut(0.2);
    /// `motion.standard`.
    pub const MOTION_STANDARD: crate::types::Curve = crate::types::Curve::EaseOut(0.24);
    /// `motion.section`.
    pub const MOTION_SECTION: crate::types::Curve = crate::types::Curve::Snappy(0.2);
    /// `motion.section` start scale.
    pub const MOTION_SECTION_SCALE: f32 = 0.995;
    /// `motion.emphasized`.
    pub const MOTION_EMPHASIZED: crate::types::Curve = crate::types::Curve::Drawer(0.32);
    /// `motion.emphasized-land`.
    pub const MOTION_EMPHASIZED_LAND: crate::types::Curve = crate::types::Curve::EaseOut(0.3);
    /// `motion.reduced`.
    pub const MOTION_REDUCED: crate::types::Curve = crate::types::Curve::EaseOut(0.14);
    /// `motion.press`.
    pub const MOTION_PRESS: crate::types::Curve = crate::types::Curve::EaseOut(0.14);
    /// `motion.sheet`.
    pub const MOTION_SHEET: crate::types::Curve = crate::types::Curve::Drawer(0.32);
    /// `music.sheet-spring`.
    pub const MUSIC_SHEET_SPRING: crate::types::Curve = crate::types::Curve::Spring { response: 0.35, damping: 0.86 };
    /// `shadow.tooltip`.
    pub const SHADOW_TOOLTIP: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.5019608, rgba8: 0x00000080 }, blur: 9.0, y: 6.0, scales_with_rest: false };
    /// `shadow.small`.
    pub const SHADOW_SMALL: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.2509804, rgba8: 0x00000040 }, blur: 6.0, y: 4.0, scales_with_rest: false };
    /// `shadow.card`.
    pub const SHADOW_CARD: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.6, rgba8: 0x00000099 }, blur: 17.0, y: 14.0, scales_with_rest: true };
    /// `shadow.sheet`.
    pub const SHADOW_SHEET: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.4509804, rgba8: 0x00000073 }, blur: 48.0, y: 16.0, scales_with_rest: false };
    /// `shadow.gift`.
    pub const SHADOW_GIFT: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0627451, g: 0.0627451, b: 0.0627451, a: 0.5019608, rgba8: 0x10101080 }, blur: 28.0, y: 12.0, scales_with_rest: false };
}

/// Tokens of the `tv` layout set.
pub mod tv {
    /// `space.xs`.
    pub const SPACE_XS: f32 = 4.0;
    /// `space.sm`.
    pub const SPACE_SM: f32 = 8.0;
    /// `space.md`.
    pub const SPACE_MD: f32 = 12.0;
    /// `space.lg`.
    pub const SPACE_LG: f32 = 16.0;
    /// `space.xl`.
    pub const SPACE_XL: f32 = 24.0;
    /// `space.page`.
    pub const SPACE_PAGE: f32 = 80.0;
    /// `space.header-top`.
    pub const SPACE_HEADER_TOP: f32 = 60.0;
    /// `space.content-top`.
    pub const SPACE_CONTENT_TOP: f32 = 196.0;
    /// `space.tile-gap`.
    pub const SPACE_TILE_GAP: f32 = 40.0;
    /// `space.rail-gap`.
    pub const SPACE_RAIL_GAP: f32 = 72.0;
    /// `space.value-gap`.
    pub const SPACE_VALUE_GAP: f32 = 44.0;
    /// `space.sheet-inset`.
    pub const SPACE_SHEET_INSET: f32 = 24.0;
    /// `space.grid-row`.
    pub const SPACE_GRID_ROW: f32 = 56.0;
    /// `space.group-top`.
    pub const SPACE_GROUP_TOP: f32 = 36.0;
    /// `space.settings-columns`.
    pub const SPACE_SETTINGS_COLUMNS: f32 = 72.0;
    /// `space.title-gap`.
    pub const SPACE_TITLE_GAP: f32 = 28.0;
    /// `space.row-pad-v`.
    pub const SPACE_ROW_PAD_V: f32 = 14.0;
    /// `space.row-pad-h`.
    pub const SPACE_ROW_PAD_H: f32 = 18.0;
    /// `radius.small`.
    pub const RADIUS_SMALL: f32 = 14.0;
    /// `radius.control`.
    pub const RADIUS_CONTROL: f32 = 16.0;
    /// `radius.tile`.
    pub const RADIUS_TILE: f32 = 24.0;
    /// `radius.card`.
    pub const RADIUS_CARD: f32 = 26.0;
    /// `radius.area`.
    pub const RADIUS_AREA: f32 = 26.0;
    /// `radius.sheet`.
    pub const RADIUS_SHEET: f32 = 47.0;
    /// `radius.pill`.
    pub const RADIUS_PILL: f32 = 999.0;
    /// `size.control-height`.
    pub const SIZE_CONTROL_HEIGHT: f32 = 44.0;
    /// `size.primary-height`.
    pub const SIZE_PRIMARY_HEIGHT: f32 = 76.0;
    /// `size.row-height`.
    pub const SIZE_ROW_HEIGHT: f32 = 84.0;
    /// `size.chip-height`.
    pub const SIZE_CHIP_HEIGHT: f32 = 56.0;
    /// `size.guide-row`.
    pub const SIZE_GUIDE_ROW: f32 = 104.0;
    /// `size.guide-channel-column`.
    pub const SIZE_GUIDE_CHANNEL_COLUMN: f32 = 240.0;
    /// `size.guide-ruler`.
    pub const SIZE_GUIDE_RULER: f32 = 48.0;
    /// `size.guide-points-per-minute`.
    pub const SIZE_GUIDE_POINTS_PER_MINUTE: f32 = 10.0;
    /// `size.now-line`.
    pub const SIZE_NOW_LINE: f32 = 2.0;
    /// `size.poster-width`.
    pub const SIZE_POSTER_WIDTH: f32 = 208.0;
    /// `size.poster-height`.
    pub const SIZE_POSTER_HEIGHT: f32 = 312.0;
    /// `size.landscape-width`.
    pub const SIZE_LANDSCAPE_WIDTH: f32 = 448.0;
    /// `size.landscape-height`.
    pub const SIZE_LANDSCAPE_HEIGHT: f32 = 252.0;
    /// `size.hero-height`.
    pub const SIZE_HERO_HEIGHT: f32 = 510.0;
    /// `size.progress-height`.
    pub const SIZE_PROGRESS_HEIGHT: f32 = 8.0;
    /// `size.read-width`.
    pub const SIZE_READ_WIDTH: f32 = 700.0;
    /// `size.form-width`.
    pub const SIZE_FORM_WIDTH: f32 = 420.0;
    /// `size.tab-height`.
    pub const SIZE_TAB_HEIGHT: f32 = 68.0;
    /// `size.tab-pill-height`.
    pub const SIZE_TAB_PILL_HEIGHT: f32 = 56.0;
    /// `size.tab-underline-height`.
    pub const SIZE_TAB_UNDERLINE_HEIGHT: f32 = 4.0;
    /// `space.tab-pad-h`.
    pub const SPACE_TAB_PAD_H: f32 = 28.0;
    /// `space.tab-gap`.
    pub const SPACE_TAB_GAP: f32 = 8.0;
    /// `space.guide-cell-gap`.
    pub const SPACE_GUIDE_CELL_GAP: f32 = 6.0;
    /// `size.guide-header-height`.
    pub const SIZE_GUIDE_HEADER_HEIGHT: f32 = 252.0;
    /// `size.guide-tile-width`.
    pub const SIZE_GUIDE_TILE_WIDTH: f32 = 96.0;
    /// `size.guide-tile-height`.
    pub const SIZE_GUIDE_TILE_HEIGHT: f32 = 60.0;
    /// `state.pressed-scale`.
    pub const STATE_PRESSED_SCALE: f32 = 0.97;
    /// `state.pressed-opacity`.
    pub const STATE_PRESSED_OPACITY: f32 = 1.0;
    /// `state.disabled-opacity`.
    pub const STATE_DISABLED_OPACITY: f32 = 0.4;
    /// `state.focus-scale`.
    pub const STATE_FOCUS_SCALE: f32 = 1.06;
    /// `title.large`.
    pub const TEXT_TITLE_LARGE: crate::types::TextStyle = crate::types::TextStyle { size: 48.0, weight: 700, tracking: -1.06, uppercase: false };
    /// `title.subpage`.
    pub const TEXT_TITLE_SUBPAGE: crate::types::TextStyle = crate::types::TextStyle { size: 48.0, weight: 700, tracking: -1.06, uppercase: false };
    /// `title.player`.
    pub const TEXT_TITLE_PLAYER: crate::types::TextStyle = crate::types::TextStyle { size: 56.0, weight: 700, tracking: -1.2, uppercase: false };
    /// `heading.section`.
    pub const TEXT_HEADING_SECTION: crate::types::TextStyle = crate::types::TextStyle { size: 44.0, weight: 700, tracking: -0.528, uppercase: false };
    /// `heading.rail`.
    pub const TEXT_HEADING_RAIL: crate::types::TextStyle = crate::types::TextStyle { size: 44.0, weight: 700, tracking: -0.528, uppercase: false };
    /// `heading.category`.
    pub const TEXT_HEADING_CATEGORY: crate::types::TextStyle = crate::types::TextStyle { size: 34.0, weight: 600, tracking: -0.272, uppercase: false };
    /// `label.row-title`.
    pub const TEXT_LABEL_ROW_TITLE: crate::types::TextStyle = crate::types::TextStyle { size: 30.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `label.button`.
    pub const TEXT_LABEL_BUTTON: crate::types::TextStyle = crate::types::TextStyle { size: 30.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `body.default`.
    pub const TEXT_BODY_DEFAULT: crate::types::TextStyle = crate::types::TextStyle { size: 30.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `label.tile`.
    pub const TEXT_LABEL_TILE: crate::types::TextStyle = crate::types::TextStyle { size: 26.0, weight: 500, tracking: 0.0, uppercase: false };
    /// `label.tile-focused`.
    pub const TEXT_LABEL_TILE_FOCUSED: crate::types::TextStyle = crate::types::TextStyle { size: 26.0, weight: 600, tracking: 0.0, uppercase: false };
    /// `caption.small`.
    pub const TEXT_CAPTION_SMALL: crate::types::TextStyle = crate::types::TextStyle { size: 24.0, weight: 400, tracking: 0.0, uppercase: false };
    /// `overline.group`.
    pub const TEXT_OVERLINE_GROUP: crate::types::TextStyle = crate::types::TextStyle { size: 22.0, weight: 600, tracking: 3.08, uppercase: true };
    /// `overline.badge`.
    pub const TEXT_OVERLINE_BADGE: crate::types::TextStyle = crate::types::TextStyle { size: 20.0, weight: 600, tracking: 2.0, uppercase: false };
    /// `motion.instant`.
    pub const MOTION_INSTANT: crate::types::Curve = crate::types::Curve::Linear(0.0);
    /// `motion.quick`.
    pub const MOTION_QUICK: crate::types::Curve = crate::types::Curve::Linear(0.12);
    /// `motion.toggle`.
    pub const MOTION_TOGGLE: crate::types::Curve = crate::types::Curve::EaseOut(0.15);
    /// `motion.leap`.
    pub const MOTION_LEAP: crate::types::Curve = crate::types::Curve::Snappy(0.22);
    /// `motion.select`.
    pub const MOTION_SELECT: crate::types::Curve = crate::types::Curve::EaseOut(0.2);
    /// `motion.standard`.
    pub const MOTION_STANDARD: crate::types::Curve = crate::types::Curve::EaseOut(0.24);
    /// `motion.section`.
    pub const MOTION_SECTION: crate::types::Curve = crate::types::Curve::Snappy(0.2);
    /// `motion.section` start scale.
    pub const MOTION_SECTION_SCALE: f32 = 0.995;
    /// `motion.emphasized`.
    pub const MOTION_EMPHASIZED: crate::types::Curve = crate::types::Curve::Drawer(0.32);
    /// `motion.emphasized-land`.
    pub const MOTION_EMPHASIZED_LAND: crate::types::Curve = crate::types::Curve::EaseOut(0.3);
    /// `motion.reduced`.
    pub const MOTION_REDUCED: crate::types::Curve = crate::types::Curve::EaseOut(0.14);
    /// `motion.focus`.
    pub const MOTION_FOCUS: crate::types::Curve = crate::types::Curve::EaseOut(0.14);
    /// `motion.tabs`.
    pub const MOTION_TABS: crate::types::Curve = crate::types::Curve::EaseInOut(0.25);
    /// `motion.backdrop`.
    pub const MOTION_BACKDROP: crate::types::Curve = crate::types::Curve::EaseInOut(0.4);
    /// `motion.controls-fade`.
    pub const MOTION_CONTROLS_FADE: crate::types::Curve = crate::types::Curve::EaseInOut(0.2);
    /// `motion.press`.
    pub const MOTION_PRESS: crate::types::Curve = crate::types::Curve::EaseOut(0.14);
    /// `motion.sheet`.
    pub const MOTION_SHEET: crate::types::Curve = crate::types::Curve::Drawer(0.32);
    /// `shadow.tooltip`.
    pub const SHADOW_TOOLTIP: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.5019608, rgba8: 0x00000080 }, blur: 9.0, y: 6.0, scales_with_rest: false };
    /// `shadow.small`.
    pub const SHADOW_SMALL: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.2509804, rgba8: 0x00000040 }, blur: 6.0, y: 4.0, scales_with_rest: false };
    /// `shadow.card`.
    pub const SHADOW_CARD: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.6, rgba8: 0x00000099 }, blur: 17.0, y: 14.0, scales_with_rest: true };
    /// `shadow.sheet`.
    pub const SHADOW_SHEET: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.4509804, rgba8: 0x00000073 }, blur: 48.0, y: 16.0, scales_with_rest: false };
    /// `shadow.gift`.
    pub const SHADOW_GIFT: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0627451, g: 0.0627451, b: 0.0627451, a: 0.5019608, rgba8: 0x10101080 }, blur: 28.0, y: 12.0, scales_with_rest: false };
    /// `shadow.lift`.
    pub const SHADOW_LIFT: crate::types::Shadow = crate::types::Shadow { colour: crate::types::Colour { r: 0.0, g: 0.0, b: 0.0, a: 0.12156863, rgba8: 0x0000001F }, blur: 6.0, y: 2.0, scales_with_rest: false };
}
