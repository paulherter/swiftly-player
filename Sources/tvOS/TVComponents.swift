import JellyfinKit
import func SwiftlyCore.ratingText
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

// MARK: - Focus in custom button styles

/// Why `@Environment(\.isFocused)` and not `@FocusState`:
///
/// `FocusState` belongs to the view that holds it, so a style reused on every page would
/// need each page to keep and pass down its own flag. `isFocused` lives in the environment
/// of the button itself, and SwiftUI sets it exactly where `makeBody` runs, so the style
/// knows by itself.
///
/// The detour through an inner view is needed: `makeBody` is a function, not a view, and
/// `@Environment` read there stays empty.

/// The tile: it grows when focused. Nothing else.
///
/// Two earlier attempts were off, an accent ring and then a gray surface around it. Both
/// **added** something to the tile, and both looked clean on two single tiles but muddy in
/// a row with six neighbors.
///
/// What remains is distance: the focused tile stands closer. It is also the only option
/// that needs no decoration, and the design says the artwork should be the only color in
/// the room.
///
/// Explicitly not `.buttonStyle(.card)`: Apple's card brings shadow, parallax and a flash. Tiles show focus with
/// their own growth (1.10), edge of light and sheen sweep, drawn by `SwiftlyTile` (`.tv`).
struct TileStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    /// For labels that are not a `SwiftlyTile` (look and plan choices): they have no focused look of their own,
    /// so the style lifts and magnifies them as before.
    var lifts = false

    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration, lifts: lifts)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        let lifts: Bool
        @Environment(\.isFocused) private var focus
        @Environment(\.tilePreload) private var preload

        var body: some View {
            configuration.label
                // The focused look (scale, soft shadow, caption) is the tile's own (`SwiftlyTile`, size .tv).
                .lift(lifts && focus)
                .scaleEffect(lifts && focus ? Theme.focusMagnifier : 1)
                .animation(Theme.focusAnimation, value: focus)
                // **Fetch the series state before the click**, debounced: swiping through a
                // row triggers nothing, while someone resting 150 ms on a tile usually has
                // the state by the time they press, and the series page's main button names
                // the right episode immediately.
                .task(id: focus) {
                    guard focus, let preload else { return }
                    try? await Task.sleep(for: .milliseconds(150))
                    guard !Task.isCancelled else { return }
                    await preload()
                }
        }
    }
}

extension View {
    /// **The one shadow of tvOS**, only while focused, and barely there: focus is shown by
    /// the white surface or a picture's magnification, not by depth. Round 3 on the device: even
    /// `.2 / 16 / 6` read as heavy under the white player buttons, so this is all that is left.
    func lift(_ on: Bool) -> some View {
        self.shadow(color: .black.opacity(on ? 0.12 : 0), radius: 6, y: 2)
    }
}

extension TVSpec {
    /// The rest level of a small profile picture (header, account strip): the veil that opens on focus instead of a ring.
    /// (Not in `tv-spec.json`: Android TV dims through its own helper.)
    static let pictureDimIdle: Double = 0.22
}

extension View {
    /// **Focus on a picture (profile pictures, round or square): no ring, anywhere**.
    /// The same two signals the tiles give, lift (the soft shadow) and growth, and instead of an outline the picture
    /// brightens: it rests under a dark veil of `dim` strength that opens when focus arrives. One place for the profile
    /// picker, the header picture and the account strip; `TVSpec.pictureDimIdle` is the quiet rest level of the small
    /// ones, the picker passes its stronger one. The maintainers' Apple check fails on a focus-conditioned outline in `Sources/tvOS`.
    func pictureFocus<S: Shape>(_ on: Bool, shape: S, dim: Double, grow: CGFloat = Theme.focusMagnifierSmall) -> some View {
        self.overlay { shape.fill(Theme.reason.opacity(on ? 0 : dim)).allowsHitTesting(false) }
            .lift(on)
            .scaleEffect(on ? grow : 1)
            .animation(Theme.focusAnimation, value: on)
    }
}

extension EnvironmentValues {
    /// What a tile preloads while it holds focus. Set by `TileMenu`, read by
    /// `TileStyle`.
    @Entry var tilePreload: (@MainActor () async -> Void)? = nil
}

// MARK: - Profile picker

/// **A large profile picture in the cold-start picker.** Focus is the tile's lift and magnification and the picture
/// brightening (``View/pictureFocus(_:shape:dim:grow:)``); at rest it is dimmed. No ring, never the accent: see the header
/// rule in `Style.swift`.
struct ProfilePickerStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focus
        @Environment(\.isEnabled) private var released

        var body: some View {
            let on = focus && released
            configuration.label
                // At rest dimmed (stronger while the picker waits), brightened and lifted on focus; no ring.
                .pictureFocus(on, shape: Circle(), dim: !released ? TVSpec.pickerDimWaitingOpacity : TVSpec.pickerDimIdleOpacity,
                              grow: Theme.focusMagnifier)
                .scaleEffect(configuration.isPressed && released ? TVSpec.pressScale : 1)
                .animation(Theme.focusAnimation, value: released)
                .animation(Theme.pressCurve(configuration.isPressed), value: configuration.isPressed)
        }
    }
}

// MARK: - Tile

extension SwiftlyTile where Content == ItemImage {
    /// The content of a tile: image, title, subtitle. Deliberately **not** a button: a tile sometimes leads to a page
    /// (`NavigationLink`) and sometimes starts playback (`Button`); the caller puts `TileStyle()` over it. In the grid
    /// the tile carries only its title (`withUnderRow` false). Watched: picture dimmed, title quiet.
    /// `playerMark`: the film player's episode box keeps the package's own mark.
    init(image: URL?, title: String, subline: String? = nil, landscape: Bool = false, progress: Double? = nil,
         withUnderRow: Bool = true, mark: TileMark? = nil, watched: Bool = false, substitute: CollectionMosaic? = nil,
         symbolText: String? = nil, blur: String? = nil, slot: ArrivalSlot? = nil, leadingCorner: AnyView? = nil,
         playerMark: Bool = false) {
        let under = withUnderRow ? subline : nil
        self.init(mode: landscape ? .landscape : .poster, url: image, symbolText: symbolText, blur: blur, slot: slot,
                  mosaic: substitute.map { ($0.model, $0.collection, $0.art) }, title: title, subtitle: under,
                  progress: progress, mark: mark, watched: watched,
                  corner: playerMark ? nil : AppTile.badge(mark).map { AnyView(TVPictureMark(badge: $0)) },
                  leadingCorner: leadingCorner,
                  accessibilityLabel: [title, under].compactMap { $0 }.joined(separator: ", "))
    }
}

/// **The mark at a picture's top right, set in far enough for the rounder corners**: the watched check on a dark plate of
/// 52 x 44, a word on the package's plate. The package puts its own mark 6 from the edge, where the corner cuts it.
private struct TVPictureMark: View {
    let badge: SwiftlyTileBadge
    /// Together with the package's 6: 14 from the picture's edges.
    private static let inset: CGFloat = 8
    private static let wordFactor: CGFloat = 1.7

    var body: some View {
        Group {
            switch badge {
            case .watched:
                Image(systemName: "checkmark")
                    .font(.app(size: SwiftlyTokens.TypeScale.captionStrong.size * 2, weight: .bold))
                    .foregroundStyle(Theme.font)
                    .frame(width: 52, height: 44)
                    .background(SwiftlyTokens.Colors.badgeTileSurface.color,
                                in: RoundedRectangle(cornerRadius: 15, style: .continuous))  // lint-components: allow the check's own corner from the TV measures
            case .text(let word):
                Text(verbatim: word)
                    .font(.app(size: SwiftlyTokens.TypeScale.captionStrong.size * Self.wordFactor, weight: .semibold))
                    .lineLimit(1)
                    .modifier(SwiftlyTileBadgePlate(factor: Self.wordFactor))
            }
        }
        .padding(Self.inset)
        .accessibilityHidden(true)
    }
}

