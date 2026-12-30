//! Shared services a view reads while it builds: fonts and the glyph atlas, the text layout cache, the image page.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use swiftly_layout::{Proposal, Size};
use swiftly_render::{Atlas, AtlasFormat, PixelPage};
use swiftly_text::{Align, FontSystem, GlyphAtlas, TextLayout, TextStyle};

/// A picture in the image page: its normalised source rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageId {
    /// `[u0, v0, u1, v1]` in the page.
    pub uv: [f32; 4],
}

/// Picture sets by name (see [`Cx::memo`]).
pub type PictureSets = HashMap<&'static str, Vec<ImageId>>;
/// Rasterised icons by `(name, pixel size)`.
pub type IconCache = HashMap<(String, u32), Option<ImageId>>;

/// The RGBA image page with shelf packing.
pub struct ImageStore {
    /// The page the renderer samples.
    pub page: PixelPage,
    x: u32,
    y: u32,
    row_h: u32,
    /// Top-left of the region kept for video frames (reserved once, reused by every play).
    video_at: Option<(u32, u32)>,
    /// Top-left of the region kept at the bottom of the page for the trickplay still (see [`ImageStore::keep_preview`]).
    preview_at: Option<(u32, u32)>,
    /// Rows at the bottom of the page the shelf must not use.
    kept_rows: u32,
    /// The kept shelf for the player's episode stills (see [`ImageStore::keep_preview`]).
    stills: Option<StillShelf>,
    /// The kept shelf for the pictures a page reads from its own files (see [`ImageStore::keep_covers`]).
    covers: Option<StillShelf>,
    /// First of the rows kept for the ticket of the thank-you page (see [`ImageStore::keep_ticket`]).
    ticket_y: Option<u32>,
}

/// A bump shelf of its own for the episode stills of the player's layer: it is emptied as a whole when the layer takes
/// a new set of cards, so a long session that filled the shared shelf still shows every card its picture.
struct StillShelf {
    y0: u32,
    h: u32,
    x: u32,
    y: u32,
    row_h: u32,
}

/// Largest video frame the image page carries (the player asks the engine for at most this).
pub const VIDEO_MAX: (u32, u32) = (1280, 720);

/// Largest trickplay still the page keeps room for (the server's tile at the 320 px target is 320 x 180).
pub const PREVIEW_MAX: (u32, u32) = (640, 360);

/// Rows the page keeps for the episode stills of the player's layer (about two rows of ten cards at 4K).
pub const STILL_ROWS: u32 = 640;

/// Rows the page keeps for the covers of the downloads (about two rows of 28 posters and one of stills at 2x).
pub const COVER_ROWS: u32 = 640;

/// Rows the page keeps for the ticket of the thank-you page, as large as it is ever drawn (see
/// [`crate::support_ticket`]).
pub const TICKET_ROWS: u32 = 1100;

impl ImageStore {
    /// An empty `size x size` page.
    pub fn new(size: u32) -> ImageStore {
        ImageStore::with_size(size, size)
    }

    /// An empty `width x height` page.
    pub fn with_size(width: u32, height: u32) -> ImageStore {
        ImageStore {
            page: PixelPage::new(width, height, AtlasFormat::Rgba8),
            x: 0,
            y: 0,
            row_h: 0,
            video_at: None,
            preview_at: None,
            kept_rows: 0,
            stills: None,
            covers: None,
            ticket_y: None,
        }
    }

    /// Rows the shelf can still use below its cursor: what is left of the page after the rows kept at the bottom for
    /// the preview and the stills (those never count as free, whatever a caller plans to take).
    pub fn shelf_free(&self) -> u32 {
        let (_, ph) = self.page.size();
        ph.saturating_sub(self.kept_rows + self.y + self.row_h)
    }

    /// The shelf cursor `(x, y, row height)` (tests, measuring how full the page is).
    pub fn cursor(&self) -> (u32, u32, u32) {
        (self.x, self.y, self.row_h)
    }

