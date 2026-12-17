import SwiftUI

// One page backdrop. Everything that sits behind a page's content and is not content: the title background (the header
// image colour with a long gradient, no hard edge), the top glow of the main pages and the
// support page, the cover background of a playing album, and the header veil that comes up on scroll.
//
// It is one part with modes. "I don't like the glow" is one edit of a number in `tokens-final.json` (`backdrop.*`,
// `blur.*`), regenerated, and it changes on every system. A page never builds its own backdrop and never writes a blur
// radius or a gradient stop. The edge veil itself is `SwiftlyEdgeBlur` / `SwiftlyBlurLayer` (EdgeBlur.swift), reused.

/// Which page the backdrop is for.
public enum SwiftlyBackdropMode: Sendable, Equatable {
    /// A film's page: the header picture's colour with a long gradient into the ground; no blurred picture.
    case movie
    /// A series' page: the same background as a film's.
    case series
    /// An album or the playing screen: the cover's colour, darkened and running out into the ground.
    case album
    /// A main page: the look's glow at the top edge, going up with the content.
    case home
    /// The support page: the same glow, measured from the sheet's own top.
    case support
    /// A failed page: the same top glow in the error colour at `glow.error`, instead of the look's.
    case error
    /// The header veil: real blur plus the dark tone, strength following the scroll.
    case header
}

public struct SwiftlyPageBackdrop<Colour: View>: View {
    private let mode: SwiftlyBackdropMode
    private let device: SwiftlyDevice
    private let since: CGFloat
    private let strength: Double
    private let history: Double?
    private let scrolled: CGFloat
    private let glow: SwiftlyBackdropGlow?
    private let tone: Color
    private let colour: Colour

    /// - since: `.movie` / `.series`: height of the header picture; the page tint runs out below it.
    /// - strength: `.header`: the veil's strength 0 to 1 (blur and tone); `.album`: the darkening's share.
    /// - history: `.header`: opacity of the plain tone laid over the veil; `nil`: none. With `veil: false` it is
    ///   the tone alone.
    /// - scrolled: `.home` / `.support`: how far the page has scrolled; the glow goes up with it.
    /// - glow: `.home` / `.support`: the look's tones and strength.
    /// - colour: `.movie` / `.series` / `.album`: the image colour (the page's own colour mesh or the cover's tone).
    ///   No blurred picture: the page is the picture's colour plus a gradient into the ground.
    public init(_ mode: SwiftlyBackdropMode, device: SwiftlyDevice = .current, since: CGFloat = 0,
                strength: Double = 1, history: Double? = nil, veil: Bool = true, scrolled: CGFloat = 0,
                glow: SwiftlyBackdropGlow? = nil, tone: Color = SwiftlyTokens.Colors.surfaceBase.color,
                @ViewBuilder colour: () -> Colour) {
        self.mode = mode
        self.device = device
        self.since = since
        self.strength = strength
        self.history = history
        self.veil = veil
        self.scrolled = scrolled
        self.glow = glow
        self.tone = tone
        self.colour = colour()
    }

    private let veil: Bool

    public var body: some View {
        switch mode {
        case .movie, .series: title
        case .album: album
        case .home, .support: glowLayer
        case .error: errorLayer
        case .header: header
        }
    }

    // MARK: Title background

