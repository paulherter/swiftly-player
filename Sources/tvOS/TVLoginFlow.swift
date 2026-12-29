import SwiftlyDesign
import JellyfinKit
import SwiftUI
import SwiftlyCore

/// **The Apple TV sign-in, drawn from the core's `LoginFlowState`** (the same `LoginFlowModel` the iPhone uses; the host is the
/// shared `LoginFlowRun`). One `switch` over the core's step; no flags of its own. Everything is one press on the remote:
/// a found server, a profile, the code. Typing only for an own address or a password, and then the system keyboard
/// (`InputField`). Menu goes one step back (`.back`); on the first page it does nothing.
struct TVLoginFlowView: View {
    @State private var run: LoginFlowRun
    private let close: () -> Void
    @State private var address = ""
    @State private var user = ""
    @State private var password = ""
    /// "Erweitert" rows of the address page (own headers), handed to the core's run on Verbinden.
    @State private var headers: [HeaderRow] = []
    @FocusState private var focused: String?
    /// The control last pressed on each page, so Back lands on it again.
    @State private var picks: [SwiftlyCore.LoginFlowStep: String] = [:]
    @State private var pinText = ""

    init(model: AppModel, entry: SwiftlyCore.LoginFlowEntry, close: @escaping () -> Void = {}) {
        let r = LoginFlowRun(app: model, entry: entry)
        r.finished = close
        r.setSideCode(true)
        r.setPinInput(.appleTvRemote)
        _run = State(initialValue: r)
        self.close = close
    }

    private var s: SwiftlyCore.LoginFlowState { run.state }
    private var canGoBack: Bool { ![.welcome, .welcomeIn, .done, .saveFailed].contains(s.step) }

