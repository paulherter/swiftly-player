import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

// One tab bar family. "We change the tab bar" means one edit here: the glyph, the label, the accent on the selected tab,
// the press and the pop, the ground, the edge veil. The phone's bottom bar, the iPad's rail, the Duo's icon rail and the
// Mac's sidebar list are modes of the same bar; a deep page that hides the bar is the mode `.hidden`. A platform or a page
// never gets its own copy.

/// Which bar this is.
extension EnvironmentValues {
    /// **The bottom strip's tabs during an entrance** (the app's cold start): how far below their place and how visible.
    /// Only the tabs: fading the whole bar faded its blur and tone too, and the page showed through brighter for a moment
    /// (the bar has to be there at once).
    @Entry public var swiftlyTabItemsEntry: SwiftlyTabItemsEntry = .shown
}

public struct SwiftlyTabItemsEntry: Equatable, Sendable {
    public var rise: CGFloat
    public var opacity: Double
    public init(rise: CGFloat, opacity: Double) { self.rise = rise; self.opacity = opacity }
    public static let shown = SwiftlyTabItemsEntry(rise: 0, opacity: 1)
}

public enum SwiftlyTabBarMode: Sendable, Equatable {
    /// iPhone: the strip along the bottom edge, icon over label, on the edge veil (blur and tone, no line).
    case bottom
    /// iPad: the column on the leading edge, the same tabs 64 pt high, an opaque ground with a hairline on its trailing edge.
    case rail
    /// Duo: a narrow column of glyphs on the trailing edge; the names stay for VoiceOver.
    case railIcons
    /// iPhone: the strip has stepped aside for the on-screen keyboard (Search: the field rides on the keyboard). Nothing is
    /// drawn, but the strip's band still owns its touches: the bar leaves in the frame the keyboard starts to rise, and the
    /// keyboard covers the band only when it is up (the same on the way down). A tap where a tab was in between reached the
    /// page underneath and opened it. `.hidden` is for a bar that has no place at all (a page over the app, a wide layout).
    case aside
    /// Mac: the sidebar list, glyph and name in a row with the menu shortcut at the end, groups with a small heading.
    case list
    /// iPad (element-18): the sidebar on the leading edge, `Size.sidebar` wide: the list of the Mac with the iPad's row (44 high,
    /// glyph 22, name 16, the chosen row on the selected surface with the accent only on its glyph). Under the rows `below` may
    /// carry the library (the bookmarks) and `footer` stays at the foot.
    case sidebar
    /// A deep page (or a page held sideways): the bar is not there.
    case hidden
}

/// The colours that follow the app's look. The defaults are the design tokens; the app passes its own where the user's
/// look changes them (the accent above all).
public struct SwiftlyTabLook: Sendable {
    /// The selected tab (the one place where the accent carries selection, as in Apple's own bars).
    public var accent: Color
    /// A tab at rest.
    public var idle: Color
    /// The ground the bar stands on and the tone of its edge veil; the badge's text sits in it.
    public var ground: Color
    /// The hairline of the rail's inner edge.
    public var line: Color
    /// List mode: a row at rest, a row under the pointer, the surface under the pointer or a press, the list's ground, the
    /// group heading and the shortcut.
    public var listIdle: Color
    public var listHover: Color
    public var hoverFill: Color
    public var listGround: Color
    public var quiet: Color

    public init(accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                idle: Color = SwiftlyTokens.Colors.textTertiary.color,
                ground: Color = SwiftlyTokens.Colors.surfaceBase.color,
                line: Color = SwiftlyTokens.Colors.borderHairline.color,
                listIdle: Color = SwiftlyTokens.Colors.textSecondary.color,
                listHover: Color = SwiftlyTokens.Colors.textPrimary.color,
                hoverFill: Color = SwiftlyTokens.Colors.surfaceHover.color,
                listGround: Color = SwiftlyTokens.Colors.surfaceGroup.color,
                quiet: Color = SwiftlyTokens.Colors.textTertiary.color) {
        self.accent = accent
        self.idle = idle
        self.ground = ground
        self.line = line
        self.listIdle = listIdle
        self.listHover = listHover
        self.hoverFill = hoverFill
        self.listGround = listGround
        self.quiet = quiet
    }

