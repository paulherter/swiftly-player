#if DEBUG
import SwiftUI
import UIKit
import QuartzCore

/// **Scripted list scroll with a late-frame count, DEBUG only.** Launch argument `-ListScroll <result file>` (with
/// `-ListScrollPage start|album|songs` as a note in the result line; the page itself is opened by the usual proof
/// arguments: nothing, `-MusicProofAlbum 1`, `-MusicProofTab library -MusicProofCapsule songs`). It finds the vertical
/// scroll view under the middle of the screen, then moves its `contentOffset` on every display-link tick at a fixed
/// speed (down, up, down, up ...) for `-ListScrollSeconds` (default 12). SwiftUI sees the same geometry changes as for a
/// finger scroll. At the end one line goes to the result file and the app exits:
///
///     scroll page=songs ticks=.. refresh=..ms hitches=N (>1.5x) worst=..ms passes p50=.. p95=.. max=.. moved=..pt
///     counters frames=.. state-writes=.. (per frame ..)
///
/// `hitches` counts display-link gaps of more than 1.5 refresh intervals (the idea of `FrameMeter` in `SheetProbe.swift`),
/// `passes` the duration of the main run-loop passes in which the scroll moved. The counters are bumped by the code under
/// test (`ListProbe`), so a before/after run compares the same line.
enum ListProbe {
    // Touched on the main thread only.
    nonisolated(unsafe) static var stateWrites = 0
    /// One `@State` write caused by a geometry change inside a list row or tile.
    static func stateWrite() { stateWrites += 1 }
}

enum ListScroll {
    private final class Ticker: NSObject {
        var link: CADisplayLink!
        let handler: (CADisplayLink) -> Void
        init(_ handler: @escaping (CADisplayLink) -> Void) {
            self.handler = handler
            super.init()
            link = CADisplayLink(target: self, selector: #selector(fire(_:)))
        }
        @objc func fire(_ link: CADisplayLink) { handler(link) }
    }

    @MainActor private static var ticker: Ticker?
    @MainActor private static var observer: CFRunLoopObserver?

    /// The scroll view with the longest content among those under a point in the middle of the screen.
    @MainActor private static func target() -> UIScrollView? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let window = scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? scenes.first?.windows.first else { return nil }
        let point = CGPoint(x: window.bounds.midX, y: window.bounds.height * 0.45)
        var view = window.hitTest(point, with: nil)
        var best: UIScrollView?
        while let current = view {
            if let scroll = current as? UIScrollView, scroll.contentSize.height > scroll.bounds.height + 1,
               scroll.contentSize.height > (best?.contentSize.height ?? 0) { best = scroll }
            view = current.superview
        }
        return best
    }

    @MainActor static func runIfRequested() async {
        let defaults = UserDefaults.standard
        guard let out = defaults.string(forKey: "ListScroll") else { return }
        let page = defaults.string(forKey: "ListScrollPage") ?? "start"
        let seconds = defaults.object(forKey: "ListScrollSeconds") == nil ? 12.0 : defaults.double(forKey: "ListScrollSeconds")
        let speed = defaults.object(forKey: "ListScrollSpeed") == nil ? 1500.0 : defaults.double(forKey: "ListScrollSpeed")   // pt/s

        // Wait until the page has loaded: a long enough content that stays the same size for 3 s.
        var scroll: UIScrollView?
        var lastHeight: CGFloat = 0
        var steady = 0
        for _ in 0 ..< 240 {
            try? await Task.sleep(for: .milliseconds(500))
            if let found = target(), found.contentSize.height > found.bounds.height + 600 {
                steady = abs(found.contentSize.height - lastHeight) < 1 ? steady + 1 : 0
                lastHeight = found.contentSize.height
                scroll = found
                if steady >= 6 { break }
            }
        }
        guard let scroll else {
            try? "scroll page=\(page) FAILED no scroll view with content found\n".write(toFile: out, atomically: true, encoding: .utf8)
            exit(2)
        }

        var gaps: [Double] = []
        var expected = 0.0
        var passes: [Double] = []
        var lastTick = 0.0
        var lastStamp = 0.0
        var direction = 1.0
        var moved = 0.0
        var started = 0.0
        var movedThisPass = false
        var passStart = 0.0
        var movingTicks = 0
        let writes0 = ListProbe.stateWrites

        observer = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity([.afterWaiting, .beforeWaiting]).rawValue, true, 0) { _, activity in
            if activity == .afterWaiting {
                passStart = CACurrentMediaTime()
            } else if movedThisPass, passStart > 0 {
                movedThisPass = false
                passes.append((CACurrentMediaTime() - passStart) * 1000)
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)

        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            let ticker = Ticker { link in
                let now = link.timestamp
                if started == 0 { started = now; lastStamp = now; lastTick = now; return }
                let interval = link.targetTimestamp - link.timestamp
                expected = max(expected, interval)
                if now - lastTick < 0.5 { gaps.append((now - lastTick) * 1000) }
                lastTick = now
                let dt = now - lastStamp
                lastStamp = now
                let minY = -scroll.adjustedContentInset.top
                let maxY = scroll.contentSize.height - scroll.bounds.height + scroll.adjustedContentInset.bottom
                var y = scroll.contentOffset.y + direction * speed * dt
                if y >= maxY { y = maxY; direction = -1 } else if y <= minY { y = minY; direction = 1 }
                if abs(y - scroll.contentOffset.y) > 0.01 {
                    moved += abs(y - scroll.contentOffset.y)
                    movedThisPass = true
                    movingTicks += 1
                    scroll.contentOffset = CGPoint(x: scroll.contentOffset.x, y: y)
                }
                if now - started >= seconds { done.resume() }
            }
            ticker.link.add(to: .main, forMode: .common)
            Self.ticker = ticker
        }
        ticker?.link.invalidate()
        ticker = nil

