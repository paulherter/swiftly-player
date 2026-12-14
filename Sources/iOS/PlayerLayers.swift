import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI

/// Player dimensions on iPhone and iPad, **in one place**, so a layer's X
/// sits exactly where the player's X sat, and the episode list's title
/// exactly where the title sat in the picture.
struct PlayerMetric {
    let pad: Bool
    let inWindow: Bool
    /// iPhone in portrait (orientation lock off): the safe area applies at the
    /// top, otherwise the header would lie under the Dynamic Island.
    var portrait = false

    /// Ignore the safe area at the top only in landscape; there it is empty
    /// anyway, in portrait it holds the island.
    var topSkip: Edge.Set { portrait ? [] : .top }

    /// Margin left and right, inside the safe area. The same as in
    /// `EpisodesRow` (`Theme.rand(wide:)`), so the title and thumbnails of the
    /// episode list line up.
    var page: CGFloat { Theme.margin(wide: pad) }
    /// Spacing at the top; in a window, the iPadOS traffic lights sit above.
    var top: CGFloat { (pad ? 24 : SwiftlyPending.playerTop) + (inWindow ? WindowButtons.height : 0) }
    /// Above the bottom safe area. On iPhone **directly on it**: the bar sits
    /// just above the home indicator, and since the hit area never reaches
    /// into the safe area, a swipe from the very bottom does not catch the
    /// scrubber. At 12 the bar sat too high and looked floating; at -10 it
    /// reached into the home zone.
    var bottom: CGFloat { pad ? 22 : 0 }
    /// The window's safe area (the island at the top, the home indicator at the bottom, the island's width at the sides in
    /// landscape); the header reads it so the X sits where the menu's X sits.
    var safe = EdgeInsets()
    /// The row of glass buttons under the timeline: the gap over it, its height and the bottom margin (frame A, v2 Design-Chat).
    /// The gap is the design's: the timeline's bottom edge sits `playerTimelineLift` over the screen's edge, the row
    /// `playerBottom` + its glass height, so 2 pt lie between the time row's hit area and the row. The time row is 44 pt tall
    /// around a 16 pt line, so the visible gap is 16 (`Spacing.lg`), as in the Apple TV app. iPhone and iPad alike: the phone
    /// used to keep 38 pt here (so the row would not sit nearer the timeline than the edge, 07.12.), which put the bar
    /// mid-screen in landscape. The row itself stays `playerRowBottom` over the
    /// home indicator.
    var rowTop: CGFloat { SwiftlyPending.playerTimelineLift - SwiftlyPending.playerBottom - SwiftlyTokens.Size.playerGlass }
    var rowHeight: CGFloat { SwiftlyPlayerPill.height }
    /// Never nearer the bottom edge than the title sits to the top edge. On iPhone and iPad the home indicator's safe area already gives that room, so the row stays at
    /// `playerRowBottom` there; a window without one (the Mac) gets the rest.
    var rowBottom: CGFloat {
        if pad { return SwiftlyPending.playerBottom }
        // The Mac window (Catalyst) has no home indicator and measures phone-like (`pad` is false there too): the row gets the
        // distance the title keeps from the top edge, safe area included (Emil pass 11.12.: row 4 pt over the edge, title 43 under it).
        if ProcessInfo.processInfo.isMacCatalystApp {
            let wanted = SwiftlyPending.playerTop + (inWindow ? WindowButtons.height : 0)
            let fromTop = portrait ? max(safe.top, wanted) : wanted
            return max(SwiftlyPending.playerRowBottom, fromTop - safe.bottom)
        }
        return max(SwiftlyPending.playerRowBottom, headTop - safe.bottom)
    }
    /// Everything the row takes below the timeline.
    var rowBlock: CGFloat { rowTop + rowHeight + rowBottom }
    /// **The header's margins, the menu's grid**: the player menu's header lies `playerTop` under the top edge or on the safe
    /// area's edge, whichever is lower, and `playerMenuSide` from the sides or on the safe area's edge. The player's title and X
    /// take the same spots, so the X does not jump when a menu opens. The header lies inside the safe area in
    /// portrait and outside it at the top in landscape (`topSkip`), hence the subtraction.
    var headTop: CGFloat {
        guard !pad else { return top }
        let wanted = SwiftlyPending.playerTop + (inWindow ? WindowButtons.height : 0)
        return portrait ? max(0, wanted - safe.top) : wanted
    }
    var headLeading: CGFloat { pad ? page : max(0, SwiftlyPending.playerMenuSide - safe.leading) }
    var headTrailing: CGFloat { pad ? page : max(0, SwiftlyPending.playerMenuSide - safe.trailing) }
    /// Hit area of the icon buttons.
    let button: CGFloat = 44
    var symbol: CGFloat { pad ? 21 : 19 }
    /// The check or person glyph of a layer's pick row.
    var layerGlyph: CGFloat { pad ? 15 : 14 }
    /// **The app's scale, not an own one.**
    ///
    /// This used to have four values that do not exist in `Theme`: title 19 on
    /// iPhone and 22 on iPad, info 14 and 15, time 13 and 14. The player was
    /// the only place in the app with a second type scale, and 19 and 14 are
    /// in neither.
    ///
    /// Now: title = row heading (20), info and time = info (12/13). And **one**
    /// value per role instead of two: the scale applies on iPad 1:1 as on
    /// iPhone (one column for iPhone, iPad and Mac). The dimensions
    /// above (margin, hit area, symbol size) still split, since they depend on
    /// the device, not the type.
    let title: CGFloat = 20
    /// The title in the player's header: on the iPhone one step above the row heading, so it outweighs the quiet glass buttons under it (Q4: title and time matter more).
    var head: CGFloat { pad ? title : SwiftlyPending.playerHeadSize }
    let meta: CGFloat = 12
    /// Runtime left and right of the bar. 13, like the tile title: the
    /// smallest step still safely legible over a picture.
    let time: CGFloat = 13
    /// Spacing of the skip pill above the bar.
    let overBar: CGFloat = 20
    /// Height of the time row: the scrubber's hit area.
    let bar: CGFloat = 44
    /// By this much the scrubber's hit area extends **upward** beyond the
    /// time row, never downward.
    let sliderTop: CGFloat = 16
    /// Indent of the rows on the layers: column title, choice row and delay
    /// thus share one text edge.
    static let inset: CGFloat = 10
}

/// The three layers above the picture.
enum PlayerLayer: Equatable {
    case tracks, episodes, settings, chapters
}

/// **Background of every layer:** pure black at 0.72. Accepts every tap so
/// nothing underneath seeks.
private struct LayersReason: View {
    var body: some View {
        // **Blur and black on top, both.**
        //
        // The blur was gone for a day, with two reasons. One was wrong: "pure
        // black applies in the player" refers to the **scrim over the running
        // picture**, where a material lifts HDR. A layer does not play, it stands,
        // and behind it you should see that the film is still there. The other
        // was right: below 0.72 black nothing of the blur was visible, it only
        // cost compute.
        //
        // So both, in suitable proportions: the material carries, and the
        // darkening on top is back to 0.45, enough for the column titles to stand
        // out, little enough for the blur to show.
        ZStack {
            // **Beyond the edge.** A blur ending at the screen edge pulls in emptiness
            // there: the corners flashed bright when fading in. Drawn larger, the
            // edge lies outside the screen.
            SwiftlyBlurLayer(strength: 1)
                .padding(-SwiftlyPending.blurOverdraw)
            SwiftlyPending.scrimPicture.color
        }
        .ignoresSafeArea()
        .contentShape(Rectangle())
        .onTapGesture {}
    }
}

