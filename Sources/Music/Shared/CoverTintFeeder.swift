import CoreGraphics
import Foundation
import Observation
import SwiftUI
import SwiftlyMusicCore

/// **Feeds the core the pictures of the covers it asked for** (plan section 5).
///
/// A screen announces the address it loads for a cover together with the tile's `tintKey` (`expect`). When the
/// Player's `ImageCache` has fetched and decoded that picture, a 64 x 64 RGBA thumbnail goes to
/// `MusicSession.coverSeen`; the core computes the tint once per key and remembers it. Views read the result
/// through `tint(for:)`, which is observable: a caption turns from the neutral surface to the cover's tint the
/// moment the tint exists.
@MainActor
@Observable
final class CoverTintFeeder {
    static let shared = CoverTintFeeder()

    /// Side of the thumbnail the core averages (the tint maths works on a 64 x 64 box average).
    static let edge = 64

    /// One observed slot per tint key: a view that read a key is invalidated only when that key's tint arrives.
    @Observable @MainActor
    fileprivate final class Slot {
        var tint: CoverTint?
        init(_ tint: CoverTint?) { self.tint = tint }
    }

    /// The slots by tint key; filled once per key (the core is asked once, never again in a view body).
    @ObservationIgnored fileprivate var slots: [String: Slot] = [:]

    /// Picture address to tint key, for the pictures announced last (bounded: a long scroll does not grow it forever).
    @ObservationIgnored private var wanted = RecentlyUsed<URL, String>(capacity: 1024)
    @ObservationIgnored private var installed = false

    /// Hooks the picture memory; call once at launch.
    func install() {
        guard !installed else { return }
        installed = true
        ImageCache.shared.onDecoded = { [weak self] url, image in self?.decoded(url, image) }
    }

    /// The picture at `url` shows the cover whose tint is kept under `key`.
    func expect(_ url: URL?, key: String?) {
        guard let url, let key else { return }
        if wanted.value(for: url) != key { wanted.set(key, for: url) }
    }

    /// The tint of a cover: from this run, else what the core remembers from before. Asks the core once per key.
    func tint(for key: String?) -> CoverTint? {
        guard let key, AppCore.shared.session.settings.part.coverTint else { return nil }
        if let slot = slots[key] { return slot.tint }
        let slot = Slot(AppCore.shared.raw.tint(url: key))
        slots[key] = slot
        return slot.tint
    }

    private func decoded(_ url: URL, _ image: CGImage) {
        guard let key = wanted.peek(url), slots[key]?.tint == nil, let thumbnail = Self.thumbnail(of: image) else { return }
        guard let tint = AppCore.shared.session.coverSeen(url: key, decoded: thumbnail) else { return }
        if let slot = slots[key] { slot.tint = tint } else { slots[key] = Slot(tint) }
    }

    /// The picture scaled to `edge` x `edge` as 8-bit RGBA (covers are opaque, so premultiplied equals straight).
    static func thumbnail(of image: CGImage) -> CoverPixels.Decoded? {
        var bytes = Data(count: edge * edge * 4)
        let drawn = bytes.withUnsafeMutableBytes { raw -> Bool in
            guard
                let context = CGContext(
                    data: raw.baseAddress, width: edge, height: edge, bitsPerComponent: 8, bytesPerRow: edge * 4,
                    space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { return false }
            context.interpolationQuality = .high
            context.draw(image, in: CGRect(x: 0, y: 0, width: edge, height: edge))
            return true
        }
        return drawn ? CoverPixels.Decoded(rgba: bytes, width: edge, height: edge) : nil
    }
}

extension ImageUrls {
    /// The small picture a main page's top glow takes its colour from.
    var glowPicture: URL? { (px120 ?? px300).flatMap(URL.init(string:)) }
}

extension Color {
    /// A colour of the core's tint (sRGB bytes).
    init(rgb: Rgb) {
        self.init(.sRGB, red: Double(rgb.r) / 255, green: Double(rgb.g) / 255, blue: Double(rgb.b) / 255)
    }
}
