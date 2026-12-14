import SwiftUI
import UIKit

/// **Grain against banding** (draft 7, NOTES section 6).
///
/// A slow dark gradient passes through only a few of the 256 levels of an 8-bit channel, so it shows flat
/// bands (on OLED even more). The fix is a dither: a tile of seeded white noise at alpha 0-3/255 drawn on
/// top, exactly one tile pixel per device pixel. The mean lift is about one level, which cannot be seen, and
/// it breaks every band edge. Every tint gradient (sheet ground, album wash, mini player material) carries one.
///
/// The tile is generated once from a fixed seed, so the grain is the same on every launch and every device
/// and a screenshot test sees the same pixels.
enum GrainTile {
    /// Side of the tile in device pixels.
    nonisolated static let side = 128
    /// Highest alpha of a noise pixel, out of 255 (draft: 0-3).
    nonisolated static let peak = 3

    /// The tile as raw premultiplied RGBA bytes: white at a seeded random alpha, so red = green = blue = alpha.
    ///
    /// **No two neighbours (left, above) share a value**, so the noise itself never forms a flat run: with four
    /// independent levels, a run of nine equal pixels turns up by chance about once in a screen's gradient.
    nonisolated static func bytes() -> [UInt8] {
        var state: UInt32 = 0x9E37_79B9   // fixed seed
        func next() -> UInt32 {
            // xorshift32
            state ^= state << 13
            state ^= state >> 17
            state ^= state << 5
            return state
        }
        var levels = [UInt8](repeating: 0, count: side * side)
        for y in 0..<side {
            for x in 0..<side {
                // The levels the neighbours already use, one bit each (no set, no array: this runs on the main thread
                // at the first body).
                var taken: UInt8 = 0
                if x > 0 { taken |= 1 << levels[y * side + x - 1] }
                if y > 0 { taken |= 1 << levels[(y - 1) * side + x] }
                // The tile repeats: its right and bottom edge meet its left and top edge.
                if x == side - 1 { taken |= 1 << levels[y * side] }
                if y == side - 1 { taken |= 1 << levels[x] }
                // The n-th free level, counted upwards from 0 (the same pick as before).
                var pick = Int(next() % UInt32(peak + 1 - taken.nonzeroBitCount))
                var level: UInt8 = 0
                while taken & (1 << level) != 0 || pick > 0 {
                    if taken & (1 << level) == 0 { pick -= 1 }
                    level += 1
                }
                levels[y * side + x] = level
            }
        }
        var out = [UInt8](repeating: 0, count: side * side * 4)
        for i in 0..<(side * side) {
            out[i * 4] = levels[i]
            out[i * 4 + 1] = levels[i]
            out[i * 4 + 2] = levels[i]
            out[i * 4 + 3] = levels[i]
        }
        return out
    }

    /// The tile as an image whose `scale` makes one tile pixel one device pixel.
    @MainActor static func image(scale: CGFloat) -> Image {
        if let cached, cachedScale == scale { return cached }
        var data = bytes()
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        let context = CGContext(data: &data, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4,
                                space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        let image = Image(decorative: context.makeImage()!, scale: scale)
        cached = image
        cachedScale = scale
        return image
    }

    @MainActor private static var cached: Image?
    @MainActor private static var cachedScale: CGFloat = 0
}

/// The noise over whatever it is laid on. It never takes touches and is not read by VoiceOver.
struct GrainOverlay: View {
    @Environment(\.displayScale) private var scale

    var body: some View {
        Rectangle()
            .fill(ImagePaint(image: GrainTile.image(scale: scale), scale: 1))
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}
