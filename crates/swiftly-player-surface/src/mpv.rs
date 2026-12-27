//! The libmpv engine for Windows and Linux (and the Mac when mpv is installed).
//!
//! libmpv is loaded at run time (`libmpv-2.dll`, `libmpv.so.2`, `libmpv.dylib`, or the path in `SWIFTLY_LIBMPV`), so the
//! crate builds without any mpv files. Video goes through the render API with the software renderer (`MPV_RENDER_API_TYPE_SW`):
//! the host asks for a frame at the size it wants and gets RGBA. This is the last rung of the G3 ladder and the one that
//! works on every GPU. Neither way draws on the UI thread: the software renderer runs on the render pump's thread
//! (`crate::pump`), and the GPU way (`crate::mpv_gl`, Linux) draws with libmpv's OpenGL renderer into DMA-bufs the host
//! samples. [`MpvEngine::new`] is the software way (tests, tools), [`MpvEngine::new_with`] may pick the GPU way.
#![allow(unsafe_code)]

use crate::pump::{RenderPump, Renderer, WakeSlot, Waker};
use crate::translate::{self, EofGate, EofInput, LineMirror, ParsedTracks};
use crate::{
    AudioDevice, Capabilities, DisplayHints, FrameBuffer, FrameDelivery, FrameStatus,
    SurfaceEngine, VideoStats, VideoSurface,
};
use libloading::Library;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, EngineState, PictureMode, PipCmd, PlaybackEngine, Rect, SubtitleRoute,
    SubtitleTextStyle,
};
use swiftly_playback::letterbox::{self, BarFinder, LetterboxBars, PictureZoom};
use swiftly_rules::buffer_level::BufferLevel;

// ---- the C API -----------------------------------------------------------------------------------------------------

#[repr(C)]
pub(crate) struct RenderParam {
    pub(crate) kind: c_int,
    pub(crate) data: *mut c_void,
}

#[repr(C)]
struct Event {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct EventEndFile {
    reason: c_int,
    error: c_int,
}

const EV_NONE: c_int = 0;
const EV_SHUTDOWN: c_int = 1;
const EV_START_FILE: c_int = 6;
const EV_END_FILE: c_int = 7;
const EV_FILE_LOADED: c_int = 8;
const EV_SEEK: c_int = 20;
const EV_PLAYBACK_RESTART: c_int = 21;
const EV_PROPERTY_CHANGE: c_int = 22;
/// `mpv_node`: a value of any kind; `format` says which field of the union counts.
#[repr(C)]
struct MpvNode {
    u: MpvNodeValue,
    format: c_int,
}

#[repr(C)]
union MpvNodeValue {
    int64: i64,
    list: *mut MpvNodeList,
    bytes: *mut MpvByteArray,
}

#[repr(C)]
struct MpvNodeList {
    num: c_int,
    values: *mut MpvNode,
    keys: *mut *mut c_char,
}

#[repr(C)]
struct MpvByteArray {
    data: *mut c_void,
    size: usize,
}

const FMT_NODE_MAP: c_int = 8;
const FMT_BYTE_ARRAY: c_int = 9;
const FMT_NONE: c_int = 0;
const FMT_STRING: c_int = 1;
const FMT_FLAG: c_int = 3;
const FMT_INT64: c_int = 4;
const FMT_DOUBLE: c_int = 5;
const END_EOF: c_int = 0;
const END_ERROR: c_int = 4;
pub(crate) const RP_API_TYPE: c_int = 1;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const RP_OPENGL_INIT_PARAMS: c_int = 2;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const RP_OPENGL_FBO: c_int = 3;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const RP_FLIP_Y: c_int = 4;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const RP_DRM_DISPLAY_V2: c_int = 16;
pub(crate) const RP_BLOCK_FOR_TARGET_TIME: c_int = 12;
const RP_SW_SIZE: c_int = 17;
const RP_SW_FORMAT: c_int = 18;
const RP_SW_STRIDE: c_int = 19;
const RP_SW_POINTER: c_int = 20;
pub(crate) const UPDATE_FRAME: u64 = 1;

type FnCreate = unsafe extern "C" fn() -> *mut c_void;
type FnHandle = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnDestroy = unsafe extern "C" fn(*mut c_void);
type FnSetStr = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type FnGetStr = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char;
type FnGet = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnCommand = unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int;
type FnCommandRet = unsafe extern "C" fn(*mut c_void, *mut *const c_char, *mut MpvNode) -> c_int;
type FnFreeNode = unsafe extern "C" fn(*mut MpvNode);
type FnObserve = unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int) -> c_int;
type FnWait = unsafe extern "C" fn(*mut c_void, c_double) -> *mut Event;
type FnRcCreate = unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut RenderParam) -> c_int;
type FnRcRender = unsafe extern "C" fn(*mut c_void, *mut RenderParam) -> c_int;
type FnRcUpdate = unsafe extern "C" fn(*mut c_void) -> u64;
type FnRcFree = unsafe extern "C" fn(*mut c_void);
type FnRcSetCb =
    unsafe extern "C" fn(*mut c_void, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
type FnErr = unsafe extern "C" fn(c_int) -> *const c_char;
type FnVersion = unsafe extern "C" fn() -> u64;

/// The functions we use, resolved once. The library stays loaded as long as this value lives.
pub(crate) struct Api {
    create: FnCreate,
    initialize: FnHandle,
    terminate_destroy: FnDestroy,
    set_option_string: FnSetStr,
    set_property_string: FnSetStr,
    get_property_string: FnGetStr,
    get_property: FnGet,
    free: FnFree,
    command: FnCommand,
    /// `mpv_command_ret` and `mpv_free_node_contents`: only for "Zoomen", so a libmpv without them still plays.
    command_ret: Option<(FnCommandRet, FnFreeNode)>,
    observe: FnObserve,
    wait_event: FnWait,
    rc_create: FnRcCreate,
    rc_render: FnRcRender,
    rc_update: FnRcUpdate,
    rc_free: FnRcFree,
    rc_set_cb: FnRcSetCb,
    set_wakeup: FnRcSetCb,
    error_string: FnErr,
    version: FnVersion,
    _lib: Library,
}

impl Api {
    fn load() -> Result<Api, String> {
        let names: Vec<String> = match std::env::var("SWIFTLY_LIBMPV") {
            Ok(p) if !p.is_empty() => vec![p],
            _ => [
                "libmpv-2.dll",
                "libmpv.so.2",
                "libmpv.so",
                "libmpv.so.1",
                "libmpv.2.dylib",
                "libmpv.dylib",
                "/opt/homebrew/lib/libmpv.dylib",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        };
        let mut last = String::from("no candidate");
        let lib = names
            .iter()
            .find_map(|n| match unsafe { Library::new(n) } {
                Ok(l) => Some(l),
                Err(e) => {
                    last = format!("{n}: {e}");
                    None
                }
            })
            .ok_or_else(|| format!("libmpv not found ({last}); set SWIFTLY_LIBMPV to its path"))?;
        macro_rules! sym {
            ($name:literal) => {
                *unsafe { lib.get($name) }
                    .map_err(|e| format!("libmpv lacks {}: {e}", String::from_utf8_lossy($name)))?
            };
        }
        Ok(Api {
            create: sym!(b"mpv_create\0"),
            initialize: sym!(b"mpv_initialize\0"),
            terminate_destroy: sym!(b"mpv_terminate_destroy\0"),
            set_option_string: sym!(b"mpv_set_option_string\0"),
            set_property_string: sym!(b"mpv_set_property_string\0"),
            get_property_string: sym!(b"mpv_get_property_string\0"),
            get_property: sym!(b"mpv_get_property\0"),
            free: sym!(b"mpv_free\0"),
            command: sym!(b"mpv_command\0"),
            command_ret: unsafe {
                match (
                    lib.get::<FnCommandRet>(b"mpv_command_ret\0"),
                    lib.get::<FnFreeNode>(b"mpv_free_node_contents\0"),
                ) {
                    (Ok(command), Ok(free)) => Some((*command, *free)),
                    _ => None,
                }
            },
            observe: sym!(b"mpv_observe_property\0"),
            wait_event: sym!(b"mpv_wait_event\0"),
            rc_create: sym!(b"mpv_render_context_create\0"),
            rc_render: sym!(b"mpv_render_context_render\0"),
            rc_update: sym!(b"mpv_render_context_update\0"),
            rc_free: sym!(b"mpv_render_context_free\0"),
            rc_set_cb: sym!(b"mpv_render_context_set_update_callback\0"),
            set_wakeup: sym!(b"mpv_set_wakeup_callback\0"),
            error_string: sym!(b"mpv_error_string\0"),
            version: sym!(b"mpv_client_api_version\0"),
            _lib: lib,
        })
    }

    fn err(&self, code: c_int) -> String {
        let p = unsafe { (self.error_string)(code) };
        if p.is_null() {
            format!("mpv error {code}")
        } else {
            unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
        }
    }
}

/// The render functions of libmpv a render thread needs, by value (they stay valid while the engine's `Api` lives).
#[derive(Clone, Copy)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) struct RcApi {
    pub(crate) create: FnRcCreate,
    pub(crate) render: FnRcRender,
    pub(crate) update: FnRcUpdate,
    pub(crate) free: FnRcFree,
    pub(crate) set_cb: FnRcSetCb,
}

impl Api {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(crate) fn rc(&self) -> RcApi {
        RcApi {
            create: self.rc_create,
            render: self.rc_render,
            update: self.rc_update,
            free: self.rc_free,
            set_cb: self.rc_set_cb,
        }
    }
}

// ---- audio output choice ---------------------------------------------------------------------------------------------

/// The `ao` list for libmpv, or `None` to leave libmpv's own order alone.
///
/// libmpv tries PipeWire first. With no PipeWire socket in reach (a container, a bare session, a test box) that
/// attempt fails inside libpipewire and about one run in twenty hangs for good in `pw_thread_loop_stop`. So PipeWire
/// is only tried when its socket (or `PIPEWIRE_REMOTE`) exists; PulseAudio only when its socket (or `PULSE_SERVER`)
/// does; ALSA and the silent output always stay as the way out, so playback never fails for want of a sound server.
fn audio_output_list(
    env: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<&'static str> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let set = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    let sockets = |name: &str, dirs: &[&str]| {
        dirs.iter()
            .filter_map(|d| env(d))
            .filter(|d| !d.is_empty())
            .any(|d| exists(&Path::new(&d).join(name)))
    };
    if set("PIPEWIRE_REMOTE") || sockets("pipewire-0", &["PIPEWIRE_RUNTIME_DIR", "XDG_RUNTIME_DIR"])
    {
        return None;
    }
    if set("PULSE_SERVER") || sockets("pulse/native", &["XDG_RUNTIME_DIR"]) {
        return Some("pulse,alsa,null");
    }
    Some("alsa,null")
}

