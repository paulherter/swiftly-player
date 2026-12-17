import SwiftUI

// One zoom open for every tile that opens a page (Apple's way): the page grows out of the tapped tile, the back
// movement (button or swipe) shrinks it into the tile again. Page-agnostic: films, series, albums and artists use the
// same three calls. Under Reduce Motion the destination does not ask for the zoom, so the push is a plain fade.
//
//   stack:        .swiftlyZoomScope()                        (on the NavigationStack itself, so pushed pages see it too)
//   tile:         .swiftlyZoomSource(id: item.id, row: …)    (on the link / button that pushes; `row` only where one
//                                                              title can sit in two rows)
//   destination:  .swiftlyZoomDestination(id: item.id)       (on the pushed page's root)
//
// iOS 18 and later; elsewhere the three modifiers do nothing.

private struct SwiftlyZoomNamespaceKey: EnvironmentKey { static let defaultValue: Namespace.ID? = nil }

extension EnvironmentValues {
    /// The namespace of the zoom scope the view sits in; `nil` outside one.
    public var swiftlyZoomNamespace: Namespace.ID? {
        get { self[SwiftlyZoomNamespaceKey.self] }
        set { self[SwiftlyZoomNamespaceKey.self] = newValue }
    }
}

/// What a source tile is called inside its scope: the title plus the row it sits in, so the same title in two rows
/// (continue watching, recently added) gives two different sources. A single source id seen twice is ambiguous.
private struct SwiftlyZoomKey<ID: Hashable>: Hashable {
    let row: String
    let id: ID
}

/// Remembers which row of a title was touched last, so the pushed page zooms back into that very tile.
/// Not observed: it is only read when a destination is built.
@Observable
@MainActor
public final class SwiftlyZoomPick {
    @ObservationIgnored private var picked: (row: String, id: AnyHashable)?
    @ObservationIgnored private var seen: [AnyHashable: String] = [:]
    /// The source tile whose page is open. Its tile is drawn above its neighbours, so the cover that flies back into it
    /// is never covered by the tiles beside it (z-order of siblings in a row or grid; the flying cover lives in its tile).
    var lifted: AnyHashable?
    func register(row: String, id: AnyHashable) { seen[id] = row }
    /// Finger down on a tile of `row`.
    public func note(row: String, id: AnyHashable) { picked = (row, id) }
    func row(for id: AnyHashable) -> String {
        if let picked, picked.id == id { return picked.row }
        return seen[id] ?? ""
    }
}

private struct SwiftlyZoomPickKey: EnvironmentKey { static let defaultValue: SwiftlyZoomPick? = nil }

extension EnvironmentValues {
    /// The pick of the zoom scope the view sits in.
    public var swiftlyZoomPick: SwiftlyZoomPick? {
        get { self[SwiftlyZoomPickKey.self] }
        set { self[SwiftlyZoomPickKey.self] = newValue }
    }
}

private struct SwiftlyZoomScope: ViewModifier {
    @Namespace private var namespace
    @State private var pick = SwiftlyZoomPick()
    func body(content: Content) -> some View {
        return content
            .environment(\.swiftlyZoomNamespace, namespace)
            .environment(\.swiftlyZoomPick, pick)
    }
}

/// **Only the picture is the source** (Apple's App Store and TV app: the page grows out of the artwork, the caption under it
/// stands still). The source modifier hands the key down; a `SwiftlyTile` inside claims it for its picture (`swiftlyZoomPicture`),
/// and the whole view is the source only where nothing inside claimed it (a bare cover in a row). Before 08.12. the whole tile
/// was the source and the caption was hidden while the page was open, so it came back only after the flight ("der Text
/// unten kommt so 10 Minuten später erst").
struct SwiftlyZoomSlot: Equatable {
    let namespace: Namespace.ID
    let key: AnyHashable
}

extension EnvironmentValues {
    @Entry var swiftlyZoomSlot: SwiftlyZoomSlot? = nil
}

/// `true` once a picture inside the source took the slot.
private struct SwiftlyZoomClaimedKey: PreferenceKey {
    static let defaultValue = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) { value = value || nextValue() }
}

/// The key the whole view uses while a picture inside holds the real one: never matched by a destination.
private struct SwiftlyZoomUnusedKey: Hashable { let key: AnyHashable }

private struct SwiftlyZoomSource<ID: Hashable>: ViewModifier {
    let id: ID
    let row: String
    let explicit: Namespace.ID?
    @Environment(\.swiftlyZoomNamespace) private var scoped
    @Environment(\.swiftlyZoomPick) private var pick
    @State private var claimed = false

    func body(content: Content) -> some View {
        #if os(iOS)
        if #available(iOS 18.0, *), let namespace = explicit ?? scoped {
            let key = SwiftlyZoomKey(row: row, id: id)
            content
                .environment(\.swiftlyZoomSlot, SwiftlyZoomSlot(namespace: namespace, key: AnyHashable(key)))
                .onPreferenceChange(SwiftlyZoomClaimedKey.self) { claimed = $0 }
                .modifier(SwiftlyZoomWholeSource(key: claimed ? AnyHashable(SwiftlyZoomUnusedKey(key: AnyHashable(key))) : AnyHashable(key), namespace: namespace))
                .onAppear { pick?.register(row: row, id: id) }
                // The touched tile is the one the page grows out of and closes into, also when the same title stands in
                // two rows („Wenn ich den dann unten öffne, öffnet der den von oben“).
                .simultaneousGesture(TapGesture().onEnded { pick?.note(row: row, id: id) })
        } else {
            content
        }
        #else
        content
        #endif
    }
}

#if os(iOS)
@available(iOS 18.0, *)
private struct SwiftlyZoomWholeSource: ViewModifier {
    let key: AnyHashable
    let namespace: Namespace.ID
    func body(content: Content) -> some View { content.matchedTransitionSource(id: key, in: namespace) }
}

/// The picture inside a zoom source: it takes the slot and becomes what flies.
struct SwiftlyZoomPicture: ViewModifier {
    @Environment(\.swiftlyZoomSlot) private var slot
    func body(content: Content) -> some View {
        if #available(iOS 18.0, *), let slot {
            content
                .matchedTransitionSource(id: slot.key, in: slot.namespace)
                .preference(key: SwiftlyZoomClaimedKey.self, value: true)
        } else {
            content
        }
    }
}
#endif

private struct SwiftlyZoomDestination<ID: Hashable>: ViewModifier {
    let id: ID
    var row: String? = nil
    let explicit: Namespace.ID?
    @Environment(\.swiftlyZoomNamespace) private var scoped
    @Environment(\.swiftlyZoomPick) private var pick
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// Off while this page zooms open (see `SwiftlyClosingTapGate.Probe.blockSource`): it takes no touch until UIKit's
    /// transition is over.
    @State private var touchable = true

    func body(content: Content) -> some View {
        #if os(iOS)
        // Reduce Motion: no zoom, the stack's own push, which then is a plain fade.
        if #available(iOS 18.0, *), !reduceMotion, let namespace = explicit ?? scoped {
            let key = SwiftlyZoomKey(row: row ?? pick?.row(for: id) ?? "", id: id)
            // Apple's zoom and nothing else ("B it is": the page is a full-screen cover, whose zoom leaves the
            // grid beneath usable at once; the stack's zoom pop held every touch for about a second, ZoomProbe A).
            if SwiftlyMacZoom.runs {
                content.modifier(SwiftlyMacZoomIn())
            } else {
                content.navigationTransition(.zoom(sourceID: key, in: namespace))
            }
        } else {
            content
        }
        #else
        content
        #endif
    }
}

#if os(iOS)
/// **The flying card takes the touches it covers.** While a page flies back into its tile, UIKit draws it in a morph view that
/// takes no touch of its own, and the page's own view is switched off, so a finger on the card reached whatever the page
/// beneath had under it (a Merken, a play button, another tile: "ich mache es klein, drücke drauf ... auf einmal
/// steht da Merken ... bin ich im Player drin"). This view sits above the morph in the window from the first frame of the close
/// until the morph is gone and swallows every touch inside the card as it is drawn right now, except on the tile the card is
/// flying into (Apple's zoom is interruptible: a tap there opens the page again). Outside the card the touch falls through.
final class ClosingShield: UIView {
    /// The tile the card is flying into (window points): a tap there falls through and opens the page again.
    var tile: CGRect = .zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        isUserInteractionEnabled = true
        accessibilityIdentifier = "closing-shield"
        isAccessibilityElement = false
        accessibilityElementsHidden = true
    }
    required init?(coder: NSCoder) { fatalError() }

    /// The shield is only as big as the card drawn this frame (its own frame), never the whole window.
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard bounds.contains(point) else { return nil }
        return tile.contains(convert(point, to: nil)) ? nil : self
    }
}

