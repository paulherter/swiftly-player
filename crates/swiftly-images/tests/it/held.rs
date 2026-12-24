#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Held picture addresses: what is on the device shows without a request, only a fetch waits.
//!
//! Red: `a_picture_on_the_device_needs_no_server`: name the pictures with their token,
//! `perl -pi -e 's/^    let key = swiftly_jellyfin::image_key\(url\);/    return url.to_string();\n    #[allow(unreachable_code)]\n    let key = swiftly_jellyfin::image_key(url);/' crates/swiftly-images/src/store_key.rs`.
//! `a_fetch_waits_for_the_real_address`: `perl -pi -e 's/if held_number\(&job\.url\)\.is_some\(\)/if false/' crates/swiftly-images/src/loader.rs`

use std::sync::{Arc, Mutex};
use std::task::Poll;

use swiftly_images::fixture::FixtureImages;
use swiftly_images::held::{held_number, set_settler};
use swiftly_images::{Device, ImageLoader, LoadError, MemoryPlate, Priority, Slot, image_key};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use url::Url;

/// The fixture server; off, it answers nothing. Every request is written down.
#[derive(Default)]
struct Server {
    off: Mutex<bool>,
    seen: Mutex<Vec<Url>>,
}

impl HttpTransport for Server {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        self.seen.lock().unwrap().push(request.url.clone());
        if *self.off.lock().unwrap() {
            return Err(ErrorKind::Network { code: -1004 });
        }
        FixtureImages.send(request).await
    }
}

fn address(id: &str, token: &str) -> Url {
    Url::parse(&format!(
        "http://fixture.test/Items/{id}/Images/Primary?tag=t&X-Plex-Token={token}"
    ))
    .unwrap()
}

/// Number 7 proves itself at once, 8 after a while, any other does not.
fn settler() {
    set_settler(Arc::new(|url| {
        let number = held_number(&url);
        let real = matches!(number, Some(7 | 8)).then(|| {
            let real = url
                .as_str()
                .replace("held-7", "REAL")
                .replace("held-8", "REAL");
            Url::parse(&real.replace("http:", "https:")).unwrap()
        });
        let mut waited = number != Some(8);
        Box::pin(async move {
            std::future::poll_fn(|cx| {
                if std::mem::replace(&mut waited, true) {
                    return Poll::Ready(());
                }
                cx.waker().wake_by_ref();
                Poll::Pending
            })
            .await;
            real
        })
    }));
}

fn load(loader: &ImageLoader<Server>, url: &Url) -> Slot {
    loader.request(url, 400, Priority::Visible);
    loader.settle();
    loader.poll();
    loader.request(url, 400, Priority::Visible)
}

#[test]
fn a_picture_on_the_device_needs_no_server() {
    settler();
    let (server, disk) = (
        Arc::new(Server::default()),
        Arc::new(MemoryPlate::new(10_000_000)),
    );
    let (real, held) = (address("a", "REAL"), address("a", "held-3"));
    assert_eq!(image_key(&real), image_key(&held));

    // In memory.
    let loader = ImageLoader::new(
        Arc::clone(&server),
        Some(Arc::clone(&disk) as _),
        Device::Mac,
    );
    assert!(matches!(load(&loader, &real), Slot::Ready(_)));
    *server.off.lock().unwrap() = true;
    server.seen.lock().unwrap().clear();
    assert!(loader.cached(&held).is_some());
    assert!(matches!(
        loader.request(&held, 400, Priority::Visible),
        Slot::Ready(_)
    ));

    // On disk, after a restart, at another address of the same server.
    let restarted = ImageLoader::new(Arc::clone(&server), Some(disk as _), Device::Mac);
    let elsewhere = Url::parse(&held.as_str().replace("fixture.test", "other.test:32400")).unwrap();
    assert!(matches!(load(&restarted, &elsewhere), Slot::Ready(_)));
    assert!(server.seen.lock().unwrap().is_empty(), "nothing was asked");
}

#[test]
fn a_fetch_waits_for_the_real_address() {
    settler();
    let server = Arc::new(Server::default());
    let loader = ImageLoader::new(Arc::clone(&server), None, Device::Mac);
    assert!(matches!(
        load(&loader, &address("b", "held-7")),
        Slot::Ready(_)
    ));
    let seen = server.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].scheme(), "https");
    assert_eq!(held_number(&seen[0]), None);
    assert!(matches!(
        load(&loader, &address("d", "held-8")),
        Slot::Ready(_)
    ));

    // Nobody proved to be the server: nothing goes out, not even the question for the picture.
    let refused = load(&loader, &address("c", "held-3"));
    assert!(matches!(refused, Slot::Failed(LoadError::Network)));
    assert_eq!(server.seen.lock().unwrap().len(), 2);
}
