import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsRowTests: XCTestCase {
    func testRowMeasuresComeFromTokens() {
        XCTAssertEqual(SwiftlyRow<EmptyView>.minHeight, 52)
        XCTAssertEqual(SwiftlyTokens.Spacing.rowPadH, 18)
        XCTAssertEqual(SwiftlyTokens.Spacing.rowPadV, 14)
        XCTAssertEqual(SwiftlyTokens.Size.rowPick, 52)
    }

    func testDimmedRowKeepsTheDistanceToItsLine() {
        XCTAssertEqual(SwiftlyRow<EmptyView>.titleColor(dimmed: false), SwiftlyTokens.Colors.textPrimary)
        XCTAssertEqual(SwiftlyRow<EmptyView>.titleColor(dimmed: true), SwiftlyTokens.Colors.textTertiary)
    }

    func testPressedRowVeil() {
        XCTAssertNil(SwiftlyRowPressStyle.veil(pressed: false))
        XCTAssertEqual(SwiftlyRowPressStyle.veil(pressed: true), SwiftlyTokens.Colors.surfaceHover)
    }

    func testDownloadLineToneAndProgressBounds() {
        typealias D = SwiftlyDownloadRow<EmptyView, EmptyView>
        XCTAssertEqual(D.lineColor(.failed), SwiftlyTokens.Colors.stateError)
        XCTAssertEqual(D.lineColor(.loading), SwiftlyTokens.Colors.accentSelection)
        XCTAssertEqual(D.lineColor(.quiet), SwiftlyTokens.Colors.textTertiary)
        XCTAssertEqual(SwiftlyProgress.clamped(-1), 0)
        XCTAssertEqual(SwiftlyProgress.clamped(2), 1)
        XCTAssertEqual(SwiftlyProgress.clamped(.nan), 0)
        XCTAssertEqual(SwiftlyProgress.clamped(0.4), 0.4)
    }

    func testRowEndsGiveTheTitleTheWidthFirst() {
        typealias E = SwiftlyRowEnds
        XCTAssertEqual(E.shares(wants: (100, 50), room: 300).0, 100)
        XCTAssertEqual(E.shares(wants: (100, 50), room: 300).1, 50)
        // Long value, short title: the title keeps its width, the value gets the rest.
        let a = E.shares(wants: (90, 600), room: 300)
        XCTAssertEqual(a.0, 90); XCTAssertEqual(a.1, 210)
        // Long title, short value: the value keeps its width.
        let b = E.shares(wants: (600, 80), room: 300)
        XCTAssertEqual(b.0, 220); XCTAssertEqual(b.1, 80)
        // Both long: the title gets two thirds, the value truncates into the last third.
        let c = E.shares(wants: (600, 600), room: 300)
        XCTAssertEqual(c.0, 200); XCTAssertEqual(c.1, 100)
        XCTAssertEqual(E.shares(wants: (10, 10), room: -5).0, 0)
    }
}

final class PartsRowMediaTests: XCTestCase {
    func testOnlyAnArtistCoverIsRound() {
        XCTAssertNil(SwiftlyRowRules.coverRadius(.artist))
        for kind in [SwiftlyRowMediaKind.song, .album, .playlist] {
            XCTAssertEqual(SwiftlyRowRules.coverRadius(kind), SwiftlyTokens.Radius.thumb)
        }
    }

    func testCoverComesFromTokensOnEveryDevice() {
        for size in SwiftlyRowSize.allCases {
            XCTAssertEqual(SwiftlyRowRules.coverSide(size), SwiftlyTokens.Size.barCover)
        }
    }

    func testHeartGlyphFollowsState() {
        XCTAssertEqual(SwiftlyRowRules.heartGlyph(isOn: true), "heart.fill")
        XCTAssertEqual(SwiftlyRowRules.heartGlyph(isOn: false), "heart")
    }

    func testMediaRowIsInteractiveOnlyWithAnAction() {
        XCTAssertTrue(SwiftlyRowRules.isInteractive(mode: .media, hasAction: true))
        XCTAssertFalse(SwiftlyRowRules.isInteractive(mode: .media, hasAction: false))
    }

    @MainActor func testMediaRowBuildsForEveryAccessory() {
        let heart = SwiftlyRowAccessory.heart(isOn: true, label: Text(verbatim: "Like"), toggle: {})
        for acc in [SwiftlyRowAccessory.none, heart, .duration(Text(verbatim: "3:41"))] {
            _ = SwiftlyRow(media: .artist, cover: Color.gray, title: Text(verbatim: "T"), under: Text(verbatim: "U"),
                           accessory: acc, size: .phone).body
        }
    }
}
