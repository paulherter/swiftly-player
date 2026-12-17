import AppKit
import SwiftUI
import SwiftlyCore

/// Entry point of the Mac version.
///
/// `hiddenTitleBar` lets content run up under the window buttons; the sidebar keeps
/// `Theme.titleHeight` free at the top so the wordmark does not sit under the three
/// dots. Without that, a grey bar would sit over everything, which does not fit a
/// flat, dark design.
@main
struct SwiftlyApp: App {

    /// Identifier of the one window. A constant so it is the same when opening from
    /// the menu and when explaining.
    static let mainWindow = "hauptfenster"

    /// **So that closing the window does not quit the app.**
    ///
    /// A `Window` without this delegate terminates the program as soon as its only
    /// window closes. That would be Apple's second permitted behaviour, but it is
    /// unusual for a player: Music, TV, VLC and IINA all stay running. With `false`
    /// the app stays in the Dock, and SwiftUI lists the closed window in the "Window"
    /// menu.
    @NSApplicationDelegateAdaptor(ApplicationDelegate.self) private var delegateObj

    init() {
        #if DEBUG
        // **A fixture or proof run never starts under the real bundle id**: its settings would land in the owner's real app (17.12.: a wrong
        // Seerr address after test runs). Debug builds carry their own id (project.yml); this stops one that does not.
        if Bundle.main.bundleIdentifier == "de.paulherter.swiftly", ProofIsolation.isProofRun(ProcessInfo.processInfo.arguments) {
            NSLog("Swiftly: refusing a fixture/proof launch with the real bundle id")
            exit(64)
        }
        #endif
        TestPublicHosts.apply()
        CorruptBundleHook.apply()
        // Page models of the core write their state through the slide gate (`InTravel`).
        PageLanding.gate = { InTravel.land($0) }
        // The first line of the file log (container `Documents/swiftly.log`): which build wrote it.
        let info = Bundle.main.infoDictionary
        AppLog.writeOut("[App] macOS \(info?["CFBundleShortVersionString"] as? String ?? "?") "
            + "(\(info?["CFBundleVersion"] as? String ?? "?")) gestartet · Log \(AppLog.path.path)")
        #if DEBUG
        // One-off clean-up of fixture accounts, then the process ends; see `PruneFixtureAccounts`.
        MainActor.assumeIsolated { PruneFixtureAccounts.runIfRequested() }
        // A look at the app's own work, see `WindowOffPull`. Development builds only, and
        // only a tick that watches one file.
        WindowOffPull.eavesdrop()
        // A measured scroll run when the environment requests it, see `ScrollProbe`.
        // Without the variable nothing happens.
        ScrollProbe.start()
        // The same for the transitions, see `MotionProbe`.
        MotionProbe.start()
        #endif
    }

    var body: some Scene {
        // **`Window`, not `WindowGroup`.** Two reasons, the second more important.
        //
        // 1. App Review rejected the app under guideline 4: "when the user closes the main
        // application window there is no menu item to re-open it." A `Window` is a single
        // named window; SwiftUI keeps it in the "Window" menu permanently, even when it is
        // closed. With `WindowGroup` that menu only listed the currently open windows.
        // 2. **This app cannot have two windows.** `AppModel` is `@State` in `RootView`;
        // every further window would get its own, i.e. a second, signed-out app inside the
        // same process. The "New Window" item was therefore already removed, and with it
        // the only way back. That is exactly the gap App Review saw.
        Window(Text(verbatim: "Swiftly"), id: Self.mainWindow) {
            RootView().appOverlayLook()
                .frame(minWidth: Theme.windowMinWidth, minHeight: Theme.windowMinHeight)
                // There is no light theme; the design is built for dark. Verbatim from the iPhone
                // version.
                .preferredColorScheme(.dark)
                .tint(Theme.accent)
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1440, height: 900)
        .commands { MenuBar() }
    }
}