    /// Whether [`ImageStore::add`] has room for a `w x h` picture now.
    pub fn fits(&self, w: u32, h: u32) -> bool {
        let (pw, ph) = self.page.size();
        let pad = u32::from(w + 2 <= pw);
        let (fw, fh) = (w + 2 * pad, h + 2 * pad);
        let y = if self.x + fw > pw {
            self.y + self.row_h
        } else {
            self.y
        };
        fw <= pw && y + fh <= ph - self.kept_rows
    }

    /// Copies a `w x h` straight-alpha RGBA picture into the page. `None` when the page is full.
    ///
    /// The picture sits in a one texel frame that repeats its own edge texels (what `ClampToEdge` gives a picture on
    /// its own), so the bilinear sampling of a quad's first and last pixel rows never reads the neighbouring picture:
    /// without it every icon and cover next to another in the page shows a thin line of that neighbour on its edge.
    pub fn add(&mut self, w: u32, h: u32, rgba: &[u8]) -> Option<ImageId> {
        let (pw, ph) = self.page.size();
        // A picture as wide as the page (the hub's region of its own) has no room for the frame and is placed bare.
        let pad = u32::from(w + 2 <= pw);
        let (fw, fh) = (w + 2 * pad, h + 2 * pad);
        if self.x + fw > pw {
            self.x = 0;
            self.y += self.row_h;
            self.row_h = 0;
        }
        if self.y + fh > ph - self.kept_rows || fw > pw || rgba.len() < w as usize * h as usize * 4
        {
            return None;
        }
        if !self
            .page
            .put(self.x, self.y, fw, fh, &framed(w, h, pad, rgba))
        {
            return None;
        }
        let uv = self.page.uv(self.x + pad, self.y + pad, w, h);
        self.x += fw;
        self.row_h = self.row_h.max(fh);
        Some(ImageId { uv })
    }

    /// Puts another `w x h` picture into the room [`ImageStore::add`] gave `id`, its frame included; `false` if the size
    /// differs.
    pub fn replace(&mut self, id: &ImageId, w: u32, h: u32, rgba: &[u8]) -> bool {
        let (pw, ph) = self.page.size();
        let pad = u32::from(w + 2 <= pw);
        let (x, y) = (
            (id.uv[0] * pw as f32).round() as u32,
            (id.uv[1] * ph as f32).round() as u32,
        );
        x >= pad
            && y >= pad
            && rgba.len() >= w as usize * h as usize * 4
            && self.page.uv(x, y, w, h) == id.uv
            && self.page.put(
                x - pad,
                y - pad,
                w + 2 * pad,
                h + 2 * pad,
                &framed(w, h, pad, rgba),
            )
    }
}

