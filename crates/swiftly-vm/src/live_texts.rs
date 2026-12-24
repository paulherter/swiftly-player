//! Live TV texts every shell shows the same way: the remaining time of the running program and the age of a stale
//! guide. Resolved in the user's language here, never formatted in a shell.

use swiftly_l10n::{Arg, Translator};
use swiftly_livetv::UtcMs;
use swiftly_livetv::time::ZoneOffset;

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;

/// The time left as words: "Noch 55 Min.", "Noch 1 Std. 8 Min.", "Noch 2 Std."; with `capital` false the
/// same in lower case for the middle of a line ("noch 1 Std. 8 Min."). `minutes` below 1 counts as 1.
pub fn remaining_words(translator: &Translator, minutes: i64, capital: bool) -> String {
    let minutes = minutes.max(1);
    let (h, m) = (minutes / 60, minutes % 60);
    const CAPITAL: [&str; 3] = [
        "Noch %lld Min.",
        "Noch %lld Std.",
        "Noch %lld Std. %lld Min.",
    ];
    const LOWER: [&str; 3] = [
        "noch %lld Min.",
        "noch %lld Std.",
        "noch %lld Std. %lld Min.",
    ];
    let [min_key, hour_key, both_key] = if capital { CAPITAL } else { LOWER };
    if h == 0 {
        translator.t_args(min_key, &[Arg::Int(m)])
    } else if m == 0 {
        translator.t_args(hour_key, &[Arg::Int(h)])
    } else {
        translator.t_args(both_key, &[Arg::Int(h), Arg::Int(m)])
    }
}

/// "Noch 12 Min." / "Noch 1 Std. 8 Min." for a program that ends at `end_ms`; `None` once it is over. Rounded up
/// to whole minutes.
pub fn remaining_text(translator: &Translator, now_ms: i64, end_ms: i64) -> Option<String> {
    (end_ms > now_ms).then(|| {
        let minutes = (end_ms - now_ms + MINUTE_MS - 1) / MINUTE_MS;
        remaining_words(translator, minutes, true)
    })
}

/// `HH:MM` of `t` on the local clock of `zone`.
pub fn clock_text(zone: &dyn ZoneOffset, t: UtcMs) -> String {
    let local = t + i64::from(zone.offset_minutes(t)) * MINUTE_MS;
    let m = local.rem_euclid(DAY_MS) / MINUTE_MS;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The line under a row: "Danach 20:15 Tagesschau" for the program that follows, "Danach keine Daten" when the
/// guide has none. `next` is its start and title.
pub fn after_text(
    translator: &Translator,
    zone: &dyn ZoneOffset,
    next: Option<(UtcMs, &str)>,
) -> String {
    match next {
        Some((start, title)) => translator.t_args(
            "Danach %@ %@",
            &[
                Arg::Str(clock_text(zone, start)),
                Arg::Str(title.to_owned()),
            ],
        ),
        None => translator.t("Danach keine Daten"),
    }
}

/// The time line of a program seen at the chosen time `at`: "seit 20:15, bis 21:45" when it started before `at`,
/// else "20:15\u{2013}21:45" (local clock, en dash).
pub fn range_text(
    translator: &Translator,
    zone: &dyn ZoneOffset,
    start: UtcMs,
    end: UtcMs,
    at: UtcMs,
) -> String {
    let (s, e) = (clock_text(zone, start), clock_text(zone, end));
    if start < at {
        translator.t_args("seit %@, bis %@", &[Arg::Str(s), Arg::Str(e)])
    } else {
        format!("{s}\u{2013}{e}")
    }
}

/// The two ready lines of a guide row (see [`crate::guide_vm::GuideVm::row_texts`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowTexts {
    /// For a chosen time: "seit 20:15, bis 21:45" or "20:15\u{2013}21:45"; `None` for the airing row or when nothing
    /// airs at that time.
    pub range_text: Option<String>,
    /// "Danach 21:45 Titel" / "Danach keine Daten" (airing row); for a chosen time only when a next program
    /// exists. `None` when nothing airs.
    pub after_text: Option<String>,
}

