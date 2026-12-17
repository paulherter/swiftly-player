import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsRailHeaderTests: XCTestCase {
    func testHeaderUsesTheRailAndLinkTokens() {
        XCTAssertEqual(SwiftlyRailHeader.titleToken, SwiftlyTokens.TypeScale.headingRail)
        XCTAssertEqual(SwiftlyRailHeader.linkToken, SwiftlyTokens.TypeScale.labelLink)
    }

    func testOnlyARowWithALinkKeepsTheMinimumHeight() {
        XCTAssertEqual(SwiftlyRailHeader.minHeight(hasLink: true), 28)
        XCTAssertNil(SwiftlyRailHeader.minHeight(hasLink: false))
    }

    func testTitleLineFitsInTheLinkRow() {
        XCTAssertLessThanOrEqual(SwiftlyTokens.TypeScale.headingRail.lineHeight, SwiftlyRailTheme.linkRowHeight)
    }

    /// The header (with or without the link word) is the tap area of the caller's link: never under 44 pt.
    func testTapAreaIsAtLeastTheSmallestTarget() {
        for hasLink in [true, false] {
            XCTAssertGreaterThanOrEqual(SwiftlyRailHeader.touchHeight(hasLink: hasLink), SwiftlyPartsTheme.minTarget, "hasLink \(hasLink)")
        }
    }

    /// The reach does not change the row's layout height (the rails' height is computed from it).
    func testTapReachDoesNotGrowTheLayout() {
        XCTAssertEqual(SwiftlyRailHeader.layoutHeight(hasLink: true), 28)
        XCTAssertLessThanOrEqual(SwiftlyRailHeader.touchExtra(hasLink: false), SwiftlyTokens.Spacing.md,
                                 "the reach stays inside the 12 pt gap between header and tiles")
    }
}
