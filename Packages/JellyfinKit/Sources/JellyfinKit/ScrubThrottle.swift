import Foundation

/// **Coalesces the position updates of a scrub drag.** The finger reports up to 120 times a
/// second; the core needs far fewer. A value passes when it is the first of the drag, or when
/// at least `interval` seconds have passed since the last one that passed. Dropped values are
/// harmless: the release always sends its own final value.
public struct ScrubThrottle: Sendable, Equatable {
    public let interval: Double
    private var lastSent: Double?

    public init(interval: Double = 1.0 / 30) { self.interval = interval }

    /// `true` if the value at `now` (any monotonic clock, in seconds) should be sent.
    public mutating func accept(at now: Double) -> Bool {
        if let lastSent, now - lastSent < interval { return false }
        lastSent = now
        return true
    }

    /// Call when a new drag starts, so its first value passes.
    public mutating func reset() { lastSent = nil }
}
