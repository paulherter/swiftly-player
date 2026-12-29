import SwiftlyDesign
import SwiftUI
import UIKit

/// **The player in its own UIKit frame - the app stays portrait.**
///
/// Previously the player hung on the page as a `fullScreenCover`, and rotation
/// went through the mask of the whole scene. On close the app behind was
/// still landscape and only rotated back afterwards; rotating early made
/// rotating and sliding away judder against each other.
///
/// Streaming apps do it this way: only the player controller allows
/// landscape, everything else is portrait. The turn never shares a transition with the fade: on show the frame fades in
/// over the upright app and turns once it covers the screen; on close it turns back while it still covers the screen and
/// fades out afterwards. The app below is never laid out or drawn in landscape.
///
/// On iPad it is the same frame (nothing turns there: all four orientations stay allowed).
final class PlayerFrame: UIHostingController<AnyView> {
    /// The frame currently shown - `PlayerScreen` closes through it.
    private(set) static weak var active: PlayerFrame?

    private var ended: (() -> Void)?
    /// The request this frame shows (`PlayerCover`); nil for live TV.
    private var request: UUID?
    /// The model that raises its end counter only after this frame's dismissal has ended (`AppModel.playerDismissal`).
    weak var dismissalWatcher: AppModel?
    /// The one close state (open / turning back / closing with its attempt count / gone). From the close on, the frame
    /// allows portrait only, like the pages: the turn back runs while the frame still covers the screen (`turning`), the
    /// dismissal afterwards has nothing left to rotate.
    private var phase = PlayerClosePhase.open
    /// Still open: no close has started yet.
    var isOpen: Bool { phase == .open }
    private var closes: Bool { phase != .open }
    /// In the window, or covered by a page it presented itself.
    var onScreen: Bool { viewIfLoaded?.window != nil || presentedViewController?.viewIfLoaded?.window != nil }
    #if DEBUG || DEVLOG
    private static var count = 0
    private let number: Int = { count += 1; return count }()
    /// For the log: which player of this run.
    var name: String { "Player \(number)" }
    #else
    var name: String { "Player" }
    #endif
    private var becameActive: NSObjectProtocol?
    isolated deinit {
        turnWatch?.cancel()
        if let becameActive { NotificationCenter.default.removeObserver(becameActive) }
    }