/// Header of a layer: on the left what the layer shows, on the right the X,
/// with the same dimensions as the player's header.
struct LayersHeader<Left: View>: View {
    let mass: PlayerMetric
    let close: () -> Void
    @ViewBuilder let left: Left

    var body: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.md) {
            left
            Spacer(minLength: 0)
            // The same glass circle at the same spot as the player bar's X (design: 745 / 8), so the X does not move
            // when the panel opens.
            PlayerCloseEntry(mass: mass, label: "Schließen", action: close)
                .offset(y: -8)
        }
        .padding(.leading, mass.headLeading)
        .padding(.trailing, mass.headTrailing)
        .padding(.top, mass.headTop)
    }
}

// MARK: - Columns

/// A column with a fixed heading; only the rows below scroll.
private struct SelectionColumn<ContentBody: View>: View {
    let title: LocalizedStringKey
    let mass: PlayerMetric
    /// Only the track columns are wide: their labels carry language, title and codec. The short
    /// choices (picture, sleep timer, badge, quality) keep the narrow column, or three of them no
    /// longer fit side by side on a landscape iPhone.
    var wide = false
    @ViewBuilder let content: ContentBody

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(title)
                // Exactly the grade of the player title, which computes with the window
                // size. The same numbers used to be typed by hand here (22/19); a role with
                // two sources eventually drifts apart.
                // Semibold, not bold: 20 is the row heading, and bold appears exactly once,
                // at the page title.
                .font(.app(size: mass.title, weight: .semibold))
                .lineLimit(1)
                .minimumScaleFactor(0.8)
                // Used to be raw `.white`; `font` is what is read.
                .foregroundStyle(Theme.font)
                .padding(.horizontal, PlayerMetric.inset)
                .padding(.bottom, SwiftlyTokens.Spacing.sm)
                .accessibilityAddTraits(.isHeader)
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { content }
                    .padding(.bottom, SwiftlyTokens.Spacing.md)
            }
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize)
        }
        .frame(maxWidth: wide ? (mass.pad ? Theme.trackColumnWidthPad : Theme.trackColumnWidth)
                              : (mass.pad ? SwiftlyPending.layerColumnPad : SwiftlyPending.layerColumn),
               alignment: .leading)
    }
}

/// Checkmark and name: the package's pick row with the player's colours. Selected is `Theme.font`,
/// otherwise `Theme.fontQuiet` (this used to be "62 % white"; over a picture an opacity is not a text
/// colour, it gets lighter and darker with the scene).
@MainActor private func layersRow(text: String, selected: Bool, mass: PlayerMetric, action: @escaping () -> Void) -> some View {
    SwiftlyPlayerPickRow(.pick(selected: selected), text: text, title: Theme.font, quiet: Theme.fontQuiet,
                         glyphSize: mass.layerGlyph, inset: PlayerMetric.inset, icon: playerIcon, action: action)
}

/// A name in the "Together" column: information, not a button.
@MainActor private func participantRow(name: String, mass: PlayerMetric) -> some View {
    SwiftlyPlayerPickRow(.participant, text: name, title: Theme.font, quiet: Theme.fontQuiet,
                         glyphSize: mass.layerGlyph, inset: PlayerMetric.inset, icon: playerIcon)
}

/// Columns side by side, centered, under the header. Each scrolls on its
/// own; at the bottom the content ends above the safe area.
private struct ColumnsRail<ContentBody: View>: View {
    let mass: PlayerMetric
    @ViewBuilder let content: ContentBody

    var body: some View {
        // In portrait the width is tight: closer together, otherwise three
        // columns do not fit side by side.
        HStack(alignment: .top, spacing: mass.pad ? SwiftlyPending.layerColumnGapPad
                                            : (mass.portrait ? SwiftlyTokens.Spacing.lg : SwiftlyPending.layerColumnGap)) { content }
            .frame(maxWidth: .infinity)
            .padding(.horizontal, mass.page)
            // Below the X row so no heading runs past it.
            .padding(.top, mass.top + mass.button + SwiftlyPending.layerColumnsDrop)
    }
}

