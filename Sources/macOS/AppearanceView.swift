import JellyfinKit
import SwiftUI
import SwiftlyDesign
import enum SwiftlyCore.HomeRowOrder

/// **Profile → Appearance.** How things look and what is on the home page,
/// on one page next to "Wiedergabe", as on iPhone and iPad.
///
/// It briefly lived under Settings because Command-comma promises everything
/// there. That put the same page in a different place than on every other
/// device and made the categories disappear from the profile. Settings keep
/// what concerns the device.
///
/// **Dragging uses the handle on the right.** The first attempt put Apple's
/// `List` in the card: it brought its own top edge, so the card was square at
/// the top and round at the bottom, its rows did not fill the width, and
/// nothing could be dragged: without edit mode a `List` does not react on the
/// Mac. Now these are ordinary rows in our card: a click toggles, the handle
/// on the right drags, and a line shows where the row will land.
///
/// Two columns as in Settings: on the left what the page shows at all, on the
/// right the genres.
struct PresentationView: View {
    let model: AppModel
    /// `true`: the "Kacheln und Listen" page of Settings R5; `false`: the "Startseite" page.
    var tiles = false
    let back: () -> Void
    @State private var resetAsk = false

    @Environment(Navigator.self) private var navigator
    @Environment(\.section) private var section

    /// What the dragged row is currently hovering over; the line goes there.
    @State private var over: String?
    @State private var daysOpen = false
    /// The Seerr sections of the Startseite list: the same keys the core and the Start page read.
    @AppStorage(SeerrArrival.hintKey) private var arrivalOn = true
    @AppStorage(SeerrArrival.requestsKey) private var requestsOn = false
    /// Rows, titles, second lines and the genre form come from the Rust core; symbols, groups and
    /// the Mac wording (`SettingsWording`) stay here.
    private let feed = SettingsRowsFeed.shared

