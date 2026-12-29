import SwiftlyDesign
import SwiftUI

// The TV draws its episode rows itself (focusable buttons, `SeerrEpisodeRow`); the file is in its target only so the
// shared files that name this layout behind `#if` stay in step (lint-project-targets).
#if !os(tvOS)

/// The row in which an episode and its placeholder sit: one layout so both have
/// the same dimensions.
struct EpisodesRowsLayout<Preview: View>: View {
    @Environment(\.wide) private var wide
    let title: Text
    let secondaryLine: Text
    var titleColor: Color = Theme.font
    /// The text is invisible but holds the row height; a loading field of its width
    /// lies on top.
    var placeholder = false
    /// The episode's description under the detail line, two lines at most; none for a row without one.
    var overview: String? = nil
    @ViewBuilder let preview: Preview

    var body: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.md) {
            preview

            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                title
                    // Title of a row with an image: 15 semibold. It used to be 14 medium, a size
                    // that appears in no step of the scale, which made the row quieter than any
                    // ordinary list row although it carries the same content.
                    // **Scaling, not fixed**: a row with an image is a list row, and lists
                    // follow the system font. Fixed on this page are the poster, the badges and the
                    // tabular file details.
                    .growing(SwiftlyTokens.TypeScale.bodyDefault.size, .semibold)
                    .foregroundStyle(placeholder ? .clear : titleColor)
                    .overlay { if placeholder { SwiftlySkeleton(corner: 3).padding(.vertical, SwiftlyTokens.Spacing.xs) } }
                    .multilineTextAlignment(.leading)
                    .lineLimit(2)
                    .truncationMode(.tail)

                secondaryLine
                    // The detail under the title grows with it, otherwise half the row would follow
                    // the system font and the other half not.
                    .growing(SwiftlyPending.metaLine)
                    .foregroundStyle(placeholder ? .clear : Theme.fontVeryQuiet)
                    .overlay { if placeholder { SwiftlySkeleton(corner: 3).padding(.vertical, SwiftlyTokens.Spacing.xs) } }

                if let overview, !placeholder {
                    Text(verbatim: overview)
                        .growing(SwiftlyPending.metaLine)
                        .foregroundStyle(Theme.fontVeryQuiet)
                        .multilineTextAlignment(.leading)
                        .lineLimit(2)
                }
            }

            Spacer(minLength: 0)
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.vertical, SwiftlyPartSpacing.Episodes.rowPadV)
    }
}

/// The episode rows one below the other, or in two columns where there is room for the texts.
///
/// **The width decides, not how the device is held**, so a split screen and a small window get the right one too. The
/// limit grows with the text size. Two columns take the page's width (`EpisodesColumnWidth`): inside the reading column a
/// row kept 150 pt for its words and cut longer titles.
struct EpisodesFlow<Row, ID: Hashable, Content: View>: View {
    @Environment(\.wide) private var wide
    /// 100 at the standard text size.
    @ScaledMetric(relativeTo: .body) private var textScale: CGFloat = 100
    @State private var place = EpisodesPlace<ID>()
    let rows: [Row]
    let id: KeyPath<Row, ID>
    /// The page's full width.
    let width: CGFloat
    @ViewBuilder let row: (Row) -> Content

    private var columns: Int {
        EpisodesColumnWidth.columns(usable: width - 2 * Theme.margin(wide: wide), textScale: textScale)
    }

    var body: some View {
        ScrollViewReader { page in
            // Each row carries the page margin on both sides; the spacing takes it back so 32 stay visible between them.
            EpisodesColumns(columns: columns, spacing: SwiftlyTokens.Spacing.cardGap - 2 * Theme.margin(wide: wide)) {
                ForEach(rows, id: id) { entry in
                    row(entry)
                        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .named(place.space)).midY } action: {
                            place.middles[entry[keyPath: id]] = $0
                        }
                }
            }
            .coordinateSpace(.named(place.space))
            .onGeometryChange(for: CGRect.self) { $0.bounds(of: .scrollView) ?? .zero } action: { place.sees($0) }
            // The list is twice as long or half as long now: the episode in the middle of the screen stays there.
            .onChange(of: columns) { _, _ in
                guard let id = place.kept else { return }
                Task { @MainActor in page.scrollTo(id, anchor: .center) }
            }
        }
    }
}

/// How wide the episode list may be: one column is for reading and stops at the reading column, two take the page's width.
struct EpisodesColumnWidth: ViewModifier {
    /// From this usable width (page without its two margins) at the standard text size on, two columns.
    /// Android's tablet uses the same two numbers.
    static let twoColumnsFrom: CGFloat = 840
    /// Two columns stop here, so a very wide window does not pull picture and words of a row apart.
    static let twoColumnsMost: CGFloat = 1000

    static func columns(usable: CGFloat, textScale: CGFloat) -> Int {
        usable >= twoColumnsFrom * max(1, textScale / 100) ? 2 : 1
    }

    @Environment(\.wide) private var wide
    /// 100 at the standard text size.
    @ScaledMetric(relativeTo: .body) private var textScale: CGFloat = 100
    /// The page's full width.
    let page: CGFloat

    func body(content: Content) -> some View {
        let margins = 2 * Theme.margin(wide: wide)
        let two = Self.columns(usable: page - margins, textScale: textScale) == 2
        content.frame(maxWidth: wide ? (two ? min(page - margins, Self.twoColumnsMost) : Theme.readWidth) + margins : .infinity,
                      alignment: .leading)
    }
}

/// Which episode stands in the middle of the screen. No view reads it, so scrolling redraws nothing.
@MainActor private final class EpisodesPlace<ID: Hashable> {
    let space = UUID()
    var middles: [ID: CGFloat] = [:]
    private(set) var kept: ID?
    private var width: CGFloat = 0
    private var turnedAt = Date.distantPast

    func sees(_ visible: CGRect) {
        // While the width changes, the page already stands somewhere else: what was there before counts.
        if visible.width != width {
            width = visible.width
            turnedAt = Date()
        }
        guard Date().timeIntervalSince(turnedAt) > 0.5 else { return }
        // Still at the head of the list: nothing to hold on to.
        guard visible.minY > 0 else { kept = nil; return }
        kept = middles.min { abs($0.value - visible.midY) < abs($1.value - visible.midY) }?.key
    }
}

/// Rows of equal width in one or two columns, read from left to right. Not lazy: the page builds its rows at once.
private struct EpisodesColumns: Layout {
    let columns: Int
    let spacing: CGFloat

    private func columnWidth(_ width: CGFloat) -> CGFloat {
        max(0, (width - spacing * CGFloat(columns - 1)) / CGFloat(columns))
    }

    private func heights(_ width: CGFloat, _ subviews: Subviews) -> [CGFloat] {
        stride(from: 0, to: subviews.count, by: columns).map { first in
            subviews[first ..< min(first + columns, subviews.count)]
                .map { $0.sizeThatFits(ProposedViewSize(width: columnWidth(width), height: nil)).height }.max() ?? 0
        }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions().width
        return CGSize(width: width, height: heights(width, subviews).reduce(0, +))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let column = columnWidth(bounds.width)
        var y = bounds.minY
        for (line, height) in heights(bounds.width, subviews).enumerated() {
            for place in 0 ..< columns where line * columns + place < subviews.count {
                subviews[line * columns + place].place(
                    at: CGPoint(x: bounds.minX + CGFloat(place) * (column + spacing), y: y), anchor: .topLeading,
                    proposal: ProposedViewSize(width: column, height: nil))
            }
            y += height
        }
    }
}
#endif
