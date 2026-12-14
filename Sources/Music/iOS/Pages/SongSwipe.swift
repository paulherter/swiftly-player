import SwiftUI
import SwiftlyDesign
import UIKit

/// One action behind a swipe: the glyph and word that show when the row is pulled aside.
struct SwipeAct {
    let symbol: String
    let label: LocalizedStringKey
    var color: Color = Theme.accent
    /// A destructive action gets the stronger tap.
    var destructive = false
    /// The row slides out of the screen with the finger's speed when this fires (a removal), and `run` follows once it
    /// has left. Without it the row springs shut after `run`, as the song lists do.
    var leaves = false
    let run: () -> Void
}

enum SwipeSide: Hashable { case leading, trailing }

/// **A song row with swipe actions on both sides**, built without a scroll view of its own, so it is as cheap as a plain
/// row and works in a `LazyVStack`. (The first build made every row a horizontal `ScrollView`; such an area always starts
/// at offset 0 = the pulled-open row and needs an imperative start offset from UIKit, which a lazily built row never
/// got: rows 2+ stood blank.) Here the content is moved by `offset` and nothing has a start position to be put on.
///
/// The drag is a UIKit pan (`RowPan`) that begins only for a mostly horizontal move that does not start at the left
/// screen edge, so the list keeps its vertical scrolling and the page keeps its back swipe. While the finger is down the
/// content follows 1:1; past the action width it stretches with growing resistance. On release the landing point is
/// projected from the velocity and the row springs (seeded with that velocity) to shut or fully open. A pull past
/// `threshold` arms the action (a tick, `Theme.jerk`), releasing fires it and the row springs shut. One row is open at a
/// time and a touch anywhere else closes it (`SwipeOpen`). Reduce Motion swaps the spring for a short ease-out.
///
/// Swipe right shows `leading` (Als Nächstes), swipe left shows `trailing` (Entfernen, in a playlist). A tap on the
/// content is the row's own action (on an open row it only closes it). VoiceOver gets both actions as custom actions.
struct SongSwipeRow<Content: View>: View {
    var leading: SwipeAct?
    var trailing: SwipeAct?
    /// DEBUG proof only: pulls the row open to this side (nil in the app).
    var proofOpen: SwipeSide?
    let onTap: () -> Void
    @ViewBuilder var content: () -> Content

    /// Where the content stands: positive to the right (shows `leading`), negative to the left (shows `trailing`).
    @State private var x: CGFloat = 0
    /// Where the row rests when nobody touches it: 0, `width` or `-width`.
    @State private var rest: CGFloat = 0
    /// `x` before the finger came, as the pull is measured from it.
    @State private var origin: CGFloat = 0
    @State private var armed: SwipeSide?
    @State private var probe = SwipeProbe()
    @State private var id = UUID()
    /// The finger is down on the row and has not moved off into a scroll or a swipe: the row shows its press wash.
    @State private var down = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private let width: CGFloat = 96
    /// From here the pull commits by itself, without hitting the button.
    private let threshold: CGFloat = 168
    /// How far the content may stretch past the action width (the asymptote of the rubber band).
    private let stretch: CGFloat = 120

    private func act(_ side: SwipeSide) -> SwipeAct? { side == .leading ? leading : trailing }

    /// The rubber band: 1:1 up to the action width, then growing resistance. A side without an action gives a short band.
    private func band(_ raw: CGFloat) -> CGFloat {
        let side: SwipeSide = raw >= 0 ? .leading : .trailing
        let limit: CGFloat = act(side) == nil ? 0 : width
        let reach: CGFloat = act(side) == nil ? 36 : stretch
        let pull = abs(raw)
        let shown = pull <= limit ? pull : limit + reach * (1 - 1 / ((pull - limit) / reach + 1))
        return raw >= 0 ? shown : -shown
    }

