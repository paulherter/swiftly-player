//! The window: winit event loop, wgpu surface (FIFO present), input translation, frame pacing by `RedrawRequested`.
//!
//! Pacing: a frame is drawn only when something asked for it. An input event that changes the picture asks for one;
//! a frame that reports "wants another" (animation, glide, held touch, scripted run) asks for the next. Nothing
//! asked: the loop sleeps (`ControlFlow::Wait`), so an idle window costs no CPU or GPU.

use crate::cli::Options;
use crate::shell::{Command, Ime, Shell};
use crate::stats::FrameStats;
use crate::wheel::{WheelDelta, WheelPhase};
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_render::{Color, DrawList, GpuContext, WgpuRenderer};
use swiftly_ui::{Dir, NavKey};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    ElementState, Ime as WinitIme, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

/// What the event loop carries besides window events: the screen-reader adapter's requests.
#[derive(Debug)]
enum UserEvent {
    Access(accesskit_winit::Event),
    /// Second launches and the scripted wheel run (see `window_extras`).
    Extra(crate::window_extras::Event),
    /// A button of the system's media widgets or a headset was pressed (sent from the system's thread).
    Media,
    /// The player's engine has something new (a picture, a property, an end): see `Running::video_wake`.
    Video,
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(e: accesskit_winit::Event) -> UserEvent {
        UserEvent::Access(e)
    }
}

/// The ground colour behind everything (`surface.base`, from the design tokens).
const CLEAR: Color = swiftly_ui::components::GROUND;

/// The ground of the window while `player` (0 to 1) of the player shows: behind it the film's own black.
fn window_ground(player: f32) -> Color {
    let page = 1.0 - player.clamp(0.0, 1.0);
    Color::new(CLEAR.r * page, CLEAR.g * page, CLEAR.b * page, 1.0)
}

enum Acquired {
    /// An image to draw into; `true`: the surface no longer fits the window, fit it again AFTER this image is presented
    /// (wgpu refuses to configure a surface while one of its images is still out).
    Frame(wgpu::SurfaceTexture, bool),
    /// Nothing to draw now: the window is hidden, covered or minimised. Windows sends no `Occluded(false)` and no
    /// resize when it comes back, so the loop asks again after [`RETRY_MS`].
    Later,
    /// Ask again at once (the surface was just refitted).
    Retry,
}

/// How long to wait before asking a covered window or a failing surface for an image again.
const RETRY_MS: f64 = 100.0;

/// The wgpu side of the window.
struct Gpu {
    instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    ctx: GpuContext,
    renderer: WgpuRenderer,
    config: wgpu::SurfaceConfiguration,
    /// The window currently tells the compositor that it may be see-through (its corners are cut).
    see_through: bool,
    /// Set by the driver callback when the device is gone (driver reset, GPU removed): everything is built again.
    lost: Arc<std::sync::atomic::AtomicBool>,
    /// The video layer under the UI; `None` = the player screen copies frames into the image page (CPU path).
    video: Option<crate::frame_surface::GpuVideoHost>,
    /// Milliseconds the last `draw` spent recording and submitting the picture, and handing the image to the swap chain.
    last_render_ms: f64,
    last_present_ms: f64,
    /// Same, for what `draw` does before the renderer (view, video sync, window corner).
    last_prelude_ms: f64,
    /// `SWIFTLY_DESKTOP_TRACE_GPU=1`: wait for the graphics hardware after every picture, to see how long it really runs
    /// (the swap-chain refit of the next resize otherwise waits for it unseen). Slows the app down; measuring only.
    probe_gpu: bool,
    last_gpu_ms: f64,
    last_draw_ms: f64,
}

impl Gpu {
    fn new(
        event_loop: &ActiveEventLoop,
        window: Arc<Window>,
        alpha: bool,
        opts_dump: bool,
    ) -> Result<Gpu, String> {
        let build = |backends: wgpu::Backends| -> Result<_, String> {
            let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
                event_loop.owned_display_handle(),
            ));
            // The standard wgpu switch (`WGPU_BACKEND=dx12`) still picks the graphics API, for measuring one against another.
            desc.backends = wgpu::Backends::from_env().unwrap_or(backends);
            let instance = wgpu::Instance::new(desc);
            let surface = instance
                .create_surface(Arc::clone(&window))
                .map_err(|e| format!("create_surface: {e}"))?;
            let ctx = pollster::block_on(GpuContext::from_instance(&instance, Some(&surface)))
                .map_err(|e| e.to_string())?;
            Ok((instance, surface, ctx))
        };
        let all = wgpu::Backends::VULKAN
            | wgpu::Backends::DX12
            | wgpu::Backends::METAL
            | wgpu::Backends::GL;
        // Vulkan first only when the Windows video GPU way is asked for (it shares images with the engine through Vulkan's
        // Win32 memory export); DX12 and the rest stay as the way out. Every other case tries all backends, as before.
        let t_gpu = Instant::now();
        let (instance, surface, ctx) = if swiftly_render::vulkan_first() {
            build(wgpu::Backends::VULKAN).or_else(|e| {
                eprintln!(
                    "swiftly-desktop: no Vulkan adapter for the window ({e}); trying the others"
                );
                build(all)
            })?
        } else {
            build(all)?
        };
        crate::stats::phase("graphics instance, adapter, device", t_gpu);
        let t_renderer = Instant::now();
        let size = window.inner_size();
        let mut config = ctx
            .surface_config(&surface, size.width.max(1), size.height.max(1))
            .ok_or("the adapter cannot present to this window")?;
        if opts_dump
            && ctx
                .adapter()
                .get_texture_format_features(config.format)
                .allowed_usages
                .contains(wgpu::TextureUsages::COPY_SRC)
            && surface
                .get_capabilities(ctx.adapter())
                .usages
                .contains(wgpu::TextureUsages::COPY_SRC)
        {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = if cfg!(windows) { 2 } else { 1 };
        // Cut corners need an alpha channel the compositor reads, premultiplied like the renderer's output. A backend
        // that does not offer it keeps the opaque surface, and the window stays square.
        if alpha
            && surface
                .get_capabilities(ctx.adapter())
                .alpha_modes
                .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        }
        surface.configure(ctx.device(), &config);
        let renderer = WgpuRenderer::new(&ctx, config.format).map_err(|e| e.to_string())?;
        crate::stats::phase("swap chain + renderer pipelines", t_renderer);
        // wgpu panics on an error nobody caught (that ended the app without a word); log it and carry on instead.
        let seen = Arc::new(std::sync::atomic::AtomicU32::new(0));
        ctx.device()
            .on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
                if seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 20 {
                    eprintln!("swiftly-desktop: wgpu error: {e}");
                    crate::crash::note_error("wgpu error", &e.to_string());
                }
            }));
        let lost = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        ctx.device()
            .set_device_lost_callback(move |reason, message| {
                if reason != wgpu::DeviceLostReason::Destroyed {
                    crate::crash::note_error("gpu device lost", &message);
                    flag.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            });
        #[cfg(all(feature = "mpv", any(target_os = "linux", windows)))]
        crate::dmabuf_import::announce(&ctx);
        let video =
            crate::frame_surface::GpuVideoHost::new(ctx.device().limits().max_texture_dimension_2d);
        Ok(Gpu {
            video,
            instance,
            window,
            surface,
            ctx,
            renderer,
            config,
            see_through: alpha,
            lost,
            last_render_ms: 0.0,
            last_present_ms: 0.0,
            last_prelude_ms: 0.0,
            probe_gpu: std::env::var_os("SWIFTLY_DESKTOP_TRACE_GPU").is_some(),
            last_gpu_ms: 0.0,
            last_draw_ms: 0.0,
        })
    }

    fn resize(&mut self, w: u32, h: u32) {
        // A size past the device limit is a validation error, which would be an uncaught wgpu panic.
        let max = self.ctx.device().limits().max_texture_dimension_2d.max(1);
        self.config.width = w.clamp(1, max);
        self.config.height = h.clamp(1, max);
        self.surface.configure(self.ctx.device(), &self.config);
    }

    fn device_lost(&self) -> bool {
        self.lost.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn acquire(&mut self) -> Acquired {
        use wgpu::CurrentSurfaceTexture as C;
        match self.surface.get_current_texture() {
            C::Success(f) => Acquired::Frame(f, false),
            // Still usable: draw it, then fit the surface to the window (`resize` while the image is out is an error).
            C::Suboptimal(f) => Acquired::Frame(f, true),
            C::Occluded | C::Timeout | C::Validation => Acquired::Later,
            C::Outdated => {
                let s = self.window.inner_size();
                self.resize(s.width, s.height);
                Acquired::Retry
            }
            C::Lost => match self.instance.create_surface(Arc::clone(&self.window)) {
                Ok(s) => {
                    self.surface = s;
                    let size = self.window.inner_size();
                    self.resize(size.width, size.height);
                    Acquired::Retry
                }
                Err(_) => Acquired::Later,
            },
        }
    }

    fn draw(
        &mut self,
        frame: wgpu::SurfaceTexture,
        list: &DrawList,
        shell: &Shell,
        dump: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let draw_began = Instant::now();
        self.renderer.set_video_top(shell.strip_px());
        if let Some(host) = &self.video {
            host.sync(&shell.video(), &mut self.renderer);
        }
        let corner = crate::window_rules::frame_corner_px(
            self.config.alpha_mode == wgpu::CompositeAlphaMode::PreMultiplied,
            self.window.scale_factor() as f32,
            self.window.fullscreen().is_some(),
            self.window.is_maximized(),
        );
        self.renderer.set_window_corner(corner);
        // A window without cut corners says that it is opaque, so the compositor need not blend it (a film in fullscreen).
        // The hint is part of the surface state that this frame's present commits.
        if self.see_through != (corner > 0.0) {
            self.see_through = corner > 0.0;
            self.window.set_transparent(self.see_through);
        }
        // The player's ground is black like the Mac's: the letterbox, and the whole window once the controls are gone. It
        // comes and goes with the player's fade.
        let ground = window_ground(shell.player_shown());
        let render_began = Instant::now();
        self.last_prelude_ms = render_began.duration_since(draw_began).as_secs_f64() * 1000.0;
        // The texture entry point, not the view one: a view cannot be copied from, so frosted glass would show its tint only
        // (no blur, no saturation). `draw_to` blurs on the GPU when the swapchain image allows a copy, else it draws as `draw`.
        shell.with_sources(|src| self.renderer.draw_to(list, &frame.texture, ground, src));
        self.last_render_ms = render_began.elapsed().as_secs_f64() * 1000.0;
        if self.probe_gpu {
            let gpu_began = Instant::now();
            let _ = self.ctx.device().poll(wgpu::PollType::wait_indefinitely());
            self.last_gpu_ms = gpu_began.elapsed().as_secs_f64() * 1000.0;
        }
        // The readback copies the very texture that is presented next: what the swapchain shows.
        let dumped = dump.map(|path| {
            crate::dump::dump_texture(&self.ctx, &frame.texture, self.config.format, path)
        });
        self.window.pre_present_notify();
        let present_began = Instant::now();
        self.ctx.queue().present(frame);
        self.last_present_ms = present_began.elapsed().as_secs_f64() * 1000.0;
        self.last_draw_ms = draw_began.elapsed().as_secs_f64() * 1000.0;
        dumped.unwrap_or(Ok(()))
    }
}

/// Shows the window and gives it the keyboard (not the off-screen test window, which must never take focus).
fn reveal(window: &Window, offscreen: bool) {
    window.set_visible(true);
    if !offscreen {
        window.focus_window();
    }
}

