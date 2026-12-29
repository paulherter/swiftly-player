import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

// One menu family. The context menu on a tile, the pop-up that grows out of a button (the player's menu box), the action list
// and the TV panel are written once: a mode says which one, a size says phone, pad, Mac or TV, and the rows know their
// states (rest, hover or cursor, pressed, focused, selected, loading, disabled). A page never draws a menu or a menu row
// itself. The data of a level (`SwiftlyMenuLevelSpec`) is plain and comes from the core; this file only draws it.
//
// Rows: `SwiftlyMenuRows.swift`. Native wrappers (system context menu, pop-up from a label, action list): below.

// MARK: - Modes and sizes

/// Which menu it is.
public enum SwiftlyMenuMode: Sendable, Equatable {
    /// Long press or right click on a tile: the system's context menu (with a preview where the system has one).
    case context
    /// A pop-up from a label (the system's menu), for a short pick list.
    case popup
    /// A list of actions in the system's dialog (for what asks "which one?" or "sure?").
    case actionList
    /// The player's box: levels that slide, grown out of the button that opened it (phone, pad, Mac) or docked (TV).
    case player
}

/// How big. The device's own size by default.
public enum SwiftlyMenuSize: Sendable, Equatable {
    case phone, pad, mac, tv

    public static var platform: SwiftlyMenuSize {
        #if os(tvOS)
        .tv
        #elseif os(macOS)
        .mac
        #elseif canImport(UIKit)
        UIDevice.current.userInterfaceIdiom.padLike ? .pad : .phone
        #else
        .phone
        #endif
    }

    var isTV: Bool { self == .tv }
}

extension EnvironmentValues {
    /// The size the menu rows draw in; `nil` is the device's own.
    @Entry public var swiftlyMenuSize: SwiftlyMenuSize = .platform
    /// The height of one row: compact when the box is short (a phone in landscape), so more rows show.
    @Entry public var swiftlyMenuRowHeight: CGFloat = SwiftlyTokens.Size.menuRow
    /// The most the content of the current level may be tall (box padding already taken off).
    @Entry public var swiftlyMenuMaxHeight: CGFloat = 400
    /// Room the lists leave under their last row inside the box (the player's sheet runs its lists on to the screen's edge).
    @Entry public var swiftlyMenuBottomInset: CGFloat = 0
    /// How far a strip may reach over the box's sides (the player's sheet: its side margin), so a sideways list runs edge to edge.
    @Entry public var swiftlyMenuBleed: CGFloat = 0
    /// The player's full-screen menu draws a pushed level's back arrow and title in its own header: the level leaves its back row out.
    @Entry public var swiftlyMenuBackInHeader: Bool = false
    /// The player's full-screen sheet on a roomy screen (an iPad either way round): the sheet's content sits in the middle of
    /// the glass instead of at its top (as on the phone).
    @Entry public var swiftlySheetCentred: Bool = false
    /// Set (the player's full-screen sheet): a plain level (Zeit anpassen, Aussehen, Geschwindigkeit …) is at most this wide,
    /// left-aligned, like the columns of the sheet; nil (the framed box) fills the box.
    @Entry public var swiftlyMenuLevelWidth: CGFloat? = nil
    /// The height of one segment (a capsule row): 32 in the player's sheet.
    @Entry public var swiftlyMenuSegmentHeight: CGFloat = SwiftlyMenuMetric.capsuleHeight
    /// Which level of the box a row belongs to ("" is the root); the live level registers its keys.
    @Entry public var swiftlyMenuLevelID: String = ""
    @Entry public var swiftlyMenuNavigator: SwiftlyMenuNavigator? = nil
    /// Rows (by id) whose words and glyph stand in the accent: what is on or chosen in a menu that says so by colour.
    @Entry public var swiftlyMenuLit: Set<String> = []
    /// A glyph in front of rows that lead to a level (by id): they have none of their own.
    @Entry public var swiftlyMenuSymbols: [String: String] = [:]
}

// MARK: - Look

/// What follows the app: the accent, the typeface, the icons and the two views only the app can draw. Everything else is a token.
public struct SwiftlyMenuLook: Sendable {
    public var accent: Color
    public var typeface: SwiftlyTypeface?
    /// An icon by name at a size (`nil`: the font's).
    public var icon: @MainActor @Sendable (String, CGFloat?) -> Image
    /// "noch 14 Min." for a sleep deadline (the app owns the clock).
    public var sleepRemaining: @MainActor @Sendable (Int64) -> AnyView
    /// Puts focus on the first row of a level; it falls into the pass the panel is inserted in unless it is set again a tick
    /// later, so the app passes its helper (`LayersFocus.put`). Default: at once.
    public var putFocus: @MainActor @Sendable (@MainActor @escaping () -> Void) async -> Void
    /// The words of the TV's switch row and of the device row while it connects.
    public var on: String
    public var off: String
    public var connecting: String
    public var backLabel: String
    public var searchLabel: String

