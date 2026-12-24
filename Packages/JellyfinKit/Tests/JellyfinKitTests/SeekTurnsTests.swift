import Testing
@testable import JellyfinKit

/// Apple TV, film paused, two jumps to 60 s a few milliseconds apart: the first came back replaced and counted as landed,
/// the second found nothing left to do and never asked for the picture at 60 s.
@Suite("Ueberlappende Spruenge")
struct SeekTurnsTests {
    @Test func onlyTheNewestJumpFinishesEvenWhenBothGoToTheSamePlace() {
        var turns = SeekTurns()
        let first = turns.begin()
        let second = turns.begin()
        #expect(!turns.isCurrent(first))
        #expect(turns.isCurrent(second))
    }

    @Test func aSingleJumpFinishes() {
        var turns = SeekTurns()
        let only = turns.begin()
        #expect(turns.isCurrent(only))
    }
}
