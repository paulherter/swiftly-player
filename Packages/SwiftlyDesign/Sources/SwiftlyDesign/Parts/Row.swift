import SwiftUI

// One row family. "We change all rows like so" means one edit here: icon column, title, second line, value, chevron,
// switch, check, press, hover, focus, locked and the hairline are written once. A platform or a place never gets its
// own copy; it picks a mode and a size and passes the colours that follow the user's look.

/// What the row is for.
public enum SwiftlyRowMode: Sendable, Equatable {
    /// Shows a value; nothing happens on a tap (a server version, a counter). With an action it behaves like `action`.
    case value
    /// Opens a choice (a list, a menu, a sheet): the value that is set now and an arrow that says "more".
    case choice
    /// An on/off setting. The whole row switches, the switch is only the picture of the state.
    case toggle
    /// Does something here and now, no arrow (check connection, open a link, share a log).
    case action
    /// Opens another page: the arrow points forward (`external` turns it out of the app).
    case navigation
    /// An action that cannot be taken back (sign out, remove): the label in the warning colour.
    case destructive
    /// A line of a pick list: the check column is always reserved, the chosen entry carries the check.
    case listEntry
    /// A song, album, playlist or artist: a cover at the start, title, one quiet line, and a heart, a duration or nothing
    /// at the end. Built with `SwiftlyRow(media:...)`.
    case media
}

/// What a media row stands for; it decides the shape of the cover.
public enum SwiftlyRowMediaKind: Sendable, Equatable {
    case song, album, playlist, artist
    /// An artist's cover is round, everything else is square.
    var isRound: Bool { self == .artist }
}

/// What a media row carries at its end.
public enum SwiftlyRowAccessory {
    case none
    /// A tappable heart, filled when the item is liked. `label` is the VoiceOver text of the button (the app's own string).
    case heart(isOn: Bool, label: Text, toggle: () -> Void)
    /// A duration as text ("3:41").
    case duration(Text)
    /// A liked song keeps its length: the heart, then the duration. The order is fixed here, so no caller can differ.
    case heartAndDuration(isOn: Bool, label: Text, toggle: () -> Void, duration: Text)
}

/// The device class the row is drawn for. One component, five sizes.
public enum SwiftlyRowSize: Sendable, CaseIterable {
    case phone, pad, mac, tv
    /// A row of the Mac's settings window: lower, without an icon, its choice, slider or button in the row (`RowWindow.swift`).
    case window

    /// The size of this build; iPad passes `.pad` itself (it knows its width class).
    public static var platform: SwiftlyRowSize {
        #if os(tvOS)
        .tv
        #elseif os(macOS)
        .mac
        #else
        .phone
        #endif
    }

    /// Size of the glyph in the icon column, for whoever builds the `Image`.
    public var iconSize: CGFloat { self == .tv ? SwiftlyPartsTheme.rowIconTV : SwiftlyPartsTheme.rowIconSize }
}

/// The colours that follow the user's look; the app passes them in (the defaults are the design tokens).
public struct SwiftlyRowLook {
    public var title: Color
    /// The value at the end of the row and a locked row.
    public var value: Color
    /// The second line under the title.
    public var under: Color
    public var accent: Color
    /// The group's surface (a titled group draws it, a row on a bare page does not).
    public var group: Color
    /// The colour of type and arrow on the white focus surface (Apple TV).
    public var onFocus: Color
    public var line: Color
    public var warning: Color
    /// The app's typeface; `nil` keeps the environment's.
    public var typeface: SwiftlyTypeface?
    /// Another type step for a title or a value; `nil` keeps the row's. Named here and not swapped in `typeface`, which only
    /// sees steps already grown with the system text size.
    public var titleToken: TypeToken?
    public var valueToken: TypeToken?
    /// The app's icon for a name ("chevron.right", "chevron.up", "chevron.down", "arrow.up.right", "checkmark"): the
    /// package draws no symbol font of its own.
    public var glyph: (String) -> Image

    public init(title: Color = SwiftlyTokens.Colors.textPrimary.color,
                value: Color = SwiftlyTokens.Colors.textSecondary.color,
                under: Color = SwiftlyTokens.Colors.textTertiary.color,
                accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                group: Color = SwiftlyTokens.Colors.surfaceGroup.color,
                onFocus: Color = SwiftlyTokens.Colors.textOnAccent.color,
                line: Color = SwiftlyTokens.Colors.borderHairline.color,
                warning: Color = SwiftlyTokens.Colors.stateWarning.color,
                typeface: SwiftlyTypeface? = nil,
                glyph: @escaping (String) -> Image = { Image(systemName: $0) }) {
        self.glyph = glyph
        self.title = title
        self.value = value
        self.under = under
        self.accent = accent
        self.group = group
        self.onFocus = onFocus
        self.line = line
        self.warning = warning
        self.typeface = typeface
    }

    public static var tokens: SwiftlyRowLook { SwiftlyRowLook() }
}

extension EnvironmentValues {
    /// The rows below sit in a group: they draw the hairline above them (the group hides the first one).
    @Entry var swiftlyRowInGroup: Bool = false
    /// The column the rows stand in is entered. Apple TV switches the right column off until you go in; that is not a
    /// locked row and must not look like one.
    @Entry public var swiftlyRowsActive: Bool = true
    /// Set by the row's own button style on Apple TV: the focus of the button around the row's face. The face is the
    /// button's label, so `isFocused` read by the row itself (outside the button) was always false and a focused row
    /// kept its light words on the white focus surface.
    @Entry var swiftlyRowFocused: Bool = false
    /// Apple TV: this row opened the list or the question that lies over the page now. It keeps its focus surface, although
    /// the focus itself is in what it opened.
    @Entry public var swiftlyRowHeld: Bool = false
    /// Apple TV settings page: the rows of `SwiftlyRowTVStyle(.settings)` are drawn in the settings design; without it
    /// they fall back to the plain pick-list row (the style is shared with other pages).
    @Entry public var swiftlyRowsSettingsLook: Bool = false
}

