import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

// One loading family: the ring (spinner) and the placeholders in the shape of what is coming. A page never draws its
// own bars or its own ring; it picks a shape here. The breathing is one token (`motion.skeleton`, 1.4 s) and stands
// still under Reduce Motion and in the gate runs.

extension EnvironmentValues {
    /// Endless loops stand still (the gate runs set `GATES_OUT`, so two frames of one page can be compared).
    @Entry public var swiftlyLoopsStopped: Bool = ProcessInfo.processInfo.environment["GATES_OUT"] != nil
}

/// What a placeholder draws from: whether its loop runs and the time. Every running placeholder in the app reads the
/// one shared ticker, so a page with 18 loading tiles runs one clock, not 54, and none while nothing loads.
struct SwiftlyLoopFrame<Content: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyLoopsStopped) private var stopped
    let active: Bool
    @ViewBuilder let content: (_ loops: Bool, _ time: Double) -> Content

    var body: some View {
        if SwiftlyLoop.runs(active: active, reduceMotion: reduceMotion, stopped: stopped) {
            SwiftlyLoopTicking(content: content)
        } else {
            content(false, 0)
        }
    }
}

/// Lets every placeholder of the app stand still for a moment without telling a single view: the environment switch above
/// re-runs every page it reaches, which is too much for the frame in which a big motion starts. Nobody sets it but Music.
@MainActor public enum SwiftlyLoops {
    /// How many windows hold them right now.
    private static var holders = 0
    static var held: Bool { holders > 0 }
    /// Every `hold(true)` needs its `hold(false)`, also when the holder goes away.
    public static func hold(_ on: Bool) {
        holders = max(0, holders + (on ? 1 : -1))
        #if canImport(UIKit)
        SwiftlyLoopTicker.shared.rest(held)
        #endif
    }
}

#if canImport(UIKit)
/// A running placeholder: joins the shared ticker while on screen and redraws on its beat.
private struct SwiftlyLoopTicking<Content: View>: View {
    let content: (_ loops: Bool, _ time: Double) -> Content
    private let ticker = SwiftlyLoopTicker.shared
    /// Guards against an unpaired second `onAppear` (seen in navigation stacks), which would keep the clock running.
    @State private var joined = false

    var body: some View {
        content(true, ticker.time)
            .onAppear { if !joined { joined = true; ticker.join() } }
            .onDisappear { if joined { joined = false; ticker.leave() } }
    }
}

/// The one clock of all placeholders: a display link that runs only while at least one is on screen, at a calm rate
/// (a breath of 2.8 s needs no 120 Hz).
@MainActor @Observable final class SwiftlyLoopTicker {
    static let shared = SwiftlyLoopTicker()

    private(set) var time: Double = Date.timeIntervalSinceReferenceDate
    @ObservationIgnored private var users = 0
    @ObservationIgnored private var link: CADisplayLink?

