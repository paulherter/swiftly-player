import CoreGraphics
import Foundation
import ImageIO
import JellyfinKit
import SwiftUI
import SwiftlyDesign
#if SWIFTLY_MUSIC
import func SwiftlyMusicCore.moodColor
import func SwiftlyMusicCore.moodMesh
import func SwiftlyMusicCore.moodNoiseTile
import func SwiftlyMusicCore.pictureTones
import func SwiftlyMusicCore.pictureTonesFromBlurhash
import func SwiftlyMusicCore.toneAt
import func SwiftlyMusicCore.toneGrid
import struct SwiftlyMusicCore.ToneGridPoint
#else
import func SwiftlyCore.moodColor
import func SwiftlyCore.moodMesh
import func SwiftlyCore.moodMeshClassic
import func SwiftlyCore.moodNoiseTile
import func SwiftlyCore.pictureTones
import func SwiftlyCore.pictureTonesFromBlurhash
import func SwiftlyCore.toneAt
import func SwiftlyCore.toneGrid
import struct SwiftlyCore.ToneGridPoint
#endif

/// **The hue of an image: only the tone, not the color.**
///
/// The detail page tints its background after the backdrop image. What is
/// deliberately *not* taken over matters: the app sets saturation and
/// brightness itself, only the hue comes from the image.
///
/// Reason: averaging a dark movie poster almost always gives brownish gray,
/// because opposing colors cancel out. Taking only the hue and fixing the rest
/// makes the result always look like Swiftly: a cool film turns blue-green, a
/// warm one amber, and both stay equally dark and restrained.
///
/// **Averaging happens on the circle, not on the number.** Hues are angles:
/// 350 and 10 degrees are neighbors, but their arithmetic mean is 180, the
/// opposite color. So hues are added as unit vectors and converted back.
///
/// Weight is the squared saturation: the most colorful spot carries the
/// impression of the image, not the gray area around it.
///
/// **Shared, because the iPhone needs the same hue.** TV and iPhone compute the
/// same hues from the same image; each platform decides how they become a
/// background (`TVImageReason.swift`, `Sources/iOS/ImageMood.swift`).
@MainActor
final class ImageTone {
    static let shared = ImageTone()

    /// Computed once, then remembered. Otherwise every return to the same page
    /// recomputes, and the background fades in each time.
    ///
    /// **Capped.** An entry is small, but browsing a library for an hour collects
    /// thousands; the oldest drop out.
    private var known: [URL: [Double]] = [:]
    private var railsEpisode: [URL] = []
    private static let atMost = 300
    private var ongoing: [URL: Task<[Double]?, Never>] = [:]

    /// **Already known?** No waiting, no `await`.
    ///
    /// Lets the detail page set the hues **immediately** instead of fading them in.
    /// Coming from the home page they are usually there already: it computes them on
    /// image change, and both pages fetch the same image (`width: 1600`).
    ///
    /// `nil` means "never computed", an empty array "computed, found nothing". These
    /// differ: a grayscale image must not be searched again on every open.
    func remembered(for url: URL) -> [Double]? { known[name(url)] }

    /// The name without the token: a held address and the real one are the same picture.
    private func name(_ url: URL) -> URL { URL(string: ImageKey.of(url)) ?? url }

    /// **The hues of a picture from its BlurHash**: no download, no waiting, known in the page's first frame (Q8: the detail
    /// page's colour came only after the picture's own tones had been fetched and computed). Empty when there is no hash.
    nonisolated static func tones(blurHash: String?) -> [Double] {
        guard let blurHash, !blurHash.isEmpty else { return [] }
        return pictureTonesFromBlurhash(hash: blurHash)
    }

    // `vorrechnen` existed while only the detail pages were tinted and the home
    // page merely precomputed the hue. Now the home page tints itself, so
    // `ImageReason` computes it there anyway, and `remembered(fuer:)` lets the detail
    // page take it over without waiting or cross-fading.

    /// Up to three hues in degrees, by weight; empty if none can be derived.
    func tones(for url: URL) async -> [Double] {
        let name = name(url)
        if let done = known[name] { return done }
        if let running = ongoing[name] { return await running.value ?? [] }

        // **Detached, not just `nonisolated`.** A plain `Task` inherits the main
        // actor, and `audioOut` ran on it despite `nonisolated`: decoding, downscaling
        // and a histogram over every pixel, in the middle of a focus change.
        let task = Task.detached(priority: .userInitiated) { () -> [Double]? in
            guard let data = await ImageStore.bytes(of: url) else { return nil }
            return Self.audioOut(data)
        }
        ongoing[name] = task
        let read = await task.value
        ongoing[name] = nil
        // A picture that did not load says nothing about its colour: not remembered, the next visit asks again.
        guard let result = read else { return [] }
        if known[name] == nil { railsEpisode.append(name) }
        known[name] = result
        if railsEpisode.count > Self.atMost {
            let distance = railsEpisode.prefix(railsEpisode.count - Self.atMost)
            for alt in distance { known[alt] = nil }
            railsEpisode.removeFirst(distance.count)
        }
        return result
    }