    /// **The open: black until the window is sideways.** The frame fades in as a black cover over the upright app (the
    /// player under it is laid out portrait, but never seen), then the window snaps to landscape behind the cover in one
    /// step and the cover fades away: the first player picture a person sees is landscape. Like the TV app: the turn
    /// happens behind the cover, never as a visible player that rotates.
    private var cover: UIView?
    /// The cover's fade-out runs (the cover stays referenced until it is gone, so the probe reads its drawn opacity).
    private var coverLifts = false
    /// The turn to landscape behind the cover runs (`turnIn`); `viewWillTransition`'s completion or the cap ends it.
    private var turnsIn = false
    private var turnInSide: UIInterfaceOrientationMask = .landscapeRight
    private var turnInStarted: CFTimeInterval = 0
    private var turnInAsks = 0
    /// Asks after the cover is gone (see `keepTurning`).
    private var lateAsks = 0
    /// `keepTurning` has its next look planned.
    private var netRuns = false
    private var turnWatch: Task<Void, Never>?
    private var landscapeFixed = false
    /// Turns iOS refused although nothing on our side stood against them, and the turns made with a window of their own (`TurnWindow`).
    private var refusals = 0
    private var helped = 0
    /// Asked to close while the window for the turn is up.
    private var closeWaits = false
    /// **The pages under the player, hidden while the window is sideways** (point 6). A title page
    /// is a full-screen cover, which leaves the page under it (the tab root) in the window: when the player turns the window,
    /// that page is laid out sideways behind the player, and a single frame of gap on the device shows it. Hidden from before
    /// the turn until the window and every page are upright again, nothing sideways can be drawn (lab `orient-lab`, C).
    private var hiddenPages: [UIView] = []
    private var turnInBegun = false
    /// How much of the cover is still drawn (1 = the player is hidden, 0 = no cover): the recede probe logs it per frame.
    var coverView: UIView? { cover }
    var coverOpacity: Float {
        guard let cover, cover.superview != nil else { return 0 }
        return (cover.layer.presentation() ?? cover.layer).opacity
    }

    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        closes ? .portrait : Orientierung.shared.allowed
    }

    /// A rotation of the frame itself ended: the turn back (`turning`) starts the fade-out, the turn in (`turnsIn`) lifts
    /// the cover.
    override func viewWillTransition(to size: CGSize, with coordinator: UIViewControllerTransitionCoordinator) {
        super.viewWillTransition(to: size, with: coordinator)
        PlayerLayoutLog.after(self, "transition to \(Int(size.width))x\(Int(size.height))", coordinator: coordinator)
        if turnsIn {
            SwiftlyRecedeLog.write("turn in runs \(coordinator.transitionDuration) s · animations \(UIView.areAnimationsEnabled)")
            coordinator.animate(alongsideTransition: nil) { [weak self] _ in self?.turnedIn("rotation applied") }
            return
        }
        guard phase == .turning else { return }
        PlayerCloseLog.write("turn back runs \(coordinator.transitionDuration) s · animations \(UIView.areAnimationsEnabled)")
        // Animations are off (`turnBack`): the turn is applied in one step; the completion follows right away.
        coordinator.animate(alongsideTransition: nil) { [weak self] _ in
            // Turned by the window of its own: that one goes first and reports then.
            if !TurnWindow.running { self?.turned("rotation applied") }
        }
    }

    /// The side the player turns to on open: the one the phone is held on; upright or flat, the home side right. Nil when
    /// nothing turns (no landscape lock and the phone upright: the player follows the phone, portrait included).
    static func openSide(landscapeFixed: Bool) -> UIInterfaceOrientationMask? {
        switch UIDevice.current.orientation {
        case .landscapeLeft: return .landscapeRight
        case .landscapeRight: return .landscapeLeft
        default: return landscapeFixed ? .landscapeRight : nil
        }
    }

    /// DEBUG A/B switch: the open as it was (no cover, the window turns animated after the fade-in).
    private static var openTurnVisible: Bool {
        #if DEBUG
        return ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_OPEN_TURN_VISIBLE"] != nil
        #else
        return false
        #endif
    }

    /// Lays the black cover over the player for the fade-in.
    private func addCover() {
        let black = UIView(frame: view.bounds)
        black.backgroundColor = .black
        black.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        black.isUserInteractionEnabled = false
        black.accessibilityIdentifier = "player-cover"
        view.addSubview(black)
        cover = black
    }

    /// The fade-in is done, the frame covers the screen: snap the window to `side` behind the cover, then lift the cover.
    /// Without animation, like `turnBack`: the turn is applied in one step. The rotation's completion (`viewWillTransition`)
    /// or the cap of 250 ms ends the turn; a window still upright after that is asked once more before the cover goes.
    private func turnIn(side: UIInterfaceOrientationMask?, landscapeFixed: Bool) {
        // Once: the present's completion and the hold cap both come here.
        guard !turnInBegun else { return }
        turnInBegun = true
        Orientierung.shared.releaseOpen(self, landscapeFixed: landscapeFixed, demand: side == nil)
        guard let side, let scene = view.window?.windowScene else {
            SwiftlyRecedeLog.write("turn in skipped side=\(side?.rawValue ?? 0)")
            liftCover()
            // No window yet to ask: ask once it has one.
            if side != nil {
                Task { @MainActor [weak self] in
                    try? await Task.sleep(for: .milliseconds(300))
                    self?.keepTurning("ohne Fenster")
                }
            }
            return
        }
        turnInSide = side
        turnInStarted = CACurrentMediaTime()
        if scene.interfaceOrientation.isLandscape {
            // The normal case: the present itself brought the window sideways.
            AppLog.writeOut("[Rahmen] quer gezeigt")
            SwiftlyRecedeLog.write("turned in with the present landscape=true ms=0")
            liftCover()
            return
        }
        // The present's completion comes before the scene reports its new side: the window is already wide. Asking now turns
        // nothing, so no rotation ends and the cover stayed for the whole cap.
        if Self.sceneCatchesUp(window: view.window?.bounds.size ?? .zero, side: side) {
            hidePages()
            awaitScene(scene)
            return
        }
        // Presented and still upright: ask now that nothing stands in the way; `turnedIn` starts the safety net if it is refused.
        askTurnIn(scene)
    }

    /// Whether the window already has the side the player opens on, so only the scene's own report is still missing.
    static func sceneCatchesUp(window: CGSize, side: UIInterfaceOrientationMask) -> Bool {
        window.width > window.height && !side.isEmpty && side.isSubset(of: .landscape)
    }

    /// Lifts the cover as soon as the scene reports landscape (measured: within 60 ms). A scene that stays upright for the
    /// cap is asked to turn like any upright one, with the same safety net after it.
    private func awaitScene(_ scene: UIWindowScene) {
        Task { @MainActor [weak self] in
            while let self, !self.closes {
                let ms = Int((CACurrentMediaTime() - self.turnInStarted) * 1000)
                if scene.interfaceOrientation.isLandscape {
                    AppLog.writeOut("[Rahmen] quer gezeigt · Szene nach \(ms) ms")
                    #if DEBUG
                    PlayerOpenProbe.write("mark turned with the present landscape=true \(CACurrentMediaTime())")
                    #endif
                    SwiftlyRecedeLog.write("turned in with the present landscape=true ms=\(ms)")
                    self.liftCover()
                    return
                }
                guard ms < 250 else { self.askTurnIn(scene); return }
                try? await Task.sleep(for: .milliseconds(8))
            }
        }
    }

    private func askTurnIn(_ scene: UIWindowScene) {
        turnsIn = true
        turnInAsks += 1
        if turnInAsks == 1, hiddenPages.isEmpty { hidePages() }
        SwiftlyRecedeLog.write("turn in asked side=\(turnInSide.rawValue) ask=\(turnInAsks) landscape=\(scene.interfaceOrientation.isLandscape)")
        UIView.setAnimationsEnabled(false)
        Self.refreshChain(scene)
        scene.requestTurn(turnInSide) { [weak self] error in
            AppLog.writeOut("[Rahmen] quer abgelehnt: \(error.localizedDescription)")
            SwiftlyRecedeLog.write("turn in refused: \(error.localizedDescription)")
            self?.countRefusal(error, scene)
            self?.reportRefusal(scene)
        }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(250))
            self?.turnedIn("cap")
        }
    }

    private func turnedIn(_ why: String) {
        UIView.setAnimationsEnabled(true)
        guard turnsIn else { return }
        turnsIn = false
        let landscape = view.window?.windowScene?.interfaceOrientation.isLandscape ?? false
        let ms = Int((CACurrentMediaTime() - turnInStarted) * 1000)
        AppLog.writeOut("[Rahmen] gedreht · quer \(landscape) · \(why) · nach \(ms) ms · Anfrage \(turnInAsks)")
        #if DEBUG
        PlayerOpenProbe.write("mark turned \(why) landscape=\(landscape) \(CACurrentMediaTime())")
        #endif
        SwiftlyRecedeLog.write("turned in \(why) landscape=\(landscape) ms=\(ms)")
        // Still upright: the cover goes all the same, a portrait player is better than a black screen. The turn is asked again.
        liftCover()
        if !landscape { keepTurning("nach dem Zeigen") }
    }

    /// **A landscape-fixed player must end up sideways**: the safety net for a player that is still upright after the present and
    /// its one ask (the system refused it), when the app comes back to the front, or that had no window when it was presented.
    private func keepTurning(_ why: String) {
        guard !turnsIn, !TurnWindow.running, let scene = view.window?.windowScene else { return }
        let landscape = scene.interfaceOrientation.isLandscape
        guard Self.asksAgain(landscape: landscape, asks: lateAsks, allowed: Orientierung.shared.allowed,
                             closing: closes) else { return }
        if turnInWithHelp(scene) { return }
        lateAsks += 1
        netRuns = true
        AppLog.writeOut("[Rahmen] noch hochkant · erneut quer (\(why), \(lateAsks))")
        Self.refreshChain(scene)
        scene.requestTurn(turnInSide) { [weak self] error in
            AppLog.writeOut("[Rahmen] quer abgelehnt (spät): \(error.localizedDescription)")
            self?.countRefusal(error, scene)
            if let self, self.lateAsks == 1 { AppLog.writeOut("[Rahmen] Ablehnung spät: " + Self.orientationReport(scene, frame: self)) }
        }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            self?.netRuns = false
            self?.keepTurning(why)
        }
    }

    /// A page on its way in or out: iOS refuses every turn meanwhile, and that passes.
    private var moving: Bool {
        transitionCoordinator != nil || presentingViewController?.transitionCoordinator != nil || presentedViewController?.transitionCoordinator != nil
    }

    private func countRefusal(_ error: any Error, _ scene: UIWindowScene) {
        guard TurnWindow.denied(error), TurnWindow.helps(refusals: 2, allowed: Orientierung.shared.allowed, inFront: TurnWindow.inFront(scene),
                                                         card: HandoffStage.shared.active, moving: moving) else { return }
        refusals += 1
    }

    /// **The window itself is locked** (F-425): asking again changes nothing, a window of its own turns the scene. At most twice until
    /// the app comes back to the front.
    private func turnInWithHelp(_ scene: UIWindowScene) -> Bool {
        guard helped < 2, landscapeFixed,
              TurnWindow.helps(refusals: refusals, allowed: Orientierung.shared.allowed, inFront: TurnWindow.inFront(scene),
                               card: HandoffStage.shared.active, moving: moving) else { return false }
        if hiddenPages.isEmpty { hidePages() }
        let count = refusals
        guard TurnWindow.turn(view.window, to: turnInSide, why: "\(count)-mal abgelehnt", ended: { [weak self] in
            // Whether it stays sideways without the window: another look, which asks again if not.
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .milliseconds(300))
                self?.keepTurning("nach dem Hilfsfenster")
            }
        }) else { return false }
        helped += 1
        refusals = 0
        return true
    }

    /// **The last safety net, whatever the cause** (F-425). `turnIn` and `keepTurning` only run once the present reports its end
    /// and only while the mask says landscape, so a hold or a mask left behind silenced them. This watch starts with the present
    /// and trusts neither: a player still upright a second later gets its mask set anew and is asked to turn again.
    ///
    /// It looks after 1 s, then every 3 s for about 10 s, and ends as soon as the player is sideways or closes. Time under a
    /// handover card or in the background does not count and nothing is touched then: there the player stands upright on purpose.
    static func needsTurnWatch(landscapeFixed: Bool, lockPossible: Bool) -> Bool { landscapeFixed && lockPossible }

    private func watchTurn() {
        turnWatch = Task { @MainActor [weak self] in
            var counted = 0, pause = 1
            while counted < 10 {
                try? await Task.sleep(for: .seconds(pause))
                guard !Task.isCancelled, let self, self.isOpen, PlayerFrame.active === self else { return }
                let fixed = UserDefaults.standard.object(forKey: "querformatFest") as? Bool ?? true
                guard Self.needsTurnWatch(landscapeFixed: fixed, lockPossible: Orientierung.landscapeLockPossible) else { return }
                guard !HandoffStage.shared.active, let scene = self.view.window?.windowScene,
                      scene.activationState == .foregroundActive else { pause = 1; continue }
                counted += pause
                pause = 3
                if scene.interfaceOrientation.isLandscape { return }
                self.turnAnyway(scene, after: counted)
            }
        }
    }

    private func turnAnyway(_ scene: UIWindowScene, after seconds: Int) {
        // An ask is under way and reports within 250 ms; the next look sees what came of it.
        guard !turnsIn, !TurnWindow.running else { return }
        AppLog.writeOut("[Rahmen] Wächter · nach \(seconds) s noch hochkant · Halte: \(Orientierung.shared.holdsText) · Rahmen: \(turnText)"
                        + " · " + Self.orientationReport(scene, frame: self))
        #if DEBUG || DEVLOG
        TurnReport.write(self, chosen: scene, title: "Wächter greift ein, \(seconds) s nach dem Öffnen")
        #endif
        Orientierung.shared.retake(for: self)
        lateAsks = 0
        let side = Self.openSide(landscapeFixed: true) ?? .landscapeRight
        if !turnInBegun, cover != nil {
            // The present never reported its end: the turn behind the cover starts from here and lifts it.
            turnIn(side: side, landscapeFixed: true)
        } else if !netRuns {
            turnInSide = side
            keepTurning("Wächter")
        }
    }

    /// Whether a still-upright player asks to turn again: only when the player is landscape-only (the iPhone with
    /// "Querformat fest"; never the iPad or the Duo's inner display, where `allowed` is `.all`), not while closing, and
    /// at most `lateAskLimit` times (about 2.4 s).
    static let lateAskLimit = 8
    static func asksAgain(landscape: Bool, asks: Int, allowed: UIInterfaceOrientationMask, closing: Bool) -> Bool {
        !landscape && !closing && allowed == .landscape && asks < lateAskLimit
    }

    /// The cover fades out over the (now sideways) player.
    private func liftCover() {
        guard let cover, !coverLifts else { return }
        coverLifts = true
        SwiftlyRecedeLog.write("cover lifts")
        UIView.animate(withDuration: SwiftlyMotion.token(for: .quick).response, delay: 0, options: [.curveEaseOut]) {
            cover.alpha = 0
        } completion: { [weak self] _ in
            cover.removeFromSuperview()
            self?.cover = nil
            SwiftlyRecedeLog.write("cover gone")
        }
    }

    override var preferredInterfaceOrientationForPresentation: UIInterfaceOrientation {
        // If the phone is already held in landscape, open in that direction.
        // From a handover: portrait until the card is gone; on a plain open: portrait for the fade-in.
        if Orientierung.shared.portraitHeld { return .portrait }
        switch UIDevice.current.orientation {
        case .landscapeLeft: return .landscapeRight
        case .landscapeRight: return .landscapeLeft
        default: return Orientierung.shared.allowed == .landscape ? .landscapeRight : .portrait
        }
    }

    /// Logs where the frame landed, so a player stuck in portrait shows up in the log.
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        let scene = view.window?.windowScene
        AppLog.writeOut("[Rahmen] da · quer \(scene?.interfaceOrientation.isLandscape ?? false) · erlaubt \(supportedInterfaceOrientations.rawValue) · Geraet \(UIDevice.current.orientation.rawValue)")
        if becameActive == nil {
            // Back from the background with the player open and still upright: turn it now.
            becameActive = NotificationCenter.default.addObserver(forName: UIApplication.didBecomeActiveNotification,
                                                                  object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    self.lateAsks = 0
                    self.refusals = 0
                    self.helped = 0
                    self.keepTurning("aktiv")
                }
            }
        }
    }

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }

    /// How far the turn to landscape came, for the log.
    var turnText: String {
        "Phase \(phase) · Drehen begonnen \(turnInBegun) · läuft \(turnsIn) · Seite \(turnInSide.rawValue) · Anfragen \(turnInAsks) + \(lateAsks) spät"
            + " · abgelehnt \(refusalReported) · Decke \(cover != nil) · verborgene Seiten \(hiddenPages.count) · Animationen \(UIView.areAnimationsEnabled)"
            + " · gezeigt von \(presentingViewController.map { String(String(describing: type(of: $0)).prefix(40)) } ?? "niemand")"
    }

    /// Shows the player over the topmost controller.
    /// - Parameter `calm`: no cross-fade - from a handover, where the player
    /// opens under the card and is only visible with its zoom.
    /// The turn was refused for 15 s and on the next open too („unterstützt: portrait“) while this
    /// frame and the app delegate both allowed landscape. Logs once per open who answers for the scene: every window with its
    /// root, every presented controller with its style, state and mask, so the device log names the one that says portrait.
    private var refusalReported = false
    private func reportRefusal(_ scene: UIWindowScene) {
        guard !refusalReported else { return }
        refusalReported = true
        AppLog.writeOut("[Rahmen] Ablehnung: " + Self.orientationReport(scene, frame: self))
    }

    static func orientationReport(_ scene: UIWindowScene, frame: UIViewController?) -> String {
        func mask(_ m: UIInterfaceOrientationMask) -> String { "\(m.rawValue)" }
        var parts = ["Szenen \(UIApplication.shared.connectedScenes.count)",
                     "diese \(scene.session.role.rawValue) \(scene.activationState.rawValue)",
                     "erste \((UIApplication.shared.connectedScenes.first as? UIWindowScene) === scene ? "ja" : "nein")",
                     "App \(mask(Orientierung.shared.allowed))",
                     "quer \(scene.interfaceOrientation.isLandscape)"]
        for window in scene.windows {
            var line = "Fenster \(type(of: window)) Ebene \(Int(window.windowLevel.rawValue)) key \(window.isKeyWindow) versteckt \(window.isHidden)"
            var vc = window.rootViewController
            var depth = 0
            while let cur = vc, depth < 8 {
                line += " > \(String(String(describing: type(of: cur)).prefix(40)))[\(cur.modalPresentationStyle.rawValue)"
                    + " m\(mask(cur.supportedInterfaceOrientations))"
                    + (cur.isBeingPresented ? " kommt" : "") + (cur.isBeingDismissed ? " geht" : "")
                    + (cur === frame ? " RAHMEN" : "") + "]"
                vc = cur.presentedViewController
                depth += 1
            }
            parts.append(line)
        }
        return parts.joined(separator: " | ")
    }

    /// Tells every controller of the scene that the mask changed, not only this frame: a controller further down the chain
    /// can still hold the old answer after the app came back from the background.
    static func refreshChain(_ scene: UIWindowScene) {
        for window in scene.windows {
            var vc = window.rootViewController
            while let cur = vc {
                cur.setNeedsUpdateOfSupportedInterfaceOrientations()
                vc = cur.presentedViewController
            }
        }
    }

    /// The player that waits for a pulled page, until it opens or is called off.
    private static var waiting: UUID?
    /// Ends the live session whose player waits there; a page takes its request back itself.
    private static var waitingLiveEnded: (() -> Void)?

    /// Closes the player on screen, or calls off the one still waiting for a pulled page.
    static func closeActive() {
        callOffPulled()
        active?.close()
    }

    /// **A press on Play while the player before still closes** (F-614). The page under the leaving player takes the touch by then,
    /// so the press counts: it waits here and opens once the old player is gone. The last press wins.
    private struct AfterClose {
        /// A page's request, or for a player without one (live TV) an id for this place alone.
        let request: UUID
        let ofAPage: Bool
        let open: @MainActor () -> Void
        let ended: () -> Void
    }
    private static var afterClose: AfterClose?
    /// Orders from another device that replace the player right now (`PlayRequest.closeRunning`): they open next, nothing else.
    private static var ordersReplacing = 0

    /// An order from another device takes the place of the player: a press that waits for the same moment gives way.
    static func orderReplaces(_ running: Bool) {
        ordersReplacing += running ? 1 : -1
        if running { callOffAfterClose() }
    }

    /// The account changed: a player that still waits belongs to the one before.
    static func callOffWaiting() {
        callOffPulled()
        callOffAfterClose()
    }

    private static func callOffPulled() {
        let ended = waitingLiveEnded
        waiting = nil
        waitingLiveEnded = nil
        ended?()
    }

    private static func callOffAfterClose() {
        guard let gone = afterClose else { return }
        afterClose = nil
        gone.ended()
    }

    /// The live session ended while its player still waited: a player that is to come must not show a session that is over.
    static func callOffWaitingLive() {
        if afterClose?.ofAPage == false { callOffAfterClose() }
    }

    /// A page's request is gone: it no longer waits, and its player closes. The request of a player that is over ends late,
    /// it never closes the next one.
    static func requestGone(_ request: UUID?) {
        if let request {
            if afterClose?.request == request { afterClose = nil }
            if let shown = active, shown.request != request { return }
        }
        closeActive()
    }

    private static func openAfterClose(_ next: AfterClose, leaving: PlayerFrame?) {
        callOffAfterClose()
        afterClose = next
        AppLog.writeOut("[Rahmen] Öffnen wartet auf den schließenden Player")
        // Its page lets go of the remote control and the sound a moment after the frame is gone.
        let model = leaving?.dismissalWatcher
        Task { @MainActor [weak model] in
            let asked = CACurrentMediaTime()
            var goneAt: CFTimeInterval?
            while afterClose?.request == next.request {
                let now = CACurrentMediaTime()
                if active == nil {
                    let since = goneAt ?? now
                    goneAt = since
                    if (model?.remoteCommand == nil && !UprightGate.holds && !TurnWindow.running) || now - since > 2.5 {
                        afterClose = nil
                        next.open()
                        return
                    }
                } else if now - asked > 5 {
                    AppLog.writeOut("[Rahmen] Öffnen verworfen · der Player davor schließt nicht")
                    callOffAfterClose()
                    return
                }
                try? await Task.sleep(for: .milliseconds(16))
            }
        }
    }

    private static func pulledPage(from root: UIViewController) -> UIViewController? {
        var page = root.presentedViewController
        while let current = page, !current.isBeingDismissed { page = current.presentedViewController }
        return page
    }

    static func showItem(_ content: AnyView, landscapeFixed: Bool, calm: Bool = false, request: UUID? = nil,
                       file: String = #fileID, line: Int = #line, ended: @escaping () -> Void) {
        // A frame UIKit no longer presents (dropped dismiss) must not block every later player.
        if let stale = active, stale.presentingViewController == nil { active = nil }
        if let shown = active {
            // A page that appears again reports its request once more. The one on screen, and the one that waits already, stand:
            // taking them for a new press would end them.
            if let request, request == shown.request || request == afterClose?.request { return }
            if !shown.isOpen, ordersReplacing == 0 {
                openAfterClose(AfterClose(request: request ?? UUID(), ofAPage: request != nil, open: {
                    showItem(content, landscapeFixed: landscapeFixed, calm: calm, request: request, file: file, line: line, ended: ended)
                }, ended: ended), leaving: shown)
                return
            }
            AppLog.writeOut("[Rahmen] Öffnen verworfen · Player davor \(shown.isOpen ? "offen" : "schließt") · Ersatz \(ordersReplacing > 0)")
            // Neither a page's request nor a live session stays behind without a player.
            DispatchQueue.main.async { ended() }
            return
        }
        // The app is just being brought upright by a window of its own, the key one for that moment; the player belongs on the app's.
        if TurnWindow.running {
            if let request, request == afterClose?.request { return }
            openAfterClose(AfterClose(request: request ?? UUID(), ofAPage: request != nil, open: {
                showItem(content, landscapeFixed: landscapeFixed, calm: calm, request: request, file: file, line: line, ended: ended)
            }, ended: ended), leaving: nil)
            return
        }
        // Whatever opens now is the last word.
        callOffAfterClose()
        TurnWindow.nextPlayer()
        guard let scene = UIApplication.shared.connectedScenes
                .compactMap({ $0 as? UIWindowScene }).first,
              var top = scene.keyWindow?.rootViewController else {
            AppLog.writeOut("[Rahmen] Öffnen verworfen · kein Fenster")
            if request == nil { DispatchQueue.main.async { ended() } }
            return
        }
        // **A page under the finger** (pulled down, swiped back) has not decided yet whether it leaves. UIKit drops a present
        // that comes meanwhile: no player, and the app stayed sideways until a restart. The player waits for the finger, and for a
        // page let go until it is back in its place; a page that leaves is handled below.
        if let pulled = pulledPage(from: top)?.transitionCoordinator, pulled.isInteractive || pulled.isCancelled {
            callOffPulled()
            let wish = UUID()
            waiting = wish
            if request == nil { waitingLiveEnded = ended }
            AppLog.writeOut("[Rahmen] Öffnen wartet auf eine gezogene Seite")
            let again: @MainActor () -> Void = {
                guard waiting == wish else { return }
                waiting = nil
                waitingLiveEnded = nil
                showItem(content, landscapeFixed: landscapeFixed, calm: calm, request: request, file: file, line: line, ended: ended)
            }
            if pulled.isInteractive {
                pulled.notifyWhenInteractionChanges { _ in DispatchQueue.main.async { again() } }
            } else {
                pulled.animate(alongsideTransition: nil) { _ in DispatchQueue.main.async { again() } }
            }
            return
        }
        callOffPulled()
        // Never on a controller that is on its way out: a title cover closing (zoom back after a swipe, ~1 s) took the
        // player presented on it along when it left, so the phone turned and no player came.
        var leaving = false
        while let proceed = top.presentedViewController {
            if proceed.isBeingDismissed { leaving = true; break }
            top = proceed
        }
        if top.isBeingDismissed, let below = top.presentingViewController { top = below; leaving = true }
        if leaving { AppLog.writeOut("[Rahmen] Öffnen über schließender Seite · auf \(type(of: top)) umgelenkt") }

        // **Fade in upright, turn afterwards.** Presenting and turning in one transition rotated the whole app behind the
        // fading player, so glow, header and bar shrank with hard edges. Now the window stays portrait while
        // the player fades in - only the page content recedes under it (`SwiftlyPlayerPresentation`) - and turns once the
        // player covers the screen (present completion). A handover keeps its own hold.
        let turnsAfter = !calm && Orientierung.openTurns
        // Behind which the window turns: the cover is only laid when a turn comes (nothing to hide otherwise).
        let side = turnsAfter ? openSide(landscapeFixed: landscapeFixed) : nil
        // **With a turn coming the player is presented sideways.** There is no fade-in then: the black cover is up in the same
        // frame, and UIKit brings the window to the frame's preferred side as part of the present. No ask for the turn on the
        // way in: while a present runs the system refuses every ask („unterstützt: portrait“), and a player that relied on one
        // stayed upright (21.12.). Only a player that fades in over the upright app is held portrait until it covers the screen.
        let coverOnly = side != nil && !openTurnVisible
        // The player is built on fixed heights (pill, bar): the whole hosted hierarchy keeps the fixed-height cap.
        #if DEBUG
        PlayerOpenProbe.write("mark build begin \(CACurrentMediaTime())")
        #endif
        let frameRect = PlayerFrame(rootView: AnyView(content.swiftlyFixedHeightType()))
        #if DEBUG
        PlayerOpenProbe.write("mark build done \(CACurrentMediaTime())")
        #endif
        frameRect.ended = ended
        frameRect.request = request
        frameRect.landscapeFixed = landscapeFixed
        frameRect.modalPresentationStyle = .fullScreen
        // **Cross-fade instead of slide.** Sliding happens in the player's coordinate
        // system: in landscape it came in "from the bottom" - from the left in
        // portrait - and left going down in portrait. Different directions in and
        // out make no sense; a fade has no direction.
        frameRect.modalTransitionStyle = .crossDissolve
        frameRect.overrideUserInterfaceStyle = .dark
        frameRect.view.backgroundColor = .black
        // A player-only identifier: tests tell "the player is up" from any button that also exists outside it.
        frameRect.view.accessibilityIdentifier = "player"
        active = frameRect
        if !calm { Orientierung.shared.dropHandoff(for: frameRect) }
        if !coverOnly, turnsAfter { Orientierung.shared.holdOpen(frameRect) }
        // Open the mask first, then present: UIKit asks during the transition.
        Orientierung.shared.playerOpened(landscapeFixed: landscapeFixed, demand: false)
        #if DEBUG || DEVLOG
        TurnReport.watch(frameRect, chosen: scene, landscapeFixed: landscapeFixed,
                         opened: "\(frameRect.name) aus \(file):\(line) · ruhig \(calm) · dreht danach \(turnsAfter) · Seite \(side?.rawValue ?? 0) · über schließender Seite \(leaving)"
                             + " · auf \(String(describing: type(of: top)).prefix(40)) · Szene war \(scene.interfaceOrientation.rawValue) Zustand \(scene.activationState.rawValue)"
                             + " · Fenster \(scene.keyWindow.map { "\(Int($0.bounds.width))x\(Int($0.bounds.height))" } ?? "keins")")
        #endif
        let legacy = openTurnVisible
        if side != nil, !legacy { frameRect.addCover() }
        let rootProbe = RecedeRootProbe.start(window: scene.keyWindow, root: scene.keyWindow?.rootViewController, frame: frameRect)
        #if DEBUG
        _ = PlayerOpenProbe.start(window: scene.keyWindow, frame: frameRect)
        #endif
        SwiftlyPlayerPresentation.shared.setOpen(!calm, reduceMotion: UIAccessibility.isReduceMotionEnabled)
        top.present(frameRect, animated: !calm && !coverOnly) {
            #if DEBUG
            PlayerOpenProbe.write("mark present done \(CACurrentMediaTime())")
            #endif
            SwiftlyRecedeLog.write("present done turnsAfter=\(turnsAfter) side=\(side?.rawValue ?? 0) legacy=\(legacy)")
            // From here the frame covers the app: the probe goes on with the player's lines (window side, cover) until
            // the turn in and the cover's fade are over.
            rootProbe?.covered()
            guard turnsAfter else { return }
            if legacy {
                // A/B proof only: the turn as it was, animated after the fade-in, the player visible throughout.
                Orientierung.shared.releaseOpen(frameRect, landscapeFixed: landscapeFixed)
            } else {
                frameRect.turnIn(side: side, landscapeFixed: landscapeFixed)
            }
        }
        if needsTurnWatch(landscapeFixed: landscapeFixed, lockPossible: Orientierung.landscapeLockPossible) { frameRect.watchTurn() }
        // **The hold has a cap.** A present whose completion never comes (dropped by UIKit, or ended without a callback)
        // left the player locked portrait for its whole life. After the fade-in's time plus a margin the frame turns in anyway.
        if turnsAfter, !legacy {
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(1200))
                guard PlayerFrame.active === frameRect, !frameRect.turnInBegun else { return }
                AppLog.writeOut("[Rahmen] Öffnen ohne Abschluss · Halt nach Cap gelöst")
                SwiftlyRecedeLog.write("open hold cap")
                frameRect.turnIn(side: side, landscapeFixed: landscapeFixed)
            }
        }
    }

    /// Closes the player; the rotation back runs in the same transition.
    ///
    /// **Every call reaches the goal, not just the first.** Previously the first
    /// call set a latch and asked UIKit once to dismiss. If a transition was
    /// running at that moment, UIKit silently drops the request without a
    /// completion - the latch stayed set and every further "close" bounced off
    /// it. Now the request waits for a running transition to end and counts as
    /// done only once the frame is really gone.
    func close() {
        PlayerCloseLog.write("close")
        SwiftlyRecedeLog.write("close")
        AppLog.writeOut("[Rahmen] Schließen · schon dabei \(closes) · Übergang \(transitionCoordinator != nil)")
        // A turn to landscape under way runs to its end first, with the player and its mask as they are; then the way back.
        if isOpen, TurnWindow.running {
            guard !closeWaits else { return }
            closeWaits = true
            TurnWindow.whenGone { [weak self] in self?.close() }
            return
        }
        // **Turn back first, fade out afterwards.** Dismissing and turning in one transition drew the app behind the fading
        // player in landscape and rotated it to portrait, so the whole app shrank and turned while the player left. The frame turns while it still covers the screen; the dismissal starts once the window is upright.
        let turnsFirst = Self.closeTurnsFirst && (view.window?.windowScene?.interfaceOrientation.isLandscape ?? false)
        if phase.begin(turnsFirst: turnsFirst) {
            turnWatch?.cancel()
            dismissalWatcher?.playerDismissal(true)
            Orientierung.shared.playerClosed(demand: false)
            closing = view.window ?? presentingViewController?.view.window
            PlayerCloseLog.write("window own \(view.window != nil) presenter \(presentingViewController?.view.window != nil) turnsFirst \(turnsFirst)")
            probe = CloseProbe.start(window: closing, frame: self)
            rootProbe = RecedeRootProbe.start(window: closing, root: closing?.rootViewController, closing: true)
            #if DEBUG
            if ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_LEGACY_LOCK"] != nil {
                // A/B proof only: the lock as it was (window locked from the close until the dismissal is done).
                legacyWindow = presentingViewController?.view.window
                legacyWindow?.isUserInteractionEnabled = false
                PlayerCloseLog.write("legacy locked \(legacyWindow != nil)")
            }
            #endif
            if turnsFirst { turnBack(); return }
            leave()
            return
        }
        // The turn's completion continues the close; a second request while turning changes nothing.
        guard phase != .turning else { return }
        phase.restartAttempts()
        remove()
    }

    /// Whether the close turns the window upright before the fade-out (DEBUG: `SWIFTLY_PLAYER_TURN_IN_DISMISS` keeps the
    /// old turn inside the dismissal, for the A/B proof in `PlayerRecedeTests`).
    private static var closeTurnsFirst: Bool {
        guard Orientierung.landscapeLockPossible else { return false }
        #if DEBUG
        if ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_TURN_IN_DISMISS"] != nil { return false }
        #endif
        return true
    }

    /// Asks UIKit to turn the frame (and with it the window) to portrait while the player still covers the screen. The
    /// rotation's completion (`viewWillTransition`) starts the fade-out; if no rotation comes, a cap does.
    private func turnBack() {
        PlayerCloseLog.write("turn back asked")
        // **Without animation** (decision 07.12., way a): the window snaps to portrait behind the black player in one step,
        // so the close costs no extra rotation time and the tap right after the close still meets the page
        // (PlayerCloseTapTests). UIKit builds the rotation inside a UIView animation on the next turn of the run loop:
        // with animations off until the rotation's completion, it is applied in one step. `turned` switches them on again.
        UIView.setAnimationsEnabled(false)
        setNeedsUpdateOfSupportedInterfaceOrientations()
        // Brought sideways by a window of its own: only one of its own brings it back.
        if let scene = view.window?.windowScene, scene === TurnWindow.owes, turnBackWithHelp("Rückweg") { return }
        askTurnBack(first: true)
        // A frame that never gets its `viewWillTransition` leaves after the cap.
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(250))
            if !TurnWindow.running { self?.turned("cap") }
        }
    }

    /// The ask for portrait. Refused twice while nothing moves, the window got locked during the film: then with help, too.
    private func askTurnBack(first: Bool) {
        guard let scene = view.window?.windowScene else { return }
        scene.requestTurn(.portrait) { [weak self] error in
            PlayerCloseLog.write("turn back refused: \(error.localizedDescription)")
            guard let self, self.landscapeFixed, TurnWindow.denied(error), self.turnsBackStill(scene) else { return }
            guard first else { _ = self.turnBackWithHelp("Rückweg 2-mal abgelehnt"); return }
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .milliseconds(50))
                if let self, self.turnsBackStill(scene) { self.askTurnBack(first: false) }
            }
        }
    }

    private func turnsBackStill(_ scene: UIWindowScene) -> Bool {
        phase == .turning && !TurnWindow.running && scene.interfaceOrientation.isLandscape
            && TurnWindow.inFront(scene) && !HandoffStage.shared.active && !moving
    }

    /// The fade-out waits for it, at most `TurnWindow.limit`; then the player closes as it always did.
    private func turnBackWithHelp(_ why: String) -> Bool {
        TurnWindow.turn(view.window, to: .portrait, why: why) { [weak self] in self?.turned("Hilfsfenster") }
    }

    /// The frame is upright (or the cap hit): now the fade-out, with the content coming back under it.
    private func turned(_ why: String) {
        UIView.setAnimationsEnabled(true)
        guard phase.turned() else { return }
        PlayerCloseLog.write("turned · \(why) · landscape \(view.window?.windowScene?.interfaceOrientation.isLandscape ?? false)")
        SwiftlyRecedeLog.write("turned \(why)")
        // The pages come back only once they are upright, then the fade-out starts.
        guard !hiddenPages.isEmpty else { leave(); return }
        UprightWait.start(window: view.window ?? closing, below: self) { [weak self] in
            self?.showPages()
            self?.leave()
        }
    }

    /// Every page view still in the window under this frame (the presenters' chain from the root).
    private func pageViews() -> [UIView] {
        var views: [UIView] = []
        var controller = (view.window ?? closing)?.rootViewController
        while let current = controller, current !== self {
            if current.view.window != nil { views.append(current.view) }
            controller = current.presentedViewController
        }
        return views
    }

    private func hidePages() {
        hiddenPages = pageViews().filter { !$0.isHidden }
        hiddenPages.forEach { $0.isHidden = true }
        SwiftlyRecedeLog.write("pages hidden \(hiddenPages.count)")
    }

    private func showPages() {
        guard !hiddenPages.isEmpty else { return }
        hiddenPages.forEach { $0.isHidden = false }
        SwiftlyRecedeLog.write("pages shown \(hiddenPages.count)")
        hiddenPages = []
    }

    /// Starts the dismissal; the content comes back as the player fades out, on the same spring it receded on.
    private func leave() {
        // A close that did not turn (portrait, or the turn was refused) never leaves pages hidden.
        showPages()
        SwiftlyRecedeLog.write("dismiss begins")
        // From here the player is gone for the person: a tap during the fade-out goes to the page under it, not to the
        // leaving player (measured: after the turn, XCUITest's tap landed on the now-upright player's controls and hit
        // "close" again instead of the tile - PlayerCloseTapTests).
        view.isUserInteractionEnabled = false
        phase.restartAttempts()
        remove()
    }

    /// **The content comes back only once the app is back in the window.** Under a full-screen frame the presenter's view is
    /// out of the hierarchy; a change animated while it is detached is drawn in one step when UIKit re-adds it at the start
    /// of the dismissal (measured: no frame below 1 during the fade-out). So the return is asked from inside the dismissal's
    /// transition, where the app's view is in the container again, one frame after it was drawn at its receded state.
    private func contentReturns(alongside coordinator: UIViewControllerTransitionCoordinator?) {
        guard !contentReturned else { return }
        contentReturned = true
        let ask = {
            DispatchQueue.main.async {
                SwiftlyRecedeLog.write("content return asked")
                SwiftlyPlayerPresentation.shared.setOpen(false, reduceMotion: UIAccessibility.isReduceMotionEnabled)
            }
        }
        if let coordinator { coordinator.animate(alongsideTransition: { _ in ask() }) } else { ask() }
    }
    private var contentReturned = false

    /// On the presenter of the frame: that removes it with everything it presents
    /// itself. `dismiss` on the frame itself would only have removed the topmost
    /// one and the player would have stayed.
    private func remove() {
        guard let below = presentingViewController else { done(); return }
        if let ongoing = transitionCoordinator ?? below.transitionCoordinator {
            ongoing.animate(alongsideTransition: nil) { [weak self] _ in self?.remove() }
            return
        }
        guard case .dismiss(let animated) = phase.nextStep() else {
            AppLog.writeOut("[Rahmen] nach \(PlayerClosePhase.maxAttempts) Versuchen noch da, ohne Animation")
            below.dismiss(animated: false) { [weak self] in self?.done() }
            return
        }
        below.dismiss(animated: animated) { [weak self] in
            guard let self else { return }
            // Closed when nobody presents it anymore - otherwise once more.
            if self.presentingViewController == nil { self.done() } else { self.remove() }
        }
        let coordinator = transitionCoordinator ?? below.transitionCoordinator
        // **The app comes back already upright.** Under the full-screen frame the app's view is out of the window and keeps the
        // sideways size it last had; re-added at the start of the fade, it showed sideways for a frame before its first upright
        // layout. Size and lay it out to the
        // container before the first frame of the fade is drawn.
        coordinator?.animate(alongsideTransition: { context in
            guard let back = context.viewController(forKey: .to) else { return }
            let upright = context.containerView.bounds
            guard !upright.isEmpty else { return }
            UIView.performWithoutAnimation {
                back.view.frame = upright
                back.view.layoutIfNeeded()
            }
        })
        contentReturns(alongside: coordinator)
    }

    /// The window the player closes in (kept from the close on: once the frame is gone it has no window).
    private weak var closing: UIWindow?
    private var probe: CloseProbe?
    private var rootProbe: RecedeRootProbe?
    #if DEBUG
    private weak var legacyWindow: UIWindow?
    #endif

    private func done() {
        guard phase != .gone else { return }
        phase = .gone
        turnWatch?.cancel()
        showPages()
        PlayerCloseLog.write("frame gone")
        SwiftlyRecedeLog.write("frame gone")
        let window = closing
        probe?.gone(); probe = nil
        rootProbe?.gone(); rootProbe = nil
        closing = nil
        #if DEBUG
        if let held = legacyWindow {
            // A/B proof only: the lock as it was, released with a fixed sleep; no gate.
            legacyWindow = nil
            held.isUserInteractionEnabled = true
            return finish()
        }
        if ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_LEGACY_LOCK"] != nil {
            PlayerCloseLog.write("after gone: touch \(window?.isUserInteractionEnabled ?? true) landscape \(window?.windowScene?.interfaceOrientation.isLandscape ?? false)")
            return finish()
        }
        #endif
        // Only a window that is STILL sideways after the dismissal is held (G2: a page opened now would come up sideways).
        UprightGate.holdIfSideways(window)
        PlayerCloseLog.write("after gone: touch \(window?.isUserInteractionEnabled ?? true) landscape \(window?.windowScene?.interfaceOrientation.isLandscape ?? false)")
        finish()
    }

    private func finish() {
        AppLog.writeOut("[Rahmen] Schließen beendet")
        // Whatever path ended the frame (a forced dismissal too), the content stands at rest again.
        SwiftlyPlayerPresentation.shared.setOpen(false)
        dismissalWatcher?.playerDismissal(false)
        dismissalWatcher = nil
        guard let ended else { return }
        self.ended = nil
        if PlayerFrame.active === self { PlayerFrame.active = nil }
        TurnWindow.rightUp()
        ended()
    }
}

