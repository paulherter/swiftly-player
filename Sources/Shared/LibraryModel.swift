import Foundation
import JellyfinKit
import enum SwiftlyCore.Trouble
import Observation

/// A library with filter, sorting and paging, for both platforms.
///
/// This existed twice in nearly identical form, with a subtlety easy to miss
/// when rebuilding it: the server can add items between two pages, which
/// would yield a duplicate title and make `ForEach` complain about the
/// duplicate id.
@MainActor
@Observable
final class LibraryModel {
    private(set) var items: [Item] = []
    private(set) var total = 0
    private(set) var loads = true
    /// The server did not answer, as opposed to "nothing here". `HomeModel`
    /// makes the same distinction; without it the library showed an unreachable
    /// server as an empty shelf.
    private(set) var disrupted = false
    /// Why it is disrupted, for the page's own wording; `.unreachable` unless the core named another reason.
    private(set) var trouble = Trouble.unreachable
    /// The last answer was none: the server is away and may come back, also while stored titles stand. The page then asks
    /// again by itself (F-341).
    private(set) var silent = false
    private var loadsPost = false
    /// The count beside the chips: only once the list is known (not while it loads, not when the server did not answer).
    var countShown: Int? { loads || disrupted || total == 0 ? nil : total }
    #if canImport(SwiftlyCore)
    /// The core's grid for the list shown, when `AppModel.coreServes` feeds this page (see `loadRust`).
    @ObservationIgnored private var rustShelf: (key: String, shelf: RustShelf)?
    /// Follows the loads the core starts by itself for the list shown (see `loadRust`).
    @ObservationIgnored private var listWatch: NoticeWatch?
    private var rustMore = false
    private var rustActive = false
    /// What the core says for each tile of this list (title, line, picture), by title id; this list's own,
    /// so another screen's tiles of the same title never change it.
    private(set) var coreLooks: [String: RustTileLook] = [:]
    #endif

    /// The core's wording of one tile while the core feeds this list; `nil` otherwise.
    func coreLook(_ id: String) -> RustTileLook? {
        #if canImport(SwiftlyCore)
        rustActive ? coreLooks[id] : nil
        #else
        nil
        #endif
    }

    /// Which account the contents belong to.
    ///
    /// **The shelf survives an account switch, the view above it not
    /// necessarily.** On the Mac `LibraryView` hangs on `.task(id:)` with
    /// sort and filter; neither changes on a switch, so nothing reloaded and the
    /// previous account's collection stayed until restart. Found in the Mac
    /// session and fixed in the view there; this is the half all platforms share.
    private var forAccount = 0
    /// Counts every load run; only the latest writes. Otherwise runs from
    /// `.task(id:)`, account switches and "Retry" overtake each other, and a
    /// late older one overwrote the newer state.
    private var run = 0

    /// Do the contents still belong to the signed-in account?
    ///
    /// The answer is the same on every platform, the reload trigger is not: on
    /// Apple a view hangs on `.task(id:)`, on Linux and Windows there is no
    /// `onChange` and the counter is compared by hand. So the question lives
    /// here, not the trigger.
    func outdated(_ model: AppModel) -> Bool { forAccount != model.accountSwitch }

