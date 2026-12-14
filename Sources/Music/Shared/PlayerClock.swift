import Foundation

/// One clock format for the player: m:ss, and h:mm:ss from one hour.
/// Non-finite or negative input reads as 0:00 (never traps on Int()).
enum PlayerClock {
    static func text(_ seconds: TimeInterval) -> String {
        guard seconds.isFinite else { return "0:00" }
        let s = Int(min(max(seconds, 0), 359_999).rounded())
        if s >= 3600 { return String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) }
        return String(format: "%d:%02d", s / 60, s % 60)
    }
}
