import Combine
import SwiftUI
import SwiftlyDesign
import struct SwiftlyCore.PlayerChapters

// The iPhone player's frame A (v2 Design-Chat): the title top left, hand over and the X as two glass circles top right, and
// above the timeline a row of glass buttons (Folgen, Untertitel & Ton, Einstellungen) with a fixed slot at its right end.

// MARK: - Glyph buttons

/// The app's icons for the package's player controls.
var playerIcon: SwiftlyPlayerIcon { { Image(icon: $0, size: $1) } }

/// **The X of the player, once.** The bar, the layers' header and the start veil all use this, so the X never changes
/// look or place between loading, playing and an open layer.
struct PlayerCloseEntry: View {
    let mass: PlayerMetric
    var label: LocalizedStringKey = "Player schließen"
    let action: () -> Void

    var body: some View {
        SwiftlyPlayerCloseButton(label: Text(label), icon: playerIcon, action: action).appParts()
    }
}

// MARK: - Top right

/// **Hand over and close, each one glass circle** (design A, v2 Design-Chat): top right, no capsule. Without hand over (no TV,
/// or in a group) only the X stays.
struct BarTop<Handover: View>: View {
    let close: () -> Void
    @ViewBuilder let handover: Handover

    #if targetEnvironment(macCatalyst)
    @State private var fullOn = MacFullScreen.isOn
    #endif

    var body: some View {
        HStack(spacing: SwiftlyPending.playerControlGap) {
            handover
            #if targetEnvironment(macCatalyst)
            // The Mac window has a full screen and nothing else reached it.
            BarCircleEntry(symbol: fullOn ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right",
                           label: fullOn ? "Vollbild verlassen" : "Vollbild") {
                MacFullScreen.playerToggle()
            }
            // Esc, the green button and the menu change it as well, so the window says when it has (Funde-2 row 11).
            .onReceive(MacFullScreen.changed) { _ in fullOn = MacFullScreen.isOn }
            #endif
            // The one X of player and menus (`SwiftlyCloseButton`): the menu's X sits on this spot with this look.
            SwiftlyCloseButton(label: Text("Player schließen"), icon: playerIcon, action: close)
        }
        .appParts()
    }
}

/// One glass circle of the top right (hand over).
struct BarCircleEntry: View {
    let symbol: String
    let label: LocalizedStringKey
    let action: () -> Void

    var body: some View {
        SwiftlyPlayerCircle(symbol: symbol, label: Text(label), icon: playerIcon, action: action).appParts()
    }
}

// MARK: - The row of glass buttons above the timeline

/// **The row of glass buttons** (design A): Folgen (or Sender), Untertitel & Ton, Einstellungen, and at the right end the fixed
/// slot for the offers of the next step (skip intro, next episode). Each button opens the one sheet from below.
struct BarRow<Slot: View>: View {
    let showFolgen: Bool
    /// The first button: the episode list, or the channel list in live mode.
    var listSymbol = "rectangle.stack.fill"
    /// The core's word for what plays (`playerListLabel`): "Sender", "Folgen" or "Kapitel".
    var listLabel: String
    let folgen: () -> Void
    let tracks: () -> Void
    let settings: () -> Void
    @Binding var anchors: PlayerMenuAnchors
    @ViewBuilder let slot: Slot
    @State private var narrow = false

    var body: some View {
        // The words give way from the right, whole ones only: three cut words said nothing.
        ViewThatFits(in: .horizontal) {
            row(words: 3)
            row(words: 2)
            row(words: 1)
            row(words: 0)
        }
        // Exactly the pills' height (32 on the iPhone): a taller frame put air between the pills and the bottom margin.
        .frame(height: SwiftlyPlayerPill.height(compact: SwiftlyPlayerPill.compact || narrow))
        .environment(\.swiftlyPlayerPillsCompact, narrow)
        .onGeometryChange(for: Bool.self) { $0.size.width < Theme.playerRowNarrow } action: { narrow = $0 }
        .appParts()
    }

    /// The row with the words of its first `words` buttons; the others are the round symbol alone.
    private func row(words: Int) -> some View {
        HStack(spacing: SwiftlyPending.playerControlGap) {
            if showFolgen {
                SwiftlyPlayerPill(symbol: listSymbol, title: Text(verbatim: listLabel), showsTitle: words > 0, icon: playerIcon, action: folgen)
                    .folgenAnchor(into: $anchors)
            }
            SwiftlyPlayerPill(symbol: "captions.bubble.fill", title: Text("Untertitel & Ton"), showsTitle: words > (showFolgen ? 1 : 0),
                              icon: playerIcon, action: tracks)
                .menuAnchor(.tracks, into: $anchors)
            SwiftlyPlayerPill(symbol: "slider.horizontal.3", title: Text("Einstellungen"), showsTitle: words > (showFolgen ? 2 : 1),
                              icon: playerIcon, action: settings)
                .menuAnchor(.settings, into: $anchors)
            // The empty, fixed slot at the right end: whatever comes (skip intro, recap, next episode) takes this place.
            Spacer(minLength: 0)
            slot
        }
    }
}

#if targetEnvironment(macCatalyst)
/// The Mac window's own full screen (green traffic light, ⌃⌘F): UIKit has no call for it, so the key AppKit window is asked.
@MainActor enum MacFullScreen {
    /// The window has finished entering or leaving full screen, whoever asked for it. AppKit's own notifications by name.
    static let changed = NotificationCenter.default.publisher(for: Notification.Name("NSWindowDidEnterFullScreenNotification"))
        .merge(with: NotificationCenter.default.publisher(for: Notification.Name("NSWindowDidExitFullScreenNotification")))
        .receive(on: RunLoop.main)

    /// Whether the window is in full screen now (`NSWindowStyleMaskFullScreen`, bit 14).
    static var isOn: Bool {
        guard let type = NSClassFromString("NSApplication") as? NSObject.Type,
              let app = type.value(forKey: "sharedApplication") as? NSObject,
              let window = (app.value(forKey: "keyWindow") as? NSObject) ?? (app.value(forKey: "windows") as? [NSObject])?.first,
              let mask = window.value(forKey: "styleMask") as? UInt
        else { return false }
        return mask & (1 << 14) != 0
    }

    /// Whether the player's own button put the window into full screen: only then closing the player takes it out again;
    /// a window that was full screen before stays so.
    private static var enteredByPlayer = false

    /// The player's button: remembers who switched full screen on.
    static func playerToggle() {
        enteredByPlayer = !isOn
        toggle()
    }

    /// The player closes: leaves full screen if the player's button entered it, and only then.
    static func playerClosed() {
        guard enteredByPlayer else { return }
        enteredByPlayer = false
        if isOn { toggle() }
    }

    /// Esc in full screen: leaves full screen (whoever entered it) and keeps the player open; the next Esc closes the player.
    static func leave() {
        enteredByPlayer = false
        toggle()
    }

    static func toggle() {
        guard let type = NSClassFromString("NSApplication") as? NSObject.Type,
              let app = type.value(forKey: "sharedApplication") as? NSObject,
              let window = (app.value(forKey: "keyWindow") as? NSObject) ?? (app.value(forKey: "windows") as? [NSObject])?.first
        else { return }
        window.perform(NSSelectorFromString("toggleFullScreen:"), with: nil)
    }
}
#endif
