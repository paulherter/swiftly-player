#if DEBUG
import QuartzCore
import UIKit

/// `-MusicHitchLog`: DEBUG-only frame-lateness log for the hitch UI tests. XCTHitchMetric records nothing in the Simulator,
/// so every display-link tick is appended to `ticks.csv` as `<unix time>,<late ms>,<frame ms>` (late = 0 when on time).
/// The folder comes from `-MusicHitchDir` (the UI test's own tmp folder, so the test can read it); the file is cleared at every launch.
/// `MusicUITests/SmoothHitchTests` writes its window marks to `marks.txt` in the same folder and counts long frames per window.
@MainActor
final class MusicHitchLog: NSObject {
    static let shared = MusicHitchLog()
    private var last: CFTimeInterval = 0
    private var handle: FileHandle?
    private var pending = ""

    static func startIfRequested() {
        guard UserDefaults.standard.bool(forKey: "MusicHitchLog") else { return }
        shared.start()
    }

    private func start() {
        let dir = UserDefaults.standard.string(forKey: "MusicHitchDir") ?? (NSTemporaryDirectory() + "music-hitch")
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        let path = dir + "/ticks.csv"
        FileManager.default.createFile(atPath: path, contents: nil)   // clears the file: one run per file
        handle = FileHandle(forWritingAtPath: path)
        let link = CADisplayLink(target: self, selector: #selector(tick(_:)))
        link.add(to: .main, forMode: .common)
        Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, !self.pending.isEmpty else { return }
                self.handle?.write(Data(self.pending.utf8))
                self.pending = ""
            }
        }
    }

    @objc private func tick(_ link: CADisplayLink) {
        defer { last = link.timestamp }
        guard last > 0 else { return }
        let expected = link.targetTimestamp - link.timestamp
        let dt = link.timestamp - last
        guard expected > 0 else { return }
        let late = dt > expected * 1.5 ? (dt - expected) * 1000 : 0
        pending += String(format: "%.4f,%.2f,%.2f\n", Date().timeIntervalSince1970, late, dt * 1000)
        if pending.count > 4000 {
            handle?.write(Data(pending.utf8))
            pending = ""
        }
    }
}
#endif
