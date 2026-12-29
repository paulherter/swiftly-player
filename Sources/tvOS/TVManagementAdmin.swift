import SwiftUI
import SwiftlyCore
import SwiftlyDesign

// The admin sections of the Verwaltung hub on the TV: "Meldungen" (problems) and "Server". The state and every word
// come from the core (`SeerrAdminFlow`, `ServerAdminModel`, `ServerLogsModel`), the same ones the iPhone and the Mac
// draw; this file only lays them out for the remote: every row is a focus target, Menu leaves a sub-view (thread,
// log, question) first and the hub after it.

// MARK: - Problems

struct TVAdminIssues: View {
    let model: AppModel

    @State private var flow = SeerrAdminFlow()
    @State private var openId: Int64?
    /// The answer for the opened problem is there, or did not come: until then the ring turns.
    @State private var threadSettled = false
    /// The reply being typed, and whether it is on its way (a second press must not send it twice).
    @State private var reply = ""
    @State private var sending = false
    /// 0 and 1 are the verbs of the problem, `failed` the page when it cannot be read, `hold` "Zurück" until the answer has the focus.
    @FocusState private var focusedVerb: Int?
    /// A button of the answer has the focus. Until then the hold keeps it (F-371).
    @State private var landed = false
    private static let hold = 2, failed = 3
    @FocusState private var focusedRow: Int64?
    /// The problem that was open: closing it leads back to its row, not to the pills above (F-398).
    @State private var closed: Int64?
    @State private var closedAt = 0

    var body: some View {
        // A stack, not a `Group`: the content is empty until the first answer, and a modifier on an empty view never appears, so its `.task` never ran.
        VStack(alignment: .leading, spacing: 0) {
            if let openId {
                thread(openId)
            } else {
                list
            }
        }
        .arrives(flow.settled, height: 240)
        .task { await flow.load(model) }
    }

