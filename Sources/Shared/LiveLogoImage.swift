#if canImport(SwiftlyCore)
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// A channel's logo as the Live TV pages show it, on iPhone, iPad and Apple TV.
struct LiveLogoImage: View {
    let channel: LiveChannelCard
    let serverURL: URL?
    var width: CGFloat = 56
    var height: CGFloat = 40
    /// The logo's request came back without a picture: the initials tile stands in, like for a channel without a logo.
    @State private var logoMissing = false
    /// The initials' size: the phone's two steps, on the TV a third of the tile's height so they read from the sofa.
    private var initialsSize: CGFloat {
        #if os(tvOS)
        max(18, height / 3)
        #else
        width > 48 ? 13 : 11
        #endif
    }
    var body: some View {
        // **The logo sits freely on the page.** Channel logos are transparent PNGs; a colour plate behind them was the
        // design's placeholder for a missing logo, never meant for a real one. Only initials get a quiet surface.
        Group {
            if let logo = channel.logo, let url = URL(string: logo.url), !logoMissing {
                NetworkImage(url: url, art: .fit, displayEdge: max(width, height), onWithoutImage: { logoMissing = $0 })
            } else {
                Text(channel.initials).font(.app(size: initialsSize, weight: .semibold)).foregroundStyle(Theme.fontQuiet)
                    .lineLimit(1).minimumScaleFactor(0.8).padding(.horizontal, SwiftlyTokens.Spacing.xs)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
            }
        }
        .frame(width: width, height: height)
    }
}
#endif
