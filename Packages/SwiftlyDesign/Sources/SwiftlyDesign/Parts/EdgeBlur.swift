import SwiftUI
#if os(iOS) || os(tvOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

// One edge blur. The soft veil under the status bar (page headers) and the one over the home-indicator edge (the tab bar)
// are the same part on two edges: the design's progressive blur (8 stacked blur layers, each blurring twice as much as the
// one before and fading out sooner, `element-04-entdecken` `pblur()`), with a dark tone over it that carries the approved
// stops. Layer count, radius, height, mask ramp and tone stops are tokens (`blur.bar-top`, `blur.bar-bottom`,
// `blur.head-fade-large`); a page never builds its own.

/// Which edge of the screen the veil hangs from.
public enum SwiftlyEdge: Sendable, Equatable {
    /// Under the status bar: the page header's veil. Its strength follows the scroll.
    case top
    /// Over the home-indicator edge: the tab bar's veil.
    case bottom
}

/// Which tone lies over the top blur. Same blur either way.
public enum SwiftlyEdgeMode: Sendable, Equatable {
    /// iPhone: `head-fade`.
    case phone
    /// Big screens (iPad, Mac): `head-fade-large`, lighter and smoother.
    case large
}

/// The numbers of the edge veils. All of them come from the tokens; only the model of how much tint the stacked
/// materials add lives here.
public enum SwiftlyEdgeFade {
    static func token(_ edge: SwiftlyEdge, _ mode: SwiftlyEdgeMode = .phone) -> BlurToken {
        switch (edge, mode) {
        case (.top, .phone): SwiftlyTokens.Blur.barTop
        case (.top, .large): SwiftlyTokens.Blur.headFadeLarge
        case (.bottom, _): SwiftlyTokens.Blur.barBottom
        }
    }

    /// Height of the veil from the screen edge (`blur.bar-top`, `blur.bar-bottom`).
    public static func height(_ edge: SwiftlyEdge, mode: SwiftlyEdgeMode = .phone) -> CGFloat { token(edge, mode).height }

    /// Layer `k` of `n` blurs `radius / 2^(n-1-k)` (design: 72 / 128 ... 72).
    static func layerBlur(_ token: BlurToken, _ k: Int) -> CGFloat {
        token.radius / CGFloat(1 << (token.layers - 1 - k))
    }

    /// Layers that blur less than this are not built: at 0.25 to 1 pt nobody sees the difference, and every layer is
    /// a backdrop blur the render server redoes on each scrolled frame (8 layers made about 18 blurs per veil pair).
    static let minVisibleBlur: CGFloat = 2

    /// The layers that are built: the first one that blurs at least `minVisibleBlur`, up to the last. The masks keep
    /// the token's own numbers (they count `k` from the full layer count), so the look stays.
    static func builtLayers(_ token: BlurToken) -> Range<Int> {
        let first = (0..<token.layers).first { layerBlur(token, $0) >= minVisibleBlur } ?? token.layers - 1
        return first..<token.layers
    }

    /// Mask of layer `k`, as shares of the height from the edge: opaque up to `full`, clear from `end`
    /// (design: `(n-k-1.4)*12.5%` and `(n-k)*12.5%`).
    static func layerMask(_ token: BlurToken, _ k: Int) -> (full: Double, end: Double) {
        let n = Double(token.layers)
        return (max(0, (n - Double(k) - Double(token.maskRamp)) / n), (n - Double(k)) / n)
    }

    /// The intensity trick reaches no further than one pass of the system blur. A layer that wants more is split into
    /// `passes` stacked passes, each `blur / sqrt(passes)` (blurs add in quadrature). Capped: every pass adds tint and cost.
    static let maxPasses = 2

    static func passes(blur: CGFloat, systemRadius: CGFloat) -> Int {
        let ratio = blur / systemRadius
        return min(maxPasses, max(1, Int((ratio * ratio).rounded(.up))))
    }

    /// Tone alpha by share of the veil height, from the screen edge (0) to clear (1).
    static func stops(_ edge: SwiftlyEdge, _ mode: SwiftlyEdgeMode = .phone) -> [(at: Double, alpha: Double)] {
        token(edge, mode).tone.map { ($0.at, $0.alpha) }
    }

    /// How much the thinnest dark material darkens on its own at full strength (measured over white: 0.3).
    static let materialTone: Double = 0.3
    /// Stand-in for the measured system radius when the tone is computed (the blur itself measures the real one).
    static let nominalSystemRadius: CGFloat = 25

    /// The share the stacked materials darken on their own at `t` (share of the height from the edge): every pass adds
    /// its tint scaled by its intensity and by how far its mask has run out there.
    static func materialShare(_ token: BlurToken, at t: Double) -> Double {
        var keep = 1.0
        for k in builtLayers(token) {
            let blur = layerBlur(token, k)
            let count = passes(blur: blur, systemRadius: nominalSystemRadius)
            let each = min(1, blur / CGFloat(count).squareRoot() / nominalSystemRadius)
            let m = layerMask(token, k)
            let cover = t <= m.full ? 1 : (t >= m.end ? 0 : (m.end - t) / (m.end - m.full))
            keep *= pow(1 - materialTone * Double(each) * cover, Double(count))
        }
        return 1 - keep
    }

    /// The design's stops in `tone`; `underBlur` lightens each one by the stacked materials' own share at that height.
    /// Locations count from the screen edge.
    public static func gradientStops(_ edge: SwiftlyEdge, tone: Color, underBlur: Bool = false,
                                     mode: SwiftlyEdgeMode = .phone) -> [Gradient.Stop] {
        let token = token(edge, mode)
        return stops(edge, mode).map { stop in
            var alpha = stop.alpha
            if underBlur {
                alpha = max(0, 1 - (1 - alpha) / (1 - materialShare(token, at: stop.at)))
            }
            return .init(color: tone.opacity(alpha), location: stop.at)
        }
    }
}

#if os(iOS) || os(tvOS)
/// The thinnest dark material of the platform (tvOS has no `systemUltraThinMaterialDark`; its `.dark` is the nearest).
public enum SwiftlyBlurStyle {
    #if os(tvOS)
    public static let thinDark = UIBlurEffect.Style.dark
    #else
    public static let thinDark = UIBlurEffect.Style.systemUltraThinMaterialDark
    #endif
}

/// A blurred layer that fades out softly along one direction.
///
/// **The mask must live in UIKit, not in SwiftUI.** A `UIVisualEffectView` blurs what is *behind* it in the layer
/// hierarchy. SwiftUI's `.mask` moves it into a separate drawing layer, where there is no background any more, and only
/// the material's own colour remains: a grey strip, never blur. As `layer.mask` on the same view the background is kept.
public struct SwiftlyBlurLayer: UIViewRepresentable {
    /// The thinnest material; any thicker one visibly brightens. It gets dark through the tone laid over it, not through
    /// the choice of material (`.dark` is deprecated since iOS 13 and does not draw at all with a layer mask).
    public var style: UIBlurEffect.Style
    /// Fraction of the height up to which the blur is at full strength. Below that it fades out. `nil`: over the whole
    /// area, without a gradient.
    public var fullUntil: CGFloat?
    /// 0 to 1. Controlled via the **mask**, not via `.opacity`; the latter moves the view into a separate drawing layer,
    /// and then it has no background left to blur.
    public var strength: Double
    /// `fullUntil` counts from the bottom edge instead of the top.
    public var fromBottom: Bool

    /// A change of `strength` inside an animation runs through the mask frame by frame (never through `.opacity`).
    public var animatableData: Double {
        get { strength }
        set { strength = newValue }
    }

