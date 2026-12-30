import SwiftUI

// The rows of the menu family and the level that draws a `SwiftlyMenuLevelSpec`. Phone, pad and Mac share the touch and
// pointer rows (rest, pointer or key cursor, pressed, loading, disabled, selected); Apple TV has the same rows for ten feet
// and a remote (rest, focused: white with dark ink). Which rows exist, their order and their words come from the caller.

// MARK: - Text and glyphs

private struct MenuText: View {
    @Environment(\.swiftlyMenuLook) private var look
    let text: String
    var token: TypeToken = SwiftlyTokens.TypeScale.labelButton
    var color: Color = SwiftlyTokens.Colors.textOnGlass.color
    var lines = 1

    var body: some View {
        // Names from the file are verbatim; fixed words come translated from the caller.
        Text(verbatim: text).partText(token).foregroundStyle(color).lineLimit(lines).truncationMode(.tail)
            .fixedSize(horizontal: false, vertical: true)
    }
}

private struct MenuGlyph: View {
    @Environment(\.swiftlyMenuLook) private var look
    let name: String
    var size: CGFloat?
    var token: TypeToken = SwiftlyTokens.TypeScale.labelButton

    var body: some View {
        look.icon(name, size).partFont(token)
    }
}

private struct MenuSpin: View {
    @Environment(\.swiftlyMenuLook) private var look
    let diameter: CGFloat
    var body: some View { SwiftlySpinner(color: look.accent, diameter: diameter) }
}

// MARK: - Touch and pointer rows

/// The highlight of the row under the pointer or the keyboard cursor (one cursor for both). Touch screens never set it.
private struct MenuHighlight: ViewModifier {
    @Environment(\.swiftlyMenuNavigator) private var navigator
    let id: String

    func body(content: Content) -> some View {
        let on = navigator?.cursor == id
        let shaped = content
            .background(SwiftlyTokens.Colors.surfaceSelected.color.opacity(on ? 1 : 0),
                        in: RoundedRectangle(cornerRadius: SwiftlyMenuMetric.rowRadius, style: .continuous))
        #if os(tvOS)
        shaped
        #else
        shaped.onHover { inside in
            guard let navigator else { return }
            if inside { navigator.cursor = id } else if navigator.cursor == id { navigator.cursor = nil }
        }
        #endif
    }
}

extension View {
    /// A glyph in the accent; otherwise it keeps the ink it stands in.
    fileprivate func menuLit(_ on: Bool, _ look: SwiftlyMenuLook) -> some View {
        foregroundStyle(on ? AnyShapeStyle(look.accent) : AnyShapeStyle(.foreground))
    }
    fileprivate func menuHighlight(_ id: String) -> some View { modifier(MenuHighlight(id: id)) }
}

private struct MenuPress: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    func makeBody(configuration: Configuration) -> some View {
        #if os(tvOS)
        // The player's full sheet on Apple TV draws these rows too: the remote's focus is the white surface.
        SheetRowTVStyle(radius: SwiftlyMenuMetric.rowRadius).makeBody(configuration: configuration)
        #else
        configuration.label
            .background(SwiftlyTokens.Colors.surfacePressed.color.opacity(configuration.isPressed ? 1 : 0))
            .clipShape(RoundedRectangle(cornerRadius: SwiftlyMenuMetric.rowRadius, style: .continuous))
            // Pressed shows at once, lets go with the press spring.
            .animation(configuration.isPressed ? nil : SwiftlyMotion.resolve(SwiftlyMotion.press, reduceMotion: reduceMotion),
                       value: configuration.isPressed)
        #endif
    }
}

private struct MenuDisabled: ViewModifier {
    let enabled: Bool
    func body(content: Content) -> some View {
        content.opacity(enabled ? 1 : SwiftlyTokens.State.disabledOpacity)
    }
}

private struct MenuValueRow: View {
    var symbol: String?
    @Environment(\.swiftlyMenuRowHeight) private var row
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let label: String
    let value: String?
    let enabled: Bool
    let loading: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                if let symbol { MenuGlyph(name: symbol, size: 15).frame(width: SwiftlyPartsTheme.menuCheckSlot) }
                // The label keeps its width; a long value gives way first.
                MenuText(text: label).layoutPriority(1)
                Spacer(minLength: SwiftlyTokens.Spacing.sm)
                if loading {
                    MenuSpin(diameter: SwiftlyPartsTheme.spinner - 2)
                } else if let value {
                    MenuText(text: value, token: SwiftlyTokens.TypeScale.bodyDefault, color: SwiftlyTokens.Colors.textTertiary.color)
                        .contentTransition(.opacity)
                }
                MenuGlyph(name: "chevron.right", size: 12, token: SwiftlyTokens.TypeScale.captionStrong)
                    .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
            }
            .padding(.horizontal, SwiftlyMenuMetric.pad)
            .frame(minHeight: row)
            .contentShape(Rectangle())
        }
        .buttonStyle(MenuPress())
        .modifier(MenuDisabled(enabled: enabled))
        .disabled(!enabled || loading)
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion), value: value)
    }
}

private struct MenuCheckRow: View {
    @Environment(\.swiftlyMenuRowHeight) private var row
    @Environment(\.swiftlyMenuLook) private var look
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let label: String
    let detail: String?
    let selected: Bool
    let loading: Bool
    let enabled: Bool
    var lit = false
    let action: () -> Void

    var body: some View {
        let ink = lit ? look.accent : SwiftlyTokens.Colors.textOnGlass.color
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                // The slot keeps its width, so the label never moves; a ring replaces the check while it switches.
                ZStack {
                    if loading { MenuSpin(diameter: SwiftlyPartsTheme.spinnerSmall) }
                    else { MenuGlyph(name: "checkmark", size: 14, token: SwiftlyTokens.TypeScale.labelActionSmall).menuLit(lit, look).opacity(selected ? 1 : 0) }
                }
                .frame(width: SwiftlyPartsTheme.menuCheckSlot)
                .accessibilityHidden(true)
                // A long name from the file takes a second line before it is cut.
                MenuText(text: label, color: ink, lines: 2)
                Spacer(minLength: SwiftlyTokens.Spacing.sm)
                if let detail { MenuText(text: detail, token: SwiftlyTokens.TypeScale.captionDefault, color: SwiftlyTokens.Colors.textTertiary.color).layoutPriority(1) }
            }
            .padding(.horizontal, SwiftlyMenuMetric.pad)
            .padding(.vertical, SwiftlyPartsTheme.menuRowPadV)
            .frame(minHeight: row)
            .contentShape(Rectangle())
        }
        .buttonStyle(MenuPress())
        .modifier(MenuDisabled(enabled: enabled))
        .disabled(!enabled || loading)
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion), value: selected)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

