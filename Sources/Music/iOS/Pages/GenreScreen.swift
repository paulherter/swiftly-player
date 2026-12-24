import SwiftlyDesign
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **One genre on `GenreModel`**: the name on the genre's tint (the wash of the album page), facts, the genre mix as one
/// full-width button, then the albums as the two-column grid of draft 8 (170 pt tiles, 13 pt gap), paged by the core.
/// Feel (ui-gefuehl): tiles press with `PressButton`, paging starts before the last row is on screen, the wash fades in.
struct GenreScreen: View {
    let genre: String
    let bottomClearance: CGFloat
    let back: () -> Void

    @State private var model: GenreModel?
    @State private var scroll = DeepScroll()
    @State private var feeder = CoverTintFeeder.shared
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }

    var body: some View {
        let view = model?.view
        let head = view.flatMap(Self.head(of:))
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            let tint = head.flatMap { feeder.tint(for: $0.tintKey) }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { content(view) }
                    .padding(.bottom, bottomClearance)
                    .deepWash(scroll, fill: tint.map { Color(rgb: $0.headerTop) } ?? .clear) { AlbumWash(tint: tint) }
            }
            .pageBounce()
            .trackDeepScroll(scroll)
            .deepPageHeader(title: head?.name, scroll: scroll, back: back) {}
        }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task(id: genre) {
            let made = AppCore.shared.session.genreModel(genre: genre)
            model = made
            made.load()
            await made.observe()
        }
    }

    private static func head(of view: GenreView) -> GenreHead? {
        switch view.screen {
        case .loaded(let head, _, _), .empty(let head, _): head
        default: nil
        }
    }

    @ViewBuilder
    private func content(_ view: GenreView?) -> some View {
        switch view?.screen {
        case nil, .loading:
            VStack(alignment: .leading, spacing: 12) {   // token-lint: allow placeholder head
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area).frame(width: 200, height: 30)   // token-lint: allow placeholder title
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area).frame(width: 120, height: 12)   // token-lint: allow placeholder facts
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area).frame(height: CGFloat(SwiftlyDesignTokens.Touch.musicButtonHeight))
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, AlbumMetric.headTop)
            .musicReadColumn(wide: wide)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: "…"))
        case .loaded(let head, let albums, let end):
            headBlock(head, view!).musicReadColumn(wide: wide)
            // Regular width: heading and grid stop at the grid's widest and stand centred (as Bibliothek's album grid).
            VStack(alignment: .leading, spacing: 0) {
                PageHeading(title: view!.albumsTitle, inset: Theme.margin(wide: wide)).padding(.top, 28)   // token-lint: allow head to section
                AlbumGrid(cards: albums, end: end, loadMore: { model?.loadMore() }, retryMore: { model?.retryMore() })
                    .padding(.top, 12)   // token-lint: allow heading to grid
            }
            .musicGridColumn(wide: wide)
        case .empty(let head, let title):
            headBlock(head, view!).musicReadColumn(wide: wide)
            PageMessage(title: title)
        case .error(let message, let retryLabel):
            PageMessage(title: message, button: retryLabel, action: { model?.retry() })
        }
    }

    private func headBlock(_ head: GenreHead, _ view: GenreView) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 16) {   // token-lint: allow title to cover
                VStack(alignment: .leading, spacing: 2) {   // token-lint: allow draft 8 title to meta
                    Text(verbatim: head.name)
                        .font(Theme.titleLarge)
                        .tracking(Theme.lockTitle)
                        .foregroundStyle(Theme.font)
                        .lineLimit(3)
                        .accessibilityAddTraits(.isHeader)
                    Text(verbatim: head.facts)
                        .growing(Theme.captionDefaultStep)
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(2)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if head.image != nil {
                    CoverImage(urls: head.image, tintKey: head.tintKey, side: 88)   // token-lint: allow genre cover in the head
                        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
                        .softShadow(corner: Theme.cornerSmall)
                        .accessibilityHidden(true)
                }
            }
            if let notice = view.notice {
                Button { model?.dismissNotice() } label: {
                    Text(verbatim: notice).growing(Theme.captionDefaultStep).foregroundStyle(Theme.fontQuiet).multilineTextAlignment(.leading)
                }
                .buttonStyle(SwiftlyWashPressStyle(.dim))
                .padding(.top, 8)   // token-lint: allow notice under the facts
            }
            if case .loaded = view.screen {
                Button { model?.playMix(); AppCore.shared.session.recentChanged() } label: {
                    Text(verbatim: head.mixLabel)
                }
                .buttonStyle(SwiftlyButtonStyle(.play, look: .music))
                .padding(.top, 20)   // token-lint: allow draft 8 meta to buttons
            }
        }
        .padding(.horizontal, Theme.edgeSpacing)
        .padding(.top, AlbumMetric.headTop)
    }
}

/// Albums in two columns (draft 8: 170 pt tiles, 13 pt gap, 20 pt edge), paged: the next page is asked for when one of the
/// last six tiles appears.
struct AlbumGrid: View {
    let cards: [AlbumCard]
    let end: ListEnd
    let loadMore: () -> Void
    let retryMore: () -> Void
    @State private var gridWidth: CGFloat = 0
    @State private var side: CGFloat = 170   // token-lint: allow draft 8 grid tile
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }

    var body: some View {
        LazyVGrid(columns: StartMetric.allItems(width: gridWidth, wide: wide), alignment: .leading, spacing: 20) {   // token-lint: allow draft 8 grid row gap
            ForEach(cards, id: \.rowKey) { card in
                AlbumCardTile(card: card, side: side)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .onAppear {
                        guard end.wantsMore, let at = cards.firstIndex(where: { $0.rowKey == card.rowKey }), at >= cards.count - 6 else { return }   // token-lint: allow paging window
                        loadMore()
                    }
            }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { gridWidth = $0; side = StartMetric.allSide(width: $0, wide: wide) }
        MusicListEnd(end: end, retry: retryMore, look: MusicPartsA.statusLook)
    }
}
