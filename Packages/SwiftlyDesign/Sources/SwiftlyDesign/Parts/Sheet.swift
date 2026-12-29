import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

// One sheet family. "We change all pop-ups like so" means one edit here: the card from below with Apple's physics (rubber
// band, momentum into the spring, a flick closes), the scrim, the handle, the heading, the rows, the hairline and the
// cancel row are written once. A mode says what the sheet holds (a choice, a list of actions, or free content); the device
// only changes the carrier: touch draws the card from below, the Mac a window sheet, the TV a panel in the middle.
// A page never draws a sheet or a sheet row itself. The rows are `SwiftlyRow`, the same as in the settings.

// MARK: - Mode and look

/// What the sheet is for.
public enum SwiftlySheetMode: Sendable, Equatable {
    /// "Which one?": a title, entries with the chosen one checked, cancel.
    case selection
    /// "What now?": a title, a list of actions (a warning colour for what cannot be taken back), cancel.
    case action
    /// Anything else (a detail, a form, a flow): the card and its physics; the content brings its own heading and rows,
    /// built from `SwiftlySheetTitle`, `SwiftlySheetLine` and `SwiftlySheetCancel`.
    case detail
}

/// What follows the app: the typeface, the icons, the warning colour and the words of the fixed labels. The rest is tokens.
public struct SwiftlySheetLook: Sendable {
    public var typeface: SwiftlyTypeface?
    public var accent: Color
    /// The colour of a destructive action; a closure because it follows the user's look while the app runs.
    public var warning: @MainActor @Sendable () -> Color
    /// An icon by name at a size (`nil`: the font's).
    public var icon: @MainActor @Sendable (String, CGFloat?) -> Image
    /// The word of the cancel row.
    public var cancel: String

    public init(typeface: SwiftlyTypeface? = nil,
                accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                warning: @escaping @MainActor @Sendable () -> Color = { SwiftlyTokens.Colors.stateWarning.color },
                icon: @escaping @MainActor @Sendable (String, CGFloat?) -> Image = { name, _ in Image(systemName: name) },
                cancel: String = "Abbrechen") {
        self.typeface = typeface
        self.accent = accent
        self.warning = warning
        self.icon = icon
        self.cancel = cancel
    }

    @MainActor var rowLook: SwiftlyRowLook {
        SwiftlyRowLook(accent: accent, line: SwiftlyTokens.Colors.colorSeparator.color, warning: warning(), typeface: typeface, glyph: { icon($0, nil) })
    }
}

extension EnvironmentValues {
    @Entry public var swiftlySheetLook: SwiftlySheetLook = SwiftlySheetLook()
}

/// Which row size a sheet's rows take on this device.
private var sheetRowSize: SwiftlyRowSize {
    #if os(tvOS)
    .tv
    #elseif os(macOS)
    .mac
    #else
    // The Mac's menu box takes the Mac's lower row: a phone row left 35 pt between the note and the action (measured).
    ProcessInfo.processInfo.isMacCatalystApp ? .mac : .phone
    #endif
}

/// The sheet's content stands in the Mac's menu box at the pointer (the iPad app on a Mac), not on a card from below.
private var sheetInMacBox: Bool {
    #if os(iOS)
    ProcessInfo.processInfo.isMacCatalystApp
    #else
    false
    #endif
}

// MARK: - Pieces: heading, hairline, cancel, list fade

/// The heading of a sheet: left-aligned, no line below (the spacing does it).
public struct SwiftlySheetTitle: View {
    private let text: Text
    private let lines: Int
    /// `lines`: a heading keeps to one line; a question is read before something is deleted, so it may wrap.
    public init(text: Text, lines: Int = 1) { self.text = text; self.lines = lines }

    public var body: some View {
        text
            .partText(SwiftlyTokens.TypeScale.headingSection)
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .lineLimit(lines)
            .fixedSize(horizontal: false, vertical: lines > 1)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, SwiftlyTokens.Spacing.page)
            // The card from below has its grabber above the title; the Mac's menu box has nothing there, so the title brings
            // the box's own air (Mac: the title sat tight at the top with large gaps below; measured 8 pt above
            // the title against 24 and 35 pt below it).
            .padding(.top, SwiftlyDevice.current.isTouch && !sheetInMacBox ? SwiftlyPartsTheme.sheetTitleTop : SwiftlyPartsTheme.sheetTitleTopPanel)
            .padding(.bottom, sheetInMacBox ? SwiftlyPartsTheme.sheetTitleBottomBox : SwiftlyPartsTheme.sheetTitleBottom)
            .accessibilityAddTraits(.isHeader)
    }
}

/// The hairline between rows of a sheet (and of any list on the same card): continuous, one pixel.
public struct SwiftlySheetLine: View {
    public init() {}
    public var body: some View {
        Rectangle().fill(SwiftlyTokens.Colors.colorSeparator.color).frame(height: SwiftlyPartsTheme.rowHairline)
    }
}

/// The last row of a sheet. The Mac also answers Escape with it, like every system sheet.
public struct SwiftlySheetCancel: View {
    @Environment(\.swiftlySheetLook) private var look
    private let text: String?
    private let perform: () -> Void

    /// - Parameter text: the word, when the core gives it (the report sheet); `nil` is the look's own.
    public init(text: String? = nil, perform: @escaping () -> Void) {
        self.text = text
        self.perform = perform
    }

