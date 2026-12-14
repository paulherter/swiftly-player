import SwiftUI
import UIKit
import CoreImage

private typealias Tok = SwiftlyDesignTokens.Touch

/// **The three tones of a cover** (the core's `cover_tint`, A5 feeds them): `mini` fills the mini player,
/// `top` is the Wiedergabe sheet at the top, `deep` at the bottom (it runs out towards the ground).
struct SheetTints: Equatable, Sendable {
    var mini: SheetRGB
    var top: SheetRGB
    var deep: SheetRGB

    /// Stand-in until the core delivers all three: the same hue, lighter at the top and much darker at the
    /// bottom (draft 7 ratios: top = mini x 1.2, deep = mini x 0.25).
    static func derived(fromMini mini: SheetRGB) -> SheetTints {
        func scaled(_ k: Double) -> SheetRGB {
            SheetRGB(red: min(mini.red * k, 1), green: min(mini.green * k, 1), blue: min(mini.blue * k, 1))
        }
        return SheetTints(mini: mini, top: scaled(1.2), deep: scaled(0.25))
    }
}

extension SheetTints {
    /// **The marked heart's colour**: the ground's hue, light and with its saturation capped, so it reads on the
    /// ground; a grey cover gives a near-white heart.
    var heart: Color {
        var hue: CGFloat = 0, saturation: CGFloat = 0, brightness: CGFloat = 0, alpha: CGFloat = 0
        UIColor(red: top.red, green: top.green, blue: top.blue, alpha: 1)
            .getHue(&hue, saturation: &saturation, brightness: &brightness, alpha: &alpha)
        // lint-components: allow data colour: the hue of the cover's tint, not a UI colour
        return Color(hue: Double(hue), saturation: min(Double(saturation), 0.5), brightness: 1)   // token-lint: allow heart saturation cap
    }

    // Rule: the Wiedergabe keeps the cover's dominant hue at its full chroma (OKLCH, cap 0.14 top / 0.11 bottom) at the lightest OKLab L up to 0.46 top / 0.34 bottom at which text.secondary still reads at 4.5:1.
    nonisolated static let topRole = (lightness: 0.46, chromaCap: 0.14)    // token-lint: allow tint rule, no token
    nonisolated static let deepRole = (lightness: 0.34, chromaCap: 0.11)   // token-lint: allow tint rule, no token
    /// The quietest text that stands on the ground (`text.secondary`).
    nonisolated static let quietText = SheetRGB(token: SwiftlyDesignTokens.Palette.textSecondary)
    nonisolated static let minContrast = 4.5

    /// The Wiedergabe's top and bottom from the core's dominant hue and chroma (`CoverTint.hue`, `.chroma`; the core
    /// already turns a grey cover's chroma down); the mini player keeps the core's own tone.
    nonisolated static func player(hue: Double, chroma: Double, mini: SheetRGB) -> SheetTints {
        SheetTints(mini: mini,
                   top: TintMath.readable(hue: hue, chroma: min(chroma, topRole.chromaCap), lightness: topRole.lightness),
                   deep: TintMath.readable(hue: hue, chroma: min(chroma, deepRole.chromaCap), lightness: deepRole.lightness))
    }
}

