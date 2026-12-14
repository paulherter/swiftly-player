import SwiftlyDesign
import JellyfinKit
import enum SwiftlyCore.Trouble
import func SwiftlyCore.moodDecay
import func SwiftlyCore.ratingText
import func SwiftlyCore.ruleAgeBadge
import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

// The parts of the style kit that belong to the Player's own screens: they read `AppModel`,
// the takeover offer, the window buttons or the watchlist setting. Moved out of `Style.swift`
// unchanged so that file holds only what Swiftly Music reuses.

#if !os(tvOS) // iPhone/iPad/Mac page header: the TV has its own tab bar
/// The destinations at the top right, the same on **every** root page, in the
/// same order, with the same spacing.
///
/// **They belong together, so they stand together.** Watchlist and profile used
/// to stand side by side on the home page and alone on Movies and Series; the
/// same corner of the screen offered different things on two pages.
///
/// `vorn` is the place for what only one page has: on the home page the offer
/// "continue watching here". It stands left of the rest because it comes and
/// goes; in between it would push the permanent destinations back and forth.
struct HeaderTargets<Front: View>: View {
    let name: String
    let image: URL?
    /// Gives the profile picture its long-press list of people (`nil`: no list).
    var model: AppModel? = nil
    @ViewBuilder var front: () -> Front
    /// A page with its own search in place of the watchlist (Live TV): the magnifier takes the bookmark's slot,
    /// same size and weight, and opens the page's search field.
    var search: (() -> Void)? = nil
    @Environment(\.watchlistShown) private var watchlistShown

    /// **The offer belongs to the group, not to the home page.**
    ///
    /// It used to be there only, with the reasoning that a tap on it starts playback
    /// and the player hangs off the home page. That was a reason from the build, not
    /// from use: whoever is on "Movies" while something plays in the living room
    /// wants to take it over just as much, and an icon that appears on only one of
    /// five pages looks like a mistake. The player therefore moved one level up, into
    /// ``MainView``.
    ///
    /// Optional so the block works without the environment: `nil` simply means "no
    /// offer".
    @Environment(TakeoverModel.self) private var takeover: TakeoverModel?
    /// Duo: heart, watchlist, profile and the offer live in the bar at the right edge.
    @Environment(\.duoColumn) private var duoColumn

    var body: some View {
        if duoColumn {
            // Keeps the row as tall as the profile picture was, so the page title stays
            // where it is on the other pages.
            HStack(spacing: 0) { front(); Color.clear.frame(width: 0, height: SwiftlyTokens.Size.controlHeight) }
        } else { row }
    }

    private var row: some View {
        // **Every item is laid out at its visible glyph width**, so the spacing is the visible
        // gap: exactly 16 between every pair. The 44 pt hit areas reach beyond the layout
        // frame (`headerSlot`), they take no room.
        HStack(spacing: SwiftlyTokens.Spacing.lg) {
            // **Left of the permanent destinations**: it comes and goes and
            // would shift watchlist and profile if placed between them.
            // Together with "Watch Together": **one** badge, with a counter for both
            // (design A).
            front().modifier(LaunchChrome(part: .header))

            // No heart in the header (design decision, element 01): supporting lives on the
            // profile page. The offer shows only while something plays elsewhere.
            if OfferingBadge(takeover: takeover).count > 0 {
                OfferingBadge(takeover: takeover).modifier(LaunchChrome(part: .header))
            }

            if let search {
                Button(action: search) {
                    Image(icon: "magnifyingglass", size: Theme.actionSymbol)
                        .font(.app(size: Theme.actionSymbol))
                        .foregroundStyle(Theme.font)
                        .headerSlot(width: 22)
                }
                .buttonStyle(Theme.PressButton(.glyph))
                .modifier(LaunchChrome(part: .header))
                .accessibilityLabel(Text("Suche"))
            } else if watchlistShown {
                PlaceLink(.watchlist) {
                    // **Filled, not outlined.** A hollow bookmark at this size is almost only
                    // contour. Same size as the heart and the profile mark.
                    Image(icon: "bookmark.fill", size: Theme.actionSymbol)
                        .font(.app(size: Theme.actionSymbol))
                        .foregroundStyle(Theme.font)
                        .headerSlot(width: 16)
                }
                .buttonStyle(Theme.PressButton(.glyph))
                .modifier(LaunchChrome(part: .header))
                .accessibilityLabel(Text("Merkliste"))
            }

            ProfileTarget(name: name, image: image, model: model)
        }
        .environment(\.compactHeaderRow, true)
        .animation(Theme.leap, value: takeover?.offering?.id)
        .animation(Theme.leap, value: SharedModel.shared.offerings.map(\.id))
    }
}

/// Set by `HeaderTargets`: its items are laid out at glyph width (see `headerSlot`).
private struct CompactHeaderRowKey: EnvironmentKey { static let defaultValue = false }

extension EnvironmentValues {
    var compactHeaderRow: Bool {
        get { self[CompactHeaderRowKey.self] }
        set { self[CompactHeaderRowKey.self] = newValue }
    }
}

extension View {
    /// **The one rule for every header button** (heart, watchlist, profile, the offer badge,
    /// the edit pencil): `width` is the visible width of its glyph.
    ///
    /// In the row of ``HeaderTargets`` the button is laid out at exactly that width, so the
    /// row's spacing of 16 is the visible gap between two glyphs, and the 44 pt tap target
    /// reaches beyond the layout frame (`contentShape`) without taking room. Anywhere else
    /// (the sidebar, the detail header, a lone button) it is a 44 x 44 slot.
    ///
    /// **No header button sets its own 44 frame.** A fixed 44 inside the row put 10 pt of
    /// empty frame around a 22 pt pencil and made its gap to the heart 27 pt instead of 16.
    func headerSlot(width: CGFloat) -> some View { modifier(HeaderSlot(width: width)) }
}