    public init(accent: Color = SwiftlyTokens.Colors.accentSelection.color, typeface: SwiftlyTypeface? = nil,
                icon: @escaping @MainActor @Sendable (String, CGFloat?) -> Image = { name, _ in Image(systemName: name) },
                sleepRemaining: @escaping @MainActor @Sendable (Int64) -> AnyView = { _ in AnyView(EmptyView()) },
                putFocus: @escaping @MainActor @Sendable (@MainActor @escaping () -> Void) async -> Void = { $0() },
                on: String = "An", off: String = "Aus", connecting: String = "Verbinde …", backLabel: String = "Zurück",
                searchLabel: String = "Untertitel suchen …") {
        self.accent = accent
        self.typeface = typeface
        self.icon = icon
        self.sleepRemaining = sleepRemaining
        self.putFocus = putFocus
        self.on = on
        self.off = off
        self.connecting = connecting
        self.backLabel = backLabel
        self.searchLabel = searchLabel
    }
}

extension EnvironmentValues {
    @Entry public var swiftlyMenuLook: SwiftlyMenuLook = SwiftlyMenuLook()
}

// MARK: - Metrics

/// Every number of the menu, by size. Tokens where the design has one; the rest named here, once.
public enum SwiftlyMenuMetric {
    public static var row: CGFloat { SwiftlyTokens.Size.menuRow }
    public static var width: CGFloat { SwiftlyTokens.Size.menuWidth }
    /// The width of the box by size.
    public static func width(for size: SwiftlyMenuSize) -> CGFloat { size == .tv ? TV.width : SwiftlyTokens.Size.menuWidth }
    public static var radius: CGFloat { SwiftlyCorner.menu }
    /// Concentric with the box: the box's corner less the inset the rows sit in, so a pressed row follows the box's curve
    /// (16 inside 24 - 8).
    public static var rowRadius: CGFloat { SwiftlyCorner.menu - boxPad }
    public static var pad: CGFloat { SwiftlyTokens.Spacing.md }
    /// Free space from the screen edge.
    public static var margin: CGFloat { SwiftlyTokens.Spacing.md }
    /// The episode box is wider (a still beside each title).
    public static let folgenWidth: CGFloat = 372
    public static let folgenHeight: CGFloat = 309
    public static let compactRow: CGFloat = 36
    /// A box shorter than this uses compact rows; a safe height shorter than `shortScreen` lets the box use all of it.
    public static let compactBelow: CGFloat = 250
    public static let shortScreen: CGFloat = 480
    #if os(tvOS)
    public static let boxPad: CGFloat = 6
    #else
    public static let boxPad: CGFloat = 8
    #endif
    /// The two step buttons at the foot of a level.
    #if os(tvOS)
    public static var stepRadius: CGFloat { rowRadius + 2 }
    #else
    public static var stepRadius: CGFloat { rowRadius }
    #endif
    /// Gap between the button and the box.
    public static let gap: CGFloat = 6
    /// A level slides this far when it comes or goes.
    public static let slide: CGFloat = 12
    /// The share of the safe height a box may take.
    public static let heightShare: CGFloat = 0.72
    public static let capsuleHeight: CGFloat = 34
    public static let footerHeight: CGFloat = 40
    public static let enterOffset: CGFloat = 6

    /// The TV panel: ten feet, a remote.
    public enum TV {
        public static let width: CGFloat = 600
        public static let wide: CGFloat = 640
        public static let row: CGFloat = 72
        public static let pad: CGFloat = 24
        public static let padHalf: CGFloat = pad / 2
        public static let boxPad: CGFloat = 12
        public static let radius: CGFloat = 28
        public static let rowRadius: CGFloat = 16
        public static let label: CGFloat = 30
        public static let detail: CGFloat = 24
        public static let glyph: CGFloat = 28
        public static let pill: CGFloat = 64
        public static let top: CGFloat = 60
        public static let side: CGFloat = 80
        static let listMax: CGFloat = 760
        static let listMaxWithBottom: CGFloat = 560
        public static let section: CGFloat = 56
        static let checkSlot: CGFloat = 36
        static let focusRow: CGFloat = SwiftlyPartsTheme.tvButtonFocusScale
        static let focusPill: CGFloat = SwiftlyPartsTheme.tvButtonFocusScale
        static let enter: CGFloat = 0.96
        static let raisedBlur: CGFloat = 28
        static let raisedDrop: CGFloat = 12
        static let liftBlur: CGFloat = 6
        // Type of the panel (the phone's, ten feet away): the label, the detail beside it, the big readout.
        public static let labelToken = TypeToken(size: 30, weight: .semibold, tracking: 0, lineHeight: 36)
        public static let valueToken = TypeToken(size: 30, weight: .regular, tracking: 0, lineHeight: 36)
        public static let detailToken = TypeToken(size: 24, weight: .regular, tracking: 0, lineHeight: 30)
        public static let detailStrongToken = TypeToken(size: 24, weight: .semibold, tracking: 0, lineHeight: 30)
        public static let glyphToken = TypeToken(size: 28, weight: .semibold, tracking: 0, lineHeight: 32)
        public static let readoutToken = TypeToken(size: 56, weight: .bold, tracking: 0, lineHeight: 64)
    }
}

extension SwiftlyTokens.Colors {
    /// Dark ink on a light fill (the focused TV row, a chosen capsule).
    static var onLight: ColorToken { surfaceBase }
}