    private func place(_ value: CGFloat) {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction) { x = value }
    }

    private func settle(to target: CGFloat, velocity: CGFloat = 0) {
        let distance = target - x
        let seed = distance == 0 ? 0 : max(-20, min(20, Double(velocity / distance)))
        let animation: Animation = reduceMotion
            ? .easeOut(duration: 0.2)
            : .interpolatingSpring(Spring(response: 0.34, dampingRatio: 0.92), initialVelocity: seed)
        withAnimation(animation) { x = target }
        rest = target
        if target == 0 {
            SwipeOpen.shared.closed(id)
        } else {
            SwipeOpen.shared.opened(id) { [self] in settle(to: 0) }
        }
    }

    /// A removal: the row carries on out of the screen at the speed it was let go with, then the action runs.
    private func leave(_ side: SwipeSide, _ act: SwipeAct, velocity: CGFloat) {
        let target: CGFloat = side == .trailing ? -600 : 600   // token-lint: allow a row leaves the screen
        let distance = target - x
        let seed = distance == 0 ? 0 : max(-20, min(20, Double(velocity / distance)))
        withAnimation(reduceMotion ? .easeOut(duration: 0.15) : .interpolatingSpring(Spring(response: 0.3, dampingRatio: 1), initialVelocity: seed)) { x = target }
        rest = target
        armed = nil
        SwipeOpen.shared.closed(id)
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(reduceMotion ? 0 : 160))
            act.run()
            // Still here (the action did not remove it): come back.
            settle(to: 0)
        }
    }

    private func fire(_ side: SwipeSide, tick: Bool, velocity: CGFloat = 0) {
        guard let act = act(side) else { return }
        #if DEBUG
        SwipeLog.add("fire \(side) tick=\(tick) x=\(Int(x))")
        #endif
        if tick { Theme.jerk(act.destructive ? .medium : .lightweight) }
        if act.leaves { leave(side, act, velocity: velocity); return }
        act.run()
        armed = nil
        settle(to: 0)
    }

    private func began() {
        #if DEBUG
        SwipeLog.add("began rest=\(Int(rest)) x=\(Int(probe.x))")
        #endif
        SwipeOpen.shared.close(except: id)
        // Grab the row where it is on screen, also in the middle of a spring.
        let live = max(-width, min(width, probe.x))
        place(live)
        origin = live
        armed = nil
    }

    private func changed(_ translation: CGFloat) {
        let raw = origin + translation
        place(band(raw))
        let now: SwipeSide? = raw > threshold && leading != nil ? .leading
            : raw < -threshold && trailing != nil ? .trailing : nil
        if now != armed {
            armed = now
            #if DEBUG
            SwipeLog.add("armed \(String(describing: now)) raw=\(Int(raw))")
            #endif
            if let now { Theme.jerk(act(now)?.destructive == true ? .medium : .lightweight) }
        }
    }

    private func ended(_ translation: CGFloat, velocity: CGFloat) {
        let raw = origin + translation
        if let armed { fire(armed, tick: false, velocity: velocity); return }
        // A hard flick that is past the action width commits as well.
        if velocity > 1400, raw > width * 0.9, leading != nil { fire(.leading, tick: true, velocity: velocity); return }
        if velocity < -1400, raw < -width * 0.9, trailing != nil { fire(.trailing, tick: true, velocity: velocity); return }
        // Otherwise the nearest resting place to where the flick would land, among the sides that exist.
        let landing = x + velocity * 0.3
        var spots: [CGFloat] = [0]
        if leading != nil { spots.append(width) }
        if trailing != nil { spots.append(-width) }
        let target = spots.min { abs($0 - landing) < abs($1 - landing) } ?? 0
        settle(to: target, velocity: velocity)
    }

    private func tap() {
        #if DEBUG
        SwipeLog.add("row tap rest=\(rest)")
        #endif
        if rest != 0 { settle(to: 0) } else if !SwiftlyPressGate.swallowsTap { SwipeOpen.shared.closeAny(); onTap() }
    }

    private func cancelled() {
        armed = nil
        settle(to: rest)
    }

    var body: some View {
        // A row without actions has nothing to swipe: no UIKit pan, a plain button (the list scrolls untouched).
        if leading == nil && trailing == nil && proofOpen == nil {
            Button {
                if !SwiftlyPressGate.swallowsTap { SwipeOpen.shared.closeAny(); onTap() }
            } label: {
                content().frame(maxWidth: .infinity).contentShape(Rectangle())
            }
            .buttonStyle(SwiftlyWashPressStyle(.dim))
        } else {
            swipeBody
        }
    }

    @ViewBuilder private var swipeBody: some View {
        #if DEBUG
        let _ = BlattHook.count?("swipe.row")
        #endif
        SwipeLayer(
            x: x, probe: probe, tag: id.uuidString, leading: leading, trailing: trailing, width: width, armed: armed,
            content: {
                // Not a `Button`: SwiftUI holds a child button's tap behind the row's UIKit pan, so a quick tap never
                // reached it. The pan reads the tap itself (a lift that never moved), the button traits stay for VoiceOver.
                content()
                    .frame(maxWidth: .infinity)
                    .contentShape(Rectangle())
                    .background(Theme.font.opacity(down ? 0.06 : 0))
                    .animation(Theme.pressCurve(down), value: down)
                    .accessibilityElement(children: .combine)
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAction { tap() }
            },
            fire: { fire($0, tick: true) }
        )
        .gesture(RowPan(
            allowsRight: leading != nil || rest != 0, allowsLeft: trailing != nil || rest != 0,
            began: began, changed: changed, ended: ended, cancelled: cancelled,
            pressed: { if down != $0 { down = $0 } }, tapped: tap
        ))
        .background {
            // Only an open row tracks where it is, so the touch-away check knows its place.
            if rest != 0 {
                Color.clear.onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { SwipeOpen.shared.frame = $0 }
            }
        }
        .onDisappear { SwipeOpen.shared.closed(id) }
        #if DEBUG
        .onAppear { applyProof() }
        .onChange(of: proofOpen) { applyProof() }
        #endif
        .modifier(SwipeVoiceOver(leading: leading, trailing: trailing))
    }

    #if DEBUG
    private func applyProof() {
        switch proofOpen {
        case .leading: settle(to: width)
        case .trailing: settle(to: -width)
        case nil: if rest != 0 { settle(to: 0) }
        }
    }
    #endif
}

