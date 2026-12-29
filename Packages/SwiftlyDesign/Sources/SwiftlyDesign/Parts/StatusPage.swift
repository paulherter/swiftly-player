import SwiftUI

// One status family. "Nothing here", "it failed", "no connection" and "one moment" are written once: symbol, one short
// line, at most one sentence, always a way out. A platform or a place never gets its own copy; it picks a mode, a
// placement and (rarely) a size. The words come from the caller (the core's `Trouble.copy`, the page's own text).

/// What the page says.
public enum SwiftlyStatusMode: Sendable, Equatable {
    /// Nothing to show (empty list, filter without hits, nothing requested yet).
    case empty
    /// Something failed (server did not answer, token refused, a player error).
    case error
    /// There is no connection; the symbol rests quieter than on an error.
    case offline
    /// One moment: a ring instead of the symbol.
    case loading
}

/// Where it stands.
public enum SwiftlyStatusPlacement: Sendable, Equatable {
    /// The whole page: centred in the room it gets (iPhone landscape lays the symbol beside the words).
    case page
    /// A section within a page whose header already stands there: no disc, no second page start.
    case inline
    /// A card with a cause: a plate, what it is about, the sentence below.
    case card
}

/// How big. `nil` in the page means the device's own size (`SwiftlyStatusSize.platform`).
public enum SwiftlyStatusSize: Sendable, Equatable {
    case phone, tablet, desktop, tv

    public static var platform: SwiftlyStatusSize {
        #if os(tvOS)
        .tv
        #elseif os(macOS)
        .desktop
        #elseif canImport(UIKit)
        UIDevice.current.userInterfaceIdiom.padLike ? .tablet : .phone
        #else
        .phone
        #endif
    }
}

/// One way out: a button under the words.
public struct SwiftlyStatusAction {
    public var title: Text
    public var glyph: Image?
    public var perform: () -> Void

    public init(_ title: Text, glyph: Image? = nil, perform: @escaping () -> Void) {
        self.title = title
        self.glyph = glyph
        self.perform = perform
    }
}

/// The colours that follow the app's look. The defaults are the design tokens; the app passes its own.
public struct SwiftlyStatusLook: Sendable {
    public var title: Color
    public var text: Color
    /// The quieter tone of a short hint within a page (nothing here).
    public var textQuiet: Color
    public var symbol: Color
    public var symbolQuiet: Color
    public var disc: Color
    /// The square plate of a problem card.
    public var plate: Color
    public var card: Color
    public var accent: Color
    public var button: SwiftlyButtonLook
    public var typeface: SwiftlyTypeface?

    public init(title: Color = SwiftlyTokens.Colors.textPrimary.color,
                text: Color = SwiftlyTokens.Colors.textSecondary.color,
                textQuiet: Color = SwiftlyTokens.Colors.textTertiary.color,
                symbol: Color = SwiftlyTokens.Colors.textPrimary.color,
                symbolQuiet: Color = SwiftlyTokens.Colors.textSecondary.color,
                disc: Color = SwiftlyTokens.Colors.surfaceControl.color,
                plate: Color = SwiftlyTokens.Colors.surfaceControl.color,
                card: Color = SwiftlyTokens.Colors.surfaceControl.color,
                accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                button: SwiftlyButtonLook = .tokens,
                typeface: SwiftlyTypeface? = nil) {
        self.title = title
        self.text = text
        self.textQuiet = textQuiet
        self.symbol = symbol
        self.symbolQuiet = symbolQuiet
        self.disc = disc
        self.plate = plate
        self.card = card
        self.accent = accent
        self.button = button
        self.typeface = typeface
    }

    public static let tokens = SwiftlyStatusLook()
}

// MARK: - Rules (pure, so a test can read them)

/// The numbers of one size, all from the tokens (the TV set is the phone set times `tvScale`).
struct SwiftlyStatusMetrics: Equatable {
    var disc: CGFloat
    var symbol: CGFloat
    var title: TypeToken
    var text: TypeToken
    var textWidth: CGFloat
    var discGap: CGFloat
    var titleGap: CGFloat
    var actionGap: CGFloat
    var quietGap: CGFloat
    var side: CGFloat
    var spinner: CGFloat
    var button: SwiftlyButtonSize

