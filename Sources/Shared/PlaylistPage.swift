import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

// MARK: - Playlists

/// **The playlist page is a collection page without sorting.**
///
/// The entries stand in the playlist's order (the server keeps it); sorting or
/// filtering would undo what someone arranged. Header, back arrow and grid are those
/// of ``CollectionView``. Next to the count sits "Abspielen": it starts the first
/// entry, and the player's "next episode" then walks along the list
/// (``AppModel/playlistStart(_:)``).
struct PlaylistView: View {
    let model: AppModel
    let playlist: Item
    let art: String?

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var core: PlaylistController?
    @State private var offset: CGFloat = 0
    /// The finger's path for the title: the big one leaves with it and the small one takes its place in the bar. Only the
    /// title reads it. Without it the big title stood on the posters (F-224).
    @State private var titleTravel = ScrollDistance()
    @State private var prepares = false
    #if os(tvOS)
    /// The TV presents the player once, at the root (`playRequest` in the environment).
    @Environment(\.playRequest) private var playTV
    private func startPlay(_ r: PlayRequest) { playTV.wrappedValue = r }
    #else
    @State private var play: PlayRequest?
    private func startPlay(_ r: PlayRequest) { play = r }
    #endif
    @State private var message: String?

    /// What this section shows: movies in "Movies", episodes in "Series"; without a
    /// section (search, watchlist) everything.
    private var shown: [SwiftlyCore.Tile] { core?.page.shown ?? [] }
    private var loads: Bool { core?.page.loading ?? !failedOpen }
    private var disrupted: Bool { failedOpen || (core?.page.disrupted ?? false) }
    /// No session, so the core could not even be opened: say so instead of loading forever.
    @State private var failedOpen = false
    /// Why the load failed: the core page call threw it with its cause.
    @State private var trouble = Trouble.unreachable

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            GeometryReader { frameRect in
                grid(columns: Theme.columns(usableNow: frameRect.size.width - 2 * Theme.margin(wide: wide),
                                             wide: wide))
            }
            if disrupted {
                SwiftlyStatusPage.serverDived(model, trouble: trouble, retry: { Task { await load() } })
            } else if shown.isEmpty, !loads {
                SwiftlyStatusPage(symbol: "tray",
                           title: "Hier ist noch nichts",
                           text: "Sobald in dieser Wiedergabeliste etwas liegt, taucht es hier auf.",
                           quiet: ("Aktualisieren", { Task { await load() } }))
            }
            if let message {
                SwiftlyToast(text: message) { self.message = nil }
            }
        }
        .toolbar(.hidden, for: .navigationBar)
        #if !os(tvOS)
        .background(SwipeBack())
        #endif
        #if !os(tvOS)
        .playerCover(item: $play) { wish in
            PlayerScreen(model: model, item: wish.item,
                         plan: wish.plan, startAt: wish.startAt)
        }
        #endif
        .catchUp(at: model.listenRefresh) { Task { await load() } }
        .task(id: "\(playlist.id)|\(model.accountSwitch)") { await load() }
    }

    private func load() async {
        if core == nil { core = try? AppCore.shared.playlist(session: model.session, playlist: playlist, art: art) }
        failedOpen = core == nil
        do {
            try await core?.load()
            trouble = .unreachable
        } catch {
            trouble = Trouble(error)
        }
    }

    private var header: some View {
        BlurHeader(offset: offset) {
            VStack(alignment: .leading, spacing: 0) {
                ScrollingSubpageHeader(title: playlist.name, back: { back() }, distance: titleTravel, bottom: 0) {
                    if wide, !shown.isEmpty { CountMark(count: shown.count) }
                }
                .padding(.horizontal, -Theme.margin(wide: wide))
                ValueRail(offset: offset) { controls }
            }
        }
    }

    private var controls: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            AppParts.chip(String(localized: "Abspielen"), symbol: "play.fill") { start() }
                .disabled(shown.isEmpty || prepares)
            Spacer(minLength: 8)
            if !wide, !shown.isEmpty { CountMark(count: shown.count) }
        }
        .frame(minHeight: Theme.pillMinHeight)
        #if os(tvOS)
        .padding(.bottom, SwiftlyTokens.TV.Spacing.md)
        // A press up from any tile in the row below finds the play chip, not only from the tile under it.
        .focusSection()
        #endif
    }

    /// From the first entry on; the rest follows through the player's
    /// "next episode".
    private func start() {
        guard core?.start() != nil, let first = model.playlistStart(shown.map { Item(rust: $0) }) else { return }
        Theme.jerk(.medium)
        PlayRequest.start(first, freshValue: true,
                          model: model, prepares: $prepares,
                          missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                          play: { startPlay($0) })
    }

    private func grid(columns: Int) -> some View {
        ScrollView {
            if shown.isEmpty, loads {
                GridPlaceholder(columns: columns)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.top, SwiftlyTokens.Spacing.sm)
                    .transition(.opacity)
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Theme.tileSpacing),
                                     count: columns),
                      alignment: .leading, spacing: Theme.gridRowGap) {
                ForEach(shown, id: \.rowKey) { tile in
                    let item = Item(rust: tile)
                    TitleLink(item) {
                        SwiftlyTile(model: model, item: item, width: nil, coreLook: RustTileLook(tile))
                    }
                    .buttonStyle(Theme.PressButton())
                    .swiftlyZoomSource(id: item.id)
                    .tileMenu(item, model: model)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, SwiftlyTokens.Spacing.sm)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            .opacity(shown.isEmpty ? 0 : 1)
        }
        .scrollIndicators(.hidden)
        .animation(Theme.reveal, value: shown.isEmpty)
        .scrollDistance {
            let clamped = min(max($0, 0), Theme.valueRailsDistance)
            if clamped != offset { offset = clamped }
            titleTravel.setDown($0, until: SwiftlyHeaderTheme.stackedTravel)
        }
        .pointerCalm()
        // The top edge is the veil's alone (the header draws it; no system shade under the status bar).
        .swiftlyTopEdgeIsOurs()
        .modifier(SubpageTitleRest())
        .safeAreaInset(edge: .top, spacing: 0) { header }
    }
}