/// The ALSA device to open when [`audio_output_list`] left ALSA as the first choice (no sound server in reach).
///
/// ALSA's `default` device is the PipeWire plugin on a PipeWire system (`pcm.!default` in 50-pipewire.conf), so "alsa"
/// with no PipeWire socket still starts libpipewire's thread loop, and that loop loses its stop wake-up now and then:
/// `mpv-close` waits for ever on the `alsa-pipewire` thread (measured 2026-11-29: 2 of 600 closes under load, both
/// abandoned after [`CLOSE_LIMIT`], threads and descriptors never freed). `sysdefault` is the hardware default
/// card without that plugin, so no PipeWire thread exists to hang.
fn alsa_device_for(list: &str) -> Option<&'static str> {
    (list == "alsa,null").then_some("alsa/sysdefault")
}

/// How many engines were left behind because their close did not finish ([`CLOSE_LIMIT`]). Each one still holds its
/// threads and handles (about forty descriptors); a stuck audio output repeats, so after [`ABANDON_LIMIT`] of them every
/// new engine plays through the silent output instead of trying that audio stack again.
static ABANDONED: AtomicUsize = AtomicUsize::new(0);
/// Set when starting an engine hung once: the retry (and every later engine) uses the silent output.
static FORCE_NULL_AUDIO: AtomicBool = AtomicBool::new(false);
/// Abandoned engines after which the audio stack counts as broken.
const ABANDON_LIMIT: usize = 2;
/// How long creating an engine may take before it counts as hung (a normal start is well under a second).
const START_LIMIT: Duration = Duration::from_secs(6);

/// Whether new engines must use the silent output: the audio stack hung a start, or left engines behind on close.
fn silent_audio_needed(forced: bool, abandoned: usize) -> bool {
    forced || abandoned >= ABANDON_LIMIT
}

/// Runs `work` on its own thread and waits at most `limit` for the answer; `None` when it did not come in time (the
/// thread is left to finish by itself and its result is dropped). The caller never blocks for good on libmpv or the
/// audio stack below it.
fn bounded<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("mpv-start".into())
        .spawn(move || {
            let _ = tx.send(work());
        })
        .ok()?;
    rx.recv_timeout(limit).ok()
}

/// Sets a property on a handle from any thread (libmpv's client API is thread-safe).
pub(crate) fn set_prop_raw(api: &Api, handle: usize, k: &str, v: &str) -> bool {
    let (k, v) = (cstr(k), cstr(v));
    unsafe { (api.set_property_string)(handle as *mut c_void, k.as_ptr(), v.as_ptr()) >= 0 }
}

/// Applies the stored subtitle look at the picture size `out_w x out_h` (libass sizes and margins are relative to it).
pub(crate) fn apply_style_raw(
    api: &Api,
    handle: usize,
    style: &Mutex<Option<SubtitleTextStyle>>,
    out_w: u32,
    out_h: u32,
) {
    let Some(style) = lock(style).clone() else {
        return;
    };
    for (k, v) in translate::text_options(&style, out_w, out_h) {
        set_prop_raw(api, handle, k, &v);
    }
}

/// libmpv's wake-up callback: events wait in its queue.
unsafe extern "C" fn mpv_wakeup_callback(user: *mut c_void) {
    // `user` is the engine's `WakeSlot`, alive until `Drop` clears the callback.
    let wake = unsafe { &*user.cast::<WakeSlot>() };
    wake.fire();
}

/// libmpv's update callback of the software way: wakes the render pump (it only sets a flag).
unsafe extern "C" fn sw_update_callback(user: *mut c_void) {
    // `user` is the pump's shared state, alive until the callback is cleared in `Drop`.
    let shared = unsafe { &*user.cast::<crate::pump::Shared>() };
    shared.notify();
}

/// Work an event asks for that calls into libmpv and so waits for the player core: opening a file keeps the core busy
/// for a while (decoder, video output), and a call made then held the UI thread for over 100 ms. These run on the
/// worker thread; the UI thread only reads the event queue (`mpv_wait_event` with no timeout never waits).
enum Job {
    /// A new file started: it plays (keep-open leaves mpv paused on the last frame of the previous one).
    StartFile,
    /// The file is loaded: add the external subtitles, then the subtitle look.
    FileLoaded(Vec<translate::PendingSub>, u32, u32),
    TrackList,
    VideoParams,
    /// Read the burnt-in bars from the picture on screen, for the title with this number.
    Bars(u64),
    /// Show the picture zoomed like this.
    Zoom(PictureZoom),
}