/// **Touches off the window only while it still is sideways after the dismissal - tied to the turn, not to a sleep.**
///
/// A page opened while the app was still landscape came up sideways and rotated afterwards (G2). The turn-back runs inside
/// the dismissal, so normally the window is portrait the moment the player is gone and nothing is held at all. Measured in
/// the simulator: the window turns upright only ~0.2 s AFTER the dismissal ended, so the window is held for exactly that
/// turn: it is asked for portrait and held until a frame check sees it portrait (no fixed sleep). A cap of 2 s keeps a
/// window that never turns from staying deaf.
@MainActor
private final class UprightGate: NSObject {
    private weak var window: UIWindow?
    private var link: CADisplayLink?
    private let started = CACurrentMediaTime()
    private static weak var holding: UprightGate?
    /// A window is held right now, and a turn is on its way that ends it (an iPad turns nothing).
    static var holds: Bool { holding != nil && Orientierung.landscapeLockPossible }

    static func holdIfSideways(_ window: UIWindow?) {
        guard let window, let scene = window.windowScene, scene.interfaceOrientation.isLandscape else {
            PlayerCloseLog.write("nothing held (window upright)")
            return
        }
        let gate = UprightGate()
        gate.window = window
        window.isUserInteractionEnabled = false
        PlayerCloseLog.write("held (window still landscape)")
        if Orientierung.landscapeLockPossible {
            scene.requestTurn(.portrait)
            window.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations()
        }
        // The link keeps the gate alive until it releases the window.
        let link = CADisplayLink(target: gate, selector: #selector(tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        gate.link = link
        holding = gate
    }

    private func upright(_ window: UIWindow) -> Bool {
        guard let scene = window.windowScene else { return true }
        return !scene.interfaceOrientation.isLandscape && window.bounds.width < window.bounds.height
    }

    @objc private func tick() {
        guard let window else { release("window gone"); return }
        if upright(window) { release("upright") } else if CACurrentMediaTime() - started > 2 { release("cap") }
    }

    private func release(_ why: String) {
        link?.invalidate()
        link = nil
        Self.holding = nil
        window?.isUserInteractionEnabled = true
        PlayerCloseLog.write("released · \(why)")
        if why == "cap" { TurnWindow.stillSideways(window?.windowScene) }
    }
}

/// Test only (SWIFTLY_PLAYER_CLOSE_LOG set): from the close until the frame is gone, once per frame, whether a touch at
/// SWIFTLY_PLAYER_HIT_POINT ("x,y", default the window's centre) would reach the page under the player or the closing
/// player itself, and whether the window takes touches at all. This is what a tap right after the close meets.
@MainActor
final class CloseProbe: NSObject {
    private weak var window: UIWindow?
    private weak var frame: UIViewController?
    private var link: CADisplayLink?
    private var last = ""
    private var point = CGPoint.zero
    private var isGone = false
    private let started = CACurrentMediaTime()

