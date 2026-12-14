import SwiftUI

/// **The state of the Wiedergabe sheet: one explicit enum, every transition in `send(_:)`.**
///
/// Ported from the old app's `Blattstand` + the loose flags of `Wiedergabeblatt` (`zieht`, `fang`, `ruht`,
/// `gefangenGeoeffnet`, `blattOffen`), which allowed impossible combinations. Here each moment is exactly one
/// `Phase`; the two animated numbers (`share`, `offset`) are written only by the helpers below.
///
/// - `share`: 0 the mini player, 1 the open sheet. `offset`: how far a finger hangs the open sheet down.
/// - The **stage** (the card, the cover and the content are drawn instead of the real mini player) switches
///   HARD, in one frame, never faded: it is on from the first frame of a pull or an open until the closing
///   spring has completely settled.
@MainActor
@Observable
final class SheetState {
    enum Phase: Equatable {
        /// Only the mini player.
        case closed
        /// A finger pulls the sheet up from the mini player.
        case pulling
        /// The open spring runs.
        case opening
        /// Open, at rest.
        case open
        /// A finger pulls the open sheet down (or up against the rubber band).
        case dragging
        /// A short drag was released: the sheet springs back to open.
        case settling
        /// The close spring runs.
        case closing
        /// A finger caught the sheet mid-spring and holds it where it is shown (`SheetHold`).
        case holding
    }

    /// What the open sheet shows in its middle: the cover (Wiedergabe), the lyrics or the queue. The cover shrinks
    /// to the head row for the last two.
    enum Pane: Equatable {
        case player, lyrics, queue
    }

    enum Event {
        /// A tap on lyrics or queue: opens that pane, or goes back to the cover when it is already shown.
        case pane(Pane)
        /// Tap on the mini player / a tap on the card while it closes. Velocity in pt/s, positive = down.
        case open(velocity: CGFloat)
        /// Tap on the grabber, the escape action, or a closing throw.
        case close(velocity: CGFloat)
        /// A finger pulls up from the mini player; `up` is the distance in points, from the pull's start.
        case pull(up: CGFloat)
        case pullEnd(velocity: CGFloat)
        /// A finger drags the open sheet; `down` is negative against the rubber band.
        case drag(down: CGFloat)
        case dragEnd(velocity: CGFloat)
        /// A finger touched the card while a spring runs.
        case holdBegin
        /// The held card follows the finger; `down` is the distance since `holdBegin`.
        case hold(down: CGFloat)
        case holdEnd(velocity: CGFloat, tap: Bool)
        /// A spring ended. Ignored when a newer spring or a grab has overtaken it (`run`).
        case springDone(run: Int)
        /// The source disappeared: nothing to show.
        case sourceGone
    }

    private(set) var phase: Phase = .closed
    /// Candidate B (`MusicPlayerZoom`): a state that stands open for good. The system's zoom does the opening, the
    /// interactive closing and the frame rate, so this one only keeps the panes; a close asks `onClose` instead.
    private(set) var pinnedOpen = false
    var onClose: (@MainActor () -> Void)?
    /// 0 mini player … 1 open (can dip below 0 while the spring overshoots). Written only under `send`.
    private(set) var share: CGFloat = 0
    private(set) var offset: CGFloat = 0
    /// The pane the buttons chose (the target; `head` follows under a spring).
    private(set) var pane: Pane = .player
    /// 0 Wiedergabe with the big cover, 1 the head with a small cover (lyrics or queue). Animated by `show`.
    private(set) var head: CGFloat = 0
    /// Built on first use and kept (a pane that stands in the tree only fades, it is never built mid-motion).
    private(set) var lyricsBuilt = false
    private(set) var queueBuilt = false
    /// The way of the top edge from open to the mini player, set by the root from the layout.
    var travel: CGFloat = 600
    /// Counts springs and grabs; a spring that was overtaken switches nothing when it ends.
    private(set) var run = 0
    /// What the last frame really showed (written per frame by the card).
    let presence = SheetPresence()

