import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsSwitchTests: XCTestCase {
    func testMeasures() {
        XCTAssertEqual(SwiftlySwitch.trackWidth, 51)
        XCTAssertEqual(SwiftlySwitch.trackHeight, 31)
        XCTAssertEqual(SwiftlySwitch.knob, 27)
        XCTAssertEqual(SwiftlySwitch.inset, 2)
        XCTAssertEqual(SwiftlySwitch.travel, 51 - 27 - 4)
    }

    func testTrackFillByState() {
        XCTAssertEqual(SwiftlySwitch.trackFill(isOn: false, enabled: true), SwiftlyTokens.Colors.controlSwitchOff)
        XCTAssertEqual(SwiftlySwitch.trackFill(isOn: false, enabled: false), SwiftlyTokens.Colors.controlSwitchOff)
        XCTAssertNil(SwiftlySwitch.trackFill(isOn: true, enabled: true), "on and enabled takes the look's accent")
        XCTAssertEqual(SwiftlySwitch.trackFill(isOn: true, enabled: false), SwiftlyTokens.Colors.surfaceControl, "disabled on is muted, not accent")
    }
}
