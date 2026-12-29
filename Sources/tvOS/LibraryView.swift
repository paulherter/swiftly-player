import JellyfinKit
import SwiftlyDesign
import SwiftUI
import UIKit
import SwiftlyDesign

/// A library as a grid: seven columns at 1920 pt.
///
/// One row of chips, not two. Sorting used to be a second chip set, but four
/// chips where exactly one is always on is a choice, not a filter, and two
/// rows of identical-looking capsules with different meanings cluttered the page.
///
/// Now: the library capsule first (only with two or more), then filter and
/// sorting as one capsule each with an icon, the count on the right. This
/// matches the iPhone pills (`ValuePill`). Each capsule shows its current
/// value and opens its choice in place.
///
/// No filter chips: the iPhone uses a button that names the filter and opens
/// a sheet, and the tvOS chip row was replaced to match.
///
/// No header block: home and detail pages show title, facts and description
/// of one title. A library shows a collection, so there is nothing for a
/// hero image to carry. The backdrop is described at `reasonAudio`.
struct LibraryView: View {
    let model: AppModel
    /// Either by kind ("movies", "tvshows") from the top bar ...
    var art: String?
    /// ... or as a named library via the jump path ...
    var library: Item?
    /// ... or as a collection. A collection page is a library page, as on the iPhone
    /// (`CollectionView`): name, filter and sorting, grid. It sorts by year ascending
    /// (``Regalquelle/richtung(_:)``) so a series reads in order. Nothing is
    /// remembered: a collection is a look into a series, not a place to return to.
    var collection: Item?
    var filter: [LibraryFilter] = LibraryFilter.allCases
    @Environment(\.watchlistShown) private var watchlistShown

    /// What the filter panel offers: without the watchlist when it is switched off.
    private var offeredFilter: [LibraryFilter] {
        LibraryFilter.offered(filter, watchlist: watchlistShown)
    }

    /// Paging, filtering and sorting live in `LibraryModel`, shared with the iPhone version.
    @State private var state: LibraryModel
    /// Which panel is open (at most one). The same id tells on close which capsule gets focus back.
    @State private var openPanel: Panel?
    /// What the first capsule selected: "All", "Collections", then the libraries, like the
    /// iPhone title menu. The rule is in ``SectionOffering``. Only when the view
    /// came in by kind; via the jump path the library is named and there is nothing to choose.
    @State private var choice: SectionSelection = .all
    /// What was loaded from last. If the source changes under the same choice
    /// (a mixed library arrives later), it reloads.
    @State private var loadedSource: String?
    @FocusState private var atTrigger: Panel?

    private enum Panel: Hashable {
        case library, filter, sorting

        /// Name of the button the panel hangs from; see `PanelAnchor`.
        var firer: String {
            switch self {
            case .library: "bibliothek"
            case .filter:     "filter"
            case .sorting: "sortierung"
            }
        }
    }
    /// Which tile has focus and which had it last, like `lastAtTitle` in `HomeView`.
    /// `atTitle` becomes `nil` when a detail page opens; `lastAtTitle` keeps the title.
    @FocusState private var atTitle: String?
    /// The letter strip: where to scroll, which titles are on screen, and the letter of the
    /// topmost one.
    @State private var jump: ScrollJump?
    @State private var onScreen = OnScreenTiles()
    @State private var topLetter: String?
    /// The jump under way; walking the letters quickly drops the older ones.
    @State private var jumpTask: Task<Void, Never>?
    @State private var lastAtTitle: String?
    /// True while the system's fast-scroll bar holds focus (issue #96): the alphabet rail steps aside meanwhile.
    @State private var systemBarShown = false
    #if DEBUG
    @State private var debugDone = false
    @State private var debugScroll = ScrollPosition()
    #endif
    /// Sorting or filter changed and the response is pending: the grid keeps the old order, dimmed.
    @State private var switchedOver = false

    /// The storage name is fixed at creation; see `LibraryModel`. A named library
    /// remembers its own sorting, a kind remembers its kind's.
    init(model: AppModel, art: String? = nil, library: Item? = nil,
         collection: Item? = nil,
         filter: [LibraryFilter] = LibraryFilter.allCases) {
        self.model = model
        self.art = art
        self.library = library
        self.collection = collection
        // For series, the same sentence as on the series library.
        self.filter = collection != nil && art == "tvshows"
            ? [.all, .begun, .watchlist] : filter
        let state = LibraryModel(rememberName: collection == nil ? (library?.id ?? art) : nil)
        if collection != nil { state.sorting = coreCollectionPageSorting() }
        _state = State(initialValue: state)
    }
    @Environment(\.panelOpen) private var panelOpen