private struct MenuSwitchRow: View {
    @Environment(\.swiftlyMenuRowHeight) private var row
    @Environment(\.swiftlyMenuLook) private var look
    let label: String
    let isOn: Bool
    let set: (Bool) -> Void

    var body: some View {
        HStack {
            MenuText(text: label)
            Spacer(minLength: SwiftlyTokens.Spacing.sm)
            SwiftlySwitch(isOn: Binding(get: { isOn }, set: set), onFill: look.accent, label: Text(verbatim: label))
        }
        .padding(.horizontal, SwiftlyMenuMetric.pad)
        .frame(minHeight: row)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(Text(verbatim: label))
    }
}

/// Numbers as capsules (minutes, Mbit/s): nothing has to roll.
private struct MenuCapsuleRow: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let caption: String
    let items: [SwiftlyMenuCapsule]
    let selected: String?
    /// The "Aussehen" variant (design): tighter padding and caption gap.
    let compact: Bool
    let pick: (String) -> Void
    @Environment(\.swiftlyMenuSegmentHeight) private var segmentHeight
    var body: some View {
        VStack(alignment: .leading, spacing: compact ? SwiftlyTokens.Spacing.xs + 1 : SwiftlyTokens.Spacing.sm) {
            MenuText(text: caption, token: SwiftlyTokens.TypeScale.captionDefault, color: SwiftlyTokens.Colors.textTertiary.color)
            choices {
                ForEach(items) { item in
                    let on = item.id == selected
                    Button { pick(item.id) } label: {
                        MenuCapsuleFace(label: item.label, on: on, height: segmentHeight)
                    }
                    .buttonStyle(.swiftlyPress(.standard))
                    .accessibilityAddTraits(on ? .isSelected : [])
                }
            }
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion), value: selected)
        }
        .padding(.horizontal, SwiftlyMenuMetric.pad)
        .padding(.top, compact ? SwiftlyPartsTheme.segmentInset : SwiftlyTokens.Size.menuPadS)
        .padding(.bottom, compact ? SwiftlyTokens.Size.menuPadS : SwiftlyTokens.Size.menuPadM)
    }
}

/// One capsule. On Apple TV white is the focus alone; the choice keeps the lit fill of the TV's menus (`TVChoice`).
private struct MenuCapsuleFace: View {
    let label: String
    let on: Bool
    let height: CGFloat
    #if os(tvOS)
    @Environment(\.isFocused) private var focused
    #endif

    private var colours: (ink: Color, fill: Color) {
        #if os(tvOS)
        if focused { return (SwiftlyTokens.Colors.onLight.color, SwiftlyPartsTheme.tvFocusWhite) }
        if on { return (SwiftlyTokens.Colors.textPrimary.color, SwiftlyTokens.Colors.glassPlayerOpen.color) }
        #else
        if on { return (SwiftlyTokens.Colors.onLight.color, SwiftlyTokens.Colors.textPrimary.color) }
        #endif
        return (SwiftlyTokens.Colors.textSecondary.color, SwiftlyTokens.Colors.surfaceControl.color)
    }

    var body: some View {
        MenuText(text: label, token: MenuCapsuleRow.choiceToken, color: colours.ink)
            .minimumScaleFactor(0.8)
            .frame(maxWidth: .infinity, minHeight: height)
            .background(colours.fill, in: Capsule())
            .contentShape(Capsule())
            #if os(tvOS)
            .animation(nil, value: focused)
            #endif
    }
}

extension MenuCapsuleRow {
    /// Apple TV: one size for every choice, small enough that the longest word ("Sehr groß") fits its slot whole, so no
    /// single button shrinks its word. Elsewhere the button label.
    static var choiceToken: TypeToken {
        #if os(tvOS)
        SwiftlyTokens.TypeScale.labelGroup
        #else
        SwiftlyTokens.TypeScale.labelButton
        #endif
    }

    /// Apple TV: every choice one slot as wide as the longest word, laid from the left, so "Größe", "Hintergrund" and
    /// "Farbe" wear buttons of one size; a longer word ("Wie im System") gets a wider one. Elsewhere the row's share, as before.
    @ViewBuilder func choices<C: View>(@ViewBuilder _ content: () -> C) -> some View {
        #if os(tvOS)
        EqualSlots(gap: 4) { content() }
            .frame(maxWidth: .infinity, alignment: .leading)
        #else
        HStack(spacing: SwiftlyPartsTheme.menuCapsuleGap) { content() }
        #endif
    }
}

/// The widths of a row of choices on Apple TV: one `slot` each; a word that needs more takes its own width and `air`, as far
/// as the row has room (`words`: each word at full size).
enum MenuSlots {
    static func widths(words: [CGFloat], slot: CGFloat, air: CGFloat, gap: CGFloat, room: CGFloat) -> [CGFloat] {
        var free = room - gap * CGFloat(max(words.count - 1, 0)) - slot * CGFloat(words.count)
        return words.map { word in
            guard word > slot else { return slot }
            let more = min(word + air - slot, max(free, 0))
            free -= more
            return slot + more
        }
    }
}

#if os(tvOS)
/// Four slots share the row's width (the fullest row has four choices), every row lays its own from the left.
private struct EqualSlots: Layout {
    let gap: CGFloat
    private static let slots: CGFloat = 4
    /// The row's room when nobody proposes one: the menu's width less its side padding.
    private static let fallback = SwiftlyMenuMetric.width - 2 * SwiftlyMenuMetric.pad

    private func slot(_ width: CGFloat?) -> CGFloat {
        ((width ?? Self.fallback) - gap * (Self.slots - 1)) / Self.slots
    }

