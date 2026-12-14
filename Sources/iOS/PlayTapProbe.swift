import QuartzCore
import Foundation

/// **Test probe (only with `SWIFTLY_PLAYTAP_LOG=<file>`): how long a pause/play tap takes inside the app.** One line per
/// mark, `kind<TAB>media-time-ms<TAB>running`: `tap` when the button's action runs, `shown` when the view that draws the
/// icon received the new value, `frame` on the first display-link tick after that (the first frame that can show it),
/// `engine` when the engine reported the new state. Read by `PlayTapTests`, never by the app.
enum PlayTapProbe {
    private static let path = ProcessInfo.processInfo.environment["SWIFTLY_PLAYTAP_LOG"]
    static var on: Bool { path != nil }

    static func mark(_ kind: String, running: Bool) {
        guard let path else { return }
        let ms = CACurrentMediaTime() * 1000
        let line = "\(kind)\t\(String(format: "%.1f", ms))\t\(running)\n"
        if let h = FileHandle(forWritingAtPath: path) {
            h.seekToEndOfFile(); h.write(Data(line.utf8)); h.closeFile()
        } else {
            try? line.write(toFile: path, atomically: true, encoding: .utf8)
        }
    }

    /// `shown` now, `frame` on the next display-link tick.
    @MainActor
    static func shown(running: Bool) {
        guard on else { return }
        mark("shown", running: running)
        let target = FrameTarget(running: running)
        let link = CADisplayLink(target: target, selector: #selector(FrameTarget.tick(_:)))
        target.link = link
        link.add(to: .main, forMode: .common)
    }

    private final class FrameTarget: NSObject {
        let running: Bool
        var link: CADisplayLink?
        init(running: Bool) { self.running = running }
        @objc func tick(_ link: CADisplayLink) {
            PlayTapProbe.mark("frame", running: running)
            link.invalidate()
            self.link = nil
        }
    }
}