// MARK: - Data

public struct SwiftlyMenuCapsule: Identifiable, Equatable, Sendable {
    public let id: String
    public let label: String
    public init(id: String, label: String) { self.id = id; self.label = label }
}

public enum SwiftlyMenuRowSpec: Identifiable {
    case value(id: String, label: String, value: String?, enabled: Bool = true, loading: Bool = false)
    case check(id: String, label: String, detail: String? = nil, selected: Bool, loading: Bool = false, enabled: Bool = true)
    case toggle(id: String, label: String, isOn: Bool)
    case capsules(id: String, caption: String, items: [SwiftlyMenuCapsule], selected: String?, compact: Bool = false)
    case device(id: String, name: String, kind: String, loading: Bool = false, enabled: Bool = true, symbol: String = "tv")
    case person(name: String, status: String)
    case action(id: String, label: String, symbol: String?, destructive: Bool = false)
    case section(String)
    case hint(String)
    /// "noch 14 Min." from the core's sleep deadline; display-only.
    case sleepRemaining(deadlineMs: Int64)
    case divider

    public var id: String {
        switch self {
        case let .value(id, _, _, _, _), let .check(id, _, _, _, _, _), let .toggle(id, _, _),
             let .capsules(id, _, _, _, _), let .device(id, _, _, _, _, _), let .action(id, _, _, _): id
        case let .section(text): "section:" + text
        case let .person(name, _): "person:" + name
        case let .hint(text): "hint:" + text
        case .sleepRemaining: "sleepRemaining"
        case .divider: "divider"
        }
    }
}

public struct SwiftlyMenuSegmentsSpec {
    public let items: [SwiftlyMenuCapsule]
    public let selected: String
    /// A magnifier next to the segments.
    public var search: Bool
    public init(items: [SwiftlyMenuCapsule], selected: String, search: Bool = false) {
        self.items = items; self.selected = selected; self.search = search
    }
}

/// "Earlier / later": the readout and two buttons. The step sizes come from the core.
public struct SwiftlyMenuStepSpec {
    public let value: String
    public let caption: String
    public let earlierLabel: String
    public let laterLabel: String
    public let earlierMs: Int
    public let laterMs: Int
    public let resetLabel: String
    public let canReset: Bool
    public var earlierEnabled: Bool
    public var laterEnabled: Bool
    public init(value: String, caption: String, earlierLabel: String, laterLabel: String, earlierMs: Int, laterMs: Int,
                resetLabel: String, canReset: Bool, earlierEnabled: Bool = true, laterEnabled: Bool = true) {
        self.value = value; self.caption = caption; self.earlierLabel = earlierLabel; self.laterLabel = laterLabel
        self.earlierMs = earlierMs; self.laterMs = laterMs; self.resetLabel = resetLabel; self.canReset = canReset
        self.earlierEnabled = earlierEnabled; self.laterEnabled = laterEnabled
    }
}

public struct SwiftlyMenuFooterButton {
    public let id: String
    public let label: String
    public let symbol: String
    public var quiet: Bool
    public init(id: String, label: String, symbol: String, quiet: Bool = false) {
        self.id = id; self.label = label; self.symbol = symbol; self.quiet = quiet
    }
}

/// One column of the player sheet's level (Ton | Untertitel): a small caption over a list that scrolls on its own, and rows
/// that stay put under the list (Zeit anpassen, Aussehen), so the list has a visible start and end.
public struct SwiftlySheetColumn: Identifiable {
    public let id: String
    public let title: String
    public var rows: [SwiftlyMenuRowSpec]
    public var fixedRows: [SwiftlyMenuRowSpec]
    public init(id: String, title: String, rows: [SwiftlyMenuRowSpec], fixedRows: [SwiftlyMenuRowSpec] = []) {
        self.id = id; self.title = title; self.rows = rows; self.fixedRows = fixedRows
    }
}

/// One group of the sheet's settings level: a caption over one segment (every single choice is a segment) and an optional hint.
public struct SwiftlySheetGroup: Identifiable {
    public let id: String
    public let title: String
    public let items: [SwiftlyMenuCapsule]
    public let selected: String?
    public var hint: String?
    public init(id: String, title: String, items: [SwiftlyMenuCapsule], selected: String?, hint: String? = nil) {
        self.id = id; self.title = title; self.items = items; self.selected = selected; self.hint = hint
    }
}

/// How the player sheet lays a level out: all columns side by side, or the segment groups in two columns with proper buttons
/// (glass pills, e.g. Gemeinsam schauen) and rows beneath.
public enum SwiftlySheetLayout {
    case columns([SwiftlySheetColumn])
    case groups([SwiftlySheetGroup], rows: [SwiftlyMenuRowSpec], buttons: [SwiftlyMenuFooterButton])
}

