import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsButtonTests: XCTestCase {
    func testFillByState() {
        XCTAssertEqual(SwiftlyButtonStyle.fillOpacity(pressed: false, hovering: false), 1)
        XCTAssertEqual(SwiftlyButtonStyle.fillOpacity(pressed: true, hovering: false), Double(SwiftlyTokens.State.pressedPrimary))
        XCTAssertEqual(SwiftlyButtonStyle.fillOpacity(pressed: false, hovering: true), Double(SwiftlyPartsTheme.hoverFill))
    }

    func testPressScaleComesFromToken() {
        XCTAssertEqual(SwiftlyButtonStyle.scale(pressed: false), 1)
        XCTAssertEqual(SwiftlyButtonStyle.scale(pressed: true), SwiftlyTokens.State.pressedScale)
    }

    func testProgressLine() {
        XCTAssertNil(SwiftlyButtonStyle.shownProgress(nil, enabled: true))
        XCTAssertNil(SwiftlyButtonStyle.shownProgress(0, enabled: true))
        XCTAssertNil(SwiftlyButtonStyle.shownProgress(0.5, enabled: false), "a disabled button draws no progress")
        XCTAssertEqual(SwiftlyButtonStyle.shownProgress(0.4, enabled: true), 0.4)
        XCTAssertEqual(SwiftlyButtonStyle.shownProgress(3, enabled: true), 1)
    }

    func testNoSquareButtons() {
        for mode in [SwiftlyButtonMode.play, .primary, .secondary, .icon, .quiet] {
            XCTAssertGreaterThan(SwiftlyButtonStyle.radius(mode, stretches: true), 0, "R3: no square button")
        }
        XCTAssertEqual(SwiftlyButtonStyle.radius(.primary, stretches: true), SwiftlyTokens.Radius.button)
        XCTAssertEqual(SwiftlyButtonStyle.radius(.secondary, stretches: true), SwiftlyTokens.Radius.control)
    }

    func testHeightsFollowTokens() {
        XCTAssertEqual(SwiftlyButtonStyle.height(.primary, .regular), SwiftlyTokens.Size.primaryHeight)
        XCTAssertEqual(SwiftlyButtonStyle.height(.secondary, .regular), SwiftlyTokens.Size.controlHeight)
        XCTAssertEqual(SwiftlyButtonStyle.height(.play, .compact), SwiftlyTokens.Size.controlHeight)
    }

    func testDisabledRules() {
        XCTAssertEqual(SwiftlyButtonStyle.wholeOpacity(.primary, enabled: false, pressed: false), 1, "white falls back to the locked fill")
        XCTAssertEqual(SwiftlyButtonStyle.wholeOpacity(.secondary, enabled: false, pressed: false), Double(SwiftlyTokens.State.disabledOpacity))
        XCTAssertEqual(SwiftlyButtonStyle.wholeOpacity(.quiet, enabled: true, pressed: true), Double(SwiftlyTokens.State.pressedDim))
    }

    /// The action row's fields match the play button above them (one size, one press).
    func testActionRowFieldMatchesPlayButton() {
        XCTAssertEqual(SwiftlyButtonStyle.height(.iconColumn, .regular), SwiftlyTokens.Size.primaryHeight)
        XCTAssertEqual(SwiftlyButtonStyle.radius(.iconColumn, stretches: true), SwiftlyButtonStyle.radius(.play, stretches: true))
        XCTAssertEqual(SwiftlyButtonStyle.scale(.iconColumn, pressed: true), SwiftlyTokens.State.pressedScale)
        XCTAssertEqual(SwiftlyButtonStyle.wholeOpacity(.iconColumn, enabled: true, pressed: true), 1, "the surface does not dim")
        XCTAssertEqual(SwiftlyButtonStyle.labelOpacity(.iconColumn, pressed: true, loading: false), Double(SwiftlyTokens.State.pressedDim))
        XCTAssertEqual(SwiftlyButtonStyle.labelOpacity(.play, pressed: true, loading: false), 1)
    }
}