/// `rgba` in a frame of `pad` texels that repeat its own edge.
fn framed(w: u32, h: u32, pad: u32, rgba: &[u8]) -> Vec<u8> {
    let (w_us, h_us, pad) = (w as usize, h as usize, pad as usize);
    let (fw, fh) = (w_us + 2 * pad, h_us + 2 * pad);
    let mut framed = vec![0_u8; fw * fh * 4];
    for row in 0..fh {
        let src_row = row.saturating_sub(pad).min(h_us.saturating_sub(1));
        for col in 0..fw {
            let src_col = col.saturating_sub(pad).min(w_us.saturating_sub(1));
            let from = (src_row * w_us + src_col) * 4;
            let to = (row * fw + col) * 4;
            framed[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
        }
    }
    framed
}

impl ImageStore {
    /// Keeps [`PREVIEW_MAX`] of room at the bottom of the page for the trickplay still, once, while the page is still
    /// empty enough. The shelf never grows into it, so a long session that filled the page with posters and icons still
    /// has room for the preview picture (`reserve` alone failed silently then and the scrub bar showed no picture).
    pub fn keep_preview(&mut self) {
        self.keep_stills();
        let (pw, ph) = self.page.size();
        if self.preview_at.is_some()
            || pw < PREVIEW_MAX.0
            || ph < PREVIEW_MAX.1 + self.kept_rows + self.y + self.row_h
        {
            return;
        }
        self.kept_rows += PREVIEW_MAX.1;
        self.preview_at = Some((0, ph - self.kept_rows));
    }

    /// Keeps [`STILL_ROWS`] of room for the player's episode stills, once, while the page is still empty enough (the
    /// same rule as the preview's). Without it the stills took what the posters and icons had left, which was nothing
    /// after a few screens, and every card past that stayed grey.
    fn keep_stills(&mut self) {
        let (pw, ph) = self.page.size();
        if self.stills.is_some()
            || ph < STILL_ROWS + PREVIEW_MAX.1 + self.y + self.row_h
            || pw < 512
        {
            return;
        }
        self.kept_rows += STILL_ROWS;
        self.stills = Some(StillShelf {
            y0: ph - self.kept_rows,
            h: STILL_ROWS,
            x: 0,
            y: 0,
            row_h: 0,
        });
    }

    /// Keeps [`COVER_ROWS`] of room for the covers of the downloads, once, while the page is still empty enough. They were
    /// added to what posters and icons had left: on a full page one cover took the room of another that was on screen.
    pub fn keep_covers(&mut self) {
        let (_, ph) = self.page.size();
        if self.covers.is_some() || ph < COVER_ROWS + self.kept_rows + self.y + self.row_h {
            return;
        }
        self.kept_rows += COVER_ROWS;
        self.covers = Some(StillShelf {
            y0: ph - self.kept_rows,
            h: COVER_ROWS,
            x: 0,
            y: 0,
            row_h: 0,
        });
    }

    /// Keeps [`TICKET_ROWS`] of room for the ticket of the thank-you page, once, while the page is still empty enough. It is
    /// higher than the rows left for the icons, so on the shared shelf the ticket found no room and stayed away.
    pub fn keep_ticket(&mut self) {
        let (_, ph) = self.page.size();
        if self.ticket_y.is_some() || ph < TICKET_ROWS + self.kept_rows + self.y + self.row_h {
            return;
        }
        self.kept_rows += TICKET_ROWS;
        self.ticket_y = Some(ph - self.kept_rows);
    }

    /// Whether there is room kept for the ticket.
    pub(crate) fn has_ticket_room(&self) -> bool {
        self.ticket_y.is_some()
    }

    /// Puts a picture of the ticket at `(x, y)` of the rows kept for it, over the one that was there.
    pub(crate) fn put_ticket(
        &mut self,
        (x, y): (u32, u32),
        (w, h): (u32, u32),
        rgba: &[u8],
    ) -> Option<ImageId> {
        let top = self.ticket_y? + y;
        let (fw, fh) = (w + 2, h + 2);
        let fits = x + fw <= self.page.size().0 && y + fh <= TICKET_ROWS;
        if !fits || rgba.len() < w as usize * h as usize * 4 {
            return None;
        }
        self.page
            .put(x, top, fw, fh, &framed(w, h, 1, rgba))
            .then(|| ImageId {
                uv: self.page.uv(x + 1, top + 1, w, h),
            })
    }

    /// Like [`ImageStore::add`] on the shelf kept for covers; `None` when there is none or it is full.
    pub(crate) fn add_cover(&mut self, w: u32, h: u32, rgba: &[u8]) -> Option<ImageId> {
        let (pw, _) = self.page.size();
        let sh = self.covers.as_mut()?;
        let (fw, fh) = (w + 2, h + 2);
        let (x, y, row_h) = if sh.x + fw > pw {
            (0, sh.y + sh.row_h, 0)
        } else {
            (sh.x, sh.y, sh.row_h)
        };
        if fw > pw || y + fh > sh.h || rgba.len() < w as usize * h as usize * 4 {
            return None;
        }
        let top = sh.y0 + y;
        if !self.page.put(x, top, fw, fh, &framed(w, h, 1, rgba)) {
            return None;
        }
        (sh.x, sh.y, sh.row_h) = (x + fw, y, row_h.max(fh));
        Some(ImageId {
            uv: self.page.uv(x + 1, top + 1, w, h),
        })
    }

    /// Empties the kept still shelf: the stills handed out before are gone. The layer calls it before it takes a new set.
    pub fn reset_stills(&mut self) {
        if let Some(sh) = &mut self.stills {
            sh.x = 0;
            sh.y = 0;
            sh.row_h = 0;
        }
    }

    /// A black `w x h` region for an episode still: on the kept still shelf when there is one with room, else
    /// on the shared shelf like [`ImageStore::reserve`].
    pub fn reserve_still(&mut self, w: u32, h: u32) -> Option<ImageSlot> {
        let (pw, _) = self.page.size();
        if let Some(sh) = self.stills.as_mut() {
            let (fw, fh) = (w + 2, h + 2);
            if sh.x + fw > pw {
                sh.x = 0;
                sh.y += sh.row_h;
                sh.row_h = 0;
            }
            if fw <= pw && sh.y + fh <= sh.h {
                let (x, y) = (sh.x + 1, sh.y0 + sh.y + 1);
                sh.x += fw;
                sh.row_h = sh.row_h.max(fh);
                let black: Vec<u8> = [0, 0, 0, 255].repeat((fw * fh) as usize);
                if self.page.put(x - 1, y - 1, fw, fh, &black) {
                    return Some(ImageSlot {
                        id: ImageId {
                            uv: self.page.uv(x, y, w, h),
                        },
                        x,
                        y,
                        w,
                        h,
                    });
                }
            }
        }
        self.reserve(w, h)
    }

    /// A black `w x h` region for the still of the next-episode card: the room beside the trickplay still, in the same
    /// kept rows. The still shelf is no place for it: a season of cards fills it, and a new set of cards empties it.
    pub fn reserve_card_still(&mut self, w: u32, h: u32) -> Option<ImageSlot> {
        let (pw, _) = self.page.size();
        let x = PREVIEW_MAX.0 + 1;
        let (y, fw) = match self.preview_at {
            Some((_, y)) if w > 0 && h > 0 && h <= PREVIEW_MAX.1 && x + w < pw => (y, w + 2),
            _ => return self.reserve_still(w, h),
        };
        let black: Vec<u8> = [0, 0, 0, 255].repeat(fw as usize * h as usize);
        self.page.put(x - 1, y, fw, h, &black).then(|| ImageSlot {
            id: ImageId {
                uv: self.page.uv(x, y, w, h),
            },
            x,
            y,
            w,
            h,
        })
    }

    /// A black `w x h` region for the trickplay still: the kept one when it fits ([`ImageStore::keep_preview`]), else a
    /// new one on the shelf (`None` when the page is full).
    pub fn reserve_preview(&mut self, w: u32, h: u32) -> Option<ImageSlot> {
        let (x, y) = match self.preview_at {
            Some(at) if w > 0 && h > 0 && w <= PREVIEW_MAX.0 && h <= PREVIEW_MAX.1 => at,
            _ => return self.reserve(w, h),
        };
        let black: Vec<u8> = [0, 0, 0, 255].repeat(w as usize * h as usize);
        self.page.put(x, y, w, h, &black).then(|| ImageSlot {
            id: ImageId {
                uv: self.page.uv(x, y, w, h),
            },
            x,
            y,
            w,
            h,
        })
    }

    /// Writes a video frame (`w x h`, at most [`VIDEO_MAX`]) into the region kept for video and returns what to draw.
    /// The region is reserved on the first frame and reused by every later frame and every later play, so a long
    /// session never runs the page out of room. `None` when the frame is too big or the page has no room left.
    pub fn put_video(&mut self, w: u32, h: u32, rgba: &[u8]) -> Option<ImageId> {
        if w == 0 || h == 0 || w > VIDEO_MAX.0 || h > VIDEO_MAX.1 {
            return None;
        }
        let (x, y) = match self.video_at {
            Some(at) => at,
            None => {
                // Transparent around the frame, like an empty page: a smaller frame has no black fringe from its neighbours.
                let empty = vec![0_u8; VIDEO_MAX.0 as usize * VIDEO_MAX.1 as usize * 4];
                let id = self.add(VIDEO_MAX.0, VIDEO_MAX.1, &empty)?;
                let (pw, ph) = self.page.size();
                let at = (
                    (id.uv[0] * pw as f32).round() as u32,
                    (id.uv[1] * ph as f32).round() as u32,
                );
                self.video_at = Some(at);
                at
            }
        };
        self.page.put(x, y, w, h, rgba).then(|| ImageId {
            uv: self.page.uv(x, y, w, h),
        })
    }
}

/// A reserved region of the image page whose pixels are rewritten in place (a video frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageSlot {
    /// The picture to draw.
    pub id: ImageId,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

impl ImageStore {
    /// Reserves a `w x h` region (black, opaque) that [`ImageStore::rewrite`] fills later.
    pub fn reserve(&mut self, w: u32, h: u32) -> Option<ImageSlot> {
        let black: Vec<u8> = [0, 0, 0, 255].repeat(w as usize * h as usize);
        let id = self.add(w, h, &black)?;
        let (pw, ph) = self.page.size();
        let (x, y) = (
            (id.uv[0] * pw as f32).round() as u32,
            (id.uv[1] * ph as f32).round() as u32,
        );
        Some(ImageSlot { id, x, y, w, h })
    }

    /// Overwrites the region a picture sits in (its `id` from [`ImageStore::reserve`]) with a `w x h` picture of the
    /// same size; `false` if the size differs or the region is not on the page.
    pub fn rewrite_in(&mut self, id: &ImageId, w: u32, h: u32, rgba: &[u8]) -> bool {
        let (pw, ph) = self.page.size();
        let (x, y) = (
            (id.uv[0] * pw as f32).round() as u32,
            (id.uv[1] * ph as f32).round() as u32,
        );
        let wanted = self.page.uv(x, y, w, h);
        wanted == id.uv && self.page.put(x, y, w, h, rgba)
    }

    /// Puts a `w x h` picture that is no larger than the region into its top left corner and returns what to draw; `None`
    /// if it is larger. For a cell that shows one picture after another.
    pub fn fill(&mut self, slot: &ImageSlot, w: u32, h: u32, rgba: &[u8]) -> Option<ImageId> {
        if w == 0 || h == 0 || w > slot.w || h > slot.h {
            return None;
        }
        if (w, h) != (slot.w, slot.h) {
            // Nothing of the picture before may show at the edges of a smaller one.
            let black: Vec<u8> = [0, 0, 0, 255].repeat(slot.w as usize * slot.h as usize);
            self.page.put(slot.x, slot.y, slot.w, slot.h, &black);
        }
        self.page.put(slot.x, slot.y, w, h, rgba).then(|| ImageId {
            uv: self.page.uv(slot.x, slot.y, w, h),
        })
    }

    /// Overwrites a reserved region with a `w x h` picture of the same size; `false` if the size differs.
    pub fn rewrite(&mut self, slot: &ImageSlot, w: u32, h: u32, rgba: &[u8]) -> bool {
        w == slot.w && h == slot.h && self.page.put(slot.x, slot.y, w, h, rgba)
    }
}

/// A text placed in its own natural width must fit: the engine proposes that width again after adding and taking off the
/// padding around it, and the float rounding of the round trip can leave it a hair short ("Serien" became "Seri…").
/// Far below a pixel, far above the rounding of an `f32` in a window.
const FIT_SLACK_PT: f32 = 0.01;

/// Fonts, glyph atlas and a cache of text layouts.
pub struct TextSystem {
    /// Font database.
    pub fonts: FontSystem,
    /// Glyph atlas.
    pub atlas: GlyphAtlas,
    cache: HashMap<String, Rc<TextLayout>>,
}

impl TextSystem {
    /// A layout of `text`, cached by every parameter. Memory is bounded by clearing the cache when it grows large.
    pub fn layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
        lines: Option<usize>,
        align: Align,
    ) -> Rc<TextLayout> {
        let key = format!("{style:?}|{width:?}|{lines:?}|{align:?}|{text}");
        if let Some(l) = self.cache.get(&key) {
            return Rc::clone(l);
        }
        if self.cache.len() > 4096 {
            self.cache.clear();
        }
        let l = Rc::new(self.fonts.layout(text, style, width, lines, align));
        self.cache.insert(key, Rc::clone(&l));
        l
    }
}

