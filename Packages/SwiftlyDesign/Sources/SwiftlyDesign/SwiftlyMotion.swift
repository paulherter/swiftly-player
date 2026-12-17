import SwiftUI

/// The one motion namespace. Rules: interruptible springs only (grabbing mid-flight keeps the
/// value on screen and its velocity), transform and opacity only, and every movement has a
/// reduced-motion fallback (short opacity change, no travel).
///
/// **One table.** Every named role maps to its token in `token(for:)`; the shortcuts below (`quick`, `standard`, …) and the
/// app's aliases (`Theme.reveal`, `Motion.sheet`, …) are read from it, so a role has exactly one spring.
public enum SwiftlyMotion {
    /// The named motion roles. A call site names the role, never a duration or a curve.
    public enum Role: CaseIterable, Sendable {
        /// Feedback under the finger.
        case instant, quick, toggle, press
        /// Content that changes in place.
        case select, leap, standard, section
        /// Surfaces that arrive: a panel or sheet from below (`emphasized`), something that lands, the package sheet.
        case emphasized, emphasizedLand, sheet
        /// Springs with a slight overshoot or a scale entrance.
        case pop, menu, pressPop
    }

    /// The one role table.
    public static func token(for role: Role) -> MotionToken {
        typealias M = SwiftlyTokens.Motion
        switch role {
        case .instant: return M.instant
        case .quick: return M.quick
        case .toggle: return M.toggle
        case .press: return M.press
        case .select: return M.select
        case .leap: return M.leap
        case .standard: return M.standard
        case .section: return M.section
        case .emphasized: return M.emphasized
        case .emphasizedLand: return M.emphasizedLand
        case .sheet: return M.sheet
        case .pop: return M.spring
        case .menu: return M.menu
        case .pressPop: return SwiftlyTokens.Motion.pressPop
        }
    }

    /// A role as its spring; `exit` takes the role's leaving response where it has one.
    public static func animation(_ role: Role, exit: Bool = false) -> Animation {
        spring(token(for: role), exit: exit)
    }

    /// A role with the app's Reduce Motion fallback: the short ease-out fade (`reducedFade`), never a spring.
    public static func animation(_ role: Role, reduceMotion: Bool) -> Animation {
        reduceMotion ? reducedFade : animation(role)
    }

    /// Spring for a token. Damping 1 settles without overshoot.
    public static func spring(_ token: MotionToken, exit: Bool = false) -> Animation {
        .spring(response: max(exit ? (token.exitResponse ?? token.response) : token.response, 0.001),
                dampingFraction: token.damping)
    }

    public static let instant = animation(.instant)
    public static let quick = animation(.quick)
    public static let toggle = animation(.toggle)
    public static let select = animation(.select)
    public static let standard = animation(.standard)
    public static let leap = animation(.leap)
    public static let section = animation(.section)
    /// Slight overshoot; no part uses it since the switch and segmented thumb settle without one.
    public static let pop = animation(.pop)
    public static let menu = animation(.menu)
    /// The long-press preview lifting (pending token, see `TokensPending.swift`).
    public static let pressPop = animation(.pressPop)
    public static let sheet = animation(.sheet)
    public static let sheetExit = animation(.sheet, exit: true)
    public static let press = animation(.press)
    /// Replaces every movement of the package parts when Reduce Motion is on.
    public static let reduced = spring(SwiftlyTokens.Motion.reduced)
    /// Replaces every movement of the app's role aliases when Reduce Motion is on: an ease-out fade of the `reduced`
    /// token's 0.14 s, never a spring (Apple swaps motion for a short cross-fade, not for stillness).
    public static let reducedFade: Animation = {
        let c = SwiftlyPending.curveEaseOut
        return .timingCurve(c.x1, c.y1, c.x2, c.y2, duration: SwiftlyTokens.Motion.reduced.response)
    }()

    // Movements that are not springs, each named once.
    /// A bar that follows a value: a linear glide of the standard role's length, so it never brakes on an update.
    public static let glide: Animation = .linear(duration: SwiftlyTokens.Motion.standard.response)
    /// The breathing of a loading placeholder (one `skeleton` length each way, endless).
    public static let breath: Animation = .easeInOut(duration: SwiftlyTokens.Motion.skeleton.response).repeatForever(autoreverses: true)
    /// A slow colour wash between an image's tones (`glowFade`).
    public static let crossfade: Animation = .smooth(duration: SwiftlyTokens.Motion.glowFade.response)

    /// Picks the animation for the current Reduce Motion setting.
    public static func resolve(_ animation: Animation, reduceMotion: Bool) -> Animation {
        reduceMotion ? reduced : animation
    }

    /// Press scale for the current Reduce Motion setting: no scale at all when it is on (opacity/colour feedback stays).
    public static func pressScale(_ scale: CGFloat, pressed: Bool, reduceMotion: Bool) -> CGFloat {
        pressed && !reduceMotion ? scale : 1
    }

