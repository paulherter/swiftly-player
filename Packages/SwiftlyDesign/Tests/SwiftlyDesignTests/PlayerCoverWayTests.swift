import XCTest
@testable import SwiftlyDesign

/// "Bewegung reduzieren" switched while the big player stands: it stays, it closes, and it opens again, in both directions.
final class PlayerCoverWayTests: XCTestCase {
    private struct One: Identifiable { let id: Int }

    func testSwitchedOnWhileAMovingPlayerStands() {
        var way = PlayerCoverWay<One>()
        let first = One(id: 1), second = One(id: 2)
        way.asked(for: first, reduced: false)
        XCTAssertEqual(way.shown(first, reduced: false)?.id, 1)
        XCTAssertEqual(way.shown(first, reduced: true)?.id, 1, "the switch took the player away")
        XCTAssertFalse(way.isFade(reduced: true), "it leaves the way it came")
        way.asked(for: nil, reduced: true)
        XCTAssertNil(way.shown(nil, reduced: true))
        way.gone()
        way.asked(for: second, reduced: true)
        XCTAssertTrue(way.isFade(reduced: true))
        XCTAssertEqual(way.shown(second, reduced: true)?.id, 2, "the next tap opened nothing")
    }

    func testSwitchedOffWhileAFadedPlayerStands() {
        var way = PlayerCoverWay<One>()
        let first = One(id: 1), second = One(id: 2)
        way.asked(for: first, reduced: true)
        XCTAssertEqual(way.shown(first, reduced: false)?.id, 1, "the switch took the player away")
        XCTAssertTrue(way.isFade(reduced: false), "it leaves the way it came")
        way.asked(for: nil, reduced: false)
        XCTAssertEqual(way.shown(nil, reduced: false)?.id, 1, "it stands until the fade out is over")
        way.faded(1)
        XCTAssertNil(way.shown(nil, reduced: false))
        way.gone()
        way.asked(for: second, reduced: false)
        XCTAssertFalse(way.isFade(reduced: false))
        XCTAssertEqual(way.shown(second, reduced: false)?.id, 2)
    }

    /// Opened again while the last one still fades out: the end of that fade does not take the new one.
    func testOpenedAgainDuringTheFadeOut() {
        var way = PlayerCoverWay<One>()
        way.asked(for: One(id: 1), reduced: true)
        way.asked(for: nil, reduced: true)
        way.asked(for: One(id: 2), reduced: true)
        way.faded(1)
        XCTAssertEqual(way.shown(One(id: 2), reduced: true)?.id, 2)
    }
}
