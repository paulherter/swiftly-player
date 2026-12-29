import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

/// Connect Seerr. The core's sign-in screen decides what shows (`SeerrSetupFlow`). **Automatic** (the default): Swiftly
/// finds Seerr next to the media server and signs in with the media server account, nothing to type; a status row
/// says how it went (the core's `SeerrLinkInfo`). **Manual**: the address (everyone) and the login, with the way the
/// server needs (Jellyfin account, Seerr e-mail, Plex).
///
/// **The name is already filled in** for the Jellyfin way: it is the same account on both sides, Seerr asks Jellyfin
/// itself whether name and password are right. The password is not stored for the e-mail way; of the Jellyfin way
/// only the Keychain copy for the automatic sign-in, and the session Seerr issues in response.
struct SeerrSettingsView: View {
    let model: AppModel
    let seerr: SeerrModel

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    /// In the Mac's settings the page is as wide as the other areas.
    @Environment(\.settingsWindow) private var settingsWindow
    @State private var address = ""
    /// The Jellyfin name or the Seerr e-mail, whichever way is chosen.
    @State private var user = ""
    @State private var method: SwiftlyCore.SignInMethod?
    /// The core's sign-in screen; made when the page opens without a connection and again after a disconnect.
    @State private var flow: SeerrSetupFlow?
    @State private var password = ""
    /// "Advanced": custom headers for a service in front of Seerr.
    @State private var headers: [HeaderRow] = []
    /// "Show arrival hints": the same device key the settings sync carries (`seerrArrivalHint`).
    @AppStorage(SeerrArrival.hintKey) private var arrivalHint = true
    /// "Modus": `auto` (default) or `manual`, the core's words for the stored value.
    /// "auto" or "manual": the profile's own choice, kept per media server and synced with the profile (`seerrModus` + the
    /// server suffix), so every device of the profile opens this page in the same mode.
    @State private var modeRaw = "auto"
    private var modeKey: String { "seerrModus" + (model.session?.serverSuffix ?? "") }
    /// "Adresse ändern" next to what the Swiftly Engine answers itself: the form stands in place of the connection until a sign-in
    /// there worked. Leaving the page or opening it again takes it back.
    @State private var changing = false
    /// "Erneut versuchen": counts up, the page opens again.
    @State private var retry = 0

    private var mode: SwiftlyCore.SeerrMode { SwiftlyCore.seerrModeFromSetting(value: modeRaw) }

    /// A change of the mode or a retry opens the page again.
    private struct OpenKey: Equatable { let mode: String; let retry: Int }

    var body: some View {
        ZStack(alignment: .top) {
            // The same background as every other page. It was briefly a separate one
            // (`gruppengrund`) because pure black under a card was the whole jump at once;
            // since the background is #101010 the jump is a fifth of that and needs no
            // exception.
            PageGround()
            VStack(spacing: 0) {
                // Title next to the arrow, not below it; see `SettingsView`.
                ScrollView { content }.scrollIndicators(.hidden)
            }
            .fadingUnderSubpageHeader(title: String(localized: "Seerr")) { back() }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task {
            if user.isEmpty { user = model.session?.userName ?? "" }
            modeRaw = UserDefaults.standard.string(forKey: modeKey) ?? "auto"
        }
        .onChange(of: modeRaw) { _, new in
            if UserDefaults.standard.string(forKey: modeKey) != new { UserDefaults.standard.set(new, forKey: modeKey) }
        }
        // The core's screen opens in the mode, checks the session, looks for Seerr, signs in; its status row follows.
        .task(id: OpenKey(mode: modeRaw, retry: retry)) {
            if method == nil, model.session?.kind == .plex { method = .plex }
            changing = false
            let fresh = SeerrSetupFlow(seerr: seerr)
            flow = fresh
            await fresh.openLinked(mode: mode)
            // Asked for while the page was still looking.
            if changing, !Task.isCancelled { fresh.editAddress() }
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Mit Seerr zeigt die Suche auch Titel, die noch nicht auf deinem Server sind, und du kannst sie anfragen.")
                // **Growing, not fixed**: body text and settings follow
                // the system font. The same level as `Theme.body`, only it scales.
                .growing(15)
                .foregroundStyle(Theme.fontQuiet)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, SwiftlyTokens.Spacing.sm)

            // Until the first automatic attempt has ended the page says "Sucht Seerr…", never a half-way state.
            if let flow, flow.opened, let link = flow.link { statusPart(link) } else { loadingLine }

            // Automatic mode is one status line, plus the one field or button it needs, and what is connected can be disconnected
            // there too (F-589). Not where the Engine answers itself: another address belongs to the manual mode.
            if mode == .manual {
                if seerr.connected, !(changing && seerr.answeredByEngine) { connectionGroup; homeGroup } else { formSheet }
            } else if let flow, flow.opened, seerr.connected, !seerr.answeredByEngine {
                connectionGroup
            }

            Spacer(minLength: 40)
        }
        // `formWidth`, not 520: the same role as sign-in and server onboarding, so
        // the same measure. 520 was the second answer to "how wide may a form get".
        .frame(maxWidth: !settingsWindow ? Theme.formWidth : .infinity, alignment: .leading)
        .frame(maxWidth: .infinity, alignment: wide ? .center : .leading)
    }

