import SwiftUI

/// The switch's size: touch (iPhone, iPad), the Mac's pointer, the Apple TV set.
struct SwiftlySwitchMetrics {
    let size: SwiftlyRowSize
    init(_ size: SwiftlyRowSize) { self.size = size }

    var track: CGSize {
        switch size {
        case .phone, .pad: CGSize(width: SwiftlyTokens.Size.switchWidth, height: SwiftlyTokens.Size.switchHeight)
        case .mac: SwiftlyPartsTheme.switchMac
        case .window: SwiftlyWindowMetric.switchTrack
        case .tv: SwiftlyPartsTheme.switchTV
        }
    }
    var knob: CGFloat {
        switch size {
        case .phone, .pad: SwiftlyTokens.Size.switchKnob
        case .mac: SwiftlyPartsTheme.switchKnobMac
        case .window: SwiftlyWindowMetric.switchKnob
        case .tv: SwiftlyPartsTheme.switchKnobTV
        }
    }
    /// Gap between knob and track edge.
    var inset: CGFloat {
        switch size {
        case .phone, .pad, .window: (track.height - knob) / 2
        case .mac: SwiftlyPartsTheme.switchInsetMac
        case .tv: SwiftlyPartsTheme.switchInsetTV
        }
    }
}

/// The picture of a switch: track and knob, no tap of its own. A row is what is pressed; it shows its state with this.
public struct SwiftlySwitchGlyph: View {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.swiftlyRowsActive) private var active
    @Environment(\.isFocused) private var focused
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let isOn: Bool
    private let onFill: Color
    private let givenSize: SwiftlyRowSize
    @Environment(\.swiftlyRowSize) private var placeSize
    private var size: SwiftlyRowSize { placeSize ?? givenSize }

    public init(isOn: Bool, onFill: Color, size: SwiftlyRowSize = .platform) {
        self.isOn = isOn
        self.onFill = onFill
        self.givenSize = size
    }

    private var metrics: SwiftlySwitchMetrics { SwiftlySwitchMetrics(size) }
    /// Locked, as opposed to a column that is only not entered yet (Apple TV).
    private var locked: Bool { !enabled && active }

    private var track: Color {
        if size == .tv {
            if locked {
                return isOn ? onFill.opacity(SwiftlyPartsTheme.switchLockedOn) : SwiftlyTokens.Colors.controlSwitchOff.color
            }
            if isOn { return onFill }
            return focused ? SwiftlyTokens.Colors.textOnAccent.color.opacity(SwiftlyPartsTheme.switchOffOnFocusTV)
                           : SwiftlyTokens.Colors.controlSwitchOff.color
        }
        return SwiftlySwitch.trackFill(isOn: isOn, enabled: enabled)?.color ?? onFill
    }

    private var knob: Color {
        locked ? SwiftlyPartsTheme.knobFill.opacity(size == .tv ? SwiftlyPartsTheme.switchLockedKnob : 1)
               : SwiftlyPartsTheme.knobFill
    }

    public var body: some View {
        ZStack(alignment: isOn ? .trailing : .leading) {
            Capsule().fill(track).frame(width: metrics.track.width, height: metrics.track.height)
            Circle()
                .fill(size != .tv && locked ? SwiftlyTokens.Colors.textTertiary.color : knob)
                .frame(width: metrics.knob, height: metrics.knob)
                .shadow(color: SwiftlyTokens.Shadows.knob.color.color, radius: size == .tv ? 0 : SwiftlyTokens.Shadows.knob.blur / 2,
                        y: size == .tv ? 0 : SwiftlyTokens.Shadows.knob.y)
                .padding(.horizontal, metrics.inset)
        }
        .frame(width: metrics.track.width, height: metrics.track.height)
        // The knob settles without overshoot, as the system switch does (a bounce read as playful).
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion), value: isOn)
        .accessibilityHidden(true)
    }
}

/// Own switch instead of `Toggle`: flat, the knob springs with the package's pop motion. Model-free: a binding, the on
/// colour (follows the user's look), a label for VoiceOver, an optional tick for the haptic. Alone it is a button; in a
/// row the row is the button and shows `SwiftlySwitchGlyph`.
public struct SwiftlySwitch: View {
    @Environment(\.isEnabled) private var enabled
    @Binding private var isOn: Bool
    private let onFill: Color
    private let label: Text
    private let size: SwiftlyRowSize
    private let tick: (() -> Void)?

    public init(isOn: Binding<Bool>, onFill: Color, label: Text, size: SwiftlyRowSize = .platform, tick: (() -> Void)? = nil) {
        _isOn = isOn
        self.onFill = onFill
        self.label = label
        self.size = size
        self.tick = tick
    }

    // Pure rules (the touch switch).
    static let trackWidth = SwiftlyTokens.Size.switchWidth
    static let trackHeight = SwiftlyTokens.Size.switchHeight
    static let knob = SwiftlyTokens.Size.switchKnob
    /// Gap between knob and track edge.
    static var inset: CGFloat { (trackHeight - knob) / 2 }
    /// Distance the knob travels between off and on.
    static var travel: CGFloat { trackWidth - knob - 2 * inset }
    static func trackFill(isOn: Bool, enabled: Bool) -> ColorToken? {
        isOn ? (enabled ? nil : SwiftlyTokens.Colors.surfaceControl) : SwiftlyTokens.Colors.controlSwitchOff
    }

    public var body: some View {
        Button {
            tick?()
            isOn.toggle()
        } label: {
            SwiftlySwitchGlyph(isOn: isOn, onFill: onFill, size: size)
                // The hit area takes the height of the row instead of inflating it.
                .frame(maxHeight: .infinity)
                .contentShape(Rectangle())
        }
        // `.plain` on purpose: the knob is the response; the pill must not shrink.
        .buttonStyle(.plain)
        .accessibilityRepresentation { Toggle(isOn: $isOn) { label } }
    }
}
