import SwiftUI

// The video player's controls as ONE part with modes: transport (back, play/pause, forward), time row with the
// scrubber (rest, drag, chapters, preview), the glass capsule with its glyph buttons, and the skip pill. The part only
// draws; playback, gestures' meaning, timers and the engine stay in the app. The app supplies icons, texts and the
// numbers it computes (pieces, snapping, preview image) and takes the events out.

/// What the controls are for.
public enum SwiftlyPlayerMode: Sendable, Equatable {
    /// A film or episode: transport and a scrubber with elapsed and remaining time.
    case video
    /// A live channel: no transport, no scrubber; the programme's range and how far it is.
    case live
}

/// Values the controls need that no design token names yet (everything else comes from `SwiftlyTokens`).
public enum SwiftlyPlayerTheme {
    /// How small play or pause is when it comes and goes in the soft swap.
    static let softSwapScale: CGFloat = 0.6
    /// One symbol of the capsule sits in a box this big (Lucide's 24 grid, scaled optically per glyph).
    public static let capsuleGlyph: CGFloat = 19
    /// A half of the capsule is this wide; a circle (the X) is as wide as it is tall.
    public static let capsuleHalfWidth: CGFloat = 44
    /// Gap between the capsule and the X.
    public static let railGap: CGFloat = SwiftlyTokens.Spacing.sm
    /// The tap area of a capsule glyph reaches this far past its box.
    public static let glyphReach: CGFloat = 2
    /// The glyph column of a layer's pick row (check or person), so every name starts on one edge.
    public static let pickGlyphColumn: CGFloat = 18

    /// Sizes of the transport per device and width: the skip icon, the play icon and the edge of their round buttons.
    public struct Transport: Sendable, Equatable {
        public let skipIcon: CGFloat
        public let playIcon: CGFloat
        public let skipBox: CGFloat
        public let playBox: CGFloat
        public let gap: CGFloat
    }
    public static func transport(_ device: SwiftlyDevice, compact: Bool) -> Transport {
        switch device {
        case .tv: Transport(skipIcon: 44, playIcon: 72, skipBox: 80, playBox: 112, gap: 80)
        // Desktop: plain glyphs in the middle of the picture, sized for a pointer.
        case .mac: Transport(skipIcon: 44, playIcon: 52, skipBox: 48, playBox: 60,
                             gap: SwiftlyTokens.Spacing.xl * 2 + SwiftlyTokens.Spacing.lg)
        default:
            // Compact skip boxes at the 44 pt minimum (they are hit blind in the dark); the gap gives back the 8 so the row keeps its width.
            compact ? Transport(skipIcon: 24, playIcon: 36, skipBox: SwiftlyTokens.Size.controlHeight, playBox: 60, gap: 30)
                    : Transport(skipIcon: 30, playIcon: 48, skipBox: 46, playBox: 78, gap: 52)
        }
    }

    /// The number inside a skip arrow, as shares of the symbol's size: its font size, and how far it sits below the ring's middle
    /// (the arrow's tongue reaches into the ring from above, so the free room's middle lies lower).
    static let secondsShare: CGFloat = 0.36
    static let secondsDrop: CGFloat = 0.04

    /// Gap between the time, the scrubber and the remaining time.
    public static let timeGap: CGFloat = 14
    public static func timeGap(_ device: SwiftlyDevice) -> CGFloat { device == .tv ? SwiftlyTokens.TV.Spacing.md : timeGap }
    /// The time labels: the caption on touch and desktop, the tile title step at three metres.
    public static func timeToken(_ device: SwiftlyDevice) -> TypeToken {
        device == .tv ? TypeToken(size: SwiftlyTokens.TV.Metrics.tileFont, weight: .regular, tracking: 0,
                                  lineHeight: SwiftlyTokens.TV.Size.playerRowTv)
                      : (device == .phone ? SwiftlyTokens.TypeScale.captionStrong : SwiftlyTokens.TypeScale.captionDefault)
    }
    /// The time under the preview still.
    public static func previewTimeToken(_ device: SwiftlyDevice) -> TypeToken {
        device == .tv ? TypeToken(size: SwiftlyTokens.TV.Metrics.body, weight: .semibold, tracking: 0,
                                  lineHeight: SwiftlyTokens.TV.Metrics.body)
                      : SwiftlyTokens.TypeScale.labelGroup
    }
    /// Height of the row that holds the times and the scrubber.
    public static func rowHeight(_ device: SwiftlyDevice) -> CGFloat {
        device == .tv ? SwiftlyTokens.TV.Size.playerRowTv : SwiftlyTokens.Size.controlHeight
    }
    /// Chapters are separated by a gap as wide as a notch; no piece gets narrower than `minPiece`.
    public static let pieceGap: CGFloat = SwiftlyProgressTheme.notchWidth
    public static let minPiece: CGFloat = 8
    /// The preview box above the handle: width of the still, per device.
    public static func previewWidth(_ device: SwiftlyDevice) -> CGFloat {
        switch device {
        case .phone, .mac: 160
        case .pad: 200
        case .tv: 200 * SwiftlyTokens.TV.factor
        }
    }

    // A cold sheet must not move the time towards the edge and back when the still arrives.
    static func previewCenter(target: CGFloat, track: CGFloat, labelHalf: CGFloat, imageWidth: CGFloat,
                              hasTrickplay: Bool) -> CGFloat {
        let half = hasTrickplay ? imageWidth / 2 : max(labelHalf, 40)
        return min(max(target, half), max(track - half, half))
    }