public struct SwiftlyMenuLevelSpec {
    public let id: String
    /// Set: the player sheet draws the level in this layout instead of one list.
    public var layout: SwiftlySheetLayout?
    /// Set: the level opens with a back row of this title.
    public var backTitle: String?
    public var segments: SwiftlyMenuSegmentsSpec?
    /// Rows that scroll (when they do not fit).
    public var rows: [SwiftlyMenuRowSpec]
    public var step: SwiftlyMenuStepSpec?
    /// Rows that stay put below the list.
    public var fixedRows: [SwiftlyMenuRowSpec]
    public var footer: [SwiftlyMenuFooterButton]
    /// The row the list opens at and the arrow keys begin on (a long list with the running entry far down); nil: the top.
    public var startsAt: String?
    public init(id: String, backTitle: String? = nil, segments: SwiftlyMenuSegmentsSpec? = nil, rows: [SwiftlyMenuRowSpec] = [],
                step: SwiftlyMenuStepSpec? = nil, fixedRows: [SwiftlyMenuRowSpec] = [], footer: [SwiftlyMenuFooterButton] = [],
                startsAt: String? = nil) {
        self.id = id; self.backTitle = backTitle; self.segments = segments; self.rows = rows; self.step = step
        self.fixedRows = fixedRows; self.footer = footer; self.startsAt = startsAt
    }
}

public enum SwiftlyMenuAction {
    case back
    case select(String)
    case toggle(String, Bool)
    case capsule(String, String)
    case segment(String)
    case search
    case step(ms: Int)
    case reset
    case footer(String)
}

// MARK: - Navigation between levels

/// Which level shows. The root has no id; a pushed level is a string the host knows.
@Observable @MainActor
public final class SwiftlyMenuNavigator {
    public private(set) var path: [String] = []
    /// A popped level stays mounted until its slide is over.
    public private(set) var leaving: String?

    public init() {}

    public var current: String? { path.last }

    // Keyboard and pointer (Mac, iPad with a keyboard): the row the cursor is on, among the rows the live level registered.
    /// The id of the highlighted row; the pointer sets it too, so hover and arrow keys share one highlight.
    public var cursor: String?
    /// The row the last arrow key went to; the list follows it. The pointer never scrolls the list.
    public private(set) var keyed: String?
    @ObservationIgnored private var start: String?
    @ObservationIgnored public private(set) var keys: [String] = []
    @ObservationIgnored private var drill: Set<String> = []
    @ObservationIgnored private var activate: (String) -> Void = { _ in }
    @ObservationIgnored private var goBack: (() -> Void)?

    /// The live level says which rows can be reached by key and what activating one does.
    public func register(keys: [String], drill: Set<String>, back: (() -> Void)?, start: String? = nil, activate: @escaping (String) -> Void) {
        if self.keys != keys, let c = cursor, !keys.contains(c) { cursor = nil }
        self.keys = keys; self.drill = drill; self.goBack = back; self.activate = activate
        self.start = start.flatMap { keys.contains($0) ? $0 : nil }
    }

    public enum Key { case up, down, left, right, enter }

    /// One key press. Returns false when the menu has nothing to do with it.
    @discardableResult
    public func press(_ key: Key) -> Bool {
        switch key {
        case .down, .up:
            guard !keys.isEmpty else { return false }
            if cursor == nil, let start { cursor = start; keyed = start; return true }
            let at = cursor.flatMap(keys.firstIndex(of:))
            let next = key == .down ? (at.map { min($0 + 1, keys.count - 1) } ?? 0)
                                    : (at.map { max($0 - 1, 0) } ?? keys.count - 1)
            cursor = keys[next]
            keyed = keys[next]
        case .enter:
            guard let c = cursor else { return false }
            activate(c)
        case .right:
            guard let c = cursor, drill.contains(c) else { return false }
            activate(c)
        case .left:
            guard let goBack else { return false }
            goBack()
        }
        return true
    }

    public func push(_ id: String) {
        guard path.last != id else { return }
        leaving = nil
        cursor = nil
        withAnimation(SwiftlyMenuMotion.level) { path.append(id) }
    }

    public func pop() {
        guard let gone = path.last else { return }
        cursor = nil
        leaving = gone
        withAnimation(SwiftlyMenuMotion.level) { path.removeLast() }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            if self?.leaving == gone { self?.leaving = nil }
        }
    }

    public func reset() { path = []; leaving = nil; cursor = nil; keyed = nil }
}

/// The menu's motions, all from the package's springs; Reduce Motion turns each into a short fade.
public enum SwiftlyMenuMotion {
    static var reduce: Bool {
        #if canImport(UIKit)
        UIAccessibility.isReduceMotionEnabled
        #elseif canImport(AppKit)
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        #else
        false
        #endif
    }
    /// The box appears and a level changes height.
    public static var open: Animation { SwiftlyMotion.resolve(SwiftlyMotion.menu, reduceMotion: reduce) }
    /// The box closes back into the button: faster than it opened.
    public static var close: Animation { SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduce) }
    /// One menu turns into the next (from the other button): the box moves and resizes, the content cross-fades.
    public static var `switch`: Animation { open }
    /// A level slides.
    public static var level: Animation { SwiftlyMotion.resolve(SwiftlyMotion.leap, reduceMotion: reduce) }
    /// Focus on TV and checks in rows.
    public static var select: Animation { SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduce) }
}

// MARK: - Sizing of the anchored box

