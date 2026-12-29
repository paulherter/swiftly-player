//! Downloads of the real app: files in the Swiftly data directory (`downloads/`), `liste.json` next to them, HTTP
//! transfer with `Range` resume through the app's transport ([`Net`]) on the network runtime. [`Files`] is the `DownloadTransport` and the
//! `DownloadServices` of one `DownloadsVm`; the state machine stays in `swiftly-downloads`.

use crate::downloads_screen::Dyn;
use crate::live::Core;
use crate::load_sheets::Look;
use crate::load_sheets::Pictures;
use crate::net_watch::{Pump, SystemWatcher};
use crate::store::config_dir;
use futures_util::StreamExt as _;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use swiftly_downloads::{
    Art, DownloadItem, DownloadManagerState, DownloadQuality, DownloadTransport, Effect, FileKind,
    Intent, Report, RunningTransfer, TaskParts, TransferEvent, encode_list, load_list,
    merge_for_write,
};
use swiftly_jellyfin::{DownloadConversion, OwnHeaders};
use swiftly_net::{
    ErrorKind, HttpRequest, HttpStream, HttpTransport, Method, ReqwestTransport, TlsOptions,
    TransportConfig, Url, url_error,
};
use swiftly_playback::media_server::MediaServer;
use swiftly_vm::{AccountRef, DownloadServices, DownloadsIntent, DownloadsVm, ServerClient};

/// Gives the address of a title: id, media source, quality, audio track index.
pub type Resolver = Arc<
    dyn Fn(&str, Option<&str>, DownloadQuality, Option<i64>) -> Result<String, String>
        + Send
        + Sync,
>;

/// The lookup of a title's subtitle files brought no list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookupFailed {
    /// The request did not reach the server.
    Silent,
    /// The server answered, but not with a list.
    Refused,
}

/// The subtitle files of a finished title (id, media source, whether the file is a server-built copy): the server's
/// numbering, the full address, the file ending and what the file is (language, title, flags). `Err` when the server
/// could not be asked (no answer), `Ok` with an empty list when it answered that the title has none.
pub type SubtitleLister = Arc<
    dyn Fn(
            String,
            Option<String>,
            bool,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<
                            Vec<(
                                i64,
                                String,
                                String,
                                swiftly_vm::subtitle_sidecar::SubtitleMeta,
                            )>,
                            LookupFailed,
                        >,
                    > + Send,
            >,
        > + Send
        + Sync,
>;

/// Counts the covers saved since the app started: a page that shows covers draws again when it moves.
static COVERS_SAVED: AtomicU64 = AtomicU64::new(0);
/// Covers being fetched right now.
static COVERS_COMING: AtomicUsize = AtomicUsize::new(0);
/// The longest one cover may take; the page keeps drawing only that long for it.
const COVER_TIMEOUT: Duration = Duration::from_secs(60);

/// How many covers have been saved so far (see [`save_cover`]).
pub(crate) fn covers_saved() -> u64 {
    COVERS_SAVED.load(Ordering::SeqCst)
}

/// Whether a cover is on its way.
pub(crate) fn covers_coming() -> bool {
    COVERS_COMING.load(Ordering::SeqCst) > 0
}

/// Saves a cover, whole or not at all (the page may read the folder at any moment), and tells the pages that show covers.
pub(crate) fn save_cover(dir: &Path, name: &str, bytes: &[u8]) {
    let _ = std::fs::create_dir_all(dir);
    if swiftly_atomic::write(&dir.join(name), bytes).is_ok() {
        COVERS_SAVED.fetch_add(1, Ordering::SeqCst);
    }
}

/// What became of asking for one cover.
#[derive(Debug, PartialEq, Eq)]
enum CoverAnswer {
    Saved,
    /// The server says it has none (4xx).
    Without,
    /// No answer, or the server failed: worth asking again later.
    Failed,
}

/// Requests of the downloads: the app's transport with the certificates and the proxy of the settings. The user's own headers
/// go to the own server, and the transport keeps them there at a redirect.
struct Net(Result<ReqwestTransport, ErrorKind>);

impl Net {
    /// The whole time one file may take. A large film on a slow line needs hours; silence is judged by [`STALL`].
    const WHOLE_FILE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

    fn new(tls: &TlsOptions) -> Net {
        let config = TransportConfig {
            connect_timeout: Duration::from_secs(15),
            cookies: false,
            ..TransportConfig::default()
        };
        Net(ReqwestTransport::with_tls(config, tls))
    }

    /// The answer to a request for `address`; the body is still to come.
    async fn get(&self, address: &str) -> Result<HttpStream, ErrorKind> {
        self.get_from(address, 0, None).await
    }

    /// The same from the byte `from` on, while the file is still the one `version` names ([`Mark`]).
    async fn get_from(
        &self,
        address: &str,
        from: u64,
        version: Option<&str>,
    ) -> Result<HttpStream, ErrorKind> {
        let net = self.0.as_ref().map_err(Clone::clone)?;
        let url = Url::parse(address).map_err(|_| ErrorKind::InvalidServerUrl)?;
        let mut request = HttpRequest::new(Method::Get, url);
        OwnHeaders::apply(&mut request);
        if from > 0 {
            request.set_header("Range", &format!("bytes={from}-"));
            if let Some(version) = version {
                request.set_header("If-Range", version);
            }
        }
        request.timeout = Some(Self::WHOLE_FILE);
        net.send_stream(request).await
    }
}

/// Which file a `.part` is the beginning of; kept next to it (`<part>.json`, a name the search for forgotten files skips).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Mark {
    /// What `If-Range` takes: the strong `ETag`, else `Last-Modified`.
    version: Option<String>,
    /// The length of the whole file, 0 if the server did not say.
    length: i64,
}

impl Mark {
    fn of(answer: &HttpStream, length: i64) -> Mark {
        let strong = answer.header("ETag").filter(|t| t.starts_with('"'));
        Mark {
            version: strong
                .or_else(|| answer.header("Last-Modified"))
                .map(str::to_owned),
            length,
        }
    }

    fn path(part: &Path) -> PathBuf {
        let mut name = part.as_os_str().to_owned();
        name.push(".json");
        PathBuf::from(name)
    }

    fn read(part: &Path) -> Option<Mark> {
        serde_json::from_slice(&std::fs::read(Self::path(part)).ok()?).ok()
    }

    /// Without a mark that can be relied on there is none.
    fn write(&self, part: &Path) {
        let path = Self::path(part);
        let written = serde_json::to_vec(self)
            .is_ok_and(|bytes| swiftly_atomic::write(&path, &bytes).is_ok());
        if !written {
            let _ = std::fs::remove_file(path);
        }
    }

    /// The length of the whole file (0: unknown) when `answer`, a 206, goes on at the byte `have` of this file; `None` when it
    /// is another piece or another file.
    fn goes_on(&self, answer: &HttpStream, have: i64) -> Option<i64> {
        let length = match answer.header("Content-Range") {
            Some(range) => {
                let (piece, whole) = range.trim().strip_prefix("bytes ")?.split_once('/')?;
                let start = piece.split_once('-')?.0.trim().parse::<i64>().ok()?;
                if start != have {
                    return None;
                }
                match whole.trim() {
                    "*" => 0,
                    whole => whole.parse().ok()?,
                }
            }
            // Not said (it should be): the piece must then have the length that is missing.
            None => content_length(answer).map_or(0, |rest| have + rest),
        };
        if self.length > 0 && length > 0 && self.length != length {
            return None;
        }
        // A server that does not know `If-Range` sends the piece anyway, but names its file.
        if let Some(version) = &self.version {
            let kind = if version.starts_with('"') {
                "ETag"
            } else {
                "Last-Modified"
            };
            if answer.header(kind).is_some_and(|now| now != version) {
                return None;
            }
        }
        Some(length)
    }
}

fn content_length(answer: &HttpStream) -> Option<i64> {
    answer.header("Content-Length")?.trim().parse().ok()
}

/// Removes a `.part` file and its [`Mark`].
fn remove_part(part: &Path) {
    let _ = std::fs::remove_file(part);
    let _ = std::fs::remove_file(Mark::path(part));
}

/// Fetches one cover into `dir`.
async fn fetch_cover(http: &Net, dir: &Path, name: &str, url: &str) -> CoverAnswer {
    struct Coming;
    impl Drop for Coming {
        fn drop(&mut self) {
            COVERS_COMING.fetch_sub(1, Ordering::SeqCst);
        }
    }
    COVERS_COMING.fetch_add(1, Ordering::SeqCst);
    let _coming = Coming;
    // A Plex address may still wait for the server to prove itself.
    let real = match swiftly_images::Url::parse(url) {
        Ok(url) => swiftly_vm::settled_picture(&url).await,
        Err(_) => None,
    };
    let Some(url) = real else {
        return CoverAnswer::Failed;
    };
    let answer = tokio::time::timeout(COVER_TIMEOUT, async {
        let mut r = http.get(url.as_str()).await?;
        let mut bytes = Vec::new();
        while let Some(piece) = r.body.next().await {
            bytes.extend_from_slice(&piece?);
        }
        Ok::<_, ErrorKind>((r.status, bytes))
    });
    match answer.await {
        Ok(Ok((200..=299, bytes))) => {
            save_cover(dir, name, &bytes);
            CoverAnswer::Saved
        }
        Ok(Ok((400..=499, _))) => CoverAnswer::Without,
        _ => CoverAnswer::Failed,
    }
}

/// How long a transfer may stay silent before it counts as failed.
const STALL: Duration = Duration::from_secs(60);

/// Fetches one small file whole. A server that says nothing for [`STALL`] counts as silent, so a lookup always ends.
async fn fetch_whole(http: &Net, address: &str) -> Result<Vec<u8>, LookupFailed> {
    let mut answer = match tokio::time::timeout(STALL, http.get(address)).await {
        Ok(Ok(answer)) => answer,
        _ => return Err(LookupFailed::Silent),
    };
    if !(200..=299).contains(&answer.status) {
        return Err(LookupFailed::Refused);
    }
    let mut body = Vec::new();
    loop {
        match tokio::time::timeout(STALL, answer.body.next()).await {
            Ok(Some(Ok(piece))) => body.extend_from_slice(&piece),
            Ok(None) => return Ok(body),
            _ => return Err(LookupFailed::Silent),
        }
    }
}

/// The folder of the downloaded files.
pub fn downloads_dir() -> PathBuf {
    config_dir().join("downloads")
}

#[derive(Default)]
struct Ctl {
    stop: AtomicBool,
    /// Set by a pause: the generation the resume data is reported under.
    resume_generation: Mutex<Option<i64>>,
}

/// The subtitle lookups of this engine, by title.
#[derive(Default)]
struct SubtitleDebts {
    /// On their way: a second request for the same title is not sent.
    asking: HashSet<String>,
    /// Ended without an answer from the server (a refusal is an answer).
    silent: HashSet<String>,
}

