#if DEBUG
import SwiftUI
import UIKit
import QuartzCore

/// **Motion meter for the shared bottom sheet and the queue rows, DEBUG only.**
///
/// Launch argument `-BlattLog <file>` (with `-BlattHarness sheet|queue`, see `BlattHarness`). The shared code calls
/// `BlattHook` (body counters, per-frame values of the animated offsets); this object splits the run into episodes
/// (one touch and what follows it, until 0.8 s of quiet) and writes one line per episode:
///
///     episode=N dur=..s counts{name=n …} ticks=.. refresh=..ms hitches=.. (>1.5x) worst=..ms
///
/// and one line `first name=.. since=touch|opened ms=.. delta=..` the first time an armed value moves: `delta` is
/// how far the value stood from where it was at the touch (the start jump of a drag), `ms` the time from the arm
/// point (touch down or the sheet's `opened`) to that frame (tap to first motion). Late frames are gaps between two
/// `CADisplayLink` ticks of more than 1.5 refresh intervals while an episode runs, as in `SheetProbe`'s `FrameMeter`.
@MainActor
final class BlattMeter {
    static let shared = BlattMeter()

    private let path = UserDefaults.standard.string(forKey: "BlattLog")
    private var installed = false
    private var counts: [String: Int] = [:]
    private var last: [String: CGFloat] = [:]
    private var armed: [String: (since: String, t0: Double, base: CGFloat, threshold: CGFloat)] = [:]
    private var peak: [String: CGFloat] = [:]
    private var episode = 0
    private var running = false
    private var started = 0.0
    private var lastActivity = 0.0
    private var lastTick = 0.0
    private var refresh = 0.0
    private var gaps: [Double] = []
    private var ticker: LinkTicker?

    func install() {
        guard !installed, path != nil else { return }
        installed = true
        BlattHook.count = { [weak self] name in MainActor.assumeIsolated { self?.count(name) } }
        BlattHook.value = { [weak self] name, v in MainActor.assumeIsolated { self?.value(name, v) } }
        let ticker = LinkTicker { [weak self] link in MainActor.assumeIsolated { self?.tick(link) } }
        ticker.link.add(to: .main, forMode: .common)
        self.ticker = ticker
        Task { @MainActor in
            for _ in 0..<50 {
                let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
                if let window = windows.first(where: \.isKeyWindow) ?? windows.first {
                    window.addGestureRecognizer(TouchWatch { [weak self] down, moving in MainActor.assumeIsolated { self?.touch(down, moving: moving) } })
                    return
                }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
    }

    private func write(_ line: String) {
        print("[blatt] \(line)"); fflush(stdout)
        guard let path, let data = (line + "\n").data(using: .utf8) else { return }
        if let handle = FileHandle(forWritingAtPath: path) {
            handle.seekToEndOfFile(); handle.write(data); try? handle.close()
        } else {
            try? data.write(to: URL(fileURLWithPath: path))
        }
    }

    private func begin() {
        guard !running else { return }
        running = true
        episode += 1
        started = CACurrentMediaTime()
        counts.removeAll(); gaps.removeAll(); peak.removeAll()
    }

    private func touch(_ down: Bool, moving: Bool) {
        let now = CACurrentMediaTime()
        lastActivity = now
        if down, !moving {
            begin()
            for (name, v) in last where name != "-" {
                armed[name] = ("touch", now, v, 0.01)
            }
        }
    }

    private func count(_ name: String) {
        let now = CACurrentMediaTime()
        lastActivity = now
        if name == "sheet.opened=true" {
            begin()
            if let v = last["sheet.y"] { armed["sheet.y"] = ("opened", now, v, 0.5) }
        }
        counts[name, default: 0] += 1
    }

    private func value(_ name: String, _ v: CGFloat) {
        guard name != "-" else { return }
        let now = CACurrentMediaTime()
        if let a = armed[name], abs(v - a.base) > a.threshold {
            write(String(format: "first name=%@ since=%@ ms=%.1f delta=%.2f", name, a.since, (now - a.t0) * 1000, v - a.base))
            armed[name] = nil
        }
        if running {
            peak[name] = max(peak[name] ?? -.infinity, abs(v - (last[name] ?? v)))
            if v != last[name] { lastActivity = now }
        }
        last[name] = v
    }

    private func tick(_ link: CADisplayLink) {
        let now = link.timestamp
        let interval = link.targetTimestamp - link.timestamp
        defer { lastTick = now }
        guard running else { return }
        if lastTick > 0, now - lastTick < 0.5 {
            refresh = max(refresh, interval)
            gaps.append((now - lastTick) * 1000)
        }
        if CACurrentMediaTime() - lastActivity > 0.8 { flush() }
    }

    private func flush() {
        running = false
        let frame = max(refresh * 1000, 1)
        let late = gaps.filter { $0 > frame * 1.5 }.count
        let table = counts.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: " ")
        write(String(format: "episode=%d dur=%.2fs ticks=%d refresh=%.1fms hitches=%d worst=%.1fms counts{%@}",
                     episode, lastActivity - started, gaps.count, frame, late, gaps.max() ?? 0, table))
    }
}

/// Never recognizes; only tells the meter when a finger is down and when it is up.
private final class TouchWatch: UIGestureRecognizer {
    private let changed: (Bool, Bool) -> Void

    init(_ changed: @escaping (Bool, Bool) -> Void) {
        self.changed = changed
        super.init(target: nil, action: nil)
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if touches.count == event.allTouches?.count { changed(true, false) }
    }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) { changed(false, true) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { changed(false, false); state = .failed }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { changed(false, false); state = .failed }
}
#endif
