//! The relay in front of the player engine for servers behind a gateway (Cloudflare Access, Authelia ...), which only let
//! requests with the user's own headers through.
//!
//! The engine is never given the headers, so they stay with the app's redirect rule and out of the engine's log. It
//! opens `http://127.0.0.1:<port>/<mark>/...`; the relay fetches the same address from the server with the app's own
//! transport (headers, redirect rule, certificates, proxy) and passes status, seek fields and body on.
//!
//! - Only for a server with own headers; every other address goes to the engine as it is. Behind a switch that is off
//!   ([`relays_sign_ins`]) also for an address that carries a sign-in: then a redirect the engine would follow by itself is
//!   followed by the app's rule, for converted and live streams too, which [`crate::stream_way`] does not ask for.
//! - Only on 127.0.0.1, on a free port, and only until the engine is stopped or gone: then the port and every connection
//!   close. The first path segment is a random mark of 128 bits, good for the title that is open; without it the answer is
//!   404.
//! - What another server had a hand in stays apart: a playlist that came over one leads nothing back through the relay, and
//!   an address elsewhere never holds the sign-in, whoever names it.
//! - An answer without a length goes on in chunks, so that the player can tell its end from a break.
//! - One thread per connection, and its writes block: a paused player reads nothing, so nothing more is fetched.
//!
//! The rules (marks, passed fields, playlists) are `swiftly_playback::stream_forwarder`, shared with the other systems.

use std::sync::Arc;

use swiftly_net::TlsOptions;
use swiftly_playback::engine::PlaybackEngine;

/// Whether an address that carries a sign-in goes through the relay, too. **Off until it is measured** (4K, seeking, Live TV,
/// a long pause); `SWIFTLY_RELAY_SIGN_IN=1` turns it on for that.
#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
pub(crate) fn relays_sign_ins() -> bool {
    std::env::var_os("SWIFTLY_RELAY_SIGN_IN").is_some_and(|v| v == "1")
}

/// The mobile shells have no relay of this kind.
#[cfg(any(target_os = "android", target_os = "ios", target_os = "tvos"))]
pub(crate) fn relays_sign_ins() -> bool {
    false
}

/// `engine` behind a relay of its own, which uses the certificates and the proxy in `tls`.
#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
pub fn in_front_of(engine: Arc<dyn PlaybackEngine>, tls: &TlsOptions) -> Arc<dyn PlaybackEngine> {
    in_front_of_with(engine, tls, relays_sign_ins())
}

/// [`in_front_of`] with the switch given: `sign_ins` as in [`relays_sign_ins`].
#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
pub fn in_front_of_with(
    engine: Arc<dyn PlaybackEngine>,
    tls: &TlsOptions,
    sign_ins: bool,
) -> Arc<dyn PlaybackEngine> {
    Arc::new(real::Relayed::new(engine, tls, sign_ins))
}