public enum SwiftlyMenuSizing {
    /// **One rule for every device size.** Free height = safe-area height below the button; the box takes at most
    /// 72 % of the safe height and never less than three rows plus what is fixed.
    public static func maxBoxHeight(safeHeight: CGFloat, anchorBottom: CGFloat, safeTop: CGFloat) -> CGFloat {
        let below = safeHeight - (anchorBottom - safeTop) - SwiftlyMenuMetric.gap - SwiftlyMenuMetric.margin
        // A short screen (a phone in landscape) gives the box all the room below the button.
        let cap = safeHeight < SwiftlyMenuMetric.shortScreen ? below : min(below, safeHeight * SwiftlyMenuMetric.heightShare)
        return max(SwiftlyMenuMetric.row * 3 + 2 * SwiftlyMenuMetric.boxPad, cap)
    }

    /// Compact rows when the box is short.
    public static func rowHeight(maxHeight: CGFloat) -> CGFloat {
        maxHeight < SwiftlyMenuMetric.compactBelow ? SwiftlyMenuMetric.compactRow : SwiftlyMenuMetric.row
    }

    public static func boxWidth(safeWidth: CGFloat, preferred: CGFloat) -> CGFloat {
        min(preferred, safeWidth - 2 * SwiftlyMenuMetric.margin)
    }
}

// MARK: - The level layout (fixed top, scrolling list, fixed bottom)

enum SwiftlyMenuSlot { case top, list, bottom }
private struct MenuSlotKey: LayoutValueKey { static let defaultValue: SwiftlyMenuSlot = .list }

/// Top and bottom keep their natural height; the list gets what is left up to `maxHeight`, else its own height.
private struct MenuLevelLayout: Layout {
    var maxHeight: CGFloat

    private func parts(_ subviews: Subviews, _ width: CGFloat) -> (top: CGFloat, list: CGFloat, bottom: CGFloat) {
        let size = ProposedViewSize(width: width, height: nil)
        var top: CGFloat = 0, list: CGFloat = 0, bottom: CGFloat = 0
        for view in subviews {
            let h = view.sizeThatFits(size).height
            switch view[MenuSlotKey.self] {
            case .top: top += h
            case .list: list += h
            case .bottom: bottom += h
            }
        }
        return (top, min(list, max(0, maxHeight - top - bottom)), bottom)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? SwiftlyMenuMetric.width
        let p = parts(subviews, width)
        return CGSize(width: width, height: p.top + p.list + p.bottom)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let p = parts(subviews, bounds.width)
        var y = bounds.minY
        for slot in [SwiftlyMenuSlot.top, .list, .bottom] {
            for view in subviews where view[MenuSlotKey.self] == slot {
                let h = slot == .list ? p.list : view.sizeThatFits(ProposedViewSize(width: bounds.width, height: nil)).height
                view.place(at: CGPoint(x: bounds.minX, y: y), anchor: .topLeading,
                           proposal: ProposedViewSize(width: bounds.width, height: h))
                y += h
            }
        }
    }
}

/// One level: `top` and `bottom` stay put, `list` scrolls when it does not fit.
struct SwiftlyMenuLevel<Top: View, List: View, Bottom: View>: View {
    @Environment(\.swiftlyMenuMaxHeight) private var maxHeight
    @Environment(\.swiftlyMenuBottomInset) private var bottomInset
    @Environment(\.swiftlyMenuNavigator) private var navigator
    let startsAt: String?
    let top: Top
    let list: List
    let bottom: Bottom

    init(startsAt: String? = nil, @ViewBuilder top: () -> Top, @ViewBuilder list: () -> List, @ViewBuilder bottom: () -> Bottom) {
        self.startsAt = startsAt
        self.top = top(); self.list = list(); self.bottom = bottom()
    }

    var body: some View {
        MenuLevelLayout(maxHeight: maxHeight) {
            VStack(spacing: 0) { top }.layoutValue(key: MenuSlotKey.self, value: .top)
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(spacing: 0) { list; Color.clear.frame(height: .zero).id("menu-end") }
                }
                .onAppear { if let startsAt { proxy.scrollTo(startsAt, anchor: .center) } }
                .onChange(of: navigator?.keyed) { _, row in if let row { proxy.scrollTo(row) } }
                // The rows run out where the list goes on, as in the sheets (F-68); a list that fits keeps clean ends.
                .swiftlySheetListFade()
                #if DEBUG
                // The debug command "scroll" of the player scrolls the open list to its end.
                .onReceive(NotificationCenter.default.publisher(for: Notification.Name("swiftly.debug.menuScrollEnd"))) { _ in
                    withAnimation(SwiftlyMotion.standard) { proxy.scrollTo("menu-end", anchor: .bottom) }
                }
                #endif
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.automatic)
            .contentMargins(.bottom, bottomInset, for: .scrollContent)
            .layoutValue(key: MenuSlotKey.self, value: .list)
            VStack(spacing: 0) { bottom }.layoutValue(key: MenuSlotKey.self, value: .bottom)
        }
    }
}

// MARK: - The box

private struct MenuSlideFade: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let x: CGFloat
    let opacity: Double
    func body(content: Content) -> some View {
        content.offset(x: reduceMotion ? 0 : x).swiftlyFadeAsOne(opacity)
    }
}

