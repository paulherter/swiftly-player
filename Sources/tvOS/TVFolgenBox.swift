import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

// **The Folgen box on Apple TV** (`PlayerMenuKind.folgen`): the same dark box as the other player menus and as on iPhone and
// Mac, top right under the player's buttons, with a vertical list (still, "F2 · Name", runtime and progress). Its first row is
// the season button "Staffel N ⌄", which opens the core's season list as a second box (the player draws it); for a series with
// chapters a "Kapitel" tab sits beside it, and a film shows only its chapters.
//
// The surface, the motion and Back belong to the menu session (the shared sheet, `PlayerScreen.closeMenu`); this file draws what
// lies inside, sized for ten feet (rows of 72 pt and more, white focus with dark text, as in `TVMenuBox`).

enum TVFolgenMetric {
    static let width: CGFloat = 860
    static let listMax: CGFloat = 700
    static let still = CGSize(width: 176, height: 99)
}

/// The layer must not redraw on every player tick (the player's `body` runs twice a second and `start` is a new closure each
/// time): equality compares what the box shows. `start` reads its state when called, so an older closure does the same.
extension TVFolgenBox: @MainActor Equatable {
    static func == (left: TVFolgenBox, right: TVFolgenBox) -> Bool {
        left.item.id == right.item.id && left.model === right.model && left.seasonText == right.seasonText
            && left.frozen == right.frozen && left.hasEpisodes == right.hasEpisodes && left.hasChapters == right.hasChapters
            && left.chosenSeason == right.chosenSeason
    }
}

struct TVFolgenBox: View {
    let model: AppModel
    /// The running title.
    let item: Item
    /// A series' episode (else the box shows only the film's chapters).
    let hasEpisodes: Bool
    /// The seasons and the open one, shared with the player's menus: a choice from the core's season box lands in `chosen`.
    let picker: SeasonPicker
    /// The core's season button text ("Staffel 2"); `nil` until the core has it.
    let seasonText: String?
    /// The season box is open (the player draws it): the list rests and focus returns to the season button afterwards.
    let frozen: Bool
    let openSeasons: () -> Void
    /// The series has chapters: a "Kapitel" tab beside the season button (the core's `menus.episodes.tabs`).
    let hasChapters: Bool
    /// A choice from the season box, passed by value so the box's equality sees it; consumed through `picker.chosen = nil`.
    let chosenSeason: String?
    let area: VLCPlayerView?
    let chapterPreview: (Double, PlayerPreview?) -> CGImage?
    let close: () -> Void
    let start: (Item) -> Void
    /// **Inside the player's full-screen sheet**, as on the iPad: no box of its own, the episodes as the series page's
    /// horizontal tile row across the width. Without it the narrow box at the right edge.
    var sheet = false

    private var seasons: [Item] { get { picker.seasons } nonmutating set { picker.seasons = newValue } }
    private var selectedSeason: Item? { get { picker.selected } nonmutating set { picker.selected = newValue } }
    @State private var loader: EpisodesLoader
    private var episodes: [Item] { loader.episodes }
    /// The server was silent and there is nothing to show.
    private var disrupted: Bool { loader.disrupted }
    @State private var tab: PlayerMenuPanelTab
    @FocusState private var focus: String?
    @State private var listHeight: CGFloat = 0
    /// The sheet's strip has taken the focus once. Until then the season button is no focus target: the lazy strip lays its
    /// tiles out after the first pass, and the engine put the focus on the button for a moment before it reached the running
    /// episode.
    @State private var stripLanded = false

    /// **The list is already there on opening.** What the store has (the player preloads it at start) is in the states before the
    /// first frame; otherwise the rows would pop in after the box and focus would not find the running episode.
    init(model: AppModel, item: Item, hasEpisodes: Bool, picker: SeasonPicker, seasonText: String?, frozen: Bool,
         openSeasons: @escaping () -> Void, hasChapters: Bool, chosenSeason: String?, area: VLCPlayerView?,
         chapterPreview: @escaping (Double, PlayerPreview?) -> CGImage?, close: @escaping () -> Void,
         startTab: PlayerMenuPanelTab, sheet: Bool = false, start: @escaping (Item) -> Void) {
        self.model = model; self.item = item; self.hasEpisodes = hasEpisodes; self.picker = picker
        self.seasonText = seasonText; self.frozen = frozen; self.openSeasons = openSeasons; self.hasChapters = hasChapters
        self.chosenSeason = chosenSeason; self.area = area; self.chapterPreview = chapterPreview; self.close = close
        self.start = start
        self.sheet = sheet
        _tab = State(initialValue: hasEpisodes ? startTab : .chapters)
        _loader = State(initialValue: EpisodesLoader(model: model, item: item, picker: picker))
    }

    // MARK: Body

