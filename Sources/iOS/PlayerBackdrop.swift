import SwiftUI
import SwiftlyDesign

/// The ground behind the player's picture: the title's artwork, blurred and dimmed, running out into black towards the
/// bottom. Shown in portrait and while the stream loads; landscape playback stays plain black (`PlayerScreen`).
struct PlayerBackdrop: View {
    let url: URL?
    /// The title's pictures already in memory, any size (`AppModel.playerBackdropStand`): drawn in frame 1.
    var stand: [URL] = []

    var body: some View {
        GeometryReader { geo in
            ZStack {
                SwiftlyTokens.Colors.baseBlack.color
                // A small copy scaled up: the blur has nothing fine to smear and costs nothing per frame.
                Picture(url: url, width: geo.size.width * 1.3, height: geo.size.height * 0.62, corner: 0, stand: stand) { Color.clear }
                    .blur(radius: SwiftlyTokens.Blur.genreImage.radius)
                    .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
                    .clipped()
                // Dim and run-out to black as one Metal-drawn layer. Left to SwiftUI's default path, the full-screen axial
                // gradient is painted by Core Graphics on the main thread (~50 ms per commit at 3x, again on every resize),
                // which showed as three late frames on the first open of the player.
                ZStack {
                    SwiftlyTokens.Colors.surfaceOverlay.color
                    LinearGradient(stops: [.init(color: .clear, location: 0.35),
                                           .init(color: SwiftlyTokens.Colors.surfaceBase.color, location: 0.8)],
                                   startPoint: .top, endPoint: .bottom)
                }
                .drawingGroup()
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
