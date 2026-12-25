import CoreGraphics
import ImageIO
import JellyfinKit
import SwiftUI
import struct SwiftlyCore.PlayerPreview

/// **The preview image above the bar when scrubbing**, cut out of Jellyfin's
/// trickplay sheets.
///
/// Which tile belongs to which position is computed by ``Trickplay`` in the
/// package. Only fetching, decoding and the cache live here: a sheet carries a
/// hundred images, and someone scrubbing mostly stays on one or two sheets. A
/// sheet is therefore fetched exactly once.
@MainActor @Observable
final class TrickplayImages {
    /// `nil`: the server has none, or it is not known yet. Then the bar shows only
    /// the time.
    private(set) var detail: Trickplay?
    private var title: String?
    private var source: String?

    @ObservationIgnored private var shelf = TrickplayShelf()
    @ObservationIgnored private var onTheGo: Set<Int> = []
    /// The sheets as they came, so one that had to go from the shelf is not fetched again. Small next to the decoded ones.
    @ObservationIgnored private let fetched = {
        let cache = NSCache<NSNumber, NSData>()
        cache.totalCostLimit = 24 * 1024 * 1024
        return cache
    }()
    /// Counts arriving sheets so the view redraws.
    private(set) var state = 0

    /// Check once for a new title whether trickplay exists.
    func load(model: AppModel, item: Item, plan: PlaybackPlan) async {
        guard title != item.id else { return }
        title = item.id
        source = plan.mediaSourceID
        detail = nil
        shelf = TrickplayShelf()
        fetched.removeAllObjects()
        onTheGo = []
        let found = await model.trickplay(for: item.id, source: plan.mediaSourceID)
        // If the next title came in the meantime, this no longer belongs here.
        guard title == item.id else { return }
        detail = found
        AppLog.writeOut("[Trickplay] \(item.id): "
            + (found.map { "\($0.width)px, \($0.count) Bilder, alle \($0.interval) ms" } ?? "keins"))
    }

    /// The image for the position; while its sheet is still on the way the picture shown last (or `nil` if none was shown yet). If
    /// it is missing, it is requested.
    /// With `core` (the core plays the title) the tile is the core's; without, ``Trickplay`` computes it.
    func image(at seconds: Double, model: AppModel, core: PlayerPreview??) -> CGImage? {
        _ = state
        guard let detail, let title else { return nil }
        let tile: TrickplayShelf.Tile
        if let core {
            guard let found = core else { return nil }
            tile = .init(sheet: Int(found.sheet), x: Int(found.x), y: Int(found.y),
                         width: Int(found.width), height: Int(found.height))
        } else {
            guard let found = detail.tile(seconds: seconds) else { return nil }
            tile = .init(sheet: found.sheet, x: found.x, y: found.y, width: found.width, height: found.height)
        }
        let found = shelf.picture(for: tile)
        if found.missing { demand(tile.sheet, detail: detail, title: title, model: model) }
        return found.image
    }

    private func demand(_ number: Int, detail: Trickplay, title: String, model: AppModel) {
        guard !onTheGo.contains(number) else { return }
        onTheGo.insert(number)
        let source = source
        Task {
            let kept = fetched.object(forKey: NSNumber(value: number)).map { $0 as Data }
            let data = if let kept { kept } else {
                await model.trickplaySheet(title, source: source, width: detail.width, sheet: number)
            }
            let image = await Task.detached(priority: .userInitiated) {
                Self.decrypt(data)
            }.value?.image
            guard self.title == title else { return }
            onTheGo.remove(number)
            guard let image else { return }
            if kept == nil, let data { fetched.setObject(data as NSData, forKey: NSNumber(value: number), cost: data.count) }
            shelf.put(image, as: number)
            state += 1
        }
    }

    /// Off the main thread: a sheet is 3200x1800 pixels.
    nonisolated private static func decrypt(_ data: Data?) -> SheetBox? {
        guard let data, let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(
                  source, 0, [kCGImageSourceShouldCacheImmediately: true] as CFDictionary)
        else { return nil }
        return SheetBox(image: image)
    }
}

/// **The decoded sheets and the picture shown last.** Once a picture was shown there is always one: while the sheet of the
/// new position is on the way, the last picture stays, also when its own sheet has to go.
struct TrickplayShelf {
    /// A sheet of 10x10 tiles at 320x180 is 3200x1800 pixels, about 23 MB once decoded (the file is far smaller); six of
    /// them were 138 MB for the length of a film. Someone scrubbing stays on one or two.
    static let atMost = 3
    /// The cut of one picture: the sheet and the section within it, in pixels.
    struct Tile: Equatable { let sheet, x, y, width, height: Int }
    private(set) var sheets: [Int: CGImage] = [:]
    /// The sheet of the position asked for last: it never makes room for another one.
    private var wanted: Int?
    /// `source`: the sheet the picture is cut from (`nil` once that sheet is gone and the picture stands on its own).
    private var last: (tile: Tile, source: CGImage?, image: CGImage)?

    /// The picture for the tile, or the last one and `missing` while its sheet is not here.
    mutating func picture(for tile: Tile) -> (image: CGImage?, missing: Bool) {
        wanted = tile.sheet
        guard let sheet = sheets[tile.sheet] else { return (last?.image, true) }
        // The same tile on the next touch event: reuse the crop instead of cutting a new CGImage.
        if let last, last.tile == tile, last.source === sheet { return (last.image, false) }
        guard let cut = sheet.cropping(to: CGRect(x: tile.x, y: tile.y, width: tile.width, height: tile.height))
        else { return (last?.image, false) }
        last = (tile, sheet, cut)
        return (cut, false)
    }

    /// Takes in a sheet. When there are too many, the one furthest from the wanted position goes: sheets arrive in any
    /// order, and going by age threw out the very sheet on screen when older requests came in after it.
    mutating func put(_ image: CGImage, as number: Int) {
        sheets[number] = image
        guard sheets.count > Self.atMost else { return }
        let here = wanted ?? number
        guard let far = sheets.keys.max(by: { abs($0 - here) < abs($1 - here) }) else { return }
        if let shown = last, shown.source === sheets[far] {
            // A crop holds on to its whole sheet; its own copy lets the 23 MB go.
            last = (shown.tile, nil, Self.copy(shown.image) ?? shown.image)
        }
        sheets[far] = nil
    }

    private static func copy(_ image: CGImage) -> CGImage? {
        let context = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
                                space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        context?.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return context?.makeImage()
    }
}

/// `CGImage` is immutable, just not declared `Sendable`.
private struct SheetBox: @unchecked Sendable { let image: CGImage }
