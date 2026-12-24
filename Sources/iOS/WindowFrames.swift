#if DEBUG && targetEnvironment(macCatalyst)
import SwiftlyCore
import UIKit

/// Proof hook for the Mac (Catalyst): the app draws its own window into a series of pictures, so a movement can be laid beside the
/// other platforms' frame by frame. Sister of ``ShotProbe`` (one picture); like it, it needs no Screen Recording right, sees nothing
/// but this app's own window and never brings that window forward.
///
///     -SwiftlyTestWindowFrames <folder>        turns it on; the folder must exist (nothing is created or written elsewhere)
///     -SwiftlyTestWindowFramesAfter <seconds>  when the series starts, counted from the launch (default 8)
///     -SwiftlyTestWindowFramesFor <seconds>    how long it runs, at most 10 (default 1.5)
///     -SwiftlyTestWindowFramesScale <1|2>      pixels per point (default 1: cheap enough to keep up with a movement)
///
/// - `<ms>.png`: the milliseconds since the first picture. `frames.tsv` lists every picture with its time, how long drawing it took
///   and whether the snapshot was complete. `done` is written last: a script waits for it.
/// - The picture is what stands on the screen at the display link's tick, and its time is that tick's, not the end of the drawing.
///   Drawing costs time on the main thread: read the curve from the times, never the smoothness from the number of pictures.
/// - Film pictures may be missing in the snapshot (they are drawn outside the view tree); `complete` says so where UIKit knows it.
@MainActor
final class WindowFrames: NSObject {
    private static var running: WindowFrames?
    private static let longest = 10.0

    private let folder: URL
    private let seconds: Double
    private let format: UIGraphicsImageRendererFormat
    private let encoding = DispatchQueue(label: "de.swiftly.debug.window-frames", qos: .utility)
    private var link: CADisplayLink?
    private var first: CFTimeInterval?
    private var rows = ["file\tms\tdraw_ms\tcomplete"]

    static func apply() {
        let args = ProcessInfo.processInfo.arguments
        func value(_ name: String) -> String? {
            args.firstIndex(of: name).flatMap { args.indices.contains($0 + 1) ? args[$0 + 1] : nil }
        }
        guard let path = value("-SwiftlyTestWindowFrames") else { return }
        // Only a run against a test server is ever drawn, never someone's own library.
        guard ProofIsolation.isProofRun(args) else { NSLog("WindowFrames: not a fixture run, nothing is recorded"); return }
        var isFolder: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &isFolder), isFolder.boolValue else {
            NSLog("WindowFrames: no folder at \(path)")
            return
        }
        let after = value("-SwiftlyTestWindowFramesAfter").flatMap(Double.init) ?? 8
        let seconds = min(max(value("-SwiftlyTestWindowFramesFor").flatMap(Double.init) ?? 1.5, 0.1), longest)
        let scale: CGFloat = value("-SwiftlyTestWindowFramesScale") == "2" ? 2 : 1
        let run = WindowFrames(folder: URL(fileURLWithPath: path, isDirectory: true), seconds: seconds, scale: scale)
        running = run
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(max(after, 0)))
            run.start()
        }
    }

    private init(folder: URL, seconds: Double, scale: CGFloat) {
        self.folder = folder
        self.seconds = seconds
        format = UIGraphicsImageRendererFormat()
        format.scale = scale
        format.opaque = true
        super.init()
    }

    private func start() {
        let new = CADisplayLink(target: self, selector: #selector(tick(_:)))
        new.add(to: .main, forMode: .common)
        link = new
    }

    @objc private func tick(_ link: CADisplayLink) {
        let since = first ?? link.timestamp
        first = since
        let at = link.timestamp - since
        guard at <= seconds else { return finish() }
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard let window = windows.first(where: \.isKeyWindow) ?? windows.first else { return }
        let began = CACurrentMediaTime()
        var complete = false
        let image = UIGraphicsImageRenderer(size: window.bounds.size, format: format).image { _ in
            // `false`: the state on the screen, in the middle of a movement. `true` would first carry out what is still to come.
            complete = window.drawHierarchy(in: window.bounds, afterScreenUpdates: false)
        }
        let drawn = (CACurrentMediaTime() - began) * 1000
        let name = String(format: "%05d.png", Int((at * 1000).rounded()))
        rows.append(String(format: "%@\t%.1f\t%.1f\t%@", name, at * 1000, drawn, complete ? "yes" : "no"))
        let file = folder.appendingPathComponent(name)
        encoding.async { try? image.pngData()?.write(to: file) }
    }

    private func finish() {
        link?.invalidate()
        link = nil
        let table = rows.joined(separator: "\n") + "\n", folder = folder, count = rows.count - 1
        encoding.async {
            try? table.write(to: folder.appendingPathComponent("frames.tsv"), atomically: true, encoding: .utf8)
            try? Data().write(to: folder.appendingPathComponent("done"))
            NSLog("WindowFrames: \(count) pictures in \(folder.path)")
        }
        Self.running = nil
    }
}
#endif
