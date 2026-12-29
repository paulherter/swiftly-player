import JellyfinKit
import Observation
import os
import SwiftUI
import SwiftlyDesign

/// **Watch state as an entry of an action panel**, the same building block as
/// the tile menu, for the detail page's More panel.
///
/// Movie and series pages on Mac and TV had "Watched" as their own extra entry,
/// copied twice and already labeled differently. Now it lives once here, next to
/// the menu that answers the same question on every tile, and uses its wording.
///
/// **One entry that toggles**, not the two of the tile menu: the page knows its
/// state (`watched`) and toggles at once; the state is the answer.
/// If the server says no, it rolls back and reports the reason.
///
/// This part of the file also belongs to the Mac target; the menu itself lives
/// there in `Sources/macOS/TileMenuMac.swift` (right-click instead of long
/// press) and is therefore excluded below.
extension TitleAction {
    @MainActor
    static func watchState(_ item: Item, model: AppModel,
                         watched: Binding<Bool>,
                         report: @escaping (String) -> Void) -> TitleAction {
        TitleAction(symbol: watched.wrappedValue ? "checkmark.circle.fill" : "checkmark.circle",
                      text: watched.wrappedValue ? "Als ungesehen markieren" : "Als gesehen markieren") {
            watched.wrappedValue.toggle()
            Task {
                if let reason = await model.setWatched(item, an: watched.wrappedValue) {
                    watched.wrappedValue.toggle()
                    report(reason)
                }
            }
        }
    }
}

#if !os(macOS)
/// **What a tile menu asks of the app**: play, the load sheet, a message.
///
/// The menu hangs on tiles on Home, Library, Search and others; not every one of
/// those pages has its own player or load sheet. The request therefore goes to a
/// holder for the whole app, and `MainView` carries it out, as with
/// ``SharedModel/wunsch``.
@MainActor
@Observable
final class TileRequest {
    static let shared = TileRequest()

    /// What should be loaded, with title and images for the load sheet.
    struct LoadJob {
        let entries: DownloadItem
        let title: String
        let images: [String: URL]
        var audioStreams: [MediaStream] = []
    }

    /// What should be removed from this device, with the question's title as it stood when it was asked.
    struct Removal {
        let ids: [String]
        let title: String
    }

    var play: PlayRequest?
    var load: LoadJob?
    var loadSheetOpen = false
    var removal: Removal?
    var removeSheetOpen = false
    var message: String?
}

/// **Long press on a tile: the same menu everywhere.**
///
/// Only "Continue Watching" used to have one (watched/unwatched), the other
/// tiles none. Now every movie, series and episode tile has the same list, with a
/// preview (image, title, year and runtime): play or resume, from the start,
/// watched/unwatched, download, watch together, and for "Continue Watching" removal from the row.
///
/// The actions themselves are the existing ones: `PlayRequest.start`,
/// `AppModel.setWatched`, `LoadFlow`, `SharedModel.createFor`.
struct TileMenu: ViewModifier {
    let item: Item
    let model: AppModel
    /// The tile is in "Continue Watching": then there is "Go to overview" (a tap
    /// there starts right away) and "Remove from Continue Watching".
    var continueWatching = false
    /// After a change to the watch state, so the page catches up.
    var afterwards: (() async -> Void)?
    /// The tile is horizontal (16:9, "Continue Watching") instead of portrait.
    var landscape = false
    /// **In the player: watch state only.** Without "Play" and "Watch together": the
    /// row itself already starts the episode, and both would have to replace the
    /// running player. Without "Download": the load sheet would open under the
    /// player. The same rule on the Mac (`Sources/macOS/TileMenuMac.swift`).
    var inPlayer = false
    /// **The address of the picture the tile itself shows**, when the caller knows it (Home rows do: it comes from the
    /// core or from the Swift rule, see ``AppModel/homeTileImageURL(_:landscape:look:)``). The preview then draws exactly that
    /// image, which the cache already holds. `nil`: the preview works it out (``TitlePreviewPane``).
    var image: URL? = nil
    /// "Remove from Continue Watching": the page owns the row and removes at once (`HomeModel.takeOutOfContinue`: it takes the
    /// title out, sends the request and rolls back). `nil`: the menu has no such entry.
    var onRemove: ((Item) -> Void)? = nil

    /// Movies, series and episodes. Collections, people and folders have nothing to
    /// play or tick off.
    static func carries(_ item: Item) -> Bool {
        ["Movie", "Series", "Episode"].contains(item.type ?? "")
    }