    @State private var reveal = false
    /// The greeting as it stood while it showed: it is drawn unchanged through the hand-over, so name and picture do not change
    /// under the fade.
    @State private var hello: (state: SwiftlyCore.LoginFlowState, image: URL?)?
    /// The code boxes breathe while a code is fetched.
    @State private var pulse = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            LookGlowLayer(glow: [.welcome, .checking, .found, .welcomeIn, .done].contains(s.step) ? .bright : .soft)
                .ignoresSafeArea().allowsHitTesting(false)
            if onHello { helloBlock } else { VStack(alignment: .center, spacing: 0) {
                header
                page
                if let e = s.error, s.step != .password, !problemCard, !(s.code?.gaveUp ?? false) { Text(e).font(Theme.small).foregroundStyle(Theme.error).multilineTextAlignment(.leading).frame(width: Spec.formWidth, alignment: .leading).padding(.top, SwiftlyTokens.TV.Spacing.sm) }
                if let note = s.note, !problemCard { Text(note).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).padding(.top, SwiftlyTokens.TV.Spacing.sm) }
                if s.bannerOffline { Text("Kein Netz").font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).padding(.top, SwiftlyTokens.TV.Spacing.sm) }
            }
            .multilineTextAlignment(.center)
            .frame(maxWidth: Spec.wideWidth)
            .padding(.top, Spec.headerTop)
            // The PIN page is centred in the design's full 1080 pt stage (header margin both sides); the shared top margin alone
            // sat it 46 pt low, so it gets the matching margin below.
            .padding(.bottom, s.step == .plexPin ? 92 : 0)
            .focusSection() }
        }
        .animation(Theme.reveal, value: s.step)
        .onAppear { focusFirst() }
        .task { run.begin() }
        .searchesNetwork(for: run)
        #if DEBUG
        // Proof hook: `-SwiftlyLoginServer <url>` walks welcome -> Jellyfin -> address -> Verbinden without typing (found continues by itself).
        .task(id: s.step) {
            let args = ProcessInfo.processInfo.arguments
            guard let i = args.firstIndex(of: "-SwiftlyLoginServer"), i + 1 < args.count else { return }
            try? await Task.sleep(for: .milliseconds(600))
            switch s.step {
            case .welcome: run.send(.pickKind(kind: .jellyfin))
            case .address: run.send(.editAddress(text: args[i + 1])); run.send(.connect)
            default: break
            }
        }
        // Proof hook for the PIN step (with `-SwiftlyPlexPinFixture`): Plex tile -> protected profile -> `-SwiftlyPlexPinKeys 1111,1234`.
        .task(id: s.step) {
            let args = ProcessInfo.processInfo.arguments
            guard LoginPlexPinFixture.plexThroughCore, args.contains("-SwiftlyPlexPinKeys") else { return }
            try? await Task.sleep(for: .milliseconds(600))
            switch s.step {
            case .welcome: run.send(.pickKind(kind: .plex))
            case .plexProfiles: if let p = s.profiles.first(where: { $0.protected }) { run.send(.plexPickProfile(id: p.id)) }
            case .plexPin:
                guard let i = args.firstIndex(of: "-SwiftlyPlexPinKeys"), i + 1 < args.count else { return }
                for group in args[i + 1].split(separator: ",") {
                    for c in group where c.isNumber { run.send(.plexPinDigit(digit: String(c))); try? await Task.sleep(for: .milliseconds(1500)) }
                    try? await Task.sleep(for: .milliseconds(4000))
                }
            default: break
            }
        }
        #endif
        .onExitCommand {
            if canGoBack { run.send(.back) } else if s.entry != .firstRun { close() }
        }
        .onChange(of: run.headersLeft) { headers = [] }
        .onChange(of: s.step) { _, step in
            focusFirst()
            if step == .found { Task { try? await Task.sleep(for: .milliseconds(700)); run.send(.foundShown) } }
            if step == .welcomeIn { hello = (s, helloImage); Task { try? await Task.sleep(for: .milliseconds(1200)); run.send(.shown) } }
        }
    }

    private var onHello: Bool { s.step == .welcomeIn || s.step == .done }

    /// The picture of the person who just signed in, as on the iPhone: the one the "Wer schaut?" page knows for a picked person,
    /// else the account's own picture on its server (Quick Connect, a typed name).
    private var helloImage: URL? {
        if let picked = s.publicUsers.first(where: { $0.name == s.user })?.image { return URL(string: picked) }
        return AccountsHost.shared.activeAccountImage
    }

    /// "Hallo, <Name>": the person's picture above the greeting, the block alone in the middle of the screen
    /// (Android TV 4c2f40699, iPhone `LoginHelloPage`).
    private var helloBlock: some View {
        let shown = hello?.state ?? s
        return VStack(spacing: 0) {
            ProfileCharacter(name: shown.user, image: hello != nil ? hello?.image : helloImage, size: Spec.passwordAvatar).accessibilityHidden(true)
            Text(shown.title).font(Theme.titleLarge).tracking(Theme.lockTitle).foregroundStyle(Theme.font).lineLimit(2)
                .padding(.top, SwiftlyTokens.TV.Spacing.lg)
            if let line = shown.line, !line.isEmpty {
                Text(line).font(Theme.body).foregroundStyle(Theme.fontQuiet).padding(.top, SwiftlyTokens.TV.Spacing.xs)
            }
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: Spec.wideWidth)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        // The whole screen, not the safe area: its middle is the screen's middle.
        .ignoresSafeArea()
    }

    /// Focus on the first control of the page, or on the one pressed before when Back returns to it.
    private func focusFirst() {
        let step = s.step
        let first: String? = switch step {
        case .address: "Adresse"
        case .password: s.userEditable ? "Benutzername" : "Passwort"
        case .who: s.publicUsers.first?.name
        case .plexLink: "primary"
        case .found: s.serverCard?.name
        case .plexProfiles: s.profiles.first?.name
        case .plexServers: s.servers.first?.name ?? "primary"
        case .plexPin: "pin"
        case .welcome: s.found.first?.name ?? "k:swiftly"
        default: "primary"
        }
        Task { try? await Task.sleep(for: .milliseconds(150)); focused = picks[step] ?? first }
    }

    /// The top of every page, as in the design: the app mark on the start page, else the server's brand chip; then the title.
    @ViewBuilder private var header: some View {
        if s.step == .welcome {
            Emblem(size: Spec.appMark).accessibilityHidden(true)
        } else if s.step == .who || s.step == .password {
            let kind = s.kind ?? s.serverCard?.kind ?? .jellyfin
            AppParts.tvServerChip(kind: kind, text: s.serverCard?.name ?? kind.tvName)
        } else if let kind = s.kind ?? plexPage {
            AppParts.tvBrandPill(kind: kind)
        }
        if s.step == .password && !s.userEditable {
            ProfileCharacter(name: s.user, size: Spec.passwordAvatar, withoutImage: true).padding(.top, SwiftlyTokens.TV.Spacing.lg)
        }
        if s.step == .plexPin {
            // The design's PIN page: the profile's avatar at 160 with the lock badge above the name.
            ZStack(alignment: .topTrailing) {
                ProfileCharacter(name: s.title, size: 160, withoutImage: true)
                    .overlay(Circle().inset(by: 2).stroke(Theme.font, lineWidth: 4))
                Image(icon: "lock.fill").font(.app(size: SwiftlyTokens.TV.Metrics.groupFont, weight: .medium)).frame(width: 44, height: 44)
                    .background(Theme.area, in: RoundedRectangle(cornerRadius: SwiftlyTokens.TV.Radius.coverMini))
            }
            .padding(.top, SwiftlyTokens.TV.Spacing.xs).accessibilityHidden(true)
        }
        Text(s.title).font(Theme.titleLarge).tracking(Theme.lockTitle).foregroundStyle(Theme.font).lineLimit(2)
            .padding(.top, s.step == .welcome ? 32 : (s.step == .plexPin ? 24 : s.step == .password && !s.userEditable ? 20 : 28))
        if let account = s.account, !problemCard, s.step != .plexPin { Text(account).font(Theme.body).foregroundStyle(Theme.fontQuiet).padding(.top, SwiftlyTokens.TV.Spacing.xs) }
        // On the code page the first sentence stands beside the code.
        if let line = s.line, !problemCard, s.step != .plexLink { Text(line).font(Theme.body).foregroundStyle(Theme.fontQuiet).padding(.top, SwiftlyTokens.TV.Spacing.xs) }
    }

    /// The core names no kind on the Plex steps; the PIN page has the person's picture instead of the wordmark.
    private var plexPage: SwiftlyCore.ServerKind? {
        [.plexOpening, .plexLink, .plexLoading, .plexProfiles, .plexServers, .plexFailed].contains(s.step) ? .plex : nil
    }

    /// The pages whose cause sits on a card (design LG-19): not reachable, certificate and the two Plex problems.
    private var problemCard: Bool { s.step == .certificate || s.step == .unreachable || s.step == .plexFailed || s.noPlexServer }

    /// Whose problem it is: the server, else the Plex account.
    private var problemName: String { s.certificateHost ?? s.serverCard?.name ?? (s.address.isEmpty ? s.account ?? "" : s.address) }

    /// The card of LG-19: an alert plate, the server's name (the core's `certificateHost` for a certificate), the cause below.
    private var problemCardView: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.titleGap) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.titleGap) {
                Image(icon: s.step == .certificate ? "info.circle" : "wifi.exclamationmark")
                    .font(.app(size: 52, weight: .medium)).foregroundStyle(Theme.font)  // lint-components: allow tv type role pending (Design)
                    .frame(width: Spec.appMark, height: Spec.appMark)
                    .background(Mark.markArea, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.cardCover, style: .continuous))
                    .accessibilityHidden(true)
                Text(verbatim: problemName)
                    .font(.app(size: SwiftlyTokens.TV.Metrics.catFont, weight: .semibold)).foregroundStyle(Theme.font).lineLimit(2)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let text = s.line ?? s.error {
                Text(verbatim: text).font(Theme.body).foregroundStyle(Theme.fontQuiet).multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(SwiftlyTokens.TV.Spacing.lg).frame(width: Spec.formWidth, alignment: .leading)
        .background(Theme.groupsArea, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous))
        .padding(.top, SwiftlyTokens.TV.Spacing.xl).padding(.bottom, SwiftlyTokens.TV.Spacing.xl)
    }

    /// Whose sign-in is gone: the person, else the address.
    private var accountName: String { s.user.isEmpty ? s.address : s.user }

    /// The card of the page that signs a known account in again, as on the phone: the person, the address below (F-263: the
    /// page showed neither).
    @ViewBuilder private var accountCard: some View {
        if !accountName.isEmpty {
            HStack(spacing: SwiftlyTokens.TV.Spacing.titleGap) {
                Image(icon: "person.crop.circle")
                    .font(.app(size: 52, weight: .medium)).foregroundStyle(Theme.font)  // lint-components: allow tv type role pending (Design)
                    .frame(width: Spec.appMark, height: Spec.appMark)
                    .background(Mark.markArea, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.cardCover, style: .continuous))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.guideCellGap) {
                    Text(verbatim: accountName)
                        .font(.app(size: SwiftlyTokens.TV.Metrics.catFont, weight: .semibold)).foregroundStyle(Theme.font).lineLimit(2)
                    if !s.user.isEmpty, !s.address.isEmpty {
                        Text(verbatim: s.address).font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(2)
                    }
                }
                .multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
            }
            .accessibilityElement(children: .combine)
            .padding(SwiftlyTokens.TV.Spacing.lg).frame(width: Spec.formWidth, alignment: .leading)
            .background(Theme.groupsArea, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous))
            .padding(.vertical, SwiftlyTokens.TV.Spacing.xl)
        }
    }

    /// Measures of Design-Arbeit/login/tv-login.html (1920 x 1080 points).
    private enum Spec {
        static let headerTop: CGFloat = 60
        static let wideWidth: CGFloat = 1280
        static let formWidth: CGFloat = 760
        static let appMark: CGFloat = 112
        static let passwordAvatar: CGFloat = 160
        static let fieldGap: CGFloat = 24
    }

    @Environment(\.unreadableSignIn) private var unreadableSignIn
    private var unreadable: UnreadableAccounts { UnreadableAccounts.shared }

    private func sectionLabel(_ key: LocalizedStringKey) -> some View {
        Text(key).font(Theme.group).tracking(Theme.lockGroup).textCase(.uppercase).foregroundStyle(Theme.fontVeryQuiet)
            .frame(maxWidth: .infinity, alignment: .leading).padding(.bottom, SwiftlyTokens.TV.Spacing.sm)
    }

    private func serverRow(kind: SwiftlyCore.ServerKind, title: String, under: String, dot: Bool, _ action: @escaping () -> Void) -> some View {
        Button { picks[s.step] = title; action() } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.titleGap) {
                TVKindPlate(kind: kind, size: 96)
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.guideCellGap) {
                    Text(title).font(Theme.categoryLarge).tracking(Theme.lockCategory).foregroundStyle(Theme.font).lineLimit(2)
                    HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                        if dot { Circle().fill(Theme.accent).frame(width: 14, height: 14) }
                        Text(under).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
                Image(icon: "chevron.right").font(.app(size: SwiftlyTokens.TV.Metrics.catFont, weight: .semibold)).foregroundStyle(Theme.fontVeryQuiet)
            }
            .padding(.leading, SwiftlyTokens.TV.Spacing.md).padding(.trailing, SwiftlyTokens.TV.Spacing.lg).padding(.vertical, SwiftlyTokens.TV.Spacing.md)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(TVKindCardStyle())
        .focused($focused, equals: title)
    }

    /// `low`: rows stand above the tiles; lower tiles keep the page on one screen.
    private func kindTiles(low: Bool) -> some View {
        // The iPhone's 2x2 grid: Swiftly Engine, Jellyfin / Plex, Emby.
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.tileGap) {
            ForEach([[SwiftlyCore.ServerKind.swiftly, .jellyfin], [.plex, .emby]], id: \.self) { row in
                HStack(spacing: SwiftlyTokens.TV.Spacing.tileGap) {
                    ForEach(row, id: \.self) { kind in
                        Button { picks[s.step] = "k:\(kind)"; run.send(.pickKind(kind: kind)) } label: {
                            TVKindWordmark(kind: kind).frame(width: 400, height: low ? 160 : 200)
                        }
                        .buttonStyle(TVKindCardStyle())
                        .focused($focused, equals: "k:\(kind)")
                        .accessibilityLabel(Text(verbatim: kind == .swiftly ? "Swiftly Engine" : kind.tvName))
                    }
                }
            }
        }
        .frame(maxWidth: .infinity)
        .focusSection()
    }

    /// The Quick Connect code beside "Wer schaut?" and the password: passive, takes no focus, renews itself. Design `qcPanel`:
    /// overline, title, code in its ring, the wait line, the hint; while the code is fetched the boxes pulse with "Code wird geholt";
    /// when no new code comes ("Kein neuer Code") the panel holds only the way out. Countdown, wait line and hint come from the core.
    private var quickConnectPanel: some View {
        VStack(spacing: 0) {
            if let c = s.code, c.gaveUp {
                Circle().fill(Theme.area).frame(width: 200, height: 200)
                    .overlay { Image(icon: "clock.badge.xmark").font(.app(size: 88)).foregroundStyle(Theme.fontQuiet) }  // lint-components: allow tv type role pending (Design)
                Text("Kein neuer Code").font(.app(size: 40, weight: .bold)).tracking(Theme.lockRail).foregroundStyle(Theme.font).padding(.top, SwiftlyTokens.TV.Spacing.tileGap)  // lint-components: allow tv type role pending (Design)
                Text("Swiftly konnte keinen neuen Code holen. Prüf deine Verbindung und versuch es noch mal.")
                    .font(Theme.tile).foregroundStyle(Theme.fontQuiet).multilineTextAlignment(.center).padding(.top, SwiftlyTokens.TV.Spacing.sm)
                Button("Neuen Code holen") { run.send(.useQuickConnect) }.buttonStyle(.tv()).padding(.top, SwiftlyTokens.TV.Spacing.xl)
            } else {
                Text("Quick Connect").font(Theme.group).tracking(Theme.lockGroup).textCase(.uppercase).foregroundStyle(Theme.fontVeryQuiet)
                Text("Dein Code").font(.app(size: 44, weight: .bold)).tracking(Theme.lockRail).foregroundStyle(Theme.font).padding(.top, SwiftlyTokens.TV.Spacing.sm)  // lint-components: allow tv type role pending (Design)
                if let c = s.code {
                    let chars = Array(c.code ?? "")
                    let fetching = c.code == nil
                    HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                        ForEach(0..<6, id: \.self) { i in
                            if i == 3 { Color.clear.frame(width: 6, height: 1) }
                            Text(i < chars.count ? String(chars[i]) : "").font(.app(size: 54, weight: .bold)).monospacedDigit().foregroundStyle(Theme.font)  // lint-components: allow tv type role pending (Design)
                                .frame(width: 72, height: 96).background(Theme.raised, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.key, style: .continuous))
                        }
                    }
                    .opacity(fetching && pulse ? 0.45 : 1)
                    .padding(SwiftlyTokens.TV.Spacing.sm)
                    .overlay { RoundedRectangle(cornerRadius: SwiftlyTVLook.tile, style: .continuous).stroke(Theme.selected, lineWidth: 6) }
                    .overlay {
                        if !fetching {
                            RoundedRectangle(cornerRadius: SwiftlyTVLook.tile, style: .continuous).trim(from: 0, to: c.fraction).stroke(Theme.accent, style: StrokeStyle(lineWidth: 6, lineCap: .round))
                        }
                    }
                    .padding(.top, SwiftlyTokens.TV.Spacing.lg)
                    .animation(fetching && !reduceMotion ? SwiftlyMotion.breath : nil, value: pulse)
                    .onAppear { pulse = true }
                    if fetching {
                        Text("Code wird geholt").font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).padding(.top, SwiftlyTokens.TV.Spacing.md)
                    } else {
                        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) { Circle().fill(Theme.accent).frame(width: 14, height: 14); Text(verbatim: c.waitLine).font(Theme.small).foregroundStyle(Theme.fontQuiet).monospacedDigit() }.padding(.top, SwiftlyTokens.TV.Spacing.md)
                    }
                    Text(verbatim: c.hint).font(Theme.tile).foregroundStyle(Theme.fontQuiet).multilineTextAlignment(.center).padding(.top, SwiftlyTokens.TV.Spacing.lg)
                }
            }
        }
        .padding(.vertical, SwiftlyTokens.TV.Spacing.xl).padding(.horizontal, SwiftlyTokens.TV.Spacing.md).frame(width: 600)
        .background(Theme.groupsArea, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous))
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var page: some View {
        switch s.step {
        case .welcome:
            let none = s.found.isEmpty
            VStack(alignment: .leading, spacing: 0) {
                if !s.found.isEmpty {
                    sectionLabel("Im WLAN gefunden")
                    ForEach(s.found, id: \.rowKey) { card in
                        serverRow(kind: card.kind, title: card.name, under: [card.kind.tvName, card.version].compactMap { $0 }.joined(separator: " ") + " \u{00B7} " + String(localized: "im WLAN"), dot: true) { run.send(.pickFound(card: card)) }
                    }
                }
                // Accounts the core could not read: one row per server, the sentence under them (once per launch).
                if let signIn = unreadableSignIn, !unreadable.rows.isEmpty {
                    sectionLabel("Neu anmelden")
                    ForEach(unreadable.rows) { row in
                        serverRow(kind: UnreadableAccounts.core(row.kind), title: UnreadableAccounts.name(row.kind), under: row.under, dot: false) { signIn(row) }
                    }
                    if let notice = unreadable.notice {
                        Text(verbatim: notice).font(Theme.body).foregroundStyle(Theme.fontQuiet)
                            .frame(maxWidth: .infinity, alignment: .leading).padding(.top, SwiftlyTokens.TV.Spacing.sm)
                    }
                }
                let rows = unreadableSignIn != nil && !unreadable.rows.isEmpty
                if none, rows { Color.clear.frame(height: SwiftlyTokens.TV.Spacing.xl) }
                if !none { sectionLabel("Oder selbst wählen").padding(.top, SwiftlyTokens.TV.Spacing.xl) }
                kindTiles(low: !none || rows)
            }
            .padding(.top, SwiftlyTokens.TV.Spacing.gridRow)
            .task { unreadable.refresh() }
            .onDisappear { unreadable.markTold() }
        case .address:
            InputField(placeholder: s.kind == .emby ? "emby.beispiel.de" : "jellyfin.beispiel.de", text: $address, content: .URL, icon: "globe", big: true, completion: { connect() }).focused($focused, equals: "Adresse")
                .onChange(of: address) { _, v in run.send(.editAddress(text: v)) }
                .frame(width: Spec.formWidth).padding(.top, SwiftlyTokens.TV.Spacing.xl)
            // Focus order: field, Erweitert (and its rows), Verbinden.
            TVAdvanced(rows: $headers, quiet: true, intro: s.headersIntro).multilineTextAlignment(.leading).frame(width: Spec.formWidth, alignment: .leading).padding(.top, SwiftlyTokens.TV.Spacing.md)
            button("Verbinden", primary: true, busy: s.working) { connect() }.padding(.top, headers.isEmpty ? 40 : 56)
        case .checking, .plexOpening, .plexLoading:
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) { ProgressView(); Text("Moment…").foregroundStyle(Theme.fontQuiet) }.padding(.top, SwiftlyTokens.TV.Spacing.xl)
        case .found:
            if let card = s.serverCard { row(card.name, card.version ?? card.address, "checkmark.circle") { run.send(.foundContinue) }.padding(.top, SwiftlyTokens.TV.Spacing.xl) }
        case .wrongKind, .unreachable, .certificate:
            if problemCard { problemCardView }
            if problemCard {
                HStack(spacing: SwiftlyTokens.TV.Spacing.lg) {
                    button("Erneut versuchen", primary: true, hug: true) { run.send(.retry) }
                    quietLink("Adresse ändern") { run.send(.otherAddress) }
                }
            } else {
                button("Erneut versuchen", primary: true) { run.send(.retry) }.padding(.top, SwiftlyTokens.TV.Spacing.xl)
                button("Andere Adresse") { run.send(.otherAddress) }.padding(.top, SwiftlyTokens.TV.Spacing.sm)
            }
            if s.step == .wrongKind { button("Weiter") { run.send(.switchKind) }.padding(.top, SwiftlyTokens.TV.Spacing.sm) }
        case .insecure:
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                button("Abbrechen") { run.send(.answer(allow: false)) }
                button("Verbinden", primary: true) { run.send(.answer(allow: true)) }
            }
            .padding(.top, SwiftlyTokens.TV.Spacing.xl)
        case .who:
            HStack(alignment: .center, spacing: 120) {  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
                peopleRow(spacing: s.code != nil ? 32 : 40) {
                    ForEach(s.publicUsers, id: \.rowKey) { u in avatar(u.name, lock: false) { run.send(.pickUser(id: u.id)) } }
                    avatar(nil, lock: false) { run.send(.otherUser) }
                }
                if s.code != nil { quickConnectPanel }
            }
            .padding(.top, SwiftlyTokens.TV.Spacing.gridRow)
        case .password:
            let panel = s.code != nil
            HStack(alignment: .center, spacing: 120) {  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
                VStack(spacing: 0) {
                    if s.userEditable {
                        InputField(placeholder: "Benutzername", text: $user, content: .username, icon: "person").focused($focused, equals: "Benutzername")
                            .onChange(of: user) { _, v in run.send(.editUser(text: v)) }
                            .frame(width: Spec.formWidth).padding(.bottom, SwiftlyTokens.TV.Spacing.railTitle).padding(.top, SwiftlyTokens.TV.Spacing.xl)
                    }
                    HStack(spacing: Spec.fieldGap) {
                        InputField(placeholder: "Passwort", text: $password, safe: true, content: .password, icon: "lock", reveal: reveal, completion: { run.send(.signIn) })
                            .focused($focused, equals: "Passwort")
                            .onChange(of: password) { _, v in run.send(.editPassword(text: v)) }
                        if !s.userEditable {
                            Button { reveal.toggle() } label: { Image(icon: reveal ? "eye.slash" : "eye").font(.app(size: SwiftlyTokens.TV.Metrics.catFont, weight: .medium)) }
                                .buttonStyle(.tv(onlySymbol: true))
                                .focused($focused, equals: "eye")
                                .accessibilityLabel(Text(reveal ? "Passwort verbergen" : "Passwort zeigen"))
                        }
                    }
                    .frame(width: Spec.formWidth).padding(.top, s.userEditable ? 0 : 40)
                    if let e = s.error { Text(e).font(Theme.small).foregroundStyle(Theme.error).multilineTextAlignment(.leading).frame(width: Spec.formWidth, alignment: .leading).padding(.top, SwiftlyTokens.TV.Spacing.sm) }
                    button("Anmelden", primary: true, busy: s.working) { run.send(.signIn) }.padding(.top, SwiftlyTokens.TV.Spacing.tileGap)
                    if s.quickConnect { button("Quick Connect") { run.send(.useQuickConnect) }.padding(.top, SwiftlyTokens.TV.Spacing.sm) }
                }
                if panel { quickConnectPanel }
            }
        case .code:
            // No control on this page: a focusable spot keeps Back (`onExitCommand`) reachable.
            if !(s.code?.gaveUp ?? false) { Color.clear.frame(width: 1, height: 1).focusable().focused($focused, equals: "page") }
            if let c = s.code {
                SwiftlyCode(Array(c.code ?? ""), slots: 6, split: 3, device: .tv).padding(.top, SwiftlyTokens.TV.Spacing.xl)
                ProgressView(value: c.fraction).tint(Theme.accent).frame(maxWidth: 600).padding(.top, SwiftlyTokens.TV.Spacing.lg)
                if c.gaveUp { button("Neuen Code holen", primary: true) { run.send(.useQuickConnect) }.padding(.top, SwiftlyTokens.TV.Spacing.xl) }
            }
        case .plexLink:
            if let l = s.plexLink { plexCode(l) }
            button("Neuen Code holen", primary: true, hug: true) { run.send(.plexOtherAccount) }.padding(.top, SwiftlyTokens.TV.Spacing.xl)
        case .plexProfiles:
            peopleRow(spacing: SwiftlyTokens.TV.Spacing.tileGap) {
                ForEach(s.profiles, id: \.rowKey) { p in avatar(p.name, lock: p.protected) { run.send(.plexPickProfile(id: p.id)) } }
            }
            .padding(.top, SwiftlyTokens.TV.Spacing.gridRow)
        case .plexPin:
            if let p = s.pin { pinEntry(p) }
        case .plexServers:
            if s.noPlexServer {
                problemCardView
                HStack(spacing: SwiftlyTokens.TV.Spacing.lg) {
                    button("Noch mal suchen", primary: true, hug: true) { run.send(.plexSearchAgain) }
                    quietLink("Anderes Plex-Konto") { run.send(.plexOtherAccount) }
                }
            } else {
                VStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                    ForEach(Array(s.servers.enumerated()), id: \.element.rowKey) { i, srv in
                        serverChoice(srv) { run.send(.plexTapServer(index: UInt32(i))) }
                            .disabled(!srv.connecting && s.servers.contains { $0.connecting })
                    }
                }
                .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            }
        case .plexFailed:
            problemCardView
            button("Erneut versuchen", primary: true) { run.send(.plexSearchAgain) }
        case .saveFailed:
            button("Erneut versuchen", primary: true) { run.send(.retry) }.padding(.top, SwiftlyTokens.TV.Spacing.xl)
        case .welcomeIn, .done:
            EmptyView()  // `helloBlock` is the whole page
        case .signInAgain:
            accountCard
            button("Anmelden", primary: true) { run.send(.continue) }.padding(.top, accountName.isEmpty ? SwiftlyTokens.TV.Spacing.xl : 0)
        }
    }

    /// The design's PIN page: four boxes (the next one to fill has the edge, a dot per digit) and, under them, one row of
    /// digit keys plus delete, so the boxes stay visible (the system keyboard would cover them). Every key goes to the
    /// core (`plexPinDigit` / `plexPinDelete`); the core checks the PIN at the fourth digit.
    private func pinEntry(_ p: SwiftlyCore.ProfilePinPart) -> some View {
        VStack(spacing: SwiftlyTokens.TV.Spacing.xl) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
                ForEach(0..<4, id: \.self) { i in
                    RoundedRectangle(cornerRadius: SwiftlyTVLook.cardCover, style: .continuous)
                        .fill(Theme.raised)
                        .overlay(RoundedRectangle(cornerRadius: SwiftlyTVLook.cardCover, style: .continuous)
                            .inset(by: 2).stroke(Theme.font, lineWidth: i == Int(p.filled) && !p.checking ? 4 : 0))
                        .overlay(Circle().fill(Theme.font).frame(width: 28, height: 28).opacity(i < Int(p.filled) ? 1 : 0))
                        .frame(width: 120, height: 160)
                }
            }
            .modifier(PinShake(count: p.shake))
            // OK on the boxes opens the system number entry; the digits go to the core, which checks at the fourth.
            .overlay {
                PinNumberField(text: $pinText, disabled: p.checking)
                    .focused($focused, equals: "pin")
                    .opacity(0.011)
                    .accessibilityIdentifier("login-pin-input")
                    .accessibilityHidden(true)
            }
            .onChange(of: pinText) { _, new in
                let digits = String(new.filter(\.isNumber).prefix(4))
                if digits != new { pinText = digits; return }
                let have = Int(p.filled)
                if digits.count > have { for c in digits.dropFirst(have) { run.send(.plexPinDigit(digit: String(c))) } }
                else if digits.count < have { for _ in digits.count..<have { run.send(.plexPinDelete) } }
            }
            .onChange(of: p.filled) { _, now in if pinText.count != Int(now) { pinText = String(pinText.prefix(Int(now))) } }
            // After a wrong PIN the core keeps the cells full until the shake has played.
            .onChange(of: p.shake) { _, _ in
                Task { try? await Task.sleep(for: .milliseconds(450)); run.send(.plexPinSettled) }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text("PIN"))
            .accessibilityValue(Text("\(Int(p.filled)) von \(4)"))
            // The design's status line under the boxes keeps its 40 pt, so the page sits where the design has it.
            // The text is the core's (`hint`: wrong PIN, checking, or the idle "OK opens the digits" line).
            Group {
                if !p.hint.isEmpty {
                    Text(verbatim: p.hint).font(Theme.small)
                        .foregroundStyle(p.wrong || p.locked != nil ? Theme.error : Theme.fontQuiet)
                }
            }
            .frame(height: 40).padding(.top, -20)
        }
        .padding(.top, SwiftlyTokens.TV.Spacing.xl)
    }

    private func connect() {
        run.setHeaders(headers.headers)
        run.send(.connect)
    }

    /// The quiet teal link next to a primary button (design: "Adresse ändern").
    private func quietLink(_ title: LocalizedStringKey, _ action: @escaping () -> Void) -> some View {
        Button { picks[s.step] = "b:link"; action() } label: { Text(title) }
            .buttonStyle(TVQuietLinkStyle())
            .focused($focused, equals: "b:link")
    }

    private func button(_ title: LocalizedStringKey, primary: Bool = false, hug: Bool = false, busy: Bool = false, _ action: @escaping () -> Void) -> some View {
        Button { picks[s.step] = primary ? "primary" : "b:\(title)"; action() } label: { HStack(spacing: SwiftlyTokens.TV.Spacing.sm) { if busy { ProgressView().accessibilityHidden(true) }; Text(title) }.frame(minWidth: hug ? nil : (primary ? Spec.formWidth - 80 : 320)) }
            .buttonStyle(.tv())
            .focused($focused, equals: primary ? "primary" : "b:\(title)")
    }

    /// A round profile mark with the initial and the name under it (design: 120 pt, dimmed at rest). `nil` = "Andere Person".
    /// The people side by side, centred while they fit. More than fit scroll: without it the row ran over both edges, and the
    /// first people and "Andere Person" could not be seen (F-313).
    private func peopleRow<Row: View>(spacing: CGFloat, @ViewBuilder _ people: () -> Row) -> some View {
        let row = HStack(alignment: .top, spacing: spacing, content: people)
        // Room for the focused picture, which grows over its frame; the page keeps the place the row has without scrolling.
        let room = SwiftlyTokens.TV.Spacing.lg
        return ViewThatFits(in: .horizontal) {
            row
            ScrollView(.horizontal, showsIndicators: false) { row.padding(room) }
                .fixedSize(horizontal: false, vertical: true)
                .padding(-room)
        }
    }

    private func avatar(_ name: String?, lock: Bool, _ action: @escaping () -> Void) -> some View {
        let key = name ?? "other"
        return Button { picks[s.step] = key; action() } label: {
            VStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                ZStack(alignment: .topTrailing) {
                    if let name { ProfileCharacter(name: name, size: 120, withoutImage: true) }
                    else { Circle().fill(Theme.area).frame(width: 120, height: 120).overlay(Image(icon: "plus").font(.app(size: SwiftlyTokens.TV.Metrics.titleSize, weight: .medium))) }
                    if lock { Image(icon: "lock.fill").font(.app(size: 18, weight: .medium)).frame(width: 36, height: 36).background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerSmall)) }  // lint-components: allow tv lock glyph size pending (Design)
                }
                Text(name ?? String(localized: "Andere Person")).font(.app(size: SwiftlyTokens.TV.Metrics.capFont, weight: .medium)).foregroundStyle(Theme.fontQuiet)
                    .lineLimit(2).multilineTextAlignment(.center).frame(width: 160)
            }.frame(width: 160)
        }
        .buttonStyle(ProfilePickerStyle())
        .focused($focused, equals: key)
    }

    /// The code page: the QR code of the link for the phone in hand, beside it where to type the code, the code and the time left.
    private func plexCode(_ link: SwiftlyCore.LoginPlexLink) -> some View {
        HStack(alignment: .center, spacing: TVSpec.plexWaitingGap) {
            if let url = URL(string: link.url), let image = CodeHost.code(url) {
                Image(decorative: image, scale: 1).interpolation(.none).resizable()
                    .frame(width: TVSpec.plexQrSize, height: TVSpec.plexQrSize)
                    .padding(TVSpec.plexQrInset)
                    .background(SwiftlyTokens.Colors.baseWhite.color, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.button, style: .continuous))
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.md) {
                Text("Geh auf \("plex.tv/link") und gib diesen Code ein.").font(Theme.body).foregroundStyle(Theme.font)
                if let code = link.code { SwiftlyCode(Array(code), device: .tv) }
                Group {
                    if let left = link.secondsLeft { Text("Warte auf Plex · noch \(Int(left) / 60):\(String(format: "%02d", Int(left) % 60))") }
                    else { Text("Warte auf Plex") }
                }
                .font(Theme.small).monospacedDigit().foregroundStyle(Theme.fontVeryQuiet)
            }
            .multilineTextAlignment(.leading)
        }
        .padding(.top, SwiftlyTokens.TV.Spacing.xl)
    }

    /// A Plex server: while it is tried a spinner and "Verbinden…", after a try without an answer the sentence that says so.
    private func serverChoice(_ srv: SwiftlyCore.LoginPlexServer, _ action: @escaping () -> Void) -> some View {
        Button { picks[s.step] = srv.name; action() } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Image(icon: "server.rack").font(.app(size: SwiftlyTokens.TV.Metrics.body, weight: .medium))
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.guideCellGap) {
                    Text(srv.name).lineLimit(1)
                    if srv.unreachable { srv.rowLine.font(Theme.small).tvRowInk(Theme.error) }
                    else { srv.rowLine.font(Theme.small).opacity(0.7) }
                }
                Spacer(minLength: 0)
                if srv.connecting { ProgressView().tvRowInk(Theme.font).accessibilityHidden(true) }
            }
            // Two lines are taller than the row's least height, so the row needs its own room above and below.
            .padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
        }
        .buttonStyle(SwiftlyRowTVStyle(.settings(inset: SettingsLook.groupInset)))
        .environment(\.settingsLook, true)
        .focused($focused, equals: srv.name)
    }

    private func row(_ title: String, _ under: String, _ icon: String, _ action: @escaping () -> Void) -> some View {
        Button { picks[s.step] = title; action() } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Image(icon: icon).font(.app(size: SwiftlyTokens.TV.Metrics.body, weight: .medium))
                Text(title)
                if !under.isEmpty { Text(under).font(Theme.small).opacity(0.7) }
                Spacer(minLength: 0)
            }
        }
        .buttonStyle(SwiftlyRowTVStyle(.settings(inset: SettingsLook.groupInset)))
        .environment(\.settingsLook, true)
        .focused($focused, equals: title)
    }
}