    public init(style: UIBlurEffect.Style = SwiftlyBlurStyle.thinDark, fullUntil: CGFloat? = nil,
                strength: Double = 1, fromBottom: Bool = false) {
        self.style = style
        self.fullUntil = fullUntil
        self.strength = strength
        self.fromBottom = fromBottom
    }

    public final class HostView: UIVisualEffectView {
        let history = CAGradientLayer()
        var appliedStyle: UIBlurEffect.Style?

        public override func layoutSubviews() {
            super.layoutSubviews()
            // Without this the mask stays at size zero and the whole view is invisible.
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            history.frame = bounds
            CATransaction.commit()
        }
    }

    public func makeUIView(context: Context) -> HostView {
        let viewRef = HostView(effect: UIBlurEffect(style: style))
        viewRef.isUserInteractionEnabled = false
        viewRef.history.startPoint = CGPoint(x: 0.5, y: fromBottom ? 1 : 0)
        viewRef.history.endPoint = CGPoint(x: 0.5, y: fromBottom ? 0 : 1)
        viewRef.appliedStyle = style
        // **The mask is installed once and never removed.** Adding and dropping it at `strength == 1` re-creates the
        // blur's offscreen pass at that threshold: one visible frame of flash while scrolling near the top.
        viewRef.layer.mask = viewRef.history
        assign(viewRef)
        return viewRef
    }

    public func updateUIView(_ viewRef: HostView, context: Context) { assign(viewRef) }

    private func assign(_ viewRef: HostView) {
        // **Only when the style really changed.** Assigning `effect` rebuilds the effect (and animates inside a running
        // SwiftUI transaction); this runs on every scroll tick, so it flickered.
        if viewRef.appliedStyle != style {
            viewRef.effect = UIBlurEffect(style: style)
            viewRef.appliedStyle = style
        }
        let a = CGFloat(min(max(strength, 0), 1))
        // **No implicit animations**: every property change on a mask layer is animated over 0.25 s unless switched off,
        // and that fights the scroll tick that sets the next value.
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        guard let fullUntil else {
            viewRef.history.colors = [UIColor.black.withAlphaComponent(a).cgColor,
                                      UIColor.black.withAlphaComponent(a).cgColor]
            viewRef.history.locations = [0, 1]
            return
        }
        viewRef.history.colors = [UIColor.black.withAlphaComponent(a).cgColor,
                                  UIColor.black.withAlphaComponent(a).cgColor,
                                  UIColor.black.withAlphaComponent(a * 0.45).cgColor,
                                  UIColor.clear.cgColor]
        viewRef.history.locations = [0, NSNumber(value: Double(fullUntil)),
                                     NSNumber(value: Double((fullUntil + 1) / 2)), 1]
    }
}
#endif

#if os(iOS) || os(tvOS)
/// Measures once how many points of blur radius one full-intensity system blur has, so the intensity trick can be aimed
/// at a radius from the design. A black/white step is blurred in a probe laid over the window for one frame-less moment
/// (added, snapshotted, removed in the same run-loop turn), and the 10 to 90 percent width of the edge gives the sigma.
@MainActor
enum SwiftlyBlurCalibration {
    /// Used until measured, and when the measurement is implausible.
    static private(set) var systemRadius: CGFloat = SwiftlyEdgeFade.nominalSystemRadius
    private static var started = false
    private static var finished = false
    private static var waiting: [() -> Void] = []

    static func ensure(in window: UIWindow, style: UIBlurEffect.Style, done: @escaping () -> Void) {
        // Measured already: later callers (the glass buttons) are served at once instead of waiting for a pass that is over.
        if finished { done(); return }
        if started { waiting.append(done); return }
        started = true
        waiting.append(done)
        DispatchQueue.main.async {
            if let r = measure(in: window, style: style) { systemRadius = r }
            finished = true
            let callbacks = waiting
            waiting = []
            callbacks.forEach { $0() }
        }
    }

    private static func measure(in window: UIWindow, style: UIBlurEffect.Style) -> CGFloat? {
        let side: CGFloat = 300
        let probe = UIView(frame: CGRect(x: 0, y: 0, width: side, height: 8))
        let dark = UIView(frame: CGRect(x: 0, y: 0, width: side / 2, height: 8)); dark.backgroundColor = .black
        let light = UIView(frame: CGRect(x: side / 2, y: 0, width: side / 2, height: 8)); light.backgroundColor = .white
        let effect = UIVisualEffectView(effect: nil); effect.frame = probe.bounds
        [dark, light, effect].forEach(probe.addSubview)
        window.addSubview(probe)
        let animator = UIViewPropertyAnimator(duration: 1, curve: .linear) { effect.effect = UIBlurEffect(style: style) }
        animator.pausesOnCompletion = true
        animator.fractionComplete = 1
        let format = UIGraphicsImageRendererFormat(); format.scale = 1
        let image = UIGraphicsImageRenderer(size: probe.bounds.size, format: format).image { _ in
            probe.drawHierarchy(in: probe.bounds, afterScreenUpdates: true)
        }
        animator.stopAnimation(true)
        probe.removeFromSuperview()
        guard let cg = image.cgImage, let data = cg.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return nil }
        let perPixel = cg.bitsPerPixel / 8, row = cg.bytesPerRow, y = 4
        guard perPixel >= 3, cg.width == Int(side) else { return nil }
        let level = (0..<cg.width).map { Double(bytes[y * row + $0 * perPixel + 1]) }
        guard let lo = level.first, let hi = level.last, hi - lo > 20 else { return nil }
        func crossing(_ f: Double) -> Double? {
            let target = lo + (hi - lo) * f
            for x in 1..<level.count where level[x - 1] < target && level[x] >= target {
                return Double(x - 1) + (target - level[x - 1]) / max(level[x] - level[x - 1], 0.001)
            }
            return nil
        }
        guard let a = crossing(0.1), let b = crossing(0.9) else { return nil }
        let sigma = CGFloat((b - a) / 2.563)
        return (4...90).contains(sigma) ? sigma : nil
    }
}

/// One blur pass whose radius is set through the public intensity trick: a property animator that applies the blur effect
/// is paused at `radius / systemRadius`. No private API (no variable-blur filter), so it passes review.
/// **The mask is a `layer.mask` on this view** (see `SwiftlyBlurLayer`).
final class SwiftlyBlurPass: UIVisualEffectView {
    let ramp = CAGradientLayer()
    private var animator: UIViewPropertyAnimator?
    private let style: UIBlurEffect.Style
    /// The last intensity asked for, so `rearm()` can rebuild the animator at the same point.
    private var aimed: CGFloat = 0

    init(style: UIBlurEffect.Style) {
        self.style = style
        super.init(effect: nil)
        isUserInteractionEnabled = false
        layer.mask = ramp
    }
    required init?(coder: NSCoder) { fatalError() }

    /// **The Mac (Catalyst, idiom `.mac`) cannot hold a partial blur.** A `UIVisualEffectView` is one of the Mac's own
    /// materials there: one fixed radius, nothing on its layers to animate. An animator paused at any fraction shows the
    /// whole material at once (paused at 0.3 measured exactly like the finished blur,
    /// on screen and on the layers: `gaussianBlur(r 30)`, no animation; on the iPad the same view carries
    /// `filters.gaussianBlur.inputRadius` as a paused animation). So every pass of a veil drew the full blur.
    /// What the Mac does honour is the view's own transform: the material blurs in the view's points, so a view laid out
    /// four times as large and drawn at a quarter blurs a quarter as far (measured: the same contrast as the iPad's
    /// pass paused at that radius). A veil's pass on the Mac is the finished blur at that scale (`place(in:)`): public
    /// API, no animator, nothing that can be lost.
    /// Proof: a separate test app.
    static let scaled: Bool = {
        #if DEBUG
        // Proof runs only: the Mac as it was, with the paused animators (the "before" picture).
        if SwiftlyVeilProbe.macPaused { return false }
        #endif
        return ProcessInfo.processInfo.isMacCatalystApp
    }()
    /// Set by a veil and by the glass: on a system that cannot pause a blur this pass takes its radius from its scale.
    var scalesForRadius = false
    private var byScale: Bool { scalesForRadius && Self.scaled }
    private var scale: CGFloat = 1
    /// How much smaller than laid out the pass is drawn (1 where the blur is paused at its radius). A mask on the pass
    /// is a shape in the pass's own points, so it must be made larger by `1 / drawnScale` (the glass's outline).
    var drawnScale: CGFloat { byScale && scale > 0 ? scale : 1 }
    private var placed: CGRect?

