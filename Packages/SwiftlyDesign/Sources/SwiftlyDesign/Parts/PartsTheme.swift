import SwiftUI

/// Values the five parts share that no design token names yet. They live here, in the package theme, and not in
/// `design/tokens/tokens.json`: a value that two parts need gets a name once, never a number inside a view.
public enum SwiftlyPartsTheme {
    /// The primary button's fill: white, as the button has always been (`text.primary` is F5F5F7, slightly off).
    public static let buttonFill = SwiftlyTokens.Colors.baseWhite.color
    /// The unfilled rest of the progress line inside the button's bottom edge.
    public static let progressTrackOnFill = SwiftlyTokens.Colors.buttonProgressTrack.color
    /// A pointer over the white button: a little less than full.
    public static let hoverFill: CGFloat = 0.9
    /// The poster of a poster row, compact (a report) and regular (a request).
    public static let posterRowCompact = CGSize(width: 48, height: 72)
    public static let posterRowRegular = CGSize(width: 64, height: 96)
    /// The text bars under a skeleton poster.
    public static let skeletonPosterBarCorner: CGFloat = 3
    public static let skeletonTitleBar: CGFloat = 12
    public static let skeletonSecondBar: CGFloat = 48
    public static let skeletonSecondBarHeight: CGFloat = 10
    /// Opacity of a dimmed-on-press label (the Mac press look).
    public static let dimPressed: Double = 0.6
    /// Hairline edge of a floating glass capsule.
    public static let floatEdge: CGFloat = 0.5
    /// Veil of the text wash under the finger (share of the primary text colour).
    public static let washPressed: Double = 0.06
    /// The large button (the Mac detail page's start button); between the primary 52 and a hero.
    public static let buttonLarge: CGFloat = 56
    /// Play glyph size and its gap to the label.
    public static let playGlyph: CGFloat = 17
    public static let playGlyphGap: CGFloat = 8
    /// Largest share of the row the play button takes from regular width on (half the length on big screens).
    public static let wideButtonShare: CGFloat = 0.5
    /// Glyph sizes of the icon button: compact, regular, large.
    public static let iconGlyphSmall: CGFloat = 16
    public static let iconGlyph: CGFloat = 20
    public static let iconGlyphLarge: CGFloat = 22
    /// The action row's field (`SwiftlyButtonMode.iconColumn`): its height (the play button's above it), and the gap
    /// between glyph and word and between fields.
    public static let columnHeight: CGFloat = SwiftlyTokens.Size.primaryHeight
    public static let columnGap: CGFloat = 5
    /// The facts line: gap between facts, between a glyph and its word, the glyph size.
    public static let factsGap: CGFloat = 14
    /// Least height of a label/value fact row.
    public static let factRowMin: CGFloat = 36
    public static let factsInnerGap: CGFloat = 5
    public static let factsGlyph: CGFloat = 13
    /// Loading spinner diameters: on a wide button, on an icon button.
    public static let spinner: CGFloat = 18
    public static let spinnerSmall: CGFloat = 14
    /// The ring's line width.
    public static let spinnerLine: CGFloat = 2

    // MARK: Skeleton
    /// Lowest opacity of a breathing placeholder; one breath is `motion.skeleton` (1.4 s).
    public static let skeletonLow: Double = Double(SwiftlyTokens.State.skeletonLow)
    /// The band of light over placeholder bars: share of the width, seconds for one pass.
    public static let lightWidth: CGFloat = 0.55
    public static let lightPass: Double = 1.8
    /// Channel row: room for the number, the logo, the lines.
    public static let skeletonChannelLead: CGFloat = 54
    public static let skeletonLogo = CGSize(width: 64, height: 40)
    public static let skeletonTitleWidth: CGFloat = 170
    public static let skeletonTitleHeight: CGFloat = 12
    public static let skeletonSubWidth: CGFloat = 120
    public static let skeletonSubHeight: CGFloat = 10
    public static let skeletonLineCorner: CGFloat = 3
    public static let skeletonBarCorner: CGFloat = 2
    /// Guide grid: the channel mark in the first column.
    public static let skeletonGuideLogo = CGSize(width: 32, height: 24)
    public static let skeletonGuideLead: CGFloat = 6
    /// Card stack: how much darker each card behind is, how much smaller, the shadow.
    public static let skeletonDepthStep: Double = 0.10
    public static let skeletonScaleStep: CGFloat = 0.05
    public static let skeletonShadow: Double = 0.28
    public static let skeletonShadowDrop: CGFloat = 3

