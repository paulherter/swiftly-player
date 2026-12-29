import SwiftUI

// One progress family: the thin bar (on a tile edge, free in a row, quiet on a grey row) and the player's time slider.
// "We change all progress bars like so" means one edit here.

/// Values the progress family needs that no design token names yet.
public enum SwiftlyProgressTheme {
    /// The section marks on the time slider are this wide.
    public static let notchWidth: CGFloat = 2
    /// A touch drag is only taken over once it has moved this far; a mostly vertical one belongs to the system.
    public static let dragDecision: CGFloat = 8
    /// The time slider jumps this share of the whole (at least `minStep` seconds) per VoiceOver step.
    public static let adjustShare: Double = 1.0 / 20
    public static let adjustMinStep: Double = 10
}

/// Where the bar stands.
public enum SwiftlyProgressMode: Sendable {
    /// Flush with the bottom edge of a tile: square ends, the picture's mask rounds the corners.
    case tile
    /// Free in a row (a request, a queue entry, a channel): a capsule on the light track.
    case bar
    /// In a grey row (a download): a capsule on the quiet track.
    case row
}

/// Thin progress bar: the filled part runs from the leading edge in the accent, the rest is the track (the whole
/// length: the track is how long it is, the fill is how far you are). 0...1, clamped.
public struct SwiftlyProgress: View {
    private let share: Double
    private let mode: SwiftlyProgressMode
    private let device: SwiftlyDevice

    public init(_ share: Double, mode: SwiftlyProgressMode = .bar, device: SwiftlyDevice = .current) {
        self.share = share
        self.mode = mode
        self.device = device
    }

    static func clamped(_ share: Double) -> Double { min(max(share.isFinite ? share : 0, 0), 1) }
    /// Four points; on the TV eight, or it is invisible from three metres.
    static func height(_ mode: SwiftlyProgressMode, _ device: SwiftlyDevice) -> CGFloat {
        SwiftlyTokens.Size.progressHeight * (device == .tv && mode != .row ? 2 : 1)
    }
    static func track(_ mode: SwiftlyProgressMode) -> Color {
        (mode == .row ? SwiftlyTokens.Colors.trackQuiet : SwiftlyTokens.Colors.progressTrack).color
    }

    public var body: some View {
        let fill = SwiftlyTokens.Colors.accentSelection.color
        Group {
            if mode == .tile {
                // Scaled from its leading edge: a long grid costs no layout pass.
                ZStack(alignment: .leading) {
                    Rectangle().fill(Self.track(mode))
                    Rectangle().fill(fill).scaleEffect(x: Self.clamped(share), y: 1, anchor: .leading)
                }
            } else {
                GeometryReader { box in
                    ZStack(alignment: .leading) {
                        Capsule().fill(Self.track(mode))
                        Capsule().fill(fill).frame(width: box.size.width * Self.clamped(share))
                    }
                }
            }
        }
        .frame(height: Self.height(mode, device))
        .accessibilityHidden(true)
    }
}

// MARK: - Time slider

/// What the slider tells the app that draws its shape (a capsule, or one piece per chapter).
public struct SwiftlyTimeSliderShape {
    public let width: CGFloat
    /// The played share, 0...1, while dragging or at rest.
    public let share: CGFloat
    /// Held: the bar grows from 4 to 6 points (with chapters only the piece under the handle).
    public let raised: Bool
    /// The curve of the growth; `nil` on the pointer, which switches the thickness and does not spring.
    public let animation: Animation?
    /// The bar's thickness at rest and raised: 4 / 6 pt, on the remote 10 / 14 pt.
    public var thin: CGFloat = SwiftlyTokens.Size.track
    public var thick: CGFloat = SwiftlyTokens.Size.trackRaised
    /// The gap between chapter pieces: as wide as a notch.
    public var gap: CGFloat = SwiftlyProgressTheme.notchWidth
}

/// Cuts the section marks out of the slider's shape. They are gaps in the mask, not paint on the bar: the picture behind
/// shows through track, buffered, played and marked part alike.
struct SwiftlyNotchGaps: ViewModifier {
    let notches: [CGFloat]
    let width: CGFloat
    let size: CGFloat

    func body(content: Content) -> some View {
        if notches.isEmpty {
            content
        } else {
            content
                .overlay(alignment: .leading) {
                    ZStack(alignment: .leading) {
                        ForEach(notches, id: \.self) { spot in
                            Rectangle().frame(width: size).offset(x: width * spot - size / 2)
                        }
                    }
                    .blendMode(.destinationOut)
                }
                .compositingGroup()
        }
    }
}