    private var held = Held(share: 0, offset: 0)
    private struct Held { var share: CGFloat; var offset: CGFloat }

    // MARK: Derived

    /// The card, cover and content stand; the real mini player steps back.
    var stage: Bool { phase != .closed }
    /// The sheet's own content takes touches (a drag down closes).
    var contentLive: Bool { phase == .open || phase == .dragging }
    /// A spring runs, so a finger may catch it. Not under Reduced Motion (there is only a cross-fade).
    var catchable: Bool {
        switch phase {
        case .opening, .closing, .settling, .holding: !Theme.motionReduced
        default: false
        }
    }
    /// The real mini player is hidden: from the first frame of the stage on; under Reduced Motion only
    /// when the sheet has faded in, so the cross-fade has no hole.
    var pillHidden: Bool { Theme.motionReduced ? (phase == .open || phase == .dragging || phase == .settling) : stage }
    /// Distance of the top edge from the open position.
    private var rest: CGFloat { (1 - share) * travel + offset }

    // MARK: The one place where states change

    /// A state that stands open and never moves; its close is the owner's dismissal.
    convenience init(pinnedOpen: Bool) {
        self.init()
        guard pinnedOpen else { return }
        self.pinnedOpen = true
        phase = .open
        share = 1
    }

    func send(_ event: Event) {
        if pinnedOpen {
            switch event {
            case .pane: break
            case .close: onClose?(); return
            default: return
            }
        }
        let before = phase
        switch (phase, event) {

        // closed -------------------------------------------------------
        case (.closed, .open(let v)):
            openSpring(velocity: v)
        case (.closed, .pull(let up)):
            phase = .pulling
            setDirect(share: clamp(up / travel), offset: 0)
        case (.closed, _):
            break

        // pulling -------------------------------------------------------
        case (.pulling, .pull(let up)):
            setDirect(share: clamp(up / travel), offset: 0)
        case (.pulling, .pullEnd(let v)):
            // Past 300 pt/s the finger's direction decides, below it the position does.
            let goesUp = abs(v) > SheetPhysics.decisiveVelocity ? v < 0 : share > 0.5
            if goesUp { openSpring(velocity: v) } else { closeSpring(velocity: max(v, 0)) }
        case (.pulling, .open(let v)):
            openSpring(velocity: v)

        // opening -------------------------------------------------------
        case (.opening, .holdBegin):
            hold()
        case (.opening, .close(let v)):
            closeSpring(velocity: v)
        case (.opening, .springDone(let r)) where r == run:
            phase = .open

        // open ------------------------------------------------------------
        case (.open, .pane(let target)):
            show(pane == target ? .player : target)
        case (.open, .close(let v)):
            closeSpring(velocity: v)
        case (.open, .drag(let down)):
            phase = .dragging
            setDirect(share: share, offset: draggedOffset(down))

        // dragging -------------------------------------------------------
        case (.dragging, .drag(let down)):
            setDirect(share: share, offset: draggedOffset(down))
        case (.dragging, .dragEnd(let v)):
            // A decisive throw upward keeps it open however far it hangs (like `pullEnd` and `holdEnd`).
            let way = max(offset, 0)
            let flungUp = v < -SheetPhysics.decisiveVelocity
            if !flungUp, way > travel * SheetPhysics.closeShare || (v > SheetPhysics.closeVelocity && way > 0) {
                closeSpring(velocity: max(v, 0))
            } else {
                settleSpring(velocity: v)
            }

        // settling -------------------------------------------------------
        case (.settling, .holdBegin):
            hold()
        case (.settling, .springDone(let r)) where r == run:
            phase = .open
        case (.settling, .close(let v)):
            closeSpring(velocity: v)

        // closing -------------------------------------------------------
        case (.closing, .holdBegin):
            hold()
        case (.closing, .open(let v)):
            openSpring(velocity: v)
        case (.closing, .springDone(let r)) where r == run:
            // Only now the real mini player is back: the spring has fully settled.
            phase = .closed
            resetPane()

        // holding -------------------------------------------------------
        case (.holding, .hold(let down)):
            // 1:1 until the sheet stands fully open, above that the rubber band, counted from the grab.
            let openBound = -(1 - held.share) * travel
            let bound = min(openBound, held.offset)
            let raw = held.offset + down
            setDirect(share: share,
                      offset: raw >= bound ? raw : bound - SheetPhysics.rubber(bound - raw, height: SheetPhysics.rubberSpan))
        case (.holding, .holdEnd(let v, let tap)):
            // A tap opens (old app: a tap on the closing mini player used to be read as a grab and the
            // sheet went on closing). Above 300 pt/s the finger's direction decides, else the position.
            let way = clamp(share - offset / max(travel, 1))
            let up = tap || (abs(v) > SheetPhysics.decisiveVelocity ? v < 0 : way > 0.5)
            if up { openSpring(velocity: v) } else { closeSpring(velocity: max(v, 0)) }

        // anywhere ------------------------------------------------------
        case (_, .sourceGone):
            run += 1
            phase = .closed
            setDirect(share: 0, offset: 0)
            resetPane()
        default:
            break
        }
        if phase != before { SheetProbe.mark("phase \(before) -> \(phase) share=\(share) offset=\(offset)") }
    }