    /// **Sort and filter survive a restart.**
    ///
    /// A user's feedback: they sort by most recent because it is practical, and
    /// after leaving and reopening the app they are back at the default. That is
    /// right and not minor: a sort order is a setting, not an action; you choose
    /// it once and expect to find it again.
    ///
    /// It is remembered **per place**, not globally: movies by year and series by
    /// date added is a sensible combination, and a shared value would play them
    /// against each other. `rememberName` tells them apart; without a name nothing
    /// is remembered.
    ///
    /// A place with a name starts on the core's default order ("Recently added", ``Sorting/pageDefault``) until the
    /// viewer picks another; a list without a name (a collection) starts by name, as the core does.
    ///
    /// **The core owns it** (sort, direction and filter, remembered per place under `sortierung.<name>`, `richtung.<name>`,
    /// `filter.<name>`): the page shows the core's values from the moment its list exists (`adoptRemembered`) and only
    /// hands over what the viewer picks. Before, the page kept a second copy in `UserDefaults` that could disagree.
    var sorting: Sorting = .name { didSet { if !adopting { sortingChosen = true; if oldValue != sorting { descending = nil } } } }
    /// The direction the viewer turned the list to; `nil` keeps the core's (a new sort starts in its own direction,
    /// the core stores a turned one per library). A change reloads (it is part of ``identifier``).
    var descending: Bool?
    /// The direction the list is shown in, as the core reported it with the last page.
    private(set) var descendingShown = false
    var filter: LibraryFilter = .all { didSet { if !adopting { filterChosen = true } } }
    /// The viewer (or a jump) picked these on this page; until then the core's remembered values are shown.
    @ObservationIgnored private var sortingChosen = false
    @ObservationIgnored private var filterChosen = false
    /// True while the page takes the core's values over (`init`, `adoptRemembered`): no pick, nothing to hand over.
    @ObservationIgnored private var adopting = true
    /// Years and language the core narrows to (`"2010-2019|deu"`), remembered by the core. A change reloads
    /// (it is part of ``identifier``). Always `"|"` where the core does not feed the list.
    private(set) var narrowing = "|"

    /// One row of the filter sheet: the core's, or a plain status row where the core does not feed the list.
    struct SheetRow: Identifiable {
        let id: String
        let label: String
        let selected: Bool
        /// The group heading drawn above this row.
        let heading: String?
        #if canImport(SwiftlyCore)
        let pick: CoreFilterPick?
        #endif
    }
    #if canImport(SwiftlyCore)
    /// The core's sheet while it feeds this list; refreshed while the sheet is open.
    private(set) var coreSheet: CoreFilterSheet?
    #endif
    @ObservationIgnored private var sheetWatch: Task<Void, Never>?
    @ObservationIgnored private var offeredLast: [LibraryFilter] = []

    /// Name under which both are stored; `nil` means not at all.
    private let rememberName: String?

    /// The class is `@Observable`, so `didSet` runs in `init` too: `adopting` keeps these defaults from counting as picks.
    init(rememberName: String? = nil) {
        self.rememberName = rememberName
        if rememberName != nil { sorting = .pageDefault }
        adopting = false
        #if DEBUG
        // `-SwiftlyLiveSort name|neueste|bewertung|erscheinung`: pins the order of every list for this run, so a proof run
        // can open a long name-sorted list without UI input (the alphabet strip, the scroll indicator).
        if rememberName != nil, let pinned = LiveRun.pinnedSort { sorting = pinned }
        #endif
    }

    /// The core's remembered order, direction and filter of this place, shown as they are (no pick, no reload of its
    /// own): called when the core's list for this page exists. What the viewer already picked here stays.
    fileprivate func adoptRemembered(sorting core: Sorting, filter coreFilter: LibraryFilter, descending down: Bool) {
        adopting = true
        defer { adopting = false }
        if !sortingChosen { sorting = core }
        if !filterChosen { filter = coreFilter }
        descendingShown = down
    }

    /// Hands the order of a place without a page in memory to the core (``AppModel/openLibrary(_:)``): its list for that
    /// place starts in this order. The core keeps it, the page keeps no copy.
    static func remember(_ sorting: Sorting, for rememberName: String) {
        #if canImport(SwiftlyCore)
        RustHomeFeed.core.rememberLibrarySorting(rememberName: rememberName, sorting: sorting.rust)
        #endif
    }

    /// If either changes, reload.
    var identifier: String {
        let base = narrowing == "|" ? "\(sorting.rawValue)|\(filter.rawValue)" : "\(sorting.rawValue)|\(filter.rawValue)|\(narrowing)"
        return descending.map { base + ($0 ? "|ab" : "|auf") } ?? base
    }

