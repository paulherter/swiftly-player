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
    /// the white surface and the magnification, not by depth. Round 3 on the device: even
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
    /// ones, the picker passes its stronger one. `Werkzeuge/check.sh` fails on a focus-conditioned outline in `Sources/tvOS`.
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
    init(image: URL?, title: String, subline: String? = nil, landscape: Bool = false, progress: Double? = nil,
         withUnderRow: Bool = true, mark: TileMark? = nil, watched: Bool = false, substitute: CollectionMosaic? = nil,
         symbolText: String? = nil, blur: String? = nil, slot: ArrivalSlot? = nil) {
        let under = withUnderRow ? subline : nil
        self.init(mode: landscape ? .landscape : .poster, url: image, symbolText: symbolText, blur: blur, slot: slot,
                  mosaic: substitute.map { ($0.model, $0.collection, $0.art) }, title: title, subtitle: under,
                  progress: progress, mark: mark, watched: watched,
                  accessibilityLabel: [title, under].compactMap { $0 }.joined(separator: ", "))
    }
}

// MARK: - Top bar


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
    /// Increments when Menu is pressed in the content of a root page: focus then goes up to the open tab
    /// (Apple: Menu in content = to the tab bar, Menu in the tab bar = out to the Apple TV home).
    var tabFocus = 0
    /// Whether focus is on a bar control right now; Menu there must fall through to the system.
    @Binding var inBar: Bool

    /// Which tab currently has focus, `nil` once it is in the content.
    @FocusState private var atTab: Region?
    @FocusState private var atBadge: Bool
    @FocusState private var atProfile: Bool
    /// The watchlist's bookmark button (it is no tab).
    @FocusState private var atMark: Bool
    @State private var profileCatchUp: Task<Void, Never>?
    /// Disabled as soon as another page lies on top (`barPresent`), so re-claiming focus no
    /// longer pulls it back.
    @Environment(\.isEnabled) private var released

    var body: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.xl) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                // **The watchlist is a tab again.** It was briefly a round button next to
                // the profile picture, but two circles side by side looked muddy, so it
                // came back. As a word in the bar it sits among the other sections, where
                // people look for it.
                // Switched off in Appearance, the watchlist has no tab.
                // The watchlist is no tab: it is the filled symbol at the right, as on the iPhone (element-28).
                ForEach(Region.tvBar(liveShown: liveShown)) { b in
                    Button { section = b } label: {
                        HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                            b.glyph(selected: section == b)
                                .resizable().renderingMode(.template).scaledToFit()
                                .frame(width: Theme.tabGlyph, height: Theme.tabGlyph)
                                .accessibilityHidden(true)
                            Text(b.name)
                        }
                    }
                        .buttonStyle(.tvTopTab(selected: section == b))
                        .focused($atTab, equals: b)
                }
            }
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
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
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
                        .transition(.opacity.combined(with: .scale(scale: 0.9)))
                }

                // **The watchlist, as on the iPhone: only the filled symbol, no surface at rest**. No heart in the bar: the TV shows no support entry here (E:5, E:153).
                if model.watchlistShown {
                    Button { section = .watchlist } label: {
                        Image(icon: "bookmark.fill", size: Theme.tabGlyph)
                            .foregroundStyle(section == .watchlist ? Theme.accent : Theme.font)
                            .frame(width: 60, height: 60)
                            .contentShape(Circle())
                    }
                    .buttonStyle(SymbolStyle())
                    .focused($atMark)
                    .accessibilityLabel(Text("Merkliste"))
                    .accessibilityAddTraits(section == .watchlist ? [.isButton, .isSelected] : .isButton)
                    .focusSection()
                }

                Button(action: onProfile) {
                    let image = model.userImageURL()
                    ProfileCharacter(name: model.session?.userName ?? "?",
                                  image: image,
                                  size: 60,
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
        .onChange(of: tabFocus) { _, _ in
            // Menu in the watchlist goes to its bookmark button, which is no tab.
            if section == .watchlist { atMark = true } else { atTab = section }
        }
        .onChange(of: atTab != nil || atBadge || atProfile || atMark) { _, now in inBar = now }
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
                .background { Circle().fill(.white).opacity(focus ? 1 : 0) }
                .scaleEffect(configuration.isPressed ? 0.97 : (focus ? Theme.focusMagnifierSmall : 1))
                .animation(Theme.focusAnimation, value: focus)
        }
    }
}