    private var columns: [GridItem] {
        Array(repeating: GridItem(.fixed(Theme.posterWidth), spacing: Theme.gridColumn),
              count: Theme.gridColumns)
    }

    var body: some View {
        ZStack {
            if state.loads, !listChoice {
                // No spinner: the grid already has its shape and is cross-faded once the titles arrive.
                // No grey grid while loading: the titles fade in when they are there.
                Color.clear
                    .padding(.horizontal, Theme.edgePage)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .padding(.top, Theme.gridTop)
                    .transition(.opacity)
            } else {
                ScrollViewReader { reader in
                ScrollView {
                    VStack(alignment: .leading, spacing: collection == nil && library == nil ? Theme.listChipGap : Theme.capsuleRailPadding) {
                        if let collection {
                            // The name comes from the server and is not translated, like the genre page title.
                            RailTitle(name: collection.name)
                                .padding(.horizontal, Theme.edgePage)
                        }
                        chipRail

                        if choice == .collections {
                            // The list is already in memory: "Collections" only appears in the panel if there are any.
                            collectionGrid
                        } else if choice == .playlists {
                            playlistGrid
                        } else if state.items.isEmpty {
                            empty
                        } else {
                            lattice
                                .opacity(switchedOver ? 0.4 : 1)
                                .animation(Theme.reveal, value: switchedOver)
                            // **A failed "load more" is not an end** (as on iPhone): without this the
                            // list simply stopped, as if the library had no more titles.
                            if state.stillMorePresent, state.loadMoreFailed {
                                Button("Erneut versuchen") { Task { await loadMore() } }
                                    .frame(maxWidth: .infinity)
                                    .padding(.top, SwiftlyTokens.TV.Spacing.xs)
                            }
                        }
                    }
                    // The capsule row starts at `Theme.listTop`, minus the top safe area where the scroll area begins.
                    // The collection page carries its name above and so starts like the genre page.
                    .padding(.top, collection != nil
                             ? Theme.headerOffsetDetail + 40 - Theme.edgeTop
                             : library == nil
                             ? Theme.listTop - Theme.edgeTop
                             : Theme.edgeTop)
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                    // The system's focus fast-scroll bar is no scroll indicator at all: it belongs to the scroll view and
                    // `indexDisplayMode` controls it, so the content asks UIKit directly while the alphabet rail stands.
                    .background(FastScrollBarSwitch(hidden: shownAlphabet != nil, systemBarShown: $systemBarShown))
                }
                // `.hidden` still lets tvOS show its fast-scrolling rail on an accelerated swipe, right over the
                // alphabet rail (GitHub #96); `.never` keeps the right edge for the alphabet alone.
                .scrollIndicators(shownAlphabet == nil ? .hidden : .never)
                #if DEBUG
                .scrollPosition($debugScroll)
                #endif
                // The soft shade under the tabs shows as soon as the grid has moved under them (it waited for 40 pt
                // and the first rows ran bright under the bar, issue #45).
                // **Not "any scroll at all".** With focus on the filter chips the page rests 40 pt down (the focus engine keeps
                // the chip row in view), so a 4 pt threshold left the veil on at the top of the page for good and it hid the
                // glow there (measured in the sim: offset 40 after every return to the top). The veil comes once the chip row
                // reaches the tabs.
                .shadesTabs(library == nil && collection == nil ? (art == "movies" ? .movies : .seriesList) : nil)
                // The look's glow, the same on every main page; goes up with the content.
                // Like the phone: the colour of the first picture, not a cover image.
                .lookGlow(image: state.items.first.flatMap { model.gridTileImageURL($0) })
                // Back means: onto the title that was open. Without a preference tvOS picks a tile
                // itself at the top of the visible area, one or two rows above the opened title.
                // Same solution as `HomeView`: remember the title, `userInitiated` overrides the
                // system choice. On first open nothing is remembered and system focus stays.
                .defaultFocus($atTitle, lastAtTitle,
                              priority: lastAtTitle == nil ? .automatic : .userInitiated)
                .onChange(of: atTitle) { _, now in
                    if let now { lastAtTitle = now }
                }
                // Not moved sideways (``ScrollJump/anchor``); a short glide per letter.
                .onChange(of: jump) { _, new in
                    guard let new, let index = state.items.firstIndex(where: { $0.id == new.id })
                    else { return }
                    let anchor = ScrollJump.anchor(index: index, columns: Theme.gridColumns,
                                                   leading: Theme.edgePage, trailing: Theme.edgePage,
                                                   usable: Theme.screenWidth - 2 * Theme.edgePage,
                                                   spacing: Theme.gridColumn)
                    withAnimation(Motion.select) { reader.scrollTo(new.id, anchor: anchor) }
                }
                }
            }
        }
        // In the right margin, beside the grid; the 80 pt margin already fits it.
        .overlay(alignment: .trailing) {
            if let alphabet = shownAlphabet, !systemBarShown {
                TVAlphabetRail(index: alphabet, current: focusedLetter ?? topLetter,
                               preview: { letter in jumpTo(letter, focus: false) },
                               choose: { letter in jumpTo(letter, focus: true) })
                    .padding(.trailing, -32)
                    .padding(.top, 330 - Theme.edgeTop - 5)  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                    // **It just appears**, like the grid beside it. It arrives after the
                    // items (the task below), inside whatever animation the page is running,
                    // and slid in from the far right (round 3 on the device).
                    .transition(.identity)
            }
        }
        .transaction(value: shownAlphabet == nil) { $0.animation = nil }
        .task(id: "\(state.identifier)|\(source?.key ?? "")|\(model.accountSwitch)|\(model.alphabetShown)") {
            guard model.alphabetShown, !listChoice else { return }
            await state.loadAlphabet(model, from: source)
        }
        // A different list: the remembered title no longer belongs to it.
        .onChange(of: state.identifier) { lastAtTitle = nil; switchedOver = true }
        .onChange(of: choice) { lastAtTitle = nil }
        // A filter the panel no longer offers (the watchlist, switched off) must not keep
        // narrowing the grid with no entry left to undo it.
        .task(id: offeredFilter) {
            let kept = state.filter.kept(in: offeredFilter)
            if kept != state.filter { state.filter = kept }
        }
        // Collections and mixed libraries arrive later (from `offeringLoad()`). If that changes
        // what "All" reads or what may be selected, reload.
        .onChange(of: offeringId) { _, _ in
            guard overGenre else { return }
            let new = model.sectionSelection(art: art ?? "")
            guard new != choice || source?.key != loadedSource else { return }
            choice = new
            Task { await load() }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(reasonAudio.ignoresSafeArea())
        // Side margin: see `HomeView`. The system margin is dropped so `edgePage` does not double it.
        .ignoresSafeArea(edges: .horizontal)
        // Nothing behind the open panel is focusable; see the detail pages, same bug there.
        .disabled(openPanel != nil)
        // Below its trigger, at its edge; see `PanelAnchor`.
        //
        // Two overlays with fixed offsets (`Theme.edgePage` sideways, `Theme.erstesEnde + 16`
        // down) were meant from the image edge, but an overlay is measured from the safe
        // area (80 pt sideways, 60 pt up). Measured in the simulator, both were off by exactly
        // the safe margin.
        .panel(under: openPanel?.firer) {
            ActionPanel(actions: panelContent.actions,
                           opened: panelBinding,
                           selected: panelContent.selected,
                           category: panelCategory,
                           start: panelStart)
                .transition(.tvPanel)
        }
        .animation(Theme.motion(SwiftlyMotion.select), value: openPanel)
        // The page disables itself, but the top bar is not its own: `MainView` must disable it,
        // otherwise focus climbs out of the open panel onto the section buttons.
        // After closing, focus returns to the capsule that opened it.
        .onChange(of: openPanel) { alt, new in
            panelOpen.wrappedValue = new != nil
            if new == nil, let alt { atTrigger = alt }
            // The core fetches the years and languages when the sheet opens, and stops watching when it closes.
            if new == .filter { state.sheetOpened(offered: offeredFilter) }
            if alt == .filter, new != .filter { state.sheetClosed() }
        }
        // Leaving the page with a panel open would leave the bar dead.
        .onDisappear { panelOpen.wrappedValue = false }
        #if DEBUG
        // Screenshot runs: `-bereich filme|serien` focuses the design's poster, `-gescrollt`
        // scrolls to "Hafen 9", `-sortierung` opens the sort panel.
        .task(id: state.items.count) {
            // `-fokus reiter` keeps focus on the tab bar (tab-bar proof): this hook would move it to a poster.
            guard DebugLaunch.has("-bereich"), !DebugLaunch.has("-fokus"), !state.items.isEmpty, !debugDone else { return }
            let scrolled = DebugLaunch.has("-gescrollt")
            let name = scrolled ? "Hafen 9" : (art == "tvshows" ? "Die Brücke" : "Nordlicht")
            if DebugLaunch.has("-sortierung") {
                debugDone = true
                try? await Task.sleep(for: .milliseconds(600))
                openPanel = .sorting
                return
            }
            // The test server has no film "Hafen 9"; fall back to the first poster of row 2.
            guard let target = state.items.first(where: { $0.name == name })
                ?? (scrolled && state.items.count > 7 ? state.items[7] : nil) else { return }
            debugDone = true
            try? await Task.sleep(for: .milliseconds(600))
            if scrolled {
                debugScroll.scrollTo(y: 280)
                try? await Task.sleep(for: .milliseconds(500))
            }
            for wait in [0, 700, 1500] {
                try? await Task.sleep(for: .milliseconds(wait))
                atTitle = target.id
            }
        }
        #endif
        .animation(Theme.reveal, value: state.loads)
        // The account switch belongs in the id too. `state.identifier` covers library, filter and
        // sorting, none of which change on a switch, so the page kept the previous account's
        // titles and their checkmarks. iPhone and iPad attach the counter already.
        .task(id: "\(state.identifier)|\(model.accountSwitch)|\(model.listenRefresh)") { await load() }
        .asksWhenServerSilent(model, silent: state.waitsForServer && !listChoice) {
            await state.askAgain(model, from: { source }) { await load(quiet: true) }
        }
    }

    /// One backdrop for all library pages.
    ///
    /// There used to be a gradient per section (series in the accent, movies in the
    /// complement) so one could tell where one is. It is dropped: the top bar already says
    /// so in words, and the watchlist, the same kind of page, never had a gradient, so three
    /// library pages looked like three different apps. Plain grey it is.
    ///
    /// Color stays where it means something: on the selected filter, on progress, on the
    /// checkmark. Not under everything.
    private var reasonAudio: some View {
        Theme.reason.ignoresSafeArea()
    }

    /// The letter of the poster that has focus, so the strip follows it.
    private var focusedLetter: String? {
        guard let id = atTitle, let item = state.items.first(where: { $0.id == id }) else { return nil }
        return AlphabetIndex.letter(name: item.name, sortName: item.sortName)
    }

    /// The row focus starts on; the first one, except for the `-sortierung` screenshot run.
    private var panelStart: Int {
        #if DEBUG
        if openPanel == .sorting, DebugLaunch.has("-sortierung") {
            return Sorting.allCases.firstIndex(of: .rating) ?? 0
        }
        #endif
        return 0
    }

    /// What the open panel shows and which row is current.
    private var panelContent: (actions: [TitleAction], selected: Int?) {
        switch openPanel {
        case .filter:
            (filterActions, filterRows.firstIndex { $0.selected })
        case .sorting:
            (sortActions, Sorting.allCases.firstIndex(of: state.sorting))
        case .library, nil:
            (libraryActions, offering.entries.firstIndex(of: choice))
        }
    }

    /// The rows of the core's filter sheet (status, years, language), the same lines every platform draws.
    private var filterRows: [LibraryModel.SheetRow] { state.sheetRows(offered: offeredFilter) }

    /// The filters as a panel: same icons as sorting and library choice, the rows come from the core.
    private var filterActions: [TitleAction] {
        filterRows.map { row in
            var action = TitleAction(symbol: row.selected ? "checkmark.circle.fill" : "circle",
                                     text: "") { state.choose(row) }
            action.wording = row.label
            return action
        }
    }

    /// The sort options as an action panel, not a second chip set.
    private var sortActions: [TitleAction] {
        Sorting.allCases.map { s in
            TitleAction(symbol: state.sorting == s ? "checkmark.circle.fill" : "circle",
                          text: "\(s.label)") { state.sorting = s }
        }
    }

    /// The title menu as a panel: All, Collections, divider, libraries. Library names come
    /// from the server and are shown verbatim; see `TitleAction.wortlaut`.
    private var libraryActions: [TitleAction] {
        offering.entries.map { entryRecord in
            TitleAction(symbol: entryRecord == choice ? "checkmark.circle.fill" : "circle",
                          wording: label(entryRecord)) {
                guard entryRecord != choice else { return }
                model.sectionSelect(entryRecord, art: art ?? "")
                choice = entryRecord
                Task { await load() }
            }
        }
    }

    /// Where in the panel the "Libraries" section is.
    private func panelCategory(_ row: Int) -> LocalizedStringKey? {
        if openPanel == .filter {
            let rows = filterRows
            guard rows.indices.contains(row), let heading = rows[row].heading else { return nil }
            return LocalizedStringKey(heading)
        }
        guard openPanel == .library,
              offering.entries.indices.contains(row),
              offering.entries[row] == offering.firstLibrary else { return nil }
        return "Bibliotheken"
    }

    /// `Handlungstafel` only knows open or closed; closed here means no panel.
    private var panelBinding: Binding<Bool> {
        Binding(get: { openPanel != nil },
                set: { if !$0 { openPanel = nil } })
    }

    // MARK: Parts

    private var chipRail: some View {
        HStack(alignment: .center, spacing: SwiftlyTokens.TV.Spacing.sm) {
            // The library comes first, as a capsule, and only with two or more. It used to be one
            // chip per library; with eight libraries they filled the row, and two chip sets with
            // different meaning looked the same. Now the capsule names the selected one and opens
            // the rest as a panel, like sorting. It is the iPhone title menu: All, Collections,
            // divider, libraries. The capsule shows "All Movies" rather than just "Movies": here the top
            // bar already says where one is, and the capsule is a choice next to filter and sorting.
            if overGenre, offering.isMenu {
                Button { openPanel = .library } label: {
                    Text(verbatim: label(choice))
                }
                .buttonStyle(.tvCapsule(trailing: Image(icon: "chevron.down"), active: openPanel == .library))
                .focused($atTrigger, equals: .library)
                .panelTrigger(Panel.library.firer)
                .accessibilityLabel(Text("Bibliothek, \(label(choice))"))

                // A vertical divider instead of spacing: choice and filter side by side would otherwise
                // read as one row. Without a filter ("Collections") it separates nothing and is dropped.
                if !listChoice { SwiftlyChipDividerTV() }
            }

            // Filter and sorting side by side, with icons, like the two `ValuePill`s on the iPhone,
            // same icons in the same order. For "Collections" only the count shows, since the list
            // needs neither filtering nor sorting (`ShelfControls.onlyCount`). The row keeps its height, see below.
            if !listChoice {
                Button { openPanel = .filter } label: {
                    Text(verbatim: state.pillText)
                }
                .buttonStyle(.tvCapsule(leading: Image(icon: "line.3.horizontal.decrease"), active: openPanel == .filter))
                .focused($atTrigger, equals: .filter)
                .panelTrigger(Panel.filter.firer)
                .accessibilityLabel(Text("Filter, \(state.pillText)"))

                Button { openPanel = .sorting } label: {
                    Text(verbatim: state.sorting.label)
                }
                .buttonStyle(.tvCapsule(leading: Image(icon: "arrow.up.arrow.down"), active: openPanel == .sorting))
                .focused($atTrigger, equals: .sorting)
                .panelTrigger(Panel.sorting.firer)
                .accessibilityLabel(Text("Sortierung, \(state.sorting.label)"))
            }

            Spacer(minLength: 40)

            // The count is the only information a library can give about itself.
            if choice == .collections {
                if !collectionList.isEmpty {
                    Text("\(collectionList.count) Sammlungen")
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
            } else if choice == .playlists {
                if !playlistList.isEmpty {
                    Text("\(playlistList.count) Wiedergabelisten")
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
            } else if state.total > 0 {
                Text("\(state.total) Titel")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
            }
        }
        // Same height with and without capsules. For "Collections" filter and sorting are missing;
        // without a fixed height the row would shift up on switch and the grid would jump along
        // (`ShelfControls` avoids this on the iPhone with `minHeight`).
        .frame(height: Theme.chipHeight)
        .focusSection()
        .padding(.horizontal, Theme.edgePage)
    }

    private var lattice: some View {
        LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.latticeRow) {
            ForEach(state.items) { item in
                NavigationLink(value: item) {
                    SwiftlyTile(image: model.portraitURL(item),
                                 title: item.name,
                                 progress: item.userData?.playedPercentage
                                     .map { $0 / 100 },
                                 withUnderRow: false,
                                 mark: DisplayRules.tileMark(
                                    art: item.type,
                                    seasons: item.childCount,
                                    watched: item.userData?.played,
                                    openEpisodes: item.userData?.unplayedItemCount),
                                 symbolText: item.tileCharacter)
                }
                .buttonStyle(TileStyle())
                .tileMenu(item, model: model)
                .focused($atTitle, equals: item.id)
                .id(item.id)
                // Load more as soon as one of the last three rows appears, so the next page is there before focus reaches the bottom.
                .onAppear {
                    onScreen.ids.insert(item.id)
                    updateTopLetter()
                    guard state.solvesLoadMoreOut(item.id, columns: Theme.gridColumns)
                    else { return }
                    Task { await loadMore() }
                }
                .onDisappear {
                    onScreen.ids.remove(item.id)
                    updateTopLetter()
                }
            }
        }
        .padding(.horizontal, Theme.edgePage)
        // Otherwise the focus ring of the outer columns sits under the edge.
        .scrollClipDisabled()
    }

    /// A failure is not empty.
    ///
    /// `LibraryModel.disrupted` was in the model but not read here: when the server did
    /// not answer, the page said "nothing here yet", an unchecked claim about server content.
    /// Now it shows what `HomeView` shows: the server address and the question that helps.
    @ViewBuilder
    private var empty: some View {
        if state.disrupted {
            let words = state.trouble.copy(server: model.serverAddress ?? String(localized: "Der Server"), at: model.session?.serverURL)
            SwiftlyStatusPage(
                .offline, symbol: "externaldrive.badge.xmark",
                title: words.title,
                text: words.text,
                primary: ("Erneut versuchen", { Task { await load() } }))
            .frame(height: 500)
        } else {
            SwiftlyStatusPage(
                symbol: state.filter == .all ? "tray" : "line.3.horizontal.decrease",
                title: state.filter == .all ? "Hier ist noch nichts" : "Nichts gefunden",
                text: state.filter != .all
                    ? "Unter diesem Filter liegt gerade nichts."
                    : collection != nil
                    ? "Sobald in dieser Sammlung etwas liegt, taucht es hier auf."
                    : "Sobald in dieser Bibliothek etwas liegt, taucht es hier auf.",
                primary: state.filter == .all
                    ? ("Aktualisieren", { Task { await load() } })
                    : ("Filter zurücksetzen", { state.filter = .all }))
            .frame(height: 500)
        }
    }

    // MARK: Collections

    /// Collections in the same grid with the same tile. The name is followed by how many
    /// movies or series it holds, like on the iPhone. Without its own image the tile shows
    /// a mosaic of the first posters (`Sammlungsmosaik`).
    private var collectionGrid: some View {
        LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.latticeRow) {
            ForEach(collectionList) { entryRecord in
                NavigationLink(value: CollectionRoute(collection: entryRecord.item, art: art)) {
                    SwiftlyTile(image: model.imageURL(for: entryRecord.item, maxHeight: 600,
                                                      portrait: true),
                                 title: entryRecord.item.name,
                                 subline: countText(entryRecord.count(art: art ?? "")),
                                 substitute: entryRecord.item.imageTags?["Primary"] == nil
                                     ? CollectionMosaic(model: model, collection: entryRecord,
                                                       art: art ?? "")
                                     : nil)
                }
                .buttonStyle(TileStyle())
                .focused($atTitle, equals: entryRecord.id)
            }
        }
        .padding(.horizontal, Theme.edgePage)
        .scrollClipDisabled()
    }

    /// "Collections" and "Playlists" come from memory, not from a query.
    private var listChoice: Bool { choice == .collections || choice == .playlists }

    /// Playlists in the same grid with the same tile, as on the iPhone; under the name
    /// the number of entries in this section. A playlist opens ``PlaylistView``.
    private var playlistGrid: some View {
        LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.latticeRow) {
            ForEach(playlistList) { list in
                NavigationLink(value: PlaylistRoute(playlist: list.item, art: art)) {
                    SwiftlyTile(image: model.imageURL(for: list.item, maxHeight: 600,
                                                      portrait: true),
                                 title: list.item.name,
                                 subline: String(localized: "\(list.count(art: art ?? "")) Titel"),
                                 symbolText: art == "tvshows" ? "tv" : "film")
                }
                .buttonStyle(TileStyle())
                .focused($atTitle, equals: list.id)
            }
        }
        .padding(.horizontal, Theme.edgePage)
        .scrollClipDisabled()
    }

