#if DEBUG
import Foundation

/// **Body counter for the synced lyrics, DEBUG only.** Launch with `-LyricsBodyProof 1` (together with
/// `-SheetScript <folder> -SheetPanes 1`, which opens the sheet on the lyrics pane): every evaluation of
/// the lyrics' bodies prints one `[lyrics-bodies] …` line with the running totals, and the pane speeds the
/// running song up (a line about every second) so a short run holds many `current` changes.
enum LyricsBodyCount {
    static let on = UserDefaults.standard.string(forKey: "LyricsBodyProof") != nil
    nonisolated(unsafe) private static var host = 0
    nonisolated(unsafe) private static var line = 0
    nonisolated(unsafe) private static var changes = 0
    nonisolated(unsafe) private static var started = Date()

    private static func say(_ what: String) {
        let t = Int(Date().timeIntervalSince(started) * 1000)
        print("[lyrics-bodies] t=\(t)ms \(what) host=\(host) line=\(line) changes=\(changes)")
        fflush(stdout)
    }

    /// `SyncedLyrics.body` ran.
    static func hostBody() { guard on else { return }; host += 1; say("host") }
    /// One `LyricLine.body` ran for line `i`.
    static func lineBody(_ i: Int) { guard on else { return }; line += 1; say("line=\(i)") }
    /// The lit line changed.
    static func currentChanged(_ new: Int?) {
        guard on else { return }
        changes += 1
        say("current->\(new.map(String.init) ?? "nil")")
    }

    /// Makes the song run four times as fast (the fake player adds 0.5 s per tick itself).
    @MainActor static func speedUp(_ now: NowPlayingSource) async {
        guard on else { return }
        started = Date()
        for _ in 0 ..< 40 {
            try? await Task.sleep(for: .milliseconds(500))
            now.position += 1.5
        }
    }
}
#endif
