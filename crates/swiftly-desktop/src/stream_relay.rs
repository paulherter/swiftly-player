//! The relay in front of the player engine for servers behind a gateway (Cloudflare Access, Authelia ...), which only let
//! requests with the user's own headers through.
//!
//! The engine is never given the headers, so they stay with the app's redirect rule and out of the engine's log. It
//! opens `http://127.0.0.1:<port>/<mark>/...`; the relay fetches the same address from the server with the app's own
//! transport (headers, redirect rule, certificates, proxy) and passes status, seek fields and body on.
//!
//! - Only for a server with own headers; every other address goes to the engine as it is.
//! - Only on 127.0.0.1, on a free port, and only while the engine lives. The first path segment is a random mark of 128
//!   bits; without it the answer is 404.
//! - One thread per connection, and its writes block: a paused player reads nothing, so nothing more is fetched.
//!
//! The rules (marks, passed fields, playlists) are `swiftly_playback::stream_forwarder`, shared with the other systems.

use std::sync::Arc;

use swiftly_net::TlsOptions;
use swiftly_playback::engine::PlaybackEngine;

/// `engine` behind a relay of its own, which uses the certificates and the proxy in `tls`.
#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
pub fn in_front_of(engine: Arc<dyn PlaybackEngine>, tls: &TlsOptions) -> Arc<dyn PlaybackEngine> {
    Arc::new(real::Relayed::new(engine, tls))
}

