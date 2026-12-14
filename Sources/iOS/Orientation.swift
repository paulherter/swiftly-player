import AVFoundation
import OSLog
import SwiftlyDesign
import SwiftUI
import UIKit

/// Controls which orientations the app may rotate to.
///
/// On **iPhone** every page stays upright; only the player turns. The player has its own lock (`querformatFest`) so
/// the picture does not flip when the phone lies flat.
///
/// On **iPad** this class does nothing, by necessity: without
/// `UIRequiresFullScreen` the app counts as multitasking-capable, and such an
/// app must not force rotation, since it shares the screen with another app
/// that may want something else. `requestGeometryUpdate` is simply rejected
/// there, so the Info.plist set (all four orientations) applies.
@MainActor
final class Orientierung {
    static let shared = Orientierung()
    private init() {
        upright = Self.uprightStored
        // The settings switch writes `hochformatFest` through the core's store; follow it so the open page turns at once.
        NotificationCenter.default.addObserver(forName: UserDefaults.didChangeNotification, object: nil,
                                               queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.uprightMaybeChanged() }
        }
    }

    private static var uprightStored: Bool { UserDefaults.standard.bool(forKey: "hochformatFest") }
    /// The last `hochformatFest` value this class acted on.
    private var upright: Bool

    private func uprightMaybeChanged() {
        let now = Self.uprightStored
        guard now != upright else { return }
        upright = now
        AppLog.writeOut("[Drehen] Seiten hochkant: \(now), Player offen: \(playerOpen)")
        applyPage()
        // Allowing landscape again does not turn a page the phone already holds sideways (measured in the simulator: the
        // window stayed upright); ask for the side the phone points to.
        guard !now, !playerOpen, !portraitHeld, Self.landscapeLockPossible else { return }
        let side: UIInterfaceOrientationMask? = switch UIDevice.current.orientation {
        case .landscapeLeft: .landscapeRight
        case .landscapeRight: .landscapeLeft
        default: nil
        }
        guard let side, let scene = UIApplication.shared.connectedScenes
            .compactMap({ $0 as? UIWindowScene }).first else { return }
        scene.requestGeometryUpdate(.iOS(interfaceOrientations: side))
    }

    /// Nothing is restricted on iPad, so the full mask is set from the start.
    private lazy var held: UIInterfaceOrientationMask = Self.pageBase

    /// What a page allows: upright only; the player is the one place that turns.
    static var pageBase: UIInterfaceOrientationMask { .portrait }

    /// All four on a tablet and on the Duo's inner display, where a locked
    /// portrait would waste half the screen; read live because the Duo changes
    /// display when it is folded.
    var allowed: UIInterfaceOrientationMask { Self.allowed(roomy: Theme.roomy, held: held) }

    /// iPad and the Duo's inner display follow the device (all four); the iPhone keeps what the player or page set.
    /// Keyed on `Theme.roomy` (idiom, then the screen's short side), never on a size class that can be regular for a
    /// moment during a transition.
    static func allowed(roomy: Bool, held: UIInterfaceOrientationMask) -> UIInterfaceOrientationMask { roomy ? .all : held }

    /// What an open player allows on a phone: landscape only with "Querformat fest", else both.
    static func playerMask(landscapeFixed: Bool) -> UIInterfaceOrientationMask {
        landscapeFixed ? .landscape : [.portrait, .landscape]
    }

    /// `demand: false` when a transition takes the rotation along itself
    /// (`PlayerFrame`); then only set the mask.
    func setDown(_ mask: UIInterfaceOrientationMask, demand: Bool = true) {
        // On iPad `allowed` stays at `.all`. Setting the mask anyway would make the
        // app delegate report it to iOS, and the app would no longer be
        // multitasking-capable.
        guard Self.landscapeLockPossible else { return }

        held = mask
        guard demand else { return }
        guard let scene = UIApplication.shared.connectedScenes
            .compactMap({ $0 as? UIWindowScene }).first else { return }
        scene.requestGeometryUpdate(.iOS(interfaceOrientations: mask)) { error in
            AppLog.writeOut("[Drehen] Anfrage \(mask.rawValue) abgelehnt: \(error.localizedDescription)")
        }
        scene.keyWindow?.rootViewController?
            .setNeedsUpdateOfSupportedInterfaceOrientations()
    }

    /// **A page that turns with the phone**: Live TV shows its programme grid in landscape (design "Quer: Raster").
    /// Outside the player the app is held in portrait, so without this the tab never saw a wide size. The player
    /// hands back to this mask when it closes.
    private lazy var pageMask: UIInterfaceOrientationMask = Self.pageBase
    private var playerOpen = false

    /// Pages that hold the turning right now (the tab's list/grid and the subpages pushed on it). A push hides the page below
    /// and shows the subpage in the same moment, so the set can be empty for an instant; taking the turning away is therefore
    /// decided after a short hop, when only a real leave (other tab, pop to a portrait page) still finds it empty.
    private var holders: Set<String> = []

    func page(turns: Bool, owner: String = "live") {
        AppLog.writeOut("[Drehen] Seite dreht mit: \(turns) (\(owner)), Player offen: \(playerOpen)")
        if turns { holders.insert(owner) } else { holders.remove(owner) }
        if turns { applyPage() } else {
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(300))
                self.applyPage()
            }
        }
    }

    private func applyPage() {
        // Pages never turn any more; `holders` stays only so callers need no change until they are removed.
        pageMask = Self.pageBase
        guard !playerOpen, !portraitHeld else { return }
        // Allowing more needs no rotation; taking landscape away turns the phone's picture back to portrait.
        setDown(pageMask, demand: pageMask == .portrait)
        if pageMask != .portrait {
            UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first?
                .keyWindow?.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations()
        }
    }

    /// Player open: may rotate.
    /// **Take over audio while a movie plays, otherwise share it.**
    ///
    /// The audio session is activated at launch and stays active. This is
    /// deliberate: activating it only at playback start could fail in the middle of
    /// the player animation, VLC then got a sample rate of 0 and the picture
    /// froze. Do not change that here.
    ///
    /// Only **whether it tolerates other audio** is toggled. With
    /// `.mixWithOthers`, Spotify or a voice message keeps playing while the app
    /// is open; otherwise opening the app paused them even when nothing was
    /// playing. Once a movie starts, audio is taken exclusively and the system
    /// pauses the other playback as expected.
    ///
    /// Changing the category of an already active session does not change its
    /// sample rate, so the VLC failure cannot come back this way.
    private func audioExclusive(_ exclusive: Bool) {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .moviePlayback,
                                    options: exclusive ? [] : [.mixWithOthers])
        } catch {
            AppLog.writeOut("[Audio] umschalten fehlgeschlagen: \(error.localizedDescription)")
        }
    }

    /// **Stay in portrait during a handoff** ("continue watching here").
    /// The player opens beneath the card; rotation is allowed only once the card
    /// has zoomed onto the picture and is gone (``handoffShare(landscapeFixed:)``).
    /// Otherwise the page underneath rotated along with it.
    private(set) var handoffHolds = false

    func holdHandoff() { handoffHolds = true }

    /// The card is gone: the player now rotates as its setting says.
    func handoffShare(landscapeFixed: Bool) {
        guard handoffHolds else { return }
        handoffHolds = false
        guard let frameRect = PlayerFrame.active else { return }
        playerOpened(landscapeFixed: landscapeFixed)
        frameRect.setNeedsUpdateOfSupportedInterfaceOrientations()
    }

    /// **The player fades in over the upright app first and turns only once it covers the screen.** Presenting and turning
    /// in one transition rotated the whole app behind the fading player - glow, header and bar shrank with hard edges
    /// `PlayerFrame.showItem` holds portrait for its fade and releases it in the present's completion.
    private(set) var openHolds = false

    /// The player holds portrait right now (a handover card, or its own fade-in).
    var portraitHeld: Bool { handoffHolds || openHolds }

    func holdOpen() { openHolds = true }

    /// The fade-in is done: the player now turns as its setting says. A no-op once the player closed meanwhile.
    /// `demand: false` when the caller turns the window itself (`PlayerFrame.turnIn`: one step behind the black cover).
    func releaseOpen(landscapeFixed: Bool, demand: Bool = true) {
        guard openHolds else { return }
        openHolds = false
        guard playerOpen, let frameRect = PlayerFrame.active else { return }
        // A handover hold without a handover card (the card never reported its end) must not keep the player portrait.
        if handoffHolds {
            AppLog.writeOut("[Drehen] alter Übergabe-Halt beim Öffnen gelöst")
            handoffHolds = false
        }
        playerOpened(landscapeFixed: landscapeFixed, demand: demand)
        frameRect.setNeedsUpdateOfSupportedInterfaceOrientations()
    }

    /// Whether opening the player now would turn the window (a phone, held upright): then it fades in upright first.
    static var openTurns: Bool {
        guard landscapeLockPossible, let scene = UIApplication.shared.connectedScenes
            .compactMap({ $0 as? UIWindowScene }).first else { return false }
        return scene.interfaceOrientation.isPortrait
    }

    func playerOpened(landscapeFixed: Bool, demand: Bool = true) {
        playerOpen = true
        audioExclusive(true)
        if portraitHeld {
            setDown(.portrait, demand: false)
            return
        }
        setDown(Self.playerMask(landscapeFixed: landscapeFixed), demand: demand)
    }

    /// Back to the app: portrait again.
    func playerClosed(demand: Bool = true) {
        handoffHolds = false
        openHolds = false
        playerOpen = false
        audioExclusive(false)
        pageMask = holders.isEmpty ? Self.pageBase : [.portrait, .landscape]
        setDown(pageMask, demand: demand)
    }

    /// Whether the lock can be offered at all. Not on iPad, where a switch with
    /// no effect is worse than none.
    ///
    /// **The single place that answers this.** It used to be spelled out three
    /// times (here, in `SettingsView` and `PlayerSettings`), each as its own
    /// `!Theme.atPad`, so a rule change would have left copies behind.
    static var landscapeLockPossible: Bool { !Theme.roomy }

    /// **Whether opening the player triggers a visible rotation.**
    ///
    /// Must be known **beforehand**. Measured in the simulator: if the orientation
    /// is already right, `viewWillTransition` never fires, so waiting for the
    /// callback would wait until the fallback timeout for nothing.
    ///
    /// Without a fixed landscape lock the mask allows both orientations and iOS
    /// forces nothing. On iPad the request is rejected anyway.
    @MainActor
    static func rotationWaits(landscapeFixed: Bool) -> Bool {
        guard landscapeLockPossible, landscapeFixed else { return false }
        guard let scene = UIApplication.shared.connectedScenes
            .compactMap({ $0 as? UIWindowScene }).first else { return false }
        return scene.interfaceOrientation.isPortrait
    }
}