/// **Delay: last row of the Audio and Subtitles columns.**
///
/// No button of its own in the bar: whoever shifts a track has just chosen
/// the track, and that is where the row is. - and + shift by 50 ms; held,
/// they repeat and speed up (`Delay.Haltezaehler`); the circular
/// arrow symbol resets to zero. For VoiceOver the row is one element that
/// is swiped up and down.
struct DelayControls: View {
    let value: Delay
    let mass: PlayerMetric
    let setDown: (Delay) -> Void
    @State private var hold = Delay.HoldCounter()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Verzögerung")
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
                .padding(.horizontal, PlayerMetric.inset)
            HStack(spacing: 0) {
                keyButton("minus", bearing: -1, locked: value.atStart)
                Text(verbatim: value.text())
                    .font(Theme.listTitle.monospacedDigit())
                    .foregroundStyle(value.isNull ? Theme.fontQuiet : Theme.font)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                    .frame(maxWidth: .infinity)
                keyButton("plus", bearing: 1, locked: value.atEnd)
                Button { setDown(.null) } label: {
                    Image(icon: "arrow.counterclockwise", size: mass.symbol)
                        .font(.app(size: mass.symbol, weight: Theme.overlayWeight))
                        .foregroundStyle(Theme.font)
                        .frame(width: mass.button, height: mass.button)
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
                // Space stays reserved so - value + does not jump sideways on reset.
                .opacity(value.isNull ? 0 : 1)
                .disabled(value.isNull)
                .animation(Theme.toggle, value: value.isNull)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Verzögerung"))
        .accessibilityValue(Text(verbatim: value.text()))
        .accessibilityAdjustableAction { bearing in
            switch bearing {
            case .increment: setDown(value.shifted(1))
            case .decrement: setDown(value.shifted(-1))
            @unknown default: break
            }
        }
        .accessibilityAction(named: Text("Zurücksetzen")) { setDown(.null) }
    }

    private func keyButton(_ symbol: String, bearing: Int, locked: Bool) -> some View {
        Button {
            setDown(value.shifted(bearing, steps: hold.press()))
        } label: {
            Image(icon: symbol, size: mass.symbol)
                .font(.app(size: mass.symbol, weight: Theme.overlayWeight))
                .foregroundStyle(locked ? Theme.fontVeryQuiet : Theme.font)
                .frame(width: mass.button, height: mass.button)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        // The system repeats while held; the counter makes it faster.
        .buttonRepeatBehavior(.enabled)
        .disabled(locked)
    }
}

// MARK: - Speed and subtitle offset (rows from the core)

/// The "Geschwindigkeit" column: the speeds, their labels and the marked one come from the core's menu
/// (`PlayerVm.menu`); a press sends the speed back. Nothing is listed or formatted here.
private struct SpeedColumn: View {
    let surface: VLCPlayerView?
    let mass: PlayerMetric
    @State private var refresh = 0

    var body: some View {
        let _ = refresh
        if let menu = surface?.playerMenu() {
            SelectionColumn(title: LocalizedStringKey(menu.speedTitle), mass: mass) {
                ForEach(menu.speeds, id: \.value) { row in
                    layersRow(text: row.label == "Normal" ? String(localized: "Normal") : row.label,
                              selected: row.selected, mass: mass) {
                        surface?.tempo = row.value
                        refresh += 1
                    }
                }
            }
        }
    }
}

/// The "Untertitel-Versatz" rows: current value, four step buttons and the reset, all from the core's menu.
private struct SubtitleOffsetControls: View {
    let surface: VLCPlayerView?
    let mass: PlayerMetric
    @State private var refresh = 0

    var body: some View {
        let _ = refresh
        if let menu = surface?.playerMenu() {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    Text(LocalizedStringKey(menu.offsetTitle))
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontVeryQuiet)
                    Spacer()
                    Text(verbatim: menu.offsetText)
                        .font(Theme.listTitle.monospacedDigit())
                        .foregroundStyle(menu.canReset ? Theme.font : Theme.fontQuiet)
                }
                .padding(.horizontal, PlayerMetric.inset)
                HStack(spacing: 0) {
                    ForEach(menu.offsetSteps, id: \.stepMs) { step in
                        Button {
                            surface?.offsetStep(step.stepMs)
                            refresh += 1
                        } label: {
                            Text(verbatim: step.label)
                                .font(Theme.listTitle.monospacedDigit())
                                .foregroundStyle(Theme.font)
                                .lineLimit(1)
                                .minimumScaleFactor(0.8)
                                .frame(maxWidth: .infinity, minHeight: mass.button)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(Theme.PressButton())
                    }
                }
                Button {
                    surface?.offsetReset()
                    refresh += 1
                } label: {
                    Text(LocalizedStringKey(menu.resetLabel))
                        .font(Theme.listTitle)
                        .foregroundStyle(Theme.accent)
                        .padding(.horizontal, PlayerMetric.inset)
                        .frame(maxWidth: .infinity, minHeight: mass.button, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
                .opacity(menu.canReset ? 1 : 0.35)
                .disabled(!menu.canReset)
            }
            .accessibilityElement(children: .contain)
        }
    }
}

// MARK: - Audio & subtitles

/// What the tracks layer needs for the subtitle search. `nil` (Plex, no session) hides the entry.
struct SubtitleSearchLink {
    /// A search of the running title (the core's `SubtitleSearchVm`).
    let make: () -> SwiftlyCore.SubtitleSearchVm?
    /// The server has the new track (its stream index, `nil` when the server did not show it yet): the player reloads the
    /// title at the position with that track switched on.
    let added: (Int?) -> Void
}

struct TracksLayer: View {
    let surface: VLCPlayerView?
    let mass: PlayerMetric
    var search: SubtitleSearchLink?
    /// Opened from the menu's magnifier: starts in the search.
    var startsInSearch = false
    let close: () -> Void

    @State private var searchVm: SwiftlyCore.SubtitleSearchVm?

    /// The own choice, independent of VLC.
    ///
    /// VLC does not apply a track choice immediately: reading `isSelected`
    /// right after still gives the old state. The display thus lagged one
    /// click behind, and on switching from "Off" to a track **both** briefly
    /// carried a checkmark. What was tapped, however, we know ourselves. The
    /// layer is rebuilt on every opening, after which VLC's state applies
    /// again.
    @State private var audioSelection: String?
    @State private var subtitleSelection: String??
    /// As with track choice: what was set, we know ourselves; the surface is
    /// not an observed quantity.
    @State private var audioLag: Delay?

    var body: some View {
        ZStack(alignment: .top) {
            LayersReason()
            if let searchVm {
                SubtitleSearchPanel(vm: searchVm, mass: mass, added: { search?.added($0) })
                LayersHeader(mass: mass, close: { startsInSearch ? close() : (self.searchVm = nil) }) { EmptyView() }
            } else {
            ColumnsRail(mass: mass) {
                SelectionColumn(title: "Audio", mass: mass, wide: true) {
                    ForEach(surface?.audioTracks ?? [], id: \.trackId) { track in
                        layersRow(text: surface?.audioLabel(track) ?? track.prettyName, selected: audioNow == track.trackId,
                                  mass: mass) {
                            audioSelection = track.trackId
                            surface?.selectAudioTrack(track)
                        }
                    }
                    DelayControls(value: audioLag ?? surface?.audioDelay ?? .null,
                                       mass: mass) { new in
                        audioLag = new
                        surface?.audioDelay = new
                    }
                    .padding(.top, Theme.tileSpacing)
                }
                SelectionColumn(title: "Untertitel", mass: mass, wide: true) {
                    layersRow(text: String(localized: "Aus"), selected: subtitleNow == nil,
                              mass: mass) {
                        subtitleSelection = .some(nil)
                        surface?.selectSubtitle(nil)
                    }
                    let names = surface?.subtitleNames() ?? [:]
                    ForEach(surface?.subtitleTracks ?? [], id: \.trackId) { track in
                        layersRow(text: names[track.trackId] ?? track.trackName,
                                  selected: subtitleNow == track.trackId, mass: mass) {
                            subtitleSelection = .some(track.trackId)
                            surface?.selectSubtitle(track)
                        }
                    }
                    if let search {
                        layersRow(text: String(localized: "Untertitel suchen …"), selected: false, mass: mass) {
                            searchVm = search.make()
                        }
                    }
                    SubtitleOffsetControls(surface: surface, mass: mass)
                        .padding(.top, Theme.tileSpacing)
                }
            }
            LayersHeader(mass: mass, close: close) { EmptyView() }
            }
        }
        #if DEBUG
        .task { if LiveRun.opensSubtitleSearch, searchVm == nil { searchVm = search?.make() } }
        #endif
        .task { if startsInSearch, searchVm == nil { searchVm = search?.make() } }
        // Top like the player's header: across to the edge in landscape, under
        // the island in portrait (`Playermass.topSkip`).
        .ignoresSafeArea(edges: mass.topSkip)
        .accessibilityAction(.escape, close)
    }

    /// By `trackId`, not the name: two tracks named "German" both carried the
    /// checkmark otherwise.
    private var subtitleNow: String? {
        if let subtitleSelection { return subtitleSelection }
        return surface?.selectedSubtitle?.trackId
    }

    private var audioNow: String? {
        audioSelection ?? surface?.selectedAudioTrack?.trackId
    }
}

// MARK: - Subtitle search

/// The core's subtitle search drawn as it is: language chips, then the rows of the state. Nothing is decided here.
private struct SubtitleSearchPanel: View {
    let vm: SwiftlyCore.SubtitleSearchVm
    let mass: PlayerMetric
    let added: (Int?) -> Void
    @State private var part: SwiftlyCore.SubtitleSearchPart
    @State private var reported = false

    init(vm: SwiftlyCore.SubtitleSearchVm, mass: PlayerMetric, added: @escaping (Int?) -> Void) {
        self.vm = vm
        self.mass = mass
        self.added = added
        _part = State(initialValue: vm.part())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            Text(verbatim: part.title)
                .font(.app(size: mass.title, weight: .semibold))
                .foregroundStyle(Theme.font)
                .padding(.horizontal, PlayerMetric.inset)
                .accessibilityAddTraits(.isHeader)
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                ForEach(part.languages, id: \.value) { language in
                    Button { vm.send(intent: .search(language: language.value)) } label: {
                        Text(verbatim: language.label)
                            .font(Theme.listTitle)
                            .foregroundStyle(language.selected ? Theme.font : Theme.fontQuiet)
                            .padding(.horizontal, SwiftlyTokens.Spacing.md).padding(.vertical, SwiftlyTokens.Spacing.xs)
                            .background(language.selected ? SwiftlyPending.chipSelectedOnPicture.color : .clear, in: Capsule())
                    }
                    .buttonStyle(Theme.PressButton())
                    .accessibilityAddTraits(language.selected ? .isSelected : [])
                }
            }
            .padding(.horizontal, PlayerMetric.inset)
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    switch part.phase {
                    case .idle, .loading:
                        SwiftlySpinner(color: .white).frame(maxWidth: .infinity).padding(.top, SwiftlyTokens.Spacing.xl)
                    case .results, .downloading:
                        ForEach(part.rows, id: \.id) { row in
                            Button { vm.send(intent: .download(id: row.id)) } label: {
                                HStack(spacing: SwiftlyTokens.Spacing.railTitle) {
                                    VStack(alignment: .leading, spacing: 0) {
                                        Text(verbatim: row.title).font(Theme.listTitle).foregroundStyle(Theme.font).lineLimit(1)
                                        Text(verbatim: row.sourceLine).font(Theme.small).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                                        if !row.metaLine.isEmpty {
                                            Text(verbatim: row.metaLine).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).lineLimit(1)
                                        }
                                    }
                                    Spacer(minLength: 0)
                                    SwiftlySpinner(color: .white).opacity(row.busy ? 1 : 0)
                                }
                                .padding(.horizontal, PlayerMetric.inset).padding(.vertical, SwiftlyTokens.Spacing.sm)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(Theme.PressRow())
                            .disabled(part.phase == .downloading)
                        }
                    case .empty, .noProvider, .failed, .done:
                        Text(verbatim: part.message ?? "")
                            .font(Theme.listTitle).foregroundStyle(Theme.fontQuiet)
                            .padding(.horizontal, PlayerMetric.inset).padding(.top, SwiftlyTokens.Spacing.lg)
                    }
                }
            }
        }
        .padding(.top, mass.top + mass.button)
        .padding(.horizontal, mass.page)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        #if DEBUG
        // The live run presses the first row on its own cue: the core has nothing new to say after the results, so the
        // pick cannot wait for a change of the part.
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.pickSearchRow)) { _ in
            if part.phase == .results, let first = part.rows.first { vm.send(intent: .download(id: first.id)) }
        }
        #endif
        .task {
            vm.send(intent: .search(language: nil))
            part = vm.part()
            var seen = part.version
            while !Task.isCancelled {
                _ = try? await vm.changed(seen: seen)
                part = vm.part()
                seen = part.version
                #if DEBUG
                LiveRun.searchSnapshot = (String(describing: part.phase), part.rows.map(\.title), part.message ?? "")
                #endif
                if part.phase == .done, !reported { reported = true; added(part.selectedTrack.map(Int.init)) }
            }
        }
    }
}

