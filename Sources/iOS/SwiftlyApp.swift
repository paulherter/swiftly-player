import SwiftUI
import SwiftlyCore
import SwiftlyDesign

@main
struct SwiftlyApp: App {
    @UIApplicationDelegateAdaptor(SwiftlyAppDelegate.self) private var delegate

    init() {
        #if DEBUG && targetEnvironment(macCatalyst)
        // **The owner's own Mac app never starts a fixture or proof run** (the app came up in the demo account after a test
        // launch with the real bundle id). A test copy must carry its own bundle id, and with it its own settings and keychain.
        if ["de.paulherter.swiftly", "de.paulherter.swiftly.catalysttest"].contains(Bundle.main.bundleIdentifier ?? ""),
           ProofIsolation.isProofRun(ProcessInfo.processInfo.arguments) {
            NSLog("Swiftly: refusing a fixture/proof launch with the real bundle id; build a copy with its own PRODUCT_BUNDLE_IDENTIFIER")
            exit(64)
        }
        #endif
        #if DEBUG
        // `-SwiftlyPlexCallbackProof`: the sign-in session's completion fired from a background queue (the XPC thread's way);
        // the lines go to the log and to `plex-callback.txt` in the temporary folder.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyPlexCallbackProof") {
            Task { @MainActor in
                PlexBrowser().proofFireOffMain { line in
                    print("[PlexProof] \(line)")
                    try? (line + "\n").appendLine(to: NSTemporaryDirectory() + "plex-callback.txt")
                }
            }
        }
        #endif
        SwiftlyDesign.registerFonts()
        // The first frame stands still: the blur veils wait for the first content frame (`RootView` releases them).
        MainActor.assumeIsolated {
            SwiftlyVeilGate.shared.hold()
            #if targetEnvironment(macCatalyst)
            CatalystTitleBar.hide()
            #endif
            // The "Wer schaut?" question is answered before the first frame, so the picker is in it (`WhoWatchesAtLaunch`).
            WhoWatchesAtLaunch.decideBeforeFirstFrame(AppModel.only)
        }
        TestPublicHosts.apply(); CorruptBundleHook.apply()
        #if DEBUG && SWIFTLY_FIXTURE_TRUST
        FixtureTrustLaunch.apply()
        #endif
        #if DEBUG || DEVLOG
        // Ghost-tap proof on the device: every touch and the zoom close's steps go to swiftly.log (fetch-log.sh).
        // No touch trace any more: it swapped UIApplication.sendEvent (titles open as covers since 09.12., no gate to watch).
        #endif
        // Back from the background: no recognizer may stay half-way. Runs in every build; the lines go to the log.
        MainActor.assumeIsolated { SwiftlyGestureRescue.log = { AppLog.writeOut($0) } }
        // The blur veils' few lines (a veil that had to be rebuilt, the self-test's numbers) go to the log too.
        MainActor.assumeIsolated { SwiftlyVeilWatch.report = { AppLog.writeOut("[Blur] \($0)") } }
        #if DEBUG
        // Developer builds measure once per launch, behind the app's own views, whether a blur pass holds its partial blur.
        MainActor.assumeIsolated { SwiftlyVeilSelfTest.run() }
        #endif
        NotificationCenter.default.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { SwiftlyGestureRescue.rescue(reason: "wieder aktiv") }
        }
        NotificationCenter.default.addObserver(forName: UIApplication.willResignActiveNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { AppLog.writeOut("[Gesten] inaktiv") }
        }
        #if DEBUG
        ScrollProbe.apply()
        ScrollMeter.apply()
        #if targetEnvironment(macCatalyst)
        ShotProbe.apply()
        MainActor.assumeIsolated { WindowFrames.apply() }
        #endif
        FrameProbe.apply()
        MainActor.assumeIsolated {
            LiveRun.snapAfterLaunch()
            #if targetEnvironment(macCatalyst)
            MacSteps.start()
            #endif
            // Proof of a kept sign-in: a few seconds after launch the run notes whether a session came back from the keychain;
            // `-SwiftlyProofSignOut` then signs it out again, so a test account never stays in an app someone else opens.
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyProofSession") {
                Task { @MainActor in
                    try? await Task.sleep(for: .seconds(8))
                    let m = AppModel.only
                    LiveRun.event(["kind": "session", "signedIn": m.session != nil, "user": m.session?.userName ?? ""])
                    if ProcessInfo.processInfo.arguments.contains("-SwiftlyProofSignOut"), m.session != nil {
                        m.signOut()
                        try? await Task.sleep(for: .seconds(2))
                        LiveRun.event(["kind": "signed-out", "signedIn": m.session != nil])
                    }
                }
            }
        }
        #endif
    }

    var body: some Scene {
        WindowGroup {
            #if BETA_REDIRECT
            BetaRedirectView()
            #else
            #if DEBUG
            if let scene = PlayerPreviewHost.requested { PlayerPreviewHost(scene: scene) } else { RootView().appOverlayLook().font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelField)) }
            #else
            RootView().appOverlayLook()
                // Text without its own font is Inter too, not SF.
                .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelField))
            #endif
            #endif
        }
            #if targetEnvironment(macCatalyst)
            // **The Mac's own menu bar** (Funde-2 row 9): no Format menu (nothing to format), no Help that leads nowhere;
            // reload and back with their usual keys. ⌘1–5 stay in the page (`MainView.keysAbbreviation`, which follows the sidebar).
            .commands {
                CommandGroup(replacing: .textFormatting) {}
                CommandGroup(replacing: .help) {}
                // The File menu of a document app (duplicate, move, rename, export) means nothing here.
                CommandGroup(replacing: .newItem) {}
                CommandGroup(replacing: .saveItem) {}
                CommandGroup(replacing: .importExport) {}
                CommandGroup(replacing: .printItem) {}
                CommandMenu("Gehe zu") {
                    goButton("Start", 0, "1")      // Region.start
                    goButton("Filme", 1, "2")      // Region.movies
                    goButton("Serien", 2, "3")     // Region.seriesList
                    goButton("Live TV", 6, "4")    // Region.liveTv
                    goButton("Anfragen (Bereich)", 7, "5")   // Region.requests
                    goButton("Merkliste", 5, "6")  // Region.watchlist
                    goButton("Downloads", 4, "7")  // Region.downloads
                    Divider()
                    Button("Zurück") { NotificationCenter.default.post(name: .swiftlyMacBack, object: nil) }
                        .keyboardShortcut("[", modifiers: .command)
                    Button("Neu laden") { AppModel.only.noteWatchStateChanged() }
                        .keyboardShortcut("r", modifiers: .command)
                    Divider()
                    goButton("Suchen", 3, "f")     // Region.search
                    Button("Einstellungen") { NotificationCenter.default.post(name: Notification.Name("swiftlyMacSettings"), object: nil) }
                        .keyboardShortcut(",", modifiers: .command)
                }
            }
            #endif
            // **Without this a background download is left hanging.**
            //
            // An 18 GB file does not download in the thirty seconds iOS gives an app in the
            // background; the background session therefore hands the transfer to a system
            // service that keeps running after the app is terminated. When it finishes, **iOS
            // relaunches the app just for this** and expects someone to look. Without this
            // line the launch leads nowhere: the finished file stays in Apple's staging area,
            // and the next opening starts the download from scratch.
            //
            // The identifier must be the same as in `DownloadManager`, hence taken from
            // there, not typed.
            .backgroundTask(.urlSession(DownloadManager.sessionId)) {
                // Merely waking up is enough: the session delivers its callbacks by itself as
                // soon as the model touches it. Nothing to do here, but the line must be there.
            }
    }
}