    func body(content: Content) -> some View {
        #if os(tvOS)
        // **No preview on TV**: the focused tile already stands large, and tvOS lifts it
        // itself on long press.
        if Self.carries(item) {
            // `.equatable()`: see `TileMenuEntries`.
            content.swiftlyContextMenu { TileMenu.TileMenuEntries(menu: self).equatable() }
                // If the tile holds focus, `TileStyle` fetches the series' state ahead of time;
                // see `SeriesCache.nextPreload`.
                .environment(\.tilePreload, { [item, model] in
                    // A film's page loads ahead of the click, so it opens complete (`DetailWarm`).
                    if item.type == "Movie" { DetailWarm.prepare(item, app: model) }
                    await SeriesCache.shared.nextPreload(toward: item, with: model)
                })
        } else {
            content
        }
        #else
        if Self.carries(item) {
            content
                // The shape in which the system lifts and returns the tile, the same corner as
                // the image so mask and image stay one.
                .contentShape(.contextMenuPreview,
                              RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous))
                .swiftlyContextMenu {
                TileMenu.TileMenuEntries(menu: self)
            } preview: {
                TitlePreviewPane(item: item, model: model, landscape: landscape, image: image)
            }
        } else {
            content
        }
        #endif
    }

    private var isSeries: Bool { item.type == "Series" }

    /// A film or episode in progress: "Fortsetzen" with "Von vorn" below it, else only "Abspielen".
    var offersFromStart: Bool { !inPlayer && !isSeries && item.resumeFrom != nil }

    /// The menu's rows as their own view: `contextMenu`'s closure runs in every tile's body pass, so what the rows
    /// read (`model.downloads`, `PlayOutputs`, `SharedModel`) tied every tile to those observables. In this struct
    /// the reads happen in ITS body, which SwiftUI runs only when the menu is built.
    ///
    /// **Equal while what it shows is equal.** The menu carries closures, so SwiftUI counted it changed on every redraw
    /// of the row around it; the row redraws on the 5 s takeover poll, and an open system menu was rebuilt twice every
    /// 5 s and flickered (measured in the simulator: two builds every
    /// 5 s with the menu open). Now it is rebuilt only when a row of it would read differently.
    struct TileMenuEntries: View, Equatable { // lint-components: allow (observation boundary: draws the menu's own rows, no look of its own)
        let menu: TileMenu
        var body: some View {
            #if os(tvOS) && DEBUG
            let _ = TileMenuLog.log.notice("tile-menu build \(menu.item.id, privacy: .public)")
            #endif
            menu.entries
        }

        nonisolated static func == (a: Self, b: Self) -> Bool {
            MainActor.assumeIsolated {
                a.menu.item.id == b.menu.item.id
                    && a.menu.item.userData?.played == b.menu.item.userData?.played
                    && a.menu.item.userData?.isFavorite == b.menu.item.userData?.isFavorite
                    && a.menu.item.resumeFrom == b.menu.item.resumeFrom
                    && a.menu.continueWatching == b.menu.continueWatching
                    && a.menu.inPlayer == b.menu.inPlayer
                    && (a.menu.onRemove == nil) == (b.menu.onRemove == nil)
            }
        }
    }

    @ViewBuilder
    fileprivate var entries: some View {
        if !inPlayer {
            Button { play() } label: {
                if offersFromStart {
                    Label("Fortsetzen", icon: "play.fill")
                } else {
                    Label("Abspielen", icon: "play.fill")
                }
            }
            if offersFromStart {
                Button { play(since: 0) } label: { Label("Von vorn", icon: "gobackward") }
            }
        }
        if continueWatching {
            TitleLink(item) {
                Label("Zur Übersicht", icon: "info.circle")
            }
        }
        // **Only the entry that has an effect**, except for series (partly watched) and
        // started titles: an episode that was only skipped through counts as started,
        // and "unwatched" takes it out of "Continue Watching". An entry without effect
        // would be noise, a missing way out a bug.
        let isWatched = item.userData?.played ?? false
        let begun = item.resumeFrom != nil
        if isSeries || !isWatched {
            Button { watched(true) } label: {
                Label("Als gesehen markieren", icon: "checkmark.circle")
            }
        }
        if isSeries || isWatched || begun {
            Button { watched(false) } label: {
                Label("Als ungesehen markieren", icon: "eye.slash")
            }
        }
        // The watchlist from the tile, as on the page's button row: "Merken", or "Gemerkt" with its tick to take it off.
        if !inPlayer, item.type != "Episode" {
            let onList = item.userData?.isFavorite ?? false
            Button { watchlist(!onList) } label: {
                Label(onList ? "Gemerkt" : "Merken", icon: onList ? "bookmark.fill" : "bookmark")
            }
        }
        // The TV downloads nothing; there are no downloads there.
        #if !os(tvOS)
        if !isSeries, !inPlayer, model.downloadButtonShow, !onDevice {
            Button { load() } label: {
                Label("Laden", icon: "arrow.down.circle")
            }
        }
        #endif
        // "Abspielen auf …": the TVs in reach, only for something that can start right away.
        if !isSeries, !inPlayer {
            let targets = PlayOutputs.shared.targets.compactMap(PlayOutput.init(session:))
            if !targets.isEmpty {
                // The system's own submenu: these rows live inside the long-press menu, which is the system's; our hosted
                // popup cannot open from inside it, so the entry opened nothing.
                SwiftlyPopupMenu(system: true) {
                    ForEach(targets, id: \.deviceID) { target in
                        Button {
                            let item = item, model = model
                            Task { await PlayOutputs.shared.play(item, to: target, model: model) }
                        } label: {
                            Label { Text(verbatim: target.name) } icon: { Image(icon: "tv") }
                        }
                    }
                } label: {
                    Label("Abspielen auf …", icon: "tv")
                }
            }
        }
        if !isSeries, !inPlayer, SharedModel.shared.mayCreate {
            Button { SharedModel.shared.createFor = item } label: {
                Label("Gemeinsam schauen", icon: "person.2")
            }
        }
        // The page owns the row and removes through the shared model (`HomeModel.takeOutOfContinue`); no handler, no entry.
        if continueWatching, let onRemove {
            Button { onRemove(item) } label: {
                Label("Aus Weiterschauen entfernen", icon: "minus.circle")
            }
        }
        #if !os(tvOS)
        if !isSeries, !inPlayer, onDevice { Self.removeDownload([item.id], model.downloads) }
        #endif
    }

    #if !os(tvOS)
    /// The title is in the downloads, finished or not. From the list, not `entries(for:)`: that one also reads the running
    /// progress and would rebuild an open menu with every report.
    private var onDevice: Bool { model.downloads.entries.contains { $0.id == item.id } }

    /// "Download entfernen", also the one entry of a row on the downloads page. It asks first (``TileRequest/askRemove(_:in:)``).
    static func removeDownload(_ ids: [String], _ management: DownloadManager) -> some View {
        Button(role: .destructive) { TileRequest.shared.askRemove(ids, in: management) } label: {
            Label("Download entfernen", icon: "trash")
        }
    }
    #endif

    // MARK: Actions

    /// Fetch fresh: the position in the list entry is often stale. For a series, the
    /// episode you are at. `since`: a start position of its own ("Von vorn"), else the remembered one.
    private func play(since: Double? = nil) {
        let model = model, item = item
        Task {
            var target = item
            if item.type == "Series" {
                // **Failed is not "nothing left".** Without a network this gave the same answer
                // as a series without episodes.
                do {
                    guard let state = try await model.stateInSeriesChecked(item) else {
                        TileRequest.shared.message = String(localized: "Danach kommt nichts mehr.")
                        return
                    }
                    target = state
                } catch {
                    TileRequest.shared.message = readableError(error)
                    return
                }
            }
            PlayRequest.start(target, since: since, freshValue: true,
                                  model: model, prepares: .constant(false),
                                  missing: {
                                      // Instead of silence when the server has no file.
                                      TileRequest.shared.message = String(localized: "Der Server hat keine Datei zu diesem Titel.")
                                  }) {
                TileRequest.shared.play = $0
            }
        }
    }

    private func watched(_ an: Bool) {
        let model = model, item = item, afterwards = afterwards
        // The same light tap as the page's button row (`TitleActionRow`): on the press, not on the server's answer.
        Theme.jerk(.lightweight)
        Task {
            if let error = await model.setWatched(item, an: an) {
                TileRequest.shared.message = error
                return
            }
            await afterwards?()
        }
    }

    private func watchlist(_ an: Bool) {
        let model = model, item = item, afterwards = afterwards
        // The same light tap as the page's button row (`TitleActionRow`): on the press, not on the server's answer.
        Theme.jerk(.lightweight)
        Task {
            if let error = await model.setWatchlist(item, an: an) {
                TileRequest.shared.message = error
                return
            }
            await afterwards?()
        }
    }

    /// Fetched fresh because rows and search deliver their titles without file
    /// details; the load sheet needs size and container.
    private func load() {
        let model = model, item = item
        Theme.jerk(.lightweight)
        Task {
            guard let account = model.session?.storageAccount else { return }
            let title = await model.item(id: item.id) ?? item
            let source = title.mediaSources?.first
            let episode = title.type == "Episode"
            let entries = DownloadItem(
                id: title.id, account: account, art: episode ? .episode : .film, title: title.name,
                series: episode ? title.seriesName : nil, seriesIdentifier: episode ? title.seriesId : nil,
                season: episode ? title.parentIndexNumber : nil,
                episode: episode ? title.indexNumber : nil,
                runtimeTicks: title.runTimeTicks, container: source?.container,
                source: source?.id, bytes: source?.size ?? 0,
                watchState: title.userData, videoCodec: source?.videoCodec)
            var images: [String: URL] = [:]
            if episode {
                if let sid = title.seriesId,
                   let poster = model.imageURL(for: title, maxHeight: 600, portrait: true) {
                    images[sid] = poster
                }
                if let landscape = model.landscapeImageURL(for: title) { images[title.id] = landscape }
            } else if let poster = model.posterURL(itemID: title.id,
                                                   mark: title.imageTags?["Primary"]) {
                images[title.id] = poster
            }
            TileRequest.shared.load = .init(entries: entries, title: title.name, images: images,
                                            audioStreams: source?.mediaStreams ?? [])
            TileRequest.shared.loadSheetOpen = true
        }
    }
}

