import SwiftlyDesign
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **One Hörbuch** on the core's `audiobook:<id>` list: the album page's centred head (cover, title, author, the cover's
/// tint as a wash), one Abspielen button (a book has no shuffle) and the parts in order. A tap on a part starts the book
/// from that part. Loading / empty / offline / error come from the core. A book that was started (`AutoBook`: progress,
/// not finished) says Fortsetzen; the core plays it from its place.
///
/// Feel (ui-gefuehl): rows press with `PressRow`, the wash fades in when the tint exists, a play tap only starts playback.
struct AudiobookScreen: View {
    /// `audiobook:<id>`.
    let node: String
    let bottomClearance: CGFloat
    let back: () -> Void

    @State private var scroll = DeepScroll()
    @State private var feeder = CoverTintFeeder.shared
    @Environment(\.horizontalSizeClass) private var sizeClass
    private let model = AppCore.shared.session.audiobooksModel()

    var body: some View {
        let list = model.lists[node]
        let book = model.lists[AudiobooksModel.booksNode].flatMap { _ in model.books(of: AudiobooksModel.booksNode).first { $0.id == node } }
        let tint = feeder.tint(for: node)
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            ScrollView {
                VStack(spacing: 0) { content(list, book: book) }
                    .musicReadColumn(wide: Theme.isWide(sizeClass))
                    .padding(.bottom, bottomClearance)
                    .deepWash(scroll, fill: tint.map { Color(rgb: $0.headerTop) } ?? .clear) { AlbumWash(tint: tint) }
            }
            .pageBounce()
            .trackDeepScroll(scroll)
            .deepPageHeader(title: list?.title ?? book?.title, scroll: scroll, back: back) {}
        }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task(id: node) {
            // The book's own card (cover, author) comes from the list of books; the parts from its own node.
            model.open(AudiobooksModel.booksNode)
            model.open(node)
            await model.observe()
        }
    }

    @ViewBuilder
    private func content(_ list: AutoListView?, book: AutoNode?) -> some View {
        switch list?.state {
        case nil, .loading:
            AlbumPlaceholder()
        case .ready:
            let parts = model.books(of: node).filter { $0.kind == .song }
            head(list, book: book, playable: !parts.isEmpty)
            LazyVStack(spacing: 0) {
                ForEach(Array(parts.enumerated()), id: \.element.id) { index, part in
                    Button { model.play(part.id) } label: { BookPartRow(index: index + 1, part: part) }
                        .buttonStyle(Theme.PressRow())
                }
            }
            .padding(.top, 14)   // token-lint: allow head to list, 20 minus the row's own air
        case .empty(let title, _):
            head(list, book: book, playable: false)
            Text(verbatim: title)
                .growing(Theme.categoryLargeStep)
                .foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center)
                .padding(.horizontal, Theme.edgeSpacing)
                .padding(.top, 40)   // token-lint: allow empty line under the head
        case .offline(let title, _, let retry), .error(let title, let retry):
            PageMessage(title: title, button: retry, action: { model.retry(node) })
                .padding(.top, 80)   // token-lint: allow optical centre of an empty page
        }
    }

    private func head(_ list: AutoListView?, book: AutoNode?, playable: Bool) -> some View {
        VStack(spacing: AlbumMetric.headGap) {
            Group {
                if let book {
                    BookCover(node: book, side: AlbumMetric.cover)
                } else {
                    SwiftlySkeleton(corner: 0, fill: Theme.area).frame(width: AlbumMetric.cover, height: AlbumMetric.cover)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: AlbumMetric.coverCorner, style: .continuous))
            .pageCoverFinish()
            VStack(spacing: AlbumMetric.textGap) {
                Text(verbatim: list?.title ?? book?.title ?? "")
                    .font(Theme.rail)
                    .tracking(Theme.lockSection)
                    .foregroundStyle(Theme.font)
                    .multilineTextAlignment(.center)
                    .lineLimit(3)
                    .accessibilityAddTraits(.isHeader)
                if let author = book?.subtitle {
                    Text(verbatim: author)
                        .growing(Theme.bodyLargeStep)
                        .foregroundStyle(Theme.accent)
                        .multilineTextAlignment(.center)
                        .lineLimit(2)
                }
            }
            if playable {
                let started = (book?.book).map { $0.progressSecs > 0 && !$0.finished } ?? false
                Button { model.play(node) } label: {
                    Text(verbatim: started ? String(localized: "Fortsetzen") : String(localized: "Abspielen"))
                }
                    .buttonStyle(SwiftlyButtonStyle(.play, look: .music))
            }
        }
        .padding(.top, AlbumMetric.headTop)
        .padding(.horizontal, Theme.edgeSpacing)
        .frame(maxWidth: .infinity)
    }
}

/// A part of a book: its number, title and the quiet line the core gives it; the playing part in the accent.
private struct BookPartRow: View {
    let index: Int
    let part: AutoNode

    var body: some View {
        HStack(spacing: AlbumMetric.rowGap) {
            Group {
                if part.playing {
                    Image(icon: "waveform", size: 16).font(Theme.glyphControlSmall).foregroundStyle(Theme.accent)
                } else {
                    Text(verbatim: "\(index)").growing(Theme.captionDefaultStep).monospacedDigit().lineLimit(1).minimumScaleFactor(0.5).foregroundStyle(Theme.fontVeryQuiet)
                }
            }
            .frame(width: AlbumMetric.numberWidth)
            VStack(alignment: .leading, spacing: 2) {   // token-lint: allow draft 8 title to line
                Text(verbatim: part.title)
                    .growing(Theme.bodyLargeStep)
                    .foregroundStyle(part.playing ? Theme.accent : Theme.font)
                    .lineLimit(2)
                if let line = part.subtitle {
                    Text(verbatim: line).growing(Theme.captionDefaultStep).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, Theme.edgeSpacing)
        .frame(minHeight: AlbumMetric.rowHeight)
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [part.title, part.subtitle].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityAddTraits(part.playing ? .isSelected : [])
    }
}
