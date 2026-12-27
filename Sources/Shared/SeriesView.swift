import JellyfinKit
import OSLog
import SwiftlyDesign
import SwiftUI

import SwiftlyCore
import SwiftlyDesign

/// The series page.
///
/// Its core is the one big button: it knows where you are. The episode in progress, or the next unwatched one if
/// none is open, comes from the Rust core (`SeriesVm`, owned by `SeriesCore`); the page draws its parts (seasons,
/// episode rows, head and main button, cast, extras, similar, watchers) and sends intents back.
struct SeriesDetailView: View {
    let model: AppModel
    let series: Item
    /// The season of the episode we came from, by ID and by number (some servers return no `SeasonId`); the core
    /// picks the season from them and its own state.
    var startSeasonID: String? = nil
    var startSeasonNumber: Int? = nil

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @Environment(\.broad) private var broad
    @Environment(\.watchlistShown) private var watchlistShown
    @Environment(\.displayScale) private var pixelMetric
    @State private var pagesWidth: CGFloat = 0

    /// How far it has scrolled; only `DetailHeaderReader` reads it, so a scroll step does not rebuild the page.
    @State private var distance = ScrollDistance()

    /// The page's data owner, the core's `SeriesVm` (`SeriesCore`); `nil` when there is no account.
    @State private var holder = PageCoreHolder<SeriesCore>()
    private var page: SeriesCore? {
        if prewarm { return nil }
        return holder.core { SeriesCore(app: model, item: series, startSeasonID: startSeasonID, startSeasonNumber: startSeasonNumber) }
    }
    @State private var loadSheet = false
    /// The count was unknown once on this page: the chevron's width stays reserved after the answer (see `PageTab`).
    @State private var seasonCountWasPending = false
    /// When the page was made: the device trace says how long after it the season chevron stood.
    @State private var openedAt = Date()
    @State private var loadItem: [DownloadItem] = []
    @State private var selectionOpen = false
    @State private var loadTitle = ""
    @State private var play: PlayRequest?
    @State private var moreOpen = false
    /// What Seerr adds to the More list (report a problem, delete from the server) and its two sheets.
    @State private var seerrMenu = SeerrTitleMenu()
    @State private var message: String?
    @State private var prepares = false
    @State private var tab = 0
    @State private var gridWidth: CGFloat = 0
    @State private var seasonListOpen = false
    /// The same series at Seerr (when connected): season state, request sheet, titles not on the server.
    @State private var seerr: SeerrTitleFlow?

    @MainActor init(model: AppModel, series: Item, startSeasonID: String? = nil, startSeasonNumber: Int? = nil) {
        self.model = model
        self.series = series
        self.startSeasonID = startSeasonID
        self.startSeasonNumber = startSeasonNumber
    }

    /// Display only, for ``FirstOpenPrewarm``: a stand-in series without a core, so nothing loads, starts or reports.
    private var prewarm = false
    @MainActor init(prewarmModel model: AppModel) {
        self.init(model: model, series: Item(id: "prewarm", name: "", type: "Series"))
        prewarm = true
    }

    private var current: Item { page?.item ?? series }

    /// "Extras" (tab 3) is reserved from frame 1 and drawn only when the title has some.
    private var hiddenTabs: Set<Int> {
        let none = more?.extras.isEmpty ?? true
        return none ? Set<Int>([3]) : Set<Int>()
    }

    #if DEBUG
    /// Proof hook: `-SwiftlyLiveOpenMore` opens the "Mehr" menu once the page has settled.
    private var openMoreHook: some View {
        Color.clear.frame(width: 0, height: 0).task {
            guard ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveOpenMore") else { return }
            try? await Task.sleep(for: .seconds(3))
            moreOpen = true
        }
        .task {
            // Proof hook: `-SwiftlyLiveOpenSeasons` opens the season list once the page has settled.
            guard ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveOpenSeasons") else { return }
            try? await Task.sleep(for: .seconds(4))
            seasonListOpen = true
        }
        .task {
            // Proof hook (Werkzeuge/load-sheet-ride-run.sh): `-SwiftlyLiveOpenLoad <ms>` opens the season download sheet <ms>
            // after the page appears, so a slow fixture delivers the episode counts while the sheet is already open.
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyLiveOpenLoad"), at + 1 < args.count else { return }
            try? await Task.sleep(for: .milliseconds(Int(args[at + 1]) ?? 1500))
            selectionOpen = true
        }
    }
    #endif
    private var button: SeriesButtonPart? { page?.model.button }
    private var seasonList: [SeasonRow] { page?.model.seasons.seasons ?? [] }
    /// What decides when the Seerr side is (re)started: the series' TMDB id and the seasons the server has.
    private var seerrKey: String {
        let numbers = seasonList.compactMap(\.number).map(String.init).joined(separator: ",")
        return "\(page?.model.tmdbId().map(String.init) ?? "-")|\(numbers)|\(model.seerr.connected)"
    }
    /// **The season button's chevron is the core's rule** (`SeasonsPart.chevron`): the button is always a menu, so the
    /// chevron stands from frame 1 and no answer (list, count, Seerr) ever toggles it. A pending count keeps the chevron's width reserved.
    private var seasonsOffered: Bool { page?.model.seasons.chevron ?? false }
    private var seasonCountPending: Bool { page?.model.seasons.countPending ?? false }
    private var chevronTrace: String { "\(seasonsOffered)" }

    private func startSeerr() async {
        guard model.seerr.connected, let tmdb = page?.model.tmdbId() else { return }
        let numbers = seasonList.compactMap(\.number)
        if let flow = seerr, flow.tmdb == tmdb { flow.setLibrary(numbers); return }
        // A flow warmed when the tile was pressed already has (or is getting) Seerr's answer: take it over.
        if let warmed = SeerrTitleWarm.flow(tmdb: tmdb) {
            seerr = warmed
            warmed.setLibrary(numbers)
            if warmed.ready { return }
            await warmed.start(library: numbers)
            return
        }
        await model.seerr.start.wait()
        let flow = SeerrTitleFlow(hub: model.seerr.hub, art: "tv", tmdb: tmdb)
        seerr = flow
        await flow.start(library: numbers)
    }

