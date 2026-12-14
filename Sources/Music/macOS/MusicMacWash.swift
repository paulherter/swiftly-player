import SwiftUI
import SwiftlyDesign

/// **The cover colour wash under the top of an album or artist page** (the phone's `AlbumWash`, mood-mesh branch): the
/// shared page backdrop draws the title ground, the colour is the cover's mood mesh (`MoodReason`, computed by
/// `ImageTone` from the picture itself), running out into `Theme.reason`. Nothing shows until the colours exist.
struct MusicMacWash: View {
    let cover: URL?
    /// The height of the head above the run-out: the colour is full over it.
    var since: CGFloat = 320   // token-lint: allow head height, wash mesh

    var body: some View {
        Color.clear
            .overlay(alignment: .top) {
                SwiftlyPageBackdrop(.movie, since: since) {
                    MoodReason(url: cover, since: since)
                }
                .frame(maxWidth: .infinity)
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}
