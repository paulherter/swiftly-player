import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

/// Measures of draft 7's Start page (`entwurf-7/start.png`, 393 pt wide).
enum StartMetric {
    /// The big tile (an artist's albums); the rails of Start carry the small one.
    static let large: CGFloat = 158          // token-lint: allow draft 7 big tile, no token yet
    static let small: CGFloat = 104          // token-lint: allow draft 7 small tile, no token yet
    static let genreHeight: CGFloat = 88     // token-lint: allow draft 7 genre tile, no token yet
    static let genreWidth: CGFloat = 160     // token-lint: allow draft 7 genre tile, no token yet
    /// element-09 Start: a rail tile is 148 pt (`--cover-rail`) and the rails sit 36 pt apart (`.sec`).
    static let railTile: CGFloat = 148       // token-lint: allow element-09 --cover-rail, no token yet
    static let railGapNew: CGFloat = 36      // token-lint: allow element-09 .sec margin-top, no token yet

    /// Side of a rail tile and the gap under a rail.
    static let tileSide: CGFloat = railTile
    static let gapBetweenRails: CGFloat = railGapNew

    /// Regular width (iPad): larger rail tiles and genre cards; compact width keeps today's sizes.
    static let wideRailScale: CGFloat = 1.3    // token-lint: allow iPad rail tile scale, no token yet
    static let wideGenreScale: CGFloat = 1.3   // token-lint: allow iPad genre card scale, no token yet
    static func tileSide(wide: Bool) -> CGFloat { wide ? railTile * wideRailScale : railTile }
    /// Album tiles of Suche: the small tile, scaled like the Start rails on iPad.
    static func smallSide(wide: Bool) -> CGFloat { wide ? small * wideRailScale : small }
    static func genreWidth(wide: Bool) -> CGFloat { wide ? genreWidth * wideGenreScale : genreWidth }
    /// The big album tile of the artist rails (158 on iPhone), scaled like the Start rails on iPad.
    static func largeSide(wide: Bool) -> CGFloat { wide ? large * wideRailScale : large }
    /// Album grid columns of Bibliothek and genre tile columns of Suche at most: iPhone / iPad.
    static func libraryColumns(wide: Bool) -> Int { wide ? 5 : 4 }
    static func searchGenreColumns(wide: Bool) -> Int { wide ? 4 : 2 }
    /// Tile columns of the "Alle" grids (rails, genre, Hörbücher) at most: two on iPhone, the library's five on iPad.
    static func allColumns(wide: Bool) -> Int { wide ? libraryColumns(wide: true) : 2 }

    /// **Columns from the width a grid stands in**: as many as fit with tiles of at least `minTile`, never fewer than
    /// `compact`, never more than `regular` (today's count at full-screen iPad widths). Compact width keeps `compact`.
    /// A width of 0 (not measured yet) gives `regular`, so the first frame is today's layout.
    static func columns(width: CGFloat, wide: Bool, margin: CGFloat, gap: CGFloat, minTile: CGFloat,
                        compact: Int, regular: Int, capped: Bool = false) -> Int {
        guard wide else { return compact }
        guard width > 0 else { return regular }
        let usable = (capped ? min(width, SwiftlyTokens.Size.gridMax) : width) - 2 * margin
        return min(regular, max(compact, Int(((usable + gap) / (minTile + gap)).rounded(.down))))
    }
    /// Columns of an "Alle" grid for the width it stands in.
    static func allColumns(width: CGFloat, wide: Bool) -> Int {
        columns(width: width, wide: wide, margin: Theme.margin(wide: wide), gap: LibraryMetric.gridGap,
                minTile: SwiftlyTokens.Size.gridTileAlbumMin, compact: 2, regular: allColumns(wide: wide))
    }
    static func allItems(width: CGFloat, wide: Bool) -> [GridItem] {
        Array(repeating: GridItem(.flexible(), spacing: LibraryMetric.gridGap, alignment: .top), count: allColumns(width: width, wide: wide))
    }
    static func allSide(width: CGFloat, wide: Bool) -> CGFloat {
        let count = CGFloat(allColumns(width: width, wide: wide))
        return max((width - 2 * Theme.margin(wide: wide) - LibraryMetric.gridGap * (count - 1)) / count, 0)
    }
}