/// **The list under a closing page scrolls from the first frame.** "Sobald ich rausgehe, muss ich erstmal so
/// eine halbe Sekunde warten, gefühlt, bis ich scrollen kann." His log (16:37-16:38): while the card flies back (about
/// 1.2 s, longer with the spring's tail) every first drag landed on the page's own hosting view, not in its list: SwiftUI
/// takes no hit inside the stack while the zoom's morph is on screen, so the scroll view's pan was never offered the touch
/// (old page already out of the window, shield gone). Apple's grid scrolls while the photo still flies. So while a morph
/// is in the window, a hit that SwiftUI gives back to the page's root view itself goes to the deepest visible scroll view
/// under the finger instead. A drag scrolls the list; a tap there selects nothing (no ghost), the flight continues.
@MainActor
enum SwiftlyScrollThrough {
    private static var done = Set<ObjectIdentifier>()
    /// Test lever (SWIFTLY_NO_SCROLL_THROUGH): the stack as before, to show the proof fails without it.
    private static let off = ProcessInfo.processInfo.environment["SWIFTLY_NO_SCROLL_THROUGH"] != nil

    static func install(on view: UIView) {
        let cls: AnyClass = type(of: view)
        guard !off, !done.contains(ObjectIdentifier(cls)) else { return }
        done.insert(ObjectIdentifier(cls))
        let sel = #selector(UIView.hitTest(_:with:))
        guard let method = class_getInstanceMethod(cls, sel) else { return }
        typealias Hit = @convention(c) (UIView, Selector, CGPoint, UIEvent?) -> UIView?
        let original = unsafeBitCast(method_getImplementation(method), to: Hit.self)
        let block: @convention(block) (UIView, CGPoint, UIEvent?) -> UIView? = { me, point, event in
            let hit = original(me, sel, point, event)
            guard hit === me, let window = me.window,
                  window.subviews.contains(where: { NSStringFromClass(type(of: $0)).contains("MorphAnimationContainerView") }),
                  let scroll = deepestScroll(in: me, at: point) else { return hit }
            SwiftlyTouchTrace.note("Zug durch zur Liste (Karte fliegt noch)")
            return scroll
        }
        let imp = imp_implementationWithBlock(block)
        if !class_addMethod(cls, sel, imp, method_getTypeEncoding(method)) { method_setImplementation(method, imp) }
    }

    private static func deepestScroll(in root: UIView, at point: CGPoint) -> UIScrollView? {
        var best: UIScrollView?
        func walk(_ v: UIView) {
            for sub in v.subviews.reversed() where !sub.isHidden && sub.alpha > 0.01 && sub.isUserInteractionEnabled {
                let p = sub.convert(point, from: root)
                guard sub.bounds.contains(p) || !sub.clipsToBounds else { continue }
                if let s = sub as? UIScrollView, s.bounds.contains(p) { best = s; walk(s); return }
                walk(sub)
                if best != nil { return }
            }
        }
        walk(root)
        return best
    }
}

/// **A page that is being closed takes no taps.** Hit-testing follows the gesture, not the end of the animation: from the
/// first frame of the pop (back button, or the finger starting the edge swipe) the pushed page's view stops taking touches,
/// so a tap where its Play / Merken button was lands on nothing instead of on the vanishing page. A cancelled swipe ends
/// the transition and the page takes touches again. One place for every page that uses the zoom (films, series, albums,
/// artists). Watches the navigation controller's transition once per frame: appearance callbacks of a hosted helper
/// controller are not reliable under SwiftUI's stack (measured: they never came).
private struct SwiftlyClosingTapGate: UIViewRepresentable {
    let touchable: (Bool) -> Void
    func makeUIView(context: Context) -> Probe { let p = Probe(); p.onTouchable = touchable; return p }
    func updateUIView(_ view: Probe, context: Context) { view.onTouchable = touchable }

    static let wake = Notification.Name("swiftlyZoomGateWake")

    final class Probe: UIView {
        /// Sets the page's own `allowsHitTesting` (SwiftUI's, which UIKit's coordinator never turns back on by itself).
        var onTouchable: ((Bool) -> Void)?
        private var link: CADisplayLink?
        private weak var lastNav: UINavigationController?
        private weak var lastPage: UIViewController?
        private weak var lastWindow: UIWindow?
        private var idleFrames = 0
        private var observing = false
        private weak var observedPan: UIGestureRecognizer?
        // Read once: `ProcessInfo.environment` copies the whole dictionary on every call.
        private static let fixesOff = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_FIXES_OFF"] != nil
        private static let keepContent = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_KEEP_CONTENT"] != nil
        private static let hitLog = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_HIT_LOG"]
        private static let hitPoint = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_HIT_POINT"]
        /// Test probe (SWIFTLY_ZOOM_GRID_LOG=<file>): once per closing frame, a grid of screen points: which of them lie inside
        /// the flying card and who would take a touch there (the page beneath, the morph, the shield, nothing of the app).
        private static let gridLog = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_GRID_LOG"]
        /// Test lever: the gate as it was before the popped / drag fixes (touches back at the coordinator's end, content hidden
        /// under the finger), to show the proofs fail without them.
        private static let oldGate = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_OLD_GATE"] != nil
        /// Test probe (SWIFTLY_ZOOM_TREE_LOG=<file>): once per frame of the close, after Core Animation committed, what the
        /// screen shows of the page (its rect, scale, what of its content is still opaque, the portals that copy it) and on
        /// a few frames the view tree of the transition. Read by the test, never by the app.
        private static let treeLog = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_TREE_LOG"]
        /// Test probe (SWIFTLY_ZOOM_TOP_LOG=<file>): once per committed frame from the open through the close, what is drawn
        /// across the top strip of the screen (the status area) and whether it is part of the page's view, plus the opacity
        /// of every tile caption on screen (`SwiftlyZoomCaptionMark`). Read by the test, never by the app.
        private static let topLog = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_TOP_LOG"]
        override init(frame: CGRect) { super.init(frame: frame); isUserInteractionEnabled = false }
        required init?(coder: NSCoder) { fatalError() }

        private final class Target: NSObject, UIGestureRecognizerDelegate {
            weak var probe: Probe?
            var link: CADisplayLink?
            @objc func tick() { if let probe { probe.tick() } else { link?.invalidate() } }
            @objc func wake() { probe?.wake() }
            @objc func pan(_ g: UIGestureRecognizer) { if g.state == .began || g.state == .changed { probe?.wake() } }
            @objc func touch(_ g: UIGestureRecognizer) { if g.state != .possible { probe?.wake() } }
            func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith o: UIGestureRecognizer) -> Bool { true }
        }
        private let target = Target()

        /// The display link runs only while something moves: it is paused when the page is idle and woken by the edge
        /// swipe beginning, by the page appearing in a window (a push), by a change of the stack's controllers (Zurück) and
        /// by the destination's `onDisappear`; it pauses itself again after a few frames without a transition.
        func wake() {
            idleFrames = 0
            link?.isPaused = false
        }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            lastWindow = window
            if link == nil {
                target.probe = self
                let l = CADisplayLink(target: target, selector: #selector(Target.tick))
                l.add(to: .main, forMode: .common)
                target.link = l
                link = l
                NotificationCenter.default.addObserver(target, selector: #selector(Target.wake), name: SwiftlyClosingTapGate.wake, object: nil)
                if Self.treeLog != nil || Self.topLog != nil, commitObserver == nil {
                    // After Core Animation's commit (its observer runs at order 2_000_000), so the log shows what was committed.
                    let obs = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 2_100_000) { [weak target] _, _ in
                        MainActor.assumeIsolated { target?.probe?.afterCommit() }
                    }
                    CFRunLoopAddObserver(CFRunLoopGetMain(), obs, .commonModes)
                    commitObserver = obs
                }
            }
            wake()
        }

        deinit {
            // UIKit views are deallocated on the main thread.
            MainActor.assumeIsolated {
                shield?.removeFromSuperview()
                blockedSource?.isUserInteractionEnabled = true
                if let t = touchRecognizer { t.view?.removeGestureRecognizer(t) }
                NotificationCenter.default.removeObserver(target)
                link?.invalidate()
                if let commitObserver { CFRunLoopRemoveObserver(CFRunLoopGetMain(), commitObserver, .commonModes) }
            }
        }
        private var commitObserver: CFRunLoopObserver?

