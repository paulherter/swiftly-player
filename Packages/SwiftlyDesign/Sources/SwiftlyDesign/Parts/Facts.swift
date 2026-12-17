import SwiftUI

// The facts line under a title: rating, age rating and the playback mark as one quiet text line. No boxes, no chips.
// Colour and size come from the tokens; the "ok" fact (Direct Play) takes the accent.

public struct SwiftlyFact: Identifiable {
    public enum Tone: Sendable { case quiet, ok, warning }
    public let id = UUID()
    public var glyph: Image?
    public var text: String
    public var tone: Tone
    public init(glyph: Image? = nil, text: String, tone: Tone = .quiet) {
        self.glyph = glyph
        self.text = text
        self.tone = tone
    }
}

public struct SwiftlyFactsLine: View {
    private let facts: [SwiftlyFact]
    /// Keeps the place of the last fact while it is not known yet (it is drawn invisible), so nothing moves when it arrives.
    private let reserved: String?

    public init(_ facts: [SwiftlyFact], reserving reserved: String? = nil) {
        self.facts = facts
        self.reserved = reserved
    }

    private func color(_ tone: SwiftlyFact.Tone) -> Color {
        switch tone {
        case .quiet: SwiftlyTokens.Colors.textTertiary.color
        case .ok: SwiftlyTokens.Colors.accentSelection.color
        case .warning: SwiftlyTokens.Colors.stateWarning.color
        }
    }

    @ViewBuilder private func factView(_ fact: SwiftlyFact) -> some View {
        HStack(spacing: SwiftlyPartsTheme.factsInnerGap) {
            if let glyph = fact.glyph {
                glyph.font(.system(size: SwiftlyPartsTheme.factsGlyph, weight: fact.tone == .ok ? .heavy : .regular))
                    .accessibilityHidden(true)
            }
            Text(verbatim: fact.text).partText(SwiftlyTokens.TypeScale.labelTile)
        }
        .foregroundStyle(color(fact.tone))
    }

    /// What VoiceOver reads for the whole line; a warning gets a word, so it is not only a colour.
    private var spoken: String {
        facts.map { $0.tone == .warning ? String(localized: "Hinweis") + ": " + $0.text : $0.text }.joined(separator: ", ")
    }

    public var body: some View {
        // One line while it fits; at large type the facts wrap onto further lines instead of being cut off.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: SwiftlyPartsTheme.factsGap) {
                ForEach(facts) { factView($0).lineLimit(1) }
                if let reserved {
                    Text(verbatim: reserved).partText(SwiftlyTokens.TypeScale.labelTile).lineLimit(1).hidden()
                }
                Spacer(minLength: 0)
            }
            SwiftlyFlowLayout(spacing: SwiftlyPartsTheme.factsGap, rowSpacing: SwiftlyPartsTheme.factsInnerGap) {
                ForEach(facts) { factView($0) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
    }
}

/// One line of the file facts: a quiet label at the left, the value right-aligned in tabular figures (resolutions, frame
/// rates and bitrates stand in a column). At least `Size.controlHeight - 8` tall so rows stay even with a one-line value.
public struct SwiftlyFactRow: View {
    private let label: Text
    private let value: String

    public init(label: Text, value: String) {
        self.label = label
        self.value = value
    }

    public var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: SwiftlyTokens.Spacing.md) {
            // The label keeps its width; a long value (a file name or path without gaps) shortens in the middle on two
            // lines instead of squeezing the label into a column of broken letters.
            label.foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
            Spacer(minLength: SwiftlyTokens.Spacing.sm)
            Text(value)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .multilineTextAlignment(.trailing)
                .lineLimit(2)
                .truncationMode(.middle)
        }
        .partFont(SwiftlyTokens.TypeScale.captionDefault)
        .monospacedDigit()
        .frame(minHeight: SwiftlyPartsTheme.factRowMin)
    }
}
