import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyCore

/// **The rails of the empty Search page.** Trending, popular films and series, what is coming soon.
///
/// A title the own server has is a normal poster tile and opens its normal page; every other one is a
/// ``SeerrTile`` and opens the Seerr page. The rails and their headings come from the core; nothing is
/// drawn while Seerr is not connected, still loading, or has nothing (no heading, no grey block).
struct SeerrDiscoverView: View {
    let model: AppModel
    let flow: SeerrSearchFlow

    @Environment(\.wide) private var wide

    var body: some View {
        if flow.railsStand, let rails = flow.rails {
            VStack(alignment: .leading, spacing: Theme.railsSpacing) {
                ForEach(rails.rails, id: \.id) { rail in
                    self.rail(rail)
                }
            }
            .padding(.top, SwiftlyTokens.Spacing.sm)
            .transition(.opacity)
        }
    }

    private func rail(_ rail: SwiftlyCore.SeerrRail) -> some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            RailTitle(name: rail.title)
                .padding(.horizontal, Theme.margin(wide: wide))
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(rail.tiles) { card in
                        tile(card, row: "\(rail.id)")
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            .swiftlyNoScrollBars()
            // Room for a tile growing under the pointer (the rail cut the caption and the picture's corners).
            .swiftlyRailHoverRoom()
            .swiftlyNoScrollBars()
            .railPaging(.posters(wide: wide))
        }
    }

    @ViewBuilder
    private func tile(_ card: SwiftlyCore.SeerrTileCard, row: String) -> some View {
        let width = Theme.railsWidth(wide: wide)
        if case .title(let item)? = flow.own[card.id] {
            TitleLink(item) {
                SwiftlyTile(model: model, item: item, width: width)
            }
            .buttonStyle(Theme.PressButton())
            .swiftlyZoomSource(id: item.id, row: row)
        } else {
            SeerrTitleLink(card, row: row) {
                SwiftlyTile(card: card, width: width)
            }
            .buttonStyle(Theme.PressButton())
        }
    }
}