/// The wordmark of a kind inside its tile, at the design's sizes (Jellyfin 92, Plex 70, Emby 76; originals from the brands' kits).
struct TVKindWordmark: View {
    let kind: SwiftlyCore.ServerKind
    var body: some View {
        switch kind {
        case .swiftly: Image("EngineTileMark").resizable().scaledToFit().frame(height: 92)
        case .jellyfin: Image("BrandJellyfin").resizable().scaledToFit().frame(height: 92)
        case .plex: Image("BrandPlex").resizable().scaledToFit().frame(height: 70)
        case .emby:
            Image("BrandEmbyWord").resizable().scaledToFit().frame(height: 76)
        }
    }
}

/// The dark plate with a kind's mark on a found-server row.
struct TVKindPlate: View {
    let kind: SwiftlyCore.ServerKind
    var size: CGFloat = 96
    /// The mark alone, no plate behind it (the server chip above the sign-in pages).
    var bare = false
    var body: some View {
        Group {
            switch kind {
            case .jellyfin, .swiftly: Image("BrandJellyfinIcon").resizable().scaledToFit().frame(height: size * 0.62)
            case .plex: Image("BrandPlex").resizable().scaledToFit().frame(width: size * 0.7)
            case .emby: Image("BrandEmby").resizable().scaledToFit().frame(height: size * 0.62)
            }
        }
        .frame(width: size, height: size)
        .background { if !bare { RoundedRectangle(cornerRadius: SwiftlyTVLook.cardCover, style: .continuous).fill(Mark.markArea) } }
        .accessibilityHidden(true)
    }
}

