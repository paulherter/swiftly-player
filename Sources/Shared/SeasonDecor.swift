import JellyfinKit
import SwiftUI

// **The small seasonal extras: a web in a card's corner, a bat now and then.**
//
// The web hangs on its card. Whether either shows is decided in the package
// (`LookEffects`): only in the look's window, only with seasonal effects on, never during
// playback, the bat never with "Reduce Motion" or in Low Power Mode. All of it is drawn as
// plain paths: no images, no blur, nothing that redraws while it stands still.
//
// Included in the iPhone/iPad, Mac and Apple TV targets.

extension LookEffects.Context {
    /// The context of this moment, from the app's state.
    @MainActor
    static func current(playing: Bool, foreground: Bool = true) -> LookEffects.Context {
        let store = LookStore.shared
        #if os(tvOS)
        let lowPower = false
        #else
        let lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
        #endif
        return LookEffects.Context(look: store.palette.look, now: LookClock.now, switchOn: store.effectsOn,
                                   playing: playing, reduceMotion: Theme.motionReduced,
                                   lowPower: lowPower, foreground: foreground)
    }
}

// MARK: - Web

/// **A web in the top trailing corner of a card that follows the card's rounding.**
///
/// The frame thread runs along the corner's arc, 3 pt inside it, and goes on along the two
/// straight edges; the hub sits on that arc where it is closest to the corner. Spokes fan
/// out from the hub into the card, the rings between them sag toward the hub like real
/// threads. Nothing leaves the card's shape.
struct CornerWeb: Shape {
    /// The card's corner radius.
    var cornerRadius: CGFloat
    /// How far the web reaches along each edge; at least 44 pt, so it reads as a web.
    var reach: CGFloat = 52
    var inset: CGFloat = 3

    func path(in rect: CGRect) -> Path {
        var path = Path()
        let radius = max(cornerRadius - inset, 0)
        // The center of the corner's arc, and the arc 3 pt inside the card's edge.
        let center = CGPoint(x: rect.maxX - cornerRadius, y: rect.minY + cornerRadius)
        let top = CGPoint(x: rect.maxX - reach, y: rect.minY + inset)
        let side = CGPoint(x: rect.maxX - inset, y: rect.minY + reach)

        // Frame: along the top edge, around the arc, down the side.
        path.move(to: top)
        path.addLine(to: CGPoint(x: center.x, y: rect.minY + inset))
        path.addArc(center: center, radius: radius, startAngle: .degrees(-90), endAngle: .degrees(0), clockwise: false)
        path.addLine(to: side)

        // The hub: on the arc, at 45 degrees.
        let hub = CGPoint(x: center.x + radius * cos(.pi / 4), y: center.y - radius * sin(.pi / 4))
        // Spokes from the hub to the frame's ends and three points in between, inside the card.
        let ends: [CGPoint] = [
            top,
            CGPoint(x: rect.maxX - reach * 0.92, y: rect.minY + reach * 0.42),
            CGPoint(x: rect.maxX - reach * 0.72, y: rect.minY + reach * 0.72),
            CGPoint(x: rect.maxX - reach * 0.42, y: rect.minY + reach * 0.92),
            side,
        ]
        for end in ends {
            path.move(to: hub)
            path.addLine(to: end)
        }
        // Three rings, each a chain of sagging threads between neighboring spokes.
        for share in [0.36, 0.62, 0.88] as [CGFloat] {
            let points = ends.map { CGPoint(x: hub.x + ($0.x - hub.x) * share, y: hub.y + ($0.y - hub.y) * share) }
            path.move(to: points[0])
            for index in 1..<points.count {
                let a = points[index - 1], b = points[index]
                let middle = CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2)
                // Sag a fifth of the way toward the hub.
                let control = CGPoint(x: middle.x + (hub.x - middle.x) * 0.2, y: middle.y + (hub.y - middle.y) * 0.2)
                path.addQuadCurve(to: b, control: control)
            }
        }
        return path
    }
}

extension View {
    /// **The web in the top trailing corner**, only when the look's details are on.
    func seasonWeb(cornerRadius: CGFloat, shown: Bool) -> some View {
        overlay {
            if shown {
                CornerWeb(cornerRadius: cornerRadius)
                    .stroke(Theme.cornerWeb, style: StrokeStyle(lineWidth: 0.75, lineCap: .round, lineJoin: .round))
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                    .transition(.opacity)
            }
        }
    }
}