/// The box's own inset and glass; the player's sheet brings its own.
private struct MenuFrame: ViewModifier {
    let framed: Bool
    func body(content: Content) -> some View {
        if framed {
            content
                .padding(SwiftlyMenuMetric.boxPad)
                // The app's one glass (~23:20: menus get the same dark blur as the player's buttons).
                .swiftlyGlass(.menue, in: RoundedRectangle(cornerRadius: SwiftlyMenuMetric.radius, style: .continuous))
        } else {
            content
        }
    }
}

/// The box: a solid surface with the levels inside. `root` is the first level; `pushed(id)` makes a pushed one.
public struct SwiftlyMenuBox<Root: View, Pushed: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyMenuLook) private var look
    @Environment(\.swiftlyMenuBleed) private var bleed
    let navigator: SwiftlyMenuNavigator
    let width: CGFloat
    let maxHeight: CGFloat
    /// A new key swaps the root content with a cross-fade (another menu from another button).
    let contentKey: String
    /// `false` inside the player's sheet: no glass and no inset of its own (the sheet has both), a fixed row height of 44.
    let framed: Bool
    let root: Root
    let pushed: (String) -> Pushed

    @State private var heights: [String: CGFloat] = [:]

    public init(navigator: SwiftlyMenuNavigator, width: CGFloat, maxHeight: CGFloat, contentKey: String = "", framed: Bool = true,
                @ViewBuilder root: () -> Root, @ViewBuilder pushed: @escaping (String) -> Pushed) {
        self.navigator = navigator; self.width = width; self.maxHeight = maxHeight; self.contentKey = contentKey
        self.framed = framed
        self.root = root(); self.pushed = pushed
    }

    private var pad: CGFloat { framed ? SwiftlyMenuMetric.boxPad : 0 }

    private var shown: [String] { [""] + navigator.path + (navigator.leaving.map { [$0] } ?? []) }
    private var depth: Int { navigator.path.count }

    private func place(_ id: String) -> (x: CGFloat, o: Double, live: Bool) {
        let level = id.isEmpty ? 0 : (navigator.path.firstIndex(of: id).map { $0 + 1 } ?? depth + 1)
        if level == depth { return (0, 1, true) }
        return (level < depth ? -SwiftlyMenuMetric.slide : SwiftlyMenuMetric.slide, 0, false)
    }

    public var body: some View {
        let inner = width - 2 * pad
        ZStack(alignment: .topLeading) {
            ForEach(shown, id: \.self) { id in
                let p = place(id)
                Group { id.isEmpty ? AnyView(root.id(contentKey).transition(.swiftlyFadeAsOne)) : AnyView(pushed(id)) }
                    .environment(\.swiftlyMenuLevelID, id)
                    .frame(width: inner)
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { heights[id] = $0 }
                    .offset(x: reduceMotion ? 0 : p.x)
                    .swiftlyFadeAsOne(p.o)
                    .allowsHitTesting(p.live)
                    .accessibilityHidden(!p.live)
                    .transition(.modifier(active: MenuSlideFade(x: SwiftlyMenuMetric.slide, opacity: 0),
                                          identity: MenuSlideFade(x: 0, opacity: 1)))
            }
        }
        .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
        .environment(\.swiftlyMenuNavigator, navigator)
        .environment(\.swiftlyMenuMaxHeight, max(0, maxHeight - 2 * pad))
        .environment(\.swiftlyMenuRowHeight, framed ? SwiftlyMenuSizing.rowHeight(maxHeight: maxHeight) : SwiftlyTokens.Size.menuRow)
        .environment(\.swiftlyMenuSegmentHeight, framed ? SwiftlyMenuMetric.capsuleHeight : SwiftlyPending.playerSegmentHeight)
        .environment(\.swiftlyMenuLevelWidth, framed ? nil : SwiftlyPending.playerMenuColumnWidth)
        .environment(\.swiftlyTypeface, look.typeface ?? .onest)
        .frame(width: inner, height: heights[navigator.current ?? ""], alignment: .topLeading)
        .modifier(MenuSideClip(bleed: bleed))
        .animation(animatesHeight ? SwiftlyMenuMotion.open : nil, value: heights[navigator.current ?? ""])
        .modifier(MenuFrame(framed: framed))
        .accessibilityElement(children: .contain)
    }

    /// The box grows and shrinks with its level. Not in Apple TV's full-screen sheet: there the levels only cross-fade, a
    /// growing clip read as a mask sliding down over the page coming back.
    private var animatesHeight: Bool {
        #if os(tvOS)
        framed
        #else
        true
        #endif
    }
}

// MARK: - Anchoring to the button

/// Appear from the button: scale from the token's, opacity, a small rise; the anchor is the button's centre on the box's top edge.
private struct MenuAppear: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let shown: Bool
    let anchor: UnitPoint
    func body(content: Content) -> some View {
        if reduceMotion {
            content.swiftlyFade(shown)
        } else {
            content
                .scaleEffect(shown ? 1 : (SwiftlyTokens.Motion.menu.scale ?? 1), anchor: anchor)
                .offset(y: shown ? 0 : -SwiftlyMenuMetric.enterOffset)
                .swiftlyFade(shown)
        }
    }
}