    @ViewBuilder private func switchRow(_ key: String, _ symbol: String) -> some View {
        if let row = feed.row(key) {
            SwiftlyRow(.toggle, symbol: symbol, title: feed.title(key), under: feed.under(key), isOn: feed.binding(key))
                .disabled(!row.enabled)
        }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                SubpageHeader(title: tiles ? "Kacheln und Listen" : "Startseite", back: back)

                HStack(alignment: .top, spacing: Theme.edgeSpacing * 2) {
                    if tiles {
                        VStack(alignment: .leading, spacing: 0) { general }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        VStack(alignment: .leading, spacing: 0) { lists }
                            .frame(maxWidth: .infinity, alignment: .leading)
                    } else {
                        VStack(alignment: .leading, spacing: 0) { rails }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        VStack(alignment: .leading, spacing: 0) { genres; resetGroup }
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
            .frame(maxWidth: Theme.settingWidth, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.contentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        .scrollIndicators(.never)
        .pagesScroll()
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
    }

    // MARK: General

    /// "Lock landscape in player" does **not** exist here: a window has no
    /// orientation to lock. That is not an omission but a setting with no
    /// counterpart.
    private var general: some View {
        SettingGroup(title: "Kacheln") {
            switchRow("fortschritt", "chart.bar.fill")
            switchRow("merklisteAn", "bookmark")
            if feed.row("gesehenVonAn") != nil {
                switchRow("gesehenVonAn", "eye")
            }
            switchRow("titelAlsLogo", "textformat")
        }
    }

    private var lists: some View {
        SettingGroup(title: "Listen") {
            switchRow("alphabetAn", "textformat.abc")
            switchRow("leereSerienAusblenden", "rectangle.stack.badge.minus")
            if feed.row("fehlendeFolgenAn") != nil {
                switchRow("fehlendeFolgenAn", "rectangle.dashed")
            }
            if feed.row("folgenbildInListen") != nil {
                switchRow("folgenbildInListen", "photo")
            }
        }
    }

    /// The reset of the Startseite, with the core's question (`startZuruecksetzen`).
    @ViewBuilder private var resetGroup: some View {
        do {
            SettingGroup(title: "") {
                SwiftlyRow(.action, symbol: "arrow.counterclockwise", title: feed.row("startZuruecksetzen")?.titleText ?? Text("Startseite zurücksetzen"), action: { resetAsk = true })
            }
            .padding(.top, SwiftlyTokens.Spacing.lg)
            #if DEBUG
            .onReceive(NotificationCenter.default.publisher(for: .proofResetAsk)) { _ in resetAsk = true }
            #endif
            .swiftlyActionList(Text("Startseite zurücksetzen?"), isPresented: $resetAsk) {
                Button("Zurücksetzen", role: .destructive) { try? feed.core.confirm(.resetHome, yes: true) }
                Button("Abbrechen", role: .cancel) {}
            } message: { Text("Reihenfolge und eigene Reihen gehen auf den Anfang zurück.") }
        }
    }

    // MARK: Looks

    /// **The look being worn, with "Change"**, as on iPhone: the choice itself happens in the
    /// one looks panel on the home page, where the change is visible at once.
    @ViewBuilder
    private var looks: some View {
        let store = LookStore.shared
        let saved = store.saved
        SettingGroup(title: "Looks") {
            CurrentLookRow(look: saved.look)
                if let season = saved.look.availability, season.isActive(at: LookClock.now) {
                    SwiftlyRow(.toggle, symbol: "sparkles", title: Text("Fledermäuse und Spinnennetz"),
                              under: Text("Bis \(LooksPanel.end(of: season)) dabei. Farbe und Icon bleiben."),
                              isOn: Binding(get: { store.effectsOn }, set: { store.effectsOn = $0 }))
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
                }
        }
    }

    // MARK: Rows

    private var visibleRows: [String] {
        model.rowOrder.filter { id in
            // The core lists the Seerr sections only while Seerr is connected; each has its own switch.
            if id == HomeRowOrder.seerrArrival || id == HomeRowOrder.seerrRequests { return true }
            guard let rail = StartRail(rawValue: id) else { return true }
            return rail.fits(disconnected: model.newAccessDisconnected)
        }
    }

    /// **One list**: fixed rows, libraries and collections in the order the core keeps (`HomeRowOrder`).
    /// Drag a row onto another, or Move Up / Move Down (context menu, VoiceOver actions, Option + arrow
    /// keys on the focused row). Keyboard moves do not animate.
    private var rails: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingGroup(title: "Reihen") {
                liveRow
                if feed.row("liveAktiv") != nil { SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard) }
                let shown = visibleRows
                ForEach(Array(shown.enumerated()), id: \.element) { spot, id in
                    if spot > 0 { SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard) }
                    row(id, shown: shown)
                        .dragBar(id, over: $over) { source in
                            withAnimation(Theme.reveal) { model.dropRow(source, onto: id) }
                        }
                        .swiftlyContextMenu {
                            Button("Nach oben") { model.shiftRow(id, by: -1, among: shown) }
                                .disabled(spot == 0)
                            Button("Nach unten") { model.shiftRow(id, by: 1, among: shown) }
                                .disabled(spot == shown.count - 1)
                        }
                        .accessibilityAction(named: Text("Nach oben")) { model.shiftRow(id, by: -1, among: shown) }
                        .accessibilityAction(named: Text("Nach unten")) { model.shiftRow(id, by: 1, among: shown) }
                        .focusable()
                        .onKeyPress(.upArrow, phases: .down) { press in
                            guard press.modifiers.contains(.option) else { return .ignored }
                            model.shiftRow(id, by: -1, among: shown); return .handled
                        }
                        .onKeyPress(.downArrow, phases: .down) { press in
                            guard press.modifiers.contains(.option) else { return .ignored }
                            model.shiftRow(id, by: 1, among: shown); return .handled
                        }
                }
                SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
                Button { navigator.openIt(.librarySelection, in: section) } label: {
                    SwiftlyRow(.navigation, symbol: "plus", title: Text("Bibliothek hinzufügen"))
                }
                .buttonStyle(Theme.PressRow())
                SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
                switchRow("neuGetrennt", "square.split.2x1")
                SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
                switchRow("weiterschauenEineReihe", "rectangle.stack")
            }

            // Jellyfin's "Next Up" options, synced; asked of the server with the next home load.
            SettingGroup(title: "Nächste Folge") {
                switchRow("naechsteWiederschauen", "arrow.counterclockwise")
                SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
                if let row = feed.row("naechsteMaxTage") {
                    SwiftlyRow(.navigation, symbol: "calendar", title: feed.title("naechsteMaxTage"),
                              under: feed.under("naechsteMaxTage"), value: feed.shown("naechsteMaxTage"), action: { daysOpen.toggle() })
                        .disabled(!row.enabled)
                    if daysOpen {
                        ValuesList(entries: feed.choices("naechsteMaxTage"), label: { $0.label },
                                   isSelected: { $0.selected },
                                   select: { feed.choose("naechsteMaxTage", $0.value); daysOpen = false })
                    }
                }
            }
        }
    }

    /// The Live TV switch of the Startseite: dimmed with the core's line when the server has no Live TV.
    @ViewBuilder private var liveRow: some View {
        if let row = feed.row("liveAktiv") {
            VStack(alignment: .leading, spacing: 0) {
                SwiftlyRow(.toggle, symbol: "tv", title: row.titleText,
                          under: model.liveTvOffered ? row.underText : Text("Dieser Server hat kein Live TV."),
                          isOn: feed.binding("liveAktiv"))
                    .disabled(!model.liveTvOffered || !row.enabled)
                    .opacity(model.liveTvOffered ? 1 : 0.4)
            }
        }
    }

    @ViewBuilder private func row(_ id: String, shown: [String]) -> some View {
        if let library = HomeRowOrder.library(of: id) {
            let entry = model.startLibraries.first { $0.id == library }
            GenreRow(name: entry?.name ?? "", symbol: entry?.collection == true ? "square.stack" : "rectangle.stack") {
                withAnimation(Theme.reveal) { model.startLibraries.removeAll { $0.id == library } }
            }
        } else if id == HomeRowOrder.seerrArrival {
            HandledRow { SwiftlyRow(.toggle, symbol: "arrow.down.circle", title: Text("Anfrage ist da"), isOn: $arrivalOn) }
        } else if id == HomeRowOrder.seerrRequests {
            HandledRow { SwiftlyRow(.toggle, symbol: "tray.and.arrow.down", title: Text("Meine Anfragen"), isOn: $requestsOn) }
        } else if let rail = StartRail(rawValue: id) {
            HandledRow {
                SwiftlyRow(.toggle, symbol: rail.symbol, title: Text(rail.name),
                          isOn: Binding(get: { !model.startOut.contains(rail) },
                                      set: { an in
                                          if an { model.startOut.remove(rail) } else { model.startOut.insert(rail) }
                                      }))
            }
        }
    }

    // MARK: Genres

    /// **One list, two forms.** Which genres is set once; whether they appear as
    /// rows below or as chips above is only the form. Before, "as chips" hid the
    /// list and showed all genres of the server instead: two different sets behind
    /// one switch, and nobody understood why.
    private var genres: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingGroup(title: "Genres") {
                // The two forms are the core's options of "genreChips" (`rails`, `chips`).
                ForEach(feed.choices("genreChips")) { choice in
                    if choice.value != "rails" { SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard) }
                    form(choice.label, symbol: choice.value == "chips" ? "capsule" : "rectangle.grid.1x2",
                         an: choice.selected) { feed.choose("genreChips", choice.value) }
                }

                ForEach(model.startGenres, id: \.self) { name in
                    SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
                    GenreRow(name: name) {
                        withAnimation(Theme.reveal) {
                            model.startGenres.removeAll { $0 == name }
                        }
                    }
                    .dragBar("genre:" + name, over: $over) { source in
                        genreStore(source, on: name)
                    }
                }

                Button { navigator.openIt(.genreSelection, in: section) } label: {
                    SwiftlyRow(.navigation, symbol: "plus", title: Text("Genre hinzufügen"))
                }
                .buttonStyle(Theme.PressRow())
            }
        }
    }

    private func genreStore(_ source: String, on target: String) {
        let moved = String(source.dropFirst("genre:".count))
        guard moved != target,
              let from = model.startGenres.firstIndex(of: moved),
              let to = model.startGenres.firstIndex(of: target) else { return }
        withAnimation(Theme.reveal) {
            model.startGenres.remove(at: from)
            model.startGenres.insert(moved, at: to)
        }
    }

    /// Like the rows above: icon, title, checkmark, not smaller.
    private func form(_ title: String, symbol: String, an: Bool,
                      select: @escaping () -> Void) -> some View {
        SwiftlyRow(.listEntry, symbol: symbol, title: Text(verbatim: title), selected: an, action: select)
            .accessibilityAddTraits(an ? .isSelected : [])
    }

}

