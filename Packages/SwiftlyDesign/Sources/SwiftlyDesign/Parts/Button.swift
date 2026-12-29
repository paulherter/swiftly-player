import SwiftUI

// One button family. "We change all play buttons like so" means one edit here: radius, sizes, press, hover, focus,
// disabled and loading are written once. A platform or a place never gets its own copy; it picks a mode, a size and a
// look (the colours that follow the app's chosen accent).

/// What the button is for.
public enum SwiftlyButtonMode: Sendable, Equatable {
    /// The one start button of a page: the white fill with the play glyph in front of the label.
    case play
    /// The one main action of a sheet or form: the white fill, the label alone.
    case primary
    /// A second action: grey surface, radius.control.
    case secondary
    /// A glyph without a word: grey disc, or no surface at all (`filled: false`) in bars and headers.
    case icon
    /// A text link in the flow: no surface, quiet label.
    case quiet
    /// One field of the action row under the play button: a glyph over a small word, no surface, equal width with its
    /// neighbours. Pressed dims the whole field; selected turns the glyph to the accent.
    case iconColumn
}

/// How big. `nil` in the style means the platform's own size (`SwiftlyButtonSize.platform`).
public enum SwiftlyButtonSize: Sendable, Equatable {
    case compact, regular, large

    /// The same height on every device: the Mac wears the iPad's buttons (compact stays for bars and dense rows, asked for by name).
    public static var platform: SwiftlyButtonSize { .regular }
}

/// The colours that follow the app's look (accent, the colour on the white fill, what a locked button rests on).
/// The defaults are the design tokens; the app passes its own where the user's look changes them.
public struct SwiftlyButtonLook: Sendable {
    public var labelOnFill: Color
    public var accent: Color
    public var lockedFill: Color
    /// The grey surface of secondary and icon buttons; one step up on a panel that is itself grey.
    public var surface: Color
    public var pressedSurface: Color

    public init(labelOnFill: Color = SwiftlyTokens.Colors.textOnAccent.color,
                accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                lockedFill: Color = SwiftlyTokens.Colors.surfaceControl.color,
                surface: Color = SwiftlyTokens.Colors.surfaceControl.color,
                pressedSurface: Color = SwiftlyTokens.Colors.surfacePressed.color) {
        self.labelOnFill = labelOnFill
        self.accent = accent
        self.lockedFill = lockedFill
        self.surface = surface
        self.pressedSurface = pressedSurface
    }

    public static let tokens = SwiftlyButtonLook()
}

public struct SwiftlyButtonStyle: ButtonStyle {
    public var mode: SwiftlyButtonMode
    public var size: SwiftlyButtonSize?
    /// Full width of the row, or only as wide as the label.
    public var stretches: Bool
    /// Spinner instead of the label; the button stops taking taps.
    public var loading: Bool
    /// Share already watched, 0...1, a thin line inside the bottom edge (play and primary). `nil` draws nothing.
    public var progress: Double?
    /// The label (or glyph) in the accent: a second route (secondary), "on" (icon).
    public var tinted: Bool
    /// Icon mode only: the grey disc, or no surface.
    public var filled: Bool
    /// Icon mode: a menu hangs from the button, so it keeps the light surface (like a press) while it is open.
    public var open: Bool
    /// Icon mode: a wider (or narrower) fixed width than the height, e.g. the half of a bar capsule.
    public var width: CGFloat?
    /// Replaces the app's play icon of the play mode (a plus for a request).
    public var glyph: Image?
    public var look: SwiftlyButtonLook
    /// The app's typeface (Onest); `nil` keeps the environment's.
    public var typeface: SwiftlyTypeface?
    /// A corner of the caller's choosing for two buttons that stand side by side and must match (play and shuffle);
    /// `nil` keeps the mode's own radius.
    public var radius: CGFloat?

    public init(_ mode: SwiftlyButtonMode, size: SwiftlyButtonSize? = nil, stretches: Bool = true, loading: Bool = false,
                progress: Double? = nil, tinted: Bool = false, filled: Bool = true, open: Bool = false, width: CGFloat? = nil, glyph: Image? = nil,
                look: SwiftlyButtonLook = .tokens, typeface: SwiftlyTypeface? = nil, radius: CGFloat? = nil) {
        self.radius = radius
        self.mode = mode
        self.size = size
        self.stretches = stretches
        self.loading = loading
        self.progress = progress
        self.tinted = tinted
        self.filled = filled
        self.open = open
        self.width = width
        self.glyph = glyph
        self.look = look
        self.typeface = typeface
    }

