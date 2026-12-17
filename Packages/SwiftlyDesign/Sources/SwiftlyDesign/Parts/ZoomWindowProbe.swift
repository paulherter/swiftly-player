import SwiftUI

#if os(iOS)
/// Test probe (SWIFTLY_ZOOM_WINDOW_LOG=<file>): five times a second, what sits directly in the app window next to the app's own
/// root (which view classes, how many are NOT among those present at the first tick, whether a zoom morph is still in the window),
/// and which view a touch in the middle of the screen would reach. A view left over from a transition (a shield, an overlay,
/// a morph) shows up here as `extra>0`. Read by the test, never by the app; without the variable nothing runs.
@MainActor
enum ZoomWindowProbe {
    private static var started = false
    private static var baseline: [String: Int]?
    private static var timer: Timer?

    static func startIfRequested() {
        guard !started, let path = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_WINDOW_LOG"] else { return }
        started = true
        timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { _ in
            MainActor.assumeIsolated { tick(path) }
        }
    }

    /// The view sits in a controller whose ancestor directly under a navigation controller is no longer in that stack.
    private static func isStale(_ view: UIView?) -> Bool {
        var r: UIResponder? = view
        while let x = r, !(x is UIViewController) { r = x.next }
        var c = r as? UIViewController
        while let vc = c, let p = vc.parent {
            if let nav = p as? UINavigationController { return !nav.viewControllers.contains(vc) }
            c = p
        }
        // An orphan: the topmost controller found is neither the window's root nor presented by anyone.
        if let top = c, top !== view?.window?.rootViewController, top.presentingViewController == nil { return true }
        return false
    }

    private static func tick(_ path: String) {
        guard let window = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene })
            .flatMap(\.windows).first(where: { $0.isKeyWindow }) else { return }
        var now: [String: Int] = [:]
        for v in window.subviews { now[NSStringFromClass(type(of: v)), default: 0] += 1 }
        if baseline == nil { baseline = now }
        var extra: [String] = []
        for (k, n) in now { let d = n - (baseline?[k] ?? 0); if d > 0 { extra.append("\(k)x\(d)") } }
        let morph = now.keys.contains { $0.contains("MorphAnimationContainerView") }
        let mid = window.hitTest(CGPoint(x: window.bounds.midX, y: window.bounds.midY), with: nil)
        // Touches that would land in a page no longer in its navigation stack (a closed page left in the hierarchy): 15 points.
        var stale = 0
        for fx in [0.2, 0.5, 0.8] { for fy in [0.25, 0.4, 0.55, 0.7, 0.85] {
            if isStale(window.hitTest(CGPoint(x: window.bounds.width * fx, y: window.bounds.height * fy), with: nil)) { stale += 1 }
        } }
        let line = "\(Date().timeIntervalSince1970) total=\(window.subviews.count) extra=\(extra.sorted().count) morph=\(morph ? 1 : 0) stale=\(stale) names=\(extra.sorted().joined(separator: ",")) hitMid=\(mid.map { NSStringFromClass(type(of: $0)) } ?? "nil")\n"
        let data = Data(line.utf8)
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() } else { try? data.write(to: URL(fileURLWithPath: path)) }
    }
}
#endif