        /// Hooks the wake-ups on the navigation controller once: its edge-swipe recognizer and its controller stack.
        private func observe(_ nav: UINavigationController) {
            if let pan = nav.interactivePopGestureRecognizer, observedPan !== pan {
                pan.addTarget(target, action: #selector(Target.pan(_:)))
                observedPan = pan
            }
            if !observing {
                observing = true
                // Any finger down or up wakes the link, so a Zurück tap is seen from its first frame (passive: takes nothing).
                let touch = UILongPressGestureRecognizer(target: target, action: #selector(Target.touch(_:)))
                touch.minimumPressDuration = 0
                touch.cancelsTouchesInView = false
                touch.delaysTouchesBegan = false
                touch.delaysTouchesEnded = false
                touch.delegate = target
                nav.view.addGestureRecognizer(touch)
                touchRecognizer = touch
                stackObservation = nav.observe(\.viewControllers, options: [.new]) { [weak self] _, _ in
                    DispatchQueue.main.async { self?.wake() }
                }
            }
        }
        private var stackObservation: NSKeyValueObservation?
        private var touchRecognizer: UIGestureRecognizer?

        /// **A page that opens takes no touches on the page under it.** A zoom push stays interruptible, so a second tap on
        /// Start during the opening would push a second page. From the first frame of the push the source page's view stops
        /// taking touches; the transition's completion (also when cancelled) gives them back. No timer.
        private var blockedSource: UIView?
        /// Every way out of an opening gives the page beneath its touches back: the normal end (below), a page closed while it
        /// was still zooming open (its probe stops at once, see `tick`), and the probe going away. "Ich öffne eine
        /// Serie, drücke auf das X ... ich kann noch auf Sachen klicken ... aber ich kann nicht mehr scrollen."
        private var endLogged = false
        /// Device log after every close (Console / devicectl, "swiftly zoom after close"): what could still swallow touches
        /// or scrolls once the page is gone. Everything should be 0; anything else names the leftover.
        private static func logAfterClose(_ window: UIWindow?) {
            guard let window else { return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                var off = 0, noScroll = 0, shields = 0
                var stack: [UIView] = [window]
                while let v = stack.popLast() {
                    if v is ClosingShield { shields += 1 }
                    if !v.isUserInteractionEnabled, !v.isHidden, v.alpha > 0.01, v.bounds.width > 200, v.bounds.height > 200 { off += 1; continue }
                    if let sv = v as? UIScrollView, !sv.isScrollEnabled, !sv.isHidden, sv.bounds.height > 200 { noScroll += 1 }
                    stack.append(contentsOf: v.subviews)
                }
                let morph = morphOnScreen(window)
                NSLog("swiftly zoom after close: shield=%d morph=%d bigViewsWithoutTouch=%d scrollViewsOff=%d", shields, morph ? 1 : 0, off, noScroll)
                SwiftlyTouchTrace.closeStep("0,5 s danach: Schild=\(shields) Morph=\(morph ? 1 : 0) großOhneTouch=\(off) scrollAus=\(noScroll)")
            }
        }
        /// **A page takes no touch while it zooms open.** On a device: an edge swipe to close a page
        /// that was still zooming open started no close (UIKit closes nothing during an open) and ended as a touch-up on the
        /// page: "Aktion Abspielen". From the first frame of the push until UIKit's transition coordinator ends it (also
        /// cancelled) the page's own content takes nothing; no timer. A close starting meanwhile keeps it off (`tick`).
        private func lockOpening(_ tc: UIViewControllerTransitionCoordinator) {
            guard !Self.fixesOff else { return }
            onTouchable?(false)
            SwiftlyTouchTrace.pageState = "öffnet"
            SwiftlyTouchTrace.note("Seite öffnet, nimmt keine Tipps")
            let queued = tc.animate(alongsideTransition: nil) { [weak self] ctx in self?.unlockOpening(cancelled: ctx.isCancelled) }
            if !queued { unlockOpening(cancelled: false) }
        }
        private func unlockOpening(cancelled: Bool) {
            onTouchable?(true)
            if SwiftlyTouchTrace.pageState == "öffnet" { SwiftlyTouchTrace.pageState = "offen" }
            SwiftlyTouchTrace.note("Seite offen, nimmt Tipps" + (cancelled ? " (Öffnen abgebrochen)" : ""))
        }

        private func releaseSource() {
            blockedSource?.isUserInteractionEnabled = true
            blockedSource = nil
        }
        private func blockSource(nav: UINavigationController, page: UIViewController) {
            if let view = blockedSource {
                // UIKit enables the views of both pages again when its coordinator completes, while the zoom's flight is
                // still running (measured 08.12.: the page beneath took the touch in 65 of 104 frames after the swipe
                // let go): the block is re-set every frame and ends only when the morph has left the window.
                if view.isUserInteractionEnabled { view.isUserInteractionEnabled = false }
                if nav.transitionCoordinator == nil, !Self.morphOnScreen(nav.view.window) { view.isUserInteractionEnabled = true; blockedSource = nil }
                return
            }
            // Only a push: the page is the new top and the page it covers stays in the stack (a pop back to this page
            // is not an opening, and blocking the leaving page would give it touches back at the end).
            guard let tc = nav.transitionCoordinator,
                  tc.viewController(forKey: .to) === page, nav.topViewController === page,
                  let from = tc.viewController(forKey: .from), from !== page,
                  nav.viewControllers.contains(from), let view = from.viewIfLoaded else { return }
            view.isUserInteractionEnabled = false
            blockedSource = view
            lockOpening(tc)
        }

        /// UIKit's zoom draws its flight in a container it adds to the window; gone once the flight is over.
        private static func morphOnScreen(_ window: UIWindow?) -> Bool {
            window?.subviews.contains { NSStringFromClass(type(of: $0)).contains("MorphAnimationContainerView") } ?? false
        }

        /// **The page under a closing page takes touches at once.** Apple's zoom is interruptible: while the cover flies
        /// back, a tap on the tile beneath opens it again and re-targets the flight. "schließe ihn mit einem
        /// Swipe und drücke direkt wieder drauf und dann geht er nicht direkt auf" - a block of the page beneath for the
        /// whole close (65 frames measured, Notizen/proof/dt/m2) swallowed that tap. Only the closing page itself takes
        /// no touches (above), so nothing of its vanishing content can be hit.
        /// The controller the navigation controller moves: the topmost ancestor controller that is its direct child.
        private func page() -> (UINavigationController, UIViewController)? {
            var r: UIResponder? = self
            var c: UIViewController?
            while let n = r?.next { if let vc = n as? UIViewController { c = vc; break }; r = n }
            while let p = c?.parent {
                if let nav = p as? UINavigationController, let c { return (nav, c) }
                c = p
            }
            return nil
        }

        private func tick() {
            // While the page closes UIKit may re-parent its view, so the lookup can fail mid-transition: keep the last one found.
            if let found = page() { lastNav = found.0; lastPage = found.1 }
            guard let nav = lastNav, let page = lastPage else { return }
            observe(nav)
            if window != nil { lastWindow = window }
            let moving = nav.transitionCoordinator != nil
            // A popped page is closing for good: the zoom's coordinator completes while the morph still flies the page back,
            // and its view stays in the window for that flight. Giving touches back at the coordinator's end let a tap on the
            // old Merken / Abspielen spot reach the vanishing page.
            let gone = !nav.viewControllers.contains(page)
            let popped = !Self.oldGate && gone
            // A frame is closing once the page left the stack, or while a transition runs and this page is leaving it.
            // "Not on top" alone is no close: a page pushed over this one (a similar title) also leaves it below.
            let closing = popped || (moving && nav.transitionCoordinator?.viewController(forKey: .from) === page)
            // A popped page whose view left the window has nothing left to guard.
            if gone && page.view.window == nil && !moving {
                if tracedClose { tracedClose = false; SwiftlyTouchTrace.pageLeftWindow() }
                removeShield(); releaseSource(); link?.isPaused = true
                if !endLogged { endLogged = true; Self.logAfterClose(lastWindow) }
                return
            }
            // Idle (no transition, nothing hidden or blocked to give back): pause after a few frames.
            if !moving && !contentHidden && blockedSource == nil && shield == nil && page.view.isUserInteractionEnabled {
                idleFrames += 1
                if idleFrames > 8 && Self.topLog == nil { link?.isPaused = true; return }
            } else { idleFrames = 0 }
            // Test lever: the same code without the fixes below (log stays on), to show the proofs fail without them.
            traceClose(closing: closing || gone, moving: moving, nav: nav, page: page)
            if closing || gone, let below = nav.transitionCoordinator?.viewController(forKey: .to) ?? nav.topViewController, below !== page {
                SwiftlyScrollThrough.install(on: below.view)
            }
            if Self.fixesOff { recordHit(page: page, closing: closing); return }
            blockSource(nav: nav, page: page)
            if page.view.isUserInteractionEnabled == closing { page.view.isUserInteractionEnabled = !closing }
            restrictDismiss(page)
            // The page stays opaque under the finger: only once the pop is committed (released swipe, Zurück, or popped)
            // does the cover fly alone. Hiding during the interactive drag left a see-through page with only its shadow.
            // A released swipe that springs back is not interactive either, but cancelled: the page stays.
            // UIKit drops the page from the stack as soon as an interactive pop begins, so "popped" alone is true under the finger.
            let tc = nav.transitionCoordinator
            let flying = closing && (Self.oldGate || (tc == nil && popped)
                || (tc?.isInteractive == false && tc?.isCancelled != true))
            hidePageContent(page.view, closing: flying)
            updateShield(active: closing || gone, flying: flying || (gone && tc == nil))
            recordHit(page: page, closing: closing || gone)
            noteFlight(nav: nav, closing: closing || gone)
        }

        /// The close's steps for `SwiftlyTouchTrace` (test builds only): start, the coordinator's end, the shield.
        private var tracedClose = false
        private var tracedMoving = false
        private func traceClose(closing: Bool, moving: Bool, nav: UINavigationController, page: UIViewController) {
            guard SwiftlyTouchTrace.sink != nil else { return }
            if closing && !tracedClose {
                tracedClose = true; tracedMoving = moving
                SwiftlyTouchTrace.closeStarted(page.view, how: nav.transitionCoordinator?.isInteractive == true ? "Wischen" : (moving ? "Zurück" : "ohne Übergang"))
            } else if !closing && tracedClose {
                tracedClose = false
                SwiftlyTouchTrace.pageState = "offen"
                SwiftlyTouchTrace.closeStep("abgebrochen, Seite bleibt")
            } else if tracedClose && tracedMoving && !moving {
                tracedMoving = false
                SwiftlyTouchTrace.pageState = "fliegt"
                SwiftlyTouchTrace.closeStep("Übergang fertig, Seite im Fenster=\(page.view.window != nil ? 1 : 0) touch=\(page.view.isUserInteractionEnabled ? 1 : 0) morph=\(Self.morphOnScreen(window ?? lastWindow) ? 1 : 0)")
            }
        }

        // MARK: Flight probe (SWIFTLY_ZOOM_TREE_LOG)

        private var flightPhase: String?
        private var flightStart: CFTimeInterval = 0
        private var flightFrames = 0

        private func noteFlight(nav: UINavigationController, closing: Bool) {
            guard Self.treeLog != nil || Self.topLog != nil else { return }
            let tc = nav.transitionCoordinator
            let phase: String? = !closing ? nil : (tc?.isInteractive == true ? "drag" : (tc?.isCancelled == true ? "cancel" : (tc == nil ? "after" : "fly")))
            if phase != nil, flightPhase == nil { flightStart = CACurrentMediaTime(); flightFrames = 0 }
            flightPhase = phase
        }

        private static func portalSource(_ layer: CALayer) -> CALayer? {
            guard NSStringFromClass(type(of: layer)).contains("Portal"), layer.responds(to: Selector(("sourceLayer"))) else { return nil }
            return layer.value(forKey: "sourceLayer") as? CALayer
        }
        private static func isAncestor(_ a: CALayer, of l: CALayer) -> Bool {
            var x: CALayer? = l
            while let y = x { if y === a { return true }; x = y.superlayer }
            return false
        }

        /// One line per committed frame of the close; the view tree on frames 1, 2, 6, 16 and 30 of each flight.
        private func afterCommit() {
            if Self.topLog != nil { logTop() }
            guard let phase = flightPhase, let path = Self.treeLog, let page = lastPage, let window = window ?? lastWindow,
                  let pageView = page.viewIfLoaded else { return }
            flightFrames += 1
            let pageLayer = pageView.layer
            func pres(_ l: CALayer) -> CALayer { l.presentation() ?? l }
            let winP = pres(window.layer)
            // Presentation bounds: the morph view's bounds are animated by Core Animation, so the model bounds are the final
            // tile rect from the first frame (measured 07.12.: minScale 0.29 at n=1 while the page still filled the screen).
            func rect(_ l: CALayer) -> CGRect { let p = pres(l); return p.convert(p.bounds, to: winP) }
            func f(_ v: CGFloat) -> String { String(format: "%.2f", v) }
            func r(_ q: CGRect) -> String { String(format: "%.0f,%.0f,%.0f,%.0f", q.minX, q.minY, q.width, q.height) }
            func eff(_ v: UIView) -> CGFloat {
                var a: CGFloat = 1; var x: UIView? = v
                while let u = x { if u.isHidden { return 0 }; a *= CGFloat(pres(u.layer).opacity); x = u.superview }
                return a
            }
            var kid: Float = 0, lay: Float = 0
            for v in pageView.subviews where !isDescendant(of: v) && !v.isHidden { kid = max(kid, pres(v.layer).opacity) }
            for l in pageLayer.sublayers ?? [] where !Self.isAncestor(l, of: layer) && !l.isHidden { lay = max(lay, pres(l).opacity) }
            let pageRect = rect(pageLayer)
            var minScale = pageRect.width / max(window.bounds.width, 1)
            let bg = pageView.backgroundColor.map { $0.cgColor.alpha } ?? 0
            var chain: [String] = []
            var a: UIView? = pageView.superview
            while let u = a, u !== window {
                chain.append("\(type(of: u))@\(r(rect(u.layer)))a\(f(CGFloat(pres(u.layer).opacity)))\(u.clipsToBounds ? "c" : "")\(u.isHidden ? "h" : "")")
                a = u.superview
            }
            var portals: [String] = []
            // UIKit's morph draws the page through layers inside its MagicMorphView (the page view itself stays in the stack's
            // hierarchy at full size, measured 07.12.): the morph view's width is the page's scale on screen.
            var morph = "-"
            var stack: [UIView] = [window]
            while let v = stack.popLast() {
                stack.append(contentsOf: v.subviews)
                if NSStringFromClass(type(of: v)).hasSuffix("MagicMorphView") {
                    let mr = rect(v.layer)
                    if mr.width > 0 { minScale = min(minScale, mr.width / max(window.bounds.width, 1)); morph = r(mr) }
                    // The morph's own layers: a portal of the page and a portal of the tile, crossfaded (their opacities).
                    func ml(_ l: CALayer, _ d: Int) -> String {
                        let p = pres(l)
                        var s = "\(type(of: l))@\(r(p.bounds))o\(f(CGFloat(p.opacity)))" + (p.isHidden ? "H" : "") + (l.contents != nil ? "C" : "") + (l.mask != nil ? "M" : "")
                        if let ps = Self.portalSource(l) { s += "{P:" + (ps === pageLayer ? "page" : Self.isAncestor(ps, of: pageLayer) ? "anc" : Self.isAncestor(pageLayer, of: ps) ? "inner" : "other") + ":\(type(of: ps))" + ((ps.delegate as? UIView).map { "/\(type(of: $0))" } ?? "") + "@\(r(ps.bounds))}" }
                        if d < 5, let subs = l.sublayers, !subs.isEmpty { s += "(" + subs.prefix(8).map { ml($0, d + 1) }.joined(separator: ",") + ")" }
                        return s
                    }
                    morph += " layers=" + ml(v.layer, 0)
                }
                guard let src = Self.portalSource(v.layer) else { continue }
                let rel = src === pageLayer ? "page" : (Self.isAncestor(src, of: pageLayer) ? "ancestor" : (Self.isAncestor(pageLayer, of: src) ? "inner" : "other"))
                let pr = rect(v.layer)
                portals.append("\(type(of: v))@\(r(pr))a\(f(eff(v)))src=\(rel):\(type(of: src))@\(r(src.bounds))")
                if rel == "page" || rel == "ancestor", src.bounds.width > 0 { minScale = min(minScale, pr.width / src.bounds.width) }
            }
            var line = String(format: "t=%.1f n=%d phase=%@ page=%@ rect=%@ scale=%@ minScale=%@ eff=%@ bg=%@ kid=%@ lay=%@ hidden=%@ morph=%@ chain=[%@] portals=[%@]",
                              (CACurrentMediaTime() - flightStart) * 1000, flightFrames, phase, NSStringFromClass(type(of: pageView)), r(pageRect),
                              f(pageRect.width / max(window.bounds.width, 1)), f(minScale), f(eff(pageView)), f(bg), f(CGFloat(kid)), f(CGFloat(lay)),
                              contentHidden ? "true" : "false", morph, chain.joined(separator: " "), portals.joined(separator: " "))
            if [1, 2, 6, 16, 30].contains(flightFrames) {
                line += "\n#tree n=\(flightFrames)\n"
                let keys = ["Morph", "Portal", "Zoom", "Platter", "Transition", "Snapshot", "Replicant", "Wrapper", "Navigation"]
                func dump(_ v: UIView, _ depth: Int, _ inside: Bool) {
                    let name = NSStringFromClass(type(of: v))
                    let isPage = v === pageView
                    let holdsPage = pageView.isDescendant(of: v)
                    // Under the page only two levels: its content is SwiftUI's, hundreds of views.
                    var below = 0
                    if !isPage, v.isDescendant(of: pageView) { var x: UIView? = v; while let y = x, y !== pageView { below += 1; x = y.superview } }
                    let tagged = keys.contains { name.contains($0) }
                    let src = Self.portalSource(v.layer).map { " src=\(NSStringFromClass(type(of: $0)))@\(r($0.bounds))" } ?? ""
                    line += String(repeating: "  ", count: depth) + "\(name)@\(r(rect(v.layer))) a\(f(CGFloat(pres(v.layer).opacity)))"
                        + (v.isHidden ? " hidden" : "") + (v.clipsToBounds ? " clip" : "") + (isPage ? " <-PAGE" : "") + src
                    let descend = (holdsPage || tagged || inside || isPage || (below > 0 && below < 2)) && !(below >= 2)
                    if descend, depth < 40 { line += "\n"; for s in v.subviews { dump(s, depth + 1, inside || tagged) } }
                    else { line += " (+\(v.subviews.count))\n" }
                }
                dump(window, 0, false)
            }
            let data = Data((line + "\n").utf8)
            if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() } else { try? data.write(to: URL(fileURLWithPath: path)) }
        }

        // MARK: Top strip probe (SWIFTLY_ZOOM_TOP_LOG)

        private var topFrames = 0
        private var topStart: CFTimeInterval = 0

        /// One line per committed frame: the phase (open, idle, drag, cancel, fly, after), the page's rect, every layer drawn
        /// across the top strip (class, rect, effective opacity, ground alpha, in the page's view or not) and the caption marks.
        private func logTop() {
            guard let path = Self.topLog, let page = lastPage, let window = window ?? lastWindow, let pageView = page.viewIfLoaded else { return }
            if topFrames == 0 { topStart = CACurrentMediaTime() }
            topFrames += 1
            let nav = lastNav
            let tc = nav?.transitionCoordinator
            let opening = tc?.viewController(forKey: .to) === page || (tc == nil && blockedSource != nil)
            // Read live, not from the last tick: a cancelled swipe's coordinator ends between two ticks, and the stack hides the
            // page beneath again in that very frame (measured 08.12.: 2 frames labelled "cancel" with the page full-size and
            // no transition). With the page in the stack and no coordinator the frame is at rest.
            let settled = tc == nil && (nav?.viewControllers.contains(page) ?? false)
            let phase = settled ? (opening ? "open" : "idle") : (flightPhase ?? (opening ? "open" : "idle"))
            func pres(_ l: CALayer) -> CALayer { l.presentation() ?? l }
            let winP = pres(window.layer)
            func rect(_ l: CALayer) -> CGRect { let p = pres(l); return p.convert(p.bounds, to: winP) }
            func r(_ q: CGRect) -> String { String(format: "%.0f,%.0f,%.0f,%.0f", q.minX, q.minY, q.width, q.height) }
            func f(_ v: CGFloat) -> String { String(format: "%.2f", v) }
            let width = window.bounds.width
            let strip = CGRect(x: 0, y: 0, width: width, height: 70)
            let pageLayer = pageView.layer
            let keys = ["Backdrop", "VisualEffect", "EdgeEffect", "Glass", "Material", "Blur", "Gradient", "Scrim", "Shade", "Veil", "StatusBar"]
            var top: [String] = []
            func walk(_ l: CALayer, _ eff: Float, _ depth: Int) {
                guard !l.isHidden, depth < 80 else { return }
                let p = pres(l)
                let e = eff * p.opacity
                guard e > 0.01 else { return }
                let fr = rect(l)
                let name = NSStringFromClass(type(of: l)) + ((l.delegate as? UIView).map { "/" + NSStringFromClass(type(of: $0)) } ?? "")
                let bg = p.backgroundColor?.alpha ?? 0
                let drawn = bg > 0.01 || l.contents != nil || l is CAGradientLayer || keys.contains { name.contains($0) }
                if drawn, fr.intersects(strip), fr.height <= 260, fr.width >= width * 0.6 {
                    let inPage = Self.isAncestor(pageLayer, of: l) ? "page" : "out"
                    // F<n>: the layer's filters (a backdrop blurs through them; without any it draws nothing).
                    let filters = ((l.filters ?? []) + (l.backgroundFilters ?? [])).map { fl -> String in
                        let t = (fl as AnyObject).value(forKey: "type") as? String ?? "?"
                        // A gaussian blur's radius: 0 blurs nothing.
                        return t == "gaussianBlur" ? t + ":" + f(CGFloat((fl as AnyObject).value(forKey: "inputRadius") as? Double ?? -1)) : t
                    }
                    // The three layers above it (class and opacity), so the log tells what holds a backdrop.
                    var up: [String] = []; var y = l.superlayer
                    while let z = y, up.count < 3 { up.append("\(type(of: z))\((z.delegate as? UIView).map { "/\(type(of: $0))" } ?? "")\(f(CGFloat(pres(z).opacity)))\(z.isHidden ? "H" : "")"); y = z.superlayer }
                    top.append("\(name)@\(r(fr))o\(f(CGFloat(e)))bg\(f(bg))F\(filters.count)\(filters.isEmpty ? "" : "(" + filters.joined(separator: "+") + ")")\(l.contents != nil ? "C" : "")\(l.mask != nil ? "M" : "")^\(up.joined(separator: ">")):\(inPage)")
                }
                for s in l.sublayers ?? [] { walk(s, e, depth + 1) }
            }
            walk(window.layer, 1, 0)
            var caps: [String] = []
            var stack: [UIView] = [window]
            while let v = stack.popLast() {
                stack.append(contentsOf: v.subviews)
                guard let mark = v as? SwiftlyZoomCaptionMarkView else { continue }
                var a: CGFloat = 1; var x: UIView? = mark; var chain: [String] = []
                while let u = x {
                    let o = u.isHidden ? 0 : CGFloat(pres(u.layer).opacity)
                    if o < 0.99 { chain.append("\(type(of: u))\(u.isHidden ? "H" : f(o))") }
                    if u.isHidden { a = 0; break }; a *= o; x = u.superview
                }
                // A faded mark names the views that fade it (class and opacity), so the test's log tells who hid the caption.
                caps.append("\(mark.title.replacingOccurrences(of: " ", with: "_"))@\(r(rect(mark.layer)))a\(f(a))" + (chain.isEmpty ? "" : "<" + chain.joined(separator: ",") + ">")
                            + (mark.isDescendant(of: pageView) ? ":page" : ":out"))
            }
            let line = String(format: "t=%.1f n=%d phase=%@ page=%@ moving=%@ top=[%@] caps=[%@]",
                              (CACurrentMediaTime() - topStart) * 1000, topFrames, phase, r(rect(pageLayer)), tc == nil ? "no" : "yes",
                              top.joined(separator: " "), caps.joined(separator: " "))
            let data = Data((line + "\n").utf8)
            if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() } else { try? data.write(to: URL(fileURLWithPath: path)) }
        }

