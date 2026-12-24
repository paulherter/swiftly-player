import JellyfinKit
import enum SwiftlyCore.Trouble
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// All titles of a genre, from the chips on the home page. Same grid and column count as the library. Most recently added first: opening a genre usually means looking for what is new.
struct GenreView: View {
    let model: AppModel
    let name: String

    /// The same paged list as on the iPhone (`GenreModel`).
    @State private var state = GenreModel()
    @State private var trouble = Trouble.unreachable

    private var columns: [GridItem] {
        Array(repeating: GridItem(.flexible(), spacing: Theme.gridColumn),
              count: Theme.gridColumns)
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                // The name comes from the server and is not translated.
                RailTitle(name: name)
                    .padding(.horizontal, Theme.edgePage)
                    .padding(.top, Theme.headerOffsetDetail + 40)
                    .padding(.bottom, Theme.titleSpacing)

                LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.latticeRow) {
                    ForEach(state.items) { item in
                        NavigationLink(value: item) {
                            SwiftlyTile(image: model.imageURL(for: item, maxHeight: 600,
                                                              portrait: true),
                                         title: item.name,
                                         progress: item.userData?.playedPercentage
                                             .map { $0 / 100 },
                                         withUnderRow: false,
                                         mark: DisplayRules.tileMark(
                                            art: item.type,
                                            seasons: item.childCount,
                                            watched: item.userData?.played,
                                            openEpisodes: item.userData?.unplayedItemCount),
                                         symbolText: item.tileCharacter)
                        }
                        .buttonStyle(TileStyle())
                        .tileMenu(item, model: model)
                        // As in the library: the next page is there before focus reaches the bottom.
                        .onAppear {
                            guard state.solvesLoadMoreOut(item.id, columns: Theme.gridColumns) else { return }
                            Task { await loadMore() }
                        }
                    }
                }
                .padding(.horizontal, Theme.edgePage)

                // A failed "load more" is not an end, as in the library.
                if state.stillMorePresent, state.moreFailed {
                    Button("Erneut versuchen") { Task { await loadMore() } }
                        .frame(maxWidth: .infinity)
                        .padding(.top, SwiftlyTokens.TV.Spacing.xs)
                }
            }
            .padding(.bottom, Theme.completionPadding)
        }
        .scrollIndicators(.hidden)
        .lookGlow()
        .ignoresSafeArea()
        .overlay {
            if state.loads {
                // No loading ring; the grid stands in its final shape, as in library, saved list and search. This page was the only genre version that showed a black screen while loading.
                // No grey grid while loading: the titles fade in when they are there.
                Color.clear
                    .padding(.horizontal, Theme.edgePage)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .padding(.top, Theme.barBottom + 90)
                    .transition(.opacity)
            } else if state.disrupted {
                // Disturbed is not empty: a server that does not answer must not read as "nothing in this genre". Same text as the library.
                SwiftlyStatusPage.serverDived(model, trouble: trouble, retry: { Task { await load() } })
            } else if state.items.isEmpty {
                // A way out, not a dead-end sign.
                SwiftlyStatusPage(symbol: "tag", title: "Nichts in diesem Genre",
                            text: "In diesem Genre gibt es auf deinem Server gerade keine Filme und Serien.",
                            primary: ("Aktualisieren", { Task { await load() } }))
            }
        }
        .animation(Theme.reveal, value: state.loads)
        .task(id: name) { await load() }
        .asksWhenServerSilent(model, silent: state.waitsForServer && !(state.disrupted && !trouble.mayPass)) { await state.askAgain(page) }
        // Seen/saved elsewhere: reload quietly, the list stays.
        .onChange(of: model.pagesRefresh) { _, _ in Task { await load() } }
    }

    private func load() async { await state.load(page) }

    private func loadMore() async { await state.loadMore(page) }

    private func page(_ count: Int, _ since: Int) async -> (items: [Item], total: Int)? {
        let answer = await model.titleWithNumber(genre: name, limit: count, startIndex: since)
        if answer == nil { trouble = model.lastTrouble }
        return answer
    }
}