    /// Sidebar mode: the ground of the column (surface.control) and the surface of the chosen row (surface.selected).
    public var sidebarGround: Color = SwiftlyTokens.Colors.surfaceControl.color
    public var sidebarSelected: Color = SwiftlyTokens.Colors.surfaceSelected.color

    public static let tokens = SwiftlyTabLook()
}

/// Values the bar needs that no design token names yet.
public enum SwiftlyTabTheme {
    /// The home-indicator area inside `size.tab-bar` (83 = 49 strip + 34). A fixed layout constant: pages read the strip's
    /// height before any view exists, so the live safe area cannot be used there.
    public static let homeArea: CGFloat = 34
    /// The strip above the home indicator: what the four tabs share.
    public static let stripHeight: CGFloat = SwiftlyTokens.Size.tabBar - homeArea
    /// How far the bar's soft veil reaches up from the screen's bottom edge: its own height less the drop below the edge.
    public static let veilReach: CGFloat = SwiftlyEdgeFade.height(.bottom) - SwiftlyTokens.Size.blurBarBottomDrop
    /// **The room a page keeps under its last line, above the safe area.** The veil is much taller than the strip: with the strip
    /// and 12 alone the last row ended inside it, dark and out of reach. At the end of the scroll the last line stands above the veil.
    /// `above`: what else stands on the strip (the mini player); the veil reaches past it, so the taller of the two counts.
    public static func scrollRoom(homeArea: CGFloat, above: CGFloat = 0) -> CGFloat {
        max(stripHeight + SwiftlyTokens.Spacing.md + above, veilReach - homeArea)
    }
    /// Width of the iPad rail and of the Duo's icon rail.
    public static let railWidth: CGFloat = 88
    public static let railIconsWidth: CGFloat = 96
    /// Height of a tab in a rail.
    public static let railTab: CGFloat = 64
    /// The glyph's height in the bottom bar's tab, and its font sizes (with labels, glyph only).
    public static let glyphHeight: CGFloat = 26
    public static let glyphSize: CGFloat = 24
    public static let glyphOnlySize: CGFloat = 25
    /// List mode: the glyph's size, the gap to the name, the row's sides, the gap between rows, the heading's insets.
    public static let listGlyph: CGFloat = 18
    public static let listRowGap: CGFloat = 2
    public static let listSide: CGFloat = 10
    public static let listHeadingSide: CGFloat = 20
    public static let listHeadingTop: CGFloat = 22
    public static let listHeadingBottom: CGFloat = 6
    /// The surface of a hovered or pressed row (white at this share).
    public static let hoverFill: Double = 0.06
    /// The surface under the selected row (accent at this share).
    public static let selectedFill: Double = 0.12
    /// The running-downloads badge: offset outward from the glyph (on the glyph it would cover it).
    public static let badgeOffsetX: CGFloat = 11
    public static let badgeOffsetY: CGFloat = -7
    /// Sidebar mode (design tokens `--nav-row`, `--nav-icon`, `--nav-font` of the iPad context; the sides are space-3).
    public static let sidebarRow: CGFloat = 44
    public static let sidebarGlyph: CGFloat = 22
    public static let sidebarSide: CGFloat = SwiftlyTokens.Spacing.md
    static let sidebarName = TypeToken(size: 16, weight: .medium, tracking: 0, lineHeight: 20)

    static func glyph(size: CGFloat, weight: TypeWeight) -> TypeToken {
        TypeToken(size: Double(size), weight: weight, tracking: 0, lineHeight: Double(size))
    }
}

#if os(iOS)
extension SwiftlyTabTheme {
    /// The home-indicator area of this device, from its kind and its screen (never from the window, see `noHomeAreaLift`): none on a
    /// phone with a home button (screens up to 736 pt tall), 20 on an iPad, `homeArea` on every other phone.
    @MainActor static var deviceHomeArea: CGFloat {
        guard UIDevice.current.userInterfaceIdiom == .phone else { return 20 }
        return UIScreen.main.bounds.height <= 736 ? 0 : homeArea
    }
    /// ``scrollRoom(homeArea:above:)`` on this device.
    @MainActor public static func scrollRoom(above: CGFloat = 0) -> CGFloat { scrollRoom(homeArea: deviceHomeArea, above: above) }
}
#endif