    private var selectedSeason: SeasonRow? {
        let id = page?.model.seasons.selected
        return seasonList.first { $0.id == id }
    }
    private var more: MorePart? { page?.model.more }
    private var title: String {
        // The loaded item, not the one the page was opened with: a link or a row may carry only the id (film page: the same).
        guard let name = button?.title, !name.isEmpty else { return current.name }
        return name
    }

    private var headerImage: URL? {
        button?.image.flatMap { URL(string: $0.address) } ?? model.headerImageURL(for: series)
    }
    private var logoImage: URL? {
        button?.logo.flatMap { URL(string: $0.address) } ?? model.logoURL(for: series)
    }

    var body: some View {
        SeriesPageFrame(mode: .library, title: title, logo: logoImage, secondaryLine: button?.secondaryLine,
                        headerImage: headerImage, blur: page?.model.button.imageBlurHash,
                        stand: page?.model.button.tileImages.compactMap { URL(string: $0.address) } ?? [],
                        distance: distance, back: { back() }, share: ShareTitleLink(item: current),
                        onWidth: { pagesWidth = $0 }, hidden: seerrMenu.sheetOpen,
                        proof: { proofRow },
                        action: {
                            primaryButton
                            actionRail
                        },
                        description: { description },
                        tabs: {
        PageTab(title: ["Folgen", "Besetzung", "Ähnliches", "Extras"],
               selected: $tab,
               firstLabel: seasonList.isEmpty ? nil
                   : (selectedSeason?.name ?? String(localized: "Staffel")),
               firstChevron: seasonsOffered,
               firstChevronReserved: seasonCountPending || seasonCountWasPending,
               chevronOpen: seasonListOpen,
               hiddenTabs: hiddenTabs,
               onReselect: { _ in
                   if seasonsOffered { withAnimation(Theme.leap) { seasonListOpen.toggle() } }
               })
        .onChange(of: seasonCountPending, initial: true) { _, pending in
            if pending { seasonCountWasPending = true }
        }
        .onChange(of: chevronTrace, initial: true) { _, _ in
            guard !prewarm else { return }
            let ms = Int(Date().timeIntervalSince(openedAt) * 1000)
            AppLog.writeOut("[Staffelpfeil] chevron \(seasonsOffered ? "shown" : "hidden") "
                + "at +\(ms) ms, source=core-always, series=\(series.id), seasons=\(seasonList.count), "
                + "expected=\(page?.model.seasons.expected ?? 0), core=\(page != nil)")
        }
                        },
                        content: {
                            switch tab {
                            case 0: episodesList.readColumn(wide: wide, inset: Theme.margin(wide: wide))
                            case 1: cast
                            case 3 where more?.extras.isEmpty == false: extrasSection
                            default: similarSection
                            }
                        },
                        foot: {
                            WatchersStrip(model: model, list: (more?.watchers ?? []).map(Watcher.init(core:)))
                                .padding(.top, SwiftlyTokens.Spacing.sm)
                        },
                        over: {

            // The sheet hangs on an empty surface; without the `if`, wide windows would get two paths to the
            // same actions.
            SwiftlySheet(opened: $moreOpen, title: sheetTitle, actions: moreActions)
                .zIndex(20)
            SeerrTitleMenuSheets(menu: seerrMenu, model: model) { back() }
            // **The sheet is always in the tree, even when empty.** It used to hang on `if !loadItem.isEmpty`,
            // and on the **first** open the items and `opened` were set in the same pass: the view was created
            // at the moment it should already be open, with no closed state to slide in from.
            LoadFlow(opened: $loadSheet, model: model, entries: loadItem,
                      title: loadTitle, images: loadImages,
                      failed: { message = $0 })
                .zIndex(20)
            // **The selection sits in front of the load sheet, not beside it.** It only collects episodes;
            // space, Wi-Fi and size are still computed by `LoadFlow`.
            LoadSelection(opened: $selectionOpen, model: model, series: current,
                        seasonIDs: seasonList.map(\.id),
                        seasons: { seasonItems },
                        preloaded: { selectedSeason.map { [$0.id: openEpisodes] } ?? [:] }) { selected, quality, audio in
                let newOne = selected.compactMap { episode in
                    entries(episode)?.inQuality(quality)
                        .withAudio(audio, streams: episode.mediaSources?.first?.mediaStreams ?? [])
                }
                guard !newOne.isEmpty else { return }
                sheetShow(newOne, title: current.name)
            }
            .zIndex(20)
            if let message {
                SwiftlyToast(text: message) { self.message = nil; page?.model.dismissMessage() }
                    .zIndex(21)
            }
                        })
        .animation(Theme.sectionSwitch, value: tab)
        // Nothing inside the page animates in: images, the logo and the colour mood appear in place.
        .arrivesStill()
        .onChange(of: seerrMenu.message) { _, text in
            guard let text else { return }
            message = text
            seerrMenu.message = nil
        }
        // **Seasons in a sheet, not a dropdown in the page**: a list hanging in the scroll
        // area closed on every scroll, and on a short page (a season without episodes) its last entries could
        // not be reached. The sheet scrolls on its own and always shows every season.
        .overlay(alignment: .topTrailing) {
            ZStack {
                SeasonPickerHost(opened: $seasonListOpen,
                                  library: seasonList,
                                  selectedID: selectedSeason?.id,
                                  seerr: seerr?.picker ?? [],
                                  selectLibrary: { season in
                                      withAnimation(Theme.reveal) { page?.model.selectSeason(season.id) }
                                  },
                                  request: { seerr?.open(season: $0) })
                if let seerr { RequestSheet(flow: seerr) }
            }
        }
        #if os(iOS)
        .background(SwipeBack())
        .toolbar(.hidden, for: .navigationBar)
        .playerCover(item: $play, model: model) { wish in
            PlayerScreen(model: model, item: wish.item,
                         plan: wish.plan, startAt: wish.startAt)
        }
        #endif
        #if os(tvOS)
        .tvPlayForward($play)
        #endif
        // The core loads the series, its seasons, the open season's episodes, the next episode with its plan,
        // then cast, extras, similar and watchers, and keeps the page current. Cancelled (page covered) is not a
        // failure; the task restarts on return.
        .task {
            // After the first frame: the page stands first, then the core starts loading.
            await Task.yield()
            await page?.run(app: model)
        }
        .task(id: seerrKey) { if !prewarm { await startSeerr() } }
        // **Refetch after the player**, and only once the end report has gone through; see
        // `AppModel.playbackEnded`. Otherwise progress and "watched" would stay at their pre-playback state.
        .catchUp(at: model.pagesRefresh) { page?.model.refresh() }
        .asksWhenServerSilent(model, silent: page?.model.waitsForServer == true) { page?.model.askAgain() }
        // What the core tells the host to do (play, open a trailer page, hand a title to another device ...).
        .onChange(of: button?.effectSeq) { _, _ in drain() }
        .onChange(of: button?.message) { _, new in if let new { message = new } }
        .onChange(of: button?.toggleError) { _, new in if let new { message = new } }
        // The tiles under the page take their wording from the core, like the home page's.
        .onChange(of: more) { _, new in if let new { rememberLooks(new) } }
        // **The season brought along can arrive late.** `SeasonTarget` refetches the episode because the list
        // entry can carry an old season: when someone finishes a season and adds the next, the tile still shows
        // the old one. That answer only arrives once the page is up; without this the refetch had no effect:
        // "Play S6E1" above, season 5 below.
        .onChange(of: startSeasonID) { _, new in
            guard let new, seasonList.contains(where: { $0.id == new }), new != selectedSeason?.id else { return }
            page?.model.selectSeason(new)
        }
        // What the core cannot know: settings, rights, devices in reach.
        .onChange(of: model.watchersShown) { _, _ in page?.send(options: model) }
        .onChange(of: model.downloads.entries) { _, _ in page?.send(downloads: model) }
        .onChange(of: model.downloadButtonShow) { _, _ in page?.send(options: model) }
        .onChange(of: PlayOutputs.shared.targets.map(\.id)) { _, _ in page?.send(options: model) }
    }

