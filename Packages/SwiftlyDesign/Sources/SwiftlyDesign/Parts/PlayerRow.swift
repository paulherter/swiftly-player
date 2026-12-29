import SwiftUI

// The player's glass controls of frame A (the player menu design): a round one (hand over, close) and a pill with a name (Folgen,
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
                .colorMultiply(focused ? Color.swiftlyGrey(SwiftlyTokens.State.focusInkGrey) : .white)
                .background { shape.fill(SwiftlyPartsTheme.tvFocusWhite).opacity(focused ? 1 : 0) }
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
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                .scaleEffect(optical)
                .frame(width: glyph, height: glyph)
                .frame(width: side, height: side)
                .contentShape(Circle())
        }
        .buttonStyle(PlayerGlassPress(shape: Circle()))
        .swiftlyFade(enabled ? 1 : 0.35)
        // A button that joins or leaves its row.
        .transition(.swiftlyFade)
        .accessibilityLabel(label)
    }
}

extension EnvironmentValues {
    /// The player's pills in the iPhone's size: a narrow iPad window has the iPhone's width, and the larger ones lost their words.
    @Entry public var swiftlyPlayerPillsCompact: Bool = false
}

/// A glass pill with the symbol and its name, 40 high (36 on the iPhone).
public struct SwiftlyPlayerPill: View {
    private let symbol: String
    private let title: Text
    private let optical: CGFloat
    private let showsTitle: Bool
    private let icon: SwiftlyPlayerIcon
    private let action: () -> Void
    @Environment(\.isEnabled) private var enabled
    @Environment(\.swiftlyPlayerPillsCompact) private var narrow

    /// `showsTitle: false`: the round symbol alone, for a row without room for every word; VoiceOver still reads the title.
    public init(symbol: String, title: Text, optical: CGFloat = 1, showsTitle: Bool = true, icon: @escaping SwiftlyPlayerIcon,
                action: @escaping () -> Void) {
        self.symbol = symbol; self.title = title; self.optical = optical; self.showsTitle = showsTitle; self.icon = icon; self.action = action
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
    public static var height: CGFloat { height(compact: small) }
    public static func height(compact: Bool) -> CGFloat {
        (compact ? SwiftlyPending.playerPillHeight : SwiftlyTokens.Size.playerGlass) * SwiftlyPending.sheetTV
    }

    private var compact: Bool { Self.small || narrow }

    public var body: some View {
        let glyph = (compact ? SwiftlyPending.playerPillGlyph : SwiftlyTokens.Size.playerGlyph) * SwiftlyPending.sheetTV
        let type = compact ? SwiftlyTokens.TypeScale.labelTile : SwiftlyTokens.TypeScale.labelChip
        let scale = Double(SwiftlyPending.sheetTV)
        let height = Self.height(compact: compact)
        Button(action: action) {
            HStack(spacing: SwiftlyPending.playerControlGap) {
                icon(symbol, glyph)
                    .font(.system(size: glyph, weight: .medium))
                    .scaleEffect(optical)
                    .frame(width: glyph, height: glyph)
                if showsTitle {
                    title
                        .partFont(TypeToken(size: Double(type.size) * scale, weight: type.weight, tracking: Double(type.tracking),
                                            lineHeight: Double(type.lineHeight) * scale))
                        .lineLimit(1)
                }
            }
            // Text and symbol on glass: pure white, never dimmed (`text.on-glass`).
            .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
            .padding(.leading, showsTitle ? (compact ? SwiftlyTokens.Size.playerPillLeadCompact : SwiftlyTokens.Size.playerPillLead) * SwiftlyPending.sheetTV : 0)
            .padding(.trailing, showsTitle ? (compact ? SwiftlyTokens.Size.playerRowTrailCompact : SwiftlyTokens.Size.playerRowTrail) * SwiftlyPending.sheetTV : 0)
            .frame(width: showsTitle ? nil : height, height: height)
            .contentShape(Capsule())
        }
        .buttonStyle(PlayerGlassPress(shape: Capsule()))
        .accessibilityLabel(title)
        // A 40 high control: its type stops at the cap like the other fixed-height parts (Q4: the buttons grew with the system size).
        .swiftlyFixedHeightType()
        .swiftlyFade(enabled ? 1 : 0.35)
        // A button that joins or leaves its row.
        .transition(.swiftlyFade)
    }
}
