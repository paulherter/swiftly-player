#if DEBUG || SWIFTLY_PROBE
import SwiftUI
import UIKit

/// **Headless driver for the sheet, DEBUG only** (launch argument `-SheetScript <output folder>`, probes to
/// `-SheetProbeFile <file>`). It feeds the same events the gestures send (`SheetState.send`) with timed,
/// finger-like input, takes two screenshots (closed, open) and exits. The analysis of the probe log is
/// `Notizen/proof/musik-a3/analyse.py`.
///
/// Scenarios (each starts with a `mark scenario …` line in the probe log):
/// 1. `tap-open`, `tap-close`: the plain spring.
/// 2. `pull-fling-open`: pull up from the mini player and throw (-2500 pt/s): no overshoot above open.
/// 3. `drag-fling-close`: drag down 350 pt and throw (3000 pt/s): no overshoot below the mini player.
/// 4. `grab-opening`: catch the opening spring at 120 ms, move the finger, let go: no jump at the grab.
/// 5. `grab-closing-tap`: catch the closing spring and tap: it opens at once.
enum SheetScript {
    @MainActor static func runIfRequested(sheet: SheetState, now: NowPlayingSource?, current: @escaping @MainActor () -> NowPlayingSource? = { nil },
                                         select: (Region) -> Void = { _ in }) async {
        guard var output = UserDefaults.standard.string(forKey: "SheetScript") else { return }
        // `-SheetScript device`: on a phone there is no free folder to name, so the pictures go to the app's tmp folder.
        if output == "device" { output = NSTemporaryDirectory() + "sheet-script" }
        try? FileManager.default.createDirectory(atPath: output, withIntermediateDirectories: true)
        let frame = 8   // ms, about 120 Hz of finger samples

        func wait(_ ms: Int) async { try? await Task.sleep(for: .milliseconds(ms)) }
        func scenario(_ name: String) { SheetProbe.mark("scenario \(name)") }
        /// A finger moving by `distance` over `ms`, one event per sample.
        func move(_ ms: Int, to distance: CGFloat, _ event: (CGFloat) -> Void) async {
            let steps = max(ms / frame, 1)
            for i in 1...steps {
                event(distance * CGFloat(i) / CGFloat(steps))
                await wait(frame)
            }
        }

        FrameMeter.shared.install()
        SheetProbe.mark("launch script-start")
        // `-SheetFirstDelay <ms>`: how long after the script starts the first open comes (default 900), `-SheetFirstOnly 1`:
        // stop after the first open and close (the first-open statistics, `Notizen/proof/musik-erstes-oeffnen`).
        let firstDelay = UserDefaults.standard.object(forKey: "SheetFirstDelay") != nil ? UserDefaults.standard.integer(forKey: "SheetFirstDelay") : 900
        await wait(firstDelay)
        // A screenshot is one 200 ms main-thread pass of its own: no pictures in the statistics run.
        let firstOnly = UserDefaults.standard.bool(forKey: "SheetFirstOnly")
        // `-SheetGestures` is a statistics run too: its picture would be a 200 ms pass right before the first open.
        if !firstOnly && !UserDefaults.standard.bool(forKey: "SheetGestures") { shot("\(output)/closed.png") }

        // Lyrics and queue (`-SheetPanes 1`): open, show each pane, take the proof pictures, exit.
        if UserDefaults.standard.string(forKey: "SheetPanes") != nil, let now {
            await panes(sheet: sheet, now: now, output: output, wait: wait)
            exit(0)
        }

        // `-SheetGestures 1`: the motion statistics in one run, no pictures (`Notizen/proof/musik-erstes-oeffnen`): first
        // open, close, warm open, drag close, drag open, an interrupted grab, then 2 s of a closed sheet (body counters).
        if UserDefaults.standard.bool(forKey: "SheetGestures") {
            // The player's position clock: the real source writes the position ten times a second while a song plays, and
            // the sim's restored queue does not play, so the script does it on whichever source the root shows.
            let clock = Task { @MainActor in
                while !Task.isCancelled {
                    try? await Task.sleep(for: .milliseconds(100))
                    if let shown = current(), !shown.scrubbing { shown.position = min(shown.position + 0.1, max(shown.duration - 1, 0)) }
                }
            }
            defer { clock.cancel() }
            scenario("first-open")
            sheet.send(.open(velocity: 0))
            await wait(1100)
            scenario("close")
            sheet.send(.close(velocity: 0))
            await wait(1100)
            scenario("warm-open")
            sheet.send(.open(velocity: 0))
            await wait(1100)
            scenario("drag-close")
            await move(300, to: 300) { sheet.send(.drag(down: $0)) }
            sheet.send(.dragEnd(velocity: 2500))
            await wait(1100)
            scenario("drag-open")
            await move(300, to: 300) { sheet.send(.pull(up: $0)) }
            sheet.send(.pullEnd(velocity: -1500))
            await wait(1100)
            scenario("grab")
            sheet.send(.close(velocity: 0))
            await wait(110)
            sheet.send(.holdBegin)
            await wait(100)
            await move(150, to: -50) { sheet.send(.hold(down: $0)) }
            sheet.send(.holdEnd(velocity: 0, tap: false))
            await wait(1100)
            scenario("close-2")
            sheet.send(.close(velocity: 0))
            await wait(1100)
            scenario("closed-2s")
            await wait(2000)
            SheetProbe.mark("scenario done")
            exit(0)
        }

        // `-SheetPixels 1` (with `-DebugFreeze 1`): still frames at fixed shares for a pixel diff between two builds.
        if UserDefaults.standard.bool(forKey: "SheetPixels") {
            shot("\(output)/px-closed.png")
            for f in [0.06, 0.2, 0.4, 0.6, 0.8, 0.97] {
                sheet.send(.pull(up: sheet.travel * CGFloat(f)))
                await wait(500)
                shot("\(output)/px-pull-\(Int(f * 100)).png")
            }
            sheet.send(.pullEnd(velocity: -3000))
            await wait(1300)
            shot("\(output)/px-open.png")
            sheet.send(.drag(down: 160))
            await wait(500)
            shot("\(output)/px-drag-160.png")
            sheet.send(.dragEnd(velocity: 0))
            await wait(1300)
            sheet.send(.close(velocity: 0))
            await wait(1300)
            shot("\(output)/px-closed-after.png")
            exit(0)
        }

        scenario("tap-open")
        sheet.send(.open(velocity: 0))
        await wait(1300)
        if !firstOnly { shot("\(output)/open.png") }
        if firstOnly {
            scenario("second-close")
            sheet.send(.close(velocity: 0))
            await wait(1100)
            scenario("second-open")
            sheet.send(.open(velocity: 0))
            await wait(1100)
            // `-SheetTabs 1`: switch the places with the sheet closed (a place's first show builds it).
            if UserDefaults.standard.bool(forKey: "SheetTabs") {
                scenario("tabs-close")
                sheet.send(.close(velocity: 0))
                await wait(1100)
                for (name, place) in [("tab-library-first", Region.library), ("tab-search-first", .search), ("tab-start", .start),
                                      ("tab-library-again", .library)] {
                    scenario(name)
                    select(place)
                    await wait(700)
                }
                scenario("tabs-end")
            }
            SheetProbe.mark("scenario done")
            exit(0)
        }

        // An upward drag on the open sheet: it gives way a few points at most and shows no grey below. The
        // bottom pixel rows of the screen go to `drag-up.txt` (the ground shows through, so no row is grey).
        scenario("drag-up")
        await move(160, to: -400) { sheet.send(.drag(down: $0)) }
        await wait(120)
        shot("\(output)/drag-up.png")
        try? "offset=\(sheet.offset) bottom-rows=\(bottomRows())".write(toFile: "\(output)/drag-up.txt", atomically: true, encoding: .utf8)
        sheet.send(.dragEnd(velocity: 0))
        await wait(1000)

        // Repeats of the plain open and close, for the hitch statistics (`-SheetRepeat <n>`, default 5).
        for i in 1...max(UserDefaults.standard.integer(forKey: "SheetRepeat"), 5) {
            scenario("close-\(i)")
            sheet.send(.close(velocity: 0))
            await wait(1100)
            scenario("open-\(i)")
            sheet.send(.open(velocity: 0))
            await wait(1100)
        }

        // Song changes with the sheet open (A4): next comes from the right, previous from the left, a second
        // change inside the first takes over the running motion. The probe lines `carousel …` carry the
        // per-frame coverage and overlap of the covers.
        if let now {
            scenario("song-next")
            now.next()
            await wait(160)
            shot("\(output)/change-mid.png")
            await wait(1100)
            scenario("song-previous")
            now.previous()
            await wait(1100)
            scenario("song-next-twice")
            now.next()
            await wait(120)
            now.next()
            await wait(1300)
            shot("\(output)/open-after.png")
        }

        scenario("tap-close")
        sheet.send(.close(velocity: 0))
        await wait(1300)

        // A change while the sheet is closed: the mini player's cover slides, the title and artist cross-fade.
        if let now {
            scenario("song-next-closed")
            now.next()
            await wait(150)
            shot("\(output)/mini-mid.png")
            await wait(1000)
        }

        // A real throw: 6000 pt/s is above 12 rests/s, so the spring is critically damped (no overshoot).
        scenario("pull-fling-open")
        await move(120, to: 120) { sheet.send(.pull(up: $0)) }
        sheet.send(.pullEnd(velocity: -6000))
        await wait(1300)

        scenario("drag-fling-close")
        await move(120, to: 350) { sheet.send(.drag(down: $0)) }
        sheet.send(.dragEnd(velocity: 3000))
        await wait(1300)

        // Informational: a moderate throw keeps a little of the bounce (fades out between 6 and 12 rests/s).
        scenario("pull-moderate-open")
        await move(120, to: 200) { sheet.send(.pull(up: $0)) }
        sheet.send(.pullEnd(velocity: -2500))
        await wait(1300)

        scenario("drag-fling-close-fast")
        await move(80, to: 120) { sheet.send(.drag(down: $0)) }
        sheet.send(.dragEnd(velocity: 6000))
        await wait(1300)

        scenario("grab-opening")
        sheet.send(.open(velocity: 0))
        await wait(120)
        sheet.send(.holdBegin)
        await wait(150)
        await move(100, to: -60) { sheet.send(.hold(down: $0)) }   // up: the position then decides "open"
        sheet.send(.holdEnd(velocity: 0, tap: false))
        await wait(1300)

        scenario("grab-closing-tap")
        sheet.send(.close(velocity: 0))
        await wait(110)
        sheet.send(.holdBegin)
        await wait(60)
        sheet.send(.holdEnd(velocity: 0, tap: true))
        await wait(1300)

        scenario("slow-drag-settle")
        await move(200, to: 70) { sheet.send(.drag(down: $0)) }
        sheet.send(.dragEnd(velocity: 0))
        await wait(1300)

        scenario("end")
        sheet.send(.close(velocity: 0))
        await wait(1300)
        SheetProbe.mark("scenario done")
        try? "done phase=\(sheet.phase)".write(toFile: "\(output)/done.txt", atomically: true, encoding: .utf8)
        exit(0)
    }

