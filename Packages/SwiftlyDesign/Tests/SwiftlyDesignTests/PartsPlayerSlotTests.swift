import Testing
import CoreGraphics
@testable import SwiftlyDesign

/// P9: the values of the player's bottom-right slot against the brief (v2.html).
struct PartsPlayerSlotTests {
    @Test func coldTrickplaySheetKeepsTimeAlignedAtBothEdges() {
        for (target, expected): (CGFloat, CGFloat) in [(65, 100), (500, 500), (935, 900)] {
            for half: CGFloat in [40, 100] {
                #expect(SwiftlyPlayerTheme.previewCenter(target: target, track: 1000, labelHalf: half,
                    imageWidth: 200, hasTrickplay: true) == expected)
            }
            #expect(SwiftlyPlayerTheme.previewCenter(target: target, track: 1000, labelHalf: 40,
                imageWidth: 200, hasTrickplay: false) == target)
        }
    }

    @Test func cardValues() {
        #expect(SwiftlyPending.playerNextWidth == 340)
        #expect(SwiftlyPending.playerNextRadius == 24)
        #expect(SwiftlyPending.playerNextThumbWidth == 96)
        #expect(SwiftlyPending.playerNextThumbHeight == 54)
        #expect(SwiftlyPending.playerNextThumbRadius == 12)
        #expect(SwiftlyPlayerNextCard.height == CGFloat(130))
    }

    /// The card and its still use one width: at 60 % of an upright iPhone the card (340 wide inside) hung over the right edge.
    @Test func nextCardFitsAnUprightPhone() {
        #expect(SwiftlyPlayerNextCard.width(safeWidth: 402, page: 20) == 340)
        #expect(SwiftlyPlayerNextCard.width(safeWidth: 375, page: 20) == 335)
        #expect(SwiftlyPlayerNextCard.width(safeWidth: 750, page: 20) == 340)
    }

    @Test func motionValues() {
        #expect(SwiftlyPending.playerSlotRise == 8)
        #expect(SwiftlyPending.playerSlotIn == 0.25)
        #expect(SwiftlyPending.playerSlotOut == 0.18)
        #expect(SwiftlyPending.playerChangeTime == 0.45)
        #expect(SwiftlyPending.playerChangeScale == 0.94)
        #expect(SwiftlyPending.playerChangeBlur == 4)
        #expect(SwiftlyPending.playerChangeHead == 3)
    }

    @Test func skipPillLitCopy() {
        #expect(SwiftlyPending.playerSkipLit.alpha == 0.92)
        #expect(SwiftlyPending.playerNextPillInk.light == 0x111111)
    }
}
