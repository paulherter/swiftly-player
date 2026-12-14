#if DEBUG
import SwiftUI
import UIKit
import SwiftlyDesign

/// Test probe (only with SWIFTLY_TAB_HIT_LOG=<file>): once per frame while the tab strip is not drawn (`.aside` / `.hidden`),
/// which window and view a touch at a tab's spot would reach - the keyboard, the strip's shield, or the page beneath
/// ("exposed"). Lets a test prove "no taps through the tab bar" without racing the keyboard animation from XCUITest, which
/// waits for the app to be idle before every touch. Read by the test, never by the app.
///
/// Line format: `t=<ms> mode=<bottom|aside|hidden> keyboard=<up|moving> taker=<shield|app:<view class>|none> exposed=<true|false>`
/// (exposed: the page would take the touch while the keyboard does not cover the strip - it is `up` between its did-show and
/// will-hide notifications; its window is not in the app's list, so coverage is read from those);
/// a line `change mode=...` marks every change of the strip's mode. `SWIFTLY_TAB_HIT_X=<fraction>` picks the spot across
/// the screen (default 0.85, the last tab); the height is the middle of the strip.
struct TabStripProbe: UIViewRepresentable {
    let mode: SwiftlyTabBarMode
    static let log = ProcessInfo.processInfo.environment["SWIFTLY_TAB_HIT_LOG"]

    func makeUIView(context: Context) -> Probe { Probe() }
    func updateUIView(_ view: Probe, context: Context) { view.mode = mode }

    final class Probe: UIView {
        var mode: SwiftlyTabBarMode = .bottom { didSet { if mode != oldValue { changed = true } } }
        private var changed = false
        /// The on-screen keyboard stands (did show ... will hide): it covers the strip, nothing beneath can be reached.
        private var keyboardUp = false
        private var link: CADisplayLink?
        private let start = CACurrentMediaTime()
        private static let xFraction = Double(ProcessInfo.processInfo.environment["SWIFTLY_TAB_HIT_X"] ?? "") ?? 0.85

        override init(frame: CGRect) {
            super.init(frame: frame)
            isUserInteractionEnabled = false
            isAccessibilityElement = false
            let center = NotificationCenter.default
            center.addObserver(self, selector: #selector(keyboardShown), name: UIResponder.keyboardDidShowNotification, object: nil)
            center.addObserver(self, selector: #selector(keyboardLeaves), name: UIResponder.keyboardWillHideNotification, object: nil)
        }
        @objc private func keyboardShown() { keyboardUp = true }
        @objc private func keyboardLeaves() { keyboardUp = false }
        required init?(coder: NSCoder) { fatalError() }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            link?.invalidate()
            link = nil
            guard window != nil, TabStripProbe.log != nil else { return }
            let l = CADisplayLink(target: self, selector: #selector(tick))
            l.add(to: .main, forMode: .common)
            link = l
        }

        @objc private func tick() {
            guard let window else { return }
            if changed { changed = false; write("change mode=\(name(mode))") }
            guard mode != .bottom else { return }
            let point = CGPoint(x: window.bounds.width * Self.xFraction,
                                y: window.bounds.maxY - window.safeAreaInsets.bottom - Theme.stripHeight / 2)
            let taker = taker(of: point, in: window)
            let exposed = taker.hasPrefix("app:") && !keyboardUp
            write("t=\(Int((CACurrentMediaTime() - start) * 1000)) mode=\(name(mode)) keyboard=\(keyboardUp ? "up" : "moving") taker=\(taker) exposed=\(exposed)")
        }

        /// What the app's window would hand the touch to: the strip's shield or a view of the page.
        private func taker(of point: CGPoint, in window: UIWindow) -> String {
            guard let view = window.hitTest(point, with: nil) else { return "none" }
            if view is SwiftlyTouchShieldView { return "shield" }
            return "app:" + NSStringFromClass(type(of: view))
        }

        private func name(_ mode: SwiftlyTabBarMode) -> String {
            switch mode {
            case .bottom: "bottom"
            case .aside: "aside"
            case .hidden: "hidden"
            default: "other"
            }
        }

        private func write(_ line: String) {
            guard let path = TabStripProbe.log else { return }
            let data = Data((line + "\n").utf8)
            if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() }
            else { try? data.write(to: URL(fileURLWithPath: path)) }
        }
    }
}
#endif
