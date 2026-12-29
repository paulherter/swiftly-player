import SwiftUI

// **The cinema ticket of the thank-you page** for Player and Music. It flies in and
// turns, its stub is torn off, a hand-heart sticker lands on its corner. A tap turns it into the next look's colour, a pull
// tilts it. Everything lies in the card's own plane, so one projection per frame draws it: no 3D scene, nothing laid out twice.

/// Whose ticket it is: the wordmark at its top, the sign in its middle and on its back.
public enum SwiftlyTicketBrand: Sendable {
    case player, music
    var name: String { self == .player ? "Swiftly Player" : "Swiftly Music" }
}

/// What stands on the ticket. `plan` nil: a tip, or a purchase whose kind is not known; the stub then has the date alone.
public struct SwiftlyTicket {
    public let brand: SwiftlyTicketBrand
    public let name: String
    public let plan: String?
    public let date: String

    /// - Parameter name: the profile's name, or the word that stands there without one ("Danke").
    public init(brand: SwiftlyTicketBrand, name: String, plan: String?, date: Date) {
        self.brand = brand; self.name = name; self.plan = plan
        self.date = date.formatted(date: .numeric, time: .omitted)
    }

    var spoken: String { [brand.name, name, plan, date].compactMap { $0 }.joined(separator: ", ") }

    /// The name in one line, and in the two most even ones.
    nonisolated static func lines(_ name: String) -> [[String]] {
        let words = name.split(separator: " ").map(String.init)
        guard words.count > 1 else { return [[name]] }
        let cuts = (1..<words.count).map { [words[..<$0].joined(separator: " "), words[$0...].joined(separator: " ")] }
        let even = cuts.min { max($0[0].count, $0[1].count) < max($1[0].count, $1[1].count) }
        return [[name]] + (even.map { [$0] } ?? [])
    }
}

/// One moment of the page, held still for a picture.
public struct SwiftlyTicketStill: Equatable, Sendable {
    public let seconds: Double
    public let turned: Bool
    public init(seconds: Double, turned: Bool = false) { self.seconds = seconds; self.turned = turned }
}

extension EnvironmentValues {
    /// Pictures of the page only; nil in the app.
    @Entry public var swiftlyTicketStill: SwiftlyTicketStill?
}

// MARK: - Measures and moments

/// The design's numbers, in its own points (a phone's); a television shows them larger as a whole.
enum SwiftlyTicketMetric {
    static let width: CGFloat = 280
    /// The part that stays, and the stub below the perforation.
    static let main: CGFloat = 360
    static let stub: CGFloat = 84
    static let height = main + stub
    static let corner: CGFloat = 28
    static let notch: CGFloat = 11
    static let holes = 17
    static let hole: CGFloat = 3.1
    static let depth: CGFloat = 1100
    static let sticker: CGFloat = 108

    static let name = TypeToken(size: 36, weight: .bold, tracking: -1.2, lineHeight: 38)
    static let nameSizes: [CGFloat] = [36, 32, 28, 24, 20, 17]
    static let nameWidth: CGFloat = 232
    static let stubText = TypeToken(size: 15, weight: .semibold, tracking: 0, lineHeight: 20)
    static let title = TypeToken(size: 36, weight: .bold, tracking: -1, lineHeight: 42)
    static let text = TypeToken(size: 16, weight: .regular, tracking: 0, lineHeight: 22)

    /// How large the ticket stands in a room of this height.
    static func fit(_ room: CGFloat) -> CGFloat { min(1.12, max(0.3, (room - 104) / main)) }
}

/// When something happens, in seconds from the page's opening.
enum SwiftlyTicketTime {
    static let fly = 1.15
    static let tear = 1.45
    static let pull = 0.38
    static let part = 0.36
    static let stick = 2.25
    static let words = 2.35
    static let buttons = 2.55
    /// From here on a tap turns the ticket.
    static let ready = 2.8
    static let turn = 0.85
    /// The share of a turn, eased, at which the ticket stands on its edge and takes the next colour.
    static let edge = 0.25
    /// Finished and at rest: Reduce Motion, and everything after it only sways.
    static let rest = 9.0

    static func clamp(_ v: Double) -> Double { min(1, max(0, v)) }
    static func out(_ v: Double) -> Double { 1 - pow(1 - clamp(v), 4) }
    static func inOut(_ v: Double) -> Double {
        let v = clamp(v)
        return v < 0.5 ? 4 * v * v * v : 1 - pow(-2 * v + 2, 3) / 2
    }
    /// 0 to 1 with a small overshoot, `q` seconds after the start.
    static func settle(_ q: Double, _ f: Double, _ d: Double) -> Double {
        q < 0 ? 0 : 1 - exp(-q * d) * (cos(q * f) + d / f * sin(q * f))
    }
}