        private var contentHidden = false
        private var savedBackground: UIColor?

        /// **Only the cover flies back.** UIKit's zoom shows the closing page through a portal inside its morph view, shrunk with
        /// the cover, so the title, the cast row and the buttons were seen shrinking under it. A portal draws a layer without the
        /// layer's own opacity, so the page view's alpha does nothing (A/B: fading the page view left the ghost); the page view's
        /// children are what it draws, so from the first frame of the pop they are hidden and a cancelled swipe shows them again.
        private func hidePageContent(_ view: UIView, closing: Bool) {
            if Self.keepContent { return }
            if closing {
                contentHidden = true
                for v in view.subviews where v.alpha != 0 && !isDescendant(of: v) { v.alpha = 0 }
                for l in view.layer.sublayers ?? [] where l.opacity != 0 { l.opacity = 0 }
                // The page's ground goes too: UIKit's morph crossfades its copy of the page (opacity 1 -> 0) with its copy of
                // the tile (0 -> 1, measured 08.12.: 0.11 at frame 4, 0.80 at frame 16), so an opaque ground was a dark card
                // shrinking under the cover. With it cleared the cover alone fades in over the first frames of the shrink.
                if savedBackground == nil { savedBackground = view.backgroundColor ?? .clear }
                if view.backgroundColor != .clear { view.backgroundColor = .clear }
            } else if contentHidden {
                contentHidden = false
                for v in view.subviews { v.alpha = 1 }
                for l in view.layer.sublayers ?? [] { l.opacity = 1 }
                if let saved = savedBackground { view.backgroundColor = saved; savedBackground = nil }
            }
        }