    private func widths(_ width: CGFloat?, _ subviews: Subviews) -> [CGFloat] {
        MenuSlots.widths(words: subviews.map { $0.sizeThatFits(.unspecified).width }, slot: slot(width),
                         air: 2 * SwiftlyTokens.Spacing.md, gap: gap, room: width ?? Self.fallback)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let w = slot(proposal.width)
        let h = subviews.map { $0.sizeThatFits(ProposedViewSize(width: w, height: nil)).height }.max() ?? 0
        return CGSize(width: proposal.width ?? Self.fallback, height: h)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        for (view, w) in zip(subviews, widths(bounds.width, subviews)) {
            view.place(at: CGPoint(x: x, y: bounds.minY), proposal: ProposedViewSize(width: w, height: bounds.height))
            x += w + gap
        }
    }
}
#endif

/// The readout and "earlier / later". The readout rolls; "reset" keeps its place and fades.
private struct MenuStepRow: View {
    @Environment(\.swiftlyMenuRowHeight) private var row
    @Environment(\.swiftlyMenuLook) private var look
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let spec: SwiftlyMenuStepSpec
    let act: (SwiftlyMenuAction) -> Void

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .center) {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs / 2) {
                    Text(verbatim: spec.value)
                        .partText(SwiftlyPartsTheme.menuReadout)
                        .monospacedDigit()
                        .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                        .contentTransition(.numericText())
                        .animation(SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion), value: spec.value)
                    MenuText(text: spec.caption, token: SwiftlyTokens.TypeScale.captionDefault, color: SwiftlyTokens.Colors.textTertiary.color)
                }
                Spacer(minLength: SwiftlyTokens.Spacing.sm)
                Button { act(.reset) } label: {
                    MenuText(text: spec.resetLabel, token: SwiftlyTokens.TypeScale.labelGroup, color: look.accent)
                        .padding(.vertical, SwiftlyTokens.Size.menuPadM)
                        #if os(tvOS)
                        .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                        #endif
                }
                #if os(tvOS)
                .buttonStyle(MenuPress())
                // Air for the focus surface; the word keeps its place.
                .padding(.horizontal, -SwiftlyTokens.Spacing.sm)
                #else
                .buttonStyle(.swiftlyPress(.glyph))
                #endif
                .opacity(spec.canReset ? 1 : 0)
                .disabled(!spec.canReset)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion), value: spec.canReset)
            }
            .padding(.horizontal, SwiftlyMenuMetric.pad).padding(.top, SwiftlyTokens.Spacing.sm).padding(.bottom, SwiftlyTokens.Spacing.md)
            HStack(spacing: SwiftlyPartsTheme.menuCapsuleGap) {
                stepButton(spec.earlierLabel, symbol: "minus", ms: spec.earlierMs, enabled: spec.earlierEnabled)
                stepButton(spec.laterLabel, symbol: "plus", ms: spec.laterMs, enabled: spec.laterEnabled)
            }
            .padding(.horizontal, SwiftlyPartsTheme.menuStepInset).padding(.bottom, SwiftlyTokens.Spacing.xs)
        }
    }

    private func stepButton(_ label: String, symbol: String, ms: Int, enabled: Bool) -> some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyMenuMetric.stepRadius, style: .continuous)
        return Button { act(.step(ms: ms)) } label: {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                MenuGlyph(name: symbol, size: 15)
                MenuText(text: label)
            }
            .frame(maxWidth: .infinity, minHeight: row + SwiftlyTokens.Spacing.xs)
            #if !os(tvOS)
            .background(SwiftlyTokens.Colors.surfaceControl.color, in: shape)
            #endif
            .contentShape(Rectangle())
        }
        #if os(tvOS)
        // The quiet surface lies behind the button, so the white of the focus covers it.
        .buttonStyle(SheetRowTVStyle(radius: SwiftlyMenuMetric.stepRadius))
        .background(SwiftlyTokens.Colors.surfaceControl.color, in: shape)
        #else
        .buttonStyle(.swiftlyPress(.wide))
        #endif
        // Held: the system repeats; the first repeat comes after its own delay.
        .buttonRepeatBehavior(.enabled)
        .modifier(MenuDisabled(enabled: enabled))
        .disabled(!enabled)
        .swiftlySelectionTick(spec.value)
    }
}

private struct MenuFooterRow: View {
    let buttons: [SwiftlyMenuFooterButton]
    let act: (SwiftlyMenuAction) -> Void

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Array(buttons.enumerated()), id: \.element.id) { index, button in
                if index > 0 { Spacer(minLength: SwiftlyTokens.Spacing.sm) }
                let ink = button.quiet ? SwiftlyTokens.Colors.textSecondary.color : SwiftlyTokens.Colors.textOnGlass.color
                Button { act(.footer(button.id)) } label: {
                    HStack(spacing: SwiftlyPartsTheme.menuFooterGap) {
                        MenuGlyph(name: button.symbol, size: 15)
                        MenuText(text: button.label, token: SwiftlyTokens.TypeScale.labelGroup, color: ink)
                    }
                    .foregroundStyle(ink)
                    .padding(.horizontal, SwiftlyMenuMetric.pad)
                    .frame(height: SwiftlyMenuMetric.footerHeight)
                    .contentShape(Rectangle())
                }
                .buttonStyle(MenuPress())
                .menuHighlight(button.id)
            }
        }
        .frame(height: SwiftlyMenuMetric.row)
    }
}

private struct MenuDeviceRow: View {
    @Environment(\.swiftlyMenuRowHeight) private var row
    @Environment(\.swiftlyMenuLook) private var look
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let name: String
    let kind: String
    let symbol: String
    let loading: Bool
    let enabled: Bool
    var lit = false
    let action: () -> Void

    var body: some View {
        let ink = lit ? look.accent : SwiftlyTokens.Colors.textOnGlass.color
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                ZStack {
                    if loading { MenuSpin(diameter: SwiftlyPartsTheme.spinner - 2) }
                    else { MenuGlyph(name: symbol, size: 17, token: SwiftlyTokens.TypeScale.labelField).menuLit(lit, look) }
                }
                .frame(width: SwiftlyPartsTheme.menuDeviceSlot)
                MenuText(text: name, color: ink)
                Spacer(minLength: SwiftlyTokens.Spacing.sm)
                MenuText(text: loading ? look.connecting : kind, token: SwiftlyTokens.TypeScale.captionDefault,
                         color: SwiftlyTokens.Colors.textTertiary.color)
            }
            .padding(.horizontal, SwiftlyMenuMetric.pad)
            .frame(minHeight: row)
            .contentShape(Rectangle())
        }
        .buttonStyle(MenuPress())
        .modifier(MenuDisabled(enabled: enabled))
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion), value: enabled)
        .disabled(!enabled || loading)
    }
}