    /// Downscaled to 32 x 32, then pixel by pixel into a hue histogram.
    ///
    /// **A single mean is not enough.** An image rarely has just one hue: a sunset
    /// is orange **and** blue, and the mean of both is neither.
    ///
    /// So: 36 bins of ten degrees each, weighted by squared saturation times
    /// brightness. The strongest peaks are then picked with a minimum distance: two
    /// adjacent bins are the same hue, not a second one.
    ///
    /// **Five, not three.** More hues mean more movement across the surface, which
    /// is also the best remedy against banding: the more the three channels run at
    /// different speeds, the less their quantization steps coincide.
    nonisolated static func audioOut(_ data: Data) -> [Double] {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceThumbnailMaxPixelSize: 48,
                  kCGImageSourceCreateThumbnailWithTransform: true,
              ] as CFDictionary)
        else { return [] }

        let width = image.width, height = image.height
        guard width > 0, height > 0 else { return [] }

        var points = [UInt8](repeating: 0, count: width * height * 4)
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let area = CGContext(data: &points, width: width, height: height,
                                      bitsPerComponent: 8, bytesPerRow: width * 4,
                                      space: space,
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        else { return [] }
        area.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))

        // The histogram and peaks are the core's (`picture_tones`).
        return pictureTones(rgba: Data(points))
    }

}

extension ImageTone {
    /// Saturation and brightness now live in `ImageReason.farbe(at:)`, where they
    /// depend on the position in the mesh. The former `farbe` and `grundfarbe`
    /// existed only while the background was one surface plus stacked clouds; they
    /// went away with the mesh.

    /// **Fine noise against banding.**
    ///
    /// Banding comes from the number representation, not the gradient: eight bits
    /// per channel give 256 levels, and a gradient that passes through only a few
    /// levels over a thousand points necessarily has wide bands of equal color. On
    /// a large dark screen every boundary is visible.
    ///
    /// A softer gradient does not help, the steps just move. The boundary must be
    /// **broken up**: a touch of random noise makes neighboring points land on one
    /// level or the other. The eye averages over it and sees the transition the
    /// numbers cannot represent. This is dithering.
    ///
    /// **The amplitude is the whole trick, and it is tiny.** About **one** level is
    /// needed: just enough for a point to fall on either level.
    ///
    /// An earlier value of 3.5 percent gives around nine levels of swing with black
    /// and white at full random opacity. That is visible grain, not dither.
    ///
    /// 255 x 0.008 x 0.5 (mean opacity) = about 1 level
    ///
    /// Tiled at 96 x 96. Nothing is visible except that the bands are gone.
    static let noise: Image = {
        // The tile itself (96 x 96, xorshift, black or white at random coverage) is the core's.
        if let tile = noiseImage(from: [UInt8](moodNoiseTile())) { return Image(decorative: tile, scale: 1) }
        // A transparent 1 pt tile for the failure case: no dither, no crash.
        return Image(size: CGSize(width: 1, height: 1)) { _ in }
    }()

    static let noiseSide = 96

    /// The noise tile as a picture, or nil when the bytes are too few or the context cannot be made. The pointer to the
    /// bytes is used only inside `withUnsafeBytes` (a pointer from `&array` is valid for the call it is passed to only).
    static func noiseImage(from bytes: [UInt8]) -> CGImage? {
        let border = noiseSide
        guard bytes.count >= border * border * 4,
              let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        var points = bytes
        return points.withUnsafeMutableBytes { raw -> CGImage? in
            // makeImage copies the bytes, so the pointer is not kept past this closure.
            guard let base = raw.baseAddress,
                  let area = CGContext(data: base, width: border, height: border,
                                       bitsPerComponent: 8, bytesPerRow: border * 4,
                                       space: space,
                                       bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { return nil }
            return area.makeImage()
        }
    }

    /// **One round fade instead of two.**
    ///
    /// Two stacked masks, one horizontal and one vertical, produce a
    /// **rectangular** falloff. However soft each is, their product traces the two
    /// straight lines they act along, and in the corner where both are half
    /// applied it gets doubly dark. Smoothed edges are still edges.
    ///
    /// A single radial falloff has no direction it acts along, hence no straight
    /// line to trace.
    ///
    /// Same curve as everywhere else, so neither start nor end has a kink where a
    /// band could form.
}

// MARK: - The mesh

/// **How hues become a background, identical on TV and iPhone.**
/// Originally in the tvOS `ImageReason`; the iPhone paints its detail pages from
/// the same computation now, hence it lives here. The numbers are style tokens
/// (`Colors.swift`, "color from the image").
extension ImageTone {
    /// **A mesh instead of stacked gradients.**
    ///
    /// Previously a linear base gradient and up to five radial clouds were stacked.
    /// Each has stops, the slope jumps at every stop, and every jump reads as a band.
    /// Five translucent layers also add up to blotchy transitions that no tuning of
    /// the numbers could fix, because the structure itself created the edges.
    ///
    /// `MeshGradient` instead interpolates on the GPU over a **surface**: nine
    /// control points with a smooth layer between. There are no stops to kink at
    /// and no stacked layers to add up. Available since tvOS 18; our target is 18.0.
    ///
    /// Colors follow the layout of the image: top right, where the backdrop sits,
    /// the strongest hue is brightest; toward the bottom left it gets darker until
    /// it merges into the background. The remaining hues fill the middle so color
    /// actually changes across the surface.
    static func network(_ tones: [Double]) -> MeshGradient {
        // Five by five control points; the colour at each is the core's (`tone_grid`).
        let grid = toneGrid(tones: tones)
        return MeshGradient(width: 5, height: 5,
                            points: grid.map { [$0.x, $0.y] },
                            colors: grid.map(color))
    }

