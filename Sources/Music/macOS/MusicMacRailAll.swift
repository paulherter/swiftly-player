import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// The Mac's frame of an "Alle" page: back button, big title, content below.
struct MusicMacAllFrame<Content: View>: View {
    let title: String
    let identifier: String
    let back: () -> Void
    @ViewBuilder let content: Content

    var body: some View {
        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {   // token-lint: allow title to grid
                    Text(verbatim: title)
                        .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                        .foregroundStyle(Theme.font)
                        .lineLimit(3)
                        .padding(.horizontal, MusicMacMetric.margin)
                        .accessibilityAddTraits(.isHeader)
                    content
                }
                .padding(.top, MusicMacMetric.top + 36)   // token-lint: allow below the back button
                .padding(.bottom, MusicMacMetric.margin)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollBounceBehavior(.basedOnSize)
            MusicMacBackButton(back: back, identifier: "\(identifier)-back")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.reason)
        .accessibilityIdentifier(identifier)
    }
}

/// The adaptive tile grid of the "Alle" pages: covers at the rail tile, genres as their own cards.
private func macAllColumns(genres: Bool) -> [GridItem] {
    [GridItem(.adaptive(minimum: genres ? MusicMacMetric.genreWidth : MusicMacMetric.railTile, maximum: genres ? 280 : 240),   // token-lint: allow adaptive grid
              spacing: MusicMacMetric.tileGap, alignment: .top)]
}

/// **"Alle" of a Start rail, or of an artist's albums, on `RailListModel`, for the Mac:** every tile of the list, paged by
/// the core. Loading, empty, offline and failed come from the core as on the phone's `RailAllScreen`.
struct MusicMacRailAll: View {
    let kind: RailKind
    /// Set for an artist's Alben: the core's list of that artist's albums.
    let artistId: String?
    let back: () -> Void

    @State private var model: RailListModel?

    var body: some View {
        let view = model?.view
        MusicMacAllFrame(title: view?.title ?? "", identifier: "music-rail-all", back: back) { content(view) }
            .task(id: artistId ?? "\(kind)") {
                let session = AppCore.shared.session
                let made = artistId.map { session.artistAlbumsListModel(artistId: $0) } ?? session.railListModel(kind: kind)
                model = made
                made.load()
                await made.observe()
            }
    }

    private var isGenres: Bool { artistId == nil && kind == .genres }

    @ViewBuilder private func content(_ view: RailListView?) -> some View {
        switch view?.screen {
        case nil, .loading:
            LazyVGrid(columns: macAllColumns(genres: isGenres), alignment: .leading, spacing: 24) {   // token-lint: allow grid row gap
                ForEach(0 ..< 8, id: \.self) { _ in
                    SwiftlySkeleton(corner: Theme.cornerTile, fill: Theme.area)
                        .frame(height: isGenres ? SwiftlyGenreTile<EmptyView>.height : MusicMacMetric.railTile)
                }
            }
            .padding(.horizontal, MusicMacMetric.margin)
            .accessibilityHidden(true)
        case .loaded(let tiles, let end):
            LazyVGrid(columns: macAllColumns(genres: isGenres), alignment: .leading, spacing: 24) {   // token-lint: allow grid row gap
                ForEach(tiles, id: \.rowKey) { tile in
                    Group {
                        if isGenres { MusicMacGenreCard(tile: tile) } else { MusicMacTile(tile: tile) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .onAppear {
                        guard end.wantsMore, let at = tiles.firstIndex(where: { $0.rowKey == tile.rowKey }), at >= tiles.count - 6 else { return }   // token-lint: allow paging window
                        model?.loadMore()
                    }
                }
            }
            .padding(.horizontal, MusicMacMetric.margin)
            MusicListEnd(end: end, retry: { model?.retryMore() })
        case .empty(let title):
            MusicMacStartMessage(title: title, line: nil, button: nil, action: {})
        case .offline(let title, let retry), .failed(let title, let retry):
            MusicMacStartMessage(title: title, line: nil, button: retry, action: { model?.retry() })
        }
    }
}

/// **"Alle" of the Charts rail:** the core has no list behind the charts, so the page shows the rail's own tiles from Start.
struct MusicMacChartsAll: View {
    let back: () -> Void
    private let start = AppCore.shared.session.start

    var body: some View {
        #if DEBUG
        let rail = HolenProof.patched(start.rails.rails).first { $0.kind == .charts }   // the proof fakes the charts rail
        #else
        let rail = start.rails.rails.first { $0.kind == .charts }
        #endif
        MusicMacAllFrame(title: rail?.title ?? "Charts", identifier: "music-charts-all", back: back) {
            LazyVStack(spacing: 0) {
                ForEach(Array((rail?.tiles ?? []).enumerated()), id: \.element.rowKey) { index, tile in
                    MusicMacChartRow(rank: index + 1, tile: tile)
                }
            }
            .frame(maxWidth: 720, alignment: .leading)   // token-lint: allow reading width
            .padding(.horizontal, MusicMacMetric.margin - MusicMacAlbumMetric.rowInset)
        }
    }
}
