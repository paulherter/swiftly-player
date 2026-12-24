//! A label placed in the width it asked for is never cut: the engine proposes that width again after adding and taking
//! off the padding around it, and the float rounding of that round trip must not cost a letter ("Serien" -> "Seri…").

use swiftly_design::tokens::tv;
use swiftly_layout::Proposal;
use swiftly_text::TextStyle;
use swiftly_ui::Cx;

#[test]
fn a_label_with_padding_keeps_every_letter_in_its_own_width() {
    let cx = Cx::deterministic();
    let mut cut = Vec::new();
    for label in [
        "Start",
        "Filme",
        "Serien",
        "Suche",
        "Weiterschauen",
        "Nächste Folge",
        "Zuletzt hinzugefügt",
        "Merkliste",
        "Herunterladen",
        "Einstellungen",
        "Abbrechen",
        "Erneut versuchen",
    ] {
        for style in [
            TextStyle::from(tv::text::BUTTON),
            TextStyle::new(13.0, 500),
            TextStyle::new(15.0, 600),
            TextStyle::new(17.0, 600),
            TextStyle::new(20.0, 700),
        ] {
            let natural = cx.measure_text(label, &style, Some(1), Proposal::NIL);
            for side in [6.0f32, 8.0, 10.0, 12.0, 14.0, 16.0, 20.0, 28.0] {
                let given = (natural.w + 2.0 * side) - 2.0 * side;
                let placed =
                    cx.measure_text(label, &style, Some(1), Proposal::new(Some(given), None));
                if placed != natural {
                    cut.push(format!(
                        "{label} {} pt, padding {side}: {} -> {}",
                        style.size, natural.w, placed.w
                    ));
                }
            }
        }
    }
    assert!(
        cut.is_empty(),
        "{} of 480 labels are cut:\n{}",
        cut.len(),
        cut.join("\n")
    );
}
