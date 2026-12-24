import SwiftUI

/// Tab row with a white line under the open entry; the line glides to the tapped tab. Model-free: ready `Text`
/// labels, an optional chevron `Image` after the first label, a selection binding.
public struct SwiftlyPageTabs: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Namespace private var line
    /// The tab under a pointer (Mac, iPad trackpad): its word lifts one tone, nothing moves.
    @State private var hovered: Int?
    private let items: [Text]
    @Binding private var selected: Int
    private let chevron: Image?
    private let chevronShown: Bool
    private let chevronReserved: Bool
    private let chevronOpen: Bool
    private let hidden: Set<Int>
    private let firstHint: Text?
    private let onReselect: ((Int) -> Void)?

    /// - Parameters:
    ///   - chevronShown / chevronReserved: the chevron's width stays reserved while it is not shown, so tabs after it
    ///     do not move when it arrives.
    ///   - hidden: tabs that may still arrive. They keep width and gap from frame 1, drawn invisible and not tappable.
    ///   - firstHint: spoken hint of the first tab while its chevron is shown.
    public init(items: [Text], selected: Binding<Int>, chevron: Image? = nil, chevronShown: Bool = false,
                chevronReserved: Bool = false, chevronOpen: Bool = false, hidden: Set<Int> = [],
                firstHint: Text? = nil, onReselect: ((Int) -> Void)? = nil) {
        self.items = items
        _selected = selected
        self.chevron = chevron
        self.chevronShown = chevronShown
        self.chevronReserved = chevronReserved
        self.chevronOpen = chevronOpen
        self.hidden = hidden
        self.firstHint = firstHint
        self.onReselect = onReselect
    }

    // Pure rules.
    static let lineHeight: CGFloat = SwiftlyPartsTheme.tabLine
    /// Gaps tried in order; on a narrow screen the gap gives way, never the words.
    static let gaps: [CGFloat] = [SwiftlyTokens.Spacing.pageWide, SwiftlyPartsTheme.tabGapMiddle, SwiftlyTokens.Spacing.railTitle]
    static func tabLabelColor(active: Bool, hovered: Bool = false) -> ColorToken {
        active ? SwiftlyTokens.Colors.textPrimary : (hovered ? SwiftlyTokens.Colors.textSecondary : SwiftlyTokens.Colors.textTertiary)
    }
    /// Height of one tab's touch target: label line, space under it, and the reach above it.
    static var hitHeight: CGFloat {
        SwiftlyTokens.TypeScale.labelButton.lineHeight + SwiftlyPartsTheme.tabBottom + SwiftlyPartsTheme.tabTouchReach
    }
    static func isTappable(_ index: Int, hidden: Set<Int>) -> Bool { !hidden.contains(index) }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        ViewThatFits(in: .horizontal) {
            tabs(gap: Self.gaps[0])
            tabs(gap: Self.gaps[1])
            tabs(gap: Self.gaps[2])
            // Last stage: even the tightest gap does not fit (a capped long season name plus "Extras" in a 1/3 window):
            // the row scrolls sideways, no word is cut or pushed out of reach.
            ScrollView(.horizontal, showsIndicators: false) { tabs(gap: Self.gaps[2]) }
                .fixedSize(horizontal: false, vertical: true)
        }
        .overlay(alignment: .bottom) {
            Rectangle().fill(SwiftlyTokens.Colors.borderHairline.color).frame(height: SwiftlyPartsTheme.tabHairline)
        }
    }

    private func tabs(gap: CGFloat) -> some View {
        HStack(spacing: gap) {
            ForEach(items.indices, id: \.self) { index in
                let active = index == selected
                Button {
                    if index == selected { onReselect?(index) }
                    else { withAnimation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion)) { selected = index } }
                } label: {
                    HStack(spacing: SwiftlyPartsTheme.tabChevronGap) {
                        // The first label (a server's season name) is capped and ends in "…"; the other words keep their width.
                        items[index]
                            .frame(maxWidth: index == 0 ? SwiftlyTokens.Size.tabFirstLabelMax : nil, alignment: .leading)
                        if index == 0, let chevron, chevronShown || chevronReserved {
                            chevron
                                .partFont(SwiftlyTokens.TypeScale.labelIndex)
                                .rotationEffect(.degrees(chevronOpen ? 180 : 0))
                                .opacity(chevronShown ? 1 : 0)
                                .animation(reduceMotion ? nil : SwiftlyMotion.quick, value: chevronShown)
                                .accessibilityHidden(!chevronShown)
                        }
                    }
                    // Every word keeps its own width from the first frame; one weight, so switching shifts nothing.
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                    .partText(SwiftlyTokens.TypeScale.labelButton)
                    .foregroundStyle(Self.tabLabelColor(active: active, hovered: hovered == index).color)
                    .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: hovered == index)
                    .padding(.bottom, SwiftlyPartsTheme.tabBottom)
                    .overlay(alignment: .bottom) {
                        if active {
                            Rectangle().fill(SwiftlyTokens.Colors.textPrimary.color).frame(height: Self.lineHeight)
                                .matchedGeometryEffect(id: "line", in: line)
                        }
                    }
                    .padding(.top, SwiftlyPartsTheme.tabTouchReach)
                    .contentShape(Rectangle())
                    .padding(.top, -SwiftlyPartsTheme.tabTouchReach)
                }
                .buttonStyle(.swiftlyPress(.mini))
                .pointerHover { inside in
                    if inside { hovered = index } else if hovered == index { hovered = nil }
                }
                .opacity(Self.isTappable(index, hidden: hidden) ? 1 : 0)
                .allowsHitTesting(Self.isTappable(index, hidden: hidden))
                .accessibilityHidden(!Self.isTappable(index, hidden: hidden))
                .accessibilityAddTraits(active ? [.isButton, .isSelected] : .isButton)
                .accessibilityHint(index == 0 && chevronShown ? (firstHint ?? Text(verbatim: "")) : Text(verbatim: ""))
            }
            Spacer(minLength: 0)
        }
    }
}


#if os(tvOS)
/// Apple TV: the focused tab sits on a soft light capsule and lifts a little; at rest it is the plain label.
public struct SwiftlyTVTabStyle: ButtonStyle {
    public init() {}
    public func makeBody(configuration: Configuration) -> some View { Face(configuration: configuration) }
    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        var body: some View {
            configuration.label
                .padding(.horizontal, SwiftlyTokens.Spacing.md)
                .background(Capsule().fill(SwiftlyTokens.Colors.baseWhite.color.opacity(focused ? SwiftlyPartsTheme.tvButtonRest * 2 : 0)))
                .scaleEffect(focused ? SwiftlyPartsTheme.tvButtonFocusScale : 1)
                .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: focused)
        }
    }
}
#endif
