import AppKit
import JellyfinKit
import SwiftUI
import SwiftlyDesign


/// **The profile as on the iPad** (element-18): the list on the left, the chosen page beside it, "Konto" first. The list
/// is the shared one (`ProfileGroups`: Funktionen, Einstellungen, Verwaltung, Hilfe); its rows open their page through
/// `profileDrive`. "Konto" and "Hilfe" stand in the right column as on the iPad; the settings pages, which are full
/// pages on the Mac, are pushed by the navigator (the Mac's only difference: a window, not a sheet).
struct ProfileView: View {
    let model: AppModel
    let back: () -> Void
    @State private var headerState = HeaderState()
    /// What the right column shows.
    @State private var column: Column = .account
    @Environment(Navigator.self) private var navigator
    @Environment(\.section) private var section
    @Environment(\.openURL) private var open

    private enum Column: Hashable { case account, help }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                // "Profil" over the list and "Konto"/"Hilfe" over the column stand on one line, as on the iPad.
                HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.xl) {
                    leftColumn.frame(minWidth: 0, maxWidth: 340, alignment: .topLeading)
                    rightColumn.frame(minWidth: 0, maxWidth: 560, alignment: .topLeading)
                }
                .frame(maxWidth: 940, alignment: .leading)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.contentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        // The look's glow, the same on every main page; goes up with the content.
        .lookGlow(image: StartGlow.image)
        .scrollIndicators(.never)
        // ‹ › and, once scrolled, the page name.
        .overlay(alignment: .top) {
            StateBar(title: "Profil", state: headerState, back: back)
        }
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, new in
            headerState.offset = new
        }
        // macOS 26 puts a milky bar over every scroll view by itself; switched off here.
        .pagesScroll()
    }

    // MARK: Left column: the iPad's list

    private var leftColumn: some View {
        VStack(alignment: .leading, spacing: 0) {
            MacPageTitle(text: "Profil", bottom: 18)
                // If the page opens in the middle of an account switch, the switch
                // finishes immediately (see `AccountSwitchTransition.complete`).
                .onAppear { AccountSwitchTransition.shared.complete() }
            // u7-1b (UNBUILT): accounts the core could not read: told once, listed greyed, a tap signs in again.
            UnreadableAccountsSection { navigator.openIt(.serverAdd(UnreadableAccounts.route(for: $0)), in: section) }
                .padding(.bottom, SwiftlyTokens.Spacing.md)
            // The account card opens "Konto" beside the list, as on the iPad: picture, name, server, kind and version.
            SettingGroup {
                Button { column = .account } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        ProfileCharacter(name: model.session?.userName ?? "",
                                         image: model.session.flatMap { model.userImageURL(for: $0) }, size: 44)
                        VStack(alignment: .leading, spacing: 0) {
                            Text(verbatim: model.session?.userName ?? String(localized: "Angemeldet"))
                                .font(.swiftly(SwiftlyTokens.TypeScale.labelAccount))
                                .foregroundStyle(Theme.font)
                            Text(verbatim: model.serverName ?? model.session?.serverURL.host() ?? "")
                                .font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                            Text(verbatim: "\(model.session?.serverKindShownName ?? ServerKind.jellyfin.shownName) \(model.serverVersion ?? "")")
                                .font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                                .opacity(model.serverVersion == nil ? 0 : 1)
                        }
                        .lineLimit(1)
                        Spacer(minLength: 0)
                        Image(icon: "chevron.right", size: 13).foregroundStyle(Theme.font)
                    }
                    .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                    .padding(.vertical, SwiftlyTokens.Spacing.md)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
                .background(column == .account ? SwiftlyTokens.Colors.surfaceSelected.color : .clear)
            }

            // The iPad's look card: "Dein Look" for a supporter, otherwise "Swiftly unterstützen" with three looks.
            SettingGroup {
                let supporter = SupportModel.shared.isSupporter
                Button { if supporter { GiftFlow.shared.openLooksOnHome() } else { SupportFlow.shared.openLooks() } } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        if supporter {
                            SwiftlyLookCard(look: LookStore.shared.palette.look, size: 44)
                        } else {
                            SwiftlyLookStack(icons: ["LookFan-Sunset", "LookIcon-Original", "LookIcon-NeonNight"].map { Image($0) })
                        }
                        VStack(alignment: .leading, spacing: 0) {
                            Text(supporter ? "Dein Look" : "Swiftly unterstützen")
                                .font(supporter ? Theme.small : .swiftly(SwiftlyTokens.TypeScale.labelAccount))
                                .lineLimit(1).minimumScaleFactor(0.85)
                                .foregroundStyle(supporter ? Theme.fontQuiet : Theme.font)
                            Text(verbatim: supporter ? LookStore.shared.palette.look.name : String(localized: "Looks als Dankeschön"))
                                .font(supporter ? .swiftly(SwiftlyTokens.TypeScale.labelAccount) : Theme.small)
                                .foregroundStyle(supporter ? Theme.font : Theme.fontQuiet)
                        }
                        Spacer(minLength: 0)
                        Image(icon: "chevron.right", size: 13).foregroundStyle(Theme.font)
                    }
                    .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                    .padding(.vertical, SwiftlyTokens.Spacing.md)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
            }
            .padding(.top, SwiftlyTokens.Spacing.lg)

            ProfileGroups(model: model) { MacManagementEntry(model: model) }
                .environment(\.profileDrive) { drive($0) }
                .environment(\.profileShown, column == .help ? AnyHashable(HilfeRoute()) : nil)

            // Not typed in: this is the line a tester copies into a bug report.
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Text(verbatim: Version.row)
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                MacSupporterMark()
            }
            .padding(.top, SwiftlyTokens.Spacing.xl)
        }
    }

    /// Where a row of the shared list leads on the Mac.
    private func drive(_ route: any Hashable) {
        switch route {
        case is HilfeRoute: column = .help
        case is PresentationRoute: navigator.openIt(.presentation, in: section)
        case is PlaybackRoute: navigator.openIt(.playback, in: section)
        case is TilesRoute: navigator.openIt(.settingsPage(.tiles), in: section)
        case is DownloadSettingsRoute: navigator.openIt(.settingsPage(.downloads), in: section)
        case is ServerSyncRoute: navigator.openIt(.settingsPage(.serverSync), in: section)
        default: break
        }
    }

    private let feed = SettingsRowsFeed.shared

    // MARK: Right column: "Konto" or "Hilfe"

    @ViewBuilder private var rightColumn: some View {
        switch column {
        case .account: accountColumn
        case .help: helpColumn
        }
    }

    private var accountColumn: some View {
        VStack(alignment: .leading, spacing: 0) {
            MacColumnTitle(text: "Konto")
            // The iPad's "Konto" page (`KontoView`): the shared account list with its check, then the add rows.
            SettingGroup(title: "Konten") {
                AccountSwitchList(model: model)
            }
            SettingGroup(title: "Hinzufügen") {
                Button { addAccount() } label: {
                    SwiftlyRow(.navigation, symbol: "plus", title: Text("Konto hinzufügen"))
                }
                .buttonStyle(Theme.PressRow())
                // Leads to the sign-in flow: address, then sign in, optionally with Quick Connect.
                Button { navigator.openIt(.serverAdd(ServerRoute()), in: section) } label: {
                    SwiftlyRow(.navigation, symbol: "server.rack", title: Text("Server hinzufügen"))
                }
                .buttonStyle(Theme.PressRow())
                // Quick Connect is Jellyfin's; the other kinds have no counterpart.
                if model.can(.quickConnect) {
                    Button { navigator.openIt(.quickConnect, in: section) } label: {
                        SwiftlyRow(.navigation, symbol: "rectangle.and.text.magnifyingglass", title: Text("Quick Connect"))
                    }
                    .buttonStyle(Theme.PressRow())
                }
            }
            // Affects only the active account: with others present the app switches to the
            // next one; only the last leads back to sign-in (done in the state holder).
            SettingGroup {
                SwiftlyRow(.navigation, symbol: "rectangle.portrait.and.arrow.right",
                           title: Text("Abmelden")) { model.signOut() }
            }
            .padding(.top, SwiftlyTokens.Spacing.lg)
        }
    }

    /// The iPad's "Hilfe" page (`HilfeView`): Problem, then Swiftly.
    private var helpColumn: some View {
        VStack(alignment: .leading, spacing: 0) {
            MacColumnTitle(text: "Hilfe")
            SettingGroup(title: "Problem") {
                SwiftlyRow(.navigation, symbol: "ladybug", title: Text("Fehler melden"),
                           external: true, action: { open(Version.errorReport) })
                // Next to "Fehler melden": whoever reports a bug attaches this.
                SwiftlyRow(.action, symbol: "doc.text", title: Text("Protokoll teilen"), action: { logShare() })
                SwiftlyRow(.navigation, symbol: "bubble.left.and.bubble.right", title: Text("Discord beitreten"),
                           external: true, action: { open(Community.discord) })
            }
            SettingGroup(title: "Swiftly") {
                SwiftlyRow(.navigation, symbol: "star", title: Text("Swiftly bewerten"), external: true,
                           action: { open(Community.appStoreRating) })
                SwiftlyRow(.navigation, symbol: "text.book.closed", title: Text("Open-Source-Lizenzen"),
                           action: { navigator.openIt(.licenses, in: section) })
            }
            .padding(.top, SwiftlyTokens.Spacing.lg)
        }
    }

    /// Another account on the connected server, by its kind: Jellyfin and Emby sign in on the page with the user list,
    /// Plex through plex.tv.
    private func addAccount() {
        if model.session?.kind == .plex {
            navigator.openIt(.serverAdd(ServerRoute(preset: model.session?.serverURL, kind: .plex)), in: section)
        } else {
            navigator.openIt(.accountAdd, in: section)
        }
    }

    /// What the top of the page shows about looks.
    private var lookEntry: LookProfileEntry {
        LookProfileEntry.at(supporterFeatures: true,
                                   isSupporter: SupportModel.shared.isSupporter,
                                   ownsLook: LookStore.shared.ownsLook)
    }

    /// **The Mac share menu, at the click position.** There is no sheet from below on the
    /// Mac; the menu attaches to the pointer, so to the row.
    private func logShare() {
        guard let file = LogFile.write(),
              let window = NSApp.keyWindow, let area = window.contentView else { return }
        let point = area.convert(window.mouseLocationOutsideOfEventStream, from: nil)
        NSSharingServicePicker(items: [file.url])
            .show(relativeTo: NSRect(origin: point, size: .zero), of: area, preferredEdge: .minY)
    }
}