    /// What the filter pill shows: the core's text (status, year span, language) while it feeds the list.
    var pillText: String {
        #if canImport(SwiftlyCore)
        // `filter` and `narrowing` are what the view observes; the core's text follows them.
        _ = (filter, narrowing)
        if rustActive, let shelf = rustShelf?.shelf { return shelf.pillText }
        #endif
        return filter.label
    }

    /// The rows of the filter sheet, flattened: the core's lines (group headings sit on the first row of a
    /// group, a group still loading is one line without a pick).
    func sheetRows(offered: [LibraryFilter]) -> [SheetRow] {
        #if canImport(SwiftlyCore)
        if rustActive, let sheet = coreSheet {
            return sheet.lines.enumerated().map { entry in
                SheetRow(id: "c\(entry.offset)", label: entry.element.label, selected: entry.element.selected,
                         heading: entry.element.heading, pick: entry.element.pick)
            }
        }
        return offered.map { SheetRow(id: "s.\($0.rawValue)", label: $0.label, selected: $0 == filter,
                                      heading: nil, pick: .status(filter: $0.rust)) }
        #else
        return offered.map { SheetRow(id: "s.\($0.rawValue)", label: $0.label, selected: $0 == filter, heading: nil) }
        #endif
    }

    /// The sheet is about to open: the core fetches years and languages; the rows follow while it loads.
    func sheetOpened(offered: [LibraryFilter]) {
        #if canImport(SwiftlyCore)
        offeredLast = offered
        sheetWatch?.cancel()
        guard rustActive, let shelf = rustShelf?.shelf else { return }
        // **The version is noted before the core is asked.** A server next door answers before this task takes its
        // first step; noted inside the task, the answer was already "seen" and the two groups stayed on "…" for good.
        let before = shelf.version
        shelf.openSheet()
        coreSheet = shelf.filterSheet(offered: offered)
        sheetWatch = Task { [weak self] in
            var seen = before
            while !Task.isCancelled {
                await shelf.changed(after: seen)
                guard !Task.isCancelled, let self else { return }
                // Version first, rows second: what is read is at least as new as what counts as seen.
                seen = shelf.version
                self.coreSheet = shelf.filterSheet(offered: self.offeredLast)
            }
        }
        #endif
    }

    func sheetClosed() { sheetWatch?.cancel() }

    /// A row was picked. Status goes through ``filter`` (its own store); years and language go to the core,
    /// which remembers and reloads; the page follows through ``identifier``.
    func choose(_ row: SheetRow) {
        #if canImport(SwiftlyCore)
        guard let pick = row.pick else { return }
        switch pick {
        case .status(let value):
            // The core takes the status at once (the pill follows); `filter` is the page's own store and trigger.
            rustShelf?.shelf.pick(pick)
            filter = LibraryFilter(rust: value)
            if let shelf = rustShelf?.shelf { coreSheet = shelf.filterSheet(offered: offeredLast) }
        case .years, .language:
            guard let shelf = rustShelf?.shelf else { return }
            shelf.pick(pick)
            coreSheet = shelf.filterSheet(offered: offeredLast)
            narrowing = shelf.narrowingKey
        }
        #else
        if let match = LibraryFilter.allCases.first(where: { "s.\($0.rawValue)" == row.id }) { filter = match }
        #endif
    }

    /// Anything narrows the list: a status filter, a year span or a language.
    var isNarrowed: Bool { filter != .all || narrowing != "|" }

    /// Back to the whole list: status, years and language (the empty state's "Filter zurücksetzen").
    func resetNarrowing() {
        #if canImport(SwiftlyCore)
        if let shelf = rustShelf?.shelf {
            shelf.pick(.years(years: nil))
            shelf.pick(.language(language: nil))
            narrowing = shelf.narrowingKey
            coreSheet = shelf.filterSheet(offered: offeredLast)
        }
        #endif
        filter = .all
    }

