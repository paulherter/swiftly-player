import SwiftUI

// One chip family: the pressable capsule (`SwiftlyChip`: filter, sort, value, season, choice) and the static one
// (`SwiftlyBadge`: tinted label, quiet fact, counter, glass label, brand plate). "We change all chips like so" means
// one edit here. A device or a page never gets its own copy; it picks a device and a shape.

/// Values the chip family needs that no design token names yet.
public enum SwiftlyChipTheme {
    /// Gap between a chip's icon and its word, and between the word and its caret.
    public static let iconGap: CGFloat = 6
    /// The pointer's chip is 30 tall (a pointer needs less reach than a finger).
    public static let macHeight: CGFloat = 30
    public static let macPadding: CGFloat = 13
    public static let macPaddingCaret: CGFloat = 12
    /// Apple TV: the chip as the library rail has it (h56, pad 24, 26 semibold).
    public static let tvHeight: CGFloat = 56
    public static let tvPadding: CGFloat = 24
    public static let tvGap: CGFloat = 12
    public static let tvLabel = TypeToken(size: 26, weight: .semibold, tracking: 0, lineHeight: 32)
    /// A choice in a row on the TV (sleep minutes, speed steps): the capsule is taller than a chip.
    public static let tvChoiceHeight: CGFloat = 64

    /// Badges: padding of the tinted label, of the quiet fact, the counter's padding and its smallest width.
    public static let badgePadH: CGFloat = 10
    public static let badgePadV: CGFloat = 4
    public static let badgeCompactHeight: CGFloat = 26
    public static let badgeCompactPadH: CGFloat = 9
    public static let quietPadH: CGFloat = 10
    public static let counterPadH: CGFloat = 4
    public static let counterPadV: CGFloat = 2
    public static let counterMinWidth: CGFloat = 16
    public static let counterTvMin: CGFloat = 34
    /// The tinted label's fill is the tint at this strength.
    public static let tintFill: Double = 0.15
    /// A badge that opens a menu keeps a touch target this tall while it looks as small as before.
    public static let badgeTouch: CGFloat = SwiftlyTokens.Size.controlHeight
    /// Glass label over the picture ("2x" while a hold runs the film faster): padding.
    public static let glassPadH: CGFloat = 12
    public static let glassPadV: CGFloat = 6
    public static let glassTvPadH: CGFloat = 28
    public static let glassTvPadV: CGFloat = 14
    /// The brand plate: height, padding, and the padding next to a round mark inside it.
    public static let plateHeight: CGFloat = 36
    public static let platePadH: CGFloat = 14
    public static let plateMarkPad: CGFloat = 3
    public static let tvPlateHeight: CGFloat = 72
    public static let tvPlatePadH: CGFloat = 28
    public static let tvPlateMarkHeight: CGFloat = 56
    public static let tvPlateMarkPad: CGFloat = 4
    /// The touch badge's natural height (24) at the TV's type step, since its text is.
    public static let tvBadgeHeight: CGFloat = 24 * SwiftlyPartsTheme.tvTypeStep
    public static let tvBadgePadH: CGFloat = badgePadH * SwiftlyPartsTheme.tvTypeStep
    public static let tvBadgeLabel = TypeToken(size: 20, weight: .semibold, tracking: 2, lineHeight: 24)
}

extension EnvironmentValues {
    /// The page below lies on a colour taken from its picture: chips there are translucent instead of a flat surface.
    @Entry public var swiftlyOnImage: Bool = false
}

/// How the chip is shaped.
public enum SwiftlyChipShape: Sendable {
    /// The capsule: filters, sort, values.
    case capsule
    /// A rounded rectangle (radius.small): the season button of the series page.
    case rounded
}

// MARK: - The pressable chip

/// Selection chip, value pill and choice capsule in one: one possibility out of a few, or one action with a word.
/// Model-free: text, optional icon and caret `Image`s (the app draws its icons) and the selected state go in; the action
/// comes out. Selected on touch is the quiet teal everywhere (surface accent.selection-quiet, word and symbol accent.selection).
public struct SwiftlyChip: View {
    private let text: String
    private let icon: Image?
    private let trailing: Image?
    private let selected: Bool
    private let device: SwiftlyDevice
    private let shape: SwiftlyChipShape
    private let height: CGFloat?
    private let stretches: Bool
    private let onImage: Bool
    private let action: () -> Void

