import JellyfinKit
import SwiftUI
import enum SwiftlyCore.HomeRowOrder
import SwiftlyDesign

/// **Profile -> Appearance.** How things look and what is on the home page, on one
/// page, next to "Playback".
///
/// **Apple's list for reordering, not our own.** The first attempt dragged rows
/// itself after a long press, which worked only sometimes. The list in edit mode
/// brings the handles known from the system apps, and they work every time. Tinted
/// like our cards.
struct PresentationView: View {
    let model: AppModel
    /// R5 splits the old Darstellung page: Startseite (rows, genres) and Kacheln und Listen (next up, library, looks).
    enum Page { case start, tiles }
    var page: Page = .start

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    /// The Mac's settings window: one column.
    @Environment(\.settingsWindow) private var settingsWindow
    /// "Winter jetzt" (test builds): mirrors `LookClock.winterOverride`, so the row redraws.
    @State private var winterNow = LookClock.winterOverride
    @State private var genreSelection = false
    @State private var librarySelection = false
    @State private var libraryToggles = false
    /// The Ausblenden nach picker: the standard bottom sheet, like every touch settings choice
    /// (a SwiftUI `Menu` in a settings row opens a glass menu, which is a bug here).
    @State private var daysOpen = false
    private let feed = SettingsRowsFeed.shared
    /// The Seerr sections of the Startseite list: the same keys the core and the Start page read.
    @AppStorage(SeerrArrival.hintKey) private var arrivalOn = true
    @AppStorage(SeerrArrival.requestsKey) private var requestsOn = false

    var body: some View {
        ZStack(alignment: .top) {
            // The same ground as every other page. It was briefly its own (`gruppengrund`)
            // because pure black under a card was the whole distance at once; since the ground
            // is #101010 the jump is a fifth of that and needs no exception.
            PageGround()
            // **Two columns when wide**, like Settings and Playback: on the left what the page
            // shows at all, on the right the genres. A narrow list in a wide window was the
            // only page that did not.
            Group {
                if wide, !settingsWindow {
                    if page == .start {
                        // Two columns only where each one has room for its rows: in the iPad's profile split this page
                        // stands in a column of about 580 pt, and there "Weiterschauen" broke as "Weiterschaue / n" next to
                        // its switch. Narrower than 640 pt it is the phone's single list.
                        ViewThatFits(in: .horizontal) {
                            HStack(alignment: .top, spacing: 0) { list { rails }; list { genres } }
                                .frame(minWidth: 640)
                            list { rails; genres }
                        }
                    } else {
                        cards { tiles }
                    }
                } else if page == .start {
                    list { rails; genres }
                } else {
                    cards { tiles }
                }
            }
            .fadingUnderSubpageHeader(title: page == .start ? String(localized: "Startseite")
                                                             : String(localized: "Aussehen")) { back() }
            daysSheet
        }
        .tint(Theme.accent)
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        .navigationDestination(isPresented: $genreSelection) { GenreSelectionView(model: model) }
        .navigationDestination(isPresented: $librarySelection) { LibrarySelectionView(model: model) }
        .navigationDestination(isPresented: $libraryToggles) { LibraryTogglesView(model: model) }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
    }

    /// Apple's list, framed like our cards: the same margin as every other page, the headings in our size. Grouped, not
    /// inset grouped: that style rounds its groups with the system's own radius, here the rows draw the card's (`CardEnds`).
    private func list<ContentBody: View>(@ViewBuilder _ content: () -> ContentBody) -> some View {
        List { content() }
            .listStyle(.grouped)
            .scrollContentBackground(.hidden)
            // A list takes its margins in place of the safe area, so in the Mac's settings they carry the room at the sides too.
            .modifier(CardListMargins())
            #if os(iOS)
            .environment(\.editMode, .constant(.active))
            #endif
    }