    func join() {
        users += 1
        guard link == nil else { return }
        let link = CADisplayLink(target: Beat(owner: self), selector: #selector(Beat.step))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
        link.isPaused = SwiftlyLoops.held
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    fileprivate func rest(_ on: Bool) { link?.isPaused = on }

    func leave() {
        users = max(0, users - 1)
        guard users == 0 else { return }
        link?.invalidate()
        link = nil
    }

    fileprivate func step() { time = Date.timeIntervalSinceReferenceDate }

    /// The display link's target; it holds the ticker weakly so the link never keeps it alive.
    private final class Beat: NSObject {
        weak var owner: SwiftlyLoopTicker?
        init(owner: SwiftlyLoopTicker) { self.owner = owner }
        @MainActor @objc func step() { owner?.step() }
    }
}
#else
private struct SwiftlyLoopTicking<Content: View>: View {
    let content: (_ loops: Bool, _ time: Double) -> Content

    var body: some View {
        TimelineView(.animation) { context in content(true, context.date.timeIntervalSinceReferenceDate) }
    }
}
#endif

/// When an endless loop may run, and where it stands at a moment in time. Loops are driven by the clock (a paused
/// `TimelineView`), never by `repeatForever`: that cannot be ended once started, so the app would never go idle.
enum SwiftlyLoop {
    /// A loop runs only while it is wanted, motion is not reduced and the gate switch is not set.
    static func runs(active: Bool, reduceMotion: Bool, stopped: Bool) -> Bool { active && !reduceMotion && !stopped }

    /// 0 at the start of a period, 1 at its middle, back to 0 at its end (ease in and out, like an autoreversing fade).
    static func wave(time: Double, period: Double) -> Double {
        guard period > 0 else { return 0 }
        return 0.5 - 0.5 * cos(2 * Double.pi * time / period)
    }

    /// 0 to 1 over each period with eased ends, then a jump back (a pass that starts again).
    static func pass(time: Double, period: Double) -> Double {
        guard period > 0 else { return 0 }
        let phase = (time / period).truncatingRemainder(dividingBy: 1)
        return 0.5 - 0.5 * cos(Double.pi * (phase < 0 ? phase + 1 : phase))
    }

    /// 0 to 1 over each period, evenly (a turn).
    static func turn(time: Double, period: Double) -> Double {
        guard period > 0 else { return 0 }
        let phase = (time / period).truncatingRemainder(dividingBy: 1)
        return phase < 0 ? phase + 1 : phase
    }
}

/// The slow breath of a placeholder or of a symbol that says "trying right now".
struct SwiftlyBreathing: ViewModifier {
    let active: Bool
    let low: Double

    func body(content: Content) -> some View {
        SwiftlyLoopFrame(active: active) { loops, time in
            let fade = loops ? SwiftlyLoop.wave(time: time, period: SwiftlyTokens.Motion.skeleton.response) : 1
            content.opacity(low + (1 - low) * fade)
        }
    }
}

extension View {
    /// Breathes between `low` and full opacity while `active`.
    func swiftlyBreathing(_ active: Bool = true, low: Double = SwiftlyPartsTheme.skeletonLow) -> some View {
        modifier(SwiftlyBreathing(active: active, low: low))
    }
}

// MARK: - The ring

/// The loading ring: three quarters of a circle, turning (`motion.spin`).
public struct SwiftlySpinner: View {
    let color: Color
    let diameter: CGFloat
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyLoopsStopped) private var stopped

    public init(color: Color = SwiftlyTokens.Colors.textPrimary.color, diameter: CGFloat = SwiftlyPartsTheme.spinner) {
        self.color = color
        self.diameter = diameter
    }

    public var body: some View {
        let loops = SwiftlyLoop.runs(active: true, reduceMotion: reduceMotion, stopped: stopped)
        TimelineView(.animation(paused: !loops)) { context in
            let turn = loops ? SwiftlyLoop.turn(time: context.date.timeIntervalSinceReferenceDate, period: SwiftlyTokens.Motion.spin.response) : 0
            Circle().trim(from: 0, to: 0.75)
                .stroke(color, style: StrokeStyle(lineWidth: SwiftlyPartsTheme.spinnerLine, lineCap: .round))
                .frame(width: diameter, height: diameter)
                .rotationEffect(.degrees(turn * 360))
        }
        .accessibilityHidden(true)
    }
}

// MARK: - One placeholder surface

/// A surface in the shape of what comes next. Hidden from speech: the page around it says "loading".
public struct SwiftlySkeleton: View {
    public var corner: CGFloat
    public var fill: Color

    @_disfavoredOverload
    public init(corner: CGFloat = SwiftlyTokens.Radius.tile, fill: Color = SwiftlyTokens.Colors.surfaceControl.color) {
        self.corner = corner
        self.fill = fill
    }

    public var body: some View {
        RoundedRectangle(cornerRadius: corner, style: .continuous)
            .fill(fill)
            .swiftlyBreathing()
            .accessibilityHidden(true)
    }
}

/// A faint band of light that passes over placeholder bars, slowly and without a hard edge. Reduce Motion: no movement.
struct SwiftlySkeletonLight: View {
    let tint: Color

    var body: some View {
        SwiftlyLoopFrame(active: true) { loops, time in
            let moved = loops ? SwiftlyLoop.pass(time: time, period: SwiftlyPartsTheme.lightPass) : 0
            GeometryReader { box in
                let start = -box.size.width * SwiftlyPartsTheme.lightWidth
                LinearGradient(colors: [.clear, tint, .clear], startPoint: .leading, endPoint: .trailing)
                    .frame(width: box.size.width * SwiftlyPartsTheme.lightWidth)
                    .offset(x: start + (box.size.width - start) * moved)
            }
            .clipped()
        }
    }
}

// MARK: - A bar in the shape of a text line

public struct SwiftlySkeletonBar: View {
    let width: CGFloat
    let height: CGFloat
    var fill: Color

    public init(width: CGFloat, height: CGFloat, fill: Color = SwiftlyTokens.Colors.trackQuiet.color) {
        self.width = width
        self.height = height
        self.fill = fill
    }