#if !os(tvOS)
/// **The preview above the menu**: landscape image, below it the title and the
/// details you want before tapping: year and runtime, for an episode season,
/// episode and its name.
private struct TitlePreviewPane: View {
    let item: Item
    let model: AppModel
    let landscape: Bool

    /// The caller's picture address, the tile's own (`TileMenu.image`).
    let image: URL?

    /// **The same image as the tile, at the same address.** The cache (`ImageCache`) is keyed by address, size
    /// included: a preview built from any other address (another width, another core path) finds nothing, the menu
    /// opens empty and the picture pops in, and on spring-back the system scales a different crop into the tile.
    ///
    /// Two causes were found (16.11.): the preview asked for the 600 px landscape or the 500 px poster while Home draws
    /// 1000 px / 600 px, and on the core-fed pages the tile's address comes from the core (`RustTileLook.image`) while
    /// the stand-in `Item` has no image marks at all, so the preview had no address and stayed blank.
    private var address: URL? {
        if let image { return image }
        if model.coreServes, let url = model.rustLooks[item.id]?.image { return url }
        let poster = model.imageURL(for: item, maxHeight: 500, portrait: true)
        return landscape ? (model.landscapeImageURL(for: item) ?? poster) : poster
    }
    #if DEBUG
    private var oldAddress: URL? {
        let poster = model.imageURL(for: item, maxHeight: 500, portrait: true)
        return landscape ? (model.landscapeImageURL(for: item) ?? poster) : poster
    }
    #endif
    private var width: CGFloat { landscape ? 320 : 220 }
    private var height: CGFloat { landscape ? width * 9 / 16 : width * 3 / 2 }

