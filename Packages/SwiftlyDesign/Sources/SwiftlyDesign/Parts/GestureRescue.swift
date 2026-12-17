#if os(iOS)
import UIKit

/// **No recognizer may stay half-way after the app was away.** On a device: the app went to the
/// background by the home gesture in the middle of a touch; back at 14:35:17 every drag was dead (taps still worked):
/// no scroll view's pan and not the edge swipe were even offered the touch. When the app becomes active again with no
/// finger down, any recognizer in the window still in began / changed (or ended without a reset) is switched off and on,
/// which makes UIKit cancel and reset it. Every rescue is logged with class, view and state, so the log names the culprit.
@MainActor
public enum SwiftlyGestureRescue {
    /// Lines for the app's log (any build may pass one; the rescue itself runs regardless).
    public static var log: ((String) -> Void)?
    /// Test lever (SWIFTLY_NO_GESTURE_RESCUE): only log, reset nothing, to show the proof fails without the rescue.
    private static let off = ProcessInfo.processInfo.environment["SWIFTLY_NO_GESTURE_RESCUE"] != nil

    /// Call when a scene becomes active.
    public static func rescue(reason: String) {
        var stuck: [String] = []
        for scene in UIApplication.shared.connectedScenes {
            guard let windows = (scene as? UIWindowScene)?.windows else { continue }
            for window in windows {
                for g in allRecognizers(in: window) where g.isEnabled && [.began, .changed, .ended].contains(g.state) {
                    // Never UIKit's own (_UISystemGestureGate & co.): switching the system gate off and on left it in
                    // "recognized" and killed every drag in the app (On a device: , also the profile page).
                    if NSStringFromClass(type(of: g)).hasPrefix("_") {
                        stuck.append(describe(g) + " (UIKit, nicht angefasst)")
                        continue
                    }
                    stuck.append(describe(g))
                    if Self.off { continue }
                    g.isEnabled = false
                    g.isEnabled = true
                }
            }
        }
        log?("[Gesten] \(reason): " + (stuck.isEmpty ? "nichts hing" : "zurückgesetzt \(stuck.count): " + stuck.joined(separator: " | ")))
    }

    /// Every recognizer in the window not resting (state other than possible / failed), for the log of a dead drag.
    public static func busy(in window: UIWindow) -> String {
        let all = allRecognizers(in: window)
        let busy = all.filter { $0.state != .possible && $0.state != .failed }
        let off = all.filter { !$0.isEnabled }.count
        return "erkenner=\(all.count) aus=\(off) beschäftigt=\(busy.count)" + (busy.isEmpty ? "" : ": " + busy.prefix(12).map(describe).joined(separator: " | "))
    }

    static func allRecognizers(in window: UIWindow) -> [UIGestureRecognizer] {
        var out: [UIGestureRecognizer] = []
        var stack: [UIView] = [window]
        while let v = stack.popLast() {
            out.append(contentsOf: v.gestureRecognizers ?? [])
            stack.append(contentsOf: v.subviews)
        }
        return out
    }

    static func describe(_ g: UIGestureRecognizer) -> String {
        let n = String(describing: type(of: g)).replacingOccurrences(of: "GestureRecognizer", with: "")
        let v = g.view.map { String(NSStringFromClass(type(of: $0)).split(separator: ".").last ?? "").prefix(28) } ?? "nil"
        let d = g.delegate.map { String(String(describing: type(of: $0)).prefix(28)) } ?? "-"
        let s: String
        switch g.state {
        case .possible: s = "möglich"
        case .began: s = "begann"
        case .changed: s = "läuft"
        case .ended: s = "erkannt"
        case .cancelled: s = "abgebr"
        case .failed: s = "abgelehnt"
        @unknown default: s = "?"
        }
        return "\(n.prefix(30))@\(v):\(s) del=\(d)" + (g.isEnabled ? "" : "(aus)")
    }
}
#endif
