import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// Search. No `.searchable`: on the Mac it brings its own bar, corners and
/// material. Same field as the sign-in screen, just wider.
struct SearchView: View {
    let model: AppModel

    init(model: AppModel) {
        self.model = model
        _seerr = State(initialValue: SeerrSearchFlow(model: model))
    }

    @Environment(Navigator.self) private var navigator
    @Environment(\.section) private var section

    #if DEBUG
    @State private var term = WindowOffPull.searchTerm ?? ""
    #else
    @State private var term = ""
    #endif
    @State private var headerState = HeaderState()
    /// An account switch is in progress: content holds still, then appears staggered.
    @State private var change = false
    @State private var hit: [Item] = []
    /// What Seerr adds: rails on the empty page, the merged block, the offline box. Its own object and task, so
    /// what the own server has shows at once even if Seerr answers late or not at all.
    @State private var seerr: SeerrSearchFlow
    @State private var searched = false
    /// What the Rust core says for the tiles of this search (`AppModel.coreServes`), by title id.
    @State private var looks: [String: RustTileLook] = [:]
    /// The last search term; the empty-state text names this term, not whatever is
    /// currently in the field.
    @State private var searchedHandle = ""
    /// **`nil` means failed, `[]` means nothing found.** `model.search` returns the two
    /// separately; `a ?? []` here turned a network error into "nothing found".
    @State private var disrupted = false
    /// A request is running: show the grid placeholder instead of a spinner.
    @State private var loads = false
    @State private var box = MacSearchBox.shared

    /// **Recent searches.** Stored on the device, not on the server: the list is a
    /// convenience, not part of the account.
    ///
    /// Recorded on submit, not while typing: typing "Ga", "Gam", "Game" is one search,
    /// not three. The rule lives in `SearchHistory`; TV and iPhone show the same list.
    ///
    /// **Per account**, like iPhone and Apple TV (`SearchHistoryStore`): the first read of an account takes over
    /// the old shared list once, so nothing is lost.
    @State private var lastRaw = ""

    private var last: [String] { SearchHistory.list(lastRaw) }

    private func historyLoad() {
        lastRaw = SearchHistoryStore.load(account: model.session?.accountKey)
    }

    private func historySet(_ new: String) {
        lastRaw = new
        SearchHistoryStore.save(new, account: model.session?.accountKey)
    }

    /// "Zuletzt gesucht": the iPhone list. Plain rows under the heading, no card: the
    /// card made a convenience look like a settings group.
    private var recent: some View {
        VStack(alignment: .leading, spacing: 0) {
            RecentSearchesHeader(title: { category("Zuletzt gesucht") }, clear: { historySet("") })

            ForEach(Array(last.enumerated()), id: \.offset) { spot, word in
                Button { term = word } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        Image(icon: "clock.arrow.circlepath")
                            .font(Theme.body)
                            .foregroundStyle(Theme.font)
                            .frame(width: 20)
                            .accessibilityHidden(true)
                        Text(verbatim: word)
                            .growing(15, .semibold)
                            .foregroundStyle(Theme.font)
                            .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
                if spot < last.count - 1 {
                    SwiftlySheetLine().padding(.leading, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm)
                }
            }
        }
        .frame(maxWidth: Theme.readWidth, alignment: .leading)
    }

    /// The heading of every search block, the iPhone's level: section size, white.
    private func category(_ text: LocalizedStringKey) -> some View {
        Text(text)
            .font(Theme.section)
            .tracking(Theme.lockSection)
            .foregroundStyle(Theme.font)
    }

    private func category(verbatim text: String) -> some View {
        Text(verbatim: text)
            .font(Theme.section)
            .tracking(Theme.lockSection)
            .foregroundStyle(Theme.font)
    }

