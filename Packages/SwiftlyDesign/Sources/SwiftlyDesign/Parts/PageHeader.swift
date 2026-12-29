import SwiftUI

// One page header. The glass veil at the top of every page, the big title that leaves with the content, the small title
// that takes its place, and the way back on a pushed page are ONE part with modes (`element-04-entdecken`, `headBar`):
// the veil is `SwiftlyEdgeBlur` (the design's progressive blur plus the dark fade), the numbers are tokens (`blur.bar-top`,
// `blur.head-fade-large`, `title.large`, `title.subpage`, `heading.category`, `backdrop.header.*`). A page never paints its
// own header fade and never writes a title size.

/// What the header is for.
public enum SwiftlyHeaderMode: Sendable, Equatable {
    /// A root page of a tab: the big title (and the page's own controls), then, scrolled, the small title over the glass.
    case tab
    /// A page one level deeper: the way back and the title, pinned; the glass comes up with the scroll.
    case pushed
}

/// How the tone under the veil follows the scroll.
public enum SwiftlyHeaderHistory: Sendable, Equatable {
    /// No plain tone under the veil.
    case none
    /// The tone grows with the veil (strength 0 to 1).
    case scroll
    /// The tone stands at `backdrop.header.history-base` at rest and grows to 1 with the veil.
    case resting
}

/// The small title of a scrolled tab header. `onSwitch` is set only where the page offers a switch (the library switch):
/// then the title is a button with `switchIcon` after it, else plain text.
public struct SwiftlyHeaderCompact {
    public var text: Text
    public var switchIcon: Image?
    public var onSwitch: (() -> Void)?

    public init(_ text: Text, switchIcon: Image? = nil, onSwitch: (() -> Void)? = nil) {
        self.text = text
        self.switchIcon = switchIcon
        self.onSwitch = onSwitch
    }
}

/// Which title a header shows.
public enum SwiftlyHeaderTitleStyle: Sendable, Equatable {
    /// `title.large`: the root page's title.
    case large
    /// `title.subpage`: the pushed page's title.
    case subpage
}

/// The title text of a header in its token.
public struct SwiftlyHeaderTitle: View {
    private let text: Text
    private let style: SwiftlyHeaderTitleStyle

    public init(_ text: Text, style: SwiftlyHeaderTitleStyle = .large) {
        self.text = text
        self.style = style
    }

    static func token(_ style: SwiftlyHeaderTitleStyle) -> TypeToken {
        style == .large ? SwiftlyTokens.TypeScale.titleTab : SwiftlyTokens.TypeScale.titleSubpage
    }

    public var body: some View {
        let token = Self.token(style)
        // The header is laid out on this line height (bar, hand-over to the small title): the title keeps its size at
        // every system text size instead of growing out of its row into the back arrow.
        Group {
            if style == .subpage {
                text.partText(token).lineLimit(1).truncationMode(.tail)
                    .frame(height: token.lineHeight)
            } else {
                text.partText(token).lineLimit(1).truncationMode(.tail)
                    .frame(height: token.lineHeight)
            }
        }
        .environment(\.swiftlyTextScales, false)
    }
}

/// **The glass.** The single entry for the header veil on every device: pages and bars that need the fade ask for it here.
public struct SwiftlyHeaderGlass: View {
    private let device: SwiftlyDevice
    private let strength: Double
    private let history: Double?
    private let veil: Bool

    /// - strength: 0 (none) to 1 (full), the veil's blur and tone.
    /// - history: opacity of the plain tone laid over the veil; `nil`: none.
    /// - veil: `false` draws the plain tone alone (no blur): mood pages whose colour must not turn grey.
    public init(device: SwiftlyDevice = .current, strength: Double, history: Double? = nil, veil: Bool = true) {
        self.device = device
        self.strength = strength
        self.history = history
        self.veil = veil
    }

    /// The veil for a scroll distance, as every header derives it.
    public init(device: SwiftlyDevice = .current, scrolled: CGFloat, history: SwiftlyHeaderHistory = .scroll) {
        let strength = SwiftlyBackdropMode.headerStrength(scrolled: scrolled)
        self.init(device: device, strength: strength, history: Self.history(history, strength: strength))
    }

    static func history(_ history: SwiftlyHeaderHistory, strength: Double) -> Double? {
        switch history {
        case .none: nil
        case .scroll: strength
        case .resting: SwiftlyBackdropMode.headerHistory(strength: strength)
        }
    }

