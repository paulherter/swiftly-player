//! The Seerr screens against a server that counts the calls of an account, as the Engine does: 120 in a minute, then 429
//! with the seconds left. A start with many requests must stay below it, and a tapped title must open.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, LayerConfig, LayeredTransport, TokioTimer,
};
use swiftly_seerr::{BodyStash, NoCookies, SeerrAccess, SeerrClient};
use swiftly_vm::{ListLoad, SeerrHub, SeerrListsScreen, SeerrTitleScreen, TitleLoad, today_utc};

const PER_MINUTE: usize = 120;
const SEASONS: i64 = 12;

/// What the server saw.
#[derive(Default)]
struct Book {
    counted: Vec<String>,
    refused: usize,
    running: usize,
    peak: usize,
    /// Answer the next counted calls with 429 and this many seconds.
    refuse_next: usize,
    /// The seconds a refusal names (0: one).
    pause: u32,
}

#[derive(Clone)]
struct Counting(Arc<Mutex<Book>>, Arc<String>);

fn answer(status: u16, headers: Vec<(String, String)>, body: String) -> HttpResponse {
    HttpResponse {
        status,
        headers,
        body: body.into_bytes(),
        url: None,
        elsewhere: false,
    }
}

impl HttpTransport for Counting {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        let book = Arc::clone(&self.0);
        let requests = Arc::clone(&self.1);
        async move {
            let path = request.url.path().trim_start_matches("/api/v1/").to_owned();
            let kind = path.split('/').next().unwrap_or_default().to_owned();
            let counted = matches!(kind.as_str(), "movie" | "tv" | "discover" | "search");
            if counted {
                let mut b = book.lock().unwrap();
                b.counted.push(path.clone());
                if b.counted.len() > PER_MINUTE || b.refuse_next > 0 {
                    b.refuse_next = b.refuse_next.saturating_sub(1);
                    b.refused += 1;
                    return Ok(answer(
                        429,
                        vec![("Retry-After".into(), b.pause.max(1).to_string())],
                        r#"{"message":"Too many"}"#.into(),
                    ));
                }
                b.running += 1;
                b.peak = b.peak.max(b.running);
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
            if counted {
                book.lock().unwrap().running -= 1;
            }
            let parts: Vec<&str> = path.split('/').collect();
            let body = match parts.as_slice() {
                ["auth", "me"] => r#"{"id":2,"displayName":"demo","permissions":32}"#.to_owned(),
                ["request"] => requests.as_str().to_owned(),
                ["movie", id] => {
                    format!(r#"{{"id":{id},"title":"Film {id}","releaseDate":"2024-03-01"}}"#)
                }
                ["tv", id] => {
                    let seasons: Vec<String> = (1..=SEASONS)
                        .map(|n| {
                            format!(
                                r#"{{"seasonNumber":{n},"episodeCount":10,"airDate":"20{:02}-01-01"}}"#,
                                n + 10
                            )
                        })
                        .collect();
                    format!(
                        r#"{{"id":{id},"name":"Serie {id}","firstAirDate":"2011-01-01","status":"Returning Series","seasons":[{}]}}"#,
                        seasons.join(",")
                    )
                }
                ["tv", _, "season", n] => format!(
                    r#"{{"seasonNumber":{n},"episodes":[{{"episodeNumber":1,"airDate":"2022-01-01"}}]}}"#
                ),
                _ => return Ok(answer(200, Vec::new(), "{}".into())),
            };
            Ok(answer(200, Vec::new(), body))
        }
    }
}

#[derive(Default)]
struct Memory(Mutex<HashMap<String, Vec<u8>>>);

impl BodyStash for Memory {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn put(&self, key: &str, body: &[u8]) {
        self.0.lock().unwrap().insert(key.to_owned(), body.to_vec());
    }
}

/// `n` finished requests, every second one a series.
fn requests(n: i64) -> String {
    let today = today_utc();
    let rows: Vec<String> = (1..=n)
        .map(|i| {
            let kind = if i % 2 == 0 { "tv" } else { "movie" };
            format!(
                r#"{{"id":{i},"status":5,"mediaType":"{kind}","updatedAt":"{today}T08:00:00.000Z","requestedBy":{{"id":2}},"media":{{"id":{i},"tmdbId":{},"mediaType":"{kind}","status":5}}}}"#,
                1000 + i
            )
        })
        .collect();
    format!(
        r#"{{"pageInfo":{{"pages":1,"pageSize":50,"results":{n},"page":1}},"results":[{}]}}"#,
        rows.join(",")
    )
}

type Hub = SeerrHub<LayeredTransport<Counting>, NoCookies>;

fn hub(book: &Arc<Mutex<Book>>, stash: &Arc<Memory>, rows: i64) -> Arc<Hub> {
    let transport = LayeredTransport::with_config(
        Counting(Arc::clone(book), Arc::new(requests(rows))),
        Arc::new(TokioTimer),
        LayerConfig {
            max_per_host: 12,
            ..LayerConfig::default()
        },
    );
    let client = SeerrClient::new(
        SeerrAccess::new("https://seerr.test", "connect.sid=x", &[]),
        transport,
    )
    .with_stash(Arc::clone(stash) as Arc<dyn BodyStash>);
    SeerrHub::new(Some(client), "de".into())
}

fn run<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(f)
}

