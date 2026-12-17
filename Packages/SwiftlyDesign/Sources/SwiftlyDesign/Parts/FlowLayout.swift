import SwiftUI

/// Lays its children out in rows left to right and starts a new row when the next one does not fit the offered width.
/// For fixed (non-scrolling) rows of chips, so a narrow window wraps them instead of pushing them out of the page.
public struct SwiftlyFlowLayout: Layout {
    public var spacing: CGFloat
    public var rowSpacing: CGFloat

    public init(spacing: CGFloat = SwiftlyTokens.Spacing.sm, rowSpacing: CGFloat = SwiftlyTokens.Spacing.sm) {
        self.spacing = spacing
        self.rowSpacing = rowSpacing
    }

    @Environment(\.layoutDirection) private var layoutDirection

    private struct Placed { var origin: CGPoint; var size: CGSize }

    private func arrange(width: CGFloat, subviews: Subviews) -> (items: [Placed], size: CGSize) {
        // A chip wider than the row is measured at the row width, so it truncates instead of overflowing.
        let sizes = subviews.map { $0.sizeThatFits(ProposedViewSize(width: width.isFinite ? width : nil, height: nil)) }
        let result = Self.arrange(sizes: sizes, width: width, spacing: spacing, rowSpacing: rowSpacing)
        return (zip(result.origins, sizes).map { Placed(origin: $0, size: $1) }, result.size)
    }

    /// Pure row-breaking math: a new row starts when the next item overshoots the width by more than 0.5 pt.
    static func arrange(sizes: [CGSize], width: CGFloat, spacing: CGFloat, rowSpacing: CGFloat) -> (origins: [CGPoint], size: CGSize) {
        var origins: [CGPoint] = []
        var x: CGFloat = 0, y: CGFloat = 0, rowHeight: CGFloat = 0, maxX: CGFloat = 0
        for size in sizes {
            if x > 0, x + size.width > width + 0.5 {
                x = 0
                y += rowHeight + rowSpacing
                rowHeight = 0
            }
            origins.append(CGPoint(x: x, y: y))
            x += size.width + spacing
            maxX = max(maxX, x - spacing)
            rowHeight = max(rowHeight, size.height)
        }
        return (origins, CGSize(width: maxX, height: y + rowHeight))
    }

    /// Mirrors a left-to-right x offset inside bounds for right-to-left layouts.
    static func x(origin: CGFloat, itemWidth: CGFloat, in bounds: CGRect, rtl: Bool) -> CGFloat {
        rtl ? bounds.maxX - origin - itemWidth : bounds.minX + origin
    }

    public func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(width: proposal.width ?? .infinity, subviews: subviews).size
    }

    public func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let result = arrange(width: bounds.width, subviews: subviews)
        let rtl = layoutDirection == .rightToLeft
        for (view, item) in zip(subviews, result.items) {
            let x = Self.x(origin: item.origin.x, itemWidth: item.size.width, in: bounds, rtl: rtl)
            view.place(at: CGPoint(x: x, y: bounds.minY + item.origin.y),
                       anchor: .topLeading, proposal: ProposedViewSize(item.size))
        }
    }
}