/// One tab. The glyph arrives already in the state it should show (the outline at rest, the filled twin when selected).
public struct SwiftlyTabItem<ID: Hashable>: Identifiable {
    public let id: ID
    public var title: Text
    public var glyph: Image
    /// The glyph of the icon rail, when it is not the same one.
    public var iconOnlyGlyph: Image?
    /// A number on the glyph (running downloads); `0` draws nothing. `badgeLabel` is what VoiceOver says.
    public var badge: Int
    public var badgeLabel: Text?
    /// List mode: the menu shortcut at the row's end ("⌘2").
    public var shortcut: String?
    /// The accessibility identifier, so a test finds the tab without its translated name.
    public var identifier: String?

    public init(id: ID, title: Text, glyph: Image, iconOnlyGlyph: Image? = nil, badge: Int = 0, badgeLabel: Text? = nil,
                shortcut: String? = nil, identifier: String? = nil) {
        self.id = id
        self.title = title
        self.glyph = glyph
        self.iconOnlyGlyph = iconOnlyGlyph
        self.badge = badge
        self.badgeLabel = badgeLabel
        self.shortcut = shortcut
        self.identifier = identifier
    }
}

/// A group of tabs, with an optional small heading (list mode).
public struct SwiftlyTabSection<ID: Hashable>: Identifiable {
    public let id: Int
    public var heading: Text?
    public var items: [SwiftlyTabItem<ID>]

    public init(id: Int = 0, heading: Text? = nil, items: [SwiftlyTabItem<ID>]) {
        self.id = id
        self.heading = heading
        self.items = items
    }
}

/// What a second tap on the tab that is already open does, as in Apple's apps: a tab with pages pushed goes back to its
/// root; a tab already at its root scrolls to the top. The bar reports the tap (it writes the same selection again); the
/// app owns its stacks and applies this rule, so Player and Music share one answer.
public enum SwiftlyTabRetap: Equatable, Sendable {
    case popToRoot
    case scrollToTop

    /// - Parameter stackDepth: how many pages lie on the tab's navigation stack (0 at the root).
    public static func action(stackDepth: Int) -> SwiftlyTabRetap { stackDepth > 0 ? .popToRoot : .scrollToTop }
}

public struct SwiftlyTabBar<ID: Hashable, Footer: View>: View {
    @Environment(\.swiftlyTabItemsEntry) private var itemsEntry
    private let mode: SwiftlyTabBarMode
    private let sections: [SwiftlyTabSection<ID>]
    private let selected: ID?
    private let look: SwiftlyTabLook
    private let typeface: SwiftlyTypeface?
    private let topInset: CGFloat
    private let width: CGFloat?
    private let rowHeight: CGFloat
    private let focusShown: Bool
    private let select: (ID) -> Void
    private let footer: Footer
    private let below: AnyView?
    @Namespace private var selectionGlide
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// - Parameters:
    ///   - selected: the tab that carries the selection; `nil` while a page outside the tabs (the profile) is open.
    ///   - topInset: rail and list: the room above the first tab (window buttons, status column).
    ///   - width: rail and list: the column's width; the mode's own when `nil`.
    ///   - rowHeight: list: the row's height (the desktop token `size.sidebar-row-height`).
    ///   - focusShown: list: draw keyboard focus on a row (once keyboard navigation started).
    ///   - footer: rail and list: what stands at the foot of the column (the offer, the account).
    public init(_ mode: SwiftlyTabBarMode, sections: [SwiftlyTabSection<ID>], selected: ID?, look: SwiftlyTabLook = .tokens,
                typeface: SwiftlyTypeface? = nil, topInset: CGFloat = 0, width: CGFloat? = nil,
                rowHeight: CGFloat = 32, focusShown: Bool = false, below: AnyView? = nil, select: @escaping (ID) -> Void,
                @ViewBuilder footer: () -> Footer) {
        self.below = below
        self.mode = mode
        self.sections = sections
        self.selected = selected
        self.look = look
        self.typeface = typeface
        self.topInset = topInset
        self.width = width
        self.rowHeight = rowHeight
        self.focusShown = focusShown
        self.select = select
        self.footer = footer()
    }

