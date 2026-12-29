import XCTest
@testable import SwiftlyDesign

/// The clock of the hand-driven springs.
final class SpringDriverTests: XCTestCase {
    private let frame = 1.0 / 60

    /// In time, a tick's picture is shown at the time it names.
    func testATickInTimeKeepsItsFrame() {
        XCTAssertEqual(SwiftlySpringDriver.shown(target: 10, frame: frame, now: 10 - frame / 2), 10)
        XCTAssertEqual(SwiftlySpringDriver.shown(target: 10, frame: 0, now: 11), 10)
    }

    /// A first tick that waited behind the building of a pane counts from the frame it is really shown in: the second one is
    /// then one frame later, not two (the cover went 67 points at once instead of 31 and 36).
    func testALateFirstTickDoesNotDoubleTheSecondStep() {
        let first = SwiftlySpringDriver.shown(target: 10, frame: frame, now: 10 + frame * 0.6)
        XCTAssertEqual(first, 10 + frame, accuracy: 1e-9)
        let second = SwiftlySpringDriver.shown(target: 10 + 2 * frame, frame: frame, now: 10 + frame * 1.1)
        XCTAssertEqual(second - first, frame, accuracy: 1e-9)
        XCTAssertEqual(SwiftlySpringDriver.shown(target: 10, frame: frame, now: 10 + frame * 2.3), 10 + 3 * frame, accuracy: 1e-9)
    }

    /// A late picture among the first ones holds the motion for a moment, it does not take two steps at once; later on a late
    /// frame may go on by two, and never by more.
    func testTheFirstFramesNeverLeap() {
        for young in 0 ..< 4 {
            XCTAssertEqual(SwiftlySpringDriver.allowed(2 * frame, frame: frame, young: young), frame, accuracy: 1e-9)
            XCTAssertEqual(SwiftlySpringDriver.allowed(frame * 0.5, frame: frame, young: young), frame * 0.5, accuracy: 1e-9)
        }
        XCTAssertEqual(SwiftlySpringDriver.allowed(2 * frame, frame: frame, young: 4), 2 * frame, accuracy: 1e-9)
        XCTAssertEqual(SwiftlySpringDriver.allowed(9 * frame, frame: frame, young: 9), 2 * frame, accuracy: 1e-9)
        XCTAssertEqual(SwiftlySpringDriver.allowed(-1, frame: frame, young: 0), 0)
        XCTAssertEqual(SwiftlySpringDriver.allowed(frame, frame: 0, young: 0), frame, accuracy: 1e-9)
    }
}