/// Whether the event loop talks to a Wayland compositor (not X11, not another system).
fn on_wayland(event_loop: &ActiveEventLoop) -> bool {
    #[cfg(target_os = "linux")]
    {
        winit::platform::wayland::ActiveEventLoopExtWayland::is_wayland(event_loop)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = event_loop;
        false
    }
}

struct Running {
    window: Arc<Window>,
    gpu: Gpu,
    shell: Shell,
    /// The previous frame asked for this one (continuous animation), as opposed to an input event.
    continuous: bool,
    /// The redraw was asked by the idle poll of the real app (not by input): it presents only if the picture changed.
    idle_poll: bool,
    /// The engine woke the window since the last frame (a new picture or a property of the film), and nothing else did
    /// (`other`): the frame may reuse the last built picture of the interface and only bring the video up to date.
    video_wake: bool,
    /// Something other than the engine asked for a frame (input, a window event, another view model's answer).
    other: bool,
    /// The last built picture of the interface while a film plays and nothing animates, and when it was built (ms).
    held: Option<(DrawList, f64)>,
    /// The build a reused draw still owes, so that the engine's last wake is read too.
    owed: crate::window_rules::OwedBuild,
    /// Fingerprint of the last picture an idle poll looked at.
    last_fp: Option<u64>,
    size_px: (u32, u32),
    /// The scale factor of the OS for this window (the interface draws at `scale * ui_factor`).
    scale: f32,
    /// The chosen interface size (`oberflaecheGroesse`) as a factor, 1.0 = as the OS says.
    ui_factor: f32,
    /// The screen-reader adapter (UI Automation on Windows, AT-SPI on Linux).
    adapter: accesskit_winit::Adapter,
    /// A screen reader is connected: the tree is rebuilt and published after frames.
    a11y_active: bool,
    /// Centres of the published nodes (window points), to turn a reader's Click into a tap.
    a11y_centres: std::collections::HashMap<u64, (f32, f32)>,
    /// When the tree was last published (ms), to thin it out while an animation runs.
    a11y_at: f64,
    /// What the window told the input method (open only over a text field, password purpose, caret rectangle).
    ime: crate::ime::ImeSync,
    /// The cursor is hidden with the player's controls.
    cursor_hidden: bool,
    /// The window state from before the open player, to return to when it closes.
    player_window: crate::window_rules::PlayerWindow,
    /// The system's media widgets (SMTC, MPRIS); only in the real app.
    media: Option<crate::media_keys::MediaSync<crate::os_media::OsMedia>>,
    /// Embedded libmpv has no native video window to keep the screen awake for us (Windows power request, Linux portal).
    #[cfg(any(
        windows,
        all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        )
    ))]
    keep_awake: crate::keep_awake::KeepAwake,
    /// The Discord presence worker (the real app only, and only where it can run).
    discord: Option<crate::discord_link::Presence>,
    /// When the presence was last looked at without another reason to draw (ms, app clock).
    discord_at: f64,
    /// Addresses whose activation token the compositor has not answered yet (`browser_open`).
    opening: crate::browser_open::Waiting<winit::event_loop::AsyncRequestSerial>,
}

/// The native window handle SMTC needs (`None` off Windows).
fn hwnd_of(window: &Window) -> Option<*mut std::ffi::c_void> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    }
}

impl Running {
    /// The one way out of the window loop for everything the user or a script starts (close button, Ctrl+Q, the window's
    /// own close, `--quit-after`, a script's `quit`): a running player stops and reports its position and the stop
    /// first. The report is a task on the runtime, so the loop gives it a moment. A path that only called `exit` left
    /// the server with a film that never stopped (a quit while paused sent Playing and Progress, no Stopped).
    fn leave(&mut self, event_loop: &ActiveEventLoop, now: f64) {
        if self.shell.window_closing(now) {
            std::thread::sleep(std::time::Duration::from_millis(800));
        }
        event_loop.exit();
    }

    /// Opens an address in the browser with this window's activation token, so an already running browser comes to
    /// the front (Wayland/X11, see `browser_open`); where there is no token the opener starts at once.
    fn open_url(&mut self, url: String, now_ms: f64) {
        #[cfg(target_os = "linux")]
        if std::env::var_os("SWIFTLY_NO_BROWSER").is_none() {
            use winit::platform::startup_notify::WindowExtStartupNotify;
            if let Ok(serial) = self.window.request_activation_token() {
                self.opening.add(serial, url, now_ms);
                return;
            }
        }
        let _ = now_ms;
        let _ = crate::signin_flows::open_url(&url);
    }

    /// Publishes the tree of the screen in front when a screen reader is connected.
    fn publish_tree(&mut self) {
        let (title, nodes) = self.shell.a11y_nodes();
        let scale = self.shell.scale();
        let centres = &mut self.a11y_centres;
        self.adapter.update_if_active(|| {
            let built = crate::a11y_bridge::build(title, &nodes, scale);
            *centres = built.centres;
            built.update
        });
    }
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    opts: Options,
    start: Instant,
    /// Total time the scripted shots took (see [`App::now`]).
    shot_pause: Duration,
    run: Option<Running>,
    stats: Option<FrameStats>,
    /// `SWIFTLY_FRAME_TRACE`: a line per frame.
    frame_trace: Option<crate::stats::FrameTrace>,
    mods: ModifiersState,
    failure: Option<String>,
    verbose_events: bool,
    /// Frames presented so far, and whether `--dump-frame` has been written.
    frames_drawn: u32,
    dumped: bool,
    touch_next: usize,
    /// `--script`: the steps still to run, and the frame a step asked to dump.
    script: Option<crate::script::Script>,
    /// The `anchor` step's point (window points) for `move-from`.
    script_anchor: Option<(f64, f64)>,
    shot: Option<std::path::PathBuf>,
    /// A `wait-images` gave up: the next shot is saved as `<name>.FAILED.png`.
    images_failed: bool,
    /// Single instance, launches, input-to-present timer.
    extras: crate::window_extras::Extras,
    /// A script step is running: its presses are not the real button, so no window drag may follow them (the system
    /// would wait in its move/size loop for a release that never comes, and the window could not close).
    synthetic: bool,
    /// The loop was asked to stop and the system's move/size loop (if any) has been told to end.
    quit_noted: bool,
    /// The pointer in physical pixels.
    cursor_px: (f64, f64),
    /// The window edge the pointer is on (a press there starts a resize; the caption strip's window has no system frame).
    edge: Option<crate::window_strip::Edge>,
    /// No surface image could be had: draw again at this time (ms).
    retry_at: Option<f64>,
    /// The next toggle of a focused field's caret (ms): the page draws once then, not at every vsync.
    caret_at: Option<f64>,
    /// Immediate retries in a row.
    retries: u8,
    /// A scale change happened: the title bar's dark mode is set again with the resize that follows it (Windows
    /// resets it while it moves the window to the new scale).
    retheme: bool,
    /// Time from a `Resized` event to the frame presented at that size (printed with `SWIFTLY_DESKTOP_TRACE=1`).
    resize_latency: crate::resize_latency::ResizeLatency,
    /// A resize asked for a redraw that has not run yet (the fallback draws when it never comes).
    resize_fallback: crate::window_rules::ResizeFallback,
    /// `SWIFTLY_RESIZE_BENCH`: the window drags itself, for the nested compositor of the live checks.
    resize_bench: Option<crate::resize_latency::ResizeBench>,
    /// The last step of the bench was asked for at this time (ms); the summary follows after a pause.
    bench_done_at: Option<f64>,
    /// Keeps the Wayland toplevel icon alive (the compositor needs its buffers as long as the window shows it).
    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ))]
    toplevel_icon: Option<crate::toplevel_icon::Held>,
    /// Keeps the window's KDE shadow alive.
    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ))]
    window_shadow: Option<crate::window_shadow::Held>,
}

impl App {
    /// The app clock in ms. Time spent writing a scripted `shot` (a 4K readback plus PNG encode, 200 to 350 ms) is left
    /// out, so a series of shots shows consecutive frames of an animation and not one frame per 300 ms of it.
    fn now(&self) -> f64 {
        (self.start.elapsed().saturating_sub(self.shot_pause)).as_secs_f64() * 1000.0
    }