    /// Which color sits at which point of the mesh.
    ///
    /// **Continuous, not per cell.** Previously an integer index picked the hue, so
    /// the color jumped from point to point, and with five hues orange quickly sat
    /// next to blue. Now a value from 0 to 1 runs diagonally across the surface and
    /// blends between neighboring hues, so two neighbors in the mesh differ by only
    /// a fraction of a hue distance.
    ///
    /// Two things decide: proximity to the backdrop at the top right sets **how
    /// bright** it gets, the position in the mesh sets **which** hue.
    static func color(_ tones: [Double], at point: SIMD2<Float>) -> Color {
        color(toneAt(tones: tones, x: Double(point.x), y: Double(point.y)))
    }

    /// A tone point of the core as a colour; no hues: the page colour.
    private static func color(_ point: ToneGridPoint) -> Color {
        guard let hue = point.hue, let saturation = point.saturation, let brightness = point.brightness
        else { return Theme.reason }
        // lint-components: allow data colour: a tone point of the core, not a UI colour
        return Color(hue: hue / 360, saturation: saturation, brightness: brightness)
    }

    /// The tone of the top glow of a page without a look of its own: the picture's strongest hue at a glow's brightness (the page tints are dark and would not show as a light).
    static func glowTone(_ tones: [Double]) -> Color {
        guard let hue = tones.first else { return Theme.reason }
        // lint-components: allow data colour: a hue of the picture, not a UI colour
        return Color(hue: hue / 360, saturation: SwiftlyTokens.Backdrop.glowContentSaturation, brightness: 1)
    }

    /// Same color as ``farbe(_:at:)``, but `decay` (1 ... 0) leads it back to
    /// `reason`, **in OKLab**: lightness and chroma together, until at 0 exactly
    /// `reason` remains. An opacity over `reason` blended in sRGB, and where the color
    /// was darker than the background an edge showed while scrolling. Computed in
    /// the core (`mood_color`).
    static func color(_ tones: [Double], x: Double, y: Double, decay f: Double) -> Color {
        guard !tones.isEmpty else { return Theme.reason }
        let from = moodColor(tones: tones, x: x, y: y, decay: f)
        return Color(.sRGB, red: from.red, green: from.green, blue: from.blue)
    }

    /// **The mesh for a detail page that fades out into `reason`** (iPhone). At the
    /// top exactly the TV's image over `colorHeight`; from `since` it runs over `runOut`
    /// along a smootherstep curve exactly to `reason`, with control rows dense over
    /// the fade, blended in a perceptually uniform color space.
    static func network(_ tones: [Double], height: Double, colorHeight: Double, since: Double,
                     runOut: Double, classic: Bool = false, fuller: Bool = false) -> MeshGradient {
        // `classic`: the title page's colour as it stood in version 1.1.1 (the core's `mood_mesh_classic`).
        #if SWIFTLY_MUSIC
        // Music has no classic title page; its core does not carry `mood_mesh_classic`.
        let mesh = moodMesh(tones: tones, height: height, colorHeight: colorHeight, since: since, runOut: runOut)
        #else
        let mesh = classic
            ? moodMeshClassic(tones: tones, height: height, colorHeight: colorHeight, since: since, runOut: runOut)
            : moodMesh(tones: tones, height: height, colorHeight: colorHeight, since: since, runOut: runOut)
        #endif
        return MeshGradient(width: Int(mesh.columns), height: Int(mesh.rows),
                            points: mesh.points.map { [$0.x, $0.y] },
                            colors: mesh.points.map { p in
                                guard fuller else { return Color(.sRGB, red: p.red, green: p.green, blue: p.blue) }
                                // The TV's fuller colour, in the points themselves rather than a second
                                // full-screen layer: saturation × 1.15, and the upper part screened once more at 22 %,
                                // fading out by 60 % of the height so the page still ends dark.
                                let lum = 0.2126 * p.red + 0.7152 * p.green + 0.0722 * p.blue
                                let lift = 0.22 * max(0, min(1, (0.6 - Double(p.y)) / 0.35))
                                func one(_ c: Double) -> Double {
                                    let s = max(0, min(1, lum + 1.15 * (c - lum)))
                                    return s + lift * (1 - (1 - s) * (1 - s) - s)
                                }
                                return Color(.sRGB, red: one(p.red), green: one(p.green), blue: one(p.blue))
                            },
                            background: Theme.reason, smoothsColors: true, colorSpace: .perceptual)
    }

}