// MARK: - Bat

extension Notification.Name {
    /// Debug: "Halloween season now" was switched; a bat flies at once.
    static let lookBatNow = Notification.Name("de.paulherter.swiftly.lookBatNow")
}

/// **Now and then one bat across the home page.**
///
/// The first one about 6 s after the page stands, then one every 45 to 90 s (`LookEffects`).
/// One flight is 2.5 to 3.5 s. While nothing flies the timeline is paused and nothing is
/// drawn; it only runs during a flight, at 30 frames a second. It never reacts to touches.
/// It also flies over the home page under the looks panel, so the look can be judged there.
///
/// The decision whether one may fly is the package's (`LookEffects.batBlock`); the layer logs
/// each start and each reason it holds back, so a bat that never shows can be traced.
struct BatLayer: View {
    let playing: Bool
    let foreground: Bool
    /// Read by the owner from the environment so that a change re-evaluates the layer.
    let reduceMotion: Bool
    let lowPower: Bool

    @State private var flight: Flight?
    /// Counts "fly now" requests (debug); each one restarts the wait with a short one.
    @State private var nudge = 0
    @State private var handledNudge = 0
    @State private var lastBlock: LookEffects.BatBlock?

    private struct Flight: Equatable {
        let start: Date
        let duration: Double
        let leftToRight: Bool
        let height: CGFloat
    }

    private struct Trigger: Hashable {
        let allowed: Bool
        let nudge: Int
    }

    private var block: LookEffects.BatBlock? {
        let store = LookStore.shared
        let context = LookEffects.Context(look: store.palette.look, now: LookClock.now, switchOn: store.effectsOn,
                                          playing: playing, reduceMotion: reduceMotion, lowPower: lowPower,
                                          foreground: foreground)
        return LookEffects.batBlock(on: .home, context)
    }

    var body: some View {
        let block = block
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: flight == nil)) { timeline in
            Canvas { context, size in
                guard let flight else { return }
                let progress = timeline.date.timeIntervalSince(flight.start) / flight.duration
                guard progress >= 0, progress <= 1 else { return }
                Self.draw(in: &context, size: size, flight: flight, progress: progress,
                          time: timeline.date.timeIntervalSince(flight.start))
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onReceive(NotificationCenter.default.publisher(for: .lookBatNow)) { _ in nudge += 1 }
        .task(id: Trigger(allowed: block == nil, nudge: nudge)) {
            let immediately = nudge != handledNudge
            handledNudge = nudge
            await fly(block: block, immediately: immediately)
        }
    }

    private func fly(block: LookEffects.BatBlock?, immediately: Bool) async {
        guard block == nil else {
            flight = nil
            // The look's own window is no news; anything else is the reason a bat is missing.
            if block != lastBlock, block != .outsideWindow, block != .switchOff {
                AppLog.writeOut("[Looks] Fledermaus gesperrt: \(block?.rawValue ?? "")")
            }
            lastBlock = block
            return
        }
        lastBlock = nil
        var first = true
        while !Task.isCancelled {
            let wait = immediately && first ? 0.5 : LookEffects.wait(first: first)
            first = false
            try? await Task.sleep(for: .seconds(wait))
            guard !Task.isCancelled else { return }
            let duration = Double.random(in: LookEffects.flight)
            let leftToRight = Bool.random()
            flight = Flight(start: .now, duration: duration, leftToRight: leftToRight,
                            height: CGFloat.random(in: 0.14...0.32))
            AppLog.writeOut(String(format: "[Looks] Fledermaus startet (%.1f s, %@)", duration,
                                   leftToRight ? "links nach rechts" : "rechts nach links"))
            try? await Task.sleep(for: .seconds(duration))
            flight = nil
        }
    }

    private static func draw(in context: inout GraphicsContext, size: CGSize, flight: Flight,
                             progress: Double, time: Double) {
        let travel = size.width + 80
        let x = flight.leftToRight ? -40 + travel * progress : size.width + 40 - travel * progress
        // A gentle dip and rise on the way across.
        let y = size.height * flight.height + sin(progress * .pi * 2) * 12
        // Wings: one beat every 0.32 s.
        let beat = cos(time / 0.32 * .pi * 2)
        BatShape.draw(in: &context, at: CGPoint(x: x, y: y), span: 30, beat: beat,
                      facingRight: flight.leftToRight)
    }
}

