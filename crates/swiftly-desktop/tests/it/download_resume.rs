//! A download that broke off goes on where it stopped only while the server still has the same file; else it starts again.
//! Real local services (127.0.0.1); values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use swiftly_desktop::downloads_screen::Dyn;
use swiftly_desktop::live_downloads;
use swiftly_desktop::testdir::TestDir;
use swiftly_downloads::{Art, DownloadItem};
use swiftly_vm::{DownloadsIntent, DownloadsVm, RowState};

use crate::local_services::Service;

const OLD: &str = "the old film, whole and in order";
const SAME_LENGTH: &str = "THE NEW FILM, WHOLE AND IN ORDER";
const LONGER: &str = "THE NEW FILM, WHOLE AND IN ORDER, WITH A LONGER END";
/// Where the first answer breaks off.
const HALF: usize = 12;

const ETAG_1: &str = "ETag: \"one\"\r\n";
const ETAG_2: &str = "ETag: \"two\"\r\n";
const DATE_1: &str = "Last-Modified: Mon, 21 Dec 2026 10:00:00 GMT\r\n";
const DATE_2: &str = "Last-Modified: Tue, 22 Dec 2026 10:00:00 GMT\r\n";

fn header(request: &str, name: &str) -> Option<String> {
    request.lines().find_map(|line| {
        let (n, v) = line.split_once(':')?;
        n.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
    })
}

fn wanted_from(request: &str) -> Option<usize> {
    let range = header(request, "range")?;
    range
        .strip_prefix("bytes=")?
        .trim_end_matches('-')
        .parse()
        .ok()
}

fn answer(status: &str, headers: &str, length: usize, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )
}

/// `film` from where the request asks for it. `asks`: the server keeps to `If-Range`, as it should.
fn serve(request: &str, film: &str, marks: &str, asks: bool) -> String {
    let still = |mark: String| marks.lines().any(|l| l.ends_with(&format!(": {mark}")));
    match wanted_from(request) {
        Some(from) if !asks || header(request, "if-range").is_none_or(still) => {
            let range = format!(
                "Content-Range: bytes {from}-{}/{}\r\n{marks}",
                film.len() - 1,
                film.len()
            );
            let rest = &film[from..];
            answer("206 Partial Content", &range, rest.len(), rest)
        }
        _ => answer("200 OK", marks, film.len(), film),
    }
}

/// A server whose first answer, the old film with `marks`, breaks off after [`HALF`]; then `later` answers.
fn breaks_off(marks: &'static str, later: impl Fn(&str) -> String + Send + 'static) -> Service {
    let asked = AtomicUsize::new(0);
    Service::http(move |request| {
        if asked.fetch_add(1, Ordering::SeqCst) == 0 {
            answer("200 OK", marks, OLD.len(), &OLD[..HALF])
        } else {
            later(request)
        }
    })
}

struct Loaded {
    film: String,
    /// The requests after the first one.
    then: Vec<String>,
    left: Vec<String>,
}

