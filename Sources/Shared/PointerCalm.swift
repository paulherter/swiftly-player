import SwiftUI
import SwiftlyDesign

// **A page scrolls smoothly with the pointer on it** (Mac, iPad with a trackpad). The same way Swiftly Music goes
// (`WidePointerGate`, `WideScrollCalm`), for the Player's pages.

extension View {
    /// On a scroll view: while it moves, nobody asks what lies under the pointer, and placeholders hold their breath.
    /// On the iPhone and Apple TV, which have no pointer, nothing at all.
    @ViewBuilder func pointerCalm() -> some View {
        #if os(iOS)
        if PointerCalm.wanted { modifier(PointerCalmModifier()) } else { self }
        #else
        self
        #endif
    }
}

#if os(iOS)
import UIKit

/// Lies over the window while a page moves. UIKit asks what is under a pointer that stands still each time the page moves
/// beneath it, and SwiftUI answers by placing the whole page anew, once per frame. This empty view answers that one question
/// at once; clicks, touches and the scroll itself go past it.
@MainActor
private final class PointerGate: UIView {
    private static let gates = NSMapTable<UIWindow, PointerGate>.weakToWeakObjects()
    /// How many scrolls hold it.
    private var holds = 0
    /// Kept while it is held: the table alone keeps nothing alive.
    private static var standing: Set<PointerGate> = []

    static func hold(_ on: Bool, in window: UIWindow?) {
        guard let window else { return }
        let gate: PointerGate
        if let known = gates.object(forKey: window) { gate = known } else {
            guard on else { return }
            gate = PointerGate(frame: window.bounds)
            gate.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            gate.isAccessibilityElement = false
            gate.accessibilityElementsHidden = true
            gates.setObject(gate, forKey: window)
        }
        gate.holds = max(gate.holds + (on ? 1 : -1), 0)
        if gate.holds > 0 {
            standing.insert(gate)
            gate.frame = window.bounds
            if gate.superview !== window { window.addSubview(gate) }
        } else {
            gate.removeFromSuperview()
            standing.remove(gate)
        }
    }

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        event?.type == .hover ? self : nil
    }
}

/// Holds the gate and the placeholders' breathing from the first step of a scroll until the page has stood still for a moment,
/// whatever moves it: wheel, trackpad, keys or the way back to the top. A page that goes away in the middle lets go.
@MainActor
fileprivate final class PointerCalm {
    /// A pointer can be there: the Mac and the iPad.
    static let wanted: Bool = {
        #if DEBUG
        // Measuring the scroll without it.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyNoPointerCalm") { return false }
        #endif
        return ProcessInfo.processInfo.isMacCatalystApp || UIDevice.current.userInterfaceIdiom == .pad
    }()

    weak var window: UIWindow?
    /// The window that is held: the page may have left it by the time it lets go.
    private weak var held: UIWindow?
    private var holds = false, gated = false
    private var last = ContinuousClock.now
    private var wait: Task<Void, Never>?
    private static let still: Duration = .milliseconds(250)
    /// Longer than this for one step: the page only rolls out, and what comes to rest under the pointer may answer again.
    /// UIKit asks with each event of the scroll and never after the last one, so the gate has to go before the page stands.
    private static let slow: Duration = .milliseconds(50)

    func moved() {
        let quick = ContinuousClock.now - last < Self.slow
        last = .now
        if quick { gate(true) }
        guard !holds else { return }
        holds = true
        SwiftlyLoops.hold(true)
        wait = Task { [weak self] in
            while let self, holds {
                let since = ContinuousClock.now - last
                if since >= Self.still { return rest() }
                if since >= Self.slow { gate(false) }
                try? await Task.sleep(for: (since < Self.slow ? Self.slow : Self.still) - since)
                if Task.isCancelled { return }
            }
        }
    }

    private func gate(_ on: Bool) {
        guard on != gated else { return }
        gated = on
        if on { held = window }
        PointerGate.hold(on, in: held)
    }

    func rest() {
        gate(false)
        guard holds else { return }
        holds = false
        wait?.cancel()
        SwiftlyLoops.hold(false)
    }

    isolated deinit { rest() }
}

private struct PointerCalmModifier: ViewModifier {
    @State private var calm = PointerCalm()

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: CGPoint.self) {
                CGPoint(x: ($0.contentOffset.x / 8).rounded(), y: ($0.contentOffset.y / 8).rounded())
            } action: { _, _ in calm.moved() }
            .background(WindowOf { calm.window = $0 })
            .onDisappear { calm.rest() }
    }
}

/// Tells the window a page stands in.
private struct WindowOf: UIViewRepresentable {
    let told: @MainActor (UIWindow?) -> Void

    final class Probe: UIView {
        var told: (@MainActor (UIWindow?) -> Void)?
        override func didMoveToWindow() { super.didMoveToWindow(); told?(window) }
    }

    func makeUIView(context: Context) -> Probe {
        let view = Probe()
        view.isUserInteractionEnabled = false
        view.told = told
        return view
    }
    func updateUIView(_ view: Probe, context: Context) {}
}
#endif
