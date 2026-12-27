import JellyfinKit
import enum SwiftlyCore.PageId
import SwiftUI
import SwiftlyDesign

/// Which section the sidebar shows. The same four as the bottom bar on iPhone.
enum Region: String, Hashable, CaseIterable {
    case start, movies = "filme", seriesList = "serien", live = "livetv", watchlist = "merkliste", downloads, search = "suche"
    /// "Anfragen" (iPad element-18): a sidebar row while Seerr is connected.
    case requests = "anfragen"

    /// What the sidebar contains. without the switch there is no downloads row.
    ///
    /// Downloads sits **at the top with the sections**, not below with the collections,
    /// unlike the watchlist. The watchlist is a library whose boundary is the checkmark;
    /// downloads are not a selection from the server but what lies on this machine. On
    /// iPhone it is a tab for the same reason, not a destination in the header.
    /// **At the top, what the server has.** Four rows.
    static let topGroup: [Region] = [.start, .movies, .seriesList, .search]

    /// The top rows; Live TV follows Series only while the server has it (the core's availability answer).
    static func topGroup(live: Bool) -> [Region] {
        live ? [.start, .movies, .seriesList, .live, .search] : topGroup
    }

    /// **Below that, what is mine.**
    ///
    /// Six equal rows in one list read as a list where nothing belongs together. But
    /// watchlist and downloads are not the same kind of place as Movies and Shows: those
    /// are **collections on the server**, these two are **mine** (what I saved and what I
    /// fetched to this machine). The separation was already there, just not visible.
    ///
    /// Empty while downloads and the watchlist are both off; then the section does not
    /// exist.
    static func mineGroup(downloads: Bool, watchlist: Bool = true) -> [Region] {
        (watchlist ? [.watchlist] : []) + (downloads ? [.downloads] : [])
    }

    var symbol: String {
        switch self {
        case .start:     "house"
        case .movies:     "film"
        case .seriesList:    "tv"
        case .live:      "tv-play"
        case .search:     "magnifyingglass"
        case .downloads: "arrow.down.circle"
        case .watchlist: "bookmark.fill"
        case .requests:  "tray.and.arrow.down"
        }
    }

    /// Tab icon set A, the same assets as the iPhone tab bar (`tab-*`):
    /// outline when idle, filled when selected. `nil` keeps `symbol` (search, watchlist).
    func tabAsset(selected: Bool) -> String? {
        let base: String
        switch self {
        case .start:      base = "icon.tab-home"
        case .movies:     base = "icon.tab-movies"
        case .seriesList: base = "icon.tab-series"
        case .downloads:  base = "icon.tab-downloads"
        case .search:     base = "icon.tab-search"
        case .live:       base = "icon.tab-live"
        case .watchlist, .requests:  return nil
        }
        return selected ? base + ".fill" : base
    }

    var label: LocalizedStringKey {
        switch self {
        case .start:     "Start"
        case .movies:     "Filme"
        case .seriesList:    "Serien"
        case .live:      "Live TV"
        case .search:     "Suche"
        case .downloads: "Downloads"
        case .watchlist: "Merkliste"
        case .requests:  "Anfragen (Bereich)"
        }
    }
}

/// The window: sidebar on the left, content on the right.
///
/// The iPhone's bottom bar moves to the side here. Not a matter of taste: at the bottom
/// it was in thumb reach and assumed a fixed screen height. Neither applies in a
/// window.
struct MainView: View {
    let model: AppModel

    @State private var section: Region = .start
    /// The Search section's term, shared by the top row's live field and the results page.
    @State private var searchBox = MacSearchBox.shared
    static let sidebarHiddenKey = "macSidebarHidden"
    /// Folded away from the View menu (⌃⌘S); the page takes the whole window.
    @AppStorage(MainView.sidebarHiddenKey) private var sidebarHidden = false
    /// Where the traffic lights end when no sidebar lies under them: the top row starts after them.
    private static let windowButtonsWidth: CGFloat = 78
    @State private var controls: PlayControls
    @State private var navigator = Navigator()

    /// **The state of the four sections lives here, not in the views.**
    ///
    /// The root carries `.id(section)`, so it is discarded and rebuilt on a switch. If its
    /// state lived inside, it was gone too: the home page stood black for a second and the
    /// shelves showed their loading bar again although everything had long been fetched.
    @State private var home = HomeModel()
    /// The Live TV screen's model; it lives here for the same reason as `home`.
    @State private var liveTv = LiveTvHost()
    /// Is something playing on another device? See ``TakeoverModel``.
    @State private var takeover = TakeoverModel()
    /// With more than one device, ask instead of guessing.
    @State private var selectionOpen = false
    /// The running handover: **only one counts.** If the user chooses twice before the
    /// first answer arrives, the first is cancelled; its late answer must not overwrite the
    /// newer choice.
    @State private var handoffTask: Task<Void, Never>?
    /// Watch together: one for the whole app, see ``SharedModel``.
    @State private var gemeinsam = SharedModel.shared
    @State private var movieShelf = LibraryModel(rememberName: "movies")
    @State private var seriesShelf = LibraryModel(rememberName: "tvshows")
    /// What the title menu of the two sections has selected: All, Collections or a library.
    /// Lives here for the same reason as the shelves.
    ///
    /// The other libraries are in the title menu as on iPhone, not a sidebar section.
    @State private var movieSelection: SectionSelection = .all
    @State private var seriesSelection: SectionSelection = .all

    #if DEBUG
    /// Which page an offscreen snapshot window opens on (`WindowOffPull.stage`).
    var script: String?
    #endif

    init(model: AppModel, script: String? = nil) {
        self.model = model
        _controls = State(initialValue: PlayControls(model: model))
        #if DEBUG
        self.script = script
        #endif
    }

