import SwiftUI
import UIKit

/// **The Wiedergabe ground as one finished bitmap, made off the main thread.**
///
/// `SheetWash` (gradient, blurred cover, shade, grain) used to be rasterised by `.drawingGroup()` on the first
/// frame the sheet showed it, which is the first frame of the open spring: a 20-60 ms pass on the main thread.
/// `WashLayer` bakes the same layers with Core Graphics (at 16 bit, dithered down to 8: `WashBake.pixels`) in a
/// background task as soon as the song's tints and
/// picture are known (long before a tap) and then shows a plain `Image`. Until the bitmap is ready (or when the
/// song changes) it shows the live `SheetWash`, so there is never a hole.
struct WashLayer: View {
    let tints: SheetTints
    let wash: UIImage?
    let size: CGSize
    /// How far the open card reaches above the sheet's content top (the status bar): the cover keeps its place.
    var lift: CGFloat = 0
    var tag = ""
    @Environment(\.displayScale) private var scale
    @State private var baked: Baked?

    private struct Baked {
        let key: Key
        let image: UIImage
    }

    private struct Key: Equatable {
        let tints: SheetTints
        let wash: ObjectIdentifier?
        let size: CGSize
        let lift: CGFloat
        let scale: CGFloat
    }

    private var key: Key { Key(tints: tints, wash: wash.map(ObjectIdentifier.init), size: size, lift: lift, scale: scale) }

    var body: some View {
        Group {
            if let baked, baked.key == key, !SheetCut.on("bake") {
                Image(uiImage: baked.image)
                    .resizable()
                    .frame(width: size.width, height: size.height)
            } else {
                SheetWash(tints: tints, wash: wash, lift: lift)
                    .drawingGroup()
            }
        }
        .task(id: key) {
            guard !SheetCut.on("bake"), baked?.key != key else { return }
            let started = CACurrentMediaTime()
            SheetProbe.mark("wash bake start id=\(tag) wash=\(wash.map { String(UInt(bitPattern: ObjectIdentifier($0).hashValue), radix: 16) } ?? "nil") tints=\(tints.mini.red) size=\(size) scale=\(scale)")
            let made = await WashBake.make(tints: tints, wash: wash, size: size, lift: lift, scale: scale)
            guard !Task.isCancelled, let image = made.image else { return }
            baked = Baked(key: key, image: image)
            SheetProbe.mark(String(format: "wash baked in %.0f ms", (CACurrentMediaTime() - started) * 1000))
        }
    }
}

private struct BakeResult: @unchecked Sendable {
    let image: UIImage?
}

enum WashBake {
    private static let washOpacity: CGFloat = 0.45   // token-lint: allow same value as SheetWash (draft 7), no token yet
    private static let washX: CGFloat = -200         // token-lint: allow same place as SheetWash (draft 7), no token yet
    private static let washY: CGFloat = 200          // token-lint: allow same place as SheetWash (draft 7), no token yet

    fileprivate static func make(tints: SheetTints, wash: UIImage?, size: CGSize, lift: CGFloat, scale: CGFloat) async -> BakeResult {
        let box = BakeResult(image: wash)
        return await Task.detached(priority: .utility) {
            BakeResult(image: render(tints: tints, wash: box.image, size: size, lift: lift, scale: scale))
        }.value
    }

    /// The finished ground: `pixels` wrapped for the screen.
    nonisolated private static func render(tints: SheetTints, wash: UIImage?, size: CGSize, lift: CGFloat, scale: CGFloat) -> UIImage? {
        pixels(tints: tints, wash: wash, size: size, lift: lift, scale: scale).map { UIImage(cgImage: $0, scale: scale, orientation: .up) }
    }