/// How ticket, stub and sticker stand at one moment. Pure, so a test can read it.
struct SwiftlyTicketPose: Equatable {
    /// Degrees; the third one lies in the ticket's plane.
    var x = 0.0, y = 0.0, z = 0.0
    var lift = 0.0, scale = 1.0
    var stubX = 0.0, stubY = 0.0, stubTurn = 0.0, stubGone = false
    var sticker = 0.0, stickerTurn = 0.0, stickerScale = 1.0
    var sheen = 0.0

    /// - Parameters:
    ///   - turn: 0 to 1 through a turn begun by a tap, eased; `way` its direction.
    ///   - pull: how far the finger tilts it (-1.3 to 1.3, first up and down, then across).
    init(at t: Double, room: Double, turn: Double = 0, way: Double = 1, pull: (Double, Double) = (0, 0), sways: Bool = true) {
        typealias T = SwiftlyTicketTime
        let fit = Double(SwiftlyTicketMetric.fit(room))
        // 1: it flies up from below, turning from its back to its front.
        let a = T.out(t / T.fly), away = 1 - a
        // 2: somebody tears the stub, a pull from left to right, then it drops; the ticket settles larger.
        let p = T.inOut((t - T.tear) / T.pull), q = t - T.tear - T.part, fall = max(0, q), settled = T.settle(q, 15, 8)
        // 3: the sticker is slapped on and the ticket gives way under it.
        let k = t - T.stick, on = T.clamp(k / 0.11), hit = k > 0.1 ? exp(-(k - 0.1) * 7) * sin((k - 0.1) * 22) : 0
        let sway = sways ? T.clamp((t - 3) / 1.5) : 0
        y = -540 * away + way * 360 * turn + pull.1 * 30 + sway * 4.5 * sin(t * 0.9) + hit * 9
        x = 16 * away - pull.0 * 24 + sway * 2.6 * sin(t * 0.7 + 1) - hit * 11
        z = -3.5 * settled - 14 * away - 1.2 * p * (1 - settled)
        lift = away * (room * 0.5 + 480) + 42 * settled + 12
        scale = fit * (0.83 + 0.17 * settled) * (1 + 0.05 * sin(.pi * T.clamp(turn)))
        stubX = fall * 40; stubY = p * 7 + fall * 60 + 1500 * fall * fall; stubTurn = -p * 9 - fall * 95; stubGone = fall > 1
        sticker = on; stickerTurn = 14 - 10 * (1 - on); stickerScale = 1.9 - 0.9 * on + hit * 0.05
        sheen = ((y.truncatingRemainder(dividingBy: 360) + 540).truncatingRemainder(dividingBy: 360) - 180) * 3.2 + pull.0 * 60 - 30 + away * 300
    }

    /// The projection of the ticket's plane. `unit`: points of the screen for one of the design's; `drawn`: the size the ticket
    /// is laid out at, per point of the design. Input and output are the ticket's own frame, whose middle is the room's.
    func projection(unit: CGFloat, drawn k: CGFloat) -> ProjectionTransform {
        let ca = cos(x * .pi / 180), sa = sin(x * .pi / 180), cb = cos(y * .pi / 180), sb = sin(y * .pi / 180)
        let cc = cos(z * .pi / 180), sc = sin(z * .pi / 180)
        // Where one point to the right (u) and one down (v) in the plane go: turned in the plane, about the upright, about the level axis.
        let u = (x: cc * cb, y: sc * ca + cc * sb * sa, z: sc * sa - cc * sb * ca)
        let v = (x: -sc * cb, y: cc * ca - sc * sb * sa, z: cc * sa + sc * sb * ca)
        let far = Double(SwiftlyTicketMetric.depth), size = Double(unit) * scale, k = Double(k)
        let mx = Double(SwiftlyTicketMetric.width) / 2 * k, my = Double(SwiftlyTicketMetric.height) / 2 * k
        let wu = -u.z / far / k, wv = -v.z / far / k, w0 = 1 - wu * mx - wv * my
        let xu = size * u.x / k, xv = size * v.x / k, yu = size * u.y / k, yv = size * v.y / k
        var m = ProjectionTransform()
        m.m11 = xu + mx * wu; m.m21 = xv + mx * wv; m.m31 = -xu * mx - xv * my + mx * w0
        m.m12 = yu + my * wu; m.m22 = yv + my * wv; m.m32 = -yu * mx - yv * my + Double(unit) * lift + my * w0
        m.m13 = wu; m.m23 = wv; m.m33 = w0
        return m
    }

