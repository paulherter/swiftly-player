#if DEBUG || DEVLOG
import UIKit

/// **Why does a player stand upright although it should be sideways?** Test builds only (`DEBUG`, or `DEVLOG` as
/// `Werkzeuge/to-iphone.sh` sets it); an uploaded build does not contain it. One second after the open, and once more after
/// five, a player that is still upright leaves the whole state in `swiftly.log`: every hold, how it was opened, every scene
/// and which one was chosen, every window and page with its mask. Class names, numbers and yes/no only: no title, address
/// or key can get in. Reading only.
@MainActor
enum TurnReport {
    static func watch(_ frame: PlayerFrame, chosen: UIWindowScene, landscapeFixed: Bool, opened: String) {
        // While a transition runs UIKit keeps the window from turning and refuses every ask; standing at the open, it is a leftover.
        let scenes = UIApplication.shared.connectedScenes
        AppLog.writeOut("[Lage] Player öffnet · \(opened) · Einstieg \(entry) vor \(Int((CACurrentMediaTime() - tapped) * 1000)) ms · \(device)"
                        + " · Szenen \(scenes.count), gewählt \(scenes.firstIndex(of: chosen).map { "\(scenes.distance(from: scenes.startIndex, to: $0))" } ?? "-")"
                        + " · \(chosen.keyWindow.map(held) ?? "kein Fenster")")
        follow(frame, chosen: chosen)
        guard Orientierung.landscapeLockPossible, landscapeFixed else { return }
        Task { @MainActor [weak frame, weak chosen] in
            for second in [1, 5] {
                try? await Task.sleep(for: .seconds(second == 1 ? 1 : 4))
                guard let frame, PlayerFrame.active === frame, frame.isOpen else { return }
                guard isUpright(frame, chosen: chosen) else { return }
                write(frame, chosen: chosen, title: "\(second) s nach dem Öffnen noch hochkant · \(opened)")
            }
        }
    }

