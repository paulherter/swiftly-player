import Testing
@testable import JellyfinKit

/// F-442: a list taken over in place goes on by itself, and never without end.
@Suite("Das Ende einer Liste")
struct ListEndTests {
    /// A page of a library: its tiles ask only when they appear for the first time, as in a `LazyVGrid`.
    private struct Page {
        var end = ListEnd()
        var ids: [String] = []
        var more = false
        var requests = 0
        var seen: Set<String> = []
        let columns: Int
        /// What asking for the next page answers.
        var next: ([String]) -> (ids: [String], more: Bool)

        mutating func ask() {
            requests += 1
            (ids, more) = next(ids)
        }
        /// Tiles come on screen; each new one in the last three rows asks.
        mutating func show(_ range: Range<Int>) {
            for id in ids[range.clamped(to: ids.indices)] where seen.insert(id).inserted {
                end.appeared(id, columns: columns)
                if more, ids.suffix(3 * columns).contains(id) { ask() }
            }
        }
        /// The model's loop after a takeover (`LibraryModel.goOnByItself`).
        mutating func takeOver(_ new: [String], more: Bool) {
            (ids, self.more) = (new, more)
            for _ in 0..<50 {
                guard end.asks(ids, more: self.more, page: 60) else { return }
                let before = ids
                ask()
                end.asked(before, now: ids)
            }
            Issue.record("asks without end")
        }
    }
    private func titles(_ n: Int) -> [String] { (0..<n).map { "t\($0)" } }

    @Test("Leere Serien aus, an und wieder aus: am Ende steht kein Platzhalter")
    func theSwitch() {
        // One series is visible, the server counts two; the page behind it is empty and ends the list.
        var page = Page(columns: 7) { ($0, false) }
        (page.ids, page.more) = (["a"], true)
        page.show(0..<1)
        #expect(!page.more && page.requests == 1)
        page.takeOver(["a", "b"], more: false)
        page.show(0..<2)
        page.takeOver(["a"], more: true)
        #expect(!page.more, "the placeholders stay")
        #expect(page.requests == 2)
        page.takeOver(["a", "b"], more: false)
        page.takeOver(["a"], more: true)
        #expect(!page.more, "the same a second time")
        #expect(page.requests == 3)
    }

    @Test("Am Ende einer langen Liste geht es nach dem Neuladen weiter")
    func atTheEndOfALongList() {
        let all = titles(130)
        var page = Page(columns: 5) { now in (Array(all.prefix(now.count + 60)), now.count + 60 < 130) }
        (page.ids, page.more) = (Array(all.prefix(60)), false)
        page.show(0..<60)
        page.takeOver(Array(all.prefix(60)), more: true)
        #expect(page.ids.count == 120 && page.requests == 1)
    }

    @Test("Eine volle Liste laedt nichts nach, solange man oben ist")
    func atTheTopNothingIsAsked() {
        var page = Page(columns: 5) { ($0 + ["x"], true) }
        (page.ids, page.more) = (titles(60), true)
        page.show(0..<20)
        page.takeOver(titles(60), more: true)
        #expect(page.requests == 0)
        // Down to the end and back up again: the end is no longer what was seen last.
        for i in (0..<60).reversed() { page.end.appeared("t\(i)", columns: 5) }
        page.takeOver(titles(60), more: true)
        #expect(page.requests == 0)
    }

    @Test("Kommt nichts Neues, ist nach einer Anfrage Schluss")
    func nothingNewEndsIt() {
        var page = Page(columns: 7) { ($0, true) }
        page.takeOver(["a"], more: true)
        #expect(page.requests == 1)
        page.takeOver(["a"], more: true)
        #expect(page.requests == 1, "the same list is not asked again")
        page.end.loadedAnew()
        page.takeOver(["a"], more: true)
        #expect(page.requests == 2, "a load of the page may try once more")
    }

    @Test("Eine leere oder vollstaendige Liste fragt nie")
    func nothingToAsk() {
        var end = ListEnd()
        let empty = end.asks([], more: true, page: 60), whole = end.asks(["a"], more: false, page: 60)
        #expect(!empty && !whole)
    }
}
