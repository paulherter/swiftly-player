import Foundation
import JellyfinKit
import enum SwiftlyCore.Trouble
import Observation

/// What is bookmarked, across all libraries.
///
/// **A library like any other, except its boundary is the bookmark.** Not a
/// folder on disk but what the user tapped, so movies and series are mixed here.
/// To separate them use the type pill; that is the same question as in the
/// library, one level higher.
///
/// Layout and components are those of the library page: header with title,
/// control row with values and count badge, grid below. A page type of its own
/// would be a second grammar for the same thing.
@MainActor
@Observable
final class WatchlistModel {
    private(set) var items: [Item] = []
    private(set) var total = 0
    /// **One state for the page, not flags.** `empty` only once the server said 0 *and* the libraries were known: a query
    /// before them answered "nothing" for a full list (the page showed the skeleton, then "Noch nichts gemerkt").
    enum Phase: Equatable { case loading, loaded, empty, failed }
    private(set) var phase = Phase.loading
    var loads: Bool { phase == .loading }
    private var loadsPost = false

    /// `nil` means movies **and** series.
    ///
    /// **The core owns kind and order** (`gattung.merkliste`, `sortierung.merkliste`, the same keys as before, so a
    /// choice made with an older version is kept): the page shows what the core remembered once its list exists and
    /// hands over only what the viewer picks.
    var genre: String? { didSet { if !adopting { genreChosen = true } } }
    /// Most recently bookmarked first, which is the order a watchlist is read in.
    /// A-Z would be the order of a shelf, not of an intention.
    ///
    /// **And what is chosen once is there the next time.** The same rule as in
    /// `LibraryModel`, the same reasoning: a sort order is a setting, not an
    /// action.
    var sorting: Sorting = .latest { didSet { if !adopting { sortingChosen = true } } }

    /// The viewer picked these on this page; until then the core's remembered values are shown.
    @ObservationIgnored private var genreChosen = false
    @ObservationIgnored private var sortingChosen = false
    /// True while the page takes the core's values over (`@Observable` runs `didSet` in `init` too).
    @ObservationIgnored private var adopting = false
    #if canImport(SwiftlyCore)
    /// The core's Merkliste list of the account it was made for.
    @ObservationIgnored private var shelf: (account: Int, shelf: RustShelf)?

    /// The core's list for this account, made on first use; its remembered kind and order are shown at once.
    private func coreShelf(_ model: AppModel) -> RustShelf? {
        if let held = shelf, held.account == model.accountSwitch { return held.shelf }
        guard let fresh = model.rustScreens.shelf(for: model.session, source: ShelfSource(parent: nil, art: nil),
                                                  rememberName: "merkliste") else { return nil }
        shelf = (model.accountSwitch, fresh)
        adopting = true
        if !genreChosen { genre = fresh.rememberedKindArt }
        if !sortingChosen { sorting = fresh.remembered.sorting }
        adopting = false
        return fresh
    }
    #endif

    var identifier: String { "\(genre ?? "-")|\(sorting.rawValue)" }
    var stillMorePresent: Bool { ListRules.stillMorePresent(loaded: items.count, total: total) }

    func solvesLoadMoreOut(_ id: String, columns: Int) -> Bool {
        ListRules.postLoadSection(id, in: items, columns: columns)
    }

    /// The same distinction as in `LibraryModel`: the same list is refreshed,
    /// not cut back to the first page.
    private var loadedFor: String?

    /// **The fetch failed, which is not "nothing bookmarked".**
    ///
    /// `remembered` returns `nil` on a failure and an empty page for an empty list;
    /// only `if let` was checked here, and the `else` case fell through silently. The
    /// view saw an empty `items` and said "Nothing bookmarked yet", for a watchlist
    /// that may be full. `HomeModel` and `LibraryModel` make the same
    /// distinction.
    var disrupted: Bool { phase == .failed }
    /// Why it is disrupted (the error page words, icon and buttons).
    private(set) var trouble = Trouble.unreachable

