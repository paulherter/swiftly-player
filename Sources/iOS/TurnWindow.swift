import UIKit

/// **The way round a window iOS no longer turns** (F-425). On a phone the app's window can stay locked against turning: every ask is
/// refused although our masks allow the side, and each player stands upright until the app is started anew. A fresh window of the
/// same scene still turns, and the locked one turns along with it (measured in `LockedWindowTests`).
///
/// So this is a clear window for one turn only: it becomes the key window, turns the scene, and goes at once. It takes no touch and
/// shows nothing; the player stays where it is. Only `PlayerFrame` starts it, and only after iOS refused twice. It always ends by
/// itself, with the turn or after 800 ms.
///
/// **Never taken away in the middle of its turn.** The turn comes all the same a moment later, and after that no window brings the
/// scene back any more (measured: gone after 12 and 25 ms, the way back ran into its limit; gone once the scene had turned, it took
/// 92 ms). Whoever cannot go on under it waits with `whenGone`.
@MainActor
final class TurnWindow {
    private static var current: TurnWindow?
    static var running: Bool { current != nil }
    /// A scene that is not upright again yet although its player is over or closes: this turned it sideways, or the turn back never
    /// came (`UprightGate`'s cap). Its own window may not be able to bring it back.
    private(set) static weak var owes: UIWindowScene?
    #if DEBUG
    /// How many there were in this run (tests: none without a locked window).
    private(set) static var started = 0
    /// Tests say whether the app counts as in front; nil looks at the scene.
    static var frontInTests: Bool?
    #endif

    /// Nothing is turned while the app is not in front: iOS refuses it, and that passes.
    static func inFront(_ scene: UIWindowScene) -> Bool {
        #if DEBUG
        if let frontInTests { return frontInTests }
        #endif
        return scene.activationState == .foregroundActive
    }
    static let limit: CFTimeInterval = 0.8

    /// Whether a player that stands upright may use it: iOS refused at least twice although the player allows landscape only (a
    /// phone with "Querformat fest"), the app is in front, no handover card is up and no page is on the move.
    static func helps(refusals: Int, allowed: UIInterfaceOrientationMask, inFront: Bool, card: Bool, moving: Bool) -> Bool {
        refusals >= 2 && allowed == .landscape && inFront && !card && !moving
    }

    /// iOS said no to the turn itself; a timeout or a missing scene is no refusal.
    static func denied(_ error: any Error) -> Bool { (error as? UISceneError)?.code == .geometryRequestDenied }

    private final class Page: UIViewController {
        let side: UIInterfaceOrientationMask
        init(_ side: UIInterfaceOrientationMask) { self.side = side; super.init(nibName: nil, bundle: nil) }
        @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not from a storyboard") }
        override var supportedInterfaceOrientations: UIInterfaceOrientationMask { side }
        // As the player below it, so neither bar shows up for the moment.
        override var prefersStatusBarHidden: Bool { true }
        override var prefersHomeIndicatorAutoHidden: Bool { true }
    }

    private let window: UIWindow
    private let scene: UIWindowScene
    /// The key window before, which gets that back.
    private weak var main: UIWindow?
    private let sideways: Bool
    private var ended: (() -> Void)?
    private let began = CACurrentMediaTime()
    private var waiting: [() -> Void] = []

    /// Turns the scene of `main` to `side`. `ended` runs exactly once, whether it turned or not. False when it cannot start now;
    /// then `ended` never runs.
    static func turn(_ main: UIWindow?, to side: UIInterfaceOrientationMask, why: String, ended: @escaping () -> Void = {}) -> Bool {
        guard current == nil, Orientierung.landscapeLockPossible, let main, let scene = main.windowScene,
              inFront(scene) else { return false }
        _ = returns
        #if DEBUG
        started += 1
        #endif
        let help = TurnWindow(main: main, scene: scene, side: side, ended: ended)
        current = help
        if help.sideways { owes = scene }
        AppLog.writeOut("[Rahmen] Hilfsfenster dreht \(help.sideways ? "quer" : "hochkant") · \(why)")
        help.run(side)
        return true
    }

    /// Goes on with `next` once no window for a turn is up: at once, or as soon as the one that is has turned (or given up).
    static func whenGone(_ next: @escaping () -> Void) {
        guard let current else { next(); return }
        current.waiting.append(next)
        if current.arrived { current.finish("gedreht, wird abgelöst") }
    }

    /// The next player opens: what the one before left is this one's from now on.
    static func nextPlayer() { owes = nil }

