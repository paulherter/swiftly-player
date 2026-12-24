import XCTest
@testable import SwiftlyDesign

/// The room under a sheet card's last row: the home indicator counts once, inside the flush card or outside the floating one.
final class PartsSheetTests: XCTestCase {
    func testFlushCardKeepsItsLastRowAboveTheIndicator() {
        XCTAssertEqual(SwiftlySheetFoot.room(home: 34, floating: false), 34)
        XCTAssertEqual(SwiftlySheetFoot.room(home: 0, floating: false), 0)
    }

    func testFloatingCardStandsAboveTheIndicatorOnce() {
        XCTAssertEqual(SwiftlySheetFoot.room(home: 20, floating: true), 20)
        XCTAssertEqual(SwiftlySheetFoot.room(home: 0, floating: true), SwiftlyTokens.Spacing.md)
    }
}
