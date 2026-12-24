import JellyfinKit
import QuartzCore
import SwiftlyDesign
import SwiftUI
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

// **Winter's snowfall** (looks list round 3, 10.12.; drawn by Core Animation since 21.12.).
//
// Only on the root pages of Start, Filme, Serien, Suche, Live TV and Anfragen (`Region.snows`), never in the profile, the
// settings, the player, menus or sheets. Almost all of the snow falls **behind** the content (a layer under the page:
// posters, tiles and text cover it); only a few crystals fall in front. The phone's motion sensors steer nothing.
//
// **All numbers (size, amount, speed, depth, blur) live in `design/tokens/snow.json`**, generated into
// `SnowRecipe` (`Werkzeuge/gen-snow-recipe.py`); this file has none of its own.
//
// **How it is drawn** (Rust-Pool/abn9-schnee-belege/REZEPT.md): every flake is a small layer whose fall and sideways
// way are Core Animation animations computed once from the shared field (`SnowField`, the same as desktop and
// Android). They run in the render server, at the display's own rate, whatever the main thread is doing (a page
// loading, Live TV's guide, a sheet opening). Until 21.12. every page drew its flakes itself in a `TimelineView` +
// `Canvas` capped at 30 fps on the main thread, from one shared field that every canvas re-seeded when its size
// differed: on Apple TV that kept the flakes in a corner at a few frames a second, and on iPhone and Mac they stood
// still. A `CAEmitterLayer` in between never moved its particles in the simulator.
//
// One rule makes the depth of the dots behind the content (snow.json, `SnowField`): small, soft, slow and pale far
// away, bigger, sharper and brighter near. In front fall a few sharp six-armed crystals of their own. The flakes come from a seeded hash,
// rare soft gusts carry the near flakes further than the far ones.
//
// A layer is created full (it starts a whole fall in the past), keeps its flakes while hidden or paused (the page
// behind, the player, the background, Low Power Mode) and goes on from there. With "Reduce Motion" it shows one still
// snow picture; with the "Schneefall" switch off there is none.

extension View {
    /// **Snow over a page** when the worn look snows (Winter, in its window, "Schneefall" on; still with "Reduce Motion").
    /// `active`: the page is the one in front; a page behind keeps its snow hidden and paused, so it never starts anew.
    func snowFall(active: Bool = true) -> some View { modifier(SnowFallFrame(active: active)) }
}

extension EnvironmentValues {
    @Entry var seasonSnowAllowed = true
}

extension Region {
    /// The sections whose root page snows: Start, Filme, Serien, Suche, Live TV and Anfragen.
    var snows: Bool {
        #if os(tvOS)
        switch self {
        case .start, .movies, .seriesList, .search, .live: true
        default: false
        }
        #elseif os(macOS)
        switch self {
        case .start, .movies, .seriesList, .live, .requests: true
        default: false
        }
        #else
        switch self {
        case .start, .movies, .seriesList, .search, .liveTv, .requests: true
        default: false
        }
        #endif
    }
}

private struct SnowFallFrame: ViewModifier {
    let active: Bool
    @Environment(\.seasonSnowAllowed) private var seasonSnowAllowed
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var phase
    @State private var lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled

    /// The look snows at all (its window, the switch). Reduce Motion makes it a still picture; Low Power Mode and the
    /// background only pause it.
    private var snows: Bool {
        let store = LookStore.shared
        let look = store.palette.look
        guard seasonSnowAllowed, LookEffects.kind(of: look) == .snow else { return false }
        let context = LookEffects.Context(look: look, now: LookClock.now, switchOn: store.effectsOn, playing: false,
                                          reduceMotion: false, lowPower: false, foreground: true)
        return LookEffects.batBlock(on: .home, context) == nil
    }