    private var playlistList: [VideoPlaylist] {
        model.playlistDirectory?.playlists(art: art ?? "") ?? []
    }

    private var collectionList: [ItemCollection] {
        model.collectionDirectory?.collections(art: art ?? "") ?? []
    }

    private func countText(_ n: Int) -> String {
        art == "tvshows" ? String(localized: "\(n) Serien") : String(localized: "\(n) Filme")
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

    // MARK: Loading

    /// There is only something to choose when coming in by kind.
    private var overGenre: Bool { library == nil && collection == nil && art != nil }

    /// What the capsule offers. With two or more entries it is shown.
    private var offering: SectionOffering { model.sectionOffering(art: art ?? "") }

    /// If this changes, the choice is rechecked, via the ids rather than the count (see the iPhone `LibraryView`).
    private var offeringId: String {
        offering.entries.map(\.rememberValue).joined(separator: ",") + "|"
            + offering.allSources.joined(separator: "+")
    }

    /// What the grid reads from. `nil`: nothing in this section.
    private var source: ShelfSource? {
        if let collection { return ShelfSource(parent: collection.id, art: art, collection: true) }
        if let library {
            return ShelfSource(parent: library.id, art: art ?? library.collectionType)
        }
        guard let art else { return nil }
        switch choice {
        case .all:
            // From one library as before; from several, de-duplicated so each title appears once (``TitleFilter``).
            return offering.hasInventory
                ? ShelfSource(parent: offering.allOut, art: art,
                              onlyOut: offering.allOut == nil ? offering.allSources : [])
                : nil
        case .library(let id):
            return ShelfSource(parent: id, art: art)
        case .collections, .playlists:
            return nil
        }
    }

    private func load(quiet: Bool = false) async {
        // An aborted run leaves it standing; its successor cleans up.
        defer { if !Task.isCancelled { switchedOver = false } }
        if library == nil, model.views.isEmpty { await model.loadViews() }
        if overGenre {
            // Collections and mixed libraries come in alongside; the page does not wait for them.
            // When they arrive, `offeringId` reports it and the choice is rechecked. If there is
            // no source yet (only mixed libraries, shares missing), wait here, otherwise "nothing here
            // yet" would show until the offer arrives.
            if source == nil {
                await model.offeringLoad()
            } else {
                Task { await model.offeringLoad() }
            }
            // The remembered choice belongs to an account. On every load it is checked against the
            // signed-in account's offer; a library of the previous account is not in it, and the
            // page falls back to "All" instead of querying a foreign id.
            choice = model.sectionSelection(art: art ?? "")
            guard !listChoice else { return }
        }
        loadedSource = source?.key
        await state.load(model, from: source, quiet: quiet)
    }

    private func loadMore() async {
        guard let source else { return }
        await state.loadMore(model, from: source)
    }

    // MARK: Letter strip

    /// Only where it means something: switched on, a grid of titles, and more than one
    /// entry for the order on screen (letters, years or ratings).
    private var shownAlphabet: AlphabetIndex? {
        guard model.alphabetShown, !listChoice,
              let alphabet = state.currentAlphabet else { return nil }
        return alphabet
    }

    /// Scrolls to the first title of a letter, loading up to it. With `focus` the title
    /// also takes the focus (a press on the letter); without, focus stays on the strip
    /// (walking the letters).
    private func jumpTo(_ letter: String, focus: Bool) {
        jumpTask?.cancel()
        jumpTask = Task {
            guard let source, let id = await state.jumpTarget(letter, model: model, from: source),
                  !Task.isCancelled else { return }
            jump = ScrollJump(id: id, serial: (jump?.serial ?? 0) + 1)
            if focus {
                // The tile may not exist yet (a lazy grid that was just scrolled): a focus assigned to it fizzles and
                // the system picks its own tile. So the remembered title (`defaultFocus`) is the target already, and
                // the assignment follows once the scroll has made the tile (again if the first one fizzled).
                lastAtTitle = id
                for wait in [80, 200, 400] {
                    try? await Task.sleep(for: .milliseconds(wait))
                    guard !Task.isCancelled else { return }
                    atTitle = id
                    if atTitle == id { break }
                }
            }
        }
    }

    /// The letter of the first loaded title on screen. **Written only when it changes**:
    /// tiles come and go on every scroll.
    private func updateTopLetter() {
        guard let alphabet = shownAlphabet,
              let item = state.items.first(where: { onScreen.ids.contains($0.id) }) else { return }
        let letter = state.key(of: item, in: alphabet)
        if letter != topLetter { topLetter = letter }
    }
}

// MARK: - Collections

/// A collection opened from a section; `art` says whether its movies or its series are
/// meant. `nil`: everything in it. Same path as on the iPhone (`CollectionDetailPage.swift`, not in the TV target).
struct CollectionRoute: Hashable {
    let collection: Item
    let art: String?
}

/// Fallback poster of a collection without its own image: a mosaic of the posters of
/// its first titles, in the same 2:3 format and corners as any poster. Same rule as on the
/// iPhone: one title fills the field, two sit side by side, from three a 2x2 mosaic.
///
/// Gaps are twice as wide as on the iPhone (2 to 4), like every measure on the TV; the
/// posters load at half tile size.
///
/// The size is fixed, that of the poster tile. A `GeometryReader` per cell used to
/// re-measure on every pass for a value that never changes.
struct CollectionMosaic: View {
    let model: AppModel
    let collection: ItemCollection
    let art: String
    var width: CGFloat = Theme.posterWidth
    var height: CGFloat = Theme.posterHeight