    /// The next-episode card's pills.
    public static let pillHeight: CGFloat = 40
    public static let pillGlyphGap: CGFloat = 8
    /// The X of the skip pill, wide and high: as wide as its column in the pill, taller than the pill.
    public static let pillXTarget: CGFloat = SwiftlyTokens.Size.controlHeight
}

/// A text at a size no token names (the seconds inside a skip icon), in the app's typeface.
private struct SwiftlyPlayerSizedFont: ViewModifier {
    @Environment(\.swiftlyTypeface) private var typeface
    let size: CGFloat
    let weight: TypeWeight
    func body(content: Content) -> some View {
        content.font(typeface.font(TypeToken(size: Double(size), weight: weight, tracking: 0, lineHeight: Double(size))))
    }
}

// MARK: - Press

/// Press answers at once and lets go over the press spring; with Reduce Motion nothing scales.
private struct SwiftlyPlayerPress<S: Shape>: ButtonStyle {
    var shape: S?
    var scale: CGFloat = SwiftlyTokens.State.pressedScale
    var open = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .background {
                if let shape {
                    shape.fill(pressed ? SwiftlyTokens.Colors.surfaceSelected.color
                                       : (open ? SwiftlyTokens.Colors.ringProgress.color : .clear))
                }
            }
            .scaleEffect(SwiftlyMotion.pressScale(scale, pressed: pressed, reduceMotion: reduceMotion))
            .swiftlyMacLight(pressed: pressed)
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion),
                       value: pressed)
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.press, reduceMotion: reduceMotion), value: open)
    }
}

/// How the app hands out icons: the symbol's name and the point size it is drawn at.
public typealias SwiftlyPlayerIcon = (String, CGFloat) -> Image

// MARK: - Transport

public extension EnvironmentValues {
    /// Play and pause cross-fade (Swiftly Music). Off, the old symbol goes at once and the new one grows in (the Player).
    @Entry var swiftlyPlayerSoftSwap = false
}

/// One round button of the transport.
public struct SwiftlyPlayerTransportButton: View {
    private let icon: SwiftlyPlayerIcon
    private let symbol: String
    private let seconds: String?
    private let size: CGFloat
    private let box: CGFloat
    private let label: Text
    private let tick: Int
    private let swapQuickly: Bool
    private let pointer: Bool
    private let seeThrough: Bool
    private let ink: Color
    private let action: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyPlayerSoftSwap) private var softSwap
    @State private var hovers = false

    /// - `seeThrough`: the glyph is not drawn (the app's loader sits over the spot) but the button keeps its box and stays
    ///   tappable. It is drawn inside the button, never as an opacity around it: see the note at the accessibility modifiers.
    /// - `ink`: the glyph's colour (Music draws pure white on its coloured ground).
    /// - `seconds`: the number drawn inside a skip arrow (the icon itself has none).
    /// - `tick`: raised on every use; the symbol bounces once per change.
    /// - `swapQuickly`: play/pause flips at once, with the sound; the skip arrows push past each other.
    public init(symbol: String, seconds: String? = nil, size: CGFloat, box: CGFloat, label: Text, tick: Int = 0,
                swapQuickly: Bool = false, pointer: Bool = false, seeThrough: Bool = false, ink: Color = SwiftlyTokens.Colors.textPrimary.color, icon: @escaping SwiftlyPlayerIcon,
                action: @escaping () -> Void) {
        self.symbol = symbol
        self.seconds = seconds
        self.size = size
        self.box = box
        self.label = label
        self.tick = tick
        self.swapQuickly = swapQuickly
        self.pointer = pointer
        self.seeThrough = seeThrough
        self.ink = ink
        self.icon = icon
        self.action = action
    }

    /// With `swiftlyPlayerSoftSwap` play and pause both stand there and pass over into each other; otherwise the symbol is replaced.
    @ViewBuilder private var glyph: some View {
        if softSwap, swapQuickly {
            let plays = symbol == "play.fill"
            ZStack {
                icon("play.fill", size).opacity(plays ? 1 : 0).scaleEffect(plays || reduceMotion ? 1 : SwiftlyPlayerTheme.softSwapScale)
                icon("pause.fill", size).opacity(plays ? 0 : 1).scaleEffect(!plays || reduceMotion ? 1 : SwiftlyPlayerTheme.softSwapScale)
            }
            .animation(SwiftlyMotion.animation(.select, reduceMotion: reduceMotion), value: plays)
        } else {
            icon(symbol, size)
                // Without this SwiftUI crossfades the two symbols, which looks like a bug; with Reduce Motion it flips.
                .contentTransition(reduceMotion ? .identity
                                   : .symbolEffect(swapQuickly ? .replace.offUp : .replace.downUp))
        }
    }

    public var body: some View {
        Button(action: action) {
            glyph
                .font(.system(size: size, weight: .medium))
                .overlay {
                    if let seconds {
                        Text(seconds)
                            // Proportional digits: the tabular "1" pushed "10" apart and to the right of the ring's middle.
                            .modifier(SwiftlyPlayerSizedFont(size: size * SwiftlyPlayerTheme.secondsShare, weight: .bold))
                            .offset(y: size * SwiftlyPlayerTheme.secondsDrop)
                    }
                }
                .foregroundStyle(ink)
                .opacity(seeThrough ? 0 : 1)
                .symbolEffect(.bounce, options: .speed(1.7), value: reduceMotion ? 0 : tick)
                .frame(width: box, height: box)
                // Pointer: the glyph rises a little under the mouse; never with Reduce Motion.
                .scaleEffect(pointer && hovers && !reduceMotion ? SwiftlyTokens.State.playerHoverScale : 1)
                .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyPlayerPress<Circle>(shape: nil))
        .pointerHover { if pointer { hovers = $0 } }
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion), value: hovers)
        // One element with the button's own box in every state. At the end of the file (paused, the symbol swapped by
        // its content transition) the play button was listed as a container with the icon as its child and took the
        // whole screen as its frame (0, 0, 874, 402 on the landscape phone): a tap anywhere resolved onto it.
        // Nothing wraps this element from outside (no opacity, no full-screen frame): this button is the one place its
        // frame comes from. The full-screen frame of that kind came from the iPhone player wrapping the whole transport in
        // `.frame(maxWidth/maxHeight: .infinity)`; the transport now sits as an overlay with its own size (PlayerScreen).
        .accessibilityElement(children: .combine)
        .accessibilityLabel(label)
        .accessibilityIdentifier("control-\(symbol)")
    }
}