/// Pure rules, apart from the view so a test can read them.
enum SwiftlyRowRules {
    static func minHeight(_ size: SwiftlyRowSize) -> CGFloat {
        switch size {
        case .phone, .pad: SwiftlyTokens.Size.rowSettings
        case .mac: SwiftlyPartsTheme.rowHeightMac
        case .tv: SwiftlyPartsTheme.rowHeightTV
        case .window: SwiftlyWindowMetric.row
        }
    }
    /// Side of a media row's cover (size.row-cover; the source has no TV value yet).
    static func coverSide(_ size: SwiftlyRowSize) -> CGFloat { SwiftlyTokens.Size.rowCover }
    static func coverRadius(_ kind: SwiftlyRowMediaKind) -> CGFloat? { kind.isRound ? nil : SwiftlyTokens.Radius.thumb }
    static func heartGlyph(isOn: Bool) -> String { isOn ? "heart.fill" : "heart" }
    static func gap(_ size: SwiftlyRowSize) -> CGFloat { size == .tv ? SwiftlyPartsTheme.rowGapTV : SwiftlyTokens.Spacing.md }
    /// A media row on phone and iPad is `Size.rowHeight` tall around its `rowCover` (the Bibliothek list was far
    /// too long with settings padding); every other row keeps `rowPadV`.
    static func padV(_ size: SwiftlyRowSize, mode: SwiftlyRowMode) -> CGFloat {
        if size == .window { return SwiftlyWindowMetric.rowPadV }
        guard mode == .media, size == .phone || size == .pad else { return SwiftlyTokens.Spacing.rowPadV }
        return (SwiftlyTokens.Size.rowHeight - SwiftlyTokens.Size.rowCover) / 2
    }
    static func padH(_ size: SwiftlyRowSize) -> CGFloat { size == .window ? SwiftlyWindowMetric.rowInset : size == .tv ? SwiftlyPartsTheme.rowInsetTV : SwiftlyTokens.Spacing.rowPadH }
    /// The box of a brand mark at the start of a row: a little wider than the icon column.
    static func markSide(_ size: SwiftlyRowSize) -> CGFloat { iconColumn(size) + SwiftlyTokens.Spacing.sm }
    static func iconColumn(_ size: SwiftlyRowSize) -> CGFloat { size == .tv ? SwiftlyPartsTheme.rowIconColumnTV : SwiftlyPartsTheme.rowIconColumn }
    static func titleToken(_ size: SwiftlyRowSize, mode: SwiftlyRowMode, selected: Bool) -> TypeToken {
        if size == .tv { return SwiftlyPartsTheme.rowTitleTV }
        if size == .window { return SwiftlyWindowMetric.rowTitle }
        if mode == .listEntry { return selected ? SwiftlyTokens.TypeScale.headingCategory : SwiftlyTokens.TypeScale.labelField }
        return SwiftlyTokens.TypeScale.labelRowTitle
    }
    static func underToken(_ size: SwiftlyRowSize) -> TypeToken { size == .window ? SwiftlyWindowMetric.rowUnder : size == .tv ? SwiftlyPartsTheme.rowUnderTV : SwiftlyTokens.TypeScale.captionSmall }
    static func valueToken(_ size: SwiftlyRowSize) -> TypeToken {
        switch size {
        case .tv: SwiftlyPartsTheme.rowTitleTV
        case .mac: SwiftlyTokens.TypeScale.bodyDefault
        case .window: SwiftlyWindowMetric.rowValue
        case .phone, .pad: SwiftlyTokens.TypeScale.labelRow
        }
    }
    static func arrowToken(_ size: SwiftlyRowSize) -> TypeToken { size == .tv ? SwiftlyPartsTheme.rowArrowTV : SwiftlyPartsTheme.rowArrow }

    /// Colour of the title: locked is one quiet tone for icon, title and line; a pick list's title steps down when it
    /// is not the chosen one; a destructive row is the warning colour.
    static func titleColor(mode: SwiftlyRowMode, selected: Bool, dimmed: Bool, look: SwiftlyRowLook) -> Color {
        if dimmed { return look.under }
        if mode == .destructive { return look.warning }
        if mode == .listEntry && !selected { return look.value }
        return look.title
    }
    static func titleColor(dimmed: Bool) -> ColorToken { dimmed ? SwiftlyTokens.Colors.textTertiary : SwiftlyTokens.Colors.textPrimary }

    /// The arrow at the end for a mode (`nil`: none).
    static func arrow(mode: SwiftlyRowMode, size: SwiftlyRowSize, expanded: Bool, external: Bool) -> String? {
        switch mode {
        case .navigation: external ? "arrow.up.right" : "chevron.right"
        case .choice: size == .tv ? (expanded ? "chevron.up" : "chevron.down") : "chevron.right"
        default: nil
        }
    }
    /// Whether a tap does something by itself (the row is a button, or a toggle).
    static func isInteractive(mode: SwiftlyRowMode, hasAction: Bool) -> Bool {
        switch mode {
        case .toggle, .listEntry, .choice, .action, .destructive, .navigation: true
        case .media: hasAction
        case .value: hasAction
        }
    }
}

/// Pressed row: the surface steps up one level under the finger, no scale (a row is wide, not a button).
public struct SwiftlyRowPressStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    public init() {}
    static func veil(pressed: Bool) -> ColorToken? { pressed ? SwiftlyTokens.Colors.surfaceHover : nil }
    public func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .background { (Self.veil(pressed: pressed)?.color ?? .clear) }
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion), value: pressed)
    }
}

/// A tap on a row that cannot be a `Button` (it holds a button of its own). A plain tap recognizer and no press veil:
/// a `DragGesture(minimumDistance: 0)` for the veil took the finger from the scroll view and the edge swipe back on
/// iOS 18+, so a scroll or swipe that started on such a row did nothing.
extension View {
    fileprivate func swiftlyTapPress(size: SwiftlyRowSize, action: @escaping () -> Void) -> some View {
        onTapGesture(perform: action)
    }
}

/// The button style of a row: the press veil on touch and pointer, and on Apple TV the white focus surface that
/// reaches over the group's inset, dark type, a little larger, with the lift.
struct SwiftlyRowButtonStyle: ButtonStyle {
    let size: SwiftlyRowSize
    let look: SwiftlyRowLook

    func makeBody(configuration: Configuration) -> some View {
        RowFace(configuration: configuration, size: size, look: look)
    }

    private struct RowFace: View {
        let configuration: ButtonStyleConfiguration
        let size: SwiftlyRowSize
        let look: SwiftlyRowLook
        @Environment(\.isFocused) private var ownFocus
        @Environment(\.swiftlyRowHeld) private var held
        @Environment(\.isEnabled) private var enabled
        @Environment(\.swiftlyRowsActive) private var active
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        @State private var hovering = false
        private var focused: Bool { ownFocus || held }

