import SwiftUI

// **How glass comes and goes.** The glass works on what lies behind it: a blur and blend layers. Under an opacity below 1
// SwiftUI draws the whole group on its own first; there is nothing behind the glass then, so the blend layers showed their
// bare colours (the glass turned bright) and the blur saw no picture. So no group with glass in it is faded with `.opacity`:
// `swiftlyFade` hands its presence down, every glass takes all its layers back to neutral by it (`SwiftlyGlassTone`), and
// what is no glass beside it follows with `swiftlyFollowsFade`. One value, one curve, everything together.

private struct SwiftlyPresenceKey: EnvironmentKey { static let defaultValue: Double = 1 }
private struct SwiftlyGlassGroupedKey: EnvironmentKey { static let defaultValue = false }
private struct SwiftlyGlassLeadKey: EnvironmentKey { static let defaultValue: Double = 1 }
private struct SwiftlyGlassOverVideoKey: EnvironmentKey { static let defaultValue = false }

extension EnvironmentValues {
    /// How present the parts of a fading group are, 0 to 1 (`swiftlyFade`).
    var swiftlyPresence: Double {
        get { self[SwiftlyPresenceKey.self] }
        set { self[SwiftlyPresenceKey.self] = newValue }
    }
    /// The glass lies in a group that is drawn on its own just now: it has nothing behind it, so its blend layers rest.
    var swiftlyGlassGrouped: Bool {
        get { self[SwiftlyGlassGroupedKey.self] }
        set { self[SwiftlyGlassGroupedKey.self] = newValue }
    }
    /// The glass lies over a playing film, see `SwiftlyVideoGlass`.
    var swiftlyGlassOverVideo: Bool {
        get { self[SwiftlyGlassOverVideoKey.self] }
        set { self[SwiftlyGlassOverVideoKey.self] = newValue }
    }
    /// Factor on the glass's own presence while its group fades together with a dark veil below it (`SwiftlyVeilCurve`).
    var swiftlyGlassLead: Double {
        get { self[SwiftlyGlassLeadKey.self] }
        set { self[SwiftlyGlassLeadKey.self] = newValue }
    }
}

/// **Glass over a film.** The blend layers of the shared glass are opaque shapes that end at white and grey when they are to
/// change nothing. That holds only while the system really blends them with what is behind; over HDR video on a real iPhone the
/// buttons turned white on their way out (F-241). So over a film there are none: blur and one dark tint, nothing in it is ever
/// lighter than the tint. The tint is what the blend layers add up to: 0.109 + 0.325 * backdrop, off by less than 0.03.
enum SwiftlyVideoGlass {
    private static let grey = 0x29 / 255.0
    static func tint(blurred: Bool) -> Color {
        Color(.sRGB, red: grey, green: grey, blue: 0x2B / 255.0, opacity: blurred ? 0.675 : 0.82)
    }
    /// Test builds can go without the blur: a file `glas-ohne-unschaerfe` in Documents, read once at the start.
    static let blurs: Bool = {
        #if DEVLOG
        let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
        return !FileManager.default.fileExists(atPath: folder?.appendingPathComponent("glas-ohne-unschaerfe").path ?? "")
        #else
        return true
        #endif
    }()
}

enum SwiftlyPresence {
    /// Below this nothing is drawn (the PC's bound, `Paint::Glass`). Under the player's fade floor, which must stay hittable.
    static let gone = 0.01
    /// A spring may run past its ends.
    static func bounded(_ p: Double) -> Double { p < gone ? 0 : min(p, 1) }
}

/// **Controls that fade together with their dark veil (the players).** Glass darkens a bright ground much more than a dark one.
/// With glass and veil on the same straight line the film came back bright under glass that was still half there, and the chips
/// stood out as dark plates in the middle of the fade (edge 7 at rest, 27 on the way). So from the one presence the glass takes
/// the early part and the veil the late one: the glass is down to a trace before its ground gets bright. Both ends stay as they are.
enum SwiftlyVeilCurve {
    static func glass(_ p: Double) -> Double { p * lead(p) }
    /// What the glass takes on top of the group's own presence. Only for that one fade: a disabled button's 0.35 stays 0.35.
    static func lead(_ p: Double) -> Double { p * p }
    static func veil(_ p: Double) -> Double { 1 - (1 - p) * (1 - p) }
}

/// The veil below such a group.
private struct SwiftlyVeilFade: ViewModifier, Animatable {
    var presence: Double

    nonisolated var animatableData: Double {
        get { presence }
        set { presence = newValue }
    }

    func body(content: Content) -> some View {
        content.opacity(SwiftlyVeilCurve.veil(min(max(presence, 0), 1)))
    }
}

/// Fades a group with glass in it. Gone it is as absent as with opacity 0: no touch, no VoiceOver, no focus, no drawing.
struct SwiftlyFade: ViewModifier, Animatable {
    var presence: Double
    private let overVeil: Bool
    @Environment(\.swiftlyPresence) private var outer
    @Environment(\.swiftlyGlassLead) private var lead

    init(_ presence: Double, overVeil: Bool = false) { self.presence = presence; self.overVeil = overVeil }

    nonisolated var animatableData: Double {
        get { presence }
        set { presence = newValue }
    }