/// The libmpv properties of a zoom (`video-zoom` counts in powers of two, `video-pan-y` in heights of the scaled picture).
/// ASS lines keep to the part on screen while some of the picture is cut away.
fn zoom_props(z: PictureZoom) -> [(&'static str, String); 3] {
    [
        ("video-zoom", format!("{:.6}", z.scale.log2())),
        ("video-pan-y", format!("{:.6}", z.shift)),
        (
            "sub-ass-force-margins",
            if z.scale > 1.0 { "yes" } else { "no" }.to_owned(),
        ),
    ]
}

/// Makes libmpv place the picture anew after its zoom or its cut changed. Its video output looks at the options only between
/// two pictures and takes a value that went there and back in the meantime for unchanged, while the renderer may have drawn
/// the new frame size with the value in between and keeps it. A name no output of ours uses (`screen-name`) that is never
/// the same twice always counts as a change, and with it every option is read again.
fn place_anew(api: &Api, handle: usize) {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    set_prop_raw(api, handle, "screen-name", &n.to_string());
}

struct Worker {
    api: Arc<Api>,
    handle: usize,
    st: Arc<Mutex<State>>,
    style: Arc<Mutex<Option<SubtitleTextStyle>>>,
    /// Bumped for every new file: a subtitle thread of an older file stops when it sees another number.
    generation: Arc<AtomicUsize>,
    /// Local copies handed to `sub-add`, removed with the next file's subtitles and when the player thread ends.
    temp: Arc<Mutex<Vec<std::path::PathBuf>>>,
}

/// What became of one external subtitle address before `sub-add`.
enum Chained {
    /// The cue ends were closed (or the text was re-encoded): add this local file.
    Local(String),
    /// Not text we read ourselves, or nothing to change: add the address as it is.
    Original,
    /// The address did not answer in time (or the file is gone): adding it would only make libmpv wait too.
    Skip,
}

enum Fetched {
    /// The decoded text and whether the bytes already were UTF-8.
    Text((String, bool)),
    Failed,
    TimedOut,
}

impl Worker {
    fn get_string(&self, k: &str) -> Option<String> {
        let k = cstr(k);
        let p = unsafe { (self.api.get_property_string)(self.handle as *mut c_void, k.as_ptr()) };
        if p.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { (self.api.free)(p.cast()) };
        Some(s)
    }

    /// The brightest value of every row of the picture on screen, without subtitles.
    fn picture_rows(&self) -> Option<Vec<u8>> {
        let (command, free) = self.api.command_ret?;
        let owned = [cstr("screenshot-raw"), cstr("video")];
        let mut args = [owned[0].as_ptr(), owned[1].as_ptr(), std::ptr::null()];
        let mut node = MpvNode {
            u: MpvNodeValue { int64: 0 },
            format: FMT_NONE,
        };
        let rc = unsafe { command(self.handle as *mut c_void, args.as_mut_ptr(), &raw mut node) };
        if rc < 0 {
            return None;
        }
        // The node stays valid until `free`; `rows_of_node` copies what it needs.
        let rows = unsafe { rows_of_node(&node) };
        unsafe { free(&raw mut node) };
        rows
    }

    /// Reads an http(s) sidecar once (through a second silent libmpv handle with `stream-dump`, so the player needs no
    /// HTTP client and keeps its headers and proxies) and hands it over as a UTF-8 local file when its bytes were
    /// not UTF-8. `Original` when the address can be added as is, `Skip` when the read timed out. The chain rule
    /// (no blank frame in a short gap) is not applied here: the engine does it for every track (`sub-fix-timing`).
    fn chained_sub(&self, url: &str, generation: usize) -> Chained {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Chained::Original;
        }
        let (text, raw_utf8) = match self.fetch_text(url, generation) {
            Fetched::Text(t) => t,
            Fetched::Failed => return Chained::Original,
            Fetched::TimedOut => return Chained::Skip,
        };
        if raw_utf8 {
            return Chained::Original;
        }
        let chained = text;
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let ext = if chained.contains("WEBVTT") {
            "vtt"
        } else {
            "srt"
        };
        let path = std::env::temp_dir().join(format!(
            "swiftly-subchain-{}-{}.{ext}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        if std::fs::write(&path, chained).is_err() {
            return Chained::Original;
        }
        let Some(shown) = path.to_str().map(str::to_owned) else {
            return Chained::Original;
        };
        // Removed with the next file's subtitles and when the player thread ends: no temp files are left behind.
        lock(&self.temp).push(path);
        Chained::Local(shown)
    }

    /// The text behind `url`, dumped by a throwaway libmpv handle (no video, no audio, no config, 15 s at most).
    fn fetch_text(&self, url: &str, generation: usize) -> Fetched {
        const LIMIT: Duration = Duration::from_secs(15);
        // One path per read: the subtitle files are fetched in parallel.
        static DUMPS: AtomicUsize = AtomicUsize::new(0);
        let dump = std::env::temp_dir().join(format!(
            "swiftly-subdump-{}-{}-{}",
            std::process::id(),
            self.handle,
            DUMPS.fetch_add(1, Ordering::Relaxed)
        ));
        let h = unsafe { (self.api.create)() };
        if h.is_null() {
            return Fetched::Failed;
        }
        let set = |k: &str, v: &str| {
            let (k, v) = (cstr(k), cstr(v));
            unsafe { (self.api.set_option_string)(h, k.as_ptr(), v.as_ptr()) };
        };
        for (k, v) in [
            ("config", "no"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("vo", "null"),
            ("ao", "null"),
            ("idle", "yes"),
            ("terminal", "no"),
        ] {
            set(k, v);
        }
        let Some(dump_path) = dump.to_str() else {
            unsafe { (self.api.terminate_destroy)(h) };
            return Fetched::Failed;
        };
        set("stream-dump", dump_path);
        if let Some(headers) = self.get_string("http-header-fields")
            && !headers.is_empty()
        {
            set("http-header-fields", &headers);
        }
        let mut text = Fetched::Failed;
        if unsafe { (self.api.initialize)(h) } >= 0 {
            let args = [cstr("loadfile"), cstr(url)];
            let mut ptrs: Vec<*const c_char> = args.iter().map(|c| c.as_ptr()).collect();
            ptrs.push(std::ptr::null());
            if unsafe { (self.api.command)(h, ptrs.as_mut_ptr()) } >= 0 {
                let started = std::time::Instant::now();
                text = Fetched::TimedOut;
                while started.elapsed() < LIMIT {
                    if self.generation.load(Ordering::SeqCst) != generation {
                        text = Fetched::Failed;
                        break;
                    }
                    let ev = unsafe { (self.api.wait_event)(h, 0.2) };
                    if ev.is_null() {
                        continue;
                    }
                    let id = unsafe { (*ev).id };
                    if id == EV_END_FILE || id == EV_SHUTDOWN {
                        text = std::fs::read(&dump).map_or(Fetched::Failed, |b| {
                            let utf8 = std::str::from_utf8(&b).is_ok();
                            Fetched::Text((swiftly_playback::subtitle_cues::decode_text(&b), utf8))
                        });
                        break;
                    }
                }
            }
        }
        unsafe { (self.api.terminate_destroy)(h) };
        std::fs::remove_file(&dump).ok();
        text
    }

    /// The same worker for a subtitle thread (they share the libmpv handle, which is thread-safe).
    fn twin(&self) -> Worker {
        Worker {
            api: Arc::clone(&self.api),
            handle: self.handle,
            st: Arc::clone(&self.st),
            style: Arc::clone(&self.style),
            generation: Arc::clone(&self.generation),
            temp: Arc::clone(&self.temp),
        }
    }

    /// Adds the external subtitle files, each on its own thread, so a dead address delays only its own file (not the
    /// 15 s read timeout of every file after it). Runs on its own thread: an address that answers slowly or never
    /// must not hold back the track list or the picture size (the main worker keeps serving those). Each file's
    /// engine id (`EXTERNAL_BASE` + its place in the list the core handed over) is written down BEFORE `sub-add`,
    /// keyed by the name libmpv will report (`external-filename`): a file that fails to load leaves its id unused
    /// instead of shifting the later ones, and the order the files finish in does not matter.
    fn add_subs(&self, subs: Vec<translate::PendingSub>, w: u32, h: u32, generation: usize) {
        let mut files: Vec<std::thread::JoinHandle<()>> = Vec::new();
        for (place, sub) in subs.into_iter().enumerate() {
            let twin = self.twin();
            let spawned = std::thread::Builder::new()
                .name("mpv-sub".into())
                .spawn(move || twin.add_sub(place, &sub, generation));
            if let Ok(t) = spawned {
                files.push(t);
            }
        }
        for t in files {
            t.join().ok();
        }
        if self.generation.load(Ordering::SeqCst) == generation {
            apply_style_raw(&self.api, self.handle, &self.style, w, h);
        }
    }

    fn add_sub(&self, place: usize, sub: &translate::PendingSub, generation: usize) {
        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        // Text subtitles come back with short gaps closed (the core's chain rule) and as UTF-8; anything
        // else, or a failed read, is added from its address as before.
        let chained = self.chained_sub(&sub.url, generation);
        let source = match &chained {
            Chained::Local(path) => path.as_str(),
            Chained::Original => sub.url.as_str(),
            Chained::Skip => return,
        };
        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        lock(&self.st)
            .external_files
            .push((source.to_owned(), translate::EXTERNAL_BASE + place as i64));
        let mut args = vec!["sub-add", source, "auto"];
        if let Some(n) = sub.title.as_deref() {
            args.push(n);
        }
        if let Some(l) = sub.language.as_deref() {
            if args.len() == 3 {
                args.push("external");
            }
            args.push(l);
        }
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command)(self.handle as *mut c_void, ptrs.as_mut_ptr()) };
    }

    fn run(self, rx: std::sync::mpsc::Receiver<Job>) {
        let mut threads: Vec<std::thread::JoinHandle<()>> = Vec::new();
        while let Ok(job) = rx.recv() {
            match job {
                Job::StartFile => {
                    self.generation.fetch_add(1, Ordering::SeqCst);
                    set_prop_raw(&self.api, self.handle, "pause", "no");
                }
                Job::FileLoaded(subs, w, h) => {
                    let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
                    for old in lock(&self.temp).drain(..) {
                        std::fs::remove_file(old).ok();
                    }
                    lock(&self.st).external_files.clear();
                    threads.retain(|t| !t.is_finished());
                    if !subs.is_empty() {
                        let twin = self.twin();
                        if let Ok(t) = std::thread::Builder::new()
                            .name("mpv-subs".into())
                            .spawn(move || twin.add_subs(subs, w, h, generation))
                        {
                            threads.push(t);
                        }
                    }
                    apply_style_raw(&self.api, self.handle, &self.style, w, h);
                }
                Job::TrackList => {
                    if let Some(json) = self.get_string("track-list") {
                        let known = lock(&self.st).external_files.clone();
                        let t = translate::parse_tracks_known(&json, &known);
                        let mut s = lock(&self.st);
                        s.events.push(t.event());
                        s.tracks = t;
                    }
                }
                Job::VideoParams => {
                    if let Some(json) = self.get_string("video-params") {
                        let mut s = lock(&self.st);
                        let hints = translate::parse_hints(&json, s.fps);
                        if let Some((w, h)) = hints.size
                            && s.video_size != Some((f64::from(w), f64::from(h)))
                        {
                            s.video_size = Some((f64::from(w), f64::from(h)));
                            s.events.push(EngineEvent::VideoSize {
                                width: f64::from(w),
                                height: f64::from(h),
                            });
                        }
                        s.hints = hints;
                    }
                }
                Job::Bars(title) => {
                    let rows = self.picture_rows();
                    let mut s = lock(&self.st);
                    // The picture may be the last one of a title that is gone.
                    if s.title == title {
                        s.finder.add(rows.as_deref());
                    }
                }
                Job::Zoom(z) => {
                    for (k, v) in zoom_props(z) {
                        set_prop_raw(&self.api, self.handle, k, &v);
                    }
                    place_anew(&self.api, self.handle);
                }
            }
        }
        // The queue is closed: stop the subtitle threads (they check the number between files and while reading).
        self.generation.fetch_add(1, Ordering::SeqCst);
        for t in threads {
            let _ = t.join();
        }
        for old in lock(&self.temp).drain(..) {
            std::fs::remove_file(old).ok();
        }
    }
}

/// The rows of the picture `screenshot-raw` answered with: a map of `w`, `h`, `stride` and `data` (four bytes a pixel,
/// blue first).
///
/// # Safety
/// `node` must be a node libmpv filled and that was not freed yet.
unsafe fn rows_of_node(node: &MpvNode) -> Option<Vec<u8>> {
    if node.format != FMT_NODE_MAP {
        return None;
    }
    let list = unsafe { node.u.list.as_ref() }?;
    let (mut w, mut h, mut stride, mut data) = (0i64, 0i64, 0i64, None);
    for i in 0..usize::try_from(list.num).ok()? {
        let (key, value) = unsafe { (CStr::from_ptr(*list.keys.add(i)), &*list.values.add(i)) };
        match (key.to_bytes(), value.format) {
            (b"w", FMT_INT64) => w = unsafe { value.u.int64 },
            (b"h", FMT_INT64) => h = unsafe { value.u.int64 },
            (b"stride", FMT_INT64) => stride = unsafe { value.u.int64 },
            (b"data", FMT_BYTE_ARRAY) => data = unsafe { value.u.bytes.as_ref() },
            _ => {}
        }
    }
    let data = data.filter(|d| !d.data.is_null())?;
    let pixels = unsafe { std::slice::from_raw_parts(data.data.cast::<u8>(), data.size) };
    // A picture stored upside down has a negative stride: not read.
    letterbox::rows(
        pixels,
        usize::try_from(w).ok()?,
        usize::try_from(h).ok()?,
        usize::try_from(stride).ok()?,
    )
}

/// The software renderer behind the render pump: `mpv_render_context_render(sw)` into the pump's buffer.
struct SwRenderer {
    api: Arc<Api>,
    ctx: usize,
    handle: usize,
    style: Arc<Mutex<Option<SubtitleTextStyle>>>,
    st: Arc<Mutex<State>>,
}

impl Renderer for SwRenderer {
    fn frame_due(&mut self) -> bool {
        (unsafe { (self.api.rc_update)(self.ctx as *mut c_void) } & UPDATE_FRAME) != 0
    }

    fn resized(&mut self, width: u32, height: u32) {
        lock(&self.st).last_size = (width, height);
        apply_style_raw(&self.api, self.handle, &self.style, width, height);
    }

