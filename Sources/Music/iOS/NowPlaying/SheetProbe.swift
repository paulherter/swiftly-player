import Foundation
import QuartzCore
import os

/// **Per-frame probes of the sheet motion, DEBUG only.** A `body` only sees target values, so the probes sit
/// in the animatable modifiers next to the measured value and report what SwiftUI really applies each frame
/// (stage, mini player opacity, share, offset, card top, cover top). They write to the file given by the
/// launch argument `-SheetProbeFile <path>`; without it every call does nothing. With `-SheetScript device` (a phone: no
/// folder to name) the file is `sheet-probe.log` in the app's tmp folder and the marks and statistics go to os_log as well
/// (subsystem `de.paulherter.swiftly.music`, category `SheetProbe`; the per-frame lines stay out of the log). The probes are
/// compiled in only for DEBUG and for a Release build with `-DSWIFTLY_PROBE` (`Werkzeuge/hitches-geraet.sh --build`).
///
/// Line format: `<seconds> <channel> key=value …`. `Scripts/` of the proof run reads it
/// (`Notizen/proof/musik-a3/analyse.py`).
enum SheetProbe {
    #if DEBUG || SWIFTLY_PROBE
    private nonisolated(unsafe) static var handle: FileHandle? = {
        let defaults = UserDefaults.standard
        let path = defaults.string(forKey: "SheetProbeFile")
            ?? (defaults.string(forKey: "SheetScript") == "device" ? NSTemporaryDirectory() + "sheet-probe.log" : nil)
        guard let path else { return nil }
        FileManager.default.createFile(atPath: path, contents: nil)
        return FileHandle(forWritingAtPath: path)
    }()

    private static let logsToOS = UserDefaults.standard.string(forKey: "SheetScript") == "device"
    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "SheetProbe")

    static func write(_ line: String) {
        guard let handle else { return }
        let stamped = String(format: "%.4f ", CACurrentMediaTime()) + line + "\n"
        handle.write(Data(stamped.utf8))
        if logsToOS, line.hasPrefix("mark ") || line.hasPrefix("frames ") || line.hasPrefix("bodies ") {
            log.notice("\(stamped, privacy: .public)")
        }
    }

    static func card(stage: Bool, share: CGFloat, offset: CGFloat, cardTop: CGFloat) {
        FrameMeter.shared.flightFrame()
        write(String(format: "card stage=%d share=%.5f offset=%.4f top=%.4f", stage ? 1 : 0, share, offset, cardTop))
    }

    static func cover(top: CGFloat) { write(String(format: "cover top=%.4f", top)) }

    /// Body counters (main thread only): `let _ = SheetProbe.body("Name")` as the first line of a `body`; the counts go to
    /// the probe file as one `bodies Name=n …` line at every scenario mark.
    private nonisolated(unsafe) static var counts: [String: Int] = [:]
    static func body(_ name: String) { counts[name, default: 0] += 1 }
    static func flushBodies() {
        guard !counts.isEmpty else { return }
        write("bodies " + counts.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: " "))
        counts.removeAll()
    }
    static func pill(_ visible: CGFloat) { write(String(format: "pill v=%.4f", visible)) }
    static func fade(_ visible: CGFloat) { write(String(format: "fade v=%.4f", visible)) }
    static func mark(_ text: String) {
        if text.hasPrefix("scenario ") { flushBodies(); FrameMeter.shared.flush(label: text) }
        write("mark \(text)")
    }

    /// One frame of the cover carousel: how much of one cover's width is visible on the screen in total
    /// (`coverage`, 1.0 = exactly one cover's worth) and how much two covers overlap each other (`overlap`).
    static func carousel(offsets: [CGFloat], left: CGFloat, width: CGFloat, screen: CGFloat) {
        let rects = offsets.map { (left + $0, left + $0 + width) }
        let visible = rects.reduce(CGFloat(0)) { $0 + max(min($1.1, screen) - max($1.0, 0), 0) }
        var overlap: CGFloat = 0
        for i in rects.indices {
            for j in rects.indices where j > i { overlap += max(min(rects[i].1, rects[j].1) - max(rects[i].0, rects[j].0), 0) }
        }
        write(String(format: "carousel n=%d coverage=%.4f overlap=%.4f x=%@", offsets.count, visible / max(width, 1), overlap,
                     offsets.map { String(format: "%.2f", $0) }.joined(separator: ",")))
    }
    #else
    @inline(__always) static func card(stage: Bool, share: CGFloat, offset: CGFloat, cardTop: CGFloat) {}
    @inline(__always) static func cover(top: CGFloat) {}
    @inline(__always) static func body(_ name: String) {}
    @inline(__always) static func pill(_ visible: CGFloat) {}
    @inline(__always) static func fade(_ visible: CGFloat) {}
    @inline(__always) static func mark(_ text: String) {}
    @inline(__always) static func carousel(offsets: [CGFloat], left: CGFloat, width: CGFloat, screen: CGFloat) {}
    #endif
}

