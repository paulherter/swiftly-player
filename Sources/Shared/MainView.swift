import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// The frame around everything: four sections and the bar at the bottom.
struct MainView: View {
    let model: AppModel

    /// The gates open the shell on a given area (and the profile) without a tap; the app itself always starts on Start.
    init(model: AppModel, opening: Region = .start, opensProfile: Bool = false) {
        self.model = model
        _section = State(initialValue: opening)
        _visited = State(initialValue: [opening])
        _profileFirst = State(initialValue: opensProfile)
    }
    @State private var profileFirst = false

    @State private var section: Region
    /// Only visited sections are built. Creating all four at launch would
    /// load every library immediately.
    @State private var visited: Set<Region>
    /// **One per section, derived rather than counted.**
    ///
    /// They used to be listed individually, on the theory that `allCases.count`
    /// would grow silently without anyone looking at the spot. That caution
    /// caused a crash on tvOS: it stayed at four entries when the watchlist
    /// added the fifth section, and tapping "Search" went nowhere. Growing
    /// silently means it works; not growing means it breaks, and only at the
    /// last tab.
    /// The sidebar bookmark whose page is open (or opening): the section stack draws its stand-in cover (`SidebarCover`).
    @State private var sidebarCover: SidebarCover?
    @State private var paths = Array(repeating: NavigationPath(),
                                     count: Region.allCases.count)
    /// The title open as a cover above each section (`TitleCover.swift`); `nil` when none.
    @State private var covers = [Item?](repeating: nil, count: Region.allCases.count)
    /// The Seerr title open as a cover above each section (a title the own server does not have).
    @State private var seerrCovers = [SeerrHit?](repeating: nil, count: Region.allCases.count)
    /// **Where the profile branch starts**: in which stack, at what depth.
    /// `nil` means closed. Sidebar only: while it is open, the profile icon
    /// holds the selection instead of one of the sections.
    ///
    /// Kept as its own state because a `NavigationPath` cannot be queried for
    /// what is on top. **The depth is part of it.** With only a flag, the
    /// branch could not be taken off again: tapping "Home" with the profile
    /// open set the section that was already selected, and nothing happened.
    /// Leaving via "Movies" left the profile on top on return.
    @State private var profileBranch: ProfileBranch?
    /// **The place sheet on the phone** (Profil, Merkliste): `nil` when closed. Its stack and the title opened
    /// from it live here, so a deep link or an account switch can reach them.
    @State private var place: SheetPlace?
    @State private var placePath = NavigationPath()
    @State private var placeCover: Item?
    /// The phone opens places as a sheet; the iPad keeps them in its sidebar and bar.
    private var placesInSheet: Bool {
        #if os(iOS)
        !wide
        #else
        false
        #endif
    }
    private struct ProfileBranch { let section: Region; let depth: Int }
    private var inProfile: Bool { profileBranch != nil }
    /// **The second tap on the already open tab.** See
    /// `tabStillTimes` in the environment.
    @State private var anotherTime = 0

    /// **Is something playing on another device?** See ``TakeoverModel``.
    ///
    /// Lives here and not on the home page because the badge sits in
    /// ``Kopfziele`` and thus on every root page: **one** holder polling on
    /// a timer, not five. The player hangs here for the same reason: tapping
    /// the badge starts it, and that must work from every section.
    @State private var takeover = TakeoverModel()
    /// With more than one device, ask instead of guessing.
    @State private var selectionOpen = false
    /// What the handover should start. Separate state next to the players of
    /// the individual pages, which start from their list; this one starts from
    /// the header.
    @State private var takeoverRequest: PlayRequest?
    /// Watch together: one for the whole app, see ``SharedModel``.
    @State private var gemeinsam = SharedModel.shared
    /// What a tile menu requests, see ``Kachelwunsch``.
    @State private var tileRequest = TileRequest.shared

    @Environment(\.wide) private var wide
    @Environment(\.statusColumn) private var statusColumn
    /// iPad with the sidebar on the left: titles open beside it, not as a cover over it.
    private var padSidebar: Bool { wide }

    /// Stop it over there, continue here at the same position.
    ///
    /// Command first, then plan, then start: if stopping fails, nothing
    /// happens. Otherwise two audio tracks would play in the room.
    ///
    /// **The card grows out of the badge immediately** and runs alongside the
    /// network; the player opens beneath it without its own cover and becomes
    /// visible once the card has zoomed onto its first frame
    /// (``HandoffStage``).
    private func hereContinueWatching(_ session: RemoteSession) {
        selectionOpen = false
        let stage = HandoffStage.shared
        stage.start(title: session.running, model: model)
        Task {
            guard let wish = await takeover.wish(for: session, model: model) else {
                stage.cancel("kein Plan oder Stopp abgelehnt")
                return
            }
            stage.playerComes(wish.item.id)
            var without = Transaction()
            without.disablesAnimations = true
            withTransaction(without) { takeoverRequest = wish }
        }
    }

    /// **The second tap on the open tab** (Apple's rule, `SwiftlyTabRetap`): pages pushed go back to the root, and
    /// at the root the page scrolls to the top (`anotherTime`).
    private func retap() {
        switch SwiftlyTabRetap.action(stackDepth: paths[section.rawValue].count) {
        case .popToRoot:
            covers[section.rawValue] = nil
            seerrCovers[section.rawValue] = nil
            paths[section.rawValue] = NavigationPath()
        case .scrollToTop:
            anotherTime += 1
        }
    }

    /// The profile icon in the sidebar.
    ///
    /// **If the branch is already open, it goes back to the profile** instead of
    /// opening a second one; before, two taps left profile on top of profile.
    private func toProfile() {
        // The looks sheet stays on top and the profile is not a page to look at: it does not open.
        if GiftFlow.shared.looksOpen { return }
        // The iPad too: the profile is a task of its own, opened from the picture at the top right, so it rises as a sheet
        // the way Apple's own iPad apps open the account (App Store, TV, Music), with the phone's pages inside unchanged:
        // X, way back, „Wechseln“.
        if placesInSheet || padSidebar { openPlace(.profile); return }
        let i = section.rawValue
        if let branch = profileBranch, branch.section == section {
            let above = paths[i].count - (branch.depth + 1)
            if above > 0 { paths[i].removeLast(above) }
            return
        }
        closeProfileBranch()
        profileBranch = ProfileBranch(section: section, depth: paths[i].count)
        paths[i].append(ProfileRoute())
    }

    /// Pages above a bare Start: the Start stack, plus one while a place sheet is up.
    private var startDepth: Int { paths[Region.start.rawValue].count + (place == nil ? 0 : 1) }

    /// The place opener for the header marks and the sheet itself (phone only).
    private var placeSheet: PlaceSheetHost {
        PlaceSheetHost(model: model, place: $place, path: $placePath, cover: $placeCover,
                       opener: placesInSheet ? PlaceOpener { openPlace($0) } : nil, full: padSidebar)
    }

    /// Opens a place sheet at its first page; one already open is replaced.
    private func openPlace(_ target: SheetPlace) {
        // A place sheet would cover the looks sheet; only pages to look at open meanwhile.
        if GiftFlow.shared.looksOpen { return }
        placeCover = nil
        placePath = NavigationPath()
        place = target
    }

    #if SWIFTLY_SHARE && os(iOS)
    /// "Gerät verbinden" with the scanned code, on the profile as if gone there by hand: the way back leads over the list.
    private func openScannedCode() async {
        // The film's page is still closing, or another place sheet is: a page pushed meanwhile would be lost with it.
        if place == .watchlist { place = nil }
        // A title over the page would keep the sheet from opening.
        covers[section.rawValue] = nil
        seerrCovers[section.rawValue] = nil
        try? await Task.sleep(for: .milliseconds(600))
        // A film began meanwhile: the link waits on.
        guard !model.playerOpen, !GiftFlow.shared.looksOpen, let route = ScannedCode.shared.take() else { return }
        if await ScannedCode.shared.handOver(route) { return }
        if await ScannedCode.shared.buyFirst(route) { return SupportModel.shared.open() }
        // iPad and Mac: beside the list, like every page of the profile; pushed here it would cover both columns.
        if padSidebar { ScannedCode.shared.inColumn = route }
        openPlace(.profile)
        if padSidebar { return }
        placePath.append(ConnectedDevicesRoute())
        placePath.append(route)
    }
    #endif

    /// The watchlist the way its bookmark opens it.
    private func toWatchlist() {
        if placesInSheet { openPlace(.watchlist) } else { paths[section.rawValue].append(WatchlistRoute()) }
    }

