import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Measures of the Mac pages: the desktop tokens (wide page margin, tile gap) and the Start rails' tile.
enum MusicMacMetric {
    static let margin = CGFloat(SwiftlyDesignTokens.Desktop.spacePage)
    static let tileGap = CGFloat(SwiftlyDesignTokens.Desktop.spaceTileGap)
    static let top: CGFloat = 40        // token-lint: allow header top inset in the hidden-title-bar window
    /// A rail tile on the desktop (the phone's 148 scaled up for a window; the same cover, more air).
    static let railTile: CGFloat = 180  // token-lint: allow desktop rail tile, no token yet
    static let genreWidth: CGFloat = 200 // token-lint: allow desktop genre card, no token yet
    static let railGap: CGFloat = 36    // token-lint: allow rail gap, same as the phone's .sec margin
}

/// **The Start page on `StartModel`, for the Mac.** The same core data and the same one state per case as the phone's
/// `StartScreen`: loading (placeholders in the rails' shape), content (the rails in the core's order, empty rails are
/// not there), empty, offline and failed (a quiet title and one button). An album tile opens the Album page (Artist follows); the rails scroll sideways with the trackpad.
struct MusicMacStart: View {
    let model: StartModel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("Start")
                    .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                    .foregroundStyle(Theme.font)
                    .padding(.horizontal, MusicMacMetric.margin)
                    .padding(.top, MusicMacMetric.top)
                    .padding(.bottom, 28)   // token-lint: allow title to first rail
                    .accessibilityAddTraits(.isHeader)
                state
            }
            .padding(.bottom, MusicMacMetric.margin)
        }
        .scrollBounceBehavior(.basedOnSize)
        .lookGlow(image: model.rails.grid.lazy.compactMap { $0.image?.glowPicture }.first)   // lint-frame: allow Mac has no tab frame yet; same glow source as the phone
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .accessibilityIdentifier("music-start")
    }

    @ViewBuilder private var state: some View {
        switch model.status {
        case .signedOut, .loading:
            if model.rails.rails.isEmpty { MusicMacStartPlaceholders() } else { rails }
        case .content:
            rails
        case .empty(let title, let hint):
            MusicMacStartMessage(title: title, line: hint, button: nil, action: {})
        case .offline(let title, let retryLabel):
            MusicMacStartMessage(title: title, line: nil, button: retryLabel, action: model.retry)
        case .failed(let message, let retryLabel):
            MusicMacStartMessage(title: message, line: nil, button: retryLabel, action: model.retry)
        }
    }

    private var rails: some View {
        // Charts only with a source and ranked rows (as on the phone); never an empty rail.
        let hasSource = AppCore.shared.session.dropped.connected
        #if DEBUG
        let all = WorstCase.rails(HolenProof.patched(model.rails.rails))
        #else
        let all = model.rails.rails
        #endif
        let shown = all.filter { $0.kind != .charts || (hasSource && !$0.tiles.isEmpty) }
        return LazyVStack(alignment: .leading, spacing: 0) {
            MusicMacStartGrid(items: model.rails.grid)
            ForEach(shown, id: \.kind) { rail in MusicMacRail(rail: rail) }
        }
    }
}

/// One rail: its title and a horizontal row of tiles of its kind.
private struct MusicMacRail: View {
    let rail: Rail
    @State private var pager = MusicMacRailPager()

    /// As on the phone: the rails with a longer list behind them, once there are more tiles than the row shows.
    private static func hasMore(_ rail: Rail) -> Bool {
        switch rail.kind {
        case .newReleases, .added, .frequent, .playlists, .genres: rail.tiles.count > 3
        case .charts: rail.tiles.count > 4
        default: false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {   // token-lint: allow title to tiles, as on the phone
            MusicMacRailHeader(title: rail.title, all: Self.hasMore(rail) ? { MusicMacNavigator.shared.openRailAll(rail.kind) } : nil,
                               pager: pager)
                .padding(.horizontal, MusicMacMetric.margin)
            if rail.kind == .charts {
                MusicMacChartsRail(tiles: rail.tiles, pager: pager)
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(alignment: .top, spacing: MusicMacMetric.tileGap) {
                        ForEach(rail.tiles, id: \.rowKey) { tile in
                            if rail.kind == .genres { MusicMacGenreCard(tile: tile) } else { MusicMacTile(tile: tile) }
                        }
                    }
                    .padding(.horizontal, MusicMacMetric.margin)
                }
                .musicMacPaging(pager)
            }
        }
        .padding(.bottom, MusicMacMetric.railGap)
    }
}

/// A rail's heading; with `all` the whole row is one button and "Alle" stands at the right edge.
struct MusicMacRailHeader: View {
    let title: String
    var all: (() -> Void)?
    /// With a pager the header carries the ‹ › page buttons at its end (shown on hover, see `MusicMacRailPager`).
    var pager: MusicMacRailPager?

    var body: some View {
        if let pager {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                titleRow
                if all == nil { Spacer(minLength: 0) }
                MusicMacPageButtons(pager: pager)
            }
            .onHover { pager.hoverHeader = $0 }
        } else {
            titleRow
        }
    }

    @ViewBuilder private var titleRow: some View {
        let header = SwiftlyRailHeader(title: Text(verbatim: title), link: all == nil ? nil : Text("Alle"),
                                       linkLabel: Text("Alle \(title)"), titleColor: Theme.font, linkColor: Theme.fontQuiet)
        if let all {
            // Still the rail's heading for VoiceOver's heading rotor, and a button.
            Button(action: all) { header }.buttonStyle(.plain).pointerStyle(.link)
                .accessibilityAddTraits(.isHeader)
        } else {
            header.accessibilityAddTraits(.isHeader)
        }
    }
}

