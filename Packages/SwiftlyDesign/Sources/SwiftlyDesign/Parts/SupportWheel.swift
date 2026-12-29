import SwiftUI

/// One look as the support page shows it: its icon and the colours the page takes on.
public struct SwiftlySupportLook: Identifiable {
    public let id: String
    public let name: String
    public let icon: Image
    public let accent: Color
    public let onAccent: Color
    /// The glow at the top and its second tone from the corner.
    public let tone: Color
    public let tint: Color

    public init(id: String, name: String, icon: Image, accent: Color, onAccent: Color, tone: Color, tint: Color) {
        self.id = id; self.name = name; self.icon = icon; self.accent = accent; self.onAccent = onAccent
        self.tone = tone; self.tint = tint
    }
}

/// **Where the wheel stands**, between the icons too: the icons, the glow and the accent all read this one place.
@MainActor @Observable
public final class SwiftlyLookWheelState {
    /// 0 is the first look. Runs a little beyond the ends under a finger.
    public private(set) var place: Double
    /// 0: all icons on one pile. 1: spread.
    public private(set) var spread: Double = 1
    public let count: Int
    @ObservationIgnored private let driver: SwiftlySpringDriver
    @ObservationIgnored private var grabbed: Double?

    public init(count: Int, start: Int) {
        self.count = count
        place = Double(start)
        driver = SwiftlySpringDriver(values: [Double(start), 1], rest: [0.002, 0.002])
        driver.onFrame = { [weak self] in
            guard let self else { return }
            place = driver.value(0)
            spread = driver.value(1)
        }
    }

    /// The look in the middle.
    public var chosen: Int { min(max(Int(place.rounded()), 0), count - 1) }

    var isHeld: Bool { grabbed != nil }

    func drag(_ steps: Double) {
        if grabbed == nil {
            driver.stop(0)
            driver.hold(true)
            grabbed = driver.value(0)
        }
        driver.set(0, Self.rubber((grabbed ?? 0) - steps, last: count - 1))
        place = driver.value(0)
    }

    /// Lets go with `velocity` in icons per second.
    func release(velocity: Double) {
        guard grabbed != nil else { return }
        grabbed = nil
        driver.hold(false)
        driver.animate(0, to: Double(Self.landing(place, velocity: velocity, last: count - 1)), SwiftlyMotion.Support.wheel, velocity: velocity)
    }

    public func go(to index: Int, animated: Bool) {
        let target = Double(min(max(index, 0), count - 1))
        if animated {
            driver.animate(0, to: target, SwiftlyMotion.Support.wheel)
        } else {
            driver.set(0, target)
            place = target
        }
    }

    /// The pile opens once, when the page has come.
    func open() async {
        driver.set(1, 0)
        spread = 0
        try? await Task.sleep(for: SwiftlyMotion.Support.spreadWait)
        driver.animate(1, to: 1, SwiftlyMotion.Support.spread)
    }

    /// Beyond the ends the finger pulls against a band.
    nonisolated static func rubber(_ place: Double, last: Int) -> Double {
        let end = Double(last)
        return place < 0 ? place * 0.35 : place > end ? end + (place - end) * 0.35 : place
    }

    /// The icon a throw ends on: at most two further than the finger left it.
    nonisolated static func landing(_ place: Double, velocity: Double, last: Int) -> Int {
        min(max(Int((place + min(max(velocity * 0.16, -2), 2)).rounded()), 0), last)
    }
}

/// How one icon stands at a distance from the middle.
struct SwiftlyWheelPose: Equatable {
    let x, turn, scale, opacity, light: Double

    init(distance d: Double, spread: Double) {
        let a = abs(d), side: Double = d < 0 ? -1 : 1
        x = side * (min(a, 1) * 96 + max(a - 1, 0) * 50) * 1.12 * spread
        turn = -min(max(d, -1), 1) * 34 * spread
        scale = max(1 - 0.2 * min(a, 1) - 0.08 * max(a - 1, 0), 0.1)
        opacity = min(max(3.4 - a, 0), 1) * (a < 0.5 ? 1 : min(spread * 2, 1))
        light = 1 - 0.16 * min(a, 2)
    }
}

