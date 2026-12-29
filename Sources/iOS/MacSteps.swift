#if DEBUG && targetEnvironment(macCatalyst)
import SwiftlyCore
import SwiftUI
import UIKit

/// **The Mac app walks a script by itself** (`-SwiftlyLiveSteps <base64 of the script>`; Debug test builds of the Catalyst app
/// only, the whole file is behind `DEBUG`). Nobody can click on the Mac: the pointer stays free, and a driver from outside
/// would need rights the Mac does not give. So the app finds its own controls by their label and touches them itself.
///
/// The words are those of `PhoneDriverTests` (LiveTests), so an iPhone script runs here too; `Werkzeuge/mac-schritte.sh` cuts it
/// at `launch` / `terminate` and starts the app once per part. Runs only with `-SwiftlyLiveMemory` (never a real account).
/// Commands: wait s | tap L | tapid ID | tapxy x y (0...1) | hold L | holdxy x y s | drag x1 y1 x2 y2 | up / down [n] | seek L | type T
/// | clear | return | until s A|B | need A|B | expect L | absent L | shot N | labels | frames L | tree N | get / post PATH
/// Only here: `drag-hold x1 y1 x2 y2 s NAME` (holds the end for s seconds, then writes the labels and the picture NAME, and only
/// then lets go), `size w h` (the window in points), `activate-label L` (the accessibility action instead of a touch), `action L|NAME` (a named accessibility action).
///
/// `steps.log` in the live folder says what every step did. Whatever was not found counts as a miss; the last line is
/// `END misses=<n>` and the exit code is 3 with misses, 0 without.
///
/// How: SwiftUI builds its accessibility tree once an accessibility client asks. The app asks itself (its own process needs no
/// permission, no system setting is touched). A touch is a `UITouch` sent through `UIApplication.sendEvent`, so gestures,
/// long presses and scrolling run the app's real code. Pointer, focus and other apps notice nothing.
@MainActor
enum MacSteps {
    private static var misses = 0

    static func start() {
        guard let raw = LiveRun.value("-SwiftlyLiveSteps") else { return }
        guard LiveRun.inMemory else { log("REFUSED: -SwiftlyLiveMemory is missing"); exit(4) }
        guard let data = Data(base64Encoded: raw), let script = String(data: data, encoding: .utf8) else { log("REFUSED: the script is not base64"); exit(4) }
        Task { @MainActor in
            for _ in 0..<100 where window == nil { await rest(0.1) }
            await rest(1)
            await run(script)
            log("END misses=\(misses)")
            exit(misses == 0 ? 0 : 3)
        }
    }

    private static func log(_ text: String) {
        try? FileManager.default.createDirectory(at: LiveRun.dir, withIntermediateDirectories: true)
        let line = Data("\(Int(Date().timeIntervalSince1970 * 1000)) \(text)\n".utf8), file = LiveRun.dir.appendingPathComponent("steps.log")
        if let h = try? FileHandle(forWritingTo: file) { h.seekToEndOfFile(); h.write(line); try? h.close() } else { try? line.write(to: file) }
    }

    private static func miss(_ text: String) { misses += 1; log("  \(text)") }
    private static func rest(_ seconds: Double) async { try? await Task.sleep(for: .seconds(seconds)) }

    // MARK: Finding

    private struct Hit {
        let element: NSObject
        /// The nearest view around the element and its window.
        let host: UIView
        let window: UIWindow
        var label: String { element.accessibilityLabel ?? "" }
        var value: String { element.accessibilityValue ?? "" }
        var id: String { (element as? UIAccessibilityIdentification)?.accessibilityIdentifier
            ?? (element.responds(to: NSSelectorFromString("accessibilityIdentifier")) ? element.value(forKey: "accessibilityIdentifier") as? String : nil) ?? "" }
        var isControl: Bool { !element.accessibilityTraits.isDisjoint(with: [.button, .link, .toggleButton]) || element is UIControl }
        @MainActor var frame: CGRect { window.convert(element.accessibilityFrame, from: window.screen.coordinateSpace) }
        @MainActor var center: CGPoint { CGPoint(x: frame.midX, y: frame.midY) }
        @MainActor var onScreen: Bool { !frame.isEmpty && window.bounds.contains(center) }
        /// On screen and not covered by another view.
        @MainActor var hittable: Bool {
            guard onScreen, let top = window.hitTest(center, with: nil) else { return false }
            return top.isDescendant(of: host) || host.isDescendant(of: top)
        }
    }

