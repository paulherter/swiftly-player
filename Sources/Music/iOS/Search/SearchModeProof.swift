#if DEBUG
import SwiftUI
import UIKit

/// **Late-frame measurement of entering and leaving the search state, DEBUG only.** Launch with
/// `-MusicProofSearchMode 1` (together with `-MusicProofSignIn …` and `-MusicProofTab search`): five times the
/// header goes into the search state and out again, with the screen in front. A display link counts how often the
/// main thread delivered a frame later than 1.5 refresh intervals while the move ran (the same rule as the sheet
/// probe's `hitches`), and prints `[search-mode] …` lines.
enum SearchModeProof {
    static var requested: Bool { UserDefaults.standard.string(forKey: "MusicProofSearchMode") != nil }

    @MainActor static func run(inFront: @escaping @MainActor () -> Bool, enter: @escaping () -> Void, leave: @escaping () -> Void) async {
        func say(_ text: String) { print("[search-mode] \(text)"); fflush(stdout) }
        for _ in 0 ..< 200 where !inFront() { try? await Task.sleep(for: .milliseconds(200)) }
        try? await Task.sleep(for: .seconds(4))   // the idle page has its recents and genres
        say("start")
        var late: [Int] = []
        var worst: [Double] = []
        for run in 1 ... 5 {
            for (name, move) in [("enter", enter), ("leave", leave)] {
                let meter = Meter()
                move()
                try? await Task.sleep(for: .milliseconds(900))
                let result = meter.stop()
                say("run=\(run) \(name) ticks=\(result.ticks) refresh=\(String(format: "%.1f", result.refresh))ms late(>1.5x)=\(result.late) worst=\(String(format: "%.1f", result.worst))ms")
                late.append(result.late)
                worst.append(result.worst)
                try? await Task.sleep(for: .milliseconds(600))
            }
        }
        say("TOTAL moves=\(late.count) late=\(late.reduce(0, +)) worst=\(String(format: "%.1f", worst.max() ?? 0))ms")
        say("DONE")
        exit(0)
    }

    /// Counts the gaps between display link ticks.
    @MainActor private final class Meter {
        private var gaps: [Double] = []
        private var last = 0.0
        private var interval = 0.0
        private var ticker: LinkTicker?

        init() {
            let ticker = LinkTicker { [weak self] link in
                guard let self else { return }
                self.interval = max(self.interval, link.targetTimestamp - link.timestamp)
                if self.last > 0 { self.gaps.append((link.timestamp - self.last) * 1000) }
                self.last = link.timestamp
            }
            ticker.link.add(to: .main, forMode: .common)
            self.ticker = ticker
        }

        func stop() -> (ticks: Int, refresh: Double, late: Int, worst: Double) {
            ticker?.link.invalidate()
            let refresh = max(interval * 1000, 1)
            return (gaps.count, refresh, gaps.filter { $0 > refresh * 1.5 }.count, gaps.max() ?? 0)
        }
    }
}
#endif