    /// The pass's place in its parent. Use this instead of `frame`: a pass that takes its radius from its scale is laid
    /// out larger by `1 / scale` around the same middle and drawn smaller by `scale`, so it covers exactly `rect`.
    func place(in rect: CGRect) {
        placed = rect
        guard byScale, scale > 0, scale != 1, rect.width > 0, rect.height > 0 else {
            transform = .identity
            frame = rect
            return
        }
        transform = .identity
        bounds = CGRect(x: 0, y: 0, width: rect.width / scale, height: rect.height / scale)
        center = CGPoint(x: rect.midX, y: rect.midY)
        transform = CGAffineTransform(scaleX: scale, y: scale)
    }

    /// Aims the blur at `fraction` of the system radius (0...1).
    func setIntensity(_ fraction: CGFloat) {
        aimed = fraction
        // Called again from inside its own set-up (see `arming`): the set-up aims at `aimed` when it is through.
        if arming { return }
        if byScale {
            drop()
            let on = fraction > 0
            if on != (effect != nil) { effect = on ? UIBlurEffect(style: style) : nil }
            // Never smaller than a twentieth: the pass is laid out larger by `1 / scale`, and a glass that grows its
            // radius from nothing (a sheet coming in) would ask for a view hundreds of screens wide in its first frames.
            scale = on ? max(fraction, 0.05) : 1
            if let placed { place(in: placed) }
            return
        }
        // Test and proof runs draw the finished blur instead: a paused animator is an animation that never ends, so
        // XCUITest never found a page with this blur idle and waited about 120 s on every step. The app itself is quiet
        // either way (no redraws at rest); only the test's idle wait needs this.
        if Self.noPausedAnimator {
            drop()
            // Not every pass stands in with the finished blur. With every pass at full blur the whole veil was one solid
            // plate down to its last point, which is the broken look itself (a rigid
            // plate far down the page). A veil names its one stand-in pass (`standsIn`, see `SwiftlyBlurStackView.aim`); a
            // pass on its own stands in from half the system blur on.
            effect = (standsIn ?? (fraction >= Self.standInFrom)) ? UIBlurEffect(style: style) : nil
            return
        }
        if fraction <= 0 {
            drop()
            effect = nil
            return
        }
        let target = min(max(fraction, 0), 1)
        guard animator == nil else {
            animator?.fractionComplete = target
            return
        }
        // **The set-up must not be entered twice.** Starting the animator sets the effect inside an animation, and UIKit
        // may lay the views out right there. The veil's `layoutSubviews` runs its self-check, finds this pass without an
        // animator yet and arms every pass again, this one included: a second animator, and the first assignment below
        // then released it while it was paused. UIKit throws on that ("release a paused or stopped property animator"):
        // the crash on closing the player, when the page under it came back into the window with a layout pending
        // (blind test, iPhone, one close in two). While `arming`, a second call only notes its aim.
        arming = true
        defer { arming = false }
        // A finished effect from a still run would make the animator's end state equal to its start.
        effect = nil
        // **View animations must be on while the animator is set up.** SwiftUI builds a view and puts it into its window
        // with `UIView.areAnimationsEnabled == false`. An animator set up then applies its change at once, the full
        // material, and creates no animation to pause, while it still says `.active` at its fraction: the solid band on
        // every tab and page opened after the cold start (all but the start page showed the wrong blur).
        // Start was right only because the app becoming active set its veils up again, outside SwiftUI's update.
        // Reproduced with a small test app that does not use this package.
        let were = UIView.areAnimationsEnabled
        UIView.setAnimationsEnabled(true)
        let a = UIViewPropertyAnimator(duration: 1, curve: .linear) { [weak self] in
            guard let self else { return }
            self.effect = UIBlurEffect(style: self.style)
        }
        a.pausesOnCompletion = true
        a.fractionComplete = target
        UIView.setAnimationsEnabled(were)
        // Asked for something else meanwhile: off, or another fraction.
        if aimed <= 0 {
            Self.retire(a)
            effect = nil
            return
        }
        let now = min(max(aimed, 0), 1)
        if now != target { a.fractionComplete = now }
        animator = a
    }

    /// True while `setIntensity` sets its animator up; see there.
    private var arming = false

    /// Lets the animator go. **An animator must be inactive when its last reference goes**, or UIKit throws.
    private func drop() {
        guard let a = animator else { return }
        animator = nil
        Self.retire(a)
    }

    private static func retire(_ a: UIViewPropertyAnimator) {
        switch a.state {
        case .active: a.stopAnimation(true)
        case .stopped: a.finishAnimation(at: .current)
        case .inactive: break
        @unknown default: break
        }
    }

    /// The same runs that stop the endless loading loops (`swiftlyLoopsStopped`), plus fixture runs.
    /// `-SwiftlyRealBlur` keeps the app's partial blur, for screenshots that must look like the app.
    /// Proof runs flip it while they take a picture (`SwiftlyBlurProofSwitch`), then flip it back.
    static var noPausedAnimator = drawsFinishedBlur(environment: ProcessInfo.processInfo.environment,
                                                    arguments: ProcessInfo.processInfo.arguments)

    /// The launch arguments of the runs against a stand-in: the test server and the stand-in for plex.tv. The sign-in has a
    /// glass back button from its second page on, so without its argument here every step of the PIN test waited 60 s.
    static let standInArguments: Set<String> = ["-SwiftlyFixture", "-SwiftlyPlexPinFixture"]

    static func drawsFinishedBlur(environment: [String: String], arguments: [String]) -> Bool {
        (environment["GATES_OUT"] != nil || !standInArguments.isDisjoint(with: arguments)) && !arguments.contains("-SwiftlyRealBlur")
    }

    func stop() { drop() }

    /// **A paused animator does not survive everything.** Its animation lives on the layer tree; backgrounding, a lock, a
    /// trait or accessibility change can strip it while the animator still reports its fraction, and the pass then
    /// draws nothing (only the dark ramp, no blur). Throwing it away and building a new one at the same
    /// fraction is cheap and always gives a live blur.
    func rearm() {
        // Inside its own set-up there is nothing to rebuild yet.
        if arming { return }
        drop()
        setIntensity(aimed)
    }

    /// From this share of the system blur on, a test run's stand-in draws the finished blur (see `setIntensity`).
    static let standInFrom: CGFloat = 0.5
    /// Set by a veil: whether this pass is the veil's one stand-in in a test run. `nil`: the pass decides by its own aim.
    var standsIn: Bool?

    /// True while the pass draws what it was asked for: a live paused animator for a partial blur, nothing for 0.
    ///
    /// **The animator's own state is not enough.** The partial blur is a paused animation on this view's layers, and it
    /// only gets there when the animator is set up on a view the screen already shows. Set up in the moment the view is
    /// built or joins its window, the animator says `.active` at its fraction and the layers carry no animation: the
    /// pass then draws its end state, the full material, a solid plate over the whole veil instead of the soft blur.
    /// The system can also take the animation off later (background, a rebuilt branch). So the layers are asked.
    var armed: Bool {
        // Being set up right now: not to be judged (and never to be armed a second time, see `setIntensity`).
        if aimed <= 0 || Self.noPausedAnimator || byScale || arming { return true }
        guard let animator, animator.state == .active else { return false }
        return !Self.layersTellTheTruth || Self.animated(layer)
    }

