import Foundation
import JellyfinKit
import enum SwiftlyCore.Trouble
import Observation

#if canImport(SwiftlyCore)
/// What the Merkliste needs of the core's list (`RustShelf`); a test gives its own.
@MainActor
protocol WatchlistShelf: AnyObject {
    var rememberedKindArt: String? { get }
    var remembered: (sorting: Sorting, filter: LibraryFilter, descending: Bool) { get }
    var version: UInt64 { get }
    func setKind(art: String?)
    func load(sorting: Sorting, filter: LibraryFilter, descending: Bool?) async -> RustShelf.Page
    func more() async -> RustShelf.Page
    func changed(after seen: UInt64) async
    func settledPage() async -> RustShelf.Page
}

extension RustShelf: WatchlistShelf {}
#endif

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
    /// The first answer failed for a reason that passes by itself.
    private var silent = false
    private var nextPage = MissingPage()
    /// The page waits for a server that is away: for its first answer or for the next page (F-355).
    var waitsForServer: Bool { silent && phase == .failed || nextPage.isMissing && stillMorePresent }

    /// One try the page makes by itself (`asksWhenServerSilent`).
    func askAgain(_ model: AppModel) async {
        if phase == .failed { await load(model, quiet: true) } else if waitsForServer { await loadMore(model) }
    }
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
    @ObservationIgnored private var shelf: (account: Int, shelf: any WatchlistShelf)?
    /// Follows the list after a load (see `follow`): one listener per page object, gone with it.
    @ObservationIgnored private var listWatch: NoticeWatch?
    @ObservationIgnored private let makeShelf: @MainActor (AppModel) -> (any WatchlistShelf)?

    /// `shelf`: where the list comes from; only a test names one.
    init(shelf: @escaping @MainActor (AppModel) -> (any WatchlistShelf)? = {
        $0.rustScreens.shelf(for: $0.session, source: ShelfSource(parent: nil, art: nil), rememberName: "merkliste")
    }) {
        makeShelf = shelf
    }

    /// The core's list for this account, made on first use; its remembered kind and order are shown at once.
    private func coreShelf(_ model: AppModel) -> (any WatchlistShelf)? {
        if let held = shelf, held.account == model.accountSwitch { return held.shelf }
        guard let fresh = makeShelf(model) else { return nil }
        shelf = (model.accountSwitch, fresh)
        adopting = true
        if !genreChosen { genre = fresh.rememberedKindArt }
        if !sortingChosen { sorting = fresh.remembered.sorting }
        adopting = false
        return fresh
    }

    /// **The list is followed after the load.** The core paints its stored first page and counts as settled; the server's
    /// answer comes after that. A load that only took the first of the two kept the titles of the last start until the
    /// next reload (F-379). Loads the core starts by itself (another device) arrive the same way.
    /// `seen` is the version before the load, so an answer that lands between the load and the first step here is not lost.
    private func follow(_ shelf: any WatchlistShelf, after seen: UInt64, as of: String, _ model: AppModel) {
        listWatch = NoticeWatch(Task { [weak self, weak model] in
            var seen = seen
            while !Task.isCancelled {
                await shelf.changed(after: seen)
                // Version first, titles second: what is read is at least as new as what counts as seen.
                let now = shelf.version
                guard !Task.isCancelled, now != seen else { return }
                seen = now
                let page = await shelf.settledPage()
                guard !Task.isCancelled, let self, let model else { return }
                self.takeOver(page, of, model)
            }
        })
    }

    /// The core's whole list as it stands (its next pages included), for the list `of` only. Tiles already on screen are
    /// swapped at a free moment, as on the library pages (`StartApplyGate`).
    private func takeOver(_ page: RustShelf.Page, _ of: String, _ model: AppModel) {
        guard !page.signedOut else { return }
        let apply: @MainActor () -> Void = { [weak self, weak model] in
            guard let self, let model, self.loadedFor == of, of == "\(self.identifier)|\(model.accountSwitch)" else { return }
            if page.offline {
                // Titles on screen stay. With none, the stored empty page was no answer: the server is away.
                guard self.items.isEmpty else { return }
                self.trouble = page.trouble
                self.silent = page.trouble.mayPass
                self.phase = .failed
                return
            }
            model.rustLooks.merge(page.looks) { _, new in new }
            let titles = ListRules.withoutDouble(page.items)
            // An empty first page may be the stored one: `load` says when it counts.
            if titles.isEmpty, self.phase == .loading { return }
            self.items = titles
            self.total = page.total
            self.trouble = .unreachable
            self.silent = false
            self.phase = titles.isEmpty ? .empty : .loaded
        }
        if items.isEmpty { apply() } else {
            StartApplyGate.shared.run(key: "watchlist-\(ObjectIdentifier(self).hashValue)", apply)
        }
    }

    /// How long after the question an empty answer counts as "nothing here". The stored first page answers at once and may
    /// be empty while the server has titles; the page would say "Noch nichts gemerkt" for a blink.
    static let emptyCountsAfter = Duration.milliseconds(500)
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

    /// `quiet`: a try the page makes by itself; the notice stays until the answer is there.
    func load(_ model: AppModel, quiet: Bool = false) async {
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
            #if canImport(SwiftlyCore)
            listWatch = nil
            #endif
        }
        forAccount = model.accountSwitch
        if items.isEmpty, !(quiet && phase == .failed) { phase = .loading }
        // **Capture at the start what is being asked for.** After the response the sort
        // may already be a different one, and a late response would land under the new
        // key.
        var of = "\(identifier)|\(model.accountSwitch)"
        // Another list owes nothing of the one before.
        if loadedFor != of { nextPage = MissingPage() }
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
        // The core's list brings its remembered kind and order on first use: that is what is asked for.
        of = "\(identifier)|\(model.accountSwitch)"
        let seen = shelf.version, asked = ContinuousClock.now
        shelf.setKind(art: genre)
        let core = await shelf.load(sorting: sorting, filter: .watchlist, descending: nil)
        guard myOwn == run, !Task.isCancelled else { return }
        if core.offline || core.signedOut {
            trouble = core.trouble
            silent = core.offline && core.trouble.mayPass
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
        #if canImport(SwiftlyCore)
        follow(shelf, after: seen, as: of, model)
        if items.isEmpty, page.total == 0 {
            try? await Task.sleep(until: asked + Self.emptyCountsAfter)
            guard myOwn == run, items.isEmpty, phase == .loading else { return }
        }
        #endif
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
        let had = items.count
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
        #if canImport(SwiftlyCore)
        nextPage.asked(failed: more.moreFailed, wentOn: items.count > had || !stillMorePresent)
        #endif
    }
}

// `Merkgattung` lives in the package (`Library.swift`); it used to be here
// and so did not reach Linux and Windows.
