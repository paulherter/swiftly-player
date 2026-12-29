import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// **Profile > "Verwaltung" / "Meine Anfragen" on the TV**: the one row the core decides (`ManagementEntryFlow`) and
/// the page behind it, a row of focusable tabs over the core's sections (one section alone: no tab row). The sections
/// and their words come from the core; this file only draws them for the remote.
struct TVManagementEntry: View {
    let model: AppModel
    let open: (ManagementHubRoute) -> Void

    @State private var flow = ManagementEntryFlow()

    var body: some View {
        // A stack, not a `Group`: the content is empty until the first answer, and a modifier on an empty view never appears, so its `.task` never ran.
        VStack(spacing: 0) {
            if let entry = flow.shown(model.session) {
                SwiftlyRow(.choice, symbol: entry.kind == .admin ? "speedometer" : "arrow.down.circle", name: entry.title, value: entry.kind == .admin && entry.count > 0 ? "\(entry.count)" : nil) {
                    open(ManagementHubRoute(entry))
                }
                .transition(.opacity)
            }
        }
        .animation(Theme.reveal, value: flow.shown(model.session))
        .task(id: "\(model.seerr.connected)-\(model.seerr.carries)") {
            await flow.load(model)
            await flow.follow(model)
        }
    }
}

struct TVManagementHub: View {
    let model: AppModel
    let route: ManagementHubRoute
    let close: () -> Void

    @State private var selected = 0
    /// A route from the stored row has no sections yet; the hub asks itself (`ManagementHubResolution`).
    @State private var resolution: ManagementHubResolution
    @FocusState private var focusedTab: Int?
    /// Height of the strip under the tabs where a scrolled list fades out (the gap the list starts below).
    private static let listFade: CGFloat = 36

    init(model: AppModel, route: ManagementHubRoute, close: @escaping () -> Void) {
        self.model = model
        self.route = route
        self.close = close
        _resolution = State(initialValue: ManagementHubResolution(route))
    }

    private var current: ManagementHubRoute { resolution.route(fallback: route) }

    private var section: ManagementHubRoute.Section? {
        current.sections.indices.contains(selected) ? current.sections[selected] : current.sections.first
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: current.title)
                    .font(Theme.titleLarge)
                    .foregroundStyle(Theme.font)
                if current.sections.count > 1 {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                        ForEach(Array(current.sections.enumerated()), id: \.offset) { index, item in
                            Button { withAnimation(Theme.reveal) { selected = index } } label: {
                                Text(verbatim: item.count > 0 ? "\(item.title) \(item.count)" : item.title)
                                    .font(Theme.body)
                                    .padding(.horizontal, SwiftlyTokens.TV.Spacing.lg).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
                            }
                            .buttonStyle(HubTabStyle(selected: index == selected))
                            .focused($focusedTab, equals: index)
                        }
                    }
                    .focusSection()
                    .padding(.top, SwiftlyTokens.TV.Spacing.md)
                }
                if resolution.isLoading {
                    SwiftlySpinner()
                        .frame(maxWidth: .infinity, minHeight: 240)
                        .accessibilityHidden(true)
                }
                Group {
                    if let section {
                        switch section.kind {
                        case "requests":
                            if section.manage { TVAdminQueue(model: model) } else { TVMyRequests(model: model) }
                        case "issues": TVAdminIssues(model: model)
                        case "server": TVServerAdmin(model: model)
                        default: SwiftlyStatusPage(symbol: "tray", title: LocalizedStringKey(section.title))
                        }
                    }
                }
                .id(section?.kind)
                // The list fades out in a strip under the tabs, so a scrolled row never runs over the title or the tabs.
                .fadesUnderHeader(Self.listFade)
            }
            .padding(.horizontal, Theme.edgePage)
            .padding(.top, Theme.edgeTop)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        .onExitCommand { close() }
        .task {
            if resolution.isLoading {
                guard let ready = await ManagementHubResolution.load(model) else { close(); return }
                resolution = .ready(ready)
            }
            // The numbers on the tabs follow every verdict and withdrawal below them.
            await ManagementEntryFlow.changes(model) { resolution = .ready(ManagementHubRoute($0)) }
        }
        .defaultFocus($focusedTab, current.sections.count > 1 ? 0 : nil)
        #if DEBUG
        .onAppear {
            // Proof hook: `-SwiftlyOpenManagementTab issues|server|requests` starts on that section.
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyOpenManagementTab"), at + 1 < args.count,
                  let index = current.sections.firstIndex(where: { $0.kind == args[at + 1] }) else { return }
            selected = index
        }
        #endif
        .accessibilityIdentifier("management-hub")
    }
}