    private var row: String {
        if item.type == "Episode" {
            var parts: [String] = []
            if let abbreviation = item.episodeCode { parts.append(abbreviation) }
            parts.append(item.name)
            if let line = runtimeLine(item.runtimeSeconds) { parts.append(line) }
            return parts.joined(separator: " · ")
        }
        return item.secondaryLine
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Picture(url: address, width: width, height: height, corner: 0)
                .frame(width: width, height: height)
                .clipped()
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                Text(verbatim: item.seriesName ?? item.name)
                    .font(Theme.listTitle)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                if !row.isEmpty {
                    Text(verbatim: row)
                        .font(Theme.small)
                        .monospacedDigit()
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(2)
                }
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.rowPadV)
            .padding(.vertical, SwiftlyTokens.Spacing.md)
            .frame(width: width, alignment: .leading)
        }
        .background(Theme.reason)
        #if DEBUG
        .onAppear {
            AppLog.writeOut("[Kachelmenü] Vorschau \(item.seriesName ?? item.name) \(Int(width))×\(Int(height)) · "
                + (landscape ? "16:9" : "2:3") + " · Adresse: " + (address == nil ? "keine" : "ja") + " · Bild im Speicher: "
                + (address.flatMap { ImageCache.shared.image($0) } != nil ? "ja" : "nein")
                // The address the preview used before 16.11. (600 px landscape / 500 px poster from the stand-in item): why it stayed empty.
                + " · alte Regel: " + (oldAddress == nil ? "keine Adresse" : (ImageCache.shared.image(oldAddress!) != nil ? "im Speicher" : "nicht im Speicher")))
        }
        #endif
    }
}

#endif