    /// The front is towards the viewer (the projected ticket is not mirrored).
    var showsFront: Bool {
        let m = projection(unit: 1, drawn: 1)
        return m.m11 * (m.m22 * m.m33 - m.m32 * m.m23) - m.m21 * (m.m12 * m.m33 - m.m32 * m.m13) + m.m31 * (m.m12 * m.m23 - m.m22 * m.m13) > 0
    }
}

// MARK: - Outlines

/// Reads an outline of absolute M, L, Q, C and Z (`SwiftlyTicketOutlines`).
enum SwiftlyOutline {
    static func path(_ data: String) -> Path {
        var path = Path(), command: Character = "M", numbers: [CGFloat] = [], digits = ""
        func number() { if let v = Double(digits) { numbers.append(CGFloat(v)) }; digits = "" }
        func draw() {
            number()
            let p = stride(from: 0, to: numbers.count - 1, by: 2).map { CGPoint(x: numbers[$0], y: numbers[$0 + 1]) }
            switch (command, p.count) {
            case ("M", 1): path.move(to: p[0])
            case ("L", 1): path.addLine(to: p[0])
            case ("Q", 2): path.addQuadCurve(to: p[1], control: p[0])
            case ("C", 3): path.addCurve(to: p[2], control1: p[0], control2: p[1])
            default: break
            }
            numbers = []
        }
        for c in data {
            if c == "Z" { draw(); path.closeSubpath(); command = "Z" }
            else if c.isLetter { draw(); command = c }
            else if c == " " { number() }
            else { digits.append(c) }
        }
        draw()
        return path
    }
}

@MainActor enum SwiftlyTicketShapes {
    private typealias M = SwiftlyTicketMetric
    private static let step = (M.width - 2 * M.notch) / CGFloat(M.holes)

    /// The part that stays: round at the top, half holes along its lower edge.
    static let main: Path = {
        var p = Path()
        let w = M.width, h = M.main, c = M.corner, n = M.notch
        p.move(to: CGPoint(x: c, y: 0))
        p.addArc(tangent1End: CGPoint(x: w, y: 0), tangent2End: CGPoint(x: w, y: c), radius: c)
        p.addLine(to: CGPoint(x: w, y: h - n))
        p.addArc(center: CGPoint(x: w, y: h), radius: n, startAngle: .degrees(-90), endAngle: .degrees(-180), clockwise: true)
        for i in 0..<M.holes {
            p.addArc(center: CGPoint(x: w - n - step * (CGFloat(i) + 0.5), y: h), radius: M.hole, startAngle: .zero, endAngle: .degrees(-180), clockwise: true)
        }
        p.addLine(to: CGPoint(x: n, y: h))
        p.addArc(center: CGPoint(x: 0, y: h), radius: n, startAngle: .zero, endAngle: .degrees(-90), clockwise: true)
        p.addArc(tangent1End: CGPoint(x: 0, y: 0), tangent2End: CGPoint(x: c, y: 0), radius: c)
        p.closeSubpath()
        return p
    }()

    static let stub: Path = {
        var p = Path()
        let w = M.width, h = M.stub, c = M.corner, n = M.notch
        p.move(to: CGPoint(x: n, y: 0))
        for i in 0..<M.holes {
            p.addArc(center: CGPoint(x: n + step * (CGFloat(i) + 0.5), y: 0), radius: M.hole, startAngle: .degrees(180), endAngle: .zero, clockwise: true)
        }
        p.addLine(to: CGPoint(x: w - n, y: 0))
        p.addArc(center: CGPoint(x: w, y: 0), radius: n, startAngle: .degrees(180), endAngle: .degrees(90), clockwise: true)
        p.addArc(tangent1End: CGPoint(x: w, y: h), tangent2End: CGPoint(x: 0, y: h), radius: c)
        p.addArc(tangent1End: CGPoint(x: 0, y: h), tangent2End: CGPoint(x: 0, y: 0), radius: c)
        p.addLine(to: CGPoint(x: 0, y: n))
        p.addArc(center: .zero, radius: n, startAngle: .degrees(90), endAngle: .zero, clockwise: true)
        p.closeSubpath()
        return p
    }()