/// The bat itself: a body and two wings whose tips move with `beat` (-1 ... 1).
enum BatShape {
    static func draw(in context: inout GraphicsContext, at point: CGPoint, span: CGFloat, beat: Double,
                     facingRight: Bool) {
        let half = span / 2
        let lift = CGFloat(beat) * span * 0.28
        var path = Path()
        // Left wing, then right wing, as one outline with a scalloped trailing edge.
        path.move(to: CGPoint(x: -1.5, y: 0))
        path.addQuadCurve(to: CGPoint(x: -half, y: -lift), control: CGPoint(x: -half * 0.5, y: -lift - span * 0.12))
        path.addQuadCurve(to: CGPoint(x: -half * 0.55, y: span * 0.08 - lift * 0.4), control: CGPoint(x: -half * 0.8, y: span * 0.05 - lift * 0.6))
        path.addQuadCurve(to: CGPoint(x: -1.5, y: span * 0.12), control: CGPoint(x: -half * 0.25, y: span * 0.02))
        path.closeSubpath()
        path.move(to: CGPoint(x: 1.5, y: 0))
        path.addQuadCurve(to: CGPoint(x: half, y: -lift), control: CGPoint(x: half * 0.5, y: -lift - span * 0.12))
        path.addQuadCurve(to: CGPoint(x: half * 0.55, y: span * 0.08 - lift * 0.4), control: CGPoint(x: half * 0.8, y: span * 0.05 - lift * 0.6))
        path.addQuadCurve(to: CGPoint(x: 1.5, y: span * 0.12), control: CGPoint(x: half * 0.25, y: span * 0.02))
        path.closeSubpath()
        path.addEllipse(in: CGRect(x: -2.2, y: -2.5, width: 4.4, height: span * 0.32))
        var transform = CGAffineTransform(translationX: point.x, y: point.y)
        if !facingRight { transform = transform.scaledBy(x: -1, y: 1) }
        // Light, not black: the page is nearly black, and a dark bat vanished on it.
        context.fill(path.applying(transform), with: .color(Color(white: 0.84).opacity(0.92)))
    }
}


// MARK: - New Year snow

extension Notification.Name {
    /// A scroll surface moved far enough to shake the settled snow off its cards.
    static let lookSnowShake = Notification.Name("de.paulherter.swiftly.lookSnowShake")
    /// One falling flake reached the top edge of its target card.
    static let lookSnowLand = Notification.Name("de.paulherter.swiftly.lookSnowLand")
}

@MainActor
enum SeasonSnow {
    private static var lastOffset: CGFloat?
    private static var lastShake = Date.distantPast
    private static var cards: [UUID: CGRect] = [:]

    static var enabled: Bool {
        LookEffects.snow(.current(playing: false))
    }

    static var targets: [(id: UUID, frame: CGRect)] {
        cards.compactMap { id, frame in
            frame.width >= 40 && frame.height >= 40 ? (id, frame) : nil
        }
        .sorted { ($0.frame.minY, $0.frame.minX) < ($1.frame.minY, $1.frame.minX) }
    }

    static func frame(for id: UUID) -> CGRect? { cards[id] }

    static func register(_ id: UUID, frame: CGRect) { cards[id] = frame }
    static func unregister(_ id: UUID) { cards[id] = nil }

    static func land(on id: UUID, x: CGFloat, radius: CGFloat) {
        guard cards[id] != nil else { return }
        NotificationCenter.default.post(name: .lookSnowLand, object: id,
                                        userInfo: ["x": x, "radius": radius])
    }

    /// One notification per movement, not one per scroll callback. A page that has stopped
    /// accumulating while it is being flung starts fresh as soon as it comes to rest.
    static func scrolled(to offset: CGFloat) {
        defer { lastOffset = offset }
        guard enabled, let lastOffset, abs(offset - lastOffset) >= 2,
              Date.now.timeIntervalSince(lastShake) >= 0.14 else { return }
        lastShake = .now
        NotificationCenter.default.post(name: .lookSnowShake, object: nil)
    }
}

extension View {
    /// Snow that gathers on a video card's top edge. The caller supplies a stable seed so
    /// neighbouring cards do not all get exactly the same outline.
    func seasonSnow(cornerRadius: CGFloat, seed: String) -> some View {
        overlay(alignment: .top) {
            SeasonSnowCap(seed: seed)
        }
        .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
    }
}