    /// **Hits grouped by kind, as on iPhone**: Serien, Filme, Folgen, Weiteres. One
    /// mixed grid made the reader check each tile for what it is.
    @ViewBuilder
    private func group(_ label: LocalizedStringKey, _ entries: [Item]) -> some View {
        if !entries.isEmpty {
            // Group title 22/700, margin 30 0 12 (design).
            Text(label)
                .font(Theme.section)
                .tracking(-0.2)
                .foregroundStyle(Theme.font)
                .padding(.top, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm)
                .padding(.bottom, SwiftlyTokens.Spacing.md)
            LazyVGrid(columns: columns, alignment: .leading, spacing: SwiftlyTokens.Spacing.page) {
                ForEach(entries, id: \.id) { entryRecord in
                    Button { navigator.openIt(.title(entryRecord), in: section) } label: {
                        SwiftlyTile(searchModel: model, entry: entryRecord, look: looks[entryRecord.id])
                    }
                    .buttonStyle(Theme.PressButton())
                    .tileMenu(entryRecord, model: model)
                }
            }
        }
    }

    /// Retry: same term, new attempt. Otherwise the user would have to append a
    /// character and delete it again.
    private func stillInTimes() {
        let word = term
        term = ""
        Task { @MainActor in term = word }
    }

    private var columns: [GridItem] {
        [GridItem(.adaptive(minimum: 120, maximum: 120), spacing: SwiftlyTokens.Spacing.lg, alignment: .topLeading)]
    }

    /// The Seerr tiles keep the shared tile size.
    private var seerrColumns: [GridItem] {
        [GridItem(.adaptive(minimum: Theme.tileWidth, maximum: Theme.tileWidth),
                  spacing: Theme.tileSpacing, alignment: .topLeading)]
    }


    // MARK: Seerr part of the results

    /// What the library found by TMDB id is not drawn twice among the Seerr tiles.
    private var knownTmdb: Set<String> { Set(hit.compactMap { $0.providerIds?["Tmdb"] }) }
    private var seerrTiles: [SeerrCard] { seerr.tiles(known: knownTmdb) }
    private var seerrShows: Bool { seerr.shows(known: knownTmdb) }

    /// "Auch nicht bei Seerr." (the core's line) only when Seerr really answered with nothing.
    private var nothingText: LocalizedStringKey {
        if let line = seerr.nothingLine { return "\(line) Manchmal ist es nur ein Buchstabe." }
        return "Auf deinem Server steht dazu nichts. Manchmal ist es nur ein Buchstabe."
    }

    /// People and collections of the own library that Seerr found: they open the library's own page.
    @ViewBuilder
    private var ownPeopleAndCollections: some View {
        let people = seerr.ownPeople
        if !people.isEmpty {
            category(verbatim: seerr.groupTitle(.people)).padding(.top, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm).padding(.bottom, SwiftlyTokens.Spacing.md)
            PagingRail(margin: 0, widthJePiece: 84 + 18, imageHeight: 84) {
                ForEach(people, id: \.card.id) { pair in
                    Button { navigator.openIt(.person(pair.person, origin: nil), in: section) } label: {
                        HeaderImage(name: pair.card.title, role: nil, image: pair.card.poster.flatMap { URL(string: $0) })
                    }
                    .buttonStyle(Theme.PressButton())
                }
            }
        }
        let collections = seerr.ownCollections
        if !collections.isEmpty {
            category(verbatim: seerr.groupTitle(.collections)).padding(.top, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm).padding(.bottom, SwiftlyTokens.Spacing.md)
            LazyVGrid(columns: columns, alignment: .leading, spacing: SwiftlyTokens.Spacing.page) {
                ForEach(collections, id: \.id) { item in
                    Button { navigator.openIt(.title(item), in: section) } label: {
                        SwiftlyTile(searchModel: model, entry: item, look: nil)
                    }
                    .buttonStyle(Theme.PressButton())
                }
            }
        }
    }

