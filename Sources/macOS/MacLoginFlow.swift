import SwiftlyDesign
import AppKit
import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// **The Mac sign-in, drawn from the core's `LoginFlowState`** (the same `LoginFlowModel` the iPhone and Apple TV use; the host
/// is the shared `LoginFlowRun`). One `switch` over the core's step, no flags of its own. The column is 420 wide: centred at
/// first start (top gap 14 % of the height, at least 58), at the left edge when it opens from the profile. Return runs the main
/// button, Escape goes one step back (`.back`), the arrow on top does the same. Plex and Emby still sign in through their own
/// pages, like on the iPhone (`otherKind`).
struct MacLoginFlowView: View {
    @State private var run: LoginFlowRun
    private let close: () -> Void
    private let otherKind: (JellyfinKit.ServerKind) -> Void
    private let centered: Bool
    /// Tells the host which step shows, so a footer (accounts that need a new sign-in) sits on the first page only.
    private let stepChanged: (SwiftlyCore.LoginFlowStep) -> Void
    @State private var address = ""
    @State private var user = ""
    @State private var password = ""
    @State private var shakes: CGFloat = 0
    /// The server card of the last page that had one (the core clears it after "found"); the code page's pill names that server.
    @State private var seenCard: SwiftlyCore.ServerCardInfo?
    #if DEBUG
    /// `-SwiftlyProofHeaders`: "Erweitert" starts open with one row, for the proof shot.
    @State private var headers: [HeaderRow] = ProcessInfo.processInfo.arguments.contains("-SwiftlyProofHeaders") ? [HeaderRow()] : []
    #else
    @State private var headers: [HeaderRow] = []
    #endif
    @FocusState private var focus: Field?
    @Environment(\.unreadableSignIn) private var unreadableSignIn

    private enum Field { case address, user, password }

    init(model: AppModel, entry: SwiftlyCore.LoginFlowEntry, centered: Bool = false, close: @escaping () -> Void = {},
         otherKind: @escaping (JellyfinKit.ServerKind) -> Void = { _ in },
         stepChanged: @escaping (SwiftlyCore.LoginFlowStep) -> Void = { _ in }) {
        self.otherKind = otherKind
        self.stepChanged = stepChanged
        self.centered = centered
        let r = LoginFlowRun(app: model, entry: entry)
        r.finished = close
        _run = State(initialValue: r)
        self.close = close
    }

    private var s: SwiftlyCore.LoginFlowState { run.state }
    /// Unreachable and certificate: the cause sits inside the problem card (design), not under the title.
    private var isCodePage: Bool { s.step == .code && s.code.map { !$0.gaveUp } == true }
    /// On the code page the hint comes from `state.code` (the page's own line repeats it).
    private var headerLine: String? { isCodePage ? s.code?.hint : s.line }
    private var cardHoldsCause: Bool { s.step == .unreachable || s.step == .certificate }
    private var canGoBack: Bool { ![.welcomeIn, .done, .saveFailed].contains(s.step) && (s.step != .welcome || s.entry != .firstRun) }

