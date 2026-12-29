import JellyfinKit
import UIKit
import ObjectiveC

/// **Back must never be lost in the player.**
///
/// Measured on the Apple TV: after the controls came up at the start of a film (focus reported on the bar), the Menu press reached the app but `onExitCommand` never ran. Press after press, the screen stayed as it was, while Play/Pause still worked. A press at the application level is seen regardless of what the focus system thinks, so this watches there: if the player's own handler has not answered a Menu press within a quarter of a second, the same handler runs from here.
///
/// **Without any focus the press must not reach the system**: it finds no handler there and leaves the whole app. Then this takes the press itself and runs the handler at once.
///
/// In the normal case the handler answers within milliseconds, `handled` is newer than the press, and this does nothing.
@MainActor
enum BackWatch {
    nonisolated(unsafe) private static var installed = false
    nonisolated(unsafe) private static var handler: (@MainActor () -> Void)?
    nonisolated(unsafe) private static var handledAt: CFTimeInterval = 0

    private static var claim = PlayerClaim()

    static func arm(_ player: UUID, _ handler: @escaping @MainActor () -> Void) {
        claim.take(player)
        self.handler = handler
        guard !installed else { return }
        installed = true
        guard let original = class_getInstanceMethod(UIApplication.self, #selector(UIApplication.sendEvent(_:))),
              let replacement = class_getInstanceMethod(UIApplication.self, #selector(UIApplication.backWatchSendEvent(_:)))
        else { return }
        method_exchangeImplementations(original, replacement)
    }

    /// Only the player that is still armed: one that leaves late must not take Back from the next (F-614).
    static func disarm(_ player: UUID) {
        if claim.giveBack(player) { handler = nil }
    }

    /// The player's own handler calls this first.
    static func answered() { handledAt = CACurrentMediaTime() }

    /// Whether this press is ours alone: a player is up and nothing in the window has focus.
    fileprivate static func takes() -> Bool {
        guard handler != nil else { return false }
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard let window = windows.first(where: \.isKeyWindow) else { return false }
        return UIFocusSystem.focusSystem(for: window)?.focusedItem == nil
    }

    /// The press the system does not get, until it is released.
    nonisolated(unsafe) fileprivate static var holding = false

    fileprivate static func pressedWithoutFocus() {
        AppLog.writeOut("[Zurück] Taste ohne Fokus → Player antwortet selbst")
        answered()
        handler?()
    }

    fileprivate static func pressed() {
        guard handler != nil else { return }
        let at = CACurrentMediaTime()
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(250))
            guard let handler, handledAt < at else { return }
            AppLog.writeOut("[Zurück] Taste kam an, Handler blieb stumm → nachgeholt")
            handledAt = CACurrentMediaTime()
            handler()
        }
    }
}

extension UIApplication {
    /// After the exchange this name holds the original implementation.
    @objc fileprivate func backWatchSendEvent(_ event: UIEvent) {
        if let presses = event as? UIPressesEvent {
            let menu = presses.allPresses.filter { $0.type == .menu }
            if menu.contains(where: { $0.phase == .began }) {
                BackWatch.holding = MainActor.assumeIsolated { BackWatch.takes() }
                if BackWatch.holding {
                    MainActor.assumeIsolated { BackWatch.pressedWithoutFocus() }
                    return
                }
                MainActor.assumeIsolated { BackWatch.pressed() }
            } else if BackWatch.holding, !menu.isEmpty {
                if menu.allSatisfy({ $0.phase == .ended || $0.phase == .cancelled }) { BackWatch.holding = false }
                return
            }
        }
        backWatchSendEvent(event)
    }
}