struct HubTabStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    let selected: Bool
    @Environment(\.isFocused) private var focused

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            // **White means the focus, and only the focus**: the open tab rests on the lighter surface of a chosen filter, so two white
            // tabs never stand side by side.
            .foregroundStyle(focused ? Theme.reason : Theme.font)
            // A plain surface, not the chips' glass: these buttons also stand in lists that fade under a mask, and glass in a
            // masked group has nothing behind it to work on. The page's ground is one flat colour, so it looks the same.
            .background(Capsule().fill(focused ? Theme.focusWhite
                                               : (selected ? SwiftlyTokens.Colors.baseWhite.color.opacity(SwiftlyTVLook.chipChosen) : Theme.area)))
            .scaleEffect(focused ? Theme.focusPillMagnifier : 1)
            .animation(Theme.focusAnimation, value: focused)
    }
}

/// The poster of a hub row. Its stand-in symbol turns dark with the row, which is white in focus.
@MainActor func hubPoster(_ address: String?) -> some View {
    Picture(url: address.flatMap { URL(string: $0) }, width: 80, height: 120, corner: SwiftlyTVLook.rowCover) {
        Image(icon: "film", size: 44).tvRowInk(Theme.font)
    }
    .accessibilityHidden(true)
}

private struct TVRequestEntryView: View {
    let row: SwiftlyCore.SeerrRequestRow
    var withAsker = false

    var body: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.md) {
            hubPoster(row.poster)
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                Text(verbatim: row.title).font(Theme.rail).tvRowInk(Theme.font).lineLimit(1)
                Text(verbatim: meta).font(Theme.body).tvRowInk(Theme.fontVeryQuiet, quiet: true).lineLimit(1)
                Text(verbatim: row.badge.line).font(Theme.body).tvRowInk(row.badge.kind.tint).lineLimit(2)
            }
            Spacer(minLength: 0)
        }
        .padding(SwiftlyTokens.TV.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var meta: String {
        let art = row.art == "tv" ? String(localized: "Serie") : String(localized: "Film")
        return [art, row.detail, withAsker ? row.requestedBy : nil].compactMap { $0 }.joined(separator: " · ")
    }
}

struct TVPills: View {
    let pills: [SwiftlyCore.SeerrPillInfo]
    let select: (SwiftlyCore.RequestPill) -> Void

    var body: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
            ForEach(pills, id: \.pill) { pill in
                Button { select(pill.pill) } label: {
                    Text(verbatim: "\(pill.title) \(pill.count)").font(Theme.body)
                        .padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
                }
                .buttonStyle(HubTabStyle(selected: pill.selected))
            }
        }
        .focusSection()
    }
}

/// The panel over a page: a heading and the subject's title (and the core's sentence), then the actions as an action
/// panel. The panel closes with Menu; the dimmed page behind it takes no focus.
struct TVAskLayer: View {
    var heading: LocalizedStringKey?
    let subject: String
    var sentence: LocalizedStringKey?
    let actions: [TitleAction]
    /// The row focus starts on (the safe one of a question).
    var start = 0
    let close: () -> Void

    var body: some View {
        ZStack {
            Theme.reason.opacity(0.94).ignoresSafeArea()
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                if let heading {
                    Text(heading).font(Theme.rail).foregroundStyle(Theme.font)
                }
                Text(verbatim: subject).font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(2)
                if let sentence {
                    Text(sentence).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                }
                ActionPanel(actions: actions, opened: Binding(get: { true }, set: { if !$0 { close() } }), start: start)
                    .padding(.top, SwiftlyTokens.TV.Spacing.sm)
            }
            .frame(width: ActionPanel.width, alignment: .leading)
        }
        .transition(.tvPanel)
    }
}

/// The request whose card is open (full screen over the list).
struct TVRequestCard: Identifiable {
    let id: Int64

    /// Proof hook: `-SwiftlyOpenRequest <id>` opens that request's card once the list stands.
    static func openForProof() async -> TVRequestCard? {
        #if DEBUG
        let args = ProcessInfo.processInfo.arguments
        guard let at = args.firstIndex(of: "-SwiftlyOpenRequest"), at + 1 < args.count, let id = Int64(args[at + 1]) else { return nil }
        try? await Task.sleep(for: .seconds(3))
        return TVRequestCard(id: id)
        #else
        return nil
        #endif
    }
}

