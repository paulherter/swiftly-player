import SwiftUI

// The one close X of the player and its menus (the player's X and the menu's X sat at different places and
// "sehen auch total anders aus"). One part, one look: the 40 pt glass circle with the x glyph of the round player controls.
// Who places it puts it at the same screen position (player header and menu header share `playerTop` / `playerMenuSide`).

/// **The close X, once**: a round glass control (`SwiftlyPlayerCircle`) with the x glyph, the identifier `player.close`.
/// - `icon`: the app's icon set; `nil` takes the menu look's icons (the menus set them through the environment).
public struct SwiftlyCloseButton: View {
    public static let identifier = "player.close"
    @Environment(\.swiftlyMenuLook) private var look
    private let label: Text
    private let icon: SwiftlyPlayerIcon?
    private let action: () -> Void

    public init(label: Text, icon: SwiftlyPlayerIcon? = nil, action: @escaping () -> Void) {
        self.label = label; self.icon = icon; self.action = action
    }

    public var body: some View {
        let draw: SwiftlyPlayerIcon = icon ?? { name, size in look.icon(name, size) }
        SwiftlyPlayerCircle(symbol: "xmark", label: label, optical: 1.16, icon: draw, action: action)
            .accessibilityIdentifier(Self.identifier)
    }
}