/// The whole area minus some holes (even-odd), as a hit shape: taps in a hole go to what lies beneath.
private struct HolesShape: Shape {
    let holes: [CGRect]
    func path(in rect: CGRect) -> Path {
        var path = Path(rect)
        for hole in holes { path.addRect(hole) }
        return path
    }
}

/// **Mode `.player`, sizes phone, pad, Mac.** Fills the screen it is laid over; draws the box under `anchor` (a frame in
/// global coordinates) and closes on a tap beside it.
public struct SwiftlyMenuPresenter<Root: View, Pushed: View>: View {
    let isOpen: Bool
    let anchor: CGRect
    let navigator: SwiftlyMenuNavigator
    let close: () -> Void
    /// Frames (global) the closing tap passes through to, e.g. the other buttons of the bar: a tap on one of them goes to
    /// that button (which swaps the menu) instead of only closing this one.
    var passThrough: [CGRect]
    /// Changes when the box's content is swapped for another menu: the old and the new content cross-fade while the box moves.
    var contentKey: String
    /// The box's width; it animates when one menu turns into another of another width.
    var preferredWidth: CGFloat
    let root: Root
    let pushed: (String) -> Pushed

    /// The box appears one frame AFTER it is mounted, so opening animates like closing does.
    @State private var shown = false

    public init(isOpen: Bool, anchor: CGRect, navigator: SwiftlyMenuNavigator, close: @escaping () -> Void,
                passThrough: [CGRect] = [], contentKey: String = "", preferredWidth: CGFloat = SwiftlyMenuMetric.width,
                @ViewBuilder root: () -> Root, @ViewBuilder pushed: @escaping (String) -> Pushed) {
        self.isOpen = isOpen; self.anchor = anchor; self.navigator = navigator; self.close = close
        self.passThrough = passThrough; self.contentKey = contentKey; self.preferredWidth = preferredWidth
        self.root = root(); self.pushed = pushed
    }

    public var body: some View {
        GeometryReader { proxy in
            let origin = proxy.frame(in: .global).origin
            let safe = proxy.safeAreaInsets
            let size = proxy.size
            let width = SwiftlyMenuSizing.boxWidth(safeWidth: size.width - safe.leading - safe.trailing, preferred: preferredWidth)
            let local = anchor.offsetBy(dx: -origin.x, dy: -origin.y)
            let maxH = SwiftlyMenuSizing.maxBoxHeight(safeHeight: size.height - safe.top - safe.bottom,
                                                      anchorBottom: local.maxY, safeTop: safe.top)
            // Right edge on the button's right edge, kept inside the safe area.
            let left = min(max(local.maxX - width, safe.leading + SwiftlyMenuMetric.margin),
                           size.width - safe.trailing - SwiftlyMenuMetric.margin - width)
            let unit = UnitPoint(x: min(max((local.midX - left) / width, 0), 1), y: 0)
            ZStack(alignment: .topLeading) {
                Color.clear
                    .contentShape(HolesShape(holes: passThrough.map { $0.offsetBy(dx: -origin.x, dy: -origin.y) }), eoFill: true)
                    .onTapGesture(perform: close)
                    .accessibilityHidden(true)
                SwiftlyMenuBox(navigator: navigator, width: width, maxHeight: maxH, contentKey: contentKey, root: { root }, pushed: pushed)
                    .modifier(MenuAppear(shown: shown, anchor: unit))
                    .offset(x: left, y: local.maxY + SwiftlyMenuMetric.gap)
                    .animation(SwiftlyMenuMotion.open, value: left)
                    .animation(SwiftlyMenuMotion.open, value: local.maxY)
                    .animation(SwiftlyMenuMotion.open, value: width)
                    .allowsHitTesting(isOpen)
                    .accessibilityAction(.escape, close)
            }
            .animation(shown ? SwiftlyMenuMotion.open : SwiftlyMenuMotion.close, value: shown)
        }
        .allowsHitTesting(isOpen)
        .onAppear { shown = isOpen }
        .onChange(of: isOpen) { _, now in shown = now }
    }
}

// MARK: - The native modes

/// One entry of a native menu: a label with an icon, an optional role and key. It is a `Button`, so it works in a context
/// menu, a pop-up and an action list alike.
public struct SwiftlyMenuEntry: View {
    @Environment(\.swiftlyMenuLook) private var look
    private let title: Text
    private let symbol: String?
    private let destructive: Bool
    private let action: () -> Void

    public init(_ title: Text, symbol: String? = nil, destructive: Bool = false, action: @escaping () -> Void) {
        self.title = title; self.symbol = symbol; self.destructive = destructive; self.action = action
    }

    public var body: some View {
        Button(role: destructive ? .destructive : nil, action: action) {
            if let symbol { Label { title } icon: { look.icon(symbol, nil) } } else { title }
        }
    }
}