/// The row's picture at a given content position. An `Animatable` view, so a spring on `x` redraws only this layer
/// each frame; the content closure is built once.
private struct SwipeLayer<Content: View>: View, @preconcurrency Animatable {
    var x: CGFloat
    let probe: SwipeProbe
    /// Names the row in the DEBUG meter.
    let tag: String
    let leading: SwipeAct?
    let trailing: SwipeAct?
    let width: CGFloat
    let armed: SwipeSide?
    @ViewBuilder let content: () -> Content
    let fire: (SwipeSide) -> Void

    var animatableData: CGFloat {
        get { x }
        set { x = newValue }
    }

    var body: some View {
        let _ = { probe.x = x }()
        content()
            // Opaque only while pulled, so the action colour does not show through.
            .background(abs(x) > 0.5 ? Theme.reason : .clear)
            .offset(x: x)
            // Behind the row's own frame (a background takes no room, so the row keeps the content's height).
            .background { actions }
            .clipped()
            #if DEBUG
            .background(BlattValueProbe(name: "swipe.x.\(tag)", v: x))
            #endif
    }

    @ViewBuilder
    private var actions: some View {
        if x > 0.5, let leading {
            leading.color
                .overlay(alignment: .leading) { field(leading, .leading).offset(x: x - width) }
        } else if x < -0.5, let trailing {
            trailing.color
                .overlay(alignment: .trailing) { field(trailing, .trailing).offset(x: x + width) }
        }
    }

    private func field(_ act: SwipeAct, _ side: SwipeSide) -> some View {
        Button { fire(side) } label: {
            VStack(spacing: 4) {   // token-lint: allow glyph to word, as the Player's SwipeRow
                Image(icon: act.symbol, size: 17)
                    .font(Theme.glyphRow)
                Text(act.label).growing(Theme.captionDefaultStep)
            }
            .foregroundStyle(Theme.reason)
            .scaleEffect(armed == side && !Theme.motionReduced ? 1.12 : 1)
            .animation(Theme.motionReduced ? nil : .spring(duration: 0.25, bounce: 0.2), value: armed == side)
            .frame(width: width)
            .frame(maxHeight: .infinity)
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityHidden(true)
    }
}

/// Where the content stands right now, also in the middle of a spring: the layer writes it each frame, a new grab reads it.
private final class SwipeProbe {
    var x: CGFloat = 0
}

private struct SwipeVoiceOver: ViewModifier {
    let leading: SwipeAct?
    let trailing: SwipeAct?

    func body(content: Content) -> some View {
        content
            .accessibilityActions {
                if let leading { Button(action: leading.run) { Text(leading.label) } }
                if let trailing { Button(action: trailing.run) { Text(trailing.label) } }
            }
    }
}

/// **One open row at a time.** The open row registers here; opening another one or touching anywhere outside the open row
/// closes it. The touch-away check is a recognizer on the window that never recognizes, so it takes nothing from the touch.
@MainActor
final class SwipeOpen {
    static let shared = SwipeOpen()

    /// The open row's place in the window (kept up to date by that row only).
    var frame: CGRect = .zero
    private var openID: UUID?
    private var close: (() -> Void)?
    private var watcher: TouchAway?

    func opened(_ id: UUID, close: @escaping () -> Void) {
        if let openID, openID != id { self.close?() }
        openID = id
        self.close = close
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard watcher == nil, let window = windows.first(where: \.isKeyWindow) ?? windows.first else { return }
        let watcher = TouchAway { [weak self] point in
            guard let self, !self.frame.contains(point) else { return }
            #if DEBUG
            SwipeLog.add("touch-away close at \(Int(point.x)),\(Int(point.y)) frame=\(self.frame)")
            #endif
            self.closeAny()
        }
        window.addGestureRecognizer(watcher)
        self.watcher = watcher
    }

    func closed(_ id: UUID) {
        guard openID == id else { return }
        openID = nil
        close = nil
        if let watcher { watcher.view?.removeGestureRecognizer(watcher) }
        watcher = nil
    }