    @ViewBuilder
    public func makeBody(configuration: Configuration) -> some View {
        if let typeface {
            // Built on the 44 pt control height: capped like the other fixed-height parts.
            SwiftlyButtonBody(configuration: configuration, spec: self).environment(\.swiftlyTypeface, typeface)
                .swiftlyFixedHeightType()
        } else {
            SwiftlyButtonBody(configuration: configuration, spec: self).swiftlyFixedHeightType()
        }
    }
}

extension ButtonStyle where Self == SwiftlyButtonStyle {
    /// The older Apple TV call: the same family, no copy of it. A labelled button is the grey `.secondary`, a glyph alone
    /// the `.icon` disc, at the TV's own sizes (the rules below); `active` puts the glyph in the accent, as on the iPad.
    public static func tv(onlySymbol: Bool = false, height: CGFloat = SwiftlyTokens.TV.Size.primaryHeight, active: Bool = false, progress: Double? = nil) -> SwiftlyButtonStyle {
        let size: SwiftlyButtonSize = height < SwiftlyPartsTheme.tvHeight(.secondary, .regular) ? .compact : .regular
        return SwiftlyButtonStyle(onlySymbol ? .icon : .secondary, size: size, stretches: false, progress: progress, tinted: active)
    }
}

/// A button with no look of its own and no system focus effect: the label as it is. For a picture or a whole grid cell that
/// draws its own focus (the Apple TV's Live TV guide and player picture). One style here, so no page keeps a copy of it.
public struct SwiftlyBareButtonStyle: ButtonStyle {
    public init() {}
    public func makeBody(configuration: Configuration) -> some View { configuration.label }
}

extension ButtonStyle where Self == SwiftlyBareButtonStyle {
    public static var bare: SwiftlyBareButtonStyle { SwiftlyBareButtonStyle() }
}

// MARK: - Rules (pure, so a test can read them)

extension SwiftlyButtonStyle {
    static func height(_ mode: SwiftlyButtonMode, _ size: SwiftlyButtonSize) -> CGFloat {
        #if os(tvOS)
        return SwiftlyPartsTheme.tvHeight(mode, size)
        #else
        return touchHeight(mode, size)
        #endif
    }

    static func touchHeight(_ mode: SwiftlyButtonMode, _ size: SwiftlyButtonSize) -> CGFloat {
        switch (mode, size) {
        case (.play, .compact), (.primary, .compact): SwiftlyTokens.Size.controlHeight
        case (.play, .regular), (.primary, .regular): SwiftlyTokens.Size.primaryHeight
        case (.play, .large), (.primary, .large): SwiftlyPartsTheme.buttonLarge
        case (.icon, .compact): SwiftlyTokens.Size.segment
        case (.icon, .regular): SwiftlyTokens.Size.controlHeight
        case (.icon, .large): SwiftlyTokens.Size.primaryHeight
        case (.secondary, .compact), (.quiet, .compact): SwiftlyTokens.Size.segment
        case (.secondary, .regular), (.quiet, .regular): SwiftlyTokens.Size.controlHeight
        case (.secondary, .large), (.quiet, .large): SwiftlyTokens.Size.primaryHeight
        case (.iconColumn, _): SwiftlyPartsTheme.columnHeight
        }
    }

    static func radius(_ mode: SwiftlyButtonMode, stretches: Bool) -> CGFloat {
        #if os(tvOS)
        // The same corners, one TV step up (the TV radius tokens are the touch ones at the step).
        switch mode {
        case .play, .primary: return SwiftlyTVLook.play
        case .iconColumn: return SwiftlyTokens.TV.Radius.button
        case .secondary: return SwiftlyTVLook.button
        case .icon: return stretches ? SwiftlyTokens.TV.Radius.button : SwiftlyTokens.TV.Radius.pill
        case .quiet: return SwiftlyTokens.TV.Radius.small
        }
        #else
        switch mode {
        case .play, .primary: SwiftlyTokens.Radius.button
        case .secondary: SwiftlyCorner.control
        case .icon: stretches ? SwiftlyTokens.Radius.button : SwiftlyTokens.Radius.pill
        case .quiet: SwiftlyTokens.Radius.small
        case .iconColumn: SwiftlyTokens.Radius.button
        }
        #endif
    }