    /// The wall-clock instant of the app-clock time `ms` (see [`App::now`]): every wake-up deadline goes through here.
    fn instant_of(&self, ms: f64) -> Instant {
        wall_deadline(self.start, self.shot_pause, ms)
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let entered = Instant::now();
        let now_ms = self.now();
        if self.verbose_events {
            eprintln!("swiftly-desktop: redraw at {now_ms:.1} ms");
        }
        self.resize_fallback.drawn();
        let retried = self.retry_at.take().is_some();
        self.run_script(event_loop, now_ms);
        self.note_quit(event_loop);
        let Some(run) = self.run.as_mut() else { return };
        // Windows resets the dark title bar after some DPI changes and winit's `set_theme` does not repeat it.
        crate::win_dark::ensure(&run.window);
        // The driver took the device away (reset, GPU removed): build surface, device and renderer again.
        if run.gpu.device_lost() {
            let see_through = run.gpu.see_through;
            match Gpu::new(
                event_loop,
                Arc::clone(&run.window),
                crate::window_rules::window_wants_alpha(
                    crate::window_strip::wanted(self.opts.form),
                    on_wayland(event_loop),
                ),
                self.opts.dump_frame.is_some() || self.opts.script.is_some(),
            ) {
                Ok(g) => {
                    run.gpu = g;
                    // The window is the same one: what it was last told still holds.
                    run.gpu.see_through = see_through;
                    run.last_fp = None;
                }
                Err(e) => {
                    self.failure = Some(format!("gpu lost and not recoverable: {e}"));
                    event_loop.exit();
                    return;
                }
            }
        }
        let size = run.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        // The player's fullscreen button, double-click, F and Esc ask the window; the cursor hides with the controls.
        let mut full = run.window.fullscreen().is_some();
        // The window goes back to what it was before the player, whichever way the player closed.
        let (state, restore) = run.player_window.step(run.shell.player_open(), full);
        run.player_window = state;
        if restore == crate::window_rules::Restore::LeaveFullscreen {
            crate::script::trace("player closed: leave fullscreen");
            crate::window_rules::set_fullscreen(&run.window, false);
            full = false;
        }
        run.shell.set_fullscreen(full);
        for e in run.shell.take_effects() {
            match e {
                crate::effects::Effect::OpenUrl(url) => run.open_url(url, now_ms),
                other => crate::effects::perform(&other),
            }
        }
        for url in run.opening.expired(now_ms) {
            let _ = crate::signin_flows::open_url(&url);
        }
        // The system's media widgets: tell them what plays, and let their buttons drive the player.
        if let Some(m) = run.media.as_mut() {
            m.update(run.shell.now_playing().as_ref(), now_ms);
            for intent in m.intents(now_ms) {
                run.shell.player_intent(intent, now_ms);
            }
        }
        // The Discord presence: what plays, when the switch is on; nothing is sent while it is off.
        if let Some(d) = run.discord.as_mut() {
            let unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |t| t.as_secs_f64());
            let playing = run.shell.now_playing();
            d.update(playing.as_ref(), run.shell.discord_allowed(), unix);
        }
        if run.shell.take_fullscreen_request() {
            crate::script::trace("fullscreen toggle");
            crate::window_rules::set_fullscreen(&run.window, run.window.fullscreen().is_none());
        }
        // At a window edge the cursor shows the resize, whatever the player's controls do.
        let hide = run.shell.cursor_hidden() && self.edge.is_none();
        if hide != run.cursor_hidden {
            run.cursor_hidden = hide;
            crate::script::trace(if hide {
                "cursor hidden"
            } else {
                "cursor shown"
            });
            run.window.set_cursor_visible(!hide);
        }
        // The subtitle page sizes its sample text against the screen the window is on now.
        crate::window_extras::note_screen(&run.window);
        let scale = run.window.scale_factor() as f32;
        // The caption strip is there unless the window is fullscreen (the player's fullscreen hides it).
        run.shell.set_strip(
            crate::window_strip::wanted(self.opts.form) && run.window.fullscreen().is_none(),
            scale,
        );
        run.shell
            .set_window_state(run.window.is_maximized(), run.window.has_focus());
        // The player is a full-screen cover outside `MacScale` on Catalyst (`playerCover`, `catalyst-player.png`: the circles are 40 pt
        // in a 1280 pt window), so it is drawn 1:1 and not at the pages' 0.88.
        let ui_factor = if run.shell.player_open() {
            crate::desk::ui_factor()
        } else {
            crate::desk::render_factor()
        };
        let size_changed = (size.width, size.height) != run.size_px;
        // Where the milliseconds of this frame go (printed with `SWIFTLY_DESKTOP_TRACE=1`).
        let (mut t_refit, mut t_shell) = (0.0f64, 0.0f64);
        let redraw_began = Instant::now();
        let t_head = redraw_began.duration_since(entered).as_secs_f64() * 1000.0;
        if size_changed
            || (scale - run.scale).abs() > f32::EPSILON
            || (ui_factor - run.ui_factor).abs() > f32::EPSILON
        {
            run.size_px = (size.width, size.height);
            run.scale = scale;
            run.ui_factor = ui_factor;
            let refit_began = Instant::now();
            run.gpu.resize(size.width, size.height);
            t_refit = refit_began.elapsed().as_secs_f64() * 1000.0;
            if size_changed {
                self.resize_latency.configure_cost(t_refit);
            }
            let shell_began = Instant::now();
            run.shell.resize(run.size_px, scale * ui_factor);
            t_shell = shell_began.elapsed().as_secs_f64() * 1000.0;
        }
        // The idle poll of the real app only looks: build the picture, and present nothing when it equals the last one
        // (acquiring and presenting a swap-chain image four times a second cost 4.7 % of a core on a Windows machine).
        let announce_began = Instant::now();
        if let Some(host) = &run.gpu.video {
            host.announce(
                &run.shell.video(),
                (
                    run.size_px.0,
                    run.size_px.1.saturating_sub(run.shell.strip_px()),
                ),
            );
        }
        let t_announce = announce_began.elapsed().as_secs_f64() * 1000.0;
        let mut pre: Option<(DrawList, bool)> = None;
        if std::mem::take(&mut run.idle_poll) && self.shot.is_none() {
            // The same clock as every other frame: a wall-clock time here ran ahead of it by the shots' pause.
            let (list, more) = run.shell.frame(now_ms);
            run.owed.built(now_ms);
            let fp = fingerprint(&list);
            if !more && run.last_fp == Some(fp) {
                return;
            }
            run.last_fp = Some(fp);
            pre = Some((list, more));
        } else {
            run.last_fp = None;
        }
        let acquire_began = Instant::now();
        let acquired = run.gpu.acquire();
        let t_acquire = acquire_began.elapsed().as_secs_f64() * 1000.0;
        if size_changed {
            self.resize_latency.acquire_wait(t_acquire);
        }
        let (frame, refit) = match acquired {
            Acquired::Frame(f, refit) => {
                self.retries = 0;
                (f, refit)
            }
            Acquired::Retry if self.retries < 3 => {
                self.retries += 1;
                run.window.request_redraw();
                return;
            }
            Acquired::Retry | Acquired::Later => {
                if self.stats.is_some() || self.verbose_events {
                    eprintln!(
                        "swiftly-desktop: no surface image now (window covered or surface busy), asking again"
                    );
                }
                self.retry_at = Some(now_ms + RETRY_MS);
                return;
            }
        };
        // The clock is read after the (vsync-blocking) acquire, so frame times are vsync-aligned.
        let began = Instant::now();
        let now = began
            .duration_since(self.start)
            .saturating_sub(self.shot_pause)
            .as_secs_f64()
            * 1000.0;
        let layout_began = Instant::now();
        // A film plays and only its engine woke the window: the interface did not change, so the last built picture of it
        // is drawn again over the new video picture instead of laying out and painting the whole tree at the video's
        // rate. The interface is built anew when anything else asked, when it animates, and at the idle poll's pace
        // (a clock, a progress bar, an end of file arrive through the same wake).
        let reuse = run.video_wake
            && !run.other
            && !run.continuous
            && !retried
            && !size_changed
            && pre.is_none()
            && self.shot.is_none()
            && self.opts.dump_frame.is_none()
            && self.resize_bench.is_none()
            && run.held.as_ref().is_some_and(|(_, at)| {
                now - *at < crate::window_rules::VIDEO_UI_PERIOD_MS && now >= *at
            });
        let mut built_at = now;
        let (list, more) = match pre.take() {
            Some(p) => p,
            None if reuse => match run.held.take() {
                Some((list, at)) => {
                    built_at = at;
                    // The interface is the old one, the video picture must not be: without this the host drops the
                    // video layer in this draw (no live player seen) and the picture stands still.
                    run.shell.player_video_step();
                    run.owed.reused(built_at);
                    (list, false)
                }
                None => {
                    run.owed.built(now);
                    run.shell.frame(now)
                }
            },
            None => {
                run.owed.built(now);
                crate::stats::UI_BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                // A frame can open the player itself (the film finished loading): `frame_settled` builds it at its own size.
                let out = run.shell.frame_settled(now, scale);
                run.ui_factor = run.shell.wanted_factor();
                out
            }
        };
        run.video_wake = false;
        run.other = false;
        let t_layout = layout_began.elapsed().as_secs_f64() * 1000.0;
        self.frames_drawn += 1;
        while let Some(&(at, code, x, y)) = self.opts.touch_script.get(self.touch_next)
            && at <= self.frames_drawn
        {
            self.touch_next += 1;
            run.shell.finger_id(0, code, (x, y), now);
        }
        let shot = self.shot.take();
        let dump = shot.as_deref().or_else(|| {
            (self.opts.dump_frame.as_deref())
                .filter(|_| !self.dumped && self.frames_drawn >= self.opts.after_frames.max(1))
        });
        let (soft, all) = if shot.is_some() {
            list.soft_letters()
        } else {
            (0, 0)
        };
        let draw_began = Instant::now();
        let drawn = run.gpu.draw(frame, &list, &run.shell, dump);
        run.held = (!more && run.shell.player_open()).then_some((list, built_at));
        if shot.is_some() {
            self.shot_pause += draw_began.elapsed();
        }
        match drawn {
            Ok(()) if shot.is_some() => {
                crate::script::trace(&format!("letters between pixels {soft} of {all}"));
                crate::script::trace(&format!(
                    "shot {}",
                    shot.as_deref()
                        .map_or(String::new(), |p| p.display().to_string())
                ));
            }
            Ok(()) if dump.is_some() => {
                self.dumped = true;
                if self.opts.exit_after_dump {
                    event_loop.exit();
                }
            }
            Ok(()) => {}
            Err(e) => {
                self.failure = Some(format!("dump-frame: {e}"));
                event_loop.exit();
            }
        }
        if self.verbose_events {
            // What a live resize shows: the size the frame was made at against the window's size right after it was handed over.
            let now_size = run.window.inner_size();
            eprintln!(
                "swiftly-desktop: presented {}x{} at {now:.1} ms, window now {}x{}{}",
                run.size_px.0,
                run.size_px.1,
                now_size.width,
                now_size.height,
                if (now_size.width, now_size.height) == run.size_px {
                    ""
                } else {
                    " STALE"
                }
            );
            eprintln!(
                "swiftly-desktop: frame cost ms: {} refit {t_refit:.1}, layout of the shell {t_shell:.1}, wait for image {t_acquire:.1}, frame {t_layout:.1}, head {t_head:.1}, video announce {t_announce:.1}, draw prelude {:.1}, render {:.1}, gpu {:.1}, present {:.1}, draw total {:.1}, redraw so far {:.1}",
                if size_changed { "RESIZE" } else { "same size" },
                run.gpu.last_prelude_ms,
                run.gpu.last_render_ms,
                run.gpu.last_gpu_ms,
                run.gpu.last_present_ms,
                run.gpu.last_draw_ms,
                redraw_began.elapsed().as_secs_f64() * 1000.0
            );
        }
        if refit {
            let s = run.window.inner_size();
            run.gpu.resize(s.width, s.height);
            run.window.request_redraw();
        }
        // The frame for the size the window has now: the resize that asked for it is answered.
        let at_window_size = {
            let s = run.window.inner_size();
            (s.width, s.height) == run.size_px
        };
        // The app clock (`App::now`), read through the fields while `run` is borrowed.
        let presented_at = self
            .start
            .elapsed()
            .saturating_sub(self.shot_pause)
            .as_secs_f64()
            * 1000.0;
        if at_window_size
            && let Some(ms) = self.resize_latency.presented(presented_at)
            && self.verbose_events
        {
            eprintln!("swiftly-desktop: resize shown {ms:.1} ms after the Resized event");
        }
        self.extras.presented();
        let cpu_ms = began.elapsed().as_secs_f64() * 1000.0;
        if size_changed {
            self.resize_latency.frame_cost(cpu_ms);
        }
        if let Some(t) = self.frame_trace.as_mut() {
            eprintln!(
                "{}",
                t.line(
                    now,
                    t_layout,
                    run.gpu.last_prelude_ms,
                    run.gpu.last_render_ms,
                    run.gpu.last_present_ms,
                )
            );
        }
        if let Some(s) = self.stats.as_mut() {
            s.record(now, cpu_ms, run.continuous);
            s.record_phases(
                cpu_ms,
                t_layout,
                run.gpu.last_prelude_ms,
                run.gpu.last_render_ms,
                run.gpu.last_present_ms,
            );
            s.why(run.shell.frame_reason(), more);
        }
        run.continuous = more;
        // The input method opens only over a text field, and its candidate window follows the caret.
        run.ime.sync(&run.window, run.shell.ime_state());
        if run.shell.quit_asked() {
            run.leave(event_loop, now);
        }
        // A connected screen reader gets the new tree when the picture settles, and every 150 ms while it moves.
        if run.a11y_active && (!more || now - run.a11y_at >= 150.0) {
            run.a11y_at = now;
            run.publish_tree();
        }
        // A pending dump keeps the frames coming even when the picture is still.
        if more || (self.opts.dump_frame.is_some() && !self.dumped) {
            run.window.request_redraw();
        }
    }

    fn command(&mut self, event_loop: &ActiveEventLoop, cmd: Command) {
        let now = self.now();
        if cmd == Command::Quit {
            match self.run.as_mut() {
                Some(run) => run.leave(event_loop, now),
                None => event_loop.exit(),
            }
            return;
        }
        if let Some(run) = self.run.as_mut() {
            run.shell.command(cmd, now);
            run.window.request_redraw();
        }
    }

    fn input_changed(&mut self) {
        if let Some(run) = self.run.as_mut() {
            run.other = true;
            run.window.request_redraw();
        }
    }
}

