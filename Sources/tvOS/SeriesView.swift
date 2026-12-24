import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// The series page: the same header as a movie, then the episodes, cast and
/// similar titles, each as its own `Section` row (no tabs).
/// Episodes are a horizontal strip of the same landscape tiles as "Continue
/// Watching".

struct SeriesView: View {
    let model: AppModel
    let series: Item
    var startSeasonID: String?
    var startEpisodeValue: Item?

    /// The page's data owner, the core's `SeriesVm` (`SeriesCore`); `nil` when there is no account. Made once per page
    /// identity on the first read (`PageCore`), never in `init`: a re-init would build a new Rust view model each time.
    /// The season hint of the tile the user came through (id first, then number: the server does not
    /// always send `SeasonId`); the core picks the season like the old selection rule did.
    @State private var cores = PageCore<SeriesCore>()
    private var page: SeriesCore? {
        cores {
            SeriesCore(
                app: model, item: series, startSeasonID: startSeasonID ?? startEpisodeValue?.seasonId,
                startSeasonNumber: startEpisodeValue?.parentIndexNumber)
        }
    }

    @MainActor init(model: AppModel, series: Item,
                    startSeasonID: String? = nil, startEpisodeValue: Item? = nil) {
        self.model = model
        self.series = series
        self.startSeasonID = startSeasonID
        self.startEpisodeValue = startEpisodeValue
        // An episode tile's hero shows the episode, not the series: that header is not the one drawn here.
        _entersWhole = State(initialValue: !PageEntry.fromHomeRoot || startSeasonID != nil || startEpisodeValue != nil)
    }

    /// See `PageEntry`.
    @State private var revealed = false
    @State private var entersWhole: Bool
    @State private var message: String?
    @Environment(\.playRequest) private var play
    @State private var prepares = false
    @State private var moreOpen = false
    @State private var seasonSelectionOpen = false
    @FocusState private var atEpisode: String?
    @FocusState private var atPrimaryButton: Bool
    @FocusState private var atMoreButton: Bool
    @FocusState private var atSeasonPill: Bool
    private enum FocusTarget: Equatable { case primaryButton, moreButton, episode(String) }
    @State private var lastFocus: FocusTarget = .primaryButton

    private var current: Item { page?.item ?? series }
    private var button: SeriesButtonPart? { page?.model.button }
    private var seasonList: [SeasonRow] { page?.model.seasons.seasons ?? [] }
    private var selectedSeason: SeasonRow? {
        let id = page?.model.seasons.selected
        return seasonList.first { $0.id == id }
    }
    private var more: MorePart? { page?.model.more }
    private var actors: [Person] { (more?.cast ?? []).map(Person.init(core:)) }
    private var similar: [Item] { model.standIns(more?.similar ?? []) }
    private var extras: [Item] { model.standIns(more?.extras ?? []) }
    /// The BlurHash of each still, from the core's rows.
    private var episodeBlurs: [String: String] {
        Dictionary(uniqueKeysWithValues: (page?.model.episodes.rows ?? []).compactMap { row in
            row.imageBlurHash.map { (row.id, $0) }
        })
    }
    /// The core's episode titles ("2. Folge 2"), the iPad's words.
    private var episodeTitles: [String: String] {
        Dictionary(uniqueKeysWithValues: (page?.model.episodes.rows ?? []).map { ($0.id, "\($0.number.map { "\($0). " } ?? "")\($0.title)") })
    }
    /// The core's second line under an episode, as the iPad's row: remaining time, else runtime.
    private var episodeSublines: [String: String] {
        Dictionary(uniqueKeysWithValues: (page?.model.episodes.rows ?? []).compactMap { row in
            (row.remaining ?? row.runtime).map { (row.id, $0) }
        })
    }
    /// The episodes the server lists without a file (the missing-episodes switch).
    private var missingEpisodes: Set<String> {
        Set((page?.model.episodes.rows ?? []).filter(\.missing).map(\.id))
    }
    private var episodes: [Item] {
        let items = page?.episodeItems() ?? [:]
        return (page?.model.episodes.rows ?? []).map {
            items[$0.id] ?? Item(id: $0.id, name: $0.title, type: "Episode")
        }
    }

