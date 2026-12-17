#if os(iOS)
import UIKit
import ObjectiveC

/// **Device proof for ghost taps (test builds only).** "Ghost taps immernoch da wieso?" - the fixes came from
/// reading the code and the simulator never showed the tap. With `sink` set (the app does it only in DEBUG / DEVLOG builds)
/// every touch that begins or ends in the window is written as one line: milliseconds since the last zoom close began and
/// since its page left the window, the view UIKit gave the touch, and whether that view belongs to the closing page, to the
/// shield or to the morph. The close itself writes its steps. Together with the `[Tipp] Aktion …` lines of the detail
/// buttons the log names which view took a ghost tap and how long after the close.
@MainActor
public enum SwiftlyTouchTrace {
    /// Where lines go (the app's file log). Setting it installs the window hook once.
    public static var sink: ((String) -> Void)? {
        didSet { if sink != nil { install() } }
    }

    private static var installed = false
    private static weak var closingPage: UIView?
    private static var closeBegan: CFTimeInterval?
    private static var pageLeft: CFTimeInterval?
    private static var touchStart: [ObjectIdentifier: CFTimeInterval] = [:]
    /// Touches whose first real move was already written (one "zieht" line per touch).
    private static var touchOrigin: [ObjectIdentifier: CGPoint] = [:]
    private static var moveSeen: Set<ObjectIdentifier> = []

    /// The zoom page's state right now (öffnet, offen, schließt, fliegt, weg), written with every button press.
    public static var pageState = "-"
    public static func note(_ line: String) { sink?("[Tipp] " + line) }

    /// A zoom page starts closing (first frame of the pop, also under the finger).
    static func closeStarted(_ page: UIView, how: String) {
        guard sink != nil else { return }
        closingPage = page
        pageState = "schließt"
        closeBegan = CACurrentMediaTime()
        pageLeft = nil
        note("Schließen beginnt (\(how)) Seite=\(type(of: page)) touch=\(page.isUserInteractionEnabled ? 1 : 0)")
    }

    static func closeStep(_ what: String) {
        guard sink != nil, let start = closeBegan else { return }
        note(String(format: "Schließen +%.0f ms: %@", (CACurrentMediaTime() - start) * 1000, what))
    }

    static func pageLeftWindow() {
        guard sink != nil, closeBegan != nil, pageLeft == nil else { return }
        pageLeft = CACurrentMediaTime()
        pageState = "weg"
        closeStep("Seite aus dem Fenster")
    }

