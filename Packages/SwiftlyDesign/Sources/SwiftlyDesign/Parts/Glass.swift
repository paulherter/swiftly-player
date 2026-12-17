import SwiftUI

// One glass for the whole app (recipe: Gestaltung/Redesign-2026-12/SWIFTLY-GLAS.md). It is not Liquid Glass and needs
// none: a dark tint over a blur and a hairline rim, flat inside. Every button disc, chip, segment, menu and
// sheet from below takes it through `swiftlyGlass`; no other part builds its own material or button surface.
// Not glass (own looks): the tab bar, the mini player, the veil behind the hold menu.

/// The three levels of the glass (plus the sheet from below, which only differs by its shadow).
public enum SwiftlyGlass {
    public enum Level: Sendable, Equatable {
        /// Round or capsule buttons (back, share, more, the player's buttons), 40 pt.
        case knopf
        /// Segments and filters (Programm / Alle Sender, Filme / Serien / Folgen).
        case chip
        /// Pop-up menus.
        case menue
        /// Sheets from below (same tint and shadow as the menus).
        case blatt
        /// The player's full-screen menu: the sheet's tint and blur, no shadow, always on a shape without corners.
        case vollbild

        var tint: ColorToken {
            switch self {
            case .knopf: SwiftlyTokens.Colors.glassButton
            case .chip: SwiftlyTokens.Colors.glassChip
            case .menue: SwiftlyTokens.Colors.glassMenu
            case .blatt, .vollbild: SwiftlyTokens.Colors.glassSheet
            }
        }
        /// The blur radius behind the glass: small glass (buttons, chips, pills) takes `blur.glass-small` (8), so the picture
        /// shows through; menus and sheets take `blur.glass` (20).
        var blurRadius: CGFloat {
            switch self {
            case .knopf, .chip: SwiftlyTokens.Blur.glassSmall.radius
            case .menue, .blatt: SwiftlyTokens.Blur.glass.radius
            // The full-screen glass at the screen's scale: the TV's screen is twice as many points wide, so the same radius
            // left the picture behind it sharp and bright; doubled it is as calm as on the iPad.
            case .vollbild: SwiftlyTokens.Blur.glass.radius * SwiftlyPending.sheetTV
            }
        }
        /// Large glass (menus, sheets) takes an even hairline („lieber flacher … grade auf ganz großen Elementen“).
        var large: Bool { self == .menue || self == .blatt || self == .vollbild }
        /// Glass that ends at the screen's edge (the full-screen menu): no rim (a hairline along the screen edge reads as a
        /// frame, „ganz rechts und ganz unten … so eine kleine Kante“), no shape mask, and the blur pass reaches
        /// past its bounds so no edge of the blur is ever on screen.
        var edgeToEdge: Bool { self == .vollbild }
        var shadow: ShadowToken {
            switch self {
            case .knopf, .chip: SwiftlyTokens.Shadows.glassSmall
            case .menue, .blatt: SwiftlyTokens.Shadows.glassSheet
            case .vollbild: SwiftlyTokens.Shadows.glassSmall
            }
        }
    }

    /// Rim along 135 degrees (`backdrop.glass.rim`): from the top left to the bottom right.
    static var rim: Gradient { gradient(SwiftlyTokens.Backdrop.glassRim) }
    /// The even hairline of large glass (`backdrop.glass.rim-large`).
    /// Rim direction from `backdrop.glass.rim-angle`, CSS convention (180 = top to bottom, 135 = top left to bottom right).
    static var rimStart: UnitPoint { rimPoint(SwiftlyTokens.Backdrop.glassRimAngle + 180) }
    static var rimEnd: UnitPoint { rimPoint(SwiftlyTokens.Backdrop.glassRimAngle) }
    private static func rimPoint(_ degrees: CGFloat) -> UnitPoint {
        let r = degrees * .pi / 180
        return UnitPoint(x: 0.5 + sin(r) / 2, y: 0.5 - cos(r) / 2)
    }
    static var rimLarge: Gradient { gradient(SwiftlyTokens.Backdrop.glassRimLarge) }