    // MARK: Status page
    /// The icon inside the disc, the plate of a problem card, the text column.
    public static let statusSymbol: CGFloat = 28
    public static let statusSymbolInline: CGFloat = 30
    public static let statusPlate: CGFloat = 52
    public static let statusPlateSymbol: CGFloat = 22
    public static let statusTextWidth: CGFloat = 300
    public static let statusTextWidthWide: CGFloat = 360
    /// The Apple TV set is the phone set at this factor (ten feet instead of one arm).
    public static let tvScale: CGFloat = 2
    /// The entrance of a whole status page: fade and scale from here (never from 0).
    public static let statusEntryScale: CGFloat = 0.97
    /// The icon dims to this while the page tries again.
    public static let statusBusy: Double = 0.45
    /// Inline hint: space above.
    public static let statusInlineTop: CGFloat = 40

    /// tvOS focus: the ring stands this far outside the button; a white surface does not grow (`tvButtonFocusScale`).
    public static let focusOffset: CGFloat = 3
    public static let focusScale: CGFloat = tvButtonFocusScale
    /// **Whatever turns white on focus on Apple TV does not grow, and its white is a calmer 88 %**: buttons, chips, tabs, rows,
    /// menus and keys share this one surface. Only the surface is see-through, the dark ink on it stays opaque. Pictures (tiles,
    /// people) keep their growth. Both numbers mirror `Werkzeuge/tv-spec.json` (`focusPillWhite`, `focusPillMagnifier`), which
    /// Android TV reads too; `gen-tv-spec.sh --check` fails when they drift.
    public static let tvFocusWhiteOpacity: Double = 0.88
    public static let tvFocusWhite = SwiftlyTokens.Colors.baseWhite.color.opacity(tvFocusWhiteOpacity)
    /// The Apple TV button: label, grey at rest, no growth on focus, press, the one faint shadow of a focused thing.
    public static let tvButtonLabel = TypeToken(size: 30, weight: .semibold, tracking: 0, lineHeight: 36)
    public static let tvButtonRest: Double = 0.10
    public static let tvButtonFocusScale: CGFloat = 1
    public static let tvPressedScale: CGFloat = 0.97
    public static let tvLiftShadow: Double = 0.12
    /// The Apple TV set of the button family: the touch sizes one step up (ten feet instead of an arm's length), the text
    /// never under the TV's 29 pt floor. One table, read by the family's rules; no TV copy of a part.
    public static let tvStep: CGFloat = 1.5
    /// **One factor for all type and spacing on the TV**: the token set's own TV factor (2). Every text keeps the
    /// iPad's ratios (title 28 : heading 20 : body 15 becomes 56 : 40 : 30); sizes and radii keep `tvStep`.
    public static let tvTypeStep: CGFloat = SwiftlyTokens.TV.factor
    /// A type token at the TV's type factor; the same token elsewhere.
    public static func tvType(_ token: TypeToken) -> TypeToken {
        #if os(tvOS)
        let size = Double(token.size * tvTypeStep)
        return TypeToken(size: size, weight: token.weight, tracking: Double(token.tracking * tvTypeStep),
                         lineHeight: Double(token.lineHeight * tvTypeStep))
        #else
        token
        #endif
    }