// MARK: - Top bar

/// The four sections, at the top rather than the bottom. On tvOS navigation is at the top,
/// and a bar at the bottom edge would be unreachably far from the eye.
enum Region: Int, CaseIterable, Identifiable {
    case start, movies, seriesList, live, watchlist, search
    var id: Int { rawValue }

    /// The section's page scrolls under the tabs, so the soft shade belongs under them once it has moved. Start clips its rows
    /// below the bar and the guide fills exactly the room under it. A new section has to answer here.
    var scrollsUnderTabs: Bool {
        switch self {
        case .movies, .seriesList, .watchlist, .search: true
        case .start, .live: false
        }
    }

    var name: LocalizedStringKey {
        switch self {
        case .start:     "Start"
        case .movies:     "Filme"
        case .seriesList:    "Serien"
        case .live:      "Live TV"
        case .watchlist: "Merkliste"
        case .search:     "Suche"
        }
    }

    /// The tab's glyph, the same drawing as the iPhone's bottom bar (`Region.tabAsset` there): the outline at rest, the
    /// filled twin on the open tab. Live TV has no filled twin, so it keeps its symbol.
    func glyph(selected: Bool) -> Image {
        let base: String
        switch self {
        case .start:      base = "icon.tab-home"
        case .movies:     base = "icon.tab-movies"
        case .seriesList: base = "icon.tab-series"
        case .search:     base = "icon.tab-search"
        case .watchlist:  base = "icon.bookmark-simple"
        case .live:       return Image(icon: "play.tv")
        }
        return Image(selected ? base + ".fill" : base)
    }
}

/// Tabs on the left, profile (and the offer badge and heart) on the right.
///
/// Deliberately left-aligned rather than centered like Apple's: the whole app is left-
/// aligned, so the first tab starts at the page edge where the content below starts too.
/// There is no logo in the bar; the app's name is not repeated on a page.
struct HeaderBar: View {
    @Binding var section: Region
    let model: AppModel
    /// Whether the core's tab list has Live TV (`AppTabsVm`); the tab sits after Serien.
    var liveShown = false
    var onProfile: () -> Void
    /// What is playing on other devices.
    var takeover: [RemoteSession] = []
    /// Open groups that can be joined (same badge, with a counter).
    var groups: [SharedGroup] = []
    var badgePressed: () -> Void
    /// Increments when a panel of the badge closes, then focus belongs to it again (a panel
    /// is not a change of place).
    var badgeFocus = 0
    /// Increments after switching accounts from the profile picker: focus is then on the
    /// profile picture, and a press opens the profile again, so the profile is reachable
    /// right away.
    var profileFocus = 0
    /// Increments when a page sends the focus up to its own tab (Live TV's Back from deep in the guide).
    var tabFocus = 0

    /// Which tab currently has focus, `nil` once it is in the content.
    @FocusState private var atTab: Region?
    @FocusState private var atBadge: Bool
    @FocusState private var atProfile: Bool
    @State private var profileCatchUp: Task<Void, Never>?
    /// Between the offer badge, the bookmark and the profile picture.
    private static let rightGap: CGFloat = 12

    /// Disabled as soon as another page lies on top (`barPresent`), so re-claiming focus no
    /// longer pulls it back.
    @Environment(\.isEnabled) private var released

    var body: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.xl) {
            // The tabs lie side by side in one glass capsule; the open one is a lighter capsule in it.
            HStack(spacing: 0) {
                // **The watchlist is a tab again.** It was briefly a round button next to
                // the profile picture, but two circles side by side looked muddy, so it
                // came back. As a word in the bar it sits among the other sections, where
                // people look for it.
                // Switched off in Appearance, the watchlist has no tab.
                // The watchlist is no tab: it is the filled symbol at the right, as on the iPhone.
                ForEach(Region.allCases.filter { $0 != .watchlist && ($0 != .live || liveShown) }) { b in
                    Button { section = b } label: {
                        HStack(spacing: SwiftlyTVLook.tabGap) {
                            TVTabGlyph(image: b.glyph(selected: section == b), open: section == b)
                            Text(b.name)
                        }
                    }
                        .buttonStyle(.tvTopTab(selected: section == b))
                        .focused($atTab, equals: b)
                }
            }
            .swiftlyTVBar()
            .onChange(of: atTab != nil || atBadge || atProfile, initial: true) { _, now in LiveBack.barHasFocus = now }
            .focusSection()
            // Focus entering the bar lands on the open tab, never on the first one.
            .defaultFocus($atTab, section)
            // **The click switches, not the focus.** The other way round was built for a
            // while because it is common on tvOS, but it assumes focus reliably lands on
            // the open tab when coming from below. It does not: tvOS searches
            // geometrically, and three attempts to redirect it either had no effect,
            // flickered visibly or made the bar unreachable.
            //
            // With the click as the switch, the geometric landing is harmless: you just
            // stand on "Suche" without being there.

            Spacer(minLength: 0)

            // **Left of the profile picture, and only when there is something.** A badge
            // that is always there and mostly says nothing is decoration. This one appears
            // when something plays elsewhere and disappears again, so it is also not in the
            // focus path while it has nothing to offer.
            //
            // **Its own, tighter spacing for the three on the right.** The bar uses 48 pt
            // between the tabs and this group, which is too much between badge, heart and
            // profile picture. They belong together; apart, it looked as if the badge had not
            // found room.
            HStack(spacing: Self.rightGap) {
                if !takeover.isEmpty || !groups.isEmpty {
                    OfferingBadge(continueWatching: takeover, groups: groups,
                                      action: badgePressed)
                        .frame(maxWidth: SwiftlyTokens.TV.Size.tvBadgeMax)
                        .focused($atBadge)
                        // The panel grows from here (`BadgeOrigin`).
                        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
                            BadgeOrigin.point = CGPoint(x: $0.midX, y: $0.midY)
                        }
                        .focusSection()
                        .transition(Theme.motionReduced ? .opacity : .opacity.combined(with: .scale(scale: 0.9)))
                }

                // **The watchlist, as on the iPhone: only the filled symbol, no surface at rest**. No heart in the bar: the TV shows no support entry here (E:5, E:153).
                if model.watchlistShown {
                    Button { section = .watchlist } label: {
                        // The tabs' glyph size and type, always the filled symbol: the watchlist is filled everywhere in the
                        // app.
                        WatchlistGlyph(open: section == .watchlist)
                    }
                    .buttonStyle(SymbolStyle())
                    .accessibilityLabel(Text("Merkliste"))
                    .accessibilityAddTraits(section == .watchlist ? [.isButton, .isSelected] : .isButton)
                    .focusSection()
                }

                Button(action: onProfile) {
                    let image = model.userImageURL()
                    ProfileCharacter(name: model.session?.userName ?? "?",
                                  image: image,
                                  // As tall as the glass bar beside it.
                                  size: SwiftlyTVLook.barHeight,
                                  withoutImage: image.map { AccountSwitchTransition.shared.withoutImage.contains($0) } ?? false)
                        // **One view per image URL**, otherwise the old profile picture
                        // would flash briefly on landing (like `ProfileTarget` on iPhone).
                        .id(image)
                        // While the new profile picture flies in, there is none here yet.
                        .opacity(AccountSwitchTransition.shared.transition.map { $0.replaced } ?? true ? 1 : 0)
                }
                .buttonStyle(ProfileStyle())
                .focused($atProfile)
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frameRect in
                    AccountSwitchTransition.shared.targetReport(frameRect)
                }
                // An image without a label is an unnamed key.
                .accessibilityLabel(Text("Profil und Einstellungen"))
                .focusSection()
            }
            // **A soft dark veil just behind the right group**, so the bookmark and the profile picture read on a bright
            // cover. A
            // radial fade far wider than the group, with no edge anywhere: the full-width halo before read as a box.
            .background {
                // A broad, soft darkening of the corner, not a shadow you can place: far wider, a lower
                // peak and a long eased falloff, so no edge or spot reads.
                EllipticalGradient(stops: [.init(color: .black.opacity(0.40), location: 0),
                                           .init(color: .black.opacity(0.30), location: 0.25),
                                           .init(color: .black.opacity(0.16), location: 0.5),
                                           .init(color: .black.opacity(0.06), location: 0.75),
                                           .init(color: .clear, location: 1)],
                                   center: .center, startRadiusFraction: 0, endRadiusFraction: 0.5)
                    .frame(width: 960, height: 560)
                    .allowsHitTesting(false)
            }
        }
        .padding(.horizontal, Theme.edgePage)
        // Safe area at the top and sides so the spacing matches; see `Theme.barTop`.
        .frame(height: Theme.stripHeight)
        .padding(.top, Theme.barTop)
        // Horizontal too: the bar sits above the section stack and would not inherit its
        // edge inset otherwise. The first tab would then sit 80 pt further in than the
        // content below.
        .ignoresSafeArea(edges: [.top, .horizontal])
        .animation(Theme.motion(SwiftlyMotion.standard), value: takeover.map(\.id))
        .animation(Theme.motion(SwiftlyMotion.standard), value: groups.map(\.id))
        .onChange(of: badgeFocus) { _, _ in atBadge = true }
        .onChange(of: tabFocus) { _, _ in atTab = section }
        #if DEBUG
        // `-fokus reiter`: focus on the "Filme" tab (design: start-reiter).
        .task {
            guard DebugLaunch.has("-fokus", "reiter") else { return }
            for wait in [300, 700, 1500] {
                try? await Task.sleep(for: .milliseconds(wait))
                atTab = .movies
            }
        }
        #endif
        // **And a second attempt.** The bar only becomes focusable again in the same pass
        // (`barPresent`), and SwiftUI discards an assignment made in that pass, the same
        // lesson as in the player.
        .onChange(of: profileFocus) { _, _ in
            atProfile = true
            profileCatchUp?.cancel()
            profileCatchUp = Task { @MainActor in
                for wait in [80, 250, 600] {
                    try? await Task.sleep(for: .milliseconds(wait))
                    // Once it sticks, or when the profile is open by now, there is no
                    // second attempt; otherwise a late tick would pull focus back from
                    // where the user just went.
                    guard !Task.isCancelled, released else { return }
                    if atProfile { break }
                    atProfile = true
                }
                AppLog.writeOut("[Fokus] Profilbild oben nach Kontowechsel: \(atProfile)")
            }
        }
        #if DEBUG
        .onChange(of: atProfile) { _, now in
            if AccountSwitchRun.an { AccountSwitchTransition.note("fokus: profilbild oben \(now) · leiste frei \(released)") }
        }
        #endif
    }
}