// MARK: - Action panel


// MARK: - Panels hang from their trigger

/// How much height is left for a panel under its trigger, down to the page's bottom edge.
/// `nil` outside `panel(under:)`: then the panel takes what its parent offers.
private struct PanelRoom: EnvironmentKey {
    static let defaultValue: CGFloat? = nil
}

extension EnvironmentValues {
    var panelRoom: CGFloat? {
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
                    let top = firer.maxY + TVActionPanel.padding
                    content()
                        .environment(\.panelRoom, max(0, area.size.height - top))
                        .offset(x: TVActionPanel.left(firer: firer,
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
    /// Only set on detail pages: only then can "title as logo" apply.
    var logoModel: AppModel?
    /// Detail pages only: opens the whole description. Set, the description becomes a focus target
    /// **only while it is cut off**; a short one stays unfocusable. Home leaves it `nil`.
    var onMore: (() -> Void)? = nil
    /// Reports whether the description is cut off, so the page can treat the header as focusable.
    var cut: Binding<Bool>? = nil
    /// What comes last: "Direct Play" on the detail page, nothing otherwise.
    @ViewBuilder var closing: () -> End

    @State private var fullHeight: CGFloat = 0
    @State private var cutHeight: CGFloat = 0
    private var truncated: Bool { fullHeight > cutHeight + 1 }

    private var descriptionText: some View {
        let text = item.description ?? ""
        return Button { onMore?() } label: {
            Text(text)
                .font(Theme.body)
                .lineSpacing(Theme.descriptionPadding)
                .foregroundStyle(Theme.fontQuiet)
                // Two lines (design body 30/400, line-height 1.45), so the block keeps its fixed height.
                .lineLimit(2)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { cutHeight = $0 }
                // The same text without a limit, only to know whether the two lines were enough.
                .background(alignment: .topLeading) {
                    Text(text)
                        .font(Theme.body)
                        .lineSpacing(Theme.descriptionPadding)
                        .fixedSize(horizontal: false, vertical: true)
                        .hidden()
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { fullHeight = $0 }
                }
        }
        .buttonStyle(DescriptionMoreStyle())
        .disabled(onMore == nil || !truncated)
        .accessibilityHidden(text.isEmpty)
        .accessibilityHint(Text("Mehr"))
        .onChange(of: truncated, initial: true) { cut?.wrappedValue = truncated && onMore != nil }
    }

    /// Whose details are in the line; see `series`.
    private var detailsFrom: Item? {
        item.type == "Episode" ? series : item
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Page title from the ladder; 60 does not exist there. A long title shrinks
            // instead of shifting the page; a logo stays in its 68 pt slot. For an episode
            // the series logo is shown.
            TitleMark(title: item.type == "Episode" ? (item.seriesName ?? item.name) : item.name,
                       logo: logoModel.flatMap { $0.logoURL(for: detailsFrom ?? item) },
                       row: 56, slot: .compartment(height: Theme.titleSlot))

            if let secondLine {
                Text(secondLine)
                    // Sheet heading from the ladder, with the tone as a token: 78 percent
                    // opacity changes its effect once something lies below, and here a hero
                    // image does.
                    // Design: 30/600 #CCC, mt 8, 36 high.
                    .font(.app(size: SwiftlyTokens.TV.Metrics.body, weight: .semibold))
                    .foregroundStyle(Theme.fontQuiet)
                    .lineLimit(1)
                    .frame(height: 36, alignment: .leading)
                    .padding(.top, SwiftlyTokens.TV.Spacing.xs)
            }

            // Year, runtime, stars, rating, proof: one component; see `DetailsRail`.
            DetailsRail(title: detailsFrom, closing: closing)
            .frame(height: Theme.markHeight)
            .padding(.top, Theme.detailsPadding)

            // **The cleaned text, not the raw one.** Jellyfin returns descriptions as the
            // provider had them, with `<br>`, `<p>` and `&amp;`. At three meters that
            // appeared literally on screen.
            descriptionText
                .padding(.top, secondLine == nil ? 22 : 20)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        // **Fixed, but taller by the second line when there is one.**
        //
        // 258 holds title, details and three lines of description. The episode title adds
        // 54 (44 high, 10 spacing), so 312, and that fits: the home page starts at 196, so
        // the block ends at 508 and stays below the header zone of 510.
        //
        // The detail pages never see the second line: an episode gets no page of its own,
        // every path to it leads to the series page. There it stays at 258, and the button
        // row remains in the same place on every page.
        .frame(width: Theme.detailWidth,
               height: Theme.infoHeight(secondLine: secondLine != nil),
               alignment: .topLeading)
    }

}

/// Focus look of the cut description: flat at rest, the calm fill of every row when focused. The fill hangs
/// outside the layout, so the text does not move.
private struct DescriptionMoreStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focus

        var body: some View {
            configuration.label
                .frame(maxWidth: .infinity, alignment: .topLeading)
                .padding(SwiftlyTokens.TV.Spacing.xs)
                .background(focus ? Theme.focusArea : Color.clear,
                            in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
                .padding(-SwiftlyTokens.TV.Spacing.xs)
                .animation(Theme.focusAnimation, value: focus)
        }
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
            Color.black.opacity(0.9).ignoresSafeArea()
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                Text(verbatim: title)
                    .font(Theme.rail)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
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
        }
        .opacity(shown ? 1 : 0)
        .transition(.opacity)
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
    /// The title whose details are shown. `nil`: none yet.
    let title: Item?
    /// What follows the details: the proof on the detail page, the remaining time on the
    /// home page.
    @ViewBuilder var closing: () -> End

    var body: some View {
        HStack(alignment: .center, spacing: Theme.detailsSpacing) {
            if let title, Self.hasDetails(title) {
                HStack(alignment: .center, spacing: Theme.detailsSpacing) {
                    // Year, runtime, rating and age are plain words, alike on Start and on the detail page (element-28:
                    // "2025  2 Std. 17 Min.  ★ 7,5  FSK 12"; pruefer round 1: Start showed plain text, the detail page
                    // chips, so the line jumped between the two). Only the playback mark (`closing`) keeps its shell.
                    if let year = title.productionYear {
                        Text(verbatim: String(year)).font(Theme.markFont).foregroundStyle(Theme.fontQuiet)
                            .monospacedDigit().lineLimit(1)
                    }
                    if let line = runtimeLine(title.runtimeSeconds) {
                        Text(verbatim: line).font(Theme.markFont).foregroundStyle(Theme.fontQuiet)
                            .monospacedDigit().lineLimit(1)
                    }
                    if let rating = title.communityRating {
                        HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                            Image(icon: "star.fill")
                            Text(verbatim: ratingText(value: rating, language: AppCore.language)).monospacedDigit()
                        }
                        .font(Theme.markFont).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                    }
                    if let age = title.ageRating {
                        Text(verbatim: age).font(Theme.markFont).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                    }
                }
                // **A title change is a cut, not a movement.** When focus moves from title
                // to title on the home page, the change arrived in an animated transaction,
                // and the marks slid, shifted and grew from one width to another, as did
                // the line that was empty before. An identity per title makes new marks
                // instead of deformed old ones, and without animation they appear
                // immediately.
                .id(title.id)
                .transaction { $0.animation = nil }
            }
            // The final item keeps its own motion: the detail page's Direct Play mark still
            // fades in (`DetailHeader`).
            closing()
        }
    }

    /// Whether the title has anything for the line at all; otherwise an empty stack would
    /// sit there and keep its spacing before the last item.
    private static func hasDetails(_ title: Item) -> Bool {
        title.productionYear != nil || (title.runtimeSeconds ?? 0) > 0
            || title.communityRating != nil || title.officialRating != nil
    }
}

/// "Noch 50 Minuten" with a clock, "Gesehen" with a checkmark, or nothing.
struct RemainingTimeMark: View {
    let item: Item

