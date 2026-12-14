import Foundation
import SwiftlyMusicCore

/// The words and small formats of the settings pages that phone and Mac share (Equalizer, Smart Downloads, Überblenden).
enum MusicSettingsWords {
    static func preset(_ preset: EqPreset) -> String {
        switch preset {
        case .off: String(localized: "Aus")
        case .bass: String(localized: "Bass")
        case .treble: String(localized: "Höhen")
        case .vocal: String(localized: "Stimme")
        case .acoustic: String(localized: "Akustik")
        case .electronic: String(localized: "Elektronisch")
        case .headphones: String(localized: "Kopfhörer")
        case .custom: String(localized: "Eigene")
        }
    }

    /// "+3", "-3" with a real minus sign, "0".
    static func signed(_ db: Int) -> String {
        db > 0 ? "+\(db)" : db < 0 ? "\u{2212}\(-db)" : "0"
    }

    /// 31 Hz ... 16 kHz on the labels: "31", "62", "125", "1k", "16k".
    static func shortFrequency(_ hertz: Float) -> String {
        hertz >= 1000 ? "\(Int(hertz / 1000))k" : "\(Int(hertz))"
    }

    /// "31 Hz", "1 kHz" for VoiceOver.
    static func spokenFrequency(_ hertz: Float) -> String {
        hertz >= 1000 ? "\(Int(hertz / 1000)) kHz" : "\(Int(hertz)) Hz"
    }

    /// "Aus" or "5 Sek.".
    static func fade(_ seconds: Int) -> String {
        seconds == 0 ? String(localized: "Aus") : String(localized: "\(seconds) Sek.")
    }

    /// Decimal like the budget ("5 GB" is 5 000 000 000 bytes).
    static func size(_ bytes: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(clamping: bytes), countStyle: .decimal)
    }

    static func symbol(_ state: SmartDownloadsState) -> String {
        switch state {
        case .off: "arrow.down.circle"
        case .planning: "arrow.triangle.2.circlepath"
        case .downloading: "arrow.down.circle"
        case .upToDate: "checkmark.circle"
        case .pausedNoWifi: "wifi.slash"
        case .pausedLowDisk: "internaldrive"
        case .error: "exclamationmark.circle"
        }
    }

    static func symbol(_ kind: SmartKind) -> String {
        switch kind {
        case .favourites: "heart"
        case .recent: "clock.arrow.circlepath"
        case .frequent: "arrow.triangle.2.circlepath"
        case .new: "sparkle"
        }
    }
}