#[test]
fn a_start_with_many_requests_stays_below_the_limit_and_a_tapped_title_opens() {
    let (book, stash) = (Arc::default(), Arc::default());
    let hub = hub(&book, &stash, 40);
    run(async {
        assert!(hub.warm_up().await);
        let lists = SeerrListsScreen::new(Arc::clone(&hub));
        lists
            .load_home(Vec::new(), true, true, |_, _| async { None })
            .await;
        let started = book.lock().unwrap().counted.len();
        assert!(started <= 40, "most of the minute is left: {started}");
        assert!(book.lock().unwrap().peak <= 12);

        // The title somebody taps now.
        let page = SeerrTitleScreen::new(Arc::clone(&hub), "tv".into(), 4711);
        assert_eq!(page.load().await.load, TitleLoad::Content);
        // The whole list, asked for by its page, names every request.
        let mine = lists.load_requests().await;
        assert_eq!(mine.load, ListLoad::Content);
        assert_eq!(mine.rows.len(), 40);
    });
    let b = book.lock().unwrap();
    assert_eq!(b.refused, 0, "{} calls", b.counted.len());
}

/// Films of the counting server start at 5000, series at 6000 (twelve seasons each).
#[test]
fn ten_titles_tapped_one_after_the_other_open_at_once_right_after_a_start() {
    let (book, stash) = (Arc::default(), Arc::default());
    let hub = hub(&book, &stash, 40);
    run(async {
        assert!(hub.warm_up().await);
        let began = std::time::Instant::now();
        for n in 0..5 {
            for (art, id) in [("movie", 5000 + n), ("tv", 6000 + n % 2)] {
                let page = SeerrTitleScreen::new(Arc::clone(&hub), art.into(), id);
                assert_eq!(page.load().await.load, TitleLoad::Content, "{art} {id}");
            }
        }
        assert!(
            began.elapsed() < Duration::from_millis(900),
            "{:?}",
            began.elapsed()
        );
    });
    let b = book.lock().unwrap();
    assert_eq!(b.refused, 0, "{} calls", b.counted.len());
    // A series opened again asks for no season twice.
    let seasons = b
        .counted
        .iter()
        .filter(|p| p.starts_with("tv/6000/season"))
        .count();
    assert_eq!(seasons, 12);
}

#[test]
fn a_title_waits_out_the_pause_the_server_names_and_then_opens() {
    let (book, stash): (Arc<Mutex<Book>>, _) = (Arc::default(), Arc::default());
    let hub = hub(&book, &stash, 0);
    run(async {
        assert!(hub.ensure().await);
        book.lock().unwrap().refuse_next = 1;
        let began = std::time::Instant::now();
        let page = SeerrTitleScreen::new(Arc::clone(&hub), "movie".into(), 7);
        assert_eq!(page.load().await.load, TitleLoad::Content);
        assert!(began.elapsed() >= Duration::from_millis(990));
    });
    let b = book.lock().unwrap();
    let asked = b.counted.iter().filter(|p| *p == "movie/7").count();
    assert!(asked <= 2, "asked again at once: {:?}", b.counted);
}

#[test]
fn during_a_long_pause_a_known_title_shows_and_an_unknown_one_says_so_at_once() {
    let (book, stash): (Arc<Mutex<Book>>, _) = (Arc::default(), Arc::default());
    let load = |hub: &Arc<Hub>, id: i64| {
        let page = SeerrTitleScreen::new(Arc::clone(hub), "movie".into(), id);
        async move { page.load().await }
    };
    run(async {
        // Read once, on an earlier start.
        assert_eq!(
            load(&hub(&book, &stash, 0), 7).await.load,
            TitleLoad::Content
        );
        let hub = hub(&book, &stash, 0);
        assert!(hub.ensure().await);
        {
            let mut b = book.lock().unwrap();
            (b.refuse_next, b.pause) = (99, 45);
        }
        let began = std::time::Instant::now();
        assert_eq!(load(&hub, 7).await.load, TitleLoad::Content);
        assert_eq!(load(&hub, 8).await.load, TitleLoad::Offline);
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
    });
}

#[test]
fn the_facts_of_a_finished_title_are_read_once_and_kept_over_a_restart() {
    let (book, stash) = (Arc::default(), Arc::default());
    let films = |b: &Arc<Mutex<Book>>| {
        let b = b.lock().unwrap();
        b.counted.iter().filter(|p| p.starts_with("movie/")).count()
    };
    run(async {
        let lists = SeerrListsScreen::new(hub(&book, &stash, 10));
        lists.load_requests().await;
        assert_eq!(films(&book), 5);
        // The next start: a new hub over the same stored answers.
        let lists = SeerrListsScreen::new(hub(&book, &stash, 10));
        assert_eq!(lists.load_requests().await.rows.len(), 10);
        assert_eq!(films(&book), 5);
    });
}

#[test]
fn titles_that_were_there_before_the_connection_never_come_as_arrivals() {
    let (book, stash) = (Arc::default(), Arc::default());
    let found = |_: String, tmdb: i64| async move {
        Some(swiftly_vm::LibraryHit {
            id: format!("lib-{tmdb}"),
            cover: None,
            year: None,
            name: None,
            progress: None,
            mark: None,
        })
    };
    run(async {
        // The first contact, with three titles that are there already.
        let lists = SeerrListsScreen::new(hub(&book, &stash, 3));
        let home = lists.load_home(Vec::new(), true, false, found).await;
        assert!(home.arrivals.is_empty(), "{:?}", home.arrivals);
        // The next start: a fourth one arrived meanwhile, and only that one is news.
        let lists = SeerrListsScreen::new(hub(&book, &stash, 4));
        let home = lists.load_home(Vec::new(), true, false, found).await;
        let ids: Vec<i64> = home.arrivals.iter().map(|a| a.request_id).collect();
        assert_eq!(ids, [4]);
    });
}
