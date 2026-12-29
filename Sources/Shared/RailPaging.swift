import SwiftlyDesign
import SwiftUI

/// **How a row of tiles pages under the mouse** (F-595), as on Windows and Linux: a click on the arrow moves it by three tiles,
/// and an arrow stands only on a side where there is more. Pure, so it is tested without a window (`RailPagingTests`).
struct RailPaging: Equatable {
    /// One tile and the gap after it.
    let step: CGFloat
    /// The middle of the pictures, from the top of the row.
    let middle: CGFloat

    init(tile: CGSize, gap: CGFloat = Theme.tileSpacing) {
        step = tile.width + gap
        middle = tile.height / 2
    }

    static func posters(wide: Bool) -> RailPaging {
        RailPaging(tile: CGSize(width: Theme.railsWidth(wide: wide), height: Theme.railsHeight(wide: wide)))
    }

    static func landscape(wide: Bool) -> RailPaging {
        RailPaging(tile: CGSize(width: Theme.railsLandscapeWidth(wide: wide), height: Theme.railsLandscapeHeight(wide: wide)))
    }

    /// A row whose posters keep the tile's own width on every device.
    static var ownPosters: RailPaging { RailPaging(tile: SwiftlyTileMetrics.picture(.poster, AppTile.size, width: Theme.tileWidth)) }

    /// `gap`: the row's own, so a click ends at a portrait's edge.
    static func people(gap: CGFloat) -> RailPaging {
        RailPaging(tile: SwiftlyTileMetrics.picture(.person, AppTile.size), gap: gap)
    }

    /// Where the row stands: how far it is scrolled, and how far it can be.
    struct Place: Equatable {
        var offset: CGFloat = 0
        var limit: CGFloat = 0

        var ways: Ways { Ways(back: offset > 4, on: offset < limit - 4) }
    }

    struct Ways: Equatable {
        var back = false
        var on = false
    }

    func target(from place: Place, forward: Bool) -> CGFloat {
        min(max(place.offset + (forward ? 3 : -3) * step, 0), max(place.limit, 0))
    }
}

extension View {
    /// The paging arrows of a row, on its horizontal `ScrollView`. Only on the Mac and only under the pointer; elsewhere nothing.
    @ViewBuilder
    func railPaging(_ paging: RailPaging?) -> some View {
        #if targetEnvironment(macCatalyst)
        if let paging { modifier(RailPagingArrows(paging: paging)) } else { self }
        #else
        self
        #endif
    }
}

#if targetEnvironment(macCatalyst)
private struct RailPagingArrows: ViewModifier {
    let paging: RailPaging
    @State private var position = ScrollPosition()
    @State private var over = false
    @State private var ways = RailPaging.Ways()
    @State private var last = Last()

    /// The place at every step of the scroll; not observed, so scrolling draws nothing again.
    @MainActor private final class Last { var place = RailPaging.Place() }

    private static let side = CGFloat(34)

    func body(content: Content) -> some View {
        content
            .scrollPosition($position)
            .onScrollGeometryChange(for: RailPaging.Place.self) { row in
                RailPaging.Place(offset: row.contentOffset.x + row.contentInsets.leading,
                                 limit: row.contentSize.width + row.contentInsets.leading + row.contentInsets.trailing - row.containerSize.width)
            } action: { _, now in
                last.place = now
                if ways != now.ways { ways = now.ways }
            }
            .pointerCalm()
            .overlay(alignment: .topLeading) {
                ZStack { if over, ways.back { arrow(forward: false) } }
                    .swiftlyAnimation(SwiftlyMotion.hover, value: over && ways.back)
            }
            .overlay(alignment: .topTrailing) {
                ZStack { if over, ways.on { arrow(forward: true) } }
                    .swiftlyAnimation(SwiftlyMotion.hover, value: over && ways.on)
            }
            .onHover { over = $0 }
    }

    private func arrow(forward: Bool) -> some View {
        let label: LocalizedStringKey = forward ? "Weiterblättern" : "Zurückblättern"
        return Button {
            withAnimation(Theme.reveal) { position.scrollTo(x: paging.target(from: last.place, forward: forward)) }
        } label: {
            Image(icon: forward ? "chevron.right" : "chevron.left", size: SwiftlyTokens.TypeScale.bodyDefault.size)
                .font(.app(size: SwiftlyTokens.TypeScale.bodyDefault.size))
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                .frame(width: Self.side, height: Self.side)
                .swiftlyGlass(.knopf, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton(.glass))
        .accessibilityLabel(label)
        .overlay { RailScrollPass().accessibilityHidden(true) }
        .padding(.top, max(paging.middle - Self.side / 2, 0))
        .padding(.horizontal, SwiftlyTokens.Spacing.sm)
        .transition(.swiftlyFade)
    }
}

/// **A swipe or the wheel over an arrow belongs to the row under it.** The arrow lies over the row's scroll view, not in it, so
/// UIKit found only the page for a scroll there and the row stood still. This clear layer over the arrow names the row's own
/// scroll view for scroll events (its glide and its ends stay the system's) and is not there for anything else: click, press
/// and hover reach the button below.
struct RailScrollPass: UIViewRepresentable {
    func makeUIView(context: Context) -> Layer { Layer() }
    func updateUIView(_ view: Layer, context: Context) {}

    final class Layer: UIView {
        override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
            guard event?.type == .scroll, bounds.contains(point) else { return nil }
            return row(at: point)
        }

        /// The nearest scroll view under `point` that goes sideways: first beside this layer, then further out.
        func row(at point: CGPoint) -> UIScrollView? {
            var around = superview
            while let level = around {
                if let row = Self.row(in: level, at: convert(point, to: level)) { return row }
                around = level.superview
            }
            return nil
        }

        private static func row(in view: UIView, at point: CGPoint) -> UIScrollView? {
            guard !view.isHidden, view.alpha > 0.01 else { return nil }
            if let row = view as? UIScrollView, row.isScrollEnabled, row.bounds.contains(point), row.contentSize.width > row.bounds.width + 1 { return row }
            for child in view.subviews.reversed() {
                if let row = row(in: child, at: view.convert(point, to: child)) { return row }
            }
            return nil
        }
    }
}
#endif