/// Back, play/pause, forward. Video only: a live channel has no transport (`mode == .live` draws nothing).
public struct SwiftlyPlayerTransport: View {
    private let mode: SwiftlyPlayerMode
    private let device: SwiftlyDevice
    private let compact: Bool
    private let gap: CGFloat?
    private let running: Bool
    /// The stream stalls: the play/pause spot gives way to the app's loader drawn over it (the button stays tappable).
    private let waiting: Bool
    private let backSymbol: String
    private let backSeconds: Int
    private let forwardSymbol: String
    private let forwardSeconds: Int
    private let tickBack: Int
    private let tickForward: Int
    private let labels: (back: Text, playing: Text, paused: Text, forward: Text)
    private let ink: Color
    private let icon: SwiftlyPlayerIcon
    private let onBack: () -> Void
    private let onToggle: () -> Void
    private let onForward: () -> Void

    /// - `backSymbol` / `forwardSymbol`: the arrow's symbol name and the seconds drawn in it (`nil` seconds when the
    ///   icon carries the number itself is decided by the app: pass the name it resolved).
    /// - `gap`: between the boxes, where buttons stand at the row's edges too; `nil` keeps the device's own.
    public init(mode: SwiftlyPlayerMode = .video, device: SwiftlyDevice = .current, compact: Bool, gap: CGFloat? = nil, running: Bool,
                waiting: Bool = false, backSymbol: String, backSeconds: Int, forwardSymbol: String, forwardSeconds: Int,
                tickBack: Int, tickForward: Int, labels: (back: Text, playing: Text, paused: Text, forward: Text),
                ink: Color = SwiftlyTokens.Colors.textPrimary.color, icon: @escaping SwiftlyPlayerIcon, onBack: @escaping () -> Void, onToggle: @escaping () -> Void,
                onForward: @escaping () -> Void) {
        self.mode = mode
        self.device = device
        self.compact = compact
        self.gap = gap
        self.running = running
        self.waiting = waiting
        self.backSymbol = backSymbol
        self.backSeconds = backSeconds
        self.forwardSymbol = forwardSymbol
        self.forwardSeconds = forwardSeconds
        self.tickBack = tickBack
        self.tickForward = tickForward
        self.labels = labels
        self.ink = ink
        self.icon = icon
        self.onBack = onBack
        self.onToggle = onToggle
        self.onForward = onForward
    }

    public var body: some View {
        if mode == .video {
            let m = SwiftlyPlayerTheme.transport(device, compact: compact)
            HStack(spacing: gap ?? m.gap) {
                SwiftlyPlayerTransportButton(symbol: backSymbol, seconds: backSeconds > 0 ? "\(backSeconds)" : nil,
                                             size: m.skipIcon, box: m.skipBox, label: labels.back, tick: tickBack,
                                             pointer: device == .mac, ink: ink, icon: icon, action: onBack)
                SwiftlyPlayerTransportButton(symbol: running ? "pause.fill" : "play.fill", size: m.playIcon, box: m.playBox,
                                             label: running ? labels.playing : labels.paused, swapQuickly: true,
                                             pointer: device == .mac, seeThrough: waiting, ink: ink, icon: icon, action: onToggle)
                SwiftlyPlayerTransportButton(symbol: forwardSymbol, seconds: forwardSeconds > 0 ? "\(forwardSeconds)" : nil,
                                             size: m.skipIcon, box: m.skipBox, label: labels.forward, tick: tickForward,
                                             pointer: device == .mac, ink: ink, icon: icon, action: onForward)
            }
        }
    }
}

// MARK: - Scrubber

/// A piece of the bar as a share of the runtime (0...1); chapters cut the bar into pieces.
public struct SwiftlyPlayerPiece: Sendable, Equatable {
    public let from: Double
    public let until: Double
    public init(from: Double, until: Double) {
        self.from = from
        self.until = until
    }

    /// Where the piece lies in points. The gap is taken half from each neighbour, so the middle of the gap sits on the
    /// chapter boundary; nothing is taken at the two ends.
    func frame(width: Double, gap: Double) -> (x: Double, width: Double) {
        let left = from > 0 ? gap / 2 : 0
        let right = until < 1 ? gap / 2 : 0
        let x = from * width + left
        return (x, max(until * width - right - x, 0))
    }
}

/// One capsule per piece; the piece under the handle rises while the bar is held. Without chapters it is one capsule
/// across the whole width.
private struct SwiftlyPlayerPieceMask: View {
    let shape: SwiftlyTimeSliderShape
    let pieces: [SwiftlyPlayerPiece]

    private var elevated: Int? {
        guard shape.raised, !pieces.isEmpty else { return nil }
        return pieces.lastIndex { $0.from <= Double(shape.share) } ?? 0
    }

