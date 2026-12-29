//! **The corners of the desktop: three steps**, the same as `SwiftlyCorner` on iPhone, iPad and Mac. 8 for a small picture, 16 for a
//! picture, a card or a row, 24 for a surface (menu, group, side column, floating bar). Inside a surface everything is 8 less, with 8
//! between. Always the soft corner. Buttons (16), search fields (22), sheets and pills stay tokens; nothing gets rounder there.

/// A small picture, and what stands inside a corner of 16.
pub const SMALL: f32 = 8.0;
/// A small cover.
pub const COVER_MINI: f32 = 8.0;
/// A row or a control with a surface of its own.
pub const CONTROL: f32 = 16.0;
/// A small or square tile.
pub const TILE_SMALL: f32 = 16.0;
/// A landscape tile.
pub const TILE_WIDE: f32 = 16.0;
/// A row of the sidebar or of a library list.
pub const SIDE_ROW: f32 = 16.0;
/// A card.
pub const CARD: f32 = 24.0;
/// A large surface.
pub const AREA: f32 = 24.0;
/// A group of rows.
pub const GROUP: f32 = 24.0;
/// A menu box.
pub const MENU: f32 = 24.0;
/// The inset of the rows in a menu box.
pub const MENU_PAD: f32 = 8.0;
/// A row in a menu box, concentric with it.
pub const MENU_ROW: f32 = MENU - MENU_PAD;
