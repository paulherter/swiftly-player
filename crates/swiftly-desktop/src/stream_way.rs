//! Where the player's addresses lead, asked before the player opens them.
//!
//! The engine follows redirects itself, and the sign-in belongs to the own server only. So the app asks first,
//! with its own redirect rule ([`swiftly_net::ReqwestTransport::leads_to`]) and one byte: an address of the own server goes to
//! the engine as it is, one that leads to another server as the address there, without the sign-in. The other server is not
//! asked: its address may count once only.
//!
//! - Only an address that carries a sign-in, and only where asking starts nothing at the server ([`starts_nothing`]).
//! - The question runs beside the rest of the start. Until it is answered [`Led`] keeps what the player is told and hands it
//!   on in order; no command waits.
//! - No answer within [`LIMIT`]: the address is opened as it is.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use futures_util::future::{BoxFuture, FutureExt as _, Shared, join_all};
use swiftly_jellyfin::ServerKind;
use swiftly_net::Url;
use swiftly_playback::decoder_choice::AudioOutputMode;
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, PictureMode, PipCmd, PlaybackEngine, Rect, SubtitleRoute,
    SubtitleTextStyle,
};
use swiftly_playback::letterbox::LetterboxBars;

use crate::net::AppTransport;
use crate::player_screen::{LiveEngine, SharedPoll};

/// The longest the start waits for the answer.
const LIMIT: Duration = Duration::from_secs(10);
/// So long the subtitle files may answer after the film: a redirect is told as quickly as the film's own.
const FILES_AFTER: Duration = Duration::from_millis(500);
/// An answer asked for ahead is good for so long: the address elsewhere may be signed for a while only.
const FRESH: Duration = Duration::from_secs(30);

/// Whether a request for `url` that breaks off after its head leaves the server as it was: a file is read, not a converted
/// stream (which would start twice) and not a session or a tuner.
fn starts_nothing(url: &Url, kind: ServerKind) -> bool {
    let path = url.path().to_ascii_lowercase();
    if kind == ServerKind::Plex {
        return path.contains("/library/parts/") || path.contains("/library/streams/");
    }
    let has = |name: &str, value: Option<&str>| {
        url.query_pairs().any(|(n, v)| {
            n.eq_ignore_ascii_case(name) && value.is_none_or(|w| v.eq_ignore_ascii_case(w))
        })
    };
    let last = path.rsplit('/').next().unwrap_or_default();
    if !(path.contains("/videos/") || path.contains("/audio/")) {
        return false;
    }
    if last == "stream" || last.starts_with("stream.") {
        // The channel is open already; only Jellyfin is known to hand out the same stream again.
        return path.contains("/subtitles/")
            || (has("static", Some("true"))
                && (kind == ServerKind::Jellyfin || !has("livestreamid", None)));
    }
    // Jellyfin writes this list without starting the conversion; what the others do is not known.
    kind == ServerKind::Jellyfin && last == "master.m3u8"
}

/// Whether the film is its own file: its subtitle files are files, too. The ones of a converted film are drawn from it, which
/// Jellyfin does once for all who ask.
fn is_a_file(url: &Url) -> bool {
    !url.path().to_ascii_lowercase().ends_with(".m3u8")
}

/// The addresses elsewhere: of the film and of each subtitle file. `None`: opened as it is.
#[derive(Clone, Debug, Default)]
struct Found {
    film: Option<String>,
    files: Vec<Option<String>>,
}

impl Found {
    fn put_into(self, request: &mut EngineLoad) {
        if let Some(film) = self.film {
            request.url = film;
        }
        for (file, found) in request.external_subtitles.iter_mut().zip(self.files) {
            if let Some(found) = found {
                file.url = found;
            }
        }
    }
}

type Answer = Shared<BoxFuture<'static, Found>>;

/// One question on its way or answered.
struct Asked {
    film: String,
    files: Vec<String>,
    since: Instant,
    answer: Answer,
}

