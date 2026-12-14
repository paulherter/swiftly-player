import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// Movies or series.
///
/// The grid is flexible, which is the one place where the Mac really computes
/// differently: on iPhone three columns are fixed because 390 pt of width is fixed.
/// A window has no fixed width, so the tile width determines the column count, not
/// the other way round.
///
/// Filter, sorting and paging come from `LibraryModel` in `Sources/Shared`,
/// the same paging logic as on the other platforms, defined once.
struct LibraryView: View {
    let model: AppModel
    let art: String
    let title: LocalizedStringKey
    @Environment(Navigator.self) private var navigator
    @Environment(\.section) private var section

    /// Owned from outside, not held here. As `@State` the shelf would disappear with
    /// the view, and the view is torn down on every bar switch (`\.id(section)`). The
    /// loading bar then restarted on every switch between movies and series.
    let shelf: LibraryModel
    /// What the title selected: All, Collections or one library. The rule lives in
    /// ``SectionOffering``, as on iPhone.
    ///
    /// Owned from outside for the same reason as the shelf: as `@State` the choice
    /// would reset on every bar switch.
    ///
    /// This replaces the "Bibliotheken" section in the sidebar. The other libraries
    /// used to open there as separate roots; now they are in the title menu, as on
    /// iPhone.
    @Binding var choice: SectionSelection
    /// A collection instead of the area. The page is then a subpage with a back arrow,
    /// no title menu, and reads from the collection. `art` says whether its movies or
    /// its series are meant; `nil` means everything.
    var collection: (item: Item, art: String?)?
    /// Which filters are available.
    var filter: [LibraryFilter] = LibraryFilter.allCases
    @Environment(\.watchlistShown) private var watchlistShown

    /// What the filter menu offers: without the watchlist when it is switched off.
    private var offeredFilter: [LibraryFilter] {
        LibraryFilter.offered(filter, watchlist: watchlistShown)
    }
    /// `nil` means this is a root, not a pushed page, so there is no back arrow.
    var back: (() -> Void)?

    /// Where the page is scrolled to, as its own object rather than `@State`.
    ///
    /// `onScrollGeometryChange` fires on every tick. If it wrote into this view's
    /// `@State`, SwiftUI would re-evaluate the whole body (header, filter row and the
    /// entire grid) sixty times a second. During fast dragging the main thread can
    /// no longer keep up, and the scroll view loses its footing and jumps. As
    /// `@Observable`, only the views that read the value redraw: the bar and the
    /// filter row.
    @State private var headerState = HeaderState()
    /// The live run's scripted open of the filter panel (DEBUG; stays 0 otherwise).
    @State private var liveOpen = 0
    @State private var position = ScrollPosition()
    /// Once per page build: the remembered position is only applied on entry.
    @State private var returned = false

    /// An account switch is running: the content holds still and only comes in
    /// staggered once the new account is loaded. This belongs to the page, not to the
    /// counter: a page opened after the switch starts with `false` and does not go
    /// through it again.
    @State private var change = false
    /// The letter strip: where to scroll, which titles are on screen, the letter of the
    /// topmost one, and how wide the scroll view is (the columns follow the window).
    @State private var jump: ScrollJump?
    @State private var onScreen = OnScreenTiles()
    @State private var topLetter: String?
    @State private var viewportWidth: CGFloat = 0
    /// Where the grid starts in the scroll content, and how tall one tile is: the jump
    /// computes the row's position from them (see ``jumpTo(_:)``).
    @State private var gridTop: CGFloat = 0
    @State private var tileHeight: CGFloat = 0
    @State private var jumpTask: Task<Void, Never>?

    /// **Fixed tiles, spread to both edges** (design: six of 150 with the rest shared
    /// out between them). At least 16 between two tiles; one column fewer before less.
    private var columnCount: Int {
        let usable = viewportWidth - 2 * Theme.edgeSpacing
        return max(1, Int((usable + 16) / (Theme.tileWidth + 16)))
    }

