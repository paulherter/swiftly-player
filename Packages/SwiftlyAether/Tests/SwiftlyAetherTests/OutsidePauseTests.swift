import AVFoundation
import Testing
@testable import SwiftlyAether

@Suite struct OutsidePauseTests {
    private func press(_ reason: AVPlayer.RateDidChangeReason?, rate: Float = 0, plays: Bool = true,
                       outside: Bool = true, rebuilding: Bool = false) -> Bool {
        OutsidePause.isPress(reason: reason, rate: rate, enginePlays: plays, controlledOutside: outside, rebuilding: rebuilding)
    }

    @Test func aPauseInTheSmallWindowIsAPress() { #expect(press(.setRateCalled)) }

    /// The false stop of a stall names no caller: the engine goes on healing it.
    @Test func aStopNobodyAskedForIsNone() {
        #expect(!press(nil))
        #expect(!press(.audioSessionInterrupted))
        #expect(!press(.appBackgrounded))
        #expect(!press(.setRateFailed))
    }

    @Test func playingOnIsNoPause() { #expect(!press(.setRateCalled, rate: 1)) }
    @Test func anEngineThatAlreadyRestsIsLeftAlone() { #expect(!press(.setRateCalled, plays: false)) }
    /// Inside the app every pause goes through the engine; what stops the player there is the engine's own work.
    @Test func withoutAWindowOrAReceiverItIsTheEngine() { #expect(!press(.setRateCalled, outside: false)) }
    /// A rebuild stops the old item before it puts in the new one.
    @Test func theStopOfARebuildIsNone() { #expect(!press(.setRateCalled, rebuilding: true)) }
}
