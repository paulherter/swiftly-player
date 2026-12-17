import SwiftUI

// The player's glass controls of frame A (v2 Design-Chat): a round one (hand over, close) and a pill with a name (Folgen,
// Untertitel & Ton, Einstellungen). All 40 high, every symbol 20 (`Size.playerGlyph`), glass only through `swiftlyGlass`:
// no shadow of their own. Closed shapes come filled (`.fill` names), open line symbols keep the stroke of the icon set.

/// Reports the press to the glass: the pressed overlay and the press scale of the one glass.
private struct PlayerGlassPress<S: InsettableShape>: ButtonStyle {
    let shape: S
    func makeBody(configuration: Configuration) -> some View {
        #if os(tvOS)
        Focused(configuration: configuration, shape: shape)
        #else
        configuration.label
            .swiftlyGlass(.knopf, in: shape, pressed: configuration.isPressed)
            .animation(configuration.isPressed ? SwiftlyMotion.instant : SwiftlyMotion.press, value: configuration.isPressed)
        #endif
    }

    #if os(tvOS)
    /// Apple TV: the glass, and under the remote's focus the white surface of the TV's menus with the words dark on it.
    private struct Focused: View {
        let configuration: Configuration
        let shape: S
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        var body: some View {
            configuration.label
                .colorMultiply(focused ? Color(white: 0.08) : .white)
                .background { shape.fill(Color.white).opacity(focused ? 1 : 0) }
                .swiftlyGlass(.knopf, in: shape, pressed: configuration.isPressed)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.instant, reduceMotion: reduceMotion), value: focused)
        }
    }
    #endif
}

/// A round glass control, 40 x 40.
public struct SwiftlyPlayerCircle: View {
    private let symbol: String
    private let label: Text
    private let optical: CGFloat
    private let icon: SwiftlyPlayerIcon
    private let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    public init(symbol: String, label: Text, optical: CGFloat = 1, icon: @escaping SwiftlyPlayerIcon, action: @escaping () -> Void) {
        self.symbol = symbol; self.label = label; self.optical = optical; self.icon = icon; self.action = action
    }

    public var body: some View {
        let side = SwiftlyTokens.Size.playerGlass
        let glyph = SwiftlyTokens.Size.playerGlyph
        Button(action: action) {
            icon(symbol, glyph)
                .font(.system(size: glyph, weight: .medium))
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .scaleEffect(optical)
                .frame(width: glyph, height: glyph)
                .frame(width: side, height: side)
                .contentShape(Circle())
        }
        .buttonStyle(PlayerGlassPress(shape: Circle()))
        .opacity(enabled ? 1 : 0.35)
        .accessibilityLabel(label)
    }
}

/// A glass pill with the symbol and its name, 40 high (36 on the iPhone).
public struct SwiftlyPlayerPill: View {
    private let symbol: String
    private let title: Text
    private let optical: CGFloat
    private let icon: SwiftlyPlayerIcon
    private let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    public init(symbol: String, title: Text, optical: CGFloat = 1, icon: @escaping SwiftlyPlayerIcon, action: @escaping () -> Void) {
        self.symbol = symbol; self.title = title; self.optical = optical; self.icon = icon; self.action = action
    }

    /// The iPhone's pills are smaller than the round controls (the buttons at the bottom "viel zu groß").
    public static var compact: Bool {
        #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .phone
        #else
        false
        #endif
    }

    /// The iPhone's small pill, on Apple TV at ten-feet size (twice the phone's: 56 pt, the TV's chip height). The iPad keeps
    /// the round controls' size.
    static var small: Bool {
        #if os(tvOS)
        true
        #else
        compact
        #endif
    }

    /// The pill's height on this device: the row that holds the pills is exactly this high.
    public static var height: CGFloat { (small ? SwiftlyPending.playerPillHeight : SwiftlyTokens.Size.playerGlass) * SwiftlyPending.sheetTV }

    private var compact: Bool { Self.small }

    public var body: some View {
        let glyph = (compact ? SwiftlyPending.playerPillGlyph : SwiftlyTokens.Size.playerGlyph) * SwiftlyPending.sheetTV
        let type = compact ? SwiftlyTokens.TypeScale.labelTile : SwiftlyTokens.TypeScale.labelChip
        let scale = Double(SwiftlyPending.sheetTV)
        let height = Self.height
        Button(action: action) {
            HStack(spacing: SwiftlyPending.playerControlGap) {
                icon(symbol, glyph)
                    .font(.system(size: glyph, weight: .medium))
                    .scaleEffect(optical)
                    .frame(width: glyph, height: glyph)
                title
                    .partFont(TypeToken(size: Double(type.size) * scale, weight: type.weight, tracking: Double(type.tracking),
                                        lineHeight: Double(type.lineHeight) * scale))
                    .lineLimit(1)
            }
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color.opacity(SwiftlyPending.playerPillOpacity))
            .padding(.leading, (compact ? 12 : 14) * SwiftlyPending.sheetTV)
            .padding(.trailing, (compact ? 14 : 16) * SwiftlyPending.sheetTV)
            .frame(height: height)
            .contentShape(Capsule())
        }
        .buttonStyle(PlayerGlassPress(shape: Capsule()))
        // A 40 high control: its type stops at the cap like the other fixed-height parts (Q4: the buttons grew with the system size).
        .swiftlyFixedHeightType()
        .opacity(enabled ? 1 : 0.35)
    }
}
