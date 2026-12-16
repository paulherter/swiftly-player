import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// **Search: the keyboard on the left, the hits next to it, live.**
///
/// Whoever types a word sees the hits after every letter and confirms nothing. The remote jumps from
/// the keyboard straight into the hits.
///
/// Deliberately not `.searchable`: on tvOS it brings Apple's own bar with keyboard and placement,
/// which fits neither the top bar nor the flat backdrop, and Android TV has nothing like it. The
/// keyboard is `TVSearchKeyboard`, the same grid on both TVs. The system keyboard only opens for the
/// mic key, because the remote's microphone belongs to it.
///
/// The full reasoning, the focus map and the states are in `Notizen/Mehrserver/TV-SUCHE-ENTWURF.md`.
struct SearchView: View {
    let model: AppModel
    /// Whether the section is currently open. When it turns true, focus goes to the keyboard.
    var active: Bool = false

    init(model: AppModel, active: Bool = false) {
        self.model = model
        self.active = active
        _seerr = State(initialValue: SeerrSearchFlow(model: model))
    }

    @State private var term = ""
    @State private var hit: [Item] = []
    /// What Seerr adds (the merged block): one flow, shared with iPhone and Mac. Its answer joins the page when it arrives.
    @State private var seerr: SeerrSearchFlow

    /// Titles Seerr has that the own server does not (the flow decides; the library's TMDB ids are dropped).
    private var seerrTiles: [SeerrCard] {
        seerr.tiles(known: Set(hit.compactMap { $0.providerIds?["Tmdb"] }))
    }
    /// An answer has arrived since the page was cleared.
    @State private var answered = false
    /// The first answer takes longer than 300 ms. Only then the placeholder shows; before that
    /// nothing flickers between two letters.
    @State private var waited = false
    /// The server did not answer, which is different from "nothing found".
    @State private var disrupted = false
    /// The running search. A new term cancels it, otherwise the answer to "Ga" occasionally
    /// arrived after the one to "Game" and overwrote it.
    @State private var searchRun: Task<Void, Never>?
    @State private var waitRun: Task<Void, Never>?
    /// The next change of the term is searched at once (a press on an earlier search).
    @State private var immediate = false

    /// What was searched for last: the same list as on the iPhone, the rule is in `SearchHistory`.
    /// With a remote every typed word is expensive; one you don't have to type again is worth more here than on a phone.
    @State private var lastRaw = ""
    private var last: [String] { SearchHistory.list(lastRaw) }

    @FocusState private var focused: SearchTarget?
    /// The key pressed last. Coming back from the hits, from the bar or from the speech input, focus
    /// lands here and not on whatever key happens to lie beside the tile.
    @State private var lastKey = SearchView.startKey
    @State private var lastHit: String?

    private let top = "top"

    /// The key focus starts on. `-bereich suche` (debug builds only) starts on "N", the state of the
    /// design picture.
    private static var startKey: String {
        #if DEBUG
        let args = ProcessInfo.processInfo.arguments
        if let i = args.firstIndex(of: "-bereich"), args.indices.contains(i + 1), args[i + 1] == "suche" {
            return "N"
        }
        #endif
        return "A"
    }

    private var screen: SearchScreen {
        SearchScreen.state(term: term, historyCount: last.count,
                           hasHits: !hit.isEmpty || !seerrTiles.isEmpty,
                           answered: answered, disrupted: disrupted, waited: waited)
    }

    private var hitIds: [String] { hit.map { "\($0.id)" } + seerrTiles.map(\.id) }