    // The window's modifier chain is split in three computed views: one chain of this length no
    // longer type-checked in time (Release, after the merge of the takeover and PiP work).
    private var layout: some View {
        HStack(spacing: 0) {
            Group { if !sidebarHidden {
            Sidebar(model: model, section: $section,
                         continueWatching: takeover.offerings,
                         adopt: { badgePressed() },
                         toProfile: { toProfile() },
                         inAccount: navigator.inAccount(section),
                         liveAvailable: liveTv.available,
                         sectionSelect: { sectionSelect($0) },
                         openTitle: { navigator.openIt(.title($0), in: section) })
            // **The title bar safe area is ignored on the left just as on the right.** Previously
            // only the content area ignored it, so the bar sat about thirty points lower than the
            // window, taking its fill and edge with it. On top of that it reserves `sidebarTop` at
            // the top again, so the offset was applied twice.
            .ignoresSafeArea(.container, edges: .vertical)
            // **The gift sheet and "What's new" wait for a bare Start** (`GiftFlow.pagesAboveStart`): a page the person
            // opened (profile, settings, a title) is not covered by a sheet that came on a timer. Hangs here and not on the
            // window's modifier chain, which the type checker cannot take one more link on.
            //
            // **Every section counts on the Mac**, not only Start: Settings and the profile open over the section the person
            // is in, and a sheet over "Einstellungen" is wrong wherever that page sits.
            .transition(.move(edge: .leading))
            } }
            // A zero-wide holder, there with or without the sidebar.
            Color.clear.frame(width: 0)
            .onChange(of: Region.allCases.reduce(0) { $0 + navigator.pages($1).count }, initial: true) { _, depth in
                GiftFlow.shared.startDepth(depth)
            }

            // **No edge column between sidebar and page** (design: the sidebar's own surface, `surface.group`, sets it off
            // from the page; the prototype draws no line). A 1 pt column of `Theme.line` stood here until 21.11.2026 and
            // measured as a lighter strip (34,35,36) between sidebar (19,19,20) and page (10,10,11).

            ZStack(alignment: .topLeading) {
                Theme.reason
                // Winter's snow: behind the page's content, a few crystals in front. Only on the root page of a
                // snowing section, never in the profile or settings (they open as pages of the section).
                content.snowFall(active: section.snows && navigator.pages(section).isEmpty)
                // **‹ › stand still.** They used to be part of every page's bar and so slid in
                // and faded with each page. One pair here, above all pages and outside their
                // transitions, is one control in one place. Not in the player.
                if controls.wish == nil {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        // A sign-in flow brings its own arrow, a step back inside the flow (iPad: one arrow there).
                        if !signInOnTop {
                            NavArrows(canBack: navigator.canBack(section),
                                      canForward: navigator.canForward(section),
                                      back: { goBack() }, forward: { goForward() })
                        }
                        // **The iPad's top row on every root page** (`PadTopSearch`): the search field and the profile
                        // picture. Search puts its own live field in the same place.
                        if navigator.pages(section).isEmpty {
                            PadTopSearch(model: model, live: section == .search ? $searchBox.term : nil,
                                      focusTick: searchBox.focusTick, submit: { searchBox.submits += 1 },
                                      platform: .mac, openSearch: { sectionSelect(.search) }, openProfile: { toProfile() })
                                // A fresh bar for Search, so its live field takes the focus on arrival.
                                .id(section == .search)
                                // Goes with the page that is pushed over the root (in the push's own animation), not at once.
                                .transition(.opacity)
                                .padding(.trailing, Theme.edgeSpacing)
                        }
                    }
                    .padding(.leading, SwiftlyTokens.Spacing.page + (sidebarHidden ? Self.windowButtonsWidth : 0))
                    .frame(height: Theme.toolbarHeight)
                }
            }
            // "Leave movie night / rejoin" after the player closes: bottom center of the content,
            // where hints usually go. Above it, what went wrong with the group.
            .overlay(alignment: .bottom) {
                VStack(spacing: SwiftlyTokens.Spacing.sm) {
                    // In the player it shows itself.
                    if controls.wish == nil {
                        SharedError()
                        // What a tile menu failed to do.
                        MessageStripHost()
                    }
                    if let alt = gemeinsam.lastLeave {
                        ReturnPathStrip(name: alt) { gemeinsam.againJoin() }
                            .transition(.opacity)
                    }
                }
                .padding(.bottom, Theme.edgeSpacing)
            }
            .animation(Theme.reveal, value: gemeinsam.lastLeave)
            // The Seerr sheets ("Problem melden", "Vom Server löschen") of the tile menus: one pair for the window.
            .background { SeerrTitleMenuSheets(menu: SeerrTitleMenu.tiles, model: model, deleted: {}) }
            .onChange(of: SeerrTitleMenu.tiles.message) { _, text in
                guard let text else { return }
                TileMessage.shared.text = text
                SeerrTitleMenu.tiles.message = nil
            }
            // **The content also stays in its column for clicks.**
            //
            // `clipped()` was used first. That clips only the **image**: the root was cut cleanly
            // at the hairline, but a click on "Filme" still reached the grid behind it. The
            // accessibility tree showed the root's chips at **x = -117**, under the bar, and a
            // click on a bar row was delivered to the scroll view.
            //
            // `clipShape` also clips the **hit area**; Apple's documentation says so explicitly,
            // `clipped()` does not. The offset itself stays, as it is the motion that creates the
            // impression of layers.
            .clipShape(Rectangle())
            // **The sidebar switch is not cross-faded.**
            //
            // `.animation(Theme.timePage, value: section)` used to be here. An animation with
            // `value:` applies to **everything** that changes in that pass, not only the root
            // swap. A sidebar switch also changes more: pages of the old section vanish, offset
            // and scrim fall to the new section's values. All of it animated, which looked like a
            // page slide with shadow edge where nothing should move.
            //
            // On the Mac a fade is out of place anyway: a sidebar switches immediately (Finder,
            // Mail, System Settings). The fade came from the iPhone version, where the switch
            // sits in the bottom bar.
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            // **The title bar safe area is removed here, not on each page separately.**
            //
            // Measured: the scroll view sat 32 pt low and had a 32 pt inset at the top, which was
            // the black bar. It also did not apply everywhere: the backdrop ended up at 0 or 32,
            // shifting the movie and series pages against each other by exactly that amount. An
            // inset that is half removed in several places is worse than one that is everywhere.
            //
            // Pages set their own top spacing (`contentTop`).
            .ignoresSafeArea(.container, edges: .top)
        }
        .background(Theme.reason)
        // The live player covers the whole window while a Live TV session is open (page, Home shelf or a channel).
        .overlay { if let live = liveTv.screen, live.isOpen { MacLivePlayer(model: live) } }
        .environment(controls)
        // **The socket without which the Mac is not a session.**
        //
        // iOS and tvOS start it in their own `MainView`; the Mac's never did. Without it
        // Jellyfin reports `SupportsRemoteControl: false`, so the Mac could neither be
        // controlled remotely nor take over playback, and the buttons stayed grey in the
        // dashboard. It went unnoticed because the app itself worked fine.
        .task { await model.remoteControlStart() }
        .task(id: model.session?.accountKey) { await liveTv.refresh(session: model.session, prefs: CorePlaybackBackend.prefs(model)) }
        // **What downloads do not know about the server**. A downloaded title
        // otherwise never learns that it has since been watched or no longer exists there, and
        // without that the low-space fallback stayed empty and the hint unshown although both
        // are drawn.
        //
        // One request per launch. If it fails, nothing happens: offline is the normal case for
        // downloads, and "no longer on the server" would be the wrong answer for every title.
        .task { await model.downloadsCatchUp() }
        .onDisappear { Task { await model.remoteControlEnd() } }
        // u1-4: another account is active: the takeover flow follows (core `rebind`).
        .onChange(of: model.session?.accountKey) { _, _ in takeover.accountChanged(model) }
        // **Only while no player is running:** the bar is gone in the player, and the server
        // would get a request every ten seconds on top.
        .task(id: controls.wish == nil) {
            if controls.wish == nil { takeover.start(model) }
            else { takeover.finish() }
        }
        .onDisappear { takeover.finish() }
        #if DEBUG
        // `-SwiftlyLiveTakeover`: the model taps the badge once; here that is the sidebar badge's action.
        .modifier(LiveBadgeTap(tapped: takeover.tapped) { takeover.tapped = false; badgePressed() })
        #endif
        #if DEBUG
        .task {
            LiveRun.showRegion = { name in section = Region.allCases.first { String(describing: $0) == name } ?? .start }
            LiveRun.showDetail = { item in navigator.openIt(.title(item), in: section) }
            #if DEBUG
            LiveRun.movieShelf = movieShelf
            #endif
            LiveRun.showServerAdd = { route in navigator.openIt(.serverAdd(route), in: section) }
            LiveRun.start(model, open: { controls.wish = $0 }, close: { controls.close() })
        }
        #endif
        // **The card grows out of the badge** (as on iPhone): instead of fading in mid-window
        // it comes from the sidebar row that was clicked and shrinks back there on close. The
        // scrim only fades.
        .overlay {
            if selectionOpen {
                TakeoverSelection.scrim { selectionOpen = false }
                    .transition(.opacity)
                TakeoverCard(sessions: takeover.offerings,
                                select: { hereContinueWatching($0) },
                                cancel: { selectionOpen = false })
                    .transition(.outPoint(BadgeOrigin.point))
            }
        }
        .animation(Theme.spring, value: selectionOpen)
        // Create, join and the selection. Above everything except the player, because any
        // page can open it.
        .overlay { SharedPanel(takeover: takeover.offerings,
                                   continueWatching: { hereContinueWatching($0) }) }
        .task { gemeinsam.start(model) }
        #if DEBUG
        .task { await play(script) }
        .task { await openForProof() }
        #endif
        .onDisappear { gemeinsam.finish() }
        // **The group starts the player, not the page.** Whoever creates it, whoever joins,
        // and when someone in the group sets a new title: it always arrives as a queue from
        // the server.
        .onChange(of: gemeinsam.wish?.id) { _, new in
            guard new != nil, let wish = gemeinsam.wish else { return }
            gemeinsam.wish = nil
            controls.wish = wish
        }
        // **Sent from another client** (dashboard, web client): the same player, replacing a
        // running one.
        .onChange(of: model.playArrival?.id) { _, new in
            guard new != nil, let arrival = model.playArrival else { return }
            model.playArrival = nil
            Task { await PlayRequest.received(arrival.order, model: model) { controls.wish = $0 } }
        }
    }

    private var windowed: some View {
        layout
        .environment(navigator)
        .environment(\.section, section)
        // **the page stack belongs to the account.** After a switch, whatever lies on it
        // belongs to the previous account: a detail page hangs on `.task(id: title.id)`, a
        // series page on the season, search on the term, and none of these ids change. The
        // user would see the other account's checkmarks and progress bars, and Play would
        // resume from its position.
        //
        // Done here and not in each page: that would be five places, and the next new page
        // would forget it.
        // **Switched off while open, the watchlist must not stay on screen** without its row
        // in the sidebar.
        .onChange(of: model.watchlistShown) { _, shown in
            if !shown, section == .watchlist { sectionSelect(.start) }
        }
        .onChange(of: model.accountSwitch) { _, _ in
            // Already cleared from the profile page, at the click (see below). Do not ask
            // `waits`: opening the profile mid-flight completes the flight, and clearing would
            // remove the page again (see ``Kontowechselflug/stackAlreadyEmpty()``).
            guard !AccountSwitchTransition.shared.stackAlreadyEmpty() else { return }
            navigator.emptyAll()
        }
        // **"Go to the home page"** (the looks from the profile or Appearance, "Show me my
        // Home" on the thank-you page): the pages above the home page close, the person
        // stays on the home page.
        .onChange(of: GiftFlow.shared.homeRequests) { _, _ in
            if section != .start { navigator.leave(section) }
            section = .start
            navigator.back(in: .start, until: 0)
        }
        // **A row heading on the home page opens its library** (``StartRail/libraryJump``) in
        // the row's order, at the top of the area. The shelf lives here, so the order is set on
        // it directly; it stores it itself.
        .onChange(of: model.libraryJump) { _, request in
            guard let request else { return }
            let target: Region = request.jump.art == "tvshows" ? .seriesList : .movies
            (target == .movies ? movieShelf : seriesShelf).sorting = request.jump.sorting
            navigator.back(in: target, until: 0)
            section = target
        }
        // The sidebar and the page lie under the player overlay: no focus there, or the first
        // row keeps it and its ring shows through the player as an empty box.
        .disabled(!KeyboardFocus.isReachable(playerOpen: controls.wish != nil))
        // **On the click in the profile page** (design D, as on iPhone) the page itself slides
        // out, profile included, and the picture flies into the sidebar. See
        // ``AccountSwitchStage``.
        .onChange(of: AccountSwitchTransition.shared.back) { _, _ in navigator.clearEverything() }
        // The flying profile picture: above page and sidebar, below the player.
        .overlay { AccountSwapImage() }
        // The player takes the whole window, sidebar included.
        .overlay {
            if let wish = controls.wish {
                IntroStage(model: model, wish: wish, close: { controls.close() }) {
                    PlayerScreen(model: model, wish: wish) { controls.close() }
                }
                    // The overlay lies outside `.environment(controls)` above; without that the
                    // episode level crashed, since `EpisodesPane` reads the controller from the
                    // environment.
                    .environment(controls)
                    .environment(navigator)
                    // **Cross-fade as on iPhone and Apple TV:** the same motion on every device, the
                    // player fades in and out.
                    .transition(.opacity)
            }
        }
    }

    var body: some View {
        windowed
        // **The light strip was not paint but an inset.**
        //
        // The overlay is laid out in the safe area, i.e. below the title bar: the image started
        // there and the bar stayed visible above it. An `.ignoresSafeArea()` **inside** the
        // player did not help: the overlay itself was already inset, and a child cannot reopen
        // its parent's frame.
        //
        // There is a known regression in macOS 26 where the title bar is drawn despite
        // `titlebarAppearsTransparent`, triggered by exactly this layout (a scroll view with
        // a view next to it on the left). It is fixed since 26.1, so the cause was our own
        // layout.
        .ignoresSafeArea()
        // `Theme.einblenden` instead of a custom curve: same duration, and with reduced motion
        // the fade becomes a short switch.
        .animation(Theme.reveal, value: controls.wish?.id)
        .focusedSceneValue(\.playerOpen, controls.wish != nil)
        .focusedSceneValue(\.downloadsAn, model.downloadsAn)
        .focusedSceneValue(\.watchlistShown, model.watchlistShown)
        .onReceive(NotificationCenter.default.publisher(for: CommandPost.name)) { post in
            executePosted(post)
        }
        .focusedSceneValue(\.canBack, navigator.canBack(section))
        .focusedSceneValue(\.canForward, navigator.canForward(section))
        .onReceive(NotificationCenter.default.publisher(for: CommandPost.moreName)) { post in
            executeMore(post)
        }
    }

    /// The main menu commands; kept out of `body` so the type checker stays quick (the merge of the
    /// takeover and Picture in Picture modifiers made the inline closure exceed its time limit).
    private func executePosted(_ post: Notification) {
        guard let command = CommandPost.receive(post) else { return }
        execute(command)
    }

    /// The extra menu commands; kept out of `body` so the type checker stays quick.
    private func executeMore(_ post: Notification) {
        guard controls.wish == nil, let command = CommandPost.receiveMore(post) else { return }
        switch command {
        case .forward: goForward()
        case .switchProfile: toProfile()
        case .playTracks, .pickVersion, .pictureInPicture: break   // the player / the page in front listen themselves
        }
    }

    /// How many pages are **shown**. Deliberately not the same as
    /// `navigator.seiten(section).count`: when going deeper the value lags one frame
    /// behind, and that is the trick.
    ///
    /// **Why.** With `.transition(.move)` SwiftUI inserts the new page and moves it in the
    /// same frame. The whole build of the detail page (backdrop, header, cast, similar)
    /// falls into that one frame; the frame arrives late, the motion starts with a jump, and
    /// no curve fixes that. A `UINavigationController` does it the other way: the new view
    /// goes into the container, is laid out, and **only then** the animator starts.
    ///
    /// So: insert the page offset by one full width to the right, wait one frame, then
    /// slide. Going back needs no wait, since everything is already in place.
    /// **Per section.** There used to be a single number for all four sections. Leaving a
    /// page open in "Filme" and switching to "Start" reset it from 1 to 0, and because the
    /// parent has `.animation(timePage, value: section)`, that reset ran as a motion: the
    /// root undid its `withGait` and the scrim faded out. **That was the odd fade with the
    /// dark gradient on sidebar switches.**
    ///
    /// The stack lives per section in `Navigator`; this number belongs next to it.
    @State private var shownDeep: [Region: Int] = [:]

    /// How many pages are shown in the **current** section.
    private var depth: Int { shownDeep[section] ?? 0 }

    /// What the root currently is. If it changes, the root is rebuilt.
    private var rootId: String { section.rawValue }

    /// The top page of the shown section is a sign-in flow ("Konto hinzufügen", a new server).
    private var signInOnTop: Bool {
        switch navigator.pages(section).last {
        case .serverAdd, .accountAdd, .quickConnect: true
        default: false
        }
    }

    private var content: some View {
        GeometryReader { space in
            let width = space.size.width
            // How far the page beneath moves along. One third, as system navigation does; it
            // gives the impression of layers rather than a rectangle sliding past.
            let withGait = -width * 0.3

            ZStack {
                // **Start stays alive.** It used to be swapped like every section, and coming
                // back rebuilt the whole home page graph: one block of about 110 ms on the main
                // thread, every time (probe "filme → start", "profil → start"). Now it only
                // fades; its rows, images and scroll position are still there. Only the opacity
                // animates (`animation(_:body:)`), so nothing inside moves with it.
                piece(.start, width: width, withGait: withGait)
                    .animation(section == .start ? Theme.timeSectionFromIn : Theme.timeSectionToOut) {
                        $0.opacity(section == .start ? 1 : 0)
                    }
                    .allowsHitTesting(section == .start)
                    .accessibilityHidden(section != .start)
                if section != .start {
                    piece(section, width: width, withGait: withGait)
                        // **The section as a whole, with one id.**
                        //
                        // Root and page stack used to carry one each. Then an open page stack
                        // vanishes abruptly while the root beneath still fades. A section is one
                        // piece: whatever was open in it goes with it. **The open library belongs
                        // in this id.**
                        //
                        // Putting it on the root itself, one level deeper, cannot work: on a switch
                        // the root is discarded and rebuilt with its modifiers, so an `.animation`
                        // on it does not know about its own appearance. Insert and remove
                        // animations belong on what stays, which is this piece.
                        .id(rootId)
                        // First the old goes, then the new comes, one after the other, opacity
                        // only. The numbers and the reasoning are at `Theme.timeSectionToOut`.
                        .transition(.sectionSwitch)
                }
            }
            // **Only here, not on the parent.** An animation with `value:` applies to everything
            // that changes below it, and then also moved page offset and scrim, visible as a page
            // slide with shadow edge where nothing should move. Here it sits on the pieces being
            // swapped; there is nothing inside to move, since the old one keeps its state and the
            // new one is drawn fresh.
            .animation(Theme.reveal, value: rootId)
        }
        .onChange(of: navigator.pages(section).count, initial: true) { alt, new in
            guard new != depth else { return }
            if new > alt {
                // Going deeper is done by the page itself, see `onAppear` above.
            } else {
                // Going back: `Navigator.back` already animates the removal; `withGait` has to go
                // back in the same step.
                withAnimation(Theme.timePagesPush) { shownDeep[section] = new }
            }
        }
        // **Switching section does not leave the profile in the old one.** Otherwise it was on
        // top again on return. No motion, since the old section is already gone; the shown
        // depth goes along in the same step, or the root would undo its `withGait` on the next
        // visit (see `shownDeep`).
        //
        // Done here and not in the sidebar: Command-1 to -4 and the collections also switch
        // section.
        //
        // Start stays alive and is still visible while it fades out, so there the profile goes
        // only once it is out of sight.
        .onChange(of: section) { alt, _ in
            guard navigator.inAccount(alt) else { return }
            let close = {
                guard section != alt else { return }
                navigator.closeAccountBranch(in: alt, animated: false)
                shownDeep[alt] = navigator.pages(alt).count
            }
            if alt == .start {
                DispatchQueue.main.asyncAfter(deadline: .now() + FadeTimes.pageToOut) { close() }
            } else {
                close()
            }
        }
    }

    /// One section as a piece: its root at the bottom, its page stack above.
    @ViewBuilder
    private func piece(_ s: Region, width: CGFloat, withGait: CGFloat) -> some View {
        ZStack {
            // The section root always lies at the bottom.
            // **`withGait` and the scrim belong *under* the id.**
            //
            // Above it they applied to the outgoing root as well as the new one, and both read the
            // *new* section's `depth`. After leaving a page open in "Filme" and switching to
            // "Start", the old root undid its `withGait` and the scrim faded out: a motion with a
            // dark gradient that has no business there. It went unnoticed for Movies and Shows
            // because a page lay on top and hid it.
            //
            // Under the id they belong to their own root. The outgoing one keeps its state and
            // just fades out.
            sectionRoot(s)
                // **The switch cross-fades, and only the root.**
                //
                // Without it the other libraries appeared abruptly while everything else fades in.
                //
                // **Order matters.** The animation sits directly on the root, i.e. before the offset
                // and scrim around it. Previously the parent had `.animation(value: section)`, which
                // applied to *everything* that changed in the same pass, including `deep(s)`: the
                // outgoing root undid its `withGait` and the scrim faded out. That was the odd fade with
                // the dark gradient, and it is why the animation sits inside here.
                .transition(.opacity)
                .animation(Theme.reveal, value: s)
                .offset(x: deep(s) > 0 ? withGait : 0)
                .overlay {
                    // From `reason`, not `Color.black`: pure black exists in exactly one place, behind the
                    // image in the player.
                    Theme.reason.opacity(deep(s) > 0 ? 0.28 : 0)
                        .allowsHitTesting(false)
                }
                // **Whatever lies under a page takes no clicks.**
                //
                // This is the actual rule; the scrim above already says it: the root is covered, so it
                // is not operable. Without this line it stayed operable, and because `withGait` pushes
                // it thirty percent to the left, its chips and posters lay **under the sidebar**. In the
                // running window the "Serien" filter chip sat at x = 4 and the "Filme" sidebar row at
                // x = 12, and the click went to the chip. That is the "I click on the left and a title
                // opens" bug, and also "the bar reacts to nothing": it never received the click.
                //
                // `clipped()` and `clipShape` did not help: both clip the image, and the children's hit
                // area stays where it is.
                .allowsHitTesting(deep(s) == 0)
                // **And out of the accessibility tree as well.** A covered page does not belong there;
                // VoiceOver would walk through buttons nobody sees. Same statement as
                // `allowsHitTesting`, for the second way in; without it the root stayed in the tree,
                // with chips at x = 4 under the sidebar.
                .accessibilityHidden(deep(s) > 0)
                .id(s)
                // **The root explicitly lies at the bottom.** Without fixed layers the page slid in
                // under the home page's tiles, which looked like transparency.
                .zIndex(0)

            // **The page stack as a whole, with its own id.**
            //
            // Without it the `ForEach` sat directly in this stack. On a sidebar switch its content
            // changed from one section's pages to another's, and SwiftUI played the **slide-out
            // motion** for each vanishing page, from the right with the shadow edge on top. After
            // leaving a page open in "Filme" and going to "Start" the user saw a page slide where
            // only a cross-fade was intended.
            //
            // With `.id(section)` the stack is swapped as **one** piece. Then that piece's
            // cross-fade applies, and the motions inside it are reserved for going deeper, which
            // is what they are for.
            ZStack {
                ForEach(Array(navigator.pages(s).enumerated()), id: \.element.id) { slot, target in
                    let uppermost = slot == deep(s) - 1
                    let shown = slot < deep(s)

                    ZStack {
                        Theme.reason
                        page(target)
                    }
                    .environment(\.pageOnTop, uppermost)
                    // Off to the right until it is its turn; pages beneath move along a little.
                    .offset(x: shown ? (uppermost ? 0 : withGait) : width)
                    .overlay {
                        Theme.reason.opacity(shown && !uppermost ? 0.28 : 0)
                            .allowsHitTesting(false)
                    }
                    // The drop shadow on the leading edge. A narrow gradient **beside** the page, not
                    // `.shadow`: a shadow around a screen-sized view forces it into its own offscreen
                    // buffer, which the system rebuilds every frame.
                    .overlay(alignment: .leading) {
                        LinearGradient(colors: [Theme.reason.opacity(0.45), .clear],
                                       startPoint: .trailing, endPoint: .leading)
                            .frame(width: 28)
                            .offset(x: -28)
                            .allowsHitTesting(false)
                    }
                    // Same rule one level up: of the pages in the stack only the top one takes clicks.
                    // The ones below carry the same scrim as the root, and what waits off to the right
                    // is not there at all.
                    .allowsHitTesting(uppermost)
                    .accessibilityHidden(!uppermost)
                    .zIndex(Double(slot + 1))
                    // **Start sliding once the page is really in place.**
                    //
                    // This used to wait with `Task.sleep(16 ms)`. That was a race: at 120 Hz a frame is a
                    // bit over eight milliseconds, so the wakeup came either before or after the layout.
                    // If before, insert and slide fell into the same transaction and the page jumped to
                    // its place without motion. **That is the intermittent "sometimes smooth, sometimes
                    // abrupt".** It was never the curve.
                    //
                    // `DispatchQueue.main.async` from `onAppear` is guaranteed to run after the current
                    // transaction completes. No timer, no milliseconds, no race.
                    .onAppear {
                        // If the page is already in place, this is a return from a sidebar switch, and it
                        // does not slide again.
                        guard slot >= deep(s) else { return }
                        // From now on it slides; responses wait (`InTravel`).
                        // The slide starts a frame or three after `onAppear` (the page lays out first), so this end is only
                        // the failsafe; the animation's completion below ends the hold exactly when the slide ends.
                        InTravel.begins(seconds: Theme.durationPagesPush + 0.25)
                        // **Only this one write.** There used to be a second, unanimated one next to it
                        // (`ruht = false`). Both are state of the same view and land in one update pass, for
                        // which SwiftUI picks *one* transaction. If it picks the empty one, the offset is set
                        // without motion. It was the only place in the tree where a running motion could be
                        // broken.
                        DispatchQueue.main.async {
                            withAnimation(Theme.timePagesPush, completionCriteria: .logicallyComplete) {
                                shownDeep[s] = slot + 1
                            } completion: { InTravel.ends() }
                        }
                    }
                    // **Only sliding out is a transition.** Sliding in is done by the offset above so the
                    // page is fully laid out beforehand. Nothing fades here: transparent while moving
                    // looks like a bug.
                    .transition(.asymmetric(insertion: .identity,
                                            removal: .move(edge: .trailing)))
            }
            .zIndex(1)
            }
        }
        // **Otherwise the root steps over the edge.** `withGait` pushes it one third to the
        // left; without clipping that third lands over the sidebar and home page and sidebar
        // are visible on top of each other.
        .clipped()
        // Each piece knows its own section, also Start while it waits unseen.
        .environment(\.section, s)
    }

    /// How many pages are shown in section `s`.
    private func deep(_ s: Region) -> Int { shownDeep[s] ?? 0 }


    /// The destination as one AX element that still exposes its children: `screen-start`, `screen-movies`, ...
    private func sectionRoot(_ s: Region) -> some View {
        sectionContent(s)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("screen-\(s)")
    }

    @ViewBuilder
    private func sectionContent(_ s: Region) -> some View {
        switch s {
        case .start:  HomeView(model: model, state: home, shown: section == .start, live: liveTv.screen)
        case .movies:  LibraryView(model: model, art: "movies", title: "Filme",
                                     shelf: movieShelf, choice: $movieSelection)
        case .seriesList: LibraryView(model: model, art: "tvshows", title: "Serien",
                                     shelf: seriesShelf, choice: $seriesSelection)
        case .search:  SearchView(model: model)
        case .live: MacLiveTvView(host: liveTv)
        case .downloads: DownloadsView(model: model)
        case .watchlist: WatchlistView(model: model)
        case .requests: MacRequestsPlace(model: model)
        }
    }

    @ViewBuilder
    private func page(_ target: PagesTarget) -> some View {
        switch target {
        // A collection from search or watchlist: no section, so everything in it, as on
        // iPhone.
        case let .title(item) where item.opensCollection:
            CollectionDetailPage(model: model, collection: item, art: nil) { close(target) }
        case let .title(item) where item.type == "Playlist":
            PlaylistPage(model: model, playlist: item, art: nil) { close(target) }
        case let .title(item):  DetailView(model: model, item: item) { close(target) }
        case let .playlist(item, art):
            PlaylistPage(model: model, playlist: item, art: art) { close(target) }
        case let .collection(item, art):
            CollectionDetailPage(model: model, collection: item, art: art) { close(target) }
        case let .downloadSeries(id, title):
            DownloadSeriesOverviewPage(model: model, seriesIdentifier: id, title: title) { close(target) }
        case .seerr:            SeerrSettingsView(model: model, seerr: model.seerr) { close(target) }
        case let .seerrTitle(t): SeerrDetailView(model: model, hit: t) { close(target) }
        case let .management(route): MacManagementPage(model: model, route: route) { close(target) }
        case let .issue(id): MacIssuePage(model: model, id: id) { close(target) }
        case .serverLogs: MacServerLogsPage(model: model) { close(target) }
        // No longer reachable: a library is a root. The case stays so a restored old stack
        // does not break.
        case .library: Color.clear.onAppear { close(target) }
        case .profile:           ProfileView(model: model) { close(target) }
                                    .accessibilityElement(children: .contain).accessibilityIdentifier("screen-profile")
        // No longer reachable: the watchlist is a section. The case stays so a restored old
        // stack does not break; it simply closes.
        case .watchlist:        Color.clear.onAppear { close(target) }
        case .settingsPage(let id):
            switch id {
            case .tiles: PresentationView(model: model, tiles: true) { close(target) }
            case .downloads: SettingsView(model: model, part: .downloads) { close(target) }
            case .advanced: SettingsView(model: model, part: .advanced) { close(target) }
            case .home: PresentationView(model: model) { close(target) }
            case .playback: PlaybackSettingsView(model: model) { close(target) }
            case .subtitleLook: SubtitleLookView(model: model) { close(target) }
            default: SettingsView(model: model, part: .serverSync) { close(target) }
            }
        case .settings:    SettingsView(model: model, part: .serverSync) { close(target) }
                                    .accessibilityElement(children: .contain).accessibilityIdentifier("screen-settings")
        case .playback:       PlaybackSettingsView(model: model) { close(target) }
        case .subtitleLook:   SubtitleLookView(model: model) { close(target) }
        case .presentation:      PresentationView(model: model) { close(target) }
        case .licenses:         LicensesView { close(target) }
        case let .license(id):
            if let component = LicenseState.shared?.component(id: id) {
                LicenseView(component: component) { close(target) }
            } else {
                Color.clear.onAppear { close(target) }
            }
        case .licenseOffering:    LicenseOfferingView { close(target) }
        case .genreSelection:        GenreSelectionView(model: model) { close(target) }
        case .librarySelection:  LibrarySelectionView(model: model) { close(target) }
        case .quickConnect:     QuickConnectView(model: model) { close(target) }
        case .accountAdd: AccountAddView(model: model) { close(target) }
        case let .serverAdd(route):
            MacAddServerFlow(model: model, route: route) { close(target) }
        case let .person(person, origin, seerr):
            PersonView(model: model, person: person, origin: origin, seerr: seerr) { close(target) }
        case let .genre(name):
            GenreView(model: model, name: name) { close(target) }
        }
    }

    private func back() { goBack() }

    /// Back and forward through the window's history (see `Navigator.Place`). When the
    /// step lands in another section, its pages are already in place, so the shown depth
    /// is set before switching; nothing slides.
    private func goBack() {
        guard let other = navigator.goBack(from: section) else { return }
        switchTo(other)
    }

    private func goForward() {
        guard let other = navigator.goForward(from: section) else { return }
        switchTo(other)
    }

    private func switchTo(_ other: Region) {
        shownDeep[other] = navigator.pages(other).count
        section = other
    }

    /// **Each subpage closes itself, not "the top one".** See
    /// `Navigator.close(_:in:)`; the difference caused the crash when adding a second
    /// server.
    private func close(_ target: PagesTarget) { navigator.close(target, in: section) }

    // MARK: Account branch

    /// A section from the sidebar or keyboard.
    ///
    /// **Clicking the open section closes the profile.** The profile page lies on the stack
    /// of the section it was opened from, usually "Start". Clicking "Start" then set the
    /// value it already had and nothing happened. The only way out was another section, and
    /// coming back to "Start" the profile was on top again. The second part is handled by
    /// `.onChange(of: section)`.
    private func sectionSelect(_ new: Region) {
        if new != section { navigator.leave(section) }
        if new == section {
            // On the Mac, clicking the active row goes to the root (as in Finder); if the account
            // branch lies on it, that closes first.
            if navigator.inAccount(section) {
                toAccountBranch(animated: true)
            } else {
                navigator.back(in: section, until: 0)
            }
        }
        section = new
    }

    /// Closes the account branch in the visible section.
    ///
    /// With motion when the section stays, so it is a back and looks like one. Without when
    /// the root is swapped anyway; then the shown depth goes along in the same step.
    private func toAccountBranch(animated: Bool) {
        guard navigator.inAccount(section) else { return }
        navigator.closeAccountBranch(in: section, animated: animated)
        if !animated { shownDeep[section] = navigator.pages(section).count }
    }

    /// The account at the bottom of the sidebar.
    ///
    /// **If the profile is already open, this goes back to it** instead of pushing a second
    /// one: two identical pages in a stack are an error here, not a cosmetic problem (see
    /// Command-comma in `ausfuehren`). If only Settings lies on top (via Command-comma,
    /// without a profile below), they leave without motion and the profile slides in.
    #if DEBUG
    /// Walks an offscreen snapshot window to one page, the way a click would.
    private func play(_ script: String?) async {
        guard let script else { return }
        func first(_ shelf: LibraryModel) async -> Item? {
            for _ in 0 ..< 40 where shelf.items.isEmpty { try? await Task.sleep(for: .milliseconds(250)) }
            return shelf.items.first
        }
        switch script {
        case "filme": section = .movies
        case "serien": section = .seriesList
        case "livetv": section = .live
        case "downloads": section = .downloads
        case "suche": section = .search
        case "merkliste": section = .watchlist
        case "profil": toProfile()
        case "support":
            // The sheet behind the profile's "Swiftly unterstützen" row, opened the way the row opens it.
            toProfile()
            try? await Task.sleep(for: .milliseconds(800))
            SupportModel.shared.open()
        case "allgemein":
            // The profile has to land before the next page goes on top of it.
            toProfile()
            try? await Task.sleep(for: .milliseconds(800))
            navigator.openIt(.settings, in: section)
        case "allgemein-schnell":
            // Settings before the profile's intro sheet is due (it waits 450 ms): the sheet must stay away.
            toProfile()
            try? await Task.sleep(for: .milliseconds(150))
            navigator.openIt(.settings, in: section)
        case "film":
            section = .movies
            if let item = await first(movieShelf) { navigator.openIt(.title(item), in: .movies) }
        case "serie":
            section = .seriesList
            if let item = await first(seriesShelf) { navigator.openIt(.title(item), in: .seriesList) }
        default: break
        }
    }
    #endif

    #if DEBUG
    /// `-SwiftlyOpenProfile` opens the Profile page, `-SwiftlyOpenManagement` the management page behind its one row (the entry
    /// comes from the core, as for the row; `-SwiftlyOpenManagementTab requests|issues|server` picks the tab), so a window capture can show them without
    /// clicking. Used by the running-app proofs; nothing of it ships in Release.
    private func openForProof() async {
        let arguments = ProcessInfo.processInfo.arguments
        if arguments.contains("-SwiftlyProofSteps") { await proofSteps(arguments); return }
        let hub = arguments.firstIndex(of: "-SwiftlyOpenManagement")
        // `-SwiftlyOpenSettings settings|playback|presentation|subtitles`: the same flag as on the other Apple targets
        // (`-SwiftlyOpenPresentation` stays as the short form of `presentation`).
        let settingsPage = arguments.firstIndex(of: "-SwiftlyOpenSettings").flatMap { arguments.indices.contains($0 + 1) ? arguments[$0 + 1] : nil }
        let presentation = arguments.contains("-SwiftlyOpenPresentation") || settingsPage == "presentation"
        // `-SwiftlyProofSearch <term>`: the search page (`-SwiftlyOpenPage suche`) starts with that term.
        if let i = arguments.firstIndex(of: "-SwiftlyProofSearch"), arguments.indices.contains(i + 1) {
            WindowOffPull.searchTerm = arguments[i + 1]
        }
        // `-SwiftlyOpenPlayer film|serie`: opens the first title of that shelf in the player from the start, waits, pauses it
        // and opens the settings menu (`PlayerScreen.debugOpenLayer("pausemenu")`), then takes the shot.
        if let i = arguments.firstIndex(of: "-SwiftlyOpenPlayer"), arguments.indices.contains(i + 1) {
            let series = arguments[i + 1] == "serie"
            let shelf = series ? seriesShelf : movieShelf
            section = series ? .seriesList : .movies
            for _ in 0 ..< 40 where shelf.items.isEmpty { try? await Task.sleep(for: .milliseconds(250)) }
            if let item = shelf.items.first { controls.launch(item, since: 0) }
            for _ in 0 ..< 80 where controls.wish == nil { try? await Task.sleep(for: .milliseconds(250)) }
            // `-SwiftlyProofPlayerPlain`: the player as it plays, controls only, no menu on top.
            let plain = arguments.contains("-SwiftlyProofPlayerPlain")
            try? await Task.sleep(for: .seconds(plain ? 2 : 6))
            if !plain { NotificationCenter.default.post(name: LiveRun.openLayer, object: "pausemenu") }
            await proofShot(arguments)
            return
        }
        // `-SwiftlyOpenPage filme|serien|film|serie|...`: the same page names as the snapshot script (`play`).
        if let i = arguments.firstIndex(of: "-SwiftlyOpenPage"), arguments.indices.contains(i + 1) {
            await play(arguments[i + 1])
            let again = arguments.contains("-SwiftlyLiveSignInAgain")
            await proofShot(arguments, leaves: !again)
            // `-SwiftlyLiveSignInAgain <png path>` (r12-r8): then presses "Neu anmelden" of the failed page (the call the
            // button makes) and takes a second shot into that file.
            if let k = arguments.firstIndex(of: "-SwiftlyLiveSignInAgain"), arguments.indices.contains(k + 1),
               let shot = arguments.firstIndex(of: "-SwiftlyProofShot") {
                FileHandle.standardError.write(Data("[proof] Neu anmelden pressed\n".utf8))
                model.signInAgainFromPage()
                FileHandle.standardError.write(Data("[proof] signed out, session \(model.session == nil ? "gone" : "still there")\n".utf8))
                var second = arguments
                second[shot + 1] = arguments[k + 1]
                // `-SwiftlyLiveTapRow <png path>` (r12-r8): then taps the first "needs sign-in" row of the first page and shoots the form.
                let tap = arguments.firstIndex(of: "-SwiftlyLiveTapRow").flatMap { arguments.indices.contains($0 + 1) ? arguments[$0 + 1] : nil }
                await proofShot(second, leaves: tap == nil)
                if let tap {
                    NotificationCenter.default.post(name: .proofTapFirstRow, object: nil)
                    var third = arguments
                    third[shot + 1] = tap
                    third.append(contentsOf: ["-SwiftlyProofShotDelay", "2"])
                    await proofShot(third)
                }
            }
            return
        }
        // `-SwiftlyOpenSeerrTitle tv:3001`: a Seerr title page (art:tmdb id), the way a search hit opens it.
        if let i = arguments.firstIndex(of: "-SwiftlyOpenSeerrTitle"), arguments.indices.contains(i + 1) {
            let parts = arguments[i + 1].split(separator: ":")
            if parts.count == 2, let id = Int(parts[1]) {
                try? await Task.sleep(for: .seconds(2))
                navigator.openIt(.seerrTitle(SeerrHit(id: id, art: String(parts[0]), title: "", year: nil,
                                                      posterPath: nil, backdropPath: nil, state: .opened)), in: section)
            }
            await proofShot(arguments)
            return
        }
        // `-SwiftlyLiveOpen resignin` (with `-SwiftlyLiveRevoked`): the profile, then the "sign in again" form of that kind.
        if let route = LiveRun.resignInRoute {
            try? await Task.sleep(for: .seconds(2))
            toProfile()
            try? await Task.sleep(for: .seconds(1.5))
            navigator.openIt(.serverAdd(route), in: section)
            await proofShot(arguments)
            return
        }
        // Only `-SwiftlyProofShot`: the Start page as it is.
        guard hub != nil || presentation || settingsPage != nil || arguments.contains("-SwiftlyOpenProfile") else {
            await proofShot(arguments)
            return
        }
        FileHandle.standardError.write(Data("[proof] opening\n".utf8))
        try? await Task.sleep(for: .seconds(2))
        if presentation {
            // `-SwiftlyOpenPresentation`: Settings > Darstellung (the Startseite list with the Seerr rows).
            navigator.openIt(.presentation, in: section)
            await proofShot(arguments)
            return
        }
        if let settingsPage {
            switch settingsPage {
            case "settings": navigator.openIt(.settings, in: section)
            case "playback": navigator.openIt(.playback, in: section)
            case let name where name.hasPrefix("tree-"):
                // The core's tree pages (`-SwiftlyOpenSettings tree-home`): the profile first, then the page on top of it.
                toProfile()
                try? await Task.sleep(for: .seconds(1))
                let pages: [String: PageId] = ["home": .home, "playback": .playback, "subtitleLook": .subtitleLook, "serverSync": .serverSync,
                                               "advanced": .advanced, "tiles": .tiles, "seerr": .seerr, "homeAddRow": .homeAddRow]
                if let id = pages[String(name.dropFirst(5))] { navigator.openIt(.settingsPage(id), in: section) }
            case "subtitles":
                navigator.openIt(.playback, in: section)
                try? await Task.sleep(for: .seconds(1))
                navigator.openIt(.subtitleLook, in: section)
            default: break
            }
            await proofShot(arguments)
            return
        }
        toProfile()
        defer { Task { await proofShot(arguments) } }
        guard hub != nil else { return }
        let flow = ManagementEntryFlow()
        for _ in 0..<30 {
            await flow.load(model)
            if flow.entry != nil { break }
            try? await Task.sleep(for: .seconds(1))
        }
        guard let entry = flow.entry else { return }
        let route = ManagementHubRoute(entry)
        navigator.openIt(.management(route), in: section)
    }

    /// `-SwiftlyProofSteps "go:tiles;snap:a;back;go:home;scroll:400;snap:b;ask;snap:c;key:escape"` (with `-SwiftlyLiveSnapshot <dir>`): once the
    /// session is up, walks the settings pages from the profile, one step every 1.5 s. `go:<PageId>` pushes that page, `back` pops it,
    /// `scroll:<pt>` scrolls the page's scroll view to that offset, `ask` opens the Startseite reset question (its sheet is part of the
    /// next `snap:`), `snap:<name>` writes the window. The script lives here, in the one view that always exists; an earlier one
    /// inside `MacSettingsTree` never ran because no screen shows that view.
    private func proofSteps(_ arguments: [String]) async {
        guard let i = arguments.firstIndex(of: "-SwiftlyProofSteps"), arguments.indices.contains(i + 1) else { return }
        for _ in 0..<240 where model.session == nil { try? await Task.sleep(for: .milliseconds(250)) }
        try? await Task.sleep(for: .seconds(8))
        // The shots are compared with 1280 x 800 pt design windows: the content gets two columns there.
        if let w = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain }) { w.setContentSize(NSSize(width: 1280, height: 800)); w.center() }
        toProfile()
        let pages: [String: PagesTarget] = ["home": .settingsPage(.home), "playback": .settingsPage(.playback), "subtitleLook": .settingsPage(.subtitleLook),
                                            "serverSync": .settingsPage(.serverSync), "advanced": .settingsPage(.advanced), "tiles": .settingsPage(.tiles),
                                            "downloads": .settingsPage(.downloads), "seerr": .settingsPage(.seerr)]
        for step in arguments[i + 1].split(separator: ";").map(String.init) {
            try? await Task.sleep(for: .milliseconds(1500))
            if step.hasPrefix("snap:") { LiveRun.snapshot(String(step.dropFirst(5))) }
            else if step.hasPrefix("go:") { if let t = pages[String(step.dropFirst(3))] { navigator.openIt(t, in: section) } }
            else if step == "back" { navigator.back(in: section); try? await Task.sleep(for: .milliseconds(1000)) }
            else if step == "ask" { NotificationCenter.default.post(name: .proofResetAsk, object: nil) }
            else if step.hasPrefix("scroll:"), let y = Double(step.dropFirst(7)) { LiveRun.scrollFirst(to: y) }
        }
        LiveRun.event(["kind": "proof-steps", "done": true])
    }

    /// `-SwiftlyProofShot <png path>`: the window draws itself into that file a few seconds after the page opened
    /// (`screencapture -l` needs the Screen Recording right, which a scripted run does not have).
    private func proofShot(_ arguments: [String], leaves: Bool = true) async {
        guard let i = arguments.firstIndex(of: "-SwiftlyProofShot"), arguments.indices.contains(i + 1) else { return }
        // `-SwiftlyProofShotDelay <seconds>` (default 5) picks the moment, e.g. while Seerr is still answering.
        let delay = arguments.firstIndex(of: "-SwiftlyProofShotDelay").flatMap { arguments.indices.contains($0 + 1) ? Double(arguments[$0 + 1]) : nil } ?? 5
        try? await Task.sleep(for: .seconds(delay))
        // `-SwiftlyProofPull <points>`: first pull the page's scroll view down past its top by that much (the rubber band),
        // so the capture shows what is drawn above the content.
        if let k = arguments.firstIndex(of: "-SwiftlyProofPull"), arguments.indices.contains(k + 1), let pull = Double(arguments[k + 1]),
           let root = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil })?.contentView {
            // The topmost page: a page that was pushed away can stay in the tree with the same size, so on a tie the last one wins.
            var best: NSScrollView?
            func walk(_ view: NSView) {
                if let sv = view as? NSScrollView, sv.documentView != nil,
                   sv.bounds.width * sv.bounds.height >= (best.map { $0.bounds.width * $0.bounds.height } ?? 0) { best = sv }
                view.subviews.forEach(walk)
            }
            walk(root)
            if let sv = best {
                let top = -sv.contentInsets.top
                sv.contentView.scroll(to: NSPoint(x: 0, y: top - pull))
                sv.reflectScrolledClipView(sv.contentView)
                FileHandle.standardError.write(Data("[proof] pulled \(pull) past the top (inset \(sv.contentInsets.top), origin \(sv.contentView.bounds.origin.y))\n".utf8))
                try? await Task.sleep(for: .milliseconds(700))
                FileHandle.standardError.write(Data("[proof] origin after 700 ms \(sv.contentView.bounds.origin.y)\n".utf8))
            } else {
                FileHandle.standardError.write(Data("[proof] no scroll view found\n".utf8))
            }
        }
        // `-SwiftlyProofScroll <points>`: scrolls the topmost page down by that much before the picture (header proofs).
        if let k = arguments.firstIndex(of: "-SwiftlyProofScroll"), arguments.indices.contains(k + 1), let y = Double(arguments[k + 1]) {
            LiveRun.scrollFirst(to: y)
            try? await Task.sleep(for: .milliseconds(900))
        }
        // `-SwiftlyProofShotSeries <count> [-SwiftlyProofShotEvery <ms>]`: instead of one picture, `<count>` pictures
        // `<path>-NN-<ms since this call>.png` (the player's load end falls somewhere in between), then exit.
        if let k = arguments.firstIndex(of: "-SwiftlyProofShotSeries"), arguments.indices.contains(k + 1), let count = Int(arguments[k + 1]),
           let content = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil })?.contentView {
            let every = arguments.firstIndex(of: "-SwiftlyProofShotEvery").flatMap { arguments.indices.contains($0 + 1) ? Double(arguments[$0 + 1]) : nil } ?? 250
            // `-SwiftlyProofShotStrip <points>`: only that many points from the top (a much faster draw, so more frames per second).
            let strip = arguments.firstIndex(of: "-SwiftlyProofShotStrip").flatMap { arguments.indices.contains($0 + 1) ? Double(arguments[$0 + 1]) : nil }
            let region = strip.map { NSRect(x: 0, y: content.isFlipped ? 0 : content.bounds.height - $0, width: content.bounds.width, height: $0) } ?? content.bounds
            let base = (arguments[i + 1] as NSString).deletingPathExtension
            for n in 0..<count {
                let now = Date().timeIntervalSince1970
                if let store = content.bitmapImageRepForCachingDisplay(in: region) {
                    content.cacheDisplay(in: region, to: store)
                    try? store.representation(using: .png, properties: [:])?
                        .write(to: URL(fileURLWithPath: String(format: "%@-%03d-%.3f.png", base, n, now)))
                }
                // A window sheet is a window of its own: its picture goes next to the frame.
                if let sheetView = content.window?.attachedSheet?.contentView,
                   let sheetStore = sheetView.bitmapImageRepForCachingDisplay(in: sheetView.bounds) {
                    sheetView.cacheDisplay(in: sheetView.bounds, to: sheetStore)
                    try? sheetStore.representation(using: .png, properties: [:])?
                        .write(to: URL(fileURLWithPath: String(format: "%@-%03d-%.3f-sheet.png", base, n, now)))
                }
                try? await Task.sleep(for: .milliseconds(every))
            }
            exit(0)
        }
        FileHandle.standardError.write(Data("[proof] shooting, windows \(NSApp.windows.map { "\($0.isVisible)/\($0.contentView != nil)" })\n".utf8))
        guard let content = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil })?.contentView,
              let store = content.bitmapImageRepForCachingDisplay(in: content.bounds) else { return }
        content.cacheDisplay(in: content.bounds, to: store)
        var png = store.representation(using: .png, properties: [:])
        // `-SwiftlyProofShotLive`: the window as the window server composes it (blur layers, menus as child windows); `cacheDisplay`
        // draws neither a background blur nor a visual effect.
        if arguments.contains("-SwiftlyProofShotLive"), let window = content.window, let live = LiveRun.snapshotWithChildren(window) {
            try? live.write(to: URL(fileURLWithPath: arguments[i + 1]))
            // A window sheet is a window of its own: its picture goes next to the page's as `<path>-sheet.png`.
            if let sheet = window.attachedSheet, let png = LiveRun.snapshotWithChildren(sheet) {
                try? png.write(to: URL(fileURLWithPath: (arguments[i + 1] as NSString).deletingPathExtension + "-sheet.png"))
            }
            exit(0)
        }
        // A window sheet is a window of its own: draw it on top, where it hangs (top centre of its parent).
        if let window = content.window, let sheet = window.attachedSheet, let sheetView = sheet.contentView,
           let sheetStore = sheetView.bitmapImageRepForCachingDisplay(in: sheetView.bounds) {
            sheetView.cacheDisplay(in: sheetView.bounds, to: sheetStore)
            let canvas = NSImage(size: content.bounds.size)
            canvas.lockFocus()
            store.draw(in: content.bounds)
            let x = (content.bounds.width - sheetView.bounds.width) / 2
            let y = content.bounds.height - sheetView.bounds.height
            sheetStore.draw(in: NSRect(x: x, y: y, width: sheetView.bounds.width, height: sheetView.bounds.height))
            canvas.unlockFocus()
            if let tiff = canvas.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff) {
                png = rep.representation(using: .png, properties: [:])
            }
        }
        try? png?.write(to: URL(fileURLWithPath: arguments[i + 1]))
        // `exit`, not `terminate`: a terminate request can be held up, and `open -W` then waits for ever.
        if leaves { exit(0) }
    }
    #endif

    private func toProfile() {
        if let i = navigator.pages(section).firstIndex(of: .profile) {
            navigator.back(in: section, until: i + 1)
            return
        }
        toAccountBranch(animated: false)
        navigator.openIt(.profile, in: section)
    }

    private func execute(_ command: AppCommand) {
        // Behind a running player no menu command applies.
        guard controls.wish == nil else { return }
        switch command {
        case .start:  sectionSelect(.start)
        case .movies:  sectionSelect(.movies)
        case .seriesList: sectionSelect(.seriesList)
        case .watchlist: if model.watchlistShown { sectionSelect(.watchlist) }
        // **Only if it exists.** Without downloads switched on, the section is not in the
        // sidebar; then a shortcut must not open it either.
        case .downloads: if model.downloadsAn { sectionSelect(.downloads) }
        case .search:  sectionSelect(.search)
        case .live: if liveTv.available { sectionSelect(.live) }
        case .back:
            back()
        case .settings:
            // **Never twice on the stack.** Pages are distinguished by their id, and two equal
            // ones in a `ForEach` are an error, not a cosmetic problem. If the page lies somewhere
            // already, it stays as it is, since it is open.
            navigator.openIt(.settings, in: section)
        // These belong to the player; here, behind no movie, they do nothing.
        case .playToggle, .playBack, .playForward, .playFullscreen,
             .playPause, .louder, .quieter, .muted:
            break
        }
    }
}