    var body: some View {
        ZStack(alignment: .leading) {
            ForEach(pieces.indices, id: \.self) { i in
                let r = pieces[i].frame(width: Double(shape.width), gap: Double(shape.gap))
                Capsule()
                    .frame(width: CGFloat(r.width),
                           height: i == elevated ? shape.thick : shape.thin)
                    .offset(x: CGFloat(r.x))
            }
        }
        .frame(width: shape.width, alignment: .leading)
        // Only the heights move, not the bar underneath, or the fill would trail the finger on a chapter change.
        .animation(shape.animation, value: elevated)
    }
}

/// The scrubber of the video: 4 pt at rest, 6 pt and the handle in the accent while held, split into chapters.
/// Built on `SwiftlyTimeSlider`; the position is a binding that the drag writes into.
public struct SwiftlyPlayerScrubber: View {
    @Binding private var position: Double
    private let duration: Double
    private let notches: [CGFloat]
    private let hitTop: CGFloat
    private let accent: Color?
    private let hoverInk: Color?
    private let previewLift: CGFloat
    private let label: Text
    private let spokenValue: String
    private let pieces: (CGFloat) -> [SwiftlyPlayerPiece]
    private let snap: (Double, CGFloat) -> Double?
    private let onSnap: () -> Void
    private let onActive: (Bool) -> Void
    private let interaction: SwiftlyTimeSliderMode
    private let device: SwiftlyDevice
    private let previewFor: ((Double) -> SwiftlyPlayerPreview)?
    private let remote: SwiftlyRemoteState?

    /// - `interaction`: `.remote` on Apple TV: the app owns the input and passes `remote` (marker, buffered, focus).
    /// - `interaction`: `.touch` on a phone or pad; `.pointer` on the desktop, where the preview follows the mouse on
    ///   hover and `previewFor` (seconds in, the still, chapter and time out) draws it above the pointer.
    /// - `hoverInk`: colour of the played part under the pointer. `previewLift`: the preview stands this much higher, clear of
    ///   what lies over the scrubber.
    /// - `notches`: section boundaries as shares (without those at the two edges).
    /// - `pieces`: the chapter pieces for a bar width (the app drops cuts that are too close).
    /// - `snap`: raw seconds and bar width in, the mark it snaps to out.
    /// - `onActive`: `true` on touch, `false` on release (the app seeks then).
    public init(position: Binding<Double>, duration: Double, notches: [CGFloat], hitTop: CGFloat, accent: Color? = nil,
                hoverInk: Color? = nil, previewLift: CGFloat = 0,
                label: Text, spokenValue: String, pieces: @escaping (CGFloat) -> [SwiftlyPlayerPiece],
                snap: @escaping (Double, CGFloat) -> Double?, onSnap: @escaping () -> Void = {},
                onActive: @escaping (Bool) -> Void, interaction: SwiftlyTimeSliderMode = .touch,
                device: SwiftlyDevice = .current, previewFor: ((Double) -> SwiftlyPlayerPreview)? = nil,
                remote: SwiftlyRemoteState? = nil) {
        self.remote = remote
        self.interaction = interaction
        self.device = device
        self.previewFor = previewFor
        _position = position
        self.duration = duration
        self.notches = notches
        self.hitTop = hitTop
        self.accent = accent
        self.hoverInk = hoverInk
        self.previewLift = previewLift
        self.label = label
        self.spokenValue = spokenValue
        self.pieces = pieces
        self.snap = snap
        self.onSnap = onSnap
        self.onActive = onActive
    }

    public var body: some View {
        SwiftlyTimeSlider(position: position, duration: duration, mode: interaction, notches: notches,
                          height: SwiftlyPlayerTheme.rowHeight(device), hitTop: hitTop, accent: accent, hoverInk: hoverInk,
                          label: label, spokenValue: spokenValue,
                          mask: { shape in SwiftlyPlayerPieceMask(shape: shape, pieces: pieces(shape.width)) },
                          snap: snap, onSnap: onSnap, onActive: onActive,
                          onScrub: { position = $0 }, onCommit: { position = $0 },
                          preview: { share in
                              if let previewFor {
                                  SwiftlyPlayerPreviewBox(device: device, share: Double(share),
                                                          content: previewFor(Double(share) * duration))
                                      .offset(y: -previewLift)
                              }
                          })
        .remote(remote ?? SwiftlyRemoteState(marker: nil, focused: false))
    }
}

/// Elapsed time, scrubber and remaining time in one row, with the preview above the handle while it is held.
public struct SwiftlyPlayerTimeRow<Scrubber: View, Remaining: View>: View {
    private let device: SwiftlyDevice
    private let elapsed: String
    private let remaining: Remaining
    private let held: Bool
    private let share: Double
    private let previewImage: CGImage?
    private let hasTrickplay: Bool
    private let chapterName: String
    private let previewTime: String
    private let scrubber: Scrubber
    private let sign: AnyView?
    private let signShown: Bool
    private let elapsedReserve: String
    private let remainingReserve: String

    /// - `elapsedReserve` / `remainingReserve`: the widest text each time can take (digits as 8). Their width is kept
    ///   once, so the scrubber does not shrink when "9:59" turns "10:00".
    /// - `sign`: a sign between the elapsed time and the bar (the pause icon on Apple TV). It has its room in every state,
    ///   and `signShown` only fades it: times and bar stand still. Not left of the time: that is outside the TV safe area.
    public init(device: SwiftlyDevice = .current, elapsed: String, held: Bool, share: Double, previewImage: CGImage?,
                hasTrickplay: Bool = false, chapterName: String, previewTime: String, sign: AnyView? = nil, signShown: Bool = false,
                elapsedReserve: String = "", remainingReserve: String = "",
                @ViewBuilder remaining: () -> Remaining, @ViewBuilder scrubber: () -> Scrubber) {
        self.sign = sign
        self.signShown = signShown
        self.elapsedReserve = elapsedReserve
        self.remainingReserve = remainingReserve
        self.device = device
        self.elapsed = elapsed
        self.held = held
        self.share = share
        self.previewImage = previewImage
        self.hasTrickplay = hasTrickplay
        self.chapterName = chapterName
        self.previewTime = previewTime
        self.remaining = remaining()
        self.scrubber = scrubber()
    }