    var body: some View {
        GeometryReader { geo in
            ScrollView {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.lg) {
                    Group {
                        if canGoBack {
                            Button { leave() } label: { Image(icon: "chevron.left", size: 18) }
                                .buttonStyle(Theme.PressButton()).foregroundStyle(Theme.font)
                                .frame(width: 32, height: 32)
                                .accessibilityLabel(Text("Zurück"))
                                .accessibilityIdentifier("login-back")
                        } else {
                            Color.clear.frame(width: 32, height: 32)
                        }
                    }
                    // Quick Connect code page: the brand pill above a centred title and hint (design), the code page itself repeats nothing.
                    if isCodePage, let kind = s.kind ?? seenCard?.kind { AppParts.kindPill(kind: kind, name: seenCard?.name).frame(maxWidth: .infinity) }
                    Text(s.title).font(Theme.titleLarge).tracking(Theme.lockTitle).foregroundStyle(Theme.font)
                        .multilineTextAlignment(isCodePage ? .center : .leading).frame(maxWidth: .infinity, alignment: isCodePage ? .center : .leading)
                        .accessibilityAddTraits(.isHeader).accessibilityIdentifier("login-title")
                    // The core's line, the account the step belongs to (Plex) and the small print; the shell only draws them.
                    if let line = headerLine, !line.isEmpty, !cardHoldsCause {
                        Text(verbatim: line).font(Theme.secondLine).foregroundStyle(Theme.fontQuiet)
                            .multilineTextAlignment(isCodePage ? .center : .leading).frame(maxWidth: .infinity, alignment: isCodePage ? .center : .leading)
                            .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("login-line")
                    }
                    if let account = s.account, !account.isEmpty {
                        Text(verbatim: account).font(Theme.small).fontWeight(.semibold).foregroundStyle(Theme.fontQuiet)
                            .accessibilityIdentifier("login-account")
                    }
                    page.id(s.step)
                        .transition(Theme.motionReduced ? .opacity : .opacity.combined(with: .offset(y: 12)))
                    if let note = s.note, !note.isEmpty, !cardHoldsCause, !isCodePage {
                        Text(verbatim: note).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                            .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("login-note")
                    }
                    if s.bannerOffline {
                        Text("Kein Netz").font(Theme.small).foregroundStyle(Theme.fontQuiet)
                    }
                }
                .frame(width: Theme.formWidth, alignment: .leading)
                .overlay(alignment: .topLeading) { sidePanel }
                .frame(maxWidth: .infinity, alignment: centered ? .center : .leading)
                // Centred column: slide left by half the panel so column and panel sit centred together.
                .offset(x: centered && showsSidePanel ? -(Self.sideWidth + Self.sideGap) / 2 : 0)
                .padding(.horizontal, centered ? 0 : Theme.edgeSpacing)
                .padding(.top, centered ? max(58, geo.size.height * 0.14) : Theme.contentTop)
                .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.never)
        }
        .animation(.easeOut(duration: Theme.motionReduced ? 0.14 : 0.18), value: s.step)
        // Design `.glow.bright`: an accent wash from the top edge behind the code page.
        .background(alignment: .top) {
            if isCodePage {
                GeometryReader { geo in
                    RadialGradient(colors: [Theme.accent, Theme.accent.opacity(0.62), Theme.accent.opacity(0.22), .clear],
                                   center: .top, startRadius: 0, endRadius: 210)
                        .scaleEffect(x: max(1, geo.size.width * 0.75 / 210), y: 1, anchor: .top)
                }
                .frame(height: 210).opacity(0.32).allowsHitTesting(false).transition(.opacity)
            }
        }
        .background {
            // Plain: the Mac's default button draws a small grey bezel even around an empty label (a bar in the middle of the page).
            Button(action: leave) { Color.clear.frame(width: 0, height: 0) }
                .buttonStyle(.plain)
                .keyboardShortcut(.cancelAction).accessibilityHidden(true)
        }
        .onChange(of: s.serverCard?.id) { _, _ in if let c = s.serverCard { seenCard = c } }
        .onChange(of: s.step) { _, step in
            stepChanged(step)
            if step == .found { Task { try? await Task.sleep(for: .milliseconds(700)); run.send(.foundShown) } }
            if step == .welcomeIn { Task { try? await Task.sleep(for: .milliseconds(1200)); run.send(.shown) } }
            switch step {
            case .address: focus = .address
            case .password: focus = s.userEditable ? .user : .password
            default: break
            }
        }
        // No side panel: the design shows Quick Connect as a button under the people and the code on its own page.
        .onChange(of: s.shake) { _, _ in withAnimation(Theme.motionReduced ? nil : .linear(duration: SwiftlyTokens.Motion.shake.response)) { shakes += 1 } }
        .accessibilityIdentifier("login-flow")
        #if DEBUG
        .task { run.begin() }
        .task { Task { @MainActor in await proofScript() } }
        #endif
    }

    #if DEBUG
    /// `-SwiftlyProofLogin "<url>|<user>|<wrong password>|<password>"` (with `-SwiftlyLiveSnapshot <dir>`): types for the run (no input
    /// rights needed), through the same intents the fields send, and snapshots every page (`l1-welcome` ... `l6-home`).
    private func proofScript() async {
        let args = ProcessInfo.processInfo.arguments
        guard let i = args.firstIndex(of: "-SwiftlyProofLogin"), args.indices.contains(i + 1) else { return }
        let p = args[i + 1].split(separator: "|", omittingEmptySubsequences: false).map(String.init)
        guard p.count == 4 else { return }
        func until(_ step: SwiftlyCore.LoginFlowStep) async { for _ in 0..<60 where s.step != step { try? await Task.sleep(for: .milliseconds(250)) } }
        try? await Task.sleep(for: .seconds(2)); LiveRun.snapshot("l1-welcome")
        run.send(.pickKind(kind: .jellyfin)); await until(.address); try? await Task.sleep(for: .milliseconds(600))
        address = p[0]; run.send(.editAddress(text: p[0])); try? await Task.sleep(for: .milliseconds(400)); LiveRun.snapshot("l2-address")
        run.send(.connect)
        // A server with public users lists them first (`.who`): that page is part of the walk, then "Anderer Benutzer" leads to the form.
        for _ in 0..<60 where ![.password, .who, .insecure, .unreachable, .certificate].contains(s.step) { try? await Task.sleep(for: .milliseconds(250)) }
        try? await Task.sleep(for: .milliseconds(600))
        if s.step == .unreachable || s.step == .certificate { LiveRun.snapshot("l2e-problem-\(s.step)"); return }
        if s.step == .insecure { LiveRun.snapshot("l2c-http-question"); run.send(.answer(allow: true)); for _ in 0..<60 where s.step != .password && s.step != .who { try? await Task.sleep(for: .milliseconds(250)) } }
        if s.step == .who { LiveRun.snapshot("l2b-who"); run.send(.otherUser); await until(.password); try? await Task.sleep(for: .milliseconds(600)) }
        if s.userEditable { user = p[1]; run.send(.editUser(text: p[1])) }
        password = p[2]; run.send(.editPassword(text: p[2])); try? await Task.sleep(for: .milliseconds(400)); LiveRun.snapshot("l3-password")
        run.send(.signIn); try? await Task.sleep(for: .seconds(3)); LiveRun.snapshot("l4-wrong-password")
        run.send(.useQuickConnect); try? await Task.sleep(for: .seconds(2)); LiveRun.snapshot("l4b-quick-connect")
        run.send(.back); await until(.password); try? await Task.sleep(for: .milliseconds(500))
        password = p[3]; run.send(.editPassword(text: p[3])); run.send(.signIn)
        await until(.welcomeIn); LiveRun.snapshot("l5-greeting")
        try? await Task.sleep(for: .seconds(5)); LiveRun.snapshot("l6-home")
    }
    #endif

    private func connect() { run.setHeaders(headers.headers); run.send(.connect) }

    /// Quick Connect beside "Wer schaut?" and the password: the code, the time left and one line what to do with it.
    private static let sideWidth: CGFloat = 220
    private static let sideGap: CGFloat = 32
    private var showsSidePanel: Bool { s.code.map { !$0.gaveUp } == true && (s.step == .who || s.step == .password) }

    @ViewBuilder private var sidePanel: some View {
        if showsSidePanel, let c = s.code {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                Text("Quick Connect").font(Theme.small).fontWeight(.semibold).foregroundStyle(Theme.fontQuiet)
                Text(verbatim: c.code ?? "").font(.swiftly(SwiftlyTokens.TypeScale.titlePerson)).monospacedDigit().foregroundStyle(Theme.font)
                    .textSelection(.enabled).accessibilityIdentifier("login-side-code")
                ProgressView(value: c.fraction).tint(Theme.accent)
                Text(verbatim: c.waitLine).font(Theme.small).monospacedDigit().foregroundStyle(Theme.fontQuiet)
                Text(verbatim: c.hint)
                    .font(Theme.small).foregroundStyle(Theme.fontQuiet).fixedSize(horizontal: false, vertical: true)
            }
            .padding(SwiftlyTokens.Spacing.lg).frame(width: Self.sideWidth, alignment: .leading)
            .background(Theme.groupsArea, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
            .offset(x: Theme.formWidth + Self.sideGap, y: 60)
            .transition(.opacity)
        }
    }

    private func leave() {
        if canGoBack { run.send(.back) } else if s.entry != .firstRun { close() }
    }

    @ViewBuilder private var page: some View {
        switch s.step {
        case .welcome:
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                MacKindPicker(purpose: .firstStart, pick: { kind in
                    if kind == .jellyfin || (kind == .plex && LoginPlexPinFixture.plexThroughCore) { run.send(.pickKind(kind: kind == .plex ? .plex : .jellyfin)) } else { otherKind(kind) }
                }, bare: true)
                ForEach(s.found, id: \.id) { card in
                    row(card.name, card.address, icon: "server.rack") { run.send(.pickFound(card: card)) }
                }
                ForEach(s.needsSignIn, id: \.address) { n in
                    row(n.user, n.address, icon: "person.crop.circle.badge.exclamationmark") {
                        run.send(.pickNeedsSignIn(user: n.user, address: n.address, kind: n.kind))
                    }
                }
                if let unreadableSignIn { UnreadableAccountsSection(signIn: unreadableSignIn) }
            }
        case .address:
            InputRow(text: $address, symbol: "globe", placeholder: String(localized: "Adresse"), completion: { connect() })
                .focused($focus, equals: .address)
                .onChange(of: address) { _, v in run.send(.editAddress(text: v)) }
                .onAppear { focus = .address }
            error
            MacAdvanced(rows: $headers, intro: s.headersIntro)
            main("Verbinden") { connect() }
        case .checking, .plexOpening, .plexLoading:
            HStack(spacing: SwiftlyTokens.Spacing.md) { ProgressView().controlSize(.small); Text("Moment…").foregroundStyle(Theme.fontQuiet) }
        case .found:
            if let card = s.serverCard { row(card.name, card.version ?? card.address, icon: "checkmark.circle") { run.send(.foundContinue) } }
        case .unreachable, .certificate:
            // The design's problem card: what was tried (address or certificate host) and the cause under it.
            SwiftlyStatusPage(card: s.step == .certificate ? "exclamationmark.triangle" : "wifi.exclamationmark",
                                head: s.certificateHost ?? (s.address.isEmpty ? s.user : s.address), text: s.line ?? s.error)
            main("Noch mal versuchen") { run.send(.retry) }
            // The design's text link in the accent colour.
            Button { run.send(.otherAddress) } label: {
                Text("Adresse ändern").font(.swiftly(SwiftlyTokens.TypeScale.labelLink)).foregroundStyle(Theme.accent).frame(maxWidth: .infinity, minHeight: 36)
            }.buttonStyle(Theme.PressButton())
        case .wrongKind:
            error
            main("Noch mal versuchen") { run.send(.retry) }
            secondary("Andere Adresse") { run.send(.otherAddress) }
            if s.step == .wrongKind { secondary("Weiter") { run.send(.switchKind) } }
        case .insecure:
            error
            // Two equal buttons; Return connects, Escape cancels.
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Button { run.send(.answer(allow: false)) } label: { Text("Abbrechen") }
                    .buttonStyle(.secondary()).keyboardShortcut(.cancelAction)
                Button { run.send(.answer(allow: true)) } label: { Text("Verbinden") }
                    .buttonStyle(.primary()).keyboardShortcut(.defaultAction)
            }
        case .who:
            // The people as round pictures (design desktop-login "Wer schaut?"), "Andere Person" as the last circle.
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: SwiftlyTokens.Spacing.lg, alignment: .top)], spacing: SwiftlyTokens.Spacing.page) {
                ForEach(s.publicUsers, id: \.id) { u in
                    Button { run.send(.pickUser(id: u.id)) } label: {
                        VStack(spacing: SwiftlyTokens.Spacing.sm) {
                            MacLoginAvatar(name: u.name, image: u.image)
                            Text(verbatim: u.name).font(.swiftly(SwiftlyTokens.TypeScale.labelChip)).foregroundStyle(Theme.font).lineLimit(2).multilineTextAlignment(.center)
                        }
                        .frame(maxWidth: .infinity).contentShape(Rectangle())
                    }.buttonStyle(Theme.PressButton())
                }
                Button { run.send(.otherUser) } label: {
                    VStack(spacing: SwiftlyTokens.Spacing.sm) {
                        Image(icon: "plus", size: 26).foregroundStyle(Theme.fontQuiet).frame(width: 88, height: 88)
                            .overlay(Circle().stroke(Theme.line, lineWidth: 1.5))
                        Text("Andere Person").font(.swiftly(SwiftlyTokens.TypeScale.labelChip)).foregroundStyle(Theme.fontQuiet).multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity).contentShape(Rectangle())
                }.buttonStyle(Theme.PressButton())
            }
            if s.kind != .plex, s.code == nil {
                Button { run.send(.useQuickConnect) } label: { Label { Text("Mit Quick Connect anmelden") } icon: { Image(icon: "tv", size: 14) } }
                    .buttonStyle(.secondary(accent: true)).padding(.top, SwiftlyTokens.Spacing.md)
            }
        case .password:
            if s.userEditable {
                InputRow(text: $user, symbol: "person", placeholder: String(localized: "Benutzername"), completion: { focus = .password })
                    .focused($focus, equals: .user)
                    .onChange(of: user) { _, v in run.send(.editUser(text: v)) }
            } else {
                Text(s.user).font(Theme.listTitle).foregroundStyle(Theme.font)
            }
            InputRow(text: $password, symbol: "lock", secret: true, placeholder: String(localized: "Passwort"),
                     completion: { run.send(.signIn) }, eye: true)
                .focused($focus, equals: .password)
                .modifier(MacShake(amount: shakes))
                .onChange(of: password) { _, v in run.send(.editPassword(text: v)) }
                .onAppear { focus = s.userEditable ? .user : .password }
            error
            main("Anmelden") { run.send(.signIn) }
            if s.code == nil { secondary("Quick Connect") { run.send(.useQuickConnect) } }
        case .code:
            if let c = s.code {
                if c.gaveUp {
                    main("Neuen Code holen") { run.send(.useQuickConnect) }
                } else {
                    // The design's code field: six cells, a ring that runs down with the code's lifetime, the wait line below, the copy button.
                    MacCodeRing(code: c.code, fraction: c.fraction, waitLine: c.waitLine).frame(maxWidth: .infinity).padding(.top, SwiftlyTokens.Spacing.sm)
                    Button { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(c.code ?? "", forType: .string) } label: {
                        Label { Text("Code kopieren") } icon: { Image(icon: "rectangle.on.rectangle", size: 14) }
                    }
                    .buttonStyle(.secondary()).keyboardShortcut("c").accessibilityIdentifier("login-copy-code")
                }
            }
            error
        case .plexLink:
            if let l = s.plexLink {
                // lint-components: allow desktop type role pending (Design)
                Text(l.code ?? "").font(.app(size: 44, weight: .bold)).foregroundStyle(Theme.font).textSelection(.enabled)
                Text(l.url).font(Theme.small).foregroundStyle(Theme.fontQuiet)
                Button("") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(l.code ?? "", forType: .string) }
                    .keyboardShortcut("c").frame(width: 0, height: 0).opacity(0).accessibilityHidden(true)
            }
        case .plexProfiles:
            ForEach(s.profiles, id: \.id) { p in row(p.name, "", icon: p.protected ? "lock" : "person.crop.circle") { run.send(.plexPickProfile(id: p.id)) } }
        case .plexPin:
            if let p = s.pin { MacPinEntry(pin: p, digit: { run.send(.plexPinDigit(digit: $0)) }, delete: { run.send(.plexPinDelete) }, settled: { run.send(.plexPinSettled) }) }
            error
        case .plexServers:
            ForEach(Array(s.servers.enumerated()), id: \.element.id) { i, srv in row(srv.name, srv.sharedBy ?? "", icon: "server.rack") { run.send(.plexTapServer(index: UInt32(i))) } }
        case .plexFailed:
            error
            main("Noch mal versuchen") { run.send(.plexSearchAgain) }
        case .saveFailed:
            error
            main("Noch mal versuchen") { run.send(.retry) }
        case .welcomeIn, .done:
            ProgressView().controlSize(.small)
        case .signInAgain:
            main("Anmelden") { run.send(.continue) }
        }
    }

    @ViewBuilder private var error: some View {
        if let e = s.error { Text(e).font(Theme.secondLine).foregroundStyle(Theme.warning).fixedSize(horizontal: false, vertical: true) }
    }

    /// The main button: directly under the field, Return runs it.
    private func main(_ title: LocalizedStringKey, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(title) }
            .buttonStyle(.primary()).keyboardShortcut(.defaultAction)
    }

    private func secondary(_ title: LocalizedStringKey, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(title) }.buttonStyle(.secondary(area: .clear))
    }

    private func row(_ title: String, _ under: String, icon: String, _ action: @escaping () -> Void) -> some View {
        MacLoginRow(title: title, under: under, icon: icon, action: action)
    }
}