// `Uebernahmeabzeichen` is now `OfferingBadge` in `TVShared.swift`: the same badge,
// now also for open groups.
//
// **Deliberately with device name and title, not just a symbol.** A symbol alone raises the
// question of what it does, and pressing it would accidentally pause the film on the other
// device.

// `ProfileCharacter` now lives in `Sources/Shared/Components.swift` and takes the size as a
// parameter: `ProfileCharacter(name:image:size: 60)`.
//
// **Two things look different from before**, both design rather than technical: the
// background is a green gradient instead of the flat `Theme.erhoeht` surface, and the ring
// is 1 instead of 2 thick. The letter is computed from the size (60 x 0.38 = 22.8 instead
// of a fixed 27). To keep the old look, the three values would need to become parameters of
// the shared component, as `Badge` already does.

/// Focus on the profile picture.
///
/// `TileStyle` alone is not enough here: `focusMagnifier` (1.06) on 60 pt is four points, which is invisible from three
/// meters. Hence `focusMagnifierSmall`, and because an image cannot brighten like a tile surface, the picture rests under a
/// light veil that opens on focus (``View/pictureFocus(_:shape:dim:grow:)``). No ring, no accent.
struct ProfileStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focus

        var body: some View {
            configuration.label
                .pictureFocus(focus, shape: Circle(), dim: TVSpec.pictureDimIdle)
        }
    }
}

/// A lone symbol in the bar or over the picture: **no surface and no ring at rest**,
/// a white circle with the dark symbol when focused, the same jump as a button.
///
/// The heart used to borrow `ProfileStyle`, and its accent ring around a bare symbol
/// looked like a badge rather than a key.
/// The bookmark at the top right: in the accent on a round glass as high as the bar while the watchlist is open, and dark
/// on the white focus circle like every other symbol; the label's own white beat the style's dark.
private struct WatchlistGlyph: View {
    let open: Bool
    @Environment(\.isFocused) private var focused
    var body: some View {
        Image("icon.bookmark-simple.fill").renderingMode(.template)
            .font(.app(size: SwiftlyTVLook.tabGlyph, weight: .regular))
            .foregroundStyle(focused ? Theme.reason : (open ? Theme.accent : Theme.font))
            .frame(width: SwiftlyTVLook.barHeight, height: SwiftlyTVLook.barHeight)
            .background { if open, !focused { Color.clear.swiftlyGlass(.knopf, in: Circle()) } }
            .contentShape(Circle())
    }
}

struct SymbolStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focus

        var body: some View {
            configuration.label
                .foregroundStyle(focus ? Theme.reason : Theme.font)
                .background { Circle().fill(Theme.focusWhite).opacity(focus ? 1 : 0) }
                .scaleEffect(configuration.isPressed ? 0.97 : (focus ? Theme.focusPillMagnifier : 1))
                .animation(Theme.focusAnimation, value: focus)
        }
    }
}

// MARK: - Action panel

/// **A panel fades in with its glass, but is there from the first frame.** From presence 0 its rows count as absent, and an
/// assignment of the focus there is lost, at times for good (measured: twelve in a row): the focus stayed on the disabled
/// trigger, and Menu closed the app.
private struct PanelFade: ViewModifier {
    let presence: Double
    static let floor = 0.02
    func body(content: Content) -> some View { content.swiftlyFadeAsOne(presence) }
}

extension AnyTransition {
    static var tvPanel: AnyTransition {
        .modifier(active: PanelFade(presence: PanelFade.floor), identity: PanelFade(presence: 1))
    }
}

/// The card of a panel under its trigger, the same for every one: the rows stand `ActionPanel.inset` in from the edge, so the
/// focused first or last row keeps its own round corners instead of being cut by the card's (SP-030).
struct PanelCard: ViewModifier {
    func body(content: Content) -> some View {
        content
            .padding(ActionPanel.inset)
            .clipShape(RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous))
            // **The app's flat glass, no shadow.** `.knopf`, not `.menue`: the menu level carries a soft shadow, and glass on
            // the TV has none. The page behind is darkened by `ActionPanel.veil`.
            .swiftlyGlass(.knopf, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous))
            .focusSection()
    }
}


/// A row of a menu: 76 high, white with dark ink in focus, like every row of the TV. The package's `.tvRow` is a row of a
/// page (84 high, its own corner).
struct TVMenuRowStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    static let height: CGFloat = 76

    func makeBody(configuration: Configuration) -> some View { EntryBody(configuration: configuration) }

    private struct EntryBody: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focus
        @Environment(\.isEnabled) private var released

        var body: some View {
            configuration.label
                // One weight in both states: a changing weight would tween with the focus.
                .partText(SwiftlyPartsTheme.rowTitleTV)
                .foregroundStyle(!released ? Theme.fontVeryQuiet : (focus ? Theme.reason : SwiftlyTokens.Colors.textOnGlass.color))
                .padding(.horizontal, ActionPanel.categoryInset)
                .frame(height: TVMenuRowStyle.height)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(focus ? Theme.focusWhite : .clear,
                            in: RoundedRectangle(cornerRadius: SwiftlyTVLook.menuRow, style: .continuous))
        }
    }
}