    private static func install() {
        guard !installed else { return }
        installed = true
        // The application, not the window: a window that takes no touches never gets the event, and that is a case to see.
        let cls: AnyClass = UIApplication.self
        guard let original = class_getInstanceMethod(cls, #selector(UIApplication.sendEvent(_:))),
              let traced = class_getInstanceMethod(cls, #selector(UIApplication.swiftlyTraceSendEvent(_:))) else {
            note("Hook fehlt"); return
        }
        method_exchangeImplementations(original, traced)
        note("Aufzeichnung an")
    }

    fileprivate static func see(_ event: UIEvent) {
        guard sink != nil, event.type == .touches, let touches = event.allTouches else { return }
        let now = CACurrentMediaTime()
        for touch in touches {
            guard let window = touch.window else { note("Berührung ohne Fenster"); continue }
            let id = ObjectIdentifier(touch)
            let p = touch.location(in: window)
            if touch.phase == .moved {
                // The first move past 10 pt: who holds the drag now, and can the list under the finger scroll.
                guard !moveSeen.contains(id), let s = touchStart[id], let o = touchOrigin[id],
                      abs(p.x - o.x) + abs(p.y - o.y) >= 10 else { continue }
                moveSeen.insert(id)
                var line = String(format: "zieht x=%.0f y=%.0f nach=%.0fms", p.x, p.y, (now - s) * 1000)
                if let start = closeBegan { line += String(format: " seitSchliessen=%.0fms", (now - start) * 1000) }
                line += " gesten=" + gestures(touch)
                let list = scrollState(touch.view)
                line += " liste=" + list
                // A dead drag: a scroll view under the finger, but its pan was not even offered the touch.
                if list.hasPrefix("scroll="), !(touch.gestureRecognizers ?? []).contains(where: { $0 is UIPanGestureRecognizer && $0.view is UIScrollView }) {
                    line += " TOT " + SwiftlyGestureRescue.busy(in: window)
                }
                note(line)
                continue
            }
            guard touch.phase == .began || touch.phase == .ended || touch.phase == .cancelled else { continue }
            var line = touch.phase == .began ? "runter" : (touch.phase == .ended ? "hoch" : "abgebrochen")
            line += String(format: " x=%.0f y=%.0f", p.x, p.y)
            if touch.phase == .began { touchStart[id] = now; touchOrigin[id] = p } else if let s = touchStart.removeValue(forKey: id) {
                line += String(format: " dauer=%.0fms", (now - s) * 1000)
            }
            if let start = closeBegan { line += String(format: " seitSchliessen=%.0fms", (now - start) * 1000) }
            if !window.isUserInteractionEnabled { line += " FENSTER-AUS" }
            if let left = pageLeft { line += String(format: " seitSeiteWeg=%.0fms", (now - left) * 1000) }
            let view = touch.view
            line += " ziel=" + (view.map { describe($0) } ?? "nil")
            if let page = closingPage, let view {
                line += " alteSeite=\(view.isDescendant(of: page) ? 1 : 0) alteSeiteImFenster=\(page.window != nil ? 1 : 0)"
            }
            if touch.phase != .began {
                moveSeen.remove(id); touchOrigin.removeValue(forKey: id)
                line += " gesten=" + gestures(touch)
            } else {
                line += " liste=" + scrollState(touch.view)
            }
            if touch.phase == .began {
                // What the window holds above the app's own content right now.
                let extras = window.subviews.compactMap { v -> String? in
                    if v is ClosingShield { return "Schild" }
                    let n = NSStringFromClass(type(of: v))
                    return n.contains("Morph") ? "Morph" : nil
                }
                if !extras.isEmpty { line += " oben=" + extras.joined(separator: ",") }
            }
            note(line)
        }
    }

    /// Every recognizer the touch reached, with its view and state: who took a tap or a pan, who failed.
    private static func gestures(_ touch: UITouch) -> String {
        let all = touch.gestureRecognizers ?? []
        if all.isEmpty { return "-" }
        func st(_ g: UIGestureRecognizer) -> String {
            switch g.state {
            case .possible: return "möglich"
            case .began: return "begann"
            case .changed: return "läuft"
            case .ended: return "erkannt"
            case .cancelled: return "abgebr"
            case .failed: return "abgelehnt"
            @unknown default: return "?"
            }
        }
        return all.prefix(10).map { g in
            let n = String(describing: type(of: g)).replacingOccurrences(of: "GestureRecognizer", with: "")
            let v = g.view.map { String(NSStringFromClass(type(of: $0)).split(separator: ".").last ?? "").prefix(24) } ?? "nil"
            return "\(n.prefix(28))@\(v):\(st(g))" + (g.isEnabled ? "" : "(aus)")
        }.joined(separator: ",")
    }

    /// The nearest scroll view above the touched view: can it scroll, is it touchable, is it moving.
    private static func scrollState(_ view: UIView?) -> String {
        var v = view
        while let u = v {
            if let sv = u as? UIScrollView, sv.bounds.height > 100 {
                var enabled = true
                var x: UIView? = sv
                while let y = x { if !y.isUserInteractionEnabled { enabled = false; break }; x = y.superview }
                return "scroll=\(sv.isScrollEnabled ? 1 : 0) touch=\(enabled ? 1 : 0) pan=\(sv.panGestureRecognizer.isEnabled ? 1 : 0) bewegt=\(sv.isDragging || sv.isDecelerating ? 1 : 0)"
            }
            v = u.superview
        }
        return "keine"
    }

    /// The view and its first ancestors that say something (SwiftUI's hosting and gesture containers, the page's controller).
    private static func describe(_ view: UIView) -> String {
        var parts: [String] = []
        var v: UIView? = view
        var steps = 0
        while let u = v, steps < 12 {
            let n = NSStringFromClass(type(of: u))
            if steps == 0 || n.contains("Hosting") || n.contains("Morph") || n.contains("Shield") || n.contains("Navigation")
                || n.contains("Scroll") || n.contains("Tab") || n.contains("Transition") {
                let short = n.split(separator: ".").last.map(String.init) ?? n
                parts.append(String(short.prefix(40)) + (u.isUserInteractionEnabled ? "" : "(aus)"))
            }
            if let vc = u.next as? UIViewController { parts.append("VC:" + String(String(describing: type(of: vc)).prefix(40))) }
            v = u.superview
            steps += 1
        }
        return parts.prefix(6).joined(separator: ">")
    }
}

extension UIApplication {
    /// Swapped with `sendEvent(_:)` by `SwiftlyTouchTrace.install`: after the swap this name runs UIKit's own code.
    @objc fileprivate func swiftlyTraceSendEvent(_ event: UIEvent) {
        SwiftlyTouchTrace.see(event)
        swiftlyTraceSendEvent(event)
    }
}
#endif
