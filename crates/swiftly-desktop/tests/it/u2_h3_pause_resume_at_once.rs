//! Check u2-h3: pause and resume in quick succession. The stopped transfer may still write the piece it was waiting
//! for after the new transfer measured the `.part` file.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_desktop::downloads_screen::Dyn;
use swiftly_desktop::live_downloads::{Resolver, build};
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
fn pause_and_resume_at_once_leaves_the_film_intact() {
    let body: Vec<u8> = (0..1_000_000u32).map(|i| (i % 251) as u8).collect();
    let url = serve(body.clone());
    let rt = runtime();
    let dir = TestDir::path_only("swiftly-u2-h3");
    let resolver: Resolver = Arc::new(move |_, _, _, _| Ok(url.clone()));
    let vm = build(dir.clone(), "acc", rt.handle().clone(), resolver);
    add(&vm, "film", body.len() as i64);
    wait("loads", || state(&vm) == Some(RowState::Loading));
    // Three double taps on the ring while it loads.
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(330));
        let _ = vm.send(DownloadsIntent::Pause("film".into()));
        let _ = vm.send(DownloadsIntent::Resume("film".into()));
    }
    wait("settles", || {
        !matches!(state(&vm), Some(RowState::Loading | RowState::Waiting))
    });
    // The finish lands after the list state settles: wait for the state itself, not for a wall-clock pause.
    wait("the film is done", || state(&vm) == Some(RowState::Done));
    let got = std::fs::read(dir.join(item("film", 0).file_name())).unwrap_or_default();
    assert_eq!(
        (state(&vm), got.len()),
        (Some(RowState::Done), body.len()),
        "the film after pause and resume"
    );
    assert!(
        got == body,
        "the file on disk is not the film the server sent"
    );
}
