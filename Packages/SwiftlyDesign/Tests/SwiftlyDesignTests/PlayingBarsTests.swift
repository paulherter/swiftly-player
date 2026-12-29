import XCTest
@testable import SwiftlyDesign

final class PlayingBarsTests: XCTestCase {
    /// Paused, the waves are the icon that stood there before: `audio-lines`.
    func testAtRestTheyAreTheIcon() {
        for time in [0, 0.37, 12.9] {
            XCTAssertEqual(SwiftlyPlayingLines.lines.map { $0.length(time: time, swing: 0) }, [3, 11, 18, 7, 13, 3])
        }
    }

    func testEveryLineMovesWithinItsBounds() {
        for line in SwiftlyPlayingLines.lines {
            let lengths = stride(from: 0, to: line.period, by: line.period / 60).map { line.length(time: $0, swing: 1) }
            XCTAssertEqual(try XCTUnwrap(lengths.min()), line.low, accuracy: 0.05)
            XCTAssertEqual(try XCTUnwrap(lengths.max()), line.high, accuracy: 0.05)
            XCTAssertGreaterThanOrEqual(line.middle - line.high / 2, 1, "stays in its box")
        }
    }
}
