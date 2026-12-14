import Foundation
import func SwiftlyCore.clockTextInLanguage

/// A clock time ("22:41" or "10:41 PM") in the hour style of the app's language, from the core's one rule
/// (`clockTextInLanguage`). The device's own 12/24-hour setting does not decide; the language chosen in the app does.
enum AppClock {
    static func text(_ date: Date, zone: TimeZone = .current) -> String {
        clockTextInLanguage(epoch: date.timeIntervalSince1970,
                            utcOffset: Int64(zone.secondsFromGMT(for: date)),
                            language: AppCore.language)
    }
}