    // MARK: Connected

    // MARK: Status

    private func symbol(_ state: SwiftlyCore.LinkState) -> String {
        switch state {
        case .signedIn: "checkmark.circle"
        case .unreachable: "wifi.exclamationmark"
        case .detecting: "magnifyingglass"
        case .failed, .manual: "person.crop.circle.badge.xmark"
        case .needsPassword: "lock"
        case .needsAddress: "link"
        }
    }

    /// The status row (what the core found out, checked live) and the mode picker.
    @ViewBuilder
    private func statusPart(_ link: SwiftlyCore.SeerrLinkInfo) -> some View {
        SettingGroup(title: "Status") {
            SwiftlyRow(.value, symbol: symbol(link.state), title: Text("Anmeldung"), value: link.status)
            if link.state == .unreachable || (link.mode == .auto && link.state == .failed) {
                SwiftlyRow(.action, symbol: "arrow.clockwise", title: Text("Erneut versuchen"),
                           action: { retry += 1 })
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)

        // Why it did not work: a sentence under the row, not squeezed next to the value.
        if let detail = link.detail {
            Text(verbatim: detail)
                .growing(12)
                .foregroundStyle(Theme.fontQuiet)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, SwiftlyTokens.Spacing.sm)
        }

        // Automatic mode asks only for what is missing: the address when no Seerr was found, the password when none is stored.
        if link.mode == .auto, link.asksAddress || link.asksPassword, let flow {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                if link.asksAddress {
                    SwiftlyField.app(text: $address, symbol: "link", placeholder: "seerr.example.de", address: true)
                }
                if link.asksPassword {
                    // Nobody types a password for an address the page does not show.
                    if let known = link.address {
                        Text(verbatim: known)
                            .growing(15).foregroundStyle(Theme.fontQuiet)
                            .lineLimit(1).truncationMode(.middle)
                    }
                    SwiftlyField.app(text: $password, symbol: "lock", placeholder: "Passwort", secret: true, kind: .password)
                }
                if let error = flow.info.error {
                    Text(verbatim: error).growing(12).foregroundStyle(Theme.error)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if (!link.asksAddress || !address.isEmpty) && (!link.asksPassword || !password.isEmpty) {
                    Button("Anmelden") {
                        Task {
                            let name = model.session?.userName ?? user
                            let word = link.asksPassword ? password : (seerr.passwordSource?.password() ?? "")
                            await flow.signIn(.jellyfin, address: address, headers: [], name: name, password: word)
                            if seerr.connected { password = ""; address = "" }
                        }
                    }
                    .buttonStyle(.primary())
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, SwiftlyTokens.Spacing.md)
        }

        SettingGroup(title: "Modus") {
            ForEach(link.modes, id: \.title) { row in
                SwiftlyRow(.listEntry, name: row.title,
                           selected: link.mode == row.mode,
                           action: { modeRaw = SwiftlyCore.seerrModeSetting(mode: row.mode) })
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    private var loadingLine: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            SwiftlySpinner()
            Text("Sucht Seerr…").growing(15).foregroundStyle(Theme.fontQuiet)
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    // MARK: Connected

    private var connectionGroup: some View {
        SettingGroup(title: "Verbunden") {
            SwiftlyRow(.value, symbol: "link", title: Text(verbatim: seerr.address ?? ""))
            // **Not "Sign out" but "Disconnect".** On Seerr's side everything stays as it
            // is; only this one access here is affected.
            if seerr.answeredByEngine {
                SwiftlyRow(.navigation, symbol: "link", title: Text("Adresse ändern"),
                          action: { changing = true; flow?.editAddress() })
            } else {
                SwiftlyRow(.navigation, symbol: "xmark.circle", title: Text("Verbindung trennen"), action: disconnect)
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    private var homeGroup: some View {
        SettingGroup(title: "Home") {
            SwiftlyRow(.toggle, symbol: "bell.badge", title: Text("Ankunft-Hinweise anzeigen"),
                      isOn: $arrivalHint)
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    private func disconnect() {
        if let flow { flow.disconnect() } else { seerr.disconnect() }
        address = ""; password = ""; changing = false
        // The Engine answers again: the page opens on that.
        if seerr.answeredByEngine { retry += 1 }
    }

    // MARK: Formular

    /// What the core's sign-in screen shows: loading, one sentence (not set up), or the form with the ways it offers.
    @ViewBuilder
    private var formSheet: some View {
        if let flow, flow.opened, !flow.working {
            switch flow.info.entry {
            case .notSetUp:
                Text(verbatim: flow.info.notSetUp ?? "")
                    .growing(15).foregroundStyle(Theme.fontQuiet)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.top, SwiftlyTokens.Spacing.xl)
            case .askAddress, .knownAddress:
                signInForm(flow)
            }
        } else {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                SwiftlySpinner()
                Text(verbatim: flow?.info.busy ?? "")
                    .growing(15).foregroundStyle(Theme.fontQuiet)
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, SwiftlyTokens.Spacing.xl)
        }
    }

    private func signInForm(_ flow: SeerrSetupFlow) -> some View {
        let rows = flow.methods
        let chosen = rows.first { $0.method == method } ?? rows.first
        return VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                // The address: asked once per server of the admin only. Everyone else sees it as a line.
                if flow.info.entry == .askAddress {
                    SwiftlyField.app(text: $address, symbol: "link",
                                     placeholder: "seerr.example.de", address: true)
                    AdvancedSection(rows: $headers)
                } else if let known = flow.info.address {
                    HStack {
                        Text(verbatim: known)
                            .growing(15).foregroundStyle(Theme.fontQuiet)
                            .lineLimit(1).truncationMode(.middle)
                        Spacer(minLength: 12)
                        if flow.info.canEditAddress {
                            Button("Adresse ändern") { flow.editAddress() }
                                .growing(15).foregroundStyle(Theme.font)
                        }
                    }
                }
                if rows.count > 1 {
                    SettingGroup(title: "Anmelden") {
                        ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                            Button {
                                method = row.method
                                // The Jellyfin name is the media server's; an e-mail is typed.
                                user = row.method == .jellyfin ? (model.session?.userName ?? "") : ""
                            } label: {
                                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                                    Image(icon: "checkmark", size: 17)
                                        .opacity(row.method == chosen?.method ? 1 : 0)
                                        .frame(width: 20)
                                        .accessibilityHidden(true)
                                    Text(verbatim: row.title).growing(15).foregroundStyle(Theme.font)
                                    Spacer(minLength: 0)
                                }
                                // A row is a full-size touch target (44 pt), not the height of its text.
                                .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                                .frame(minHeight: 44)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(Theme.PressRow())
                            .accessibilityAddTraits(row.method == chosen?.method ? .isSelected : [])
                        }
                    }
                    .padding(.horizontal, -Theme.margin(wide: wide))   // the group brings its own margin, like the groups above it
                }
                if let chosen {
                    if let label = chosen.userLabel {
                        SwiftlyField.app(text: $user, symbol: "person", placeholder: LocalizedStringKey(label),
                                         kind: .username)
                    }
                    if chosen.needsPassword {
                        SwiftlyField.app(text: $password, symbol: "lock", placeholder: "Passwort", secret: true,
                                         kind: .password)
                    }
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))

            if let error = flow.info.error {
                Text(verbatim: error)
                    .growing(12)
                    // The sign-in failed, it is not waiting: `error`. Server sign-in does the same.
                    .foregroundStyle(Theme.error)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.top, SwiftlyTokens.Spacing.md)
            }

            // No disabled button: while nothing is entered there is nothing to do, and a
            // gray button claims the opposite.
            if let chosen, ready(chosen, flow) {
                Button("Anmelden") { Task { await signIn(chosen, flow) } }
                    .buttonStyle(.primary())
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.top, SwiftlyTokens.Spacing.page)
            }

            Text("Swiftly speichert dein Passwort nicht, nur die Anmeldung bei Seerr.")
                .growing(12)
                .foregroundStyle(Theme.fontVeryQuiet)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, SwiftlyTokens.Spacing.md)
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    /// Everything the chosen way needs is typed (the address only where the core asks for it).
    private func ready(_ row: SwiftlyCore.SetupMethodRow, _ flow: SeerrSetupFlow) -> Bool {
        if flow.info.entry == .askAddress, address.isEmpty { return false }
        if row.userLabel != nil, user.isEmpty { return false }
        if row.passwordRequired, password.isEmpty { return false }
        return true
    }

    private func signIn(_ row: SwiftlyCore.SetupMethodRow, _ flow: SeerrSetupFlow) async {
        await flow.signIn(row.method, address: address, headers: headers, name: user, password: password)
        // Next to the Engine something is connected either way: only the sign-in itself says that it worked.
        if flow.info.phase == .connected { password = ""; changing = false }
    }
}