    // MARK: Letter strip

    /// The index of this list (``AlphabetIndex``): letters, years or ratings,
    /// whatever the order is; `nil` until loaded.
    private(set) var alphabet: AlphabetIndex?
    private var alphabetFor: String?

    /// Fetches the whole list once per list (source, order, filter, account), slim, and
    /// builds the index for its order.
    func loadAlphabet(_ model: AppModel, from source: ShelfSource?) async {
        guard let source else { alphabet = nil; alphabetFor = nil; return }
        let key = "\(source.key)|\(identifier)|\(model.accountSwitch)"
        guard alphabetFor != key else { return }
        let asked = sorting
        #if canImport(SwiftlyCore)
        // The core builds the strip from the full titles (sort names, dates), whole list fetched once. Where the core
        // serves the list it is the only source: the page task usually asks before the core's first page is in (no
        // shelf yet), and a strip built here from a second fetch would never be the one the core's jumps and keys
        // read. So it waits for the page (`loadRust` asks again when the page is in) and never falls through.
        if model.coreServes {
            guard rustActive, loadedFor == "\(source.key)|\(identifier)|\(forAccount)", let shelf = rustShelf?.shelf
            else { return }
            let fresh = await shelf.alphabet()
            guard sorting == asked, rustActive else { return }
            if alphabet != fresh { alphabet = fresh }  // the stored strip stays when it was right: no redraw
            alphabetFor = key
            return
        }
        #endif
        // Only the name order has a strip (as in the core); another order shows none and fetches nothing.
        guard asked == .name else {
            alphabet = AlphabetIndex(entries: [], count: 0, sorting: asked, monthly: false)
            alphabetFor = key
            return
        }
        guard let list = await model.indexList(from: source, sorting: asked, filter: filter) else { return }
        // Another order was picked meanwhile: its own load builds its index.
        guard sorting == asked else { return }
        alphabet = AlphabetIndex(items: list, sorting: asked)
        alphabetFor = key
    }

    /// The index if it belongs to the order on screen. Right after switching the order the
    /// old one would point at the wrong titles.
    var currentAlphabet: AlphabetIndex? {
        alphabet.flatMap { $0.sorting == sorting && $0.isUseful ? $0 : nil }
    }

    @ObservationIgnored private var jumpAsked = 0

    /// The strip key of a title the grid shows: the core's from the full title when it feeds the grid (the
    /// tiles are stand-ins without sort name or dates), else the index's own.
    func key(of item: Item, in alphabet: AlphabetIndex) -> String {
        #if canImport(SwiftlyCore)
        if rustActive, let key = rustShelf?.shelf.key(of: item.id) { return key }
        #endif
        return alphabet.key(of: item)
    }

    /// The id of the first loaded title under a strip key, `nil` while it is not loaded yet.
    private func target(of letter: String, in alphabet: AlphabetIndex) -> String? {
        #if canImport(SwiftlyCore)
        if rustActive, let shelf = rustShelf?.shelf { return shelf.jumpTargetID(letter) }
        #endif
        // The Swift list's tiles carry no sort name either: the strip's own position is the target.
        let start = alphabet.entries.first { $0.letter == letter }?.first ?? 0
        return items.indices.contains(start) ? items[start].id : nil
    }

    /// A hand on the list ends a running letter jump: it neither keeps loading pages nor scrolls back afterwards.
    func cancelJump() { jumpAsked += 1 }

