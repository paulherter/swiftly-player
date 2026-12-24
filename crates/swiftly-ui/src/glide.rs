//! What a list does when one of its members comes, goes or changes its place (SwiftUI's `withAnimation` around a `ForEach`):
//! the member that comes fades in, the one that goes fades out where it stood, and the others glide from their old places to
//! the new ones.
//!
//! A member says so with [`Node::listed`] (or [`Node::glides`] for the gliding alone). The layout is the new one at once, so
//! taps, focus and the scroll range are right from the first frame; only the drawing starts at the old place. A member glides
//! when the members of its parent change, never when the window or the parent gets another size: then it is simply there.
//! Changing course on the way keeps position and speed. Under Reduce Motion only the fades remain.

use crate::anim::{Animated, Motion};
use crate::tree::{NodeState, RNode};
use crate::view::{Key, Node};
use std::collections::HashMap;
use swiftly_layout::Kind;

impl Node {
    /// Glides from its old place in the parent to the new one with `motion` when a member of the parent comes, goes or
    /// changes its place. Needs a `key`, or the node is told apart by its position alone.
    #[must_use]
    pub fn glides(mut self, motion: Motion) -> Node {
        self.glide = Some(motion);
        self
    }

    /// The appear and exit animations play only while the parent stays: what comes or goes together with its parent does so
    /// as a part of it (SwiftUI runs the transition of the outermost view that is inserted or removed).
    #[must_use]
    pub fn with_parent(mut self) -> Node {
        self.with_parent = true;
        self
    }

    /// A member of a list under `key`: it fades in and out, and its neighbours close the gap (`Theme.reveal`). It takes the
    /// node's opacity and motion for the fade, so a node with its own is wrapped first.
    #[must_use]
    pub fn listed(self, key: impl Into<Key>) -> Node {
        let motion = crate::feel::reveal();
        self.appear_from(1.0, 0.0)
            .exit_to(1.0, 0.0)
            .opacity(1.0, motion)
            .with_parent()
            .glides(motion)
            .key(key)
    }

    /// Nothing to play when it first appears.
    pub(crate) fn stand_still(&mut self) {
        self.appear = None;
        self.appear_offset = None;
        self.frame_appear = None;
    }
}

/// Where a node stands in its parent, and where it is drawn on the way there.
pub(crate) struct Glide {
    x: Animated,
    y: Animated,
    slot: Option<(f32, f32)>,
    /// The gliding members of this node in the last build; `None` until it has been through one.
    members: Option<u64>,
}

impl Default for Glide {
    fn default() -> Glide {
        Glide {
            x: Animated::new(0.0),
            y: Animated::new(0.0),
            slot: None,
            members: None,
        }
    }
}

impl Glide {
    /// The node was already there in an earlier build.
    pub fn stands(&self) -> bool {
        self.members.is_some()
    }
    pub fn is_active(&self) -> bool {
        self.x.is_active() || self.y.is_active()
    }
    pub fn advance(&mut self, now: f64) {
        self.x.advance(now);
        self.y.advance(now);
    }
    /// How far from its place the node is drawn.
    pub fn offset(&self) -> (f32, f32) {
        self.slot.map_or((0.0, 0.0), |(x, y)| {
            (self.x.value() as f32 - x, self.y.value() as f32 - y)
        })
    }
    /// The node's place is `at` now: it glides there with `motion`, or is there (no motion, or its first place).
    fn place(&mut self, at: (f32, f32), motion: Option<Motion>, now: f64) {
        if self.slot == Some(at) {
            return;
        }
        match motion.filter(|_| self.slot.is_some()) {
            Some(m) => {
                self.x.set_target(f64::from(at.0), now, m);
                self.y.set_target(f64::from(at.1), now, m);
            }
            None => {
                self.x = Animated::new(f64::from(at.0));
                self.y = Animated::new(f64::from(at.1));
            }
        }
        self.slot = Some(at);
    }
}

/// Which gliding members `n` has: their identities in order. A lazy list knows only the ones near the window, so its number
/// of items stands for them.
fn members_of(n: &RNode) -> u64 {
    match &n.kind {
        Kind::LazyStack(s) => s.items.count() as u64,
        _ => n
            .children
            .iter()
            .filter(|c| c.glide.is_some())
            .fold(0, |h, c| (h ^ c.id).wrapping_mul(0x0100_0000_01b3)),
    }
}

/// After a layout: sends every gliding node whose parent's members changed to its new place, and notes the places.
pub(crate) fn follow(n: &RNode, states: &mut HashMap<u64, NodeState>, now: f64, reduce: bool) {
    let members = members_of(n);
    let before = states
        .get_mut(&n.id)
        .and_then(|s| s.glide.members.replace(members));
    let changed = before.is_some_and(|b| b != members);
    let items = n.lazy.iter().flat_map(|l| &l.items);
    for c in items.chain(&n.children) {
        if let Some(motion) = c.glide
            && let Some(st) = states.get_mut(&c.id)
        {
            let motion = (changed && !reduce).then_some(motion);
            st.glide.place((c.frame.x, c.frame.y), motion, now);
        }
        follow(c, states, now, reduce);
    }
}

