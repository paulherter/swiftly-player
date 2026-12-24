import JellyfinKit
import Observation

/// All titles of a genre, page by page: one model for the iPhone, iPad and Mac page and the Apple TV's.
///
/// The Apple TV asked once for 200 titles and stopped there (F-58).
@MainActor
@Observable
final class GenreModel {
    /// One page of the genre from the server: how many, from which entry. `nil` means the server did not answer.
    typealias Fetch = @MainActor (_ count: Int, _ since: Int) async -> (items: [Item], total: Int)?

    private(set) var items: [Item] = []
    /// Titles the server has in total, for the count badge and the question "is there more".
    private(set) var total = 0
    private(set) var loads = true
    /// The fetch failed, which is not the same as "the genre is empty".
    private(set) var disrupted = false
    /// The next page did not come. Stays until one does, so a retry button keeps the focus while it is asked again.
    private(set) var moreFailed = false

    @ObservationIgnored private var nextPage = MissingPage()
    /// The page waits for a server that is away: for its first answer or for the next page (F-355).
    private(set) var waitsForServer = false

    /// One try the page makes by itself (`asksWhenServerSilent`).
    func askAgain(_ fetch: Fetch) async {
        if disrupted { await load(fetch, quiet: true) } else if waitsForServer { await loadMore(fetch) }
    }

    private func noteWaiting() { waitsForServer = disrupted || nextPage.isMissing && stillMorePresent }

    /// How many server entries are already fetched. **Not `items.count`:** duplicates (one work in two libraries) drop out,
    /// but the server counts them; loading continues from here, otherwise the same page would come again.
    @ObservationIgnored private var retrieved = 0
    @ObservationIgnored private var loadsPost = false
    @ObservationIgnored private var run = 0
    /// The most asked for at once when a long list is refreshed.
    private static let pieces = 300

    var stillMorePresent: Bool { retrieved < total }

    func solvesLoadMoreOut(_ id: String, columns: Int) -> Bool {
        ListRules.postLoadSection(id, in: items, columns: columns)
    }

    /// The first page, or everything that is already shown, fresh: a list that is refreshed never gets shorter, or the title
    /// someone stands on would be gone.
    ///
    /// `quiet`: a try the page makes by itself; the notice stays until the answer is there.
    func load(_ fetch: Fetch, quiet: Bool = false) async {
        run += 1
        let mine = run
        loads = items.isEmpty && !(quiet && disrupted)
        while true {
            let state = retrieved
            let answer = await upTo(max(AppModel.pagesSize, state), fetch)
            // A cancelled or overtaken run has nothing left to say.
            guard mine == run, !Task.isCancelled else { return }
            // `loadMore` appended a page meanwhile: once more with the new extent.
            guard state == retrieved else { continue }
            if let answer {
                disrupted = false
                moreFailed = false
                items = answer.items
                total = answer.total
                retrieved = answer.retrieved
            } else {
                // A list that stays is better than an error message.
                disrupted = items.isEmpty
            }
            noteWaiting()
            loads = false
            return
        }
    }

    func loadMore(_ fetch: Fetch) async {
        guard stillMorePresent, !loadsPost, !loads else { return }
        loadsPost = true
        defer { loadsPost = false; noteWaiting() }
        let before = items.count
        // A page of nothing but duplicates adds no tile that could ask for the next one, so go on until something is new.
        repeat {
            let since = retrieved
            let page = await fetch(AppModel.pagesSize, since)
            guard since == retrieved else { return }
            guard let page else {
                if !Task.isCancelled { moreFailed = true; nextPage.asked(failed: true, wentOn: false) }
                return
            }
            moreFailed = false
            nextPage.asked(failed: false, wentOn: true)
            // Across pages by id and work: a page only merges its own duplicates.
            items = ListRules.append(page.items, an: items)
            total = page.total
            retrieved = since + AppModel.pagesSize
        } while items.count <= before && stillMorePresent
    }

    private func upTo(_ reach: Int, _ fetch: Fetch) async -> (items: [Item], total: Int, retrieved: Int)? {
        var found: [Item] = []
        var total = 0
        var since = 0
        repeat {
            let count = min(Self.pieces, reach - since)
            guard let page = await fetch(count, since) else { return nil }
            found = ListRules.append(page.items, an: found)
            total = page.total
            since += count
        } while since < reach && since < total
        return (found, total, since)
    }
}