    /// The frame is gone: the probe goes on until the window is upright (the stretch a late tap would meet), at most 6 s.
    func gone() { isGone = true }

    static func start(window: UIWindow?, frame: UIViewController) -> CloseProbe? {
        let env = ProcessInfo.processInfo.environment
        guard env["SWIFTLY_PLAYER_CLOSE_LOG"] != nil, let window else { return nil }
        let probe = CloseProbe()
        probe.window = window
        probe.frame = frame
        let parts = (env["SWIFTLY_PLAYER_HIT_POINT"] ?? "").split(separator: ",").compactMap { Double($0) }
        probe.point = parts.count == 2 ? CGPoint(x: parts[0], y: parts[1]) : CGPoint(x: window.bounds.midX, y: window.bounds.midY)
        let link = CADisplayLink(target: probe, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        probe.link = link
        return probe
    }

    @objc private func tick() {
        guard let window else { stop(); return }
        let hit = window.hitTest(point, with: nil)
        var inPlayer = false
        var node: UIView? = hit
        while let view = node { if view === frame?.view { inPlayer = true }; node = view.superview }
        // The app's own view while it is back in the window: drawn sideways (wider than high) is the flash seen there.
        let app = window.rootViewController?.view
        // Drawn means in the window and not hidden: a page hidden under the player (`hiddenPages`) is never drawn.
        let appShown = app?.window != nil && !(app?.isHidden ?? true)
        let appWide = appShown && (app.map { $0.bounds.width > $0.bounds.height } ?? false)
        let state = "\(window.isUserInteractionEnabled ? "touch" : "DEAF") \(hit == nil ? "none" : inPlayer ? "player" : "PAGE") land \(window.windowScene?.interfaceOrientation.isLandscape ?? false) app \(appShown ? (appWide ? "WIDE" : "upright") : "away")"
        if state != last { last = state; PlayerCloseLog.write("probe \(state)") }
        let upright = !(window.windowScene?.interfaceOrientation.isLandscape ?? false) && window.bounds.width < window.bounds.height
        if isGone && (upright || CACurrentMediaTime() - started > 6) { stop() }
    }

    func stop() {
        link?.invalidate()
        link = nil
        PlayerCloseLog.write("probe stopped")
    }
}

/// Test only (SWIFTLY_PLAYER_RECEDE_LOG set): from the player's present until its fade-in is done - and from the close
/// until the frame is gone and the window upright (`closing`) - once per frame, the transform actually drawn for the app's
/// root view and every view above it up to the window (presentation layers, concatenated), whether the root is in the
/// window at all (under a full-screen frame it is not), and the window's interface orientation. Whenever the root is in
/// the window it must be identity and portrait: only the content recedes (`SwiftlyRecedeLog` writes the content's drawn
/// scale into the same file).
@MainActor
final class RecedeRootProbe: NSObject {
    private weak var window: UIWindow?
    private weak var root: UIViewController?
    private weak var frame: PlayerFrame?
    private var link: CADisplayLink?
    private let started = CACurrentMediaTime()
    private var closing = false
    private var isGone = false