    fn render(&mut self, width: u32, height: u32, rgba: &mut [u8], skip_alpha: bool) -> bool {
        let mut size: [c_int; 2] = [width as c_int, height as c_int];
        let format = cstr("rgb0");
        // The pump has its own thread: mpv need not sleep inside render until the frame's display time either.
        let mut block: c_int = 0;
        let mut stride: usize = width as usize * 4;
        let mut params = [
            RenderParam {
                kind: RP_BLOCK_FOR_TARGET_TIME,
                data: std::ptr::from_mut(&mut block).cast(),
            },
            RenderParam {
                kind: RP_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            RenderParam {
                kind: RP_SW_FORMAT,
                data: format.as_ptr().cast_mut().cast(),
            },
            RenderParam {
                kind: RP_SW_STRIDE,
                data: std::ptr::from_mut(&mut stride).cast(),
            },
            RenderParam {
                kind: RP_SW_POINTER,
                data: rgba.as_mut_ptr().cast(),
            },
            RenderParam {
                kind: 0,
                data: std::ptr::null_mut(),
            },
        ];
        let rc = unsafe { (self.api.rc_render)(self.ctx as *mut c_void, params.as_mut_ptr()) };
        if rc < 0 {
            return false;
        }
        // "rgb0" leaves the fourth byte undefined. A host that draws the frame with a shader that ignores alpha (the GPU
        // layer) skips this pass: at 4K it is 8 million writes per frame.
        if !skip_alpha {
            for px in rgba.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
        true
    }
}

// ---- the engine ------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct State {
    events: Vec<EngineEvent>,
    clock: Option<f64>,
    tracks: ParsedTracks,
    pending_subs: Vec<translate::PendingSub>,
    /// `(external-filename as libmpv reports it, engine id)` of every subtitle file handed to `sub-add`.
    external_files: Vec<(String, i64)>,
    loaded: bool,
    opened_duration_reported: bool,
    eof: EofGate,
    first_frame: bool,
    paused: bool,
    seeking: bool,
    /// What the core is told about the data (`EngineEvent::Supply`).
    supply: swiftly_playback::engine::Supply,
    /// The target of the seek mpv is still moving to; `playback-restart` answers it with `SeekLanded`.
    seek_to: Option<f64>,
    hints: DisplayHints,
    fps: Option<f64>,
    video_size: Option<(f64, f64)>,
    picture: PictureMode,
    /// The burnt-in bars of this title, read while "Zoomen" is chosen.
    finder: BarFinder,
    /// The zoom libmpv was last told.
    zoom: PictureZoom,
    /// Counts the loads: an answer about an older title is dropped.
    title: u64,
    last_size: (u32, u32),
    /// The subtitle line libmpv shows now, and whether the app draws it.
    line: LineMirror,
    position: f64,
    /// The loaded file is a live channel: no duration, no end of file (the session retunes).
    live: bool,
}

impl State {
    /// A change of mpv's `duration`: a film reports it, a channel never does (mpv's value grows with the cache).
    fn on_duration(&mut self, d: f64) {
        if !self.live {
            self.events.push(EngineEvent::Duration(d));
        }
    }

    fn opened_duration(&mut self, d: f64) {
        if self.loaded && !self.live && !self.opened_duration_reported && d.is_finite() && d > 0.0 {
            self.opened_duration_reported = true;
            self.events.push(EngineEvent::OpenedDuration(d));
        }
    }

    /// Queues the line the app draws from now on; `None` = nothing changed on screen.
    fn show_line(&mut self, change: Option<String>) {
        if let Some(text) = change {
            let at = self.position;
            self.events
                .push(EngineEvent::Cues(translate::text_cue(&text, at)));
        }
    }

    /// The bars "Zoomen" cuts away; `None` in the other formats and while none are known.
    fn bars(&self) -> Option<LetterboxBars> {
        (self.picture == PictureMode::Zoom)
            .then(|| self.finder.bars())
            .filter(|b| b.found())
    }

    /// Whether the picture on screen should be read for bars now.
    fn ask_bars(&mut self) -> bool {
        self.picture == PictureMode::Zoom
            && self.first_frame
            && !self.seeking
            && self.hints.size.is_some()
            && self.finder.ask(self.position, self.live)
    }

    /// The state of the next load: the picture format stays, and what libmpv was told about it.
    fn next_title(&self) -> State {
        State {
            picture: self.picture,
            zoom: self.zoom,
            title: self.title + 1,
            ..State::default()
        }
    }

    /// The picture to draw for a box of `max_width x max_height` and how it is zoomed: the box (filled or zoomed), or the
    /// largest size of the source's aspect that fits it. `None` until the source size is known.
    fn frame_box(&self, max_width: u32, max_height: u32) -> Option<((u32, u32), PictureZoom)> {
        let (sw, sh) = self.hints.size?;
        let (sw, sh) = (f64::from(sw), f64::from(sh));
        let (mw, mh) = (f64::from(max_width), f64::from(max_height));
        let zoom = self.bars().map_or(PictureZoom::NONE, |bars| {
            letterbox::zoom((sw, sh), (mw, mh), bars)
        });
        if self.picture == PictureMode::Fill || zoom != PictureZoom::NONE {
            return Some(((max_width, max_height), zoom));
        }
        let k = (mw / sw).min(mh / sh);
        Some((
            (((sw * k) as u32).max(2) & !1, ((sh * k) as u32).max(2) & !1),
            zoom,
        ))
    }

    /// What happened since the last poll, for the core.
    fn take_events(&mut self) -> Vec<EngineEvent> {
        let mut out = std::mem::take(&mut self.events);
        if let Some(t) = self.clock.take() {
            // The core tells the real end from a lost server by where the clock stood, so the clock goes first: a host that
            // did not poll for a while (a hidden window) gets both at once.
            let at = out
                .iter()
                .position(|e| *e == EngineEvent::State(EngineState::Ended))
                .unwrap_or(out.len());
            out.insert(
                at,
                EngineEvent::Clock {
                    position: t,
                    source_time: t,
                },
            );
        }
        out
    }

    /// Feeds the end-of-file gate and queues `Ended` when it says so.
    fn report_eof(&mut self, input: EofInput) {
        let (next, report) = self.eof.step(input, self.loaded);
        self.eof = next;
        if report {
            self.events.push(EngineEvent::State(EngineState::Ended));
        }
    }
}

/// libmpv behind [`SurfaceEngine`]. All methods take `&self`; libmpv's client API is thread-safe, the render context is
/// serialised by a mutex.
pub struct MpvEngine {
    api: Arc<Api>,
    handle: *mut c_void,
    /// The render context of the software way (null on the GPU way, where the render thread owns it).
    sw_ctx: *mut c_void,
    /// The way the picture takes to the host, chosen once in [`MpvEngine::create`].
    path: OnceLock<RenderPath>,
    st: Arc<Mutex<State>>,
    /// The look of text subtitles, drawn by libass into the picture.
    style: Arc<Mutex<Option<SubtitleTextStyle>>>,
    skip_alpha: Arc<AtomicBool>,
    /// The `hwdec` value a title plays with unless the player asks for software decoding.
    hwdec: String,
    /// The host's waker: called when a frame is ready or libmpv has events (see [`MpvEngine::set_waker`]).
    wake: Arc<WakeSlot>,
    /// Runs the libmpv calls an event needs and that wait for the player core (see [`Worker`]).
    jobs: Option<std::sync::mpsc::Sender<Job>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

/// The name of the GPU way in the logs and the technical badge.
#[cfg(target_os = "linux")]
const GPU_PATH: &str = "gpu-dmabuf";
#[cfg(windows)]
const GPU_PATH: &str = "gpu-wgl";

/// How the picture reaches the host.
enum RenderPath {
    /// libmpv's software renderer on the render pump's thread, RGBA buffers.
    Sw(RenderPump),
    /// libmpv's OpenGL renderer on its own thread, DMA-bufs the host samples.
    #[cfg(any(target_os = "linux", windows))]
    Gl(crate::mpv_gl::GlPump),
}

// The raw pointers are libmpv handles; the client API may be called from any thread and the render context sits behind a mutex.
unsafe impl Send for MpvEngine {}
unsafe impl Sync for MpvEngine {}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

impl MpvEngine {
    /// Writes the bundled Inter next to the temp dir (once) so libass finds the same font as the Apple overlay.
    fn fonts_dir() -> Option<String> {
        // Once per process (engines are made on several threads); the file is written next to its final name and
        // moved into place, so another process never reads a half-written font.
        static DIR: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        DIR.get_or_init(|| {
            const INTER: &[u8] = include_bytes!("../fonts/Inter-SemiBold.ttf");
            let dir = std::env::temp_dir().join(format!("swiftly-subfonts-{}", INTER.len()));
            let file = dir.join("Inter-SemiBold.ttf");
            if std::fs::metadata(&file).ok().map(|m| m.len() as usize) != Some(INTER.len()) {
                std::fs::create_dir_all(&dir).ok()?;
                // Outside the fonts folder: libass scans it and must never meet a half-written font.
                let tmp = std::env::temp_dir()
                    .join(format!("swiftly-subfont-part-{}", std::process::id()));
                std::fs::write(&tmp, INTER).ok()?;
                std::fs::rename(&tmp, &file).ok()?;
            }
            dir.to_str().map(str::to_owned)
        })
        .clone()
    }

    /// Applies the stored look at this picture size (libass sizes and margins are relative to it).
    fn apply_style(&self, out_w: u32, out_h: u32) {
        apply_style_raw(&self.api, self.handle as usize, &self.style, out_w, out_h);
    }

    /// The host's shader ignores alpha: leave the fourth byte of every pixel as libmpv wrote it.
    /// Switches between the two ways a text track reaches the screen: the app draws the cue (libass shows nothing, mpv
    /// still reports `sub-text`) or libass draws it into the picture.
    pub(crate) fn set_app_cue(&self, on: bool) {
        self.set_prop("sub-visibility", if on { "no" } else { "yes" });
        let mut s = lock(&self.st);
        let change = s.line.app_draws(on);
        s.show_line(change);
    }

    pub fn set_skip_alpha(&self, on: bool) {
        self.skip_alpha.store(on, Ordering::Relaxed);
    }

    /// Loads libmpv, creates the player and the software render context (frames come as CPU buffers through
    /// [`VideoSurface::acquire_frame`]). Never blocks for good: a start that hangs (an audio stack that does not
    /// answer) is given up after [`START_LIMIT`] and tried once more with the silent output, then it is an error the
    /// player screen shows as a failed start.
    pub fn new() -> Result<MpvEngine, String> {
        Self::new_with(false)
    }