/// A person, a found server: icon, name, a quiet line; hover raises the surface like every Mac row.
/// The round person: the picture when there is one, else the first letter.
private struct MacLoginAvatar: View {
    let name: String
    var image: String?
    var body: some View {
        ZStack {
            Circle().fill(Theme.raised)
            Text(String(name.trimmingCharacters(in: .whitespaces).prefix(1)).uppercased())
                // lint-components: allow desktop type role pending (Design)
                .font(.app(size: 37, weight: .semibold)).foregroundStyle(Theme.fontQuiet)
            if let image, let url = URL(string: image) {
                AsyncImage(url: url) { phase in if let i = phase.image { i.resizable().scaledToFill() } }.clipShape(Circle())
            }
        }
        .frame(width: 88, height: 88).accessibilityHidden(true)
    }
}

// lint-components: allow own hover/press visual, no package part mode yet (see report)
private struct MacLoginRow: View {
    let title: String
    let under: String
    let icon: String
    let action: () -> Void
    @State private var hovers = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Image(icon: icon, size: 20).foregroundStyle(Theme.fontQuiet).frame(width: 26)
                VStack(alignment: .leading, spacing: 0) {
                    Text(title).font(Theme.listTitle).foregroundStyle(Theme.font)
                    if !under.isEmpty { Text(under).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet) }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Theme.rowPadH).padding(.vertical, Theme.rowPadV)
            .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
            .background(hovers ? Theme.hoverArea : Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .onHover { hovers = $0 }
    }
}