    public var body: some View {
        SwiftlySkeleton(corner: SwiftlyCorner.coverMini, fill: fill).frame(width: width, height: height)
    }
}

// MARK: - Rows and grid

/// How a placeholder row looks: a plain bar (a card of the list), or the channel row (number gap, logo, three lines).
public enum SwiftlySkeletonRowKind: Sendable, Equatable {
    case plain
    case channel
}

/// Rows in the shape of a list. `focusable` gives the TV remote somewhere to land while the first load runs.
public struct SwiftlySkeletonRows: View {
    public var kind: SwiftlySkeletonRowKind
    public var count: Int
    public var rowHeight: CGFloat
    public var gap: CGFloat
    public var corner: CGFloat
    public var fill: Color
    public var edge: CGFloat
    public var focusable: Bool
    public var label: Text

    public init(_ kind: SwiftlySkeletonRowKind, count: Int, rowHeight: CGFloat = SwiftlyTokens.Size.guideRow, gap: CGFloat = 0,
                corner: CGFloat = SwiftlyTokens.Radius.small, fill: Color = SwiftlyTokens.Colors.surfaceControl.color,
                edge: CGFloat = SwiftlyTokens.Spacing.page, focusable: Bool = false, label: Text) {
        self.kind = kind
        self.count = count
        self.rowHeight = rowHeight
        self.gap = gap
        self.corner = corner
        self.fill = fill
        self.edge = edge
        self.focusable = focusable
        self.label = label
    }

    public var body: some View { shell }

    @ViewBuilder private var shell: some View {
        VStack(spacing: gap) {
            ForEach(0..<count, id: \.self) { _ in
                switch kind {
                case .plain:
                    SwiftlySkeleton(corner: corner, fill: fill).frame(height: rowHeight)
                case .channel:
                    HStack(spacing: 0) {
                        Color.clear.frame(width: SwiftlyPartsTheme.skeletonChannelLead)
                        SwiftlySkeleton(corner: SwiftlyTokens.Radius.small, fill: fill)
                            .frame(width: SwiftlyPartsTheme.skeletonLogo.width, height: SwiftlyPartsTheme.skeletonLogo.height)
                        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                            SwiftlySkeleton(corner: SwiftlyPartsTheme.skeletonLineCorner, fill: fill)
                                .frame(width: SwiftlyPartsTheme.skeletonTitleWidth, height: SwiftlyPartsTheme.skeletonTitleHeight)
                            SwiftlySkeleton(corner: SwiftlyPartsTheme.skeletonBarCorner, fill: fill)
                                .frame(height: SwiftlyTokens.Size.progressHeight)
                            SwiftlySkeleton(corner: SwiftlyPartsTheme.skeletonLineCorner, fill: fill)
                                .frame(width: SwiftlyPartsTheme.skeletonSubWidth, height: SwiftlyPartsTheme.skeletonSubHeight)
                        }
                        .padding(.leading, SwiftlyTokens.Spacing.md).padding(.trailing, edge)
                    }
                    .frame(height: rowHeight)
                }
            }
        }
        .focusable(focusable)
        .accessibilityElement()
        .accessibilityLabel(label)
    }
}

/// The programme guide before it exists: a ruler, a channel column and tiles whose widths are minutes.
public struct SwiftlySkeletonGrid: View {
    public var rows: [[Int]]
    public var perMinute: CGFloat
    public var gap: CGFloat
    public var rowHeight: CGFloat
    public var ruler: CGFloat
    public var column: CGFloat
    public var tileCorner: CGFloat
    public var fill: Color
    public var label: Text

    /// Tile widths in minutes per row; fixed so the placeholder does not jump between frames.
    public static let guidePattern: [[Int]] = [[45, 30, 60, 45], [60, 25, 50, 60], [30, 60, 30, 60], [50, 45, 45, 40], [60, 60, 40, 30], [25, 55, 60, 45]]

    public init(rows: [[Int]] = SwiftlySkeletonGrid.guidePattern, perMinute: CGFloat = SwiftlyTokens.Size.guidePointsPerMinute, gap: CGFloat = SwiftlyTokens.Spacing.guideGap,
                rowHeight: CGFloat = SwiftlyTokens.Size.guideRow, ruler: CGFloat = SwiftlyTokens.Size.guideRuler,
                column: CGFloat = SwiftlyTokens.Size.guideChannelColumn, tileCorner: CGFloat = SwiftlyCorner.control,
                fill: Color = SwiftlyTokens.Colors.surfaceControl.color, label: Text) {
        self.rows = rows
        self.perMinute = perMinute
        self.gap = gap
        self.rowHeight = rowHeight
        self.ruler = ruler
        self.column = column
        self.tileCorner = tileCorner
        self.fill = fill
        self.label = label
    }