private struct HeaderSlot: ViewModifier {
    let width: CGFloat
    @Environment(\.compactHeaderRow) private var compact

    func body(content: Content) -> some View {
        if compact {
            content
                .frame(width: width, height: 44)
                .contentShape(Rectangle().inset(by: -max(44 - width, 0) / 2))
        } else {
            content
                .frame(width: max(width, 44), height: 44)
                .contentShape(Rectangle())
        }
    }
}

extension HeaderTargets where Front == EmptyView {
    init(name: String, image: URL?, model: AppModel? = nil, search: (() -> Void)? = nil) {
        self.init(name: name, image: image, model: model, front: { EmptyView() }, search: search)
    }
}

/// The profile picture at the top right, in the same place on **every** root
/// page.
///
/// **It existed twice and promptly drifted.** On the home page a hit area of
/// 44 pt came in with the watchlist, on Movies and Series it stayed the bare
/// circle of 30, so the same image sat in two places on two pages.
///
/// The 44 are right, but they extend 7 pt beyond the circle; without the
/// compensation the circle would sit 7 pt further in than the page margin. This
/// calculation belongs in **one** place.
struct ProfileTarget: View {
    let name: String
    let image: URL?
    /// A long press on the picture lists the accounts (a pick switches, same switch as Konto) and the "ask at start" row.
    var model: AppModel? = nil
    @Environment(\.downloadBar) private var downloadBar
    @Environment(\.liveTvShown) private var liveTvShown
    @Environment(\.wide) private var wide
    /// Only the page in front reports its place to the cold start's flight (the others stand laid out behind it).
    @Environment(\.sectionActive) private var sectionActive
    /// The one "ask who watches at start" setting: the UserDefaults value Profile > Konto and the tvOS picker use.
    @AppStorage(AskAtLaunchSetting.key) private var askAtLaunch = true
    /// Downloads moved into the profile (Live TV took the tab): the count the tab carried sits on the picture.
    private var movedCount: Int { downloadBar.an && liveTvShown && !wide ? downloadBar.runningCount : 0 }

    var body: some View {
        if let model {
            if model.accounts.count > 1 {
                link.swiftlyContextMenu(shape: .round) {
                    // The switch first: with many accounts the list below can run long.
                    SwiftlyMenuEntry(Text("Beim Start fragen, wer schaut"),
                                     symbol: askAtLaunch ? "checkmark" : nil) {
                        askAtLaunch.toggle()
                    }
                    Divider()
                    ForEach(model.accounts, id: \.accountKey) { account in
                        SwiftlyMenuEntry(Text(verbatim: account.shownPerson),
                                         symbol: account.accountKey == model.session?.accountKey ? "checkmark" : nil) {
                            model.switchAccount(toward: account.accountKey)
                        }
                    }
                }
            } else {
                link
            }
        } else {
            link
        }
    }

    private var link: some View {
        PlaceLink(.profile) {
            ProfileCharacter(name: name, image: image,
                          withoutImage: image.map { AccountSwitchTransition.shared.withoutImage.contains($0) } ?? false)
                // **One view per image address** (experiment `experiment-glas`): otherwise, on
                // an account switch, the old image stayed in the state until the fetch of the new
                // one was done, and on landing the old profile picture appeared briefly.
                .id(image)
                // While the new profile picture flies in here, there is none yet.
                .opacity(AccountSwitchTransition.shared.transition.map { $0.replaced } ?? true ? 1 : 0)
                // The cold start's flying circle is the one picture until it rests on this spot, then this one takes over.
                .opacity(LaunchEntrance.shared.profileHeld ? 0 : 1)
                .transaction(value: LaunchEntrance.shared.profileHeld) { $0.animation = nil }
                .frame(width: SwiftlyPending.avatarHeader, height: SwiftlyPending.avatarHeader)
                // The pointer's hover shape follows the circle, not the frame's rectangle.
                .contentShape(.hoverEffect, Circle())
                .overlay(alignment: .topTrailing) { if movedCount > 0 { AppParts.runningBadge(movedCount) } }
                // The landing spot is the picture itself.
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frameRect in
                    AccountSwitchTransition.shared.targetReport(frameRect)
                    if sectionActive { LaunchEntrance.shared.headerProfile = frameRect }
                }
                .headerSlot(width: 34)
        }
        .buttonStyle(Theme.PressButton(.glyph))
    }
}

/// The same bar, rotated by 90 degrees, for the wide layout.
///
/// **Not the top bar of the TV.** It sits at the top there because a remote
/// control is used and reachability doesn't matter. On a held iPad the top edge is
/// the worst spot. From the TV comes the composition of the pages, not the grip
/// height.
///
/// The same tabs as the bottom bar (`SwiftlyTabBar`, mode `.rail` or `.railIcons`); this view
/// only adds what stands at the column's foot.
///
/// The profile icon moves in here. On iPhone it sits in each page's header; that
/// costs nothing there because the header exists anyway. Side gain: the profile is
/// thus reachable from **all four** areas for the first time; in search it was
/// missing. There is no logo in the bar: the first row starts under the window
/// buttons.
///
/// It does **not** retreat on subpages, unlike the bottom one on iPhone. There,
/// retreating gives back 54 pt of height; here it would give back 88 pt of width
/// and shift every poster. A horizontal jump disturbs more than a vertical one.
struct Sidebar: View {
    @Environment(\.liveTvShown) private var liveTvShown
    @Environment(\.hiddenRegions) private var hidden
    @Environment(\.windowButtons) private var windowButtons
    /// Optional, as in `HeaderTargets`: without the model in the environment there is
    /// simply no offer.
    @Environment(TakeoverModel.self) private var takeover: TakeoverModel?
    @Environment(\.downloadBar) private var downloads
    @Environment(\.watchlistShown) private var watchlistShown
    @Binding var selected: Region
    /// The profile page is open; then none of the four areas carries the selection,
    /// but the icon at the bottom does.
    var inProfile = false
    let name: String
    var image: URL?
    /// Duo: a narrow symbol column on the right edge, below the system's status
    /// column (clock, Wi-Fi), instead of the iPad bar on the left.
    var onRight = false
    /// iPad sidebar: the model that fills the bookmarks under the rows, and what a tap on one of them does.
    var model: AppModel? = nil
    /// What a tap on a bookmark does; it gets the cover's frame in the window, so the page can grow out of it (`SidebarCover`).
    var openTitle: (Item, CGRect) -> Void = { _, _ in }
    let onProfile: () -> Void