    private static func gradient(_ stops: [BackdropStop]) -> Gradient {
        Gradient(stops: stops.map { .init(color: .white.opacity($0.alpha), location: $0.at) })
    }
}

private struct SwiftlyGlassModifier<S: InsettableShape>: ViewModifier {
    let level: SwiftlyGlass.Level
    let shape: S
    let pressed: Bool
    /// How far the backdrop blur has grown, 0 to 1 (the sheet from below opens from no blur to the full one).
    let blur: CGFloat
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// The hairline in device pixels: 0.5 pt is 1.5 px on a 3× phone; the TV draws at 1× and is seen from 3 m, so 2 pt.
    private static var rimWidth: CGFloat {
        #if os(tvOS)
        SwiftlyTokens.Backdrop.glassRimWidth * 4
        #else
        SwiftlyTokens.Backdrop.glassRimWidth
        #endif
    }

    private var blurred: Bool { !(reduceTransparency || ProcessInfo.processInfo.isLowPowerModeEnabled) }

    @ViewBuilder private var backdropBlur: some View {
        #if os(iOS) || os(tvOS)
        SwiftlyGlassBlur(shape: shape, radius: level.blurRadius, progress: blur, edgeToEdge: level.edgeToEdge)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        #else
        shape.fill(.ultraThinMaterial).environment(\.colorScheme, .dark).opacity(Double(blur))
        #endif
    }

    func body(content: Content) -> some View {
        content
            .background {
                ZStack {
                    // Layer 1: shadow (under everything).
                    let shadow = level.shadow
                    if shadow.color.alpha > 0 {
                        shape.fill(Color.black.opacity(0.001))
                            .shadow(color: shadow.color.color, radius: shadow.blur / 2, x: 0, y: shadow.y)
                    }
                    // Layer 2: the backdrop blur at the token's radius (no fixed system material, which brings its own grey veil and a
                    // radius far above 8). Without it (reduce transparency, low power) the tint turns nearly opaque.
                    if blurred { backdropBlur }
                    // Layer 3: the dark tint.
                    shape.fill(level.tint.color.opacity(blurred ? 1 : SwiftlyTokens.Backdrop.glassFallback))
                    // No sheen and no gradient inside the glass („kein Verlauf … da drin“); depth only from the rim.
                    // Pressed: the pressed overlay on top of the tint.
                    if pressed { shape.fill(SwiftlyTokens.Colors.glassPlayerPressed.color) }
                    #if os(tvOS)
                    // On the TV a disc sits on a dark page, not on video: the dark tint alone vanished from 3 m (contrast 1.1:1).
                    // contrast 1.1:1). It takes the glass's own lit layer (the pressed tone) at rest instead.
                    if !pressed, level == .knopf { shape.fill(SwiftlyTokens.Colors.glassPlayerPressed.color) }
                    #endif
                }
            }
            // Layer 5: the hairline rim along the rim angle; large glass takes its fainter stops. None at the screen's edge.
            .overlay {
                if !level.edgeToEdge {
                    shape.strokeBorder(LinearGradient(gradient: level.large ? SwiftlyGlass.rimLarge : SwiftlyGlass.rim, startPoint: SwiftlyGlass.rimStart, endPoint: SwiftlyGlass.rimEnd),
                                       lineWidth: Self.rimWidth)
                        .allowsHitTesting(false)
                }
            }
            .scaleEffect(SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedGlass, pressed: pressed, reduceMotion: reduceMotion))
    }
}

extension View {
    /// The one glass of the app. `pressed`: the pressed overlay and the press scale (for buttons whose style knows it).
    /// `blur`: optional progress of the backdrop blur (0 = none, 1 = full), for the sheet that opens from no blur to the full one.
    public func swiftlyGlass<S: InsettableShape>(_ level: SwiftlyGlass.Level, in shape: S, pressed: Bool = false, blur: CGFloat = 1) -> some View {
        modifier(SwiftlyGlassModifier(level: level, shape: shape, pressed: pressed, blur: blur))
    }
}

