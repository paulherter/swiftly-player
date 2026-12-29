#if os(iOS)
import Testing
import UIKit
@testable import SwiftlyDesign

/// After a pull-down the system says "dismissed" while the player still flies: the caller hears it when the player is gone.
@MainActor struct PlayerCoverLeaveTests {
    private final class Cover {}
    private let first = Cover(), second = Cover()

    @Test func aPullDownIsToldWhenThePlayerHasLeft() {
        let leave = PlayerCoverLeave()
        var told = 0
        leave.stands(ObjectIdentifier(first))
        leave.dismissed { told += 1 }
        #expect(told == 0)
        leave.left(ObjectIdentifier(first))
        #expect(told == 1)
        leave.left(ObjectIdentifier(first))
        #expect(told == 1)
    }

    @Test func aPlayerThatHasLeftIsToldAtOnce() {
        let leave = PlayerCoverLeave()
        var told = 0
        leave.stands(ObjectIdentifier(first))
        leave.left(ObjectIdentifier(first))
        leave.dismissed { told += 1 }
        #expect(told == 1)
    }

    @Test func openedAgainMeanwhileNothingIsLostOrToldTwice() {
        let leave = PlayerCoverLeave()
        var told = 0
        leave.stands(ObjectIdentifier(first))
        leave.dismissed { told += 1 }
        leave.stands(ObjectIdentifier(second))
        #expect(told == 1)
        leave.left(ObjectIdentifier(first))
        leave.dismissed { told += 1 }
        #expect(told == 1)
        leave.left(ObjectIdentifier(second))
        #expect(told == 2)
    }

    /// Apple's zoom shrinks the page behind the player; the page takes it back at once.
    @Test func thePageBehindThePlayerIsNeverShrunk() {
        let layer = CALayer()
        let keeper = PlayerCoverEdges.Keeper()
        keeper.follow(layer)
        layer.sublayerTransform = CATransform3DMakeScale(0.9137, 0.9137, 1)
        #expect(CATransform3DIsIdentity(layer.sublayerTransform))
    }
}
#endif
