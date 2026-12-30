import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

extension SwiftlyTile where Content == ItemImage {
    /// A library title as a poster tile. In a grid (`width` nil) it fills its column; in a row it has its fixed size.
    /// `inquiry` is a result list's own info line (kind, year, runtime) instead of the tile's; `mosaicSource` builds a
    /// substitute poster for a collection without a cover; `coreLook` is the core's wording for the page's own tile.
    init(model: AppModel, item: Item, width: CGFloat? = Theme.tileWidth, inquiry: String? = nil, titleOnSurface: Bool = false,
         mosaicSource: (collection: ItemCollection, art: String)? = nil, coreLook: RustTileLook? = nil,
         landscapeURL: URL? = nil, landscape: Bool = false) {
        let look = coreLook ?? (model.coreServes ? model.rustLooks[item.id] : nil)
        // For an episode the series is shown on top and the number below; otherwise title and year.
        let title = look?.title ?? (item.type == "Episode" ? (item.seriesName ?? item.name) : item.name)
        let subline: String? = inquiry ?? look?.subtitle ?? (item.type == "Episode" ? item.episodeCode
                                                                                   : item.productionYear.map(String.init))
        let mark = DisplayRules.tileMark(art: item.type, seasons: item.childCount, watched: item.userData?.played,
                                         openEpisodes: item.userData?.unplayedItemCount)
        let share = item.userData?.playedPercentage.map { $0 / 100 }
        let useMosaic = mosaicSource != nil && item.imageTags?["Primary"] == nil
        let poster = look?.image ?? model.imageURL(for: item, maxHeight: 500, portrait: true)
        // A landscape collection tile: its own wide picture, else the poster cropped (the picture's own fallback).
        self.init(mode: landscape ? .landscape : .poster, size: AppTile.size, url: landscape ? (landscapeURL ?? poster) : poster,
                  fallback: landscape && landscapeURL != nil ? poster : nil,
                  titleOnSurface: titleOnSurface,
                  mosaic: useMosaic && !(landscape && landscapeURL != nil) ? mosaicSource.map { (model, $0.collection, $0.art) } : nil,
                  title: title, subtitle: subline, progress: share, mark: mark, width: width, fills: width == nil,
                  subtitleLines: inquiry == nil ? 1 : 2, fixedLines: true, fadesIn: true,
                  accessibilityLabel: inquiry.map { "\(title), \($0)" } ?? item.tileAnnouncement,
                  accessibilityValue: item.tileState)
    }
}

// MARK: - Single title

struct ItemDetailView: View {
    let model: AppModel
    let item: Item

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @Environment(\.broad) private var broad
    @Environment(\.watchlistShown) private var watchlistShown

    /// How far it has scrolled; the header fades in accordingly.
    ///
    /// **Not as `@State` here.** Every scroll step would rebuild the whole
    /// `body`: hero image with `GeometryReader`, info line, button row, three
    /// rows, file excerpt. On the movie page scrolling visibly stuttered, on
    /// the lighter series page it did not. Now only `DetailHeaderReader` reads
    /// the value, the same fix as `Scrollweg` on the home page.
    @State private var distance = ScrollDistance()

    /// The page's data owner, the core's `DetailVm` (`DetailCore`); `nil` when there is no account.
    @State private var holder = PageCoreHolder<DetailCore>()
    private var page: DetailCore? { holder.core { DetailCore(app: model, item: item) } }
    @State private var loadSheet = false
    @State private var play: PlayRequest?
    /// Blocks a second tap while a plan is being fetched on press.
    @State private var prepares = false
    /// False while another page covers this one; a held press that comes back then starts nothing.
    @State private var pageVisible = true
    /// The page has appeared once already (so a new appearance is a return, e.g. after Menu from a pushed page).
    @State private var shownBefore = false
    @State private var moreOpen = false
    /// What Seerr adds to the More list (report a problem, delete from the server) and its two sheets.
    @State private var seerrMenu = SeerrTitleMenu()
    /// Seerr's suggestions appended to the similar rail (empty without Seerr).
    @State private var seerrSimilar = SeerrSimilarFeed()
    @State private var message: String?

    @MainActor init(model: AppModel, item: Item) {
        self.model = model
        self.item = item
        #if DEBUG
        if DetailDebug.gate == "menu" { _moreOpen = State(initialValue: true) }
        #endif
    }