    public var body: some View {
        SwiftlyPageBackdrop(.header, device: device, strength: strength, history: history, veil: veil)
    }
}

/// **The header.** Rows of the title line plus what hangs under it (search field, the page's own rows), with the glass.
///
/// - `.tab`: `title` and `trail` on one line. With `away` the whole header leaves with the finger (`scrolled` is the finger's
///   whole path) and the glass stays: the small title (`compact`) fades in over it. Without `away` the header stays and only
///   the glass comes up.
/// - `.pushed`: `lead` (the way back), `title`, `trail`; pinned. With `stacked` the way back has its own line, pinned
///   exactly where it stands without a title (same row, same inset, same glass), and the big title stands under it and
///   leaves with the content (`scrolled` is the finger's path); the small title (`compact`) fades into the bar like on
///   a tab page (the settings and profile pages' design).
/// - `.pushed` with `pinned`: one row only, the way back left, `trail` right and the small title (`compact`) in the middle
///   from the start; it never moves (a page one level deeper in a sheet: "Titel müssen immer an einer festen
///   Position sein").
public struct SwiftlyPageHeader<Title: View, Lead: View, Trail: View, Below: View>: View {
    private let mode: SwiftlyHeaderMode
    private let device: SwiftlyDevice
    private let scrolled: CGFloat
    private let away: Bool
    private let showsRow: Bool
    private let stacked: Bool
    private let pinned: Bool
    private let glass: Bool
    private let compact: SwiftlyHeaderCompact?
    private let leadingInset: CGFloat
    private let trailingInset: CGFloat
    private let top: CGFloat
    private let bottom: CGFloat
    private let rowBottom: CGFloat
    private let title: Title
    private let lead: Lead
    private let trail: Trail
    private let below: Below
    /// Widths of the stacked header's buttons: the small title keeps clear of the wider side.
    @State private var leadWidth: CGFloat = 0
    @State private var trailWidth: CGFloat = 0

    /// - scrolled: how far the page has scrolled (the finger's path); 0 at rest.
    /// - away: `.tab` only: the header scrolls away under the glass.
    /// - glass: `false`: this header stands above the scroll area and has no veil of its own.
    /// - showsRow: `false` hides the title line (the search state) while `below` stays.
    /// - leadingInset, trailingInset: the header's side margins (the page margin, or the way back's own inset).
    /// - top: room above the line (window buttons, duo column).
    /// - rowBottom: room between the title line and `below`.
    public init(_ mode: SwiftlyHeaderMode, device: SwiftlyDevice = .current, scrolled: CGFloat = 0, away: Bool = false,
                glass: Bool = true, showsRow: Bool = true, stacked: Bool = false, pinned: Bool = false, compact: SwiftlyHeaderCompact? = nil,
                leadingInset: CGFloat, trailingInset: CGFloat,
                top: CGFloat = 0, bottom: CGFloat = SwiftlyHeaderTheme.bottom, rowBottom: CGFloat = 0,
                @ViewBuilder title: () -> Title, @ViewBuilder lead: () -> Lead, @ViewBuilder trail: () -> Trail,
                @ViewBuilder below: () -> Below) {
        self.mode = mode
        self.device = device
        self.scrolled = scrolled
        self.away = away && mode == .tab
        self.showsRow = showsRow
        self.pinned = pinned && mode == .pushed
        self.stacked = (stacked || pinned) && mode == .pushed
        self.glass = glass
        self.compact = compact
        self.leadingInset = leadingInset
        self.trailingInset = trailingInset
        self.top = top
        self.bottom = bottom
        self.rowBottom = rowBottom
        self.title = title()
        self.lead = lead()
        self.trail = trail()
        self.below = below()
    }

    // Pure rules, apart from the view so a test can read them.

    /// The small title's opacity for the finger's path: it starts where the big title has left its line.
    /// **The header's glass is blur-led** ("oben ist kein Blur-Effekt, sondern nur noch ein Verlauf, ... richtig
    /// dick"): the veil's own tone sits on the blur, no second plain tone over it. The plain tone (`.scroll`, until it was replaced)
    /// doubled the dark at full scroll (0.92 became 0.99) and hid the blur in the top two thirds of the veil.
    static var glassHistory: SwiftlyHeaderHistory { .none }

