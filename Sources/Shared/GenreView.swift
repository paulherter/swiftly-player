import JellyfinKit
import enum SwiftlyCore.Trouble
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// **All titles of a genre**, from the chips on the home page.
///
/// The same grid as library, search and watchlist, with the same column
/// calculation. Most recently added first: whoever taps a genre usually wants
/// what is new.
struct GenreView: View {
    let model: AppModel
    let name: String

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    /// The paged list, the same as on the Apple TV.
    @State private var list = GenreModel()
    /// Changes with watched state or watchlist elsewhere; then reload silently.
    @State private var refreshState = 0
    @State private var trouble = Trouble.unreachable
    #if os(tvOS)
    /// How far it is scrolled, for the fade and the header's scroll edge.
    ///
    /// **No feedback loop:** this header is always the same height (no value row that
    /// collapses), and what is measured is the sum of offset and top inset, which
    /// stays correct even if the inset changes. See the long reasoning in
    /// `WatchlistView`.
    @State private var offset: CGFloat = 0
    #endif

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            GeometryReader { frameRect in
                grid(columns: Theme.columns(usableNow: frameRect.size.width - 2 * Theme.margin(wide: wide),
                                             wide: wide))
            }
            if !list.loads, list.disrupted {
                // **`nil` means failed, `[]` means empty.** `model.title` returns both
                // separately, and `?? []` used to be here, discarding the difference, so a
                // network error became the statement "there is nothing in this genre".
                SwiftlyStatusPage.serverDived(model, trouble: trouble, retry: { Task { await fetch() } })
            } else if !list.loads, list.items.isEmpty {
                SwiftlyStatusPage(symbol: "tag",
                            title: "Nichts in diesem Genre",
                            text: "In diesem Genre gibt es auf deinem Server gerade keine Filme und Serien.")
            }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        // Also on watched/bookmark changes elsewhere: reload silently (no
        // placeholders, with as much as is already shown), otherwise the tile shows the
        // previous bar and checkmark.
        .task(id: "\(name)|\(refreshState)") { await fetch() }
        .catchUp(at: model.listenRefresh) { refreshState = model.listenRefresh }
        .asksWhenServerSilent(model, silent: list.waitsForServer && !(list.disrupted && !trouble.mayPass)) { await list.askAgain(page) }
    }

    private func fetch() async { await list.load(page) }

    private func loadMore() async { await list.loadMore(page) }

    private func page(_ count: Int, _ since: Int) async -> (items: [Item], total: Int)? {
        let answer = await model.titleWithNumber(genre: name, limit: count, startIndex: since)
        if answer == nil { trouble = model.lastTrouble }
        return answer
    }

    /// The count badge at the right of the header, and nothing else: "have I been through this?" is the same question for a
    /// genre as in the library. A server name does **not** belong here: only the library page shows it, because with two
    /// accounts two libraries can have the same name.
    @ViewBuilder private var countMark: some View {
        if !list.items.isEmpty { CountMark(count: max(list.total, list.items.count)) }
    }

    #if os(tvOS)
    /// `SubpageHeader` brings its own page margin, as does `BlurHeader`, so the inner one is subtracted, as in `WatchlistView`.
    /// The name comes from the server and is not translated.
    private var header: some View {
        BlurHeader(offset: offset) {
            SubpageHeader(title: name, back: { back() }) { countMark }
                .padding(.horizontal, -Theme.margin(wide: wide))
        }
    }
    #endif

    /// The first row's distance to the title. The page's former header brought `md` of it below itself; the TV's still does.
    private static var firstRowTop: CGFloat {
        #if os(tvOS)
        SwiftlyTokens.Spacing.sm
        #else
        SwiftlyTokens.Spacing.sm + SwiftlyTokens.Spacing.md
        #endif
    }

    private func grid(columns: Int) -> some View {
        ScrollView {
            // Shape first, then content, as in the library.
            if list.items.isEmpty, list.loads {
                GridPlaceholder(columns: columns)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.top, Self.firstRowTop)
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Theme.tileSpacing),
                                     count: columns),
                      alignment: .leading, spacing: Theme.gridRowGap) {
                ForEach(list.items) { item in
                    TitleLink(item) {
                        SwiftlyTile(model: model, item: item, width: nil)
                    }
                    .buttonStyle(Theme.PressButton())
                    .swiftlyZoomSource(id: item.id)
                    .tileMenu(item, model: model)
                    .onAppear {
                        guard list.solvesLoadMoreOut(item.id, columns: columns)
                        else { return }
                        Task { await loadMore() }
                    }
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, Self.firstRowTop)
            .padding(.bottom, (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg))
        }
        .scrollIndicators(.hidden)
        #if os(tvOS)
        .onScrollGeometryChange(for: CGFloat.self) {
            $0.contentOffset.y + $0.contentInsets.top
        } action: { _, new in
            let clamped = min(max(new, 0), 30)
            if clamped != offset { offset = clamped }
        }
        // The header sits as a safe-area inset, not as an overlay; the reasoning is in
        // `MainView`. In short: its top inset otherwise came from a measurement of its
        // own that feeds back into the same area.
        // The top edge is the veil's alone (the header draws it; no system shade under the status bar).
        .swiftlyTopEdgeIsOurs()
        .safeAreaInset(edge: .top, spacing: 0) { header }
        #else
        // The header of every other subpage: the big title leaves with the finger and the small one takes its place in the bar.
        // The page's own header never told it the scroll distance, so the big title stood on the posters (F-224).
        .fadingUnderSubpageHeader(title: name, back: { back() }) { countMark }
        #endif
    }
}