    /// A spacing token at the TV's type factor, so gaps grow with the text they separate.
    public static func tvSpaced(_ value: CGFloat) -> CGFloat {
        #if os(tvOS)
        value * tvTypeStep
        #else
        value
        #endif
    }
    public static func tvStepped(_ value: CGFloat) -> CGFloat {
        #if os(tvOS)
        value * tvStep
        #else
        value
        #endif
    }
    public static func tvHeight(_ mode: SwiftlyButtonMode, _ size: SwiftlyButtonSize) -> CGFloat {
        switch (mode, size) {
        case (.play, .compact), (.primary, .compact): 66
        case (.play, .regular), (.primary, .regular): 80
        case (.play, .large), (.primary, .large): 88
        case (.iconColumn, _): 116
        case (_, .compact): 56
        case (_, .regular): 66
        case (_, .large): 80  // as high as Play beside it
        }
    }
    public static func tvLabel(_ mode: SwiftlyButtonMode, _ size: SwiftlyButtonSize) -> TypeToken {
        switch mode {
        case .play, .primary: tvType(SwiftlyTokens.TypeScale.labelPrimary)  // 17 × 1.5, at least 29
        case .iconColumn: TypeToken(size: 29, weight: .regular, tracking: 0, lineHeight: 34)
        default: tvButtonLabel
        }
    }
    /// The glyph of an action-row field keeps the iPad's proportion to its word (20 to 13): at the TV's 29 pt word, 44.
    public static func tvColumnGlyph(_ touch: CGFloat) -> CGFloat {
        #if os(tvOS)
        touch * 29 / 13
        #else
        touch
        #endif
    }
    /// A focused field of the action row (its iPad look while the menu is open, a touch stronger at ten feet).
    public static let tvColumnFocus = SwiftlyTokens.Colors.focusTvColumn.color
    /// The switch knob.
    public static let knobFill = buttonFill

    /// Gap between a chip's icon and its word.
    public static let chipIconGap: CGFloat = 6
    /// A chip is 32 pt tall; the touch target reaches this far above and below it (32 + 2 x 7 = 46).
    public static let chipTouchExtra: CGFloat = 7

    /// Inner padding of the segmented control around its segments.
    public static let segmentInset: CGFloat = 3

    /// Page tabs: space under the label before the line, reach of the touch target above the label, gap between the
    /// label and its chevron, the middle gap of the three the row tries, thickness of the line.
    public static let tabBottom: CGFloat = 11
    public static let tabTouchReach: CGFloat = 15
    public static let tabChevronGap: CGFloat = 5
    public static let tabGapMiddle: CGFloat = 18
    public static let tabLine: CGFloat = 2
    public static let tabHairline: CGFloat = 1

    /// Field: gap between the leading icon and the entry, width of the icon column, size of the small trailing icons.
    public static let fieldIconGap: CGFloat = SwiftlyTokens.Spacing.md
    public static let fieldIconColumn: CGFloat = 20
    public static let fieldTrailingGlyph: CGFloat = 17
    /// Width of the focus line: 2 instead of 1, so focus does not depend on colour alone.
    public static let fieldFocusLine: CGFloat = 2

    /// Width of the icon (or check) column in a row: the labels start at the same x with or without an icon.
    public static let rowIconColumn: CGFloat = 26