/// **Reports the end of the rotation, an event SwiftUI lacks.**
///
/// Measured in the simulator with `requestGeometryUpdate` to landscape:
///
/// +31 ms   viewWillTransition, coordinator duration 300 ms
/// +33 ms   onGeometryChange already reports the final values
/// +349 ms  completion
///
/// So `onGeometryChange` and `interfaceOrientation` report the **layout**, not
/// the end; a latch on them opens too early. The transition coordinator calls
/// its `completion` only when the animation is done.
///
/// UIKit forwards `viewWillTransition` to an embedded child controller like
/// this, and also when the trigger is `requestGeometryUpdate` rather than a
/// physical rotation; this was measured, not assumed.
struct RotationListener: UIViewControllerRepresentable {
    let done: () -> Void

    func makeUIViewController(context: Context) -> Listener {
        let h = Listener(); h.done = done; return h
    }
    func updateUIViewController(_ vc: Listener, context: Context) { vc.done = done }

    final class Listener: UIViewController {
        var done: (() -> Void)?
        override func viewWillTransition(to size: CGSize,
                                         with koordinator: UIViewControllerTransitionCoordinator) {
            super.viewWillTransition(to: size, with: koordinator)
            koordinator.animate(alongsideTransition: nil) { [weak self] _ in
                self?.done?()
            }
        }
    }
}