    /// A bookmark in the iPad sidebar: the title's page opens on top of the area that is open.
    private func openTitle(_ item: Item, from frame: CGRect) {
        closeProfileBranch()
        SidebarMark.shared.itemID = item.id
        sidebarCover = SidebarCover(item: item, frame: frame, url: model.imageURL(for: item, maxHeight: 160, portrait: true),
                                    section: section, depth: paths[section.rawValue].count)
        // Grows out of the bookmark's cover in the sidebar and shrinks back into it. The stand-in must stand before the push
        // starts: in the same frame (or on the next run loop) Apple's zoom finds no source and grows out of the middle; 20 ms
        // and more worked in the test app (scratchpad zoomtest, variant a2), 50 leaves room.
        let open = section.rawValue
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(50))
            paths[open].append(SidebarTitle(item: item))
        }
    }

    /// A title opened from code: as a cover where links open one (`TitleCover.swift`), else pushed.
    private func show(_ item: Item) {
        #if os(iOS)
        // A cover would lie over the looks sheet; while it is open the page is pushed beneath it.
        if item.opensAsCover && !GiftFlow.shared.looksOpen && !padSidebar { covers[section.rawValue] = item; return }
        #endif
        paths[section.rawValue].append(item)
    }

    /// Removes the profile branch; whatever lay beneath it stays.
    private func closeProfileBranch() {
        guard let branch = profileBranch else { return }
        let i = branch.section.rawValue
        let above = paths[i].count - branch.depth
        if above > 0 { paths[i].removeLast(above) }
        profileBranch = nil
    }


    /// **The sidebar** (iPad and the Duo's inner display, on the left).
    private func sidebar() -> some View {
        // **Not `$section`.** A tap on the already open section writes the same
        // value; only a custom binding sees it and can close the profile.
        Sidebar(selected: Binding(
                         get: { section },
                         set: { new in
                             if new == section { if profileBranch != nil { closeProfileBranch() } else { retap() } }
                             section = new
                         }),
                     inProfile: inProfile,
                     name: model.session?.userName ?? "?",
                     image: model.userImageURL(),
                     model: model,
                     openTitle: { openTitle($0, from: $1) }) { toProfile() }
        // The bar stays fixed; only the content next to it yields to the keyboard.
        .ignoresSafeArea(.keyboard)
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            Theme.reason.ignoresSafeArea()

            // **The bar sits outside the content, so the switch must too.** The value
            // used to hang on the inner `ZStack`, i.e. only on the content; the
            // `Seitenleiste` next to it got the default ("off") and dropped the wide
            // Downloads tab even when it was enabled in settings. Now it wraps both.
            HStack(spacing: 0) {
                // iPad and the Duo's inner display: the sidebar on the left, the same component with the same values.
                if wide { sidebar() }

                ZStack {
                    ForEach(Region.allCases) { b in
                        if visited.contains(b) {
                            stack(b)
                                // **The pull-in happens one level deeper**, in `sectionBar()`;
                                // otherwise the bar moves along. Here we only decide which one is in
                                // front.
                                .modifier(SectionLayer(front: section == b))
                                // Winter snows on Start, Filme, Serien, Suche, Live TV and Anfragen only.
                                .environment(\.seasonSnowAllowed, b.snows)
                        }
                    }
                }
                // **No cross-fade.** Opacity used to run on the same curve, so during the
                // switch *both* sides were half transparent: the black backdrop showed
                // through, around the Dynamic Island at the top and as tiles sliding
                // through the bar at the bottom.
                //
                // Without animation, opacity switches hard, which leaves what was
                // intended: the incoming page draws in by two points. You feel it, you
                // don't see it. Root views place the bar themselves, see
                // `sectionBar()`. Here we only decide where a tap on it goes.
                // **Not `$section` but a custom binding.** The bar writes on tap even if
                // the same section is already open, and that is the only way to detect
                // the second tap. With `$section` it is lost because the value does not
                // change.
                .environment(\.sectionSelection, Binding(
                    get: { section },
                    set: { new in
                        if new == section { retap() } else { section = new }
                    }))
                .environment(\.tabStillTimes, anotherTime)
                #if os(iOS)
                // Every page beside the sidebar carries the window's top row, the pushed ones too.
                .environment(\.pushedTopRow, Theme.topRow(wide: wide))
                #endif
                // **Whoever flips the switch while on the page must not stay there.** The
                // tab disappears, and the page would be left without a way back.
                .onChange(of: model.downloadsAn) { _, an in
                    if !an, section == .downloads { section = .start }
                }
                // The sidebar's row also needs the account's right to load: without it the list is in the profile only.
                .onChange(of: model.downloadButtonShow) { _, on in
                    if !on, padSidebar, section == .downloads { section = .start }
                }
                // Live TV takes the fifth tab on a narrow bar and Downloads moves into the profile.
                // "Anfragen" exists only while Seerr is connected.
                .onChange(of: model.seerr.connected) { _, on in
                    if !on, section == .requests { section = .start }
                }
                .onChange(of: model.liveTvOn) { _, on in
                    if on, !wide, section == .downloads { section = .start }
                    // An account or server without Live TV took over (or the switch went off) while the page was open:
                    // its place is gone from the bar, so the page goes too, and is not kept alive behind the others.
                    if !on {
                        if section == .liveTv { section = .start }
                        visited.remove(.liveTv)
                    }
                }
                // The same for the watchlist: it exists only in the wide layout. Someone
                // in landscape who narrows the window would otherwise be stuck in a
                // section the bar no longer shows.
                .onChange(of: wide) { _, nowWide in
                    if !nowWide, section == .watchlist { section = .start }
                }
                // And when the watchlist is switched off in Appearance.
                .onChange(of: model.watchlistShown) { _, shown in
                    if !shown, section == .watchlist { section = .start }
                }

            }
            // **The closed Duo: the tab bar stands in the status column as a vertical bar**, right edge, top to bottom.
            .overlay {
                // The overlay of a view inside the safe area lies inside it: the frame is laid out first, then pushed over
                // the whole screen, so the bar stands exactly on the status column at the screen's edge.
                if statusColumn > 0 {
                    DuoBar(selected: Binding(
                               get: { section },
                               set: { new in
                                   if new == section { if profileBranch != nil { closeProfileBranch() } else { retap() } }
                                   section = new
                               }),
                           inProfile: inProfile)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .trailing)
                        .ignoresSafeArea()
                        .ignoresSafeArea(.keyboard)
                }
            }
            // While a card of `SharedFlows` is up, the pages are gone for VoiceOver and the test runner (the same
            // cause as the player's sheets, 08.12.: the page's buttons stayed in the order above the card).
            .accessibilityHidden(gemeinsam.pagesCardOpen)
            .environment(\.hiddenRegions, model.hiddenRegions)
            .environment(\.openProfile, { toProfile() })
            .modifier(placeSheet)
            .environment(\.downloadBar,
                         DownloadBar(an: model.downloadsAn, owner: model.downloads, running: { [downloads = model.downloads] in
                            downloads.entries.lazy.filter { $0.state == .loads || $0.state == .waits }.count
                        }))


            // **Own sheet instead of `confirmationDialog`.** The system dialog adds
            // its own very bright scrim, which barely stands out above a dark page
            // full of posters.
            //
            // **The card grows out of the badge** (experiment `experiment-glas`):
            // instead of fading in mid-screen it emerges from the tapped icon and
            // shrinks back there on close. The scrim only fades.
            if selectionOpen {
                TakeoverSelection.scrim { selectionOpen = false }
                    .transition(.opacity)
                    .zIndex(5)
                TakeoverCard(sessions: takeover.offerings,
                                select: { hereContinueWatching($0) },
                                cancel: { selectionOpen = false })
                    .transition(.outPoint(BadgeOrigin.point))
                    .zIndex(5.1)
            }

            // Create, join, selection and the way back after leaving. On top of
            // everything because every page can open them.
            SharedFlows(takeover: takeover.offerings,
                              continueWatching: { hereContinueWatching($0) })
                .zIndex(6)

            // **What a tile menu ordered** (``TileMenu``): the loading sheet, the question before a download goes and a
            // short message. Here because not every page with tiles has its own.
            TileRequestLayer(model: model)
                .zIndex(7)
            // "Hier weiterschauen" that did not work says why, as on the Apple TV and the PC.
            TakeoverToast(takeover: takeover)
                .zIndex(8)
            #if targetEnvironment(macCatalyst)
            // The menu under the profile picture, over the pages and the settings.
            MacProfileLayer(model: model, addAccount: { toAddAccount() }, openSettings: { toSettings() })
                .zIndex(9)
            #endif
        }
        .environment(takeover)
        #if os(iOS)
        // "Server wechseln" of any offline page (`SwiftlyStatusPage.serverDived`): one question for every tab.
        .overlay(alignment: .topTrailing) { SwitchServerSheet(model: model) }
        // Once for the whole shell, never per section: every visited section stays alive, so each would open a player of its own
        // for the same live session, and the surplus ones end it.
        .liveSessionCover(model)
        #endif
        .animation(selectionOpen ? Theme.spring : (Theme.motionReduced ? Theme.fadeReduced : SwiftlyMotion.sheetExit), value: selectionOpen)
        // A flag instead of a closure from the environment, see
        // `TakeoverModel.angetippt`.
        .onChange(of: takeover.tapped) { _, an in
            guard an else { return }
            takeover.tapped = false
            if takeover.multiplePresent { selectionOpen = true }
            else if let a = takeover.offering { hereContinueWatching(a) }
        }
        .onChange(of: takeover.continueHere) { _, session in
            guard let session else { return }
            takeover.continueHere = nil
            // The remote player covered this page, so `onDisappear` ended the flow; closing it set this flag before the page
            // came back and restarted the poll. Without a flow the take-over answered "kein Plan" and nothing played.
            Task {
                await takeover.resume(model)
                hereContinueWatching(session)
            }
        }
        #if SWIFTLY_SHARE && os(iOS)
        // The link of a scanned code: the page comes when no film (and no looks sheet) is open.
        .onChange(of: ScannedCode.shared.waiting != nil && !model.playerOpen && !GiftFlow.shared.looksOpen, initial: true) { _, now in
            guard now else { return }
            Task { await openScannedCode() }
        }
        .onChange(of: ScannedCode.shared.waiting) { old, new in
            // A second link while the first one's page is being opened.
            if old != nil, new != nil, !model.playerOpen, !GiftFlow.shared.looksOpen { Task { await openScannedCode() } }
        }
        #endif
        #if DEBUG && os(iOS)
        // Proof runs only: `xcrun simctl spawn <udid> notifyutil -p de.swiftly.debug.tab.<n>` picks tab n (Region raw value),
        // so a run with the real partial blur (no idle app, XCUITest unusable) can still walk the tabs.
        .task { for await n in DebugTabSwitch.picks() { if let r = Region(rawValue: n) { section = r } } }
        #endif
        .task { takeover.start(model); if profileFirst { profileFirst = false; try? await Task.sleep(for: .milliseconds(600)); toProfile() } }
        // u1-4: another account is active: the takeover flow follows (core `rebind`).
        .onChange(of: model.session?.accountKey) { _, _ in takeover.accountChanged(model) }
        // **The gift sheet and "What's new" wait for a bare Start** (`GiftFlow.pagesAboveStart`): a page the person opened
        // (profile, settings, a title) is not covered by a sheet that came on a timer.
        .onChange(of: startDepth, initial: true) { _, depth in
            GiftFlow.shared.startDepth(depth)
        }
        // **"Go to the home page"** (the looks from the profile, "Show me my Home" on the
        // thank-you page): whatever lies above the home page is popped, so the profile slides
        // away to the right like on "back", and the person stays on the home page.
        .onChange(of: GiftFlow.shared.homeRequests) { _, _ in
            closeProfileBranch()
            place = nil
            covers[Region.start.rawValue] = nil
            paths[Region.start.rawValue] = NavigationPath()
            section = .start
        }
        // **A row heading on the home page opens its library** (``StartRail/libraryJump``): the
        // area comes up at its top, not at a detail page left open in it earlier.
        .onChange(of: model.libraryJump) { _, request in
            guard let request else { return }
            let target: Region = request.jump.art == "tvshows" ? .seriesList : .movies
            paths[target.rawValue] = NavigationPath()
            section = target
        }
        #if DEBUG
        .task {
            // Proof hook (r12-r8): `-SwiftlyLiveSignInAgainMs 12000` presses "Neu anmelden" of the failed page after that long
            // (the same call the button makes), so a shot after it shows the sign-in form.
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyLiveSignInAgainMs"), at + 1 < args.count, let ms = Int(args[at + 1]) else { return }
            try? await Task.sleep(for: .milliseconds(ms))
            model.signInAgainFromPage()
        }
        .task {
            // Proof hook: `-SwiftlyLiveSection 1` starts on that bar area (0 start, 1 movies, 2 series ...).
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyLiveSection"), at + 1 < args.count,
                  let raw = Int(args[at + 1]), let area = Region(rawValue: raw) else { return }
            section = area
        }
        #if DEBUG
        .task {
            // Measure hook (Werkzeuge/sheet-ride-run.sh): `-SwiftlyMeasureColdTitle movie:2002` opens a Seerr title page cold.
            // misst Kaltöffnung, kein Navigationsweg, nie für Bilder.
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyMeasureColdTitle"), at + 1 < args.count else { return }
            let parts = args[at + 1].split(separator: ":")
            guard parts.count == 2, let id = Int(parts[1]) else { return }
            try? await Task.sleep(for: .seconds(4))
            paths[section.rawValue].append(SeerrHit(id: id, art: String(parts[0]), title: "", year: nil,
                                                    posterPath: nil, backdropPath: nil, state: .opened))
        }
        .task {
            // Measure hook (Werkzeuge/detail-frames-run.sh): `-SwiftlyMeasureColdItem Series:s1` opens a detail page from a bare
            // item (id and type only, no seed text), like a row that carries nothing but the title.
            // misst Kaltöffnung, kein Navigationsweg, nie für Bilder.
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyMeasureColdItem"), at + 1 < args.count else { return }
            let parts = args[at + 1].split(separator: ":")
            guard parts.count == 2 else { return }
            let after = args.firstIndex(of: "-SwiftlyLiveOpenAfterMs").flatMap { args.indices.contains($0 + 1) ? Int(args[$0 + 1]) : nil } ?? 4000
            let item = Item(id: String(parts[1]), name: "", type: String(parts[0]))
            // `-SwiftlyLiveWarmMs 500`: the finger-down warm-up of the head picture that many ms before the page opens (a real
            // press-to-page takes about that long); without it the run shows the page asking for its picture itself.
            let warm = args.firstIndex(of: "-SwiftlyLiveWarmMs").flatMap { args.indices.contains($0 + 1) ? Int(args[$0 + 1]) : nil }
            try? await Task.sleep(for: .milliseconds(max(0, after - (warm ?? 0))))
            if let warm {
                NSLog("Livelauf head warm")
                if let head = model.core.headPictureAhead(session: model.session, item: item) { ImageCache.shared.warmHead(head, height: Theme.heroHeightValue) }
                try? await Task.sleep(for: .milliseconds(warm))
            }
            NSLog("Livelauf open item")
            show(item)
        }
        #endif
        .task {
            // Proof hook: `-SwiftlyOpenProfile` opens the Profile page, `-SwiftlyOpenManagement` the management hub behind its one row.
            let args = ProcessInfo.processInfo.arguments
            let hub = args.contains("-SwiftlyOpenManagement")
            guard hub || args.contains("-SwiftlyOpenProfile") else { return }
            try? await Task.sleep(for: .seconds(4))
            guard hub else { toProfile(); return }
            let flow = ManagementEntryFlow()
            for _ in 0..<30 {
                await flow.load(model)
                if flow.entry != nil { break }
                try? await Task.sleep(for: .seconds(1))
            }
            guard let entry = flow.entry else { return }
            paths[section.rawValue].append(ManagementHubRoute(entry))
        }
        .task {
            // Proof hook: `-SwiftlyKeyboardCycle` opens the search tab, where the page opens and closes the keyboard.
            #if DEBUG
            guard ProcessInfo.processInfo.arguments.contains("-SwiftlyKeyboardCycle") else { return }
            try? await Task.sleep(for: .seconds(4))
            section = .search
            #endif
        }
        #if DEBUG
        .task {
            // Proof hook: `-SwiftlyLiveSwitch loeschenSperren=1` moves that switch of the settings after a moment, through the
            // call the switch itself makes (the Mac, where a script cannot click).
            guard let set = LiveRun.value("-SwiftlyLiveSwitch")?.split(separator: "="), set.count == 2 else { return }
            try? await Task.sleep(for: .seconds(7))
            SettingsRowsFeed.shared.adoptNow(model)
            SettingsRowsFeed.shared.setSwitch(String(set[0]), set[1] == "1")
        }
        #endif
        .task {
            // Proof hook: `-SwiftlyOpenSettings settings|playback|presentation|subtitles` opens that settings page cold
            // (Allgemein, Wiedergabe, Darstellung, and Untertitel-Look as the page one level deeper than Wiedergabe).
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyOpenSettings"), at + 1 < args.count else { return }
            try? await Task.sleep(for: .seconds(4))
            #if DEBUG
            // Proof: `SWIFTLY_PROOF_LAYER_SLOW=<n>` runs the window's layer animations n times slower (a system sheet's way
            // in), so a window capture catches them.
            if let slow = ProcessInfo.processInfo.environment["SWIFTLY_PROOF_LAYER_SLOW"].flatMap(Float.init), slow > 0 {
                for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                    for window in scene.windows { window.layer.speed = 1 / slow }
                }
            }
            #endif
            switch args[at + 1] {
            case "support": SupportModel.shared.open()
            case "settings": toProfile()
            // Wiedergabe the way it is reached: the profile sheet, then the row (phone and iPad alike).
            case "playback":
                toProfile()
                try? await Task.sleep(for: .seconds(1))
                // The iPad shows it in the profile's right column (`PadProfile.firstShown`).
                if !padSidebar { placePath.append(PlaybackRoute()) }
            case "profile": toProfile()
            case "looks": GiftFlow.shared.openLooksOnHome()
            case "watchlist": toWatchlist()
            // The settings pages the way a user gets there: the profile, then the row. On the iPad and the Mac the profile is the
            // split and the page stands in its right column (`PadProfile.firstShown`); only the phone pushes it.
            case "presentation": await settingsPage(PresentationRoute())
            case "tiles": await settingsPage(TilesRoute())
            case "downloads": await settingsPage(DownloadSettingsRoute())
            // The profile's own "Downloads" row: the profile, then that row's page.
            case "profiledownloads": await settingsPage(DownloadsListRoute())
            case "server": await settingsPage(ServerSyncRoute())
            // Where a user finds it: the iPad and the Mac show Downloads as a sidebar tab (a root page with search and veil); only
            // the phone pushes the list. Pushing it onto Start's stack on a wide screen showed a page no user ever sees (prüfer 14.12.).
            case "downloadslist":
                if padSidebar, model.downloadsAn { section = .downloads }
                else { paths[section.rawValue].append(DownloadsListRoute()) }
            case "subtitles":
                toProfile()
                try? await Task.sleep(for: .seconds(1))
                if !padSidebar { placePath.append(PlaybackRoute()) }
                try? await Task.sleep(for: .seconds(1))
                // The iPad opens it in the column itself (`PadProfile.firstStart`).
                if !padSidebar { placePath.append(SubtitleLookRoute()) }
            default: break
            }
        }
        .task {
            guard AccountSwitchRun.an else { return }
            try? await Task.sleep(for: .seconds(4))
            AccountSwitchTransition.note("selbsttest: profil oeffnen")
            toProfile()
        }
        .onChange(of: AccountSwitchTransition.shared.back) { _, _ in
            guard AccountSwitchRun.an, let ms = AccountSwitchRun.profileTip else { return }
            Task { @MainActor in
                // `back` steps one pass after the tap.
                try? await Task.sleep(for: .milliseconds(max(0, ms - 5)))
                AccountSwitchTransition.note("selbsttest: profil oben angetippt (+\(ms) ms)")
                toProfile()
            }
        }
        #endif
        .task { gemeinsam.start(model) }
        // **The group starts the player, not the page.** Whoever creates or
        // joins, or whenever someone in the group sets a new title, it always
        // arrives as a queue from the server.
        .onChange(of: gemeinsam.wish?.id) { _, new in
            guard new != nil, let wish = gemeinsam.wish else { return }
            gemeinsam.wish = nil
            takeoverRequest = wish
        }
        // Play from a tile menu: the same player as above.
        .onChange(of: tileRequest.play?.id) { _, new in
            guard new != nil, let wish = tileRequest.play else { return }
            tileRequest.play = nil
            takeoverRequest = wish
        }
        // **Sent from another client** (dashboard, web client): the same player again, from
        // every section; a running one is replaced.
        .onChange(of: model.playArrival?.id) { _, new in
            guard new != nil, let arrival = model.playArrival else { return }
            model.playArrival = nil
            Task { await PlayRequest.received(arrival.order, model: model) { takeoverRequest = $0 } }
        }
        #if DEBUG && os(iOS)
        .task {
            guard JumpRun.an else { return }
            try? await Task.sleep(for: .seconds(3))
            guard let wish = await JumpRun.wish(model) else { return }
            takeoverRequest = wish
            await JumpRun.flow(model) { takeoverRequest = nil }
        }
        .task {
            guard BatteryRun.an, BatteryRun.withServer else { return }
            try? await Task.sleep(for: .seconds(3))
            guard let wish = await BatteryRun.wish(model) else { return }
            takeoverRequest = wish
            await BatteryRun.flow(model) { takeoverRequest = nil }
        }
        .task {
            guard SwitchRun.an else { return }
            try? await Task.sleep(for: .seconds(3))
            guard let wish = await SwitchRun.wish(model) else { return }
            takeoverRequest = wish
            await SwitchRun.flow(model) { takeoverRequest = nil }
        }
        .task {
            guard OfflineRun.an else { return }
            try? await Task.sleep(for: .seconds(3))
            guard let wish = await OfflineRun.wish(model) else {
                await OfflineRun.cleanUp(model)
                return
            }
            takeoverRequest = wish
            await OfflineRun.flow(model) { takeoverRequest = nil }
        }
        // Close like the player's own button (`PlayerScreen.close`): through the frame on iPhone. Setting the
        // binding to nil does not reach `PlayerCover` while the frame covers this view (SwiftUI pauses updates
        // of a view that is not in a window), so a second title never opened.
        .task {
            LiveRun.showRegion = { name in section = Region.allCases.first { String(describing: $0) == name } ?? .start }
            LiveRun.showDetail = { item in show(item) }
            LiveRun.popPage = { if !paths[section.rawValue].isEmpty { paths[section.rawValue].removeLast() } }
            LiveRun.openSettings = { toProfile() }
            #if DEBUG
            // `-SwiftlyEngineRegion <case name>` (engine-login proof): shows that section a few seconds after the start.
            let args: [String] = ProcessInfo.processInfo.arguments
            let flag: Int? = args.firstIndex(of: "-SwiftlyEngineRegion")
            let at: Int = flag.map { $0.advanced(by: 1) } ?? args.count
            if at < args.count {
                let name: String = args[at]
                Task { try? await Task.sleep(for: .seconds(12)); LiveRun.showRegion?(name) }
            }
            #endif
            LiveRun.start(model, open: { takeoverRequest = $0 },
                          close: { if let frame = PlayerFrame.active { frame.close() } else { takeoverRequest = nil } })
        }
        #endif
        .onDisappear { takeover.finish() }
        .playerCover(item: $takeoverRequest) { wish in
            PlayerScreen(model: model, item: wish.item,
                         plan: wish.plan, startAt: wish.startAt, tracks: wish.tracks)
        }
        // Deliberately without a transition: the bar should stay fixed and
        // simply be there again on return, like the content behind it. Faded in,
        // it looked like a separate sheet.
        .task { await model.remoteControlStart() }
        // **Once on opening, not continuously.** One request per launch is
        // enough: it says what has been watched and what the server no
        // longer has. Neither changes by the minute, and on the road it
        // fails anyway, in which case everything stays as is.
        // **And once more when the server is back** (F-432): what a download still owes came only with the next launch or
        // after a player closed. The short wait lets several signs of one return count as one.
        .task(id: ServerReturn.shared.round) {
            if ServerReturn.shared.round > 0 { try? await Task.sleep(for: .seconds(1)) }
            guard !Task.isCancelled else { return }
            await model.downloadsCatchUp()
        }
        // On a page that asks nothing nobody would notice the return: the missing subtitles are asked for themselves.
        .asksWhenServerSilent(model, silent: model.downloads.subtitlesWait) { model.downloads.sectionsCatchUp() }
        // Otherwise the socket stays open when the view goes away, e.g. on
        // sign-out, where `RootView` switches to the sign-in screen.
        //
        // **But not because the player is on top.** On iPhone UIKit shows the
        // player in its own frame (`PlayerFrame`, `.fullScreen`), so this view
        // disappears for SwiftUI. If the socket closed then, the server would no
        // longer treat the session as controllable, and other devices would see
        // the iPhone not at all or as "playing nothing" exactly during playback,
        // with no "Continue here". On iPad (`fullScreenCover`) this never
        // happened.
        .onDisappear {
            guard PlayerFrame.active == nil else { return }
            Task { await model.remoteControlEnd() }
            gemeinsam.finish()
        }
        .onChange(of: model.hiddenRegions) { _, hidden in
            if hidden.contains(section) { section = .start }
        }
        .onChange(of: section) { _, new in
            visited.insert(new)
            // **The profile does not stay in the old section**, or it would be on top
            // again on return. The old stack is hidden now; whatever navigates back
            // there is not seen.
            closeProfileBranch()
        }
        // **Back to below the profile means: the branch is closed.** Before, it
        // meant "the stack is empty"; if a detail page lay under the profile, the
        // icon stayed highlighted although the profile was long gone.
        .onChange(of: paths.map(\.count)) { _, numbers in
            #if DEBUG
            // Test probe (SWIFTLY_STACK_LOG=<file>): one line per change of any stack's depth, so a UI test counts pushes
            // instead of buttons (GhostTapTests: a tap during the zoom must not push a second page).
            if let log = ProcessInfo.processInfo.environment["SWIFTLY_STACK_LOG"] {
                let line = "\(Date().timeIntervalSince1970) depths=\(numbers)\n"
                if let h = FileHandle(forWritingAtPath: log) { h.seekToEndOfFile(); h.write(Data(line.utf8)); try? h.close() }
                else { try? line.write(toFile: log, atomically: true, encoding: .utf8) }
            }
            #endif
            if let branch = profileBranch, numbers[branch.section.rawValue] <= branch.depth {
                profileBranch = nil
            }
        }
        // **the side stack is emptied on account switch.**
        //
        // A stack belongs to one account; what lies on it belongs to the previous
        // one. A detail page hangs on `.task(id: title.id)`, a series page on its
        // season, search on its term, and **none** of these identifiers changes on
        // the switch. Without emptying, checkmarks and progress bars of the
        // previous account would show, and pressing Play would resume from its
        // position and report it to the new account.
        //
        // Deliberately here and not in each page: that would be five places per
        // platform, and the next new page forgets it. Found by the Mac version.
        .onChange(of: model.accountSwitch) { _, _ in
            // Already emptied from the profile selection, on tap, see below.
            guard !AccountSwitchTransition.shared.stackAlreadyEmpty() else { return }
            // The profile sheet leaves without its slide: the account swap fades (Prüfer #19), a sheet dropping away beside it is a second movement.
            var without = Transaction()
            without.disablesAnimations = true
            withTransaction(without) { emptyStack() }
        }
        // **On tap in the profile selection** (experiment `experiment-glas`,
        // design D) a still image of the page slides away; beneath it the stack
        // jumps back without animation, so nothing of it is visible.
        .onChange(of: AccountSwitchTransition.shared.back) { _, _ in
            var without = Transaction()
            without.disablesAnimations = true
            withTransaction(without) { emptyStack() }
        }
        .background { keysAbbreviation }
        .preferredColorScheme(.dark)
    }

    /// **The same shortcuts as on the Mac** (`MenuBar`): ⌘1–5 for the
    /// sections, ⌘F for search, ⌘, for settings. iPad with keyboard had no
    /// shortcut at all; holding ⌘ now shows them in the system overview.
    ///
    /// Invisible buttons because no visible counterpart is needed: every entry
    /// already has its own in the bar. Watchlist and Downloads only where the
    /// bar shows them.
    private var keysAbbreviation: some View {
        VStack {
            #if targetEnvironment(macCatalyst)
            // The Mac's keys live in its menu bar (`Gehe zu`, SwiftlyApp), where they are listed; they arrive here.
            EmptyView()
            #else
            sectionKey("Start", .start, "1")
            sectionKey("Filme", .movies, "2")
            sectionKey("Serien", .seriesList, "3")
            // The numbers follow the order of the sidebar (Funde-2 row 9): Live TV, Downloads, Anfragen, then Merkliste.
            ForEach(Array(numberedPlaces.enumerated()), id: \.offset) { i, place in
                sectionKey(place.title, place.region, KeyEquivalent(Character(String(i + 4))))
            }
            sectionKey("Suchen", .search, "f")
            Button("Einstellungen") { toSettings() }
                .keyboardShortcut(",", modifiers: .command)
            #endif
        }
        .opacity(0)
        .accessibilityHidden(true)
        .onReceive(NotificationCenter.default.publisher(for: Notification.Name("swiftlyMacBack"))) { _ in
            // ⌘[ on the Mac: one page back on the open area, as the way-back arrow does.
            if place == nil, !paths[section.rawValue].isEmpty { paths[section.rawValue].removeLast() }
        }
        .onReceive(NotificationCenter.default.publisher(for: Notification.Name("swiftlyMacGo"))) { note in
            guard let raw = note.userInfo?["region"] as? Int, let target = Region(rawValue: raw) else { return }
            if target == .liveTv, !model.liveTvOn { return }
            if target == .requests, !model.seerr.connected { return }
            if target == .watchlist, !model.watchlistShown { return }
            if target == .downloads, !(padSidebar ? model.downloadButtonShow : model.downloadsAn) { return }
            #if targetEnvironment(macCatalyst)
            // Another area of the app closes the settings window.
            place = nil
            #endif
            withTransaction(Transaction(animation: nil)) { section = target }
        }
        .onReceive(NotificationCenter.default.publisher(for: Notification.Name("swiftlyMacSettings"))) { _ in toSettings() }
    }

    private var numberedPlaces: [(title: LocalizedStringKey, region: Region)] {
        var list: [(LocalizedStringKey, Region)] = []
        if model.liveTvOn, wide { list.append(("Live TV", .liveTv)) }
        if padSidebar ? model.downloadButtonShow : model.downloadsAn { list.append(("Downloads", .downloads)) }
        if padSidebar, model.seerr.connected { list.append(("Anfragen (Bereich)", .requests)) }
        if wide, model.watchlistShown { list.append(("Merkliste", .watchlist)) }
        return list.prefix(6).map { (title: $0.0, region: $0.1) }
    }

    private func sectionKey(_ title: LocalizedStringKey, _ target: Region,
                               _ keyButton: KeyEquivalent) -> some View {
        // A keyboard switch does not animate (Emil: repeated keyboard actions stay instant).
        Button(title) { withTransaction(Transaction(animation: nil)) { section = target } }
            .keyboardShortcut(keyButton, modifiers: .command)
    }

    #if DEBUG
    /// Proof hook helper: a settings page through the profile (see `-SwiftlyOpenSettings`).
    private func settingsPage<R: Hashable>(_ route: R) async {
        toProfile()
        try? await Task.sleep(for: .seconds(1))
        if !padSidebar { placePath.append(route) }
    }
    #endif

    /// Open the profile, then settings on it: the path a tap also takes.
    private func toSettings() {
        if GiftFlow.shared.looksOpen { return }
        // The profile is the settings: on the iPad and the Mac it is the split (list left, page right); no page of its own.
        toProfile()
    }

    #if targetEnvironment(macCatalyst)
    /// "Konto hinzufügen" of the profile menu: the sign-in the account page opens for the same row, over that page.
    private func toAddAccount() {
        if GiftFlow.shared.looksOpen { return }
        MacSettingsDoor.shared.ask(.account, path: NavigationPath([ServerRoute(preset: model.session?.serverURL, kind: model.session?.kind)]))
        toProfile()
    }
    #endif

    private func emptyStack() {
        for i in paths.indices where !paths[i].isEmpty {
            paths[i] = NavigationPath()
        }
        profileBranch = nil
        place = nil
    }

    @ViewBuilder
    private func stack(_ b: Region) -> some View {
        // The lift after a long press is not a tap: a push it would cause is dropped (`SwiftlyPressGate`).
        NavigationStack(path: Binding(get: { paths[b.rawValue] }, set: { new in
            if new.count > paths[b.rawValue].count && SwiftlyPressGate.swallowsTap { return }
            #if os(iOS)
            // The Mac: a page opening is not a slide from the right; it grows out of its tile on its own (`SwiftlyMacZoom`).
            if SwiftlyMacZoom.runs, new.count > paths[b.rawValue].count {
                var t = Transaction(); t.disablesAnimations = true
                UIView.performWithoutAnimation { withTransaction(t) { paths[b.rawValue] = new } }
                return
            }
            #endif
            paths[b.rawValue] = new
        })) {
            Group {
                switch b {
                case .start:
                    HomeView(model: model)
                case .movies:
                    LibraryView(model: model, art: "movies", title: "Filme")
                case .seriesList:
                    LibraryView(model: model, art: "tvshows", title: "Serien",
                                   filter: [.all, .begun, .watchlist])
                case .search:
                    SearchView(model: model, active: section == .search)
                case .downloads:
                    DownloadsView(model: model) // tab-ok: the tab keeps its tab look
                case .liveTv:
                    LiveTVView(model: model)
                case .requests:
                    SeerrRequestsPlace(model: model, active: section == .requests)
                case .watchlist:
                    // **Wide, it is a place, not a path.** Narrow, it slides in from the
                    // right because it hangs on the icon at the top right; wide, it sits in
                    // the bar, and what sits in a bar does not slide in. Hence no back arrow
                    WatchlistView(model: model)
                }
            }
            .overlay(alignment: .topLeading) {
                if let cover = sidebarCover, cover.section == b, section == b, padSidebar { SidebarCoverStandIn(cover: cover) }
            }
            .onChange(of: paths[b.rawValue].count) { _, count in
                guard let cover = sidebarCover, cover.section == b, count <= cover.depth else { return }
                SidebarMark.shared.itemID = nil
                // The flight back needs its source until it lands; then the stand-in goes, so it never stays behind
                // when the sidebar's list scrolls.
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(800))
                    if sidebarCover == cover, paths[b.rawValue].count <= cover.depth { sidebarCover = nil }
                }
            }
            .onChange(of: section) { _, _ in SidebarMark.shared.itemID = nil }
            .targetPlace(model: model)
            #if os(iOS)
            .environment(\.titleOpener, TitleOpener { item in
                if SwiftlyPressGate.swallowsTap { return }
                AppLog.writeOut("[Zoom] Öffnen \(item.id)")
                if padSidebar { paths[b.rawValue].append(item) } else { covers[b.rawValue] = item }
            } openSeerr: { hit in
                if SwiftlyPressGate.swallowsTap { return }
                AppLog.writeOut("[Zoom] Öffnen Seerr \(hit.art)-\(hit.id)")
                if padSidebar { paths[b.rawValue].append(hit) } else { seerrCovers[b.rawValue] = hit }
            })
            // iPad with the sidebar (element-18): a title opens beside the sidebar, in the section's own stack, so the
            // sidebar stays; and it grows out of the tapped tile like on the phone, not from the middle.
            #if DEBUG
            .modifier(LiveTourHook(model: model, section: $section))
            .task {
                // Proof hook: `-SwiftlySnowTour` walks Start -> Live TV -> Start -> profile open -> closed -> Start, for a
                // screen recording of the snow (it must run on, never start anew or freeze).
                guard ProcessInfo.processInfo.arguments.contains("-SwiftlySnowTour") else { return }
                func pause(_ s: Double) async { try? await Task.sleep(for: .seconds(s)) }
                await pause(6); AppLog.writeOut("[Schnee] Tour Live TV"); section = .liveTv
                await pause(4); AppLog.writeOut("[Schnee] Tour Start"); section = .start
                await pause(3); AppLog.writeOut("[Schnee] Tour Profil auf"); toProfile()
                await pause(3); AppLog.writeOut("[Schnee] Tour Profil zu"); place = nil; paths[section.rawValue] = NavigationPath()
                await pause(4); AppLog.writeOut("[Schnee] Tour Ende")
            }
            #endif
            #endif
        }
        #if os(iOS)
        .titleCover(model: model, item: Binding(get: { covers[b.rawValue] }, set: { new in
            // Passive marks for the log (does a ghost "Gesehen" fall into a close?).
            if new == nil, let old = covers[b.rawValue] {
                AppLog.writeOut("[Zoom] Schließen beginnt \(old.id)")
                #if DEBUG
                NotificationCenter.default.post(name: .swiftlyTitleCoverCloses, object: nil)
                #endif
            }
            covers[b.rawValue] = new
        }), seerr: Binding(get: { seerrCovers[b.rawValue] }, set: { seerrCovers[b.rawValue] = $0 }))
        #endif
        // The shared zoom open (Parts/ZoomTransition.swift) hangs on the stack itself: only there do the pushed pages
        // see the namespace the tiles register in.
        .swiftlyZoomScope()
    }

}

