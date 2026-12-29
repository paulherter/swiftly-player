import SwiftUI

/// Values the segmented control needs that no design token names yet.
public enum SwiftlySegmentedTheme {
    /// The pointer's segment: 24 tall inside a 2 pt inset.
    public static let macHeight: CGFloat = 24
    public static let macInset: CGFloat = 2
    /// Apple TV: padding of the strip around its cells, and the gap between cells.
    public static let tvInset: CGFloat = 6
    public static let tvHeight: CGFloat = SwiftlyChipTheme.tvHeight
}

/// Segmented control: the light surface glides to the chosen segment. One part for the finger, the pointer and the
/// remote. Model-free: items (id and a ready label), the chosen id and a closure.
///
/// - Phone and pad: segments are at least 44 pt tall to touch, a selection tick on iOS.
/// - Mac: 24 pt segments with a fixed width, the pointer lights one, the arrow keys step through.
/// - TV: every cell takes focus on its own (white while focused), the chosen one rests on a lighter surface.
public struct SwiftlySegmented<ID: Hashable>: View {
    public struct Item {
        public let id: ID
        public let label: AnyView
        /// What VoiceOver says besides the group ("Size, Large"): needed when the label is a glyph.
        public let name: String?
        public init(id: ID, label: Text) {
            self.id = id
            self.label = AnyView(label)
            self.name = nil
        }
        public init<Label: View>(id: ID, name: String, @ViewBuilder label: () -> Label) {
            self.id = id
            self.label = AnyView(label())
            self.name = name
        }
    }

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Namespace private var glide
    @State private var hovered: ID?
    @FocusState private var keyboardFocus: Bool
    private let items: [Item]
    private let selection: ID
    private let segmentHeight: CGFloat
    private let device: SwiftlyDevice
    private let group: String?
    private let segmentWidth: CGFloat?
    private let fit: Bool
    private let onCard: Bool
    private let round: Bool
    private let onPicture: Bool
    private let wrap: (ID, AnyView) -> AnyView
    private let onSelect: (ID) -> Void

    /// - `group`: the spoken name of the whole control; each segment says "group, name".
    /// - `segmentWidth`: every segment this wide (glyph labels, the Mac); `nil` shares the width.
    /// - `fit`: every segment as wide as its own label (a long label next to short ones, in a row without room for equal shares).
    /// - `onCard`: the control lies on a card that is itself grey, so it steps one surface up.
    /// - `round`: track and thumb in the chips' capsule shape (phone, iPad) instead of the menu-row corner.
    /// - `onPicture`: the glass lies on a picture (the music player); the track is the mini player's glass, the thumb a shade lighter.
    /// - `wrap`: wraps each segment (the TV menu hangs its focus tag on it).
    public init(items: [Item], selection: ID, device: SwiftlyDevice = .current,
                segmentHeight: CGFloat = SwiftlyTokens.Size.segment - 2 * SwiftlyPartsTheme.segmentInset,
                group: String? = nil, segmentWidth: CGFloat? = nil, fit: Bool = false, onCard: Bool = false, round: Bool = false, onPicture: Bool = false,
                wrap: @escaping (ID, AnyView) -> AnyView = { $1 }, onSelect: @escaping (ID) -> Void) {
        self.items = items
        self.selection = selection
        self.device = device
        self.segmentHeight = segmentHeight
        self.group = group
        self.segmentWidth = segmentWidth
        self.fit = fit
        self.onCard = onCard
        self.round = round
        self.onPicture = onPicture
        self.wrap = wrap
        self.onSelect = onSelect
    }

    static var inset: CGFloat { SwiftlyPartsTheme.segmentInset }
    /// A segment is never shorter than the smallest touch target minus the padding around it (44 pt in all).
    static func tapHeight(_ requested: CGFloat) -> CGFloat { max(requested, SwiftlyPartsTheme.minTarget - 2 * inset) }