    public var body: some View {
        HStack(spacing: SwiftlyPlayerTheme.timeGap(device)) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                // The slider already speaks both times to VoiceOver; read as digits they would be said twice.
                ZStack(alignment: .leading) {
                    Text(verbatim: elapsedReserve).hidden()
                    Text(verbatim: elapsed)
                }
                .lineLimit(1).fixedSize(horizontal: true, vertical: false).accessibilityHidden(true)
                if let sign {
                    sign.fixedSize().opacity(signShown ? 1 : 0).accessibilityHidden(true)
                        .swiftlyAnimation(SwiftlyMotion.select, value: signShown)
                }
            }
            scrubber.overlay(alignment: .topLeading) { if held { previewBox } }
            ZStack(alignment: .trailing) {
                Text(verbatim: remainingReserve).hidden()
                remaining
            }
            .lineLimit(1).fixedSize(horizontal: true, vertical: false)
        }
        .partText(SwiftlyPlayerTheme.timeToken(device))
        .monospacedDigit()
        // Elapsed and remaining time sit on the scrim over the picture, in the full text colour: they are the reason
        // one looks here.
        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
    }

    private var previewBox: some View {
        SwiftlyPlayerPreviewBox(device: device, share: share,
                                content: SwiftlyPlayerPreview(image: previewImage, chapterName: chapterName, time: previewTime),
                                hasTrickplay: hasTrickplay)
    }
}

/// What the preview above the handle shows: the still (if the server has trickplay), the chapter and the time.
public struct SwiftlyPlayerPreview {
    public let image: CGImage?
    public let chapterName: String
    public let time: String
    public init(image: CGImage?, chapterName: String, time: String) {
        self.image = image
        self.chapterName = chapterName
        self.time = time
    }
}

/// The preview above the handle: the still, below it the chapter and the time. Without trickplay only the time, no
/// empty box. Placed in a frame as wide as the scrubber, bottom edge just above it.
public struct SwiftlyPlayerPreviewBox: View {
    private let device: SwiftlyDevice
    private let share: Double
    private let content: SwiftlyPlayerPreview
    private let hasTrickplay: Bool
    @State private var boxWidth: CGFloat = 0

    public init(device: SwiftlyDevice, share: Double, content: SwiftlyPlayerPreview, hasTrickplay: Bool = false) {
        self.hasTrickplay = hasTrickplay
        self.device = device
        self.share = share
        self.content = content
    }