        /// The flying card on screen: the morph view's drawn rect in window points; nil while no morph is in the window.
        static func cardRect(in window: UIWindow) -> CGRect? { cardRects(in: window)?.drawn }

        /// The card as drawn now, and its model rect: the tile it is flying into (the model bounds are the final rect from the first frame).
        static func cardRects(in window: UIWindow) -> (drawn: CGRect, model: CGRect)? {
            guard let container = window.subviews.first(where: { NSStringFromClass(type(of: $0)).contains("MorphAnimationContainerView") }) else { return nil }
            var stack: [UIView] = [container]
            let winP = window.layer.presentation() ?? window.layer
            while let v = stack.popLast() {
                stack.append(contentsOf: v.subviews)
                if NSStringFromClass(type(of: v)).hasSuffix("MagicMorphView") {
                    let p = v.layer.presentation() ?? v.layer
                    let r = p.convert(p.bounds, to: winP)
                    if r.width > 0 { return (r, v.layer.convert(v.layer.bounds, to: window.layer).insetBy(dx: -10, dy: -10)) }
                }
            }
            return nil
        }

        private var shield: ClosingShield?
        /// When this close's shield appeared, and when its card started to fly on its own (finger off / Zurück).
        private var shieldBorn: CFTimeInterval?
        private var shieldFlying: CFTimeInterval?
        /// This close's shield is used up: it never comes back until the close ends (cancelled swipe) or a new one starts.
        private var shieldSpent = false
        /// Hard limits, so nothing can stay over the app after a close (p13: a window-wide shield stayed and ate every scroll):
        /// the flight itself takes about half a second, the drag under the finger a few.
        private static let shieldMaxFlight: CFTimeInterval = 0.9
        private static let shieldMaxLife: CFTimeInterval = 4
        /// Test lever (SWIFTLY_ZOOM_NO_SHIELD): the close without the shield, for A/B proofs.
        private static let noShield = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_NO_SHIELD"] != nil
        /// Keeps the shield exactly over the flying card while a closed page flies back; gone once the morph is gone, and
        /// in any case 0.9 s after the card started flying alone (4 s after the close began).
        private func updateShield(active: Bool, flying: Bool) {
            guard active else { shieldSpent = false; shieldBorn = nil; shieldFlying = nil; removeShield(); return }
            guard !Self.fixesOff, !Self.noShield, !shieldSpent, let window = window ?? lastWindow, let rects = Self.cardRects(in: window) else { removeShield(); return }
            let now = CACurrentMediaTime()
            if shieldBorn == nil { shieldBorn = now }
            if flying, shieldFlying == nil { shieldFlying = now }
            if now - (shieldBorn ?? now) > Self.shieldMaxLife || now - (shieldFlying ?? now) > Self.shieldMaxFlight {
                shieldSpent = true; SwiftlyTouchTrace.closeStep("Schild Zeitgrenze"); removeShield(); return
            }
            if shield == nil { SwiftlyTouchTrace.closeStep("Schild an") }
            let view = shield ?? ClosingShield(frame: rects.drawn)
            shield = view
            if view.superview !== window { window.addSubview(view) } else if window.subviews.last !== view { window.bringSubviewToFront(view) }
            view.frame = rects.drawn
            view.tile = rects.model
        }
        private func removeShield() {
            if shield != nil { SwiftlyTouchTrace.closeStep("Schild weg") }
            shield?.removeFromSuperview(); shield = nil
        }

