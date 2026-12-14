import SwiftUI
import SwiftlyDesign

/// What the app adds to the package's chip, segmented and progress parts: its own typeface (Onest on iPhone, Inter elsewhere), the user's accent, the icons and the words. No view of its own: every chip, badge, segmented
/// control and bar is a package part (`SwiftlyChip`, `SwiftlyBadge`, `SwiftlySegmented`, `SwiftlyProgress`,
/// `SwiftlyTimeSlider`).
@MainActor
enum AppParts {
    static let typeface = SwiftlyTypeface(font: { Font.app(size: $0.size, weight: $0.weight.fontWeight) },
                                          tracking: { AppFont.onest ? $0.tracking : 0 })

    /// The caret of a chip that opens a list.
    static func caret(open: Bool = false) -> Image { Image(icon: open ? "chevron.up" : "chevron.down", size: 11) }

    /// A chip in the app's look.
    static func chip(_ text: String, symbol: String? = nil, caret: Image? = nil, selected: Bool = false,
                     shape: SwiftlyChipShape = .capsule, height: CGFloat? = nil, stretches: Bool = false,
                     onImage: Bool = false, action: @escaping () -> Void) -> some View {
        SwiftlyChip(text, icon: symbol.map { Image(icon: $0, size: 11) }, trailing: caret, selected: selected,
                    shape: shape, height: height, stretches: stretches, onImage: onImage, action: action)
            .appParts()
    }

    /// The number of running downloads, on the tab glyph or the profile picture (offset outward, or it covers the glyph).
    static func runningBadge(_ count: Int) -> some View {
        SwiftlyBadge(.counter, count.formatted(), fill: Theme.accent, compact: true)
            .appParts()
            .offset(x: 11, y: -7)
            .accessibilityLabel(Text("\(count) laden gerade"))
    }

    /// The small label at the top of the picture while a hold runs the film at 2x.
    static func holdBadge() -> some View {
        SwiftlyBadge(.glass, "2×", icon: Image(icon: "forward.fill")).appParts()
    }
}

extension AppParts {
    /// A count on the accent: how many devices play elsewhere, how many downloads run.
    static func counter(_ count: Int) -> some View {
        SwiftlyBadge(.counter, "\(count)", fill: Theme.accent).appParts()
    }

    /// A choice in a row of the TV's player menu: taller than a chip, as wide as its row.
    static func tvChoice(_ text: String, selected: Bool, action: @escaping () -> Void) -> some View {
        SwiftlyChip(text, selected: selected, device: .tv, height: SwiftlyChipTheme.tvChoiceHeight, stretches: true, action: action).appParts()
    }

    /// The thin bar: on a tile edge (`tileProgress`), or free in a row (`round`).
    static func bar(_ share: Double, round: Bool = false) -> some View {
        SwiftlyProgress(share, mode: round ? .bar : .tile)
    }
    static func tileProgress(_ share: Double) -> some View { SwiftlyProgress(share, mode: .tile) }

    /// A few choices as segments: full width of the row it stands in (`fill`), or 56 per option.
    static func segments<V: Hashable>(options: [V], value: V, title: @escaping (V) -> String, choose: @escaping (V) -> Void,
                                      fill: Bool = false, round: Bool = false) -> some View {
        // A label too long for an equal share of 56 (Dynamisch): every segment as wide as its label.
        let fit = !fill && segmentShare(options.map(title)) > 56
        return SwiftlySegmented(items: options.map { .init(id: $0, label: Text(verbatim: title($0))) }, selection: value, fit: fit,
                                round: round, onSelect: choose)
            .frame(width: fill || fit ? nil : max(112, CGFloat(options.count) * 56))
            .frame(maxWidth: fill ? .infinity : nil)
            .fixedSize(horizontal: fit, vertical: false)
            .appParts()
    }

    /// **The share the widest label needs** (at least 56): a fixed 56 cut „Dynamisch“ to „Dyna…“.
    /// Measured in the app's typeface at the segment's text size (13 semibold, measured at 14 for the heavier weight), plus the cell's padding.
    static func segmentShare(_ labels: [String]) -> CGFloat {
        #if os(iOS)
        let font = UIFont(name: SwiftlyTokens.fontFamily, size: 14) ?? .systemFont(ofSize: 13, weight: .semibold)
        let widest = labels.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        return max(56, ceil(widest) + 14)
        #else
        return 56
        #endif
    }

    /// Segments whose labels are views (the "A" in its size or colour); each says what it is to VoiceOver.
    static func glyphSegments<V: Hashable, L: View>(group: String, options: [V], value: V, name: @escaping (V) -> String,
                                                    choose: @escaping (V) -> Void, each: CGFloat,
                                                    @ViewBuilder label: @escaping (V) -> L) -> some View {
        SwiftlySegmented(items: options.map { option in .init(id: option, name: name(option)) { label(option) } },
                         selection: value, group: group, segmentWidth: each, onCard: true, onSelect: choose)
            .fixedSize()
            .appParts()
    }

    /// The TV menu's "Untertitel | Ton" strip; every cell takes focus on its own (tagged `seg:<id>`).
    static func segmentStrip<ID: Hashable>(items: [(id: ID, label: String)], selected: ID, focus: FocusState<String?>.Binding,
                                           pick: @escaping (ID) -> Void) -> some View {
        SwiftlySegmented(items: items.map { .init(id: $0.id, label: Text(verbatim: $0.label)) }, selection: selected, device: .tv,
                         wrap: { id, cell in AnyView(cell.focused(focus, equals: "seg:\(id)")) }, onSelect: pick)
            .appParts()
    }
}

extension View {
    /// The package parts below draw in the app's typeface.
    func appParts() -> some View { environment(\.swiftlyTypeface, AppParts.typeface) }
}
