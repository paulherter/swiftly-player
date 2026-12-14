import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

// **The player's menus on Apple TV** (design "Swiftly-Player-Menues-2", TV frames 20 to 27, and the player bar's TV frame).
//
// The core builds every level (`PlayerMenusModel`, via the shared `PlayerMenuSession` / `PlayerMenuSpecs`); this file only
// draws a `MenuLevelSpec` for ten feet and the remote: 72 pt rows, white focus with dark text, one box that takes the place of
// the bar's capsule (top right; the season box hangs under the pill, top left). Menu goes one level back, then closes.
// "Zeit anpassen": left / right steps the time by 0.1 s without a focused button.

// MARK: - The layer

/// The menu over the player: nothing mounted while no menu is open (it stays for the close motion).
struct TVPlayerMenuHost: View {  // lint-components: allow tv composer with own look, package tv mode pending (name shared with other platforms)
    let session: PlayerMenuSession
    let host: PlayerMenuHost
    /// "Problem melden" is not on Apple TV.
    var canReport = false
    /// Called after a row picked an audio or subtitle track: the box closes at once, as in Apple's players (Back stays the way
    /// out of the box without a choice). The host closes through its own path, so focus returns to the bar button that opened it.
    var closeAfterPick: () -> Void = {}
    @State private var shown = false
    /// The row each level was left from (level id -> row id), so Back lands on the entry it came from, not on the first row.
    @State private var cameFrom: [String: String] = [:]

    var body: some View {
        // The host's closures first, so the core reads fresh inputs below.
        let _ = { session.host = host }()
        if let kind = session.kind, kind != .folgen, let model = session.model {
            let menus = model.menus
            let current = session.navigator.current
            let level = current.flatMap { session.level($0) } ?? PlayerMenuSession.root(kind)
            let built = PlayerMenuSpecs(menus: menus, tab: session.tab, canReport: canReport)
                .build(level, isRoot: current == nil)
            let hangsFromPill = kind == .seasons
            SwiftlyMenuPanel(spec: built.spec, wide: level == .tracks(tab: .subtitles) || level == .tracks(tab: .audio),
                      raised: hangsFromPill, restore: cameFrom[built.spec.id]) { act($0, built) }
                .id(built.spec.id)
                .transition(.opacity)
                .scaleEffect(shown && session.isOpen ? 1 : 0.96, anchor: hangsFromPill ? .topLeading : .top)
                .opacity(shown && session.isOpen ? 1 : 0)
                .appMenuLook()
                // Apple's own layout (AVPlayerViewController): the panel comes down from the top edge over a dark fade, centred.
                // The season box keeps hanging under its pill.
                .offset(y: hangsFromPill || (shown && session.isOpen) ? 0 : -80)
                .background(alignment: .top) {
                    if !hangsFromPill {
                        LinearGradient(colors: [.black.opacity(0.85), .clear], startPoint: .top, endPoint: .bottom)
                            .frame(height: 620).opacity(shown && session.isOpen ? 1 : 0).allowsHitTesting(false)
                            .ignoresSafeArea()
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: hangsFromPill ? .topTrailing : .top)
                // The season box hangs under the Folgen box's first row, its left edge in line with the Folgen box's.
                .padding(.top, hangsFromPill ? SwiftlyMenuMetric.TV.top + SwiftlyMenuMetric.TV.boxPad + SwiftlyMenuMetric.TV.row + 8 : SwiftlyMenuMetric.TV.top)
                .padding(.trailing, (hangsFromPill ? SwiftlyMenuMetric.TV.side : 0) + (hangsFromPill ? TVFolgenMetric.width - SwiftlyMenuMetric.TV.width : 0))
                .onAppear { withAnimation(SwiftlyMenuMotion.open) { shown = true } }
                .onChange(of: session.isOpen) { _, open in
                    if !open { cameFrom = [:] }
                    withAnimation(open ? SwiftlyMenuMotion.open : SwiftlyMenuMotion.close) { shown = open }
                }
                .animation(SwiftlyMenuMotion.switch, value: built.spec.id)
        }
    }

    private func act(_ action: MenuAction, _ built: PlayerMenuBuilt) {
        func press(_ id: String) { if let core = built.actions[id] { session.press(core) } }
        switch action {
        case .back: session.back()
        case let .segment(id) where id.hasPrefix("picture:"): press(id)
        case let .segment(id): withAnimation(SwiftlyMenuMotion.open) { session.tab = id == "audio" ? .audio : .subtitles }
        case .search: break
        case let .select(id):
            if let core = built.actions[id], case .open = core { cameFrom[built.spec.id] = id }
            press(id)
            // Only a track choice closes the box; other rows (speed, sleep, quality) keep it open to show the new check mark.
            if let core = built.actions[id], case let .player(intent) = core {
                switch intent {
                case .selectAudio, .selectSubtitle: closeAfterPick()
                default: break
                }
            }
        case let .footer(id), let .toggle(id, _): press(id)
        case let .capsule(id, value): press("\(id):\(value)")
        case let .step(ms): press(ms < 0 ? "earlier" : "later")
        case .reset: press("reset")
        }
    }
}

/// **The Folgen box** (`PlayerMenuKind.folgen`): the episodes (or chapters) panel of the same menu session as the other boxes,
/// so it opens, closes and is swapped for another menu with the same motion, and Back and the focus return treat it alike.
/// The content is the host's; the season list hangs under its pill as a second box (`TVPlayerMenuHost` with its own session).
struct TVFolgenLayer<Content: View>: View {
    let session: PlayerMenuSession
    @ViewBuilder let content: (PlayerMenuPanelTab) -> Content
    @State private var shown = false