    /// Like [`MpvEngine::new`]; with `gpu` the engine draws on the GPU into shared DMA-bufs
    /// ([`VideoSurface::acquire_shared`]) when it can (Linux, EGL, GBM and an OpenGL libmpv), and falls back to the
    /// software renderer when it cannot. `SWIFTLY_VIDEO_PATH=cpu` forces the software way. The way taken is printed
    /// to stderr and named in [`VideoStats::path`].
    pub fn new_with(gpu: bool) -> Result<MpvEngine, String> {
        let gpu = gpu
            && std::env::var("SWIFTLY_VIDEO_PATH")
                .map(|v| v != "cpu")
                .unwrap_or(true);
        match bounded(START_LIMIT, move || Self::create(gpu)) {
            Some(r) => r,
            None => {
                FORCE_NULL_AUDIO.store(true, Ordering::Relaxed);
                bounded(START_LIMIT, move || Self::create(gpu))
                    .unwrap_or_else(|| Err("libmpv did not start in time".into()))
            }
        }
    }

    fn create(gpu: bool) -> Result<MpvEngine, String> {
        let api = Arc::new(Api::load()?);
        let h = unsafe { (api.create)() };
        if h.is_null() {
            return Err("mpv_create failed".into());
        }
        // Software way: the frame is copied to the CPU, so only the copying decoders can serve it. GPU way: the decoder
        // hands its surface to OpenGL (zero copy), where the system allows it.
        let hwdec_default = if gpu {
            if cfg!(target_os = "linux") {
                // Zero copy where OpenGL can take the decoder's surface, the copying decoders where it cannot.
                "vaapi,nvdec,vaapi-copy,nvdec-copy"
            } else if cfg!(windows) {
                // The GPU decodes (on the adapter the window draws on, see `d3d11-adapter` below); libmpv's WGL
                // renderer takes the picture back through system memory, which it can do at 4K without effort.
                "d3d11va-copy"
            } else {
                "auto-safe"
            }
        } else {
            "auto-copy-safe"
        };
        let hwdec = std::env::var("SWIFTLY_MPV_HWDEC").unwrap_or_else(|_| hwdec_default.into());
        let mut engine = MpvEngine {
            api,
            handle: h,
            sw_ctx: std::ptr::null_mut(),
            path: OnceLock::new(),
            st: Arc::new(Mutex::new(State::default())),
            style: Arc::new(Mutex::new(None)),
            skip_alpha: Arc::new(AtomicBool::new(false)),
            hwdec: hwdec.clone(),
            wake: Arc::new(WakeSlot::default()),
            jobs: None,
            worker: None,
        };
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let w = Worker {
                api: Arc::clone(&engine.api),
                handle: h as usize,
                st: Arc::clone(&engine.st),
                style: Arc::clone(&engine.style),
                generation: Arc::new(AtomicUsize::new(0)),
                temp: Arc::new(Mutex::new(Vec::new())),
            };
            engine.worker = std::thread::Builder::new()
                .name("mpv-events".into())
                .spawn(move || w.run(rx))
                .ok();
            engine.jobs = Some(tx);
        }
        for (k, v) in [
            ("config", "no"),
            ("terminal", "no"),
            ("vo", "libmpv"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("video-sync", "audio"),
            ("sub-auto", "no"),
            ("sub-visibility", "yes"),
            ("osc", "no"),
            // libmpv's built-in Lua scripts (stats overlay, console, select, ...) run on their own threads; the app
            // draws all UI itself. Destroying the engine while they were still starting crashed with SIGSEGV in about
            // one of three parallel runs (`tests/mpv_parallel_new.rs`). Options an older libmpv lacks are ignored.
            ("load-scripts", "no"),
            ("load-stats-overlay", "no"),
            ("load-console", "no"),
            ("load-select", "no"),
            ("load-commands", "no"),
            ("load-positioning", "no"),
            ("load-context-menu", "no"),
            ("load-auto-profiles", "no"),
            ("input-default-bindings", "no"),
            ("ytdl", "no"),
            ("hwdec", hwdec.as_str()),
        ] {
            engine.set_option(k, v);
        }
        // One subtitle rule for every renderer: libass holds a cue across a gap shorter than the core's chain gap
        // (embedded, local and http tracks alike; measured in `tests/u5_7_ab_bench.rs`).
        engine.set_option("sub-fix-timing", "yes");
        engine.set_option(
            "sub-fix-timing-threshold",
            &swiftly_playback::subtitle_cues::CHAIN_GAP_MS.to_string(),
        );
        #[cfg(windows)]
        if gpu && let Some(name) = crate::mpv_gl::adapter_name() {
            // The decoder runs on the GPU the window draws on, never on the basic display adapter.
            engine.set_option("d3d11-adapter", name);
        }
        if let Some(dir) = Self::fonts_dir() {
            engine.set_option("sub-fonts-dir", &dir);
        }
        if silent_audio_needed(
            FORCE_NULL_AUDIO.load(Ordering::Relaxed),
            ABANDONED.load(Ordering::Relaxed),
        ) {
            engine.set_option("ao", "null");
        } else if let Some(list) = audio_output_list(&|k| std::env::var(k).ok(), &|p| p.exists()) {
            engine.set_option("ao", list);
            if let Some(device) = alsa_device_for(list) {
                engine.set_option("audio-device", device);
            }
        }
        // No device opens (a busy or missing one): carry on silently instead of failing the title.
        engine.set_option("audio-fallback-to-null", "yes");
        // A diagnosis aid: `SWIFTLY_MPV_LOG=<file>` writes libmpv's own log (decoder, hwdec, render messages).
        if let Ok(path) = std::env::var("SWIFTLY_MPV_LOG")
            && !path.is_empty()
        {
            engine.set_option("log-file", &path);
            engine.set_option("msg-level", "all=v");
        }
        if let Ok(extra) = std::env::var("SWIFTLY_MPV_OPTS") {
            for kv in extra.split(',').filter_map(|p| p.split_once('=')) {
                engine.set_option(kv.0, kv.1);
            }
        }
        let rc = unsafe { (engine.api.initialize)(h) };
        if rc < 0 {
            return Err(format!("mpv_initialize: {}", engine.api.err(rc)));
        }
        #[cfg(any(target_os = "linux", windows))]
        if gpu {
            let on_resize: Box<dyn Fn(u32, u32) + Send> = {
                let (api, style, st, handle) = (
                    Arc::clone(&engine.api),
                    Arc::clone(&engine.style),
                    Arc::clone(&engine.st),
                    h as usize,
                );
                Box::new(move |w, hh| {
                    lock(&st).last_size = (w, hh);
                    apply_style_raw(&api, handle, &style, w, hh);
                })
            };
            match crate::mpv_gl::GlPump::start(
                engine.api.rc(),
                h as usize,
                on_resize,
                Arc::clone(&engine.wake),
            ) {
                Ok(pump) => {
                    eprintln!(
                        "swiftly-player: video path {GPU_PATH} (libmpv OpenGL into shared buffers)"
                    );
                    let _ = engine.path.set(RenderPath::Gl(pump));
                }
                Err(e) => {
                    eprintln!(
                        "swiftly-player: GPU video path unavailable ({e}); using the software renderer"
                    );
                    // The software renderer copies frames to the CPU: its decoders are the copying ones.
                    engine.hwdec = "auto-copy-safe".into();
                    engine.set_option("hwdec", "auto-copy-safe");
                }
            }
        }
        if engine.path.get().is_none() {
            let api_type = cstr("sw");
            let mut params = [
                RenderParam {
                    kind: RP_API_TYPE,
                    data: api_type.as_ptr().cast_mut().cast(),
                },
                RenderParam {
                    kind: 0,
                    data: std::ptr::null_mut(),
                },
            ];
            let mut ctx: *mut c_void = std::ptr::null_mut();
            let rc = unsafe { (engine.api.rc_create)(&mut ctx, h, params.as_mut_ptr()) };
            if rc < 0 {
                return Err(format!(
                    "mpv_render_context_create(sw): {}",
                    engine.api.err(rc)
                ));
            }
            engine.sw_ctx = ctx;
            let pump = RenderPump::spawn_with(
                SwRenderer {
                    api: Arc::clone(&engine.api),
                    ctx: ctx as usize,
                    handle: h as usize,
                    style: Arc::clone(&engine.style),
                    st: Arc::clone(&engine.st),
                },
                Arc::clone(&engine.wake),
            )
            .map_err(|e| format!("render thread: {e}"))?;
            unsafe {
                (engine.api.rc_set_cb)(
                    ctx,
                    Some(sw_update_callback),
                    Arc::as_ptr(pump.shared()).cast_mut().cast(),
                );
            }
            eprintln!(
                "swiftly-player: video path cpu-sw (libmpv software renderer on the render thread)"
            );
            let _ = engine.path.set(RenderPath::Sw(pump));
        }
        // libmpv tells the host when events wait (time, track and state changes), so the host need not poll for them.
        unsafe {
            (engine.api.set_wakeup)(
                h,
                Some(mpv_wakeup_callback),
                Arc::as_ptr(&engine.wake).cast_mut().cast(),
            );
        }
        for (id, (name, fmt)) in [
            ("time-pos", FMT_DOUBLE),
            ("duration", FMT_DOUBLE),
            ("pause", FMT_FLAG),
            ("track-list", FMT_NONE),
            ("video-params", FMT_NONE),
            ("container-fps", FMT_DOUBLE),
            ("sub-text", FMT_STRING),
            ("paused-for-cache", FMT_FLAG),
            ("cache-speed", FMT_INT64),
            ("eof-reached", FMT_FLAG),
        ]
        .iter()
        .enumerate()
        {
            let n = cstr(name);
            unsafe { (engine.api.observe)(h, id as u64 + 1, n.as_ptr(), *fmt) };
        }
        Ok(engine)
    }

    /// Registers the host's waker. It is called (from libmpv's and the render threads) whenever a new frame is ready or
    /// libmpv has events waiting, so a host that redraws only on wake-ups never polls while the picture is still.
    pub fn set_waker(&self, waker: Waker) {
        self.wake.set(waker);
    }

    /// Whether a waker is registered (the host redraws on wake-ups).
    pub fn wakes_host(&self) -> bool {
        self.wake.is_set()
    }