/// **`imageBlock`, `Kontenstreifen` and `AccountCircle` used to be here**: a
/// centered image block with a strip of scrolling circles. They called each
/// other, but nobody called them: since the switch to cards the body shows
/// `Kontokarte`. A hundred and ten lines nobody saw but that were read with
/// every change.

/// The title of the profile's right column ("Konto", "Hilfe"), as the iPad's column page names itself.
private struct MacColumnTitle: View {
    let text: LocalizedStringKey
    var body: some View { MacPageTitle(text: text, bottom: 18) }
}

// MARK: - Quick Connect

/// Authorize a code that is shown on another device.
struct QuickConnectView: View {
    let model: AppModel
    let back: () -> Void

    @State private var code = ""
    @State private var running = false
    @State private var message: String?
    @State private var succeeded = false
    @FocusState private var inField: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SubpageHeader(title: "Quick Connect", back: back)

            Text("Auf dem anderen Gerät steht ein sechsstelliger Code. Gib ihn hier ein, dann meldet es sich mit deinem Konto an.")
                .font(Theme.body)
                .lineSpacing(3)
                .foregroundStyle(Theme.fontQuiet)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, SwiftlyTokens.Spacing.md)

            // lint-components: allow code entry field, not a search field
            TextField("", text: $code,
                      prompt: Text(verbatim: "000000").foregroundColor(Theme.fontVeryQuiet))
                .textFieldStyle(.plain)
                // The code is the page title: 28 bold is the top level of the type scale;
                // 34 and 40 used to be above it.
                .font(Theme.titleLarge.monospacedDigit())
                .multilineTextAlignment(.center)
                .foregroundStyle(Theme.font)
                .focused($inField)
                .padding(.vertical, SwiftlyTokens.Spacing.lg)
                .frame(maxWidth: .infinity)
                .background(Theme.area,
                            in: RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous))
                .padding(.top, SwiftlyTokens.Spacing.xl)
                .onSubmit(share)

            if let message {
                Text(verbatim: message)
                    .font(Theme.body)
                    .foregroundStyle(succeeded ? Theme.accent : Theme.error)
                    .padding(.top, SwiftlyTokens.Spacing.md)
            }

            SwiftlyButton(running ? "Moment…" : "Freigeben",
                       symbol: "checkmark", action: share)
                .disabled(running || code.count < 4)
                .opacity(code.count < 4 ? 0.4 : 1)
                .padding(.top, SwiftlyTokens.Spacing.xl)

            Spacer(minLength: 0)
        }
        // Narrow like a form, but at the left edge like every subpage. Centered, the
        // arrow stood in the middle of the window, at no edge.
        .frame(maxWidth: Theme.formWidth, alignment: .leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Theme.edgeSpacing)
        .padding(.top, Theme.contentTop)
        // No waiting for a keyboard animation as on iPhone; nothing slides in the
        // window.
        .onAppear { inField = true }
    }

    private func share() {
        guard code.count >= 4, !running else { return }
        running = true
        message = nil
        Task {
            defer { running = false }
            do {
                try await model.quickConnectShare(code: code)
                succeeded = true
                message = String(localized: "Freigegeben. Das andere Gerät ist gleich angemeldet.")
                try? await Task.sleep(for: .seconds(2))
                back()
            } catch {
                succeeded = false
                message = model.readable(error)
            }
        }
    }
}

