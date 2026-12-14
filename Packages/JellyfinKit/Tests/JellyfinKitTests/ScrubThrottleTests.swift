import Testing
@testable import JellyfinKit

@Suite struct ScrubThrottleTests {
    // #expect cannot call a mutating member, so each test records the answers first.
    @Test func firstValuePasses() {
        var t = ScrubThrottle()
        let first = t.accept(at: 100)
        #expect(first)
    }

    @Test func fastValuesAreDropped() {
        var t = ScrubThrottle(interval: 0.1)
        let answers = [0, 0.02, 0.09, 0.1, 0.15].map { t.accept(at: $0) }
        #expect(answers == [true, false, false, true, false])
    }

    @Test func resetLetsNextDragStartAtOnce() {
        var t = ScrubThrottle(interval: 0.1)
        let first = t.accept(at: 0)
        t.reset()
        let afterReset = t.accept(at: 0.01)
        #expect(first && afterReset)
    }
}
