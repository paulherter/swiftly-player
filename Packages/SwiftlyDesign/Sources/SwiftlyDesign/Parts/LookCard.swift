import SwiftUI

// One card family for looks ("Look"): the look icon as a tile, one look in the picker row, "Your look" at the top of
// the profile, the invitation card ("Make Swiftly yours"), the pill that opens the looks, the rows of the looks panel,
// the drawn miniature phone and the bobbing fan of icons. Radius, ring, lock, glow and type are written once; a page
// never draws them. Model-free: icons, names and the look's colours go in, taps come out.

/// The colours that follow the user's look. The surfaces are the design's; the accent is the look's.
public struct SwiftlyLookColors: Sendable {
    public var page: Color
    public var surface: Color
    public var control: Color
    public var raised: Color
    public var text: Color
    public var quiet: Color
    public var veryQuiet: Color
    public var line: Color
    public var border: Color
    public var accent: Color
    public var onAccent: Color

    public init(page: Color = SwiftlyTokens.Colors.surfaceBase.color,
                surface: Color = SwiftlyTokens.Colors.surfaceGroup.color,
                control: Color = SwiftlyTokens.Colors.surfaceControl.color,
                raised: Color = SwiftlyTokens.Colors.surfaceRaised.color,
                text: Color = SwiftlyTokens.Colors.textPrimary.color,
                quiet: Color = SwiftlyTokens.Colors.textSecondary.color,
                veryQuiet: Color = SwiftlyTokens.Colors.textTertiary.color,
                line: Color = SwiftlyTokens.Colors.borderHairline.color,
                border: Color = SwiftlyTokens.Colors.borderTile.color,
                accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                onAccent: Color = SwiftlyTokens.Colors.textOnAccent.color) {
        self.page = page; self.surface = surface; self.control = control; self.raised = raised; self.text = text
        self.quiet = quiet; self.veryQuiet = veryQuiet; self.line = line; self.border = border; self.accent = accent
        self.onAccent = onAccent
    }
}

/// The type of the support and looks surfaces, as tokens of the family (sizes the type scale has no name for yet).
public enum SwiftlyLookType {
    public static let small = TypeToken(size: 12, weight: .regular, tracking: 0, lineHeight: 15)
    public static let smallStrong = TypeToken(size: 12, weight: .semibold, tracking: 0, lineHeight: 15)
    public static let caption = TypeToken(size: 13, weight: .regular, tracking: 0, lineHeight: 16)
    public static let label = TypeToken(size: 13, weight: .medium, tracking: 0, lineHeight: 16)
    public static let labelStrong = TypeToken(size: 13, weight: .semibold, tracking: 0, lineHeight: 16)
    public static let body = TypeToken(size: 15, weight: .regular, tracking: 0, lineHeight: 18)
    public static let bodyStrong = TypeToken(size: 15, weight: .semibold, tracking: 0, lineHeight: 18)
    public static let heading = TypeToken(size: 17, weight: .semibold, tracking: 0, lineHeight: 21)
    public static let title = TypeToken(size: 20, weight: .semibold, tracking: -0.2, lineHeight: 24)
    public static let price = TypeToken(size: 22, weight: .bold, tracking: -0.22, lineHeight: 26)
    public static let button = TypeToken(size: 14, weight: .semibold, tracking: 0, lineHeight: 17)
    /// An icon at a point size.
    public static func glyph(_ size: CGFloat, weight: TypeWeight = .regular) -> TypeToken {
        TypeToken(size: Double(size), weight: weight, tracking: 0, lineHeight: Double(size) * 1.25)
    }
}

