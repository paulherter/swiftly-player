import SwiftUI
import SwiftlyMusicCore

/// What a tile already knows about the page it opens: the key of its cover's tint and its pictures.
struct PageLook {
    let tintKey: String?
    let cover: ImageUrls?
}

/// **The colour of a page before the page has loaded.** A tile that opens a page (album, playlist, Lieblingssongs,
/// artist) leaves its cover's tint key and pictures here while it is drawn; the page reads them on its first frame, so
/// its wash stands in the cover's colour from the start instead of fading in once the page's model and picture arrived
/// The tint itself is the core's (`CoverTintFeeder.tint(for:)`), remembered
/// per cover across launches. Bounded: the pages of the tiles seen last.
@MainActor
final class PageTintMemory {
    static let shared = PageTintMemory()

    /// Pages of about ten screens full of tiles.
    static let capacity = 256

    private var looks: RecentlyUsed<MusicRoute, PageLook>

    init(capacity: Int = PageTintMemory.capacity) {
        looks = RecentlyUsed(capacity: capacity)
    }

    var count: Int { looks.count }

    /// A tile that opens `route` shows the cover `images` whose tint is kept under `tintKey`.
    func remember(_ route: MusicRoute?, images: ImageUrls?, tintKey: String?) {
        guard let route, tintKey != nil || images != nil else { return }
        if let known = looks.peek(route), known.tintKey == tintKey, known.cover == images { return }
        looks.set(PageLook(tintKey: tintKey, cover: images), for: route)
    }

    /// What the tile that opened `route` knew; `nil` for a page no tile showed.
    func look(for route: MusicRoute) -> PageLook? { looks.value(for: route) }
}

extension View {
    /// The tile a page zooms out of, leaving its cover's colour for that page (see `PageTintMemory`).
    func musicZoomSource(_ route: MusicRoute?, row: String = "", images: ImageUrls?, tintKey: String?) -> some View {
        let _ = PageTintMemory.shared.remember(route, images: images, tintKey: tintKey)
        return musicZoomSource(route, row: row)
    }
}

// MARK: - The page's accent

extension EnvironmentValues {
    /// The accent of a cover-led page (album, playlist, artist): the cover's own hue, readable on the dark page. `nil`
    /// leaves every part on the app's accent (a grey cover, or the tint has not arrived yet).
    @Entry var pageAccent: Color?
}

extension CoverTint {
    /// The cover's hue lifted until it reads on the page (contrast 4.5 : 1 against the dark page); `nil` for a grey cover.
    var pageAccent: Color? {
        guard colourfulness >= Self.greyBelow else { return nil }
        let hue = CGFloat(hue / 360)   // token-lint: allow degrees to unit
        var saturation = min(Self.baseSaturation + CGFloat(chroma) * Self.saturationPerChroma, Self.maxSaturation)
        let page = Self.pageLuminance
        while saturation > 0 {
            let colour = UIColor(hue: hue, saturation: saturation, brightness: 1, alpha: 1)
            if (Self.luminance(colour) + 0.05) / (page + 0.05) >= Self.minContrast { return Color(colour) }
            saturation -= Self.saturationStep
        }
        return nil
    }

    // Values of the derivation, not visual tokens: the core's grey line (`GREY_K`) and the WCAG contrast rule.
    private static let greyBelow = 0.04                   // token-lint: allow core's GREY_K
    private static let baseSaturation: CGFloat = 0.35     // token-lint: allow accent derivation
    private static let saturationPerChroma: CGFloat = 3   // token-lint: allow accent derivation
    private static let maxSaturation: CGFloat = 0.7       // token-lint: allow accent derivation
    private static let saturationStep: CGFloat = 0.05     // token-lint: allow accent derivation
    private static let minContrast: CGFloat = 4.5         // token-lint: allow WCAG AA
    private static let pageLuminance: CGFloat = 0.01      // token-lint: allow darkest-to-lightest page wash

    private static func luminance(_ colour: UIColor) -> CGFloat {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        colour.getRed(&r, green: &g, blue: &b, alpha: &a)
        func lin(_ c: CGFloat) -> CGFloat { c <= 0.03928 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4) }
        return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }
}
