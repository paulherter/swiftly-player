import Foundation

/// **Which of several overlapping jumps is the current one.**
///
/// A jump takes a moment, and a newer one replaces it. When a jump comes back it may only finish its work (the position,
/// the still picture of a paused film) if nothing newer began. Comparing the targets is not enough: two jumps to the same
/// place look alike, the replaced one finished in the name of the running one, and the paused picture stayed the old one.
public struct SeekTurns: Sendable {
    private var latest = 0

    public init() {}

    /// A new jump begins; every earlier one is replaced.
    public mutating func begin() -> Int {
        latest += 1
        return latest
    }

    /// The jump that came back is still the newest.
    public func isCurrent(_ turn: Int) -> Bool { turn == latest }
}