    /// The strip's height; pages keep this much room at the bottom.
    public static var stripHeight: CGFloat { SwiftlyTabTheme.stripHeight }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        switch mode {
        case .hidden: EmptyView()
        // The strip and the rail tabs have a fixed height: their titles stay put and the large content viewer shows them.
        case .bottom: styled(bottomBar).environment(\.swiftlyTextScales, false)
        case .aside: if !SwiftlyTabLevers.asideOff { asideShield }
        case .rail, .railIcons: styled(rail).environment(\.swiftlyTextScales, false)
        case .list, .sidebar: styled(list)
        }
    }

    @ViewBuilder private func styled<V: View>(_ view: V) -> some View {
        if let typeface { view.environment(\.swiftlyTypeface, typeface) } else { view }
    }

    private var items: [SwiftlyTabItem<ID>] { sections.flatMap(\.items) }

    private func tab(_ item: SwiftlyTabItem<ID>) -> some View {
        SwiftlyTabButton(item: item, mode: mode, active: item.id == selected, look: look) { select(item.id) }
    }

    // MARK: Bottom

    /// A phone with a home button (iPhone SE, 8: screens up to 736 pt tall) has no home-indicator area under the strip, and
    /// the labels, which hang 4 pt below the strip on the others, were cut by the screen's edge (a test): the tabs sit
    /// 8 pt higher there. A constant read once from the screen's size: the first version read the window's safe area
    /// while the bar was built, and the whole page stayed black.
    private static var noHomeAreaLift: CGFloat {
        #if os(iOS)
        return SwiftlyTabTheme.deviceHomeArea == 0 ? -8 : 0
        #else
        return 0
        #endif
    }

    private var bottomBar: some View {
        HStack(spacing: 0) {
            ForEach(items) { tab($0) }
        }
        // The cold start's entrance moves only the tabs: the ground stands from the first frame (`swiftlyTabItemsEntry`).
        .offset(y: itemsEntry.rise + Self.noHomeAreaLift)
        .opacity(itemsEntry.opacity)
        // Measured against the system bar of iOS 26 (393 pt phone): its tabs have a pitch of 82.7 pt and the glyph starts
        // 10 pt below the bar's top; ours had 98 pt and 8 pt.
        .padding(.horizontal, SwiftlyTokens.Spacing.tabBarSide)
        .padding(.top, SwiftlyTokens.Spacing.tabBarTop)
        .frame(height: SwiftlyTabTheme.stripHeight, alignment: .top)
        // The ground must run to the bottom edge, not only to the safe area; otherwise content keeps showing through
        // below the bar, in the home-indicator area.
        .background {
            hungGround
                // The bar's band is a solid surface for the finger too: a tap beside the tabs or in the home-indicator
                // area must not open the poster that shows blurred underneath. Only the fade above the bar lets touches through.
                .overlay { Color.clear.contentShape(Rectangle()).onTapGesture {} }
                .ignoresSafeArea(edges: .bottom)
        }
        // **The full frame is not decoration.** The overlay measures itself against its host, and with the keyboard open the
        // host has already shrunk: the bar then stood in the middle of the image. The full frame plus ignoring the keyboard
        // area hangs it on the real bottom edge again.
        .frame(maxHeight: .infinity, alignment: .bottom)
        .ignoresSafeArea(.keyboard, edges: .bottom)
    }

    /// On iOS 18 (seen on 18.6) `ignoresSafeArea` does not lengthen a ground that is taller than the strip by itself (the veil asks for the
    /// whole bar): it stayed centred on the strip and ended 14 pt above the screen's edge, and the page showed there (F-451).
    /// Hung on a clear box of the strip's own size it reaches the edge. iOS 26 and later, an iPad, and a phone with a home
    /// button keep the ground as it is.
    @ViewBuilder private var hungGround: some View {
        if #available(iOS 26.0, *) {
            bottomGround
        } else {
            #if os(iOS)
            if phoneWithHomeArea { Color.clear.overlay(alignment: .bottom) { bottomGround } } else { bottomGround }
            #else
            bottomGround
            #endif
        }
    }

    #if os(iOS)
    /// On iOS 18 only the SE has a home button left (667 pt, less with Display Zoom). A zoomed phone with a home area reports 693 pt,
    /// which `deviceHomeArea` takes for one with a button.
    private var phoneWithHomeArea: Bool {
        UIDevice.current.userInterfaceIdiom == .phone && UIScreen.main.bounds.height > 667
    }
    #endif

    /// The band of the strip without the bar: the same frame as `bottomBar`, down to the bottom edge, hung on the real bottom
    /// edge while the keyboard is up, and a shield that swallows every touch.
    private var asideShield: some View {
        SwiftlyTouchShield()
            .frame(height: SwiftlyTabTheme.stripHeight)
            .background { SwiftlyTouchShield().ignoresSafeArea(edges: .bottom) }
            .frame(maxHeight: .infinity, alignment: .bottom)
            .ignoresSafeArea(.keyboard, edges: .bottom)
            .accessibilityHidden(true)
    }

    @ViewBuilder private var bottomGround: some View {
        #if os(iOS)
        SwiftlyEdgeBlur(.bottom, tone: look.ground)
        #else
        look.ground.overlay(alignment: .top) { Rectangle().fill(look.line).frame(height: SwiftlyPartsTheme.tabHairline) }
        #endif
    }

    // MARK: Rail

    private var rail: some View {
        let onRight = mode == .railIcons
        let columnWidth = width ?? (onRight ? SwiftlyTabTheme.railIconsWidth : SwiftlyTabTheme.railWidth)
        return VStack(spacing: 0) {
            Color.clear.frame(height: topInset)
            ForEach(items) { tab($0) }
            Spacer(minLength: 0)
            footer
        }
        .frame(width: columnWidth)
        // The ground runs to both edges, not only to the safe area.
        .background { look.ground.ignoresSafeArea() }
        .overlay(alignment: onRight ? .leading : .trailing) {
            Rectangle().fill(look.line).frame(width: SwiftlyPartsTheme.tabHairline).ignoresSafeArea()
        }
    }

    // MARK: List

    private var list: some View {
        let sidebar = mode == .sidebar
        return VStack(alignment: .leading, spacing: 0) {
            Color.clear.frame(height: topInset)
            ForEach(sections) { section in
                if let heading = section.heading {
                    SwiftlyTabHeading(text: heading, look: look)
                        .padding(.horizontal, SwiftlyTabTheme.listHeadingSide)
                        .padding(.top, SwiftlyTabTheme.listHeadingTop)
                        .padding(.bottom, SwiftlyTabTheme.listHeadingBottom)
                }
                VStack(spacing: SwiftlyTabTheme.listRowGap) {
                    ForEach(section.items) { item in
                        SwiftlyTabRow(item: item, active: item.id == selected, look: look, sidebar: sidebar,
                                      height: sidebar ? SwiftlyTabTheme.sidebarRow : rowHeight, focusShown: focusShown, glide: sidebar ? nil : selectionGlide) { select(item.id) }
                            // Sidebar: only the colour changes, at once, even inside an outer animation
                            // (no back and forth, only the colour changes).
                            .transaction(value: selected) { if sidebar { $0.animation = nil } }
                    }
                }
                .padding(.horizontal, sidebar ? SwiftlyTabTheme.sidebarSide : SwiftlyTabTheme.listSide)
            }
            if let below { below }
            Spacer(minLength: 0)
            footer
        }
        .frame(width: sidebar ? width ?? SwiftlyTokens.Size.sidebarIpad : width)
        .frame(maxHeight: .infinity, alignment: .top)
        .background { (sidebar ? look.sidebarGround : look.listGround).ignoresSafeArea() }
        // The chosen row's fill moves to the new row (select token) instead of jumping; Reduce Motion: a short fade. The iPad
        // sidebar does not glide: the choice just stands there, like the phone's tab bar.
        .animation(sidebar ? nil : SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion), value: selected)
    }
}