/// When an open engine asks again for what its finished titles still owe (F-432): once when a silent server is back, and
/// by itself on the shared schedule while a lookup met silence, because on a page that asks nothing nobody notices the return.
struct CatchUp {
    returns: u64,
    recovery: crate::library_screen::Recovery,
}

impl CatchUp {
    /// How often the engine looks.
    const EVERY: Duration = Duration::from_secs(1);

    fn new(returns: u64) -> Self {
        Self {
            returns,
            recovery: crate::library_screen::Recovery::default(),
        }
    }

    /// Whether to ask now (`now` in ms). `returns`: [`crate::net::server_returns`].
    fn due(&mut self, returns: u64, answer: crate::library_screen::Answer, now: f64) -> bool {
        if std::mem::replace(&mut self.returns, returns) != returns {
            self.recovery = crate::library_screen::Recovery::default();
            return true;
        }
        self.recovery.retry_due(answer, now)
    }
}

struct Inner {
    dir: PathBuf,
    account: String,
    rt: tokio::runtime::Handle,
    http: Net,
    resolver: Resolver,
    subtitles: Option<SubtitleLister>,
    /// The view model this engine serves; taken away by [`Inner::close`] (it holds `Files`, which holds `Inner`).
    vm: Mutex<Option<DownloadsVm<Dyn>>>,
    /// Set once the engine is retired (account switch, a newer engine for the same account): it writes nothing
    /// any more, neither files nor `liste.json`.
    closed: AtomicBool,
    tasks: Mutex<HashMap<String, Arc<Ctl>>>,
    debts: Mutex<SubtitleDebts>,
}

/// Transfers and file services of the downloads (a handle, cheap to clone).
#[derive(Clone)]
pub struct Files(Arc<Inner>);

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Free bytes on the volume of `dir` (`df` on unix, `GetDiskFreeSpaceExW` on Windows; "plenty" if the system will not say).
fn free_bytes(dir: &Path) -> i64 {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(unix)]
    if let Ok(out) = std::process::Command::new("df")
        .arg("-Pk")
        .arg(dir)
        .output()
        && let Some(kb) = String::from_utf8_lossy(&out.stdout)
            .lines()
            .nth(1)
            .and_then(|l| l.split_whitespace().nth(3))
            .and_then(|v| v.parse::<i64>().ok())
    {
        return kb.saturating_mul(1024);
    }
    #[cfg(windows)]
    if let Some(bytes) = free_bytes_windows(dir) {
        return bytes;
    }
    i64::MAX / 4
}

/// The bytes available to this user on the volume of `dir` (`GetDiskFreeSpaceExW`).
#[cfg(windows)]
#[allow(unsafe_code)]
fn free_bytes_windows(dir: &Path) -> Option<i64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free_to_caller: u64 = 0;
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that outlives the call; the two other out pointers may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_to_caller,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then(|| i64::try_from(free_to_caller).unwrap_or(i64::MAX))
}

impl Inner {
    fn vm(&self) -> Option<DownloadsVm<Dyn>> {
        self.vm
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn emit(&self, event: TransferEvent) {
        if !matches!(event, TransferEvent::Progress { .. }) {
            trace(|| format!("transfer event {event:?}"));
        }
        if let Some(vm) = self.vm() {
            let _ = vm.send(DownloadsIntent::Transfer(event));
        }
    }

    fn engine(&self, intent: Intent) {
        if let Some(vm) = self.vm() {
            let _ = vm.send(DownloadsIntent::Engine(Box::new(intent)));
        }
    }

    /// Retires the engine: its transfers stop at once and keep their `.part` files for the next engine, it writes no
    /// list, and the view model it served lets go of it (no reference cycle is left). The view model itself shows
    /// "paused" meanwhile, without that being stored anywhere.
    fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        trace(|| "engine closed".to_owned());
        for ctl in self.lock_tasks().drain().map(|(_, c)| c) {
            *ctl.resume_generation
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(0);
            ctl.stop.store(true, Ordering::SeqCst);
        }
        let vm = self
            .vm
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(vm) = vm {
            let _ = vm.send(DownloadsIntent::PauseAll);
        }
    }

    fn part_path(&self, file: &str) -> PathBuf {
        self.dir.join(format!("{file}.part"))
    }

    fn list_path(&self) -> PathBuf {
        self.dir.join("liste.json")
    }

    /// Takes the external subtitle files of a finished title along: `<file>.untertitel/<index>.<ext>`, one request each
    /// (a separate folder, so the player does not load a file next to the media twice). A failed file is skipped, the
    /// title plays without it.
    fn fetch_subtitles(self: &Arc<Self>, item: &swiftly_downloads::DownloadItem) {
        let Some(lister) = self.subtitles.clone() else {
            self.engine(Intent::SubtitlesFetched {
                id: item.id.clone(),
                ok: true,
            });
            return;
        };
        let (me, folder, id, source, converted) = (
            Arc::clone(self),
            self.dir.join(item.subtitle_folder_name()),
            item.id.clone(),
            item.source.clone(),
            item.streamed(),
        );
        if !self.lock_debts().asking.insert(id.clone()) {
            return;
        }
        self.rt.spawn(async move {
            let files = match lister(id.clone(), source, converted).await {
                Ok(files) => files,
                Err(failure) => {
                    // No list: the flag stays, the next catch-up asks again.
                    me.subtitles_ended(id, false, failure == LookupFailed::Silent);
                    return;
                }
            };
            if files.is_empty() {
                // The server answered: this title has none.
                me.subtitles_ended(id, true, false);
                return;
            }
            let _ = std::fs::create_dir_all(&folder);
            let mut loaded = 0;
            let mut silent = false;
            let mut metas = Vec::new();
            for (index, address, ext, meta) in &files {
                let body = match fetch_whole(&me.http, address).await {
                    Ok(body) => body,
                    Err(LookupFailed::Silent) => {
                        silent = true;
                        continue;
                    }
                    Err(LookupFailed::Refused) => continue,
                };
                if !body.is_empty()
                    && std::fs::write(folder.join(format!("{index}.{ext}")), &body).is_ok()
                {
                    loaded += 1;
                    metas.push(meta.clone());
                }
            }
            swiftly_vm::subtitle_sidecar::write(&folder, &metas);
            eprintln!("downloads: subtitles of {id}: {loaded} of {}", files.len());
            me.subtitles_ended(id, loaded == files.len(), silent);
        });
    }

    /// The end of one lookup: `ok` when nothing is owed any more, `silent` when the server gave no answer.
    fn subtitles_ended(&self, id: String, ok: bool, silent: bool) {
        {
            let mut debts = self.lock_debts();
            debts.asking.remove(&id);
            if silent {
                debts.silent.insert(id.clone());
            } else {
                debts.silent.remove(&id);
            }
        }
        self.engine(Intent::SubtitlesFetched { id, ok });
    }

    /// What the retry schedule needs to know: whether a title that is still here waits for a silent server.
    fn subtitles_answer(&self) -> crate::library_screen::Answer {
        use crate::library_screen::Answer;
        let (silent, asking) = {
            let debts = self.lock_debts();
            (debts.silent.clone(), !debts.asking.is_empty())
        };
        let Some(vm) = self.vm() else {
            return Answer::Settled;
        };
        if !silent
            .iter()
            .any(|id| vm.item(id).is_some_and(|i| i.subtitles_pending))
        {
            Answer::Settled
        } else if asking {
            Answer::Pending
        } else {
            Answer::Offline
        }
    }

    /// Asks for owed subtitles as long as the engine is open (see [`CatchUp`]).
    fn watch_debts(self: &Arc<Self>) {
        let engine = Arc::downgrade(self);
        let mut catch_up = CatchUp::new(crate::net::server_returns());
        let began = Instant::now();
        self.rt.spawn(async move {
            loop {
                tokio::time::sleep(CatchUp::EVERY).await;
                let Some(me) = engine.upgrade() else { return };
                if me.closed.load(Ordering::SeqCst) {
                    return;
                }
                let now = began.elapsed().as_secs_f64() * 1000.0;
                if catch_up.due(crate::net::server_returns(), me.subtitles_answer(), now) {
                    me.engine(Intent::SectionsCatchUp);
                }
            }
        });
    }