    func body(content: Content) -> some View {
        let snows = snows
        let running = active && phase != .background && !lowPower && !AppModel.only.playerOpen
        content
            // Behind the page's content: posters, tiles and text cover the flakes.
            .background { if snows { layer(front: false, running: running) } }
            // The few flakes in front.
            .overlay { if snows { layer(front: true, running: running) } }
            #if DEBUG
            .task(id: "\(snows) \(active) \(running) \(reduceMotion)") {
                AppLog.writeOut("[Schnee] zeigt \(snows) vorn \(active) läuft \(running) still \(reduceMotion)")
            }
            #endif
            .onReceive(NotificationCenter.default.publisher(for: .NSProcessInfoPowerStateDidChange)
                .receive(on: DispatchQueue.main)) { _ in
                lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
            }
    }

    @ViewBuilder private func layer(front: Bool, running: Bool) -> some View {
        Group {
            if reduceMotion { SnowStill(front: front) } else { SnowLayer(front: front, running: running) }
        }
            .opacity(active ? 1 : 0)
            .animation(SwiftlyMotion.animation(.standard, reduceMotion: reduceMotion), value: active)
            .ignoresSafeArea()
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

// MARK: - The layer

/// **One of the two snow layers of a page**: `front` the few crystals over the content, otherwise the rest behind it.
/// Paused, it keeps its flakes where they are and goes on from there.
struct SnowLayer {
    let front: Bool
    let running: Bool
}

#if canImport(UIKit)
extension SnowLayer: UIViewRepresentable {
    func makeUIView(context: Context) -> SnowHostView { SnowHostView(front: front) }
    func updateUIView(_ view: SnowHostView, context: Context) { view.snow.want(running) }
}

final class SnowHostView: UIView {
    let snow: SnowFlakeField

    init(front: Bool) {
        snow = SnowFlakeField(front: front)
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        backgroundColor = .clear
        layer.addSublayer(snow.root)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        snow.layout(in: bounds)
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        // Off screen (a page that is gone) it lets go of the shared snow clock.
        snow.attach(window != nil)
        #if DEBUG
        countFrames()
        #endif
    }

    #if DEBUG
    /// Proof hook `-SwiftlySnowFrames`: the app's own frame clock while the back layer is on screen. Once a second one log
    /// row with the frames and every gap over 34 ms (wall-clock end time), to tell the app's hitches from a recorder's.
    private var link: CADisplayLink?
    private var frames: [CFTimeInterval] = []
    private func countFrames() {
        guard !snow.front, ProcessInfo.processInfo.arguments.contains("-SwiftlySnowFrames") else { return }
        link?.invalidate()
        link = nil
        guard window != nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(tick(_:)))
        link.add(to: .main, forMode: .common)
        self.link = link
    }
    @objc private func tick(_ link: CADisplayLink) {
        frames.append(link.timestamp)
        guard let first = frames.first, link.timestamp - first >= 1 else { return }
        let gaps = zip(frames, frames.dropFirst()).filter { $1 - $0 > 0.034 }
        let wall = Date().timeIntervalSince1970 - (CACurrentMediaTime() - link.timestamp)
        let rows = gaps.map { String(format: "%.0fms@%.3f", ($1 - $0) * 1000, wall - (link.timestamp - $1)) }
        AppLog.writeOut("[Schnee] Bilder \(frames.count - 1) in \(String(format: "%.3f", link.timestamp - first)) s, Lücken \(rows)")
        frames = [link.timestamp]
    }
    #endif
}
#else
extension SnowLayer: NSViewRepresentable {
    func makeNSView(context: Context) -> SnowHostView { SnowHostView(front: front) }
    func updateNSView(_ view: SnowHostView, context: Context) { view.snow.want(running) }
}

final class SnowHostView: NSView {
    let snow: SnowFlakeField