    /// The player is over and the scene stayed sideways for the whole wait: it is brought upright as soon as the app is in front.
    static func stillSideways(_ scene: UIWindowScene?) {
        guard Orientierung.landscapeLockPossible, PlayerFrame.active == nil, let scene, scene.interfaceOrientation.isLandscape else { return }
        _ = returns
        owes = scene
        rightUp()
    }

    @MainActor private final class Look { var refused = 0 }
    private static var look: Look?

    /// The player is gone and the app still stands sideways: it is asked for portrait anew, as anywhere else. Only when iOS refuses that
    /// twice, in front and with nothing on the move, a window of its own turns it.
    static func rightUp() {
        guard look == nil, leftSideways() != nil else { return }
        let now = Look()
        look = now
        Task { @MainActor in
            defer { look = nil }
            for _ in 0..<7 {
                guard let scene = leftSideways() else { return }
                if now.refused >= 2 {
                    _ = turn(scene.keyWindow, to: .portrait, why: "App noch quer")
                    return
                }
                scene.requestTurn(.portrait) { error in
                    if denied(error), inFront(scene), !HandoffStage.shared.active, !moves(scene) { now.refused += 1 }
                }
                try? await Task.sleep(for: .milliseconds(300))
            }
        }
    }

    /// The scene to bring upright, if that is still to be done and can be done now.
    private static func leftSideways() -> UIWindowScene? {
        guard PlayerFrame.active == nil, current == nil, let scene = owes else { return nil }
        guard scene.interfaceOrientation.isLandscape else { owes = nil; return nil }
        return inFront(scene) && Orientierung.shared.allowed == .portrait ? scene : nil
    }

    private static func moves(_ scene: UIWindowScene) -> Bool {
        var page = scene.keyWindow?.rootViewController
        while let current = page {
            if current.transitionCoordinator != nil { return true }
            page = current.presentedViewController
        }
        return false
    }

    /// Back in front: what could not be turned in the background is made up for.
    private static let returns: any NSObjectProtocol = NotificationCenter.default.addObserver(
        forName: UIScene.didActivateNotification, object: nil, queue: .main) { _ in
        MainActor.assumeIsolated { rightUp() }
    }

    private init(main: UIWindow, scene: UIWindowScene, side: UIInterfaceOrientationMask, ended: @escaping () -> Void) {
        self.main = scene.keyWindow ?? main
        self.scene = scene
        self.ended = ended
        sideways = !side.contains(.portrait)
        window = UIWindow(windowScene: scene)
        window.frame = main.frame
        window.windowLevel = UIWindow.Level(rawValue: main.windowLevel.rawValue + 1)
        window.backgroundColor = .clear
        window.isUserInteractionEnabled = false
        window.accessibilityElementsHidden = true
        let page = Page(side)
        page.view.backgroundColor = .clear
        window.rootViewController = page
    }

    private func run(_ side: UIInterfaceOrientationMask) {
        // In one step, like every other turn of the player: no movement is left over when the window goes.
        UIView.setAnimationsEnabled(false)
        window.makeKeyAndVisible()
        window.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations()
        Task { @MainActor in
            var asks = 0, there = 0
            while Self.current === self {
                let since = CACurrentMediaTime() - self.began
                there = self.arrived ? there + 1 : 0
                // A few frames in a row, so the locked window has settled before this one goes; one is enough when someone waits.
                if there >= (self.waiting.isEmpty ? 3 : 1) { self.finish("gedreht"); return }
                if since > Self.limit { self.finish("Frist"); return }
                let next = asks == 0 ? 0.03 : 0.35
                if there == 0, asks < 2, since >= next {
                    asks += 1
                    self.scene.requestTurn(side)
                }
                try? await Task.sleep(for: .milliseconds(16))
            }
        }
    }

    /// The scene has the side, and the app's own window its size.
    private var arrived: Bool {
        guard scene.interfaceOrientation.isLandscape == sideways, let size = main?.bounds.size else { return false }
        return (size.width > size.height) == sideways
    }

    private func finish(_ why: String) {
        guard Self.current === self else { return }
        Self.current = nil
        UIView.setAnimationsEnabled(true)
        main?.makeKey()
        window.isHidden = true
        window.rootViewController = nil
        window.windowScene = nil
        let landscape = scene.interfaceOrientation.isLandscape
        // Given up on the turn to landscape, that turn may still come: `rightUp` looks once more after the player.
        if !landscape, !sideways { Self.owes = nil }
        AppLog.writeOut("[Rahmen] Hilfsfenster weg · \(why) · quer \(landscape) · nach \(Int((CACurrentMediaTime() - began) * 1000)) ms")
        let ended = self.ended
        self.ended = nil
        ended?()
        let next = waiting
        waiting = []
        next.forEach { $0() }
    }
}