    /// Why the page shows the status page instead of the title; the gate cells force it without a server round trip.
    private var shownTrouble: Trouble? {
        #if DEBUG
        switch DetailDebug.gate {
        case "error": return .server
        case "offline": return .unreachable
        default: break
        }
        #endif
        return page?.trouble
    }

    private var current: Item { page?.item ?? item }
    private var hero: HeroPart? { page?.model.hero }
    private var actions: ActionsPart? { page?.model.actions }
    private var bottom: BottomPart? { page?.model.bottom }

    /// What of this title is already on the device; `nil` means nothing.
    private var loaded: DownloadItem? { model.downloads.entries(for: current.id) }

    /// The entry a download would get. The size comes from the same source
    /// the player would use: it is the same file.
    private var asEntry: DownloadItem? {
        guard let account = model.session?.storageAccount else { return nil }
        let source = page?.plan(app: model)?.source ?? current.mediaSources?.first
        return DownloadItem(
            id: current.id, account: account, art: .film, title: current.name,
            runtimeTicks: current.runTimeTicks, container: source?.container,
            source: source?.id, bytes: source?.size ?? 0,
            watchState: current.userData, videoCodec: source?.videoCodec)
    }

    private var headerImage: URL? { hero?.image.flatMap { URL(string: $0.address) } }
    private var logoImage: URL? { hero?.logo.flatMap { URL(string: $0.address) } }