/// A chosen genre: the name, with a cross on the right to remove it.
///
/// **No swipe to delete.** That is a finger gesture; with a pointer there is
/// a button, as everywhere else in the window.
// lint-components: allow own hover/press visual, no package part mode yet (see report)
private struct GenreRow: View {
    let name: String
    var symbol = "tag"
    let remove: () -> Void

    @State private var hovers = false

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            Image(icon: symbol)
                .font(Theme.body)
                .foregroundStyle(Theme.fontQuiet)
                .frame(width: 20)
                .accessibilityHidden(true)
            // From the server, so not translated.
            Text(verbatim: name)
                .font(Theme.listTitle)
                .foregroundStyle(Theme.font)
                // Genre names come from the server; the row has a fixed minimum height, so
                // a line break would be cut off inside it.
                .lineLimit(1)
            Spacer(minLength: 12)
            Button(action: remove) {
                Image(icon: "xmark")
                    .font(Theme.small.weight(.semibold))
                    .foregroundStyle(Theme.fontQuiet)
                    .frame(width: 22, height: 22)
                    .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
            .opacity(hovers ? 1 : 0.35)
            .accessibilityLabel(Text("Entfernen"))
            Handle()
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.md)
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .background(hovers ? Theme.hoverArea : .clear)
        .contentShape(Rectangle())
        .onHover { hovers = $0 }
        .animation(Theme.timeFloat, value: hovers)
    }
}