    var body: some View {
        layout
            .defaultFocus($atPrimaryButton, true, priority: .userInitiated)
            .onChange(of: moreOpen) { _, opened in if !opened { atMoreButton = true } }
            .onChange(of: seasonSelectionOpen) { _, opened in if !opened { atSeasonPill = true } }
            .onChange(of: atPrimaryButton) { _, an in if an { lastFocus = .primaryButton } }
            .onChange(of: atMoreButton) { _, an in if an { lastFocus = .moreButton } }
            .onChange(of: atEpisode) { _, now in if let now { lastFocus = .episode(now) } }
            .onChange(of: play.wrappedValue == nil) { before, closed in
                guard closed, before == false else { return }
                focusBack()
            }
            .onChange(of: SharedModel.shared.createFor == nil) { before, toward in
                guard toward, before == false, play.wrappedValue == nil else { return }
                focusBack()
            }
            .modifier(CoreLifecycle(run: {
                atPrimaryButton = true
                await page?.run(app: model)
            }))
            .task(id: current.id) { hasTrailer = !(await model.trailerCandidates(for: current, canOpenWeb: false)).isEmpty }
            .onChange(of: model.pagesRefresh) { _, _ in page?.model.refresh() }
            .asksWhenServerSilent(model, silent: page?.model.waitsForServer == true) { page?.model.askAgain() }
            .onChange(of: button?.effectSeq) { _, _ in drain() }
            .onChange(of: button?.message) { _, new in if let new { message = new } }
            .onChange(of: button?.toggleError) { _, new in if let new { message = new } }
            .onChange(of: model.watchersShown) { _, _ in page?.send(options: model) }
            .onChange(of: model.downloads.entries) { _, _ in page?.send(downloads: model) }
            .onChange(of: PlayOutputs.shared.targets.map(\.id)) { _, _ in page?.send(options: model) }
    }

    private var layout: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                header
                    .entersWhole(entersWhole, revealed: revealed)