/// **One area of the app, in front or kept alive behind the others.** Behind, it is neither seen nor touched, and nothing reads it
/// out: a screen reader found the rows of the covered Live TV page on the search page (found 23.12.).
struct SectionLayer: ViewModifier {  // internal for the gate (SectionLayerTests)
    let front: Bool

    func body(content: Content) -> some View {
        content
            .opacity(front ? 1 : 0)
            .environment(\.sectionActive, front)
            .allowsHitTesting(front)
            .accessibilityHidden(!front)
    }
}

// MARK: - Shared destinations

extension View {
    /// The jump destinations hang on the stack, not on the individual page;
    /// otherwise every section would have to know them separately.
    func targetPlace(model: AppModel) -> some View {
        self
            // **`LibraryRoute` has no destination here anymore.**
            //
            // `ItemListView` hung on it and was dead code: no caller ever created
            // the route, and the page used Apple's `ContentUnavailableView` instead
            // of our empty state, so it would have looked out of place had anyone
            // opened it. The type itself stays: Mac and TV use it, where it leads to
            // a library page of its own.
            .navigationDestination(for: SeerrHit.self) { hit in
                // Zooms out of its tile like every other title page; the same key as the Seerr cover on the phone (`TitleCover.seerrCover`).
                SeerrDetailView(model: model, hit: hit)
                    .swiftlyZoomDestination(id: "\(hit.art)-\(hit.id)")
            }
            .navigationDestination(for: Item.self) { item in
                TitlePage(model: model, item: item)
                    .swiftlyZoomDestination(id: item.id)
            }
            .navigationDestination(for: SidebarTitle.self) { opened in
                TitlePage(model: model, item: opened.item)
                    .environment(\.swiftlyBackHidden, true)
                    .swiftlyZoomDestination(id: opened.item.id, row: SidebarTitle.row)
            }
            .navigationDestination(for: CollectionRoute.self) { route in
                CollectionView(model: model, collection: route.collection, art: route.art)
            }
            .navigationDestination(for: PlaylistRoute.self) { route in
                PlaylistView(model: model, playlist: route.playlist, art: route.art)
            }
            .navigationDestination(for: WatchlistRoute.self) { _ in
                WatchlistView(model: model)
            }
            .navigationDestination(for: ProfileRoute.self) { _ in
                ProfileView(model: model)
            }
            .navigationDestination(for: QuickConnectRoute.self) { _ in
                QuickConnectView(model: model)
            }
            #if os(iOS)
            .navigationDestination(for: KontoRoute.self) { _ in KontoView(model: model) }
            .navigationDestination(for: HilfeRoute.self) { _ in HilfeView(model: model) }
            .navigationDestination(for: FehlerRoute.self) { _ in ReportView(model: model) }
            #endif
            .navigationDestination(for: SeerrRoute.self) { _ in
                SeerrSettingsView(model: model, seerr: model.seerr)
            }
            .navigationDestination(for: SeerrAdminRoute.self) { _ in
                // The same page as the profile's "Verwaltung" row (one set of tabs), not a second queue page.
                AdminEntryPage(model: model)
            }
            .navigationDestination(for: ManagementHubRoute.self) { route in
                ManagementHubView(model: model, route: route)
            }
            .navigationDestination(for: ServerLogsRoute.self) { _ in
                ServerLogsView(model: model)
            }
            .navigationDestination(for: PlaybackRoute.self) { _ in
                PlaybackSettingsView(model: model)
            }
            .navigationDestination(for: SubtitleLookRoute.self) { _ in
                SubtitleLookView(model: model)
            }
            .navigationDestination(for: SeasonRoute.self) { route in
                SeasonView(model: model, series: route.series, season: route.season)
            }
            .navigationDestination(for: PersonRoute.self) { route in
                PersonView(model: model, route: route)
            }
            .navigationDestination(for: GenreRoute.self) { route in
                GenreView(model: model, name: route.name)
            }
            .navigationDestination(for: PresentationRoute.self) { _ in
                PresentationView(model: model, page: .start)
            }
            .navigationDestination(for: TilesRoute.self) { _ in
                PresentationView(model: model, page: .tiles)
            }
            .navigationDestination(for: DownloadsListRoute.self) { _ in
                DownloadsView(model: model, subpage: true)
            }
            .navigationDestination(for: DownloadSettingsRoute.self) { _ in
                SettingsView(model: model, page: .downloads)
            }
            .navigationDestination(for: ServerSyncRoute.self) { _ in
                SettingsView(model: model, page: .server)
            }
            #if SWIFTLY_SHARE
            .navigationDestination(for: ConnectedDevicesRoute.self) { _ in ConnectedDevicesView() }
            .navigationDestination(for: ConnectDeviceRoute.self) { ConnectDeviceView(scanned: $0.code).id($0) }
            #endif
            .navigationDestination(for: LicensesRoute.self) { _ in
                LicensesView()
            }
            .navigationDestination(for: LicenseRoute.self) { route in
                if let b = LicenseState.shared?.component(id: route.id) { LicenseView(component: b) }
            }
            .navigationDestination(for: LicenseOfferingRoute.self) { _ in
                LicenseOfferingView()
            }
            #if os(iOS)
            .toolbar(.hidden, for: .navigationBar)
            // The modifier above applies to the root; pushed destinations each carry
            // it individually. That is not enough: it only takes effect after the
            // first frame, and until then a system back button showed at the top.
            // `SystemBarDistance` hides the bar on the navigation host, i.e. for the
            // whole stack.
            .background(SystemBarDistance())
            #endif
    }
}

