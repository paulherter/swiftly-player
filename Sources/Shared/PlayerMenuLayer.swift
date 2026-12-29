import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

// **The menus of the player's buttons** (Ton & Untertitel, Optionen, Übergeben an …, the season button), drawn with
// the shared menu box.
//
// The core builds every level (`PlayerMenusModel`, `PlayerMenus`): which rows exist, their order, their words and what
// a press does. This file owns no list of options. It turns a core page into a `MenuLevelSpec` (`PlayerMenuSpecs`),
// fills the inputs only the host knows (group, subtitle look, seasons, devices) and carries out the host actions.

/// The anchors: where each opening button sits (global frame).
struct PlayerMenuAnchors {
    var frames: [PlayerMenuKind: CGRect] = [:]
    /// The whole top-right capsule: the Folgen box hangs from its lower right edge.
    var capsule: CGRect = .zero
    /// The Folgen button (episodes, or chapters of a film): not a menu of this layer, but it takes the place of an open one.
    var folgen: CGRect = .zero
}

extension View {
    /// Reports the button's frame so the box can grow from it.
    func menuAnchor(_ kind: PlayerMenuKind, into anchors: Binding<PlayerMenuAnchors>) -> some View {
        onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { anchors.wrappedValue.frames[kind] = $0 }
    }

    /// Reports the Folgen button's frame, so a tap on it while a menu is open reaches it (see `PlayerOptionsLayer.holes`).
    func folgenAnchor(into anchors: Binding<PlayerMenuAnchors>) -> some View {
        onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { anchors.wrappedValue.folgen = $0 }
    }
}

// MARK: - The layer

/// The menu layer over the player: nothing mounted while closed.
struct PlayerOptionsLayer: View {
    let session: PlayerMenuSession
    let anchors: PlayerMenuAnchors
    let host: PlayerMenuHost
    let canReport: Bool
    var canLock = true
    /// Live TV: no playback speed in the menus.
    var hidesSpeed = false
    /// The menus come as one glass sheet from below (iPhone and iPad player, frame A) instead of a box under their button.
    /// The season list stays a box: it hangs from the season button inside the sheet.
    var sheet = false
    /// The content of the episode box (`.folgen`) for the tab it opened at; only the screen that has such a box gives it.
    var folgen: ((PlayerMenuPanelTab) -> AnyView)? = nil
    /// The sheet's header title for the `.folgen` box: `nil` where the content draws its own header (the episodes panel), a
    /// word where it has none (Live TV's channel list).
    var folgenTitle: Text? = nil
    /// Read here so the box redraws when the switch flips.
    @AppStorage("technikschild") private var techBadge = false

    var body: some View {
        // The host's closures first, so the core reads fresh inputs below.
        let _ = {
            var host = host
            let base = host.inputs
            let badge = techBadge
            host.inputs = { var inputs = base(); inputs.techBadge = badge; return inputs }
            session.host = host
        }()
        if let kind = session.kind, let model = session.model {
            let menus = model.menus
            if sheet && kind != .seasons {
                SwiftlyPlayerFullMenu(isOpen: session.isOpen, navigator: session.navigator, close: { session.close() },
                                   back: { session.back() }, contentKey: "\(kind)",
                                   title: kind == .folgen ? folgenTitle : sheetTitle(kind),
                                   levelTitle: { id in session.level(id).map { levelTitle($0, menus: menus) } },
                                   closeLabel: Text("Schließen"), root: {
                    if kind == .folgen, let folgen { folgen(session.panelTab) }
                    // The two menus of the sheet are built by hand (`PlayerMenuSheets`); their pages stay the shared levels.
                    else if kind == .settings { PlayerSettingsContent(menus: menus, canReport: canReport, session: session) { session.press($0) } }
                    else if kind == .tracks { PlayerTracksContent(page: menus.tracks, pictureShown: { session.pictureShown }) { session.press($0) } }
                    else { levelView(PlayerMenuSession.root(kind), menus: menus, isRoot: true) }
                }, pushed: { id in
                    if let level = session.level(id) { levelView(level, menus: menus, isRoot: false) }
                })
                .appMenuLook()
            } else {
                box(kind: kind, menus: menus)
                    .appMenuLook()
            }
        }
    }