    public var body: some View {
        let button = Button(action: perform) {
            Text(verbatim: text ?? look.cancel)
                .partText(SwiftlyTokens.TypeScale.labelButton)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .frame(maxWidth: .infinity, minHeight: SwiftlyTokens.Size.rowPick)
                // The whole row takes the finger, not only the word (measured 25.12.: 20 pt beside or above it nothing happened).
                .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyRowPressStyle())
        #if os(macOS)
        button.keyboardShortcut(.cancelAction)
        #else
        // The cancel row of a card from below: Esc closes this card only, not the page under it (`EscapeLayers`).
        button.swiftlyEscapeLayer(card: true, perform)
        #endif
    }
}

/// **The end of a sheet: a hairline and the Cancel row.** On the Mac (Catalyst) a choice is a menu at the pointer, and a Mac menu
/// has no "Abbrechen": a click outside closes it (a review pass), so there the end is empty.
public struct SwiftlySheetEnd: View {
    private let text: String?
    private let perform: () -> Void
    public init(text: String? = nil, perform: @escaping () -> Void) {
        self.text = text
        self.perform = perform
    }
    public var body: some View {
        #if !os(macOS) && !os(tvOS)
        if !SwiftlyPointerSpot.mac {
            SwiftlySheetLine()
            SwiftlySheetCancel(text: text, perform: perform)
        }
        #else
        SwiftlySheetLine()
        SwiftlySheetCancel(text: text, perform: perform)
        #endif
    }
}

/// How much of each edge of a sheet list fades (0 = none, 1 = full).
private struct SheetListEdges: Equatable {
    var top: Double = 0
    var bottom: Double = 0
}

/// A sheet's list fades at the edge where more rows run on; a list that fits keeps clean edges.
@available(iOS 18, macOS 15, tvOS 18, *)
private struct SheetListFade: ViewModifier {
    @State private var edges = SheetListEdges()

    func body(content: Content) -> some View {
        content
            // Steps of a tenth over the travel: the mask is redrawn only while an edge comes or goes.
            .onScrollGeometryChange(for: SheetListEdges.self) { g in
                let above = g.contentOffset.y + g.contentInsets.top
                let below = g.contentSize.height + g.contentInsets.bottom - g.contentOffset.y - g.containerSize.height
                func step(_ v: CGFloat) -> Double { (Double(min(max(v / SwiftlyPartsTheme.sheetFadeTravel, 0), 1)) * 10).rounded() / 10 }
                return SheetListEdges(top: step(above), bottom: step(below))
            } action: { _, new in
                edges = new
            }
            .mask {
                VStack(spacing: 0) {
                    LinearGradient(colors: [SwiftlyTokens.Colors.baseBlack.color.opacity(1 - edges.top), SwiftlyTokens.Colors.baseBlack.color], startPoint: .top, endPoint: .bottom)
                        .frame(height: SwiftlyPartsTheme.sheetFadeDepth)
                    SwiftlyTokens.Colors.baseBlack.color
                    LinearGradient(colors: [SwiftlyTokens.Colors.baseBlack.color, SwiftlyTokens.Colors.baseBlack.color.opacity(1 - edges.bottom)], startPoint: .top, endPoint: .bottom)
                        .frame(height: SwiftlyPartsTheme.sheetFadeDepth)
                }
            }
    }
}

extension View {
    /// Every scrolling list inside a sheet carries this.
    @ViewBuilder public func swiftlySheetListFade() -> some View {
        if #available(iOS 18, macOS 15, tvOS 18, *) { modifier(SheetListFade()) } else { self }
    }
}

// MARK: - The sheet

/// A sheet. Pick the mode by the initializer: `selection`, `action`, or free content (`detail`).
public struct SwiftlySheet<Content: View>: View {
    @Binding private var opened: Bool
    public let mode: SwiftlySheetMode
    private let dimmed: Bool
    private let light: AnyView?
    private let content: Content

    /// `detail`: the card and its physics around content of the caller's.
    /// - Parameters:
    ///   - dimmed: `false`: no scrim and no tap-to-close; the page behind stays visible and reachable.
    ///   - light: a glow at the top of the card (the app draws it).
    public init(opened: Binding<Bool>, dimmed: Bool = true, light: AnyView? = nil, @ViewBuilder content: () -> Content) {
        self._opened = opened
        self.mode = .detail
        self.dimmed = dimmed
        self.light = light
        self.content = content()
    }

    fileprivate init(opened: Binding<Bool>, mode: SwiftlySheetMode, content: Content) {
        self._opened = opened
        self.mode = mode
        self.dimmed = true
        self.light = nil
        self.content = content
    }

    public var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .swiftlySheet(opened: $opened, dimmed: dimmed, light: light) { content }
    }
}

extension SwiftlySheet {
    /// `selection`: a title and the entries; the chosen one carries the check. Names from the server stay verbatim.
    public init<Record: Identifiable>(opened: Binding<Bool>, title: LocalizedStringKey, entries: [Record],
                                      label: @escaping (Record) -> String, isSelected: @escaping (Record) -> Bool,
                                      select: @escaping (Record) -> Void,
                                      category: @escaping (Record) -> LocalizedStringKey? = { _ in nil },
                                      under: @escaping (Record) -> String? = { _ in nil })
        where Content == SwiftlySelectionList<Record> {
        self.init(opened: opened, mode: .selection,
                  content: SwiftlySelectionList(opened: opened, title: title, entries: entries, label: label,
                                                isSelected: isSelected, select: select, category: category, under: under))
    }

