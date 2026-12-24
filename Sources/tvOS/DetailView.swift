import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

// MARK: - Header shared by movie and series

/// Backdrop, title, details, description and button row: the upper half of
/// every detail page.
/// On the iPhone movie and series pages are **the same page**: same header,
/// same proof line, same white button, same action row. Only the button label
/// changes, and series add the episodes below. The header is therefore one
/// component, not two copies.
/// **510 high, not 1080.** The header used to fill the screen with the poster
/// on the left. Now it takes the home page's header zone: backdrop right, text
/// left, and the rows start at 534, **the same line as the first row title on
/// the home page** (510 + `Theme.railsHeaderPadding`). Going from home to detail
/// keeps the rows in place, which ties the two pages together.
/// The poster is gone. It carried the progress bar, which now sits where it
/// does on every other tile: on the episode in the row below.
/// No back arrow and no tab bar: the page is pushed, not a level of the home
/// page. Back is the Menu button on tvOS.
struct DetailHeader<Buttons: View>: View {
    let model: AppModel
    let item: Item
    let plan: PlaybackPlan?
    /// The proof the core words (the series page): it stands from the first frame (an earlier visit's answer) and moves
    /// with the core's own answer, so the mark never waits for the host to ask for a plan. Without it the mark follows `plan`.
    var proof: ProofPart? = nil
    /// Whether the header contains anything focusable at all.
    /// The series page has no button row, only text. A `focusSection` without a
    /// target is harmful, not just wasted: tvOS registers a region, routes the
    /// press there, finds nothing and drops it. The cast row got stuck on exactly
    /// that once.
    var focusable = true
    /// Pulls the first rail up; the series page's rail starts 40 above the movie page's.
    var heroTrim: CGFloat = 0
    /// The head picture's BlurHash and the tile pictures of the title, from the core: frame 1 shows one of them
    /// in the backdrop's final size until the sharp picture is there.
    var blur: String? = nil
    var stand: [URL] = []
    /// The playback mark is not final yet: a skeleton of its size stands in its place and the real mark replaces it in
    /// the same frame (`proof.phase` of the core).
    var proofWaiting = false
    /// The core's facts line (the iPad's words).
    var facts: String? = nil
    /// "Regie …" under the description, as on the iPad.
    var directors: [String] = []
    /// The page's description state: the page's "Mehr" menu offers "Beschreibung" while the text is cut off.
    var descriptionCut: Binding<Bool>? = nil
    var descriptionOpen: Binding<Bool>? = nil
    /// A picture from elsewhere (a Seerr title the own server does not have); `nil` = the item's own backdrop.
    var backdrop: URL? = nil
    /// A status in the mark's place (a Seerr title: "Angefragt", "Verfügbar"), in the same badge as the playback mark.
    var mark: AnyView? = nil
    @ViewBuilder var buttons: () -> Buttons

    @State private var ownCut = false
    @State private var ownOpen = false
    private var cutBinding: Binding<Bool> { descriptionCut ?? $ownCut }
    private var openBinding: Binding<Bool> { descriptionOpen ?? $ownOpen }

    @ViewBuilder
    var body: some View {
        Group {
            if focusable { shell.focusSection() } else { shell }
        }
        .fullScreenCover(isPresented: openBinding) {  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
            DescriptionFullView(title: item.name, text: item.description ?? "")
        }
    }

    /// **The header is as tall as its text**, then one section gap (the iPad's rail gap at the TV factor): a short or
    /// long description, a wrapped title or a "Regie" line never leave a different hole above the first section
    ///. The backdrop hangs behind and does not size the header. Same top veil as the home page.
    private var shell: some View {
        block
            .padding(.leading, Theme.edgePage)
            .padding(.top, Theme.contentTop)
            .padding(.bottom, SwiftlyTokens.TV.Spacing.railGap - Theme.railsHeaderPadding - heroTrim)
            .frame(maxWidth: .infinity, alignment: .topLeading)
            .background(alignment: .topLeading) {
                ZStack(alignment: .topLeading) {
                    Backdrop(url: backdrop ?? model.landscapeImageURL(for: item, width: 1600)
                                 ?? model.headerImageURL(for: item),
                             blur: blur, stand: stand)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    // No veil and no black top gradient: a detail page has no bar and no scroll title on the TV.
                }
                // The picture keeps its one size and reaches under the first section; only the text sets the gap.
                .frame(height: Theme.heroHeightDetail, alignment: .top)
            }
    }