    /// The version of the loaded libmpv client API as `major.minor`.
    pub fn api_version(&self) -> String {
        let v = unsafe { (self.api.version)() };
        format!("{}.{}", v >> 16, v & 0xffff)
    }

    /// The playback clock (mpv `time-pos`) read right now, not the polled value of the event queue. A test that matches a
    /// rendered frame with the cue windows reads it in the same call as the frame, so both belong to the same instant.
    pub fn clock_now(&self) -> Option<f64> {
        self.get_f64("time-pos")
    }

    fn set_option(&self, k: &str, v: &str) {
        let (k, v) = (cstr(k), cstr(v));
        unsafe { (self.api.set_option_string)(self.handle, k.as_ptr(), v.as_ptr()) };
    }

    fn set_prop(&self, k: &str, v: &str) -> bool {
        set_prop_raw(&self.api, self.handle as usize, k, v)
    }

    fn get_string(&self, k: &str) -> Option<String> {
        let k = cstr(k);
        let p = unsafe { (self.api.get_property_string)(self.handle, k.as_ptr()) };
        if p.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { (self.api.free)(p.cast()) };
        Some(s)
    }

    fn get_f64(&self, k: &str) -> Option<f64> {
        let k = cstr(k);
        let mut v: f64 = 0.0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                k.as_ptr(),
                FMT_DOUBLE,
                std::ptr::from_mut(&mut v).cast(),
            )
        };
        (rc >= 0).then_some(v)
    }

    fn get_i64(&self, k: &str) -> Option<i64> {
        let k = cstr(k);
        let mut v: i64 = 0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                k.as_ptr(),
                FMT_INT64,
                std::ptr::from_mut(&mut v).cast(),
            )
        };
        (rc >= 0).then_some(v)
    }

    fn command(&self, args: &[&str]) -> Result<(), String> {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let rc = unsafe { (self.api.command)(self.handle, ptrs.as_mut_ptr()) };
        if rc < 0 {
            Err(self.api.err(rc))
        } else {
            Ok(())
        }
    }

    fn job(&self, job: Job) {
        if let Some(tx) = &self.jobs {
            let _ = tx.send(job);
        }
    }

    fn drain(&self) {
        loop {
            let ev = unsafe { (self.api.wait_event)(self.handle, 0.0) };
            if ev.is_null() {
                break;
            }
            let ev = unsafe { &*ev };
            if ev.id == EV_NONE {
                break;
            }
            self.on_event(ev);
        }
    }

    fn on_event(&self, ev: &Event) {
        match ev.id {
            EV_START_FILE => {
                let mut s = lock(&self.st);
                s.loaded = false;
                s.opened_duration_reported = false;
                s.first_frame = false;
                s.supply = swiftly_playback::engine::Supply::default();
                s.eof = s.eof.step(EofInput::Reset, false).0;
                s.paused = false;
                s.events.push(EngineEvent::State(EngineState::Loading));
                drop(s);
                self.job(Job::StartFile);
            }
            EV_FILE_LOADED => {
                let subs = std::mem::take(&mut lock(&self.st).pending_subs);
                // At FILE_LOADED, this queried duration belongs to the newly opened file.
                let duration = self.get_f64("duration");
                let mut s = lock(&self.st);
                s.loaded = true;
                if let Some(d) = duration { s.opened_duration(d); }
                let (w, h) = s.last_size;
                drop(s);
                self.job(Job::FileLoaded(
                    subs,
                    if w == 0 { 1920 } else { w },
                    if h == 0 { 1080 } else { h },
                ));
            }
            EV_SEEK => {
                let mut s = lock(&self.st);
                s.eof = s.eof.step(EofInput::Reset, s.loaded).0;
                s.seeking = true;
                s.events.push(EngineEvent::State(EngineState::Seeking));
            }
            EV_PLAYBACK_RESTART => {
                let mut s = lock(&self.st);
                let state = if s.paused {
                    EngineState::Paused
                } else {
                    EngineState::Playing
                };
                s.seeking = false;
                s.events.push(EngineEvent::State(state));
                if let Some(target) = s.seek_to.take() {
                    s.events.push(EngineEvent::SeekLanded { target });
                }
                if !s.first_frame {
                    s.first_frame = true;
                    s.events.push(EngineEvent::FirstFrame);
                }
            }
            EV_END_FILE => {
                let data = ev.data.cast::<EventEndFile>();
                let (reason, error) = if data.is_null() {
                    (END_EOF, 0)
                } else {
                    unsafe { ((*data).reason, (*data).error) }
                };
                let mut s = lock(&self.st);
                if reason == END_ERROR {
                    s.events.push(EngineEvent::State(EngineState::Error {
                        message: self.api.err(error),
                        kind: Some("mpv".into()),
                    }));
                } else if reason == END_EOF {
                    s.report_eof(EofInput::EndFile);
                }
            }
            EV_PROPERTY_CHANGE => {
                let p = ev.data.cast::<EventProperty>();
                if p.is_null() {
                    return;
                }
                let (name, format, data) = unsafe {
                    (
                        CStr::from_ptr((*p).name).to_string_lossy().into_owned(),
                        (*p).format,
                        (*p).data,
                    )
                };
                self.on_property(&name, format, data);
            }
            _ => {}
        }
    }

    fn on_property(&self, name: &str, format: c_int, data: *mut c_void) {
        let number =
            || (format == FMT_DOUBLE && !data.is_null()).then(|| unsafe { *data.cast::<f64>() });
        let flag = || {
            (format == FMT_FLAG && !data.is_null()).then(|| unsafe { *data.cast::<c_int>() } != 0)
        };
        match name {
            "time-pos" => {
                if let Some(t) = number() {
                    let mut s = lock(&self.st);
                    s.position = t;
                    s.clock = Some(t);
                    if s.ask_bars() {
                        let title = s.title;
                        drop(s);
                        self.job(Job::Bars(title));
                    }
                }
            }
            "duration" => {
                if let Some(d) = number() {
                    lock(&self.st).on_duration(d);
                }
            }
            "pause" => {
                if let Some(p) = flag() {
                    let mut s = lock(&self.st);
                    s.paused = p;
                    // mpv pauses itself on the last frame (keep-open): that is the end, not a user pause.
                    if s.first_frame && !s.seeking && s.eof == EofGate::Running {
                        s.events.push(EngineEvent::State(if p {
                            EngineState::Paused
                        } else {
                            EngineState::Playing
                        }));
                    }
                }
            }
            "eof-reached" => {
                if let Some(reached) = flag() {
                    lock(&self.st).report_eof(EofInput::Flag(reached));
                }
            }
            // libmpv holds its clock while the cache is dry, so the clock itself is honest; it only has to say that it waits.
            "paused-for-cache" => {
                if let Some(waiting) = flag() {
                    let mut s = lock(&self.st);
                    s.supply.waiting = waiting;
                    let supply = s.supply;
                    s.events.push(EngineEvent::Supply(supply));
                }
            }
            // Bytes per second from the source: it only matters whether something still arrives.
            "cache-speed" => {
                let speed = (format == FMT_INT64 && !data.is_null())
                    .then(|| unsafe { *data.cast::<i64>() });
                if let Some(speed) = speed.and_then(|v| u64::try_from(v).ok()).filter(|v| *v > 0) {
                    let mut s = lock(&self.st);
                    s.supply.bytes = Some(s.supply.bytes.unwrap_or(0) + speed);
                    let supply = s.supply;
                    s.events.push(EngineEvent::Supply(supply));
                }
            }
            "track-list" => self.job(Job::TrackList),
            "video-params" => self.job(Job::VideoParams),
            "container-fps" => {
                if let Some(f) = number() {
                    let mut s = lock(&self.st);
                    s.fps = Some(f);
                    s.hints.frame_rate = Some(f).filter(|f| *f > 0.0);
                }
            }
            "sub-text" => {
                // A track the app draws (`translate::app_draws`) arrives here as its cue: the host draws it as one dark
                // box above the bar. libass draws bitmap and native ASS tracks itself and `sub-visibility` is on for them.
                // While libmpv has no subtitle position (a seek, a new file, no track) the property has no value: that is
                // an empty line, otherwise the old one stands over the new picture.
                let p = if format == FMT_STRING && !data.is_null() {
                    unsafe { *data.cast::<*const c_char>() }
                } else {
                    std::ptr::null()
                };
                let text = if p.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
                };
                let mut s = lock(&self.st);
                let change = s.line.reported(text);
                s.show_line(change);
            }
            _ => {}
        }
    }
}

/// How long closing the engine may take before it is abandoned (a normal close is well under a second).
const CLOSE_LIMIT: Duration = Duration::from_secs(4);