    fn lock_debts(&self) -> std::sync::MutexGuard<'_, SubtitleDebts> {
        self.debts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_tasks(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Ctl>>> {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A permanent end: the server refused the file or it could not be written. No new try.
    fn rejected(&self, parts: &TaskParts, reason: impl Into<String>) {
        self.emit(TransferEvent::Rejected {
            parts: parts.clone(),
            reason: reason.into(),
        });
    }

    /// A request that did not get through or broke off: the machine waits and tries again.
    fn failed(&self, parts: &TaskParts, reason: impl Into<String>) {
        self.emit(TransferEvent::Failed {
            parts: parts.clone(),
            reason: reason.into(),
            resume: None,
        });
    }

    /// A stopped transfer: with resume data asked for the `.part` stays and its length is reported, else it goes.
    fn stopped(&self, parts: &TaskParts, ctl: &Ctl, part: &Path, loaded: i64) {
        let generation = *ctl
            .resume_generation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match generation {
            Some(generation) => self.emit(TransferEvent::ResumeData {
                id: parts.id.clone(),
                generation,
                data: loaded.to_string().into_bytes(),
            }),
            // A retired engine never deletes: the file belongs to the engine that took over.
            None if !self.closed.load(Ordering::SeqCst) => {
                remove_part(part);
            }
            None => {}
        }
    }

    /// What is known about the file a `.part` belongs to. An older version kept no [`Mark`]: then the size in the list counts,
    /// unless it is the estimate for a file the server builds.
    fn mark_of(&self, part: &Path, id: &str) -> Mark {
        Mark::read(part).unwrap_or_else(|| {
            let item = self.vm().and_then(|vm| vm.item(id));
            let whole = item.filter(|i| {
                matches!(i.quality, None | Some(DownloadQuality::Original)) && i.bytes > 0
            });
            Mark {
                version: None,
                length: whole.map_or(0, |i| i.bytes),
            }
        })
    }

    /// One transfer: a `.part` file that grows, moved into place when complete.
    async fn transfer(self: Arc<Self>, parts: TaskParts, address: String, ctl: Arc<Ctl>) {
        let _ = std::fs::create_dir_all(&self.dir);
        let (part, done) = (self.part_path(&parts.file), self.dir.join(&parts.file));
        // One writer per file: an older transfer of this `.part` (stopped a moment ago, or of an engine that was
        // replaced) lets go first, and only then is the real length measured.
        let _writer = loop {
            if let Some(guard) = PartWriter::try_take(&part) {
                break guard;
            }
            if ctl.stop.load(Ordering::SeqCst) {
                return self.stopped(&parts, &ctl, &part, 0);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        if ctl.stop.load(Ordering::SeqCst) || self.closed.load(Ordering::SeqCst) {
            let have = std::fs::metadata(&part).map_or(0, |m| m.len());
            return self.stopped(&parts, &ctl, &part, i64::try_from(have).unwrap_or(0));
        }
        let mut have = std::fs::metadata(&part).map_or(0, |m| m.len());
        let mark = self.mark_of(&part, &parts.id);
        let mut retried = false;
        // The length of the whole file when the answer goes on where the `.part` ends.
        let mut goes_on = None;
        let mut resp = loop {
            let ask = self.http.get_from(&address, have, mark.version.as_deref());
            let r = match tokio::time::timeout(STALL, ask).await {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => return self.failed(&parts, crate::live::say(&e)),
                Err(_) => return self.failed(&parts, swiftly_l10n::tr("Zeitüberschreitung.")),
            };
            match r.status {
                206 if have > 0 => {
                    goes_on = mark.goes_on(&r, i64::try_from(have).unwrap_or(0));
                    if goes_on.is_some() {
                        break r;
                    }
                    // A piece of another file: the whole one, from the start.
                    have = 0;
                }
                200 | 206 => break r,
                416 if have > 0 && !retried => {
                    // The partial file does not fit the server's file: start over.
                    remove_part(&part);
                    (have, retried) = (0, true);
                }
                code => {
                    let said = swiftly_l10n::t_args(
                        "Der Server hat mit %lld geantwortet.",
                        &[i64::from(code).into()],
                    );
                    // A server that is starting or behind a proxy that lost it answers 5xx (also 408, 429): temporary.
                    return if matches!(code, 408 | 429 | 500..=599) {
                        self.failed(&parts, said)
                    } else {
                        self.rejected(&parts, said)
                    };
                }
            }
        };
        let append = goes_on.is_some();
        if !append {
            have = 0;
        }
        let total = goes_on.unwrap_or_else(|| content_length(&resp).unwrap_or(0));
        let file = if append {
            std::fs::OpenOptions::new().append(true).open(&part)
        } else {
            std::fs::File::create(&part)
        };
        let Ok(mut file) = file else {
            return self.rejected(
                &parts,
                swiftly_l10n::tr("Die Datei liess sich nicht ablegen."),
            );
        };
        // Only now: an emptied `.part` next to the mark before is never gone on with.
        if !append || mark.version.is_none() {
            Mark::of(&resp, total).write(&part);
        }
        let mut loaded = i64::try_from(have).unwrap_or(0);
        let (mut last, mut quiet_since) = (Instant::now() - Duration::from_secs(1), Instant::now());
        loop {
            if ctl.stop.load(Ordering::SeqCst) {
                drop(file);
                return self.stopped(&parts, &ctl, &part, loaded);
            }
            match tokio::time::timeout(Duration::from_millis(250), resp.body.next()).await {
                Err(_) => {
                    if quiet_since.elapsed() > STALL {
                        return self.failed(&parts, swiftly_l10n::tr("Zeitüberschreitung."));
                    }
                }
                Ok(Some(Err(e))) => return self.failed(&parts, crate::live::say(&e)),
                Ok(Some(Ok(chunk))) => {
                    quiet_since = Instant::now();
                    if std::io::Write::write_all(&mut file, &chunk).is_err() {
                        return self.rejected(
                            &parts,
                            swiftly_l10n::tr("Die Datei liess sich nicht ablegen."),
                        );
                    }
                    loaded += i64::try_from(chunk.len()).unwrap_or(0);
                    if last.elapsed() >= Duration::from_millis(200) {
                        last = Instant::now();
                        self.emit(TransferEvent::Progress {
                            parts: parts.clone(),
                            loaded,
                            total,
                            now: now(),
                        });
                    }
                }
                Ok(None) => break,
            }
        }
        let _ = std::io::Write::flush(&mut file);
        drop(file);
        if loaded < total {
            // The server sent less than the rest: the next try goes on from here.
            return self.failed(
                &parts,
                crate::live::say(&ErrorKind::Network {
                    code: url_error::NETWORK_CONNECTION_LOST,
                }),
            );
        }
        let worked = std::fs::rename(&part, &done).is_ok();
        if worked {
            let _ = std::fs::remove_file(Mark::path(&part));
        }
        let real_size = std::fs::metadata(&done)
            .ok()
            .and_then(|m| i64::try_from(m.len()).ok());
        self.lock_tasks().remove(&parts.id);
        self.emit(TransferEvent::Finished {
            parts,
            worked,
            real_size,
        });
    }

    fn fetch_image(self: &Arc<Self>, name: String, url: String) {
        let me = Arc::clone(self);
        self.rt.spawn(async move {
            let _ = fetch_cover(&me.http, &me.dir, &name, &url).await;
        });
    }

    fn persist(&self, items: Vec<DownloadItem>) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let existing = read_list(&self.dir);
        let all = merge_for_write(existing, &self.account, items);
        if let Ok(bytes) = encode_list(&all)
            && let Err(e) = swiftly_atomic::write(&self.list_path(), &bytes)
        {
            crate::crash::note_error("download list write failed", &e.to_string());
        }
    }
}

impl DownloadTransport for Files {
    fn start(&self, parts: &TaskParts, address: &str, _resume: Option<&[u8]>) {
        trace(|| format!("start {} generation {}", parts.id, parts.generation));
        if self.0.closed.load(Ordering::SeqCst) {
            return;
        }
        let ctl = Arc::new(Ctl::default());
        if let Some(old) = self
            .0
            .lock_tasks()
            .insert(parts.id.clone(), Arc::clone(&ctl))
        {
            old.stop.store(true, Ordering::SeqCst);
        }
        let (me, parts, address) = (Arc::clone(&self.0), parts.clone(), address.to_owned());
        self.0.rt.spawn(me.transfer(parts, address, ctl));
    }

    fn cancel(
        &self,
        id: &str,
        _task_generation: Option<i64>,
        new_generation: i64,
        want_resume_data: bool,
    ) {
        trace(|| format!("cancel {id} new generation {new_generation} resume {want_resume_data}"));
        if let Some(ctl) = self.0.lock_tasks().remove(id) {
            if want_resume_data {
                *ctl.resume_generation
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(new_generation);
            }
            ctl.stop.store(true, Ordering::SeqCst);
        }
    }

    fn resume(&self, _id: &str) {}

    fn running(&self) -> Vec<RunningTransfer> {
        Vec::new()
    }
}

impl DownloadServices for Files {
    fn run(&self, effect: &Effect) {
        let me = &self.0;
        trace(|| {
            format!(
                "effect {}",
                format!("{effect:?}").chars().take(48).collect::<String>()
            )
        });
        match effect {
            Effect::Persist(items) => me.persist(items.clone()),
            Effect::RequestAddress {
                id,
                generation,
                source,
                quality,
                audio_index,
            } => {
                // The lookup may wait for the server (Plex: up to 30 s) and this runs on the caller of `send`, which is the
                // UI thread for a click: it goes to a worker and the answer comes back as an intent.
                let (me, id, source) = (Arc::clone(me), id.clone(), source.clone());
                let (generation, quality, audio_index) = (*generation, *quality, *audio_index);
                self.0.rt.spawn_blocking(move || {
                    let answer = (me.resolver)(&id, source.as_deref(), quality, audio_index);
                    trace(|| {
                        let said = answer.as_ref().map(|_| "ready").map_err(String::as_str);
                        format!("address {id} generation {generation}: {said:?}")
                    });
                    let intent = match answer {
                        Ok(address) => Intent::AddressReady {
                            id,
                            generation,
                            address,
                        },
                        Err(reason) => Intent::AddressFailed {
                            id,
                            generation,
                            reason,
                        },
                    };
                    me.engine(intent);
                });
            }
            Effect::FindRunningTransfers => me.engine(Intent::RunningTransfers(Vec::new())),
            Effect::DeleteFile { kind, name } => {
                let path = me.dir.join(name);
                match kind {
                    FileKind::Subtitles => {
                        let _ = std::fs::remove_dir_all(&path);
                    }
                    FileKind::Media | FileKind::Image => {
                        // The name may be that of a forgotten `.part` itself.
                        remove_part(&path);
                        remove_part(&me.part_path(name));
                    }
                }
            }
            Effect::FetchImage { name, url } => me.fetch_image(name.clone(), url.clone()),
            Effect::ListFolder => {
                let files = std::fs::read_dir(&me.dir)
                    .map(|rd| {
                        rd.filter_map(Result::ok)
                            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                            .filter_map(|e| {
                                let bytes = e
                                    .metadata()
                                    .map_or(0, |m| i64::try_from(m.len()).unwrap_or(i64::MAX));
                                Some(swiftly_downloads::FolderFile::new(
                                    e.file_name().into_string().ok()?,
                                    bytes,
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                me.engine(Intent::FolderListed(files));
            }
            Effect::MeasureSpace => me.engine(Intent::SpaceChanged(free_bytes(&me.dir))),
            Effect::Report(Report::Log(line)) => eprintln!("downloads: {line}"),
            Effect::FetchSubtitles { item } => me.fetch_subtitles(item),
            // Skip sections and the next-episode lookup are not fetched yet (see real-app.md).
            _ => {}
        }
    }
}

/// The view model over a file store in `dir` for `account`. The list is read from `liste.json`, then the machine ticks.
pub fn build(
    dir: PathBuf,
    account: &str,
    rt: tokio::runtime::Handle,
    resolver: Resolver,
) -> DownloadsVm<Dyn> {
    build_with(dir, account, rt, resolver, None)
}

/// [`build`] with the lookup of the subtitle files that travel with a finished title.
pub fn build_with(
    dir: PathBuf,
    account: &str,
    rt: tokio::runtime::Handle,
    resolver: Resolver,
    subtitles: Option<SubtitleLister>,
) -> DownloadsVm<Dyn> {
    build_over(
        dir,
        account,
        rt,
        resolver,
        subtitles,
        &TlsOptions::default(),
    )
}

/// [`build_with`] over the certificates and the proxy of the settings.
pub fn build_over(
    dir: PathBuf,
    account: &str,
    rt: tokio::runtime::Handle,
    resolver: Resolver,
    subtitles: Option<SubtitleLister>,
    tls: &TlsOptions,
) -> DownloadsVm<Dyn> {
    trace(|| format!("engine built for {account}"));
    let inner = Arc::new(Inner {
        dir: dir.clone(),
        account: account.to_owned(),
        rt,
        http: Net::new(tls),
        resolver,
        subtitles,
        vm: Mutex::new(None),
        closed: AtomicBool::new(false),
        tasks: Mutex::new(HashMap::new()),
        debts: Mutex::new(SubtitleDebts::default()),
    });
    // Exactly one engine per account and folder: an older one is retired before this one reads the list.
    all_engines().push(Arc::downgrade(&inner));
    if let Some(old) = live_engines().insert((dir.clone(), account.to_owned()), Arc::clone(&inner))
    {
        old.close();
    }
    let files = Files(inner);
    let machine = DownloadManagerState::new(
        1,
        true,
        false,
        Box::new(swiftly_vm::TrackNames::new(
            swiftly_l10n::current_locale().language(),
        )),
    );
    let vm = DownloadsVm::new(
        Arc::new(Dyn(Arc::new(files.clone()))),
        Arc::new(files.clone()),
        swiftly_l10n::current_locale(),
        machine,
        true,
    );
    *files.0.vm.lock().unwrap_or_else(PoisonError::into_inner) = Some(vm.clone());
    let stored = read_list(&dir);
    for intent in [
        Intent::SignIn {
            account: Some(account.to_owned()),
            stored,
            client: true,
        },
        // Online until the watcher (`start_watch`, polled every few seconds) says otherwise.
        Intent::NetworkChanged {
            wlan: true,
            none: false,
        },
        Intent::RunningTransfers(Vec::new()),
        Intent::SpaceChanged(free_bytes(&dir)),
        Intent::Tick,
        // What a finished title still owed when the app last closed (its subtitle files, its chapter sections) is
        // asked for again, as the Mac does after every server pass (`downloads.sectionsCatchUp()`,
        // `AppModel.swift:1769`). Without it a stored "pending" never cleared and the row stayed "L\u{00E4}dt gerade".
        Intent::SectionsCatchUp,
    ] {
        let _ = vm.send(DownloadsIntent::Engine(Box::new(intent)));
    }
    files.0.watch_debts();
    vm
}

/// The `DownloadConversion` of a level (`None` for the original).
fn conversion(q: DownloadQuality) -> Option<DownloadConversion> {
    Some(DownloadConversion {
        video_bitrate: q.image_bitrate()?,
        audio_bitrate: q.audio_bitrate()?,
        height: q.height()?,
        width: q.width()?,
        channels: q.audio_channels()?,
    })
}

const NO_ADDRESS: &str = "Keine Adresse vom Server.";

/// The address of a download from the server of `account`, whatever its kind: the quality levels of Jellyfin/Emby, the
/// original file of Plex (its address carries the `X-Plex-Token`). The Plex lookup reads the title once (the client
/// caches it), so the caller waits for that one answer.
pub fn resolver_for(core: &Core, account: &AccountRef) -> Resolver {
    let server = core.server_for(account).ok();
    let handle = core.handle();
    Arc::new(
        move |id, source, quality, audio| match server.as_ref().ok_or(NO_ADDRESS)? {
            ServerClient::Jellyfin(c) => c
                .download_url(id, source, conversion(quality), audio)
                .map(|u| u.to_string())
                .map_err(|_| NO_ADDRESS.to_owned()),
            ServerClient::Plex(c) => {
                let (tx, rx) = std::sync::mpsc::channel();
                let (c, id, source) = (Arc::clone(c), id.to_owned(), source.map(str::to_owned));
                handle.spawn(async move {
                    let _ = tx.send(
                        MediaServer::download_url(&*c, &id, source.as_deref(), quality, audio)
                            .await,
                    );
                });
                crate::ui_thread::blocking_recv(
                    "plex download address",
                    &rx,
                    Duration::from_secs(30),
                )
                .map_err(|_| NO_ADDRESS.to_owned())?
                .map_err(|_| NO_ADDRESS.to_owned())
            }
        },
    )
}

/// The engines that are running, keyed by (folder, account).
type LiveEngines = HashMap<(PathBuf, String), Arc<Inner>>;

/// The engines that are running, one per (folder, account).
fn live_engines() -> std::sync::MutexGuard<'static, LiveEngines> {
    static LIVE: OnceLock<Mutex<LiveEngines>> = OnceLock::new();
    LIVE.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Debug registry: every engine ever built, weakly, so a check can count the ones that are still open per
/// (folder, account) without relying on the map that `build_with` itself keeps.
fn all_engines() -> std::sync::MutexGuard<'static, Vec<std::sync::Weak<Inner>>> {
    static ALL: OnceLock<Mutex<Vec<std::sync::Weak<Inner>>>> = OnceLock::new();
    ALL.get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// How many engines for (`dir`, `account`) are alive and not retired. Must be 1 while the account is in use and 0
/// after [`shutdown`].
#[doc(hidden)]
pub fn open_engine_count(dir: &Path, account: &str) -> usize {
    let mut all = all_engines();
    all.retain(|w| w.strong_count() > 0);
    all.iter()
        .filter_map(std::sync::Weak::upgrade)
        .filter(|e| e.dir == dir && e.account == account && !e.closed.load(Ordering::SeqCst))
        .count()
}

/// Retires the engine of `account` in `dir` (no-op if none runs).
pub fn shutdown(dir: &Path, account: &str) {
    close_engine(dir, account);
}

/// Retires the engine of `account`, if one runs (see [`Inner::close`]).
fn close_engine(dir: &Path, account: &str) {
    let old = live_engines().remove(&(dir.to_path_buf(), account.to_owned()));
    if let Some(old) = old {
        old.close();
    }
}

fn held_parts() -> &'static Mutex<std::collections::HashSet<PathBuf>> {
    static HELD: OnceLock<Mutex<std::collections::HashSet<PathBuf>>> = OnceLock::new();
    HELD.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

/// The right to write one `.part` file: held for the whole transfer, gone when the transfer ends or is dropped.
struct PartWriter(PathBuf);

impl PartWriter {
    fn try_take(path: &Path) -> Option<Self> {
        let mut held = held_parts().lock().unwrap_or_else(PoisonError::into_inner);
        held.insert(path.to_path_buf())
            .then(|| Self(path.to_path_buf()))
    }
}

impl Drop for PartWriter {
    fn drop(&mut self) {
        held_parts()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
    }
}

type Slot = Mutex<Option<(String, DownloadsVm<Dyn>)>>;
static SHARED: OnceLock<Slot> = OnceLock::new();
static WATCH: OnceLock<()> = OnceLock::new();

/// Starts the one thread that polls the network watcher and tells the current view model when the answer changes
/// (the machine then shows "Wartet auf Netz" and picks the waiting titles up again when the network returns).
fn start_watch() {
    WATCH.get_or_init(|| {
        std::thread::spawn(|| {
            let mut pump = Pump::new();
            let mut pumped: Option<String> = None;
            loop {
                let current = SHARED
                    .get()
                    .and_then(|s| s.lock().unwrap_or_else(PoisonError::into_inner).clone());
                if let Some((key, vm)) = current {
                    if pumped.as_deref() != Some(key.as_str()) {
                        // A rebuilt view model starts online: report again.
                        pump = Pump::new();
                        pumped = Some(key);
                    }
                    pump.poll(&SystemWatcher, &vm);
                }
                std::thread::sleep(Duration::from_secs(4));
            }
        });
    });
}

/// Retires the shared engine when its account is signed out (`only` = that account's key) or when every account is
/// (`None`): the transfers stop and nothing of it writes again, instead of running on with a revoked session.
pub fn retire_shared(only: Option<&str>) {
    let mut slot = SHARED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some((key, _)) = slot.as_ref()
        && only.is_none_or(|k| k == key)
        && let Some((key, _)) = slot.take()
    {
        close_engine(&downloads_dir(), &key);
    }
}

/// The one downloads view model of the running app (rebuilt when the account changes).
pub fn shared(core: &Core, account: &AccountRef) -> DownloadsVm<Dyn> {
    start_watch();
    let key = account.key();
    let mut slot = SHARED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some((k, vm)) = slot.as_ref()
        && *k == key
    {
        catch_up_covers(core, account, vm);
        catch_up_states(core, account, vm);
        return vm.clone();
    }
    // A switch of account retires the engine of the one before: its transfers stop and nothing of it writes again.
    if let Some((old, _)) = slot.take() {
        close_engine(&downloads_dir(), &old);
    }
    let resolver = resolver_for(core, account);
    let vm = build_over(
        downloads_dir(),
        &key,
        core.handle(),
        resolver,
        core.subtitle_lister(account),
        &crate::live::tls_options(&core.settings),
    );
    // The stored "Nur über WLAN" and "Nächste Folge laden" go to the engine (`AppModel.init` does this on the Mac).
    crate::settings_run::push_download_settings(&vm, &*core.settings);
    // The watcher looks every few seconds; an app that starts without a network says so from the first page on.
    let _ = Pump::new().poll(&SystemWatcher, &vm);
    catch_up_covers(core, account, &vm);
    catch_up_states(core, account, &vm);
    *slot = Some((key, vm.clone()));
    vm
}

/// The engine of `account` when it already runs; this never opens one.
fn running(account: &str) -> Option<DownloadsVm<Dyn>> {
    let slot = SHARED.get()?.lock().unwrap_or_else(PoisonError::into_inner);
    slot.as_ref()
        .filter(|(key, _)| key == account)
        .map(|(_, vm)| vm.clone())
}

/// What a series page shows of this device (`SeriesView.episodeRow`): no network at all, and the titles that lie here.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Device {
    pub offline: bool,
    pub done: HashSet<String>,
    /// The finished downloads themselves, for a series page the server gives no episodes for.
    pub loaded: Vec<DownloadItem>,
    /// The folder with the pictures saved beside them.
    pub covers: PathBuf,
}

impl Device {
    /// Offline only the loaded episodes play: the row of any other one recedes and takes no click.
    pub(crate) fn out_of_reach(&self, id: &str) -> bool {
        self.offline && !self.done.contains(id)
    }

    /// The picture saved with the download `id`, cut to `space` pixels (`DownloadManager.image(for:)`).
    pub(crate) fn picture(
        &self,
        cx: &swiftly_ui::Cx,
        id: &str,
        space: (u32, u32),
    ) -> Option<swiftly_ui::ImageId> {
        let item = self.loaded.iter().find(|i| i.id == id)?;
        let file = DownloadItem::image_name(&item.account, id);
        let stamp = file_stamp(&self.covers.join(&file))?;
        saved_picture(cx, &self.covers, &file, stamp, space)
    }
}

/// A number that moves whenever [`device`] may have a new answer.
pub(crate) fn device_version(account: &str) -> u64 {
    running(account).map_or(0, |vm| vm.version().wrapping_add(1))
}

/// [`Device`] for `account`. An account with downloads gets its engine here, as the Mac's app has one from its start: it
/// also hears of a network that goes away. So does one that `may_load`: its page says "Du bist offline" too. For everyone
/// else nothing is opened.
pub(crate) fn device(core: &Core, account: &AccountRef, may_load: bool) -> Device {
    engine_for(core, account, may_load).map_or_else(Device::default, |vm| {
        let loaded: Vec<DownloadItem> = vm
            .entries()
            .into_iter()
            .filter(|i| i.state == swiftly_downloads::DownloadState::Done)
            .collect();
        Device {
            offline: vm.storage().offline,
            done: loaded.iter().map(|i| i.id.clone()).collect(),
            loaded,
            covers: downloads_dir(),
        }
    })
}

/// The engine of `account`: the running one, or a new one when the account has downloads (or `may_load`).
fn engine_for(core: &Core, account: &AccountRef, may_load: bool) -> Option<DownloadsVm<Dyn>> {
    let key = account.key();
    running(&key).or_else(|| {
        let has_some = || read_list(&downloads_dir()).iter().any(|i| i.account == key);
        (may_load || has_some()).then(|| shared(core, account))
    })
}

/// The download of title `id` in whatever state it is (`DownloadManager.entries(for:)`), for the "Laden" field of its page.
pub(crate) fn entry(core: &Core, account: &AccountRef, id: &str) -> Option<DownloadItem> {
    engine_for(core, account, false)?.item(id)
}

/// Deletes the finished download `id` of `account` from this device, as the Downloads page does: no server is asked, and the
/// list, the size and every page that shows it hear of it from the engine.
pub(crate) fn remove(core: &Core, account: &AccountRef, id: &str) {
    if let Some(vm) = engine_for(core, account, false) {
        let _ = vm.send(DownloadsIntent::Delete(vec![id.to_owned()]));
    }
}

/// What a press on a download's ring does (`ringTap`): loading pauses; waiting, paused and failed go on; a finished one stays.
pub(crate) fn ring_press(state: swiftly_vm::RowState, id: &str) -> Option<DownloadsIntent> {
    use swiftly_vm::RowState as S;
    match state {
        S::Loading => Some(DownloadsIntent::Pause(id.to_owned())),
        S::Waiting | S::Paused | S::Failed => Some(DownloadsIntent::Resume(id.to_owned())),
        S::Done => None,
    }
}

/// A number that changes with the file: its length and the moment it was written.
pub(crate) fn file_stamp(path: &Path) -> Option<u64> {
    let m = std::fs::metadata(path).ok()?;
    let at = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64);
    Some(at.wrapping_mul(31).wrapping_add(m.len()))
}

/// The saved picture `file` in `dir`, cut to the shape of `space` in pixels and never squeezed into it. Decoded once and
/// kept with the services (`Cx::kept`), for every page that shows it.
pub(crate) fn saved_picture(
    cx: &swiftly_ui::Cx,
    dir: &Path,
    file: &str,
    stamp: u64,
    space: (u32, u32),
) -> Option<swiftly_ui::ImageId> {
    let name = format!("{file}@{}x{}", space.0, space.1);
    let known = cx.kept.borrow_mut().get(&name, stamp);
    known.or_else(|| {
        let bytes = std::fs::read(dir.join(file)).ok()?;
        let whole = swiftly_images::decode::decode(&bytes, u32::MAX).ok()?;
        let d = crate::hub::fit_fill(&whole, space.0, space.1);
        cx.kept.borrow_mut().put(
            &mut cx.images.borrow_mut(),
            &name,
            stamp,
            (d.width, d.height),
            &d.rgba,
        )
    })
}

/// The poster of title `id` as the Mac's fallback asks for it (`AppModel.posterURL(itemID:)`: the primary picture, 300 high,
/// no tag).
fn bare_poster_address<T: swiftly_net::HttpTransport + 'static>(
    server: &ServerClient<T>,
    id: &str,
) -> Option<String> {
    use swiftly_images::{ImageKind, ImageMetric};
    server
        .image_addresses()?
        .construct(id, ImageKind::Poster, None, ImageMetric::AtMostHigh(300))
        .map(|u| u.to_string())
}

/// The saved covers `items` lack, as (file name, address) pairs: a title's own picture and its series' poster, each once.
/// A title the engine saved nothing for (downloaded before the pictures went along, or the fetch failed) gets the online
/// poster the Mac shows instead (`MacDownloads.imageAddressValue`).
fn missing_covers(
    dir: &Path,
    items: &[DownloadItem],
    address: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for item in items {
        for id in std::iter::once(&item.id).chain(item.series_identifier.as_ref()) {
            let name = DownloadItem::image_name(&item.account, id);
            if dir.join(&name).exists() || out.iter().any(|(n, _)| *n == name) {
                continue;
            }
            if let Some(url) = address(id) {
                out.push((name, url));
            }
        }
    }
    out
}

/// Saves the online poster of every download that has no saved cover (see [`missing_covers`]), in the background. The page
/// reads the file from disk, so the row shows the picture as soon as it is there, and offline from then on too.
fn catch_up_covers(core: &Core, account: &AccountRef, vm: &DownloadsVm<Dyn>) {
    static ASKED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    let Ok(server) = core.server_for(account) else {
        return;
    };
    let dir = downloads_dir();
    let lacking = missing_covers(&dir, &vm.entries(), &|id| bare_poster_address(&server, id));
    let asked = ASKED.get_or_init(Default::default);
    let lacking: Vec<(String, String)> = lacking
        .into_iter()
        .filter(|(name, _)| {
            asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(name.clone())
        })
        .collect();
    if lacking.is_empty() {
        return;
    }
    let tls = crate::live::tls_options(&core.settings);
    core.spawn(async move {
        let http = Net::new(&tls);
        let mut lost = false;
        for (name, url) in lacking {
            // One without an answer: the server is away, the others would only wait for it too.
            lost = lost || fetch_cover(&http, &dir, &name, &url).await == CoverAnswer::Failed;
            if lost {
                // Asked again the next time the page opens, not only after a restart of the app.
                asked
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&name);
            }
        }
    });
}

/// `SWIFTLY_DL_TRACE=1`: one stderr line per event the engine hands to the download machine (address answers, ends of
/// transfers, retries), with a clock, so a proof run shows the real order during an outage.
fn trace(line: impl FnOnce() -> String) {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("SWIFTLY_DL_TRACE").is_some()) {
        eprintln!("dl-trace {:.3} {}", now(), line());
    }
}

/// The stored download list. A damaged `liste.json` is moved aside to `liste.json.broken-<time>` (and logged once)
/// before the list counts as empty, so the next write cannot replace the only copy of the user's downloads.
pub(crate) fn read_list(dir: &Path) -> Vec<DownloadItem> {
    let path = dir.join("liste.json");
    let loaded = load_list(std::fs::read(&path).ok().as_deref());
    if let Some((len, why)) = &loaded.broken {
        let kept = swiftly_atomic::set_aside(&path);
        crate::crash::note_error(
            "download list damaged",
            &format!("{len} bytes: {why}; kept as {kept:?}, started empty"),
        );
    }
    loaded.items
}

/// Whether `account` has a copy of title `id` on this device or one queued or running (the Mac's
/// `downloads.entries(for:) != nil`): such a title offers no "Laden".
pub fn on_device(dir: &Path, account: &str, id: &str) -> bool {
    read_list(dir)
        .iter()
        .any(|i| i.account == account && i.id == id)
}

/// The finished download `id` of `account`: the item and the path of its file.
pub fn finished(dir: &Path, account: &str, id: &str) -> Option<(DownloadItem, PathBuf)> {
    let items = read_list(dir);
    let item = items.into_iter().find(|i| {
        i.account == account && i.id == id && i.state == swiftly_downloads::DownloadState::Done
    })?;
    let path = dir.join(item.file_name());
    path.is_file().then_some((item, path))
}

/// Downloads whose file did not open: they stream from then on, until the app starts again (`playFailed`).
static FILE_FAILED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Notes that the file of title `id` did not open.
pub fn note_file_failed(id: &str) {
    let mut all = FILE_FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    if !all.iter().any(|i| i == id) {
        all.push(id.to_owned());
    }
}

/// The finished download `id` of `account`, as long as its file has not failed to open.
pub fn playable(dir: &Path, account: &str, id: &str) -> Option<(DownloadItem, PathBuf)> {
    let failed = FILE_FAILED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|i| i == id);
    (!failed).then(|| finished(dir, account, id)).flatten()
}

/// A title of `account` was played on this device up to `ticks`: its download keeps the position and the watched mark.
pub fn remember_stop(account: &str, id: &str, ticks: i64) {
    let slot = SHARED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some((_, vm)) = slot.as_ref().filter(|(key, _)| key == account) {
        let vm = vm.clone();
        drop(slot);
        let _ = vm.send(DownloadsIntent::Engine(Box::new(
            Intent::PlaybackRemembered {
                id: id.to_owned(),
                ticks,
                now: now(),
            },
        )));
        return;
    }
    // No engine runs for the account (Downloads was not opened yet): the list itself. The lock keeps one from starting.
    let dir = downloads_dir();
    let mut all = read_list(&dir);
    let Some(item) = all.iter_mut().find(|i| i.account == account && i.id == id) else {
        return;
    };
    *item = item.post_playback(ticks, now());
    if let Ok(bytes) = encode_list(&all) {
        let _ = swiftly_atomic::write(&dir.join("liste.json"), &bytes);
    }
}

/// Brings the downloads up to date with the server (`AppModel.downloadsCatchUp`): first the kept stops go out, then the
/// list takes over what the server says, then what was watched here and the server has not seen. Without an answer
/// everything stays as it is.
fn catch_up_states(core: &Core, account: &AccountRef, vm: &DownloadsVm<Dyn>) {
    static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let ids: Vec<String> = vm.entries().iter().map(|e| e.id.clone()).collect();
    if ids.is_empty() || core.is_scripted() {
        return;
    }
    let key = account.key();
    {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if last
            .as_ref()
            .is_some_and(|(k, at)| *k == key && at.elapsed() < Duration::from_secs(20))
        {
            return;
        }
        *last = Some((key.clone(), Instant::now()));
    }
    let Ok(server) = core.server_for(account) else {
        return;
    };
    let (vm, settings) = (vm.clone(), Arc::clone(&core.settings));
    core.spawn(async move {
        crate::live_play::submit_pending(&server, &settings, &key).await;
        let asked = &server;
        let found = swiftly_vm::follow_fetch(&ids, |query| async move {
            let answer = match asked {
                ServerClient::Jellyfin(c) => c.items(&query).await,
                ServerClient::Plex(c) => MediaServer::items(&**c, &query).await,
            };
            Some(answer.ok()?.items)
        });
        let Some(found) = found.await else { return };
        let states: HashMap<_, _> = found.states.into_iter().collect();
        let unsent = vm.unreported_progress(&key, &states);
        let _ = vm.send(DownloadsIntent::Engine(Box::new(Intent::ServerFollow {
            available: found.available.into_iter().collect(),
            watch_state: states,
        })));
        for report in unsent {
            crate::live_play::keep_stop(&settings, report);
        }
        crate::live_play::submit_pending(&server, &settings, &key).await;
    });
}

// ---- the season sheet of a series ------------------------------------------------------------------------------------

/// Where the seasons and episodes of a series come from (the server; a fake in tests). Calls block.
pub trait SeasonSource: Send + Sync {
    /// The seasons of the series in display order (`None`: the request failed).
    fn seasons(&self, series: &str) -> Option<Vec<swiftly_model::Item>>;
    /// The episodes of one season, with their media sources (`None`: the request failed).
    fn episodes(&self, series: &str, season: &str) -> Option<Vec<swiftly_model::Item>>;
    /// The series itself, with its image tags (`None`: not known; its pictures are then not saved along).
    fn series(&self, _series: &str) -> Option<swiftly_model::Item> {
        None
    }
    /// The address of a picture of `item` (`None`: no server, or it has no such picture).
    fn address(&self, _item: &swiftly_model::Item, _look: Look) -> Option<String> {
        None
    }
}

/// The seasons and episodes of a series from the account's server, whatever its kind (Jellyfin/Emby `Shows/{id}/...`,
/// Plex children), through the core's `MediaServer` path: the same client the file downloads use.
struct ServerSeasons {
    client: Arc<crate::live_server::Server>,
    rt: tokio::runtime::Handle,
}

impl SeasonSource for ServerSeasons {
    fn seasons(&self, series: &str) -> Option<Vec<swiftly_model::Item>> {
        crate::ui_thread::assert_not_ui_thread("season source seasons");
        match &*self.client {
            ServerClient::Jellyfin(c) => self.rt.block_on(c.seasons(series)).ok(),
            ServerClient::Plex(c) => self.rt.block_on(MediaServer::seasons(&**c, series)).ok(),
        }
    }
    fn episodes(&self, series: &str, season: &str) -> Option<Vec<swiftly_model::Item>> {
        crate::ui_thread::assert_not_ui_thread("season source episodes");
        match &*self.client {
            ServerClient::Jellyfin(c) => self.rt.block_on(c.episodes(series, Some(season))).ok(),
            ServerClient::Plex(c) => self
                .rt
                .block_on(MediaServer::episodes(&**c, series, Some(season)))
                .ok(),
        }
    }
    fn series(&self, series: &str) -> Option<swiftly_model::Item> {
        crate::ui_thread::assert_not_ui_thread("season source series");
        self.rt
            .block_on(crate::live_server::item(&self.client, series))
            .ok()
    }
    fn address(&self, item: &swiftly_model::Item, look: Look) -> Option<String> {
        picture_address(&self.client, item, look)
    }
}

enum Msg {
    /// The seasons, and the series item when the server gave it.
    Seasons(
        Option<Vec<swiftly_model::Item>>,
        Option<Box<swiftly_model::Item>>,
    ),
    Episodes(String, Option<Vec<swiftly_model::Item>>),
}

/// What one [`SeasonRead::poll`] asks the host to do with the Downloads page.
#[derive(Default)]
pub struct SeasonPoll {
    /// The seasons are known: open the season sheet with this request (the Downloads page comes first if needed).
    pub open: Option<crate::load_sheets::LoadRequest>,
    /// Seasons that were read (`None`: failed), for `season_loaded`.
    pub loaded: Vec<(String, Option<Vec<swiftly_model::Item>>)>,
    /// Every season has been tried: call `season_finished`.
    pub finished: bool,
    /// The read is over (done, failed or the sheet was closed): drop it.
    pub gone: bool,
}

/// The live feed of `LoadRequest::Season` for one series: reads the seasons, opens the sheet, then answers
/// `season_pending` batches with the episodes of each season.
pub struct SeasonRead {
    source: Arc<dyn SeasonSource>,
    series: swiftly_model::Item,
    account: String,
    anchor: Option<swiftly_layout::Rect>,
    pictures: Pictures,
    tx: std::sync::mpsc::Sender<Msg>,
    rx: std::sync::mpsc::Receiver<Msg>,
    requested: std::collections::HashSet<String>,
    answered: usize,
    opened: bool,
}

/// Starts the read again when "Erneut versuchen" was pressed. The button shows as soon as the first season failed, while
/// others are still on their way: the press waits for that read to end instead of getting lost.
pub fn read_again(
    d: &mut crate::downloads_screen::DownloadsScreen,
    read: &mut Option<SeasonRead>,
    ended: &mut Option<SeasonRead>,
) {
    if read.is_none() && d.take_season_retry() {
        d.season_restarted();
        *read = ended.take().map(SeasonRead::again);
    }
}

impl SeasonRead {
    /// Starts reading the seasons of series `id` off-thread.
    pub fn start(
        source: Arc<dyn SeasonSource>,
        id: &str,
        name: &str,
        account: &str,
        anchor: Option<swiftly_layout::Rect>,
    ) -> SeasonRead {
        let (tx, rx) = std::sync::mpsc::channel();
        let series = swiftly_model::Item {
            id: id.to_owned(),
            name: name.to_owned(),
            ..swiftly_model::Item::default()
        };
        let (src, me, out) = (Arc::clone(&source), id.to_owned(), tx.clone());
        // The seasons and the series item (its image tags) are asked for side by side.
        std::thread::spawn(move || {
            let (seasons, item) = std::thread::scope(|scope| {
                let item = scope.spawn(|| src.series(&me));
                (src.seasons(&me), item.join().ok().flatten())
            });
            let _ = out.send(Msg::Seasons(seasons, item.map(Box::new)));
        });
        let for_pictures = Arc::clone(&source);
        SeasonRead {
            source,
            series,
            account: account.to_owned(),
            anchor,
            pictures: Pictures::new(move |item, look| for_pictures.address(item, look)),
            tx,
            rx,
            requested: Default::default(),
            answered: 0,
            opened: false,
        }
    }

    /// The same read once more for the sheet that is still open ("Erneut versuchen"): every season is asked for again.
    #[must_use]
    pub fn again(mut self) -> SeasonRead {
        while self.rx.try_recv().is_ok() {}
        self.requested.clear();
        self.answered = 0;
        self
    }

    /// Takes what has arrived. `sheet_open` and `pending` (`season_pending` flattened) are the Downloads page's state
    /// before this poll's answers are applied.
    pub fn poll(&mut self, sheet_open: bool, pending: &[String]) -> SeasonPoll {
        let mut out = SeasonPoll::default();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Seasons(Some(seasons), item) => {
                    self.opened = true;
                    // The name the page knew stays; the item brings the image tags.
                    if let Some(item) = item {
                        self.series = swiftly_model::Item {
                            name: self.series.name.clone(),
                            ..*item
                        };
                    }
                    out.open = Some(crate::load_sheets::LoadRequest::Season {
                        account: self.account.clone(),
                        series: Box::new(self.series.clone()),
                        seasons,
                        episodes: std::collections::HashMap::new(),
                        quality_select: true,
                        anchor: self.anchor,
                        pictures: self.pictures.clone(),
                    });
                }
                Msg::Seasons(None, _) => out.gone = true,
                Msg::Episodes(id, list) => {
                    self.answered += 1;
                    out.loaded.push((id, list));
                }
            }
        }
        if out.open.is_some() || !self.opened {
            return out;
        }
        if !sheet_open {
            // The user closed the sheet: late answers fall away.
            out.gone = true;
            return out;
        }
        for id in pending {
            if self.requested.insert(id.clone()) {
                let (src, series, season, tx) = (
                    Arc::clone(&self.source),
                    self.series.id.clone(),
                    id.clone(),
                    self.tx.clone(),
                );
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Episodes(
                        season.clone(),
                        src.episodes(&series, &season),
                    ));
                });
            }
        }
        if pending.iter().all(|p| self.requested.contains(p))
            && self.answered >= self.requested.len()
            && out.loaded.is_empty()
        {
            out.finished = true;
            out.gone = true;
        }
        out
    }
}

