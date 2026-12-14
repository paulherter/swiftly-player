import Foundation

/// What the player's time row would otherwise recompute on every tick (and every frame while scrubbing): the end-time
/// text (Calendar + date formatting), the widest end text and the notch positions. Not observed: it only remembers.
final class TimeRowMemo {
    private var endMinute = Int.min
    private var endText = ""
    private var widestKey = ""
    private var widestText = ""
    private var notchMarks: [Double] = []
    private var notchUntil = Double.nan
    private var notchValues: [CGFloat] = []
    private(set) var endFormats = 0
    private(set) var notchBuilds = 0

    /// "Endet um 21:07": changes once a minute, so it is formatted once a minute.
    func endsAt(now: Date, rest: Double, format: (Date) -> String) -> String {
        let end = now.addingTimeInterval(rest)
        let minute = Int(end.timeIntervalSince1970 / 60)
        if minute != endMinute {
            endMinute = minute
            endText = format(end)
            endFormats += 1
        }
        return endText
    }

    /// Widest end text; depends on locale and clock format only, not on the duration.
    func widestEnd(key: String, build: () -> String) -> String {
        if key != widestKey { widestKey = key; widestText = build() }
        return widestText
    }

    /// Section marks as positions on the bar; rebuilt only when the marks or the length change.
    func notches(marks: [Double], until: Double) -> [CGFloat] {
        if marks != notchMarks || until != notchUntil {
            notchMarks = marks
            notchUntil = until
            notchValues = marks.map { CGFloat($0 / until) }.filter { $0 > 0.01 && $0 < 0.99 }
            notchBuilds += 1
        }
        return notchValues
    }
}
