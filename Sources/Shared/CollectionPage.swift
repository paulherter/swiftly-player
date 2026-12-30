import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

// MARK: - Collections

/// A collection opened from a section. `art` says whether its movies or its
/// series are meant. `nil`: everything in it.
struct CollectionRoute: Hashable {
    let collection: Item
    let art: String?
}

/// **The collection page is a library page.**
///
/// No hero image, no build of its own: arrow, name, filter and sort, grid, like
/// `GenreView` as a subpage and like `LibraryView` in the control row. Sorted
/// by year by default, ascending (``Regalquelle/richtung(_:)``), so a series of
/// films appears in order.
///
/// Sort and filter are **not** remembered: a collection is not a place you return
/// to but a view into a series. Whoever reopens it wants to see it in order again.
struct CollectionView: View {
    let model: AppModel
    let collection: Item
    let art: String?

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var state: LibraryModel
    @State private var offset: CGFloat = 0
    /// The finger's path for the title: the big one leaves with it and the small one takes its place in the bar. Only the
    /// title reads it. Without it the big title stood on the posters (F-224).
    @State private var titleTravel = ScrollDistance()
    @State private var filterListOpen = false
    @State private var sortListOpen = false
    /// The letter strip, as on the library page: where to scroll, which titles are on
    /// screen, and the letter of the topmost one.
    @State private var jump: ScrollJump?
    @State private var onScreen = OnScreenTiles()
    @State private var topLetter: String?
    /// Parts of this collection the own server does not have, from Seerr (empty without Seerr).
    @State private var seerrCards: [SeerrCard] = []

    init(model: AppModel, collection: Item, art: String?) {
        self.model = model
        self.collection = collection
        self.art = art
        let state = LibraryModel()
        state.sorting = coreCollectionPageSorting()
        _state = State(initialValue: state)
    }

    private var source: ShelfSource {
        ShelfSource(parent: collection.id, art: art, collection: true)
    }

    @Environment(\.watchlistShown) private var watchlistShown