/// Opens the live core and, when asked, says how long it took.
fn open_core(verbose: bool) -> Result<crate::live::Core, String> {
    let t = Instant::now();
    let opened = crate::live::Core::open();
    if verbose {
        eprintln!(
            "swiftly-desktop: core opened in {:.1} ms (settings, cache file, runtime, sign-in import)",
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    opened
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.run.is_some() {
            return;
        }
        crate::win_shell::set_app_user_model_id();
        // Linux: nobody rounds a window without a system caption, so the renderer cuts the corners and the window needs alpha.
        let alpha = crate::window_rules::window_wants_alpha(
            crate::window_strip::wanted(self.opts.form),
            on_wayland(event_loop),
        );
        let attrs = Window::default_attributes()
            .with_title(crate::window_extras::PRODUCT_NAME)
            .with_window_icon(crate::window_extras::window_icon(false))
            // The window manager owns the caption, resize edges and their DPI metrics.
            // On Wayland this requests server decorations (winit supplies the fallback).
            // inner_size and all pointer coordinates are already client-relative.
            // Windows and Linux in the desktop layout draw their own caption strip (`window_strip`); the Mac keeps its bar.
            .with_decorations(!crate::window_strip::wanted(self.opts.form))
            .with_inner_size(LogicalSize::new(
                f64::from(self.opts.size.0),
                f64::from(self.opts.size.1),
            ))
            .with_min_inner_size({
                let m = if self.opts.form == swiftly_ui::Idiom::Desktop {
                    crate::window_rules::MIN_SIZE
                } else {
                    crate::window_rules::MIN_SIZE_SMALL
                };
                LogicalSize::new(m.0, m.1)
            })
            .with_transparent(alpha)
            // The screen-reader adapter must exist before the window is shown.
            .with_visible(false);
        // The shell matches the window to its launcher by this id: the taskbar then shows the app's icon and its name
        // (without it Wayland sent no `app_id` and the taskbar showed a generic icon and the binary's name).
        #[cfg(target_os = "linux")]
        let attrs = winit::platform::wayland::WindowAttributesExtWayland::with_name(
            attrs,
            crate::window_extras::APP_ID,
            "swiftly-player",
        );
        // `--offscreen`: far outside every monitor and never activated (winit shows it with SW_SHOWNOACTIVATE), so
        // it cannot take focus or cover anything of the user's.
        #[cfg(target_os = "windows")]
        let attrs = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs
                .with_taskbar_icon(crate::window_extras::window_icon(true))
                .with_undecorated_shadow(true)
                .with_corner_preference(winit::platform::windows::CornerPreference::Round)
        };
        let attrs = if self.opts.offscreen {
            attrs
                .with_active(false)
                .with_position(winit::dpi::PhysicalPosition::new(-12000, -12000))
        } else {
            attrs
        };
        let t_resumed = self.now();
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.failure = Some(format!("window: {e}"));
                event_loop.exit();
                return;
            }
        };
        // Wayland: winit has no window icon there, so a run without an installed desktop file (the unpacked tar.gz) set
        // none; the compositor takes it through xdg-toplevel-icon-v1 where it offers that.
        #[cfg(all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        ))]
        {
            let t = Instant::now();
            let pictures = crate::window_extras::toplevel_pictures();
            crate::stats::phase("window icon pictures", t);
            self.toplevel_icon = crate::toplevel_icon::apply(&window, &pictures);
            crate::stats::phase("window icon pictures + protocol", t);
            if std::env::var_os("SWIFTLY_TRACE").is_some() {
                eprintln!(
                    "swiftly-desktop: toplevel icon set: {}",
                    self.toplevel_icon.is_some()
                );
            }
            // A system caption brings its own shadow; the app's own caption has to ask for one.
            if crate::window_strip::wanted(self.opts.form) {
                self.window_shadow = crate::window_shadow::apply(&window);
                if std::env::var_os("SWIFTLY_TRACE").is_some() {
                    eprintln!(
                        "swiftly-desktop: window shadow set: {}",
                        self.window_shadow.is_some()
                    );
                }
            }
        }
        // The first rectangle never leaves the work area (a 1280x800 default on a 1280x800 screen with a taskbar) and is centred.
        #[cfg(target_os = "windows")]
        if !self.opts.offscreen {
            crate::win_shell::place_in_work_area(
                &window,
                if self.opts.form == swiftly_ui::Idiom::Desktop {
                    crate::window_rules::MIN_SIZE
                } else {
                    crate::window_rules::MIN_SIZE_SMALL
                },
            );
            crate::win_shell::set_taskbar_identity(&window);
        }
        // A strip that opens while the window is dragged larger shows the theme's ground, never white.
        #[cfg(target_os = "windows")]
        crate::win_backdrop::set(&window, crate::window_rules::GROUND_RGB);
        let t_access = Instant::now();
        let adapter = accesskit_winit::Adapter::with_event_loop_proxy(
            event_loop,
            &window,
            self.proxy.clone(),
        );
        crate::stats::phase("accessibility adapter", t_access);
        // Windows: the window stays hidden until the first frame is on the swap chain (below, after the shell exists), so
        // the first thing the screen ever shows is the finished Start, not an empty window. Elsewhere it is shown here:
        // Wayland maps a window only with its first buffer anyway, so it never shows an empty frame.
        #[cfg(not(target_os = "windows"))]
        reveal(&window, self.opts.offscreen);
        // The input method stays closed until a text field has the keyboard (`crate::ime::ImeSync` opens it after the
        // frame); `WindowEvent::Ime` is routed to `Shell::ime`.
        window.set_ime_allowed(false);
        window.set_theme(Some(crate::window_rules::THEME));
        {
            let proxy = self.proxy.clone();
            self.extras.started(&window, move |e| {
                proxy.send_event(UserEvent::Extra(e)).is_ok()
            });
        }
        let t_window = self.now();
        let gpu = match Gpu::new(
            event_loop,
            Arc::clone(&window),
            alpha,
            self.opts.dump_frame.is_some() || self.opts.script.is_some(),
        ) {
            Ok(g) => g,
            Err(e) => {
                self.failure = Some(format!("gpu: {e}"));
                event_loop.exit();
                return;
            }
        };
        let size = window.inner_size();
        let scale = window.scale_factor() as f32;
        let period_ms = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .map_or(1000.0 / 60.0, |mhz| 1_000_000.0 / f64::from(mhz));
        if self.opts.stats || self.verbose_events {
            let info = gpu.ctx.adapter_info();
            eprintln!(
                "swiftly-desktop: {} ({:?}, {:?}), {}x{} px at {scale}x, surface format {:?}, {:?}, latency {}, refresh period {period_ms:.2} ms",
                info.name,
                info.backend,
                info.device_type,
                size.width,
                size.height,
                gpu.config.format,
                gpu.config.present_mode,
                gpu.config.desired_maximum_frame_latency
            );
        }
        if self.opts.stats {
            self.stats = Some(FrameStats::new(period_ms, self.now()));
        }
        let t_gpu = self.now();
        let mut shell = match self.opts.home {
            _ if self.opts.live => match open_core(self.verbose_events) {
                Ok(core) => {
                    let t = Instant::now();
                    let cx = crate::frame_surface::app_cx();
                    crate::stats::phase("fonts and image page (app_cx)", t);
                    let t = Instant::now();
                    let shell = Shell::new_live(
                        (size.width, size.height),
                        scale * crate::desk::render_factor(),
                        cx,
                        self.opts.form,
                        std::sync::Arc::new(core),
                    );
                    crate::stats::phase("shell and suite", t);
                    shell
                }
                Err(e) => {
                    self.failure = Some(e);
                    event_loop.exit();
                    return;
                }
            },
            _ if self.opts.app => Shell::new_suite_state(
                (size.width, size.height),
                scale * crate::desk::render_factor(),
                crate::frame_surface::app_cx(),
                self.opts.form,
                self.opts
                    .app_state
                    .unwrap_or(crate::home_data::Scenario::Ready),
            ),
            Some(scenario) => Shell::new_home(
                (size.width, size.height),
                scale * crate::desk::render_factor(),
                crate::frame_surface::app_cx(),
                scenario,
            ),
            None => Shell::new(
                (size.width, size.height),
                scale * crate::desk::render_factor(),
                crate::frame_surface::app_cx(),
            ),
        };
        if self.opts.autoplay {
            shell.enable_autoplay();
        }
        let now = self.now();
        if self.verbose_events {
            eprintln!(
                "swiftly-desktop: start-up ms: before window {t_resumed:.1}, window + accessibility + icon {:.1}, graphics {:.1}, core + shell {:.1}",
                t_window - t_resumed,
                t_gpu - t_window,
                now - t_gpu
            );
        }
        self.extras.deliver_start(&mut shell, now);
        window.request_redraw();
        // A picture that finishes while the app is idle asks for a frame (the idle poll only looks four times a second,
        // and not at all while the last picture shows nothing new).
        {
            let proxy = self.proxy.clone();
            swiftly_images::loader::set_arrival_waker(std::sync::Arc::new(move || {
                let _ = proxy.send_event(UserEvent::Media);
            }));
        }
        {
            let proxy = self.proxy.clone();
            crate::live_play::set_video_waker(std::sync::Arc::new(move || {
                let _ = proxy.send_event(UserEvent::Video);
            }));
        }
        let media = (self.opts.live && !self.opts.offscreen)
            .then(|| {
                let proxy = self.proxy.clone();
                crate::os_media::OsMedia::open(hwnd_of(&window), move || {
                    let _ = proxy.send_event(UserEvent::Media);
                })
            })
            .flatten()
            .map(crate::media_keys::MediaSync::new);
        self.run = Some(Running {
            window,
            gpu,
            shell,
            continuous: false,
            idle_poll: false,
            last_fp: None,
            size_px: (size.width, size.height),
            scale,
            ui_factor: crate::desk::render_factor(),
            adapter,
            a11y_active: false,
            a11y_centres: std::collections::HashMap::new(),
            a11y_at: 0.0,
            ime: crate::ime::ImeSync::default(),
            cursor_hidden: false,
            player_window: crate::window_rules::PlayerWindow::default(),
            media,
            #[cfg(any(
                windows,
                all(
                    unix,
                    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
                )
            ))]
            keep_awake: crate::keep_awake::KeepAwake::default(),
            discord: (self.opts.live && !self.opts.offscreen && crate::discord_link::AVAILABLE)
                .then(crate::discord_link::Presence::real),
            discord_at: 0.0,
            opening: crate::browser_open::Waiting::default(),
            video_wake: false,
            owed: crate::window_rules::OwedBuild::default(),
            other: false,
            held: None,
        });
        // Windows: draw the first frame now, in the hidden window, and show the window only after it. (A hidden window
        // gets no `RedrawRequested` there, so the frame is asked for directly.) If that frame could not be presented
        // the window still opens, empty, as before; it never stays invisible.
        #[cfg(target_os = "windows")]
        {
            self.redraw(event_loop);
            if let Some(run) = self.run.as_ref() {
                if self.verbose_events {
                    eprintln!(
                        "swiftly-desktop: window shown at {:.1} ms, after the first frame",
                        self.now()
                    );
                }
                reveal(&run.window, self.opts.offscreen);
                // A frame that asked for the next one (a running animation) asked a window that was not shown yet.
                run.window.request_redraw();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        let now = self.now();
        if let UserEvent::Video = event {
            crate::stats::VIDEO_WAKES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Some(run) = self.run.as_mut() {
                run.video_wake = true;
                run.window.request_redraw();
            }
            return;
        }
        if let Some(run) = self.run.as_mut() {
            run.other = true;
        }
        let ev = match event {
            UserEvent::Access(ev) => ev,
            UserEvent::Media | UserEvent::Video => {
                if let Some(run) = self.run.as_ref() {
                    run.window.request_redraw();
                }
                return;
            }
            UserEvent::Extra(ev) => {
                if let Some(run) = self.run.as_mut()
                    && self.extras.handle(ev, &run.window, &mut run.shell, now)
                {
                    run.window.request_redraw();
                }
                return;
            }
        };
        let Some(run) = self.run.as_mut() else { return };
        match ev.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                run.a11y_active = true;
                run.publish_tree();
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => run.a11y_active = false,
            accesskit_winit::WindowEvent::ActionRequested(req) => {
                if let crate::a11y_bridge::Wanted::Click(id) = crate::a11y_bridge::wanted(&req)
                    && let Some(&at) = run.a11y_centres.get(&id)
                {
                    run.shell.tap_at(at, now);
                    run.window.request_redraw();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        self.extras.arrived(&event);
        if !matches!(event, WindowEvent::RedrawRequested)
            && let Some(run) = self.run.as_mut()
        {
            run.other = true;
        }
        let now = self.now();
        if self.verbose_events
            && matches!(
                event,
                WindowEvent::MouseWheel { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::Focused(_)
                    | WindowEvent::CursorEntered { .. }
                    | WindowEvent::CursorLeft { .. }
            )
        {
            eprintln!("swiftly-desktop: {now:.0} ms {event:?}");
        }
        if let Some(run) = self.run.as_mut() {
            run.adapter.process_event(&run.window, &event);
        }
        match event {
            WindowEvent::DroppedFile(path) => self.extras.dropped(&path),
            #[cfg(target_os = "linux")]
            WindowEvent::ActivationTokenDone { serial, token } => {
                if let Some(url) = self.run.as_mut().and_then(|run| run.opening.done(&serial)) {
                    let _ = crate::signin_flows::open_url_with(&url, Some(&token.into_raw()));
                }
            }
            // Dark only by design (no light variant in the design): the title bar stays dark whatever the system says.
            WindowEvent::ThemeChanged(_) => {
                if let Some(run) = &self.run {
                    run.window.set_theme(Some(crate::window_rules::THEME));
                }
            }
            WindowEvent::CloseRequested => {
                // A running player reports its position and stop before the process ends; the report is a task on
                // the runtime, so give it a moment.
                match self.run.as_mut() {
                    Some(run) => run.leave(event_loop, now),
                    None => event_loop.exit(),
                }
            }
            WindowEvent::RedrawRequested => {
                if self.verbose_events {
                    eprintln!("swiftly-desktop: RedrawRequested at {now:.0} ms");
                }
                self.redraw(event_loop);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                    self.retheme = true;
                }
                // The window the system resized for the new scale must stay inside the work area (Windows).
                #[cfg(target_os = "windows")]
                if let Some(run) = &self.run
                    && !self.opts.offscreen
                {
                    crate::win_shell::keep_in_work_area(
                        &run.window,
                        if self.opts.form == swiftly_ui::Idiom::Desktop {
                            crate::window_rules::MIN_SIZE
                        } else {
                            crate::window_rules::MIN_SIZE_SMALL
                        },
                    );
                }
                if self.retheme
                    && let Some(run) = &self.run
                {
                    // Dark only by design, also after the window moved to another scale (the title bar went light).
                    run.window.set_theme(Some(crate::window_rules::THEME));
                    self.retheme = matches!(event, WindowEvent::ScaleFactorChanged { .. });
                    crate::win_dark::ensure(&run.window);
                }
                if self.verbose_events {
                    eprintln!("swiftly-desktop: Resized event at {now:.1} ms");
                }
                if matches!(event, WindowEvent::Resized(_)) {
                    self.resize_latency.resized(now);
                }
                if self.verbose_events {
                    eprintln!(
                        "swiftly-desktop: Resized handler head {:.1} ms (event at {now:.1}, handler now {:.1})",
                        (self.now() - now).max(0.0),
                        self.now()
                    );
                }
                // Live resize, the same on every OS: the event only asks for a redraw, and `RedrawRequested` fits the surface
                // and the layout to the newest size and draws once. A drag queues one event per step; a frame per step refits
                // the swap chain every time (wgpu waits for the device and builds a new one: 0.6 ms on Linux, 18-80 ms on
                // Windows) and queues a frame behind each. Linux: winit holds `RedrawRequested` until the compositor's frame
                // callback of the last frame arrived, so one frame is in flight (a frame per configure made KWin queue
                // hundreds of frames, seconds behind the pointer). Windows: the resize queues a `WM_PAINT` that the system's
                // size loop delivers as `RedrawRequested`. Every event after a frame at the window's size is skipped.
                let current = self.run.as_ref().is_some_and(|run| {
                    let s = run.window.inner_size();
                    crate::window_rules::resize_is_stale(
                        (s.width, s.height),
                        run.size_px,
                        run.window.scale_factor() as f32,
                        run.scale,
                        matches!(event, WindowEvent::ScaleFactorChanged { .. }),
                    )
                });
                if self.run.is_some() && !current {
                    if crate::window_rules::resize_draws_in_event(
                        crate::resize_latency::inline_resize_frames(),
                    ) {
                        self.redraw(event_loop);
                    } else if let Some(run) = &self.run {
                        // The next `RedrawRequested` draws the newest size once (scale changes too); if it never comes,
                        // `about_to_wait` draws after `RESIZE_FALLBACK_MS`.
                        self.resize_fallback.asked(now);
                        run.window.request_redraw();
                    }
                }
            }
            WindowEvent::Occluded(hidden) => {
                if self.verbose_events {
                    eprintln!("swiftly-desktop: Occluded({hidden})");
                }
                if !hidden {
                    self.input_changed();
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                if let Some(run) = self.run.as_mut() {
                    run.shell.set_shift(self.mods.shift_key());
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let text = event.text.as_ref().map(|t| t.as_str());
                let pressed = event.state == ElementState::Pressed;
                self.key_input(
                    event_loop,
                    &event.logical_key,
                    text,
                    pressed,
                    event.repeat,
                    now,
                );
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer_moved(position.x, position.y, now);
            }
            WindowEvent::Focused(true) => {
                if let Some(run) = self.run.as_mut() {
                    crate::win_dark::ensure(&run.window);
                    run.shell.window_activated();
                }
                self.input_changed();
            }
            WindowEvent::Focused(false) => {
                self.input_changed();
                if let Some(s) = self.run.as_mut().and_then(|r| r.shell.suite_mut()) {
                    s.window_inactive();
                    if s.cancel_top_search() {
                        self.input_changed();
                    }
                }
                // Focus lost with a button down (alt-tab, a dialog): its release goes elsewhere.
                if let Some(run) = self.run.as_mut() {
                    run.shell.release_stale(now);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(run) = self.run.as_mut() {
                    run.shell.cursor_left(now);
                }
                self.input_changed();
            }
            WindowEvent::MouseInput { state, button, .. } => match button {
                MouseButton::Left => self.primary_pressed(state == ElementState::Pressed, now),
                MouseButton::Right if state == ElementState::Pressed => {
                    if let Some(run) = self.run.as_mut() {
                        run.shell.secondary_button(now);
                    }
                    self.input_changed();
                }
                MouseButton::Back if state == ElementState::Pressed => {
                    self.command(event_loop, Command::Back);
                }
                MouseButton::Forward if state == ElementState::Pressed => {
                    self.command(event_loop, Command::Forward);
                }
                _ => {}
            },
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let Some(run) = self.run.as_mut() else { return };
                if self.verbose_events {
                    eprintln!(
                        "swiftly-desktop: MouseWheel {delta:?} {phase:?} blocked_by_press={}",
                        run.shell.wheel_blocked()
                    );
                }
                let d = match delta {
                    MouseScrollDelta::LineDelta(x, y) => WheelDelta::Lines(x, y),
                    MouseScrollDelta::PixelDelta(p) => {
                        let s = f64::from(run.shell.scale());
                        WheelDelta::Points((p.x / s) as f32, (p.y / s) as f32)
                    }
                };
                let phase = match phase {
                    TouchPhase::Started => WheelPhase::Started,
                    TouchPhase::Moved => WheelPhase::Moved,
                    TouchPhase::Ended => WheelPhase::Ended,
                    TouchPhase::Cancelled => WheelPhase::Cancelled,
                };
                run.shell.wheel(d, Some(phase), now);
                self.input_changed();
            }
            WindowEvent::Touch(t) => {
                if let Some(run) = self.run.as_mut() {
                    let code = match t.phase {
                        TouchPhase::Started => 0,
                        TouchPhase::Moved => 1,
                        TouchPhase::Ended => 2,
                        TouchPhase::Cancelled => 3,
                    };
                    run.shell
                        .finger_id(t.id, code, (t.location.x, t.location.y), now);
                }
                self.input_changed();
            }
            WindowEvent::Ime(ime) => {
                let ev = match ime {
                    WinitIme::Preedit(text, cursor) => Ime::Preedit(text, cursor),
                    WinitIme::Commit(text) => Ime::Commit(text),
                    WinitIme::Enabled | WinitIme::Disabled => Ime::Cancel,
                };
                if let Some(run) = self.run.as_mut()
                    && run.shell.ime(&ev)
                {
                    self.input_changed();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = self.now();
        // The caption strip's buttons and its double click.
        if let Some(run) = self.run.as_mut() {
            use crate::desk::WinAction as A;
            match run.shell.peek_window_action() {
                Some(A::Minimize) => {
                    run.shell.take_window_action();
                    run.window.set_minimized(true);
                }
                Some(A::ToggleMaximize) => {
                    run.shell.take_window_action();
                    if run.window.fullscreen().is_none() {
                        run.window.set_maximized(!run.window.is_maximized());
                    }
                }
                Some(A::Close) => {
                    run.shell.take_window_action();
                    run.leave(event_loop, now);
                }
                _ => {}
            }
        }
        self.note_quit(event_loop);
        // This runs even when minimised, when there is no drawable surface. Pausing or closing must still release
        // the request, and audio/video that continues in the background must still prevent idle sleep.
        #[cfg(any(
            windows,
            all(
                unix,
                not(any(target_os = "macos", target_os = "ios", target_os = "android"))
            )
        ))]
        if let Some(run) = self.run.as_mut() {
            let playing = self.opts.live
                && !self.opts.offscreen
                && run.shell.now_playing().is_some_and(|p| p.playing);
            if let Err(error) = run.keep_awake.update(playing) {
                eprintln!("swiftly-desktop: could not keep the screen awake: {error}");
            }
        }
        let mut wake: Option<f64> = None;
        if let Some(s) = self.stats.as_mut() {
            if let Some(line) = s.report(now) {
                eprintln!("{line}");
            }
            wake = Some(s.next_report_ms());
        }
        // A script that only waits lets the app idle until the pause ends, as the real app does between inputs.
        if let Some(script) = self.script.as_ref().filter(|s| s.pending())
            && let Some(r) = self.run.as_ref()
        {
            match script
                .sleeping_until()
                .filter(|&t| t > now && self.shot.is_none())
            {
                Some(t) => wake = Some(wake.map_or(t, |w| w.min(t))),
                None => r.window.request_redraw(),
            }
        }
        // A resize asked for a redraw that never came (a frame callback the compositor did not answer, a swallowed `WM_PAINT`):
        // draw the newest size once by hand.
        if self.resize_fallback.take_due(now) && self.run.is_some() {
            if self.verbose_events || self.stats.is_some() {
                eprintln!(
                    "swiftly-desktop: resize redraw lost, drawing after {} ms",
                    crate::window_rules::RESIZE_FALLBACK_MS
                );
            }
            self.redraw(event_loop);
        }
        if let Some(at) = self.resize_fallback.wake_at() {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // The synthetic drag (`SWIFTLY_RESIZE_BENCH`): one step of the window size per interval, then the summary.
        if let Some(bench) = self.resize_bench.as_mut()
            && let Some(r) = self.run.as_ref()
        {
            let s = r.window.inner_size();
            if let Some((w, h)) = bench.due(now, (s.width, s.height)) {
                // Wayland sends no `Resized` event for a size the window asked for itself: the step is the start.
                self.resize_latency.resized(now);
                let _ = r
                    .window
                    .request_inner_size(winit::dpi::PhysicalSize::new(w, h));
                if bench.finished() {
                    self.bench_done_at = Some(now);
                }
            }
            if let Some(at) = bench.next_at() {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        if let Some(done) = self.bench_done_at {
            let report_at =
                done + crate::resize_latency::ResizeBench::settle().as_secs_f64() * 1000.0;
            if now >= report_at {
                self.bench_done_at = None;
                if let Some(line) = self.resize_latency.summary() {
                    eprintln!("swiftly-desktop: {line}");
                }
            } else {
                wake = Some(wake.map_or(report_at, |w| w.min(report_at)));
            }
        }
        if let Some(limit) = self.opts.quit_after {
            let at = limit * 1000.0;
            if now >= at {
                match self.run.as_mut() {
                    Some(run) => run.leave(event_loop, now),
                    None => event_loop.exit(),
                }
                return;
            }
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // The engine's last wake may have been spent on a reused draw: read it, no further one will come.
        if let Some(run) = self.run.as_mut() {
            if run.owed.take_due(now) {
                run.other = true;
                run.window.request_redraw();
            }
            if let Some(at) = run.owed.wake_at() {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
            // The media keys also count while the window draws nothing, a paused film included.
            if let Some(m) = run.media.as_mut() {
                for intent in m.intents(now) {
                    run.shell.player_intent(intent, now);
                    run.other = true;
                    run.window.request_redraw();
                }
            }
            // A window that draws nothing builds nothing: its player is stepped here (progress, media keys, the next episode).
            let busy = run.shell.player_steps_unseen();
            if run.owed.unseen_at(busy).is_some_and(|at| now >= at) {
                if let Some(m) = run.media.as_mut() {
                    m.update(run.shell.now_playing().as_ref(), now);
                }
                let _ = run.shell.frame(now);
                run.owed.built(now);
                run.window.request_redraw();
            }
            if let Some(at) = run.owed.unseen_at(busy) {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        // A blinking caret: one frame when it toggles, instead of a frame at every vsync while the field has the focus.
        if self.caret_at.is_some_and(|at| now >= at) {
            self.caret_at = None;
            if let Some(r) = self.run.as_ref() {
                r.window.request_redraw();
            }
        }
        if self.caret_at.is_none() {
            self.caret_at = self.run.as_ref().and_then(|r| r.shell.next_wake(now));
        }
        if let Some(at) = self.caret_at {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // The real app answers network results: when idle it looks again four times a second, not every vsync.
        if let Some(at) = self.retry_at {
            if now >= at {
                self.retry_at = None;
                if let Some(r) = self.run.as_ref() {
                    r.window.request_redraw();
                }
            } else {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        if self
            .run
            .as_ref()
            .is_some_and(|r| !r.continuous && r.shell.live_idle(now))
        {
            thread_local! { static LAST_POLL: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) }; }
            if now - LAST_POLL.with(std::cell::Cell::get) >= 250.0 {
                LAST_POLL.with(|c| c.set(now));
                if let Some(r) = self.run.as_mut() {
                    r.idle_poll = true;
                    r.window.request_redraw();
                }
            }
            let next = LAST_POLL.with(std::cell::Cell::get) + 250.0;
            wake = Some(wake.map_or(next, |w| w.min(next)));
        }
        // While the profile shows something, look at the player once a second: a pause or a stop with nothing to
        // redraw would otherwise stay unnoticed and the profile would keep counting.
        if let Some(r) = self
            .run
            .as_mut()
            .filter(|r| r.discord.as_ref().is_some_and(|d| d.is_showing()))
        {
            if now - r.discord_at >= 1000.0 {
                r.discord_at = now;
                r.idle_poll = true;
                r.window.request_redraw();
            }
            let next = r.discord_at + 1000.0;
            wake = Some(wake.map_or(next, |w| w.min(next)));
        }
        event_loop.set_control_flow(match wake {
            // The deadlines are app-clock times: mapped without the shots' pause they lay in the past once the pause
            // passed 250 ms, and the loop woke at once forever (a busy loop of 35 % of a core while a film played).
            Some(ms) => ControlFlow::WaitUntil(self.instant_of(ms)),
            None => ControlFlow::Wait,
        });
    }
}

/// A cheap fingerprint of a picture: equal pictures hash equal.
fn fingerprint(list: &DrawList) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{list:?}").hash(&mut h);
    h.finish()
}

impl App {
    /// The pointer is at `(x, y)` physical pixels (a window event or a script step).
    fn pointer_moved(&mut self, x: f64, y: f64, now: f64) {
        // Without a system frame the window's edges are ours: the cursor shows the resize and the pages do not see the pointer.
        if let Some(run) = self.run.as_mut()
            && run.shell.strip_on()
        {
            let s = run.window.scale_factor();
            let size = run.window.inner_size();
            let edge = (!run.window.is_maximized() && run.window.fullscreen().is_none())
                .then(|| {
                    crate::window_strip::resize_edge(
                        (x / s) as f32,
                        (y / s) as f32,
                        (f64::from(size.width) / s) as f32,
                        (f64::from(size.height) / s) as f32,
                    )
                })
                .flatten();
            if edge != self.edge {
                self.edge = edge;
                run.shell.cursor_left(now);
            }
            if let Some(e) = edge {
                use crate::window_strip::Edge as E;
                use winit::window::CursorIcon as I;
                run.window.set_cursor(match e {
                    E::North | E::South => I::NsResize,
                    E::East | E::West => I::EwResize,
                    E::NorthWest | E::SouthEast => I::NwseResize,
                    E::NorthEast | E::SouthWest => I::NeswResize,
                });
                self.cursor_px = (x, y);
                return;
            }
        }
        let over_player = self.run.as_mut().is_some_and(|run| {
            run.shell.cursor_moved((x, y), now);
            self.cursor_px = (x, y);
            let icon = crate::window_extras::cursor_icon(run.shell.cursor_kind());
            run.window.set_cursor(icon);
            run.shell.player_open()
        });
        // A drag of the player's bare background moves the window (the press is handed to the window manager).
        if let Some(run) = self.run.as_mut()
            && run.shell.peek_window_action() == Some(crate::desk::WinAction::MoveWindow)
        {
            run.shell.take_window_action();
            // A fullscreen window stays where it is; only a normal or maximised one is moved.
            if run.window.fullscreen().is_none() {
                if crate::window_rules::system_drag_allowed(self.synthetic) {
                    let _ = run.window.drag_window();
                }
                // The compositor runs the move and eats the button release.
                run.shell.release_stale(now);
            }
        }
        if over_player {
            self.input_changed();
        } else {
            self.input_changed_if_pressed();
        }
    }

    /// One key of the keyboard: the window's `KeyboardInput` and the script's `key` step both come through here, so a
    /// script cannot reach a key path the real keyboard does not.
    fn key_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        key: &Key,
        text: Option<&str>,
        pressed: bool,
        repeat: bool,
        now: f64,
    ) {
        // A focused text field takes typed text, Backspace, Return and Esc before any shortcut.
        if pressed
            && (!(self.mods.control_key() || self.mods.super_key() || self.mods.alt_key())
                || edit_event(key, self.mods).is_some())
            && self.run.as_ref().is_some_and(|r| r.shell.wants_text())
        {
            if let Some(ev) = edit_event(key, self.mods)
                && let Some(run) = self.run.as_mut()
                && run.shell.text_event(&ev)
            {
                self.input_changed();
                return;
            }
            let text = match key {
                Key::Named(NamedKey::Backspace) => Some("\u{8}".to_owned()),
                Key::Named(NamedKey::Enter) => Some("\n".to_owned()),
                Key::Named(NamedKey::Escape) => Some("\u{1b}".to_owned()),
                Key::Named(NamedKey::Space) => Some(" ".to_owned()),
                _ => text.map(str::to_owned),
            };
            if let (Some(t), Some(run)) = (text, self.run.as_mut())
                && run.shell.text_key(&t)
            {
                self.input_changed();
                return;
            }
        }
        // Without a field, copy and select all go to the text of the page in front.
        if pressed
            && let Some(ev) = edit_event(key, self.mods).filter(is_page_edit)
            && let Some(run) = self.run.as_mut()
            && run.shell.page_text_event(&ev)
        {
            self.input_changed();
            return;
        }
        // Window rules: F11 and Alt+Enter fullscreen, Esc out of fullscreen, Ctrl shortcuts of the Mac app,
        // the player's own keys (Space, arrows, M, F, G/H/J/K) and the media keys.
        if pressed && let Some(run) = self.run.as_mut() {
            let ctx = crate::window_rules::Ctx {
                fullscreen: run.window.fullscreen().is_some(),
                player_open: run.shell.player_open(),
                text_focus: run.shell.wants_text(),
            };
            // The play key counts whatever is open in the player, like the system's own buttons, and once per press.
            if crate::window_rules::is_play_key(key) && ctx.player_open && !repeat {
                if run.media.as_mut().is_none_or(|m| m.window_key(now)) {
                    let toggle = swiftly_vm::PlayerIntent::TogglePlay;
                    run.shell.player_intent(toggle, now);
                }
                self.input_changed();
                return;
            }
            if let Some(action) = crate::window_rules::resolve(key, self.mods, repeat, ctx)
                && crate::window_rules::apply(action, &run.window, &mut run.shell, now)
            {
                crate::script::trace(&format!("key {key:?} used as {action:?}"));
                self.input_changed();
                return;
            }
        }
        // Arrows, Tab and Enter go to the shared focus engine (arrows repeat, Enter does not).
        let plain = !(self.mods.alt_key() || self.mods.super_key() || self.mods.control_key());
        let nav = match key {
            Key::Named(NamedKey::ArrowUp) => Some(NavKey::Arrow(Dir::Up)),
            Key::Named(NamedKey::ArrowDown) => Some(NavKey::Arrow(Dir::Down)),
            Key::Named(NamedKey::ArrowLeft) => Some(NavKey::Arrow(Dir::Left)),
            Key::Named(NamedKey::ArrowRight) => Some(NavKey::Arrow(Dir::Right)),
            Key::Named(NamedKey::Tab) if self.mods.shift_key() => Some(NavKey::ShiftTab),
            Key::Named(NamedKey::Tab) => Some(NavKey::Tab),
            Key::Named(NamedKey::Enter | NamedKey::Space) => Some(NavKey::Enter),
            _ => None,
        };
        if let (Some(k), true) = (nav, plain) {
            let repeats = matches!(k, NavKey::Enter);
            if !(repeat && repeats) {
                let down = pressed;
                if let Some(run) = self.run.as_mut()
                    && run.shell.nav_key(k, down, now)
                {
                    self.input_changed();
                }
            }
            return;
        }
        if !pressed || repeat {
            return;
        }
        let ctrl_or_cmd = self.mods.control_key() || self.mods.super_key();
        let cmd = match key {
            Key::Named(NamedKey::Escape | NamedKey::Backspace | NamedKey::BrowserBack) => {
                Some(Command::Back)
            }
            Key::Named(NamedKey::Delete) if !ctrl_or_cmd && !self.mods.alt_key() => {
                Some(Command::Delete)
            }
            Key::Named(NamedKey::ArrowUp) if self.mods.alt_key() => Some(Command::MoveRow(-1)),
            Key::Named(NamedKey::ArrowDown) if self.mods.alt_key() => Some(Command::MoveRow(1)),
            Key::Named(NamedKey::ArrowLeft) if self.mods.alt_key() => Some(Command::Back),
            Key::Named(NamedKey::ArrowRight | NamedKey::BrowserForward)
                if self.mods.alt_key() || !ctrl_or_cmd =>
            {
                Some(Command::Forward)
            }
            Key::Named(
                n @ (NamedKey::Home | NamedKey::End | NamedKey::PageUp | NamedKey::PageDown),
            ) if !ctrl_or_cmd && !self.mods.alt_key() => {
                use swiftly_ui::shortcuts::ScrollKey as S;
                Some(Command::Scroll(match n {
                    NamedKey::Home => S::Home,
                    NamedKey::End => S::End,
                    NamedKey::PageUp => S::PageUp,
                    _ => S::PageDown,
                }))
            }
            Key::Character(c) if c.as_str() == "[" && self.mods.super_key() => Some(Command::Back),
            Key::Character(c) if ctrl_or_cmd && matches!(c.as_str(), "q" | "w") => {
                Some(Command::Quit)
            }
            _ => None,
        };
        if let Some(cmd) = cmd {
            self.command(event_loop, cmd);
        }
    }

    /// The primary button went down or up (a window event or a script step).
    fn primary_pressed(&mut self, pressed: bool, now: f64) {
        crate::script::trace(&format!("primary {pressed} at {:?}", self.cursor_px));
        if pressed
            && let Some(edge) = self.edge
            && crate::window_rules::system_drag_allowed(self.synthetic)
            && let Some(run) = self.run.as_mut()
        {
            use crate::window_strip::Edge as E;
            use winit::window::ResizeDirection as D;
            let _ = run.window.drag_resize_window(match edge {
                E::North => D::North,
                E::South => D::South,
                E::East => D::East,
                E::West => D::West,
                E::NorthWest => D::NorthWest,
                E::NorthEast => D::NorthEast,
                E::SouthWest => D::SouthWest,
                E::SouthEast => D::SouthEast,
            });
            return;
        }
        if let Some(run) = self.run.as_mut() {
            run.shell.primary_button(pressed, now);
        }
        self.input_changed();
    }

    /// The loop was asked to stop (`exit`): once, tell the system's move/size loop to end if one runs (a press on the window
    /// edge or the title bar: that loop sits inside the window's message handling and never returns to this loop until the
    /// button is released, so `exit` alone would wait for it) and start the clock after which the process is ended with
    /// code 0 whatever else keeps the loop from returning.
    fn note_quit(&mut self, event_loop: &ActiveEventLoop) {
        if !event_loop.exiting() || self.quit_noted {
            return;
        }
        self.quit_noted = true;
        crate::script::trace("quit asked");
        if let Some(run) = self.run.as_ref() {
            crate::win_shell::cancel_modal_loop(&run.window);
        }
        crate::quit_guard::quit_asked();
    }

    /// Runs the script steps that are due (`--script`). Every step goes through the window's own input path.
    fn run_script(&mut self, event_loop: &ActiveEventLoop, now: f64) {
        use crate::script::Step;
        // A shot asked for is still to be drawn: the script waits for that frame.
        if self.shot.is_some() {
            return;
        }
        let open = self.run.as_ref().is_some_and(|r| r.shell.player_open());
        let Some(script) = self.script.as_mut() else {
            return;
        };
        let nodes = self.run.as_ref().map(|r| r.shell.a11y_nodes().1);
        let has = |text: &str| {
            nodes
                .as_ref()
                .is_some_and(|n| find_label(n, text).is_some())
        };
        let counts = self.run.as_ref().map(|r| r.shell.image_counts());
        let images = || counts.unwrap_or((0, 0));
        let due = script.due_full(now, open, &has, &images);
        self.synthetic = true;
        let ran = !due.is_empty();
        for step in due {
            match step {
                Step::Key(name) => {
                    // The real keyboard path, press and release, exactly as a key event of the window arrives.
                    let key = match name.to_ascii_lowercase().as_str() {
                        "space" => Key::Named(NamedKey::Space),
                        "left" => Key::Named(NamedKey::ArrowLeft),
                        "right" => Key::Named(NamedKey::ArrowRight),
                        "up" => Key::Named(NamedKey::ArrowUp),
                        "down" => Key::Named(NamedKey::ArrowDown),
                        "enter" => Key::Named(NamedKey::Enter),
                        "escape" => Key::Named(NamedKey::Escape),
                        "tab" => Key::Named(NamedKey::Tab),
                        // The player's letter keys (M mute, T tracks, F fullscreen).
                        // Live TV: L opens the channel list, digits and the dot type a channel number.
                        letter @ ("m" | "t" | "f" | "l" | "0" | "1" | "2" | "3" | "4" | "5"
                        | "6" | "7" | "8" | "9" | ".") => Key::Character(letter.into()),
                        _ => continue,
                    };
                    crate::script::trace(&format!("script key {name}"));
                    self.key_input(event_loop, &key, None, true, false, now);
                    self.key_input(event_loop, &key, None, false, false, now + 30.0);
                }
                Step::Move(fx, fy) => {
                    if let Some(size) = self.run.as_ref().map(|r| r.window.inner_size()) {
                        self.pointer_moved(
                            fx * f64::from(size.width),
                            fy * f64::from(size.height),
                            now,
                        );
                    }
                }
                Step::MoveRight(dx, dy) => {
                    if let Some((size, scale)) = self
                        .run
                        .as_ref()
                        .map(|r| (r.window.inner_size(), r.window.scale_factor()))
                    {
                        self.pointer_moved(f64::from(size.width) - dx * scale, dy * scale, now);
                    }
                }
                Step::MoveLabel(text) => {
                    let at = self.run.as_ref().and_then(|r| {
                        let (_, nodes) = r.shell.a11y_nodes();
                        // The rows of a settings page carry their key in the picture only, not in the reading tree.
                        let by_key =
                            || text.strip_prefix('#').and_then(|k| r.shell.top_frame_of(k));
                        find_label(&nodes, &text).or_else(by_key).map(|b| {
                            let s = f64::from(r.shell.scale());
                            (
                                f64::from(b[0] + b[2] / 2.0) * s,
                                f64::from(b[1] + b[3] / 2.0) * s,
                            )
                        })
                    });
                    match at {
                        Some((x, y)) => self.pointer_moved(x, y, now),
                        None => {
                            let mut names = Vec::new();
                            if let Some(r) = self.run.as_ref() {
                                collect_labels(&r.shell.a11y_nodes().1, &mut names);
                            }
                            eprintln!(
                                "swiftly-desktop: script: no control named {text:?}; known: {names:?}"
                            );
                        }
                    }
                }
                Step::Anchor(text) => {
                    self.script_anchor = self.run.as_ref().and_then(|r| {
                        let (_, nodes) = r.shell.a11y_nodes();
                        find_label(&nodes, &text)
                            .map(|b| (f64::from(b[0] + b[2] / 2.0), f64::from(b[1] + b[3] / 2.0)))
                    });
                    if self.script_anchor.is_none() {
                        eprintln!("swiftly-desktop: script: no control named {text:?} to anchor");
                    }
                }
                Step::MoveFrom(dx, dy) => {
                    if let (Some((ax, ay)), Some(scale)) = (
                        self.script_anchor,
                        self.run.as_ref().map(|r| f64::from(r.shell.scale())),
                    ) {
                        self.pointer_moved((ax + dx) * scale, (ay + dy) * scale, now);
                    }
                }
                Step::Type(text) => {
                    if let Some(run) = self.run.as_mut()
                        && run.shell.ime(&Ime::Commit(text))
                    {
                        self.input_changed();
                    }
                }
                Step::Down => self.primary_pressed(true, now),
                Step::RightClick => {
                    crate::script::trace("script right click");
                    if let Some(run) = self.run.as_mut() {
                        run.shell.secondary_button(now);
                    }
                    self.input_changed();
                }
                Step::Up => {
                    crate::script::trace("script click");
                    self.primary_pressed(false, now);
                }
                Step::Wheel(dy) => {
                    if let Some(run) = self.run.as_mut() {
                        run.shell.wheel(WheelDelta::Lines(0.0, dy), None, now);
                    }
                    self.input_changed();
                }
                Step::Shift(on) => {
                    if let Some(run) = self.run.as_mut() {
                        run.shell.set_shift(on);
                    }
                }
                Step::Resize(w, h) => {
                    if let Some(run) = self.run.as_ref() {
                        let _ = run.window.request_inner_size(LogicalSize::new(w, h));
                    }
                }
                Step::Command(name) => {
                    let ok = self
                        .run
                        .as_mut()
                        .is_some_and(|r| r.shell.run_command(&name, now));
                    crate::script::trace(&format!("script command {name}: {ok}"));
                }
                Step::Fullscreen => {
                    if let Some(run) = self.run.as_ref() {
                        crate::window_rules::set_fullscreen(
                            &run.window,
                            run.window.fullscreen().is_none(),
                        );
                    }
                }
                Step::FillImages => {
                    let n = self.run.as_ref().map_or(0, |r| r.shell.fill_image_page());
                    crate::script::trace(&format!("fill-images: {n} blocks"));
                }
                Step::ImagesFailed(pending, failed) => {
                    eprintln!(
                        "swiftly-desktop: IMAGES NOT LOADED: {pending} pending, {failed} failed"
                    );
                    self.images_failed = true;
                }
                Step::Shot(path) => {
                    // A picture taken while pictures are missing is not a valid picture: it is saved as `<name>.FAILED.png`.
                    let path = if std::mem::take(&mut self.images_failed) {
                        path.strip_suffix(".png")
                            .map_or_else(|| format!("{path}.FAILED"), |b| format!("{b}.FAILED.png"))
                    } else {
                        path
                    };
                    self.shot = Some(std::path::PathBuf::from(path));
                }
                Step::Mark(tag) => crate::script::trace(&format!("mark {tag}")),
                Step::WindowState(tag) => {
                    if let Some(run) = self.run.as_ref() {
                        let size = run.window.inner_size();
                        crate::script::trace(&format!(
                            "window-state {tag} fullscreen={} maximized={} size={}x{}",
                            run.window.fullscreen().is_some(),
                            run.window.is_maximized(),
                            size.width,
                            size.height
                        ));
                    }
                }
                Step::Toast(text) => {
                    if let Some(s) = self.run.as_mut().and_then(|r| r.shell.suite_mut()) {
                        s.show_hint(&text, now);
                    }
                    self.input_changed();
                }
                Step::Labels(filter) => {
                    if let Some(r) = self.run.as_ref() {
                        let (title, nodes) = r.shell.a11y_nodes();
                        eprintln!("swiftly-desktop: labels: window {title:?}");
                        print_labels(&nodes, &filter);
                    }
                }
                Step::Quit => match self.run.as_mut() {
                    Some(run) => run.leave(event_loop, now),
                    None => event_loop.exit(),
                },
                Step::Wait(_)
                | Step::UntilPlayer(_)
                | Step::UntilLabel(..)
                | Step::UntilImages(_) => {}
            }
        }
        self.synthetic = false;
        // Only a step that ran changed something. Asking for another frame every time made a script run (a wait, an
        // `until` that polls) draw at the display's rate for good, whatever was on screen.
        if ran {
            self.input_changed();
        }
    }
}

/// The named nodes with role and frame, for the script's `labels` step.
fn print_labels(nodes: &[swiftly_ui::a11y::A11yNode], filter: &str) {
    for n in nodes {
        if !n.label.is_empty()
            && n.label.contains(filter)
            && let Some(b) = n.bounds
        {
            eprintln!(
                "swiftly-desktop: labels: {:?} {:?} x={:.1} y={:.1} w={:.1} h={:.1}",
                n.label, n.role, b[0], b[1], b[2], b[3]
            );
        }
        print_labels(&n.children, filter);
    }
}

/// Every named node, for the script's "no such control" message.
fn collect_labels(nodes: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<String>) {
    for n in nodes {
        if !n.label.is_empty() {
            out.push(n.label.clone());
        }
        collect_labels(&n.children, out);
    }
}

/// The frame (window points) of the first node whose name contains `text`. A `text` that starts with `#` is a stable
/// test key instead: the node whose key is exactly the rest (`#btn-decline-confirm`), however its words read.
fn find_label(nodes: &[swiftly_ui::a11y::A11yNode], text: &str) -> Option<[f32; 4]> {
    if let Some(key) = text.strip_prefix('#') {
        fn by_key(nodes: &[swiftly_ui::a11y::A11yNode], key: &str) -> Option<[f32; 4]> {
            nodes.iter().find_map(|n| {
                if n.key == key {
                    n.bounds
                } else {
                    by_key(&n.children, key)
                }
            })
        }
        return by_key(nodes, key);
    }
    // An exact name wins ("Anfragen" is the button, not the link "Meine Anfragen" that also contains it); otherwise the
    // smallest match: a container may carry the words of its children, the control itself is what a script means.
    fn smallest(
        nodes: &[swiftly_ui::a11y::A11yNode],
        text: &str,
        exact: bool,
        best: &mut Option<[f32; 4]>,
    ) {
        for n in nodes {
            if (if exact {
                n.label == text
            } else {
                n.label.contains(text)
            }) && let Some(b) = n.bounds
                && best.is_none_or(|o| b[2] * b[3] < o[2] * o[3])
            {
                *best = Some(b);
            }
            smallest(&n.children, text, exact, best);
        }
    }
    let mut best = None;
    smallest(nodes, text, true, &mut best);
    if best.is_none() {
        smallest(nodes, text, false, &mut best);
    }
    best
}

impl App {
    fn input_changed_if_pressed(&mut self) {
        // A moving pointer without a button changes nothing on screen (no hover yet): no redraw.
        if self.run.as_ref().is_some_and(|r| r.shell.wants_frame()) {
            self.input_changed();
        }
    }
}

/// The two edits a page's own text knows; everything else belongs to a field.
fn is_page_edit(ev: &swiftly_text::TextInputEvent) -> bool {
    use swiftly_text::TextInputEvent as E;
    matches!(ev, E::Copy | E::SelectAll)
}

/// Maps a key (with modifiers) to a text-input event: caret keys, Delete, select all, clipboard, undo. Backspace, Return
/// and typed text go through `Shell::text_key`. On macOS Cmd is the shortcut key and Alt moves by word; elsewhere Ctrl.
fn edit_event(key: &Key, mods: ModifiersState) -> Option<swiftly_text::TextInputEvent> {
    use swiftly_text::{EditKey, Mods, TextInputEvent as E};
    let mac = cfg!(target_os = "macos");
    let shortcut = if mac {
        mods.super_key()
    } else {
        mods.control_key()
    };
    let m = Mods {
        shift: mods.shift_key(),
        word: if mac {
            mods.alt_key()
        } else {
            mods.control_key()
        },
        line: mac && mods.super_key(),
    };
    match key {
        Key::Character(c)
            if !mac && mods.super_key() && !mods.alt_key() && c.eq_ignore_ascii_case("v") =>
        {
            Some(E::Paste)
        }
        Key::Character(c) if shortcut && !mods.alt_key() => match c.to_lowercase().as_str() {
            "a" => Some(E::SelectAll),
            "c" => Some(E::Copy),
            "x" => Some(E::Cut),
            "v" => Some(E::Paste),
            "z" if mods.shift_key() => Some(E::Redo),
            "z" => Some(E::Undo),
            "y" if !mac => Some(E::Redo),
            _ => None,
        },
        Key::Named(n) if !(shortcut && !mac && matches!(n, NamedKey::Backspace)) => {
            let k = match n {
                NamedKey::ArrowLeft => EditKey::Left,
                NamedKey::ArrowRight => EditKey::Right,
                NamedKey::Home => EditKey::Home,
                NamedKey::End => EditKey::End,
                NamedKey::Delete => EditKey::Delete,
                _ => return None,
            };
            Some(E::Key(k, m))
        }
        _ => None,
    }
}

/// Opens the window and runs until it closes.
pub fn run(opts: Options) -> Result<(), String> {
    // A second launch hands its arguments to the running instance and ends here, before any window exists.
    let Some(extras) = crate::window_extras::Extras::new(&opts) else {
        return Ok(());
    };
    let script = match &opts.script {
        Some(p) => {
            let text =
                std::fs::read_to_string(p).map_err(|e| format!("script {}: {e}", p.display()))?;
            Some(crate::script::Script::new(crate::script::parse(&text)?))
        }
        None => None,
    };
    crate::ui_thread::mark_ui_thread();
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|e| format!("event loop: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        proxy: event_loop.create_proxy(),
        extras,
        synthetic: false,
        quit_noted: false,
        cursor_px: (0.0, 0.0),
        edge: None,
        opts,
        start: Instant::now(),
        shot_pause: Duration::ZERO,
        run: None,
        stats: None,
        frame_trace: crate::stats::FrameTrace::wanted().then(Default::default),
        mods: ModifiersState::empty(),
        failure: None,
        verbose_events: std::env::var_os("SWIFTLY_DESKTOP_TRACE").is_some(),
        frames_drawn: 0,
        dumped: false,
        touch_next: 0,
        script,
        script_anchor: None,
        shot: None,
        images_failed: false,
        retry_at: None,
        caret_at: None,
        retries: 0,
        retheme: false,
        resize_latency: crate::resize_latency::ResizeLatency::default(),
        resize_fallback: crate::window_rules::ResizeFallback::default(),
        resize_bench: crate::resize_latency::ResizeBench::from_env(),
        bench_done_at: None,
        #[cfg(all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        ))]
        toplevel_icon: None,
        #[cfg(all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        ))]
        window_shadow: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("run: {e}"))?;
    if let Some(s) = &app.stats {
        eprintln!("{}", s.totals());
    }
    if let Some(r) = app.extras.report() {
        eprintln!("{r}");
    }
    match app.failure.take() {
        Some(f) => Err(f),
        None => Ok(()),
    }
}

/// The wall-clock instant of app-clock time `ms`, for a clock that started at `start` and has left out `paused`.
fn wall_deadline(start: Instant, paused: Duration, ms: f64) -> Instant {
    start + paused + Duration::from_secs_f64((ms / 1000.0).max(0.0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_deadline_of_the_app_clock_stays_ahead_after_shots_paused_it() {
        use super::wall_deadline;
        use std::time::{Duration, Instant};
        let start = Instant::now() - Duration::from_secs(20);
        let paused = Duration::from_millis(900);
        // The app clock reads 20 s - 0.9 s; the next poll is due 250 ms later on that clock.
        let now_app = (start.elapsed() - paused).as_secs_f64() * 1000.0;
        let due = wall_deadline(start, paused, now_app + 250.0);
        assert!(
            due > Instant::now(),
            "a future app-clock deadline must not lie in the past"
        );
        assert!(due <= Instant::now() + Duration::from_millis(260));
        // Without a pause both clocks are one.
        assert_eq!(
            wall_deadline(start, Duration::ZERO, 1500.0),
            start + Duration::from_millis(1500)
        );
    }

    #[cfg(not(target_os = "macos"))]
    use super::edit_event;
    use super::find_label;
    #[cfg(not(target_os = "macos"))]
    use winit::keyboard::{Key, ModifiersState, NamedKey};

    /// A script's `move-label Anfragen` means the button of that exact name, not the smaller link "Meine Anfragen" whose
    /// name contains it; a partial name still finds the smallest control that holds it.
    #[test]
    fn a_label_search_prefers_the_exact_name() {
        use swiftly_ui::a11y::{A11yNode, Role};
        let node = |label: &str, w: f32, h: f32| {
            let mut n = A11yNode::new(label, Role::Button, label);
            n.bounds = Some([0.0, 0.0, w, h]);
            n
        };
        let nodes = vec![
            node("Anfragen", 320.0, 48.0),
            node("Meine Anfragen", 130.0, 38.0),
        ];
        assert_eq!(
            find_label(&nodes, "Anfragen"),
            Some([0.0, 0.0, 320.0, 48.0])
        );
        assert_eq!(find_label(&nodes, "Meine"), Some([0.0, 0.0, 130.0, 38.0]));
        assert_eq!(find_label(&nodes, "Fehlt"), None);
    }

    /// The input layer (Windows/Linux, Ctrl as the shortcut key): Ctrl+A is select all, in either letter case, and Tab
    /// is not a text edit (it moves the keyboard to the next field), so the window handler never types it.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn ctrl_a_selects_all_and_tab_is_no_text_edit() {
        use swiftly_text::TextInputEvent as E;
        assert!(matches!(
            edit_event(&Key::Character("a".into()), ModifiersState::CONTROL),
            Some(E::SelectAll)
        ));
        assert!(matches!(
            edit_event(
                &Key::Character("A".into()),
                ModifiersState::CONTROL | ModifiersState::SHIFT
            ),
            Some(E::SelectAll)
        ));
        assert!(
            edit_event(&Key::Character("a".into()), ModifiersState::empty()).is_none(),
            "plain a is typed text"
        );
        assert!(edit_event(&Key::Named(NamedKey::Tab), ModifiersState::empty()).is_none());
        assert!(edit_event(&Key::Named(NamedKey::Tab), ModifiersState::SHIFT).is_none());
    }

    /// Of all shortcuts only copy and select all may reach a page's own text (Ctrl here, Cmd in the Mac window).
    #[test]
    fn a_page_text_knows_only_copy_and_select_all() {
        use super::is_page_edit;
        use winit::keyboard::{Key, ModifiersState};
        let (own, other) = if cfg!(target_os = "macos") {
            (ModifiersState::SUPER, ModifiersState::CONTROL)
        } else {
            (ModifiersState::CONTROL, ModifiersState::SUPER)
        };
        let page = |c: &str, mods| {
            super::edit_event(&Key::Character(c.into()), mods)
                .filter(is_page_edit)
                .is_some()
        };
        assert!(page("a", own) && page("c", own));
        assert!(!page("a", other) && !page("c", other));
        assert!(!page("a", ModifiersState::empty()) && !page("c", ModifiersState::empty()));
        assert!(!page("v", own) && !page("x", own) && !page("z", own));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn both_desktop_paste_shortcuts_work_in_text_fields() {
        use swiftly_text::TextInputEvent as E;
        let letter = Key::Character("v".into());
        assert!(matches!(
            edit_event(&letter, ModifiersState::CONTROL),
            Some(E::Paste)
        ));
        assert!(matches!(
            edit_event(&letter, ModifiersState::SUPER),
            Some(E::Paste)
        ));
        assert!(edit_event(&letter, ModifiersState::empty()).is_none());
    }
}