private struct SnowMound {
    let x: CGFloat
    let width: CGFloat
    var from: CGFloat
    var target: CGFloat
    var started: Date
    var hits: Int

    func amount(at date: Date) -> CGFloat {
        let progress = CGFloat(min(max(date.timeIntervalSince(started) / 1.4, 0), 1))
        return from + (target - from) * progress
    }
}

private struct SeasonSnowCap: View {
    let seed: String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var registration = UUID()
    @State private var started = Date()
    @State private var mounds: [SnowMound] = []
    @State private var heldAt = Date()
    @State private var heldDepth: CGFloat = 0
    @State private var falling = false
    @State private var resting = false
    @State private var activeUntil = Date().addingTimeInterval(18)

    private let settleDuration: TimeInterval = 18

    var body: some View {
        if SeasonSnow.enabled {
            TimelineView(.animation(minimumInterval: 1.0 / 15,
                                    paused: reduceMotion || falling || resting)) { timeline in
                let date = falling ? heldAt : timeline.date
                SnowCapShape(depth: falling ? heldDepth : depth(at: date), phase: phase,
                             mounds: mounds, date: date)
                    .fill(LinearGradient(colors: [Color.white.opacity(0.98),
                                                  Color(red: 0.78, green: 0.88, blue: 1).opacity(0.96)],
                                         startPoint: .top, endPoint: .bottom))
                    .shadow(color: .black.opacity(0.18), radius: 1, y: 1)
                    .offset(y: falling ? 18 : 0)
                    .opacity(falling ? 0 : 1)
                    .background(GeometryReader { geometry in
                        Color.clear
                            .onAppear { SeasonSnow.register(registration, frame: geometry.frame(in: .global)) }
                            .onChange(of: geometry.frame(in: .global)) { _, frame in
                                SeasonSnow.register(registration, frame: frame)
                            }
                    })
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .onDisappear { SeasonSnow.unregister(registration) }
            .onReceive(NotificationCenter.default.publisher(for: .lookSnowLand)) { notice in
                guard let id = notice.object as? UUID, id == registration,
                      let x = notice.userInfo?["x"] as? CGFloat,
                      let radius = notice.userInfo?["radius"] as? CGFloat else { return }
                land(x: x, radius: radius)
            }
            .onReceive(NotificationCenter.default.publisher(for: .lookSnowShake)) { _ in
                guard !reduceMotion, !falling else { return }
                heldAt = .now
                heldDepth = depth(at: heldAt)
                withAnimation(.easeIn(duration: 0.22)) { falling = true }
                Task {
                    try? await Task.sleep(for: .milliseconds(240))
                    guard !Task.isCancelled else { return }
                    started = .now
                    mounds = []
                    activeUntil = started.addingTimeInterval(settleDuration)
                    resting = false
                    falling = false
                }
            }
            .task(id: activeUntil) {
                guard !reduceMotion else { return }
                let wait = max(0, activeUntil.timeIntervalSinceNow)
                try? await Task.sleep(for: .seconds(wait))
                if !Task.isCancelled { resting = true }
            }
        }
    }

    private func land(x: CGFloat, radius: CGFloat) {
        let now = Date()
        let width = max(0.035, min(0.12, radius / 150))
        let addition = min(0.38, 0.14 + radius / 70)
        if let index = mounds.firstIndex(where: { abs($0.x - x) < width * 0.65 }) {
            mounds[index].from = mounds[index].amount(at: now)
            mounds[index].target = min(1.5, mounds[index].target + addition)
            mounds[index].started = now
            mounds[index].hits += 1
        } else {
            mounds.append(SnowMound(x: x, width: width, from: 0, target: addition, started: now, hits: 1))
        }
        if mounds.count > 24, let smallest = mounds.indices.min(by: { mounds[$0].target < mounds[$1].target }) {
            mounds.remove(at: smallest)
        }
        activeUntil = now.addingTimeInterval(1.5)
        resting = false
    }

    private func depth(at date: Date) -> CGFloat {
        if reduceMotion { return 0.35 }
        let progress = CGFloat(min(max(date.timeIntervalSince(started) / settleDuration, 0), 1))
        return 0.18 * progress
    }

    private var phase: CGFloat {
        var hash: UInt32 = 2_166_136_261
        for byte in seed.utf8 {
            hash = (hash ^ UInt32(byte)) &* 16_777_619
        }
        return CGFloat(hash % 628) / 100
    }
}

/// The light ambient cover is thin; most of the height comes from the individual landing
/// points. A mound grows for 1.4 seconds where its own flake landed.
private struct SnowCapShape: Shape {
    let depth: CGFloat
    let phase: CGFloat
    let mounds: [SnowMound]
    let date: Date