    var body: some View {
        // **The one title frame**: header, colour mesh, head
        // block and spacing are `SeriesPageFrame`'s, as on the series and Seerr pages; only the parts are the film's.
        SeriesPageFrame(mode: .library, backdrop: .movie, title: hero?.title ?? current.name, logo: logoImage,
                        secondaryLine: hero?.secondaryLine, headerImage: headerImage, blur: hero?.imageBlurHash,
                        stand: hero?.tileImages.compactMap { URL(string: $0.address) } ?? [],
                        distance: distance, back: { back() }, share: ShareTitleLink(item: current),
                        // The report and delete sheets hang beside the page: it hides for accessibility while one is up.
                        hidden: seerrMenu.sheetOpen,
                        // Above the button, directly under the name: below it, it separated button and action row.
                        proof: { proofRow },
                        action: {
                            primaryButton
                            actionRail
                        },
                        description: { description },
                        tabs: { EmptyView() },
                        content: {
                            // **Everything below arrives at once, and in place.** The core answers cast, extras, collection
                            // and similar together (`bottom.ready`); nothing fades or pushes. The cast and "seen by" keep
                            // their place from frame 1 (seed copy, or a placeholder of their final height).
                            VStack(alignment: .leading, spacing: 0) {
                                castSection
                                watchersSection
                                if bottom?.ready == true {
                                    extrasRail
                                    // Above "Similar titles": the collection is the closer relation.
                                    CollectionRail(model: model, title: current, rails: collectionRails)
                                    similarRail
                                    // File details at the very bottom: they answer a question asked only later.
                                    fileExcerpt
                                }
                            }
                        },
                        foot: { EmptyView() },
                        over: {
                            // The first fresh load failed: say why instead of a half-empty page. Retrying loads it again.
                            Group {
                                if let trouble = shownTrouble {
                                    SwiftlyStatusPage.serverDived(model, trouble: trouble, retry: { page?.model.load() })
                                        .background(Theme.reason)
                                }
                            }
                            .animation(Theme.reveal, value: shownTrouble)
                            .zIndex(10)
                            SwiftlySheet(opened: $moreOpen, title: hero?.title ?? current.name, actions: moreActions)
                                .zIndex(20)
                            SeerrTitleMenuSheets(menu: seerrMenu, model: model) { back() }
                            if let entries = asEntry {
                                LoadFlow(opened: $loadSheet, model: model, entries: [entries],
                                          title: current.name,
                                          images: [current.id: model.posterURL(
                                              itemID: current.id,
                                              mark: current.imageTags?["Primary"])].compactMapValues { $0 },
                                          failed: { message = $0 },
                                          qualitySelect: true,
                                          audioStreams: (page?.plan(app: model)?.source ?? current.mediaSources?.first)?.mediaStreams ?? [])
                                    .zIndex(20)
                            }
                            if let message {
                                SwiftlyToast(text: message) { self.message = nil; page?.model.dismissMessage() }
                                    .zIndex(21)
                            }
                        })

        // **Nothing inside the page animates in** (the page's own slide is the navigation's): images, the logo
        // and the colour mood read this and appear in place instead of fading in.
        .arrivesStill()
        .onChange(of: seerrMenu.message) { _, text in
            guard let text else { return }
            message = text
            seerrMenu.message = nil
        }
        #if os(iOS)
        .background(SwipeBack())
        .toolbar(.hidden, for: .navigationBar)
        .playerCover(item: $play) { wish in
            PlayerScreen(model: model, item: wish.item,
                         plan: wish.plan, startAt: wish.startAt)
        }
        #endif
        #if os(tvOS)
        .tvPlayForward($play)
        #endif
        .catchUp(at: model.pagesRefresh) { page?.model.refresh() }
        .asksWhenServerSilent(model, silent: page?.model.waitsForServer == true) { page?.model.askAgain() }
        // The core loads the title with its plan, then cast, extras, similar and collections, and keeps the page
        // current. Cancelled (page covered) is not a failure; the task restarts on return.
        .task(id: seerrKey) { await loadSeerrSimilar() }
        .task {
            #if DEBUG
            // Gate cell "loading": the load never starts, the page stands as the stand-in with its skeleton rows.
            if DetailDebug.gate == "loading" { return }
            #endif
            // After the first frame: the page stands first, then the core starts loading.
            await Task.yield()
            await page?.run(app: model)
        }
        #if DEBUG
        .task {
            // Proof hook: `-SwiftlyLiveAutoplay` presses Play once on this detail page (fixture runs play without sound).
            guard ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveAutoplay") else { return }
            try? await Task.sleep(for: .seconds(3))
            launch(page?.pressPlay(), since: nil, picked: nil)
        }
        #endif
        // What the core tells the host to do (open a trailer page, hand a title to another device ...).
        .onChange(of: actions?.effectSeq) { _, _ in drain() }
        .onAppear {
            let again = shownBefore
            shownBefore = true
            pageVisible = true
            #if os(tvOS)
            // Back from a person page (Menu): the cast tile it was opened from takes focus again. Only when this page
            // appears a second time; a page opened from the person page must leave the origin alone.
            if again, let origin = TVFocusMemory.shared.origin {
                TVFocusMemory.shared.origin = nil
                TVFocusMemory.shared.last = origin
                TVFocusMemory.shared.returned += 1
            }
            #endif
        }
        .onDisappear { pageVisible = false }
        .onChange(of: actions?.message) { _, new in if let new { message = new } }
        .onChange(of: actions?.toggleError) { _, new in if let new { message = new } }
        // The tiles under the page take their wording from the core, like the home page's.
        .onChange(of: bottom) { _, new in if let new { rememberLooks(new) } }
        // What the core cannot know: settings, rights, devices in reach, a copy on the device.
        .onChange(of: model.watchersShown) { _, _ in page?.send(options: model) }
        .onChange(of: model.downloadButtonShow) { _, _ in page?.send(options: model) }
        .onChange(of: model.downloads.entries.count) { _, _ in page?.send(options: model) }
        .onChange(of: PlayOutputs.shared.targets.map(\.id)) { _, _ in page?.send(options: model) }
    }

    // MARK: Parts

    /// **All chips at once, in place.** Stars and age rating come with the title, the Direct Play mark
    /// only with the playback plan, and a chip that arrives alone pushed the others sideways (it used
    /// to slide in from the left). The core says when the row is final (`proof.phase`): until then the
    /// row stands as skeleton chips of the real size, then the real chips replace them in the same
    /// frame. No fade, no animation of any kind: a title with fewer chips just loses the last skeletons.
    /// A placeholder without a file (`visible` stays false) shows no chip at all.
    private var proofRow: some View {
        let proof = actions?.proof
        let settled = proof?.phase == .settled
        // The title chips stand from frame 1 (the core fills them from the seed); only the playback mark waits.
        let titleChips = !settled || proof?.visible == true
        return ProofRow(waiting: !settled,
                        directPlayFlag: settled && proof?.visible == true && (proof?.directPlay ?? false),
                        hint: settled && proof?.visible == true ? proof?.hint : nil,
                        ratingText: titleChips ? proof?.rating : nil,
                        sharing: titleChips ? proof?.ageRating : nil)
            // **Fixed height, even when empty.** The row holds only badges, and badges stay fixed;
            // `height`, not `minHeight`, so larger system type cannot grow the line and push the button
            // down when it fills.
            .frame(height: SwiftlyChipTheme.badgeCompactHeight, alignment: .leading)
            // Whatever animation an ancestor carries never reaches the chips.
            .transaction { $0.animation = nil }
    }