    func body(content: Content) -> some View {
        let own = SwiftlyPresence.bounded(presence)
        let p = outer * own
        content
            .environment(\.swiftlyPresence, p)
            .environment(\.swiftlyGlassLead, overVeil ? lead * SwiftlyVeilCurve.lead(own) : lead)
            // Only ever 1 or 0, never between: at 1 SwiftUI makes no group.
            .opacity(p < SwiftlyPresence.gone ? 0 : 1)
    }
}

/// A part without glass of its own in a fading group: a normal opacity.
private struct SwiftlyFollowsFade: ViewModifier {
    @Environment(\.swiftlyPresence) private var presence
    @Environment(\.swiftlyGlassGrouped) private var grouped

    func body(content: Content) -> some View {
        content
            .environment(\.swiftlyPresence, 1)
            .environment(\.swiftlyGlassLead, 1)
            .environment(\.swiftlyGlassGrouped, grouped || presence < 1)
            .opacity(presence)
    }
}

/// Fade and follow in one, as a transition's two ends need it.
private struct SwiftlyFadeAsOne: ViewModifier {
    let presence: Double
    func body(content: Content) -> some View { content.swiftlyFadeAsOne(presence) }
}

extension View {
    /// Fades a group that has glass in it, in place of `.opacity`. Everything in the group that is no glass needs
    /// `swiftlyFollowsFade()`; what lies ON a glass goes with it by itself.
    public func swiftlyFade(_ presence: Double) -> some View { modifier(SwiftlyFade(presence)) }
    public func swiftlyFade(_ shown: Bool) -> some View { modifier(SwiftlyFade(shown ? 1 : 0)) }

    /// For the controls above a veil that fades with `swiftlyVeilFade` on the same animation.
    public func swiftlyFadeOverVeil(_ presence: Double) -> some View { modifier(SwiftlyFade(presence, overVeil: true)) }
    public func swiftlyFadeOverVeil(_ shown: Bool) -> some View { swiftlyFadeOverVeil(shown ? 1 : 0) }
    /// The dark veil below them, in place of `.opacity`.
    public func swiftlyVeilFade(_ shown: Bool) -> some View { modifier(SwiftlyVeilFade(presence: shown ? 1 : 0)) }

    /// Set by the players on their whole screen, see `SwiftlyVideoGlass`.
    public func swiftlyGlassOverVideo() -> some View { environment(\.swiftlyGlassOverVideo, true) }

    /// The parts without glass in a group under `swiftlyFade`.
    public func swiftlyFollowsFade() -> some View { modifier(SwiftlyFollowsFade()) }

    /// Fades content of many parts as one picture, with small glass somewhere in it (a menu's segments on the menu's glass):
    /// while it is between, that glass keeps only its tint, which over the dark glass below looks the same.
    public func swiftlyFadeAsOne(_ presence: Double) -> some View { swiftlyFollowsFade().swiftlyFade(presence) }
}

extension AnyTransition {
    /// `.opacity` for a view that is, or has, glass.
    @MainActor public static var swiftlyFade: AnyTransition {
        .modifier(active: SwiftlyFade(0), identity: SwiftlyFade(1))
    }
    /// `.opacity` for content on glass, see `View.swiftlyFadeAsOne`.
    @MainActor public static var swiftlyFadeAsOne: AnyTransition {
        .modifier(active: SwiftlyFadeAsOne(presence: 0), identity: SwiftlyFadeAsOne(presence: 1))
    }
}

/// **The glass's blend layers at a presence.** At 1 exactly the tokens, at 0 every layer changes nothing; between, the same
/// formula as on the PC (`swiftly-ui`, `Paint::Glass`). The bend always sits at half of what the stretch leaves
/// (`0.5 * (1 - scale)`), so a dark backdrop stays untouched on the whole way.
struct SwiftlyGlassTone: Equatable {
    typealias RGB = SIMD3<Double>
    let multiply: RGB
    let brightScale: RGB
    let brightKnee: RGB
    let cap: RGB
    /// Factor on the alpha of the light breath.
    let lift: Double

    init(presence: Double) {
        let p = min(max(presence, 0), 1)
        func way(_ token: ColorToken, from neutral: Double) -> RGB {
            let full = RGB(Double((token.dark >> 16) & 0xFF), Double((token.dark >> 8) & 0xFF), Double(token.dark & 0xFF)) / 255
            return p == 1 ? full : RGB(repeating: neutral) + (full - RGB(repeating: neutral)) * p
        }
        multiply = way(SwiftlyTokens.Colors.glassMultiply, from: 1)
        brightScale = way(SwiftlyTokens.Colors.glassBrightScale, from: 0)
        brightKnee = way(SwiftlyTokens.Colors.glassBrightKnee, from: 0.5)
        cap = way(SwiftlyTokens.Colors.glassDarkenCap, from: 1)
        lift = p
    }

    static func color(_ c: RGB) -> Color { Color(.sRGB, red: c.x, green: c.y, blue: c.z, opacity: 1) }

    /// What the layers make of a backdrop value (0 to 1) already under blur and tint: the sum the renderers draw.
    func apply(_ backdrop: Double) -> Double {
        let m = backdrop * multiply.x
        let stretched = brightScale.x >= 1 ? 1 : min(1, m / (1 - brightScale.x))
        let bent = stretched <= 0.5 ? 2 * stretched * brightKnee.x : 1 - 2 * (1 - stretched) * (1 - brightKnee.x)
        let capped = min(bent, cap.x)
        let l = SwiftlyTokens.Colors.glassLift
        let a = l.alpha * lift
        return capped * (1 - a) + Double(l.dark & 0xFF) / 255 * a
    }
}