    /// The page without drag handles: our own cards, the same building block as "Wiedergabe" (`SettingGroup`), so the
    /// corners, margins and headings are the same on every platform (Mac showed Apple's list here).
    private func cards<ContentBody: View>(@ViewBuilder _ content: () -> ContentBody) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { content() }
                .environment(\.kitCards, true)
                .modifier(FirstGroupTrim())
                .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        .scrollIndicators(.hidden)
    }

    // MARK: General

    @ViewBuilder private var tiles: some View { general; nextUp; looks }

    @ViewBuilder
    private var general: some View {
        KitSection(title: "Filme und Serien") {
            // Rows, wording and the "Gesehen von" rule (only once the server has shown the plugin)
            // come from the Rust core; icons and layout stay here.
            if let rows = feed.section("Filme und Serien")?.rows {
                ForEach(rows, id: \.key) { row in
                    if row.key == "bibliotheken" {
                        SwiftlyRow(.navigation, symbol: SettingsRowsFeed.symbol(row.key), title: row.titleText,
                                 value: feed.shown(row.key), action: { libraryToggles = true })
                            .row()
                    } else {
                        SwiftlyRow(.toggle, symbol: SettingsRowsFeed.symbol(row.key), title: row.titleText,
                                  under: row.underText, isOn: feed.binding(row.key))
                            .row()
                    }
                }
            }
        } header: {
            Category(text: "Filme und Serien")
        }
    }

    // MARK: Looks

    /// **Looks, in the flow of the page: one list with all of them.** Looks this person may
    /// wear (the original, gifts picked up or in their window) switch at once; the others
    /// are greyed with "Supporters only", and a tap shows them as a preview on the home page.
    @ViewBuilder
    private var looks: some View {
        let store = LookStore.shared
        let saved = store.saved
        KitSection(title: "Looks") {
            currentLookRow(saved.look)
            if let season = saved.look.availability, season.isActive(at: LookClock.now) {
                SwiftlyRow(.toggle, symbol: "sparkles", title: LookEffects.switchTitle(saved.look),
                          under: LookClock.seasonNote(for: season),
                          isOn: Binding(get: { store.effectsOn }, set: { store.effectsOn = $0 }))
                    .row()
            }
            if saved.look.iconName != nil {
                SwiftlyRow(.toggle, symbol: "app", title: Text("App-Icon"),
                          isOn: Binding(get: { saved.usesLookIcon != false },
                                      set: { on in
                                          var next = store.saved
                                          next.usesLookIcon = on ? nil : false
                                          _ = store.choose(next)
                                          let icon = store.palette.iconName
                                          Task { await LookIcon.apply(icon) }
                                      }))
                    .row()
            }
            // Test builds on the owner's device only (`LookClock.testBuild`): Winter before its window.
            if LookClock.testBuild {
                SwiftlyRow(.toggle, symbol: "calendar", title: Text("Winter jetzt"),
                          under: Text("Nur in Testversionen. Zeigt die Looks vom 24. Dezember."),
                          isOn: Binding(get: { winterNow },
                                      set: { on in
                                          winterNow = on
                                          LookClock.winterOverride = on
                                          // Back from the test day: the season is over, the look before it returns.
                                          // The test day moves the clock either way: a worn season that is over ends now
                                          // (Halloween on 24 December), not only at the next launch.
                                          LookStore.shared.endSeasonIfOver()
                                          let icon = LookStore.shared.palette.iconName
                                          Task { await LookIcon.apply(icon) }
                                      }))
                    .row()
            }
        } header: {
            Category(text: "Looks")
        }
    }

    /// **The look being worn, with "Change"**: the choice itself happens in the one looks
    /// panel on the home page, where the change is visible at once, like from the profile.
    @ViewBuilder private func currentLookRow(_ look: Look) -> some View {
        if settingsWindow {
            SwiftlyRow(.action, title: Text(verbatim: look.name), action: { GiftFlow.shared.openLooksOnHome() })
                .inWindow(.button(Text("Ändern")))
                .accessibilityLabel(Text("Dein Look: \(look.name)"))
        } else {
            currentLookCard(look)
        }
    }

    private func currentLookCard(_ look: Look) -> some View {
        PlaceButton {
            #if os(iOS)
            SwiftlyHaptics.select()
            #endif
            GiftFlow.shared.openLooksOnHome()
        } label: {
            // lint-components: allow same gap as the settings rows; the general scale has no 14
            HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
                SwiftlyLookCard(look: look, size: 32)
                Text(look.name)
                    .growing(Theme.rowTitleSize, .medium)
                    .foregroundStyle(Theme.font)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text("Ändern")
                    .growing(15, .semibold)
                    .foregroundStyle(Theme.accent)
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .frame(minHeight: Theme.rowHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .row()
        .deleteDisabled(true)
        .accessibilityLabel(Text("Dein Look: \(look.name)"))
        .accessibilityHint(Text("Ändern"))
    }

    // MARK: Rows

    private var visibleRails: [StartRail] {
        model.startRails.filter { $0.fits(disconnected: model.newAccessDisconnected) }
    }

    /// A row of the combined list is shown unless it is a fixed row that does not fit right now.
    private func rowShown(_ id: String) -> Bool {
        guard let rail = StartRail(rawValue: id) else { return model.rowNamed(id) }
        return rail.fits(disconnected: model.newAccessDisconnected)
    }

    /// The ends of a row in the list as it stands now.
    private func ends(of id: String) -> CardEnds { CardEnds(first: id == model.rowOrder.first(where: rowShown)) }

    private var rails: some View {
        KitSection {
            // Fixed rows and chosen libraries/collections in ONE list; the drag follows the finger
            // (system List), the order is the core's (`HomeRowOrder`).
            let shownRows = model.rowOrder.filter(rowShown)
            ForEach(shownRows, id: \.self) { id in
                if let library = HomeRowOrder.library(of: id) {
                    // From the server, so not translated.
                    named(model.startLibraries.first { $0.id == library }?.name ?? "", symbol: "rectangle.stack")
                    .row(handle: true, ends: ends(of: id))
                    .deleteDisabled(false)
                } else if id == HomeRowOrder.seerrArrival {
                    SwiftlyRow(.toggle, symbol: "arrow.down.circle", title: Text("Anfrage ist da"), isOn: $arrivalOn)
                        .row(handle: true, ends: ends(of: id))
                        .deleteDisabled(true)
                } else if id == HomeRowOrder.live {
                    // Only arranged here; whether Live TV exists at all is switched on the page "Funktionen".
                    SwiftlyRow(.toggle, symbol: "tv", title: Text("Läuft gerade"), isOn: feed.binding("startLive"))
                        .row(handle: true, ends: ends(of: id))
                        .deleteDisabled(true)
                } else if id == HomeRowOrder.seerrRequests {
                    SwiftlyRow(.toggle, symbol: "tray.and.arrow.down", title: Text("Meine Anfragen"), isOn: $requestsOn)
                        .row(handle: true, ends: ends(of: id))
                        .deleteDisabled(true)
                } else if let rail = StartRail(rawValue: id) {
                    SwiftlyRow(.toggle, symbol: rail.symbol, title: Text(rail.name),
                              isOn: Binding(get: { !model.startOut.contains(rail) },
                                          set: { an in
                                              if an { model.startOut.remove(rail) }
                                              else { model.startOut.insert(rail) }
                                          }))
                        .row(handle: true, ends: ends(of: id))
                        .deleteDisabled(true)
                }
            }
            .onMove { model.moveRows(from: $0, to: $1, among: model.rowOrder.filter(rowShown)) }
            .onDelete { offsets in
                let shown = model.rowOrder.filter(rowShown)
                let gone = Set(offsets.compactMap { HomeRowOrder.library(of: shown[$0]) })
                model.startLibraries.removeAll { gone.contains($0.id) }
            }

            if let row = feed.row("neuGetrennt") {
                SwiftlyRow(.toggle, symbol: "square.split.2x1", title: row.titleText, isOn: feed.binding("neuGetrennt"))
                    .row(handleSpace: true)
            }
            if let row = feed.row("weiterschauenEineReihe") {
                SwiftlyRow(.toggle, symbol: "rectangle.stack", title: row.titleText, under: row.underText, isOn: feed.binding("weiterschauenEineReihe"))
                    .row(handleSpace: true)
            }
            // "Reihe hinzufügen" belongs to the rows it adds to.
            adding("Reihe hinzufügen") { librarySelection = true }
            .row(handleSpace: true, ends: CardEnds(last: true))
            .deleteDisabled(true)
        } header: {
            Category(text: "Reihen")
        }
    }

    // MARK: Next up

    /// Jellyfin's "Next Up" options, synced; asked of the server with the next home load. Words and
    /// values come from the core; the picker is the standard sheet.
    private var nextUp: some View {
        KitSection(title: "Nächste Folge") {
            if let row = feed.row("naechsteWiederschauen") {
                SwiftlyRow(.toggle, symbol: SettingsRowsFeed.symbol("naechsteWiederschauen"), title: row.titleText,
                          isOn: feed.binding("naechsteWiederschauen"))
                    .row()
            }
            if let row = feed.row("naechsteMaxTage") {
                SwiftlyRow(.navigation, symbol: SettingsRowsFeed.symbol("naechsteMaxTage"), title: row.titleText,
                         value: feed.shown("naechsteMaxTage"), action: { openDays() })
                    .inWindow(.slider(SwiftlyRowSteps(days.map(\.choice))))
                    .row()
            }
        } header: {
            Category(text: "Nächste Folge")
        }
    }

    /// Open the sheet in two passes (content first, then show), like `PlaybackSettingsView.openIt`:
    /// the card is measured once while closed, so the first slide-up starts from its real height.
    @State private var daysShown = false
    private func openDays() {
        daysShown = true
        Task { @MainActor in daysOpen = true }
    }

    private var days: [SelectionEntry] {
        feed.options("naechsteMaxTage").map { option in
            SelectionEntry(id: "naechsteMaxTage" + option.value, text: option.label, selected: option.selected) {
                feed.choose("naechsteMaxTage", option.value)
            }
        }
    }

    private var daysSheet: some View {
        SwiftlySheet(opened: $daysOpen,
                       title: LocalizedStringKey(feed.row("naechsteMaxTage")?.title ?? ""),
                       entries: daysShown ? days : [],
                       label: { $0.text },
                       isSelected: { $0.selected },
                       select: { $0.perform() })
    }

    /// Moving happens in the visible list. What is not visible right now (the shared
    /// row when separate, or vice versa) is appended at the end and reappears there on
    /// toggling.

    // MARK: Genres

    /// **One list, two forms.** Which genres is set once; whether they appear as rows
    /// below or as chips on top is only the form. Before, "as chips" switched the list
    /// away and showed all the server's genres instead: two different sets behind one
    /// switch, and nobody understood why.
    private var genres: some View {
        KitSection {
            if settingsWindow {
                SwiftlyRow(.choice, title: Text("Genres"))
                    .inWindow(.menu([
                        SwiftlyRowChoice(id: "rails", text: String(localized: "Als eigene Reihen"), selected: !model.genreChips) { model.genreChips = false },
                        SwiftlyRowChoice(id: "chips", text: String(localized: "Als Chips über den Reihen"), selected: model.genreChips) { model.genreChips = true },
                    ]))
                    .row(ends: CardEnds(first: true))
                    .deleteDisabled(true)
            } else {
                form("Als eigene Reihen", symbol: "rectangle.grid.1x2", an: !model.genreChips, ends: CardEnds(first: true)) { model.genreChips = false }
                form("Als Chips über den Reihen", symbol: "capsule", an: model.genreChips) { model.genreChips = true }
            }

            ForEach(model.startGenres, id: \.self) { name in
                // From the server, so not translated.
                named(name)
                    .row()
            }
            .onMove { model.startGenres.move(fromOffsets: $0, toOffset: $1) }
            .onDelete { model.startGenres.remove(atOffsets: $0) }

            // A button, not a link: in edit mode a link in a list leads nowhere.
            adding("Genre hinzufügen") { genreSelection = true }
            .row(ends: CardEnds(last: true))
            .deleteDisabled(true)
        } header: {
            Category(text: "Genres")
        }
    }

    /// A row that only names something (a library, a genre) and is dragged by its handle. The name grows with the system's text size.
    @ViewBuilder private func named(_ name: String, symbol: String? = nil) -> some View {
        if settingsWindow {
            SwiftlyRow(.value, title: Text(verbatim: name))
        } else {
            // lint-components: allow same gap as the settings rows; the general scale has no 14
            HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
                if let symbol {
                    Image(icon: symbol, size: Theme.rowSymbolSize)
                        .font(.app(size: Theme.rowSymbolSize))
                        .frame(width: Theme.rowIconWidth)
                }
                Text(verbatim: name)
                    .growing(Theme.rowTitleSize, .medium)
            }
            .foregroundStyle(Theme.font)
            .frame(maxWidth: .infinity, minHeight: Theme.rowHeight, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
        }
    }

    /// An action that adds something ("Reihe hinzufügen"): the accent row with a plus; in the Mac's settings window a small button.
    @ViewBuilder private func adding(_ title: LocalizedStringKey, action: @escaping () -> Void) -> some View {
        if settingsWindow {
            SwiftlyRowButtons { AddButton(title: title, action: action) }
        } else {
            PlaceButton(action: action) {
                // lint-components: allow same gap as the settings rows; the general scale has no 14
                HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
                    Image(icon: "plus", size: Theme.rowSymbolSize)
                        .font(.app(size: Theme.rowSymbolSize))
                        .frame(width: Theme.rowIconWidth)
                    Text(title)
                        .growing(Theme.rowTitleSize, .medium)
                }
                .foregroundStyle(Theme.accent)
                .frame(maxWidth: .infinity, minHeight: Theme.rowHeight, alignment: .leading)
                .padding(.horizontal, Theme.edgeSpacing)
                .contentShape(Rectangle())
            }
            // **This row also responds to the press.** It was the one button on the page without any feedback.
            .buttonStyle(Theme.PressRow())
        }
    }

    /// Like the rows above: symbol, title, checkmark, no smaller.
    private func form(_ title: LocalizedStringKey, symbol: String, an: Bool, ends: CardEnds = CardEnds(), select: @escaping () -> Void) -> some View {
        PlaceButton(action: select) {
            SwiftlyRow(.value, symbol: symbol, title: Text(title)) {
                if an {
                    Image(icon: "checkmark", size: Theme.chevronSize)
                        .font(.app(size: Theme.chevronSize, weight: .semibold))
                        // **Selected means white and weight, not color.** The checkmark used to be teal;
                        // that is ranking among siblings, and the accent carries only state. Semibold is
                        // already the row's title.
                        .foregroundStyle(Theme.font)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .row(selected: an, ends: ends)
        .deleteDisabled(true)
        .accessibilityAddTraits(an ? .isSelected : [])
    }
}

/// The heading above a group, the same as `Gruppentitel` on the other settings
/// pages, without its own margin, which the list sets.
///
/// **This used to be the old version**: 11 point, uppercase, tracked. When
/// `Gruppentitel` switched to normal case at the row-heading size, this copy was
/// left behind, and exactly one of the four settings pages looked different from
/// the other three.
///
/// There is a reason for a copy at all: `Gruppentitel` brings its page margin, and
/// in a list the list sets it. The size still belongs in one place, so this reads
/// it from there instead of writing it again.
/// The margins of a settings page that is Apple's list (rows to drag). A list takes its margins in place of the safe area.
private struct CardListMargins: ViewModifier {
    @Environment(\.wide) private var wide
    @Environment(\.settingsWindow) private var settingsWindow
    func body(content: Content) -> some View {
        content
            .listSectionSpacing(settingsWindow ? SwiftlyWindowMetric.groupTop : Theme.groupTop)
            .contentMargins(.horizontal, settingsWindow ? SwiftlyWindowMetric.page : Theme.margin(wide: wide), for: .scrollContent)
            .contentMargins(.top, settingsWindow ? SwiftlyWindowMetric.pageTop : Theme.groupTop - Theme.firstGroupTrim, for: .scrollContent)
    }
}

private struct KitCardsKey: EnvironmentKey { static let defaultValue = false }
private extension EnvironmentValues {
    /// True on a page of our cards (no Apple list around the sections).
    var kitCards: Bool { get { self[KitCardsKey.self] } set { self[KitCardsKey.self] = newValue } }
}

private struct KitSection<Body0: View, Head: View, Foot: View>: View {
    @Environment(\.kitCards) private var cards
    @Environment(\.settingsWindow) private var settingsWindow
    var title: LocalizedStringKey?
    @ViewBuilder var content: () -> Body0
    @ViewBuilder var header: () -> Head
    @ViewBuilder var footer: () -> Foot
    var body: some View {
        if cards, let title {
            SettingGroup(title: title) { content() }
        } else {
            listSection
        }
    }
    private var listSection: some View {
        Section {
            content()
        } header: {
            header()
                .textCase(nil)
                .frame(maxWidth: .infinity, alignment: .leading)
                // In the Mac's settings on the line of the other pages' headings (`SwiftlySettingGroup`).
                .padding(.leading, settingsWindow ? SwiftlyWindowMetric.groupTitleInset : 0)
                .padding(.bottom, settingsWindow ? SwiftlyWindowMetric.groupTitleGap : SwiftlyTokens.Spacing.md)
                .listRowInsets(EdgeInsets())
        } footer: {
            footer()
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, SwiftlyTokens.Spacing.sm)
                .listRowInsets(EdgeInsets())
        }
        // The grouped style draws a line above and below each group; our cards have none.
        .listSectionSeparator(.hidden)
    }
}

private extension KitSection where Foot == EmptyView {
    init(title: LocalizedStringKey? = nil, @ViewBuilder content: @escaping () -> Body0, @ViewBuilder header: @escaping () -> Head) {
        self.init(title: title, content: content, header: header, footer: { EmptyView() })
    }
}

private struct Category: View {
    let text: LocalizedStringKey
    @Environment(\.settingsWindow) private var settingsWindow
    var body: some View {
        Text(text)
            // The same quiet small heading as every other settings page (`SwiftlySettingGroup`): Prüfer X2 found "Filme und Serien"
            // large and white next to "Bild und Ton" small and grey.
            .swiftlyText(settingsWindow ? SwiftlyWindowMetric.groupTitle : SwiftlyTokens.TypeScale.labelTile)
            .foregroundStyle(AppRow.look.value)
    }
}

/// Which ends of a group's card a list row stands at. The row there carries the card's corners (`Theme.cornerCard`), the
/// same as `CardView`; the rows between are straight.
struct CardEnds: Equatable {
    var first = false
    var last = false

    var shape: UnevenRoundedRectangle { shape(corner: Theme.cornerCard) }

    /// The Mac's settings window rounds its groups less.
    func shape(corner: CGFloat) -> UnevenRoundedRectangle {
        let top = first ? corner : 0, bottom = last ? corner : 0
        return UnevenRoundedRectangle(topLeadingRadius: top, bottomLeadingRadius: bottom,
                                      bottomTrailingRadius: bottom, topTrailingRadius: top, style: .continuous)
    }
}

/// The width the system's drag handle takes from a row of the grouped list: 40 on iPhone, 32 on iPad, 43.5 on the Mac. The lines
/// under the rows end at the card's edge and the switches stand in one column only with the platform's own width.
#if targetEnvironment(macCatalyst)
private let handleColumn: CGFloat = 43.5
/// Where the line between two rows starts: in the Mac's settings window under the titles, as in every other group there.
private let lineStart: CGFloat = SwiftlyWindowMetric.rowInset
#else
private let lineStart: CGFloat = 0
@MainActor private let handleColumn: CGFloat = UIDevice.current.userInterfaceIdiom == .pad ? 32 : 40
#endif

/// The row's own press wash keeps to the card's corners. On a page of our cards the card itself clips.
private struct CardEndsClip: ViewModifier {
    @Environment(\.kitCards) private var cards
    @Environment(\.settingsWindow) private var settingsWindow
    let ends: @MainActor () -> CardEnds
    func body(content: Content) -> some View {
        if cards { content } else { content.clipShape(ends().shape(corner: settingsWindow ? SwiftlyWindowMetric.groupRadius : Theme.cornerCard)) }
    }
}

/// The ground of a row in Apple's list. It asks for its ends itself: after a drag the list keeps the backgrounds its rows had, so
/// a corner decided outside stayed with the row that had been on top (F-454).
private struct CardEndsGround: View {
    let ends: @MainActor () -> CardEnds
    let selected: Bool
    @Environment(\.settingsWindow) private var settingsWindow
    var body: some View {
        if settingsWindow {
            // Opaque: a dragged row must not show the rows under it.
            let shape = ends().shape(corner: SwiftlyWindowMetric.groupRadius)
            shape.fill(SwiftlyWindowMetric.ground.color).overlay { shape.fill(SwiftlyWindowMetric.group.color) }
        } else {
            ends().shape.fill(selected ? Theme.raised : Theme.groupsArea)
        }
    }
}

private extension View {
    /// A row from our components inside Apple's list: its inner margin removed, since the row brings its own,
    /// the line across the full width like every other card. `handleSpace` keeps a row without a handle
    /// in line with the switches of the rows that have one (`handleColumn`).
    func row(selected: Bool = false, handle: Bool = false, handleSpace: Bool = false,
             ends: @escaping @autoclosure @MainActor () -> CardEnds = CardEnds()) -> some View {
        let lineEnd = handle ? handleColumn : 0
        return padding(.trailing, handleSpace ? handleColumn : 0)
            .modifier(CardEndsClip(ends: ends))
            .alignmentGuide(.listRowSeparatorLeading) { _ in lineStart }
            .alignmentGuide(.listRowSeparatorTrailing) { d in d.width + lineEnd }
            .listRowInsets(EdgeInsets())
            // **Selected means one step higher.** As long as the checkmark was teal, the
            // color was the whole message; in white the selected row needs its ground too,
            // otherwise it no longer stands out. `erhoeht` is the same tone the selected
            // filter chip carries: one sign for "selected", not two.
            .listRowBackground(CardEndsGround(ends: ends, selected: selected))
    }
}

/// **Pick a genre for the home page** from those the server knows. A tap adds it
/// and goes back; what is already chosen no longer appears here.
struct GenreSelectionView: View {
    let model: AppModel

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var all: [String] = []
    @State private var loaded = false
    /// Without this flag, every network error showed "no genres on your server", a statement about the server the app could not make.
    @State private var disrupted = false

    private var free: [String] { all.filter { !model.startGenres.contains($0) } }

    var body: some View {
        ZStack(alignment: .top) {
            // The same ground as every other page. It was briefly its own (`gruppengrund`)
            // because pure black under a card was the whole distance at once; since the ground
            // is #101010 the jump is a fifth of that and needs no exception.
            PageGround()
            VStack(spacing: 0) {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if disrupted, all.isEmpty {
                            DisturbHint(model: model) { Task { await genresLoad() } }
                        } else if loaded, free.isEmpty {
                            Text(all.isEmpty ? "Auf deinem Server sind keine Genres hinterlegt."
                                              : "Alle Genres stehen schon auf der Startseite.")
                                .growing(15)
                                .foregroundStyle(Theme.fontQuiet)
                                .padding(.horizontal, Theme.margin(wide: wide))
                                .padding(.top, SwiftlyTokens.Spacing.sm)
                        } else if !free.isEmpty {
                            SettingGroup(title: "Auf deinem Server") {
                                ForEach(Array(free.enumerated()), id: \.element) { spot, name in
                                    if spot > 0 {
                                    }
                                    PlaceButton {
                                        model.startGenres.append(name)
                                        back()
                                    } label: {
                                        SwiftlyRow(.value, symbol: "tag", title: Text(verbatim: name))
                                    }
                                    .buttonStyle(Theme.PressRow())
                                }
                            }
                        }
                    }
                    .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
                    .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
                }
                .scrollIndicators(.hidden)
            }
            .fadingUnderSubpageHeader(title: String(localized: "Genre hinzufügen")) { back() }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task { await genresLoad() }
    }

    private func genresLoad() async {
        let fetched = await model.genres()
        disrupted = fetched == nil
        if let fetched { all = fetched }
        loaded = true
    }
}


/// **Pick a library or collection as a home row.** A tap adds it and goes back; what is already chosen no longer appears here.
struct LibrarySelectionView: View {
    let model: AppModel

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var pick: [Item] = []
    @State private var loaded = false

    var body: some View {
        ZStack(alignment: .top) {
            PageGround()
            VStack(spacing: 0) {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if loaded, pick.isEmpty {
                            Text(model.views.isEmpty ? "Auf deinem Server gibt es keine Bibliotheken."
                                                     : "Alle Bibliotheken und Sammlungen stehen schon auf der Startseite.")
                                .growing(15)
                                .foregroundStyle(Theme.fontQuiet)
                                .padding(.horizontal, Theme.margin(wide: wide))
                                .padding(.top, SwiftlyTokens.Spacing.sm)
                        } else if !pick.isEmpty {
                            SettingGroup(title: "Auf deinem Server") {
                                ForEach(Array(pick.enumerated()), id: \.element.id) { spot, item in
                                    if spot > 0 {
                                    }
                                    PlaceButton {
                                        model.startLibraries.append(StartLibrary(item))
                                        back()
                                    } label: {
                                        SwiftlyRow(.value, symbol: item.type == "BoxSet" ? "square.stack" : "rectangle.stack",
                                                  title: Text(verbatim: item.name))
                                    }
                                    .buttonStyle(Theme.PressRow())
                                }
                            }
                        }
                    }
                    .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
                    .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
                }
                .scrollIndicators(.hidden)
            }
            .fadingUnderSubpageHeader(title: String(localized: "Reihe hinzufügen")) { back() }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task {
            // A library that is switched off is not offered (it keeps its place if it was pinned and comes back).
            pick = await model.startSelection().filter { $0.type == "BoxSet" || model.libraryIsOn($0.id) }
            loaded = true
        }
    }
}


