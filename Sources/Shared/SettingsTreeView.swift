import JellyfinKit
import SwiftUI
#if canImport(SwiftlyCore)
import SwiftlyCore
import SwiftlyDesign

/// Where a settings page of the core's tree is pushed.
struct SettingsTreeRoute: Hashable { let page: SwiftlyCore.PageId }

/// **One generic page of the core's `SettingsTree`** (`SettingsVm.page`): title, sections, rows and the
/// kind of each row (`SettingsRowControl`) come from the core; this view draws one thing per kind and forwards
/// taps as intents. It holds no setting logic. A row the core marks `showsOn` another form factor is skipped.
struct SettingsTreeView: View {
    let model: AppModel
    let page: SwiftlyCore.PageId
    @Environment(\.wide) private var wide
    @State private var ask: SwiftlyCore.ConfirmKind?
    @State private var accountPick = false
    @State private var log: LogFile?
    @State private var serverTarget: ServerRoute?
    @State private var quick = false
    @Environment(\.openURL) private var openURL

    private var feed: SettingsRowsFeed { SettingsRowsFeed.shared }

    @State private var admin = false
    @State private var addable = SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: [])
    @State private var seerrInfo: SwiftlyCore.SeerrSetupInfo?

    /// The core builds the tree input from raw app facts (`settingsTreeInput`): the shell decides nothing about the admin
    /// entry, its number or the sync line.
    private var input: SwiftlyCore.SettingsTreeInput {
        Self.input(model, admin: admin, addable: addable, seerr: seerrInfo)
    }

    /// The same input for any native page that reads a tree page of the core (Wiedergabe, Server und Abgleich).
    static func input(_ model: AppModel, admin: Bool = false,
                      addable: SwiftlyCore.SettingsAddable = SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: []),
                      seerr seerrInfo: SwiftlyCore.SeerrSetupInfo? = nil) -> SwiftlyCore.SettingsTreeInput {
        let session = model.session
        let kind: SwiftlyCore.ServerKind = switch session?.kind { case .plex: .plex; case .emby: .emby; default: .jellyfin }
        _ = model.settingsSync.on // re-read the tree when the sync switch moves
        let look: SwiftlyCore.LookCardPart = LookStore.shared.isSupporter ? .supporter : .noLook
        let hub = model.seerr.connected ? model.seerr.hub.info() : nil
        let facts = SwiftlyCore.SettingsAppFactsNow(
            kind: kind, liveTv: model.liveTvOffered, look: look, accountName: session?.userName ?? "",
            isAdministrator: admin, hub: hub,
            downloadsRunning: UInt32(model.downloads.entries.filter { $0.state == .loads }.count),
            version: VersionNumber.outBundle, supporter: LookStore.shared.isSupporter, cloudAvailable: kind == .plex,
            addable: addable, seerr: seerrInfo,
            diskTotalBytes: Self.diskTotal, severalServers: model.accounts.count > 1)
        return AppCore.shared.raw.settingsTreeInputNow(facts: facts, locale: AppCore.language)
    }

    private static var diskTotal: Int64 {
        let values = try? URL(fileURLWithPath: NSHomeDirectory()).resourceValues(forKeys: [.volumeTotalCapacityKey])
        return Int64(values?.volumeTotalCapacity ?? 0)
    }

    /// What the core cannot know: the administrator answer, the lists the "add a row" page offers, Seerr's setup state.
    private func loadFacts() async {
        admin = await ServerAdminAccess.shared.resolve(model.session) || (ServerAdminAccess.shared.cached(model.session) ?? false)
        if page == .homeAddRow {
            let chosen = await model.startSelection()
            let libraryIds = Set(model.views.map(\.id))
            let genres = await model.genres()
            addable = SwiftlyCore.settingsAddable(
                chosen: chosen.map { SwiftlyCore.SettingsIdName(id: $0.id, name: $0.name) },
                libraryIds: Array(libraryIds), genres: genres, homeGenres: Array(model.startGenres))
        }
        if page == .seerr { seerrInfo = SeerrCore.setup().info() }
    }

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            if page == .downloadsList {
                DownloadsView(model: model, subpage: true)
            } else if let tree = feed.core.page(page, input: input) {
                ScrollView {
                    VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xl) {
                        ForEach(Array(tree.sections.enumerated()), id: \.offset) { _, section in
                            sectionView(section)
                        }
                    }
                    .padding(.horizontal, Theme.margin(wide: wide)).padding(.vertical, SwiftlyTokens.Spacing.lg)
                }
            } else {
                Text(String(localized: "Diese Seite gibt es hier nicht.")).foregroundStyle(Theme.fontQuiet)
            }
        }
        .task { feed.apply(feed.facts(model), model); await loadFacts() }
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        .alert(askTitle, isPresented: Binding(get: { ask != nil }, set: { if !$0 { ask = nil } }), presenting: ask) { _ in
            Button(String(localized: "Abbrechen"), role: .cancel) { answer(false) }
            Button(askButton, role: .destructive) { answer(true) }
        } message: { _ in
            if let note = askNote { Text(note) }
        }
        // "Wechseln" is the same list sheet on the iPad as on the phone: "Wer schaut?" full screen only at launch (FIX-8),
        // and the sheet is the calm one (FIX-11).
        .overlay(alignment: .topTrailing) {
            AccountSwitchSheet(model: model, opened: $accountPick)
        }
        // flush-ok: the system's own share sheet.
        // lint-components: allow the system's own share sheet
        .sheet(item: $log) { file in ShareSheet(file: file.url).presentationDetents([.medium, .large]) }
        .navigationDestination(item: $serverTarget) { AddServerFlow(model: model, route: $0) }
        .navigationDestination(isPresented: $quick) { QuickConnectView(model: model) }
    }

    private var askTitle: String {
        switch ask {
        case .resetHome: String(localized: "Startseite zurücksetzen?")
        case .signOut: String(localized: "Von \(model.session?.userName ?? "") abmelden?")
        case .disconnectSeerr: String(localized: "Seerr trennen?")
        case .removeAccount: String(localized: "Konto entfernen?")
        default: String(localized: "Sicher?")
        }
    }
    private var askNote: String? {
        switch ask {
        case .resetHome: String(localized: "Reihenfolge und eigene Reihen gehen auf den Anfang zurück.")
        case .signOut: String(localized: "Du kannst dich jederzeit wieder anmelden.")
        default: nil
        }
    }
    private var askButton: String {
        switch ask {
        case .signOut: String(localized: "Abmelden")
        case .disconnectSeerr: String(localized: "Verbindung trennen")
        default: String(localized: "Zurücksetzen")
        }
    }

    /// Every action key the core emits (`settings_tree.rs`): the core decides what exists, the shell only opens what is
    /// the system's (windows, sheets, links, pushes).
    private func perform(_ row: SwiftlyCore.SettingsTreeRow, in section: SwiftlyCore.SettingsTreeSection) {
        switch row.key {
        case "kontoWechseln": accountPick = true
        case "kontoHinzufuegen": serverTarget = ServerRoute(preset: model.session?.serverURL, kind: model.session?.kind)
        case "serverHinzufuegen": serverTarget = ServerRoute()
        case "quickConnect": quick = true
        case "unterstuetzen": GiftFlow.shared.openLooksOnHome()
        case "bewerten": openURL(Community.appStoreRating)
        case "discord": openURL(Community.discord)
        case "fehlerMelden": openURL(Version.errorReport)
        case "protokollTeilen": log = LogFile.write()
        case let k where k.hasPrefix("add:"):
            let parts = k.split(separator: ":", maxSplits: 2).map(String.init)
            guard parts.count == 3 else { return }
            switch parts[1] {
            case "genre": try? feed.core.home(.addGenre(name: parts[2]))
            default: try? feed.core.home(.addLibrary(id: parts[2], name: row.title, collection: parts[1] == "collection"))
            }
            addable.libraries.removeAll { $0.id == parts[2] }
            addable.collections.removeAll { $0.id == parts[2] }
            addable.genres.removeAll { $0 == parts[2] }
        case let k where k.hasPrefix("bibliothekenGruppe:"):
            let group = String(k.dropFirst("bibliothekenGruppe:".count))
            let allOn = section.rows.filter { $0.key != k }.allSatisfy { if case .switch(let on) = $0.control { on } else { true } }
            try? feed.core.setLibraryGroup(group, !allOn)
        default: try? feed.core.action(row.key)  // verbindungPruefen and the rest: the core runs it
        }
    }

    private func answer(_ yes: Bool) {
        if let kind = ask { try? feed.core.confirm(kind, yes: yes) }
        ask = nil
        // The core owns the question and raises what the answer does; the shell carries it out.
        for effect in feed.core.takeEffects() {
            switch effect {
            case .signOut: model.signOut()
            case .removeAccount: if let key = model.session?.accountKey { AccountsHost.shared.removeAndSignOff(key: key); model.signOut() }
            case .disconnectSeerr: model.seerr.disconnect()
            case .deleteDownloads: model.downloads.allRemove()
            case .checkServer: checkServer()
            default: break
            }
        }
        if page == .subtitleLook || page == .home { feed.adoptNow(model) }
    }

    /// The core asked for the check; the answer goes back to it, which words the result.
    private func checkServer() {
        Task {
            let info = try? await model.client?.checkReachability()
            try? feed.core.serverChecked(reachable: info != nil, name: info?.serverName, version: info?.version)
        }
    }

    private func sectionView(_ section: SwiftlyCore.SettingsTreeSection) -> some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            if !section.title.isEmpty { Text(section.title).font(.app(size: SwiftlyTokens.TypeScale.labelGroup.size, weight: .semibold)).foregroundStyle(Theme.fontQuiet) }
            VStack(spacing: 0) {
                ForEach(section.rows.filter { visible($0) }, id: \.key) { row in rowView(row, section) }
            }
            .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
            if let footer = section.footer { Text(footer).font(.app(size: SwiftlyTokens.TypeScale.captionSmall.size, weight: .regular)).foregroundStyle(Theme.fontQuiet) }
        }
    }

    private func visible(_ row: SwiftlyCore.SettingsTreeRow) -> Bool {
        UIDevice.current.userInterfaceIdiom.padLike ? row.showsOn.tablet : row.showsOn.phone
    }

    @ViewBuilder
    private func rowView(_ row: SwiftlyCore.SettingsTreeRow, _ section: SwiftlyCore.SettingsTreeSection) -> some View {
        switch row.control {
        case .switch(let on):
            HStack {
                label(row)
                SwiftlySwitch(Binding(get: { on }, set: { try? feed.core.setSwitch(row.key, $0) }))
                    .disabled(!row.enabled)
            }.modifier(TreeRowFrame())
        case .choice(let selected, let shown, let options):
            SwiftlyPopupMenu {
                ForEach(options, id: \.value) { option in
                    Button(option.label) { try? feed.core.setChoice(row.key, option.value) }
                }
            } label: { HStack { label(row); value(shown) } .modifier(TreeRowFrame()) }
            .disabled(!row.enabled).id(selected)
        case .info(let value):
            HStack { label(row); self.value(value) }.modifier(TreeRowFrame())
        case .link(.looks, _, _):
            Button { GiftFlow.shared.openLooksOnHome() } label: { HStack { label(row) }.modifier(TreeRowFrame()).contentShape(Rectangle()) }.buttonStyle(Theme.PressRow())
        case .link(let target, let value, let badge):
            NavigationLink(value: SettingsTreeRoute(page: target)) {
                HStack { label(row); if let value { self.value(value) }; if let badge { self.value("\(badge)") } }.modifier(TreeRowFrame()).contentShape(Rectangle())
            }.buttonStyle(Theme.PressRow())
        case .action(let confirm, let value):
            Button {
                if let confirm { ask = confirm } else { perform(row, in: section) }
            } label: { HStack { label(row); if let value { self.value(value) } }.modifier(TreeRowFrame()).contentShape(Rectangle()) }
                .buttonStyle(Theme.PressRow()).disabled(!row.enabled)
        case .meter(let used, let total, let text):
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                label(row)
                ProgressView(value: Double(used), total: Double(max(total, 1))).tint(Theme.accent)
                Text(text).font(.app(size: SwiftlyTokens.TypeScale.captionSmall.size, weight: .regular)).foregroundStyle(Theme.fontQuiet)
            }.modifier(TreeRowFrame())
        case .status(_, let text):
            HStack { label(row); value(text) }.modifier(TreeRowFrame())
        case .version(let text, _):
            HStack { label(row); value(text) }.modifier(TreeRowFrame())
        case .reorder(let items):
            ForEach(items, id: \.id) { item in
                HStack {
                    Text(item.title).foregroundStyle(Theme.font)
                    Spacer()
                    if item.removable {
                        Button { remove(item) } label: { Image(icon: "x", size: 14).frame(width: 44, height: 44).contentShape(Rectangle()) }
                            .accessibilityLabel(String(localized: "Entfernen") + ", " + item.title)
                    }
                    Button { try? feed.core.home(.shift(id: item.id, delta: -1)) } label: { Image(icon: "chevron.up", size: 14).frame(width: 44, height: 44).contentShape(Rectangle()) }
                        .accessibilityLabel(String(localized: "Nach oben") + ", " + item.title)
                    Button { try? feed.core.home(.shift(id: item.id, delta: 1)) } label: { Image(icon: "chevron.down", size: 14).frame(width: 44, height: 44).contentShape(Rectangle()) }
                        .accessibilityLabel(String(localized: "Nach unten") + ", " + item.title)
                }.modifier(TreeRowFrame())
            }
        case .accountCard(let card):
            VStack(alignment: .leading) {
                Text(card.name).foregroundStyle(Theme.font)
                Text(card.server).foregroundStyle(Theme.fontQuiet)
            }.modifier(TreeRowFrame()).frame(maxWidth: .infinity, alignment: .leading)
        case .lookCard:
            label(row).modifier(TreeRowFrame())
        }
    }

    private func remove(_ item: SwiftlyCore.SettingsReorderItem) {
        if item.id.hasPrefix("library:") { try? feed.core.home(.removeLibrary(id: String(item.id.dropFirst("library:".count)))) }
        else if item.id.hasPrefix("genre:") { try? feed.core.home(.removeGenre(name: String(item.id.dropFirst("genre:".count)))) }
    }

    private func label(_ row: SwiftlyCore.SettingsTreeRow) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            if let icon = row.icon { Image(icon: icon, size: 18).foregroundStyle(row.destructive ? Theme.accent : Theme.fontQuiet) }
            VStack(alignment: .leading, spacing: 0) {
                Text(row.title).foregroundStyle(row.destructive ? Theme.accent : Theme.font)
                if let under = row.under { Text(under).font(.app(size: SwiftlyTokens.TypeScale.captionSmall.size, weight: .regular)).foregroundStyle(Theme.fontQuiet) }
            }
            Spacer(minLength: 0)
        }
        .font(.app(size: SwiftlyTokens.TypeScale.labelRow.size, weight: .regular))
        .opacity(row.enabled ? 1 : 0.4)
    }

    private func value(_ text: String) -> some View {
        Text(text).font(.app(size: SwiftlyTokens.TypeScale.bodySmall.size, weight: .regular)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
    }
}

/// One frame for every settings tree row: the same height as the settings page's rows (`SwiftlyRow`, size.row-settings),
/// so a subpage no longer sits tighter than the page it was opened from.
private struct TreeRowFrame: ViewModifier {
    func body(content: Content) -> some View {
        content
            .padding(SwiftlyTokens.Spacing.md)
            .frame(maxWidth: .infinity, minHeight: SwiftlyTokens.Size.rowSettings, alignment: .leading)
    }
}
#endif