    // MARK: Parts

    private var hero: some View {
        TitleHeroTop(url: headerImage, blur: page?.model.button.imageBlurHash,
                     stand: page?.model.button.tileImages.compactMap { URL(string: $0.address) } ?? []) {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                    #if os(iOS)
                    TitleMark(title: title, logo: logoImage)
                    #else
                    Text(title)
                        .font(Theme.title)
                        .tracking(Theme.lockTitle)
                        .foregroundStyle(Theme.font)
                    #endif
                    // A blank keeps the line's height until the facts arrive, so the name above does not jump up
                    // (the film page does the same).
                    Text(verbatim: (button?.secondaryLine).flatMap { $0.isEmpty ? nil : $0 } ?? " ")
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(1)
                        .accessibilityHidden((button?.secondaryLine ?? "").isEmpty)
                }
                .titleColumn(wide: wide)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.bottom, SwiftlyTokens.Spacing.lg)
        }
    }

    /// All chips at once, in place: skeleton chips of the real size until the core says the row is final
    /// (`proof.phase`), then the real chips in the same frame. No fade, no slide, no animation of any kind.
    private var proofRow: some View {
        let proof = button?.proof
        let settled = proof?.phase == .settled && proof?.visible == true
        let titleChips = proof?.phase != .settled || settled
        return ProofRow(waiting: proof?.phase != .settled,
                        directPlayFlag: settled && (proof?.directPlay ?? false),
                        hint: settled ? proof?.hint : nil,
                        ratingText: titleChips ? proof?.rating : nil,
                        sharing: titleChips ? proof?.ageRating : nil)
            .frame(height: SwiftlyChipTheme.badgeCompactHeight, alignment: .leading)
            .transaction { $0.animation = nil }
    }

    /// **One button.** The core words it ("Weiter mit S2 · F3", "Staffel 1 starten", ...); until it knows, the
    /// button holds its place with a blank label.
    #if os(tvOS)
    @FocusState private var atPlayButton: Bool
    #endif

    private var primaryButton: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            PlayMenu(versions: page?.model.nextVersionList ?? []) {
                launch(page?.model.playNext())
            } pick: { version in
                launch(page?.model.playNext(pick: version.id))
            } label: {
                ZStack {
                    Text(verbatim: " ").hidden()
                    if button?.labelReady == true {
                        PlayCapsuleLabel(text: button?.label ?? "")
                    }
                }
                // The label is put in place when the next episode is known: no fade, no transition.
                .transaction { $0.animation = nil }
                .accessibilityLabel(Text(verbatim: button?.label ?? ""))
            }
            .buttonStyle(.play(progress: button?.progress.map(Double.init)))
            #if os(tvOS)
            .focused($atPlayButton)
            .onChange(of: atPlayButton) { _, now in if now { TVFocusMemory.shared.last = "play" } }
            .onChange(of: TVFocusMemory.shared.returned) { _, _ in
                guard TVFocusMemory.shared.last == "play" else { return }
                Task { @MainActor in
                    for wait in [150, 450] {
                        try? await Task.sleep(for: .milliseconds(wait))
                        if atPlayButton { break }
                        atPlayButton = true
                    }
                }
            }
            #endif
            // The remaining time is not drawn any more (the line inside the button says it); VoiceOver still gets it.
            .accessibilityValue(Text(verbatim: button?.remaining ?? ""))
            // A tap starts the next episode's default version; a long press lists its versions (and only them).
            // **Gray while the next episode is still being found** (the core enables it, and enables it again
            // when the fresh load failed so that a press tries once more) and while a plan is on its way.
            .disabled(prepares || button?.enabled != true)
        }
        #if DEBUG
        .background { openMoreHook }
        #endif
    }

    private var actionRail: some View {
        titleActionRow(
            watchlistShown: watchlistShown, watchlist: button?.watchlist ?? .loading, watched: button?.watched ?? false,
            // "Laden" opens the episode selection; the trailer lives in the More menu.
            downloadShown: model.downloadButtonShow, downloadEntries: nil,
            toggleWatchlist: { page?.model.setWatchlist(button?.watchlist == .off) },
            toggleWatched: { page?.model.setWatched(!(button?.watched ?? false)) },
            download: { selectionOpen = true },
            more: { moreOpen = true })
    }

    @ViewBuilder
    private var description: some View {
        if let text = button?.overview ?? series.description {
            CollapsibleText(text: text)
        } else if seasonCountPending {
            // The fresh series has not answered: the text's three lines keep their place.
            DescriptionSlot()
        }
    }

    @ViewBuilder
    private var episodesList: some View {
        let part = page?.model.episodes
        VStack(alignment: .leading, spacing: 0) {
            // Where the viewer is could not be read: the page keeps what it knew (the seed's button and rows) and says so.
            if page?.model.button.stateFailed == true && page?.model.seasons.disturbed != true {
                DisturbHint(model: model) { page?.model.load() }
            }
            if page?.model.seasons.disturbed == true && seasonList.isEmpty {
                DisturbHint(model: model) { page?.model.load() }
                #if !os(tvOS)
                episodesHere
                #endif
            } else {
                switch part?.status {
                case .disturbed:
                    DisturbHint(model: model) { page?.model.retryEpisodes() }
                    #if !os(tvOS)
                    episodesHere
                    #endif
                case .empty:
                    SwiftlyStatusPage(placement: .inline, text: seasonList.isEmpty ? "Keine Folgen" : "Keine Folgen in dieser Staffel")
                case .ready:
                    #if os(tvOS)
                    // The TV lists the episodes as a focusable strip, not as rows.
                    TVEpisodesRail(model: model, rows: part?.rows ?? [],
                                   item: { page?.episodeItem($0.id) ?? Item(id: $0.id, name: $0.title, type: "Episode") },
                                   play: { launch(page?.model.playEpisode($0)) })
                    #else
                    episodeRows(part?.rows ?? [], more: part?.moreAvailable ?? false)
                    #endif
                default:
                    // The shape of the rows that are coming (shipping showed four), not a blank gap.
                    VStack(spacing: 0) {
                        #if os(tvOS)
                        EpisodesStripPlaceholder()
                        #else
                        ForEach(0 ..< 4, id: \.self) { _ in EpisodesPlaceholder() }
                        #endif
                    }
                }
            }
        }
    }