        var body: some View {
            if size == .tv {
                configuration.label
                    .background {
                        RoundedRectangle(cornerRadius: SwiftlyPartsTheme.rowFocusRadius, style: .continuous)
                            .fill(SwiftlyPartsTheme.tvFocusWhite)
                            .shadow(color: SwiftlyTokens.Shadows.smallSoft.color.color, radius: SwiftlyTokens.Shadows.smallSoft.blur,
                                    y: SwiftlyTokens.Shadows.smallSoft.y)
                            .opacity(focused ? 1 : 0)
                    }
                    // A locked row is muted; the whole column being off before you enter it is not that.
                    .opacity(enabled || !active ? 1 : SwiftlyPartsTheme.rowLockedTV)
                    // **Only the size moves; surface and type switch at once** (measured): the white surface faded
                    // in through grey while the type faded from white to dark, so mid-way grey type sat on a grey surface and
                    // every focus move read as a short dark flash.
                    .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion)) {
                        $0.scaleEffect(focused ? SwiftlyPartsTheme.rowFocusScale : 1)
                    }
                    .environment(\.swiftlyRowFocused, focused)
            } else {
                configuration.label
                    .background { (SwiftlyRowPressStyle.veil(pressed: configuration.isPressed)?.color ?? .clear) }
                    .animation(SwiftlyMotion.resolve(configuration.isPressed ? SwiftlyMotion.instant : SwiftlyMotion.press,
                                                     reduceMotion: reduceMotion), value: configuration.isPressed)
                    // Under a pointer the row also dips a little on press, the way buttons answer a click.
                    .scaleEffect(configuration.isPressed && hovering && !reduceMotion ? 0.985 : 1)
                    .pointerHover { hovering = $0 }
                    .animation(SwiftlyMotion.resolve(configuration.isPressed ? SwiftlyMotion.instant : SwiftlyMotion.press,
                                                     reduceMotion: reduceMotion), value: configuration.isPressed && hovering)
            }
        }
    }
}

/// The Apple TV row of a pick list (track, choice, setting) whose label the page draws: a white surface with dark type on focus,
/// no ring. `quiet` rests in the secondary colour (a side action), `compact` is as wide as its label and answers a press.
/// `tall` is for a label with its own height and padding (an episode with its still, a card): the row takes both from it.
/// Without it the row is one line high, and a taller label would lie over its neighbours.
public struct SwiftlyPlainRowTV: ButtonStyle {
    public var quiet: Bool
    public var compact: Bool
    public var tall: Bool
    public init(quiet: Bool = false, compact: Bool = false, tall: Bool = false) {
        self.quiet = quiet
        self.compact = compact
        self.tall = tall
    }

    public func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration, quiet: quiet, compact: compact, tall: tall)
    }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        let quiet: Bool
        let compact: Bool
        let tall: Bool
        @Environment(\.isFocused) private var focused
        @Environment(\.isEnabled) private var enabled
        @Environment(\.accessibilityReduceMotion) private var reduceMotion

        private var foreground: Color {
            guard enabled else { return SwiftlyTokens.Colors.textTertiary.color }
            // Focused: dark on the white surface, the one focus look of the TV (Play, Staffel, glass circles).
            if focused { return SwiftlyTokens.Colors.surfaceBase.color }
            return quiet ? SwiftlyTokens.Colors.textSecondary.color : SwiftlyTokens.Colors.textPrimary.color
        }

        var body: some View {
            configuration.label
                // **One weight in both states**: the focus animation also tweened the font weight, so the words grew bolder
                // pixel by pixel on every move. The white surface alone shows focus.
                .partText(SwiftlyPartsTheme.rowTitleTV)
                .foregroundStyle(foreground)
                .padding(.horizontal, tall ? 0 : SwiftlyPartsTheme.rowInsetTV)
                .frame(height: tall ? nil : SwiftlyPartsTheme.rowHeightTV)
                .frame(maxWidth: compact ? nil : .infinity, alignment: .leading)
                // Padding and height first, then the surface, so it fills the row and not the text.
                .background(focused ? SwiftlyPartsTheme.tvFocusWhite : .clear,
                            in: RoundedRectangle(cornerRadius: SwiftlyPartsTheme.rowFocusRadius, style: .continuous))
                // Surface and type switch at once on focus (no fade through grey); only the press of a compact row moves.
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion)) {
                    $0.scaleEffect(compact && configuration.isPressed && !reduceMotion ? SwiftlyPartsTheme.tvPressedScale : 1)
                }
        }
    }
}

extension ButtonStyle where Self == SwiftlyPlainRowTV {
    /// `.buttonStyle(.tvRow())`: a row of a pick list on Apple TV.
    public static func tvRow(quiet: Bool = false, compact: Bool = false, tall: Bool = false) -> SwiftlyPlainRowTV {
        SwiftlyPlainRowTV(quiet: quiet, compact: compact, tall: tall)
    }
}

/// The Apple TV focus rows of the settings family, as modes of one style: white focus surface, dark type, no growth.
public struct SwiftlyRowTVStyle: ButtonStyle {
    public enum Mode: Sendable, Equatable {
        /// A left-hand area: the white surface fills the row (r16); the chosen one stays on `surface.control` when focus is elsewhere.
        case area(selected: Bool)
        /// A row of the settings: the white surface reaches `inset` over the group on both sides, with the lift; muted when it does not apply.
        case settings(inset: CGFloat)
    }
    public var mode: Mode
    public init(_ mode: Mode) { self.mode = mode }

    public func makeBody(configuration: Configuration) -> some View { Face(configuration: configuration, mode: mode) }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        let mode: Mode
        @Environment(\.isFocused) private var focused
        @Environment(\.isEnabled) private var enabled
        @Environment(\.swiftlyRowsActive) private var active
        @Environment(\.swiftlyRowsSettingsLook) private var look
        @Environment(\.accessibilityReduceMotion) private var reduceMotion

