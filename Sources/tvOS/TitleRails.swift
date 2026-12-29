import JellyfinKit
import SwiftlyDesign
import SwiftUI

// MARK: - The row section

/// Header and strip of a row, with the layout's spacing.
/// **A function, not a `View` struct**, and that is not taste. tvOS keeps a
/// row title clear on focus only if it is a `Section` header (WWDC24, "Migrate
/// your TVML app to SwiftUI"). With the `Section` inside the `body` of its own
/// struct, the stack above sees only that struct and the section property is
/// lost. A function returning `some View` passes the section through
/// unchanged.
/// Spacing, in one place:
///
///     above title      railsHeaderPadding   24
///     title to tiles   titleSpacing     36  (16 + railsPadding)
///     row to row       railsSpacing    72  (28 + 20 + 24)
///
/// Home, movie and series pages use the same function. Copying it lets the
/// pages drift apart, as already happened with `loadMore()`.
func railsSection<Header: View, ContentBody: View>(
    tuck: CGFloat = 0,
    @ViewBuilder header: () -> Header,
    @ViewBuilder content: () -> ContentBody
) -> some View {
    Section {
        content()
            .padding(.bottom, Theme.railsSpacing - Theme.railsPadding - Theme.railsHeaderPadding)
    } header: {
        header()
            .padding(.horizontal, Theme.edgePage)
            .padding(.top, Theme.railsHeaderPadding)
            .padding(.bottom, Theme.titleSpacing - Theme.railsPadding - tuck)
    }
}

/// The horizontal surface under a row header.
/// `scrollClipDisabled` is a requirement, not polish: the focused tile grows
/// by 1.08 beyond its layout size and the surface would clip it at its edge.
/// `railsPadding` absorbs the same growth vertically **inside** the row, which
/// is the only reason the vertical surface above may clip without cutting a
/// tile.
/// **`height` makes the row independent of focus.** Without it SwiftUI
/// measures the row by its content, which grows once a tile is focused
/// (`focusMagnifier` 1.08). The row was measured at different heights depending on
/// focus, and its gap to the row header changed on entering and leaving. It
/// looked like a difference **between seasons** but was one between focused
/// and not. A fixed height on the container did not help: the horizontal
/// strip is greedy there and centers its content. It belongs on the surface
/// itself. `railsPadding` still absorbs the growth so the larger tile fits
/// inside this height instead of being clipped.
func strip<ContentBody: View>(state: Binding<String?>? = nil,
                            height: CGFloat? = nil,
                            runOut: CGFloat? = nil,
                            @ViewBuilder _ content: () -> ContentBody) -> some View {
    let area = ScrollView(.horizontal) {
        // Horizontally the lazy stack stays: nobody sets focus from outside here,
        // so no assignment can go to a tile not yet created. The home page differs
        // and uses an `HStack` for exactly that reason.
        LazyHStack(alignment: .top, spacing: Theme.tileSpacing, content: content)
            // Only so `scrollPosition` can say which tile is at the front. No
            // `scrollTargetBehavior` on purpose: nothing should snap.
            .scrollTargetLayout()
    }
    .frame(height: height)
    // **The focus margin sits outside, not in the content.**
    // As `padding` on the `LazyHStack` it was **inside** the scroll surface,
    // where it takes effect only once the surface really measures its content,
    // which happens when focus enters. On opening it was missing and the tiles
    // sat 20 pt too high; on first focus it appeared and everything shifted.
    // Measured from two screenshots: the row title stays at 683 in both, the
    // tiles at 742 and 762. The difference is exactly `railsPadding`, so it was
    // never scrolling or section behavior, though both looked likely.
    // Outside, it is part of the layout and always applies. The grown tile is
    // still not clipped, thanks to `scrollClipDisabled`.
    .padding(.vertical, Theme.railsPadding)
    // **Fade out at the left edge, do not cut.**
    // When the row is scrolled forward, the previous tile sits in the side margin
    // and would be cut off hard, label included. Painting over does not work: the
    // background is tinted, and a #0B0B0D surface would show as a patch. So a
    // mask as wide as the margin. It costs nothing when not scrolled: the first
    // tile starts at `edgePage`, exactly where the mask is fully opaque.
    // **No mask at the left**: rows run under the side margin to the screen edge, as in Apple's TV app. The hard edge
    // cut the focus shadow and the tiles scrolling past it.
    .scrollClipDisabled()
    // A page that holds itself still (`scrollDisabled` on the series page) must not freeze its rows: the modifier is
    // inherited, and later episodes would not scroll into view.
    .scrollDisabled(false)
    .scrollIndicators(.hidden)
    // **The side margin is a content margin, not padding.**
    // As `padding` on the stack it was *inside* the scroll surface, and
    // `scrollPosition(anchor: .leading)` below aligns the target tile to the
    // **surface** edge, not the margin: the 80 pt scrolled out too and the
    // episode row stuck to the screen edge. Visible only where a binding is
    // passed; the home page without `state` always looked right.
    // `contentMargins` belongs to the surface, not the content, and is counted
    // when scrolling to a target.
    .contentMargins(.leading, Theme.edgePage, for: .scrollContent)
    // **Enough room on the right for the last tile to sit at the front**
    // (`runOut`). Without it the surface ended as soon as the last tile hit the
    // right edge: in a season of ten episodes E8 could not be scrolled to the
    // first position, and `scrollPosition` stopped short.
    .contentMargins(.trailing, runOut ?? Theme.edgePage, for: .scrollContent)
    // Without this tvOS searches vertically for a tile in the same column, and
    // rows of different length let focus fall two rows deep. As a section the
    // row counts as a whole.
    .focusSection()

    // **Pre-scrolled where there is a start that is not the first.**
    // The episode row should stand where playback continues, not at E1. Focus
    // falls on the frontmost tile on entry anyway, same rule as on the home
    // page, so the scroll position decides which episode is offered.
    // **`scrollPosition`, not `ScrollViewReader`.** The reader hands its proxy to
    // an escaping closure that is not `Sendable`, which does not compile under
    // Swift 6. It would also force picking the right moment to scroll yourself:
    // `scrollTo` on a tile the lazy stack has not created does nothing. The
    // binding instead carries the request until it can be honored.
    // Only where a binding is passed: the other strips should leave scrolling to
    // the focus engine.
    return Group {
        if let state {
            area.scrollPosition(id: state, anchor: .leading)
        } else {
            area
        }
    }
}

