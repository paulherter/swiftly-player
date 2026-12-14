import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyCore

/// **Film and series pages open as a full-screen cover, not as a push** (ZoomProbe: "B it is"). Apple's
/// zoom pop inside a NavigationStack holds every touch on the page beneath for about a second after closing (ZoomProbe A,
/// also Apple's forum thread 789010); the same zoom on a full-screen cover leaves the grid usable at once. The root stack
/// of each section hands this opener down; inside the cover it is `nil`, so links there push in the cover's own stack.
struct TitleOpener {
    let open: (Item) -> Void
    /// A title the own server does not have (Seerr's page) opens as a cover with the same zoom; `nil` where no cover is offered.
    var openSeerr: ((JellyfinKit.SeerrHit) -> Void)?
}

extension EnvironmentValues {
    @Entry var titleOpener: TitleOpener? = nil
}

extension Item {
    /// Titles whose page is a cover; collections and playlists stay pages in the stack.
    var opensAsCover: Bool { type != "Playlist" && type != "BoxSet" }
}

/// The one link to a title page: a cover where a section's root stack offers one, otherwise the stack's push.
struct TitleLink<Label: View>: View {
    let item: Item
    @ViewBuilder let label: () -> Label
    @Environment(\.titleOpener) private var opener
    /// While the looks sheet is open a cover would lie over it: the page is pushed beneath the sheet instead.
    @Environment(\.looksPreviewing) private var looksOpen

    init(_ item: Item, @ViewBuilder label: @escaping () -> Label) {
        self.item = item
        self.label = label
    }

    var body: some View {
        #if os(tvOS)
        link
            .focused($focused)
            .onChange(of: focused) { _, now in if now { TVFocusMemory.shared.last = item.id } }
            // Back on the root page (Menu): focus returns to the tile the page was opened from (Apple: focus memory).
            .onChange(of: TVFocusMemory.shared.returned) { _, _ in
                guard TVFocusMemory.shared.last == item.id else { return }
                Task { @MainActor in
                    // The pop animates and the system search settles on its field after it: ask again, not just once.
                    for wait in [120, 300, 350, 400] {
                        try? await Task.sleep(for: .milliseconds(wait))
                        if !focused { focused = true }
                    }
                }
            }
        #else
        link
        #endif
    }

    #if os(tvOS)
    @FocusState private var focused: Bool
    #endif

    @ViewBuilder private var link: some View {
        if let opener, item.opensAsCover, !looksOpen {
            Button { opener.open(item) } label: { label() }
        } else {
            NavigationLink(value: item) { label() }
        }
    }
}

#if os(tvOS)
/// Which tile the last opened page came from, and a counter that says "the root page is back".
#if os(tvOS)
/// Any focusable element that wants focus back after Menu (a pushed page closes): remembers itself under `id` while focused
/// and takes focus again when `TVFocusMemory.returned` ticks and its id is the last one. The same rule as ``TitleLink``.
private struct TVRemembersFocus: ViewModifier {
    let id: String
    @FocusState private var focused: Bool
    func body(content: Content) -> some View {
        content
            .focused($focused)
            .onChange(of: focused) { _, now in if now { TVFocusMemory.shared.last = id } }
            .onChange(of: TVFocusMemory.shared.returned) { _, _ in
                guard TVFocusMemory.shared.last == id else { return }
                Task { @MainActor in
                    // A pop animates for about half a second and the focus engine settles after it: ask again, not just once.
                    for wait in [150, 300, 350, 400] {
                        try? await Task.sleep(for: .milliseconds(wait))
                        if !focused { focused = true }
                    }
                }
            }
    }
}
extension View {
    func tvRemembersFocus(_ id: String) -> some View { modifier(TVRemembersFocus(id: id)) }
}
#endif

@MainActor @Observable final class TVFocusMemory {
    /// Where Menu must lead back to when a pushed page closes: the element the page was opened from, kept apart from `last`
    /// (which the pushed page overwrites with its own tiles).
    var origin: String?
    static let shared = TVFocusMemory()
    var last: String?
    var returned = 0
}
#endif

/// The one link to a Seerr title page, **the twin of ``TitleLink``**: the same zoom-from-the-tile cover where a
/// section's root stack offers one, otherwise the stack's push. The tile is the zoom's source.
struct SeerrTitleLink<Label: View>: View {
    let card: SwiftlyCore.SeerrTileCard
    @ViewBuilder let label: () -> Label
    @Environment(\.titleOpener) private var opener

    /// The row the tile stands in, when the same title can stand in two (the zoom's source is title + row).
    var row = ""

    init(_ card: SwiftlyCore.SeerrTileCard, row: String = "", @ViewBuilder label: @escaping () -> Label) {
        self.card = card
        self.row = row
        self.label = label
    }

    var body: some View {
        Group {
            if let open = opener?.openSeerr {
                Button { open(card.route) } label: { label() }
            } else {
                NavigationLink(value: card.route) { label() }
            }
        }
        .swiftlyZoomSource(id: card.id, row: row)
        #if DEBUG
        .onAppear { if let open = opener?.openSeerr { LiveRun.tapSeerrTile = { open(card.route) } } }
        #endif
    }
}