        private var gridFrame = 0
        private func recordGrid(page: UIViewController, closing: Bool) {
            guard let path = Self.gridLog, closing, let window = window ?? lastWindow else { gridFrame = 0; return }
            gridFrame += 1
            let tc = lastNav?.transitionCoordinator
            let phase = tc == nil ? "after" : (tc?.isInteractive == true ? "drag" : "fly")
            let rects = Self.cardRects(in: window)
            let card = rects?.drawn ?? .zero
            let tileRect = rects?.model ?? .zero
            let below = lastNav.flatMap { $0.transitionCoordinator?.viewController(forKey: .to) ?? $0.topViewController }
            var onTile = 0, inCard = 0, belowIn = 0, pageIn = 0, shieldIn = 0, otherIn = 0
            var belowOut = 0, outside = 0
            var who: [String: Int] = [:]
            let b = window.bounds
            for ix in 1...6 { for iy in 1...14 {
                let pt = CGPoint(x: b.width * CGFloat(ix) / 7, y: b.height * CGFloat(iy) / 15)
                let hit = window.hitTest(pt, with: nil)
                let isBelow = below?.viewIfLoaded.map { hit?.isDescendant(of: $0) ?? false } ?? false
                let isPage = hit?.isDescendant(of: page.view) ?? false
                let isShield = hit is ClosingShield
                if card.contains(pt) {
                    if tileRect.contains(pt) { onTile += 1; continue }
                    inCard += 1
                    if isShield { shieldIn += 1 } else if isPage { pageIn += 1 } else if isBelow { belowIn += 1; who[hit.map { String(describing: type(of: $0)) } ?? "nil", default: 0] += 1 } else { otherIn += 1 }
                } else {
                    outside += 1
                    if isBelow { belowOut += 1 }
                }
            } }
            let top = who.sorted { $0.value > $1.value }.prefix(2).map { "\($0.key)x\($0.value)" }.joined(separator: ",")
            let line = "f\(gridFrame) \(phase) card=\(Int(card.minX)),\(Int(card.minY)),\(Int(card.width)),\(Int(card.height)) tile=\(tileRect.minX),\(tileRect.minY),\(tileRect.width),\(tileRect.height) onTile=\(onTile) inCard=\(inCard) below=\(belowIn) page=\(pageIn) shield=\(shieldIn) other=\(otherIn) outsideBelow=\(belowOut)/\(outside) who=\(top)\n"
            let data = Data(line.utf8)
            if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() } else { try? data.write(to: URL(fileURLWithPath: path)) }
        }

        /// Test log (only with SWIFTLY_ZOOM_HIT_LOG=<file>): while the page is closing, which view would a touch reach - at the
        /// middle of the screen ("mid") and at the old Abspielen / Merken spot (SWIFTLY_ZOOM_HIT_POINT="x,y" as screen fractions,
        /// "btn") - the vanishing page (true) or what is below it. Lets a test prove "no taps on a closing page" without racing the animation.
        private func recordHit(page: UIViewController, closing: Bool) {
            recordGrid(page: page, closing: closing)
            guard let path = Self.hitLog, let window = window ?? lastWindow else { return }
            let opening = !closing && (blockedSource != nil || lastNav?.transitionCoordinator?.viewController(forKey: .to) === page)
            guard closing || opening else { return }
            func hits(_ p: CGPoint) -> Bool { window.hitTest(p, with: nil)?.isDescendant(of: page.view) ?? false }
            // The page beneath the closing one (what a touch at the spot would reach once the page lets it through).
            let below = lastNav.flatMap { $0.transitionCoordinator?.viewController(forKey: opening ? .from : .to) ?? (opening ? nil : $0.topViewController) }
            func hitsBelow(_ p: CGPoint) -> Bool {
                guard let view = opening ? (blockedSource ?? below?.viewIfLoaded) : below?.viewIfLoaded, below !== page else { return false }
                return window.hitTest(p, with: nil)?.isDescendant(of: view) ?? false
            }
            // "after": the coordinator is done but the page is still in the window (the zoom's flight back).
            let tc = lastNav?.transitionCoordinator
            let phase = opening ? "open " : tc == nil ? "after " : (tc?.isInteractive == true ? "drag " : "")
            var line = phase + "page=\(hits(CGPoint(x: window.bounds.midX, y: window.bounds.midY)))"
            if let raw = Self.hitPoint {
                let f = raw.split(separator: ",").compactMap { Double($0) }
                if f.count == 2 {
                    let p = CGPoint(x: window.bounds.width * f[0], y: window.bounds.height * f[1])
                    // "btnBelow": the same spot reaches the page beneath (the tile a closing film flies back into).
                    line += " btn=\(hits(p)) btnBelow=\(hitsBelow(p))"
                }
            }
            line += " hidden=\(contentHidden) below=\(hitsBelow(CGPoint(x: window.bounds.midX, y: window.bounds.midY)))"
            let data = Data((line + "\n").utf8)
            // The open flight goes to its own file (<log>.open): tests read the close log as "closing frames only".
            let out = opening ? path + ".open" : path
            if let h = FileHandle(forWritingAtPath: out) { h.seekToEndOfFile(); h.write(data); try? h.close() } else { try? data.write(to: URL(fileURLWithPath: out)) }
        }

        /// **Only the left-edge swipe closes a page** (and Zurück). UIKit's zoom also closes on a pull-down and on a pinch;
        /// SwiftUI's `.navigationTransition(.zoom)` has no option for it, but the transition object it installs on the page
        /// keeps its UIZoomTransitionOptions, so the hook is set there: a dismissal may begin only from the left edge and
        /// not as a vertical drag. A pull-down at the top of the page then only stretches it.
        private var dismissRestricted = false
        private func restrictDismiss(_ page: UIViewController) {
            guard !dismissRestricted, #available(iOS 18.0, *), let transition = page.preferredTransition else { return }
            // The ivar is private. Read it only when its type encoding is an object ("@") and the value is the options
            // class; otherwise (renamed, or a Swift value in a later iOS) log once and leave UIKit's own dismissal alone.
            guard let ivar = class_getInstanceVariable(type(of: transition), "__options"),
                  let encoding = ivar_getTypeEncoding(ivar), encoding.pointee == UInt8(ascii: "@"),
                  let options = object_getIvar(transition, ivar) as? UIViewController.Transition.ZoomOptions else {
                dismissRestricted = true
                NSLog("swiftly zoom: options missing, pull-down close stays UIKit's")
                return
            }
            dismissRestricted = true
            guard options.interactiveDismissShouldBegin == nil else { return }
            options.interactiveDismissShouldBegin = { context in
                context.location.x < 44 && abs(context.velocity.dx) >= abs(context.velocity.dy)
            }
        }

    }
}
#endif