// MARK: - The strips

/// The cast.
/// **The tile must be focusable though it leads nowhere.** On the iPhone the
/// cast is a strip to swipe, with no target on tap. Taken over one to one it
/// becomes a dead-end section on TV: `focusSection` registers a region with
/// nothing in it, tvOS routes the down press there, finds no target and drops
/// it, so focus vanishes and neither forward nor back works. Also, a
/// horizontal list moves here only through focus. An empty callback is
/// therefore not a workaround but the point: the tile is a stop to move on
/// from.
struct CastStrip: View {
    let model: AppModel
    let folks: [Person]
    /// Where the person is known from; shown on the person page above the role.
    var origin: String? = nil

    var body: some View {
        strip {
            // At most twelve (the core's limit), so not lazy: a lazy row takes its height from the first person, and a later
            // name on two lines was cut to "Carl…".
            HStack(alignment: .top, spacing: Theme.tileSpacing) {
                ForEach(folks) { person in
                    // A button with an empty action used to sit here. It looked like a way
                    // forward and was none: built but not wired up.
                    NavigationLink(value: PersonRoute(person: person, origin: origin)) {
                        SwiftlyTile(person: model.personImage(person, maxHeight: 440),
                                         name: person.name, role: person.role)
                    }
                    .buttonStyle(TileStyle())
                }
            }
        }
    }
}

/// A row of titles, for "Ähnliches" and "Extras".
struct TitleStrip: View {
    let model: AppModel
    let items: [Item]
    /// Extras do not open a page, they play at once.
    var start: ((Item) -> Void)?
    /// The core's wording and picture of the tiles, by title id.
    var looks: [String: RustTileLook]? = nil
    /// A tile came into view (the person page loads the next page at the end).
    var more: ((String) -> Void)? = nil
    /// Played tiles (extras): the page's focus binding, so focus comes back to the tile after the player closes.
    var focus: FocusState<String?>.Binding? = nil

