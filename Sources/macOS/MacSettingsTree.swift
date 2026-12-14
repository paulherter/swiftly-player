import AppKit
import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// **A Mac page of the core's `SettingsTree`** (`SettingsVm.page`, the tree the iPhone and Apple TV draw too). The core decides
/// which rows exist (`showsOn.desktop`), their titles, kinds, dimming and the questions; this view draws one thing per kind with
/// the Mac's rows and forwards clicks as intents. The profile is the root (`.profile`); a link row pushes the next page onto
/// the section's stack (`PagesTarget.settingsPage`), so ‹ ›, Escape and ⌘[ work like on every other Mac subpage. Two columns
/// only from 700 pt of content; below that one column.
struct MacSettingsTree: View {
    let model: AppModel
    let page: SwiftlyCore.PageId
    let back: () -> Void

    @Environment(Navigator.self) private var navigator
    @Environment(\.section) private var section
    @Environment(\.openURL) private var openURL
    @State private var headerState = HeaderState()
    @State private var opened: String?
    @State private var ask: SwiftlyCore.ConfirmKind?
    @State private var accountPick = false
    @State private var admin = false
    @State private var addable = SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: [])
    @State private var seerrInfo: SwiftlyCore.SeerrSetupInfo?

    private var feed: SettingsRowsFeed { SettingsRowsFeed.shared }

    private var input: SwiftlyCore.SettingsTreeInput {
        let session = model.session
        let kind: SwiftlyCore.ServerKind = switch session?.kind { case .plex: .plex; case .emby: .emby; default: .jellyfin }
        _ = model.settingsSync.on
        let look: SwiftlyCore.LookCardPart = LookStore.shared.isSupporter ? .supporter : .noLook
        let hub = model.seerr.connected ? model.seerr.hub.info() : nil
        let facts = SwiftlyCore.SettingsAppFactsNow(
            kind: kind, liveTv: model.liveTvOffered, look: look, accountName: session?.userName ?? "",
            isAdministrator: admin, hub: hub, downloadsRunning: 0,
            version: VersionNumber.outBundle, supporter: LookStore.shared.isSupporter, cloudAvailable: kind == .plex,
            addable: addable, seerr: seerrInfo, diskTotalBytes: 0, severalServers: model.accounts.count > 1)
        return AppCore.shared.raw.settingsTreeInputNow(facts: facts, locale: AppCore.language)
    }

    private func visible(_ row: SwiftlyCore.SettingsTreeRow) -> Bool { row.showsOn.desktop }

    var body: some View {
        GeometryReader { geo in
            let tree = feed.core.page(page, input: input)
            let sections = (tree?.sections ?? []).filter { !$0.rows.filter(visible).isEmpty }
            let two = geo.size.width - Theme.edgeSpacing * 2 >= 700
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: tree?.title ?? "").font(.swiftly(SwiftlyTokens.TypeScale.titleLarge)).tracking(-0.5)
                        .foregroundStyle(Theme.font).padding(.bottom, SwiftlyTokens.Spacing.sm)
                        .accessibilityAddTraits(.isHeader)
                        .onAppear { if page == .profile { AccountSwitchTransition.shared.complete() } }
                    if two {
                        let cols = split(sections)
                        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.xl) {
                            column(cols.0).frame(minWidth: 0, maxWidth: 470, alignment: .topLeading)
                            column(cols.1).frame(minWidth: 0, maxWidth: 470, alignment: .topLeading)
                        }.frame(maxWidth: 964, alignment: .leading)
                    } else {
                        column(sections).frame(maxWidth: 470, alignment: .topLeading)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Theme.edgeSpacing)
                .padding(.top, Theme.contentTop).padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            }
            .scrollIndicators(.never)
        }
        .lookGlow()
        .overlay(alignment: .top) { StateBar(title: "", name: feed.core.page(page, input: input)?.title, state: headerState, back: back) }
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, new in headerState.offset = new }
        .pagesScroll()
        .task {
            feed.apply(feed.facts(model), model)
            admin = await ServerAdminAccess.shared.resolve(model.session) || (ServerAdminAccess.shared.cached(model.session) ?? false)
            await loadFacts()
        }
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        .alert(askTitle, isPresented: Binding(get: { ask != nil }, set: { if !$0 { ask = nil } })) {
            // Return must not confirm by accident: the default button is "Abbrechen".
            Button(String(localized: "Abbrechen"), role: .cancel) { answer(false) }.keyboardShortcut(.defaultAction)
            Button(askButton, role: .destructive) { answer(true) }
        } message: { if let note = askNote { Text(note) } }
        // The same "Konto wechseln" sheet as on iPhone and iPad (the family's selection sheet, a window sheet here):
        // calm rows, the check on the signed-in person, instead of the system's action dialog.
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $accountPick, title: "Konto wechseln", entries: model.accounts.map(MacAccountChoice.init),
                         label: { $0.account.userName },
                         isSelected: { $0.account.accountKey == model.session?.accountKey },
                         select: { choice in
                if choice.account.accountKey != model.session?.accountKey { model.switchAccount(toward: choice.account.accountKey) }
            })
        }
    }



    /// Sections are dealt out so both columns end about equally tall (a row counts one).
    private func split(_ sections: [SwiftlyCore.SettingsTreeSection]) -> ([SwiftlyCore.SettingsTreeSection], [SwiftlyCore.SettingsTreeSection]) {
        var l: [SwiftlyCore.SettingsTreeSection] = [], r: [SwiftlyCore.SettingsTreeSection] = []
        var lh = 0, rh = 0
        for s in sections {
            let h = s.rows.filter(visible).count + 2
            if lh <= rh { l.append(s); lh += h } else { r.append(s); rh += h }
        }
        return (l, r)
    }

    private func column(_ sections: [SwiftlyCore.SettingsTreeSection]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(sections.enumerated()), id: \.offset) { i, section in
                VStack(alignment: .leading, spacing: 0) {
                    if section.title.isEmpty && i > 0 { Color.clear.frame(height: 18) }
                    // The family's group: heading, one card, hairlines, footer (the same part as on iPhone and iPad).
                    group(section)
                }
            }
        }
    }

    @ViewBuilder
    private func group(_ section: SwiftlyCore.SettingsTreeSection) -> some View {
        let rows = section.rows.filter(visible)
        if section.title.isEmpty && section.footer == nil {
            SettingGroup { ForEach(rows, id: \.key) { rowView($0, section) } }
        } else {
            SettingGroup(verbatim: section.title, footer: section.footer, topGap: SwiftlyTokens.Spacing.xl) {
                ForEach(rows, id: \.key) { rowView($0, section) }
            }
        }
    }

    private func sym(_ row: SwiftlyCore.SettingsTreeRow) -> String { row.icon ?? "gearshape" }
    private func under(_ row: SwiftlyCore.SettingsTreeRow) -> Text? { row.under.map { Text(verbatim: $0) } }

    @ViewBuilder
    private func rowView(_ row: SwiftlyCore.SettingsTreeRow, _ section: SwiftlyCore.SettingsTreeSection) -> some View {
        Group {
            switch row.control {
            case .switch(let on):
                SwiftlyRow(.toggle, symbol: sym(row), title: Text(verbatim: row.title), under: under(row),
                          isOn: Binding(get: { on }, set: { try? feed.core.setSwitch(row.key, $0) }))
            case .choice(let selected, let shown, let options):
                SwiftlyRow(.navigation, symbol: sym(row), title: Text(verbatim: row.title), under: under(row), value: shown,
                          action: { withAnimation(Theme.reveal) { opened = opened == row.key ? nil : row.key } })
                if opened == row.key {
                    ForEach(options, id: \.value) { option in
                        GroupLine()
                        SwiftlyRow(.listEntry, title: Text(verbatim: option.label), selected: option.value == selected,
                                  action: { try? feed.core.setChoice(row.key, option.value); withAnimation(Theme.reveal) { opened = nil } })
                    }
                }
            case .info(let value), .status(_, let value), .version(let value, _):
                SwiftlyRow(.value, symbol: sym(row), title: Text(verbatim: row.title), under: under(row), value: value)
            case .link(.looks, _, _):
                SwiftlyRow(.navigation, symbol: sym(row), title: Text(verbatim: row.title), under: under(row),
                          action: { GiftFlow.shared.openLooksOnHome() })
            case .link(let target, let value, let badge):
                SwiftlyRow(.navigation, symbol: sym(row), title: Text(verbatim: row.title), under: under(row),
                          value: value ?? badge.map { "\($0)" }, action: { open(row.key, target) })
            case .action(let confirm, let value):
                SwiftlyRow(row.destructive ? .destructive : .action, symbol: sym(row), title: Text(verbatim: row.title), under: under(row), value: value,
                          action: { if let confirm { ask = confirm } else { perform(row, in: section) } })
            case .meter(_, _, let text):
                SwiftlyRow(.value, symbol: sym(row), title: Text(verbatim: row.title), under: under(row), value: text)
            case .reorder(let items):
                ForEach(Array(items.enumerated()), id: \.element.id) { n, item in
                    if n > 0 { GroupLine() }
                    MacReorderRow(item: item, first: n == 0, last: n == items.count - 1,
                                  remove: { remove(item) }, shift: { try? feed.core.home(.shift(id: item.id, delta: $0)) })
                }
            case .accountCard(let card):
                SwiftlyRow(.value, symbol: "person.crop.circle", title: Text(verbatim: card.name), under: Text(verbatim: card.server))
            case .lookCard:
                SwiftlyRow(.navigation, symbol: sym(row), title: Text(verbatim: row.title), action: { GiftFlow.shared.openLooksOnHome() })
            }
        }
        .opacity(row.enabled ? 1 : 0.4)
        .allowsHitTesting(row.enabled)
        .accessibilityIdentifier("settings-row-\(row.key)")
    }

    private func open(_ key: String, _ target: SwiftlyCore.PageId) {
        if key == "lizenzen" { navigator.openIt(.licenses, in: section) } else { navigator.openIt(.settingsPage(target), in: section) }
    }

    private func remove(_ item: SwiftlyCore.SettingsReorderItem) {
        if item.id.hasPrefix("library:") { try? feed.core.home(.removeLibrary(id: String(item.id.dropFirst("library:".count)))) }
        else if item.id.hasPrefix("genre:") { try? feed.core.home(.removeGenre(name: String(item.id.dropFirst("genre:".count)))) }
    }

    private func perform(_ row: SwiftlyCore.SettingsTreeRow, in section: SwiftlyCore.SettingsTreeSection) {
        switch row.key {
        case "kontoWechseln": accountPick = true
        case "kontoHinzufuegen": navigator.openIt(.serverAdd(ServerRoute(preset: model.session?.serverURL, kind: model.session?.kind)), in: self.section)
        case "serverHinzufuegen": navigator.openIt(.serverAdd(ServerRoute()), in: self.section)
        case "quickConnect": navigator.openIt(.quickConnect, in: self.section)
        case "unterstuetzen": GiftFlow.shared.openLooksOnHome()
        case "bewerten": openURL(Community.appStoreRating)
        case "discord": openURL(Community.discord)
        case "fehlerMelden": openURL(Version.errorReport)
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
        if page == .subtitleLook || page == .home || page == .profile { feed.adoptNow(model) }
    }

    private func loadFacts() async {
        if page == .homeAddRow {
            let chosen = await model.startSelection()
            let genres = await model.genres()
            addable = SwiftlyCore.settingsAddable(
                chosen: chosen.map { SwiftlyCore.SettingsIdName(id: $0.id, name: $0.name) },
                libraryIds: Array(Set(model.views.map(\.id))), genres: genres, homeGenres: Array(model.startGenres))
        }
        if page == .seerr { seerrInfo = SeerrCore.setup().info() }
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

/// A home row: title, a minus while the pointer is over it, up and down (Option + arrow sorts too).
// lint-components: allow own hover/press visual, no package part mode yet (see report)
private struct MacReorderRow: View {
    let item: SwiftlyCore.SettingsReorderItem
    let first: Bool
    let last: Bool
    let remove: () -> Void
    let shift: (Int32) -> Void
    @State private var hovers = false

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            Text(verbatim: item.title).font(Theme.listTitle).foregroundStyle(Theme.font)
            Spacer(minLength: 12)
            if item.removable && hovers {
                Button(action: remove) { Image(icon: "minus.circle", size: 16).foregroundStyle(Theme.accent) }
                    .buttonStyle(.plain).accessibilityLabel(Text("Entfernen"))
            }
            Button { shift(-1) } label: { Image(icon: "chevron.up", size: 14) }.buttonStyle(.plain).disabled(first)
            Button { shift(1) } label: { Image(icon: "chevron.down", size: 14) }.buttonStyle(.plain).disabled(last)
        }
        .foregroundStyle(Theme.fontQuiet)
        .padding(.horizontal, Theme.rowPadH).padding(.vertical, Theme.rowPadV)
        .background(hovers ? Theme.hoverArea : .clear, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
        .onHover { hovers = $0 }
        .focusable().focusEffectDisabled()
        .onKeyPress(.upArrow, phases: .down) { p in
            guard p.modifiers.contains(.option) else { return .ignored }
            shift(-1); return .handled
        }
        .onKeyPress(.downArrow, phases: .down) { p in
            guard p.modifiers.contains(.option) else { return .ignored }
            shift(1); return .handled
        }
    }
}

#if DEBUG
extension SwiftlyCore.PageId {
    /// The name `-SwiftlyProofPage` uses.
    var proofName: String { "\(self)" }
}
#endif

/// One person of the "Konto wechseln" sheet.
private struct MacAccountChoice: Identifiable {
    let account: Session
    var id: String { account.accountKey }
}