extension View {
    /// The tile menu; see ``TileMenu``.
    func tileMenu(_ item: Item, model: AppModel, continueWatching: Bool = false,
                     landscape: Bool = false, inPlayer: Bool = false, onRemove: ((Item) -> Void)? = nil,
                     image: URL? = nil, afterwards: (() async -> Void)? = nil) -> some View {
        modifier(TileMenu(item: item, model: model, continueWatching: continueWatching,
                             afterwards: afterwards, landscape: landscape, inPlayer: inPlayer, image: image,
                             onRemove: onRemove))
    }
}

extension View {
    /// The tile menu, except on an episode the server lists without a file (the missing-episodes switch): that one has
    /// nothing to play, mark or download, so it gets no menu.
    @ViewBuilder
    func tileMenuUnlessMissing(_ missing: Bool, _ item: Item, model: AppModel, landscape: Bool = false,
                               inPlayer: Bool = false, afterwards: (() async -> Void)? = nil) -> some View {
        if missing {
            self
        } else {
            tileMenu(item, model: model, landscape: landscape, inPlayer: inPlayer, afterwards: afterwards)
        }
    }
}

extension AppModel {
    /// **The one rule for the picture of a Home tile**, read by the card (`Tile`) and by the long-press preview
    /// (`TileMenu.image`), so the two cannot drift apart again. The core's own address when it feeds the page; else the
    /// landscape image of the title (an episode: its series' image, `ImageSelection.landscape`) or the poster, with the
    /// poster as the landscape card's stand-in when the title has no landscape image.
    /// **The player's blurred backdrop, from a picture that is already in memory.** The backdrop is a small copy (320 pt)
    /// under a heavy blur, so any picture of the title serves; asking the server for its own size made it load after the
    /// player had appeared (black first, then the colour a few frames later). The first picture of the title that the
    /// cache holds (the Home tile's, the grid tile's, the poster) wins; `fallback` (the own-size address) only when none
    /// is cached.
    func playerBackdropURL(_ item: Item, fallback: URL?) -> URL? {
        let landscape = landscapeImageURL(for: item, width: 1000)
        let candidates: [URL?] = [
            homeTileImageURL(item, landscape: true, look: coreServes ? rustLooks[item.id] : nil),
            landscape,
            gridTileImageURL(item),
            imageURL(for: item, maxHeight: 600, portrait: true),
            imageURL(for: item, maxHeight: 500, portrait: true),
        ]
        for case let url? in candidates where ImageCache.shared.image(url) != nil { return url }
        return fallback
    }

    /// **The pictures of the title the memory already holds, in any size** (the cache key carries the size, so the tile's
    /// 640/1200/1280 pt copy is not found by the backdrop's own 320/1000 address). `Picture(stand:)` draws the first of
    /// them in frame 1 and the backdrop's own picture replaces it without a fade (same path and tag).
    func playerBackdropStand(_ item: Item) -> [URL] {
        Self.backdropStandKept.stand(for: item.id) { playerBackdropStandScan(item) }
    }
    /// The scan walks the whole picture memory; the player's body asks on every pass, so the answer for the open title is kept.
    @MainActor private static var backdropStandKept = BackdropStandMemo()

    private func playerBackdropStandScan(_ item: Item) -> [URL] {
        let own = [landscapeImageURL(for: item, width: 320), imageURL(for: item, maxHeight: 320, portrait: true)]
        return own.compactMap { $0 }.flatMap { ImageCache.shared.sameSource(as: $0).sorted { $0.absoluteString < $1.absoluteString } }
    }

    func homeTileImageURL(_ item: Item, landscape: Bool, look: RustTileLook?) -> URL? {
        let poster = imageURL(for: item, maxHeight: 600, portrait: true)
        return look?.image ?? (landscape ? (landscapeImageURL(for: item, width: 1000) ?? poster) : poster)
    }
}

/// **The last answer of the backdrop scan, empty answers included**: a title with no picture in memory is a miss that would
/// otherwise be searched again on every re-render of the player (a walk over the whole picture memory).
struct BackdropStandMemo {
    private var kept: (id: String, urls: [URL])?

    mutating func stand(for id: String, scan: () -> [URL]) -> [URL] {
        if let kept, kept.id == id { return kept.urls }
        let urls = scan()
        kept = (id, urls)
        return urls
    }
}

#endif

#if os(tvOS) && DEBUG
/// How often the tile menu is built (the proof of the 5 s rebuild, `app.log` of a tv-ui run).
enum TileMenuLog { static let log = Logger(subsystem: "de.paulherter.swiftly", category: "kachelmenue") }
#endif