    @State private var title: [Item] = []

    private static let seam: CGFloat = 4

    private var rails: [[Item]] {
        title.isEmpty ? [] : (title.count > 2 ? [Array(title.prefix(2)), Array(title[2...].prefix(2))]
                                               : [title])
    }

    var body: some View {
        let slot = rails.isEmpty ? [[]] : rails
        let rowHeightValue = (height - CGFloat(slot.count - 1) * Self.seam) / CGFloat(slot.count)
        VStack(spacing: Self.seam) {
            ForEach(Array(slot.enumerated()), id: \.offset) { _, stack in
                row(stack, width: width, height: rowHeightValue)
            }
        }
        .frame(width: width, height: height)
        .clipShape(RoundedRectangle(cornerRadius: SwiftlyTVLook.poster, style: .continuous))
        .task(id: collection.id) {
            let found = await model.collectionPosters(collection, art: art)
            withAnimation(Theme.reveal) { title = Array((found ?? []).prefix(4)) }
        }
    }

    private func row(_ stack: [Item], width: CGFloat, height: CGFloat) -> some View {
        let fieldWidth = stack.isEmpty ? width
            : (width - CGFloat(stack.count - 1) * Self.seam) / CGFloat(stack.count)
        return HStack(spacing: Self.seam) {
            if stack.isEmpty {
                Picture(url: nil, width: fieldWidth, height: height, corner: 0)
            } else {
                ForEach(stack) { entryRecord in
                    Picture(url: model.imageURL(for: entryRecord, maxHeight: 300, portrait: true),
                         width: fieldWidth, height: height, corner: 0)
                }
            }
        }
    }
}


/// The tvOS focus fast-scrolling index bar (issue #96) is no scroll indicator: `.scrollIndicators` does not reach it. Two layers:
/// 1. `indexDisplayMode = .alwaysHidden` on the enclosing scroll view keeps it away from the edge swipe;
/// 2. a run of fast swipes still puts the system's own bar view in focus (Apple forums, thread 131031: focus moves to a
///    `_UIFocusFastScrollingIndexBarView`), so while it holds focus `systemBarShown` is true and the alphabet rail steps aside.
struct FastScrollBarSwitch: UIViewRepresentable {
    let hidden: Bool
    @Binding var systemBarShown: Bool

