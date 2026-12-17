import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

// The header picture of a film or series page (and any page whose picture should move like Apple TV's): ONE modifier for
// both motions of the picture.
//  - Pulled down past the top it stretches: the top stays at the screen's top, the bottom edge follows the finger.
//  - Scrolled up it goes at half the speed of the content (`heroParallaxSpeed`), and is cut at the picture's own bottom
//    edge, so it never runs over the rows under it.
// Computed in `visualEffect`, in the drawing pass of the same frame as the scroll: nothing arrives a frame late.

private struct HeroParallax: ViewModifier {
    let height: CGFloat
    let space: String
    let parallax: Bool

    /// Test lever: no stretch on the pull down (the picture keeps its height and a strip opens above it), to show the
    /// proof fails without the stretch.
    private static let stretchOff = ProcessInfo.processInfo.environment["SWIFTLY_HERO_STRETCH_OFF"] != nil
    /// Test probe (only with SWIFTLY_HERO_LOG=<file>): the picture's rendered frame, once per screen frame.
    private static let logPath = ProcessInfo.processInfo.environment["SWIFTLY_HERO_LOG"]

    func body(content: Content) -> some View {
        content
            .background { probe }
            .visualEffect { [height, space, parallax] picture, status in
                let top = status.frame(in: .named(space)).minY
                let stretch = Self.stretchOff ? 0 : max(0, top)
                let mass = (height + stretch) / max(height, 1)
                let drift = parallax ? -min(0, top) * SwiftlyPending.heroParallaxSpeed : 0
                return picture.scaleEffect(mass, anchor: .bottom).offset(y: drift)
            }
            // The picture's bottom stays at the frame's bottom; upward nothing is cut (the stretch reaches over the top).
            .mask(alignment: .bottom) {
                Rectangle().frame(width: SwiftlyPending.heroClipReach, height: SwiftlyPending.heroClipReach)
            }
    }

    @ViewBuilder private var probe: some View {
        #if canImport(UIKit) && !os(tvOS)
        if let path = Self.logPath { HeroProbeView(path: path) }
        #endif
    }
}

#if canImport(UIKit) && !os(tvOS)
/// Sits inside the scaled picture, so its layer carries the picture's transform. Every screen frame it reads the
/// *presentation* layers (what is on the screen, not what is queued), and writes a line when something moved:
/// `time  id  offset  heroTop  heroHeight  gap`, with `offset` the scroll view's content offset (negative = pulled down),
/// `heroTop`/`heroHeight` the picture's frame in the window, `gap` the empty strip between the scroll view's top and the
/// picture's top (positive = a strip shows). Reading both from the presentation tree keeps them from the same frame.
private struct HeroProbeView: UIViewRepresentable {
    let path: String
    func makeUIView(context: Context) -> HeroProbe { HeroProbe(path: path) }
    func updateUIView(_ uiView: HeroProbe, context: Context) {}
}

private final class HeroProbe: UIView {
    private let path: String
    private var link: CADisplayLink?
    private var last: (offset: CGFloat, top: CGFloat, height: CGFloat)?
    private lazy var id = String(UInt(bitPattern: ObjectIdentifier(self).hashValue) % 10000)

    init(path: String) {
        self.path = path
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        isAccessibilityElement = false
        backgroundColor = .clear
    }
    required init?(coder: NSCoder) { fatalError() }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        link?.invalidate(); link = nil
        guard window != nil else { return }
        let l = CADisplayLink(target: Target(probe: self), selector: #selector(Target.tick))
        l.add(to: .main, forMode: .common)
        link = l
    }

    private final class Target: NSObject {
        weak var probe: HeroProbe?
        init(probe: HeroProbe) { self.probe = probe }
        @objc func tick(_ link: CADisplayLink) { if let probe { probe.tick() } else { link.invalidate() } }
    }

    private var scrollView: UIScrollView? {
        var v = superview
        while let s = v { if let sv = s as? UIScrollView { return sv }; v = s.superview }
        return nil
    }

    fileprivate func tick() {
        guard let window, let sv = scrollView else { return }
        let me = layer.presentation() ?? layer
        let win = window.layer.presentation() ?? window.layer
        let svLayer = sv.layer.presentation() ?? sv.layer
        let hero = me.convert(me.bounds, to: win)
        let svFrame = svLayer.convert(svLayer.bounds, to: win)
        let offset = svLayer.bounds.origin.y + sv.adjustedContentInset.top
        let now = (offset: offset, top: hero.minY, height: hero.height)
        if let last, abs(last.offset - now.offset) < 0.01, abs(last.top - now.top) < 0.01, abs(last.height - now.height) < 0.01 { return }
        last = now
        let gap = hero.minY - svFrame.minY
        let line = String(format: "%.4f\t%@\t%.2f\t%.2f\t%.2f\t%.2f\n", Date().timeIntervalSince1970, id, offset, hero.minY, hero.height, gap)
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(Data(line.utf8)); try? h.close() }
        else { FileManager.default.createFile(atPath: path, contents: Data(line.utf8)) }
    }
}
#endif

extension View {
    /// The header picture's stretch and parallax, measured against the scroll view's named space.
    /// - `parallax`: `false` keeps only the stretch (the iPad picture that runs out softly on its own).
    public func swiftlyHeroParallax(height: CGFloat, in space: String, parallax: Bool = true) -> some View {
        modifier(HeroParallax(height: height, space: space, parallax: parallax))
    }
}

extension View {
    /// The page's colour behind the header picture stretches with it on the pull down: its top stays at the screen's top
    /// while its bottom follows the finger, so no strip of plain ground opens above it (iPad title page: „was
    /// aber nicht sich mitskaliert, ist die Hintergrundfarbe oben … Die Farbe ist oben fest, genauso wie das Bild oben“).
    /// Same frame and pass as `swiftlyHeroParallax`, without the parallax and the cut.
    public func swiftlyBackdropStretch(in space: String) -> some View {
        visualEffect { colour, status in
            let frame = status.frame(in: .named(space))
            let stretch = max(0, frame.minY)
            return colour.scaleEffect(x: 1, y: (frame.height + stretch) / max(frame.height, 1), anchor: .bottom)
        }
    }
}