    static func start(window: UIWindow?, root: UIViewController?, closing: Bool = false, frame: PlayerFrame? = nil) -> RecedeRootProbe? {
        guard SwiftlyRecedeLog.path != nil, let window, let root else { return nil }
        let probe = RecedeRootProbe()
        probe.window = window
        probe.root = root
        probe.frame = frame
        probe.closing = closing
        let link = CADisplayLink(target: probe, selector: #selector(tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        probe.link = link
        probe.tick()
        return probe
    }

    /// The drawn transform of `view` and its ancestors up to (and with) the window, as one affine transform.
    static func drawnTransform(of view: UIView) -> CGAffineTransform {
        var total = CGAffineTransform.identity
        var node: UIView? = view
        while let v = node {
            let layer = v.layer.presentation() ?? v.layer
            total = total.concatenating(CATransform3DGetAffineTransform(layer.transform))
            node = v.superview
        }
        return total
    }

    /// The frame is gone (close only): the probe goes on until the window is upright, at most 6 s.
    func gone() { isGone = true }

    /// The fade-in is done (open only): the root lines end, the player lines (window side, cover) follow.
    func covered() { isCovered = true }
    private var isCovered = false

    @objc private func tick() {
        guard let window, let view = root?.view else { stop(); return }
        if isCovered {
            // The player is shown when its cover is not fully drawn; the window's side from the scene and its bounds.
            let landscape = window.windowScene?.interfaceOrientation.isLandscape ?? false
            let wide = window.bounds.width > window.bounds.height
            let coverOpacity = frame?.coverOpacity ?? 0
            SwiftlyRecedeLog.write(String(format: "player landscape=%@ wide=%@ playerShown=%@ cover=%.2f",
                                          landscape ? "true" : "false", wide ? "true" : "false",
                                          coverOpacity < 0.99 ? "true" : "false", coverOpacity))
            if CACurrentMediaTime() - started > 4 { stop() }
            return
        }
        let t = Self.drawnTransform(of: view)
        let frame = (view.layer.presentation() ?? view.layer).frame
        let identity = abs(t.a - 1) < 0.001 && abs(t.d - 1) < 0.001 && abs(t.b) < 0.001 && abs(t.c) < 0.001
            && abs(t.tx) < 0.5 && abs(t.ty) < 0.5
        let upright = !(window.windowScene?.interfaceOrientation.isLandscape ?? false)
        let inWindow = view.window != nil && !view.isHidden
        // Open: whether the player can be seen already (its cover not fully drawn; without a cover: from the present on).
        let playerShown = self.frame != nil && (self.frame?.coverOpacity ?? 0) < 0.99
        SwiftlyRecedeLog.write(String(format: "root identity=%@ a=%.4f b=%.4f c=%.4f d=%.4f tx=%.1f ty=%.1f frame=%.0f,%.0f,%.0f,%.0f upright=%@ inWindow=%@ playerShown=%@ cover=%.2f",
                                      identity ? "true" : "false", t.a, t.b, t.c, t.d, t.tx, t.ty,
                                      frame.minX, frame.minY, frame.width, frame.height, upright ? "true" : "false",
                                      inWindow ? "true" : "false", playerShown ? "true" : "false", self.frame?.coverOpacity ?? 0))
        let age = CACurrentMediaTime() - started
        if closing {
            let settled = upright && window.bounds.width < window.bounds.height
            if isGone && (settled || age > 6) { stop() }
        } else if age > 3 { stop() }
    }

    func stop() {
        link?.invalidate()
        link = nil
    }
}

/// Test log (only with SWIFTLY_PLAYER_LAYOUT_LOG=<file>): after every rotation of the frame, the frame's bounds, safe area
/// and size classes and the frames of the hosted view tree (4 levels), at the rotation's end and again 1.5 s later. Shows
/// whether the player's content follows the window (PlayerOpenLandscapeTests).
enum PlayerLayoutLog {
    static let path = ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_LAYOUT_LOG"]

