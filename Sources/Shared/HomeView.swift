import enum SwiftlyCore.HomeRowOrder
import JellyfinKit
import SwiftUI

/// The home page. Rows of portrait posters, with whatever is in progress first.
struct HomeView: View {
    let model: AppModel

    @Environment(\.wide) private var wide
    @Environment(\.duoColumn) private var duoColumn
    @Environment(\.windowButtons) private var windowButtons
    @Environment(\.scenePhase) private var lifeStatus
    /// The home tab is the one in front.
    @Environment(\.sectionActive) private var sectionActive
    /// Read so the bat stops the moment either changes (`LookEffects`).
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
    #if DEBUG
    /// Inside the looks preview: the page scrolls, nothing on it reacts to a tap.
    @Environment(\.looksPreviewing) private var previewing
    #else
    private let previewing = false
    #endif

    /// Loading and ordering live in `HomeModel`, shared with the tvOS
    /// version.
    @State private var state = HomeModel()
    @State private var play: PlayRequest?
    /// Counts finished pull-to-refreshes; drives the selection haptic.
    @State private var refreshTicks = 0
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
    /// Switching server signs out: ask for confirmation first.
    @State private var signOutSheet = false
    /// None of the requests succeeded.
    @State private var loadsNew = false
    /// How far the page has scrolled, **only for the header gradient.**
    @State private var distance = ScrollDistance()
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
    private var showItem: Bool { !change && !AccountSwitchTransition.shared.waits && !seerr.holdsPage(model) }
    /// The rows are in the tree, except between the tap and the release.
    private var built: Bool { showItem || structure }
    @State private var structure = false

    /// There is something to show and nothing in front of it anymore.
    private var released: Bool {
        (!state.allEmpty || state.loaded) && !AccountSwitchTransition.shared.waits
    }

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()

            content
                // The switch pulls in the scroll area; the header above stays fixed, see
                // `areaContent()`.
                // **The look's glow** (`lookGlow()`) goes up with the rows; nothing for the
                // original look, which keeps the plain dark page. A colored glow used to sit
                // here for everyone and was removed; a look brings it back for those who
                // choose one.
                .lookGlow()
                // The backdrop is empty: the glow above belongs to the content, not here.
                .areaContent {
                    EmptyView()
                }
                // Below the header and the takeover selection, above the content; see
                // `sectionBar()`.
                .sectionBar()

            header

            // **Now and then a bat across the page**, in a seasonal look's window, never during
            // playback or with "Reduce Motion". Above the rows and the header, also under the
            // looks panel. It cannot be touched.
            BatLayer(playing: model.playerOpen, foreground: lifeStatus == .active && sectionActive,
                     reduceMotion: reduceMotion, lowPower: lowPower)
                .ignoresSafeArea()
                .onReceive(NotificationCenter.default.publisher(for: .NSProcessInfoPowerStateDidChange)
                    .receive(on: DispatchQueue.main)) { _ in
                    lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
                }

            SnowfallLayer(playing: model.playerOpen,
                          foreground: lifeStatus == .active && sectionActive)
                .ignoresSafeArea()

            if let message {
                HintStrip(text: message) { self.message = nil }
                    .padding(.bottom, wide ? 0 : Theme.stripHeight)
            }

