//! Catalyst 59c74f5e8: PlayerSheet.swift, TokensPending.swift and PlayerMenuSheets.swift.
//! List and header margins in logical points. No dependency on video size or fullscreen mode.
pub(crate) const SIDE: f32 = 20.0;
pub(crate) const GAP: f32 = 16.0;
const CENTRE_AT: f32 = 700.0;
const LIST: f32 = 340.0;
const COLUMNS_GAP: f32 = 24.0;
/// `SheetLook.cardGap`: the air under the two lists of the settings, inside what stands in the middle of the height.
pub(crate) const CARD_GAP: f32 = 20.0;
/// Between the lists and the tools below them (`SheetLook.cardGap - 6`).
pub(crate) const TOOLS_GAP: f32 = 14.0;

pub(crate) struct Layout {
    pub side: f32,
    pub top: f32,
    pub width: f32,
    pub list_height: f32,
}

pub(crate) fn layout(
    width: f32,
    height: f32,
    header_bottom: f32,
    sticky: f32,
    body: f32,
) -> Layout {
    let side = SIDE.min(width / 2.0);
    let width_available = width - 2.0 * side;
    // Both columns share a centred footprint.
    let content_width = width_available.min(LIST * 2.0 + COLUMNS_GAP);
    let start = header_bottom + GAP;
    let room = (height - start - SIDE - sticky).max(0.0);
    let list_height = room.min(body);
    let top = if width.min(height) >= CENTRE_AT {
        start + (room - list_height) / 2.0
    } else {
        start
    };
    Layout {
        side,
        top,
        width: content_width,
        list_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_window_keeps_tabs_and_scrolls_the_list() {
        let l = layout(560.0, 360.0, 72.0, 88.0, 1100.0);
        assert_eq!((l.width, l.top, l.list_height), (520.0, 88.0, 164.0));
    }

    #[test]
    fn centred_on_large_windows_with_equal_room_above_and_below() {
        for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0)] {
            let l = layout(w, h, 72.0, 44.0, 220.0);
            assert_eq!(l.width, 704.0);
            assert_eq!(l.top - 88.0, h - 20.0 - l.top - 44.0 - l.list_height);
        }
    }

    #[test]
    fn resized_windows_never_propose_negative_dimensions() {
        for w in [0.0, 32.0, 400.0, 1024.0] {
            for h in [0.0, 80.0, 360.0, 900.0] {
                let l = layout(w, h, 72.0, 88.0, 300.0);
                assert!(l.width >= 0.0 && l.width + 2.0 * l.side <= w);
                assert!((0.0..=300.0).contains(&l.list_height));
            }
        }
    }
}

pub(crate) const TILE_GAP: f32 = 12.0;
/// The widest a tile gets (the running one is [`CURRENT_SCALE`] larger).
pub(crate) const TILE_W: f32 = 260.0;
pub(crate) const CURRENT_SCALE: f32 = 1.16;

/// What the lines under an episode and under a chapter take from the tiles' room (`PlayerLayers.sheetStrip`).
pub(crate) const EPISODE_CAPTION: f32 = 46.0;
pub(crate) const CHAPTER_CAPTION: f32 = 28.0;

// Catalyst PlayerScreen.mass sets pad=false even in a wide window. Both
// episodes and chapters use the 260 pt base in PlayerLayers.sheetStrip. The
// running tile is larger than the room asked for, as it is there.
pub(crate) fn tile_width(height: f32, caption: f32) -> f32 {
    ((height - caption) * 16.0 / 9.0).clamp(120.0, TILE_W)
}

pub(crate) fn columns(width: f32, tracks: bool) -> (f32, f32) {
    if !tracks && width < 560.0 {
        (width, 0.0)
    } else {
        let gap = COLUMNS_GAP.min(width);
        ((width - gap) / 2.0, gap)
    }
}

pub(crate) fn offer_bottom(width: f32, row: f32, above: f32) -> f32 {
    if width > 0.0 && width < 500.0 {
        above
    } else {
        row
    }
}

#[cfg(test)]
mod catalyst_tests {
    use super::*;
    #[test]
    fn settings_stack_only_below_the_catalyst_breakpoint() {
        assert_eq!(columns(704.0, false), (340.0, 24.0));
        assert_eq!(columns(560.0, false), (268.0, 24.0));
        assert_eq!(columns(520.0, false), (520.0, 0.0));
        assert_eq!(columns(520.0, true), (248.0, 24.0));
    }
    #[test]
    fn a_tile_takes_the_room_its_caption_leaves() {
        // PlayerLayers.swift:1011-1017: `max(120, (height - caption - below) * 16 / 9)`, 260 at most.
        assert_eq!(tile_width(700.0, EPISODE_CAPTION), 260.0);
        assert_eq!(tile_width(136.0, EPISODE_CAPTION), 160.0);
        assert_eq!(tile_width(136.0, CHAPTER_CAPTION), 192.0);
        assert_eq!(tile_width(60.0, EPISODE_CAPTION), 120.0);
        assert_eq!(TILE_GAP, 12.0);
    }
    #[test]
    fn four_episodes_fit_the_desktop_player_without_scrolling_past_episode_one() {
        // 1264 × 713 client, season two, episode two playing. The strip stays
        // leading-aligned when its contents fit, even with the current tile enlarged.
        let room = 713.0 - 32.0 - 40.0 - 16.0 - SIDE;
        let tile = tile_width(room, EPISODE_CAPTION);
        let current_x = SIDE + tile + TILE_GAP;
        let extent = current_x + tile * CURRENT_SCALE + 2.0 * (TILE_GAP + tile) + SIDE;
        assert_eq!(current_x, 292.0);
        assert!(extent <= 1264.0);
        assert!(extent + TILE_GAP + tile > 1264.0);
    }
    #[test]
    fn narrow_desktop_windows_move_skip_above_the_timeline() {
        assert_eq!(offer_bottom(499.0, 32.0, 130.0), 130.0);
        assert_eq!(offer_bottom(500.0, 32.0, 130.0), 32.0);
    }
}

/// Limit fetches to cards intersecting the viewport and one neighbour on each side.
pub(crate) fn chapter_window(
    count: usize,
    current: Option<usize>,
    tile: f32,
    offset: f32,
    viewport: f32,
) -> std::ops::Range<usize> {
    let extra = tile * (CURRENT_SCALE - 1.0);
    let at = |i: usize| {
        SIDE + i as f32 * (tile + TILE_GAP)
            + if current.is_some_and(|c| c < i) {
                extra
            } else {
                0.0
            }
    };
    let mut start = (offset / (tile + TILE_GAP)).max(0.0) as usize;
    start = start.saturating_sub(2).min(count);
    while start < count && at(start + 1) - TILE_GAP <= offset {
        start += 1;
    }
    let mut end = start;
    while end < count && at(end) < offset + viewport {
        end += 1;
    }
    start.saturating_sub(1)..(end + 1).min(count)
}

#[test]
fn only_visible_chapters_and_their_neighbours_are_requested() {
    assert_eq!(chapter_window(0, None, 200.0, 0.0, 480.0), 0..0);
    assert_eq!(chapter_window(500, Some(0), 200.0, 0.0, 480.0), 0..4);
    assert_eq!(chapter_window(500, Some(0), 200.0, 500.0, 480.0), 1..6);
    assert_eq!(chapter_window(3, None, 200.0, 300.0, 480.0), 0..3);
}