#if !os(tvOS)
    /// The episodes on this device, under the hint: a downloaded one always plays, also when the server is away.
    private var episodesHere: some View {
        let here = CoreDownloadOrder.sorted(DownloadRules.episodesHere(
            from: model.downloads.entries, series: series.id, season: selectedSeason?.number.map { Int($0) }))
        return VStack(spacing: 0) {
            ForEach(here) { entry in
                Button { episodeStart(entry.asItem, since: entry.resumeFrom) } label: {
                    EpisodesRow(model: model, episode: entry.asItem, still: model.downloads.image(for: entry))
                }
                .buttonStyle(Theme.PressRow())
            }
        }
    }

    private func episodeRow(_ row: EpisodeRow) -> some View {
        let episode = page?.episodeItem(row.id) ?? Item(id: row.id, name: row.title, type: "Episode")
        // **Offline, only the loaded episodes play** (the others said „konnte nicht geladen werden“): the rest
        // recedes like a missing one and has no tap, so nothing opens into an error.
        if model.downloads.noNetwork, model.downloads.entries(for: row.id)?.state != .done {
            return AnyView(EpisodesRow(model: model, episode: episode, ongoing: false, look: RustEpisodeLook(row: row))
                .opacity(0.45)
                .allowsHitTesting(false))
        }
        if row.missing {
            // No swipe, no menu, no tap: the server has no file for it.
            return AnyView(EpisodesRow(model: model, episode: episode, ongoing: false, look: RustEpisodeLook(row: row)))
        }
        return AnyView(SwipeRow(symbol: row.watched ? "arrow.uturn.backward" : "checkmark",
                        label: row.watched ? "Ungesehen" : "Gesehen",
                        action: { page?.model.setEpisodeWatched(row.id, !row.watched) },
                        onTap: { launch(page?.model.playEpisode(row.id)) }) {
            EpisodesRow(model: model, episode: episode, ongoing: false, look: RustEpisodeLook(row: row))
        }
        .tileMenu(episode, model: model, landscape: true))
    }
#endif

#if !os(tvOS)
    private func episodeRows(_ rows: [EpisodeRow], more: Bool) -> some View {
        // A plain stack: a LazyVStack here (nested in the page's VStack) built only the first row on the phone. Each row
        // still decodes only itself (`episodeItem`), once per list change.
        return VStack(spacing: 0) {
            if model.downloads.noNetwork {
                Text("Du bist offline. Abspielen geht nur mit geladenen Folgen.")
                    .growing(13)
                    .foregroundStyle(Theme.fontQuiet)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.bottom, SwiftlyTokens.Spacing.sm)
            }
            // iPad (element-18 `.lok-eps`): the same rows in two columns, 32 apart; the phone keeps one. A plain grid, not a
            // lazy one, for the reason above.
            if wide {
                // Each row carries the page margin on both sides; the grid takes it back so 32 stay visible between them.
                Grid(horizontalSpacing: SwiftlyTokens.Spacing.cardGap - 2 * Theme.margin(wide: wide), verticalSpacing: 0) {
                    ForEach(Array(stride(from: 0, to: rows.count, by: 2)), id: \.self) { i in
                        GridRow(alignment: .top) {
                            episodeRow(rows[i])
                            if i + 1 < rows.count { episodeRow(rows[i + 1]) } else { Color.clear.gridCellUnsizedAxes([.horizontal, .vertical]) }
                        }
                    }
                }
            } else {
                ForEach(rows, id: \.id) { row in episodeRow(row) }
            }
            if more {
                MoreEpisodesLink {
                    withAnimation(Theme.reveal) { page?.model.moreEpisodes() }
                }
            }
        }
        .id(selectedSeason?.id)
        .transition(.opacity)
    }
