import SwiftUI

/// **Candidate B of the full player's transition**: the system's own zoom (`.fullScreenCover` +
/// `.navigationTransition(.zoom)`), the mini player as its source, as Apple Music does it on iOS 26. The system runs
/// the zoom, the interactive pull-down and the frame rate; the content is the same `NowPlayingSheet` at its open state.
/// Candidate A (the hand-made stage) stays compiled: set `on` to false.
enum MusicPlayerZoom {
    nonisolated(unsafe) static var on = true

    fileprivate static let sourceID = "music-player"
}

/// The mini player as the tile the player zooms out of.
struct MusicPlayerZoomSource: ViewModifier {
    let namespace: Namespace.ID

    func body(content: Content) -> some View {
        if MusicPlayerZoom.on, #available(iOS 18.0, *) {
            content.matchedTransitionSource(id: MusicPlayerZoom.sourceID, in: namespace) { source in
                // The pill's own corner: without it the player grew out of a square.
                source.clipShape(RoundedRectangle(cornerRadius: MiniLook.corner, style: .continuous))
            }
        } else {
            content
        }
    }
}

/// The cover that holds the open player. Does nothing while candidate A is selected.
struct MusicPlayerZoomCover: ViewModifier {
    @Binding var open: Bool
    let sheet: SheetState
    let now: NowPlayingSource?
    let geo: SheetGeometry
    let namespace: Namespace.ID
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        if MusicPlayerZoom.on {
            content.fullScreenCover(isPresented: $open) {
                if let now {
                    NowPlayingSheet(sheet: sheet, now: now, geo: geo)
                        .ignoresSafeArea()
                        .background(Theme.reason.ignoresSafeArea())
                        .modifier(ZoomDestination(namespace: namespace, reduceMotion: reduceMotion))
                        .onAppear { sheet.onClose = { open = false } }
                }
            }
        } else {
            content
        }
    }
}

private struct ZoomDestination: ViewModifier {
    let namespace: Namespace.ID
    let reduceMotion: Bool

    func body(content: Content) -> some View {
        if #available(iOS 18.0, *), !reduceMotion {
            content.navigationTransition(.zoom(sourceID: MusicPlayerZoom.sourceID, in: namespace))
        } else {
            content
        }
    }
}
