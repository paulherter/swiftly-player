import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore
import os

/// **What a tap on an album means, in one place.**
///
/// A single (the core says `trackCount == 1`) has no page: the tap plays it at once, the way Spotify does. An album
/// with more tracks, or one whose count the server did not tell (`nil`), opens its page as always. Every screen that
/// shows an album calls `open(id:trackCount:push:)`; the "Album öffnen" entry of a long-press menu calls
/// `openPage(id:push:)`, so a single can still be reached.
///
/// Playing a single without its page: the album model is made and loaded like the page would, and as soon as it holds
/// the track it plays it. Should the load fail or take too long, the page opens instead (it shows the error and the
/// retry button), so a tap never ends in nothing.
@MainActor
enum AlbumOpen {
    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "open")
    /// How long a single may take to load before the page is opened instead.
    private static let giveUp: Duration = .seconds(8)   // token-lint: allow load timeout, not a visual value
    private static var running: [String: Task<Void, Never>] = [:]

    /// A tap on an album tile or row.
    static func open(id: String, trackCount: UInt32?, push: @escaping @MainActor (MusicRoute) -> Void) {
        guard trackCount == 1 else {
            push(.album(id: id))
            return
        }
        playNow(id: id, push: push)
    }

    /// The page, whatever the track count ("Album öffnen").
    static func openPage(id: String, push: @MainActor (MusicRoute) -> Void) { push(.album(id: id)) }

    /// Loads the album and starts it from the first track; the page opens only when that fails (also the proof runs call it).
    static func playNow(id: String, push: @escaping @MainActor (MusicRoute) -> Void) {
        guard running[id] == nil else { return }   // a second tap while it loads changes nothing
        let session = AppCore.shared.session
        let model = session.albumModel(albumId: id)
        model.load()
        running[id] = Task { @MainActor in
            defer { running[id] = nil }
            let watch = Task { await model.observe() }
            defer { watch.cancel() }
            let deadline = ContinuousClock.now + giveUp
            var outcome = Outcome.pending
            while outcome == .pending, ContinuousClock.now < deadline, !Task.isCancelled {
                outcome = Outcome(model.view.screen)
                if outcome == .pending { try? await Task.sleep(for: .milliseconds(40)) }   // token-lint: allow load poll
            }
            switch outcome {
            case .loaded:
                model.playAll()
                session.recentChanged()
                log.notice("single started without a page id=\(id, privacy: .public)")
                print("[music-ui] single started without a page id=\(id)")
            case .pending, .unplayable:
                log.notice("single not played, page opened instead id=\(id, privacy: .public)")
                print("[music-ui] single not played, page opened instead id=\(id)")
                push(.album(id: id))
            }
        }
    }

    private enum Outcome {
        case pending, loaded, unplayable

        init(_ screen: SwiftlyMusicCore.AlbumScreen) {
            switch screen {
            case .loading: self = .pending
            case .loaded: self = .loaded
            case .empty, .error: self = .unplayable
            }
        }
    }
}

extension Tile {
    /// A tap: a single plays, everything else opens its page.
    @MainActor func open(push: @escaping @MainActor (MusicRoute) -> Void) {
        if case .collection(let collection) = target, collection.kind == .album {
            AlbumOpen.open(id: collection.id, trackCount: trackCount, push: push)
        } else if let route {
            push(route)
        }
    }
}

extension EntityRow {
    /// A tap on a library or search row that is not a song: a single plays, everything else opens its page.
    @MainActor func open(push: @escaping @MainActor (MusicRoute) -> Void) {
        if kind == .album {
            AlbumOpen.open(id: id, trackCount: trackCount, push: push)
        } else if let route {
            push(route)
        }
    }
}

/// The long-press menu of an album tile or row: "Album öffnen" always opens the page, also for a single that a tap plays.
private struct AlbumMenu: ViewModifier {
    let albumId: String?
    /// The shape of the lifted preview in the shared package menu.
    let shape: SwiftlyPressMenuShape
    @Environment(\.musicPush) private var push

    private static let rows: [SwiftlyMenuRowSpec] = [.action(id: "open", label: String(localized: "Album öffnen"), symbol: "chevron.right")]

    func body(content: Content) -> some View {
        if let albumId {
            content.swiftlyPressMenu(shape: shape, rows: { Self.rows },
                                     run: { _ in AlbumOpen.openPage(id: albumId, push: push) })
        } else {
            content
        }
    }
}

extension View {
    /// Adds the album menu when `albumId` is set (nil for anything that is not a library album).
    /// Always the shared package menu; tiles pass `.tile`, rows keep `.small`.
    func albumMenu(_ albumId: String?, shape: SwiftlyPressMenuShape = .small) -> some View {
        modifier(AlbumMenu(albumId: albumId, shape: shape))
    }
}

extension TileTarget {
    /// The library album a tile points to, if it is one.
    var albumId: String? {
        if case .collection(let collection) = self, collection.kind == .album { collection.id } else { nil }
    }
}