/// A season read of series `id` over the server of `account` (`None` without a client).
pub fn season_read(
    core: &Core,
    account: &AccountRef,
    id: &str,
    name: &str,
    anchor: Option<swiftly_layout::Rect>,
) -> Option<SeasonRead> {
    let client = Arc::new(core.server_for(account).ok()?);
    let source = Arc::new(ServerSeasons {
        client,
        rt: core.handle(),
    });
    Some(SeasonRead::start(source, id, name, &account.key(), anchor))
}

// ---- the add sheet of a film ---------------------------------------------------------------------------------------------

/// The add sheet's request for a live title: its size, container, source and audio tracks come from the server's item.
pub fn film_request(
    item: &swiftly_model::Item,
    account: &str,
    now: f64,
    anchor: Option<swiftly_layout::Rect>,
    poster: Option<String>,
) -> crate::load_sheets::LoadRequest {
    let src = swiftly_downloads::item::first_source(item);
    let episode = item.type_.as_deref() == Some("Episode");
    let mut d = DownloadItem::new(
        item.id.clone(),
        account,
        if episode { Art::Episode } else { Art::Film },
        item.name.clone(),
        src.and_then(|s| s.size).unwrap_or(0),
        now,
    );
    if episode {
        // Like the season sheet's rows: the series, its id and the numbers, so the Downloads page files it under its show.
        d.series = item.series_name.clone();
        d.series_identifier = item.series_id.clone();
        d.season = item.parent_index_number;
        d.episode = item.index_number;
    }
    d.runtime_ticks = item.run_time_ticks;
    d.container = src.and_then(|s| s.container.clone());
    d.source = src.and_then(|s| s.id.clone());
    crate::load_sheets::LoadRequest::Add {
        // The bare title: the sheet adds " laden" itself (`MacDownloads.swift:269`).
        title: item.name.clone(),
        // The poster the engine saves along (`DetailView.loadImages`), so the finished row shows its cover.
        images: poster
            .map(|url| HashMap::from([(item.id.clone(), url)]))
            .unwrap_or_default(),
        items: vec![d],
        quality_select: true,
        streams: vec![swiftly_downloads::item::audio_streams(src)],
        anchor,
    }
}