/// Sizes of the look family that pages lay out around.
public enum SwiftlyLookMetric {
    /// The card radius of today's cards (invitation, ask, current look); the redesign card is rounder.
    public static let cardRadius: CGFloat = 14
    public static let tileCorner: CGFloat = 0.225
    public static let currentIcon: CGFloat = 44
    /// The overlapping icons of the support card.
    public static let stackSide: CGFloat = 36
    public static let stackMiddle: CGFloat = 48
    public static let stackOverlap: CGFloat = 14
    public static let currentMinHeight: CGFloat = 76
    public static let currentPadH = SwiftlyTokens.Spacing.lg
    public static let currentPadV: CGFloat = 14
    public static let currentGap: CGFloat = 14
    public static let currentLineGap: CGFloat = 2
    public static let currentWebRoom: CGFloat = 44
    public static let choiceIcon: CGFloat = 60
    public static let choiceColumn: CGFloat = 68
    public static let choiceColumnMax: CGFloat = 140
    public static let choiceGap = SwiftlyTokens.Spacing.sm
    public static let ringWidth: CGFloat = 2
    public static let ringGap: CGFloat = 4
    public static let lockDisc: CGFloat = 20
    public static let lockGlyph: CGFloat = 10
    public static let lockOffset: CGFloat = 4
    public static let stripGap: CGFloat = 6
    public static let stripTop: CGFloat = 6
    public static let stripBottom: CGFloat = 2
    // Invitation card.
    public static let inviteSide: CGFloat = 18
    public static let inviteTop = SwiftlyTokens.Spacing.sm + 2
    public static let inviteBottom: CGFloat = 18
    public static let inviteLineGap = SwiftlyTokens.Spacing.xs
    public static let inviteCaptionSpacing: CGFloat = 2
    public static let invitePillHeight: CGFloat = 34
    public static let invitePillPadH: CGFloat = 14
    public static let invitePillTop = SwiftlyTokens.Spacing.sm + 2
    public static let invitePillGap: CGFloat = 6
    // Pill (the way to try a look).
    public static let pillHeight: CGFloat = 32
    public static let pillGap = SwiftlyTokens.Spacing.sm
    public static let pillLeading = SwiftlyTokens.Spacing.md
    public static let pillTrailing: CGFloat = 14
    public static let pillPadH = SwiftlyTokens.Spacing.md
    // Looks panel.
    public static let panelTop = SwiftlyTokens.Spacing.xl
    public static let panelTitleTrailing: CGFloat = 50
    public static let panelNoteTop = SwiftlyTokens.Spacing.xs
    public static let panelNoteHeight: CGFloat = 17
    public static let panelNoteGap: CGFloat = 6
    public static let panelStripTop = SwiftlyTokens.Spacing.md
    public static let panelGroupTop: CGFloat = 14
    public static let panelButtonTop = SwiftlyTokens.Spacing.lg
    public static let panelBottom = SwiftlyTokens.Spacing.lg
    public static let groupRadius: CGFloat = 14
    public static let groupDimmed: Double = 0.42
    public static let rowHeight: CGFloat = 52
    public static let rowPadH = SwiftlyTokens.Spacing.lg
    public static let rowGap = SwiftlyTokens.Spacing.md
    public static let rowDimmed: Double = 0.45
    public static let macSegments: CGFloat = 168
    // Gift pages.
    public static let giftIconTop: CGFloat = 36
    public static let giftTitleTop = SwiftlyTokens.Spacing.page
    public static let giftTextTop = SwiftlyTokens.Spacing.sm
    public static let giftNoteTop: CGFloat = 6
    public static let giftButtonsTop = SwiftlyTokens.Spacing.page
    public static let giftButtonsGap: CGFloat = 10
    public static let giftBottom = SwiftlyTokens.Spacing.lg
    public static let giftIcon: CGFloat = 76
    public static let giftClaimIcon: CGFloat = 114
    public static let giftRing: CGFloat = 120
    public static let giftRingLine: CGFloat = 1.5
    public static let giftRingSpan: Double = 0.6
    public static let sheetBottomRoom = SwiftlyTokens.Spacing.xl
    public static let sheetMacWidth: CGFloat = 480
    public static let sheetMacTextTop: CGFloat = 300

    /// The corner of a look icon of this size (the shape of an app icon).
    public static func tileRadius(_ size: CGFloat) -> CGFloat { size * tileCorner }
    /// The ring around a chosen icon follows the icon's corner at a distance.
    public static func ringRadius(_ size: CGFloat) -> CGFloat { tileRadius(size) + ringGap }
    /// The column of one look in the strip, at the text size's scale; never wider than the cap.
    public static func column(scaled: CGFloat) -> CGFloat { min(scaled, choiceColumnMax) }
}

/// A disc with a soft glow and a glyph in the accent (the supporter heart).
public struct SwiftlyLookGlow: View {
    private let glyph: Image?
    private let size: CGFloat
    private let glyphSize: CGFloat
    private let colors: SwiftlyLookColors

    public init(glyph: Image?, size: CGFloat, glyphSize: CGFloat, colors: SwiftlyLookColors) {
        self.glyph = glyph; self.size = size; self.glyphSize = glyphSize; self.colors = colors
    }

