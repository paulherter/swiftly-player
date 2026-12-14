import SwiftUI
import UIKit

/// One owner of the swipe-back gesture per navigation controller.
///
/// Hiding the navigation bar loses the gesture (iOS ties it to the bar's back button). The recognizer has exactly one
/// delegate; the old code let every pushed page's holder take it over weakly, so after Back the delegate was nil and a
/// left-edge swipe on the root page began a pop with one controller: the stack froze (the screen looked normal and took
/// no taps). Now the navigation controller owns one delegate for its whole life (associated object, held strongly) and
/// it only lets a pop begin when there is a page to pop to and nothing is moving.
final class NavSwipeBackGate: NSObject, UIGestureRecognizerDelegate {
    private weak var nav: UINavigationController?
    nonisolated(unsafe) private static var key: UInt8 = 0

    /// Idempotent: the first call creates the gate and keeps it alive with the controller; later calls only re-enable.
    @MainActor
    static func install(on nav: UINavigationController?) {
        guard let nav, let gesture = nav.interactivePopGestureRecognizer else { return }
        let gate: NavSwipeBackGate
        if let have = objc_getAssociatedObject(nav, &key) as? NavSwipeBackGate {
            gate = have
        } else {
            gate = NavSwipeBackGate()
            gate.nav = nav
            objc_setAssociatedObject(nav, &key, gate, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
        if gesture.delegate !== gate { gesture.delegate = gate }
        // The Mac has no swipe back: both recognizers stay off,
        // and the gate lets none begin should the system switch one on again.
        if ProcessInfo.processInfo.isMacCatalystApp {
            gesture.isEnabled = false
            if #available(iOS 26.0, *) { nav.interactiveContentPopGestureRecognizer?.isEnabled = false }
            return
        }
        gesture.isEnabled = true
        // iOS 26: back from anywhere on the page, not only the left edge. A hidden bar loses this one too; the same gate decides when it may begin.
        if #available(iOS 26.0, *), let content = nav.interactiveContentPopGestureRecognizer {
            if content.delegate !== gate { content.delegate = gate }
            content.isEnabled = true
        }
    }

    /// The whole rule, apart from UIKit so a unit test can call it: more than one page, no transition running, and the top
    /// page is not a zoom page (it has its own edge dismissal; a second left-edge pop gesture would fight it).
    @MainActor
    static func mayBegin(_ nav: UINavigationController) -> Bool {
        guard !ProcessInfo.processInfo.isMacCatalystApp else { return false }
        guard nav.viewControllers.count > 1, nav.transitionCoordinator == nil else { return false }
        if #available(iOS 18.0, *), nav.topViewController?.preferredTransition != nil { return false }
        return true
    }

    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        MainActor.assumeIsolated { nav.map(Self.mayBegin) ?? false }
    }
}

/// Put as `.background(SwipeBack())` on every pushed page that hides the navigation bar.
struct SwipeBack: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> UIViewController { Holder() }
    func updateUIViewController(_ vc: UIViewController, context: Context) {}

    private final class Holder: UIViewController {
        override func didMove(toParent parent: UIViewController?) {
            super.didMove(toParent: parent)
            NavSwipeBackGate.install(on: navigationController)
        }
        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            NavSwipeBackGate.install(on: navigationController)
        }
    }
}
