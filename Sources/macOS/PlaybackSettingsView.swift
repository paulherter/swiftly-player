import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// Playback: quality, language, behavior.
///
/// Groups, order and texts match the iPhone version. The values come from
/// `Wiedergabewahlen` and `SpeedLevels`, not from separate lists here.
///
/// Only difference: the value list expands **below the row** instead of as a
/// bottom sheet (selection stays in place).
struct PlaybackSettingsView: View {
    let model: AppModel
    let back: () -> Void

    @State private var openList: ListKind?
    @Environment(Navigator.self) private var navigator
    @Environment(\.section) private var section

    enum ListKind { case quality, audio, subtitles, skip }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                SubpageHeader(title: "Wiedergabe", back: back)

                // **One column, as the iPad's page** (it stands beside the profile list there): Bild und Ton, Ablauf,
                // Im Player, one under the other.
                imageAndSound
                flow
                inPlayer
            }
            .frame(maxWidth: Theme.readWidth, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.contentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        .scrollIndicators(.never)
        // **The milky bar at the top edge.** macOS 26 adds it over every scroll view by
        // itself; it is not in our code. Over the image it was barely visible, on a plain
        // background to the left it showed as a bar. Anything the framework adds unasked
        // has to be switched off just like anything we add ourselves.
        .pagesScroll()
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
    }

    // MARK: Groups

    /// The rows of the core's tree page "Wiedergabe" (titles, second lines, choices as the design draws them); the symbols and the
    /// groups stay here. Writes go through the feed with the same keys.
    private let feed = SettingsRowsFeed.shared
    private var rows: [String: SwiftlyCore.SettingsTreeRow] { feed.treeRows(.playback, model) }

    @ViewBuilder private func switchRow(_ key: String, _ symbol: String) -> some View {
        if let row = rows[key], row.showsOn.desktop {
            SwiftlyRow(.toggle, symbol: symbol, title: Text(verbatim: row.title), under: row.under.map { Text(verbatim: $0) }, isOn: feed.binding(key))
                .disabled(!row.enabled)
        }
    }

    /// A row with a value whose list opens below it.
    @ViewBuilder private func listRow(_ key: String, _ symbol: String, _ kind: ListKind) -> some View {
        if let row = rows[key], row.showsOn.desktop, case .choice(let selected, let shown, let options) = row.control {
            SwiftlyRow(.navigation, symbol: symbol, title: Text(verbatim: row.title), under: row.under.map { Text(verbatim: $0) },
                      value: shown, action: { toggle(kind) })
                .disabled(!row.enabled)
                .opacity(row.enabled ? 1 : 0.4)
            if openList == kind {
                ValuesList(entries: options.map { FeedChoice(value: $0.value, label: $0.label, selected: $0.value == selected) },
                           label: { $0.label }, isSelected: { $0.selected },
                           select: { feed.choose(key, $0.value); close() })
            }
        }
    }

    private struct FeedChoice: Identifiable {
        let value: String
        let label: String
        let selected: Bool
        var id: String { value }
    }

    /// R5 "Bild und Ton": quality, sound, subtitles, subtitle look.
    private var imageAndSound: some View {
        SettingGroup(title: "Bild und Ton") {
            listRow("quality", "speedometer", .quality)
            listRow("tonSprache", SettingsRowsFeed.symbol("tonSprache"), .audio)
            listRow("subtitles", SettingsRowsFeed.symbol("utSprache"), .subtitles)
            SwiftlyRow(.navigation, symbol: SettingsRowsFeed.symbol("utAussehen"), title: Text(verbatim: rows["utAussehen"]?.title ?? ""),
                      value: rows["utAussehen"].flatMap { if case .link(_, let v, _) = $0.control { v } else { nil } } ?? "",
                      action: { navigator.openIt(.subtitleLook, in: section) })
        }
    }

    private var flow: some View {
        SettingGroup(title: "Ablauf") {
            switchRow("naechsteAuto", SettingsRowsFeed.symbol("naechsteAuto"))
            switchRow("introAbspannAuto", SettingsRowsFeed.symbol("introAbspannAuto"))
            switchRow("naechsteKnopfAus", SettingsRowsFeed.symbol("naechsteKnopfAus"))
            listRow("skip", "gobackward", .skip)
        }
    }

    private var inPlayer: some View {
        SettingGroup(title: "Im Player") {
            switchRow("technikschild", SettingsRowsFeed.symbol("technikschild"))
            switchRow("endzeitImPlayer", SettingsRowsFeed.symbol("endzeitImPlayer"))
        }
    }

    private func toggle(_ list: ListKind) {
        withAnimation(Theme.leap) {
            openList = openList == list ? nil : list
        }
    }

    private func close() {
        withAnimation(Theme.leap) { openList = nil }
    }
}
