import SwiftUI

/// The maths behind the Wiedergabe sheet: one spring for open and close that takes the finger's
/// velocity, a rubber band above the open position, and a way to catch a running spring.
/// Ported 1:1 from the old app (`Blattphysik`, `Halt`, `Praesenz`); every number is a `music.*` token.
///
/// ui-gefuehl / gestures: follow the finger 1:1 downward, rubber band upward, hand the release
/// velocity to the spring, no overshoot on a fast throw, a grab mid-spring holds the shown position.
enum SheetPhysics {
    private typealias T = SwiftlyDesignTokens.Touch

    /// Grows with the pull, so the sheet never hard-stops: `c = music.sheet-rubber` (UIScrollView's 0.55).
    static func rubber(_ pull: CGFloat, height: CGFloat) -> CGFloat {
        let h = max(height, 1)
        return (1 - (1 / (pull * CGFloat(T.musicSheetRubber) / h + 1))) * h
    }

    /// **The spring of the sheet**: open 0.38 s, close 0.34 s, both critically damped (no bounce), carrying the
    /// finger's velocity. `velocity` is in points per second; the spring counts rests per second, so it is
    /// divided by the distance still to travel and counts at most `velocity-cap` (20).
    ///
    /// Reduced Motion: the short cross-fade instead of a spring.
    @MainActor
    static func spring(from here: CGFloat, to target: CGFloat, velocity: CGFloat) -> Animation {
        if Theme.motionReduced { return Theme.fadeReduced }
        // the old 0.5 / 0.4 s felt like slow motion; open 0.38 s, close 0.34 s (ui-gefuehl: response 0.3-0.4), critically damped; the release velocity still
        // goes into the spring.
        let distance = max(abs(target - here), 1)
        let direction: CGFloat = target >= here ? 1 : -1
        let cap = T.musicSheetVelocityCap
        let start = min(max(Double(velocity * direction / distance), -cap), cap)
        return .interpolatingSpring(duration: duration(from: here, to: target),
                                    bounce: 0,
                                    initialVelocity: start)
    }

    /// The spring's time by direction. Positions are the top edge's distance from the open position (0 = open,
    /// `travel` = mini player): toward 0 opens or springs back (0.38 s), away from it closes (0.34 s).
    static func duration(from here: CGFloat, to target: CGFloat) -> Double {
        target <= here ? 0.38 : 0.34   // token-lint: allow Apple Music open and close times
    }

    /// **The swap between the cover and the head** (lyrics, queue): the sheet's own spring without a bounce, so a
    /// tap during the motion turns it round from where it is, with its speed. Reduced Motion: the short fade.
    @MainActor
    static var headAnimation: Animation {
        Theme.motionReduced ? Theme.fadeReduced : .spring(duration: T.musicSheetSpringDuration, bounce: 0)
    }

    /// The release velocity above which the finger's direction decides open or closed (pt/s); below it the
    /// position decides.
    static let decisiveVelocity: CGFloat = 300
    /// Dragged down this far (share of the travel) or thrown faster than `closeVelocity`: the sheet closes.
    static let closeShare: CGFloat = 0.25
    static let closeVelocity: CGFloat = 500   // reference: 500 pt/s
    /// A touch that moved less than this (pt) is a tap, not a grab.
    static let tapSlop: CGFloat = 10
    /// How far the open sheet gives way upward at most, measured with the rubber band (pt): a few points, like
    /// Apple Music's sheet; the page behind never shows.
    static let rubberSpan: CGFloat = 8
}

/// **An animation that replaces a running spring and ends at once**, so a value stands where it is
/// shown. A change without animation is not enough: SwiftUI layers springs instead of replacing them
/// (measured in the old app: the card jumped by up to 390 pt on a grab and then ran on).
struct SheetHold: CustomAnimation {
    func animate<V: VectorArithmetic>(value: V, time: TimeInterval, context: inout AnimationContext<V>) -> V? {
        nil
    }

    func shouldMerge<V: VectorArithmetic>(previous: Animation, value: V, time: TimeInterval,
                                          context: inout AnimationContext<V>) -> Bool {
        true
    }
}

/// **What the last frame really showed**: share and offset as `SheetCardLayout` receives them every frame.
/// A `body` only sees target values; whoever grabs mid-spring needs the shown position. Not `@Observable`:
/// written every frame, read only on a grab.
@MainActor
final class SheetPresence {
    private(set) var share: CGFloat = 0
    private(set) var offset: CGFloat = 0

    func remember(_ flight: SheetFlight) {
        share = flight.share
        offset = flight.offset
    }
}

// MARK: - Short fades of the Wiedergabe

extension Motion {
    /// **A small state change in place** (a plate behind an icon, a pane swap, a device name): ease-out, 0.2 s; none under Reduce Motion.
    static var fadeShort: Animation? { Theme.motionReduced ? nil : .easeOut(duration: 0.2) }
    /// **Title and artist leave** on a new song: ease-out, 0.12 s (an exit that starts fast, never an ease-in).
    static let textFadeOut = Animation.easeOut(duration: 0.12)
    /// **Title and artist arrive**: ease-out, 0.15 s.
    static let textFadeIn = Animation.easeOut(duration: 0.15)
    /// **The new ground covers the old** on a new song: ease-out, 0.25 s, so it answers "next" at once.
    static let groundIn = Animation.easeOut(duration: 0.25)
}