#if os(iOS) || os(tvOS)
/// The glass's backdrop blur at a radius from the tokens. A `UIVisualEffectView` pass aimed through the public intensity
/// trick (`SwiftlyBlurPass`: a property animator paused at radius / measured system radius), clipped by the glass's own
/// shape as the layer mask on the view itself (a SwiftUI mask would leave no backdrop to blur). No private API.
/// `progress` 0 to 1 grows the radius from none to the token's (the sheet from below); SwiftUI animates it frame by frame.
/// The saturation of the token (1.6) is the one part the public API cannot reach: the system material brings its own,
/// scaled with the intensity.
struct SwiftlyGlassBlur<S: Shape>: UIViewRepresentable {
    let shape: S
    let radius: CGFloat
    var progress: CGFloat
    /// Glass at the screen's edge: no mask, the pass reaches `2 × radius` past the bounds (see `Level.edgeToEdge`).
    var edgeToEdge = false

    var animatableData: CGFloat {
        get { progress }
        set { progress = newValue }
    }

    func makeUIView(context: Context) -> SwiftlyGlassBlurHost { SwiftlyGlassBlurHost() }

    func updateUIView(_ host: SwiftlyGlassBlurHost, context: Context) {
        let shape = shape
        host.pathMaker = { shape.path(in: $0).cgPath }
        host.overhang = edgeToEdge ? 2 * radius : 0
        host.radius = radius * min(max(progress, 0), 1)
    }
}

final class SwiftlyGlassBlurHost: UIView {
    private let pass = SwiftlyBlurPass(style: SwiftlyBlurStyle.thinDark)
    private let outline = CAShapeLayer()
    private var observer: NSObjectProtocol?
    var pathMaker: ((CGRect) -> CGPath)? { didSet { setNeedsLayout() } }
    var radius: CGFloat = 0 { didSet { if radius != oldValue { aim() } } }
    /// How far the pass reaches past the bounds (0: clipped by the shape). A blur samples nothing past its own edge, so a
    /// pass that ends at the screen's edge shows a lighter strip there; one that ends off screen does not.
    var overhang: CGFloat = 0 { didSet { if overhang != oldValue { setNeedsLayout() } } }

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
        // The Mac cannot pause a blur at a radius: there the pass takes the radius from its scale, like the veils
        // (`SwiftlyBlurPass.scaled`). Without it every glass on the Mac had the system's full blur (30 instead of 8 or 20).
        pass.scalesForRadius = true
        pass.layer.mask = outline
        addSubview(pass)
        #if DEBUG
        SwiftlyBlurProofSwitch.install()
        observer = NotificationCenter.default.addObserver(forName: SwiftlyBlurProofSwitch.changed, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.aim() }
        }
        #endif
    }
    required init?(coder: NSCoder) { fatalError() }

    isolated deinit {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        pass.stop()
    }

    private func aim() {
        pass.setIntensity(min(radius / SwiftlyBlurCalibration.systemRadius, 1))
        // A pass that takes its radius from its scale changes its own size with the radius: place it and its outline anew.
        if SwiftlyBlurPass.scaled { setNeedsLayout() }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if overhang > 0 {
            pass.place(in: bounds.insetBy(dx: -overhang, dy: -overhang))
            pass.layer.mask = nil
        } else {
            pass.place(in: bounds)
            pass.layer.mask = outline
            outline.frame = pass.bounds
            // The outline is a shape in the pass's own points: as much larger as the pass is drawn smaller.
            var grow = CGAffineTransform(scaleX: 1 / pass.drawnScale, y: 1 / pass.drawnScale)
            outline.path = pathMaker?(bounds).copy(using: &grow)
        }
        CATransaction.commit()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        #if DEBUG
        if overhang > 0 { SwiftlyGlassProbe.shared.track(self, inWindow: window != nil) }
        #endif
        guard let window else { return }
        SwiftlyBlurCalibration.ensure(in: window, style: SwiftlyBlurStyle.thinDark) { [weak self] in self?.aim() }
        aim()
    }

    #if DEBUG
    /// Probe only: the pass's animator, to log whether the blur still scrubs.
    var probeState: String {
        let f = pass.probeFraction
        return f.map { String(format: "%.3f", $0) } ?? "-"
    }
    #endif
}

