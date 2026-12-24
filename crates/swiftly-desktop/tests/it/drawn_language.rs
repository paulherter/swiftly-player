//! No screen draws a German text of the catalogue under another language. The source scan
//! (`screen_texts_translated`) only sees literals in the desktop's own files; a text that comes as a key from the core
//! (the name of a look, the player's failure page, a download's reason) is only seen where it is drawn. This test opens
//! the pages in the three forms, collects what they paint and what a screen reader reads, and compares it with the
//! German wording of every catalogue entry.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use swiftly_desktop::browse::Scenario;
use swiftly_desktop::detail_screen::DetailScreen;
use swiftly_desktop::downloads_screen::{DownloadsScreen, LoadRequest, Scenario as Dl};
use swiftly_desktop::home::HomeScreen;
use swiftly_desktop::home_data::Scenario as Hs;
use swiftly_desktop::library_screen::{Kind as Lib, LibraryScreen};
use swiftly_desktop::login_screen::{LoginScreen, Start};
use swiftly_desktop::looks_panel::LooksPanel;
use swiftly_desktop::pages_screen::{Kind, PageScreen};
use swiftly_desktop::player_screen::{PlayerScenario, PlayerScreen};
use swiftly_desktop::search_screen::SearchScreen;
use swiftly_desktop::series_screen::SeriesScreen;
use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_l10n::{Catalog, Text};
use swiftly_layout::Size;
use swiftly_model::{Item, MediaSource};
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;

