import SwiftUI
import XCTest
@testable import SwiftlyDesign

/// The rows of the Mac's settings window: their measures, the slider's steps, the menu's place.
final class PartsRowWindowTests: XCTestCase {
    func testMeasures() {
        XCTAssertEqual(SwiftlyRowRules.minHeight(.window), 44)
        XCTAssertEqual(SwiftlyRowRules.titleToken(.window, mode: .toggle, selected: false).size, 14)
        let toggle = SwiftlySwitchMetrics(.window)
        XCTAssertEqual(toggle.track, CGSize(width: 34, height: 20))
        XCTAssertEqual(toggle.inset, 2)
        // A button in the row must not make it taller.
        XCTAssertLessThanOrEqual(SwiftlyWindowMetric.button + 2 * SwiftlyRowRules.padV(.window, mode: .choice), 44)
    }

    func testStepsSnapAndStayInTheScale() {
        let steps = SwiftlyRowSteps(value: 3, in: 0...12, label: { "\(Int($0)) s" }, set: { _ in })
        XCTAssertEqual(steps.snapped(-1), 0)
        XCTAssertEqual(steps.snapped(0.26), 3)
        XCTAssertEqual(steps.snapped(2), 12)
        XCTAssertEqual(steps.share(3), 0.25)
        XCTAssertEqual(steps.widest.count, 13)
    }

    func testChoicesAsStepsPickTheirEntry() {
        var picked = ""
        let steps = SwiftlyRowSteps(["7", "14", "30"].map { id in
            SwiftlyRowChoice(id: id, text: id, selected: id == "14") { picked = id }
        })
        XCTAssertEqual(steps.value, 1)
        XCTAssertEqual(steps.label(2), "30")
        steps.set(steps.snapped(1))
        XCTAssertEqual(picked, "30")
    }

    func testMenuStandsUnderTheButtonOrOverIt() {
        let room = CGSize(width: 1000, height: 700)
        let high = SwiftlyRowMenuPlace(button: CGRect(x: 700, y: 100, width: 100, height: 28), rows: 4, width: 196, room: room)
        XCTAssertFalse(high.above)
        XCTAssertEqual(high.frame, CGRect(x: 604, y: 136, width: 196, height: 146))
        let low = SwiftlyRowMenuPlace(button: CGRect(x: 700, y: 640, width: 100, height: 28), rows: 4, width: 196, room: room)
        XCTAssertTrue(low.above)
        XCTAssertEqual(low.frame.maxY, 632)
        let long = SwiftlyRowMenuPlace(button: CGRect(x: 700, y: 300, width: 100, height: 28), rows: 60, width: 196, room: room)
        XCTAssertGreaterThanOrEqual(long.frame.minY, 0)
        XCTAssertLessThanOrEqual(long.frame.maxY, room.height)
    }

    @MainActor func testOneMenuForAllRows() {
        let menu = SwiftlyRowMenu.shared
        menu.open(from: .zero, choices: [], look: .tokens)
        XCTAssertTrue(menu.isOpen)
        menu.close()
        XCTAssertFalse(menu.isOpen)
    }
}
