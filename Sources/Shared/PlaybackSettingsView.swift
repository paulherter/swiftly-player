#if os(iOS) && canImport(SwiftlyDesign)
import SwiftlyDesign
#endif
import JellyfinKit
import SwiftlyCore
import SwiftUI

/// Everything about playback.
///
/// Deliberately separate from Settings: that holds what concerns the app,
/// appearance and server. If quality were in both places, you would have to guess
/// which one applies.
struct PlaybackSettingsView: View {
    let model: AppModel

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @Environment(\.padColumnRoot) private var padColumnRoot
    @Environment(\.settingsWindow) private var settingsWindow
    @State private var openList: ListKind?
    /// Which list is **shown**; stays after closing.
    ///
    /// **Without this nothing slides out.** If the content hangs on `openList`, it
    /// disappears at the very moment the motion should start. SwiftUI then has
    /// nothing left to move and fades.
    ///
    /// **Set from the start, not on first open.** Otherwise the card would be inserted
    /// and opened in the same pass the first time, and something that is just being
    /// created cannot slide in from below. With an initial value it hangs there from
    /// the beginning, off screen, and only `openList` changes.
    @State private var shownList: ListKind? = .audio

    private enum ListKind: String, Identifiable {
        case quality, audio = "ton", subtitle = "untertitel", skip
        var id: String { rawValue }
    }

    var body: some View {
        ZStack(alignment: .top) {
            // The same background as every other page. It was briefly its own
            // (`gruppengrund`) because pure black under a card made the whole travel
            // distance at once; since the background is #101010 the jump is a fifth of that
            // and needs no exception.
            PageGround()
            // Title beside the arrow, not below it; see `SettingsView`.
            ScrollView { content.modifier(FirstGroupTrim()) }
                .scrollIndicators(.hidden)
                .fadingUnderSubpageHeader(title: String(localized: "Wiedergabe")) { back() }
            sheet
        }
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Not in the iPad profile's right column: that is one phone-like column already (element-18 „Wiedergabe“).
            // Nor in the Mac's settings, whose groups are one column.
            if wide && !padColumnRoot && !settingsWindow {
                // **Zero, since the groups are cards.** Each card already carries `Theme.rand` on
                // left and right; with 56 in between there were 112 pt between two cards, and
                // they are too narrow for that. The cards carry the spacing themselves now.
                HStack(alignment: .top, spacing: 0) {
                    VStack(alignment: .leading, spacing: 0) {
                        quality
                        language
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    behavior.frame(maxWidth: .infinity, alignment: .leading)
                }
            } else {
                quality
                language
                behavior
            }

        }
        .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
    }

    /// The rows, their texts, dimming and validation come from the Rust core; symbols and layout
    /// stay here.
    private let feed = SettingsRowsFeed.shared

    /// A switch row of the core. Dimmed (and not operable) is the core's decision: "Always Direct
    /// Play" is fixed on when the server cannot convert.
    @ViewBuilder private func switchRow(_ key: String) -> some View {
        if let row = feed.treeRows(.playback, model)[key], (row.showsOn.phone || row.showsOn.tablet) {
            SwiftlyRow(.toggle, symbol: SettingsRowsFeed.symbol(key), title: Text(verbatim: row.title),
                      under: row.under.map { Text(verbatim: $0) }, isOn: feed.binding(key))
                .disabled(!row.enabled)
        }
    }

    /// A row with a value that opens the list of its key.
    @ViewBuilder private func listRow(_ key: String, _ kind: ListKind) -> some View {
        if let row = feed.row(key) {
            SwiftlyRow(.navigation, symbol: SettingsRowsFeed.symbol(key), title: row.titleText, under: row.underText,
                     value: feed.shown(key), dimmed: !row.enabled,
                     action: row.enabled ? { openIt(kind) } : nil)
        }
    }

    /// The core's tree page of playback: the merged pickers "Qualität" and "Sprungweite" live there.
    private func treeChoice(_ key: String) -> (title: String, shown: String, options: [SwiftlyCore.SettingsOption], selected: String, enabled: Bool)? {
        guard let page = feed.core.page(.playback, input: SettingsTreeFacts.make(model)) else { return nil }
        for section in page.sections {
            for row in section.rows where row.key == key {
                if case .choice(let selected, let shown, let options) = row.control {
                    return (row.title, shown, options, selected, row.enabled)
                }
            }
        }
        return nil
    }

    private func treeLink(_ key: String) -> (title: String, value: String?)? {
        guard let page = feed.core.page(.playback, input: SettingsTreeFacts.make(model)) else { return nil }
        for section in page.sections {
            for row in section.rows where row.key == key {
                if case .link(_, let value, _) = row.control { return (row.title, value) }
            }
        }
        return nil
    }

    @ViewBuilder private func treeRow(_ key: String, _ kind: ListKind, symbol: String) -> some View {
        if let row = treeChoice(key) {
            SwiftlyRow(.navigation, symbol: symbol, title: Text(verbatim: row.title), value: row.shown,
                     dimmed: !row.enabled, action: row.enabled ? { openIt(kind) } : nil)
                .inWindow(.menu(entries(key).map(\.choice)))
        }
    }

