//! The caption box as ONE rounded surface behind all lines (`SubtitleBox` of `Sources/Shared/SubtitleOverlay.swift`; the
//! geometry is `swiftly_support::subtitle_box`). The UI tree has no path shape, so the outline is filled into a picture
//! kept in a room of the image page and drawn under the text: black at full strength with the box opacity as the alpha of
//! the pixels, so two lines that meet are not darker where they overlap and every corner is round.

use swiftly_render::Color;
use swiftly_support::subtitle_box::{LineRect, PAD_VERTICAL_EM, coverage, outline};
use swiftly_text::{Align, TextStyle};
use swiftly_ui::{Cx, ImageId, Motion, Node};

/// A room for the picture of the box: its name in the memo and its size in pixels.
#[derive(Clone, Copy)]
pub struct Room {
    /// Memo key of the room.
    pub name: &'static str,
    /// Memo key of what was last drawn into it.
    pub seen: &'static str,
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
}

/// The player's box (2560 x 512 pixels hold three lines of the largest step on a 4K window up to 2560 wide text).
pub const PLAYER: Room = Room {
    name: "caption-box-room-player",
    seen: "caption-box-seen-player",
    w: 2560,
    h: 512,
};

/// The preview's box on the subtitle page: the player's room, the two are never read together. One of its own took more rows
/// from the icons (F-394).
pub const PREVIEW: Room = PLAYER;

/// The room on the image page, taken the first time it is asked for; `None` when the page is full.
pub fn room_on(cx: &Cx, room: Room) -> Option<ImageId> {
    let have = cx
        .memo
        .borrow()
        .get(room.name)
        .and_then(|v| v.first().copied());
    if have.is_some() {
        return have;
    }
    let slot = cx.images.borrow_mut().reserve(room.w, room.h)?;
    cx.memo.borrow_mut().insert(room.name, vec![slot.id]);
    Some(slot.id)
}

/// The lines of `text` laid out as the text node will draw them (`width` points to wrap in, at most `max_lines`, centred):
/// each line's rectangle in the block's own coordinates, and the block's width.
pub fn lines_of(
    cx: &Cx,
    text: &str,
    style: &TextStyle,
    width: Option<f32>,
    max_lines: Option<usize>,
) -> (Vec<LineRect>, f32) {
    let layout = cx
        .text
        .borrow_mut()
        .layout(text, style, width, max_lines, Align::Center);
    let block = layout.width();
    let rects = layout
        .lines()
        .iter()
        .map(|l| LineRect {
            x: (block - l.width) / 2.0,
            y: l.top,
            w: l.width,
            h: l.height,
        })
        .collect();
    (rects, block)
}

fn key_of(parts: &[f32], scale: f32, alpha: u32, room: &ImageId) -> [f32; 4] {
    // FNV-1a over the numbers that decide the picture, kept as four 16 bit pieces (exact in an f32).
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut put = |v: u32| {
        for b in v.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for p in parts {
        put((p * 100.0).round() as i32 as u32);
    }
    put((scale * 100.0).round() as u32);
    put(alpha);
    for u in room.uv {
        put(u.to_bits());
    }
    [
        (h & 0xFFFF) as f32,
        ((h >> 16) & 0xFFFF) as f32,
        ((h >> 32) & 0xFFFF) as f32,
        ((h >> 48) & 0xFFFF) as f32,
    ]
}

/// The box behind a text block `block` points wide whose lines are `lines` (text size `size` points), as a picture node to
/// be put behind the block, centred on it (aligned `TOP`); `None` when the image page has no room or the box is bigger
/// than the room (the caller then falls back to a plain rounded rectangle).
pub fn node(
    cx: &Cx,
    room: Room,
    lines: &[LineRect],
    block: f32,
    size: f32,
    alpha: u32,
) -> Option<Node> {
    if lines.is_empty() {
        return None;
    }
    let scale = cx.scale.get().max(0.5);
    let id = room_on(cx, room)?;
    let pad = size * PAD_VERTICAL_EM;
    let poly = outline(lines, size, 10);
    if poly.is_empty() {
        return None;
    }
    // Pixels: the block's centre is the room's centre, the box's top (pad above the first line) is the room's top.
    let (rw, rh) = (room.w as f32, room.h as f32);
    let px: Vec<(f32, f32)> = poly
        .iter()
        .map(|(x, y)| (((x - block / 2.0) * scale) + rw / 2.0, (y + pad) * scale))
        .collect();
    let (lo, hi) = px.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
        (lo.min(p.0), hi.max(p.0))
    });
    let bottom = px.iter().fold(f32::MIN, |m, p| m.max(p.1));
    if lo < 0.0 || hi > rw || bottom > rh {
        return None;
    }
    let mut parts: Vec<f32> = vec![block, size];
    for l in lines {
        parts.extend([l.x, l.y, l.w, l.h]);
    }
    let key = key_of(&parts, scale, alpha, &id);
    let seen = cx
        .memo
        .borrow()
        .get(room.seen)
        .and_then(|v| v.first().copied());
    if seen.map(|s| s.uv) != Some(key) {
        let mask = coverage(&px, room.w as usize, room.h as usize);
        let mut rgba = vec![0_u8; mask.len() * 4];
        for (i, m) in mask.iter().enumerate() {
            rgba[i * 4 + 3] = (m * alpha.min(255) as f32).round() as u8;
        }
        if !cx
            .images
            .borrow_mut()
            .rewrite_in(&id, room.w, room.h, &rgba)
        {
            return None;
        }
        cx.memo
            .borrow_mut()
            .insert(room.seen, vec![ImageId { uv: key }]);
    }
    Some(Node::image(id, rw / scale, rh / scale, 0.0).offset(0.0, -pad, Motion::Instant))
}

/// The fallback: one plain rounded rectangle over the whole block (used when [`node`] has no room).
pub fn plain(alpha: u32, size: f32) -> Node {
    Node::rect(
        Color::new(0.0, 0.0, 0.0, alpha.min(255) as f32 / 255.0),
        size * 0.3,
    )
}

/// Where the box sits relative to the block: the block is padded by this much on every side so the box fits around the
/// text (`PAD_SIDEWAYS_EM` / `PAD_VERTICAL_EM`) when the fallback rectangle is used.
pub fn padding(size: f32) -> (f32, f32) {
    (
        size * swiftly_support::subtitle_box::PAD_SIDEWAYS_EM,
        size * PAD_VERTICAL_EM,
    )
}
