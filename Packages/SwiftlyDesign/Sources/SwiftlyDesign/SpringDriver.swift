import Foundation
import QuartzCore
#if os(macOS)
import AppKit
#endif

/// **A spring as numbers**: the same two values as SwiftUI's `Spring(duration:bounce:)`, solved exactly. A spring driven by
/// hand needs its place and its speed at every moment, so a finger can take it and let it go again without a jump.
public struct SwiftlySpring: Equatable, Sendable {
    /// The perceived length in seconds.
    public let duration: Double
    /// 0 settles without an overshoot; towards 1 it swings.
    public let bounce: Double

    public init(duration: Double, bounce: Double = 0) {
        self.duration = max(duration, 0.001)
        self.bounce = min(max(bounce, 0), 0.95)
    }

    /// Place and speed (per second) `time` seconds after the start at `from` with `velocity`, on the way to `to`.
    public func state(from: Double, to: Double, velocity: Double, time: Double) -> (value: Double, velocity: Double) {
        let w = 2 * Double.pi / duration, z = 1 - bounce
        let x = from - to, t = max(time, 0)
        if z >= 0.9999 {
            let b = velocity + w * x, e = exp(-w * t)
            return (to + (x + b * t) * e, (b - w * (x + b * t)) * e)
        }
        let d = w * (1 - z * z).squareRoot(), k = z * w
        let b = (velocity + k * x) / d, e = exp(-k * t)
        let c = cos(d * t), s = sin(d * t)
        let y = x * c + b * s
        return (to + y * e, ((b * c - x * s) * d - k * y) * e)
    }
}

/// **Springs that ask for the display's full rate.** On a ProMotion display a frame clock that names no range runs at 60 Hz;
/// this one asks for 80 to 120 while something moves or a finger holds it, and stands still otherwise.
///
/// Every value keeps its place and its speed. A new target takes both over, so a motion can be turned round, caught or thrown
/// at any moment. `onFrame` gets the values for the frame that is about to be shown.
@MainActor
public final class SwiftlySpringDriver {
    private struct Channel {
        var value: Double
        var velocity = 0.0
        var from = 0.0
        var start = 0.0
        var target: Double
        var spring = SwiftlySpring(duration: 0.3)
        var time = 0.0
        var moving = false
        /// Below this distance and ten times this speed the value stands on its target.
        var rest: Double
    }

    private var channels: [Channel]
    private var link: CADisplayLink?
    private var last: Double?
    /// The frames since the last `animate`: the first ones may not leap (`allowed`).
    private var young = 0
    private var held = false
    public var onFrame: () -> Void = {}

    /// `rest`: how near a value must be to its target to stop there (one per value).
    public init(values: [Double], rest: [Double]) {
        channels = zip(values, rest).map { Channel(value: $0, target: $0, rest: $1) }
    }

    public func value(_ i: Int) -> Double { channels[i].value }
    public func velocity(_ i: Int) -> Double { channels[i].velocity }
    public func target(_ i: Int) -> Double { channels[i].target }
    public func moving(_ i: Int) -> Bool { channels[i].moving }

    /// The unit of a value changed (a screen turned): how near counts as there.
    public func setRest(_ i: Int, _ rest: Double) { channels[i].rest = rest }

    /// Puts a value at a place without a motion (a finger moves it, or it jumps while nothing is seen).
    public func set(_ i: Int, _ value: Double) {
        channels[i].value = value
        channels[i].target = value
        channels[i].velocity = 0
        channels[i].moving = false
    }

    /// Stops a value where it is shown.
    public func stop(_ i: Int) { set(i, channels[i].value) }

    /// Sends a value to `target` from where it is, with its own speed or with `velocity` (a finger's, per second).
    public func animate(_ i: Int, to target: Double, _ spring: SwiftlySpring, velocity: Double? = nil) {
        channels[i].from = channels[i].value
        channels[i].start = velocity ?? channels[i].velocity
        channels[i].target = target
        channels[i].spring = spring
        channels[i].time = 0
        channels[i].moving = true
        young = 0
        run()
    }

    /// A finger is on the moving thing: the display keeps its full rate between the touches.
    public func hold(_ on: Bool) {
        held = on
        if on { run() }
    }

    /// One step of `seconds`: the display link's work, callable by a test.
    public func advance(by seconds: Double) {
        for i in channels.indices where channels[i].moving {
            var c = channels[i]
            c.time += seconds
            let now = c.spring.state(from: c.from, to: c.target, velocity: c.start, time: c.time)
            c.value = now.value
            c.velocity = now.velocity
            if abs(c.value - c.target) < c.rest, abs(c.velocity) < c.rest * 10 {
                c.value = c.target
                c.velocity = 0
                c.moving = false
            }
            channels[i] = c
        }
        onFrame()
    }

    // MARK: The clock

    /// Test builds read the frames here (the time each one began); `nil` in a store build.
    public static var onClock: ((Double) -> Void)?

    /// The rate the flight asks for (Apple's range for a motion that fills the screen).
    public nonisolated static let range = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
    /// A frame that came very late moves the spring by this much at most: it goes on from where it was seen, it does not leap.
    private nonisolated static let longest = 1.0 / 30
    /// So many frames after a new target count as its start.
    private nonisolated static let start = 4

    /// How far a frame may move the springs. A motion starts in the pass that also changes everything else for it, so one of its
    /// first frames is easily late, and right there the spring is at its fastest: a step of two frames is seen as a missing
    /// picture. The first frames go on by one frame each, the motion ends a moment later instead.
    nonisolated static func allowed(_ step: Double, frame: Double, young: Int) -> Double {
        let most = young < start && frame > 0 ? min(frame, longest) : longest
        return min(max(step, 0), most)
    }

    private func run() {
        guard link == nil else { return }
        last = nil
        let tick = Tick(self)
        #if os(macOS)
        guard let link = NSScreen.main?.displayLink(target: tick, selector: #selector(Tick.fire(_:))) else { return }
        #else
        let link = CADisplayLink(target: tick, selector: #selector(Tick.fire(_:)))
        #endif
        link.preferredFrameRateRange = Self.range
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    /// When the frame of a tick is really shown. A tick that waited behind a long pass of the main thread (a motion starts in
    /// the pass that also builds what comes in) still names the frame it was meant for, which is over: its picture comes
    /// with the next one. Counted from the frame that was missed, the second step of the motion was two steps long.
    nonisolated static func shown(target: Double, frame: Double, now: Double) -> Double {
        guard frame > 0, now > target else { return target }
        return target + ((now - target) / frame).rounded(.up) * frame
    }

    fileprivate func frame(_ link: CADisplayLink) {
        Self.onClock?(link.timestamp)
        // The place for the moment the frame is shown, not for the moment it is computed.
        let frame = link.targetTimestamp - link.timestamp
        let shown = Self.shown(target: link.targetTimestamp, frame: frame, now: CACurrentMediaTime())
        let step = shown - (last ?? shown - frame)
        last = shown
        if channels.contains(where: \.moving) { advance(by: Self.allowed(step, frame: frame, young: young)); young += 1 }
        if !held, !channels.contains(where: \.moving) {
            link.invalidate()
            if self.link === link { self.link = nil }
        }
    }

    /// The link keeps its target alive, so the target holds the driver weakly.
    private final class Tick: NSObject {
        weak var driver: SwiftlySpringDriver?
        init(_ driver: SwiftlySpringDriver) { self.driver = driver }
        @MainActor @objc func fire(_ link: CADisplayLink) {
            if let driver { driver.frame(link) } else { link.invalidate() }
        }
    }
}