fn forms() -> [(&'static str, Env); 3] {
    let env = |w, h, idiom| Env::new(Size::new(w, h), 1.0, idiom);
    [
        ("desktop", env(1280.0, 800.0, Idiom::Desktop)),
        ("touch", env(390.0, 844.0, Idiom::Phone)),
        ("tv", env(1920.0, 1080.0, Idiom::Tv)),
    ]
}

/// What the pages drew: text → the places it was seen at.
#[derive(Default)]
struct Seen {
    texts: BTreeMap<String, BTreeSet<String>>,
    pages: usize,
}

impl Seen {
    fn read(&mut self, place: &str, nodes: &[A11yNode]) {
        for n in nodes {
            for t in [
                Some(&n.label),
                n.value.as_ref(),
                n.hint.as_ref(),
                n.placeholder.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                self.add(place, t);
            }
            self.read(place, &n.children);
        }
    }

    fn add(&mut self, place: &str, text: &str) {
        if !text.trim().is_empty() {
            let at = self.texts.entry(text.to_owned()).or_default();
            at.insert(place.to_owned());
        }
    }

    /// Runs one page for `ms` and notes its texts.
    fn page(&mut self, place: &str, from: f64, ms: f64, mut frame: impl FnMut(f64)) {
        swiftly_ui::probe::collect_drawn_texts();
        let mut now = from;
        while now < from + ms {
            now += STEP;
            frame(now);
        }
        for t in swiftly_ui::probe::drawn_texts() {
            self.add(place, &t);
        }
        self.pages += 1;
    }
}

/// Opens a page, lets it settle and reads it.
macro_rules! visit {
    ($seen:expr, $place:expr, $screen:expr) => {
        visit!($seen, $place, $screen, 0.0)
    };
    ($seen:expr, $place:expr, $screen:expr, $from:expr) => {{
        let place = $place;
        $seen.page(&place, $from, 500.0, |t| {
            let _ = $screen.frame(t);
        });
        let nodes = $screen.a11y_nodes();
        $seen.read(&place, &nodes);
    }};
}

fn film(id: &str, name: &str) -> Item {
    Item {
        id: id.into(),
        name: name.into(),
        media_sources: Some(vec![MediaSource {
            size: Some(900_000_000),
            container: Some("mkv".into()),
            ..MediaSource::default()
        }]),
        ..Item::default()
    }
}

fn browse_pages(seen: &mut Seen, form: &str, env: Env) {
    for sc in [Hs::Ready, Hs::Loading, Hs::Offline, Hs::Empty] {
        let mut s = HomeScreen::new(env, Cx::deterministic(), sc);
        visit!(seen, format!("{form} home {sc:?}"), s);
    }
    for (sc, page) in [
        (Scenario::Ready, Hs::Ready),
        (Scenario::Loading, Hs::Loading),
        (Scenario::Offline, Hs::Offline),
        (Scenario::Empty, Hs::Empty),
    ] {
        for kind in [Lib::Movies, Lib::Series, Lib::Watchlist] {
            let mut s = LibraryScreen::new(env, Cx::deterministic(), &kind, sc);
            visit!(seen, format!("{form} library {kind:?} {sc:?}"), s);
        }
        let mut s = SearchScreen::new(env, Cx::deterministic(), sc, &["Nordlicht"]);
        visit!(seen, format!("{form} search {sc:?}"), s);
        for kind in [
            Kind::Person,
            Kind::Playlist,
            Kind::Genre,
            Kind::Collection,
            Kind::SeerrSearch,
            Kind::SeerrDetail,
            Kind::SeerrTitle,
            Kind::Requests,
            Kind::SeerrAdmin,
        ] {
            let mut s = PageScreen::new(env, Cx::deterministic(), kind, page);
            let place = format!("{form} page {kind:?} {sc:?}");
            visit!(seen, place.clone(), s);
            seen.add(&place, s.window_title());
        }
        let mut s = SeriesScreen::new(env, Cx::deterministic(), page);
        visit!(seen, format!("{form} series {sc:?}"), s);
        let mut s = DetailScreen::new(env, Cx::deterministic(), page);
        visit!(seen, format!("{form} film {sc:?}"), s);
    }
    let mut s = DetailScreen::new(env, Cx::deterministic(), Hs::Ready);
    visit!(seen, format!("{form} film"), s);
    s.open_load();
    visit!(seen, format!("{form} film download"), s, 600.0);
}

fn settings_pages(seen: &mut Seen, form: &str, env: Env) {
    for page in [
        "settings",
        "playback",
        "presentation",
        "tiles",
        "advanced",
        "subtitles",
        "seerr",
        "licences",
    ] {
        let mut s = SettingsScreen::new(env, Cx::deterministic(), false);
        let _ = s.frame(0.0);
        s.open_page(page);
        visit!(seen, format!("{form} settings {page}"), s);
    }
    for sc in [Dl::Mixed, Dl::Empty, Dl::States, Dl::Parity] {
        let mut s = DownloadsScreen::new(env, Cx::deterministic(), sc);
        visit!(seen, format!("{form} downloads {sc:?}"), s);
    }
    let mut s = DownloadsScreen::new(env, Cx::deterministic(), Dl::Empty);
    s.request_load(LoadRequest::Season {
        account: "u1".into(),
        series: Box::new(film("s9", "Nordlicht")),
        seasons: vec![
            film("se1", "Küste"),
            film("se2", "Inseln"),
            film("se3", "Festland"),
        ],
        episodes: HashMap::from([
            (
                "se1".to_owned(),
                vec![film("a1", "Hafen"), film("a2", "Ebbe")],
            ),
            ("se2".to_owned(), vec![film("b1", "Flut")]),
        ]),
        quality_select: false,
        anchor: None,
        pictures: Default::default(),
    });
    visit!(seen, format!("{form} season sheet"), s);
    s.press("sel.open:se1");
    visit!(seen, format!("{form} season sheet, one open"), s, 600.0);
    for start in [
        Start::Address,
        Start::Accounts,
        Start::Share,
        Start::Kind,
        Start::AddKind,
    ] {
        let mut s = LoginScreen::new(env, Cx::deterministic(), start);
        visit!(seen, format!("{form} sign-in {start:?}"), s);
    }
}

fn player_pages(seen: &mut Seen, form: &str, env: Env) {
    for sc in [
        PlayerScenario::Playing,
        PlayerScenario::ManyTracks,
        PlayerScenario::LiveChannel,
    ] {
        let mut s = PlayerScreen::new(env, Cx::deterministic(), sc, 0.0);
        s.set_tech(true);
        s.set_end_time(true, 72_000.0, 0.0);
        visit!(seen, format!("{form} player {sc:?}"), s);
    }
    for key in ["settings", "tracks", "folgen"] {
        let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
        visit!(seen, format!("{form} player"), s);
        s.pointer_move(200.0, 200.0, 600.0);
        for i in 0..30 {
            let _ = s.frame(600.0 + f64::from(i) * STEP);
        }
        if let Some([x, y, w, h]) = s.frame_of(key) {
            s.touch_down(x + w / 2.0, y + h / 2.0, 1200.0);
            s.touch_up(x + w / 2.0, y + h / 2.0, 1240.0);
        }
        visit!(seen, format!("{form} player {key}"), s, 1300.0);
    }
    // The stream does not start: the page comes once the core has given up.
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Failed, 0.0);
    let mut now = 0.0;
    while now < 60_000.0 && s.vm().transport().failure.is_none() {
        now += 250.0;
        let _ = s.frame(now);
    }
    assert!(s.vm().transport().failure.is_some(), "no failure page");
    visit!(seen, format!("{form} player failure"), s, now);
}