#if DEBUG
/// Proof runs only (`SWIFTLY_GLASS_PROBE=<file>`): while a full-screen glass is in a window, one row per frame with the frame
/// time and the glass's frame in the window (presentation tree, so a scale or an offset in flight is in it), plus the
/// marks the sheet writes (`open`, `close`) and `gone` when the glass leaves the window. A test slices the rows by the
/// marks and asserts the glass never fell short of the screen and the close ran as smoothly as the open. XCUITest itself
/// cannot sample during an animation: it waits for the app to be idle before every step.
@MainActor
final class SwiftlyGlassProbe {
    static let shared = SwiftlyGlassProbe()
    private static let path = ProcessInfo.processInfo.environment["SWIFTLY_GLASS_PROBE"]
    private weak var host: SwiftlyGlassBlurHost?
    private var link: CADisplayLink?
    private var last: CFTimeInterval = 0

    var active: Bool { Self.path != nil }

    func mark(_ name: String) {
        guard active else { return }
        write(String(format: "mark\t%@\t%.4f\n", name, CACurrentMediaTime()))
    }

    func track(_ view: SwiftlyGlassBlurHost, inWindow: Bool) {
        guard active else { return }
        if inWindow {
            host = view
            if link == nil {
                last = 0
                let l = CADisplayLink(target: self, selector: #selector(tick(_:)))
                l.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
                l.add(to: .main, forMode: .common)
                link = l
            }
        } else if host === view || host == nil {
            write(String(format: "gone\t\t%.4f\n", CACurrentMediaTime()))
            link?.invalidate(); link = nil; host = nil
        }
    }

    @objc private func tick(_ l: CADisplayLink) {
        defer { last = l.timestamp }
        guard let host, let window = host.window else { return }
        let from = host.layer.presentation() ?? host.layer
        let to = window.layer.presentation() ?? window.layer
        let f = from.convert(from.bounds, to: to)
        let w = window.bounds
        let dt = last > 0 ? (l.timestamp - last) * 1000 : 0
        write(String(format: "frame\t\t%.4f\t%.1f\t%.1f\t%.1f\t%.1f\t%.1f\t%.0f\t%.0f\t%@\n", l.timestamp, dt,
                     f.minX, f.minY, f.maxX, f.maxY, w.width, w.height, host.probeState))
    }

    private func write(_ line: String) {
        guard let path = Self.path else { return }
        let data = Data(line.utf8)
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() }
        else { try? data.write(to: URL(fileURLWithPath: path)) }
    }
}
#endif

#if DEBUG
/// Proof runs only: a run that must navigate quickly draws the finished system blur (a paused animator keeps XCUITest from
/// ever finding the app idle). Around a picture it posts these two Darwin notifications and the blur is aimed at its token
/// radius for the picture, then finished again.
enum SwiftlyBlurProofSwitch {
    static let changed = Notification.Name("SwiftlyBlurModeChanged")
    nonisolated(unsafe) private static var installed = false
    static func install() {
        guard !installed else { return }
        installed = true
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        for name in ["de.swiftly.proof.realblur.on", "de.swiftly.proof.realblur.off"] {
            CFNotificationCenterAddObserver(center, nil, { _, _, n, _, _ in
                let real = (n?.rawValue as String?)?.hasSuffix(".on") == true
                Task { @MainActor in
                    SwiftlyBlurPass.noPausedAnimator = !real
                    NotificationCenter.default.post(name: SwiftlyBlurProofSwitch.changed, object: nil)
                }
            }, name as CFString, nil, .deliverImmediately)
        }
    }
}
#endif
#endif