/// The entries behind the More button.
///
/// **It opens at the trigger, not from the bottom.** On iPhone this is a sheet taking half
/// the screen; there the thumb is at the bottom and the way is short. On the TV the trigger
/// sits in the middle of the picture, and a panel sliding in from below would have nothing
/// to do with it. Three to five rows also cover no screen, which stays reserved for whole
/// views.
///
/// What is in it is **not** this view's business: the list comes in as `[TitleAction]`
/// and is the same everywhere.
struct ActionPanel: View {
    let actions: [TitleAction]
    @Binding var opened: Bool
    /// **Which row is selected: it carries the accent.**
    ///
    /// Panels with a selection (filter, sort, library) used to show it only through the
    /// symbol: filled checkmark against empty circle, both in white. That is a shape step,
    /// and it survives three meters as little as a brightness step does, the same reason
    /// the selected filter chip carried the accent (see `SwiftlyChipStyle`). Since the chip's
    /// choice moved into this panel, the accent came with it.
    ///
    /// `nil` means a list of actions, no selection.
    var selected: Int? = nil
    /// **A heading before a row**: a divider with the title below. In the title menu of
    /// movies and series, "Bibliotheken" stands above the individual libraries, set apart
    /// from "Alle" and "Sammlungen", which are not libraries. The same heading as in
    /// `SwiftlySheet` on iPhone.
    var category: (Int) -> LocalizedStringKey? = { _ in nil }

    /// **The row focus starts on, and the list scrolls to.** The first one unless the caller
    /// knows better: with ten seasons the panel opens on the running one, which may sit
    /// below the edge. Unlike `selected` it changes nothing about how a row looks.
    var start = 0

    /// Focus has to move in when the panel opens. tvOS does not move it by itself while the
    /// trigger stays, and it does.
    @FocusState private var focus: Int?
    /// How far down the page the panel may reach, set by `panel(under:)`.
    @Environment(\.panelRoom) private var room

    var body: some View {
        // **Scrolls only when it has to.** A short list is laid out as before; once it is
        // taller than the room under the trigger, the same rows go into a scroll view that
        // ends at the title-safe edge. Focus then pulls the off-screen rows in by itself.
        Group {
            if contentHeight <= max(0, (room ?? .infinity) - 2 * Self.inset) {
                rows
            } else {
                ScrollViewReader { reader in
                    ScrollView(showsIndicators: false) { rows }
                        .task { reader.scrollTo(start, anchor: .center) }
                }
                .frame(height: max(0, (room ?? 0) - 2 * Self.inset))
            }
        }
        .frame(width: panelWidth)
        .modifier(PanelCard())
        .task { await swiftlyTakeFocus(free: { focus == nil }) { focus = start } }
        .onExitCommand { opened = false }
    }

    /// A heading adds about 80.
    private var contentHeight: CGFloat {
        CGFloat(actions.count) * TVMenuRowStyle.height + CGFloat(actions.indices.filter { category($0) != nil }.count) * 80
    }

    private var rows: some View {
        VStack(alignment: .leading, spacing: 0) {
            // **By position, not by `TitleAction.id`.** That id is a fresh UUID every time the
            // list is built, and the page builds it on every redraw (the play-on poll redraws it
            // every few seconds). New ids mean new rows, inserted mid slide-up, and an inserted
            // row does not ride along with the card: it stands at its end place and fades in.
            ForEach(Array(actions.enumerated()), id: \.offset) { pair in
                if let over = category(pair.offset) {
                    VStack(alignment: .leading, spacing: 0) {
                        SeparatorLine()
                        Text(over)
                            .font(Theme.group)
                            .tracking(Theme.lockGroup)
                            .textCase(.uppercase)
                            .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, Self.categoryInset)
                            .padding(.top, Theme.railsHeaderPadding)
                            .padding(.bottom, SwiftlyTokens.TV.Spacing.xs)
                            .accessibilityAddTraits(.isHeader)
                    }
                }
                Button {
                    // Close first, then act: several actions open something themselves, and
                    // a sheet above an open sheet would be wrong.
                    opened = false
                    pair.element.perform()
                } label: {
                    let row = HStack(spacing: selected != nil ? 20 : 22) {
                        if selected != nil {
                            // Design: a 30 check in a 32 slot for the selected row, empty otherwise.
                            Image(icon: "checkmark", size: 30)
                                .opacity(pair.offset == selected ? 1 : 0)
                                .frame(width: 32)
                        } else {
                            Image(icon: pair.element.symbol)
                                .frame(width: 38)
                        }
                        // One line: the row has a fixed height, a long season or library name wrapped out of it.
                        pair.element.label.lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    if pair.element.cautionary {
                        row.foregroundStyle(Theme.warning)
                    } else {
                        row
                    }
                }
                .buttonStyle(TVMenuRowStyle())
                .accessibilityAddTraits(pair.offset == selected ? .isSelected : [])
                .focused($focus, equals: pair.offset)
                .id(pair.offset)
            }
        }
        .frame(width: panelWidth)
    }

    /// Selection menus (sort, filter, library) are 420 wide in the design; action lists with
    /// longer labels keep the wide panel.
    private var panelWidth: CGFloat { (selected != nil ? Self.menuWidth : Self.width) - 2 * Self.inset }
    static let menuWidth: CGFloat = 420
    static let inset: CGFloat = 12
    /// How dark the page behind an open panel is.
    static let veil: Double = 0.32

    /// **The width is fixed, the position is not.**
    ///
    /// Three to five rows with symbol and text need it; narrower, the longer labels wrap.
    /// The placement relies on it, so it lives here and not as a number in the `frame`.
    static let width: CGFloat = 620

    /// Space between trigger and panel.
    static let padding: CGFloat = 16

    /// The inset of the heading: the same as a row's text (`TVMenuRowStyle`) and the
    /// `SeparatorLine`, so everything sits on one edge.
    static let categoryInset: CGFloat = 26

    /// **Which edge the panel hangs from under its trigger.**
    ///
    /// It aligns to the trigger's left edge. If the trigger is so far right that the panel
    /// would run out, it aligns to the right edge instead, which is what a menu on the Mac
    /// does. Finally it is clamped into the area: on the TV its edge is the title-safe
    /// area, and nothing beyond it is drawn.
    static func left(firer: CGRect, in area: CGSize) -> CGFloat {
        let left = firer.minX + width <= area.width
            ? firer.minX
            : firer.maxX - width
        return min(max(0, left), max(0, area.width - width))
    }
}

// MARK: - Panels hang from their trigger

/// How much height is left for a panel under its trigger, down to the page's bottom edge.
/// `nil` outside `panel(under:)`: then the panel takes what its parent offers.
private struct PanelRoom: EnvironmentKey {
    static let defaultValue: CGFloat? = nil
}

extension EnvironmentValues {
    fileprivate var panelRoom: CGFloat? {
        get { self[PanelRoom.self] }
        set { self[PanelRoom.self] = newValue }
    }
}

/// Where a page's triggers are, measured rather than computed.
///
/// **That was the bug, and it appeared the same way in five places.** Every panel hung as
/// `.overlay(alignment:)` on the whole page with a hand-computed offset: `Theme.edgePage`
/// to the side, `Theme.erstesEnde + 16` or `unterDerKnopfreihe` downward. Both numbers
/// assume the **picture edge**, but an overlay is based on the **safe area**, 80 pt to the
/// side and 60 at the top on tvOS. Each panel was off by exactly that margin: on the movie
/// page the library choice sat 80 pt too far right and 60 too low, and sort 80 pt too far
/// left. Verified by measurement in the simulator (button 76...266, panel 160...779).
///
/// That a computed number eventually stops being right was already visible in
/// `macOS/LibraryView`: the `GridPlaceholder` sat as an overlay with a fixed offset
/// and covered the chip row as soon as the header zone grew by a line. The lesson is the
/// same: **measure the position.**
///
/// `Anchor<CGRect>` carries the trigger's rectangle up to the view the overlay hangs from,
/// and `GeometryProxy` resolves it there in that view's own coordinate system. It then does
/// not matter which safe area is switched off where.
struct PanelAnchor: PreferenceKey {
    static let defaultValue: [String: Anchor<CGRect>] = [:]

