import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsFlowLayoutTests: XCTestCase {
    private func run(_ widths: [CGFloat], width: CGFloat, height: CGFloat = 10) -> (origins: [CGPoint], size: CGSize) {
        SwiftlyFlowLayout.arrange(sizes: widths.map { CGSize(width: $0, height: height) }, width: width, spacing: 4, rowSpacing: 6)
    }

    func testEmptyIsZeroSize() {
        let r = run([], width: 100)
        XCTAssertEqual(r.size, .zero)
        XCTAssertTrue(r.origins.isEmpty)
    }

    func testRowsWrapAtWidth() {
        let r = run([40, 40, 40], width: 100)
        XCTAssertEqual(r.origins, [CGPoint(x: 0, y: 0), CGPoint(x: 44, y: 0), CGPoint(x: 0, y: 16)])
        XCTAssertEqual(r.size, CGSize(width: 84, height: 26))
    }

    func testExactlyFittingRowDoesNotWrap() {
        // 48 + 4 + 48 = 100 fits exactly; a 0.5 pt overshoot is still tolerated, 0.6 wraps.
        XCTAssertEqual(run([48, 48], width: 100).origins[1], CGPoint(x: 52, y: 0))
        XCTAssertEqual(run([48, 48.5], width: 100).origins[1], CGPoint(x: 52, y: 0))
        XCTAssertEqual(run([48, 48.6], width: 100).origins[1], CGPoint(x: 0, y: 16))
    }

    func testFirstItemWiderThanRowStaysOnFirstRow() {
        let r = run([150, 10], width: 100)
        XCTAssertEqual(r.origins, [CGPoint(x: 0, y: 0), CGPoint(x: 0, y: 16)])
    }

    func testInfiniteWidthIsSingleRow() {
        let r = run([40, 40, 40], width: .infinity)
        XCTAssertEqual(r.size, CGSize(width: 128, height: 10))
    }

    func testRowHeightIsTallestItem() {
        let r = SwiftlyFlowLayout.arrange(sizes: [CGSize(width: 40, height: 10), CGSize(width: 40, height: 30), CGSize(width: 40, height: 5)],
                                          width: 90, spacing: 4, rowSpacing: 6)
        XCTAssertEqual(r.origins[2].y, 36)
        XCTAssertEqual(r.size.height, 41)
    }

    func testRightToLeftMirrorsX() {
        let bounds = CGRect(x: 10, y: 0, width: 100, height: 50)
        XCTAssertEqual(SwiftlyFlowLayout.x(origin: 0, itemWidth: 40, in: bounds, rtl: false), 10)
        XCTAssertEqual(SwiftlyFlowLayout.x(origin: 0, itemWidth: 40, in: bounds, rtl: true), 70)
        XCTAssertEqual(SwiftlyFlowLayout.x(origin: 44, itemWidth: 40, in: bounds, rtl: true), 26)
    }

    func testTabFirstLabelCapToken() {
        XCTAssertEqual(SwiftlyTokens.Size.tabFirstLabelMax, 180)
    }
}