    /// The pane scenarios: lyrics following the song, a tap on a line, the queue open, a lifted row and the move.
    @MainActor private static func panes(sheet: SheetState, now: NowPlayingSource, output: String,
                                         wait: (Int) async -> Void) async {
        FrameMeter.shared.install()
        SheetProbe.mark("scenario first-open")
        sheet.send(.open(velocity: 0))
        await wait(1300)
        shot("\(output)/open.png")

        SheetProbe.mark("scenario lyrics")
        sheet.send(.pane(.lyrics))
        await wait(900)
        shot("\(output)/lyrics-1.png")
        now.position = 40   // line 10 (4 s a line): the view follows
        await wait(1500)
        shot("\(output)/lyrics-2.png")
        now.onSeekToLyric(3)
        await wait(1200)
        shot("\(output)/lyrics-after-tap.png")

        SheetProbe.mark("scenario queue")
        sheet.send(.pane(.queue))
        await wait(900)
        shot("\(output)/queue.png")
        let up = now.queue.rows.filter { $0.place == .upcoming }
        #if DEBUG
        if let first = up.first, up.count > 2 {
            SheetProbe.mark("scenario queue-drag")
            now.debugDrag = QueueDrag(id: first.entry, from: 0, to: 2, y: 2 * LibraryMetric.songHeight - 6)
            await wait(500)
            shot("\(output)/queue-drag.png")
            now.debugDrag = nil
            now.onMoveInQueue(now.queue.rows.firstIndex { $0.entry == first.entry } ?? 1, (now.queue.rows.firstIndex { $0.entry == first.entry } ?? 1) + 2)
            await wait(500)
            shot("\(output)/queue-after-move.png")
            now.onRemoveFromQueue(up[1].entry)
            await wait(500)
            shot("\(output)/queue-removed.png")
        }
        #endif
        SheetProbe.mark("scenario back")
        sheet.send(.pane(.player))
        await wait(900)
        shot("\(output)/back.png")
        sheet.send(.close(velocity: 0))
        await wait(1300)
        SheetProbe.mark("scenario done")
        try? "done phase=\(sheet.phase)".write(toFile: "\(output)/done.txt", atomically: true, encoding: .utf8)
    }

    /// The colour of the bottom pixel rows (1, 4, 12 pt above the edge) as `r,g,b` in 0...255, from a fresh render.
    @MainActor private static func bottomRows() -> String {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        guard let window = scene?.windows.first(where: \.isKeyWindow) ?? scene?.windows.first else { return "-" }
        let renderer = UIGraphicsImageRenderer(bounds: window.bounds, format: { let f = UIGraphicsImageRendererFormat(); f.scale = 1; return f }())
        let image = renderer.image { _ in window.drawHierarchy(in: window.bounds, afterScreenUpdates: true) }
        guard let cg = image.cgImage, let data = cg.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return "-" }
        return [1, 4, 12].map { up -> String in
            let y = cg.height - up, x = cg.width / 2
            let o = y * cg.bytesPerRow + x * (cg.bitsPerPixel / 8)
            return "\(bytes[o]),\(bytes[o + 1]),\(bytes[o + 2])"
        }.joined(separator: " | ")
    }

    /// Renders the key window with its blur layers into a PNG.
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