/// The wrong-password shake (the core bumps `shake`; the shell animates it).
private struct MacShake: GeometryEffect {
    var amount: CGFloat
    var animatableData: CGFloat { get { amount } set { amount = newValue } }
    func effectValue(size: CGSize) -> ProjectionTransform {
        ProjectionTransform(CGAffineTransform(translationX: 8 * sin(amount * .pi * 4), y: 0))
    }
}

/// Quick Connect code (design): six single cells, 3 + 3, a ring that runs down with the code's lifetime, the wait line below.
/// The PIN step: four cells that stay visible; digits and Backspace typed on the page go to the core, which checks the PIN at
/// the fourth digit and reports `filled` / `shake` back.
private struct MacPinEntry: View {
    let pin: SwiftlyCore.ProfilePinPart
    let digit: (String) -> Void
    let delete: () -> Void
    /// Sent when the shake has played, so the core clears the cells.
    let settled: () -> Void
    @FocusState private var focused: Bool
    @State private var shakes: CGFloat = 0

    var body: some View {
        let filled = Int(pin.filled)
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            ForEach(0..<4, id: \.self) { i in
                RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous).fill(Theme.area)
                    .overlay(RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous)
                        .stroke(Theme.font, lineWidth: i == min(filled, 3) && !pin.checking ? 2 : 0))
                    .overlay(Circle().fill(Theme.font).frame(width: 14, height: 14).opacity(i < filled ? 1 : 0))
                    .frame(width: 56, height: 64)
            }
        }
        .modifier(MacShake(amount: shakes))
        .onChange(of: pin.shake) { _, _ in withAnimation(Theme.motionReduced ? nil : .linear(duration: SwiftlyTokens.Motion.shake.response)) { shakes += 1 }
            Task { try? await Task.sleep(for: .milliseconds(450)); settled() } }
        .focusable().focused($focused).focusEffectDisabled()
        .onAppear { focused = true }
        .onKeyPress(phases: .down) { press in
            guard !pin.checking else { return .handled }
            if press.key == .delete || press.key == .deleteForward { delete(); return .handled }
            if press.modifiers.isDisjoint(with: [.command, .control]), press.characters.count == 1, let c = press.characters.first, c.isASCII, c.isNumber {
                digit(String(c)); return .handled
            }
            return .ignored
        }
        .accessibilityElement(children: .ignore)
        .accessibilityIdentifier("login-pin-input")
        .accessibilityLabel(Text("PIN"))
        .accessibilityValue(Text("\(filled) von 4"))
    }
}

