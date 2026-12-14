import SwiftUI
import SwiftlyDesign

/// The mini player of another device's playback as the tile the remote player zooms out of (the system's zoom, like
/// `MusicPlayerZoom` of Swiftly Music: it runs the grow, the way back and the interactive pull-down).
extension View {
    @ViewBuilder func remoteZoomSource(in namespace: Namespace.ID) -> some View {
        if #available(iOS 18.0, *) {
            matchedTransitionSource(id: "elsewhere-mini", in: namespace) { source in
                source.clipShape(RoundedRectangle(cornerRadius: SwiftlyMiniTheme.height / 2, style: .continuous))
            }
        } else { self }
    }

    @ViewBuilder func remoteZoomDestination(in namespace: Namespace.ID, reduceMotion: Bool) -> some View {
        if #available(iOS 18.0, *), !reduceMotion {
            navigationTransition(.zoom(sourceID: "elsewhere-mini", in: namespace))
        } else { self }
    }
}