// MARK: - Sidebar

extension MainView {

    /// With one entry, immediately; with several, ask first (design A): devices only, the
    /// device picker; a group alone, straight to "Beitreten"; otherwise the picker with
    /// both.
    fileprivate func badgePressed() {
        let groups = gemeinsam.badgeGroups
        if groups.isEmpty {
            if takeover.multiplePresent { selectionOpen = true }
            else if let a = takeover.offering { hereContinueWatching(a) }
        } else if takeover.offerings.isEmpty, groups.count == 1, let g = groups.first {
            gemeinsam.sheet = .join(g)
        } else {
            gemeinsam.sheet = .pick
        }
    }

    /// End it over there, continue here at the same position.
    ///
    /// Command first, then start: if ending fails, nothing happens here. Otherwise two
    /// audio tracks would play in the room.
    ///
    /// **The card grows from the row immediately** (design B, as on iPhone); the player
    /// opens under it without a fade (``HandoffStage``).
    fileprivate func hereContinueWatching(_ session: RemoteSession) {
        selectionOpen = false
        let stage = HandoffStage.shared
        handoffTask?.cancel()
        stage.start(title: session.running, model: model)
        handoffTask = Task {
            let wish = await takeover.wish(for: session, model: model)
            // Superseded: the newer choice belongs to the stage, not this response.
            guard !Task.isCancelled else { return }
            guard let wish else {
                stage.cancel("kein Plan oder Stopp abgelehnt")
                return
            }
            stage.playerComes(wish.item.id)
            var without = Transaction()
            without.disablesAnimations = true
            withTransaction(without) { controls.wish = wish }
        }
    }
}

