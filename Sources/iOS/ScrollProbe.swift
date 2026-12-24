#if DEBUG
import UIKit

/// Proof hook for page-frame shots (no UI automation in this project): scrolls the page in front on the UIKit layer, so
/// one hook scrolls every page without a per-page hook.
/// - `-SwiftlyTestScrollBy 300` scrolls once, `-SwiftlyTestScrollAfterMs` (default 9000) after launch.
/// - `xcrun simctl spawn <udid> notifyutil -p de.swiftly.debug.scroll.300` (or `.700`) scrolls now: a run that walks the
///   tabs (`de.swiftly.debug.tab.<n>`) scrolls each page when it stands.
///
/// **The page in front**: the tallest vertical scroll view of the topmost presented page, never one under a hidden or
/// fully transparent ancestor. The tabs stay alive behind each other at opacity 0 and a sheet's page lies over another
/// page; the old pick (the first tallest scroll view of any window) scrolled a hidden tab or the page under the sheet.
enum ScrollProbe {
    static func apply() {
        listen()
        let args = ProcessInfo.processInfo.arguments
        guard let at = args.firstIndex(of: "-SwiftlyTestScrollBy"), args.indices.contains(at + 1),
              let by = Double(args[at + 1]) else { return }
        let after = args.firstIndex(of: "-SwiftlyTestScrollAfterMs").flatMap { args.indices.contains($0 + 1) ? Int(args[$0 + 1]) : nil } ?? 9000
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(after))
            scroll(by: by)
        }
    }

    private static func listen() {
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        for by in [300, 700] {
            CFNotificationCenterAddObserver(center, nil, { _, _, name, _, _ in
                guard let raw = (name?.rawValue as String?)?.split(separator: ".").last, let by = Double(raw) else { return }
                Task { @MainActor in ScrollProbe.scroll(by: by) }
            }, "de.swiftly.debug.scroll.\(by)" as CFString, nil, .deliverImmediately)
        }
    }

    @MainActor private static func scroll(by: Double) {
        guard let s = frontScroller() else { return }
        let top = -s.adjustedContentInset.top
        let maxY = max(top, s.contentSize.height - s.bounds.height + s.adjustedContentInset.bottom)
        // **A page too short to scroll that far is lifted past its end** (as a finger pulling it up holds it), so its
        // content still runs under the header and the veil there can be judged: on the iPad the profile, the settings
        // and a series of the test library all fit on the screen. (An extra bottom inset does not work: SwiftUI's
        // scroll view sets its insets itself.)
        let lift = max(top + by - maxY, 0)
        s.setContentOffset(CGPoint(x: s.contentOffset.x, y: top + by), animated: false)
        NSLog("ScrollProbe: scrolled \(type(of: s)) \(Int(s.bounds.width))x\(Int(s.bounds.height)) to \(s.contentOffset.y) of \(maxY), lifted \(Int(lift))")
    }

    @MainActor static func frontScroller() -> UIScrollView? {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard let window = windows.first(where: \.isKeyWindow) ?? windows.first, var front = window.rootViewController else {
            NSLog("ScrollProbe: no window"); return nil
        }
        while let above = front.presentedViewController, !above.isBeingDismissed { front = above }
        // The largest page, whether it scrolls or not: a page shorter than the window (most are on the iPad and the Mac) is
        // lifted below. Not "the largest that scrolls": on the Mac the sidebar's list scrolls while a series page does
        // not, and the walk scrolled the sidebar (11.12.). Of two equally large ones the scrolling one.
        var best: UIScrollView?, bestScrolls = false
        func area(_ s: UIScrollView) -> CGFloat { s.bounds.width * s.bounds.height }
        // Only a page the eye sees: a page that lies under another one (the Mac's profile lies over the tab page, in the
        // same view tree) is larger and would be scrolled instead of the one in front. Asked at three points down its
        // middle, since a header or a bar may take the touch at one of them.
        func onTop(_ s: UIScrollView) -> Bool {
            [0.35, 0.5, 0.65].contains { share in
                let p = s.convert(CGPoint(x: s.bounds.midX, y: s.bounds.minY + s.bounds.height * share), to: window)
                return window.hitTest(p, with: nil)?.isDescendant(of: s) ?? false
            }
        }
        func walk(_ view: UIView) {
            guard !view.isHidden, view.alpha > 0.01 else { return }
            if let s = view as? UIScrollView, s.bounds.height > 300, s.bounds.width > 200, onTop(s) {
                let room = s.bounds.height - s.adjustedContentInset.top - s.adjustedContentInset.bottom
                let scrolls = s.contentSize.height > room + 1
                // A row that scrolls sideways is no page.
                if scrolls || s.contentSize.width <= s.bounds.width + 1 {
                    let a = area(s), b = best.map(area) ?? 0
                    if a > b || (a == b && (scrolls || !bestScrolls)) { best = s; bestScrolls = scrolls }
                }
            }
            view.subviews.forEach(walk)
        }
        walk(front.view)
        guard let s = best else { NSLog("ScrollProbe: no scroll view in front"); return nil }
        return s
    }
}

