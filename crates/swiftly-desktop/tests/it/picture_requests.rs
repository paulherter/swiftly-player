//! Every picture slot is requested and decoded at least as large as it is drawn on the device.
//!
//! The server (here a stand-in that resizes like Jellyfin: `maxWidth` / `maxHeight` fit the box, never above the
//! original) only sends what the request names, and the loader decodes down to a border. A request or a border below the
//! device pixels of the slot shows as a soft picture: the GPU stretches it.

use std::cell::RefCell;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use swiftly_desktop::hub::{Backend, HubSlot, HubSlotExt, ImageHub, RemoteSlot};
use swiftly_desktop::net::{AppTransport, SavedPictures};
use swiftly_images::{Device, ImageLoader, Priority, Slot, Url};
use swiftly_jellyfin::{OwnHeader, OwnHeaders};
use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, ReqwestTransport, TlsOptions,
    TransportConfig,
};
use swiftly_ui::Cx;
use swiftly_vm::{ImageKind, ImageRef};

/// A server that holds `original` pictures and answers like Jellyfin's resizer.
struct Resizing;

/// The original of an item: ids starting with `still` are 16:9 Full HD, `back` 4K backdrops, the rest 2:3 posters.
fn original(id: &str) -> (u32, u32) {
    if id.starts_with("back") {
        (3840, 2160)
    } else if id.starts_with("still") {
        (1920, 1080)
    } else {
        (2000, 3000)
    }
}

fn fit(original: (u32, u32), max_w: Option<u32>, max_h: Option<u32>) -> (u32, u32) {
    let k = [
        max_w.map(|w| f64::from(w) / f64::from(original.0)),
        max_h.map(|h| f64::from(h) / f64::from(original.1)),
        Some(1.0),
    ]
    .into_iter()
    .flatten()
    .fold(f64::MAX, f64::min);
    (
        (f64::from(original.0) * k).round() as u32,
        (f64::from(original.1) * k).round() as u32,
    )
}

impl HttpTransport for Resizing {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let id = request
            .url
            .path_segments()
            .and_then(|mut s| s.nth(1))
            .unwrap_or("x")
            .to_owned();
        let ask = |k: &str| {
            request
                .url
                .query_pairs()
                .find(|(n, _)| n == k)
                .and_then(|(_, v)| v.parse::<u32>().ok())
        };
        let (w, h) = fit(original(&id), ask("maxWidth"), ask("maxHeight"));
        Ok(
            HttpResponse::new(200, swiftly_images::fixture::png(&id, w, h))
                .with_header("Content-Type", "image/png"),
        )
    }
}

/// The loader, noting for every ready picture what it decoded to.
struct Noting {
    inner: ImageLoader<Resizing>,
    decoded: Rc<RefCell<Vec<(String, u32, u32)>>>,
}

impl Backend for Noting {
    fn request(&self, url: &Url, border: u32, priority: Priority) -> Slot {
        let slot = self.inner.request(url, border, priority);
        if let Slot::Ready(img) = &slot {
            self.decoded
                .borrow_mut()
                .push((url.to_string(), img.width, img.height));
        }
        slot
    }
    fn cancel(&self, url: &Url) {
        self.inner.cancel(url);
    }
    fn poll(&self) -> Vec<String> {
        self.inner.poll()
    }
    fn tones(&self, url: &Url) -> Option<Vec<f64>> {
        self.inner.tones(url)
    }
    fn settle(&self) {
        self.inner.settle();
    }
}

/// What the app asks for in each slot (the addresses are those the core builds) and how large the slot is in points.
struct Case {
    name: &'static str,
    address: &'static str,
    points: (f32, f32),
}

const CASES: [Case; 6] = [
    Case {
        name: "poster tile",
        address: "http://h/Items/poster1/Images/Primary?tag=t&maxHeight=360&quality=90",
        points: (150.0, 225.0),
    },
    Case {
        name: "large poster (detail page)",
        address: "http://h/Items/poster1/Images/Primary?tag=t&maxHeight=360&quality=90",
        points: (260.0, 390.0),
    },
    Case {
        name: "landscape tile",
        address: "http://h/Items/back1/Images/Backdrop?tag=t&maxWidth=640&quality=90",
        points: (280.0, 158.0),
    },
    Case {
        name: "header backdrop",
        address: "http://h/Items/back1/Images/Backdrop?tag=t&maxWidth=1200&quality=90",
        points: (1451.0, 454.0),
    },
    Case {
        name: "full-width header backdrop",
        address: "http://h/Items/back1/Images/Backdrop?tag=t&maxWidth=1200&quality=90",
        points: (1920.0, 600.0),
    },
    Case {
        name: "episode still",
        address: "http://h/Items/still1/Images/Primary?tag=t&maxHeight=280&quality=90",
        points: (240.0, 135.0),
    },
];

