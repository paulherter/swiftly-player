import SwiftUI
import SwiftlyDesign
#if os(iOS)
import CoreImage
import UIKit
#endif

// **"Wer schaut?" -> Start, the entrance** (v3 timeline: Design-Arbeit/player/start-animation/v3/index.html, BEWEGUNG.md).
// One motion with one lead: the picked profile circle flies to the header's profile circle as ONE element on ONE spring and
// hands over without a jump; everything else follows it on the app's own springs. No black, no loading phase, no curve.
// Parts, none of them a live effect over moving content and none of them a layer that can take a touch:
//  - `LaunchEntrance`: Start holds its rows, header and tab bar back while the picker stands, then they come in on the table below.
//  - `LaunchGround`: the picker's ground, ONE pre-blurred picture (a mosaic of stored Start pictures, blurred once, kept
// on the device); only its opacity moves.

/// Seconds after the tap, from the v3 timeline table (the artifact's `TIMELINE`).
enum LaunchTiming {
    // Not everything at once: one lead, the rest quieter and a little later.
    /// leave (exit 0.21): the question, the server's name, the button, the other people. Starts at the tap.
    static let leave = 0.0
    /// The picked circle's flight (system spring 0.5 / 0.825): position and size together.
    static let flightStart = 0.02
    /// The lead's spring: SwiftUI's documented default `spring(response:dampingFraction:)` values; the zoom transition's own are not public.
    static let flight: Animation = SwiftlyPending.launchFlight
    /// Until that spring rests within 0.1 % (solved from the damped spring, as the artifact does: 0.69 s).
    static let flightRest = 0.69
    /// The glass ground dissolves (sheet 0.38), opacity only.
    static let groundStart = 0.12
    /// Start's header glyph (reveal 0.24), the tab bar (land 0.30, 8 pt up), the rows (land 0.30, 12 pt up).
    static let headerStart = 0.26
    static let tabsStart = 0.29
    static let tabsRise: CGFloat = 8
    static let rowStart = 0.33
    static let rowRise: CGFloat = 12
    /// Start delay of row `index` after the first row (the page's first rail is index 1; strictly increasing): 0, 70, 120 ms.
    static func rowDelay(_ index: Int) -> Double {
        switch index {
        case ...1: 0
        case 2: 0.07
        case 3: 0.12
        default: 0.12 + 0.05 * Double(index - 3)
        }
    }
    static var rowMove: (Double) -> Animation { { SwiftlyMotion.animation(.emphasizedLand).delay($0) } }
    static var rowFade: (Double) -> Animation { { SwiftlyMotion.standard.delay($0) } }
    /// Reduce Motion: the picker fades as a whole (`reducedFade`) and leaves the tree after this.
    static let reducedLeave = 0.30

    // The picker's own entrance at a cold start (sheet 0.38 for the ground and the people's scale, reveal 0.24 for the fades).
    static let enterTitleDelay = 0.08
    static let enterPeopleDelay = 0.16
    static let enterButtonDelay = 0.30
    static let enterScale: CGFloat = 0.96
}

/// **The cold start as one state machine**: the picker comes in, a person is chosen, the circle flies to the header and the
/// picker is gone. Transitions live here and nowhere else; an event that does not fit the stage changes nothing.
enum ColdStartStage: Equatable {
    case entering, choosing, leaving, gone

    enum Event { case entered, chose, gone }

    mutating func apply(_ event: Event) {
        switch (self, event) {
        case (.entering, .entered): self = .choosing
        case (.entering, .chose), (.choosing, .chose): self = .leaving
        case (.leaving, .gone), (.choosing, .gone), (.entering, .gone): self = .gone
        default: break
        }
    }
}

/// Start's rows, header, tab bar and profile circle wait while the picker stands; the flow brings them in on the timeline.
@MainActor @Observable
final class LaunchEntrance {
    static let shared = LaunchEntrance()
    /// Start shows no rows and no glow.
    private(set) var hold = false
    /// The last beat: rows are built (invisible) so they can enter one by one.
    private(set) var building = false
    /// Rows use the launch timing (`RailsEntrance`).
    private(set) var entering = false
    private var generation = 0
    /// A release is on its way (set by `release`, cleared when the rows are free).
    private(set) var releasing = false
    /// The header's glyphs (watchlist) and the tab bar wait for their moment.
    private(set) var headerIn = true
    private(set) var tabsIn = true
    /// The header's profile circle stands invisible: the flying circle is the one picture until it lands on this spot.
    private(set) var profileHeld = false
    /// Where the header's profile circle stands (global); reported by the header, read at the tap.
    @ObservationIgnored var headerProfile = CGRect.zero

