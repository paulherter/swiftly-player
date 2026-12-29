import SwiftlyCore
import SwiftUI
import SwiftlyDesign

// **The two full-screen player menus, built by hand**. The glass, the header with its X and the motion stay
// `SwiftlyPlayerFullMenu`'s; this is only what stands inside. The core gives the data (choices, words, what is chosen, the
// actions); the arrangement is this screen's own: plain lists on the glass, no boxes, a choice is always a row with a check mark.

private enum SheetLook {
    static let columnGap = SwiftlyPending.playerSheetColumnGap
    static let cardGap = CGFloat(20) * SwiftlyPending.sheetTV
    static let row = SwiftlyPending.playerSheetRow
    /// Two columns side by side from this width on; below it (portrait) one under the other.
    static let twoColumns = CGFloat(560)
    /// A caption over a list: its text line and the gap under it.
    static let captionHeight = CGFloat(16) * SwiftlyPending.sheetTV
    static let captionGap = CGFloat(6) * SwiftlyPending.sheetTV
    /// A list of the menus (the settings list, a column of choices): never wider than this (own lists, not stretched).
    static let listWidth = CGFloat(340) * SwiftlyPending.sheetTV
    /// The text's inset in a row, and the corner of a lit row.
    static let rowPad = CGFloat(14) * SwiftlyPending.sheetTV
    static let rowRadius = CGFloat(12) * SwiftlyPending.sheetTV
    static let rowMetrics = SwiftlyPlayerSheetListRow.Metrics(pad: rowPad, height: row, radius: rowRadius)
}


// MARK: - Einstellungen

/// "Einstellungen": on the left a calm list that reads what is set
/// (Geschwindigkeit Normal, Bild Original, …), on the right only the choices of the row that was tapped, each a row with a check
/// mark, like Untertitel & Ton. The first row is picked when the menu opens (Geschwindigkeit; Schlafzeit for a channel). Below the list Gemeinsam schauen, and Problem
/// melden small and quiet. The rows, their order, words and values are the core's (`menus.options`); nothing is listed here.
struct PlayerSettingsContent: View {
    let menus: PlayerMenus
    let canReport: Bool
    /// The session whose Back this sheet answers first while its choices hold the focus (Apple TV).
    var session: PlayerMenuSession? = nil
    let press: (PlayerMenuAction) -> Void
    /// The row the person picked; `nil` until then.
    @State private var chosen: PlayerMenuLevel?
    /// The row whose choices stand on the right: the picked one, else the first the core lists (a channel has no speed row).
    private var picked: PlayerMenuLevel {
        get { chosen ?? rows.picks.first?.level ?? .speed }
        nonmutating set { chosen = newValue }
    }
    #if os(tvOS)
    /// Apple TV, as the settings page: Select on a left row moves the focus into its choices on the right and the left side
    /// steps back (dimmed, blurred, no focus) until Back returns to it.
    @State private var inChoices = false
    @FocusState private var tvFocus: String?
    #endif
    @Environment(\.swiftlyMenuMaxHeight) private var maxHeight
    @Environment(\.swiftlySheetCentred) private var centred
    @Environment(\.swiftlyMenuBottomInset) private var bottomInset
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// The levels whose choices open on the right; every other row opens its page or runs its action.
    private static let picks: Set<PlayerMenuLevel> = [.speed, .sleep, .picture, .quality]

    private struct Row: Identifiable {
        let id: String
        let label: String
        let value: String?
        let symbol: String
        let action: PlayerMenuAction
        var level: PlayerMenuLevel? {
            if case let .open(level) = action, PlayerSettingsContent.picks.contains(level) { return level }
            return nil
        }
    }

    private static func symbol(_ level: PlayerMenuLevel) -> String {
        switch level {
        case .speed: "speedometer"
        case .picture: "arrow.up.left.and.arrow.down.right"
        case .sleep: "moon"
        case .quality: "chart.bar"
        default: "slider.horizontal.3"
        }
    }

    /// The core's rows: the four with choices first (in the core's order), then the rest (Gemeinsam schauen).
    private var rows: (picks: [Row], rest: [Row]) {
        var picks: [Row] = [], rest: [Row] = []
        for (i, row) in menus.options.rows.enumerated() {
            if case let .open(level) = row.action, Self.picks.contains(level) {
                picks.append(Row(id: "r\(i)", label: row.title.text, value: row.value.text, symbol: Self.symbol(level), action: row.action))
            } else {
                let together: Bool = { switch row.action { case .startTogether, .open(.together): true; default: false } }()
                rest.append(Row(id: "r\(i)", label: row.title.text, value: together ? nil : row.value.text,
                                symbol: together ? "person.2" : "slider.horizontal.3", action: row.action))
            }
        }
        return (picks, rest)
    }