    private var width: CGFloat { onRight ? Theme.duoBarWidth : Theme.sidebarWidth }

    var body: some View {
        if onRight { duoBar } else { padBar }
    }

    /// **iPad (element-18): the sidebar.** Start, Filme, Serien (Live TV where the server has it), under them the bookmarks
    /// (heading "Merkliste" opens the whole list, then the newest titles as library rows). Search and the profile stand in
    /// the page's header; Downloads is a row in the profile. The offer "continue watching here" keeps its place at the foot.
    private var padBar: some View {
        let rows: [Region] = [.start, .movies, .seriesList] + (liveTvShown ? [.liveTv] : [])
            + (model?.seerr.connected == true ? [.requests] : [])
        // A bookmark's page is open: only that bookmark is marked, like a tab (one selection).
        let away = inProfile || SidebarMark.shared.itemID != nil
        return SwiftlyTabBar(.sidebar,
                      sections: [SwiftlyTabSection(items: rows.filter { !hidden.contains($0) }.map {
                          $0.tabItem(active: $0 == selected && !away)
                      })],
                      selected: away ? nil : selected, look: .app, typeface: .app,
                      // The first row stands level with the search bar; the traffic lights sit above it (Pruefer Mac 157).
                      topInset: Theme.sidebarTop,
                      below: watchlistShown && !hidden.contains(.watchlist) && model != nil
                          ? AnyView(SidebarBookmarks(model: model!, openList: { selected = .watchlist }, openTitle: openTitle)) : nil,
                      select: { selected = $0 }) {
            let offered = OfferingBadge(takeover: takeover).count > 0
            if offered { OfferingBadge(takeover: takeover, bottom: 12) }
        }
    }

    private var duoBar: some View {
        SwiftlyTabBar(onRight ? .railIcons : .rail,
                      sections: [SwiftlyTabSection(items: Region.visibleOnes(downloads: downloads.an, wide: true,
                                                                           watchlist: watchlistShown, liveTv: liveTvShown,
                                                                           hidden: hidden).map {
                          $0.tabItem(active: $0 == selected && !inProfile,
                                     running: $0 == .downloads ? downloads.runningCount : 0)
                      })],
                      selected: inProfile ? nil : selected, look: .app, typeface: .app,
                      topInset: onRight ? Theme.duoStatusColumn : Theme.headerTop + (windowButtons ? WindowButtons.height : 0),
                      width: width, select: { selected = $0 }) {
            // **"Continue watching here" above the profile.** On iPhone it sits in
            // `HeaderTargets`, left of the profile picture. Those don't exist in the wide layout
            // (profile and watchlist live in this bar), so when the offer moved into the
            // header destinations it dropped out entirely on iPad. Here it stands again with
            // what it belongs to: the same form as on iPhone, the same place as on Mac,
            // above the account.
            // On the Duo bar there is room for one of the two: the offer takes the
            // heart's place while it exists.
            let offered = OfferingBadge(takeover: takeover).count > 0
            if !onRight || offered {
                OfferingBadge(takeover: takeover, bottom: 12)
            }

            Button(action: onProfile) {
                // **The account switch lands here** (design D, wide iPad): like ``Profilziel`` at
                // the top right on iPhone, one view per image address, and while the new image
                // flies in here, there is none yet.
                ProfileCharacter(name: name, image: image, highlighted: inProfile,
                              withoutImage: image.map { AccountSwitchTransition.shared.withoutImage.contains($0) } ?? false)
                    .id(image)
                    .opacity(AccountSwitchTransition.shared.transition.map { $0.replaced } ?? true ? 1 : 0)
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frameRect in
                        // The image sits in the middle of the bar; its right edge lies half a bar width
                        // away.
                        AccountSwitchTransition.shared.targetInBarReport(
                            frameRect, size: SwiftlyPending.avatarHeader, contentOff: frameRect.midX + (onRight ? -width : width) / 2)
                    }
            }
            .buttonStyle(Theme.PressButton())
            .padding(.bottom, SwiftlyTokens.Spacing.xl)
        }
        .animation(Theme.leap, value: takeover?.offering?.id)
        .animation(Theme.leap, value: SharedModel.shared.offerings.map(\.id))
    }
}

#endif
/// Header that blurs when scrolling instead of cutting off hard.
///
/// Before, there was a black surface with a hard edge. The content now visibly
/// runs underneath.
struct BlurHeader<ContentBody: View>: View {
    @Environment(\.wide) private var wide
    @Environment(\.duoColumn) private var duoColumn
    @Environment(\.windowButtons) private var windowButtons
    /// How far the page has scrolled. **Only whoever passes it gets the hairline.**
    /// On the home page tiles run through and an edge is wrong there. In the library
    /// text runs through, and without an edge the transition looks like mush instead
    /// of a separation.
    var offset: CGFloat?
    /// How strong the gradient is, **only for the case without offset.**
    ///
    /// At rest there is no content beneath the header yet: the scroll area starts
    /// below it. So the gradient covers nothing there; it is pure decoration, and this
    /// design has none. Whoever passes a number here lets it come up only when
    /// something really runs underneath.
    var historyStrength: Double = 1
    /// A layer **above** `HeaderHistory` and **below** the header content.
    ///
    /// The order is the whole point: what is put in here is not covered by the
    /// gradient.
    var status: AnyView?
    @ViewBuilder var content: () -> ContentBody