    func begin() {
        releasing = false
        generation += 1
        hold = true
        entering = true
        headerIn = false
        tabsIn = false
        profileHeld = true
        let mine = generation
        // Start's rows are built (invisible) while the picker stands still, so the tap never builds them mid-flight: that was
        // the small hitch as the page slid in.
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(0.9))
            if mine == generation, hold { building = true }
        }
        // Whatever happens to the picker, Start is never held for good.
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(10))
            if mine == generation, hold { release(after: 0) }
        }
    }

    /// Whatever closed the picker (own button, a cover dismissed by the system, a width change on iPad), Start's rows are
    /// never left held: frees them unless a release is already on its way (that one keeps its own timing).
    func ensureReleased() {
        guard hold, !releasing else { return }
        release(after: 0.05)
    }

    /// The rows start `delay` seconds from now. `chrome`: header, tab bar and profile circle come with them (every way out
    /// but the flight, which brings them on its own times).
    func release(after delay: Double, chrome: Bool = true) {
        guard hold else { return }
        generation += 1
        releasing = true
        let mine = generation
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(max(0, delay - 0.03)))
            guard mine == generation else { return }
            building = true
            try? await Task.sleep(for: .milliseconds(30))
            guard mine == generation else { return }
            hold = false
            building = false
            releasing = false
            if chrome { settleChrome() }
            AccountSwitchTransition.note("wer 3: reihen frei")
            try? await Task.sleep(for: .seconds(2))
            if mine == generation { entering = false }
        }
    }

    /// Header glyphs, tab bar and profile circle all stand (they animate in by their own parts).
    func settleChrome() {
        headerIn = true
        tabsIn = true
        profileHeld = false
    }

    /// **The flight's tap**: the page's parts come in on the table, each at its time after the tap. Rows go through `release`.
    func playStart() {
        release(after: LaunchTiming.rowStart, chrome: false)
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(LaunchTiming.headerStart))
            headerIn = true
            try? await Task.sleep(for: .seconds(LaunchTiming.tabsStart - LaunchTiming.headerStart))
            tabsIn = true
        }
    }

    /// The flying circle rests exactly on the header's: the header's own picture takes over in the same frame.
    func handOver() { profileHeld = false }
}

/// A part of Start's chrome that waits for the entrance: the header's glyphs fade in, the tab bar fades and rises 8 pt.
extension View {
    /// The tab bar's part of the cold start (`LaunchChrome`); the video app only (Swiftly Music has no launch picker).
    func launchChromeTabs() -> some View { modifier(LaunchChrome(part: .tabs)) }
}

struct LaunchChrome: ViewModifier {
    enum Part { case header, tabs }
    let part: Part

    @ViewBuilder func body(content: Content) -> some View {
        let entrance = LaunchEntrance.shared
        let shown = part == .header ? entrance.headerIn : entrance.tabsIn
        let calm = Theme.motionReduced
        // The tab bar: only its tabs fade and rise; its blurred ground stands from the first frame (see `swiftlyTabItemsEntry`).
        if part == .tabs {
            content
                .environment(\.swiftlyTabItemsEntry, SwiftlyTabItemsEntry(rise: !shown && !calm ? LaunchTiming.tabsRise : 0,
                                                                          opacity: shown ? 1 : 0))
                .animation(calm ? Theme.fadeReduced : SwiftlyMotion.animation(.emphasizedLand), value: shown)
        } else {
            content
                .opacity(shown ? 1 : 0)
                .animation(calm ? Theme.fadeReduced : SwiftlyMotion.standard, value: shown)
        }
    }
}

/// A few pictures of the Start page, kept on the device for the launch picker's ground.
@MainActor enum StartPictures {
    private static let key = "start.driftPictures"
    static var urls: [URL] {
        get { (UserDefaults.standard.stringArray(forKey: key) ?? []).compactMap { URL(string: $0) } }
        set {
            let text = newValue.map(\.absoluteString)
            if text != UserDefaults.standard.stringArray(forKey: key) { UserDefaults.standard.set(text, forKey: key) }
        }
    }
}