    // MARK: Helpers (the only writers of share and offset)

    private func show(_ target: Pane) {
        pane = target
        if target == .lyrics { lyricsBuilt = true }
        if target == .queue { queueBuilt = true }
        SheetProbe.mark("pane \(target)")
        withAnimation(SheetPhysics.headAnimation) { head = target == .player ? 0 : 1 }
    }

    /// A closed sheet opens on the cover again, without a motion.
    private func resetPane() {
        guard pane != .player || head != 0 else { return }
        var plain = Transaction(animation: nil)
        plain.disablesAnimations = true
        withTransaction(plain) { pane = .player; head = 0 }
    }

    private func clamp(_ x: CGFloat) -> CGFloat { min(max(x, 0), 1) }

    private func draggedOffset(_ down: CGFloat) -> CGFloat {
        down >= 0 ? down : -SheetPhysics.rubber(-down, height: SheetPhysics.rubberSpan)
    }

    /// Follows the finger 1:1, no animation.
    private func setDirect(share s: CGFloat, offset o: CGFloat) {
        var plain = Transaction(animation: nil)
        plain.disablesAnimations = true
        withTransaction(plain) { share = s; offset = o }
    }

    private func openSpring(velocity v: CGFloat) {
        run += 1
        let mine = run
        phase = .opening
        withAnimation(SheetPhysics.spring(from: rest, to: 0, velocity: v), completionCriteria: .removed) {
            share = 1
            offset = 0
        } completion: { [weak self] in self?.send(.springDone(run: mine)) }
    }

    private func closeSpring(velocity v: CGFloat) {
        run += 1
        let mine = run
        phase = .closing
        withAnimation(SheetPhysics.spring(from: max(rest, 0), to: travel, velocity: max(v, 0)),
                      completionCriteria: .removed) {
            share = 0
            offset = 0
        } completion: { [weak self] in self?.send(.springDone(run: mine)) }
    }

    private func settleSpring(velocity v: CGFloat) {
        run += 1
        let mine = run
        phase = .settling
        withAnimation(SheetPhysics.spring(from: offset, to: 0, velocity: v), completionCriteria: .removed) {
            offset = 0
        } completion: { [weak self] in self?.send(.springDone(run: mine)) }
    }

    /// **Grab**: the card stays exactly where it is shown and hangs on the finger from now on. The place comes
    /// from the last drawn frame (`presence`), not from the target; `SheetHold` replaces the running spring
    /// and ends at once.
    private func hold() {
        let s = presence.share
        let o = presence.offset
        SheetProbe.mark("grab at share=\(s) offset=\(o)")
        run += 1
        phase = .holding
        held = Held(share: s, offset: o)
        withAnimation(Animation(SheetHold())) {
            share = s
            offset = o
        }
    }
}