    private var rowInset: CGFloat {
        switch device {
        case .phone, .pad: Self.inset
        case .mac: SwiftlySegmentedTheme.macInset
        case .tv: SwiftlySegmentedTheme.tvInset
        }
    }
    private var cellHeight: CGFloat {
        switch device {
        case .phone, .pad: Self.tapHeight(segmentHeight)
        case .mac: SwiftlySegmentedTheme.macHeight
        case .tv: SwiftlySegmentedTheme.tvHeight
        }
    }
    private var capsule: Bool { round && (device == .phone || device == .pad) }
    private var trackShape: AnyShape { capsule ? AnyShape(Capsule()) : AnyShape(RoundedRectangle(cornerRadius: trackRadius, style: .continuous)) }
    private var trackRadius: CGFloat { device == .tv ? SwiftlyTokens.Radius.tileWide : SwiftlyTokens.Radius.menuRow }
    private var thumbRadius: CGFloat { device == .tv ? SwiftlyTokens.Radius.menu : SwiftlyTokens.Radius.segmentInner }
    private var trackFill: Color {
        if device == .tv { return SwiftlyTokens.Colors.surfaceTranslucent.color }
        return (onCard ? SwiftlyTokens.Colors.surfaceRaised : SwiftlyTokens.Colors.surfaceControl).color
    }
    private var thumbFill: Color {
        if device == .tv { return SwiftlyTokens.Colors.surfaceFocus.color }
        if onPicture { return SwiftlyPending.miniGlassChosen.color }
        return (onCard ? SwiftlyTokens.Colors.surfacePressed : SwiftlyTokens.Colors.surfaceRaised).color
    }
    private var token: TypeToken { device == .tv ? SwiftlyChipTheme.tvLabel : SwiftlyTokens.TypeScale.labelGroup }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        HStack(spacing: device == .phone || device == .pad ? 0 : SwiftlySegmentedTheme.macInset) {
            ForEach(items.indices, id: \.self) { index in
                wrap(items[index].id, AnyView(cell(items[index])))
            }
        }
        .padding(rowInset)
        .modifier(SegmentedTrack(glass: device.isTouch && !onCard, picture: onPicture, capsule: capsule, radius: trackRadius,
                                 fill: trackFill, shape: trackShape))
        .overlay {
            // The keyboard's focus shows as a surface, not as a ring.
            if device == .mac {
                trackShape
                    .fill(SwiftlyTokens.Colors.surfaceFocus.color.opacity(keyboardFocus ? 1 : 0)).allowsHitTesting(false)
            }
        }
        .animation(SwiftlyMotion.resolve(device == .tv ? SwiftlyMotion.quick : SwiftlyMotion.select, reduceMotion: reduceMotion), value: selection)
        .modifier(KeyboardSteps(enabled: device == .mac, focus: $keyboardFocus) { by in step(by) })
    }

    private func step(_ by: Int) {
        guard let index = items.firstIndex(where: { $0.id == selection }), items.indices.contains(index + by) else { return }
        onSelect(items[index + by].id)
    }

    @ViewBuilder private func cell(_ item: Item) -> some View {
        let on = item.id == selection
        Button {
            guard !on else { return }
            #if os(iOS)
            SwiftlyHaptics.select()
            #endif
            onSelect(item.id)
        } label: {
            SwiftlySegmentCell(label: item.label, on: on, hovered: hovered == item.id, device: device, token: token,
                               width: segmentWidth, height: cellHeight, thumb: thumbFill, thumbRadius: thumbRadius, capsule: capsule,
                               glide: glide, fit: fit, onGlass: onPicture || device.isTouch && !onCard, onPicture: onPicture)
        }
        .buttonStyle(SwiftlySegmentPress(device: device))
        #if !os(tvOS)
        .onHover { inside in
            if inside { hovered = item.id } else if hovered == item.id { hovered = nil }
        }
        #endif
        .modifier(SpokenName(text: spokenName(item)))
        .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
    }

    private func spokenName(_ item: Item) -> Text? {
        guard let name = item.name else { return nil }
        return Text(verbatim: group.map { "\($0), \(name)" } ?? name)
    }
}