/// The server items for finished files the list lost (`DownloadsVm::orphans().offers`): `offers` are item ids. The items come
/// off-thread and are sent once; ids the server does not know are left out.
pub fn reclaim_read(
    core: &Core,
    account: &AccountRef,
    offers: Vec<String>,
) -> Option<std::sync::mpsc::Receiver<Vec<DownloadItem>>> {
    let client = Arc::new(core.server_for(account).ok()?);
    let key = account.key();
    let (tx, rx) = std::sync::mpsc::channel();
    core.handle().spawn(async move {
        let mut out = Vec::new();
        for id in offers {
            let Ok(item) = crate::live_server::item(&client, &id).await else {
                continue;
            };
            let src = swiftly_downloads::item::first_source(&item);
            let episode = item.type_.as_deref() == Some("Episode");
            let mut d = DownloadItem::new(
                item.id.clone(),
                &key,
                if episode { Art::Episode } else { Art::Film },
                item.name.clone(),
                src.and_then(|s| s.size).unwrap_or(0),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0.0, |t| t.as_secs_f64()),
            );
            if episode {
                d.series = item.series_name.clone();
                d.series_identifier = item.series_id.clone();
                d.season = item.parent_index_number;
                d.episode = item.index_number;
            }
            d.runtime_ticks = item.run_time_ticks;
            d.source = src.and_then(|s| s.id.clone());
            out.push(d);
        }
        let _ = tx.send(out);
    });
    Some(rx)
}