// MARK: - Settings

struct SettingLayer: View {
    let surface: VLCPlayerView?
    let mass: PlayerMetric
    /// The core's timer; a row only sends the choice.
    let sleepMinutes: Int?
    /// The core's deadline (a point in time); the label under the choices only displays it.
    var sleepDeadlineMs: Int64? = nil
    let onSleep: (Int?) -> Void
    /// Only when playing from the server; a downloaded file has no choice.
    let quality: QualitySelection?
    /// Only in a group: who is in it, and the way out.
    var gemeinsam: SharedModel? = nil
    var groupLeave: () -> Void = {}
    /// "Problem melden" (Seerr), only when the account may report; the player opens the report sheet.
    var report: (() -> Void)? = nil
    let close: () -> Void

    @AppStorage("technikschild") private var techBadge = false
    @State private var pictureMode = PictureModeStore.load()

    var body: some View {
        ZStack(alignment: .top) {
            LayersReason()
            ColumnsRail(mass: mass) {
                // **Together first** (design A, step 5): who is in it, and the exit below.
                // The names do nothing.
                if let gemeinsam, let group = gemeinsam.group {
                    SelectionColumn(title: "Gemeinsam · \(group.name)", mass: mass) {
                        ForEach(Array(gemeinsam.participants.enumerated()), id: \.offset) { pair in
                            participantRow(name: pair.element, mass: mass)
                        }
                        Button(action: groupLeave) {
                            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                                Image(icon: "rectangle.portrait.and.arrow.right", size: 14)
                                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelActionSmall))
                                    .frame(width: 18)
                                Text("Gruppe verlassen")
                            }
                            .font(Theme.listTitle)
                            .foregroundStyle(Theme.accent)
                            .padding(.horizontal, PlayerMetric.inset)
                            .padding(.vertical, SwiftlyTokens.Spacing.sm)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(Theme.PressRow())
                        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous))
                    }
                }
                // **Three picture formats**: the whole picture, zoomed onto the real picture (burnt-in bars cut
                // away) and fill-screen (also via two-finger gesture); a stretched picture does not exist.
                SpeedColumn(surface: surface, mass: mass)
                SelectionColumn(title: "Bild", mass: mass) {
                    layersRow(text: String(localized: "Original"), selected: pictureMode == .original, mass: mass) {
                        pictureMode = .original
                        PictureModeStore.save(.original)
                        surface?.pictureFormat(.original)
                    }
                    layersRow(text: String(localized: "Zoomen"), selected: pictureMode == .zoom, mass: mass) {
                        pictureMode = .zoom
                        PictureModeStore.save(.zoom)
                        surface?.pictureFormat(.zoom)
                    }
                    layersRow(text: String(localized: "Füllen"), selected: pictureMode == .fill, mass: mass) {
                        pictureMode = .fill
                        PictureModeStore.save(.fill)
                        surface?.pictureFormat(.fill)
                    }
                }
                SelectionColumn(title: "Schlafzeit", mass: mass) {
                    SleepRemainingLabel(deadlineMs: sleepDeadlineMs)
                    layersRow(text: String(localized: "Aus"), selected: sleepMinutes == nil, mass: mass) {
                        onSleep(nil)
                    }
                    ForEach(SleepTimes.values, id: \.self) { minutes in
                        layersRow(text: String(localized: "\(minutes) Min."),
                                  selected: sleepMinutes == minutes, mass: mass) {
                            onSleep(minutes)
                        }
                    }
                }
                SelectionColumn(title: "Technikschild", mass: mass) {
                    layersRow(text: String(localized: "Aus"), selected: !techBadge, mass: mass) {
                        techBadge = false
                    }
                    layersRow(text: String(localized: "An"), selected: techBadge, mass: mass) {
                        techBadge = true
                    }
                }
                // **A problem with this film or episode** goes to the people who run the server. The place
                // (season, episode, the position now) is filled in by the player.
                if let report {
                    SelectionColumn(title: "Problem", mass: mass) {
                        layersRow(text: String(localized: "Problem melden"), selected: false, mass: mass, action: report)
                    }
                }
                // **Quality: Direct Play or a cap.** A cap means the server may convert;
                // Direct Play is then off. It applies like the setting in the app and
                // reloads the film at the same position.
                if let quality {
                    SelectionColumn(title: "Qualität", mass: mass) {
                        layersRow(text: String(localized: "Direct Play"),
                                    selected: quality.directPlay, mass: mass) {
                            quality.select(nil)
                        }
                        ForEach(Bitrate.levels) { rung in
                            layersRow(text: Bitrate.text(rung.value),
                                        selected: !quality.directPlay && quality.limit == rung.value,
                                        mass: mass) {
                                quality.select(rung.value)
                            }
                        }
                    }
                }
            }
            LayersHeader(mass: mass, close: close) { EmptyView() }
        }
        // Top like the player's header: across to the edge in landscape, under
        // the island in portrait (`Playermass.topSkip`).
        .ignoresSafeArea(edges: mass.topSkip)
        .accessibilityAction(.escape, close)
    }
}

// MARK: - Episodes

/// The series' episodes: the same rows as on the series page.
///
/// The title sits exactly where it sat in the player; in place of the meta
/// line is the series page's season picker.
struct EpisodesLayer: View {
    let model: AppModel
    /// The current episode.
    let item: Item
    let title: String
    let mass: PlayerMetric
    let close: () -> Void
    let start: (Item) -> Void