    private var report: PlayerMenuAction? {
        guard canReport else { return nil }
        return menus.options.footer.first { if case .reportProblem = $0.action { true } else { false } }?.action
    }

    private var reportTitle: String {
        menus.options.footer.first { if case .reportProblem = $0.action { true } else { false } }?.title.text ?? ""
    }

    /// The choices of the picked row, each with its detail (the core's: "Direct Play" under Original).
    private var choices: [PlayerMenuChoice] {
        switch picked {
        case .speed: return menus.speed.choices
        case .picture: return menus.picture.choices
        case .sleep:
            // Aus, a handful of minutes (and the chosen one), the end of the episode.
            let page = menus.sleep
            var out: [PlayerMenuChoice] = []
            if let off = page.choices.first { out.append(off) }
            out += page.minutes.filter { PlayerMenuSpecs.sleepShown.contains(PlayerMenuSpecs.minutes($0.label)) || $0.selected }
            if page.choices.count > 1 { out.append(page.choices[1]) }
            return out
        case .quality:
            let q = menus.quality
            guard q.offered else { return [q.original] }
            return [q.original] + q.bitrates.filter { PlayerMenuSpecs.bitrateShown.contains(PlayerMenuSpecs.minutes($0.label)) || $0.selected }
        default: return []
        }
    }

    /// A choice's words: the minutes as "30 Min." / "1 Std.", a bitrate with its unit.
    private func label(_ choice: PlayerMenuChoice) -> String {
        switch picked {
        case .sleep:
            return PlayerMenuSpecs.minutes(choice.label) > 0 ? PlayerMenuSpecs.minuteLabel(choice.label) : choice.label.text
        case .quality:
            if let n = Int64(PlayerMenuSpecs.number(choice.label)) { return PlayerMenuWords.count(key: "%lld Mbit/s", count: n).text }
            return choice.label.text
        default: return choice.label.text
        }
    }

    private var zoomChosen: Bool {
        menus.picture.choices.contains { choice in
            if choice.selected, case .player(.picture(.zoom)) = choice.action { return true }
            return false
        }
    }

    private var room: CGFloat { max(0, maxHeight - bottomInset) }

    var body: some View {
        let (picks, rest) = rows
        GeometryReader { box in
            let wide = box.size.width >= SheetLook.twoColumns
            let layout = wide ? AnyLayout(HStackLayout(alignment: .top, spacing: SheetLook.columnGap))
                              : AnyLayout(VStackLayout(alignment: .leading, spacing: SheetLook.cardGap))
            ScrollView {
                layout {
                    // Centred in the sheet: the room a wide screen adds is shared by both sides.
                    if wide { Spacer(minLength: 0) }
                    list(picks: picks, rest: rest)
                        .frame(maxWidth: wide ? SheetLook.listWidth : .infinity, alignment: .topLeading)
                        .modifier(StepsBack(on: steppedBack))
                        #if os(tvOS)
                        // Right on a row with choices goes into them, like Select.
                        .onMoveCommand { direction in
                            guard direction == .right, !inChoices, let id = tvFocus,
                                  rows.picks.contains(where: { $0.id == id }) else { return }
                            enterChoices()
                        }
                        #endif
                    choiceList
                        .frame(maxWidth: wide ? SheetLook.listWidth : .infinity, alignment: .topLeading)
                    if wide { Spacer(minLength: 0) }
                }
                .padding(.bottom, SheetLook.cardGap)
                // iPad: the block in the middle of the glass, not at its top (see `swiftlySheetCentred`).
                .frame(minHeight: centred ? box.size.height : nil, alignment: .center)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.hidden)
        }
        .frame(height: room)
        #if os(tvOS)
        // Back in the choices goes back to the row they belong to; on the left it closes the sheet. The player catches
        // Back first, so it asks this through the session.
        .onAppear { session?.innerBack = { [self] in guard inChoices else { return false }; leaveChoices(); return true } }
        .onChange(of: inChoices) { _, _ in session?.innerBack = { [self] in guard inChoices else { return false }; leaveChoices(); return true } }
        .onDisappear { session?.innerBack = nil }
        // **The right side shows what the focused row holds before any press**. It switches at once, without a fade.
        .onChange(of: tvFocus) { _, id in
            guard !inChoices, let id, let level = rows.picks.first(where: { $0.id == id })?.level, level != picked else { return }
            var quiet = Transaction(); quiet.disablesAnimations = true
            withTransaction(quiet) { picked = level }
        }
        #endif
    }