#[test]
fn no_slot_is_decoded_smaller_than_it_is_drawn() {
    let mut worst = Vec::new();
    for scale in [1.0_f32, 1.5, 2.0] {
        for case in &CASES {
            let cx = Cx::deterministic().with_image_page(4096);
            let decoded = Rc::new(RefCell::new(Vec::new()));
            let loader = ImageLoader::new(Arc::new(Resizing), None, Device::Mac);
            let backend = Noting {
                inner: loader,
                decoded: Rc::clone(&decoded),
            };
            let hub = ImageHub::new(Box::new(backend), &cx, scale, Device::Mac);
            let screen: HubSlot = Rc::new(RefCell::new(None));
            screen.attach(Rc::clone(&hub));
            let image = ImageRef {
                address: case.address.to_owned(),
                kind: ImageKind::Poster,
                wanted_width: case.points.0 as u32,
                wanted_height: case.points.1 as u32,
            };
            let (w, h) = case.points;
            let mut ready = false;
            for round in 0..3 {
                screen.begin_build();
                let slot = hub.slot(Some(&image), w, h, Priority::Visible);
                screen.finish(&mut swiftly_render::DrawList::new(100.0, 100.0, 1.0));
                ready = matches!(slot, RemoteSlot::Ready { .. });
                if ready {
                    break;
                }
                hub.settle(1000.0 * f64::from(round + 1));
            }
            assert!(ready, "{} at {scale}x never became ready", case.name);
            let (_, dw, dh) = decoded.borrow().last().cloned().expect("a decoded picture");
            // The picture covers the slot (`.fill`): the scale that fits the slot's device size into it, cut to its aspect.
            let (tw, th) = ((w * scale).round(), (h * scale).round());
            let cover = (tw / dw as f32).max(th / dh as f32);
            // A picture the server holds only smaller than the slot (the original) cannot be better.
            let id = case.address.split('/').nth(4).unwrap_or("x");
            let orig = original(id);
            let at_original = (dw, dh) == orig;
            if cover > 1.02 && !at_original {
                worst.push(format!(
                    "{} at {scale}x: drawn {tw}x{th} px, decoded {dw}x{dh} (stretched {cover:.2}x)",
                    case.name
                ));
            }
        }
    }
    assert!(worst.is_empty(), "stretched slots:\n{}", worst.join("\n"));
}

#[test]
fn the_app_asks_for_the_posters_the_mac_asks_for() {
    // The Mac's Home rails ask 600 high posters (its grid 500) and 1000 wide landscape pictures; the core's own default
    // (360 / 640) is a phone's and showed soft posters on a large window.
    swiftly_desktop::live::apply_tile_image_sizes();
    let (poster, backdrop) = swiftly_vm::tile_image_sizes();
    assert!(poster >= 600, "posters are asked {poster} high");
    assert!(
        backdrop >= 1000,
        "landscape pictures are asked {backdrop} wide"
    );
    swiftly_vm::set_tile_image_sizes(0, 0);
}

/// The mood colour of a page comes from the picture the page drew. The slot asks for a larger address than the core
/// names (`sized_for_device`), so the tones must be read under the drawn address: before, `ImageHub::tones` looked up the
/// core's own address, found nothing and every title page ran without its backdrop colour.
#[test]
fn the_tones_of_a_drawn_picture_are_found_by_the_cores_address() {
    let cx = Cx::deterministic().with_image_page(4096);
    let decoded = Rc::new(RefCell::new(Vec::new()));
    let backend = Noting {
        inner: ImageLoader::new(Arc::new(Resizing), None, Device::Mac),
        decoded,
    };
    let hub = ImageHub::new(Box::new(backend), &cx, 2.0, Device::Mac);
    let screen: HubSlot = Rc::new(RefCell::new(None));
    screen.attach(Rc::clone(&hub));
    let image = ImageRef {
        address: "http://h/Items/back1/Images/Backdrop?tag=t&maxWidth=1200&quality=90".to_owned(),
        kind: ImageKind::Poster,
        wanted_width: 1451,
        wanted_height: 454,
    };
    assert!(hub.tones(&image).is_none(), "nothing is loaded yet");
    let mut ready = false;
    for round in 0..3 {
        screen.begin_build();
        let slot = hub.slot(Some(&image), 1451.0, 454.0, Priority::Visible);
        screen.finish(&mut swiftly_render::DrawList::new(100.0, 100.0, 1.0));
        ready = matches!(slot, RemoteSlot::Ready { .. });
        if ready {
            break;
        }
        hub.settle(1000.0 * f64::from(round + 1));
    }
    assert!(ready, "the backdrop never became ready");
    assert!(
        hub.tones(&image).is_some(),
        "tones of the drawn backdrop are missing"
    );
}