struct Sidebar: View {
    let model: AppModel
    @Binding var section: Region
    /// What is playing on other devices; empty if nothing.
    var continueWatching: [RemoteSession] = []
    var adopt: () -> Void
    let toProfile: () -> Void
    /// The profile or something from it is open. Then no row at the top carries the
    /// selection, but the account at the bottom, the same rule as on iPad. Previously
    /// "Start" stayed highlighted while the profile was visible.
    var inAccount = false
    /// The server has Live TV: the row after Series.
    var liveAvailable = false
    /// Not the binding itself: a click on the already open section must close the account
    /// branch, and the binding's value does not change in that case.
    let sectionSelect: (Region) -> Void
    /// A bookmark under the rows: its detail page on the shown section's stack.
    var openTitle: (Item) -> Void = { _ in }

    @State private var gemeinsam = SharedModel.shared
    /// Where the offer row sits, globally; the picker grows from there.
    @State private var offeringFrame: CGRect = .zero

    /// Groups that can be joined; not if already in one.
    private var groups: [SharedGroup] {
        gemeinsam.badgeGroups
    }

    @Environment(\.keyboardMarkShown) private var focusMarkShown

    /// The package's one tab for a section: the filled icon twin when selected, the outline at rest.
    private func tab(_ fall: Region, shortcut: String? = nil) -> SwiftlyTabItem<Region> {
        let active = section == fall && !inAccount
        return SwiftlyTabItem(id: fall, title: Text(fall.label),
                              glyph: fall.tabAsset(selected: active).map { Image($0) } ?? Image(icon: fall.symbol, size: 18),
                              shortcut: shortcut, identifier: "sidebar-\(fall)")
    }