/// Measures the width it stands in and hands the content the column count for it (see `StartMetric.columns`).
/// With `capped` a regular-width grid stops growing at `SwiftlyTokens.Size.gridMax` and stands centred.
struct WidthColumns<Content: View>: View {
    let wide: Bool
    let margin: CGFloat
    let gap: CGFloat
    let minTile: CGFloat
    let compact: Int
    let regular: Int
    var capped = false
    @ViewBuilder let content: (Int) -> Content
    @State private var width: CGFloat = 0

    var body: some View {
        content(StartMetric.columns(width: width, wide: wide, margin: margin, gap: gap, minTile: minTile,
                                    compact: compact, regular: regular, capped: capped))
            .frame(maxWidth: capped && wide ? SwiftlyTokens.Size.gridMax : .infinity)
            .frame(maxWidth: .infinity)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }
}

/// One rail: its title and a horizontal row of tiles of its kind.
struct StartRail: View {
    let rail: Rail
    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }

    /// The rails that have a longer list behind them (all but "Für Fans von …" and the random albums), once
    /// there are more tiles than the row shows.
    private var hasMore: Bool {
        switch rail.kind {
        case .newReleases, .added, .frequent, .playlists, .genres: rail.tiles.count > 3
        case .charts: rail.tiles.count > 4
        default: false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {   // token-lint: allow title to tiles, draft 7
            MusicRailHeader(title: rail.title, all: hasMore ? { push(rail.kind == .charts ? .charts : .rail(rail.kind)) } : nil)
            .padding(.horizontal, Theme.margin(wide: wide))
            if rail.kind == .charts {
                ChartsRail(tiles: rail.tiles)
            } else {
            ScrollView(.horizontal, showsIndicators: false) {
                LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(rail.tiles, id: \.rowKey) { tile in
                        switch rail.kind {
                        case .genres: GenreCard(tile: tile)
                        default: CoverTile(tile: tile, side: StartMetric.tileSide(wide: wide))
                        }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            }
        }
        .padding(.bottom, StartMetric.gapBetweenRails)
    }
}

/// The picture of one cover at the tier that fits its size; announces the address to the tint feeder.
struct CoverImage: View {
    let urls: ImageUrls?
    let tintKey: String?
    let side: CGFloat
    /// Which tier: the 600 px one for sizes above 120 pt.
    var big: Bool { side > 120 }

    var body: some View {
        let address = (big ? urls?.px600 ?? urls?.px300 : urls?.px300 ?? urls?.px120).flatMap(URL.init(string:))
        let _ = CoverTintFeeder.shared.expect(address, key: tintKey)
        Picture(url: address, width: side, height: side, corner: 0, stand: urls?.standIns ?? [],
                symbolText: "music.note.list", characterSize: 28)
            // The cover's inner edge: dark covers must not melt into the page (draft 7, NOTES 7).
            .overlay { Rectangle().strokeBorder(Color(token: SwiftlyDesignTokens.Palette.musicCoverEdge), lineWidth: CGFloat(SwiftlyDesignTokens.Touch.musicCoverEdgeWidth)) }
    }
}

extension ImageUrls {
    /// The cover's tiers the tiles load, larger first: a page head opens with the one the picture memory still holds
    /// while its own size loads, so the cover is there while the page zooms out of the tile, not an empty square.
    var standIns: [URL] { [px600, px300, px120].compactMap { $0.flatMap(URL.init(string:)) } }
}

/// The shared tile in Music's colours: the square cover (with its inner edge), title, quiet line, an optional badge text.
struct MusicTile: View {
    let images: ImageUrls?
    let tintKey: String?
    let title: String
    var line: String?
    var badge: String?
    let side: CGFloat
    /// The page this tile opens, which zooms out of its cover.
    var zoom: MusicRoute?
    /// Which place of the page the tile stands in, for the zoom (`musicZoomSource(_:row:)`).
    var zoomRow = "tile"
    var action: (() -> Void)?

    var body: some View {
        SwiftlyTile(mode: .square, size: .phone, title: title, subtitle: line, badge: badge.map { .text($0) }, width: side,
                    look: SwiftlyTileLook(title: Theme.font, titleQuiet: Theme.fontQuiet, subtitle: Theme.fontVeryQuiet,
                                          accent: Theme.accent, surface: Theme.area),
                    accessibilityLabel: [title, line, badge].compactMap { $0 }.joined(separator: ", "),
                    action: action.map { tap in { if !SwiftlyPressGate.swallowsTap { tap() } } }) {
            CoverImage(urls: images, tintKey: tintKey, side: side)
                .musicZoomSource(zoom, row: zoomRow, images: images, tintKey: tintKey)
        }
        .musicPointer()
    }
}

/// The heading above a rail with the quiet "Alle ›" at its right edge: the shared rail header with the Player's link
/// (`RailTitle`: "Alle" plus the chevron, `fontVeryQuiet`, as in Swiftly Player: an arrow to the
/// right); the whole row is the tap.
struct MusicRailHeader: View {
    let title: String
    var all: (() -> Void)?

    var body: some View {
        let header = SwiftlyRailHeader(title: Text(verbatim: title), link: all == nil ? nil : Text("Alle \u{203A}"),
                                       linkLabel: Text(verbatim: "Alle \(title)"), titleColor: Theme.font,
                                       linkColor: Theme.fontVeryQuiet)
        if let all {
            Button(action: all) { header }.buttonStyle(SwiftlyWashPressStyle(.dim))
        } else {
            header.accessibilityAddTraits(.isHeader)
        }
    }
}

/// An album, playlist or favourites tile: cover, title, quiet line; a "NEU" badge where the core says so.
struct CoverTile: View {
    let tile: Tile
    let side: CGFloat
    @Environment(\.musicPush) private var push

    var body: some View {
        MusicTile(images: tile.images, tintKey: tile.tintKey, title: tile.title, line: tile.line, badge: tile.badge?.text,
                  side: side, zoom: tile.route) { tile.open(push: push) }
            .albumMenu(tile.target.albumId, shape: .tile)
    }
}

/// A genre: its name on a flat tile in its cover's card colour (like the top hit of the search); the neutral control
/// surface until the tint exists. No picture is shown, the cover is only loaded (hidden) so the core can learn its tint.
struct GenreCard: View {
    let tile: Tile
    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.swiftlyTypeface) private var typeface
    @State private var feeder = CoverTintFeeder.shared
    private var width: CGFloat { StartMetric.genreWidth(wide: Theme.isWide(sizeClass)) }

    var body: some View {
        let tint = feeder.tint(for: tile.tintKey)
        let token = SwiftlyTokens.TypeScale.labelRowTitle
        Button { if let route = tile.route { push(route) } } label: {
            Text(verbatim: tile.title)
                .font(typeface.font(token)).tracking(typeface.tracking(token))
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .lineLimit(2)
                .minimumScaleFactor(0.8)
                .multilineTextAlignment(.leading)
                .padding(.horizontal, SwiftlyTokens.Spacing.md)
                .padding(.vertical, 10)   // token-lint: allow keeps two lines off the tile's edges
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
                .frame(minHeight: SwiftlyGenreTile<EmptyView>.height, alignment: .bottomLeading)
                .background(tint.map { Color(rgb: $0.card) } ?? SwiftlyTokens.Colors.surfaceControl.color)
                .overlay { CoverImage(urls: tile.images, tintKey: tile.tintKey, side: 64)   // token-lint: allow tint probe, never visible
                    .frame(width: 1, height: 1).opacity(0).allowsHitTesting(false).accessibilityHidden(true) }
                .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous))
                .contentShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous))
                .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint != nil)   // token-lint: allow
                .frame(width: width)
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [tile.title, tile.line].compactMap { $0 }.joined(separator: ", ")))
    }
}

extension TileTarget {
    /// The page a tap opens: an album, playlist, artist, Lieblingssongs, a genre or an instant mix. An audiobook opens its Hörbuch page.
    var route: MusicRoute? {
        switch self {
        case .collection(let collection):
            switch collection.kind {
            case .album: .album(id: collection.id)
            case .playlist: .playlist(id: collection.id)
            case .artist: .artist(id: collection.id)
            case .audiobook: .audiobook(node: AudiobooksModel.bookNode(collection.id))
            }
        case .favourites: .favourites
        case .genre(let name): .genre(name: name)
        case .mix(let target): .mix(target)
        case .outside(let key): key.hasPrefix("album:") ? .outsideAlbum(key: key) : nil   // a chart title outside the library; the ring decides library or page (ChartsRail)
        }
    }
}

extension Tile {
    /// The page a tap opens (see `TileTarget.route`).
    var route: MusicRoute? { target.route }
}