    /// The brand's sign with its middle at zero, in the icon's own size.
    static let play = SwiftlyOutline.path(SwiftlyTicketOutlines.play).applying(CGAffineTransform(translationX: -538.5, y: -507))
    static let bars: Path = {
        var p = Path()
        for r in [CGRect(x: 271.36, y: 424.96, width: 128, height: 174.08), CGRect(x: 448, y: 266.24, width: 128, height: 491.52),
                  CGRect(x: 624.64, y: 353.28, width: 128, height: 317.44)] {
            p.addRoundedRect(in: r, cornerSize: CGSize(width: 64, height: 64), style: .circular)
        }
        return p.applying(CGAffineTransform(translationX: -512, y: -512))
    }()
    static func sign(_ brand: SwiftlyTicketBrand) -> Path { brand == .player ? play : bars }

    private static func wordmark(_ words: String, sign: Path, size: CGFloat, at middle: CGPoint) -> Path {
        var p = sign.applying(CGAffineTransform(a: size, b: 0, c: 0, d: size, tx: middle.x, ty: middle.y))
        p.addPath(SwiftlyOutline.path(words), transform: CGAffineTransform(translationX: 116, y: 0))
        return p
    }
    /// 112 high, from the brand files.
    private static let playerWords = wordmark(SwiftlyTicketOutlines.player, sign: play, size: 0.15193 * 1.14, at: CGPoint(x: 49.185, y: 49.136))
    private static let musicWords = wordmark(SwiftlyTicketOutlines.music, sign: bars, size: 0.1709, at: CGPoint(x: 50, y: 50))

    /// Everything printed on the front except the name.
    static func print(_ brand: SwiftlyTicketBrand) -> Path {
        let mark = CGFloat(112 / 298.44)
        var p = (brand == .player ? playerWords : musicWords).applying(CGAffineTransform(a: mark, b: 0, c: 0, d: mark, tx: 22, ty: 22))
        p.addPath(sign(brand), transform: CGAffineTransform(a: 0.335, b: 0, c: 0, d: 0.335, tx: brand == .player ? 147 : 140, ty: 176))
        return p
    }

    /// The small signs on the back, every second row moved by half a step.
    static func pattern(_ brand: SwiftlyTicketBrand) -> Path {
        var p = Path()
        let sign = sign(brand)
        for row in 0..<9 {
            for column in 0..<7 {
                p.addPath(sign, transform: CGAffineTransform(a: 0.045, b: 0, c: 0, d: 0.045, tx: CGFloat(column * 44 + row % 2 * 22 + 4), ty: CGFloat(row * 44 + 4)))
            }
        }
        return p
    }
}

/// An outline of the design's points at the size the ticket is drawn.
private struct Print: Shape {
    let outline: Path
    let scale: CGFloat
    nonisolated func path(in rect: CGRect) -> Path { outline.applying(CGAffineTransform(scaleX: scale, y: scale)) }
}

// MARK: - The ticket

/// The sides of the ticket. Drawn once for a size and a colour; the frames only move them.
private struct TicketFront: View {
    let ticket: SwiftlyTicket
    let color: Color
    let k: CGFloat
    let sheen: CGFloat
    private static let ink = SwiftlyTokens.Colors.surfaceBase.color

    var body: some View {
        let shape = Print(outline: SwiftlyTicketShapes.main, scale: k)
        ZStack(alignment: .topLeading) {
            shape.fill(color)
            shape.fill(LinearGradient(colors: [.black.opacity(0), .black.opacity(0.13)], startPoint: .topLeading, endPoint: UnitPoint(x: 0.35, y: 1)))
            Print(outline: SwiftlyTicketShapes.print(ticket.brand), scale: k).fill(Self.ink)
            name
                .frame(width: SwiftlyTicketMetric.nameWidth * k, height: 80 * k, alignment: .bottomLeading)
                .offset(x: 24 * k, y: 256 * k)
            // The light that runs over it as it turns: a band 15 degrees off the upright.
            LinearGradient(stops: [.init(color: .white.opacity(0), location: 0.4), .init(color: .white, location: 0.5), .init(color: .white.opacity(0), location: 0.6)],
                           startPoint: UnitPoint(x: -0.127, y: 0.369), endPoint: UnitPoint(x: 1.127, y: 0.631))
                .frame(width: 504 * k, height: 648 * k)
                .offset(x: (sheen - 112) * k, y: -144 * k)
                .frame(width: SwiftlyTicketMetric.width * k, height: SwiftlyTicketMetric.main * k, alignment: .topLeading)
                .mask(shape)
                .opacity(0.42)
                .blendMode(.softLight)
        }
        .frame(width: SwiftlyTicketMetric.width * k, height: SwiftlyTicketMetric.main * k, alignment: .topLeading)
        .compositingGroup()
    }

