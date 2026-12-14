import SwiftUI
import SwiftlyCore

@main
struct SwiftlyApp: App {
    init() { TestPublicHosts.apply(); CorruptBundleHook.apply(); SubtitleStyle.fontSignIn() }

    var body: some Scene {
        WindowGroup { RootView().appOverlayLook() }
    }
}
