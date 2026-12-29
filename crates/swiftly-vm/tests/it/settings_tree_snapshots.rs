//! The settings tree per (platform, server kind, Live TV): a golden text file each, plus the rules the goldens
//! cannot show by themselves (every R5 row exactly once, no dead texts, kind and platform rules).
//! Write new goldens with `UPDATE_SNAPSHOTS=1`; review them before committing.

use std::collections::HashMap;
use std::path::PathBuf;

use swiftly_jellyfin::ServerKind;
use swiftly_l10n::catalog::Resolution;
use swiftly_l10n::{Locale, Translator};
use swiftly_settings::{MemoryStore, Settings, keys};
use swiftly_vm::settings_tree::*;
use swiftly_vm::{Capabilities, Platform, SettingsContext};

fn input(platform: Platform, kind: ServerKind, live_tv: bool) -> TreeInput {
    let caps = match kind {
        ServerKind::Jellyfin | ServerKind::Swiftly => Capabilities::ALL,
        ServerKind::Emby => Capabilities {
            seerr: false,
            settings_sync: true,
            downloads: true,
        },
        ServerKind::Plex => Capabilities {
            seerr: true,
            settings_sync: false,
            downloads: true,
        },
    };
    TreeInput {
        ctx: SettingsContext {
            platform,
            capabilities: caps,
            server: "|https://s.test".into(),
            watchers_plugin: true,
            landscape_lock_possible: platform == Platform::Phone,
            server_name: Some("Heimserver".into()),
            server_version: Some("10.10.7".into()),
            discord_presence: platform == Platform::Desktop,
            ..SettingsContext::default()
        },
        kind,
        live_tv,
        show_admin: kind == ServerKind::Jellyfin,
        account_name: "Paul".into(),
        version: "Swiftly Player 1.1.2".into(),
        ..TreeInput::default()
    }
}

fn tree(i: &TreeInput, lang: &str) -> Vec<Page> {
    let s = Settings::new(MemoryStore::new());
    build_tree(&s, &Translator::new(Locale::parse(lang)), i)
}

fn control(c: &RowControl) -> String {
    match c {
        RowControl::Switch { on } => format!("switch {on}"),
        RowControl::Choice {
            selected,
            shown,
            options,
        } => {
            let o: Vec<_> = options
                .iter()
                .map(|o| format!("{}={}", o.value, o.label))
                .collect();
            format!("choice {selected} ({shown}) [{}]", o.join(", "))
        }
        RowControl::Info { value } => format!("info {value}"),
        RowControl::Link { page, value, badge } => format!("link {page:?} {value:?} {badge:?}"),
        RowControl::Action { confirm, value } => format!("action {confirm:?} {value:?}"),
        RowControl::Meter {
            used_bytes,
            total_bytes,
            text,
        } => format!("meter {used_bytes}/{total_bytes} {text}"),
        RowControl::Status { state, text } => format!("status {state:?} {text}"),
        RowControl::Reorder { items } => {
            let o: Vec<_> = items
                .iter()
                .map(|i| {
                    format!(
                        "{}:{}{}{}",
                        i.id,
                        i.title,
                        if i.on { "+" } else { "-" },
                        if i.removable { "x" } else { "" }
                    )
                })
                .collect();
            format!("reorder [{}]", o.join(", "))
        }
        other => format!("{other:?}"),
    }
}

fn dump(pages: &[Page]) -> String {
    let mut out = String::new();
    for p in pages {
        out += &format!(
            "# {:?} \"{}\" sub={:?} load={:?}\n",
            p.id, p.title, p.subtitle, p.load
        );
        for s in &p.sections {
            out += &format!(
                "## \"{}\" footer={:?} badge={:?}\n",
                s.title, s.footer, s.badge
            );
            for r in &s.rows {
                out += &format!(
                    "- {} | \"{}\" | under={:?} | {}{}{}\n",
                    r.key,
                    r.title,
                    r.under,
                    control(&r.control),
                    if r.enabled { "" } else { " | dimmed" },
                    if r.destructive { " | destructive" } else { "" }
                );
            }
        }
    }
    out
}

fn keys_of(pages: &[Page]) -> Vec<(PageId, String)> {
    pages
        .iter()
        .flat_map(|p| {
            p.sections
                .iter()
                .flat_map(move |s| s.rows.iter().map(move |r| (p.id, r.key.clone())))
        })
        .collect()
}

