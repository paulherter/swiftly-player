import SwiftUI

// What happens when the song changes (ported from the old app: `Liedwechsel`, `Textblende`, `Deckwechsel`).
//
// - The cover slides as a carousel: the old one pushes out, the new one follows one step behind in the same
//   motion. Only a shift, no opacity, never empty. Next comes from the right, previous from the left.
// - Title and artist do not move: out 0.15 s, swap, in 0.15 s, at their place.
// - A new ground (tint wash) covers over the old one, which stays fully underneath until the new one is
//   complete, so it never gets dark in between.
//
// The direction comes from ONE source: the signed `step` the now-playing source reports with every change
// (the core has `now.step`; the DEBUG stand-in supplies it).

// MARK: - The band (maths, no views)

/// **The carousel without a surface.** Every cover lies as a card at a fixed place (`anchor`) on a band; the
/// band runs with a critically damped spring to the place of the current song, every card is drawn at
/// `anchor - position`. Time comes from outside (`now`, seconds) so it can be tested without a clock.
///
/// A change inside a running change takes over the position and velocity that are shown; cards that are still
/// in view stay until they are out; there are never two cards at the same place.
struct SongBand<Value: Equatable> {
    struct Card: Identifiable {
        let id: Int
        var value: Value
        let anchor: Double
    }

    /// Like `interpolatingSpring(duration: 0.42, bounce: 0)`.
    static var duration: Double { 0.42 }
    private static var omega: Double { 2 * .pi / duration }

    private(set) var cards: [Card]
    private(set) var current: Int
    private var target = 0.0
    private var begin = 0.0
    private var from = 0.0
    private var startSpeed = 0.0
    private var nextID = 1

    init(value: Value) {
        cards = [Card(id: 0, value: value, anchor: 0)]
        current = 0
    }

    var currentCard: Card { cards.first { $0.id == current } ?? cards[cards.count - 1] }

    /// Where the band stands (critically damped, with the speed it had at the last change).
    func position(at now: Double) -> Double {
        let t = max(now - begin, 0)
        let e = from - target
        let b = startSpeed + Self.omega * e
        return target + (e + b * t) * exp(-Self.omega * t)
    }

    /// Points per second.
    func speed(at now: Double) -> Double {
        let t = max(now - begin, 0)
        let e = from - target
        let b = startSpeed + Self.omega * e
        return (startSpeed - Self.omega * b * t) * exp(-Self.omega * t)
    }

    func isResting(at now: Double) -> Bool {
        abs(position(at: now) - target) < 0.5 && abs(speed(at: now)) < 5
    }

    /// A new song moves in. `step`: how many places it is from the old one, positive = comes from the right,
    /// 0 = the source does not say (the running motion decides, then "next"). `spacing`: distance of two places.
    mutating func change(to value: Value, step: Int, spacing: Double, at now: Double) {
        let s = max(spacing, 1)
        let x = position(at: now)
        let v = speed(at: now)
        let old = currentCard
        let running: Int? = isResting(at: now) ? nil : (target - x >= 0 ? 1 : -1)
        let direction = Double(step != 0 ? (step > 0 ? 1 : -1) : (running ?? 1))

        var place: Double
        if abs(step) == 1 {
            place = old.anchor + direction * s
        } else {
            // A jump or unknown: next to the card that is most in view right now.
            let shown = cards.min { abs($0.anchor - x) < abs($1.anchor - x) } ?? old
            place = shown.anchor + direction * s
        }

        // Is the song already lying there (back to one that is still on the band)? Then the band runs to it.
        // Another one there: the place moves on, never two cards at one place.
        var there: Card?
        while let k = cards.first(where: { abs($0.anchor - place) < s - 0.5 }) {
            if k.value == value {
                there = k
                break
            }
            place = k.anchor + direction * s
        }
        if let there {
            place = there.anchor
            current = there.id
        } else {
            cards.append(Card(id: nextID, value: value, anchor: place))
            current = nextID
            nextID += 1
        }

        begin = now
        from = x
        startSpeed = v
        target = place
        thin(spacing: s)
    }

    /// Without motion (Reduce Motion): swapped at once.
    mutating func jump(to value: Value, at now: Double) {
        let place = position(at: now)
        cards = [Card(id: nextID, value: value, anchor: place)]
        current = nextID
        nextID += 1
        begin = now
        from = place
        startSpeed = 0
        target = place
    }

    /// At rest only the current card stays.
    mutating func tidy(at now: Double) {
        guard isResting(at: now) else { return }
        cards = [currentCard]
        begin = now
        from = target
        startSpeed = 0
    }

    /// What the band never brings into view again on its whole way falls out.
    private mutating func thin(spacing s: Double) {
        var low = target, high = target
        for i in 0...90 {
            let x = position(at: begin + Double(i) / 60)
            low = min(low, x)
            high = max(high, x)
        }
        cards.removeAll { $0.id != current && ($0.anchor <= low - s + 0.5 || $0.anchor >= high + s - 0.5) }
    }
}