    public var body: some View {
        lookIf(glyph) {
            $0.partFont(SwiftlyLookType.glyph(glyphSize))
                .foregroundStyle(colors.accent)
                .frame(width: size, height: size)
                .background(
                    RadialGradient(colors: [colors.accent.opacity(SwiftlyTokens.State.lookGlyphHaloInner), colors.accent.opacity(SwiftlyTokens.State.lookGlyphHaloOuter)],
                                   center: UnitPoint(x: 0.5, y: 0.4), startRadius: 0, endRadius: size * 0.6),
                    in: Circle())
                .accessibilityHidden(true)
        }
    }
}

/// What the look card is.
public enum SwiftlyLookCardMode: Sendable, Equatable {
    /// The look's icon, rounded like an app icon.
    case tile
    /// One look in the picker row: icon, name, a ring when chosen, a lock when not allowed.
    case choice
    /// "Your look: Halloween - Change", the quiet card at the top of the profile.
    case current
    /// "Make Swiftly yours": a card with a picture on top, two lines and a pill, the whole card a button.
    case invite
    /// A small capsule that opens the looks ("Try a look", "Become a supporter").
    case pill
}

/// One card of the looks. One init per mode.
public struct SwiftlyLookCard: View {
    @Environment(\.swiftlyTypeface) private var typeface
    @ScaledMetric(relativeTo: .caption) private var column: CGFloat = SwiftlyLookMetric.choiceColumn

    private let mode: SwiftlyLookCardMode
    private let colors: SwiftlyLookColors
    private let picture: Image?
    private let size: CGFloat
    private let name: String
    private let title: Text?
    private let caption: Text?
    private let actionTitle: Text?
    private let chosen: Bool
    private let locked: Bool
    private let lockedNote: Text?
    private let lockGlyph: Image?
    private let chevron: Image?
    private let reserve: Bool
    private let lead: AnyView?
    private let decoration: AnyView?
    private let accessibility: Text?
    private let filled: Color?
    private let action: (() -> Void)?

    private init(mode: SwiftlyLookCardMode, colors: SwiftlyLookColors, picture: Image? = nil, size: CGFloat = 0,
                 name: String = "", title: Text? = nil, caption: Text? = nil, actionTitle: Text? = nil,
                 chosen: Bool = false, locked: Bool = false, lockedNote: Text? = nil, lockGlyph: Image? = nil,
                 chevron: Image? = nil, reserve: Bool = false, lead: AnyView? = nil, decoration: AnyView? = nil,
                 accessibility: Text? = nil, filled: Color? = nil, action: (() -> Void)? = nil) {
        self.mode = mode; self.colors = colors; self.picture = picture; self.size = size; self.name = name
        self.title = title; self.caption = caption; self.actionTitle = actionTitle; self.chosen = chosen
        self.locked = locked; self.lockedNote = lockedNote; self.lockGlyph = lockGlyph; self.chevron = chevron
        self.reserve = reserve; self.lead = lead; self.decoration = decoration; self.accessibility = accessibility
        self.filled = filled; self.action = action
    }

    /// The look's icon at `size`.
    public init(tile picture: Image, size: CGFloat, colors: SwiftlyLookColors) {
        self.init(mode: .tile, colors: colors, picture: picture, size: size)
    }

    /// One look in the strip. `tile` is the icon (the app may attach a matched-geometry id to it).
    public init<Tile: View>(choice name: String, tile: Tile, tileSize: CGFloat = SwiftlyLookMetric.choiceIcon,
                            chosen: Bool, locked: Bool, lockedNote: Text, lockGlyph: Image, colors: SwiftlyLookColors,
                            action: @escaping () -> Void) {
        self.init(mode: .choice, colors: colors, size: tileSize, name: name, chosen: chosen, locked: locked,
                  lockedNote: lockedNote, lockGlyph: lockGlyph, lead: AnyView(tile), action: action)
    }

    /// "Your look". `reserve` keeps room at the end for a decoration (the season's web).
    public init<Tile: View>(current tile: Tile, caption: Text, name: String, actionTitle: Text, reserve: Bool,
                            decoration: AnyView? = nil, accessibility: Text, colors: SwiftlyLookColors,
                            action: @escaping () -> Void) {
        self.init(mode: .current, colors: colors, name: name, caption: caption, actionTitle: actionTitle,
                  reserve: reserve, lead: AnyView(tile), decoration: decoration, accessibility: accessibility,
                  action: action)
    }

