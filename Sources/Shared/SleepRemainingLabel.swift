import SwiftUI
import SwiftlyDesign
import func SwiftlyCore.playerSleepRemainingText

/// "noch 14 Min." under the sleep timer choices.
///
/// **Display only.** The core holds the deadline as a fixed point in time (`sleepDeadlineMs`) and words the text
/// (`playerSleepRemainingText`); this view only re-reads the clock once per second while it is on screen. It decides
/// nothing and fires nothing: no timer of the shell's own (see `Werkzeuge/lint-shell-timers.py`).
struct SleepRemainingLabel: View {
    let deadlineMs: Int64?

    var body: some View {
        if let deadlineMs {
            TimelineView(.periodic(from: .now, by: 1)) { context in
                let nowMs = Int64(context.date.timeIntervalSince1970 * 1000)
                if let text = playerSleepRemainingText(deadlineMs: deadlineMs, nowMs: nowMs) {
                    Text(text)
                        .font(.appScaled(size: SwiftlyTokens.TypeScale.captionDefault.size, relativeTo: .footnote).monospacedDigit())
                        .foregroundStyle(.secondary)
                        .contentTransition(.numericText())
                        .accessibilityLabel(text)
                }
            }
        }
    }
}
