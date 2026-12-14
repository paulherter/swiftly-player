import SwiftlyMusicCore

/// Where a push on a place's stack goes: every page the core has a model for.
enum MusicRoute: Hashable {
    case album(id: String)
    case rail(RailKind)
    case settings
    case playlist(id: String)
    case artist(id: String)
    case genre(name: String)
    case favourites
    case mix(MixSuggestionTarget)
    case downloaded
    /// "Alle" next to an artist's Top-Songs, and next to its Alben.
    case artistTop(id: String, name: String)
    case artistAlbums(id: String)
    /// "Alle" of the Charts rail (the core has no list for it; the rail's own tiles).
    case charts
    /// The page of an album or single that is not in the library (`album:<mbid>`), with "Album holen".
    case outsideAlbum(key: String)
    /// "Wird geholt": what DroppedNeedle fetches.
    case fetching
    /// Hörbücher: the list of books, and one book (`audiobook:<id>` node of the core's browse tree).
    case audiobooks
    case audiobook(node: String)
}

import SwiftUI
import SwiftlyDesign

private struct MusicPushKey: EnvironmentKey {
    static let defaultValue: @MainActor @Sendable (MusicRoute) -> Void = { _ in }
}

private struct MusicSearchFocusKey: EnvironmentKey {
    static let defaultValue = 0
}

extension EnvironmentValues {
    /// Counts the hardware shortcut ⌘F; the search page puts the cursor in its field when it changes.
    var musicSearchFocusTick: Int {
        get { self[MusicSearchFocusKey.self] }
        set { self[MusicSearchFocusKey.self] = newValue }
    }

    /// Opens a page on the stack of the place the view stands in (a tile tap).
    var musicPush: @MainActor @Sendable (MusicRoute) -> Void {
        get { self[MusicPushKey.self] }
        set { self[MusicPushKey.self] = newValue }
    }
}

/// A short list of choices (sort order) that the root draws as the Player's own `SelectionSheet`, above the tab bar and
/// the mini player, instead of the system's glass `Menu`.
struct SelectionRequest {
    struct Entry: Identifiable {
        let id: Int
        let label: String
        let selected: Bool
    }

    let title: String
    let entries: [Entry]
    /// Called with the chosen entry's `id`.
    let select: @MainActor (Int) -> Void
}

private struct MusicSelectKey: EnvironmentKey {
    static let defaultValue: @MainActor @Sendable (SelectionRequest) -> Void = { _ in }
}

extension EnvironmentValues {
    /// Opens the Player's own selection sheet for a list of choices.
    var musicSelect: @MainActor @Sendable (SelectionRequest) -> Void {
        get { self[MusicSelectKey.self] }
        set { self[MusicSelectKey.self] = newValue }
    }
}

extension MusicRoute {
    /// The pages that open by zooming out of their tile and back into it: an album, a playlist, an artist.
    var zooms: Bool {
        switch self {
        case .album, .playlist, .artist: true
        default: false
        }
    }
}

extension View {
    /// The tile a page zooms out of; nothing for a route without a zoom (or none). `row` names the place on the page: one
    /// album shows on Start in the grid and in a rail, and the zoom must start from the one under the finger.
    @ViewBuilder
    func musicZoomSource(_ route: MusicRoute?, row: String = "") -> some View {
        if let route, route.zooms { modifier(MusicZoomSourceMark(route: route, row: row)) } else { self }
    }

    /// A pushed page that zooms out of its tile.
    @ViewBuilder
    func musicZoomDestination(_ route: MusicRoute) -> some View {
        if route.zooms { swiftlyZoomDestination(id: route) } else { self }
    }
}

/// A zoom source that tells the scope which of its places the finger opened (`SwiftlyZoomPick.note`), as the Player's
/// home rails do; without it the system picked any of the tiles that share the route.
private struct MusicZoomSourceMark: ViewModifier {
    let route: MusicRoute
    let row: String
    @Environment(\.swiftlyZoomPick) private var pick

    func body(content: Content) -> some View {
        content
            .swiftlyZoomSource(id: route, row: row)
            .simultaneousGesture(TapGesture().onEnded { pick?.note(row: row, id: route) })
    }
}