    /// - `trailing`: a caret after the word (a chip that opens a list).
    /// - `onImage`: the chip lies on a picture-coloured page: translucent instead of a flat surface.
    /// - `height`/`stretches`: a choice in a menu row is taller and as wide as its row.
    public init(_ text: String, icon: Image? = nil, trailing: Image? = nil, selected: Bool = false,
                device: SwiftlyDevice = .current, shape: SwiftlyChipShape = .capsule, height: CGFloat? = nil,
                stretches: Bool = false, onImage: Bool = false, action: @escaping () -> Void) {
        self.text = text
        self.icon = icon
        self.trailing = trailing
        self.selected = selected
        self.device = device
        self.shape = shape
        self.height = height
        self.stretches = stretches
        self.onImage = onImage
        self.action = action
    }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        Button(action: action) {
            HStack(spacing: SwiftlyChipStyle.gap(device)) {
                if let icon { icon.partFont(SwiftlyChipStyle.label(device, caret: trailing != nil)).accessibilityHidden(true) }
                // One weight in both states: a heavier selected word would push its right-hand neighbours.
                Text(verbatim: text).partText(SwiftlyChipStyle.label(device, caret: trailing != nil))
                    // One line, always: a long label makes the chip wider, never taller.
                    .lineLimit(1)
                    .truncationMode(.tail)
                    // A long label stops growing at the cap and ends in an ellipsis (the frame sits inside the fixed size).
                    .frame(maxWidth: stretches ? nil : SwiftlyTokens.Size.chipMaxWidth)
                    .fixedSize(horizontal: !stretches, vertical: false)
                    .minimumScaleFactor(stretches ? 0.8 : 1)
                if let trailing {
                    trailing.partFont(SwiftlyTokens.TypeScale.labelIndex).accessibilityHidden(true)
                }
            }
        }
        .buttonStyle(SwiftlyChipStyle(selected: selected,
                                      device: device, shape: shape, height: height, stretches: stretches,
                                      onImage: onImage, caret: trailing != nil))
        .accessibilityLabel(text)
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }
}

public struct SwiftlyChipStyle: ButtonStyle {
    private let spec: Spec

    struct Spec {
        var selected: Bool
        var device: SwiftlyDevice
        var shape: SwiftlyChipShape
        var height: CGFloat?
        var stretches: Bool
        var onImage: Bool
        var caret: Bool
    }

    public init(selected: Bool, device: SwiftlyDevice = .current,
                shape: SwiftlyChipShape = .capsule, height: CGFloat? = nil, stretches: Bool = false,
                onImage: Bool = false, caret: Bool = false) {
        spec = Spec(selected: selected, device: device,
                    shape: shape, height: height, stretches: stretches, onImage: onImage, caret: caret)
    }

    // Pure state rules, apart from the view so a test can read them.
    /// The selected fill on touch: the quiet teal, one step lighter under the finger.
    static func selectedFill(pressed: Bool) -> ColorToken {
        pressed ? SwiftlyTokens.Colors.accentSelectionQuietPressed : SwiftlyTokens.Colors.accentSelectionQuiet
    }
    /// Extra veil on the resting (glass) chip while pressed: the surface steps up one level (white 12 %).
    static func restingVeil(pressed: Bool) -> ColorToken? { pressed ? SwiftlyTokens.Colors.surfaceFocus : nil }
    /// Height of the touch target: the chip plus the reach above and below it.
    static var hitHeight: CGFloat { SwiftlyTokens.Size.chipHeight + 2 * SwiftlyPartsTheme.chipTouchExtra }
    static func scale(pressed: Bool) -> CGFloat { pressed ? SwiftlyTokens.State.pressedScale : 1 }