impl Drop for MpvEngine {
    /// Closing never blocks the caller for good: libmpv's audio output can hang while it shuts down (libpipewire's
    /// `pw_thread_loop_stop`, a sound server that stops answering). The teardown runs on its own thread; when it
    /// does not finish in [`CLOSE_LIMIT`] the engine is left behind (the stuck thread dies with the process).
    /// The render thread stops first (the GPU way frees its render context on that thread), then the software
    /// context goes, then the player.
    fn drop(&mut self) {
        let path = self.path.take();
        let wake = Arc::clone(&self.wake);
        let ctx = std::mem::replace(&mut self.sw_ctx, std::ptr::null_mut()) as usize;
        let handle = self.handle as usize;
        let api = Arc::clone(&self.api);
        drop(self.jobs.take());
        let worker = self.worker.take();
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("mpv-close".into())
            .spawn(move || {
                // No more wake-ups for the host; joins the render thread: nothing draws any more after this.
                unsafe { (api.set_wakeup)(handle as *mut c_void, None, std::ptr::null_mut()) };
                drop(path);
                drop(wake);
                if ctx != 0 {
                    unsafe {
                        (api.rc_set_cb)(ctx as *mut c_void, None, std::ptr::null_mut());
                        (api.rc_free)(ctx as *mut c_void);
                    }
                }
                // The worker leaves when its queue is closed; it must be gone before the handle is destroyed.
                if let Some(w) = worker {
                    let _ = w.join();
                }
                unsafe { (api.terminate_destroy)(handle as *mut c_void) };
                let _ = tx.send(());
            });
        if spawned.is_ok() && rx.recv_timeout(CLOSE_LIMIT).is_err() {
            ABANDONED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl PlaybackEngine for MpvEngine {
    fn live_edge(&self) {}
    fn set_audio_output(&self, mode: &swiftly_playback::decoder_choice::AudioOutputMode) {
        for (name, value) in mode.options() {
            if !self.set_prop(name, &value) {
                self.set_option(name, &value);
            }
        }
    }

    fn load(&self, r: EngineLoad) {
        {
            let mut s = lock(&self.st);
            // libmpv reports `sub-text` only when it differs from its last report, so the mirror of it outlives the file.
            let line = std::mem::take(&mut s.line);
            *s = State {
                line,
                ..s.next_title()
            };
            // The line of the stream before must not stand over the new one.
            s.events.push(EngineEvent::Cues(Vec::new()));
            s.pending_subs = r
                .external_subtitles
                .iter()
                .map(|e| translate::PendingSub {
                    url: e.url.clone(),
                    title: e.name.clone(),
                    language: e.language.clone(),
                })
                .collect();
            s.live = r.live.is_some();
        }
        if r.headers.is_empty() {
            self.set_prop("http-header-fields", "");
        } else {
            let list: Vec<String> = r.headers.iter().map(|(k, v)| format!("{k}: {v}")).collect();
            self.set_prop("http-header-fields", &list.join(","));
        }
        self.set_prop(
            "start",
            &r.start
                .map_or_else(|| "0".to_owned(), |t| format!("{t:.3}")),
        );
        // Server indexes are mapped to mpv ids once the track list is known; until then the default pick plays.
        self.set_prop("aid", "auto");
        self.set_prop("sid", "no");
        // A title the player wants decoded in software must not leave the next one without hardware decoding.
        self.set_prop(
            "hwdec",
            if r.software_decode {
                "no"
            } else {
                self.hwdec.as_str()
            },
        );
        match self.path.get() {
            Some(RenderPath::Sw(p)) => p.reset(),
            #[cfg(any(target_os = "linux", windows))]
            Some(RenderPath::Gl(p)) => p.reset(),
            None => {}
        }
        let (secs, bytes) = match r.buffer_level {
            BufferLevel::Normal => ("30", "150MiB"),
            BufferLevel::Bad => ("90", "300MiB"),
            BufferLevel::VeryBad => ("240", "600MiB"),
        };
        self.set_prop("cache-secs", secs);
        self.set_prop("demuxer-max-bytes", bytes);
        if let Err(e) = self.command(&["loadfile", &r.url, "replace"]) {
            lock(&self.st)
                .events
                .push(EngineEvent::State(EngineState::Error {
                    message: e,
                    kind: Some("mpv".into()),
                }));
        }
    }

    fn play(&self) {
        self.set_prop("pause", "no");
    }

    fn pause(&self) {
        self.set_prop("pause", "yes");
    }

    fn seek(&self, seconds: f64) {
        lock(&self.st).seek_to = Some(seconds);
        let _ = self.command(&["seek", &format!("{seconds:.3}"), "absolute+exact"]);
    }

    fn set_rate(&self, tempo: f32) {
        self.set_prop("speed", &format!("{tempo:.3}"));
    }

    fn set_volume(&self, percent: u8) {
        self.set_prop("volume", &percent.min(100).to_string());
    }

    fn set_audio_delay(&self, milliseconds: i32) {
        self.set_prop(
            "audio-delay",
            &format!("{:.3}", f64::from(milliseconds) / 1000.0),
        );
    }

    fn select_audio(&self, server_index: i32) -> bool {
        let id = lock(&self.st)
            .tracks
            .audio_ids
            .iter()
            .find(|(ours, _)| *ours == i64::from(server_index))
            .map(|(_, m)| *m);
        id.is_some_and(|m| self.set_prop("aid", &m.to_string()))
    }

    fn select_subtitle(&self, server_index: i32) -> SubtitleRoute {
        if server_index < 0 {
            self.set_prop("sid", "no");
            self.set_app_cue(false);
            return SubtitleRoute::EngineDrawn;
        }
        let (id, codec) = {
            let s = lock(&self.st);
            let found = s
                .tracks
                .subtitle_ids
                .iter()
                .find(|(ours, _)| *ours == i64::from(server_index))
                .map(|(_, m)| *m);
            let codec = s
                .tracks
                .subtitles
                .iter()
                .find(|t| t.id == i64::from(server_index))
                .map(|t| t.codec.clone())
                .unwrap_or_default();
            (found, codec)
        };
        let Some(id) = id else {
            // A track the engine does not have (its file did not load): nothing of the previous pick stays drawn.
            self.set_prop("sid", "no");
            self.set_app_cue(false);
            return SubtitleRoute::Unsupported;
        };
        // libass draws every kind (bitmap, ASS, text) into the picture. A native ASS track keeps its own style
        // when the look says so; plain text (SRT, VTT, a server-converted SRT) always takes the look.
        let keep = lock(&self.style).as_ref().is_none_or(|s| s.keep_file_style);
        self.set_prop("sub-ass-override", translate::ass_override(&codec, keep));
        self.set_prop("sid", &id.to_string());
        if translate::app_draws(&codec, keep) {
            self.set_app_cue(true);
            SubtitleRoute::Cues
        } else {
            self.set_app_cue(false);
            SubtitleRoute::EngineDrawn
        }
    }

    fn set_subtitle_style(&self, style: &SubtitleTextStyle) {
        *lock(&self.style) = Some(style.clone());
        // Before a file is loaded the look is only stored: it is applied when the file is up (libass is not
        // touched while the player is still starting, which crashed now and then under load).
        let (w, h, loaded) = {
            let s = lock(&self.st);
            (s.last_size.0, s.last_size.1, s.loaded)
        };
        if !loaded {
            return;
        }
        self.apply_style(if w == 0 { 1920 } else { w }, if h == 0 { 1080 } else { h });
        // The switch may have changed under the track on screen.
        if let Some(codec) = self.get_string("current-tracks/sub/codec") {
            self.set_prop(
                "sub-ass-override",
                translate::ass_override(&codec, style.keep_file_style),
            );
        }
    }

    fn set_subtitle_delay(&self, milliseconds: i32) {
        self.set_prop(
            "sub-delay",
            &format!("{:.3}", f64::from(milliseconds) / 1000.0),
        );
    }

    fn set_fill(&self, on: bool) {
        self.set_picture(if on {
            PictureMode::Fill
        } else {
            PictureMode::Original
        });
    }

    /// "Zoomen" shows the whole picture until the bars of the title are known (`State::ask_bars`); from then on
    /// `frame_box` zooms it for the box the host asks for.
    fn set_picture(&self, mode: PictureMode) {
        lock(&self.st).picture = mode;
        let filled = mode == PictureMode::Fill;
        self.set_prop("panscan", if filled { "1.0" } else { "0.0" });
        place_anew(&self.api, self.handle as usize);
    }

    fn place(&self, _rect: Rect) {}

    fn stop(&self, _reset_display: bool) {
        let _ = self.command(&["stop"]);
    }

    fn pip(&self, _command: PipCmd) {}
}

impl VideoSurface for MpvEngine {
    fn delivery(&self) -> FrameDelivery {
        FrameDelivery::Frames
    }

    fn place(&self, _rect: Rect) {}

    /// Never draws and never waits: it tells the render thread which size the UI wants and takes the newest frame that
    /// thread has finished, if there is one.
    fn acquire_frame(&self, max_width: u32, max_height: u32, out: &mut FrameBuffer) -> FrameStatus {
        self.drain();
        let Some(RenderPath::Sw(pump)) = self.path.get() else {
            return FrameStatus::NotReady;
        };
        let Some((w, h)) = self.frame_box(max_width, max_height) else {
            return FrameStatus::NotReady;
        };
        pump.want(w, h, self.skip_alpha.load(Ordering::Relaxed));
        pump.take(out)
    }

    #[cfg(any(unix, windows))]
    fn acquire_shared(&self, max_width: u32, max_height: u32) -> crate::SharedStatus {
        #[cfg(any(target_os = "linux", windows))]
        if let Some(RenderPath::Gl(pump)) = self.path.get() {
            self.drain();
            let Some((w, h)) = self.frame_box(max_width, max_height) else {
                return crate::SharedStatus::NotReady;
            };
            pump.want(w, h);
            return pump.take();
        }
        let _ = (max_width, max_height);
        crate::SharedStatus::Unsupported
    }

    fn display_hints(&self) -> DisplayHints {
        lock(&self.st).hints
    }
}

impl MpvEngine {
    /// The burnt-in bars "Zoomen" cuts away now; `None` in the other formats and while none are known.
    pub fn letterbox(&self) -> Option<LetterboxBars> {
        lock(&self.st).bars()
    }

    /// [`State::frame_box`]; a zoom that changed (the bars, the window, the format) goes to libmpv on the worker.
    fn frame_box(&self, max_width: u32, max_height: u32) -> Option<(u32, u32)> {
        let mut s = lock(&self.st);
        let (size, zoom) = s.frame_box(max_width, max_height)?;
        let changed = s.zoom != zoom;
        s.zoom = zoom;
        drop(s);
        if changed {
            self.job(Job::Zoom(zoom));
        }
        Some(size)
    }
}

impl SurfaceEngine for MpvEngine {
    fn poll_events(&self) -> Vec<EngineEvent> {
        self.drain();
        lock(&self.st).take_events()
    }

    fn stats(&self) -> VideoStats {
        let (name, p) = match self.path.get() {
            Some(RenderPath::Sw(p)) => ("cpu-sw", p.stats()),
            #[cfg(any(target_os = "linux", windows))]
            Some(RenderPath::Gl(p)) => (GPU_PATH, p.stats()),
            None => ("", crate::pump::PumpStats::default()),
        };
        VideoStats {
            path: name.to_owned(),
            render_p50_ms: p.p50_ms,
            render_p99_ms: p.p99_ms,
            frames_superseded: p.superseded,
            render_size: p.size,
            frames_rendered: p.rendered,
            decoder_drops: self.get_i64("decoder-frame-drop-count").unwrap_or(0).max(0) as u64,
            output_drops: self.get_i64("frame-drop-count").unwrap_or(0).max(0) as u64,
            avg_render_ms: p.avg_ms,
            decoded_fps: self.get_f64("estimated-vf-fps").unwrap_or(0.0),
            hwdec: self
                .get_string("hwdec-current")
                .unwrap_or_else(|| "none".into()),
        }
    }

    fn audio_devices(&self) -> Vec<AudioDevice> {
        let Some(json) = self.get_string("audio-device-list") else {
            return Vec::new();
        };
        let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(&json)
        else {
            return Vec::new();
        };
        list.iter()
            .filter_map(|d| {
                let id = d.get("name")?.as_str()?.to_owned();
                let name = d
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&id)
                    .to_owned();
                Some(AudioDevice { id, name })
            })
            .collect()
    }

    fn set_audio_device(&self, id: &str) -> bool {
        self.audio_devices().iter().any(|d| d.id == id) && self.set_prop("audio-device", id)
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            hdr_passthrough: false,
            frame_rate_match: false,
            pip: false,
            audio_devices: true,
            draws_bitmap_subtitles: true,
            audio_passthrough: true,
            exclusive_audio: true,
        }
    }
}

/// Which options a caller might want to print next to a measurement.
pub fn describe(engine: &MpvEngine) -> HashMap<&'static str, String> {
    let mut m = HashMap::new();
    m.insert("api", engine.api_version());
    m.insert(
        "hwdec-requested",
        engine.get_string("hwdec").unwrap_or_default(),
    );
    m.insert(
        "video-codec",
        engine.get_string("video-codec").unwrap_or_default(),
    );
    m
}