// MARK: - Additional account

/// Add a second account **on the same server**.
///
/// **No server field.** An account bundle belongs to exactly one server; the
/// address is fixed and only displayed. To change server, sign out.
///
/// **Name and password are the normal way here**, Quick Connect sits next to
/// it. On TV it is the other way around: a password on a remote is a burden,
/// whereas here a keyboard is in front of you.
struct AccountAddView: View {
    let model: AppModel
    let back: () -> Void

    @State private var user = ""
    @State private var passphrase = ""
    /// Switched to the code path. The process starts only then; otherwise every
    /// visit to this page would fetch a code from the server that nobody needs.
    @State private var perCode = false
    @State private var state = QuickConnectModel()
    @FocusState private var inputField: Field?

    private enum Field { case user, passphrase }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SubpageHeader(title: "Weiteres Konto", back: back)

            Text(explanation)
                .font(Theme.body)
                .lineSpacing(3)
                .foregroundStyle(Theme.fontQuiet)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, SwiftlyTokens.Spacing.md)

            serverRow.padding(.top, SwiftlyTokens.Spacing.xl)

            if perCode { codePart } else { formSheet }

            Spacer(minLength: 0)
        }
        // Narrow like a form, but at the left edge like every subpage. Centered, the
        // arrow stood in the middle of the window, at no edge.
        .frame(maxWidth: Theme.formWidth, alignment: .leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Theme.edgeSpacing)
        .padding(.top, Theme.contentTop)
        .onAppear { inputField = .user }
        // The code is fetched only when someone switches to it.
        .task(id: perCode) { if perCode { await state.newStart(model) } }
        .onDisappear { state.halt() }
        .onChange(of: state.released) { _, new in
            guard let new else { return }
            Task {
                await model.signInWithQuickConnect(new)
                closeIfExpanded()
            }
        }
    }

    /// Where the account goes. A display, not a field.
    private var serverRow: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            Image(icon: "server.rack")
                .font(Theme.small)
                .accessibilityHidden(true)
            Text(verbatim: serverDescription)
                .font(Theme.secondLine)
        }
        .foregroundStyle(Theme.fontVeryQuiet)
    }

    private var explanation: LocalizedStringKey {
        (model.session?.kind ?? ServerKind.jellyfin) == .jellyfin
        ? "Ein zweites Jellyfin-Konto auf demselben Server. Beide bleiben angemeldet; oben auf der Profilseite wechselst du zwischen ihnen."
        : "Ein weiteres Konto auf diesem Server. Beide bleiben angemeldet; auf der Profilseite wechselst du zwischen ihnen."
    }

    private var serverDescription: String {
        [model.serverName, model.serverAddress]
            .compactMap { $0 }
            .joined(separator: " · ")
    }

    // MARK: Name and password

    @ViewBuilder
    private var formSheet: some View {
        InputRow(text: $user, symbol: "person",
                     placeholder: String(localized: "Benutzername")) { inputField = .passphrase }
            .padding(.top, SwiftlyTokens.Spacing.xl)
            .focused($inputField, equals: .user)

        InputRow(text: $passphrase, symbol: "lock", secret: true,
                     placeholder: String(localized: "Passwort"), completion: insert)
            .padding(.top, SwiftlyTokens.Spacing.sm)
            .focused($inputField, equals: .passphrase)

        errorRow

        SwiftlyButton("Hinzufügen", symbol: "arrow.right",
                   action: insert)
            .padding(.top, SwiftlyTokens.Spacing.xl)
            .disabled(user.isEmpty || model.isWorking)
            .opacity(user.isEmpty ? 0.4 : 1)

        // Emby has no Quick Connect: the form alone.
        if model.can(.quickConnect) {
            separatorWithOr.padding(.top, SwiftlyTokens.Spacing.lg)

            SwiftlyButton("Mit Quick Connect anmelden", symbol: "rectangle.and.text.magnifyingglass", style: .secondary(accent: true)) { perCode = true }
                .padding(.top, SwiftlyTokens.Spacing.lg)
        }
    }

    // MARK: Quick Connect

    @ViewBuilder
    private var codePart: some View {
        QuickConnectCode(state: state, hint: "Gib diesen Code in Jellyfin auf einem Gerät ein, an dem du schon angemeldet bist.")

        errorRow

        SwiftlyButton("Lieber Name und Passwort", symbol: "person", style: .secondary(accent: true)) {
            state.halt()
            perCode = false
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    // MARK: Small parts

    @ViewBuilder
    private var errorRow: some View {
        if let error = model.errorMessage {
            Text(verbatim: error)
                .font(Theme.secondLine)
                .foregroundStyle(Theme.warning)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, SwiftlyTokens.Spacing.md)
        }
    }

    private var separatorWithOr: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            Rectangle().fill(Theme.line).frame(height: 1)
            Text("oder")
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
            Rectangle().fill(Theme.line).frame(height: 1)
        }
    }

    private func insert() {
        guard !user.isEmpty, !model.isWorking else { return }
        Task {
            await model.login(username: user, password: passphrase)
            closeIfExpanded()
        }
    }

    /// **The page closes itself, but only if it worked.**
    ///
    /// On first sign-in the screen disappears on its own: `RootView` swaps the
    /// whole content at `phase == .ready`. On an already signed-in app that does
    /// not happen; the account is added and the page would stay as if nothing
    /// happened. The check on `errorMessage` is needed, otherwise closing
    /// swallows the error message.
    private func closeIfExpanded() {
        if model.errorMessage == nil { back() }
    }
}