/// The mobile shells bring a relay of their own.
#[cfg(any(target_os = "android", target_os = "ios", target_os = "tvos"))]
pub fn in_front_of(engine: Arc<dyn PlaybackEngine>, _tls: &TlsOptions) -> Arc<dyn PlaybackEngine> {
    engine
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
mod real {
    use std::collections::{BTreeMap, VecDeque};
    use std::future::Future;
    use std::io::{self, Read, Write};
    use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
    use std::time::Duration;

    use futures_util::{StreamExt as _, stream};
    use swiftly_jellyfin::OwnHeaders;
    use swiftly_net::{
        HttpRequest, HttpStream, HttpTransport, Method, ReqwestTransport, TlsOptions,
        TransportConfig, Url, carries_sign_in, same_server, without_sign_in,
    };
    use swiftly_playback::decoder_choice::AudioOutputMode;
    use swiftly_playback::engine::{
        EngineLoad, PictureMode, PipCmd, PlaybackEngine, Rect, SubtitleRoute, SubtitleTextStyle,
    };
    use swiftly_playback::stream_forwarder as rules;

    /// A server that says nothing for this many seconds counts as gone.
    const SILENCE: u32 = 60;
    /// So many may be open without having named the mark; the player does that at once. Beyond it the oldest of them closes, so
    /// a stranger that says nothing never keeps the player out. With the mark a connection is the player's: those are not
    /// counted, else many subtitles from a slow server would hold up the picture or a jump.
    const STRANGERS: usize = 32;
    /// How long the player may take for its request.
    const ASKING: Duration = Duration::from_secs(30);
    /// The whole time one answer may take: a paused film stays open for hours.
    const WHOLE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

    fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The engine and its relay. The relay ends with it.
    pub(super) struct Relayed {
        engine: Arc<dyn PlaybackEngine>,
        relay: Relay,
    }

    impl Relayed {
        pub(super) fn new(
            engine: Arc<dyn PlaybackEngine>,
            tls: &TlsOptions,
            sign_ins: bool,
        ) -> Self {
            Self {
                engine,
                relay: Relay {
                    tls: tls.clone(),
                    sign_ins,
                    running: Mutex::new(None),
                },
            }
        }
    }

    impl PlaybackEngine for Relayed {
        fn load(&self, mut request: EngineLoad) {
            self.relay.forget();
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
            self.relay.end();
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
        /// Addresses that carry a sign-in go through it, too.
        sign_ins: bool,
        running: Mutex<Option<Arc<Service>>>,
    }

    impl Relay {
        /// The address the engine opens for `url`.
        fn address(&self, url: &str) -> String {
            let Some(parsed) = guarded(url, self.sign_ins) else {
                return url.to_owned();
            };
            let mut running = lock(&self.running);
            if running.is_none() {
                match Service::start(&self.tls, self.sign_ins) {
                    Ok(service) => *running = Some(service),
                    Err(e) => eprintln!("stream relay: cannot start: {e}"),
                }
            }
            running
                .as_ref()
                .map_or_else(|| url.to_owned(), |s| s.marked(&parsed, true))
        }

        /// Another title comes: the addresses of the one before lead nowhere any more.
        fn forget(&self) {
            if let Some(service) = &*lock(&self.running) {
                *lock(&service.table) = rules::ForwardTable::new();
            }
        }

        /// The port and every connection close; the next address starts anew.
        fn end(&self) {
            let Some(service) = lock(&self.running).take() else {
                return;
            };
            service.ended.store(true, Ordering::SeqCst);
            // Also one that waits for a paused player.
            for player in lock(&service.players).drain(..) {
                if let Some(player) = player.upgrade() {
                    let _ = player.shutdown(Shutdown::Both);
                }
            }
            // Wakes the listener, which then sees the end.
            let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, service.port));
        }
    }

    impl Drop for Relay {
        fn drop(&mut self) {
            self.end();
        }
    }

    /// `url` when it belongs to a server with own headers, and with `sign_ins` also when it carries a sign-in.
    fn guarded(url: &str, sign_ins: bool) -> Option<Url> {
        Url::parse(url)
            .ok()
            .filter(|u| !OwnHeaders::of(u).is_empty() || (sign_ins && carries_sign_in(u)))
    }

    struct Service {
        port: u16,
        table: Mutex<rules::ForwardTable>,
        net: ReqwestTransport,
        sign_ins: bool,
        /// Of its own: the connections of the transport live on the runtime that opened them.
        rt: Option<tokio::runtime::Runtime>,
        /// The open connections, to close them at the end.
        players: Mutex<Vec<Weak<TcpStream>>>,
        /// Those among them that have not named the mark yet, the oldest first.
        strangers: Mutex<VecDeque<Weak<TcpStream>>>,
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
        fn start(tls: &TlsOptions, sign_ins: bool) -> io::Result<Arc<Self>> {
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
                sign_ins,
                rt: Some(rt),
                players: Mutex::default(),
                strangers: Mutex::default(),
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
                // The head and the first bytes are small: they do not wait for each other.
                let _ = player.set_nodelay(true);
                let player = Arc::new(player);
                {
                    let mut players = lock(&self.players);
                    // The end closes what is in the list, so nothing joins it afterwards.
                    if self.ended.load(Ordering::SeqCst) {
                        return;
                    }
                    players.retain(|p| p.strong_count() > 0);
                    players.push(Arc::downgrade(&player));
                }
                {
                    let mut strangers = lock(&self.strangers);
                    strangers.retain(|p| p.strong_count() > 0);
                    strangers.push_back(Arc::downgrade(&player));
                    if strangers.len() > STRANGERS
                        && let Some(oldest) = strangers.pop_front().and_then(|p| p.upgrade())
                    {
                        let _ = oldest.shutdown(Shutdown::Both);
                    }
                }
                let me = Arc::clone(&self);
                let _ = std::thread::Builder::new()
                    .name("stream-relay-one".into())
                    .spawn(move || {
                        // An error here is a player that went away.
                        let _ = me.serve(&player);
                    });
            }
        }

        /// The relay's address for `url` when it is `mine` to fetch, else `url` itself.
        fn marked(&self, url: &Url, mine: bool) -> String {
            let Some(mark) = mark() else {
                return url.to_string();
            };
            lock(&self.table)
                .address_for(url, self.port, mine, || mark)
                .to_string()
        }

        /// Waits for `answer`; `None` when the server stays silent or `player` is gone. Dropped, the request ends.
        fn wait<F: Future>(&self, player: &TcpStream, answer: F) -> Option<F::Output> {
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
                    if is_gone(player) {
                        return None;
                    }
                }
                None
            })
        }

        /// One request of the player.
        fn serve(&self, mut player: &TcpStream) -> io::Result<()> {
            player.set_read_timeout(Some(ASKING))?;
            let Some(petition) = read_head(&mut player)? else {
                return Ok(());
            };
            let empty = |status| rules::response_head(status, &BTreeMap::new(), Some(0));
            if !rules::method_allowed(&petition.procedure) {
                return player.write_all(&empty(405));
            }
            let target = lock(&self.table).target_for(&petition.target);
            let Some((url, _)) = target else {
                return player.write_all(&empty(404));
            };
            lock(&self.strangers).retain(|p| !std::ptr::eq(p.as_ptr(), player));
            let named_list = is_list_name(&url);
            let sent = request(&url, &petition, named_list);
            let mut answer = match self.wait(player, self.net.send_stream(sent.clone())) {
                Some(Ok(answer)) => answer,
                failed => {
                    // Never the address: its query holds the sign-in.
                    let why = failed.and_then(Result::err);
                    eprintln!("stream relay: no answer from the server: {why:?}");
                    return player.write_all(&empty(502));
                }
            };
            let mut fields = rules::passed_fields(|n| answer.header(n).map(str::to_owned));
            let from = answer.url.clone().unwrap_or_else(|| url.clone());
            let mut list = (200..300).contains(&answer.status)
                && (named_list
                    || is_list_name(&from)
                    || fields
                        .get("Content-Type")
                        .is_some_and(|t| t.to_ascii_lowercase().contains("mpegurl")));
            // The player knows a playlist by its beginning, so that counts here, too.
            if !list
                && matches!(answer.status, 200 | 206)
                && rules::type_is_open(fields.get("Content-Type").map(String::as_str))
            {
                match self.starts_list(player, &mut answer) {
                    Some(found) => list = found,
                    None => return player.write_all(&empty(502)),
                }
            }
            // Of a playlist only the whole can be rewritten.
            let part = answer.status == 206 && rules::is_part(answer.header("Content-Range"));
            if list {
                // Another length than the server's, and always the whole of it.
                for name in ["Content-Length", "Content-Range", "Accept-Ranges", "ETag"] {
                    fields.remove(name);
                }
            }
            if petition.procedure == "HEAD" {
                let status = if list { 200 } else { answer.status };
                return player.write_all(&rules::response_head(status, &fields, None));
            }
            if !list {
                let chunks = !fields.contains_key("Content-Length") && answer.status != 204;
                if chunks {
                    fields.insert("Transfer-Encoding".to_owned(), "chunked".to_owned());
                }
                player.write_all(&rules::response_head(answer.status, &fields, None))?;
                return self.pass_on(&mut answer, player, chunks);
            }
            let text = (!part).then(|| self.whole_list(player, &mut answer));
            let Some(text) = text.flatten() else {
                return player.write_all(&empty(502));
            };
            let text = self.rewritten(&text, &sent, &from, answer.elsewhere);
            player.write_all(&rules::response_head(200, &fields, Some(text.len() as u64)))?;
            player.write_all(text.as_bytes())
        }

        /// The body, piece by piece. The write waits for the player, and nothing is read meanwhile. In `chunks` only a body
        /// that is whole gets its end.
        fn pass_on(
            &self,
            answer: &mut HttpStream,
            mut player: &TcpStream,
            chunks: bool,
        ) -> io::Result<()> {
            loop {
                match self.wait(player, answer.body.next()) {
                    // An empty chunk would be the end.
                    Some(Some(Ok(piece))) if piece.is_empty() => {}
                    Some(Some(Ok(piece))) if chunks => {
                        player.write_all(format!("{:x}\r\n", piece.len()).as_bytes())?;
                        player.write_all(&piece)?;
                        player.write_all(b"\r\n")?;
                    }
                    Some(Some(Ok(piece))) => player.write_all(&piece)?,
                    Some(None) if chunks => return player.write_all(b"0\r\n\r\n"),
                    _ => return Ok(()),
                }
            }
        }

        /// Whether the body begins as a playlist does. Only its first piece is read for that as a rule, and it stays in the
        /// body; `None` as in [`Self::wait`].
        fn starts_list(&self, player: &TcpStream, answer: &mut HttpStream) -> Option<bool> {
            let (mut head, mut read) = (Vec::<u8>::new(), Vec::new());
            let found = loop {
                if let Some(found) = rules::starts_list(&head) {
                    break found;
                }
                match self.wait(player, answer.body.next())? {
                    Some(Ok(piece)) => {
                        head.extend(piece.iter().take(128));
                        read.push(Ok(piece));
                    }
                    Some(broken) => {
                        read.push(broken);
                        break false;
                    }
                    None => {
                        // An ended body is not asked again.
                        answer.body = Box::pin(stream::iter(read));
                        return Some(false);
                    }
                }
            };
            let rest = std::mem::replace(&mut answer.body, Box::pin(stream::empty()));
            answer.body = Box::pin(stream::iter(read).chain(rest));
            Some(found)
        }

        fn whole_list(&self, player: &TcpStream, answer: &mut HttpStream) -> Option<String> {
            let mut all = Vec::new();
            loop {
                match self.wait(player, answer.body.next())? {
                    None => return Some(String::from_utf8_lossy(&all).into_owned()),
                    Some(piece) => all.extend_from_slice(&piece.ok()?),
                }
                if all.len() as u64 > rules::LISTS_LIMIT {
                    return None;
                }
            }
        }

        /// The playlist with every address leading to its piece, seen from where the list lies: `sent` asked for it, `from`
        /// answered, over another server when `elsewhere`. That one could name anything in it, so nothing of such a list goes
        /// through the relay. An address at another server stays outside, too, and is left without the sign-in; over http that
        /// also is the own name behind https.
        ///
        /// If the own server went from http to https in between, what the list names there is asked for at the http address
        /// the headers belong to; the server sends it on again, and the transport decides again whether the headers may go
        /// along.
        fn rewritten(&self, text: &str, sent: &HttpRequest, from: &Url, elsewhere: bool) -> String {
            let url = &sent.url;
            let moved_up = url.scheme() == "http"
                && from.scheme() == "https"
                && url.host_str() == from.host_str();
            rules::list_map(text, &mut |a| {
                let Ok(mut piece) = from.join(a) else {
                    return a.to_owned();
                };
                if !matches!(piece.scheme(), "http" | "https") {
                    return a.to_owned();
                }
                let vouched = self.net.certificate_counts(&piece);
                let own = !elsewhere
                    && (same_server(url, &piece, vouched) || same_server(from, &piece, vouched));
                if !own {
                    // Also when there are own headers for that address, too: the player fetches it itself, with nothing.
                    without_sign_in(&mut piece, sent);
                    return piece.to_string();
                }
                if moved_up && piece.origin() == from.origin() && OwnHeaders::of(&piece).is_empty()
                {
                    let mut known = url.clone();
                    known.set_path(piece.path());
                    known.set_query(piece.query());
                    // Outside the folder of the headers there is no reason to leave https.
                    if !OwnHeaders::of(&known).is_empty() {
                        return self.marked(&known, true);
                    }
                }
                // Also a piece without a sign-in: a playlist below this one may name addresses that have one.
                self.marked(&piece, self.sign_ins || !OwnHeaders::of(&piece).is_empty())
            })
        }
    }

    /// Whether the player closed the connection. It has said everything, so there is nothing else to come from it.
    fn is_gone(player: &TcpStream) -> bool {
        if player.set_nonblocking(true).is_err() {
            return true;
        }
        let gone = match player.peek(&mut [0u8; 1]) {
            Ok(n) => n == 0,
            Err(e) => !matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ),
        };
        player.set_nonblocking(false).is_err() || gone
    }

    fn is_list_name(url: &Url) -> bool {
        url.path().to_ascii_lowercase().ends_with(".m3u8")
    }

    /// The request to the server. A playlist is always asked for as a whole: it is rewritten.
    fn request(url: &Url, petition: &rules::RequestHeader, list: bool) -> HttpRequest {
        let mut request = HttpRequest::new(Method::Get, url.clone());
        for (name, value) in rules::inject_headers(&[], petition) {
            request.set_header(&name, &value);
        }
        // Another server gets the player's value where one of them has the same name.
        OwnHeaders::apply(&mut request);
        if list {
            request.headers.retain(|(n, _)| {
                !n.eq_ignore_ascii_case("Range") && !n.eq_ignore_ascii_case("If-Range")
            });
        }
        request.timeout = Some(WHOLE);
        request
    }

    /// The head of the player's request; `None` when it is none.
    fn read_head(player: &mut impl Read) -> io::Result<Option<rules::RequestHeader>> {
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
