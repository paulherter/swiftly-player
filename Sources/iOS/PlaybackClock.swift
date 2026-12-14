import Foundation
import Observation

/// **The player's clock: position and duration, kept out of the screen's `body`.**
///
/// `PlayerScreen` has a long body (controls, layers, offers, badges). If the position lived in its `@State`, every
/// tick that changed it would rebuild all of that. Here the exact values are plain storage that no view observes
/// (`position`, `duration`: read by the tick, the reports and the offer logic), and the views that really show time
/// (`TimeStrip`) read the `shown…` values, which change only when the picture would: a new second in the label, or a
/// bar movement of half a point.
@MainActor
@Observable
final class PlaybackClock {
    /// The exact position. Not observed: reading it in a `body` does not subscribe that body.
    @ObservationIgnored private var exactPosition: Double
    @ObservationIgnored private var exactDuration: Double = 0
    /// Width of the time bar in points, to tell a visible bar movement from noise.
    @ObservationIgnored var barWidth: Double = 400
    /// Called after every write to the exact position (the screen refreshes the stored offer from it).
    @ObservationIgnored var moved: (() -> Void)?
    /// Called when the duration changed.
    @ObservationIgnored var lengthChanged: (() -> Void)?

    /// What the time row shows. Observed.
    private(set) var shownPosition: Double
    private(set) var shownDuration: Double = 0

    init(position: Double) {
        exactPosition = position
        shownPosition = position
    }

    var position: Double {
        get { exactPosition }
        set {
            exactPosition = newValue
            if isVisible(newValue) { shownPosition = newValue }
            moved?()
        }
    }

    var duration: Double {
        get { exactDuration }
        set {
            guard newValue != exactDuration else { return }
            exactDuration = newValue
            shownDuration = newValue
            lengthChanged?()
        }
    }

    /// Does this value change anything the eye can see?
    private func isVisible(_ new: Double) -> Bool {
        if Int(max(new, 0)) != Int(max(shownPosition, 0)) { return true }
        // Without a duration there is no bar movement to see: whole seconds only.
        guard exactDuration > 0 else { return false }
        return abs(new - shownPosition) / max(exactDuration, 1) * barWidth >= 0.5
    }
}
