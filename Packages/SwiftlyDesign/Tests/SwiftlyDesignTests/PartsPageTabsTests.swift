import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsPageTabsTests: XCTestCase {
    func testLabelColorByState() {
        XCTAssertEqual(SwiftlyPageTabs.tabLabelColor(active: true), SwiftlyTokens.Colors.textPrimary)
        XCTAssertEqual(SwiftlyPageTabs.tabLabelColor(active: false), SwiftlyTokens.Colors.textTertiary)
    }

    /// A pointer (Mac, iPad trackpad) lifts an inactive tab one tone; the active tab stays as it is.
    func testHoverLiftsInactiveTabOneTone() {
        XCTAssertEqual(SwiftlyPageTabs.tabLabelColor(active: false, hovered: true), SwiftlyTokens.Colors.textSecondary)
        XCTAssertEqual(SwiftlyPageTabs.tabLabelColor(active: true, hovered: true), SwiftlyTokens.Colors.textPrimary)
    }

    /// iPad tiles answer a trackpad pointer like the Mac; phone tiles never hover.
    func testPadTileHoversLikeMac() {
        for size in [SwiftlyTileSize.mac, .pad] {
            XCTAssertEqual(SwiftlyTile<EmptyView>.resolved(forced: .normal, size: size, pressed: false, focused: false, hovering: true), .hover)
            XCTAssertEqual(SwiftlyTileMetrics.pictureScale(.hover, size), SwiftlyTileTheme.hoverScale)
            XCTAssertEqual(SwiftlyTile<EmptyView>.resolved(forced: .normal, size: size, pressed: true, focused: false, hovering: true), .pressed)
        }
        XCTAssertEqual(SwiftlyTile<EmptyView>.resolved(forced: .normal, size: .phone, pressed: false, focused: false, hovering: true), .normal)
    }

    func testHiddenTabsAreNotTappable() {
        XCTAssertFalse(SwiftlyPageTabs.isTappable(2, hidden: [2]))
        XCTAssertTrue(SwiftlyPageTabs.isTappable(1, hidden: [2]))
    }

    func testLineAndGaps() {
        XCTAssertEqual(SwiftlyPageTabs.lineHeight, 2)
        XCTAssertEqual(SwiftlyPageTabs.gaps, [28, 18, 10], "the gap gives way before a word does")
    }
}