    static func reduce(value: inout [String: Anchor<CGRect>],
                       nextValue: () -> [String: Anchor<CGRect>]) {
        value.merge(nextValue()) { _, new in new }
    }
}

extension View {
    /// This button opens a panel and remembers where it is.
    func panelTrigger(_ name: String) -> some View {
        anchorPreference(key: PanelAnchor.self, value: .bounds) { [name: $0] }
    }

    /// Places `content` under the trigger `name`, on the **page**, not on the button.
    ///
    /// On the button, the panel once ended up behind the tiles: an overlay inherits the
    /// drawing order of what it lies on, and the strip under a `Section` header draws after
    /// it. On the page it lies above the whole scroll area; only its **position** now comes
    /// from the button.
    func panel<ContentBody: View>(under name: String?,
                             @ViewBuilder content: @escaping () -> ContentBody) -> some View {
        overlayPreferenceValue(PanelAnchor.self) { anchor in
            GeometryReader { area in
                if let name, let section = anchor[name] {
                    let firer = area[section]
                    let top = firer.maxY + ActionPanel.padding
                    Color.black.opacity(ActionPanel.veil)
                        .ignoresSafeArea()
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                        .transition(.opacity)
                    content()
                        .environment(\.panelRoom, max(0, area.size.height - top))
                        .offset(x: ActionPanel.left(firer: firer,
                                                        in: area.size),
                                y: top)
                }
            }
        }
    }
}

/// The More button. The page itself puts the panel on its header; see `Handlungstafel`.
struct MoreAction: View {
    @Binding var opened: Bool

    var body: some View {
        Button { opened.toggle() } label: {
            Image(icon: "ellipsis").font(Theme.button)
        }
        .buttonStyle(.tv(onlySymbol: true))
        // Without a label the button would be unnamed for VoiceOver.
        .accessibilityLabel(Text("Mehr"))
    }
}


/// The glyph of a top tab: in the accent on the open tab (the iPad sidebar), dark with the label when focused.
struct TVTabGlyph: View {
    let image: Image
    let open: Bool
    @Environment(\.isFocused) private var focused
    var body: some View {
        // **Set as type, like the iPad sidebar** (`.font` at the glyph size, not stretched into the box).
        let glyph = image.renderingMode(.template)
            .font(.app(size: SwiftlyTVLook.tabGlyph, weight: .regular))
            .frame(width: SwiftlyTVLook.tabGlyph, height: SwiftlyTVLook.tabGlyph)
            .accessibilityHidden(true)
        // Only the open tab at rest sets its own colour; otherwise the glyph takes the tab's label colour (dark on the
        // white focus surface). `.foreground` resolved to plain white there: white icons on white.
        if open && !focused { glyph.foregroundStyle(Theme.accent) } else { glyph }
    }
}

/// **The play button and its actions in one row** (Merken, Gesehen and Mehr right of the play button, so Down from Play goes
/// straight to the episodes). The play button hugs its label; the actions follow.
struct TVActionBlock<Play: View, Row: View>: View {
    // Room for the focused play button to grow (6 %) without touching its neighbour.
    static var gap: CGFloat { SwiftlyTokens.TV.Spacing.lg }
    @ViewBuilder let play: () -> Play
    @ViewBuilder let row: () -> Row
    var body: some View {
        HStack(spacing: Self.gap) {
            // Hugs its label like the shared play button.
            play()
            row()
        }
        .focusSection()
    }
}

/// **The header block, once, for home page and detail page.**
///
/// It lives here and not twice. Each page used to have its own layout, and the two had
/// already drifted apart: the detail page also showed genres, the home page the remaining
/// time. That is how `loadMore()` and `Titelangaben` drifted apart.
///
/// **Genres are out.** Not by taste: the home page cannot show them at all. Its titles come
/// from the server's short lists, which have no genres; only the detail page fetches the
/// full title. "The same on both" therefore necessarily means "without".
///
/// **The height is fixed, the content is not.** `Theme.infoHeight` applies whether or not
/// a description exists and whether the title is short or long. Only then does the button
/// row below sit in the same place on every detail page, and the text stays put when a page
/// opens instead of jumping.
struct HeaderInfo<End: View>: View {
    let item: Item
    /// For episodes the episode title appears under the series title. It costs a line that
    /// the description then lacks; the total height stays.
    var secondLine: String?
    /// **For an episode: the series whose details the line carries.**
    ///
    /// The large title above the line is the series name for an episode, and pressing the
    /// episode leads to the series page. So year, runtime, stars and rating belong to the
    /// series; otherwise the home page showed 5.6 (the episode) and one page further 8.5
    /// (the series). If it is missing, the line stays empty until it arrives instead of
    /// briefly showing the episode's values.
    var series: Item?
    /// Resolves image tags using the signed-in server's image rules.
    var logoModel: AppModel?
    /// Home's batched metadata can know the series logo before the series cache does.
    var prefetchedSeriesLogo: URL?
    /// Detail pages only: opens the whole description. Set, the description becomes a focus target
    /// **only while it is cut off**; a short one stays unfocusable. Home leaves it `nil`.
    var onMore: (() -> Void)? = nil
    /// Reports whether the description is cut off, so the page can treat the header as focusable.
    var cut: Binding<Bool>? = nil
    /// Which part to draw: all of it (home page), or on a detail page the head (title and facts) above the action
    /// block and the description below it, in the iPad's order.
    enum Part { case all, head, description }
    var part: Part = .all
    /// Detail pages: the core's facts line ("2020 · 2 Staffeln · Drama, Krimi"), the same words the iPad shows.
    var facts: String? = nil
    /// What comes last: "Direct Play" on the detail page, nothing otherwise.
    @ViewBuilder var closing: () -> End

    @State private var fullHeight: CGFloat = 0
    @State private var cutHeight: CGFloat = 0
    private var truncated: Bool { fullHeight > cutHeight + 1 }

    /// The episode's own text, else the series' (an episode without one left the hero half empty).
    private var descriptionWords: String {
        let own = item.description ?? ""
        return own.isEmpty ? (series?.description ?? "") : own
    }

    /// **The iPad's description**: primary colour, three lines, not a focus stop (a cut text stole Down
    /// from Play). The whole text opens from "Mehr".
    private var descriptionText: some View {
        let text = descriptionWords
        return Text(text)
            .font(Theme.body)
            .lineSpacing(Theme.descriptionPadding)
            .foregroundStyle(Theme.font)
            .lineLimit(Theme.descriptionRows)
            // Start keeps a fixed slot (the rails below never move with focus); a detail page lets "Regie" follow the text.
            .frame(height: part == .all ? Theme.descriptionHeight(Theme.descriptionRows) : nil, alignment: .topLeading)
            .accessibilityHidden(text.isEmpty)
            .modifier(ArrivalFade(present: !text.isEmpty))
            // Keyed by the title, so a new title starts in its own state and only a late arrival fades.
            .id(item.id)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { cutHeight = $0 }
            // The same text without a limit, only to know whether three lines were enough.
            .background(alignment: .topLeading) {
                Text(text)
                    .font(Theme.body)
                    .lineSpacing(Theme.descriptionPadding)
                    .fixedSize(horizontal: false, vertical: true)
                    .hidden()
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { fullHeight = $0 }
            }
            .onChange(of: truncated, initial: true) { cut?.wrappedValue = truncated }
    }

