//! The offer at the right end of the pill row: "skip intro" and "next episode" (`SwiftlyPlayerSkipPill` in
//! `PlayerControls.swift`, its slot in `PlayerScreen.swift:828-862`).
//!
//! The pill is always there: it rises 8 points while it fades in and sinks while it fades out, and it keeps the words it
//! last showed until it is gone. While the countdown runs, a second copy of its content lies on top, white with dark ink,
//! cut off on the right by what has not run yet.

use super::*;
use swiftly_motion::catalogue::Id;

/// `SwiftlyPending.playerSlotRise`: points the pill travels when it comes and goes.
const SLOT_RISE: f32 = 8.0;
/// `SwiftlyPending.playerSkipLit`: white at this alpha under the dark ink.
const LIT: Color = Color::new(1.0, 1.0, 1.0, 0.92);
/// `Size.playerPillLead`, `Size.playerPillTrail`.
const LEAD: f32 = 14.0;
const TRAIL: f32 = 18.0;
/// `SwiftlyPending.playerNextPillInk` (0x111111): the ink on a light pill.
pub(super) const INK: Color = Color::new(17.0 / 255.0, 17.0 / 255.0, 17.0 / 255.0, 1.0);

/// The share of the pill that is lit: the countdown itself, and under Reduce Motion its last full quarter
/// (`SteppedSkipFill`), so nothing sweeps but the time still shows.
fn lit_share(share: f64, reduce: bool) -> f32 {
    let share = share.clamp(0.0, 1.0);
    let share = if reduce {
        (share * 4.0).floor() / 4.0
    } else {
        share
    };
    share as f32
}

/// Whether the button shows (`offeringPresent && countdownShare == nil`): not behind the preview of a scrub, not before the
/// picture is there and not while another title loads.
fn shows(p: &Params) -> bool {
    matches!(p.offer.view, OfferView::Button { .. })
        && !p.c.scrubbing
        && !p.t.veil_up()
        && !p.switching
}

/// The pill's content once, in one ink; the second value is its width.
fn content(c: &Ctx<'_>, text: &str, ink: Color) -> (Node, f32) {
    let m = &c.m;
    let (word, width) = pill_word(c, text, ink);
    let row = Node::hstack(
        Align::Center,
        Some(dtok::SPACE_SM),
        vec![c.g.node("skip-end", m.glyph, ink), word],
    )
    .padding(ins(0.0, LEAD, 0.0, TRAIL));
    let full = LEAD + m.glyph + dtok::SPACE_SM + width + TRAIL;
    (
        row.frame(Some(full), Some(m.pill_h), Alignment::LEADING),
        full,
    )
}

/// What the offer takes from the pill row, its gap included: nothing while none is there, and nothing in a window so narrow
/// that it stands over the timeline.
pub(super) fn row_share(c: &Ctx<'_>) -> f32 {
    let m = &c.m;
    let above = m.bottom + m.bar_h + m.over_bar;
    let in_row = player_sheet_layout::offer_bottom(c.env.size.w, BAR_ROW_BOTTOM, above) < above;
    match &c.p.offer_last {
        Some((text, _)) if in_row && shows(c.p) => {
            LEAD + m.glyph + dtok::SPACE_SM + pill_word(c, text, ON_GLASS).1 + TRAIL + CAP_GAP
        }
        _ => 0.0,
    }
}

/// The desktop's offer pill in its slot.
pub(super) fn pill(c: &Ctx<'_>) -> Node {
    let (p, m) = (c.p, &c.m);
    let Some((text, share)) = &p.offer_last else {
        return Node::spacer().key("offer-none");
    };
    let up = shows(p);
    let (glass, full) = content(c, text, ON_GLASS);
    let mut layers = vec![glass.background(knob_glass(m.pill_h), Alignment::CENTER)];
    if let Some(share) = share {
        let (lit, _) = content(c, text, INK);
        layers.push(
            lit.background(Node::rect(LIT, m.pill_h / 2.0), Alignment::CENTER)
                .frame(
                    Some(full * lit_share(*share, c.env.reduce_motion)),
                    Some(m.pill_h),
                    Alignment::LEADING,
                )
                .clipped()
                .key("offer-fill"),
        );
    }
    let mut n = Node::zstack(Alignment::LEADING, layers).key("offer");
    if up && !menu_up(c) {
        n = n
            .tooltip(text.clone())
            .a11y_label(swiftly_ui::a11y::Role::Button, text.clone())
            .on_tap(Action::from("offer"));
    }
    let bottom = player_sheet_layout::offer_bottom(
        c.env.size.w,
        BAR_ROW_BOTTOM,
        m.bottom + m.bar_h + m.over_bar,
    );
    let motion = swiftly_ui::feel::of(if up { Id::SlotIn } else { Id::SlotOut });
    let rise = if up || c.env.reduce_motion {
        0.0
    } else {
        SLOT_RISE
    };
    let slot = fill_frame(
        n.padding(ins(0.0, m.edge, bottom, m.edge)),
        Alignment::BOTTOM_TRAILING,
    )
    .key("offer-slot")
    .opacity(if up { 1.0 } else { 0.0 }, motion)
    .offset(0.0, rise, motion);
    if up { slot } else { slot.a11y_hidden() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lit_part_is_the_share_and_steps_in_quarters_under_reduce_motion() {
        assert!((lit_share(0.4, false) - 0.4).abs() < 1e-6);
        assert!((lit_share(1.7, false) - 1.0).abs() < 1e-6);
        assert!((lit_share(-0.2, true)).abs() < 1e-6);
        assert!((lit_share(0.49, true) - 0.25).abs() < 1e-6);
        assert!((lit_share(0.5, true) - 0.5).abs() < 1e-6);
        assert!((lit_share(1.0, true) - 1.0).abs() < 1e-6);
    }
}