    static func label(_ mode: SwiftlyButtonMode, _ size: SwiftlyButtonSize) -> TypeToken {
        #if os(tvOS)
        return SwiftlyPartsTheme.tvLabel(mode, size)
        #else
        return touchLabel(mode, size)
        #endif
    }

    static func touchLabel(_ mode: SwiftlyButtonMode, _ size: SwiftlyButtonSize) -> TypeToken {
        switch mode {
        case .play, .primary: size == .compact ? SwiftlyTokens.TypeScale.labelButton : SwiftlyTokens.TypeScale.labelPrimary
        case .secondary, .icon: SwiftlyTokens.TypeScale.labelButton
        case .quiet: SwiftlyTokens.TypeScale.labelLink
        case .iconColumn: SwiftlyTokens.TypeScale.captionMedium
        }
    }

    public static func horizontalPadding(_ mode: SwiftlyButtonMode) -> CGFloat {
        let touch: CGFloat = switch mode {
        case .play, .primary: SwiftlyTokens.Spacing.pageWide
        case .secondary: SwiftlyTokens.Spacing.xl
        case .quiet: SwiftlyTokens.Spacing.md
        case .icon, .iconColumn: 0
        }
        return SwiftlyPartsTheme.tvStepped(touch)
    }

    /// Every shaped button, the action row's fields included, gives under the finger by the same amount.
    static func scale(_ mode: SwiftlyButtonMode = .play, pressed: Bool) -> CGFloat {
        pressed ? SwiftlyTokens.State.pressedScale : 1
    }

    static func shownProgress(_ value: Double?, enabled: Bool) -> Double? {
        guard enabled, let value, value > 0 else { return nil }
        return min(value, 1)
    }

    /// How see-through the white fill is: pressed dims it, hover on a pointer takes a little off.
    static func fillOpacity(pressed: Bool, hovering: Bool) -> Double {
        if pressed { return Double(SwiftlyTokens.State.pressedPrimary) }
        return hovering ? Double(SwiftlyPartsTheme.hoverFill) : 1
    }

    /// The whole button's opacity: a disabled grey or text button fades (the white one falls back to the locked fill instead).
    static func wholeOpacity(_ mode: SwiftlyButtonMode, enabled: Bool, pressed: Bool) -> Double {
        if !enabled { return mode == .play || mode == .primary ? 1 : Double(SwiftlyTokens.State.disabledOpacity) }
        return mode == .quiet && pressed ? Double(SwiftlyTokens.State.pressedDim) : 1
    }

    /// The label's own opacity: an action-row field dims only its glyph and word when pressed, its surface stays.
    static func labelOpacity(_ mode: SwiftlyButtonMode, pressed: Bool, loading: Bool) -> Double {
        if loading { return 0 }
        return mode == .iconColumn && pressed ? Double(SwiftlyTokens.State.pressedDim) : 1
    }
}

// MARK: - Drawing

struct SwiftlyButtonBody: View {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    #endif
    #if !os(tvOS)
    @State private var hovering = false
    #endif
    let configuration: ButtonStyleConfiguration
    let spec: SwiftlyButtonStyle

    private var size: SwiftlyButtonSize { spec.size ?? .platform }
    private var mode: SwiftlyButtonMode { spec.mode }
    private var pressed: Bool { configuration.isPressed && enabled && !spec.loading }
    private var isHovering: Bool {
        #if os(tvOS)
        false
        #else
        hovering && enabled
        #endif
    }
    private var fillMode: Bool { mode == .play || mode == .primary }
    /// Apple TV: the play button is white only while focused; at rest it is the round buttons' glass with a white label,
    /// so only the focused element is white.
    private var whiteFilled: Bool {
        #if os(tvOS)
        fillMode && (focused || !enabled)
        #else
        fillMode
        #endif
    }