    /// **The title to scroll to for a letter**, loading until it is there. The core's `jump_target` gives the
    /// letter's position in the whole list and sizes the next load more to reach it in one request, so this only
    /// asks again after each answer (no page-size arithmetic of its own, the same call on every platform).
    func jumpTarget(_ letter: String, model: AppModel, from source: ShelfSource) async -> String? {
        guard alphabet != nil else { return nil }
        // Swiping over the rail asks for many letters; only the newest may scroll, even when
        // an older one finishes loading later.
        jumpAsked += 1
        let asked = jumpAsked
        for _ in 0..<20 {
            // Someone took over by hand (`cancelJump`) or asked another letter: stop loading pages nobody waits for.
            guard asked == jumpAsked else { return nil }
            guard let alphabet else { return nil }
            if let id = target(of: letter, in: alphabet) {
                return asked == jumpAsked ? id : nil
            }
            guard stillMorePresent else { break }
            // A page being appended right now blocks `loadMore`; wait for it instead of giving up.
            if loadsPost || loads {
                try? await Task.sleep(for: .milliseconds(100))
                continue
            }
            let before = items.count
            await loadMore(model, from: source)
            if items.count == before { break }
        }
        return items.last?.id
    }

    /// Whether there is more beyond what is already shown.
    /// **Loading more failed** (tunnel, server briefly down). Without this the
    /// skeleton row stayed forever as if more were coming; the view now shows a
    /// tappable row.
    private(set) var loadMoreFailed = false
    /// The next page is still owed, also while it is asked for again; `loadMoreFailed` is only what the row shows.
    private var nextPage = MissingPage()
    /// The page waits for a server that is away: for its first answer or for the next page (F-355).
    var waitsForServer: Bool { silent || nextPage.isMissing && stillMorePresent }

    /// One try the page makes by itself (`asksWhenServerSilent`): the list first, then the page that is still missing.
    func askAgain(_ model: AppModel, from source: () -> ShelfSource?, load: () async -> Void) async {
        if silent { await load() }
        guard !silent, waitsForServer, let source = source() else { return }
        await loadMore(model, from: source, quiet: true)
    }

    var stillMorePresent: Bool {
        #if canImport(SwiftlyCore)
        if rustActive { return rustMore }
        #endif
        return filterRef == nil ? ListRules.stillMorePresent(loaded: items.count, total: total)
                    : ListRules.stillMorePresent(loaded: rawOffset, total: rawTotal)
    }

    /// **Several libraries are sifted** (``TitleFilter``). Paging then follows the
    /// server's response, not what remained: `rawOffset` is how much the server
    /// has delivered so far, `rawTotal` how much it has.
    private var filterRef: TitleFilter?
    private var rawOffset = 0
    private var rawTotal = 0

    /// Whether this tile triggers loading more: any of the last three rows,
    /// see `ListRules.postLoadSection`.
    func solvesLoadMoreOut(_ id: String, columns: Int) -> Bool {
        listEnd.appeared(id, columns: columns)
        return ListRules.postLoadSection(id, in: items, columns: columns)
    }

    @ObservationIgnored private var listEnd = ListEnd()

    /// **The next page after a list was taken over in place** (F-442): its tiles already stand, so none of them appears and asks.
    /// Ends with the list, with a failure, or as soon as a page brings nothing new.
    private func goOnByItself(_ model: AppModel, from source: ShelfSource) {
        Task { [weak self, weak model] in
            // Read here: the load that hands the list over names it only after this call.
            let of = self?.loadedFor
            while let self, let model, self.loadedFor == of, !self.loads, !self.loadsPost, !self.outdated(model) {
                let before = self.items.map(\.id)
                guard self.listEnd.asks(before, more: self.stillMorePresent, page: AppModel.pagesSize) else { return }
                await self.loadMore(model, from: source, quiet: true)
                self.listEnd.asked(before, now: self.items.map(\.id))
            }
        }
    }

    /// What `items` was loaded for: library, sort, filter, account.
    /// Same means refresh only; different means replace.
    private var loadedFor: String?