    /// The same mechanics as in `DetailHeader`: over thirty points of travel the line is
    /// at full strength.
    private var border: Double {
        guard let offset else { return 0 }
        return Double(min(max(offset / 30, 0), 1))
    }

    var body: some View {
        content()
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, (wide ? Theme.headerTop : 0)
                     + (duoColumn ? Theme.duoTop : 0)
                     + (windowButtons ? WindowButtons.height : 0))
            .padding(.bottom, SwiftlyTokens.Spacing.md)
            // **No hairline any more.** It was the bottom edge of the bar, and there is no
            // bar any more: the gradient fades out against pure black and has no edge that
            // would need hiding. A line over a gradient would be a second sign for the same
            // thing.
            .background {
                // **The page's one top veil** (`SwiftlyTopVeil`), the same as on every tab page and subpage: this header
                // is the frame of the genre, collection and playlist pages. It used to lay a plain tone over the veil
                // as well, which hid the blur under a dark plate. Without offset the call site sets the strength; with
                // offset it grows over the same 30 points as everywhere.
                SwiftlyTopVeil(strength: offset == nil ? historyStrength : border)
                    .overlay(alignment: .bottom) { if let status { status } }
            }
            // The header stands directly under the system's bar, so its own inset is the bar.
            .swiftlyTopVeilMeasured()
    }
}

/// Header of a detail page: back arrow that becomes a blurred bar with title when
/// scrolling.
///
/// Before, content ran unchecked under time and battery while scrolling, and the
/// arrow floated over the text for no reason.
struct DetailHeader: View {
    @Environment(\.wide) private var wide
    @Environment(\.windowButtons) private var windowButtons
    @Environment(\.duoColumn) private var duoColumn
    let title: String
    /// How far it has scrolled. From `since` the bar is at full strength.
    let offset: CGFloat
    var since: CGFloat = Theme.heroHeightValue - SwiftlyPending.detailTitleHandover
    let back: () -> Void
    /// A button on the right, such as Edit. Without it, an empty field of 44 keeps the
    /// title centered between the edges.
    var right: AnyView? = nil
    private var strength: Double {
        guard since > 0 else { return 1 }
        // **Ramp of 40, not 70.** `ScrollDistance` stops at 240 and `since` is 200: over 70 the
        // strength topped out at 0.57, so the title stayed half transparent and read grey.
        return Double(min(max((offset - since) / SwiftlyPending.detailTitleRamp, 0), 1))
    }

    var body: some View {
        HStack(spacing: 0) {
            // **44, not 40.** The same arrow existed with two hit areas: `SubpageHeader`
            // with 44, here and in `PagesArrow` with 40. You don't see the difference, you
            // hit it: 40 is below Apple's minimum. The icon stays at 20.
            //
            // **On glass, like the player's X.** The arrow stands on the hero picture and was lost on bright
            // frames; it now sits in the same glass circle as the big player's buttons top right (one part).
            SwiftlyBackButton(surface: .glass, perform: back)

            // **The title comes when the hero image goes.**
            //
            // It was gone altogether for a while, with the reasoning "the same statement
            // twice, and one of them in motion". That holds for the page header, where the
            // large title **stays**; on a detail page it scrolls away, though, and then you
            // are in an episode list without knowing which series it belongs to. Feedback:
            // "the name of the series should be at the top, it's gone now, that's a
            // regression."
            //
            // Nor is it a double statement: it fades in only once the large title has left
            // the top of the screen, so the two are never visible together. The same strength
            // as the bar behind it, so carrier and content arrive together.
            Spacer(minLength: 0)

            // So the title is centered to the arrow and doesn't stick to its left: the same
            // space on the right that the arrow takes on the left.
            if let right { right } else { Color.clear.frame(width: SwiftlyTokens.Size.controlHeight, height: SwiftlyPending.hairline) }
        }
        // Both glass discs (back left, share right) stand on the content's margin: the 44 pt targets reach 2 pt past it.
        // The disc's edge on the page margin, the iPad's too: there it lines up with the search field's left edge on the
        // root pages.
        .padding(.horizontal, Theme.margin(wide: wide) - (SwiftlyTokens.Size.controlHeight - SwiftlyTokens.Size.playerGlass) / 2)
        // **Centred in the bar, the same small title as Start and every tab page** (`SwiftlyHeaderCompactLabel`): it sat
        // left next to the arrow, the one header whose title was not in the middle. Both sides keep the arrow's width free.
        .overlay {
            SwiftlyHeaderCompactLabel(compact: SwiftlyHeaderCompact(Text(verbatim: title)))
                .opacity(strength)
                // The overlay spans the bar's margin too, so the free width is margin + disc + a gap: with the disc alone a long
                // title ran into the back and share buttons on scroll.
                .padding(.horizontal, Theme.margin(wide: wide) - (SwiftlyTokens.Size.controlHeight - SwiftlyTokens.Size.playerGlass) / 2
                         + SwiftlyTokens.Size.controlHeight + SwiftlyTokens.Spacing.sm)
                .accessibilityHidden(true)
                .allowsHitTesting(false)
        }
        .padding(.top, (windowButtons ? WindowButtons.height : 0) + (duoColumn ? Theme.duoTop : 0))
        .padding(.bottom, SwiftlyTokens.Spacing.xs)
        // **The page's one top veil** (`SwiftlyTopVeil`), the same as on every other page: this header is the frame of
        // the title pages. Strength follows the title, which comes when the hero picture has gone.
        .background { SwiftlyTopVeil(strength: strength) }
        // The header stands directly under the system's bar, so its own inset is the bar.
        .swiftlyTopVeilMeasured()
    }
}