    // **The whole header is one focus section, not just the button row.**
    // tvOS searches geometrically. Without the section, an up press from the
    // first row finds only what happens to be in the same column, and the
    // backdrop on the left is no target. With the section spanning the header,
    // every way up lands on its only focusable element: the button row. See
    // `focusable`.

    private var block: some View {
        VStack(alignment: .leading, spacing: 0) {
            // **Same component as on the home page.** The header is identical there and
            // here; only the button row is added. See `HeaderInfo`.
            HeaderInfo(item: item, logoModel: model, part: .head, facts: facts) {
                // **The mark stands in its place from frame 1.** It hangs on `plan`, which comes from the server; until
                // then a skeleton of its size holds the place, and the real mark replaces it in the same frame: no fade,
                // no slide, nothing next to it moves (it is the last in the line).
                // **The normal case says nothing**, as on the iPhone (`ProofRow`: the Direct Play sign is gone): only a title the server converts gets the quiet "Umgewandelt".
                if let mark {
                    mark
                } else if let proof, proof.phase == .settled {
                    if proof.visible, !proof.directPlay, proof.hint != nil { ConvertedMark() }
                } else if let plan {
                    if !plan.isLossless { ConvertedMark() }
                } else if proofWaiting {
                    ConvertedMark()
                        .hidden()
                        .background(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous)
                            .fill(Theme.fontVeryQuiet.opacity(0.15)))
                }
            }
            .transaction { $0.animation = nil }

            // The button row may grow wider than the text's 1000. The cap therefore sits
            // on the text, not on the whole block; once it sat outside and every label
            // was cut off. 36 from the layout. Since `infoHeight` is fixed, the row
            // sits at 490 on **every** detail page.
            // The description under title and facts, above the buttons, in the place it has on Start.
            HeaderInfo(item: item, cut: cutBinding, part: .description) { EmptyView() }
                .padding(.top, Theme.spacingAboveButtons)
            if !directors.isEmpty {
                HStack(alignment: .firstTextBaseline, spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.xs)) {
                    Text("Regie").foregroundStyle(Theme.fontQuiet)
                    Text(verbatim: directors.joined(separator: ", ")).foregroundStyle(Theme.font).lineLimit(1)
                }
                .frame(width: Theme.detailWidth, alignment: .leading)
                .font(Theme.markFont)
                .frame(height: Theme.markHeight, alignment: .leading)
                .padding(.top, Theme.badgesPadding)
            }
            buttons()
                .padding(.top, Theme.spacingAboveButtons)
        }
    }

}

/// "Umgewandelt" in the facts line: the server converts this title (the iPhone's `ProofRow` word).
private struct ConvertedMark: View {
    var body: some View { ProofMark(word: Text("Umgewandelt"), color: Theme.fontQuiet) }
}

// MARK: - Watchlist and watched

/// The watchlist button: **symbol only, no label.**
/// The bookmark is one of the few symbols that stand alone, and filled versus
/// empty states the status. Five labeled pills were too many for a row.
/// "Gesehen" is out of the row entirely and sits in the action panel; see
/// `TitleAction.watchState`. That leaves four targets: Continue, From start,
/// Watchlist, More.
/// **Without a label, the label is mandatory.** For VoiceOver a symbol button
/// is otherwise nameless, hence the explicit name.
struct StateActions: View {
    let model: AppModel
    let item: Item
    @Binding var remembered: Bool
    @Binding var watched: Bool
    @Binding var message: String?
    @Environment(\.watchlistShown) private var watchlistShown