extension View {
    /// **Mode `.context`**: the family's own box on a tile (long press on iPhone and iPad; the system's menu on Mac and TV), with the tile's picture
    /// or a given preview. The entries are `SwiftlyMenuEntry` or any `Button`, `Divider`, `Menu`.
    @ViewBuilder
    public func swiftlyContextMenu<Entries: View>(shape: SwiftlyPressMenuShape = .tile,
                                                  @ViewBuilder entries: @escaping () -> Entries) -> some View {
        #if os(iOS)
        modifier(SwiftlyPressMenu<Entries, EmptyView>(entries: entries, preview: nil, shape: shape))
        #else
        contextMenu { entries() }
        #endif
    }

    #if !os(tvOS) && !os(macOS)
    @ViewBuilder
    public func swiftlyContextMenu<Entries: View, Preview: View>(@ViewBuilder entries: @escaping () -> Entries,
                                                                  @ViewBuilder preview: @escaping () -> Preview) -> some View {
        #if os(iOS)
        modifier(SwiftlyPressMenu(entries: entries, preview: preview, shape: .tile))
        #else
        contextMenu(menuItems: { entries() }, preview: { preview() })
        #endif
    }
    #endif

    #if os(tvOS)
    /// **Where every system dialog of the TV app hangs** (`alert`, `confirmationDialog`). A dialog writes its buttons in the
    /// tint it finds where it is attached: under the app's `.tint(accent)` that was light blue on the white focus surface.
    /// Without a tint the system's own colours apply: light at rest, dark on the focused row, red for a destructive one.
    /// The dialog hangs on an empty view behind the page, so the page itself keeps its accent.
    public func swiftlyDialogHost<Dialog: View>(@ViewBuilder _ dialog: (Color) -> Dialog) -> some View {
        // `as Color?`: the bare `nil` picks the older overload, which writes another environment value than `.tint(accent)`.
        background { dialog(Color.clear).tint(nil as Color?) }
    }
    #endif

    /// **Mode `.actionList`**: the system's dialog with a list of actions (a choice, or "sure?"), cancel included.
    @ViewBuilder
    public func swiftlyActionList<Actions: View, Message: View>(_ title: Text, isPresented: Binding<Bool>, showsTitle: Bool = true,
                                                                @ViewBuilder actions: () -> Actions,
                                                                @ViewBuilder message: () -> Message) -> some View {
        #if os(iOS)
        modifier(SwiftlyHostedActionList(isPresented: isPresented, title: title, showsTitle: showsTitle,
                                         message: AnyView(message()), entries: actions()))
        #elseif os(tvOS)
        swiftlyDialogHost {
            $0.confirmationDialog(title, isPresented: isPresented, titleVisibility: showsTitle ? .visible : .hidden,
                                  actions: actions, message: message)
        }
        #else
        confirmationDialog(title, isPresented: isPresented, titleVisibility: showsTitle ? .visible : .hidden,
                           actions: actions, message: message)
        #endif
    }

    @ViewBuilder
    public func swiftlyActionList<Actions: View>(_ title: Text, isPresented: Binding<Bool>, showsTitle: Bool = true,
                                                 @ViewBuilder actions: () -> Actions) -> some View {
        #if os(iOS)
        modifier(SwiftlyHostedActionList(isPresented: isPresented, title: title, showsTitle: showsTitle,
                                         message: nil, entries: actions()))
        #elseif os(tvOS)
        swiftlyDialogHost {
            $0.confirmationDialog(title, isPresented: isPresented, titleVisibility: showsTitle ? .visible : .hidden, actions: actions)
        }
        #else
        confirmationDialog(title, isPresented: isPresented, titleVisibility: showsTitle ? .visible : .hidden, actions: actions)
        #endif
    }
}

/// **Mode `.popup`**: a short pick list that opens from its label; the system draws it, the label is the caller's.
public struct SwiftlyPopupMenu<Label: View, Entries: View>: View {
    private let label: Label
    private let entries: Entries
    private let primaryAction: (() -> Void)?
    private let usesSystem: Bool

    /// `primaryAction`: a plain tap runs it, a long press opens the list (the Play button with several versions).
    /// `system`: the plain SwiftUI `Menu` drawn by iOS itself (Liquid Glass on iOS 26+) instead of the hosted flat-glass popup;
    /// for the one place that must show Apple's own menu (the player's AirPlay button).
    public init(system: Bool = false, @ViewBuilder entries: () -> Entries, @ViewBuilder label: () -> Label,
                primaryAction: (() -> Void)? = nil) {
        self.label = label(); self.entries = entries(); self.primaryAction = primaryAction; self.usesSystem = system
    }

    public var body: some View {
        #if os(iOS)
        if usesSystem { systemMenu } else { SwiftlyHostedPopup(label: label, entries: entries, primary: primaryAction) }
        #else
        systemMenu
        #endif
    }

    @ViewBuilder private var systemMenu: some View {
        if let primaryAction {
            Menu(content: { entries }, label: { label }, primaryAction: primaryAction)
        } else {
            Menu { entries } label: { label }
        }
    }
}

/// Clips the box to its bounds; with a bleed the sides reach further (top and bottom stay), so a strip can run to the screen's edge.
private struct MenuSideClip: ViewModifier {
    let bleed: CGFloat
    func body(content: Content) -> some View {
        if bleed > 0 { content.mask { Rectangle().padding(.horizontal, -bleed) } } else { content.clipped() }
    }
}