/// OKLab/OKLCH and WCAG contrast, the same maths as the core's `swiftly-images::color`.
nonisolated enum TintMath {
    /// The colour at `lightness` (lowered in steps of 0.01 until `SheetTints.quietText` reads at `minContrast`).
    static func readable(hue: Double, chroma: Double, lightness: Double) -> SheetRGB {
        var l = lightness
        while true {
            let colour = lch(l, chroma, hue)
            if l <= 0 || contrast(SheetTints.quietText, colour) >= SheetTints.minContrast { return colour }
            l -= 0.01
        }
    }

    /// OKLCH to sRGB, the hue kept: the chroma walks down in steps of 0.002 until the colour fits sRGB.
    static func lch(_ l: Double, _ chroma: Double, _ hue: Double) -> SheetRGB {
        let w = hue * .pi / 180
        var c = max(chroma, 0)
        while c > 0 {
            if let found = srgb(l, c * cos(w), c * sin(w)) { return found }
            c -= 0.002
        }
        return srgb(l, 0, 0) ?? SheetRGB(red: l, green: l, blue: l)
    }

    static func srgb(_ lab: Double, _ a: Double, _ b: Double) -> SheetRGB? {
        let l = pow(lab + 0.3963377774 * a + 0.2158037573 * b, 3)
        let m = pow(lab - 0.1055613458 * a - 0.0638541728 * b, 3)
        let s = pow(lab - 0.0894841775 * a - 1.2914855480 * b, 3)
        let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s
        let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s
        let bb = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
        guard [r, g, bb].allSatisfy({ (-0.0001...1.0001).contains($0) }) else { return nil }
        return SheetRGB(red: gamma(max(r, 0)), green: gamma(max(g, 0)), blue: gamma(max(bb, 0)))
    }

    static func gamma(_ x: Double) -> Double { x <= 0.0031308 ? 12.92 * x : 1.055 * pow(x, 1 / 2.4) - 0.055 }
    static func linear(_ x: Double) -> Double { x <= 0.04045 ? x / 12.92 : pow((x + 0.055) / 1.055, 2.4) }

    static func luminance(_ c: SheetRGB) -> Double {
        0.2126 * linear(c.red) + 0.7152 * linear(c.green) + 0.0722 * linear(c.blue)
    }

    static func contrast(_ a: SheetRGB, _ b: SheetRGB) -> Double {
        let ya = luminance(a), yb = luminance(b)
        return (max(ya, yb) + 0.05) / (min(ya, yb) + 0.05)
    }
}

/// **The blurred cover under the Wiedergabe ground** (draft 7: the cover at 45 % opacity, blur 90, laid out
/// 793 pt square at x -200, y 200 of the sheet).
///
/// The blur is made once per cover (Core Image, on a 96 px copy), never live: a live blur of this size would
/// cost the GPU every frame and the picture only changes with the song.
enum CoverWash {
    /// Transparent margin around the picture, in tile pixels, so the blur fades out at the edge like a layer blur.
    nonisolated private static let pad = 24
    nonisolated private static let side = 96
    /// Layer blur 90 of the draft: sigma 45 pt on a 793 pt picture, in picture pixels.
    nonisolated private static var sigma: Double { 45 * Double(side) / 793 }

    /// The picture's edge in points inside the wash image (picture plus transparent margin on every side).
    static let picture: CGFloat = 793   // token-lint: allow draft 7 wash size, no token yet
    static let padded: CGFloat = picture * CGFloat(side + 2 * pad) / CGFloat(side)

    nonisolated(unsafe) private static var cache: [ObjectIdentifier: UIImage] = [:]
    private static let lock = NSLock()
    /// One Core Image context for all covers (thread safe): making one per cover costs a visible hitch.
    private static let context = CIContext()

    /// Makes the wash of a cover ahead of its song change on the main thread (DEBUG stand-in only; the player model
    /// uses `prepare`, which works off the main thread).
    @MainActor static func prewarm(_ cover: UIImage?) { if let cover { store(cover, make(cover)) } }

    /// The wash if it is ready, never computed here: the sheet's `body` must not blur a picture.
    nonisolated static func cached(for cover: UIImage?) -> UIImage? {
        guard let cover else { return nil }
        lock.lock(); defer { lock.unlock() }
        return cache[ObjectIdentifier(cover)]
    }

    /// Makes the wash off the main thread; the caller tells the sheet (`NowPlayingSource.washRevision`) when it is there.
    static func prepare(_ cover: UIImage?) async {
        guard let cover, cached(for: cover) == nil else { return }
        let box = WashBox(image: cover)
        let made = await Task.detached(priority: .utility) { WashBox(image: make(box.image)) }.value
        store(cover, made.image)
    }

    private struct WashBox: @unchecked Sendable { let image: UIImage? }

    nonisolated private static func store(_ cover: UIImage, _ wash: UIImage?) {
        guard let wash else { return }
        lock.lock(); defer { lock.unlock() }
        if cache.count > 16 { cache.removeAll() }
        cache[ObjectIdentifier(cover)] = wash
    }