/// The menu bar belongs to the Mac, but it offers **nothing** the UI does not also
/// show. It is a second route to the same actions, not a store of its own.
///
/// Commands therefore go through `AppCommand` as a message to the view instead of
/// carrying logic here.
/// What the frontmost window tells the menu bar: is a film playing, are downloads
/// available?
extension FocusedValues {
    @Entry var playerOpen: Bool?
    @Entry var downloadsAn: Bool?
    @Entry var watchlistShown: Bool?
    /// The player is open and no layer (tracks, episodes, settings) is up: only then do
    /// the plain-key items of "Wiedergabe" (Space, arrows, T) apply, so a layer keeps
    /// its keys.
    @Entry var playerKeysFree: Bool?
    /// Whether the section has a page to go back to / forward to; `nil` counts as yes,
    /// so the items work before the window publishes these.
    @Entry var canBack: Bool?
    @Entry var canForward: Bool?
    /// The page in front: does Play offer a choice of versions? `nil` when no detail page is in front.
    /// Enables "Fassung wählen…" in "Wiedergabe" (see ``VersionCommand``).
    @Entry var versionsOffered: Bool?
}

extension EnvironmentValues {
    /// Whether this page is the top one of its stack; the ones beneath answer no menu command.
    @Entry var pageOnTop: Bool = true
}

struct MenuBar: Commands {
    @FocusedValue(\.playerOpen) private var playerOpen
    @FocusedValue(\.downloadsAn) private var downloadsAn
    @FocusedValue(\.watchlistShown) private var watchlistShown
    @FocusedValue(\.playerKeysFree) private var playerKeysFree
    @FocusedValue(\.canBack) private var canBack
    @FocusedValue(\.canForward) private var canForward
    @FocusedValue(\.versionsOffered) private var versionsOffered
    /// The skip lengths from Settings, for the item names ("10 s zurück").
    @AppStorage("zurueckSek") private var backSeconds = 10
    @AppStorage("vorSek") private var forwardSeconds = 10
    /// The window's sidebar is folded away (View menu, ⌃⌘S); `MainView` reads the same key.
    @AppStorage(MainView.sidebarHiddenKey) private var sidebarHidden = false

