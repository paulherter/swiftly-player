import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// **"Meine Anfragen"**: what the account asked Seerr for, with a filter row, the state of each title in the core's
/// words, a progress bar where it is on its way, and "Zurückziehen" for an own request that still waits.
///
/// The page comes in as a whole once the first answer is there (nothing pops in on its own); the rows are plain
/// rows with no separators, like the download list. Nothing is decided here: the core hands over rows, pills,
/// the quota line and whether anything may be withdrawn.
struct RequestsView: View {
    let model: AppModel
    /// Inside the Verwaltung page ("Meine Anfragen" section): no header or scrolling of its own.
    var embedded = false

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var flow = SeerrRequestsFlow()
    /// The core's admin screen behind a request's detail card (read, withdraw); the list reads again when it changes.
    @State private var detailFlow = SeerrAdminFlow()

    var body: some View {
        if embedded {
            // In a stack: `content` is empty until the first answer, and a modifier on an empty view never appears, so
            // its `.task` never ran and the page stayed blank (no rows, no empty state).
            VStack(alignment: .leading, spacing: 0) { content }
                .opacity(flow.settled ? 1 : 0)
                .animation(Theme.reveal, value: flow.settled)
                .task { await flow.load(model) }
        } else {
            page
        }
    }

    private var page: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            ScrollView {
                if flow.settled {
                    content.transition(.opacity)
                } else {
                    SwiftlyStatusPage(.loading, title: Text("Wird geladen")).frame(minHeight: 420)
                }
            }
            .scrollIndicators(.hidden)
            .animation(Theme.reveal, value: flow.settled)
            .fadingUnderSubpageHeader(title: String(localized: "Meine Anfragen")) { back() }
            .swiftlyRefreshable { await flow.load(model) }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task { await flow.load(model) }
    }

    @ViewBuilder private var content: some View {
        if let info = flow.info, info.load == .content || info.load == .loading {
            VStack(alignment: .leading, spacing: 0) {
                pills(info)
                if let quota = info.quotaSummary {
                    QuotaLine(text: quota)
                        .padding(.horizontal, Theme.margin(wide: wide))
                        .padding(.bottom, SwiftlyTokens.Spacing.xs)
                }
                ForEach(info.rows) { row in
                    RequestEntry(row: row,
                               detail: RequestDetailView(model: model, flow: detailFlow, id: row.id,
                                                         changed: { Task { await flow.load(model) } }),
                               withdraw: { Task { await withdraw(row.id) } })
                        .transition(.opacity)
                }
            }
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            // The row that was withdrawn closes up with the page's change motion.
            .animation(Theme.reveal, value: info.rows.map(\.id))
            .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        } else if flow.settled {
            nothing(flow.info)
        }
    }

    private func pills(_ info: SwiftlyCore.SeerrRequestsInfo) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                // A chip with nothing behind it stays out (Funde-2 row 8), unless it is the chosen one.
                ForEach(info.pills.filter { $0.count > 0 || $0.selected }, id: \.pill) { pill in
                    AppParts.chip("\(pill.title) \(pill.count)", selected: pill.selected) {
                        Theme.jerk(.lightweight)
                        withAnimation(Theme.reveal) { flow.select(pill.pill) }
                    }
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
        .padding(.vertical, SwiftlyTokens.Spacing.md)
    }

    /// Empty list, no Seerr, or Seerr does not answer: one calm block, no list.
    @ViewBuilder private func nothing(_ info: SwiftlyCore.SeerrRequestsInfo?) -> some View {
        if let error = info?.error, info?.load == .offline || info?.load == .failed {
            SwiftlyStatusPage(.offline, symbol: "wifi.slash", title: "Seerr antwortet gerade nicht", text: LocalizedStringKey(error),
                       quiet: ("Erneut versuchen", { Task { await flow.load(model) } }))
                .frame(minHeight: 420)
        } else {
            SwiftlyStatusPage(symbol: "tray", title: "Noch nichts angefragt",
                       text: "Was du bei Seerr anfragst, steht hier mit seinem Stand.")
                .frame(minHeight: 420)
        }
    }

    private func withdraw(_ id: Int64) async {
        Theme.jerk(.medium)
        await flow.withdraw(id)
    }
}

/// One request: poster, title, "Film" / "Serie · Staffel 2", the state in the core's words with its symbol, a
/// capsule bar while it is being fetched, and the withdraw pill on an own waiting request.
private struct RequestEntry: View {
    let row: SwiftlyCore.SeerrRequestRow
    let detail: RequestDetailView
    let withdraw: () -> Void

    @Environment(\.wide) private var wide

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
            // The poster and the words open the request's detail card; "Zurückziehen" is a sibling of the link.
            NavigationLink { detail } label: { summary }
                .buttonStyle(Theme.PressRow())
            if row.canWithdraw {
                AppParts.chip(String(localized: "Zurückziehen"), symbol: "arrow.uturn.backward", action: withdraw)
                    .padding(.leading, SwiftlyPartsTheme.posterLineIndent)
            }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.vertical, SwiftlyTokens.Spacing.sm)
    }

    private var summary: some View {
        SwiftlyPosterRow(title: row.title, poster: {
            Picture(url: row.poster.flatMap { URL(string: $0) }, corner: Theme.cornerTile)
        }, lines: {
            Text(verbatim: meta)
                .growing(12)
                .foregroundStyle(Theme.fontVeryQuiet)
                .lineLimit(1)
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                Image(icon: row.badge.symbol, size: 11)
                    .font(.app(size: SwiftlyTokens.TypeScale.labelIndex.size, weight: .semibold))
                    .accessibilityHidden(true)
                Text(verbatim: row.badge.line)
                    .growing(13, .medium)
                    .lineLimit(2)
            }
            .foregroundStyle(row.badge.kind.tint)
            if let progress = row.badge.progress {
                AppParts.bar(Double(progress), round: true)
                    .padding(.top, SwiftlyTokens.Spacing.xs)
            }
        })
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    private var meta: String {
        let art = row.art == "tv" ? String(localized: "Serie") : String(localized: "Film")
        return [art, row.detail].compactMap { $0 }.joined(separator: " · ")
    }
}