/// Every text of the pages under `language`.
fn walk(language: &str) -> Seen {
    let _language = crate::common::ThreadLanguage::set(language);
    let mut seen = Seen::default();
    for (form, env) in forms() {
        browse_pages(&mut seen, form, env);
        settings_pages(&mut seen, form, env);
        player_pages(&mut seen, form, env);
    }
    let dir = swiftly_desktop::testdir::TestDir::new(&format!("swiftly-drawn-{language}"));
    let store = swiftly_settings::JsonFileStore::open(dir.join("s.json"))
        .unwrap_or_else(|e| panic!("the settings of the walk do not open: {e:?}"));
    let mut looks = LooksPanel::new(Arc::new(store), forms()[0].1, Cx::deterministic());
    looks.open();
    visit!(seen, "looks".to_owned(), looks);
    let locked = swiftly_support::look::Look::ALL
        .iter()
        .find(|l| l.name_key == "Abendrot")
        .unwrap_or_else(|| panic!("no look is called Abendrot"));
    let _ = looks.tap(&format!("look:{}", locked.id));
    visit!(seen, "looks preview".to_owned(), looks, 600.0);
    seen
}

fn forms_of(text: &Text) -> Vec<&'static str> {
    match text {
        Text::Simple(s) => vec![s],
        Text::Plural(all) => all.iter().map(|(_, s)| *s).collect(),
    }
}

/// The fixed parts of a catalogue text between its placeholders.
fn parts(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut part = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let holder = ["%lld", "%@", "%1$@", "%2$@", "%1$lld", "%2$lld", "%d"]
            .into_iter()
            .find(|h| rest.starts_with(h));
        if let Some(h) = holder {
            out.push(std::mem::take(&mut part));
            rest = &rest[h.len()..];
        } else {
            part.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out.push(part);
    out
}

/// Whether `text` is the catalogue text `parts` with something in every gap.
fn fills(text: &str, parts: &[String]) -> bool {
    let (Some(first), Some(last)) = (parts.first(), parts.last()) else {
        return false;
    };
    let Some(mut rest) = text.strip_prefix(first.as_str()) else {
        return false;
    };
    for middle in &parts[1..parts.len() - 1] {
        match rest.find(middle.as_str()) {
            Some(at) => rest = &rest[at + middle.len()..],
            None => return false,
        }
    }
    rest.len() > last.len() && rest.ends_with(last.as_str())
}

/// A catalogue text with placeholders, as its fixed parts.
struct Pattern {
    key: &'static str,
    german: Vec<String>,
    theirs: Vec<Vec<String>>,
}

/// The German catalogue texts among `seen`, with where they were drawn.
fn german(seen: &Seen, language: &str) -> Vec<String> {
    let entries = Catalog::builtin().entries();
    let own: HashSet<&str> = entries
        .iter()
        .filter_map(|e| e.text(language))
        .flat_map(forms_of)
        .collect();
    let mut plain: HashMap<&str, &str> = HashMap::new();
    let mut open: Vec<Pattern> = Vec::new();
    for e in entries {
        let (Some(de), Some(other)) = (e.text("de"), e.text(language)) else {
            continue;
        };
        let theirs = forms_of(other);
        for g in forms_of(de) {
            if theirs.contains(&g) || own.contains(g) {
                continue;
            }
            let p = parts(g);
            if p.len() == 1 {
                plain.insert(g, e.key);
            } else if p
                .iter()
                .any(|x| x.chars().filter(|c| c.is_alphabetic()).count() > 3)
            {
                open.push(Pattern {
                    key: e.key,
                    german: p,
                    theirs: theirs.iter().map(|t| parts(t)).collect(),
                });
            }
        }
    }
    let mut out = Vec::new();
    for (text, at) in &seen.texts {
        if own.contains(text.as_str()) {
            continue;
        }
        let key = plain.get(text.as_str()).copied().or_else(|| {
            open.iter()
                .find(|p| fills(text, &p.german) && !p.theirs.iter().any(|o| fills(text, o)))
                .map(|p| p.key)
        });
        if let Some(key) = key {
            let place = at.iter().next().map_or("", String::as_str);
            out.push(format!(
                "{text:?} (key {key:?}) on {place}, {} places",
                at.len()
            ));
        }
    }
    out
}

fn no_german_under(language: &str) {
    let seen = walk(language);
    println!(
        "{language}: {} pages, {} different texts",
        seen.pages,
        seen.texts.len()
    );
    assert!(
        seen.pages > 150 && seen.texts.len() > 400,
        "the walk saw too little: {} pages, {} texts",
        seen.pages,
        seen.texts.len()
    );
    let bad = german(&seen, language);
    assert!(
        bad.is_empty(),
        "German texts under {language} ({}):\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn no_page_draws_german_under_english() {
    no_german_under("en");
}

#[test]
fn no_page_draws_german_under_russian() {
    no_german_under("ru");
}

/// The look-out itself: the walk under German finds plenty, and a filled gap is recognised.
#[test]
fn the_german_wording_is_recognised() {
    let mut seen = Seen::default();
    for t in [
        "Danach 98,9 GB frei",
        "3 Folgen",
        "Abendrot",
        "Sunset",
        "Nordlicht",
    ] {
        seen.add("here", t);
    }
    let found = german(&seen, "en");
    assert_eq!(found.len(), 3, "{found:?}");
}