    public var body: some View {
        let previewImage = content.image, chapterName = content.chapterName, previewTime = content.time
        GeometryReader { g in
            let width = SwiftlyPlayerTheme.previewWidth(device)
            let height = width * 9 / 16
            let x = SwiftlyPlayerTheme.previewCenter(target: g.size.width * share, track: g.size.width,
                labelHalf: chapterName.isEmpty ? 40 : boxWidth / 2, imageWidth: width,
                hasTrickplay: hasTrickplay || previewImage != nil)
            let line = SwiftlyPlayerTheme.timeToken(device).size
            VStack(spacing: SwiftlyTokens.Spacing.xs + 2) {
                if let previewImage {
                    Image(decorative: previewImage, scale: 1)
                        .resizable()
                        .aspectRatio(contentMode: .fill)
                        .frame(width: width, height: height)
                        .clipShape(RoundedRectangle(cornerRadius: SwiftlyCorner.control, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: SwiftlyCorner.control, style: .continuous)
                            .strokeBorder(SwiftlyTokens.Colors.glassEdge.color, lineWidth: 1))
                }
                HStack(spacing: SwiftlyTokens.Spacing.xs + 2) {
                    if !chapterName.isEmpty {
                        Text(verbatim: chapterName).lineLimit(1).truncationMode(.tail)
                    }
                    Text(verbatim: previewTime)
                        .partText(SwiftlyPlayerTheme.previewTimeToken(device))
                        .monospacedDigit()
                        .layoutPriority(1)
                }
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                // Its own surface: no scrim lies here, and over a white still bare text would not be readable.
                .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                .padding(.vertical, SwiftlyTokens.Size.playerLabelPadV)
                .background(Capsule().fill(SwiftlyTokens.Colors.playerLabelSurface.color))
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { boxWidth = $0 }
            .frame(maxWidth: width)
            .fixedSize(horizontal: false, vertical: true)
            // Bottom edge just above the hit area; the bar sits in its middle.
            .position(x: x, y: -((previewImage == nil ? 0 : height + 6) + line + 6) / 2 - 2)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
/// The live variant of the time row: the programme's start, how far it is, and when it ends. No timeline to grab.
public struct SwiftlyPlayerLiveRow: View {
    private let start: String
    private let share: Double
    private let end: Text?
    private let after: String?
    private let barHeight: CGFloat
    private let spoken: String
    private let device: SwiftlyDevice
    private let startReserve: String
    private let endReserve: String

    /// - `startReserve` / `endReserve`: the room the film player keeps for its two times, so the live bar is exactly as long.
    public init(start: String, share: Double, end: Text?, after: String?, barHeight: CGFloat, spoken: String,
                device: SwiftlyDevice = .current, startReserve: String = "", endReserve: String = "") {
        self.startReserve = startReserve
        self.endReserve = endReserve
        self.device = device
        self.barHeight = barHeight
        self.start = start
        self.share = share
        self.end = end
        self.after = after
        self.spoken = spoken
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: device == .tv ? SwiftlyTokens.TV.Spacing.sm : SwiftlyTokens.Spacing.sm + 2) {
            if let after {
                Text(verbatim: after).partText(SwiftlyPlayerTheme.timeToken(device)).lineLimit(1)
                    .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
            }
            HStack(spacing: SwiftlyPlayerTheme.timeGap(device)) {
                // Times are numbers people compare: never wrapped, never cut ("10:00:00" and "-100:00:00" keep their room),
                // the bar between them gives way instead.
                ZStack(alignment: .leading) { Text(verbatim: startReserve).hidden(); Text(verbatim: start) }
                    .fixedSize(horizontal: true, vertical: false)
                SwiftlyProgress(share, mode: .bar)
                if let end {
                    ZStack(alignment: .trailing) { Text(verbatim: endReserve).hidden(); end }
                        .fixedSize(horizontal: true, vertical: false)
                }
            }
            .lineLimit(1)
            .partText(SwiftlyPlayerTheme.timeToken(device))
            .monospacedDigit()
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .frame(height: barHeight)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
    }
}

// MARK: - Glass capsule

/// One symbol of the capsule: a half (44 x 40) or the circle of the X (40 x 40).
public struct SwiftlyPlayerGlyphButton: View {
    public enum Form: Sendable { case half, circle }

    private let symbol: String
    private let label: Text
    private let form: Form
    private let optical: CGFloat
    private let open: Bool
    private let ink: Color?
    private let icon: SwiftlyPlayerIcon
    private let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    /// - `optical`: scale per glyph so different symbols look equally big (the stroke stays).
    /// - `ink`: another colour of the glyph; `nil`: white on glass.
    public init(symbol: String, label: Text, form: Form, optical: CGFloat = 1, open: Bool = false,
                ink: Color? = nil, icon: @escaping SwiftlyPlayerIcon, action: @escaping () -> Void) {
        self.symbol = symbol
        self.label = label
        self.form = form
        self.optical = optical
        self.open = open
        self.ink = ink
        self.icon = icon
        self.action = action
    }

    public var body: some View {
        let side = SwiftlyTokens.Size.playerGlass
        let glyph = SwiftlyPlayerTheme.capsuleGlyph
        Button(action: action) {
            icon(symbol, glyph)
                .font(.system(size: glyph, weight: .medium))
                .foregroundStyle(ink ?? SwiftlyTokens.Colors.textOnGlass.color)
                .scaleEffect(optical)
                .frame(width: glyph, height: glyph)
                .frame(width: form == .half ? SwiftlyPlayerTheme.capsuleHalfWidth : side, height: side)
                .contentShape(Rectangle().inset(by: -SwiftlyPlayerTheme.glyphReach))
        }
        .buttonStyle(SwiftlyPlayerPress(shape: RoundedRectangle(cornerRadius: side / 2, style: .continuous),
                                        scale: SwiftlyTokens.State.pressedGlass, open: open))
        .opacity(enabled ? 1 : 0.35)
        .accessibilityLabel(label)
    }
}

/// **A glass circle of the player that carries a system menu** (hand over / AirPlay): the disc of the X beside it, with
/// its press driven from outside (the menu's own UIKit button reports its highlight through `pressed`). The app draws
/// the glyph and lays the menu carrier on top.
public struct SwiftlyPlayerMenuDisc<Glyph: View, Carrier: View>: View {
    private let reduceMotion: Bool
    private let glyph: Glyph
    private let carrier: (Binding<Bool>) -> Carrier
    @State private var pressed = false

    public init(reduceMotion: Bool, @ViewBuilder glyph: () -> Glyph,
                @ViewBuilder carrier: @escaping (Binding<Bool>) -> Carrier) {
        self.reduceMotion = reduceMotion
        self.glyph = glyph()
        self.carrier = carrier
    }

    public var body: some View {
        glyph
            .frame(width: SwiftlyTokens.Size.playerGlass, height: SwiftlyTokens.Size.playerGlass)
            .swiftlyGlass(.knopf, in: Circle())
            // The X's press: same scale and timing.
            .scaleEffect(SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedScale, pressed: pressed, reduceMotion: reduceMotion))
            .animation(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, value: pressed)
            .overlay { carrier($pressed) }
    }
}

/// The X of the player, once: a glass circle with the X glyph.
public struct SwiftlyPlayerCloseButton: View {
    private let label: Text
    private let icon: SwiftlyPlayerIcon
    private let action: () -> Void

    public init(label: Text, icon: @escaping SwiftlyPlayerIcon, action: @escaping () -> Void) {
        self.label = label
        self.icon = icon
        self.action = action
    }

    public var body: some View {
        // The one X of player and menus (`SwiftlyCloseButton`): same glyph, glass and press everywhere.
        SwiftlyCloseButton(label: label, icon: icon, action: action)
    }
}

/// The glass capsule around a row of glyph buttons (`SwiftlyPlayerGlyphButton(form: .half)`), without the X: inside the rail,
/// the Player's own.
public struct SwiftlyPlayerCapsule<Content: View>: View {
    private let content: Content

    public init(@ViewBuilder content: () -> Content) { self.content = content() }

    public var body: some View {
        HStack(spacing: 0) { content }
            .swiftlyGlass(.knopf, in: Capsule())
    }
}

/// The capsule with its glyph buttons and the X beside it. The app fills the capsule (`content`), so the buttons it has
/// (episodes, subtitles, settings, hand over) can change without changing the part; `capsule` reports its frame for the
/// menus that hang from it.
public struct SwiftlyPlayerRail<Content: View>: View {
    private let close: SwiftlyPlayerCloseButton
    private let capsuleFrame: (CGRect) -> Void
    private let content: Content

    public init(close: SwiftlyPlayerCloseButton, capsuleFrame: @escaping (CGRect) -> Void = { _ in },
                @ViewBuilder content: () -> Content) {
        self.close = close
        self.capsuleFrame = capsuleFrame
        self.content = content()
    }

    public var body: some View {
        HStack(spacing: SwiftlyPlayerTheme.railGap) {
            SwiftlyPlayerCapsule { content }
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { capsuleFrame($0) }
            close
        }
        .frame(height: SwiftlyTokens.Size.playerGlass)
    }
}

// MARK: - Skip pill

/// "Skip intro" / "Skip recap": a glass pill in the row's fixed slot (v2 `.pill.sk`). It lights up from left to right as its own
/// time display: a second copy of the content lies on top, white at .92 with dark ink, cut off on the right by what has not
/// run yet. No line under it. Reduce Motion: no sweep, the pill stays glass. Glass only through `swiftlyGlass`.
public struct SwiftlyPlayerSkipPill: View {
    private let label: String
    private let symbol: String
    private let fill: ((Date) -> Double)?
    private let startsIn: Text?
    private let dismissLabel: Text
    private let icon: SwiftlyPlayerIcon
    private let action: () -> Void
    private let dismiss: (() -> Void)?
    @State private var dismissPressed = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// - `fill`: how much of the display time has run at a date (0...1); `nil` without a clock (the pill is then plain glass).
    /// - `startsIn`: what VoiceOver says while the clock runs; `nil` while the pill only waits for a tap (no automatic skip).
    /// - `dismiss`: the X at the right end, which closes the offer and skips nothing; `nil` without one.
    public init(label: String, symbol: String = "forward.end.fill", fill: ((Date) -> Double)? = nil, startsIn: Text?,
                dismissLabel: Text = Text(verbatim: ""),
                icon: @escaping SwiftlyPlayerIcon, action: @escaping () -> Void, dismiss: (() -> Void)? = nil) {
        self.label = label; self.symbol = symbol; self.fill = fill; self.startsIn = startsIn
        self.dismissLabel = dismissLabel; self.icon = icon; self.action = action; self.dismiss = dismiss
    }

    private var compact: Bool {
        #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .phone
        #else
        false
        #endif
    }

    /// The pill's content once, in the given ink (the glass copy and the lit copy are the same layout).
    private func content(ink: Color) -> some View {
        let glyph = compact ? SwiftlyPending.playerPillGlyph : SwiftlyTokens.Size.playerGlyph
        let height = compact ? SwiftlyPending.playerPillHeight : SwiftlyTokens.Size.playerGlass
        let trail = compact ? SwiftlyTokens.Size.playerPillTrailCompact : SwiftlyTokens.Size.playerPillTrail
        let cross = SwiftlyTokens.TypeScale.labelIndex.size
        return HStack(spacing: 0) {
            HStack(spacing: SwiftlyPending.playerControlGap) {
                icon(symbol, glyph)
                    .font(.system(size: glyph, weight: .medium))
                    .frame(width: glyph, height: glyph)
                Text(verbatim: label)
                    .partFont(SwiftlyTokens.TypeScale.labelChip)
                    .lineLimit(1)
            }
            .padding(.leading, compact ? SwiftlyTokens.Size.playerPillLeadCompact : SwiftlyTokens.Size.playerPillLead)
            .padding(.trailing, dismiss == nil ? trail : 0)
            // The X is drawn in both copies, so the light passes over it like over the words; its button lies on top (`body`).
            if dismiss != nil {
                icon("xmark", cross)
                    .font(.system(size: cross, weight: .bold))
                    .frame(width: SwiftlyPlayerTheme.pillXTarget)
            }
        }
        .foregroundStyle(ink)
        .frame(height: height)
    }

    public var body: some View {
        Button(action: action) {
            ZStack(alignment: .leading) {
                content(ink: SwiftlyTokens.Colors.textOnGlass.color)
                if let fill {
                    content(ink: SwiftlyPending.playerNextPillInk.color)
                        .background(SwiftlyPending.playerSkipLit.color, in: Capsule())
                        .mask {
                            // Reduce Motion: no sweep, but the fill still shows how far the time has run, in quarters.
                            if reduceMotion { SteppedSkipFill(fill: fill, color: .black) } else { SkipPillFill(fill: fill, color: .black) }
                        }
                        .accessibilityHidden(true)
                }
            }
            .contentShape(Capsule())
        }
        .buttonStyle(SkipGlassPress(held: dismissPressed))
        .swiftlyFixedHeightType()
        .accessibilityLabel(Text(verbatim: label))
        .accessibilityValue(fill != nil ? (startsIn ?? Text(verbatim: "")) : Text(verbatim: ""))
        .accessibilityIdentifier("player.skipPill")
        .overlay(alignment: .trailing) {
            if let dismiss {
                Button(action: dismiss) {
                    Color.clear
                        .frame(width: SwiftlyPlayerTheme.pillXTarget, height: SwiftlyPlayerTheme.pillXTarget)
                        .contentShape(Rectangle())
                }
                .buttonStyle(SkipDismissPress(pressed: $dismissPressed))
                .accessibilityLabel(dismissLabel)
            }
        }
    }
}

/// Tells the pill that its X is pressed and draws nothing itself: both buttons press the one glass.
private struct SkipDismissPress: ButtonStyle {
    let pressed: Binding<Bool>
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.onChange(of: configuration.isPressed) { _, down in pressed.wrappedValue = down }
    }
}

/// The press of the one glass (same as the row's pills).
private struct SkipGlassPress: ButtonStyle {
    /// The X of the pill is pressed.
    var held = false
    func makeBody(configuration: Configuration) -> some View {
        let down = configuration.isPressed || held
        configuration.label
            .swiftlyGlass(.knopf, in: Capsule(), pressed: down)
            .animation(down ? SwiftlyMotion.instant : SwiftlyMotion.press, value: down)
    }
}

/// The same fill for Reduce Motion: no animation, it jumps in quarters twice a second (a countdown never starts unannounced).
struct SteppedSkipFill: View {
    let fill: (Date) -> Double
    let color: Color

    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.5)) { context in
            let share = (min(max(fill(context.date), 0), 1) * 4).rounded(.down) / 4
            Rectangle().fill(color)
                .scaleEffect(x: share, y: 1, anchor: .leading)
        }
    }
}