    /// The width the player's root stack last reported (`PlayerScreen`, `onGeometryChange`): what SwiftUI laid out.
    @MainActor static var stackWidth: CGFloat = 0
    /// The per-frame watch of the current rotation (`LayoutWatch`), kept until it stops itself.
    @MainActor private static var watch: LayoutWatch?

    @MainActor
    static func after(_ frame: UIViewController, _ why: String, coordinator: UIViewControllerTransitionCoordinator?) {
        guard path != nil else { return }
        write("\(why) begins · \(describe(frame))")
        watch?.stop()
        watch = LayoutWatch.start(frame, why)
        coordinator?.animate(alongsideTransition: nil) { [weak frame] _ in
            guard let frame else { return }
            write("\(why) ended · \(describe(frame))")
            check(frame, "\(why) ended")
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak frame] in
                guard let frame else { return }
                write("\(why) +1.5 s · \(describe(frame))")
                check(frame, "\(why) +1.5 s")
                dumpTree(frame.view, depth: 0)
            }
        }
    }

    /// **The one line a test reads**: the SwiftUI content against the host. `FITS` when the root stack is as wide as the
    /// host's safe area and every hosted subview lies inside the host horizontally; `MISMATCH` otherwise (the content
    /// kept another window's width: PlayerOpenLandscapeTests, turn back after a sheet).
    @MainActor
    static func check(_ frame: UIViewController, _ when: String) {
        let host: UIView = frame.view
        let safeWidth = host.bounds.width - host.safeAreaInsets.left - host.safeAreaInsets.right
        let fits = (frame as? UIHostingController<AnyView>)?.sizeThatFits(in: host.bounds.size)
        let spans = host.subviews.filter { $0.frame.width > 0 }.map { $0.frame }
        let minX = spans.map(\.minX).min() ?? 0, maxX = spans.map(\.maxX).max() ?? host.bounds.width
        let inside = minX >= -1 && maxX <= host.bounds.width + 1
        let stackFits = stackWidth == 0 || abs(stackWidth - safeWidth) <= 1
        write("content \(when) · host \(Int(host.bounds.width))x\(Int(host.bounds.height)) safe width \(Int(safeWidth)) · stack width \(Int(stackWidth)) · sizeThatFits \(fits.map { "\(Int($0.width))x\(Int($0.height))" } ?? "-") · subviews x \(Int(minX))..\(Int(maxX)) · \(inside && stackFits ? "FITS" : "MISMATCH")")
    }

