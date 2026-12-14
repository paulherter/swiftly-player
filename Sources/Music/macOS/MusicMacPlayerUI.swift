import Observation
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Which side pane the full player shows beside the cover (as on the iPad landscape).
enum MusicMacPane: Equatable {
    case lyrics, queue
}

/// **What the window shows of the player:** whether the full player is open and which pane it carries. The bar, the
/// full player and the menu commands read and change this one place.
@MainActor
@Observable
final class MusicMacPlayerUI {
    static let shared = MusicMacPlayerUI()
    var isOpen = false
    var pane: MusicMacPane = .lyrics

    func open() { isOpen = true }
    func close() { isOpen = false }

    /// The bar's lyrics and queue buttons: open the full player on that pane, or close it when it already shows it.
    func toggle(_ wanted: MusicMacPane) {
        if isOpen && pane == wanted { isOpen = false } else { pane = wanted; isOpen = true }
    }
}

/// The Wiedergabe menu: Space, ⌘→ and ⌘← like the Player Mac, ⌘↑/⌘↓ volume, ⌥⌘S shuffle, ⌥⌘R repeat, ⌥⌘→/⌥⌘← seek 10 s. A menu key equivalent fires before a text field, so
/// Space checks the first responder: while a field is editing it types the space there, otherwise it toggles playback.
struct MusicMacPlayerCommands: Commands {
    var body: some Commands {
        CommandMenu("Wiedergabe") {
            Button("Abspielen / Pause") {
                if let field = NSApp.keyWindow?.firstResponder as? NSTextView, field.isEditable {
                    field.insertText(" ", replacementRange: NSRange(location: NSNotFound, length: 0))
                } else {
                    AppCore.shared.player.toggle()
                }
            }
                .keyboardShortcut(.space, modifiers: [])
            Button("Nächster Titel") { Self.trackKey(#selector(NSResponder.moveToEndOfLine(_:))) { AppCore.shared.player.next() } }
                .keyboardShortcut(.rightArrow, modifiers: .command)
            Button("Vorheriger Titel") { Self.trackKey(#selector(NSResponder.moveToBeginningOfLine(_:))) { AppCore.shared.player.previous() } }
                .keyboardShortcut(.leftArrow, modifiers: .command)
            Divider()
            Button("Lauter") { Self.volumeKey(by: 0.1, up: true) }
                .keyboardShortcut(.upArrow, modifiers: .command)
            Button("Leiser") { Self.volumeKey(by: -0.1, up: false) }
                .keyboardShortcut(.downArrow, modifiers: .command)
            Button("Zufall") { let player = AppCore.shared.player; player.setShuffle(!player.now.shuffle) }
                .keyboardShortcut("s", modifiers: [.option, .command])
            Button("Wiederholen") { AppCore.shared.player.cycleRepeat() }
                .keyboardShortcut("r", modifiers: [.option, .command])
            Button("10 Sekunden vor") { Self.skip(by: 10) }
                .keyboardShortcut(.rightArrow, modifiers: [.option, .command])
            Button("10 Sekunden zurück") { Self.skip(by: -10) }
                .keyboardShortcut(.leftArrow, modifiers: [.option, .command])
        }
    }

    /// The bar's volume slider keeps its value under this key (`@AppStorage`), so a key press moves the slider too.
    /// ⌘↑/⌘↓ belong to the cursor while a text field is editing: pass the key on to it.
    private static func volumeKey(by step: Double, up: Bool) {
        if let field = NSApp.keyWindow?.firstResponder as? NSTextView, field.isEditable {
            field.doCommand(by: up ? #selector(NSResponder.moveToBeginningOfDocument(_:)) : #selector(NSResponder.moveToEndOfDocument(_:)))
            return
        }
        nudgeVolume(by: step)
    }

    /// ⌘←/⌘→ belong to the cursor while a text field is editing: pass the key on to it, otherwise skip the track.
    private static func trackKey(_ command: Selector, skip: () -> Void) {
        if let field = NSApp.keyWindow?.firstResponder as? NSTextView, field.isEditable {
            field.doCommand(by: command)
            return
        }
        skip()
    }

    private static func nudgeVolume(by step: Double) {
        // A Sonos group carries the sound: same path as the bar slider (group volume 0...100 in the core).
        if let sonos = AppCore.shared.session.connect, sonos.sonosName != nil {
            sonos.sonosVolumeStep(step > 0 ? 1 : -1)
            return
        }
        let defaults = UserDefaults.standard
        let current = defaults.object(forKey: "playerLautstaerke") as? Double ?? 1
        let value = min(max(current + step, 0), 1)
        defaults.set(value, forKey: "playerLautstaerke")
        AppCore.shared.player.setVolume(value)
    }

    private static func skip(by seconds: Double) {
        let player = AppCore.shared.player
        let duration = player.now.duration ?? 0
        guard duration > 0 else { return }
        player.seek(to: min(max(player.position() + seconds, 0), duration))
    }
}
