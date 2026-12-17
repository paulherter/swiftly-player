import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsTileCaptionTests: XCTestCase {
    func testCaptionUsesTheTileAndCaptionTokens() {
        XCTAssertEqual(SwiftlyTileCaption.titleToken, SwiftlyTokens.TypeScale.labelTile)
        XCTAssertEqual(SwiftlyTileCaption.subtitleToken, SwiftlyTokens.TypeScale.captionSmall)
    }

    func testFixedLinesTakeTheTokenLineHeights() {
        XCTAssertEqual(SwiftlyTileCaption.lineHeight(SwiftlyTileCaption.titleToken, fixed: true), SwiftlyTokens.TypeScale.labelTile.lineHeight)
        XCTAssertEqual(SwiftlyTileCaption.lineHeight(SwiftlyTileCaption.subtitleToken, fixed: true), SwiftlyTokens.TypeScale.captionSmall.lineHeight)
        XCTAssertNil(SwiftlyTileCaption.lineHeight(SwiftlyTileCaption.titleToken, fixed: false))
    }

    func testPictureGapIsTheSmallSpacingStep() {
        XCTAssertEqual(SwiftlyTileTheme.pictureGap, SwiftlyTokens.Spacing.sm)
        XCTAssertEqual(SwiftlyTileTheme.captionGap, 2)
    }

    func testTilePressIsThePackageScale() {
        XCTAssertEqual(SwiftlyTokens.State.pressedScale, 0.97)
    }
}