    /// A healthy paused pass shows an animation on its layers (seen on iOS 26; the veil's first frames check it).
    /// Switched off for the rest of the run if a veil on screen never shows one however often it is armed
    /// (`SwiftlyBlurStackView.confirmStep`): then only the animator is asked, as before.
    static var layersTellTheTruth = true

    private static func animated(_ layer: CALayer) -> Bool {
        if let keys = layer.animationKeys(), !keys.isEmpty { return true }
        return (layer.sublayers ?? []).contains { animated($0) }
    }

    #if DEBUG
    /// Tests only: what the system does when it takes the paused animation off the layers (the animator stays `.active`).
    func loseLayerAnimations() {
        func strip(_ layer: CALayer) { layer.removeAllAnimations(); layer.sublayers?.forEach(strip) }
        strip(layer)
    }
    #endif

    #if DEBUG
    /// Tests only: what the system does to a paused animator when it drops its animation.
    func loseAnimation() { animator?.stopAnimation(true) }
    #endif

    #if DEBUG
    /// Probe only: where the paused animator stands (`nil`: no animator, the effect is set directly or off).
    var probeFraction: CGFloat? { animator?.fractionComplete }
    #endif

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        ramp.frame = bounds
        CATransaction.commit()
    }

    isolated deinit { if let animator { Self.retire(animator) } }
}

/// **Looks after every veil on screen.** No system callback says that a paused animation was taken off a layer, so the
/// veils in a window are asked twice a second whether they still draw their blur (`SwiftlyBlurStackView.heal`); one that
/// does not is rebuilt on the spot. One timer for the whole app, running only while a veil is in a window.
@MainActor
public enum SwiftlyVeilWatch {
    private static let veils = NSHashTable<SwiftlyBlurStackView>.weakObjects()
    private static var timer: Timer?
    /// How many times a veil had to be rebuilt since launch (read by the blur guard and the diagnosis).
    static var healed = 0
    /// How many veils took their blur only when armed again on screen (`SwiftlyBlurStackView.confirmStep`).
    static var armedLate = 0
    /// The app's log takes the veils' few lines (a rebuilt veil, the self-test); set once at launch.
    public static var report: (@MainActor (String) -> Void)?

    static func note(_ text: String) {
        report?(text)
        #if DEBUG
        NSLog("SwiftlyVeil: \(text)")
        #endif
    }

    static func add(_ veil: SwiftlyBlurStackView) {
        veils.add(veil)
        guard timer == nil else { return }
        let t = Timer(timeInterval: 0.5, repeats: true) { _ in MainActor.assumeIsolated { tick() } }
        t.tolerance = 0.2
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    static func remove(_ veil: SwiftlyBlurStackView) {
        veils.remove(veil)
        if veils.allObjects.isEmpty { timer?.invalidate(); timer = nil }
    }

    private static func tick() {
        let all = veils.allObjects
        if all.isEmpty { timer?.invalidate(); timer = nil; return }
        all.forEach { $0.heal() }
    }
}

#if DEBUG && os(iOS)
/// **Measures on the device itself whether a pass holds its partial blur** (developer builds, once per launch).
///
/// No screenshot of a phone is taken and no page is touched: a strip of black and white bars lies behind the app's
/// own views, a blur pass over it, and the strip is drawn into a picture four times: without blur, with a pass armed
/// in the moment it is built and added (what every veil used to do), with the same pass armed again while it stands
/// on screen, and at full blur. The contrast left in each picture, and whether the pass's layers carried the animation,
/// go to the app's log (`SwiftlyVeilWatch.report`). A pass that holds its partial blur lies clearly between "none" and
/// "full"; one that does not sits on either end.
@MainActor
public enum SwiftlyVeilSelfTest {
    private static var ran = false

    public static func run(after seconds: Double = 6) {
        guard !ran, !SwiftlyBlurPass.noPausedAnimator else { return }
        ran = true
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(seconds))
            let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
            guard UIApplication.shared.applicationState == .active, let window = windows.first(where: \.isKeyWindow) else {
                SwiftlyVeilWatch.note("self-test: skipped, the app is not in front")
                return
            }
            let bar: CGFloat = 16
            let host = UIView(frame: CGRect(x: 0, y: 200, width: bar * 16, height: 24))
            host.isUserInteractionEnabled = false
            for i in 0..<16 {
                let stripe = UIView(frame: CGRect(x: CGFloat(i) * bar, y: 0, width: bar, height: 24))
                stripe.backgroundColor = i % 2 == 0 ? .black : .white
                host.addSubview(stripe)
            }
            window.insertSubview(host, at: 0)
            func contrast() -> Int {
                let format = UIGraphicsImageRendererFormat(); format.scale = 1
                let image = UIGraphicsImageRenderer(size: host.bounds.size, format: format).image { _ in
                    host.drawHierarchy(in: host.bounds, afterScreenUpdates: true)
                }
                guard let cg = image.cgImage, let data = cg.dataProvider?.data, let bytes = CFDataGetBytePtr(data),
                      cg.bitsPerPixel >= 24 else { return -1 }
                let perPixel = cg.bitsPerPixel / 8, y = cg.height / 2
                // The middle of the strip, away from its ends, where the blur has bars on both sides.
                let level = (Int(bar) * 4..<cg.width - Int(bar) * 4).map { Double(bytes[y * cg.bytesPerRow + $0 * perPixel + 1]) }
                let mean = level.reduce(0, +) / Double(level.count)
                return Int((level.map { ($0 - mean) * ($0 - mean) }.reduce(0, +) / Double(level.count)).squareRoot().rounded())
            }
            try? await Task.sleep(for: .milliseconds(300))
            let none = contrast()
            // What a veil of a page opened later does: armed before it is in a window, never again.
            let early = SwiftlyBlurPass(style: SwiftlyBlurStyle.thinDark)
            early.ramp.colors = [UIColor.black.cgColor, UIColor.black.cgColor]
            early.frame = host.bounds
            early.setIntensity(0.3)
            try? await Task.sleep(for: .milliseconds(200))
            host.addSubview(early)
            try? await Task.sleep(for: .milliseconds(1000))
            let before = contrast(), beforeHeld = early.armed
            early.stop()
            early.removeFromSuperview()
            let pass = SwiftlyBlurPass(style: SwiftlyBlurStyle.thinDark)
            pass.ramp.colors = [UIColor.black.cgColor, UIColor.black.cgColor]
            pass.frame = host.bounds
            pass.setIntensity(0.3)
            host.addSubview(pass)
            pass.rearm()
            try? await Task.sleep(for: .milliseconds(1000))
            let built = contrast(), builtHeld = pass.armed
            pass.rearm()
            try? await Task.sleep(for: .milliseconds(600))
            let again = contrast(), againHeld = pass.armed
            pass.setIntensity(1)
            try? await Task.sleep(for: .milliseconds(400))
            let full = contrast()
            pass.stop()
            host.removeFromSuperview()
            SwiftlyVeilWatch.note("self-test: contrast none=\(none) armed-before-its-window=\(before) (layers carry it: \(beforeHeld)) armed-when-built=\(built) (layers carry it: \(builtHeld)) armed-again-on-screen=\(again) (layers carry it: \(againHeld)) full=\(full)")
        }
    }
}
#endif