    /// The same with a ready-made source: "All" across libraries, or a
    /// collection. `nil` means there is nothing in this area.
    ///
    /// `quiet`: a try the page makes by itself while the server is silent. What stands (the notice, stored titles) stays
    /// until the answer is there, instead of placeholders with every try.
    func load(_ model: AppModel, from source: ShelfSource?, quiet: Bool = false) async {
        run += 1
        let myOwn = run
        // **Empty right after an account switch.** Otherwise the previous account's
        // titles stayed until the response arrived and were then swapped. This way
        // placeholders show until the new account fades in at once.
        if outdated(model) {
            items = []
            total = 0
            filterRef = nil
            loadedFor = nil
        }
        if !quiet || !silent || !model.coreServes {
            loads = items.isEmpty
            disrupted = false
            trouble = .unreachable
            silent = false
        }
        loadMoreFailed = false
        forAccount = model.accountSwitch
        // Another list owes nothing of the one before.
        if source.map({ "\($0.key)|\(identifier)|\(forAccount)" }) != loadedFor { nextPage = MissingPage() }
        guard let source else {
            // Two cases look the same here: a server without a library of this type,
            // and one that did not answer at all. Tell them apart by whether any
            // libraries are known.
            disrupted = model.views.isEmpty
            silent = disrupted
            loads = false
            return
        }
        #if canImport(SwiftlyCore)
        if model.coreServes {
            await loadRust(model, from: source, run: myOwn)
            if myOwn == run {
                loads = false
                // The strip follows the page it belongs to (the page's own task may have asked too early).
                if model.alphabetShown { await loadAlphabet(model, from: source) }
            }
            return
        }
        rustActive = false
        #endif
        // CORE-GAP: the loading below (`items`, `titleFilter`, `fill`) still serves the tvOS library tiles
        // and sessions the core cannot serve; where the core feeds the grid the alphabet strip is the
        // core's too (`RustShelf.alphabet`).
        if source.isFiltering {
            await filteredLoad(model, from: source, run: myOwn)
            if myOwn == run { loads = false }
            return
        }
        filterRef = nil
        // **When refreshing, fetch as many as are already shown** (up to 300):
        // otherwise someone who finished something at title 90 found an old
        // progress bar there, since only the first 60 were fresh.
        let forRetrieval = "\(source.key)|\(identifier)|\(forAccount)"
        let reach = loadedFor == forRetrieval
            ? min(300, max(AppModel.pagesSize, items.count)) : AppModel.pagesSize
        let answer = await model.items(from: source, sorting: sorting,
                                        filter: filter, since: 0, count: reach)
        // A newer run is in flight; it writes, this one does not.
        guard myOwn == run else { return }
        if let page = answer {
            // This runs again when returning from a detail page and must not shrink
            // to the first page, see `auffrischen`.
            let of = "\(source.key)|\(identifier)|\(forAccount)"
            items = loadedFor == of
                ? ListRules.refresh(page.title, in: items,
                                           totalBefore: total, totalNow: page.total)
                : ListRules.withoutDouble(page.title)
            loadedFor = of
            total = page.total
        } else if !Task.isCancelled {
            // If something is already shown it stays; what was loaded did not become
            // wrong just because the follow-up failed.
            //
            // **A cancellation is not an outage.** `.task(id:)` cancels the old task when
            // the id changes; the running request then returns as a failure and used to
            // look like a silent server. The page showed "No contact with the server"
            // over the posters its successor had just loaded.
            disrupted = items.isEmpty
            silent = true
        }
        loads = false
    }