    /// Apple TV: a grey or bare button takes the white surface when focused (the label turns dark), as every tvOS
    /// button does; the play button takes the same white from `surfaceColor`.
    private var tvFocusedSurface: Bool {
        #if os(tvOS)
        focused && enabled && !whiteFilled && mode != .iconColumn
        #else
        false
        #endif
    }

    /// Apple TV: a grey button at rest is the shared glass instead (the look of 86fc803dc and of the player's round
    /// buttons); focused it turns white like every tvOS button.
    private var tvGlass: Bool { tvGlassAtRest && !focused }

    private var tvGlassAtRest: Bool {
        #if os(tvOS)
        enabled && !spec.open && (mode == .secondary || (mode == .icon && spec.filled) || fillMode)
        #else
        false
        #endif
    }

    private var labelColor: Color {
        if tvFocusedSurface { return SwiftlyTokens.Colors.surfaceBase.color }
        if whiteFilled { return enabled ? spec.look.labelOnFill : SwiftlyTokens.Colors.textTertiary.color }
        // On the shared glass the word and the symbol are pure white (`text.on-glass`); a tinted glyph keeps its accent.
        if tvGlass, !spec.tinted { return SwiftlyTokens.Colors.textOnGlass.color }
        switch mode {
        case .quiet: return spec.tinted ? spec.look.accent : SwiftlyTokens.Colors.textSecondary.color
        default: return spec.tinted ? spec.look.accent : SwiftlyTokens.Colors.textPrimary.color
        }
    }

    private var surfaceColor: Color {
        if tvFocusedSurface { return SwiftlyPartsTheme.tvFocusWhite }
        #if os(tvOS)
        // A field of the action row: the lighter surface the iPad shows while its menu is open, here while focused.
        if mode == .iconColumn && focused && enabled { return SwiftlyPartsTheme.tvColumnFocus }
        #endif
        switch mode {
        case .play, .primary:
            #if os(tvOS)
            // White only while focused, so it is the TV's one focus white.
            let fill = SwiftlyPartsTheme.tvFocusWhite
            #else
            let fill = SwiftlyPartsTheme.buttonFill
            #endif
            return enabled ? fill.opacity(SwiftlyButtonStyle.fillOpacity(pressed: pressed, hovering: isHovering))
                           : spec.look.lockedFill
        case .secondary, .icon:
            if mode == .icon && !spec.filled {
                return (pressed || spec.open) ? SwiftlyTokens.Colors.surfaceFocus.color : (isHovering ? SwiftlyTokens.Colors.surfaceHover.color : .clear)
            }
            return pressed ? spec.look.pressedSurface : spec.look.surface
        case .quiet:
            return isHovering ? SwiftlyTokens.Colors.surfaceHover.color : .clear
        case .iconColumn:
            return spec.open ? SwiftlyTokens.Colors.surfaceFocus.color : (isHovering ? SwiftlyTokens.Colors.surfaceHover.color : .clear)
        }
    }

    /// A pointer over a grey surface lays the hover tone on top of it.
    private var hoverTone: Color {
        (isHovering && !pressed && (mode == .secondary || (mode == .icon && spec.filled)))
            ? SwiftlyTokens.Colors.surfaceHover.color : .clear
    }

    private var shape: RoundedRectangle {
        RoundedRectangle(cornerRadius: spec.radius ?? SwiftlyButtonStyle.radius(mode, stretches: spec.stretches), style: .continuous)
    }

    @ViewBuilder private var content: some View {
        let token = SwiftlyButtonStyle.label(mode, size)
        if mode == .play {
            let glyphSize = SwiftlyPartsTheme.tvStepped(SwiftlyPartsTheme.playGlyph)
            HStack(spacing: SwiftlyPartsTheme.tvStepped(SwiftlyPartsTheme.playGlyphGap)) {
                if let glyph = spec.glyph {
                    glyph.font(.system(size: glyphSize, weight: .semibold)).accessibilityHidden(true)
                } else {
                    SwiftlyPlayGlyph(height: glyphSize).accessibilityHidden(true)
                }
                configuration.label.partText(token).lineLimit(1).minimumScaleFactor(0.8)
            }
        } else if mode == .iconColumn {
            configuration.label
        } else if mode == .icon {
            configuration.label.font(.system(size: iconGlyph, weight: .semibold))
        } else {
            configuration.label.partText(token).lineLimit(1).minimumScaleFactor(0.8)
        }
    }