/// What a host that draws video on the GPU tells the player screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuVideo {
    /// The window in pixels: the biggest picture that is ever shown.
    pub window: (u32, u32),
    /// The biggest texture side the GPU takes.
    pub max_side: u32,
}

/// A decoded frame on its way to the host's GPU layer (straight RGBA, rows packed).
#[derive(Debug, Default)]
pub struct VideoFrame {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// `w * h * 4` bytes.
    pub rgba: Vec<u8>,
}

/// A frame that already lives on the GPU (a shared buffer of the engine's ring), on its way to the host. The host
/// that made the ring's type knows what is inside; the UI crate only carries it.
pub struct SharedFrame(pub Box<dyn std::any::Any>);

impl std::fmt::Debug for SharedFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedFrame")
    }
}

/// The hand-over between the player screen and a host that draws the video as its bottom layer (the wgpu window of
/// the desktop app). With `gpu` unset the screen copies frames into the image page instead (the CPU path), so every
/// host without a GPU layer keeps working. Frames are handed over by swapping buffers, never copied.
#[derive(Debug, Default)]
pub struct VideoHandoff {
    /// Set by the host that draws the layer; `None` = the CPU path.
    pub gpu: Option<GpuVideo>,
    /// The newest frame the host has not drawn yet.
    pub pending: Option<VideoFrame>,
    /// The newest frame of the GPU path (no pixels on the CPU) the host has not drawn yet; it replaces `pending`.
    pub shared: Option<SharedFrame>,
    /// The host's empty buffer for the next frame (swapped with the engine's).
    pub spare: Vec<u8>,
    /// A frame of the current play has been handed over, so the host's layer holds a picture.
    pub shown: bool,
    /// The player screen ran since the host last drew; without it the host removes its layer.
    pub alive: bool,
    /// A new play starts: the host drops the picture of the old one.
    pub reset: bool,
    /// The share the picture is drawn smaller by, about its middle (0 as it fits).
    pub shrink: f32,
}

