import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Geladen on `DownloadedModel`**: the albums and playlists kept on this device, with what they take. Rows are the
/// Bibliothek's own (`EntityListRow`); a tap opens the album or playlist. The core decides loading / list / empty and
/// words every text; the host formats the size. "Alles entfernen" stays on the account page.
struct DownloadedScreen: View {
    let bottomClearance: CGFloat
    let back: () -> Void

    @State private var model: DownloadedModel?
    @State private var scroll = DeepScroll()
    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass

    var body: some View {
        let view = model?.view
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                Text(verbatim: view?.title ?? "")
                    .font(Theme.titleLarge)
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                    .lineLimit(3)
                    .padding(.horizontal, Theme.edgeSpacing)
                    .accessibilityAddTraits(.isHeader)
                if let view, case .loaded = view.screen {
                    Text(verbatim: [view.songs, Self.size(view.usedBytes)].joined(separator: " · "))
                        .growing(13)   // token-lint: allow quiet line under the page title
                        .foregroundStyle(Theme.fontQuiet)
                        .padding(.horizontal, Theme.edgeSpacing)
                        .padding(.top, 2)   // token-lint: allow title to line
                    if view.sortChoices.count > 1 { sortMenu(view) }
                }
                content(view)
                    .padding(.top, 12)   // token-lint: allow title to list
            }
            .musicReadColumn(wide: Theme.isWide(sizeClass))
            .padding(.bottom, bottomClearance)
        }
        .pageBounce()
        .trackDeepScroll(scroll)
        .deepPageHeader(title: view?.title, scroll: scroll, back: back) {}
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Theme.reason.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task {
            let made = AppCore.shared.session.downloadedModel()
            model = made
            made.load()
            await made.observe()
        }
    }

    @ViewBuilder
    private func content(_ view: DownloadedView?) -> some View {
        switch view?.screen {
        case nil, .loading:
            RowsPlaceholder(round: false)
        case .loaded(let rows):
            ForEach(rows, id: \.key) { row in
                EntityButton(row: row, open: { $0.open(push: push) }) {
                    SwiftlyDownloadRow(title: row.title, line: row.line ?? "") {
                        EntityArt(row: row, side: LibraryMetric.rowCover).frame(width: LibraryMetric.rowCover, height: LibraryMetric.rowCover)
                    } trailing: { EmptyView() }
                    .musicParts()
                    .padding(.horizontal, Theme.edgeSpacing)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(Text(verbatim: [row.title, row.line].compactMap { $0 }.joined(separator: ", ")))
                }
            }
        case .empty(let title, let text):
            SwiftlyStatusPage(.empty, placement: .inline, title: Text(verbatim: title), text: Text(verbatim: text),
                              look: MusicPartsA.statusLook)
        }
    }

    @Environment(\.musicSelect) private var select

    private func sortMenu(_ view: DownloadedView) -> some View {
        Button {
            select(SelectionRequest(title: "Sortieren",
                                    entries: view.sortChoices.enumerated().map { .init(id: $0.offset, label: $0.element.label, selected: $0.element.selected) },
                                    select: { model?.setSort(view.sortChoices[$0].sort) }))
        } label: {
            HStack(spacing: 5) {   // token-lint: allow sort label gap, as Bibliothek
                Text(verbatim: view.sortChoices.first(where: \.selected)?.label ?? "").growing(Theme.labelControlStep)
                Image(icon: "chevron.up.chevron.down", size: 13)
            }
            .foregroundStyle(Theme.fontVeryQuiet)
            .frame(minHeight: 44)   // token-lint: allow hit target
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyWashPressStyle(.dim))
        .accessibilityLabel(Text(verbatim: String(localized: "Sortieren") + ": " + (view.sortChoices.first(where: \.selected)?.label ?? "")))
        .padding(.horizontal, Theme.edgeSpacing)
    }

    private static func size(_ bytes: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(clamping: bytes), countStyle: .file)
    }
}