/// The lines for one channel from its now/next: `at_chosen` is `None` for the airing row ("Jetzt").
pub fn row_texts(
    translator: &Translator,
    zone: &dyn ZoneOffset,
    nn: &swiftly_livetv::NowNext,
    at_chosen: Option<UtcMs>,
) -> RowTexts {
    let Some(now) = &nn.now else {
        return RowTexts::default();
    };
    let next = nn.next.as_ref().map(|p| (p.start, p.title.as_str()));
    match at_chosen {
        None => RowTexts {
            range_text: None,
            after_text: Some(after_text(translator, zone, next)),
        },
        Some(at) => RowTexts {
            range_text: Some(range_text(translator, zone, now.start, now.end, at)),
            after_text: next.map(|n| after_text(translator, zone, Some(n))),
        },
    }
}

/// "Aktualisiert vor 2 Min." for a guide fetched at `fetched_ms`; "Aktualisiert gerade eben" under a minute.
pub fn updated_text(translator: &Translator, now_ms: i64, fetched_ms: i64) -> String {
    let age = (now_ms - fetched_ms).max(0);
    let ago = if age < MINUTE_MS {
        translator.t("gerade eben")
    } else if age < HOUR_MS {
        translator.t_args("vor %lld Min.", &[Arg::Int(age / MINUTE_MS)])
    } else if age < DAY_MS {
        translator.t_args("vor %lld Std.", &[Arg::Int(age / HOUR_MS)])
    } else {
        translator.plural("vor %lld Tagen", age / DAY_MS, &[])
    };
    translator.t_args("Aktualisiert %@", &[Arg::Str(ago)])
}

/// The line under a search hit: "Das Erste \u{b7} l\u{e4}uft \u{b7} noch 12 Min." for a program on air, "Das Erste \u{b7}
/// 20:15\u{2013}21:45" for a later one (local clock). The channel name is left out when empty; `noch \u{2026}` is left
/// out once the program is over.
pub fn hit_meta_text(
    translator: &Translator,
    zone: &dyn ZoneOffset,
    channel_name: &str,
    start: UtcMs,
    end: UtcMs,
    now_ms: i64,
    airing: bool,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !channel_name.is_empty() {
        parts.push(channel_name.to_owned());
    }
    if airing {
        parts.push(translator.t("l\u{e4}uft"));
        if end > now_ms {
            let minutes = (end - now_ms + MINUTE_MS - 1) / MINUTE_MS;
            parts.push(remaining_words(translator, minutes, false));
        }
    } else {
        parts.push(format!(
            "{}\u{2013}{}",
            clock_text(zone, start),
            clock_text(zone, end)
        ));
    }
    parts.join(" \u{b7} ")
}

/// The length of a program as words: "45 Min.", "1 Std.", "1 Std. 5 Min." (below 1 counts as 1).
pub fn duration_words(translator: &Translator, minutes: i64) -> String {
    let minutes = minutes.max(1);
    let (h, m) = (minutes / 60, minutes % 60);
    if h == 0 {
        translator.t_args("%lld Min.", &[Arg::Int(m)])
    } else if m == 0 {
        translator.t_args("%lld Std.", &[Arg::Int(h)])
    } else {
        translator.t_args("%lld Std. %lld Min.", &[Arg::Int(h), Arg::Int(m)])
    }
}

/// The time until a program starts as words: "in 5 Min.", "in 1 Std.", "in 1 Std. 5 Min." (below 1 counts as 1).
pub fn starts_in_words(translator: &Translator, minutes: i64) -> String {
    let minutes = minutes.max(1);
    let (h, m) = (minutes / 60, minutes % 60);
    if h == 0 {
        translator.t_args("in %lld Min.", &[Arg::Int(m)])
    } else if m == 0 {
        translator.t_args("in %lld Std.", &[Arg::Int(h)])
    } else {
        translator.t_args("in %lld Std. %lld Min.", &[Arg::Int(h), Arg::Int(m)])
    }
}

/// The button that tunes a channel from a detail sheet: "Das Erste einschalten".
pub fn tune_label(translator: &Translator, channel_name: &str) -> String {
    translator.t_args("%@ einschalten", &[Arg::Str(channel_name.to_owned())])
}

