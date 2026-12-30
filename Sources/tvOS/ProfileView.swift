import SwiftlyCore
import JellyfinKit
import SwiftUI
import SwiftlyDesign
import enum SwiftlyCore.HomeRowOrder
import struct SwiftlyCore.HomeRowMoveMode

/// Profile and settings.
///
/// **Two columns: the areas on the left, their rows on the right.** This is how
/// Apple's own tvOS settings are built, and the reason is the path: one long list
/// forces you to wander through it, and three columns of chips side by side are
/// not a structure but a shelf.
///
/// The groups are those of the iPhone version, where they are three pages in a
/// row (Profile, Settings, Playback). Here they sit side by side because there is
/// width and every saved jump counts on a remote.
struct ProfileView: View {
    /// Rows, titles, dimming, options and validation of the settings are the core's; the symbols,
    /// the layout and the TV wording (`SettingsWording`) stay here.
    private let feed = SettingsRowsFeed.shared
    let model: AppModel

    /// ProfileView is only ever drawn in the settings look.
    private var look: Bool { true }
    /// "Konto" first, as on the iPad and the Mac (element-18).
    @State private var section: SectionSelection = .account
    /// Which value row currently shows its choice.
    @State private var treeTick = 0
    @State private var opened: String?
    @State private var verification: String?
    /// Shows Quick Connect to add another account.
    @State private var accountRecord = false
    /// A new server or a second account on a known Plex/Emby server: the kind picker
    /// (or straight the kind's page), then its sign-in. `ServerRoute` says which.
    @State private var serverRoute: ServerRoute?
    /// Custom headers of the active server (issue #4).
    @State private var ownHeaders = false
    /// Connect Seerr, as a page of its own above everything: three fields and an
    /// on-screen keyboard need room that a row does not have.
    @State private var seerrOpen = false
    /// The page behind the one "Verwaltung" / "Meine Anfragen" row (the core's entry).
    @State private var managementRoute: ManagementHubRoute?
    @State private var communityTarget: CommunityTarget?
    @State private var logLinkOpen = false
    #if SWIFTLY_SHARE
    @State private var devicesOpen = false
    #endif
    /// Open-source licenses: full page, building blocks on the left, text on the right.
    @State private var licensesOpen = false
    /// Subtitle look: full page, picture on the left, rows on the right.
    @State private var subtitleLookOpen = false
    /// Support page and icon picker: a local flag, so the root's `presented` cover
    /// is the only one bound to the model.

    /// **Look first, then go in.** When focus moves through the areas on the left,
    /// the right side already shows the respective one, dimmed so it is clear you are
    /// not in yet. OK goes in, and focus then lands on the top row. Back returns to
    /// the same area on the left; only a second Back leaves the page.
    ///
    /// Before, the press switched the area and everything on the right was focusable
    /// at once: a step right landed somewhere in the list, geometrically, and the way
    /// back only worked with Left, because Back left the whole page immediately.
    @FocusState private var left: SectionSelection?
    @Environment(\.liveTv) private var liveTv
    @State private var editingChannels = false
    /// Focus is somewhere in the right column (read from the focus system, so Right, OK, Left and Back agree).
    @FocusState private var inside: Bool
    @FocusState private var right: RightTarget?
    /// The top row, where a step in lands, and every other row by its own name. **Never one value for several rows**: when a
    /// chosen option folds away with the focus on it, the system goes to the first view with the bound value, and with a shared
    /// one that was "Reihe hinzufügen" at the top of the page instead of the row that was open.
    private enum RightTarget: Hashable {
        case top, row(String)
        /// A row that can be taken off its list: a rail of the home list by its id, a genre by its name.
        case rail(String), genre(String)
        /// The row of `valueRow` with this title.
        static func value(_ title: LocalizedStringKey) -> RightTarget { .row(String(describing: title)) }
    }

    /// **Where the focus goes when the row under it is taken away**: the next one, else what stands below the list (its
    /// "hinzufügen" row). Set before the row is gone, as with a folded choice; without it the system took any row, far up.
    private func neighbour<ID: Equatable>(of id: ID, in ids: [ID], _ target: (ID) -> RightTarget, below: RightTarget) -> RightTarget {
        guard let at = ids.firstIndex(of: id), at + 1 < ids.count else { return below }
        return target(ids[at + 1])
    }

    private func railTarget(_ id: String) -> RightTarget {
        !showsLiveTv && id == visibleRows.first ? .top : .rail(id)
    }

    /// The Seerr sections of the Startseite list: the same keys the core and the Start page read.
    @AppStorage(SeerrArrival.hintKey) private var arrivalOn = true
    @AppStorage(SeerrArrival.requestsKey) private var requestsOn = false

    /// All genres the server knows, for "Add genre".
    @State private var allGenres: [String] = []
    /// **"None open" was a lie when the server had not answered.** A settings row has
    /// no room for a full-page notice, but its value can show the same wording as
    /// everywhere else.
    @State private var genresDisturbed = false

    /// Libraries and collections of the server, for "Add library".
    @State private var allLibraries: [Item] = []
    private var freeLibraries: [Item] {
        allLibraries.filter { b in !model.startLibraries.contains { $0.id == b.id } }
    }

    private var freeGenres: [String] {
        allGenres.filter { !model.startGenres.contains($0) }
    }

    /// The rows of the combined Home list that fit right now, in the core's order. While a row is being
    /// moved, the live order of the move mode.
    private var visibleRows: [String] {
        let ids = model.rowOrder.filter { id in
            // The core lists the Seerr sections only while Seerr is connected; each has its own switch.
            if id == HomeRowOrder.seerrArrival || id == HomeRowOrder.seerrRequests { return true }
            // A row this page has no words for is not listed: it left a move button without a name.
            guard let rail = StartRail(rawValue: id) else { return HomeRowOrder.library(of: id) != nil && model.rowNamed(id) }
            return rail.fits(disconnected: model.newAccessDisconnected)
        }
        return mover.movingRow == nil ? ids : mover.order.filter(ids.contains)
    }

    /// Move mode of the Home list (explicit state machine in the package: idle / moving, `reduce`).
    @State private var mover = HomeRowMoveMode(order: [], visible: [])

    private func leaveColumn() {
        left = section
    }

    /// Press on a row's move button: enter move mode, or commit while moving.
    private func pressMover(_ id: String) {
        if mover.movingRow == nil {
            mover = HomeRowMoveMode(order: model.rowOrder, visible: visibleRows)
            mover.reduce(.enter(row: id))
        } else if let order = mover.reduce(.commit) {
            model.storeOrder(order)
        }
    }