// MARK: - Movies and series

/// A whole library as its own section.
struct LibraryView: View {
    let model: AppModel
    let art: String
    let title: LocalizedStringKey
    /// For series the third filter is named differently: "unwatched" helps
    /// little there, "new episodes" is the question people actually have.
    var filter: [LibraryFilter] = LibraryFilter.allCases
    @Environment(\.watchlistShown) private var watchlistShown

    /// What the pills offer: without the watchlist when it is switched off.
    private var offeredFilter: [LibraryFilter] {
        LibraryFilter.offered(filter, watchlist: watchlistShown)
    }

    /// Paging, filtering and sorting live in `LibraryModel`, shared with
    /// the tvOS version.
    @State private var state: LibraryModel
    /// The letter strip: where to scroll, which titles are on screen, and the letter of
    /// the topmost one.
    @State private var jump: ScrollJump?
    @State private var onScreen = OnScreenTiles()
    @State private var topLetter: String?
    @State private var sortListOpen = false
    @State private var filterListOpen = false

    /// **The persistence name must be fixed at creation.**
    ///
    /// Sort order and filter come from the store and must be correct on the
    /// first pass, otherwise the chip row shows "A–Z" for a moment and then
    /// jumps. A `@State` with an initial value can do that, setting it
    /// afterwards cannot.
    init(model: AppModel, art: String, title: LocalizedStringKey,
         filter: [LibraryFilter] = LibraryFilter.allCases) {
        self.model = model
        self.art = art
        self.title = title
        self.filter = filter
        _state = State(initialValue: LibraryModel(rememberName: art))
    }
    /// Which library of this kind is shown.
    ///
    /// A server can have several movie libraries (for example one on an
    /// external disk and one local). Before, the view silently took the first
    /// and the second was unreachable.
    ///
    /// **More than one library:** "All" at the top, then "Collections", then
    /// the libraries; the rule is in ``SectionOffering``. With only one movie
    /// and one series library and no collections there is no menu and
    /// everything looks as before.
    @State private var choice: SectionSelection = .all
    @State private var libraryListOpen = false
    /// The running load: **there is only ever one.** It is triggered from four
    /// places (identifier, library choice, late offer, "Try again"); before,
    /// they ran side by side.
    @State private var loadTask: Task<Void, Never>?
    /// An account switch is running: content, counter and error message hold
    /// still.
    @State private var change = false

