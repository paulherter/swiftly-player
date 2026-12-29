import Foundation

/// **Who holds what only one player can hold** (the Back key, the remote control, the mark "a player is open").
///
/// A player that closes leaves the screen a moment later than the next one may come. It then gives back what it took, and only
/// that: what the next player has taken meanwhile stays.
public struct PlayerClaim: Sendable, Equatable {
    private var holder: UUID?

    public init() {}

    public mutating func take(_ player: UUID) { holder = player }

    /// `true` when `player` still held it: then nobody does now, and the caller clears up.
    public mutating func giveBack(_ player: UUID) -> Bool {
        guard holder == player else { return false }
        holder = nil
        return true
    }
}