    @ViewBuilder private func homeRow(_ id: String) -> some View {
        let moving = mover.movingRow == id
        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
            if let library = HomeRowOrder.library(of: id) {
                let entry = model.startLibraries.first { $0.id == library }
                SwiftlyRow(.choice, name: entry?.name ?? "", value: String(localized: "Entfernen")) {
                    let next = neighbour(of: id, in: visibleRows, RightTarget.rail, below: .value("Reihe hinzufügen"))
                    // The row after the first one becomes the top row itself, once this one is gone.
                    let becomesTop = railTarget(id) == .top && visibleRows.count > 1
                    if !becomesTop { right = next }
                    model.startLibraries.removeAll { $0.id == library }
                    if becomesTop { Task { @MainActor in right = .top } }
                }
                .disabled(mover.movingRow != nil)
            } else if id == HomeRowOrder.seerrArrival || id == HomeRowOrder.seerrRequests {
                let isArrival = id == HomeRowOrder.seerrArrival
                let name = String(localized: isArrival ? "Anfrage ist da" : "Meine Anfragen")
                let on = isArrival ? arrivalOn : requestsOn
                Button {
                    if isArrival { arrivalOn.toggle() } else { requestsOn.toggle() }
                } label: {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                        Text(name)
                        Spacer(minLength: 40)
                        SwiftlySwitchGlyph(isOn: on, onFill: Theme.accent, size: .tv)
                    }
                }
                .buttonStyle(SwiftlyRowTVStyle(.settings(inset: SettingsLook.groupInset)))
                .padding(.horizontal, SwiftlyPartsTheme.rowInsetTV)
                .disabled(mover.movingRow != nil)
                .accessibilityRepresentation {
                    Toggle(isOn: .constant(on)) { Text(name) }
                }
            } else if let rail = StartRail(rawValue: id) {
                Button {
                    if model.startOut.contains(rail) { model.startOut.remove(rail) }
                    else { model.startOut.insert(rail) }
                } label: {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                        Text(rail.name)
                        Spacer(minLength: 40)
                        SwiftlySwitchGlyph(isOn: !model.startOut.contains(rail), onFill: Theme.accent, size: .tv)
                    }
                }
                .buttonStyle(SwiftlyRowTVStyle(.settings(inset: SettingsLook.groupInset)))
                .padding(.horizontal, SwiftlyPartsTheme.rowInsetTV)
                .disabled(mover.movingRow != nil)
                .accessibilityRepresentation {
                    Toggle(isOn: .constant(!model.startOut.contains(rail))) { Text(rail.name) }
                }
            }
            // Press: pick the row up. Up/Down on the remote move it (no animation: it repeats), press again
            // keeps the place, Menu puts it back.
            Button { pressMover(id) } label: {
                Image(icon: moving ? "checkmark" : "arrow.up.arrow.down")
                    .font(.app(size: TVSpec.valueIcon, weight: .semibold))
            }
            .buttonStyle(.tv(onlySymbol: true, height: TVSpec.iconButtonHeight))
            .disabled(mover.movingRow != nil && !moving)
            .onMoveCommand { direction in
                guard moving else { return }
                switch direction {
                case .up: mover.reduce(.up)
                case .down: mover.reduce(.down)
                default: break
                }
            }
            .onExitCommand {
                if moving { mover.reduce(.cancel) } else { leaveColumn() }
            }
            .accessibilityLabel(moving ? Text("Fertig") : Text("Verschieben"))
        }
        .padding(.trailing, look ? 0 : TVSpec.rowInset)
    }

    enum SectionSelection: String, CaseIterable, Identifiable {
        case home = "startseite", playback = "wiedergabe", tiles = "kacheln", server, account = "konto", community = "gemeinschaft"
        var id: String { rawValue }
        /// Areas that compose their own boxes (see `rows`).
        var hasGroups: Bool { self == .home || self == .playback || self == .tiles || self == .server || self == .account }
        var name: LocalizedStringKey {
            switch self {
            case .home:      LocalizedStringKey(ProfileView.coreLink("startseite"))
            case .playback:  LocalizedStringKey(ProfileView.coreLink("wiedergabe"))
            // The iPad's row name for the same page (`TilesRoute`: "Aussehen").
            case .tiles:     "Aussehen"
            case .server:    LocalizedStringKey(ProfileView.coreLink("serverUndAbgleich"))
            case .account:       "Konto"
            // The iPad's last row: "Hilfe" (rate, Discord, report a fault, log, licences, version).
            case .community: "Hilfe"
            }
        }
        /// The same symbols as the iPhone's settings list.
        var icon: String {
            switch self {
            case .home:         "house"
            case .playback:     "play"
            case .tiles:        "square.grid.2x2"
            case .server:       "server.rack"
            case .account:      "person"
            case .community:    "lifepreserver"
            }
        }
    }

    var body: some View {
        page
            // The rows of the playback and display areas come from the Rust core.
            .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
            // **Come back collapsed.** Otherwise leaving settings and returning later would
            // show the previous choice still open, and a half-expanded list looks like a
            // state you left behind without knowing.
            .onDisappear { opened = nil }
            // **If the page opens in the middle of an account switch** (focus then sits on
            // the profile picture at the top, a press opens the page again), finish the
            // switch immediately: new account active, picture in place. As on the iPhone,
            // `AccountSwitchTransition.complete`.
            .onAppear {
                AccountSwitchTransition.shared.complete()
                AccountSwitchTransition.note("profil offen: angemeldet \(model.session?.userName ?? "-")")
            }
            // Same when changing area: the row that was open does not exist on the new page.
            .onChange(of: section) { _, _ in opened = nil }
            .onChange(of: left) { _, new in
                guard let new else { return }
                section = new
            }
            .defaultFocus($left, section)
            // Once per visit: the server's genre list for "Add genre".
            .task {
                let fetched = await model.genres()
                genresDisturbed = fetched == nil
                if let fetched { allGenres = fetched }
                allLibraries = await model.startSelection()
            }
            #if DEBUG
            .task {
                guard let route = LiveRun.resignInRoute else { return }
                try? await Task.sleep(for: .seconds(1.5))
                serverRoute = route
            }
            #endif
            #if DEBUG
            // `-zeige einstellungen`: the page opens with focus on the first row on the right
            // (Immer Direct Play, area "Wiedergabe" selected), the state of the design picture.
            .task {
                let args = ProcessInfo.processInfo.arguments
                guard let i = args.firstIndex(of: "-zeige"), args.indices.contains(i + 1),
                      args[i + 1] == "einstellungen" else { return }
                try? await Task.sleep(for: .milliseconds(1200))
                // `-SwiftlyOpenSettings server|konto|wiedergabe|...` (the area's raw value) picks the area first, as on the Mac.
                if let k = args.firstIndex(of: "-SwiftlyOpenSettings"), args.indices.contains(k + 1),
                   let area = SectionSelection(rawValue: args[k + 1]) { section = area }
                toInGo()
            }
            #endif
    }

    /// One area on the left: the shared navigation row; the area shown on the right carries the selected surface.
    private func areaRow(_ b: SectionSelection) -> some View {
        SwiftlyRow(.navigation, symbol: b.icon, title: Text(b.name), value: areaValue(b)) {
            section = b
            toInGo()
        }
        .background(openArea(section == b))
        .focused($left, equals: b)
    }

    /// The surface of the area shown on the right, in the shape of the row's focus surface.
    @ViewBuilder private func openArea(_ open: Bool) -> some View {
        if open {
            RoundedRectangle(cornerRadius: SwiftlyTVLook.row, style: .continuous)
                .fill(SwiftlyTokens.Colors.baseWhite.color.opacity(SwiftlyTVLook.coverGlass))
        }
    }

    private var page: some View {
        VStack(alignment: .leading, spacing: 0) {
            // **No header above the columns.** The account stands on the left above the
            // areas: the left is what you choose (who, and which area), the right is what
            // you set. That way the right column starts at the top and all eight "Playback"
            // rows are visible without scrolling.
            HStack(alignment: .top, spacing: TVSpec.columnGap) {
                VStack(alignment: .leading, spacing: 0) {
                    // **The iPad's and Mac's profile list, in its order**: the title, the account card that opens "Konto", the
                    // settings with their values, Swiftly last. The open area is marked like the iPad's open row.
                    // Scrolls when it is longer than the screen (Live TV and requests add rows); focus brings it along. The title
                    // scrolls with it, so nothing slides over it.
                    ScrollView { VStack(alignment: .leading, spacing: 0) {
                        Text("Profil")
                            .font(Theme.subpageTitle)
                            .foregroundStyle(Theme.font)
                            .padding(.bottom, SettingsLook.hairlineMargin)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        VStack(alignment: .leading, spacing: TVSpec.groupGap) {
                            SettingGroup { accountCard }
                            // The iPad's card under the account: "Swiftly unterstützen".
                            SettingGroup {
                                supportCard
                                #if SWIFTLY_SHARE
                                // Under "Dein Look" in the same card: both are what the support gives. Only for someone who
                                // bought a plan: tips connect nothing, family sharing neither.
                                if SupportModel.shared.connectsDevices {
                                    SwiftlyRow(.navigation, symbol: "laptopcomputer", title: Text(verbatim: ShareWords.devices)) { devicesOpen = true }
                                }
                                #endif
                            }
                            // The iPad's "Funktionen": the switches that turn an area on (`ProfileGroups.features`).
                            if model.liveTvOffered || model.remoteServer != nil || requestsOffered {
                                SettingGroup(title: "Funktionen") {
                                    if model.liveTvOffered { liveSwitchRow() }
                                    if model.remoteServer != nil {
                                        SwiftlyRow(.toggle, symbol: SettingsRowsFeed.symbol("swiftlyConnect"),
                                                   title: feed.title("swiftlyConnect"), isOn: feed.binding("swiftlyConnect"))
                                    }
                                    if requestsOffered {
                                        SwiftlyRow(.toggle, symbol: SettingsRowsFeed.requestsSymbol,
                                                   title: Text("Anfragen (Bereich)"), isOn: $requestsArea)
                                    }
                                }
                            }
                            // The iPad's rows in its order; Downloads stay out (the TV has none).
                            SettingGroup(title: "Einstellungen") {
                                areaRow(.home)
                                areaRow(.playback)
                                areaRow(.tiles)
                                areaRow(.server)
                                picturesRow
                            }
                            SettingGroup { areaRow(.community) }
                        }
                    } }
                    .scrollIndicators(.hidden)
                    // The column's frame ends above the screen's bottom; the rows run on to it, as before the scroll.
                    .scrollClipDisabled()
                }
                // **Full height, because of the focus engine.** It moves focus only when
                // something focusable *adjoins* in the pressed direction. The column was only as
                // tall as its content; when a value row on the right expands lower than that
                // height ("Skip" is the second), nothing is left of the chips and Left did
                // nothing. Focus was stuck.
                //
                // Nothing changes visibly: the content stays at the top, only the section now
                // reaches the bottom.
                .frame(width: TVSpec.sectionColumnWidth, alignment: .topLeading)
                .frame(maxHeight: .infinity, alignment: .topLeading)
                .opacity(inside ? TVSpec.settingsColumnRestingOpacity : 1)
                .focusSection()
                // **Left comes back to the area you came from**, not to whichever one stands level with the row you
                // left: landing on an area switches to it.
                .defaultFocus($left, section, priority: .userInitiated)

                // **The reader is the whole motion.** When a row expands it is scrolled here,
                // and the scrolling itself is the soft movement tvOS brings anyway. Moving the
                // column by hand was hard and had to guess the height of the choice. Nothing is
                // guessed here: the list is as long as it is, and the reader brings the expanded
                // row into view.
                ScrollViewReader { reader in
                    ScrollView {
                        // **Each group is its own box with its title above on the bare background,
                        // like the groups on iPhone** ("Startseite", "Genres" were titles inside one
                        // big box). Areas with a single group get the area name as the title.
                        VStack(alignment: .leading, spacing: TVSpec.groupGap) {
                            if section.hasGroups {
                                rows
                            } else {
                                SettingGroup(title: section.name) { rows }
                            }
                        }
                    }
                    .scrollIndicators(.hidden)
                    .scrollClipDisabled()
                    .environment(\.settingsLook, true)
                    .environment(\.settingsActive, inside)
                    .environment(\.swiftlyRowsActive, inside)
                    .opacity(inside ? 1 : TVSpec.settingsColumnRestingOpacity)
                    .onChange(of: opened) { _, new in
                        guard let new else { return }
                        // Same curve and duration as the expansion, otherwise two motions run against
                        // each other.
                        withAnimation(Theme.motion(SwiftlyMotion.standard)) {
                            reader.scrollTo(new, anchor: .top)
                        }
                    }
                }
                // **Right goes in, like OK.** The column stays focusable, so the focus engine finds it beside the area
                // list; the default focus says where a step in lands: the top row.
                .focusSection()
                .focused($inside)
                .defaultFocus($right, .top, priority: .userInitiated)
                .onExitCommand { leaveColumn() }
            }
            .animation(Theme.motion(SwiftlyMotion.select), value: inside)
        }
        .padding(.horizontal, Theme.edgePage)
        .padding(.vertical, Theme.edgeTop)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .overlay(alignment: .top) {
            if let verification {
                SwiftlyToast(text: verification) { self.verification = nil }
                    .padding(.top, Theme.edgeTop)
            }
        }
        // Side margin: see `HomeView`. The system margin is removed so `edgePage` does
        // not sit on top of it and double.
        .ignoresSafeArea(edges: [.horizontal, .top])
        // The look's glow, the same on every main page; the page itself does not scroll.
        .background(alignment: .top) { LookGlowLayer() }
        // **Quick Connect, not a new sign-in form.** A name and password on a remote are
        // an imposition. The code exists anyway, and `sessionAdopt` adds the
        // session to the existing account instead of replacing it.
        .fullScreenCover(isPresented: $editingChannels) {
            if let liveTv { TVLiveEditPage(live: liveTv, model: model) { editingChannels = false } }
        }
        .fullScreenCover(isPresented: $accountRecord) {
            QuickConnectView(model: model) { accountRecord = false }
        }
        .fullScreenCover(isPresented: $ownHeaders) {
            TVOwnHeadersPage(model: model) { ownHeaders = false }
        }
        .fullScreenCover(item: $serverRoute) { route in
            TVAddServerFlow(model: model, route: route) { serverRoute = nil }
        }
        .fullScreenCover(item: $managementRoute) { route in
            TVManagementHub(model: model, route: route) { managementRoute = nil }
        }
        .fullScreenCover(isPresented: $seerrOpen) {
            SeerrConnectView(model: model, seerr: model.seerr) { seerrOpen = false }
        }
        .fullScreenCover(item: $communityTarget) { target in
            CodeHost(target: target) { communityTarget = nil }
        }
        .fullScreenCover(isPresented: $logLinkOpen) {
            TVLogLinkHost { logLinkOpen = false }
        }
        .fullScreenCover(isPresented: $subtitleLookOpen) {
            TVSubtitleLookView(model: model) { subtitleLookOpen = false }
        }
        .fullScreenCover(isPresented: $licensesOpen) {
            TVLicensesView { licensesOpen = false }
        }
        #if SWIFTLY_SHARE
        .fullScreenCover(isPresented: $devicesOpen) {
            TVConnectedDevicesView { devicesOpen = false }
        }
        #endif
    }

    /// Go in on the right, focus on the top row.
    ///
    private func toInGo() {
        right = .top
    }

    // MARK: Account

    /// **Who is signed in, without a box around it.**
    ///
    /// It used to be a card with the same fill, corner and padding as the settings
    /// card on the right, directly above the area list whose selected entry is also a
    /// filled, rounded box. Three filled boxes in one picture for three different
    /// things: who you are, where you are, what you set.
    ///
    /// **Not everything is a card.** The list on the right is one: it is the object
    /// you work on, and now the only filled box on the page. On the left the same
    /// content stands free on the background, on the same edge as "Areas" and the
    /// area names: 26. What the card gave in cohesion is now carried by spacing and a
    /// line.
    ///
    /// **The profile stays the first reach.** Whoever opens settings mostly wants to
    /// switch account, so the account strip stays at the very top and not in the
    /// "Account" area.
    /// The account as the iPad's card: picture, name, server; a press opens "Konto" on the right.
    /// The iPad's card under the account (`ProfileView.newLook`): "Swiftly unterstützen · Looks als Dankeschön", or for a
    /// supporter "Dein Look" with the look's name. It opens the support page, for a supporter the looks.
    private var supportCard: some View {
        let supporter = SupportModel.shared.isSupporter
        return SwiftlyRow(.navigation, mark: TVSupportMark(), markWidth: TVSupportMark.width,
                          title: Text(supporter ? "Dein Look" : "Swiftly unterstützen"),
                          under: Text(verbatim: supporter ? LookStore.shared.palette.look.name : String(localized: "Looks als Dankeschön"))) {
            if supporter { GiftFlow.shared.openLooks() } else { SupportModel.shared.open() }
        }
    }

    /// The iPad's row "Bilder: … · Leeren" (`ProfileGroups`): a press empties the stored posters and backgrounds.
    private var picturesRow: some View {
        SwiftlyRow(.action, symbol: "trash", title: Text("Bilder"),
                   value: pictureBytes.map { "\(DownloadRules.size($0)) · \(String(localized: "Leeren"))" },
                   action: {
                       Task {
                           await ImageStore.clear()
                           pictureBytes = await Task.detached(priority: .utility) { ImageStore.bytes() }.value
                       }
                   })
            .task { pictureBytes = await Task.detached(priority: .utility) { ImageStore.bytes() }.value }
    }

    private var accountCard: some View {
        SwiftlyRow(.navigation,
                   mark: ProfileCharacter(name: model.session?.userName ?? "?", image: model.userImageURL(),
                                          size: TVSpec.accountAvatar)
                       .modifier(TVSupporterAvatarBadge(size: TVSpec.accountAvatar)),
                   title: Text(verbatim: model.session?.userName ?? "—"),
                   under: Text(verbatim: serverRow)) {
            section = .account
            toInGo()
        }
        .background(openArea(section == .account))
        .focused($left, equals: .account)
    }

    /// The value the iPad's list shows beside an area: "6 Reihen", the playback summary, the server's name.
    private func areaValue(_ b: SectionSelection) -> String? {
        switch b {
        case .home:
            // The core counts from the store; these make the row draw again when a row is switched on or off beside it.
            _ = (model.rowOrder, model.startOut, model.startGenres, arrivalOn, requestsOn)
            return feed.profileLinkValue("startseite", model)
        case .playback: return feed.profileLinkValue("wiedergabe", model)
        case .server: return model.serverName
        default: return nil
        }
    }

    /// One account of the "Konto" page: picture, name, server; a press switches to it.
    private func accountRow(_ account: Session, current: Bool) -> some View {
        SwiftlyRow(.navigation,
                   mark: ProfileCharacter(name: account.userName, image: model.userImageURL(for: account),
                                          size: TVSpec.accountStripCircle),
                   title: Text(verbatim: account.userName),
                   under: Text(verbatim: onActiveServer(account) ? serverRow : (account.serverURL.host() ?? "")),
                   // The active account carries the tick, as on the Mac's "Konto" page.
                   trailingIcon: current ? Image(icon: "checkmark") : nil) {
            if !current { model.switchAccount(toward: account.accountKey) }
        }
    }

    /// Another account on the connected server, by its kind: Jellyfin through Quick Connect, Emby and Plex in the
    /// shared sign-in (`TVAddServerFlow`).
    private func addAccount() {
        switch model.session?.kind {
        case .plex?, .emby?:
            serverRoute = ServerRoute(preset: model.session?.serverURL, kind: model.session?.kind)
        default:
            accountRecord = true
        }
    }

    /// Name and version are known of the connected server only, for every account on it (as on the iPhone and the Mac, F-362).
    private func onActiveServer(_ account: Session) -> Bool {
        account.accountKey == model.session?.accountKey
            || model.sessionServer.map { model.accounts(on: $0).contains { $0.accountKey == account.accountKey } } ?? false
    }

    private var serverRow: String {
        [model.serverName, model.serverVersion.map { "\(kindName) \($0)" }]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// The kind of the active server as the user reads it ("Plex (Beta)"), as on the iPhone.
    private var kindName: String { model.session?.serverKindShownName ?? ServerKind.jellyfin.shownName }

    /// Seerr signs in with the media server's account, which not every kind has.
    /// Without it the area would be empty (`SettingsView`).
    private var showsIntegration: Bool { model.showsSeerrSettings }
    private var showsLiveTv: Bool { liveTv?.showsTab == true }
    /// The one switch for requests (the iPad's `ProfileGroups`), only where Seerr is offered.
    @AppStorage("anfragenAn") private var requestsArea = true
    /// The stored pictures' size for the "Bilder" row; `nil` until measured.
    @State private var pictureBytes: Int64?
    private var requestsOffered: Bool { model.can(.seerr) && model.seerr.requestsOffered }

    // MARK: Rows per area

    @ViewBuilder
    private var rows: some View {
        switch section {
        case .home:
            // Only on a server that offers Live TV: the core gives the switch only then, and an empty group left the
            // heading standing alone above "Startseite".
            // The switch itself stands under "Funktionen" on the left, as on the iPad; the channels stay here.
            if showsLiveTv {
                SettingGroup(title: "Live TV") {
                    SwiftlyRow(.action, symbol: "tv", title: "Sender bearbeiten") { editingChannels = true }
                        .focused($right, equals: .top)
                }
            }
            SettingGroup(title: corePage(.home)) {
                ForEach(visibleRows, id: \.self) { id in
                    // Without the Live TV group the first home row is where a press on the area lands.
                    homeRow(id).focused($right, equals: railTarget(id))
                }
                valueRow("Reihe hinzufügen",
                          value: freeLibraries.isEmpty ? String(localized: "Keins offen") : "",
                          entries: freeLibraries,
                          label: \.name,
                          an: { _ in false },
                          select: { model.startLibraries.append(StartLibrary($0)) })
                coreToggle("neuGetrennt")
                coreToggle("weiterschauenEineReihe")
            }
            SettingGroup(title: coreGroup(.home, 2)) {
                // Jellyfin's "Next Up" options, synced; asked of the server with the next home load.
                coreToggle("naechsteWiederschauen")
                coreValueRow("naechsteMaxTage")
            }
            // **One list, two forms.** Which genres is set once; whether they show as rows
            // below or as chips on top is only the form.
            SettingGroup(title: "Genres") {
                ForEach(model.startGenres, id: \.self) { name in
                    SwiftlyRow(.choice, name: name, value: String(localized: "Entfernen")) {
                        right = neighbour(of: name, in: model.startGenres, RightTarget.genre, below: .value("Genre hinzufügen"))
                        withAnimation(Theme.reveal) {
                            model.startGenres.removeAll { $0 == name }
                        }
                    }
                    .focused($right, equals: .genre(name))
                }
                valueRow("Genre hinzufügen",
                          value: genresDisturbed && allGenres.isEmpty
                                ? String(localized: "Server ist abgetaucht")
                                : (freeGenres.isEmpty ? String(localized: "Keins offen") : ""),
                          entries: freeGenres.map { GenreSelection(name: $0) },
                          label: \.name,
                          an: { _ in false },
                          select: { model.startGenres.append($0.name) })
            }

        case .playback:
            // Built 1:1 from the design (tv-settings.html n2): Bild und Ton (Qualität, Ton, Untertitel, Untertitel-Aussehen,
            // Bildrate), Ablauf, Im Player. Rows, titles, values, options and dimming come from the core's `.playback` tree page,
            // the same page the iPhone and Mac read; this view only places them. Where the design puts the frame-rate switch
            // (Bild und Ton) the tree has it under Im Player (TV only), so it is moved here.
            let pic = ["quality", "tonSprache", "subtitles", "utAussehen", "bildrateAnpassen"]
            let flow = ["naechsteAuto", "introAbspannAuto", "naechsteKnopfAus", "skip"]
            let anchor = pic.first { treeRow($0)?.enabled == true }
            SettingGroup(title: coreGroup(.playback, 0)) { treeRows(pic, anchor: anchor) }
            SettingGroup(title: coreGroup(.playback, 1)) { treeRows(flow, anchor: nil) }
            SettingGroup(title: coreGroup(.playback, 2)) {
                treeRows((tree(.playback)?.sections.last?.rows.map(\.key) ?? []).filter { $0 != "bildrateAnpassen" }, anchor: nil)
            }

        case .tiles:
            // **"Your look" first**, where the profile has one to show (see `TVLookEntry`).
            let looksShown = TVLookEntry.shown
            SettingGroup(title: corePage(.tiles)) {
                if looksShown {
                    TVLookEntryItem()
                        .focused($right, equals: .top)
                }
                coreToggle("fortschritt", icon: "chart.bar")
                    .focused($right, equals: looksShown ? nil : .top)
                coreToggle("merklisteAn", icon: "bookmark")
                if feed.row("gesehenVonAn") != nil {
                    coreToggle("gesehenVonAn", icon: "eye")
                }
                coreToggle("alphabetAn", icon: "textformat.abc")
                coreToggle("titelAlsLogo", icon: "textformat")
                if feed.row("fehlendeFolgenAn") != nil {
                    coreToggle("fehlendeFolgenAn", icon: "rectangle.dashed")
                }
                if feed.row("folgenbildInListen") != nil {
                    coreToggle("folgenbildInListen", icon: "photo")
                }
            }

        case .server:
            // Same order as the design: one server row (OK checks the connection), Seerr, sync, then Advanced.
            SettingGroup(title: "Server") {
                SwiftlyRow(.value, symbol: "externaldrive.connected.to.line.below", name: model.serverName ?? String(localized: "Server"),
                           value: model.serverVersion.map { "\(kindName) \($0)" } ?? "—") {
                    Task { verification = await model.connectionCheck(deadline: .seconds(12)) }
                }
                .focused($right, equals: .top)
                if model.showsSeerrSettings {
                    SwiftlyRow(.navigation, symbol: "sparkle.magnifyingglass", title: Text("Seerr"), under: feed.under("seerr"),
                               value: model.seerr.connected ? String(localized: "Verbunden") : String(localized: "Nicht verbunden")) {
                        seerrOpen = true
                    }
                    if model.seerr.connected {
                        TVManagementEntry(model: model) { managementRoute = $0 }
                    }
                }
            }
            if model.can(.settingsSync) {
                SettingGroup(title: "Abgleich", footer: syncFooter) {
                    coreToggle("einstellungenSync", icon: "arrow.triangle.2.circlepath")
                }
            }
            SettingGroup(title: "Erweitert") {
                // For servers behind a service like Cloudflare Access (issue #4).
                SwiftlyRow(.navigation, symbol: "key", name: feed.titleString("eigeneHeader"), value: feed.shown("eigeneHeader")) { ownHeaders = true }
                // The buffer level (the core offers it where the engine honours it).
                if feed.row("pufferstufe") != nil {
                    // The tree names it "Netzwerk" (the design); the flat row says "Puffer".
                    coreValueRow("pufferstufe", icon: "wifi", named: treeTitle(.advanced, "pufferstufe"))
                }
            }

        case .community:
            // **As a code, not a link**: the TV has no browser.
            // First and prominent: the entry App Review is pointed to, always here.
            // The support page is the shared one (`SupportModel.presented`, drawn by
            // `TVSupportPage`), and a supporter sees the status first.
            if SupportModel.shared.isSupporter {
                TVSupportStatusEntry()
            }
            TVSupportEntry { GiftFlow.shared.openLooks() }
            .focused($right, equals: .top)
            SwiftlyRow(.navigation, symbol: "star", title: "Swiftly bewerten") { communityTarget = .rate }
            SwiftlyRow(.navigation, symbol: "bubble.left.and.bubble.right", title: "Discord beitreten") { communityTarget = .discord }
            SwiftlyRow(.navigation, symbol: "ladybug", title: "Fehler melden") { communityTarget = .error }
            SwiftlyRow(.navigation, symbol: "doc.text", title: "Protokoll teilen") { logLinkOpen = true }
            // Last, because it sets nothing: it shows what is in the app and where the
            // source of VLCKit is (LGPL).
            SwiftlyRow(.navigation, symbol: "text.book.closed", title: "Open-Source-Lizenzen") { licensesOpen = true }
            TVVersionEntry()

        case .account:
            // Settings follow the account to every device (`SettingsSyncRun`).
            // Only servers that keep display preferences (`ServerCapability.settingsSync`).
            // **"Add another account" is the plus in the account card**, where the accounts
            // stand. "Add server" in the Server area is the same path.
            // u7-1b (UNBUILT): accounts the core could not read: one focusable row each, a press signs in again.
            // The sentence is said once above the rows (`UnreadableAccounts`).
            // The iPad's and Mac's "Konto" page: the accounts as rows (a press switches), then what can be added.
            SettingGroup(title: "Konten") {
                ForEach(model.accounts, id: \.accountKey) { account in
                    if account.accountKey == model.session?.accountKey {
                        accountRow(account, current: true).focused($right, equals: .top)
                    } else {
                        accountRow(account, current: false)
                    }
                }
            }
            // Asked here, not only in the entries: an empty entry block would still take its gap between the groups.
            .task { UnreadableAccounts.shared.refresh() }
            if !UnreadableAccounts.shared.rows.isEmpty {
                UnreadableAccountsTVEntries { serverRoute = UnreadableAccounts.route(for: $0) }
            }
            SettingGroup(title: "Hinzufügen") {
                SwiftlyRow(.navigation, symbol: "plus", title: "Konto hinzufügen") { addAccount() }
                SwiftlyRow(.navigation, symbol: "externaldrive.connected.to.line.below", title: "Server hinzufügen") { serverRoute = ServerRoute() }
            }
            SettingGroup {
            // The way back from "off" in the cold-start picker.
            AskAtLaunchEntry()
            // **Affects only the active account.** If others exist, the app switches to the
            // next one; only at the last one does it go back to sign-in. That logic lives in
            // the state holder, not here.
            }
            SettingGroup {
                SwiftlyRow(.action, symbol: "rectangle.portrait.and.arrow.right", title: "Abmelden") { model.signOut() }
            }
        }
    }

    /// The Live TV tab switch (SP-084) as the core's settings tree serves it: dimmed with its own line
    /// ("Dieser Server hat kein Live TV.") when the server has none.
    @ViewBuilder
    private func liveSwitchRow() -> some View {
        // Read the counter so a press redraws the row, but never use it as the row's `.id`: a new identity drops the focus and it
        // jumped up to Profile. The row keeps its place; only its value changes.
        let _ = liveRedraw
        let kind: SwiftlyCore.ServerKind = switch model.session?.kind { case .plex: .plex; case .emby: .emby; default: .jellyfin }
        let facts = SwiftlyCore.SettingsAppFactsNow(
            kind: kind, liveTv: model.liveTvOffered, look: .noLook, accountName: model.session?.userName ?? "",
            isAdministrator: false, hub: nil, downloadsRunning: 0, version: VersionNumber.outBundle,
            supporter: false, cloudAvailable: false,
            addable: SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: []),
            seerr: nil, diskTotalBytes: 0, severalServers: false)
        let input = AppCore.shared.raw.settingsTreeInputNow(facts: facts, locale: AppCore.language)
        let row = feed.core.page(.profile, input: input)?.sections.flatMap(\.rows).first { $0.key == "liveAktiv" }
        if let row, case .switch(let on) = row.control {
            SwiftlyRow(.toggle, symbol: "tv", title: Text(row.title), under: row.under.map { Text($0) }, isOn: Binding(get: { on }, set: { _ in ({
                try? feed.core.setSwitch(row.key, !on); liveTv?.setSwitch(!on); liveRedraw += 1; _ = feed.facts(model)
            })() }))
            .disabled(!row.enabled)
        }
    }
    @State private var liveRedraw = 0

    /// The core's settings-tree input (same facts the Live TV switch reads).
    private func coreTreeInput() -> SwiftlyCore.SettingsTreeInput {
        let kind: SwiftlyCore.ServerKind = switch model.session?.kind { case .plex: .plex; case .emby: .emby; default: .jellyfin }
        let facts = SwiftlyCore.SettingsAppFactsNow(
            kind: kind, liveTv: model.liveTvOffered, look: .noLook, accountName: model.session?.userName ?? "",
            isAdministrator: false, hub: nil, downloadsRunning: 0, version: VersionNumber.outBundle,
            supporter: false, cloudAvailable: false,
            addable: SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: []),
            seerr: nil, diskTotalBytes: 0, severalServers: false)
        return AppCore.shared.raw.settingsTreeInputNow(facts: facts, locale: AppCore.language)
    }
    /// The line under the sync switch as the core words it (`stored_sync_footer`): "Auf deinem Server gespeichert. Zuletzt abgeglichen: vor ...".
    private var syncFooter: String? {
        feed.core.page(.serverSync, input: coreTreeInput())?.sections.first { $0.rows.contains { $0.key == "einstellungenSync" } }?.footer
    }
    /// Title of a group box: the core's section title of that page (never typed here).
    private func coreGroup(_ id: SwiftlyCore.PageId, _ index: Int) -> String {
        let sections = feed.core.page(id, input: coreTreeInput())?.sections ?? []
        return sections.indices.contains(index) ? sections[index].title : ""
    }
    /// Title of a page as the core names it.
    /// The title of one row on a page of the core's settings tree.
    private func treeTitle(_ id: SwiftlyCore.PageId, _ key: String) -> String? {
        feed.core.page(id, input: coreTreeInput())?.sections.flatMap(\.rows).first { $0.key == key }?.title
    }
    private func corePage(_ id: SwiftlyCore.PageId) -> String {
        feed.core.page(id, input: coreTreeInput())?.title ?? ""
    }
    /// Title of one link row on the core's profile page (the area names on the left).
    static func coreLink(_ key: String) -> String {
        let kind = SwiftlyCore.ServerKind.jellyfin
        let facts = SwiftlyCore.SettingsAppFactsNow(
            kind: kind, liveTv: false, look: .noLook, accountName: "", isAdministrator: false, hub: nil,
            downloadsRunning: 0, version: VersionNumber.outBundle, supporter: false, cloudAvailable: false,
            addable: SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: []),
            seerr: nil, diskTotalBytes: 0, severalServers: false)
        let input = AppCore.shared.raw.settingsTreeInputNow(facts: facts, locale: AppCore.language)
        let page = SettingsRowsFeed.shared.core.page(.profile, input: input)
        return page?.sections.flatMap(\.rows).first { $0.key == key }?.title ?? ""
    }

    /// The core's tree page, re-read after every write (`treeTick`).
    private func tree(_ id: SwiftlyCore.PageId) -> SwiftlyCore.SettingsPage? {
        _ = treeTick
        return feed.core.page(id, input: coreTreeInput())
    }
    private func treeRow(_ key: String) -> SwiftlyCore.SettingsTreeRow? {
        tree(.playback)?.sections.flatMap(\.rows).first { $0.key == key && $0.showsOn.tv }
    }
    /// The rows of one design group, in the design's order, from the core's playback page; the first touchable row carries the focus anchor.
    @ViewBuilder
    private func treeRows(_ keys: [String], anchor: String?) -> some View {
        let shown = keys.compactMap { treeRow($0) }
        // The rows bring their own hairline inside a group.
        ForEach(shown, id: \.key) { row in
            treeRowView(row, top: row.key == anchor)
        }
    }
    @ViewBuilder
    private func treeRowView(_ row: SwiftlyCore.SettingsTreeRow, top: Bool) -> some View {
        // The design draws Qualität with the gauge (the app's "speedometer") and Bildrate with the film (the tree names no symbol for it).
        let icon = row.key == "quality" ? "speedometer" : (row.icon ?? (row.key == "bildrateAnpassen" ? "film" : "gearshape"))
        switch row.control {
        case .switch(let on):
            SwiftlyRow(.toggle, symbol: icon, title: Text(verbatim: row.title), isOn: Binding(get: { on }, set: { _ in ({
                try? feed.core.setSwitch(row.key, !on); treeTick += 1
            })() }))
            .disabled(!row.enabled)
            .focused($right, equals: top ? .top : .row(row.key))
        case .choice(let current, let shown, let options):
            valueRow(named: row.title, icon: icon, value: shown,
                     entries: options.map { CoreOption(value: $0.value, label: $0.label, selected: $0.value == current) },
                     label: \.label, an: { $0.selected },
                     select: { try? feed.core.setChoice(row.key, $0.value); treeTick += 1 }, top: top)
            .disabled(!row.enabled)
        case .link(_, let value, _):
            SwiftlyRow(.navigation, symbol: icon, name: row.title, value: value) { subtitleLookOpen = true }
                .disabled(!row.enabled)
        default:
            EmptyView()
        }
    }

    /// A switch row of the core: its title, second line, dimming and write; the symbol is ours.
    @ViewBuilder
    private func coreToggle(_ key: String, icon: String? = nil) -> some View {
        if let row = feed.row(key) {
            SwiftlyRow(.toggle, symbol: icon, title: feed.title(key), under: feed.under(key), isOn: Binding(get: { feed.isOn(key) }, set: { _ in ({
                feed.setSwitch(key, !feed.isOn(key))
            })() }))
            .disabled(!row.enabled)
        }
    }

    /// One choice of a core row, as the page lists it: the core's options, picked through the core.
    private struct CoreOption: Identifiable {
        let value: String
        let label: String
        let selected: Bool
        var id: String { value }
    }

    /// A value row of the core that expands its options below it; dimmed when the core says so.
    @ViewBuilder
    private func coreValueRow(_ key: String, icon: String? = nil, top: Bool = false, named: String? = nil) -> some View {
        if let row = feed.row(key) {
            valueRow(named: named ?? feed.titleString(key), icon: icon, value: feed.shown(key) ?? "",
                     entries: feed.options(key).map { CoreOption(value: $0.value, label: $0.label, selected: $0.selected) },
                     label: \.label, an: { $0.selected }, select: { feed.choose(key, $0.value) }, top: top)
            .disabled(!row.enabled)
        }
    }

    private func valueRow<E: Identifiable>(named: String, icon: String? = nil, value: String,
                                           entries: [E], label: @escaping (E) -> String,
                                           an: @escaping (E) -> Bool, select: @escaping (E) -> Void,
                                           top: Bool = false) -> some View {
        valueRow("", named: named, icon: icon, value: value, entries: entries, label: label, an: an,
                 select: select, top: top)
    }

    /// **One transaction for the whole list, not one per row**: a `withAnimation` on the change itself puts every row
    /// in one movement; per-row animations made the rows below jump or lag behind each other.
    private func toggleChoice(_ key: String) {
        withAnimation(Theme.motion(SwiftlyMotion.standard)) {
            opened = opened == key ? nil : key
        }
    }

    /// Row with a value on the right. Pressing expands the choice below it instead of
    /// putting it in a sheet, which costs extra steps.
    private func valueRow<E: Identifiable>(_ title: LocalizedStringKey, named: String? = nil, icon: String? = nil, value: String,
                                            entries: [E],
                                            label: @escaping (E) -> String,
                                            an: @escaping (E) -> Bool,
                                            select: @escaping (E) -> Void,
                                            top: Bool = false) -> some View {
        let key = named ?? String(describing: title)
        let place: RightTarget = top ? .top : .row(key)
        return VStack(alignment: .leading, spacing: 0) {
            Group {
                if let named {
                    SwiftlyRow(.choice, symbol: icon, name: named, value: value, expanded: opened == key) { toggleChoice(key) }
                } else {
                    SwiftlyRow(.choice, symbol: icon, title: title, value: value, expanded: opened == key) { toggleChoice(key) }
                }
            }
            .focused($right, equals: place)

            if opened == key {
                // **The same row shape, just indented.** A choice in a settings list looks like
                // the list, with a checkmark on the selected one, as every app does it.
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(entries) { entryRecord in
                        // Interpolated, not as a key: "30 s" is a value and would otherwise appear as a
                        // gap in the catalog.
                        SwiftlyRow(.listEntry, title: Text("\(label(entryRecord))"), selected: an(entryRecord)) {
                            select(entryRecord)
                            // Back to the row that opened the list, before the option under the focus is gone.
                            right = place
                            opened = nil
                        }
                    }
                }
                .padding(.leading, look ? TVSpec.rowSymbolColumn + SettingsLook.rowGap : TVSpec.rowInset)
                .focusSection()
                .transition(.opacity)
            }
        }
        // Target for the reader so the expanded row comes into view.
        .id(key)
    }
}

