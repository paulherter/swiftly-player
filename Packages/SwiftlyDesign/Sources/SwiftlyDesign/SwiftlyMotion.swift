import SwiftUI

/// The one motion namespace. Rules: interruptible springs only (grabbing mid-flight keeps the
/// value on screen and its velocity), transform and opacity only, and every movement has a
/// reduced-motion fallback (short opacity change, no travel).
///
/// **One table, one version per device.** Every named role maps to its typed token in `look(for:)`
/// (`SwiftlyLook.Motion`, generated from `design/tokens/tokens-final.json`). `token(for:)` applies the override of the
/// token set this device reads (`tokens-final.json` `sets`): iPhone and iPad read `touch`, the Mac test app `desktop`,
/// Apple TV `tv`. The shortcuts below (`quick`, `standard`, …) and the app's aliases (`Theme.reveal`, `Motion.sheet`, …)
/// are read from it, so a role has exactly one spring per device. No call site outside this file builds an `Animation`
/// from numbers (`Werkzeuge/lint-motion.py`).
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
        /// Apple TV: focus moving (lift, scale, focus white). Seen tens of times a minute, so short and without overshoot.
        case focus
        /// Apple TV: the page under the top bar when the tab changes.
        case tabs
        /// A picture behind a page arriving (Apple TV backdrop, a cover's colour).
        case backdrop
        /// Player controls fading in and out.
        case controlsFade
        /// A top veil or edge blur fading in when the page scrolls (opacity, never the blur radius).
        case blurIn
        /// A slow colour wash between two pictures' tones.
        case glow
    }

    /// The token set a device reads (`tokens-final.json` `sets`).
    public enum TokenSet: Sendable {
        /// iPhone and iPad.
        case touch
        /// The Mac test app (and every desktop window).
        case desktop
        /// Apple TV.
        case tv

        public static let current: TokenSet = {
            #if os(tvOS)
            return .tv
            #elseif os(macOS)
            return .desktop
            #else
            return ProcessInfo.processInfo.isMacCatalystApp || ProcessInfo.processInfo.isiOSAppOnMac ? .desktop : .touch
            #endif
        }()
    }

    /// The typed token of a role (all devices' values).
    public static func look(for role: Role) -> SwiftlyLook.MotionRole {
        typealias L = SwiftlyLook.Motion
        switch role {
        case .instant: return L.instant
        case .quick: return L.quick
        case .toggle: return L.toggle
        case .press: return L.press
        case .select: return L.select
        case .leap: return L.leap
        case .standard: return L.standard
        case .section: return L.section
        case .emphasized: return L.emphasized
        case .emphasizedLand: return L.emphasizedLand
        case .sheet: return L.sheet
        case .pop: return L.spring
        case .menu: return L.menu
        case .pressPop: return L.pressPop
        case .focus: return L.tvFocus
        case .tabs: return L.tabs
        case .backdrop: return L.backdrop
        case .controlsFade: return L.controlsFade
        case .blurIn: return L.blurIn
        case .glow: return L.glowFade
        }
    }

    /// The one role table: a role's token in this device's version.
    public static func token(for role: Role) -> MotionToken {
        token(for: role, in: TokenSet.current)
    }

    /// A role's token in one token set (the device override replaces only what it names).
    public static func token(for role: Role, in set: TokenSet) -> MotionToken {
        let r = look(for: role)
        let o: SwiftlyLook.MotionOverride?
        switch set {
        case .touch: o = nil
        case .desktop: o = r.desktop
        case .tv: o = r.tv
        }
        return MotionToken(response: o?.response ?? r.response, damping: r.damping, exitResponse: r.exit,
                           scale: o?.scale ?? r.scale)
    }

    /// A role as its spring; `exit` takes the role's leaving response where it has one.
    public static func animation(_ role: Role, exit: Bool = false) -> Animation {
        // The one role that is no spring: its token has a length and no response, and a spring made of it is a jump.
        if role == .glow { return crossfade }
        return spring(token(for: role), exit: exit)
    }

    /// A role with the app's Reduce Motion fallback: a short ease-out fade (the role's own `reduced` length, else
    /// `reducedFade`), never a spring.
    public static func animation(_ role: Role, reduceMotion: Bool, exit: Bool = false) -> Animation {
        reduceMotion ? reduced(for: role) : animation(role, exit: exit)
    }

    /// The Reduce Motion fade of one role: its own `reduced` length where the token names one (`motion.tv-focus` 0.1 s),
    /// else the general `reducedFade`.
    public static func reduced(for role: Role) -> Animation {
        guard let seconds = look(for: role).reduced?.response else { return reducedFade }
        return easeOut(seconds)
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
    /// Something that lands in place (a card, a picture that arrives).
    public static let land = animation(.emphasizedLand)
    /// A panel or sheet from below (the drawer role).
    public static let emphasized = animation(.emphasized)
    /// Apple TV focus moving.
    public static let focus = animation(.focus)
    /// Apple TV: the page under the top bar changing with the tab.
    public static let tabs = animation(.tabs)
    /// A backdrop picture arriving.
    public static let backdrop = animation(.backdrop)
    /// Player controls fading in and out.
    public static let controlsFade = animation(.controlsFade)
    /// A top veil fading in when the page scrolls.
    public static let blurIn = animation(.blurIn)
    /// Pointer hover on the Mac and iPad: the wash or lift under the pointer (the `quick` role).
    public static let hover = animation(.quick)
    /// Replaces every movement of the package parts when Reduce Motion is on.
    public static let reduced = spring(SwiftlyTokens.Motion.reduced)
    /// Replaces every movement of the app's role aliases when Reduce Motion is on: an ease-out fade of the `reduced`
    /// token's 0.14 s, never a spring (Apple swaps motion for a short cross-fade, not for stillness).
    public static let reducedFade: Animation = easeOut(SwiftlyTokens.Motion.reduced.response)

    /// **The springs of a full player that grows out of its bar** (`SwiftlySpringDriver` runs them, so a finger can catch
    /// and throw them). Used by Swiftly Music; the Player's own motions name their roles above.
    public enum Stage {
        /// The big cover to its small place beside the title and back, with lyrics or queue.
        public static let swap = SwiftlySpring(duration: 0.3)
        /// The cover sinks when the music pauses and comes forward when it plays.
        public static let pause = SwiftlySpring(duration: 0.4)
        public static let play = SwiftlySpring(duration: 0.45, bounce: 0.3)
    }

    /// **The support page and its hint** (approved design `hinweis-unterstuetzen-4`).
    public enum Support {
        /// The look wheel settling on an icon, also from a throw (stiffness 190, damping 25).
        public static let wheel = SwiftlySpring(duration: 0.456, bounce: 0.093)
        /// The wheel's icons spreading from one pile when the page opens.
        public static let spread = SwiftlySpring(duration: 0.56)
        /// The hint's five icons rising out of the card's edge, and opening further under the pointer.
        public static let deal: Animation = easeOut(0.42)
        /// Words and buttons of the thank-you page rising under the ticket (the ticket itself runs on `SwiftlyTicketTime`).
        public static let ticketWords: Animation = .timingCurve(0.165, 0.84, 0.44, 1, duration: 0.6)
        /// The page's light taking the ticket's next colour.
        public static let ticketGlow: Animation = .easeInOut(duration: 0.3)
        /// The offer making room for the thank-you page.
        public static let turn: Animation = easeOut(0.24)
        /// How long the pile stands before it opens (a card has to be seen first), and the wheel's under an arriving sheet.
        public static let dealWait: Duration = .milliseconds(240)
        public static let spreadWait: Duration = .milliseconds(160)
    }

    // Movements that are not springs, each named once.
    /// A bar that follows a value: a linear glide of the standard role's length, so it never brakes on an update.
    public static let glide: Animation = .linear(duration: SwiftlyTokens.Motion.standard.response)
    /// A bar that follows playing time until `seconds` from now: linear, because the time it shows runs linearly.
    public static func follow(seconds: Double) -> Animation { .linear(duration: max(seconds, 0.01)) }
    /// The breathing of a loading placeholder (one `skeleton` length each way, endless).
    public static let breath: Animation = .easeInOut(duration: SwiftlyTokens.Motion.skeleton.response).repeatForever(autoreverses: true)
    /// An endless, rare loop of a tween token (`kind: tween`, `repeat: pulse`): its ease-in-out each way.
    public static func loop(_ token: SwiftlyLook.MotionRole) -> Animation {
        .easeInOut(duration: token.duration).repeatForever(autoreverses: true)
    }
    /// A slow colour wash between an image's tones (`glowFade`).
    public static let crossfade: Animation = .smooth(duration: SwiftlyTokens.Motion.glowFade.response)
    /// Wrong code or PIN: one shake of the `shake` length (the cells' offset follows a sine, so the curve only paces it).
    public static let shake: Animation = easeOut(SwiftlyTokens.Motion.shake.response)

    /// The design's ease-out bezier (`curve.ease-out`) over `seconds`: fades that a token names as a curve. `seconds` is a
    /// token (`SwiftlyPending.playerSlotIn`, …), never a number at the call site (`lint-motion` checks).
    public static func easeOut(_ seconds: Double) -> Animation {
        let c = SwiftlyPending.curveEaseOut
        return .timingCurve(c.x1, c.y1, c.x2, c.y2, duration: seconds)
    }

    /// The design's ease-in-out bezier (`curve.ease-in-out`) over `seconds`: a cross-fade between two whole pages.
    public static func easeInOut(_ seconds: Double) -> Animation {
        let c = SwiftlyPending.curveEaseInOut
        return .timingCurve(c.x1, c.y1, c.x2, c.y2, duration: seconds)
    }

    /// Picks the animation for the current Reduce Motion setting.
    public static func resolve(_ animation: Animation, reduceMotion: Bool) -> Animation {
        reduceMotion ? reduced : animation
    }

    /// **A mouse is not a finger**: on the Mac nothing grows under the pointer or shrinks under a click, it only gets lighter or
    /// darker (`swiftlyMacLight`). iPad and iPhone keep their scale.
    public static let scalesOnPress = !ProcessInfo.processInfo.isMacCatalystApp

    /// Press scale for the current Reduce Motion setting: no scale at all when it is on (opacity/colour feedback stays).
    public static func pressScale(_ scale: CGFloat, pressed: Bool, reduceMotion: Bool) -> CGFloat {
        pressed && !reduceMotion && scalesOnPress ? scale : 1
    }

    /// Opacity + scale-from-0.95 entrance for popovers and menus (never from 0); plain fade when reduced.
    public static func appear(reduceMotion: Bool, anchor: UnitPoint = .center) -> AnyTransition {
        if reduceMotion { return .opacity }
        return .scale(scale: token(for: .menu).scale ?? 1, anchor: anchor).combined(with: .opacity)
    }

    /// Bottom edge slide for sheets; plain fade when reduced.
    public static func slideFromBottom(reduceMotion: Bool) -> AnyTransition {
        reduceMotion ? .opacity : .move(edge: .bottom)
    }
}