    /// **One calm box, one way out.** The library results are fine, so the box says so; the button asks Seerr again.
    private var offlineBox: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            // The iPad's state line (one part, glyph and text on one left edge).
            SwiftlyNotice(line: String(localized: "Seerr antwortet gerade nicht. Deine Bibliothek läuft normal."),
                          glyph: Image(icon: "wifi.slash", size: 15))
                .appParts()
                .frame(maxWidth: Theme.formWidth, alignment: .leading)
            Button("Erneut versuchen") { stillInTimes() }
                .buttonStyle(.secondary())
        }
        .padding(.top, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm)
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                // No title and no field of its own (iPad element-18): the live field stands in the window's top row
                // (`MacTopSearchField`), where the other root pages have theirs.

                // With nothing in the field: where the user left off. A click searches it again.
                if term.isEmpty {
                    // No hint line when there is no history: the field says what it is for.
                    if !last.isEmpty { recent }
                    // Rails only when Seerr works; without it the page is what it always was.
                    MacSeerrRails(model: model, flow: seerr)
                }

                if loads, hit.isEmpty, !seerrShows {
                    // **No spinner.** The grid is already shown in its final shape and is cross-faded
                    // as soon as the results arrive, as on iPhone and TV.
                    GridPlaceholder(columns: 6, rails: 2)
                        .padding(.top, SwiftlyTokens.Spacing.xl)
                        .transition(.opacity)
                        .allowsHitTesting(false)
                } else if !hit.isEmpty {
                    VStack(alignment: .leading, spacing: 0) {
                        group("Serien", hit.filter { $0.type == "Series" })
                        group("Filme", hit.filter { $0.type == "Movie" })
                        group("Folgen", hit.filter { $0.type == "Episode" })
                        group("Weiteres", hit.filter {
                            !["Series", "Movie", "Episode"].contains($0.type ?? "")
                        })
                    }
                } else if searched, disrupted, !term.isEmpty, !seerrShows {
                    // Same text as in the library, including the server address: one cause, one
                    // diagnosis.
                    let words = model.rustScreens.searchTrouble.copy(server: model.serverAddress ?? String(localized: "Der Server"))
                    SwiftlyStatusPage(
                        .offline, symbol: "externaldrive.badge.xmark",
                        title: words.title,
                        text: words.text,
                        primary: ("Erneut versuchen", { stillInTimes() }))
                        .padding(.top, SwiftlyTokens.Size.desktopHeaderGapWide)
                } else if searched, !term.isEmpty, !seerrShows {
                    // **Both empty, not just the library.** With `hit.isEmpty` here, this branch
                    // would win as soon as the own server has nothing, and the Seerr block below would
                    // never be reached, which is exactly the case the integration exists for.
                    // Wording and symbol match iPhone: the search says what it found nothing for, and
                    // the second sentence softens it.
                    SwiftlyStatusPage(symbol: "magnifyingglass",
                                title: "Nichts gefunden zu \u{201E}\(searchedHandle)\u{201C}",
                                text: nothingText)
                        .padding(.top, SwiftlyTokens.Size.desktopHeaderGapWide)
                    if seerr.offline { offlineBox }
                }

                ownPeopleAndCollections

                if seerr.offline, seerrShows || !hit.isEmpty { offlineBox }

                let outside = seerrTiles
                if !outside.isEmpty {
                    HStack(alignment: .firstTextBaseline) {
                        // The core's wording: it says which way the request goes.
                        category(verbatim: seerr.found?.blockTitle ?? "")
                        Spacer(minLength: 8)
                        CountMark(count: outside.count)
                    }
                    .padding(.top, hit.isEmpty ? 30 : 40)

                    LazyVGrid(columns: seerrColumns, alignment: .leading, spacing: SwiftlyTokens.Spacing.page) {
                        ForEach(outside) { card in
                            Button { navigator.openIt(.seerrTitle(card.route), in: section) } label: {
                                SwiftlyTile(card: card, width: Theme.tileWidth)
                            }
                            .buttonStyle(Theme.PressButton())
                        }
                    }
                    .padding(.top, SwiftlyTokens.Spacing.lg)
                }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.rootContentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        // The look's glow, the same on every main page; without a look it takes Start's first picture, as on iPad.
        .lookGlow(image: StartGlow.image)
        .scrollIndicators(.never)
        // ‹ › and, once scrolled, the page name, as on every main page.
        .overlay(alignment: .top) {
            StateBar(title: "Suche", state: headerState)
        }
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, new in
            headerState.offset = new
        }
        .accountSwitchFade(model: model, ready: true, change: $change)
        // Term and results belong to the previous account.
        .onChange(of: model.accountSwitch) { _, _ in
            term = ""; hit = []; seerr.reset()
            historyLoad()
            searched = false; disrupted = false; loads = false
        }
        // **The milky bar at the top edge.** macOS 26 adds it over every scroll view by
        // itself; it is not in our code. Over the image it was barely visible, on a plain
        // background to the left it showed as a bar. Anything the framework adds unasked
        // has to be switched off just like anything we add ourselves.
        .pagesScroll()
        .onAppear { box.focusTick += 1; historyLoad(); if box.term.isEmpty { box.term = term } else { term = box.term } }
        .onChange(of: box.term) { _, new in if term != new { term = new } }
        .onChange(of: term) { _, new in if box.term != new { box.term = new } }
        .onChange(of: box.submits) { _, _ in historySet(SearchHistory.remember(term, in: lastRaw)) }
        // The rails of the empty page: read when the page opens and when Seerr is connected or removed.
        .task(id: model.seerr.connected) { await seerr.loadDiscover() }
        .task(id: "\(term)|\(model.listenRefresh)") {
            // **The rule comes from the package, not from here.** This used to be
            // `term.count > 1`: same result but without trimming, so a space plus one letter
            // triggered a request on the Mac but not on iPhone, and the threshold would have
            // been changed in one place only.
            guard DisplayRules.searchTermFits(term) else {
                hit = []; seerr.reset(); searched = false
                disrupted = false; loads = false; return
            }
            #if canImport(SwiftlyCore)
            // The Rust core debounces and searches (`AppModel.coreServes`); the extra search keeps its
            // own 0.3 s wait, as on iPhone.
            if model.coreServes {
                loads = true
                let clean = term.trimmingCharacters(in: .whitespacesAndNewlines)
                async let foreignRust: Void = {
                    try? await Task.sleep(for: .milliseconds(300))
                    guard !Task.isCancelled else { return }
                    await seerr.search(clean)
                }()
                var found: [String: RustTileLook] = [:]
                let rustHits = await model.rustScreens.hits(clean, session: model.session, looks: &found)
                guard !Task.isCancelled else { return }
                // The core is the only search of this session: its failure is the server out of reach.
                disrupted = rustHits == nil
                looks = found
                hit = ListRules.withoutDouble(rustHits ?? [])
                searchedHandle = clean
                if !hit.isEmpty { searched = true }
                await foreignRust
                guard !Task.isCancelled else { return }
                searched = true
                loads = false
                return
            }
            #endif
            // Debounce instead of querying on every keystroke.
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            loads = true
            // **Own server first, Seerr after.** Seerr is an extra; whatever the own server
            // has appears immediately. The term is sent trimmed.
            let clean = term.trimmingCharacters(in: .whitespacesAndNewlines)
            async let foreignOnes: Void = seerr.search(clean)
            let a = await model.search(clean)
            // A cancelled run writes nothing, otherwise "server unreachable" or an empty area
            // would flash up for a moment.
            guard !Task.isCancelled else { return }
            // Drop duplicate ids before they go into a `ForEach`.
            disrupted = a == nil
            hit = ListRules.withoutDouble(a ?? [])
            searchedHandle = clean
            if !hit.isEmpty { searched = true }
            await foreignOnes
            guard !Task.isCancelled else { return }
            searched = true
            loads = false
        }
        .onReceive(NotificationCenter.default.publisher(for: CommandPost.name)) { post in
            if CommandPost.receive(post) == .search { box.focusTick += 1 }
        }
    }
}