    var body: some View {
        content
        .environment(\.swiftlyTypeface, .app)
        .focusSection()
        // While the season box is open the rest is not a focus target.
        .disabled(frozen)
        .onChange(of: frozen) { _, opened in if !opened { focus = "season" } }
        // A choice from the core's season box.
        .onChange(of: chosenSeason) { _, id in
            Task { await loader.switchSeason(to: id, animation: Theme.motion(SwiftlyMotion.standard)) }
        }
        .task {
            await LayersFocus.put { if focus == nil { focus = startFocus } }
            if hasEpisodes { await load() }
            // In the sheet the row is a lazy strip that lays its tiles out after the first pass: the first assignment found no
            // tile and the engine took the season button above. Once more when the strip stands, onto the running episode.
            if sheet, tab == .episodes {
                for wait in [120, 350] {
                    try? await Task.sleep(for: .milliseconds(wait))
                    if focus == nil || focus == "season" { focus = startFocus }
                }
            }
            // Whatever happened (an empty or failed list), the button is reachable from here on.
            stripLanded = true
        }
        .onChange(of: focus) { _, now in
            if let now, now != "season" { stripLanded = true }
        }
    }

    @ViewBuilder private var content: some View {
        if sheet {
            // The sheet draws the glass and the title; here the season button (or the Kapitel tab) and the row, centred in
            // the height like the iPad's.
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                // The title stands right above what it names, a page title for ten feet (the sheet's head stays empty).
                Text(hasEpisodes ? "Folgen" : "Kapitel").font(Theme.titleLarge).foregroundStyle(Theme.font)
                // The button's label on the title's and the tiles' edge: its row inset hangs out to the left.
                if showsHeaderInSheet {
                    header.fixedSize().padding(.leading, -SwiftlyMenuMetric.TV.pad)
                        .disabled(tab == .episodes && !stripLanded && !episodes.isEmpty)
                }
                if tab == .chapters {
                    list.frame(width: TVFolgenMetric.width)
                } else if episodes.isEmpty, disrupted {
                    DisturbState(model: model, retry: { Task { await load() } })
                } else {
                    EpisodesStrip(model: model, episodes: episodes, nextWith: item.id, atEpisode: $focus,
                                  inPlayer: true, running: item.id) { start($0) }
                        // The player keeps its own corner; the pages' rows have the larger one.
                        .environment(\.swiftlyTileCorner, SwiftlyTokens.TV.Radius.tileWide)
                        // Its natural height: the horizontal strip takes all the height it is given and put the tiles at the top.
                        .fixedSize(horizontal: false, vertical: true)
                        // The strip brings the page's side margin as its content margin; the sheet has its own, so the first
                        // tile stands on the title's edge, as on the iPad.
                        .padding(.leading, -Theme.edgePage)
                }
            }
            // The row in the middle of the room under the sheet's head, as on the iPad (`sheetRoom` in its episode sheet).
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(height: sheetRoom)
        } else {
            VStack(spacing: 0) {
                header
                list
            }
            .padding(SwiftlyMenuMetric.TV.boxPad)
            .frame(width: TVFolgenMetric.width)
            .background(RoundedRectangle(cornerRadius: SwiftlyMenuMetric.TV.radius, style: .continuous).fill(Theme.groupsArea))
        }
    }

    @Environment(\.swiftlyMenuMaxHeight) private var menuMaxHeight
    @Environment(\.swiftlyMenuBottomInset) private var menuBottomInset
    /// The height between the sheet's head and the glass's bottom margin.
    private var sheetRoom: CGFloat { max(0, menuMaxHeight - menuBottomInset) }

    /// A series always shows its season button, also with one season (then without the arrow, as a label of what is shown).
    private var showsHeaderInSheet: Bool { hasEpisodes }

    /// More than one season: the button opens the season list and carries the arrow.
    private var choosesSeason: Bool { seasons.count > 1 }

    // MARK: Header: "Staffel N ⌄" and the Kapitel tab

    @ViewBuilder
    private var header: some View {
        if !hasEpisodes {
            title("Kapitel")
        } else {
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                if seasonText != nil || !seasons.isEmpty {
                    tabButton(on: tab == .episodes, id: "season", action: seasonPressed) { ink in
                        swiftlyMenuTVText(seasonText ?? selectedSeason?.shownSeasonName ?? String(localized: "Staffel"), ink).layoutPriority(1)
                        if choosesSeason {
                            Image(icon: "chevron.down", size: SwiftlyMenuMetric.TV.detail)
                                .font(.app(size: SwiftlyMenuMetric.TV.detail, weight: .semibold)).foregroundStyle(ink)
                        }
                    }
                    // The season list hangs right under this button: the player reads where it stands.
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { picker.buttonFrame = $0 }
                } else {
                    title("Folgen")
                }
                if hasChapters {
                    tabButton(on: tab == .chapters, id: "chapters", action: { show(.chapters) }) { ink in
                        swiftlyMenuTVText(String(localized: "Kapitel"), ink)
                    }
                }
            }
            .focusSection()
        }
    }

    private func title(_ key: LocalizedStringKey) -> some View {
        Text(key).font(.app(size: SwiftlyMenuMetric.TV.label, weight: .semibold)).foregroundStyle(Theme.font)
            .padding(.horizontal, SwiftlyMenuMetric.TV.pad)
            .frame(maxWidth: .infinity, minHeight: SwiftlyMenuMetric.TV.row, alignment: .leading)
    }

    /// A tab is a row of the box: white with dark text on focus; the open one in full white, the other quiet.
    private func tabButton<Label: View>(on: Bool, id: String, action: @escaping () -> Void,
                                        @ViewBuilder label: @escaping (Color) -> Label) -> some View {
        SwiftlyMenuTVButton(action: action) { lit in
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) { label(lit ? Theme.reason : (on ? Theme.font : Theme.fontVeryQuiet)) }
        }
        .focused($focus, equals: id)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    // MARK: List

    private var list: some View {
        ScrollViewReader { reader in
            ScrollView(.vertical, showsIndicators: false) {
                LazyVStack(spacing: 0) {
                    if tab == .chapters {
                        ForEach(area?.coreChapters?.rows ?? [], id: \.index) { chapterRow($0) }
                    } else if episodes.isEmpty, disrupted {
                        DisturbState(model: model, retry: { Task { await load() } })
                            .frame(maxWidth: .infinity)
                    } else {
                        ForEach(episodes) { episodeRow($0) }
                    }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { listHeight = $0 }
            }
            .scrollClipDisabled()
            .frame(height: min(max(listHeight, 1), TVFolgenMetric.listMax))
            // Under the header the list fades out in a strip, so a scrolled row never runs over it.
            .fadesUnderHeader(20, bottom: SwiftlyMenuMetric.TV.boxPad)
            .onChange(of: episodes.map(\.id), initial: true) { _, ids in
                if tab == .episodes, ids.contains(item.id) { reader.scrollTo(item.id, anchor: .center) }
            }
            .onChange(of: tab) { _, new in
                if new == .chapters, let now = area?.coreChapters?.rows.first(where: \.current) { reader.scrollTo(now.index, anchor: .center) }
            }
        }
    }

    private func episodeRow(_ episode: Item) -> some View {
        let now = episode.id == item.id
        return SwiftlyMenuTVButton(action: { start(episode) }) { lit in
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                Picture(url: model.imageURL(for: episode, maxHeight: 360) ?? model.landscapeImageURL(for: episode, width: 640),
                        width: TVFolgenMetric.still.width, height: TVFolgenMetric.still.height, corner: 12,
                        progress: episode.isWatched ? nil : episode.watchedShare) { Theme.area }
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    swiftlyMenuTVText(episode.stripHeaderLine, lit ? Theme.reason : Theme.font, token: SwiftlyMenuMetric.TV.glyphToken, lines: 2)
                    if let line = episode.stripDurationLine, !line.isEmpty {
                        swiftlyMenuTVText(line, lit ? Theme.reason.opacity(0.7) : (now ? Theme.accent : Theme.fontVeryQuiet),
                               token: SwiftlyMenuMetric.TV.detailToken)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
        }
        .focused($focus, equals: episode.id)
        .accessibilityAddTraits(now ? .isSelected : [])
        .id(episode.id)
    }

    private func chapterRow(_ row: PlayerChapterRow) -> some View {
        SwiftlyMenuTVButton(action: { area?.coreJump(toChapter: Int(row.index)); close() }) { lit in
            ChapterRowContent(row: row, numberTitle: area?.coreChapters?.numberTitle ?? "Kapitel %lld",
                              image: chapterPreview(row.start, row.preview), look: .tv)
                .foregroundStyle(lit ? Theme.reason : (row.current ? Theme.font : Theme.fontQuiet))
        }
        .focused($focus, equals: "c\(row.index)")
        .accessibilityAddTraits(row.current ? .isSelected : [])
        .id(row.index)
    }

    // MARK: Focus and tabs

    /// The running episode, else the first row; for chapters the current one.
    private var startFocus: String? {
        if tab == .chapters {
            return (area?.coreChapters?.rows.first(where: \.current)?.index ?? area?.coreChapters?.rows.first?.index).map { "c\($0)" }
        }
        return episodes.contains { $0.id == item.id } ? item.id : (episodes.first?.id ?? "season")
    }

    private func seasonPressed() {
        if tab == .chapters { show(.episodes) } else if choosesSeason { openSeasons() }
    }

    private func show(_ new: PlayerMenuPanelTab) {
        guard tab != new else { return }
        withAnimation(Theme.motion(SwiftlyMotion.standard)) { tab = new }
        Task { await LayersFocus.put { focus = startFocus } }
    }

    // MARK: Loading

    /// The loading itself is `EpisodesLoader`'s; here only focus follows: if the list arrives after opening, it belongs to the
    /// running episode.
    private func load() async {
        let emptyOpened = episodes.isEmpty
        await loader.load()
        if emptyOpened, tab == .episodes, focus == nil || focus == "season", !frozen {
            await LayersFocus.put { focus = startFocus }
        }
    }
}
