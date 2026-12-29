#if os(iOS)
import SwiftUI
import UIKit

// **The big player over the app, out of the mini player and back into it.** One part for both apps: Swiftly's player for
// another device and Swiftly Music's player.
//
//   mini player:   .swiftlyPlayerCoverSource(id: "mini", in: namespace)
//   page or root:  .swiftlyPlayerCover(item: $open, source: "mini", in: namespace, reduceMotion: …) { … }
//
// It is a full-screen cover with Apple's zoom, the way title pages open: the system runs the grow, the way back, the
// pull-down that hangs on the finger, and the frame rate. No gate and no recognizer on the window.

extension View {
    /// The mini player as the tile the big player grows out of: its shape is what flies (`corner`; the capsule by default).
    @ViewBuilder public func swiftlyPlayerCoverSource(id: String, in namespace: Namespace.ID, corner: CGFloat = SwiftlyMiniTheme.height / 2) -> some View {
        if #available(iOS 18.0, *) {
            matchedTransitionSource(id: id, in: namespace) { source in
                source.clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
            }
        } else { self }
    }

    /// The big player for `item`. Set the item to open; set it to `nil`, or pull the player down, to close.
    ///
    /// Under Reduce Motion there is no zoom. `fades`: the player then fades over the page and a pull down still closes it;
    /// without it the system's plain cover stands in.
    /// `mayClose`: asked with the finger's place when the system is about to begin a pull-down; it can only refuse.
    /// `stands`: `true` when the player has landed (also after a pull-down that was let go upward), `false` when it starts to leave.
    public func swiftlyPlayerCover<Item: Identifiable, Player: View>(
        item: Binding<Item?>, source: String, in namespace: Namespace.ID, reduceMotion: Bool, fades: Bool = false,
        mayClose: ((CGPoint) -> Bool)? = nil, stands: ((Bool) -> Void)? = nil, onDismiss: (() -> Void)? = nil,
        @ViewBuilder player: @escaping (Item) -> Player
    ) -> some View {
        modifier(SwiftlyPlayerCover(item: item, fades: fades && reduceMotion, mayClose: mayClose, onDismiss: onDismiss) { one, fading in
            player(one)
                .modifier(PlayerCoverWatching(mayClose: mayClose, stands: stands))
                .modifier(PlayerCoverZoom(source: source, namespace: namespace, reduceMotion: fades ? fading : reduceMotion))
        })
    }
}

private struct PlayerCoverZoom: ViewModifier {
    let source: String
    let namespace: Namespace.ID
    let reduceMotion: Bool

    func body(content: Content) -> some View {
        // The Mac has no system zoom out of the bar: the cover's own way up from the bottom edge stays.
        if #available(iOS 18.0, *), !reduceMotion, !SwiftlyMacZoom.runs {
            content.navigationTransition(.zoom(sourceID: source, in: namespace))
        } else {
            content
        }
    }
}

private struct SwiftlyPlayerCover<Item: Identifiable, Player: View>: ViewModifier {
    @Binding var item: Item?
    /// A player opened now fades instead of moving: the presentation itself stands still.
    let fades: Bool
    let mayClose: ((CGPoint) -> Bool)?
    let onDismiss: (() -> Void)?
    /// The item, and whether its player fades.
    @ViewBuilder let player: (Item, Bool) -> Player
    @State private var way = PlayerCoverWay<Item>()
    @State private var leave = PlayerCoverLeave()
    /// What is still on its way up. Closed meanwhile (a pull or the button in the middle of the opening) it lands first: SwiftUI
    /// holds the way back until then anyway, but starts it in the very pass the opening ends in, and UIKit then showed the player
    /// at 91 % in the corner for a frame (3 of 14 early pulls).
    @State private var landing: Item?