#endif

    @ViewBuilder
    private var cast: some View {
        let folks = more?.cast ?? []
        if folks.isEmpty && more?.similarLoads != false {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: SwiftlyPending.personTile, maximum: SwiftlyPending.personTileMax), spacing: SwiftlyTokens.Spacing.rowPadV)],
                      spacing: Theme.gridRowGap) {
                ForEach(0 ..< 4, id: \.self) { _ in
                    VStack(spacing: SwiftlyTokens.Spacing.sm) {
                        SwiftlySkeleton(corner: SwiftlyPending.skeletonPerson / 2)
                            .frame(width: SwiftlyPending.skeletonPerson, height: SwiftlyPending.skeletonPerson)
                        SwiftlySkeleton(corner: SwiftlyPending.skeletonTextCorner)
                            .frame(width: SwiftlyPending.skeletonPersonName, height: SwiftlyPartsTheme.skeletonTitleBar)
                    }
                    .frame(width: SwiftlyPending.personTile)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, SwiftlyTokens.Spacing.page)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Lädt")
        } else if folks.isEmpty {
            SwiftlyStatusPage(placement: .inline, text: "Keine Besetzung hinterlegt.")
        } else {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: SwiftlyPending.personTile, maximum: SwiftlyPending.personTileMax), spacing: SwiftlyTokens.Spacing.rowPadV)],
                      spacing: Theme.gridRowGap) {
                ForEach(folks, id: \.rowKey) { person in
                    NavigationLink(value: PersonRoute(person: Person(core: person), origin: current.name)) {
                        SwiftlyTile(person: person.image.flatMap { URL(string: $0.address) },
                                 name: person.name, role: person.role)
                    }
                    .buttonStyle(Theme.PressButton())
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, SwiftlyTokens.Spacing.page)
        }
    }

    private var extrasSection: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            LazyHStack(spacing: SwiftlyTokens.Spacing.md) {
                ForEach(more?.extras ?? [], id: \.rowKey) { extra in
                    ExtraEntry(model: model, extra: Item(rust: extra), look: RustTileLook(extra), prepares: $prepares,
                              missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") }) {
                        play = $0
                    }
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
        .padding(.top, SwiftlyTokens.Spacing.page)
    }

    @ViewBuilder
    private var similarSection: some View {
        let similar = more?.similar ?? []
        let missing = (seerr?.similar ?? []).missing(besides: page?.model.tmdbId())
        if similar.isEmpty && missing.isEmpty && more?.similarFailed == true {
            DisturbHint(model: model) { page?.model.askAgain() }
        } else if similar.isEmpty && missing.isEmpty && more?.similarLoads != false {
            GridPlaceholder(columns: Theme.columns(usableNow: gridWidth - 2 * Theme.margin(wide: wide),
                                                    wide: wide),
                              rails: 1)
                .padding(.horizontal, Theme.margin(wide: wide))
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { gridWidth = $0 }
                .padding(.top, SwiftlyTokens.Spacing.page)
        } else if similar.isEmpty && missing.isEmpty {
            SwiftlyStatusPage(placement: .inline, text: "Nichts Ähnliches gefunden.")
        } else {
            let usableNow = gridWidth - 2 * Theme.margin(wide: wide)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Theme.tileSpacing),
                                     count: Theme.columns(usableNow: usableNow, wide: wide)),
                      alignment: .leading, spacing: Theme.gridRowGap) {
                ForEach(similar, id: \.rowKey) { tile in
                    TitleLink(Item(rust: tile)) {
                        SwiftlyTile(model: model, item: Item(rust: tile), width: nil, coreLook: RustTileLook(tile))
                    }
                    .buttonStyle(Theme.PressButton())
                    .swiftlyZoomSource(id: tile.id)
                }
                // **Own titles first, then the ones Seerr could fetch**: dimmed poster, calm capsule.
                ForEach(missing) { card in
                    SeerrTitleLink(card) { SwiftlyTile(card: card) }
                        .buttonStyle(Theme.PressButton())
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { gridWidth = $0 }
            .padding(.top, SwiftlyTokens.Spacing.page)
        }
    }

    // MARK: Downloads

    /// The seasons as the episode selection takes them.
    private var seasonItems: [Item] {
        seasonList.map { page?.item($0.id) ?? Item(id: $0.id, name: $0.name, type: "Season") }
    }

    /// The open season's episodes as `Item`s, in the list's order.
    private var openEpisodes: [Item] {
        let items = page?.episodeItems() ?? [:]
        return (page?.model.episodes.rows ?? []).compactMap { items[$0.id] }
    }

    private func entries(_ episode: Item) -> DownloadItem? {
        guard let account = model.session?.storageAccount else { return nil }
        let source = episode.mediaSources?.first
        return DownloadItem(
            id: episode.id, account: account, art: .episode, title: episode.name,
            series: current.name, seriesIdentifier: current.id,
            season: episode.parentIndexNumber ?? selectedSeason?.number.map(Int.init),
            episode: episode.indexNumber,
            runtimeTicks: episode.runTimeTicks, container: source?.container,
            source: source?.id, bytes: source?.size ?? 0,
            watchState: episode.userData, videoCodec: source?.videoCodec)
    }

    private var loadImages: [String: URL] {
        var card: [String: URL] = [:]
        if let poster = model.imageURL(for: current, maxHeight: 600, portrait: true) {
            card[current.id] = poster
        }
        let points = max(pagesWidth, Theme.heroHeightValue * 16 / 9)
        if let header = model.headerImageURL(for: current, width: Int((points * pixelMetric).rounded(.up))) {
            card[DownloadManager.headerKey(current.id)] = header
        }
        for p in loadItem {
            if let f = openEpisodes.first(where: { $0.id == p.id }),
               let image = model.imageURL(for: f, maxHeight: 220) {
                card[p.id] = image
            }
        }
        return card
    }

    /// The selection closes first, then the load sheet slides in.
    private func sheetShow(_ newOne: [DownloadItem], title: String) {
        loadItem = newOne
        loadTitle = title
        Task { @MainActor in
            if selectionOpen { try? await Task.sleep(for: .milliseconds(260)) }
            loadSheet = true
        }
    }

    // MARK: What the core asks of the host

    /// The tiles under the page: the core's own pictures and wording, found by id.
    private func rememberLooks(_ part: MorePart) {
        var looks: [String: RustTileLook] = [:]
        for tile in part.similar + part.extras { looks[tile.id] = RustTileLook(tile) }
        model.rustLooks.merge(looks) { _, new in new }
    }

    private func drain() {
        guard let page else { return }
        for effect in page.model.takeEffects() {
            switch effect {
            case .play(let action):
                launch(action)
            case .playTrailer(let id):
                Theme.jerk(.medium)
                PlayRequest.start(Item(id: id, name: current.name), freshValue: true, model: model, prepares: $prepares,
                                  missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                                  play: { play = $0 })
            case .openWeb(let address):
                #if os(iOS)
                if let url = URL(string: address) { Task { await UIApplication.shared.open(url) } }
                #endif
            case .menu(let kind):
                hostMenu(kind)
            case .stateChanged:
                SeriesCache.shared.forget(current.id)
                model.noteWatchStateChanged()
            case .watchlistChanged:
                model.noteWatchlistChanged()
            }
        }
    }

    /// The menu entries only the platform can carry out.
    private func hostMenu(_ kind: MenuKind) {
        let state = page?.next ?? current
        switch kind {
        case .playOn(let id, _):
            guard let target = PlayOutputs.shared.targets.compactMap(PlayOutput.init(session:)).first(where: { $0.deviceID == id })
            else { return }
            Task { await PlayOutputs.shared.play(state, to: target, model: model) }
        case .together:
            SharedModel.shared.createFor = state
        case .shuffle:
            Task {
                guard let first = await model.shuffleStart(current) else {
                    message = AppModel.episodeNotLoaded
                    return
                }
                episodeStart(first, since: 0)
            }
        default:
            break
        }
    }

    /// What a press on Play (or a menu entry that plays) does, as the core decides it.
    ///
    /// `since` overrides the core's start second.
    private func launch(_ action: PlayAction?, since: Double? = nil) {
        guard let page, let action else { return }
        Theme.jerk(.medium)
        switch action {
        case .wait:
            return
        case .resolve(let id, let at):
            // The list entry has no `MediaSources`: the plan is asked for the episode itself, and its default version starts.
            guard !prepares, let episode = page.item(id) else { return }
            PlayRequest.start(episode, since: since ?? at,
                              model: model, prepares: $prepares,
                              missing: { message = AppModel.episodeNotLoaded }) { play = $0 }
        case .start(let id, let at, let source):
            guard let episode = page.item(id) else {
                message = AppModel.episodeNotLoaded
                return
            }
            let start = since ?? at
            let downloaded = model.downloads.file(for: id) != nil
            // The plan the page already holds (the next episode's), unless a version was picked or a copy on
            // the device decides.
            if source == nil, !downloaded, let plan = page.plan(app: model, for: id) {
                play = PlayRequest(item: episode, plan: plan, startAt: start)
                return
            }
            PlayRequest.start(episode, since: start, sourceID: source, model: model, prepares: $prepares,
                              missing: { message = AppModel.episodeNotLoaded }) { play = $0 }
        }
    }

    private func episodeStart(_ episode: Item, since: Double) {
        PlayRequest.start(episode, since: since,
                          model: model, prepares: $prepares,
                          missing: { message = AppModel.episodeNotLoaded }) { play = $0 }
    }

    private var sheetTitle: String {
        guard let state = page?.next, let st = state.parentIndexNumber, let fo = state.indexNumber else {
            return title
        }
        let episode = String(localized: "S\(st) · F\(fo)")
        // A series opened from a bare link has no name yet: no leading separator then.
        return title.isEmpty ? episode : "\(title) · " + episode
    }

    /// The long-press menu of the "Mehr" sheet: the core names the entries, the host runs what only it can.
    private var moreActions: [TitleAction] {
        guard let page else { return [] }
        // The core lists the trailer only when the download field is on; the row has no trailer field any more.
        let trailer = model.downloadButtonShow ? [] : [TitleAction(symbol: "film", text: "Trailer") { page.model.trailer() }]
        return trailer + page.model.moreMenu().map { entry in
            TitleAction(symbol: Self.symbol(of: entry.kind), wording: entry.text) {
                page.model.menu(entry.kind)
            }
        } + seerrMenu.actions(model: model, item: current)
    }

    private static func symbol(of kind: MenuKind) -> String {
        switch kind {
        case .trailer: "film"
        case .playOn: "tv"
        case .playEpisodeFromStart: "gobackward"
        case .together: "person.2"
        case .nextEpisode: "forward.end.alt"
        case .shuffle: "shuffle"
        case .markSeasonWatched: "checkmark.circle"
        case .refreshMetadata: "arrow.clockwise"
        default: "ellipsis"
        }
    }
}