    private var iconGlyph: CGFloat {
        let touch: CGFloat = switch size {
        case .compact: SwiftlyPartsTheme.iconGlyphSmall
        case .regular: SwiftlyPartsTheme.iconGlyph
        case .large: SwiftlyPartsTheme.iconGlyphLarge
        }
        return SwiftlyPartsTheme.tvStepped(touch)
    }

    /// The play button runs the full row on a narrow screen; from regular width on (iPad, TV) it takes at most
    /// `wideButtonShare` of the row, so it never stretches across a big screen.
    private var capsWidth: Bool {
        guard mode == .play, spec.stretches else { return false }
        #if os(iOS)
        // The title page holds button and action row in one block of this width (`titleActionBlock`): a cap here would
        // halve the block again, and inside a menu label it measured to the label's own width.
        return false
        #else
        // The Mac's pages and sheets, and the TV's action block, give the button its width (a frame); halving that frame
        // cut the label ("Absp...").
        return false
        #endif
    }

    var body: some View {
        if capsWidth {
            SwiftlyShareCap(share: SwiftlyPartsTheme.wideButtonShare) { drawn }
        } else {
            drawn
        }
    }

    @ViewBuilder private var drawn: some View {
        let height = SwiftlyButtonStyle.height(mode, size)
        let isIcon = mode == .icon
        content
            .opacity(SwiftlyButtonStyle.labelOpacity(mode, pressed: pressed, loading: spec.loading))
            .foregroundStyle(labelColor)
            #if os(tvOS)
            .animation(nil, value: focused)   // with its surface
            #endif
            .padding(.horizontal, spec.stretches ? .zero : SwiftlyButtonStyle.horizontalPadding(mode))
            .frame(width: isIcon && !spec.stretches ? (spec.width ?? height) : nil)
            .frame(maxWidth: spec.stretches ? .infinity : nil, minHeight: height)
            .background {
                ZStack(alignment: .bottom) {
                    #if os(tvOS)
                    // Glass and white change at once. Cross-faded, the glass brought its rim in over the white one still going.
                    if tvGlassAtRest {
                        Group {
                            // "Abspielen" at rest stands on a page's own picture or colour: the lighter glass.
                            if fillMode { Color.clear.swiftlyCoverGlass(in: shape) } else { Color.clear.swiftlyGlass(.knopf, in: shape) }
                        }
                        .opacity(tvGlass ? 1 : 0)
                        .animation(nil, value: tvGlass)
                    }
                    #else
                    shape.fill(surfaceColor)
                    #endif
                    shape.fill(hoverTone)
                    if fillMode, let shown = SwiftlyButtonStyle.shownProgress(spec.progress, enabled: enabled) {
                        Rectangle().fill(SwiftlyPartsTheme.progressTrackOnFill)
                            .frame(height: SwiftlyTokens.Size.buttonProgress)
                            .overlay(alignment: .leading) {
                                GeometryReader { box in
                                    Rectangle().fill(spec.look.accent).frame(width: box.size.width * shown)
                                }
                            }
                    }
                }
                .clipShape(shape)
                #if os(tvOS)
                // The one faint shadow of a focused thing (no ring and no growth on the TV: the white surface carries the focus).
                // On the surface only: on the whole button the see-through white let the words throw one too, and on the glass it
                // put the blend layers into a group of their own for as long as it faded, which drew them as a bright second rim.
                .background {
                    if !tvGlass {
                        shape.fill(surfaceColor)
                            .shadow(color: .black.opacity(focused ? SwiftlyPartsTheme.tvLiftShadow : 0), radius: 6, y: 2)
                            .transition(.identity)
                    }
                }
                #endif
            }
            .overlay {
                if spec.loading {
                    SwiftlySpinner(color: whiteFilled ? spec.look.labelOnFill : SwiftlyTokens.Colors.textSecondary.color,
                                   diameter: isIcon ? SwiftlyPartsTheme.spinnerSmall : SwiftlyPartsTheme.spinner)
                }
            }
            .opacity(SwiftlyButtonStyle.wholeOpacity(mode, enabled: enabled, pressed: configuration.isPressed))
            .scaleEffect(SwiftlyMotion.pressScale(SwiftlyButtonStyle.scale(mode, pressed: pressed), pressed: pressed, reduceMotion: reduceMotion) * focusScale)
            .contentShape(shape)
            .allowsHitTesting(!spec.loading)
            #if !os(tvOS)
            .onHover { hovering = $0 }
            #endif
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion), value: pressed)
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: isHovering)
            .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: focused)
    }

    private var focusScale: CGFloat {
        #if os(tvOS)
        focused ? SwiftlyPartsTheme.tvButtonFocusScale : 1
        #else
        1
        #endif
    }
}

