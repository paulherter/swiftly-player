import SwiftUI
import SwiftlyMusicCore

/// **The Charts rail of Start** (draft 9 `start-charts`): ranked rows, four to a page, paged sideways with the next page
/// peeking in. A title that is not in the library shows its ring; a title that is there carries no mark. The rows are the
/// core's `Tile`s (`TileTarget.outside(key)`); the state of a key comes from `MusicSession.dropped`.
struct ChartsRail: View {
    let tiles: [Tile]
    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass
    private let dropped = AppCore.shared.session.dropped
    private var wide: Bool { Theme.isWide(sizeClass) }

    private static let perPage = 4
    /// The phone's page: 304 of 393 pt (draft 9).
    private static let pageShare: CGFloat = 0.77   // token-lint: allow draft 9 chart page, 304 on 393
    private static let phonePage: CGFloat = 304    // token-lint: allow draft 9 chart page
    /// Regular width: a page is the phone's page scaled like the Start rails, so several stand side by side instead of one
    /// page of rows running across the whole iPad.
    private func pageWidth(_ width: CGFloat) -> CGFloat {
        wide ? min(width * Self.pageShare, Self.phonePage * StartMetric.wideRailScale) : width * Self.pageShare
    }

    var body: some View {
        let pages = stride(from: 0, to: tiles.count, by: Self.perPage).map { Array(tiles[$0 ..< min($0 + Self.perPage, tiles.count)]) }
        ScrollView(.horizontal, showsIndicators: false) {
            LazyHStack(alignment: .top, spacing: 0) {
                ForEach(Array(pages.enumerated()), id: \.offset) { page, rows in
                    VStack(spacing: 0) {
                        ForEach(Array(rows.enumerated()), id: \.element.rowKey) { index, tile in
                            ChartRow(rank: page * Self.perPage + index + 1, tile: tile) { open(tile) }
                        }
                    }
                    .containerRelativeFrame(.horizontal) { width, _ in pageWidth(width) }
                }
            }
            .scrollTargetLayout()
            // The rail's title stands at the page margin (wide on iPad); the first row starts under it.
            .padding(.leading, Theme.margin(wide: wide))
        }
        .scrollTargetBehavior(.viewAligned)
    }

    private func open(_ tile: Tile) { ChartsRail.open(tile, push: push) }

    static func open(_ tile: Tile, push: (MusicRoute) -> Void) {
        let dropped = AppCore.shared.session.dropped
        guard case .outside(let key) = tile.target else { return }
        if case .inLibrary(let id?) = dropped.state(of: key) { push(.album(id: id)) }
        else if key.hasPrefix("album:") { push(.outsideAlbum(key: key)) }
    }
}

/// One chart row: place, cover, title and artist, the ring; a hairline from the text to the column's end.
struct ChartRow: View {
    let rank: Int
    let tile: Tile
    var trailingGap: CGFloat = 8   // token-lint: allow gap to the next page
    let open: () -> Void
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let key: String? = if case .outside(let key) = tile.target { key } else { nil }
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                Button(action: open) {
                    HStack(spacing: 12) {   // token-lint: allow draft 8 row gap
                        Text(verbatim: String(rank))
                            .growing(Theme.bodyStep)
                            .monospacedDigit()
                            .foregroundStyle(Theme.fontVeryQuiet)
                            .frame(width: 14)   // token-lint: allow draft 9 chart place column
                        DnCover(url: tile.images?.px300, side: LibraryMetric.songCover)
                        VStack(alignment: .leading, spacing: 2) {   // token-lint: allow draft 8 title to line
                            Text(verbatim: tile.title).growing(Theme.bodyLargeStep).foregroundStyle(Theme.font).lineLimit(1)
                            if let line = tile.line {
                                Text(verbatim: line).growing(Theme.captionDefaultStep).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(minHeight: LibraryMetric.songHeight)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
                if let key, !inLibrary(key) {
                    HolenRing(key: key)
                } else {
                    Color.clear.frame(width: 12, height: 44)   // token-lint: allow keeps the text column the same width
                }
            }
            Rectangle()
                .fill(Theme.line)
                .frame(height: 1)   // token-lint: allow hairline of the row
                .padding(.leading, 14 + 12 + LibraryMetric.songCover + 12)   // token-lint: allow REGELWERK 1.8: the line starts at the text
        }
        .padding(.trailing, trailingGap)
    }

    private func inLibrary(_ key: String) -> Bool {
        if case .inLibrary = dropped.state(of: key) { true } else { false }
    }
}