    func body(content: Content) -> some View {
        content
            .background(PlayerCoverEdges().ignoresSafeArea())
            .fullScreenCover(item: shown, onDismiss: { leave.dismissed(dismissed) }) { one in
                Group {
                    if way.isFade(reduced: fades) {
                        PlayerCoverFade(leaving: item?.id != one.id, mayClose: mayClose, close: { item = nil }, gone: { still { way.faded(one.id) } }) { player(one, true) }
                    } else {
                        player(one, false)
                            .background(PlayerCoverPullDown(spare: true, mayClose: mayClose, close: { item = nil }))
                    }
                }
                .background(PlayerCoverStanding(leave: leave, landed: { landing = nil }).allowsHitTesting(false).accessibilityHidden(true))
            }
            .onChange(of: item?.id) {
                guard item != nil else { return }
                landing = fades ? nil : item
                // Only the fade stands still: without animations here the zoom would jump to its end as well.
                if fades { still { way.asked(for: item, reduced: true) } } else { way.asked(for: item, reduced: false) }
            }
    }

    private var shown: Binding<Item?> {
        Binding(get: { way.shown(item ?? landing, reduced: fades) },
                set: { if $0 == nil { way.taken(); landing = nil; item = nil } })
    }

    private func dismissed() {
        if item == nil {
            way.gone()
            landing = nil
        }
        onDismiss?()
    }

    private func still(_ change: () -> Void) {
        var plain = Transaction(animation: nil)
        plain.disablesAnimations = true
        withTransaction(plain, change)
    }
}

/// **When the cover is really gone.** After a pull-down SwiftUI calls `onDismiss` as the finger lifts, with the way back into the
/// mini player still ahead. What the caller clears then (the open queue, the menus) was swapped in the flying picture and held
/// up UIKit's hand-over: the player stood a third of the screen higher for a frame. The call waits until the view has left.
@MainActor
final class PlayerCoverLeave {
    private var standing: ObjectIdentifier?
    private var waiting: (() -> Void)?

    /// A cover stands. A call still owed for the one before it is made now: nobody else would.
    func stands(_ cover: ObjectIdentifier) {
        guard standing != cover else { return }
        standing = cover
        settle()
    }

    /// Its view has left the screen. One that was replaced meanwhile says nothing any more.
    func left(_ cover: ObjectIdentifier) {
        guard standing == cover else { return }
        standing = nil
        settle()
    }

    func dismissed(_ run: @escaping () -> Void) {
        if standing == nil { run() } else { waiting = run }
    }

    private func settle() {
        guard let run = waiting else { return }
        waiting = nil
        run()
    }
}

private struct PlayerCoverStanding: UIViewControllerRepresentable {
    let leave: PlayerCoverLeave
    /// The opening has ended and its last frame is out.
    let landed: () -> Void

    func makeUIViewController(context: Context) -> Stand { Stand(leave: leave, landed: landed) }
    func updateUIViewController(_ stand: Stand, context: Context) { stand.landed = landed }
    static func dismantleUIViewController(_ stand: Stand, coordinator: ()) { stand.leave.left(ObjectIdentifier(stand)) }

    final class Stand: UIViewController {
        let leave: PlayerCoverLeave
        var landed: () -> Void
        init(leave: PlayerCoverLeave, landed: @escaping () -> Void) {
            self.leave = leave
            self.landed = landed
            super.init(nibName: nil, bundle: nil)
        }
        @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not from a nib") }

        override func viewIsAppearing(_ animated: Bool) {
            super.viewIsAppearing(animated)
            leave.stands(ObjectIdentifier(self))
        }
        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            Task { [weak self] in
                try? await Task.sleep(for: .milliseconds(34))   // token-lint: allow two frames, no motion
                self?.landed()
            }
        }
        override func viewDidDisappear(_ animated: Bool) {
            super.viewDidDisappear(animated)
            leave.left(ObjectIdentifier(self))
        }
    }
}

/// Reduce Motion: the player fades in over the page, and out before the cover goes.
private struct PlayerCoverFade<Player: View>: View {
    let leaving: Bool
    let mayClose: ((CGPoint) -> Bool)?
    let close: () -> Void
    let gone: () -> Void
    @ViewBuilder let player: () -> Player
    @State private var shown = false

    var body: some View {
        player()
            .background(PlayerCoverPullDown(mayClose: mayClose, close: close))
            .opacity(shown ? 1 : 0)
            .presentationBackground(.clear)
            .onAppear { withAnimation(SwiftlyMotion.reducedFade) { shown = true } }
            .onChange(of: leaving, initial: true) { _, leaving in
                guard leaving else { return }
                withAnimation(SwiftlyMotion.reducedFade) { shown = false } completion: { gone() }
            }
    }
}

