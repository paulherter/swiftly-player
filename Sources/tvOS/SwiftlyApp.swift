import SwiftUI
import SwiftlyCore
import SwiftlyDesign

@main
struct SwiftlyApp: App {
    // Onest for every part (without it the TV fell back to the system font).
    init() { SwiftlyDesign.registerFonts(); TestPublicHosts.apply(); CorruptBundleHook.apply(); SubtitleStyle.fontSignIn() }

    var body: some Scene {
        WindowGroup { RootView().appOverlayLook() }
    }
}