    /// `action`: a title, an optional note and the actions; the sheet closes before an action runs.
    public init(opened: Binding<Bool>, title: String, actions: [SwiftlySheetAction], note: LocalizedStringKey? = nil)
        where Content == SwiftlyActionList {
        self.init(opened: opened, mode: .action, content: SwiftlyActionList(opened: opened, title: title, actions: actions, note: note))
    }
}

/// One action of an `action` sheet.
public struct SwiftlySheetAction {
    public let symbol: String
    public let title: Text
    /// A warning colour for whatever deletes or discards.
    public let cautionary: Bool
    public let perform: () -> Void

    public init(symbol: String, title: Text, cautionary: Bool = false, perform: @escaping () -> Void) {
        self.symbol = symbol
        self.title = title
        self.cautionary = cautionary
        self.perform = perform
    }
}

/// The content of a `selection` sheet.
public struct SwiftlySelectionList<Record: Identifiable>: View {
    @Environment(\.swiftlySheetLook) private var look
    @Binding var opened: Bool
    /// How tall the entries are together: measured, not assumed (a scroll view takes all it is offered).
    @State private var contentHeight: CGFloat = 0
    let title: LocalizedStringKey
    let entries: [Record]
    let label: (Record) -> String
    let isSelected: (Record) -> Bool
    let select: (Record) -> Void
    /// A heading before an entry: a hairline, the heading below it ("Libraries" above the libraries).
    let category: (Record) -> LocalizedStringKey?
    /// A second line under an entry (a person's server); names from the server stay verbatim.
    let under: (Record) -> String?

    public var body: some View {
        SwiftlySheetTitle(text: Text(title))
        ScrollView {
            VStack(spacing: 0) {
                ForEach(entries) { record in
                    if let over = category(record) {
                        VStack(alignment: .leading, spacing: 0) {
                            SwiftlySheetLine()
                            Text(over)
                                .partText(SwiftlyPartsTheme.sheetGroup)
                                .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.horizontal, SwiftlyTokens.Spacing.page)
                                .padding(.top, SwiftlyPartsTheme.sheetGroupTop)
                                .padding(.bottom, SwiftlyPartsTheme.sheetGroupBottom)
                                .accessibilityAddTraits(.isHeader)
                        }
                    }
                    SwiftlyRow(.listEntry, title: Text(verbatim: label(record)), under: under(record).map { Text(verbatim: $0) },
                               selected: isSelected(record),
                               size: sheetRowSize, look: look.rowLook,
                               action: {
                        select(record)
                        opened = false
                    })
                }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
        }
        // As tall as the entries, at most `sheetListMax`: a bare `maxHeight` would leave dead space below the last row.
        .frame(height: min(contentHeight, SwiftlyPartsTheme.sheetListMax))
        .scrollIndicators(.hidden)
        .swiftlySheetListFade()

        SwiftlySheetEnd { opened = false }
    }
}

/// The content of an `action` sheet.
public struct SwiftlyActionList: View {
    @Environment(\.swiftlySheetLook) private var look
    @Binding var opened: Bool
    let title: String
    let actions: [SwiftlySheetAction]
    let note: LocalizedStringKey?

    public var body: some View {
        SwiftlySheetTitle(text: Text(verbatim: title))
        if let note {
            Text(note)
                .partText(SwiftlyPartsTheme.sheetNote)
                .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, SwiftlyTokens.Spacing.page)
                .padding(.bottom, sheetInMacBox ? SwiftlyPartsTheme.sheetTitleBottomBox : SwiftlyPartsTheme.sheetTitleBottom)
        }
        // By position, not by identity: a page that rebuilds its list on every redraw must not insert new rows in the
        // middle of the slide-up (an inserted row does not ride with the card).
        ForEach(Array(actions.enumerated()), id: \.offset) { pair in
            if pair.offset > 0 { SwiftlySheetLine() }
            SwiftlyRow(pair.element.cautionary ? .destructive : .action, icon: look.icon(pair.element.symbol, SwiftlyPartsTheme.rowIconSize),
                       title: pair.element.title, size: sheetRowSize, look: look.rowLook,
                       action: {
                opened = false
                pair.element.perform()
            })
        }
        SwiftlySheetEnd { opened = false }
    }
}

// MARK: - The physics, once

/// The sheet family's physics: the rubber band and the spring that takes the finger's speed. The card from below and the
/// player's menu sheet both call this, so a release feels the same everywhere (no second copy of the numbers).
enum SwiftlySheetPhysics {
    /// What a pull beyond the edge gives (the formula of `UIScrollView`): `distance` of finger travel against a sheet of `height`.
    static func rubber(_ distance: CGFloat, height: CGFloat) -> CGFloat {
        let d = max(height, 1)
        return (1 - (1 / (distance * SwiftlyPartsTheme.sheetRubber / d + 1))) * d
    }