        private var animation: Animation {
            SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion)
        }
        private var ink: Color { focused ? SwiftlyTokens.Colors.surfaceBase.color : SwiftlyTokens.Colors.textPrimary.color }
        private var shape: RoundedRectangle {
            RoundedRectangle(cornerRadius: SwiftlyTVLook.row, style: .continuous)
        }

        @ViewBuilder var body: some View {
            switch mode {
            case .area(let selected):
                configuration.label
                    .partText(SwiftlyPartsTheme.rowTitleTV)
                    .foregroundStyle(ink)
                    .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
                    .frame(maxWidth: .infinity, minHeight: SwiftlyPartsTheme.rowHeightTV, alignment: .leading)
                    .background(shape.fill(focused ? SwiftlyPartsTheme.tvFocusWhite
                                                   : (selected ? SwiftlyTokens.Colors.surfaceControl.color : .clear)))
                    // Surface and type switch at once; only the size moves (see `SwiftlyRowButtonStyle`).
                    .animation(animation) { $0.scaleEffect(focused ? SwiftlyPartsTheme.rowFocusScale : 1) }
            case .settings(let inset):
                if look {
                    configuration.label
                        .partText(SwiftlyPartsTheme.rowTitleTV)
                        .foregroundStyle(ink)
                        .frame(maxWidth: .infinity, minHeight: SwiftlyPartsTheme.rowHeightTV, alignment: .leading)
                        .background {
                            shape.fill(SwiftlyPartsTheme.tvFocusWhite)
                                .padding(.horizontal, -inset)
                                .shadow(color: SwiftlyTokens.Shadows.rowLift.color.color, radius: SwiftlyTokens.Shadows.rowLift.blur, y: SwiftlyTokens.Shadows.rowLift.y)
                                .opacity(focused ? 1 : 0)
                        }
                        // A row that does not apply right now is muted; the whole column being off before you enter it is not that.
                        .opacity(enabled || !active ? 1 : SwiftlyPartsTheme.rowLockedTV)
                        // Surface and type switch at once; only the size moves (see `SwiftlyRowButtonStyle`).
                        .animation(animation) { $0.scaleEffect(focused ? SwiftlyPartsTheme.rowFocusScale : 1) }
                } else {
                    SwiftlyPlainRowTV().makeBody(configuration: configuration)
                }
            }
        }
    }
}

/// A settings group: a quiet heading and one card with the rows inside, no outline, a hairline between the rows.
/// Model-free: the heading as `Text` (`nil`: a group without heading), the rows as content. `margin` is the page margin
/// (the app passes the wider one on iPad); on Apple TV the group is the box with the rows' inset and a line under it.
public struct SwiftlySettingGroup<Content: View>: View {
    private let title: Text?
    private let footer: Text?
    private let givenSize: SwiftlyRowSize
    private let givenMargin: CGFloat
    private let givenTop: CGFloat?
    private let look: SwiftlyRowLook
    private let content: Content

    public init(title: Text? = nil, footer: Text? = nil, size: SwiftlyRowSize = .platform,
                margin: CGFloat? = nil, top: CGFloat? = nil, look: SwiftlyRowLook = .tokens,
                @ViewBuilder content: () -> Content) {
        self.title = title
        self.footer = footer
        self.givenSize = size
        self.givenMargin = margin ?? Self.defaultMargin(size)
        self.givenTop = top
        self.look = look
        self.content = content()
    }

    @Environment(\.swiftlyRowSize) private var placeSize
    private var size: SwiftlyRowSize { placeSize ?? givenSize }
    private var inWindow: Bool { size == .window }
    private var margin: CGFloat { inWindow ? SwiftlyWindowMetric.page : givenMargin }
    private var top: CGFloat? { inWindow ? SwiftlyWindowMetric.groupTop : givenTop }
    private var titleInset: CGFloat {
        switch size {
        case .mac, .tv: 0
        case .window: SwiftlyWindowMetric.groupTitleInset
        case .phone, .pad: SwiftlyTokens.Spacing.rowPadH + SwiftlyTokens.Spacing.xs
        }
    }

    static func defaultMargin(_ size: SwiftlyRowSize) -> CGFloat {
        switch size {
        case .phone: SwiftlyTokens.Spacing.page
        case .pad: SwiftlyTokens.Spacing.pageWide
        case .mac, .tv: 0
        case .window: SwiftlyWindowMetric.page
        }
    }
    static func radius(_ size: SwiftlyRowSize) -> CGFloat {
        switch size {
        case .phone, .pad: SwiftlyCorner.group
        case .mac: SwiftlyCorner.group
        case .window: SwiftlyWindowMetric.groupRadius
        case .tv: SwiftlyPartsTheme.rowGroupRadiusTV
        }
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let title {
                // A quiet small heading on touch (the settings design), so the page title leads; the TV keeps its own.
                title
                    .partText(inWindow ? SwiftlyWindowMetric.groupTitle : size == .tv ? SwiftlyPartsTheme.rowGroupTitleTV : SwiftlyTokens.TypeScale.labelTile)
                    .foregroundStyle(size == .tv ? look.title : look.value)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    // The row glyph sits centred in its column, so its ink starts 4 pt inside the row padding; the
                    // heading starts on that same line (the inset-group header in Apple's Settings does the same).
                    .padding(.horizontal, titleInset)
                    .padding(.top, top ?? (size == .tv ? .zero : SwiftlyTokens.Spacing.groupTop))
                    .padding(.bottom, inWindow ? SwiftlyWindowMetric.groupTitleGap : size == .tv ? SwiftlyPartsTheme.rowGroupTitleGapTV : SwiftlyTokens.Spacing.md)
                    .accessibilityAddTraits(.isHeader)
            }
            // The hairline of the first row is pushed out of the card by the negative top padding and clipped.
            VStack(spacing: 0) { content }
                .environment(\.swiftlyRowInGroup, true)
                .padding(.top, -SwiftlyPartsTheme.rowHairline)
                .background(inWindow ? SwiftlyWindowMetric.group.color : look.group, in: shape)
                .clipShape(shape)
                // Without a heading the card keeps the same gap above it as a headed group, like the system's settings;
                // the lone "Hilfe" group sat glued to the one above.
                .padding(.top, title == nil ? (top ?? (size == .tv ? .zero : SwiftlyTokens.Spacing.groupTop)) : .zero)
            if let footer {
                footer
                    .partText(size == .tv ? SwiftlyPartsTheme.rowUnderTV : SwiftlyTokens.TypeScale.captionSmall)
                    .foregroundStyle(look.value)
                    .padding(.horizontal, size == .tv ? SwiftlyPartsTheme.rowInsetTV : SwiftlyTokens.Spacing.rowPadH)
                    .padding(.top, SwiftlyTokens.Spacing.sm)
            }
        }
        .padding(.horizontal, margin)
        .rowTypeface(look.typeface)
    }

    private var shape: RoundedRectangle {
        RoundedRectangle(cornerRadius: Self.radius(size), style: .continuous)
    }
}