    @Environment(\.wide) private var wide
    /// Is this section in front? Only then does what the scroll view reports
    /// count.
    @Environment(\.sectionActive) private var sectionActive
    @Environment(\.tabStillTimes) private var anotherTime

    /// The column count follows the width, and tiles fill their column.
    ///
    /// This used to be three fixed ones. `.adaptive` had been rejected before,
    /// rightly: with a 112 pt minimum width only two fit side by side on 390
    /// (3 × 112 + 2 × 12 is 360, but the content is only 354), leaving a gap of
    /// half a tile on the right.
    ///
    /// `Theme.columns(usableNow:)` instead works from a target width and lets the
    /// tiles stretch. On every iPhone this yields exactly the previous three.
    private func columns(_ count: Int) -> [GridItem] {
        Array(repeating: GridItem(.flexible(), spacing: Theme.tileSpacing),
              count: count)
    }

    var body: some View {
        // The width must be known before the grid: `LazyVGrid` takes its columns
        // as an argument, not as a result.
        GeometryReader { frameRect in
            content(usableNow: frameRect.size.width - Theme.margin(wide: wide) - trailingLane)
        }
        // **Before the sheets.** The order is the whole point: content, bar,
        // sheet. The reason is at `sectionBar()`.
        .sectionBar()
        // **The sheets belong on the page, not on the header.**
        //
        // They used to hang on `header`. An overlay gets the frame of what it lies
        // on, which was about a hundred points tall. The sheet therefore sat at
        // the top without a scrim, and its list got no height: only "Sort" and
        // "Cancel" were visible.
        //
        // Reproduced in the simulator. The bug is **older** than the rework of the
        // sheet motion; it was unchanged after reverting to the verified state.
        // **Without `if`: the container stays, the sheet gates itself.** Only so
        // do the transitions of scrim and card run separately.
        .shelfSheets(state: state, filter: offeredFilter,
                       filterOpen: $filterListOpen, sortingOpen: $sortListOpen)
        // No `Menu`. The same `SwiftlySheet` as for sorting; the
        // "Libraries" section separates the libraries from "All" and
        // "Collections", which are not libraries.
        .overlay(alignment: .topTrailing) {
                SwiftlySheet(opened: $libraryListOpen,
                             title: title,
                             entries: offering.entries,
                             label: { label($0) },
                             isSelected: { $0 == choice },
                             select: { new in
                                 guard new != choice else { return }
                                 model.sectionSelect(new, art: art)
                                 choice = new
                                 newLoad()
                             },
                             category: { $0 == offering.firstLibrary ? "Bibliotheken" : nil })
        }
        // **The library does not belong in the identifier.**
        //
        // It was in there once, and that was a bug: `load()` sets the choice
        // itself on the first run, which changes the identifier and cancels its
        // own task. The cancelled request came back as a failure, and the page
        // showed "No contact to the server" above the posters the second run had
        // just loaded.
        //
        // It only changes on tap, which also reloads.
        //
        // **The account switch belongs in the identifier.** It carried only sort
        // and filter; on a switch neither changes, and the library kept showing
        // the previous account's titles. On the Mac this is exactly what
        // happened. `LibraryModel.veraltet(_:)` refuses appending, so the
        // view must trigger the reload, and `.task(id:)` is where it already does
        // so for sort and filter.
        //
        // Via the identifier and not an extra `onChange`: that way the running
        // request of the old account is cancelled instead of continuing next to
        // the new one. `load()` explains why a cancellation is not a failure
        // here.
        .task(id: taskKey) {
            // **Not again on coming back from a pushed page.** The stack keeps this page as its root, but SwiftUI
            // restarts a root's `.task` when the page above is popped; a second load then ran inside the pop's frames
            // and reset the tiles. Same key, run finished, nothing stale: nothing is owed (a changed sort, filter,
            // account or library changes the key; a due refresh is `catchUp`'s job). Same guard as Start's `loadedKey`.
            if loadedTaskKey == taskKey, !state.loads, !state.outdated(model) { return }
            await loadAlone()
            if !Task.isCancelled { loadedTaskKey = taskKey }
        }
        #if DEBUG
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.libraryCommand)) { note in
            guard let command = note.object as? LiveRun.LibraryCommand, command.art == art else { return }
            liveCommand(command)
        }
        #endif
        // **A row heading on the home page asked for this page in an order.** A page that is
        // already built does not read the store again; changing the order here reloads it
        // through the identifier above, as a tap on the sort chip would.
        .onChange(of: model.libraryJump) { _, request in
            guard let request, request.jump.art == art else { return }
            state.sorting = request.jump.sorting
        }
        // **Libraries can arrive after the page.**
        //
        // `load()` picks one from `model.views` on the first run; if the list
        // is still empty then (cold start, slow server), the choice stays `nil`:
        // the title has no name and the page shows all kinds mixed until someone
        // switches by hand. Nothing triggered a second run.
        //
        // Via the identifiers and not the count: if one library disappears and a
        // new one appears, the count stays the same.
        //
        // The same applies to collections and mixed libraries: they arrive later
        // from `offeringLoad()`. If that changes what "All" reads or what may be
        // selected, it reloads.
        // Watched or bookmark changes elsewhere: reload quietly, otherwise the
        // tiles show stale bars and checkmarks.
        .catchUp(at: model.listenRefresh) { newLoad() }
        .asksWhenServerSilent(model, silent: state.waitsForServer && !listChoice) {
            await state.askAgain(model, from: { source }) { await loadAlone(quiet: true) }
        }
        .onChange(of: offeringId) { _, _ in
            let new = model.sectionSelection(art: art)
            guard new != choice || source?.key != loadedSource else { return }
            choice = new
            newLoad()
        }
    }

    #if DEBUG
    /// The `filter` live scenario (`LiveRun.scenarioFilter`) works the page the way a user does: open the sheet, tap a row, read the list.
    private func liveCommand(_ command: LiveRun.LibraryCommand) {
        switch command.action {
        case "open": filterListOpen = true; command.report = [:]
        case "close": filterListOpen = false; command.report = [:]
        case "rows":
            let rows = state.sheetRows(offered: offeredFilter)
            command.report = ["rows": rows.map { "\($0.heading ?? "")|\($0.label)|\($0.selected ? "x" : "")" },
                              "loading": rows.contains { $0.label == "\u{2026}" }]
        case "pick":
            let row = state.sheetRows(offered: offeredFilter).first { liveMatches($0, command.value) }
            if let row { state.choose(row); filterListOpen = false }
            command.report = ["found": row != nil]
        default:
            command.report = ["loads": state.loads, "identifier": state.identifier, "total": state.total, "pill": state.pillText,
                              "ids": state.items.map(\.id), "years": state.items.map { $0.productionYear ?? 0 }]
        }
    }

    /// `years:2010-2019`, `years:none`, `language:deu`, `language:none`, `status:ungesehen` against a sheet row.
    private func liveMatches(_ row: LibraryModel.SheetRow, _ want: String) -> Bool {
        #if canImport(SwiftlyCore)
        switch row.pick {
        case .years(let years)?: return want == "years:" + (years.map { "\($0.from)-\($0.to)" } ?? "none")
        case .language(let language)?: return want == "language:" + (language ?? "none")
        case .status(let value)?: return want == "status:" + LibraryFilter(rust: value).rawValue
        case nil: return false
        }
        #else
        return false
        #endif
    }
    #endif

    private func content(usableNow: CGFloat) -> some View {
        let posterCount = Theme.columns(usableNow: usableNow, wide: wide)
        // Landscape collection tiles are wider: two thirds of the poster columns, never fewer than two.
        let count = choice == .collections && model.collectionsLandscape ? max(2, posterCount * 2 / 3) : posterCount
        return ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()

            // **The one root-page frame** (rule B12): the glass header with the big title, the small title that takes its
            // place over the glass, the profile marks and the pills as the page's own rows are `TabPage`'s, the same as on
            // Start. The page passes its scroll view and its title row's parts, nothing of the header is drawn here.
            TabPage(model: model, compact: libraryCompactTitle,
                    glowImage: state.items.first.flatMap { model.gridTileImageURL($0) },
                    title: { libraryTitle }, trailing: { libraryTrailing }, below: { distance in libraryPills(distance) }) {
            ScrollViewReader { reader in
            ScrollView {
                // **Placeholder instead of a spinner.** While nothing is there, the grid
                // already shows its shape, so the page looks empty, not waiting. It
                // cross-fades once the titles arrive.
                if state.items.isEmpty, state.loads, !listChoice {
                    GridPlaceholder(columns: count)
                        .padding(.leading, Theme.margin(wide: wide))
                        .padding(.trailing, trailingLane)
                        .padding(.top, SwiftlyTokens.Spacing.sm)
                        .transition(.opacity)
                }

                LazyVGrid(columns: columns(count), alignment: .leading, spacing: Theme.gridRowGap) {
                    if choice == .collections {
                        collectionTiles
                    } else if choice == .playlists {
                        playlistTiles
                    } else {
                    ForEach(state.items) { item in
                        TitleLink(item) {
                            SwiftlyTile(model: model, item: item, width: nil)
                        }
                        .buttonStyle(Theme.PressButton())
                        .swiftlyZoomSource(id: item.id)
                        .tileMenu(item, model: model)
                        .id(item.id)
                        // Load more as soon as the third-to-last row appears, so the next batch
                        // is ready before the bottom is reached.
                        .onAppear {
                            onScreen.ids.insert(item.id)
                            updateTopLetter()
                            guard state.solvesLoadMoreOut(item.id, columns: count),
                                  let source else { return }
                            Task { await state.loadMore(model, from: source) }
                        }
                        .onDisappear {
                            onScreen.ids.remove(item.id)
                            updateTopLetter()
                        }
                    }
                    }
                }
                .padding(.leading, Theme.margin(wide: wide))
                .padding(.trailing, trailingLane)
                .padding(.top, SwiftlyTokens.Spacing.sm)
                .opacity(state.items.isEmpty && !listChoice ? 0 : 1)

                // **No spinner when loading more.** The next row arrives on its own
                // anyway; a spinner below would only say something is running, which
                // should go unnoticed.
                if state.stillMorePresent, !listChoice, state.loadMoreFailed,
                   let source {
                    Button("Erneut versuchen") {
                        Task { await state.loadMore(model, from: source) }
                    }
                    .buttonStyle(Theme.PressButton())
                    .font(.app(size: SwiftlyTokens.TypeScale.labelButton.size, weight: .semibold))
                    .foregroundStyle(Theme.accent)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .contentShape(Rectangle())
                    .padding(.top, SwiftlyTokens.Spacing.md)
                } else if state.stillMorePresent, !listChoice {
                    GridPlaceholder(columns: count, rails: 1)
                        .padding(.leading, Theme.margin(wide: wide))
                        .padding(.trailing, trailingLane)
                        .padding(.top, SwiftlyTokens.Spacing.page)
                }
            }
            // **iPhone: Apple's own scroll indicator where the letter strip is not shown**
            // (switched off, or an order without one). It can be grabbed and dragged and is as
            // smooth as the scroll itself. Never both: with the strip on, the indicator stays hidden.
            // Only for long lists: on a short one iOS draws a huge bar that cannot be grabbed.
            .scrollIndicators(phoneIndicator && shownAlphabet == nil
                              && (state.alphabet?.count ?? state.items.count) >= coreAlphabetRailMinimumTitles
                              ? .visible : .hidden)
            .animation(Theme.reveal, value: state.items.isEmpty)
            // On account switch like the home page: old content disappears at once,
            // the new one fades in staggered.
            .accountSwitchFade(model: model,
                                ready: !state.outdated(model) && (!state.items.isEmpty || !state.loads) && !state.disrupted,
                                change: $change)
            // New order means start at the top; so does the second tap on the tab
            // you are already in.
            .toTop(order: "\(state.identifier)|\(choice)", anotherTime: anotherTime,
                      active: sectionActive)
            .swiftlyRefreshable { await loadAlone() }
            // **A plain reader, not scroll targets.** `scrollTargetLayout` made the scroll
            // view anchor on tiles and, when the list changed (library, filter), centre them
            // sideways: the grid ended up off to the left. `.topLeading` never moves it
            // sideways either.
            // A short glide from letter to letter; while sliding along the strip each new
            // letter simply takes over the glide.
            .onChange(of: jump) { _, new in
                guard let new else { return }
                let anchor = jumpAnchor(for: new.id, columns: count, usableNow: usableNow)
                withAnimation(Motion.select) {
                    reader.scrollTo(new.id, anchor: anchor)
                }
            }
            .onScrollPhaseChange { _, phase in
                // A finger on the list ends a running letter jump (`LibraryModel.cancelJump`); its own glide is `.animating`.
                if phase == .interacting { state.cancelJump() }
            }
            .overlay(alignment: .trailing) {
                if let alphabet = shownAlphabet {
                    // **Appears at once, with the margin and the columns.** An animated relayout
                    // of a long grid is what pushed it sideways.
                    AlphabetRail(index: alphabet, current: topLetter, jump: { letter in
                        Task {
                            guard let source,
                                  let id = await state.jumpTarget(letter, model: model, from: source)
                            else { return }
                            jump = ScrollJump(id: id, serial: (jump?.serial ?? 0) + 1)
                        }
                    }, compactRow: 17)
                    .padding(.trailing, (trailingLane - AlphabetRail.width) / 2)
                    .padding(.top, SwiftlyTokens.Spacing.sm)
                    .padding(.bottom, wide ? 24 : Theme.stripHeight + 12)
                }
            }
            .task(id: "\(state.identifier)|\(source?.key ?? "")|\(model.accountSwitch)|\(model.alphabetShown)") {
                guard model.alphabetShown, !listChoice else { return }
                await state.loadAlphabet(model, from: source)
            }
            }
            }


            if listChoice {
                // The list is already in memory: "Collections" appears in the menu only if
                // there are any. No loading, no empty state.
            } else if change || AccountSwitchTransition.shared.waits {
                // On account switch neither error nor empty state: just empty.
            } else if state.disrupted {
                // The same text as on the home page, including the server address.
                // Before it said "Nothing here yet": the same cause with two diagnoses,
                // and the wrong one sends you to the server instead of the network.
                SwiftlyStatusPage.serverDived(model, trouble: state.trouble, retry: { newLoad() })
                    .padding(.bottom, Theme.stripHeight)
            } else if state.items.isEmpty, !state.loads {
                // **`!loads` is not decoration.** It was here while a spinner hung next
                // to it; when the spinner was removed, it dropped out too, and since then
                // "Nothing here yet" flashed for a second on first open before the titles
                // arrived. Reporting an empty library before having asked is a false
                // statement.
                SwiftlyStatusPage(
                    symbol: state.isNarrowed ? "line.3.horizontal.decrease" : "tray",
                    title: state.isNarrowed ? "Nichts gefunden" : "Hier ist noch nichts",
                    text: state.isNarrowed
                        ? "Mit diesem Filter liegt gerade nichts in der Liste."
                        : "Sobald in dieser Bibliothek etwas liegt, taucht es hier auf.",
                    quiet: state.isNarrowed
                        ? ("Filter zurücksetzen", { state.resetNarrowing() })
                        : ("Aktualisieren", { newLoad() }))
                    .padding(.bottom, wide ? 0 : Theme.stripHeight)
            }
        }
    }

    /// No switching on the road and no fly-in: header icon and content stand
    /// still.
    private var present: Bool { !change && !AccountSwitchTransition.shared.waits }

    /// The big title: the library's name, with the switch chevron only from two libraries (an empty switch asks a question
    /// with no answer). The name comes from the server, so it is not translated.
    private var libraryHeading: Text { choice == .all ? Text(title) : Text(verbatim: label(choice)) }

    private var libraryCompactTitle: CompactTitle {
        CompactTitle(text: libraryHeading, onSwitch: offering.isMenu ? { libraryListOpen = true } : nil)
    }

    @ViewBuilder private var libraryTitle: some View {
        if offering.isMenu {
            // The same `SwiftlySheet` as for sorting takes the label as a `String`, which is needed here.
            Button { libraryListOpen = true } label: {
                HStack(alignment: .firstTextBaseline, spacing: SwiftlyTokens.Spacing.xs) {
                    SwiftlyHeaderTitle(libraryHeading).lineLimit(1).truncationMode(.tail)
                    Image(icon: "chevron.down", size: 15)
                        .font(Theme.listTitle)
                        .foregroundStyle(Theme.font)
                        .accountSwitchPart(present: present)
                }
            }
            .buttonStyle(Theme.PressButton())
        } else {
            SwiftlyHeaderTitle(libraryHeading)
        }
    }

    /// Wide, the count sits up in the title row, as on the Mac; narrow, the profile marks are the frame's.
    @ViewBuilder private var libraryTrailing: some View {
        if wide, shown > 0, listChoice || state.countShown != nil {
            CountMark(count: shown).accountSwitchPart(present: present)
        }
    }

    private func libraryPills(_ distance: CGFloat) -> some View {
        ShelfControls(state: state, filter: offeredFilter, filterOpen: $filterListOpen, sortingOpen: $sortListOpen,
                      offset: distance, onlyCount: listChoice ? shown : nil)
            .accountSwitchPart(present: present)
    }

    // The control row lives in `ShelfControls` (CollectionPage.swift); the
    // collection page needs the same one.

    /// Restarts `load()` and cancels the previous run.
    private func newLoad() {
        Task { await loadAlone() }
    }

    /// `load()` as the only run: the previous one is cancelled, and if this
    /// one is cancelled (`.task(id:)`), the cancellation propagates.
    private func loadAlone(quiet: Bool = false) async {
        loadTask?.cancel()
        let task = Task { await load(quiet: quiet) }
        loadTask = task
        await withTaskCancellationHandler { await task.value } onCancel: { task.cancel() }
    }

    private func load(quiet: Bool = false) async {
        if model.views.isEmpty { await model.loadViews() }
        // Collections and mixed libraries arrive on the side; the page does not
        // wait for them. When they arrive, `offeringId` signals it and the
        // choice is rechecked.
        Task { await model.offeringLoad() }
        // **The remembered choice belongs to an account.** It is checked against
        // the signed-in account's offer on every load; a library of the previous
        // account does not exist in it, and the page falls back to "All" instead
        // of requesting a foreign identifier.
        choice = model.sectionSelection(art: art)
        guard !listChoice else { return }
        loadedSource = source?.key
        await state.load(model, from: source, quiet: quiet)
    }

    /// What the title offers as choices. From two entries it becomes a menu.
    private var offering: SectionOffering { model.sectionOffering(art: art) }

    /// If this changes, the choice is rechecked, via the identifiers and not
    /// the count: if one library disappears and a new one appears, the count
    /// stays the same.
    private var offeringId: String {
        offering.entries.map(\.rememberValue).joined(separator: ",") + "|"
            + offering.allSources.joined(separator: "+")
    }

    /// What the grid reads from. `nil`: there is nothing in this section.
    private var source: ShelfSource? {
        switch choice {
        case .all:
            // From one library as before the rework; from several, filtered to one
            // per title (``TitleFilter``).
            offering.hasInventory
                ? ShelfSource(parent: offering.allOut, art: art,
                              onlyOut: offering.allOut == nil ? offering.allSources : [])
                : nil
        case .library(let id):
            ShelfSource(parent: id, art: art)
        case .collections, .playlists:
            nil
        }
    }
    @State private var loadedSource: String?
    /// The `.task` key the last finished load ran for (see the guard on the task).
    @State private var loadedTaskKey: String?
    private var taskKey: String { "\(state.identifier)|\(model.accountSwitch)|\(source?.key ?? "-")" }

    private var collectionList: [ItemCollection] {
        model.collectionDirectory?.collections(art: art) ?? []
    }

    /// What the counter badge shows.
    private var shown: Int {
        switch choice {
        case .collections: collectionList.count
        case .playlists:   playlistList.count
        default:           state.total
        }
    }

    /// "Collections" and "Playlists" come from memory, not from a query.
    private var listChoice: Bool { choice == .collections || choice == .playlists }

    /// The strip only where it means something: switched on, a grid of titles, and more
    /// than one entry for the order on screen (only the name order has an A-Z strip).
    private var shownAlphabet: AlphabetIndex? {
        guard model.alphabetShown, !listChoice,
              let alphabet = state.currentAlphabet,
              // Long lists only, as on the Mac: a strip for eight titles is noise.
              alphabet.count >= coreAlphabetRailMinimumTitles else { return nil }
        return alphabet
    }

    /// The anchor that jumps to a tile without moving the grid sideways
    /// (``ScrollJump/anchor(index:columns:leading:trailing:usable:spacing:)``).
    private func jumpAnchor(for id: String, columns: Int, usableNow: CGFloat) -> UnitPoint {
        guard let index = state.items.firstIndex(where: { $0.id == id }) else { return .top }
        return ScrollJump.anchor(index: index, columns: columns, leading: Theme.margin(wide: wide),
                                 trailing: trailingLane, usable: usableNow, spacing: Theme.tileSpacing)
    }

    /// **The right margin makes room for the strip** and centres it, so the gap to the
    /// screen edge and the gap to the posters are the same. On iPhone the margin grows
    /// from 18 to the strip's width; on iPad the wide margin already fits it. Without the
    /// strip (not "By name", or switched off) the margin is the usual one again.
    /// Narrow iPhone without the strip: the system scroll indicator does the fast scrolling.
    private var phoneIndicator: Bool {
        #if os(iOS)
        return !wide
        #else
        return false
        #endif
    }

    private var trailingLane: CGFloat {
        let margin = Theme.margin(wide: wide)
        return shownAlphabet == nil ? margin : max(margin, AlphabetRail.width)
    }

    /// The letter of the first loaded title on screen (the grid keeps a row or so beyond
    /// the edge alive, so the top row or the one just above it). **Written only when it
    /// changes**: tiles come and go on every scroll, and a state change per tile would
    /// redraw the whole page each time.
    private func updateTopLetter() {
        guard shownAlphabet != nil else { return }
        // One scan per burst of appear/disappear calls (about six tiles per row passed), not one per tile.
        onScreen.coalesce {
            guard let alphabet = shownAlphabet,
                  let item = state.items.first(where: { onScreen.ids.contains($0.id) }) else { return }
            let letter = state.key(of: item, in: alphabet)
            if letter != topLetter { topLetter = letter }
        }
    }

    private var playlistList: [VideoPlaylist] {
        model.playlistDirectory?.playlists(art: art) ?? []
    }

    /// **Playlists in the same grid, with the same tile**, as collections are. Under
    /// the name it shows how many entries there are in this section.
    @ViewBuilder
    private var playlistTiles: some View {
        ForEach(playlistList) { list in
            NavigationLink(value: PlaylistRoute(playlist: list.item, art: art)) {
                SwiftlyTile(model: model, item: list.item, width: nil,
                           inquiry: String(localized: "\(list.count(art: art)) Titel"))
            }
            .buttonStyle(Theme.PressButton())
        }
    }

    /// **Collections in the same grid, with the same tile.** Under the name,
    /// instead of the year, it shows how many movies or series are in it.
    @ViewBuilder
    private var collectionTiles: some View {
        ForEach(collectionList) { collection in
            NavigationLink(value: CollectionRoute(collection: collection.item, art: art)) {
                SwiftlyTile(model: model, item: collection.item, width: nil,
                           inquiry: countText(collection.count(art: art)),
                           mosaicSource: (collection, art),
                           landscapeURL: model.collectionsLandscape ? model.collectionLandscapeURL(for: collection.item) : nil,
                           landscape: model.collectionsLandscape)
            }
            .buttonStyle(Theme.PressButton())
        }
    }

    private func countText(_ n: Int) -> String {
        ItemCollection.countText(art: art, count: n)
    }

    private func label(_ w: SectionSelection) -> String {
        switch w {
        case .all:
            art == "tvshows" ? String(localized: "Alle Serien") : String(localized: "Alle Filme")
        case .collections:
            String(localized: "Sammlungen")
        case .playlists:
            String(localized: "Wiedergabelisten")
        case .library(let id):
            offering.library(id)?.name ?? ""
        }
    }
}