    func close(except id: UUID) {
        if let openID, openID != id { close?() }
    }

    func closeAny() { close?() }
}

private final class TouchAway: UIGestureRecognizer {
    private let touched: (CGPoint) -> Void

    init(_ touched: @escaping (CGPoint) -> Void) {
        self.touched = touched
        super.init(target: nil, action: nil)
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if let touch = touches.first { touched(touch.location(in: nil)) }
        state = .failed
    }
}

/// The row's horizontal drag, a UIKit pan so it can decline: it begins only when the move is more sideways than up or
/// down, and not when it starts at the left screen edge (that is the page's back swipe). Declining leaves the touch to
/// the list's own vertical scrolling and to the navigation controller.
private struct RowPan: UIGestureRecognizerRepresentable {
    let allowsRight: Bool
    let allowsLeft: Bool
    let began: () -> Void
    let changed: (CGFloat) -> Void
    let ended: (CGFloat, CGFloat) -> Void
    let cancelled: () -> Void
    /// The finger went down on the row (`true`) or left it, scrolled away or lifted (`false`).
    let pressed: (Bool) -> Void
    /// A lift that never moved: the row's tap.
    let tapped: () -> Void

    func makeUIGestureRecognizer(context: Context) -> Sideways {
        let pan = Sideways()
        pan.maximumNumberOfTouches = 1
        return pan
    }

    func updateUIGestureRecognizer(_ recognizer: Sideways, context: Context) {
        recognizer.allowsRight = allowsRight
        recognizer.allowsLeft = allowsLeft
        recognizer.pressed = pressed
        recognizer.tapped = tapped
    }

    func handleUIGestureRecognizerAction(_ recognizer: Sideways, context: Context) {
        let view = recognizer.view
        let move = recognizer.translation(in: view).x
        switch recognizer.state {
        case .began: began(); changed(move)
        case .changed: changed(move)
        case .ended: ended(move, recognizer.velocity(in: view).x)
        case .cancelled, .failed: cancelled()
        default: break
        }
    }

    /// A pan that fails by itself as soon as the first move shows it is not for the row (decided before UIKit's own slop,
    /// so the list's scroll recognizer is never held up by it).
    final class Sideways: UIPanGestureRecognizer {
        var allowsRight = true
        var allowsLeft = true
        var pressed: (Bool) -> Void = { _ in }
        var tapped: () -> Void = {}
        private var start: CGPoint = .zero
        /// Still a tap: the finger has not moved beyond the slop and no scroll or swipe took the touch.
        private var tapping = false
        private var washTimer: DispatchWorkItem?
        private var washShown = false

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
            start = touches.first?.location(in: nil) ?? .zero
            tapping = true
            // The wash starts after 80 ms so stopping a fling or starting a scroll never flashes it.
            washTimer?.cancel()
            let work = DispatchWorkItem { [weak self] in
                guard let self, self.tapping else { return }
                self.washShown = true
                self.pressed(true)
            }
            washTimer = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.08, execute: work)
            super.touchesBegan(touches, with: event)
        }

        override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
            if state == .possible, let point = touches.first?.location(in: nil) {
                let dx = point.x - start.x
                let dy = point.y - start.y
                if max(abs(dx), abs(dy)) > 10 {
                    // Mostly vertical: the list scrolls. A right move from the left screen edge: the page goes back.
                    let blocked = abs(dy) * 1.7 >= abs(dx) || (dx > 0 && (!allowsRight || start.x <= 24)) || (dx < 0 && !allowsLeft)
                    endPress()
                    if blocked { state = .failed; return }
                }
            }
            super.touchesMoved(touches, with: event)
        }

        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
            let tap = tapping && state == .possible
            endPress()
            super.touchesEnded(touches, with: event)
            if tap { tapped() }
        }

        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
            endPress()
            super.touchesCancelled(touches, with: event)
        }

        override func reset() {
            endPress()
            super.reset()
        }

        private func endPress() {
            washTimer?.cancel()
            washTimer = nil
            guard tapping else { return }
            tapping = false
            if washShown { washShown = false; pressed(false) }
        }
    }
}

#if DEBUG
/// DEBUG proof only: with `-MusicSwipeLog <path>` every swipe step is appended to that file (the UI test reads it).
enum SwipeLog {
    static func add(_ line: String) {
        print("[music-ui] swipe \(line)"); fflush(stdout)
        guard let path = UserDefaults.standard.string(forKey: "MusicSwipeLog"),
              let data = (line + "\n").data(using: .utf8) else { return }
        if let handle = FileHandle(forWritingAtPath: path) {
            handle.seekToEndOfFile(); handle.write(data); try? handle.close()
        } else {
            try? data.write(to: URL(fileURLWithPath: path))
        }
    }
}
#endif