    /// For series the same sentence as on the series library; without the watchlist when
    /// it is switched off.
    private var filter: [LibraryFilter] {
        LibraryFilter.offered(art == "tvshows" ? [.all, .begun, .watchlist] : LibraryFilter.allCases,
                              watchlist: watchlistShown)
    }

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            GeometryReader { frameRect in
                let usable = frameRect.size.width - Theme.margin(wide: wide) - trailingLane
                grid(columns: Theme.columns(usableNow: usable, wide: wide), usable: usable)
            }
            if state.disrupted {
                SwiftlyStatusPage.serverDived(model, trouble: state.trouble, retry: { Task { await state.load(model, from: source) } })
            } else if state.items.isEmpty, !state.loads {
                SwiftlyStatusPage(
                    symbol: state.isNarrowed ? "line.3.horizontal.decrease" : "tray",
                    title: state.isNarrowed ? "Nichts gefunden" : "Hier ist noch nichts",
                    text: state.isNarrowed
                        ? "Mit diesem Filter liegt gerade nichts in der Liste."
                        : "Sobald in dieser Sammlung etwas liegt, taucht es hier auf.",
                    quiet: state.isNarrowed
                        ? ("Filter zurücksetzen", { state.resetNarrowing() })
                        : ("Aktualisieren", { _ = Task { await state.load(model, from: source) } }))
            }
        }
        .shelfSheets(state: state, filter: filter,
                       filterOpen: $filterListOpen, sortingOpen: $sortListOpen)
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task(id: "\(state.identifier)|\(model.accountSwitch)") { await state.load(model, from: source) }
        .asksWhenServerSilent(model, silent: state.waitsForServer) {
            await state.askAgain(model, from: { source }) { await state.load(model, from: source, quiet: true) }
        }
        .task(id: "\(collection.id)|\(model.seerr.connected)") { await loadSeerrCards() }
        .task(id: "\(state.identifier)|\(model.accountSwitch)|\(model.alphabetShown)") {
            guard model.alphabetShown else { return }
            await state.loadAlphabet(model, from: source)
        }
    }

    /// The collection's TMDB id is on the own server's entry; Seerr lists the parts that are not on the server.
    private func loadSeerrCards() async {
        guard model.seerr.connected else { seerrCards = []; return }
        var tmdb = collection.providerIds?["Tmdb"].flatMap(Int64.init)
        if tmdb == nil { tmdb = (try? await model.client?.item(id: collection.id))?.providerIds?["Tmdb"].flatMap(Int64.init) }
        guard let tmdb else { return }
        let cards = await model.seerr.collectionCards(tmdb: tmdb)
        withAnimation(Theme.reveal) { seerrCards = cards }
    }

    // MARK: Letter strip

    /// Switched on, and with more than one entry for the order on screen.
    private var shownAlphabet: AlphabetIndex? {
        guard model.alphabetShown,
              let alphabet = state.currentAlphabet else { return nil }
        return alphabet
    }

    /// The right margin makes room for the strip, as on the library page.
    private var trailingLane: CGFloat {
        let margin = Theme.margin(wide: wide)
        return shownAlphabet == nil ? margin : max(margin, AlphabetRail.width)
    }

    /// The letter of the first loaded title on screen, written only when it changes.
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

    private var header: some View {
        BlurHeader(offset: offset) {
            VStack(alignment: .leading, spacing: 0) {
                ScrollingSubpageHeader(title: collection.name, back: { back() }, distance: titleTravel, bottom: 0) {
                    if wide, state.countShown != nil || state.loads { CountMark(count: state.countShown) }
                }
                .padding(.horizontal, -Theme.margin(wide: wide))
                ShelfControls(state: state, filter: filter,
                               filterOpen: $filterListOpen,
                               sortingOpen: $sortListOpen,
                               offset: offset)
            }
        }
    }

    private func grid(columns: Int, usable: CGFloat) -> some View {
        ScrollViewReader { reader in
        ScrollView {
            if state.items.isEmpty, state.loads {
                GridPlaceholder(columns: columns)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.top, SwiftlyTokens.Spacing.sm)
                    .transition(.opacity)
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Theme.tileSpacing),
                                     count: columns),
                      alignment: .leading, spacing: Theme.gridRowGap) {
                ForEach(state.items) { item in
                    TitleLink(item) {
                        SwiftlyTile(model: model, item: item, width: nil)
                    }
                    .buttonStyle(Theme.PressButton())
                    .swiftlyZoomSource(id: item.id)
                    .tileMenu(item, model: model)
                    .id(item.id)
                    .onAppear {
                        onScreen.ids.insert(item.id)
                        updateTopLetter()
                        guard state.solvesLoadMoreOut(item.id, columns: columns) else { return }
                        Task { await state.loadMore(model, from: source) }
                    }
                    .onDisappear {
                        onScreen.ids.remove(item.id)
                        updateTopLetter()
                    }
                }
                // **After the own parts**, dimmed with the calm capsule; a tap opens the Seerr page.
                if state.filter == .all {
                    ForEach(seerrCards) { card in
                        SeerrTitleLink(card) { SwiftlyTile(card: card) }
                            .buttonStyle(Theme.PressButton())
                    }
                }
            }
            .padding(.leading, Theme.margin(wide: wide))
            .padding(.trailing, trailingLane)
            .padding(.top, SwiftlyTokens.Spacing.sm)
            .padding(.bottom, (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg))
            .opacity(state.items.isEmpty ? 0 : 1)
        }
        .swiftlyNoScrollBars()
        .animation(Theme.reveal, value: state.items.isEmpty)
        // The same measurement as in library and watchlist; see `HeaderScrollDistance`.
        .scrollDistance {
            let clamped = min(max($0, 0), Theme.valueRailsDistance)
            if clamped != offset { offset = clamped }
            titleTravel.setDown($0, until: SwiftlyHeaderTheme.stackedTravel)
        }
        .pointerCalm()
        // Not moved sideways (``ScrollJump/anchor(index:columns:leading:trailing:usable:spacing:)``).
        .onChange(of: jump) { _, new in
            guard let new, let index = state.items.firstIndex(where: { $0.id == new.id }) else { return }
            let anchor = ScrollJump.anchor(index: index, columns: columns, leading: Theme.margin(wide: wide),
                                           trailing: trailingLane, usable: usable, spacing: Theme.tileSpacing)
            withAnimation(Motion.select) { reader.scrollTo(new.id, anchor: anchor) }
        }
        .onScrollPhaseChange { _, phase in
            // A finger on the list ends a running letter jump (`LibraryModel.cancelJump`); its own glide is `.animating`.
            if phase == .interacting { state.cancelJump() }
        }
        .overlay(alignment: .trailing) {
            if let alphabet = shownAlphabet {
                AlphabetRail(index: alphabet, current: topLetter) { letter in
                    Task {
                        guard let id = await state.jumpTarget(letter, model: model, from: source) else { return }
                        jump = ScrollJump(id: id, serial: (jump?.serial ?? 0) + 1)
                    }
                }
                .padding(.trailing, (trailingLane - AlphabetRail.width) / 2)
                .padding(.top, SwiftlyTokens.Spacing.sm)
                .padding(.bottom, SwiftlyTokens.Spacing.xl)
            }
        }
        // The top edge is the veil's alone (the header draws it; no system shade under the status bar).
        .swiftlyTopEdgeIsOurs()
        .modifier(SubpageTitleRest())
        .safeAreaInset(edge: .top, spacing: 0) { header }
        }
    }
}