    func path(in rect: CGRect) -> Path {
        var path = Path()
        guard rect.width > 0, rect.height > 0 else { return path }
        if depth <= 0.002 && mounds.isEmpty { return path }
        let maximum = max(4, min(14, rect.width * 0.06))
        path.move(to: CGPoint(x: rect.minX, y: rect.minY))
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
        let steps = 48
        for step in stride(from: steps, through: 0, by: -1) {
            let share = CGFloat(step) / CGFloat(steps)
            let x = rect.minX + share * rect.width
            let wave = 0.72 + 0.16 * sin(share * .pi * 4 + phase)
                + 0.10 * sin(share * .pi * 10 - phase * 0.7)
            var cover = maximum * depth * wave
            for mound in mounds {
                let distance = (share - mound.x) / mound.width
                let amount = mound.amount(at: date)
                cover += maximum * amount * exp(-2.2 * distance * distance)
                if mound.hits >= 4 {
                    let maturity = min(1, CGFloat(mound.hits - 3) / 5)
                    let thickness = min(1, max(0, (mound.target - 0.7) / 0.6))
                    let icicleDistance = abs(share - mound.x) / (mound.width * 0.22)
                    if icicleDistance < 1 {
                        cover += maximum * 2.4 * maturity * thickness * amount * (1 - icicleDistance)
                    }
                }
            }
            path.addLine(to: CGPoint(x: x, y: rect.minY + min(maximum * 3.2, cover)))
        }
        path.closeSubpath()
        return path
    }
}

private struct FallingFlake {
    let start: CGPoint
    let fallbackEnd: CGPoint
    let target: UUID?
    let targetX: CGFloat
    let born: Date
    let duration: Double
    let radius: CGFloat
    let phase: Double
    let spin: Double
}

/// Every flake flies to a registered poster. On arrival it deposits a mound at the same
/// normalized x coordinate; without a poster on screen it simply falls past the bottom.
struct SnowfallLayer: View {
    let playing: Bool
    let foreground: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var flakes: [FallingFlake] = []
    @State private var serial = 0
    @State private var windDirection = 0.0
    @State private var windStarted = Date()
    @State private var nextWind = Date().addingTimeInterval(45)

    private let count = 28

    private var enabled: Bool {
        let store = LookStore.shared
        let context = LookEffects.Context(look: store.palette.look, now: LookClock.now,
                                          switchOn: store.effectsOn, playing: playing,
                                          reduceMotion: reduceMotion, lowPower: false,
                                          foreground: foreground)
        return LookEffects.snow(context) && foreground && !reduceMotion
    }