private struct MenuBackRow: View {
    @Environment(\.swiftlyMenuRowHeight) private var row
    @Environment(\.swiftlyMenuLook) private var look
    let title: String
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            HStack(spacing: SwiftlyPartsTheme.menuFooterGap - 1) {
                MenuGlyph(name: "chevron.left", size: 15)
                MenuText(text: title)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, SwiftlyMenuMetric.pad - SwiftlyTokens.Spacing.xs)
            .frame(minHeight: row)
            .contentShape(Rectangle())
        }
        .buttonStyle(MenuPress())
        .menuHighlight("back")
        .accessibilityLabel(Text(verbatim: look.backLabel))
        .accessibilityValue(Text(verbatim: title))
    }
}

/// The hairline between two rows of a list or sheet: 1 pt in the separator colour, set in from the start by `inset`.
public struct SwiftlyHairline: View {
    private let inset: CGFloat
    public init(inset: CGFloat = 0) { self.inset = inset }
    public var body: some View {
        Rectangle().fill(SwiftlyTokens.Colors.colorSeparator.color).frame(height: SwiftlyTokens.Size.edgeLine).padding(.leading, inset)
    }
}

private struct MenuDivider: View {
    var body: some View {
        SwiftlyHairline()
            .padding(.horizontal, SwiftlyMenuMetric.pad).padding(.vertical, SwiftlyTokens.Size.menuPadS)
    }
}

/// "Subtitles | Audio": the light surface glides to the other segment; the magnifier sits beside it.
private struct MenuSegments: View {
    @Environment(\.swiftlyMenuRowHeight) private var row
    @Environment(\.swiftlyMenuLook) private var look
    let spec: SwiftlyMenuSegmentsSpec
    let act: (SwiftlyMenuAction) -> Void

    /// The segments keep a 44 pt touch target even in a compact box, so this row is as tall as a normal one.
    private var height: CGFloat { max(row, SwiftlyMenuMetric.row) }

    var body: some View {
        HStack(spacing: SwiftlyPartsTheme.menuCapsuleGap) {
            SwiftlySegmented(items: spec.items.map { .init(id: $0.id, label: Text(verbatim: $0.label)) }, selection: spec.selected,
                             segmentHeight: height - 2 * SwiftlyPartsTheme.segmentInset - SwiftlyTokens.Spacing.sm) { act(.segment($0)) }
            if spec.search {
                Button { act(.search) } label: {
                    MenuGlyph(name: "magnifyingglass", size: 17, token: SwiftlyTokens.TypeScale.labelField)
                        .frame(width: height - SwiftlyTokens.Spacing.xs, height: height - SwiftlyTokens.Spacing.xs)
                        // The hit area reaches 44 pt even when the drawn square is smaller; it changes no pixel.
                        .contentShape(Rectangle().inset(by: -max(0, (SwiftlyPartsTheme.minTarget - (height - SwiftlyTokens.Spacing.xs)) / 2)))
                }
                .buttonStyle(.swiftlyPress(.standard))
                .accessibilityLabel(Text(verbatim: look.searchLabel))
            }
        }
        .padding(.horizontal, SwiftlyPartsTheme.menuStepInset)
        .frame(minHeight: height)
    }
}

// MARK: - One level from its data (phone, pad, Mac)

private struct MenuRowsView: View {
    @Environment(\.swiftlyMenuRowHeight) private var unit
    @Environment(\.swiftlyMenuLook) private var look
    @Environment(\.swiftlyMenuLit) private var lit
    @Environment(\.swiftlyMenuSymbols) private var symbols
    let rows: [SwiftlyMenuRowSpec]
    let act: (SwiftlyMenuAction) -> Void

    /// A second divider (or the same caption again) gets an id of its own; the first keeps its plain one.
    private var keyed: [(id: String, row: SwiftlyMenuRowSpec)] {
        var seen: [String: Int] = [:]
        return rows.map { row in
            let again = seen[row.id, default: 0]
            seen[row.id] = again + 1
            return (again == 0 ? row.id : row.id + "#\(again)", row)
        }
    }

    var body: some View {
        ForEach(keyed, id: \.id) { entry in
            switch entry.row {
            case let .value(id, label, value, enabled, loading):
                MenuValueRow(symbol: symbols[id], label: label, value: value, enabled: enabled, loading: loading) { act(.select(id)) }
                    .menuHighlight(id)
            case let .check(id, label, detail, selected, loading, enabled):
                MenuCheckRow(label: label, detail: detail, selected: selected, loading: loading, enabled: enabled, lit: lit.contains(id)) { act(.select(id)) }
                    .menuHighlight(id)
            case let .toggle(id, label, isOn):
                MenuSwitchRow(label: label, isOn: isOn) { act(.toggle(id, $0)) }
                    .menuHighlight(id)
            case let .capsules(id, caption, items, selected, compact):
                MenuCapsuleRow(caption: caption, items: items, selected: selected, compact: compact) { act(.capsule(id, $0)) }
            case let .device(id, name, kind, loading, enabled, symbol):
                MenuDeviceRow(name: name, kind: kind, symbol: symbol, loading: loading, enabled: enabled, lit: lit.contains(id)) { act(.select(id)) }
                    .menuHighlight(id)
            case let .person(name, status):
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    MenuText(text: name)
                    Spacer(minLength: SwiftlyTokens.Spacing.sm)
                    MenuText(text: status, token: SwiftlyTokens.TypeScale.captionDefault, color: SwiftlyTokens.Colors.textTertiary.color)
                }
                .padding(.horizontal, SwiftlyMenuMetric.pad).frame(height: unit)
                .accessibilityElement(children: .combine)
            case let .action(id, label, symbol, destructive):
                let ink = lit.contains(id) ? look.accent : SwiftlyTokens.Colors.textOnGlass.color
                Button { act(.select(id)) } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.sm) {
                        if let symbol { MenuGlyph(name: symbol, size: 15).menuLit(lit.contains(id), look).frame(width: SwiftlyPartsTheme.menuCheckSlot) }
                        MenuText(text: label, color: destructive ? SwiftlyTokens.Colors.stateWarning.color : ink)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, SwiftlyMenuMetric.pad).frame(height: unit).contentShape(Rectangle())
                }
                .buttonStyle(MenuPress())
                .menuHighlight(id)
            case let .section(text):
                MenuText(text: text, token: SwiftlyTokens.TypeScale.labelGroup, color: SwiftlyTokens.Colors.textTertiary.color)
                    .padding(.horizontal, SwiftlyMenuMetric.pad).frame(maxWidth: .infinity, alignment: .leading)
                    .frame(height: unit - SwiftlyTokens.Spacing.md)
            case let .hint(text):
                Text(verbatim: text).partText(SwiftlyTokens.TypeScale.captionDefault).foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                    .padding(.horizontal, SwiftlyMenuMetric.pad).padding(.top, SwiftlyTokens.Spacing.xs).padding(.bottom, SwiftlyTokens.Spacing.sm)
                    .frame(maxWidth: .infinity, alignment: .leading)
            case let .sleepRemaining(deadlineMs):
                look.sleepRemaining(deadlineMs)
                    .padding(.horizontal, SwiftlyMenuMetric.pad).padding(.top, SwiftlyTokens.Spacing.xs).padding(.bottom, SwiftlyTokens.Spacing.sm)
                    .frame(maxWidth: .infinity, alignment: .leading)
            case .divider:
                MenuDivider()
            }
        }
    }
}