    /// Once per frame from a rotation's start for 2.5 s: the host's model and drawn bounds, its safe area, the root
    /// stack's width and the first hosted subview's frame, so the order of the size changes under load is in the log.
    @MainActor
    private final class LayoutWatch: NSObject {
        private weak var frame: UIViewController?
        private var link: CADisplayLink?
        private let started = CACurrentMediaTime()
        private let why: String
        private var last = ""

        init(_ frame: UIViewController, _ why: String) { self.frame = frame; self.why = why }

        static func start(_ frame: UIViewController, _ why: String) -> LayoutWatch {
            let watch = LayoutWatch(frame, why)
            let link = CADisplayLink(target: watch, selector: #selector(tick))
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
            link.add(to: .main, forMode: .common)
            watch.link = link
            return watch
        }

        @objc private func tick() {
            guard let view = frame?.view else { stop(); return }
            let drawn = (view.layer.presentation() ?? view.layer).bounds
            let first = view.subviews.first.map { "\(Int($0.frame.minX)),\(Int($0.frame.minY)) \(Int($0.frame.width))x\(Int($0.frame.height))" } ?? "-"
            let state = "bounds \(Int(view.bounds.width))x\(Int(view.bounds.height)) drawn \(Int(drawn.width))x\(Int(drawn.height)) safe \(Int(view.safeAreaInsets.top)),\(Int(view.safeAreaInsets.left)),\(Int(view.safeAreaInsets.bottom)),\(Int(view.safeAreaInsets.right)) stack \(Int(PlayerLayoutLog.stackWidth)) first \(first) window \(view.window.map { "\(Int($0.bounds.width))x\(Int($0.bounds.height))" } ?? "none") animations \(UIView.areAnimationsEnabled)"
            if state != last { last = state; PlayerLayoutLog.write("watch \(why) · \(state)") }
            if CACurrentMediaTime() - started > 2.5 { stop() }
        }

        func stop() { link?.invalidate(); link = nil }
    }

    @MainActor
    static func describe(_ frame: UIViewController) -> String {
        let v: UIView = frame.view
        let scene = v.window?.windowScene
        let t = frame.traitCollection
        func cls(_ c: UIUserInterfaceSizeClass) -> String { c == .compact ? "C" : c == .regular ? "R" : "?" }
        return "window \(v.window.map { "\(Int($0.bounds.width))x\(Int($0.bounds.height))" } ?? "none") landscape \(scene?.interfaceOrientation.isLandscape ?? false) · view \(Int(v.bounds.width))x\(Int(v.bounds.height)) safe \(v.safeAreaInsets) · classes h\(cls(t.horizontalSizeClass)) v\(cls(t.verticalSizeClass)) · animations \(UIView.areAnimationsEnabled)"
    }

    @MainActor
    static func dumpTree(_ view: UIView, depth: Int) {
        guard depth < 4 else { return }
        let f = view.frame
        write("\(String(repeating: "  ", count: depth))\(type(of: view)) \(Int(f.minX)),\(Int(f.minY)) \(Int(f.width))x\(Int(f.height)) safe \(view.safeAreaInsets)")
        for sub in view.subviews { dumpTree(sub, depth: depth + 1) }
    }

