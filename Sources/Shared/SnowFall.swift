import CoreMotion
import JellyfinKit
import SwiftlyDesign
import SwiftUI

// **Winter's snowfall** (looks list round 3, 10.12.; the snow on the cards is Andrey Lysikov's idea, community pull
// request #97).
//
// On every tab and subpage (the page frames carry it, `snowFall(active:)`), never in the player, menus or sheets.
// Three depths: tiny soft flakes far back, soft flakes in the middle, a few slowly turning crystals in front, 10 to 36
// pt/s, a little sway, a soft wind. A front flake that meets the top edge of a tile rests there and **moves with the tile
// while the page scrolls**; it melts after 2 to 5 s or slides off. Tilt the phone and resting flakes slide to the low side
// and fall off, a shake knocks them all off, and the falling flakes drift with the tilt. No snow over pictures or text: the tiles are
// cut out of the layer.
//
// **One field for the whole app** (`SnowField.shared`): a page change, a scroll or the app going to the background and
// back never starts the snow anew. It is filled
// from the first frame. At most 51 flakes from three images made once, 30 frames a second, no physics engine. It holds
// still in the background, in Low Power Mode, while a video plays and after 60 s without the page moving; with
// "Reduce Motion" or the "Schneefall" switch off there is none.

// MARK: - Where the tiles are

/// **The tiles the snow lands on and passes behind**, in screen coordinates. A plain store, not observed: scrolling
/// writes into it every frame without rebuilding any view; the snow reads it when it draws.
final class SnowLedges: @unchecked Sendable {
    static let shared = SnowLedges()
    private(set) var frames: [UUID: CGRect] = [:]
    /// The last time a tile moved (scrolling): the quiet minute starts anew.
    private(set) var lastMove = Date.now

    /// The sink the page frames hand to the tiles (`swiftlyTileFrames`).
    lazy var sink = SwiftlyTileFrames { [weak self] id, frame in
        guard let self else { return }
        if let frame { self.frames[id] = frame } else { self.frames[id] = nil }
        self.lastMove = .now
        MainActor.assumeIsolated { SnowGate.shared.moved() }
    }

    func clear() { frames = [:] }
}

// MARK: - The phone's tilt

/// **Gravity and shakes from the motion sensors**, 30 times a second, only while snow is shown and the app is in front.
/// `deviceMotion` needs no permission. Debug: `-SnowGravityX <x>` holds a tilt, `-SnowShakeAfter <s>` shakes once.
@MainActor
final class SnowMotion {
    static let shared = SnowMotion()
    private let manager = CMMotionManager()
    private var users = 0
    /// Sideways gravity, -1 (left side low) ... 1 (right side low).
    private(set) var tilt: Double = 0
    /// Counts shakes; a new value knocks the resting flakes off.
    private(set) var shakes = 0
    private var shakeCooldown = Date.distantPast

    func start() {
        users += 1
        guard users == 1 else { return }
        #if DEBUG
        let args = ProcessInfo.processInfo.arguments
        if let i = args.firstIndex(of: "-SnowGravityX"), i + 1 < args.count, let x = Double(args[i + 1]) { tilt = x }
        if let i = args.firstIndex(of: "-SnowShakeAfter"), i + 1 < args.count, let s = Double(args[i + 1]) {
            Task { try? await Task.sleep(for: .seconds(s)); self.shakes += 1 }
        }
        #endif
        guard manager.isDeviceMotionAvailable else { return }
        manager.deviceMotionUpdateInterval = 1.0 / 30
        manager.startDeviceMotionUpdates(to: .main) { [weak self] motion, _ in
            guard let self, let motion else { return }
            self.tilt = max(-1, min(1, motion.gravity.x))
            let a = motion.userAcceleration
            let jolt = (a.x * a.x + a.y * a.y + a.z * a.z).squareRoot()
            if jolt > 1.3, Date.now > self.shakeCooldown {
                self.shakes += 1
                self.shakeCooldown = .now.addingTimeInterval(1)
            }
        }
    }

    func stop() {
        users = max(0, users - 1)
        guard users == 0 else { return }
        manager.stopDeviceMotionUpdates()
    }
}

// MARK: - The page frames' part