    let picker: SeasonPicker
    /// The core's season button (its value is the open season); `nil` without the core: the old list shows.
    var seasonButton: PlayerMenuValueRow?
    @Binding var anchors: PlayerMenuAnchors
    var openSeasons: () -> Void = {}
    /// The panel's tabs (design: Folgen | Kapitel; a film has only Kapitel) and the chapter strip's data.
    var tabs: [PlayerMenuPanelTab] = [.episodes]
    var chapters: PlayerChapters?
    var chapterPreview: (Double, PlayerPreview?) -> CGImage? = { _, _ in nil }
    var jumpToChapter: (Int) -> Void = { _ in }
    /// Design option C: the panel as a 372 x 321 box under the Folgen button (like the other menus) instead of the full layer.
    var boxed = false
    /// The panel as the content of the player's glass sheet (v2): its own header row (tabs, season button) over one strip of tiles.
    var sheet = false
    /// Where the running episode stands (seconds): its card's progress and "Noch … Min." follow the picture, not the server's
    /// last report.
    var position: Double? = nil
    @Environment(\.swiftlyMenuMaxHeight) private var menuMaxHeight
    @Environment(\.swiftlyMenuBottomInset) private var menuBottomInset
    @Environment(\.swiftlyMenuBleed) private var menuBleed
    @Environment(\.swiftlySheetCentred) private var sheetCentred
    @State private var tab: PlayerMenuPanelTab
    @Namespace private var tabLine
    private var seasons: [Item] { get { picker.seasons } nonmutating set { picker.seasons = newValue } }
    private var selectedSeason: Item? { get { picker.selected } nonmutating set { picker.selected = newValue } }
    @State private var episodes: [Item] = []
    @State private var seasonListOpen = false

    /// **The list is already there on opening.** What the store has (the
    /// player preloads it at start with `preload`) is in the states before
    /// the first frame; otherwise the episodes would pop in only after the
    /// fade-in.
    init(model: AppModel, item: Item, title: String, mass: PlayerMetric, picker: SeasonPicker,
         seasonButton: PlayerMenuValueRow?, anchors: Binding<PlayerMenuAnchors>, openSeasons: @escaping () -> Void,
         tabs: [PlayerMenuPanelTab] = [.episodes], startTab: PlayerMenuPanelTab = .episodes, chapters: PlayerChapters? = nil,
         chapterPreview: @escaping (Double, PlayerPreview?) -> CGImage? = { _, _ in nil },
         jumpToChapter: @escaping (Int) -> Void = { _ in }, boxed: Bool = false, sheet: Bool = false, position: Double? = nil,
         close: @escaping () -> Void, start: @escaping (Item) -> Void) {
        self.boxed = boxed
        self.sheet = sheet
        self.position = position
        self.tabs = tabs
        self.chapters = chapters
        self.chapterPreview = chapterPreview
        self.jumpToChapter = jumpToChapter
        _tab = State(initialValue: tabs.contains(startTab) ? startTab : (tabs.first ?? .episodes))
        self.picker = picker
        self.seasonButton = seasonButton
        _anchors = anchors
        self.openSeasons = openSeasons
        self.model = model
        self.item = item
        self.title = title
        self.mass = mass
        self.close = close
        self.start = start
        guard let series = item.seriesId,
              let remembered = SeriesCache.shared.state(series, with: model),
              !remembered.seasons.isEmpty else { return }
        // The init runs on every re-evaluation of the parent: a season the viewer already chose must stay.
        picker.adopt(seasons: remembered.seasons, rule: SeasonSelectionRule.choose(from: remembered.seasons, state: item))
        _episodes = State(initialValue: picker.selected.flatMap { remembered.episodes[$0.id] } ?? [])
    }

    /// Seasons and the running season's episodes into the store, called as
    /// soon as the player shows an episode.
    static func preload(model: AppModel, item: Item) async {
        guard let seriesKeyID = item.seriesId, let series = Item.preCommonSeries(toward: item) else { return }
        // **A failed fetch does not go into the store.** `seasons` and `episodes`
        // return `nil` when the server stayed silent. Before, an empty list went
        // into the `SeriesCache` and the next view took it for the truth: a
        // cached network error.
        guard let seasons = await model.seasons(series), !seasons.isEmpty else { return }
        SeriesCache.shared.remember(seriesKeyID) { $0.seasons = seasons }
        guard let season = SeasonSelectionRule.choose(from: seasons, state: item) else { return }
        guard let episodes = await model.episodes(series: seriesKeyID, season: season.id) else { return }
        SeriesCache.shared.remember(seriesKeyID) { $0.episodes[season.id] = episodes }
    }