    static func write(_ text: String) {
        guard let path else { return }
        let line = "\(CACurrentMediaTime()) \(text)\n"
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(Data(line.utf8)); try? h.close() }
        else { try? line.write(toFile: path, atomically: true, encoding: .utf8) }
    }
}

/// Test log (only with SWIFTLY_PLAYER_CLOSE_LOG=<file>): when the window is locked and released while the player closes.
enum PlayerCloseLog {
    static func write(_ text: String) {
        // Test builds: the same steps in swiftly.log next to the touch trace (who locked the window, when it was let go).
        if Thread.isMainThread { MainActor.assumeIsolated { SwiftlyTouchTrace.note("Player schließen: " + text) } }
        else { DispatchQueue.main.async { SwiftlyTouchTrace.note("Player schließen: " + text) } }
        guard let path = ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_CLOSE_LOG"] else { return }
        let line = "\(CACurrentMediaTime()) \(text)\n"
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(Data(line.utf8)); try? h.close() }
        else { try? line.write(toFile: path, atomically: true, encoding: .utf8) }
    }
}

extension View {
    /// Opens the player - on iPhone in its own frame (`PlayerFrame`),
    /// on iPad as a `fullScreenCover` as before.
    func playerCover<ContentBody: View>(item wish: Binding<PlayRequest?>, file: String = #fileID, line: Int = #line,
                                   @ViewBuilder content: @escaping (PlayRequest) -> ContentBody) -> some View {
        modifier(PlayerCover(wish: wish, file: file, line: line, coverContent: content))
    }
}

private struct PlayerCover<ContentBody: View>: ViewModifier {
    @Binding var wish: PlayRequest?
    let file: String
    let line: Int
    let coverContent: (PlayRequest) -> ContentBody
    @AppStorage("querformatFest") private var landscapeFixed = true

    func body(content: Content) -> some View {
        // The same frame on iPhone and iPad: a cross-fade, never the system cover's slide from below. The mask is all four on an iPad, so nothing turns.
        content.onChange(of: wish?.id, initial: true) { old, id in
            if let opened = wish, id != nil {
                // The frame is its own UIKit hierarchy: the app's sheet and toast look (words, typeface, icons) must be
                // set again here, or a sheet the player hosts says "Cancel" and draws system icons.
                PlayerFrame.showItem(AnyView(coverContent(opened).appOverlayLook()), landscapeFixed: landscapeFixed,
                                    calm: HandoffStage.shared.active, request: opened.id, file: file, line: line) {
                    // Only its own request: a press during the close has put the next one here already (F-614).
                    if wish?.id == opened.id { wish = nil }
                }
            } else {
                PlayerFrame.requestGone(old)
            }
        }
    }
}

/// **The close of the player frame as ONE state**: open, closing (with the number of animated dismiss attempts), gone.
/// After the limit the last step is a dismissal without animation, then the frame counts as gone - so `PlayerFrame.active`
/// can never stay set because UIKit dropped a dismiss without a completion.
enum PlayerClosePhase: Equatable {
    case open
    /// The frame turns back to portrait while it still covers the screen; the dismissal starts afterwards.
    case turning
    case closing(attempts: Int)
    case gone

    static let maxAttempts = 3

    enum Step: Equatable { case dismiss(animated: Bool), force }

    /// The first close request flips open to turning (the window is sideways) or closing; returns false when it was
    /// already on its way or gone.
    mutating func begin(turnsFirst: Bool = false) -> Bool {
        guard self == .open else { return false }
        self = turnsFirst ? .turning : .closing(attempts: 0)
        return true
    }

    /// The turn back ended: on to the dismissal. False when the frame was not turning (a second completion, the cap).
    mutating func turned() -> Bool {
        guard self == .turning else { return false }
        self = .closing(attempts: 0)
        return true
    }

    /// A new close call starts counting again (the old cap was per press).
    mutating func restartAttempts() {
        if case .closing = self { self = .closing(attempts: 0) }
    }

    /// The next thing to ask UIKit; `.force` once the animated attempts are used up.
    mutating func nextStep() -> Step {
        guard case .closing(let n) = self else { return .force }
        if n >= Self.maxAttempts { return .force }
        self = .closing(attempts: n + 1)
        return .dismiss(animated: true)
    }
}

#if DEBUG
/// **Test probe (only with `SWIFTLY_PLAYER_OPEN_PROBE=<file>`, Debug builds): every display frame from the player's open
/// until the first picture.** One line per frame: ms since `showItem` (the Abspielen tap reaches it in the same turn),
/// the scene's interface orientation, the window's bounds, the player view's bounds (`none` before it is in the window),
/// `black` (how much of the frame's black cover is really drawn, product of the layers' presentation opacities up to the
/// window: 1 = the screen is black, nothing of the portrait app or the player shows) and `picture` (the player is
/// visible: sideways and the cover almost gone). A frame is a "portrait frame" when the window is upright and `black` < 0.99
/// (the person sees the portrait app or the portrait player). Read by `PlayerOpenLandscapeTests`.
@MainActor
final class PlayerOpenProbe: NSObject {
    static let path = ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_OPEN_PROBE"]
    private weak var frame: PlayerFrame?
    private weak var window: UIWindow?
    private var link: CADisplayLink?
    private let started = CACurrentMediaTime()
    private var landscapeSince: CFTimeInterval?

    static func start(window: UIWindow?, frame: PlayerFrame) -> PlayerOpenProbe? {
        guard path != nil, let window else { return nil }
        let probe = PlayerOpenProbe()
        write("mark start \(CACurrentMediaTime())")
        probe.window = window
        probe.frame = frame
        write("start epoch \(Date().timeIntervalSince1970) legacy=\(ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_OPEN_TURN_VISIBLE"] != nil)")
        let link = CADisplayLink(target: probe, selector: #selector(tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        probe.link = link
        return probe
    }

    static func write(_ text: String) {
        guard let path else { return }
        let line = text + "\n"
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(Data(line.utf8)); try? h.close() }
        else { try? line.write(toFile: path, atomically: true, encoding: .utf8) }
    }

    private static func drawnOpacity(_ view: UIView) -> Float {
        var value: Float = 1
        var node: UIView? = view
        while let current = node {
            value *= (current.layer.presentation() ?? current.layer).opacity
            if current.isHidden { return 0 }
            node = current.superview
        }
        return value
    }

    @objc private func tick() {
        guard let window, let frame else { stop(); return }
        let now = CACurrentMediaTime()
        let ms = (now - started) * 1000
        let landscape = window.windowScene?.interfaceOrientation.isLandscape ?? false
        let host = frame.view.window != nil ? frame.view.bounds : .zero
        let cover = frame.coverView
        let black = (cover?.superview != nil) ? Self.drawnOpacity(cover!) : 0
        let picture = landscape && frame.view.window != nil && black < 0.5
        Self.write(String(format: "frame %.1f ori=%@ win=%dx%d host=%@ black=%.2f picture=%@",
                          ms, landscape ? "landscape" : "portrait", Int(window.bounds.width), Int(window.bounds.height),
                          frame.view.window != nil ? "\(Int(host.width))x\(Int(host.height))" : "none", black, picture ? "yes" : "no"))
        if landscape { landscapeSince = landscapeSince ?? now } else { landscapeSince = nil }
        if (picture && now - (landscapeSince ?? now) > 0.4) || now - started > 6 { stop() }
    }

    func stop() { link?.invalidate(); link = nil }
}
#endif

/// Calls back once the window and every page under the frame have been upright for two display frames in a row (cap
/// 500 ms), so the hidden pages never come back sideways (`PlayerFrame.hiddenPages`).
@MainActor
private final class UprightWait: NSObject {
    private var link: CADisplayLink?
    private var done: (() -> Void)?
    private weak var window: UIWindow?
    private weak var below: UIViewController?
    private var streak = 0
    private let started = CACurrentMediaTime()
    private static var running: [UprightWait] = []

    static func start(window: UIWindow?, below: UIViewController, _ done: @escaping () -> Void) {
        let wait = UprightWait()
        wait.done = done
        wait.window = window
        wait.below = below
        running.append(wait)
        // Lay out now: the window has its upright size already, the pages may still carry the sideways one.
        window?.layoutIfNeeded()
        let link = CADisplayLink(target: wait, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        wait.link = link
    }

    @objc private func tick() {
        var upright = (window.map { $0.bounds.width < $0.bounds.height } ?? true)
            && !(window?.windowScene?.interfaceOrientation.isLandscape ?? false)
        var controller = window?.rootViewController
        while let current = controller, current !== below {
            if current.view.window != nil, current.view.bounds.width > current.view.bounds.height { upright = false }
            controller = current.presentedViewController
        }
        streak = upright ? streak + 1 : 0
        let ms = (CACurrentMediaTime() - started) * 1000
        guard streak >= 2 || ms > 500 else { return }
        SwiftlyRecedeLog.write(String(format: "upright wait over · %@ · %.0f ms", streak >= 2 ? "upright" : "cap", ms))
        link?.invalidate()
        link = nil
        let done = self.done
        self.done = nil
        UprightWait.running.removeAll { $0 === self }
        done?()
    }
}