    /// Smaller until it fits, in one line or, small enough to stay clear of the sign, in two. The candidates stand one by one: a `ForEach` in `ViewThatFits` traps.
    private var name: some View {
        ViewThatFits(in: .horizontal) {
            whole(0)
            whole(1)
            whole(2)
            whole(3)
            halves(3)
            whole(4)
            halves(4)
            whole(5)
            halves(5)
            line(ticket.name, SwiftlyTicketMetric.nameSizes.last ?? 0).truncationMode(.tail)
        }
    }

    private func whole(_ step: Int) -> some View { line(ticket.name, SwiftlyTicketMetric.nameSizes[step]).fixedSize() }

    @ViewBuilder private func halves(_ step: Int) -> some View {
        let lines = SwiftlyTicket.lines(ticket.name).last ?? []
        if lines.count == 2 {
            VStack(alignment: .leading, spacing: 0) {
                line(lines[0], SwiftlyTicketMetric.nameSizes[step]).fixedSize()
                line(lines[1], SwiftlyTicketMetric.nameSizes[step]).fixedSize()
            }
        }
    }

    private func line(_ words: String, _ size: CGFloat) -> some View {
        Text(verbatim: words).partText(SwiftlyTicketMetric.name.scaled(size / 36 * k)).foregroundStyle(Self.ink).lineLimit(1)
    }
}

private struct TicketBack: View {
    let brand: SwiftlyTicketBrand
    let color: Color
    let k: CGFloat

    var body: some View {
        let shape = Print(outline: SwiftlyTicketShapes.main, scale: k)
        ZStack(alignment: .topLeading) {
            shape.fill(color)
            Print(outline: SwiftlyTicketShapes.pattern(brand), scale: k)
                .fill(SwiftlyTokens.Colors.surfaceBase.color.opacity(0.16))
                .mask(shape)
        }
        .frame(width: SwiftlyTicketMetric.width * k, height: SwiftlyTicketMetric.main * k, alignment: .topLeading)
        .scaleEffect(x: -1)
    }
}

private struct TicketStub: View {
    let ticket: SwiftlyTicket
    let color: Color
    let k: CGFloat
    let front: Bool

    var body: some View {
        let shape = Print(outline: SwiftlyTicketShapes.stub, scale: k)
        ZStack {
            shape.fill(color)
            if front {
                shape.fill(.black.opacity(0.13))
                HStack(spacing: 8 * k) {
                    if let plan = ticket.plan { Text(verbatim: plan) }
                    Spacer(minLength: 0)
                    Text(verbatim: ticket.date)
                }
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .partText(SwiftlyTicketMetric.stubText.scaled(k))
                .foregroundStyle(SwiftlyTokens.Colors.surfaceBase.color)
                .padding(.horizontal, 24 * k)
            }
        }
        .frame(width: SwiftlyTicketMetric.width * k, height: SwiftlyTicketMetric.stub * k)
    }
}

/// The hand heart as a sticker: a white rim around the system's emoji, a small shadow under it.
private struct TicketSticker: View {
    let k: CGFloat

    var body: some View {
        let rim = 2.6 * k
        Text(verbatim: "🫶")
            .font(.system(size: 78 * k))
            .fixedSize()
            .frame(width: SwiftlyTicketMetric.sticker * k, height: SwiftlyTicketMetric.sticker * k)
            .shadow(color: .white, radius: 0, x: rim).shadow(color: .white, radius: 0, x: -rim)
            .shadow(color: .white, radius: 0, y: rim).shadow(color: .white, radius: 0, y: -rim)
            .shadow(color: .black.opacity(0.31), radius: 3.5 * k, y: 5 * k)
    }
}

/// What a finger does to the ticket: it follows on a spring (stiffness 190, damping 17).
@MainActor private final class TicketPull {
    private(set) var now = (0.0, 0.0)
    var goal = (0.0, 0.0)
    private var speed = (0.0, 0.0), last: Double?

    func step(to t: Double) {
        let dt = min(0.033, max(0, t - (last ?? t)))
        last = t
        speed.0 += ((goal.0 - now.0) * 190 - speed.0 * 17) * dt; speed.1 += ((goal.1 - now.1) * 190 - speed.1 * 17) * dt
        now.0 += speed.0 * dt; now.1 += speed.1 * dt
    }
}