    static func gap(_ device: SwiftlyDevice) -> CGFloat { device == .tv ? SwiftlyChipTheme.tvGap : SwiftlyChipTheme.iconGap }
    static func label(_ device: SwiftlyDevice, caret: Bool = false) -> TypeToken {
        switch device {
        case .phone, .pad: SwiftlyTokens.TypeScale.labelChip
        case .mac: caret ? SwiftlyTokens.TypeScale.labelGroup : SwiftlyTokens.TypeScale.labelTile
        case .tv: SwiftlyChipTheme.tvLabel
        }
    }
    static func minHeight(_ device: SwiftlyDevice) -> CGFloat {
        switch device {
        case .phone, .pad: SwiftlyTokens.Size.chipHeight
        case .mac: SwiftlyChipTheme.macHeight
        case .tv: SwiftlyChipTheme.tvHeight
        }
    }
    static func padding(_ device: SwiftlyDevice, caret: Bool) -> CGFloat {
        switch device {
        case .phone, .pad: SwiftlyTokens.Spacing.md
        case .mac: caret ? SwiftlyChipTheme.macPaddingCaret : SwiftlyChipTheme.macPadding
        case .tv: SwiftlyChipTheme.tvPadding
        }
    }
    /// Touch devices pick the selection by a coloured fill; the pointer and the remote by a step up the surface ladder.
    static func selectsByFill(_ device: SwiftlyDevice) -> Bool { device.isTouch }

    public func makeBody(configuration: Configuration) -> some View {
        SwiftlyChipBody(configuration: configuration, spec: spec)
    }
}

extension ButtonStyle where Self == SwiftlyChipStyle {
    /// `.buttonStyle(.tvChip(selected:))`: the Apple TV chip around a label the page draws (the type is the chip's own).
    public static func tvChip(selected: Bool = false) -> SwiftlyChipStyle {
        SwiftlyChipStyle(selected: selected, device: .tv)
    }
}

/// On Apple TV the chip sets its own type (a bare `Text` in a button gets the chip's size) and says "selected" to VoiceOver.
private struct TVChipText: ViewModifier {
    let on: Bool
    let selected: Bool
    func body(content: Content) -> some View {
        if on {
            content.partText(SwiftlyChipTheme.tvLabel).lineLimit(1).accessibilityAddTraits(selected ? .isSelected : [])
        } else {
            content
        }
    }
}