/// **Scroll meter** (`-SwiftlyScrollMeter <after ms>`, developer builds): after the delay the page in front is driven
/// down and up at a steady 1200 pt/s for 6 s by a `CADisplayLink` (about what a trackpad flick covers), and every frame is
/// measured: late frames (longer than 1.5 nominal), the hitch time ratio (ms of lateness per s, as Instruments counts it)
/// and the longest frame. The summary goes to `SWIFTLY_SHOT_DIR/scrollmeter.txt` and to the log. Compare with
/// `-SwiftlyRealBlur` off/on, or other launch arguments, to find which layer costs the frames.
@MainActor
final class ScrollMeter: NSObject {
    static let shared = ScrollMeter()
    private var link: CADisplayLink?
    private weak var scroller: UIScrollView?
    private var start: CFTimeInterval = 0, last: CFTimeInterval = 0
    private var origin: CGFloat = 0, range: CGFloat = 0
    private var sideways = false
    private var cpuStart = 0.0
    /// Process CPU seconds (user + system): unlike the hitch ratio it does not grow when other jobs load the Mac.
    private static func cpuSeconds() -> Double {
        var u = rusage(); getrusage(RUSAGE_SELF, &u)
        return Double(u.ru_utime.tv_sec) + Double(u.ru_utime.tv_usec) / 1e6 + Double(u.ru_stime.tv_sec) + Double(u.ru_stime.tv_usec) / 1e6
    }
    private var frames = 0, late = 0
    private var lateness = 0.0, longest = 0.0, nominal = 1.0 / 60
    private var worst: [(ms: Double, at: Double)] = []

    static func apply() {
        let args = ProcessInfo.processInfo.arguments
        guard let at = args.firstIndex(of: "-SwiftlyScrollMeter"), args.indices.contains(at + 1),
              let after = Int(args[at + 1]) else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(after))
            shared.begin()
        }
    }

    private func begin() {
        guard let s = ScrollProbe.frontScroller() else { return }
        scroller = s
        // `-SwiftlyScrollMeterAxis x` drives the sideways direction (the Live TV guide's time axis) instead of down/up.
        sideways = ProcessInfo.processInfo.arguments.contains("-SwiftlyScrollMeterAxis") && ProcessInfo.processInfo.arguments.last(where: { $0 == "x" }) != nil
        if sideways {
            origin = -s.adjustedContentInset.left
            range = max(0, min(s.contentSize.width - s.bounds.width + s.adjustedContentInset.right - origin, 3000))
        } else {
            origin = -s.adjustedContentInset.top
            range = max(0, min(s.contentSize.height - s.bounds.height + s.adjustedContentInset.bottom - origin, 3000))
        }
        guard range > 50 else { NSLog("ScrollMeter: page does not scroll (range \(range))"); return }
        frames = 0; late = 0; lateness = 0; longest = 0; worst = []
        start = CACurrentMediaTime(); last = 0; cpuStart = Self.cpuSeconds()
        let l = CADisplayLink(target: self, selector: #selector(tick(_:)))
        l.add(to: .main, forMode: .common)
        link = l
    }

    @objc private func tick(_ l: CADisplayLink) {
        let now = l.timestamp
        nominal = l.targetTimestamp - l.timestamp
        if last > 0 {
            let dt = now - last
            frames += 1
            longest = max(longest, dt)
            if dt > nominal * 1.5 { late += 1; lateness += dt - nominal; worst.append((dt * 1000, now - start)) }
        }
        last = now
        let t = now - start
        guard let s = scroller, t < 6 else { finish(); return }
        // Triangle wave: down for 3 s, up for 3 s, 1200 pt/s but never past the page.
        let travel = min(1200 * (t < 3 ? t : 6 - t), Double(range))
        s.setContentOffset(sideways ? CGPoint(x: origin + travel, y: s.contentOffset.y) : CGPoint(x: s.contentOffset.x, y: origin + travel), animated: false)
    }

    private func finish() {
        link?.invalidate(); link = nil
        let ms = nominal * 1000
        let line = String(format: "ScrollMeter: %d frames, nominal %.1f ms, late %d, hitch %.1f ms/s, cpu %.0f ms/s, longest %.1f ms, worst %@, range %.0f, %@",
                          frames, ms, late, lateness * 1000 / 6, (Self.cpuSeconds() - cpuStart) * 1000 / 6, longest * 1000,
                          worst.sorted { $0.ms > $1.ms }.prefix(8).map { String(format: "%.0f@%.1fs", $0.ms, $0.at) }.joined(separator: ","),
                          Double(range), scroller.map { "\(type(of: $0))" } ?? "-")
        NSLog("%@", line)
        if let dir = ProcessInfo.processInfo.environment["SWIFTLY_SHOT_DIR"] {
            try? (line + "\n").write(toFile: dir + "/scrollmeter.txt", atomically: true, encoding: .utf8)
        }
    }
}
#endif