/// **The looks to leaf through**: the finger moves them 1:1, a throw lands on an icon, a moving wheel can be caught, a tap on
/// a side icon brings it to the middle. VoiceOver and the arrow keys step through them.
public struct SwiftlyLookWheel: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let looks: [SwiftlySupportLook]
    private let state: SwiftlyLookWheelState
    private let size: CGFloat
    private let label: Text
    private let changed: () -> Void
    @FocusState private var focused: Bool
    @GestureState private var held = false

    /// Points a finger travels from one icon to the next.
    static let step: CGFloat = 92

    public init(looks: [SwiftlySupportLook], state: SwiftlyLookWheelState, size: CGFloat = 150, label: Text, changed: @escaping () -> Void = {}) {
        self.looks = looks; self.state = state; self.size = size; self.label = label; self.changed = changed
    }

    public var body: some View {
        let ratio = size / 150
        ZStack {
            ForEach(looks.indices, id: \.self) { i in
                let d = Double(i) - state.place
                let pose = SwiftlyWheelPose(distance: d, spread: state.spread)
                if pose.opacity > 0 {
                    SwiftlyIconTile(looks[i].icon, size: size)
                        .colorMultiply(Color(white: pose.light))
                        .rotation3DEffect(.degrees(pose.turn), axis: (0, 1, 0), perspective: 0.17)
                        .scaleEffect(pose.scale)
                        .offset(x: pose.x * ratio)
                        .opacity(pose.opacity)
                        .zIndex(100 - abs(d) * 10)
                        .onTapGesture { state.go(to: i, animated: !reduceMotion) }
                }
            }
        }
        .frame(maxWidth: .infinity)
        .frame(height: size * 1.64)
        .contentShape(Rectangle())
        #if !os(tvOS)
        .gesture(DragGesture(minimumDistance: 5)
            .updating($held) { _, on, _ in on = true }
            .onChanged { value in
                // A pull that starts upwards belongs to the page's scrolling.
                guard state.isHeld || abs(value.translation.width) > abs(value.translation.height) else { return }
                state.drag(value.translation.width / (Self.step * ratio))
            }
            .onEnded { state.release(velocity: -$0.velocity.width / (Self.step * ratio)) })
        // The page's scrolling took the finger over: no end is reported, the wheel settles where it was left.
        .onChange(of: held) { _, on in if !on, state.isHeld { state.release(velocity: 0) } }
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onKeyPress(.leftArrow) { state.go(to: state.chosen - 1, animated: false); return .handled }
        .onKeyPress(.rightArrow) { state.go(to: state.chosen + 1, animated: false); return .handled }
        #endif
        .onChange(of: state.chosen) { changed() }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(Text(verbatim: looks.indices.contains(state.chosen) ? looks[state.chosen].name : ""))
        .accessibilityAdjustableAction { way in
            switch way {
            case .increment: state.go(to: state.chosen + 1, animated: false)
            case .decrement: state.go(to: state.chosen - 1, animated: false)
            @unknown default: break
            }
        }
        .task { if !reduceMotion { await state.open() } }
    }
}

/// **The page's light**: each look's own two tones at the top, faded into each other by the wheel's place.
struct SwiftlySupportGlow: View {
    let looks: [SwiftlySupportLook]
    let place: Double
    /// The share of the width the lights are placed in, from the leading edge; they run out softly beyond it.
    var span: CGFloat = 1

    var body: some View {
        GeometryReader { geo in
            let area = CGSize(width: geo.size.width * span, height: geo.size.height)
            ZStack {
                ForEach(looks.indices, id: \.self) { i in
                    let strength = max(1 - abs(Double(i) - place), 0)
                    if strength > 0 {
                        ZStack {
                            light(looks[i].tone, 0.34, width: 0.62, height: 1, x: 0.5, in: area)
                            light(looks[i].tint, 0.2, width: 0.6, height: 0.9, x: 1, in: area)
                        }
                        .opacity(strength)
                    }
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
            .clipped()
            .mask(LinearGradient(stops: [.init(color: .black, location: 0.4), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func light(_ color: Color, _ strength: Double, width: CGFloat, height: CGFloat, x: CGFloat, in size: CGSize) -> some View {
        EllipticalGradient(colors: [color.opacity(strength), color.opacity(0)], center: .center, startRadiusFraction: 0, endRadiusFraction: 0.5)
            .frame(width: size.width * width * 2, height: size.height * height * 2)
            .position(x: size.width * x, y: 0)
    }
}
