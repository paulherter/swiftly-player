import XCTest
@testable import SwiftlyDesign

final class PressReduceMotionTests: XCTestCase {
    func testPressScalesNormally() {
        XCTAssertEqual(SwiftlyMotion.pressScale(0.97, pressed: true, reduceMotion: false), 0.97)
        XCTAssertEqual(SwiftlyMotion.pressScale(0.97, pressed: false, reduceMotion: false), 1)
    }

    func testNoScaleUnderReduceMotion() {
        XCTAssertEqual(SwiftlyMotion.pressScale(0.97, pressed: true, reduceMotion: true), 1)
        XCTAssertEqual(SwiftlyTileMetrics.tileScale(.pressed, reduceMotion: true), 1)
        XCTAssertEqual(SwiftlyTileMetrics.tileScale(.pressed), SwiftlyTokens.State.pressedScale)
    }
}
