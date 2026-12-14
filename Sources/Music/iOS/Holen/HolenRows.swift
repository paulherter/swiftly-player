import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

// The phone's row and section heading of the Holen parts (the shared parts are in `Sources/Music/Shared/HolenParts.swift`).

/// One thing outside the library as a row: cover, title, a quiet line (or the words of its state) and the ring.
/// The row opens its page; the ring starts and stops the fetch.
struct HolenRow: View {
    let key: String
    let title: String
    let line: String?
    let imageUrl: String?
    var compact = false
    let open: () -> Void
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let side = compact ? LibraryMetric.songCover : LibraryMetric.rowCover
        let words = HolenWords.line(for: key, in: dropped)
        HStack(spacing: 0) {
            Button(action: open) {
                HStack(spacing: 12) {   // token-lint: allow draft 8 row gap
                    DnCover(url: imageUrl, side: side)
                    VStack(alignment: .leading, spacing: 2) {   // token-lint: allow draft 8 title to line
                        Text(verbatim: title)
                            .growing(Theme.bodyLargeStep)
                            .foregroundStyle(Theme.font)
                            .lineLimit(1)
                        if let text = words?.text ?? line {
                            Text(verbatim: text)
                                .growing(Theme.captionDefaultStep)
                                .foregroundStyle(words?.tone.colour ?? Theme.fontQuiet)
                                .lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.leading, Theme.edgeSpacing)
                .frame(minHeight: compact ? LibraryMetric.songHeight : LibraryMetric.rowHeight)
                .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
            HolenRing(key: key)
                .padding(.trailing, 8)   // token-lint: allow draft 9 ring box, right padding 8
        }
        .accessibilityElement(children: .contain)
    }
}

/// A section heading with an optional pill on the right ("Alle holen").
struct HolenHeading: View {
    let title: String
    var pill: String?
    var pillAction: () -> Void = {}

    var body: some View {
        HStack(alignment: .center, spacing: 12) {   // token-lint: allow title to pill
            Text(verbatim: title)
                .font(Theme.rail)
                .tracking(Theme.lockSection)
                .foregroundStyle(Theme.font)
                .lineLimit(1)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            if let pill {
                Button(action: pillAction) {
                    Text(verbatim: pill)
                        .growing(Theme.labelPillStep)
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 12)   // token-lint: allow draft 9 pill inset
                        .frame(height: 32)          // token-lint: allow draft 9 pill height
                        .background(Theme.area, in: Capsule())
                        .frame(minHeight: 44)       // token-lint: allow hit target
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
            }
        }
        .padding(.horizontal, Theme.edgeSpacing)
    }
}