/// Where the slider is used.
public enum SwiftlyTimeSliderMode: Sendable {
    /// Finger: a 44 pt hit area that may reach upward, a drag is only taken over when it is mostly horizontal, a tap
    /// jumps. The handle shows while held.
    case touch
    /// Pointer: the preview follows the pointer on hover, not only while dragging; the bar itself stays calm.
    case pointer
    /// Remote (Apple TV): the app owns the input (click, swipe, focus) and says where the marker is; the slider only
    /// draws: the stretch between the position and the marker, the buffered part, the focus brightening, the handle.
    case remote
}

/// What the app tells a remote slider: the target of an open marker, the buffered second, whether it holds focus.
public struct SwiftlyRemoteState: Sendable, Equatable {
    public let marker: Double?
    public let buffered: Double?
    public let focused: Bool
    public init(marker: Double?, buffered: Double? = nil, focused: Bool) {
        self.marker = marker
        self.buffered = buffered
        self.focused = focused
    }
}

/// Seek bar of the player: 4 pt bar, 6 pt with a handle in the accent while held; the one place in the player where
/// the accent shows. Model-free: the position and the length go in; the app supplies the shape (chapters), the snap to
/// section marks, the haptic and the preview above the pointer, and takes the seek out.
public struct SwiftlyTimeSlider<Mask: View, Preview: View>: View {
    private let position: Double
    private let duration: Double
    private let mode: SwiftlyTimeSliderMode
    private let notches: [CGFloat]
    private let height: CGFloat
    private let hitTop: CGFloat
    private let accent: Color?
    private let hoverInk: Color?
    private let label: Text
    private let spokenValue: String
    private let mask: (SwiftlyTimeSliderShape) -> Mask
    private let snap: (Double, CGFloat) -> Double?
    private let onSnap: () -> Void
    private let onActive: (Bool) -> Void
    private let onScrub: (Double) -> Void
    private let onCommit: (Double) -> Void
    private let preview: (CGFloat) -> Preview
    private var remoteState = SwiftlyRemoteState(marker: nil, focused: false)

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var width: CGFloat = 0
    @State private var dragShare: CGFloat?
    @State private var hoverShare: CGFloat?
    @State private var snapped: Double?
    /// Runs as long as a finger is down. If the system cancels the gesture (swipe to the home screen) it resets itself.
    @GestureState private var touched = false
    /// Whether this touch was taken over as scrubbing; `nil` while still open.
    @State private var adopted: Bool?
    /// Touch: where the thumb stood when the drag began, in points. The thumb then moves by the finger's change from
    /// where it landed (like Apple TV), instead of jumping under the finger.
    @State private var thumbOrigin: CGFloat = 0

    /// - `notches`: section boundaries as a fraction (without those at the two edges).
    /// - `snap`: raw seconds and the width in, the snapped seconds out (`nil`: no mark is near).
    /// - `hoverInk`: the played part takes this colour while the pointer is on the slider (Swiftly Music); `nil`: it stays white.
    /// - `hitTop`: how far the hit area reaches above the slider (never below: the home indicator is there).
    public init(position: Double, duration: Double, mode: SwiftlyTimeSliderMode, notches: [CGFloat] = [],
                height: CGFloat? = nil, hitTop: CGFloat = 0, accent: Color? = nil, hoverInk: Color? = nil, label: Text, spokenValue: String,
                mask: @escaping (SwiftlyTimeSliderShape) -> Mask,
                snap: @escaping (Double, CGFloat) -> Double? = { _, _ in nil },
                onSnap: @escaping () -> Void = {}, onActive: @escaping (Bool) -> Void = { _ in },
                onScrub: @escaping (Double) -> Void = { _ in }, onCommit: @escaping (Double) -> Void,
                @ViewBuilder preview: @escaping (CGFloat) -> Preview) {
        self.position = position
        self.duration = duration
        self.mode = mode
        self.notches = notches
        self.height = height ?? SwiftlyPartsTheme.minTarget
        self.hitTop = hitTop
        self.accent = accent
        self.hoverInk = hoverInk
        self.label = label
        self.spokenValue = spokenValue
        self.mask = mask
        self.snap = snap
        self.onSnap = onSnap
        self.onActive = onActive
        self.onScrub = onScrub
        self.onCommit = onCommit
        self.preview = preview
    }

    /// The remote mode's state (the marker, the buffered stretch, focus); ignored in the other modes.
    public func remote(_ state: SwiftlyRemoteState) -> Self {
        var copy = self
        copy.remoteState = state
        return copy
    }

