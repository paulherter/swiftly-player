import SwiftUI
import SwiftlyCore

@main
struct SwiftlyApp: App {
    init() { TestPublicHosts.apply(); CorruptBundleHook.apply() }

    var body: some Scene {
        WindowGroup { RootView() }
    }
}