/// **A level of the box, from its data.** Phone, pad and Mac draw touch and pointer rows (keys: up, down, left, right, enter
/// through the navigator); Apple TV draws `SwiftlyMenuPanel` instead and never goes through here.
public struct SwiftlyMenuLevelView: View {
    @Environment(\.swiftlyMenuNavigator) private var navigator
    @Environment(\.swiftlyMenuLevelID) private var levelID
    let spec: SwiftlyMenuLevelSpec
    let act: (SwiftlyMenuAction) -> Void

    public init(spec: SwiftlyMenuLevelSpec, act: @escaping (SwiftlyMenuAction) -> Void) {
        self.spec = spec; self.act = act
    }

    @Environment(\.swiftlyMenuMaxHeight) private var maxHeight
    @Environment(\.swiftlyMenuLevelWidth) private var levelWidth
    @Environment(\.swiftlyMenuBackInHeader) private var backInHeader

    public var body: some View {
        Group {
            if let layout = spec.layout {
                // The player sheet's own level: columns or segment groups (v2), as tall as the sheet leaves.
                SwiftlySheetLayoutView(layout: layout, height: maxHeight, act: act)
            } else {
                SwiftlyMenuLevel(startsAt: spec.startsAt) {
                    if let title = spec.backTitle, !backInHeader { MenuBackRow(title: title) { act(.back) } }
                    if let segments = spec.segments { MenuSegments(spec: segments, act: act) }
                } list: {
                    MenuRowsView(rows: spec.rows, act: act)
                } bottom: {
                    if let step = spec.step { MenuStepRow(spec: step, act: act) }
                    if !spec.fixedRows.isEmpty { MenuDivider(); MenuRowsView(rows: spec.fixedRows, act: act) }
                    if !spec.footer.isEmpty { MenuFooterRow(buttons: spec.footer, act: act) }
                }
                // The player's sheet: as wide as one of its columns, on the left; the framed box fills itself.
                .frame(maxWidth: levelWidth ?? .infinity, alignment: .topLeading)
                .frame(maxWidth: .infinity, alignment: .topLeading)
            }
        }
        .onChange(of: live, initial: true) { _, now in if now { register() } }
        .onChange(of: keyed.map(\.id)) { _, _ in if live { register() } }
    }

    private var live: Bool { (navigator?.current ?? "") == levelID }

    /// The rows the keyboard can reach, in the order they are drawn: back, list, fixed rows, footer.
    private var keyed: [(id: String, row: SwiftlyMenuRowSpec?)] {
        var out: [(String, SwiftlyMenuRowSpec?)] = []
        if spec.backTitle != nil, !backInHeader { out.append(("back", nil)) }
        var all = spec.rows + spec.fixedRows
        switch spec.layout {
        case let .columns(columns)?: all += columns.flatMap(\.rows)
        case let .groups(_, rows, _)?: all += rows
        case nil: break
        }
        for row in all {
            switch row {
            case .value, .check, .toggle, .device, .action: out.append((row.id, row))
            default: break
            }
        }
        for button in spec.footer { out.append((button.id, nil)) }
        return out
    }

    private func register() {
        let keys = keyed
        var drill = Set<String>()
        for (id, row) in keys { if case .value? = row { drill.insert(id) } }
        let rows = Dictionary(uniqueKeysWithValues: keys.compactMap { key in key.row.map { (key.id, $0) } })
        let footer = Set(spec.footer.map(\.id))
        navigator?.register(keys: keys.map(\.id), drill: drill, back: spec.backTitle == nil ? nil : { act(.back) }, start: spec.startsAt) { id in
            if id == "back" { act(.back); return }
            if footer.contains(id) { act(.footer(id)); return }
            if case let .toggle(_, _, isOn)? = rows[id] { act(.toggle(id, !isOn)); return }
            act(.select(id))
        }
    }
}

// MARK: - Apple TV

#if os(tvOS)
@MainActor public func swiftlyMenuTVText(_ text: String, _ color: Color, token: TypeToken = SwiftlyMenuMetric.TV.labelToken, lines: Int = 1) -> some View {
    Text(verbatim: text).partText(token).foregroundStyle(color)
        .lineLimit(lines).truncationMode(.tail).fixedSize(horizontal: false, vertical: lines > 1)
}

/// Draws nothing itself: the label decides, and the style only presses.
private struct TVFlat: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.scaleEffect(SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedMini, pressed: configuration.isPressed, reduceMotion: reduceMotion))
    }
}

private extension View {
    /// **The one shadow of tvOS**, only while focused, and barely there: focus is the white surface.
    func tvLift(_ on: Bool) -> some View {
        shadow(color: SwiftlyTokens.Shadows.small.color.color.opacity(on ? 0.5 : 0), radius: SwiftlyMenuMetric.TV.liftBlur, y: 2)
    }
}

/// A 72 pt row: white with dark text when focused, otherwise nothing.
public struct SwiftlyMenuTVButton<Content: View>: View {
    var enabled = true
    let action: () -> Void
    let content: (Bool) -> Content

