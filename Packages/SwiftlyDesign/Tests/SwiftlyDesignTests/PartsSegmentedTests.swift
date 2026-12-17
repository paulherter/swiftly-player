import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsSegmentedTests: XCTestCase {
    func testDefaultSegmentHeightFitsTheTokenRow() {
        XCTAssertEqual(SwiftlySegmented<String>.inset * 2 + (SwiftlyTokens.Size.segment - 6), SwiftlyTokens.Size.segment)
    }

    func testRadiiNest() {
        // Inner thumb is one point under the outer surface minus nothing else: 10 outer, 9 inner.
        XCTAssertEqual(SwiftlyTokens.Radius.menuRow, 10)
        XCTAssertEqual(SwiftlyTokens.Radius.segmentInner, 9)
    }

    func testItemsKeepIdAndOrder() {
        let items: [SwiftlySegmented<String>.Item] = [.init(id: "a", label: Text(verbatim: "A")), .init(id: "b", label: Text(verbatim: "B"))]
        XCTAssertEqual(items.map(\.id), ["a", "b"])
    }
}
