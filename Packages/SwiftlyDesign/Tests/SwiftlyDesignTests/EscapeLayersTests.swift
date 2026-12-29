import XCTest
@testable import SwiftlyDesign

/// Esc closes the topmost layer only, and a card inside a page is known as one (F-607: the news over the help).
/// Red without the mark: `perl -pi -e 's/layers.last\?\.card \?\? false/false/' Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/EscapeLayers.swift`.
@MainActor
final class EscapeLayersTests: XCTestCase {
    func testACardOverAPageClosesAlone() {
        let layers = EscapeLayers()
        let page = UUID(), card = UUID()
        var closed: [String] = []
        XCTAssertFalse(layers.cardOnTop)
        layers.add(page) { closed.append("page") }
        XCTAssertFalse(layers.cardOnTop, "a page keeps the system's Esc")
        layers.add(card, card: true) { closed.append("card") }
        XCTAssertTrue(layers.cardOnTop)
        XCTAssertTrue(layers.closeTop())
        XCTAssertEqual(closed, ["card"])
        layers.remove(card)
        XCTAssertFalse(layers.cardOnTop)
    }

    func testAPagePushedOverACardIsNoCard() {
        let layers = EscapeLayers()
        layers.add(UUID(), card: true) {}
        layers.add(UUID()) {}
        XCTAssertFalse(layers.cardOnTop)
    }
}