    /// `quiet`: a try the page makes by itself; "Erneut versuchen" stays where it is until the page is there.
    func loadMore(_ model: AppModel, from source: ShelfSource, quiet: Bool = false) async {
        let count = AppModel.pagesSize
        // **Nothing is appended after an account switch.** What is shown belongs to
        // the previous account; the second page would come from the new one, and
        // together they would form a collection that exists nowhere. Loading more
        // without reloading first yields nothing here.
        guard !outdated(model) else { return }
        guard stillMorePresent, !loadsPost, !loads else { return }
        // Locked before the first `await`: otherwise two tiles of the loading area
        // get through at the same time.
        loadsPost = true
        defer { loadsPost = false }
        let before = loadedFor
        let had = items.count
        if !quiet { loadMoreFailed = false }
        #if canImport(SwiftlyCore)
        if rustActive, let shelf = rustShelf {
            let page = await shelf.shelf.more()
            guard loadedFor == before, rustShelf?.key == shelf.key else { return }
            adoptRust(page, model)
            nextPage.asked(failed: page.moreFailed, wentOn: items.count > had || !stillMorePresent)
            return
        }
        #endif
        if source.isFiltering, var s = filterRef {
            let filled = await fill(model, from: source, filterRef: &s,
                                         since: rawOffset, first: count)
            guard loadedFor == before else { return }
            guard let (new, offset, raw) = filled else {
                if !Task.isCancelled { nextPageFailed() }
                return
            }
            filterRef = s
            items = ListRules.append(new, an: items)
            rawOffset = offset
            rawTotal = raw
            nextPageCame()
            return
        }
        guard let page = await model.items(from: source, sorting: sorting,
                                            filter: filter, since: items.count, count: count)
        else {
            if !Task.isCancelled { nextPageFailed() }
            return
        }
        // If it was re-sorted or filtered meanwhile, the page belongs to a different
        // list.
        guard loadedFor == before else { return }
        items = ListRules.append(page.title, an: items)
        total = page.total
        nextPageCame()
    }

    private func nextPageFailed() {
        loadMoreFailed = true
        nextPage.asked(failed: true, wentOn: false)
    }

    private func nextPageCame() {
        loadMoreFailed = false
        nextPage.asked(failed: false, wentOn: true)
    }

    // MARK: Filtered

    /// First page from several libraries. When returning from a detail page,
    /// refetch as far as was already paged, in one go, so the list does not shrink
    /// to the first page while tile progress stays fresh.
    private func filteredLoad(_ model: AppModel, from source: ShelfSource, run myOwn: Int) async {
        let of = "\(source.key)|\(identifier)|\(forAccount)"
        let fetched = await model.titleFilter(source, filter: filter)
        guard myOwn == run else { return }
        guard var newFilter = fetched else {
            if !Task.isCancelled { disrupted = items.isEmpty }
            return
        }
        let first = max(AppModel.pagesSize, loadedFor == of ? rawOffset : 0)
        let filled = await fill(model, from: source, filterRef: &newFilter, since: 0, first: first)
        guard myOwn == run else { return }
        guard let (new, offset, raw) = filled else {
            if !Task.isCancelled { disrupted = items.isEmpty }
            return
        }
        filterRef = newFilter
        items = new
        rawOffset = offset
        rawTotal = raw
        total = newFilter.total
        loadedFor = of
    }

    /// Fetches pages until something remains. A page can consist almost entirely
    /// of duplicates; then no new tile would appear to trigger the next load and
    /// the list would stall.
    private func fill(_ model: AppModel, from source: ShelfSource, filterRef: inout TitleFilter,
                         since start: Int, first: Int) async -> ([Item], Int, Int)? {
        var new: [Item] = []
        var offset = start
        var raw = 0
        var count = first
        repeat {
            guard let page = await model.items(from: source, sorting: sorting,
                                                filter: filter, since: offset, count: count)
            else { return nil }
            new += filterRef.seven(page.title)
            offset += page.title.count
            raw = page.total
            count = AppModel.pagesSize
            if page.title.isEmpty { break }
        } while new.count < AppModel.pagesSize / 2 && offset < raw
        return (new, offset, raw)
    }
}