/// A row. Model-free: `Image` and `Text` in, what belongs at the end comes from the mode (value, arrow, switch, check)
/// or, for something of its own (a button, a handle), as `custom`.
public struct SwiftlyRow<Custom: View>: View {
    private let mode: SwiftlyRowMode
    private let icon: Image?
    private let title: Text
    private let under: Text?
    private let value: Text?
    private let isOn: Binding<Bool>?
    private let selected: Bool
    private let expanded: Bool
    private let external: Bool
    private let trailingIcon: Image?
    private let dimmed: Bool
    private let hovers: Bool?
    private let givenSize: SwiftlyRowSize
    private var control: SwiftlyRowControl?
    private let look: SwiftlyRowLook
    private let tick: (() -> Void)?
    private let action: (() -> Void)?
    private let custom: Custom
    private let cover: AnyView?
    private let mediaKind: SwiftlyRowMediaKind
    private let accessory: SwiftlyRowAccessory
    private let mark: AnyView?
    private let markWidth: CGFloat?
    private let playing: Bool
    private let onUnder: (() -> Void)?
    private let onUnderLabel: Text?

    @State private var hovering = false
    @Environment(\.swiftlyRowSize) private var placeSize
    private var size: SwiftlyRowSize { placeSize ?? givenSize }
    /// What the settings window shows at the end of this row; `nil` everywhere else.
    private var windowControl: SwiftlyRowControl? { size == .window ? control : nil }
    /// The settings window has no icon column.
    private var shownIcon: Image? { size == .window ? nil : icon }
    @Environment(\.isEnabled) private var enabled
    @Environment(\.swiftlyRowsActive) private var active
    @Environment(\.swiftlyRowInGroup) private var inGroup
    @Environment(\.isFocused) private var ownFocus
    /// The focus of the button around the face, relayed up from inside it (`RowFocusRelay`).
    @State private var buttonFocus = false
    private var focused: Bool { ownFocus || buttonFocus }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize

    private init(mode: SwiftlyRowMode, icon: Image?, title: Text, under: Text?, value: Text?, isOn: Binding<Bool>?,
                 selected: Bool, expanded: Bool, external: Bool, trailingIcon: Image?, dimmed: Bool, hovers: Bool?,
                 size: SwiftlyRowSize, look: SwiftlyRowLook, tick: (() -> Void)?, action: (() -> Void)?, custom: Custom,
                 cover: AnyView? = nil, mediaKind: SwiftlyRowMediaKind = .song, accessory: SwiftlyRowAccessory = .none, mark: AnyView? = nil, markWidth: CGFloat? = nil, playing: Bool = false,
                 onUnder: (() -> Void)? = nil, onUnderLabel: Text? = nil) {
        self.playing = playing
        self.onUnder = onUnder
        self.onUnderLabel = onUnderLabel
        self.mark = mark
        self.markWidth = markWidth
        self.cover = cover
        self.mediaKind = mediaKind
        self.accessory = accessory
        self.mode = mode
        self.icon = icon
        self.title = title
        self.under = under
        self.value = value
        self.isOn = isOn
        self.selected = selected
        self.expanded = expanded
        self.external = external
        self.trailingIcon = trailingIcon
        self.dimmed = dimmed
        self.hovers = hovers
        self.givenSize = size
        self.look = look
        self.tick = tick
        self.action = action
        self.custom = custom
    }

    /// - Parameters:
    ///   - isOn: the state of a `toggle` row.
    ///   - selected: the chosen entry of a `listEntry` row.
    ///   - expanded: a choice that is open now (the arrow turns on Apple TV).
    ///   - external: the arrow of a `navigation` row leaves the app.
    ///   - trailingIcon: a small glyph at the end (the sync mark of "check connection").
    ///   - dimmed: locked; `.disabled` on the row does the same.
    ///   - hovers: the Mac highlights under the pointer; `nil` follows the row (anything that does something).
    ///   - tick: the haptic of a switch.
    public init(_ mode: SwiftlyRowMode, icon: Image? = nil, title: Text, under: Text? = nil, value: Text? = nil,
                isOn: Binding<Bool>? = nil, selected: Bool = false, expanded: Bool = false, external: Bool = false,
                trailingIcon: Image? = nil, dimmed: Bool = false, hovers: Bool? = nil,
                size: SwiftlyRowSize = .platform, look: SwiftlyRowLook = .tokens, tick: (() -> Void)? = nil,
                action: (() -> Void)? = nil, @ViewBuilder custom: () -> Custom) {
        self.init(mode: mode, icon: icon, title: title, under: under, value: value, isOn: isOn, selected: selected,
                  expanded: expanded, external: external, trailingIcon: trailingIcon, dimmed: dimmed, hovers: hovers,
                  size: size, look: look, tick: tick, action: action, custom: custom())
    }

    static var minHeight: CGFloat { SwiftlyRowRules.minHeight(.phone) }
    static func titleColor(dimmed: Bool) -> ColorToken { SwiftlyRowRules.titleColor(dimmed: dimmed) }

    private var locked: Bool { dimmed || (!enabled && active) }
    private var interactive: Bool { SwiftlyRowRules.isInteractive(mode: mode, hasAction: action != nil) }
    /// A pointer over a row that does something: the Mac's, and an iPad trackpad or the Mac running the iPad app
    /// (hover has to show that the row is live). A finger never hovers, so touch stays as it was.
    private var lit: Bool { hovering && size != .tv && size != .window && (hovers ?? interactive) && !locked }
    private var onFocusSurface: Bool { size == .tv && focused }
    private var underGap: CGFloat { size == .tv ? SwiftlyTokens.Spacing.xs : SwiftlyTokens.Spacing.xs / 2 }

    public var body: some View {
        Group {
            if windowControl != nil {
                // The control at the end is what is pressed, not the row.
                face
            } else if mode == .toggle, let isOn {
                toggleBody(isOn)
            } else if mode == .media, let action {
                // Not a `Button` around the face: the heart is a button of its own and must not sit inside another.
                face.swiftlyTapPress(size: size, action: action)
                    .accessibilityElement(children: .contain)
                    .accessibilityAddTraits(.isButton)
                    .underAction(onUnder, label: onUnderLabel)
            } else if mode == .media {
                // No tap of its own: a media row inside the caller's `Button` (a library row) leaves the tap to that
                // button. An empty tap gesture here took every tap and the row never opened.
                face.accessibilityElement(children: .contain)
                    .underAction(onUnder, label: onUnderLabel)
            } else if let action, interactive {
                Button { if !SwiftlyScrollGate.swallowsTap { action() } } label: { face }
                    .buttonStyle(SwiftlyRowButtonStyle(size: size, look: look))
                    .swiftlyListensForScroll()
                    .accessibilityAddTraits(selected ? .isSelected : [])
            } else if mode == .value {
                // Title and value as one statement ("Server, 10.9.11").
                face.accessibilityElement(children: .combine)
            } else {
                face.accessibilityAddTraits(selected ? .isSelected : [])
            }
        }
        .rowTypeface(look.typeface)
        .environment(\.swiftlyTextScales, size != .tv)
    }