impl VideoHandoff {
    /// A new play begins: forget the old picture.
    pub fn begin(&mut self) {
        self.pending = None;
        self.shared = None;
        self.shown = false;
        self.reset = true;
    }
}

/// The services passed to `view(parts, env, cx)`. Cloning is cheap (shared handles).
#[derive(Clone)]
pub struct Cx {
    /// Text.
    pub text: Rc<RefCell<TextSystem>>,
    /// Images.
    pub images: Rc<RefCell<ImageStore>>,
    /// Picture sets added once per services (demo posters and heroes) and shared by every screen, so the page is not
    /// filled again for each screen.
    pub memo: Rc<RefCell<PictureSets>>,
    /// Rasterised icons by `(name, pixel size)`, see `memo` for the idea.
    pub icon_cache: Rc<RefCell<IconCache>>,
    /// Pictures read from the app's own files, by name, shared by every screen (see [`crate::kept`]).
    pub kept: Rc<RefCell<crate::kept::KeptPictures>>,
    /// The video hand-over to a host with a GPU layer.
    pub video: Rc<RefCell<VideoHandoff>>,
    /// Pixels per point of the surface the icons are rasterised for. The window's scale can change after the screens
    /// exist (a Wayland compositor announces its fractional scale after the first frame, a window moves to another
    /// monitor); every screen's `Icons` reads it from here, so the next layout rasterises at the new scale instead of
    /// stretching 1x pictures.
    pub scale: Rc<Cell<f32>>,
    /// The text and its style of the field with the keyboard, as `field::field_content` drew it last. A pointer press
    /// finds the letter under it here, for every field of every screen.
    pub field_text: Rc<RefCell<Option<(String, swiftly_text::TextStyle)>>>,
    /// The width that text wraps at in a field of several lines; `None` for a field of one line.
    pub field_wrap: Rc<Cell<Option<f32>>>,
    /// The press that is down comes from a mouse button (the shell says so). A held mouse button stays a click; only a
    /// finger's long press opens a menu, the mouse has its right button for that.
    pub mouse_press: Rc<Cell<bool>>,
}