    init(front: Bool) {
        snow = SnowFlakeField(front: front)
        super.init(frame: .zero)
        wantsLayer = true
        layer?.addSublayer(snow.root)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    // Top-left origin like UIKit, so the flakes fall down.
    override var isFlipped: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func layout() {
        super.layout()
        snow.layout(in: bounds)
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        snow.attach(window != nil)
    }
}
#endif

// MARK: - The clock

/// **The one snow clock of the app**: every page's layers show the field at this time, so switching Start, Filme, Serien,
/// Live TV and Anfragen keeps the same flakes falling on. It runs while any snow layer runs and stands still while none
/// does (background, player, a page without snow), so the snow goes on from where it stopped.
@MainActor enum SnowClock {
    /// The media time at which the clock read 0, while it runs.
    private static var zero: CFTimeInterval?
    private static var stood: Double = 0
    private static var runners = 0

    static var now: Double {
        if let zero { CACurrentMediaTime() - zero } else { stood }
    }

    static func join() {
        runners += 1
        if runners == 1 { zero = CACurrentMediaTime() - stood }
    }

    static func leave() {
        guard runners > 0 else { return }
        runners -= 1
        if runners == 0 {
            stood = now
            zero = nil
        }
    }
}


// MARK: - The flakes

/// **The flakes of one layer**, played by Core Animation in the render server: one small layer per flake whose fall is a
/// repeating animation and whose sideways way (its column for each fall, the gusts) is a keyframe animation, both
/// computed once from `SnowField`. The field repeats exactly every `SnowRecipe.loop` seconds, so the animations loop
/// without a seam. `root` carries the fade toward `SnowRecipe.reach` and the pause.
///
/// Until 21.12. this was a `CAEmitterLayer`: in the simulator it bore its particles but never moved them (a test app
/// with nothing else showed the same), and its randomness and gusts could not follow the shared field.
@MainActor final class SnowFlakeField {
    let root = CALayer()
    private let flakes = CALayer()
    private let fade = CAGradientLayer()
    let front: Bool
    /// Running means joined to `SnowClock`: the page wants it (`wanted`) and it is in a window (`attached`).
    private var running = false
    private var wanted = false
    private var attached = false
    private var width: CGFloat = 0

    /// Keyframes of the sideways way: one per second, plus the jump to a new column at the top of every fall.
    private static let step = 1.0

    init(front: Bool) {
        self.front = front
        root.addSublayer(flakes)
        // Fades out toward the reach, so flakes never vanish in mid-air.
        fade.colors = [CGColor(gray: 0, alpha: 1), CGColor(gray: 0, alpha: 1), CGColor(gray: 0, alpha: 0)]
        fade.locations = [0, 0.62, 1]
        root.mask = fade
        // Stands still until it runs: at the shared clock's time.
        root.speed = 0
        root.timeOffset = SnowClock.now
    }

    func layout(in bounds: CGRect) {
        guard bounds.width > 0, bounds.height > 0 else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        root.frame = bounds
        flakes.frame = bounds
        fade.frame = CGRect(x: 0, y: 0, width: bounds.width, height: min(SnowRecipe.reach, bounds.height))
        // A new width (rotation, window) lays the field out again at the same moment of the loop.
        if abs(bounds.width - width) > 0.5 { build(width: bounds.width) }
        CATransaction.commit()
    }

