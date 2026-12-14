import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// **Apple TV settings, drawn from the core's `SettingsTree`** (the same `SettingsVm.page` the iPhone's
/// `SettingsTreeView` reads). Left: the areas (the links of the core's profile page); right: the page of the
/// focused area. Focus on the left only previews; OK enters (focus lands on the first row of the right side),
/// Menu steps back one level. One row per entry, no sub-lines; a choice opens under its row.
/// The core decides which rows exist (`showsOn.tv`), their titles, dimming and the questions; this view only draws
/// the kinds and forwards presses as intents.
struct TVSettingsTree: View {
    let model: AppModel
    private var feed: SettingsRowsFeed { SettingsRowsFeed.shared }

    /// The area chosen on the left and the pages pushed on the right below it.
    @State private var area: SwiftlyCore.PageId = .playback
    /// Set while a group of profile rows without a page of their own (Konto, Swiftly) is the chosen area.
    @State private var group: Int?
    @State private var stack: [SwiftlyCore.PageId] = []
    @State private var opened: String?
    @State private var ask: SwiftlyCore.ConfirmKind?
    @State private var accountPick = false
    @State private var serverRoute: ServerRoute?
    @State private var quick = false
    /// Bumped after a reorder press so the page is read from the core again (the core's order changes, no view state does).
    @State private var redraw = 0
    @State private var licenses = false
    @State private var community: CommunityTarget?
    @State private var logLink = false
    @State private var admin = false
    @State private var addable = SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: [])
    @State private var seerrInfo: SwiftlyCore.SeerrSetupInfo?
    @FocusState private var focus: String?
    @Environment(\.dismiss) private var dismiss

    private var current: SwiftlyCore.PageId { stack.last ?? area }
    private var profileSections: [SwiftlyCore.SettingsTreeSection] { page(.profile)?.sections ?? [] }

    private var input: SwiftlyCore.SettingsTreeInput {
        let session = model.session
        let kind: SwiftlyCore.ServerKind = switch session?.kind { case .plex: .plex; case .emby: .emby; default: .jellyfin }
        _ = model.settingsSync.on
        _ = redraw
        let look: SwiftlyCore.LookCardPart = LookStore.shared.isSupporter ? .supporter : .noLook
        let hub = model.seerr.connected ? model.seerr.hub.info() : nil
        let facts = SwiftlyCore.SettingsAppFactsNow(
            kind: kind, liveTv: model.liveTvOffered, look: look, accountName: session?.userName ?? "",
            isAdministrator: admin, hub: hub,
            downloadsRunning: 0,
            version: VersionNumber.outBundle, supporter: LookStore.shared.isSupporter, cloudAvailable: kind == .plex,
            addable: addable, seerr: seerrInfo,
            diskTotalBytes: 0, severalServers: model.accounts.count > 1)
        return AppCore.shared.raw.settingsTreeInputNow(facts: facts, locale: AppCore.language)
    }

    private func page(_ id: SwiftlyCore.PageId) -> SwiftlyCore.SettingsPage? { feed.core.page(id, input: input) }

    private func visible(_ row: SwiftlyCore.SettingsTreeRow) -> Bool { row.showsOn.tv }

    /// The left column: the links of the core's profile page, in its order; the rows that open no page of their own are one
    /// entry per profile section (Konto, Swiftly) that shows them on the right.
    private enum Entry: Hashable { case page(SwiftlyCore.PageId, String, String?), group(Int, String) }
    private var entries: [Entry] {
        var pages: [Entry] = [], groups: [Entry] = []
        for (i, section) in profileSections.enumerated() {
            let rows = section.rows.filter(visible)
            for row in rows {
                if case .link(let target, _, _) = row.control, target != .looks, row.key != "lizenzen" { pages.append(.page(target, row.title, row.icon)) }
            }
            if rows.contains(where: { row in
                switch row.control {
                case .link: return row.key == "lizenzen"
                case .accountCard, .lookCard, .version: return false
                default: return true
                }
            }) { groups.append(.group(i, section.title.isEmpty ? String(localized: "Konto") : section.title)) }
        }
        return pages + groups
    }

    private var versionText: String? {
        for section in profileSections { for row in section.rows { if case .version(let text, _) = row.control { return text } } }
        return nil
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.lg) {
                left.frame(width: 560).focusSection()
                right.frame(maxWidth: .infinity, alignment: .topLeading).focusSection()
            }
            .padding(.horizontal, Theme.edgePage).padding(.top, Theme.edgeTop)
        }
        .ignoresSafeArea()
        .environment(\.settingsLook, true)
        .task {
            feed.apply(feed.facts(model), model)
            admin = await ServerAdminAccess.shared.resolve(model.session) || (ServerAdminAccess.shared.cached(model.session) ?? false)
            if case .page(let first, _, _)? = entries.first { area = first }
        }
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        .onChange(of: current) { _, id in Task { await loadFacts(for: id) } }
        .onExitCommand { if !stack.isEmpty { stack.removeLast(); opened = nil } else if focus?.hasPrefix("r:") == true { focus = group.map { "l:g\($0)" } ?? "l:\(area)" } else { dismiss() } }
        .alert(askTitle, isPresented: Binding(get: { ask != nil }, set: { if !$0 { ask = nil } })) {
            Button(String(localized: "Abbrechen"), role: .cancel) { answer(false) }
            Button(askButton, role: .destructive) { answer(true) }
        } message: { if let note = askNote { Text(note) } }
        .swiftlyActionList(Text(verbatim: String(localized: "Konto wechseln")), isPresented: $accountPick) {
            ForEach(model.accounts, id: \.accountKey) { account in
                Button(account.userName) { model.switchAccount(toward: account.accountKey) }
            }
        }
        .fullScreenCover(item: $serverRoute) { route in TVAddServerFlow(model: model, route: route) { serverRoute = nil } }  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
        .fullScreenCover(isPresented: $quick) { QuickConnectView(model: model) { quick = false } }  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
        .fullScreenCover(isPresented: $licenses) { TVLicensesView { licenses = false } }  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
        .fullScreenCover(item: $community) { target in CodeHost(target: target) { community = nil } }  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
        .fullScreenCover(isPresented: $logLink) { TVLogLinkHost { logLink = false } }  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
    }

    // MARK: Left

    private var left: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                Text(model.session?.userName ?? "").font(Theme.titleLarge).foregroundStyle(Theme.font).lineLimit(1)
                    .padding(.bottom, SwiftlyTokens.TV.Spacing.sm)
                ForEach(entries, id: \.self) { entry in
                    switch entry {
                    case .page(let target, let title, let icon):
                        areaButton(title, icon, key: "l:\(target)", selected: group == nil && area == target && stack.isEmpty) {
                            area = target; group = nil; stack = []; opened = nil
                        }
                    case .group(let i, let title):
                        areaButton(title, nil, key: "l:g\(i)", selected: group == i && stack.isEmpty) {
                            group = i; stack = []; opened = nil
                        }
                    }
                }
                if let v = versionText { Text(v).font(Theme.small).foregroundStyle(Theme.fontQuiet).padding(.leading, SwiftlyTokens.TV.Spacing.md).padding(.top, SwiftlyTokens.TV.Spacing.sm) }
            }
            .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
        }
        .scrollClipDisabled()
    }

    private func areaButton(_ title: String, _ icon: String?, key: String, selected: Bool, _ choose: @escaping () -> Void) -> some View {
        Button { choose(); focus = firstRowKey() } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                if let icon { Image(icon: icon).font(.app(size: 30, weight: .medium)) }  // lint-components: allow tv type role pending (Design)
                Text(title).lineLimit(1)
                Spacer(minLength: 0)
            }
        }
        .buttonStyle(SwiftlyRowTVStyle(.area(selected: selected)))
        .focused($focus, equals: key)
        .onChange(of: focus) { _, new in if new == key { choose() } }
    }

    private func firstRowKey() -> String? {
        let sections = (group != nil && stack.isEmpty) ? group.map { [profileSections[$0]] } ?? [] : (page(current)?.sections ?? [])
        guard let first = sections.flatMap(\.rows).first(where: { visible($0) && $0.enabled }) else { return nil }
        if case .reorder(let items) = first.control { return items.first.map { "r:\(first.key):\($0.id)" } }
        return "r:\(first.key)"
    }

    // MARK: Right

    @ViewBuilder private var right: some View {
        if let tree = page(current) {
            let shown: [SwiftlyCore.SettingsTreeSection] = (group != nil && stack.isEmpty) ? [profileSections[group!]] : tree.sections
            ScrollView {
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.lg) {
                    Text((group != nil && stack.isEmpty) ? (profileSections[group!].title.isEmpty ? String(localized: "Konto") : profileSections[group!].title) : tree.title)
                        .font(Theme.subpageTitle).foregroundStyle(Theme.font)
                    ForEach(Array(shown.enumerated()), id: \.offset) { _, section in sectionView(section) }
                }
                .padding(.horizontal, SettingsLook.groupInset).padding(.bottom, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.lg)
            }
            .scrollClipDisabled()
        } else {
            Text(verbatim: "").foregroundStyle(Theme.fontQuiet)
        }
    }

    private var heading: String {
        (group != nil && stack.isEmpty) ? (profileSections[group!].title.isEmpty ? String(localized: "Konto") : profileSections[group!].title) : (page(current)?.title ?? "")
    }

    private func sectionView(_ section: SwiftlyCore.SettingsTreeSection) -> some View {
        let rows = section.rows.filter(visible)
        return VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
            if !section.title.isEmpty, section.title != heading { Text(section.title).font(Theme.rail).foregroundStyle(Theme.font).padding(.bottom, SwiftlyTokens.TV.Spacing.xs) }
            ForEach(rows, id: \.key) { row in
                rowView(row, section)
                SeparatorLine()
            }
            if let footer = section.footer { Text(footer).font(Theme.small).foregroundStyle(Theme.fontQuiet) }
        }
    }

    @ViewBuilder
    private func rowView(_ row: SwiftlyCore.SettingsTreeRow, _ section: SwiftlyCore.SettingsTreeSection) -> some View {
        switch row.control {
        case .switch(let on):
            SwiftlyRow(.toggle, symbol: row.icon, title: Text(row.title), isOn: Binding(get: { on }, set: { _ in ({ try? feed.core.setSwitch(row.key, !on); redraw += 1 })() }))
                .disabled(!row.enabled).focused($focus, equals: "r:\(row.key)")
        case .choice(let selected, let shown, let options):
            SwiftlyRow(.choice, symbol: row.icon, name: row.title, value: shown, expanded: opened == row.key) {
                opened = opened == row.key ? nil : row.key
            }
            .disabled(!row.enabled).focused($focus, equals: "r:\(row.key)")
            if opened == row.key {
                ForEach(options, id: \.value) { option in
                    Button {
                        try? feed.core.setChoice(row.key, option.value); redraw += 1; opened = nil
                        focus = "r:\(row.key)"
                    } label: {
                        HStack { Text(option.label).lineLimit(1); Spacer(minLength: 40); if option.value == selected { Image(icon: "checkmark") } }
                    }
                    .buttonStyle(SwiftlyRowTVStyle(.settings(inset: SettingsLook.groupInset))).padding(.leading, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                    .focused($focus, equals: "o:\(row.key):\(option.value)")
                }
            }
        case .info(let value), .status(_, let value):
            SwiftlyRow(.choice, symbol: row.icon, name: row.title, value: value) {}.disabled(true)
        case .version(let text, _):
            SwiftlyRow(.choice, symbol: row.icon, name: row.title, value: text) {}.disabled(true)
        case .link(.looks, _, _):
            EmptyView()
        case .link where row.key == "lizenzen":
            SwiftlyRow(.action, symbol: row.icon, name: row.title, value: nil) { licenses = true }.focused($focus, equals: "r:\(row.key)")
        case .link(let target, let value, let badge):
            SwiftlyRow(.choice, symbol: row.icon, name: row.title, value: value ?? badge.map { "\($0)" }) { stack.append(target); opened = nil }
                .disabled(!row.enabled).focused($focus, equals: "r:\(row.key)")
        case .action(let confirm, let value):
            SwiftlyRow(.choice, symbol: row.icon, name: row.title, value: value) {
                if let confirm { ask = confirm } else { press(row, in: section) }
            }
            .disabled(!row.enabled).focused($focus, equals: "r:\(row.key)")
        case .reorder(let items):
            ForEach(items, id: \.id) { item in
                HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                    Text(item.title).font(.app(size: 30, weight: .medium)).foregroundStyle(Theme.font)  // lint-components: allow tv type role pending (Design)
                    Spacer()
                    if item.removable {
                        Button { remove(item) } label: { Image(icon: "xmark") }.buttonStyle(.tv(onlySymbol: true, height: TVSpec.iconButtonHeight))
                    }
                    Button { try? feed.core.home(.shift(id: item.id, delta: -1)); redraw += 1 } label: { Image(icon: "chevron.up") }
                        .buttonStyle(.tv(onlySymbol: true, height: TVSpec.iconButtonHeight))
                        .focused($focus, equals: "r:\(row.key):\(item.id)")
                    Button { try? feed.core.home(.shift(id: item.id, delta: 1)); redraw += 1 } label: { Image(icon: "chevron.down") }
                        .buttonStyle(.tv(onlySymbol: true, height: TVSpec.iconButtonHeight))
                }
                .frame(minHeight: Theme.rowsHeight)
            }
        case .meter, .accountCard, .lookCard:
            EmptyView()
        }
    }

    private func remove(_ item: SwiftlyCore.SettingsReorderItem) {
        defer { redraw += 1 }
        if item.id.hasPrefix("library:") { try? feed.core.home(.removeLibrary(id: String(item.id.dropFirst("library:".count)))) }
        else if item.id.hasPrefix("genre:") { try? feed.core.home(.removeGenre(name: String(item.id.dropFirst("genre:".count)))) }
    }

    // MARK: Actions (the core emits the keys; the shell opens only what is the system's)

    private func press(_ row: SwiftlyCore.SettingsTreeRow, in section: SwiftlyCore.SettingsTreeSection?) {
        defer { redraw += 1 }
        if case .action(let confirm, _) = row.control, let confirm { ask = confirm; return }
        switch row.key {
        case "kontoWechseln": accountPick = true
        case "kontoHinzufuegen": serverRoute = ServerRoute(preset: model.session?.serverURL, kind: model.session?.kind)
        case "serverHinzufuegen": serverRoute = ServerRoute()
        case "quickConnect": quick = true
        case "bewerten": community = .rate
        case "discord": community = .discord
        case "fehlerMelden": community = .error
        case "protokollTeilen": logLink = true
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
            let all = section?.rows.filter { $0.key != k }.allSatisfy { if case .switch(let on) = $0.control { on } else { true } } ?? false
            try? feed.core.setLibraryGroup(group, !all)
        default: try? feed.core.action(row.key)
        }
    }

    private func answer(_ yes: Bool) {
        if let kind = ask { try? feed.core.confirm(kind, yes: yes) }
        ask = nil
        for effect in feed.core.takeEffects() {
            switch effect {
            case .signOut: model.signOut()
            case .removeAccount: if let key = model.session?.accountKey { AccountsHost.shared.removeAndSignOff(key: key); model.signOut() }
            case .disconnectSeerr: model.seerr.disconnect()
            default: break
            }
        }
        if current == .subtitleLook || current == .home { feed.adoptNow(model) }
    }

    private func loadFacts(for id: SwiftlyCore.PageId) async {
        if id == .homeAddRow {
            let chosen = await model.startSelection()
            let genres = await model.genres()
            addable = SwiftlyCore.settingsAddable(
                chosen: chosen.map { SwiftlyCore.SettingsIdName(id: $0.id, name: $0.name) },
                libraryIds: Array(Set(model.views.map(\.id))), genres: genres, homeGenres: Array(model.startGenres))
        }
        if id == .seerr { seerrInfo = SeerrCore.setup().info() }
    }

    private var askTitle: String {
        switch ask {
        case .resetHome: String(localized: "Startseite zurücksetzen?")
        case .resetSubtitleLook: String(localized: "Untertitel-Aussehen zurücksetzen?")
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
}
