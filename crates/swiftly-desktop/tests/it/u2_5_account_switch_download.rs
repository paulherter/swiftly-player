//! Check u2-5: an account switch on the desktop builds a new download engine and never stops the old one. Back on the
//! first account a second engine for it starts the same title again, and both write one `.part` file.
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
fn switching_the_account_and_back_keeps_the_running_download_intact() {
    let body: Vec<u8> = (0..2_000_000u32).map(|i| (i % 251) as u8).collect();
    let url = serve(body.clone());
    let rt = runtime();
    let dir = TestDir::path_only("swiftly-u2-5");
    let engine = |account: &str| {
        let url = url.clone();
        let resolver: Resolver = Arc::new(move |_, _, _, _| Ok(url.clone()));
        build(dir.clone(), account, rt.handle().clone(), resolver)
    };
    // Account "acc" loads a film.
    let first = engine("acc");
    add(&first, "film", body.len() as i64);
    wait("loads", || state(&first) == Some(RowState::Loading));
    std::thread::sleep(Duration::from_millis(400));
    // What `live_downloads::shared` does on a switch to another account, and on the way back: a new engine each time.
    let _other = engine("other");
    let second = engine("acc");
    let settled =
        |vm: &DownloadsVm<Dyn>| !matches!(state(vm), Some(RowState::Loading | RowState::Waiting));
    wait("both engines settle", || {
        settled(&first) && settled(&second)
    });
    std::thread::sleep(Duration::from_millis(300));
    let file = dir.join(item("film", 0).file_name());
    let got = std::fs::read(&file).unwrap_or_default();
    assert_eq!(
        (state(&second), got.len()),
        (Some(RowState::Done), body.len()),
        "the film the account sees after the switch back (first engine: {:?})",
        state(&first)
    );
    assert!(
        got == body,
        "the file on disk is not the film the server sent"
    );
}