#[cfg(test)]
mod audio_choice_tests {
    use super::{ABANDON_LIMIT, alsa_device_for, audio_output_list, bounded, silent_audio_needed};
    use std::path::Path;
    use std::time::Duration;

    fn pick(env: &[(&str, &str)], sockets: &[&str]) -> Option<&'static str> {
        audio_output_list(
            &|k| {
                env.iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).to_owned())
            },
            &|p: &Path| sockets.iter().any(|s| p == Path::new(s)),
        )
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn no_sound_server_skips_pipewire_and_pulse() {
        assert_eq!(
            pick(&[("XDG_RUNTIME_DIR", "/run/user/1000")], &[]),
            Some("alsa,null")
        );
        assert_eq!(pick(&[], &[]), Some("alsa,null"));
    }

    /// Without a sound server ALSA must not open its `default` (the PipeWire plugin: its thread loop can hang on close).
    #[cfg(target_os = "linux")]
    #[test]
    fn no_sound_server_opens_alsa_without_the_pipewire_plugin() {
        let list = pick(&[], &[]).expect("a list");
        assert_eq!(alsa_device_for(list), Some("alsa/sysdefault"));
        let xdg = [("XDG_RUNTIME_DIR", "/run/user/1000")];
        for with_server in [
            pick(&xdg, &["/run/user/1000/pipewire-0"]),
            pick(&xdg, &["/run/user/1000/pulse/native"]),
        ] {
            assert_eq!(
                with_server.and_then(alsa_device_for),
                None,
                "a sound server: libmpv's own device"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_reachable_sound_server_is_used() {
        let xdg = [("XDG_RUNTIME_DIR", "/run/user/1000")];
        assert_eq!(
            pick(&xdg, &["/run/user/1000/pipewire-0"]),
            None,
            "pipewire socket: libmpv's own order"
        );
        assert_eq!(
            pick(&xdg, &["/run/user/1000/pulse/native"]),
            Some("pulse,alsa,null")
        );
        assert_eq!(pick(&[("PIPEWIRE_REMOTE", "pipewire-1")], &[]), None);
        assert_eq!(
            pick(&[("PIPEWIRE_RUNTIME_DIR", "/x")], &["/x/pipewire-0"]),
            None
        );
        assert_eq!(
            pick(&[("PULSE_SERVER", "tcp:host")], &[]),
            Some("pulse,alsa,null")
        );
    }

    #[test]
    fn a_hung_start_gives_up_instead_of_blocking() {
        let t = std::time::Instant::now();
        let hung = bounded(Duration::from_millis(100), || {
            std::thread::sleep(Duration::from_secs(5));
            1
        });
        assert_eq!(hung, None);
        assert!(
            t.elapsed() < Duration::from_secs(2),
            "the caller waited for the hung work"
        );
        assert_eq!(bounded(Duration::from_secs(5), || 7), Some(7));
    }

    #[test]
    fn a_stuck_audio_stack_switches_new_engines_to_silence() {
        assert!(!silent_audio_needed(false, 0));
        assert!(!silent_audio_needed(false, ABANDON_LIMIT - 1));
        assert!(silent_audio_needed(false, ABANDON_LIMIT));
        assert!(silent_audio_needed(true, 0));
    }
}

#[cfg(test)]
mod live_state_tests {
    use super::State;
    use swiftly_playback::engine::EngineEvent;

    #[test]
    fn a_channel_never_reports_a_duration_and_a_film_does() {
        let mut film = State::default();
        film.on_duration(2700.0);
        assert_eq!(film.events, vec![EngineEvent::Duration(2700.0)]);
        let mut channel = State {
            live: true,
            ..State::default()
        };
        channel.on_duration(14.0);
        channel.on_duration(16.0);
        assert!(channel.events.is_empty(), "{:?}", channel.events);
    }

    #[test]
    fn opened_duration_is_new_file_only_and_never_a_growing_live_channel() {
        let mut film = State::default();
        film.on_duration(8.0);
        assert_eq!(film.events, vec![EngineEvent::Duration(8.0)]);
        film.loaded = true;
        film.opened_duration(f64::NAN);
        film.opened_duration(0.0);
        film.opened_duration(2400.0);
        film.on_duration(2401.0);
        assert_eq!(&film.events[1..], &[EngineEvent::OpenedDuration(2400.0), EngineEvent::Duration(2401.0)]);
        film.live = true;
        film.opened_duration_reported = false;
        film.opened_duration(8.0);
        assert_eq!(film.events.len(), 3);
    }

    /// F-356: after a machine that hung for 13 s the end came together with the last clock. The clock went last, so the core
    /// saw an end three seconds early, and the finished title stood there at 0:06.
    #[test]
    fn the_last_clock_goes_before_the_end() {
        use super::EofInput;
        use swiftly_playback::engine::EngineState;
        let mut s = State {
            loaded: true,
            ..State::default()
        };
        s.events.push(EngineEvent::State(EngineState::Paused));
        s.report_eof(EofInput::Flag(true));
        s.clock = Some(9.958);
        assert_eq!(
            s.take_events(),
            vec![
                EngineEvent::State(EngineState::Paused),
                EngineEvent::Clock {
                    position: 9.958,
                    source_time: 9.958
                },
                EngineEvent::State(EngineState::Ended),
            ]
        );
        assert!(s.take_events().is_empty());
    }
}

#[cfg(test)]
mod picture_tests {
    use super::{State, zoom_props};
    use swiftly_playback::engine::PictureMode;
    use swiftly_playback::letterbox::PictureZoom;

    /// A 16:9 film that carries 12.8 % of black at the top and the bottom, in this format, its bars read.
    fn film(picture: PictureMode) -> State {
        let mut s = State {
            picture,
            first_frame: true,
            ..State::default()
        };
        s.hints.size = Some((1920, 1080));
        let rows: Vec<u8> = (0..1000)
            .map(|y| if (128..872).contains(&y) { 200 } else { 16 })
            .collect();
        for _ in 0..3 {
            s.finder.add(Some(&rows));
        }
        s
    }

    #[test]
    fn zoom_takes_the_whole_box_where_the_film_can_grow() {
        let s = film(PictureMode::Zoom);
        let (size, zoom) = s.frame_box(2400, 1080).unwrap_or_default();
        assert_eq!(size, (2400, 1080));
        assert!((zoom.scale - 1.25).abs() < 1e-9 && zoom.shift.abs() < 1e-9);
        // A 16:9 window: the sides touch already.
        assert_eq!(
            s.frame_box(1920, 1080),
            Some(((1920, 1080), PictureZoom::NONE))
        );
        assert_eq!(
            s.frame_box(1000, 1400),
            Some(((1000, 562), PictureZoom::NONE))
        );
    }

    #[test]
    fn the_other_formats_never_zoom() {
        assert_eq!(
            film(PictureMode::Original).frame_box(2400, 1080),
            Some(((1920, 1080), PictureZoom::NONE))
        );
        assert_eq!(
            film(PictureMode::Fill).frame_box(2400, 1080),
            Some(((2400, 1080), PictureZoom::NONE))
        );
        assert_eq!(film(PictureMode::Original).bars(), None);
    }

    #[test]
    fn the_next_title_keeps_the_format_and_reads_its_own_bars() {
        let next = film(PictureMode::Zoom).next_title();
        assert_eq!((next.picture, next.title), (PictureMode::Zoom, 1));
        assert_eq!(next.bars(), None);
        assert_eq!(next.frame_box(2400, 1080), None, "its size is not known");
    }

    #[test]
    fn bars_are_only_looked_for_with_zoom_and_a_picture() {
        for mode in [PictureMode::Original, PictureMode::Fill] {
            assert!(!film(mode).ask_bars());
        }
        let mut s = film(PictureMode::Zoom);
        s.first_frame = false;
        assert!(!s.ask_bars());
        s.first_frame = true;
        assert!(s.ask_bars());
        assert!(!s.ask_bars(), "one at a time");
    }

    #[test]
    fn libmpv_is_told_the_zoom_in_its_own_units() {
        let z = PictureZoom {
            scale: 2.0,
            shift: -0.1,
        };
        let told = zoom_props(z).map(|(k, v)| format!("{k}={v}"));
        assert_eq!(
            told,
            [
                "video-zoom=1.000000",
                "video-pan-y=-0.100000",
                "sub-ass-force-margins=yes"
            ]
        );
        assert_eq!(zoom_props(PictureZoom::NONE)[0].1, "0.000000");
    }
}