/// Whether the tiles are moving right now (the snow holds still under the player: `AppModel.playerOpen`): then the snow draws at the screen's own rate, so the flakes resting on a tile stay on its edge.
@MainActor @Observable
final class SnowGate {
    static let shared = SnowGate()
    private(set) var moving = false
    @ObservationIgnored private var calm: Task<Void, Never>?

    func moved() {
        if !moving { moving = true }
        guard calm == nil else { return }
        calm = Task { [weak self] in
            while let self, !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(300))
                if Date.now.timeIntervalSince(SnowLedges.shared.lastMove) > 0.3 {
                    self.moving = false
                    self.calm = nil
                    return
                }
            }
        }
    }
}

extension View {
    /// **Snow over a page** when the worn look snows (Winter, in its window, "Schneefall" on, no "Reduce Motion").
    /// `active`: the page is the one in front (a tab in the background reports no tiles).
    func snowFall(active: Bool = true) -> some View { modifier(SnowFallFrame(active: active)) }
}

private struct SnowFallFrame: ViewModifier {
    let active: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var phase
    @State private var lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled

    /// The look snows at all (its window, the switch, Reduce Motion). Low Power Mode and the background only pause it.
    private var shown: Bool {
        let store = LookStore.shared
        let look = store.palette.look
        guard LookEffects.kind(of: look) == .snow, active else { return false }
        let context = LookEffects.Context(look: look, now: LookClock.now, switchOn: store.effectsOn, playing: false,
                                          reduceMotion: reduceMotion, lowPower: false, foreground: true)
        return LookEffects.batBlock(on: .home, context) == nil
    }

    func body(content: Content) -> some View {
        let shown = shown
        content
            .environment(\.swiftlyTileFrames, shown ? SnowLedges.shared.sink : nil)
            .overlay {
                if shown {
                    SnowLayer(running: phase == .active && !lowPower && !AppModel.only.playerOpen)
                        .ignoresSafeArea()
                }
            }
            .onReceive(NotificationCenter.default.publisher(for: .NSProcessInfoPowerStateDidChange)
                .receive(on: DispatchQueue.main)) { _ in
                lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
            }
    }
}

// MARK: - The layer

/// **The snow drawn over one page**, from the shared field. Paused, it keeps its last picture: the snow then lies still.
struct SnowLayer: View {
    let running: Bool

    /// Snow only falls over the top of the screen; it fades out toward this depth.
    static let reach: CGFloat = 600
    static let idleAfter: TimeInterval = 60

    @State private var idle = false
    /// Where this layer sits on screen, so the tiles' screen frames can be drawn in its space.
    @State private var origin = CGPoint.zero

    var body: some View {
        // 30 frames a second while it only falls; while the page scrolls, every frame of the screen, so a flake resting
        // on a tile rides exactly with it.
        TimelineView(.animation(minimumInterval: SnowGate.shared.moving ? nil : 1.0 / 30, paused: !running || idle)) { timeline in
            Canvas { context, size in
                let field = SnowField.shared
                let ledges = SnowLedges.shared.frames.mapValues { $0.offsetBy(dx: -origin.x, dy: -origin.y) }
                field.step(to: timeline.date, size: size, ledges: ledges,
                           tilt: SnowMotion.shared.tilt, shakes: SnowMotion.shared.shakes)
                // The tiles are cut out: snow passes behind pictures and text.
                var open = Path(CGRect(origin: .zero, size: size))
                for ledge in ledges.values where ledge.minY < Self.reach {
                    open.addRoundedRect(in: ledge, cornerSize: CGSize(width: 12, height: 12))
                }
                var falling = context
                falling.clip(to: open, style: FillStyle(eoFill: true))
                for flake in field.flakes {
                    guard let image = context.resolveSymbol(id: flake.depth.rawValue) else { continue }
                    // A resting flake sits on its tile's edge, above the cut.
                    var c = flake.resting ? context : falling
                    c.opacity = flake.opacity
                    c.translateBy(x: flake.x, y: flake.y)
                    if flake.depth == .front { c.rotate(by: .radians(flake.turn)) }
                    c.scaleBy(x: flake.scale, y: flake.scale)
                    c.draw(image, at: .zero)
                }
            } symbols: {
                SnowFlakeImage.far.tag(SnowField.Depth.far.rawValue)
                SnowFlakeImage.middle.tag(SnowField.Depth.middle.rawValue)
                SnowFlakeImage.crystal.tag(SnowField.Depth.front.rawValue)
            }
        }
        // Fades out toward the reach, so flakes that start again at the top never vanish in mid-air.
        .mask {
            LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: 0.62),
                                   .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom)
                .frame(height: Self.reach)
                .frame(maxHeight: .infinity, alignment: .top)
        }
        .onGeometryChange(for: CGPoint.self) { $0.frame(in: .global).origin } action: { origin = $0 }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onAppear { SnowMotion.shared.start() }
        .onDisappear { SnowMotion.shared.stop() }
        // Each time it may fall again the quiet minute starts anew; a scroll (a tile moving) restarts it too.
        .task(id: running) {
            idle = false
            SnowField.shared.resume()
            guard running else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(5))
                let quiet = Date.now.timeIntervalSince(max(SnowLedges.shared.lastMove, SnowField.shared.startedAt))
                let now = quiet > Self.idleAfter
                if now != idle { idle = now }
            }
        }
    }
}

