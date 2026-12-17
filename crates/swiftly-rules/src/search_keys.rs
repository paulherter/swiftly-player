//! Rules of the TV search keyboard and screen (SearchKeys.swift: `SearchKeys`, `SearchGroups`,
//! `SearchScreen`). Swift's `String` works on characters (grapheme clusters): "last", "drop last"
//! and "count == 1" below follow that, not the Unicode scalar.

use crate::display_rules::search_term_fits;
use unicode_segmentation::UnicodeSegmentation;

fn last_grapheme(term: &str) -> Option<&str> {
    term.graphemes(true).next_back()
}

/// Where a letter starts a word: at the very beginning, after a space, after a hyphen.
fn starts_word(term: &str) -> bool {
    last_grapheme(term).is_none_or(|g| g == " " || g == "-")
}

/// Columns of the TV keyboard grid.
pub const COLUMNS: usize = 6;

/// Digits and the hyphen, on every layout after the letters.
const DIGITS_HYPHEN: &str = "1234567890-";

/// The Latin letters of the English and German layouts.
const LATIN: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// The German keys after the letters: A, O, U with umlaut and the sharp s (as chars, they are keys, not a text).
const UMLAUT_KEYS: [char; 4] = ['\u{c4}', '\u{d6}', '\u{dc}', '\u{df}'];

/// The letter keys of the on-screen keyboard for an app language (the language code of the resolved
/// locale, e.g. "de", "ru"; anything unknown gets English). English: A-Z; German adds the umlauts and
/// the sharp s; Russian is the Cyrillic alphabet with Yo. Every layout ends with 0-9 and the hyphen.
/// There is no second page, so Russian has no Latin keys (the hardware keyboard still types them).
pub fn keys_for(language: &str) -> Vec<char> {
    let (letters, extra): (&str, &[char]) = match language.split(['-', '_']).next().unwrap_or("") {
        "de" => (LATIN, &UMLAUT_KEYS),
        "ru" => (
            "\u{410}\u{411}\u{412}\u{413}\u{414}\u{415}\u{401}\u{416}\u{417}\u{418}\u{419}\u{41a}\u{41b}\u{41c}\u{41d}\u{41e}\u{41f}\u{420}\u{421}\u{422}\u{423}\u{424}\u{425}\u{426}\u{427}\u{428}\u{429}\u{42a}\u{42b}\u{42c}\u{42d}\u{42e}\u{42f}",
            &[],
        ),
        _ => (LATIN, &[]),
    };
    letters
        .chars()
        .chain(extra.iter().copied())
        .chain(DIGITS_HYPHEN.chars())
        .collect()
}

/// The letter keys in rows of [`COLUMNS`]; the last row may be shorter, the space key goes there (or
/// into a row of its own when the last row is full).
pub fn letter_rows(language: &str) -> Vec<Vec<char>> {
    keys_for(language)
        .chunks(COLUMNS)
        .map(<[char]>::to_vec)
        .collect()
}

/// What typing this key adds: a capital at the start of a word, otherwise lower case. The sharp
/// s stays lower case (its capital form is two characters).
pub fn typed(character: &str, term: &str) -> String {
    let one = character.to_lowercase();
    let capital = character.to_uppercase();
    let add = if starts_word(term) && capital.graphemes(true).count() == 1 {
        capital
    } else {
        one
    };
    format!("{term}{add}")
}

/// A space makes sense after a character that is not a space already.
pub fn space_fits(term: &str) -> bool {
    last_grapheme(term).is_some_and(|g| g != " ")
}

/// `withSpace`.
pub fn with_space(term: &str) -> String {
    if space_fits(term) {
        format!("{term} ")
    } else {
        term.to_owned()
    }
}

/// `withoutLast`: drops one character (grapheme cluster).
pub fn without_last(term: &str) -> String {
    match last_grapheme(term) {
        Some(g) => term[..term.len() - g.len()].to_owned(),
        None => String::new(),
    }
}