private extension SwiftlyCore.ServerKind {
    /// The product name, never translated; Plex and Emby carry "(Beta)" as everywhere else (`ServerKind.shownName`).
    var tvName: String { switch self { case .jellyfin, .swiftly: "Jellyfin"; case .plex: "Plex (Beta)"; case .emby: "Emby (Beta)" } }
}


/// A quiet text button in the accent colour; focus gives it the same white surface as the other buttons.
struct TVQuietLinkStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    func makeBody(configuration: Configuration) -> some View { Inner(configuration: configuration) }
    private struct Inner: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focus
        var body: some View {
            configuration.label
                .font(Theme.button).lineLimit(1)
                .foregroundStyle(focus ? Theme.reason : Theme.accent)
                .padding(.horizontal, SwiftlyTokens.TV.Spacing.titleGap).frame(height: Theme.buttonHeight)
                .background(focus ? Theme.focusWhite : Color.clear, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.button, style: .continuous))
                .scaleEffect(configuration.isPressed ? 0.97 : (focus ? Theme.focusPillMagnifier : 1))
                .animation(Theme.reveal, value: focus)
        }
    }
}

/// The wrong-PIN shake of the boxes: a short side-to-side wobble each time the core's shake counter grows.
private struct PinShake: ViewModifier {
    let count: UInt32
    @State private var phase: CGFloat = 0
    func body(content: Content) -> some View {
        content.offset(x: Theme.motionReduced ? 0 : sin(phase * .pi * 6) * 14 * (1 - phase))
            .onChange(of: count) { _, _ in
                phase = 0
                withAnimation(SwiftlyMotion.standard) { phase = 1 }
            }
    }
}