// MARK: - Group

// MARK: - Rows

/// An area in the left column. Selected is accent, focused is the calm surface:
/// The same rule as everywhere.
struct SectionStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    let an: Bool
    // While focus is in the rows the whole column rests dimmed (`ProfileView`); the choice keeps its accent.

    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration, an: an)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        let an: Bool
        @Environment(\.isFocused) private var focus

        var body: some View {
            configuration.label
                // **The weight stays.** The color turns gray, not the position: you should find
                // where you were when going back, and a change of weight would also shift the
                // row.
                // **Selected is accent type and tint here, and VoiceOver sees neither.** The
                // main navigation of settings said its choice only through color; without this
                // trait the open area sounds like any other. The filter chip and `BarsStyle`
                // already do it this way.
                .accessibilityAddTraits(an ? [.isButton, .isSelected] : .isButton)
                .font(.app(size: 30, weight: .semibold))  // lint-components: allow tv type role pending (Design)
                .foregroundStyle(fontColor)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, TVSpec.rowInset)
                .frame(height: Theme.rowsHeight)
                .background(reason, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.row, style: .continuous))
                .settingsLift(focus)
                .animation(Theme.focusAnimation, value: focus)
        }

        /// **Four states, four looks.** Selected used to be a filled accent surface, the
        /// only place in the app where accent carried a surface, and when focus was on
        /// it, it looked the same: you could not see where you stood. Now accent carries
        /// type and tint, as in the sidebar on iPad and Mac, focus carries the light
        /// surface, and both together the stronger tint.
        private var fontColor: Color {
            if focus { return Theme.reason }
            guard an else { return Theme.font }
            return Theme.accent
        }

        private var reason: Color {
            switch (an, focus) {
            // **Focus is white**, as on every other control; the accent tint is the choice.
            case (_, true):      Theme.focusWhite
            case (true, false):  Theme.accent.opacity(TVSpec.sectionSelectedOpacity)
            case (false, false): .clear
            }
        }
    }
}