// MARK: - Placeholder poster

/// **Substitute poster for a collection without its own image**: a mosaic of the
/// posters of its first titles, in the same 2:3 format and with the same corners
/// as any other poster. Without its own image only the film symbol used to appear,
/// which says nothing for a collection of several films whose posters are already
/// there.
///
/// **One row or two depending on count.** A single title fills the whole field,
/// two stand side by side, from three it becomes a 2x2 mosaic, the second row
/// taking whatever remains of the first four.
///
/// The posters come through the same loader as any other (``Picture``/
/// ``ImageCache``), only small: a mosaic tile needs no tile-sized image.
struct CollectionMosaic: View {
    let model: AppModel
    let collection: ItemCollection
    let art: String
    /// `nil`: fills the column, like ``PosterTile`` without a fixed width.
    var width: CGFloat? = nil

    @State private var title: [Item] = []

    private var rails: [[Item]] {
        title.isEmpty ? [] : (title.count > 2 ? [Array(title.prefix(2)), Array(title[2...].prefix(2))]
                                               : [title])
    }

    var body: some View {
        Group {
            if let width {
                content(width: width, height: width * 1.5)
            } else {
                GeometryReader { frameRect in
                    content(width: frameRect.size.width, height: frameRect.size.height)
                }
                .aspectRatio(2.0 / 3.0, contentMode: .fit)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous))
        .task(id: collection.id) {
            let found = await model.collectionPosters(collection, art: art)
            withAnimation(Theme.reveal) { title = Array((found ?? []).prefix(4)) }
        }
    }

    private func content(width: CGFloat, height: CGFloat) -> some View {
        let slot = rails.isEmpty ? [[]] : rails
        let railsHeight = (height - CGFloat(slot.count - 1) * 2) / CGFloat(slot.count)
        return VStack(spacing: 0) {
            ForEach(Array(slot.enumerated()), id: \.offset) { _, stack in
                row(stack, width: width, height: railsHeight)
            }
        }
    }

    private func row(_ stack: [Item], width: CGFloat, height: CGFloat) -> some View {
        let fieldWidth = stack.isEmpty ? width : (width - CGFloat(stack.count - 1) * 2) / CGFloat(stack.count)
        return HStack(spacing: 0) {
            if stack.isEmpty {
                inputField(url: nil, width: fieldWidth, height: height)
            } else {
                ForEach(stack) { entryRecord in
                    inputField(url: model.imageURL(for: entryRecord, maxHeight: 260, portrait: true),
                        width: fieldWidth, height: height)
                }
            }
        }
    }

    private func inputField(url: URL?, width: CGFloat, height: CGFloat) -> some View {
        Picture(url: url, width: width, height: height, corner: 0) {
            Theme.area.overlay {
                Image(icon: "film").foregroundStyle(Theme.font)
            }
        }
    }
}

// MARK: - Filter and sort, shared with the library page