/// **The ticket in its room.** `color` changes at `turned`, the moment of the last tap; before the ticket stands on its edge it
/// still shows `before`.
struct SwiftlyTicketStage: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyTicketStill) private var still
    let ticket: SwiftlyTicket
    let color: Color
    let before: Color
    let start: Date?
    let turned: (at: Date, way: Double)?
    /// Points of the screen for one of the design's.
    let unit: CGFloat
    /// The remote stands on it.
    var marked = false
    /// Asks for the next look; the ticket is turned to the side given.
    let turn: (Double) -> Void
    @State private var pull = TicketPull()
    @GestureState private var held = false

    var body: some View {
        GeometryReader { geo in
            let room = geo.size.height / unit, k = SwiftlyTicketMetric.fit(room) * unit
            TimelineView(.animation(paused: still != nil || reduceMotion)) { time in
                frame(at: time.date, room: room, k: k)
            }
            .position(x: geo.size.width / 2, y: geo.size.height / 2)
        }
        .contentShape(Rectangle())
        #if !os(tvOS)
        // Also up and down: without the priority the sheet would follow the finger instead of the ticket.
        .highPriorityGesture(DragGesture(minimumDistance: 0)
            .updating($held) { _, on, _ in on = true }
            .onChanged { value in
                let x = value.translation.width, y = value.translation.height
                guard !reduceMotion, pull.goal != (0, 0) || hypot(x, y) > 5 else { return }
                pull.goal = (min(1.1, max(-1.1, y / 110)), min(1.3, max(-1.3, x / 110)))
            }
            .onEnded { value in
                let x = value.translation.width, quick = Date.now.timeIntervalSince(begun) < 0.35
                if hypot(x, value.translation.height) <= 5 { turn(1) } else if abs(x) > 50, quick { turn(x < 0 ? -1 : 1) }
            })
        .onChange(of: held) { _, on in if on { begun = .now } else { pull.goal = (0, 0) } }
        #endif
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: ticket.spoken))
        .accessibilityAddTraits(.isImage)
        .accessibilityAction { turn(1) }
    }

    @State private var begun = Date.distantPast

    private func frame(at now: Date, room: CGFloat, k: CGFloat) -> some View {
        var t = start.map { now.timeIntervalSince($0) } ?? 0, share = 0.0
        if let still { t = still.seconds } else if reduceMotion { t = SwiftlyTicketTime.rest } else { pull.step(to: t) }
        if let turned, still == nil, !reduceMotion { share = SwiftlyTicketTime.inOut(now.timeIntervalSince(turned.at) / SwiftlyTicketTime.turn) }
        var pose = SwiftlyTicketPose(at: t, room: room, turn: share < 1 ? share : 0, way: turned?.way ?? 1, pull: pull.now, sways: still == nil && !reduceMotion)
        if still?.turned == true { pose.y += 62 }
        let front = pose.showsFront, shown = turned != nil && share > 0 && share <= SwiftlyTicketTime.edge ? before : color
        let width = SwiftlyTicketMetric.width * k
        return ZStack(alignment: .topLeading) {
            if !pose.stubGone, !(reduceMotion && still == nil) {
                TicketStub(ticket: ticket, color: shown, k: k, front: front)
                    .scaleEffect(x: front ? 1 : -1)
                    .rotationEffect(.degrees(pose.stubTurn), anchor: .topTrailing)
                    .offset(x: pose.stubX * k, y: (SwiftlyTicketMetric.main + pose.stubY) * k)
            }
            if front {
                TicketFront(ticket: ticket, color: shown, k: k, sheen: pose.sheen)
                if marked {
                    Print(outline: SwiftlyTicketShapes.main, scale: k).stroke(.white, lineWidth: 4 * k)
                }
                if pose.sticker > 0 {
                    TicketSticker(k: k)
                        .scaleEffect(pose.stickerScale)
                        .rotationEffect(.degrees(pose.stickerTurn))
                        .opacity(pose.sticker)
                        .offset(x: width - (SwiftlyTicketMetric.sticker - 20) * k, y: -22 * k)
                }
            } else {
                TicketBack(brand: ticket.brand, color: shown, k: k)
            }
        }
        .frame(width: width, height: SwiftlyTicketMetric.height * k, alignment: .topLeading)
        .environment(\.swiftlyTextScales, false)
        .environment(\.swiftlyTypeScale, 1)
        .projectionEffect(pose.projection(unit: unit, drawn: k))
    }
}
