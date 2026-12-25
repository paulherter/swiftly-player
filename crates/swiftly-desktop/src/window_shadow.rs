//! The window's shadow under KDE, through `org_kde_kwin_shadow`. KWin draws a shadow only from a server decoration or from
//! this protocol, and the app draws its own caption, so without it the window is the only one on the desktop that lies
//! flat. The compositor draws the shadow outside the window: the window's size, its geometry and its pictures stay as they
//! are, and a fullscreen or maximised window gets none (KWin's `Window::wantsShadowToBeRendered`).
//!
//! The protocol is optional: GNOME, X11 and every other compositor without it keep the window as it was.
//!
//! The shadow is set once on winit's `wl_surface`, over a second event queue of winit's own connection (the way
//! [`crate::toplevel_icon`] takes for its protocol). It takes effect with the surface's next commit, which is the app's
//! own next frame; this module never commits the surface.

use std::io::Write;
use std::os::fd::AsFd;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_plasma::shadow::client::org_kde_kwin_shadow::OrgKdeKwinShadow;
use wayland_protocols_plasma::shadow::client::org_kde_kwin_shadow_manager::OrgKdeKwinShadowManager;
use winit::window::Window;

use crate::toplevel_icon::{WindowObject, winit_connection, winit_object};

/// One blurred black copy of the window: how far down it is moved, its blur (twice the standard deviation) and its
/// strength. All lengths here are logical pixels.
struct Layer {
    down: f32,
    blur: f32,
    alpha: f32,
}

/// The look of Breeze's default shadow ("Large", full strength), so the window sits among the others like one of them.
const LAYERS: [Layer; 2] = [
    Layer {
        down: 12.0,
        blur: 48.0,
        alpha: 0.8,
    },
    Layer {
        down: 6.0,
        blur: 24.0,
        alpha: 0.2,
    },
];
/// The copies are this much smaller than the window on every side.
const SHRINK: f32 = 3.0;
/// How far the shadow reaches past the window: left and right, top, bottom.
const SIDE: u32 = 65;
const TOP: u32 = 53;
const BOTTOM: u32 = 77;
/// How far a corner tile reaches into the window. Beyond it the shadow no longer changes along the edge, so one row or
/// column of pixels is enough for the edge between two corners.
const INNER: u32 = 84;
/// Under the window nothing is drawn (a window the compositor shows see-through would look dark): the hole starts this
/// far inside, with this corner radius, so that the window's cut corners still have the shadow behind them.
const HOLE_INSET: f32 = 2.0;
const HOLE_RADIUS: f32 = 9.0;

/// Where a tile lies along one axis: at the start (left, top), between the corners, or at the end (right, bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Start,
    Middle,
    End,
}

/// A premultiplied black picture as `wl_shm` `Argb8888`.
struct Tile {
    width: u32,
    height: u32,
    argb: Vec<u8>,
}