    var body: some View {
        strip {
            ForEach(items) { item in
                if let start {
                    Button { start(item) } label: {
                        // The core's picture first, as the iPad's ExtraEntry: an extra often has no landscape image.
                        SwiftlyTile(image: looks?[item.id]?.image
                                           ?? model.landscapeImageURL(for: item, width: 900)
                                           ?? model.imageURL(for: item, maxHeight: 600),
                                     title: looks?[item.id]?.title ?? item.name, landscape: true,
                                     symbolText: item.tileCharacter)
                    }
                    .buttonStyle(TileStyle())
                    .modifier(StripFocus(focus: focus, id: item.id))
                } else {
                    NavigationLink(value: item) {
                        SwiftlyTile(image: looks?[item.id]?.image ?? model.portraitURL(item),
                                     title: looks?[item.id]?.title ?? item.name,
                                     progress: item.userData?.playedPercentage
                                         .map { $0 / 100 },
                                     withUnderRow: false,
                                     mark: DisplayRules.tileMark(
                                        art: item.type,
                                        seasons: item.childCount,
                                        watched: item.userData?.played,
                                        openEpisodes: item.userData?.unplayedItemCount),
                                     symbolText: item.tileCharacter)
                    }
                    .buttonStyle(TileStyle())
                    .tileMenu(item, model: model)
                    .onAppear { more?(item.id) }
                }
            }
        }
    }
}

/// The episodes of a season as a horizontal strip.
/// This used to be a vertical list with a thumbnail on the left
/// (`EpisodesRow`), taken from the iPhone. The layout makes it a row like any
/// other: the same landscape tile as "Weiterschauen" on the home page, so
/// there is no third tile shape. The same row appears in the player's episode
/// layer (`EpisodesLayer`).
struct EpisodesStrip: View {
    let model: AppModel
    let episodes: [Item]
    let start: (Item) -> Void
    /// The stills' BlurHashes by episode id, from the core's rows: each slot shows its hash in final size until the
    /// sharp still replaces it in place; the stills fill in index order (`ArrivalOrder`).
    var blurs: [String: String] = [:]
    /// The episodes the server lists without a file (the missing-episodes switch): dimmed, a press does nothing, no menu.
    /// The core's episode titles ("2. Folge 2", the iPad's words), by episode id.
    var titles: [String: String] = [:]
    /// The core's second line ("Noch 12 Min." or "52 Min."), the iPad's `remaining ?? runtime`, by episode id.
    var sublines: [String: String] = [:]
    var missing: Set<String> = []
    @State private var order = ArrivalOrder(limit: 4)
    /// Reports which episode is under focus and receives the initial focus.
    @FocusState.Binding var atEpisode: String?
    /// **Long press: the tile menu, as on every other episode**
    /// (``TileMenu``): watched/unwatched, Gemeinsam schauen. In the player
    /// without Play and Gemeinsam; see `TileMenu.inPlayer`.
    var inPlayer = false
    /// The running episode in the player: it carries "Läuft" at its top left, as the iPad's episode sheet does.
    var running: String? = nil
    /// After a change to the watch state, so check mark and bar catch up.
    var afterwards: (() async -> Void)? = nil

    /// Which tile is at the front. On appearing, the episode where playback
    /// continues; afterwards the scroll surface tracks the value itself.
    /// **Not as an initial value, but set right after** (see `approach()`). As
    /// an initial value, "set means applied" did not hold on Apple TV: the
    /// binding carried the episode and `defaultFocus` found it, but the row stood
    /// at E1. Probably `scrollPosition` reads the initial value before the lazy
    /// stack has measured anything and discards it; a **change** of the binding
    /// scrolls. It went unnoticed before because the initial focus sat on the
    /// episode and the focus engine brought it into view.
    @State private var ahead: String?
    /// Whether the user has been in the row yet. Until then the episode where
    /// playback continues stays at the front, even if the state arrives later.
    /// Afterwards the scroll position belongs to the user.
    @State private var alreadyShown = false
    /// The episode where playback continues, as the page currently knows it.
    /// **It can still change after appearing.** On the second visit the series
    /// page builds the strip at once from the `SeriesCache`, including the
    /// cached state. That is stale once the user has watched on; the fresh state
    /// only comes with `load()`. `ahead` took only the initial value, and
    /// `.equatable()` did not let the change through: the row stayed at E1 (or
    /// the old episode) while the button above already named the new one. Where
    /// cache and server agree, or on the first visit, it went unnoticed.
    let nextWith: String?

