//! How the content of a page stands while something larger than the page moves: a change of section
//! (`Shared/Style.swift` `SectionContent`: the content arrives a hair too small, held at its top edge) and the player over
//! the page (`Parts/PlayerRecede.swift`: the content steps back about the middle of what is visible). Only the content
//! moves. The page's ground, the look's glow, the veil above the page and the sidebar stand still.
use std::ops::Range;
use swiftly_design::look_generated::motion as role;
use swiftly_motion::catalogue::Id;
use swiftly_render::{DrawList, DrawQuad, QuadKind};

/// Where the content stands: its scale about `anchor` (points) and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stand {
    pub scale: f32,
    pub opacity: f32,
    pub anchor: (f32, f32),
}

/// Half a point of play when a quad is compared with the column it fills.
const PLAY: f32 = 0.5;

/// Whether the quad does not belong to the content of the column `left ..` of a canvas of `size`.
fn stands_still(q: &DrawQuad, left: f32, size: (f32, f32)) -> bool {
    let wide = q.rect.x <= left + PLAY && q.rect.max_x() >= size.0 - PLAY;
    let ground = wide && q.rect.y <= PLAY && q.rect.max_y() >= size.1 - PLAY;
    q.clip[2] <= left + PLAY
        || q.rect.max_x() <= left + PLAY
        || q.kind == QuadKind::Radial
        || matches!(q.kind, QuadKind::BackdropBlur | QuadKind::Gradient) && wide
        || q.kind == QuadKind::Shape && ground
}

/// Puts the content among the quads `part` of `list` where `stand` says; `left` is the start of the content column.
pub(crate) fn place(list: &mut DrawList, part: Range<usize>, left: f32, stand: Stand) {
    if stand.scale == 1.0 && stand.opacity == 1.0 {
        return;
    }
    let size = (list.width(), list.height());
    let k = stand.scale;
    let (ax, ay) = stand.anchor;
    let at_x = |v: f32| ax + (v - ax) * k;
    let at_y = |v: f32| ay + (v - ay) * k;
    let quads = list.quads_mut().iter_mut();
    for q in quads.take(part.end).skip(part.start) {
        if stands_still(q, left, size) {
            continue;
        }
        q.fade(stand.opacity);
        q.rect.x = at_x(q.rect.x);
        q.rect.y = at_y(q.rect.y);
        q.rect.w *= k;
        q.rect.h *= k;
        q.clip = [
            at_x(q.clip[0]).max(left),
            at_y(q.clip[1]).max(0.0),
            at_x(q.clip[2]).min(size.0),
            at_y(q.clip[3]).min(size.1),
        ];
        q.round_clip = [
            at_x(q.round_clip[0]),
            at_y(q.round_clip[1]),
            at_x(q.round_clip[2]),
            at_y(q.round_clip[3]),
            q.round_clip[4] * k,
        ];
        q.run_out = [at_x(q.run_out[0]), q.run_out[1] * k];
        q.radii.tl *= k;
        q.radii.tr *= k;
        q.radii.bl *= k;
        q.radii.br *= k;
        q.border_width *= k;
        q.blur *= k;
    }
}

/// The scale of a section's content `seconds` after it came to the front, `None` once it stands (`Theme.sectionMetric`,
/// `Theme.sectionSwitch`).
pub(crate) fn section_scale(seconds: f64) -> Option<f32> {
    let curve = Id::Section.curve();
    let from = role::SECTION.scale.unwrap_or(1.0);
    (seconds < curve.settle_seconds())
        .then(|| (from + (1.0 - from) * curve.progress(seconds.max(0.0))) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_render::{Color, Rect};

    fn list() -> DrawList {
        let mut l = DrawList::new(1000.0, 600.0, 1.0);
        // The page's ground, a row of the sidebar, a tile.
        l.fill(Rect::new(0.0, 0.0, 1000.0, 600.0), Color::BLACK, 0.0);
        l.fill(Rect::new(10.0, 40.0, 180.0, 30.0), Color::WHITE, 4.0);
        l.fill(Rect::new(300.0, 100.0, 100.0, 150.0), Color::WHITE, 10.0);
        l
    }

    #[test]
    fn only_the_content_moves() {
        let before = list();
        let mut l = before.clone();
        let stand = Stand {
            scale: 0.5,
            opacity: 0.5,
            anchor: (600.0, 300.0),
        };
        place(&mut l, 0..usize::MAX, 200.0, stand);
        let (a, b) = (before.quads(), l.quads());
        assert_eq!((a[0].rect, a[0].opacity), (b[0].rect, b[0].opacity));
        assert_eq!((a[1].rect, a[1].opacity), (b[1].rect, b[1].opacity));
        assert_eq!(b[2].rect, Rect::new(450.0, 200.0, 50.0, 75.0));
        assert_eq!((b[2].opacity, b[2].radii.tl), (0.5, 5.0));
        // What lies after the content is left alone.
        let mut l = before.clone();
        place(&mut l, 0..2, 200.0, stand);
        assert_eq!(l.quads()[2].rect, a[2].rect);
    }

    #[test]
    fn a_section_arrives_a_hair_too_small_and_ends_at_its_size() {
        assert_eq!(section_scale(0.0), Some(0.995));
        let mid = section_scale(0.08).unwrap();
        assert!(mid > 0.995 && mid < 1.0);
        assert_eq!(section_scale(5.0), None);
    }
}
