import Foundation
import JellyfinKit

/// The words under a "Gesehen von" avatar, shared by all four Apple platforms so the
/// label reads the same everywhere: "2 × · gestern".
extension Watcher {
    /// One formatter for every caption (building one per row is a measurable cost in a scrolling list).
    nonisolated(unsafe) private static let relative: RelativeDateTimeFormatter = {
        let f = RelativeDateTimeFormatter()
        f.dateTimeStyle = .named
        f.unitsStyle = .full
        return f
    }()

    var caption: String {
        var parts: [String] = []
        if playCount > 1 { parts.append("\(playCount) ×") }
        if let progressText { parts.append(progressText) }
        if let lastWatched {
            parts.append(Self.relative.localizedString(for: lastWatched, relativeTo: Date()))
        }
        return parts.joined(separator: " · ")
    }

    /// The TV's extra line under the row, in words: "demo · 2-mal gesehen · 55 % · vor 11 Monaten". "2 ×" directly
    /// before "·" read like a typo there; the short caption stays for the narrow places.
    var line: String {
        var parts = [name]
        if playCount > 1 { parts.append(String(format: String(localized: "%lld-mal gesehen"), playCount)) }
        let rest = caption.components(separatedBy: " · ").filter { !$0.hasSuffix(" ×") }
        parts.append(contentsOf: rest.filter { !$0.isEmpty })
        return parts.joined(separator: " · ")
    }

    /// For VoiceOver and tooltips: the name, then the caption.
    var spoken: String { caption.isEmpty ? name : "\(name), \(caption)" }

    var initial: String { name.first.map { String($0).uppercased() } ?? "?" }
}