/// **The account card** (design: avatar 56, name, "server · version", then "Konto hinzufügen").
///
/// Clicking another account in the card switches the user on the same server. One card per
/// server, the connected one first; stacked rather than paged, as a window has the room.
private struct AccountPane: View {
    let model: AppModel
    /// An account on a **different** server than the connected one.
    var insertOn: (URL) -> Void = { _ in }
    /// An account on **this** server: the usual sign-in.
    let insert: () -> Void
    /// The card's own "add" row; off where the page has a "Hinzufügen" group of its own (the iPad's "Konto" column).
    var showsAdd = true

    /// The connected server first, the others in their order.
    private var server: [URL] {
        model.server.sorted { a, b in isActive(a) && !isActive(b) }
    }

    var body: some View {
        VStack(spacing: SwiftlyTokens.Spacing.md) {
            if server.isEmpty {
                card(model.session?.serverURL)
            } else {
                ForEach(server, id: \.absoluteString) { url in card(url) }
            }
        }
    }

    private func isActive(_ server: URL?) -> Bool {
        server?.absoluteString.lowercased() == model.session?.serverURL.absoluteString.lowercased()
    }

    /// Where the profile images live, globally: the account switch lifts the
    /// chosen one from there. A plain class, so scrolling does not rebuild on every image.
    @State private var circles = CircleStore()
    private final class CircleStore {
        var frameRect: [String: CGRect] = [:]
    }