/// The app's play icon in the label colour, `height` points tall as drawn (not as a font size) and framed by its drawn
/// edges, so the gap to the label is the gap one sees. There is no stand-in: a target that builds the button must carry
/// the app's icons (`Werkzeuge/lint-project-targets.py` checks it).
struct SwiftlyPlayGlyph: View {
    static let asset = "icon.play.fill"
    /// The drawn shape per point of font size, from the symbol's own path: height, width, and how far its middle sits
    /// right of the middle between the symbol's margins.
    private static let drawn = (height: 0.923, width: 0.835, shift: 0.0467)
    let height: CGFloat

    var body: some View {
        let size = height / Self.drawn.height
        Image(Self.asset)
            .font(.system(size: size))
            .imageScale(.medium)
            .offset(x: -size * Self.drawn.shift)
            .frame(width: size * Self.drawn.width, height: height)
    }
}

// MARK: - The view that wraps a Button (title, glyph, accessibility in one place)

/// A button with the family's style: a title, a glyph, or both. The accessibility label is the title.
public struct SwiftlyButton: View {
    private let title: LocalizedStringKey
    private let glyph: Image?
    private let trailing: Text?
    private let caption: LocalizedStringKey?
    private let selected: Bool
    private let style: SwiftlyButtonStyle
    private let columnGlyph: AnyView?
    private let action: () -> Void
    @ScaledMetric(relativeTo: .caption) private var columnGlyphSize = SwiftlyPartsTheme.iconGlyph
    @Environment(\.dynamicTypeSize) private var typeSize

    /// - Parameters:
    ///   - title: the word, and the accessibility label (an icon button draws no word, unless `caption` is set).
    ///   - caption: icon mode only: a small word under the glyph.
    public init(_ title: LocalizedStringKey, glyph: Image? = nil, trailing: Text? = nil, caption: LocalizedStringKey? = nil,
                selected: Bool = false, style: SwiftlyButtonStyle, action: @escaping () -> Void) {
        self.caption = caption
        self.title = title
        self.glyph = glyph
        self.trailing = trailing
        self.selected = selected
        self.style = style
        self.columnGlyph = nil
        self.action = action
    }

    /// An action-row field (`.iconColumn`) whose glyph is a view of its own (a progress ring in place of the arrow).
    public init<Glyph: View>(_ title: LocalizedStringKey, columnGlyph: Glyph, caption: LocalizedStringKey,
                             selected: Bool = false, style: SwiftlyButtonStyle, action: @escaping () -> Void) {
        self.title = title
        self.glyph = nil
        self.trailing = nil
        self.caption = caption
        self.selected = selected
        self.style = style
        self.columnGlyph = AnyView(columnGlyph)
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            if style.mode == .iconColumn {
                VStack(spacing: SwiftlyPartsTheme.columnGap) {
                    Group {
                        if let columnGlyph { columnGlyph } else if let glyph { glyph }
                    }
                    .font(.system(size: SwiftlyPartsTheme.tvColumnGlyph(columnGlyphSize)))
                    .frame(width: SwiftlyPartsTheme.tvColumnGlyph(columnGlyphSize), height: SwiftlyPartsTheme.tvColumnGlyph(columnGlyphSize))
                    .accessibilityHidden(true)
                    if let caption {
                        Text(caption).partText(SwiftlyButtonStyle.label(.iconColumn, .regular))
                            .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                            .lineLimit(typeSize.isAccessibilitySize ? nil : 1)
                            .minimumScaleFactor(typeSize.isAccessibilitySize ? 1 : 0.8)
                    }
                }
            } else if style.mode == .icon, let glyph {
                if let caption {
                    VStack(spacing: SwiftlyTokens.Spacing.xs / 2) {
                        glyph
                        Text(caption).partText(SwiftlyTokens.TypeScale.labelTile).lineLimit(1).minimumScaleFactor(0.8)
                    }
                } else {
                    glyph
                }
            } else if let glyph, style.mode != .play {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    glyph.accessibilityHidden(true)
                    Text(title)
                    if let trailing { trailing }
                }
            } else {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Text(title)
                    if let trailing { trailing }
                }
            }
        }
        .buttonStyle(style)
        .accessibilityLabel(Text(title))
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }
}