/// The control row below the title of a grid page. It lived in `LibraryView`;
/// the collection page needs exactly the same, and two versions of the same row
/// drift apart.
///
/// **Values, not options.**
///
/// This used to be a horizontally scrolling row of filter chips plus a sort pill:
/// three words of which one lights up, so you must read the color to know the
/// state. The active chip also carried the accent and the pill next to it did not:
/// two questions, two grammars.
///
/// Now two pills show their **value**, and the count on the right. The price is
/// honest: filtering takes two taps instead of one. In return the row fits any
/// iPhone no matter how many filters are added, and the fade mask at the right
/// edge goes away entirely.
///
/// **iPad uses the same pills.** It is the iPhone design on a wider screen, not a
/// different layout with chips.
struct ShelfControls: View {
    let state: LibraryModel
    let filter: [LibraryFilter]
    @Binding var filterOpen: Bool
    @Binding var sortingOpen: Bool
    let offset: CGFloat
    /// Only the count instead of filter and sort, for the list of collections that
    /// needs neither filtering nor reordering.
    var onlyCount: Int?

    /// Wide, the count sits up in the title row (`LibraryView`), not here.
    @Environment(\.wide) private var wide

    var body: some View {
        ValueRail(offset: offset) { row }
    }

    /// The same pills on every width: iPad is the iPhone row, only wider.
    private var row: some View {
        // Chips and count at their natural width; in a window too narrow for them (~284 pt in Split View 1/3) the row
        // scrolls sideways instead of pushing the count out of the frame.
        ViewThatFits(in: .horizontal) {
            rowContent
            ScrollView(.horizontal) { rowContent }.swiftlyNoScrollBars()
            // Room for a tile growing under the pointer (the rail cut the caption and the picture's corners).
            .swiftlyRailHoverRoom()
        }
    }

    private var rowContent: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            if let onlyCount {
                Spacer(minLength: 0)
                if onlyCount > 0, !wide { CountMark(count: onlyCount) }
            } else if state.items.isEmpty, state.disrupted || (!state.loads && !state.isNarrowed) {
                // Nothing to filter or sort: the server did not answer, or the library is empty (a filter that empties the list
                // keeps its chips, `isNarrowed`). The row stays empty at the same height (see below), as on Start.
                Spacer(minLength: 0)
            } else {
                AppParts.chip(state.pillText, symbol: "line.3.horizontal.decrease") { filterOpen = true }
                AppParts.chip(state.sorting.label, symbol: "arrow.up.arrow.down") { sortingOpen = true }
                // Only once we know it. A zero that is not one yet would be a false statement.
                // The count stands right after the chips (decision E:35), not at the far edge.
                if !wide, state.countShown.map({ $0 > 0 }) ?? state.loads { CountMark(count: state.countShown) }
                Spacer(minLength: 8)
            }
        }
        // **The same height as with pills, also without them.**
        //
        // "Collections" shows only the count; its text is shorter than a `ValuePill`
        // (`minHeight: 30`). Without this bound the row jumped up a few points when
        // switching between "All movies" and "Collections", and the count on the right
        // jumped with it. Now the same space stays, with or without pills.
        .frame(minHeight: Theme.pillMinHeight)
    }
}

extension View {
    /// The two sheets for `ShelfControls`. **On the page, not on the header row**;
    /// the reasoning is at `LibraryView.body`.
    func shelfSheets(state: LibraryModel, filter: [LibraryFilter],
                       filterOpen: Binding<Bool>, sortingOpen: Binding<Bool>) -> some View {
        self
            .overlay(alignment: .topTrailing) {
                SwiftlySheet(opened: filterOpen,
                             title: "Filtern",
                             entries: state.sheetRows(offered: filter),
                             label: { $0.label },
                             isSelected: { $0.selected },
                             select: { state.choose($0) },
                             category: { $0.heading.map { LocalizedStringKey($0) } })
            }
            .onChange(of: filterOpen.wrappedValue) { _, open in
                if open { state.sheetOpened(offered: filter) } else { state.sheetClosed() }
            }
            .overlay(alignment: .topTrailing) {
                // The direction sits in the same sheet, under its own heading (B17).
                SwiftlySheet(opened: sortingOpen,
                             title: "Sortieren",
                             entries: SortEntry.all,
                             label: { $0.label },
                             isSelected: { $0.isSelected(in: state) },
                             select: { $0.apply(to: state) },
                             category: { $0 == .turned(false) ? "Reihenfolge" : nil })
            }
            // A filter the page no longer offers (the watchlist, switched off) must not
            // keep narrowing the list with no pill left to undo it.
            .task(id: filter) {
                let kept = state.filter.kept(in: filter)
                if kept != state.filter { state.filter = kept }
            }
    }
}

