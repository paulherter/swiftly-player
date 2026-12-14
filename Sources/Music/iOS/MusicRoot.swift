import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// The root of Swiftly Music: the Player's bottom bar (`NavBar`, `Region`) over three places, the mini
/// player above it and the Wiedergabe sheet over everything (A3). Start, Bibliothek and Suche are placeholders until their screens exist.
///
/// Feel (ui-gefuehl): switching places is a frequent action, so the content changes at once and
/// the bar gives the press feedback (`Theme.PressButton`). The place pulls in a notch through
/// `areaContent()`, the same short ease the Player uses. No launch curtain, no wordmark: the
/// app opens straight into the first place.
struct MusicRoot: View {
    /// The session decides what stands here: no account means the sign-in screen, an account means the places.
    private let session = AppCore.shared.session
    @Environment(\.scenePhase) private var scenePhase
    @State private var selection: Region = .start
    /// The places seen at least once: a place is mounted on its first visit, not at launch, and then stays mounted
    /// (its scroll position and page stack stay); until then it costs no layout, no observing, no timers.
    @State private var visited: Set<Region> = [.start]
    @State private var sheet = SheetState()
    /// Candidate B (`MusicPlayerZoom`): the system's zoom cover, its always-open state and the mini player as source.
    @State private var zoomSheet = SheetState(pinnedOpen: true)
    @State private var zoomOpen = false
    @Namespace private var zoomNamespace
    /// What the player model plays (`nil` while the queue is empty).
    private let player = AppCore.shared.nowPlaying
    /// DEBUG previews only (launch arguments `-SheetScript` / `-DebugSongs`): the stand-in source of A3/A4.
    @State private var preview: NowPlayingSource? = MusicRoot.makePreview()
    /// The Start place's stack: an album or a rail's full list on top of Start.
    @State private var startPath: [MusicRoute] = []
    /// The stacks of Bibliothek and Suche: albums (and, next step, playlists and artists) open on top of them.
    @State private var libraryPath: [MusicRoute] = []
    @State private var searchPath: [MusicRoute] = []
    /// The open choice list (sort order) and whether its sheet stands; the request stays while the sheet slides out.
    @State private var request: SelectionRequest?
    @State private var requestOpen = false
    @State private var searchFocusTick = 0
    /// Suche's term and focus: the page shows the results, the root draws the field above the bar's blur.
    @State private var searchInput = MusicSearchInput()
    /// A text field or text view is editing (hardware keyboard): Space and friends then belong to it.
    @State private var textEditing = false
    /// "Cover im Player" (Einstellungen): read here so the sheet's geometry follows the choice at once.
    @AppStorage(PlayerCover.key) private var coverStyle = PlayerCover.framedValue
    /// iPad: the bar, the mini player and the Wiedergabe stand in a centred column (the Player's iPad rule: regular width and a roomy device).
    @Environment(\.horizontalSizeClass) private var widthClass
    private var wide: Bool { Theme.isWide(widthClass) }

    #if DEBUG || SWIFTLY_PROBE
    /// `-SheetStandIn 1` (measurement runs): the stand-in source is the only source, so two runs of one build show the same
    /// pixels (the restored queue's real source would take over ~0.4 s after launch and bring its cover ~3 s later).
    private static let standInOnly = UserDefaults.standard.bool(forKey: "SheetStandIn")
    private var now: NowPlayingSource? { Self.standInOnly ? preview : (player.source ?? preview) }
    #else
    private var now: NowPlayingSource? { player.source ?? preview }
    #endif

    /// Einstellungen is open on the place that shows (its subpages are pushed on top of it, so the route stays).
    private var settingsOpen: Bool {
        switch selection {
        case .start: startPath.last == .settings
        case .library: libraryPath.last == .settings
        case .search: searchPath.last == .settings
        default: false
        }
    }

    /// The tab bar and the mini player go away on the pushed Einstellungen page (and the pages pushed from it): the
    /// page lies over them, like the Player's settings.
    private var barHidden: Bool { settingsOpen || deepPageOpen }

    /// the mini player stays on every pushed page (album, artist, ...), else nobody sees what plays; it
    /// sinks to where the bar was. Only Einstellungen lies over it.
    private var miniHidden: Bool { settingsOpen }

    /// Rule G11: any page pushed on the shown place's stack hides the bar (the mini player stays, see `miniHidden`);
    /// the tab roots keep both.
    private var deepPageOpen: Bool {
        switch selection {
        case .start: return !startPath.isEmpty
        case .library: return !libraryPath.isEmpty
        case .search: return !searchPath.isEmpty
        default: return false
        }
    }