    /// The spring from where the sheet is (`from`) to `target`, started with the finger's speed (points per second) as a
    /// share of the distance left: that is `initialVelocity`. `critical` damps it exactly (no overshoot, no bounce at the end).
    static func spring(from: CGFloat, to target: CGFloat, momentum: CGFloat, critical: Bool = false) -> Animation {
        let leg = max(abs(target - from), 1)
        let limit = SwiftlyPartsTheme.sheetMomentumLimit
        let beginning = min(max(Double(momentum / leg), -limit), limit)
        let stiffness = SwiftlyPartsTheme.sheetSpringStiffness
        let damping = critical ? 2 * stiffness.squareRoot() : SwiftlyPartsTheme.sheetSpringDamping
        // lint-motion: allow the release keeps the finger's velocity (sheet physics, SwiftlyPartsTheme)
        return .interpolatingSpring(mass: 1, stiffness: stiffness, damping: damping, initialVelocity: beginning)
    }
}

// MARK: - The carrier

extension View {
    /// Hangs a sheet on the view: the card from below with Apple's physics on touch, a window sheet on the Mac, a panel on
    /// the TV. `opened` is the only state; the slide-up and the scrim belong here, never at the call site.
    /// `onGone` is called once the closing card has left the screen (the end of its own animation), for a host that keeps a
    /// layer only until then. Only the phone's card reports it.
    public func swiftlySheet<Body: View>(opened: Binding<Bool>, dimmed: Bool = true, light: AnyView? = nil,
                                         onGone: (() -> Void)? = nil, centeredOnMac: Bool = false,
                                         @ViewBuilder content: @escaping () -> Body) -> some View {
        // A sheet keeps its own rows, also over a page of the settings window.
        modifier(SwiftlySheetCarrier(opened: opened, dimmed: dimmed, light: light, onGone: onGone, centered: centeredOnMac,
                                     sheetContent: { content().environment(\.swiftlyRowSize, nil) }))
    }
}

private struct SwiftlySheetCarrier<SheetContent: View>: ViewModifier {
    @Binding var opened: Bool
    let dimmed: Bool
    let light: AnyView?
    var onGone: (() -> Void)?
    var centered = false
    @ViewBuilder var sheetContent: () -> SheetContent
    @Environment(\.swiftlySheetLook) private var look

    func body(content: Content) -> some View {
        #if os(macOS)
        // A window sheet; Escape closes it (the cancel row answers it).
        content.sheet(isPresented: $opened) {
            VStack(spacing: 0) { sheetContent() }
                .frame(width: SwiftlyPartsTheme.sheetWidthMac)
                .background(SwiftlyTokens.Colors.surfaceControl.color)
                .presentationBackground(SwiftlyTokens.Colors.surfaceControl.color)
                .rowTypeface(look.typeface)
        }
        #elseif os(tvOS)
        // A panel in the middle; the remote's Menu button closes it.
        content.fullScreenCover(isPresented: $opened) {
            VStack(spacing: 0) { sheetContent() }
                .frame(width: SwiftlyPartsTheme.sheetWidthTV)
                .padding(SwiftlyPartsTheme.sheetPanelPad)
                .background(SwiftlyTokens.Colors.surfaceControl.color,
                            in: RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .rowTypeface(look.typeface)
        }
        #else
        content.modifier(CardFromBelow(opened: $opened, dimmed: dimmed, light: light, onGone: onGone, centered: centered, sheetContent: sheetContent))
        #endif
    }
}

/// How much room a sheet card keeps under its last row.
enum SwiftlySheetFoot {
    /// `home`: the home indicator's height. A floating card keeps at least its own margin where there is no indicator.
    static func room(home: CGFloat, floating: Bool) -> CGFloat { floating ? max(home, SwiftlyTokens.Spacing.md) : home }
}

#if !os(macOS) && !os(tvOS)
/// The card from below, recalculated with Apple's physics. It runs to the bottom edge (rounded at the top; the iPad card floats), is ours because there is no API for it, and brings what makes motion smooth:
/// - a rubber band upward (the formula of `UIScrollView`): nothing to see up there, but the finger must feel something;
/// - the momentum goes into the spring (`initialVelocity`): the difference between "snaps back" and "glides back";
/// - a fast swipe closes even if short, and the threshold is a share of the card's height, not a fixed number.
private struct CardFromBelow<SheetContent: View>: ViewModifier {
    @Binding var opened: Bool
    let dimmed: Bool
    let light: AnyView?
    var onGone: (() -> Void)?
    /// Mac: open in the middle of the window, not at the click (the looks panel).
    var centered = false
    @ViewBuilder var sheetContent: () -> SheetContent