    /// The facts line: the core's words on a detail page; an episode says where it stands ("S1 · F2 · Folge 2").
    private var factsWords: String? {
        if let facts, !facts.isEmpty { return facts }
        if item.type == "Episode" {
            // The catalog's code, so it reads "S2 · E2" in English like the tile below (F-392).
            return [item.episodeCode, item.name].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        }
        return nil
    }

    private var detailsFrom: Item? {
        item.type == "Episode" ? series : item
    }

    private var titleLogo: URL? {
        if item.type == "Episode",
           let seriesLogo = series.flatMap({ logoModel?.logoURL(for: $0) }) ?? prefetchedSeriesLogo {
            return seriesLogo
        }
        return logoModel?.logoURL(for: item)
    }

    var body: some View {
        switch part {
        case .all: whole
        case .head: head.frame(width: Theme.detailWidth, alignment: .topLeading)
        case .description:
            descriptionText.frame(width: Theme.detailWidth, alignment: .topLeading)
        }
    }

    private var head: some View {
        VStack(alignment: .leading, spacing: 0) {
            TitleMark(title: item.type == "Episode" ? (item.seriesName ?? item.name) : item.name,
                       logo: titleLogo,
                       row: 56, slot: .wrapping(height: Theme.titleSlot))
            // Facts and badges on one line, exactly as on Start, so nothing moves when a title opens.
            DetailsRail(title: detailsFrom, facts: factsWords, keepsSlot: false, closing: closing, inline: true)
                .padding(.top, Theme.detailsPadding)
        }
    }

    private var whole: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Page title from the ladder; 60 does not exist there. A long title shrinks
            // instead of shifting the page; a logo stays in its 68 pt slot. For an episode
            // the series logo is shown.
            TitleMark(title: item.type == "Episode" ? (item.seriesName ?? item.name) : item.name,
                       logo: titleLogo,
                       row: 56, slot: .compartment(height: Theme.titleSlot))

            // Fixed slots for every kind of title: facts and badges on one line in the same place.
            DetailsRail(title: detailsFrom, facts: factsWords, closing: closing, inline: true)
                .padding(.top, Theme.detailsPadding)

            descriptionText
                .padding(.top, Theme.descriptionGap)
        }
        // **Fixed height**: the rails below never move when focus changes the title.
        .frame(width: Theme.detailWidth,
               height: Theme.infoHeight,
               alignment: .topLeading)
    }

}

/// **Facts that arrive after the title fade in** instead of popping.
/// Only an arrival for the same title fades: a new title starts with its own state (the header is keyed by the title),
/// so walking along a row stays instant. The `.animation` sits below the header's no-animation transaction and wins.
struct ArrivalFade: ViewModifier {
    let present: Bool
    @State private var shown: Bool
    init(present: Bool) {
        self.present = present
        _shown = State(initialValue: present)
    }
    func body(content: Content) -> some View {
        content
            // The neutral badges are glass.
            .swiftlyFadeAsOne(shown ? 1 : 0)
            .animation(Theme.motion(SwiftlyMotion.land), value: shown)
            .onChange(of: present) { _, now in shown = now }
    }
}

/// The whole description in a dimmed full-screen page. It scrolls by focus (every paragraph is a target);
/// Menu closes it.
struct DescriptionFullView: View {
    let title: String
    let text: String
    @State private var shown = false
    @FocusState private var focusedParagraph: Int?

    /// Longest part of a paragraph (characters); a longer paragraph is split at sentence ends,
    /// so every part fits the screen and can take focus.
    private static let chunkLimit = 600

    private var paragraphs: [String] {
        text.split(separator: "\n", omittingEmptySubsequences: true).flatMap { Self.chunks(String($0)) }
    }

    private static func chunks(_ paragraph: String) -> [String] {
        guard paragraph.count > chunkLimit else { return [paragraph] }
        var sentences: [String] = []
        paragraph.enumerateSubstrings(in: paragraph.startIndex..., options: .bySentences) { sub, _, _, _ in
            if let sub { sentences.append(sub) }
        }
        var result: [String] = []
        var current = ""
        for sentence in sentences {
            if !current.isEmpty, current.count + sentence.count > chunkLimit {
                result.append(current.trimmingCharacters(in: .whitespaces))
                current = ""
            }
            current += sentence
        }
        if !current.isEmpty { result.append(current.trimmingCharacters(in: .whitespaces)) }
        return result
    }

    var body: some View {
        ZStack {
            // Our full-screen glass (its light blur) under the darkening, so the page behind goes soft and the text reads
            // easier.
            Color.clear.swiftlyGlass(.vollbild, in: Rectangle()).ignoresSafeArea()
            Color.black.opacity(0.72).ignoresSafeArea().swiftlyFollowsFade()
            // Title to text 40: the iPad's page step (20) at the TV factor.
            VStack(alignment: .leading, spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.page)) {
                // The place to read everything: the whole title, never cut.
                Text(verbatim: title)
                    .font(Theme.rail)
                    .foregroundStyle(Theme.font)
                    .lineLimit(nil)
                    .fixedSize(horizontal: false, vertical: true)
                ScrollView {
                    VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                        ForEach(Array(paragraphs.enumerated()), id: \.offset) { index, paragraph in
                            Text(verbatim: paragraph)
                                .font(Theme.body)
                                .lineSpacing(Theme.descriptionPadding)
                                .foregroundStyle(focusedParagraph == index ? Theme.font : Theme.fontQuiet)
                                .animation(Theme.focusAnimation, value: focusedParagraph)
                                .multilineTextAlignment(.leading)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .focusable()
                                .focused($focusedParagraph, equals: index)
                        }
                    }
                }
                .scrollIndicators(.hidden)
            }
            .frame(maxWidth: Theme.detailWidth, maxHeight: .infinity, alignment: .topLeading)
            .padding(.top, Theme.contentTop)
            .swiftlyFollowsFade()
        }
        .swiftlyFade(shown)
        .transition(.swiftlyFade)
        .onAppear { withAnimation(Theme.reveal) { shown = true } }
    }
}

/// **The details line: one component, one order, everywhere.**
///
/// Year, runtime, stars, rating, proof (Direct Play). What is missing is dropped without a
/// gap. Home, movie and series pages set it via `HeaderInfo`. On the home page, an
/// episode used to show an extra "S1 E3" in front, the same information as in the episode
/// title below, and the values came from the episode instead of the title above.
///
/// **Everything is a `ProofMark`, aligned at the center.** With `.firstTextBaseline`,
/// marks with a symbol reported the SF Symbol's baseline; measured, the shells were offset
/// by up to 3 pt.
struct DetailsRail<End: View>: View {
    let title: Item?
    /// The words of the facts line; without them the title's own line (year · runtime · genres, the iPad's words).
    var facts: String? = nil
    /// Start keeps the badge line's place for every title; a detail page drops it when the title has no badges (the iPad).
    var keepsSlot = true
    @ViewBuilder var closing: () -> End

    static func hasBadges(_ title: Item?) -> Bool { title?.communityRating != nil || title?.ageRating != nil }

    /// **One line on Start, film and series**: the facts as quiet words, under them the iPad's
    /// `ProofRow` badges (stars, age). Both lines always hold their height, so nothing jumps between titles.
    /// Start: facts and badges on one line, so a title without badges (an episode) leaves no empty line.
    var inline = false

    private var factsWords: String { facts.flatMap { $0.isEmpty ? nil : $0 } ?? title?.secondaryLine ?? " " }

    private var factsText: some View {
        Text(verbatim: factsWords)
            .font(Theme.markFont)
            .foregroundStyle(Theme.fontQuiet)
            .lineLimit(1)
            .modifier(ArrivalFade(present: !factsWords.trimmingCharacters(in: .whitespaces).isEmpty))
    }