// MARK: - Detour from an episode to its series

/// Fetches the series for the episode and shows the **series page**, with
/// the episode's season already selected.
///
/// Not the bare episode list: the same page as from "Recently added" was
/// intended, with hero image, play button, Direct Play and the tabs. List
/// entries carry only `seriesId`, not the series itself, hence this
/// intermediate step.
struct SeasonTarget: View {
    let model: AppModel
    let episode: Item

    @State private var series: Item?
    @State private var slow = false
    /// The waiting page does not scroll; the header reads a fixed zero.
    @State private var waitingScroll = ScrollDistance()
    @Environment(\.dismiss) private var dismiss

    /// **What is prefetched is there immediately**, so the empty page never
    /// appears.
    ///
    /// Supplied later, the value would come too late: the empty pass has
    /// already happened, and that is exactly what you see. The same reasoning
    /// as `Backdrop` on tvOS, and literally the path the Mac version takes.
    @MainActor init(model: AppModel, episode: Item) {
        self.model = model
        self.episode = episode
        #if DEBUG
        // Proof hook: with `-SwiftlyEpisodeHang` the cache is skipped too, so the waiting page shows on a warm run.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyEpisodeHang") { _series = State(initialValue: nil); return }
        #endif
        _series = State(initialValue: SeriesCache.shared.series(for: episode, with: model))
    }
    /// **Fetch the season fresh, don't trust the tile's.**
    ///
    /// The list entry carries the season it had when the home page loaded.
    /// Someone who finishes a season and adds the next one still has the old
    /// one there: the page then opened with "Play S6E1" on top and season 5 in
    /// the episode list. The same pattern as the resume point in
    /// `HomeView.starte`, with the same remedy.
    @State private var freshSeasonID: String?