/// **The libraries page**: one switch per library, grouped by kind. A switched-off library shows up nowhere
/// (Home, Movies, Shows, search). The core decides what is allowed: the last library that is on stays on.
struct LibraryTogglesView: View {
    let model: AppModel
    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @Environment(\.settingsWindow) private var settingsWindow
    private let feed = SettingsRowsFeed.shared

    /// What the page shows: one state, derived in one place.
    private enum Page {
        case loading
        case failed
        case empty
        case ready([LibrarySection])
    }

    private var page: Page {
        if !feed.libraries.isEmpty { return .ready(feed.libraries) }
        switch model.viewsLoad {
        case .loading: return .loading
        case .failed: return .failed
        case .ready: return .empty
        }
    }

    var body: some View {
        ZStack(alignment: .top) {
            PageGround()
            switch page {
            case .ready(let groups):
                list(groups)
            case .loading:
                note { SwiftlySpinner(); Text("Bibliotheken werden geladen") }
            case .failed:
                note {
                    Text("Die Bibliotheken konnten nicht geladen werden.").multilineTextAlignment(.center)
                    Button("Erneut versuchen") { Task { await model.loadViews() } }
                        .foregroundStyle(Theme.accent)
                }
            case .empty:
                note { Text("Hier gibt es nichts zu schalten.").multilineTextAlignment(.center) }
            }
        }
        .tint(Theme.accent)
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
    }