    var body: some View {
        // **The iPad's sidebar**: Start, Filme, Serien, Live TV where the
        // server has it, Anfragen while Seerr is connected; under them the bookmarks. Search and the profile stand in the
        // top row of the page (`PadTopSearch`); Downloads is a row on the profile page. The space for the window controls
        // stays at the top.
        let rows: [Region] = [.start, .movies, .seriesList] + (liveAvailable ? [.live] : [])
            + (model.seerr.connected ? [.requests] : [])
        SwiftlyTabBar(.sidebar, sections: [SwiftlyTabSection(id: 0, items: rows.map { tab($0, shortcut: shortcut($0)) })],
                      selected: inAccount ? nil : section, look: .app, typeface: .app,
                      topInset: Theme.sidebarTop, width: Theme.sidebarWidth,
                      focusShown: focusMarkShown,
                      below: model.watchlistShown
                          ? AnyView(SidebarBookmarks(model: model, openList: { sectionSelect(.watchlist) },
                                                     openTitle: { item, _ in openTitle(item) }))
                          : nil,
                      select: { sectionSelect($0) }) {

            // **Above the divider, not below.** The Mac has no profile picture at the top right;
            // the sidebar ends with the account. The offer belongs next to it, where the eye goes
            // anyway: the same place as the badge on iPhone and TV, in the shape of this bar.
            //
            // **Open groups count too** (design A): one row, one counter, not a second row that
            // pushes the account down.
            if !continueWatching.isEmpty || !groups.isEmpty {
                Button {
                    // The picker grows from this row (``Abzeichenursprung``).
                    BadgeOrigin.point = CGPoint(x: offeringFrame.midX, y: offeringFrame.midY)
                    adopt()
                } label: {
                    OfferingRow(continueWatching: continueWatching, groups: groups)
                }
                // Press feedback like any button; `PressRow` would put a rectangle under the
                // capsule.
                .buttonStyle(Theme.PressButton())
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
                    offeringFrame = $0
                }
                // **One inset on all sides it touches:** left, right and bottom use the same value.
                // Bottom used to be 4 against 12 at the sides, so the badge sat lower than it was
                // inset. The card grows from its center (`offeringFrame`), so it follows along.
                .padding([.horizontal, .bottom], Theme.badgeEdge)
                .transition(.opacity)
                // `Angebotszeile` provides the spoken label itself (title and what is playing).
            }

        }
        .animation(Theme.leap, value: continueWatching.map(\.id))
        .animation(Theme.leap, value: groups.map(\.id))
        .task { if model.views.isEmpty { await model.loadViews() } }
    }

    /// The menu's shortcut, shown at the end of the row (design: 11/500, quietest ink).
    private func shortcut(_ region: Region) -> String? {
        switch region {
        case .start: "⌘1"
        case .movies: "⌘2"
        case .seriesList: "⌘3"
        case .search: "⌘F"
        case .live: "⌘L"
        default: nil
        }
    }
}

