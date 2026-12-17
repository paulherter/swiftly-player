import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsPlanCardTests: XCTestCase {
    func testChoiceNeedsPricesAndNoRunningPurchase() {
        XCTAssertTrue(SwiftlyPlanMetric.canChoose(pricesShown: true, purchasing: false))
        XCTAssertFalse(SwiftlyPlanMetric.canChoose(pricesShown: false, purchasing: false))
        XCTAssertFalse(SwiftlyPlanMetric.canChoose(pricesShown: true, purchasing: true))
    }

    func testBuyNeedsAChoice() {
        XCTAssertTrue(SwiftlyPlanMetric.canBuy(hasChoice: true, pricesShown: true, purchasing: false))
        XCTAssertFalse(SwiftlyPlanMetric.canBuy(hasChoice: false, pricesShown: true, purchasing: false), "nothing is preselected")
        XCTAssertFalse(SwiftlyPlanMetric.canBuy(hasChoice: true, pricesShown: false, purchasing: false))
        XCTAssertFalse(SwiftlyPlanMetric.canBuy(hasChoice: true, pricesShown: true, purchasing: true))
    }

    func testWaitingDotsStayInRangeAndLagOneAnother() {
        for time in stride(from: 0.0, to: 5.0, by: 0.1) {
            for index in 0..<3 {
                let value = SwiftlyPlanMetric.dotOpacity(index: index, time: time, reduced: false)
                XCTAssertGreaterThanOrEqual(value, 0.2 - 1e-9)
                XCTAssertLessThanOrEqual(value, 1 + 1e-9)
            }
        }
        // The second dot shows what the first showed 0.2 s earlier.
        XCTAssertEqual(SwiftlyPlanMetric.dotOpacity(index: 1, time: 1.0, reduced: false),
                       SwiftlyPlanMetric.dotOpacity(index: 0, time: 0.8, reduced: false), accuracy: 1e-9)
    }

    func testReducedMotionHoldsTheDotsStill() {
        XCTAssertEqual(SwiftlyPlanMetric.dotOpacity(index: 0, time: 0.3, reduced: true), 0.6)
        XCTAssertEqual(SwiftlyPlanMetric.dotOpacity(index: 2, time: 7.9, reduced: true), 0.6)
    }

    func testLookTileCornerIsAnAppIconCorner() {
        XCTAssertEqual(SwiftlyLookMetric.tileRadius(100), 22.5, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLookMetric.ringRadius(60), 17.5, accuracy: 1e-9, "the ring stands 4 pt outside the corner")
    }

    func testPickerColumnGrowsWithTextButNeverPastTheCap() {
        XCTAssertEqual(SwiftlyLookMetric.column(scaled: 68), 68)
        XCTAssertEqual(SwiftlyLookMetric.column(scaled: 300), SwiftlyLookMetric.choiceColumnMax)
    }
}
