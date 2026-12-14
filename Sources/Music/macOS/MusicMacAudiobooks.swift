import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Hörbücher for the Mac** on the core's browse tree (`AudiobooksModel`, as the phone's `AudiobooksScreen`): every book of
/// the server as a tile in the Bibliothek's grid; a click opens the book. The core words loading / empty / offline / error.
struct MusicMacAudiobooks: View {
    let back: () -> Void
    private let model = AppCore.shared.session.audiobooksModel()

    var body: some View {
        let list = model.lists[AudiobooksModel.booksNode]
        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: list?.title ?? String(localized: "Hörbücher"))
                        .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                        .foregroundStyle(Theme.font)
                        .lineLimit(3)
                        .accessibilityAddTraits(.isHeader)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, MusicMacMetric.margin).padding(.bottom, 16)   // token-lint: allow title to grid
                    content(list)
                }
                .padding(.top, MusicMacMetric.top + 36)   // token-lint: allow below the back button
                .padding(.bottom, MusicMacMetric.margin)
            }
            .scrollBounceBehavior(.basedOnSize)
            MusicMacBackButton(back: back, identifier: "music-audiobooks-back")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.reason)
        .accessibilityIdentifier("music-audiobooks")
        .task {
            model.open(AudiobooksModel.booksNode)
            await model.observe()
        }
    }

    @ViewBuilder private func content(_ list: AutoListView?) -> some View {
        switch list?.state {
        case nil, .loading:
            grid { ForEach(0 ..< 8, id: \.self) { _ in
                RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous).fill(Theme.area)
                    .frame(height: MusicMacLibraryMetric.columnWidth)
            } }
        case .ready:
            let books = model.books(of: AudiobooksModel.booksNode)
            if books.isEmpty {
                MusicMacStartMessage(title: String(localized: "Keine Hörbücher"), line: nil, button: nil, action: {})
            } else {
                grid { ForEach(books, id: \.id) { book in
                    MusicMacBookTile(book: book) { MusicMacNavigator.shared.openAudiobook(node: book.id) }
                } }
            }
        case .empty(let title, _):
            MusicMacStartMessage(title: title, line: nil, button: nil, action: {})
        case .offline(let title, _, let retry), .error(let title, let retry):
            MusicMacStartMessage(title: title, line: nil, button: retry, action: { model.retry(AudiobooksModel.booksNode) })
        }
    }

    private func grid<Tiles: View>(@ViewBuilder _ tiles: () -> Tiles) -> some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: MusicMacLibraryMetric.columnWidth), spacing: MusicMacMetric.tileGap, alignment: .top)],
                  alignment: .leading, spacing: MusicMacMetric.tileGap) { tiles() }
            .padding(.horizontal, MusicMacMetric.margin)
    }
}

/// A book: cover, title, author.
private struct MusicMacBookTile: View {
    let book: AutoNode
    let open: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: open) {
            VStack(alignment: .leading, spacing: 8) {   // token-lint: allow cover to text, as the Library tile
                Picture(url: book.artworkUrl.flatMap(URL.init(string:)), width: MusicMacLibraryMetric.columnWidth,
                        height: MusicMacLibraryMetric.columnWidth, corner: 0, symbolText: "text.book.closed", characterSize: 28)
                    .overlay { Rectangle().strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5) }   // token-lint: allow cover edge, as on the phone
                    .clipShape(RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous))
                    .opacity(hovering ? 0.85 : 1)
                VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                    Text(verbatim: book.title).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                    if let line = book.subtitle {
                        Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.captionDefault)).foregroundStyle(Theme.fontVeryQuiet).lineLimit(1)
                    }
                }
                .frame(width: MusicMacLibraryMetric.columnWidth, alignment: .leading)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .accessibilityLabel(Text(verbatim: [book.title, book.subtitle].compactMap { $0 }.joined(separator: ", ")))
    }
}

/// **One Hörbuch for the Mac** (`audiobook:<id>` node): the shared track page frame with the book's head, one Abspielen /
/// Fortsetzen button (a book has no shuffle; the core resumes from its place) and the parts in order.
struct MusicMacAudiobook: View {
    let node: String
    let back: () -> Void
    private let model = AppCore.shared.session.audiobooksModel()

    var body: some View {
        let list = model.lists[node]
        let book = model.lists[AudiobooksModel.booksNode].flatMap { _ in model.books(of: AudiobooksModel.booksNode).first { $0.id == node } }
        MusicMacTrackPage(identifier: "music-audiobook", state: state(list, book: book), back: back,
                          play: { model.play($0.id) },
                          cover: book?.artworkUrl.flatMap(URL.init(string:)))
            .task(id: node) {
                model.open(AudiobooksModel.booksNode)
                model.open(node)
                await model.observe()
            }
    }

    private func state(_ list: AutoListView?, book: AutoNode?) -> MusicMacTrackPageState<AnyView> {
        switch list?.state {
        case nil, .loading:
            return .loading
        case .ready:
            let parts = model.books(of: node).filter { $0.kind == .song }
            let rows = parts.enumerated().map { index, part in
                MusicMacTrack(id: part.id, index: index, number: index + 1, title: part.title, extra: part.subtitle,
                              duration: nil, playing: part.playing, favourite: false)
            }
            return .loaded(head: head(list, book: book, playable: !parts.isEmpty), tracks: rows)
        case .empty(let title, _):
            return .empty(head: head(list, book: book, playable: false), text: title)
        case .offline(let title, _, let retry), .error(let title, let retry):
            return .error(message: title, retryLabel: retry, retry: { model.retry(node) })
        }
    }

    private func head(_ list: AutoListView?, book: AutoNode?, playable: Bool) -> AnyView {
        let started = (book?.book).map { $0.progressSecs > 0 && !$0.finished } ?? false
        let address = book?.artworkUrl.flatMap(URL.init(string:))
        return AnyView(VStack(alignment: .leading, spacing: MusicMacAlbumMetric.headGap) {
            MusicMacPageHead(title: list?.title ?? book?.title ?? "", line: book?.subtitle, facts: "", buttons: nil) {
                Picture(url: address, width: MusicMacAlbumMetric.cover, height: MusicMacAlbumMetric.cover, corner: 0,
                        symbolText: "text.book.closed", characterSize: 44)
            }
            if playable {
                Button { model.play(node) } label: {
                    Text(verbatim: started ? String(localized: "Fortsetzen") : String(localized: "Abspielen"))
                }
                .buttonStyle(SwiftlyButtonStyle(.play, size: .regular, look: .macMusic))
                .accessibilityIdentifier("music-audiobook-play")
                .frame(maxWidth: .infinity)
            }
        })
    }
}