#if !os(tvOS) // the TV lists episodes as a strip (`TVEpisodesRail`)
/// Placeholder of a `EpisodesRow`: **the same layout**, `EpisodesRowsLayout`, only
/// with loading fields instead of image and text. It used to be a separate
/// rebuild (first 132 × 74 with 10 padding, then with fixed-width bars and its
/// own offset); the rows were taller or different from the real ones, and the
/// list jumped when the episodes arrived.
struct EpisodesPlaceholder: View {
    var body: some View {
        EpisodesRowsLayout(title: Text(verbatim: "10. Folgentitel"),
                           secondaryLine: Text(verbatim: "45 min"),
                           placeholder: true) {
            SwiftlySkeleton().frame(width: Theme.episodeWidth, height: Theme.episodeHeight)
        }
        .accessibilityHidden(true)
    }
}

/// An episode in the list: thumbnail, number, runtime, progress.
// lint-components: allow episode row (thumbnail, number, progress) shared by iOS/macOS/tvOS; no episode mode in the package yet
struct EpisodesRow: View {
    @Environment(\.wide) private var wide
    let model: AppModel
    let episode: Item
    /// The episode that is currently playing; in the player, the one being watched.
    ///
    /// **A larger image, not a surface.** It last carried a white 8 % surface, and in
    /// the player that ran across the **full width**: a continuous strip to both
    /// edges. On iPhone it passes under the Dynamic Island and makes it visible, in a
    /// layer where it is normally not noticed.
    ///
    /// Now the thumbnail grows to the right while staying flush on the left with the
    /// others. That says the same without pulling a surface to the edge, and says it
    /// on the object itself.
    var ongoing = false
    /// The core's wording (`AppModel.coreServes`); `nil` shows the Swift one.
    var look: RustEpisodeLook?
    /// The picture saved with a download, for a row without the server's.
    var still: URL?

