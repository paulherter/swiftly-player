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
            .onChange(of: model.pagesRefresh) { _, _ in page?.model.refresh() }
            .onChange(of: button?.effectSeq) { _, _ in drain() }
            .onChange(of: button?.message) { _, new in if let new { message = new } }
            .onChange(of: button?.toggleError) { _, new in if let new { message = new } }
            .onChange(of: model.watchersShown) { _, _ in page?.send(options: model) }
            .onChange(of: PlayOutputs.shared.targets.map(\.id)) { _, _ in page?.send(options: model) }
    }

    private var layout: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                header
                    .entersWhole(entersWhole, revealed: revealed)

                // One entrance for everything below the header; the rows inside do not stagger.
                VStack(alignment: .leading, spacing: 0) {
                    railsSection {
                        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                            RailTitle(text: "Folgen")
                            // The core's rule (`SeasonsPart.chevron`): the button is always a menu, so it stands with its chevron
                            // from frame 1; no list, count or Seerr answer toggles it. Its place is kept while the name is unknown.
                            if page?.model.seasons.chevron ?? false {
                                AppParts.seasonPill(name: selectedSeason?.name ?? seasonList.first?.name ?? String(localized: "Staffel 1"),
                                           opened: $seasonSelectionOpen)
                                    .focused($atSeasonPill)
                                    .panelTrigger("staffel")
                            }
                        }
                    } content: {
                        episodesStrip
                    }

                    WatchersStrip(model: model, item: series,
                                  fromCore: (more?.watchers ?? []).map(Watcher.init(core:)))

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
                            DisturbState(model: model, retry: { page?.model.refresh() })
                                .frame(height: Theme.posterHeight)
                        }
                    } else if !similar.isEmpty {
                        railsSection {
                            RailTitle(text: "Ähnliches")
                        } content: {
                            TitleStrip(model: model, items: similar)
                        }
                    }
                    if !extras.isEmpty {
                        railsSection {
                            RailTitle(text: "Extras")
                        } content: {
                            TitleStrip(model: model, items: extras) { extra in
                                PlayRequest.start(extra, since: 0, model: model, prepares: $prepares,
                                                  missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                                                  play: { play.wrappedValue = $0 })
                            }
                        }
                    }
                }
                .entersAfterHeader(revealed: revealed)
            }
            .padding(.bottom, Theme.completionPadding)
        }
        .scrollIndicators(.hidden)
        // Nothing inside the page animates in on its own: pictures, stills and rows appear in place.
        .arrivesStill()
        .ignoresSafeArea()
        .imageReason(url: model.landscapeImageURL(for: current, width: 1600)
                        ?? model.headerImageURL(for: current), title: .series)
        .entersWhole(entersWhole, revealed: revealed)
        .revealsOnAppear($revealed)
        .disabled(moreOpen || seasonSelectionOpen)
        .panel(under: seasonSelectionOpen ? "staffel" : nil) {
            // A choice, like the iPad's "Staffel wählen": the check stands before the chosen row only.
            let chosen = seasonList.firstIndex { $0.id == selectedSeason?.id } ?? 0
            TVActionPanel(actions: seasonActions, opened: $seasonSelectionOpen, selected: chosen, start: chosen)
                .transition(.opacity)
        }
        .panel(under: moreOpen ? "mehr" : nil) {
            TVActionPanel(actions: moreActions, opened: $moreOpen)
                .transition(.opacity)
        }
        .animation(Theme.motion(.timingCurve(0.23, 1, 0.32, 1, duration: 0.22)), value: moreOpen)
        .animation(Theme.motion(.timingCurve(0.23, 1, 0.32, 1, duration: 0.22)), value: seasonSelectionOpen)
        .overlay(alignment: .top) {
            if let message {
                SwiftlyToast(text: message) { self.message = nil; page?.model.dismissMessage() }
                    .padding(.top, Theme.edgeTop)
            }
        }
    }

    private struct CoreLifecycle: ViewModifier {
        let run: () async -> Void
        func body(content: Content) -> some View { content.task { await run() } }
    }

    // MARK: Header

    /// **One button, the core words it** ("Weiter mit S2 · F3", "Staffel 1 starten", ...); until it knows, the
    /// button holds its place with a blank label.
    private var header: some View {
        let remembered = button?.favorite ?? false
        return TVDetailHeader(model: model, item: current, plan: page?.next.flatMap { page?.plan(app: model, for: $0.id) },
                            proof: button?.proof,
                            heroTrim: 40,
                            blur: button?.imageBlurHash,
                            stand: button?.tileImages.compactMap { URL(string: $0.address) } ?? [],
                            proofWaiting: button?.proof.phase != .settled) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Button { launch(page?.model.playNext()) } label: {
                    ZStack(alignment: .leading) {
                        Label(String(localized: "Abspielen \("S00 • F00")"), icon: "play.fill")
                            .hidden()
                            .accessibilityHidden(true)
                        if button?.labelReady == true {
                            Label(button?.label ?? "", icon: "play.fill")
                        }
                    }
                    .transaction { $0.animation = nil }
                }
                .buttonStyle(.tv(progress: button?.progress.map(Double.init)))
                .disabled(prepares || button?.enabled != true)
                .focused($atPrimaryButton)
                // Long press (select held): the next episode's versions, nothing else; a press starts the default.
                .versionMenu(page?.model.versionsNext() ?? []) { version in
                    launch(page?.model.playNext(pick: version.id))
                }

                if model.watchlistShown {
                    Button { page?.model.setWatchlist(!remembered) } label: {
                        Image(icon: remembered ? "bookmark.fill" : "bookmark").font(Theme.button)
                    }
                    .buttonStyle(.tv(onlySymbol: true, active: remembered))
                    .accessibilityLabel(Text("Merkliste"))
                    .accessibilityAddTraits(remembered ? [.isButton, .isSelected] : .isButton)
                }

                // **Main button, watchlist, "…", nothing else** (element-28 Änderungen 1): from start,
                // watched, shuffle and watch together are entries of the "…" panel.
                MoreAction(opened: $moreOpen)
                    .focused($atMoreButton)
                    .panelTrigger("mehr")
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
                    .frame(height: height)
            } else {
            switch page?.model.episodes.status {
            case .ready:
                EpisodesStrip(model: model, episodes: episodes, nextWith: episodeFront, atEpisode: $atEpisode,
                              blurs: episodeBlurs, missing: missingEpisodes) { episode in
                    launch(page?.model.playEpisode(episode.id))
                }
                .equatable()
                .id(episodes.first?.id ?? "leer")
            case .disturbed:
                DisturbState(model: model, retry: { page?.model.retryEpisodes() })
                    .frame(height: height)
            case .empty:
                SwiftlyStatusPage(symbol: "rectangle.stack",
                           title: seasonList.isEmpty ? "Keine Folgen" : "Keine Folgen in dieser Staffel",
                           primary: ("Erneut versuchen", { page?.model.retryEpisodes() }))
                    .frame(height: height)
            default:
                // The same strip and tiles as the real one, empty: nothing moves when the episodes arrive.
                EpisodesStripPlaceholder()
            }
            }
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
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
            TitleAction(symbol: "checkmark", wording: season.name) {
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
    private var moreActions: [TitleAction] {
        guard let page else { return [] }
        let watched = button?.watched ?? false
        let menu = page.model.moreMenu()
        var actions = TitleAction.withWatched(menu, watched: watched,
                                              toggle: { page.model.setWatched(!watched) }) { entry in
            TitleAction(symbol: Self.symbol(of: entry.kind), wording: entry.text) {
                page.model.menu(entry.kind)
            }
        }
        if begun, !menu.contains(where: { $0.kind == .playFromStart || $0.kind == .playEpisodeFromStart }) {
            let at = menu.first?.kind == .trailer ? 1 : 0
            actions.insert(TitleAction(symbol: "gobackward", text: "Von vorn") { launch(page.model.playNext(), since: 0) }, at: at)
        }
        return actions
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