/// The width the series' header image is asked for: what the series page of Downloads needs at 2x
/// (`DownloadSeriesOverviewPage.headerPixel`, the Mac's 62 % hero at its minimum).
const HEADER_PIXELS: i64 = 2016;

/// The address of a picture of `item` on `server` (`AppModel.imageURL`, `headerImageURL`): what the engine fetches along
/// as the saved cover. The image rules are the Mac's (`ImageSelection`).
fn picture_address<T: swiftly_net::HttpTransport + 'static>(
    server: &ServerClient<T>,
    item: &swiftly_model::Item,
    look: Look,
) -> Option<String> {
    use swiftly_images::{ImageKind, ImageMetric, ImageSelection};
    let addresses = server.image_addresses()?;
    match look {
        Look::Poster => ImageSelection::portrait(item, &addresses, 600),
        Look::Header => ImageSelection::header(item, &addresses, HEADER_PIXELS),
        Look::Still => {
            let mark = item.image_tags.as_ref()?.get("Primary")?.clone();
            addresses.construct(
                &item.id,
                ImageKind::Poster,
                Some(&mark),
                ImageMetric::AtMostHigh(220),
            )
        }
    }
    .map(|u| u.to_string())
}

/// The poster address of `item` on `server` (`AppModel.posterURL`): what the engine fetches along as the saved cover.
fn poster_address<T: swiftly_net::HttpTransport + 'static>(
    server: &ServerClient<T>,
    item: &swiftly_model::Item,
) -> Option<String> {
    picture_address(server, item, Look::Poster)
}