/// The "Besetzung" row as a placeholder of its final height (two-line name and role under the portrait), for a film
/// whose cast is not known yet: the real row replaces it in place and nothing above it moves.
struct CastSlot: View {
    @Environment(\.wide) private var wide
    var body: some View {
        RailSection(title: "Besetzung") {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                ForEach(0..<6, id: \.self) { _ in
                    VStack(spacing: SwiftlyTokens.Spacing.sm) {
                        Circle().fill(Theme.fontVeryQuiet.opacity(SwiftlyChipTheme.tintFill))
                            .frame(width: Theme.castSize, height: Theme.castSize)
                        VStack(spacing: 0) {
                            Text(verbatim: "Name\nName").font(Theme.tile).lineLimit(2).hidden()
                            Text(verbatim: "Rolle").font(Theme.small).lineLimit(1).hidden()
                        }
                    }
                    .frame(width: Theme.castWidth)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
        .accessibilityHidden(true)
    }
}

/// The description before the title has answered: three text lines of the real size (the text is cut at three lines), so
/// the text arrives in its place and moves nothing below it.
struct DescriptionSlot: View {
    var body: some View {
        Text(verbatim: "Zeile\nZeile\nZeile")
            .growing(SwiftlyTokens.TypeScale.bodyDefault.size)
            .lineSpacing(SwiftlyPending.paragraphGap)
            .hidden()
            .frame(maxWidth: .infinity, alignment: .leading)
            .overlay(alignment: .topLeading) {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                    ForEach(0..<3, id: \.self) { line in
                        RoundedRectangle(cornerRadius: SwiftlyPending.skeletonTextCorner, style: .continuous)
                            .fill(Theme.fontVeryQuiet.opacity(SwiftlyChipTheme.tintFill))
                            .frame(height: SwiftlyPartsTheme.skeletonTitleBar)
                            .padding(.trailing, line == 2 ? SwiftlyPending.skeletonLastLineShort : 0)
                    }
                }
                .padding(.top, SwiftlyTokens.Spacing.xs)
            }
            .accessibilityHidden(true)
    }
}

/// Remaining time and watched bar under the Play button, with their place reserved from frame 1.
///
/// Whether a title has a resume point is only known when the server's item has arrived (a tile from a library row
/// carries none), and the two lines used to be added then, moving everything below Play. The slot is always there at
/// its final height (a 12 pt line and a 4 pt bar); the text and the bar fade in inside it.
struct ResumeSlot: View {
    var remaining: String?
    var progress: Float?

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
            Text(verbatim: remaining ?? "0")
                .growing(SwiftlyTokens.TypeScale.captionDefault.size).monospacedDigit()
                .foregroundStyle(Theme.fontQuiet)
                .opacity(remaining == nil ? 0 : 1)
            AppParts.bar(Double(progress ?? 0))
                .clipShape(RoundedRectangle(cornerRadius: SwiftlyPending.progressBarCorner, style: .continuous))
                .opacity((progress ?? 0) > 0 ? 1 : 0)
        }
        .accessibilityHidden(remaining == nil)
    }
}

