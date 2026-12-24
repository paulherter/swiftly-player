import QuartzCore
import XCTest
@testable import SwiftlyDesign

@MainActor
final class PartsScrollTapTests: XCTestCase {
    func testAPressWithoutAScrollCounts() {
        XCTAssertFalse(SwiftlyScrollTap.isScroll(panning: false, lastScroll: nil, now: 10))
        XCTAssertFalse(SwiftlyScrollTap().endsScroll)
    }

    func testTheEndOfAScrollIsNoPress() {
        // The finger rests for a second after the scroll and lifts: still the same scroll.
        XCTAssertTrue(SwiftlyScrollTap.isScroll(panning: true, lastScroll: 9, now: 10))
        // The scroll view ended first, the button comes right after.
        XCTAssertTrue(SwiftlyScrollTap.isScroll(panning: false, lastScroll: 9.95, now: 10))
    }

    func testTheNextTapCountsAgain() {
        XCTAssertFalse(SwiftlyScrollTap.isScroll(panning: false, lastScroll: 9.8, now: 10))
    }

    /// A finger that just scrolled does not press; on the Mac a click right after a scroll does.
    func testOnlyAFingerIsHeldBackAfterAScroll() {
        let tap = SwiftlyScrollTap()
        tap.noteScroll(at: CACurrentMediaTime())
        #if os(iOS) && !targetEnvironment(macCatalyst)
        XCTAssertTrue(tap.endsScroll)
        #else
        XCTAssertFalse(tap.endsScroll)
        #endif
    }
}