/// The progressive blur: the token's layers, each as one or more `SwiftlyBlurPass`es, stacked in one container.
final class SwiftlyBlurStackView: UIView {
    private let token: BlurToken
    private let fromBottom: Bool
    private let style: UIBlurEffect.Style
    private var passes: [(view: SwiftlyBlurPass, blur: CGFloat, mask: (full: Double, end: Double))] = []
    private var strength: Double = -1
    private var observers: [NSObjectProtocol] = []

    #if DEBUG
    /// Tests only.
    var probePasses: [SwiftlyBlurPass] { passes.map(\.view) }
    #endif

    init(token: BlurToken, fromBottom: Bool, style: UIBlurEffect.Style) {
        self.token = token
        self.fromBottom = fromBottom
        self.style = style
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        isHidden = true
        // Every moment the system may have stripped the paused animators: rebuild them, not just re-aim them.
        var moments = [UIApplication.didBecomeActiveNotification, UIApplication.willEnterForegroundNotification,
                       UIAccessibility.reduceTransparencyStatusDidChangeNotification]
        #if os(iOS)
        moments.append(Notification.Name.NSProcessInfoPowerStateDidChange)
        #endif
        observers = moments.map { name in
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.rearmAndConfirm() }
            }
        }
        registerForTraitChanges([UITraitUserInterfaceStyle.self, UITraitAccessibilityContrast.self,
                                 UITraitDisplayScale.self]) { (self: Self, _: UITraitCollection) in self.rearmAndConfirm() }
    }
    required init?(coder: NSCoder) { fatalError() }

    isolated deinit {
        confirmLink?.invalidate()
        observers.forEach { NotificationCenter.default.removeObserver($0) }
    }

    /// Rebuilds every pass's animator at its fraction (see `SwiftlyBlurPass.rearm`).
    func rearm() {
        guard !arming else { return }
        arming = true
        defer { arming = false }
        passes.forEach { $0.view.rearm() }
    }
    /// True while the passes are being armed. A layout in that moment must not start the self-check: it would find the
    /// passes half armed and arm them all again from inside (see `SwiftlyBlurPass.setIntensity`).
    private var arming = false

    /// The system's moments (foreground, traits, power): rebuild, then see that it took.
    private func rearmAndConfirm() {
        rearm()
        confirmSoon()
    }

    /// True when every pass draws its blur; `heal()` rebuilds them when it is not.
    var armed: Bool { passes.allSatisfy { $0.view.armed } }

    /// Builds the passes only while the stack shows something: at strength 0 it holds no blur views at all (a hidden
    /// header veil costs nothing per frame). The first non-zero strength builds them.
    private func build() {
        passes.forEach { $0.view.stop(); $0.view.removeFromSuperview() }
        passes = []
        guard strength > 0 else { return }
        let radius = SwiftlyBlurCalibration.systemRadius
        for k in SwiftlyEdgeFade.builtLayers(token) {
            let blur = SwiftlyEdgeFade.layerBlur(token, k)
            let count = SwiftlyEdgeFade.passes(blur: blur, systemRadius: radius)
            for _ in 0..<count {
                let pass = SwiftlyBlurPass(style: style)
                pass.ramp.startPoint = CGPoint(x: 0.5, y: fromBottom ? 1 : 0)
                pass.ramp.endPoint = CGPoint(x: 0.5, y: fromBottom ? 0 : 1)
                pass.scalesForRadius = true
                pass.place(in: bounds)
                addSubview(pass)
                passes.append((pass, blur / CGFloat(count).squareRoot(), SwiftlyEdgeFade.layerMask(token, k)))
            }
        }
        aim()
        applyMasks()
        confirmSoon()
    }

    private func aim() {
        let radius = SwiftlyBlurCalibration.systemRadius
        // **The test stand-in must look like the veil.** A test run cannot hold the paused animators (see
        // `SwiftlyBlurPass.setIntensity`), so one pass draws the finished blur instead: the weakest one. Its mask
        // reaches exactly as far down as the veil's blur does, so a test picture shows blurred content under the header
        // and a clear run-out below, like the app (stronger than the app's in the middle, never further down). Only
        // one pass, or the materials' own tint would add up to a plate. Before, only passes aimed at half the system
        // blur stood in; on a phone those end behind the status bar, and every walkthrough picture showed sharp content
        // under the header although the app blurs it (pictures f1 to f3 of the iPhone walkthrough).
        #if DEBUG
        // The gate's control run: a veil that only darkens. The pixel check must call it broken.
        if SwiftlyVeilProbe.noBlur { passes.forEach { $0.view.setIntensity(0) }; return }
        #endif
        // Not on the Mac: its passes are finished blurs at their own scale in every run, there is nothing to stand in for.
        let carrier = SwiftlyBlurPass.scaled ? nil : passes.indices.min { passes[$0].blur < passes[$1].blur }
        let was = arming
        arming = true
        defer { arming = was }
        for i in passes.indices {
            passes[i].view.standsIn = carrier.map { $0 == i }
            passes[i].view.setIntensity(passes[i].blur / radius)
        }
    }

    /// **The self-check.** Rebuilds the passes' animators when one of them no longer draws its blur (`SwiftlyBlurPass.armed`).
    /// Called on every change of strength (each scroll step), on layout, and twice a second by `SwiftlyVeilWatch` while
    /// the veil is on screen. A healthy veil costs a few property reads. While the veil's first frames are still being
    /// confirmed (`confirmSoon`) that loop does the work.
    func heal() {
        guard !isHidden, window != nil, !passes.isEmpty, confirmLink == nil, !arming else { return }
        guard !armed else { return }
        rearm()
        SwiftlyVeilWatch.healed += 1
        SwiftlyVeilWatch.note("rebuilt a \(fromBottom ? "bottom" : "top") veil that had lost its blur (\(SwiftlyVeilWatch.healed) so far)")
        confirmSoon()
    }

    /// **A veil is only done when its layers carry the blur.**
    ///
    /// The partial blur is a paused animation on the pass's layers; an animator alone can say `.active` while the
    /// layers carry nothing and the pass draws the full material (see `SwiftlyBlurPass.setIntensity` for the cause
    /// found). Since that fix the layers carry it from the set-up on. This is the net under it: from the
    /// first frame after a build, after joining a window, after every re-arm and when the veil's page comes to the
    /// front, the veil is looked at frame by frame and armed again until its layers carry the blur. A healthy veil
    /// ends it on its first frame; every time it had to arm goes to the log.
    func confirmSoon() {
        guard confirmLink == nil, window != nil, !passes.isEmpty else { return }
        confirmFrames = 0
        confirmArms = 0
        let link = CADisplayLink(target: self, selector: #selector(confirmStep))
        link.add(to: .main, forMode: .common)
        confirmLink = link
    }
    private var confirmLink: CADisplayLink?
    private var confirmFrames = 0
    private var confirmArms = 0
    private func confirmEnd() { confirmLink?.invalidate(); confirmLink = nil }

    @objc private func confirmStep() {
        confirmFrames += 1
        guard window != nil, !isHidden, !passes.isEmpty else { confirmEnd(); return }
        if armed {
            confirmEnd()
            #if DEBUG
            if SwiftlyVeilProbe.layers {
                // A test stand-in is not the app's blur and must not read as proof of it.
                let what = SwiftlyBlurPass.scaled ? "carries its blur by scale" : SwiftlyBlurPass.noPausedAnimator ? "draws the test stand-in" : "carries its blur"
                let access = "reduce motion \(UIAccessibility.isReduceMotionEnabled ? "on" : "off"), reduce transparency \(UIAccessibility.isReduceTransparencyEnabled ? "on" : "off")"
                NSLog("SwiftlyVeilProof: %@", "\(fromBottom ? "bottom" : "top") veil \(what) (frame \(confirmFrames), armed again \(confirmArms) times; \(access))")
            }
            #endif
            #if DEBUG
            if confirmArms == 0, confirmFrames > 1, SwiftlyVeilWatch.armedLate < 4 {
                SwiftlyVeilWatch.note("a \(fromBottom ? "bottom" : "top") veil's layers showed the blur by themselves at frame \(confirmFrames)")
            }
            #endif
            if confirmArms > 0 {
                SwiftlyVeilWatch.armedLate += 1
                let n = SwiftlyVeilWatch.armedLate
                // Should not happen since the set-up runs with view animations on; the first few go to the log.
                if n <= 4 || n % 50 == 0 {
                    SwiftlyVeilWatch.note("a \(fromBottom ? "bottom" : "top") veil took its blur only when armed again on screen (try \(confirmArms), frame \(confirmFrames); \(n) so far)")
                }
            }
            return
        }
        if confirmFrames > 90 {
            // Never on this system: stop asking the layers, or every veil would be rebuilt for ever.
            confirmEnd()
            SwiftlyBlurPass.layersTellTheTruth = false
            #if DEBUG
            if SwiftlyVeilProbe.layers { NSLog("SwiftlyVeilProof: %@", "\(fromBottom ? "bottom" : "top") veil never carried its blur") }
            #endif
            SwiftlyVeilWatch.note("a veil on screen never showed its blur on its layers (\(confirmArms) tries): layer check off")
            return
        }
        // Armed again on the first frame the veil stands on screen, then every other one, so each arming has a full
        // frame to show. (An arming in the moment of joining the window never takes: see `confirmSoon`.)
        if confirmFrames % 2 == 1 {
            rearm()
            confirmArms += 1
        }
    }

    /// The veil's page is in front (`swiftlyPageInFront`); coming to the front confirms the veil again.
    var pageInFront = true {
        didSet { if pageInFront, !oldValue { confirmSoon() } }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        passes.forEach { $0.view.place(in: bounds) }
        heal()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard let window else { SwiftlyVeilWatch.remove(self); confirmEnd(); return }
        SwiftlyVeilWatch.add(self)
        SwiftlyBlurCalibration.ensure(in: window, style: style) { [weak self] in
            guard let self, SwiftlyBlurCalibration.systemRadius != SwiftlyEdgeFade.nominalSystemRadius else { self?.aim(); return }
            self.build()
        }
        // Back in a window (a tab coming to the front): its animations may have gone with the old one.
        rearm()
        confirmSoon()
    }

    /// 0 to 1. Via the **masks**, never `.opacity` (that would move the views into a drawing layer with no background).
    func setStrength(_ value: Double) {
        let s = min(max(value, 0), 1)
        guard s != strength else { return }
        strength = s
        isHidden = s == 0
        if s > 0, passes.isEmpty { build(); return }
        applyMasks()
        heal()
    }

    private func applyMasks() {
        let a = CGFloat(max(strength, 0))
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for p in passes {
            p.view.ramp.colors = [UIColor.black.withAlphaComponent(a).cgColor, UIColor.black.withAlphaComponent(a).cgColor,
                                  UIColor.clear.cgColor]
            p.view.ramp.locations = [0, NSNumber(value: p.mask.full), NSNumber(value: p.mask.end)]
        }
        CATransaction.commit()
    }
}

