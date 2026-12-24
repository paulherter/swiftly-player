import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// **"Verwaltung"**: the tabs "Anfragen" and "Probleme" (each only with its right), the filter row, and one row per
/// request with "Freigeben" / "Ablehnen" (and "Nochmal" on a failed one). A row opens the request's detail card.
///
/// Nothing is decided here: the core hands over the tabs with their counts, the pills, the rows and which verbs
/// each row offers; the page comes in as a whole once the first answer is there.
struct AdminQueueView: View {
    let model: AppModel
    /// Inside the Verwaltung page: only the request queue, no header, tabs or scrolling of its own (the hub has them).
    var embedded = false

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var flow = SeerrAdminFlow()
    @State private var tab = 0
    @State private var declining: SwiftlyCore.SeerrRequestRow?
    @State private var declineOpen = false

    private var current: SwiftlyCore.AdminTab? {
        flow.tabs.indices.contains(tab) ? flow.tabs[tab].tab : flow.tabs.first?.tab
    }

    var body: some View {
        if embedded {
            content
                .arrives(flow.settled)
                .hubSheet(id: "decline") { DeclineHost(opened: $declineOpen, title: declining?.title ?? "") { decline() } }
                .task { await flow.load(model) }
        } else {
            page
        }
    }

    private func decline() {
        guard let row = declining else { return }
        Task { await flow.decline(row.id) }
    }

    private var page: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            ScrollView {
                content
                    .arrives(flow.settled)
            }
            .scrollIndicators(.hidden)
            .fadingUnderSubpageHeader(title: String(localized: "Verwaltung")) { back() }
            .swiftlyRefreshable { await flow.load(model) }

            DeclineHost(opened: $declineOpen, title: declining?.title ?? "") {
                guard let row = declining else { return }
                Task { await flow.decline(row.id) }
            }
            .zIndex(20)
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task { await flow.load(model) }
    }

    @ViewBuilder private var content: some View {
        if flow.settled, !flow.connected || flow.tabs.isEmpty {
            SwiftlyStatusPage(symbol: "tray", title: "Nichts zu verwalten",
                       text: "Hier erscheint, worüber du bei Seerr entscheidest.")
                .frame(minHeight: 420)
        } else {
            VStack(alignment: .leading, spacing: 0) {
                if flow.tabs.count > 1, !embedded {
                    PageTab(title: flow.tabs.map { LocalizedStringKey("\($0.title) \($0.count.formatted())") }, selected: $tab)
                        .padding(.bottom, SwiftlyTokens.Spacing.xs)
                }
                switch embedded ? .requests : current {
                case .requests: queue
                case .issues: AdminIssuesContent(model: model, flow: flow)
                case nil: EmptyView()
                }
            }
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    @ViewBuilder private var queue: some View {
        if let error = flow.queueError {
            SwiftlyStatusPage(.offline, symbol: "wifi.slash", title: "Seerr antwortet gerade nicht", text: LocalizedStringKey(error),
                       quiet: ("Erneut versuchen", { Task { await flow.load(model) } }))
                .frame(minHeight: 420)
        } else if let info = flow.queue {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    ForEach(info.pills, id: \.pill) { pill in
                        AppParts.chip("\(pill.title) \(pill.count)", selected: pill.selected) {
                            Theme.jerk(.lightweight)
                            withAnimation(Theme.reveal) { flow.selectPill(pill.pill) }
                        }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            .padding(.vertical, SwiftlyTokens.Spacing.md)
            if info.rows.isEmpty {
                SwiftlyStatusPage(symbol: "checkmark.circle", title: "Nichts zu entscheiden",
                           text: "Neue Anfragen erscheinen hier.")
                    .frame(minHeight: 320)
            }
            ForEach(info.rows) { row in
                AdminQueueEntry(
                    row: row,
                    detail: RequestDetailView(model: model, flow: flow, id: row.id),
                    approve: { Theme.jerk(.medium); Task { await flow.approve(row.id) } },
                    decline: { declining = row; declineOpen = true },
                    retry: { Theme.jerk(.medium); Task { await flow.retry(row.id) } })
                    .transition(.swiftlyFadeAsOne)
            }
            // A row that left the filter closes up with the page's change motion.
            .animation(Theme.reveal, value: info.rows.map(\.id))
        } else if flow.settled {
            // Seerr answered, but the queue is not this account's (any more).
            SwiftlyStatusPage(symbol: "tray", title: "Nichts zu verwalten",
                       text: "Hier erscheint, worüber du bei Seerr entscheidest.")
                .frame(minHeight: 420)
        }
    }
}

/// One request of the queue: poster, title, who asked and what, its state, and the verbs the core allows.
/// The poster and words open the detail card; the verbs are siblings of that link, never inside it.
private struct AdminQueueEntry: View {
    let row: SwiftlyCore.SeerrRequestRow
    let detail: RequestDetailView
    let approve: () -> Void
    let decline: () -> Void
    let retry: () -> Void

    @Environment(\.wide) private var wide

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            // The verbs stand in the text column at the poster's foot (Emil pass 1, #10): no dead band under the status line,
            // and every row is as tall as its poster. They stay siblings of the link, never inside it.
            ZStack(alignment: .bottomLeading) {
                NavigationLink { detail } label: { summary }
                    .buttonStyle(Theme.PressRow())
                if row.work != .working, row.canApprove || row.canDecline || row.canRetry { verbs }
            }
            if row.work == .working {
                Text(verbatim: row.workText ?? "")
                    .font(.app(size: SwiftlyTokens.TypeScale.captionDefault.size, weight: .medium))
                    .foregroundStyle(Theme.accent)
                    .padding(.leading, SwiftlyPartsTheme.posterLineIndent)
            } else if row.work == .failed, let text = row.workText {
                Text(verbatim: text)
                    .font(Theme.small)
                    .foregroundStyle(Theme.error)
                    .padding(.leading, SwiftlyPartsTheme.posterLineIndent)
            }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.vertical, SwiftlyTokens.Spacing.sm)
        .accessibilityElement(children: .contain)
    }

    private var verbs: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            if row.canApprove {
                AppParts.chip(String(localized: "Freigeben"), symbol: "checkmark", action: approve)
                    .accessibilityIdentifier("approve-\(row.id)")
            }
            if row.canDecline {
                AppParts.chip(String(localized: "Ablehnen"), symbol: "xmark", action: decline)
                    .accessibilityIdentifier("decline-\(row.id)")
            }
            if row.canRetry {
                AppParts.chip(String(localized: "Nochmal"), symbol: "arrow.clockwise", action: retry)
                    .accessibilityIdentifier("retry-\(row.id)")
            }
        }
        .padding(.leading, SwiftlyPartsTheme.posterLineIndent)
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
        return [art, row.detail, row.requestedBy].compactMap { $0 }.joined(separator: " · ")
    }
}