private struct SwiftlyChipBody: View {
    let configuration: ButtonStyleConfiguration
    let spec: SwiftlyChipStyle.Spec
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.isFocused) private var focused
    @Environment(\.swiftlyOnImage) private var onPicture
    #if !os(tvOS)
    @State private var hovering = false
    #endif

    private var device: SwiftlyDevice { spec.device }
    private var pressed: Bool { configuration.isPressed }
    private var isFocused: Bool { device == .tv && focused }
    private var isHovering: Bool {
        #if os(tvOS)
        false
        #else
        hovering
        #endif
    }

    private var labelColor: Color {
        if isFocused { return SwiftlyTokens.Colors.surfaceBase.color }
        switch device {
        // Resting is quiet: the secondary word, so a row of pills never outshouts the content under it.
        // The Mac takes the iPad's chosen chip; only the pointer's hover is its own.
        // On glass (touch at rest) the word is pure white (`text.on-glass`); the Mac's own chip is no glass and stays quiet.
        case .phone, .pad: return spec.selected ? SwiftlyTokens.Colors.accentSelection.color : SwiftlyTokens.Colors.textOnGlass.color
        case .mac: return spec.selected ? SwiftlyTokens.Colors.accentSelection.color : SwiftlyTokens.Colors.textSecondary.color
        case .tv: return SwiftlyTokens.Colors.textPrimary.color
        }
    }

    private var surface: AnyShape {
        spec.shape == .rounded ? AnyShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                               : AnyShape(Capsule())
    }

    var body: some View {
        configuration.label
            .modifier(TVChipText(on: device == .tv, selected: spec.selected))
            .foregroundStyle(labelColor)
            .padding(.horizontal, SwiftlyChipStyle.padding(device, caret: spec.caret))
            .frame(minHeight: spec.height ?? SwiftlyChipStyle.minHeight(device))
            .frame(maxWidth: spec.stretches ? .infinity : nil)
            .background { fill }
            .contentShape(surface)
            // The finger's touch target is taller than the 32 pt chip.
            .padding(.vertical, device.isTouch ? SwiftlyPartsTheme.chipTouchExtra : .zero)
            .contentShape(Rectangle())
            .padding(.vertical, device.isTouch ? -SwiftlyPartsTheme.chipTouchExtra : .zero)
            .scaleEffect(scale)
            #if !os(tvOS)
            .onHover { hovering = $0 }
            #endif
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion), value: pressed)
            .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: isFocused)
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion), value: spec.selected)
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: isHovering)
    }

    private var scale: CGFloat {
        if device == .tv { return isFocused ? SwiftlyPartsTheme.focusScale : 1 }
        return SwiftlyMotion.pressScale(SwiftlyChipStyle.scale(pressed: pressed), pressed: pressed, reduceMotion: reduceMotion)
    }

    @ViewBuilder private var fill: some View {
        switch device {
        case .phone, .pad:
            if spec.selected {
                surface.fill(SwiftlyChipStyle.selectedFill(pressed: pressed).color)
            } else {
                // The app's chip glass (one glass for every chip and segment).
                Group {
                    if spec.shape == .rounded {
                        Color.clear.swiftlyGlass(.chip, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                    } else {
                        Color.clear.swiftlyGlass(.chip, in: Capsule())
                    }
                }
                .overlay { if let veil = SwiftlyChipStyle.restingVeil(pressed: pressed) { surface.fill(veil.color).swiftlyFollowsFade() } }
                .allowsHitTesting(false)
                .transition(.swiftlyFade)
            }
        case .mac:
            ZStack {
                // Translucent over a picture colour: selected does not change the fill there, the text carries the state.
                if spec.selected, !(spec.onImage || onPicture) {
                    surface.fill(SwiftlyChipStyle.selectedFill(pressed: pressed).color)
                } else {
                    surface.fill(spec.onImage || onPicture ? SwiftlyTokens.Colors.surfaceTranslucent.color
                                                           : SwiftlyTokens.Colors.surfaceControl.color)
                }
                // The pointer is here (not: chosen).
                if isHovering || pressed { surface.fill(SwiftlyTokens.Colors.surfaceHover.color) }
            }
        case .tv:
            surface.fill(isFocused ? SwiftlyTokens.Colors.stateFocusFill.color
                                   : (spec.selected ? SwiftlyTokens.Colors.surfacePressed.color : SwiftlyTokens.Colors.surfaceTranslucent.color))
        }
    }
}

// MARK: - The count beside the chips

/// The number after a chip row ("1 204" titles): 14 medium, tertiary text, tabular digits. The caller passes `nil` while the list
/// loads or failed, so nothing stands there instead of a false zero.
public struct SwiftlyChipCount: View {
    private let count: Int?
    private let label: Text?

    public init(_ count: Int?, label: Text? = nil) { self.count = count; self.label = label }

    public var body: some View {
        if let count {
            Text(verbatim: count.formatted())
                .partText(SwiftlyTokens.TypeScale.labelChip)
                .monospacedDigit()
                .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                .accessibilityLabel(label ?? Text(verbatim: count.formatted()))
        }
    }
}

// MARK: - The static chip

/// What the badge says about itself.
public enum SwiftlyBadgeKind: Sendable {
    /// A small label in a tint (age, quality, status): the tint at 15 % behind the word in the tint.
    case tinted
    /// A quiet fact on the card's surface (encrypted, in the Wi-Fi), a capsule.
    case quiet
    /// A number on the accent: running downloads, how many devices play elsewhere.
    case counter
    /// A capsule of glass over the picture ("2x" while a hold runs the film faster).
    case glass
    /// A plate for a brand mark and a name (the server's kind); the content comes in as a view.
    case plate
}

