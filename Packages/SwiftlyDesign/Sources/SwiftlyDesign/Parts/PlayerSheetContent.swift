import SwiftUI

// What the player sheet draws inside (the player menu design): the header with its
// title and round close button, the two columns of "Untertitel & Ton", and the segment groups of "Einstellungen".
// Rows are 44, segments 32, every colour a white on the glass. The data comes as `SwiftlySheetLayout` from the host;
// nothing here knows what a row means.

// MARK: - Header

/// Title on the left; on a pushed level a round back arrow (40, glass) before the level's title. The right end stays free for
/// the X, which `SwiftlyPlayerFullMenu` keeps on the player's X.
struct SwiftlyPlayerSheetHeader: View {
    @Environment(\.swiftlyMenuLook) private var look
    let title: Text?
    /// The pushed level's title; `nil` on the root.
    let level: Text?
    /// The pushed level's id: a new level cross-fades the header.
    let levelKey: String
    let back: () -> Void

    var body: some View {
        HStack(spacing: SwiftlyPending.playerControlGap + 4) {
            if let level {
                // Apple TV: no back arrow, the remote's Back goes one level up.
                #if !os(tvOS)
                SwiftlyPlayerCircle(symbol: "chevron.left", label: Text(verbatim: look.backLabel), icon: { look.icon($0, $1) }, action: back)
                #endif
                level.partFont(SwiftlyPending.playerSheetTitle).lineLimit(1)
            } else if let title {
                title.partFont(SwiftlyPending.playerSheetTitle).lineLimit(1)
            }
            Spacer(minLength: 0)
            // The X's place (the TV has no X: Back closes).
            #if !os(tvOS)
            Color.clear.frame(width: SwiftlyTokens.Size.playerGlass)
            #endif
        }
        .id(levelKey)
        .transition(.swiftlyFadeAsOne)
        .animation(SwiftlyMenuMotion.level, value: levelKey)
        .frame(height: SwiftlyPending.playerSheetHeaderHeight)
        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
    }
}

/// The round close button of the full-screen menu: the player's one X (`SwiftlyCloseButton`), so it looks and sits like the
/// X that closes the player.
public struct SwiftlyPlayerSheetClose: View {
    private let label: Text
    private let action: () -> Void
    public init(label: Text, action: @escaping () -> Void) { self.label = label; self.action = action }

    public var body: some View {
        SwiftlyCloseButton(label: label, action: action)
    }
}

// MARK: - Rows

private struct SheetCaption: View {
    let text: String
    var body: some View {
        Text(verbatim: text).partFont(SwiftlyPending.playerSheetLabel)
            .foregroundStyle(SwiftlyPending.playerSheetCaption.color)
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(height: SwiftlyTokens.Size.sheetLabelHeight)
            .padding(.bottom, SwiftlyTokens.Spacing.xs)
    }
}

/// One 44 high row with a hairline under it: a check slot on the left (checks) or a dim value and chevron on the right.
private struct SheetRow: View {
    @Environment(\.swiftlyMenuLook) private var look
    let row: SwiftlyMenuRowSpec
    let last: Bool
    let act: (SwiftlyMenuAction) -> Void