/// The three flake images, drawn once and reused for every flake.
enum SnowFlakeImage {
    /// Tiny and soft, far back.
    static var far: some View {
        Circle().fill(.white).frame(width: 3, height: 3).blur(radius: 1).frame(width: 8, height: 8)
    }
    /// Soft, in the middle.
    static var middle: some View {
        Circle().fill(.white).frame(width: 5, height: 5).blur(radius: 1.2).frame(width: 11, height: 11)
    }
    /// A six-armed crystal in front.
    static var crystal: some View {
        Canvas { c, size in
            let mid = CGPoint(x: size.width / 2, y: size.height / 2)
            let arm = size.width / 2 - 1
            var path = Path()
            for i in 0..<6 {
                let a = Double(i) * .pi / 3
                path.move(to: mid)
                path.addLine(to: CGPoint(x: mid.x + cos(a) * arm, y: mid.y + sin(a) * arm))
                let base = CGPoint(x: mid.x + cos(a) * arm * 0.55, y: mid.y + sin(a) * arm * 0.55)
                for side in [-1.0, 1.0] {
                    let b = a + side * .pi / 4
                    path.move(to: base)
                    path.addLine(to: CGPoint(x: base.x + cos(b) * arm * 0.3, y: base.y + sin(b) * arm * 0.3))
                }
            }
            c.stroke(path, with: .color(.white), style: StrokeStyle(lineWidth: 1.1, lineCap: .round))
        }
        .frame(width: 13, height: 13)
    }
}

// MARK: - The flakes

/// **The flakes and their way down**, shared by every page. Plain numbers; one step per drawn frame (two layers drawing
/// in the same frame, during a page change, move it once).
final class SnowField: @unchecked Sendable {
    static let shared = SnowField()

    enum Depth: Int { case far, middle, front }

    struct Flake {
        var depth: Depth
        var x: CGFloat
        var y: CGFloat
        var speed: CGFloat
        var sway: Double
        var phase: Double
        var turn: Double
        var spin: Double
        var scale: CGFloat
        var opacity: Double
        /// Resting on this tile, `dx` from its left edge, until `restUntil`; it melts over its last second.
        var ledge: UUID?
        var dx: CGFloat = 0
        var restUntil: Date?
        /// Sliding along the tile toward this side (-1 left, 1 right); 0 when it stays put.
        var slide: CGFloat = 0
        var resting: Bool { ledge != nil }
    }

    private(set) var flakes: [Flake] = []
    private(set) var startedAt = Date.now
    private var last: Date?
    private var width: CGFloat = 0
    private var shakesSeen = 0

    /// Far 24, middle 18, front 9: 51 in all.
    private static let counts: [(Depth, Int)] = [(.far, 24), (.middle, 18), (.front, 9)]

    /// After a pause: no jump for the time it stood still.
    func resume() { last = nil }

