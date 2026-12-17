import XCTest
@testable import SwiftlyDesign

/// The Mac's zoom open reads the window frame of the tile a page grows out of. One title can stand in two rows of a page
/// (an episode under "Nächste Folge" and again under "Zuletzt hinzugefügt"): the page grows out of the tile that was
/// touched, never out of the other row's tile.
@MainActor
final class ZoomPickFrameTests: XCTestCase {
    private let upper = CGRect(x: 110, y: 180, width: 140, height: 210)
    private let lower = CGRect(x: 900, y: 1100, width: 140, height: 210)

    private func pick() -> SwiftlyZoomPick {
        let pick = SwiftlyZoomPick()
        for (row, frame) in [("Nächste Folge", upper), ("Zuletzt hinzugefügt", lower)] {
            pick.register(row: row, id: "re2")
            pick.place(row: row, id: "re2", frame: frame)
        }
        return pick
    }

    func testThePageGrowsOutOfTheTouchedRow() {
        let pick = pick()
        pick.note(row: "Nächste Folge", id: "re2")
        XCTAssertEqual(pick.frame(row: nil, id: "re2"), upper)
        pick.note(row: "Zuletzt hinzugefügt", id: "re2")
        XCTAssertEqual(pick.frame(row: nil, id: "re2"), lower)
    }

    func testANamedRowWinsOverTheTouchedOne() {
        let pick = pick()
        pick.note(row: "Zuletzt hinzugefügt", id: "re2")
        XCTAssertEqual(pick.frame(row: "Nächste Folge", id: "re2"), upper)
    }

    func testATitleInOneRowNeedsNoTouch() {
        let pick = SwiftlyZoomPick()
        pick.register(row: "Filme", id: "m0")
        pick.place(row: "Filme", id: "m0", frame: upper)
        XCTAssertEqual(pick.frame(row: nil, id: "m0"), upper)
        XCTAssertNil(pick.frame(row: nil, id: "m1"))
    }

    func testATileThatMovedIsReadWhereItStandsNow() {
        let pick = pick()
        pick.note(row: "Nächste Folge", id: "re2")
        pick.place(row: "Nächste Folge", id: "re2", frame: upper.offsetBy(dx: 0, dy: -300))
        XCTAssertEqual(pick.frame(row: nil, id: "re2"), upper.offsetBy(dx: 0, dy: -300))
    }
}