#if targetEnvironment(macCatalyst)
/// The Mac window of the iPad app shows no title next to its traffic lights: the page says where you are, as on the iPad. Set on every scene as it becomes active.
enum CatalystTitleBar {
    @MainActor private static var sizedOnce = false
    /// The smallest window, as the 77 % build had it (1024 × 700 points of iPad layout were 790 × 540 on the Mac screen): the window
    /// is measured on screen now, `MacScale` draws the page at 88 % inside it, so the layout is still wider than the iPad's compact.
    private static let smallest = CGSize(width: 790, height: 540)
    @MainActor static func hide() {
        SwiftlyMacPush.install()
        NotificationCenter.default.addObserver(forName: UIScene.didActivateNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated {
                for scene in UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }) {
                    scene.title = ""
                    scene.titlebar?.titleVisibility = .hidden
                    scene.titlebar?.toolbar = nil
                    // The strip macOS slides in when the pointer reaches the top (full screen) takes the window's look:
                    // dark like the app, never the light system bar.
                    scene.titlebar?.separatorStyle = .none
                    for window in scene.windows { window.overrideUserInterfaceStyle = .dark; TitleBarDoubleClick.install(on: window) }
                    // Never narrower than the iPad layout: a narrow window turned compact and drew the iPhone tab bar.
                    scene.sizeRestrictions?.minimumSize = Self.smallest
                    // Start size: wide enough for three or four tiles in a row (Optimize for Mac draws at 100 %; `MacScale` shrinks the drawing to 88 %). Once per launch,
                    // and only when the window came up smaller; a window the user made larger stays.
                    // (`requestGeometryUpdate(.Mac…)` does not move a Catalyst window; raising the minimum does.)
                    if !Self.sizedOnce, scene.coordinateSpace.bounds.width < 1280 {
                        Self.sizedOnce = true
                        scene.sizeRestrictions?.minimumSize = CGSize(width: 1280, height: 800)
                        Task { @MainActor in
                            try? await Task.sleep(for: .milliseconds(400))
                            scene.sizeRestrictions?.minimumSize = Self.smallest
                        }
                    }
                }
            }
        }
    }
}