/// A switch row with the move handle at its end; the row is a tap recognizer, not a button, so the drag still works.
private struct HandledRow<Row: View>: View {
    @ViewBuilder let row: Row

    init(@ViewBuilder row: () -> Row) { self.row = row() }

    var body: some View {
        HStack(spacing: 0) {
            row
            Handle().padding(.trailing, SwiftlyTokens.Spacing.md)
        }
    }
}

/// The three bars that say: this can be moved.
private struct Handle: View {
    var body: some View {
        Image(icon: "line.3.horizontal")
            .font(Theme.tile)
            .foregroundStyle(Theme.fontVeryQuiet)
            .frame(width: 22, height: 28)
            .accessibilityHidden(true)
    }
}

private extension View {
    /// **Drag and drop on a row.**
    ///
    /// The whole row is dragged and dropped onto another; the dragged one takes
    /// its place. The line above shows beforehand where it goes.
    func dragBar(_ identifier: String, over: Binding<String?>,
                 stash: @escaping (String) -> Void) -> some View {
        draggable(identifier)
            .overlay(alignment: .top) {
                if over.wrappedValue == identifier {
                    Rectangle().fill(Theme.accent).frame(height: 2)
                }
            }
            .dropDestination(for: String.self) { values, _ in
                over.wrappedValue = nil
                guard let source = values.first else { return false }
                stash(source)
                return true
            } isTargeted: { an in
                if an { over.wrappedValue = identifier }
                else if over.wrappedValue == identifier { over.wrappedValue = nil }
            }
    }
}