    var body: some View {
        Group {
            switch row {
            case let .check(id, label, _, selected, _, enabled):
                Button { act(.select(id)) } label: {
                    HStack(spacing: SwiftlyPending.playerControlGap) {
                        look.icon("checkmark", 16 * SwiftlyPending.sheetTV).font(.system(size: SwiftlyTokens.Size.sheetCheckFont * SwiftlyPending.sheetTV, weight: .bold))
                            .opacity(selected ? 1 : 0)
                            .frame(width: SwiftlyPending.playerSheetCheckColumn)
                            .accessibilityHidden(true)
                        Text(verbatim: label).partFont(selected ? SwiftlyPending.playerSheetRowTextOn : SwiftlyPending.playerSheetRowText)
                            .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .frame(height: SwiftlyPending.playerSheetRow)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.swiftlyPress(.standard))
                .disabled(!enabled)
                .accessibilityAddTraits(selected ? .isSelected : [])
            case let .value(id, label, value, enabled, _):
                Button { act(.select(id)) } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.xs) {
                        Text(verbatim: label).partFont(SwiftlyPending.playerSheetRowText).lineLimit(1).layoutPriority(1)
                        Spacer(minLength: SwiftlyPending.playerControlGap)
                        if let value, !value.isEmpty {
                            Text(verbatim: value).partFont(SwiftlyPending.playerSheetRowText)
                                .foregroundStyle(SwiftlyPending.playerSheetDim.color).lineLimit(1)
                        }
                        look.icon("chevron.right", 16 * SwiftlyPending.sheetTV).font(.system(size: SwiftlyTokens.Size.sheetChevronFont * SwiftlyPending.sheetTV, weight: .semibold))
                            .foregroundStyle(SwiftlyPending.playerSheetDim.color).accessibilityHidden(true)
                    }
                    .frame(height: SwiftlyPending.playerSheetRow)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.swiftlyPress(.standard))
                .disabled(!enabled)
            case let .action(id, label, symbol, destructive):
                Button { act(.select(id)) } label: {
                    HStack(spacing: SwiftlyPending.playerControlGap) {
                        if let symbol {
                            look.icon(symbol, 16).font(.system(size: SwiftlyTokens.Size.sheetSymbolFont, weight: .medium))
                                .foregroundStyle(SwiftlyPending.playerSheetDim.color)
                                .frame(width: SwiftlyPending.playerSheetCheckColumn)
                        }
                        Text(verbatim: label).partFont(SwiftlyPending.playerSheetRowText).lineLimit(1)
                            .foregroundStyle(destructive ? SwiftlyTokens.Colors.stateWarning.color : SwiftlyTokens.Colors.textPrimary.color)
                        Spacer(minLength: 0)
                        look.icon("chevron.right", 16 * SwiftlyPending.sheetTV).font(.system(size: SwiftlyTokens.Size.sheetChevronFont * SwiftlyPending.sheetTV, weight: .semibold))
                            .foregroundStyle(SwiftlyPending.playerSheetDim.color).accessibilityHidden(true)
                    }
                    .frame(height: SwiftlyPending.playerSheetRow)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.swiftlyPress(.standard))
            case let .hint(text):
                // Sits in a list like a row (Spuren werden geladen …): a row's height, so it never sticks to a line.
                Text(verbatim: text).partFont(SwiftlyPending.playerSheetHint)
                    .foregroundStyle(SwiftlyPending.playerSheetCaption.color)
                    .frame(maxWidth: .infinity, minHeight: SwiftlyPending.playerSheetRow, alignment: .leading)
            default:
                EmptyView()
            }
        }
        .overlay(alignment: .bottom) {
            if !last, row.isSheetLine {
                Rectangle().fill(SwiftlyTokens.Colors.colorSeparator.color).frame(height: SwiftlyTokens.Size.edgeLine)
            }
        }
    }
}

private extension SwiftlyMenuRowSpec {
    var isSheetLine: Bool {
        switch self { case .check, .value, .action: true; default: false }
    }
}


/// **One row of a player sheet list** (Einstellungen, Untertitel & Ton), three modes:
/// - `.pick`: a settings row, its symbol, its name and, dim on the right, what is set; the picked row is lit (it owns the
///   choices beside it); a row that opens a page carries a chevron instead of a value.
/// - `.choice`: the check mark in its column, the word, a dim detail on the right; the chosen one lit.
/// - `.quiet`: a rare action, small and quiet (Problem melden).
public struct SwiftlyPlayerSheetListRow: View {
    public enum Mode: Sendable, Equatable {
        case pick(symbol: String, value: String?, opens: Bool)
        case choice(detail: String?)
        case quiet(symbol: String)
    }
    /// The list's text inset, row height and the corner of a lit row (the sheet owns them).
    public struct Metrics: Sendable, Equatable {
        public let pad: CGFloat, height: CGFloat, radius: CGFloat
        public init(pad: CGFloat, height: CGFloat, radius: CGFloat) { self.pad = pad; self.height = height; self.radius = radius }
    }
    @Environment(\.swiftlyMenuLook) private var look
    private let mode: Mode
    private let label: String
    private let on: Bool
    private let metrics: Metrics
    private let action: () -> Void