/// **The symbol column of a settings row**, as on iPhone (symbol 20 in a 26 column there,
/// double here). White like the title: the symbol names the row, it states nothing.
struct EntrySymbol: View {
    let icon: String?
    var body: some View {
        if let icon {
            Image(icon: icon, size: TVSpec.rowSymbol)
                .font(.app(size: TVSpec.rowSymbol))
                .frame(width: TVSpec.rowSymbolColumn)
                .accessibilityHidden(true)
        }
    }
}

/// A server genre in the choice list.
struct GenreSelection: Identifiable {
    let name: String
    var id: String { name }
}

/// Hairline between rows.
struct SeparatorLine: View {
    @Environment(\.settingsLook) private var look

    var body: some View {
        if look {
            // Design: the hairline is the last pixel inside the 84 high row, so the line takes no
            // height of its own.
            Color.clear
                .frame(height: 0)
                .overlay(alignment: .bottom) {
                    Rectangle().fill(Theme.line).frame(height: 1).offset(y: -1)
                }
        } else {
            Rectangle().fill(Theme.line)
                .frame(height: TVSpec.hairline)
                .padding(.horizontal, TVSpec.rowInset)
        }
    }
}

/// The other accounts and the plus, at the bottom of the account card.
///
/// **The signed-in account is no longer in it.** It stands large above; as a
/// circle in the row it would appear twice. A press on another account switches,
/// the plus adds one via Quick Connect. The plus is always there, so even with a
/// single account there is something to focus that does something.
private struct AccountsStrip: View {
    let model: AppModel
    let record: () -> Void