    private var watched: Bool { look?.watched ?? episode.userData?.played ?? false }
    private var loaded: DownloadItem? { model.downloads.entries(for: episode.id) }

    var body: some View {
        // **The right column belongs to the download, and to it alone.**
        //
        // The checkmark for "watched" used to be here. A second round symbol next to it
        // would be the same search picture we already had with two checkmarks: two
        // shapes side by side meaning different things. The checkmark moved onto the
        // thumbnail, where the progress bar already is, the answer to "how far am I",
        // and the checkmark is its end.
        //
        // Netflix does the same: only the arrow on the right, the watch state on the
        // image. Prime Video puts both in one column, which is exactly where it becomes
        // ambiguous.
        // **No surface.** The episode the big button points at carried a white 8 %
        // surface; on the device it looked like a selection nobody made. What `ongoing`
        // does today is at the field: the image grows.
        EpisodesRowsLayout(title: Text(verbatim: look?.title ?? "\(episode.indexNumber.map { "\($0). " } ?? "")\(episode.name)"),
                           secondaryLine: secondaryText,
                           // **Watched recedes, it does not vanish.** The dimmed title is the third signal
                           // besides the darkened image and the checkmark on it.
                           titleColor: watched ? Theme.fontQuiet : Theme.font,
                           overview: look?.overview) {
            preview
        }
        .contentShape(Rectangle())
        // **A placeholder the server knows without a file** (the missing-episodes switch) recedes like a watched one,
        // further: the whole row is dimmed and the page does not make it playable (`episodeRows`).
        .opacity(look?.missing == true ? 0.55 : 1)
        .animation(SwiftlyMotion.select, value: look?.missing == true)
        // **One announcement per episode.** VoiceOver used to read the fragments
        // separately, plus "checkmark" for the watched mark on the image, and whether the
        // episode is downloaded did not appear at all.
        .accessibilityElement(children: .ignore)
        // The stand-in item of a row without its JSON has no index: the core's own title ("3. Name") then
        // carries the number, so "Folge n" is never dropped.
        .accessibilityLabel(Text(verbatim: [
            look?.title ?? [
                episode.indexNumber.map { String(localized: "Folge \($0)") }, episode.name,
            ].compactMap { $0 }.joined(separator: ", "),
            secondaryLine.isEmpty ? nil : secondaryLine,
            // The star and the description are visible, so VoiceOver reads them too (the row ignores its children).
            look?.rating.map { String(localized: "Bewertung \($0)") },
            look?.overview,
        ].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityValue(Text(verbatim: [
            look?.missing == true ? String(localized: "Nicht auf dem Server") : episode.tileState,
            loaded?.state == .done ? String(localized: "geladen") : "",
        ].filter { !$0.isEmpty }.joined(separator: ", ")))
    }

    /// The thumbnail carries the watch state: started as a bar, watched as a
    /// checkmark on a darkened background. The same badge as at top right on a poster
    /// tile; no new symbol, just one more place.
    /// 134 instead of 152, same aspect ratio: large enough to see without
    /// comparison, small enough that the row does not fall out of the list.
    private var imageWidthValue: CGFloat { ongoing ? Theme.episodeWidthOngoing : Theme.episodeWidth }

    private var preview: some View {
        // Split into named values: with the BlurHash argument the single expression no longer type-checks in time.
        let width: CGFloat = imageWidthValue
        let height: CGFloat = width * Theme.episodeHeight / Theme.episodeWidth
        let address: URL? = look?.image ?? still ?? model.imageURL(for: episode, maxHeight: 280)
        let own: Double? = look?.progress ?? episode.userData?.playedPercentage.map { $0 / 100 }
        // A full bar **and** a checkmark would be the same information twice.
        let share: Double? = watched ? nil : own
        return Picture(url: address, width: width, height: height, corner: Theme.cornerTile,
                       progress: share, blur: look?.blur)
            .watchedCheckmark(watched)
            // **Downloaded: a small round arrow in the picture's corner**, so the list
            // shows which episodes are on the device. The same row serves the series page and the page opened from Downloads.
            .overlay(alignment: .bottomTrailing) {
                if loaded?.state == .done {
                    Image(icon: "arrow.down.circle.fill", size: 16)
                        .foregroundStyle(.white)
                        .shadow(color: .black.opacity(0.5), radius: 2)
                        // lint-components: allow lint debt after beta 3, replace with token/component (Design-Arbeit NACH-REDESIGN.md)
                        .padding(6)
                        .accessibilityHidden(true)
                }
            }
    }


    /// The detail line, with the community rating behind it where the core sent one.
    private var secondaryText: Text {
        let line = Text(secondaryLine).monospacedDigit()
        guard let rating = look?.rating else { return line }
        let star = Text(Image(icon: "star.fill", size: 10))
        return secondaryLine.isEmpty
            ? star + Text(verbatim: " \(rating)").monospacedDigit()
            : line + Text(verbatim: "  ") + star + Text(verbatim: " \(rating)").monospacedDigit()
    }

    private var secondaryLine: String {
        if let look { return look.secondaryLine }
        // `runtimeSeconds` is 0, not nil, for an episode without a value; the rule in
        // the package catches both. This exact check was once missing on TV, and the
        // series showed "0 min.".
        guard let minutes = DisplayRules.runtimeMinutes(seconds: episode.runtimeSeconds) else { return "" }
        // Runtime only: the file size is in the load selection, and on the episode it is
        // a number without a question behind it.
        return episode.remainingTimeText ?? String(localized: "\(minutes) Min.")
    }
}

/// Episode list in sections: each row carries its own swipe area and an image
/// fetch; 500 of them at once would be sluggish and expensive.
enum EpisodesSection {
    static let step = 40
}

/// "Show more episodes" at the end of a section.
struct MoreEpisodesLink: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text("Weitere Folgen anzeigen")
                .growing(SwiftlyTokens.TypeScale.bodyDefault.size, .semibold)
                .foregroundStyle(Theme.accent)
                .frame(maxWidth: .infinity, minHeight: 56)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
    }
}