/// The "Gesehen von" row as a placeholder of its final height (60 pt avatars), while the viewers have not answered.
struct WatchersSlot: View {
    @Environment(\.wide) private var wide
    var body: some View {
        RailSection(title: "Gesehen von") {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                ForEach(0..<3, id: \.self) { _ in
                    Circle().fill(Theme.fontVeryQuiet.opacity(SwiftlyChipTheme.tintFill)).frame(width: SwiftlyPending.skeletonWatcher, height: SwiftlyPending.skeletonWatcher)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
        .accessibilityHidden(true)
    }
}

/// Pill under which a list expands directly, modeled on Netflix. Not a sheet from
/// below: the decision stays at the place where it was triggered.
struct ExpandList<Record: Identifiable>: View {
    @Environment(\.onImageTint) private var onImage
    @Environment(\.imageColorSource) private var imageTint
    let label: String
    let entries: [Record]
    let text: (Record) -> String
    let isSelected: (Record) -> Bool
    let select: (Record) -> Void
    @Binding var opened: Bool
    /// In the player it takes the place of the meta line under the title; smaller
    /// there, otherwise the same choice.
    /// **15 semibold, not 13.** Netflix sets the season choice at the size of a list
    /// row, not of a detail; it is the switch that changes the whole list below, and
    /// 13 read like a footnote next to it. In the player it stays smaller: there it
    /// replaces the meta line.
    var font: Font = Theme.listTitle
    var height: CGFloat = 34
    /// **A field, not a bare heading.** In the player it sits between title and
    /// episodes and carries no surface there.
    var asField = true
    /// How far down the dropdown may reach before it scrolls. `nil` until measured.
    @State private var room: CGFloat?

    var body: some View {
        Button {
            if entries.count > 1 { withAnimation(Theme.leap) { opened.toggle() } }
        } label: {
            // **A quiet field, not a heading.**
            //
            // First it was a filled box at row-heading size, then a bare heading at 20,
            // which made it as loud as "Continue Watching" although it is only a filter.
            // Feedback: "Why is Season 1 so huge?"
            //
            // Now the quiet step in a surface: you can see it can be pressed, and it doesn't
            // shout. The same build on all devices; on the TV 26 / 60 and corner 14: the
            // corner there is `cornerSmall`. On the iPhone it is a capsule 30 high, like the
            // other chips, and the hit area is widened back to 44.
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Text(label)
                    .font(font)
                    .foregroundStyle(Theme.font)
                if entries.count > 1 {
                    Image(icon: "chevron.down", size: SwiftlyTokens.TypeScale.labelIndex.size)
                        .font(.app(size: SwiftlyTokens.TypeScale.labelIndex.size, weight: .semibold))
                        .foregroundStyle(Theme.font)
                        .rotationEffect(.degrees(opened ? 180 : 0))
                }
            }
            .padding(.horizontal, asField ? 12 : 0)
            // The hit area stays, even without a surface beneath it.
            .frame(height: asField ? 30 : height)
            .background(asField ? Theme.buttonArea(onImage: onImage) : .clear, in: Capsule())
            // A 30 high chip, but still a 44 high hit area.
            .contentShape(Rectangle().inset(by: asField ? -7 : 0))
        }
        .accessibilityLabel(label)
        .accessibilityHint(entries.count > 1 ? "Öffnet die Auswahl" : "")
        .buttonStyle(Theme.PressButton())
        .overlay(alignment: .topLeading) {
            if opened {
                let rows = VStack(spacing: 0) {
                    ForEach(entries) { entryRecord in
                        Button {
                            select(entryRecord)
                            withAnimation(Theme.leap) { opened = false }
                        } label: {
                            HStack(spacing: SwiftlyTokens.Spacing.md) {
                                // **Selected means white and weight, not color.** The accent carries state,
                                // never ranking, and "this is the one" is ranking. That is how it is in the
                                // player, and the player sets the tone.
                                // **The checkmark marks, the weight doesn't.**
                                //
                                // Selected used to be additionally in semibold. That is a second statement for
                                // the same thing, and semibold is wider, so the choice changed the width of the
                                // panel. Netflix sets only the checkmark.
                                //
                                // The column is 18 wide as in the selection sheet; 14 was the third checkmark
                                // width in the app.
                                Image(icon: "checkmark", size: SwiftlyTokens.TypeScale.labelButton.size)
                                    .font(.app(size: SwiftlyTokens.TypeScale.labelButton.size, weight: .semibold))
                                    .foregroundStyle(isSelected(entryRecord) ? Theme.font : .clear)
                                    .frame(width: SwiftlyPending.menuCheckColumn)
                                    .accessibilityHidden(true)
                                Text(text(entryRecord))
                                    .font(Theme.listTitle)
                                    .foregroundStyle(isSelected(entryRecord) ? Theme.font
                                                                          : Theme.fontQuiet)
                                Spacer(minLength: 0)
                            }
                            .padding(.horizontal, SwiftlyTokens.Spacing.md)
                            // 9 instead of 12: with 12 every row became 43 tall, and with eight seasons the
                            // panel took half the screen. Netflix's rows are just over 30, the same number a
                            // selection row carries in a list.
                            .padding(.vertical, SwiftlyTokens.Spacing.sm)
                            .contentShape(Rectangle())
                        }
                        // Rows in a selection are buttons and must respond to the press, not only to the
                        // choice.
                        .buttonStyle(Theme.PressRow())
                        // The checkmark is only an image; VoiceOver reports the selected state.
                        .accessibilityAddTraits(isSelected(entryRecord) ? .isSelected : [])
                        .id(entryRecord.id)
                    }
                }
                // **Scrolls only when it has to.** A short list is laid out as before. Once
                // it is taller than the room under the trigger (ten seasons, or a phone on
                // its side in the player), the same rows go into a scroll view that ends at
                // the screen's bottom edge and opens on the selected one.
                ViewThatFits(in: .vertical) {
                    rows
                    ScrollViewReader { reader in
                        ScrollView(showsIndicators: false) { rows }
                            .onAppear {
                                if let current = entries.first(where: isSelected) {
                                    reader.scrollTo(current.id, anchor: .center)
                                }
                            }
                    }
                }
                // **As wide as the longest name, not a fixed 200.**
                //
                // "Season 1" needs 140, "Specials" too, and 200 left a gap on the right that
                // looked like a bug. With a season with a long name it was truncated instead.
                // `fixedSize` takes what the text needs; the lower bound keeps narrow panels from
                // looking like a mistake.
                .fixedSize(horizontal: true, vertical: false)
                .frame(minWidth: SwiftlyPending.menuMinWidth, alignment: .leading)
                // **The brand color, not a hand-typed one.** It used 0.090/0.090/0.102;
                // `Theme.area` is 0.086/0.086/0.098. The difference was invisible and for that
                // very reason dangerous: a color that should follow the brand but doesn't.
                // Corner `corner` (10), not `eckeFlaeche` (16): the panel is small and sits at a
                // button, not a surface of its own. At 16 it looked unfittingly round next to
                // its trigger (8).
                // **Over artwork in the page's color** (experiment `experiment-glas`): opaque,
                // because episodes sit below that would otherwise show through the list, but in
                // the tone of the page at this spot (the same net, `ImageTone.farbe`), with the
                // white of the other surfaces on top. A fixed gray stood there like a foreign
                // body.
                .background {
                    RoundedRectangle(cornerRadius: Theme.corner, style: .continuous)
                        .fill(Theme.area)
                        .overlay {
                            if onImage, let imageTint {
                                ZStack {
                                    Theme.reason
                                    MoodLoader(url: imageTint) { tones in
                                        ImageTone.color(tones, at: SIMD2<Float>(0.2, 0.55))
                                    }
                                    Theme.surfaceTranslucent
                                }
                                .clipShape(RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
                            }
                        }
                }
                // **No shadow.** Depth comes from surface brightness, not from drop shadows;
                // `erhoeht` already sits one step above the card beneath. The shadow was also the
                // only one in the entire iPhone version.
                // **The room is the proposal, not a cap.** An overlay proposes its trigger's
                // height (34), so `ViewThatFits` alone always picked a 34 pt scroller. This
                // frame hands it the room below instead; the background sits inside, so a
                // short list keeps its own height.
                .frame(height: room ?? 10_000, alignment: .top)
                .offset(y: height + 6)
                // Measured where it hangs: the room below is what the screen has left. The
                // frame reports the trigger's top, `offset` doesn't move it, so the gap to
                // the list comes off here.
                .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { top in
                    #if canImport(UIKit)
                    room = max(0, Self.screenBottom - top - height - 6 - 12)
                    #endif
                }
                .zIndex(10)
                // **It grows out of its trigger.** Before, it appeared abruptly: no transition,
                // no origin. A list from nowhere leaves open what it belongs to; one that grows
                // out of the button answers that without a word. The anchor is top left because
                // that is where it hangs, and 0.94 instead of 0, since nothing in reality
                // appears from nothing.
                .transition(.scale(scale: 0.94, anchor: .topLeading)
                    .combined(with: .opacity))
            }
        }
    }

    #if canImport(UIKit)
    /// The window's bottom edge above the home indicator, in the same coordinates as
    /// `.global`.
    @MainActor private static var screenBottom: CGFloat {
        let window = UIApplication.shared.connectedScenes
            .compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
        return (window?.bounds.height ?? 0) - (window?.safeAreaInsets.bottom ?? 0)
    }
    #endif
}

/// Soft fade-out at the bottom edge of the hero image.
///
/// Before, the image met the dark surface below hard.
///
/// **From 130 to 190 points.** Title and subline sit about 70 points above the
/// bottom edge; at 130 only a good half of the coverage was there, and on light
/// posters the title stood almost bare on the image.
///
/// Higher **and** flatter: the start stays far below the old value so the gradient
/// doesn't eat half the image; it only begins earlier and reaches the text line
/// with more coverage.
struct HeroRunOut: View {
    /// **The header image whose color the fade-out takes on** (experiment
    /// `experiment-glas`). When set, it ends not in `reason` but in the mesh of the
    /// ``Stimmungsgrund``, exactly the crop that lies beneath at that spot. `nil`: as
    /// before.
    var image: URL? = nil
    /// The header image's BlurHash, the same one the page's ground gets: both show the colour from the same frame on.
    /// Without it the ground had its colour at once and the run-out none until the picture's own tones arrived, and the
    /// picture's lower edge stood as a line across the page for that time.
    var blur: String? = nil
    /// Height of the header image, so the crop is right.
    var since: CGFloat = Theme.heroHeightValue

    private static let height: CGFloat = 240
    private static let coverage: [(Double, Double)] = [
        (0, 0), (0.28, 0.32), (0.58, 0.56), (0.85, 0.78), (1, 1),
    ]

    var body: some View {
        LinearGradient(stops: Self.coverage.map {
            .init(color: Theme.reason.opacity($0.0), location: $0.1)
        }, startPoint: .top, endPoint: .bottom)
        .overlay(alignment: .top) {
            if let image {
                // The same steps, only in the image's mesh: opaque at the bottom and thus exactly
                // the background below.
                MoodLoader(url: image, blurHash: blur) { tones in
                    MoodReason.network(tones, since: since)
                        .offset(y: -(since - Self.height))
                        .frame(height: Self.height, alignment: .top)
                        .clipped()
                        .mask {
                            LinearGradient(stops: Self.coverage.map {
                                .init(color: .black.opacity($0.0), location: $0.1)
                            }, startPoint: .top, endPoint: .bottom)
                        }
                }
            }
        }
        .frame(height: Self.height)
        .allowsHitTesting(false)
    }
}

/// Row that can be pulled to the left, revealing an action.
///
/// **No drag gesture of our own.** Letting two gestures fight over the same
/// movement doesn't end cleanly: with `.gesture` the list lost vertical
/// scrolling, with `.simultaneousGesture` the finger stuck on the rows. UIKit has
/// always made the decision whether a movement is meant horizontally or
/// vertically itself; you just have to pose the question.
///
/// So every row is a horizontal scroll area with two fields: the content at full
/// width and the action next to it. Vertical scrolling still belongs to the list,
/// snapping is handled by `scrollTargetBehavior`, and the bounce comes for free.
///
/// `.swipeActions` would be the shorter way but exists only in `List`, and the
/// episode list sits in the middle of a running page on the series page.
struct SwipeRow<ContentBody: View>: View {
    let symbol: String
    let label: LocalizedStringKey
    var color: Color = Theme.accent
    let action: () -> Void
    let onTap: () -> Void
    @ViewBuilder var content: () -> ContentBody

    private enum Field: Hashable { case content, action }
    @State private var visible: Field? = .content
    @State private var range: CGFloat = 0
    @State private var triggered = false
    /// Counts up to rebuild the scroll area.
    @State private var run = 0

    private let width: CGFloat = 96
    /// From here the pull triggers by itself, without hitting the button.
    private let threshold: CGFloat = 168

    /// Perform the action and close the row again.
    private func fire() {
        triggered = true
        // Destructive actions get the stronger tap.
        Theme.jerk(color == Theme.error ? .medium : .lightweight)
        action()
        // Rebuild the scroll area instead of resetting it.
        //
        // Via `scrollPosition` it wouldn't close: it finishes setting its own position
        // during release and overwrites the set value, even a beat later. A fresh area
        // always starts at zero. The price is that it snaps shut instead of sliding; as
        // the row switches its checkmark at the same moment, that goes unnoticed.
        run += 1
        visible = .content
    }

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 0) {
                // **A button, not a tap gesture.** Only so there is a pressed state; the swipe
                // area is unaffected, because SwiftUI releases a button inside a scroll area by
                // itself when dragging.
                Button { onTap() } label: {
                    content()
                        .containerRelativeFrame(.horizontal)
                        // Opaque only while being pulled: then the action color lies underneath and must
                        // not show through. When closed the row is transparent; a fixed background would
                        // otherwise draw a hard edge at the first episode over artwork color
                        // (experiment `experiment-glas`).
                        .background(range > 0.5 ? Theme.reason : .clear)
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
                // The action behind the swipe as an action of the row: with VoiceOver you swipe
                // up or down and select it, instead of having to look for a button outside the
                // image.
                .accessibilityAction(named: Text(label)) { action() }
                    #if os(iOS)
                    // Must sit **in** the content, not as the background of the scroll area: from
                    // there the helper view doesn't find it at all when walking up the hierarchy.
                    .overlay(alignment: .topLeading) {
                        EdgeGesturePreRank().frame(width: 0, height: 0)
                    }
                    #endif
                    .id(Field.content)

                Button { fire() } label: {
                    VStack(spacing: SwiftlyTokens.Spacing.xs) {
                        // Icon of a page arrow: 17, the next step on the ladder. Before 18.
                        Image(icon: symbol, size: SwiftlyTokens.TypeScale.labelPrimary.size)
                            .font(.app(size: SwiftlyTokens.TypeScale.labelPrimary.size, weight: .semibold))
                        Text(label).font(.app(size: SwiftlyTokens.TypeScale.labelMeta.size, weight: .medium))
                    }
                    .foregroundStyle(Theme.reason)
                    .frame(width: width)
                    .frame(maxHeight: .infinity)
                }
                .buttonStyle(Theme.PressButton())
                .accessibilityHidden(true)
                .id(Field.action)
            }
            .scrollTargetLayout()
        }
        .scrollIndicators(.hidden)
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.x } action: { _, new in
            range = new
            // Pulled far enough: trigger without hitting the button.
            if new > threshold, !triggered { fire() }
            if new <= 1 { triggered = false }
        }
        // The action color lies under the whole row, not only under the button. Pulling
        // beyond the stop, it fills along instead of exposing an edge; iOS does it the
        // same way.
        //
        // Only when actually pulling: otherwise it flashes briefly while the list is
        // built, for instance when switching between tabs.
        .background(range > 0.5 ? color : .clear)
        // Snaps either fully shut or fully open; nothing stays half open.
        .scrollTargetBehavior(.viewAligned)
        .scrollPosition(id: $visible, anchor: .leading)
        .id(run)
    }
}