extension SwiftlyTabBar where Footer == EmptyView {
    public init(_ mode: SwiftlyTabBarMode, sections: [SwiftlyTabSection<ID>], selected: ID?, look: SwiftlyTabLook = .tokens,
                typeface: SwiftlyTypeface? = nil, topInset: CGFloat = 0, width: CGFloat? = nil,
                rowHeight: CGFloat = 32, focusShown: Bool = false, below: AnyView? = nil, select: @escaping (ID) -> Void) {
        self.init(mode, sections: sections, selected: selected, look: look, typeface: typeface, topInset: topInset,
                  width: width, rowHeight: rowHeight, focusShown: focusShown, below: below, select: select) { EmptyView() }
    }

    /// A single group, no heading: the phone's four or five tabs.
    public init(_ mode: SwiftlyTabBarMode, items: [SwiftlyTabItem<ID>], selected: ID?, look: SwiftlyTabLook = .tokens,
                typeface: SwiftlyTypeface? = nil, select: @escaping (ID) -> Void) {
        self.init(mode, sections: [SwiftlyTabSection(items: items)], selected: selected, look: look, typeface: typeface,
                  select: select) { EmptyView() }
    }
}

// MARK: - The tab in the bottom bar and the rails

/// Test levers of the tab bar (read once; a generic view cannot hold a static).
enum SwiftlyTabLevers {
    /// SWIFTLY_TAB_ASIDE_OFF: `.aside` draws nothing at all, as before the shield, so the proof can show the gap.
    static let asideOff = ProcessInfo.processInfo.environment["SWIFTLY_TAB_ASIDE_OFF"] != nil
}