    public init(enabled: Bool = true, action: @escaping () -> Void, @ViewBuilder content: @escaping (Bool) -> Content) {
        self.enabled = enabled; self.action = action; self.content = content
    }

    public var body: some View {
        Button(action: action) { Face(content: content) }
            .buttonStyle(TVFlat())
            .disabled(!enabled)
            .opacity(enabled ? 1 : SwiftlyTokens.State.disabledOpacity)
    }

    private struct Face: View {
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        let content: (Bool) -> Content

        var body: some View {
            // **Only the white surface fades**, the text switches at once: the whole row (text included) grew and
            // recoloured over `quick`, with a shadow per row, so a fast run through the list left several rows half-lit
            // and the label seemed to thicken slowly.
            content(focused)
                .padding(.horizontal, SwiftlyMenuMetric.TV.pad)
                .frame(maxWidth: .infinity, minHeight: SwiftlyMenuMetric.TV.row, alignment: .leading)
                .background {
                    RoundedRectangle(cornerRadius: SwiftlyMenuMetric.TV.rowRadius, style: .continuous)
                        .fill(SwiftlyPartsTheme.tvFocusWhite)
                        .scaleEffect(focused ? SwiftlyMenuMetric.TV.focusRow : 1)
                        .opacity(focused ? 1 : 0)
                        .animation(SwiftlyMotion.resolve(SwiftlyMotion.instant, reduceMotion: reduceMotion), value: focused)
                }
                .contentShape(Rectangle())
        }
    }
}

/// One choice of a row of choices (sleep minutes, speed steps, subtitle look) and one segment of the tab switch.
private struct TVChoice: View {
    enum Kind { case pill, segment }
    let kind: Kind
    let label: String
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) { Face(kind: kind, label: label, selected: selected) }.buttonStyle(TVFlat())
    }

    private struct Face: View {
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        let kind: Kind
        let label: String
        let selected: Bool

        var body: some View {
            let pill = kind == .pill
            let ink = focused ? SwiftlyTokens.Colors.onLight.color
                : (pill ? SwiftlyTokens.Colors.textPrimary.color
                        : (selected ? SwiftlyTokens.Colors.textPrimary.color : SwiftlyTokens.Colors.textSecondary.color))
            let rest = pill ? (selected ? SwiftlyTokens.Colors.glassPlayerOpen : SwiftlyTokens.Colors.surfaceTranslucent)
                            : (selected ? SwiftlyTokens.Colors.trackQuiet : nil)
            let shape = RoundedRectangle(cornerRadius: pill ? SwiftlyMenuMetric.TV.pill / 2 : SwiftlyMenuMetric.TV.rowRadius, style: .continuous)
            swiftlyMenuTVText(label, ink)
                .minimumScaleFactor(0.8)
                .frame(maxWidth: .infinity)
                .frame(height: pill ? SwiftlyMenuMetric.TV.pill : SwiftlyMenuMetric.TV.pill - SwiftlyTokens.Spacing.sm)
                .background(shape.fill(focused ? SwiftlyPartsTheme.tvFocusWhite : (rest?.color ?? .clear)).tvLift(focused))
                // Surface and type switch at once (a fade went through grey).
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: reduceMotion)) {
                    $0.scaleEffect(focused && pill ? SwiftlyMenuMetric.TV.focusPill : 1)
                }
        }
    }
}

private struct FadeUnderHeader: ViewModifier {
    let header: Bool
    /// The strip under the header in which a scrolled row fades out.
    static let strip: CGFloat = 20
    func body(content: Content) -> some View {
        // The list starts `strip` below the header; sides and bottom stay open for the focus growth, the bottom as far as
        // the box's own padding (rows scrolled in must not show below the box).
        let top = header ? Self.strip : 0
        let lead = header ? 0 : SwiftlyMenuMetric.TV.boxPad
        content
            .padding(.top, top)
            .mask {
                VStack(spacing: 0) {
                    Rectangle().fill(SwiftlyTokens.Colors.baseBlack.color).frame(height: lead)
                    LinearGradient(colors: [.clear, SwiftlyTokens.Colors.baseBlack.color], startPoint: .top, endPoint: .bottom).frame(height: top)
                    Rectangle().fill(SwiftlyTokens.Colors.baseBlack.color)
                }
                .padding(.horizontal, -SwiftlyTokens.Spacing.page)
                .padding(.top, -lead)
                .padding(.bottom, -SwiftlyMenuMetric.TV.boxPad)
            }
    }
}

/// **Size `.tv`: the panel.** One box of the player's menu for ten feet and the remote: 72 pt rows, white focus with dark
/// text, focus put on the chosen row. The caller places it (top right; the season box hangs under the pill, `raised`).
public struct SwiftlyMenuPanel: View {
    @Environment(\.swiftlyMenuLook) private var look
    let spec: SwiftlyMenuLevelSpec
    let wide: Bool
    /// A box that lies over another one has its own, lighter surface and a shadow.
    let raised: Bool
    /// The row to put focus on when this level is shown again after Back; `nil` the first time.
    let restore: String?
    let act: (SwiftlyMenuAction) -> Void
    @FocusState private var focus: String?
    @State private var listHeight: CGFloat = 0
    @State private var stepSide = 1

    public init(spec: SwiftlyMenuLevelSpec, wide: Bool = false, raised: Bool = false, restore: String? = nil,
                act: @escaping (SwiftlyMenuAction) -> Void) {
        self.spec = spec; self.wide = wide; self.raised = raised; self.restore = restore; self.act = act
    }

    private typealias TV = SwiftlyMenuMetric.TV
    private var quiet: Color { SwiftlyTokens.Colors.textTertiary.color }
    private func ink(_ lit: Bool) -> Color { lit ? SwiftlyTokens.Colors.onLight.color : SwiftlyTokens.Colors.textPrimary.color }
    private func soft(_ lit: Bool) -> Color { lit ? SwiftlyTokens.Colors.onLight.color.opacity(SwiftlyTokens.State.menuLitSoft) : quiet }