    /// A switch is running: everything except the chosen image steps back.
    private var switches: Bool { AccountSwitchTransition.shared.transition != nil }

    /// Switching, with motion: see `AccountSwitchTransition` and `AccountSwitchStage`.
    private func switchTo(toward account: Session) {
        let from = circles.frameRect[account.accountKey] ?? .zero
        let address = model.userImageURL(for: account)
        let withoutImage = address.map { ImageCache.shared.image($0) == nil } ?? true
        AccountSwitchTransition.shared.start(
            account: account.accountKey,
            image: ProfileCharacter(name: account.userName, image: address,
                                size: max(from.width, 1) * 1.06, withoutImage: withoutImage),
            from: from, area: Theme.area, address: address) {
            model.switchAccount(toward: account.accountKey)
        }
    }

    private func remember(_ key: String) -> some ViewModifier {
        FrameReporter { circles.frameRect[key] = $0 }
    }

    @ViewBuilder
    private func card(_ server: URL?) -> some View {
        let all = server.map { model.accounts(on: $0) } ?? model.accounts
        let active = isActive(server)
        // On the connected server the signed-in user comes first; on another server
        // the first account there. A click switches to it.
        let front = active ? model.session : all.first
        let other = all.filter { $0.accountKey != front?.accountKey }
        VStack(alignment: .leading, spacing: 0) {
            headerLine(front, active: active, server: server)
            ForEach(other, id: \.accountKey) { account in
                otherRow(account).padding(.top, SwiftlyTokens.Spacing.md)
            }
            if showsAdd { addRow(active: active, server: server).padding(.top, SwiftlyTokens.Spacing.page) }
        }
        .padding(SwiftlyTokens.Spacing.lg)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.groupsArea, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous))
        // The connected server carries the accent border; with only one server there is
        // nothing to distinguish, so the border is omitted.
        .overlay {
            if active, model.server.count > 1 {
                RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous)
                    .strokeBorder(Theme.accent.opacity(0.55), lineWidth: 1.5)
            }
        }
    }

    @ViewBuilder
    private func headerLine(_ account: Session?, active: Bool, server: URL?) -> some View {
        let key = account?.accountKey ?? ""
        let flying = AccountSwitchTransition.shared.transition?.account == key
        let line = active
            ? [model.serverName ?? server?.host(), model.serverVersion]
                .compactMap { $0 }.joined(separator: " · ")
            : (server?.host() ?? "")
        let content = HStack(spacing: SwiftlyTokens.Spacing.md) {
            ProfileCharacter(name: account?.userName ?? "?",
                          image: account.flatMap { model.userImageURL(for: $0) },
                          size: 56,
                          highlighted: active && model.server.count > 1)
                .modifier(MacSupporterAvatarBadge(size: 56, shown: active))
                .modifier(remember(key))
                // The signed-in image makes room for the new one; a lifting one is on its
                // way and no longer shown here.
                .opacity(switches ? 0 : 1)
                .scaleEffect(switches && !flying && !Theme.motionReduced ? 0.8 : 1)
                .animation(flying ? nil : AccountSwitchTransition.lift, value: switches)
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: account?.userName ?? String(localized: "Angemeldet"))
                    // lint-components: allow desktop type role pending (Design)
                    .font(.app(size: 17, weight: .bold))
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                Text(verbatim: line)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .lineLimit(1)
                if !active {
                    Text("Klicken zum Wechseln")
                        .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                        .foregroundStyle(Theme.fontVeryQuiet)
                        .lineLimit(1)
                }
            }
            // Name and server of the old account step back too.
            .opacity(switches ? 0 : 1)
            Spacer(minLength: 0)
        }
        .contentShape(Rectangle())
        .animation(AccountSwitchTransition.lift, value: switches)
        if !active, let account {
            Button { switchTo(toward: account) } label: { content }
                .buttonStyle(Theme.PressButton())
        } else {
            content
        }
    }

    /// Another account on the same server: a click switches to it.
    private func otherRow(_ account: Session) -> some View {
        let flying = AccountSwitchTransition.shared.transition?.account == account.accountKey
        return Button { switchTo(toward: account) } label: {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                ProfileCharacter(name: account.userName,
                              image: model.userImageURL(for: account),
                              size: 40)
                    .modifier(remember(account.accountKey))
                    // The chosen one lifts off, the others shrink away.
                    .opacity(switches ? 0 : 1)
                    .scaleEffect(switches && !flying && !Theme.motionReduced ? 0.8 : 1)
                    .animation(flying ? nil : AccountSwitchTransition.lift, value: switches)
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: account.userName)
                        .font(Theme.listTitle)
                        .foregroundStyle(Theme.font)
                        .lineLimit(1)
                    Text("Klicken zum Wechseln")
                        .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
                .opacity(switches ? 0 : 1)
                Spacer(minLength: 0)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityLabel(Text("Zu \(account.userName) wechseln"))
    }

    /// "Konto hinzufügen" on every card: creates an account on *this* server. On the
    /// connected one it is the usual sign-in; on another it is the same as adding a server,
    /// only with the address filled in.
    private func addRow(active: Bool, server: URL?) -> some View {
        Button {
            if active { insert() } else if let server { insertOn(server) }
        } label: {
            HStack(spacing: CGFloat(SwiftlyDesignTokens.Desktop.spaceLg)) {
                Image(icon: "plus", size: 20)
                    // lint-components: allow desktop type role pending (Design)
                    .font(.app(size: 20))
                    .foregroundStyle(Theme.font)
                    .frame(width: 26)
                    .accessibilityHidden(true)
                Text("Konto hinzufügen")
                    .font(.swiftly(SwiftlyTokens.TypeScale.headingCategory))
                    .foregroundStyle(Theme.font)
                Spacer(minLength: 0)
            }
            .frame(minHeight: 36)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .opacity(switches ? 0 : 1)
        .animation(AccountSwitchTransition.lift, value: switches)
    }
}
