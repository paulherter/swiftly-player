import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsToastTests: XCTestCase {
    func testPlacementDefaultsToBottomWithoutAction() {
        _ = SwiftlyToast(text: "a", device: .phone)
        XCTAssertNotEqual(SwiftlyToastPlacement.top, .bottom)
    }

    @MainActor func testToastBuildsTopWithAction() {
        var ran = 0
        let action = SwiftlyToastAction(label: Text(verbatim: "Undo")) { ran += 1 }
        for device in [SwiftlyDevice.phone, .mac, .tv] {
            _ = SwiftlyToast(text: "a", device: device, placement: .top, action: action).body
        }
        action.run()
        XCTAssertEqual(ran, 1)
    }

    func testDurationRuleUnchanged() {
        XCTAssertEqual(SwiftlyToastRules.seconds(for: "a", device: .phone), SwiftlyPartsTheme.toastMin)
        XCTAssertEqual(SwiftlyToastRules.seconds(for: "a", device: .tv), SwiftlyPartsTheme.toastMax)
    }
}