private struct MacCodeRing: View {
    let code: String?
    let fraction: Double
    let waitLine: String
    @State private var breathing = false

    var body: some View {
        let chars = Array(code ?? "")
        VStack(spacing: SwiftlyTokens.Spacing.page) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                ForEach(0..<6, id: \.self) { i in
                    if i == 3 { Color.clear.frame(width: 6) }
                    Text(i < chars.count ? String(chars[i]) : " ")
                        // lint-components: allow desktop type role pending (Design)
                        .font(.app(size: 28, weight: .semibold)).monospacedDigit().foregroundStyle(Theme.font)
                        .frame(width: 44, height: 56)
                        .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous))
                }
            }
            .padding(SwiftlyTokens.Spacing.md)
            .background {
                ZStack {
                    RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous).stroke(Theme.line, lineWidth: 2)
                    RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous)
                        .trim(from: 0, to: max(0, min(1, fraction)))
                        .stroke(Theme.accent, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                        .animation(Theme.motionReduced ? nil : Theme.tokenStandard, value: fraction)
                }
            }
            .fixedSize()
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: chars.map(String.init).joined(separator: " ")))
            .accessibilityIdentifier("login-code")
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Circle().fill(Theme.accent).frame(width: 8, height: 8).opacity(breathing ? 0.45 : 1)
                    .accessibilityHidden(true)
                Text(verbatim: waitLine).font(Theme.small).monospacedDigit().foregroundStyle(Theme.fontQuiet)
            }
            .onAppear { guard !Theme.motionReduced else { return }
                withAnimation(.easeInOut(duration: SwiftlyTokens.Motion.skeleton.response).repeatForever(autoreverses: true)) { breathing = true } }
        }
        .frame(maxWidth: .infinity)
    }
}

extension AppParts {
    /// The server's mark on a round plate in a capsule, then the server's name, above the code page title.
    static func kindPill(kind: SwiftlyCore.ServerKind, name: String?) -> some View {
        SwiftlyBadge(.plate, device: .mac, markLeading: true) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Group {
                    switch kind {
                    case .jellyfin, .swiftly: Image("BrandJellyfinIcon").resizable().scaledToFit().frame(height: 14)
                    case .plex: Image("BrandPlex").resizable().scaledToFit().frame(width: 17)
                    case .emby: Image("BrandEmby").resizable().scaledToFit().frame(height: 14)
                    }
                }
                .frame(width: 24, height: 24).background(Mark.markArea, in: Circle())
                Text(verbatim: name?.isEmpty == false ? name! : (kind == .jellyfin ? "Jellyfin" : kind == .plex ? "Plex" : "Emby"))
                    .font(.swiftly(SwiftlyTokens.TypeScale.labelTile)).foregroundStyle(Theme.font).lineLimit(1)
            }
        }
        .accessibilityElement(children: .ignore)
        .appParts()
    }
}
