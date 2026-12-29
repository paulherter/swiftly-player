import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyCore

/// Connect Seerr: the TV flow.
///
/// The name is already there. It is the same account on both sides; Seerr asks Jellyfin
/// itself whether name and password are right. Only what we don't have is typed, and with a
/// remote every character is expensive, so as few as possible.
///
/// A page of its own above everything, not a row in settings: three fields and an on-screen
/// keyboard need space a list row doesn't have.
struct SeerrConnectView: View {
    let model: AppModel
    let seerr: SeerrModel
    let close: () -> Void

    @State private var address = ""
    @State private var user = ""
    @State private var password = ""
    /// "Advanced": custom headers for a service in front of Seerr.
    @State private var headers: [HeaderRow] = []
    @State private var method: SwiftlyCore.SignInMethod?
    /// The core's sign-in screen (not connected / signing in / failed with words / connected), one per page visit.
    @State private var flow: SeerrSetupFlow?
    /// The form shows instead of the session in use, until a sign-in there worked: Seerr moved, or "Adresse ändern" next to what the
    /// Swiftly Engine answers itself.
    @State private var moving = false
    /// The profile's mode for this server, as the settings page of the other devices stores it (`seerrModus`, synced).
    private var mode: SwiftlyCore.SeerrMode {
        SwiftlyCore.seerrModeFromSetting(
            value: UserDefaults.standard.string(forKey: "seerrModus" + (model.session?.serverSuffix ?? "")))
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()

            VStack(alignment: .leading, spacing: 0) {
                Text("Seerr")
                    .font(Theme.titleLarge)
                    .foregroundStyle(Theme.font)

                Text("Mit Seerr zeigt die Suche auch Titel, die noch nicht auf deinem Server sind, und du kannst sie anfragen.")
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .frame(width: 900, alignment: .leading)
                    .padding(.top, SwiftlyTokens.TV.Spacing.sm)

                if seerr.connected, !moving { connected } else { formSheet }

                // Next to the offered address the old session is still stored: it can be ended here too.
                if seerr.connected, moving, !seerr.answeredByEngine {
                    disconnectButton.padding(.top, SwiftlyTokens.TV.Spacing.md)
                }

                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    Button("Fertig") { close() }
                        .buttonStyle(.tv())
                }
                .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            }
            .frame(width: 900, alignment: .leading)
        }
        .task {
            if user.isEmpty { user = model.session?.userName ?? "" }
        }
        // The core's screen decides what shows. It opens with the page, also on a stored session: it knows the media server's
        // address, so it drops one that is of no use any more. After a disconnect a fresh one opens.
        .task(id: seerr.connected) {
            // Signed in from this page: nothing left to ask.
            if seerr.connected, flow != nil { flow = nil; return }
            // This page itself dropped a session of no use: its form stands, nothing to look up a second time.
            if !seerr.connected, let flow, flow.takeDropped() { return }
            moving = false
            if method == nil, model.session?.kind == .plex { method = .plex }
            let fresh = SeerrSetupFlow(seerr: seerr)
            flow = fresh
            await fresh.openLinked(mode: mode)
            guard !Task.isCancelled, seerr.connected else { return }
            // "Adresse ändern" was pressed while the page was still looking.
            if moving { fresh.editAddress(); return }
            if fresh.offersMove { moving = true; return }
            flow = nil
            await seerr.lookUp()
        }
    }

    @ViewBuilder
    private var connected: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text(verbatim: seerr.address ?? "")
                .font(Theme.body).foregroundStyle(Theme.font)
            // A value, not a state color. The template shows it as an ordinary row value
            // (`Shared/SeerrSettingsView`); here it used the accent or `warning`. An expired
            // session is not waiting and not an error, it is information, and the word says it.
            Text(seerr.sessionState == .valid ? "Sitzung aktiv"
                 : seerr.sessionState == .invalid ? "Sitzung abgelaufen" : "Seerr nicht erreichbar")
                .font(Theme.small)
                .foregroundStyle(Theme.fontQuiet)
            if seerr.answeredByEngine {
                Button("Adresse ändern") { Task { await changeAddress() } }
                    .buttonStyle(.tv())
            } else {
                disconnectButton
            }
        }
        .padding(.top, SwiftlyTokens.TV.Spacing.xl)
    }

    /// "Disconnect", not "Sign out": nothing changes on Seerr itself, only this one access.
    private var disconnectButton: some View {
        Button("Verbindung trennen") {
            seerr.disconnect(); address = ""; password = ""
            // The Engine answers again: nothing is left of the form.
            if seerr.answeredByEngine { flow = nil; moving = false }
        }
        .buttonStyle(.tv())
    }

    /// The form for a Seerr of one's own. Nothing is disconnected: "Fertig" leaves everything as it is.
    private func changeAddress() async {
        moving = true
        // Still opening: the page's own task goes on to the form.
        if let flow, !flow.opened { return }
        let form = flow ?? SeerrSetupFlow(seerr: seerr)
        flow = form
        if !form.opened { await form.openLinked(mode: mode) }
        form.editAddress()
    }

    @ViewBuilder
    private var formSheet: some View {
        if let flow, flow.opened, !flow.working {
            switch flow.info.entry {
            case .notSetUp:
                Text(verbatim: flow.info.notSetUp ?? "")
                    .font(Theme.body).foregroundStyle(Theme.fontQuiet)
                    .frame(width: 900, alignment: .leading)
                    .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            case .askAddress, .knownAddress:
                signInForm(flow)
            }
        } else {
            // The core's own loading line; no spinner on the TV, the page keeps its shape.
            Text(verbatim: flow?.info.busy ?? (mode == .auto ? String(localized: "Sucht Seerr…") : ""))
                .font(Theme.body).foregroundStyle(Theme.fontQuiet)
                .padding(.top, SwiftlyTokens.TV.Spacing.xl)
        }
    }

    private func signInForm(_ flow: SeerrSetupFlow) -> some View {
        let rows = flow.methods
        let chosen = rows.first { $0.method == method } ?? rows.first
        return VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            // The address: asked once per server of the administrator only. Everyone else sees it as a line.
            if flow.info.entry == .askAddress {
                InputField(placeholder: "seerr.example.de", text: $address, content: .URL)
                TVAdvanced(rows: $headers)
            } else if let known = flow.info.address {
                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    Text(verbatim: known).font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                    if flow.info.canEditAddress {
                        Button("Adresse ändern") { flow.editAddress() }
                            .buttonStyle(.tv())
                    }
                }
            }
            if rows.count > 1 {
                HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                        Button {
                            method = row.method
                            // The Jellyfin name is the media server's; an e-mail is typed.
                            user = row.method == .jellyfin ? (model.session?.userName ?? "") : ""
                        } label: {
                            Text(verbatim: row.title).font(Theme.body)
                                .padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
                        }
                        .buttonStyle(HubTabStyle(selected: row.method == chosen?.method))
                    }
                }
                .focusSection()
            }
            if let chosen {
                if let label = chosen.userLabel {
                    InputField(placeholder: LocalizedStringKey(label), text: $user,
                               content: chosen.method == .jellyfin ? .username : .emailAddress)
                }
                if chosen.needsPassword {
                    InputField(placeholder: "Passwort", text: $password, safe: true, content: .password,
                               completion: { Task { await signIn(chosen, flow) } })
                }
            }

            if let error = flow.info.error {
                Text(verbatim: error)
                    // Failed is not "waiting". The sign-in went wrong, so `error`.
                    .font(Theme.small).foregroundStyle(Theme.error)
            }

            // No disabled button: while nothing is entered there is nothing to do, and a grey button claims the opposite.
            if let chosen, ready(chosen, flow) {
                Button(flow.working ? "Verbinde…" : "Anmelden") {
                    guard !flow.working else { return }
                    Task { await signIn(chosen, flow) }
                }
                .buttonStyle(.tv())
            }

            Text("Swiftly speichert dein Passwort nicht, nur die Anmeldung bei Seerr.")
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
        }
        .frame(width: 900, alignment: .leading)
        .padding(.top, SwiftlyTokens.TV.Spacing.xl)
    }

    private func ready(_ row: SwiftlyCore.SetupMethodRow, _ flow: SeerrSetupFlow) -> Bool {
        if flow.info.entry == .askAddress, address.isEmpty { return false }
        if row.userLabel != nil, user.isEmpty { return false }
        if row.passwordRequired, password.isEmpty { return false }
        return true
    }

    private func signIn(_ row: SwiftlyCore.SetupMethodRow, _ flow: SeerrSetupFlow) async {
        await flow.signIn(row.method, address: address, headers: headers, name: user, password: password)
        // Next to an offered address the old session is still stored: only the sign-in itself says that it worked.
        if flow.info.phase == .connected { password = ""; moving = false }
    }
}

