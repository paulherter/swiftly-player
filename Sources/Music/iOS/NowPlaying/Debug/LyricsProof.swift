#if DEBUG
import SwiftUI
import UIKit
import SwiftlyMusicCore

/// **Proof run for the synced lyrics, DEBUG only.** Launch arguments: `-LyricsProof <output folder>`
/// `-LyricsProofAlbum <album id>` (together with `-MusicProofSignIn`). Plays that album on the signed-in account (REAL core, REAL
/// server, LrcLib when the server has no text), opens the Wiedergabe on the lyrics pane, takes pictures with the real
/// player seeked to two lines, one with the seek bar "held" (scrub preview from `lyricsLineAt`) and one after a tap on a
/// line, prints `[lyrics-proof] …` lines and exits.
enum LyricsProof {
    @MainActor static func runIfRequested(sheet: SheetState, now: @escaping @MainActor () -> NowPlayingSource?) async {
        let defaults = UserDefaults.standard
        guard let output = defaults.string(forKey: "LyricsProof"), let album = defaults.string(forKey: "LyricsProofAlbum") else { return }
        try? FileManager.default.createDirectory(atPath: output, withIntermediateDirectories: true)
        func say(_ text: String) { print("[lyrics-proof] \(text)"); fflush(stdout) }
        func wait(_ ms: Int) async { try? await Task.sleep(for: .milliseconds(ms)) }

        let session = AppCore.shared.session
        for _ in 0 ..< 200 where !session.isSignedIn { await wait(200) }
        await wait(2500)
        AlbumOpen.playNow(id: album) { _ in }
        for _ in 0 ..< 100 where now() == nil { await wait(200) }
        guard let now = now() else { say("no song"); exit(1) }
        say("playing \(now.title) · \(now.artist)")

        sheet.send(.open(velocity: 0))
        await wait(1200)
        sheet.send(.pane(.lyrics))
        await wait(300)
        shot("\(output)/lyrics-0-start.png")
        for i in 0 ..< 300 where now.lyrics.state == .loading {
            if i % 25 == 0 { say("waiting for lyrics, \(i / 5) s") }
            await wait(200)
        }
        await wait(1200)
        let part = now.lyrics
        say("state=\(part.state) lines=\(part.lines.count) source=\(String(describing: part.source)) current=\(String(describing: part.current))")
        shot("\(output)/lyrics-1-first.png")
        guard part.state == .synced, part.lines.count > 16 else { say("not synced"); exit(2) }

        // The real player seeks to a line; the core's `current` and the pane follow.
        let a = 5, b = 15
        now.onSeek(Double(part.lines[a].startMs) / 1000 + 0.6)
        await wait(2200)
        say("after seek a: current=\(String(describing: now.lyrics.current)) (want \(a))")
        shot("\(output)/lyrics-2-line-\(a).png")
        now.onSeek(Double(part.lines[b].startMs) / 1000 + 0.6)
        await wait(2200)
        say("after seek b: current=\(String(describing: now.lyrics.current)) (want \(b))")
        shot("\(output)/lyrics-3-line-\(b).png")

        // The seek bar is held at line 9: the pane shows that line (lyricsLineAt) while the song keeps its own position.
        now.scrubbing = true
        now.position = Double(part.lines[9].startMs) / 1000 + 0.3
        await wait(1500)
        say("scrub preview at line 9: lyricsLineAt=\(String(describing: now.lyricsLineAt(UInt64(now.position * 1000))))")
        shot("\(output)/lyrics-4-scrub-9.png")
        now.scrubbing = false

        // A tap on a line: the same call the button makes.
        now.onSeekToLyric(2)
        await wait(2200)
        say("after tap on line 2: current=\(String(describing: now.lyrics.current))")
        shot("\(output)/lyrics-5-after-tap.png")
        say("DONE")
        exit(0)
    }

    @MainActor private static func shot(_ path: String) {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        guard let window = scene?.windows.first(where: \.isKeyWindow) ?? scene?.windows.first else { return }
        let image = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
        }
        try? image.pngData()?.write(to: URL(fileURLWithPath: path))
    }
}
#endif