/// Static chip: tinted label, quiet fact, counter, glass label, brand plate. Model-free.
public struct SwiftlyBadge<Content: View>: View {
    private let kind: SwiftlyBadgeKind
    private let device: SwiftlyDevice
    private let tint: Color
    private let fill: Color?
    private let compact: Bool
    private let touchHeight: CGFloat?
    private let markLeading: Bool
    private let content: Content
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(_ kind: SwiftlyBadgeKind, device: SwiftlyDevice = .current, tint: Color = SwiftlyTokens.Colors.textSecondary.color,
                fill: Color? = nil, compact: Bool = false, touchHeight: CGFloat? = nil, markLeading: Bool = false,
                @ViewBuilder content: () -> Content) {
        self.kind = kind
        self.device = device
        self.tint = tint
        self.fill = fill
        self.compact = compact
        self.touchHeight = touchHeight
        self.markLeading = markLeading
        self.content = content()
    }

    static func tintedFill(_ tint: Color) -> Color { tint.opacity(SwiftlyChipTheme.tintFill) }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        badge
            // Custom content (a brand mark plus a server name, a count) must never wrap into two lines or push its neighbours out;
            // the plain-text init already sets this, a custom view did not.
            .lineLimit(1)
    }

    @ViewBuilder private var badge: some View {
        switch kind {
        case .tinted:
            content
                .foregroundStyle(tint)
                .padding(.horizontal, compact ? SwiftlyChipTheme.badgeCompactPadH : (device == .tv ? SwiftlyChipTheme.tvBadgePadH : SwiftlyChipTheme.badgePadH))
                .padding(.vertical, compact || device == .tv ? .zero : SwiftlyChipTheme.badgePadV)
                .frame(minHeight: compact ? SwiftlyChipTheme.badgeCompactHeight : (device == .tv ? SwiftlyChipTheme.tvBadgeHeight : nil))
                .background(fill ?? Self.tintedFill(tint), in: RoundedRectangle(cornerRadius: device == .tv ? SwiftlyTokens.TV.Radius.small : SwiftlyTokens.Radius.small, style: .continuous))
                .frame(minHeight: touchHeight)
                .contentShape(Rectangle())
        case .quiet:
            content
                .foregroundStyle(tint)
                .padding(.horizontal, SwiftlyChipTheme.quietPadH)
                .frame(minHeight: SwiftlyChipTheme.badgeCompactHeight)
                .background(fill ?? SwiftlyTokens.Colors.surfaceControl.color, in: Capsule())
        case .counter:
            content
                .monospacedDigit()
                .foregroundStyle(SwiftlyTokens.Colors.textOnAccent.color)
                .padding(.horizontal, SwiftlyChipTheme.counterPadH)
                .padding(.vertical, SwiftlyChipTheme.counterPadV)
                .frame(minWidth: compact ? nil : (device == .tv ? SwiftlyChipTheme.counterTvMin : SwiftlyChipTheme.counterMinWidth),
                       minHeight: compact ? nil : (device == .tv ? SwiftlyChipTheme.counterTvMin : SwiftlyChipTheme.counterMinWidth))
                .background(fill ?? SwiftlyTokens.Colors.accentSelection.color, in: Capsule())
        case .glass:
            content
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .padding(.horizontal, device == .tv ? SwiftlyChipTheme.glassTvPadH : SwiftlyChipTheme.glassPadH)
                .padding(.vertical, device == .tv ? SwiftlyChipTheme.glassTvPadV : SwiftlyChipTheme.glassPadV)
                .background(Capsule().fill((reduceTransparency ? SwiftlyTokens.Colors.surfaceControl : SwiftlyTokens.Colors.scrimMenu).color))
        case .plate:
            content
                .padding(.leading, markLeading ? (device == .tv ? SwiftlyChipTheme.tvPlateMarkPad : SwiftlyChipTheme.plateMarkPad)
                                               : (device == .tv ? SwiftlyChipTheme.tvPlatePadH : SwiftlyChipTheme.platePadH))
                .padding(.trailing, device == .tv ? SwiftlyChipTheme.tvPlatePadH : SwiftlyChipTheme.platePadH)
                .padding(.vertical, markLeading ? (device == .tv ? SwiftlyChipTheme.tvPlateMarkPad : SwiftlyChipTheme.plateMarkPad) : 0)
                .frame(minHeight: markLeading ? (device == .tv ? SwiftlyChipTheme.tvPlateMarkHeight : SwiftlyChipTheme.plateHeight)
                                              : (device == .tv ? SwiftlyChipTheme.tvPlateHeight : SwiftlyChipTheme.plateHeight))
                .background(fill ?? (device == .tv ? SwiftlyTokens.Colors.surfaceControl.color : SwiftlyTokens.Colors.surfaceGroup.color), in: Capsule())
        }
    }
}

