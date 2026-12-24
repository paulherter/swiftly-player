import Foundation
import JellyfinKit

#if canImport(SwiftlyCore)
import SwiftlyCore

/// Holds a page's core object, made **once** on first use. `State(initialValue:)` would build it (a core call on the
/// main thread) on every re-init of the page struct and throw all but the first away.
@MainActor
final class PageCoreHolder<Core: AnyObject> {
    private var made = false
    private var value: Core?

    func core(_ make: () -> Core?) -> Core? {
        if !made {
            made = true
            value = make()
        }
        return value
    }
}

/// **The series page's data owner: the core's `SeriesVm`.**
///
/// Like `DetailCore` for the movie page: the screens draw what the model's parts say (seasons, episode rows, the
/// head with the main button, cast/extras/similar/watchers) and send intents back; which episode is next, what the
/// button says, which versions exist and what a toggle writes is decided in the core. What stays here is what only
/// the platform can do: the `Item`s the player, the tile menu and the download sheet are handed (decoded from the
/// core's own JSON), the options the core cannot know, and the effects it queues for the host.
@MainActor
@Observable
final class SeriesCore {
    let model: SwiftlyCore.SeriesModel
    /// The list entry the page was opened with.
    @ObservationIgnored let listItem: Item

    @ObservationIgnored private var seriesCache: (key: UInt64, item: Item)?
    @ObservationIgnored private var episodeCache: (key: UInt64, items: [String: Item])?

    /// `nil` when the core cannot serve this session (no account).
    init?(app: AppModel, item: Item, startSeasonID: String?, startSeasonNumber: Int?) {
        guard
            let model = try? app.core.series(
                session: app.session, tile: SwiftlyCore.Tile(standIn: item),
                spec: SwiftlyCore.SeriesSpec(
                    startSeasonId: startSeasonID, startSeasonNumber: startSeasonNumber.map(Int64.init)))
        else { return nil }
        self.model = model
        self.listItem = item
        send(options: app)
        send(downloads: app)
    }

    // MARK: Items

    /// The series as the tile menu and the download sheet take it: the core's fresh copy, else the list entry.
    var item: Item {
        let key = model.button.version
        if let seriesCache, seriesCache.key == key { return seriesCache.item }
        let fresh = decode(model.itemJSON()) ?? listItem
        seriesCache = (key, fresh)
        return fresh
    }

    /// An episode (or season) the page knows, as the player takes it.
    func item(_ id: String) -> Item? { decode(model.itemJSON(id)) }

    /// One row of the open season as an `Item`, decoded on first ask and kept until the list changes. A lazy row
    /// decodes only itself, so a season switch no longer decodes every episode in the push frame.
    func episodeItem(_ id: String) -> Item? {
        let key = model.episodes.version
        if episodeCache?.key != key { episodeCache = (key, [:]) }
        if let one = episodeCache?.items[id] { return one }
        guard let one = item(id) else { return nil }
        episodeCache?.items[id] = one
        return one
    }

    /// All rows of the open season as `Item`s (download selection, macOS/tvOS lists), decoded once per list change.
    func episodeItems() -> [String: Item] {
        for row in model.episodes.rows { _ = episodeItem(row.id) }
        return episodeCache?.items ?? [:]
    }

    /// The next episode (the one the main button plays), if the core has found it.
    /// Decoded once per change of the button part: the page body reads it for the sheet title and the start.
    var next: Item? {
        let button = model.button
        guard let id = button.nextEpisode else { return nil }
        let key = button.version &+ (model.episodes.version << 20)
        if let nextCache, nextCache.key == key, nextCache.id == id { return nextCache.item }
        let one = item(id)
        nextCache = (key, id, one)
        return one
    }
    @ObservationIgnored private var nextCache: (key: UInt64, id: String, item: Item?)?

    /// The plan of the next episode, if the core holds one; saves the request on press.
    func plan(app: AppModel, for id: String) -> PlaybackPlan? {
        guard id == model.button.nextEpisode else { return nil }
        return PlaybackPlan.core(model.planAnswer(), itemID: id, app: app)
    }

    private func decode(_ json: String?) -> Item? {
        json.flatMap { try? JSONDecoder().decode(Item.self, from: Data($0.utf8)) }
    }

    // MARK: Host knowledge

    /// What the core cannot know: settings, rights, devices in reach. Sent again whenever one changes.
    func send(options app: AppModel) {
        model.setOptions(
            SwiftlyCore.SeriesOptions(
                downloadButton: app.downloadButtonShow, canOpenWeb: DetailCore.canOpenWeb,
                maxBitrate: Int64(app.profileBitrate), together: SharedModel.shared.mayCreate,
                playOn: DetailCore.playOnDevices(app), watchersShown: app.watchersShown))
    }

    /// The episodes of this series on the device: without a server the main button names and plays one of them. Sent again
    /// whenever the list changes.
    func send(downloads app: AppModel) {
        let own = app.downloads.entries.filter { $0.seriesIdentifier == listItem.id }
        model.setDownloads(CoreDownloadOrder.listJSON(own) ?? "[]")
    }

    /// Loads, then keeps the parts current until the calling task is cancelled.
    func run(app: AppModel) async {
        send(options: app)
        model.load()
        await model.observe()
    }
}

extension SwiftlyCore.SeasonRow: @retroactive Identifiable {}

#if !os(tvOS)
extension RustEpisodeLook {
    /// One episode row as the core words it.
    init(row: SwiftlyCore.EpisodeRow) {
        self.init(
            title: "\(row.number.map { "\($0). " } ?? "")\(row.title)",
            secondaryLine: row.remaining ?? row.runtime ?? "",
            image: row.image.flatMap { URL(string: $0.address) },
            progress: row.progress.map { Double($0) }, watched: row.watched,
            blur: row.imageBlurHash, missing: row.missing,
            overview: row.overview, rating: row.rating)
    }
}
#endif
#endif