    private var isRemote: Bool { mode == .remote }
    private func fraction(_ seconds: Double) -> CGFloat {
        duration > 0 ? CGFloat(min(max(seconds / duration, 0), 1)) : 0
    }
    private var thin: CGFloat { isRemote ? SwiftlyTokens.TV.Size.trackTv : SwiftlyTokens.Size.track }
    private var thick: CGFloat {
        isRemote ? SwiftlyTokens.TV.Size.trackRaisedTv : mode == .touch ? SwiftlyPending.trackTouched : SwiftlyTokens.Size.trackRaised
    }
    private var gripSize: CGFloat { isRemote ? SwiftlyTokens.TV.Size.gripTv : SwiftlyTokens.Size.grip }
    private var notchSize: CGFloat { isRemote ? SwiftlyProgressTheme.notchWidth * SwiftlyTokens.TV.factor : SwiftlyProgressTheme.notchWidth }

    private var restShare: CGFloat {
        duration > 0 ? CGFloat(min(max(position / duration, 0), 1)) : 0
    }
    private var share: CGFloat {
        if isRemote { return remoteState.marker.map(fraction) ?? restShare }
        return dragShare ?? restShare
    }
    private var held: Bool { isRemote ? remoteState.marker != nil : dragShare != nil }
    /// Raised: held, or on the remote also while focused.
    private var lifted: Bool { held || (isRemote && remoteState.focused) }
    /// The pointer is on the slider or drags it.
    private var pointed: Bool { mode == .pointer && (hoverShare != nil || dragShare != nil) }
    private var growth: Animation? {
        switch mode {
        case .touch: SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion)
        case .remote: SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion)
        case .pointer: nil
        }
    }

    /// Track and bar at full height, without shape: the corners, the gaps and the thickness come from the mask.
    private var track: some View {
        // The base fills whatever width the slider is given; everything sized from the measured `width` hangs in an overlay,
        // so it never adds to the slider's own minimum width (a fill of `width * share` read back from `width` held the
        // landscape width after the turn back to portrait).
        Rectangle().fill(SwiftlyTokens.Colors.playerTrack.color)
            .overlay(SwiftlyTokens.Colors.trackQuiet.color.opacity(isRemote && remoteState.focused ? 1 : 0))
            .overlay(alignment: .leading) {
                ZStack(alignment: .leading) {
                    if isRemote, let buffered = remoteState.buffered {
                        Rectangle().fill(SwiftlyPartsTheme.buttonFill.opacity(SwiftlyTokens.State.playerBufferedOpacity))
                            .frame(width: width * fraction(buffered))
                    }
                    // At the thickness of the slider, not of the mask: otherwise the end of the bar at rest would be a flat arc.
                    Capsule().fill(pointed ? hoverInk ?? SwiftlyPartsTheme.buttonFill : SwiftlyPartsTheme.buttonFill)
                        .frame(width: width * (isRemote ? min(restShare, share) : share), height: lifted ? thick : thin)
                    // On the remote: the stretch between where the film is and where the marker points.
                    if isRemote, held {
                        Capsule().fill(SwiftlyPartsTheme.buttonFill.opacity(SwiftlyTokens.State.playerStretchOpacity))
                            .frame(width: width * abs(share - restShare), height: thick)
                            .offset(x: width * min(share, restShare))
                    }
                }
            }
            .frame(height: thick)
    }

    public var body: some View {
        let grip = gripSize
        ZStack(alignment: .leading) {
            track.mask(alignment: .leading) {
                mask(SwiftlyTimeSliderShape(width: width, share: share, raised: lifted, animation: growth,
                                            thin: thin, thick: thick, gap: notchSize))
                    .modifier(SwiftlyNotchGaps(notches: notches, width: width, size: notchSize))
            }
            // Finger: no handle; the bar itself grows under the finger (4 to 8 pt).
            if mode == .remote || (mode == .pointer && held) {
                Circle().fill(accent ?? SwiftlyTokens.Colors.accentSelection.color).frame(width: grip, height: grip)
                    .scaleEffect(isRemote && !held ? 0.4 : 1)
                    .opacity(mode != .pointer && !held ? 0 : 1)
                    .offset(x: width * share - grip / 2)
            }
        }
        .animation(growth, value: held)
        .animation(growth, value: lifted)
        .frame(height: height)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .overlay(alignment: .topLeading) {
            if let shown = dragShare ?? hoverShare, mode == .pointer { preview(shown) }
        }
        // A slider for VoiceOver, not a nameless surface: swiping changes the position.
        .accessibilityElement()
        .accessibilityLabel(label)
        .accessibilityValue(spokenValue)
        .accessibilityAdjustableAction { direction in
            guard !isRemote else { return }
            let step = max(duration * SwiftlyProgressTheme.adjustShare, SwiftlyProgressTheme.adjustMinStep)
            let current = Double(restShare) * duration
            switch direction {
            case .increment: seek(min(duration, current + step))
            case .decrement: seek(max(0, current - step))
            @unknown default: break
            }
        }
        // The hit area hangs at the bottom edge and is `hitTop` taller than the slider (touch only).
        .background(alignment: .bottom) {
            if !isRemote {
                Color.clear
                    .frame(height: height + (mode == .touch ? hitTop : 0))
                    .contentShape(Rectangle())
                    #if !os(tvOS)
                    .gesture(drag)
                    #endif
            }
        }
        #if !os(tvOS)
        .onContinuousHover { phase in
            guard mode == .pointer, dragShare == nil else { return }
            switch phase {
            case let .active(point): hoverShare = width > 0 ? min(max(point.x / width, 0), 1) : nil
            case .ended: hoverShare = nil
            }
        }
        #endif
        .onChange(of: touched) { _, now in
            // Cancelled by the system: clean up without jumping.
            if !now, held, mode == .touch { finish() }
            if !now { adopted = nil }
        }
    }

    private func seek(_ seconds: Double) {
        onScrub(seconds)
        onCommit(seconds)
        onActive(false)
    }

    private func set(_ x: CGFloat) {
        guard width > 0, duration > 0 else { return }
        let raw = Double(min(max(x / width, 0), 1)) * duration
        // Close enough to a section mark it stands exactly on it, with one tick on arriving.
        if let notch = snap(raw, width) {
            dragShare = CGFloat(min(max(notch / duration, 0), 1))
            onScrub(notch)
            if snapped != notch {
                snapped = notch
                onSnap()
            }
        } else {
            dragShare = CGFloat(raw / duration)
            onScrub(raw)
            snapped = nil
        }
    }

    private func finish() {
        let target = Double(dragShare ?? restShare) * duration
        snapped = nil
        dragShare = nil
        hoverShare = nil
        onCommit(target)
        onActive(false)
    }

    #if !os(tvOS)
    private var drag: some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($touched) { _, state, _ in state = true }
            .onChanged { gesture in
                if mode == .touch, adopted == nil {
                    // Nothing happens until the finger has moved; mostly vertical belongs to the system.
                    let dx = abs(gesture.translation.width), dy = abs(gesture.translation.height)
                    guard max(dx, dy) >= SwiftlyProgressTheme.dragDecision else { return }
                    adopted = dx > dy
                    guard adopted == true else { return }
                    thumbOrigin = restShare * width
                    onActive(true)
                } else if mode == .pointer, dragShare == nil {
                    onActive(true)
                }
                guard mode == .pointer || adopted == true else { return }
                set(mode == .touch ? thumbOrigin + gesture.translation.width : gesture.location.x)
            }
            .onEnded { gesture in
                defer { adopted = nil }
                if mode == .touch, adopted == nil {
                    // A tap: barely moved, so jump.
                    onActive(true)
                    set(gesture.location.x)
                    finish()
                } else if mode == .pointer || adopted == true {
                    finish()
                }
            }
    }
    #endif
}

extension SwiftlyTimeSlider where Preview == EmptyView {
    public init(position: Double, duration: Double, mode: SwiftlyTimeSliderMode, notches: [CGFloat] = [],
                height: CGFloat? = nil, hitTop: CGFloat = 0, accent: Color? = nil, label: Text, spokenValue: String,
                mask: @escaping (SwiftlyTimeSliderShape) -> Mask,
                snap: @escaping (Double, CGFloat) -> Double? = { _, _ in nil },
                onSnap: @escaping () -> Void = {}, onActive: @escaping (Bool) -> Void = { _ in },
                onScrub: @escaping (Double) -> Void = { _ in }, onCommit: @escaping (Double) -> Void) {
        self.init(position: position, duration: duration, mode: mode, notches: notches, height: height, hitTop: hitTop,
                  accent: accent, label: label, spokenValue: spokenValue, mask: mask, snap: snap, onSnap: onSnap, onActive: onActive,
                  onScrub: onScrub, onCommit: onCommit) { _ in EmptyView() }
    }
}