            // **`allEmpty`, not three separate checks.** This used to check Continue
            // Watching, Next Episode and the combined new-additions row, but not the
            // separate "New Movies" and "New Series" rows. With "split new additions" on and
            // nothing in progress, "Nothing here yet" was laid **over** a full home page:
            // `recent` is always empty then, because the titles are in the separate rows.
            // Mac and TV have always asked `allEmpty`; only this older copy remained here.
            if state.loaded, state.allEmpty {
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
        .task(id: "\(model.newAccessDisconnected)|\(model.genreChips)|\(model.startGenres.joined(separator: "|"))|\(model.startLibraries.map(\.id).joined(separator: "|"))|\(model.effectiveLibrariesOff.joined(separator: "|"))") {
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
        .onChange(of: model.accountSwitch) { _, _ in
            // First off, then load, then staggered in (experiment `experiment-glas`).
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
        .onChange(of: state.loaded && sectionActive, initial: true) { _, shown in
            if !previewing { GiftFlow.shared.homeVisible(shown) }
        }
        .onDisappear {
            if !previewing { GiftFlow.shared.homeVisible(false) }
        }
        // Refetch happens after the end report, not on closing: when closing, it is
        // still in flight (`AppModel.playbackEnded`).
        .catchUp(at: model.pagesRefresh) { Task { await load() } }
        // Return to the foreground (30 s grace): someone who kept
        // watching on another device does not see yesterday's state.
        .onChange(of: lifeStatus) { _, new in
            guard new == .active, state.needsRefresh,
                  !AccountSwitchTransition.shared.waits else { return }
            Task { await load() }
        }
        .overlay(alignment: .topTrailing) {
            ActionSheet(opened: $signOutSheet,
                           title: String(localized: "Von \(model.session?.userName ?? "") abmelden?"),
                           actions: [
                TitleAction(symbol: "rectangle.portrait.and.arrow.right",
                              text: "Abmelden", cautionary: true) { model.signOut() },
            ], note: "Du kannst dich jederzeit wieder anmelden.")
        }
        // Seerr signs in after the first rows: the block follows when the connection comes or goes (shared modifier).
        .seerrHomeReload(seerr, model: model)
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
        #endif
        .navigationDestination(item: $arrivedPage) { title in
            if title.type == "Series" {
                SeriesDetailView(model: model, series: title)
            } else {
                ItemDetailView(model: model, item: title)
            }
        }
        .playerCover(item: $play) { wish in
            PlayerScreen(model: model, item: wish.item,
                         plan: wish.plan, startAt: wish.startAt)
        }
    }

    /// The page title on the left (the first tab's name), profile picture on the right.
    ///
    /// Content visibly scrolls underneath instead of being cut off at a hard black
    /// edge. The magnifier is gone; Search is now its own section in the bar below.
    ///
    /// **Wide as well as narrow.** On iPad the first page used to start straight with its first row
    /// and the system bar above it said "Swiftly": every other root page there shows its own title.
    @ViewBuilder private var header: some View {
        headerLine
    }

    private var headerLine: some View {
        // **The gradient only pulls in when scrolling.** At rest there is no content
        // under the header yet, so it covers nothing.
        HeaderReader(distance: distance) {
            HStack(alignment: .center, spacing: 0) {
                // **A title like every other root page**: the first tab's own name, set the way
                // Movies, Series, Downloads and Search set theirs. The wordmark stood here until
                // the launch animation went; the name of the app is not repeated on a page.
                Text(Region.start.name).font(Theme.titleLarge).tracking(Theme.lockTitle)
                Spacer(minLength: 0)

                // **Three symbols, one language.**
                //
                // The offer was a circle with fill and border. That was right as long as it
                // stood alone next to the profile picture: it is an offer, not a permanent
                // button, and should stand out. Once Watchlist was added, the same circle next
                // to a bare symbol read as two different kinds of button.
                //
                // What sets it apart is now not the **shape** but the **color**, which is our
                // rule anyway: the accent carries state, not surfaces.
                //
                // **The offer is no longer here** but in `HeaderTargets` itself: it belongs with
                // Watchlist and Profile and so on every root page, not just this one.
                // **The heart is in `HeaderTargets` itself**, on every main page.
                // Wide, the sidebar carries these.
                if !wide {
                    HeaderTargets(name: model.session?.userName ?? "?",
                              image: model.userImageURL())
                }
            }
            .foregroundStyle(Theme.font)
            .disabled(previewing)
        }
    }

    /// Instead of an empty black screen: say what is going on and offer a way back.
    ///
    /// The text names the server address. That is the real gain: it shows at a
    /// glance whether the server is down or you are on the wrong network. Before, it
    /// only said something had failed.
    @ViewBuilder private var notPresent: some View {
        if state.disrupted {
            EmptyState.serverDived(model, loads: loadsNew, trouble: state.trouble,
                                         retry: { newTry() },
                                         switchTo: { signOutSheet = true })
        } else {
            EmptyState(
                symbol: "tray",
                headerLine: "Hier ist noch nichts",
                text: "Sobald in Jellyfin etwas liegt, taucht es hier auf.",
                quietButton: ("Aktualisieren", { newTry() }))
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
            // **Full stack.** It fixed the reported bug: the lazy one estimates the height
            // of unloaded rows, and since rows are not equally tall, the last one appeared
            // too late and vanished again when scrolling up.
            //
            // It was suspected of crashing the app for one build. It was not: the crashes
            // came from the library, not from here. What remains of the suspicion is correct
            // and stays: the row uses a `LazyHStack`, and every image is decoded only as
            // large as it is shown.
            VStack(alignment: .leading, spacing: Theme.railsSpacing) {
                // **The rows stand before they have content.** Instead of a spinner in the
                // middle of the page: two rows in their shape that cross-fade once the titles
                // are there. You see at once what kind of page it will be.
                // Not during an account switch: the page stays empty until the rows come in
                // staggered.
                if !state.loaded, showItem {
                    RailsPlaceholder(landscape: true)
                    RailsPlaceholder()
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
                ForEach(Array(orderedRows.enumerated()), id: \.element.id) { i, row in
                    switch row {
                    case .fixed(let rail):
                        pinned(rail).railEntrance(i + 1, present: showItem)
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
                // **At the very end, after the last row.** Never above content: whoever
                // came to watch sees the rows first. Rules in `SupportPrompt`.
                if state.loaded, SupportModel.shared.cardVisible {
                    SupportCard()
                }
                }
                // The "Libraries" row is gone; Movies and Series are now in the bar below.
            }
            .padding(.top, 8)
            // In the looks preview the rows are off, the scroll area itself is not: the page
            // moves under the finger, a tap does nothing.
            .disabled(previewing)
            // **As wide as the page, even without content.** The scroll area takes its
            // width from its content; measured in the simulator: with an empty home page it
            // shrank to zero, and the bar below, which sits on it as an overlay, with it.
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .animation(Theme.reveal, value: state.loaded)
        // The notice above the rows opens and closes in an explicit transaction (`settleNotice`), only at the top.
        .onAppear { noticeOpen = noticeOverRows }
        .onChange(of: noticeOverRows) { _, _ in settleNotice() }
        .onChange(of: atTop) { _, _ in settleNotice() }
        // The "when" for the "how" above: the genre rows cross-fade when they arrive.
        .animation(Theme.reveal, value: state.genreRails.map(\.name))
        .scrollIndicators(.hidden)
        // Run under the blurred header at the top, end above the bar at the bottom.
        //
        // When wide there is no bar at the bottom; it is on the left. The space
        // `stripHeight` keeps free would be an empty strip there.
        .contentMargins(.top, (wide ? Theme.headerTop + 58 : 58)
                        + (duoColumn ? Theme.duoTop : 0)
                        + (windowButtons ? WindowButtons.height : 0),
                        for: .scrollContent)
        .contentMargins(.bottom, wide ? 24 : Theme.stripHeight + 12,
                        for: .scrollContent)
        // Zero at rest: `contentOffset` starts at minus the top inset, and what is
        // needed here is the distance traveled.
        .onScrollGeometryChange(for: CGFloat.self) {
            $0.contentOffset.y + $0.contentInsets.top
        } action: { _, new in
            // **Not every frame, and not beyond 240.** The offset used to be `@State` in
            // this view; every scroll step rebuilt the whole scroll area including
            // `refreshable` and `contentMargins`, and on iOS 18 the page bounced up and down.
            // Now only the header reads it, and above 240 nothing visibly changes anymore.
            let value = min(max(new, 0), 240)
            if abs(value - distance.value) >= 0.5 { distance.value = value }
        }
        // Only the flip changes anything here, so scrolling does not rebuild the page.
        .onScrollGeometryChange(for: Bool.self) {
            $0.contentOffset.y + $0.contentInsets.top < 40
        } action: { _, atTop in
            self.atTop = atTop
        }
        .refreshable {
            await load()
            refreshTicks += 1
        }
        .selectionHaptic(refreshTicks)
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

    private func launch(_ item: Item) {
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
                          play: { play = $0 })
    }

    /// One fixed row: the same layout as before, but fetchable individually so the
    /// order from Settings applies.
    @ViewBuilder
    private func pinned(_ rail: StartRail) -> some View {
        switch rail {
        case .continueWatching:
            if !state.continueWatching.isEmpty {
                Rail(model: model, title: "Weiterschauen",
                      items: state.continueWatching, landscape: true, remainingTime: true, direct: launch,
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
            if !state.newMovies.isEmpty {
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
        case .newArrivals:
            if !state.recent.isEmpty {
                Rail(model: model, title: "Zuletzt hinzugefügt",
                      items: state.recent, newAccess: true,
                      looks: state.rustTileLooks(rail: rail.rawValue, on: model.coreServes))
            }
        }
    }

    /// Your genres as chips, the same ones that would otherwise be rows.
    /// Corner like a button, not round: round is what an image is.
    private var genreChips: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(model.startGenres, id: \.self) { name in
                    NavigationLink(value: GenreRoute(name: name)) {
                        // From the server, so not translated.
                        Text(verbatim: name)
                            // `tile` is 13 medium; the number stood here.
                            .font(Theme.tile)
                            .foregroundStyle(Theme.font)
                            .padding(.horizontal, 14)
                            // `minHeight`: a fixed height would clip the genre name once the system font
                            // grows.
                            .frame(minHeight: 34)
                            .modifier(ChipSurface(an: false))
                    }
                    .buttonStyle(Theme.PressButton())
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
    }

    private func load() async {
        AccountSwitchTransition.note("startseite: laden (konto \(model.accountSwitch))")
        let interval = AccountSwitchTransition.symbolText.beginInterval("startseiteLaden")
        let a = CACurrentMediaTime()
        // What the core raises by itself (a refused removal puts the title back) shows with the row's change motion.
        state.rowMotion = { apply in withAnimation(Theme.reveal) { apply() } }
        // The Seerr block is read next to the rows, so both are there at the same moment.
        async let seerrLoad: Void = seerr.load(model)
        if model.coreServes {
            await state.loadRust(model)
        } else {
            await state.load(model)
        }
        await seerrLoad
        AccountSwitchTransition.symbolText.endInterval("startseiteLaden", interval)
        AccountSwitchTransition.note("startseite: geladen nach \(Int((CACurrentMediaTime() - a) * 1000)) ms")
    }

    private var libraries: [Home.LibraryRail] {
        state.libraryRails(for: model.startLibraries)
    }

    private enum OrderedRow: Identifiable {
        case fixed(StartRail)
        case seerrArrival
        case seerrRequests
        case library(Home.LibraryRail)
        var id: String {
            switch self {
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
            if let lib = HomeRowOrder.library(of: id) { return byId[lib].map(OrderedRow.library) }
            return StartRail(rawValue: id).flatMap { fixed.contains($0) ? OrderedRow.fixed($0) : nil }
        }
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
    @Environment(\.wide) private var wide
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
    private func warmSeries(of item: Item) {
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
        VStack(alignment: .leading, spacing: 12) {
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
                        .buttonStyle(Theme.PressButton())
                } else if let jump {
                    Button { model.openLibrary(jump) } label: { RailTitle(text: title, name: name, all: allLink) }
                        .buttonStyle(Theme.PressButton())
                } else {
                    RailTitle(text: title, name: name)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))

            ScrollView(.horizontal, showsIndicators: false) {
                // Align top: without it the stack centers, and a tile with only one text line
                // (a movie without an episode code) sits lower than the series beside it.
                // **`LazyHStack`, not `HStack`.** A row can hold twenty posters, three are
                // visible. Creating them all cost over sixty images in one second in the log,
                // each between 650 KB and 1.7 MB.
                LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(items) { item in
                        if let direct {
                            Button { direct(item) } label: {
                                Tile(model: model, item: item, landscape: landscape, newAccess: newAccess, remainingTime: remainingTime,
                                     look: looks?[item.id])
                                    .opacity(loads == item.id ? 0.5 : 1)
                                    .overlay {
                                        if loads == item.id {
                                            LoadingSpinner()
                                        }
                                    }
                            }
                            .buttonStyle(Theme.PressButton())
                            // The series is still reachable, just no longer on the playback path: "Go to
                            // overview" is in the tile menu, along with everything every tile can do.
                            .tileMenu(item, model: model, continueWatching: true, landscape: landscape, onRemove: remove,
                                      image: model.homeTileImageURL(item, landscape: landscape, look: looks?[item.id]))
                        } else {
                            NavigationLink(value: item) {
                                Tile(model: model, item: item, landscape: landscape, newAccess: newAccess, remainingTime: remainingTime,
                                     look: looks?[item.id])
                            }
                            .buttonStyle(Theme.PressButton(onDown: { warmSeries(of: item) }))
                            .tileMenu(item, model: model, landscape: landscape,
                                      image: model.homeTileImageURL(item, landscape: landscape, look: looks?[item.id]))
                        }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            .scrollIndicators(.hidden)
        }
        // So `LazyVStack` does not have to estimate; the reasoning is at `railsHeightValue`.
        // Aligned top so a tile without a subtitle does not hang in the middle.
        .frame(height: railsHeightValue, alignment: .top)
    }
}

private struct Tile: View {
    @Environment(\.wide) private var wide
    let model: AppModel
    let item: Item
    var landscape = false
    var newAccess = false
    var remainingTime = false
    /// What the Rust core says for this tile; takes the place of the three expressions below.
    var look: RustTileLook? = nil

    /// Horizontal 16:9, as wide as two posters side by side; otherwise the row looks
    /// empty.
    private var width: CGFloat {
        landscape ? Theme.railsLandscapeWidth(wide: wide) : Theme.railsWidth(wide: wide)
    }
    private var height: CGFloat {
        landscape ? Theme.railsLandscapeHeight(wide: wide) : Theme.railsHeight(wide: wide)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Picture(url: model.homeTileImageURL(item, landscape: landscape, look: look),
                 width: width, height: height, corner: Theme.cornerTile,
                 progress: progress) {
                // If the title has no landscape image, the poster steps in: cropped, but still
                // the cover and not a still.
                Picture(url: model.imageURL(for: item, maxHeight: 600, portrait: true),
                     width: width, height: height, corner: Theme.cornerTile) {
                    // **And if that is missing too, a symbol instead of emptiness.**
                    //
                    // A blank surface looks like a bug in the app, and was reported exactly that
                    // way. A symbol says: an image belongs here, the server has none.
                    Theme.area.overlay {
                        Image(icon: item.tileCharacter, size: 22)
                            .font(.app(size: 22))
                            .foregroundStyle(Theme.font)
                    }
                }
            }
            .seasonSnow(cornerRadius: Theme.cornerTile, seed: item.id)
            #if DEBUG
            // Debug build only: in the shipped version this would be a built address per
            // tile, for nothing.
            .onAppear {
                guard landscape, model.landscapeImageURL(for: item) == nil else { return }
                AppLog.writeOut("[Bild] \(item.seriesName ?? item.name): kein Querbild — "
                    + "eigen=\(item.imageTags?.keys.sorted().joined(separator: ",") ?? "-") "
                    + "Serienposter=\(item.seriesPrimaryImageTag != nil) "
                    + "Serienhintergrund=\(item.parentBackdropImageTags?.count ?? 0) "
                    + "Serienvorschau=\(item.parentThumbImageTag != nil)")
            }
            #endif

            VStack(alignment: .leading, spacing: 2) {
                Text(look?.title ?? item.seriesName ?? item.name)
                    .font(Theme.tile)
                    .frame(height: 16, alignment: .leading)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                if let abbreviation = subline {
                    Text(abbreviation)
                        .font(Theme.small)
                        .monospacedDigit()
                        .frame(height: 15, alignment: .leading)
                        .foregroundStyle(Theme.fontVeryQuiet)
                        .lineLimit(1)
                }
            }
            .frame(width: width, alignment: .leading)
        }
        // One announcement per tile instead of three fragments, and progress is
        // included. It is a drawing in the image and was missing entirely for
        // VoiceOver. Only from one percent: "zero percent watched" is no information.
        //
        // The announcement comes from `Item.tileAnnouncement` (title, year or season and
        // episode), the state from `tileState`, identical on all Apple platforms.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: item.tileAnnouncement))
        .accessibilityValue(Text(verbatim: item.tileState))
    }

    private var progress: Double? {
        guard let percent = item.userData?.playedPercentage, percent > 0 else { return nil }
        return percent / 100
    }

    /// The quiet line under the name. For "Continue Watching" with the remaining
    /// time, "S2 · E5 · 12 min left": the image stays free, the detail sits where
    /// the code stood anyway.
    private var subline: String? {
        if let look { return remainingTime ? (look.remaining ?? look.subtitle) : look.subtitle }
        if remainingTime, let row = item.continueWatchingRow { return row }
        return newAccess ? item.newArrivalsRow : item.episodeCode
    }
}


/// **How far the home page has scrolled, outside the page.**
///
/// As `@State` in `HomeView` every scroll step rebuilt the whole page. As an
/// observed object, only the views that actually read `value` are rebuilt: the
/// header.
@Observable
final class ScrollDistance {
    var value: CGFloat = 0

    /// **Only write when someone sees it.** The detail header varies between 150 and
    /// 220 pt; beyond that and for fractions of a point the value stays put and
    /// nobody is rebuilt. The bounds themselves are always reached so the header
    /// never stops half-way.
    func setDown(_ new: CGFloat, until: CGFloat = 240) {
        let clamped = min(max(new, 0), until)
        guard clamped != value else { return }
        if abs(clamped - value) >= 0.5 || clamped == 0 || clamped == until {
            value = clamped
        }
    }
}

/// The detail header, which reads the scroll distance itself so the whole movie
/// or series page does not.
struct DetailHeaderReader<Right: View>: View {
    let title: String
    let distance: ScrollDistance
    let back: () -> Void
    /// Header image of a mood-coloured page; the top edge then takes its background colour.
    var mood: URL? = nil
    /// What sits on the right in the bar; on most pages nothing.
    @ViewBuilder var right: () -> Right

    var body: some View {
        DetailHeader(title: title, offset: distance.value, back: back,
                   right: AnyView(right()), mood: mood)
    }
}

extension DetailHeaderReader where Right == EmptyView {
    init(title: String, distance: ScrollDistance, mood: URL? = nil, back: @escaping () -> Void) {
        self.init(title: title, distance: distance, back: back, mood: mood) { EmptyView() }
    }
}

/// The home page header, which reads the scroll distance itself so `HomeView`
/// does not.
private struct HeaderReader<ContentBody: View>: View {
    let distance: ScrollDistance
    @ViewBuilder var content: () -> ContentBody

    var body: some View {
        // **The same edge as on Movies and Series.** With `offset`, `BlurHeader`
        // puts the full background under the header and fades in the thin line below it
        // when scrolling; before, the home page was the only one with a soft colored
        // gradient.
        BlurHeader(offset: distance.value, content: content)
    }
}