/// Section "Anfragen" for an account that only reads its own: what it asked Seerr for (core rows and pills).
/// A row opens the request card, where "Zurückziehen" lives.
struct TVMyRequests: View {
    let model: AppModel
    @State private var flow = SeerrRequestsFlow()
    @State private var detailFlow = SeerrAdminFlow()
    @State private var card: TVRequestCard?

    var body: some View {
        // A stack, not a `Group`: the content is empty until the first answer, and a modifier on an empty view never appears, so its `.task` never ran.
        VStack(alignment: .leading, spacing: 0) {
            if let info = flow.info, info.load == .content || info.load == .loading {
                ScrollView {
                    VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                        TVPills(pills: info.pills) { flow.select($0) }.padding(.bottom, SwiftlyTokens.TV.Spacing.xs)
                        ForEach(info.rows) { row in
                            Button {
                                card = TVRequestCard(id: row.id)
                            } label: { TVRequestEntryView(row: row) }
                                .buttonStyle(.tvRow(tall: true))
                        }
                    }
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.lg)
                }
                .scrollClipDisabled()
            } else if flow.settled {
                SwiftlyStatusPage(symbol: "tray", title: "Noch nichts angefragt",
                           text: "Was du bei Seerr anfragst, steht hier mit seinem Stand.")
            }
        }
        .arrives(flow.settled, height: 240)
        // lint-components: allow full page of a request on TV, not a sheet
        .fullScreenCover(item: $card) { open in
            RequestDetailView(model: model, flow: detailFlow, id: open.id, changed: { Task { await flow.load(model) } })
        }
        .task { await flow.load(model) }
        .task { if let open = await TVRequestCard.openForProof() { card = open } }
    }
}

/// Section "Anfragen" for a manager: the queue of requests as the core lists it. A row opens the request card, which
/// offers the verbs the core allows (Freigeben, Nochmal, Ablehnen); "Ablehnen" asks once and sends no reason (Seerr takes none).
struct TVAdminQueue: View {
    let model: AppModel
    @State private var flow = SeerrAdminFlow()
    @State private var card: TVRequestCard?

    var body: some View {
        // A stack, not a `Group`: the content is empty until the first answer, and a modifier on an empty view never appears, so its `.task` never ran.
        VStack(alignment: .leading, spacing: 0) {
            if flow.settled, !flow.connected || flow.tabs.isEmpty || flow.queue == nil {
                SwiftlyStatusPage(symbol: "tray", title: "Nichts zu verwalten",
                           text: "Hier erscheint, worüber du bei Seerr entscheidest.")
            } else if let error = flow.queueError {
                SwiftlyStatusPage(.offline, symbol: "wifi.slash", title: "Seerr antwortet gerade nicht", text: LocalizedStringKey(error),
                           quiet: ("Erneut versuchen", { Task { await flow.load(model) } }))
            } else if let info = flow.queue {
                ScrollView {
                    VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                        TVPills(pills: info.pills) { flow.selectPill($0) }.padding(.bottom, SwiftlyTokens.TV.Spacing.xs)
                        if info.rows.isEmpty {
                            SwiftlyStatusPage(symbol: "checkmark.circle", title: "Nichts zu entscheiden", text: "Neue Anfragen erscheinen hier.")
                                .frame(maxWidth: .infinity, minHeight: 360)
                        }
                        ForEach(info.rows) { row in
                            Button {
                                card = TVRequestCard(id: row.id)
                            } label: { TVRequestEntryView(row: row, withAsker: true) }
                                .buttonStyle(.tvRow(tall: true))
                        }
                    }
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.lg)
                }
                .scrollClipDisabled()
            }
        }
        .arrives(flow.settled, height: 240)
        // lint-components: allow full page of a request on TV, not a sheet
        .fullScreenCover(item: $card) { open in
            RequestDetailView(model: model, flow: flow, id: open.id)
        }
        .task { await flow.load(model) }
        .task { if let open = await TVRequestCard.openForProof() { card = open } }
    }
}

extension ManagementHubRoute: Identifiable {
    var id: String { title + ":" + sections.map(\.kind).joined(separator: ",") }
}