    private var fullContent: some View {
        ZStack(alignment: .top) {
            LayersReason()
            VStack(alignment: .leading, spacing: 0) {
                LayersHeader(mass: mass, close: close) {
                    // Design (Player-Menüs, runde 2): title, then one row with the tabs and, on the Folgen tab, the season button.
                    VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.railTitle) {
                        // Placeholder: the title itself is in the player (`stateTitle`) and
                        // does not fade along.
                        Text(verbatim: title)
                            .font(.app(size: mass.title, weight: .semibold))
                            .lineLimit(1)
                            .hidden()
                        HStack(alignment: .center, spacing: SwiftlyTokens.Spacing.lg) {
                            panelTabs
                        }
                        if tab == .episodes, seasonButton == nil, !seasons.isEmpty {
                            ExpandList(label: selectedSeason?.name
                                              ?? String(localized: "Staffel"),
                                          entries: seasons,
                                          text: { $0.name },
                                          isSelected: { $0.id == selectedSeason?.id },
                                          select: { season in
                                              selectedSeason = season
                                              Task { await episodesLoad(seasonSwitched: true) }
                                          },
                                          opened: $seasonListOpen,
                                          font: .app(size: mass.meta + 1, weight: .semibold),
                                          height: 28,
                                          // No surface in the player: it sits there in place of the meta line, and
                                          // that carries none.
                                          asField: false)
                        }
                    }
                }
                // The expanded season list lies over the episodes.
                .zIndex(1)

                // The same strip as on Apple TV: landscape tiles side by side, the running
                // episode marked and brought to the middle once the row is there.
                ZStack(alignment: .topLeading) {
                if tab == .chapters {
                    chapterStrip.transition(.opacity)
                } else {
                ScrollViewReader { reader in
                    ScrollView(.horizontal) {
                        LazyHStack(alignment: .bottom, spacing: SwiftlyTokens.Spacing.md) {
                            ForEach(episodes) { episode in
                                Button { if !SwiftlyPressGate.swallowsTap { start(episode) } } label: {
                                    stripTile(episode, ongoing: episode.id == item.id)
                                }
                                .buttonStyle(Theme.PressButton())
                                // Long press: the tile menu, in the player with watch state only
                                // (`TileMenu.inPlayer`).
                                .tileMenu(episode, model: model, landscape: true, inPlayer: true,
                                             afterwards: { await episodesLoad() })
                                .accessibilityAddTraits(episode.id == item.id ? .isSelected : [])
                                .id(episode.id)
                                .transition(.opacity)
                            }
                        }
                        .padding(.horizontal, mass.page)
                    }
                    .scrollIndicators(.hidden)
                    .fixedSize(horizontal: false, vertical: true)
                    // **The running episode in view** once the row is there. On opening it
                    // sits there right away; if the row arrives later (server, season
                    // change), it glides there, and with reduced motion it jumps.
                    .onChange(of: episodes.map(\.id), initial: true) { alt, ids in
                        guard ids.contains(item.id) else { return }
                        if alt == ids || alt.isEmpty || Theme.motionReduced {
                            reader.scrollTo(item.id, anchor: .center)
                        } else {
                            withAnimation(Motion.sheet) {
                                reader.scrollTo(item.id, anchor: .center)
                            }
                        }
                    }
                    .simultaneousGesture(DragGesture(minimumDistance: 8).onChanged { _ in
                        if seasonListOpen { seasonListOpen = false }
                    })
                }
                .transition(.opacity)
                }
                }
                .animation(Theme.toggle, value: tab)
                // Design: the running tile's top sits 36 below the tab row.
                .padding(.top, SwiftlyTokens.Spacing.railGap)

                Spacer(minLength: 0)
            }
            // Tap on the empty ground only closes the season list. The layer closes via the
            // X and the episodes button, like every other player layer.
            .background {
                Color.clear.contentShape(Rectangle())
                    .onTapGesture { if seasonListOpen { seasonListOpen = false } }
            }
        }
    }

    var body: some View {
        Group { if sheet { sheetContent } else if boxed { boxContent } else { fullContent } }
        .ignoresSafeArea(edges: boxed || sheet ? [] : mass.topSkip)
        .environment(\.wide, mass.pad)
        .accessibilityAction(.escape, close)
        .task { await load() }
        #if DEBUG
        // Scenario hook: a tap on the first tile of the strip (what a finger does), logged.
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.openLayer)) { note in
            guard note.object as? String == "tapfirst", let first = episodes.first else { return }
            LiveRun.event(["kind": "strip-tap", "episode": first.id, "season": selectedSeason?.id ?? "", "count": episodes.count])
            start(first)
        }
        #endif
        // A choice from the season box.
        .onChange(of: picker.chosen) { _, id in
            guard picker.takeChoice(id) != nil else { return }
            Task { await episodesLoad(seasonSwitched: true) }
        }
    }

    // MARK: Sheet (player frame A, v2)

    /// **Folgen**: the head holds Folgen | Kapitel as a switch (only where the
    /// title has chapters) and the season button beside it (only with more than one season). The row of cards stands right under
    /// it, every card the same size; the running one first with „Läuft“ and its progress, the one before it cut at the edge so the
    /// row reads as going on to the left. Under each card number and title, then the length or „Noch … Min.“; a watched one
    /// carries the check. Under the row the running episode's description, one quiet paragraph instead of empty glass.
    private var sheetContent: some View {
        VStack(alignment: .leading, spacing: 0) {
            SwiftlyPlayerSheetBar {
                if tabs.count > 1 {
                    SwiftlyPlayerSheetTabs(tabs: tabs.map { SwiftlyPlayerSheetTab(id: "\($0)", label: tabLabel($0)) },
                                           selected: "\(tab)") { id in
                        if let next = tabs.first(where: { "\($0)" == id }) { withAnimation(Motion.select) { tab = next } }
                    }
                } else {
                    Text(verbatim: tabLabel(tab)).partFont(SwiftlyPending.playerSheetTitle).lineLimit(1)
                }
                if tab == .episodes, seasons.count > 1 {
                    SwiftlyPlayerSheetDrop(label: seasonButton?.value.text ?? selectedSeason?.name ?? String(localized: "Staffel"), action: openSeasons)
                        .background { Color.clear.menuAnchor(.seasons, into: $anchors) }
                        .transition(.opacity)
                }
            }
            .padding(.bottom, sheetTight ? 10 : SwiftlyPending.playerSheetHeaderGap)
            ZStack(alignment: .topLeading) {
                if tab == .chapters {
                    sheetStrip(focus: chapters?.rows.first(where: \.current).map { AnyHashable(Int($0.index)) }, count: chapters?.rows.count ?? 0,
                               lines: 1) { width in
                        ForEach(chapters?.rows ?? [], id: \.index) { row in
                            Button { jumpToChapter(Int(row.index)); close() } label: { chapterTile(row, width: width) }
                                .buttonStyle(Theme.PressButton())
                                .accessibilityAddTraits(row.current ? .isSelected : [])
                                .id(Int(row.index))
                        }
                    }
                    .transition(.opacity)
                } else {
                    // The same card as Weiterschauen and every other episode list (`SwiftlyTile`).
                    sheetStrip(focus: episodes.contains(where: { $0.id == item.id }) ? AnyHashable(item.id) : nil, count: episodes.count,
                               lines: 2) { width in
                        ForEach(episodes) { episode in
                            Button { if !SwiftlyPressGate.swallowsTap { start(episode) } } label: {
                                stripTile(episode, ongoing: episode.id == item.id, width: width)
                            }
                            .buttonStyle(Theme.PressButton())
                            .tileMenu(episode, model: model, landscape: true, inPlayer: true, afterwards: { await episodesLoad() })
                            .accessibilityAddTraits(episode.id == item.id ? .isSelected : [])
                            .id(episode.id)
                        }
                    }
                    .transition(.opacity)
                }
            }
            .animation(Theme.toggle, value: tab)
        }
        // The whole panel stands in the room the glass leaves (no scrolling of the sheet).
        .frame(maxWidth: .infinity, minHeight: sheetRoom, maxHeight: sheetRoom, alignment: .topLeading)
    }

    /// The running episode's description under the row, when it is in the open season.
    private var runningOverview: String? {
        guard tab == .episodes, episodes.contains(where: { $0.id == item.id }) else { return nil }
        let text = (episodes.first { $0.id == item.id }?.overview ?? item.overview)?.trimmingCharacters(in: .whitespacesAndNewlines)
        return text?.isEmpty == false ? text : nil
    }

    /// **The row of the sheet, edge to edge, at the top**: the scroll view reaches over the sheet's side margins (`swiftlyMenuBleed`)
    /// and puts them back as content insets, so cards slide to the screen's edge. Every card the same size, as large as the room
    /// leaves after the captions and the description (the Weiterschauen size at most); the running one stands first, the one before
    /// it cut at the left edge.
    private func sheetStrip<Tiles: View>(focus: AnyHashable?, count: Int, lines: Int,
                                         @ViewBuilder tiles: @escaping (CGFloat) -> Tiles) -> some View {
        GeometryReader { room in
            let overview = lines == 2 ? runningOverview : nil
            let base = mass.pad ? Theme.railsLandscapeWidth(wide: true) : CGFloat(260)
            // Picture, the caption's lines and the description must fit under the head.
            let caption = CGFloat(lines == 2 ? 46 : 28)
            let below = overview == nil ? 0 : CGFloat(54)
            let fit = max(120, (room.size.height - caption - below) * 16 / 9)
            let width = min(base, fit)
            VStack(alignment: .leading, spacing: SwiftlyPending.playerStripCaptionGap) {
                ScrollViewReader { reader in
                    ScrollView(.horizontal) {
                        LazyHStack(alignment: .top, spacing: SwiftlyTokens.Spacing.md) { tiles(width) }
                            .scrollTargetLayout()
                    }
                    .contentMargins(.horizontal, menuBleed, for: .scrollContent)
                    .scrollIndicators(.hidden)
                    .scrollClipDisabled()
                    .fixedSize(horizontal: false, vertical: true)
                    .onAppear { if let focus { reader.scrollTo(focus, anchor: Self.firstSpot) } }
                    .onChange(of: count) { _, _ in if let focus { reader.scrollTo(focus, anchor: Self.firstSpot) } }
                }
                .frame(width: room.size.width + 2 * menuBleed, alignment: .topLeading)
                .offset(x: -menuBleed)
                if let overview {
                    Text(verbatim: overview)
                        .partFont(SwiftlyPending.playerSheetRowText)
                        .foregroundStyle(SwiftlyPending.playerSheetDim.color)
                        .lineLimit(2)
                        .frame(maxWidth: 560, alignment: .leading)
                        .transition(.opacity)
                }
            }
            // iPad: the row in the middle of the room under the head, not at its top (`swiftlySheetCentred`).
            .frame(width: room.size.width, height: room.size.height, alignment: sheetCentred ? .leading : .topLeading)
        }
    }

    /// Where the running card lands: first in the row, a little in, so the card before it shows cut at the edge.
    private static let firstSpot = UnitPoint(x: 0.04, y: 0.5)

    /// The height between the sheet's top and the glass's bottom margin.
    private var sheetRoom: CGFloat { max(0, menuMaxHeight - menuBottomInset) }

    /// A sideways phone: the header's gaps shrink so the cards keep a size worth tapping.
    private var sheetTight: Bool { sheetRoom < 330 }

    /// "3. Name" under a tile (v2 `.ep .n`).
    private func sheetEpisodeName(_ episode: Item) -> String {
        guard let number = episode.indexNumber else { return episode.name }
        return "\(number). \(episode.name)"
    }

    private func tabLabel(_ t: PlayerMenuPanelTab) -> String {
        t == .episodes ? String(localized: "Folgen") : String(localized: "Kapitel")
    }

    // MARK: Box (design option C)

    private var boxContent: some View {
        VStack(alignment: .leading, spacing: 0) {
            panelTabs
                .padding(.leading, SwiftlyTokens.Spacing.railTitle)
                .frame(height: SwiftlyPending.panelTabsHeight, alignment: .bottomLeading)
                .padding(.bottom, SwiftlyTokens.Spacing.xs)
            ScrollViewReader { reader in
                ScrollView {
                    LazyVStack(spacing: 0) {
                        if tab == .chapters {
                            ForEach(chapters?.rows ?? [], id: \.index) { row in
                                boxRow(id: Int(row.index), now: row.current,
                                       title: row.title(numberTitle: chapters?.numberTitle ?? "Kapitel %lld"),
                                       line: row.line,
                                       action: { jumpToChapter(Int(row.index)); close() }) {
                                    Group {
                                        if let image = chapterPreview(row.start, row.preview) {
                                            Image(decorative: image, scale: 1).resizable().scaledToFill()
                                        } else { Theme.area }
                                    }
                                    .frame(width: SwiftlyPending.panelStillWidth, height: SwiftlyPending.panelStillHeight)
                                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                                }
                            }
                        } else {
                            ForEach(episodes) { episode in
                                boxRow(id: episode.id, now: episode.id == item.id, title: episode.stripHeaderLine,
                                       line: episode.stripDurationLine, action: { start(episode) }) {
                                    Picture(url: model.imageURL(for: episode, maxHeight: 360)
                                                   ?? model.landscapeImageURL(for: episode, width: 640),
                                            width: 100, height: 56, corner: 8,
                                            progress: episode.isWatched ? nil : episode.watchedShare) { Theme.area }
                                }
                            }
                        }
                    }
                    .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                    .padding(.bottom, SwiftlyTokens.Spacing.page)
                }
                .scrollIndicators(.hidden)
                .onChange(of: episodes.map(\.id), initial: true) { _, ids in
                    if tab == .episodes, ids.contains(item.id) { reader.scrollTo(item.id, anchor: .center) }
                }
                .onAppear {
                    if tab == .chapters, let now = chapters?.rows.first(where: \.current) { reader.scrollTo(Int(now.index), anchor: .center) }
                }
            }
            .mask(LinearGradient(stops: [.init(color: .black, location: 0.86), .init(color: .clear, location: 1)],
                                 startPoint: .top, endPoint: .bottom))
            .animation(Theme.toggle, value: tab)
        }
        // The surface, edge and shadow are the menu box's (`SwiftlyMenuBox`): this is only what lies inside it.
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .frame(height: min(SwiftlyMenuMetric.folgenHeight, menuMaxHeight))
    }

    private func boxRow<Still: View, ID: Hashable>(id: ID, now: Bool, title: String, line: String?, action: @escaping () -> Void,
                                                   @ViewBuilder still: () -> Still) -> some View {
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                still().frame(width: SwiftlyPending.panelStillWidth, height: SwiftlyPending.panelStillHeight)
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: title).font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelGroup)).foregroundStyle(Theme.font)
                        .lineLimit(2).multilineTextAlignment(.leading)
                    if let line, !line.isEmpty {
                        Text(verbatim: line).font(.swiftlyFixed(SwiftlyTokens.TypeScale.captionSmall)).foregroundStyle(now ? Theme.accent : Theme.fontVeryQuiet).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(SwiftlyTokens.Spacing.sm)
            .background(now ? Theme.selected : .clear, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.control, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityAddTraits(now ? .isSelected : [])
        .id(id)
    }

    /// Tabs "Folgen | Kapitel": 15 semibold, the open one white with a 2 pt line under it that glides to the other tab
    /// (smooth 0.25), the other grey; 20 between the tabs, 5 between label and line.
    private var panelTabs: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.page) {
            ForEach(tabs, id: \.self) { t in
                let on = t == tab
                Button {
                    // The first tab IS the season button: it opens the season list; from another tab it first comes back.
                    if t == .episodes, seasonButton != nil, !seasons.isEmpty, on { openSeasons(); return }
                    guard !on else { return }
                    withAnimation(Motion.select) { tab = t }
                } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.xs) {
                        if t == .episodes, let seasonButton {
                            // "Staffel N ⌄" (the open season) in place of the word "Folgen", like the detail page's season picker.
                            Text(verbatim: seasonButton.value.text)
                                .contentTransition(.opacity)
                            Image(icon: "chevron.down", size: 11).font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelIndex))
                        } else {
                            Text(t == .episodes ? LocalizedStringKey("Folgen") : LocalizedStringKey("Kapitel"))
                        }
                    }
                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelButton))
                    .foregroundStyle(on ? Theme.font : Theme.fontVeryQuiet)
                    .padding(.bottom, SwiftlyTokens.Spacing.sm)
                    .overlay(alignment: .bottom) {
                        if on { Theme.font.frame(height: SwiftlyPending.panelTabLine).matchedGeometryEffect(id: "tabline", in: tabLine) }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
                .background { if t == .episodes { Color.clear.menuAnchor(.seasons, into: $anchors) } }
                .animation(Theme.toggle, value: t == .episodes ? seasonButton?.value.text : nil)
                .accessibilityAddTraits(on ? .isSelected : [])
                .accessibilityValue(Text(verbatim: t == .episodes ? (seasonButton?.value.text ?? "") : ""))
            }
        }
    }

    /// One tile of the panel's strip outside the sheet: still 200 x 112 (pad: the rail's landscape width), every card the same size.
    private func stripWidth(_ ongoing: Bool) -> CGFloat {
        mass.pad ? Theme.railsLandscapeWidth(wide: true) : 200
    }

    /// One episode: still with progress and watched mark, "3. Title", then the length or "Noch … Min.". The running one carries
    /// „Läuft“ and a ring; every card has the same size. Texts from `Item`, shared with the other episode lists.
    private func stripTile(_ episode: Item, ongoing: Bool, width: CGFloat? = nil) -> some View {
        // The running card is the larger one.
        let tileWidth: CGFloat = (width ?? stripWidth(false)) * (ongoing ? 1.16 : 1)
        let tileSize: SwiftlyTileSize = mass.pad ? .pad : .phone
        let picture: URL? = model.imageURL(for: episode, maxHeight: 360) ?? model.landscapeImageURL(for: episode, width: 640)
        // The running one follows the picture; the rest what the server knows. A full bar and a check would say the same twice.
        let runtime = episode.runtimeSeconds ?? 0
        let share: Double? = ongoing ? position.flatMap { runtime > 0 ? $0 / runtime : nil }
                                     : (episode.isWatched ? nil : episode.watchedShare)
        let header = sheetEpisodeName(episode)
        let minutes = DisplayRules.runtimeMinutes(seconds: episode.runtimeSeconds).map { String(localized: "\($0) Min.") }
        let line: String? = ongoing ? (position.flatMap { episode.remainingTimeText(at: $0) } ?? minutes)
                                    : (episode.isWatched ? minutes : (episode.remainingTimeText ?? minutes))
        let spokenValue: String = [ongoing ? String(localized: "Läuft") : nil, line, episode.tileState]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")
        return SwiftlyTile(mode: .landscape, size: tileSize, url: picture,
                    symbolText: episode.tileCharacter, title: header, subtitle: line,
                    progress: share, watched: episode.isWatched,
                    width: tileWidth,
                    accessibilityLabel: header, accessibilityValue: spokenValue)
            .overlay(alignment: .topLeading) {
                if ongoing { runningMark(width: tileWidth) }
            }
    }

    /// „Läuft“ on the running card: the mark at its top left and a ring around its picture, in the accent colour.
    private func runningMark(width: CGFloat) -> some View {
        let height = width * 9 / 16
        let shape = RoundedRectangle(cornerRadius: SwiftlyTileMetrics.radius(.landscape, mass.pad ? .pad : .phone, width: width), style: .continuous)
        return ZStack(alignment: .topLeading) {
            shape.strokeBorder(Theme.accent, lineWidth: 2)
                .frame(width: width, height: height)
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                Image(icon: "play.fill", size: 10).font(.system(size: SwiftlyPending.playerTileNowGlyph, weight: .bold))
                Text("Läuft").partFont(SwiftlyPending.playerTileNow)
            }
            .foregroundStyle(SwiftlyPending.playerTileNowInk.color)
            .padding(.horizontal, SwiftlyTokens.Spacing.sm).frame(height: 20)
            .background(Theme.accent, in: Capsule())
            .padding(SwiftlyPending.playerTileNowInset)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    /// One chapter: the trickplay picture (or the quiet surface), its name and start; the running one marked like the episode.
    private func chapterTile(_ row: PlayerChapterRow, width: CGFloat? = nil) -> some View {
        // The running chapter is larger like the running episode (chapters look like episodes).
        let tileWidth: CGFloat = (width ?? stripWidth(false)) * (row.current ? 1.16 : 1)
        return SwiftlyTile(mode: .landscape, size: mass.pad ? .pad : .phone, title: row.title(numberTitle: chapters?.numberTitle ?? "Kapitel %lld"),
                    subtitle: row.startText,
                    width: tileWidth, look: AppTile.look) {
            if let image = chapterPreview(row.start, row.preview) {
                Image(decorative: image, scale: 1).resizable().scaledToFill()
            }
        }
        .overlay(alignment: .topLeading) {
            if row.current { runningMark(width: tileWidth) }
        }
    }

    /// The chapter tiles in the same strip as the episodes: the running chapter larger, bottoms aligned.
    private var chapterStrip: some View {
        let rows = chapters?.rows ?? []
        return ScrollViewReader { reader in
            ScrollView(.horizontal) {
                LazyHStack(alignment: .bottom, spacing: SwiftlyTokens.Spacing.md) {
                    ForEach(rows, id: \.index) { row in
                        Button { jumpToChapter(Int(row.index)); close() } label: {
                            chapterTile(row)
                        }
                        .buttonStyle(Theme.PressButton())
                        .accessibilityAddTraits(row.current ? .isSelected : [])
                        .id(row.index)
                    }
                }
                .padding(.horizontal, mass.page)
            }
            .scrollIndicators(.hidden)
            .fixedSize(horizontal: false, vertical: true)
            .onAppear { if let now = rows.first(where: \.current) { reader.scrollTo(now.index, anchor: .center) } }
        }
    }

    /// First what the series page's store already has, then fresh from the
    /// server.
    private func load() async {
        guard let series = Item.preCommonSeries(toward: item) else { return }
        if let remembered = SeriesCache.shared.state(series.id, with: model), !remembered.seasons.isEmpty {
            seasons = remembered.seasons
            // A season the viewer already chose stays; the rule only picks the first time.
            selectedSeason = remembered.seasons.first(where: { $0.id == selectedSeason?.id })
                ?? SeasonSelectionRule.choose(from: remembered.seasons, state: item)
            if let id = selectedSeason?.id, let list = remembered.episodes[id] { episodes = list }
        }
        // `nil` means disturbed: what the store had stays.
        guard let freshValue = await model.seasons(series), !freshValue.isEmpty else { return }
        seasons = freshValue
        if selectedSeason == nil || !freshValue.contains(where: { $0.id == selectedSeason?.id }) {
            selectedSeason = SeasonSelectionRule.choose(from: freshValue, state: item)
        }
        await episodesLoad()
    }

    /// Cross-fade only on season change; on opening the list is there at once.
    private func episodesLoad(seasonSwitched: Bool = false) async {
        guard let series = item.seriesId else { return }
        let season = selectedSeason?.id
        // Failed means the list stays as it was. Setting it empty would claim
        // the season has no episodes.
        guard let loaded = await model.episodes(series: series, season: season) else { return }
        // Whoever has chosen another season in the meantime gets its episodes.
        guard season == selectedSeason?.id else {
            AppLog.writeOut("[Staffel] episodes of \(season ?? "-") dropped, open is \(selectedSeason?.id ?? "-")")
            return
        }
        AppLog.writeOut("[Staffel] episodes of \(season ?? "-") loaded: \(loaded.count)")
        if seasonSwitched {
            // The new season fades in instead of appearing abruptly. Arriving content
            // fades in over 0.28. Before it was easeOut 0.25: the same
            // intent, a number of its own.
            withAnimation(Theme.reveal) { episodes = loaded }
        } else {
            episodes = loaded
        }
        if let season { SeriesCache.shared.remember(series) { $0.episodes[season] = loaded } }
    }
}

