#if targetEnvironment(macCatalyst)
import SwiftUI
import UIKit

/// **Hides the Mac pointer while the player's controls are away**, like every desktop player: it comes back with the
/// next movement (the hover handler of the player shows the controls, and that releases the pointer again).
/// SwiftUI's `pointerVisibility` is macOS-only, so two ways work together: a `UIPointerInteraction` whose style is `hidden`
/// (holds through the smallest movements, but the system asks for it only when the pointer moves), and AppKit's own
/// "hidden until the mouse moves" for the pointer that already rests (``MacPointer``).
/// The interaction sits on the topmost view above the player. Not on the window's root view: the player is a full-screen
/// presentation of its own, and the root view behind it is out of the window meanwhile, so it was never asked.
/// `menu` is read here and not in the player's body: opening a menu must not re-evaluate the whole player.
struct PlayerPointerRest: View { // lint-components: allow (invisible, draws nothing)
    let hidden: Bool
    let menu: PlayerMenuSession

    var body: some View { PlayerPointerHidden(hidden: hidden && !menu.holdsPlayback) }
}

/// The resting pointer, through AppKit (Catalyst has no Swift name for `NSCursor`).
@MainActor enum MacPointer {
    /// Hides the pointer until the mouse moves, only while it stands over the content of the app's own window.
    static func rest() {
        guard let app = (NSClassFromString("NSApplication") as? NSObject.Type)?.value(forKey: "sharedApplication") as? NSObject,
              let window = app.value(forKey: "keyWindow") as? NSObject,
              let point = (window.value(forKey: "mouseLocationOutsideOfEventStream") as? NSValue)?.cgPointValue,
              let content = (window.value(forKey: "contentLayoutRect") as? NSValue)?.cgRectValue, content.contains(point),
              let type = NSClassFromString("NSCursor"),
              let method = class_getClassMethod(type, NSSelectorFromString("setHiddenUntilMouseMoves:")) else { return }
        typealias Hide = @convention(c) (AnyClass, Selector, Bool) -> Void
        unsafeBitCast(method_getImplementation(method), to: Hide.self)(type, method_getName(method), true)
    }
}

private struct PlayerPointerHidden: UIViewRepresentable {
    let hidden: Bool

    func makeUIView(context: Context) -> PointerAnchor { PointerAnchor() }

    func updateUIView(_ view: PointerAnchor, context: Context) {
        guard view.hold.hidden != hidden else { return }
        view.hold.hidden = hidden
        view.hold.interaction?.invalidate()
        if hidden { MacPointer.rest() }
    }

    static func dismantleUIView(_ view: PointerAnchor, coordinator: ()) { view.release() }
}

final class PointerHold: NSObject, UIPointerInteractionDelegate {
    var hidden = false
    weak var interaction: UIPointerInteraction?

    func pointerInteraction(_ interaction: UIPointerInteraction, styleFor region: UIPointerRegion) -> UIPointerStyle? {
        hidden ? UIPointerStyle.hidden() : nil
    }
}

final class PointerAnchor: UIView {
    let hold = PointerHold()
    private weak var host: UIView?

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
    }
    required init?(coder: NSCoder) { fatalError("not used") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        release()
        guard let window else { return }
        var top: UIView = self
        while let above = top.superview, above !== window { top = above }
        let interaction = UIPointerInteraction(delegate: hold)
        top.addInteraction(interaction)
        hold.interaction = interaction
        host = top
        AppLog.writeOut("[Zeiger] an \(type(of: top)), Grundseite: \(top === window.rootViewController?.view)")
    }

    func release() {
        if let interaction = hold.interaction { host?.removeInteraction(interaction) }
        hold.interaction = nil
        host = nil
    }
}
#endif