/// One segment's face: the label, the chosen thumb behind it, the pointer's light, the remote's white.
private struct SwiftlySegmentCell: View {
    let label: AnyView
    let on: Bool
    let hovered: Bool
    let device: SwiftlyDevice
    let token: TypeToken
    let width: CGFloat?
    let height: CGFloat
    let thumb: Color
    let thumbRadius: CGFloat
    var capsule = false
    let glide: Namespace.ID
    var fit = false
    /// The track is glass: every word on it is pure white (`text.on-glass`); the thumb alone shows the choice.
    var onGlass = false
    var onPicture = false
    @Environment(\.isFocused) private var focused

    private var isFocused: Bool { device == .tv && focused }
    private var color: Color {
        if isFocused { return SwiftlyTokens.Colors.surfaceBase.color }
        if onGlass { return SwiftlyTokens.Colors.textOnGlass.color }
        return (on ? SwiftlyTokens.Colors.textPrimary : SwiftlyTokens.Colors.textSecondary).color
    }

    var body: some View {
        label
            .partText(token)
            .foregroundStyle(color)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
            .padding(.horizontal, device.isTouch ? (fit ? SwiftlyTokens.Size.segmentPadFit : SwiftlyTokens.Size.segmentPad) : .zero)
            .frame(width: width, height: height)
            .frame(maxWidth: width == nil && !fit ? .infinity : nil)
            .background {
                let shape = capsule ? AnyShape(Capsule()) : AnyShape(RoundedRectangle(cornerRadius: thumbRadius, style: .continuous))
                if isFocused {
                    shape.fill(SwiftlyPartsTheme.tvFocusWhite)
                } else if on {
                    shape.fill(thumb).matchedGeometryEffect(id: "thumb", in: glide)
                } else if hovered {
                    shape.fill((onPicture ? SwiftlyPending.miniGlassHover : SwiftlyTokens.Colors.surfaceHover).color)
                }
            }
            .contentShape(Rectangle())
    }
}

/// The control's track: the app's chip glass on touch devices (when it lies on the page, not on a card), the flat surface elsewhere.
private struct SegmentedTrack: ViewModifier {
    let glass: Bool
    let picture: Bool
    let capsule: Bool
    let radius: CGFloat
    let fill: Color
    let shape: AnyShape

    @ViewBuilder func body(content: Content) -> some View {
        if picture {
            if capsule { content.swiftlyMiniGlass(in: Capsule()) } else { content.swiftlyMiniGlass(in: RoundedRectangle(cornerRadius: radius, style: .continuous)) }
        } else if glass && capsule {
            content.swiftlyGlass(.chip, in: Capsule())
        } else if glass {
            content.swiftlyGlass(.chip, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
        } else {
            content.background(fill, in: shape)
        }
    }
}

private struct SpokenName: ViewModifier {
    let text: Text?
    @ViewBuilder func body(content: Content) -> some View {
        if let text { content.accessibilityLabel(text) } else { content }
    }
}

/// Touch and pointer press like the other quiet parts; the TV's cells draw their own focus and add nothing.
private struct SwiftlySegmentPress: ButtonStyle {
    let device: SwiftlyDevice
    @ViewBuilder func makeBody(configuration: Configuration) -> some View {
        if device == .tv { configuration.label } else { SwiftlyPressStyle(.mini).makeBody(configuration: configuration) }
    }
}

/// Left and right arrows step through the segments while the control has the keyboard's focus (Mac).
private struct KeyboardSteps: ViewModifier {
    let enabled: Bool
    let focus: FocusState<Bool>.Binding
    let step: (Int) -> Void

    func body(content: Content) -> some View {
        #if os(macOS)
        if enabled {
            content.focusable().focusEffectDisabled().focused(focus)
                .onKeyPress(.leftArrow) { step(-1); return .handled }
                .onKeyPress(.rightArrow) { step(1); return .handled }
        } else {
            content
        }
        #else
        content
        #endif
    }
}
