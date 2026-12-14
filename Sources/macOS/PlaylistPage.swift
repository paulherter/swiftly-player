import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// **A video playlist as a subpage.** Template: `PlaylistView` in
/// `Sources/Shared/PlaylistPage.swift` (iPhone and iPad).
///
/// The entries stand in the playlist's order (the server keeps it); sorting or
/// filtering would undo what someone arranged, so there are neither. Back arrow in the
/// bar, name, "Abspielen" and the count, then the grid. "Abspielen" starts the first
/// entry; the player's "next episode" then walks along the list
/// (``AppModel/playlistStart(_:)``).
struct PlaylistPage: View {
    let model: AppModel
    let playlist: Item
    let art: String?
    let back: () -> Void

    @Environment(Navigator.self) private var navigator
    @Environment(PlayControls.self) private var controls
    @Environment(\.section) private var section
    @State private var core: PlaylistController?
    @State private var headerState = HeaderState()

    private var page: SwiftlyCore.PlaylistPage? { core?.page }
    private var shown: [SwiftlyCore.Tile] { page?.shown ?? [] }
    private var loads: Bool { page?.loading ?? true }
    private var disrupted: Bool { page?.disrupted ?? false }
    /// Why the load failed: the core page call threw it with its cause.
    @State private var trouble = Trouble.unreachable

    private var columns: [GridItem] {
        [GridItem(.adaptive(minimum: Theme.tileWidth, maximum: Theme.tileWidth),
                  spacing: Theme.tileSpacing, alignment: .topLeading)]
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .firstTextBaseline) {
                    // The name comes from the server and is not translated.
                    Text(verbatim: playlist.name)
                        .font(Theme.titleLarge)
                        .tracking(Theme.lockTitle)
                        .foregroundStyle(Theme.font)
                    Spacer()
                    if !shown.isEmpty { CountMark(count: Int(page?.count ?? 0)) }
                }

                HStack {
                    SwiftlyButton("Abspielen", style: .play()) { start() }
                        .frame(width: 200)
                        .disabled(shown.isEmpty || controls.prepares)
                    Spacer(minLength: 0)
                }
                .padding(.top, SwiftlyTokens.Spacing.md)

                if shown.isEmpty, loads {
                    GridPlaceholder(columns: 6, rails: 2)
                        .padding(.top, SwiftlyTokens.Spacing.xl)
                        .allowsHitTesting(false)
                }

                LazyVGrid(columns: columns, alignment: .leading, spacing: SwiftlyTokens.Spacing.page) {
                    ForEach(shown, id: \.rowKey) { tile in
                        let item = Item(rust: tile)
                        Button { navigator.openIt(.title(item), in: section) } label: {
                            SwiftlyTile(poster: tile.title,
                                         secondLine: tile.subtitle,
                                         image: tile.image.flatMap { URL(string: $0.address) },
                                         progress: item.userData?.playedPercentage.map { $0 / 100 },
                                         mark: DisplayRules.tileMark(
                                            art: item.type,
                                            seasons: item.childCount,
                                            watched: item.userData?.played,
                                            openEpisodes: item.userData?.unplayedItemCount),
                                         symbolText: item.type == "Movie" ? "film" : "tv")
                        }
                        .buttonStyle(Theme.PressButton())
                        .tileMenu(item, model: model)
                    }
                }
                .padding(.top, SwiftlyTokens.Spacing.xl)

                if shown.isEmpty, !loads {
                    if disrupted {
                        SwiftlyStatusPage.serverDived(model, trouble: trouble, retry: { Task { await load() } })
                            .padding(.top, SwiftlyTokens.Size.desktopHeaderGap)
                    } else {
                        SwiftlyStatusPage(
                            symbol: "tray",
                            title: "Hier ist noch nichts",
                            text: "Sobald in dieser Wiedergabeliste etwas liegt, taucht es hier auf.",
                            quiet: ("Aktualisieren", { Task { await load() } }))
                            .padding(.top, SwiftlyTokens.Size.desktopHeaderGap)
                    }
                }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.contentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        .lookGlow()
        .scrollIndicators(.never)
        .overlay(alignment: .top) {
            StateBar(title: "", name: playlist.name, state: headerState, back: back)
        }
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, new in
            headerState.offset = new
        }
        .task(id: "\(playlist.id)|\(model.accountSwitch)|\(model.listenRefresh)") { await load() }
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
        controls.launch(first)
    }
}