    static func of(_ size: SwiftlyStatusSize) -> SwiftlyStatusMetrics {
        let phone = SwiftlyStatusMetrics(
            disc: SwiftlyTokens.Size.stateDisc, symbol: SwiftlyPartsTheme.statusSymbol,
            title: SwiftlyTokens.TypeScale.headingState, text: SwiftlyTokens.TypeScale.bodyDefault,
            textWidth: SwiftlyPartsTheme.statusTextWidth, discGap: SwiftlyTokens.Spacing.blockGap,
            titleGap: SwiftlyTokens.Spacing.sm, actionGap: SwiftlyTokens.Spacing.xl, quietGap: SwiftlyTokens.Spacing.lg,
            side: SwiftlyTokens.Spacing.pageWide, spinner: SwiftlyPartsTheme.spinner * 2, button: .regular)
        switch size {
        case .phone:
            return phone
        case .tablet:
            var m = phone
            m.textWidth = SwiftlyPartsTheme.statusTextWidthWide
            return m
        case .desktop:
            var m = phone
            m.button = .compact
            return m
        case .tv:
            let k = SwiftlyPartsTheme.tvScale
            return SwiftlyStatusMetrics(
                disc: phone.disc * k, symbol: phone.symbol * k, title: phone.title.scaled(k), text: phone.text.scaled(k),
                textWidth: phone.textWidth * k, discGap: phone.discGap * k, titleGap: phone.titleGap * k,
                actionGap: phone.actionGap * k, quietGap: phone.quietGap * k, side: phone.side * k,
                spinner: phone.spinner * k, button: .large)
        }
    }

    /// The symbol's colour: an offline page rests quieter than an error or an empty one.
    static func symbolIsQuiet(_ mode: SwiftlyStatusMode) -> Bool { mode == .offline }
}

extension TypeToken {
    func scaled(_ k: CGFloat) -> TypeToken {
        TypeToken(size: size * k, weight: weight, tracking: tracking * k, lineHeight: lineHeight * k)
    }
}

// MARK: - The page

public struct SwiftlyStatusPage: View {
    public var mode: SwiftlyStatusMode
    public var placement: SwiftlyStatusPlacement
    public var size: SwiftlyStatusSize?
    public var symbol: Image?
    public var title: Text?
    public var text: Text?
    /// A retry is on its way: the symbol breathes, the main button waits instead of vanishing.
    public var busy: Bool
    public var primary: SwiftlyStatusAction?
    /// The calm way out as a secondary button (the package's `.secondary` style): where a page has one plain action
    /// that should neither shout (primary) nor hide as a link (quiet), like "Aktualisieren" on an empty guide.
    public var secondary: SwiftlyStatusAction?
    public var quiet: SwiftlyStatusAction?
    public var look: SwiftlyStatusLook
    /// Inline only: space above (`nil` is the standard room under a section's header).
    public var top: CGFloat?

