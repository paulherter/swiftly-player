import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **"Alle ›" on a rail** on `RailListModel`: every tile of that rail, paged by the core, in a grid (draft 8: 170 pt tiles,
/// 13 pt gap; genres as their own cards). Loading, empty, offline and failed come from the core.
struct RailAllScreen: View {
    var kind: RailKind = .recent
    /// Set for an artist's Alben ("Alle" on the artist page): the core's list of that artist's albums.
    var artistId: String?
    let bottomClearance: CGFloat
    let back: () -> Void

    @State private var model: RailListModel?
    @State private var scroll = DeepScroll()
    @State private var gridWidth: CGFloat = 0
    @State private var side: CGFloat = 170   // token-lint: allow draft 8 grid tile
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }

    var body: some View {
        let view = model?.view
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {   // token-lint: allow title to grid
                Text(verbatim: view?.title ?? "")
                    .font(Theme.titleLarge)
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                    .lineLimit(3)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .accessibilityAddTraits(.isHeader)
                content(view)
            }
            // Regular width: title and grid stop at the grid's widest and stand centred (as Bibliothek's album grid).
            .musicGridColumn(wide: wide)
            .padding(.bottom, bottomClearance)
        }
        .trackDeepScroll(scroll)
        .deepPageHeader(title: view?.title, scroll: scroll, back: back) {}
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Theme.reason.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task(id: artistId ?? "\(kind)") {
            let session = AppCore.shared.session
            let made = artistId.map { session.artistAlbumsListModel(artistId: $0) } ?? session.railListModel(kind: kind)
            model = made
            made.load()
            await made.observe()
        }
    }

    @ViewBuilder
    private func content(_ view: RailListView?) -> some View {
        switch view?.screen {
        case nil, .loading:
            grid(placeholder: 8)
        case .loaded(let tiles, let end):
            grid(tiles: tiles, end: end)
        case .empty(let title):
            PageMessage(title: title)
        case .offline(let title, let retry), .failed(let title, let retry):
            PageMessage(title: title, button: retry, action: { model?.retry() })
        }
    }

    private func columns() -> [GridItem] {
        switch kind {
        // The card has its own width (larger on iPad): a column narrower than it let the cards overlap.
        case .genres: [GridItem(.adaptive(minimum: StartMetric.genreWidth(wide: wide)), spacing: LibraryMetric.gridGap, alignment: .top)]
        default: StartMetric.allItems(width: gridWidth, wide: wide)
        }
    }

    @ViewBuilder
    private func grid(tiles: [Tile] = [], end: ListEnd = .complete, placeholder: Int = 0) -> some View {
        LazyVGrid(columns: columns(), alignment: .leading, spacing: 20) {   // token-lint: allow draft 8 grid row gap
            if placeholder > 0 {
                ForEach(0 ..< placeholder, id: \.self) { _ in
                    SwiftlySkeleton(corner: Theme.cornerTile, fill: Theme.area).frame(height: kind == .genres ? StartMetric.genreHeight : side)
                }
            }
            ForEach(tiles, id: \.rowKey) { tile in
                tileView(tile)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .onAppear {
                        guard end.wantsMore, let at = tiles.firstIndex(where: { $0.rowKey == tile.rowKey }), at >= tiles.count - 6 else { return }   // token-lint: allow paging window
                        model?.loadMore()
                    }
            }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { gridWidth = $0; side = StartMetric.allSide(width: $0, wide: wide) }
        .accessibilityElement(children: placeholder > 0 ? .ignore : .contain)
        .accessibilityLabel(placeholder > 0 ? Text("Lädt") : Text(verbatim: ""))
        MusicListEnd(end: end, retry: { model?.retryMore() }, look: MusicPartsA.statusLook)
    }

    @ViewBuilder
    private func tileView(_ tile: Tile) -> some View {
        switch kind {
        case .genres: GenreCard(tile: tile)
        default: CoverTile(tile: tile, side: side)
        }
    }
}
