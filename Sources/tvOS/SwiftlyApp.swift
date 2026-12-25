import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

@main
struct SwiftlyApp: App {
    // Onest for every part (without it the TV fell back to the system font).
    init() {
        // Before the first request (`SystemCache`). Less than on the phone: a TV has little memory.
        SystemCache.inMemoryOnly(bytes: 16 * 1024 * 1024)
        SwiftlyDesign.registerFonts(); TestPublicHosts.apply(); CorruptBundleHook.apply(); SubtitleStyle.fontSignIn()
    }

    var body: some Scene {
        WindowGroup { RootView().appOverlayLook() }
    }
}