extension EnvironmentValues {
    /// The pointer stands on something that lies over the tile (its play mark, a name): the tile stays grown under it.
    @Entry public var swiftlyHoverHeld = false
}

#if os(iOS)
private struct SwiftlyHoverGrow: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyHoverHeld) private var held
    @State private var hovering = false

    func body(content: Content) -> some View {
        let grown = hovering || held
        content
            .scaleEffect(grown && !reduceMotion && SwiftlyMotion.scalesOnPress ? SwiftlyTileTheme.padHoverScale : 1)
            .swiftlyMacLight(hovered: grown)
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion), value: grown)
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

    /// The Mac's answer to the pointer and the click: a little lighter under the one, a little darker under the other. Nothing on iPad and iPhone.
    @ViewBuilder
    func swiftlyMacLight(hovered: Bool = false, pressed: Bool = false) -> some View {
        #if targetEnvironment(macCatalyst)
        brightness(pressed ? SwiftlyPending.macPressed : hovered ? SwiftlyPending.macHovered : 0)
        #else
        self
        #endif
    }

    /// **The one pointer effect of a tile or card**: on the Mac it gets a little lighter; on the iPad the whole view (picture and caption together) grows
    /// once, a little, evenly from its middle (Mac: it grew from its top edge, so it looked taller
    /// instead of larger). A rail gives it the room (`swiftlyRailHoverRoom`).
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
            .swiftlyMacLight(pressed: configuration.isPressed)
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
    /// bottom edge, so the grown tile lost the bottom of its caption (Mac: the year under the poster was cut off on hover). The rail cuts a little above and below itself instead;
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
            .animation(SwiftlyMotion.hover, value: over)
    }
}
#endif
