import SwiftUI
#if os(iOS) && !targetEnvironment(macCatalyst)
import UIKit
#endif

/// Tells a tap from the end of a scroll. A slow, short drag on a row moves the page, and SwiftUI may still run the row's
/// button when the finger lifts: the row travelled with the finger, so the finger never left it.
/// The scroll view itself is asked, because it knows for certain that this finger scrolled. No recognizer of our own is
/// added: one on the row took the finger from the scroll view, one on the window left pages dead.
/// Only for fingers (iPhone, iPad). On the Mac a drag with the mouse never scrolls, and a real click right after a scroll
/// must count.
@MainActor
final class SwiftlyScrollTap {
    /// The button may run just before or just after the scroll view's own end of the same touch.
    static let grace: TimeInterval = 0.15

    private(set) var lastScroll: TimeInterval?

    /// The scroll view's pan reported at `time`.
    func noteScroll(at time: TimeInterval) { lastScroll = time }

    /// The rule: a press does nothing while a finger scrolls, nor in the moment the scroll ends.
    static func isScroll(panning: Bool, lastScroll: TimeInterval?, now: TimeInterval) -> Bool {
        if panning { return true }
        guard let lastScroll else { return false }
        return now - lastScroll < grace
    }

    #if os(iOS) && !targetEnvironment(macCatalyst)
    private struct Pan { weak var recognizer: UIPanGestureRecognizer? }
    private var pans: [Pan] = []

    private var panning: Bool {
        pans.contains {
            switch $0.recognizer?.state {
            case .began, .changed, .ended, .cancelled: true
            default: false
            }
        }
    }

    var endsScroll: Bool { Self.isScroll(panning: panning, lastScroll: lastScroll, now: CACurrentMediaTime()) }

    /// Listens to the pan of every scroll view around `view`.
    fileprivate func attach(from view: UIView) {
        detach()
        var parent = view.superview
        while let p = parent {
            if let scroll = p as? UIScrollView {
                scroll.panGestureRecognizer.addTarget(self, action: #selector(panned(_:)))
                pans.append(Pan(recognizer: scroll.panGestureRecognizer))
            }
            parent = p.superview
        }
    }

    fileprivate func detach() {
        for pan in pans { pan.recognizer?.removeTarget(self, action: #selector(panned(_:))) }
        pans = []
        lastScroll = nil
    }

    @objc private func panned(_ pan: UIPanGestureRecognizer) {
        noteScroll(at: CACurrentMediaTime())
        Self.latestPan = pan
        Self.latestScroll = lastScroll
    }

    /// The last scroll any row heard of, for a push that no button of ours carries (`SwiftlyScrollGate`).
    private static weak var latestPan: UIPanGestureRecognizer?
    private static var latestScroll: TimeInterval?
    fileprivate static var anyEndsScroll: Bool {
        let panning = switch latestPan?.state {
        case .began, .changed, .ended, .cancelled: true
        default: false
        }
        return isScroll(panning: panning, lastScroll: latestScroll, now: CACurrentMediaTime())
    }
    #else
    var endsScroll: Bool { false }
    #endif
}

#if os(iOS) && !targetEnvironment(macCatalyst)
/// An empty view behind the row: from here the scroll views around it are found.
struct SwiftlyScrollTapAnchor: UIViewRepresentable {
    let tap: SwiftlyScrollTap

    func makeUIView(context: Context) -> Anchor { Anchor(tap: tap) }
    func updateUIView(_ view: Anchor, context: Context) {}

    final class Anchor: UIView {
        private let tap: SwiftlyScrollTap

        init(tap: SwiftlyScrollTap) {
            self.tap = tap
            super.init(frame: .zero)
            isUserInteractionEnabled = false
            isAccessibilityElement = false
            backgroundColor = .clear
        }
        required init?(coder: NSCoder) { fatalError() }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window == nil { tap.detach() } else { tap.attach(from: self) }
        }
    }
}
#endif

/// **iOS 18: a scroll inside Apple's sheet does not take the finger away from the row under it**, so the row opened its page as
/// the profile scrolled (F-455, seen on 18.6). A row asks here before it acts. iOS 26 and later, the Mac and the TV: always `false`.
@MainActor public enum SwiftlyScrollGate {
    public static var swallowsTap: Bool {
        #if os(iOS) && !targetEnvironment(macCatalyst)
        if #available(iOS 26.0, *) { return false }
        return SwiftlyScrollTap.anyEndsScroll
        #else
        return false
        #endif
    }
}

extension View {
    /// Tells `SwiftlyScrollGate` about the scroll views around this row; iOS 26 and later get the row unchanged.
    @ViewBuilder public func swiftlyListensForScroll() -> some View {
        #if os(iOS) && !targetEnvironment(macCatalyst)
        if #available(iOS 26.0, *) { self } else { modifier(SwiftlyScrollListener()) }
        #else
        self
        #endif
    }
}

#if os(iOS) && !targetEnvironment(macCatalyst)
private struct SwiftlyScrollListener: ViewModifier {
    @State private var tap = SwiftlyScrollTap()
    func body(content: Content) -> some View {
        content.background { SwiftlyScrollTapAnchor(tap: tap).allowsHitTesting(false).accessibilityHidden(true) }
    }
}
#endif

/// The button of a switch row: a press flips, the end of a scroll does not. VoiceOver does not come through here (the row
/// is a `Toggle` for it).
struct SwiftlySwitchRowButton<Face: View>: View {
    let size: SwiftlyRowSize
    let look: SwiftlyRowLook
    let flip: () -> Void
    @ViewBuilder let face: Face
    @State private var tap = SwiftlyScrollTap()

    var body: some View {
        Button {
            guard !tap.endsScroll else { return }
            flip()
        } label: {
            face
        }
        .buttonStyle(SwiftlyRowButtonStyle(size: size, look: look))
        #if os(iOS) && !targetEnvironment(macCatalyst)
        .background { SwiftlyScrollTapAnchor(tap: tap).allowsHitTesting(false).accessibilityHidden(true) }
        #endif
    }
}