    /// Opacity + scale-from-0.95 entrance for popovers and menus (never from 0); plain fade when reduced.
    public static func appear(reduceMotion: Bool, anchor: UnitPoint = .center) -> AnyTransition {
        if reduceMotion { return .opacity }
        return .scale(scale: (SwiftlyTokens.Motion.menu.scale ?? 1), anchor: anchor).combined(with: .opacity)
    }

    /// Bottom edge slide for sheets; plain fade when reduced.
    public static func slideFromBottom(reduceMotion: Bool) -> AnyTransition {
        reduceMotion ? .opacity : .move(edge: .bottom)
    }
}

#if os(iOS)
private struct SwiftlyHoverGrow: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovering = false

    func body(content: Content) -> some View {
        content
            .scaleEffect(hovering && !reduceMotion ? SwiftlyTileTheme.padHoverScale : 1)
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion), value: hovering)
            .onHover { hovering = $0 }
            .swiftlyProofHover($hovering)
            // The system draws no second effect over this one.
            .hoverEffectDisabled()
    }
}
#endif

extension View {
    /// Proof hook (DEBUG): `SWIFTLY_PROOF_HOVER="x,y,seconds"` treats that window point as the pointer's place from so many
    /// seconds after launch, so a window capture shows the hover look without a pointer being moved on the screen.
    @ViewBuilder func swiftlyProofHover(_ hovering: Binding<Bool>) -> some View {
        #if DEBUG && os(iOS)
        if let spec = SwiftlyProofHover.spec { modifier(SwiftlyProofHover(hovering: hovering, point: spec.point, after: spec.after)) } else { self }
        #else
        self
        #endif
    }
}

#if DEBUG && os(iOS)
private struct SwiftlyProofHover: ViewModifier {
    static let start = Date()
    static let spec: (point: CGPoint, after: Double)? = {
        guard let raw = ProcessInfo.processInfo.environment["SWIFTLY_PROOF_HOVER"] else { return nil }
        let parts = raw.split(separator: ",").compactMap { Double($0) }
        guard parts.count == 3 else { return nil }
        _ = start
        return (CGPoint(x: parts[0], y: parts[1]), parts[2])
    }()

    @Binding var hovering: Bool
    let point: CGPoint
    let after: Double
    @State private var frame = CGRect.zero

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frame = $0 }
            .task {
                try? await Task.sleep(for: .seconds(max(0, after - Date().timeIntervalSince(Self.start))))
                if frame.contains(point) {
                    print("SwiftlyProofHover: over \(frame.integral)")
                    hovering = true
                }
            }
    }
}
#endif

private struct SwiftlyAnimationModifier<V: Equatable>: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let animation: Animation
    let value: V
    func body(content: Content) -> some View {
        content.animation(SwiftlyMotion.resolve(animation, reduceMotion: reduceMotion), value: value)
    }
}

extension View {
    /// **Pointer feedback of every press style**: the system highlight under a trackpad or mouse on iPad. Touch never
    /// hovers and other platforms have no such effect, so a phone is untouched.
    @ViewBuilder
    public func swiftlyPointer(_ on: Bool = true) -> some View {
        #if os(iOS)
        // The Mac idiom ("Optimize for Mac") draws no pointer effect, so there the same wash is drawn by hand.
        if on { if ProcessInfo.processInfo.isMacCatalystApp { modifier(MacHoverWash()) } else { hoverEffect(.highlight) } } else { self }
        #else
        self
        #endif
    }

    /// **The one pointer effect of a tile or card on iPad and Mac**: the whole view (picture and caption together) grows
    /// once, a little, evenly from its middle (Mac: „als würden die Sachen nach unten hin größer werden und nicht
    /// insgesamt größer“; it grew from its top edge). A rail gives it the room (`swiftlyRailHoverRoom`).
    /// No system highlight on top (that was the grey wash). Touch never hovers, other platforms are untouched.
    @ViewBuilder
    public func swiftlyHoverGrow() -> some View {
        #if os(iOS)
        modifier(SwiftlyHoverGrow())
        #else
        self
        #endif
    }

    /// `.animation(_:value:)` with the Reduce Motion fallback built in.
    public func swiftlyAnimation<V: Equatable>(_ animation: Animation = SwiftlyMotion.standard, value: V) -> some View {
        modifier(SwiftlyAnimationModifier(animation: animation, value: value))
    }
}

/// Press feedback: scale down at once on touch-down, spring back on release. Scale only (transform).
/// Under Reduce Motion there is no scale; only the colour/opacity feedback of the label remains.
public struct SwiftlyPressStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// `wide`: a full-width surface (a list row, a wide card), which gives less than a tile so its edges barely move.
    public enum Kind: Sendable { case standard, wide, mini, glyph, glass }
    private let kind: Kind
    private let onDown: (() -> Void)?

    /// `onDown` runs once when the finger goes down (not on release), e.g. to start a prefetch a moment before a page opens.
    public init(_ kind: Kind = .standard, onDown: (() -> Void)? = nil) { self.kind = kind; self.onDown = onDown }

    private var pressedScale: CGFloat {
        switch kind {
        case .standard: SwiftlyTokens.State.pressedScale
        case .wide: SwiftlyTokens.State.pressedScaleWide
        case .mini: SwiftlyTokens.State.pressedMini
        case .glyph: SwiftlyTokens.State.pressedGlyph
        case .glass: SwiftlyTokens.State.pressedGlass
        }
    }

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(SwiftlyMotion.pressScale(pressedScale, pressed: configuration.isPressed, reduceMotion: reduceMotion))
            .animation(configuration.isPressed ? SwiftlyMotion.instant : SwiftlyMotion.press, value: configuration.isPressed)
            .onChange(of: configuration.isPressed) { _, down in if down { onDown?() } }
            .modifier(PointerEffect(grows: kind == .standard))
    }
}

