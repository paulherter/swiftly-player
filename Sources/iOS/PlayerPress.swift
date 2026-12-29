import SwiftUI
import UIKit

/// **What a press on the bare picture does, by what pressed it** (F-595). A finger keeps the touch player's rules. A mouse or
/// trackpad gets those of the player on Windows and Linux: a click shows the controls and never hides them or pauses, a double
/// click switches full screen. Told apart by the press, not by the device, so an iPad has both at once.
enum PlayerPress {
    enum Zone: Equatable { case side, centre }
    enum Action: Equatable { case toggleControls, showControls, playPause, seek, fullScreen }

    /// How long a click waits for its second, as on Windows and Linux.
    static let doubleClick = 0.4

    /// `second`: this press follows another one closely enough. `ownsWindow`: there is a window to put into full screen (the
    /// Mac); the iPad has none, so there a double click seeks as a double tap does.
    static func action(pointer: Bool, ownsWindow: Bool, zone: Zone, live: Bool, second: Bool) -> Action {
        let seeks = second && zone == .side && !live
        if pointer {
            if ownsWindow { return second ? .fullScreen : .showControls }
            return seeks ? .seek : .showControls
        }
        if live { return .toggleControls }
        if zone == .centre { return .playPause }
        return seeks ? .seek : .toggleControls
    }
}

/// **The clicks on the Mac's picture, by their times.** The first click may bring the controls up right under the pointer: the
/// pause button then stood where the second click lands, and a double click paused instead of switching full screen. So for as
/// long as that click waits for its second, the buttons it brought are not hit yet and the click falls through to the picture.
/// Buttons that were up before the click are hit as always. Times in seconds, from any one clock.
struct PlayerClicks: Equatable {
    private var first: Double?
    /// When a click brought the controls up, while it still waits for its second.
    private var raised: Double?

    /// The buttons the last click brought up are not hit yet.
    var holdsButtons: Bool { raised != nil }

    /// A click on the picture; true when it is the second of a double click. After that one the next is a first again.
    mutating func click(at now: Double, controlsShown: Bool) -> Bool {
        let second = first.map { now - $0 < PlayerPress.doubleClick } ?? false
        first = second ? nil : now
        raised = second || controlsShown ? nil : now
        return second
    }

    /// Hands the buttons over once the time for the second click is up; earlier it changes nothing.
    mutating func pass(at now: Double) {
        if let since = raised, now - since >= PlayerPress.doubleClick { raised = nil }
    }
}

/// Whether the press that began last came from a mouse or trackpad. Read when a press ends, never drawn, so not observed.
@MainActor final class PlayerPressSource {
    #if targetEnvironment(macCatalyst)
    // A Mac has no touch screen.
    let pointer = true
    #else
    fileprivate(set) var pointer = false
    #endif
}

#if !targetEnvironment(macCatalyst)
/// Notes for every press on an iPad what made it. The recognizer takes no touch at all (it is asked and says no), so nothing
/// about the finger's own gestures changes. It sits on the topmost view above the player.
struct PlayerPressWatch: UIViewRepresentable {
    let source: PlayerPressSource

    func makeUIView(context: Context) -> PressAnchor { PressAnchor(source) }
    func updateUIView(_ view: PressAnchor, context: Context) {}
    static func dismantleUIView(_ view: PressAnchor, coordinator: ()) { view.release() }

    final class PressAnchor: UIView, UIGestureRecognizerDelegate {
        private let source: PlayerPressSource
        private lazy var watcher: UITapGestureRecognizer = {
            let watcher = UITapGestureRecognizer()
            watcher.cancelsTouchesInView = false
            watcher.delegate = self
            return watcher
        }()

        init(_ source: PlayerPressSource) {
            self.source = source
            super.init(frame: .zero)
            isUserInteractionEnabled = false
        }
        required init?(coder: NSCoder) { fatalError("not used") }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            release()
            guard let window, UIDevice.current.userInterfaceIdiom == .pad else { return }
            var top: UIView = self
            while let above = top.superview, above !== window { top = above }
            top.addGestureRecognizer(watcher)
        }

        func release() { watcher.view?.removeGestureRecognizer(watcher) }

        func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            source.pointer = touch.type == .indirectPointer
            return false
        }
    }
}
#endif
