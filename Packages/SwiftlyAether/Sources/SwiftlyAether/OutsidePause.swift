import AVFoundation

// The buttons of the Picture in Picture window and of an AirPlay receiver stop the AVPlayer itself, past the engine's
// `pause()`. For 30 s after a stall the engine takes such a stop for a false one and plays again, up to three times. A stop
// somebody asked for says so (`setRateCalled`); the false one of a stall does not, and the engine keeps healing that one.
public enum OutsidePause {
    /// `true` when the stop was pressed outside the app and the engine must be told before it plays again.
    public static func isPress(reason: AVPlayer.RateDidChangeReason?, rate: Float, enginePlays: Bool,
                               controlledOutside: Bool, rebuilding: Bool) -> Bool {
        reason == .setRateCalled && rate == 0 && enginePlays && controlledOutside && !rebuilding
    }
}
