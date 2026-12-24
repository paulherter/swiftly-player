import XCTest
@testable import JellyfinKit

/// F-268: "Live TV" of the account before stood beside the new account's picture until the account had really changed.
final class LiveTvTabTests: XCTestCase {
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
