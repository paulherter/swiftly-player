import Foundation
import SwiftUI
#if os(iOS)
import UIKit
#endif

/// **When Start's rows may change.** Right after the player closes, the reload brings a new order (just watched to the
/// front, finished gone). If it lands while a finger is down or while the player's frame is still sliding away, a tile
/// moves under the finger and the tap plays the wrong title. The library and collection grids have the same problem (a
/// finished film reorders the "started" filter), so they share this gate with a key of their own. So the apply waits for both: no dismissal running and no
/// touch down; then it runs without animation (a swap nobody asked for is not a motion). Only the newest waiting apply
/// per key is kept (a grid's apply never replaces Start's). The fetch itself is not held, only the moment the rows change.
@MainActor
final class StartApplyGate {
    static let shared = StartApplyGate()

    private(set) var dismissing = false
    private(set) var touching = false
    private var pending: [(key: String, work: () -> Void)] = []

    /// Runs `work` now (with its own motion) when nothing is moving or touched, else at the first free moment (no motion).
    func run(key: String = "start", _ work: @escaping () -> Void) {
        #if os(iOS)
        TouchWatch.ensureInstalled()
        #endif
        if dismissing || touching {
            pending.removeAll { $0.key == key }
            pending.append((key, work))
            log("hold dismissing=\(dismissing) touch=\(touching)")
        } else {
            log("apply now touch=false")
            work()
        }
    }

    func setDismissing(_ on: Bool) { dismissing = on; flushIfFree() }
    func setTouching(_ on: Bool) { touching = on; log(on ? "touch down" : "touch up"); flushIfFree() }

    private func flushIfFree() {
        guard !dismissing, !touching, !pending.isEmpty else { return }
        let due = pending
        pending = []
        var t = Transaction(); t.disablesAnimations = true
        log("apply late touch=false")
        withTransaction(t) { for entry in due { entry.work() } }
    }

    /// Test log (only with SWIFTLY_START_APPLY_LOG=<file>), on the same clock as the UI test's notes.
    private static let logPath: String? = {
        #if DEBUG
        ProcessInfo.processInfo.environment["SWIFTLY_START_APPLY_LOG"]
        #else
        nil
        #endif
    }()

    private func log(_ text: String) {
        guard let path = Self.logPath else { return }
        let data = Data("\(ProcessInfo.processInfo.systemUptime) \(text)\n".utf8)
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() }
        else { try? data.write(to: URL(fileURLWithPath: path)) }
    }
}

#if os(iOS)
/// Knows whether any finger is down, without taking part: a recognizer on the window that never recognizes, never
/// cancels or delays a touch, and only counts begin and end.
@MainActor
enum TouchWatch {
    private final class Observer: UIGestureRecognizer, UIGestureRecognizerDelegate {
        private var down = Set<UITouch>()
        init() {
            super.init(target: nil, action: nil)
            cancelsTouchesInView = false; delaysTouchesBegan = false; delaysTouchesEnded = false
            delegate = self
        }
        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
            let was = down.isEmpty
            down.formUnion(touches)
            if was { MainActor.assumeIsolated { StartApplyGate.shared.setTouching(true) } }
        }
        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { lift(touches) }
        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { lift(touches) }
        private func lift(_ touches: Set<UITouch>) {
            down.subtract(touches)
            if down.isEmpty { MainActor.assumeIsolated { StartApplyGate.shared.setTouching(false) } }
        }
        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
    }

    /// Puts the observer on every window of the app that has none yet; cheap to call again.
    static func ensureInstalled() {
        // Off since 09.12.: no recognizer of ours on the window ('s dead scroll after the home gesture had one stuck).
        // The gate then waits only for the player's close.
        return
        for scene in UIApplication.shared.connectedScenes {
            guard let windows = (scene as? UIWindowScene)?.windows else { continue }
            for w in windows where !(w.gestureRecognizers ?? []).contains(where: { $0 is Observer }) {
                w.addGestureRecognizer(Observer())
            }
        }
    }
}
#endif
