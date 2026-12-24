import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **One genre on `GenreModel`, for the Mac:** the name and facts with the genre cover, the genre mix as one button, then
/// the albums as an adaptive grid, paged by the core (the next page is asked for when one of the last six tiles appears).
/// The same core states as the phone's `GenreScreen`: loading, loaded, empty, error.
struct MusicMacGenre: View {
    let genre: String
    let back: () -> Void

    @State private var model: GenreModel?

    var body: some View {
        let view = model?.view
        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { content(view) }
                    .padding(.top, MusicMacMetric.top + 36)   // token-lint: allow below the back button
                    .padding(.bottom, MusicMacMetric.margin)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(alignment: .top) { MusicMacWash(cover: view.flatMap(Self.head(of:)).flatMap(Self.coverUrl)) }
            }
            .scrollBounceBehavior(.basedOnSize)
            MusicMacBackButton(back: back, identifier: "music-genre-back")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.reason)
        .accessibilityIdentifier("music-genre")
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

    private static func coverUrl(_ head: GenreHead) -> URL? {
        (head.image?.px600 ?? head.image?.px300).flatMap(URL.init(string:))
    }

    @ViewBuilder private func content(_ view: GenreView?) -> some View {
        switch view?.screen {
        case nil, .loading:
            VStack(alignment: .leading, spacing: 12) {   // token-lint: allow placeholder head
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area).frame(width: 240, height: 34)   // token-lint: allow placeholder title
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area).frame(width: 140, height: 14)   // token-lint: allow placeholder facts
            }
            .padding(.horizontal, MusicMacMetric.margin)
            .accessibilityHidden(true)
        case .loaded(let head, let albums, let end):
            headBlock(head, view!, showsMix: true)
            MusicMacRailHeader(title: view!.albumsTitle)
                .padding(.horizontal, MusicMacMetric.margin)
                .padding(.top, MusicMacMetric.railGap)
            grid(albums, end: end)
        case .empty(let head, let title):
            headBlock(head, view!, showsMix: false)
            MusicMacStartMessage(title: title, line: nil, button: nil, action: {}).padding(.top, MusicMacMetric.railGap)
        case .error(let message, let retryLabel):
            MusicMacStartMessage(title: message, line: nil, button: retryLabel, action: { model?.retry() })
        }
    }

    private func headBlock(_ head: GenreHead, _ view: GenreView, showsMix: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 20) {   // token-lint: allow title to cover
                VStack(alignment: .leading, spacing: 4) {   // token-lint: allow name to facts
                    Text(verbatim: head.name)
                        .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                        .foregroundStyle(Theme.font)
                        .lineLimit(2)
                        .accessibilityAddTraits(.isHeader)
                    Text(verbatim: head.facts)
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(2)
                }
                Spacer(minLength: 0)
                if head.image != nil {
                    MusicMacCover(urls: head.image, side: 96)   // token-lint: allow genre cover in the head
                        .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                        .accessibilityHidden(true)
                }
            }
            if let notice = view.notice {
                Button { model?.dismissNotice() } label: {
                    Text(verbatim: notice).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet)
                        .multilineTextAlignment(.leading)
                }
                .buttonStyle(.plain)
                .padding(.top, 8)   // token-lint: allow notice under the facts
            }
            if showsMix {
                Button { model?.playMix(); AppCore.shared.session.recentChanged() } label: { Text(verbatim: head.mixLabel) }
                    .buttonStyle(SwiftlyButtonStyle(.play, size: .regular, look: .macMusic))
                    .pointerStyle(.link)
                    .padding(.top, 20)   // token-lint: allow facts to button
            }
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .frame(maxWidth: 720 + 2 * MusicMacMetric.margin, alignment: .leading)   // token-lint: allow head read width
    }

    @ViewBuilder private func grid(_ cards: [AlbumCard], end: ListEnd) -> some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: MusicMacMetric.railTile, maximum: 240), spacing: MusicMacMetric.tileGap, alignment: .top)],   // token-lint: allow adaptive album grid
                  alignment: .leading, spacing: 24) {   // token-lint: allow grid row gap
            ForEach(cards, id: \.rowKey) { card in
                MusicMacAlbumTile(card: card)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .onAppear {
                        guard end.wantsMore, let at = cards.firstIndex(where: { $0.rowKey == card.rowKey }), at >= cards.count - 6 else { return }   // token-lint: allow paging window
                        model?.loadMore()
                    }
            }
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .padding(.top, 12)   // token-lint: allow heading to grid
        MusicListEnd(end: end, retry: { model?.retryMore() })
    }
}