extension SwiftlyBadge where Content == SwiftlyBadgeLabel {
    /// A badge that says one thing: an optional icon, the word, an optional trailing icon (a menu's chevron).
    public init(_ kind: SwiftlyBadgeKind, _ text: String, icon: Image? = nil, trailing: Image? = nil,
                device: SwiftlyDevice = .current, tint: Color = SwiftlyTokens.Colors.textSecondary.color, fill: Color? = nil,
                compact: Bool = false, uppercase: Bool = false, touchHeight: CGFloat? = nil) {
        self.init(kind, device: device, tint: tint, fill: fill, compact: compact, touchHeight: touchHeight) {
            SwiftlyBadgeLabel(kind: kind, text: text, icon: icon, trailing: trailing, device: device, compact: compact, uppercase: uppercase)
        }
    }
}

/// The word (and icons) inside a badge: the type follows the kind and the device.
public struct SwiftlyBadgeLabel: View {
    let kind: SwiftlyBadgeKind
    let text: String
    let icon: Image?
    let trailing: Image?
    let device: SwiftlyDevice
    let compact: Bool
    let uppercase: Bool

    static func token(_ kind: SwiftlyBadgeKind, device: SwiftlyDevice, compact: Bool, uppercase: Bool) -> TypeToken {
        switch kind {
        case .tinted:
            // The touch badge's own token (label.tile, regular) one step up; 26 keeps it inside the badge's TV height.
            if device == .tv { return uppercase ? SwiftlyChipTheme.tvBadgeLabel : SwiftlyPartsTheme.tvType(SwiftlyTokens.TypeScale.labelTile) }
            return compact ? SwiftlyTokens.TypeScale.captionStrong : SwiftlyTokens.TypeScale.labelTile
        case .quiet: return SwiftlyTokens.TypeScale.captionMedium
        case .counter: return compact ? SwiftlyTokens.TypeScale.labelMicroTitle : (device == .tv ? SwiftlyChipTheme.tvLabel : SwiftlyTokens.TypeScale.labelIndex)
        case .glass: return device == .tv ? SwiftlyChipTheme.tvLabel : SwiftlyTokens.TypeScale.labelTile
        case .plate: return SwiftlyTokens.TypeScale.labelGroup
        }
    }

    public var body: some View {
        let token = Self.token(kind, device: device, compact: compact, uppercase: uppercase)
        HStack(spacing: device == .tv ? SwiftlyChipTheme.tvGap : SwiftlyChipTheme.iconGap) {
            if let icon { icon.partFont(token).accessibilityHidden(true) }
            Text(verbatim: uppercase ? text.uppercased() : text).modifier(BadgeFont(token: token, digits: kind == .counter || kind == .glass)).lineLimit(1)
            if let trailing { trailing.partFont(SwiftlyTokens.TypeScale.labelIndex).accessibilityHidden(true) }
        }
    }
}

/// The badge's type; counts and times keep digits of one width so the badge does not breathe.
private struct BadgeFont: ViewModifier {
    @Environment(\.swiftlyTypeface) private var typeface
    let token: TypeToken
    let digits: Bool
    func body(content: Content) -> some View {
        let font = typeface.font(token)
        content.font(digits ? font.monospacedDigit() : font).tracking(typeface.tracking(token))
    }
}

