import SwiftUI

/// A slider over whole steps (crossfade seconds, equalizer dB), horizontal or vertical.
///
/// Own building block like the Player's `TimeSlider`, in the settings' own tones: a thin track in the pressed tone, the
/// part between `origin` and the value in the accent, a round handle that grows while it is held. The handle follows
/// the finger 1:1 from where it was grabbed and the value snaps to whole steps; at `detent` a light tick fires once on
/// arrival (0 dB, "Aus"). Release hands the handle to the snapped step with the page's `leap` (a short fade under
/// Reduce Motion). Everything is also reachable by VoiceOver (swipe up/down changes by one step).
///
/// **The horizontal strip grabs anywhere** (a short row, a tap jumps there). **The vertical one only grabs the
/// handle**: ten of them stand side by side inside a scrolling page, and a track that took every touch would stop the
/// page from scrolling under the finger.
struct StepSlider: View {
    let axis: Axis
    let range: ClosedRange<Int>
    let value: Int
    /// The fill runs from here to the value (the middle for dB, the left end for seconds).
    var origin: Int
    var detent: Int?
    /// The name and the spoken value for VoiceOver.
    let label: Text
    let spoken: Text
    let commit: (Int) -> Void

    @State private var length: CGFloat = 0
    /// While the finger is down: the handle's place along the track as 0...1 (0 = low end / left).
    @State private var held: Double?
    @State private var grab: CGFloat = 0
    @State private var lastStep: Int?

    /// Handle and strip: the handle is 22 pt, the touch strip 44 pt (Apple's minimum target).
    private static let handle: CGFloat = 22
    private static let strip: CGFloat = 44
    /// A vertical strip is narrower: ten of them stand side by side in one card (30 pt fits an iPhone SE).
    private static let stripNarrow: CGFloat = 30
    private static let thickness: CGFloat = 4

    private var vertical: Bool { axis == .vertical }
    private var span: Int { max(range.upperBound - range.lowerBound, 1) }

    private func share(of step: Int) -> Double { Double(step - range.lowerBound) / Double(span) }
    private func step(at share: Double) -> Int {
        range.lowerBound + Int((min(max(share, 0), 1) * Double(span)).rounded())
    }

    /// Where the handle stands now, 0...1.
    private var shown: Double { held ?? share(of: value) }

    /// Distance of a place along the axis (from the top for vertical, from the left otherwise) to its share.
    private func along(_ share: Double) -> CGFloat { CGFloat(vertical ? 1 - share : share) * length }

    var body: some View {
        let isVertical = vertical
        return ZStack(alignment: vertical ? .top : .leading) {
            track
            fill
            handleView
        }
        .frame(width: vertical ? Self.stripNarrow : nil, height: vertical ? nil : Self.strip)
        .frame(maxWidth: vertical ? nil : .infinity, maxHeight: vertical ? .infinity : nil)
        .coordinateSpace(.named(Self.space))
        .onGeometryChange(for: CGFloat.self) { isVertical ? $0.size.height : $0.size.width } action: { length = $0 - Self.handle }
        .modifier(HorizontalGrab(active: !vertical, drag: drag))
        .accessibilityElement()
        .accessibilityLabel(label)
        .accessibilityValue(spoken)
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: change(to: min(value + 1, range.upperBound))
            case .decrement: change(to: max(value - 1, range.lowerBound))
            @unknown default: break
            }
        }
    }

    private static let space = "step-slider"

    // MARK: Parts

    private var track: some View {
        Capsule().fill(Theme.pressedArea)
            .frame(width: vertical ? Self.thickness : nil, height: vertical ? nil : Self.thickness)
            .padding(vertical ? .vertical : .horizontal, Self.handle / 2)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .center)
    }

    /// The accent from the origin to the handle.
    private var fill: some View {
        let from = along(share(of: origin)) + Self.handle / 2
        let to = along(shown) + Self.handle / 2
        let near = min(from, to)
        let size = abs(from - to)
        return Capsule().fill(Theme.accent)
            .frame(width: vertical ? Self.thickness : size, height: vertical ? size : Self.thickness)
            .offset(x: vertical ? 0 : near, y: vertical ? near : 0)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: vertical ? .top : .leading)
            .allowsHitTesting(false)
            .animation(held == nil ? Theme.leap : nil, value: shown)
    }

    private var handleView: some View {
        let place = along(shown)
        let grown = held != nil
        return Circle().fill(Theme.font)
            .frame(width: Self.handle, height: Self.handle)
            .scaleEffect(grown ? 1.15 : 1)   // token-lint: allow handle grows under the finger, as the Player's seek handle
            .animation(Theme.leap, value: grown)
            .frame(width: vertical ? Self.stripNarrow : Self.handle, height: vertical ? Self.handle : Self.strip)
            .contentShape(Rectangle())
            .offset(x: vertical ? 0 : place, y: vertical ? place : 0)
            .animation(held == nil ? Theme.leap : nil, value: shown)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: vertical ? .top : .leading)
            .modifier(VerticalGrab(active: vertical, drag: drag))
    }

    // MARK: Drag

    private var drag: some Gesture {
        DragGesture(minimumDistance: 0, coordinateSpace: .named(Self.space))
            .onChanged { gesture in
                let point = vertical ? gesture.location.y : gesture.location.x
                if held == nil {
                    // Keep the handle where it is under the finger; only a touch beside it centres the handle.
                    let centre = along(shown) + Self.handle / 2
                    let off = centre - point
                    grab = abs(off) <= Self.handle ? off : 0
                    lastStep = value
                }
                let place = point + grab - Self.handle / 2
                let raw = Double(min(max(place, 0), max(length, 1)) / max(length, 1))
                let next = vertical ? 1 - raw : raw
                held = next
                change(to: step(at: next))
            }
            .onEnded { _ in
                held = nil
                lastStep = nil
            }
    }

    /// Sends a step once when it differs from the one before; the tick fires on arriving at the detent.
    private func change(to step: Int) {
        let current = held != nil ? (lastStep ?? value) : value
        guard step != current else { return }
        #if os(iOS)
        if let detent, step == detent { Theme.jerk(.lightweight) }
        #endif
        if held != nil { lastStep = step }
        commit(step)
    }

    private struct HorizontalGrab<G: Gesture>: ViewModifier {
        let active: Bool
        let drag: G
        func body(content: Content) -> some View {
            if active { content.contentShape(Rectangle()).gesture(drag) } else { content }
        }
    }

    private struct VerticalGrab<G: Gesture>: ViewModifier {
        let active: Bool
        let drag: G
        func body(content: Content) -> some View {
            if active { content.gesture(drag) } else { content }
        }
    }
}