    var body: some Commands {
        // Apple's defaults that are not needed: no filler items such as "Print" or "New".
        // **There is no new window**, see the reasoning at the scene: this app cannot have
        // two windows.
        CommandGroup(replacing: .newItem) {}

        // **The way back to the window.** App Review rejected the app exactly here: "when
        // the user closes the main application window there is no menu item to re-open it."
        //
        // Verified, not assumed: neither `WindowGroup` nor `Window` provides an item that
        // brings back a **closed** window by itself. `WindowGroup` only listed the open
        // windows, so the item vanished while the window was open. With `Window` the
        // "Window" menu was empty even with the window open, apart from "Minimize", "Zoom"
        // and "Bring All to Front". So it is provided here.
        CommandGroup(after: .singleWindowList) { WindowOpener() }

        // **The sidebar folds away like in every Mac app with one**: View menu, ⌃⌘S, the system's place and keys.
        CommandGroup(replacing: .sidebar) {
            Button(sidebarHidden ? "Seitenleiste einblenden" : "Seitenleiste ausblenden") {
                withAnimation(Theme.tokenPage) { sidebarHidden.toggle() }
            }
            .keyboardShortcut("s", modifiers: [.command, .control])
            .disabled(playerOpen == true)
        }

        // **Command-comma. Every Mac app has it.**
        //
        // Anyone looking for settings looks in the app menu first, under this shortcut,
        // as natural on the Mac as Command-W to close. Before this, the only route was the
        // profile page at the bottom of the sidebar. `.appSettings` is where AppKit expects
        // the item, so it appears where everyone looks.
        CommandGroup(replacing: .appSettings) {
            CommandButton("Einstellungen…", .settings, ",")
            Button("Profil wechseln") { CommandPost.dispatch(.switchProfile) }
                .keyboardShortcut("p", modifiers: [.command, .shift])
        }

        // **All sections, not three of six.** The sidebar has six; the menu offered Home,
        // Movies, Series and Search. Watchlist and Downloads could only be reached by
        // tabbing without a mouse, and there was no visible focus either.
        CommandMenu(Text("Gehe zu")) {
            CommandButton("Start",     .start,     "1")
            CommandButton("Filme",     .movies,     "2")
            CommandButton("Serien",    .seriesList,    "3")
            CommandButton("Live TV",   .live,    "l")
            CommandButton("Suche",     .search,  "f")
            CommandButton("Merkliste", .watchlist, "4")
                .disabled(watchlistShown == false)
            CommandButton("Downloads", .downloads, "5")
                .disabled(downloadsAn == false)
            Divider()
            CommandButton("Zurück", .back, "[")
                .disabled(canBack == false)
            Button("Vorwärts") { CommandPost.dispatch(.forward) }
                .keyboardShortcut("]", modifiers: .command)
                .disabled(canForward == false)
        }

        // **The player's keys, shown in the menu.** Space, arrows and T are plain keys, so
        // they only apply while the player is open and no layer is up (`playerKeysFree`);
        // otherwise they would swallow the keys of a focused list or button. Each item sends
        // the same message the key press does, so nothing runs twice.
        CommandMenu(Text("Wiedergabe")) {
            // The keyboard route to the Play button's right-click list: the same versions, as a dialog.
            Button("Fassung wählen…") { CommandPost.dispatch(.pickVersion) }
                .keyboardShortcut(.return, modifiers: .option)
                .disabled(!VersionCommand.isEnabled(offered: versionsOffered, playerOpen: playerOpen))
            Divider()
            Button("Abspielen/Pause") { CommandPost.dispatch(.playToggle) }
                .keyboardShortcut(.space, modifiers: [])
                .disabled(playerOpen != true || playerKeysFree == false)
            Button("\(backSeconds) s zurück") { CommandPost.dispatch(.playBack) }
                .keyboardShortcut(.leftArrow, modifiers: [])
                .disabled(playerOpen != true || playerKeysFree == false)
            Button("\(forwardSeconds) s vor") { CommandPost.dispatch(.playForward) }
                .keyboardShortcut(.rightArrow, modifiers: [])
                .disabled(playerOpen != true || playerKeysFree == false)
            Divider()
            Button("Ton und Untertitel") { CommandPost.dispatch(.playTracks) }
                .keyboardShortcut("t", modifiers: [])
                .disabled(playerOpen != true || playerKeysFree == false)
            Button("Vollbild") { CommandPost.dispatch(.playFullscreen) }
                .keyboardShortcut("f", modifiers: [.control, .command])
                .disabled(playerOpen != true)
            Button("Bild im Bild") { CommandPost.dispatch(.pictureInPicture) }
                .keyboardShortcut("p", modifiers: [.control, .command])
                .disabled(playerOpen != true)
            Divider()
            Button("Lauter") { CommandPost.dispatch(.louder) }.disabled(playerOpen != true)
            Button("Leiser") { CommandPost.dispatch(.quieter) }.disabled(playerOpen != true)
            Button("Ton aus") { CommandPost.dispatch(.muted) }.disabled(playerOpen != true)
        }
    }
}

/// What the menu bar can trigger. Deliberately small: every case has a visible
/// counterpart in the UI.
enum AppCommand: String {
    case start, movies = "filme", seriesList = "serien", live = "livetv", watchlist = "merkliste", downloads, search = "suche", back = "zurueck", settings = "einstellungen"
    /// Player only (the "Playback" menu).
    case playToggle = "spielUmschalten", playPause = "spielPause", playBack = "spielZurueck", playForward = "spielVor", playFullscreen = "spielVollbild", louder = "lauter", quieter = "leiser", muted = "stumm"
}

/// Menu commands added later; a separate enum so the exhaustive `switch` over
/// ``AppCommand`` in `MainView` stays as it is.
///
/// - `forward`, `switchProfile`: the window (`MainView`) listens, see
///   ``CommandPost/moreName``.
/// - `playTracks`: the player listens.
enum MenuCommand: String {
    case forward = "vor", switchProfile = "profilWechseln"
    case playTracks = "spielTon"
    /// "Fassung wählen…": the detail page in front opens its version list.
    case pickVersion = "fassungWaehlen"
    /// "Bild im Bild": the player puts the picture into the system window, or brings it back.
    case pictureInPicture = "bildImBild"
}

