#if DEBUG
import UIKit
import SwiftUI

/// Proof tool (no UI automation): `-SwiftlyLiveGridScroll` swings the guide's scroll view back and forth for 12 s at 60 Hz
/// (it sets the real UIScrollView's contentOffset like a finger) and prints, once per second, how often the grid's views were rebuilt.
@MainActor
enum LiveGridProbe {
    nonisolated(unsafe) static var bodies = 0
    nonisolated(unsafe) static var cells = 0
    private static var link: CADisplayLink?
    private static var target: ObjectIdentifier?
    private static var started: CFTimeInterval = 0
    private static var lastReport: CFTimeInterval = 0
    private static var scroller: UIScrollView?
    private static var base = CGPoint.zero
    private static var helper = Helper()

    static func startIfAsked() {
        guard ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveGridScroll"), link == nil else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(6))
            guard let found = findScroller() else { print("[LiveGrid] no scroll view"); return }
            scroller = found; base = found.contentOffset
            bodies = 0; cells = 0
            started = CACurrentMediaTime(); lastReport = started
            let l = CADisplayLink(target: helper, selector: #selector(Helper.tick)); l.add(to: .main, forMode: .common); link = l
        }
    }

    private static func findScroller() -> UIScrollView? {
        var best: UIScrollView?
        func walk(_ v: UIView) {
            if let s = v as? UIScrollView, s.contentSize.width > 3000, s.contentSize.width > (best?.contentSize.width ?? 0) { best = s }
            v.subviews.forEach(walk)
        }
        for scene in UIApplication.shared.connectedScenes { (scene as? UIWindowScene)?.windows.forEach(walk) }
        return best
    }

    final class Helper: NSObject {
        @objc @MainActor func tick() { LiveGridProbe.step() }
    }

    fileprivate static func step() {
        guard let s = scroller else { return }
        let t = CACurrentMediaTime() - started
        let x = base.x + 700 * (1 - cos(t * 2.0)) / 2 * 2
        let maxY = max(0, s.contentSize.height - s.bounds.height + s.adjustedContentInset.bottom)
        let y = base.y + min(maxY - base.y, 400) * (1 - cos(t * 1.1)) / 2
        s.contentOffset = CGPoint(x: x, y: y)
        if CACurrentMediaTime() - lastReport >= 1 {
            lastReport = CACurrentMediaTime()
            print("[LiveGrid] t=\(Int(t)) bodies=\(bodies) cellBodies=\(cells) offset=\(Int(x)),\(Int(y))")
            bodies = 0; cells = 0
        }
        if t > 12 { link?.invalidate(); link = nil; print("[LiveGrid] done") }
    }
}
#endif