    private func build(width: CGFloat) {
        self.width = width
        flakes.sublayers?.forEach { $0.removeFromSuperlayer() }
        let edge = Double(SnowRecipe.edge), loop = SnowRecipe.loop
        var made = 0
        for i in SnowField.flakes(width: width) {
            let flake = SnowField.flake(i)
            guard flake.crystal == front, let image = SnowImages.image(for: flake) else { continue }
            let layer = CALayer()
            layer.contents = image
            layer.contentsScale = SnowImages.scale
            let side = CGFloat(image.width) / SnowImages.scale
            layer.bounds = CGRect(x: 0, y: 0, width: side, height: side)
            layer.opacity = Float(flake.opacity)
            layer.position = SnowField.position(i, at: 0, width: width)

            // The fall: from above the page to below the reach, once per period, at the flake's phase.
            let period = loop / Double(flake.falls)
            let fall = CABasicAnimation(keyPath: "position.y")
            fall.fromValue = -edge
            fall.toValue = -edge + Double(SnowField.travel)
            fall.duration = period
            fall.repeatCount = .infinity
            fall.beginTime = -loop  // a whole loop back: local time t is the field at t (0 would mean "now")
            fall.timeOffset = SnowField.unit(i, 2) * period
            fall.isRemovedOnCompletion = false
            layer.add(fall, forKey: "fall")

            // The sideways way over the whole loop: the gusts, and a new column at the top of every fall.
            var times: [NSNumber] = [], values: [NSNumber] = []
            func add(_ t: Double) {
                times.append(NSNumber(value: t / loop))
                values.append(NSNumber(value: Double(SnowField.position(i, at: t, width: width).x)))
            }
            let phase = SnowField.unit(i, 2) * period
            var tops = (1...flake.falls).map { Double($0) * period - phase }.filter { $0 > 0 && $0 < loop }.makeIterator()
            var top = tops.next()
            var t = 0.0
            while t < loop {
                let next = min(t + Self.step, loop)
                if let at = top, at <= next {
                    add(at - 1e-4)
                    add(at)
                    top = tops.next()
                }
                add(next)
                t = next
            }
            times.insert(0, at: 0)
            values.insert(NSNumber(value: Double(SnowField.position(i, at: 0, width: width).x)), at: 0)
            let drift = CAKeyframeAnimation(keyPath: "position.x")
            drift.keyTimes = times
            drift.values = values
            drift.calculationMode = .linear
            drift.duration = loop
            drift.repeatCount = .infinity
            drift.beginTime = -loop
            drift.isRemovedOnCompletion = false
            layer.add(drift, forKey: "drift")

            if flake.crystal {
                let spin = (SnowField.unit(i, 5) * 2 - 1) * SnowRecipe.spin
                layer.transform = CATransform3DMakeRotation(SnowField.turn(i, at: 0), 0, 0, 1)
                let turn = CABasicAnimation(keyPath: "transform.rotation.z")
                turn.byValue = spin * loop
                turn.duration = loop
                turn.repeatCount = .infinity
                turn.beginTime = -loop
                turn.isAdditive = true
                turn.isRemovedOnCompletion = false
                layer.add(turn, forKey: "turn")
            }
            flakes.addSublayer(layer)
            made += 1
        }
        #if DEBUG
        AppLog.writeOut("[Schnee] Ebene \(front ? "vorn" : "hinten") \(Int(width)) pt breit: \(made) Flocken")
        #endif
    }

    /// The page wants its snow to move (on its page, app in front, no player).
    func want(_ on: Bool) {
        wanted = on
        update()
    }

    func attach(_ on: Bool) {
        attached = on
        update()
    }

    /// Running, the layer's time is the shared `SnowClock`; stopped, it stands at the clock's time it stopped at.
    private func update() {
        let on = wanted && attached
        guard on != running else { return }
        running = on
        if on {
            SnowClock.join()
            root.speed = 1
            root.timeOffset = 0
            root.beginTime = 0
            root.beginTime = root.convertTime(CACurrentMediaTime(), from: nil) - SnowClock.now
        } else {
            root.speed = 0
            root.timeOffset = SnowClock.now
            root.beginTime = 0
            SnowClock.leave()
        }
    }
}

/// The flake images, drawn once per size (half points) and kind, shared by every page.
enum SnowImages {
    static let scale: CGFloat = 3
    @MainActor private static var made: [Int: CGImage] = [:]