/// Episode list of a season, for the route via the library.
struct SeasonView: View {
    let model: AppModel
    let series: Item
    let season: Item

    @State private var episodes: [Item] = []
    @State private var episodesCount = EpisodesSection.step
    @State private var loads = true
    @State private var disrupted = false
    @State private var play: PlayRequest?
    /// Guard against a second tap while the plan is still being fetched.
    /// It was missing here: the series page had it, the season view did not.
    @State private var prepares = false
    @State private var message: String?

    @Environment(\.wide) private var wide
    @Environment(\.dismiss) private var back

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            VStack(spacing: 0) {
            // **Our header, not Apple's bar.**
            //
            // This page was the only one of twenty-three that showed Apple's system bar,
            // with its back arrow, its scale and its material. Every other subpage hides it
            // and carries `SubpageHeader` or `DetailHeader`. It was only noticed when
            // comparing all pages side by side; individually this never looks wrong.
            ScrollView {
                VStack(spacing: 0) {
                    // `loads` was unused here: during the fetch, with an empty season and with a
                    // silent server the page was the same blank surface.
                    if disrupted {
                        DisturbHint(model: model) { Task { await episodesLoad() } }
                    } else if loads {
                        VStack(spacing: 0) {
                            ForEach(0 ..< 4, id: \.self) { _ in
                                EpisodesPlaceholder()
                            }
                        }
                    } else if episodes.isEmpty {
                        Text("Keine Folgen in dieser Staffel")
                            .growing(SwiftlyTokens.TypeScale.bodyDefault.size)
                            .foregroundStyle(Theme.fontVeryQuiet)
                            .frame(maxWidth: .infinity, alignment: .center)
                            .padding(.top, (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg))
                    }
                    ForEach(episodes.prefix(episodesCount)) { episode in
                        let watched = (episode.userData?.played ?? false)
                        SwipeRow(symbol: watched ? "arrow.uturn.backward" : "checkmark",
                                   label: watched ? "Ungesehen" : "Gesehen",
                                   action: { watchedToggle(episode) },
                                   onTap: { launch(episode) }) {
                            EpisodesRow(model: model, episode: episode)
                        }
                        // The same tile menu as on the series page.
                        .tileMenu(episode, model: model, landscape: true)
                        // No divider: the still image already separates. The same hand-built line as on
                        // the series page stood here; both are gone.
                    }
                    if episodes.count > episodesCount {
                        MoreEpisodesLink {
                            withAnimation(Theme.reveal) {
                                episodesCount += EpisodesSection.step
                            }
                        }
                    }
                }
            }
            .scrollIndicators(.hidden)
            // The header is an inset of the scroll area with the same fade as the settings pages: the episodes run
            // underneath instead of being cut at a hard edge below it.
            .fadingUnderSubpageHeader(title: season.name) { back() }
            }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        #if os(iOS)
        .playerCover(item: $play, model: model) { wish in
            PlayerScreen(model: model, item: wish.item,
                         plan: wish.plan, startAt: wish.startAt)
        }
        #endif
        #if os(tvOS)
        .tvPlayForward($play)
        #endif
        .overlay {
            if let message { SwiftlyToast(text: message) { self.message = nil } }
        }
        .task { await episodesLoad() }
        .catchUp(at: model.pagesRefresh) { Task { await episodesLoad() } }
    }

    private func episodesLoad() async {
        loads = true
        let fetched = await model.episodes(series: series.id, season: season.id)
        loads = false
        disrupted = fetched == nil
        if let fetched { episodes = fetched }
    }

    private func launch(_ episode: Item) {
        guard !prepares else { return }
        // On press, not after the fetch: a haptic tick half a second later feels
        // unrelated.
        Theme.jerk(.medium)
        // **An episode with several versions starts the default one, like a movie.**
        PlayRequest.start(episode, model: model, prepares: $prepares) { play = $0 }
    }
}

extension SeasonView {
    /// Toggle the watched state and refresh the list immediately so the checkmark
    /// does not appear only on the next load.
    func watchedToggle(_ episode: Item) {
        let new = !(episode.userData?.played ?? false)
        Task {
            guard await model.setWatched(episode, an: new) == nil else { return }
            // If the refetch fails, the list stays; the checkmark is set, which is the
            // answer that matters here.
            if let freshValue = await model.episodes(series: series.id, season: season.id) {
                episodes = freshValue
            }
        }
    }
}

#endif