    private var badges: some View {
        HStack(spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.sm)) {
            ProofRow(directPlayFlag: true, hint: nil, rating: title?.communityRating, sharing: title?.ageRating)
                .fixedSize()
                .modifier(ArrivalFade(present: Self.hasBadges(title)))
            closing()
        }
        // **The facts give way, the badges never do** (Android TV `HeaderInfo`): the line used to be shared in halves, which cut
        // "Nicht auf deinem Server" while the other half stood empty.
        .fixedSize(horizontal: true, vertical: false)
    }

    var body: some View {
        Group {
            if inline {
                HStack(spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.sm)) {
                    factsText
                    badges
                }
                .frame(height: SwiftlyChipTheme.tvBadgeHeight, alignment: .leading)
            } else {
                VStack(alignment: .leading, spacing: Theme.badgesPadding) {
                    factsText.frame(height: Theme.markHeight, alignment: .leading)
                    if keepsSlot || Self.hasBadges(title) {
                        badges.frame(height: SwiftlyChipTheme.tvBadgeHeight, alignment: .leading)
                    }
                }
            }
        }
        .id(title?.id)
        .transaction { $0.animation = nil }
    }
}

// MARK: - Backdrop

/// The image on the right, 1180 x 700, with the two gradients in front.
///
/// **Once here, not three times.** Home, movie and series pages show the same backdrop; as
/// copies there would be three places where an opacity can change unnoticed. That is how
/// `loadMore()` and `Titelangaben` drifted apart.
///
/// **The gradients lie on top, they do not mask.** A mask lowers the opacity of the whole
/// layer, the focus ring included, which looks like a bug, not like a gradient. That no
/// longer applies to the backdrop, which does mask now: it is not a control and has no
/// ring; the sentence above comes from the tiles. The reason for the change is at `mask`
/// below.
///
/// Not clipped: the image may overhang downward, its own gradient ends it. Clipped, it
/// produced a hard edge that appeared as a light stripe across the screen. **The backdrops
/// already shown, decoded.**
///
/// `AsyncImage` starts from scratch in every new view: it asks the cache, decodes, and only
/// then shows. On the detail page that is a new `AsyncImage` for the same image that was
/// just on the home page, and in between it shows nothing.
///
/// The network cache does not help: it saves the fetch, not the decoding, and both happen
/// asynchronously. What has been on screen once must therefore be kept **here**, ready to
/// draw.
///
/// Capped because a TV-size backdrop takes several megabytes: the last eight cover the path
/// home page, detail page, back, and nobody needs more at once.
///
/// **Most recently used, not most recently fetched.** The oldest *stored* item used to be
/// evicted even if it had just been shown, so the home page backdrop you return to was lost
/// after eight detail pages. Now reading and storing both move an item to the back.
@MainActor
final class BackdropImage {
    static let shared = BackdropImage()
    private var known: [URL: Image] = [:]
    private var railsEpisode: [URL] = []
    private static let atMost = 8

    func image(_ url: URL) -> Image? {
        guard let image = known[url] else { return nil }
        postBack(url)
        return image
    }

    func remember(_ image: Image, for url: URL) {
        known[url] = image
        postBack(url)
        while railsEpisode.count > Self.atMost {
            known[railsEpisode.removeFirst()] = nil
        }
    }

    private func postBack(_ url: URL) {
        if let spot = railsEpisode.lastIndex(of: url) { railsEpisode.remove(at: spot) }
        railsEpisode.append(url)
    }
}

struct Backdrop: View {
    let url: URL?
    /// A detail page's head: the tile pictures and the BlurHash stand in frame 1 (the first tile picture the picture
    /// memory holds, else the blurred hash), in the backdrop's final size; the sharp picture replaces it in place.
    var blur: String? = nil
    var stand: [URL] = []
    @State private var image: Image?
    @State private var standIn: Image?
    /// What is known appears immediately, not in the next pass. The same consideration as
    /// for `ImageReason`: a value supplied later comes too late, the empty pass has already
    /// happened.
    @MainActor init(url: URL?, blur: String? = nil, stand: [URL] = []) {
        self.url = url
        self.blur = blur
        self.stand = stand
        let known = url.flatMap { BackdropImage.shared.image($0) }
        _image = State(initialValue: known)
        if known == nil {
            _standIn = State(initialValue: stand.lazy.compactMap { ImageCache.shared.image($0) }.first)
        }
    }

    var body: some View {
        ZStack {
            if let image {
                image.resizable().aspectRatio(contentMode: .fill)
            } else if let standIn {
                standIn.resizable().aspectRatio(contentMode: .fill)
            } else if let blur {
                BlurFill(hash: blur)
            }
        }
        // **Via `ImageCache`, not `AsyncImage`**, like `Picture` (see `Sources/Shared/Picture.swift`):
        // `AsyncImage` decodes on the main thread, stores nothing on disk and cancels when
        // it disappears, and on the home page the backdrop changes with every focus stop.
        // `ImageCache` can also send custom headers (front-end proxy, #4). The result is
        // additionally kept by `BackdropImage` so the home page backdrop is still there
        // after several detail pages.
        .pictureTask(url) {
            guard let url else { return }
            if let present = BackdropImage.shared.image(url) { image = present; return }
            guard let loaded = await ImageCache.shared.load(url, preRank: true) else { return }
            guard !Task.isCancelled else { return }
            BackdropImage.shared.remember(loaded, for: url)
            // A stand-in is replaced by a short ease-out dissolve; an empty backdrop fades in slowly.
            let hasStandIn = standIn != nil || blur != nil
            withAnimation(Theme.motion(hasStandIn ? SwiftlyMotion.toggle : SwiftlyMotion.backdrop)) {
                image = loaded
            }
        }
        // A new URL while the view stays: do not keep showing the old image, take what is
        // known for the new one.
        .onChange(of: url) { _, new in
            image = new.flatMap { BackdropImage.shared.image($0) }
        }
        .frame(width: 1180, height: 700)
        .clipped()
        .swiftlyBackdropFade(.side)
        .padding(.trailing, -Theme.edgePage)
        .allowsHitTesting(false)
    }
}

// MARK: - Season picker

/// Focus on the season pill: the calm surface, as for rows and chips. White stays reserved
/// for action buttons.

// MARK: - Handover: which device?

/// When something plays on several devices, it asks instead of guessing.
///
/// **`TV` prefix because the shared version exists too.** This one is built for ten feet
/// and the focus ring, the one in `Components.swift` for the finger. Same purpose, different
/// distance, which is the case where separate views are allowed.
///
/// **Why a sheet of its own and not a list in the badge.** The badge sits in the top bar
/// and has room for one line there. And the choice has consequences: what is chosen here
/// **pauses on the other device**. That belongs in front of the eyes, not in a dropdown.
struct TVTakeoverSelection: View {
    let sessions: [RemoteSession]
    var select: (RemoteSession) -> Void
    var cancel: () -> Void
    /// **Focus is placed explicitly, not searched.** Otherwise the disabled badge behind
    /// kept it and nothing here was operable (see `TVSharedPanel.pick`).
    @FocusState private var focus: String?