/// A big window builds more poster tiles in one run than a region of 90 pictures held: every tile of that run is
/// protected from eviction, so the rest logged "no room in the page" and stayed grey. All of them must be placed.
#[test]
fn a_4k_window_of_posters_is_placed_in_full() {
    let cx = Cx::deterministic().with_image_page(4096);
    let decoded = Rc::new(RefCell::new(Vec::new()));
    let backend = Noting {
        inner: ImageLoader::new(Arc::new(Resizing), None, Device::Mac),
        decoded,
    };
    let hub = ImageHub::new(Box::new(backend), &cx, 1.5, Device::Mac);
    let screen: HubSlot = Rc::new(RefCell::new(None));
    screen.attach(Rc::clone(&hub));
    let images: Vec<ImageRef> = (0..120)
        .map(|i| ImageRef {
            address: format!(
                "http://h/Items/m{i}/Images/Primary?tag=p{i}&maxHeight=600&quality=90"
            ),
            kind: ImageKind::Poster,
            wanted_width: 150,
            wanted_height: 225,
        })
        .collect();
    let mut ready = 0;
    for round in 0..4 {
        screen.begin_build();
        ready = images
            .iter()
            .filter(|img| {
                matches!(
                    hub.slot(Some(img), 150.0, 225.0, Priority::Visible),
                    RemoteSlot::Ready { .. }
                )
            })
            .count();
        screen.finish(&mut swiftly_render::DrawList::new(100.0, 100.0, 1.0));
        if ready == images.len() {
            break;
        }
        hub.settle(1000.0 * f64::from(round + 1));
    }
    assert_eq!(
        ready,
        images.len(),
        "every visible poster gets room ({} placed)",
        hub.placed()
    );
}

/// A server on 127.0.0.1 that writes down the head of every request and answers with `answer`.
#[allow(clippy::expect_used)] // a test helper outside a #[test] function
fn listening(answer: Vec<u8>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(mut socket) = socket else { return };
            let mut head = Vec::new();
            let mut part = [0_u8; 4096];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut part) {
                    Ok(n) if n > 0 => head.extend_from_slice(&part[..n]),
                    _ => break,
                }
            }
            let head = String::from_utf8_lossy(&head).to_lowercase();
            log.lock().expect("log").push(head);
            let _ = socket.write_all(&answer);
        }
    });
    (port, seen)
}

/// Over the real network code: the own server gets the account's own headers with a picture, the other origin it
/// redirects to does not.
#[test]
fn a_redirected_picture_leaves_the_own_headers_behind() {
    let picture = swiftly_images::fixture::png("a", 32, 48);
    let mut answer = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        picture.len()
    )
    .into_bytes();
    answer.extend(picture);
    let (target, at_target) = listening(answer);
    let (own, at_own) = listening(
        format!(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{target}/moved\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into_bytes(),
    );
    let base = Url::parse(&format!("http://127.0.0.1:{own}")).expect("address");
    OwnHeaders::set_down(&[OwnHeader::new("X-Gate", "made-up-value")], &base);
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let net = AppTransport::Real(
        ReqwestTransport::new().expect("transport"),
        runtime.handle().clone(),
    );
    let loader = ImageLoader::new(Arc::new(net), None, Device::Mac);
    let url = base.join("/Items/a/Images/Primary?tag=t").expect("address");
    loader.request(&url, 400, Priority::Visible);
    loader.settle();
    loader.poll();
    OwnHeaders::set_down(&[], &base);

    assert!(matches!(loader.known(&url), Slot::Ready(_)));
    let (at_own, at_target) = (at_own.lock().expect("log"), at_target.lock().expect("log"));
    assert_eq!((at_own.len(), at_target.len()), (1, 1));
    assert!(at_target[0].starts_with("get /moved"));
    assert!(!at_target[0].contains("x-gate") && !at_target[0].contains("made-up-value"));
    assert!(
        at_own[0].contains("x-gate: made-up-value"),
        "the own server"
    );
}