/// Swift `Character.isLetter` / `isNumber` look at the first scalar of the character.
fn is_letter_or_number(grapheme: &str) -> bool {
    grapheme
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c.is_numeric())
}

/// Text from a hardware keyboard: letters, digits and the hyphen are taken like the keys, a
/// space like the space key. Anything else is ignored.
pub fn hardware(text: &str, term: &str) -> String {
    let mut result = term.to_owned();
    for ch in text.graphemes(true) {
        if ch == " " {
            result = with_space(&result);
        } else if is_letter_or_number(ch) || ch == "-" {
            result = typed(ch, &result);
        }
    }
    result
}

/// `SearchGroups.showsTitles`: block titles only when more than one block stands there.
pub fn shows_titles(series: i64, films: i64, requests: i64) -> bool {
    [series, films, requests].iter().filter(|n| **n > 0).count() > 1
}

/// `SearchScreen.state`: `history`, `start`, `loading`, `blank`, `hits`, `nothing`, `disrupted`.
pub fn screen_state(
    term: &str,
    history_count: i64,
    has_hits: bool,
    answered: bool,
    disrupted: bool,
    waited: bool,
) -> &'static str {
    if !search_term_fits(term) {
        return if history_count > 0 {
            "history"
        } else {
            "start"
        };
    }
    if disrupted {
        "disrupted"
    } else if has_hits {
        "hits"
    } else if answered {
        "nothing"
    } else if waited {
        "loading"
    } else {
        "blank"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitals_at_word_starts() {
        assert_eq!(typed("A", ""), "A");
        assert_eq!(typed("B", "A"), "Ab");
        assert_eq!(typed("M", "Tatort "), "Tatort M");
        assert_eq!(typed("ß", ""), "ß");
        assert_eq!(hardware("tatort münster", ""), "Tatort Münster");
    }

    #[test]
    fn key_sets_follow_the_language() {
        let en = keys_for("en");
        assert_eq!(
            en.iter().collect::<String>(),
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890-"
        );
        assert_eq!(keys_for("fr"), en, "unknown languages get English");
        assert_eq!(keys_for(""), en);
        let de = keys_for("de");
        assert_eq!(
            de.iter().collect::<String>(),
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ\u{c4}\u{d6}\u{dc}\u{df}1234567890-"
        );
        assert_eq!(keys_for("de-AT"), de);
        let ru = keys_for("ru");
        assert_eq!(ru.len(), 33 + 11);
        assert!(
            ru.contains(&'\u{401}')
                && ru.contains(&'\u{42f}')
                && ru.contains(&'0')
                && ru.contains(&'-')
        );
        assert!(!ru.contains(&'A'));
        for lang in ["en", "de", "ru"] {
            let rows = letter_rows(lang);
            assert!(rows[..rows.len() - 1].iter().all(|r| r.len() == COLUMNS));
            assert_eq!(rows.concat(), keys_for(lang));
        }
        assert_eq!(letter_rows("de").len(), 7, "the German grid is the old one");
    }

    #[test]
    fn cyrillic_typing() {
        assert_eq!(typed("\u{416}", ""), "\u{416}");
        assert_eq!(typed("\u{416}", "\u{410}"), "\u{410}\u{436}");
        assert_eq!(
            hardware("\u{436}\u{438}\u{437}\u{43d}\u{44c}", ""),
            "\u{416}\u{438}\u{437}\u{43d}\u{44c}"
        );
    }

    #[test]
    fn delete_takes_a_whole_character() {
        assert_eq!(without_last("Ae\u{301}"), "A");
        assert_eq!(without_last(""), "");
        assert!(!space_fits("") && !space_fits("a ") && space_fits("a"));
        assert_eq!(with_space("a "), "a ");
    }

    #[test]
    fn blocks_and_screen() {
        assert!(!shows_titles(3, 0, 0) && shows_titles(1, 1, 0));
        assert_eq!(screen_state("", 2, false, false, false, false), "history");
        assert_eq!(screen_state("", 0, false, false, false, false), "start");
    }
}