/// The progressive blur alone (no tone), for pages that carry their own tone.
public struct SwiftlyProgressiveBlur: UIViewRepresentable {
    let edge: SwiftlyEdge
    let mode: SwiftlyEdgeMode
    var strength: Double
    /// The veil's page is in front (`swiftlyPageInFront`); a change runs the self-check.
    var front = true

    /// A change of `strength` inside an animation runs through the masks frame by frame (never through `.opacity`,
    /// which would take the blur's background away).
    public var animatableData: Double {
        get { strength }
        set { strength = newValue }
    }

    public init(_ edge: SwiftlyEdge, mode: SwiftlyEdgeMode = .phone, strength: Double = 1, front: Bool = true) {
        self.edge = edge
        self.mode = mode
        self.strength = strength
        self.front = front
    }

    public func makeUIView(context: Context) -> UIView {
        let view = SwiftlyBlurStackView(token: SwiftlyEdgeFade.token(edge, mode), fromBottom: edge == .bottom,
                                        style: SwiftlyBlurStyle.thinDark)
        view.setStrength(strength)
        return view
    }

    public func updateUIView(_ view: UIView, context: Context) {
        guard let veil = view as? SwiftlyBlurStackView else { return }
        veil.setStrength(strength)
        veil.pageInFront = front
        veil.heal()
    }
}
#elseif os(macOS)
/// macOS: the same eight masked layers over `NSVisualEffectView`s. **Limit: AppKit has no blur radius.** Every layer blurs
/// with the material's one fixed radius; the radius grows toward the edge only because more masked layers pile up there
/// (each blurs what the ones below already blurred, so radii add in quadrature). It is close to the design's doubling
/// series but not exact, and the material's own tint stacks too.
final class SwiftlyBlurStackView: NSView {
    private let token: BlurToken
    private let fromBottom: Bool
    private var layersOfBlur: [(view: NSVisualEffectView, mask: (full: Double, end: Double))] = []
    private var strength: Double = -1
    private var maskedFor: CGSize = .zero

    init(token: BlurToken, fromBottom: Bool) {
        self.token = token
        self.fromBottom = fromBottom
        super.init(frame: .zero)
        wantsLayer = true
        for k in 0..<token.layers {
            let view = NSVisualEffectView()
            view.material = .hudWindow
            view.blendingMode = .withinWindow
            view.state = .active
            view.appearance = NSAppearance(named: .darkAqua)
            addSubview(view)
            layersOfBlur.append((view, SwiftlyEdgeFade.layerMask(token, k)))
        }
        setStrength(1)
    }
    required init?(coder: NSCoder) { fatalError() }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func layout() {
        super.layout()
        for l in layersOfBlur { l.view.frame = bounds }
        remask()
    }

    /// **The ramp is `maskImage`, never a `CALayer` mask:** a layer mask on an `NSVisualEffectView` is ignored by the window
    /// server's blur, so every layer covered the whole strip as an even grey plate (the "nearly black bar with a mini fade").
    /// The image is drawn at the view's own size, opaque up to `full`, clear from `end` (shares of the height from the edge).
    private func remask() {
        let size = bounds.size
        guard size.width > 0, size.height > 0, size != maskedFor else { return }
        maskedFor = size
        for l in layersOfBlur {
            let image = NSImage(size: size, flipped: false) { rect in
                let top = !self.fromBottom
                let stops: [(Double, CGFloat)] = [(0, 1), (l.mask.full, 1), (l.mask.end, 0)]
                NSGradient(colors: stops.map { NSColor.black.withAlphaComponent($0.1) },
                           atLocations: stops.map { CGFloat($0.0) }, colorSpace: .deviceRGB)?
                    .draw(in: rect, angle: top ? -90 : 90)
                return true
            }
            l.view.maskImage = image
        }
    }

    /// 0 to 1: the whole stack's alpha.
    func setStrength(_ value: Double) {
        let s = min(max(value, 0), 1)
        guard s != strength else { return }
        strength = s
        for l in layersOfBlur { l.view.alphaValue = CGFloat(s) }
    }
}

/// The progressive blur alone (no tone), for pages that carry their own tone.
public struct SwiftlyProgressiveBlur: NSViewRepresentable {
    let edge: SwiftlyEdge
    let mode: SwiftlyEdgeMode
    let strength: Double

    public init(_ edge: SwiftlyEdge, mode: SwiftlyEdgeMode = .phone, strength: Double = 1, front: Bool = true) {
        self.edge = edge
        self.mode = mode
        self.strength = strength
    }

    public func makeNSView(context: Context) -> NSView {
        let view = SwiftlyBlurStackView(token: SwiftlyEdgeFade.token(edge, mode), fromBottom: edge == .bottom)
        view.setStrength(strength)
        return view
    }