    var body: some View {
        ZStack {
            // On the Mac the page opens with a cross-fade over the page before: this ground fades in with the content
            // (it stood solid over the old page, so an episode's page came out of a dark area instead).
            Theme.reason.ignoresSafeArea().swiftlyMacFadesIn()
            if let series {
                SeriesDetailView(model: model, series: series,
                                 startSeasonID: freshSeasonID ?? episode.seasonId,
                                 startSeasonNumber: episode.parentIndexNumber)
            } else if disrupted {
                // Fetching the series failed: otherwise a black page would remain, with
                // only the back swipe as a way out.
                ZStack(alignment: .topLeading) {
                    DisturbHint(model: model, retry: { Task { await seriesFetch() } },
                                 spacingTop: 120)
                        .frame(maxHeight: .infinity, alignment: .top)
                    DetailHeaderReader(title: "", distance: waitingScroll, back: { dismiss() })
                }
            } else {
                // **Never a black page** (Emil pass 11.12.: the episode page stood black, no picture, no ring, twice). The page
                // usually arrives by itself, so the first 0.4 s stay quiet; after that the shared "one moment" page with a way back.
                ZStack(alignment: .topLeading) {
                    if slow { SwiftlyStatusPage(.loading, title: Text("Wird geladen")) }
                    // The page frame's own header, so the way back stands where it stands on the loaded page.
                    DetailHeaderReader(title: "", distance: waitingScroll, back: { dismiss() })
                }
                .task { try? await Task.sleep(for: .milliseconds(400)); slow = true }
            }
        }
        #if os(iOS)
        // **Must be set here, not only in the series page.**
        //
        // This view is an intermediate step: it shows a spinner until the series
        // has been fetched. Without the line, Apple's bar shows in the meantime,
        // and the system button flashes before ours replaces it. Every jump
        // destination must set it itself; one that forgets will flash.
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task { await seriesFetch() }
    }