/// The meta line of a program's detail: "Sport \u{b7} 45 Min. \u{b7} in 1 Std. 5 Min." for one that has not started,
/// "Sport \u{b7} 45 Min. \u{b7} noch 12 Min." while it airs, "Sport \u{b7} 45 Min." once it is over. The genre is left
/// out when the server sent none.
pub fn detail_meta_text(
    translator: &Translator,
    genre: Option<&str>,
    start: UtcMs,
    end: UtcMs,
    now_ms: i64,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(g) = genre.filter(|g| !g.is_empty()) {
        parts.push(g.to_owned());
    }
    parts.push(duration_words(
        translator,
        (end - start + MINUTE_MS / 2) / MINUTE_MS,
    ));
    if start > now_ms {
        parts.push(starts_in_words(
            translator,
            (start - now_ms + MINUTE_MS - 1) / MINUTE_MS,
        ));
    } else if end > now_ms {
        parts.push(remaining_words(
            translator,
            (end - now_ms + MINUTE_MS - 1) / MINUTE_MS,
            false,
        ));
    }
    parts.join(" \u{b7} ")
}

/// The line under a search hit of the TV list, whose start time has its own column: "Das Erste \u{b7} l\u{e4}uft \u{b7}
/// noch 12 Min." for a program on air, "Das Erste \u{b7} heute" / "Das Erste \u{b7} morgen" for a later one (days of the
/// local clock). A day further out leaves the day word out.
pub fn hit_day_meta_text(
    translator: &Translator,
    zone: &dyn ZoneOffset,
    channel_name: &str,
    start: UtcMs,
    end: UtcMs,
    now_ms: i64,
    airing: bool,
) -> String {
    if airing {
        return hit_meta_text(translator, zone, channel_name, start, end, now_ms, airing);
    }
    let day = |t: UtcMs| (t + i64::from(zone.offset_minutes(t)) * MINUTE_MS).div_euclid(DAY_MS);
    let mut parts: Vec<String> = Vec::new();
    if !channel_name.is_empty() {
        parts.push(channel_name.to_owned());
    }
    match day(start) - day(now_ms) {
        0 => parts.push(translator.t("heute")),
        1 => parts.push(translator.t("morgen")),
        _ => {}
    }
    parts.join(" \u{b7} ")
}