    private static func makePreview() -> NowPlayingSource? {
        #if DEBUG || SWIFTLY_PROBE
        let defaults = UserDefaults.standard
        guard defaults.string(forKey: "SheetScript") != nil || defaults.string(forKey: "DebugSongs") != nil else { return nil }
        // Record the launch passes too (the first open is judged against what the launch layout still does).
        FrameMeter.shared.install()
        SheetProbe.mark("launch root-init")
        return DebugNowPlaying.make()
        #else
        nil
        #endif
    }

    /// The places show once an account is signed in; a DEBUG preview source (`-SheetScript`) shows them without one.
    private var showsPlaces: Bool {
        #if DEBUG || SWIFTLY_PROBE
        session.isSignedIn || preview != nil
        #else
        session.isSignedIn
        #endif
    }

    var body: some View {
        Group {
            if showsPlaces {
                places
            } else {
                SignInScreen(model: session.signIn)
                    .preferredColorScheme(.dark)
            }
        }
        .musicMenuSheetLook()
        #if DEBUG
        .task {
            MusicHitchLog.startIfRequested()
            await MusicProof.run(select: { selection = $0 }) { startPath.append($0) }
        }
        #endif
    }

    /// Hardware keyboard (iPad): invisible buttons that carry the shortcuts, no animation. They call the same methods the
    /// on-screen buttons call.
    private var keyboardShortcuts: some View {
        ZStack {
            if let now {
                Button("Wiedergabe oder Pause") { now.togglePlay() }
                    .keyboardShortcut(.space, modifiers: [])
                    .disabled(textEditing)
                Button("Nächster Titel") { now.next() }
                    .keyboardShortcut(.rightArrow, modifiers: .command)
                    .disabled(textEditing)
                Button("Vorheriger Titel") { now.previous() }
                    .keyboardShortcut(.leftArrow, modifiers: .command)
                    .disabled(textEditing)
            }
            Button("Suchen") { selection = .search; searchFocusTick += 1 }
                .keyboardShortcut("f", modifiers: .command)
                .disabled(sheet.phase == .open)
            Button("Zurück") { goBack() }
                .keyboardShortcut("[", modifiers: .command)
                .disabled(sheet.phase == .open)
        }
        .onReceive(NotificationCenter.default.publisher(for: UITextField.textDidBeginEditingNotification)) { _ in textEditing = true }
        .onReceive(NotificationCenter.default.publisher(for: UITextField.textDidEndEditingNotification)) { _ in textEditing = false }
        .onReceive(NotificationCenter.default.publisher(for: UITextView.textDidBeginEditingNotification)) { _ in textEditing = true }
        .onReceive(NotificationCenter.default.publisher(for: UITextView.textDidEndEditingNotification)) { _ in textEditing = false }
        .frame(width: 0, height: 0)
        .opacity(0)
        .accessibilityHidden(true)
    }

    /// Pops the page on top of the shown place's stack (nothing at a tab root).
    private func goBack() {
        switch selection {
        case .start: if !startPath.isEmpty { startPath.removeLast() }
        case .library: if !libraryPath.isEmpty { libraryPath.removeLast() }
        case .search: if !searchPath.isEmpty { searchPath.removeLast() }
        default: break
        }
    }

