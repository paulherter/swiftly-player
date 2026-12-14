import SwiftUI
import SwiftlyDesign

@main
struct MusicMacApp: App {
    static let mainWindow = "main"
    @NSApplicationDelegateAdaptor(MusicMacDelegate.self) private var delegateObj

    init() {
        SwiftlyDesign.registerFonts()
        CoverTintFeeder.shared.install()
    }

    var body: some Scene {
        Window("Swiftly Music", id: Self.mainWindow) {
            MusicMacRoot()
                // The whole app is dark, like on iPhone.
                .preferredColorScheme(.dark)
                .task { AppCore.shared.startLoops() }
                .frame(minWidth: 900, minHeight: 600)
                .background(MusicMacWindowSetup())
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1280, height: 800)
        .commands {
            MusicMacMenuBar()
            MusicMacPlayerCommands()
        }

        // Einstellungen (⌘,): the same topics as the phone, laid out like the Player Mac's settings.
        Settings {
            MusicMacSettings()
        }
        .windowResizability(.contentSize)
    }
}