// MARK: - Apple TV: a capsule that opens something, a device badge, a top tab

public extension SwiftlyChipTheme {
    public static let tvTabHeight: CGFloat = 66
    /// The sidebar row's side padding (`Spacing.md`) at the TV factor.
    static let tvTabPadding: CGFloat = SwiftlyTokens.Spacing.md * SwiftlyPartsTheme.tvTypeStep
    /// The wide step for rows and badges 500 pt wide and more.
    static let tvFocusWide: CGFloat = 1.03
    /// The sidebar name's weight (medium), at the TV's 29 pt floor.
    static let tvTabLabel = SwiftlyPartsTheme.tvType(SwiftlyTabTheme.sidebarName)
    static let tvIconLabel = TypeToken(size: 22, weight: .semibold, tracking: 0, lineHeight: 26)
    static let tvSecondaryIcon: Double = 0.6
    static let tvOtherTint: Double = 0.18
}

/// A chip that opens a panel or leads to a page: the label plus a quiet leading symbol or trailing arrow. While its panel
/// is open (`active`) it stays painted like focus. Focus is the calm lift (scale) and the focus fill, no ring.
public struct SwiftlyCapsuleTV: ButtonStyle {
    public var leading: Image?
    public var trailing: Image?
    public var active: Bool

    public init(leading: Image? = nil, trailing: Image? = nil, active: Bool = false) {
        self.leading = leading; self.trailing = trailing; self.active = active
    }

    public func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration, leading: leading, trailing: leading == nil ? trailing : nil, active: active)
    }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        let leading: Image?
        let trailing: Image?
        let active: Bool
        @Environment(\.isFocused) private var isFocused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        private var on: Bool { isFocused || active }

        var body: some View {
            HStack(spacing: SwiftlyChipTheme.tvGap) {
                // Icons in the label's own colour, like every other icon in the app.
                if let leading { leading.partText(SwiftlyChipTheme.tvIconLabel).accessibilityHidden(true) }
                configuration.label.lineLimit(1)
                if let trailing { trailing.partText(SwiftlyChipTheme.tvIconLabel).accessibilityHidden(true) }
            }
            .partText(SwiftlyChipTheme.tvLabel)
            .foregroundStyle(on ? SwiftlyTokens.Colors.surfaceBase.color : SwiftlyTokens.Colors.textOnGlass.color)
            .padding(.horizontal, SwiftlyChipTheme.tvPadding)
            .frame(height: SwiftlyChipTheme.tvHeight)
            // **The iPhone's own filter glass at rest** (`.chip`, the same as `SwiftlyChip` on iPhone and iPad), white only on
            // focus (the Play button's `.knopf` glass was less see-through than the iPhone's, so it is not used).
            .background {
                if on { Capsule().fill(SwiftlyTokens.Colors.stateFocusFill.color) }
                else {
                    // Exactly the iPhone chip's resting surface, no TV-only fill.
                    Color.clear.swiftlyGlass(.chip, in: Capsule()).transition(.swiftlyFade)
                }
            }
            .scaleEffect(configuration.isPressed && !reduceMotion ? SwiftlyPartsTheme.tvPressedScale : (on ? SwiftlyPartsTheme.focusScale : 1))
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: on)
        }
    }
}

/// A thin vertical divider between a choice and its settings in a chip row.
public struct SwiftlyChipDividerTV: View {
    public init() {}
    public var body: some View {
        Rectangle().fill(SwiftlyTokens.Colors.borderHairline.color)
            .frame(width: SwiftlyPartsTheme.tabHairline * 2, height: SwiftlyTokens.TV.Spacing.lg)
            .accessibilityHidden(true)
    }
}

/// A badge that is a button (a device, a profile chip): quiet surface with a hairline at rest, the focus fill on focus.
/// `otherDevice` tints it with the accent (it plays elsewhere) and drops the hairline.
public struct SwiftlyBadgeButtonTV: ButtonStyle {
    public var otherDevice: Bool
    public init(otherDevice: Bool = false) { self.otherDevice = otherDevice }