    @ViewBuilder private var list: some View {
        if let error = flow.issuesError {
            SwiftlyStatusPage(.offline, symbol: "wifi.slash", title: "Seerr antwortet gerade nicht", text: LocalizedStringKey(error),
                       quiet: ("Erneut versuchen", { Task { await flow.load(model) } }))
        } else if let info = flow.issues {
            ScrollView {
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                        ForEach(info.pills, id: \.pill) { pill in
                            Button { flow.selectIssuePill(pill.pill) } label: {
                                Text(verbatim: "\(pill.title) \(pill.count)").font(Theme.body)
                                    .padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
                            }
                            .buttonStyle(HubTabStyle(selected: pill.selected))
                        }
                    }
                    .focusSection()
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.xs)
                    if info.rows.isEmpty, !SeerrAdminFlow.unread(info.load, rows: 0) {
                        SwiftlyStatusPage(symbol: "checkmark.circle", title: "Keine Meldungen",
                                   text: "Was beim Schauen nicht stimmt, steht hier.")
                            .frame(maxWidth: .infinity, minHeight: 360)
                    }
                    ForEach(info.rows) { row in
                        Button {
                            landed = false
                            closedAt = info.rows.firstIndex { $0.id == row.id } ?? 0
                            openId = row.id
                            Task { await read(row.id) }
                        } label: { IssueEntryView(row: row) }
                            .buttonStyle(.tvRow(tall: true))
                            .focused($focusedRow, equals: row.id)
                    }
                }
                .padding(.bottom, SwiftlyTokens.TV.Spacing.page)
            }
            .scrollClipDisabled()
            .defaultFocus($focusedRow, rowToReturn(info.rows), priority: .userInitiated)
            .task {
                guard let row = rowToReturn(info.rows) else { return }
                await swiftlyTakeFocus(free: { focusedRow == nil && closed != nil }) { focusedRow = row }
                closed = nil
            }
            .onChange(of: focusedRow) { _, now in if now != nil { closed = nil } }
        } else if flow.settled {
            SwiftlyStatusPage(symbol: "tray", title: "Keine Meldungen", text: "Was beim Schauen nicht stimmt, steht hier.")
        }
    }

    /// The opened problem, over it "Zurück" from the press on the row until a button of the answer has the focus. The answer fades
    /// in and cannot take the focus at once: without the hold it fell to the tab bar, and Menu left the hub (F-371).
    private func thread(_ id: Int64) -> some View {
        let answered = threadSettled || flow.issue?.row.id == id
        return ZStack(alignment: .top) {
            threadContent(id)
            if !landed {
                VStack(spacing: SwiftlyTokens.TV.Spacing.lg) {
                    Color.clear.arrives(answered, height: 240)
                    verb("Zurück", at: Self.hold) { closeThread() }
                        .task { await swiftlyTakeFocus(free: { focusedVerb == nil }) { focusedVerb = Self.hold } }
                }
                .frame(maxWidth: .infinity, minHeight: 360)
                // Not 0: a view at opacity 0 loses the focus.
                .opacity(answered ? 0.02 : 1)
                .animation(Theme.reveal, value: answered)
            }
        }
        .onExitCommand { closeThread() }
        .onChange(of: answered && focusedVerb != nil && focusedVerb != Self.hold) { _, there in if there { landed = true } }
    }

    @ViewBuilder private func threadContent(_ id: Int64) -> some View {
        if let detail = flow.issue, detail.row.id == id {
            ScrollView {
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    Text(verbatim: detail.row.title).font(Theme.rail).foregroundStyle(Theme.font).lineLimit(2)
                    Text(verbatim: [detail.row.kindWord, detail.row.place, detail.row.timeText].compactMap { $0 }.joined(separator: " · "))
                        .font(Theme.body).foregroundStyle(Theme.fontQuiet)
                    Text(verbatim: [detail.row.statusWord, detail.row.reporter].compactMap { $0 }.joined(separator: " · "))
                        .font(Theme.body).foregroundStyle(detail.row.isOpen ? Theme.warning : Theme.fontVeryQuiet)
                    // The verbs come first: the remote lands on them, the thread reads below.
                    HStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
                        if detail.canResolve {
                            verb("Erledigt", at: 0) { Task { await flow.resolve() } }
                        }
                        if detail.canReopen {
                            verb("Wieder öffnen", at: 0) { Task { await flow.reopen() } }
                        }
                        verb("Zurück", at: 1) { closeThread() }
                    }
                    .focusSection()
                    .padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
                    if let error = detail.error {
                        Text(verbatim: error).font(Theme.small).foregroundStyle(Theme.error)
                    }
                    // The reply: the system keyboard opens on the field (as the iPhone's reply field), "Senden" sends it.
                    if detail.canReply { replyRow }
                    ForEach(detail.messages) { message in
                        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                            Text(verbatim: [message.author, message.whenText].compactMap { $0 }.joined(separator: " · "))
                                .font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                            Text(verbatim: message.text).font(Theme.body).foregroundStyle(Theme.font)
                        }
                        .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
                    }
                }
                .padding(.bottom, SwiftlyTokens.TV.Spacing.page)
            }
            .scrollClipDisabled()
            .defaultFocus($focusedVerb, 0)
            .task {
                let first = detail.canResolve || detail.canReopen ? 0 : 1
                await swiftlyTakeFocus(free: { focusedVerb == nil || focusedVerb == Self.hold }) { focusedVerb = first }
            }
        } else if threadSettled {
            SwiftlyStatusPage(.offline, symbol: "wifi.slash", title: "Seerr antwortet gerade nicht",
                       text: "Diese Meldung lässt sich gerade nicht lesen.",
                       primary: ("Erneut versuchen", { retry(id) }),
                       quiet: ("Zurück", { closeThread() }))
                .environment(\.swiftlyStatusTakesFocus, true)
                .focused($focusedVerb, equals: Self.failed)
                .frame(maxWidth: .infinity, minHeight: 360)
        }
    }

    private var replyRow: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
            InputField(placeholder: "Antwort schreiben …", text: $reply, completion: send)
                .accessibilityIdentifier("issue-reply-field")
            if !reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Button(action: send) {
                    Text("Senden").font(Theme.body).padding(.horizontal, SwiftlyTokens.TV.Spacing.lg).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
                }
                .buttonStyle(HubTabStyle(selected: false))
                .accessibilityIdentifier("issue-reply-send")
                .transition(.opacity)
            }
        }
        .focusSection()
        .animation(Theme.focusAnimation, value: reply.isEmpty)
        .padding(.bottom, SwiftlyTokens.TV.Spacing.xs)
    }

    private func send() {
        let text = reply.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !sending else { return }
        sending = true
        let thread = openId
        Task {
            let sent = await flow.reply(text)
            // Another problem may be open by now, with a text of its own; a reply that did not get through stays.
            guard openId == thread else { return }
            sending = false
            if sent, reply.trimmingCharacters(in: .whitespacesAndNewlines) == text { reply = "" }
        }
    }

    private func verb(_ title: LocalizedStringKey, at index: Int, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title).font(Theme.body).padding(.horizontal, SwiftlyTokens.TV.Spacing.lg).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
        }
        .buttonStyle(HubTabStyle(selected: false))
        .focused($focusedVerb, equals: index)
    }

    /// Reads a problem again. "Zurück" takes the focus while the failed page still stands: gone together with its button, the focus
    /// fell to the hub's tabs, and Menu left the hub while it loaded (F-388).
    private func retry(_ id: Int64) {
        landed = false
        Task {
            await swiftlyTakeFocus(free: { focusedVerb != Self.hold }) { focusedVerb = Self.hold }
            guard openId == id else { return }
            await read(id)
        }
    }

    private func read(_ id: Int64) async {
        threadSettled = false
        landed = false
        await flow.openIssue(id)
        // Another problem may be open by now; its own answer settles it.
        if openId == id { threadSettled = true }
    }

    /// The row of the problem just closed; a solved one may have left the list, then the row in its place.
    private func rowToReturn(_ rows: [SwiftlyCore.SeerrIssueRow]) -> Int64? {
        guard let closed, !rows.isEmpty else { return nil }
        return rows.contains { $0.id == closed } ? closed : rows[min(closedAt, rows.count - 1)].id
    }

    private func closeThread() {
        reply = ""
        sending = false
        closed = openId
        flow.closeIssue()
        openId = nil
    }
}

