#if DEBUG
import UIKit

/// **Frame times after each tap** (debug only, `-SwiftlyFrameProbe`): when a finger lifts, a `CADisplayLink` runs for
/// one second and measures every frame. One row per tap goes to `Documents/frames.tsv`: frames, late frames (longer
/// than 1.5 nominal), hitch time ratio (ms of lateness per s, as Instruments counts it), the longest frame, the wall-clock
/// time of the lift (so a runner can pair the row with the step that caused it) and when each late frame ended
/// (`ms after the lift:frame ms`) and the window length in ms (mean frame time = window / frames). A test reads the file from the app container (`OpenMotionTests`). Between taps nothing runs, so the app still comes to rest.
@MainActor
final class FrameProbe: NSObject, UIGestureRecognizerDelegate {
    static let shared = FrameProbe()
    private var link: CADisplayLink?
    private var began: CFTimeInterval = 0
    private var released: TimeInterval = 0
    private var lateAt: [String] = []
    private var last: CFTimeInterval = 0
    private var frames = 0, late = 0, over17 = 0
    /// Window end in media time: one second after the arming touch, or after the lift of a held press.
    private var until: CFTimeInterval = 0
    private var downAt: CFTimeInterval = 0
    private var lateness: Double = 0, longest: Double = 0, nominal: Double = 1.0 / 60

    static func apply() {
        guard ProcessInfo.processInfo.arguments.contains("-SwiftlyFrameProbe") else { return }
        NotificationCenter.default.addObserver(forName: UIWindow.didBecomeKeyNotification, object: nil, queue: .main) { note in
            let object = ObjectIdentifier(note.object as AnyObject)
            MainActor.assumeIsolated {
                guard let window = UIApplication.shared.connectedScenes.lazy.compactMap({ $0 as? UIWindowScene })
                        .flatMap(\.windows).first(where: { ObjectIdentifier($0) == object }),
                      window.gestureRecognizers?.contains(where: { $0 is LiftWatcher }) != true else { return }
                let watcher = LiftWatcher(down: { FrameProbe.shared.down() }, lifted: { FrameProbe.shared.lift() })
                watcher.delegate = FrameProbe.shared
                window.addGestureRecognizer(watcher)
            }
        }
    }

    nonisolated func gestureRecognizer(_ g: UIGestureRecognizer,
                                       shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    /// Touch-down starts a window too, so a long press (context menu) is measured while the finger is still down.
    private func down() { downAt = CACurrentMediaTime(); arm() }

    /// A lift after a held press (>= 0.4 s) keeps the running window and extends it one second past the lift;
    /// a tap re-arms, so its row starts at the lift as before.
    private func lift() {
        if link != nil, CACurrentMediaTime() - downAt >= 0.4 { until = CACurrentMediaTime() + 1.0; return }
        arm()
    }

    private func arm() {
        link?.invalidate()
        began = CACurrentMediaTime(); until = began + 1.0
        released = Date().timeIntervalSince1970; lateAt = []; last = 0; frames = 0; late = 0; over17 = 0; lateness = 0; longest = 0
        let l = CADisplayLink(target: self, selector: #selector(frame(_:)))
        l.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        l.add(to: .main, forMode: .common)
        link = l
    }

    @objc private func frame(_ l: CADisplayLink) {
        defer { last = l.timestamp }
        if last > 0 {
            frames += 1
            nominal = max(l.targetTimestamp - l.timestamp, 1.0 / 120)
            let d = l.timestamp - last
            longest = max(longest, d)
            if d > 1.0 / 60 + 0.0005 { over17 += 1 }
            if d > nominal * 1.5 {
                if d > 0.1, ProcessInfo.processInfo.arguments.contains("-SwiftlyLayerCensus") { LayerCensus.write(after: d) }
                late += 1; lateness += d - nominal
                lateAt.append(String(format: "%.0f:%.0f", (l.timestamp - began) * 1000, d * 1000))
            }
        }
        guard l.timestamp >= until else { return }
        l.invalidate(); link = nil
        let span = l.timestamp - began
        let row = String(format: "%d\t%d\t%.1f\t%.1f\t%.1f\t%.3f\t%@\t%d\t%.0f\n", frames, late, lateness * 1000 / span,
                         longest * 1000, nominal * 1000, released, lateAt.joined(separator: ",") as NSString, over17, span * 1000)
        let url = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0].appendingPathComponent("frames.tsv")
        if let h = try? FileHandle(forWritingTo: url) {
            h.seekToEndOfFile(); h.write(Data(row.utf8)); try? h.close()
        } else {
            try? ("frames\tlate\thitch_ms_per_s\tlongest_ms\tnominal_ms\treleased\tlate_at\tover_17ms\tspan_ms\n" + row).write(to: url, atomically: true, encoding: .utf8)
        }
    }
}

/// **Which layers draw on the CPU** (debug only, `-SwiftlyLayerCensus` with the probe): after a frame over 100 ms, every
/// layer of every window whose contents are not an image (a CPU backing store that `display` fills) goes to
/// `Documents/layers.txt` with its class, delegate, size and the views above it.
@MainActor
enum LayerCensus {
    static func write(after d: Double) {
        var out = String(format: "--- frame %.0f ms\n", d * 1000)
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        for w in windows { walk(w.layer, path: [], into: &out) }
        let url = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0].appendingPathComponent("layers.txt")
        if let h = try? FileHandle(forWritingTo: url) { h.seekToEndOfFile(); h.write(Data(out.utf8)); try? h.close() }
        else { try? out.write(to: url, atomically: true, encoding: .utf8) }
    }