/// The countdown fill as one Core Animation: a full-width rectangle whose x scale runs linearly from the current share to 1.
/// `fill` is probed (not observed) for the share now and its speed; the animation restarts only when the clock starts or
/// stops, so the parent's tick rebuilds cost nothing here. Paused: holds the exact share. Resumed: continues from it.
struct SkipPillFill: View {
    let fill: (Date) -> Double
    let color: Color
    @State private var scale: CGFloat = 0

    private struct Phase: Hashable {
        var running: Bool
        /// The held share while stopped; 0 while running (the animation owns the value then).
        var held: Double
    }

    /// Share now, and its speed in share per second (0 when the clock is stopped or full).
    private func probe() -> (share: Double, speed: Double) {
        let now = Date()
        let step = 0.05
        let a = fill(now), b = fill(now.addingTimeInterval(step))
        return (a, max(b - a, 0) / step)
    }

    private var phase: Phase {
        let p = probe()
        return p.speed > 0.0001 ? Phase(running: true, held: 0) : Phase(running: false, held: (p.share * 1000).rounded() / 1000)
    }

    private func sync(_ phase: Phase) {
        let p = probe()
        var still = Transaction()
        still.disablesAnimations = true
        withTransaction(still) { scale = CGFloat(p.share) }
        guard phase.running, p.speed > 0 else { return }
        withAnimation(SwiftlyMotion.follow(seconds: (1 - p.share) / p.speed)) { scale = 1 }
    }