/// The cover at the tier that fits its size.
struct MusicMacCover: View {
    let urls: ImageUrls?
    let side: CGFloat

    var body: some View {
        let address = (side > 120 ? urls?.px600 ?? urls?.px300 : urls?.px300 ?? urls?.px120).flatMap(URL.init(string:))
        Picture(url: address, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 28)
            .overlay { Rectangle().strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5) }   // token-lint: allow cover edge, as on the phone
    }
}

/// An album, playlist or favourites tile: cover, title, quiet line, a badge text where the core says so.
struct MusicMacTile: View {
    let tile: Tile
    private let side = MusicMacMetric.railTile

    var body: some View {
        SwiftlyTile(mode: .square, size: .mac, title: tile.title, subtitle: tile.line,
                    badge: tile.badge.map { .text($0.text) }, width: side,
                    look: SwiftlyTileLook(title: Theme.font, titleQuiet: Theme.fontQuiet, subtitle: Theme.fontVeryQuiet,
                                          accent: Theme.accent, surface: Theme.area),
                    accessibilityLabel: [tile.title, tile.line, tile.badge?.text].compactMap { $0 }.joined(separator: ", "),
                    action: tile.macOpen) {
            MusicMacCover(urls: tile.images, side: side)
        }
        .pointerStyle(.link)
        .musicMacAlbumMenu(tile.albumId)
        .musicMacPlaylistMenu(tile.playlistId, name: tile.title)
    }
}

/// A genre: its name on its cover's colour, the shared genre tile.
struct MusicMacGenreCard: View {
    let tile: Tile
    private let width = MusicMacMetric.genreWidth

    var body: some View {
        Button { MusicMacNavigator.shared.open(tile.target) } label: {
            SwiftlyGenreTile(name: tile.title) { MusicMacCover(urls: tile.images, side: width) }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .pointerStyle(.link)
            .frame(width: width)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: [tile.title, tile.line].compactMap { $0 }.joined(separator: ", ")))
    }
}

/// The big tiles on top of Start (what the core puts first): a wrapping row of covers with their title.
private struct MusicMacStartGrid: View {
    let items: [StartGridItem]

    var body: some View {
        if !items.isEmpty {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 240, maximum: 360), spacing: MusicMacMetric.tileGap)],   // token-lint: allow desktop grid tile
                      alignment: .leading, spacing: MusicMacMetric.tileGap) {
                ForEach(items, id: \.id) { item in
                    // A real button (as the genre card): Tab reaches it, Space/Return opens it, VoiceOver names it one.
                    Button { MusicMacNavigator.shared.open(item.target) } label: {
                    HStack(spacing: 12) {   // token-lint: allow cover to title
                        Group {
                            if item.kind == .favourites {
                                // Lieblingssongs has no picture: the heart on a quiet square, as on the phone.
                                Theme.raised.overlay { Image(icon: "heart.fill", size: 22).foregroundStyle(Theme.accent) }   // token-lint: allow glyph inside the tile
                            } else {
                                MusicMacCover(urls: item.image, side: 56)
                            }
                        }
                        .frame(width: 56, height: 56)   // token-lint: allow grid cover
                            .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                        Text(verbatim: item.title)
                            .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                            .foregroundStyle(Theme.font)
                            .lineLimit(2)
                            .help(item.title)
                        Spacer(minLength: 0)
                    }
                    .padding(8)   // token-lint: allow grid tile inset
                    .background(Theme.area, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                    .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .pointerStyle(.link)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(Text(verbatim: item.title))
                    .accessibilityAddTraits(.isButton)
                }
            }
            .padding(.horizontal, MusicMacMetric.margin)
            .padding(.bottom, MusicMacMetric.railGap)
        }
    }
}

/// Loading: grey squares in the rails' shape, so nothing jumps when the rails arrive.
private struct MusicMacStartPlaceholders: View {
    var body: some View {
        VStack(alignment: .leading, spacing: MusicMacMetric.railGap) {
            ForEach(0 ..< 3, id: \.self) { _ in
                VStack(alignment: .leading, spacing: 12) {   // token-lint: allow title to tiles
                    RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous)
                        .fill(Theme.area).frame(width: 160, height: 20)   // token-lint: allow placeholder title
                    HStack(spacing: MusicMacMetric.tileGap) {
                        ForEach(0 ..< 6, id: \.self) { _ in
                            Rectangle().fill(Theme.area).frame(width: MusicMacMetric.railTile, height: MusicMacMetric.railTile)
                        }
                    }
                }
            }
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .accessibilityHidden(true)
    }
}

/// Empty, offline and failed: a quiet title, an optional line and one button.
struct MusicMacStartMessage: View {
    let title: String
    let line: String?
    let button: String?
    let action: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {   // token-lint: allow title to line
            Text(verbatim: title)
                .font(.swiftly(SwiftlyTokens.TypeScale.labelGroup))
                .foregroundStyle(Theme.font)
            if let line {
                Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet)
            }
            if let button {
                Button(action: action) {
                    Text(verbatim: button)
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 16)   // token-lint: allow button inset
                        .padding(.vertical, 8)      // token-lint: allow button inset
                        .background(Theme.area, in: Capsule())
                }
                .buttonStyle(.plain)
                .padding(.top, 8)   // token-lint: allow line to button
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, MusicMacMetric.margin)
    }
}