    /// The invitation. `top` is the picture (the fan of icons).
    public init<Top: View>(invite top: Top, title: Text, caption: Text, pill: Text, chevron: Image,
                           colors: SwiftlyLookColors, action: @escaping () -> Void) {
        self.init(mode: .invite, colors: colors, title: title, caption: caption, actionTitle: pill, chevron: chevron,
                  lead: AnyView(top), action: action)
    }

    /// A small capsule: a word, optionally a leading mark, on `fill` (the page's quiet surface by default).
    public init<Mark: View>(pill title: Text, mark: Mark?, strong: Bool = true, fill: Color? = nil,
                            colors: SwiftlyLookColors, action: @escaping () -> Void) {
        self.init(mode: .pill, colors: colors, title: title, chosen: strong, lead: mark.map { AnyView($0) },
                  filled: fill, action: action)
    }

    private var leadView: AnyView { lead ?? AnyView(EmptyView()) }

    public var body: some View {
        Group {
            switch mode {
            case .tile: tile
            case .choice: choice
            case .current: current
            case .invite: invite
            case .pill: pill
            }
        }
        .environment(\.swiftlyTextScales, true)
    }

    // MARK: Tile

    private var tile: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyLookMetric.tileRadius(size), style: .continuous)
        return lookIf(picture) {
            $0.resizable()
                .interpolation(.high)
                .frame(width: size, height: size)
                .clipShape(shape)
                .overlay { shape.strokeBorder(colors.border, lineWidth: 1) }
                .accessibilityHidden(true)
        }
    }

    // MARK: Choice

    private var choice: some View {
        Button { action?() } label: {
            VStack(spacing: SwiftlyLookMetric.choiceGap) {
                leadView
                    .overlay {
                        // The ring: 2 pt of the sheet's colour, then 2 pt of white.
                        RoundedRectangle(cornerRadius: SwiftlyLookMetric.ringRadius(size), style: .continuous)
                            .strokeBorder(colors.text, lineWidth: SwiftlyLookMetric.ringWidth)
                            .padding(-SwiftlyLookMetric.ringGap)
                            .opacity(chosen ? 1 : 0)
                    }
                    .opacity(locked ? SwiftlyLookMetric.rowDimmed : 1)
                    .overlay(alignment: .bottomTrailing) {
                        if locked {
                            lookIf(lockGlyph) {
                                $0.partFont(SwiftlyLookType.glyph(SwiftlyLookMetric.lockGlyph, weight: .bold))
                                    .foregroundStyle(colors.text)
                                    .frame(width: SwiftlyLookMetric.lockDisc, height: SwiftlyLookMetric.lockDisc)
                                    .background(colors.raised, in: Circle())
                                    .offset(x: SwiftlyLookMetric.lockOffset, y: SwiftlyLookMetric.lockOffset)
                                    .accessibilityHidden(true)
                            }
                        }
                    }
                Text(verbatim: name)
                    .partText(chosen ? SwiftlyLookType.smallStrong : SwiftlyLookType.small)
                    .foregroundStyle(chosen ? colors.text : colors.quiet)
                    .opacity(locked ? 0.6 : 1)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                    .padding(.horizontal, SwiftlyTokens.Size.insetFine)
            }
            .frame(width: SwiftlyLookMetric.column(scaled: column))
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyTileButtonStyle())
        .accessibilityLabel(Text(verbatim: name))
        .accessibilityValue(locked ? (lockedNote ?? Text(verbatim: "")) : Text(verbatim: ""))
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }

    // MARK: Current

    private var current: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.area, style: .continuous)
        return Button { action?() } label: {
            HStack(spacing: SwiftlyLookMetric.currentGap) {
                leadView
                VStack(alignment: .leading, spacing: SwiftlyLookMetric.currentLineGap) {
                    lookIf(caption) { $0.partText(SwiftlyLookType.caption).foregroundStyle(colors.quiet) }
                    Text(verbatim: name).partText(SwiftlyLookType.heading).foregroundStyle(colors.text)
                }
                Spacer(minLength: 0)
                lookIf(actionTitle) {
                    $0.partText(SwiftlyLookType.bodyStrong)
                        .foregroundStyle(colors.accent)
                        .padding(.trailing, reserve ? SwiftlyLookMetric.currentWebRoom : .zero)
                }
            }
            .padding(.horizontal, SwiftlyLookMetric.currentPadH)
            .padding(.vertical, SwiftlyLookMetric.currentPadV)
            .frame(minHeight: SwiftlyLookMetric.currentMinHeight)
            .background(colors.surface, in: shape)
            .overlay { decoration }
            .contentShape(shape)
        }
        .buttonStyle(SwiftlyTileButtonStyle())
        .accessibilityElement(children: .combine)
        .accessibilityLabel(accessibility ?? Text(verbatim: name))
    }

    // MARK: Invite

    private var invite: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyLookMetric.cardRadius, style: .continuous)
        return Button { action?() } label: {
            VStack(alignment: .leading, spacing: 0) {
                leadView.frame(maxWidth: .infinity)
                VStack(alignment: .leading, spacing: SwiftlyLookMetric.inviteLineGap) {
                    lookIf(title) { $0.partText(SwiftlyLookType.title).foregroundStyle(colors.text) }
                    lookIf(caption) {
                        $0.partText(SwiftlyLookType.caption)
                            .foregroundStyle(colors.quiet)
                            .lineSpacing(SwiftlyLookMetric.inviteCaptionSpacing)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    HStack(spacing: SwiftlyLookMetric.invitePillGap) {
                        lookIf(actionTitle) { $0 }
                        lookIf(chevron) { $0.partFont(SwiftlyLookType.glyph(11, weight: .bold)).accessibilityHidden(true) }
                    }
                    .partText(SwiftlyLookType.button)
                    .foregroundStyle(colors.text)
                    .padding(.horizontal, SwiftlyLookMetric.invitePillPadH)
                    .frame(height: SwiftlyLookMetric.invitePillHeight)
                    .swiftlyGlassPill(colors)
                    .padding(.top, SwiftlyLookMetric.invitePillTop)
                }
                .padding(.horizontal, SwiftlyLookMetric.inviteSide)
                .padding(.top, SwiftlyLookMetric.inviteTop)
                .padding(.bottom, SwiftlyLookMetric.inviteBottom)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            // The standard card, flat: the same fill as every other card on the page, no gradient, no live blur.
            .background(colors.surface, in: shape)
            .contentShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.area, style: .continuous))
        }
        .buttonStyle(SwiftlyTileButtonStyle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }

    // MARK: Pill

    private var pill: some View {
        Button { action?() } label: {
            HStack(spacing: SwiftlyLookMetric.pillGap) {
                leadView
                lookIf(title) { $0 }
            }
            .partText(chosen ? SwiftlyLookType.labelStrong : SwiftlyLookType.label)
            .foregroundStyle(lead == nil ? colors.text : colors.quiet)
            .padding(.leading, lead == nil ? SwiftlyLookMetric.pillPadH : SwiftlyLookMetric.pillLeading)
            .padding(.trailing, lead == nil ? SwiftlyLookMetric.pillPadH : SwiftlyLookMetric.pillTrailing)
            .frame(height: SwiftlyLookMetric.pillHeight)
            .background(filled ?? colors.surface, in: Capsule())
            .frame(minHeight: SwiftlyTokens.Size.controlHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyTileButtonStyle())
    }
}

