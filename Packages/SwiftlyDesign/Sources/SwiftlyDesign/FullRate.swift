#if os(iOS)
import SwiftUI
import UIKit

/// **The display's full rate for motions SwiftUI drives.** SwiftUI's own frame clock names no range (measured), so on a
/// ProMotion display the slowest clock that does name one can set the pace. While a finger is down, and shortly after it left,
/// this asks for 80 to 120 frames: every press, swipe, tab change and pushed page starts under a touch. At rest it asks for
/// nothing. Motions without a finger call `hold(for:)`.
@MainActor
public enum SwiftlyFullRate {
    /// How long a motion that a touch started may run on after the finger left.
    private static let tail: Double = 0.7
    private static let beat = Beat()
    private static var link: CADisplayLink?
    private static var touches = 0
    private static var until: Double = 0

    /// The app's window: its touches raise the rate. Once per window.
    public static func follow(_ window: UIWindow) {
        guard !(window.gestureRecognizers ?? []).contains(where: { $0 is TouchWatch }) else { return }
        window.addGestureRecognizer(TouchWatch())
    }

    /// A motion of this length starts now.
    public static func hold(for seconds: Double) {
        until = max(until, CACurrentMediaTime() + seconds)
        run()
    }

    fileprivate static func finger(_ down: Bool) {
        touches = max(0, touches + (down ? 1 : -1))
        if down { run() } else { hold(for: tail) }
    }

    /// Whether the full rate is asked for right now (tests).
    public static var asks: Bool { link != nil }

    private static func run() {
        // A display without a high rate, or Reduce Motion with nothing that travels: nothing to ask for.
        guard link == nil, UIScreen.main.maximumFramesPerSecond > 60, !UIAccessibility.isReduceMotionEnabled else { return }
        let link = CADisplayLink(target: beat, selector: #selector(Beat.fire(_:)))
        link.preferredFrameRateRange = SwiftlySpringDriver.range
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    fileprivate static func check(_ link: CADisplayLink) {
        SwiftlySpringDriver.onClock?(link.timestamp)
        guard touches == 0, CACurrentMediaTime() > until else { return }
        link.invalidate()
        self.link = nil
    }

    private final class Beat: NSObject {
        @MainActor @objc func fire(_ link: CADisplayLink) { SwiftlyFullRate.check(link) }
    }

    /// Sees touches, never recognizes and never takes one.
    private final class TouchWatch: UIGestureRecognizer, UIGestureRecognizerDelegate {
        private var down = false

        init() {
            super.init(target: nil, action: nil)
            cancelsTouchesInView = false
            delaysTouchesBegan = false
            delaysTouchesEnded = false
            delegate = self
        }

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) { set(true) }
        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { if event.allTouches?.allSatisfy({ $0.phase == .ended || $0.phase == .cancelled }) ?? true { state = .failed } }
        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { state = .failed }
        override func reset() { set(false) }

        private func set(_ on: Bool) {
            guard down != on else { return }
            down = on
            SwiftlyFullRate.finger(on)
        }

        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
        override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
        override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
    }
}

extension View {
    /// On the app's root: its window's touches ask for the full rate.
    public func swiftlyFullRateOnTouch() -> some View { background(WindowSeen().allowsHitTesting(false).accessibilityHidden(true)) }
}

private struct WindowSeen: UIViewRepresentable {
    func makeUIView(context: Context) -> Seen { Seen() }
    func updateUIView(_ view: Seen, context: Context) {}

    final class Seen: UIView {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if let window { SwiftlyFullRate.follow(window) }
        }
    }
}
#endif