    /// **No banding for any cover**.
    ///
    /// The layers are drawn at 16 bit per channel, where a dark gradient has 257 steps for every step of the screen's
    /// 8 bit, and only then brought down to 8 bit with a triangular dither of +-1 step (two noise values summed): every
    /// pixel rounds up or down by chance in the ratio of its true value, so a band edge becomes an even grain the eye
    /// averages into the exact tone. Plain rounding (or an 8 bit render with grain on top) keeps the edges where
    /// several hundred pixels round to one value. The noise is a hash of the pixel's place, so the same input gives
    /// the same pixels on every launch.
    nonisolated static func pixels(tints: SheetTints, wash: UIImage?, size: CGSize, lift: CGFloat, scale: CGFloat) -> CGImage? {
        let width = max(Int((size.width * scale).rounded()), 1)
        let height = max(Int((size.height * scale).rounded()), 1)
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        let deep16 = CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder16Little.rawValue
        guard let cg = CGContext(data: nil, width: width, height: height, bitsPerComponent: 16, bytesPerRow: 0,
                                 space: space, bitmapInfo: deep16) else { return nil }
        // Points, top left origin, like UIKit.
        cg.translateBy(x: 0, y: CGFloat(height))
        cg.scaleBy(x: scale, y: -scale)
        cg.interpolationQuality = .high
        func gradient(_ stops: [(SheetRGB, CGFloat, CGFloat)]) -> CGGradient {
            let comps = stops.flatMap { [CGFloat($0.0.red), CGFloat($0.0.green), CGFloat($0.0.blue), $0.2] }
            return CGGradient(colorSpace: space, colorComponents: comps, locations: stops.map { $0.1 }, count: stops.count)!
        }
        let top = CGPoint(x: 0, y: 0), bottom = CGPoint(x: 0, y: size.height)
        // 1. the vertical tone gradient
        cg.drawLinearGradient(gradient([(tints.top, 0, 1), (tints.deep, 1, 1)]), start: top, end: bottom,
                              options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
        // 2. the blurred cover at 45 %, laid out like the draft's 793 pt square at (-200, 200)
        if let picture = wash?.cgImage {
            let extra = (CoverWash.padded - CoverWash.picture) / 2
            let rect = CGRect(x: washX - extra, y: lift + washY - extra, width: CoverWash.padded, height: CoverWash.padded)
            cg.saveGState()
            // CGContext.draw puts the image's first row at the rect's bottom: flip it back around the rect.
            cg.translateBy(x: 0, y: rect.maxY + rect.minY)
            cg.scaleBy(x: 1, y: -1)
            cg.setAlpha(washOpacity)
            cg.draw(picture, in: rect)
            cg.restoreGState()
        }
        // 3. the shade that keeps the controls readable
        let shade = gradient([(tints.deep, 0, 0), (tints.deep, 0.45, 0.2), (tints.deep, 0.75, 0.8), (tints.deep, 1, 1)])
        cg.drawLinearGradient(shade, start: top, end: bottom, options: [.drawsAfterEndLocation])
        // 4. down to 8 bit with the dither
        guard let source = cg.data else { return nil }
        let stride16 = cg.bytesPerRow / 2
        let wide = source.bindMemory(to: UInt16.self, capacity: stride16 * height)
        var out = [UInt8](repeating: 255, count: width * height * 4)
        out.withUnsafeMutableBufferPointer { dst in
            for y in 0..<height {
                let row = wide + y * stride16
                let outRow = y * width * 4
                for x in 0..<width {
                    // Two 8 bit noise values from one hash of the place; their difference is triangular in -255...255,
                    // that is +-1 step in 8.8 fixed point. All three channels share it, so the grain has no colour.
                    var h = UInt32(truncatingIfNeeded: y &* 7919 &+ x) &* 0x9E37_79B1
                    h ^= h >> 15; h &*= 0x2C1B_3C6D; h ^= h >> 12; h &*= 0x297A_2D39; h ^= h >> 15
                    let noise = Int(h & 0xFF) - Int((h >> 8) & 0xFF)
                    for c in 0..<3 {
                        // 16 bit to 8.8 fixed point: v * 255 / 65535 * 256 = v * 255 / 256 (+ 0.5 step for rounding).
                        let fixed = (Int(row[x * 4 + c]) * 255) >> 8
                        let value = (fixed + noise + 128) >> 8
                        dst[outRow + x * 4 + c] = UInt8(clamping: value)
                    }
                }
            }
        }
        guard let provider = CGDataProvider(data: Data(out) as CFData) else { return nil }
        return CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4,
                       space: space, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                       provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }
}