extension View {
    /// The design's pill: a dark, slightly lighter capsule with a thin light edge. No material: a live blur over a whole
    /// page cost frames in the looks preview.
    public func swiftlyGlassPill(_ colors: SwiftlyLookColors) -> some View {
        background(Color.swiftlySRGBGrey(SwiftlyTokens.State.lookPillGrey, opacity: SwiftlyTokens.State.lookPillFill), in: Capsule())
            .overlay { Capsule().strokeBorder(colors.text.opacity(SwiftlyTokens.State.lookPillEdge), lineWidth: SwiftlyTokens.Size.edgeLine) }
    }

    /// A group of settings rows on the raised surface; greyed and inert while the look may not be worn yet.
    public func swiftlyLookGroup(_ colors: SwiftlyLookColors, wearable: Bool) -> some View {
        disabled(!wearable)
            .opacity(wearable ? 1 : SwiftlyLookMetric.groupDimmed)
            .background(colors.raised, in: RoundedRectangle(cornerRadius: SwiftlyLookMetric.groupRadius, style: .continuous))
    }
}

/// One row of the looks panel: a title and a control at the end (a switch, a segmented control, dots, a pill).
public struct SwiftlyLookRow<Trailing: View>: View {
    private let title: Text
    private let enabled: Bool
    private let isOn: Binding<Bool>?
    private let colors: SwiftlyLookColors
    private let trailing: Trailing

