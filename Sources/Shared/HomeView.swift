import enum SwiftlyCore.HomeRowOrder
import func SwiftlyCore.homeLivePlace
import func SwiftlyCore.ruleTileTarget
import struct SwiftlyCore.StartPictures
import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// The home page. Rows of portrait posters, with whatever is in progress first.
struct HomeView: View {
    let model: AppModel

    /// `state` lets a test or a gate cell hand in a model that is already in some state.
    init(model: AppModel, state: HomeModel = HomeModel()) {
        self.model = model
        _state = State(initialValue: state)
    }

    @Environment(\.wide) private var wide
    @Environment(\.windowButtons) private var windowButtons
    @Environment(\.scenePhase) private var lifeStatus
    /// The home tab is the one in front.
    @Environment(\.sectionActive) private var sectionActive
    /// Read so the bat stops the moment either changes (`LookEffects`).
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
    #if DEBUG
    /// Inside the looks preview: the page scrolls and titles open under the sheet; playing and the settings stay off.
    @Environment(\.looksPreviewing) private var previewing
    #else
    private let previewing = false
    #endif

    /// Loading and ordering live in `HomeModel`, shared with the tvOS
    /// version.
    @State private var state: HomeModel
    #if os(iOS)
    /// The Live TV store the "Läuft gerade" shelf reads. Loaded here, on the page, because the shelf draws nothing while it
    /// is empty and a task on an empty view never starts.
    @State private var liveStore: LiveStore?
    #endif
    @State private var play: PlayRequest?
    @State private var prepares = false
    @State private var message: String?
    /// The Seerr block above the rows (arrival banner, "Angefragt", the manager's line); the core decides if it shows.
    @State private var seerr = SeerrHomeFlow()
    /// The two Seerr sections of the Start page (Einstellungen > Darstellung > Startseite): "Anfrage ist da" on, "Meine
    /// Anfragen" off until switched on. Same keys as the core's settings, so a switch there redraws this page.
    @AppStorage(SeerrArrival.hintKey) private var arrivalOn = true
    @AppStorage(SeerrArrival.requestsKey) private var requestsOn = false
    /// The title of an arrival card the viewer tapped: its page opens.
    @State private var arrivedPage: Item?
    #if DEBUG
    /// Proof hooks only: a person page and a season page opened by flag (`-SwiftlyOpenPerson`, `-SwiftlyOpenSeason`).
    @State private var proofPerson: PersonRoute?
    @State private var proofSeason: SeasonRoute?
    #endif
    /// Switching server signs out: ask for confirmation first.
    /// None of the requests succeeded.
    @State private var loadsNew = false
    #if DEBUG
    @State private var debugScroll = ScrollPosition()
    #endif
    /// **A silent server over rows that are already there** (the stored page, shown at once): the core says
    /// `Offline` once the refresh failed. The rows stay and the notice stands above them. Only for the two
    /// failures whose words are "does not answer"; the page without any rows has its full-page notice.
    private var noticeOverRows: Bool {
        state.disrupted && !state.allEmpty && (state.trouble == .unreachable || state.trouble == .server)
    }
    /// **Whether the notice stands above the rows.** It is a block of about 250 pt: coming or going, it moves
    /// every row below it. So it changes only while the page is at the top (`atTop`; scrolled down, the change
    /// waits for the way back, instead of pushing what the reader is looking at) and always in an explicit
    /// transaction, one eased move (`Motion.noticeMove`, none under Reduce Motion), never in one frame.
    @State private var noticeOpen = false
    @State private var atTop = true
    private var noticeShown: Bool { noticeOpen }
    private func settleNotice() {
        let want = noticeOverRows
        guard atTop, noticeOpen != want else { return }
        withAnimation(Motion.noticeMove) { noticeOpen = want }
    }
    /// **An account switch is running** (experiment `experiment-glas`): the rows are
    /// off and only return once there is content and the profile page is closed,
    /// then staggered (``Reihenauftritt``).
    @State private var change = false

    /// The rows are showing; no switch in progress. On a tap in the profile picker
    /// they go off immediately, before the account changes.
    private var showItem: Bool { !change && !AccountSwitchTransition.shared.waits && !LaunchEntrance.shared.hold && !seerr.holdsPage(model) }
    /// The rows are in the tree, except between the tap and the release.
    private var built: Bool { showItem || structure || LaunchEntrance.shared.building }
    @State private var structure = false

    /// There is something to show and nothing in front of it anymore.
    private var released: Bool {
        (!state.allEmpty || state.loaded) && !AccountSwitchTransition.shared.waits
    }


    /// The rows in their page frame: the iPhone/iPad/Mac tab frame, or on the TV just the rows (its tab bar sits above).
    @ViewBuilder private var framed: some View {
        #if os(tvOS)
        // The TV has its own frame (the tab bar on top); the rows are the same view, below the bar.
        content.padding(.top, Theme.contentTop)
        #else
        TabPage(Text(Region.start.name), model: model, inactive: previewing, titleless: true,
                // The top glow arrives with the first row, not before (the launch picker holds both).
                glowImage: LaunchEntrance.shared.hold ? nil : glowImage) { content }
        #endif
    }

    var body: some View { stageB }

    // The long modifier chain in two halves: one expression this size does not type-check in reasonable time.
    private var stageA: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()

            // **A root page in the tab frame** (``TabPage``): header, scroll fade, the look's glow (it goes up with the
            // rows; nothing for the original look), margins and the scroll to the top come from there.
            framed
                .onChange(of: glowImage, initial: true) { _, url in if let url { StartGlow.image = url } }
                .onChange(of: driftPictures, initial: true) { _, urls in
                    // Right after an account switch the rows are still the ones of the account before.
                    if !state.outdated(model) { StartPictures().keep(urls, of: model.session) }
                }
                // Below the header and the takeover selection, above the content; see
                // `sectionBar()`.
                .sectionBar()

            // **Now and then a bat across the page**, in a seasonal look's window, never during
            // playback or with "Reduce Motion". Above the rows and the header, also under the
            // looks panel. It cannot be touched.
            BatLayer(playing: model.playerOpen, foreground: lifeStatus == .active && sectionActive,
                     reduceMotion: reduceMotion, lowPower: lowPower)
                .ignoresSafeArea()
            Color.clear.frame(width: 0, height: 0)
                .onReceive(NotificationCenter.default.publisher(for: .NSProcessInfoPowerStateDidChange)
                    .receive(on: DispatchQueue.main)) { _ in
                    lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
                }

            if let message {
                SwiftlyToast(text: message) { self.message = nil }
            }

