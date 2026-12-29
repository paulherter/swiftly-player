import SwiftUI

// One notice family ("Hinweis"). A card that tells you one thing and offers one way on (a request has arrived), and the
// quiet line that says the server does not answer (offline). Surface, radius, type, the close button and its reach are
// written once; a page never draws a notice itself. Model-free: texts and glyphs in, taps out.

/// What the notice is.
public enum SwiftlyNoticeMode: Sendable, Equatable {
    /// A card: picture, one line, one quiet action, a close button.
    case card
    /// One quiet line with a small glyph (no connection). Draws no surface, takes no tap.
    case line
}

/// Sizes of the card that other layouts depend on (the placeholder in the size of the real card).
public enum SwiftlyNoticeMetric {
    /// The picture of the card (a poster at two to three).
    public static let picture = CGSize(width: SwiftlyTokens.Size.noticeCoverW, height: SwiftlyTokens.Size.noticeCoverH)
    /// Padding inside the card.
    public static let padding = SwiftlyTokens.Spacing.md
    /// The close button's field: the hit area, drawn small in its corner.
    public static let closeField = SwiftlyTokens.Size.controlHeight
    public static let closeGlyph = SwiftlyTokens.Spacing.lg - SwiftlyTokens.Spacing.xs
    public static let lineGlyph = SwiftlyTokens.Spacing.lg - 1
}

/// A notice. Two ways to make one: `init(card:…)` and `init(line:…)`.
public struct SwiftlyNotice: View {
    @Environment(\.swiftlyTypeface) private var typeface
    private let device = SwiftlyDevice.current

    private let mode: SwiftlyNoticeMode
    private let title: String
    private let caption: LocalizedStringKey?
    private let badge: Int?
    private let picture: AnyView?
    private let glyph: Image?
    private let actionTitle: LocalizedStringKey?
    private let actionGlyph: Image?
    private let action: (() -> Void)?
    private let actionLoading: Bool
    private let closeGlyph: Image?
    private let closeLabel: LocalizedStringKey
    private let close: (() -> Void)?
    /// A tap on the card itself (picture and texts). It stands beside the two buttons, never around them: an accessibility
    /// activation of a button inside such an area reached the area instead.
    private let tap: (() -> Void)?
    private let tapValue: String

    /// The card.
    /// - Parameters:
    ///   - title: the line (server text, shown as it is).
    ///   - caption: a small word under the line.
    ///   - badge: how many cards a closed stack holds (front card only).
    ///   - picture: the poster, already clipped to nothing; the card rounds it.
    ///   - actionLoading: the action runs: a spinner stands for its word, no second tap.
    ///   - hasPicture: `false` when the title has no poster: the slot collapses, the text starts at the card's padding.
    public init<Picture: View>(card title: String, caption: LocalizedStringKey? = nil, badge: Int? = nil,
                               hasPicture: Bool = true,
                               @ViewBuilder picture: () -> Picture,
                               actionTitle: LocalizedStringKey, actionGlyph: Image? = nil, actionLoading: Bool = false, action: @escaping () -> Void,
                               closeGlyph: Image, closeLabel: LocalizedStringKey, close: @escaping () -> Void,
                               tapValue: String = "", tap: (() -> Void)? = nil) {
        self.mode = .card
        self.title = title
        self.caption = caption
        self.badge = badge
        self.picture = hasPicture ? AnyView(picture()) : nil
        self.glyph = nil
        self.actionTitle = actionTitle
        self.actionGlyph = actionGlyph
        self.action = action
        self.actionLoading = actionLoading
        self.closeGlyph = closeGlyph
        self.closeLabel = closeLabel
        self.close = close
        self.tap = tap
        self.tapValue = tapValue
    }