    public func updateNSView(_ view: NSView, context: Context) { (view as? SwiftlyBlurStackView)?.setStrength(strength) }
}
#endif

/// The veil at one screen edge: the progressive blur plus the approved tone, nearly opaque at the edge and clear at its far
/// end, so it has no line and no edge. **The dark tone is laid over the blur** because every system material carries a
/// light layer; the blur alone would brighten the edge to grey.
///
/// - `.top`: the token's 8 layers (`blur.bar-top`), strength grows with `strength` (quadratically, so the edge is never
///   brighter than before the scroll started); the tone is full after a third of the ramp. Hangs from the top edge, runs
///   under the status bar. Tone: `head-fade` on iPhone, `head-fade-large` on iPad (regular width) and Mac.
/// - `.bottom`: the same 8 layers (`blur.bar-bottom`) plus the tone. The box is the tab bar's height with the fade hanging
///   out above it.
extension EnvironmentValues {
    /// **How much further down the top veil runs** on a page whose header carries more rows than the title (Live TV: chips,
    /// time rail, status line). The whole ramp stretches, so the blur still has no edge (it runs a little
    /// further down with the content).
    @Entry public var swiftlyTopVeilReach: CGFloat = 0
    /// **How much further down the blur alone runs than the shade.** The ramp of the blur ends at about 60 percent of the
    /// veil, the shade at its foot: behind a row of capsules at the header's foot the list would be dark and still sharp.
    /// With this the blur reaches them and the first row below keeps its light.
    @Entry public var swiftlyTopVeilBlurReach: CGFloat = 0
    /// **The page this veil belongs to is in front.** A page frame sets it for pages that stay alive behind another one
    /// (the tabs). When it turns true the veil checks its blur again at once (`SwiftlyBlurStackView.heal`).
    @Entry public var swiftlyPageInFront: Bool = true
    /// **How tall the bar is above this page's header** (the system's status or title bar plus the frame's own bar row;
    /// 0 in a sheet), measured by the page frame (`swiftlyTopVeilMeasured()`). The top veil's token height is its length
    /// on the reference phone, bar included; with another bar the veil is that much longer or shorter, so it always
    /// ends the same distance under the bar. `nil`: not measured, the token's full height.
    @Entry public var swiftlyTopVeilBar: CGFloat? = nil
}

extension View {
    /// **Measures the system's bar for the page's top veil.** A page frame puts it on its outermost view, outside its
    /// header's inset (inside, the header counts as bar and the veil grows with every header row). Without it the veil
    /// has the token's full height everywhere: right on the phone's full-screen pages, far too long in a sheet, where
    /// no status bar stands above the header (the veil would run far down the sheet).
    ///
    /// `ownBar`: how much room the frame itself keeps above its title row, on top of the system's bar (see
    /// `SwiftlyTopVeilMeasure`). 0 where the title row starts right under the system's bar.
    public func swiftlyTopVeilMeasured(ownBar: CGFloat = 0) -> some View { modifier(SwiftlyTopVeilMeasure(ownBar: ownBar)) }
}

/// **The bar the top veil is measured against is everything above the header's title row.** On the phone that is the
/// system's bar alone: the title starts right under it, and the token's veil is drawn for exactly that. The wide
/// layouts (iPad at full width, Mac) have a short system bar or none, yet their title rows start as low as the phone's
/// or lower: under the search row on a tab page, under the header's top margin in the profile's columns. Cut to the
/// system's bar alone, the veil ended above the title there and content ran sharp behind it (iPad: the blur ended under the
/// search row; Mac profile: content stayed sharp behind the title). So the frame says
/// how much room it keeps above its title row (`ownBar`), and the veil is the same, point for point, at the title on
/// every device. A header that starts right under the bar (a title page's way back, a sheet) passes 0 and keeps the
/// veil it had.
private struct SwiftlyTopVeilMeasure: ViewModifier {
    let ownBar: CGFloat
    @State private var bar: CGFloat?

    func body(content: Content) -> some View {
        content
            .environment(\.swiftlyTopVeilBar, bar.map { $0 + ownBar })
            .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.top } action: { bar = $0 }
    }
}

/// **The top veil of a page: the app's one top blur.** Content that scrolls under the status bar and the page's header
/// runs through it. It hangs from the top edge of the screen (never from a header, whose height and place differ from
/// page to page), has the token's height (`blur.bar-top`) and comes up with the scroll over `backdrop.header.full-scroll`
/// points. Only the page frames place it (`TabPage`, `Subpage` and their twins), behind their header and over their
/// content; a page or a header never builds its own. `Werkzeuge/check-top-veil.py` holds that line.
public struct SwiftlyTopVeil: View {
    private let strength: Double
    private let tone: Color
    private let together: Bool

    /// - strength: 0 (clear, at rest) to 1 (full).
    /// - together: the shade and the blur follow `strength` in step (a veil that is faded in by time); else the shade
    ///   leads and the blur follows, which suits a veil that follows the finger.
    public init(strength: Double, tone: Color = SwiftlyTokens.Colors.surfaceBase.color, together: Bool = false) {
        self.strength = min(max(strength, 0), 1)
        self.tone = tone
        self.together = together
    }

    /// The veil for a scroll distance: the one rule every page follows.
    public init(scrolled: CGFloat, tone: Color = SwiftlyTokens.Colors.surfaceBase.color) {
        self.init(strength: Self.strength(scrolled: scrolled), tone: tone)
    }

    /// Clear at rest, full after `backdrop.header.full-scroll` points.
    public static func strength(scrolled: CGFloat) -> Double {
        Double(min(max(scrolled / SwiftlyTokens.Backdrop.headerFullScroll, 0), 1))
    }

    public var body: some View {
        #if DEBUG
        if SwiftlyVeilProbe.ownOff { Color.clear } else { SwiftlyEdgeBlur(.top, strength: strength, tone: tone, together: together) }
        #else
        SwiftlyEdgeBlur(.top, strength: strength, tone: tone, together: together)
        #endif
    }
}

extension View {
    /// **The page's top edge belongs to the top veil alone.** Since iOS 26 the system lays its own scroll edge effect (a
    /// blur and a shade in a backdrop layer) over the top of every scroll view that runs under the status bar. With our
    /// veil that made two blurs on one edge, and the system's comes and goes by its own rules (not inside a zoom's
    /// portal, not until a page has fully opened), so the edge looked different from page to page. Every page frame
    /// switches it off for its content; the veil is `SwiftlyTopVeil`.
    @ViewBuilder public func swiftlyTopEdgeIsOurs() -> some View {
        #if os(iOS)
        if #available(iOS 26.0, *) {
            #if DEBUG
            if SwiftlyVeilProbe.systemOn { self } else { scrollEdgeEffectHidden(true, for: .top) }
            #else
            scrollEdgeEffectHidden(true, for: .top)
            #endif
        } else {
            self
        }
        #else
        self
        #endif
    }
}

#if DEBUG
/// Proof runs only (developer builds): `SWIFTLY_VEIL_PROBE=own-off` draws no veil of ours (top and bottom), `system-on` leaves the
/// system's scroll edge effect on, `own-off,system-on` shows what the system draws alone. `Werkzeuge/blur-guard.sh`
/// uses it to prove which blur is whose, `layers` to hear from every veil that its layers carry the blur, and `no-blur`
/// as its control.
public enum SwiftlyVeilProbe {
    private static let words = (ProcessInfo.processInfo.environment["SWIFTLY_VEIL_PROBE"] ?? "").split(separator: ",")
    public static let ownOff = words.contains("own-off")
    public static let systemOn = words.contains("system-on")
    /// `layers`: every veil says in the system log whether its layers carry the blur (read by `blur-guard.sh`).
    public static let layers = words.contains("layers")
    /// `no-blur`: the veils keep their dark ramp and draw no blur: the broken look "dark, not blurred" on purpose, so the
    /// gate can prove with every run that its check notices it.
    public static let noBlur = words.contains("no-blur")
    /// `mac-paused`: the Mac's veils use the paused animators again, as before that change (they draw the full blur there).
    public static let macPaused = words.contains("mac-paused")
}
#endif