    var body: some View {
        GeometryReader { geometry in
            TimelineView(.animation(minimumInterval: 1.0 / 24, paused: !enabled)) { timeline in
                let rendered = flakes.map { (flake: $0, frame: $0.target.flatMap(SeasonSnow.frame(for:))) }
                Canvas { context, size in
                    guard enabled else { return }
                    for item in rendered {
                        let flake = item.flake
                        let progress = min(max(timeline.date.timeIntervalSince(flake.born) / flake.duration, 0), 1)
                        let end = item.frame.map {
                            CGPoint(x: $0.minX + flake.targetX * $0.width, y: $0.minY)
                        } ?? flake.fallbackEnd
                        let gust = min(1, max(0, timeline.date.timeIntervalSince(windStarted) / 2))
                        let wind = windDirection * 130 * gust * sin(progress * .pi)
                        let sway = sin(progress * .pi * 3 + flake.phase) * 24 * (1 - progress) + wind
                        let x = flake.start.x + (end.x - flake.start.x) * CGFloat(progress) + CGFloat(sway)
                        let y = flake.start.y + (end.y - flake.start.y) * CGFloat(progress)
                        let fadeIn = min(1, progress * 7)
                        let fadeOut = progress > 0.88 ? (1 - progress) / 0.12 : 1
                        let opacity = 0.88 * fadeIn * fadeOut
                        let rotation = flake.phase + timeline.date.timeIntervalSinceReferenceDate * flake.spin
                        SnowflakeDrawing.draw(in: &context, at: CGPoint(x: x, y: y),
                                              radius: flake.radius, rotation: rotation, opacity: opacity)
                    }
                }
                .onAppear { resetAll(at: timeline.date, size: geometry.size) }
                .onChange(of: timeline.date) { _, date in
                    advance(to: date, size: geometry.size)
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func resetAll(at date: Date, size: CGSize) {
        flakes = (0..<count).map { index in
            makeFlake(index: index, date: date.addingTimeInterval(-Double(index) * 0.22), size: size)
        }
    }

    private func advance(to date: Date, size: CGSize) {
        if date >= nextWind {
            serial += 1
            windDirection = Self.unit(serial, salt: 11) < 0.5 ? -1 : 1
            windStarted = date
            nextWind = date.addingTimeInterval(30 + Self.unit(serial, salt: 12) * 30)
        }
        guard flakes.count == count else {
            resetAll(at: date, size: size)
            return
        }
        for index in flakes.indices where date.timeIntervalSince(flakes[index].born) >= flakes[index].duration {
            let flake = flakes[index]
            if let target = flake.target {
                SeasonSnow.land(on: target, x: flake.targetX, radius: flake.radius)
            }
            flakes[index] = makeFlake(index: index, date: date, size: size)
        }
    }

    private func makeFlake(index: Int, date: Date, size: CGSize) -> FallingFlake {
        serial += 1
        let n = serial * 37 + index
        let targets = SeasonSnow.targets
        let target = targets.isEmpty ? nil : targets[Int(Self.unit(n, salt: 1) * Double(targets.count)) % targets.count]
        let targetX = CGFloat(0.08 + Self.unit(n, salt: 2) * 0.84)
        let fallback = CGPoint(x: Self.unit(n, salt: 3) * size.width, y: size.height + 40)
        let end = target.map {
            CGPoint(x: $0.frame.minX + targetX * $0.frame.width, y: $0.frame.minY)
        } ?? fallback
        let spread = min(420, size.width * 0.3)
        let start = CGPoint(x: end.x + (CGFloat(Self.unit(n, salt: 4)) - 0.5) * spread,
                            y: -40 - CGFloat(Self.unit(n, salt: 5)) * 160)
        return FallingFlake(start: start, fallbackEnd: fallback, target: target?.id,
                            targetX: targetX, born: date,
                            duration: 3.8 + Self.unit(n, salt: 6) * 2.8,
                            radius: CGFloat(4 + pow(Self.unit(n, salt: 7), 1.7) * 20),
                            phase: Self.unit(n, salt: 8) * .pi * 2,
                            spin: (Self.unit(n, salt: 9) - 0.5) * 0.7)
    }

    private static func unit(_ index: Int, salt: Int) -> Double {
        var value = UInt32(truncatingIfNeeded: index &* 74_650 &+ salt &* 12_345)
        value = (value ^ (value >> 13)) &* 1_274_126_177
        value ^= value >> 16
        return Double(value & 0xFF_FFFF) / Double(0xFF_FFFF)
    }
}

private enum SnowflakeDrawing {
    static func draw(in context: inout GraphicsContext, at point: CGPoint,
                     radius: CGFloat, rotation: Double, opacity: Double) {
        var path = Path()
        for arm in 0..<6 {
            let angle = rotation + Double(arm) * .pi / 3
            let direction = CGVector(dx: CGFloat(cos(angle)), dy: CGFloat(sin(angle)))
            let end = CGPoint(x: point.x + direction.dx * radius,
                              y: point.y + direction.dy * radius)
            path.move(to: point)
            path.addLine(to: end)
            for share in [0.52, 0.76] as [CGFloat] {
                let root = CGPoint(x: point.x + direction.dx * radius * share,
                                   y: point.y + direction.dy * radius * share)
                for side in [-1.0, 1.0] as [Double] {
                    let branchAngle = angle + side * .pi / 3
                    let length = radius * 0.28
                    let branch = CGPoint(x: root.x + CGFloat(cos(branchAngle)) * length,
                                         y: root.y + CGFloat(sin(branchAngle)) * length)
                    path.move(to: root)
                    path.addLine(to: branch)
                }
            }
        }
        context.stroke(path, with: .color(.white.opacity(opacity)),
                       style: StrokeStyle(lineWidth: max(1.4, radius * 0.1), lineCap: .round))
    }
}