    @ViewBuilder private func toggleBody(_ isOn: Binding<Bool>) -> some View {
        let flip = {
            tick?()
            isOn.wrappedValue.toggle()
        }
        Group {
            if size == .tv {
                Button(action: flip) { face }.buttonStyle(SwiftlyRowButtonStyle(size: size, look: look))
            } else {
                // A `Button` like every other row: its press veil gives way to a scroll or the edge swipe at once, and a
                // reorder handle in the row still drags. A finger that scrolled the page does not flip it on lifting.
                SwiftlySwitchRowButton(size: size, look: look, flip: flip) { face }
            }
        }
        // The whole row is the switch: VoiceOver says the title once and the state, not three stops.
        .accessibilityRepresentation { Toggle(isOn: isOn) { title } }
        .accessibilityHint(under ?? Text(verbatim: ""))
    }

    @ViewBuilder private var titleBlock: some View {
        VStack(alignment: .leading, spacing: underGap) {
            title.partText(look.titleToken ?? SwiftlyRowRules.titleToken(size, mode: mode, selected: selected))
                .wholeWords(lines: mode == .listEntry || mode == .media ? (typeSize.isAccessibilitySize ? 2 : 1) : 8,
                            floor: mode == .media ? 1 : 0.8)
                .foregroundStyle(inkTitle)
                .multilineTextAlignment(.leading)
            if let under {
                let line = under.partText(SwiftlyRowRules.underToken(size))
                    .wholeWords(lines: mode == .media ? (typeSize.isAccessibilitySize ? 2 : 1) : 8, floor: mode == .media ? 1 : 0.8)
                    .foregroundStyle(onFocusSurface ? look.onFocus : look.under)
                    .multilineTextAlignment(.leading)
                if let onUnder {
                    // The second line opens its own page (the artist under a song): same colour, no tint, no
                    // underline; it only dims under the finger. VoiceOver reaches it as an action of the row.
                    Button(action: onUnder) { line }
                        .buttonStyle(SwiftlyWashPressStyle(.dim))
                        .contentShape(SwiftlyRowUnderHit(up: underGap / 2, down: SwiftlyRowRules.padV(size, mode: mode)))
                        .accessibilityHidden(true)
                } else {
                    line
                }
            }
            // At the accessibility sizes the value moves under the title, as in the system settings: beside it,
            // a third of the row left only an ellipsis of it.
            if valueStacked, let value {
                value.partText(look.valueToken ?? SwiftlyRowRules.valueToken(size)).foregroundStyle(inkValue)
                    .multilineTextAlignment(.leading)
            }
        }
    }

    private var face: some View {
        faceBody.background { if size == .tv { RowFocusRelay(focused: $buttonFocus) } }
    }