// MARK: - What the system's cover tells

private struct PlayerCoverWatching: ViewModifier {
    let mayClose: ((CGPoint) -> Bool)?
    let stands: ((Bool) -> Void)?

    func body(content: Content) -> some View {
        if mayClose != nil || stands != nil {
            content.background(PlayerCoverWatch(mayClose: mayClose, stands: stands).allowsHitTesting(false).accessibilityHidden(true))
        } else {
            content
        }
    }
}

/// A controller without a picture inside the cover: UIKit tells it when the cover has landed and when it leaves.
private struct PlayerCoverWatch: UIViewControllerRepresentable {
    let mayClose: ((CGPoint) -> Bool)?
    let stands: ((Bool) -> Void)?

    func makeUIViewController(context: Context) -> Watch { Watch() }
    func updateUIViewController(_ watch: Watch, context: Context) {
        watch.mayClose = mayClose
        watch.stands = stands
    }

    final class Watch: UIViewController {
        var mayClose: ((CGPoint) -> Bool)?
        var stands: ((Bool) -> Void)?
        private var asked = false

        override func viewIsAppearing(_ animated: Bool) {
            super.viewIsAppearing(animated)
            ask()
        }
        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            stands?(true)
        }
        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            // Something of the player's own over it (a system sheet) is no way out.
            if cover?.isBeingDismissed == true { stands?(false) }
        }

        private var cover: UIViewController? {
            sequence(first: self as UIViewController, next: { $0.parent }).first { $0.presentingViewController != nil && $0.parent == nil }
        }

        /// Adds the player's own word to the system's: UIKit has decided already (`willBegin`: a scrolled list scrolls back first).
        /// Its no is taken back in one case: a fast pull on a list that stands at its top. The list had the first points of it
        /// already and only bounced, and the player stayed.
        private func ask() {
            guard !asked, mayClose != nil, #available(iOS 18.0, *), let cover, let options = SwiftlyZoomOptions.of(cover) else { return }
            asked = true
            options.interactiveDismissShouldBegin = { [weak self, weak cover] context in
                let begins = self?.begins(context, over: cover?.viewIfLoaded) ?? context.willBegin
                SwiftlyTouchTrace.note("Player herunterziehen: \(begins ? "ja" : "nein") system=\(context.willBegin ? 1 : 0) ort=\(context.location) tempo=\(context.velocity) \(PlayerCoverList.state(under: context.location, in: cover?.viewIfLoaded))")
                return begins
            }
        }

        @available(iOS 18.0, *)
        private func begins(_ context: UIViewController.Transition.ZoomOptions.InteractionContext, over view: UIView?) -> Bool {
            guard mayClose?(context.location) ?? true else { return false }
            guard !context.willBegin else { return true }
            guard context.velocity.dy > abs(context.velocity.dx), let view else { return false }
            return PlayerCoverList.standsAtTop(under: context.location, in: view) == true
        }
    }
}

/// **The options of a zoom SwiftUI installed.** `.navigationTransition(.zoom)` has no parameter for them, but the transition it
/// puts on the controller keeps its `UIZoomTransitionOptions`. The ivar is private: read only when its type encoding is an object
/// and the value is the options class; in a system that renamed it the answer is `nil` and the system's own rules stand.
@available(iOS 18.0, *)
@MainActor
enum SwiftlyZoomOptions {
    static func of(_ page: UIViewController) -> UIViewController.Transition.ZoomOptions? {
        guard let transition = page.preferredTransition,
              let ivar = class_getInstanceVariable(type(of: transition), "__options"),
              let encoding = ivar_getTypeEncoding(ivar), encoding.pointee == UInt8(ascii: "@") else { return nil }
        return object_getIvar(transition, ivar) as? UIViewController.Transition.ZoomOptions
    }
}