/// "Aktualisiert vor 2 Min." for a guide that is stale (or offline with a stored copy) and was fetched at `fetched_ms`;
/// `None` in every other state and when no fetch time is known.
pub fn guide_updated_text(
    translator: &Translator,
    state: &swiftly_livetv::guide_state::GuideState,
    now_ms: i64,
) -> Option<String> {
    use swiftly_livetv::guide_state::GuideState as S;
    match state {
        S::Stale { fetched, .. }
        | S::Offline {
            has_cache: true,
            fetched,
        } if *fetched > 0 => Some(updated_text(translator, now_ms, *fetched)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_l10n::Locale;
    use swiftly_livetv::time::ZoneOffset;

    fn words(lang: &str, minutes: i64, capital: bool) -> String {
        remaining_words(&Translator::new(Locale::parse(lang)), minutes, capital)
    }

    #[test]
    fn german_remaining_time_uses_hours_from_sixty_minutes() {
        let cases = [
            (1, "Noch 1 Min."),
            (59, "Noch 59 Min."),
            (60, "Noch 1 Std."),
            (61, "Noch 1 Std. 1 Min."),
            (120, "Noch 2 Std."),
            (68, "Noch 1 Std. 8 Min."),
            (865, "Noch 14 Std. 25 Min."),
        ];
        for (minutes, want) in cases {
            assert_eq!(words("de", minutes, true), want, "{minutes} min");
            assert_eq!(words("de", minutes, false), want.replacen('N', "n", 1));
        }
    }

    #[test]
    fn remaining_time_is_translated() {
        assert_eq!(words("en", 68, true), "1 h 8 min left");
        assert_eq!(words("en", 120, true), "2 h left");
        assert_eq!(words("ru", 68, true), "Осталось 1 ч 8 мин");
    }

    #[test]
    fn remaining_text_rounds_up_and_ends() {
        let tr = Translator::new(Locale::parse("de"));
        assert_eq!(
            remaining_text(&tr, 0, 61 * MINUTE_MS + 1).as_deref(),
            Some("Noch 1 Std. 2 Min.")
        );
        assert_eq!(remaining_text(&tr, 5, 5), None);
    }

    const MIN: i64 = 60_000;
    const T0: i64 = 20 * HOUR_MS; // 20:00 UTC
    fn utc() -> swiftly_livetv::time::FixedOffset {
        swiftly_livetv::time::FixedOffset(0)
    }
    fn prog(title: &str, from_min: i64, to_min: i64) -> swiftly_livetv::Program {
        swiftly_livetv::Program::new("p", "1", T0 + from_min * MIN, T0 + to_min * MIN, title)
    }
    fn nn(
        now: Option<(&str, i64, i64)>,
        next: Option<(&str, i64, i64)>,
    ) -> swiftly_livetv::NowNext {
        swiftly_livetv::NowNext {
            channel: swiftly_livetv::ChannelId("1".to_owned()),
            now: now.map(|(t, a, b)| prog(t, a, b)),
            next: next.map(|(t, a, b)| prog(t, a, b)),
            progress: None,
            at: T0,
        }
    }
    fn texts(lang: &str, n: &swiftly_livetv::NowNext, at: Option<i64>) -> RowTexts {
        row_texts(&Translator::new(Locale::parse(lang)), &utc(), n, at)
    }

    #[test]
    fn clock_text_uses_the_zone() {
        assert_eq!(clock_text(&utc(), T0 + 5 * MIN), "20:05");
        let plus = swiftly_livetv::time::FixedOffset(120);
        assert_eq!(clock_text(&plus, T0 + 5 * MIN), "22:05");
        assert_eq!(clock_text(&plus, T0 + 2 * HOUR_MS), "00:00");
    }

    #[test]
    fn airing_row_says_what_comes_after() {
        let n = nn(Some(("News", -10, 20)), Some(("Film", 20, 90)));
        let t = texts("de", &n, None);
        assert_eq!(t.after_text.as_deref(), Some("Danach 20:20 Film"));
        assert_eq!(t.range_text, None);
        assert_eq!(
            texts("en", &n, None).after_text.as_deref(),
            Some("Next 20:20 Film")
        );
        assert_eq!(
            texts("ru", &n, None).after_text.as_deref(),
            Some("Далее 20:20 Film")
        );
    }

    #[test]
    fn airing_row_without_a_next_program_says_no_data() {
        let n = nn(Some(("News", -10, 20)), None);
        assert_eq!(
            texts("de", &n, None).after_text.as_deref(),
            Some("Danach keine Daten")
        );
        assert_eq!(
            texts("en", &n, None).after_text.as_deref(),
            Some("Next: no data")
        );
        assert_eq!(
            texts("ru", &n, None).after_text.as_deref(),
            Some("Далее: нет данных")
        );
    }

    #[test]
    fn nothing_airing_gives_no_lines() {
        let n = nn(None, Some(("Film", 20, 90)));
        assert_eq!(texts("de", &n, None), RowTexts::default());
        assert_eq!(texts("de", &n, Some(T0)), RowTexts::default());
    }

    #[test]
    fn chosen_time_inside_a_program_says_since_and_until() {
        let n = nn(Some(("News", -10, 20)), Some(("Film", 20, 90)));
        let t = texts("de", &n, Some(T0));
        assert_eq!(t.range_text.as_deref(), Some("seit 19:50, bis 20:20"));
        assert_eq!(t.after_text.as_deref(), Some("Danach 20:20 Film"));
        assert_eq!(
            texts("en", &n, Some(T0)).range_text.as_deref(),
            Some("since 19:50, until 20:20")
        );
        assert_eq!(
            texts("ru", &n, Some(T0)).range_text.as_deref(),
            Some("с 19:50, до 20:20")
        );
    }

    #[test]
    fn chosen_time_at_the_start_of_a_program_says_the_range() {
        let n = nn(Some(("Film", 0, 90)), None);
        let t = texts("de", &n, Some(T0));
        assert_eq!(t.range_text.as_deref(), Some("20:00\u{2013}21:30"));
        assert_eq!(
            t.after_text, None,
            "no next program: no line for a chosen time"
        );
    }

    #[test]
    fn day_sheet_footnote_plural() {
        let de = Translator::new(Locale::parse("de"));
        let f = |n| de.plural("Dein Server hat Programm für %lld Tage.", n, &[]);
        assert_eq!(f(1), "Dein Server hat Programm für 1 Tag.");
        assert_eq!(f(7), "Dein Server hat Programm für 7 Tage.");
        assert_eq!(de.t("Tag"), "Tag");
    }

    fn tr(lang: &str) -> Translator {
        Translator::new(Locale::parse(lang))
    }

    #[test]
    fn updated_days_ago_follows_the_plural_of_the_language() {
        let at = |lang: &str, days: i64| updated_text(&tr(lang), days * DAY_MS, 0);
        assert_eq!(at("en", 1), "Updated 1 day ago");
        assert_eq!(at("en", 3), "Updated 3 days ago");
        assert_eq!(at("de", 1), "Aktualisiert vor 1 Tag");
    }

    #[test]
    fn hit_meta_airing_has_channel_running_and_time_left() {
        let z = swiftly_livetv::time::FixedOffset(60);
        let now = 1_000 * MINUTE_MS;
        let end = now + 68 * MINUTE_MS;
        assert_eq!(
            hit_meta_text(&tr("de"), &z, "Das Erste", 0, end, now, true),
            "Das Erste \u{b7} l\u{e4}uft \u{b7} noch 1 Std. 8 Min."
        );
        assert_eq!(
            hit_meta_text(&tr("en"), &z, "Das Erste", 0, end, now, true),
            "Das Erste \u{b7} on now \u{b7} 1 h 8 min left"
        );
    }

    #[test]
    fn hit_meta_airing_edges() {
        let z = swiftly_livetv::time::FixedOffset(0);
        // Over already: no time left part; empty channel name: no leading separator.
        assert_eq!(
            hit_meta_text(&tr("de"), &z, "", 0, 5, 10, true),
            "l\u{e4}uft"
        );
        // Seconds left round up to one minute.
        assert!(
            hit_meta_text(&tr("de"), &z, "X", 0, 10_001, 10_000, true).ends_with("noch 1 Min.")
        );
    }

    #[test]
    fn hit_meta_later_shows_local_range_in_every_language() {
        let z = swiftly_livetv::time::FixedOffset(60);
        let start = (19 * 60 + 15) * MINUTE_MS; // 19:15 UTC = 20:15 local
        let end = start + 90 * MINUTE_MS;
        for lang in ["de", "en", "ru"] {
            assert_eq!(
                hit_meta_text(&tr(lang), &z, "ZDF", start, end, 0, false),
                "ZDF \u{b7} 20:15\u{2013}21:45"
            );
        }
        // Across midnight local.
        let start = 22 * 60 * MINUTE_MS + 30 * MINUTE_MS; // 22:30 UTC = 23:30 local
        assert_eq!(
            hit_meta_text(
                &tr("de"),
                &z,
                "ZDF",
                start,
                start + 60 * MINUTE_MS,
                0,
                false
            ),
            "ZDF \u{b7} 23:30\u{2013}00:30"
        );
    }

    #[test]
    fn guide_updated_text_only_for_stale_or_offline_with_a_time() {
        use swiftly_livetv::guide_state::GuideState as S;
        let t = tr("de");
        let now = 10 * MINUTE_MS;
        let fail = swiftly_livetv::GuideFailure::Offline;
        assert_eq!(
            guide_updated_text(
                &t,
                &S::Stale {
                    fetched: 8 * MINUTE_MS,
                    failure: fail
                },
                now
            )
            .as_deref(),
            Some("Aktualisiert vor 2 Min.")
        );
        assert_eq!(
            guide_updated_text(
                &t,
                &S::Offline {
                    has_cache: true,
                    fetched: 10 * MINUTE_MS
                },
                now
            )
            .as_deref(),
            Some("Aktualisiert gerade eben")
        );
        assert_eq!(
            guide_updated_text(
                &t,
                &S::Stale {
                    fetched: 0,
                    failure: fail
                },
                now
            ),
            None
        );
        assert_eq!(
            guide_updated_text(
                &t,
                &S::Offline {
                    has_cache: false,
                    fetched: 0
                },
                now
            ),
            None
        );
        assert_eq!(guide_updated_text(&t, &S::Live { fetched: 1 }, now), None);
        // The text moves with the clock (the 60 s tick) and speaks the user's language.
        let s = S::Stale {
            fetched: MINUTE_MS,
            failure: fail,
        };
        assert_eq!(
            guide_updated_text(&tr("en"), &s, 61 * MINUTE_MS).as_deref(),
            Some("Updated 1 h ago")
        );
        assert!(
            guide_updated_text(&tr("ru"), &s, 5 * MINUTE_MS)
                .unwrap()
                .starts_with("\u{41e}")
        );
    }

    fn de() -> Translator {
        Translator::new(Locale::parse("de"))
    }

    #[test]
    fn detail_meta_has_genre_length_and_time_until_start() {
        let tr = de();
        let now = T0;
        let m = |g: Option<&str>, from: i64, to: i64| {
            detail_meta_text(&tr, g, T0 + from * MIN, T0 + to * MIN, now)
        };
        assert_eq!(
            m(Some("Sport"), 65, 110),
            "Sport \u{b7} 45 Min. \u{b7} in 1 Std. 5 Min."
        );
        assert_eq!(m(None, 60, 120), "1 Std. \u{b7} in 1 Std.");
        assert_eq!(
            m(Some("Doku"), 5, 95),
            "Doku \u{b7} 1 Std. 30 Min. \u{b7} in 5 Min."
        );
        assert_eq!(
            m(Some("Film"), -10, 50),
            "Film \u{b7} 1 Std. \u{b7} noch 50 Min."
        );
        assert_eq!(m(Some("Film"), -90, -30), "Film \u{b7} 1 Std.");
    }

    #[test]
    fn detail_meta_and_tune_label_are_translated() {
        let en = Translator::new(Locale::parse("en"));
        assert_eq!(
            detail_meta_text(&en, Some("Sport"), T0 + 65 * MIN, T0 + 110 * MIN, T0),
            "Sport \u{b7} 45 min \u{b7} in 1 h 5 min"
        );
        assert_eq!(tune_label(&en, "Das Erste"), "Tune in to Das Erste");
        assert_eq!(tune_label(&de(), "Das Erste"), "Das Erste einschalten");
        let ru = Translator::new(Locale::parse("ru"));
        assert_eq!(starts_in_words(&ru, 125), "через 2 ч 5 мин");
    }

    #[test]
    fn search_hit_names_today_or_tomorrow_in_the_local_zone() {
        let tr = de();
        let plus2 = swiftly_livetv::time::FixedOffset(120);
        let h = |zone: &dyn ZoneOffset, start_min: i64, airing: bool| {
            hit_day_meta_text(
                &tr,
                zone,
                "Das Erste",
                T0 + start_min * MIN,
                T0 + (start_min + 30) * MIN,
                T0,
                airing,
            )
        };
        assert_eq!(h(&utc(), 30, false), "Das Erste \u{b7} heute");
        assert_eq!(h(&utc(), 4 * 60 + 30, false), "Das Erste \u{b7} morgen");
        // 22:00 UTC is already tomorrow at +02:00 while "now" (20:00 UTC) is still today there.
        assert_eq!(h(&plus2, 2 * 60 + 30, false), "Das Erste \u{b7} morgen");
        assert_eq!(h(&utc(), 30 + 24 * 60 + 4 * 60, false), "Das Erste");
        assert_eq!(
            h(&utc(), -10, true),
            "Das Erste \u{b7} l\u{e4}uft \u{b7} noch 20 Min."
        );
    }
}