    private var columns: [GridItem] {
        let usable = viewportWidth - 2 * Theme.edgeSpacing
        let n = columnCount
        let gap = n > 1 ? max(16, (usable - CGFloat(n) * Theme.tileWidth) / CGFloat(n - 1)) : 0
        return Array(repeating: GridItem(.fixed(Theme.tileWidth), spacing: gap, alignment: .topLeading),
                     count: n)
    }

    /// Where the scroll position of this page is stored (bar, collection, sorting).
    private var rememberKey: String {
        "\(section)|\(collection?.item.id ?? "")|\(shelf.identifier)"
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {

                // **The large title is the menu** ("Filme ⌄"), at the top of the content as on
                // Merkliste and Start. It scrolls away and the small one fades into the bar.
                // The count up in the title row, at the far edge, as on the iPad (`libraryTrailing`).
                HStack(alignment: .firstTextBaseline) {
                    titleLine(compact: false)
                    Spacer(minLength: SwiftlyTokens.Spacing.md)
                    if shown > 0 { CountMark(count: shown) }
                }
                .zIndex(30)

                // Two buttons instead of eight chips.
                //
                // All filters and all sortings used to be chips side by side: with four and four
                // that is eight items in one row, of which two apply. Now, as on iPhone, there is
                // one "All" button and one A-to-Z button; pressing one opens a popup. That is
                // much cleaner.
                //
                // The button carries the selected value; the options are in the panel below.
                //
                // The library choice is not here. It used to be chips at the front; it is now the
                // title menu above, which also takes the heading with it.
                //
                // For "Collections" the row stays, just empty: the list of collections needs
                // neither filtering nor re-sorting. If the row went away, the grid would jump by
                // its height on every switch; on iPhone `ShelfControls` keeps its height for the
                // same reason.
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    // The rows (status, years, language) and the pill text are the core's, as on every platform.
                    SelectionButton(symbol: "line.3.horizontal.decrease", value: shelf.pillText,
                              entries: shelf.sheetRows(offered: offeredFilter),
                              label: { $0.label },
                              isSelected: { $0.selected },
                              select: { shelf.choose($0) },
                              category: { row in row.heading.map { LocalizedStringKey($0) } },
                              onOpened: { now in
                                  if now { shelf.sheetOpened(offered: offeredFilter) } else { shelf.sheetClosed() }
                              },
                              openRequest: liveOpen)
                    SelectionButton(symbol: "arrow.up.arrow.down",
                              value: shelf.sorting.label,
                              entries: Sorting.allCases,
                              label: { $0.label },
                              isSelected: { $0 == shelf.sorting },
                              select: { shelf.sorting = $0 })
                    Spacer(minLength: 0)
                }
                .opacity(showsCollections ? 0 : 1)
                .allowsHitTesting(!showsCollections)
                .accessibilityHidden(showsCollections)
                // A filter the menu no longer offers (the watchlist, switched off) must not
                // keep narrowing the grid with no entry left to undo it.
                .task(id: offeredFilter) {
                    let kept = shelf.filter.kept(in: offeredFilter)
                    if kept != shelf.filter { shelf.filter = kept }
                }
                .padding(.top, SwiftlyTokens.Spacing.md)
                // It fades out on scroll: what you want to know before scrolling does not need to
                // travel along. Opacity only, not height: a height tied to the scroll offset is a
                // feedback loop.
                .modifier(PullFade(state: headerState))
                .zIndex(20)

                // The placeholder is in the layout flow, not an overlay.
                //
                // It used to be a `.overlay(alignment: .topLeading)` with a fixed distance from
                // the top, but the header zone above is not always the same height: the library
                // chips only exist from two libraries on, and they only appear once `model.views`
                // has arrived. On the first switch that was not yet the case, so the placeholder
                // sat too high and covered the chip row.
                //
                // In the flow that cannot happen: it sits where the grid would be and moves with
                // everything above it.
                if shelf.items.isEmpty, shelf.loads, !showsCollections {
                    GridPlaceholder(columns: estimatedColumns, rails: 2)
                        .padding(.top, SwiftlyTokens.Spacing.xl)
                        .transition(.opacity)
                        .allowsHitTesting(false)
                }

                LazyVGrid(columns: columns, alignment: .leading, spacing: Self.rowSpacing) {
                    if showsCollections {
                        if choice == .playlists { playlistTiles } else { collectionTiles }
                    } else {
                    ForEach(shelf.items, id: \.id) { entryRecord in
                        let look = shelf.coreLook(entryRecord.id)
                        Button { navigator.openIt(.title(entryRecord), in: section) } label: {
                            SwiftlyTile(poster: look?.title ?? entryRecord.name,
                                         secondLine: look != nil ? look?.subtitle : entryRecord.productionYear.map { "\($0)" },
                                         image: look?.image ?? model.imageURL(for: entryRecord, portrait: true),
                                         progress: entryRecord.userData?.playedPercentage
                                             .map { $0 / 100 },
                                         mark: DisplayRules.tileMark(
                                            art: entryRecord.type,
                                            seasons: entryRecord.childCount,
                                            watched: entryRecord.userData?.played,
                                            openEpisodes: entryRecord.userData?.unplayedItemCount),
                                         symbolText: art == "tvshows" ? "tv" : "film")
                        }
                        .buttonStyle(Theme.PressButton())
                        .tileMenu(entryRecord, model: model)
                        // One tile is enough to know the tile height; a geometry observer on
                        // every tile costs a layout callback per tile and scroll.
                        .background {
                            if entryRecord.id == shelf.items.first?.id {
                                Color.clear.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { new in
                                    if new > 0, new != tileHeight { tileHeight = new }
                                }
                            }
                        }
                        .onAppear {
                            onScreen.ids.insert(entryRecord.id)
                            updateTopLetter()
                            // More items are requested before the user reaches the bottom.
                            if shelf.solvesLoadMoreOut(entryRecord.id, columns: estimatedColumns),
                               let source {
                                Task { await shelf.loadMore(model, from: source) }
                            }
                        }
                        .onDisappear {
                            onScreen.ids.remove(entryRecord.id)
                            updateTopLetter()
                        }
                    }
                    }
                }
                .onGeometryChange(for: CGFloat.self) {
                    $0.frame(in: .named(Self.contentSpace)).minY
                } action: { gridTop = $0 }
                .padding(.top, SwiftlyTokens.Spacing.xl)

                // **A failed "load more" is not an end** (as on iPhone): without this the
                // list simply stopped, as if the library had no more titles.
                if shelf.stillMorePresent, !showsCollections, shelf.loadMoreFailed, let source {
                    Button("Erneut versuchen") {
                        Task { await shelf.loadMore(model, from: source) }
                    }
                    .buttonStyle(Theme.PressButton())
                    .font(.swiftly(SwiftlyTokens.TypeScale.labelLink))
                    .foregroundStyle(Theme.accent)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .contentShape(Rectangle())
                    .padding(.top, SwiftlyTokens.Spacing.md)
                }

                // The page had neither an empty nor an error state. If nothing loaded, nothing
                // was shown: no hint whether the library is empty, the filter too narrow or the
                // server unreachable. Every view that loads needs all of them. Wording and way
                // out as on iPhone. "Collections" only appears in the menu when there are any, so
                // no loading or empty state there.
                if shelf.items.isEmpty, !shelf.loads, !showsCollections {
                    if shelf.disrupted {
                        let words = shelf.trouble.copy(server: model.serverAddress ?? String(localized: "Der Server"))
                        SwiftlyStatusPage(
                            .offline, symbol: "externaldrive.badge.xmark",
                            title: words.title,
                            text: words.text,
                            primary: ("Erneut versuchen", { newLoad() }))
                            .padding(.top, SwiftlyTokens.Size.desktopHeaderGap)
                    } else {
                        SwiftlyStatusPage(
                            symbol: shelf.filter == .all ? "tray" : "line.3.horizontal.decrease",
                            title: shelf.filter == .all ? "Hier ist noch nichts"
                                                             : "Nichts gefunden",
                            text: shelf.filter == .all
                                ? (collection == nil
                                   ? "Sobald in dieser Bibliothek etwas liegt, taucht es hier auf."
                                   : "Sobald in dieser Sammlung etwas liegt, taucht es hier auf.")
                                : "Unter \u{201E}\(shelf.filter.label)\u{201C} liegt gerade nichts. Nimm einen anderen Filter.",
                            quiet: shelf.filter == .all
                                ? ("Aktualisieren", { newLoad() })
                                : ("Filter zurücksetzen", { shelf.filter = .all }))
                            .padding(.top, SwiftlyTokens.Size.desktopHeaderGap)
                    }
                }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.rootContentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            .coordinateSpace(.named(Self.contentSpace))
        }
        // The look's glow, the same on every main page; without a look it takes Start's first picture, as on iPad.
        .lookGlow(image: StartGlow.image)
        .scrollIndicators(.never)
        // On an account switch like the home screen: old content disappears immediately,
        // the new content fades in staggered (as on iPhone).
        .accountSwitchFade(model: model,
                            ready: !shelf.outdated(model) && (!shelf.items.isEmpty || !shelf.loads) && !shelf.disrupted,
                            change: $change)
        // The title stays at the top with the gradient behind it, as on iPhone. The large
        // title scrolls away and the small one fades in; they are never visible together.
        .overlay(alignment: .top) {
            StateBar(title: title, name: headerName, state: headerState, back: back)
        }
        .scrollPosition($position)
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, new in
            headerState.offset = new
        }
        .onScrollGeometryChange(for: CGFloat.self) { $0.containerSize.width } action: { _, new in
            viewportWidth = new
        }
        // **The row's position, computed, through the page's own `ScrollPosition`.** A
        // `ScrollViewReader` next to it competed with the position the page keeps and
        // restores, and for a tile the lazy grid had not built yet it only scrolled roughly
        // there. Top of the grid plus rows of tile height and spacing, under the bar.
        .onChange(of: jump) { _, new in
            guard let new, let index = shelf.items.firstIndex(where: { $0.id == new.id }),
                  tileHeight > 0 else { return }
            let columns = columnCount
            let y = gridTop + CGFloat(index / columns) * (tileHeight + Self.rowSpacing)
                - Theme.headerBarHeight - 8
            withAnimation(Motion.select) { position.scrollTo(y: max(0, y)) }
        }
        // In the right margin; 24 pt already fit the strip, so the grid does not move.
        .overlay(alignment: .trailing) {
            if let alphabet = shownAlphabet {
                AlphabetRail(index: alphabet, current: topLetter, jump: { letter in jumpTo(letter) },
                             compactRow: 17)
                    .padding(.trailing, max(0, (Theme.edgeSpacing - AlphabetRail.width) / 2))
                    .padding(.top, Theme.rootContentTop + 96)
                    .padding(.bottom, SwiftlyTokens.Spacing.xl)
            }
        }
        .task(id: "\(shelf.identifier)|\(source?.key ?? "")|\(model.accountSwitch)|\(model.alphabetShown)") {
            guard model.alphabetShown, !showsCollections else { return }
            await shelf.loadAlphabet(model, from: source)
        }
        // A different filter or sorting scrolls to the top. Otherwise the view would stay
        // in the middle of the new list.
        .onChange(of: shelf.identifier) { _, _ in
            position.scrollTo(edge: .top)
        }
        // Switching the bar rebuilds the root (`.id(section)`). The titles stay in
        // `LibraryModel`, the scroll position does not. It is remembered when leaving
        // and restored on re-entry.
        .onDisappear { ScrollRemember.state[rememberKey] = headerState.offset }
        .onChange(of: shelf.items.isEmpty, initial: true) { _, empty in
            guard !empty, !returned else { return }
            returned = true
            guard let y = ScrollRemember.state[rememberKey], y > 1 else { return }
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(60))
                position.scrollTo(y: y)
            }
        }
        // The milky bar at the top edge. macOS 26 places it over every scroll view by
        // itself; it was never in our code. Over the image it blends in, but on plain
        // background at the left it shows as a bar.
        //
        // Whatever the framework adds unasked must be switched off just like what we
        // write ourselves.
        .pagesScroll()
        // No loading ring. Instead of a spinning ring the grid is already there in its
        // final shape and is cross-faded once the titles arrive; the page is then empty,
        // not waiting.
        .animation(Theme.reveal, value: shelf.items.isEmpty)
        .task(id: shelf.identifier) { await loadAlone() }
        #if DEBUG
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.libraryCommand)) { note in
            guard let command = note.object as? LiveRun.LibraryCommand, command.art == art else { return }
            liveCommand(command)
        }
        #endif
        // The shelf belongs to an account too. `.task(id:)` is keyed on sorting and
        // filter, which do not change on an account switch, and the shelf lives in
        // `MainView`, so it survives the bar switch. Without this line the previous
        // account's library stayed visible after switching, until restart.
        //
        // The remembered library has to go as well: it is an `Item` of the previous
        // account, and the new one may see a different selection. Nothing is cleared
        // otherwise: `LibraryModel` replaces the entries only once the new ones have
        // arrived. After playback, "Mark as watched" or watchlist changes, checkmarks and
        // bars would otherwise be stale.
        .onChange(of: model.listenRefresh) { _, _ in newLoad() }
        .onChange(of: model.accountSwitch) { _, _ in
            newLoad()
        }
        // Collections and mixed libraries arrive later, from `offeringLoad()`. If that
        // changes what "All" reads or what may be selected, the page reloads. Keyed on the
        // ids, not the count: if one library disappears and a new one appears, the count
        // stays the same.
        .onChange(of: offeringId) { _, _ in
            guard collection == nil else { return }
            let new = model.sectionSelection(art: art)
            guard new != choice || source?.key != loadedSource else { return }
            choice = new
            newLoad()
        }
    }

    // MARK: Letter strip

    /// The scroll content's coordinate space, for ``gridTop``.
    private static let contentSpace = "libraryContent"
    /// Between two rows of the grid (`LazyVGrid(spacing:)`).
    private static let rowSpacing: CGFloat = 24

    /// Only where it means something: switched on, a grid of titles, and more than one
    /// entry for the order on screen (only the name order has an A-Z strip).
    private var shownAlphabet: AlphabetIndex? {
        guard model.alphabetShown, !showsCollections,
              let alphabet = shelf.currentAlphabet,
              // Long lists only, as the iPhone's scroll indicator.
              alphabet.count >= coreAlphabetRailMinimumTitles else { return nil }
        return alphabet
    }

    /// Scrolls to the first title of a letter, loading up to it. A newer letter cancels
    /// the jump under way.
    private func jumpTo(_ letter: String) {
        jumpTask?.cancel()
        jumpTask = Task {
            guard let source, let id = await shelf.jumpTarget(letter, model: model, from: source),
                  !Task.isCancelled else { return }
            jump = ScrollJump(id: id, serial: (jump?.serial ?? 0) + 1)
        }
    }

    /// The letter of the first loaded title on screen. **Written only when it changes**:
    /// tiles come and go on every scroll.
    private func updateTopLetter() {
        guard shownAlphabet != nil, !onScreen.letterPending else { return }
        // Tiles come and go in bursts while scrolling; one scan per burst instead of one per
        // tile (the scan walks the loaded titles up to the first one on screen).
        onScreen.letterPending = true
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(60))
            onScreen.letterPending = false
            guard let alphabet = shownAlphabet,
                  let item = shelf.items.first(where: { onScreen.ids.contains($0.id) }) else { return }
            let letter = shelf.key(of: item, in: alphabet)
            if letter != topLetter { topLetter = letter }
        }
    }
    /// An estimate is enough for paging: whether the third-to-last row starts at six or
    /// seven columns moves the trigger by one tile width. Computing it exactly would
    /// mean carrying the window width along.
    private var estimatedColumns: Int { 6 }

    /// Restarts `load()` and cancels the previous run.
    private func newLoad() {
        Task { await loadAlone() }
    }

    /// `load()` as the only run: the previous one is cancelled, and if this one is
    /// cancelled (`.task(id:)`), the cancellation propagates.
    #if DEBUG
    /// The `filter` live scenario (`LiveRun.scenarioFilter`) works this page like a user: open the panel, click a row, read the list.
    private func liveCommand(_ command: LiveRun.LibraryCommand) {
        func matches(_ row: LibraryModel.SheetRow) -> Bool {
            switch row.pick {
            case .years(let years)?: return command.value == "years:" + (years.map { "\($0.from)-\($0.to)" } ?? "none")
            case .language(let language)?: return command.value == "language:" + (language ?? "none")
            case .status(let value)?: return command.value == "status:" + LibraryFilter(rust: value).rawValue
            case nil: return false
            }
        }
        switch command.action {
        case "open": liveOpen += 1; command.report = [:]
        case "close": SelectionSupervision.shared.opened = nil; command.report = [:]
        case "rows":
            let rows = shelf.sheetRows(offered: offeredFilter)
            command.report = ["rows": rows.map { "\($0.heading ?? "")|\($0.label)|\($0.selected ? "x" : "")" },
                              "loading": rows.contains { $0.label == "\u{2026}" }]
        case "pick":
            let row = shelf.sheetRows(offered: offeredFilter).first(where: matches)
            if let row { shelf.choose(row); SelectionSupervision.shared.opened = nil }
            command.report = ["found": row != nil]
        default:
            command.report = ["loads": shelf.loads, "identifier": shelf.identifier, "total": shelf.total, "pill": shelf.pillText,
                              "ids": shelf.items.map(\.id), "years": shelf.items.map { $0.productionYear ?? 0 }]
        }
    }
    #endif

    private func loadAlone() async {
        loadTask?.cancel()
        let task = Task { await load() }
        loadTask = task
        await withTaskCancellationHandler { await task.value } onCancel: { task.cancel() }
    }

    private func load() async {
        if model.views.isEmpty { await model.loadViews() }
        if collection == nil {
            // Collections and mixed libraries arrive alongside: the page does not wait for
            // them.
            Task { await model.offeringLoad() }
            // The remembered choice belongs to an account. On every load it is checked
            // against the signed-in account's offer; a library of the previous account does not
            // exist there, and the page falls back to "All".
            choice = model.sectionSelection(art: art)
            guard !showsCollections else { return }
        }
        loadedSource = source?.key
        await shelf.load(model, from: source)
    }

    // MARK: Title menu

    /// What the title offers to choose from. From two entries on it becomes a menu.
    private var offering: SectionOffering { model.sectionOffering(art: art) }

    private var offeringId: String {
        offering.entries.map(\.rememberValue).joined(separator: ",") + "|"
            + offering.allSources.joined(separator: "+")
    }

    /// "Collections" and "Playlists" come from memory, not from a query.
    private var showsCollections: Bool {
        collection == nil && (choice == .collections || choice == .playlists)
    }

    /// What the grid reads from. `nil`: there is nothing in this area.
    private var source: ShelfSource? {
        if let collection {
            return ShelfSource(parent: collection.item.id, art: collection.art, collection: true)
        }
        switch choice {
        case .all:
            // From one library as before; from several, filtered to one entry per title
            // (``TitleFilter``).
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
    @State private var loadedSource: String?
    /// The running load; there is only ever one. It is triggered from five places and
    /// used to run side by side.
    @State private var loadTask: Task<Void, Never>?

    private var collectionList: [ItemCollection] {
        model.collectionDirectory?.collections(art: art) ?? []
    }

    /// What the count badge shows.
    private var shown: Int {
        guard showsCollections else { return shelf.total }
        return choice == .playlists ? playlistList.count : collectionList.count
    }

    private var playlistList: [VideoPlaylist] {
        model.playlistDirectory?.playlists(art: art) ?? []
    }

    /// The name in the bar while scrolling. `nil`: the title itself.
    private var headerName: String? {
        if let collection { return collection.item.name }
        return choice == .all ? nil : label(choice)
    }

    /// "Alle" simply means "Filme". The title says where you are; "Alle Filme" only
    /// appears in the menu.
    @ViewBuilder
    private func titleLine(compact: Bool) -> some View {
        if let collection {
            // The name comes from the server and is not translated.
            Text(verbatim: collection.item.name)
                .font(compact ? .app(size: 14, weight: .semibold) : Theme.titleLarge)
                .tracking(compact ? 0 : Theme.lockTitle)
                .foregroundStyle(Theme.font)
                .lineLimit(1)
        } else if offering.isMenu {
            TitleSelection(title: choice == .all ? Text(title) : Text(verbatim: label(choice)),
                      entries: offering.entries,
                      label: { label($0) },
                      isSelected: { $0 == choice },
                      category: { $0 == offering.firstLibrary ? "Bibliotheken" : nil },
                      compact: compact,
                      select: { new in
                          guard new != choice else { return }
                          model.sectionSelect(new, art: art)
                          choice = new
                          newLoad()
                      })
        } else {
            Text(title)
                .font(compact ? .app(size: 14, weight: .semibold) : Theme.titleLarge)
                .tracking(compact ? 0 : Theme.lockTitle)
                .foregroundStyle(Theme.font)
        }
    }


    /// Collections in the same grid, with the same tile. Under the name, instead of the
    /// year, it shows how many movies or series it holds. Without its own image it
    /// shows a mosaic of the first posters.
    @ViewBuilder
    private var collectionTiles: some View {
        ForEach(collectionList) { entryRecord in
            Button {
                navigator.openIt(.collection(entryRecord.item, art: art), in: section)
            } label: {
                SwiftlyTile(poster: entryRecord.item.name,
                             secondLine: countText(entryRecord.count(art: art)),
                             image: model.imageURL(for: entryRecord.item, portrait: true),
                             symbolText: art == "tvshows" ? "tv" : "film",
                             mosaic: entryRecord.item.imageTags?["Primary"] == nil
                                 ? (model, entryRecord, art) : nil)
            }
            .buttonStyle(Theme.PressButton())
        }
    }

    /// Playlists in the same grid with the same tile; under the name the number of
    /// entries in this section. A playlist opens ``PlaylistPage``.
    @ViewBuilder
    private var playlistTiles: some View {
        ForEach(playlistList) { list in
            Button {
                navigator.openIt(.playlist(list.item, art: art), in: section)
            } label: {
                SwiftlyTile(poster: list.item.name,
                             secondLine: String(localized: "\(list.count(art: art)) Titel"),
                             image: model.imageURL(for: list.item, portrait: true),
                             symbolText: art == "tvshows" ? "tv" : "film")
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

/// Every sorting has its own symbol. The button used the same arrows for all four;
/// next to "Alle" with the filter symbol, "A–Z" then read like a button without a
/// symbol. Now the symbol says what the list is sorted by. Linux and Windows use
/// the same mapping (`Sorting.characterNames`).
extension Sorting {
    var symbol: String {
        switch self {
        case .name:        "textformat.abc"
        case .latest:     "clock"
        case .rating:   "star"
        case .erscheinung: "calendar"
        }
    }
}

/// Scroll positions of the library pages, kept across bar switches.
@MainActor
enum ScrollRemember {
    static var state: [String: CGFloat] = [:]
}