    public var body: some View { shell }

    @ViewBuilder private var shell: some View {
        // Wider and taller than the screen: a still scroll view keeps the rows from pushing the page's frame apart.
        ScrollView([.horizontal, .vertical]) {
            VStack(alignment: .leading, spacing: gap) {
                Color.clear.frame(height: ruler)
                ForEach(Array(rows.enumerated()), id: \.offset) { _, tiles in
                    HStack(spacing: gap) {
                        SwiftlySkeleton(corner: SwiftlyTokens.Radius.small, fill: fill)
                            .frame(width: SwiftlyPartsTheme.skeletonGuideLogo.width, height: SwiftlyPartsTheme.skeletonGuideLogo.height)
                            .padding(.leading, SwiftlyPartsTheme.skeletonGuideLead)
                            .frame(width: column, alignment: .leading)
                        ForEach(Array(tiles.enumerated()), id: \.offset) { _, minutes in
                            SwiftlySkeleton(corner: tileCorner, fill: fill)
                                .frame(width: CGFloat(minutes) * perMinute - gap, height: rowHeight)
                        }
                    }
                    .frame(height: rowHeight)
                }
            }
        }
        .scrollDisabled(true).scrollIndicators(.hidden)
        .accessibilityElement()
        .accessibilityLabel(label)
    }
}

// MARK: - A card (or a stack of cards) before it exists

/// The look of one card of the stack: sizes of the bars where the poster, the two lines and the pill will be.
public struct SwiftlySkeletonCardBars: Sendable {
    public var poster: CGSize
    public var lines: [CGSize]
    public var pill: CGSize
    /// Empty room at the trailing end (where the close button will be).
    public var tail: CGFloat
    public var spacing: CGFloat
    public var padding: EdgeInsets

    public init(poster: CGSize, lines: [CGSize], pill: CGSize, tail: CGFloat, spacing: CGFloat, padding: EdgeInsets) {
        self.poster = poster
        self.lines = lines
        self.pill = pill
        self.tail = tail
        self.spacing = spacing
        self.padding = padding
    }
}

/// The card stack before it exists: the same tone, corners, peek and hairline as the real cards, quiet bars where the
/// content will be, a faint light over them. It is laid out by the real, invisible cards on top of it.
public struct SwiftlySkeletonStack: View {
    public var count: Int
    public var cardHeight: CGFloat
    public var shownBehind: Int
    public var peek: CGFloat
    public var corner: CGFloat
    public var fill: Color
    public var barFill: Color
    /// The colour that darkens each card behind the front one.
    public var depthTone: Color
    public var hairline: Color
    public var light: Color
    public var shadow: Bool
    public var bars: SwiftlySkeletonCardBars

    public init(count: Int, cardHeight: CGFloat, shownBehind: Int, peek: CGFloat, corner: CGFloat, fill: Color, barFill: Color,
                depthTone: Color, hairline: Color, light: Color, shadow: Bool = false, bars: SwiftlySkeletonCardBars) {
        self.count = count
        self.cardHeight = cardHeight
        self.shownBehind = shownBehind
        self.peek = peek
        self.corner = corner
        self.fill = fill
        self.barFill = barFill
        self.depthTone = depthTone
        self.hairline = hairline
        self.light = light
        self.shadow = shadow
        self.bars = bars
    }

    public var body: some View { shell }