    /// The image colour, running out into the page ground at `backdrop.title.run-out`; no blurred picture.
    private var title: some View {
        colour
            .frame(height: since + SwiftlyTokens.Backdrop.titleRunOut, alignment: .top)
            .clipped()
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    // MARK: Album

    /// The cover's colour, darkened at the top by `backdrop.album.darken` and running out into the ground below.
    private var album: some View {
        ZStack {
            colour
            LinearGradient(colors: [tone.opacity(SwiftlyTokens.Backdrop.albumDarken * strength), tone],
                           startPoint: .top, endPoint: .bottom)
        }
        .clipped()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    // MARK: Glow

    private var glowLayer: some View {
        SwiftlyBackdropGlowLayer(glow: glow ?? SwiftlyBackdropGlow(tone: .clear, strength: 0), device: device,
                                 scrolled: scrolled, anchoredToScreen: mode == .home)
    }

    private var errorLayer: some View {
        SwiftlyBackdropGlowLayer(glow: SwiftlyBackdropGlow(tone: SwiftlyTokens.Colors.stateError.color,
                                                           strength: Double(SwiftlyTokens.Glow.error)),
                                 device: device, scrolled: scrolled, anchoredToScreen: true)
    }

    // MARK: Header veil

    private var header: some View {
        // Every device gets the glass veil (element-04); the Mac picks `head-fade-large` itself.
        if device == .mac { return AnyView(SwiftlyEdgeBlur(.top, strength: strength, tone: tone)) }
        return AnyView(touchHeader)
    }

    private var touchHeader: some View {
        ZStack {
            if veil { SwiftlyEdgeBlur(.top, strength: strength, tone: tone, mode: device == .tv ? .large : nil) }
            // The plain tone only where there is no blur (mood pages); over the blur it was a second dark band (
            // "nach ganz oben hin ... ganz schwarz"): the header is the edge blur alone, the same for both apps.
            if let history, !veil {
                Color.clear
                    .overlay(alignment: .top) {
                        LinearGradient(stops: SwiftlyEdgeFade.gradientStops(.top, tone: tone),
                                       startPoint: .top, endPoint: .bottom)
                            .frame(height: SwiftlyEdgeFade.height(.top))
                    }
                    .opacity(history)
            }
        }
        .ignoresSafeArea(edges: .top)
        .allowsHitTesting(false)
    }
}

extension SwiftlyPageBackdrop where Colour == EmptyView {
    /// Modes that draw no picture: `.home`, `.support`, `.header`.
    public init(_ mode: SwiftlyBackdropMode, device: SwiftlyDevice = .current, strength: Double = 1,
                history: Double? = nil, veil: Bool = true, scrolled: CGFloat = 0, glow: SwiftlyBackdropGlow? = nil,
                tone: Color = SwiftlyTokens.Colors.surfaceBase.color) {
        self.init(mode, device: device, strength: strength, history: history, veil: veil, scrolled: scrolled,
                  glow: glow, tone: tone, colour: { EmptyView() })
    }
}

extension SwiftlyBackdropMode {
    /// The header veil's strength for a scroll distance: full after `backdrop.header.full-scroll` points.
    public static func headerStrength(scrolled: CGFloat) -> Double {
        Double(min(max(scrolled / SwiftlyTokens.Backdrop.headerFullScroll, 0), 1))
    }

    /// Opacity of the tone under the veil for a veil strength: `backdrop.header.history-base` at rest, 1 at full.
    public static func headerHistory(strength: Double) -> Double {
        let base = Double(SwiftlyTokens.Backdrop.headerHistoryBase)
        return base + (1 - base) * strength
    }
}

// MARK: - Glow

/// The look's tones for the top glow. The look itself lives in the app; the part gets its colours and strength.
public struct SwiftlyBackdropGlow {
    public var tone: Color
    /// The faint second tone, reaching to one side; `nil`: one tone.
    public var tint: Color?
    /// 0 to 1; 0 draws nothing.
    public var strength: Double

    public init(tone: Color, tint: Color? = nil, strength: Double) {
        self.tone = tone
        self.tint = tint
        self.strength = strength
    }
}

/// A plain elliptical gradient, drawn once: no real-time blur, no mask. Anchored to the screen's top (or to its own top)
/// and moving up with the scroll, so it starts behind the status bar whatever the view it hangs on.
struct SwiftlyBackdropGlowLayer: View {
    let glow: SwiftlyBackdropGlow
    let device: SwiftlyDevice
    let scrolled: CGFloat
    let anchoredToScreen: Bool
    @Environment(\.swiftlyGlobalScale) private var scale

    var body: some View {
        GeometryReader { geometry in
            // The art depends on the colours and the width only; it is `Equatable`, so a scroll step or a move of the
            // whole page (player sheet) does not rebuild its gradients.
            GlowArt(glow: glow, device: device, width: geometry.size.width)
                .equatable()
        }
        .frame(height: 0, alignment: .top)
        .frame(maxHeight: .infinity, alignment: .top)
        // The position is read in the effect (it runs without this body), not in the body: the glow moves with the
        // screen and the scroll, the body stays out of it.
        .visualEffect { [anchoredToScreen, scrolled, scale] content, proxy in
            let minY = proxy.frame(in: .global).minY
            // `.global` is in the scaled picture's coordinates, the offset in layout's (`swiftlyGlobalScale`).
            return content.offset(y: -(anchoredToScreen ? minY / scale : 0) - scrolled)
        }
        .opacity(glow.strength > 0 ? 1 : 0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct GlowArt: View, Equatable {
    let glow: SwiftlyBackdropGlow
    let device: SwiftlyDevice
    let width: CGFloat

    nonisolated static func == (a: Self, b: Self) -> Bool {
        a.width == b.width && a.device == b.device && a.glow.strength == b.glow.strength
            && a.glow.tone == b.glow.tone && a.glow.tint == b.glow.tint
    }

    var body: some View {
        // Never deeper than the TV's reach: grown with the width alone it ran 620 pt down an iPad in landscape, more than
        // half the screen, and read as the strong glow („der scheint hier ein bisschen zu doll … too much“).
        // Phones (at most 232 pt) are not touched; the iPad keeps about the phone's share of the screen.
        let reach = device == .tv
            ? SwiftlyTokens.Backdrop.glowReachTv
            : min(max(width, SwiftlyTokens.Backdrop.glowReachMinWidth) * SwiftlyTokens.Backdrop.glowReach,
                  SwiftlyTokens.Backdrop.glowReachTv)
        ZStack(alignment: .top) {
            if let tint = glow.tint {
                EllipticalGradient(stops: Self.stops(SwiftlyTokens.Backdrop.glowTint, color: tint, strength: glow.strength),
                                   center: .topTrailing, startRadiusFraction: 0,
                                   endRadiusFraction: SwiftlyTokens.Backdrop.glowTintRadius)
            }
            EllipticalGradient(stops: Self.stops(SwiftlyTokens.Backdrop.glowMain, color: glow.tone, strength: glow.strength),
                               center: .top, startRadiusFraction: 0,
                               endRadiusFraction: SwiftlyTokens.Backdrop.glowMainRadius)
        }
        // The ellipse ends at half the frame: a frame twice the reach ends it at the reach. Wider than the screen,
        // so the corners keep a little of it.
        .frame(width: width * SwiftlyTokens.Backdrop.glowWidth, height: reach * 2)
        .frame(width: width, alignment: .center)
    }

    private static func stops(_ curve: [BackdropStop], color: Color, strength: Double) -> [Gradient.Stop] {
        curve.map { .init(color: color.opacity(strength * $0.alpha), location: $0.at) }
    }
}

// MARK: - Fades

/// The fade curves of the backdrop tokens as gradients and masks.
public enum SwiftlyBackdropCurve {
    /// A curve as a gradient of `.black` (for masks) by its alpha.
    public static func gradient(_ stops: [BackdropStop], from: UnitPoint, to: UnitPoint) -> LinearGradient {
        LinearGradient(stops: stops.map { .init(color: .black.opacity($0.alpha), location: $0.at) },
                       startPoint: from, endPoint: to)
    }
}

/// How a picture that sits at one side of a page fades into the page.
public enum SwiftlyBackdropFade: Sendable {
    /// A picture on the right of a detail page (Mac, TV): out to the left and down.
    case side
    /// The header picture of the wide title page (iPad): out to the left and downward.
    case hero
}

extension View {
    /// Fades a picture into the page with the tokens' curves, as a **mask**, not a paint-over: what lies behind shows
    /// through, whatever its colour.
    public func swiftlyBackdropFade(_ fade: SwiftlyBackdropFade) -> some View {
        switch fade {
        case .side:
            AnyView(mask { SwiftlyBackdropCurve.gradient(SwiftlyTokens.Backdrop.sideAcross, from: .leading, to: .trailing) }
                .mask { SwiftlyBackdropCurve.gradient(SwiftlyTokens.Backdrop.sideDown, from: .top, to: .bottom) })
        case .hero:
            AnyView(mask { SwiftlyBackdropCurve.gradient(SwiftlyTokens.Backdrop.heroAcross, from: .leading, to: .trailing) }
                .mask { SwiftlyBackdropCurve.gradient(SwiftlyTokens.Backdrop.heroUp, from: .bottom, to: .top) })
        }
    }

    /// Content that fades under a subpage header by the `backdrop.header.under` curve.
    public func swiftlyFadeUnderHeader() -> some View {
        mask {
            VStack(spacing: 0) {
                SwiftlyBackdropCurve.gradient(SwiftlyTokens.Backdrop.headerUnder, from: .top, to: .bottom)
                    .frame(height: SwiftlyTokens.Backdrop.headerUnderHeight)
                Color.black
            }
            .ignoresSafeArea()
        }
    }
}

// MARK: - Error glow owner

private struct PageOwnsErrorGlowKey: EnvironmentKey { static let defaultValue = false }

extension EnvironmentValues {
    /// `true` inside a page frame that already draws the error glow at its top (`.error` backdrop); a status page then
    /// does not lay a second one over it.
    public var swiftlyPageOwnsErrorGlow: Bool {
        get { self[PageOwnsErrorGlowKey.self] }
        set { self[PageOwnsErrorGlowKey.self] = newValue }
    }
}