    @ViewBuilder
    var body: some View {
        if let rest = item.remainingTimeText {
            // Design: 24/600 accent, clock 24, gap 8.
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                Image(icon: "clock", size: 24)
                Text(verbatim: rest)
            }
                .font(.app(size: SwiftlyTokens.TV.Metrics.capFont, weight: .semibold))
                .foregroundStyle(Theme.accent)
                .lineLimit(1)
        } else if item.isWatched {
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                Image(icon: "checkmark", size: 24)
                Text("Gesehen")
            }
                .font(.app(size: SwiftlyTokens.TV.Metrics.capFont, weight: .semibold))
                .foregroundStyle(Theme.accent)
                .lineLimit(1)
        }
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
        .task(id: url) {
            guard let url else { return }
            if let present = BackdropImage.shared.image(url) { image = present; return }
            guard let loaded = await ImageCache.shared.load(url, preRank: true) else { return }
            guard !Task.isCancelled else { return }
            BackdropImage.shared.remember(loaded, for: url)
            // A stand-in is replaced by a short ease-out dissolve; an empty backdrop fades in slowly.
            let hasStandIn = standIn != nil || blur != nil
            withAnimation(Theme.motion(hasStandIn ? SwiftlyMotion.toggle : SwiftlyMotion.spring(SwiftlyTokens.Motion.glowFade))) {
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

/// **A quiet shadow under the top bar.**
///
/// Since the home page has the same tinted background as a detail page, its old header
/// gradient is gone, and the bar was then drawn on light backdrops directly over the image.
///
/// **Much less than the old gradient.** That one started at 72 percent and ran out over 588
/// pt; it grayed out half the header zone and was exactly what made the page look
/// different. This one covers the bar and ends 90 pt below, just far enough not to touch
/// the title at 196.
///
/// Sampled like every gradient here, so there is no kink at the top or bottom where banding
/// could arise.
struct HeaderShadow: View {
    var body: some View {
        ZStack(alignment: .top) {
            // The strip under the whole bar: it carries the wordmark and section names.
            LinearGradient(gradient: strip, startPoint: .top, endPoint: .bottom)
                .frame(height: Theme.barBottom + 90)

            // **And a large soft patch behind the profile mark.**
            //
            // It sits at the top right, exactly where the backdrop is brightest. The even
            // strip is not enough there, and the round image lay flat on the motif.
            //
            // Huge is the means here, not exaggeration: a small shadow would be
            // recognizable as a disc behind the mark. At a reach of 520 pt it is no longer
            // seen as a shape, only as calmer surroundings.
            RadialGradient(gradient: spot,
                           center: UnitPoint(x: 0.945, y: 0.02),
                           startRadius: 0, endRadius: 520)
                .frame(height: 620)
        }
        .allowsHitTesting(false)
    }

    /// Covers the bar, ending 90 pt below, just far enough not to touch the title at 196.
    private var strip: Gradient { history(0.46) }

    /// Stronger than the strip, but only in one place.
    private var spot: Gradient { history(0.52) }

    /// Sampled instead of stepped: it runs out horizontally at both ends, so there is no
    /// kink at the top or bottom where banding could arise.
    private func history(_ strength: Double) -> Gradient {
        let levels = 14
        return Gradient(stops: (0 ... levels).map { i in
            let t = Double(i) / Double(levels)
            let soft = t * t * (3 - 2 * t)
            return .init(color: Theme.reason.opacity(strength * (1 - soft)), location: t)
        })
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
/// title, and the page draws them at the same place (same layers, measured equal). They stay put; only what is new
/// below the header fades in.
/// - Opened from anywhere else (Movies, Series, Search, a rail on a page): the whole page fades in.
/// - Going back never fades: the page underneath was there all along.
@MainActor enum PageEntry {
    /// Set by the stack's path binding the moment a page is pushed on Home's root; read once by the page being created.
    static var fromHomeRoot = false
}

extension View {
    /// The header and the page tint fade in with the rest when the page does not continue a hero on Home.
    func entersWhole(_ whole: Bool, revealed: Bool) -> some View {
        opacity(whole && !revealed ? 0 : 1)
    }

    /// What is new on the page: always fades in, softly, in one piece (one entrance for the container, no stagger).
    func entersAfterHeader(revealed: Bool) -> some View {
        opacity(revealed ? 1 : 0)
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
    /// The pill next to "Folgen": the season's name and a chevron; the list opens as the panel of the page.
    static func seasonPill(name: String, opened: Binding<Bool>) -> some View {
        SwiftlyChip(name, trailing: Image(icon: "chevron.down"), device: .tv) { opened.wrappedValue.toggle() }
            .appParts()
            .accessibilityLabel(Text("Staffel wählen, \(name)"))
    }
}