/// Asks where addresses lead, over the app's own transport.
pub struct Ways {
    net: Arc<AppTransport>,
    rt: tokio::runtime::Handle,
    /// The newest questions asked ahead, until the player opens the title.
    ahead: Mutex<Vec<Asked>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Ways {
    /// Over `net`; the questions run on `rt`.
    pub fn new(net: Arc<AppTransport>, rt: tokio::runtime::Handle) -> Self {
        Self {
            net,
            rt,
            ahead: Mutex::default(),
        }
    }

    /// The question for a title, running already; `None` when there is nothing to ask.
    fn ask(&self, film: &str, files: &[String], kind: ServerKind) -> Option<Answer> {
        let harmless = |url: &str| {
            Url::parse(url)
                .ok()
                .filter(|u| matches!(u.scheme(), "http" | "https"))
                .filter(|u| starts_nothing(u, kind))
                // A server with own headers has its relay, which leads by the same rule.
                .filter(|u| swiftly_jellyfin::OwnHeaders::of(u).is_empty())
        };
        if !self.net.can_tell_the_way() {
            return None;
        }
        let film_url = Url::parse(film).ok()?;
        let film = harmless(film);
        let with_files = kind == ServerKind::Jellyfin || is_a_file(&film_url);
        let files: Vec<Option<Url>> = files
            .iter()
            .map(|f| harmless(f).filter(|_| with_files))
            .collect();
        if film.is_none() && files.iter().all(Option::is_none) {
            return None;
        }
        let net = Arc::clone(&self.net);
        let task = self.rt.spawn(async move {
            let found = Mutex::new(vec![None; files.len()]);
            let ask_files = join_all(files.into_iter().enumerate().map(|(at, url)| {
                let (net, found) = (&net, &found);
                async move {
                    if let Some(url) = url {
                        let led = net.leads_to(url, LIMIT).await;
                        lock(found)[at] = led.map(String::from);
                    }
                }
            }));
            let ask_film = async {
                match film {
                    Some(url) => net.leads_to(url, LIMIT).await.map(String::from),
                    None => None,
                }
            };
            let mut ask_files = std::pin::pin!(ask_files.fuse());
            let mut ask_film = std::pin::pin!(ask_film.fuse());
            let film = futures_util::select! {
                film = ask_film => {
                    let _ = tokio::time::timeout(FILES_AFTER, ask_files).await;
                    film
                }
                _ = ask_files => ask_film.await,
            };
            Found {
                film,
                files: std::mem::take(&mut *lock(&found)),
            }
        });
        let answer: BoxFuture<'static, Found> =
            async move { task.await.unwrap_or_default() }.boxed();
        Some(answer.shared())
    }

    /// Asks for a title the player opens next. `wait`: until the answer is there, so that the player can go over to the title
    /// at once.
    pub async fn ahead(&self, film: &str, files: Vec<String>, kind: ServerKind, wait: bool) {
        let known = {
            let mut ahead = lock(&self.ahead);
            ahead.retain(|a| a.since.elapsed() < FRESH);
            let same = ahead.iter().find(|a| a.film == film && a.files == files);
            same.map(|a| a.answer.clone())
        };
        let answer = match known {
            Some(answer) => answer,
            None => {
                let Some(answer) = self.ask(film, &files, kind) else {
                    return;
                };
                lock(&self.ahead).push(Asked {
                    film: film.to_owned(),
                    files,
                    since: Instant::now(),
                    answer: answer.clone(),
                });
                answer
            }
        };
        if wait {
            answer.await;
        }
    }

    /// The answer for what the player opens now: the one asked for ahead, else a new question.
    fn for_load(&self, request: &EngineLoad, kind: ServerKind) -> Option<Answer> {
        let files: Vec<String> = request
            .external_subtitles
            .iter()
            .map(|f| f.url.clone())
            .collect();
        let known = {
            let mut ahead = lock(&self.ahead);
            let at = ahead
                .iter()
                .position(|a| a.film == request.url && a.files == files);
            at.map(|at| ahead.remove(at))
        };
        match known {
            Some(a) if a.since.elapsed() < FRESH => Some(a.answer),
            _ => self.ask(&request.url, &files, kind),
        }
    }
}

type Told = Box<dyn FnOnce(&dyn PlaybackEngine) + Send>;

/// The title whose way is not known yet, and what the player was told since.
#[derive(Default)]
struct Waiting {
    told: Option<Vec<Told>>,
    /// Which load the kept commands belong to.
    turn: u64,
}

struct Shares {
    engine: Arc<dyn PlaybackEngine>,
    waiting: Mutex<Waiting>,
    /// The engine has opened something before: what it still says is about that.
    used: AtomicBool,
}

/// The engine that is given only addresses whose way is known.
struct Led {
    shares: Arc<Shares>,
    ways: Arc<Ways>,
    kind: ServerKind,
}

/// The engine's events and frames; none of the title before while the next one waits for its way.
struct LedFeed {
    feed: Arc<dyn LiveEngine>,
    shares: Arc<Shares>,
}

/// `engine` and its `feed`, asked for the way of each address first. `kind`: the server the addresses belong to.
pub fn in_front_of(
    (engine, feed): crate::live_play::Engines,
    ways: Arc<Ways>,
    kind: ServerKind,
) -> crate::live_play::Engines {
    let shares = Arc::new(Shares {
        engine,
        waiting: Mutex::default(),
        used: AtomicBool::new(false),
    });
    let feed = Arc::new(LedFeed {
        feed,
        shares: Arc::clone(&shares),
    });
    (Arc::new(Led { shares, ways, kind }), feed)
}

impl Shares {
    /// Opens the title that waited, then tells the engine what came after it. Nothing when another load or a stop came first.
    fn open(&self, turn: u64, mut request: EngineLoad, found: Found) {
        let mut waiting = lock(&self.waiting);
        if waiting.turn != turn {
            return;
        }
        let Some(told) = waiting.told.take() else {
            return;
        };
        found.put_into(&mut request);
        self.used.store(true, Ordering::SeqCst);
        self.engine.load(request);
        // Still under the lock: a new command comes after the kept ones.
        for tell in told {
            tell(&*self.engine);
        }
    }
}

impl Led {
    fn tell(&self, tell: impl FnOnce(&dyn PlaybackEngine) + Send + 'static) {
        {
            let mut waiting = lock(&self.shares.waiting);
            if let Some(told) = &mut waiting.told {
                told.push(Box::new(tell));
                return;
            }
        }
        tell(&*self.shares.engine);
    }