    public func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration, otherDevice: otherDevice)
    }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        let otherDevice: Bool
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion

        var body: some View {
            configuration.label
                .foregroundStyle(focused ? SwiftlyTokens.Colors.surfaceBase.color
                                         : (otherDevice ? SwiftlyTokens.Colors.accentSelection.color : SwiftlyTokens.Colors.textPrimary.color))
                .background { fill }
                .overlay { Capsule().strokeBorder(SwiftlyTokens.Colors.borderEdge.color.opacity(focused || otherDevice ? 0 : 1)) }
                .scaleEffect(focused ? SwiftlyChipTheme.tvFocusWide : 1)
                .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: focused)
        }

        @ViewBuilder private var fill: some View {
            if focused {
                Capsule().fill(SwiftlyTokens.Colors.stateFocusFill.color)
            } else if otherDevice {
                Capsule().fill(SwiftlyTokens.Colors.accentSelection.color.opacity(SwiftlyChipTheme.tvOtherTint))
                    .background(SwiftlyTokens.Colors.surfaceBase.color, in: Capsule())
            } else {
                Capsule().fill(SwiftlyTokens.Colors.surfaceRaised.color)
            }
        }
    }
}

/// A tab of the Apple TV top bar: three states (resting, open, focused), drawn as the iPad sidebar's row, so it has
/// the same look as the other devices; focus is the focus fill with dark text and the lift.
public struct SwiftlyTopTabTV: ButtonStyle {
    public var selected: Bool
    public init(selected: Bool) { self.selected = selected }

    public func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration, selected: selected)
    }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        let selected: Bool
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion

        var body: some View {
            configuration.label
                // Colour alone shows the open tab; VoiceOver needs the trait.
                .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
                .partText(SwiftlyChipTheme.tvTabLabel)
                .lineLimit(1)
                .minimumScaleFactor(SwiftlyTokens.State.tvTabLabelMinScale)
                // The iPad sidebar's row at the TV size: the open tab's name is pure white on its glass (its glyph carries the
                // accent, set by the app), the others rest in the quiet text colour.
                .foregroundStyle(focused ? SwiftlyTokens.Colors.surfaceBase.color
                                         : (selected ? SwiftlyTokens.Colors.textOnGlass.color : SwiftlyTokens.Colors.textSecondary.color))
                .padding(.horizontal, SwiftlyChipTheme.tvTabPadding)
                .frame(height: SwiftlyChipTheme.tvTabHeight)
                .background {
                    // The iPad sidebar row's radius (8) at the type step, like the row's text: 16. At 12 the open tab read
                    // nearly square.
                    let shape = RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small * SwiftlyPartsTheme.tvTypeStep, style: .continuous)
                    // The open tab rests on the one glass, without the rim line: over a bright hero the line stood out as a hard outline.
                    if focused { shape.fill(SwiftlyTokens.Colors.stateFocusFill.color) }
                    else if selected { Color.clear.swiftlyGlass(.chip, in: shape, rim: false).transition(.swiftlyFade) }
                }
                .scaleEffect(focused ? SwiftlyPartsTheme.focusScale : 1)
                .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: focused)
        }
    }
}

extension ButtonStyle where Self == SwiftlyCapsuleTV {
    /// `.buttonStyle(.tvCapsule(trailing:))`: a chip that opens a panel (arrow) or shows a value (leading symbol).
    public static func tvCapsule(leading: Image? = nil, trailing: Image? = nil, active: Bool = false) -> SwiftlyCapsuleTV {
        SwiftlyCapsuleTV(leading: leading, trailing: trailing, active: active)
    }
}
extension ButtonStyle where Self == SwiftlyBadgeButtonTV {
    public static func tvBadge(otherDevice: Bool = false) -> SwiftlyBadgeButtonTV { SwiftlyBadgeButtonTV(otherDevice: otherDevice) }
}
extension ButtonStyle where Self == SwiftlyTopTabTV {
    public static func tvTopTab(selected: Bool) -> SwiftlyTopTabTV { SwiftlyTopTabTV(selected: selected) }
}