    /// R5 "Bild und Ton": quality, sound, subtitles, subtitle look.
    private var quality: some View {
        SettingGroup(title: "Bild und Ton") {
            treeRow("quality", .quality, symbol: "speedometer")
            treeRow("tonSprache", .audio, symbol: SettingsRowsFeed.symbol("tonSprache"))
            treeRow("subtitles", .subtitle, symbol: SettingsRowsFeed.symbol("utSprache"))
            // The page for size, colour, outline and so on (spec: subtitle look, section 1).
            PlacePushLink(value: SubtitleLookRoute()) {
                // Title and summary from the core's tree page ("Untertitel-Aussehen").
                if let row = treeLink("utAussehen") {
                    SwiftlyRow(.navigation, symbol: SettingsRowsFeed.symbol("utAussehen"), title: Text(verbatim: row.title),
                             value: row.value)
                }
            }
            .buttonStyle(Theme.PressRow())
        }
    }

    private var language: some View { EmptyView() }

    /// R5 "Ablauf" then "Im Player".
    private var behavior: some View {
        VStack(alignment: .leading, spacing: 0) {
        SettingGroup(title: "Ablauf") {
            switchRow("naechsteAuto")
            switchRow("introAbspannAuto")
            switchRow("naechsteKnopfAus")
            treeRow("skip", .skip, symbol: "gobackward")
        }
        SettingGroup(title: "Im Player") {
            // Moved here from Darstellung; missing on iPad on purpose, see `Orientierung`: the core
            // leaves the row out when it cannot be locked here.
            if feed.treeRows(.playback, model)["querformatFest"].map { $0.showsOn.phone || $0.showsOn.tablet } == true {
                switchRow("querformatFest")
            }
            // Shows what playback does, changes nothing about it. Off until someone looks for it.
            switchRow("technikschild")
            // "Endet um 18:38" instead of the remaining time; off by default (`PlayerEndTime`).
            switchRow("endzeitImPlayer")
        }
        }
    }

    /// Open the sheet: set the content first, **then** show it, in two passes, not
    /// one.
    ///
    /// **Otherwise the card measures itself while it is already moving.** Both lines
    /// used to stand one after the other and landed in the same update: the card got
    /// its content and its motion at once. But its height is what the motion depends
    /// on. On the **first** open it was zero (there was no content yet), so the
    /// section was already in place while the rest slid in.
    ///
    /// After that it was no longer noticeable because the previous content stays and
    /// the height was roughly right. Switching from a long to a short list would have
    /// brought it back.
    ///
    /// The `Task` delays showing by one pass: in between, the card is measured once
    /// with its new content, closed and invisible. That costs one frame build and
    /// nothing else.
    private func openIt(_ list: ListKind) {
        shownList = list
        Task { @MainActor in openList = list }
    }

    /// Close, and the content stays, permanently.
    ///
    /// **No timer anymore.** `shownList` used to be cleared after 400 ms; until
    /// then a piece of the card stayed visible at the bottom and then vanished
    /// abruptly. The card is now only moved, so it is outside as soon as the motion
    /// is over and there is nothing to clean up. What remains is a list in memory,
    /// which costs nothing.
    private func closeSheet() {
        openList = nil
    }

    /// **One sheet, not five.**
    ///
    /// There was a `switch` over `shownList`, and each case built its own
    /// `SwiftlySheet` with its own generic type (`Bitrate`, `LanguageSelection`, `Span`).
    /// To SwiftUI those are **different views**: on a switch the old one is removed
    /// and a new one inserted, and it is born with `opened == true`. The card then
    /// sits in place immediately and the slide-up is skipped.
    ///
    /// It was visible exactly when you were fast enough: close, immediately tap the
    /// next, and nothing slid up. If you were slow it happened to be right, because
    /// the old view was already gone and the difference went unnoticed.
    ///
    /// The same rule as "never in an `if opened`", only as a `switch`. Hence **one**
    /// sheet over a common row: the identity stays, only the content changes.
    private var sheet: some View {
        SwiftlySheet(opened: Binding(get: { openList != nil },
                                    set: { if !$0 { closeSheet() } }),
                     title: sheetTitle,
                     entries: sheetEntries,
                     label: { $0.text },
                     isSelected: { $0.selected },
                     select: { $0.perform() })
    }

    private var sheetKey: String? {
        switch shownList {
        case .quality: "quality"
        case .audio: "tonSprache"
        case .subtitle: "subtitles"
        case .skip: "skip"
        case nil: nil
        }
    }

    private var sheetTitle: LocalizedStringKey {
        guard let key = sheetKey else { return "" }
        if let row = treeChoice(key) { return LocalizedStringKey(row.title) }
        return feed.row(key).map { LocalizedStringKey($0.title) } ?? ""
    }

    /// The options are the core's (labels and order), validated there when picked.
    private var sheetEntries: [SelectionEntry] { sheetKey.map(entries) ?? [] }

    private func entries(_ key: String) -> [SelectionEntry] {
        if let row = treeChoice(key) {
            return row.options.map { option in
                SelectionEntry(id: key + option.value, text: option.label, selected: option.value == row.selected) {
                    feed.choose(key, option.value)
                }
            }
        }
        return feed.options(key).map { option in
            SelectionEntry(id: key + option.value, text: option.label, selected: option.selected) {
                feed.choose(key, option.value)
            }
        }
    }

}


/// A row in a selection sheet, regardless of what it selects.
///
/// **So that there is only one sheet.** The five lists carry different generic
/// types; without a common row they would be five different views, and every
/// switch would remove one and insert the other; see `sheet`.
struct SelectionEntry: Identifiable {
    let id: String
    let text: String
    let selected: Bool
    let perform: () -> Void

    /// The same entry in the menu of a row (the Mac's settings window).
    var choice: SwiftlyRowChoice { SwiftlyRowChoice(id: id, text: text, selected: selected, perform: perform) }
}