    @MainActor static func image(for flake: SnowField.Flake) -> CGImage? {
        let key = Int((flake.size * 2).rounded()) * (flake.crystal ? -1 : 1)
        if let image = made[key] { return image }
        let size = CGFloat(abs(key)) / 2
        let image = SnowImage.make(size: size, blur: flake.blur, crystal: flake.crystal, scale: scale)
        made[key] = image
        return image
    }
}

// MARK: - Flake images and the still picture

/// A flake image, drawn once: a soft dot with the recipe's blur, or a six-armed crystal with side branches.
enum SnowImage {
    static func make(size: CGFloat, blur: CGFloat, crystal: Bool, scale: CGFloat) -> CGImage? {
        let side = crystal ? size : size + blur * 6
        let pixels = max(Int((side * scale).rounded(.up)), 1)
        guard let c = CGContext(data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
                                space: CGColorSpaceCreateDeviceRGB(),
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        c.scaleBy(x: scale, y: scale)
        let mid = CGPoint(x: side / 2, y: side / 2)
        let white = CGColor(gray: 1, alpha: 1)
        if crystal {
            c.setStrokeColor(white)
            c.setLineWidth(max(1.1, size * 0.09))
            c.setLineCap(.round)
            c.addPath(crystalPath(center: mid, size: size, turn: 0))
            c.strokePath()
        } else {
            // A dot with a soft edge, the blur of the recipe as a gradient (solid core, gone at radius + 2 × blur).
            let r = size / 2
            let inner = max(r - blur, 0), outer = r + blur * 2
            guard let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(),
                                            colors: [white, CGColor(gray: 1, alpha: 0.5), CGColor(gray: 1, alpha: 0)] as CFArray,
                                            locations: [0, 0.5, 1]) else { return nil }
            c.drawRadialGradient(gradient, startCenter: mid, startRadius: inner, endCenter: mid, endRadius: max(outer, inner + 0.5),
                                 options: .drawsBeforeStartLocation)
        }
        return c.makeImage()
    }

    /// Six arms, each with two side branches.
    static func crystalPath(center mid: CGPoint, size: CGFloat, turn: Double) -> CGPath {
        let arm = size / 2 - 1
        let path = CGMutablePath()
        for i in 0..<6 {
            let a = turn + Double(i) * .pi / 3
            path.move(to: mid)
            path.addLine(to: CGPoint(x: mid.x + cos(a) * arm, y: mid.y + sin(a) * arm))
            let base = CGPoint(x: mid.x + cos(a) * arm * 0.55, y: mid.y + sin(a) * arm * 0.55)
            for side in [-1.0, 1.0] {
                let b = a + side * .pi / 4
                path.move(to: base)
                path.addLine(to: CGPoint(x: base.x + cos(b) * arm * 0.3, y: base.y + sin(b) * arm * 0.3))
            }
        }
        return path
    }
}

/// **Reduce Motion: one still snow picture** instead of none: the field at a fixed moment, drawn once.
struct SnowStill: View {
    let front: Bool
    private static let moment = 4.0

    var body: some View {
        Canvas { context, size in
            for i in SnowField.flakes(width: size.width) {
                let flake = SnowField.flake(i)
                guard flake.crystal == front else { continue }
                let p = SnowField.position(i, at: Self.moment, width: size.width)
                guard p.y < min(SnowRecipe.reach, size.height) else { continue }
                let alpha = flake.opacity * SnowField.fade(p.y)
                if flake.crystal {
                    let path = Path(SnowImage.crystalPath(center: p, size: flake.size, turn: SnowField.turn(i, at: Self.moment)))
                    context.stroke(path, with: .color(.white.opacity(alpha)),
                                   style: StrokeStyle(lineWidth: max(1.1, flake.size * 0.09), lineCap: .round))
                } else {
                    let r = flake.size / 2
                    context.fill(Path(ellipseIn: CGRect(x: p.x - r - flake.blur, y: p.y - r - flake.blur,
                                                        width: (r + flake.blur) * 2, height: (r + flake.blur) * 2)),
                                 with: .color(.white.opacity(alpha * 0.35)))
                    context.fill(Path(ellipseIn: CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)),
                                 with: .color(.white.opacity(alpha)))
                }
            }
        }
    }
}