#if os(iOS)
/// **The picker's ground**: a slow wall of the server's covers (or, with nothing stored, Swiftly colour fields), drawn small
/// ONCE (`LaunchGroundImage`: cells of cached pictures, one wide Gaussian blur, stored as a tiny file so a cold start has it in
/// the first frame) and kept dark. The view upscales that one image; the only things that move are a slow Core Animation
/// drift on the render server (`WallDrift`, no per-frame work on the main thread) and the opacity (`out`).
struct LaunchGround: View {
    let out: Bool
    let reduce: Bool
    /// The wall and its glow come in with the picker (a fade over the plain ground that the launch screen already shows).
    let entered: Bool
    /// Only ever the stored file, in the first frame, else the colour fields. A wall made during this launch is stored for the
    /// NEXT one and never blended in late: that was the "blur without a background, then a jump".
    @State private var picture: UIImage = LaunchGroundImage.stored() ?? LaunchGroundImage.fields

    var body: some View {
        // **Each animation sits right behind the opacity it drives, never over the whole stack.** One `.animation(value:)` over
        // the ZStack also animated the ground's own size: the first layout pass (zero, then the screen) swept in as a thin grey
        // strip above the Dynamic Island.
        let fadeIn: Animation? = reduce ? nil : SwiftlyMotion.sheet
        return ZStack {
            Theme.reason
            WallDrift(image: picture, drifts: !reduce)
                .opacity(entered ? LaunchGroundImage.wallOpacity : 0)
                .animation(fadeIn, value: entered)
            SwiftlyTokens.Colors.scrimMenu.color.opacity(0.55)
            LookGlowLayer(glow: .soft).allowsHitTesting(false)
                .opacity(entered ? 0.5 : 0)
                .animation(fadeIn, value: entered)
        }
        .opacity(out ? 0 : 1)
        .animation(reduce ? SwiftlyMotion.reducedFade : SwiftlyMotion.sheet.delay(LaunchTiming.groundStart), value: out)
        .allowsHitTesting(false)
        // The ground fills the whole screen, the status-bar strip and the Dynamic Island's edge included.
        .ignoresSafeArea(.all, edges: .all)
        .task {
            let urls = StartPictures.urls
            guard !urls.isEmpty else { return }
            var images: [CGImage] = []
            for url in urls.prefix(LaunchGroundImage.cells) {
                if let image = ImageCache.shared.cachedCGImage(url) { images.append(image) }
                else if let image = await ImageCache.shared.loadCGImage(url) { images.append(image) }
            }
            guard !images.isEmpty else { return }
            let made = await Task.detached(priority: .utility) { LaunchGroundImage.make(images) }.value
            guard let made else { return }
            LaunchGroundImage.store(made)
        }
    }
}

/// The wall as one layer: a bit larger than the screen, drifting slowly on two unequal, autoreversing Core Animation
/// translations (the render server moves it; nothing is re-rendered or re-laid-out per frame). Reduce Motion: it stands.
private struct WallDrift: UIViewRepresentable {
    let image: UIImage
    let drifts: Bool

    func makeUIView(context: Context) -> WallView { WallView() }
    func updateUIView(_ view: WallView, context: Context) {
        if view.picture.image !== image { view.picture.image = image }
        view.drifts = drifts
    }

    final class WallView: UIView {
        let picture = UIImageView()
        var drifts = true { didSet { if drifts != oldValue { sync() } } }
        override init(frame: CGRect) {
            super.init(frame: frame)
            picture.contentMode = .scaleAspectFill
            picture.layer.minificationFilter = .trilinear
            addSubview(picture)
            clipsToBounds = true
            isUserInteractionEnabled = false
        }
        required init?(coder: NSCoder) { fatalError() }

        override func layoutSubviews() {
            super.layoutSubviews()
            // 30 % larger than the screen: room for the drift on every side.
            picture.frame = bounds.insetBy(dx: -bounds.width * 0.15, dy: -bounds.height * 0.15)
            sync()
        }
        override func didMoveToWindow() { super.didMoveToWindow(); sync() }

        private func sync() {
            guard window != nil, bounds.width > 0 else { return }
            if !drifts { picture.layer.removeAllAnimations(); return }
            guard picture.layer.animation(forKey: "driftX") == nil else { return }
            func drift(_ path: String, by travel: CGFloat, seconds: Double) {
                let move = CABasicAnimation(keyPath: path)
                move.fromValue = -travel
                move.toValue = travel
                move.duration = seconds
                move.autoreverses = true
                move.repeatCount = .infinity
                move.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                move.isAdditive = true
                picture.layer.add(move, forKey: path == "transform.translation.x" ? "driftX" : "driftY")
            }
            drift("transform.translation.x", by: bounds.width * 0.11, seconds: 38)
            drift("transform.translation.y", by: bounds.height * 0.11, seconds: 52)
        }
    }
}