    private let size: CGFloat = TVSpec.accountStripCircle

    /// Where the profile pictures are, globally: the account switch lifts the
    /// selected one from there. In a plain class so focus steps do not rebuild at
    /// every frame, as on the iPhone.
    @State private var circles = CircleStore()
    private final class CircleStore {
        var frameRect: [String: CGRect] = [:]
    }

    /// **Switch, with motion**, see `AccountSwitchTransition`. The picture flies as a
    /// finished layer from here to the profile picture at the top right, the page
    /// fades out, the home page comes in staggered.
    private func switchTo(toward account: Session) {
        let from = circles.frameRect[account.accountKey] ?? .zero
        let address = model.userImageURL(for: account)
        let withoutImage = address.map { ImageCache.shared.image($0) == nil } ?? true
        AccountSwitchTransition.shared.start(
            account: account.accountKey,
            image: ProfileCharacter(name: account.userName, image: address,
                                size: max(from.width, 1) * 1.06, withoutImage: withoutImage),
            from: from, area: Theme.reason, address: address) {
            model.switchAccount(toward: account.accountKey)
        }
    }

    var body: some View {
        // Scrolls sideways: a 6th account must not run out of the 460 pt column.
        ScrollView(.horizontal, showsIndicators: false) {
        HStack(spacing: SettingsLook.accountStripSpacing) {
            // **All accounts, not only this server's.** The bundle holds several servers;
            // with two you find both here. They are told apart by `accountKey`, because
            // the same user ID can exist on two servers.
            ForEach(model.accounts.filter { $0.accountKey != model.session?.accountKey },
                    id: \.accountKey) { account in
                Button {
                    switchTo(toward: account)
                } label: {
                    ProfileCharacter(name: account.userName,
                                  image: model.userImageURL(for: account),
                                  size: size)
                        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
                            circles.frameRect[account.accountKey] = $0
                        }
                }
                .buttonStyle(AccountStripStyle(size: size))
                .accessibilityLabel(Text("Zu \(account.userName) wechseln"))
            }

            Button(action: record) {
                Image(icon: "plus")
                    .font(.app(size: 30, weight: .semibold))  // lint-components: allow tv type role pending (Design)
                    .foregroundStyle(Theme.font)
                    // Design: a round field, white 10 %, the same size as the circles next to it.
                    .frame(width: size, height: size)
                    .background(SwiftlyTokens.Colors.surfaceTranslucentTv.color, in: Circle())
            }
            .buttonStyle(AccountStripStyle(size: size))
            .accessibilityLabel(Text("Weiteres Konto hinzufügen"))
        }
        .padding(.vertical, SwiftlyTokens.TV.Spacing.sm)  // room for the focus lift
        }
        .scrollClipDisabled()
        .focusSection()
        #if DEBUG
        // **Self-test** (`-kontowechsellauf`): the same path as a press, without
        // operation; a second press in the middle of the switch must go nowhere.
        .task {
            guard AccountSwitchRun.an, !AccountSwitchRun.wasTapped else { return }
            AccountSwitchRun.wasTapped = true
            try? await Task.sleep(for: .milliseconds(1500))
            guard let s = model.session,
                  let target = model.accounts(on: s.serverURL)
                      .first(where: { $0.accountKey != s.accountKey })
            else { return }
            AccountSwitchTransition.note("selbsttest: druck auf \(target.userName)")
            switchTo(toward: target)
            try? await Task.sleep(for: .milliseconds(200))
            AccountSwitchTransition.note("selbsttest: zweiter druck")
            switchTo(toward: target)
        }
        #endif
    }
}