    private var steppedBack: Bool {
        #if os(tvOS)
        inChoices
        #else
        false
        #endif
    }

    #if os(tvOS)
    private func enterChoices() {
        inChoices = true
        let index = choices.firstIndex { $0.selected } ?? 0
        Task { @MainActor in tvFocus = "c\(index)" }
    }

    private func leaveChoices() {
        inChoices = false
        let id = rows.picks.first { $0.level == picked }?.id
        Task { @MainActor in tvFocus = id }
    }
    #endif

    /// The rows that read the state, then Gemeinsam schauen, then Problem melden, quiet.
    private func list(picks: [Row], rest: [Row]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(picks) { row in
                SwiftlyPlayerSheetListRow(.pick(symbol: row.symbol, value: row.value, opens: false), label: row.label, on: row.level == picked, metrics: SheetLook.rowMetrics) {
                    if let level = row.level { withAnimation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion)) { picked = level } }
                    #if os(tvOS)
                    enterChoices()
                    #endif
                }
                #if os(tvOS)
                .focused($tvFocus, equals: row.id)
                #endif
            }
            if !rest.isEmpty || report != nil {
                SwiftlyHairline(inset: SheetLook.rowPad).padding(.trailing, SheetLook.rowPad).padding(.vertical, SwiftlyPending.playerSheetLineGap)
            }
            ForEach(rest) { row in
                SwiftlyPlayerSheetListRow(.pick(symbol: row.symbol, value: row.value, opens: true), label: row.label, on: false, metrics: SheetLook.rowMetrics) { press(row.action) }
            }
            if let report {
                SwiftlyPlayerSheetListRow(.quiet(symbol: "exclamationmark.triangle"), label: reportTitle, on: false, metrics: SheetLook.rowMetrics) { press(report) }
            }
        }
    }

    /// The picked row's choices, each a row with a check mark; the zoom's hint under the picture's.
    private var choiceList: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(choices.enumerated()), id: \.offset) { index, choice in
                SwiftlyPlayerSheetListRow(.choice(detail: choice.detail?.text), label: label(choice), on: choice.selected, metrics: SheetLook.rowMetrics) { press(choice.action) }
                    #if os(tvOS)
                    .focused($tvFocus, equals: "c\(index)")
                    // The choices take focus only from their row (Select there), as on the settings page.
                    .disabled(!inChoices)
                    #endif
            }
            if picked == .picture, zoomChosen {
                Text("Zoomen füllt oben und unten, rechts und links bleibt Rand.")
                    .partFont(SwiftlyPending.playerSheetHint)
                    .foregroundStyle(SwiftlyPending.playerSheetDim.color)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, SheetLook.rowPad)
                    .padding(.top, SwiftlyTokens.Spacing.sm)
            }
        }
        .id(picked)
        .transition(.opacity)
    }
}

// MARK: - Untertitel & Ton

/// "Untertitel & Ton" (approved): Ton and Untertitel as two plain lists side by side, no boxes; each list takes the
/// whole height and only the lists scroll. The tools stand as one row at the bottom, always in the same place: Zeit anpassen
/// (once, with Untertitel and Ton inside), Aussehen, Untertitel suchen.
struct PlayerTracksContent: View {
    let page: PlayerMenuTracksPage
    let pictureShown: () -> Bool
    let press: (PlayerMenuAction) -> Void
    /// A film without sound: its list stays empty, so "Spuren werden geladen …" would stand for ever.
    @State private var silent = false
    @Environment(\.swiftlySheetCentred) private var centred
    @Environment(\.swiftlyMenuMaxHeight) private var maxHeight
    @Environment(\.swiftlyMenuBottomInset) private var bottomInset
    @Environment(\.swiftlyMenuBleed) private var bleed
    @Environment(\.swiftlyMenuLook) private var look

    private func label(_ row: PlayerMenuTrackChoice) -> String {
        row.labelIsKey ? PlayerMenuWords.key(key: row.label).text : row.label
    }

    private var room: CGFloat { max(0, maxHeight - bottomInset) }