/// Standard press surfaces (tiles, cards) grow once under a pointer; small glyphs, rows and glass keep the system highlight.
private struct PointerEffect: ViewModifier {
    let grows: Bool
    @ViewBuilder func body(content: Content) -> some View {
        if grows { content.swiftlyHoverGrow() } else { content.swiftlyPointer() }
    }
}

extension View {
    /// **A rail leaves room for the tile growing under the pointer.** A horizontal scroll view cuts at its own top and
    /// bottom edge, so the grown tile lost the bottom of its caption (Mac: „unten ist dann die Zahl, zum
    /// Beispiel 2026 … abgeschnitten, wenn man drüber hovert“). The rail cuts a little above and below itself instead;
    /// left and right it cuts where it did.
    @ViewBuilder
    public func swiftlyRailHoverRoom() -> some View {
        #if os(iOS)
        scrollClipDisabled().modifier(RailClip())
        #else
        self
        #endif
    }
}

#if os(iOS)
/// Width the system keeps at the right edge that the rails run under (the closed iPhone Duo's status column, which stands
/// on a veil): the clip grows by this much to the right. 0 on every other screen.
private struct RailTrailingRoomKey: EnvironmentKey { static let defaultValue: CGFloat = 0 }

private struct RailTrailingFadeKey: EnvironmentKey { static let defaultValue = false }

extension EnvironmentValues {
    /// The rails fade out towards the column (it stands on a veil) instead of running on, sharp, to the screen edge.
    public var swiftlyRailTrailingFade: Bool {
        get { self[RailTrailingFadeKey.self] }
        set { self[RailTrailingFadeKey.self] = newValue }
    }
    public var swiftlyRailTrailingRoom: CGFloat {
        get { self[RailTrailingRoomKey.self] }
        set { self[RailTrailingRoomKey.self] = newValue }
    }
}

private struct RailClip: ViewModifier {
    @Environment(\.swiftlyRailTrailingRoom) private var trailing
    @Environment(\.swiftlyRailTrailingFade) private var fade
    func body(content: Content) -> some View {
        if trailing > 0 && fade {
            // **Tiles and captions fade out towards the column through an opacity mask**, not through a darker veil: the
            // area stays as light as the page and no text collides with the tab labels standing there.
            content.mask {
                GeometryReader { geo in
                    let width = geo.size.width + trailing
                    let ramp = min(72, geo.size.width * 0.3)
                    Rectangle()
                        .fill(LinearGradient(stops: [
                            .init(color: .black, location: max(geo.size.width - ramp, 0) / width),
                            .init(color: .black.opacity(0.35), location: (geo.size.width - ramp * 0.45) / width),
                            .init(color: .clear, location: (geo.size.width - 6) / width)
                        ], startPoint: .leading, endPoint: .trailing))
                        .frame(width: width, height: geo.size.height + 2 * SwiftlyTileTheme.hoverRoom)
                        .offset(y: -SwiftlyTileTheme.hoverRoom)
                }
            }
        } else {
            content.clipShape(RailHoverClip(trailing: trailing))
        }
    }
}

private struct RailHoverClip: Shape {
    var trailing: CGFloat = 0
    func path(in rect: CGRect) -> Path {
        var r = rect.insetBy(dx: 0, dy: -SwiftlyTileTheme.hoverRoom)
        r.size.width += trailing
        return Path(r)
    }
}
#endif

extension ButtonStyle where Self == SwiftlyPressStyle {
    public static var swiftlyPress: SwiftlyPressStyle { SwiftlyPressStyle() }
    public static func swiftlyPress(_ kind: SwiftlyPressStyle.Kind) -> SwiftlyPressStyle { SwiftlyPressStyle(kind) }
    public static func swiftlyPress(onDown: @escaping () -> Void) -> SwiftlyPressStyle { SwiftlyPressStyle(.standard, onDown: onDown) }
}


#if os(iOS)
/// The hover state of a row, glyph or chip on the Mac (Funde-2 row 21): a light wash that follows the pointer.
private struct MacHoverWash: ViewModifier {
    @State private var over = false
    func body(content: Content) -> some View {
        content
            .background(Color.white.opacity(over ? 0.07 : 0), in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
            .onHover { over = $0 }
            .swiftlyProofHover($over)
            .animation(.easeOut(duration: 0.12), value: over)
    }
}
#endif
