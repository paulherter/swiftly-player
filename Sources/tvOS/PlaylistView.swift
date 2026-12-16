import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// **A video playlist as a page.** Template: `PlaylistView` in
/// `Sources/Shared/PlaylistPage.swift` (iPhone and iPad).
///
/// The entries stand in the playlist's order (the server keeps it); sorting or
/// filtering would undo what someone arranged, so there are neither. Name on top,
/// "Abspielen" and the count in the capsule row, then the grid. "Abspielen" starts the
/// first entry; the player's "next episode" then walks along the list
/// (``AppModel/playlistStart(_:)``).
struct PlaylistView: View {
    let model: AppModel
    let playlist: Item
    let art: String?

    @Environment(\.playRequest) private var play
    @State private var core: PlaylistController?
    @State private var prepares = false
    @FocusState private var atTitle: String?
    @State private var lastAtTitle: String?

    private var shown: [SwiftlyCore.Tile] { core?.page.shown ?? [] }
    private var loads: Bool { core?.page.loading ?? true }
    private var disrupted: Bool { core?.page.disrupted ?? false }
    /// Why the load failed: the core page call threw it with its cause.
    @State private var trouble = Trouble.unreachable

    private var columns: [GridItem] {
        Array(repeating: GridItem(.flexible(), spacing: Theme.gridColumn),
              count: Theme.gridColumns)
    }

    var body: some View {
        ZStack {
            if loads {
                // No grey grid while loading: the titles fade in when they are there.
                Color.clear
                    .padding(.horizontal, Theme.edgePage)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .padding(.top, Theme.gridTop)
                    .transition(.opacity)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: Theme.capsuleRailPadding) {
                        // The name comes from the server and is not translated.
                        RailTitle(name: playlist.name)
                            .padding(.horizontal, Theme.edgePage)
                        controls
                        if shown.isEmpty { empty } else { lattice }
                    }
                    .padding(.top, Theme.headerOffsetDetail + 40 - Theme.edgeTop)
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                }
                .scrollIndicators(.hidden)
                .lookGlow()
                .defaultFocus($atTitle, lastAtTitle,
                              priority: lastAtTitle == nil ? .automatic : .userInitiated)
                .onChange(of: atTitle) { _, now in
                    if let now { lastAtTitle = now }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.reason.ignoresSafeArea())
        .ignoresSafeArea(edges: .horizontal)
        .animation(Theme.reveal, value: loads)
        .task(id: "\(playlist.id)|\(model.accountSwitch)|\(model.listenRefresh)") { await load() }
    }

    private var controls: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
            Button { start() } label: {
                Text("Abspielen")
            }
            .buttonStyle(.tvCapsule(leading: Image(icon: "play.fill")))
            .disabled(shown.isEmpty || prepares)
            Spacer(minLength: 40)
            if !shown.isEmpty {
                Text("\(shown.count) Titel")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
            }
        }
        .frame(height: Theme.chipHeight)
        .focusSection()
        .padding(.horizontal, Theme.edgePage)
    }

    private var lattice: some View {
        LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.latticeRow) {
            ForEach(shown, id: \.rowKey) { tile in
                let item = Item(rust: tile)
                NavigationLink(value: item) {
                    SwiftlyTile(image: tile.image.flatMap { URL(string: $0.address) },
                                 title: tile.title,
                                 progress: item.userData?.playedPercentage.map { $0 / 100 },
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
                .focused($atTitle, equals: item.id)
            }
        }
        .padding(.horizontal, Theme.edgePage)
        .scrollClipDisabled()
    }

    @ViewBuilder
    private var empty: some View {
        if disrupted {
            SwiftlyStatusPage.serverDived(model, trouble: trouble, retry: { Task { await load() } })
            .frame(height: 500)
        } else {
            SwiftlyStatusPage(
                symbol: "tray",
                title: "Hier ist noch nichts",
                text: "Sobald in dieser Wiedergabeliste etwas liegt, taucht es hier auf.",
                primary: ("Aktualisieren", { Task { await load() } }))
            .frame(height: 500)
        }
    }

    private func load() async {
        if core == nil { core = try? AppCore.shared.playlist(session: model.session, playlist: playlist, art: art) }
        do {
            try await core?.load()
            trouble = .unreachable
        } catch {
            trouble = Trouble(error)
        }
    }

    /// From the first entry on; the rest follows through the player's "next episode".
    private func start() {
        guard core?.start() != nil, let first = model.playlistStart(shown.map { Item(rust: $0) }) else { return }
        PlayRequest.start(first, freshValue: true,
                          model: model, prepares: $prepares,
                          missing: { TileRequest.shared.message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                          play: { play.wrappedValue = $0 })
    }
}
