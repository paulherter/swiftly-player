import Testing
@testable import JellyfinKit

/// Apple TV: skipping the intro sent two seeks 7 ms apart, one from the core and one from the screen.
@Suite("Intro ueberspringen: genau ein Sprung")
struct OfferSkipTests {
    @Test(arguments: [false, true], [false, true])
    func exactlyOneSideSeeks(inGroup: Bool, coreDecides: Bool) {
        let way = OfferSkip(inGroup: inGroup, coreDecides: coreDecides)
        #expect(way.pressesCore != way.screenSeeks)
    }

    @Test func theGroupComesBeforeTheCore() {
        #expect(OfferSkip(inGroup: true, coreDecides: true) == .group)
        #expect(OfferSkip(inGroup: false, coreDecides: true) == .core)
        #expect(OfferSkip(inGroup: false, coreDecides: false) == .screen)
    }
}