    /// Fetching the series failed, not cancelled.
    @State private var disrupted = false

    private func seriesFetch() async {
        // An episode that names no series cannot lead to a season page: say so (with a way to try again) instead of waiting.
        guard let id = episode.seriesId else { disrupted = true; return }
        disrupted = false
        #if DEBUG
        // Proof hook: `-SwiftlyEpisodeHang` never answers, so a run can see the waiting state.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyEpisodeHang") { try? await Task.sleep(for: .seconds(3600)); return }
        #endif
        async let freshValue = model.item(id: episode.id)
        if series == nil {
            let fetched = await model.item(id: id)
            // So the next path to the same series does not take it again: search,
            // "Similar", a second attempt.
            if let fetched { SeriesCache.shared.remember(fetched) }
            if fetched == nil, Task.isCancelled { return }
            series = fetched
            disrupted = fetched == nil
        }
        freshSeasonID = await freshValue?.seasonId
    }
}

#if DEBUG
/// Proof hook: `-SwiftlyLiveTour` walks Start -> Live TV -> tune a channel -> channel box -> close -> back, about 2 s per
/// step, for a screen recording (needs Live TV on; run with `-SwiftlyFixtureToken`).
private struct LiveTourHook: ViewModifier {
    let model: AppModel
    @Binding var section: Region
    func body(content: Content) -> some View {
        content.task {
            guard ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveTour") else { return }
            func pause(_ s: Double) async { try? await Task.sleep(for: .seconds(s)) }
            await pause(4); section = .start
            await pause(2); section = .liveTv
            await pause(4)
            guard let store = LiveStore.shared(app: model) else { return }
            store.open()
            await pause(2)
            if let first = store.menuChannels().first { store.select(first.id) }
            await pause(6)
            NotificationCenter.default.post(name: LiveRun.openLayer, object: "episodes")
            await pause(2.5)
            NotificationCenter.default.post(name: LiveRun.openLayer, object: "episodes")
            await pause(2)
            store.stop()
            await pause(2.5)
            section = .start
        }
    }
}
#endif

#if DEBUG
extension Notification.Name {
    /// A title cover begins to close (proof hook `-SwiftlyPlayDuringClose`, HomeView).
    static let swiftlyTitleCoverCloses = Notification.Name("swiftlyTitleCoverCloses")
}
#endif

/// Hands the place opener down and presents the place sheet.
struct PlaceSheetHost: ViewModifier {  // internal: the gate (SupportOverProfileTests) puts the support page over it
    let model: AppModel
    @Binding var place: SheetPlace?
    @Binding var path: NavigationPath
    @Binding var cover: Item?
    let opener: PlaceOpener?
    /// iPad: the profile rises from below over the whole screen and keeps the design's two columns; the phone keeps its sheet.
    var full = false

    func body(content: Content) -> some View {
        content
            // The page under the profile keeps snowing while it opens and closes; the profile itself has none (`PlaceStack`).
            .environment(\.placeOpener, opener)
            #if os(iOS) && !targetEnvironment(macCatalyst)
            .onChange(of: place != nil, initial: true) { _, over in SupportModel.shared.overPlace = over }
            #endif
            #if targetEnvironment(macCatalyst)
            // The Mac's settings are a window over the app, which stays as it is behind them.
            .accessibilityHidden(place != nil)
            .overlay {
                ZStack {
                    if let place {
                        PlaceStack(model: model, place: place, path: $path, cover: $cover, full: true) { self.place = nil }
                            .transition(MacSettingsTransition())
                    }
                }
                .animation(SwiftlyMotion.animation(.menu, reduceMotion: Theme.motionReduced, exit: place == nil), value: place == nil)
            }
            .onChange(of: place) { _, now in if now == nil { reset() } }
            #elseif os(iOS)
            .swiftlySystemSheet(item: Binding(get: { full ? nil : place }, set: { place = $0 }), onDismiss: reset) { shown in
                PlaceStack(model: model, place: shown, path: $path, cover: $cover, full: false) { place = nil }
            }
            // iPad and Mac alike: Apple's own cover from below. The Mac had a hand-made layer that moved up instead; the system's cover is one move, drawn by the system.
            .swiftlySystemCover(item: Binding(get: { full ? place : nil }, set: { place = $0 }), onDismiss: reset) { shown in
                PlaceStack(model: model, place: shown, path: $path, cover: $cover, full: true) { place = nil }
            }
            #endif
    }

    private func reset() {
        path = NavigationPath()
        cover = nil
    }
}

#if os(iOS)
// MARK: - SheetPlace sheet

/// **Profil and Merkliste on the phone: a large sheet from below**. They are a place of their own, not a level deeper, so they no longer slide in from
/// the right. The pages inside are the same pages; what they open pushes from the right in the sheet's own stack (the same
/// destinations as every tab, `targetPlace`), a title zooms up as its cover like everywhere, and the X or a swipe down
/// closes the whole sheet however deep it is.
struct PlaceStack: View {  // internal: the gate (Tests/GatesIOS) shows the profile the way the app does, inside this stack
    let model: AppModel
    let place: SheetPlace
    @Binding var path: NavigationPath
    @Binding var cover: Item?
    /// iPad: shown as a full-screen cover with the iPad's own layout (two columns), not phone-wide.
    let full: Bool
    let close: () -> Void
    @Environment(\.wide) private var wide

    private var opener: TitleOpener {
        TitleOpener { item in
            if SwiftlyPressGate.swallowsTap { return }
            AppLog.writeOut("[Zoom] Öffnen \(item.id) (Blatt)")
            cover = item
        }
    }

    /// Before iOS 26 the rows push through this instead of a `NavigationLink` (`PlacePushLink`, F-455).
    private var push: ((any Hashable) -> Void)? {
        if #available(iOS 26.0, *) { return nil }
        return { value in if !SwiftlyPressGate.swallowsTap { path.append(value) } }
    }

    var body: some View {
        Group {
            if wide, place == .profile {
                // **No stack here** (F-344): the two columns bring their own (`PadProfile`), and SwiftUI ignores a stack inside a stack.
                #if targetEnvironment(macCatalyst)
                MacSettingsView(model: model, close: close)
                    .environment(\.titleOpener, opener)
                    .environment(\.placeClose, nil)
                #else
                ProfileView(model: model)
                    .environment(\.titleOpener, opener)
                #endif
            } else {
                // The lift after a long press is not a tap (`SwiftlyPressGate`), as in the tab stacks.
                NavigationStack(path: Binding(get: { path }, set: { new in
                    if new.count > path.count && SwiftlyPressGate.swallowsTap { return }
                    path = new
                })) {
                    Group {
                        switch place {
                        case .profile: ProfileView(model: model)
                        case .watchlist: WatchlistView(model: model)
                        }
                    }
                    .targetPlace(model: model)
                    .environment(\.titleOpener, opener)
                }
                .environment(\.placePush, push)
            }
        }
        // On the Mac the settings lie under the window's own flows (`MainView`).
        .modifier(CoverFlows(model: model, off: ProcessInfo.processInfo.isMacCatalystApp))
        .titleCover(model: model, item: $cover)
        #if !targetEnvironment(macCatalyst)
        .supportSheet(model: model, overPlace: true)
        #endif
        .swiftlyZoomScope()
        .environment(\.placeClose, PlaceClose(close: close))
        .environment(\.seasonSnowAllowed, false)
        .presentationDetents([.large])
        .presentationBackground(Theme.reason)
        .presentationCornerRadius(Theme.cornerSheet)
    }
}
#endif


#if DEBUG && os(iOS)
/// Proof runs only (see `MainView`): Darwin notifications `de.swiftly.debug.tab.0...7` as a stream of tab indices.
enum DebugTabSwitch {
    nonisolated(unsafe) private static var continuation: AsyncStream<Int>.Continuation?
    static func picks() -> AsyncStream<Int> {
        AsyncStream { c in
            continuation = c
            let center = CFNotificationCenterGetDarwinNotifyCenter()
            for n in 0...7 {
                CFNotificationCenterAddObserver(center, nil, { _, _, name, _, _ in
                    guard let raw = (name?.rawValue as String?)?.split(separator: ".").last, let i = Int(raw) else { return }
                    DebugTabSwitch.continuation?.yield(i)
                }, "de.swiftly.debug.tab.\(n)" as CFString, nil, .deliverImmediately)
            }
        }
    }
}
#endif

/// A title opened from a bookmark in the iPad sidebar: its own route so the page zooms out of the sidebar's cover, which
/// lies outside the section stack's zoom scope.
struct SidebarTitle: Hashable {
    static let row = "sidebar"
    let item: Item
}

/// The cover of the sidebar bookmark that was tapped, where it stands in the window.
struct SidebarCover: Equatable {
    let item: Item
    let frame: CGRect
    let url: URL?
    /// The section whose stack opened the page, and its path length before the push: back at or below it, the page is
    /// closed and the stand-in goes once the flight back is over.
    var section: Region
    var depth: Int
}

/// **The stand-in of the tapped sidebar cover inside the section stack.** Apple's zoom finds only sources inside the stack
/// that pushes the page; the sidebar lies beside it, so the page grew out of the middle. This draws the same cover exactly
/// over the sidebar's (the stack does not clip it) and is the zoom source, so the page grows out of it and shrinks back.
private struct SidebarCoverStandIn: View {
    let cover: SidebarCover
    @Environment(\.swiftlyGlobalScale) private var scale
    var body: some View {
        GeometryReader { room in
            let origin = room.frame(in: .global).origin
            NetworkImage(url: cover.url, symbolText: cover.item.coverSymbol)
                .frame(width: SwiftlyLibraryRow<EmptyView>.posterSize.width, height: SwiftlyLibraryRow<EmptyView>.posterSize.height)
                .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                .swiftlyZoomSource(id: cover.item.id, row: SidebarTitle.row)
                // Both are on-screen (global) positions; the offset is in the scaled picture's own units (`MacScale`).
                .offset(x: (cover.frame.minX - origin.x) / scale, y: (cover.frame.minY - origin.y) / scale)
        }
        #if os(iOS)
        .background(SidebarZoomUnclip())
        #endif
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

#if os(iOS)
/// **The stack must not clip the stand-in.** It lies left of the stack's bounds, over the sidebar; the navigation
/// controller's views clip to their bounds, so the flight would slide out from behind the sidebar's edge. Turns clipping off
/// on the way from here up to the window and in the top levels of the navigation controller's view (the transition's
/// container), never deeper: the pages' own scroll views keep theirs.
private struct SidebarZoomUnclip: UIViewRepresentable {
    final class Probe: UIView {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            var up: UIView? = self
            while let v = up { v.clipsToBounds = false; up = v.superview }
            var responder = next
            while let r = responder, !(r is UINavigationController) { responder = r.next }
            guard let nav = responder as? UINavigationController else { return }
            func open(_ v: UIView, _ depth: Int) {
                if v is UIScrollView { return }
                v.clipsToBounds = false
                if depth < 3 { v.subviews.forEach { open($0, depth + 1) } }
            }
            open(nav.view, 0)
        }
    }
    func makeUIView(context: Context) -> Probe { Probe() }
    func updateUIView(_ uiView: Probe, context: Context) {}
}
#endif

/// Why "Hier weiterschauen" did not work, over whichever page is open (`TakeoverModel.error`); it goes by itself.
struct TakeoverToast: View {
    let takeover: TakeoverModel

    var body: some View {
        ZStack {
            if let error = takeover.error {
                SwiftlyToast(text: error) { takeover.error = nil }
            }
        }
        .animation(Theme.reveal, value: takeover.error)
    }
}