/// Without a delegate iOS has nowhere to ask for the allowed orientations;
/// SwiftUI alone does not provide one.
final class SwiftlyAppDelegate: UIResponder, UIApplicationDelegate {

    private static let log = Logger(subsystem: "de.paulherter.swiftly", category: "start")

    /// **Esc, once for the whole app**: a menu command with the Escape key, which reaches the app wherever the focus is (a plain
    /// SwiftUI shortcut never arrived on the iPad, and one per layer closed two layers at once on the Mac). It closes the topmost
    /// layer (`EscapeLayers`: menu, sheet or cover, pushed page, player).
    @objc func swiftlyEscape() { EscapeLayers.shared.closeTop() }

    /// The menu bar: Esc (both platforms); on the Mac without what a document app brings along (duplicate, move, rename, export,
    /// the system help and the toolbar entries, which this app has no toolbar for): Pruefer Mac, FUNDE 9.
    override func buildMenu(with builder: UIMenuBuilder) {
        super.buildMenu(with: builder)
        guard builder.system == .main else { return }
        let esc = UIKeyCommand(title: String(localized: "Schließen"), action: #selector(swiftlyEscape), input: UIKeyCommand.inputEscape)
        esc.wantsPriorityOverSystemBehavior = true
        builder.insertChild(UIMenu(title: "", options: .displayInline, children: [esc]), atEndOfMenu: .file)
        #if targetEnvironment(macCatalyst)
        for id in [UIMenu.Identifier.help, .toolbar, .document, .newScene, .openRecent, .print, .share] {
            builder.remove(menu: id)
        }
        // `View` keeps Neu laden / Zurück (added by the app); the file menu keeps "Schließen" through the system.
        #endif
    }

    /// Set up the audio session once at launch.
    ///
    /// Doing it only at playback start put it in the middle of the player's
    /// transition animation. If `setActive` fails there, VLC's audio output gets
    /// a sample rate of 0 ("too low audio sample frequency"), delivers no clock,
    /// and the video waits for it.
    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil)
        -> Bool {
        growImageCache()
        // The subtitle font (Inter SemiBold) must be known to the process before the preview or the overlay asks for it; it was
        // registered by the VLC code, which is gone, so both fell back to a thin system font.
        SubtitleStyle.fontSignIn()
        #if DEBUG
        if CardsRun.an { CardsRun.start() }
        if BatteryRun.an { BatteryRun.start() }
        // Proof hook: `-SwiftlyLiveLandscape` turns the iPad simulator to landscape (simctl cannot rotate a device).
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveLandscape") {
            Task { @MainActor in
                // Twice: the second try lands after a page that lets the phone turn (Live TV, `-SwiftlyLiveSection 6`) has appeared.
                for pause in [1.5, 5.0] {
                    try? await Task.sleep(for: .seconds(pause))
                    (UIApplication.shared.connectedScenes.first as? UIWindowScene)?
                        .requestGeometryUpdate(.iOS(interfaceOrientations: .landscapeRight))
                }
            }
        }
        #endif

