import SwiftUI
import SwiftlyDesign

@main
struct MusicApp: App {
    init() {
        SwiftlyDesign.registerFonts()
        CoverTintFeeder.shared.install()
    }

    @ViewBuilder private var root: some View {
        #if DEBUG
        if let kind = BlattHarness.requested { BlattHarness(kind: kind) } else { MusicRoot() }
        #else
        MusicRoot()
        #endif
    }

    var body: some Scene {
        WindowGroup {
            root
                // The whole app is dark; the plist sets the same for system UI.
                .preferredColorScheme(.dark)
                // The host loops of the core (accounts, network, the Start and sign-in models) and the player's
                // loops with the source of the mini player and the sheet; CarPlay starts the same ones.
                .task { AppCore.shared.startLoops() }
                #if DEBUG
                .task { CarBrowseHost.runHeadlessIfAsked() }
                .task { await ListScroll.runIfRequested() }
                .task { await SoftShadowCheck.runIfRequested() }
                .task { await IdleProbe.runIfRequested() }
                .task {
                    if AudioProof.requested { await AudioProof.run() } else if AudioProof.watching { await AudioProof.runWatching() }
                }
                #endif
        }
    }
}