    func makeCoordinator() -> Coordinator { Coordinator() }
    func makeUIView(context: Context) -> UIView {
        let v = UIView(); v.isUserInteractionEnabled = false
        context.coordinator.token = NotificationCenter.default.addObserver(
            forName: UIFocusSystem.didUpdateNotification, object: nil, queue: .main) { note in
            let next = (note.userInfo?[UIFocusSystem.focusUpdateContextUserInfoKey] as? UIFocusUpdateContext)?.nextFocusedView
            let onBar = next.map { String(describing: type(of: $0)).contains("FastScrolling") } ?? false
            context.coordinator.set(onBar)
        }
        return v
    }
    func updateUIView(_ view: UIView, context: Context) {
        context.coordinator.report = { systemBarShown = $0 }
        let wanted: UIScrollView.IndexDisplayMode = hidden ? .alwaysHidden : .automatic
        #if DEBUG
        if UserDefaults.standard.bool(forKey: "SwiftlyNoFastScrollFix") { return }
        #endif
        // The probe sits inside the scroll view's content, so the scroll view is above it; look next turn, when the tree is built.
        DispatchQueue.main.async {
            var v = view.superview
            while let s = v { if let sv = s as? UIScrollView { sv.indexDisplayMode = wanted; return }; v = s.superview }
        }
    }
    static func dismantleUIView(_ view: UIView, coordinator: Coordinator) {
        if let t = coordinator.token { NotificationCenter.default.removeObserver(t) }
    }
    final class Coordinator {
        var token: NSObjectProtocol?
        var report: ((Bool) -> Void)?
        private var last = false
        func set(_ on: Bool) { guard on != last else { return }; last = on; report?(on) }
    }
}
