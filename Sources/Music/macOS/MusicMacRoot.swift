import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// The places of the Mac window. Album, Artist, Bibliothek and Suche follow in the next wave.
enum MusicPlace: String, Hashable, CaseIterable {
    case start, library, search

    var label: LocalizedStringKey {
        switch self {
        case .start: "Start"
        case .library: "Bibliothek"
        case .search: "Suche"
        }
    }

    /// The same tab icons as the phone's bar (outline at rest, filled when selected).
    func glyph(selected: Bool) -> Image {
        switch self {
        case .start: Image(selected ? "icon.tab-home.fill" : "icon.tab-home")
        case .library: Image(selected ? "icon.tab-downloads.fill" : "icon.tab-downloads")
        case .search: Image(selected ? "icon.tab-search.fill" : "icon.tab-search")
        }
    }

    var shortcut: String {
        switch self {
        case .start: "⌘1"
        case .library: "⌘2"
        case .search: "⌘F"
        }
    }
}

/// **The window of Swiftly Music for the Mac:** the Player Mac's sidebar (`SwiftlyTabBar(.list)`) on the left, the place
/// on the right and the player bar (`SwiftlyMiniPlayer`, Mac mode) at the bottom edge. No account means the sign-in.
struct MusicMacRoot: View {
    private let session = AppCore.shared.session
    private let player = AppCore.shared.player
    @State private var place: MusicPlace = .start
    private let nav = MusicMacNavigator.shared
    private let ui = MusicMacPlayerUI.shared
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.openSettings) private var openSettings
    @Environment(\.scenePhase) private var scenePhase
    /// Counts the ⌘F presses, so the Suche field takes the focus again.
    @State private var searchFocus = 0
    /// The places shown at least once; they stay built.
    @State private var visited: Set<MusicPlace> = []

    var body: some View {
        Group {
            if session.isSignedIn { window } else { MusicMacSignIn(model: session.signIn) }
        }
        .background(Theme.reason.ignoresSafeArea())
        .task {
            await MusicMacProof.run()
            await MusicMacProof.shoot { route in
                let parts = route.split(separator: ":", maxSplits: 1).map(String.init)
                switch parts[0] {
                case "library": place = .library
                case "search": place = .search
                case "album" where parts.count == 2: nav.openAlbum(id: parts[1])
                case "artist" where parts.count == 2: nav.openArtist(id: parts[1])
                case "playlist" where parts.count == 2: nav.openPlaylist(id: parts[1])
                case "genre" where parts.count == 2: nav.openGenre(name: parts[1])
                case "favourites": place = .library; nav.openPinned(.favourites)
                case "downloaded": place = .library; nav.openPinned(.downloaded)
                case "outsideAlbum" where parts.count == 2: nav.openOutsideAlbum(key: parts[1])
                case "fetching": place = .library; nav.openFetching()
                case "charts": nav.openRailAll(.charts)
                case "audiobooks": place = .library; nav.openAudiobooks()
                default: break
                }
            }
        }
    }

    private var window: some View {
        VStack(spacing: 0) {
            ZStack {
                HStack(spacing: 0) {
                    sidebar
                    content
                }
                // While the full player is open it is modal: the window beneath leaves Tab, VoiceOver and Esc.
                .disabled(ui.isOpen)
                .accessibilityHidden(ui.isOpen)
                // The full player rises from the bar as a short spring; with Reduce Motion it crossfades.
                if ui.isOpen {
                    MusicMacFullPlayerHost(player: player, ui: ui, session: session)
                        .transition(reduceMotion ? .opacity : .move(edge: .bottom).combined(with: .opacity))
                        .zIndex(1)
                }
            }
            .clipped()
            // The line above the bar sits on the content's bottom edge, which is the bar's top; also starts the Sonos search.
            .overlay(alignment: .bottom) {
                if let connect = session.connect {
                    MusicMacConnectHost(connect: connect).padding(.bottom, SwiftlyTokens.Spacing.sm)
                }
            }
            MusicMacBarHost(player: player, ui: ui, session: session)
        }
        .overlay(alignment: .top) { MusicMacArrivalBanner().padding(.top, 12) }   // token-lint: allow banner edge
        .onChange(of: nav.searchRequest) { nav.clear(); place = .search; searchFocus += 1 }
        .onChange(of: scenePhase) { _, phase in session.sceneChanged(front: phase == .active) }
        .musicMacPlaylistEdit(session.playlistEditModel())
        .animation(SwiftlyMotion.resolve(ui.isOpen ? SwiftlyMotion.sheet : SwiftlyMotion.sheetExit, reduceMotion: reduceMotion), value: ui.isOpen)
        // The menu bar's Darstellung items (⌘1, ⌘2, ⌘F) arrive here.
        .onReceive(NotificationCenter.default.publisher(for: MusicMacCommand.go)) { note in
            guard let raw = note.userInfo?["place"] as? String, let target = MusicPlace(rawValue: raw) else { return }
            nav.clear()
            place = target
            if target == .search { searchFocus += 1 }
        }
    }

    private var sidebar: some View {
        let items = MusicPlace.allCases.map { item in
            SwiftlyTabItem(id: item, title: Text(item.label), glyph: item.glyph(selected: item == place),
                           shortcut: item.shortcut, identifier: "sidebar-\(item.rawValue)")
        }
        return SwiftlyTabBar(.list, sections: [SwiftlyTabSection(id: 0, items: items)], selected: place,
                             look: .app, typeface: .app,
                             topInset: CGFloat(SwiftlyDesignTokens.Desktop.spaceSidebarTop),
                             width: CGFloat(SwiftlyDesignTokens.Desktop.sizeSidebarWidth),
                             rowHeight: CGFloat(SwiftlyDesignTokens.Desktop.sizeSidebarRowHeight), focusShown: true,
                             select: { nav.clear(); place = $0 },
                             footer: { accountCircle })
    }

    /// The account circle at the bottom of the sidebar: the active person's picture, opens Einstellungen > Konto.
    @ViewBuilder private var accountCircle: some View {
        if let account = session.accounts.rows.first(where: \.active) {
            Button {
                MusicMacSettingsNav.shared.page = .konto
                openSettings()
            } label: {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    SwiftlyLoginAvatar(name: account.userName, image: account.imageUrl, size: 28)
                    Text(verbatim: account.userName).font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        .foregroundStyle(Theme.fontQuiet).lineLimit(1)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, SwiftlyTokens.Spacing.md).padding(.vertical, SwiftlyTokens.Spacing.sm)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Konto"))
            .accessibilityIdentifier("sidebar-account")
        }
    }

    /// **The places stay built under a pushed page** (the way the Player Mac keeps its root under the page stack: the root
    /// stays in the tree, only hidden, not hit and out of the accessibility tree). So going back shows the Suche text, its
    /// results, the scroll position and the Bibliothek list exactly as they were. A place is built when first shown.
    @ViewBuilder private var content: some View {
        let covered = nav.top != nil
        GeometryReader { space in
        let width = space.size.width
        ZStack {
            Theme.reason
            if visited.contains(.start) || place == .start { placeLayer(.start, covered: covered, width: width) { MusicMacStart(model: session.start) } }
            if visited.contains(.library) || place == .library {
                placeLayer(.library, covered: covered, width: width) {
                    MusicMacLibrary(
                        model: session.libraryModel(), isActive: place == .library,
                        onOpenAlbum: nav.openAlbumAction,
                        onOpenArtist: nav.openArtistAction,
                        onOpenPlaylist: nav.openPlaylistAction,
                        onOpenPinned: nav.openPinnedAction,
                        onOpenFetching: nav.openFetchingAction,
                        onOpenAudiobooks: nav.openAudiobooksAction)
                }
            }
            if visited.contains(.search) || place == .search {
                placeLayer(.search, covered: covered, width: width) {
                    MusicMacSearch(model: session.searchModel(), focusTick: searchFocus, isActive: place == .search,
                                   onOpenAlbum: nav.openAlbumAction,
                                   onOpenArtist: nav.openArtistAction,
                                   onOpenPlaylist: nav.openPlaylistAction)
                }
            }
            // Pushed pages: all stay built (scroll position kept), only the top one is hit. A push slides in from the
            // right while what lies beneath moves along by a third (as the Player Mac does); Reduce Motion crossfades.
            ForEach(Array(nav.stack.enumerated()), id: \.offset) { index, route in
                let isTop = index == nav.stack.count - 1
                page(route)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Theme.reason)
                    .opacity(isTop ? 1 : 0)
                    .animation(isTop ? nil : SwiftlyMotion.resolve(Self.hideAfterSlide, reduceMotion: reduceMotion), value: isTop)
                    .offset(x: isTop || reduceMotion ? 0 : -width * Self.beneathShift)
                    .allowsHitTesting(isTop)
                    .accessibilityHidden(!isTop)
                    .disabled(!isTop)
                    .zIndex(Double(index) + 1)
                    .transition(reduceMotion ? .opacity : .move(edge: .trailing))
            }
        }
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion), value: nav.stack.count)
        }
        .clipped()
        .onChange(of: place, initial: true) { _, new in visited.insert(new) }
        // Esc goes one page back, like the back button and ⌘[.
        .onExitCommand { nav.backInstant() }
        .background {
            Button("Zurück") { nav.backInstant() }.keyboardShortcut("[", modifiers: .command).opacity(0).allowsHitTesting(false).accessibilityHidden(true)
        }
    }

    /// How far the layer beneath a pushed page moves along (the Player Mac's third).
    private static let beneathShift: CGFloat = 0.3

    /// The covered layer disappears once the slide is over (immediately when it comes back).
    private static let hideAfterSlide = Animation.linear(duration: 0.01).delay(SwiftlyTokens.Motion.standard.response + 0.02)

    @ViewBuilder private func page(_ route: MusicMacNavigator.Route) -> some View {
            switch route {
            case .album(let id): MusicMacAlbum(albumId: id, back: nav.backAction).id(id)
            case .artist(let id): MusicMacArtist(artistId: id, back: nav.backAction, onOpenAlbum: nav.openAlbumAction, onOpenArtist: nav.openArtistAction).id(id)
            case .playlist(let id): MusicMacPlaylist(playlistId: id, back: nav.backAction, onOpenAlbum: nav.openAlbumAction, onOpenArtist: nav.openArtistAction).id(id)
            case .genre(let name): MusicMacGenre(genre: name, back: nav.backAction).id("genre-\(name)")
            case .mix(let target): MusicMacPlaylist(source: .mix(target), back: nav.backAction, onOpenAlbum: nav.openAlbumAction, onOpenArtist: nav.openArtistAction).id("mix-\(target.hashValue)")
            case .artistTop(let id, let name): MusicMacPlaylist(source: .artistTop(id: id, name: name), back: nav.backAction, onOpenAlbum: nav.openAlbumAction, onOpenArtist: nav.openArtistAction).id("top-\(id)")
            case .railAll(let kind): MusicMacRailAll(kind: kind, artistId: nil, back: nav.backAction).id("all-\(kind)")
            case .artistAlbums(let id): MusicMacRailAll(kind: .recent, artistId: id, back: nav.backAction).id("albums-\(id)")
            case .chartsAll: MusicMacChartsAll(back: nav.backAction)
            case .outsideAlbum(let key): MusicMacOutsideAlbum(key: key, back: nav.backAction).id("outside-\(key)")
            case .fetching: MusicMacFetching(back: nav.backAction)
            case .pinned(.favourites): MusicMacPlaylist(playlistId: nil, back: nav.backAction, onOpenAlbum: nav.openAlbumAction, onOpenArtist: nav.openArtistAction).id("favourites")
            case .pinned(.downloaded): MusicMacDownloaded(back: nav.backAction)
            case .audiobooks: MusicMacAudiobooks(back: nav.backAction)
            case .audiobook(let node): MusicMacAudiobook(node: node, back: nav.backAction).id(node)
            }
    }

    private func placeLayer<Page: View>(_ item: MusicPlace, covered: Bool, width: CGFloat, @ViewBuilder _ page: () -> Page) -> some View {
        let shown = item == place && !covered
        return page()
            .opacity(item == place && !covered ? 1 : 0)
            .animation(item == place && covered ? SwiftlyMotion.resolve(Self.hideAfterSlide, reduceMotion: reduceMotion) : nil, value: covered)
            .offset(x: covered && !reduceMotion ? -width * Self.beneathShift : 0)
            .allowsHitTesting(shown)
            .accessibilityHidden(!shown)
            .disabled(!shown)
    }
}

