import SwiftlyDesign
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Measures of draft 8 (`entwurf-8/gen_neu.py`, 393 pt wide).
enum LibraryMetric {
    static var rowCover: CGFloat { SwiftlyTokens.Size.rowCover }   // the shared media row: one height everywhere
    static var rowHeight: CGFloat { SwiftlyTokens.Size.rowHeight }
    static let songCover: CGFloat = 44       // token-lint: allow draft 8 songRow/cover
    static let songHeight: CGFloat = 60      // token-lint: allow draft 8 song row
    static let gridGap: CGFloat = 13         // token-lint: allow draft 8 grid gap
    static let genreHeight: CGFloat = 96     // token-lint: allow draft 8 GenreTile_Grid
}

extension EntityRow {
    /// The page a tap opens.
    var route: MusicRoute? {
        switch kind {
        case .album: .album(id: id)
        case .playlist: .playlist(id: id)
        case .artist: .artist(id: id)
        case .song: nil
        }
    }
}

/// The art of a row: a square cover, or a round photo for an artist.
struct EntityArt: View {
    let row: EntityRow
    let side: CGFloat

    var body: some View {
        let shape = row.kind == .artist ? AnyShape(Circle()) : AnyShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
        CoverImage(urls: row.images, tintKey: row.tintKey, side: side)
            .clipShape(shape)
    }
}

/// A list row: the shared media row (cover, title, quiet line, heart for a favourite).
struct EntityListRow: View {
    let row: EntityRow
    var compact = false
    /// What the heart of a favourite does; a row inside a button passes the button's own action.
    var heart: () -> Void = {}

    var body: some View {
        SwiftlyRow(media: kind, cover: CoverImage(urls: row.images, tintKey: row.tintKey, side: SwiftlyTokens.Size.rowCover).musicZoomSource(row.route, row: "list", images: row.images, tintKey: row.tintKey),
                   title: Text(verbatim: row.title), under: row.line.map { Text(verbatim: $0) },
                   accessory: row.favourite ? .heart(isOn: true, label: Text("Favorit"), toggle: heart) : .none,
                   look: MusicPartsA.rowLook)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: [row.title, row.line, row.favourite ? String(localized: "Favorit") : nil].compactMap { $0 }.joined(separator: ", ")))
    }

    private var kind: SwiftlyRowMediaKind {
        switch row.kind {
        case .song: .song
        case .album: .album
        case .playlist: .playlist
        case .artist: .artist
        }
    }
}

/// A song as a row of a result or a list (Suche, Bibliothek > Songs): a tap plays it, the row swipes right to "Als Nächstes"
/// and a long press opens the song menu, both from `actions`.
struct EntitySongRow: View {
    let row: EntityRow
    var compact = false
    let play: () -> Void
    let actions: SongActions

    var body: some View {
        SongSwipeRow(leading: actions.swipeNext, trailing: nil, onTap: play) {
            EntityListRow(row: row, compact: compact, heart: actions.heart?.toggle ?? {})
        }
        .songMenu(actions)
        .songSpokenActions(actions)
    }
}

/// An album / playlist as a tile (the grid and the search rail): cover, title, quiet line.
struct EntityTile: View {
    let row: EntityRow
    let side: CGFloat

    var body: some View {
        MusicTile(images: row.images, tintKey: row.tintKey, title: row.title, line: row.line, side: side, zoom: row.route)
    }
}

/// A row that opens something or plays a song; the page sends what the tap means.
struct EntityButton<Content: View>: View {
    let row: EntityRow
    let open: (EntityRow) -> Void
    /// A square cover tile (the shared menu) rather than a list row (Music's own menu).
    var tile = false
    @ViewBuilder let content: Content

    var body: some View {
        Button {
            #if DEBUG
            SwipeLog.add("entity tap \(row.kind)")
            #endif
            if !SwiftlyPressGate.swallowsTap { open(row) }
        } label: { content }
            .buttonStyle(Theme.PressRow())
            .albumMenu(row.kind == .album ? row.id : nil, shape: tile ? .tile : .small)
    }
}

/// The empty, offline and failed pictures: the package's status page, a title and an optional button.
struct PageMessage: View {
    let title: String
    var button: String?
    var action: () -> Void = {}

    var body: some View {
        SwiftlyStatusPage(button == nil ? .empty : .error, placement: .inline, title: Text(verbatim: title),
                          primary: button.map { SwiftlyStatusAction(Text(verbatim: $0), perform: action) },
                          look: MusicPartsA.statusLook)
    }
}

/// Loading: rows in the shape of the list, quiet (the package's skeleton).
struct RowsPlaceholder: View {
    var count = 7
    var round = false

    var body: some View {
        VStack(spacing: 0) {
            ForEach(0 ..< count, id: \.self) { _ in
                HStack(spacing: 12) {   // token-lint: allow draft 8 row gap
                    SwiftlySkeleton(corner: round ? SwiftlyTokens.Size.rowCover / 2 : Theme.cornerSmall, fill: Theme.area)
                        .frame(width: SwiftlyTokens.Size.rowCover, height: SwiftlyTokens.Size.rowCover)
                    VStack(alignment: .leading, spacing: 8) {   // token-lint: allow placeholder lines
                        SwiftlySkeletonBar(width: 160, height: 14, fill: Theme.area)   // token-lint: allow placeholder title
                        SwiftlySkeletonBar(width: 100, height: 11, fill: Theme.area)   // token-lint: allow placeholder line
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, Theme.edgeSpacing)
                .frame(height: SwiftlyTokens.Size.rowHeight)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Lädt"))
    }
}

/// A horizontal row of selection chips (the package's `SwiftlyChip`).
struct ChipRow<Item: Hashable>: View {
    let items: [(item: Item, label: String, selected: Bool)]
    let tap: (Item) -> Void
    /// Side margin of the row; the wide margin when the page below runs full width.
    var margin = Theme.edgeSpacing

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {   // token-lint: allow draft 8 chip gap
                ForEach(items, id: \.item) { entry in
                    SwiftlyChip(entry.label, selected: entry.selected) { tap(entry.item) }
                        .musicParts()
                        // SwiftlyChip already is one button with its label and the selected trait; a wrapping element
                        // here made a second "Alle" button around it (two matches in the UI tests, two stops in VoiceOver).
                        .accessibilityIdentifier(entry.label)
                }
            }
            .padding(.horizontal, margin)
        }
    }
}