        let frame = max(expected * 1000, 1)
        let sortedPasses = passes.sorted()
        func q(_ f: Double) -> Double { sortedPasses.isEmpty ? 0 : sortedPasses[min(Int(Double(sortedPasses.count - 1) * f), sortedPasses.count - 1)] }
        let frames = Double(max(movingTicks, 1))
        let writes = ListProbe.stateWrites - writes0
        let line = String(format: "scroll page=%@ ticks=%d refresh=%.2fms hitches=%d (>1.5x) worst=%.2fms passes n=%d p50=%.2f p95=%.2f max=%.2f moved=%.0fpt speed=%.0f\n",
                          page, gaps.count, frame, gaps.filter { $0 > frame * 1.5 }.count, gaps.max() ?? 0,
                          passes.count, q(0.5), q(0.95), sortedPasses.last ?? 0, moved, speed)
            + String(format: "counters moving-frames=%d state-writes=%d (per frame %.2f)\n",
                     movingTicks, writes, Double(writes) / frames)
        try? line.write(toFile: out, atomically: true, encoding: .utf8)
        print(line)
        exit(0)
    }
}

/// **Pixel comparison of the shadow, DEBUG only** (`-SoftShadowCheck <result file>`): renders a rounded rectangle with the plain
/// `.shadow(color: .black.opacity(0.4), radius: 16, y: 12)` and with `.softShadow(corner:)` on the same dark ground, for the sizes
/// and corners of the call sites, and writes the largest and the mean per-channel difference (0...255) and how many pixels differ
/// by more than 3.
enum SoftShadowCheck {
    @MainActor static func runIfRequested() async {
        guard let out = UserDefaults.standard.string(forKey: "SoftShadowCheck") else { return }
        var lines: [String] = []
        let cases: [(w: CGFloat, h: CGFloat, corner: CGFloat)] = [
            (64, 64, Theme.cornerSmall), (88, 88, Theme.cornerSmall), (300, 300, Theme.cornerTile), (252, 204, 16), (170, 96, 16)
        ]
        func pixels(_ view: some View) -> (UIImage, [UInt8], Int, Int)? {
            let renderer = ImageRenderer(content: view)
            renderer.scale = 3
            guard let image = renderer.uiImage, let cg = image.cgImage else { return nil }
            let w = cg.width, h = cg.height
            var data = [UInt8](repeating: 0, count: w * h * 4)
            guard let ctx = CGContext(data: &data, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
            ctx.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
            return (image, data, w, h)
        }
        for (index, c) in cases.enumerated() {
            let shape = RoundedRectangle(cornerRadius: c.corner, style: .continuous).fill(Color(white: 0.6)).frame(width: c.w, height: c.h)
            let plain = shape.shadow(color: .black.opacity(0.4), radius: 16, y: 12).padding(70).background(Color(white: 0.12))   // token-lint: allow the plain shadow is the reference of the check
            let soft = shape.softShadow(corner: c.corner).padding(70).background(Color(white: 0.12))
            guard let a = pixels(plain), let b = pixels(soft), a.2 == b.2, a.3 == b.3 else { lines.append("case \(index) render failed"); continue }
            var maxDiff = 0, sum = 0, over = 0
            for i in 0 ..< a.1.count where i % 4 != 3 {
                let d = abs(Int(a.1[i]) - Int(b.1[i]))
                maxDiff = max(maxDiff, d); sum += d
                if d > 3 { over += 1 }
            }
            lines.append(String(format: "shadow %.0fx%.0f corner=%.0f max=%d mean=%.4f over3=%d of %d", c.w, c.h, c.corner, maxDiff,
                                Double(sum) / Double(a.1.count / 4 * 3), over, a.1.count / 4 * 3))
            if let png = a.0.pngData() { try? png.write(to: URL(fileURLWithPath: out + ".\(index).plain.png")) }
            if let png = b.0.pngData() { try? png.write(to: URL(fileURLWithPath: out + ".\(index).soft.png")) }
        }
        try? (lines.joined(separator: "\n") + "\n").write(toFile: out, atomically: true, encoding: .utf8)
        exit(0)
    }
}
#endif