/// **Double-click in the titlebar strip does what the system setting says** (#102). The app draws under the titlebar, so the
/// click reached the page and the window never zoomed. A double tap on the window in the top strip asks the AppKit window
/// for what System Settings > Desktop & Dock > "Double-click a window's title bar to" holds: Fill (zoom), Minimise, or nothing.
@MainActor final class TitleBarDoubleClick: NSObject, UIGestureRecognizerDelegate {
    private static let shared = TitleBarDoubleClick()
    private static let installed = NSHashTable<UIWindow>.weakObjects()
    /// The strip the traffic lights sit in.
    private static let strip: CGFloat = 28

    static func install(on window: UIWindow) {
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyNoTitleDouble") { return }
        #endif
        guard !installed.contains(window) else { return }
        installed.add(window)
        let tap = UITapGestureRecognizer(target: shared, action: #selector(doubleClicked))
        tap.numberOfTapsRequired = 2
        tap.cancelsTouchesInView = false
        tap.delegate = shared
        window.addGestureRecognizer(tap)
    }

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard let window = touch.window else { return false }
        let at = touch.location(in: window)
        // Beside the sidebar the top row's buttons reach into the strip: two quick clicks on them are no title bar click. The strip
        // above the row stays.
        let side = SwiftlyTokens.Size.sidebarIpad * MacScale.factor
        let overSidebar = window.effectiveUserInterfaceLayoutDirection == .rightToLeft ? at.x > window.bounds.width - side : at.x < side
        return at.y < (overSidebar ? Self.strip : SwiftlyTopRow.edge * MacScale.factor)
    }

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer,
                           shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    @objc private func doubleClicked() {
        guard let type = NSClassFromString("NSApplication") as? NSObject.Type,
              let app = type.value(forKey: "sharedApplication") as? NSObject,
              let window = (app.value(forKey: "keyWindow") as? NSObject) ?? (app.value(forKey: "windows") as? [NSObject])?.first
        else { return }
        switch UserDefaults.standard.string(forKey: "AppleActionOnDoubleClick") {
        case "None": return
        case "Minimize": window.perform(NSSelectorFromString("performMiniaturize:"), with: nil)
        default: Self.toggleFill(window)
        }
    }

    /// The frame the window had before "Fill" took the screen; the next double-click gives it back.
    private static var beforeFill: CGRect?

    /// **Fill and back, decided by the window's size**, not by AppKit's own zoom state. `performZoom:` asked the Catalyst window
    /// "are you zoomed?" and got yes at any size (measured: 1300 × 800 and the full screen both said yes), so a double-click
    /// went big, then did nothing, then big again (15.12.).
    private static func toggleFill(_ window: NSObject) {
        func rect(_ object: NSObject, _ key: String) -> CGRect? { (object.value(forKey: key) as? NSValue)?.cgRectValue }
        guard let frame = rect(window, "frame"), let screen = window.value(forKey: "screen") as? NSObject,
              let visible = rect(screen, "visibleFrame"),
              let method = class_getInstanceMethod(type(of: window), NSSelectorFromString("setFrame:display:animate:"))
        else { window.perform(NSSelectorFromString("performZoom:"), with: nil); return }
        typealias SetFrame = @convention(c) (AnyObject, Selector, CGRect, Bool, Bool) -> Void
        let set = unsafeBitCast(method_getImplementation(method), to: SetFrame.self)
        let filled = abs(frame.width - visible.width) < 12 && abs(frame.height - visible.height) < 12
        let target: CGRect
        if filled {
            target = beforeFill ?? CGRect(x: visible.midX - 640, y: visible.midY - 400, width: 1280, height: 800)
            beforeFill = nil
        } else {
            beforeFill = frame
            target = visible
        }
        set(window, NSSelectorFromString("setFrame:display:animate:"), target, true, true)
    }
}
#endif


#if DEBUG
private extension String {
    func appendLine(to path: String) throws {
        let url = URL(fileURLWithPath: path)
        if let h = try? FileHandle(forWritingTo: url) { h.seekToEndOfFile(); h.write(Data(utf8)); try h.close() }
        else { try write(to: url, atomically: true, encoding: .utf8) }
    }
}
#endif

@MainActor private func goButton(_ title: LocalizedStringKey, _ region: Int, _ key: KeyEquivalent) -> some View {
    Button(title) { NotificationCenter.default.post(name: Notification.Name("swiftlyMacGo"), object: nil, userInfo: ["region": region]) }
        .keyboardShortcut(key, modifiers: .command)
}

extension Notification.Name { static let swiftlyMacBack = Notification.Name("swiftlyMacBack") }