/// The quality choice in the player: Direct Play or a cap in Mbit/s.
/// `select(nil)` means Direct Play.
struct QualitySelection {
    let directPlay: Bool
    let limit: Int
    let select: (Int?) -> Void
}

/// The chapter list: the core's rows (name or "Kapitel n", start, preview tile, running one marked); a tap sends the jump.
struct ChaptersLayer: View {
    let surface: VLCPlayerView?
    let mass: PlayerMetric
    /// The trickplay image for a start and the core's tile; `nil` without trickplay.
    let preview: (Double, PlayerPreview?) -> CGImage?
    let close: () -> Void

    var body: some View {
        let part = surface?.coreChapters
        ZStack(alignment: .top) {
            LayersReason()
            ColumnsRail(mass: mass) {
                SelectionColumn(title: LocalizedStringKey(part?.title ?? "Kapitel"), mass: mass, wide: true) {
                    ForEach(part?.rows ?? [], id: \.index) { row in
                        ChapterListEntry(row: row, numberTitle: part?.numberTitle ?? "Kapitel %lld", mass: mass,
                                       image: preview(row.start, row.preview)) {
                            surface?.coreJump(toChapter: Int(row.index))
                            close()
                        }
                    }
                }
            }
            LayersHeader(mass: mass, close: close) { EmptyView() }
        }
        .ignoresSafeArea(edges: mass.topSkip)
        .accessibilityAction(.escape, close)
    }
}

/// The button around the shared row (`ChapterRowContent`): white on the layer's dark ground.
private struct ChapterListEntry: View {
    let row: PlayerChapterRow
    let numberTitle: String
    let mass: PlayerMetric
    let image: CGImage?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ChapterRowContent(row: row, numberTitle: numberTitle, image: image, look: .phone(pad: mass.pad))
        }
        .buttonStyle(Theme.PressRow())
        .foregroundStyle(.white)
        .accessibilityAddTraits(row.current ? .isSelected : [])
    }
}