    static func compactOpacity(scrolled: CGFloat) -> Double {
        let from = SwiftlyTokens.Backdrop.headerCompactFrom, span = SwiftlyTokens.Backdrop.headerCompactSpan
        return Double(min(max((scrolled - from) / span, 0), 1))
    }

    /// The big title's opacity: it is gone by the time the small one starts (half a span before), so the two never show
    /// together, one title at a time.
    static func bigOpacity(scrolled: CGFloat) -> Double {
        let end = SwiftlyTokens.Backdrop.headerCompactFrom, start = end - SwiftlyTokens.Backdrop.headerCompactSpan / 2
        return 1 - Double(min(max((scrolled - start) / (end - start), 0), 1))
    }

    private var lineScroll: CGFloat { away ? scrolled : 0 }

    public var body: some View {
        if stacked { stackedBody } else { plainBody }
    }

    private var plainBody: some View {
        VStack(alignment: .leading, spacing: 0) {
            if showsRow { row.padding(.bottom, rowBottom).transition(.swiftlyFadeAsOne) }
            below
        }
        .padding(.leading, leadingInset)
        .padding(.trailing, trailingInset)
        .padding(.top, top)
        .padding(.bottom, bottom)
        .offset(y: -lineScroll)
        .background { glassLayer }
        .overlay(alignment: .top) { if away && glass { compactBar } }
    }

    @ViewBuilder private var row: some View {
        switch mode {
        case .tab:
            // Centered, so the title and the page's controls sit on one line.
            HStack(alignment: .center, spacing: 0) {
                title
                Spacer(minLength: 0)
                trail.swiftlyFixedHeightType()
            }
        case .pushed:
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                lead.swiftlyFixedHeightType()
                title
                Spacer(minLength: 0)
                trail.swiftlyFixedHeightType()
            }
            .frame(minHeight: SwiftlyTokens.Size.controlHeight)
        }
    }

    /// The stacked pushed header. The bar (the way back's row, the same as the unstacked pushed header's row, inset and
    /// glass) is pinned and drawn above; the big title is laid out under it and travels up with the finger, under the bar.
    private var stackedBody: some View {
        let shown = pinned ? 1 : Self.compactOpacity(scrolled: scrolled)
        return VStack(alignment: .leading, spacing: 0) {
            Color.clear.frame(height: SwiftlyTokens.Size.controlHeight)
            if showsRow && !pinned {
                title
                    .padding(.leading, max(.zero, SwiftlyTokens.Spacing.page - leadingInset))
                    .offset(y: -scrolled)
                    // Hands over to the small title: gone before it starts, so the bar never shows two titles at once.
                    .opacity(Self.bigOpacity(scrolled: scrolled))
                    .transition(.opacity)
            }
        }
        .padding(.leading, leadingInset)
        .padding(.trailing, trailingInset)
        .padding(.top, top)
        .padding(.bottom, bottom)
        .overlay(alignment: .top) {
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                // Each side in its own row before it is measured: a measure on several buttons stacked them in one place.
                HStack(spacing: SwiftlyTokens.Spacing.xs) { lead.swiftlyFixedHeightType() }
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { leadWidth = $0 }
                Spacer(minLength: 0)
                HStack(spacing: SwiftlyTokens.Spacing.xs) { trail.swiftlyFixedHeightType() }
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { trailWidth = $0 }
            }
            .frame(minHeight: SwiftlyTokens.Size.controlHeight)
            .overlay {
                if let compact {
                    SwiftlyHeaderCompactLabel(compact: compact)
                        // One line between the buttons, cut at the end; never under the back arrow or the heart.
                        .padding(.horizontal, max(leadWidth, trailWidth) + SwiftlyTokens.Spacing.xs)
                        .opacity(shown)
                        .allowsHitTesting(shown > 0.5)
                        .accessibilityHidden(shown < 0.5)
                }
            }
            .padding(.leading, leadingInset)
            .padding(.trailing, trailingInset)
            .padding(.top, top)
            .padding(.bottom, bottom)
            .background { if glass { SwiftlyHeaderGlass(device: device, scrolled: scrolled, history: Self.glassHistory) } }
        }
    }

    /// Behind the header while it stays; when it leaves, the veil is fixed in the overlay instead.
    @ViewBuilder private var glassLayer: some View {
        if !away && glass {
            SwiftlyHeaderGlass(device: device, scrolled: scrolled, history: Self.glassHistory)
        }
    }

    /// The fixed part of a header that leaves: the same glass as every other header (blur and the design's tone, growing with
    /// the scroll) and the small title on it. Without the tone the eight stacked materials alone lift towards the top edge
    /// and read as a grey-white strip over dark content.
    private var compactBar: some View {
        let shown = Self.compactOpacity(scrolled: scrolled)
        return ZStack(alignment: .top) {
            SwiftlyHeaderGlass(device: device, scrolled: scrolled, history: Self.glassHistory)
            if let compact {
                SwiftlyHeaderCompactLabel(compact: compact)
                    .frame(height: SwiftlyTokens.Size.controlHeight)
                    .opacity(shown)
                    .allowsHitTesting(shown > 0.5)
                    .accessibilityHidden(shown < 0.5)
            }
        }
    }
}

