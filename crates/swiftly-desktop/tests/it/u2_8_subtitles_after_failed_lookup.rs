//! Check u2-8: the subtitle lookup of a finished download could not ask the server (the lookup then answers with an
//! empty list). The title must get its subtitle files at the next start; today it never asks again.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_desktop::downloads_screen::Dyn;
use swiftly_desktop::live_downloads::{LookupFailed, Resolver, SubtitleLister, build_with};
use swiftly_desktop::testdir::TestDir;
use swiftly_downloads::{Art, DownloadItem};
use swiftly_vm::{DownloadsIntent, DownloadsVm, RowState};

/// One file with `Range` support, sent in pieces of 20 kB with 60 ms between them.
fn serve(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let body = body.clone();
            std::thread::spawn(move || {
                let mut s = stream;
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let from = head.lines().find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("range: bytes=")
                        .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok())
                });
                let (code, slice) = match from {
                    Some(f) if f < body.len() => ("206 Partial Content", &body[f..]),
                    _ => ("200 OK", &body[..]),
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                for piece in slice.chunks(20_000) {
                    if s.write_all(piece).is_err() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(60));
                }
            });
        }
    });
    format!("http://{addr}/v.mkv")
}

fn item(id: &str, bytes: i64) -> DownloadItem {
    let mut i = DownloadItem::new(id, "acc", Art::Film, "Film", bytes, 1.0);
    i.container = Some("mkv".into());
    i
}

fn state(vm: &DownloadsVm<Dyn>) -> Option<RowState> {
    vm.list()
        .rows
        .first()
        .and_then(|r| r.items.first())
        .map(|i| i.state)
}

fn wait(what: &str, ok: impl Fn() -> bool) {
    let t = Instant::now();
    while !ok() {
        assert!(t.elapsed() < Duration::from_secs(40), "timeout: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

fn add(vm: &DownloadsVm<Dyn>, id: &str, bytes: i64) {
    vm.send(DownloadsIntent::Start {
        items: vec![item(id, bytes)],
        images: HashMap::new(),
        check_space: false,
    })
    .unwrap();
}

#[test]
fn subtitles_the_server_could_not_be_asked_for_arrive_at_the_next_start() {
    let body: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
    let cues = b"1\n00:00:01,000 --> 00:00:02,000\nHallo\n".to_vec();
    let cue_url = serve(cues.clone()).replace("v.mkv", "Stream.srt?api_key=x");
    let media = serve(body.clone());
    let rt = runtime();
    let dir = TestDir::path_only("swiftly-u2-8");
    let engine = |reachable: bool| {
        let (media, cue_url) = (media.clone(), cue_url.clone());
        let resolver: Resolver = Arc::new(move |_, _, _, _| Ok(media.clone()));
        let lister: SubtitleLister = Arc::new(move |_, _, _| {
            let url = cue_url.clone();
            Box::pin(async move {
                if !reachable {
                    // What `Core::subtitle_lister` answers when its request fails: no answer from the server.
                    return Err(LookupFailed);
                }
                Ok(vec![(
                    3,
                    url,
                    "srt".to_owned(),
                    swiftly_vm::subtitle_sidecar::SubtitleMeta {
                        index: 3,
                        language: Some("eng".into()),
                        codec: Some("subrip".into()),
                        ..Default::default()
                    },
                )])
            })
        });
        build_with(
            dir.clone(),
            "acc",
            rt.handle().clone(),
            resolver,
            Some(lister),
        )
    };
    // The film finishes while the server cannot be asked for its subtitle files.
    let first = engine(false);
    add(&first, "film", body.len() as i64);
    // The file is whole, but the title does not count as finished while its subtitle lookup is open (`untertitelOffen`).
    wait("list file says done, subtitles open", || {
        std::fs::read_to_string(dir.join("liste.json"))
            .is_ok_and(|s| s.contains("fertig") && s.contains("untertitelOffen"))
    });
    assert_ne!(state(&first), Some(RowState::Done));
    std::thread::sleep(Duration::from_millis(500));
    drop(first);
    // Next app start, the server answers again.
    let second = engine(true);
    let file = dir
        .join(item("film", 0).subtitle_folder_name())
        .join("3.srt");
    let t = Instant::now();
    while !file.is_file() && t.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(50));
    }
    wait("title counts as finished", || {
        state(&second) == Some(RowState::Done)
    });
    assert_eq!(
        std::fs::read(&file).unwrap_or_default(),
        cues,
        "offline the film has no subtitles, and nothing asks the server for them again"
    );
}

#[test]
fn a_real_answer_of_no_subtitles_clears_the_pending_flag() {
    let body: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
    let media = serve(body.clone());
    let rt = runtime();
    let dir = TestDir::path_only("swiftly-u2-8b");
    let resolver: Resolver = Arc::new(move |_, _, _, _| Ok(media.clone()));
    let lister: SubtitleLister = Arc::new(move |_, _, _| Box::pin(async move { Ok(Vec::new()) }));
    let vm = build_with(
        dir.clone(),
        "acc",
        rt.handle().clone(),
        resolver,
        Some(lister),
    );
    add(&vm, "film", body.len() as i64);
    wait("done", || state(&vm) == Some(RowState::Done));
    wait("pending cleared in the list file", || {
        std::fs::read_to_string(dir.join("liste.json"))
            .is_ok_and(|s| s.contains("fertig") && !s.contains("untertitelOffen"))
    });
}
