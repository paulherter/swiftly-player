import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// The entries behind the More button.
///
/// **It opens at the trigger, not from the bottom.** On iPhone this is a sheet taking half
/// the screen; there the thumb is at the bottom and the way is short. On the TV the trigger
/// sits in the middle of the picture, and a panel sliding in from below would have nothing
/// to do with it. Three to five rows also cover no screen, which stays reserved for whole
/// views.
///
/// What is in it is **not** this view's business: the list comes in as `[TitleAction]`
/// and is the same everywhere.
struct TVActionPanel: View {
    let actions: [TitleAction]
    @Binding var opened: Bool
    /// **Which row is selected: it carries the accent.**
    ///
    /// Panels with a selection (filter, sort, library) used to show it only through the
    /// symbol: filled checkmark against empty circle, both in white. That is a shape step,
    /// and it survives three meters as little as a brightness step does, the same reason
    /// the selected filter chip carried the accent (see `SwiftlyChipStyle`). Since the chip's
    /// choice moved into this panel, the accent came with it.
    ///
    /// `nil` means a list of actions, no selection.
    var selected: Int? = nil
    /// **A heading before a row**: a divider with the title below. In the title menu of
    /// movies and series, "Bibliotheken" stands above the individual libraries, set apart
    /// from "Alle" and "Sammlungen", which are not libraries. The same heading as in
    /// `SwiftlySheet` on iPhone.
    var category: (Int) -> LocalizedStringKey? = { _ in nil }

    /// **The row focus starts on, and the list scrolls to.** The first one unless the caller
    /// knows better: with ten seasons the panel opens on the running one, which may sit
    /// below the edge. Unlike `selected` it changes nothing about how a row looks.
    var start = 0

    /// Focus has to move in when the panel opens. tvOS does not move it by itself while the
    /// trigger stays, and it does.
    @FocusState private var focus: Int?
    /// How far down the page the panel may reach, set by `panel(under:)`.
    @Environment(\.panelRoom) private var room

    var body: some View {
        // **Scrolls only when it has to.** A short list is laid out as before; once it is
        // taller than the room under the trigger, the same rows go into a scroll view that
        // ends at the title-safe edge. Focus then pulls the off-screen rows in by itself.
        Group {
            if contentHeight <= max(0, (room ?? .infinity) - 2 * Self.inset) {
                rows
            } else {
                ScrollViewReader { reader in
                    ScrollView(showsIndicators: false) { rows }
                        .task { reader.scrollTo(start, anchor: .center) }
                }
                .frame(height: max(0, (room ?? 0) - 2 * Self.inset))
            }
        }
        .frame(width: panelWidth)
        .padding(Self.inset)
        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
        // **Hairline, no shadow.** Depth comes from surface brightness: `erhoeht` is
        // already one step above the background. With radius 40 the shadow was the largest
        // in the app, contradicts the brand rule "no shadows, anywhere", and turns to mud
        // at three meters anyway.
        .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
        // Like the iPhone sheets: a 1 pt hairline (`margin`) instead of a shadow.
        .overlay(RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous)
            .strokeBorder(Theme.margin, lineWidth: 1).allowsHitTesting(false))
        .focusSection()
        .task { focus = start }
        .onExitCommand { opened = false }
    }

    /// Rows are 72 high; a heading adds about 80.
    private var contentHeight: CGFloat {
        CGFloat(actions.count) * 72 + CGFloat(actions.indices.filter { category($0) != nil }.count) * 80
    }

    private var rows: some View {
        VStack(alignment: .leading, spacing: 0) {
            // **By position, not by `TitleAction.id`.** That id is a fresh UUID every time the
            // list is built, and the page builds it on every redraw (the play-on poll redraws it
            // every few seconds). New ids mean new rows, inserted mid slide-up, and an inserted
            // row does not ride along with the card: it stands at its end place and fades in.
            ForEach(Array(actions.enumerated()), id: \.offset) { pair in
                if let over = category(pair.offset) {
                    VStack(alignment: .leading, spacing: 0) {
                        SeparatorLine()
                        Text(over)
                            .font(Theme.group)
                            .tracking(Theme.lockGroup)
                            .textCase(.uppercase)
                            .foregroundStyle(Theme.fontVeryQuiet)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, Self.categoryInset)
                            .padding(.top, Theme.railsHeaderPadding)
                            .padding(.bottom, SwiftlyTokens.TV.Spacing.xs)
                            .accessibilityAddTraits(.isHeader)
                    }
                }
                Button {
                    // Close first, then act: several actions open something themselves, and
                    // a sheet above an open sheet would be wrong.
                    opened = false
                    pair.element.perform()
                } label: {
                    let row = HStack(spacing: selected != nil ? 20 : 22) {
                        if selected != nil {
                            // Design: a 30 check in a 32 slot for the selected row, empty otherwise.
                            Image(icon: "checkmark", size: 30)
                                .opacity(pair.offset == selected ? 1 : 0)
                                .frame(width: 32)
                        } else {
                            Image(icon: pair.element.symbol)
                                .frame(width: 38)
                        }
                        // One line: the row is 72 high, a long season or library name wrapped out of it.
                        pair.element.label.lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    if pair.element.cautionary {
                        row.foregroundStyle(Theme.warning)
                    } else {
                        row
                    }
                }
                .buttonStyle(.tvRow(quiet: pair.offset != selected))
                .accessibilityAddTraits(pair.offset == selected ? .isSelected : [])
                .focused($focus, equals: pair.offset)
                .id(pair.offset)
            }
        }
        .frame(width: panelWidth)
    }

    /// Selection menus (sort, filter, library) are 420 wide in the design; action lists with
    /// longer labels keep the wide panel.
    private var panelWidth: CGFloat { (selected != nil ? Self.menuWidth : Self.width) - 2 * Self.inset }
    static let menuWidth: CGFloat = 420
    static let inset: CGFloat = 10

    /// **The width is fixed, the position is not.**
    ///
    /// Three to five rows with symbol and text need it; narrower, the longer labels wrap.
    /// The placement relies on it, so it lives here and not as a number in the `frame`.
    static let width: CGFloat = 620

    /// Space between trigger and panel.
    static let padding: CGFloat = 16

    /// The inset of the heading: the same as a row's text (`SwiftlyPlainRowTV`) and the
    /// `SeparatorLine`, so everything sits on one edge.
    static let categoryInset: CGFloat = 26

    /// **Which edge the panel hangs from under its trigger.**
    ///
    /// It aligns to the trigger's left edge. If the trigger is so far right that the panel
    /// would run out, it aligns to the right edge instead, which is what a menu on the Mac
    /// does. Finally it is clamped into the area: on the TV its edge is the title-safe
    /// area, and nothing beyond it is drawn.
    static func left(firer: CGRect, in area: CGSize) -> CGFloat {
        let left = firer.minX + width <= area.width
            ? firer.minX
            : firer.maxX - width
        return min(max(0, left), max(0, area.width - width))
    }
}
