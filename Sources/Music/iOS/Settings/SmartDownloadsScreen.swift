import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

/// **Smart Downloads**, the subpage behind Einstellungen > Offline: how much music the device keeps by itself, which
/// kinds, and how it is going.
///
/// Made from the Player's settings parts like the page it hangs from (`SettingGroup`, `ChoiceRow`, `ValueRow`,
/// `SelectionSheet`, `Footer`, `fadingUnderSubpageHeader`). The core words every text and decides the state
/// (`SmartDownloadsState`: one enum, each case has its look below); this file formats the bytes and lays it out. The
/// budget is a row of chips, the kinds are switches that dim while the budget is off.
struct SmartDownloadsScreen: View {
    @Environment(\.wide) private var wide

    private let session = AppCore.shared.session

    private var model: SmartDownloadsModel { session.smartDownloads }
    private var view: SmartDownloadsView { model.view }
    private var settings: MusicSettingsModel { session.settings }
    private var on: Bool { view.settings.budget != .off }

    var body: some View {
        MusicSubpage(title: view.title) {
            status
            budget
            kinds
            Footer(Text(verbatim: view.footer))
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, SwiftlyTokens.Spacing.sm)
        }
        .onAppear { model.foreground() }
    }

    // MARK: Status

    /// One card: the state with its picture, then (when something is kept) the bar and "x von y", then the user's own downloads.
    private var status: some View {
        CardView {
            RowsLayout(symbol: MusicSettingsWords.symbol(view.state), title: Text(verbatim: view.status),
                       under: counts, dimmedDown: view.state == .off) {
                right
            }
            .accessibilityElement(children: .combine)
            if on {
                SwiftlyProgress(view.fraction, mode: .row)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.bottom, 16)   // token-lint: allow bar to the card edge
                    .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: view.fraction)   // token-lint: allow
                    .accessibilityHidden(true)
            }
            SheetLine()
            RowsLayout(symbol: "arrow.down.circle", title: Text(verbatim: view.manualLabel),
                       under: nil, dimmedDown: false) {
                Text(verbatim: MusicSettingsWords.size(view.manualBytes)).growing(15).foregroundStyle(Theme.font)
            }
            .accessibilityElement(children: .combine)
        }
        // The page title above already says "Smart Downloads": the card needs no heading of its own.
        .padding(.top, 44)   // token-lint: allow clears the pinned header, no token yet
    }

    /// "1,2 GB von 5 GB" while a budget is on (and "x von y Songs" is already in the core's status while it loads).
    private var counts: Text? {
        guard on else { return nil }
        return Text("\(MusicSettingsWords.size(view.autoBytes)) von \(MusicSettingsWords.size(view.budgetBytes))")
    }

    /// What stands at the right of the status line: a spinner while it plans, a retry where it failed.
    @ViewBuilder
    private var right: some View {
        switch view.state {
        case .planning:
            ProgressView().tint(Theme.font)
        case .error:
            Button { model.refresh() } label: {
                Text("Erneut versuchen").growing(15).foregroundStyle(Theme.font)   // token-lint: allow as ValueRow's value
            }
            .buttonStyle(Theme.PressButton())
        default:
            EmptyView()
        }
    }

    // MARK: Budget and kinds

    /// The budget choices as chips under the group title, no sheet.
    private var budget: some View {
        VStack(alignment: .leading, spacing: 0) {
            GroupsTitle(verbatim: view.budgetTitle)
                .padding(.horizontal, Theme.margin(wide: wide) - Theme.edgeSpacing)
                .padding(.top, Theme.groupTop)
                .padding(.bottom, 2)   // token-lint: allow as SettingGroup's title to content
            QuietChipRow(items: view.budgetChoices.map { ($0.budget, $0.label, $0.selected) }) { settings.setSmartBudget($0) }
                .accessibilityIdentifier("smart-budget-chips")
        }
    }

    private var kinds: some View {
        SettingGroup(title: "Was geladen wird") {
            ForEach(Array(view.kindChoices.enumerated()), id: \.element.kind) { index, choice in
                if index > 0 { SheetLine() }
                ChoiceRow(symbol: MusicSettingsWords.symbol(choice.kind), title: Text(verbatim: choice.label),
                          an: Binding(get: { choice.on }, set: { settings.setSmartKind(choice.kind, on: $0) }))
                    .disabled(!on)
            }
        }
    }
}