    nonisolated private static func make(_ cover: UIImage?) -> UIImage? {
        guard let cover, let cg = cover.cgImage else { return nil }
        let total = side + 2 * pad
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        guard let small = CGContext(data: nil, width: total, height: total, bitsPerComponent: 8, bytesPerRow: 0,
                                    space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        small.interpolationQuality = .high
        small.draw(cg, in: CGRect(x: pad, y: pad, width: side, height: side))
        guard let flat = small.makeImage() else { return nil }
        let blurred = CIImage(cgImage: flat)
            .applyingGaussianBlur(sigma: sigma)
            .cropped(to: CGRect(x: 0, y: 0, width: total, height: total))
        // 16 bit out: a blur this wide changes by less than one 8 bit step over many pixels (`WashBake.pixels`).
        guard let out = context.createCGImage(blurred, from: blurred.extent, format: .RGBA16, colorSpace: space) else { return nil }
        return UIImage(cgImage: out)
    }
}

/// **The Wiedergabe ground** (draft 7), back to front: a vertical gradient `tint/headerTop` to `tint/deep`,
/// the blurred cover at 45 %, the shade (`tint/deep`: clear, 20 %, 80 %, solid at 45/75/100 % of the height)
/// that makes the controls readable, and the grain against banding over all of it.
struct SheetWash: View {
    let tints: SheetTints
    let wash: UIImage?
    var lift: CGFloat = 0

    private static let washOpacity: Double = 0.45     // token-lint: allow draft 7 wash opacity, no token yet
    private static let washX: CGFloat = -200          // token-lint: allow draft 7 wash place, no token yet
    private static let washY: CGFloat = 200           // token-lint: allow draft 7 wash place, no token yet

    var body: some View {
        // Overlays, not a ZStack: the 793 pt picture must not grow the ground beyond its frame.
        LinearGradient(colors: [tints.top.color, tints.deep.color], startPoint: .top, endPoint: .bottom)
            .overlay(alignment: .topLeading) {
                if let wash {
                    // Laid out like the draft's 793 pt square at (-200, 200); the margin of the picture is outside it.
                    let extra = (CoverWash.padded - CoverWash.picture) / 2
                    Image(uiImage: wash)
                        .resizable()
                        .frame(width: CoverWash.padded, height: CoverWash.padded)
                        .opacity(Self.washOpacity)
                        .offset(x: Self.washX - extra, y: lift + Self.washY - extra)
                }
            }
            .overlay {
                LinearGradient(stops: [.init(color: tints.deep.color.opacity(0), location: 0),
                                       .init(color: tints.deep.color.opacity(0.2), location: 0.45),
                                       .init(color: tints.deep.color.opacity(0.8), location: 0.75),
                                       .init(color: tints.deep.color, location: 1)],
                               startPoint: .top, endPoint: .bottom)
            }
            .overlay { GrainOverlay() }
            .clipped()
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

/// A soft shadow that is drawn only OUTSIDE the shape: behind a translucent glass a filled shadow shape would
/// darken the blur. The shadow shape is cut out with a destination-out mask, so it is its own layer and the
/// glass keeps its live blur.
struct OuterShadow: View {
    let corner: CGFloat
    let color: Color
    let radius: CGFloat
    let y: CGFloat

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: corner, style: .continuous)
        shape.fill(Color.black)   // token-lint: allow shadow caster, never visible
            .shadow(color: color, radius: radius, y: y)
            .mask {
                Rectangle().padding(-(radius * 3 + y))
                    .overlay { shape.blendMode(.destinationOut) }
                    .compositingGroup()
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

// MARK: - The open card edge to edge

extension SheetGeometry {
    /// The open card: from the screen's top edge (under the status bar) to the bottom, as wide as the sheet.
    var openCardSize: CGSize { CGSize(width: full.width, height: full.maxY) }
}

extension SheetFlight {
    /// How far the content stands below the card's top edge because of the lift to the screen top (`cardRect`).
    var contentLift: CGFloat { top * form }

    /// 0 while the card is flush with the screen's top edge, 1 once it has moved down by its own corner.
    func edgeShown(_ card: CGRect) -> CGFloat {
        min(max(card.minY, 0) / Theme.cornerSheet, 1)
    }

    /// **The card's corner**: the mini player's on the way, none while the open card is flush with the screen (the
    /// display's own corners round it, and a phone with square corners shows no rounding), the sheet's as soon as a
    /// finger or a close moves it down, like Apple Music.
    func cardCorner(_ card: CGRect) -> CGFloat {
        SheetMix.value(SheetGeometry.miniCorner, Theme.cornerSheet, form) * edgeShown(card)
    }
}