    /// A row with a control of its own at the end.
    public init(_ title: Text, enabled: Bool = true, colors: SwiftlyLookColors, @ViewBuilder trailing: () -> Trailing) {
        self.title = title; self.enabled = enabled; self.isOn = nil; self.colors = colors; self.trailing = trailing()
    }

    public var body: some View {
        Group {
            if let isOn {
                #if os(tvOS)
                Toggle(isOn: isOn) { label }
                    .disabled(!enabled)
                #else
                // Text at the start, the switch at the end, on every platform: a bare `Toggle` on the Mac sets label and
                // switch together in the middle.
                HStack(spacing: SwiftlyLookMetric.rowGap) {
                    label.frame(maxWidth: .infinity, alignment: .leading).accessibilityHidden(true)
                    Toggle(isOn: isOn) { label }
                        .labelsHidden()
                        .toggleStyle(.switch)
                        .disabled(!enabled)
                }
                #endif
            } else {
                HStack(spacing: SwiftlyLookMetric.rowGap) {
                    label.frame(maxWidth: .infinity, alignment: .leading)
                    trailing
                }
                .accessibilityElement(children: .combine)
            }
        }
        .opacity(enabled ? 1 : SwiftlyLookMetric.rowDimmed)
        .padding(.horizontal, SwiftlyLookMetric.rowPadH)
        .frame(minHeight: SwiftlyLookMetric.rowHeight)
        .environment(\.swiftlyTextScales, true)
    }

    private var label: some View {
        title
            .partText(SwiftlyLookType.bodyStrong)
            .foregroundStyle(colors.text)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
    }

    fileprivate init(toggle title: Text, enabled: Bool, isOn: Binding<Bool>, colors: SwiftlyLookColors, trailing: Trailing) {
        self.title = title; self.enabled = enabled; self.isOn = isOn; self.colors = colors; self.trailing = trailing
    }
}

extension SwiftlyLookRow where Trailing == EmptyView {
    /// A row that is a switch.
    public init(toggle title: Text, enabled: Bool = true, isOn: Binding<Bool>, colors: SwiftlyLookColors) {
        self.init(toggle: title, enabled: enabled, isOn: isOn, colors: colors, trailing: EmptyView())
    }
}

/// The hairline between two rows of the looks panel, set in from the start.
public struct SwiftlyLookDivider: View {
    private let colors: SwiftlyLookColors
    public init(colors: SwiftlyLookColors) { self.colors = colors }
    public var body: some View {
        Rectangle().fill(colors.line).frame(height: SwiftlyTokens.Size.edgeLine).padding(.leading, SwiftlyLookMetric.rowPadH)
    }
}

// MARK: - The drawn miniature

/// **A phone of 104 x 208 showing the home page in a look.** Drawn, not a screenshot: the page title, a heart, a row,
/// the bar, all in the look's own colours. Its type scales with the picture, never with the text size.
public struct SwiftlyLookMiniature: View {
    private let colors: SwiftlyLookColors
    private let glowColor: Color
    private let title: Text
    private let row: Text
    private let heart: Image
    private let corner: CGFloat

    private static let size = CGSize(width: SwiftlyTokens.Size.lookMiniW, height: SwiftlyTokens.Size.lookMiniH)
    private static let pad: CGFloat = SwiftlyTokens.Size.lookMiniPad

    /// - Parameters:
    ///   - colors: the look's colours (page, accent, text).
    ///   - corner: the corner of the phone (the app's card corner).
    public init(colors: SwiftlyLookColors, title: Text, row: Text, heart: Image, corner: CGFloat) {
        self.colors = colors; self.glowColor = colors.accent; self.title = title; self.row = row; self.heart = heart
        self.corner = corner
    }