    private static func walk(_ l: CALayer, path: [String], into out: inout String) {
        let me = l.delegate.map { String(describing: type(of: $0)) } ?? String(describing: type(of: l))
        if let c = l.contents, CFGetTypeID(c as CFTypeRef) != CGImage.typeID {
            let b = l.bounds.size
            let f = l.convert(l.bounds, to: nil)
            out += String(format: "%@ %@ %.0fx%.0f at %.0f,%.0f mask=%d opacity %.2f scale %.0f | %@\n", String(describing: type(of: l)), me,
                          b.width, b.height, f.minX, f.minY, path.contains("mask") ? 1 : 0, l.opacity, l.contentsScale,
                          path.suffix(3).map { String($0.prefix(60)) }.joined(separator: " > "))
        }
        if let m = l.mask { walk(m, path: path + [me, "mask"], into: &out) }
        for s in l.sublayers ?? [] { walk(s, path: path + [me], into: &out) }
    }
}

/// Never recognizes, never delays a touch: it only reports when the last finger lifts.
private final class LiftWatcher: UIGestureRecognizer {
    private let down: () -> Void
    private let lifted: () -> Void
    init(down: @escaping () -> Void, lifted: @escaping () -> Void) {
        self.down = down; self.lifted = lifted
        super.init(target: nil, action: nil)
        cancelsTouchesInView = false; delaysTouchesBegan = false; delaysTouchesEnded = false
    }
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if event.allTouches?.count == touches.count { down() }
    }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        lifted(); state = .failed
    }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { state = .failed }
}
/// The longest frame over a window from now, for proof hooks that act without a touch (`-SwiftlyAutoMenu`).
@MainActor
final class FrameMeter: NSObject {
    private var link: CADisplayLink?
    private var last: CFTimeInterval = 0, until: CFTimeInterval = 0, worst: Double = 0
    private var done: CheckedContinuation<Double, Never>?

    func longest(over seconds: Double) async -> Double {
        await withCheckedContinuation { c in
            done = c
            until = CACurrentMediaTime() + seconds
            let l = CADisplayLink(target: self, selector: #selector(tick(_:)))
            l.add(to: .main, forMode: .common)
            link = l
        }
    }

    @objc private func tick(_ l: CADisplayLink) {
        if last > 0 { worst = max(worst, (l.timestamp - last) * 1000) }
        last = l.timestamp
        guard l.timestamp > until else { return }
        l.invalidate(); link = nil
        done?.resume(returning: worst); done = nil
    }
}
#endif
