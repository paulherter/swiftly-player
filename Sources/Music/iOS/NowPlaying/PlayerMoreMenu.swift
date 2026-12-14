import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **The "…" menu of the Wiedergabe** (the Player's menu box under the button). It holds the sleep timer: one row with the
/// chosen value, which opens a level with Aus, 5/15/30/45/60 Minuten and Ende des Songs. The core words the title and the
/// options (`PlayerVm.sleepMenu`) and runs the timer; this file only draws it.
extension View {
    func playerMoreMenu(_ state: PageMenuState, now: NowPlayingSource) -> some View {
        overlay {
            if state.mounted {
                SwiftlyMenuPresenter(isOpen: state.isOpen, anchor: state.anchor, navigator: state.navigator, close: state.close, root: {
                    PlayerMoreLevel(now: now, state: state, level: nil)
                }, pushed: { level in
                    PlayerMoreLevel(now: now, state: state, level: level)
                })
            }
        }
    }
}

private struct PlayerMoreLevel: View {
    let now: NowPlayingSource
    let state: PageMenuState
    /// `nil` = the first level, else the id of the level that was pushed.
    let level: String?

    var body: some View {
        let _ = now.sleep   // the chosen option follows the core's part
        let menu = now.sleepMenu()
        SwiftlyMenuLevelView(spec: spec(menu)) { action in
            switch action {
            case .back: state.navigator.pop()
            case .select(let id):
                if id == "sleep" {
                    state.navigator.push("sleep")
                } else if id.hasPrefix("sleep:"), let at = Int(id.dropFirst(6)), let menu, menu.options.indices.contains(at) {
                    now.onSleep(menu.options[at].choice)
                    state.close()
                }
            default: break
            }
        }
    }

    private func spec(_ menu: SleepMenu?) -> SwiftlyMenuLevelSpec {
        guard let menu else { return SwiftlyMenuLevelSpec(id: level ?? "root") }
        if level == "sleep" {
            var spec = SwiftlyMenuLevelSpec(id: "sleep", backTitle: menu.title)
            spec.rows = menu.options.enumerated().map { at, option in
                .check(id: "sleep:\(at)", label: option.label, selected: option.selected)
            }
            return spec
        }
        let chosen = menu.options.first { $0.selected }?.label
        return SwiftlyMenuLevelSpec(id: "root", rows: [.value(id: "sleep", label: menu.title, value: chosen)])
    }
}

/// The small hint under the seek bar while the sleep timer runs: the moon glyph and the time left (counted down from the
/// core's end on its own clock); while the music is paused the core has no end, so the chosen option's words stand there.
struct SleepHint: View {
    let now: NowPlayingSource

    var body: some View {
        if now.sleep.choice != .off {
            // The clock ticks only while a countdown runs; paused (no end) the chosen words stand still, no timeline.
            if now.sleep.endsAt != nil {
                TimelineView(.periodic(from: .now, by: 1)) { _ in hint }
            } else {
                hint
            }
        }
    }

    private var hint: some View {
        HStack(spacing: 4) {   // token-lint: allow glyph to time
            Image(icon: "moon", size: 12)
            Text(verbatim: text)
                .monospacedDigit()
        }
        .foregroundStyle(Theme.accent)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "\(now.sleepMenu()?.title ?? ""), \(text)"))
    }

    private var text: String {
        if let end = now.sleep.endsAt {
            return PlayerClock.text((end - now.monoNow()).rounded(.up))
        }
        return now.sleepMenu()?.options.first { $0.selected }?.label ?? ""
    }
}