/// The page of a title the user's own server doesn't have yet.
///
/// The same page as usual, just a different action: the big button asks. Every word, state and the request
/// sheet come from the core through `SeerrTitleFlow` (shared with iPhone and Mac); this draws them for the remote.
struct SeerrDetailView: View {
    let model: AppModel
    let hit: JellyfinKit.SeerrHit

    @State private var flow: SeerrTitleFlow?
    /// Focus must move into the panel on opening; tvOS doesn't do it while the trigger stays.
    @FocusState private var firstRow: Int64?
    /// The request row: focus lands here if no season is available.
    @FocusState private var atJob: Bool
    /// Start focus belongs on the button, and returns there when the panel closes.
    @FocusState private var atButton: Bool
    /// The request being decided (its buttons are off until the page has read again).
    @State private var adminBusy: Int64?
    /// The season menu of the episode list: the pill and its panel are the series page's (`SeasonPill`, `ActionPanel`).
    @State private var episodeSeasonsOpen = false

    private var info: SwiftlyCore.SeerrTitleInfo? { flow?.info }
    private var sheet: SwiftlyCore.SeerrSheetInfo? { flow?.sheet }
    private var seasonsOpen: Bool { flow?.sheetOpen ?? false }

    init(model: AppModel, hit: JellyfinKit.SeerrHit) {
        self.model = model
        self.hit = hit
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                header

                waitingSeasons

                // The episodes of a series, in the page's own flow right under the header (`SeerrEpisodes`).
                if let flow, flow.episodeSeasonRow != nil {
                    SeerrEpisodes(flow: flow, margin: Theme.edgePage, pickerOpen: $episodeSeasonsOpen)
                        .padding(.top, Theme.railsHeaderPadding)
                        .padding(.bottom, Theme.railsSpacing - Theme.railsPadding - Theme.railsHeaderPadding)
                }

                if let similar = flow?.similar, !similar.isEmpty {
                    railsSection {
                        RailTitle(text: "Ähnliche Titel")
                    } content: {
                        strip {
                            ForEach(similar.prefix(20)) { card in
                                NavigationLink(value: card.route) { SwiftlyTile(card: card, width: Theme.posterWidth) }
                                    .buttonStyle(TileStyle())
                            }
                        }
                    }
                }
                if let cast = info?.cast, !cast.isEmpty {
                    railsSection {
                        RailTitle(text: "Besetzung")
                    } content: {
                        strip {
                            // Not lazy, as `CastStrip`: the row is as high as its longest name.
                            HStack(alignment: .top, spacing: Theme.tileSpacing) {
                                ForEach(Array(cast.prefix(12).enumerated()), id: \.offset) { _, person in
                                    NavigationLink(value: PersonRoute(seerrCast: person, origin: info?.title)) {
                                        SwiftlyTile(person: person.image.flatMap { URL(string: $0) },
                                                 name: person.name, role: person.role)
                                    }
                                    .buttonStyle(TileStyle())
                                }
                            }
                        }
                    }
                }
                if flow == nil || info?.load == .offline || info?.load == .failed {
                    // Seerr's address, not the user's own server's: that one runs, or we wouldn't be on this page.
                    DisturbState(model: model, address: model.seerr.address, loads: flow?.retrying ?? false,
                                 retry: { Task { await retry() } })
                        // The person page's notice (F-449): never cut at a row's height, drawn a little higher so the button ends inside
                        // the safe area. Once Seerr has been asked its button takes the focus, unless the page has something else for it.
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(minHeight: Theme.posterHeight, alignment: .top)
                        .environment(\.swiftlyStatusTakesFocus, noticeAlone)
                        .padding(.top, noticeAlone ? -SwiftlyTokens.TV.Spacing.xl : 0)
                        .focusSection()
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.bottom, Theme.completionPadding)
        }
        .scrollIndicators(.hidden)
        .scrollTargetBehavior(HoldsHeader(hold: 260))
        .ignoresSafeArea()
        .imageReason(url: info?.backdrop.flatMap { URL(string: $0) } ?? hit.backdrop(width: 1280),
                     title: .movie)
        // While the panel is open the rest is not a focus target, like the More sheet of the detail page.
        .defaultFocus($atButton, true, priority: .userInitiated)
        .onChange(of: seasonsOpen) { _, opened in if !opened { atButton = true } }
        .disabled(seasonsOpen || episodeSeasonsOpen)
        // Below the request button, at its edge; see `PanelAnchor`.
        .panel(under: seasonsOpen ? "staffeln" : nil) {
            requestPanel.transition(.tvPanel)
        }
        .panel(under: episodeSeasonsOpen ? "staffel" : nil) {
            if let flow {
                ActionPanel(actions: episodeSeasonActions(flow), opened: $episodeSeasonsOpen,
                            start: flow.episodeSeasons.firstIndex { $0.number == flow.episodeSeasonRow?.number } ?? 0)
                    .transition(.tvPanel)
            }
        }
        .animation(Theme.focusAnimation, value: seasonsOpen)
        .animation(Theme.motion(SwiftlyMotion.menu), value: episodeSeasonsOpen)
        .task { await load() }
    }

    /// Seerr was asked and the page has nothing but the notice: no request button and no rows.
    private var noticeAlone: Bool {
        guard let flow else { return false }
        let asks = info?.primary.kind == .request || info?.primary.kind == .locked
        return !asks && flow.similar.isEmpty && (info?.cast.isEmpty ?? true)
    }

    /// One row per season of the episode list, the current one ticked, as on the series page.
    private func episodeSeasonActions(_ flow: SeerrTitleFlow) -> [TitleAction] {
        flow.episodeSeasons.map { season in
            let current = flow.episodeSeasonRow?.number == season.number
            return TitleAction(symbol: current ? "checkmark.circle.fill" : "circle", wording: season.title) {
                guard !current else { return }
                flow.pickEpisodeSeason(season.number)
            }
        }
    }

    private func retry() async {
        if let flow { await flow.retry() } else { await load() }
    }

    private func load() async {
        guard model.seerr.connected else { return }
        await model.seerr.start.wait()
        let made = flow ?? SeerrTitleFlow(hub: model.seerr.hub, art: hit.art, tmdb: Int64(hit.id))
        flow = made
        await made.start()
    }

    private var title: String {
        guard let name = info?.title, !name.isEmpty else { return hit.title }
        return name
    }

    /// **The detail pages' own header** (`DetailHeader`), not a copy of it: a Seerr title is the same page with other
    /// content.
    /// The copy carried the iPad's dark top veil and its own offsets.
    private var header: some View {
        DetailHeader(model: model, item: standIn, plan: nil,
                     facts: secondaryLine,
                     backdrop: info?.backdrop.flatMap { URL(string: $0) } ?? hit.backdrop(width: 1280),
                     mark: info?.badge.map { badge in
                         AnyView(SwiftlyBadge(.tinted, badge.line,
                                              icon: Image(icon: badge.symbol, size: SwiftlyPartsTheme.tvSpaced(SwiftlyPartsTheme.factsGlyph)),
                                              tint: SwiftlyTokens.Colors.textSecondary.color))
                     }) {
            action
        }
    }

    /// The title as the header reads it: name, description and stars from Seerr.
    private var standIn: Item {
        Item(id: "seerr-\(hit.id)", name: title, type: hit.isSeries ? "Series" : "Movie",
             overview: info?.overview, communityRating: info?.rating.flatMap { $0 > 0 ? $0 : nil })
    }

    private var secondaryLine: String {
        if let line = info?.secondaryLine, !line.isEmpty { return line }
        return hit.isSeries ? String(localized: "Serie") : String(localized: "Film")
    }

    /// A status is not a button. What is waiting or loading can't be requested again; there is information instead.
    @ViewBuilder
    private var action: some View {
        if let info, info.primary.kind == .request || info.primary.kind == .locked {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                // The same plus the iPhone and the Mac put on this button (`DetailPlayButton`, "plus").
                Button { flow?.open(season: nil) } label: { Label(info.primary.text, icon: "plus") }
                    .buttonStyle(.tv())
                    .disabled(!info.primary.enabled)
                    .focused($atButton)
                    .panelTrigger("staffeln")
                if let quota = flow?.quota {
                    Text(verbatim: quota)
                        .font(Theme.small)
                        .foregroundStyle(info.primary.kind == .locked ? Theme.warning : Theme.fontVeryQuiet)
                }
            }
        } else if let info, info.primary.kind != .hidden {
            inquiry(info.primary.text)
        }
    }

    /// **The action panel (620 wide)**: the core's sheet. Tapping a season row ticks it and does not close the
    /// panel; the last row is the order. The administrator's 4K / quality / folder stay out on the TV.
    private var requestPanel: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Four rows high, the rest scrolls and focus brings the area along; the request row stays visible.
            if let rows = sheet?.rows, !rows.isEmpty {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(rows) { row in
                            Button {
                                guard row.selectable else { return }
                                flow?.toggle(row.number)
                            } label: { seasonRow(row) }
                            .buttonStyle(TVMenuRowStyle())
                            .accessibilityAddTraits(row.selected ? [.isButton, .isSelected] : .isButton)
                            .focused($firstRow, equals: row.number)
                        }
                    }
                }
                .scrollIndicators(.hidden)
                .frame(height: CGFloat(max(min(rows.count, 4), 1)) * TVMenuRowStyle.height)
                Rectangle().fill(Theme.margin).frame(height: 1)
            }

            if let error = sheet?.error {
                Text(verbatim: error).font(Theme.small).foregroundStyle(Theme.error)
                    .padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
            }

            // Never send empty: while nothing is ticked the row says so and does nothing.
            let enabled = sheet?.primary.enabled ?? false
            Button {
                guard enabled else { return }
                Task { await flow?.confirm() }
            } label: {
                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    Image(icon: "plus").frame(width: 38)
                    Text(verbatim: sheet?.primary.text ?? "").lineLimit(1)
                    Spacer(minLength: 0)
                }
                .tvRowInk(enabled ? Theme.font : Theme.fontVeryQuiet)
            }
            .buttonStyle(TVMenuRowStyle())
            .focused($atJob)
        }
        .frame(width: ActionPanel.width - 2 * ActionPanel.inset)
        .modifier(PanelCard())
        .task {
            // Asked for until it is in: the card counts as absent in the first frame of its fade (see `ActionPanel`).
            await swiftlyTakeFocus(free: { firstRow == nil && !atJob }) {
                if let first = sheet?.rows.first(where: \.selectable) { firstRow = first.number } else { atJob = true }
            }
        }
        .onExitCommand { flow?.close() }
    }

    /// **Seasons with a request waiting, for an account that may decide** (the iPhone's "Freigeben" / "Ablehnen" under a
    /// season row): the season and its state in the core's words, two focusable buttons. The rule and the call are
    /// shared (`SeasonAdmin`); a decision reads the page again, so the season shows its new state.
    @ViewBuilder
    private var waitingSeasons: some View {
        let rows = (info?.seasons ?? []).compactMap { row in
            SeasonAdmin.waitingRequest(row, model: model).map { (row, $0) }
        }
        if !rows.isEmpty {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                RailTitle(text: "Staffeln")
                ForEach(rows, id: \.0.number) { row, request in
                    HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                            Text(verbatim: row.title).font(Theme.body).foregroundStyle(Theme.font)
                            Text(verbatim: row.badge.line.isEmpty ? row.badge.word : row.badge.line)
                                .font(Theme.small).foregroundStyle(row.badge.kind.tint)
                        }
                        .frame(width: 420, alignment: .leading)
                        Button("Ablehnen") { decide(request, approve: false) }
                            .buttonStyle(.tv(height: 64))
                        Button("Freigeben") { decide(request, approve: true) }
                            .buttonStyle(.tv(height: 64))
                    }
                    .disabled(adminBusy == request)
                    .opacity(adminBusy == request ? 0.5 : 1)
                }
            }
            .padding(.horizontal, Theme.edgePage)
            .padding(.top, Theme.railsHeaderPadding)
            .focusSection()
        }
    }

    private func decide(_ request: Int64, approve: Bool) {
        adminBusy = request
        Task {
            await SeasonAdmin.decide(request, approve: approve, model: model, flow: flow)
            adminBusy = nil
        }
    }

    private func seasonRow(_ row: SwiftlyCore.SeerrSeasonRowInfo) -> some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
            Image(icon: row.selectable ? (row.selected ? "checkmark.square.fill" : "square") : "checkmark.circle")
                .frame(width: 38)
                .tvRowInk(row.selected ? Theme.accent : Theme.fontQuiet)
                .accessibilityHidden(true)
            // The row has a fixed height: the title takes one line and yields, the count or state beside it never wraps.
            Text(verbatim: row.title).lineLimit(1)
            Spacer(minLength: 0)
            if let episodes = row.episodes {
                Text(verbatim: episodes).tvRowInk(Theme.fontQuiet, quiet: true).lineLimit(1).fixedSize()
            } else if !row.selectable {
                Text(verbatim: row.badge.word.isEmpty ? row.badge.line : row.badge.word).tvRowInk(Theme.fontQuiet, quiet: true)
                    .lineLimit(1).fixedSize()
            }
        }
        .tvRowInk(row.selected ? Theme.accent : (row.selectable ? Theme.font : Theme.fontQuiet))
    }

    private func inquiry(_ text: String) -> some View {
        Text(verbatim: text)
            .font(Theme.body)
            .foregroundStyle(Theme.fontQuiet)
            .frame(width: 900, alignment: .leading)
            .padding(.vertical, SwiftlyTokens.TV.Spacing.sm).padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
            .background(Theme.area, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.button, style: .continuous))
    }
}