    private func note<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        VStack(spacing: SwiftlyTokens.Spacing.tileGap) { content() }   // token space.tile-gap
            .growing(15)
            .foregroundStyle(Theme.fontQuiet)
            .padding(.horizontal, Theme.margin(wide: wide))
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .fadingUnderSubpageHeader(title: String(localized: "Bibliotheken")) { back() }
    }

    private func list(_ groups: [LibrarySection]) -> some View {
        List {
            ForEach(groups, id: \.kind) { group in
                KitSection {
                    ForEach(group.rows, id: \.id) { row in
                        SwiftlyRow(.toggle, symbol: Self.symbol(group.kind), title: Text(verbatim: row.name),
                                  isOn: Binding(get: { row.on },
                                              set: { feed.setLibrary(row.id, $0) }))
                            .disabled(!row.enabled)
                            .row(ends: CardEnds(first: row.id == group.rows.first?.id, last: row.id == group.rows.last?.id))
                    }
                } header: {
                    HStack {
                        Category(text: Self.title(group.kind))
                        Spacer(minLength: 12)
                        let allOn = group.rows.allSatisfy(\.on)
                        Button(allOn ? "Alle aus" : "Alle ein") {
                            feed.setLibraryGroup(group.kind, !allOn)
                        }
                        .growing(15)
                        .foregroundStyle(Theme.accent)
                    }
                }
            }
        }
        .listStyle(.grouped)
        .scrollContentBackground(.hidden)
        .modifier(CardListMargins())
        .fadingUnderSubpageHeader(title: String(localized: "Bibliotheken")) { back() }
    }

    private static func title(_ kind: String) -> LocalizedStringKey {
        switch kind {
        case "movies": "Filme"
        case "tvshows": "Serien"
        default: "Gemischt"
        }
    }

    private static func symbol(_ kind: String) -> String {
        switch kind {
        case "movies": Region.movies.symbol
        case "tvshows": Region.seriesList.symbol
        default: "rectangle.stack"
        }
    }
}