    var body: some View {
        Rectangle().fill(color)
            .scaleEffect(x: scale, y: 1, anchor: .leading)
            .onChange(of: phase, initial: true) { _, new in sync(new) }
    }
}

// MARK: - Layer pick row

/// One line of a player layer (tracks, picture, sleep timer, together): a glyph column, then the name, drawn over the
/// dark picture ground. `.pick(selected:)` is a button whose check column carries the check when chosen; `.participant`
/// is information only, a person in the glyph column. Chosen is a tone, never a weight, so a long name truncates the
/// same before and after a tap. The app passes its player colours (`title` for the chosen, `quiet` for the rest).
public struct SwiftlyPlayerPickRow: View {
    public enum Mode: Sendable, Equatable {
        case pick(selected: Bool)
        case participant
    }
    private let mode: Mode
    private let text: String
    private let title: Color
    private let quiet: Color
    private let glyphSize: CGFloat
    private let inset: CGFloat
    private let icon: SwiftlyPlayerIcon
    private let action: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// - `glyphSize`: the glyph's point size for the device; `inset`: the text edge the layer's heading and rows share.
    public init(_ mode: Mode, text: String, title: Color, quiet: Color, glyphSize: CGFloat, inset: CGFloat,
                icon: @escaping SwiftlyPlayerIcon, action: @escaping () -> Void = {}) {
        self.mode = mode
        self.text = text
        self.title = title
        self.quiet = quiet
        self.glyphSize = glyphSize
        self.inset = inset
        self.icon = icon
        self.action = action
    }

    public var body: some View {
        switch mode {
        case .pick(let selected):
            Button(action: action) {
                line(glyph: "checkmark", glyphShown: selected, glyphColor: nil, weight: .semibold, color: selected ? title : quiet)
                    .animation(SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion), value: selected)
            }
            .buttonStyle(SwiftlyWashPressStyle())
            .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.field, style: .continuous))
            .accessibilityAddTraits(selected ? .isSelected : [])
        case .participant:
            line(glyph: "person.fill", glyphShown: true, glyphColor: title, weight: .regular, color: quiet)
                .accessibilityElement(children: .combine)
        }
    }

    private func line(glyph: String, glyphShown: Bool, glyphColor: Color?, weight: Font.Weight, color: Color) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            icon(glyph, glyphSize)
                .font(.system(size: glyphSize, weight: weight))
                .foregroundStyle(glyphColor ?? color)
                .opacity(glyphShown ? 1 : 0)
                .frame(width: SwiftlyPlayerTheme.pickGlyphColumn)
                .accessibilityHidden(glyphColor == nil)
            // Names come from the file or the server: verbatim, never looked up.
            Text(verbatim: text)
                .lineLimit(1)
                .truncationMode(.tail)
        }
        .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelRowTitle))
        .foregroundStyle(color)
        .padding(.horizontal, inset)
        .padding(.vertical, SwiftlyTokens.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
    }
}