    /// Which account state `items` belongs to (`nil`: nothing loaded yet).
    private var forAccount: Int?
    /// Counts every load run; only the newest writes. A run cancelled by
    /// `.task(id:)` (sort or type changed quickly) would otherwise say "failed" and
    /// "done" while the new one was still running.
    private var run = 0

    func load(_ model: AppModel) async {
        run += 1
        let myOwn = run
        // **Another account: leave nothing of the previous one.** Otherwise the page
        // showed the previous profile's watchlist until the response, or, if the last
        // fetch had failed, "Server went away" / "Nothing bookmarked yet" before the
        // first load. Like `LibraryModel.veraltet(_:)`.
        if let forAccount, forAccount != model.accountSwitch {
            items = []
            total = 0
            phase = .loading
            loadedFor = nil
        }
        forAccount = model.accountSwitch
        if items.isEmpty { phase = .loading }
        // **Capture at the start what is being asked for.** After the response the sort
        // may already be a different one, and a late response would land under the new
        // key.
        let of = "\(identifier)|\(model.accountSwitch)"
        // On refresh fetch as much as is already shown (up to 300); see
        // `LibraryModel.load`.
        let reach = loadedFor == of
            ? min(300, max(AppModel.pagesSize, items.count)) : AppModel.pagesSize
        #if canImport(SwiftlyCore)
        guard let shelf = coreShelf(model) else {
            phase = items.isEmpty ? .failed : phase
            trouble = .unreachable
            return
        }
        _ = reach
        shelf.setKind(art: genre)
        let core = await shelf.load(sorting: sorting, filter: .watchlist)
        guard myOwn == run, !Task.isCancelled else { return }
        if core.offline || core.signedOut {
            trouble = core.trouble
            if items.isEmpty { phase = .failed }
            return
        }
        model.rustLooks.merge(core.looks) { _, new in new }
        let answer: (title: [Item], total: Int)? = (core.items, core.total)
        #else
        let answer = await model.remembered(art: genre, sorting: sorting, since: 0,
                                           count: reach)
        guard myOwn == run, !Task.isCancelled else { return }
        #endif
        trouble = answer == nil ? model.lastTrouble : .unreachable
        guard let page = answer else {
            phase = .failed
            return
        }
        // The same rule as on the home page; see `ListRules`.
        items = loadedFor == of
            ? ListRules.refresh(page.title, in: items, totalBefore: total, totalNow: page.total)
            : ListRules.withoutDouble(page.title)
        loadedFor = of
        total = page.total
        let librariesKnown = !model.views.isEmpty || model.viewsLoad != .loading
        if !items.isEmpty { phase = .loaded }
        else if page.total == 0, librariesKnown { phase = .empty }
        // Libraries not there yet: stay on the skeleton; the page loads again when they arrive.
        else { phase = .loading }
    }

    func loadMore(_ model: AppModel) async {
        guard stillMorePresent, !loadsPost, !loads else { return }
        loadsPost = true
        defer { loadsPost = false }
        let before = loadedFor
        let whatFor = identifier
        #if canImport(SwiftlyCore)
        guard let shelf = coreShelf(model) else { return }
        let more = await shelf.more()
        guard loadedFor == before, identifier == whatFor else { return }
        model.rustLooks.merge(more.looks) { _, new in new }
        let page: (title: [Item], total: Int) = (more.items, more.total)
        #else
        guard let page = await model.remembered(art: genre, sorting: sorting,
                                               since: items.count),
              loadedFor == before, identifier == whatFor else { return }
        #endif
        // Append only what is really new: the server may return a page twice, and
        // `ForEach` complains about the duplicate id.
        items = ListRules.append(page.title, an: items)
        total = page.total
    }
}

// `Merkgattung` lives in the package (`Library.swift`); it used to be here
// and so did not reach Linux and Windows.