#if os(iOS)
/// The page headers' token values, all from the package tokens.
enum RedesignHeader {
    /// Tracking in points of the title (`type.title-large`, `type.title-subpage`: the same today).
    static var titleTracking: CGFloat { SwiftlyTokens.TypeScale.titleLarge.tracking }
    static var subpageTracking: CGFloat { SwiftlyTokens.TypeScale.titleSubpage.tracking }
    static var titleLine: CGFloat { SwiftlyTokens.TypeScale.titleLarge.lineHeight }
    static var subpageLine: CGFloat { SwiftlyTokens.TypeScale.titleSubpage.lineHeight }
    /// The small title of a scrolled root page: 17 semibold (`Theme.rowTitleSize`), tracking -0.22 (design, element-03).
    static let compactTracking: CGFloat = -0.22
    /// The small title fades in over this stretch of scroll, from the point where the big title has left its line.
    static let compactFadeFrom: CGFloat = 24
    static let compactFadeSpan: CGFloat = 24
    /// `size.sub-top` is 98: the status area (the system's top safe area on the device) plus the row. What the header
    /// owns is the row, which is the touch height `size.control-height` (44), so no status number appears here.
    static var subpageRow: CGFloat { Theme.controlHeight }
}
#endif

/// The top of a film's or series' page. On the phone: the header picture across the width with its run-out, the title
/// at its foot. On the iPad (design "Titel", iPad column): the picture only at the top right, 62 % of the width in
/// landscape and 80 % in portrait, 16:9, running out softly to the left and downward; the title and the text column
/// start at the picture's middle. Both use the same `HeroImage` (picture, memory, pull-down parallax); the page's colour
/// behind it is `SwiftlyPageBackdrop`, not drawn here.
struct TitleHeroTop<Title: View>: View {
    /// What of the head is drawn. A title page draws the picture behind its content and the title inside it, each in the
    /// other's place, so the content can step back under the player while the picture stays edge to edge.
    enum Part { case whole, picture, title }