    func step(to now: Date, size: CGSize, ledges: [UUID: CGRect], tilt: Double, shakes: Int) {
        let floor = min(SnowLayer.reach, size.height)
        // Filled from the first frame, spread over the whole height; a new width (rotation) spreads them again.
        if flakes.isEmpty || abs(width - size.width) > 1 {
            width = size.width
            flakes = Self.counts.flatMap { depth, n in
                (0..<n).map { _ in Self.make(depth, width: size.width, top: 0, bottom: floor) }
            }
            startedAt = now
            last = now
        }
        let dt = min(max(now.timeIntervalSince(last ?? now), 0), 0.1)
        last = now
        guard dt > 0 else { return }
        let shaken = shakes != shakesSeen
        shakesSeen = shakes
        let lean = CGFloat(abs(tilt) > 0.18 ? tilt : 0)
        let wind = CGFloat(sin(now.timeIntervalSinceReferenceDate / 9) * 6 + 4) + CGFloat(tilt) * 36
        for i in flakes.indices {
            var f = flakes[i]
            if let id = f.ledge {
                // Resting: rides with its tile; slides with the tilt or its own push, falls over the edge or melts.
                guard let rect = ledges[id], let until = f.restUntil else { f.ledge = nil; flakes[i] = f; continue }
                if shaken {
                    f.ledge = nil
                    f.speed = .random(in: 30...44)
                    f.y = rect.minY - 3
                    flakes[i] = f
                    continue
                }
                let push = lean != 0 ? lean * 90 : f.slide * 28
                f.dx += push * dt
                f.x = rect.minX + f.dx
                f.y = rect.minY - 3
                let left = until.timeIntervalSince(now)
                f.opacity = Self.baseOpacity(f.depth) * max(0, min(1, left))
                if f.dx < -2 || f.dx > rect.width + 2 {
                    f.ledge = nil   // over the edge: falls on
                } else if left <= 0 {
                    f = Self.make(f.depth, width: size.width, top: -30, bottom: -8)
                }
                flakes[i] = f
                continue
            }
            f.phase += dt
            let before = f.y
            f.y += f.speed * dt
            f.x += (wind * Self.windShare(f.depth) + CGFloat(sin(f.phase * f.sway) * 9)) * dt
            f.turn += f.spin * dt
            if f.depth == .front,
               let hit = ledges.first(where: { before <= $0.value.minY && f.y >= $0.value.minY
                   && f.x > $0.value.minX + 2 && f.x < $0.value.maxX - 2 }) {
                let rect = hit.value
                f.ledge = hit.key
                f.dx = f.x - rect.minX
                f.y = rect.minY - 3
                f.restUntil = now.addingTimeInterval(Double.random(in: 2...5))
                // Mostly it stays and melts; otherwise it slides off toward the nearer side.
                f.slide = Double.random(in: 0...1) < 0.65 ? 0 : (f.dx < rect.width / 2 ? -1 : 1)
            }
            if f.y > floor + 10 || f.x < -20 || f.x > size.width + 20 {
                f = Self.make(f.depth, width: size.width, top: -30, bottom: -8)
            }
            flakes[i] = f
        }
    }

    private static func baseOpacity(_ depth: Depth) -> Double {
        switch depth { case .far: 0.35; case .middle: 0.6; case .front: 0.85 }
    }

    private static func windShare(_ depth: Depth) -> CGFloat {
        switch depth { case .far: 0.5; case .middle: 0.8; case .front: 1 }
    }

    private static func make(_ depth: Depth, width: CGFloat, top: CGFloat, bottom: CGFloat) -> Flake {
        let speed: ClosedRange<CGFloat> = switch depth {
        case .far: 10...16
        case .middle: 16...26
        case .front: 24...36
        }
        let scale: ClosedRange<CGFloat> = switch depth {
        case .far: 0.7...1.1
        case .middle: 0.8...1.2
        case .front: 0.8...1.15
        }
        return Flake(depth: depth, x: .random(in: 0...max(width, 1)), y: .random(in: min(top, bottom)...max(top, bottom)),
                     speed: .random(in: speed), sway: .random(in: 0.6...1.4), phase: .random(in: 0...6),
                     turn: .random(in: 0...6), spin: depth == .front ? .random(in: -0.6...0.6) : 0,
                     scale: .random(in: scale), opacity: baseOpacity(depth))
    }
}
