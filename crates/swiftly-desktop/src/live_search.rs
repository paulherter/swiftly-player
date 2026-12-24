//! The channels of Live TV in the search (`SearchView.channels`): what the core finds for the typed word in the whole list,
//! whatever group is chosen on the Live TV page, drawn as the app's own channel row (`LivePortraitRow`).

use crate::forms::{self, Fm};
use crate::home::ins;
use crate::live_page::{Row, free_logo, onest_text, programme_name, row_of};
use crate::live_tv::LiveTv;
use swiftly_design::tokens_generated::{color, touch};
use swiftly_layout::{Align, Alignment};
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::color;
use swiftly_ui::{Cx, Node};

/// The number's column and the room behind it, the logo, and the room before and behind the words.
const NUMBER: f32 = 44.0;
const NUMBER_GAP: f32 = 8.0;
const LOGO: f32 = 64.0;
const WORDS_LEAD: f32 = 12.0;
const WORDS_END: f32 = 20.0;
const ROW_H: f32 = 76.0;
/// The page margin the row is built for, the size of the number and how wide one digit of it is.
const MARGIN: f32 = 20.0;
const NUMBER_SIZE: f32 = 12.0;
const DIGIT_W: f32 = 7.8;
/// Where the hairline between two rows starts (`xl * 5 + sm + xs`).
const LINE_LEAD: f32 = 132.0;

/// The channels `word` finds, best match first, and whether none are found only because they are still loading. The core
/// searches beside the list, so the Live TV page keeps the search of its own, and fetches what airs on the best hits.
pub(crate) fn found(tv: &LiveTv, word: &str) -> (Vec<Row>, bool) {
    if word.trim().is_empty() {
        return (Vec::new(), false);
    }
    let state = tv.vm().channels().find(word);
    let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
    let now = tv.now_ms();
    let rows = state
        .search_rows()
        .into_iter()
        .map(|r| row_of(tv, &tr, now, r))
        .collect();
    (rows, state.search_hits().waiting)
}

/// How wide the words of a row are on a page `w` wide.
fn words_width(w: f32) -> f32 {
    (w - NUMBER - NUMBER_GAP - LOGO - WORDS_LEAD - WORDS_END).max(80.0)
}

/// The number's column, the room behind it and the size of its text. Up to three digits end 8 before the logo; a longer number
/// starts at the page margin instead of left of it: it takes half of that gap and gets a little smaller.
fn number_column(number: &str) -> (f32, f32, f32) {
    let digits = number.chars().count();
    if digits <= 3 {
        return (NUMBER, NUMBER_GAP, NUMBER_SIZE);
    }
    let gap = NUMBER_GAP / 2.0;
    let column = NUMBER + NUMBER_GAP - gap;
    let full = digits as f32 * DIGIT_W;
    let scale = ((column - MARGIN) / full).clamp(0.5, 1.0);
    (column, gap, NUMBER_SIZE * scale)
}

/// How far the row moves in on a page with the margin `edge`, so the number stands under the heading.
pub(crate) fn lead(edge: f32) -> f32 {
    (edge - MARGIN).max(0.0)
}

/// One channel, `w` wide: number, logo, what airs with the time left, the bar and what comes next. A tap (`chan:<id>`) tunes
/// it.
pub(crate) fn row_node(
    cx: &Cx,
    f: &Fm,
    hub: Option<&crate::hub::ImageHub>,
    r: &Row,
    w: f32,
) -> Node {
    let words = words_width(w);
    let (number_w, number_gap, number_size) = number_column(&r.number);
    let quiet = |s: &str| onest_text(cx, s, (12.0, 400, 0.0), color::TEXT_TERTIARY, true);
    let lines = if let Some(now) = &r.now {
        let title = onest_text(
            cx,
            &programme_name(now, r.episode.as_deref()),
            (15.0, 600, 0.0),
            color::TEXT_PRIMARY,
            false,
        );
        let mut first = vec![crate::browse::wide(title, Alignment::LEADING).layout_priority(1.0)];
        if let Some(left) = &r.remaining {
            first.push(quiet(left).fixed_size(true, false));
        }
        let bar = Node::rect(color(crate::look_glow::accent()), 2.0)
            .frame(
                Some(words * r.progress.clamp(0.0, 1.0)),
                Some(touch::SIZE_PROGRESS_HEIGHT),
                Alignment::LEADING,
            )
            .frame(
                Some(words),
                Some(touch::SIZE_PROGRESS_HEIGHT),
                Alignment::LEADING,
            )
            .background(
                Node::rect(
                    swiftly_render::Color::new(1.0, 1.0, 1.0, crate::home::mac::PROGRESS_TRACK),
                    2.0,
                ),
                Alignment::CENTER,
            );
        let mut lines = vec![
            Node::hstack(Align::Center, Some(8.0), first).frame(
                Some(words),
                None,
                Alignment::LEADING,
            ),
            bar,
        ];
        lines.extend(r.after.as_deref().map(quiet));
        lines
    } else {
        vec![
            onest_text(
                cx,
                swiftly_l10n::tr("Keine Programmdaten"),
                (15.0, 600, 0.0),
                color::TEXT_SECONDARY,
                false,
            ),
            quiet(swiftly_l10n::tr("Umschalten geht trotzdem")),
        ]
    };
    let row = Node::hstack(
        Align::Center,
        Some(0.0),
        vec![
            onest_text(
                cx,
                &r.number,
                (number_size, 400, 0.0),
                color::TEXT_TERTIARY,
                true,
            )
            .frame(Some(number_w), None, Alignment::TRAILING)
            .padding(ins(0.0, 0.0, 0.0, number_gap)),
            free_logo(cx, hub, r),
            Node::vstack(Align::Start, Some(4.0), lines)
                .frame(Some(words), None, Alignment::LEADING)
                .padding(ins(0.0, WORDS_LEAD, 0.0, WORDS_END)),
        ],
    )
    .frame(Some(w), Some(ROW_H), Alignment::LEADING)
    .overlay(
        Node::rect(color(color::BORDER_HAIRLINE), 0.0)
            .frame(Some((w - LINE_LEAD).max(0.0)), Some(1.0), Alignment::CENTER)
            .padding(ins(0.0, LINE_LEAD, 0.0, 0.0)),
        Alignment::TOP_LEADING,
    )
    .a11y(A11yNode::new("", Role::Button, r.label.as_str()));
    forms::row_wash(forms::tappable_kb(row, f, &format!("chan:{}", r.id), 0.0))
        .press_style(swiftly_ui::interact::PressStyle::Row)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of a row are as wide as the page: number 44 + 8, logo 64, words 12 in and 20 from the end.
    #[test]
    fn the_words_take_what_the_number_and_the_logo_leave() {
        assert_eq!(words_width(1000.0), 852.0);
        assert_eq!(words_width(100.0), 80.0, "never less than a word");
    }

    /// The logo stands at the same place behind every number, and no number up to four digits starts left of the margin.
    #[test]
    fn a_long_number_stays_inside_the_page_margin() {
        for number in ["7", "101", "1100", "100.1", "10001"] {
            let (column, gap, size) = number_column(number);
            assert_eq!(column + gap, NUMBER + NUMBER_GAP);
            let text = number.len() as f32 * DIGIT_W * size / NUMBER_SIZE;
            assert!(
                column - text >= MARGIN - 0.01,
                "{number} starts at {}",
                column - text
            );
        }
        assert_eq!(
            number_column("101").2,
            NUMBER_SIZE,
            "three digits keep their size"
        );
        assert_eq!((lead(28.0), lead(16.0)), (8.0, 0.0));
    }
}
