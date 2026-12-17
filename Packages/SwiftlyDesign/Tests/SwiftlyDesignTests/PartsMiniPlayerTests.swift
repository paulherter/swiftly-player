import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsMiniPlayerTests: XCTestCase {
    func testModeByDevice() {
        XCTAssertFalse(SwiftlyMiniRules.isBar(.phone))
        XCTAssertFalse(SwiftlyMiniRules.isBar(.pad))
        XCTAssertTrue(SwiftlyMiniRules.isBar(.mac))
    }

    func testCoverByAppAndMode() {
        XCTAssertEqual(SwiftlyMiniRules.coverWidth(.music, bar: false), 32)
        XCTAssertEqual(SwiftlyMiniRules.coverWidth(.player, bar: false), 57)
        XCTAssertEqual(SwiftlyMiniRules.coverWidth(.music, bar: true), 48)
        XCTAssertEqual(SwiftlyMiniRules.coverWidth(.player, bar: true), 85)
    }

    func testGlyphAndSkipByState() {
        XCTAssertEqual(SwiftlyMiniRules.glyphName(.playing), "pause.fill")
        XCTAssertEqual(SwiftlyMiniRules.glyphName(.paused), "play.fill")
        XCTAssertEqual(SwiftlyMiniRules.glyphName(.loading), "play.fill")
        XCTAssertTrue(SwiftlyMiniRules.canSkip(.playing, hasNext: true))
        XCTAssertFalse(SwiftlyMiniRules.canSkip(.playing, hasNext: false))
        XCTAssertFalse(SwiftlyMiniRules.canSkip(.loading, hasNext: true))
    }
    /// Music's capsule cover is a rounded square, never a circle, and stands so far in that its corner keeps the
    /// top/bottom inset to the capsule's rounding.
    func testMusicCoverSquareAndInsetAlongTheRounding() {
        let r = SwiftlyMiniRules.coverRadius(.music, bar: false)
        XCTAssertEqual(r, SwiftlyTokens.Radius.small)
        XCTAssertLessThan(r, SwiftlyMiniRules.coverHeight(bar: false) / 2)
        let capsule = SwiftlyMiniTheme.height / 2
        let inset = (SwiftlyMiniTheme.height - SwiftlyMiniRules.coverHeight(bar: false)) / 2
        // The centre of the cover's top-left corner arc, from the centre of the capsule's left half circle.
        let dx = capsule - (SwiftlyMiniRules.coverLead(.music) + r)
        let dy = capsule - (inset + r)
        XCTAssertEqual(capsule - ((dx * dx + dy * dy).squareRoot() + r), inset, accuracy: 0.001)
    }
}