    let url: URL?
    var blur: String? = nil
    var stand: [URL] = []
    var part: Part = .whole
    /// The title block (name and secondary line), with its own margins.
    @ViewBuilder var title: () -> Title
    /// Asked of the window (`\.wide`), not the device: in iPad Split View 1/3 the page is compact and gets the phone layout.
    @Environment(\.wide) private var wide
    @Environment(\.windowPortrait) private var windowPortrait

    var body: some View {
        if wide && SwiftlyDevice.current == .pad {
            VStack(alignment: .leading, spacing: 0) {
                // The text starts at the picture's middle: half of the picture's height, from the width alone.
                Color.clear
                    .frame(maxWidth: .infinity)
                    .aspectRatio(Self.padRatio * 2 / padShare, contentMode: .fit)
                if part != .picture { title() }
            }
            .background(alignment: .topLeading) {
                if part != .title {
                    GeometryReader { box in
                        let width = box.size.width * padShare
                        HeroImage(url: url, width: width, height: width / Self.padRatio, blur: blur, stand: stand, soft: true)
                            .frame(width: width, height: width / Self.padRatio)
                            .position(x: box.size.width - width / 2, y: width / Self.padRatio / 2)
                    }
                }
            }
        } else if part == .title {
            // The picture's place, empty: the picture itself lies behind the page's content.
            Color.clear
                .frame(maxWidth: .infinity)
                .frame(height: Theme.heroHeightValue)
                .overlay(alignment: .bottomLeading) { title() }
        } else {
            HeroImage(url: url, blur: blur, stand: stand)
                .overlay(alignment: .bottom) { HeroRunOut(image: url, blur: blur) }
                .overlay(alignment: .bottomLeading) { if part == .whole { title() } }
        }
    }

    private static var padRatio: CGFloat { 16.0 / 9.0 }
    /// Share of the page's width the picture takes: landscape or portrait (the window's shape).
    private var padShare: CGFloat {
        windowPortrait ? SwiftlyTokens.Backdrop.titleImageSharePortrait : SwiftlyTokens.Backdrop.titleImageShare
    }
}