/// Lays its one child out at `share` of the offered width (the play button on a wide screen); height as the child needs.
struct SwiftlyShareCap: Layout {
    var share: CGFloat

    private func offer(_ proposal: ProposedViewSize) -> ProposedViewSize {
        ProposedViewSize(width: proposal.width.map { $0 * share }, height: proposal.height)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        subviews.first?.sizeThatFits(offer(proposal)) ?? .zero
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: offer(ProposedViewSize(bounds.size)))
    }
}

/// The action row under the play button: its fields share the width equally, `columnGap` apart.
public struct SwiftlyActionRow<Content: View>: View {
    private let content: Content
    public init(@ViewBuilder content: () -> Content) { self.content = content() }
    public var body: some View {
        HStack(spacing: SwiftlyPartsTheme.columnGap) { content }
    }
}

/// The action row of a movie or series page: Merken, Gesehen, Laden, Mehr, as `.iconColumn` buttons. The app passes the
/// glyphs, the look and what a tap does (with its haptic).
public struct SwiftlyTitleActionRow: View {
    public struct Field {
        public var glyph: AnyView
        public var title: LocalizedStringKey
        public var caption: LocalizedStringKey
        public var selected: Bool
        public var open: Bool
        /// Spoken after the label (VoiceOver), e.g. the download state; empty says nothing.
        public var value: String
        public var action: () -> Void
        /// What the page hangs on the button (the anchor of the menu).
        public var decorate: (AnyView) -> AnyView
        public init(glyph: AnyView, title: LocalizedStringKey, caption: LocalizedStringKey, selected: Bool = false,
                    open: Bool = false, value: String = "", decorate: @escaping (AnyView) -> AnyView = { $0 }, action: @escaping () -> Void) {
            self.decorate = decorate
            self.glyph = glyph; self.title = title; self.caption = caption
            self.selected = selected; self.open = open; self.value = value; self.action = action
        }
    }

    private let fields: [Field]
    private let style: (Bool, Bool) -> SwiftlyButtonStyle
    private let across: Int
    /// `style(selected, open)` gives the app's look for one field; `across`: how many stand side by side at accessibility sizes.
    public init(_ fields: [Field], across: Int = 2, style: @escaping (Bool, Bool) -> SwiftlyButtonStyle) {
        self.fields = fields
        self.across = max(1, across)
        self.style = style
    }

    @Environment(\.dynamicTypeSize) private var typeSize

    private func button(_ field: Field) -> some View {
        field.decorate(AnyView(
            SwiftlyButton(field.title, columnGlyph: field.glyph, caption: field.caption,
                          selected: field.selected, style: style(field.selected, field.open),
                          action: field.action)
                .accessibilityValue(Text(verbatim: field.value))))
    }

    public var body: some View {
        if typeSize.isAccessibilitySize {
            // Four captions do not fit side by side at accessibility sizes: `across` by `across`, every field the same width.
            let gap = SwiftlyPartsTheme.columnGap
            Grid(horizontalSpacing: gap, verticalSpacing: gap) {
                ForEach(Array(stride(from: 0, to: fields.count, by: across)), id: \.self) { start in
                    GridRow {
                        ForEach(start..<min(start + across, fields.count), id: \.self) { index in
                            button(fields[index]).frame(maxWidth: .infinity)
                        }
                    }
                }
            }
        } else {
            SwiftlyActionRow {
                ForEach(Array(fields.enumerated()), id: \.offset) { pair in button(pair.element) }
            }
        }
    }
}

/// The Mac's press look for a row whose whole label is one button: the content dims briefly instead of getting a fill
/// behind it. While the keyboard drives (`markShown`), the focused button shows the quiet hover surface, so a
/// keyboard-only user can see where they are.
public struct SwiftlyDimPressStyle: ButtonStyle {
    public var markShown: Bool
    public init(markShown: Bool = false) { self.markShown = markShown }