public struct SwiftlyEdgeBlur: View {
    private let edge: SwiftlyEdge
    private let strength: Double
    private let tone: Color
    private let forcedMode: SwiftlyEdgeMode?
    /// Top veil only: shade and blur in step with `strength` (see `SwiftlyTopVeil`).
    private let together: Bool
    /// **A cold start draws no veil until the first content frame stands** (`SwiftlyVeilGate`), then it comes up once.
    private let gate = SwiftlyVeilGate.shared
    /// Extra length of the top veil for a page whose header carries more rows (`swiftlyTopVeilReach`).
    @Environment(\.swiftlyTopVeilReach) private var topReach
    @Environment(\.swiftlyTopVeilBlurReach) private var blurReach
    @Environment(\.swiftlyTopVeilBar) private var bar
    @Environment(\.swiftlyPageInFront) private var front

    /// The token's height is the veil's length on the reference phone, whose bar is this tall (Dynamic Island).
    static let referenceBar: CGFloat = 62
    /// How much shorter the bar above this page is than the reference phone's: that much of the veil's top is cut off,
    /// so under the bar the veil is the same, point for point, on every device and in a sheet (no bar at all).
    private var topCut: CGFloat { max(Self.referenceBar - (bar ?? Self.referenceBar), 0) }
    /// The veil's own length: the token's plus the page's reach, and longer by what a taller bar takes.
    private var topLength: CGFloat {
        SwiftlyEdgeFade.height(.top, mode: mode) + topReach + max((bar ?? Self.referenceBar) - Self.referenceBar, 0)
    }

    /// The veil's share while the gate is held (0) or open (1), animated by the `blurIn` role.
    /// Held: not zero but a hair (`SwiftlyPending.veilWarm`), so the blur passes exist and draw once under the plain ground; the
    /// first use of a blur in a process is a hitch, and it must not land on a frame that shows the page.
    private var arrival: Double { gate.open ? 1 : SwiftlyPending.veilWarm }
    private var arrivalMotion: Animation { SwiftlyMotion.blurIn }

    /// `mode: nil` picks it from the device: big screens get `.large` on the top veil, the rest `.phone`.
    public init(_ edge: SwiftlyEdge, strength: Double = 1, tone: Color = SwiftlyTokens.Colors.surfaceBase.color,
                mode: SwiftlyEdgeMode? = nil, together: Bool = false) {
        self.edge = edge
        self.strength = strength
        self.tone = tone
        self.forcedMode = mode
        self.together = together
    }

    private var mode: SwiftlyEdgeMode {
        if let forcedMode { return forcedMode }
        guard edge == .top else { return .phone }
        #if os(macOS)
        return .large
        #elseif os(iOS)
        // The iPad is the phone with more room: the phone's dark veil, not the lighter large one, which turned light towards
        // the top over dark pages (the veil has to get darker towards the top there).
        return .phone
        #else
        return .phone
        #endif
    }

    public var body: some View {
        switch edge {
        case .top: top
        case .bottom: bottom
        }
    }

    private var top: some View {
        Color.clear
            .overlay(alignment: .top) {
                ZStack(alignment: .top) {
                    // Following the finger the shade is full after a third of the way and the blur grows with the square: fine
                    // under a finger, but faded in by time it read as two things one after the other (Mac: they
                    // have to arrive together). `together` gives both the same share.
                    SwiftlyProgressiveBlur(.top, mode: mode, strength: (together ? strength : strength * strength) * arrival, front: front)
                        .frame(height: topLength + blurReach)
                    LinearGradient(stops: SwiftlyEdgeFade.gradientStops(.top, tone: tone, underBlur: true, mode: mode),
                                   startPoint: .top, endPoint: .bottom)
                        .frame(height: topLength)
                        .opacity((together ? strength : min(1, strength * 3)) * arrival)
                }
                .animation(arrivalMotion, value: gate.open)
                .frame(height: topLength + blurReach, alignment: .top)
                // A window onto the veil's lower part where the bar is shorter (see `topCut`).
                .frame(height: max(topLength + blurReach - topCut, 0), alignment: .bottom)
                .clipped()
                #if DEBUG
                // Proof runs: which bar this veil is measured against (read by the blur walk).
                .onChange(of: bar, initial: true) {
                    guard SwiftlyVeilProbe.layers else { return }
                    NSLog("SwiftlyVeilBar: top veil bar \(bar.map { String(Int($0.rounded())) } ?? "none") cut \(Int(topCut.rounded())) length \(Int(topLength.rounded()))")
                }
                #endif
            }
            .ignoresSafeArea(edges: .top)
            .allowsHitTesting(false)
    }

    private var bottom: some View {
        // The design's stops measured from the bottom edge; the gradient runs top to bottom, so flip them.
        let stops = SwiftlyEdgeFade.gradientStops(.bottom, tone: tone, underBlur: true).reversed()
            .map { Gradient.Stop(color: $0.color, location: 1 - $0.location) }
        return ZStack {
            #if DEBUG
            if !SwiftlyVeilProbe.ownOff {
                SwiftlyProgressiveBlur(.bottom, strength: arrival, front: front)
                LinearGradient(stops: stops, startPoint: .top, endPoint: .bottom).opacity(arrival)
            }
            #else
            SwiftlyProgressiveBlur(.bottom, strength: arrival, front: front)
            LinearGradient(stops: stops, startPoint: .top, endPoint: .bottom).opacity(arrival)
            #endif
        }
        // **The bottom veil comes in one step** when the gate opens: animated, the bar stood brighter over the first page
        // for the length of the spring (it has to be there at once).
        .transaction { $0.animation = nil }
        .frame(height: SwiftlyEdgeFade.height(.bottom))
        // Dropped a little below the bar's top (the opaque bottom just runs off the screen edge).
        .offset(y: SwiftlyTokens.Size.blurBarBottomDrop)
        // The box is the bar's own height with the fade hanging out above it: a taller box would be centred on the bar and
        // push the opaque bottom off the screen.
        .frame(height: SwiftlyTokens.Size.tabBar, alignment: .bottom)
        .frame(maxHeight: .infinity, alignment: .bottom)
        .allowsHitTesting(false)
    }
}

/// **The edge veil on a side edge**: the bottom veil (the tab bar's: blur and shade, opaque at the screen edge, fading
/// inwards) turned a quarter turn, so it hangs from the trailing edge, full height. The iPhone Duo's closed screen has the
/// system's status column there; the page runs under it and this veil is what it stands on. Same component and same
/// numbers as the bottom one, only turned.
public struct SwiftlySideVeil: View {
    private let overhang: CGFloat

    /// - overhang: how much of the veil's opaque end hangs past the screen edge, so the fade that is left reaches less far in.
    public init(overhang: CGFloat = 0) { self.overhang = overhang }

    public var body: some View {
        let length = SwiftlyEdgeFade.height(.bottom)
        GeometryReader { geo in
            SwiftlyEdgeBlur(.bottom)
                .frame(width: geo.size.height, height: length)
                // Counter-clockwise: the screen edge the veil is opaque at (bottom) turns into the trailing one.
                .rotationEffect(.degrees(-90))
                .frame(width: length, height: geo.size.height)
                .offset(x: overhang)
        }
        .frame(width: length)
        .allowsHitTesting(false)
    }
}