// reference is now Catalyst build 61: the desktop goldens gain "Titel als Logo" (`titelAlsLogo`, switch off) in "Kacheln und Listen",
// because that build's Aussehen page shows the row between "Alphabet in Listen" and "Leere Serien ausblenden"
// (Design-Arbeit/linux-1zu1/catalyst/catalyst-set-kacheln.png); the key reads in the desktop's detail hero (logo instead of title text).
#[test]
fn goldens_match_for_every_platform_kind_and_live_tv() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/settings_tree");
    let update = std::env::var("UPDATE_SNAPSHOTS").is_ok();
    let mut wrong = Vec::new();
    for platform in [
        Platform::Phone,
        Platform::Tablet,
        Platform::Desktop,
        Platform::Tv,
    ] {
        for kind in [ServerKind::Jellyfin, ServerKind::Emby, ServerKind::Plex] {
            for live in [false, true] {
                let name = format!(
                    "{platform:?}_{kind:?}_{}.txt",
                    if live { "livetv" } else { "plain" }
                )
                .to_lowercase();
                let got = dump(&tree(&input(platform, kind, live), "de"));
                let path = dir.join(&name);
                if update {
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(&path, &got).unwrap();
                } else if std::fs::read_to_string(&path).ok().as_deref() != Some(got.as_str()) {
                    wrong.push(name);
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "snapshots differ or are missing: {wrong:?}"
    );
}

/// No TV shows a collection in landscape, so the row is not there; the stored value stays for the account's other devices.
#[test]
fn collections_in_landscape_is_offered_everywhere_but_on_a_tv() {
    for (platform, offered) in [
        (Platform::Phone, true),
        (Platform::Tablet, true),
        (Platform::Desktop, true),
        (Platform::Tv, false),
    ] {
        for kind in [ServerKind::Jellyfin, ServerKind::Emby, ServerKind::Plex] {
            let s = Settings::new(MemoryStore::new());
            s.set(&keys::SAMMLUNGEN_QUER, true).unwrap();
            let pages = build_tree(
                &s,
                &Translator::new(Locale::parse("de")),
                &input(platform, kind, false),
            );
            let row = pages
                .iter()
                .flat_map(|p| p.sections.iter().flat_map(|s| s.rows.iter()))
                .find(|r| r.key == "sammlungenQuer");
            assert_eq!(row.is_some(), offered, "{platform:?} {kind:?}");
            assert!(s.get(&keys::SAMMLUNGEN_QUER), "{platform:?} {kind:?}");
        }
    }
}

/// A settings row has no second line, except the rows below. Small explanatory lines are too much, the way Apple
/// does it; a line stays only where the row cannot be understood without it (why it is dead, or what
/// it holds as data). New rows get no hint text: add to this list only with that reason.
const ROWS_WITH_A_SECOND_LINE: &[&str] = &[
    "utDateiStil",       // Plex: why the switch is dead
    "bitratenGrenze",    // Direct Play: why the limit is dead
    "liveAktiv",         // the server has no Live TV
    "downloadsSpeicher", // how many titles the size is for
    "serverUndAbgleich", // the server name
];

#[test]
fn no_settings_row_has_a_second_line_unless_it_is_on_the_list() {
    let mut wrong = std::collections::BTreeSet::new();
    for platform in [
        Platform::Phone,
        Platform::Tablet,
        Platform::Desktop,
        Platform::Tv,
    ] {
        for kind in [ServerKind::Jellyfin, ServerKind::Emby, ServerKind::Plex] {
            for live in [false, true] {
                for page in tree(&input(platform, kind, live), "de") {
                    for section in &page.sections {
                        for row in &section.rows {
                            if row.under.is_some()
                                && !ROWS_WITH_A_SECOND_LINE.contains(&row.key.as_ref())
                            {
                                wrong.insert(row.key.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "rows with a second line that are not on the list: {wrong:?}"
    );
}

/// Every row of FUNKTIONEN.md that belongs on the phone with Jellyfin, exactly once.
#[test]
fn every_r5_row_is_on_the_phone_exactly_once() {
    let s = Settings::new(MemoryStore::new());
    s.set(&swiftly_settings::keys::DOWNLOADS_AN, true).unwrap();
    let t = Translator::new(Locale::parse("de"));
    let keys = keys_of(&build_tree(
        &s,
        &t,
        &input(Platform::Phone, ServerKind::Jellyfin, false),
    ));
    let expected = [
        "konto",
        "kontoWechseln",
        "kontoHinzufuegen",
        "serverHinzufuegen",
        "quickConnect",
        "abmelden",
        "look",
        "verwaltung",
        "startseite",
        "wiedergabe",
        "kachelnUndListen",
        "downloads",
        "serverUndAbgleich",
        "unterstuetzen",
        "bewerten",
        "discord",
        "fehlerMelden",
        "protokollTeilen",
        "lizenzen",
        "version",
        "reihen",
        "reiheHinzufuegen",
        "neuGetrennt",
        "genreChips",
        "naechsteWiederschauen",
        "naechsteMaxTage",
        "startZuruecksetzen",
        "quality",
        "tonSprache",
        "subtitles",
        "utAussehen",
        "naechsteAuto",
        "introAbspannAuto",
        "naechsteKnopfAus",
        "skip",
        "querformatFest",
        "technikschild",
        "endzeitImPlayer",
        "utGroesse",
        "utFarbe",
        "utRand",
        "utSchatten",
        "utHintergrund",
        "utHintergrundStaerke",
        "utPosition",
        "utDateiStil",
        "utZuruecksetzen",
        "fortschritt",
        "merklisteAn",
        "gesehenVonAn",
        "alphabetAn",
        "titelAlsLogo",
        "leereSerienAusblenden",
        "downloadsAn",
        "nurUeberWLAN",
        "naechsteFolgeLaden",
        "serverInfo",
        "verbindungPruefen",
        "einstellungenSync",
        "seerr",
        "erweitert",
        "eigeneHeader",
        "loeschenSperren",
        "seerrStatus",
    ];
    for k in expected {
        let n = keys.iter().filter(|(_, key)| key == k).count();
        let want = if k == "utAussehen" || k == "downloads" || k == "seerr" || k == "erweitert" {
            None
        } else {
            Some(1)
        };
        match want {
            Some(1) => assert_eq!(n, 1, "row {k}"),
            _ => assert!(n >= 1, "row {k}"),
        }
    }
}

#[test]
fn row_keys_are_unique_inside_a_page() {
    for platform in [
        Platform::Phone,
        Platform::Tablet,
        Platform::Desktop,
        Platform::Tv,
    ] {
        for kind in [ServerKind::Jellyfin, ServerKind::Emby, ServerKind::Plex] {
            let mut seen: HashMap<(PageId, String), u32> = HashMap::new();
            for k in keys_of(&tree(&input(platform, kind, true), "de")) {
                *seen.entry(k).or_default() += 1;
            }
            let dup: Vec<_> = seen.iter().filter(|(_, n)| **n > 1).collect();
            assert!(dup.is_empty(), "{platform:?} {kind:?}: {dup:?}");
        }
    }
}

#[test]
fn every_title_resolves_in_the_catalogue_in_german_and_english() {
    let mut missing = std::collections::BTreeSet::new();
    for platform in [Platform::Phone, Platform::Desktop, Platform::Tv] {
        for kind in [ServerKind::Jellyfin, ServerKind::Plex] {
            let mut i = input(platform, kind, true);
            i.ctx.seerr_connected = true;
            i.sync = SyncFooter::Failed;
            for p in tree(&i, "de") {
                let mut texts = vec![p.title_key];
                for s in &p.sections {
                    texts.push(s.title_key);
                    texts.extend(s.rows.iter().map(|r| r.title_key));
                }
                for k in texts
                    .into_iter()
                    .filter(|k| !k.is_empty() && *k != "Discord")
                {
                    for lang in ["de", "en"] {
                        if !matches!(
                            Translator::new(Locale::parse(lang)).lookup(k).resolution,
                            Resolution::Exact
                        ) {
                            missing.insert(format!("{k} ({lang})"));
                        }
                    }
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "titles without a catalogue entry: {missing:#?}"
    );
}

#[test]
fn seerr_shows_for_jellyfin_and_plex_not_emby() {
    for (kind, shown) in [
        (ServerKind::Jellyfin, true),
        (ServerKind::Plex, true),
        (ServerKind::Emby, false),
    ] {
        let pages = tree(&input(Platform::Phone, kind, false), "de");
        assert_eq!(
            pages.iter().any(|p| p.id == PageId::Seerr),
            shown,
            "{kind:?}"
        );
        assert_eq!(
            keys_of(&pages).iter().any(|(_, k)| k == "seerr"),
            shown,
            "{kind:?}"
        );
    }
}

#[test]
fn kind_rules() {
    let has = |i: &TreeInput, key: &str| keys_of(&tree(i, "de")).iter().any(|(_, k)| k == key);
    let jf = input(Platform::Phone, ServerKind::Jellyfin, false);
    let emby = input(Platform::Phone, ServerKind::Emby, false);
    assert!(has(&jf, "quickConnect") && !has(&emby, "quickConnect"));
    assert!(has(&jf, "verwaltung") && !has(&emby, "verwaltung"));
    assert!(has(&jf, "loeschenSperren") && !has(&emby, "loeschenSperren"));
    // Plex without a cloud on the device: the sync row is hidden.
    let mut plex = input(Platform::Desktop, ServerKind::Plex, false);
    plex.cloud_available = false;
    assert!(!has(&plex, "einstellungenSync"));
    // A server that cannot convert offers Original only.
    let mut no_convert = input(Platform::Phone, ServerKind::Emby, false);
    no_convert.ctx.can_convert = false;
    let pages = tree(&no_convert, "de");
    let q = pages
        .iter()
        .flat_map(|p| p.sections.iter().flat_map(|s| s.rows.iter()))
        .find(|r| r.key == "quality")
        .unwrap();
    let RowControl::Choice { options, .. } = &q.control else {
        panic!()
    };
    assert_eq!(options.len(), 1);
}

#[test]
fn platform_rules() {
    let has = |p: Platform, key: &str| {
        keys_of(&tree(&input(p, ServerKind::Jellyfin, false), "de"))
            .iter()
            .any(|(_, k)| k == key)
    };
    assert!(has(Platform::Phone, "querformatFest") && !has(Platform::Tablet, "querformatFest"));
    assert!(has(Platform::Tv, "bildrateAnpassen") && !has(Platform::Phone, "bildrateAnpassen"));
    assert!(has(Platform::Tv, "askProfileAtLaunch") && !has(Platform::Phone, "askProfileAtLaunch"));
    assert!(has(Platform::Desktop, "discordAnzeigen") && !has(Platform::Phone, "discordAnzeigen"));
    // reference is now Catalyst build 61: Catalyst shows "Titel als Logo" and the desktop title page draws the logo too.
    assert!(has(Platform::Desktop, "titelAlsLogo") && has(Platform::Phone, "titelAlsLogo"));
    // No downloads on a TV.
    assert!(!has(Platform::Tv, "downloadsAn") && !has(Platform::Tv, "downloads"));
}

#[test]
fn downloads_sit_once_at_the_top_with_live_tv_when_on() {
    let s = Settings::new(MemoryStore::new());
    s.set(&swiftly_settings::keys::DOWNLOADS_AN, true).unwrap();
    let t = Translator::new(Locale::parse("de"));
    let mut i = input(Platform::Phone, ServerKind::Jellyfin, true);
    i.downloads_running = Some(2);
    let pages = build_tree(&s, &t, &i);
    let profile = &pages[0];
    assert_eq!(profile.sections[0].rows[0].key, "downloadsListe");
    let n = profile
        .sections
        .iter()
        .flat_map(|s| &s.rows)
        // the switch in the group "Funktionen" is not an entry
        .filter(|r| r.title_key == "Downloads" && !matches!(r.control, RowControl::Switch { .. }))
        .count();
    assert_eq!(n, 1);
    i.live_tv = false;
    let profile = &build_tree(&s, &t, &i)[0];
    assert!(
        profile
            .sections
            .iter()
            .flat_map(|s| &s.rows)
            .any(|r| r.key == "downloads")
    );
    assert!(
        profile
            .sections
            .iter()
            .flat_map(|s| &s.rows)
            .all(|r| r.key != "downloadsListe")
    );
}

#[test]
fn reset_is_destructive_and_asks_first() {
    let pages = tree(&input(Platform::Phone, ServerKind::Jellyfin, false), "de");
    let r = pages
        .iter()
        .flat_map(|p| p.sections.iter().flat_map(|s| s.rows.iter()))
        .find(|r| r.key == "startZuruecksetzen")
        .unwrap();
    assert!(r.destructive);
    assert_eq!(
        r.control,
        RowControl::Action {
            confirm: Some(ConfirmKind::ResetHome),
            value: None
        }
    );
}

#[test]
fn the_add_sheet_has_a_state_for_loading_empty_and_offline() {
    let s = Settings::new(MemoryStore::new());
    let t = Translator::new(Locale::parse("de"));
    let mut i = input(Platform::Phone, ServerKind::Jellyfin, false);
    i.addable = AddableRows::default();
    assert_eq!(
        build_page(PageId::HomeAddRow, &s, &t, &i).unwrap().load,
        PageLoad::Loading
    );
    i.addable.loaded = true;
    assert!(matches!(
        build_page(PageId::HomeAddRow, &s, &t, &i).unwrap().load,
        PageLoad::Empty { .. }
    ));
    i.addable.genres = vec!["Drama".into()];
    i.addable.offline = true;
    let p = build_page(PageId::HomeAddRow, &s, &t, &i).unwrap();
    assert_eq!(p.load, PageLoad::Offline);
    assert_eq!(p.sections[0].rows[0].key, "add:genre:Drama");
}

#[test]
fn merged_pickers_read_the_old_keys() {
    use swiftly_settings::keys;
    let s = Settings::new(MemoryStore::new());
    s.set_for_server(&keys::IMMER_DIRECT_PLAY, "|https://s.test", false)
        .unwrap();
    s.set_for_server(&keys::BITRATEN_GRENZE, "|https://s.test", 8)
        .unwrap();
    s.set(&keys::ZURUECK_SEK, 15).unwrap();
    s.set(&keys::VOR_SEK, 15).unwrap();
    s.set(&keys::UT_SPRACHE, "de".to_owned()).unwrap();
    let pages = build_tree(
        &s,
        &Translator::new(Locale::parse("de")),
        &input(Platform::Phone, ServerKind::Jellyfin, false),
    );
    let sel = |key: &str| {
        pages
            .iter()
            .flat_map(|p| p.sections.iter().flat_map(|s| s.rows.iter()))
            .find(|r| r.key == key)
            .and_then(|r| match &r.control {
                RowControl::Choice { selected, .. } => Some(selected.clone()),
                _ => None,
            })
    };
    assert_eq!(sel("quality").as_deref(), Some("8"));
    assert_eq!(sel("skip").as_deref(), Some("15/15"));
    assert_eq!(sel("subtitles").as_deref(), Some("lang:de"));
}

fn find<'a>(pages: &'a [Page], page: PageId, key: &str) -> Option<&'a Row> {
    pages
        .iter()
        .filter(|p| p.id == page)
        .flat_map(|p| p.sections.iter().flat_map(|s| s.rows.iter()))
        .find(|r| r.key == key)
}

#[test]
fn the_profile_start_link_counts_the_rows() {
    let i = input(Platform::Phone, ServerKind::Jellyfin, false);
    let de = tree(&i, "de");
    let on = match &find(&de, PageId::Home, "reihen").unwrap().control {
        RowControl::Reorder { items } => items.iter().filter(|x| x.on).count(),
        other => panic!("{other:?}"),
    };
    let RowControl::Link { value, .. } = &find(&de, PageId::Profile, "startseite").unwrap().control
    else {
        panic!("not a link")
    };
    assert_eq!(value.as_deref(), Some(format!("{on} Reihen").as_str()));
    let en = tree(&i, "en");
    let RowControl::Link { value, .. } = &find(&en, PageId::Profile, "startseite").unwrap().control
    else {
        panic!("not a link")
    };
    assert_eq!(value.as_deref(), Some(format!("{on} rows").as_str()));
}

#[test]
fn plex_explains_why_the_subtitle_style_row_is_dimmed() {
    let sentence = "Bei Plex kommt die Gestaltung immer aus der Datei.";
    let plex = tree(&input(Platform::Phone, ServerKind::Plex, false), "de");
    let row = find(&plex, PageId::SubtitleLook, "utDateiStil").unwrap();
    assert!(!row.enabled);
    assert_eq!(row.under.as_deref(), Some(sentence));
    let jf = tree(&input(Platform::Phone, ServerKind::Jellyfin, false), "de");
    assert_eq!(
        find(&jf, PageId::SubtitleLook, "utDateiStil")
            .unwrap()
            .under,
        None
    );
}

/// F-257: the unit is text, a Russian user reads "10 / 10 с".
#[test]
fn the_skip_lengths_are_written_in_the_language_of_the_app() {
    for (lang, unit) in [("de", " s"), ("en", " s"), ("ru", " с")] {
        let pages = tree(&input(Platform::Phone, ServerKind::Jellyfin, false), lang);
        let RowControl::Choice { options, .. } =
            &find(&pages, PageId::Playback, "skip").unwrap().control
        else {
            panic!("not a choice")
        };
        assert!(options.iter().any(|o| o.label == format!("10 / 10{unit}")));
        assert!(options.iter().all(|o| o.label.ends_with(unit)), "{lang}");
    }
}

#[test]
fn the_highest_hide_after_level_reads_never() {
    for (lang, word) in [("de", "Nie"), ("en", "Never"), ("ru", "Никогда")] {
        let pages = tree(&input(Platform::Phone, ServerKind::Jellyfin, false), lang);
        let RowControl::Choice { options, .. } = &find(&pages, PageId::Home, "naechsteMaxTage")
            .unwrap()
            .control
        else {
            panic!("not a choice")
        };
        let last = options.last().unwrap();
        assert_eq!(last.value, "1000");
        assert_eq!(last.label, word, "{lang}");
    }
}

fn libs(i: &mut TreeInput) {
    let lib = |id: &str, name: &str, kind: &str| swiftly_model::Item {
        id: id.into(),
        name: name.into(),
        collection_type: Some(kind.into()),
        ..swiftly_model::Item::default()
    };
    i.ctx.libraries = vec![
        lib("f1", "Filme", "movies"),
        lib("f2", "Kino", "movies"),
        lib("s1", "Serien", "tvshows"),
        lib("m", "Musik", "music"),
    ];
}

#[test]
fn the_libraries_page_has_one_switch_per_library_in_groups() {
    let mut i = input(Platform::Phone, ServerKind::Jellyfin, false);
    libs(&mut i);
    let s = Settings::new(MemoryStore::new());
    let t = Translator::new(Locale::parse("de"));
    let page = build_page(PageId::HomeLibraries, &s, &t, &i).expect("page");
    assert_eq!(page.title, "Bibliotheken");
    let titles: Vec<_> = page.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Filme", "Serien"]);
    let switches: Vec<_> = page
        .sections
        .iter()
        .flat_map(|s| &s.rows)
        .filter(|r| matches!(r.control, RowControl::Switch { .. }))
        .map(|r| (r.key.as_str(), r.title.as_str()))
        .collect();
    assert_eq!(
        switches,
        [
            ("bibliothek:f1", "Filme"),
            ("bibliothek:f2", "Kino"),
            ("bibliothek:s1", "Serien")
        ]
    );
    // Fewer than two libraries: nothing to switch, no page.
    let mut one = input(Platform::Phone, ServerKind::Jellyfin, false);
    one.ctx.libraries = i.ctx.libraries[..1].to_vec();
    assert!(build_page(PageId::HomeLibraries, &s, &t, &one).is_none());
}

#[test]
fn own_headers_open_their_own_page_not_advanced() {
    let pages = tree(&input(Platform::Phone, ServerKind::Jellyfin, false), "de");
    let row = find(&pages, PageId::Advanced, "eigeneHeader").unwrap();
    let RowControl::Link { page, .. } = &row.control else {
        panic!("not a link")
    };
    assert_eq!(*page, PageId::Headers);
    assert_ne!(*page, PageId::Advanced);
}

#[test]
fn rows_carry_the_symbol_names_the_swift_code_uses() {
    let mut i = input(Platform::Phone, ServerKind::Jellyfin, false);
    libs(&mut i);
    let pages = tree(&i, "de");
    for (page, key, icon) in [
        (PageId::Home, "bibliotheken", "rectangle.stack"),
        (PageId::Advanced, "eigeneHeader", "key"),
        (PageId::ServerSync, "seerr", "sparkle.magnifyingglass"),
        (PageId::Playback, "tonSprache", "speaker.wave.2"),
        (PageId::Tiles, "alphabetAn", "textformat.abc"),
    ] {
        let row = find(&pages, page, key).unwrap_or_else(|| panic!("{key}"));
        assert_eq!(row.icon, Some(icon), "{key}");
    }
    assert_eq!(find(&pages, PageId::Profile, "version").unwrap().icon, None);
}

/// Every profile row but the account and look cards shows a symbol, and the version line has a title
/// (the macOS shell fell back to a gear and drew an untitled row).
#[test]
fn every_profile_row_has_an_icon_and_the_version_row_a_title() {
    let mut i = input(Platform::Phone, ServerKind::Jellyfin, true);
    i.show_admin = true;
    for de in ["de", "en"] {
        let pages = tree(&i, de);
        let profile = pages
            .iter()
            .find(|p| p.id == PageId::Profile)
            .expect("profile");
        for section in &profile.sections {
            for row in &section.rows {
                if matches!(row.control, RowControl::Version { .. }) {
                    assert!(!row.title.is_empty(), "version row has no title ({de})");
                } else if !matches!(
                    row.control,
                    RowControl::AccountCard(_) | RowControl::LookCard(_)
                ) {
                    assert!(row.icon.is_some(), "profile row {} has no icon", row.key);
                }
            }
        }
    }
    let de = tree(&i, "de");
    assert_eq!(
        find(&de, PageId::Profile, "version").unwrap().title,
        "Version"
    );
}

/// The Home page lets the TV reorder and add rows, so it also offers the way back: the reset row is on every platform.
#[test]
fn the_home_reset_row_is_on_every_platform_including_tv() {
    for platform in [
        Platform::Phone,
        Platform::Tablet,
        Platform::Desktop,
        Platform::Tv,
    ] {
        let pages = tree(&input(platform, ServerKind::Jellyfin, false), "de");
        let home = pages
            .iter()
            .find(|p| p.title == "Startseite")
            .unwrap_or_else(|| panic!("{platform:?}: no Home page"));
        let keys: Vec<&str> = home
            .sections
            .iter()
            .flat_map(|s| s.rows.iter().map(|r| r.key.as_str()))
            .collect();
        assert!(keys.contains(&"reihen"), "{platform:?}: {keys:?}");
        assert!(
            keys.contains(&"startZuruecksetzen"),
            "{platform:?}: {keys:?}"
        );
    }
}

/// The TV shares the log as a QR code (SP-044): the row is on every platform, the TV included.
#[test]
fn the_share_log_row_is_on_every_platform_including_tv() {
    for platform in [
        Platform::Phone,
        Platform::Tablet,
        Platform::Desktop,
        Platform::Tv,
    ] {
        let pages = tree(&input(platform, ServerKind::Jellyfin, false), "de");
        let keys: Vec<&str> = pages
            .iter()
            .flat_map(|p| {
                p.sections
                    .iter()
                    .flat_map(|s| s.rows.iter().map(|r| r.key.as_str()))
            })
            .collect();
        assert!(keys.contains(&"protokollTeilen"), "{platform:?}");
    }
}

#[test]
fn the_live_tv_switch_is_in_the_profile_group_funktionen_and_dims_without_live_tv() {
    let with = tree(&input(Platform::Phone, ServerKind::Jellyfin, true), "de");
    let row = find(&with, PageId::Profile, "liveAktiv").unwrap();
    assert_eq!(row.title, "Live TV (Beta)");
    assert!(row.enabled && row.under.is_none());
    assert!(matches!(row.control, RowControl::Switch { on: true }));

    let without = tree(&input(Platform::Phone, ServerKind::Jellyfin, false), "de");
    let row = find(&without, PageId::Profile, "liveAktiv").unwrap();
    assert!(!row.enabled);
    assert_eq!(
        row.under.as_deref(),
        Some("Dieser Server hat kein Live TV.")
    );
    assert!(matches!(row.control, RowControl::Switch { on: false }));

    let en = tree(&input(Platform::Phone, ServerKind::Jellyfin, false), "en");
    assert_eq!(
        find(&en, PageId::Profile, "liveAktiv")
            .unwrap()
            .under
            .as_deref(),
        Some("This server has no Live TV.")
    );

    // Switched off by the user: the row is off and Downloads stays out of the profile top.
    let s = Settings::new(MemoryStore::new());
    s.set(&swiftly_settings::keys::LIVE_AKTIV, false).unwrap();
    let off = build_tree(
        &s,
        &Translator::new(Locale::parse("de")),
        &input(Platform::Phone, ServerKind::Jellyfin, true),
    );
    assert!(matches!(
        find(&off, PageId::Profile, "liveAktiv").unwrap().control,
        RowControl::Switch { on: false }
    ));
    assert!(find(&off, PageId::Profile, "liveAktiv").unwrap().enabled);
}

#[test]
fn the_tv_serves_the_network_row_and_the_headers_value() {
    let mut i = input(Platform::Tv, ServerKind::Jellyfin, false);
    let pages = tree(&i, "de");
    assert!(find(&pages, PageId::Advanced, "pufferstufe").is_some());
    // zero headers say "Keine" on every platform, as the designs do; a count replaces it
    for platform in [Platform::Phone, Platform::Desktop, Platform::Tv] {
        let pages = tree(&input(platform, ServerKind::Jellyfin, false), "de");
        let RowControl::Link { value, .. } = &find(&pages, PageId::Advanced, "eigeneHeader")
            .unwrap()
            .control
        else {
            panic!("not a link")
        };
        assert_eq!(value.as_deref(), Some("Keine"), "{platform:?}");
    }
    i.ctx.own_headers = 2;
    let pages = tree(&i, "en");
    let RowControl::Link { value, .. } = &find(&pages, PageId::Advanced, "eigeneHeader")
        .unwrap()
        .control
    else {
        panic!("not a link")
    };
    assert_eq!(value.as_deref(), Some("2"));
    // no row of the Seerr link has a second line on any platform
    let seerr = find(&pages, PageId::ServerSync, "seerr").unwrap();
    assert_eq!(seerr.under, None);
    assert_eq!(
        find(&pages, PageId::Advanced, "eigeneHeader")
            .unwrap()
            .under,
        None
    );
}

/// The host-chosen layout: `Old` is the default, `New` orders the profile as element 10 (card, look card, Funktionen,
/// Einstellungen, then the account actions) and leaves every other page's rows alone.
#[test]
fn the_new_profile_layout_orders_the_blocks() {
    let old = input(Platform::Phone, ServerKind::Jellyfin, false);
    assert_eq!(old.layout, ProfileLayout::Old);
    let new = TreeInput {
        layout: ProfileLayout::New,
        ..old.clone()
    };
    let titles = |i: &TreeInput| -> Vec<String> {
        let p = tree(i, "de").into_iter().next().unwrap();
        assert_eq!(p.id, PageId::Profile);
        p.sections.iter().map(|s| s.title.clone()).collect()
    };
    let t = titles(&new);
    assert_eq!(
        t,
        [
            "",
            "",
            "Funktionen",
            "Einstellungen",
            "Konto",
            "Problem",
            "Swiftly",
            ""
        ]
    );
    assert_ne!(t, titles(&old));
    let pages = tree(&new, "de");
    let rows = |p: &Page| -> Vec<String> {
        p.sections
            .iter()
            .flat_map(|s| s.rows.iter().map(|r| r.key.clone()))
            .collect()
    };
    let (o, n) = (tree(&old, "de"), pages);
    for (a, b) in o
        .iter()
        .zip(&n)
        .skip(1)
        .filter(|(a, _)| a.id != PageId::Tiles)
    {
        assert_eq!(rows(a), rows(b), "{:?}", a.id);
    }
}

#[test]
fn a_plex_account_on_tv_gets_the_seerr_row() {
    // #101: Seerr signs in with the Plex account itself, so the Plex TV profile shows its entry like Jellyfin's.
    for kind in [ServerKind::Jellyfin, ServerKind::Plex] {
        let pages = tree(&input(Platform::Tv, kind, false), "de");
        let seerr = keys_of(&pages)
            .into_iter()
            .any(|(page, key)| page == PageId::ServerSync && key == PageId::Seerr.key());
        assert!(seerr, "{kind:?}: no Seerr row on the TV server page");
    }
}

/// The new layout: with Live TV on, the narrow bar's Downloads tab gives way, so the list opens from a row right under the
/// account card, on the phone and in the tablet's profile column alike (the tablet sidebar has no Downloads entry). The running
/// count stands as badge and line under the title; with nothing loading the value is the stored size. Without Live TV or with
/// Downloads off the row is absent.
#[test]
fn the_new_profile_opens_the_downloads_list_while_live_tv_holds_the_tab() {
    let s = Settings::new(MemoryStore::new());
    s.set(&swiftly_settings::keys::DOWNLOADS_AN, true).unwrap();
    let t = Translator::new(Locale::parse("de"));
    let mut i = TreeInput {
        layout: ProfileLayout::New,
        ..input(Platform::Phone, ServerKind::Jellyfin, true)
    };
    i.downloads_running = Some(2);
    i.ctx.stored_downloads = 1;
    i.ctx.stored_bytes = 1_400_000;
    let top = |i: &TreeInput| {
        let profile = &build_tree(&s, &t, i)[0];
        // right under the account card, not above it
        assert_eq!(profile.sections[0].rows[0].key, "konto");
        let top = profile.sections[1].rows[0].clone();
        assert_eq!(top.key, "downloadsListe");
        match top.control {
            RowControl::Link {
                page: PageId::DownloadsList,
                value,
                badge,
            } => (value, badge, top.under),
            other => panic!("not the list link: {other:?}"),
        }
    };
    assert_eq!(top(&i), (None, Some(2), Some("2 laden gerade".to_owned())));
    i.downloads_running = Some(1);
    assert_eq!(top(&i), (None, Some(1), Some("1 lädt gerade".to_owned())));
    i.downloads_running = None;
    assert_eq!(top(&i), (Some("1,4 MB".to_owned()), None, None));
    i.ctx.stored_downloads = 0;
    i.ctx.stored_bytes = 0;
    assert_eq!(top(&i), (None, None, None));
    let mut tablet = TreeInput {
        layout: ProfileLayout::New,
        ..input(Platform::Tablet, ServerKind::Jellyfin, true)
    };
    tablet.downloads_running = Some(2);
    assert_eq!(
        top(&tablet),
        (None, Some(2), Some("2 laden gerade".to_owned()))
    );
    let without = |i: &TreeInput| {
        build_tree(&s, &t, i)[0]
            .sections
            .iter()
            .flat_map(|s| &s.rows)
            .all(|r| r.key != "downloadsListe")
    };
    assert!(without(&TreeInput {
        live_tv: false,
        ..i.clone()
    }));
    s.set(&swiftly_settings::keys::DOWNLOADS_AN, false).unwrap();
    assert!(without(&i));
    assert!(without(&tablet));
}