    private var faceBody: some View {
        HStack(spacing: SwiftlyRowRules.gap(size)) {
            if let cover {
                let side = SwiftlyRowRules.coverSide(size)
                cover.frame(width: side, height: side)
                    .clipShape(mediaShape)
                    .accessibilityHidden(true)
            } else if let mark {
                mark.frame(width: markWidth ?? SwiftlyRowRules.markSide(size), height: SwiftlyRowRules.markSide(size))
                    .accessibilityHidden(true)
            } else if let icon = shownIcon {
                // The glyph is as big as the title beside it, as on the phone (on the TV it stood at the phone's 17 pt next
                // to a 30 pt title).
                icon.partFont(size == .tv ? SwiftlyPartsTheme.rowTitleTV : SwiftlyTokens.TypeScale.labelRow)
                    // The icon column is a fixed width: its glyph stays at the capped size so the growing title never runs into it.
                    .swiftlyFixedHeightType()
                    .frame(width: SwiftlyRowRules.iconColumn(size))
                    .accessibilityHidden(true)
            } else if mode == .listEntry {
                // The check column is always reserved, so no label moves when the choice changes.
                look.glyph("checkmark").partFont(SwiftlyTokens.TypeScale.headingCategory)
                    .foregroundStyle(selected ? look.title : .clear)
                    .frame(width: SwiftlyRowRules.iconColumn(size))
                    .accessibilityHidden(true)
            }
            // Title block and trailing view share the width fairly (see `SwiftlyRowEnds`): a long title wraps and a
            // long value shortens, and neither pushes the other out of the row. A media row keeps one line each, cut
            // with an ellipsis at full size (`g-row` in the approved parts), so every song row stays the same height.
            // A value that cannot sit on the title's line is left out of the row (as in Apple's Settings): the subpage shows
            // it. Rows with a value and one line of title only; everything else keeps the old fairness.
            if value != nil, windowControl == nil, !valueStacked, under == nil, mode != .media, mode != .listEntry {
                ViewThatFits(in: .horizontal) {
                    SwiftlyRowEnds(gap: SwiftlyRowRules.gap(size)) {
                        titleBlock.fixedSize(horizontal: true, vertical: false)
                        HStack(spacing: size == .tv ? SwiftlyPartsTheme.rowValueGapTV : SwiftlyTokens.Spacing.sm) { end(showValue: true) }
                            .multilineTextAlignment(.trailing).lineLimit(1)
                    }
                    SwiftlyRowEnds(gap: SwiftlyRowRules.gap(size)) {
                        titleBlock
                        HStack(spacing: size == .tv ? SwiftlyPartsTheme.rowValueGapTV : SwiftlyTokens.Spacing.sm) { end(showValue: false) }
                            .multilineTextAlignment(.trailing).lineLimit(1)
                    }
                }
            } else {
                SwiftlyRowEnds(gap: SwiftlyRowRules.gap(size)) {
                    titleBlock
                    HStack(spacing: size == .tv ? SwiftlyPartsTheme.rowValueGapTV : SwiftlyTokens.Spacing.sm) { end(showValue: true) }
                        .multilineTextAlignment(.trailing).lineLimit(1)
                }
            }
        }
        .foregroundStyle(inkTitle)
        .padding(.horizontal, SwiftlyRowRules.padH(size))
        .padding(.vertical, SwiftlyRowRules.padV(size, mode: mode))
        .frame(minHeight: SwiftlyRowRules.minHeight(size))
        // As tall as the content, never taller: a switch that fills the row must not stretch the card.
        .fixedSize(horizontal: false, vertical: true)
        .background(lit ? SwiftlyTokens.Colors.surfaceHover.color : .clear)
        .overlay(alignment: .top) { hairline }
        .contentShape(Rectangle())
        .pointerHover { hovering = $0 }
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: lit)
    }

    private var inkTitle: Color {
        if onFocusSurface { return look.onFocus }
        if playing && !locked { return look.accent }
        return SwiftlyRowRules.titleColor(mode: mode, selected: selected, dimmed: locked, look: look)
    }

    /// Ink of the value and arrow: quiet at rest, the dark of the focus surface on Apple TV, muted when locked.
    private var inkValue: Color {
        if onFocusSurface { return look.onFocus }
        return locked ? look.under : look.value
    }

    /// The value stands under the title instead of at the end (accessibility text sizes; never on Apple TV).
    private var valueStacked: Bool { typeSize.isAccessibilitySize && size != .tv }

    @ViewBuilder private func end(showValue: Bool) -> some View {
        if let windowControl {
            SwiftlyRowControlView(control: windowControl, title: title, value: value, look: look, action: locked ? nil : action)
                .disabled(locked)
        } else {
            ownEnd(showValue: showValue)
        }
    }

    @ViewBuilder private func ownEnd(showValue: Bool) -> some View {
        if let value, !valueStacked, showValue {
            value.partText(look.valueToken ?? SwiftlyRowRules.valueToken(size)).foregroundStyle(inkValue).lineLimit(1)
        }
        if let trailingIcon {
            trailingIcon.partFont(SwiftlyRowRules.arrowToken(size)).foregroundStyle(inkValue).accessibilityHidden(true)
        }
        custom
        switch mode {
        case .media:
            accessoryView
        case .toggle:
            if let isOn { SwiftlySwitchGlyph(isOn: isOn.wrappedValue, onFill: look.accent, size: size) }
        case .listEntry:
            // With an icon the check column is not there: the chosen entry carries its check at the end, in the accent.
            if shownIcon != nil, selected {
                look.glyph("checkmark").partFont(SwiftlyTokens.TypeScale.headingCategory).foregroundStyle(onFocusSurface ? look.onFocus : look.accent)
                    .accessibilityHidden(true)
            }
        default:
            if let name = SwiftlyRowRules.arrow(mode: mode, size: size, expanded: expanded, external: external) {
                look.glyph(name).partFont(SwiftlyRowRules.arrowToken(size)).foregroundStyle(inkValue)
                    .accessibilityHidden(true)
            }
        }
    }

    private var mediaShape: AnyShape {
        if let r = SwiftlyRowRules.coverRadius(mediaKind) { AnyShape(RoundedRectangle(cornerRadius: r, style: .continuous)) }
        else { AnyShape(Circle()) }
    }

    @ViewBuilder private var accessoryView: some View {
        switch accessory {
        case .none:
            EmptyView()
        case .heart(let isOn, let label, let toggle):
            heartButton(isOn: isOn, label: label, toggle: toggle)
        case .duration(let text):
            durationText(text)
        case .heartAndDuration(let isOn, let label, let toggle, let duration):
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                heartButton(isOn: isOn, label: label, toggle: toggle)
                durationText(duration)
            }
        }
    }

    private func heartButton(isOn: Bool, label: Text, toggle: @escaping () -> Void) -> some View {
        Button(action: toggle) {
            look.glyph(SwiftlyRowRules.heartGlyph(isOn: isOn)).partFont(SwiftlyTokens.TypeScale.labelRow)
                .foregroundStyle(isOn ? look.accent : inkValue)
                .frame(width: SwiftlyTokens.Size.controlHeight, height: SwiftlyTokens.Size.controlHeight)
                .contentShape(Rectangle())
        }
        .buttonStyle(.swiftlyPress(.glyph))
        .accessibilityLabel(label)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func durationText(_ text: Text) -> some View {
        text.partText(SwiftlyRowRules.valueToken(size)).foregroundStyle(inkValue).lineLimit(1).monospacedDigit()
    }

    /// The hairline above the row, in the text column: the first row of a group has its one clipped by the group.
    @ViewBuilder private var hairline: some View {
        if inGroup {
            Rectangle().fill(size == .window ? SwiftlyWindowMetric.line.color : look.line).frame(height: SwiftlyPartsTheme.rowHairline)
                .padding(.leading, SwiftlyRowRules.padH(size) + (cover != nil ? SwiftlyRowRules.coverSide(size) + SwiftlyRowRules.gap(size) : mark != nil ? (markWidth ?? SwiftlyRowRules.markSide(size)) + SwiftlyRowRules.gap(size) : (shownIcon != nil || mode == .listEntry ? SwiftlyRowRules.iconColumn(size) + SwiftlyRowRules.gap(size) : 0)))
                .opacity(onFocusSurface ? 0 : 1)
                .accessibilityHidden(true)
        }
    }
}

extension View {
    /// Rows under something else in the same card (the look on the profile): they draw the hairline above them, as in a group.
    public func swiftlyRowsBelow() -> some View { environment(\.swiftlyRowInGroup, true) }
}

extension SwiftlyRow {
    /// What this row carries in the Mac's settings window in place of its arrow; nothing changes elsewhere.
    public func inWindow(_ control: SwiftlyRowControl?) -> SwiftlyRow {
        var row = self
        row.control = control
        return row
    }
}

extension SwiftlyRow where Custom == EmptyView {
    public init(_ mode: SwiftlyRowMode, icon: Image? = nil, title: Text, under: Text? = nil, value: Text? = nil,
                isOn: Binding<Bool>? = nil, selected: Bool = false, expanded: Bool = false, external: Bool = false,
                trailingIcon: Image? = nil, dimmed: Bool = false, hovers: Bool? = nil,
                size: SwiftlyRowSize = .platform, look: SwiftlyRowLook = .tokens, tick: (() -> Void)? = nil,
                action: (() -> Void)? = nil) {
        self.init(mode: mode, icon: icon, title: title, under: under, value: value, isOn: isOn, selected: selected,
                  expanded: expanded, external: external, trailingIcon: trailingIcon, dimmed: dimmed, hovers: hovers,
                  size: size, look: look, tick: tick, action: action, custom: EmptyView())
    }
}

extension SwiftlyRow where Custom == EmptyView {
    /// A row that starts with a brand's own mark (a logo file) instead of a glyph; the mark is fitted into a square box,
    /// or `markWidth` wide (the overlapping look icons).
    public init<Mark: View>(_ mode: SwiftlyRowMode, mark: Mark, markWidth: CGFloat? = nil, title: Text, under: Text? = nil, value: Text? = nil, trailingIcon: Image? = nil,
                            size: SwiftlyRowSize = .platform, look: SwiftlyRowLook = .tokens, action: (() -> Void)? = nil) {
        self.init(mode: mode, icon: nil, title: title, under: under, value: value, isOn: nil, selected: false, expanded: false,
                  external: false, trailingIcon: trailingIcon, dimmed: false, hovers: nil, size: size, look: look, tick: nil,
                  action: action, custom: EmptyView(), mark: AnyView(mark), markWidth: markWidth)
    }
}