extension View {
    /// Hang this on the navigation stack's root view: it makes the namespace the tiles and destinations share.
    public func swiftlyZoomScope() -> some View {
        modifier(SwiftlyZoomScope())
    }

    /// Marks a tile as the starting point of a zoom open. `namespace` defaults to the surrounding scope's.
    /// `row` names the row or grid the tile sits in; give it wherever one title can show up twice on a page.
    public func swiftlyZoomSource<ID: Hashable>(id: ID, row: String = "", in namespace: Namespace.ID? = nil) -> some View {
        modifier(SwiftlyZoomSource(id: id, row: row, explicit: namespace))
    }

    /// Marks the picture inside a zoom source as the part that flies; the rest of the source (its caption) stands still.
    public func swiftlyZoomPicture() -> some View {
        #if os(iOS)
        modifier(SwiftlyZoomPicture())
        #else
        self
        #endif
    }

    /// Makes the pushed page open by zooming out of (and back into) the tile with the same `id`.
    /// `row`: a fixed row instead of the scope's pick (a source outside the stack's scope, such as the iPad sidebar).
    public func swiftlyZoomDestination<ID: Hashable>(id: ID, row: String? = nil, in namespace: Namespace.ID? = nil) -> some View {
        modifier(SwiftlyZoomDestination(id: id, row: row, explicit: namespace))
    }
}


extension View {
    /// **The part of a page that fades in when the page opens on the Mac** (everything but its header: the ground, the
    /// scrolling content). Nothing on every other platform, where the system's own transition brings the page.
    @ViewBuilder public func swiftlyMacFadesIn() -> some View {
        #if os(iOS)
        if SwiftlyMacZoom.runs { modifier(SwiftlyMacFadesIn()) } else { self }
        #else
        self
        #endif
    }
}

#if os(iOS)
/// **The Mac opens a page with a soft cross-fade** (after looking at Apple's TV app on the Mac: „die haben
/// es ohne die Animation. Dann machen wir es auch wie die. Bei denen ist einfach nur eine weiche Überblendung. Und instant
/// kommt auch der Zurückknopf und der Teilen-Button und der Content blendet dann irgendwie smooth ein.“). UIKit's zoom
/// transition does not run under Mac Catalyst, and the page growing out of its tile by hand (11.12.) settled with a jump
/// and closed badly. So the push itself is not animated, the old page stays under the new one (`SwiftlyMacPush`), the new
/// page's way back and share button stand at once and its content fades in (`swiftlyMacFadesIn`). The close fades back.
public enum SwiftlyMacZoom {
    public static let runs = ProcessInfo.processInfo.isMacCatalystApp
    /// Proof: `SWIFTLY_ZOOM_MAC_SLOW=<n>` runs the fades n times slower, so window pictures catch them on their way.
    static let slow: Double = {
        #if DEBUG
        if let slow = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_MAC_SLOW"].flatMap(Double.init), slow > 1 { return slow }
        #endif
        return 1
    }()
    /// How long the cross-fade takes, open and close.
    static let seconds = 0.3 * slow
    public static let fade = Animation.easeInOut(duration: seconds)
    /// **An opening page: first the page under it fades to the ground, then the new content comes out of the ground**
    /// (Mac test 2, of Apple's TV app: „blendet sozusagen erst einmal zu schwarz und dann von schwarz wieder
    /// zum normalen … der Zurückknopf, der ist halt instant schon da“). The cross-fade before showed the new page's
    /// content while it was still loading, over the old page: that read as a stutter.
    static let out = 0.16 * slow
    static let fadeIn = Animation.easeOut(duration: seconds).delay(out)
    /// A proof switch of the debug build is set.
    static func proof(_ name: String) -> Bool {
        #if DEBUG
        return ProcessInfo.processInfo.environment[name] != nil
        #else
        return false
        #endif
    }
    /// Proof: `SWIFTLY_ZOOM_MAC_LOG` writes where the page starts and what it grows out of.
    static func log(_ text: @autoclosure () -> String) {
        #if DEBUG
        if ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_MAC_LOG"] != nil { NSLog("SwiftlyMacZoom: %@", text()) }
        #endif
    }
}