    // MARK: Rows
    /// Glyph size in the icon column of a row on touch and Mac; the Apple TV set is twice that (as the app has always had).
    public static let rowIconSize: CGFloat = 20
    public static let rowIconTV: CGFloat = 40
    public static let rowIconColumnTV: CGFloat = 52
    /// Row height on the Mac (the pointer is more exact than a finger) and on Apple TV.
    public static let rowHeightMac: CGFloat = 48
    public static let rowHeightTV: CGFloat = 84
    /// Apple TV rows: gap between icon, title and value, side inset (the focus surface fills the row), gap value to arrow.
    public static let rowGapTV: CGFloat = 28
    public static let rowInsetTV: CGFloat = 26
    public static let rowValueGapTV: CGFloat = 12
    public static let rowTitleTV = TypeToken(size: 30, weight: .medium, tracking: 0, lineHeight: 36)
    public static let rowUnderTV = TypeToken(size: 24, weight: .regular, tracking: 0, lineHeight: 30)
    public static let rowGroupTitleTV = TypeToken(size: 44, weight: .bold, tracking: -0.4, lineHeight: 52)
    public static let rowGroupTitleGapTV: CGFloat = 20
    /// The settings group on Apple TV: its rows' corner plus the 10 around them.
    public static let rowGroupRadiusTV: CGFloat = SwiftlyTVLook.group
    /// The arrow at the end of a row: touch and Mac, Apple TV.
    public static let rowArrow = TypeToken(size: 13, weight: .semibold, tracking: 0, lineHeight: 16)
    public static let rowArrowTV = TypeToken(size: 24, weight: .semibold, tracking: 0, lineHeight: 30)
    /// Apple TV focus on a row: radius of the white surface, scale, the opacity of a locked row.
    public static let rowFocusRadius: CGFloat = SwiftlyTVLook.row
    public static let rowFocusScale: CGFloat = tvButtonFocusScale   // a focused settings row turns white only, it does not grow
    public static let rowLockedTV: Double = 0.4

    /// The label of a plain pick-list row while it holds focus.
    public static let rowPlainFocusedTV = TypeToken(size: 30, weight: .semibold, tracking: 0, lineHeight: 36)
    /// The line between rows.
    public static let rowHairline: CGFloat = 1

    // MARK: Switch
    /// Mac and Apple TV tracks (the touch switch is `SwiftlyTokens.Size.switch*`).
    public static let switchMac = CGSize(width: 38, height: 22)
    public static let switchKnobMac: CGFloat = 16
    public static let switchInsetMac: CGFloat = 3
    public static let switchTV = CGSize(width: 84, height: 50)
    public static let switchKnobTV: CGFloat = 42
    public static let switchInsetTV: CGFloat = 4
    public static let switchOffOnFocusTV: Double = 0.18
    public static let switchLockedOn: Double = 0.35
    public static let switchLockedKnob: Double = 0.35
    // MARK: Menu
    /// Rows of the menu: the slot of the check or the glyph before a label, the extra padding of a two-line row, the gap
    /// between choices, the inset of a step row, the gap between a footer glyph and its word, the device glyph slot.
    static let menuCheckSlot: CGFloat = 18
    static let menuRowPadV: CGFloat = 6
    static let menuCapsuleGap: CGFloat = 6
    static let menuStepInset: CGFloat = 2
    static let menuFooterGap: CGFloat = 7
    static let menuDeviceSlot: CGFloat = 17
    /// The readout of a step row ("0,3 s"): 28 pt, semibold.
    static let menuReadout = TypeToken(size: 28, weight: .semibold, tracking: 0, lineHeight: 32)