    /// A pushed level's title in the sheet's header, after its back arrow: the core's title of that page.
    private func levelTitle(_ level: PlayerMenuLevel, menus: PlayerMenus) -> Text {
        let built = PlayerMenuSpecs(menus: menus, tab: session.tab, canReport: canReport, canLock: canLock, hidesSpeed: hidesSpeed, sheet: sheet)
            .build(level, isRoot: false)
        return Text(verbatim: built.spec.backTitle ?? "")
    }

    /// The title in the sheet's header (v2): the word of the button that opened it.
    private func sheetTitle(_ kind: PlayerMenuKind) -> Text {
        switch kind {
        case .tracks: Text("Untertitel & Ton")
        case .settings: Text("Einstellungen")
        case .folgen: Text("Folgen")
        case .handoff: Text("Übergeben an")
        case .seasons: Text("Staffel")
        }
    }

    private func box(kind: PlayerMenuKind, menus: PlayerMenus) -> some View {
        SwiftlyMenuPresenter(isOpen: session.isOpen, anchor: anchor(for: kind), navigator: session.navigator,
                          close: { session.close() }, passThrough: holes(for: kind), contentKey: "\(kind)",
                          preferredWidth: kind == .folgen ? SwiftlyMenuMetric.folgenWidth : SwiftlyMenuMetric.width, root: {
                if kind == .folgen, let folgen { folgen(session.panelTab) } else {
                    levelView(PlayerMenuSession.root(kind), menus: menus, isRoot: true)
                }
            }, pushed: { id in
                if let level = session.level(id) { levelView(level, menus: menus, isRoot: false) }
            })
    }

    /// Where a box hangs from: its own button; the episode box from the capsule's lower right edge, as it always did.
    private func anchor(for kind: PlayerMenuKind) -> CGRect {
        guard kind == .folgen else { return anchors.frames[kind] ?? .zero }
        let c = anchors.capsule, f = anchors.folgen
        guard c != .zero, f != .zero else { return f }
        return CGRect(x: f.minX, y: c.minY, width: c.maxX - f.minX, height: c.height)
    }

    /// The bar's own buttons stay tappable under the closing backdrop, Folgen among them: one tap swaps the open menu for the
    /// episode box (without its hole the backdrop took the tap and only closed the menu). The panel's season button has no
    /// bar beside it.
    private func holes(for kind: PlayerMenuKind) -> [CGRect] {
        guard kind != .seasons else { return [] }
        let buttons = [PlayerMenuKind.tracks, .settings, .handoff].compactMap { anchors.frames[$0] }
        return anchors.folgen == .zero ? buttons : buttons + [anchors.folgen]
    }

    /// A pushed page's list (and Aussehen's example beside it): the sheet's list width, twice on Apple TV like everything in
    /// the sheet, so the pages are no smaller than the lists they came from.
    private static var pageWidth: CGFloat {
        #if os(tvOS)
        CGFloat(380) * SwiftlyPending.sheetTV
        #else
        CGFloat(360)
        #endif
    }

    /// Aussehen's settings: on Apple TV wide enough that four choices of one size carry their whole word.
    private static var lookListWidth: CGFloat {
        #if os(tvOS)
        CGFloat(460) * SwiftlyPending.sheetTV
        #else
        pageWidth
        #endif
    }

    /// Aussehen's page height on Apple TV: the screen between the title band and an equal band below; elsewhere none.
    private static var lookAreaHeight: CGFloat? {
        #if os(tvOS)
        CGFloat(1080 - 2 * 183)
        #else
        nil
        #endif
    }

    /// Aussehen's two halves: centred to each other on Apple TV, top-aligned elsewhere (unchanged there).
    private static var lookAlignment: VerticalAlignment {
        #if os(tvOS)
        .center
        #else
        .top
        #endif
    }

    /// Aussehen's example is a small screen: its text shrinks by the example's share of the real one (Apple TV); elsewhere
    /// the example keeps the settings page's reading.
    private static var previewTextScale: CGFloat {
        #if os(tvOS)
        // A little above the true share, so the sample reads from the sofa.
        pageWidth / 1920 * 1.4
        #else
        1
        #endif
    }

    /// Every other pushed page (Zeit anpassen, the pickers): the phone and iPad keep the menu's own width.
    private static var listPageWidth: CGFloat {
        #if os(tvOS)
        pageWidth
        #else
        SwiftlyMenuMetric.width
        #endif
    }

