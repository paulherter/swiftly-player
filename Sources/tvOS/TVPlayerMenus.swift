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
    /// Where the season button stands (global): the season list hangs right under it, its left edge on the button's.
    var seasonAnchor: CGRect = .zero
    @State private var shown = false
    /// The row each level was left from (level id -> row id), so Back lands on the entry it came from, not on the first row.
    @State private var cameFrom: [String: String] = [:]

    var body: some View {
        // The host's closures first, so the core reads fresh inputs below.
        let _ = { session.host = host }()
        // "Untertitel & Ton" is the shared full-screen sheet (`PlayerOptionsLayer`, `TVPlayerScreen`), not this box.
        if let kind = session.kind, kind != .folgen, kind != .tracks, kind != .settings, let model = session.model {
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
                .scaleEffect(shown && session.isOpen ? 1 : 0.96, anchor: hangsFromPill ? .topLeading : .topTrailing)
                .opacity(shown && session.isOpen ? 1 : 0)
                .appMenuLook()
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: hangsFromPill ? .topLeading : .topTrailing)
                // The season box hangs right under the season button, its left edge on the button's.
                .padding(.top, hangsFromPill ? seasonAnchor.maxY + SwiftlyTokens.TV.Spacing.xs : SwiftlyMenuMetric.TV.top)
                .padding(.leading, hangsFromPill ? seasonAnchor.minX : 0)
                .padding(.trailing, hangsFromPill ? 0 : SwiftlyMenuMetric.TV.side)
                .ignoresSafeArea()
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