    private static var windows: [UIWindow] {
        UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows).filter { !$0.isHidden && $0.alpha > 0.01 }
    }
    private static var window: UIWindow? { windows.first(where: \.isKeyWindow) ?? windows.first }

    /// Asks the app's own accessibility interface for its windows, as a screen reader would: SwiftUI then builds the tree.
    private static func wake() {
        typealias Create = @convention(c) (Int32) -> Unmanaged<AnyObject>
        typealias Copy = @convention(c) (AnyObject, CFString, UnsafeMutablePointer<Unmanaged<AnyObject>?>) -> Int32
        guard let lib = dlopen("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices", RTLD_NOW),
              let create = dlsym(lib, "AXUIElementCreateApplication"), let copy = dlsym(lib, "AXUIElementCopyAttributeValue") else { return }
        let read = unsafeBitCast(copy, to: Copy.self)
        func visit(_ element: AnyObject, _ depth: Int) {
            var out: Unmanaged<AnyObject>?
            _ = read(element, "AXChildren" as CFString, &out)
            let children = out?.takeRetainedValue() as? [AnyObject] ?? []
            if depth < 3 { for child in children.prefix(8) { visit(child, depth + 1) } }
        }
        visit(unsafeBitCast(create, to: Create.self)(getpid()).takeRetainedValue(), 0)
    }

    private static func elements() -> [Hit] {
        var hits = collect()
        if hits.isEmpty { wake(); hits = collect() }
        return hits
    }

    /// Every element a screen reader could reach, the topmost window and the topmost page first.
    private static func collect() -> [Hit] {
        var seen = Set<ObjectIdentifier>(), hits: [Hit] = []
        func walk(_ object: NSObject, _ host: UIView, _ window: UIWindow, _ depth: Int) {
            guard depth < 90, hits.count < 3000, seen.insert(ObjectIdentifier(object)).inserted else { return }
            let view = object as? UIView
            if let view, view.isHidden || view.alpha < 0.01 { return }
            if object.accessibilityElementsHidden { return }
            let home = view ?? host
            if object.isAccessibilityElement { hits.append(Hit(element: object, host: home, window: window)) }
            var children = object.accessibilityElements as? [NSObject] ?? []
            if children.isEmpty {
                let n = object.accessibilityElementCount()
                if n > 0, n != NSNotFound { children = (0..<n).compactMap { object.accessibilityElement(at: $0) as? NSObject } }
            }
            for child in children { walk(child, home, window, depth + 1) }
            // A modal view shuts out its siblings.
            let below = view?.subviews ?? []
            for child in below.last(where: { $0.accessibilityViewIsModal && !$0.isHidden }).map({ [$0] }) ?? below { walk(child, child, window, depth + 1) }
        }
        for window in windows.sorted(by: { $0.windowLevel > $1.windowLevel }) {
            var top = window.rootViewController
            while let next = top?.presentedViewController, !next.isBeingDismissed { top = next }
            if let view = top?.viewIfLoaded, view.window === window { walk(view, view, window, 0) }
            walk(window, window, window, 0)
        }
        return hits
    }

    private static func contains(_ hit: Hit, _ text: String) -> Bool { hit.label.contains(text) || hit.value.contains(text) }

    /// As on the iPhone: a control with exactly this label, then one that contains it, then any element. Reachable ones first.
    private static func find(_ text: String) -> Hit? {
        let all = elements().filter { contains($0, text) }
        let ranks: [(Hit) -> Bool] = [{ $0.isControl && $0.label == text }, { $0.isControl && $0.label.contains(text) }, { _ in true }]
        for rank in ranks { if let hit = all.first(where: { rank($0) && $0.hittable }) { return hit } }
        return all.first
    }

    private static func visible(_ text: String) -> Hit? { elements().first { contains($0, text) && $0.onScreen } }

    /// Waits up to `limit` seconds for something `look` finds.
    private static func wait<T>(_ limit: Double, _ look: () -> T?) async -> T? {
        let start = Date()
        while true {
            if let hit = look() { return hit }
            if Date().timeIntervalSince(start) >= limit { return nil }
            await rest(0.1)
        }
    }

    // MARK: Touching

    private static func method<T>(_ object: NSObject, _ name: String, as type: T.Type) -> (Selector, T)? {
        let selector = NSSelectorFromString(name)
        guard object.responds(to: selector) else { return nil }
        return (selector, unsafeBitCast(object.method(for: selector), to: type))
    }
    private static func set(_ object: NSObject, _ name: String, _ value: AnyObject?) {
        if let (s, f) = method(object, name, as: (@convention(c) (NSObject, Selector, AnyObject?) -> Void).self) { f(object, s, value) }
    }
    private static func set(_ object: NSObject, _ name: String, _ value: Int) {
        if let (s, f) = method(object, name, as: (@convention(c) (NSObject, Selector, Int) -> Void).self) { f(object, s, value) }
    }
    private static func set(_ object: NSObject, _ name: String, _ value: Double) {
        if let (s, f) = method(object, name, as: (@convention(c) (NSObject, Selector, Double) -> Void).self) { f(object, s, value) }
    }
    private static func set(_ object: NSObject, _ name: String, _ value: Bool) {
        if let (s, f) = method(object, name, as: (@convention(c) (NSObject, Selector, Bool) -> Void).self) { f(object, s, value) }
    }

    /// What a finger at this point would meet: SwiftUI answers with its own gesture container, which is no view.
    private static func target(_ point: CGPoint, _ window: UIWindow) -> NSObject? {
        guard let view = window.hitTest(point, with: nil) else { return nil }
        guard let type = NSClassFromString("_UIHitTestContext") else { return view }
        let make = NSSelectorFromString("contextWithPoint:radius:"), ask = NSSelectorFromString("_hitTestWithContext:")
        guard (type as AnyObject).responds(to: make) else { return view }
        typealias Make = @convention(c) (AnyClass, Selector, CGPoint, Double) -> AnyObject?
        // Inside a scroll view the deepest view does not know the container, one of the views around it does.
        var around: UIView? = view
        while let next = around {
            if next.responds(to: ask) {
                let context = unsafeBitCast((type as AnyObject).method(for: make), to: Make.self)(type, make, next.convert(point, from: window), 0)
                if let goal = next.perform(ask, with: context)?.takeUnretainedValue() as? NSObject, !(goal is UIView) { return goal }
            }
            around = next.superview
        }
        return view
    }

    /// One finger: down at `from`, held or moved to `to`, up. `false`: this system no longer takes such a touch.
    @discardableResult
    private static func finger(_ from: CGPoint, to: CGPoint? = nil, hold: Double = 0.06, in window: UIWindow,
                               atEnd: () async -> Void = {}) async -> Bool {
        let app = UIApplication.shared, touch = UITouch()
        guard let goal = target(from, window),
              let (eventName, makeEvent) = method(app, "_touchesEvent", as: (@convention(c) (NSObject, Selector) -> UIEvent?).self),
              let (placeName, place) = method(touch, "_setLocationInWindow:resetPrevious:", as: (@convention(c) (NSObject, Selector, CGPoint, Bool) -> Void).self)
        else { return false }
        func send(_ phase: UITouch.Phase, _ point: CGPoint, first: Bool = false) -> Bool {
            set(touch, "setPhase:", phase.rawValue)
            set(touch, "setTimestamp:", ProcessInfo.processInfo.systemUptime)
            place(touch, placeName, point, first)
            guard let event = makeEvent(app, eventName), event.responds(to: NSSelectorFromString("_clearTouches")),
                  let (addName, add) = method(event, "_addTouch:forDelayedDelivery:", as: (@convention(c) (NSObject, Selector, AnyObject, Bool) -> Void).self)
            else { return false }
            _ = event.perform(NSSelectorFromString("_clearTouches"))
            add(event, addName, touch, false)
            app.sendEvent(event)
            return true
        }
        set(touch, "setWindow:", window)
        set(touch, "setTapCount:", 1)
        place(touch, placeName, from, true)
        set(touch, "setView:", goal)
        set(touch, "_setIsFirstTouchForView:", true)
        guard send(.began, from, first: true) else { return false }
        if let to {
            for i in 1...14 {
                await rest(0.016)
                let part = Double(i) / 14
                _ = send(.moved, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
            }
            await rest(max(hold, 0.1))
        } else {
            await rest(hold)
        }
        await atEnd()
        _ = send(.ended, to ?? from)
        return true
    }

    private static func press(_ hit: Hit?, _ name: String, hold: Double = 0.06) async {
        guard let hit else { miss("MISSING '\(name)'"); return }
        // The sign-in page of Plex leads to the real plex.tv unless the fixture server stands in for it.
        if hit.id == "login-kind-plex", !TestPublicHosts.plexIsFixture { miss("REFUSED '\(name)': no Plex fixture address"); return }
        guard hit.hittable else { miss("NOT REACHABLE '\(hit.label)' \(hit.frame): off screen or covered"); return }
        // Read before the press: afterwards the control may be gone.
        let what = "'\(hit.label)' \(hit.frame)"
        if await finger(hit.center, hold: hold, in: hit.window) { log("  pressed \(what)") } else { miss("NO TOUCH on \(what)") }
        await rest(0.8)
    }

    private static func at(_ n: [Double], _ i: Int, _ window: UIWindow) -> CGPoint {
        CGPoint(x: window.bounds.width * n[i], y: window.bounds.height * n[i + 1])
    }

    private static func swipe(_ from: Double, _ to: Double) async {
        guard let window else { miss("NO WINDOW"); return }
        await finger(at([0.5, from], 0, window), to: at([0.5, to], 0, window), in: window)
        await rest(0.7)
    }

    // MARK: Writing

    private static var responder: UIResponder? {
        func look(_ view: UIView) -> UIView? {
            if view.isFirstResponder { return view }
            for child in view.subviews { if let hit = look(child) { return hit } }
            return nil
        }
        return windows.lazy.compactMap(look).first
    }

    private static func type(_ text: String) async {
        guard let field = await wait(5, { responder as? UIKeyInput }) else { miss("NO FIELD has the focus"); return }
        for letter in text { field.insertText(String(letter)); await rest(0.04) }
        log("  typed \(text.count) characters")
        await rest(0.3)
    }

    private static func request(_ path: String, _ verb: String) async {
        guard let url = URL(string: path.hasPrefix("http") ? path : (LiveRun.value("-SwiftlyFixture") ?? "") + path), url.host == "127.0.0.1" else { miss("NOT A LOCAL ADDRESS"); return }
        var request = URLRequest(url: url, timeoutInterval: 6); request.httpMethod = verb
        guard let (data, answer) = try? await URLSession.shared.data(for: request) else { miss("NO ANSWER"); return }
        log("  \((answer as? HTTPURLResponse)?.statusCode ?? 0) \(String(data: data.prefix(300), encoding: .utf8) ?? "")")
    }

    /// Smallest and largest size both on `size`: that moves a Catalyst window (`requestGeometryUpdate` does not). The app puts its
    /// own minimum back 400 ms after the start; the largest size stays, so the window keeps what it got.
    private static func resize(_ size: CGSize, _ window: UIWindow) async {
        guard let scene = window.windowScene, let limits = scene.sizeRestrictions else { miss("NO WINDOW to size"); return }
        await rest(0.6)
        limits.minimumSize = .zero
        limits.maximumSize = size
        limits.minimumSize = size
        func now() -> CGSize { scene.coordinateSpace.bounds.size }
        _ = await wait(4) { abs(now().width - size.width) < 1 && abs(now().height - size.height) < 1 ? true : nil }
        await rest(0.5)
        let got = now(), text = "size \(Int(got.width)) x \(Int(got.height))"
        if abs(got.width - size.width) < 1, abs(got.height - size.height) < 1 { log("  \(text)") } else { miss("NOT THE SIZE: \(text)") }
    }

    // MARK: The script

    /// How many numbers a command needs.
    private static let numbers = ["size": 2, "tapxy": 2, "holdxy": 2, "drag": 4, "drag-hold": 5, "until": 1]

    private static func labels() {
        let all = elements().filter(\.onScreen).map { $0.label + ($0.value.isEmpty ? "" : "=\($0.value)") }.filter { !$0.isEmpty }
        log("  labels: " + all.reduce(into: [String]()) { if $0.last != $1 { $0.append($1) } }.joined(separator: " | "))
    }

    private static func run(_ script: String) async {
        for raw in script.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.isEmpty || line.hasPrefix("#") { continue }
            let cmd = String(line.prefix { $0 != " " }), rest = line.dropFirst(cmd.count).trimmingCharacters(in: .whitespaces)
            let p = rest.split(separator: " ").map(String.init), n = p.compactMap(Double.init)
            log("> \(line)")
            guard let window else { miss("NO WINDOW"); return }
            if let need = numbers[cmd], n.count < need { miss("WRONG: \(cmd) needs \(need) number(s)"); continue }
            switch cmd {
            case "size": await resize(CGSize(width: n[0], height: n[1]), window)
            case "wait": await self.rest(n.first ?? 1)
            case "tap": await press(await wait(8) { find(rest).flatMap { $0.hittable ? $0 : nil } } ?? find(rest), rest)
            case "hold": await press(await wait(8) { find(rest).flatMap { $0.hittable ? $0 : nil } } ?? find(rest), rest, hold: 1.1)
            case "tapid": await press(await wait(8) { elements().first { $0.id == rest } }, rest)
            case "tapxy", "holdxy":
                if !(await finger(at(n, 0, window), hold: cmd == "tapxy" ? 0.06 : n.count > 2 ? n[2] : 1.1, in: window)) { miss("NO TOUCH") }
                await self.rest(0.6)
            case "drag":
                if !(await finger(at(n, 0, window), to: at(n, 2, window), in: window)) { miss("NO TOUCH") }
                await self.rest(0.8)
            case "drag-hold":
                if !(await finger(at(n, 0, window), to: at(n, 2, window), hold: n[4], in: window, atEnd: {
                    labels()
                    if p.count > 5 { await LiveRun.proofShot(p[5]) }
                })) { miss("NO TOUCH") }
                await self.rest(0.8)
            case "down": for _ in 0..<Int(n.first ?? 1) { await swipe(0.75, 0.3) }
            case "up": for _ in 0..<Int(n.first ?? 1) { await swipe(0.35, 0.8) }
            case "seek":
                func reached() -> Hit? { find(rest).flatMap { $0.hittable && $0.frame.maxY < window.bounds.height * 0.86 ? $0 : nil } }
                for _ in 0..<25 where reached() == nil { await swipe(0.7, 0.42) }
                if let hit = find(rest), hit.hittable { log("  found '\(rest)' \(hit.frame)") } else { miss("MISSING '\(rest)' after scrolling") }
            case "activate-label":
                if let hit = await wait(8, { find(rest) }) {
                    if hit.element.accessibilityActivate() { log("  activated '\(hit.label)'") } else { miss("NOT ACTIVATED '\(hit.label)'") }
                    await self.rest(0.8)
                } else { miss("MISSING '\(rest)'") }
            case "action":
                let parts = rest.split(separator: "|", maxSplits: 1).map { $0.trimmingCharacters(in: .whitespaces) }
                guard parts.count == 2 else { miss("WRONG: action LABEL|NAME"); continue }
                // Several elements can carry the label; the one that has the action counts.
                func named(_ hit: Hit) -> UIAccessibilityCustomAction? { hit.element.accessibilityCustomActions?.first { $0.name == parts[1] } }
                if let action = await wait(8, { elements().first { contains($0, parts[0]) && named($0) != nil }.flatMap(named) }) {
                    let done: Bool = if let handler = action.actionHandler { handler(action) } else if let target = action.target as? NSObject {
                        target.perform(action.selector, with: action) != nil
                    } else { false }
                    log("  action '\(parts[1])' answered \(done)")
                    await self.rest(0.8)
                } else {
                    let known = elements().filter { contains($0, parts[0]) }.flatMap { $0.element.accessibilityCustomActions?.map(\.name) ?? [] }
                    miss("MISSING action '\(parts[1])' on '\(parts[0])', there are \(known)")
                }
            case "type": await type(rest == "$SERVER" ? LiveRun.value("-SwiftlyFixture") ?? "" : rest)
            case "clear":
                if let field = responder as? UIKeyInput { for _ in 0..<60 where field.hasText { field.deleteBackward() } } else { miss("NO FIELD has the focus") }
            case "return":
                if let field = responder as? UITextField {
                    if field.delegate?.textFieldShouldReturn?(field) ?? true { field.sendActions(for: .editingDidEndOnExit) }
                } else if let field = responder as? UIKeyInput { field.insertText("\n") } else { miss("NO FIELD has the focus") }
            case "until", "need":
                let names = (cmd == "until" ? rest.dropFirst(p[0].count).trimmingCharacters(in: .whitespaces) : rest).split(separator: "|").map(String.init), begin = Date()
                let hit = await wait(cmd == "until" ? n[0] : 10) { names.first { visible($0) != nil } }
                let text = "UNTIL \(hit ?? "NOTHING of \(names)") after \(String(format: "%.1f", Date().timeIntervalSince(begin))) s"
                if hit == nil { miss(text) } else { log("  \(text)") }
                if cmd == "need", hit == nil { await LiveRun.proofShot("ende"); return }
            case "expect": if visible(rest) != nil { log("  EXPECT PASS '\(rest)'") } else { miss("EXPECT FAIL '\(rest)'") }
            case "absent": if visible(rest) == nil { log("  ABSENT PASS '\(rest)'") } else { miss("ABSENT FAIL '\(rest)'") }
            case "shot": await LiveRun.proofShot(rest)
            case "labels": labels()
            case "frames": for hit in elements().filter({ contains($0, rest) }).prefix(8) { log("  '\(hit.label)' \(hit.frame) \(hit.hittable ? "reachable" : "not reachable")") }
            case "tree":
                let lines = elements().map { "\($0.hittable ? "+" : "-") \($0.isControl ? "control" : "text") '\($0.label)' value='\($0.value)' id='\($0.id)' \($0.frame) actions=\($0.element.accessibilityCustomActions?.map(\.name) ?? [])" }
                try? lines.joined(separator: "\n").write(to: LiveRun.dir.appendingPathComponent("\(rest).txt"), atomically: true, encoding: .utf8)
            case "get": await request(rest, "GET")
            case "post": await request(rest, "POST")
            // Not on the Mac: `openurl` would go to whichever Swiftly the system picks, `home`, `activate` and `rotate` do not exist.
            default: miss("UNKNOWN command")
            }
        }
    }
}
#endif