impl Cx {
    /// With system fonts discovered (production).
    pub fn new() -> Cx {
        Cx::with_fonts(FontSystem::new())
    }

    /// With the bundled Inter only (deterministic tests and goldens).
    pub fn deterministic() -> Cx {
        Cx::with_fonts(FontSystem::bundled_only())
    }

    fn with_fonts(fonts: FontSystem) -> Cx {
        Cx {
            text: Rc::new(RefCell::new(TextSystem {
                fonts,
                atlas: GlyphAtlas::new(1024),
                cache: HashMap::new(),
            })),
            images: Rc::new(RefCell::new(ImageStore::new(2048))),
            memo: Rc::new(RefCell::new(HashMap::new())),
            icon_cache: Rc::new(RefCell::new(HashMap::new())),
            kept: Rc::default(),
            video: Rc::new(RefCell::new(VideoHandoff::default())),
            scale: Rc::new(Cell::new(1.0)),
            field_text: Rc::new(RefCell::new(None)),
            field_wrap: Rc::new(Cell::new(None)),
            mouse_press: Rc::new(Cell::new(false)),
        }
    }

    /// The same services with a `size x size` image page (call before anything is added). Screens that show real
    /// pictures use 4096 so a window full of posters fits next to the icons.
    pub fn with_image_page(mut self, size: u32) -> Cx {
        self.images = Rc::new(RefCell::new(ImageStore::new(size)));
        self.icon_cache = Rc::new(RefCell::new(HashMap::new()));
        self.memo = Rc::new(RefCell::new(HashMap::new()));
        self.kept = Rc::default();
        self
    }