/// The small sentence under a card: an explanation, not a title.
private struct Footer: View {
    let text: LocalizedStringKey
    var body: some View {
        // 12 in `schriftSehrLeise`. "White 40%" gives 3.84:1 by calculation, too
        // little for text and explicitly forbidden.
        Text(text)
            .font(Theme.small)
            .foregroundStyle(Theme.fontVeryQuiet)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.top, SwiftlyTokens.Spacing.sm)
    }
}

/// **Choose a genre for the home page** from those the server knows. A click
/// adds it and goes back; what is already chosen is not listed here anymore.
struct GenreSelectionView: View {
    let model: AppModel
    let back: () -> Void

    @State private var all: [String] = []
    @State private var loaded = false
    /// Otherwise the page claims on every network error that the server has no
    /// genres, a statement it could not have made.
    @State private var disrupted = false

    private var free: [String] { all.filter { !model.startGenres.contains($0) } }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                SubpageHeader(title: "Genre hinzufügen", back: back)

                if disrupted, all.isEmpty {
                    DisturbHint(model: model, retry: { Task { await genresLoad() } },
                                 spacingTop: 22)
                } else if loaded, free.isEmpty {
                    Text(all.isEmpty ? "Auf deinem Server sind keine Genres hinterlegt."
                                      : "Alle Genres stehen schon auf der Startseite.")
                        .font(Theme.body)
                        .foregroundStyle(Theme.fontQuiet)
                        .padding(.top, SwiftlyTokens.Spacing.xl)
                } else if !free.isEmpty {
                    SettingGroup(title: "Auf deinem Server") {
                        ForEach(Array(free.enumerated()), id: \.element) { spot, name in
                            if spot > 0 { SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard) }
                            Button {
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
            .frame(maxWidth: Theme.readWidth, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.contentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        .scrollIndicators(.never)
        .pagesScroll()
        .task { await genresLoad() }
    }

    private func genresLoad() async {
        let fetched = await model.genres()
        disrupted = fetched == nil
        if let fetched { all = fetched }
        loaded = true
    }
}


/// **Choose a library or collection as a home row.** A click adds it and goes
/// back; what is already chosen is not listed here anymore.
struct LibrarySelectionView: View {
    let model: AppModel
    let back: () -> Void

    @State private var pick: [Item] = []
    @State private var loaded = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                SubpageHeader(title: "Bibliothek hinzufügen", back: back)

                if loaded, pick.isEmpty {
                    Text(model.views.isEmpty ? "Auf deinem Server gibt es keine Bibliotheken."
                                             : "Alle Bibliotheken und Sammlungen stehen schon auf der Startseite.")
                        .font(Theme.body)
                        .foregroundStyle(Theme.fontQuiet)
                        .padding(.top, SwiftlyTokens.Spacing.xl)
                } else if !pick.isEmpty {
                    SettingGroup(title: "Auf deinem Server") {
                        ForEach(Array(pick.enumerated()), id: \.element.id) { spot, item in
                            if spot > 0 { SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard) }
                            Button {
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
            .frame(maxWidth: Theme.readWidth, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.contentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        .scrollIndicators(.never)
        .pagesScroll()
        .task {
            pick = await model.startSelection()
            loaded = true
        }
    }
}

/// The look being worn, its name and "Change" in the accent, on one row.
// lint-components: allow own hover/press visual, no package part mode yet (see report)
private struct CurrentLookRow: View {
    let look: Look
    @State private var hovers = false

    var body: some View {
        Button { GiftFlow.shared.openLooksOnHome() } label: {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                SwiftlyLookCard(look: look, size: 32)
                Text(look.name)
                    .font(Theme.listTitle)
                    .foregroundStyle(Theme.font)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text("Ändern")
                    .font(Theme.listTitle)
                    .foregroundStyle(Theme.accent)
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.md)
            .frame(maxWidth: .infinity, minHeight: 52)
            .background(hovers ? Theme.hoverArea : .clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovers = $0 }
        .accessibilityLabel(Text("Dein Look: \(look.name)"))
        .accessibilityHint(Text("Ändern"))
    }
}