extension SwiftlyPageHeader where Lead == EmptyView, Trail == EmptyView, Below == EmptyView {
    /// A tab header with only its title.
    public init(_ mode: SwiftlyHeaderMode = .tab, device: SwiftlyDevice = .current, scrolled: CGFloat = 0, away: Bool = false,
                compact: SwiftlyHeaderCompact? = nil, margin: CGFloat, @ViewBuilder title: () -> Title) {
        self.init(mode, device: device, scrolled: scrolled, away: away, compact: compact, leadingInset: margin,
                  trailingInset: margin, title: title, lead: { EmptyView() }, trail: { EmptyView() },
                  below: { EmptyView() })
    }
}

/// Values the header needs that no design token names yet.
public enum SwiftlyHeaderTheme {
    /// Room between the header's last row and the content under it.
    public static let bottom: CGFloat = 12
    /// How far a stacked pushed header follows the finger: past this the big title is far above the bar.
    public static let stackedTravel: CGFloat = 120
}

/// The small title, as text or as the switch button.
public struct SwiftlyHeaderCompactLabel: View {
    let compact: SwiftlyHeaderCompact

    public init(compact: SwiftlyHeaderCompact) { self.compact = compact }

    private var text: some View {
        compact.text
            .partText(SwiftlyTokens.TypeScale.headingCategory)
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .lineLimit(1)
    }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        if let onSwitch = compact.onSwitch {
            Button(action: onSwitch) {
                HStack(spacing: SwiftlyTokens.Spacing.xs) {
                    text
                    if let icon = compact.switchIcon {
                        icon.foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                    }
                }
                .padding(.horizontal, SwiftlyTokens.Spacing.md)
                .frame(height: SwiftlyTokens.Size.controlHeight)
                .contentShape(Rectangle())
            }
            .buttonStyle(SwiftlyHeaderPressStyle())
        } else {
            text
        }
    }
}

private struct SwiftlyHeaderPressStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .scaleEffect(SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedScale, pressed: pressed, reduceMotion: reduceMotion))
            .swiftlyMacLight(pressed: pressed)
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion),
                       value: pressed)
    }
}


/// The way back of a pushed page: a bare chevron glyph (no surface) in a 44 pt hit area, with the press scale.
/// The glyph and its spoken label come from the app (icon set, wording).
public struct SwiftlyBackButton: View {
    /// What the arrow stands on.
    public enum Surface: Sendable {
        /// The bare glyph on the page (subpages over a plain background).
        case bare
        /// The player's glass circle (`SwiftlyPlayerCloseButton`'s backing): over a hero picture, where a bare arrow
        /// drowns on bright frames. The hit area stays 44.
        case glass
    }

    private let glyph: Image
    private let label: Text
    private let surface: Surface
    private let perform: () -> Void

    public init(glyph: Image, label: Text, surface: Surface = .bare, perform: @escaping () -> Void) {
        self.glyph = glyph
        self.label = label
        self.surface = surface
        self.perform = perform
    }

