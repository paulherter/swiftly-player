import Testing
import CoreGraphics
@testable import SwiftlyDesign

/// P9: the values of the player's bottom-right slot against the brief (v2.html).
struct PartsPlayerSlotTests {
    @Test func cardValues() {
        #expect(SwiftlyPending.playerNextWidth == 340)
        #expect(SwiftlyPending.playerNextRadius == 24)
        #expect(SwiftlyPending.playerNextThumbWidth == 96)
        #expect(SwiftlyPending.playerNextThumbHeight == 54)
        #expect(SwiftlyPending.playerNextThumbRadius == 12)
        #expect(SwiftlyPlayerNextCard.height == CGFloat(130))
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