/// The list under a finger.
@MainActor
private enum PlayerCoverList {
    /// For the touch log: place, rest and pull of every list under `place`.
    static func state(under place: CGPoint, in host: UIView?) -> String {
        guard SwiftlyTouchTrace.sink != nil, let host, let hit = host.hitTest(place, with: nil) else { return "liste=-" }
        return sequence(first: hit, next: \.superview).compactMap { $0 as? UIScrollView }.map {
            let pan = $0.panGestureRecognizer
            return "liste=\($0.contentOffset.y)/\(-$0.adjustedContentInset.top) zug=\(pan.translation(in: host)) tempo=\(pan.velocity(in: host)) stand=\(pan.state.rawValue)"
        }.joined(separator: " ")
    }

    /// Whether every list under `place` stands at its top or bounces above it; `nil` where there is none.
    static func standsAtTop(under place: CGPoint, in host: UIView) -> Bool? {
        guard let hit = host.hitTest(place, with: nil) else { return nil }
        let lists = sequence(first: hit, next: \.superview).compactMap { $0 as? UIScrollView }
        return lists.isEmpty ? nil : lists.allSatisfy { $0.contentOffset.y <= -$0.adjustedContentInset.top + 0.5 }
    }
}

// MARK: - The cover's own pull-down

/// The system's plain cover knows no pull-down, so under Reduce Motion the cover's own view watches for one. It takes no touch
/// from anything, and a list under the finger has to stand at its top.
///
/// With the zoom it is the `spare`: the system's pull-down never starts when a fast pull arrives in few long steps (a busy
/// phone; measured with 27 points a step: 8 of 8 lost, from the head as well as on a list at its top). Then this one closes when the
/// finger lifts. A pull the system took is the system's alone, also when it was brought back.
private struct PlayerCoverPullDown: UIViewRepresentable {
    var spare = false
    let mayClose: ((CGPoint) -> Bool)?
    let close: () -> Void

    func makeUIView(context: Context) -> Place { Place() }
    func updateUIView(_ place: Place, context: Context) {
        place.spare = spare
        place.mayClose = mayClose
        place.close = close
    }

    final class Place: UIView, UIGestureRecognizerDelegate {
        var mayClose: ((CGPoint) -> Bool)?
        var close: () -> Void = {}
        var spare = false
        private var systemTook = false
        private var pan: UIPanGestureRecognizer?
        private static let way: CGFloat = 80, speed: CGFloat = 500   // token-lint: allow pull that closes without a motion

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard pan == nil, window != nil, let host = sequence(first: self as UIResponder, next: { $0.next })
                .compactMap({ $0 as? UIViewController }).first(where: { $0.presentingViewController != nil && $0.parent == nil })?.viewIfLoaded else { return }
            let pan = UIPanGestureRecognizer(target: self, action: #selector(pulled(_:)))
            pan.cancelsTouchesInView = false
            pan.delegate = self
            host.addGestureRecognizer(pan)
            self.pan = pan
        }

        /// The system's recognizer, known by its name only: in a system that renamed it the spare stays out.
        private func system(on host: UIView?) -> UIGestureRecognizer? {
            host?.gestureRecognizers?.first { String(describing: type(of: $0)).contains("ContentSwipeDismiss") }
        }

        @objc private func pulled(_ pan: UIPanGestureRecognizer) {
            if spare {
                if pan.state == .began { systemTook = false }
                guard let system = system(on: pan.view) else { return }
                if [.began, .changed, .ended, .cancelled].contains(system.state) { systemTook = true }
                guard !systemTook, pan.velocity(in: pan.view).y >= 0 else { return }
            }
            guard pan.state == .ended else { return }
            if spare { SwiftlyTouchTrace.note("Player herunterziehen: selbst weg=\(pan.translation(in: pan.view).y) tempo=\(pan.velocity(in: pan.view).y)") }
            if pan.translation(in: pan.view).y > Self.way || pan.velocity(in: pan.view).y > Self.speed { close() }
        }

        override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
            guard let pan = g as? UIPanGestureRecognizer, let host = pan.view else { return true }
            let v = pan.velocity(in: host)
            let place = pan.location(in: host)
            guard v.y > abs(v.x), mayClose?(place) ?? true else { return false }
            return PlayerCoverList.standsAtTop(under: place, in: host) ?? true
        }

        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
    }
}
#endif