    var body: some View {
        // Design: keyboard card 80..540, hits and history from 620.
        HStack(alignment: .top, spacing: SearchLayout.historyLeft - Theme.edgePage - SearchLayout.keyboardWidth - SearchLayout.columnTrim) {
            TVSearchKeyboard(term: $term, focus: $focused)
                .focusSection()
                .defaultFocus($focused, .key(lastKey), priority: .userInitiated)
                .padding(.top, Theme.contentTop - Theme.edgeTop)

            results
        }
        .padding(.leading, Theme.edgePage)
        .frame(maxWidth: .infinity, alignment: .leading)
        .focusSection()
        .defaultFocus($focused, .key(lastKey), priority: .userInitiated)
        // Whoever goes to "Search" wants to type, not first navigate to a key. So focus goes to the
        // last key at once.
        //
        // Focus must be handed on, not only assigned. On a section switch this page already exists:
        // it has been in the stack since the first visit and is only faded in. `defaultFocus` applies
        // on appearing, so it no longer works. And a bare assignment fizzles while focus is still in
        // the bar and tvOS has just set it there.
        .task(id: active) {
            guard active else { return }
            historyLoad()
            focused = .key(lastKey)
            // Once more, after tvOS has made its own move.
            try? await Task.sleep(for: .milliseconds(120))
            guard active, !isKey(focused) else { return }
            focused = .key(lastKey)
        }
        .onChange(of: focused) { old, new in
            switch new {
            case .key(let id): lastKey = id
            case .hit(let id): lastHit = id
            default: break
            }
            // Remembered is whoever leaves the keyboard with hits. Search runs while typing; a submit
            // like on the iPhone never happens: one types, sees the hits and goes right. That is
            // the moment something was searched for. "Ga", "Gam" on the way don't count.
            if isKey(old), case .hit = new, !hit.isEmpty {
                historySet(SearchHistory.remember(term, in: lastRaw))
            }
        }
        // One attempt per keystroke, but only the last counts. Every key press changes the term;
        // without a pause and cancellation each one sent a query to server and Seerr and the answers
        // returned in arbitrary order. 250 ms, as on the iPhone. No `.task(id: term)`: it would
        // run again on every return from a detail page and search the same thing once more.
        .onChange(of: term) { _, new in
            searchRun?.cancel()
            guard DisplayRules.searchTermFits(new) else {
                // Below two characters nothing is searched, and the hits give way to the history.
                waitRun?.cancel()
                withAnimation(Theme.reveal) {
                    hit = []
                    seerr.reset()
                    answered = false
                    disrupted = false
                    waited = false
                }
                return
            }
            let now = immediate
            immediate = false
            searchRun = Task {
                if !now { try? await Task.sleep(for: .milliseconds(250)) }
                guard !Task.isCancelled else { return }
                await searching()
            }
        }
        .onDisappear { searchRun?.cancel(); waitRun?.cancel() }
        // Another section: its own page decides the shade (it is shared, `LibraryScroll`).
        .onChange(of: active) { _, now in if !now { LibraryScroll.shared.scrolled = false } }
        // Hits and term belong to the previous account.
        .onChange(of: model.accountSwitch) { _, _ in
            searchRun?.cancel()
            waitRun?.cancel()
            term = ""
            hit = []
            seerr.reset()
            answered = false
            disrupted = false
            waited = false
            lastHit = nil
            historyLoad()
        }
        // Watched/watchlist state changed elsewhere: the tile shouldn't show the old state. Hits stay until new ones arrive.
        .onChange(of: model.listenRefresh) { _, _ in
            guard DisplayRules.searchTermFits(term) else { return }
            searchRun?.cancel()
            searchRun = Task { await searching() }
        }
        .onAppear { historyLoad() }
        .tvFocusGuard("search", key: active)
        // The look's glow behind the **whole page**, centred on the screen like Start, Filme and Merkliste. Hung on the
        // hits column it was centred on that column and stood right of the others'.
        .background(alignment: .top) {
            LookGlowLayer(scrolled: glowScrolled, image: hit.first.flatMap { model.gridTileImageURL($0) } ?? StartGlow.image)
        }
        // The discover rails follow the connection (and are read again when the page opens).
        .task(id: "\(model.seerr.connected)-\(active)") { if active { await seerr.loadDiscover() } }
        .ignoresSafeArea(edges: .horizontal)
        // **The page arrives as one.** The keyboard stood at once and the history faded in after its load, so the
        // field came first and the rest a moment later. Now the whole page waits for its first
        // content (at most a quarter second) and fades in together.
        .opacity(arrived ? 1 : 0)
        .task(id: active) {
            guard active else { arrived = false; return }
            for _ in 0..<5 where screen == .blank { try? await Task.sleep(for: .milliseconds(50)) }
            withAnimation(Theme.reveal) { arrived = true }
        }
    }

