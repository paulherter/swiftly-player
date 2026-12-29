import SwiftUI

/// Heading above a row of tiles (heading.rail), with an optional quiet link word at the right edge (label.link).
/// Model-free: the two texts and their colours go in. The link is only a drawing: the caller wraps the header in the
/// control that opens the full list, so the whole row is the tap area. The row is 28 pt (the rails' height is computed
/// from it), so the tap area reaches above and below it until it is at least `minTarget` (44 pt) high.
public struct SwiftlyRailHeader: View {
    private let title: Text
    private let link: Text?
    private let linkLabel: Text?
    private let titleColor: Color
    private let linkColor: Color
    @Environment(\.dynamicTypeSize) private var typeSize

    public init(title: Text, link: Text? = nil, linkLabel: Text? = nil, titleColor: Color, linkColor: Color) {
        self.title = title
        self.link = link
        self.linkLabel = linkLabel
        self.titleColor = titleColor
        self.linkColor = linkColor
    }

    // Pure rules, apart from the view so a test can read them.
    /// On the Apple TV the heading is 38 semibold, Apple's TV section step (element-28 Änderungen 2: 44 bold read
    /// loud, like Google TV); tracking and line height scale with it from the section heading.
    static var titleToken: TypeToken {
        #if os(tvOS)
        SwiftlyPartsTheme.tvType(SwiftlyTokens.TypeScale.headingRail)
        #else
        SwiftlyTokens.TypeScale.headingRail
        #endif
    }
    static var linkToken: TypeToken { SwiftlyTokens.TypeScale.labelLink }
    /// The row with a link keeps a minimum height: the rails' height is computed from it.
    static func minHeight(hasLink: Bool) -> CGFloat? { hasLink ? SwiftlyRailTheme.linkRowHeight : nil }

    /// Height the row takes in the layout.
    static func layoutHeight(hasLink: Bool) -> CGFloat { minHeight(hasLink: hasLink) ?? titleToken.lineHeight }
    /// How far the tap area reaches above and below the row.
    static func touchExtra(hasLink: Bool) -> CGFloat {
        #if os(tvOS)
        0  // the focus engine, not a finger: no reach beyond the row
        #else
        max(0, (SwiftlyPartsTheme.minTarget - layoutHeight(hasLink: hasLink)) / 2)
        #endif
    }
    /// The height of the tap area.
    static func touchHeight(hasLink: Bool) -> CGFloat { layoutHeight(hasLink: hasLink) + 2 * touchExtra(hasLink: hasLink) }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        let extra = Self.touchExtra(hasLink: link != nil)
        return HStack(spacing: SwiftlyTokens.Spacing.md) {
            title
                .partText(Self.titleToken)
                .lineLimit(1)
                // Large type: the row keeps its height, so a heading that no longer fits gets a little smaller before it is cut off.
                .minimumScaleFactor(typeSize > .xxLarge ? 0.8 : 1)
                .truncationMode(.tail)
                .foregroundStyle(titleColor)
            if let link {
                Spacer(minLength: 0)
                link
                    .partText(Self.linkToken)
                    .foregroundStyle(linkColor)
                    .lineLimit(1)
                    .accessibilityLabel(linkLabel ?? link)
            }
        }
        .frame(minHeight: Self.minHeight(hasLink: link != nil))
        // Reach out for the tap area, then take the reach back from the layout: the row keeps its height.
        .padding(.vertical, extra)
        .contentShape(Rectangle())
        .padding(.vertical, -extra)
    }
}

/// Values the rail header needs that no design token names yet.
public enum SwiftlyRailTheme {
    /// Height of the heading row when it carries a link.
    public static let linkRowHeight: CGFloat = 28
    /// The Apple TV heading size (Apple's TV section step).
    /// `heading.rail` one TV step up (20 × 1.5), the iPad's heading at the TV size (WERTE.md).
    public static let tvTitleSize: CGFloat = SwiftlyTokens.TypeScale.headingRail.size * SwiftlyPartsTheme.tvTypeStep
}