    /// Does the window stay locked against turning after a title opened or closed? Once at the moment itself and once when every
    /// movement is over: "true" in the second line is the leftover that keeps each later player upright. Reading only.
    static func lockLine(_ what: String) {
        func line(_ when: String) {
            for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                guard let window = scene.keyWindow else { continue }
                AppLog.writeOut("[Sperre] \(what) · \(when) · Szene \(scene.activationState.rawValue) · \(held(window))")
            }
        }
        line("gerade")
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(2))
            line("2 s danach")
        }
    }

    private static var entry = "unbekannt"
    private static var tapped: CFTimeInterval = 0
    private static var device: String { "Gerät \(UIDevice.current.orientation.rawValue)" }

    /// The tap that asks for a player: the line of code it came from, never what it plays.
    static func tap(_ file: String, _ line: Int) {
        entry = "\(file):\(line)"
        tapped = CACurrentMediaTime()
        AppLog.writeOut("[Lage] Tippen \(entry) · \(device)")
    }

    /// Each change of the phone's side, the app's state, the scene or the window in the first five seconds, with its time.
    private static func follow(_ frame: PlayerFrame, chosen: UIWindowScene) {
        let start = CACurrentMediaTime()
        Task { @MainActor [weak frame, weak chosen] in
            var last = ""
            while CACurrentMediaTime() - start < 5, let frame, let chosen, frame.isOpen {
                let window = chosen.keyWindow
                let now = "\(device) · Szene \(chosen.effectiveGeometry.interfaceOrientation.rawValue) Zustand \(chosen.activationState.rawValue)"
                    + " · Fenster \(window.map { "\(Int($0.bounds.width))x\(Int($0.bounds.height))" } ?? "keins")"
                    + " · erlaubt \(Orientierung.shared.allowed.rawValue) · Übergang \(frame.transitionCoordinator != nil)"
                if now != last { AppLog.writeOut("[Lage] +\(Int((CACurrentMediaTime() - start) * 1000)) ms \(now)"); last = now }
                try? await Task.sleep(for: .milliseconds(16))
            }
        }
    }

    /// The window counts as well as the scene: either can be sideways alone.
    static func isUpright(_ frame: UIViewController, chosen: UIWindowScene?) -> Bool {
        guard let window = frame.viewIfLoaded?.window else { return true }
        return window.bounds.height > window.bounds.width || !((window.windowScene ?? chosen)?.interfaceOrientation.isLandscape ?? false)
    }

    /// One log line per fact, so a long state is not cut.
    static func write(_ frame: PlayerFrame, chosen: UIWindowScene?, title: String) {
        for line in lines(frame, chosen: chosen, title: title) { AppLog.writeOut("[Lage] " + line) }
    }

    static func lines(_ frame: PlayerFrame, chosen: UIWindowScene?, title: String) -> [String] {
        let app = UIApplication.shared, turning = Orientierung.shared
        var out = ["== \(title)", "Halte: \(turning.holdsText)", "Rahmen: \(frame.turnText)",
                   "Übergabekarte aktiv \(HandoffStage.shared.active)"]
        let stored = UserDefaults.standard.object(forKey: "querformatFest")
        out.append("querformatFest gespeichert \(stored.map { "\($0)" } ?? "nein") · App-Zustand \(app.applicationState.rawValue)"
                   + " · Gerät \(UIDevice.current.orientation.rawValue) meldet \(UIDevice.current.isGeneratingDeviceOrientationNotifications)")
        for (number, any) in app.connectedScenes.enumerated() {
            guard let scene = any as? UIWindowScene else { out.append("Szene \(number) \(type(of: any)) Zustand \(any.activationState.rawValue)"); continue }
            var line = "Szene \(number) \(scene.session.role.rawValue) · Zustand \(scene.activationState.rawValue)"
            line += " · gewählt \(scene === chosen) · vom Player \(scene === frame.viewIfLoaded?.window?.windowScene)"
            line += " · Ausrichtung \(scene.interfaceOrientation.rawValue) Geometrie \(scene.effectiveGeometry.interfaceOrientation.rawValue)"
            if #available(iOS 26.0, *) { line += " Sperre \(scene.effectiveGeometry.isInterfaceOrientationLocked)" }
            out.append(line + " · \(held(scene))")
            for window in scene.windows {
                out.append("  Fenster \(type(of: window)) Ebene \(Int(window.windowLevel.rawValue)) key \(window.isKeyWindow) versteckt \(window.isHidden)"
                           + " \(Int(window.bounds.width))x\(Int(window.bounds.height)) · \(held(window))")
                var count = 0
                walk(window.rootViewController) { page, depth in
                    count += 1
                    if count <= 60 { out.append("  " + String(repeating: "· ", count: depth + 1) + describe(page, frame: frame)) }
                }
                if count > 60 { out.append("  … \(count - 60) weitere") }
            }
        }
        out.append("== Ende")
        return out
    }

    private static func walk(_ root: UIViewController?, depth: Int = 0, _ visit: (UIViewController, Int) -> Void) {
        guard let root, depth < 30 else { return }
        visit(root, depth)
        for child in root.children { walk(child, depth: depth + 1, visit) }
        // `presentedViewController` answers for the whole ancestry; follow it only where it was presented.
        if let next = root.presentedViewController, next.presentingViewController === root { walk(next, depth: depth + 1, visit) }
    }

    private static func describe(_ page: UIViewController, frame: UIViewController) -> String {
        var line = "\(String(describing: type(of: page)).prefix(60)) m\(page.supportedInterfaceOrientations.rawValue)"
        if page === frame { line += " PLAYER bevorzugt \(page.preferredInterfaceOrientationForPresentation.rawValue)" }
        if page.presentingViewController != nil, page.parent == nil { line += " gezeigt \(page.modalPresentationStyle.rawValue)" }
        if page.isBeingPresented { line += " KOMMT" }
        if page.isBeingDismissed { line += " GEHT" }
        if page.transitionCoordinator != nil { line += " ÜBERGANG" }
        if page.viewIfLoaded?.window == nil { line += " ohne Fenster" }
        if #available(iOS 26.0, *), page.prefersInterfaceOrientationLocked { line += " WILL SPERRE" }
        return page.parent == nil ? line + " · \(held(page))" : line
    }

    /// What UIKit itself keeps about orientations (the mask it goes by can be an old one): getters without arguments that answer
    /// with a number or yes/no, each checked for its existence and type first.
    private static let getters = ["_supportedInterfaceOrientationsForRootViewController", "__supportedInterfaceOrientations",
                                  "_effectiveSupportedInterfaceOrientations", "_windowInterfaceOrientation", "_toWindowOrientation",
                                  "_isInterfaceAutorotationDisabled", "isInterfaceAutorotationDisabled"]

    static func held(_ object: NSObject) -> String {
        "UIKit " + getters.compactMap { name in
            let selector = NSSelectorFromString(name)
            guard let method = class_getInstanceMethod(type(of: object), selector), method_getNumberOfArguments(method) == 2,
                  let kind = method_getTypeEncoding(method).map({ UnicodeScalar(UInt8(bitPattern: $0.pointee)) }) else { return nil }
            let code = method_getImplementation(method)
            switch kind {
            case "Q", "q":
                typealias Number = @convention(c) (AnyObject, Selector) -> Int
                return "\(name)=\(unsafeBitCast(code, to: Number.self)(object, selector))"
            case "B":
                typealias YesNo = @convention(c) (AnyObject, Selector) -> Bool
                return "\(name)=\(unsafeBitCast(code, to: YesNo.self)(object, selector))"
            default: return nil
            }
        }.joined(separator: " ")
    }
}
#endif