    /// Like [`Cx::with_image_page`] with a page that is `width` wide and `height` rows high.
    pub fn with_image_page_size(mut self, width: u32, height: u32) -> Cx {
        self.images = Rc::new(RefCell::new(ImageStore::with_size(width, height)));
        self.icon_cache = Rc::new(RefCell::new(HashMap::new()));
        self.memo = Rc::new(RefCell::new(HashMap::new()));
        self.kept = Rc::default();
        self
    }

    /// Adds a picture to the image page.
    pub fn add_image(&self, w: u32, h: u32, rgba: &[u8]) -> Option<ImageId> {
        self.images.borrow_mut().add(w, h, rgba)
    }

    /// The size text takes for a proposal: `nil` = one line at natural width, a value wraps (and truncates after
    /// `lines`), zero measures at one point (longest word / ellipsis), infinity = natural width.
    pub fn measure_text(
        &self,
        text: &str,
        style: &TextStyle,
        lines: Option<usize>,
        p: Proposal,
    ) -> Size {
        let width =
            p.w.filter(|w| w.is_finite())
                .map(|w| w.max(1.0) + FIT_SLACK_PT);
        let l = self
            .text
            .borrow_mut()
            .layout(text, style, width, lines, Align::Start);
        let (w, h) = l.size();
        Size::new(w, h)
    }
}

impl Default for Cx {
    fn default() -> Cx {
        Cx::new()
    }
}
