import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsChipTests: XCTestCase {
    func testSelectedFillDimsWhilePressed() {
        XCTAssertEqual(SwiftlyChipStyle.selectedFill(pressed: false), SwiftlyTokens.Colors.accentSelectionQuiet)
        XCTAssertEqual(SwiftlyChipStyle.selectedFill(pressed: true), SwiftlyTokens.Colors.accentSelectionQuietPressed)
    }

    func testRestingChipSteps_upWhilePressed() {
        XCTAssertNil(SwiftlyChipStyle.restingVeil(pressed: false))
        XCTAssertEqual(SwiftlyChipStyle.restingVeil(pressed: true), SwiftlyTokens.Colors.surfaceFocus)
    }

    func testPressScaleAndHeight() {
        XCTAssertEqual(SwiftlyChipStyle.scale(pressed: true), SwiftlyTokens.State.pressedScale)
        XCTAssertEqual(SwiftlyChipStyle.scale(pressed: false), 1)
        XCTAssertEqual(SwiftlyTokens.Size.chipHeight, 32)
    }
}