#[cfg(test)]
mod tests {
    use crate::{Cx, Env, Idiom, Node, Ui};
    use swiftly_layout::{Align, Alignment, Axis, Size};
    use swiftly_render::{Color, DrawList};

    /// The rows and whether they stand in a lazy list: 100 x 20 each, named by a number, each its own shade of red.
    #[derive(Clone, PartialEq)]
    struct Parts(Vec<u8>, bool);

    fn row(n: u8) -> Node {
        Node::rect(Color::new(f32::from(n) / 100.0, 0.0, 0.0, 1.0), 0.0)
            .frame(Some(100.0), Some(20.0), Alignment::TOP_LEADING)
            .listed(u64::from(n))
    }

    fn list(p: &Parts) -> Node {
        let rows = p.0.clone();
        if p.1 {
            let count = rows.len();
            let size = Size::new(100.0, 20.0);
            let build = move |i: usize| row(rows[i]);
            Node::lazy_stack(Axis::Vertical, 0.0, count, size, 0.0, 0.0, build)
        } else {
            Node::vstack(Align::Start, Some(0.0), rows.into_iter().map(row).collect())
        }
    }

    fn ui(rows: &[u8], lazy: bool, reduce: bool) -> Ui<Parts> {
        let mut env = Env::new(Size::new(200.0, 200.0), 1.0, Idiom::Desktop);
        env.reduce_motion = reduce;
        let view = |p: &Parts, _: &Env, _: &Cx| Node::scroll(Axis::Vertical, None, list(p));
        let mut ui = Ui::new(view, Parts(rows.to_vec(), lazy), env, Cx::deterministic());
        let _ = ui.frame(0.0);
        ui
    }

    /// Where row `n` is drawn and how strongly.
    fn seen(list: &DrawList, n: u8) -> Option<(f32, f32)> {
        list.quads()
            .iter()
            .find(|q| (q.color.r - f32::from(n) / 100.0).abs() < 1e-4 && q.rect.w > 99.0)
            .map(|q| (q.rect.y, q.opacity))
    }

    #[test]
    fn a_row_that_goes_fades_in_place_and_the_rest_close_the_gap() {
        for lazy in [false, true] {
            let mut ui = ui(&[10, 20, 30], lazy, false);
            assert_eq!(seen(&ui.frame(10.0), 30), Some((40.0, 1.0)));
            ui.set_parts(Parts(vec![10, 30], lazy));
            assert_eq!(
                seen(&ui.frame(10.0), 30).unwrap().0,
                40.0,
                "starts where it was"
            );
            let half = ui.frame(70.0);
            let (y, alpha) = seen(&half, 30).unwrap();
            assert!(y > 20.0 && y < 40.0, "on its way: {y}");
            assert_eq!(alpha, 1.0);
            let (y, alpha) = seen(&half, 20).unwrap();
            assert_eq!(y, 20.0, "the row that goes stays put");
            assert!(alpha > 0.0 && alpha < 1.0, "and fades: {alpha}");
            assert_eq!(seen(&half, 10), Some((0.0, 1.0)));
            let _ = ui.frame(3000.0);
            let end = ui.frame(3001.0);
            assert_eq!(seen(&end, 30), Some((20.0, 1.0)));
            assert_eq!(seen(&end, 20), None);
            assert!(!ui.needs_frame());
        }
    }

    #[test]
    fn a_row_that_comes_fades_in_and_the_first_rows_are_simply_there() {
        for lazy in [false, true] {
            let mut ui = ui(&[10, 30], lazy, false);
            assert_eq!(seen(&ui.frame(1.0), 10), Some((0.0, 1.0)));
            ui.set_parts(Parts(vec![10, 20, 30], lazy));
            let list = ui.frame(60.0);
            let (y, alpha) = seen(&list, 20).unwrap();
            assert_eq!(y, 20.0);
            assert!(alpha > 0.0 && alpha < 1.0, "fades in: {alpha}");
            let (y, _) = seen(&list, 30).unwrap();
            assert!(y > 20.0 && y < 40.0, "makes room: {y}");
        }
    }

    #[test]
    fn a_change_of_mind_turns_around_without_a_jump() {
        let mut ui = ui(&[10, 20, 30], false, false);
        ui.set_parts(Parts(vec![10, 30], false));
        let _ = ui.frame(0.0);
        let there = seen(&ui.frame(70.0), 30).unwrap().0;
        ui.set_parts(Parts(vec![10, 20, 30], false));
        let back = seen(&ui.frame(70.0), 30).unwrap().0;
        assert!((there - back).abs() < 0.01, "{there} {back}");
        let _ = ui.frame(3000.0);
        assert_eq!(seen(&ui.frame(3001.0), 30), Some((40.0, 1.0)));
        assert_eq!(seen(&ui.frame(3001.0), 20), Some((20.0, 1.0)));
    }

    #[test]
    fn less_motion_keeps_the_fade_and_drops_the_glide() {
        let mut ui = ui(&[10, 20, 30], false, true);
        ui.set_parts(Parts(vec![10, 30], false));
        let _ = ui.frame(0.0);
        let list = ui.frame(30.0);
        assert_eq!(seen(&list, 30), Some((20.0, 1.0)));
        assert!(seen(&list, 20).is_some_and(|(_, a)| a > 0.0 && a < 1.0));
    }
}