        let session = AVAudioSession.sharedInstance()
        do {
            // .playback + .moviePlayback: audio keeps playing when the window
            // shrinks, otherwise picture-in-picture would be silent.
            //
            // **At launch, though, with `.mixWithOthers`**, see `tonFreigeben`.
            // An active playback session otherwise claims audio exclusively, and iOS
            // paused Spotify or a voice message as soon as the app was merely opened,
            // with nothing playing here.
            try session.setCategory(.playback, mode: .moviePlayback, options: [.mixWithOthers])
            // **System alerts must not pause the movie.**
            //
            // Pulling down the notification center caused an audio interruption, which
            // paused playback (VLC reported `pausing` every time). Only leaving the
            // app for real should pause: backgrounded without picture-in-picture,
            // closed, or device off.
            //
            // `setPrefersNoInterruptionsFromSystemAlerts` exists for this. Apple's
            // documentation does not explicitly say the notification center is covered,
            // so the interruption reason is also logged instead of assumed.
            if #available(iOS 14.5, tvOS 14.5, *) {
                try? session.setPrefersNoInterruptionsFromSystemAlerts(true)
            }
            try session.setActive(true)
            Self.log.info("Tonsitzung aktiv · \(Int(session.sampleRate)) Hz · \(session.outputNumberOfChannels) Kanäle")
        } catch {
            Self.log.error("Tonsitzung: \(error.localizedDescription, privacy: .public)")
        }
        return true
    }
    /// Keep posters in memory instead of refetching them while scrolling.
    ///
    /// `AsyncImage` stores nothing itself; it relies entirely on
    /// `URLCache.shared`, whose default memory capacity (half a megabyte) is so
    /// small that the second row evicts the first. Scrolling back then refetches
    /// every poster. 64 MB holds a few hundred posters; the disk cache can be
    /// more generous since it is cheap.
    private func growImageCache() {
        // Must happen before the first request: `URLSession.shared` reads
        // `URLCache.shared` on first access and keeps whatever is set then.
        // `didFinishLaunching` is the earliest point where our code runs, before any
        // view and thus before any image.
        let cache = URLCache(memoryCapacity: 64 * 1024 * 1024,
                                diskCapacity: 512 * 1024 * 1024)
        URLCache.shared = cache
        Self.log.info("Bildspeicher: \(cache.memoryCapacity / 1024 / 1024) MB im Arbeitsspeicher")
    }

    func application(_ application: UIApplication,
                     supportedInterfaceOrientationsFor window: UIWindow?)
        -> UIInterfaceOrientationMask {
        MainActor.assumeIsolated { Orientierung.shared.allowed }
    }
}

