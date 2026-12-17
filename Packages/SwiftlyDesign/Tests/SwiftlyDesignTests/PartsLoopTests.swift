import XCTest
@testable import SwiftlyDesign

final class PartsLoopTests: XCTestCase {
    func testALoopRunsOnlyWhenWantedAndNothingStopsIt() {
        XCTAssertTrue(SwiftlyLoop.runs(active: true, reduceMotion: false, stopped: false))
        XCTAssertFalse(SwiftlyLoop.runs(active: false, reduceMotion: false, stopped: false))
        XCTAssertFalse(SwiftlyLoop.runs(active: true, reduceMotion: true, stopped: false))
        XCTAssertFalse(SwiftlyLoop.runs(active: true, reduceMotion: false, stopped: true))
    }

    func testWaveGoesFromZeroToOneAndBack() {
        XCTAssertEqual(SwiftlyLoop.wave(time: 0, period: 2), 0, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLoop.wave(time: 1, period: 2), 1, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLoop.wave(time: 2, period: 2), 0, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLoop.wave(time: 1, period: 0), 0)
    }

    func testPassAndTurnRestartEachPeriod() {
        XCTAssertEqual(SwiftlyLoop.pass(time: 0, period: 2), 0, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLoop.pass(time: 1, period: 2), 0.5, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLoop.pass(time: 2, period: 2), 0, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLoop.turn(time: 3, period: 2), 0.5, accuracy: 1e-9)
        XCTAssertEqual(SwiftlyLoop.turn(time: -0.5, period: 2), 0.75, accuracy: 1e-9)
    }
}