/// The live read behind a film's "Laden": the item comes off-thread, then `poll` yields the request once.
pub struct FilmRead {
    rx: std::sync::mpsc::Receiver<Option<crate::load_sheets::LoadRequest>>,
}

impl FilmRead {
    /// A read whose answer the test sends itself.
    #[cfg(test)]
    pub(crate) fn scripted() -> (
        std::sync::mpsc::Sender<Option<crate::load_sheets::LoadRequest>>,
        FilmRead,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        (tx, FilmRead { rx })
    }

    /// Polls: `Ok(Some)` the request, `Ok(None)` not yet, `Err` the read failed (dropped).
    ///
    /// # Errors
    /// The server did not answer for the title.
    #[allow(clippy::result_unit_err)] // the only failure is "the server did not answer"
    pub fn poll(&self) -> Result<Option<crate::load_sheets::LoadRequest>, ()> {
        match self.rx.try_recv() {
            Ok(Some(r)) => Ok(Some(r)),
            Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => Err(()),
            Err(std::sync::mpsc::TryRecvError::Empty) => Ok(None),
        }
    }
}

/// A film read of title `id` over the server of `account` (`None` without a client).
pub fn film_read(
    core: &Core,
    account: &AccountRef,
    id: &str,
    anchor: Option<swiftly_layout::Rect>,
) -> Option<FilmRead> {
    let server = core.server_for(account).ok()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let (id, key) = (id.to_owned(), account.key());
    core.spawn(async move {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        let request = crate::live_server::item(&server, &id).await.ok().map(|i| {
            let poster = if i.type_.as_deref() == Some("Episode") {
                picture_address(&server, &i, Look::Still)
            } else {
                poster_address(&server, &i)
            };
            film_request(&i, &key, now, anchor, poster)
        });
        let _ = tx.send(request);
    });
    Some(FilmRead { rx })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use swiftly_downloads::DownloadState;
    use swiftly_vm::RowState;

    #[test]
    fn a_title_without_a_saved_cover_gets_the_online_poster_once() {
        let dir = crate::testdir::TestDir::new("swiftly-catchup");
        let mut a = DownloadItem::new("e1", "acc", Art::Episode, "Folge 1", 1, 1.0);
        a.series_identifier = Some("s1".into());
        let mut b = DownloadItem::new("e2", "acc", Art::Episode, "Folge 2", 1, 1.0);
        b.series_identifier = Some("s1".into());
        let film = DownloadItem::new("f1", "acc", Art::Film, "Film", 1, 1.0);
        // The film's cover is there already.
        std::fs::write(dir.join(DownloadItem::image_name("acc", "f1")), b"x").unwrap();
        let url = |id: &str| Some(format!("http://s/{id}.jpg"));
        let got = missing_covers(&dir, &[a, b, film], &url);
        let ids: Vec<&str> = got.iter().map(|(_, u)| u.as_str()).collect();
        assert_eq!(
            ids,
            ["http://s/e1.jpg", "http://s/s1.jpg", "http://s/e2.jpg"],
            "each missing picture once, the series poster shared, the film left alone"
        );
        assert_eq!(got[0].0, DownloadItem::image_name("acc", "e1"));
        assert!(missing_covers(&dir, &[], &url).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_transfer_is_worded_in_german_never_with_the_librarys_english() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        // A refused connection: reqwest says "error sending request for url (...)".
        let e = rt
            .block_on(reqwest::Client::new().get("http://127.0.0.1:1/x").send())
            .unwrap_err();
        let english = e.to_string();
        let failure = rt
            .block_on(Net::new(&TlsOptions::default()).get("http://127.0.0.1:1/x"))
            .unwrap_err();
        let said = crate::live::say(&failure);
        assert!(!said.is_empty() && said != english, "{said:?}");
        assert!(!said.contains("error sending request"), "{said:?}");
        assert!(
            !said.contains("127.0.0.1"),
            "an address is no user text: {said:?}"
        );
    }

    #[test]
    fn an_episode_request_files_the_title_under_its_series_and_a_queued_title_is_on_the_device() {
        let item: swiftly_model::Item = serde_json::from_str(
            r#"{"Id":"e9","Name":"Folge","Type":"Episode","SeriesName":"Serie","SeriesId":"s9","ParentIndexNumber":2,"IndexNumber":3,"MediaSources":[{"Id":"src","Container":"mkv","Size":10}]}"#,
        )
        .unwrap();
        let crate::load_sheets::LoadRequest::Add { items, .. } =
            film_request(&item, "acc", 1.0, None, None)
        else {
            panic!("a single title is an Add request");
        };
        let d = &items[0];
        assert_eq!(d.art, Art::Episode);
        assert_eq!(
            (
                d.series.as_deref(),
                d.series_identifier.as_deref(),
                d.season,
                d.episode
            ),
            (Some("Serie"), Some("s9"), Some(2), Some(3))
        );
        // The list on disk: any state counts as "on the device", for that account only.
        let dir = crate::testdir::TestDir::new("swiftly-ondevice");
        assert!(!on_device(&dir, "acc", "e9"));
        let queued = DownloadItem::new("e9", "acc", Art::Episode, "Folge", 1, 1.0);
        std::fs::write(dir.join("liste.json"), encode_list(&[queued]).unwrap()).unwrap();
        assert!(on_device(&dir, "acc", "e9"));
        assert!(!on_device(&dir, "other", "e9"));
        assert!(!on_device(&dir, "acc", "e1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `SeriesView.episodeRow`: with a network every episode plays, without one only those that lie here.
    #[test]
    fn offline_only_the_loaded_episodes_are_in_reach() {
        let done = HashSet::from(["e1".to_owned()]);
        let online = Device {
            offline: false,
            done: done.clone(),
            loaded: Vec::new(),
            covers: PathBuf::new(),
        };
        assert!(!online.out_of_reach("e1") && !online.out_of_reach("e2"));
        let offline = Device {
            offline: true,
            done,
            loaded: Vec::new(),
            covers: PathBuf::new(),
        };
        assert!(!offline.out_of_reach("e1"));
        assert!(offline.out_of_reach("e2"));
    }

    /// The series page draws the picture saved beside a download, and only that title's own.
    #[test]
    fn a_downloaded_episode_shows_its_saved_picture() {
        let dir = std::env::temp_dir().join(format!("swiftly-stills-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut file = Vec::new();
        let mut e = png::Encoder::new(&mut file, 16, 9);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        w.write_image_data(&[200u8; 16 * 9 * 4]).unwrap();
        drop(w);
        std::fs::write(dir.join(DownloadItem::image_name("acc", "e1")), file).unwrap();
        let entry = |id: &str| DownloadItem::new(id, "acc", Art::Episode, "Folge", 1, 1.0);
        let device = Device {
            offline: true,
            done: HashSet::from(["e1".to_owned(), "e2".to_owned()]),
            loaded: vec![entry("e1"), entry("e2")],
            covers: dir.clone(),
        };
        let cx = swiftly_ui::Cx::deterministic();
        let first = device.picture(&cx, "e1", (148, 83));
        assert!(first.is_some());
        assert_eq!(device.picture(&cx, "e1", (148, 83)), first, "read once");
        assert_eq!(device.picture(&cx, "e2", (148, 83)), None, "no file");
        assert_eq!(device.picture(&cx, "e3", (148, 83)), None, "not loaded");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_film_request_carries_size_source_and_audio_of_the_live_item() {
        let item: swiftly_model::Item = serde_json::from_str(
            r#"{"Id":"g1","Name":"Player-Extras","Type":"Movie","RunTimeTicks":120000000,"MediaSources":[{"Id":"srcg1","Container":"mkv","Size":4200,"MediaStreams":[{"Type":"Audio","Codec":"aac","Index":1,"Language":"eng"},{"Type":"Audio","Codec":"ac3","Index":2,"Language":"deu"}]}]}"#,
        )
        .unwrap();
        let crate::load_sheets::LoadRequest::Add {
            title,
            items,
            quality_select,
            streams,
            images,
            ..
        } = film_request(&item, "acc", 5.0, None, Some("http://s/p.jpg".into()))
        else {
            panic!("an add request")
        };
        assert_eq!(title, "Player-Extras", "the sheet adds \" laden\" itself");
        assert!(quality_select);
        assert_eq!(
            (
                items[0].bytes,
                items[0].container.as_deref(),
                items[0].source.as_deref(),
                items[0].account.as_str()
            ),
            (4200, Some("mkv"), Some("srcg1"), "acc")
        );
        assert_eq!(streams[0].len(), 2);
        // The poster goes along, or the finished row has no cover to show.
        assert_eq!(images.get("g1").map(String::as_str), Some("http://s/p.jpg"));
    }

    /// A tiny server for one file with `Range` support; `slow` sends the body in pieces with pauses.
    fn serve(body: Vec<u8>, slow: bool) -> String {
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
                    for piece in slice.chunks(if slow { 20_000 } else { 1 << 20 }) {
                        if s.write_all(piece).is_err() {
                            return;
                        }
                        if slow {
                            std::thread::sleep(Duration::from_millis(60));
                        }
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

    fn wait(vm: &DownloadsVm<Dyn>, what: &str, ok: impl Fn(&DownloadsVm<Dyn>) -> bool) {
        let t = Instant::now();
        while !ok(vm) {
            assert!(t.elapsed() < Duration::from_secs(20), "timeout: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn setup(
        url: String,
        name: &str,
    ) -> (
        tokio::runtime::Runtime,
        crate::testdir::TestDir,
        DownloadsVm<Dyn>,
    ) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = crate::testdir::TestDir::path_only(&format!("swiftly-dl-{name}"));
        let resolver: Resolver = Arc::new(move |_, _, _, _| Ok(url.clone()));
        let vm = build(dir.clone(), "acc", rt.handle().clone(), resolver);
        (rt, dir, vm)
    }

    fn add(vm: &DownloadsVm<Dyn>, id: &str, bytes: i64) {
        vm.send(DownloadsIntent::Start {
            items: vec![item(id, bytes)],
            images: HashMap::new(),
            check_space: false,
        })
        .unwrap();
    }

    /// The server refuses the file at once: the Mac says so in its strip (`DownloadManager.immediateFailed`), here only the
    /// row in Downloads told it. A title that had failed before is not announced again, and the watch ends after 4 s.
    #[test]
    fn a_start_that_fails_at_once_is_said_in_the_strip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v.mkv", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let _ = s.read(&mut [0u8; 4096]);
                let _ = s.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });
        let (_rt, _dir, vm) = setup(url, "fails-at-once");
        let failed = |v: &DownloadsVm<Dyn>| state(v) == Some(RowState::Failed);
        let press = || {
            crate::load_sheets::AddSheet::new(
                "Film".into(),
                vec![item("m1", 1000)],
                HashMap::new(),
                false,
                Vec::new(),
                None,
                None,
            )
            .act("load.go", &vm)
        };
        let _ = crate::desk::take_hints();
        assert_eq!(press(), Some(true));
        assert!(crate::load_sheets::report_failed_starts(0.0) || failed(&vm));
        wait(&vm, "the refusal", failed);
        crate::load_sheets::report_failed_starts(100.0);
        let said = crate::desk::take_hints();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("Der Download ist gescheitert. "));
        assert!(
            !crate::load_sheets::report_failed_starts(200.0),
            "said once"
        );
        press();
        assert!(!crate::load_sheets::report_failed_starts(300.0));
        assert!(crate::desk::take_hints().is_empty());
    }

    /// u2-15: starting a download is a click on the UI thread; the address lookup (Plex waits for the server) must not
    /// run there. The fake resolver is slow and refuses the UI thread the way the real Plex lookup does.
    #[test]
    fn starting_a_download_never_blocks_the_ui_thread() {
        crate::ui_thread::mark_ui_thread();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = crate::testdir::TestDir::path_only("swiftly-dl-ui-thread");
        let url = serve(vec![1u8; 1000], false);
        let resolver: Resolver = Arc::new(move |_, _, _, _| {
            crate::ui_thread::assert_not_ui_thread("slow fake resolver");
            std::thread::sleep(Duration::from_millis(400));
            Ok(url.clone())
        });
        let vm = build(dir.clone(), "acc", rt.handle().clone(), resolver);
        let t = std::time::Instant::now();
        add(&vm, "m1", 1000);
        let took = t.elapsed();
        assert!(
            took < Duration::from_millis(50),
            "Start blocked the UI thread for {took:?}"
        );
        wait(&vm, "done", |v| state(v) == Some(RowState::Done));
    }

    #[test]
    fn a_press_on_the_ring_pauses_resumes_or_leaves_a_finished_copy_alone() {
        use DownloadsIntent as I;
        assert!(matches!(ring_press(RowState::Loading, "m1"), Some(I::Pause(id)) if id == "m1"));
        for state in [RowState::Waiting, RowState::Paused, RowState::Failed] {
            assert!(matches!(ring_press(state, "m1"), Some(I::Resume(id)) if id == "m1"));
        }
        assert!(ring_press(RowState::Done, "m1").is_none());
    }

    fn state(vm: &DownloadsVm<Dyn>) -> Option<RowState> {
        vm.list()
            .rows
            .first()
            .and_then(|r| r.items.first())
            .map(|i| i.state)
    }

    #[test]
    fn downloads_a_file_lists_it_and_deletes_it() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let (_rt, dir, vm) = setup(serve(body.clone(), false), "full");
        add(&vm, "m1", body.len() as i64);
        wait(&vm, "done", |v| state(v) == Some(RowState::Done));
        let file = dir.join(item("m1", 0).file_name());
        assert_eq!(std::fs::read(&file).unwrap(), body);
        assert_eq!(vm.storage().count, 1);
        // The list file is written after the row shows Done: wait for it instead of reading it at once.
        let persisted = |dir: &std::path::Path| read_list(dir);
        wait(&vm, "list file says done", |_| {
            persisted(&dir)
                .first()
                .is_some_and(|d| d.state == DownloadState::Done)
        });
        let listed = persisted(&dir);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].state, DownloadState::Done);
        assert!(finished(&dir, "acc", "m1").is_some());
        vm.send(DownloadsIntent::Delete(vec!["m1".into()])).unwrap();
        wait(&vm, "deleted", |v| v.list().rows.is_empty());
        wait(&vm, "file gone", |_| !file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// L10: the catalogue says 1.5 MB, the stream ends after 139 KB (and a subtitle fetch that did not finish before the
    /// app closed). The title is finished when the stream ends, and after a restart it is a finished row again, not
    /// "Lädt gerade": the start sends the catch-up the Mac sends after its server pass (`sectionsCatchUp`).
    #[test]
    fn a_size_mismatch_and_a_restart_still_leave_a_finished_title() {
        let body: Vec<u8> = (0..139_068u32).map(|i| (i % 251) as u8).collect();
        let (rt, dir, vm) = setup(serve(body.clone(), false), "mismatch");
        add(&vm, "m1", 1_500_000);
        wait(&vm, "done", |v| state(v) == Some(RowState::Done));
        // The app is closed before the subtitle answer arrived: the list keeps `subtitles_pending`.
        wait(&vm, "list file says done", |_| {
            load_list(std::fs::read(dir.join("liste.json")).ok().as_deref())
                .items
                .first()
                .is_some_and(|d| d.state == DownloadState::Done)
        });
        let mut stored = read_list(&dir);
        stored[0].subtitles_pending = true;
        std::fs::write(
            dir.join("liste.json"),
            swiftly_downloads::list::encode_list(&stored).unwrap(),
        )
        .unwrap();
        drop(vm);
        let resolver: Resolver = Arc::new(|_, _, _, _| Err("offline".to_owned()));
        let vm = build(dir.clone(), "acc", rt.handle().clone(), resolver);
        wait(&vm, "finished again after the restart", |v| {
            state(v) == Some(RowState::Done)
        });
        let (item, path) = finished(&dir, "acc", "m1").expect("playable");
        assert_eq!(std::fs::read(path).unwrap(), body);
        assert!(
            !item.subtitles_pending,
            "the pending subtitle fetch ran again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F-432: a return asks once whatever is owed; only silence asks by itself, after 3 s, then 6 s.
    #[test]
    fn owed_subtitles_are_asked_for_on_a_return_and_on_the_schedule() {
        use crate::library_screen::Answer::{Offline, Settled};
        let mut c = CatchUp::new(4);
        assert!(!c.due(4, Settled, 0.0));
        assert!(!c.due(4, Settled, 60_000.0), "nothing is owed");
        assert!(c.due(5, Settled, 61_000.0), "the server is back");
        assert!(!c.due(5, Settled, 62_000.0), "once");
        assert!(!c.due(5, Offline, 63_000.0));
        assert!(!c.due(5, Offline, 65_000.0));
        assert!(c.due(5, Offline, 66_000.0));
        assert!(!c.due(5, Offline, 71_000.0));
        assert!(c.due(5, Offline, 72_000.0));
    }

    #[test]
    fn a_finished_download_takes_its_subtitle_files_along() {
        let body: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
        let cues = b"1\n00:00:01,000 --> 00:00:02,000\nHallo\n".to_vec();
        let (cue_url, media) = (
            serve(cues.clone(), false).replace("v.mkv", "Stream.srt?api_key=x"),
            serve(body.clone(), false),
        );
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = crate::testdir::TestDir::path_only("swiftly-dl-subs");
        let resolver: Resolver = Arc::new(move |_, _, _, _| Ok(media.clone()));
        let lister: SubtitleLister = Arc::new(move |_, _, _| {
            let url = cue_url.clone();
            Box::pin(async move {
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
        let vm = build_with(
            dir.clone(),
            "acc",
            rt.handle().clone(),
            resolver,
            Some(lister),
        );
        add(&vm, "m9", body.len() as i64);
        wait(&vm, "done", |v| state(v) == Some(RowState::Done));
        let file = dir
            .join(item("m9", 0).file_name())
            .with_file_name(item("m9", 0).subtitle_folder_name())
            .join("3.srt");
        let t = Instant::now();
        while !file.is_file() && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            std::fs::read(&file).unwrap_or_default(),
            cues,
            "the subtitle file lies next to the title"
        );
        let t = Instant::now();
        while !file.with_file_name("info.json").is_file() && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let streams = swiftly_vm::subtitle_sidecar::streams(file.parent().unwrap());
        assert_eq!(
            streams[0].language.as_deref(),
            Some("eng"),
            "what the file is is stored with it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pause_then_resume_continues_with_range() {
        // The slow server needs seconds for this body (60 chunks of 60 ms): a short body let a loaded machine finish the
        // download between the first bytes and the Pause intent, which then was rightly rejected as WrongState.
        let body: Vec<u8> = (0..1_200_000u32).map(|i| (i % 253) as u8).collect();
        let (_rt, dir, vm) = setup(serve(body.clone(), true), "pause");
        add(&vm, "m2", body.len() as i64);
        wait(&vm, "some bytes", |v| {
            v.list()
                .rows
                .first()
                .and_then(|r| r.progress)
                .is_some_and(|p| p > 0.0)
        });
        vm.send(DownloadsIntent::Pause("m2".into())).unwrap();
        wait(&vm, "paused", |v| state(v) == Some(RowState::Paused));
        let name = item("m2", 0).file_name();
        let kept = std::fs::metadata(dir.join(format!("{name}.part")))
            .unwrap()
            .len();
        assert!(kept > 0 && (kept as usize) < body.len(), "kept {kept}");
        vm.send(DownloadsIntent::Resume("m2".into())).unwrap();
        wait(&vm, "done", |v| state(v) == Some(RowState::Done));
        assert_eq!(std::fs::read(dir.join(name)).unwrap(), body);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The free space is the real figure of the volume, never the "plenty" stand-in (it read "2,31 EB" on Windows).
    #[test]
    fn free_space_is_the_volume_figure_not_the_stand_in() {
        let dir = crate::testdir::TestDir::path_only("swiftly-free-space-probe");
        let free = free_bytes(&dir);
        assert!(free > 0, "{free}");
        assert!(free < i64::MAX / 4, "stand-in value: {free}");
    }
}