    public var body: some View {
        VStack(spacing: 0) {
            if let backTitle = spec.backTitle {
                SwiftlyMenuTVButton(action: { act(.back) }) { lit in
                    HStack(spacing: SwiftlyTokens.Spacing.md + 2) {
                        // Same ink as the title beside it: without one the chevron stayed white on the white focused row.
                        look.icon("chevron.left", TV.detail).partFont(TV.detailStrongToken)
                            .foregroundStyle(lit ? SwiftlyTokens.Colors.onLight.color : SwiftlyTokens.Colors.textSecondary.color)
                        swiftlyMenuTVText(backTitle, lit ? SwiftlyTokens.Colors.onLight.color : SwiftlyTokens.Colors.textSecondary.color)
                    }
                }
                .focused($focus, equals: "back")
            }
            if let segments = spec.segments { segmentsView(segments) }
            if !spec.rows.isEmpty {
                ScrollView(.vertical) {
                    VStack(spacing: 0) { ForEach(spec.rows) { rowView($0) } }
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { listHeight = $0 }
                }
                .swiftlyNoScrollBars()
                .scrollClipDisabled()
                .frame(height: min(max(listHeight, 1), spec.fixedRows.isEmpty && spec.step == nil ? TV.listMax : TV.listMaxWithBottom))
                // Under the back row or the segments the list fades out in a strip, so a scrolled row never runs over them.
                .modifier(FadeUnderHeader(header: spec.backTitle != nil || spec.segments != nil))
            }
            if let step = spec.step { stepView(step) }
            ForEach(spec.fixedRows) { rowView($0) }
            ForEach(spec.footer, id: \.id) { footerView($0) }
        }
        .padding(TV.boxPad)
        .frame(width: wide ? TV.wide : TV.width)
        .background {
            let shape = RoundedRectangle(cornerRadius: TV.radius, style: .continuous)
            shape.fill(raised ? SwiftlyTokens.Colors.surfaceControl.color : SwiftlyTokens.Colors.surfaceGroup.color)
                .overlay { shape.strokeBorder(SwiftlyTokens.Colors.borderHairline.color.opacity(raised ? 1 : 0), lineWidth: 1) }
                .shadow(color: SwiftlyTokens.Shadows.card.color.color.opacity(raised ? 1 : 0), radius: TV.raisedBlur, y: TV.raisedDrop)
        }
        .environment(\.swiftlyTypeface, look.typeface ?? .onest)
        .focusSection()
        .task(id: spec.id) { await look.putFocus { if focus == nil { focus = initialFocus } } }
    }

    /// The first thing the remote should land on: the chosen row of a list, the stepper, else the first row.
    private var initialFocus: String? {
        if let restore, spec.rows.contains(where: { $0.id == restore }) || spec.fixedRows.contains(where: { $0.id == restore }) { return restore }
        if spec.step != nil { return "step" }
        for row in spec.rows {
            if case let .check(id, _, _, selected, _, enabled) = row, selected, enabled { return id }
        }
        var all = spec.rows + spec.fixedRows
        switch spec.layout {
        case let .columns(columns)?: all += columns.flatMap(\.rows)
        case let .groups(_, rows, _)?: all += rows
        case nil: break
        }
        for row in all {
            switch row {
            case let .value(id, _, _, _, _), let .check(id, _, _, _, _, _), let .toggle(id, _, _), let .device(id, _, _, _, _, _),
                 let .action(id, _, _, _): return id
            case let .capsules(id, _, items, selected, _): return "\(id):\(selected ?? items.first?.id ?? "")"
            default: continue
            }
        }
        if let segments = spec.segments { return "seg:\(segments.selected)" }
        return spec.footer.first?.id
    }