    var body: some View {
        if session.kind == .folgen {
            content(session.panelTab)
                .opacity(shown && session.isOpen ? 1 : 0)
                .scaleEffect(shown && session.isOpen ? 1 : 0.96, anchor: .topTrailing)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                .padding(.top, SwiftlyMenuMetric.TV.top)
                .padding(.trailing, SwiftlyMenuMetric.TV.side)
                .onAppear { withAnimation(SwiftlyMenuMotion.open) { shown = true } }
                .onChange(of: session.isOpen) { _, open in
                    withAnimation(open ? SwiftlyMenuMotion.open : SwiftlyMenuMotion.close) { shown = open }
                }
                .allowsHitTesting(session.isOpen)
        }
    }
}

/// Draws nothing itself: the label decides, and the style only presses.
private struct TVFlat: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.scaleEffect(configuration.isPressed ? 0.98 : 1)
    }
}

// MARK: - The bar: pill and capsule (player-leiste SPEC, Apple TV)

extension View {
    /// One glass for every part of the bar: black 18 % over an ultra-thin material (dark), hairline edge, no shadow.
    func tvBarGlass<S: InsettableShape>(_ shape: S) -> some View {
        background {
            ZStack {
                // glass-check: allow Apple TV port pending (iPhone first); moves to swiftlyGlass with the port.
                Rectangle().fill(.ultraThinMaterial).environment(\.colorScheme, .dark)
                Theme.scrimGlass
            }
            .clipShape(shape)
        }
        .overlay { shape.strokeBorder(Theme.glassEdge, lineWidth: 1) }
    }
}

/// One half of the capsule (88 x 88, glyph 38).
struct TVBarHalf: View {
    let symbol: String
    let label: LocalizedStringKey
    var open = false
    let action: () -> Void

    var body: some View {
        Button(action: action) { Face(symbol: symbol, open: open) }
            .buttonStyle(TVFlat())
            .accessibilityLabel(Text(label))
    }

    private struct Face: View {
        @Environment(\.isFocused) private var focused
        let symbol: String
        let open: Bool

        var body: some View {
            Image(icon: symbol, size: 38)
                .font(.app(size: 38, weight: .medium))  // lint-components: allow tv type role pending (Design)
                .foregroundStyle(focused ? Theme.reason : Theme.font)
                .frame(width: 88, height: 88)
                .background {
                    Circle().fill(focused ? Color.white : (open ? Color.white.opacity(0.18) : .clear)).lift(focused)
                }
                .scaleEffect(focused ? Theme.focusMagnifierSmall : 1)
                .animation(Theme.focusAnimation, value: focused)
        }
    }
}

/// The capsule: Folgen, Untertitel and Einstellungen side by side in one glass (no X and no Übergeben on Apple TV: Menu closes).
struct TVBarCapsule<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        HStack(spacing: 0) { content }
            .tvBarGlass(Capsule())
    }
}