/// Loads the title from `server` to its end; `part` is what an earlier run left behind.
fn load(name: &str, server: &Service, part: Option<&str>) -> Loaded {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let dir = TestDir::path_only(&format!("swiftly-dl-resume-{name}"));
    let mut title = DownloadItem::new("m1", "acc", Art::Film, "Film", OLD.len() as i64, 1.0);
    title.container = Some("mkv".into());
    if let Some(part) = part {
        std::fs::create_dir_all(&*dir).unwrap();
        std::fs::write(dir.join(format!("{}.part", title.file_name())), part).unwrap();
    }
    let address = format!("http://127.0.0.1:{}/film", server.port);
    let vm: DownloadsVm<Dyn> = live_downloads::build_with(
        dir.clone(),
        "acc",
        rt.handle().clone(),
        Arc::new(move |_, _, _, _| Ok(address.clone())),
        None,
    );
    vm.send(DownloadsIntent::Start {
        items: vec![title.clone()],
        images: Default::default(),
        check_space: false,
    })
    .unwrap();
    let state = || vm.list().rows.first().map(|r| r.state);
    let t = std::time::Instant::now();
    while !matches!(state(), Some(RowState::Done | RowState::Failed)) && t.elapsed().as_secs() < 30
    {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(state(), Some(RowState::Done));
    let mut left: Vec<String> = std::fs::read_dir(&*dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|n| n.contains(".part"))
        .collect();
    left.sort();
    Loaded {
        film: std::fs::read_to_string(dir.join(title.file_name())).unwrap_or_default(),
        then: server.seen().split_off(1),
        left,
    }
}

#[test]
fn the_same_file_goes_on_where_it_stopped() {
    for (name, marks) in [("etag", ETAG_1), ("date", DATE_1), ("neither", "")] {
        let server = breaks_off(marks, move |r| serve(r, OLD, marks, true));
        let got = load(name, &server, None);
        assert_eq!(got.film, OLD, "{name}");
        assert_eq!(got.then.len(), 1, "{name}");
        assert_eq!(wanted_from(&got.then[0]), Some(HALF), "{name}");
        assert_eq!(got.left, Vec::<String>::new(), "{name}");
    }
}

#[test]
fn a_replaced_file_of_the_same_length_starts_again() {
    for (name, before, after, asks) in [
        ("same-etag", ETAG_1, ETAG_2, true),
        ("same-date", DATE_1, DATE_2, true),
        // A server that does not know `If-Range` still names the file it sends from.
        ("same-etag-unasked", ETAG_1, ETAG_2, false),
        ("same-date-unasked", DATE_1, DATE_2, false),
    ] {
        let server = breaks_off(before, move |r| serve(r, SAME_LENGTH, after, asks));
        let got = load(name, &server, None);
        assert_eq!(got.film, SAME_LENGTH, "{name}");
        assert_eq!(got.left, Vec::<String>::new(), "{name}");
    }
}

#[test]
fn a_replaced_file_of_another_length_starts_again() {
    for (name, before, after) in [("longer-etag", ETAG_1, ETAG_2), ("longer-neither", "", "")] {
        let server = breaks_off(before, move |r| serve(r, LONGER, after, false));
        assert_eq!(load(name, &server, None).film, LONGER, "{name}");
    }
}

/// `If-Range` takes no weak ETag: the date stands in for it.
#[test]
fn a_weak_etag_is_not_asked_with() {
    const WEAK: &str = "ETag: W/\"one\"\r\nLast-Modified: Mon, 21 Dec 2026 10:00:00 GMT\r\n";
    let server = breaks_off(WEAK, |r| serve(r, OLD, WEAK, true));
    let got = load("weak", &server, None);
    assert_eq!(got.film, OLD);
    assert_eq!(
        header(&got.then[0], "if-range").as_deref(),
        Some("Mon, 21 Dec 2026 10:00:00 GMT")
    );
}

#[test]
fn a_piece_from_elsewhere_in_the_file_is_not_put_behind_the_first() {
    let server = breaks_off(ETAG_1, |r| match wanted_from(r) {
        Some(from) => {
            let rest = &OLD[from + 4..];
            let range = format!("Content-Range: bytes {}-31/32\r\n{ETAG_1}", from + 4);
            answer("206 Partial Content", &range, rest.len(), rest)
        }
        None => serve(r, OLD, ETAG_1, true),
    });
    assert_eq!(load("elsewhere", &server, None).film, OLD);
}

#[test]
fn a_piece_that_ends_early_is_not_the_whole_file() {
    let server = breaks_off(ETAG_1, |r| match wanted_from(r) {
        Some(from) if from == HALF => {
            let range = format!("Content-Range: bytes {from}-{}/32\r\n{ETAG_1}", from + 3);
            answer("206 Partial Content", &range, 4, &OLD[from..from + 4])
        }
        _ => serve(r, OLD, ETAG_1, true),
    });
    assert_eq!(load("early", &server, None).film, OLD);
}

/// A piece an older version left behind, with nothing kept about its file but the size in the list.
#[test]
fn a_piece_of_an_older_version_goes_on_while_the_length_is_right() {
    let server = Service::http(|r| serve(r, OLD, ETAG_1, true));
    let got = load("older", &server, Some(&OLD[..HALF]));
    assert_eq!(got.film, OLD);
    assert_eq!(server.seen().len(), 1);
    assert_eq!(wanted_from(&server.seen()[0]), Some(HALF));

    let server = Service::http(|r| serve(r, LONGER, ETAG_2, true));
    let got = load("older-replaced", &server, Some(&OLD[..HALF]));
    assert_eq!(got.film, LONGER);
}
