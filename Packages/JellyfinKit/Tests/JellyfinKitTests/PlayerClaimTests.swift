import Foundation
import Testing
@testable import JellyfinKit

/// Apple TV: a film started while the one before still fades out kept neither Back nor the remote control, because the old
/// player's page left after the new one had come.
@Suite struct PlayerClaimTests {
    private let old = UUID(), new = UUID()

    @Test func aPlayerThatLeavesLateTakesNothingFromTheNext() {
        var claim = PlayerClaim()
        claim.take(old)
        claim.take(new)
        let answer1 = claim.giveBack(old)
        #expect(!answer1)
        let answer2 = claim.giveBack(new)
        #expect(answer2)
    }

    @Test func aPlayerThatLeavesFirstClearsUp() {
        var claim = PlayerClaim()
        claim.take(old)
        let answer3 = claim.giveBack(old)
        #expect(answer3)
        claim.take(new)
        let answer4 = claim.giveBack(new)
        #expect(answer4)
    }

    @Test func nobodyClearsUpTwice() {
        var claim = PlayerClaim()
        let answer5 = claim.giveBack(old)
        #expect(!answer5)
        claim.take(old)
        let answer6 = claim.giveBack(old)
        #expect(answer6)
        let answer7 = claim.giveBack(old)
        #expect(!answer7)
    }

    /// The same page comes again before it was gone.
    @Test func theSamePlayerMayTakeItAgain() {
        var claim = PlayerClaim()
        claim.take(old)
        claim.take(old)
        let answer8 = claim.giveBack(old)
        #expect(answer8)
    }
}
