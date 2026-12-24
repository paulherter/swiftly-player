import XCTest
@testable import SwiftlyDesign

/// One title can stand in two rows of a page (an episode under "Nächste Folge" and again under "Zuletzt hinzugefügt"): the
/// page goes back into the row that was touched, never into the other row's tile. (The Mac no longer reads tile frames:
/// it opens a page with a cross-fade, `SwiftlyMacZoom`, so what remains to check is the row.)
@MainActor
final class ZoomPickFrameTests: XCTestCase {
    private func pick() -> SwiftlyZoomPick {
        let pick = SwiftlyZoomPick()
        for row in ["Nächste Folge", "Zuletzt hinzugefügt"] { pick.register(row: row, id: "re2") }
        return pick
    }

    func testThePageGoesBackIntoTheTouchedRow() {
        let pick = pick()
        pick.note(row: "Nächste Folge", id: "re2")
        XCTAssertEqual(pick.row(for: "re2"), "Nächste Folge")
        pick.note(row: "Zuletzt hinzugefügt", id: "re2")
        XCTAssertEqual(pick.row(for: "re2"), "Zuletzt hinzugefügt")
    }

    func testATouchOnAnotherTitleDoesNotMoveThisOne() {
        let pick = pick()
        pick.note(row: "Nächste Folge", id: "re2")
        pick.register(row: "Filme", id: "m0")
        pick.note(row: "Filme", id: "m0")
        XCTAssertEqual(pick.row(for: "m0"), "Filme")
        XCTAssertEqual(pick.row(for: "re2"), "Zuletzt hinzugefügt", "untouched now: the row it was laid out in last")
    }

    func testATitleInOneRowNeedsNoTouch() {
        let pick = SwiftlyZoomPick()
        pick.register(row: "Filme", id: "m0")
        XCTAssertEqual(pick.row(for: "m0"), "Filme")
        XCTAssertEqual(pick.row(for: "m1"), "")
    }
}
