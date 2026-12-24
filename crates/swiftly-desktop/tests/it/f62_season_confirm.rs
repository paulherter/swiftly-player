//! F-62: "Laden" in the season sheet leads to the download sheet of the chosen episodes (`SeriesView.sheetShow`,
//! `LoadFlow`): size, sound and space first, then the start. Without enough space or Wi-Fi it says so and offers the way
//! out; before, the sheet closed and nothing happened. A failed read can be started again.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use swiftly_desktop::downloads_screen::{DownloadsScreen, LoadRequest, Scenario};
use swiftly_desktop::live_downloads::{SeasonRead, SeasonSource, read_again};
use swiftly_downloads::Intent;
use swiftly_layout::Size;
use swiftly_model::Item;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::DownloadsIntent;

const GB: i64 = 1_000_000_000;

fn screen() -> DownloadsScreen {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    DownloadsScreen::new(env, Cx::deterministic(), Scenario::Empty)
}

fn episodes(size: Option<i64>) -> Vec<Item> {
    let size = size.map_or(String::new(), |s| format!(r#""Size":{s},"#));
    serde_json::from_str(&format!(
        r#"[{{"Id":"e1","Name":"Eins","IndexNumber":1,"ParentIndexNumber":1,"MediaSources":[{{"Id":"m1",{size}"Container":"mkv"}}]}},
            {{"Id":"e2","Name":"Zwei","IndexNumber":2,"ParentIndexNumber":1,"MediaSources":[{{"Id":"m2",{size}"Container":"mkv"}}]}}]"#
    ))
    .expect("episodes")
}

fn season_sheet(size: Option<i64>) -> LoadRequest {
    LoadRequest::Season {
        account: "u1".into(),
        series: Box::new(Item {
            id: "s9".into(),
            name: "Die Nachbarn".into(),
            ..Item::default()
        }),
        seasons: vec![Item {
            id: "se1".into(),
            name: "Staffel 1".into(),
            ..Item::default()
        }],
        episodes: HashMap::from([("se1".to_owned(), episodes(size))]),
        quality_select: true,
        anchor: None,
        pictures: Default::default(),
    }
}

fn collect(nodes: &[A11yNode], out: &mut Vec<String>) {
    for n in nodes {
        out.push(n.label.clone());
        out.extend(n.value.clone());
        collect(&n.children, out);
    }
}

fn says(d: &mut DownloadsScreen, now: &mut f64, text: &str) -> bool {
    for _ in 0..40 {
        *now += 1000.0 / 60.0;
        let _ = d.frame(*now);
    }
    let mut all = Vec::new();
    collect(&d.a11y_nodes(), &mut all);
    all.iter().any(|t| t.contains(text))
}

fn engine(d: &DownloadsScreen, intent: Intent) {
    d.vm()
        .send(DownloadsIntent::Engine(Box::new(intent)))
        .unwrap();
}

#[test]
fn the_selection_leads_to_the_download_sheet_and_that_one_starts() {
    let (mut d, mut now) = (screen(), 0.0);
    d.request_load(season_sheet(Some(2 * GB)));
    d.press("sel.all");
    d.press("sel.go");
    assert!(d.load_open(), "the download sheet stands");
    assert!(d.vm().entries().is_empty(), "nothing started yet");
    assert!(says(&mut d, &mut now, "Die Nachbarn laden"));
    assert!(says(&mut d, &mut now, "MKV"), "the quality row");
    d.press("load.go");
    assert!(!d.load_open());
    assert_eq!(d.vm().entries().len(), 2);
}

#[test]
fn a_series_that_does_not_fit_says_so_instead_of_doing_nothing() {
    let (mut d, mut now) = (screen(), 0.0);
    d.request_load(season_sheet(Some(80 * GB)));
    d.press("sel.all");
    d.press("sel.go");
    assert!(d.load_open());
    assert!(says(&mut d, &mut now, "Nicht genug Platz"));
    assert!(says(&mut d, &mut now, "Verstanden"));
    d.press("load.close");
    assert!(!d.load_open() && d.vm().entries().is_empty());
}

/// The rule counts even while nothing waits in the list yet.
#[test]
fn without_wifi_the_sheet_queues_or_loads_over_mobile_data() {
    for over_mobile in [false, true] {
        let (mut d, mut now) = (screen(), 0.0);
        engine(
            &d,
            Intent::NetworkChanged {
                wlan: false,
                none: false,
            },
        );
        d.request_load(season_sheet(Some(2 * GB)));
        d.press("sel.all");
        d.press("sel.go");
        assert!(says(&mut d, &mut now, "Kein WLAN"));
        assert!(says(&mut d, &mut now, "In die Warteschlange"));
        d.press(if over_mobile {
            "load.cell"
        } else {
            "load.queue"
        });
        assert_eq!(d.vm().entries().len(), 2);
        assert_eq!(d.vm().storage().only_over_wlan, !over_mobile);
    }
}

/// The reserve of 1 GiB was taken off twice: the footer said "too little" for a file that fits.
#[test]
fn the_footer_keeps_the_reserve_back_once() {
    let (mut d, mut now) = (screen(), 0.0);
    engine(&d, Intent::SpaceChanged(10 * GB));
    d.request_load(season_sheet(Some(4 * GB)));
    d.press("sel.all");
    assert!(!says(&mut d, &mut now, "zu wenig"));
    d.press("sel.go");
    assert!(says(&mut d, &mut now, "Danach frei"));
}

#[test]
fn an_episode_without_a_known_size_shows_a_dash() {
    let (mut d, mut now) = (screen(), 0.0);
    d.request_load(season_sheet(None));
    d.press("sel.open:se1");
    assert!(says(&mut d, &mut now, "\u{2014}"));
}

/// The server does not answer until `up`.
struct Flaky {
    up: AtomicBool,
}

impl SeasonSource for Flaky {
    fn seasons(&self, _: &str) -> Option<Vec<Item>> {
        Some(vec![Item {
            id: "se1".into(),
            name: "Staffel 1".into(),
            ..Item::default()
        }])
    }
    fn episodes(&self, _: &str, _: &str) -> Option<Vec<Item>> {
        self.up
            .load(Ordering::SeqCst)
            .then(|| episodes(Some(2 * GB)))
    }
}

/// Feeds `d` until the read is over, as the suite does, and hands the ended read back.
fn finish(mut read: SeasonRead, d: &mut DownloadsScreen) -> SeasonRead {
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < Duration::from_secs(5), "the read ends");
        let pending: Vec<String> = d.season_pending().concat();
        let poll = read.poll(d.load_open(), &pending);
        if let Some(request) = poll.open {
            d.request_load(request);
        }
        for (id, list) in poll.loaded {
            d.season_loaded(&id, list);
        }
        if poll.finished {
            d.season_finished();
        }
        if poll.gone {
            return read;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_failed_read_starts_again_from_the_sheet() {
    let (mut d, mut now) = (screen(), 0.0);
    let source = Arc::new(Flaky {
        up: AtomicBool::new(false),
    });
    let read = SeasonRead::start(
        Arc::clone(&source) as Arc<dyn SeasonSource>,
        "s9",
        "Die Nachbarn",
        "u1",
        None,
    );
    let ended = finish(read, &mut d);
    assert!(says(&mut d, &mut now, "Erneut versuchen"));
    assert!(!d.take_season_retry());
    source.up.store(true, Ordering::SeqCst);
    d.press("sel.retry");
    assert!(d.take_season_retry(), "the host hears about it");
    finish(ended.again(), &mut d);
    assert!(says(&mut d, &mut now, "Staffel 1"));
    assert!(!says(&mut d, &mut now, "wird gelesen"));
    d.press("sel.all");
    d.press("sel.go");
    d.press("load.go");
    assert_eq!(d.vm().entries().len(), 2);
}

/// The first season fails at once, the second is still on its way: the button is there already.
struct Halting {
    up: AtomicBool,
    go: AtomicBool,
}

impl SeasonSource for Halting {
    fn seasons(&self, _: &str) -> Option<Vec<Item>> {
        let season = |id: &str, name: &str| Item {
            id: id.into(),
            name: name.into(),
            ..Item::default()
        };
        Some(vec![season("se1", "Staffel 1"), season("se2", "Staffel 2")])
    }
    fn episodes(&self, _: &str, season: &str) -> Option<Vec<Item>> {
        if self.up.load(Ordering::SeqCst) {
            return Some(episodes(Some(2 * GB)));
        }
        while season == "se2" && !self.go.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }
}

#[test]
fn a_retry_during_the_read_is_not_lost() {
    let (mut d, mut now) = (screen(), 0.0);
    let source = Arc::new(Halting {
        up: AtomicBool::new(false),
        go: AtomicBool::new(false),
    });
    let mut read = Some(SeasonRead::start(
        Arc::clone(&source) as Arc<dyn SeasonSource>,
        "s9",
        "Die Nachbarn",
        "u1",
        None,
    ));
    let mut ended = None;
    // One frame of the suite (`pump_season_read`).
    let pump =
        |d: &mut DownloadsScreen, read: &mut Option<SeasonRead>, ended: &mut Option<SeasonRead>| {
            read_again(d, read, ended);
            if let Some(mut r) = read.take() {
                let pending: Vec<String> = d.season_pending().concat();
                let poll = r.poll(d.load_open(), &pending);
                if let Some(request) = poll.open {
                    d.request_load(request);
                }
                for (id, list) in poll.loaded {
                    d.season_loaded(&id, list);
                }
                if poll.finished {
                    d.season_finished();
                    *ended = Some(r);
                } else if !poll.gone {
                    *read = Some(r);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        };
    let start = Instant::now();
    while !says(&mut d, &mut now, "Erneut versuchen") {
        assert!(start.elapsed() < Duration::from_secs(10), "the button");
        pump(&mut d, &mut read, &mut ended);
    }
    assert!(read.is_some(), "the second season is still on its way");
    d.press("sel.retry");
    pump(&mut d, &mut read, &mut ended);
    source.up.store(true, Ordering::SeqCst);
    source.go.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while read.is_some() || !says(&mut d, &mut now, "Staffel 2") {
        assert!(start.elapsed() < Duration::from_secs(10), "read again");
        pump(&mut d, &mut read, &mut ended);
    }
    assert!(!says(&mut d, &mut now, "Erneut versuchen"));
    assert!(!says(&mut d, &mut now, "wird gelesen"));
}

/// `downloadQualitySelectable` false: the original only, and no single sound track of a film.
#[test]
fn an_account_without_converting_gets_the_original_only() {
    let LoadRequest::Season { quality_select, .. } = season_sheet(Some(2 * GB)).original_only()
    else {
        panic!("still the season sheet");
    };
    assert!(!quality_select);
    let (mut d, mut now) = (screen(), 0.0);
    d.request_load(season_sheet(Some(2 * GB)).original_only());
    assert!(says(&mut d, &mut now, "Kleinere Fassungen gibt der Server"));
}