    public var body: some View {
        let accent = glowColor
        ZStack(alignment: .topLeading) {
            colors.page
            EllipticalGradient(colors: [accent.opacity(SwiftlyTokens.State.lookMiniGlow), accent.opacity(0)],
                               center: .top, startRadiusFraction: 0, endRadiusFraction: 0.75)
                .frame(height: SwiftlyTokens.Size.lookGlowHeight)
            // The title the Start page has instead of a logo, at the scale of this picture.
            title.partDrawnText(11, weight: .bold).foregroundStyle(colors.text)
                .offset(x: Self.pad, y: SwiftlyTokens.Size.lookMiniTitleY)
            heart.partDrawnText(10, weight: .regular).foregroundStyle(colors.text)
                .frame(maxWidth: .infinity, alignment: .trailing)
                .padding(.trailing, Self.pad)
                .offset(y: SwiftlyTokens.Size.lookMiniTagY)
            row.partDrawnText(7.5, weight: .semibold).foregroundStyle(colors.text)
                .lineLimit(1)
                .offset(x: Self.pad, y: SwiftlyTokens.Size.lookMiniRowY)
            poster(width: SwiftlyTokens.Size.lookMiniHeroW, height: SwiftlyTokens.Size.lookMiniHeroH, corner: SwiftlyTokens.Size.lookMiniHeroCorner, progress: 0.44, accent: accent).offset(x: Self.pad, y: SwiftlyTokens.Size.lookMiniHeroY)
            poster(width: SwiftlyTokens.Size.lookMiniThumbW, height: SwiftlyTokens.Size.lookMiniThumbH, corner: SwiftlyTokens.Size.lookMiniThumbCorner).offset(x: Self.pad, y: SwiftlyTokens.Size.lookMiniThumbY)
            poster(width: SwiftlyTokens.Size.lookMiniThumbW, height: SwiftlyTokens.Size.lookMiniThumbH, corner: SwiftlyTokens.Size.lookMiniThumbCorner).offset(x: SwiftlyTokens.Size.lookMiniThumbX, y: SwiftlyTokens.Size.lookMiniThumbY)
            tabBar(accent: accent).frame(maxHeight: .infinity, alignment: .bottom)
        }
        .frame(width: Self.size.width, height: Self.size.height)
        .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
        .overlay { RoundedRectangle(cornerRadius: corner, style: .continuous).strokeBorder(colors.text.opacity(SwiftlyTokens.State.lookMiniEdge), lineWidth: SwiftlyTokens.Size.edgeLine) }
        .accessibilityHidden(true)
    }

