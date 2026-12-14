import CoreGraphics
import Foundation

/// **Relative seeking by swiping across the picture** (feature request 04.12.: "Relatives Spulen, Wischen statt Tippen auf die Leiste").
/// All rules live here; `PlayerScreen` only feeds touches in and shows the result through the existing scrubber UI.
enum RelativeSeek {
    /// The pan engages only when it is clearly horizontal: |dx| > `dominance` * |dy| and |dx| >= `engageDistance` points.
    static let dominance: CGFloat = 2
    static let engageDistance: CGFloat = 12
    /// Touches that start closer than this to the left or right screen edge are left to the system (back swipe, edge levels).
    static let edgeInset: CGFloat = 24
    /// Seconds covered by a swipe over the full screen width, for a short title ...
    static let baseSpan: Double = 90
    /// ... which grows to this share of the duration for a long one ...
    static let durationShare: Double = 0.10
    /// ... but never beyond this many seconds.
    static let maxSpan: Double = 600

    /// Seconds a full-width swipe covers for a title of this length.
    static func span(duration: Double) -> Double {
        min(max(baseSpan, max(duration, 0) * durationShare), maxSpan)
    }

    /// Does this movement (since touch-down at `startX`) start a relative seek?
    static func engages(translation: CGSize, startX: CGFloat, width: CGFloat) -> Bool {
        guard width > 0, startX >= edgeInset, startX <= width - edgeInset else { return false }
        return abs(translation.width) >= engageDistance && abs(translation.width) > dominance * abs(translation.height)
    }

    /// The target second for a horizontal drag of `dx` points from `start`, clamped to the title.
    static func target(start: Double, dx: CGFloat, width: CGFloat, duration: Double) -> Double {
        guard width > 0 else { return start }
        let moved = Double(dx / width) * span(duration: duration)
        let upper = duration > 0 ? duration : .greatestFiniteMagnitude
        return min(max(start + moved, 0), upper)
    }
}