/// Focus as the tiles give it (lift, growth, the picture brightening; no ring), round or square
/// (``View/pictureFocus(_:shape:dim:grow:)``).
private struct AccountStripStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    let size: CGFloat
    var square = false

    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration, size: size, square: square)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        let size: CGFloat
        let square: Bool
        @Environment(\.isFocused) private var focus

        var body: some View {
            Group {
                if square {
                    configuration.label.pictureFocus(focus, shape: RoundedRectangle(cornerRadius: SwiftlyTVLook.button, style: .continuous),
                                                     dim: TVSpec.pictureDimIdle)
                } else {
                    configuration.label.pictureFocus(focus, shape: Circle(), dim: TVSpec.pictureDimIdle)
                }
            }
            .frame(width: size, height: size)
        }
    }
}

// MARK: - Settings look

/// **The measures of the settings page as the approved design draws them** (`screens.mjs`,
/// `einstellungen`). Kept here, next to the page, because only the settings use them.
enum SettingsLook {
    /// Gap between symbol column, title and value in a row.
    static let rowGap: CGFloat = 28
    /// Gap between a value and its arrow.
    static let valueGap: CGFloat = 12
    /// Inside a group, left and right; the focus surface reaches over it by the same amount.
    static let groupInset: CGFloat = 26
    /// Between a group's edge and its rows, all around (`SettingGroup` keeps the same).
    static let groupEdge: CGFloat = 10
    /// Between a group title and its box.
    static let groupTitleGap: CGFloat = 20
    static let hairlineMargin: CGFloat = 28
    static let leftHeadingBottom: CGFloat = 16
    static let sectionGap: CGFloat = 4
    static let accountStripTop: CGFloat = 22
    static let accountStripSpacing: CGFloat = 16
    static let toggleKnob: CGFloat = 42
    static let toggleInset: CGFloat = 4
}