    var body: some View {
        Group {
            // Switched off in Appearance, the bookmark is gone; the favourite itself stays
            // on the server.
            if watchlistShown {
                Button {
                    remembered.toggle()
                    // Toggle at once so the button responds, but revert if the server says
                    // no.
                    Task {
                        if let reason = await model.setWatchlist(item, an: remembered) {
                            remembered.toggle()
                            message = reason
                        }
                    }
                } label: {
                    Image(icon: remembered ? "bookmark.fill" : "bookmark")
                        .font(Theme.button)
                }
                .buttonStyle(.tv(onlySymbol: true, active: remembered))
                .accessibilityLabel(Text("Merkliste"))
                // Filled versus empty symbol is the whole difference; for VoiceOver both
                // read "Merkliste".
                .accessibilityAddTraits(remembered ? [.isButton, .isSelected] : .isButton)
            }
        }
    }
}

// "Gesehen" is not a pill in the button row but in the action panel:
// **placement, not behavior**. The toggle rule requires that it toggles
// at once and the state is the answer; it still does, one level deeper. On a
// TV every focus target in the row counts, and five side by side were too
// many. The entry itself comes from the shared component
// `TitleAction.watchState` in `Sources/Shared/TileMenu.swift`.

// MARK: - Movie page

/// Header with button row, then "Ähnliche Filme", "Extras" and "Besetzung",
/// each row a `Section` as on the home page.
struct DetailView: View {
    let model: AppModel
    let item: Item

    /// The page's data owner, the core's `DetailVm` (`DetailCore`); `nil` when there is no account. Made once per page
    /// identity on the first read (`PageCore`), never in `init`: a re-init would build a new Rust view model each time.
    /// A core warmed when the tile was focused is taken over (`DetailWarm.take` consumes it, so only once).
    @State private var cores = PageCore<DetailCore>()
    private var page: DetailCore? { cores { DetailWarm.take(item.id) ?? DetailCore(app: model, item: item) } }
    @State private var message: String?
    /// The player sits in the frame; see `MainView`.
    @Environment(\.playRequest) private var play
    /// **Where focus returns when a panel closes.**
    /// It used to jump to the main button, the page's initial focus, though the
    /// user stood at the More button or season pill. A panel is not a change of
    /// place but opens above its button; closing it returns to the button
    /// that opened it.
    @FocusState private var atMoreButton: Bool
    /// **Initial focus belongs on the main button.**
    @FocusState private var atPrimaryButton: Bool
    /// **Where focus returns when the player closes.**
    /// The page stays mounted during playback, only `disabled`, which resets
    /// `atPrimaryButton`/`atMoreButton` to `false`; without this memory tvOS lands on the
    /// first tab of the header bar.
    private enum FocusTarget: Equatable { case primaryButton, moreButton, extra(String) }
    /// The extra that was played, so focus returns to it when the player closes.
    @FocusState private var atExtra: String?
    @State private var lastFocus: FocusTarget = .primaryButton

    @State private var prepares = false
    @State private var moreOpen = false
    /// See `PageEntry`: the fade of what is new, and whether the header fades too (not when it continues Home's hero).
    @State private var revealed = false
    @State private var entersWhole: Bool

    @MainActor init(model: AppModel, item: Item) {
        self.model = model
        self.item = item
        _entersWhole = State(initialValue: !PageEntry.fromHomeRoot)
    }