enum LaunchGroundImage {
    /// How many covers the wall holds (3 columns x 4 rows of cells).
    static let cells = 12
    /// The wall's strength over the plain ground: dark.
    static let wallOpacity: Double = 0.7
    static let width = 90, height = 192, columns = 3, rows = 4

    private static var file: URL {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("launch-ground-wall.png")
    }
    static func stored() -> UIImage? { UIImage(contentsOfFile: file.path) }
    static func store(_ image: UIImage) { try? image.pngData()?.write(to: file, options: .atomic) }

    /// Nothing stored (no server yet, no pictures, first launch): Swiftly's colour fields under the same blur, made once.
    @MainActor static let fields: UIImage = {
        let accent = UIColor(Theme.accent)
        return makeFields([accent, UIColor(SwiftlyPending.launchField1.color), UIColor(SwiftlyPending.launchField2.color),
                           UIColor(SwiftlyPending.launchField3.color)])
            ?? UIImage()
    }()

    private static func context() -> CGContext? {
        guard let ctx = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        ctx.interpolationQuality = .high
        ctx.setFillColor(CGColor(red: 0.04, green: 0.04, blue: 0.05, alpha: 1))
        ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))
        return ctx
    }

    /// One Gaussian blur, wide enough that no edge or letter survives.
    nonisolated private static func blurred(_ ctx: CGContext) -> UIImage? {
        guard let small = ctx.makeImage() else { return nil }
        let rect = CGRect(x: 0, y: 0, width: width, height: height)
        let input = CIImage(cgImage: small).clampedToExtent()
        guard let blur = CIFilter(name: "CIGaussianBlur", parameters: [kCIInputImageKey: input, kCIInputRadiusKey: 6]),
              let output = blur.outputImage?.cropped(to: rect),
              let cg = CIContext().createCGImage(output, from: rect) else { return nil }
        return UIImage(cgImage: cg)
    }

    nonisolated static func make(_ images: [CGImage]) -> UIImage? {
        guard let ctx = context() else { return nil }
        let cw = CGFloat(width) / CGFloat(columns), ch = CGFloat(height) / CGFloat(rows)
        for index in 0 ..< columns * rows {
            let column = index % columns, row = index / columns
            let image = images[index % images.count]
            // Every other column sits half a cell lower: a wall, not a grid.
            let lift = column % 2 == 1 ? ch / 2 : 0
            let cell = CGRect(x: CGFloat(column) * cw, y: CGFloat(rows - 1 - row) * ch - lift, width: cw, height: ch)
            let scale = max(cw / CGFloat(image.width), ch / CGFloat(image.height))
            let size = CGSize(width: CGFloat(image.width) * scale, height: CGFloat(image.height) * scale)
            ctx.saveGState()
            ctx.clip(to: cell.insetBy(dx: 1, dy: 1))
            ctx.draw(image, in: CGRect(x: cell.midX - size.width / 2, y: cell.midY - size.height / 2, width: size.width, height: size.height))
            ctx.restoreGState()
        }
        return blurred(ctx)
    }

    nonisolated static func makeFields(_ colors: [UIColor]) -> UIImage? {
        guard let ctx = context(), !colors.isEmpty else { return nil }
        let spots: [(CGFloat, CGFloat, CGFloat)] = [(0.2, 0.85, 0.7), (0.85, 0.65, 0.65), (0.3, 0.4, 0.7), (0.8, 0.15, 0.6)]
        for (index, spot) in spots.enumerated() {
            let color = colors[index % colors.count].cgColor
            let center = CGPoint(x: spot.0 * CGFloat(width), y: spot.1 * CGFloat(height))
            let radius = spot.2 * CGFloat(width)
            if let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(),
                                         colors: [color, color.copy(alpha: 0) ?? color] as CFArray, locations: [0, 1]) {
                ctx.drawRadialGradient(gradient, startCenter: center, startRadius: 0, endCenter: center, endRadius: radius, options: [])
            }
        }
        return blurred(ctx)
    }
}

#endif