    public init(_ mode: Mode, label: String, on: Bool, metrics: Metrics, action: @escaping () -> Void) {
        self.mode = mode; self.label = label; self.on = on; self.metrics = metrics; self.action = action
    }

    public var body: some View {
        switch mode {
        case let .pick(symbol, value, opens):
            Button(action: action) {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    look.icon(symbol, 18 * SwiftlyPending.sheetTV).font(.system(size: SwiftlyTokens.Size.sheetRowSymbolFont * SwiftlyPending.sheetTV, weight: .medium))
                        .frame(width: SwiftlyPending.playerSheetCheckColumn)
                        .foregroundStyle(on ? SwiftlyTokens.Colors.textPrimary.color : SwiftlyPending.playerSheetSegmentInk.color)
                        .accessibilityHidden(true)
                    Text(verbatim: label).partFont(SwiftlyPending.playerSheetRowTextOn).lineLimit(1).layoutPriority(1)
                    Spacer(minLength: SwiftlyTokens.Spacing.sm)
                    if let value, !value.isEmpty {
                        Text(verbatim: value).partFont(SwiftlyPending.playerSheetRowText).lineLimit(1)
                            .foregroundStyle(on ? SwiftlyTokens.Colors.textPrimary.color : SwiftlyPending.playerSheetDim.color)
                    }
                    if opens {
                        look.icon("chevron.right", 16 * SwiftlyPending.sheetTV).font(.system(size: SwiftlyTokens.Size.sheetChevronFont * SwiftlyPending.sheetTV, weight: .semibold))
                            .foregroundStyle(SwiftlyPending.playerSheetDim.color).accessibilityHidden(true)
                    }
                }
                .lit(on, metrics)
            }
            .sheetRowStyle(metrics.radius)
            .accessibilityAddTraits(on ? .isSelected : [])
        case let .choice(detail):
            Button(action: action) {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    look.icon("checkmark", 16 * SwiftlyPending.sheetTV).font(.system(size: SwiftlyTokens.Size.sheetCheckFontLarge * SwiftlyPending.sheetTV, weight: .bold))
                        .foregroundStyle(look.accent)
                        .opacity(on ? 1 : 0)
                        .frame(width: SwiftlyPending.playerSheetCheckColumn)
                        .accessibilityHidden(true)
                    Text(verbatim: label).partFont(on ? SwiftlyPending.playerSheetRowTextOn : SwiftlyPending.playerSheetRowText)
                        .lineLimit(1).layoutPriority(1)
                    Spacer(minLength: SwiftlyTokens.Spacing.sm)
                    if let detail, !detail.isEmpty {
                        Text(verbatim: detail).partFont(SwiftlyPending.playerSheetHint)
                            .foregroundStyle(SwiftlyPending.playerSheetDim.color).lineLimit(1)
                    }
                }
                .lit(on, metrics)
            }
            .sheetRowStyle(metrics.radius)
            .accessibilityAddTraits(on ? .isSelected : [])
        case let .quiet(symbol):
            Button(action: action) {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    look.icon(symbol, 14).font(.system(size: SwiftlyTokens.Size.sheetSmallSymbolFont, weight: .medium)).accessibilityHidden(true)
                    Text(verbatim: label).partFont(SwiftlyPending.playerSheetHint).lineLimit(1)
                    Spacer(minLength: 0)
                }
                .foregroundStyle(SwiftlyPending.playerSheetDim.color)
                .padding(.horizontal, metrics.pad + SwiftlyTokens.Size.insetFine)
                .frame(height: SwiftlyTokens.Size.sheetRowHeight)
                .contentShape(Rectangle())
            }
            .buttonStyle(.swiftlyPress(.standard))
        }
    }
}

private extension View {
    /// The press of a sheet row; on Apple TV the focus look of the TV's menus: a white surface, the words dark on it.
    @ViewBuilder func sheetRowStyle(_ radius: CGFloat) -> some View {
        #if os(tvOS)
        buttonStyle(SheetRowTVStyle(radius: radius))
        #else
        buttonStyle(.swiftlyPress(.standard))
        #endif
    }