    /// What waited is over.
    fn forget(&self) -> u64 {
        let mut waiting = lock(&self.shares.waiting);
        waiting.told = None;
        waiting.turn += 1;
        waiting.turn
    }
}

impl PlaybackEngine for Led {
    fn load(&self, mut request: EngineLoad) {
        let turn = self.forget();
        let answer = self.ways.for_load(&request, self.kind);
        let known = match &answer {
            None => Some(Found::default()),
            Some(answer) => answer.clone().now_or_never(),
        };
        if let Some(found) = known {
            found.put_into(&mut request);
            self.shares.used.store(true, Ordering::SeqCst);
            return self.shares.engine.load(request);
        }
        let Some(answer) = answer else { return };
        lock(&self.shares.waiting).told = Some(Vec::new());
        let shares: Weak<Shares> = Arc::downgrade(&self.shares);
        self.ways.rt.spawn(async move {
            let found = answer.await;
            if let Some(shares) = shares.upgrade() {
                shares.open(turn, request, found);
            }
        });
    }
    fn stop(&self, reset_display: bool) {
        self.forget();
        self.shares.engine.stop(reset_display);
    }
    fn live_edge(&self) {
        self.tell(|e| e.live_edge());
    }
    fn play(&self) {
        self.tell(|e| e.play());
    }
    fn pause(&self) {
        self.tell(|e| e.pause());
    }
    fn seek(&self, seconds: f64) {
        self.tell(move |e| e.seek(seconds));
    }
    fn set_rate(&self, tempo: f32) {
        self.tell(move |e| e.set_rate(tempo));
    }
    fn set_volume(&self, percent: u8) {
        self.tell(move |e| e.set_volume(percent));
    }
    fn set_audio_delay(&self, milliseconds: i32) {
        self.tell(move |e| e.set_audio_delay(milliseconds));
    }
    fn set_subtitle_delay(&self, milliseconds: i32) {
        self.tell(move |e| e.set_subtitle_delay(milliseconds));
    }
    fn set_subtitle_style(&self, style: &SubtitleTextStyle) {
        let style = style.clone();
        self.tell(move |e| e.set_subtitle_style(&style));
    }
    fn select_audio(&self, server_index: i32) -> bool {
        if lock(&self.shares.waiting).told.is_none() {
            return self.shares.engine.select_audio(server_index);
        }
        self.tell(move |e| {
            e.select_audio(server_index);
        });
        true
    }
    fn select_subtitle(&self, server_index: i32) -> SubtitleRoute {
        if lock(&self.shares.waiting).told.is_none() {
            return self.shares.engine.select_subtitle(server_index);
        }
        self.tell(move |e| {
            e.select_subtitle(server_index);
        });
        SubtitleRoute::Cues
    }
    fn set_fill(&self, on: bool) {
        self.tell(move |e| e.set_fill(on));
    }
    fn set_picture(&self, mode: PictureMode) {
        self.tell(move |e| e.set_picture(mode));
    }
    fn place(&self, rect: Rect) {
        self.tell(move |e| e.place(rect));
    }
    fn pip(&self, command: PipCmd) {
        self.tell(move |e| e.pip(command));
    }
    fn set_audio_output(&self, mode: &AudioOutputMode) {
        let mode = mode.clone();
        self.tell(move |e| e.set_audio_output(&mode));
    }
}

impl LiveEngine for LedFeed {
    fn events(&self) -> Vec<EngineEvent> {
        let waits = lock(&self.shares.waiting).told.is_some();
        let events = self.feed.events();
        if waits && self.shares.used.load(Ordering::SeqCst) {
            return Vec::new();
        }
        events
    }
    fn frame(&self, max_w: u32, max_h: u32, sink: &mut dyn FnMut(u32, u32, &[u8])) {
        self.feed.frame(max_w, max_h, sink);
    }
    fn source_size(&self) -> Option<(u32, u32)> {
        self.feed.source_size()
    }
    fn letterbox(&self) -> Option<LetterboxBars> {
        self.feed.letterbox()
    }
    fn stats_line(&self) -> Option<String> {
        self.feed.stats_line()
    }
    fn wake_driven(&self) -> bool {
        self.feed.wake_driven()
    }
    fn shared_frame(&self, max_w: u32, max_h: u32) -> SharedPoll {
        self.feed.shared_frame(max_w, max_h)
    }
    fn frame_swap(&self, max_w: u32, max_h: u32, out: &mut swiftly_ui::VideoFrame) -> bool {
        self.feed.frame_swap(max_w, max_h, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_starts_nothing_is_asked_for() {
        use ServerKind::{Emby, Jellyfin, Plex, Swiftly};
        for (kind, address, asked) in [
            (Jellyfin, "Videos/1/stream?static=true&ApiKey=t", true),
            (
                Jellyfin,
                "jf/Videos/1/stream.mkv?Static=true&api_key=t",
                true,
            ),
            (Jellyfin, "Videos/1/stream.ts?api_key=t", false),
            (Jellyfin, "videos/1/master.m3u8?ApiKey=t", true),
            (Jellyfin, "videos/1/main.m3u8?ApiKey=t", false),
            (Jellyfin, "videos/1/live.m3u8?ApiKey=t", false),
            (
                Jellyfin,
                "Videos/1/stream?static=true&LiveStreamId=a&ApiKey=t",
                true,
            ),
            (
                Jellyfin,
                "Videos/1/2/Subtitles/3/0/Stream.srt?ApiKey=t",
                true,
            ),
            (Emby, "emby/Videos/1/stream?static=true&api_key=t", true),
            (
                Emby,
                "emby/Videos/1/stream?static=true&LiveStreamId=a&api_key=t",
                false,
            ),
            (Emby, "emby/videos/1/master.m3u8?api_key=t", false),
            (Swiftly, "Videos/1/stream?static=true&ApiKey=t", true),
            (Swiftly, "videos/1/master.m3u8?ApiKey=t", false),
            (Plex, "library/parts/1/2/file.mkv?X-Plex-Token=t", true),
            (Plex, "library/streams/7?X-Plex-Token=t", true),
            (
                Plex,
                "video/:/transcode/universal/start.m3u8?X-Plex-Token=t",
                false,
            ),
            (Plex, "livetv/sessions/1/2/index.m3u8?X-Plex-Token=t", false),
        ] {
            let url = Url::parse(&format!("http://a.test/{address}")).unwrap();
            assert_eq!(starts_nothing(&url, kind), asked, "{kind:?} {address}");
        }
    }
}