private struct IssueEntryView: View {
    let row: SwiftlyCore.SeerrIssueRow

    var body: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.titleGap) {
            hubPoster(row.poster)
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.guideCellGap) {
                Text(verbatim: row.title).font(Theme.rail).tvRowInk(Theme.font).lineLimit(1)
                Text(verbatim: [row.kindWord, row.place, row.timeText].compactMap { $0 }.joined(separator: " · "))
                    .font(Theme.body).tvRowInk(Theme.fontVeryQuiet, quiet: true).lineLimit(1)
                Text(verbatim: [row.statusWord, row.reporter].compactMap { $0 }.joined(separator: " · "))
                    .font(Theme.body).tvRowInk(row.isOpen ? Theme.warning : Theme.fontVeryQuiet).lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .padding(SwiftlyTokens.TV.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

// MARK: - Server

struct TVServerAdmin: View {
    let model: AppModel

    @State private var admin: SwiftlyCore.ServerAdminModel?
    @State private var logsOpen = false
    @State private var streamMessage = ""
    @FocusState private var cancelFocused: Bool

    init(model: AppModel) {
        self.model = model
        _admin = State(initialValue: try? AppCore.shared.serverAdmin(session: model.session))
    }

    private var state: SwiftlyCore.ServerAdminState { admin?.part.state ?? .loading }

    private var ask: SwiftlyCore.ServerAdminAsk {
        if case .ready(let page) = state { return page.ask }
        return .nothing
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            Group {
                if logsOpen {
                    TVServerLogs(model: model) { logsOpen = false }
                } else {
                    content
                }
            }
            .disabled(ask != .nothing)
            if ask != .nothing { question }
        }
        .opacity(isLoading ? 0 : 1)
        .animation(Theme.reveal, value: isLoading)
        .animation(Theme.reveal, value: ask != .nothing)
        .task { await admin?.run() }
        .onChange(of: ask) { _, next in
            if next != .nothing {
                if case .stopStream(_, _, _, _, let text, _) = next { streamMessage = text }
                cancelFocused = true
            }
        }
    }

    private var isLoading: Bool {
        if case .loading = state { return true }
        return false
    }

    @ViewBuilder private var content: some View {
        switch state {
        case .loading:
            Color.clear
        case .ready(let page):
            body(of: page)
        case .failed(let hint):
            VStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Text(verbatim: hint).font(Theme.body).foregroundStyle(Theme.fontQuiet).multilineTextAlignment(.center)
                Button { admin?.send(.retry) } label: {
                    Text("Nochmal").font(Theme.body).padding(.horizontal, SwiftlyTokens.TV.Spacing.lg).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
                }
                .buttonStyle(HubTabStyle(selected: false))
            }
            .frame(maxWidth: .infinity).padding(.top, 120)  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
        case .notAllowed(let hint):
            Text(verbatim: hint).font(Theme.body).foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center).frame(maxWidth: .infinity).padding(.top, 120)  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
        }
    }

    private func body(of page: SwiftlyCore.ServerAdminPage) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                (Text(verbatim: page.name).foregroundStyle(Theme.font)
                    + Text(verbatim: page.version.isEmpty ? "" : "  \(page.version)").foregroundStyle(Theme.fontVeryQuiet))
                    .font(Theme.rail).lineLimit(1)
                Text(verbatim: page.counts.map { "\($0.text) \($0.label)" }.joined(separator: "   "))
                    .font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                // Actions first: the remote lands on them, the long lists follow below.
                VStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                    ForEach(Array(page.actions.enumerated()), id: \.offset) { _, action in
                        TVServerEntry(title: action.title, under: action.under, chevron: action.kind == .logs) {
                            switch action.kind {
                            case .scanLibraries: admin?.send(.scan)
                            case .restart: admin?.send(.askRestart)
                            case .logs: logsOpen = true
                            }
                        }
                    }
                }
                .focusSection()
                .padding(.top, SwiftlyTokens.TV.Spacing.sm)
                if let load = page.load {
                    group(page.loadTitle)
                    ForEach([load.cpu, load.memory].compactMap { $0 }, id: \.label) { meter in
                        line(meter.label, meter.text)
                    }
                    if let io = load.diskIo { line(io.label, io.text) }
                    ForEach(page.disks, id: \.id) { line($0.title, $0.freeText) }
                }
                if !page.tasks.isEmpty {
                    group(page.tasksTitle)
                    ForEach(page.tasks, id: \.id) { task in
                        TVServerEntry(title: task.name, under: task.progressText, chevron: false) { admin?.send(.askStopTask(id: task.id)) }
                    }
                }
                group(page.streamsTitle)
                if page.streams.isEmpty {
                    Text(verbatim: page.streamsEmpty).font(Theme.body).foregroundStyle(Theme.fontVeryQuiet)
                }
                ForEach(page.streams, id: \.id) { stream in
                    TVServerEntry(title: [stream.title, stream.addition].compactMap { $0 }.joined(separator: " · "),
                                under: "\(stream.userName) · \(stream.timeLine)", chevron: false) {
                        admin?.send(.askStopStream(sessionId: stream.sessionId))
                    }
                }
                if let note = page.notice {
                    Text(verbatim: note).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).padding(.top, SwiftlyTokens.TV.Spacing.sm)
                }
            }
            .padding(.bottom, SwiftlyTokens.TV.Spacing.page)
        }
        .scrollClipDisabled()
    }

    private func group(_ title: String) -> some View {
        Text(verbatim: title).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).padding(.top, SwiftlyTokens.TV.Spacing.md)
    }

    private func line(_ label: String, _ value: String) -> some View {
        HStack {
            Text(verbatim: label).font(Theme.body).foregroundStyle(Theme.font)
            Spacer(minLength: 24)
            Text(verbatim: value).font(Theme.body).foregroundStyle(Theme.fontQuiet)
        }
    }

    /// The core's question over the page. **The cancel button takes the first focus**: a stray select never restarts
    /// the server or ends a stream. Menu cancels as well.
    private var question: some View {
        let (title, note, action): (String, String?, String) = switch ask {
        case .restart(let title, let note, let action): (title, note, action)
        case .stopTask(_, let title, let action): (title, nil, action)
        case .stopStream(_, let title, let line, _, _, let action): (title, line, action)
        case .nothing: ("", nil, "")
        }
        return ZStack {
            Theme.reason.opacity(0.92).ignoresSafeArea()
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                Text(verbatim: title).font(Theme.rail).foregroundStyle(Theme.font)
                if let note { Text(verbatim: note).font(Theme.body).foregroundStyle(Theme.fontQuiet) }
                if case .stopStream(_, _, _, let label, _, _) = ask {
                    Text(verbatim: label).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                    TextField("", text: $streamMessage).font(Theme.body)
                }
                HStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
                    Button { admin?.send(.cancel) } label: {
                        Text("Abbrechen").font(Theme.body).padding(.horizontal, SwiftlyTokens.TV.Spacing.lg).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
                    }
                    .buttonStyle(HubTabStyle(selected: false))
                    .focused($cancelFocused)
                    Button {
                        if case .stopStream = ask { admin?.send(.confirm(message: streamMessage)) } else { admin?.send(.confirm(message: nil)) }
                    } label: {
                        Text(verbatim: action).font(Theme.body).padding(.horizontal, SwiftlyTokens.TV.Spacing.lg).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
                    }
                    .buttonStyle(HubTabStyle(selected: false))
                }
                .focusSection()
            }
            .padding(SwiftlyTokens.TV.Spacing.xl)
            .frame(maxWidth: 1100, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous).fill(Theme.area))
            .defaultFocus($cancelFocused, true)
        }
        .onExitCommand { admin?.send(.cancel) }
        .transition(.opacity)
        .onAppear { cancelFocused = true }
    }
}