    /// A page opened from a place in the sidebar (a bookmark) has no way back to draw: the sidebar is the way. Esc and ⌘[ stay.
    @Environment(\.swiftlyBackHidden) private var hidden

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
            .opacity(hidden ? 0 : 1)
            .allowsHitTesting(!hidden)
            .accessibilityHidden(hidden)
    }

    @ViewBuilder private var fixedHeightBody: some View {
        Button(action: perform) {
            // The chevron stands in the middle of its disc (`chevronOptical` is 0).
            SwiftlyHeaderGlyph(glyph, surface: surface, optical: surface == .glass ? -SwiftlyPending.chevronOptical : 0)
        }
        .buttonStyle(SwiftlyPressStyle())
        // The way back of every pushed page: without a label VoiceOver reads the symbol name.
        .accessibilityLabel(label)
        // Esc goes back (one layer, `EscapeLayers`), and ⌘[ as in Apple's own apps (hardware keyboard on iPad and Mac).
        .swiftlyEscapeLayer(perform)
        #if !os(tvOS)
        .background { Button("", action: perform).keyboardShortcut("[", modifiers: .command).opacity(0).accessibilityHidden(true) }
        #endif
    }
}

/// The bare glyph of a header button (the way back, the share arrow): no surface, the icon glyph size, in a 44 pt hit area.
/// One drawing for both sides of the bar, so the two arrows never drift apart in size or weight.
struct SwiftlyHeaderGlyph: View {
    private let glyph: Image
    private let surface: SwiftlyBackButton.Surface
    private let optical: CGFloat
    private let opticalY: CGFloat
    init(_ glyph: Image, surface: SwiftlyBackButton.Surface = .bare, optical: CGFloat = 0, opticalY: CGFloat = 0) {
        self.glyph = glyph
        self.surface = surface
        self.optical = optical
        self.opticalY = opticalY
    }
    /// Under the pointer (Mac, iPad with a trackpad): the disc lightens, as rows and chips do. The press style's own
    /// growth is 3 % of a 44 pt glyph, which nobody sees (Mac: no reaction on the way back and on share).
    @State private var over = false

    var body: some View {
        glyph
            .font(.system(size: SwiftlyPartsTheme.iconGlyph, weight: .semibold))
            .foregroundStyle(surface == .glass ? SwiftlyTokens.Colors.textOnGlass.color : SwiftlyTokens.Colors.textPrimary.color)
            .offset(x: optical, y: opticalY)
            .frame(width: SwiftlyTokens.Size.controlHeight, height: SwiftlyTokens.Size.controlHeight)
            .background {
                // The same 44 pt target; the glass circle is the player's 40 pt disc inside it.
                if surface == .glass {
                    Color.clear
                        .frame(width: SwiftlyTokens.Size.playerGlass, height: SwiftlyTokens.Size.playerGlass)
                        .swiftlyGlass(.knopf, in: Circle())
                }
                Circle().fill(SwiftlyTokens.Colors.baseWhite.color.opacity(over ? (surface == .glass ? SwiftlyTokens.State.headerHoverGlass : SwiftlyTokens.State.headerHover) : 0))
                    .frame(width: SwiftlyTokens.Size.playerGlass, height: SwiftlyTokens.Size.playerGlass)
            }
            .contentShape(Rectangle())
            #if os(iOS)
            .onHover { over = $0 }
            .swiftlyProofHover($over)
            .animation(SwiftlyMotion.hover, value: over)
            #endif
    }
}

#if !os(tvOS)
/// The share action on the right of a pushed header: the way back's twin (same bare glyph, hit area and press), but it
/// hands a link to the system share sheet. The glyph and its spoken label come from the app (icon set, wording).
public struct SwiftlyShareButton: View {
    private let url: URL
    private let subject: Text
    private let glyph: Image
    private let label: Text
    private let surface: SwiftlyBackButton.Surface

    public init(url: URL, subject: Text, glyph: Image, label: Text, surface: SwiftlyBackButton.Surface = .bare) {
        self.url = url
        self.subject = subject
        self.glyph = glyph
        self.label = label
        self.surface = surface
    }

    public var body: some View {
        // The share glyph's weight sits low (an open box under the arrow): on a disc it moves up to look centred.
        ShareLink(item: url, subject: subject) {
            SwiftlyHeaderGlyph(glyph, surface: surface, opticalY: surface == .glass ? -SwiftlyPending.shareOptical : 0)
        }
            .buttonStyle(SwiftlyPressStyle())
            .accessibilityLabel(label)
            .swiftlyFixedHeightType()
    }
}
#endif

public extension EnvironmentValues {
    /// Set on a page that is a place of its own (opened from the sidebar): its back arrow is not drawn.
    @Entry var swiftlyBackHidden = false
}