/// Who is signed in, and where. At the bottom of the sidebar; on iPhone the same sits
/// at the top right as the profile icon.
// lint-components: allow own hover/press visual, no package part mode yet (see report)
struct ProfileRow: View {
    let model: AppModel
    /// The profile or something from it is open: this row then carries the selection, in
    /// the same form as a section row.
    var active = false
    @State private var hovers = false

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            symbolText
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: model.session?.userName ?? "—")
                    .font(.swiftly(SwiftlyTokens.TypeScale.labelGroup))
                    .foregroundStyle(active ? Theme.accent : Theme.font)
                    .lineLimit(1)
                Text(verbatim: model.serverName ?? "")
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionSmall))
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .lineLimit(1)
            }
            Spacer(minLength: 0)
            // Says where the row leads: profile and settings.
            Image(icon: "gearshape", size: 16)
                .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                .foregroundStyle(Theme.fontVeryQuiet)
                .accessibilityHidden(true)
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.sm)
        .frame(height: 48)
        .background(active ? Theme.accent.opacity(0.12)
                          : hovers ? Theme.hoverArea : .clear,
                    in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
        .accessibilityAddTraits(active ? .isSelected : [])
        .onHover { hovers = $0 }
        .animation(Theme.timeFloat, value: hovers)
    }

    /// The signed-in account's picture, 28 round.
    @ViewBuilder
    private var symbolText: some View {
        // **One circle** (design): the other accounts are one click away on the profile page.
        HStack(spacing: 0) {
            let image = model.userImageURL()
            ProfileCharacter(name: model.session?.userName ?? "?",
                          image: image, size: 28,
                          highlighted: false,
                          withoutImage: image.map { AccountSwitchTransition.shared.withoutImage.contains($0) } ?? false)
                // **The account switch lands here** (design D): a separate view per image URL, or the
                // old picture would show briefly on landing; and while the new one flies here, there is
                // none yet.
                .id(image)
                .opacity(AccountSwitchTransition.shared.transition.map { $0.replaced } ?? true ? 1 : 0)
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frameRect in
                    AccountSwitchTransition.shared.targetInBarReport(frameRect, size: 28, contentOff: 0)
                }
                // **The connected account lies on top.** An `HStack` with negative spacing draws in
                // layout order, so the second would otherwise lie on top, showing the picture of an
                // account nobody is signed into.
                .zIndex(1)
                // The upper circle is cut free, not the lower: a two-point seam in the sidebar color so
                // the circles do not touch. It lies behind the picture, otherwise it would cover the
                // accent ring.
                .background { Circle().fill(Theme.area).padding(-2) }
        }
    }

}


#if DEBUG
/// Runs `press` when the takeover model's `tapped` flag turns on (the Debug launch argument `-SwiftlyLiveTakeover`).
private struct LiveBadgeTap: ViewModifier {
    let tapped: Bool
    let press: () -> Void
    func body(content: Content) -> some View {
        content.onChange(of: tapped) { _, an in if an { press() } }
    }
}
#endif