    private func levelView(_ level: PlayerMenuLevel, menus: PlayerMenus, isRoot: Bool) -> AnyView {
        let built = PlayerMenuSpecs(menus: menus, tab: session.tab, canReport: canReport, canLock: canLock, hidesSpeed: hidesSpeed,
                                    sleepDeadlineMs: session.host.sleepDeadlineMs(),
                                    smallWindow: session.host.openSmallWindow != nil, sheet: sheet)
            .build(level, isRoot: isRoot)
        let plain = SwiftlyMenuLevelView(spec: built.spec) { act($0, built) }
        // Apple TV: a pushed page is drawn at the phone's measures and doubled as a whole, like every measure of the sheet
        // (`sheetTV`), so its rows, steps and buttons keep their proportions instead of sitting small in a wide frame.
        #if os(tvOS)
        let list = isRoot ? AnyView(plain) : AnyView(TVDoubled(width: level == .subtitleLook ? Self.lookListWidth : Self.pageWidth) { plain })
        #else
        let list = AnyView(plain)
        #endif
        // **Aussehen in the player sheet: the settings on the left, the example on the right**, the same preview as the
        // settings page (`SubtitlePreview`), fed by the look the player holds, so it follows every tap.
        if sheet, level == .subtitleLook {
            // Centred in the sheet, both halves the same weight.
            // Both halves stand in the middle of the height too.
            return AnyView(HStack(alignment: Self.lookAlignment, spacing: SwiftlyTokens.Spacing.blockGap) {
                Spacer(minLength: 0)
                list.frame(width: Self.lookListWidth, alignment: .topLeading)
                SubtitlePreview(look: SubtitleLook(session.host.inputs().look), cornerRadius: Theme.cornerArea,
                                textScale: Self.previewTextScale)
                    .frame(maxWidth: Self.pageWidth)
                Spacer(minLength: 0)
            }
            // The sheet's page area grows with its content (it scrolls), so `maxHeight: .infinity` left the pair at the top;
            // on Apple TV it gets the screen's height between the title band and an equal band below, measured on 5e5662e63.
.frame(minHeight: Self.lookAreaHeight, maxHeight: .infinity, alignment: Self.lookAreaHeight == nil ? .top : .center))
        }
        // Every other pushed page of the sheet (Zeit anpassen, the pickers): one list in the middle, not at the left edge.
        if sheet, !isRoot {
            return AnyView(HStack(alignment: .top, spacing: 0) {
                Spacer(minLength: 0)
                list.frame(width: Self.listPageWidth).fixedSize(horizontal: true, vertical: false)
                Spacer(minLength: 0)
            }.frame(maxHeight: .infinity, alignment: .top))
        }
        return AnyView(list)
    }

    private func act(_ action: MenuAction, _ built: PlayerMenuBuilt) {
        func press(_ id: String) { if let core = built.actions[id] { session.press(core) } }
        switch action {
        case .back: session.back()
        case let .segment(id) where id.hasPrefix("picture:"): press(id)
        case let .segment(id): withAnimation(SwiftlyMenuMotion.open) { session.tab = id == "audio" ? .audio : .subtitles }
        case .search: press("search")
        case let .select(id) where id == PlayerMenuSpecs.smallWindowID:
            session.close()
            session.host.openSmallWindow?()
        case let .footer(id), let .select(id), let .toggle(id, _): press(id)
        case let .capsule(id, value): press("\(id):\(value)")
        case let .step(ms): press(ms < 0 ? "earlier" : "later")
        case .reset: press("reset")
        }
    }
}

#if os(tvOS)
/// A pushed sheet page on Apple TV: laid out at the phone's width and doubled, taking the doubled room in the layout too (a
/// plain scale left the layout at the small height and the box clipped the lower half).
private struct TVDoubled<Content: View>: View {
    let width: CGFloat
    @ViewBuilder let content: () -> Content
    @State private var height: CGFloat = 0

    var body: some View {
        let factor = SwiftlyPending.sheetTV
        content()
            .frame(width: width / factor)
            .fixedSize(horizontal: false, vertical: true)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            .scaleEffect(factor, anchor: .top)
            .frame(width: width, height: height * factor, alignment: .top)
    }
}
#endif