extension EnvironmentValues {
    /// The rows are drawn in the settings design (white focus surface over the group, hairline in the row).
    var settingsLook: Bool {
        get { swiftlyRowsSettingsLook }
        set { swiftlyRowsSettingsLook = newValue }
    }
    /// The right column is entered. Before that it is switched off, which must not look dimmed.
    var settingsActive: Bool {
        get { swiftlyRowsActive }
        set { swiftlyRowsActive = newValue }
    }
}

extension View {
    /// The one tvOS lift (`lift`). The design's `0 28 56 .6` read as heavy on the device.
    func settingsLift(_ on: Bool) -> some View {
        lift(on)
    }
}

/// A group title of the settings: 44/700, no inset.
private struct SettingsHeading: View {
    let text: LocalizedStringKey
    var body: some View {
        Text(text)
            .font(Theme.rail)
            .tracking(Theme.lockRail)
            .foregroundStyle(Theme.font)
    }
}

/// u7-1b (UNBUILT): the notice and one focusable `ActionRow` per account the core could not read.
struct UnreadableAccountsTVEntries: View {
    let signIn: (UnreadableAccounts.Row) -> Void
    @State private var state = UnreadableAccounts.shared

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
            if !state.rows.isEmpty {
                if let notice = state.notice {
                    Text(verbatim: notice)
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontQuiet)
                }
                ForEach(state.rows) { row in
                    SwiftlyRow(.choice, mark: Image(UnreadableAccounts.brand(row.kind)).resizable().scaledToFit(),
                               title: Text(verbatim: UnreadableAccounts.name(row.kind)), value: row.under) { signIn(row) }
                    SeparatorLine()
                }
            }
        }
        .task { state.refresh() }
        .onDisappear { state.markTold() }
    }
}