    init(model: AppModel, episodes: [Item], nextWith: String?,
         atEpisode: FocusState<String?>.Binding,
         inPlayer: Bool = false,
         running: String? = nil,
         blurs: [String: String] = [:],
         titles: [String: String] = [:],
         sublines: [String: String] = [:],
         missing: Set<String> = [],
         afterwards: (() async -> Void)? = nil,
         start: @escaping (Item) -> Void) {
        self.model = model
        self.episodes = episodes
        self.blurs = blurs
        self.titles = titles
        self.sublines = sublines
        self.missing = missing
        self.inPlayer = inPlayer
        self.running = running
        self.afterwards = afterwards
        self.start = start
        self._atEpisode = atEpisode
        self.nextWith = nextWith
    }

    var body: some View {
        // **No fixed height.** Tried once with 80 pt for the two label lines, but
        // measured it is about 122. The frame was too small for its content and the
        // horizontal strip centers inside it, so it got worse, not better.
        // The row ends at the right margin, as in Apple's TV app: the last episodes do not slide to the front and
        // leave the right side empty. A resume episode near the end stands where the row stops.
        strip(state: $ahead) {
            ForEach(Array(episodes.enumerated()), id: \.element.id) { index, episode in
                Button { if !missing.contains(episode.id) { start(episode) } } label: {
                    // `landscapeImageURL` builds the address from `seriesId ?? id`; for an episode
                    // `seriesId` is set, so every episode would get the same series backdrop.
                    // `imageURL` resolves the episode's own thumbnail through
                    // `imageTags["Primary"]`.
                    SwiftlyTile(image: model.imageURL(for: episode, maxHeight: 360)
                                       ?? model.landscapeImageURL(for: episode, width: 640),
                                 title: titles[episode.id] ?? episode.stripHeaderLine,
                                 subline: sublines[episode.id] ?? episode.stripDurationLine,
                                 landscape: true,
                                 // A full bar **and** a check mark would give the same information twice.
                                 progress: episode.isWatched ? nil : episode.watchedShare,
                                 mark: episode.isWatched ? .watched : nil,
                                 watched: episode.isWatched,
                                 symbolText: episode.tileCharacter,
                                 blur: blurs[episode.id],
                                 slot: ArrivalSlot(order: order, index: index),
                                 // On the picture, not over the tile: it grows and moves with the focused picture.
                                 leadingCorner: running == episode.id ? AnyView(RunningMark()) : nil,
                                 playerMark: inPlayer)
                    .opacity(missing.contains(episode.id) ? 0.55 : 1)
                    .animation(SwiftlyMotion.select, value: missing.contains(episode.id))
                    .accessibilityValue(missing.contains(episode.id) ? Text("Nicht auf dem Server") : Text(verbatim: ""))
                }
                .buttonStyle(TileStyle())
                .focused($atEpisode, equals: episode.id)
                .tileMenuUnlessMissing(missing.contains(episode.id), episode, model: model, landscape: true,
                             inPlayer: inPlayer, afterwards: afterwards)
            }
        }
        // **No catching up inside the strip.** On opening, the season's list comes
        // twice: at once from the `SeriesCache`, then fresh from the server in
        // the animated transaction of `load()`. The same episodes, but with a new
        // watch state, different remaining time, sometimes a different image, and
        // each change ran animated through the strip. Labels of differing width
        // pushed neighbors back and forth in the lazy stack and the front position
        // was re-scrolled: the jitter on opening, which appeared only when cache and
        // server differed, so rarely. The strip still fades in, but from outside
        // (the transitions on the series page and the player). Inside it stands
        // still; the tiles' focus curves hang on their own value and still apply.
        .transaction { $0.animation = nil }
        // **Down from the header lands on the front episode**, which on opening is
        // the one where playback continues. tvOS otherwise searches geometrically and
        // took the tile under the main button, usually E1. `.userInitiated` because
        // exactly the down press is meant. If the user scrolled, `ahead` is the tile
        // now at the front, so focus does not jump back to an invisible spot.
        .defaultFocus($atEpisode, ahead ?? nextWith, priority: .userInitiated)
        // **On appearing and on every later front state**, as long as the user has
        // not been in the row. The strip fades in from outside; the move to the front
        // falls in its first moment and is unanimated (`.transaction` above), so
        // nothing visibly slides.
        .task(id: nextWith) { await approach() }
        // A slow still must not hold the others back for long: after a second every slot shows what it has.
        .task { try? await Task.sleep(for: .seconds(1)); order.releaseAll() }
        .onChange(of: atEpisode) { _, now in
            if now != nil { alreadyShown = true }
        }
    }