    @State private var arrived = false
    @State private var glowScrolled: CGFloat = 0

    private func isKey(_ target: SearchTarget?) -> Bool {
        if case .key = target { return true }
        return false
    }

    // MARK: Results

    /// The right column. It scrolls on its own and ends at the lower edge of the bar.
    private var results: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Color.clear.frame(height: 0).id(top)
                    content
                }
                .frame(width: SearchLayout.resultsWidth, alignment: .leading)
                // The scroll area starts 14 lower than the content should rest (see below).
                .padding(.top, -(topReserve - (Theme.contentTop - Theme.edgeTop)))
                .padding(.bottom, Theme.edgeTop)
                .animation(Theme.reveal, value: screen)
            }
            .frame(width: SearchLayout.resultsWidth)
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
            // The soft shade under the tabs, the one Filme and Serien have (`MainView`, `LibraryScroll`): it
            // shows once the hits have moved under the bar. The scroll area starts below the bar, so the inset
            // counts: at rest the offset is minus the top inset.
            .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.contentInsets.top > 4 } action: { _, now in
                if active { LibraryScroll.shared.scrolled = now }
            }
            // How far the hits have scrolled: the page's glow (drawn behind the whole page, below) goes up with them.
            .onScrollGeometryChange(for: CGFloat.self) { min(max($0.contentOffset.y + $0.contentInsets.top, 0), 300).rounded() } action: { _, new in
                if new != glowScrolled { glowScrolled = new }
            }
            // Safe area, not padding and not `contentMargins`. Padding belongs to the content, which tvOS
            // scrolls away. What decides is how far tvOS pushes on a focus change, and only the scroll
            // area's safe area counts for that. Without it the scroll went just far enough for the tile
            // to be visible, and the block title above vanished under the wordmark.
            //
            // The title is 46 high and 36 above its tiles, and the bar ends at 128: with the system margin
            // (60) the reserve is 150. Less, and the title slips under the bar again when jumping to a
            // block. At rest the content sits 14 higher, at `Theme.contentTop`, level with the keyboard.
            .safeAreaInset(edge: .top) {
                Color.clear.frame(height: topReserve)
            }
            .focusSection()
            // Menu in the hits goes back to the keyboard, not to "Start": every letter has cost work
            // with the remote, and a Menu press must not throw them away. In the keyboard itself the
            // rule of all areas holds (`backStart` in `MainView`), because this handler only runs
            // while focus stands in this column.
            .onExitCommand {
                focused = .key(lastKey)
                withAnimation(Motion.change) { proxy.scrollTo(top, anchor: .top) }
            }
            // A new list while typing starts at the top. Standing in the hits it stays where the
            // tile is (the list then only changes through `listenRefresh`).
            .onChange(of: hitIds) { _, _ in
                guard isKey(focused) else { return }
                withAnimation(Motion.change) { proxy.scrollTo(top, anchor: .top) }
            }
        }
    }

    /// Block title (46) and its distance to the tiles (36).
    private var topReserve: CGFloat { Theme.barBottom - Theme.edgeTop + 46 + Theme.titleSpacing }

    @ViewBuilder
    private var content: some View {
        switch screen {
        case .blank:
            Color.clear.frame(height: 1)

        case .loading:
            // No spinner and no grey grid on the TV: the results fade in when they are there.
            Color.clear.frame(height: 1)

        case .history:
            VStack(alignment: .leading, spacing: Theme.railsSpacing) {
                recent
                discoverRails
            }
            .transition(.opacity)

        case .start:
            if railsShown {
                discoverRails.padding(.top, SwiftlyTokens.TV.Spacing.sm).transition(.opacity)
            } else {
                SwiftlyStatusPage(symbol: "magnifyingglass",
                                  text: "Titel, Serie oder Name. Ab zwei Zeichen wird gesucht.")
                    .frame(width: SearchLayout.resultsWidth)
                    .padding(.top, 240)  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
                    .transition(.opacity)
            }

        case .hits:
            hits.transition(.opacity)

        case .nothing:
            VStack(alignment: .leading, spacing: TVSpec.searchGroupGap) {
                // The way out is the keyboard next to it and the history below. The earlier "try again"
                // button is gone: the same word searched again finds nothing else.
                SwiftlyStatusPage(symbol: "magnifyingglass",
                           title: "Nichts gefunden zu „\(shortened(term))“",
                           text: "Auf deinem Server steht dazu nichts. Manchmal ist es nur ein Buchstabe.")
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(width: SearchLayout.resultsWidth)
                    .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.md)
                if !last.isEmpty { recent }
            }
            .transition(.opacity)

        case .disrupted:
            // Failed is not "nothing found". `search` returns `nil` when the server doesn't answer.
            // Same text as in the library: one cause, one diagnosis. It also replaces old hits, which
            // belong to another word.
            let words = model.rustScreens.searchTrouble.copy(server: model.serverAddress ?? String(localized: "Der Server"))
            SwiftlyStatusPage(
                .offline, symbol: "externaldrive.badge.xmark",
                title: words.title,
                text: words.text,
                primary: ("Erneut versuchen", { searchRun?.cancel(); searchRun = Task { await searching() } }))
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: SearchLayout.resultsWidth)
                .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.md)
                .transition(.opacity)
        }
    }

    /// Long words in the middle, so the head of "Nothing found" stays on two lines.
    private func shortened(_ word: String) -> String {
        let clean = word.trimmingCharacters(in: .whitespaces)
        guard clean.count > 32 else { return clean }
        return String(clean.prefix(14)) + "…" + String(clean.suffix(14))
    }

    // MARK: Hits

    private var columns: [GridItem] {
        Array(repeating: GridItem(.flexible(), spacing: Theme.gridColumn), count: TVSpec.searchColumns)
    }

    /// Block titles only when more than one block stands there; the rule is in the package.
    private var titles: Bool {
        let split = SearchGroups.split(hit, type: { $0.type })
        return SearchGroups.showsTitles(series: split.series.count, films: split.films.count,
                                        requests: seerrTiles.count)
    }

    private var hits: some View {
        let split = SearchGroups.split(hit, type: { $0.type })
        // The tile focus lands on when coming from the keyboard: the last one, if the list still has it,
        // else the first of the first block.
        let ids = hit.map { "\($0.id)" }
        let landing = lastHit.flatMap { ids.contains($0) ? $0 : nil } ?? ids.first
        return VStack(alignment: .leading, spacing: Theme.railsSpacing) {
            block("Serien", split.series)
            block("Filme", split.films)
            if !seerrTiles.isEmpty {
                VStack(alignment: .leading, spacing: Theme.titleSpacing) {
                    if titles { blockTitle(LocalizedStringKey(seerr.found?.blockTitle ?? ""), seerrTiles.count) }
                    LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.latticeRow) {
                        ForEach(seerrTiles) { card in
                            NavigationLink(value: card.route) { SwiftlyTile(card: card, width: Theme.posterWidth) }
                                .buttonStyle(TileStyle())
                                .focused($focused, equals: .hit(card.id))
                        }
                    }
                }
                .transition(.opacity)
            }
        }
        // A new list: same id stays and slides to its place, new ones fade in, old ones fade out.
        .animation(Motion.change, value: hitIds)
        .defaultFocus($focused, landing.map { .hit($0) }, priority: .userInitiated)
    }

    @ViewBuilder
    private func block(_ title: LocalizedStringKey, _ items: [Item]) -> some View {
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: Theme.titleSpacing) {
                if titles { blockTitle(title, items.count) }
                LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.latticeRow) {
                    ForEach(items) { item in
                        NavigationLink(value: item) {
                            SwiftlyTile(image: model.portraitURL(item),
                                         title: item.name,
                                         subline: item.hitInfo,
                                         progress: item.userData?
                                             .playedPercentage.map { $0 / 100 },
                                         mark: DisplayRules.tileMark(
                                            art: item.type,
                                            seasons: item.childCount,
                                            watched: item.userData?.played,
                                            openEpisodes: item.userData?
                                                .unplayedItemCount),
                                         symbolText: item.tileCharacter)
                        }
                        .buttonStyle(TileStyle())
                        .tileMenu(item, model: model)
                        .focused($focused, equals: .hit("\(item.id)"))
                    }
                }
            }
            .transition(.opacity)
        }
    }

    private func blockTitle(_ title: LocalizedStringKey, _ count: Int) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text(title)
                .font(Theme.rail)
                .foregroundStyle(Theme.font)
            CountMark(count: count)
            Spacer(minLength: 0)
        }
    }

    // MARK: Discover rails (empty search)

    /// Seerr's trending / popular / coming-soon rails; the flow is the one iPhone and Mac use, nothing is drawn
    /// while Seerr is not connected or has nothing.
    private var railsShown: Bool {
        seerr.ready && seerr.rails?.load == .content && !(seerr.rails?.rails.isEmpty ?? true)
    }

    @ViewBuilder
    private var discoverRails: some View {
        if railsShown, let rails = seerr.rails {
            VStack(alignment: .leading, spacing: Theme.railsSpacing - Theme.railsPadding) {
                ForEach(rails.rails, id: \.id) { rail in
                    VStack(alignment: .leading, spacing: Theme.titleSpacing - Theme.railsPadding) {
                        Text(verbatim: rail.title)
                            .font(Theme.rail)
                            .tracking(Theme.lockRail)
                            .foregroundStyle(Theme.font)
                        // The surface may not clip: the focused tile grows beyond its layout size.
                        ScrollView(.horizontal) {
                            LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                                ForEach(rail.tiles) { card in railTile(card) }
                            }
                        }
                        .padding(.vertical, Theme.railsPadding)
                        .scrollClipDisabled()
                        .scrollIndicators(.hidden)
                    }
                }
            }
            .focusSection()
        }
    }

    /// A title the own server has is a normal poster that opens its normal page; every other one is a Seerr tile.
    @ViewBuilder
    private func railTile(_ card: SeerrCard) -> some View {
        if case .title(let item)? = seerr.own[card.id] {
            NavigationLink(value: item) {
                SwiftlyTile(image: model.portraitURL(item), title: item.name, subline: item.hitInfo,
                            progress: item.userData?.playedPercentage.map { $0 / 100 },
                            mark: DisplayRules.tileMark(art: item.type, seasons: item.childCount,
                                                        watched: item.userData?.played,
                                                        openEpisodes: item.userData?.unplayedItemCount),
                            symbolText: item.tileCharacter)
            }
            .buttonStyle(TileStyle())
        } else {
            NavigationLink(value: card.route) { SwiftlyTile(card: card, width: Theme.posterWidth) }
                .buttonStyle(TileStyle())
        }
    }

    // MARK: History

    /// What was searched for last: a card, one row per term, like on the iPhone.
    ///
    /// A press puts the word into the field and searches at once.
    ///
    /// "Clear history" is the last row, not a button above the card on the right as on the
    /// iPhone: a press down landed on "Clear" first instead of the first term, and a second press
    /// would have emptied the list.
    private var recent: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Design: 44/700 on the bare background, 24 above the group.
            Text("Zuletzt gesucht")
                .font(Theme.rail)
                .tracking(Theme.lockRail)
                .foregroundStyle(Theme.font)
                .padding(.bottom, SwiftlyTokens.TV.Spacing.md)
            VStack(alignment: .leading, spacing: 0) {
                ForEach(last, id: \.self) { word in
                    Button {
                        historySet(SearchHistory.remember(word, in: lastRaw))
                        immediate = true
                        term = word
                        focused = .key(lastKey)
                    } label: {
                        HStack(spacing: SettingsLook.rowGap) {
                            historySymbol("clock.arrow.circlepath")
                            // Typed, so not a catalog text.
                            Text(verbatim: word)
                                .lineLimit(1)
                        }
                    }
                    .buttonStyle(SwiftlyRowTVStyle(.settings(inset: SettingsLook.groupInset)))
                    .focused($focused, equals: .recent(word))
                    SeparatorLine()
                }
                Button {
                    historySet("")
                    focused = .key(lastKey)
                } label: {
                    HStack(spacing: SettingsLook.rowGap) {
                        historySymbol("trash")
                        Text("Verlauf löschen")
                    }
                }
                .buttonStyle(SwiftlyRowTVStyle(.settings(inset: SettingsLook.groupInset)))
            }
            .padding(.horizontal, SettingsLook.groupInset)
            .background(Theme.groupsArea, in: RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
            // The rows are the settings rows of the design: 84, white surface over the group in focus.
            .environment(\.settingsLook, true)
        }
        .frame(width: SearchLayout.historyWidth, alignment: .leading)
        // Measured on the simulator: the heading's cap top sat 27 lower than the design's 236.
        .padding(.top, -SearchLayout.historyTrim)
    }

    /// The 40 symbol in its 52 column, as in a settings row.
    private func historySymbol(_ name: String) -> some View {
        Image(icon: name, size: TVSpec.rowSymbol)
            .font(.app(size: TVSpec.rowSymbol))
            .frame(width: TVSpec.rowSymbolColumn)
            .accessibilityHidden(true)
    }

    private func historyLoad() {
        #if DEBUG
        // `-suchverlauf winnie,olivia` seeds the history, so the design's right column can be shown.
        let args = ProcessInfo.processInfo.arguments
        if let i = args.firstIndex(of: "-suchverlauf"), args.indices.contains(i + 1) {
            lastRaw = args[i + 1].split(separator: ",").map { String($0) }.joined(separator: "\n")
            return
        }
        #endif
        lastRaw = SearchHistoryStore.load(account: model.session?.accountKey)
    }

    private func historySet(_ new: String) {
        lastRaw = new
        SearchHistoryStore.save(new, account: model.session?.accountKey)
    }

    // MARK: Searching

    // A hit's subline comes from `Item.hitInfo` in the package, the same rule as on
    // iPhone, iPad, Mac and Android ("Movie · 2008", with season count for series).

    private func searching() async {
        let word = term.trimmingCharacters(in: .whitespaces)
        // The same threshold as everywhere; the rule is in `DisplayRules`.
        guard DisplayRules.searchTermFits(word) else { return }
        // The placeholder only after 300 ms, and only while nothing at all is on screen. Old hits stay
        // untouched until the new ones are in: no dimming, no sign, no flicker per letter.
        waitRun?.cancel()
        if hit.isEmpty, seerrTiles.isEmpty, !answered {
            waitRun = Task {
                try? await Task.sleep(for: .milliseconds(300))
                guard !Task.isCancelled else { return }
                waited = true
            }
        }
        // Side by side, not one after the other. Seerr is an extra; if nothing comes from there or
        // it comes late, what the own server has still shows at once.
        #if canImport(SwiftlyCore)
        // The Rust core debounces nothing here (this view waits itself) but is the only search of a session it serves.
        async let ownOnes = model.coreServes ? model.searchRust(word) : model.search(word)
        #else
        async let ownOnes = model.search(word)
        #endif
        async let foreignOnes: Void = seerr.search(word)
        let (a, _) = await (ownOnes, foreignOnes)
        // Overtaken: a newer term is already searching.
        guard !Task.isCancelled else { return }
        waitRun?.cancel()
        withAnimation(Motion.change) {
            // `nil` means failed, not empty.
            disrupted = a == nil
            // Without double IDs: a `ForEach` assigns by id, and the server occasionally returns the same title twice.
            hit = ListRules.withoutDouble(a ?? [])
            answered = true
            waited = false
        }
    }
}