    // MARK: Sheet and toast
    /// The handle of a sheet: a pill, white at this strength (darker than the card would read as a hole), and its place.
    public static let sheetHandle = CGSize(width: 36, height: 5)
    public static let sheetHandleOpacity: Double = 0.18
    public static let sheetHandleTop: CGFloat = 8
    /// The card's surface runs this far below the screen: the opening spring overshoots, nothing may shine through.
    public static let sheetBleed: CGFloat = 400
    /// Width of the card on a regular-width screen (iPad, a large phone turned); the Mac's window sheet; the TV's panel.
    public static let sheetWidthRegular: CGFloat = 600
    /// A sheet opened as a menu at the pointer (Mac): a pick list, not a card.
    public static let menuAtPointerWidth: CGFloat = 320
    public static let sheetWidthMac: CGFloat = 480
    public static let sheetWidthTV: CGFloat = 900
    /// A pull of this share of the card's height, or a flick faster than `sheetFlick` points per second, closes it.
    public static let sheetCloseShare: CGFloat = 0.25
    public static let sheetFlick: CGFloat = 700
    /// Rubber band upward (the share `UIScrollView` uses) and the spring that takes over the finger's momentum.
    public static let sheetRubber: CGFloat = 0.55
    public static let sheetSpringStiffness: Double = 280
    public static let sheetSpringDamping: Double = 32
    public static let sheetMomentumLimit: Double = 25
    /// The card is put in place one beat after `opened` flips, so it measures itself below the screen first.
    public static let sheetSettle: Duration = .milliseconds(16)
    /// A list in a sheet is as tall as its rows, at most this.
    public static let sheetListMax: CGFloat = 420
    /// The fade at the edge of a sheet list: its depth, and the travel over which it comes in (in steps of a tenth).
    public static let sheetFadeDepth: CGFloat = 36
    public static let sheetFadeTravel: CGFloat = 24
    /// Heading: space above (the handle already gave 13) and below; an extra line of words under it.
    public static let sheetTitleTop: CGFloat = 4
    public static let sheetTitleBottom: CGFloat = 14
    /// The Mac's menu box: under the title and under the note, and under the last row.
    public static let sheetTitleBottomBox: CGFloat = 6
    public static let sheetBoxBottom: CGFloat = 6
    /// Without a handle above (Mac window, TV panel) the heading carries its own space above.
    public static let sheetTitleTopPanel: CGFloat = 18
    /// The small heading above a group of entries ("Libraries"): 11 semibold, wide capitals.
    public static let sheetGroup = TypeToken(size: 11, weight: .semibold, tracking: 1.54, lineHeight: 13)
    public static let sheetGroupTop: CGFloat = 12
    public static let sheetGroupBottom: CGFloat = 4
    /// The Mac's and the TV's panel: padding, and the title of the TV's panel.
    public static let sheetPanelPad: CGFloat = 24
    /// The note under a heading.
    public static let sheetNote = TypeToken(size: 12, weight: .regular, tracking: 0, lineHeight: 15)

    /// Toast. Touch: a capsule above the bottom edge. Mac: a 34 pt capsule with a hairline, placed by the page. TV: a
    /// warning card with its symbol at the top.
    public static let toastText = TypeToken(size: 13, weight: .medium, tracking: 0, lineHeight: 16)
    public static let toastTextTV = TypeToken(size: 26, weight: .medium, tracking: 0, lineHeight: 32)
    public static let toastPadH: CGFloat = 18
    public static let toastPadV: CGFloat = 12
    public static let toastBottom: CGFloat = 34
    public static let toastSide: CGFloat = 24
    public static let toastMacHeight: CGFloat = 34
    public static let toastMacPadH: CGFloat = 14
    public static let toastPadHTV: CGFloat = 30
    public static let toastPadVTV: CGFloat = 20
    public static let toastGapTV: CGFloat = 16
    public static let toastHeightTV: CGFloat = 72
    public static let toastGlyphTV: CGFloat = 26
    public static let toastWidthTV: CGFloat = 1100
    public static let toastLineTV: CGFloat = 2
    public static let toastLineTVOpacity: Double = 0.3
    /// How long a toast stays: touch 3 s, longer texts 1 s per 18 characters, at most 6; TV always 6.
    public static let toastMin: Double = 3
    /// The least with a button ("Undo").
    public static let toastMinAction: Double = 5
    /// The same with VoiceOver on: the note is read out first, then the button has to be found.
    public static let toastMinActionSpoken: Double = 20
    public static let toastMax: Double = 6
    public static let toastCharsPerSecond: Double = 18

    /// The smallest touch target (Apple: 44 pt).
    public static let minTarget: CGFloat = SwiftlyTokens.Size.controlHeight
}

/// The typeface the parts draw with. The package default is Onest (`swiftlyFixed`); the app passes its own, so the
/// parts follow the app's typeface and never put Onest next to Inter.
public struct SwiftlyTypeface: Sendable {
    public let font: @Sendable (TypeToken) -> Font
    public let tracking: @Sendable (TypeToken) -> CGFloat

    public init(font: @escaping @Sendable (TypeToken) -> Font, tracking: @escaping @Sendable (TypeToken) -> CGFloat) {
        self.font = font
        self.tracking = tracking
    }