                // One entrance for everything below the header; the rows inside do not stagger.
                VStack(alignment: .leading, spacing: 0) {
                    VStack(alignment: .leading, spacing: 0) {
                    // The season title sits nearer its episodes than the text above it, and
                    // the episodes win the room for their captions inside the bottom safe area.
                    railsSection(tuck: Theme.seasonTitleTuck) {
                        // The title IS the season button, "Staffel 1 ⌄", as on every other device.
                        // The core's rule (`SeasonsPart.chevron`) decides the chevron; without it the plain heading stays.
                        if page?.model.seasons.chevron ?? false {
                            AppParts.seasonTitle(name: (selectedSeason ?? seasonList.first)?.shownName ?? String(localized: "Staffel 1"),
                                                 opened: $seasonSelectionOpen)
                                .focused($atSeasonPill)
                                .panelTrigger("staffel")
                        } else {
                            RailTitle(name: (selectedSeason ?? seasonList.first)?.shownName ?? String(localized: "Folgen"))
                        }
                    } content: {
                        episodesStrip
                    }
                    }
                    // Season title and its episodes are one region: Up from any episode visits "Staffel ▾".
                    .focusSection()
                    // The next section's title would stand cut at the screen's bottom edge under the held page; this
                    // pushes it just out of view (it shows whole once the page scrolls to it).
                    .padding(.bottom, Theme.seasonRowRunOut)

                    if !actors.isEmpty {
                        railsSection {
                            RailTitle(text: "Besetzung")
                        } content: {
                            CastStrip(model: model, folks: actors, origin: current.name)
                        }
                    }
                    if more?.similarFailed == true, similar.isEmpty {
                        railsSection {
                            RailTitle(text: "Ähnliches")
                        } content: {
                            // As high as its words and its button need, never cut at the row's height; below it the room a tile row
                            // leaves, so the button ends inside the safe area (F-449).
                            DisturbState(model: model, retry: { page?.model.askAgain() })
                                .fixedSize(horizontal: false, vertical: true)
                                .frame(minHeight: Theme.posterHeight, alignment: .top)
                                .padding(.bottom, Theme.railsPadding)
                                .focusSection()
                        }
                    } else if !similar.isEmpty {
                        railsSection {
                            RailTitle(text: "Ähnliches")
                        } content: {
                            TitleStrip(model: model, items: similar,
                                       looks: Dictionary((more?.similar ?? []).map { ($0.id, RustTileLook($0)) },
                                                         uniquingKeysWith: { a, _ in a }))
                        }
                    }
                    if !extras.isEmpty {
                        railsSection {
                            RailTitle(text: "Extras")
                        } content: {
                            // The core's pictures first, as on the movie page and the iPad.
                            TitleStrip(model: model, items: extras, start: { extra in
                                PlayRequest.start(extra, since: 0, model: model, prepares: $prepares,
                                                  missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                                                  play: { play.wrappedValue = $0 })
                            }, looks: Dictionary((more?.extras ?? []).map { ($0.id, RustTileLook($0)) },
                                                 uniquingKeysWith: { a, _ in a }))
                        }
                    }
                    // After the tabs' content, as on the iPad.
                    WatchersStrip(model: model, item: series,
                                  fromCore: (more?.watchers ?? []).map(Watcher.init(core:)))
                }
                .entersAfterHeader(revealed: revealed, rises: !entersWhole)
            }
            .padding(.bottom, Theme.completionPadding)
        }
        // **Up into the button row shows the whole header again**. tvOS only scrolls far enough to show the focused button; the title
        // above it has nothing to focus, so it stayed cut off until a detour down and up again.
        .onChange(of: atPrimaryButton || atMoreButton) { _, inHeader in
            guard inHeader else { return }
            withAnimation(Theme.motion(SwiftlyMotion.standard)) { pagePosition.scrollTo(edge: .top) }
        }
        // Everything else is the system's own focus scroll: a
        // locked page with our own jumps felt static. The episodes stay put because their captions end inside the safe
        // area, not because the page is held.
        .scrollPosition($pagePosition)
        .scrollTargetBehavior(HoldsHeader(hold: 220))
        .scrollIndicators(.hidden)
        // Nothing inside the page animates in on its own: pictures, stills and rows appear in place.
        .arrivesStill()
        .ignoresSafeArea()
        .imageReason(url: model.landscapeImageURL(for: current, width: 1600)
                        ?? model.headerImageURL(for: current), title: .series)
        // Not `entersWhole` on the whole page (see `DetailView`): the black window showed through at opacity 0. The header fades (above).
        .revealsWhenReady($revealed, ready: more != nil && !episodes.isEmpty)
        .disabled(moreOpen || seasonSelectionOpen || devicesOpen)
        .panel(under: seasonSelectionOpen ? "staffel" : nil) {
            // A choice, like the iPad's "Staffel wählen": the check stands before the chosen row only.
            let chosen = seasonList.firstIndex { $0.id == selectedSeason?.id } ?? 0
            ActionPanel(actions: seasonActions, opened: $seasonSelectionOpen, selected: chosen, start: chosen)
                .transition(.opacity)
        }
        .panel(under: moreOpen ? "mehr" : nil) {
            ActionPanel(actions: moreActions, opened: $moreOpen)
                .transition(.opacity)
        }
        .panel(under: devicesOpen ? "mehr" : nil) {
            ActionPanel(actions: deviceActions, opened: $devicesOpen)
                .transition(.opacity)
        }
        .onChange(of: devicesOpen) { _, opened in if !opened { atMoreButton = true } }
        .animation(Theme.motion(SwiftlyMotion.menu), value: devicesOpen)
        .animation(Theme.motion(SwiftlyMotion.menu), value: moreOpen)
        .animation(Theme.motion(SwiftlyMotion.menu), value: seasonSelectionOpen)
        .overlay(alignment: .top) {
            if let message {
                SwiftlyToast(text: message) { self.message = nil; page?.model.dismissMessage() }
                    .padding(.top, Theme.edgeTop)
            }
        }
    }

    @State private var pagePosition = ScrollPosition(edge: .top)

    private struct CoreLifecycle: ViewModifier {
        let run: () async -> Void
        func body(content: Content) -> some View { content.task { await run() } }
    }

    // MARK: Header

    /// **One button, the core words it** ("Weiter mit S2 · F3", "Staffel 1 starten", ...); until it knows, the
    /// button holds its place with a blank label.
    private var header: some View {
        let remembered = button?.favorite ?? false
        return DetailHeader(model: model, item: current, plan: page?.next.flatMap { page?.plan(app: model, for: $0.id) },
                            proof: button?.proof,
                            // The season row sits 40 higher than the movie page's first rail: held at its top, the page
                            // must show the focused episode with its two caption lines inside the bottom safe area
                            // (1020).
                            heroTrim: Theme.seriesRailLift,
                            blur: button?.imageBlurHash,
                            stand: button?.tileImages.compactMap { URL(string: $0.address) } ?? [],
                            proofWaiting: button?.proof.phase != .settled,
                            facts: button?.secondaryLine,
                            descriptionCut: $descriptionCut, descriptionOpen: $descriptionOpen) {
            // The iPad's block with the same parts at the TV size: play button over Merken, Gesehen, Mehr.
            TVActionBlock {
                Button { launch(page?.model.playNext()) } label: {
                    // The button hugs its real words, so glyph and text sit centred as on the film page.
                    // Until the core knows the words, a hidden label of the usual width holds the size (nothing on top,
                    // so no offset); then the real words alone, centred. No tabular digits: they put
                    // air around the "1" and the dot sat off-centre (N5).
                    Group {
                        if button?.labelReady == true {
                            Text(button?.label ?? "")
                        } else {
                            Text(verbatim: "Abspielen S1 · F1").hidden().accessibilityHidden(true)
                        }
                    }
                    .transaction { $0.animation = nil }
                }
                .buttonStyle(.play(stretches: false, progress: button?.progress.map(Double.init)))
                .disabled(prepares || button?.enabled != true)
                .focused($atPrimaryButton)
                // Long press (select held): the next episode's versions, nothing else; a press starts the default.
                .versionMenu(page?.model.versionsNext() ?? []) { version in
                    launch(page?.model.playNext(pick: version.id))
                }
            } row: {
                HStack(spacing: TVActionBlock<EmptyView, EmptyView>.gap) {
                    if model.watchlistShown {
                        SwiftlyButton("Merkliste", glyph: Image(icon: remembered ? "bookmark.fill" : "bookmark"), selected: remembered,
                                      style: .icon(on: remembered, size: .large)) { page?.model.setWatchlist(!remembered) }
                    }
                    let watched = button?.watched ?? false
                    SwiftlyButton("Gesehen", glyph: Image(icon: watched ? "checkmark.circle.fill" : "checkmark.circle"),
                                  selected: watched, style: .icon(on: watched, size: .large)) {
                        page?.model.setWatched(!watched)
                    }
                    SwiftlyButton("Mehr", glyph: Image(icon: "ellipsis"),
                                  style: .icon(open: moreOpen, size: .large)) { moreOpen.toggle() }
                        .focused($atMoreButton)
                        .panelTrigger("mehr")
                }
            }
        }
    }


    /// Whether the next episode is already started: only then "Von vorn" is a button of its own.
    private var begun: Bool {
        (page?.next?.userData?.playbackPositionTicks ?? 0) > 0
    }

    // MARK: Episodes

    @ViewBuilder
    private var episodesStrip: some View {
        let height = Theme.landscapeHeight + 2 * Theme.railsPadding + 80
        ZStack(alignment: .topLeading) {
            if page?.model.seasons.disturbed == true && seasonList.isEmpty {
                DisturbState(model: model, retry: { page?.model.load() })
                    .modifier(EpisodesNotice(height: height))
            } else {
            switch page?.model.episodes.status {
            case .ready:
                EpisodesStrip(model: model, episodes: episodes, nextWith: episodeFront, atEpisode: $atEpisode,
                              blurs: episodeBlurs, titles: episodeTitles, sublines: episodeSublines, missing: missingEpisodes) { episode in
                    launch(page?.model.playEpisode(episode.id))
                }
                .equatable()
                .id(episodes.first?.id ?? "leer")
                .transition(.opacity)
            case .disturbed:
                DisturbState(model: model, retry: { page?.model.retryEpisodes() })
                    .modifier(EpisodesNotice(height: height))
            case .empty:
                SwiftlyStatusPage(symbol: "rectangle.stack",
                           title: seasonList.isEmpty ? "Keine Folgen" : "Keine Folgen in dieser Staffel",
                           primary: ("Erneut versuchen", { page?.model.retryEpisodes() }))
                    .modifier(EpisodesNotice(height: height))
            default:
                // The same strip and tiles as the real one, empty: nothing moves when the episodes arrive.
                EpisodesStripPlaceholder()
            }
            }
        }
        .animation(Theme.reveal, value: page?.model.episodes.status == .ready)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    /// **A notice in the place of the episodes** (F-446): as high as its words and its button need, never cut at the row's height,
    /// and drawn a little higher, beside the season title, so the button ends inside the safe area. Its button takes the focus.
    /// Its own focus section over the whole width, starting where the episodes' pictures start and so wholly below the season
    /// title: Down from the title on the left finds the button in the middle.
    private struct EpisodesNotice: ViewModifier {
        let height: CGFloat
        func body(content: Content) -> some View {
            content
                .fixedSize(horizontal: false, vertical: true)
                .frame(minHeight: height, alignment: .top)
                .environment(\.swiftlyStatusTakesFocus, true)
                .padding(.top, -SwiftlyTokens.TV.Spacing.xl - Theme.railsPadding)
                .focusSection()
                .padding(.top, Theme.railsPadding)
        }
    }

    /// The next episode's id when it is in the open season: it gets the initial focus.
    private var episodeFront: String? {
        guard let state = page?.next,
              state.seasonId == selectedSeason?.id,
              episodes.contains(where: { $0.id == state.id })
        else { return nil }
        return state.id
    }

    private var seasonActions: [TitleAction] {
        seasonList.map { season in
            TitleAction(symbol: "checkmark", wording: season.shownName) {
                guard selectedSeason?.id != season.id else { return }
                page?.model.selectSeason(season.id)
            }
        }
    }

    private func focusBack() {
        switch lastFocus {
        case .primaryButton: atPrimaryButton = true
        case .moreButton: atMoreButton = true
        case .episode(let id):
            if episodes.contains(where: { $0.id == id }) { atEpisode = id }
            else if let front = episodeFront { atEpisode = front }
            else { atPrimaryButton = true }
        }
    }

    // MARK: More panel

    /// The core's whole menu with "Gesehen", and "Von vorn" for a started next episode right after the trailer (it was a
    /// button of its own in the row); the host runs what only it can.
    @State private var descriptionCut = false
    @State private var hasTrailer = false
    @State private var descriptionOpen = false
    /// The device picker "Woanders abspielen" opens from the "…" panel.
    @State private var devicesOpen = false

    private var moreActions: [TitleAction] {
        guard let page else { return [] }
        let watched = button?.watched ?? false
        let menu = page.model.moreMenu()
        var actions = TitleAction.withWatched(menu, watched: watched,
                                              toggle: { page.model.setWatched(!watched) }, trailer: hasTrailer ? { page.model.trailer() } : nil,
                                              elsewhere: devices(of: menu).isEmpty ? nil : { devicesOpen = true }) { entry in
            TitleAction(symbol: Self.symbol(of: entry.kind), wording: entry.text) {
                page.model.menu(entry.kind)
            }
        }
        if begun, !menu.contains(where: { $0.kind == .playFromStart || $0.kind == .playEpisodeFromStart }) {
            // Rank "from start", in front of its ties (the core's "next episode").
            var a = TitleAction(symbol: "gobackward", text: "Von vorn") { launch(page.model.playNext(), since: 0) }
            a.rank = TitleActionRank.fromStart
            actions.insert(a, at: 0)
        }
        // A cut description opens whole from here (rank order, `TitleActionRank`), as the iPad's "Mehr" under the text.
        actions.append(contentsOf: TitleAction.descriptionFirst(cut: descriptionCut, open: { descriptionOpen = true }).map { var a = $0; a.rank = TitleActionRank.description; return a })
        return actions.ranked()
    }

    private func devices(of menu: [MenuEntry]) -> [MenuEntry] {
        menu.filter { if case .playOn = $0.kind { return true } else { return false } }
    }

    private var deviceActions: [TitleAction] {
        guard let page else { return [] }
        return devices(of: page.model.moreMenu()).map { entry in
            var name = entry.text
            if case .playOn(_, let device) = entry.kind { name = device }
            return TitleAction(symbol: "tv", wording: name) { page.model.menu(entry.kind) }
        }
    }

    private static func symbol(of kind: MenuKind) -> String {
        switch kind {
        case .playOn: "tv"
        case .playFromStart, .playEpisodeFromStart: "gobackward"
        case .nextEpisode: "forward.end"
        case .trailer: "film"
        case .resetProgress: "arrow.counterclockwise.circle"
        case .together: "person.2"
        case .shuffle: "shuffle"
        case .refreshMetadata: "arrow.clockwise"
        default: "ellipsis"
        }
    }

    // MARK: What the core asks of the host

    private func drain() {
        guard let page else { return }
        for effect in page.model.takeEffects() {
            switch effect {
            case .play(let action):
                launch(action)
            case .playTrailer(let id):
                PlayRequest.start(Item(id: id, name: current.name), freshValue: true, model: model, prepares: $prepares,
                                  missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                                  play: { play.wrappedValue = $0 })
            case .menu(let kind):
                hostMenu(kind)
            case .stateChanged:
                SeriesCache.shared.forget(current.id)
                model.noteWatchStateChanged()
            case .watchlistChanged:
                model.noteWatchlistChanged()
            case .openWeb:
                break
            }
        }
    }

    private func hostMenu(_ kind: MenuKind) {
        let state = page?.next ?? current
        switch kind {
        case .playOn(let id, _):
            guard let target = PlayOutputs.shared.targets.compactMap(PlayOutput.init(session:))
                .first(where: { $0.deviceID == id })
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
    private func launch(_ action: PlayAction?, since: Double? = nil) {
        guard let page, let action else { return }
        switch action {
        case .wait:
            return
        case .resolve(let id, let at):
            // The list entry has no `MediaSources`: the plan needs only the id, the default version starts.
            guard !prepares, let episode = page.item(id) else { return }
            PlayRequest.start(episode, since: since ?? at,
                              model: model, prepares: $prepares,
                              missing: { message = AppModel.episodeNotLoaded }) { play.wrappedValue = $0 }
        case .start(let id, let at, let source):
            guard let episode = page.item(id) else {
                message = AppModel.episodeNotLoaded
                return
            }
            let start = since ?? at
            let downloaded = model.downloads.file(for: id) != nil
            if source == nil, !downloaded, let plan = page.plan(app: model, for: id) {
                play.wrappedValue = PlayRequest(item: episode, plan: plan, startAt: start)
                return
            }
            PlayRequest.start(episode, since: start, sourceID: source, model: model, prepares: $prepares,
                              missing: { message = AppModel.episodeNotLoaded }) { play.wrappedValue = $0 }
        }
    }

    private func episodeStart(_ episode: Item, since: Double) {
        PlayRequest.start(episode, since: since,
                          model: model, prepares: $prepares,
                          missing: { message = AppModel.episodeNotLoaded }) { play.wrappedValue = $0 }
    }
}

extension SeasonRow {
    /// "Staffel N" whenever the season has a number; the server's own name only for specials and unnumbered seasons.
    /// Jellyfin passes TMDB's season titles ("Only Murders in London" for season 6), which read as a different show.
    var shownName: String {
        if let number, number > 0 { return String(localized: "Staffel \(Int(number))") }
        return name
    }
}