extension SwiftlyRow where Custom == EmptyView {
    /// A media row: cover, title, one quiet line and an accessory. The cover is the app's own view (an async image, a
    /// placeholder); the package clips it to the shape of `kind`. A tap on the row runs `action`; the heart has its own.
    public init<Cover: View>(media kind: SwiftlyRowMediaKind, cover: Cover, title: Text, under: Text? = nil,
                             accessory: SwiftlyRowAccessory = .none, playing: Bool = false, dimmed: Bool = false,
                             size: SwiftlyRowSize = .platform, look: SwiftlyRowLook = .tokens,
                             onUnder: (() -> Void)? = nil, onUnderLabel: Text? = nil,
                             action: (() -> Void)? = nil) {
        self.init(mode: .media, icon: nil, title: title, under: under, value: nil, isOn: nil, selected: false,
                  expanded: false, external: false, trailingIcon: nil, dimmed: dimmed, hovers: nil, size: size,
                  look: look, tick: nil, action: action, custom: EmptyView(), cover: AnyView(cover), mediaKind: kind,
                  accessory: accessory, playing: playing, onUnder: onUnder, onUnderLabel: onUnderLabel)
    }
}

/// Where the second line of a media row takes a tap: as wide as its text, down to the row's end, up at most half the gap
/// to the title. Smaller than the touch minimum it grows only down and to the sides, never into the title.
struct SwiftlyRowUnderHit: Shape {
    var up: CGFloat
    var down: CGFloat
    func path(in rect: CGRect) -> Path {
        let side = SwiftlyTokens.Size.controlHeight
        let top = rect.minY - up
        let height = max(rect.maxY + down - top, side)
        let width = max(rect.width, side)
        return Path(CGRect(x: rect.midX - width / 2, y: top, width: width, height: height))
    }
}

extension View {
    /// The tap on a row's second line as a VoiceOver action of the row ("Zum Künstler" unless the app names it).
    @ViewBuilder func underAction(_ run: (() -> Void)?, label: Text?) -> some View {
        if let run {
            accessibilityAction(named: label ?? Text("Zum Künstler")) { run() }
        } else {
            self
        }
    }
}

extension View {
    /// The look's typeface when it has one; otherwise the environment's stays.
    @ViewBuilder func rowTypeface(_ face: SwiftlyTypeface?) -> some View {
        if let face { environment(\.swiftlyTypeface, face) } else { self }
    }
    /// Pointer hover where a pointer exists (not on Apple TV).
    @ViewBuilder func pointerHover(_ change: @escaping (Bool) -> Void) -> some View {
        #if os(tvOS)
        self
        #else
        onHover(perform: change)
        #endif
    }
    /// Text of a row never breaks inside a word. A word that is wider than the line shrinks (down to 80 %, the floor of every text in the app), and
    /// what still does not fit ends in a tail ellipsis. The line limit is generous so that ordinary wrapping, at word
    /// gaps, is left alone: the scale only ever answers a word that would have to break.
    ///
    /// A pick row's title is a name, not a sentence: it takes `lines: 1`, so a name that is too long
    /// shortens with an ellipsis instead of wrapping into pieces of a word.
    func wholeWords(lines: Int = 8, floor: CGFloat = 0.8) -> some View {
        lineLimit(lines).minimumScaleFactor(floor).truncationMode(.tail)
    }
}

/// Lays out the two ends of a row: the title block on the left, the trailing view on the right. When both fit, each
/// gets its natural width. When they do not, the title gets the width first and the value keeps only a share of the
/// row (a third at most) that it truncates into, so a long value never squeezes the title into breaking inside a
/// word, and a long title never pushes a short value out.
struct SwiftlyRowEnds: Layout {
    let gap: CGFloat

    /// What the trailing end may keep when the two do not fit together: a third of the room.
    static let valueShare: CGFloat = 1.0 / 3.0

    /// Widths for the two ends given what each wants and the room there is (gap already taken off).
    static func shares(wants: (CGFloat, CGFloat), room: CGFloat) -> (CGFloat, CGFloat) {
        let room = max(0, room)
        if wants.0 + wants.1 <= room { return wants }
        let reserve = min(wants.1, room * valueShare)
        let title = min(wants.0, room - reserve)
        return (title, min(wants.1, room - title))
    }

    private func widths(_ subviews: Subviews, proposal: ProposedViewSize) -> (CGFloat, CGFloat, CGFloat) {
        let wants = (subviews[0].sizeThatFits(.unspecified).width, subviews[1].sizeThatFits(.unspecified).width)
        let g = wants.1 > 0 ? gap : 0
        guard let total = proposal.width, total.isFinite else { return (wants.0, wants.1, g) }
        let s = Self.shares(wants: wants, room: total - g)
        return (s.0, s.1, g)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard subviews.count == 2 else { return .zero }
        let w = widths(subviews, proposal: proposal)
        let h0 = subviews[0].sizeThatFits(ProposedViewSize(width: w.0, height: nil)).height
        let h1 = subviews[1].sizeThatFits(ProposedViewSize(width: w.1, height: nil)).height
        return CGSize(width: proposal.width.flatMap { $0.isFinite ? $0 : nil } ?? (w.0 + w.2 + w.1), height: max(h0, h1))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 2 else { return }
        let w = widths(subviews, proposal: ProposedViewSize(width: bounds.width, height: nil))
        subviews[0].place(at: CGPoint(x: bounds.minX, y: bounds.midY), anchor: .leading,
                          proposal: ProposedViewSize(width: w.0, height: bounds.height))
        subviews[1].place(at: CGPoint(x: bounds.maxX, y: bounds.midY), anchor: .trailing,
                          proposal: ProposedViewSize(width: w.1, height: bounds.height))
    }
}


/// Reads, from inside a row's button, whether that button holds the focus and hands it to the row (Apple TV).
private struct RowFocusRelay: View {
    @Binding var focused: Bool
    @Environment(\.swiftlyRowFocused) private var buttonFocus
    var body: some View {
        Color.clear
            .onAppear { focused = buttonFocus }
            .onChange(of: buttonFocus) { _, now in focused = now }
    }
}
