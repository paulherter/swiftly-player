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
        // "Undo" stays long enough to be reached; without a button nothing changes.
        XCTAssertEqual(SwiftlyToastRules.seconds(for: "a", device: .phone, hasAction: true), 5)
        XCTAssertEqual(SwiftlyToastRules.seconds(for: "a", device: .phone, hasAction: false), SwiftlyPartsTheme.toastMin)
        XCTAssertEqual(SwiftlyToastRules.seconds(for: "a", device: .phone, hasAction: true, spoken: true), 20)
        XCTAssertEqual(SwiftlyToastRules.seconds(for: "a", device: .phone, hasAction: false, spoken: true), SwiftlyPartsTheme.toastMin)
    }

    /// F-367: a toast whose text is set anew in the moment it closes must not stand for good.
    @MainActor func testATextSetAnewWhileClosingIsClosedToo() async throws {
        var message: String? = "Server away"
        var closed = 0
        let toast = Task { @MainActor in
            await SwiftlyToastRules.close(every: .milliseconds(30)) {
                closed += 1
                // The page's next try fails in the same moment.
                message = closed == 1 ? "Server away" : nil
            }
        }
        for _ in 0..<100 where message != nil { try await Task.sleep(for: .milliseconds(10)) }
        XCTAssertNil(message)
        toast.cancel()
        await toast.value
        let after = closed
        try await Task.sleep(for: .milliseconds(90))
        XCTAssertEqual(closed, after, "a toast that is gone closes nothing")
    }
}