    @ViewBuilder
    private func rowView(_ row: SwiftlyMenuRowSpec) -> some View {
        switch row {
        case let .value(id, label, value, enabled, loading):
            SwiftlyMenuTVButton(enabled: enabled, action: { act(.select(id)) }) { lit in
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    swiftlyMenuTVText(label, ink(lit)).layoutPriority(1)
                    Spacer(minLength: SwiftlyTokens.Spacing.sm)
                    if loading {
                        SwiftlySpinner(color: look.accent, diameter: TV.glyph)
                    } else if let value {
                        swiftlyMenuTVText(value, soft(lit), token: TV.valueToken)
                    }
                    look.icon("chevron.right", TV.detail).partFont(TV.detailStrongToken).foregroundStyle(soft(lit))
                }
            }
            .focused($focus, equals: id)
        case let .check(id, label, detail, selected, loading, enabled):
            SwiftlyMenuTVButton(enabled: enabled, action: { act(.select(id)) }) { lit in
                HStack(spacing: SwiftlyTokens.Spacing.md + 2) {
                    ZStack {
                        if selected { look.icon("checkmark", TV.glyph).partFont(TV.glyphToken).foregroundStyle(ink(lit)) }
                    }
                    .frame(width: TV.checkSlot)
                    swiftlyMenuTVText(label, ink(lit)).layoutPriority(1)
                    Spacer(minLength: SwiftlyTokens.Spacing.sm)
                    if loading {
                        SwiftlySpinner(color: look.accent, diameter: TV.glyph)
                    } else if let detail {
                        swiftlyMenuTVText(detail, soft(lit), token: TV.detailToken)
                    }
                }
            }
            .focused($focus, equals: id)
        case let .toggle(id, label, isOn):
            SwiftlyMenuTVButton(action: { act(.toggle(id, !isOn)) }) { lit in
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    swiftlyMenuTVText(label, ink(lit)).layoutPriority(1)
                    Spacer(minLength: SwiftlyTokens.Spacing.sm)
                    swiftlyMenuTVText(isOn ? look.on : look.off, soft(lit), token: TV.valueToken)
                }
            }
            .focused($focus, equals: id)
        case let .capsules(id, caption, items, selected, _):
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm + 2) {
                swiftlyMenuTVText(caption, SwiftlyTokens.Colors.textSecondary.color, token: TV.detailToken)
                    .padding(.horizontal, TV.pad)
                HStack(spacing: SwiftlyTokens.Spacing.sm + 2) {
                    ForEach(items) { item in
                        TVChoice(kind: .pill, label: item.label, selected: item.id == selected) { act(.capsule(id, item.id)) }
                            .focused($focus, equals: "\(id):\(item.id)")
                    }
                }
                .padding(.horizontal, TV.padHalf)
            }
            .padding(.vertical, SwiftlyTokens.Size.menuPadL)
            .focusSection()
        case let .device(id, name, kind, loading, enabled, symbol):
            SwiftlyMenuTVButton(enabled: enabled, action: { act(.select(id)) }) { lit in
                HStack(spacing: SwiftlyTokens.Spacing.md + 2) {
                    look.icon(symbol, TV.glyph + 4).partFont(TV.glyphToken).foregroundStyle(ink(lit))
                    swiftlyMenuTVText(name, ink(lit)).layoutPriority(1)
                    Spacer(minLength: SwiftlyTokens.Spacing.sm)
                    if loading {
                        SwiftlySpinner(color: look.accent, diameter: TV.glyph)
                    } else {
                        swiftlyMenuTVText(kind, soft(lit), token: TV.detailToken)
                    }
                }
            }
            .focused($focus, equals: id)
        case let .person(name, status):
            HStack {
                swiftlyMenuTVText(name, SwiftlyTokens.Colors.textPrimary.color)
                Spacer(minLength: SwiftlyTokens.Spacing.sm)
                swiftlyMenuTVText(status, quiet, token: TV.detailToken)
            }
            .padding(.horizontal, TV.pad)
            .frame(height: TV.row)
        case let .action(id, label, symbol, destructive):
            SwiftlyMenuTVButton(action: { act(.select(id)) }) { lit in
                let color = lit ? SwiftlyTokens.Colors.onLight.color
                    : (destructive ? SwiftlyTokens.Colors.stateWarning.color : SwiftlyTokens.Colors.textPrimary.color)
                HStack(spacing: SwiftlyTokens.Spacing.md + 2) {
                    if let symbol { look.icon(symbol, TV.glyph + 4).partFont(TV.glyphToken) }
                    swiftlyMenuTVText(label, color)
                    Spacer(minLength: 0)
                }
                .foregroundStyle(color)
            }
            .focused($focus, equals: id)
        case let .section(text):
            swiftlyMenuTVText(text, SwiftlyTokens.Colors.textSecondary.color, token: TV.detailStrongToken)
                .padding(.horizontal, TV.pad).frame(height: TV.section, alignment: .leading)
        case let .hint(text):
            swiftlyMenuTVText(text, quiet, token: TV.detailToken, lines: 3)
                .padding(.horizontal, TV.pad).padding(.vertical, SwiftlyTokens.Spacing.md)
        case .sleepRemaining:
            EmptyView()  // Apple TV never showed a remaining time; its builder gets no deadline
        case .divider:
            Rectangle().fill(SwiftlyTokens.Colors.borderEdge.color).frame(height: SwiftlyTokens.Size.menuDividerTv)
                .padding(.horizontal, TV.pad).padding(.vertical, SwiftlyTokens.Spacing.sm)
        }
    }

    private func footerView(_ button: SwiftlyMenuFooterButton) -> some View {
        SwiftlyMenuTVButton(action: { act(.footer(button.id)) }) { lit in
            let color = lit ? SwiftlyTokens.Colors.onLight.color
                : (button.quiet ? SwiftlyTokens.Colors.textSecondary.color : SwiftlyTokens.Colors.textPrimary.color)
            HStack(spacing: SwiftlyTokens.Spacing.md + 2) {
                look.icon(button.symbol, TV.glyph + 4).partFont(TV.glyphToken)
                swiftlyMenuTVText(button.label, color)
                Spacer(minLength: 0)
            }
            .foregroundStyle(color)
        }
        .focused($focus, equals: button.id)
    }

    private func segmentsView(_ segments: SwiftlyMenuSegmentsSpec) -> some View {
        HStack(spacing: SwiftlyPartsTheme.menuCapsuleGap) {
            ForEach(segments.items) { item in
                TVChoice(kind: .segment, label: item.label, selected: item.id == segments.selected) { act(.segment(item.id)) }
                    .focused($focus, equals: "seg:\(item.id)")
            }
        }
        .padding(SwiftlyPartsTheme.menuCapsuleGap)
        .background(RoundedRectangle(cornerRadius: TV.rowRadius + SwiftlyTokens.Spacing.xs, style: .continuous)
            .fill(SwiftlyTokens.Colors.surfaceHover.color))
        .padding(.bottom, SwiftlyTokens.Spacing.sm)
        .focusSection()
    }

    private func stepView(_ step: SwiftlyMenuStepSpec) -> some View {
        VStack(spacing: SwiftlyTokens.Spacing.md + 2) {
            swiftlyMenuTVText(step.caption, SwiftlyTokens.Colors.textSecondary.color, token: TV.valueToken, lines: 2)
                .multilineTextAlignment(.center)
                .frame(maxWidth: .infinity)
            swiftlyMenuTVText(step.value, SwiftlyTokens.Colors.textPrimary.color, token: TV.readoutToken).frame(maxWidth: .infinity)
            HStack(spacing: SwiftlyTokens.Spacing.sm + 2) {
                stepButton(step.earlierLabel, lit: focus == "step" && stepSide < 0)
                stepButton(step.laterLabel, lit: focus == "step" && stepSide > 0)
            }
            .focusable()
            .focused($focus, equals: "step")
            // Left / right steps the time, with or without a button in view.
            .onMoveCommand { direction in
                switch direction {
                case .left: stepSide = -1; act(.step(ms: step.earlierMs))
                case .right: stepSide = 1; act(.step(ms: step.laterMs))
                default: break
                }
            }
            if step.canReset {
                SwiftlyMenuTVButton(action: { act(.reset) }) { lit in
                    swiftlyMenuTVText(step.resetLabel, lit ? SwiftlyTokens.Colors.onLight.color : SwiftlyTokens.Colors.textSecondary.color)
                        .frame(maxWidth: .infinity)
                }
                .focused($focus, equals: "reset")
            }
        }
        .padding(.vertical, SwiftlyTokens.Spacing.md)
    }

    private func stepButton(_ label: String, lit: Bool) -> some View {
        swiftlyMenuTVText(label, lit ? SwiftlyTokens.Colors.onLight.color : SwiftlyTokens.Colors.textPrimary.color)
            .frame(maxWidth: .infinity).frame(height: TV.pill)
            .background(RoundedRectangle(cornerRadius: TV.pill / 2, style: .continuous)
                .fill(lit ? SwiftlyPartsTheme.tvFocusWhite : SwiftlyTokens.Colors.borderHairline.color))
            .scaleEffect(lit ? TV.focusPill : 1)
            .animation(SwiftlyMenuMotion.select, value: lit)
    }
}
#endif