/// **The page under an opening page stays where it was.** UIKit's own push slides the new page in and pushes the old one about 60 pt
/// to the left (Emil pass 11.12.: that reads as the "von rechts" was rejected). On the Mac a push is therefore not animated by
/// UIKit; instead the old page is laid behind the new one, whose content fades in on top, and it goes once the new page covers it.
/// Pops fade the same way back.
public enum SwiftlyMacPush {
    @MainActor private static var done = false
    #if DEBUG
    /// Proof (`SWIFTLY_ZOOM_MAC_LOG`): the pages of the last push and how many frames went out since.
    @MainActor fileprivate static var watched: (old: UIView?, cover: UIView?, frames: Int, began: CFTimeInterval)?
    /// Says what each of the first frames after a push holds. The observer runs after Core Animation's own, at the end of
    /// every run-loop turn; it is in place from the start, because one added during a turn misses that turn's frame.
    @MainActor private static func watchFrames() {
        guard SwiftlyMacZoom.proof("SWIFTLY_ZOOM_MAC_LOG") else { return }
        let watch = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, CFIndex.max) { _, _ in
            MainActor.assumeIsolated {
                guard var now = watched else { return }
                now.frames += 1
                watched = now.frames < 4 ? now : nil
                SwiftlyMacZoom.log("frame \(now.frames) after the push (+\(Int((CACurrentMediaTime() - now.began) * 1000)) ms): old page in window \(now.old?.window != nil), cover picture \(now.cover?.window != nil)")
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), watch, .commonModes)
    }
    #endif
    @MainActor public static func install() {
        guard SwiftlyMacZoom.runs, !done else { return }
        done = true
        #if DEBUG
        watchFrames()
        #endif
        let cls = UINavigationController.self
        if let a = class_getInstanceMethod(cls, #selector(UINavigationController.setViewControllers(_:animated:))),
           let b = class_getInstanceMethod(cls, #selector(UINavigationController.swiftlyMacSetViewControllers(_:animated:))) {
            method_exchangeImplementations(a, b)
        }
        if let a = class_getInstanceMethod(cls, #selector(UINavigationController.popViewController(animated:))),
           let b = class_getInstanceMethod(cls, #selector(UINavigationController.swiftlyMacPop(animated:))) {
            method_exchangeImplementations(a, b)
        }
        if let a = class_getInstanceMethod(cls, #selector(UINavigationController.pushViewController(_:animated:))),
           let b = class_getInstanceMethod(cls, #selector(UINavigationController.swiftlyMacPush(_:animated:))) {
            method_exchangeImplementations(a, b)
        }
    }
}

extension UINavigationController {
    /// The page that is in front now. Its view is put back under the new one for a moment: a stand-in picture of it does not
    /// show in the app's own screenshots, and the page itself keeps rendering as it was (no slide, no gap).
    private func swiftlyMacFront() -> UIView? {
        guard isViewLoaded, view.window != nil else { return nil }
        return topViewController?.viewIfLoaded
    }
    /// A picture of the page in front, laid over the stack until the page itself is back under the new one.
    /// UIKit takes the old page out when the stack is laid out, at the end of the run-loop turn, and that frame is drawn before
    /// the hold can put the page back in the next turn: the whole content area was empty for one frame at every open
    /// (Pruefer Mac ed4aa3416, point 6: 4 of 5 recordings).
    private func swiftlyMacCover(_ old: UIView?) -> UIView? {
        guard let old, !SwiftlyMacZoom.proof("SWIFTLY_ZOOM_MAC_NOCOVER"),
              let picture = old.snapshotView(afterScreenUpdates: false) else { return nil }
        picture.frame = old.convert(old.bounds, to: view)
        picture.isUserInteractionEnabled = false
        return picture
    }
    private func swiftlyMacHold(_ old: UIView?, cover: UIView?) {
        guard let old else { return }
        if let cover { view.addSubview(cover) }
        #if DEBUG
        if SwiftlyMacZoom.proof("SWIFTLY_ZOOM_MAC_LOG") { SwiftlyMacPush.watched = (old, cover, 0, CACurrentMediaTime()) }
        #endif
        // The frame between UIKit taking the old page away and the hold putting it back shows this view: the app's ground,
        // not the system's grey (Pruefer Mac 66: one empty grey frame at the open).
        let ground = UIColor(red: 16 / 255, green: 16 / 255, blue: 16 / 255, alpha: 1)
        view.backgroundColor = ground
        // The new page's own hosting view and the wrapper UIKit puts it in are filled with the system's grey too: paint them
        // with the ground now, in this very turn, so not even one frame of the new page shows grey before the old one is put
        // back (Pruefer Mac 66/EMIL 1, one grey frame at the open in 3 of 3 recordings).
        let fresh = topViewController?.viewIfLoaded
        let covers = [fresh, fresh?.superview].compactMap { $0 }
        let colors = covers.map { $0.backgroundColor }
        covers.forEach { $0.backgroundColor = ground }
        // UIKit takes the old page out of its container at the end of this run-loop turn, even for a push without animation:
        // wait for that, then put the view back (still before the next frame is drawn).
        let place = { [weak self] in
            self?.swiftlyMacPlace(old, covers: covers, colors: colors)
            // The page is back in this turn; the picture goes with the next one, so no frame is without either.
            DispatchQueue.main.async { cover?.removeFromSuperview() }
        }
        #if DEBUG
        // Proof: `SWIFTLY_ZOOM_MAC_GAP=<ms>` holds the moment between "old page out" and "old page back" open, so a window
        // picture can show what a frame drawn in it holds (a run started by a proof hook never draws one by itself).
        if let gap = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_MAC_GAP"].flatMap(Double.init), gap > 0 {
            DispatchQueue.main.asyncAfter(deadline: .now() + gap / 1000, execute: place)
            return
        }
        #endif
        DispatchQueue.main.async(execute: place)
    }
    private func swiftlyMacPlace(_ old: UIView, covers: [UIView], colors: [UIColor?]) {
        SwiftlyMacZoom.log("hold: old page put back, was in window \(old.window != nil)")
        guard old.superview !== view, topViewController?.viewIfLoaded !== old else {
            for (cover, color) in zip(covers, colors) { cover.backgroundColor = color }
            return
        }
        old.frame = view.bounds
        old.isUserInteractionEnabled = false
        // UIKit has faded the outgoing page to 0 for the push it was not asked to animate: show it again for the hold.
        old.alpha = 1
        old.layer.opacity = 1
        old.isHidden = false
        // The new page's own hosting view and the wrapper UIKit puts it in are filled with the system background, which hides
        // what lies under them: clear while the old page shows through, as the growing page starts transparent.
        covers.forEach { $0.backgroundColor = .clear }
        view.insertSubview(old, at: 0)
        // The old page fades to the ground first (`SwiftlyMacZoom.out`), then it goes; the new content comes after it.
        UIView.animate(withDuration: SwiftlyMacZoom.out, delay: 0, options: .curveEaseOut) { old.alpha = 0 } completion: { [weak self] _ in
            // Only if nobody has taken the page back meanwhile (a quick pop puts it into the stack's own container).
            if old.superview === self?.view { old.removeFromSuperview() }
            old.alpha = 1
            old.isUserInteractionEnabled = true
        }
        // The new page's own fills come back once its content stands: before that they would show grey under it.
        DispatchQueue.main.asyncAfter(deadline: .now() + SwiftlyMacZoom.out + SwiftlyMacZoom.seconds + 0.1) {
            for (cover, color) in zip(covers, colors) { cover.backgroundColor = color }
        }
    }
    // The two methods below are exchanged with UIKit's: calling the "swiftlyMac…" name runs the original.
    @objc fileprivate func swiftlyMacSetViewControllers(_ vcs: [UIViewController], animated: Bool) {
        if animated, vcs.count < viewControllers.count, let fade = swiftlyMacFader() {
            swiftlyMacSetViewControllers(vcs, animated: false)
            fade()
            return
        }
        guard vcs.count > viewControllers.count, let old = swiftlyMacFront() else {
            swiftlyMacSetViewControllers(vcs, animated: animated); return
        }
        let cover = swiftlyMacCover(old)
        swiftlyMacSetViewControllers(vcs, animated: false)
        swiftlyMacHold(old, cover: cover)
    }
    /// **The close is the open backwards**: the page is taken out without a slide (Pruefer Mac 51/55: it slid off to the
    /// right) and a picture of it fades out over the page it came from.
    @objc fileprivate func swiftlyMacPop(animated: Bool) -> UIViewController? {
        guard animated, viewControllers.count > 1, let fade = swiftlyMacFader() else { return swiftlyMacPop(animated: animated) }
        let popped = swiftlyMacPop(animated: false)
        fade()
        return popped
    }
    /// Takes a picture of the front page now; the returned block lays it over the stack and fades it out.
    private func swiftlyMacFader() -> (() -> Void)? {
        guard view.window != nil, let page = topViewController?.viewIfLoaded,
              let picture = page.snapshotView(afterScreenUpdates: false) else { return nil }
        let frame = page.convert(page.bounds, to: view)
        SwiftlyMacZoom.log("close: page \(frame.integral) fades out")
        return { [weak self] in
            guard let self else { return }
            picture.frame = frame
            picture.isUserInteractionEnabled = false
            self.view.addSubview(picture)
            UIView.animate(withDuration: SwiftlyMacZoom.seconds, delay: 0, options: .curveEaseInOut) {
                picture.alpha = 0
            } completion: { _ in picture.removeFromSuperview() }
        }
    }
    @objc fileprivate func swiftlyMacPush(_ vc: UIViewController, animated: Bool) {
        guard let old = swiftlyMacFront() else { swiftlyMacPush(vc, animated: animated); return }
        let cover = swiftlyMacCover(old)
        swiftlyMacPush(vc, animated: false)
        swiftlyMacHold(old, cover: cover)
    }
}

/// The page's content fades in once the page stands in its window. A page frame that marks its content
/// (`swiftlyMacFadesIn`) keeps its header: the way back and the share button stand from the first frame, as in Apple's TV
/// app. A page that marks nothing fades in whole.
private struct SwiftlyMacZoomIn: ViewModifier {
    @State private var shown = false
    @State private var started = false
    /// The page's frame fades its content itself, so the page as a whole is solid at once.
    @State private var headerStays = false
    /// Where the page stands in the window; empty until it is in one.
    @State private var page: CGRect = .zero

    func body(content: Content) -> some View {
        content
            .environment(\.swiftlyMacContentShown, shown)
            .opacity(shown || headerStays ? 1 : 0)
            .onPreferenceChange(SwiftlyMacHeaderStays.self) { headerStays = $0 }
            .background { SwiftlyWindowFrame { page = $0 } }
            .onChange(of: page) { _, new in
                SwiftlyMacZoom.log("page in window \(new.integral) started \(started)")
                guard new.width > 0, !started else { return }
                started = true
                SwiftlyMacZoom.log("start: fade, header stays \(headerStays)")
                // The page is in the window (invisible) in this frame; the fade starts in the next run-loop turn.
                DispatchQueue.main.async { withAnimation(SwiftlyMacZoom.fadeIn) { shown = true } }
            }
    }
}

private struct SwiftlyMacHeaderStays: PreferenceKey {
    static let defaultValue = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) { value = value || nextValue() }
}

extension EnvironmentValues {
    /// False while a page opened on the Mac has not faded its content in yet.
    @Entry var swiftlyMacContentShown: Bool = true
}

/// The content of a page frame on the Mac: invisible until the open's fade, and it tells the open that the header stays.
struct SwiftlyMacFadesIn: ViewModifier {
    @Environment(\.swiftlyMacContentShown) private var shown
    func body(content: Content) -> some View {
        content
            .opacity(shown ? 1 : 0)
            // Named here: a page in a hosting controller of its own does not get the opener's transaction.
            .animation(SwiftlyMacZoom.fadeIn, value: shown)
            .preference(key: SwiftlyMacHeaderStays.self, value: true)
    }
}

/// Says where a view stands in its window, from the moment it is in one and whenever its own layout changes.
private struct SwiftlyWindowFrame: UIViewRepresentable {
    let report: (CGRect) -> Void
    func makeUIView(context: Context) -> Probe {
        let probe = Probe()
        probe.isUserInteractionEnabled = false
        probe.report = report
        return probe
    }
    func updateUIView(_ probe: Probe, context: Context) { probe.report = report }

    final class Probe: UIView {
        var report: ((CGRect) -> Void)?
        private var told: CGRect = .null
        override func didMoveToWindow() { super.didMoveToWindow(); tell() }
        override func layoutSubviews() { super.layoutSubviews(); tell() }
        private func tell() {
            // Next turn: by then the layout pass that placed the page is through, and no view update is under way.
            DispatchQueue.main.async { [weak self] in
                guard let self, self.window != nil, self.bounds.width > 0 else { return }
                let frame = self.convert(self.bounds, to: nil)
                guard frame != self.told else { return }
                self.told = frame
                self.report?(frame)
            }
        }
    }
}
#endif