    @ViewBuilder private var shell: some View {
        let behind = max(min(count - 1, shownBehind), 0)
        ZStack(alignment: .top) {
            ForEach(Array((0...behind).reversed()), id: \.self) { depth in
                let shape = RoundedRectangle(cornerRadius: corner, style: .continuous)
                shape.fill(fill)
                    .overlay(shape.fill(depthTone.opacity(SwiftlyPartsTheme.skeletonDepthStep * Double(depth))))
                    .overlay(shape.strokeBorder(depth > 0 ? hairline : .clear, lineWidth: SwiftlyPartsTheme.tabHairline))
                    .overlay { if depth == 0 { barsView } }
                    .frame(height: cardHeight)
                    .scaleEffect(1 - SwiftlyPartsTheme.skeletonScaleStep * CGFloat(depth), anchor: .bottom)
                    .offset(y: CGFloat(depth) * peek)
                    .shadow(color: .black.opacity(shadow && count > 1 && depth < shownBehind ? SwiftlyPartsTheme.skeletonShadow : 0),
                            radius: SwiftlyTokens.Spacing.sm, y: SwiftlyPartsTheme.skeletonShadowDrop)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private var barsView: some View {
        let shapes = HStack(spacing: bars.spacing) {
            RoundedRectangle(cornerRadius: SwiftlyCorner.coverMini, style: .continuous)
                .frame(width: bars.poster.width, height: bars.poster.height)
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                ForEach(Array(bars.lines.enumerated()), id: \.offset) { _, line in
                    Capsule().frame(width: line.width, height: line.height)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Capsule().frame(width: bars.pill.width, height: bars.pill.height)
            Color.clear.frame(width: bars.tail, height: SwiftlyTokens.Size.edgeLine)
        }
        .padding(bars.padding)
        return shapes
            .foregroundStyle(barFill)
            .overlay { SwiftlySkeletonLight(tint: light).mask(shapes) }
    }
}

// MARK: - Posters: a tile, a grid and a home row before they exist

/// A poster (or landscape still) with two text lines below it, all as placeholders. One part, two sizes: a given width
/// (Mac, touch: 2:3 poster, title bar, shorter second bar) or the Apple TV metrics.
public struct SwiftlySkeletonPoster: View {
    private let width: CGFloat?
    private let landscape: Bool

    /// Mac and touch: a 2:3 poster of this width.
    public init(width: CGFloat) { self.width = width; self.landscape = false }
    /// Apple TV: poster or landscape still in the TV sizes.
    public init(landscape: Bool = false) { self.width = nil; self.landscape = landscape }

    public var body: some View {
        if let width { touch(width) } else { tv }
    }

    private func touch(_ width: CGFloat) -> some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            SwiftlySkeleton()
                .frame(width: width, height: width * 1.5)
            SwiftlySkeleton(corner: SwiftlyPartsTheme.skeletonPosterBarCorner)
                .frame(width: width, height: SwiftlyPartsTheme.skeletonTitleBar)
            SwiftlySkeleton(corner: SwiftlyPartsTheme.skeletonPosterBarCorner)
                .frame(width: SwiftlyPartsTheme.skeletonSecondBar, height: SwiftlyPartsTheme.skeletonSecondBarHeight)
        }
    }

    private var tv: some View {
        let width = landscape ? SwiftlyTokens.TV.Metrics.landW : SwiftlyTokens.TV.Metrics.posterW
        let height = landscape ? SwiftlyTokens.TV.Metrics.landH : SwiftlyTokens.TV.Metrics.posterH
        let bar = SwiftlyTokens.TV.Radius.coverMini / 2
        return VStack(alignment: .leading, spacing: 0) {
            SwiftlySkeleton().frame(width: width, height: height)
            SwiftlySkeleton(corner: bar).frame(width: width * 0.8, height: SwiftlyTokens.Size.skeletonTvLineH).padding(.top, SwiftlyTokens.TV.Spacing.sm)
            SwiftlySkeleton(corner: bar).frame(width: width * 0.4, height: SwiftlyTokens.Size.skeletonTvSubH).padding(.top, SwiftlyTokens.TV.Spacing.guideCellGap)
        }
        .frame(width: width, alignment: .leading)
    }
}

/// A grid of poster placeholders, as wide as the real one (Apple TV: seven columns).
public struct SwiftlySkeletonPosterGrid: View {
    public var columns: Int
    public var rails: Int

    public init(columns: Int = 7, rails: Int = 2) {
        self.columns = columns
        self.rails = rails
    }

    public var body: some View { shell }

    @ViewBuilder private var shell: some View {
        let count = max(columns, 1)
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: SwiftlyTokens.TV.Metrics.tileGap), count: count),
                  alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.railGap) {
            ForEach(0 ..< (count * rails), id: \.self) { _ in SwiftlySkeletonPoster() }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Lädt"))
    }
}

/// A title bar and a row of poster placeholders, for the home page (Apple TV).
public struct SwiftlySkeletonPosterRail: View {
    public var landscape: Bool

    public init(landscape: Bool = false) { self.landscape = landscape }

    public var body: some View { shell }

    @ViewBuilder private var shell: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            SwiftlySkeleton(corner: SwiftlyTokens.TV.Radius.coverMini / 2).frame(width: SwiftlyTokens.Size.skeletonTvBannerW, height: SwiftlyTokens.Size.skeletonTvBannerH)
            HStack(spacing: SwiftlyTokens.TV.Metrics.tileGap) {
                ForEach(0 ..< 5, id: \.self) { _ in SwiftlySkeletonPoster(landscape: landscape) }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Lädt"))
    }
}