/// The PIN's invisible input: a UIKit text field with the number pad (SwiftUI's `keyboardType` does not exist on tvOS), so OK on the
/// boxes opens the digit entry instead of the full keyboard.
private struct PinNumberField: UIViewRepresentable {
    @Binding var text: String
    var disabled: Bool

    func makeUIView(context: Context) -> UITextField {
        let f = UITextField()
        f.keyboardType = .numberPad
        f.textContentType = .oneTimeCode
        f.textColor = .clear
        f.tintColor = .clear
        f.delegate = context.coordinator
        f.addTarget(context.coordinator, action: #selector(Coordinator.changed(_:)), for: .editingChanged)
        return f
    }

    func updateUIView(_ f: UITextField, context: Context) {
        context.coordinator.parent = self
        if f.text != text { f.text = text }
        f.isEnabled = !disabled
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UITextFieldDelegate {
        var parent: PinNumberField
        init(_ p: PinNumberField) { parent = p }
        @objc func changed(_ f: UITextField) {
            parent.text = f.text ?? ""
            // The fourth digit closes the entry, so the boxes (checking, shake, wrong-PIN line) are visible and not behind the keys.
            if (f.text ?? "").count >= 4 { f.resignFirstResponder() }
        }
    }
}

extension AppParts {
    /// The server kind's own wordmark, no capsule behind it (original brand files, never redrawn).
    static func tvBrandPill(kind: SwiftlyCore.ServerKind) -> some View {
        let asset: String = { switch kind { case .jellyfin, .swiftly: "BrandJellyfin"; case .plex: "BrandPlex"; case .emby: "BrandEmbyWord" } }()
        let height: CGFloat = { switch kind { case .jellyfin, .swiftly: 52; case .plex: 40; case .emby: 36 } }()
        return Image(asset).resizable().scaledToFit().frame(height: height)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: { switch kind { case .jellyfin, .swiftly: "Jellyfin"; case .plex: "Plex"; case .emby: "Emby" } }()))
            .appParts()
    }

    /// The server chip above "Wer schaut?" and the password: the kind's mark on a round plate, then the server's name; no capsule around them.
    static func tvServerChip(kind: SwiftlyCore.ServerKind, text: String) -> some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
            TVKindPlate(kind: kind, size: 48, bare: true)
            Text(text).font(.app(size: SwiftlyTokens.TV.Metrics.tileFont, weight: .medium)).foregroundStyle(Theme.font).lineLimit(2)
        }
        .appParts()
    }
}