    /// The card has risen and its leaving has not been reported yet.
    @State private var owesGone = false
    @State private var cardsHeight: CGFloat = 400
    @State private var pull: CGFloat = 0
    /// The finger is on the card. It falls back by itself when the system takes the touch away, without `onEnded`.
    @GestureState private var held = false
    /// This drag has not ended yet.
    @State private var dragging = false
    /// The content's own height and the height the carrier has: the card never grows past the window (the report sheet in
    /// landscape once ran below the screen edge with its cancel row), so taller content scrolls inside the card.
    @State private var contentHeight: CGFloat = 10_000
    @State private var carrierHeight: CGFloat = 10_000
    /// Where the view the card is laid over sits in its window: the home indicator's height and how far the view's
    /// bottom edge is above the window's. The page is not always the whole screen (a parent may keep a safe area for
    /// itself), so the card is placed against the window, not against its own frame.
    @State private var window = SheetWindowGap()
    /// Put in place one beat after `opened`, so the card is measured below the screen before it rises.
    @State private var settled = false
    /// The card's content is built from its first opening on and kept afterwards (so it can slide out). A page
    /// carries its sheets closed; building their content on every open of the page cost the page's first frame.
    @State private var built = false
    #if os(iOS)
    @State private var focus = SwiftlyFocusMemory()
    #endif
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.verticalSizeClass) private var heightClass
    @Environment(\.swiftlySheetLook) private var look
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// Rising and leaving; under Reduce Motion the short fade of the reduced token instead of the spring.
    private var glide: Animation { SwiftlyMotion.animation(.sheet, reduceMotion: reduceMotion, exit: !present) }

    /// iPad: the same card as on the phone, rising from the bottom edge (never a fade, so it is never half see-through); only
    /// its width is capped and centred.
    /// A phone in landscape (compact height) takes the same centred card: a sheet over the whole wide screen put its cancel row
    /// at the edge (a test).
    private var cardWidth: CGFloat { sizeClass == .regular || heightClass == .compact || SwiftlyDevice.current == .pad ? SwiftlyPartsTheme.sheetWidthRegular : .infinity }
    private var present: Bool { opened && settled }
    private var radius: CGFloat { SwiftlyTokens.Radius.sheet }

    func body(content: Content) -> some View {
        content
            // No accessibility modifier on `content` here: most hosts hang the card on a full-page `Color.clear`, and
            // `.accessibilityHidden(false)` turned that clear surface into an accessibility element over the page, so
            // every button beneath stopped being hittable (Abspielen in the tree, never hittable). Hiding what
            // the card covers is the host's job (`PlayerScreen.playerSheetOpen`, SeriesView, BrowseViews, MainView).
            .background(SheetWindowProbe(gap: $window))
            // The Mac draws no card from below (its pop-ups do not come from the bottom edge): the same content opens as a menu at the click.
            .overlay { if SwiftlyPointerSpot.mac { MenuAtPointer(opened: $opened, built: built, centered: centered, sheetContent: sheetContent) } else { sheet } }
            .onChange(of: opened, initial: true) { _, now in
                #if os(iOS)
                if now { focus.remember() } else { focus.restore() }
                #endif
                if now {
                    built = true
                    owesGone = true
                    Task { @MainActor in
                        try? await Task.sleep(for: SwiftlyPartsTheme.sheetSettle)
                        if opened { settled = true }
                    }
                } else {
                    // A card that never rose has nothing to wait for; the Mac's menu leaves by its own transition.
                    if !settled || SwiftlyPointerSpot.mac { reportGone() }
                    var plain = Transaction()
                    plain.disablesAnimations = true
                    withTransaction(plain) { settled = false }
                }
            }
    }

    /// The card runs to the very bottom edge and is rounded at the top only (one family, flush to the bottom), on
    /// the phone and the pad alike.
    private var surface: UnevenRoundedRectangle {
        UnevenRoundedRectangle(topLeadingRadius: radius, bottomLeadingRadius: floating ? radius : 0,
                               bottomTrailingRadius: floating ? radius : 0, topTrailingRadius: radius, style: .continuous)
    }
    /// A card that is narrower than the screen (iPad, a phone in landscape) floats: rounded on all four corners with a margin
    /// below, not a bar that sits flush on the bottom edge (a centred card with a margin).
    private var floating: Bool { cardWidth != .infinity }

    /// The home indicator's height; the cancel row must stay above it although the card reaches down to the margin.
    private var homeInset: CGFloat { window.home }
    /// The room under the card's last row. The card that runs to the edge fills it with its own surface (the row stays above
    /// the home indicator); the floating card leaves it free: it stands above the indicator and ends right under its last
    /// row. Both at once (the inset inside, a margin outside) left a dead strip under "Abbrechen" on the iPad and in landscape.
    private var foot: CGFloat { SwiftlySheetFoot.room(home: homeInset, floating: floating) }
    /// The content is taller than the card may be: it scrolls inside.
    private var scrolls: Bool { contentHeight > contentMax }
    /// What the content may take: the window minus the handle, the home inset and a page margin at the top.
    private var contentMax: CGFloat {
        max(carrierHeight - SwiftlyPartsTheme.sheetHandleTop - SwiftlyPartsTheme.sheetHandle.height - foot - 2 * SwiftlyTokens.Spacing.page, 120)
    }

    private var sheet: some View {
        ZStack(alignment: .bottom) {
            Rectangle()
                // The scrim opens with the pull: pulling the card down already brightens the page behind it.
                .fill(SwiftlyTokens.Colors.baseBlack.color.opacity(present && dimmed ? SwiftlyTokens.Colors.surfaceOverlay.alpha * (1 - share) : 0))
                .ignoresSafeArea()
                // The same curve as the card; it does not hang on the pull, so the scrim follows the finger one to one.
                .animation(glide, value: present)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion), value: dimmed)
                .allowsHitTesting(dimmed)
                .onTapGesture { close(with: 0) }