    /// Scrolls the episode where playback continues to the first position.
    private func approach() async {
        guard !alreadyShown, let target = nextWith else { return }
        // **Only scroll when the next episode would be off screen.** Moving F2 to the front hid F1, and Staffel 1
        // showed one episode where the iPad shows both. Focus still lands on it (`defaultFocus`).
        let shown = Int((Theme.screenWidth - 2 * Theme.edgePage + Theme.tileSpacing) / (Theme.landscapeWidth + Theme.tileSpacing))
        if let index = episodes.firstIndex(where: { $0.id == target }), index < shown { return }
        // Wait one pass: then the scroll surface exists, and the binding change
        // scrolls instead of being discarded like an initial value.
        await Task.yield()
        // Superseded (a newer state arrived): its run scrolls, not this one.
        guard !Task.isCancelled, !alreadyShown, ahead != target else { return }
        ahead = target
    }
}

/// **The strip redraws only when its episodes change.**
/// Same pattern as `EpisodesLayer` in the player: `start` and `nachher` are
/// new blocks on every pass of the page, SwiftUI cannot compare them and
/// recomputed the whole strip with its tile menus, on the series page for
/// every state set on opening: focus, plan, watchlist, watched, fade-in. See
/// the comment on `panelActions` in `PlayerLayers.swift`.
/// What the strip shows is compared. `start` and `nachher` read their state
/// at call time, so an older block does the same as a new one. `nextWith`
/// counts: the fresh state must come through.
extension EpisodesStrip: @MainActor Equatable {
    static func == (left: EpisodesStrip, right: EpisodesStrip) -> Bool {
        left.episodes == right.episodes && left.inPlayer == right.inPlayer
            && left.nextWith == right.nextWith && left.blurs == right.blurs && left.titles == right.titles && left.sublines == right.sublines && left.missing == right.missing
            && left.model === right.model
    }
}

/// **The episode strip before the episodes are known**: the same `strip` and the same `TileContent`, so slots, labels and
/// scroll area have exactly the size and place of the real strip and nothing moves when the episodes arrive.
struct EpisodesStripPlaceholder: View {
    var count = 4

    var body: some View {
        strip {
            ForEach(0 ..< count, id: \.self) { _ in
                SwiftlyTile(image: nil, title: " ", subline: " ", landscape: true)
            }
        }
        // The strip's place without grey tiles: the episodes fade in when they are there.
        .hidden()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Lädt")
    }
}

// MARK: - Part of the collection

/// **The "Teil der Sammlung" row on the movie page**: the other titles of
/// the collection, in order. Same rule as on the iPhone (`Sammlungsreihe` in
/// `CollectionDetailPage.swift`): membership comes from the ``CollectionDirectory``,
/// only the posters are fetched fresh; at most two rows; no collection, no
/// row.
/// **The way to the collection page is a capsule next to the heading.** On
/// the iPhone the heading itself is the button; on TV a heading is no focus
/// target, and a path focus cannot reach is none. The capsule carries the
/// collection's name, the same detail the iPhone shows below.
/// **Loading happens on the movie page, not here**, as on the iPhone. The row
/// used to fetch its titles itself and arrived after everything else; now
/// the movie page waits for it like for extras and similar and fades
/// everything in together.
struct CollectionRail: View {
    let model: AppModel
    let title: Item
    let rails: [AppModel.CollectionRailsData]

