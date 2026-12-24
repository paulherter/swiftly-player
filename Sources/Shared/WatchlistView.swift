import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

struct WatchlistView: View {
    let model: AppModel

    @Environment(\.wide) private var wide
    @State private var state: WatchlistModel
    /// The pill says the model's kind (the core's remembered one until the viewer picks another).
    private var genre: RememberGenre { RememberGenre.toward(art: state.genre) }
    @State private var genreListOpen = false
    /// Counter value at which the last refresh happened, see `nachholen`.
    @State private var refreshState = 0
    @State private var sortListOpen = false
    init(model: AppModel) {
        self.model = model
        _state = State(initialValue: WatchlistModel())
    }

    var body: some View {
        GeometryReader { frameRect in
            content(usableNow: frameRect.size.width - 2 * Theme.margin(wide: wide))
        }
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $genreListOpen,
                         title: "Gattung",
                         entries: RememberGenre.allCases,
                         label: { $0.label },
                         isSelected: { $0 == genre },
                         select: { state.genre = $0.art })
        }
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $sortListOpen,
                         title: "Sortieren",
                         entries: Sorting.allCases,
                         label: { $0.label },
                         isSelected: { $0 == state.sorting },
                         select: { state.sorting = $0 })
        }
        // Also on watched/bookmark changes elsewhere: reload quietly (`load`
        // refreshes without placeholders and without losing the position),
        // otherwise the tile shows stale bars and checkmarks and a removed title
        // would stay.
        .task(id: "\(state.identifier)|\(model.accountSwitch)|\(refreshState)|\(model.views.count)|\(model.viewsLoad)") {
            await state.load(model)
        }
        .catchUp(at: model.listenRefresh) { refreshState = model.listenRefresh }
        .asksWhenServerSilent(model, silent: state.waitsForServer) { await state.askAgain(model) }
    }

    @ViewBuilder
    private func content(usableNow: CGFloat) -> some View {
        let columns = Theme.columns(usableNow: usableNow, wide: wide)
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()

            framed {
            ScrollView {
                // First the shape, then the content, as in the library.
                if state.items.isEmpty, state.phase == .loading {
                    GridPlaceholder(columns: columns)
                        .padding(.horizontal, Theme.margin(wide: wide))
                        .padding(.top, SwiftlyTokens.Spacing.sm)
                        .transition(.opacity)
                }

                LazyVGrid(columns: Array(repeating: GridItem(.flexible(),
                                                             spacing: Theme.tileSpacing),
                                         count: columns),
                          alignment: .leading, spacing: Theme.gridRowGap) {
                    ForEach(state.items) { item in
                        TitleLink(item) {
                            SwiftlyTile(model: model, item: item, width: nil)
                        }
                        .buttonStyle(Theme.PressButton())
                        .swiftlyZoomSource(id: item.id)
                        .tileMenu(item, model: model)
                        .onAppear {
                            guard state.solvesLoadMoreOut(item.id, columns: columns) else { return }
                            Task { await state.loadMore(model) }
                        }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, SwiftlyTokens.Spacing.sm)
                .opacity(state.items.isEmpty ? 0 : 1)
            }
            .scrollIndicators(.hidden)
            .animation(Theme.reveal, value: state.items.isEmpty)
            .pageRefreshable { await state.load(model) }
            }

            if state.phase == .failed, state.items.isEmpty {
                // The same text as in the library, including the server address: one
                // cause, one diagnosis. Before, this too said "Nothing bookmarked yet",
                // which is simply wrong with a full watchlist.
                SwiftlyStatusPage.serverDived(model, trouble: state.trouble, retry: { Task { await state.load(model) } })
            } else if state.phase == .empty {
                // **The empty state says how to get in.** Otherwise it is a dead end: an
                // empty list that does not reveal where its content would come from.
                SwiftlyStatusPage(symbol: "bookmark",
                            title: "Noch nichts gemerkt",
                            text: "Tippe irgendwo auf das Lesezeichen. Dein Zukunfts-Ich freut sich.")
            }
        }
    }


    /// The value row under the title; the frame passes the scroll distance it collapses with when narrow, and
    /// the same row stays wide (the reasoning is at `ValueRail`).
    private func pillsRow(distance: CGFloat) -> some View {
        ValueRail(offset: distance) { values }
    }

    private var values: some View {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    AppParts.chip(genre.label, symbol: "line.3.horizontal.decrease") { genreListOpen = true }
                    AppParts.chip(state.sorting.label, symbol: "arrow.up.arrow.down") { sortListOpen = true }
                    #if os(tvOS)
                    // The count stands at the right edge, as on Filme and Serien.
                    Spacer(minLength: 12)
                    if state.total > 0 { CountMark(count: state.total).padding(.trailing, SwiftlyTokens.TV.Spacing.sm) }
                    #else
                    if state.total > 0, !wide { CountMark(count: state.total) }
                    Spacer(minLength: 12)
                    #endif
                }
    }

    /// The page frame: the iPad/iPhone tab page, or on the TV a plain column (the tab bar names the page; the value row sits
    /// under it as focusable chips).
    @ViewBuilder
    private func framed<Body: View>(@ViewBuilder _ body: @escaping () -> Body) -> some View {
        #if os(tvOS)
        VStack(alignment: .leading, spacing: 0) {
            // The page names itself (the bar only shows a bookmark), and the chips sit on the same line as on Filme.
            Text("Merkliste")
                .font(.app(size: TVSpec.detailTitle * 0.6, weight: .bold))
                .foregroundStyle(Theme.font)
                .frame(height: 56, alignment: .bottom)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, Theme.contentTop - 129 + SwiftlyTokens.TV.Spacing.md)
            pillsRow(distance: 0)
                .padding(.horizontal, Theme.margin(wide: wide))
            body()
        }
        #else
        TabPage(Text("Merkliste"), model: model, bottom: 24, order: state.identifier,
                pushed: wide ? nil : PushedTitle(title: String(localized: "Merkliste"), back: { back() }, opensPlace: true),
                glowImage: state.items.first.flatMap { model.gridTileImageURL($0) },
                trailing: { if wide, state.total > 0 { CountMark(count: state.total) } }, below: { distance in pillsRow(distance: distance) }) {
            body()
        }
        #endif
    }

    @Environment(\.dismiss) private var close
    private func back() { close() }
}
