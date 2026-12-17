import SwiftUI

/// **The round button beside the mini player** (Music, iPhone: Suche next to the pill, ). A member of the mini
/// player family: the same height as the capsule and the same glass (`MiniGlass`, blur, `glass.player`, hairline edge,
/// the capsule's press), so the two read as one row. It stands in the same place when no pill shows.
/// The glyph arrives from the caller (the platform's icon set); `selected` paints it in the accent.
public struct SwiftlyMiniSideButton: View {
    private let glyph: Image
    private let label: Text
    private let selected: Bool
    private let accent: Color
    private let action: () -> Void

    /// The button's side: the capsule's height.
    public static var side: CGFloat { SwiftlyMiniTheme.height }

    public init(glyph: Image, label: Text, selected: Bool = false,
                accent: Color, action: @escaping () -> Void) {
        self.glyph = glyph
        self.label = label
        self.selected = selected
        self.accent = accent
        self.action = action
    }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        Button(action: action) {
            glyph
                .partFont(SwiftlyMiniTheme.glyph)
                .foregroundStyle(selected ? accent : SwiftlyTokens.Colors.textPrimary.color)
                .frame(width: Self.side, height: Self.side)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .modifier(MiniGlass(shape: Circle()))
        .accessibilityLabel(label)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
