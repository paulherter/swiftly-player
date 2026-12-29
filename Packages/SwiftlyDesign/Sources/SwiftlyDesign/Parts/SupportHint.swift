import SwiftUI

/// Sizes of the support hint and the support row.
public enum SwiftlySupportHintMetric {
    public static let heightWide: CGFloat = 96
    public static let heightNarrow: CGFloat = 146
    static let button = TypeToken(size: 14, weight: .semibold, tracking: 0, lineHeight: 17)
    static let title = TypeToken(size: 16, weight: .semibold, tracking: 0, lineHeight: 20)
    static let text = TypeToken(size: 14, weight: .regular, tracking: 0, lineHeight: 19)
    static let rowTitle = TypeToken(size: 17, weight: .medium, tracking: 0, lineHeight: 21)
    static let rowText = TypeToken(size: 13, weight: .regular, tracking: 0, lineHeight: 16)
}

/// **The support hint on the home page**: Swiftly is free, supporting it is a choice, and the icons that come with it rise
/// out of the card's lower edge. The whole card opens the page, the X puts it away. A phone stacks it, a wide page lays it
/// in one line. A part of its own: `SwiftlyNotice` stays the card for requests.
public struct SwiftlySupportHint: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let title: Text, text: Text, button: Text, closeLabel: Text
    private let icons: [Image]
    private let closeGlyph: Image
    private let wide: Bool
    private let open: () -> Void
    private let close: () -> Void
    @State private var hovering = false

    public init(title: Text, text: Text, button: Text, icons: [Image], closeGlyph: Image, closeLabel: Text, wide: Bool,
                open: @escaping () -> Void, close: @escaping () -> Void) {
        self.title = title; self.text = text; self.button = button; self.icons = icons; self.closeGlyph = closeGlyph
        self.closeLabel = closeLabel; self.wide = wide; self.open = open; self.close = close
    }

    /// Large text needs the card's whole width, so the icons and the one-line form give way.
    private var large: Bool { typeSize.isAccessibilitySize }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyCorner.area, style: .continuous)
        ZStack(alignment: .topTrailing) {
            Button(action: open) {
                Group { if wide && !large { line } else { stack } }
                    .background(SwiftlyTokens.Colors.surfaceGroup.color)
                    .clipShape(shape)
                    .overlay { shape.strokeBorder(SwiftlyTokens.Colors.borderHairline.color, lineWidth: 0.5) }
                    .contentShape(shape)
            }
            .buttonStyle(SwiftlySupportPressStyle(shrinks: false))
            #if !os(tvOS)
            .onHover { hovering = $0 }
            #endif
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(title + Text(verbatim: ". ") + text)
            .accessibilityHint(button)
            .accessibilityAddTraits(.isButton)
            closeButton
        }
        .environment(\.swiftlyTextScales, true)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 3) {
            title.partText(SwiftlySupportHintMetric.title).foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            text.partText(SwiftlySupportHintMetric.text).foregroundStyle(SwiftlyTokens.Colors.textSecondary.color).lineSpacing(1.5)
        }
        .multilineTextAlignment(.leading)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func label(height: CGFloat, side: CGFloat, corner: CGFloat) -> some View {
        button.partText(SwiftlySupportHintMetric.button)
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .lineLimit(1)
            .padding(.horizontal, side)
            .frame(minHeight: height)
            .background(.white.opacity(hovering ? 0.17 : 0.11), in: RoundedRectangle(cornerRadius: corner, style: .continuous))
            .animation(SwiftlyMotion.hover, value: hovering)
    }

    private var line: some View {
        HStack(spacing: 20) {
            SwiftlyIconFan(icons: icons, place: .edge, wide: true, open: hovering)
            words.frame(maxWidth: .infinity, alignment: .leading)
            label(height: 36, side: 16, corner: 12)
        }
        .padding(.leading, 6)
        .padding(.trailing, 14 + 36 + 20)
        .frame(minHeight: SwiftlySupportHintMetric.heightWide)
    }

    private var stack: some View {
        VStack(alignment: .leading, spacing: 0) {
            words.padding(.trailing, 26)
            Spacer(minLength: 12)
            label(height: 40, side: 18, corner: 14)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 16)
        .frame(maxWidth: .infinity, minHeight: SwiftlySupportHintMetric.heightNarrow, alignment: .topLeading)
        .background(alignment: .bottomTrailing) {
            if !large { SwiftlyIconFan(icons: icons, place: .edge, open: hovering) }
        }
    }

    private var closeButton: some View {
        // 44 points under a finger; in the wide card the X stands on the line's middle.
        Button(action: close) {
            closeGlyph
                .partFont(SwiftlyLookType.glyph(14, weight: .semibold))
                .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlySupportPressStyle())
        .accessibilityLabel(closeLabel)
        .padding(wide && !large ? .init(top: 26, leading: 0, bottom: 0, trailing: 10)
                                : .init(top: 4, leading: 0, bottom: 0, trailing: 4))
    }
}

/// **The row "Support Swiftly"** in a profile or a list: the centred fan, two lines, the way on. The caller gives the card
/// around it and the button.
public struct SwiftlySupportRow: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    private let title: Text, text: Text
    private let icons: [Image]
    private let chevron: Image

    public init(title: Text, text: Text, icons: [Image], chevron: Image) {
        self.title = title; self.text = text; self.icons = icons; self.chevron = chevron
    }

    public var body: some View {
        HStack(spacing: 10) {
            // In a narrow column the fan gets smaller, then the icons give way before a word breaks.
            ViewThatFits(in: .horizontal) {
                if !typeSize.isAccessibilitySize {
                    HStack(spacing: 10) { SwiftlyIconFan(icons: icons, place: .centred); words(1) }
                }
                if !typeSize.isAccessibilitySize { HStack(spacing: 6) { smallFan; words(1) } }
                words(1).padding(.leading, 16)
                words(3).padding(.leading, 16)
            }
            Spacer(minLength: 0)
            chevron
                .partFont(SwiftlyLookType.glyph(14, weight: .semibold))
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .accessibilityHidden(true)
        }
        .padding(.leading, 4)
        .padding(.trailing, 20)
        .padding(.vertical, 12)
        .frame(minHeight: 76)
        .contentShape(Rectangle())
        .environment(\.swiftlyTextScales, true)
    }

    /// The same fan for a column beside a page: with 0.6 it still fits the 308 points of the iPad profile's list.
    private var smallFan: some View {
        let room = SwiftlyIconFanMetric.room(.centred, wide: false), share: CGFloat = 0.6
        return SwiftlyIconFan(icons: icons, place: .centred).scaleEffect(share).frame(width: room.width * share, height: room.height * share)
    }

    private func words(_ lines: Int) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            title.partText(SwiftlySupportHintMetric.rowTitle).foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            text.partText(SwiftlySupportHintMetric.rowText).foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
        }
        .lineLimit(lines)
        .multilineTextAlignment(.leading)
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// The press of the support parts: 0.97 under a finger, a little darker on the Mac.
struct SwiftlySupportPressStyle: ButtonStyle {
    /// The size under a finger.
    static let pressed: CGFloat = 0.97
    var shrinks = true
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .scaleEffect(shrinks ? SwiftlyMotion.pressScale(Self.pressed, pressed: pressed, reduceMotion: reduceMotion) : 1)
            .opacity(pressed && (reduceMotion || !shrinks) ? 0.85 : 1)
            .swiftlyMacLight(pressed: pressed)
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion), value: pressed)
    }
}
