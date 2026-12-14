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

    /// Decoded sheets, by number. A sheet of 10x10 tiles at 320x180 is 3200x1800 pixels,
    /// 3200 * 1800 * 4 = about 23 MB once decoded (the file is far smaller); six of them
    /// were 138 MB for the length of a film. Someone scrubbing stays on one or two.
    @ObservationIgnored private var leaves: [Int: CGImage] = [:]
    @ObservationIgnored private var railsEpisode: [Int] = []
    @ObservationIgnored private var onTheGo: Set<Int> = []
    private static let atMost = 3
    /// Counts arriving sheets so the view redraws.
    private(set) var state = 0

    /// Check once for a new title whether trickplay exists.
    func load(model: AppModel, item: Item, plan: PlaybackPlan) async {
        guard title != item.id else { return }
        title = item.id
        source = plan.mediaSourceID
        detail = nil
        leaves = [:]
        lastCrop = nil
        railsEpisode = []
        onTheGo = []
        let found = await model.trickplay(for: item.id, source: plan.mediaSourceID)
        // If the next title came in the meantime, this no longer belongs here.
        guard title == item.id else { return }
        detail = found
        AppLog.writeOut("[Trickplay] \(item.id): "
            + (found.map { "\($0.width)px, \($0.count) Bilder, alle \($0.interval) ms" } ?? "keins"))
    }

    /// The image for the position, or `nil` while its sheet is still on the way. If
    /// it is missing, it is requested.
    /// With `core` (the core plays the title) the tile is the core's; without, ``Trickplay`` computes it.
    func image(at seconds: Double, model: AppModel, core: PlayerPreview??) -> CGImage? {
        _ = state
        guard let detail, let title else { return nil }
        let tile: (sheet: Int, x: Int, y: Int, width: Int, height: Int)
        if let core {
            guard let found = core else { return nil }
            tile = (Int(found.sheet), Int(found.x), Int(found.y), Int(found.width), Int(found.height))
        } else {
            guard let found = detail.tile(seconds: seconds) else { return nil }
            tile = (found.sheet, found.x, found.y, found.width, found.height)
        }
        guard let sheet = leaves[tile.sheet] else {
            demand(tile.sheet, detail: detail, title: title, model: model)
            return nil
        }
        // The same tile on the next touch event: reuse the crop instead of cutting a new CGImage.
        if let last = lastCrop, last.sheet == tile.sheet, last.x == tile.x, last.y == tile.y,
           last.width == tile.width, last.height == tile.height, last.source === sheet as AnyObject {
            return last.image
        }
        let cut = sheet.cropping(to: CGRect(x: tile.x, y: tile.y,
                                            width: tile.width, height: tile.height))
        lastCrop = cut.map { (tile.sheet, tile.x, tile.y, tile.width, tile.height, sheet as AnyObject, $0) }
        return cut
    }

    @ObservationIgnored private var lastCrop: (sheet: Int, x: Int, y: Int, width: Int, height: Int,
                                               source: AnyObject, image: CGImage)?

    private func demand(_ number: Int, detail: Trickplay, title: String, model: AppModel) {
        guard !onTheGo.contains(number) else { return }
        onTheGo.insert(number)
        let source = source
        Task {
            let data = await model.trickplaySheet(title, source: source,
                                                   width: detail.width, sheet: number)
            let image = await Task.detached(priority: .userInitiated) {
                Self.decrypt(data)
            }.value?.image
            guard self.title == title else { return }
            onTheGo.remove(number)
            guard let image else { return }
            leaves[number] = image
            railsEpisode.append(number)
            if railsEpisode.count > Self.atMost {
                leaves[railsEpisode.removeFirst()] = nil
                lastCrop = nil
            }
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

/// `CGImage` is immutable, just not declared `Sendable`.
private struct SheetBox: @unchecked Sendable { let image: CGImage }