/// The error function (Abramowitz and Stegun 7.1.26; the error is far below one step of an 8-bit alpha).
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t
        * (0.254_829_6
            + t * (-0.284_496_72 + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
    (1.0 - poly * (-x * x).exp()).copysign(x)
}

/// How much of a blurred half plane covers a point `inward` pixels inside its edge.
fn covered(inward: f32, blur: f32) -> f32 {
    0.5 + 0.5 * erf(inward / (blur * 0.5 * std::f32::consts::SQRT_2))
}

/// The length of a tile and the distance of each of its pixels from the window's edge (positive = inside the window).
fn axis(place: Place, reach: u32) -> Vec<f32> {
    let from_outside = (0..reach + INNER).map(|i| i as f32 + 0.5 - reach as f32);
    match place {
        Place::Start => from_outside.collect(),
        Place::Middle => vec![f32::INFINITY],
        Place::End => from_outside.rev().collect(),
    }
}

/// Whether a point `x`, `y` pixels inside the nearest edges lies in the hole under the window.
fn in_hole(x: f32, y: f32) -> bool {
    let (x, y) = (x - HOLE_INSET, y - HOLE_INSET);
    if x < 0.0 || y < 0.0 {
        return false;
    }
    let (cx, cy) = ((HOLE_RADIUS - x).max(0.0), (HOLE_RADIUS - y).max(0.0));
    cx * cx + cy * cy <= HOLE_RADIUS * HOLE_RADIUS
}

/// The shadow's strength (0 to 1) at a point `x`, `y` pixels inside the nearest edges; `down` is the direction the shadow
/// moves in seen from the nearer horizontal edge (1 = into the window from the top, -1 = out of it at the bottom).
fn strength(x: f32, y: f32, down: f32) -> f32 {
    if in_hole(x, y) {
        return 0.0;
    }
    let clear = LAYERS.iter().fold(1.0, |clear, l| {
        let a = covered(x - SHRINK, l.blur) * covered(y - SHRINK - down * l.down, l.blur);
        clear * (1.0 - a * l.alpha)
    });
    1.0 - clear
}

fn tile(across: Place, along: Place) -> Tile {
    let xs = axis(across, SIDE);
    let (ys, down) = if along == Place::End {
        (axis(along, BOTTOM), -1.0)
    } else {
        (axis(along, TOP), 1.0)
    };
    let mut argb = Vec::with_capacity(xs.len() * ys.len() * 4);
    for y in &ys {
        for x in &xs {
            let a = (strength(*x, *y, down) * 255.0).round() as u8;
            argb.extend_from_slice(&[0, 0, 0, a]);
        }
    }
    Tile {
        width: xs.len() as u32,
        height: ys.len() as u32,
        argb,
    }
}

/// The eight tiles clockwise from the top left corner.
fn tiles() -> [Tile; 8] {
    use Place::{End, Middle, Start};
    [
        tile(Start, Start),
        tile(Middle, Start),
        tile(End, Start),
        tile(End, Middle),
        tile(End, End),
        tile(Middle, End),
        tile(Start, End),
        tile(Start, Middle),
    ]
}

/// What keeps the shadow alive: KWin removes it when the object goes, and reads the buffers when it builds it. Never
/// dropped, for the reason given at [`crate::toplevel_icon::Held`].
pub struct Held {
    _parts: std::mem::ManuallyDrop<Parts>,
}

#[allow(dead_code)]
struct Parts {
    conn: Connection,
    queue: EventQueue<State>,
    shadow: OrgKdeKwinShadow,
    pool: WlShmPool,
    buffers: Vec<WlBuffer>,
}

struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut State,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
    }
}

macro_rules! no_events {
    ($($interface:ty),*) => {$(
        impl Dispatch<$interface, ()> for State {
            fn event(
                _: &mut State,
                _: &$interface,
                _: <$interface as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<State>,
            ) {
            }
        }
    )*};
}
no_events!(
    WlShm,
    WlShmPool,
    WlBuffer,
    OrgKdeKwinShadowManager,
    OrgKdeKwinShadow
);

