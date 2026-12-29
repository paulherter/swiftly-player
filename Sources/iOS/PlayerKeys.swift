import UIKit

/// **One key press in the Mac player and what it means** (F-595), the same keys as the player on Windows and Linux.
/// Pure and built for every device, so `Tests/GatesIOS/PlayerKeysTests` can ask it without a window.
enum PlayerKey: Equatable {
    case playPause, back, forward, louder, quieter, mute, fullScreen, tracks, offering

    /// A held key acts again and again only where that is a movement: seeking and the volume.
    var repeats: Bool {
        switch self {
        case .back, .forward, .louder, .quieter: true
        case .playPause, .mute, .fullScreen, .tracks, .offering: false
        }
    }

    /// Control, Option and Command (AppKit's bits). Shift stays free, and the arrows always carry the bits of the number pad
    /// and of fn: those say where the key sits, not that something else is held.
    private static let others: UInt = 1 << 18 | 1 << 19 | 1 << 20

    /// `code` is the key's place on the keyboard (AppKit's `keyCode`), `characters` what it types without modifiers.
    static func of(code: UInt, characters: String?, modifiers: UInt) -> PlayerKey? {
        guard modifiers & others == 0 else { return nil }
        switch code {
        case 49: return .playPause
        case 123: return .back
        case 124: return .forward
        case 125: return .quieter
        case 126: return .louder
        case 36, 76: return .offering
        default: break
        }
        // A letter counts by what it types (Dvorak, AZERTY); on a layout without Latin letters (Russian) by its place.
        if let typed = characters?.lowercased(), typed.count == 1, typed.allSatisfy(\.isASCII) {
            switch typed {
            case "f": return .fullScreen
            case "t": return .tracks
            case "m": return .mute
            default: return nil
            }
        }
        switch code {
        case 3: return .fullScreen
        case 17: return .tracks
        case 46: return .mute
        default: return nil
        }
    }
}

/// What a press, its repeats and its release do: a press the player took belongs to it until the key is up again.
struct PlayerKeyHold {
    private var held: Set<UInt> = []

    /// Whether the event stays with the player. `take` carries the key out and says whether it did.
    mutating func down(_ code: UInt, key: PlayerKey?, again: Bool, take: (PlayerKey) -> Bool) -> Bool {
        if again {
            guard held.contains(code) else { return false }
            if let key, key.repeats { _ = take(key) }
            return true
        }
        // A new press, even if the last release never came (the app lost the keyboard meanwhile).
        held.remove(code)
        guard let key, take(key) else { return false }
        held.insert(code)
        return true
    }

    mutating func up(_ code: UInt) -> Bool { held.remove(code) != nil }
}

#if targetEnvironment(macCatalyst)
import SwiftUI

/// **The player's keys, taken where AppKit hands them to the app** (`PlayerEscape`'s monitor). As SwiftUI shortcuts the arrows
/// did nothing on the Mac: M and space found their command, a press of an arrow reached the app and ended without one, with
/// and without priority over the system. A key the player has no use for goes on as before.
struct PlayerMacKeys: UIViewRepresentable {
    /// Carries the key out; false when it is not the player's now.
    let take: (PlayerKey) -> Bool

    func makeUIView(context: Context) -> KeyAnchor { KeyAnchor() }
    func updateUIView(_ view: KeyAnchor, context: Context) { view.take = take }
    static func dismantleUIView(_ view: KeyAnchor, coordinator: ()) { view.release() }

    final class KeyAnchor: UIView {
        var take: (PlayerKey) -> Bool = { _ in false }

        override init(frame: CGRect) {
            super.init(frame: frame)
            isUserInteractionEnabled = false
        }
        required init?(coder: NSCoder) { fatalError("not used") }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            release()
            if window != nil { PlayerMacKeys.anchors.append(self) }
        }

        func release() { PlayerMacKeys.anchors.removeAll { $0 === self } }
    }

    /// The players on screen, the newest last.
    private static var anchors: [KeyAnchor] = []
    private static var hold = PlayerKeyHold()

    static func down(code: UInt, characters: String?, modifiers: UInt, again: Bool) -> Bool {
        // On a copy: going full screen can run AppKit's event loop inside `take`, and a release arriving there writes `hold` too.
        var next = hold
        let kept = next.down(code, key: PlayerKey.of(code: code, characters: characters, modifiers: modifiers), again: again) { key in
            // A text field has every key for itself.
            guard !(UIResponder.swiftlyFirst is UITextInput) else { return false }
            return anchors.reversed().contains { $0.take(key) }
        }
        hold = next
        return kept
    }

    static func up(code: UInt) -> Bool { hold.up(code) }
}

private extension UIResponder {
    private static weak var found: UIResponder?

    /// Who has the keyboard: an action without a target goes to exactly that one.
    static var swiftlyFirst: UIResponder? {
        found = nil
        UIApplication.shared.sendAction(#selector(UIResponder.swiftlyNoteFirst), to: nil, from: nil, for: nil)
        return found
    }

    @objc func swiftlyNoteFirst() { UIResponder.found = self }
}
#endif