/// Lets the horizontal scroll view of a row yield to the back gesture.
///
/// A `ScrollView(.horizontal)` swallows the drag from the left screen edge, so
/// the row scrolls instead of the page going back. In UIKit this is a one-liner,
/// `require(toFail:)`, but both recognizers must be reachable, hence this
/// detour via an embedded view.
///
/// Placed as a row background; from there it finds the enclosing scroll view
/// and the navigation's back recognizer.
struct EdgeGesturePreRank: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> UIViewController { Holder() }
    func updateUIViewController(_ vc: UIViewController, context: Context) {}

    private final class Holder: UIViewController {
        override func didMove(toParent parent: UIViewController?) {
            super.didMove(toParent: parent)
            // The view hierarchy exists only after being attached.
            DispatchQueue.main.async { [weak self] in self?.hookUp() }
        }

        private func hookUp() {
            guard let back = navigationController?.interactivePopGestureRecognizer
            else { return }

            // The *innermost* scroll view above us is the row's; the list's vertical one
            // is further out. Do not search by contentSize: it is still zero right after
            // attaching.
            var viewRef: UIView? = view.superview
            while let a = viewRef {
                if let scroll = a as? UIScrollView {
                    scroll.panGestureRecognizer.require(toFail: back)
                    return
                }
                viewRef = a.superview
            }
        }
    }
}

/// **Hide the system bar on the stack, not on each page.**
///
/// `.toolbar(.hidden, for: .navigationBar)` sits on every destination, yet a
/// system back button still flashed at the top when opening a detail page.
/// The modifier cannot prevent this: when pushing, UIKit creates the bar for
/// the new page, and SwiftUI hides it only after the destination's preference
/// is evaluated. One frame is drawn in between.
///
/// `setNavigationBarHidden` applies to the navigation controller, not a
/// page: once set, the bar stays away across all pushes, so it never appears
/// instead of being removed afterwards.
///
/// the way back belongs in the content, not in a system
/// bar. `DetailHeader` and `PagesArrow` carry it.
struct SystemBarDistance: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> UIViewController { Holder() }
    func updateUIViewController(_ vc: UIViewController, context: Context) {}

    private final class Holder: UIViewController {
        override func didMove(toParent parent: UIViewController?) {
            super.didMove(toParent: parent)
            navigationController?.setNavigationBarHidden(true, animated: false)
        }

        /// Also on the way back: SwiftUI restores the bar when a page is torn down
        /// if its preference goes with it.
        override func viewWillAppear(_ animated: Bool) {
            super.viewWillAppear(animated)
            navigationController?.setNavigationBarHidden(true, animated: false)
        }
    }
}
