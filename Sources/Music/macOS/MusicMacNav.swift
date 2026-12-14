import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Where the main column is pushed to** (the Mac's one navigation stack, above the sidebar's place). Pages call
/// `openArtist(id:)` / `openAlbum(id:)` from anywhere; choosing a sidebar place clears the stack.
@MainActor
@Observable
final class MusicMacNavigator {
    static let shared = MusicMacNavigator()

    enum Route: Hashable {
        case album(id: String), artist(id: String), playlist(id: String), pinned(PinnedKind), audiobooks, audiobook(node: String)
        /// A genre by its name (the core's id for a genre), and an instant mix.
        case genre(name: String), mix(MixSuggestionTarget)
        /// "Alle" pages: a Start rail by kind, the Charts rail's own tiles, an artist's albums and top songs.
        case railAll(RailKind), chartsAll, outsideAlbum(key: String), fetching, artistAlbums(id: String), artistTop(id: String, name: String)
    }

    private(set) var stack: [Route] = []
    /// Counts the asks to switch to Suche (the "Suchen" button of an empty "Wird geholt"); the window answers it.
    private(set) var searchRequest = 0
    var top: Route? { stack.last }

    /// Stable closures (made once): pages get the same values on every root body, so their bodies can be skipped.
    @ObservationIgnored private(set) lazy var openAlbumAction: (String) -> Void = { [unowned self] in self.openAlbum(id: $0) }
    @ObservationIgnored private(set) lazy var openArtistAction: (String) -> Void = { [unowned self] in self.openArtist(id: $0) }
    @ObservationIgnored private(set) lazy var openPlaylistAction: (String) -> Void = { [unowned self] in self.openPlaylist(id: $0) }
    @ObservationIgnored private(set) lazy var openPinnedAction: (PinnedKind) -> Void = { [unowned self] in self.openPinned($0) }
    @ObservationIgnored private(set) lazy var openFetchingAction: () -> Void = { [unowned self] in self.openFetching() }
    @ObservationIgnored private(set) lazy var openAudiobooksAction: () -> Void = { [unowned self] in self.openAudiobooks() }
    @ObservationIgnored private(set) lazy var backAction: () -> Void = { [unowned self] in self.back() }

    func openArtist(id: String) {
        if top == .artist(id: id) { return }
        stack.append(.artist(id: id))
    }

    func openAlbum(id: String) {
        if top == .album(id: id) { return }
        stack.append(.album(id: id))
    }
    func openPlaylist(id: String) {
        if top == .playlist(id: id) { return }
        stack.append(.playlist(id: id))
    }

    func openGenre(name: String) { push(.genre(name: name)) }
    func openMix(_ target: MixSuggestionTarget) { push(.mix(target)) }
    func openRailAll(_ kind: RailKind) { push(kind == .charts ? .chartsAll : .railAll(kind)) }
    func openArtistAlbums(id: String) { push(.artistAlbums(id: id)) }
    func openArtistTop(id: String, name: String) { push(.artistTop(id: id, name: name)) }

    func openOutsideAlbum(key: String) { push(.outsideAlbum(key: key)) }
    func openFetching() { push(.fetching) }
    func requestSearch() { searchRequest += 1 }

    private func push(_ route: Route) {
        if top == route { return }
        stack.append(route)
    }

    /// Opens what a tile or grid item points to; false when it points to nothing the Mac has a page for.
    @discardableResult
    func open(_ target: TileTarget) -> Bool {
        switch target {
        case .collection(let collection):
            switch collection.kind {
            case .album: openAlbum(id: collection.id)
            case .playlist: openPlaylist(id: collection.id)
            case .artist: openArtist(id: collection.id)
            default: return false
            }
        case .favourites: openPinned(.favourites)
        case .genre(let name): openGenre(name: name)
        case .mix(let target): openMix(target)
        default: return false
        }
        return true
    }

    func openPinned(_ kind: PinnedKind) {
        if top == .pinned(kind) { return }
        stack.append(.pinned(kind))
    }

    func openAudiobooks() {
        if top == .audiobooks { return }
        stack.append(.audiobooks)
    }
    func openAudiobook(node: String) {
        if top == .audiobook(node: node) { return }
        stack.append(.audiobook(node: node))
    }

    func back() { if !stack.isEmpty { stack.removeLast() } }
    /// Esc and ⌘[: keyboard actions never animate, the page is simply gone.
    func backInstant() {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction) { back() }
    }
    func clear() { stack.removeAll() }
}

extension Tile {
    /// The click of a tile: nil when it opens nothing yet (an outside chart title, an audiobook).
    @MainActor var macOpen: (() -> Void)? {
        let target = target
        switch target {
        case .collection(let collection) where collection.kind == .audiobook: return nil
        case .outside(let key): return key.hasPrefix("album:") ? { MusicMacHolenOpen.key(key) } : nil
        default: return { MusicMacNavigator.shared.open(target) }
        }
    }
    /// The artist a tile points to, if it is one.
    var artistId: String? {
        if case .collection(let collection) = target, collection.kind == .artist { collection.id } else { nil }
    }
    var playlistId: String? {
        if case .collection(let collection) = target, collection.kind == .playlist { collection.id } else { nil }
    }
    var albumId: String? {
        if case .collection(let collection) = target, collection.kind == .album { collection.id } else { nil }
    }
}

extension SwiftlyButtonLook {
    /// The shared buttons in Music's colours (the phone's `.music`, which lives in iOS-only files): label on the accent fill,
    /// the quiet surface white at 12 %.
    static var macMusic: SwiftlyButtonLook {
        SwiftlyButtonLook(labelOnFill: Theme.onAccent, accent: Theme.accent,
                          surface: Color.white.opacity(0.12),          // token-lint: allow onTint/fill, as on the phone
                          pressedSurface: Color.white.opacity(0.2))   // token-lint: allow onTint/fill pressed
    }
}
