//! The embedded app icon picture, decoded from its PNG. No window dependency, so the shared sign-in pages (which also
//! build without the `window` feature for the Apple shells) and the window code read the same picture.

const ICON_256: &[u8] = include_bytes!("../assets/app-icon-256.png");
const ICON_64: &[u8] = include_bytes!("../assets/app-icon-64.png");

/// The same logo with its corners already cut (the files the Linux packages install as the launcher icon).
#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
const ROUND_256: &[u8] =
    include_bytes!("../../../Distribution/desktop/icons/swiftly-player-256.png");
#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
const ROUND_64: &[u8] = include_bytes!("../../../Distribution/desktop/icons/swiftly-player-64.png");

/// The embedded logo picture (`small`: 64 px, otherwise 256 px) as straight-alpha RGBA with its size; `None` when it
/// cannot be decoded.
pub fn icon_rgba(small: bool) -> Option<Picture> {
    decode(if small { ICON_64 } else { ICON_256 })
}

/// The logo as the shell shows it for the app itself (window icon, taskbar, task switcher). Linux shells draw a picture
/// exactly as given, where iOS and macOS cut the square's corners themselves, so on Linux this is the picture with its
/// corners cut; everywhere else it is [`icon_rgba`].
pub fn shell_icon_rgba(small: bool) -> Option<Picture> {
    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ))]
    {
        decode(if small { ROUND_64 } else { ROUND_256 })
    }
    #[cfg(not(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    )))]
    {
        icon_rgba(small)
    }
}

/// The original wordmark of a server product (rasterized from the brand's own SVG, never redrawn), straight-alpha RGBA.
pub fn brand_rgba(kind: swiftly_jellyfin::ServerKind) -> Option<Picture> {
    use swiftly_jellyfin::ServerKind as K;
    decode(match kind {
        K::Jellyfin => include_bytes!("../assets/brand/jellyfin.png").as_slice(),
        K::Plex => include_bytes!("../assets/brand/plex.png").as_slice(),
        K::Emby => include_bytes!("../assets/brand/emby.png").as_slice(),
        // No wordmark yet: the login card step brings the Engine mark.
        K::Swiftly => return None,
    })
}

/// A decoded picture: straight-alpha RGBA, width, height.
pub type Picture = (Vec<u8>, u32, u32);

/// The pictures of the support card's look stack (`SwiftlyLookStack`: build 61 draws the look tiles, the same pictures as the looks panel; `LookFan-Sunset`, `LookIcon-Original`,
/// `LookIcon-NeonNight` of the Mac asset catalogue), straight-alpha RGBA with their size.
pub fn look_stack_rgba(index: usize) -> Option<&'static Picture> {
    static PICTURES: std::sync::OnceLock<[Option<Picture>; 3]> = std::sync::OnceLock::new();
    PICTURES
        .get_or_init(|| {
            [
                decode(include_bytes!("../assets/looks/tile-sunset.png")),
                decode(include_bytes!("../assets/looks/tile-original.png")),
                decode(include_bytes!("../assets/looks/tile-neonNight.png")),
            ]
        })
        .get(index)?
        .as_ref()
}

/// The tile of a look in the pickers (`LookIcon-*` of the Catalyst asset catalogue, `Look.tileName`), straight-alpha RGBA with
/// its size, by the look's id. An unknown id gets the original's tile, like `tileName`'s default.
pub fn look_tile_rgba(id: &str) -> Option<&'static Picture> {
    // One list in the order of `Look::all()`; the ids are matched by position below, not spelled out as strings here.
    static TILES: std::sync::OnceLock<Vec<Option<Picture>>> = std::sync::OnceLock::new();
    let tiles = TILES.get_or_init(|| {
        vec![
            decode(include_bytes!("../assets/looks/tile-original.png")),
            decode(include_bytes!("../assets/looks/tile-winter.png")),
            decode(include_bytes!("../assets/looks/tile-halloween.png")),
            decode(include_bytes!("../assets/looks/tile-neonNight.png")),
            decode(include_bytes!("../assets/looks/tile-sunset.png")),
            decode(include_bytes!("../assets/looks/tile-aurora.png")),
            decode(include_bytes!("../assets/looks/tile-ice.png")),
            decode(include_bytes!("../assets/looks/tile-ember.png")),
            decode(include_bytes!("../assets/looks/tile-gold.png")),
            decode(include_bytes!("../assets/looks/tile-emerald.png")),
            decode(include_bytes!("../assets/looks/tile-silver.png")),
        ]
    });
    let at = swiftly_support::look::Look::ALL
        .iter()
        .position(|l| l.id == id)
        .unwrap_or(0);
    tiles.get(at)?.as_ref()
}

fn decode(png_bytes: &[u8]) -> Option<Picture> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes))
        .read_info()
        .ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return None,
    };
    Some((rgba, info.width, info.height))
}

/// The app icon picture (the 256 px logo, straight-alpha RGBA, width, height) decoded once, for pages that show the icon
/// itself (the first-start and sign-in pages). `None` when the embedded picture cannot be decoded.
pub fn app_icon_picture() -> Option<&'static Picture> {
    static PICTURE: std::sync::OnceLock<Option<Picture>> = std::sync::OnceLock::new();
    PICTURE.get_or_init(|| icon_rgba(false)).as_ref()
}
