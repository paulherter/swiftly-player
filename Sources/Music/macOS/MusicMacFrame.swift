import AppKit
import JellyfinKit
import SwiftUI
import SwiftlyMusicCore

/// **The frame of the Mac app** (the Player Mac's `MenuBar`, `ApplicationDelegate` and `WindowOpener`, in Music's size):
/// menu bar items, Dock menu, the way back to a closed window and the window's title and remembered frame.
/// Menu items only send what the window already does; they carry no logic of their own.
enum MusicMacCommand {
    static let go = Notification.Name("musicMacGo")

    @MainActor static func go(_ place: MusicPlace) {
        NotificationCenter.default.post(name: go, object: nil, userInfo: ["place": place.rawValue])
    }
}

/// Ablage, Darstellung, Fenster and Hilfe. "Wiedergabe" stays in `MusicMacPlayerCommands`.
struct MusicMacMenuBar: Commands {
    @Environment(\.openURL) private var open

    var body: some Commands {
        // One window only (the core is one session), so "new window" makes room for "Neue Playlist".
        CommandGroup(replacing: .newItem) {
            Button("Neue Playlist") { MusicMacNewPlaylist.shared.ask() }
                .keyboardShortcut("n", modifiers: .command)
        }
        // The system adds Vollbild to this menu by itself.
        CommandGroup(before: .toolbar) {
            Button("Start") { MusicMacCommand.go(.start) }.keyboardShortcut("1", modifiers: .command)
            Button("Bibliothek") { MusicMacCommand.go(.library) }.keyboardShortcut("2", modifiers: .command)
            Button("Suche") { MusicMacCommand.go(.search) }.keyboardShortcut("f", modifiers: .command)
            Button("Suche fokussieren") { MusicMacCommand.go(.search) }.keyboardShortcut("k", modifiers: .command)
            // The phone's pull to refresh on Start: the core loads the rails again.
            Button("Aktualisieren") { AppCore.shared.session.start.refresh() }.keyboardShortcut("r", modifiers: .command)
            Divider()
        }
        CommandGroup(after: .singleWindowList) { MusicMacWindowOpener() }
        CommandGroup(replacing: .help) {
            Button("Fehler melden") { open(MusicMacHelp.errorReport) }
            Button("Discord beitreten") { open(Community.discord) }
        }
    }
}

/// Same links as the phone's Hilfe page.
private enum MusicMacHelp {
    static var errorReport: URL {
        let info = Bundle.main.infoDictionary
        let line = "Swiftly Music \(info?["CFBundleShortVersionString"] as? String ?? "?") (Build \(info?["CFBundleVersion"] as? String ?? "?"))"
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return Community.errorReport(version: line, platform: "macOS \(v.majorVersion).\(v.minorVersion).\(v.patchVersion)")
    }
}

/// "Fenster > Swiftly Music": brings the window back when it was closed (`openWindow` does both).
struct MusicMacWindowOpener: View {
    @Environment(\.openWindow) private var openIt

    var body: some View {
        Button("Swiftly Music") { openIt(id: MusicMacApp.mainWindow) }
            .keyboardShortcut("0", modifiers: .command)
    }
}

/// "Neue Playlist": asks for the name, the core makes the playlist (the list refreshes by itself).
@MainActor
final class MusicMacNewPlaylist {
    static let shared = MusicMacNewPlaylist()
    private let edit = AppCore.shared.session.playlistEditModel()

    func ask() {
        guard AppCore.shared.session.isSignedIn else { return }
        // The same sheet as the add-to-playlist name question (drawn by the window's edit host).
        edit.ask(title: String(localized: "Neue Playlist"), button: String(localized: "Sichern")) { [edit] name in
            edit.create(name: name)
        }
    }
}

/// Keeps the app running when the window closes, and offers the Dock menu.
@MainActor
final class MusicMacDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ app: NSApplication) -> Bool { false }

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let menu = NSMenu()
        for (title, action) in [(String(localized: "Abspielen / Pause"), #selector(toggle)),
                                (String(localized: "Nächster Titel"), #selector(next)),
                                (String(localized: "Vorheriger Titel"), #selector(previous))] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            menu.addItem(item)
        }
        return menu
    }

    @objc private func toggle() { AppCore.shared.player.toggle() }
    @objc private func next() { AppCore.shared.player.next() }
    @objc private func previous() { AppCore.shared.player.previous() }
}

/// Gives the window its title and a remembered frame (position and size come back at the next start).
struct MusicMacWindowSetup: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async {
            guard let window = view.window else { return }
            window.title = "Swiftly Music"
            window.setFrameAutosaveName("SwiftlyMusicMain")
        }
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {}
}
