#if os(macOS) && DEBUG
import AppKit
import SwiftlyCore

/// `-SwiftlyLiveScenario mac-live -SwiftlyLiveSnapshot <dir>`: the Live TV walk of the Mac, in-process (no Accessibility or Screen
/// Recording right needed). Each step reports an event and snapshots every visible window of the app (the page, a sheet, a popover).
/// A video layer stays black in these snapshots; playback is proven by the core's phase (`playing`) and the engine log lines.
@MainActor
enum MacLiveRun {
    static func run(_ model: AppModel) async {
        func pause(_ s: Double) async { try? await Task.sleep(for: .seconds(s)) }
        func until(_ s: Double, _ ok: () -> Bool) async -> Bool {
            var left = s
            while left > 0 { if ok() { return true }; await pause(0.25); left -= 0.25 }
            return ok()
        }
        func shoot(_ name: String) {
            guard let folder = LiveRun.snapshotDir else { return }
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let windows = NSApp.windows.filter { $0.isVisible && $0.contentView.map { $0.bounds.width > 40 } == true }
            for (i, w) in windows.enumerated() {
                guard let view = w.contentView, let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { continue }
                view.cacheDisplay(in: view.bounds, to: rep)
                if let png = rep.representation(using: .png, properties: [:]) {
                    try? png.write(to: folder.appendingPathComponent(i == 0 ? "\(name).png" : "\(name)-w\(i).png"))
                }
            }
        }
        func phase(_ m: LiveTvModel) -> String { String(describing: m.phase) }
        await pause(4)
        guard let live = LiveTvModel.current else { LiveRun.event(["kind": "mac-live", "step": "no-model"]); return }
        LiveRun.event(["kind": "mac-live", "step": "home", "onNow": live.onNow.map { $0.channel.name }, "last": live.lastChannel?.name ?? "-"])
        shoot("01-home-shelf")
        CommandPost.dispatch(.live); await pause(4)
        LiveRun.event(["kind": "mac-live", "step": "guide", "rows": live.rows.count, "groups": live.groups.map(\.title), "focus": "\(String(describing: live.focus))"])
        shoot("02-guide")
        // Row menu actions and "Sender bearbeiten": favourite the second channel, hide the third, open the edit sheet, put it back.
        LiveRun.event(["kind": "mac-live", "step": "updated-text", "text": live.updatedText ?? "-"])
        if live.channelRows.count > 2 {
            let fav = live.channelRows[1].channel.id, gone = live.channelRows[2].channel.id
            live.toggleFavourite(fav); live.hide(gone); await pause(1.5)
            LiveRun.event(["kind": "mac-live", "step": "fav-hide", "rows": live.channelRows.count, "hidden": live.hidden.count, "fav": live.row(of: fav)?.channel.favourite ?? false])
            shoot("02a-after-fav-hide")
            // The favourites chip after "Zu Favoriten" (the context-menu action), and the all-hidden state.
            live.pickGroup("favourites"); await pause(1.5); shoot("02d-favourites-group"); live.pickGroup("all"); await pause(1)
            let everyone = live.channelRows.map(\.channel.id)
            for id in everyone { live.hide(id) }
            await pause(1.5)
            LiveRun.event(["kind": "mac-live", "step": "all-hidden", "view": "\(live.listView)", "hidden": live.hidden.count])
            shoot("02e-all-hidden")
            for id in everyone { live.setHidden(id, false) }
            await pause(1.5)
            live.editing = true; await pause(1.5); shoot("02b-edit-sheet")
            live.setHidden(gone, false); live.toggleFavourite(fav); await pause(1.5)
            LiveRun.event(["kind": "mac-live", "step": "restored", "rows": live.channelRows.count, "hidden": live.hidden.count])
            shoot("02c-edit-restored"); live.editing = false; await pause(0.5)
        }
        // Day picker: open the panel, then pick the second day and go back to today.
        if live.days.count > 1 {
            live.dayOpenRequest += 1; await pause(1); shoot("02f-day-panel")
            live.pickDay(live.days[1]); await pause(2)
            LiveRun.event(["kind": "mac-live", "step": "day-picked", "day": live.days[1].title, "rows": live.rows.count])
            shoot("02g-day-picked"); live.pickDay(live.days.first(where: \.isToday) ?? live.days[0]); await pause(1.5)
        }
        // Keyboard: down, right, return on a later cell opens the sheet; escape returns to now.
        live.move(.down); live.move(.right); await pause(0.5)
        LiveRun.event(["kind": "mac-live", "step": "key-move", "focus": "\(String(describing: live.focus))"])
        shoot("03-guide-focus")
        if let r = live.rows.firstIndex(where: { $0.cells.contains { !$0.airing } }),
           let c = live.rows[r].cells.firstIndex(where: { !$0.airing }) {
            live.activate(row: UInt32(r), cell: UInt32(c)); await pause(1.5)
            LiveRun.event(["kind": "mac-live", "step": "later-sheet", "title": live.detail?.title ?? "-"])
            shoot("04-later-sheet"); live.closeDetail(); await pause(0.5)
        }
        live.pickGroup(live.groups.dropFirst().first?.id ?? "all"); await pause(1.5)
        shoot("05-group-chip"); live.pickGroup("all"); await pause(1)
        live.searching = true; live.query = "Report"; live.search("Report"); await pause(1.5)
        LiveRun.event(["kind": "mac-live", "step": "search", "airing": live.hits.airing.count, "later": live.hits.later.count, "channels": live.hits.channels.count])
        shoot("06-search")
        live.query = "zzzq"; live.search("zzzq"); await pause(1)
        shoot("07-search-empty")
        live.query = ""; live.search(""); live.searching = false
        // Playback: tune 101, wait for playing, zap up and down, previous, digits, then close.
        let first = live.channelRows.first { $0.channel.number == "101" }?.channel.id ?? live.channelRows.first?.channel.id ?? ""
        let t0 = Date()
        live.tune(first)
        let ok = await until(30) { if case .playing = live.phase { true } else { false } }
        LiveRun.event(["kind": "mac-live", "step": "tune-101", "playing": ok, "seconds": Date().timeIntervalSince(t0), "phase": phase(live)])
        await pause(2); shoot("08-player")
        live.listOpen = true; await pause(1); shoot("09-player-list"); live.listOpen = false
        let z0 = Date(); live.zap(up: true)
        let zok = await until(20) { if case .playing(let id, _) = live.phase { id != first } else { false } }
        LiveRun.event(["kind": "mac-live", "step": "zap-up", "playing": zok, "seconds": Date().timeIntervalSince(z0), "phase": phase(live)])
        await pause(2); shoot("10-player-zapped")
        live.goPrevious()
        let pok = await until(20) { if case .playing(let id, _) = live.phase { id == first } else { false } }
        LiveRun.event(["kind": "mac-live", "step": "previous", "playing": pok, "phase": phase(live)])
        live.digit(1); live.digit(0); live.digit(2); await pause(0.5)
        LiveRun.event(["kind": "mac-live", "step": "digits", "entry": live.entry.digits, "candidate": live.entry.candidate?.name ?? "-"])
        shoot("11-digits")
        let dok = await until(8) { if case .playing(let id, _) = live.phase { id != first } else { false } }
        LiveRun.event(["kind": "mac-live", "step": "digits-tuned", "playing": dok, "phase": phase(live)])
        live.stop(); await pause(2)
        LiveRun.event(["kind": "mac-live", "step": "stopped", "phase": phase(live)])
        // Narrow window.
        if let w = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain }) {
            w.setContentSize(NSSize(width: 900, height: 560)); await pause(2); shoot("12-narrow")
        }
        LiveRun.event(["kind": "result", "ok": true])
    }
}
#endif