    /// A pick or choice row: primary ink, the list inset, the row height and, when on, the quiet lit fill.
    func lit(_ on: Bool, _ m: SwiftlyPlayerSheetListRow.Metrics) -> some View {
        foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .padding(.horizontal, m.pad)
            .frame(height: m.height)
            .background {
                if on { RoundedRectangle(cornerRadius: m.radius, style: .continuous).fill(SwiftlyPending.playerSheetFillQuiet.color) }
            }
            .contentShape(Rectangle())
    }
}

// MARK: - Segment

/// A strip of single choices: 32 high, a quiet track, the chosen one lit and gliding.
/// The width a segment needs so that none of its equal-width items truncates ("Ende di…" is not allowed).
private struct SheetSegmentNeedKey: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

private struct SheetSegment: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Namespace private var glide
    let items: [SwiftlyMenuCapsule]
    let selected: String?
    let pick: (String) -> Void
    /// The strip's own width: it hugs its labels and reports it, so the group and its line are only as wide as the content.
    @State private var need: CGFloat = 0

    var body: some View {
        strip
            .fixedSize(horizontal: true, vertical: false)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { need = $0 }
            .preference(key: SheetSegmentNeedKey.self, value: need)
    }

    private var strip: some View {
        HStack(spacing: 2) {
            ForEach(items) { item in
                let on = item.id == selected
                Button { pick(item.id) } label: {
                    Text(verbatim: item.label).partFont(SwiftlyPending.playerSheetSegmentText)
                        .foregroundStyle(on ? SwiftlyTokens.Colors.textPrimary.color : SwiftlyPending.playerSheetSegmentInk.color)
                        .lineLimit(1)
                        .padding(.horizontal, SwiftlyPending.playerSheetSegmentPad)
                        .frame(height: SwiftlyPending.playerSegmentHeight - 4)
                        .background {
                            if on {
                                Capsule().fill(SwiftlyPending.playerSheetFillSelected.color)
                                    .matchedGeometryEffect(id: "lit", in: glide)
                            }
                        }
                        .contentShape(Capsule())
                }
                .buttonStyle(.swiftlyPress(.standard))
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(SwiftlyTokens.Size.insetFine)
        .frame(height: SwiftlyPending.playerSegmentHeight)
        .background(SwiftlyPending.playerSheetFillQuiet.color, in: Capsule())
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion), value: selected)
    }
}

// MARK: - The layouts

/// The level of the sheet as columns or as segment groups. `height` is what the sheet leaves for it; a long column scrolls on its own.
struct SwiftlySheetLayoutView: View {
    @Environment(\.swiftlyMenuBottomInset) private var bottomInset
    @Environment(\.swiftlySheetCentred) private var centred
    @Environment(\.swiftlyMenuLook) private var look
    let layout: SwiftlySheetLayout
    let height: CGFloat
    let act: (SwiftlyMenuAction) -> Void
    /// The natural height of each column's list: the list is only as tall as its rows, so the fixed rows follow the last
    /// row; a longer list stops where the sheet ends and scrolls.
    @State private var listHeights: [String: CGFloat] = [:]
    /// The heights of each column's caption and of its fixed rows (with the line and the bottom inset): what is left
    /// between them is the list's room, which shows whole rows only.
    @State private var captionHeights: [String: CGFloat] = [:]
    @State private var fixedHeights: [String: CGFloat] = [:]
    /// Columns whose list is scrolled to its last row (no fade at the foot then).
    @State private var listAtEnd: Set<String> = []
    /// The width each group's segment needs so no label truncates; a group grows past one column up to two for it.
    @State private var groupNeeds: [String: CGFloat] = [:]
    /// The width the groups have; lines are packed by what their segments need.
    @State private var available: CGFloat = 2 * SwiftlyPending.playerMenuColumnWidth + SwiftlyPending.playerSheetColumnGap