            // **A closed card is not in the tree.** It used to wait below the screen edge, and its glass surface (gradients,
            // drawn on the CPU into a 400 x 450 pt layer at 3x) was painted again on every size change of the page: the
            // player's turn to landscape repainted the eight closed cards of Start and the title page in its first frames
            // (OpenMotionTests, layer census). It exists from `opened` until its leaving has been reported (`owesGone`).
            if opened || owesGone {
            VStack(spacing: 0) {
                // White, not dark: something darker than the card reads as a hole. Hidden for VoiceOver; the whole card drags.
                Capsule()
                    .fill(SwiftlyTokens.Colors.baseWhite.color.opacity(SwiftlyPartsTheme.sheetHandleOpacity))
                    .frame(width: SwiftlyPartsTheme.sheetHandle.width, height: SwiftlyPartsTheme.sheetHandle.height)
                    .padding(.top, SwiftlyPartsTheme.sheetHandleTop)
                    // The handle strip always pulls the card, also when the content below scrolls and keeps its own drag.
                    .frame(maxWidth: .infinity)
                    .contentShape(Rectangle())
                    .gesture(drag)
                    .accessibilityHidden(true)

                ScrollView {
                    VStack(spacing: 0) { if built || opened { sheetContent() } }
                        // A card's rows end at the card: the room a page keeps under the Duo's status column is not the card's, and a
                        // row that scrolls sideways never shows past it (closed Duo: the look strip ran over the rail).
                        .environment(\.swiftlyRailTrailingRoom, 0)
                        .clipped()
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
                }
                .scrollBounceBehavior(.basedOnSize)
                .scrollIndicators(.hidden)
                .scrollDisabled(!scrolls)
                .frame(height: min(contentHeight, contentMax))
            }
            // A pressed last row follows the floating card's round corners.
            .clipShape(surface)
            .padding(.bottom, foot)
            .frame(maxWidth: cardWidth, alignment: .leading)
            .swiftlyFollowsFade()
            .background(alignment: .top) {
                // The surface reaches further down than the card ever travels: the spring overshoots on opening, and the
                // phone's card runs beyond the bottom edge.
                Color.clear
                    .overlay(alignment: .top) { if let light { light } }
                    .clipShape(surface)
                    .swiftlyGlass(.blatt, in: surface)
                    .padding(.bottom, floating ? foot : -SwiftlyPartsTheme.sheetBleed)
            }
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { cardsHeight = $0 }
            // Reduce Motion: no travel, the card only fades in and out (the finger's pull still moves it).
            .offset(x: floating ? window.side : 0,
                    y: (present || reduceMotion ? pull : cardsHeight + SwiftlyPartsTheme.sheetBleed) + window.below)
            .swiftlyFade(!(reduceMotion && !present))
            // The slide-up belongs here, in both directions: whoever presses cancel or taps beside it sets `opened`
            // without animation of their own, and the card must still glide. The finger's momentum lives in the
            // spring-back, which runs via `pull` and does not touch this animation.
            .animation(glide, value: present)
            // The end of that same animation reports the card gone, so nothing is timed. (A modifier that only watched the
            // travel and handed its content back unchanged was never run by SwiftUI on iOS 27, so the report never came.)
            .transaction(value: present) { t in
                if !present { t.addAnimationCompletion(criteria: .removed) { reportGone() } }
            }
            // The whole card pulls while the content fits. Once it scrolls (the report sheet in the landscape player), the
            // scroll view owns the finger's travel over the content and the handle strip above it pulls the card.
            .gesture(drag, including: scrolls ? .subviews : .all)
            // A call or Control Center cancelled the drag: the card springs back instead of standing half pulled.
            .onChange(of: held) { _, on in
                guard !on, dragging else { return }
                dragging = false
                if opened { withAnimation(spring(to: 0, with: 0)) { pull = 0 } }
            }
            // Closed means gone, for VoiceOver too; open, `isModal` keeps the focus in the card.
            .accessibilityElement(children: .contain)
            .accessibilityHidden(!opened)
            .accessibilityAddTraits(opened ? .isModal : [])
            // Without a drag or a tap on the scrim VoiceOver users could not get out. On the card, not on the full-screen
            // stack: with no card inside, an action there made the closed stack one element over the page (Abspielen not
            // hittable).
            .accessibilityAction(.escape) { if opened { close(with: 0) } }
            }
        }
        // The stack fills the screen (otherwise the card sits at the top), without `ignoresSafeArea`: the content ends at
        // the safe area, only the surface runs beyond.
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { carrierHeight = $0 }
        // The card sits 8 pt from the window's edge: the offset above moves it from the frame's bottom to there.
        .allowsHitTesting(opened)
        .rowTypeface(look.typeface)
    }

    /// Once, when the card's own animation has taken it off the screen.
    private func reportGone() {
        guard owesGone, !opened else { return }
        owesGone = false
        onGone?()
    }

    private var share: Double { Double(min(max(pull, 0) / max(cardsHeight, 1), 1)) }

    private var drag: some Gesture {
        DragGesture()
            .updating($held) { _, on, _ in on = true }
            .onChanged { value in
                dragging = true
                let distance = value.translation.height
                // Downward one to one, upward with resistance.
                pull = distance >= 0 ? distance : -rubber(-distance)
            }
            .onEnded { value in
                dragging = false
                let fast = value.velocity.height
                if value.translation.height > cardsHeight * SwiftlyPartsTheme.sheetCloseShare || fast > SwiftlyPartsTheme.sheetFlick {
                    close(with: fast)
                } else {
                    if pull > 0 { SwiftlyHaptics.select() }
                    withAnimation(spring(to: 0, with: fast)) { pull = 0 }
                }
            }
    }

    private func rubber(_ distance: CGFloat) -> CGFloat { SwiftlySheetPhysics.rubber(distance, height: cardsHeight) }

    private func spring(to target: CGFloat, with momentum: CGFloat) -> Animation {
        SwiftlySheetPhysics.spring(from: pull, to: target, momentum: momentum)
    }

    private func close(with momentum: CGFloat) {
        withAnimation(reduceMotion ? SwiftlyMotion.reduced : spring(to: cardsHeight + SwiftlyPartsTheme.sheetBleed, with: momentum)) {
            opened = false
            pull = 0
        }
    }
}
#endif