#if canImport(SwiftlyCore)
extension LibraryModel {
    /// The same job as the Swift loading, with the Rust core's library grid as the source (`RustShelf`):
    /// the first page, sort order, filter and paging come from the core; the tiles are `Item` stand-ins
    /// plus a `RustTileLook` each. When the core cannot serve this list (a core error, signed out) the page shows the server as out of reach, there is no second path.
    fileprivate func loadRust(_ model: AppModel, from source: ShelfSource, run myOwn: Int) async {
        let key = "\(source.key)|\(forAccount)"
        let shelf: RustShelf
        if let held = rustShelf, held.key == key {
            shelf = held.shelf
        } else {
            guard let fresh = model.rustScreens.shelf(for: model.session, source: source, rememberName: rememberName) else {
                disrupted = items.isEmpty
                silent = false
                return
            }
            shelf = fresh
            rustShelf = (key, fresh)
            narrowing = fresh.narrowingKey
            let kept = fresh.remembered
            adoptRemembered(sorting: kept.sorting, filter: kept.filter, descending: kept.descending)
        }
        listEnd.loadedAnew()
        let page = await shelf.load(sorting: sorting, filter: filter, descending: descending)
        guard myOwn == run, !Task.isCancelled else { return }
        descendingShown = page.descending
        if page.signedOut {
            rustShelf = nil
            disrupted = items.isEmpty
            silent = false
            return
        }
        adoptRust(page, model, inPlace: source)
        // The strip stored with the cached page comes in the same update as the tiles; `loadAlphabet` refreshes it.
        if model.alphabetShown, alphabetFor != "\(source.key)|\(identifier)|\(model.accountSwitch)",
           let known = shelf.alphabetNow(), known.sorting == sorting { alphabet = known }
        loadedFor = "\(source.key)|\(identifier)|\(forAccount)"
        disrupted = page.offline && items.isEmpty
        trouble = disrupted ? page.trouble : .unreachable
        silent = page.offline && page.trouble.mayPass
        // **A load the core starts by itself is taken over too** (a delete from the server, another device, the socket
        // marking the lists stale): the tiles followed only this page's own loads before, so a deleted series stayed in
        // the list. While a load or a next page of this page runs, that one adopts.
        let loaded = loadedFor
        listWatch = NoticeWatch(Task { [weak self, weak model] in
            await shelf.follow { page in
                guard let self, let model, !self.loads, !self.loadsPost, self.loadedFor == loaded,
                      !page.signedOut, !page.offline else { return }
                // An answer that got through ends the notice, whoever asked for it.
                self.disrupted = false
                self.trouble = .unreachable
                self.silent = false
                self.adoptRust(page, model, inPlace: source)
            }
        })
    }

    /// `inPlace`: a swap of tiles already on screen waits for a free moment (`StartApplyGate`, as Start's rows do), so no
    /// tile moves under a finger or inside the player's closing slide. Appending a next page does not shift tiles and
    /// never waits.
    fileprivate func adoptRust(_ page: RustShelf.Page, _ model: AppModel, inPlace source: ShelfSource? = nil) {
        guard let source, !items.isEmpty else { applyRust(page, model); return }
        let mine = run
        StartApplyGate.shared.run(key: "grid-\(ObjectIdentifier(self).hashValue)") { [weak self] in
            guard let self, self.run == mine else { return }
            self.applyRust(page, model)
            self.goOnByItself(model, from: source)
        }
    }

    private func applyRust(_ page: RustShelf.Page, _ model: AppModel) {
        model.rustLooks.merge(page.looks) { _, new in new }
        coreLooks = page.looks
        items = ListRules.withoutDouble(page.items)
        total = page.total
        rustMore = page.more
        loadMoreFailed = page.moreFailed
        rustActive = true
    }
}
#endif

#if DEBUG
extension LibraryModel {
    /// Snapshot tests only (`Tests/SwiftUIParity`): fills the shelf without a server.
    func seedForSnapshot(_ items: [Item], total: Int? = nil) {
        self.items = items
        self.total = total ?? items.count
        loads = false
    }
}
#endif

extension Sorting {
    /// The order a library page starts on until the viewer picks another: the core's rule ("Recently added"),
    /// the same function Android reads. A list without a remember name (a collection) starts by name.
    /// Without the core (`RustHome.swift` is not built) the same value, written out.
    static var pageDefault: Sorting { coreDefaultPageSorting() }
}