    private var current: Item { page?.item ?? item }
    private var actions: ActionsPart? { page?.model.actions }
    private var bottom: BottomPart? { page?.model.bottom }
    private var actors: [Person] { (bottom?.cast ?? []).map(Person.init(core:)) }
    private var similar: [Item] { model.standIns(bottom?.similar ?? []) }
    private var extras: [Item] { model.standIns(bottom?.extras ?? []) }
    /// The "Part of the collection" rows, as the collection view takes them.
    private var collectionRails: [AppModel.CollectionRailsData] {
        (bottom?.collections ?? []).map { rail in
            let collection = Item(id: rail.id, name: rail.title, type: "BoxSet")
            return (ItemCollection(item: collection, members: []), model.standIns(rail.tiles))
        }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                header
                    .entersWhole(entersWhole, revealed: revealed)

                // **Everything below the header arrives at once**, as on the iPhone: the core
                // answers cast, extras, similar, collections and watchers together
                // (`bottom.ready`) and the page shows them in place, together. It fades in as one piece:
                // on opening (`revealed`) and when the core's answer comes later (the transition).
                Group {
                    if bottom?.ready == true {
                        VStack(alignment: .leading, spacing: 0) {
                            // The iPad's order (BrowseViews): cast, watched by, extras, collection, similar.
                            if !actors.isEmpty {
                                railsSection {
                                    RailTitle(text: "Besetzung")
                                } content: {
                                    CastStrip(model: model, folks: actors, origin: item.name)
                                }
                            }

                            WatchersStrip(model: model, item: item,
                                          fromCore: (bottom?.watchers ?? []).map(Watcher.init(core:)))

                            if !extras.isEmpty {
                                railsSection {
                                    RailTitle(text: "Extras")
                                } content: {
                                    TitleStrip(model: model, items: extras, start: { extra in
                                        launchExtra(extra)
                                    }, looks: Dictionary((bottom?.extras ?? []).map { ($0.id, RustTileLook($0)) },
                                                         uniquingKeysWith: { a, _ in a }),
                                       focus: $atExtra)
                                }
                            }

                            CollectionRail(model: model, title: item, rails: collectionRails)

                            if !similar.isEmpty {
                                railsSection {
                                    RailTitle(text: "Ähnliche Titel")
                                } content: {
                                    TitleStrip(model: model, items: similar,
                                               looks: Dictionary((bottom?.similar ?? []).map { ($0.id, RustTileLook($0)) },
                                                                 uniquingKeysWith: { a, _ in a }))
                                }
                            }
                        }
                        .entersAfterHeader(revealed: revealed, rises: !entersWhole)
                        .transition(.opacity)
                    }
                }
                .animation(Theme.reveal, value: bottom?.ready)
            }
            .padding(.bottom, Theme.completionPadding)
        }
        .scrollIndicators(.hidden)
        // Nothing inside the page animates in on its own: pictures and rows appear in place.
        .arrivesStill()
        // **The side margin is granted once, not twice.** tvOS keeps 80 pt free left and right by
        // itself, and the page adds `Theme.edgePage` (also 80). On each page individually, not on the
        // frame: the `NavigationStack` resets the safe area for its content.
        .ignoresSafeArea()
        // **The whole page background tints to the backdrop**, after `ignoresSafeArea` (see
        // `ImageReason`).
        .imageReason(url: model.landscapeImageURL(for: current, width: 1600)
                        ?? model.headerImageURL(for: current), title: .movie)
        // The tint belongs to the header: it enters with it, or stays when Home's hero already drew it.
        // **Not `entersWhole` here**: the whole page at opacity 0 showed the black window behind it for the moment before the
        // content was ready, so every opening flashed black and the "same place" feel was gone. The ground (tint) stands from the
        // first frame; only the header and the rows below fade in (`entersWhole` above, `entersAfterHeader`).
        .revealsWhenReady($revealed, ready: bottom?.ready == true)
        .defaultFocus($atPrimaryButton, true, priority: .userInitiated)
        .onChange(of: moreOpen) { _, opened in if !opened { atMoreButton = true } }
        .onChange(of: atPrimaryButton) { _, an in if an { lastFocus = .primaryButton } }
        .onChange(of: atMoreButton) { _, an in if an { lastFocus = .moreButton } }
        // See `lastFocus`: the player leaves the same empty focus as an open panel.
        .onChange(of: play.wrappedValue == nil) { before, closed in
            guard closed, before == false else { return }
            focusBack()
        }
        // Same after "Gemeinsam schauen".
        .onChange(of: SharedModel.shared.createFor == nil) { before, toward in
            guard toward, before == false, play.wrappedValue == nil else { return }
            focusBack()
        }
        // **While a panel is open, the rest is not a focus target.**
        // **So is it under the error notice**: the notice covers the rows, and the focus must not sit on one nobody sees (F-445).
        .disabled(moreOpen || devicesOpen || page?.trouble != nil)
        // Under the More button, at its edge; see `PanelAnchor`.
        .panel(under: moreOpen ? "mehr" : nil) {
            ActionPanel(actions: moreActions, opened: $moreOpen)
                .transition(.opacity)
        }
        .panel(under: devicesOpen ? "mehr" : nil) {
            ActionPanel(actions: deviceActions, opened: $devicesOpen)
                .transition(.opacity)
        }
        .onChange(of: devicesOpen) { _, opened in if !opened { atMoreButton = true } }
        .onChange(of: page?.trouble == nil) { before, gone in if gone, !before { focusBack() } }
        .animation(Theme.motion(SwiftlyMotion.menu), value: moreOpen)
        .animation(Theme.motion(SwiftlyMotion.menu), value: devicesOpen)
        .overlay(alignment: .top) {
            if let message {
                SwiftlyToast(text: message) { self.message = nil; page?.model.dismissMessage() }
                    .padding(.top, Theme.edgeTop)
            }
        }
        // Reload after the player: it is a layer above, and `.task` does not run twice.
        .overlay {
            if let trouble = page?.trouble {
                DisturbState(model: model, trouble: trouble, retry: { page?.model.load() })
                    .environment(\.swiftlyStatusTakesFocus, true)
                    .background(Theme.reason)
                    .transition(.opacity)
            }
        }
        .animation(Theme.motion(SwiftlyMotion.leap), value: page?.trouble)
        .onChange(of: model.pagesRefresh) { _, _ in page?.model.refresh() }
        .asksWhenServerSilent(model, silent: page?.model.waitsForServer == true) { page?.model.askAgain() }
        // The core loads the title with its plan, then cast, extras, similar and collections, and keeps
        // the page current. Cancelled (page covered) is not a failure; the task restarts on return.
        .task { await page?.run(app: model) }
        // "Trailer" is listed only where a playable one exists (no browser here: files on the server only).
        .task(id: current.id) { hasTrailer = !(await model.trailerCandidates(for: current, canOpenWeb: false)).isEmpty }
        .onChange(of: actions?.effectSeq) { _, _ in drain() }
        .onChange(of: actions?.message) { _, new in if let new { message = new } }
        .onChange(of: actions?.toggleError) { _, new in if let new { message = new } }
        .onChange(of: model.watchersShown) { _, _ in page?.send(options: model) }
        .onChange(of: PlayOutputs.shared.targets.map(\.id)) { _, _ in page?.send(options: model) }
    }

    /// Backdrop, text and button row.
    /// **One labeled button, the rest are symbols.** "Fortsetzen" or "Abspielen" carries the text,
    /// next to square symbols: back to start, watchlist, more. Each names itself for VoiceOver.
    /// **Long press on the main button (select held): the versions, nothing else**, the default checked; without
    /// several versions it does nothing. A press starts the default at once.
    private var header: some View {
        let watchlist = actions?.favorite ?? false
        let hero = page?.model.hero
        return DetailHeader(model: model, item: current, plan: page?.plan(app: model),
                            proof: actions?.proof,
                            blur: hero?.imageBlurHash,
                            stand: hero?.tileImages.compactMap { URL(string: $0.address) } ?? [],
                            proofWaiting: actions?.proof.phase != .settled,
                            facts: hero?.secondaryLine,
                            directors: hero?.directors ?? [],
                            descriptionCut: $descriptionCut, descriptionOpen: $descriptionOpen) {
            // **The iPad's block, the same parts at the TV size**: the white play button with its triangle, under it the action row (Merken, Gesehen,
            // Mehr) as glyph-over-word fields.
            TVActionBlock {
                Button { launch(page?.pressPlay(), since: nil, picked: nil) } label: {
                    Text(current.resumeFrom != nil ? "Fortsetzen" : "Abspielen")
                }
                .buttonStyle(.play(stretches: false, progress: current.resumeFrom != nil ? actions?.play.progress.map(Double.init) : nil))
                .disabled(prepares)
                .focused($atPrimaryButton)
                .versionMenu(page?.versions() ?? []) { version in
                    launch(page?.pressPlay(pick: version.id), since: nil, picked: version.id)
                }
            } row: {
                HStack(spacing: TVActionBlock<EmptyView, EmptyView>.gap) {
                    // Switched off in Appearance, the bookmark is gone; the favourite itself stays on the server.
                    if model.watchlistShown {
                        SwiftlyButton("Merkliste", glyph: Image(icon: watchlist ? "bookmark.fill" : "bookmark"), selected: watchlist,
                                      style: .icon(on: watchlist, size: .large)) { page?.model.setWatchlist(!watchlist) }
                    }
                    let watched = actions?.watched ?? false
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


    // MARK: Start

    /// Back to the button or episode where the user last stood.
    private func focusBack() {
        switch lastFocus {
        case .primaryButton: atPrimaryButton = true
        case .moreButton: atMoreButton = true
        case .extra(let id): atExtra = id
        }
    }

    /// The core's whole menu, with "Gesehen" (the host's toggle, not in the core's menu) before "Gemeinsam schauen"; the
    /// host runs what only it can.
    @State private var descriptionCut = false
    @State private var hasTrailer = false
    @State private var descriptionOpen = false
    /// The device picker "Woanders abspielen" opens from the "…" panel.
    @State private var devicesOpen = false

    private var moreActions: [TitleAction] {
        guard let page else { return [] }
        let watched = actions?.watched ?? false
        let menu = page.model.moreMenu()
        var actions = TitleAction.withWatched(menu, watched: watched,
                                       toggle: { page.model.setWatched(!watched) }, trailer: hasTrailer ? { page.model.trailer() } : nil,
                                       elsewhere: devices(of: menu).isEmpty ? nil : { devicesOpen = true }) { entry in
            TitleAction(symbol: Self.symbol(of: entry.kind), wording: entry.text) {
                switch entry.kind {
                case .playFromStart: launch(page.model.playFromStart(), since: nil, picked: nil)
                default: page.model.menu(entry.kind)
                }
            }
        }
        // The trailer stays first; a cut description comes right after it (rank order, `TitleActionRank`).
        actions.append(contentsOf: TitleAction.descriptionFirst(cut: descriptionCut, open: { descriptionOpen = true }).map { var a = $0; a.rank = TitleActionRank.description; return a })
        return actions.ranked()
    }

    /// The devices "Woanders abspielen" offers: one row each, by the device's own name.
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
                launch(action, since: nil, picked: nil)
            case .playTrailer(let id):
                PlayRequest.start(Item(id: id, name: current.name), freshValue: true, model: model, prepares: $prepares,
                                  missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                                  play: { play.wrappedValue = $0 })
            case .menu(let kind):
                switch kind {
                case .playOn(let id, _):
                    guard let target = PlayOutputs.shared.targets.compactMap(PlayOutput.init(session:))
                        .first(where: { $0.deviceID == id })
                    else { continue }
                    let title = current
                    Task { await PlayOutputs.shared.play(title, to: target, model: model) }
                case .together:
                    SharedModel.shared.createFor = current
                default:
                    break
                }
            case .stateChanged:
                SeriesCache.shared.forget(current.seriesId ?? current.id)
                model.noteWatchStateChanged()
            case .watchlistChanged:
                model.noteWatchlistChanged()
            case .openWeb, .openDownload:
                break
            }
        }
    }

    /// An extra plays at once.
    private func launchExtra(_ extra: Item) {
        lastFocus = .extra(extra.id)
        PlayRequest.start(extra, since: 0, model: model, prepares: $prepares,
                          missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                          play: { play.wrappedValue = $0 })
    }

    /// What a press on Play (or a menu entry that plays) does, as the core decides it.
    private func launch(_ action: PlayAction?, since: Double?, picked: String?) {
        guard let page, let action else { return }
        switch action {
        case .wait:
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
            if source == nil, !downloaded, let plan = page.plan(app: model) {
                play.wrappedValue = PlayRequest(item: current, plan: plan, startAt: start)
                return
            }
            PlayRequest.start(current, since: start, sourceID: source, model: model, prepares: $prepares,
                              missing: { message = String(localized: "Der Server hat keine Datei zu diesem Titel.") },
                              play: { play.wrappedValue = $0 })
        }
    }
}