#if canImport(UIKit) && !os(tvOS)
/// A real UIKit view that swallows touches: nothing beneath it is reached. A view of its own class, so a `hitTest` names it
/// (the app's tab-strip probe reads that in tests).
public final class SwiftlyTouchShieldView: UIView {}

/// Swallows every touch on its area, see ``SwiftlyTouchShieldView``.
struct SwiftlyTouchShield: UIViewRepresentable {
    func makeUIView(context: Context) -> SwiftlyTouchShieldView {
        let view = SwiftlyTouchShieldView()
        view.backgroundColor = .clear
        view.isAccessibilityElement = false
        return view
    }
    func updateUIView(_ view: SwiftlyTouchShieldView, context: Context) {}
}
#else
/// Swallows every touch on its area (the platforms without UIKit: a tap gesture that does nothing).
struct SwiftlyTouchShield: View {
    var body: some View { Color.clear.contentShape(Rectangle()).onTapGesture {} }
}
#endif

struct SwiftlyTabButton<ID: Hashable>: View {
    let item: SwiftlyTabItem<ID>
    let mode: SwiftlyTabBarMode
    let active: Bool
    let look: SwiftlyTabLook
    let select: () -> Void

    @Environment(\.swiftlyTypeface) private var typeface

    private var iconOnly: Bool { mode == .railIcons }

    var body: some View {
        // Press 0.88 under the finger (token state.pressed-glyph), the same spring in and out.
        Button(action: select) { content }
            .buttonStyle(SwiftlyPressStyle(.glyph))
            .accessibilityLabel(item.title)
            .accessibilityShowsLargeContentViewer {
                (iconOnly ? item.iconOnlyGlyph ?? item.glyph : item.glyph)
                item.title
            }
            .accessibilityIdentifier(item.identifier ?? "")
            .accessibilityAddTraits(active ? [.isButton, .isSelected] : .isButton)
    }