/// Reads `player.now.trackId` in its own body, so the window root does not rebuild on every `now` change.
private struct MusicMacBarHost: View {
    let player: PlayerModel
    let ui: MusicMacPlayerUI
    let session: MusicSession

    var body: some View {
        if player.now.trackId != nil { MusicMacBar(player: player, ui: ui, session: session) }
    }
}

/// The full player, shown only while a track is loaded; the track read lives here, not in the root.
private struct MusicMacFullPlayerHost: View {
    let player: PlayerModel
    let ui: MusicMacPlayerUI
    let session: MusicSession
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        // The queue can end while the player is open: it leaves like the root's close, not in one frame.
        ZStack {
            if player.now.trackId != nil {
                MusicMacFullPlayer(player: player, ui: ui, session: session)
                    .transition(reduceMotion ? .opacity : .move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.sheetExit, reduceMotion: reduceMotion), value: player.now.trackId == nil)
    }
}

/// A place that is not built yet (Bibliothek): its title in the page header's place, nothing else.
struct MusicMacPlaceholder: View {
    let title: LocalizedStringKey

    var body: some View {
        VStack(alignment: .leading) {
            Text(title)
                .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                .foregroundStyle(Theme.font)
                .padding(.horizontal, MusicMacMetric.margin)
                .padding(.top, MusicMacMetric.top)
            Spacer()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}
