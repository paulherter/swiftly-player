import SwiftUI
import SwiftlyMusicCore

/// **"Alle ›" of the Charts rail**: every ranked row the rail has, one under the other. The core has no list behind
/// the charts (they come from outside the library), so the page reads the rail's own tiles from Start.
struct ChartsAllScreen: View {
    let bottomClearance: CGFloat
    let back: () -> Void

    @Environment(\.musicPush) private var push
    private let start = AppCore.shared.session.start
    @State private var scroll = DeepScroll()
    @Environment(\.horizontalSizeClass) private var sizeClass

    var body: some View {
        let rail = start.rails.rails.first { $0.kind == .charts }
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                Text(verbatim: rail?.title ?? "Charts")
                    .font(Theme.titleLarge)
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                    .padding(.horizontal, Theme.edgeSpacing)
                    .padding(.bottom, 12)   // token-lint: allow title to list
                    .accessibilityAddTraits(.isHeader)
                ForEach(Array((rail?.tiles ?? []).enumerated()), id: \.element.rowKey) { index, tile in
                    ChartRow(rank: index + 1, tile: tile, trailingGap: 0) { ChartsRail.open(tile, push: { push($0) }) }
                        .padding(.leading, Theme.edgeSpacing)
                        .padding(.trailing, Theme.edgeSpacing - 8)   // token-lint: allow the ring box has its own 8 pt
                }
            }
            .musicReadColumn(wide: Theme.isWide(sizeClass))
            .padding(.bottom, bottomClearance)
        }
        .trackDeepScroll(scroll)
        .deepPageHeader(title: rail?.title ?? "Charts", scroll: scroll, back: back) {}
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Theme.reason.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
    }
}