    var body: some View {
        switch layout {
        case let .columns(columns):
            // Side by side where each column keeps its minimum width (landscape, iPad); otherwise one under the other (portrait).
            ViewThatFits(in: .horizontal) {
                // Each column is a list of its own: the caption stays, the rows scroll between it and the fixed rows, and the
                // column is never wider than `playerMenuColumnWidth` (own lists with a start and an end, not
                // stretched across the screen).
                HStack(alignment: .top, spacing: SwiftlyPending.playerSheetColumnGap) {
                    // Centred in the sheet: the columns stay at most a column wide, the room left on a wide screen
                    // is shared by both sides instead of piling up on the right.
                    Spacer(minLength: 0)
                    ForEach(columns) { column in
                        VStack(alignment: .leading, spacing: 0) {
                            SheetCaption(text: column.title)
                                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { captionHeights[column.id] = $0 }
                            let room = listRoom(column)
                            ScrollView {
                                VStack(spacing: 0) { columnRows(column) }
                                    .scrollTargetLayout()
                                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { listHeights[column.id] = $0 }
                            }
                            .scrollBounceBehavior(.basedOnSize)
                            .scrollIndicators(.hidden)
                            .scrollTargetBehavior(.viewAligned)
                            .contentMargins(.bottom, column.fixedRows.isEmpty ? bottomInset : 0, for: .scrollContent)
                            // The list is as tall as its rows, or - when they do not fit - as many WHOLE rows as fit; the
                            // rest scrolls inside, never under the rows below.
                            .frame(height: room)
                            .mask(alignment: .top) {
                                VStack(spacing: 0) {
                                    Rectangle()
                                    if room != nil, !listAtEnd.contains(column.id), listFits(column) == false {
                                        LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom).frame(height: SwiftlyTokens.Size.sheetFadeHeight)
                                    }
                                }
                            }
                            .modifier(ListEndWatch { atEnd in
                                if atEnd { listAtEnd.insert(column.id) } else { listAtEnd.remove(column.id) }
                            })
                            if !column.fixedRows.isEmpty {
                                VStack(spacing: 0) {
                                    Rectangle().fill(SwiftlyTokens.Colors.colorSeparator.color).frame(height: SwiftlyTokens.Size.edgeLine)
                                    columnFixedRows(column)
                                }
                                .padding(.bottom, bottomInset)
                                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { fixedHeights[column.id] = $0 }
                            }
                        }
                        .frame(minWidth: SwiftlyPending.playerMenuColumnMin, maxWidth: SwiftlyPending.playerMenuColumnWidth, alignment: .topLeading)
                    }
                    Spacer(minLength: 0)
                }
                .frame(minWidth: CGFloat(columns.count) * SwiftlyPending.playerMenuColumnMin
                       + CGFloat(max(0, columns.count - 1)) * SwiftlyPending.playerSheetColumnGap)
                .frame(height: height, alignment: centred ? .center : .top)
                // Portrait: the first two columns side by side (Ton left, Untertitel right; "Warum sind die so
                // übereinander?"), the rest under them; all under each other only when even two do not fit.
                columnStack(columns, perRow: 2).frame(minWidth: SwiftlyPending.playerMenuColumnMin * 2 + SwiftlyPending.playerSheetColumnGap)
                columnStack(columns, perRow: 1)
            }
        case let .groups(groups, rows, buttons):
            // Every group and the rows beneath are at most a column wide ("Einstellungen … einfach nur
            // langgezogen"): two groups side by side where they fit, one under the other otherwise.
            ScrollView {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                    groupStack(groups)
                    if !buttons.isEmpty {
                        // Proper buttons (Gemeinsam schauen): the player's glass pills, side by side, left-aligned.
                        HStack(spacing: SwiftlyPending.playerControlGap) {
                            ForEach(buttons, id: \.id) { button in
                                SwiftlyPlayerPill(symbol: button.symbol, title: Text(verbatim: button.label),
                                                  icon: { look.icon($0, $1) }) { act(.footer(button.id)) }
                                    .accessibilityLabel(Text(verbatim: button.label))
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(.top, SwiftlyPending.playerSheetGroupGap)
                        .padding(.bottom, SwiftlyPending.playerSheetGroupGap - SwiftlyTokens.Spacing.xs)
                    }
                    ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                        SheetRow(row: row, last: true, act: act)
                            .frame(maxWidth: SwiftlyPending.playerMenuColumnWidth, alignment: .leading)
                    }
                }
                .frame(maxWidth: .infinity, minHeight: centred ? max(0, height - bottomInset) : nil, alignment: centred ? .center : .top)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.hidden)
            .contentMargins(.bottom, bottomInset, for: .scrollContent)
            .frame(height: height, alignment: .top)
            // The width the lines may use is the scroll view's, not the stack's own (which is as wide as its lines).
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { available = $0 }
        }
    }

    /// What the sheet leaves for the column's list: the height minus the caption and the fixed rows.
    private func listSpace(_ column: SwiftlySheetColumn) -> CGFloat? {
        guard let caption = captionHeights[column.id] else { return nil }
        return height - caption - (column.fixedRows.isEmpty ? 0 : (fixedHeights[column.id] ?? 0))
    }

    /// The list's own rows fit into its space (nothing to scroll).
    private func listFits(_ column: SwiftlySheetColumn) -> Bool? {
        guard let space = listSpace(column), let natural = listHeights[column.id] else { return nil }
        return natural + (column.fixedRows.isEmpty ? bottomInset : 0) <= space + 0.5
    }

    /// The list's height: its rows when they fit, else the largest whole number of rows that fits (`nil` until measured).
    private func listRoom(_ column: SwiftlySheetColumn) -> CGFloat? {
        guard let space = listSpace(column), let natural = listHeights[column.id], !column.rows.isEmpty else { return nil }
        let inset = column.fixedRows.isEmpty ? bottomInset : 0
        if natural + inset <= space + 0.5 { return natural + inset }
        let pitch = natural / CGFloat(column.rows.count)
        let whole = (max(space, pitch) / pitch).rounded(.down)
        return max(1, whole) * pitch
    }

    private func columnRows(_ column: SwiftlySheetColumn) -> some View {
        ForEach(Array(column.rows.enumerated()), id: \.offset) { index, row in
            SheetRow(row: row, last: index == column.rows.count - 1, act: act)
        }
    }

    private func columnFixedRows(_ column: SwiftlySheetColumn) -> some View {
        ForEach(Array(column.fixedRows.enumerated()), id: \.offset) { index, row in
            SheetRow(row: row, last: index == column.fixedRows.count - 1, act: act)
        }
    }

    /// The columns in lines of `perRow`, one scroll for all; a line's lone last column takes the whole width.
    private func columnStack(_ columns: [SwiftlySheetColumn], perRow: Int) -> some View {
        let lines = stride(from: 0, to: columns.count, by: perRow).map { Array(columns[$0..<min($0 + perRow, columns.count)]) }
        return ScrollView {
            VStack(alignment: .leading, spacing: SwiftlyPending.playerSheetGroupGap) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    HStack(alignment: .top, spacing: SwiftlyPending.playerSheetColumnGap) {
                        ForEach(line) { column in
                            VStack(alignment: .leading, spacing: 0) {
                                SheetCaption(text: column.title)
                                columnRows(column)
                                if !column.fixedRows.isEmpty {
                                    Rectangle().fill(SwiftlyTokens.Colors.colorSeparator.color).frame(height: SwiftlyTokens.Size.edgeLine)
                                    columnFixedRows(column)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .topLeading)
                        }
                    }
                }
            }
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollIndicators(.hidden)
        .contentMargins(.bottom, bottomInset, for: .scrollContent)
        .frame(height: height, alignment: .top)
    }

    /// As wide as its segment; a group with a hint under it at least one column, so the hint reads in a few lines.
    private func groupWidth(_ group: SwiftlySheetGroup) -> CGFloat {
        let one = SwiftlyPending.playerMenuColumnWidth
        let need = groupNeeds[group.id] ?? 0
        if need == 0 { return one }
        return group.hint == nil ? need : max(need, one)
    }

    /// The groups in lines, each line as many as fit by their content width (never stretched to fill a line).
    ///
    /// The lines form columns: the n-th group of every line stands at one shared left edge, the widest n-th group's (
    ///: BILD and QUALITÄT in the second column started at different x). A slot is as wide as the widest group in
    /// its column, so the packing counts that width, not the group's own; the segments inside keep hugging their labels.
    private func groupStack(_ groups: [SwiftlySheetGroup]) -> some View {
        let (lines, slots) = packed(groups)
        return VStack(spacing: SwiftlyPending.playerSheetGroupGap) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                HStack(alignment: .top, spacing: SwiftlyPending.playerSheetColumnGap) {
                    ForEach(Array(line.enumerated()), id: \.element.id) { slot, group in
                        VStack(alignment: .leading, spacing: 0) {
                            SheetCaption(text: group.title)
                            SheetSegment(items: group.items, selected: group.selected) { act(.capsule(group.id, $0)) }
                                .onPreferenceChange(SheetSegmentNeedKey.self) { groupNeeds[group.id] = $0 }
                            if let hint = group.hint {
                                Text(verbatim: hint).partFont(SwiftlyPending.playerSheetHint)
                                    .foregroundStyle(SwiftlyPending.playerSheetCaption.color)
                                    .frame(maxWidth: .infinity, alignment: .leading).padding(.top, SwiftlyTokens.Spacing.sm)
                            }
                        }
                        .frame(width: slots[slot], alignment: .topLeading)
                    }
                    Spacer(minLength: 0)
                }
            }
        }
    }

    /// The groups packed into lines, and the width of each column slot (the widest group that stands in it). Packing by
    /// the slot widths and the slot widths by the packing depend on each other, so the pass repeats until nothing moves
    /// (two passes in practice: the first packs by the groups' own widths, the second by the columns they made).
    private func packed(_ groups: [SwiftlySheetGroup]) -> (lines: [[SwiftlySheetGroup]], slots: [CGFloat]) {
        let gap = SwiftlyPending.playerSheetColumnGap
        /// The widest group of each column of `lines`.
        func widths(_ lines: [[SwiftlySheetGroup]]) -> [CGFloat] {
            var out: [CGFloat] = []
            for line in lines {
                for (i, group) in line.enumerated() {
                    if i < out.count { out[i] = max(out[i], groupWidth(group)) } else { out.append(groupWidth(group)) }
                }
            }
            return out
        }
        var slots: [CGFloat] = []
        var lines: [[SwiftlySheetGroup]] = []
        for _ in 0..<4 {
            lines = []; var line: [SwiftlySheetGroup] = []; var used: CGFloat = 0
            for group in groups {
                let w = max(groupWidth(group), line.count < slots.count ? slots[line.count] : 0)
                if !line.isEmpty, used + gap + w > available { lines.append(line); line = []; used = 0 }
                line.append(group); used += (line.count > 1 ? gap : 0) + w
            }
            if !line.isEmpty { lines.append(line) }
            let next = widths(lines)
            if next == slots { break }
            slots = next
        }
        // The slots always belong to the lines they are drawn with, even when the passes did not settle.
        return (lines, widths(lines))
    }
}