    public static let onest = SwiftlyTypeface(font: { .swiftlyFixed($0) }, tracking: { $0.tracking })
}

private struct SwiftlyTypefaceKey: EnvironmentKey {
    static let defaultValue = SwiftlyTypeface.onest
}

extension EnvironmentValues {
    public var swiftlyTypeface: SwiftlyTypeface {
        get { self[SwiftlyTypefaceKey.self] }
        set { self[SwiftlyTypefaceKey.self] = newValue }
    }
}

extension EnvironmentValues {
    /// Whether the parts below follow the system text size (Dynamic Type). On by default everywhere except tvOS. Bars with a
    /// fixed height (tab bar, mini player) and poster overlays turn it off at their own root; Apple shows those titles in
    /// the large content viewer instead. At the default size the scale factor is 1, so nothing moves.
    @Entry public var swiftlyTextScales: Bool = SwiftlyTextScaling.platformDefault
    /// Whether a tile's caption follows the system text size too, up to the cap of the tile's root; at the accessibility
    /// sizes the title may take a second line. Off by default: rows of tiles with a fixed height keep theirs.
    @Entry public var swiftlyTileCaptionScales: Bool = false
}

private struct PartFont: ViewModifier {
    @Environment(\.swiftlyTypeface) private var typeface
    @Environment(\.swiftlyTextScales) private var scales
    @ScaledMetric(relativeTo: .body) private var scaleOf15: CGFloat = 15
    @Environment(\.swiftlyTypeScale) private var pageScale
    let token: TypeToken
    let withTracking: Bool

    /// The token at the size the system text size asks for (15 is the reference: the scale factor is `scaleOf15 / 15`).
    private var sized: TypeToken {
        guard scales || pageScale != 1 else { return token }
        let f = (scales ? scaleOf15 / 15 : 1) * pageScale
        return TypeToken(size: token.size * f, weight: token.weight, tracking: token.tracking, lineHeight: token.lineHeight * f)
    }

    func body(content: Content) -> some View {
        if withTracking { content.font(typeface.font(sized)).tracking(typeface.tracking(sized)) }
        else { content.font(typeface.font(sized)) }
    }
}

extension View {
    /// Font (and tracking) of a type token in the typeface the app chose.
    public func partText(_ token: TypeToken) -> some View { modifier(PartFont(token: token, withTracking: true)) }
    /// Font only, for icons.
    public func partFont(_ token: TypeToken) -> some View { modifier(PartFont(token: token, withTracking: false)) }
    /// Text drawn at a fixed size inside a picture (an avatar's letter, a miniature): the app's typeface, never scaled by
    /// the system text size, since it grows with the picture instead.
    public func partDrawnText(_ size: CGFloat, weight: TypeWeight) -> some View {
        partText(TypeToken(size: Double(size), weight: weight, tracking: 0, lineHeight: Double(size) * 1.25))
            .environment(\.swiftlyTextScales, false)
    }
}

private struct SwiftlyTypeScaleKey: EnvironmentKey { static let defaultValue: CGFloat = 1 }
extension EnvironmentValues {
    /// Multiplies every part's type (Apple TV pages built from the shared parts: 10 ft viewing distance). 1 elsewhere.
    public var swiftlyTypeScale: CGFloat {
        get { self[SwiftlyTypeScaleKey.self] }
        set { self[SwiftlyTypeScaleKey.self] = newValue }
    }
}

enum SwiftlyTextScaling {
    #if os(tvOS)
    static let platformDefault = false
    #else
    static let platformDefault = true
    #endif
}

extension View {
    /// Caps the system text size for a part built on fixed heights (tiles 112 x 168, bar 54, buttons 44): above the cap
    /// its type would break those heights. Put it on the part's root, never on a page, so flowing text keeps growing.
    public func swiftlyFixedHeightType() -> some View {
        dynamicTypeSize(...SwiftlyPending.typeCapFixedHeight)
    }
}