// MARK: - The carousel view

/// **The cover carousel.** `value` is the current song (equal while it is the same song, whatever else
/// changed); `step` the signed direction from the source; `spacing` how far the next place lies behind.
/// While nothing moves the clock is paused and nothing is drawn per frame.
struct SongCarousel<Value: Equatable, Card: View>: View {
    let value: Value
    let step: Int
    let spacing: CGFloat
    /// Per drawn frame while a change runs: the horizontal offsets of the cards (DEBUG probe).
    var probe: (([CGFloat]) -> Void)?
    /// Whether a value is the empty start state (nothing loaded yet): coming from it the band jumps, it does not slide.
    var isEmpty: (Value) -> Bool = { _ in false }
    @ViewBuilder let card: (Value) -> Card

    @State private var band: SongBand<Value>
    @State private var running = false
    @State private var round = 0

    init(value: Value, step: Int, spacing: CGFloat, probe: (([CGFloat]) -> Void)? = nil,
         isEmpty: @escaping (Value) -> Bool = { _ in false }, @ViewBuilder card: @escaping (Value) -> Card) {
        self.value = value
        self.isEmpty = isEmpty
        self.step = step
        self.spacing = spacing
        self.probe = probe
        self.card = card
        _band = State(initialValue: SongBand(value: value))
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: nil, paused: !running)) { clock in
            let now = clock.date.timeIntervalSinceReferenceDate
            let x = band.position(at: now)
            let _ = probe?(band.cards.map { CGFloat($0.anchor - x) })
            ZStack {
                ForEach(band.cards) { c in
                    card(c.value == value ? value : c.value)
                        .offset(x: c.anchor - x)
                        .accessibilityHidden(c.id != band.current)
                }
            }
        }
        .onChange(of: value) { old, new in
            // The change itself is never animated by SwiftUI: the band does it.
            var plain = Transaction(animation: nil)
            plain.disablesAnimations = true
            withTransaction(plain) {
                let now = Date.now.timeIntervalSinceReferenceDate
                round += 1
                if Theme.motionReduced || isEmpty(old) {
                    band.jump(to: new, at: now)
                    running = false
                } else {
                    band.change(to: new, step: step, spacing: Double(spacing), at: now)
                    running = true
                }
            }
        }
        .task(id: round) { await settle() }
    }

    /// Stands the band, only the current card stays and the clock stops.
    private func settle() async {
        guard running else { return }
        while !Task.isCancelled {
            let now = Date.now.timeIntervalSinceReferenceDate
            if band.isResting(at: now) {
                band.tidy(at: now)
                running = false
                return
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
    }
}

// MARK: - Text cross-fade

/// **Title and artist fade, they do not move**: 0.12 s out (ease-out), swap, 0.15 s in (ease-out), at their place. A change inside
/// the fade carries on from the opacity that is shown and then shows the last song. A cross-fade is not
/// motion, so Reduce Motion changes nothing.
struct CrossFadeText<Value: Equatable, Content: View>: View {
    let value: Value
    @ViewBuilder let content: (Value) -> Content

    static var half: Double { 0.15 }

    /// What is shown right now; `nil`: the current one.
    @State private var shown: Value?
    @State private var opacity: Double = 1
    @State private var round = 0

    var body: some View {
        // The same song with new text: the new text at once.
        let showing = shown.flatMap { $0 == value ? nil : $0 } ?? value
        content(showing)
            .opacity(opacity)
            .onChange(of: value) { old, _ in
                round += 1
                let this = round
                if shown == nil { shown = old }
                withAnimation(Motion.textFadeOut) { opacity = 0 } completion: {
                    guard round == this else { return }
                    shown = nil
                    withAnimation(Motion.textFadeIn) { opacity = 1 }
                }
            }
    }
}

// MARK: - New ground over the old

/// **A new ground covers over the old one, it is never dark in between**: the old stays fully underneath
/// until the new one on top is complete (`Motion.groundIn`, 0.25 s ease-out; Reduce Motion: the short cross-fade).
struct GroundSwap<Value: Equatable, Content: View>: View {
    let value: Value
    @ViewBuilder let content: (Value) -> Content

    @State private var under: Value?
    @State private var cover: Double = 1
    @State private var round = 0

    var body: some View {
        ZStack {
            if let under {
                content(under)
            }
            content(value)
                .opacity(cover)
        }
        .onChange(of: value) { old, _ in
            round += 1
            let this = round
            var plain = Transaction(animation: nil)
            plain.disablesAnimations = true
            withTransaction(plain) {
                // The old stays as it is shown (the one that is still being covered stays under the new one).
                if under == nil || cover >= 1 { under = old }
                cover = 0
            }
            withAnimation(Theme.motionReduced ? Theme.fadeReduced : Motion.groundIn) {
                cover = 1
            } completion: {
                if round == this { under = nil }
            }
        }
    }
}