    /// The quiet line. `text` is a fixed word the app looks up, or a server text with `verbatim`.
    public init(line text: String, glyph: Image? = nil) {
        self.mode = .line
        self.title = text
        self.caption = nil
        self.badge = nil
        self.picture = nil
        self.glyph = glyph
        self.actionTitle = nil
        self.actionGlyph = nil
        self.action = nil
        self.actionLoading = false
        self.closeGlyph = nil
        self.closeLabel = ""
        self.close = nil
        self.tap = nil
        self.tapValue = ""
    }

    public var body: some View {
        Group {
            switch mode {
            case .card: card
            case .line: line
            }
        }
        .rowTypeface(typeface)
    }

    private var tv: Bool { device == .tv }
    private var scale: CGFloat { tv ? SwiftlyPartsTheme.tvScale : 1 }

    private var line: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            if let glyph {
                glyph
                    .partFont(SwiftlyTokens.TypeScale.captionDefault)
                    .accessibilityHidden(true)
            }
            Text(verbatim: title)
                .partText(SwiftlyTokens.TypeScale.captionDefault)
                .fixedSize(horizontal: false, vertical: true)
        }
        .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    private var card: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous)
        return HStack(alignment: .center, spacing: SwiftlyTokens.Spacing.md) {
            facts
            // The one way on stands at the card's trailing edge, under the close button, so the card is filled
            // across its width and stays as low as the picture (no third line for the button).
            if let actionTitle, let action {
                VStack(spacing: 0) {
                    Spacer(minLength: 0)
                    SwiftlyButton(actionTitle, glyph: actionGlyph,
                                  style: SwiftlyButtonStyle(.quiet, size: .compact, stretches: false, loading: actionLoading, typeface: typeface),
                                  action: action)
                }
                .fixedSize(horizontal: true, vertical: false)
            }
        }
        .padding(SwiftlyNoticeMetric.padding * scale)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SwiftlyTokens.Colors.surfaceControl.color, in: shape)
        .overlay(alignment: .topTrailing) {
            if let close, let closeGlyph {
                Button(action: close) {
                    closeGlyph
                        .partFont(SwiftlyTokens.TypeScale.labelGroup)
                        .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                        .frame(width: SwiftlyNoticeMetric.closeField, height: SwiftlyNoticeMetric.closeField)
                        .contentShape(Rectangle())
                }
                .buttonStyle(SwiftlyNoticeCloseStyle())
                .accessibilityLabel(Text(closeLabel))
            }
        }
        .contentShape(shape)
    }

    /// Picture and texts: what the card says, and the area its own tap covers.
    @ViewBuilder private var facts: some View {
        let row = HStack(alignment: .center, spacing: SwiftlyTokens.Spacing.md) {
            if let picture {
                picture
                    .frame(width: SwiftlyNoticeMetric.picture.width * scale, height: SwiftlyNoticeMetric.picture.height * scale)
                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                Text(verbatim: title)
                    .partText(SwiftlyTokens.TypeScale.labelNotice)
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
                if caption != nil || badge != nil { captionLine }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        if let tap {
            row
                .contentShape(Rectangle().inset(by: -SwiftlyNoticeMetric.padding * scale))
                .onTapGesture(perform: tap)
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isButton)
                .accessibilityValue(Text(verbatim: tapValue))
                .accessibilityAction(.default, tap)
        } else {
            row
        }
    }

    private var captionLine: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm - 2) {
            if let caption {
                Text(caption)
                    .partText(SwiftlyTokens.TypeScale.captionSmall)
                    .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
            }
            if let badge {
                Text(verbatim: badge.formatted())
                    .partText(SwiftlyTokens.TypeScale.labelMeta)
                    .monospacedDigit()
                    .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                    .padding(.horizontal, SwiftlyTokens.Size.noticePadH)
                    .padding(.vertical, SwiftlyTokens.Size.noticePadV)
                    .background(SwiftlyTokens.Colors.surfaceRaised.color, in: Capsule())
            }
        }
    }
}

/// The close button dims while pressed, like the quiet button.
private struct SwiftlyNoticeCloseStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? Double(SwiftlyTokens.State.pressedDim) : 1)
    }
}
