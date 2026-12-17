import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsPageHeaderTests: XCTestCase {
    func testSmallTitleStartsWhereTheBigOneHasLeftAndIsFullAfterTheSpan() {
        let from = SwiftlyTokens.Backdrop.headerCompactFrom, span = SwiftlyTokens.Backdrop.headerCompactSpan
        XCTAssertEqual(SwiftlyPageHeader<EmptyView, EmptyView, EmptyView, EmptyView>.compactOpacity(scrolled: from), 0)
        XCTAssertEqual(SwiftlyPageHeader<EmptyView, EmptyView, EmptyView, EmptyView>.compactOpacity(scrolled: from + span), 1)
        XCTAssertEqual(SwiftlyPageHeader<EmptyView, EmptyView, EmptyView, EmptyView>.compactOpacity(scrolled: -50), 0)
        XCTAssertEqual(SwiftlyPageHeader<EmptyView, EmptyView, EmptyView, EmptyView>.compactOpacity(scrolled: 900), 1)
    }

    func testTitlesUseTheirTokens() {
        XCTAssertEqual(SwiftlyHeaderTitle.token(.large), SwiftlyTokens.TypeScale.titleTab)
        XCTAssertEqual(SwiftlyHeaderTitle.token(.subpage), SwiftlyTokens.TypeScale.titleSubpage)
    }

    func testGlassHistoryFollowsTheStrength() {
        XCTAssertNil(SwiftlyHeaderGlass.history(.none, strength: 0.5))
        XCTAssertEqual(SwiftlyHeaderGlass.history(.scroll, strength: 0.5), 0.5)
        XCTAssertEqual(SwiftlyHeaderGlass.history(.resting, strength: 1), 1)
        XCTAssertEqual(SwiftlyHeaderGlass.history(.resting, strength: 0), Double(SwiftlyTokens.Backdrop.headerHistoryBase))
    }

    /// the scrolled header is blur-led. No plain tone over the veil, the phone tone never darker than the
    /// design's `blur.bar-top`, the same height and blur, and the edge itself stays dark (not lighter towards the top).
    /// the top veil is the bottom one mirrored (same height, blur, layers and tone), never a lighter copy.
    func testHeaderGlassIsBlurLed() {
        XCTAssertEqual(SwiftlyPageHeader<EmptyView, EmptyView, EmptyView, EmptyView>.glassHistory, .none)
        let top = SwiftlyEdgeFade.token(.top, .phone), bottom = SwiftlyEdgeFade.token(.bottom, .phone)
        XCTAssertEqual(top.height, bottom.height)
        XCTAssertEqual(top.radius, bottom.radius)
        XCTAssertEqual(top.layers, bottom.layers)
        XCTAssertEqual(top.tone.map(\.at), bottom.tone.map(\.at))
        XCTAssertEqual(top.tone.map(\.alpha), bottom.tone.map(\.alpha))
    }

    func testBigTitleIsGoneBeforeTheSmallOneStarts() {
        typealias H = SwiftlyPageHeader<EmptyView, EmptyView, EmptyView, EmptyView>
        let from = SwiftlyTokens.Backdrop.headerCompactFrom
        XCTAssertEqual(H.bigOpacity(scrolled: 0), 1)
        XCTAssertEqual(H.bigOpacity(scrolled: from), 0)
        for y in stride(from: CGFloat(0), through: 120, by: 2) {
            XCTAssertTrue(H.bigOpacity(scrolled: y) == 0 || H.compactOpacity(scrolled: y) == 0, "both titles at \(y)")
        }
    }
}