    private var art: String? { LibraryGenre.art(toType: title.type) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(rails, id: \.collection.id) { rail in
                railsSection {
                    // **The iPad's heading**: "Teil der Sammlung ›", the collection's name below it, the whole block the way
                    // to the collection page. On the TV it is a focus target with the same white plate
                    // as "Staffel 1 ▾"; its padding hangs out to the left so the words stay on the headings' line.
                    NavigationLink(value: CollectionRoute(collection: rail.collection.item, art: art)) {
                        VStack(alignment: .leading, spacing: 0) {
                            HStack(spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.xs)) {
                                Text("Teil der Sammlung").font(Theme.rail).lineLimit(1)
                                Image(icon: "chevron.right")
                                    .font(.app(size: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.TypeScale.labelGroup.size), weight: .semibold))
                            }
                            Text(verbatim: rail.collection.item.name)
                                .font(Theme.body)
                                .opacity(0.6)
                                .lineLimit(1)
                        }
                    }
                    .buttonStyle(SwiftlyButtonStyle(.quiet, stretches: false, tinted: true,
                                                    look: SwiftlyButtonLook(accent: SwiftlyTokens.Colors.textPrimary.color),
                                                    radius: SwiftlyTVLook.button))
                    .padding(.leading, -SwiftlyButtonStyle.horizontalPadding(.quiet))
                    .focusSection()
                } content: {
                    TitleStrip(model: model, items: rail.title)
                }
            }
        }
    }
}

/// Binds a tile to the page's focus state when the page asks for it.
private struct StripFocus: ViewModifier {
    let focus: FocusState<String?>.Binding?
    let id: String
    func body(content: Content) -> some View {
        if let focus { content.focused(focus, equals: id) } else { content }
    }
}

/// **A page that holds its header while focus is in the first section**, scrolled by the system otherwise. A scroll
/// target less than `hold` below the top goes to the top: stepping into the episodes (or the first row under a Seerr
/// title) leaves the page where it is, and coming back up shows the whole header again; anything further down is the
/// system's own scroll.
struct HoldsHeader: ScrollTargetBehavior {
    let hold: CGFloat
    func updateTarget(_ target: inout ScrollTarget, context: TargetContext) {
        if target.rect.minY < hold { target.rect.origin.y = 0 }
    }
}

/// **"Läuft" on the running episode's picture**, the iPad's mark (`runningMark` in the iPad player) at the TV's factor.
struct RunningMark: View {
    var body: some View {
        let type = SwiftlyPending.playerTileNow
        let tv = Double(SwiftlyPending.sheetTV)
        HStack(spacing: SwiftlyTokens.Spacing.xs * SwiftlyPending.sheetTV) {
            Image(icon: "play.fill", size: SwiftlyPending.playerTileNowGlyph * SwiftlyPending.sheetTV)
                .font(.system(size: SwiftlyPending.playerTileNowGlyph * SwiftlyPending.sheetTV, weight: .bold))
            Text("Läuft").partFont(TypeToken(size: Double(type.size) * tv, weight: type.weight, tracking: Double(type.tracking),
                                             lineHeight: Double(type.lineHeight) * tv))
        }
        .foregroundStyle(SwiftlyPending.playerTileNowInk.color)
        .padding(.horizontal, SwiftlyTokens.Spacing.sm * SwiftlyPending.sheetTV)
        .frame(height: 20 * SwiftlyPending.sheetTV)
        .background(Theme.accent, in: Capsule())
        // A soft shadow lifts it off a bright still.
        .shadow(color: .black.opacity(0.45), radius: 14 * SwiftlyPending.sheetTV, y: 3 * SwiftlyPending.sheetTV)
        .padding(SwiftlyPending.playerTileNowInset * SwiftlyPending.sheetTV)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