    private var places: some View {
        GeometryReader { proxy in
            let _ = SheetProbe.body("MusicRoot.places")
            let geo = SheetGeometry(size: proxy.size, insets: proxy.safeAreaInsets, barHeight: barHidden || wide ? 0 : Theme.stripHeight,
                                    borderless: coverStyle == PlayerCover.borderlessValue, wide: wide,
                                    railInset: SwiftlyTabTheme.railWidth)
            HStack(spacing: 0) {
                // iPad: the Player's rail (`SwiftlyTabBar(.rail)`) on the leading edge instead of the bottom bar; it stays on
                // pushed pages, like the Player's sidebar. The account circle stays in each page's header.
                if wide {
                    MusicRail(sheet: sheet, selected: $selection)
                        .ignoresSafeArea(.keyboard)
                }
                ZStack {
                    Theme.reason.ignoresSafeArea()
                    ForEach(Region.visibleOnes(downloads: false).filter { visited.contains($0) || $0 == selection }) { place in
                        placeView(place)
                            .environment(\.sectionActive, place == selection)
                            .opacity(place == selection ? 1 : 0)
                            .allowsHitTesting(place == selection)
                            .modifier(PlaceHiddenWhenOpen(sheet: sheet, elsewhere: place != selection))
                    }
                }
            }
            // The mini player above the tab bar; the bar travels down while the sheet opens (old
            // `Leistenfahrt`) and the real mini player steps back while the card stands in its place.
            .onChange(of: selection, initial: true) { _, place in visited.insert(place) }
            .overlay(alignment: .bottom) {
                VStack(spacing: 0) {
                    if let now, !miniHidden {
                        MiniPlayer(now: now, sheet: sheet, openZoom: MusicPlayerZoom.on ? { zoomOpen = true } : nil)
                            .modifier(MusicPlayerZoomSource(namespace: zoomNamespace))
                            .frame(maxWidth: wide ? SheetGeometry.wideMiniWidth : .infinity)
                            .padding(.horizontal, SheetGeometry.miniSide)
                            .padding(.bottom, SheetGeometry.miniAboveBar)
                            // iPad: centred over the page, not over the rail.
                            .padding(.leading, wide ? SwiftlyTabTheme.railWidth : 0)
                            .transition(.opacity)
                            // The bar's edge blur hangs about 200 pt up from the screen edge and is drawn after the pill,
                            // so without this it lay over the pill and blurred its title and glyphs.
                            .zIndex(1)
                    }
                    // Einstellungen is a pushed subpage: no tab bar, like the Player's settings.
                    if !barHidden && !wide {
                        // The package bar fills its host's height (its keyboard guard); in this stack it would push the
                        // mini player up under the clock. Its own height only: the stack above already hangs on the bottom edge.
                        BarSlot(sheet: sheet, selected: $selection)
                            .frame(maxWidth: wide ? SheetGeometry.wideMiniWidth : .infinity)
                            .fixedSize(horizontal: false, vertical: true)
                            .transition(Theme.motionReduced ? .opacity : .move(edge: .bottom).combined(with: .opacity))
                    }
                }
                .animation(Theme.motionReduced ? nil : .spring(response: 0.4, dampingFraction: 1), value: barHidden)   // token-lint: allow the push zoom's pace
                .animation(Theme.motionReduced ? nil : .spring(response: 0.4, dampingFraction: 1), value: miniHidden)   // token-lint: allow the push zoom's pace
                .frame(maxHeight: .infinity, alignment: .bottom)
                .ignoresSafeArea(.keyboard, edges: .bottom)
            }
            // Suche's field, after the bar and its edge blur so its words stay sharp; it follows the keyboard, the stack above does not.
            .overlay(alignment: .bottom) {
                let shown = selection == .search && searchPath.isEmpty && !settingsOpen
                ZStack(alignment: .bottom) {
                    if shown {
                        MusicSearchFieldHost(input: searchInput, model: session.searchModel(), bottomClearance: placeClearance, wide: wide)
                            .transition(.opacity)
                    }
                }
                .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.2), value: shown)
            }
            .overlay {
                if let now, !MusicPlayerZoom.on {
                    NowPlayingSheet(sheet: sheet, now: now, geo: geo)
                        .ignoresSafeArea()
                }
            }
            .modifier(MusicPlayerZoomCover(open: $zoomOpen, sheet: zoomSheet, now: now, geo: geo, namespace: zoomNamespace))
            // The Player's own choice sheet (sort order), above the bar and the mini player. Always attached, never in an `if`.
            .overlay {
                SwiftlySheet(opened: $requestOpen,
                               title: LocalizedStringKey(request?.title ?? ""),
                               entries: request?.entries ?? [],
                               label: { $0.label },
                               isSelected: { $0.selected },
                               select: { request?.select($0.id) })
                    .ignoresSafeArea()
            }
            // "Abspielen auf" over everything, the Wiedergabe sheet included; a notice (a device did not react)
            // floats above the mini player.
            .overlay {
                if let connect = session.connect {
                    DeviceSheetHost(state: AppCore.shared.deviceSheet, connect: connect, session: session)
                        .ignoresSafeArea()
                    SonosHostView(connect: connect)
                        .ignoresSafeArea()
                }
            }
            // Zu Playlist hinzufügen, name question, confirm, note: above everything but the device sheet.
            .overlay { PlaylistEditHost(model: session.playlistEditModel()) }
            // Short notices sit under the clock, like the toast (`SwiftlyToast`, placement .top): never over the tab bar or the mini player.
            .overlay(alignment: .top) {
                ArrivalBanner()
                    .padding(.top, SwiftlyTokens.Size.toastEdgeTop)
            }
            .overlay(alignment: .top) {
                if let connect = session.connect {
                    ConnectNoticeBar(connect: connect)
                        .padding(.top, SwiftlyTokens.Size.toastEdgeTop)
                }
            }
            .onChange(of: geo, initial: true) { _, new in sheet.travel = new.travel }
            // The source went away (the queue ran empty, a mirrored device stopped): the sheet has nothing to show, so
            // the state machine closes at once; otherwise it stays `.open` with the bar pushed down and the places hidden.
            .onChange(of: now == nil) { _, gone in if gone { sheet.send(.sourceGone); zoomOpen = false } }
            // The position clock runs only while the sheet (the only place that shows the position) stands and the app is in front.
            .task(id: (sheet.stage || zoomOpen) && scenePhase == .active) {
                guard sheet.stage || zoomOpen, scenePhase == .active else { return }
                await player.clock()
            }
            .environment(\.musicSearchFocusTick, searchFocusTick)
            .background { keyboardShortcuts }
            .task {
                #if DEBUG || SWIFTLY_PROBE
                SheetProbe.mark("launch places-task")
                await SheetScript.runIfRequested(sheet: sheet, now: now, current: { [self] in now }, select: { selection = $0 })
                #endif
                #if DEBUG
                await LyricsProof.runIfRequested(sheet: sheet, now: { [self] in now })
                // Proof run only (`-MusicProofConnect mirror-full`): opens the Wiedergabe over the scripted fake device.
                if UserDefaults.standard.string(forKey: "MusicProofConnect") == "mirror-full" {
                    try? await Task.sleep(for: .seconds(9))
                    sheet.send(.open(velocity: 0))
                }
                #endif
            }
        }
        .environment(\.sectionSelection, $selection)
        // Same cap as the Player's RootView: rows, lists and settings grow up to accessibility1; the fixed
        // heights of bars, tiles and the player do not survive the steps above.
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .preferredColorScheme(.dark)
        .onChange(of: scenePhase) { _, phase in
            switch phase {
            case .active:
                session.start.sceneDidEnterForeground()
                session.sceneChanged(front: true)
            case .background:
                session.start.sceneDidLeaveForeground()
                session.sceneChanged(front: false)
            default: break
            }
        }
    }

    /// Room under a tab root's content: the bar, the mini player row and the gap.
    private var placeClearance: CGFloat {
        (wide ? 0 : Theme.stripHeight) + (now == nil ? 0 : SheetGeometry.miniHeight + SheetGeometry.miniAboveBar) + Theme.edgeSpacing
    }

    @ViewBuilder
    private func placeView(_ place: Region) -> some View {
        // The covers run under the mini player and the bar; the last rail scrolls clear of them.
        let clearance = placeClearance
        // Pushed pages have no bar under them (G11), only the mini player.
        let deepClearance = Theme.edgeSpacing + (now == nil ? 0 : SheetGeometry.miniHeight + SheetGeometry.miniAboveBar)
        switch place {
        case .start:
            placeStack(path: $startPath, clearance: clearance, deepClearance: deepClearance) {
                StartScreen(model: session.start, bottomClearance: clearance)
            }
        case .library:
            placeStack(path: $libraryPath, clearance: clearance, deepClearance: deepClearance) {
                MusicLibraryScreen(model: session.libraryModel(), bottomClearance: clearance)
            }
        case .search:
            placeStack(path: $searchPath, clearance: clearance, deepClearance: deepClearance) {
                MusicSearchScreen(model: session.searchModel(), bottomClearance: clearance, input: searchInput)
            }
        }
    }

    /// One place's navigation stack: its root, and every page a route can open.
    private func placeStack<Root: View>(path: Binding<[MusicRoute]>, clearance: CGFloat, deepClearance: CGFloat, @ViewBuilder root: () -> Root) -> some View {
        NavigationStack(path: path) {
            root()
                .areaContent()
                .toolbar(.hidden, for: .navigationBar)
                .navigationDestination(for: MusicRoute.self) { route in
                    Group {
                    switch route {
                    case .album(let id):
                        AlbumScreen(albumId: id, bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .rail(let kind):
                        RailAllScreen(kind: kind, bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .playlist(let id):
                        TrackListScreen(source: .playlist(id), bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .favourites:
                        TrackListScreen(source: .playlist(nil), bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .mix(let target):
                        TrackListScreen(source: .mix(target), bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .artist(let id):
                        ArtistScreen(artistId: id, bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .genre(let name):
                        GenreScreen(genre: name, bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .settings:
                        MusicSettingsScreen(bottomClearance: 0)
                    case .outsideAlbum(let key):
                        OutsideAlbumScreen(key: key, bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .fetching:
                        FetchingScreen(bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .downloaded:
                        DownloadedScreen(bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .artistTop(let id, let name):
                        TrackListScreen(source: .artistTop(id: id, name: name), bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .artistAlbums(let id):
                        RailAllScreen(artistId: id, bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .audiobooks:
                        AudiobooksScreen(bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .audiobook(let node):
                        AudiobookScreen(node: node, bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    case .charts:
                        ChartsAllScreen(bottomClearance: deepClearance, back: { path.wrappedValue.removeLast() })
                    }
                    }
                    .musicZoomDestination(route)
                }
        }
        // The zoom scope belongs on the stack itself, so every pushed page sees it (package docs, ZoomTransition).
        .swiftlyZoomScope()
        .environment(\.musicPush) { route in
            #if DEBUG
            SwipeLog.add("push \(route) depth \(path.wrappedValue.count)")
            #endif
            path.wrappedValue.append(route)
        }
        .environment(\.musicSelect) { request = $0; requestOpen = true }
    }
}

extension Region {
    /// This place as a tab of the shared bar. The glyph arrives in its state: the outline at rest, the filled twin selected.
    fileprivate func tabItem(selected: Bool) -> SwiftlyTabItem<Region> {
        SwiftlyTabItem(id: self, title: Text(name),
                       glyph: tabAsset(selected: selected).map { Image($0) } ?? Image(icon: symbol, size: 24))
    }
}

/// iPad: the Player's rail (the package bar in `.rail` mode) with the three places.
private struct MusicRail: View {
    let sheet: SheetState
    @Binding var selected: Region

    var body: some View {
        SwiftlyTabBar(.rail, sections: [SwiftlyTabSection(items: Region.visibleOnes(downloads: false).map { $0.tabItem(selected: $0 == selected) })],
                      selected: selected, look: BarSlot.look, topInset: Theme.headerTop) { selected = $0 }
            .accessibilityHidden(sheet.phase == .open)
    }
}

/// The tab bar and its travel: it goes down with the sheet (old `Leistenfahrt`). It reads the share and the phase itself,
/// so a touch event of the pull re-runs this small view and not the root with its three navigation stacks.
private struct BarSlot: View {
    let sheet: SheetState
    @Binding var selected: Region

    /// The package bar in the look's accent; the ground is the page's own.
    fileprivate static var look: SwiftlyTabLook {
        SwiftlyTabLook(accent: Theme.accent, idle: Theme.fontVeryQuiet, ground: Theme.reason, line: Theme.line)
    }

    var body: some View {
        let _ = SheetProbe.body("BarSlot")
        bar(Region.visibleOnes(downloads: false), current: selected)
        .offset(y: Theme.motionReduced ? 0 : max(sheet.share, 0) * SheetGeometry.barTravel)
        .accessibilityHidden(sheet.phase == .open)
    }

    private func bar(_ places: [Region], current: Region?) -> some View {
        SwiftlyTabBar(.bottom, sections: [SwiftlyTabSection(items: places.map { $0.tabItem(selected: $0 == current) })],
                      selected: current, look: Self.look) { selected = $0 }
    }
}

/// A place is out of the accessibility tree when it is not the selected one and while the sheet stands open. Reads the
/// phase here, in a modifier of its own, not in the root.
private struct PlaceHiddenWhenOpen: ViewModifier {
    let sheet: SheetState
    let elsewhere: Bool

    func body(content: Content) -> some View {
        let _ = SheetProbe.body("PlaceHiddenWhenOpen")
        content.accessibilityHidden(elsewhere || sheet.phase == .open)
    }
}

/// A place that does not exist yet: its title top left, like every page, and a quiet line.
private struct MusicPlaceholder: View {
    let place: Region

    var body: some View {
        VStack(alignment: .leading, spacing: CGFloat(SwiftlyDesignTokens.Touch.spaceSm)) {
            Text(place.name)
                .font(Theme.subpageTitle)
                .foregroundStyle(Theme.font)
            Text(verbatim: "Kommt bald")
                .growing(Theme.bodyStep)
                .foregroundStyle(Theme.fontQuiet)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(.horizontal, Theme.edgeSpacing)
        .padding(.top, Theme.edgeSpacing)
        .areaContent()
    }
}