#if !os(macOS) && !os(tvOS)
/// Where the pointer last was in its window (Mac): a menu opens there, at the control that was just clicked.
@MainActor public enum SwiftlyPointerSpot {
    /// The iPad app on a Mac: choices open as menus, not as cards from below.
    public static let mac = ProcessInfo.processInfo.isMacCatalystApp
    public static var last: CGPoint?
    private static var watched = Set<ObjectIdentifier>()

    final class Tracker: NSObject {
        @MainActor @objc func moved(_ hover: UIHoverGestureRecognizer) { SwiftlyPointerSpot.last = hover.location(in: hover.view) }
    }
    private static let tracker = Tracker()

    /// The menu box that is open, or was until a moment ago, and the spot it hangs at.
    private static var menu: (id: UUID, spot: CGPoint, closed: Date?)?

    /// Where a menu box that opens now hangs: at the pointer, or **where the menu hung that it follows**. A row of an open
    /// menu that opens the next one (the season list's plus, then "Welche Staffeln?") was clicked somewhere low in the first
    /// box; hung at that click the second box, taller than the room left below, slid down to the window's bottom edge
    /// (it opened small at the bottom, off the first box). It takes the first one's place.
    static func menuOpens(_ id: UUID) -> CGPoint? {
        var spot = last
        var follows = true
        #if DEBUG
        if ProcessInfo.processInfo.environment["SWIFTLY_PROOF_MENU_NO_HANDOVER"] != nil { follows = false }
        #endif
        if follows, let menu, menu.id != id, menu.closed.map({ Date().timeIntervalSince($0) < 0.3 }) ?? true { spot = menu.spot }
        if let spot { menu = (id, spot, nil) }
        return spot
    }
    static func menuCloses(_ id: UUID) { if menu?.id == id, menu?.closed == nil { menu?.closed = Date() } }

    #if DEBUG
    /// Proof: `SWIFTLY_PROOF_POINTER="x,y;x,y"` puts the pointer at the nth of these window points (no pointer is moved).
    public static func proofPointer(_ index: Int) {
        guard let all = ProcessInfo.processInfo.environment["SWIFTLY_PROOF_POINTER"]?.split(separator: ";"), all.indices.contains(index) else { return }
        let xy = all[index].split(separator: ",").compactMap { Double($0) }
        if xy.count == 2 { last = CGPoint(x: xy[0], y: xy[1]) }
    }
    #endif

    static func watch(_ window: UIWindow) {
        guard mac, watched.insert(ObjectIdentifier(window)).inserted else { return }
        let hover = UIHoverGestureRecognizer(target: tracker, action: #selector(Tracker.moved(_:)))
        hover.cancelsTouchesInView = false
        window.addGestureRecognizer(hover)
    }
}

/// The sheet's content as a menu box at the pointer (Mac): no scrim, a click outside closes it, it grows out of the spot
/// it was opened from and stays inside the window.
private struct MenuAtPointer<SheetContent: View>: View {
    @Binding var opened: Bool
    let built: Bool
    var centered = false
    @ViewBuilder var sheetContent: () -> SheetContent
    @State private var spot: CGPoint?
    @State private var id = UUID()
    @State private var boxSize = CGSize(width: SwiftlyPartsTheme.menuAtPointerWidth, height: 200)

    /// The point the card grows out of, as a unit point of the card's frame before its offset: its own top left corner, or
    /// its middle for the centred panel.
    private static func anchor(of card: CGSize, at: CGPoint, centered: Bool) -> UnitPoint {
        guard card.width > 0, card.height > 0 else { return centered ? .center : .topLeading }
        return UnitPoint(x: at.x / card.width + (centered ? 0.5 : 0), y: at.y / card.height + (centered ? 0.5 : 0))
    }