    @ViewBuilder private var content: some View {
        let size = iconOnly ? SwiftlyTabTheme.glyphOnlySize : SwiftlyTabTheme.glyphSize
        let kern = VStack(spacing: iconOnly ? SwiftlyTokens.Spacing.xs : 3) {
            // No pop after a tab change: tabs switch tens of times a day and the press already answered the finger.
            (iconOnly ? item.iconOnlyGlyph ?? item.glyph : item.glyph)
                .font(typeface.font(SwiftlyTabTheme.glyph(size: size, weight: active ? .semibold : .regular)))
                .frame(height: iconOnly ? nil : SwiftlyTabTheme.glyphHeight)
                // Swaps in place even when the tab change runs inside an animation (see the list row).
                .contentTransition(.identity)
                .overlay(alignment: .topTrailing) {
                    if item.badge > 0 { SwiftlyTabBadge(count: item.badge, label: item.badgeLabel, look: look) }
                }
            if !iconOnly {
                // Same weight in every state, as in Apple's bar: no width jump on a tab change.
                item.title.partText(SwiftlyTokens.TypeScale.labelTab)
                    // A longer translated name shrinks a little before it wraps into a second line that the fixed strip would clip.
                    .lineLimit(1).minimumScaleFactor(SwiftlyTokens.State.tabTitleMinScale)
            }
        }
        // **The one exception: here the accent carries the selection.** "Selected means white and weight" applies to
        // everything except the tab bar: Apple's own apps colour the selected tab in the accent, without exception, and it
        // is where a person first sees an app's colour. The tabs *within* a page stay with white and weight.
        .foregroundStyle(active ? look.accent : look.idle)
        .frame(maxWidth: .infinity)

        switch mode {
        case .rail, .railIcons:
            kern.frame(height: SwiftlyTabTheme.railTab).contentShape(Rectangle())
        default:
            // Tap area of at least 44 pt (Apple's minimum), set before the content shape.
            kern.frame(minHeight: SwiftlyPartsTheme.minTarget).contentShape(Rectangle())
        }
    }
}

/// The running-downloads badge: on the accent, offset outward (on the glyph it would cover it).
struct SwiftlyTabBadge: View {
    let count: Int
    let label: Text?
    let look: SwiftlyTabLook
    @Environment(\.swiftlyTypeface) private var typeface

    /// Capped so a huge count never widens the badge (and with it the tab).
    private var shown: String { count > 999 ? "999+" : count.formatted() }

    var body: some View {
        Text(verbatim: shown)
            .font(typeface.font(SwiftlyTabTheme.glyph(size: 10, weight: .semibold)))
            .monospacedDigit()
            .lineLimit(1)
            .fixedSize()
            .foregroundStyle(look.ground)
            .padding(.horizontal, SwiftlyTokens.Spacing.xs)
            .padding(.vertical, SwiftlyTokens.Size.tabBadgePadV)
            .background(look.accent, in: Capsule())
            .offset(x: SwiftlyTabTheme.badgeOffsetX, y: SwiftlyTabTheme.badgeOffsetY)
            .accessibilityLabel(label ?? Text(verbatim: count.formatted()))
    }
}

// MARK: - The row in the list

struct SwiftlyTabRow<ID: Hashable>: View {
    let item: SwiftlyTabItem<ID>
    let active: Bool
    let look: SwiftlyTabLook
    var sidebar = false
    let height: CGFloat
    let focusShown: Bool
    /// The list's namespace: the chosen row's fill is one shape that glides from row to row.
    var glide: Namespace.ID? = nil
    let select: () -> Void

    @Environment(\.swiftlyTypeface) private var typeface
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovers = false
    /// **The tapped sidebar row stays marked until its page takes over** (Pruefer iPad 152: the press fill went and the choice
    /// came about 0.3 s later, so for that time nothing was marked).
    @State private var tapped = false