    public func makeBody(configuration: Configuration) -> some View {
        Face(pressed: configuration.isPressed, markShown: markShown) { configuration.label }
    }

    private struct Face<Content: View>: View {
        let pressed: Bool
        let markShown: Bool
        @ViewBuilder let content: Content
        @Environment(\.isFocused) private var focusedRaw
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        private var focused: Bool { focusedRaw && markShown }

        var body: some View {
            content
                .opacity(pressed ? SwiftlyPartsTheme.dimPressed : 1)
                .background(SwiftlyTokens.Colors.surfaceHover.color.opacity(focused ? 1 : 0),
                            in: RoundedRectangle(cornerRadius: SwiftlyCorner.control, style: .continuous))
                .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion),
                           value: pressed)
        }
    }
}

extension ButtonStyle where Self == SwiftlyDimPressStyle {
    /// The Mac press look: dim, no fill. See ``SwiftlyDimPressStyle``.
    public static func mac(markShown: Bool = false) -> SwiftlyDimPressStyle { SwiftlyDimPressStyle(markShown: markShown) }
}

/// Press feedback of a plain label that has no shape of its own (a list line, text on artwork): a faint wash of the
/// text colour, or the whole label dims when it sits on artwork. No scale. Feedback starts a short hold-off after
/// touch-down (`SwiftlyTokens.Motion.pressHoldOff.response`), so a finger that starts a scroll does not flash the rows; the release runs out.
public struct SwiftlyWashPressStyle: ButtonStyle {
    public enum Kind: Sendable {
        /// Faint wash behind the label.
        case wash
        /// Label dims (text on artwork, a row that is tapped to select or play).
        case dim
        /// No feedback: the same label while a tap does nothing, so the view stays one view when it switches.
        case still
    }
    public var kind: Kind
    public init(_ kind: Kind = .wash) { self.kind = kind }

    public func makeBody(configuration: Configuration) -> some View {
        Face(pressed: configuration.isPressed, kind: kind) { configuration.label }
    }

    private struct Face<Content: View>: View {
        let pressed: Bool
        let kind: Kind
        @ViewBuilder let content: Content
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        /// The pressed look, shown once the finger has stayed down for the hold-off.
        @State private var shown = false
        /// A pointer rests on it (trackpad, mouse, the Mac running the iPad app); a finger never hovers.
        @State private var hovering = false

        /// The wash: the hover tone under a pointer, the stronger press tone on press.
        private var wash: Double {
            guard kind == .wash else { return 0 }
            if shown { return SwiftlyPartsTheme.washPressed * 1.6 }
            return hovering ? SwiftlyPartsTheme.washPressed : 0
        }

        var body: some View {
            content
                // Rounded like every other surface: a hover or press wash was a hard rectangle with sharp corners (Pruefer Mac, episode rows).
                .background(SwiftlyTokens.Colors.textPrimary.color.opacity(wash),
                            in: RoundedRectangle(cornerRadius: SwiftlyCorner.control, style: .continuous))
                .opacity(kind == .dim && shown ? SwiftlyPartsTheme.dimPressed : 1)
                .animation(shown ? nil : SwiftlyMotion.resolve(SwiftlyMotion.press, reduceMotion: reduceMotion), value: shown)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: hovering)
                .pointerHover { hovering = kind != .still && $0 }
                .task(id: pressed) {
                    guard pressed, kind != .still else { shown = false; return }
                    // The hold-off keeps a finger that starts a scroll from flashing the rows. A pointer click never scrolls,
                    // so under a pointer the press shows at once, with no transition.
                    if !hovering { try? await Task.sleep(for: .seconds(SwiftlyTokens.Motion.pressHoldOff.response)) }
                    if !Task.isCancelled { shown = true }
                }
        }
    }
}

extension ButtonStyle where Self == SwiftlyWashPressStyle {
    public static var swiftlyWash: SwiftlyWashPressStyle { SwiftlyWashPressStyle(.wash) }
    public static func swiftlyWash(_ kind: SwiftlyWashPressStyle.Kind) -> SwiftlyWashPressStyle { SwiftlyWashPressStyle(kind) }
}
