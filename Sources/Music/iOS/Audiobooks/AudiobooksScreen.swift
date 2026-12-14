import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// A book's cover: the node's picture address, the Player's `Picture` with its quiet fallback glyph.
struct BookCover: View {
    let node: AutoNode
    let side: CGFloat

    var body: some View {
        let address = node.artworkUrl.flatMap(URL.init(string:))
        let _ = CoverTintFeeder.shared.expect(address, key: node.id)
        Picture(url: address, width: side, height: side, corner: 0, symbolText: "text.book.closed", characterSize: 28)
            .overlay { Rectangle().strokeBorder(Color(token: SwiftlyDesignTokens.Palette.musicCoverEdge), lineWidth: CGFloat(SwiftlyDesignTokens.Touch.musicCoverEdgeWidth)) }
    }
}

/// **Hörbücher** (the old app's fourth area, now a page opened from Bibliothek): every book of the server as a tile in
/// the same two-column grid as "Alle ›" of a Start rail (draft 8 list pages). The core words loading / empty / offline /
/// error; a tap opens the book. Without books on the server the entry in Bibliothek is not there at all.
struct AudiobooksScreen: View {
    let bottomClearance: CGFloat
    let back: () -> Void

    @Environment(\.musicPush) private var push
    @State private var gridWidth: CGFloat = 0
    @State private var side: CGFloat = 170   // token-lint: allow draft 8 grid tile
    @State private var scroll = DeepScroll()
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }
    private let model = AppCore.shared.session.audiobooksModel()

    var body: some View {
        let list = model.lists[AudiobooksModel.booksNode]
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {   // token-lint: allow title to grid
                Text(verbatim: list?.title ?? String(localized: "Hörbücher"))
                    .font(Theme.titleLarge)
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                    .lineLimit(3)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .accessibilityAddTraits(.isHeader)
                content(list)
            }
            .padding(.bottom, bottomClearance)
        }
        .refreshable { model.retry(AudiobooksModel.booksNode) }
        .trackDeepScroll(scroll)
        .deepPageHeader(title: list?.title ?? String(localized: "Hörbücher"), scroll: scroll, back: back) {}
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Theme.reason.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task {
            model.open(AudiobooksModel.booksNode)
            await model.observe()
        }
    }

    @ViewBuilder
    private func content(_ list: AutoListView?) -> some View {
        switch list?.state {
        case nil, .loading:
            grid(placeholder: 8)
        case .ready:
            let books = model.books(of: AudiobooksModel.booksNode)
            if books.isEmpty { PageMessage(title: String(localized: "Keine Hörbücher")) } else { grid(books: books) }
        case .empty(let title, _):
            PageMessage(title: title)
        case .offline(let title, _, let retry), .error(let title, let retry):
            PageMessage(title: title, button: retry, action: { model.retry(AudiobooksModel.booksNode) })
        }
    }

    private func grid(books: [AutoNode] = [], placeholder: Int = 0) -> some View {
        return LazyVGrid(columns: StartMetric.allItems(width: gridWidth, wide: wide), alignment: .leading, spacing: 20) {   // token-lint: allow draft 8 grid row gap
            ForEach(0 ..< placeholder, id: \.self) { _ in SwiftlySkeleton(corner: Theme.cornerTile, fill: Theme.area).frame(height: side) }
            ForEach(books, id: \.id) { book in
                Button { push(.audiobook(node: book.id)) } label: { tile(book) }
                    .buttonStyle(Theme.PressRow())
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { gridWidth = $0; side = StartMetric.allSide(width: $0, wide: wide) }
        .accessibilityElement(children: placeholder > 0 ? .ignore : .contain)
    }

    private func tile(_ book: AutoNode) -> some View {
        VStack(alignment: .leading, spacing: 8) {   // token-lint: allow cover to text, as the Player's tile
            BookCover(node: book, side: side)
                .clipShape(RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous))
            VStack(alignment: .leading, spacing: 2) {   // token-lint: allow as the Player's tile
                Text(verbatim: book.title).font(Theme.tile).foregroundStyle(Theme.font).lineLimit(1)
                if let line = book.subtitle {
                    Text(verbatim: line).growing(Theme.captionDefaultStep).foregroundStyle(Theme.fontVeryQuiet).lineLimit(1)
                }
            }
            .frame(width: side, alignment: .leading)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [book.title, book.subtitle].compactMap { $0 }.joined(separator: ", ")))
    }
}