private struct TVServerEntry: View {
    let title: String
    var under: String?
    var chevron = true
    let perform: () -> Void

    var body: some View {
        Button(action: perform) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    Text(verbatim: title).font(Theme.body).tvRowInk(Theme.font).lineLimit(1)
                    if let under { Text(verbatim: under).font(Theme.small).tvRowInk(Theme.fontVeryQuiet, quiet: true).lineLimit(1) }
                }
                Spacer(minLength: 0)
                if chevron { Image(icon: "chevron.right").font(.app(size: SwiftlyTokens.TV.Metrics.capFont, weight: .semibold)).tvRowInk(Theme.fontQuiet, quiet: true) }
            }
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(.tvRow(tall: true))
    }
}

// MARK: - Log files

/// The server's log files: the list, then one file at its end. Menu returns from a file to the list, then closes.
struct TVServerLogs: View {
    let model: AppModel
    let close: () -> Void

    @State private var logs: SwiftlyCore.ServerLogsModel?

    init(model: AppModel, close: @escaping () -> Void) {
        self.model = model
        self.close = close
        _logs = State(initialValue: try? AppCore.shared.serverLogs(session: model.session))
    }

    private var state: SwiftlyCore.ServerLogsState { logs?.part.state ?? .loading }

    var body: some View {
        Group {
            switch state {
            case .loading:
                Color.clear
            case .files(let rows):
                ScrollView {
                    VStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                        ForEach(rows, id: \.name) { row in
                            TVServerEntry(title: row.name, under: [row.day, row.sizeText].compactMap { $0 }.joined(separator: " · ")) {
                                logs?.send(.open(name: row.name))
                            }
                        }
                    }
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.page)
                }
                .scrollClipDisabled()
            case .empty(let hint), .failed(let hint):
                Text(verbatim: hint).font(Theme.body).foregroundStyle(Theme.fontQuiet)
                    .multilineTextAlignment(.center).frame(maxWidth: .infinity).padding(.top, 120)  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
            case .text(let name, let text):
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                            Text(verbatim: name).font(Theme.rail).foregroundStyle(Theme.font)
                            Text(verbatim: String(text.suffix(6000)))
                                .font(.system(size: SwiftlyTokens.TV.Metrics.groupFont, design: .monospaced))
                                .foregroundStyle(Theme.fontQuiet)
                            Color.clear.frame(height: 1).id("end")
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .focusable()
                    .onAppear { proxy.scrollTo("end", anchor: .bottom) }
                }
            }
        }
        .task { await logs?.run() }
        .onExitCommand {
            if case .text = state { logs?.send(.back) } else { close() }
        }
    }
}