/// What a server that moved to https got: whether over TLS, and the head of the request.
type Asked = Arc<Mutex<Vec<(bool, String)>>>;

/// Answers one connection for as long as it is open: over TLS with the picture, in plain with the way to `https`.
#[allow(clippy::expect_used)] // a test helper outside a #[test] function
fn answers(mut socket: TcpStream, tls: Arc<rustls::ServerConfig>, https: u16, asked: &Asked) {
    fn talk(
        stream: &mut (impl std::io::Read + std::io::Write),
        secure: bool,
        https: u16,
        asked: &Asked,
    ) {
        loop {
            let mut head = Vec::new();
            let mut byte = [0_u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => return,
                }
            }
            let head = String::from_utf8_lossy(&head).to_lowercase();
            let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
            asked.lock().expect("log").push((secure, head));
            let (first, body) = if secure {
                let body = swiftly_images::fixture::png("a", 32, 48);
                ("200 OK\r\nContent-Type: image/png".to_owned(), body)
            } else {
                let to = format!("https://127.0.0.1:{https}{path}");
                (format!("302 Found\r\nLocation: {to}"), Vec::new())
            };
            // The connection stays open, so a client could take it for the next request.
            let mut answer =
                format!("HTTP/1.1 {first}\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
            answer.extend(body);
            if stream.write_all(&answer).is_err() || stream.flush().is_err() {
                return;
            }
        }
    }
    let mut first = [0_u8; 1];
    if socket.peek(&mut first).is_ok_and(|n| n == 1) && first[0] == 0x16 {
        let session = rustls::ServerConnection::new(tls).expect("session");
        talk(
            &mut rustls::StreamOwned::new(session, socket),
            true,
            https,
            asked,
        );
    } else {
        talk(&mut socket, false, https, asked);
    }
}

/// The account keeps the http address of a server that sends everything on to https, on the same port or on another one: the
/// pictures come, also the next one while the plain connection is still open, and the own headers go along.
#[test]
fn pictures_come_from_a_server_that_moved_to_https() {
    let key = rcgen::KeyPair::generate().expect("key");
    let certificate = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()])
        .expect("names")
        .self_signed(&key)
        .expect("certificate");
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![certificate.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .expect("server config");
    let config = Arc::new(config);
    let trusted = TlsOptions {
        extra_roots: vec![certificate.pem().into_bytes()],
        ..TlsOptions::default()
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    for one_port in [true, false] {
        let asked = Asked::default();
        let open = |https: Option<u16>| {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            let port = listener.local_addr().expect("address").port();
            let (config, asked) = (Arc::clone(&config), Arc::clone(&asked));
            std::thread::spawn(move || {
                for socket in listener.incoming().flatten() {
                    let (config, asked) = (Arc::clone(&config), Arc::clone(&asked));
                    std::thread::spawn(move || {
                        answers(socket, config, https.unwrap_or(port), &asked);
                    });
                }
            });
            port
        };
        let https = (!one_port).then(|| open(None));
        let kept = open(https);
        let base = Url::parse(&format!("http://127.0.0.1:{kept}")).expect("address");
        OwnHeaders::set_down(&[OwnHeader::new("X-Gate", "made-up-value")], &base);
        let net = AppTransport::Real(
            ReqwestTransport::with_tls(TransportConfig::default(), &trusted).expect("transport"),
            runtime.handle().clone(),
        );
        let pictures = SavedPictures {
            net: Arc::new(net),
            dir: std::env::temp_dir(),
        };
        let loader = ImageLoader::new(Arc::new(pictures), None, Device::Mac);
        for id in ["a", "b"] {
            let path = format!("/items/{id}/images/primary?tag=t");
            let url = base.join(&path).expect("address");
            loader.request(&url, 400, Priority::Visible);
            loader.settle();
            loader.poll();
            assert!(
                matches!(loader.known(&url), Slot::Ready(_)),
                "{id}, one port: {one_port}"
            );
        }
        OwnHeaders::set_down(&[], &base);
        let asked = asked.lock().expect("log");
        let ways: Vec<bool> = asked.iter().map(|(secure, _)| *secure).collect();
        assert_eq!(ways, [false, true, false, true], "one port: {one_port}");
        assert!(
            asked
                .iter()
                .all(|(_, head)| head.contains("x-gate: made-up-value"))
        );
    }
}