/// Reports whether a list is scrolled to its end (the fade under it goes then). macOS 14 has no scroll geometry: the fade stays.
private struct ListEndWatch: ViewModifier {
    let changed: (Bool) -> Void
    func body(content: Content) -> some View {
        if #available(iOS 18, macOS 15, tvOS 18, *) {
            content.onScrollGeometryChange(for: Bool.self) { g in
                g.contentOffset.y + g.containerSize.height >= g.contentSize.height - 1
            } action: { _, atEnd in changed(atEnd) }
        } else {
            content
        }
    }
}

#if os(tvOS)
/// **A sheet row under the remote's focus**: the white surface of the TV's menus behind it and its words dark (the light
/// scheme turns the primary ink dark); the text switches at once, only the surface fades.
struct SheetRowTVStyle: ButtonStyle {
    let radius: CGFloat
    func makeBody(configuration: Configuration) -> some View { Face(configuration: configuration, radius: radius) }

    private struct Face: View {
        let configuration: Configuration
        let radius: CGFloat
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        var body: some View {
            // The words dark on the white: every ink of the row multiplied down (the rows set their own white ink).
            configuration.label
                .colorMultiply(focused ? Color.swiftlyGrey(SwiftlyTokens.State.focusInkGrey) : .white)
                .background {
                    RoundedRectangle(cornerRadius: radius, style: .continuous).fill(SwiftlyPartsTheme.tvFocusWhite)
                        .opacity(focused ? 1 : 0)
                }
                // Focus lands at once, words and surface together: an inherited focus animation let the words' colour arrive
                // after the surface, so every step through a list looked late.
                .animation(nil, value: focused)
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
        }
    }
}
#endif