/// A menu item that sends its command as a message.
///
/// Via `NotificationCenter` rather than a shared state holder: the menu bar lives
/// outside any view, and with several windows there would be no way to decide which
/// one is meant. The frontmost listens, the others do not.
// lint-components: allow own hover/press visual, no package part mode yet (see report)
struct CommandButton: View {
    let label: LocalizedStringKey
    let command: AppCommand
    let keyButton: KeyEquivalent

    init(_ label: LocalizedStringKey, _ command: AppCommand, _ keyButton: KeyEquivalent) {
        self.label = label
        self.command = command
        self.keyButton = keyButton
    }

    var body: some View {
        Button(label) { CommandPost.dispatch(command) }
            .keyboardShortcut(keyButton, modifiers: .command)
    }
}

/// The wire between menu bar and view.
enum CommandPost {
    static let name = Notification.Name("de.paulherter.swiftly.kommando")

    static func dispatch(_ command: AppCommand) {
        NotificationCenter.default.post(name: name, object: nil,
                                        userInfo: ["k": command.rawValue])
    }

    /// The second wire, for ``MenuCommand``.
    static let moreName = Notification.Name("de.paulherter.swiftly.kommando.mehr")

    static func dispatch(_ command: MenuCommand) {
        NotificationCenter.default.post(name: moreName, object: nil,
                                        userInfo: ["k": command.rawValue])
    }

    static func receiveMore(_ post: Notification) -> MenuCommand? {
        guard let raw = post.userInfo?["k"] as? String else { return nil }
        return MenuCommand(rawValue: raw)
    }

    static func receive(_ postDirection: Notification) -> AppCommand? {
        guard let raw = postDirection.userInfo?["k"] as? String else { return nil }
        return AppCommand(rawValue: raw)
    }
}

/// Keeps the app running when its window closes, and makes sure the window is there after launch.
@MainActor
final class ApplicationDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ app: NSApplication) -> Bool { false }

    /// **The window must exist after launch, even when SwiftUI does not present it.**
    ///
    /// Measured: a second process of the same bundle id (started with `open -n` or the binary directly, while
    /// another copy runs or is still shutting down) never gets its `Window`: the main thread idles in
    /// `nextEvent`, `RootView` is never built (3 of 3 runs). Finder and `open` without `-n` hand the launch to
    /// the running copy instead, so a normal launch does not reach this; the proof runs did.
    /// One second after launch, a missing window is opened the same way as "Fenster > Swiftly".
    func applicationDidFinishLaunching(_ notification: Notification) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { MainActor.assumeIsolated { Self.ensureMainWindow() } }
    }

    static func hasMainWindow() -> Bool {
        NSApp.windows.contains { $0.identifier?.rawValue.hasPrefix(SwiftlyApp.mainWindow) == true }
    }

    static func ensureMainWindow() {
        guard !hasMainWindow() else { return }
        let others = NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier ?? "")
            .map(\.processIdentifier).filter { $0 != ProcessInfo.processInfo.processIdentifier }
        let seen = NSApp.windows.map { "\($0.identifier?.rawValue ?? "-")/\($0.isVisible ? "sichtbar" : "versteckt")" }
        AppLog.writeOut("[App] kein Fenster nach dem Start (andere Instanzen: \(others), Fenster: \(seen)); öffne es über Fenster > Swiftly")
        guard let menu = NSApp.windowsMenu,
              let index = menu.items.firstIndex(where: { $0.title == "Swiftly" && $0.keyEquivalent == "0" }) else {
            AppLog.writeOut("[App] Menüpunkt Fenster > Swiftly fehlt")
            return
        }
        menu.performActionForItem(at: index)
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            MainActor.assumeIsolated { AppLog.writeOut("[App] Fenster nach Nachöffnen: \(hasMainWindow() ? "da" : "fehlt")") }
        }
    }
}

/// "Window > Swiftly": brings the main window back when closed and to the front
/// when open. `openWindow` does both by itself.
///
/// A view of its own rather than a button in the `Commands` body: `openWindow` comes
/// from the environment, which only exists in a `View`.
struct WindowOpener: View {
    @Environment(\.openWindow) private var openIt

    var body: some View {
        Button { openIt(id: SwiftlyApp.mainWindow) } label: {
            Text(verbatim: "Swiftly")
        }
        .keyboardShortcut("0", modifiers: .command)
    }
}