    /// **One button, not two.**
    ///
    /// Below "Continue" there was a second, equally wide "Start over" button,
    /// so for a started movie two full button rows sat above the content. It
    /// was also redundant: "Play from start" has always been in the More
    /// panel, just like "Reset progress" next to it. Feedback: "get rid of
    /// it, it's in the menu anyway".
    ///
    /// The page again has **one** main thing, and the row below starts 60
    /// points higher.
    private var primaryButton: some View {
        // **Remaining time and bar as on the series page.** There they have always
        // sat under the Continue button; a started movie showed only "Continue from
        // 51:10" and left open how much is left. The same question, the same answer.
        let button = actions?.play
        return VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            PlayMenu(versions: page?.versions() ?? []) {
                launch(page?.pressPlay(), since: nil, picked: nil)
            } pick: { version in
                launch(page?.pressPlay(pick: version.id), since: nil, picked: version.id)
            } label: {
                PlayCapsuleLabel(text: button?.label ?? "")
            }
            // A press held by the core (`ready == .waiting(queued: true)`) shows the button's own loading state, so
            // the tap is seen at once and the player does not open out of nowhere seconds later.
            .buttonStyle(.play(progress: button?.progress.map(Double.init), loading: button?.ready == .waiting(queued: true)))
            // The remaining time is not drawn any more (the line inside the button says it); VoiceOver still gets it.
            .accessibilityValue(Text(verbatim: button?.remaining ?? ""))
            // **A tap starts the default version at once, with several versions too.** 4K next to
            // 1080p, theatrical next to extended cut; the server lists them as sources of one
            // item. A long press lists them (and only them) to start another one; without a
            // choice (one version, a copy on the device) a long press does nothing.
            //
            // **White from the first frame, label from the tile's seed.** A press before the versions are
            // known is held by the core (`PlayReady.waiting(queued:)`) and comes back as a `.play` effect
            // (`drain`) when they are there, once; only a plan that is on its way after a press disables it.
            .disabled(prepares)
        }
    }

    /// The download button's tap; the TV has no offline copies.
    private func downloadTap() {
        #if !os(tvOS)
        ringTap(loaded, model.downloads) { loadSheet = true }
        #endif
    }

    private var actionRail: some View {
        titleActionRow(
            watchlistShown: watchlistShown, watchlist: actions?.watchlist ?? .loading, watched: actions?.watched ?? false,
            downloadShown: actions?.download != nil, downloadEntries: loaded,
            // The core switches at once so the button responds, and goes back if the server says no (`toggleError`).
            toggleWatchlist: { page?.model.setWatchlist(actions?.watchlist == .off) },
            toggleWatched: { page?.model.setWatched(!(actions?.watched ?? false)) },
            download: { downloadTap() },
            more: { moreOpen = true }, wide: wide)
    }

    #if os(tvOS)
    private static let creditGap: CGFloat = 14
    #else
    private static let creditGap: CGFloat = SwiftlyTokens.Spacing.xs
    #endif

    @ViewBuilder
    private var description: some View {
        if let text = hero?.overview {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                // Single line with truncation, tap expands. The full text was too heavy
                // on this page.
                CollapsibleText(text: text)

                if let directors = hero?.directors, !directors.isEmpty {
                    // On the first line's baseline: a long name list wraps, and the label stays at its start.
                    HStack(alignment: .firstTextBaseline, spacing: Self.creditGap) {
                        Text("Regie").foregroundStyle(Theme.fontQuiet)
                        Text(directors.joined(separator: ", "))
                            .foregroundStyle(Theme.font)
                            .lineLimit(2)
                            .truncationMode(.tail)
                    }
                    // A role is one piece of info: 12. Before it was 13; that grade is
                    // Medium in the scale and belongs to the title under a poster.
                    //
                    // **Growing:** it sits under the description text, which already follows
                    // the system type (`CollapsibleText`). With a fixed line below, half the
                    // paragraph scaled and the other half did not.
                    .growing(SwiftlyPending.metaLine)
                }
            }
        } else if bottom?.ready != true && page?.trouble == nil {
            // The title has not answered: the text's three lines keep their place.
            DescriptionSlot()
        }
    }

    /// The excerpt this app is about.
    @ViewBuilder
    private var fileExcerpt: some View {
        if let file = bottom?.file {
            VStack(alignment: .leading, spacing: 0) {
                // **Take back its own margin.** `Gruppentitel` indents itself by
                // `edgeSpacing`, and the stack here wraps the side margin around it once
                // more: "File" sat twice as far in as its rows and as "Cast" below.
                GroupsTitle(verbatim: file.title)
                    .padding(.horizontal, -Theme.edgeSpacing)
                    .padding(.top, Theme.railsSpacing)
                Rectangle().fill(Theme.line).frame(height: SwiftlyPending.hairline)
                ForEach(Array(file.rows.enumerated()), id: \.offset) { pair in
                    SwiftlyFactRow(verbatim: pair.element.label, value: pair.element.value)
                    Rectangle().fill(Theme.line).frame(height: SwiftlyPending.hairline)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
    }

    @ViewBuilder
    private var castSection: some View {
        if bottom?.cast.isEmpty == false {
            cast
        } else if bottom?.castPending == true {
            CastSlot()
        }
    }

    @ViewBuilder
    private var watchersSection: some View {
        if bottom?.ready != true && bottom?.watchersPending == true {
            WatchersSlot()
        } else {
            WatchersStrip(model: model, list: (bottom?.watchers ?? []).map(Watcher.init(core:)))
        }
    }

    @ViewBuilder
    private var cast: some View {
        if let folks = bottom?.cast, !folks.isEmpty {
            // **Tappable now**, and the arrow is gone: it promised a full list that
            // never existed. A tap opens the person: what exists for them on the
            // server, and with Seerr what can be requested. Reported by a tester.
            // lint-components: allow gap of the cast tiles; the general scale has no 14
            let gap = SwiftlyTokens.Spacing.rowPadV
            RailSection(title: "Besetzung", paging: .people(gap: gap)) {
                HStack(spacing: gap) {
                    ForEach(folks, id: \.rowKey) { person in
                        NavigationLink(value: PersonRoute(person: Person(core: person), origin: current.name)) {
                            SwiftlyTile(person: person.image.flatMap { URL(string: $0.address) },
                                     name: person.name, role: person.role)
                        }
                        .buttonStyle(Theme.PressButton())
                        #if os(tvOS)
                        .tvRemembersFocus("cast:" + Person(core: person).id)
                        #endif
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
        }
    }

    @ViewBuilder
    private var extrasRail: some View {
        if let extras = bottom?.extras, !extras.isEmpty {
            RailSection(title: "Extras", paging: RailPaging(tile: SwiftlyTileMetrics.picture(.landscape, AppTile.size, width: ExtraEntry.width),
                                                           gap: SwiftlyTokens.Spacing.md)) {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    ForEach(extras, id: \.rowKey) { extra in
                        ExtraEntry(model: model, extra: Item(rust: extra), look: RustTileLook(extra), prepares: $prepares,
                                    missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") }) {
                            play = $0
                        }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
        }
    }

    /// The "Part of the collection" rows, as the collection view takes them.
    private var collectionRails: [CollectionRail.Rail] {
        (bottom?.collections ?? []).map { rail in
            let collection = Item(id: rail.id, name: rail.title, type: "BoxSet")
            return (ItemCollection(item: collection, members: []), model.standIns(rail.tiles))
        }
    }

    /// Restarts the Seerr suggestions when the title's TMDB id or the connection changes.
    private var seerrKey: String { "\(page?.model.tmdbId() ?? 0)|\(model.seerr.connected)" }
    private var seerrTmdb: Int64? { current.type == "Movie" ? page?.model.tmdbId() : nil }

    private func loadSeerrSimilar() async {
        guard model.seerr.connected, let tmdb = seerrTmdb else { return }
        await model.seerr.start.wait()
        await seerrSimilar.load(hub: model.seerr.hub, art: "movie", tmdb: tmdb)
    }

    @ViewBuilder
    private var similarRail: some View {
        let similar = bottom?.similar ?? []
        let missing = seerrSimilar.cards
        if similar.isEmpty && missing.isEmpty {
            // Only if the fetch failed. A collection without related items needs no
            // section.
            if bottom?.similarFailed == true {
                // **Not `Abschnitt`.** It puts its content in a horizontal scroll area,
                // and there a hint meant to take the full width collapses to its text
                // width.
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                    RailTitle(text: "Ähnliche Titel")
                        .padding(.horizontal, Theme.margin(wide: wide))
                    DisturbHint(model: model, retry: { page?.model.retrySimilar() },
                                 spacingTop: 0)
                }
                .padding(.top, Theme.railsSpacing)
            }
        } else {
            RailSection(title: "Ähnliche Titel", paging: .posters(wide: wide)) {
                LazyHStack(spacing: Theme.tileSpacing) {
                    ForEach(similar, id: \.rowKey) { tile in
                        TitleLink(Item(rust: tile)) {
                            SwiftlyTile(model: model, item: Item(rust: tile), width: Theme.railsWidth(wide: wide), coreLook: RustTileLook(tile))
                        }
                        .buttonStyle(Theme.PressButton())
                        .swiftlyZoomSource(id: tile.id)
                        .tileMenu(Item(rust: tile), model: model)
                    }
                    // Own titles first, then the ones Seerr could fetch.
                    ForEach(missing) { card in
                        SeerrTitleLink(card) { SwiftlyTile(card: card, width: Theme.railsWidth(wide: wide)) }
                            .buttonStyle(Theme.PressButton())
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
        }
    }

    // MARK: What the core asks of the host

    /// The tiles below the page: the core's own pictures and wording, found by id.
    private func rememberLooks(_ part: BottomPart) {
        var looks: [String: RustTileLook] = [:]
        for tile in part.similar + part.extras + part.collections.flatMap(\.tiles) {
            looks[tile.id] = RustTileLook(tile)
        }
        model.rustLooks.merge(looks) { _, new in new }
    }

    private func drain() {
        guard let page else { return }
        for effect in page.model.takeEffects() {
            switch effect {
            case .play(let action):
                // A press the core held for a page the user has left (back, or another title on top) is dropped.
                guard pageVisible else { continue }
                launch(action, since: nil, picked: nil)
            case .playTrailer(let id):
                Theme.jerk(.medium)
                PlayRequest.start(Item(id: id, name: current.name), freshValue: true, model: model, prepares: $prepares,
                                  missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                                  play: { play = $0 })
            case .openWeb(let address):
                #if os(iOS)
                if let url = URL(string: address) { Task { await UIApplication.shared.open(url) } }
                #endif
            case .openDownload:
                if model.downloadButtonShow { downloadTap() }
            case .menu(let kind):
                hostMenu(kind)
            case .stateChanged:
                SeriesCache.shared.forget(current.seriesId ?? current.id)
                model.noteWatchStateChanged()
            case .watchlistChanged:
                model.noteWatchlistChanged()
            }
        }
    }

    /// The menu entries only the platform can carry out.
    private func hostMenu(_ kind: MenuKind) {
        switch kind {
        case .playOn(let id, _):
            guard let target = PlayOutputs.shared.targets.compactMap(PlayOutput.init(session:)).first(where: { $0.deviceID == id })
            else { return }
            let title = current
            Task { await PlayOutputs.shared.play(title, to: target, model: model) }
        case .together:
            SharedModel.shared.createFor = current
        case .download:
            loadSheet = true
        default:
            break
        }
    }

    /// What a press on Play (or a menu entry that plays) does, as the core decides it.
    ///
    /// `since` overrides the core's start second, `picked` is the version the user chose.
    private func launch(_ action: PlayAction?, since: Double?, picked: String?) {
        guard let page, let action else { return }
        Theme.jerk(.medium)
        let missing = { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") }
        switch action {
        case .wait:
            // The core holds this press and sends it back as an effect once the versions are known.
            return
        case .resolve(_, let at):
            // The fresh title never came: fetch it once more and decide again; say so if that fails too.
            guard !prepares else { return }
            prepares = true
            Task {
                let again = await page.resolve(pick: picked)
                prepares = false
                if case .resolve = again {
                    message = String(localized: "Die Fassungen konnten nicht geladen werden. Probier es gleich nochmal.")
                } else {
                    launch(again, since: since ?? at, picked: picked)
                }
            }
        case .start(_, let at, let source):
            let start = since ?? at
            let downloaded = model.downloads.file(for: current.id) != nil
            // The plan the page already holds, unless a version was picked or a copy on the device decides.
            if source == nil, !downloaded, let plan = page.plan(app: model) {
                play = PlayRequest(item: current, plan: plan, startAt: start)
                return
            }
            PlayRequest.start(current, since: start, sourceID: source, model: model, prepares: $prepares,
                              missing: missing, play: { play = $0 })
        }
    }

    /// The long-press menu of the "Mehr" sheet: the core names the entries, the host runs what only it can.
    private var moreActions: [TitleAction] {
        guard let page else { return [] }
        // The trailer sits first in the menu; it is no field of the row.
        let trailer = TitleAction(symbol: "film", text: "Trailer") { page.model.trailer() }
        return [trailer] + page.model.moreMenu().map { entry in
            TitleAction(symbol: Self.symbol(of: entry.kind), wording: entry.text) {
                switch entry.kind {
                case .playFromStart:
                    launch(page.model.playFromStart(), since: nil, picked: nil)
                default:
                    page.model.menu(entry.kind)
                }
            }
        } + seerrMenu.actions(model: model, item: current)
    }

    private static func symbol(of kind: MenuKind) -> String {
        switch kind {
        case .playOn: "tv"
        case .playFromStart: "gobackward"
        case .resetProgress: "arrow.counterclockwise.circle"
        case .together: "person.2"
        case .refreshMetadata: "arrow.clockwise"
        default: "ellipsis"
        }
    }
}

/// Section with a heading and horizontally scrolling content.
struct RailSection<ContentBody: View>: View {
    @Environment(\.wide) private var wide
    let title: LocalizedStringKey
    var arrow = false
    /// Set means: arrows under the Mac's pointer (``RailPaging``).
    var paging: RailPaging? = nil
    @ViewBuilder var content: () -> ContentBody

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                // **Not set by itself.** The grade was the same, the tracking was
                // missing: "Continue watching" on the home page has -0.3, "Cast" here
                // had zero. On the Seerr page both forms now meet.
                RailTitle(text: title)
                if arrow {
                    Image(icon: "chevron.right", size: Theme.chevronSize)
                        // A chevron is 13 semibold. Before it was 12 semibold; at 12 the scale
                        // has Regular, and a semibold chevron in a Regular grade is none of the
                        // steps.
                        .font(.app(size: Theme.chevronSize, weight: .semibold))
                        .foregroundStyle(Theme.font)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            #if os(tvOS)
            // A focused tile grows upward: room so it does not touch the heading.
            .padding(.bottom, SwiftlyTokens.TV.Spacing.sm)
            #endif

            ScrollView(.horizontal) {
                content()
                    #if os(iOS)
                    // **The pull from the left edge belongs to the page.** Without this the
                    // row caught it: on the person page "On your server" slid in instead of
                    // the page going back. In the content, not as a background, see
                    // `SwipeRow`.
                    .overlay(alignment: .topLeading) {
                        EdgeGesturePreRank().frame(width: 0, height: 0)
                    }
                    #endif
            }
            .swiftlyNoScrollBars()
            // Room for a tile growing under the pointer (the rail cut the caption and the picture's corners).
            .swiftlyRailHoverRoom()
            .railPaging(paging)
        }
        // 28, not 26: "row to row" is one number, and the
                        // home page uses 28. Two rhythms for the same layout are noticeable
                        // when tapping through.
                        .padding(.top, Theme.railsSpacing)
    }
}


#if DEBUG
/// Set by `Tests/GatesIOS` before it renders a detail cell: menu (the ⋯ sheet open), loading (load held back), error, offline.
/// `nil` outside the gate.
enum DetailDebug {
    nonisolated(unsafe) static var gate: String?
}
#endif
