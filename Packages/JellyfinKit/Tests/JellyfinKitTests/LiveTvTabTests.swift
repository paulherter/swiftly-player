import XCTest
@testable import JellyfinKit

/// F-268: "Live TV" of the account before stood beside the new account's picture until the account had really changed.
final class LiveTvTabTests: XCTestCase {
    func testTheOpenTabGivesWayOnlyOnceNoPageIsAboveIt() {
        var tab = ClosingTab()
        tab.changed(from: true, to: false, open: true)
        XCTAssertFalse(tab.givesWay(isRoot: false), "the settings are open above it")
        XCTAssertTrue(tab.givesWay(isRoot: true), "closed")
        tab.changed(from: false, to: true, open: true)
        XCTAssertFalse(tab.givesWay(isRoot: true), "switched on again before that")
    }

    func testAJumpToATabThatIsNotThereYetStays() {
        var tab = ClosingTab()
        tab.changed(from: nil, to: false, open: true)
        XCTAssertFalse(tab.givesWay(isRoot: true))
        // It went while another section was open; the jump comes later.
        tab.changed(from: true, to: nil, open: false)
        XCTAssertFalse(tab.givesWay(isRoot: true))
        tab.changed(from: true, to: false, open: true)
        tab.left()
        XCTAssertFalse(tab.givesWay(isRoot: true))
    }

    func testAnArrivingAccountNeverAskedHasNoTab() {
        XCTAssertFalse(LiveTvTab.shows(active: true, account: "demo", arriving: "gast", known: { _ in false }))
    }

    func testAnArrivingAccountKnownToHaveItKeepsTheTab() {
        XCTAssertTrue(LiveTvTab.shows(active: true, account: "demo", arriving: "anna", known: { $0 == "anna" }))
        XCTAssertTrue(LiveTvTab.shows(active: false, account: "gast", arriving: "anna", known: { $0 == "anna" }))
    }

    func testOtherwiseTheAccountInUseDecides() {
        for active in [true, false] {
            XCTAssertEqual(LiveTvTab.shows(active: active, account: "demo", arriving: nil, known: { _ in !active }), active)
            XCTAssertEqual(LiveTvTab.shows(active: active, account: "demo", arriving: "demo", known: { _ in !active }), active)
        }
    }
}
