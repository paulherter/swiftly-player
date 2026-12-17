import SwiftUI

/// Download row: what, how far, how big, and what you can press. Model-free: the thumbnail, the ring or arrow at the
/// end and the select mark come in as views; the two lines as strings. `tone` colours the second line (loading
/// accent, failed in the error colour, otherwise quiet). The tap, the selection mode and the live estimate stay in the
/// app's wrapper.
public struct SwiftlyDownloadRow<Thumb: View, Trailing: View>: View {
    public enum Tone: Sendable { case quiet, loading, failed }
    /// `phone` is the row of the touch apps; `mac` lays the label side out as one button (so a keyboard or VoiceOver
    /// reaches it) with the dim press look, and keeps the trailing control (the ring) outside that button.
    public enum Size: Sendable { case phone, mac }

    private let title: String
    private let line: String
    private let tone: Tone
    private let share: Double?
    private let mark: Image?
    private let marked: Bool
    private let size: Size
    private let tap: (() -> Void)?
    private let keyboardMark: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let thumb: Thumb
    private let trailing: Trailing

    public init(title: String, line: String, tone: Tone = .quiet, share: Double? = nil, mark: Image? = nil,
                marked: Bool = false, size: Size = .phone, tap: (() -> Void)? = nil, keyboardMark: Bool = false,
                @ViewBuilder thumb: () -> Thumb, @ViewBuilder trailing: () -> Trailing) {
        self.title = title
        self.line = line
        self.tone = tone
        self.share = share
        self.mark = mark
        self.marked = marked
        self.size = size
        self.tap = tap
        self.keyboardMark = keyboardMark
        self.thumb = thumb()
        self.trailing = trailing()
    }

    static func lineColor(_ tone: Tone) -> ColorToken {
        switch tone {
        case .quiet: SwiftlyTokens.Colors.textTertiary
        case .loading: SwiftlyTokens.Colors.accentSelection
        case .failed: SwiftlyTokens.Colors.stateError
        }
    }

    public var body: some View {
        if size == .mac {
            HStack(spacing: SwiftlyTokens.Spacing.lg) {
                Button { tap?() } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.lg) {
                        label
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(SwiftlyDimPressStyle(markShown: keyboardMark))
                .accessibilityLabel(Text(verbatim: title))
                .accessibilityValue(Text(verbatim: line))
                .accessibilityAddTraits(marked ? [.isButton, .isSelected] : .isButton)
                trailing
            }
            .padding(.vertical, SwiftlyTokens.Spacing.md)
            .padding(.horizontal, SwiftlyTokens.Spacing.railTitle)
            .contentShape(Rectangle())
        } else {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                label
                trailing
            }
            .padding(.vertical, SwiftlyTokens.Spacing.sm)
            .contentShape(Rectangle())
        }
    }

    private var label: some View {
        HStack(spacing: size == .mac ? SwiftlyTokens.Spacing.lg : SwiftlyTokens.Spacing.md) {
            if let mark {
                mark.partFont(SwiftlyTokens.TypeScale.headingCategory)
                    .foregroundStyle(marked ? SwiftlyTokens.Colors.accentSelection.color : SwiftlyTokens.Colors.textTertiary.color)
                    .accessibilityHidden(true)
                    // The circle comes in from the left and pushes the row ahead of it; a cross-fade with reduced motion.
                    .transition(size == .mac && !reduceMotion ? .move(edge: .leading).combined(with: .opacity) : .opacity)
            }
            thumb
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs / 2) {
                Text(verbatim: title).partText(SwiftlyTokens.TypeScale.labelRowTitle).lineLimit(1)
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                // Tabular digits: sizes and runtimes stand one under another and must not wander.
                Text(verbatim: line).partText(SwiftlyTokens.TypeScale.captionSmall).monospacedDigit().lineLimit(1)
                    .foregroundStyle(Self.lineColor(tone).color)
                if let share {
                    SwiftlyProgress(share, mode: .row).padding(.top, SwiftlyTokens.Spacing.xs)
                }
            }
            .frame(maxWidth: size == .mac ? nil : .infinity, alignment: .leading)
        }
    }
}
