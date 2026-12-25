//! Downloads behind an access guard: film, subtitle file and picture carry the user's own headers to the own server and to
//! no other, and go the way the settings name (accepted certificate, proxy) like every other request.
//! Real local services (127.0.0.1); values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use swiftly_desktop::downloads_screen::Dyn;
use swiftly_desktop::live_downloads::{self, SubtitleLister};
use swiftly_desktop::testdir::TestDir;
use swiftly_downloads::{Art, DownloadItem};
use swiftly_jellyfin::{OwnHeader, OwnHeaders};
use swiftly_net::{TlsOptions, Url};
use swiftly_vm::{DownloadsIntent, DownloadsVm, RowState};

use crate::local_services::{Service, reply};

const FILM: &str = "the film, whole and in order";

fn has(request: &str, name: &str) -> bool {
    request.lines().any(|line| {
        line.split_once(':')
            .is_some_and(|(n, _)| n.eq_ignore_ascii_case(name))
    })
}

/// The film, from where the request asks for it.
fn film(request: &str) -> String {
    let from = request.lines().find_map(|line| {
        line.to_ascii_lowercase()
            .strip_prefix("range: bytes=")
            .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok())
    });
    match from {
        Some(from) => reply("206 Partial Content", "", &FILM[from..]),
        None => reply("200 OK", "", FILM),
    }
}

fn moved(to: String) -> impl Fn(&str) -> String + Send + 'static {
    move |_| reply("302 Found", &format!("Location: {to}\r\n"), "")
}

/// One title with its engine, in a folder of its own.
struct Bench {
    dir: TestDir,
    vm: DownloadsVm<Dyn>,
    title: DownloadItem,
    _rt: tokio::runtime::Runtime,
}

impl Bench {
    /// `base` is the address of the own server; the headers are registered for it.
    fn new(name: &str, base: &str, tls: &TlsOptions, subtitles: Option<SubtitleLister>) -> Bench {
        OwnHeaders::set_down(
            &[OwnHeader::new("X-Gate", "made-up")],
            &Url::parse(base).unwrap(),
        );
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = TestDir::path_only(&format!("swiftly-dl-headers-{name}"));
        let address = format!("{base}/film");
        let vm = live_downloads::build_over(
            dir.clone(),
            "acc",
            rt.handle().clone(),
            Arc::new(move |_, _, _, _| Ok(address.clone())),
            subtitles,
            tls,
        );
        let mut title = DownloadItem::new("m1", "acc", Art::Film, "Film", FILM.len() as i64, 1.0);
        title.container = Some("mkv".into());
        Bench {
            dir,
            vm,
            title,
            _rt: rt,
        }
    }

    fn load(&self, picture: Option<String>) {
        self.vm
            .send(DownloadsIntent::Start {
                items: vec![self.title.clone()],
                images: picture
                    .map(|url| HashMap::from([("m1".to_owned(), url)]))
                    .unwrap_or_default(),
                check_space: false,
            })
            .unwrap();
    }

    /// Waits until the title is through or has failed.
    fn ends(&self) -> Option<RowState> {
        let state = || self.vm.list().rows.first().map(|r| r.state);
        let t = Instant::now();
        while !matches!(state(), Some(RowState::Done | RowState::Failed))
            && t.elapsed() < Duration::from_secs(20)
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        state()
    }

    fn film(&self) -> String {
        std::fs::read_to_string(self.dir.join(self.title.file_name())).unwrap_or_default()
    }
}

fn eventually(what: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    while !what() && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    what()
}

#[test]
fn film_subtitle_and_picture_pass_the_access_guard() {
    let own = Service::http(|request| {
        if has(request, "x-gate") {
            film(request)
        } else {
            reply("403 Forbidden", "", "")
        }
    });
    let base = format!("http://127.0.0.1:{}", own.port);
    let cues = format!("{base}/cues.srt");
    let lister: SubtitleLister = Arc::new(move |_, _, _| {
        let cues = cues.clone();
        Box::pin(async move {
            Ok(vec![(
                3,
                cues,
                "srt".to_owned(),
                swiftly_vm::subtitle_sidecar::SubtitleMeta::default(),
            )])
        })
    });
    let bench = Bench::new("guard", &base, &TlsOptions::default(), Some(lister));
    bench.load(Some(format!("{base}/picture")));
    assert_eq!(bench.ends(), Some(RowState::Done));
    assert_eq!(bench.film(), FILM);
    let cues = bench
        .dir
        .join(bench.title.subtitle_folder_name())
        .join("3.srt");
    assert!(eventually(|| cues.is_file()), "the subtitle file");
    let picture = bench.dir.join(DownloadItem::image_name("acc", "m1"));
    assert!(eventually(|| picture.is_file()), "the picture");
}

#[test]
fn another_server_gets_the_download_without_them_and_goes_on_where_it_stopped() {
    let other = Service::http(film);
    let own = Service::http(moved(format!("http://localhost:{}/there", other.port)));
    let base = format!("http://127.0.0.1:{}", own.port);
    let bench = Bench::new("elsewhere", &base, &TlsOptions::default(), None);
    std::fs::create_dir_all(&*bench.dir).unwrap();
    let part = format!("{}.part", bench.title.file_name());
    std::fs::write(bench.dir.join(part), &FILM[..8]).unwrap();
    bench.load(None);
    assert_eq!(bench.ends(), Some(RowState::Done));
    assert_eq!(bench.film(), FILM);
    assert!(has(&own.seen()[0], "x-gate"));
    assert!(has(&other.seen()[0], "range"), "from the start again");
    assert!(!has(&other.seen()[0], "x-gate"));
}

#[test]
fn https_of_the_same_name_gets_them_once_its_certificate_is_accepted() {
    let secure = Service::https(film);
    let own = Service::http(moved(format!("https://127.0.0.1:{}/film", secure.port)));
    let base = format!("http://127.0.0.1:{}", own.port);
    let accepted = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into()],
        ..TlsOptions::default()
    };
    let bench = Bench::new("accepted", &base, &accepted, None);
    bench.load(None);
    assert!(eventually(|| bench.film() == FILM));
    assert!(has(&secure.seen()[0], "x-gate"));
}

#[test]
fn without_a_valid_certificate_nothing_is_sent() {
    let secure = Service::https(film);
    let own = Service::http(moved(format!("https://127.0.0.1:{}/film", secure.port)));
    let base = format!("http://127.0.0.1:{}", own.port);
    let bench = Bench::new("refused", &base, &TlsOptions::default(), None);
    bench.load(None);
    // The second try shows that the first one is over.
    assert!(eventually(|| own.seen().len() > 1));
    assert_eq!(secure.seen(), Vec::<String>::new());
    assert_eq!(bench.film(), "");
}

/// The proxy of the settings: it is the only way to this server, whose name no one else knows.
#[test]
fn a_download_goes_through_the_proxy_of_the_settings() {
    static ASKED: OnceLock<String> = OnceLock::new();
    let proxy = Service::http(|request| {
        let _ = ASKED.set(request.lines().next().unwrap_or_default().to_owned());
        film(request)
    });
    let tls = TlsOptions {
        proxy: Some(format!("http://127.0.0.1:{}", proxy.port)),
        ..TlsOptions::default()
    };
    let bench = Bench::new("proxy", "http://films.invalid:8096", &tls, None);
    bench.load(None);
    assert!(eventually(|| bench.film() == FILM));
    assert!(
        ASKED
            .get()
            .unwrap()
            .starts_with("GET http://films.invalid:8096/film ")
    );
}