    private func poster(width: CGFloat, height: CGFloat, corner: CGFloat, progress: Double? = nil,
                        accent: Color = .clear) -> some View {
        RoundedRectangle(cornerRadius: corner, style: .continuous)
            .fill(LinearGradient(colors: [colors.raised, colors.control], startPoint: .top, endPoint: .bottom))
            .overlay(alignment: .bottomLeading) {
                if let progress {
                    ZStack(alignment: .leading) {
                        Rectangle().fill(colors.text.opacity(SwiftlyTokens.State.lookMiniProgressAlpha))
                        Rectangle().fill(accent).frame(width: width * progress)
                    }
                    .frame(height: SwiftlyTokens.Size.lookMiniProgress)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
            .frame(width: width, height: height)
    }

    private func tabBar(accent: Color) -> some View {
        HStack {
            ForEach(0..<4, id: \.self) { index in
                RoundedRectangle(cornerRadius: SwiftlyTokens.Size.lookMiniBarRadius, style: .continuous)
                    .fill(index == 0 ? accent : Color.swiftlySRGBGrey(SwiftlyTokens.State.lookMiniBarGrey, opacity: 1))
                    .frame(width: SwiftlyTokens.Size.lookMiniDot, height: SwiftlyTokens.Size.lookMiniDot)
                    .frame(maxWidth: .infinity)
            }
        }
        .frame(height: SwiftlyTokens.Size.lookMiniFootH)
        .overlay(alignment: .top) { Rectangle().fill(colors.line).frame(height: SwiftlyTokens.Size.edgeLine) }
    }
}

// MARK: - The fan of icons

/// One icon of the fan.
public struct SwiftlyLookFanIcon: Sendable {
    public let name: String
    public let turn: Double
    public let drop: CGFloat
    public let size: CGFloat
    public let delay: Double
    public init(name: String, turn: Double, drop: CGFloat, size: CGFloat, delay: Double) {
        self.name = name; self.turn = turn; self.drop = drop; self.size = size; self.delay = delay
    }
}

/// **Five icons in a fan, bobbing gently; the middle one gets a white ring now and then.** Plain repeating animations of
/// offset and opacity on each icon, nothing that rebuilds the whole fan each frame. Still when `stopped`.
public struct SwiftlyLookFan: View {
    private let icons: [SwiftlyLookFanIcon]
    private let stopped: Bool
    private let colors: SwiftlyLookColors
    private let corner: CGFloat

    public init(icons: [SwiftlyLookFanIcon], stopped: Bool, colors: SwiftlyLookColors, corner: CGFloat = SwiftlyLookMetric.cardRadius) {
        self.icons = icons; self.stopped = stopped; self.colors = colors; self.corner = corner
    }

    public var body: some View {
        HStack(alignment: .top, spacing: -10) {
            ForEach(icons.indices, id: \.self) { index in
                let icon = icons[index]
                Bobbing(icon: icon, stopped: stopped, corner: corner)
                    .offset(y: icon.drop)
                    .zIndex(index == icons.count / 2 ? 2 : 0)
            }
        }
        .padding(.top, SwiftlyTokens.Size.lookFanTop)
        .frame(height: SwiftlyTokens.Size.lookFanHeight, alignment: .top)
        .accessibilityHidden(true)
    }

    /// The slow bob (1.6 s each way, so a 3.2 s period). No motion token describes a loop.
    fileprivate static let bobPeriod: Double = 3.2

    private struct Bobbing: View {
        let icon: SwiftlyLookFanIcon
        let stopped: Bool
        let corner: CGFloat
        @Environment(\.accessibilityReduceMotion) private var reduceMotion

        var body: some View {
            let loops = SwiftlyLoop.runs(active: true, reduceMotion: reduceMotion, stopped: stopped)
            let shape = RoundedRectangle(cornerRadius: corner, style: .continuous)
            Image(icon.name)
                .resizable()
                .frame(width: icon.size, height: icon.size)
                .clipShape(shape)
                // No blinking pick ring: it showed a selection nobody made, endlessly, on a page people visit often.
                .shadow(color: SwiftlyTokens.Shadows.small.color.color, radius: SwiftlyTokens.Shadows.small.blur, y: SwiftlyTokens.Shadows.small.y)
                .rotationEffect(.degrees(icon.turn))
                .modifier(Bob(loops: loops, delay: icon.delay))
        }
    }
}

/// Draws `content` for a value that may be missing; nothing when it is.
@ViewBuilder func lookIf<Value, Content: View>(_ value: Value?, @ViewBuilder _ content: (Value) -> Content) -> some View {
    if let value { content(value) }
}

/// The bob of one fan icon, driven by the clock so it ends when the loop must stand still.
private struct Bob: ViewModifier {
    let loops: Bool
    let delay: Double

    func body(content: Content) -> some View {
        TimelineView(.animation(paused: !loops)) { context in
            let time = context.date.timeIntervalSinceReferenceDate - delay
            content.offset(y: loops ? -3 * SwiftlyLoop.wave(time: time, period: SwiftlyLookFan.bobPeriod) : 0)
        }
    }
}

// MARK: - The overlapping look icons

/// **Three look icons overlapping, the middle one larger and on top**: the support card's picture. Fixed, no motion.
public struct SwiftlyLookStack: View {
    private let icons: [Image]

    public init(icons: [Image]) { self.icons = icons }

    /// How wide the stack is, for a row that gives it its room.
    public var width: CGFloat {
        icons.indices.map(size).reduce(0, +) - SwiftlyLookMetric.stackOverlap * CGFloat(max(icons.count - 1, 0))
    }

    private func size(_ index: Int) -> CGFloat { index == icons.count / 2 ? SwiftlyLookMetric.stackMiddle : SwiftlyLookMetric.stackSide }

    public var body: some View {
        HStack(spacing: -SwiftlyLookMetric.stackOverlap) {
            ForEach(icons.indices, id: \.self) { index in
                icons[index]
                    .resizable()
                    .frame(width: size(index), height: size(index))
                    .clipShape(RoundedRectangle(cornerRadius: size(index) * SwiftlyLookMetric.tileCorner, style: .continuous))
                    .shadow(color: SwiftlyTokens.Shadows.knob.color.color, radius: SwiftlyTokens.Shadows.knob.blur, y: SwiftlyTokens.Shadows.knob.y)
                    .zIndex(index == icons.count / 2 ? 1 : 0)
            }
        }
        .accessibilityHidden(true)
    }
}