    var body: some View {
        GeometryReader { geo in
            let origin = geo.frame(in: .global).origin
            ZStack(alignment: .topLeading) {
                if opened {
                    SwiftlyTokens.Colors.baseHit.color
                        .onTapGesture { withAnimation(SwiftlyMotion.quick) { opened = false } }
                    // Esc closes the menu, as every Mac menu does, and only the menu (`EscapeLayers`; Pruefer Mac, sort menu).
                    Color.clear.frame(width: .zero, height: .zero).accessibilityHidden(true)
                        .swiftlyEscapeLayer(card: true) { withAnimation(SwiftlyMotion.quick) { opened = false } }
                    let at = place(in: geo.size, origin: origin)
                    let cardSize = CGSize(width: cardWidth(in: geo.size), height: min(boxSize.height, geo.size.height - 2 * SwiftlyTokens.Spacing.md))
                    ScrollView {
                        VStack(spacing: 0) { if built || opened { sheetContent() } }
                            // The box closes with a little air under its last row, as it opens with air above its title.
                            .padding(.bottom, SwiftlyPartsTheme.sheetBoxBottom)
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { boxSize.height = $0 }
                    }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(width: cardSize.width, height: cardSize.height)
                    .background(SwiftlyTokens.Colors.surfaceControl.color,
                                in: RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous)
                        .strokeBorder(SwiftlyTokens.Colors.borderEdge.color, lineWidth: 1))
                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous))
                    .shadow(color: SwiftlyTokens.Shadows.popover.color.color, radius: SwiftlyTokens.Shadows.popover.blur, y: SwiftlyTokens.Shadows.popover.y)
                    .offset(x: at.x, y: at.y)
                    // A menu grows out of the spot it was opened from; the centred panel (looks) has no such spot and grows
                    // from its own middle (a menu must not grow from the middle or from below). The scale's anchor counts in the card's frame before the offset, which lies in the
                    // window's top left corner, so the card's own corner or middle is named from there (measured in slowed
                    // window frames: with a plain `.center` the left edge stood still and only the right and lower edge grew).
                    .transition(.asymmetric(insertion: .scale(scale: SwiftlyMotion.token(for: .menu).scale ?? 1, anchor: Self.anchor(of: cardSize, at: at, centered: centered))
                                                .combined(with: .opacity),
                                            removal: .opacity))
                }
            }
            .frame(width: geo.size.width, height: geo.size.height, alignment: .topLeading)
            .animation(opened ? SwiftlyMotion.menu : SwiftlyMotion.quick, value: opened)
        }
        .ignoresSafeArea()
        .onChange(of: opened, initial: true) { _, now in
            if now { spot = centered ? nil : SwiftlyPointerSpot.menuOpens(id) } else { SwiftlyPointerSpot.menuCloses(id) }
        }
        .onDisappear { SwiftlyPointerSpot.menuCloses(id) }
    }

    /// Just below and right of the click (18 pt: clear of the chip or button that was clicked, whose lower half the first
    /// version at 8 pt covered; a review pass), pushed back inside the window when it would run past an edge.
    /// A menu is narrow; the centred panel (looks) is as wide as the iPad's card, but never wider than the window.
    private func cardWidth(in size: CGSize) -> CGFloat {
        centered ? min(SwiftlyPartsTheme.sheetWidthRegular, size.width - 2 * SwiftlyTokens.Spacing.md) : boxSize.width
    }

    private func place(in size: CGSize, origin: CGPoint) -> CGPoint {
        let margin = SwiftlyTokens.Spacing.md
        let height = min(boxSize.height, size.height - 2 * margin)
        let local = spot.map { CGPoint(x: $0.x - origin.x, y: $0.y - origin.y + 18) }
            ?? CGPoint(x: (size.width - cardWidth(in: size)) / 2, y: (size.height - height) / 2)
        return CGPoint(x: min(max(local.x, margin), size.width - cardWidth(in: size) - margin),
                       y: min(max(local.y, margin), size.height - height - margin))
    }
}

/// Home indicator height and the signed distance from a view's bottom edge to its window's bottom edge.
private struct SheetWindowGap: Equatable {
    var home: CGFloat = 0
    var below: CGFloat = 0
    /// How far right the card moves to stand in the middle of the whole window: half of what the host leaves free at the
    /// window's right edge (the Duo's status column), when the host starts at the window's left edge. Zero elsewhere, so a
    /// card next to a sidebar stays in its own area.
    var side: CGFloat = 0
}

/// Reads `SheetWindowGap` from the real window: the SwiftUI frame of a nested page does not say where the screen ends.
private struct SheetWindowProbe: UIViewRepresentable {
    @Binding var gap: SheetWindowGap

    final class Probe: UIView {
        var report: (SheetWindowGap) -> Void = { _ in }
        override func layoutSubviews() {
            super.layoutSubviews()
            guard let window else { return }
            SwiftlyPointerSpot.watch(window)
            let bottom = convert(bounds, to: nil).maxY
            // A window that is shorter than the screen (a hosted one) still has the screen's home indicator below it.
            let beyond = max(window.screen.bounds.height - window.frame.maxY, 0)
            // Negative when the view runs past the window: the card then still ends 8 pt above the window's edge.
            let frame = convert(bounds, to: nil)
            let freeRight = window.bounds.width - frame.maxX
            let side: CGFloat = frame.minX < 1 && freeRight > 1 ? freeRight / 2 : 0
            let next = SheetWindowGap(home: window.safeAreaInsets.bottom + beyond, below: window.bounds.height - bottom, side: side)
            DispatchQueue.main.async { [report] in report(next) }
        }
    }

    func makeUIView(context: Context) -> Probe {
        let view = Probe()
        view.isUserInteractionEnabled = false
        return view
    }

    func updateUIView(_ view: Probe, context: Context) {
        view.report = { next in if next != gap { gap = next } }
        if let window = view.window { SwiftlyPointerSpot.watch(window) }
        view.setNeedsLayout()
    }
}
#endif