#if DEBUG || SWIFTLY_PROBE
/// **Main-thread cost per flight frame, DEBUG only.** A run-loop observer times every main run-loop pass in
/// which a flight modifier ran (`SheetProbe.card`): from the wake-up to going back to sleep, so it holds the
/// `body` work of all animatable modifiers, the layout and the commit of that frame, but not the render
/// server's GPU work. At every `scenario` mark the statistics of the previous scenario go to the probe file
/// (`frames n=… p50=… p95=… max=… over8.3=… over16.7=…`, milliseconds). The 8.3 ms line is the 120 Hz budget.
final class FrameMeter: @unchecked Sendable {   // touched on the main thread only
    static let shared = FrameMeter()
    private var samples: [Double] = []
    private var dirty = false
    private var started = 0.0
    private var observer: CFRunLoopObserver?

    func flightFrame() { dirty = true; lastFlight = CACurrentMediaTime() }

    // The display link: how often the main thread really delivered a frame while the flight ran. A gap of more than
    // 1.5 refresh intervals between two ticks is a hitch (a frame that came late); the worst gap is the worst frame.
    private var lastFlight = 0.0
    private var lastTick = 0.0
    private var gaps: [Double] = []
    private var expected = 0.0
    private var link: LinkTicker?
    /// Every main run-loop pass longer than 12 ms (start time, milliseconds) and every display-link gap longer than
    /// 1.5 refresh intervals since the last flush, whatever ran. They go out at the next `scenario` mark, so the launch
    /// layout and the first open can be told apart on one time line (`longpass at=… ms=…`, `gap at=… ms=…`).
    private var longPasses: [(at: Double, ms: Double)] = []
    private var anyGaps: [(at: Double, ms: Double)] = []

    fileprivate func tick(_ link: CADisplayLink) {
        let now = link.timestamp
        let interval = link.targetTimestamp - link.timestamp
        defer { lastTick = now }
        if lastTick > 0, interval > 0, now - lastTick > interval * 1.5, now - lastTick < 2 {
            anyGaps.append((now, (now - lastTick) * 1000))
        }
        guard CACurrentMediaTime() - lastFlight < 0.1, lastTick > 0, now - lastTick < 0.5 else { return }
        expected = max(expected, interval)
        gaps.append((now - lastTick) * 1000)
    }

    func install() {
        guard observer == nil else { return }
        let ticker = LinkTicker { [weak self] link in self?.tick(link) }
        ticker.link.add(to: .main, forMode: .common)
        link = ticker
        observer = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity([.afterWaiting, .beforeWaiting]).rawValue, true, 0) { [weak self] _, activity in
            guard let self else { return }
            if activity == .afterWaiting {
                self.started = CACurrentMediaTime()
            } else if self.dirty {
                self.dirty = false
                self.samples.append((CACurrentMediaTime() - self.started) * 1000)
            }
            if activity == .beforeWaiting, self.started > 0 {
                let ms = (CACurrentMediaTime() - self.started) * 1000
                if ms > 12 { self.longPasses.append((self.started, ms)) }
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
    }

    func flush(label: String) {
        for pass in longPasses { SheetProbe.write(String(format: "longpass at=%.4f ms=%.1f", pass.at, pass.ms)) }
        for gap in anyGaps { SheetProbe.write(String(format: "gap at=%.4f ms=%.1f", gap.at, gap.ms)) }
        longPasses.removeAll()
        anyGaps.removeAll()
        if !gaps.isEmpty {
            let frame = max(expected * 1000, 1)
            SheetProbe.write(String(format: "hitches scenario=%@ ticks=%d refresh=%.2fms hitches=%d (>1.5x) worst=%.2fms",
                                    label.replacingOccurrences(of: " ", with: "_"), gaps.count, frame,
                                    gaps.filter { $0 > frame * 1.5 }.count, gaps.max() ?? 0))
            gaps.removeAll()
        }
        guard !samples.isEmpty else { return }
        let sorted = samples.sorted()
        func q(_ f: Double) -> Double { sorted[min(Int(Double(sorted.count - 1) * f), sorted.count - 1)] }
        SheetProbe.write(String(format: "frames n=%d p50=%.2f p95=%.2f max=%.2f mean=%.2f over8.3=%d over16.7=%d",
                                sorted.count, q(0.5), q(0.95), sorted.last ?? 0, sorted.reduce(0, +) / Double(sorted.count),
                                sorted.filter { $0 > 8.33 }.count, sorted.filter { $0 > 16.67 }.count))
        samples.removeAll()
    }
}

import UIKit

/// A `CADisplayLink` with a closure (the link retains its target, so the target is this small object).
final class LinkTicker: NSObject {
    private(set) var link: CADisplayLink!
    private let handler: (CADisplayLink) -> Void

    init(_ handler: @escaping (CADisplayLink) -> Void) {
        self.handler = handler
        super.init()
        link = CADisplayLink(target: self, selector: #selector(fire(_:)))
    }

    @objc private func fire(_ link: CADisplayLink) { handler(link) }
}
#endif
