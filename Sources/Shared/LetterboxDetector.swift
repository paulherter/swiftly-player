import CoreGraphics
import Foundation

/// **Burnt-in black bars of a title**, read once from a few still frames of the running film (never per frame).
///
/// A film mastered at 2.39:1 inside a 16:9 file carries black rows at the top and the bottom of every picture.
/// A row counts as bar when it is black in *every* sampled frame (a dark scene alone never makes a bar).
/// Amounts are shares of the picture height, 0...1.
struct LetterboxBars: Equatable, Sendable {
    var top: CGFloat
    var bottom: CGFloat

    static let none = LetterboxBars(top: 0, bottom: 0)

    /// Fewer than this share of the height on both sides is no bar worth cutting.
    static let smallest: CGFloat = 0.02
    /// A bar never takes more than this share of one side (a black frame must not zoom the film away).
    static let largest: CGFloat = 0.35

    var found: Bool { top >= Self.smallest || bottom >= Self.smallest }

    /// The share of the height left once the bars are cut.
    var content: CGFloat { max(0.3, 1 - top - bottom) }
}

enum LetterboxDetector {
    /// A row is black while its brightest pixel stays under this level (0...255). Compression noise and
    /// limited-range black (16) stay under it; the dimmest real picture rows do not.
    static let blackLevel: UInt8 = 28
    /// At least this many frames must agree before anything is cut.
    static let framesNeeded = 2

    /// The bars all `frames` have in common. `.none` with fewer than `framesNeeded` readable frames.
    static func bars(in frames: [CGImage]) -> LetterboxBars {
        let all = frames.compactMap(rows)
        guard all.count >= framesNeeded else { return .none }
        var top = CGFloat.greatestFiniteMagnitude, bottom = CGFloat.greatestFiniteMagnitude
        for rows in all {
            let n = CGFloat(rows.count)
            top = min(top, CGFloat(rows.prefix { $0 <= blackLevel }.count) / n)
            bottom = min(bottom, CGFloat(rows.reversed().prefix { $0 <= blackLevel }.count) / n)
        }
        func clean(_ value: CGFloat) -> CGFloat { value >= LetterboxBars.smallest ? min(value, LetterboxBars.largest) : 0 }
        let found = LetterboxBars(top: clean(top), bottom: clean(bottom))
        return found.found ? found : .none
    }

    /// The brightest value of every pixel row, top to bottom; `nil` when the image cannot be read.
    static func rows(of image: CGImage) -> [UInt8]? {
        let width = image.width, height = image.height
        guard width >= 8, height >= 8 else { return nil }
        var pixels = [UInt8](repeating: 0, count: width * height)
        let drawn = pixels.withUnsafeMutableBytes { buffer -> Bool in
            guard let context = CGContext(
                data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width,
                space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
            else { return false }
            context.interpolationQuality = .none
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        guard drawn else { return nil }
        return (0..<height).map { y in
            // Skip the outer 2 % of every row: a rounded or soft frame edge is no picture.
            let edge = width / 50
            return pixels[(y * width + edge)..<(y * width + width - edge)].max() ?? 0
        }
    }

    /// The scale (>= 1) and the vertical shift that put the picture without its bars as large as the frame lets it:
    /// the real picture fits the frame, nothing is cut away from its sides, nothing is distorted.
    /// - Parameters:
    ///   - video: the picture size with the bars.
    ///   - frame: where the whole picture is shown now (``video`` fitted into it, centred).
    static func zoom(video: CGSize, in frame: CGSize, bars: LetterboxBars) -> (scale: CGFloat, shift: CGFloat) {
        guard bars.found, video.width > 1, video.height > 1, frame.width > 1, frame.height > 1 else { return (1, 0) }
        let fit = min(frame.width / video.width, frame.height / video.height)
        let contentHeight = video.height * bars.content * fit
        let contentWidth = video.width * fit
        let scale = max(1, min(frame.height / contentHeight, frame.width / contentWidth))
        // The picture's centre lies below the file's centre by half the difference of the bars.
        let shift = -((bars.top - bars.bottom) / 2) * video.height * fit * scale
        return (scale, shift)
    }
}