    var body: some View {
        Button(action: { if sidebar { tapped = true }; select() }) {
            HStack(spacing: sidebar ? SwiftlyTokens.Spacing.md : SwiftlyTokens.Spacing.sm + 2) {
                item.glyph
                    .font(typeface.font(SwiftlyTabTheme.glyph(size: sidebar ? SwiftlyTabTheme.sidebarGlyph : SwiftlyTabTheme.listGlyph,
                                                                weight: .regular)))
                    .frame(width: sidebar ? SwiftlyTabTheme.sidebarGlyph : SwiftlyTabTheme.listGlyph)
                    // **The glyph swaps in place.** The list animates the selection (the fill glides), and inside that
                    // animation the outline-to-filled swap took the system's symbol replace (old glyph drops down, new one
                    // rises): the symbols jumped down on every tap. Same rule as the bottom bar: no motion on a tab change.
                    .contentTransition(.identity)
                    .foregroundStyle(sidebar && active ? look.accent : foreground)
                // One weight in both states would keep the width; the design sets the active row semibold, and the row is
                // wide enough that nothing shifts.
                item.title
                    .partText(sidebar ? SwiftlyTabTheme.sidebarName
                                      : active ? SwiftlyTokens.TypeScale.labelActionSmall : SwiftlyTokens.TypeScale.labelChip)
                    .lineLimit(1)
                Spacer(minLength: 0)
                if let shortcut = item.shortcut {
                    Text(verbatim: shortcut)
                        .partText(SwiftlyTokens.TypeScale.labelMeta)
                        .foregroundStyle(look.quiet)
                }
            }
            .padding(.horizontal, sidebar ? SwiftlyTabTheme.sidebarSide : SwiftlyTabTheme.listSide)
            .frame(height: height)
            .foregroundStyle(foreground)
            .background(background, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
            .background {
                if active, let glide {
                    RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous)
                        .fill(selectedFill)
                        .matchedGeometryEffect(id: "tabSelection", in: glide)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyTabRowStyle(fill: look.hoverFill, focusShown: focusShown))
        .pointerHover { hovers = $0 }
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: hovers)
        .onChange(of: active) { _, _ in tapped = false }
        .task(id: tapped) { if tapped { try? await Task.sleep(for: .milliseconds(800)); tapped = false } }
        .accessibilityLabel(item.title)
        .accessibilityIdentifier(item.identifier ?? "")
        .accessibilityAddTraits(active ? [.isButton, .isSelected] : .isButton)
    }

    private var foreground: Color {
        // Sidebar: the chosen row's name is white, only its glyph carries the accent.
        if active || tapped { return sidebar ? look.listHover : look.accent }
        return hovers ? look.listHover : look.listIdle
    }

    /// The accent marks selection, same as in the bottom bar. Hover deliberately gets only the light surface: it says "the
    /// pointer is here", not "chosen".
    private var selectedFill: Color { sidebar ? look.sidebarSelected : look.accent.opacity(SwiftlyTabTheme.selectedFill) }

    private var background: Color {
        if active { return glide == nil ? selectedFill : .clear }
        if tapped { return selectedFill }
        return hovers ? look.hoverFill : .clear
    }
}

/// A row under a press (or under keyboard focus) gets the light surface; nothing moves.
/// `hover`: the row also lights under a pointer (Mac, iPad trackpad). Tab rows draw their own hover and leave it off.
public struct SwiftlyTabRowStyle: ButtonStyle {
    let fill: Color
    let focusShown: Bool
    var hover = false

    public init(fill: Color = SwiftlyTokens.Colors.surfaceHover.color, focusShown: Bool = false, hover: Bool = false) {
        self.fill = fill
        self.focusShown = focusShown
        self.hover = hover
    }

    public func makeBody(configuration: Configuration) -> some View {
        Shell(pressed: configuration.isPressed, fill: fill, focusShown: focusShown, hover: hover) { configuration.label }
    }

    private struct Shell<Content: View>: View {
        let pressed: Bool
        let fill: Color
        let focusShown: Bool
        let hover: Bool
        @ViewBuilder let content: Content
        @Environment(\.isFocused) private var focusedRaw
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        @State private var hovering = false

        var body: some View {
            let lit = pressed || (focusedRaw && focusShown) || (hover && hovering)
            content
                .background(fill.opacity(lit ? 1 : 0),
                            in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                .pointerHover { if hover { hovering = $0 } }
                // Down at once, back with the press spring (asymmetric, like every press in the package).
                .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion), value: pressed)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: hovering)
        }
    }
}

public struct SwiftlyTabHeading: View {
    let text: Text
    let look: SwiftlyTabLook

    public init(text: Text, look: SwiftlyTabLook = .tokens) {
        self.text = text
        self.look = look
    }

    public var body: some View {
        // **Sentence case, not all caps.** Letter-spacing is only needed for capitals, and capitals read worse and are
        // spelled out letter by letter by VoiceOver.
        text
            .partText(SwiftlyTokens.TypeScale.captionStrong)
            .foregroundStyle(look.quiet)
            .padding(.horizontal, SwiftlyTokens.Size.tabRowPadH)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}