    var body: some View {
        VStack(alignment: .leading, spacing: SheetLook.cardGap - 6) {
            HStack(alignment: .top, spacing: SheetLook.columnGap) {
                Spacer(minLength: 0)
                column(page.audio, tallest: tallest)
                column(page.subtitles, tallest: tallest)
                Spacer(minLength: 0)
            }
            // iPad: the lists in the middle of the room above the tools, not at its top (`swiftlySheetCentred`).
            .frame(maxHeight: .infinity, alignment: centred ? .center : .top)
            tools
        }
        .frame(height: room, alignment: .top)
    }

    /// One list: its caption, the tracks as rows with a check mark; a long list scrolls under the caption.
    /// The taller list's height (caption and rows, at most the room): both columns reach it on Apple TV.
    private var tallest: CGFloat {
        let rows = CGFloat(max(page.audio.rows.count, page.subtitles.rows.count, 1))
        return min(SheetLook.captionHeight + SheetLook.captionGap + rows * SheetLook.row, room)
    }

    private func column(_ tab: PlayerMenuTrackTabPage, tallest: CGFloat) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(verbatim: tab.title.text).textCase(.uppercase)
                .partFont(SwiftlyPending.playerSheetLabel)
                .foregroundStyle(SwiftlyPending.playerSheetCaption.color)
                .lineLimit(1)
                .frame(height: SheetLook.captionHeight)
                .padding(.horizontal, SheetLook.rowPad)
                .padding(.bottom, SheetLook.captionGap)
            if tab.rows.isEmpty {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    SwiftlySpinner(color: SwiftlyPending.playerSheetDim.color)
                        .frame(width: SwiftlyPending.playerSheetCheckColumn)
                        .opacity(silent ? 0 : 1)
                    Text(silent ? "Kein Ton" : "Spuren werden geladen …").partFont(SwiftlyPending.playerSheetRowText)
                        .foregroundStyle(SwiftlyPending.playerSheetDim.color)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, SheetLook.rowPad)
                .frame(height: SheetLook.row)
                .task {
                    // The tracks come with the picture; two seconds more are room for a slow answer.
                    while !pictureShown() { do { try await Task.sleep(for: .milliseconds(500)) } catch { return } }
                    do { try await Task.sleep(for: .seconds(2)) } catch { return }
                    silent = true
                }
            } else {
                ScrollView {
                    VStack(spacing: 0) {
                        ForEach(Array(tab.rows.enumerated()), id: \.offset) { _, row in
                            SwiftlyPlayerSheetListRow(.choice(detail: nil), label: label(row), on: row.selected, metrics: SheetLook.rowMetrics) { press(row.action) }
                        }
                    }
                }
                .scrollBounceBehavior(.basedOnSize)
                .scrollIndicators(.hidden)
                // Centred: only as tall as its rows, so the pair can sit in the middle; a longer list still scrolls.
                .frame(maxHeight: centred ? CGFloat(tab.rows.count) * SheetLook.row : nil)
            }
        }
        #if os(tvOS)
        // A column is one focus section as tall as the longer list: Left from any row of the long list lands in the short
        // one beside it (a section only as tall as its own rows lay outside the beam of a lower row).
        .frame(minHeight: tallest, alignment: .top)
        .focusSection()
        #endif
        .frame(maxWidth: SheetLook.listWidth, alignment: .topLeading)
    }

    /// Zeit anpassen, Aussehen, Untertitel suchen: the player's glass pills in one row at the foot.
    private var tools: some View {
        ScrollView(.horizontal) {
            HStack(spacing: SwiftlyPending.playerControlGap) {
                pill("clock", page.subtitleTime.title.text, page.subtitleTime.action)
                pill("textformat.size", page.look.title.text, page.look.action)
                // The core offers the search only where the player has one (not on Apple TV).
                if let search = page.subtitles.search {
                    pill("magnifyingglass", String(localized: "Untertitel suchen"), search)
                }
            }
        }
        .contentMargins(.horizontal, bleed, for: .scrollContent)
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .padding(.horizontal, -bleed)
    }

    private func pill(_ symbol: String, _ title: String, _ action: PlayerMenuAction) -> some View {
        SwiftlyPlayerPill(symbol: symbol, title: Text(verbatim: title), icon: { look.icon($0, $1) }) { press(action) }
            .accessibilityLabel(Text(verbatim: title))
    }
}

/// The side that steps back while the other holds the focus (Apple TV's player settings): quiet, softened, out of reach.
private struct StepsBack: ViewModifier {
    let on: Bool
    func body(content: Content) -> some View {
        content
            .opacity(on ? 0.4 : 1)
            .blur(radius: on ? 6 : 0)
            .disabled(on)
            .animation(SwiftlyMotion.select, value: on)
    }
}