/// Gives `window` its shadow when it is a Wayland window and the compositor offers the protocol; `None` otherwise (X11,
/// GNOME, any failure): the window then has none, as before. `SWIFTLY_WINDOW_SHADOW=0` leaves it out, to measure against.
pub fn apply(window: &Window) -> Option<Held> {
    if std::env::var_os("SWIFTLY_WINDOW_SHADOW").is_some_and(|v| v == "0") {
        return None;
    }
    let surface = winit_object(window, WindowObject::Surface)?;
    let conn = winit_connection(window)?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?;
    let qh = queue.handle();
    let manager: OrgKdeKwinShadowManager = globals.bind(&qh, 1..=2, ()).ok()?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).ok()?;
    let surface = WlSurface::from_id(&conn, surface).ok()?;
    let tiles = tiles();
    let total: usize = tiles.iter().map(|t| t.argb.len()).sum();
    let mut file = crate::toplevel_icon::scratch_file()?;
    for t in &tiles {
        file.write_all(&t.argb).ok()?;
    }
    file.flush().ok()?;
    let pool = shm.create_pool(file.as_fd(), i32::try_from(total).ok()?, &qh, ());
    let mut buffers = Vec::with_capacity(tiles.len());
    let mut offset = 0_i32;
    for t in &tiles {
        let (w, h) = (i32::try_from(t.width).ok()?, i32::try_from(t.height).ok()?);
        buffers.push(pool.create_buffer(offset, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ()));
        offset += i32::try_from(t.argb.len()).ok()?;
    }
    let shadow = manager.create(&surface, &qh, ());
    let attach: [fn(&OrgKdeKwinShadow, &WlBuffer); 8] = [
        OrgKdeKwinShadow::attach_top_left,
        OrgKdeKwinShadow::attach_top,
        OrgKdeKwinShadow::attach_top_right,
        OrgKdeKwinShadow::attach_right,
        OrgKdeKwinShadow::attach_bottom_right,
        OrgKdeKwinShadow::attach_bottom,
        OrgKdeKwinShadow::attach_bottom_left,
        OrgKdeKwinShadow::attach_left,
    ];
    for (attach, buffer) in attach.iter().zip(&buffers) {
        attach(&shadow, buffer);
    }
    shadow.set_left_offset(f64::from(SIDE));
    shadow.set_top_offset(f64::from(TOP));
    shadow.set_right_offset(f64::from(SIDE));
    shadow.set_bottom_offset(f64::from(BOTTOM));
    shadow.commit();
    conn.flush().ok()?;
    // One round trip so the requests are known to have arrived (and a protocol error shows up here, not later).
    queue.roundtrip(&mut State).ok()?;
    Some(Held {
        _parts: std::mem::ManuallyDrop::new(Parts {
            conn,
            queue,
            shadow,
            pool,
            buffers,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(t: &Tile, x: u32, y: u32) -> u8 {
        t.argb[((y * t.width + x) * 4 + 3) as usize]
    }

    #[test]
    fn the_shadow_runs_out_before_its_outer_edge() {
        for t in &tiles()[..3] {
            assert!((0..t.width).all(|x| alpha(t, x, 0) <= 1), "top");
        }
        for t in &tiles()[4..7] {
            assert!((0..t.width).all(|x| alpha(t, x, t.height - 1) <= 1));
        }
        let left = &tiles()[7];
        assert!(alpha(left, 0, 0) <= 1);
    }

    #[test]
    fn an_edge_tile_carries_on_where_its_corners_end() {
        let t = tiles();
        for y in 0..t[1].height {
            let edge = i32::from(alpha(&t[1], 0, y));
            assert!((i32::from(alpha(&t[0], t[0].width - 1, y)) - edge).abs() <= 1);
            assert!((i32::from(alpha(&t[2], 0, y)) - edge).abs() <= 1);
        }
        for x in 0..t[7].width {
            let edge = i32::from(alpha(&t[7], x, 0));
            assert!((i32::from(alpha(&t[0], x, t[0].height - 1)) - edge).abs() <= 1);
            assert!((i32::from(alpha(&t[6], x, 0)) - edge).abs() <= 1);
        }
    }

    #[test]
    fn the_shadow_falls_downwards_and_is_the_same_left_and_right() {
        let t = tiles();
        let above = alpha(&t[1], 0, TOP - 10);
        let below = alpha(&t[5], 0, INNER + 9);
        assert!(below > above, "{below} below, {above} above");
        for y in 0..t[0].height {
            for x in 0..t[0].width {
                assert_eq!(alpha(&t[0], x, y), alpha(&t[2], t[2].width - 1 - x, y));
            }
        }
    }

    #[test]
    fn nothing_lies_under_the_window_but_the_cut_corner_has_the_shadow_behind_it() {
        let t = tiles();
        assert_eq!(alpha(&t[0], SIDE + 40, TOP + 40), 0);
        assert_eq!(alpha(&t[1], 0, TOP + 5), 0);
        assert!(
            alpha(&t[0], SIDE, TOP) > 0,
            "the corner pixel of the window"
        );
        assert!(alpha(&t[4], INNER - 1, INNER - 1) > 0);
    }

    #[test]
    fn the_tiles_fit_together_the_way_the_compositor_lays_them_out() {
        let t = tiles();
        assert_eq!((t[1].width, t[5].width), (1, 1));
        assert_eq!((t[3].height, t[7].height), (1, 1));
        assert_eq!(t[0].height, t[1].height);
        assert_eq!(t[6].height, t[5].height);
        assert_eq!(t[0].width, t[7].width);
        for t in &t {
            assert_eq!(t.argb.len(), (t.width * t.height * 4) as usize);
        }
    }
}