/// The mobile shells bring a relay of their own.
#[cfg(any(target_os = "android", target_os = "ios", target_os = "tvos"))]
pub fn in_front_of(engine: Arc<dyn PlaybackEngine>, _tls: &TlsOptions) -> Arc<dyn PlaybackEngine> {
    engine
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
mod real {
    use std::collections::BTreeMap;
    use std::future::Future;
    use std::io::{self, Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use futures_util::StreamExt as _;
    use swiftly_jellyfin::OwnHeaders;
    use swiftly_net::{
        HttpRequest, HttpStream, HttpTransport, Method, ReqwestTransport, TlsOptions,
        TransportConfig, Url,
    };
    use swiftly_playback::decoder_choice::AudioOutputMode;
    use swiftly_playback::engine::{
        EngineLoad, PictureMode, PipCmd, PlaybackEngine, Rect, SubtitleRoute, SubtitleTextStyle,
    };
    use swiftly_playback::stream_forwarder as rules;

    /// A server that says nothing for this many seconds counts as gone.
    const SILENCE: u32 = 60;
    /// So many at once; a player has a handful.
    const CONNECTIONS: usize = 32;
    /// How long the player may take for its request.
    const ASKING: Duration = Duration::from_secs(30);
    /// The whole time one answer may take: a paused film stays open for hours.
    const WHOLE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

    /// The engine and its relay. The relay ends with it.
    pub(super) struct Relayed {
        engine: Arc<dyn PlaybackEngine>,
        relay: Relay,
    }

    impl Relayed {
        pub(super) fn new(engine: Arc<dyn PlaybackEngine>, tls: &TlsOptions) -> Self {
            Self {
                engine,
                relay: Relay {
                    tls: tls.clone(),
                    running: Mutex::new(None),
                },
            }
        }
    }

    impl PlaybackEngine for Relayed {
        fn load(&self, mut request: EngineLoad) {
            request.url = self.relay.address(&request.url);
            for file in &mut request.external_subtitles {
                file.url = self.relay.address(&file.url);
            }
            self.engine.load(request);
        }
        fn live_edge(&self) {
            self.engine.live_edge();
        }
        fn play(&self) {
            self.engine.play();
        }
        fn pause(&self) {
            self.engine.pause();
        }
        fn seek(&self, seconds: f64) {
            self.engine.seek(seconds);
        }
        fn set_rate(&self, tempo: f32) {
            self.engine.set_rate(tempo);
        }
        fn set_volume(&self, percent: u8) {
            self.engine.set_volume(percent);
        }
        fn set_audio_delay(&self, milliseconds: i32) {
            self.engine.set_audio_delay(milliseconds);
        }
        fn set_subtitle_delay(&self, milliseconds: i32) {
            self.engine.set_subtitle_delay(milliseconds);
        }
        fn set_subtitle_style(&self, style: &SubtitleTextStyle) {
            self.engine.set_subtitle_style(style);
        }
        fn select_audio(&self, server_index: i32) -> bool {
            self.engine.select_audio(server_index)
        }
        fn select_subtitle(&self, server_index: i32) -> SubtitleRoute {
            self.engine.select_subtitle(server_index)
        }
        fn set_fill(&self, on: bool) {
            self.engine.set_fill(on);
        }
        fn set_picture(&self, mode: PictureMode) {
            self.engine.set_picture(mode);
        }
        fn place(&self, rect: Rect) {
            self.engine.place(rect);
        }
        fn stop(&self, reset_display: bool) {
            self.engine.stop(reset_display);
        }
        fn pip(&self, command: PipCmd) {
            self.engine.pip(command);
        }
        fn set_audio_output(&self, mode: &AudioOutputMode) {
            self.engine.set_audio_output(mode);
        }
    }

    /// Starts with the first address that needs it.
    struct Relay {
        tls: TlsOptions,
        running: Mutex<Option<Arc<Service>>>,
    }

    impl Relay {
        /// The address the engine opens for `url`.
        fn address(&self, url: &str) -> String {
            let Some(parsed) = guarded(url) else {
                return url.to_owned();
            };
            let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            if running.is_none() {
                match Service::start(&self.tls) {
                    Ok(service) => *running = Some(service),
                    Err(e) => eprintln!("stream relay: cannot start: {e}"),
                }
            }
            running
                .as_ref()
                .map_or_else(|| url.to_owned(), |s| s.address_for(&parsed))
        }
    }

    impl Drop for Relay {
        fn drop(&mut self) {
            let running = self
                .running
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(service) = running.take() {
                service.ended.store(true, Ordering::SeqCst);
                // Wakes the listener, which then sees the end.
                let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, service.port));
            }
        }
    }

    /// `url` when it belongs to a server with own headers.
    fn guarded(url: &str) -> Option<Url> {
        Url::parse(url)
            .ok()
            .filter(|u| !OwnHeaders::of(u).is_empty())
    }

    struct Service {
        port: u16,
        table: Mutex<rules::ForwardTable>,
        net: ReqwestTransport,
        /// Of its own: the connections of the transport live on the runtime that opened them.
        rt: Option<tokio::runtime::Runtime>,
        ended: AtomicBool,
    }

    impl Drop for Service {
        fn drop(&mut self) {
            if let Some(rt) = self.rt.take() {
                rt.shutdown_background();
            }
        }
    }

    /// 128 random bits from the crypto library the app uses for TLS.
    fn mark() -> Option<String> {
        let mut bytes = [0u8; 16];
        rustls::crypto::aws_lc_rs::default_provider()
            .secure_random
            .fill(&mut bytes)
            .ok()?;
        Some(rules::mark_from_bytes(bytes))
    }

    impl Service {
        fn start(tls: &TlsOptions) -> io::Result<Arc<Self>> {
            let config = TransportConfig {
                connect_timeout: Duration::from_secs(15),
                cookies: false,
                ..TransportConfig::default()
            };
            let net = ReqwestTransport::with_tls(config, tls)
                .map_err(|_| io::Error::other("no transport"))?;
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("stream-relay-net")
                .enable_all()
                .build()?;
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            let service = Arc::new(Self {
                port: listener.local_addr()?.port(),
                table: Mutex::default(),
                net,
                rt: Some(rt),
                ended: AtomicBool::new(false),
            });
            let me = Arc::clone(&service);
            std::thread::Builder::new()
                .name("stream-relay".into())
                .spawn(move || me.listen(&listener))?;
            Ok(service)
        }

        fn listen(self: Arc<Self>, listener: &TcpListener) {
            for player in listener.incoming() {
                if self.ended.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(player) = player else {
                    // Out of file handles or the like: not in a busy loop.
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                // Every connection holds the service, and so do this thread and the relay.
                if Arc::strong_count(&self) >= CONNECTIONS + 2 {
                    continue;
                }
                let me = Arc::clone(&self);
                let _ = std::thread::Builder::new()
                    .name("stream-relay-one".into())
                    .spawn(move || {
                        // An error here is a player that went away.
                        let _ = me.serve(player);
                    });
            }
        }

        /// The relay's address for `url`, or `url` itself when its server has no own headers.
        fn address_for(&self, url: &Url) -> String {
            let mine = !OwnHeaders::of(url).is_empty();
            let Some(mark) = mark() else {
                return url.to_string();
            };
            self.table
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .address_for(url, self.port, mine, || mark)
                .to_string()
        }

        /// Waits for `answer`; `None` when the server stays silent or the player is gone.
        fn wait<F: Future>(&self, answer: F) -> Option<F::Output> {
            self.rt.as_ref()?.block_on(async {
                let mut answer = std::pin::pin!(answer);
                for _ in 0..SILENCE {
                    if self.ended.load(Ordering::SeqCst) {
                        return None;
                    }
                    let second = Duration::from_secs(1);
                    if let Ok(got) = tokio::time::timeout(second, &mut answer).await {
                        return Some(got);
                    }
                }
                None
            })
        }

        /// One request of the player.
        fn serve(&self, mut player: TcpStream) -> io::Result<()> {
            player.set_read_timeout(Some(ASKING))?;
            let Some(petition) = read_head(&mut player)? else {
                return Ok(());
            };
            let empty = |status| rules::response_head(status, &BTreeMap::new(), Some(0));
            if !rules::method_allowed(&petition.procedure) {
                return player.write_all(&empty(405));
            }
            let target = self
                .table
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .target_for(&petition.target);
            let Some((url, _)) = target else {
                return player.write_all(&empty(404));
            };
            let named_list = is_list_name(&url);
            let mut answer =
                match self.wait(self.net.send_stream(request(&url, &petition, named_list))) {
                    Some(Ok(answer)) => answer,
                    failed => {
                        // Never the address: its query holds the sign-in.
                        let why = failed.and_then(Result::err);
                        eprintln!("stream relay: no answer from the server: {why:?}");
                        return player.write_all(&empty(502));
                    }
                };
            let mut fields = rules::passed_fields(|n| answer.header(n).map(str::to_owned));
            if petition.procedure == "HEAD" {
                return player.write_all(&rules::response_head(answer.status, &fields, None));
            }
            let from = answer.url.clone().unwrap_or_else(|| url.clone());
            let list = (200..300).contains(&answer.status)
                && (named_list
                    || is_list_name(&from)
                    || fields
                        .get("Content-Type")
                        .is_some_and(|t| t.to_ascii_lowercase().contains("mpegurl")));
            if !list {
                player.write_all(&rules::response_head(answer.status, &fields, None))?;
                return self.pass_on(&mut answer, &mut player);
            }
            let Some(text) = self.whole_list(&mut answer) else {
                return player.write_all(&empty(502));
            };
            let text = self.rewritten(&text, &url, &from);
            // Another length than the server's, and always the whole of it.
            for name in ["Content-Length", "Content-Range", "Accept-Ranges", "ETag"] {
                fields.remove(name);
            }
            player.write_all(&rules::response_head(200, &fields, Some(text.len() as u64)))?;
            player.write_all(text.as_bytes())
        }

        /// The body, piece by piece. The write waits for the player, and nothing is read meanwhile.
        fn pass_on(&self, answer: &mut HttpStream, player: &mut TcpStream) -> io::Result<()> {
            while let Some(Some(Ok(piece))) = self.wait(answer.body.next()) {
                player.write_all(&piece)?;
            }
            player.flush()
        }

        fn whole_list(&self, answer: &mut HttpStream) -> Option<String> {
            let mut all = Vec::new();
            loop {
                match self.wait(answer.body.next())? {
                    None => return Some(String::from_utf8_lossy(&all).into_owned()),
                    Some(piece) => all.extend_from_slice(&piece.ok()?),
                }
                if all.len() as u64 > rules::LISTS_LIMIT {
                    return None;
                }
            }
        }

        /// The playlist with every address leading to its piece, seen from where the list lies: `url` was asked for, `from`
        /// answered. If the own server went from http to https in between, what the list names there is asked for at the
        /// http address the headers belong to; the server sends it on again, and the transport decides again whether the
        /// headers may go along.
        fn rewritten(&self, text: &str, url: &Url, from: &Url) -> String {
            let moved_up = url.scheme() == "http"
                && from.scheme() == "https"
                && url.host_str() == from.host_str();
            rules::list_map(text, &mut |a| {
                let Ok(piece) = from.join(a) else {
                    return a.to_owned();
                };
                if !matches!(piece.scheme(), "http" | "https") {
                    return a.to_owned();
                }
                if moved_up && piece.origin() == from.origin() && OwnHeaders::of(&piece).is_empty()
                {
                    let mut known = url.clone();
                    known.set_path(piece.path());
                    known.set_query(piece.query());
                    // Outside the folder of the headers there is no reason to leave https.
                    if !OwnHeaders::of(&known).is_empty() {
                        return self.address_for(&known);
                    }
                }
                self.address_for(&piece)
            })
        }
    }

    fn is_list_name(url: &Url) -> bool {
        url.path().to_ascii_lowercase().ends_with(".m3u8")
    }

    /// The request to the server. A playlist is always asked for as a whole: it is rewritten.
    fn request(url: &Url, petition: &rules::RequestHeader, list: bool) -> HttpRequest {
        let own: Vec<(String, String)> = OwnHeaders::of(url)
            .into_iter()
            .map(|h| (h.name, h.value))
            .collect();
        let mut request = HttpRequest::new(Method::Get, url.clone());
        for (name, value) in rules::inject_headers(&own, petition) {
            if !(list && matches!(name.as_str(), "Range" | "If-Range")) {
                request.set_header(&name, &value);
            }
        }
        request.timeout = Some(WHOLE);
        request
    }

    /// The head of the player's request; `None` when it is none.
    fn read_head(player: &mut TcpStream) -> io::Result<Option<rules::RequestHeader>> {
        let mut head = Vec::new();
        let mut piece = [0u8; 4096];
        while rules::find_head_end(&head).is_none() {
            let n = player.read(&mut piece)?;
            if n == 0 || head.len() > rules::HEAD_LIMIT {
                return Ok(None);
            }
            head.extend_from_slice(&piece[..n]);
        }
        Ok(rules::RequestHeader::parse(&String::from_utf8_lossy(&head)))
    }
}