// MARK: - Detail page: part of the collection

/// **The "Part of the collection" row on the movie page**: the other titles in
/// the collection, in order. Its header opens the collection page.
///
/// It does not ask per title: Jellyfin 10 has no field for it. Membership is in
/// the ``CollectionDirectory``, loaded once per account; only the row's posters
/// come fresh from the server.
///
/// If the collection is missing, so is the row, as with extras. A notice "belongs
/// to no collection" would be an answer nobody asks for.
///
/// **Loading happens on the movie page, not here.** The row used to fetch its own
/// titles and push itself into the page later than everything else; now the movie
/// page waits for it like for extras and similar, and fades everything in together.
struct CollectionRail: View {
    typealias Rail = AppModel.CollectionRailsData

    let model: AppModel
    let title: Item
    let rails: [Rail]

    @Environment(\.wide) private var wide

    private var art: String? { LibraryGenre.art(toType: title.type) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(rails, id: \.collection.id) { rail in
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                    NavigationLink(value: CollectionRoute(collection: rail.collection.item, art: art)) {
                        VStack(alignment: .leading, spacing: 0) {
                            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                                RailTitle(text: "Teil der Sammlung")
                                Image(icon: "chevron.right", size: 13)
                                    .font(.app(size: SwiftlyTokens.TypeScale.labelGroup.size, weight: .semibold))
                                    .foregroundStyle(Theme.font)
                            }
                            Text(verbatim: rail.collection.item.name)
                                #if os(tvOS)
                                .font(Theme.body)
                                #else
                                .growing(15)
                                #endif
                                .foregroundStyle(Theme.fontQuiet)
                                .lineLimit(1)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(Theme.PressButton())
                    .padding(.horizontal, Theme.margin(wide: wide))
                    #if os(tvOS)
                    // A focused tile grows upward: room so it does not touch the name of the collection.
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.sm)
                    #endif

                    ScrollView(.horizontal) {
                        // Lazy: a collection can hold thousands; built at once, 2,000 posters froze the page for minutes.
                        LazyHStack(spacing: Theme.tileSpacing) {
                            ForEach(rail.title) { other in
                                TitleLink(other) {
                                    SwiftlyTile(model: model, item: other)
                                }
                                .buttonStyle(Theme.PressButton())
                                .swiftlyZoomSource(id: other.id)
                            }
                        }
                        .padding(.horizontal, Theme.margin(wide: wide))
                    }
                    .swiftlyNoScrollBars()
                    // Room for a tile growing under the pointer (the rail cut the caption and the picture's corners).
                    .swiftlyRailHoverRoom()
                    .railPaging(.ownPosters)
                }
                .padding(.top, Theme.railsSpacing)
            }
        }
    }
}

/// One row of the sort sheet: an order, or the direction the list runs in.
enum SortEntry: Identifiable, Equatable {
    case order(Sorting)
    case turned(Bool)

    static var all: [SortEntry] { Sorting.allCases.map(SortEntry.order) + [.turned(false), .turned(true)] }

    var id: String {
        switch self {
        case .order(let sorting): sorting.rawValue
        case .turned(let down): down ? "absteigend" : "aufsteigend"
        }
    }

    var label: String {
        switch self {
        case .order(let sorting): sorting.label
        case .turned(let down): down ? String(localized: "Absteigend") : String(localized: "Aufsteigend")
        }
    }

    @MainActor func isSelected(in state: LibraryModel) -> Bool {
        switch self {
        case .order(let sorting): sorting == state.sorting
        case .turned(let down): down == (state.descending ?? state.descendingShown)
        }
    }

    @MainActor func apply(to state: LibraryModel) {
        switch self {
        case .order(let sorting): state.sorting = sorting
        case .turned(let down): state.descending = down
        }
    }
}
