import XCTest
@testable import SwiftlyDesign

/// A row of choices on Apple TV: equal slots, and a word longer than its slot gets the room it needs.
final class PartsMenuSlotsTests: XCTestCase {
    private func widths(_ words: [CGFloat]) -> [CGFloat] {
        MenuSlots.widths(words: words, slot: 70, air: 24, gap: 4, room: 292)
    }

    func testShortWordsShareOneSize() {
        XCTAssertEqual(widths([40, 50, 40, 68]), [70, 70, 70, 70])
        XCTAssertEqual(widths([40, 50]), [70, 70])
    }

    func testALongWordTakesItsOwnWidth() {
        XCTAssertEqual(widths([50, 96]), [70, 120])
    }

    func testTheRowNeverOutgrowsItsRoom() {
        XCTAssertEqual(widths([96, 40, 40, 96]).reduce(12, +), 292)
        XCTAssertEqual(widths([50, 400]).reduce(4, +), 292)
    }
}