            // **`allEmpty`, not three separate checks.** This used to check Continue
            // Watching, Next Episode and the combined new-additions row, but not the
            // separate "New Movies" and "New Series" rows. With "split new additions" on and
            // nothing in progress, "Nothing here yet" was laid **over** a full home page:
            // `recent` is always empty then, because the titles are in the separate rows.
            // Mac and TV have always asked `allEmpty`; only this older copy remained here.
            if state.loaded, state.allEmpty, !liveShelfFilled {
                // The "when" for the "how" from `Leerzustand`: without an animated insertion,
                // the `.transition` there has no effect.
                notPresent
                    .padding(.bottom, wide ? 0 : Theme.stripHeight)
                    .animation(Theme.reveal, value: state.loaded)
        // The "when" for the "how" above: the genre rows cross-fade when they arrive.
        .animation(Theme.reveal, value: state.genreRails.map(\.name))
        .animation(Theme.reveal, value: state.disrupted)
        .animation(Theme.reveal, value: libraries.map(\.id))
            }
        }
        // **Refetch after watching, with no grace period.**
        //
        // When someone returns from the player they have just moved the position, so
        // "Continue Watching" is certainly stale, and the episode may be finished and no
        // longer belong in the row.
        // **The setting takes effect immediately, not on the next pull.**
        //
        // Toggling changes which rows exist at all, and those are only known after a new
        // fetch. Without this, the setting only showed after a manual reload and looked
        // like it did nothing.
        //
        // **One `task`, not two**, as on tvOS. There was an additional plain
        // `.task { if !state.loaded … }`; both ran on appearing, the second still saw
        // `loaded` as false and fetched all rows a second time (two runs in the same
        // millisecond).
        .task(id: loadKey) {
            // **Not again on coming back from a pushed page.** The stack keeps Start as its root, but SwiftUI restarts a
            // root's `.task` when the page above is popped; the whole load (core model, settings, row adoption on the
            // main thread) then ran inside the pop's frames. Same key and rows already there: nothing is owed
            // (a changed setting changes the key; a stale page is the job of `catchUp` and the foreground check).
            if state.loaded, loadedKey == loadKey, !AccountSwitchTransition.shared.waits { return }
            loadedKey = loadKey
            // If an account switch is running, it does the loading, not the return to the
            // page that coincides with it (otherwise it would fetch the old account again).
            let counter = model.accountSwitch
            if AccountSwitchTransition.shared.waits {
                // The page of a first sign-in is built inside the switch and the counter does not
                // move, so `onChange(of: model.accountSwitch)` never loads it: this run waits the
                // switch out and does it. When the counter moved, that handler does.
                await AccountSwitchTransition.shared.untilIdle()
                guard !Task.isCancelled, counter == model.accountSwitch, state.firstLoadOwed else { return }
            }
            await load()
        }
        // **Do not hang it on `phase`.** During an account switch it is already
        // `.ready` and does not change, so the home page never reloaded and showed the
        // previous account's titles. On tvOS this is exactly what `accountSwitch` is for:
        // the counter exists for this.
        // The finished downloads reach the core when they change (they load after the page; B23 "Geladen" offline).
        .onChange(of: model.downloads.entries) { _, _ in state.feedDownloaded(model) }
        .onChange(of: model.accountSwitch) { _, _ in
            // First off, then load, then staggered in (experiment `experiment-glas`).
            // The launch picker's choice: Start stands held by the entrance and its rows come in on the v3 timeline, at their
            // fixed places (the shapes), filling when the answer arrives. No page-wide hold, no waiting for the load.
            if LaunchEntrance.shared.hold {
                Task { await load() }
                return
            }
            AccountSwitchTransition.note("wechsel: startseite blendet aus")
            change = true
            Task {
                await load()
                if change, released { reveal() }
            }
        }
        .onChange(of: released) { _, now in
            if now, change { reveal() }
        }
        // The gift sheet and "What's new" wait for a loaded home page (`GiftFlow`).
        .onChange(of: state.standsForSheets && sectionActive, initial: true) { _, shown in
            if !previewing { GiftFlow.shared.homeVisible(shown) }
        }
        .onDisappear {
            if !previewing { GiftFlow.shared.homeVisible(false) }
        }
        // Refetch happens after the end report, not on closing: when closing, it is
        // still in flight (`AppModel.playbackEnded`).
        .catchUp(at: model.pagesRefresh) { Task { await load() } }
        .asksWhenServerSilent(model, silent: state.silent && !previewing) { await rowsLoad() }
    }

    private var stageB: some View {
        stageA
        // Return to the foreground (30 s grace): someone who kept
        // watching on another device does not see yesterday's state.
        .onChange(of: lifeStatus) { _, new in
            guard new == .active, state.needsRefresh,
                  !AccountSwitchTransition.shared.waits else { return }
            Task { await load() }
        }
        // Seerr signs in after the first rows: the block follows when the connection comes or goes (shared modifier).
        .seerrHomeReload(seerr, model: model)
        #if os(iOS)
        // Builds the big player's and Profile's view types once while Start is idle, so their first open does not
        // stall (see `FirstOpenPrewarm`).
        .task { await FirstOpenPrewarm.once(model: model) }
        #endif
        #if DEBUG
        // Proof hook: `-SwiftlyOpenSeries <id>` opens that series page straight from a bare stand-in (id only, no season
        // count), as a link or a cold open does, so a recording sees the page's very first frames.
        .task {
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyOpenSeries"), at + 1 < args.count else { return }
            try? await Task.sleep(for: .seconds(4))
            let json = #"{"Id":"\#(args[at + 1])","Name":"","Type":"Series"}"#
            arrivedPage = try? JSONDecoder().decode(Item.self, from: Data(json.utf8))
        }
        #if !os(tvOS)
        // Proof hook: `-SwiftlyOpenEpisode <seriesId>` opens a bare episode stand-in the way a tile does (`none` = an episode that
        // names no series), so a run sees the waiting, the failed and the arrived state of the page an episode leads to.
        .task {
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyOpenEpisode"), at + 1 < args.count else { return }
            try? await Task.sleep(for: .seconds(4))
            let series = args[at + 1] == "none" ? "" : #","SeriesId":"\#(args[at + 1])""#
            arrivedPage = try? JSONDecoder().decode(Item.self, from: Data(#"{"Id":"ep-proof","Name":"","Type":"Episode"\#(series)}"#.utf8))
        }
        #endif
        // Proof hooks: `-SwiftlyOpenPerson <id>:<name>` and `-SwiftlyOpenSeason <seriesId>:<seasonId>` open those pages the
        // way a cast tile and a season row do (their own routes), so a walkthrough sees them without a tap.
        .task {
            let args = ProcessInfo.processInfo.arguments
            func value(_ flag: String) -> [String]? {
                guard let at = args.firstIndex(of: flag), at + 1 < args.count else { return nil }
                let parts = args[at + 1].split(separator: ":").map(String.init)
                return parts.count == 2 ? parts : nil
            }
            guard value("-SwiftlyOpenPerson") != nil || value("-SwiftlyOpenSeason") != nil else { return }
            try? await Task.sleep(for: .seconds(4))
            if let p = value("-SwiftlyOpenPerson") {
                proofPerson = PersonRoute(person: Person(id: p[0], name: p[1], type: "Actor"), origin: nil)
            }
            if let p = value("-SwiftlyOpenSeason") {
                let series = try? JSONDecoder().decode(Item.self, from: Data(#"{"Id":"\#(p[0])","Name":"","Type":"Series"}"#.utf8))
                let season = try? JSONDecoder().decode(Item.self, from: Data(#"{"Id":"\#(p[1])","Name":"","Type":"Season","SeriesId":"\#(p[0])"}"#.utf8))
                if let series, let season { proofSeason = SeasonRoute(series: series, season: season) }
            }
        }
        .navigationDestination(item: $proofPerson) { route in PersonView(model: model, route: route) }
        #if !os(tvOS) // the TV pushes its own pages (Sources/tvOS/MainView.swift)
        .navigationDestination(item: $proofSeason) { route in SeasonView(model: model, series: route.series, season: route.season) }
        #endif
        // Proof hook: `-SwiftlyAutoPlay` starts the first Continue Watching title once, so a run can check the player's turn.
        // Once only: the task runs again when Start reappears after the player, and a second player under test spoiled
        // the close measurements (PlayerRecedeTests).
        // `-SwiftlyAutoPlayAfter <seconds>` sets the pause after the row arrived (default 2): a test that measures Start's
        // header first needs more than its snapshots take.
        .task {
            let args = ProcessInfo.processInfo.arguments
            guard args.contains("-SwiftlyAutoPlay"), !AutoPlayProof.fired else { return }
            AutoPlayProof.fired = true
            for _ in 0..<20 where state.continueWatching.isEmpty { try? await Task.sleep(for: .milliseconds(500)) }
            var pause = 2.0
            if let at = args.firstIndex(of: "-SwiftlyAutoPlayAfter"), at + 1 < args.count, let s = Double(args[at + 1]) { pause = s }
            try? await Task.sleep(for: .seconds(pause))
            // `-SwiftlyAutoPlayEpisode <series id>`: that series' first episode instead (the Folgen menu needs a series).
            var episode: Item?
            if let e = args.firstIndex(of: "-SwiftlyAutoPlayEpisode"), e + 1 < args.count {
                episode = await model.episodes(series: args[e + 1], season: nil)?.first
            }
            if let first = episode ?? state.continueWatching.first { launch(first) }
        }
        // Proof hook (GestureProofTests P32): `-SwiftlyPlayDuringClose` starts the first Continue Watching title 0.3 s after
        // a title page began to close, while its card still flies back (the player left with the closing page).
        .onReceive(NotificationCenter.default.publisher(for: .swiftlyTitleCoverCloses)) { _ in
            guard ProcessInfo.processInfo.arguments.contains("-SwiftlyPlayDuringClose") else { return }
            Task {
                try? await Task.sleep(for: .milliseconds(300))
                AppLog.writeOut("[Probe] Abspielen während des Schließens")
                if let first = state.continueWatching.first { launch(first) }
            }
        }
        #endif
        #if !os(tvOS) // the TV pushes its own pages (Sources/tvOS/MainView.swift)
        .navigationDestination(item: $arrivedPage) { title in
            if title.type == "Series" {
                SeriesDetailView(model: model, series: title)
            } else if title.opensCollection {
                CollectionView(model: model, collection: title, art: nil)
            } else if title.type == "Episode" {
                // An episode has no page of its own: it leads to its season, as ``TitlePage`` says.
                SeasonTarget(model: model, episode: title)
            } else {
                ItemDetailView(model: model, item: title)
            }
        }
        #endif
        #if !os(tvOS) // the TV's player is opened by its own main view (`tvPlayForward`)
        .playerCover(item: $play) { wish in
            PlayerScreen(model: model, item: wish.item,
                         plan: wish.plan, startAt: wish.startAt)
        }
        #else
        .tvPlayForward($play)
        #endif
    }

    /// Instead of an empty black screen: say what is going on and offer a way back.
    ///
    /// The text names the server address. That is the real gain: it shows at a
    /// glance whether the server is down or you are on the wrong network. Before, it
    /// only said something had failed.
    @ViewBuilder private var notPresent: some View {
        if state.disrupted {
            SwiftlyStatusPage.serverDived(model, loads: loadsNew, trouble: state.trouble,
                                         retry: { newTry() })
        } else {
            SwiftlyStatusPage(
                symbol: "tray",
                title: "Hier ist noch nichts",
                text: "Sobald auf deinem Server etwas liegt, taucht es hier auf.",
                quiet: ("Aktualisieren", { newTry() }))
        }
    }

    /// **The empty state accounts for the nav bar.**
    ///
    /// It is centered in the whole window, and when narrow the bottom 54 pt of that
    /// lie under the bar: the block sat visibly too low, while it was centered on the
    /// library page. The same number the scroll areas keep free as `contentMargins`.

    private func newTry() {
        loadsNew = true
        Task {
            await load()
            loadsNew = false
        }
    }

    private var content: some View {
        ScrollView {
            // **Lazy stack again.** The old full stack was a workaround for the lazy stack's height estimate (the last
            // row appeared late, vanished when scrolling up). Every rail now has a fixed height (`railsHeightValue`),
            // so there is nothing to estimate, and a full stack built every row's tiles, pictures, menu and zoom
            // source at Start open and on every reload. The row uses a `LazyHStack`, and every image is decoded only
            // as large as it is shown.
            LazyVStack(alignment: .leading, spacing: Theme.railsSpacing) {
                // **The rows stand before they have content.** Instead of a spinner in the
                // middle of the page: two rows in their shape that cross-fade once the titles
                // are there. You see at once what kind of page it will be.
                // Not during an account switch: the page stays empty until the rows come in
                // staggered.
                if !state.loaded, showItem || LaunchEntrance.shared.building {
                    RailsPlaceholder(landscape: true).railEntrance(1, present: showItem)
                    RailsPlaceholder().railEntrance(2, present: showItem)
                }
                // **A silent server over rows that are already there** (the stored page, shown at once): the
                // core says `Offline` once the refresh failed, and the page used to draw nothing for it, because
                // the full-page notice (`notPresent`) only comes when there are no rows. The rows stay; the
                // same section notice as everywhere else stands above them. Only for the two failures whose
                // words are "does not answer" (a refused sign-in or an unreadable answer have their own page).
                if noticeShown {
                    DisturbHint(model: model, retry: { newTry() }, spacingTop: 0, loads: loadsNew)
                        .transition(.opacity)
                }
                // **Genres as chips, at the very top**, when enabled. An entry point, not
                // content: a tap opens the genre.
                // **Not built at all during the switch** (experiment `experiment-glas`): on tap
                // the old account's rows are gone immediately, so nothing flashes behind the
                // page going back, and whatever arrives mid-flight is neither set nor decoded.
                // Only after landing.
                if built {
                if model.genreChips, !model.startGenres.isEmpty {
                    genreChips.railEntrance(0, present: showItem)
                }
                // **Seerr's two sections stand in the row order below** like any other row, loaded together with the
                // rows (`load()`). Their room is reserved from the first frame (the shape of the last start, blank) and
                // they fade in over it, so the rows never move. Nothing at all without Seerr or with nothing to say.
                // **The fixed rows, libraries and collections in ONE configured order**
                // (Settings → Appearance → Home; the core heals the stored list). A library row
                // has its name as the title and opens the library or collection.
                // **"Läuft gerade" is a row of the same list** (`live:now`, only while Live TV is on): the core puts it
                // behind Continue watching and Next episode until the user drags it elsewhere in Settings → Startseite.
                // **Offline, the titles on this device come first** ("Geladen", the core's first rail while the server
                // does not answer, B23).
                if let r = state.downloadedRail {
                    Rail(model: model, title: "", name: r.name, items: r.items,
                         // Offline the title page cannot load: a tap plays the file on the device, as on the Downloads page.
                         direct: playDownloaded,
                         looks: state.rustTileLooks(rail: "downloaded", on: model.coreServes))
                        .transition(.opacity)
                        .railEntrance(0, present: showItem)
                }
                // The rare support hint stands under "Weiterschauen"; without that row it is the first thing.
                #if !os(tvOS)
                if hintShown, hintRail == nil { SupportAsk() }
                #endif
                ForEach(Array(orderedRows.enumerated()), id: \.element.id) { i, row in
                    switch row {
                    case .live:
                        liveShelf

                    case .fixed(let rail):
                        pinned(rail).railEntrance(i + 1, present: showItem)
                        #if !os(tvOS) // the TV has its own support page
                        if rail == hintRail { SupportAsk() }
                        #endif
                    case .seerrArrival:
                        if state.loaded {
                            SeerrHomeBlock(part: .arrival, flow: seerr, model: model, play: playArrival, open: openArrival)
                                .railEntrance(i + 1, present: showItem)
                        }
                    case .seerrRequests:
                        if state.loaded {
                            SeerrHomeBlock(part: .requests, flow: seerr, model: model, play: playArrival, open: openArrival)
                                .railEntrance(i + 1, present: showItem)
                        }
                    case .library(let r):
                        Rail(model: model, title: "", name: r.name, items: r.items,
                              target: CollectionRoute(collection: model.startLibraries.first { $0.id == r.id }?.item
                                                    ?? Item(id: r.id, name: r.name), art: nil),
                              allLink: true,
                              looks: state.rustTileLooks(rail: "library:\(r.id)", on: model.coreServes))
                            .transition(.opacity)
                            .railEntrance(i + 1, present: showItem)
                    }
                }
                ForEach(Array(state.genreRails.enumerated()), id: \.element.id) { j, r in
                    Rail(model: model, title: "", name: r.name, items: r.items,
                          looks: state.rustTileLooks(rail: "genre:\(r.name)", on: model.coreServes))
                        .transition(.opacity)
                        .railEntrance(orderedRows.count + 1 + j, present: showItem)
                }
                }
                // The "Libraries" row is gone; Movies and Series are now in the bar below.
            }
            .padding(.top, SwiftlyTokens.Spacing.sm)
            // In the looks preview the page stays in use: a title opens its page under the look sheet; what is not for looking (play, "Alle", settings) is off, in `Rail`.
            // **As wide as the page, even without content.** The scroll area takes its
            // width from its content; measured in the simulator: with an empty home page it
            // shrank to zero, and the bar below, which sits on it as an overlay, with it.
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .animation(Theme.reveal, value: state.loaded)
        // The notice above the rows opens and closes in an explicit transaction (`settleNotice`), only at the top.
        .onAppear { noticeOpen = noticeOverRows }
        #if os(iOS)
        // Restarts when Live TV availability arrives (asked after the first frame), then loads the list.
        .task(id: "\(model.session?.accountKey ?? "")|\(model.liveTvOn)") {
            guard model.liveTvOn else { liveStore?.stopObserving("home"); liveStore?.listInSight("home", false); liveStore = nil; return }
            // Coming back from a pushed page restarts this task: observe again, but do not `open()` the guide (four
            // intents and a refresh on the main thread, inside the pop) for the store that was already open.
            let store = LiveStore.shared(app: model)
            let fresh = liveStore !== store
            liveStore = store
            store?.startObserving("home")
            if fresh { store?.open() }
        }
        .onDisappear { liveStore?.stopObserving("home") }
        .showsChannelList("home", host: liveStore)
        #endif
        .onChange(of: noticeOverRows) { _, _ in settleNotice() }
        .onChange(of: atTop) { _, _ in settleNotice() }
        // The "when" for the "how" above: the genre rows cross-fade when they arrive.
        .animation(Theme.reveal, value: state.genreRails.map(\.name))
        .swiftlyNoScrollBars()
        #if DEBUG
        // Proof hook: `-SwiftlyHomeScrollY <pt>` scrolls the page that far after the rows arrived (screenshots of the bars).
        .scrollPosition($debugScroll)
        .task {
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyHomeScrollY"), at + 1 < args.count, let y = Double(args[at + 1]) else { return }
            try? await Task.sleep(for: .seconds(6))
            debugScroll.scrollTo(y: y)
        }
        #endif
        // Only the flip changes anything here, so scrolling does not rebuild the page.
        .onScrollGeometryChange(for: Bool.self) {
            $0.contentOffset.y + $0.contentInsets.top < 40
        } action: { _, atTop in
            self.atTop = atTop
        }
        .swiftlyRefreshable {
            await load()
        }
    }

    /// From the continue rows straight into the episode, without an intermediate
    /// page.
    /// **"Aus Weiterschauen entfernen": gone in the first frame.** The row loses the title at once with its normal change
    /// motion (the neighbours close up, an emptied row goes), the request runs in the background, and only a refusal puts
    /// the title back with a short message. Before, the row waited for the round trip and the reload.
    private func removeFromContinue(_ item: Item) {
        withAnimation(Theme.reveal) { state.takeOutOfContinue(item, model: model) }
    }

    /// "Abspielen" on the arrival banner: a film starts, a series opens its page.
    /// "Abspielen" on an arrival card: starts the title (a series: its next episode up) and never only opens a page.
    private func playArrival(_ libraryId: String) {
        Task {
            guard let item = await model.item(id: libraryId) else {
                message = String(localized: "Der Server hat keine Datei zu diesem Titel.")
                return
            }
            if item.type == "Series" {
                guard let episode = await model.episodeToPlay(series: item) else {
                    message = String(localized: "Der Server hat keine Datei zu diesem Titel.")
                    return
                }
                launch(episode)
            } else {
                launch(item)
            }
        }
    }

    /// A tap on the card or its cover: the title's page.
    private func openArrival(_ libraryId: String) {
        Task {
            guard let item = await model.item(id: libraryId) else {
                message = String(localized: "Der Server hat keine Datei zu diesem Titel.")
                return
            }
            arrivedPage = item
        }
    }

    /// The core says what a tap on the Continue Watching row does; `nil` leaves the tap to the tile's own page.
    private func continueDirect() -> ((Item) -> Void)? {
        guard ruleTileTarget(rail: .continueWatching, itemType: nil, hasSeries: false, collectionType: nil) == .play else { return nil }
        return { launch($0) }
    }

    /// Plays a title of the "Geladen" row from disk at its remembered position (same as `DownloadsView.playItem`).
    private func playDownloaded(_ item: Item) {
        Theme.jerk(.medium)
        Task {
            guard let entry = model.downloads.entries(for: item.id), let plan = await model.plan(for: item.id) else { return }
            play = PlayRequest(item: entry.asItem, plan: plan, startAt: entry.resumeFrom ?? 0)
        }
    }

    private func launch(_ item: Item, line: Int = #line) {
        // On press, not after the answer (see `Theme.jerk`).
        Theme.jerk(.medium)
        // **No spinner on the tile.** Dimmed with a spinner the start looked jerky; the
        // player should simply open.
        // Fetched fresh: the position in the list entry is often stale. A title with several
        // versions starts its default one.
        PlayRequest.start(item, freshValue: true,
                          model: model, prepares: $prepares,
                          // Instead of silence: say that it failed.
                          missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                          line: line, play: { play = $0 })
    }

    #if !os(tvOS)
    private var hintShown: Bool { state.loaded && SupportModel.shared.cardVisible }

    /// The row the support hint stands under, while both are there.
    private var hintRail: StartRail? {
        guard hintShown, !state.continueWatching.isEmpty else { return nil }
        return orderedRows.contains { if case .fixed(.continueWatching) = $0 { true } else { false } } ? .continueWatching : nil
    }
    #endif

    /// One fixed row: the same layout as before, but fetchable individually so the
    /// order from Settings applies.
    @ViewBuilder
    private func pinned(_ rail: StartRail) -> some View {
        switch rail {
        case .continueWatching:
            if !state.continueWatching.isEmpty {
                Rail(model: model, title: "Weiterschauen",
                      items: state.continueWatching, landscape: true, remainingTime: true,
                      // The core says what a tap on this row does: continue watching plays.
                      direct: continueDirect(),
                      remove: removeFromContinue,
                      looks: state.rustTileLooks(rail: rail.rawValue, on: model.coreServes))
            }
        case .nextEpisode:
            if !state.nextEpisode.isEmpty {
                // Without 'direkt': an episode not yet started should be looked at first, not
                // started immediately. Only 'Weiterschauen' jumps straight into playback.
                Rail(model: model, title: "Nächste Folge", items: state.nextEpisode,
                      looks: state.rustTileLooks(rail: rail.rawValue, on: model.coreServes))
            }
        // Here the tap leads to the page: what you have not started you want to look at
        // first.
        case .newMovies:
            // A small server (core: one "mediathek" row) never fills the split rows; its one row stands where the first
            // of them would, else it was never drawn with "split new additions" on.
            if let small = state.smallRow {
                Rail(model: model, title: "", name: small.title, items: small.items, newAccess: true,
                      looks: state.rustTileLooks(rail: "mediathek", on: model.coreServes))
            } else if !state.newMovies.isEmpty {
                Rail(model: model, title: "Zuletzt hinzugefügte Filme",
                      items: state.newMovies, jump: rail.libraryJump, allLink: true, newAccess: true,
                      looks: state.rustTileLooks(rail: rail.rawValue, on: model.coreServes))
            }
        case .newSeries:
            if !state.newSeries.isEmpty {
                Rail(model: model, title: "Zuletzt hinzugefügte Serien",
                      items: state.newSeries, jump: rail.libraryJump, allLink: true, newAccess: true,
                      looks: state.rustTileLooks(rail: rail.rawValue, on: model.coreServes))
            }
            // The core splits the anime off the new series; it follows right behind and hides when empty.
            if !state.newAnime.isEmpty {
                Rail(model: model, title: "Zuletzt hinzugefügte Anime",
                      items: state.newAnime, jump: rail.libraryJump, allLink: true, newAccess: true,
                      looks: state.rustTileLooks(rail: "neueAnime", on: model.coreServes))
            }
        case .newArrivals:
            if let small = state.smallRow {
                Rail(model: model, title: "", name: small.title, items: small.items, newAccess: true,
                      looks: state.rustTileLooks(rail: "mediathek", on: model.coreServes))
            } else if !state.recent.isEmpty {
                Rail(model: model, title: "Zuletzt hinzugefügt",
                      items: state.recent, newAccess: true,
                      looks: state.rustTileLooks(rail: rail.rawValue, on: model.coreServes))
            }
        }
    }

    /// Your genres as chips, the same ones that would otherwise be rows.
    /// Corner like a button, not round: round is what an image is.
    private var genreChips: some View {
        ScrollView(.horizontal) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                ForEach(model.startGenres, id: \.self) { name in
                    NavigationLink(value: GenreRoute(name: name)) {
                        // From the server, so not translated.
                        Text(verbatim: name).lineLimit(1)
                    }
                    .buttonStyle(SwiftlyChipStyle(selected: false))
                    .appParts()
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
        .swiftlyNoScrollBars()
    }

    /// What the Start load depends on; the `.task` restarts, and reloads, only when this changes.
    private var loadKey: String {
        "\(model.newAccessDisconnected)|\(oneRow)|\(model.genreChips)|\(model.startGenres.joined(separator: "|"))|\(model.startLibraries.map(\.id).joined(separator: "|"))|\(model.effectiveLibrariesOff.joined(separator: "|"))"
    }
    /// Continue Watching and Next Up as one row: like the split of the new arrivals it changes which rows exist.
    @AppStorage("weiterschauenEineReihe") private var oneRow = false
    @State private var loadedKey: String?

    private func load() async {
        AccountSwitchTransition.note("startseite: laden (konto \(model.accountSwitch))")
        #if DEBUG
        // `-SwiftlyStartDelay <seconds>`: Start's server answers come late, to try slow loading (the shapes stay, the rows fill).
        if let late = LiveRun.value("-SwiftlyStartDelay").flatMap(Double.init), late > 0 { try? await Task.sleep(for: .seconds(late)) }
        #endif
        let interval = AccountSwitchTransition.symbolText.beginInterval("startseiteLaden")
        let a = CACurrentMediaTime()
        // What the core raises by itself (a refused removal puts the title back) shows with the row's change motion.
        state.rowMotion = { apply in withAnimation(Theme.reveal) { apply() } }
        // The Seerr block is read next to the rows, so both are there at the same moment.
        async let seerrLoad: Void = seerr.load(model)
        await rowsLoad()
        await seerrLoad
        AccountSwitchTransition.symbolText.endInterval("startseiteLaden", interval)
        AccountSwitchTransition.note("startseite: geladen nach \(Int((CACurrentMediaTime() - a) * 1000)) ms")
    }

    /// The media server's rows alone: what the page asks by itself while that server is silent (Seerr has its own state).
    private func rowsLoad() async {
        if model.coreServes {
            await state.loadRust(model)
        } else {
            await state.load(model)
        }
    }

    /// The Start page switch of the "Läuft gerade" row (`startLive`, the same key the settings write).
    @AppStorage("startLive") private var liveRowOn = true

    /// "Läuft gerade" has tiles: the page is not empty, so the empty state must not lie over the row.
    private var liveShelfFilled: Bool {
        #if os(iOS)
        guard model.liveTvOn, let liveStore else { return false }
        return !liveStore.onNow.isEmpty || liveStore.lastChannel != nil
        #else
        return false
        #endif
    }

    @ViewBuilder private var liveShelf: some View {
        #if os(iOS)
        if model.liveTvOn { LiveNowShelf(store: liveStore) }
        #endif
    }

    private var libraries: [Home.LibraryRail] {
        state.libraryRails(for: model.startLibraries)
    }

    private enum OrderedRow: Identifiable {
        case fixed(StartRail)
        case seerrArrival
        case seerrRequests
        case live
        case library(Home.LibraryRail)
        var id: String {
            switch self {
            case .live: HomeRowOrder.live
            case .fixed(let rail): rail.rawValue
            case .seerrArrival: HomeRowOrder.seerrArrival
            case .seerrRequests: HomeRowOrder.seerrRequests
            case .library(let r): HomeRowOrder.libraryId(r.id)
            }
        }
    }

    /// The visible rows in the combined order: hidden or non-fitting fixed rows and libraries without
    /// content drop out.
    private var orderedRows: [OrderedRow] {
        let fixed = Set(fixedRails)
        let byId = Dictionary(libraries.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        return model.rowOrder.compactMap { id in
            // The core lists the Seerr sections only while Seerr is connected; each one has its own switch.
            if id == HomeRowOrder.seerrArrival { return arrivalOn ? OrderedRow.seerrArrival : nil }
            if id == HomeRowOrder.seerrRequests { return requestsOn ? OrderedRow.seerrRequests : nil }
            if id == HomeRowOrder.live { return liveRowOn ? OrderedRow.live : nil }
            if let lib = HomeRowOrder.library(of: id) { return byId[lib].map(OrderedRow.library) }
            return StartRail(rawValue: id).flatMap { fixed.contains($0) ? OrderedRow.fixed($0) : nil }
        }
    }

    /// The first picture of the page: the picture of the first tile of the first row that has one, found the way the
    /// tile finds it (`homeTileImageURL`: the core's own address first). Reading `imageTags` here instead found
    /// nothing wherever the core feeds the rows, so the top glow stayed black.
    private var glowImage: URL? {
        let rows: [(StartRail, [Item], Bool)] = [(.continueWatching, state.continueWatching, true),
                                                (.nextEpisode, state.nextEpisode, false),
                                                (.newMovies, state.newMovies, false),
                                                (.newSeries, state.newSeries, false),
                                                (.newSeries, state.newAnime, false),
                                                (.newArrivals, state.recent, false)]
        for (rail, items, landscape) in rows {
            guard let first = items.first else { continue }
            let look = state.rustTileLooks(rail: rail.rawValue, on: model.coreServes)?[first.id]
            if let url = model.homeTileImageURL(first, landscape: landscape, look: look) { return url }
        }
        return nil
    }

    /// A few pictures of the page for the launch picker's ground (`LaunchGround`): the first tiles of Continue Watching, then
    /// Next Episode and the new rows. Kept on the device so the next cold start has the ground before any load.
    private var driftPictures: [URL] {
        let rows: [(StartRail, [Item], Bool)] = [(.continueWatching, state.continueWatching, true),
                                                (.nextEpisode, state.nextEpisode, false),
                                                (.newMovies, state.newMovies, false),
                                                (.newSeries, state.newSeries, false)]
        var out: [URL] = []
        for (rail, items, landscape) in rows {
            let looks = state.rustTileLooks(rail: rail.rawValue, on: model.coreServes)
            for item in items.prefix(rail == .continueWatching ? 4 : 3) {
                if let url = model.homeTileImageURL(item, landscape: landscape, look: looks?[item.id]), !out.contains(url) { out.append(url) }
            }
        }
        return Array(out.prefix(12))
    }

    private var fixedRails: [StartRail] {
        model.startRails.filter {
            !model.startOut.contains($0) && $0.fits(disconnected: model.newAccessDisconnected)
        }
    }

    /// Build first (invisible), show in the next pass; otherwise newly inserted rows
    /// would stand at their destination immediately, without the stagger.
    private func reveal() {
        // Release and end of loading can both lead here.
        guard !structure else { return }
        AccountSwitchTransition.note("wechsel 6: reihen werden gebaut")
        structure = true
        Task { @MainActor in
            // One frame of air so the rows stand invisible once.
            try? await Task.sleep(for: .milliseconds(20))
            AccountSwitchTransition.note("wechsel 7: reihen kommen gestaffelt")
            change = false
            structure = false
        }
    }
}

/// A horizontally scrolling row.
private struct Rail: View {
    @Environment(\.looksPreviewing) private var previewing
    @Environment(\.wide) private var wide
    @Environment(\.swiftlyZoomPick) private var zoomPick
    let model: AppModel
    let title: LocalizedStringKey
    /// Instead of `title`, when the heading comes from the server; a genre is not
    /// translated.
    var name: String? = nil
    let items: [Item]
    /// Set means: the heading leads to the page behind it.
    var target: CollectionRoute? = nil
    /// Set means: the heading opens a library area in this order (``StartRail/libraryJump``).
    var jump: LibraryJump? = nil
    /// Long rail: shows "Alle ›" at the right (needs `target` or `jump`).
    var allLink = false
    /// Landscape tiles instead of portrait, only for "Continue Watching".
    var landscape = false
    /// Shows *what* was newly added instead of the episode number.
    var newAccess = false
    /// Shows below the tile how long it still runs, for "Continue Watching".
    var remainingTime = false
    /// Set means: tapping starts immediately instead of leading to the page.
    var direct: ((Item) -> Void)? = nil
    /// "Remove from Continue Watching" in the tile menu: the page takes the title out at once and tells the server in the
    /// background (`HomeView.removeFromContinue`). `nil` outside that row.
    var remove: ((Item) -> Void)? = nil
    /// The tile that is starting: dimmed, with a spinner.
    var loads: String? = nil
    /// Texts and picture address from the Rust core (`AppModel.coreServes`), by title id; `nil` otherwise.
    var looks: [String: RustTileLook]? = nil
    // After "watched/unwatched" the home page refreshes itself: it listens to
    // `pagesRefresh` (`nachholen` above). A separate call here loaded it a
    // second time.

    /// **The height is fixed, not measured.**
    ///
    /// Title line (20 pt, about 24 line height) · 12 spacing · image height · 7
    /// spacing · text block (13 and 12 pt with 1 between, about 32). None of the
    /// values grow with the system font; the tile stays fixed.
    ///
    /// It is set here so `LazyVStack` does not have to estimate. Its estimate was the
    /// reason the last row appeared too late and vanished again when scrolling up.
    private var railsHeightValue: CGFloat {
        Theme.railBlockHeight(landscape: landscape, wide: wide)
    }

    /// Finger down on a tile: the series it leads to (the tile itself, or the series of an episode tile) is asked
    /// ahead, so its page opens with the season picker and the episode rows in place.
    /// The head picture of the page (exact size, front of the queue) starts at the same moment: a page that waited for
    /// its own request began it half a second after the tap, and for a title the server had not resized yet the head
    /// stayed blurry until that finished.
    /// The row's name for the zoom open: one title in two rows gives two sources (Parts/ZoomTransition.swift).
    private var zoomRow: String { name ?? "\(title)" }

    private func warmSeries(of item: Item) {
        zoomPick?.note(row: zoomRow, id: item.id)
        // The head picture of the page this tile opens: on its way (exact size, front of the queue) while the page opens.
        if let head = model.core.headPictureAhead(session: model.session, item: item) {
#if os(macOS)
            // The Mac page draws its backdrop at the desktop hero height (token size.hero-height 454), not the 350 of the phone.
            ImageCache.shared.warmHead(head, height: DetailPageMetric.heroImage)
#else
            ImageCache.shared.warmHead(head, height: Theme.heroHeightValue)
#endif
        }
        let id = item.type == "Series" ? item.id : (item.type == "Episode" ? item.seriesId : nil)
        if let id { model.core.warmSeries(session: model.session, id: id) }
        // Seerr's seasons for the same series, so the season menu's rows are ready when the page opens.
        if model.seerr.connected, item.type == "Series",
           let tmdb = item.providerIds?["Tmdb"].flatMap({ Int64($0) }) {
            SeerrTitleWarm.warm(hub: model.seerr.hub, tmdb: tmdb)
        }
    }

    var body: some View {
        // 12, not 11: the same role (section label above a row) used 12 on the detail
        // page and 11 here, both next to the grid scale.
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md + Theme.railHeadGap) {
            // **The same margin as the tiles below.** Since extraction the component sets
            // none of its own; tvOS has no `edgeSpacing`. It must read `rand(wide:)` here,
            // or the heading is narrower than its row on iPad.
            // **One component, not a copy of it.** The server case used to be its own
            // `Text` chain with tracking −0.3, while `RailTitle` uses −0.24. Same level,
            // two values, and the component has been able to handle `name` itself since its
            // extraction.
            Group {
                if let target {
                    NavigationLink(value: target) { RailTitle(text: title, name: name, all: allLink) }
                        .buttonStyle(Theme.PressButton()).disabled(previewing)
                } else if let jump {
                    Button { model.openLibrary(jump) } label: { RailTitle(text: title, name: name, all: allLink) }
                        .buttonStyle(Theme.PressButton()).disabled(previewing)
                } else {
                    RailTitle(text: title, name: name)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            #if DEBUG
            // Proof hook: `-SwiftlyProofTapTile <row name>` opens the first tile of that row the way a click does (the row is
            // noted for the zoom, then the page is pushed), so a run sees where the page grows from without a pointer;
            // `-SwiftlyProofTapAfter <seconds>` says when (8).
            .task {
                let args = ProcessInfo.processInfo.arguments
                guard let at = args.firstIndex(of: "-SwiftlyProofTapTile"), at + 1 < args.count, zoomRow.contains(args[at + 1]),
                      let item = items.first else { return }
                let wait = args.firstIndex(of: "-SwiftlyProofTapAfter").flatMap { $0 + 1 < args.count ? Double(args[$0 + 1]) : nil } ?? 8
                // A cancelled wait opens nothing: the task starts again whenever the Start page comes back into the window.
                do { try await Task.sleep(for: .seconds(wait)) } catch { return }
                warmSeries(of: item)
                // **At the point of the run loop where a click's page change lands**: a click changes the path while its event
                // is handled and SwiftUI carries it out at the end of that turn, right before the frame is drawn. Opened from
                // this task's own queue instead, the push and everything it schedules finish before any frame, and a run never
                // sees the one frame a click shows (the Mac's push hold).
                let open = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, false, 0) { _, _ in
                    MainActor.assumeIsolated { LiveRun.showDetail?(item) }
                }
                CFRunLoopAddObserver(CFRunLoopGetMain(), open, .commonModes)
                // `-SwiftlyProofTapBack <seconds>`: goes back again after that long, as the back button does.
                guard let back = args.firstIndex(of: "-SwiftlyProofTapBack").flatMap({ $0 + 1 < args.count ? Double(args[$0 + 1]) : nil }) else { return }
                // Its own task: this one ends with the Start page leaving the window.
                Task { @MainActor in
                    try? await Task.sleep(for: .seconds(back))
                    LiveRun.popPage?()
                }
            }
            #endif

            ScrollView(.horizontal) {
                // Align top: without it the stack centers, and a tile with only one text line
                // (a movie without an episode code) sits lower than the series beside it.
                // **`LazyHStack`, not `HStack`.** A row can hold twenty posters, three are
                // visible. Creating them all cost over sixty images in one second in the log,
                // each between 650 KB and 1.7 MB.
                LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(items) { item in
                        // Playing is no part of looking: in the looks preview the tile opens the title page under the bar instead
                        // (a dead tile for the length of the preview was Pruefer Mac 7b4e6fb3d).
                        if let direct, !previewing {
                            Button { if !SwiftlyPressGate.swallowsTap { direct(item) } } label: {
                                tile(item)
                                    .opacity(loads == item.id ? 0.5 : 1)
                                    .overlay {
                                        if loads == item.id {
                                            SwiftlySpinner(color: Theme.font)
                                        }
                                    }
                            }
                            .buttonStyle(Theme.PressButton(onDown: { warmSeries(of: item) }))
                            // Same source as the linked tiles: "Go to overview" in the tile menu pushes the series page and
                            // zooms out of this very tile (the destination matches by title id).
                            .swiftlyZoomSource(id: item.id, row: zoomRow)
                            // The series is still reachable, just no longer on the playback path: "Go to
                            // overview" is in the tile menu, along with everything every tile can do.
                            .tileMenu(item, model: model, continueWatching: true, landscape: landscape, onRemove: remove,
                                      image: model.homeTileImageURL(item, landscape: landscape, look: looks?[item.id]))
                        } else {
                            TitleLink(item) {
                                tile(item)
                            }
                            .buttonStyle(Theme.PressButton(onDown: { warmSeries(of: item) }))
                            .swiftlyZoomSource(id: item.id, row: zoomRow)
                            .tileMenu(item, model: model, landscape: landscape,
                                      image: model.homeTileImageURL(item, landscape: landscape, look: looks?[item.id]))
                        }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            .swiftlyNoScrollBars()
            // Room for a tile growing under the pointer (the rail cut the caption and the picture's corners).
            .swiftlyRailHoverRoom()
            .swiftlyNoScrollBars()
            .railPaging(landscape ? .landscape(wide: wide) : .posters(wide: wide))
        }
        // So `LazyVStack` does not have to estimate; the reasoning is at `railsHeightValue`.
        // Aligned top so a tile without a subtitle does not hang in the middle.
        .frame(height: railsHeightValue, alignment: .top)
    }
}

extension Rail {
    /// One title of the row: the package tile in the row's size, with the core's picture and wording where it serves.
    @ViewBuilder
    func tile(_ item: Item) -> some View {
        let look = looks?[item.id]
        let size = AppTile.size(wide: wide)
        let mode: SwiftlyTileMode = landscape ? .landscape : .poster
        let share = item.userData?.playedPercentage.flatMap { $0 > 0 ? $0 / 100 : nil }
        let subline: String? = {
            if let look { return remainingTime ? (look.remaining ?? item.continueWatchingRow ?? look.subtitle) : look.subtitle }
            if remainingTime, let row = item.continueWatchingRow { return row }
            return newAccess ? item.newArrivalsRow : item.episodeCode
        }()
        SwiftlyTile(mode: mode, size: size, url: model.homeTileImageURL(item, landscape: landscape, look: look),
                    fallback: model.imageURL(for: item, maxHeight: 600, portrait: true), symbolText: item.tileCharacter,
                    title: look?.title ?? item.seriesName ?? item.name, subtitle: subline, progress: share,
                    accessibilityLabel: item.tileAnnouncement, accessibilityValue: item.tileState)
    }
}

/// The detail header, which reads the scroll distance itself so the whole movie
/// or series page does not.
struct DetailHeaderReader<Right: View>: View {
    let title: String
    let distance: ScrollDistance
    let back: () -> Void
    /// What sits on the right in the bar; on most pages nothing.
    @ViewBuilder var right: () -> Right

    var body: some View {
        DetailHeader(title: title, offset: distance.value, back: back,
                   right: AnyView(right()))
    }
}

/// The detail header's right side on movie and series pages: share the title's public page. The link is TMDB's, else IMDb's; a title the server
/// knows by neither gets no button, so nobody shares a server-private address.
struct ShareTitleLink: View {
    let name: String
    let url: URL?

    init(item: Item) {
        name = item.name
        url = Self.link(for: item)
    }

    /// A title Seerr knows by its TMDB id (the page of a title the server does not have): TMDB's public page.
    init(tmdb: Int, series: Bool, name: String) {
        self.name = name
        url = URL(string: "https://www.themoviedb.org/\(series ? "tv" : "movie")/\(tmdb)")
    }

    static func link(for item: Item) -> URL? {
        let ids = item.providerIds ?? [:]
        let kind = item.type == "Series" ? "tv" : item.type == "Movie" ? "movie" : nil
        if let kind, let tmdb = ids["Tmdb"], !tmdb.isEmpty {
            return URL(string: "https://www.themoviedb.org/\(kind)/\(tmdb)")
        }
        if let imdb = ids["Imdb"], !imdb.isEmpty { return URL(string: "https://www.imdb.com/title/\(imdb)") }
        return nil
    }

    #if os(iOS)
    @Environment(\.pushedTopRow) private var topRow
    #endif

    #if !os(tvOS)
    private func button(_ url: URL) -> some View {
        SwiftlyShareButton(url: url, subject: Text(verbatim: name),
                           glyph: Image(icon: "square.and.arrow.up", size: SwiftlyPartsTheme.iconGlyph),
                           label: Text("Teilen"), surface: .glass)
    }
    #endif

    var body: some View {
        #if os(tvOS)
        EmptyView()
        #else
        if let url {
            // The package's header share button: the back arrow's twin on the right side, on the same glass disc.
            #if os(iOS)
            if topRow {
                SwiftlyShareButton(url: url, subject: Text(verbatim: name),
                                   glyph: Image(icon: "square.and.arrow.up", size: SwiftlyTopRow.glyph(SwiftlyPartsTheme.iconGlyph)),
                                   label: Text("Teilen"), surface: .glass)
                    .swiftlyTopDisc()
            } else { button(url) }
            #else
            button(url)
            #endif
        }
        #endif
    }
}

extension DetailHeaderReader where Right == EmptyView {
    init(title: String, distance: ScrollDistance, back: @escaping () -> Void) {
        self.init(title: title, distance: distance, back: back) { EmptyView() }
    }
}

#if DEBUG
/// Proof hook state for `-SwiftlyAutoPlay`: fires once per launch.
@MainActor
enum AutoPlayProof { static var fired = false }
#endif