    /// **No background of its own.** `MainView` puts the dimming layer below, as its own
    /// layer: it only fades, while the picker grows out of the badge
    /// (``Herkunftsauftritt``, as on iPhone).
    var body: some View {
        ZStack {
            VStack(spacing: SwiftlyTokens.TV.Spacing.lg) {
                VStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                    Text("Wo weiterschauen?")
                        .font(Theme.subpageTitle)
                        .tracking(Theme.lockSubpage)
                    Text("Auf dem anderen Gerät hört die Wiedergabe auf. Hier läuft sie an derselben Stelle weiter.")
                        .font(Theme.small)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                }

                VStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                    ForEach(sessions) { s in
                        Button { select(s) } label: {
                            HStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
                                Image(icon: s.devicesCharacter)
                                    .font(.app(size: 28, weight: .medium))  // lint-components: allow tv type role pending (Design)
                                    .frame(width: 40)
                                VStack(alignment: .leading, spacing: 0) {
                                    // The fallback is our word, the name is not: without
                                    // `String(localized:)`, "Gerät" appeared in German in
                                    // every language, the same trap as on iPhone, same form
                                    // as in `Bausteine`.
                                    Text(s.deviceName ?? String(localized: "Gerät"))
                                        .font(Theme.listTitle)
                                    Text(s.titleLine)
                                        .font(Theme.small)
                                        .foregroundStyle(.secondary)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 0)
                                Text(PlayTime.text(s.state?.spot ?? 0))
                                    .font(Theme.small.monospacedDigit())
                                    .foregroundStyle(.secondary)
                            }
                            .padding(.horizontal, SwiftlyTokens.TV.Spacing.titleGap)
                            .frame(height: 88)
                            .frame(maxWidth: 760)
                        }
                        // Each row is a different device, so it is cool like the badge that
                        // led here. "Abbrechen" below stays gray.
                        .buttonStyle(.tvBadge(otherDevice: true))
                        .focused($focus, equals: s.id)
                    }
                }
                .focusSection()

                Button("Abbrechen", action: cancel)
                    .buttonStyle(.tvBadge())
            }
            .padding(SwiftlyTokens.TV.Spacing.xl)
        }
        // Menu closes, as everywhere on the TV.
        .onExitCommand(perform: cancel)
        .defaultFocus($focus, sessions.first?.id)
        .task { focus = sessions.first?.id }
    }
}


/// How many titles this library holds.
///
/// **A statement, not an action**: quiet text, no box.
struct CountMark: View {
    let count: Int

    var body: some View {
        Text(verbatim: count.formatted())
            .font(Theme.small)
            .monospacedDigit()
            .foregroundStyle(Theme.fontVeryQuiet)
            .accessibilityLabel(Text("\(count) Titel"))
    }
}


#if DEBUG
/// Launch flags for screenshots; see `MainView.debugJump`.
enum DebugLaunch {
    static let arguments = ProcessInfo.processInfo.arguments
    static func has(_ flag: String) -> Bool { arguments.contains(flag) }
    /// `flag value` pair, e.g. `-fokus reiter`.
    static func has(_ flag: String, _ value: String) -> Bool {
        guard let i = arguments.firstIndex(of: flag), i + 1 < arguments.count else { return false }
        return arguments[i + 1] == value
    }
}
#endif

extension View {
    /// For a list that sits under a header and has `scrollClipDisabled` (the focus ring needs room outside the
    /// rows): the list starts `height` below the header and fades out in that strip, so a scrolled row never runs
    /// over the header. Sides and bottom stay open for the ring (`bottom`: how far; a list inside a box must not run past the box).
    func fadesUnderHeader(_ height: CGFloat = 36, bottom: CGFloat = Theme.edgePage, top: CGFloat = 0) -> some View {
        padding(.top, height)
            .mask {
                VStack(spacing: 0) {
                    Rectangle().fill(.black).frame(height: top)
                    LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom)
                        .frame(height: height)
                    Rectangle().fill(.black)
                }
                .padding(.horizontal, -Theme.edgePage)
                .padding(.top, -top)
                .padding(.bottom, -bottom)
            }
    }
}

// MARK: - Page entry (a title page opening)

/// **How a title page enters.** Pushing a page is instant (see `MainView.stack`); what fades in is decided here, per page.
///
/// - Opened from the root of Home: the hero above already shows backdrop, title, details and description of the focused
///   title, and the page draws them at the same place (same layers, measured equal). They stay put; only what is new
///   below the header fades in.
/// - Opened from anywhere else (Movies, Series, Search, a rail on a page): the whole page fades in.
/// - Going back never fades in: the page underneath was there all along. Back to Home's root, the closed page fades away over it.
@MainActor enum PageEntry {
    /// Set by the stack's path binding the moment a page is pushed on Home's root; read once by the page being created.
    static var fromHomeRoot = false
    /// How long a page waits for its rows before it fades in without them.
    static let waitLimit: Double = 0.6
    /// When a page last closed (any section); Back right after it stays in the section (`MainView.backStart`).
    static var closedAt = Date.distantPast
}

extension View {
    /// The header and the page tint fade in with the rest when the page does not continue a hero on Home.
    func entersWhole(_ whole: Bool, revealed: Bool) -> some View {
        swiftlyFadeAsOne(whole && !revealed ? 0 : 1)
    }

    /// What is new on the page: always fades in, softly, in one piece (one entrance for the container, no stagger).
    /// `rises`: the page continues Home's hero, so the rows come up from below it while Home's fade away (`PageHandover`);
    /// with Reduce Motion they only fade.
    func entersAfterHeader(revealed: Bool, rises: Bool) -> some View {
        swiftlyFadeAsOne(revealed ? 1 : 0)
            .offset(y: rises && !revealed && !Theme.motionReduced ? SwiftlyTokens.TV.Spacing.xl : 0)
    }

    /// **One entrance when the page's content is there**, at most `PageEntry.waitLimit` after it appeared: the header,
    /// the tint and the rows below fade in together, not the header first and the rows after it.
    func revealsWhenReady(_ revealed: Binding<Bool>, ready: Bool) -> some View {
        modifier(RevealsWhenReady(revealed: revealed, ready: ready))
    }

    /// Starts the fade when the page has appeared, in a transaction of its own: the push itself runs with animations off.
    func revealsOnAppear(_ revealed: Binding<Bool>) -> some View {
        onAppear {
            DispatchQueue.main.async {
                withAnimation(Theme.reveal) { revealed.wrappedValue = true }
            }
        }
    }
}

extension AppParts {
    /// The season heading that is its own button: the season's name in the iPad button label's type, a chevron after it; the
    /// list opens as the panel of the page. Focus is the shared quiet button's (white surface).
    static func seasonTitle(name: String, opened: Binding<Bool>) -> some View {
        Button { opened.wrappedValue.toggle() } label: {
            HStack(spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyPartsTheme.tabChevronGap)) {
                Text(verbatim: name).font(Theme.seasonTitle).lineLimit(1)
                // The iPad tab's chevron (label.index, semibold) at the TV factor.
                Image(icon: "chevron.down").font(.app(size: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.TypeScale.labelIndex.size), weight: .semibold))
            }
        }
        // White at rest like the iPad's open tab, the focus plate rounded like Play beside it (#12).
        .buttonStyle(SwiftlyButtonStyle(.quiet, stretches: false, tinted: true,
                                        look: SwiftlyButtonLook(accent: SwiftlyTokens.Colors.textPrimary.color),
                                        radius: SwiftlyTVLook.button))
        // The word starts on the rail headings' line; the quiet button's padding hangs out to the left.
        .padding(.leading, -SwiftlyButtonStyle.horizontalPadding(.quiet))
        .accessibilityLabel(Text("Staffel wählen, \(name)"))
    }
}

extension TitleAction {
    /// "Beschreibung" at the top of the "Mehr" menu while the description is cut off (the iPad's "Mehr" under the text).
    @MainActor static func descriptionFirst(cut: Bool, open: @escaping () -> Void) -> [TitleAction] {
        cut ? [TitleAction(symbol: "text.alignleft", text: "Beschreibung", perform: open)] : []
    }
}

private struct RevealsWhenReady: ViewModifier {
    @Binding var revealed: Bool
    let ready: Bool
    func body(content: Content) -> some View {
        content
            .onAppear {
                if ready { show() } else {
                    DispatchQueue.main.asyncAfter(deadline: .now() + PageEntry.waitLimit) { show() }
                }
            }
            .onChange(of: ready) { _, now in if now { show() } }
    }
    private func show() {
        guard !revealed else { return }
        DispatchQueue.main.async { withAnimation(Theme.reveal) { revealed = true } }
    }
}