    #if os(iOS)
    @Environment(\.verticalSizeClass) private var vertical
    #endif
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyStatusButtonsBeside) private var beside
    #if os(tvOS)
    @Namespace private var actions
    @Environment(\.swiftlyStatusTakesFocus) private var takesFocus
    @FocusState private var landed: SwiftlyButtonMode?
    #endif

    public init(_ mode: SwiftlyStatusMode, placement: SwiftlyStatusPlacement = .page, size: SwiftlyStatusSize? = nil,
                symbol: Image? = nil, title: Text? = nil, text: Text? = nil, busy: Bool = false,
                primary: SwiftlyStatusAction? = nil, secondary: SwiftlyStatusAction? = nil, quiet: SwiftlyStatusAction? = nil,
                look: SwiftlyStatusLook = .tokens, top: CGFloat? = nil) {
        self.top = top
        self.mode = mode
        self.placement = placement
        self.size = size
        self.symbol = symbol
        self.title = title
        self.text = text
        self.busy = busy
        self.primary = primary
        self.secondary = secondary
        self.quiet = quiet
        self.look = look
    }

    private var m: SwiftlyStatusMetrics { .of(size ?? .platform) }
    private var textColor: Color { placement == .inline && mode == .empty ? look.textQuiet : look.text }
    private var symbolColor: Color { SwiftlyStatusMetrics.symbolIsQuiet(mode) ? look.symbolQuiet : look.symbol }

    public var body: some View {
        Group {
            switch placement {
            case .page: page
            case .inline: inline
            case .card: card
            }
        }
        .environment(\.swiftlyTypeface, look.typeface ?? SwiftlyTypeface.onest)
    }

    // MARK: Parts

    @ViewBuilder private func mark(_ side: CGFloat, symbolSize: CGFloat) -> some View {
        if mode == .loading {
            SwiftlySpinner(color: symbolColor, diameter: m.spinner)
        } else if let symbol {
            symbol.font(.system(size: symbolSize)).foregroundStyle(symbolColor)
                .frame(width: side, height: side)
                .swiftlyBreathing(busy, low: SwiftlyPartsTheme.statusBusy)
                .accessibilityHidden(true)
        }
    }

    @ViewBuilder private var disc: some View {
        if mode == .loading || symbol != nil {
            ZStack {
                if mode != .loading { Circle().fill(look.disc).frame(width: m.disc, height: m.disc) }
                mark(m.disc, symbolSize: m.symbol)
            }
        }
    }

    @ViewBuilder private func words(alignment: HorizontalAlignment, textAlignment: TextAlignment, titleToken: TypeToken,
                                    hugs: Bool = false) -> some View {
        VStack(alignment: alignment, spacing: m.titleGap) {
            if let title {
                title.partText(titleToken).foregroundStyle(look.title)
                    .multilineTextAlignment(textAlignment).accessibilityAddTraits(.isHeader)
            }
            if let text {
                text.partText(m.text).foregroundStyle(textColor).multilineTextAlignment(textAlignment)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: hugs ? nil : m.textWidth)
    }

    private var hasButtons: Bool { primary != nil || secondary != nil || quiet != nil }

    @ViewBuilder private var buttons: some View {
        if hasButtons {
            let row = beside ? AnyLayout(HStackLayout(spacing: SwiftlyTokens.Spacing.md)) : AnyLayout(VStackLayout(spacing: m.quietGap))
            row {
                if let primary { button(primary, mode: .primary) }
                if let secondary { button(secondary, mode: .secondary) }
                if let quiet { button(quiet, mode: .quiet) }
            }
        }
    }

    private func button(_ action: SwiftlyStatusAction, mode: SwiftlyButtonMode) -> some View {
        let isQuiet = mode == .quiet
        let style = SwiftlyButtonStyle(mode, size: m.button, stretches: false, tinted: isQuiet,
                                       look: look.button, typeface: look.typeface)
        return Button(action: action.perform) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                if let glyph = action.glyph, !isQuiet { glyph.accessibilityHidden(true) }
                action.title
            }
        }
        .buttonStyle(style)
        .multilineTextAlignment(.center)
        .fixedSize(horizontal: false, vertical: true)
        .disabled(busy && !isQuiet)
        #if os(tvOS)
        .prefersDefaultFocus(!isQuiet, in: actions)
        .focused($landed, equals: mode)
        #endif
    }

    // MARK: Placements

    /// Phone landscape: between the symbol and the words beside it.
    private static let besideGap = SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.xs

    @ViewBuilder private var page: some View {
        let content = Group {
            #if os(iOS)
            if vertical == .compact && (size ?? .platform) == .phone {
                // The spacers take the room like the upright page's: without them the row kept its natural height and stuck to
                // the top of a top-aligned parent (the player). The words hug their text, so symbol, words and buttons are
                // centred as one block and share the leading edge.
                VStack(spacing: 0) {
                    Spacer(minLength: 0)
                    HStack(spacing: Self.besideGap) {
                        disc
                        VStack(alignment: .leading, spacing: m.titleGap) {
                            words(alignment: .leading, textAlignment: .leading, titleToken: SwiftlyTokens.TypeScale.headingState,
                                  hugs: true)
                            if hasButtons { buttons.padding(.top, SwiftlyTokens.Spacing.sm) }
                        }
                    }
                    .frame(maxWidth: m.disc + Self.besideGap + m.textWidth)
                    Spacer(minLength: 0)
                }
            } else { stacked }
            #else
            stacked
            #endif
        }
        // Natural height (centred when the room is larger); scrolls only when words and buttons outgrow a bounded room
        // (XXXL text, phone landscape). In an unbounded parent (inside a ScrollView) the first branch always fits.
        ViewThatFits(in: .vertical) {
            content
                .frame(maxWidth: .infinity)
                .padding(.horizontal, m.side)
            ScrollView {
                content
                    .frame(maxWidth: .infinity)
                    .padding(.horizontal, m.side)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
            // A failed page rests on a faint red ground (`glow.error`); offline and empty keep the plain ground.
            .background { errorGround }
            .transition(reduceMotion ? .opacity : .opacity.combined(with: .scale(scale: SwiftlyPartsTheme.statusEntryScale)))
            #if os(tvOS)
            .focusScope(actions)
            .task {
                guard takesFocus, hasButtons else { return }
                let first: SwiftlyButtonMode = primary != nil ? .primary : secondary != nil ? .secondary : .quiet
                await swiftlyTakeFocus(free: { landed == nil }) { landed = first }
            }
            #endif
    }

    @Environment(\.swiftlyPageOwnsErrorGlow) private var pageOwnsErrorGlow

    @ViewBuilder private var errorGround: some View {
        if mode == .error && !pageOwnsErrorGlow {
            SwiftlyPageBackdrop(.error)
                .ignoresSafeArea(edges: .top)
        }
    }

    private var stacked: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            disc.padding(.bottom, (title == nil && text == nil) ? 0 : m.discGap)
            words(alignment: .center, textAlignment: .center, titleToken: m.title)
            buttons.padding(.top, (hasButtons) ? m.actionGap : 0)
            Spacer(minLength: 0)
        }
    }

    private var inline: some View {
        VStack(spacing: 0) {
            if mode == .loading {
                SwiftlySpinner(color: symbolColor, diameter: SwiftlyPartsTheme.spinner)
            } else if symbol != nil {
                mark(SwiftlyPartsTheme.statusSymbolInline, symbolSize: SwiftlyPartsTheme.statusSymbolInline)
                    .padding(.bottom, SwiftlyTokens.Spacing.md)
            }
            words(alignment: .center, textAlignment: .center, titleToken: SwiftlyTokens.TypeScale.headingStateInline)
            buttons.padding(.top, (hasButtons) ? SwiftlyTokens.Spacing.sm : 0)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, top ?? SwiftlyPartsTheme.statusInlineTop)
    }

    private var card: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            HStack(spacing: SwiftlyTokens.Spacing.md + 2) {
                if let symbol {
                    symbol.font(.system(size: SwiftlyPartsTheme.statusPlateSymbol)).foregroundStyle(look.symbolQuiet)
                        .frame(width: SwiftlyPartsTheme.statusPlate, height: SwiftlyPartsTheme.statusPlate)
                        .background(look.plate, in: RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous))
                        .accessibilityHidden(true)
                }
                if let title {
                    title.partText(SwiftlyTokens.TypeScale.headingStateInline).foregroundStyle(look.title)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
            }
            if let text {
                text.partText(m.text).foregroundStyle(look.text).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(SwiftlyTokens.Spacing.lg)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(look.card, in: RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}

extension EnvironmentValues {
    /// A wide page has room for two buttons next to each other. Off by default: they stand under each other.
    @Entry public var swiftlyStatusButtonsBeside: Bool = false
}

#if os(tvOS)
extension EnvironmentValues {
    /// A status page that is all there is on the screen takes the focus for its first button. Off by default: a page inside
    /// a tab must not pull the focus out of the tab bar.
    @Entry public var swiftlyStatusTakesFocus: Bool = false
}

/// Takes the focus for a view that fades in. A view at opacity 0 cannot be focused, and the focus engine does not look again
/// once it is visible: the page then stands there with nothing marked (F-345). So it asks a few times, until the focus is there.
@MainActor public func swiftlyTakeFocus(free: () -> Bool, _ take: () -> Void) async {
    for pause in [0, 100, 200, 300, 400, 500] {
        try? await Task.sleep(for: .milliseconds(pause))
        guard !Task.isCancelled, free() else { return }
        take()
    }
}
#endif
