import SwiftUI

/// A text-only glass pill, 40 high, for a quiet action on a picture ("Nicht mehr fragen" under "Wer schaut?").
/// Same glass and press as the player's pills; the glass comes only from `swiftlyGlass`.
public struct SwiftlyGlassTextButton: View {
    private let title: Text
    private let action: () -> Void

    public init(_ title: Text, action: @escaping () -> Void) {
        self.title = title; self.action = action
    }

    public var body: some View {
        Button(action: action) {
            title
                .partFont(SwiftlyTokens.TypeScale.labelRowTitle)
                .lineLimit(1)
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                .frame(height: SwiftlyTokens.Size.playerGlass)
                .contentShape(Capsule())
        }
        .buttonStyle(GlassTextPress())
    }
}

private struct GlassTextPress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .swiftlyGlass(.knopf, in: Capsule(), pressed: configuration.isPressed)
            .animation(configuration.isPressed ? SwiftlyMotion.instant : SwiftlyMotion.press, value: configuration.isPressed)
    }
}
