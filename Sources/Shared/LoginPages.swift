import JellyfinKit
import SwiftUI
#if canImport(SwiftlyCore)
import SwiftlyCore
import SwiftlyDesign

// **The sign-in pages, one view per step.** `LoginFlowView` owns the core's run and only routes; every page here draws
// one step from `LoginFlowState`: the top glow, one big thing (the server card, the code, the avatars), one short line
// and the button pinned at the bottom. Texts for titles and errors come from the core; the shell labels its buttons.

typealias LoginSend = (SwiftlyCore.LoginFlowIntent) -> Void

// MARK: - Chrome

/// What the flow tells every page about where it sits: the title of the settings subpage it is (`nil` on the first start,
/// where it is the whole screen) and the way out of the flow (the arrow of its first page).
struct LoginChrome: Sendable {
    var title: String?
    var leave: (@Sendable () -> Void)?
}

private struct LoginChromeKey: EnvironmentKey { static let defaultValue = LoginChrome() }

extension EnvironmentValues {
    var loginChrome: LoginChrome {
        get { self[LoginChromeKey.self] }
        set { self[LoginChromeKey.self] = newValue }
    }
}

/// The headline block. The subpage header already says "Server hinzufügen": the headline would only repeat it.
struct LoginTitle: View {
    let text: String
    var line: String?
    /// The small print under the line (core `note`) and the Plex account the step belongs to (core `account`).
    var note: String?
    var account: String?
    /// The name under the big avatar stays under it in the middle.
    var centred = false
    @Environment(\.loginChrome) private var chrome
    @Environment(\.loginFormCentred) private var formCentred
    var body: some View {
        SwiftlyLoginTitle(title: text == chrome.title ? nil : text, line: line, account: account, note: note, look: .app,
                          leading: false)  //  „Welchen Server hast du?“ … linksbündig … muss gefixt werden: every step centred
    }
}

private struct LoginFormCentredKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    /// Set by `Subpage(form:centered:)`: a page built around a centred picture (code, hello) keeps its texts in the middle.
    var loginFormCentred: Bool {
        get { self[LoginFormCentredKey.self] }
        set { self[LoginFormCentredKey.self] = newValue }
    }
}

/// Spacing of the pages, all from the design's spacing tokens.
private enum Gap {
    static let title = SwiftlyTokens.Spacing.blockGap
    static let block = SwiftlyTokens.Spacing.cardGap
    static let small = SwiftlyTokens.Spacing.sm
    static let big = SwiftlyTokens.Spacing.xl
    static let field = SwiftlyTokens.Spacing.md
}

/// One image slot at the top of every sign-in page: the avatar, the app mark or the server pill sits in it,
/// and a page without an image leaves it empty, so the title stands at the same height on every page.
private struct LoginSlot<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        // `Color.clear` carries the size: a frame on an empty `content` (no kind known) collapses to nothing.
        Color.clear.frame(maxWidth: .infinity).frame(height: 112).overlay { content }
    }
}

// MARK: - Server kinds

extension SwiftlyCore.ServerKind {
    /// The asset of the kind's logo (Swiftly's is the approved Engine mark).
    var brand: String { switch self { case .jellyfin: "BrandJellyfin"; case .plex: "BrandPlex"; case .emby: "BrandEmby"; case .swiftly: "BrandSwiftly" } }
    var name: String { switch self { case .jellyfin: "Jellyfin"; case .plex: "Plex"; case .emby: "Emby"; case .swiftly: "Swiftly" } }
    var pillHeight: CGFloat { switch self { case .jellyfin: 26; case .plex: 20; case .emby: 18; case .swiftly: 26 } }
}

extension SwiftlyCore.ServerKind {
    /// The brand's mark as the card and the pill show it.
    @MainActor var mark: SwiftlyServerMark {
        SwiftlyServerMark(logo: Image(brand), height: pillHeight, word: self == .emby ? Text(verbatim: name) : nil, look: .app)
    }
}

/// **The server card** of a step: the kind's mark, what is known about the server, one dot with a word.
@MainActor
private func serverCard(kind: SwiftlyCore.ServerKind, info: SwiftlyCore.ServerCardInfo?, address: String) -> some View {
    let place = info.map { $0.reachedLocal ? String(localized: "im WLAN") : String(localized: "über das Internet") }
    let host = [address.isEmpty ? nil : address, info?.version, place].compactMap { $0 }.joined(separator: " · ")
    let status: SwiftlyServerCardStatus? = info.flatMap {
        if $0.insecureBadge { return SwiftlyServerCardStatus(Text("Nicht verschlüsselt"), tone: .warning) }
        return $0.https ? SwiftlyServerCardStatus(Text("Verschlüsselt")) : nil
    }
    return SwiftlyServerCard(mark: kind.mark, name: info.map { Text(verbatim: $0.name) }, host: Text(verbatim: host),
                             status: status, look: .app)
}

/// The two inputs of the sign-in: the package field in the app's typeface, icons and words.
@MainActor
private func loginField(_ text: Binding<String>, icon: String, placeholder: LocalizedStringKey, kind: SwiftlyField.Kind = .plain,
                        secret: Bool = false, address: Bool = false, focus: Int = 0, onSubmit: @escaping () -> Void = {}) -> some View {
    SwiftlyField(text: text, icon: Image(icon: icon, size: 17), placeholder: Text(placeholder), secret: secret,
                 eye: Image(icon: "eye", size: 17), eyeOff: Image(icon: "eye.slash", size: 17),
                 showLabel: Text("Passwort zeigen"), hideLabel: Text("Passwort verbergen"),
                 kind: kind, address: address, focusRequest: focus, onSubmit: onSubmit)
        .environment(\.swiftlyTypeface, .app)
}

/// The three buttons of a step, each in the one button family.
private struct LoginDock {
    @MainActor static func primary(_ title: LocalizedStringKey, busy: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(title) }.buttonStyle(.primary(loading: busy))
    }
    @MainActor static func quiet(_ title: LocalizedStringKey, accent: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(title) }.buttonStyle(.quietLink(accent: accent)).frame(maxWidth: .infinity)
    }
}

/// The Quick Connect code: its cells, the wait line below.
private struct LoginCodeBlock: View {
    let code: SwiftlyCore.CodeWaitPart
    var body: some View {
        VStack(spacing: Gap.title) {
            SwiftlyCode(Array(code.code ?? ""), slots: 6, split: 3, device: .current, look: .app)
                .accessibilityIdentifier("login-code")
                .alignmentGuide(.loginMiddle) { $0[VerticalAlignment.center] }
            SwiftlyLoginText(code.waitLine, role: .hint, look: .app)
        }
        .frame(maxWidth: .infinity)
    }
}

// MARK: - Pages

/// First start / "Server hinzufügen": which server. Servers found on the network come first, then the kinds as a 2×2 grid.
struct LoginWelcomePage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend
    var showsIcon = true
    @Environment(\.loginChrome) private var chrome
    @Environment(\.unreadableSignIn) private var unreadableSignIn
    #if os(iOS)
    @Environment(\.wide) private var wide
    #endif

    private var hasFound: Bool { !s.found.isEmpty }

    private func foundSubtitle(_ card: SwiftlyCore.ServerCardInfo) -> String {
        [card.kind.name, card.version].compactMap { $0 }.joined(separator: " ")
    }

    @ViewBuilder private var foundRows: some View {
        if !s.found.isEmpty {
            SettingGroup(title: "Im WLAN gefunden") {
                ForEach(s.found, id: \.rowKey) { card in
                    SwiftlyRow(.navigation, symbol: "server.rack", name: card.name, under: Text(verbatim: foundSubtitle(card)),
                               action: { send(.pickFound(card: card)) })
                }
            }
        }
    }

    /// One tile of the grid: the kind's own logo at the tile's mark height (the pill's height scaled up, so the brands
    /// keep their weight against each other). Swiftly and Emby ship a mark alone, so their name stands under it; the
    /// Jellyfin and Plex files are wordmarks and say the name themselves. Tapping does what the kind's row did.
    private func kindChoice(_ kind: SwiftlyCore.ServerKind, label: Text? = nil) -> SwiftlyKindChoice {
        // **Engine tile K3 "Ruhig"** (MARKE-FINAL.md §5): the bare Engine mark in its own colour and wordmark D
        // "swiftly / engıne", one drawing. The image is 42 pt high so the mark itself fills the 36 pt mark box like the
        // neighbours' logos; it never takes the look's colour.
        if kind == .swiftly {
            return SwiftlyKindChoice(id: kind.name,
                                     mark: AnyView(Image("EngineTileMark").resizable().scaledToFit()
                                         .frame(height: 42).accessibilityHidden(true)),
                                     name: nil, label: label ?? Text(verbatim: "Swiftly Engine"),
                                     identifier: "login-kind-\(kind.name.lowercased())",
                                     action: { send(.pickKind(kind: kind)) })
        }
        let wordmark = kind == .jellyfin || kind == .plex
        return SwiftlyKindChoice(id: kind.name,
                                 mark: AnyView(Image(kind.brand).resizable().scaledToFit()
                                     .frame(height: kind.pillHeight * AppParts.tileMarkScale).accessibilityHidden(true)),
                                 name: wordmark ? nil : Text(verbatim: kind.name), label: label ?? Text(verbatim: kind.name),
                                 identifier: "login-kind-\(kind.name.lowercased())",
                                 action: { send(.pickKind(kind: kind)) })
    }

    /// The kinds as a 2×2 grid (E 06.12.): Swiftly top left, Jellyfin top right, Plex bottom left, Emby bottom right.
    /// Plex signs in with the account, no address; its tile says so for VoiceOver.
    private var kindGrid: some View {
        SwiftlyKindGrid([kindChoice(.swiftly), kindChoice(.jellyfin),
                         kindChoice(.plex, label: Text("Plex-Konto")), kindChoice(.emby)],
                        title: hasFound ? Text("Oder selbst wählen") : nil, margin: gridMargin, look: .app)
    }

    /// The same page margin the groups above use.
    private var gridMargin: CGFloat {
        #if os(iOS)
        wide ? SwiftlyTokens.Spacing.pageWide : SwiftlyTokens.Spacing.page
        #else
        0   // Mac and TV groups run to the content's edge (`SwiftlySettingGroup` margin for those sizes).
        #endif
    }

    private var leaveAction: (() -> Void)? {
        if case .firstRun = s.entry { return nil }
        guard let leave = chrome.leave else { return nil }
        return { leave() }
    }

    var body: some View {
        Subpage(form: nil, glow: .bright, back: leaveAction, leavesBySwipe: true) {
            LoginSlot { if showsIcon { AppIconMark(height: hasFound ? 56 : 72) } }
            LoginTitle(text: s.title, line: s.line, note: s.note, account: s.account).padding(.top, Gap.title)
            Group {
                foundRows
                if let unreadableSignIn { UnreadableAccountsSection(signIn: unreadableSignIn) }
                kindGrid
            }
            .holdsTapsAfterMove(of: s.found.map(\.id))
        } dock: {
            LoginDock.quiet("Adresse eingeben") { send(.pickKind(kind: .swiftly)) }
        }
        .task { if unreadableSignIn != nil { UnreadableAccounts.shared.refresh() } }
    }
}

extension View {
    /// A server that answers late pushes the tiles down under the finger: for a short moment after `what` changes, taps and clicks
    /// here do nothing. Keyboard focus is not touched, it stays on its tile. The look does not change.
    func holdsTapsAfterMove<What: Equatable>(of what: What) -> some View { modifier(TapsHeldAfterMove(what: what)) }
}

private struct TapsHeldAfterMove<What: Equatable>: ViewModifier {
    let what: What
    /// Counts the moves; every one starts the moment anew.
    @State private var moves = 0
    @State private var held = false

    /// Half a second, and never shorter than the app's own movement (`Theme.reveal`).
    private static var moment: Duration {
        #if DEBUG
        // `-SwiftlyTestTapHold <seconds>`: a UI test is too slow to tap within half a second.
        let args = ProcessInfo.processInfo.arguments
        if let i = args.firstIndex(of: "-SwiftlyTestTapHold"), i + 1 < args.count, let s = Double(args[i + 1]) { return .seconds(s) }
        #endif
        return .milliseconds(500)
    }

    func body(content: Content) -> some View {
        content
            .allowsHitTesting(!held)
            .onChange(of: what) { held = true; moves += 1 }
            .task(id: moves) {
                guard held else { return }
                try? await Task.sleep(for: Self.moment)
                if !Task.isCancelled { held = false }
            }
    }
}

/// "Wo steht dein Server?": one big field, the Erweitert fold, Verbinden at the bottom.
struct LoginAddressPage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend
    let connect: ([HeaderRow]) -> Void
    @State private var address = ""
    @State private var headers: [HeaderRow] = []

    var body: some View {
        Subpage(form: nil, back: { send(.back) }) {
            LoginSlot { if let kind = s.kind { AppParts.kindPill(kind) } }
            LoginTitle(text: s.title, line: s.line, note: s.note, account: s.account).padding(.top, Gap.title)
            FormFields(active: headers.isEmpty) {
                loginField($address, icon: "globe", placeholder: "Adresse", address: true) { connect(headers) }
                    .onChange(of: address) { _, v in send(.editAddress(text: v)) }
                    .padding(.top, Gap.block).swiftlyShake(on: s.shake)
                    .formFirstField(while: headers.isEmpty)
                SwiftlyLoginText(s.error, role: .error, look: .app)
            }
            // Opened over the keyboard, its fields come up above the button instead of standing behind it.
            AdvancedSection(rows: $headers, intro: s.headersIntro).padding(.top, Gap.small)
                .formFirstField(while: !headers.isEmpty)
        } dock: {
            LoginDock.primary("Verbinden", busy: s.working) { connect(headers) }
        }
        .onAppear { address = s.address }
    }
}

/// Checking, found and the http question share one page, so the card fills in and the dialog opens over it.
struct LoginCheckPage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend

    var body: some View {
        let kind = s.kind ?? s.serverCard?.kind ?? .jellyfin
        ZStack {
            Subpage(form: nil, glow: s.step == .checking ? .bright : .soft, back: { send(.back) }) {
                LoginSlot {}
                LoginTitle(text: s.step == .insecure ? "" : s.title, line: s.line, note: s.note, account: s.account).padding(.top, Gap.title)
                    .opacity(s.step == .insecure ? 0 : 1)
                serverCard(kind: kind, info: s.step == .checking ? nil : s.serverCard, address: s.insecureHost ?? s.address)
                    .padding(.top, Gap.block)
            } dock: {
                if s.step == .found { LoginDock.primary("Weiter") { send(.foundContinue) } }
                else { LoginDock.primary("Verbinden", busy: true) {} }
            }
            if s.step == .insecure {
                SwiftlyAskDialog(title: Text(verbatim: s.title), text: s.error.map { Text(verbatim: $0) },
                                 cancel: Text("Abbrechen"), confirm: Text("Verbinden"), look: .app, buttons: .app(),
                                 onCancel: { send(.answer(allow: false)) }, onConfirm: { send(.answer(allow: true)) })
                    .transition(.opacity)
            }
        }
    }
}

/// Not reachable, certificate, wrong kind, Plex failed, not saved: the cause on a card, what to do at the bottom.
struct LoginProblemPage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend

    var body: some View {
        let kind = s.wrongKind ?? s.kind ?? (s.step == .plexFailed || s.noPlexServer ? .plex : nil)
        // Every step has a way back; after a failed save it opens the server choice again (core `back`).
        Subpage(form: nil, back: { send(.back) }, centered: s.step == .plexFailed || s.step == .saveFailed || s.noPlexServer) {
            LoginSlot { if let kind { AppParts.kindPill(kind) } }
            // Unreachable, certificate and the Plex problems: the cause sits inside the card (design), so the title stands alone.
            LoginTitle(text: s.title, line: cardHoldsCause ? nil : s.line, note: cardHoldsCause ? nil : s.note, account: s.account).padding(.top, Gap.title)
            if s.step == .wrongKind, let card = s.serverCard {
                serverCard(kind: kind ?? .jellyfin, info: card, address: s.address).padding(.top, Gap.block)
            } else {
                SwiftlyStatusPage(card: icon, head: head, text: cardHoldsCause ? (s.line ?? s.error) : s.error).padding(.top, Gap.block)
            }
        } dock: {
            switch s.step {
            case .wrongKind:
                LoginDock.primary("Weiter") { send(.switchKind) }
                LoginDock.quiet("Andere Adresse") { send(.otherAddress) }
            case .plexFailed:
                LoginDock.primary("Erneut versuchen") { send(.plexSearchAgain) }
            case .plexServers:
                LoginDock.primary("Noch mal suchen") { send(.plexSearchAgain) }
                LoginDock.quiet("Anderes Plex-Konto") { send(.plexOtherAccount) }
            case .saveFailed:
                LoginDock.primary("Erneut versuchen") { send(.retry) }
            default:
                // The design's text link for unreachable and certificate: "Adresse ändern" in the accent colour.
                LoginDock.primary("Erneut versuchen") { send(.retry) }
                LoginDock.quiet("Adresse ändern", accent: true) { send(.otherAddress) }
            }
        }
    }

    private var cardHoldsCause: Bool { s.step == .unreachable || s.step == .certificate || s.step == .plexFailed || s.noPlexServer }
    private var icon: String {
        switch s.step { case .unreachable: "wifi.exclamationmark"; case .certificate: "exclamationmark.triangle"; default: "exclamationmark.circle" }
    }
    private var head: String { s.certificateHost ?? s.serverCard?.name ?? (s.address.isEmpty ? s.user : s.address) }
}

/// The Quick Connect panel beside the people and the password (wide layouts; the core fills `state.code` once the side code is on).
struct LoginSideCode: View {
    let s: SwiftlyCore.LoginFlowState
    var body: some View {
        if let c = s.code, !c.gaveUp, s.step == .who || s.step == .password {
            VStack(spacing: Gap.small) {
                LoginCodeBlock(code: c)
                SwiftlyLoginText(c.hint, role: .note, look: .app)
            }
            .frame(maxWidth: .infinity)
            .accessibilityIdentifier("login-side-code")
        }
    }
}

/// "Wer schaut?": the people as round pictures; Quick Connect sits at the bottom for Jellyfin.
struct LoginWhoPage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend

    var body: some View {
        let kind = s.kind
        Subpage(form: nil, back: { send(.back) }) {
            LoginSlot { if let kind { AppParts.kindPill(kind) } }
            LoginTitle(text: s.title, line: s.line, note: s.note, account: s.account).padding(.top, Gap.title)
            SwiftlySwitcher(.screen,
                            people: s.publicUsers.map { SwiftlySwitcherPerson(id: $0.id, name: $0.name, image: $0.image.flatMap { URL(string: $0) }) },
                            other: (title: "Andere Person", glyph: Image(icon: "plus", size: 26), action: { send(.otherUser) }),
                            accent: Theme.accent, line: Theme.line,
                            pick: { send(.pickUser(id: $0)) })
                .appParts()
                .padding(.top, Gap.block)
            LoginSideCode(s: s).padding(.top, SwiftlyTokens.Spacing.xl)
            if s.quickConnect {
                // The same control in the same place as on the password page: one accent link directly under the content.
                LoginDock.quiet("Mit Quick Connect anmelden", accent: true) { send(.useQuickConnect) }
                    .padding(.top, SwiftlyTokens.Spacing.xl)
            }
        } dock: {
            EmptyView()
        }
    }
}

/// Name and password. A known person shows as a big avatar; for a typed name the page has a name field too.
struct LoginPasswordPage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend
    @State private var user = ""
    @State private var password = ""
    @State private var jumpUser = 0
    @State private var jumpPassword = 0

    var body: some View {
        let kind = s.kind
        Subpage(form: nil, back: { send(.back) }) {
            LoginSlot { if s.userEditable { if let kind { AppParts.kindPill(kind) } } else { SwiftlyLoginAvatar(name: s.user, size: 112, look: .app) } }
            if s.userEditable {
                LoginTitle(text: s.title, line: s.line, note: s.note, account: s.account).padding(.top, Gap.title)
            } else {
                LoginTitle(text: s.user, centred: true).padding(.top, Gap.title)
            }
            FormFields {
                if s.userEditable {
                    loginField($user, icon: "person.crop.circle", placeholder: "Benutzername", kind: .username, focus: jumpUser)
                        .onChange(of: user) { _, v in send(.editUser(text: v)) }
                        .formFirstField()
                        .padding(.top, Gap.block)
                }
                loginField($password, icon: "lock", placeholder: "Passwort", kind: .password, secret: true, focus: jumpPassword, onSubmit: signIn)
                    .onChange(of: password) { _, v in send(.editPassword(text: v)) }
                    .disabled(s.working)
                    .formFirstField(!s.userEditable)
                    .padding(.top, s.userEditable ? Gap.field : Gap.big)
                    .swiftlyShake(on: s.shake)
                SwiftlyLoginText(s.error, role: .error, look: .app)
            }
            LoginSideCode(s: s).padding(.top, Gap.big)
            if s.quickConnect { LoginDock.quiet("Mit Quick Connect anmelden", accent: true) { send(.useQuickConnect) }.padding(.top, Gap.small) }
        } dock: {
            LoginDock.primary("Anmelden", busy: s.working, action: signIn)
        }
        .onChange(of: s.error) { _, e in if e != nil { jump() } }
        .onAppear { user = s.user }
    }

    /// An empty tap is never dead: the core names what is missing and the cursor jumps there.
    private func signIn() { send(.signIn); jump() }
    private func jump() {
        if s.userEditable, user.trimmingCharacters(in: .whitespaces).isEmpty { jumpUser += 1 }
        else if password.isEmpty { jumpPassword += 1 }
    }
}

/// Quick Connect: the code in the middle, the wait below.
struct LoginCodePage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend
    @Environment(\.wide) private var wide

    // **One group in the middle**: title, code, wait line and „Code kopieren“ stand together, centred in the
    // page with the design's block gaps; nothing is pinned to the bottom edge while the code waits.
    var body: some View {
        Subpage(form: nil, glow: .bright, back: { send(.back) }, centered: true, middleRow: true) {
            // Wide, the whole block stands in the window's middle: the image slot would count as 112 pt of empty block above
            // the title and push everything down, so only the pill itself stands there (nothing when no kind is known).
            if wide {
                if let kind = s.kind { AppParts.kindPill(kind) }
            } else {
                LoginSlot { if let kind = s.kind { AppParts.kindPill(kind) } }
            }
            // The hint under the title and the wait line under the code come from `state.code` (the page's own line/note repeat them).
            LoginTitle(text: s.title, line: s.code.flatMap { $0.gaveUp ? nil : $0.hint } ?? s.line, account: s.account)
                .padding(.top, wide && s.kind == nil ? 0 : Gap.title)
            if let c = s.code, !c.gaveUp {
                LoginCodeBlock(code: c).fixedSize(horizontal: false, vertical: true).padding(.top, Gap.block)
                #if os(iOS)
                if let code = c.code {
                    Button { UIPasteboard.general.string = code } label: {
                        HStack(spacing: SwiftlyTokens.Spacing.sm) { Image(icon: "doc.on.doc", size: 18); Text("Code kopieren") }
                    }
                    .buttonStyle(.secondary())
                    .padding(.top, Gap.block)
                }
                #endif
            } else {
                SwiftlyStatusPage(card: "exclamationmark.circle", head: s.title, text: s.error).padding(.top, Gap.block)
            }
        } dock: {
            if s.code?.gaveUp == true {
                LoginDock.primary("Neuen Code holen") { send(.useQuickConnect) }
                LoginDock.quiet("Anmelden") { send(.back) }
            }
        }
    }
}

/// "Hallo, <Name>": the one moment after sign-in, then the core hands the session over.
struct LoginHelloPage: View {
    let s: SwiftlyCore.LoginFlowState
    /// The signed-in person's picture; the initial stays under it while it loads or when there is none.
    var image: String?
    var body: some View {
        Subpage(form: nil, glow: .bright, centered: true, holdsBackPlace: true, blockCentred: true) {
            SwiftlyLoginAvatar(name: s.user, image: image, size: 128, look: .app)
            LoginTitle(text: s.title, line: s.line ?? line, note: s.note, account: s.account).padding(.top, Gap.big)
        } dock: { EmptyView() }
    }
    private var line: String {
        [s.serverCard?.name, (s.serverCard?.kind ?? s.kind)?.name].compactMap { $0 }.joined(separator: " · ")
    }
}

/// Plex: the link code, then profiles, PIN and server.
struct LoginPlexPage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend
    @Environment(\.openURL) private var openURL

    var body: some View {
        Subpage(form: nil, glow: s.step == .plexLink ? .bright : .soft, back: { send(.back) }, centered: s.step == .plexLink || s.step == .plexOpening || s.step == .plexLoading) {
            LoginSlot { AppParts.kindPill(.plex) }
            LoginTitle(text: s.title, line: s.step == .plexLink ? nil : s.line, note: s.step == .plexLink ? nil : s.note, account: s.account).padding(.top, Gap.title)
            switch s.step {
            case .plexLink:
                if let l = s.plexLink {
                    // The design's order: code in boxes, the plex.tv/link line, the promise about the password.
                    if let code = l.code {
                        SwiftlyCode(Array(code), look: .app).padding(.top, Gap.block).accessibilityIdentifier("login-code")
                    } else {
                        SwiftlySpinner().padding(.top, Gap.block)
                    }
                    SwiftlyLoginText(s.line, role: .line, look: .app).padding(.top, Gap.title)
                    SwiftlyLoginText(s.note, role: .note, look: .app).padding(.top, Gap.title)
                }
            case .plexProfiles:
                SwiftlyPeople {
                    ForEach(s.profiles, id: \.rowKey) { p in
                        SwiftlyPerson(name: p.name, lock: p.protected ? Image(icon: "lock", size: 12) : nil, look: .app) {
                            send(.plexPickProfile(id: p.id))
                        }
                    }
                }
                .padding(.top, Gap.block)
            case .plexPin:
                FormFields {
                    if let p = s.pin {
                        LoginPinEntry(pin: p, digit: { send(.plexPinDigit(digit: $0)) }, delete: { send(.plexPinDelete) }, settled: { send(.plexPinSettled) })
                            .padding(.top, Gap.block)
                    }
                    // The core's line: the wrong PIN until the next digit, or that it is being checked.
                    if let p = s.pin, let text = p.locked ?? (p.hint.isEmpty ? nil : p.hint) {
                        SwiftlyLoginText(text, role: p.wrong || p.locked != nil ? .error : .line, look: .app)
                    }
                }
            case .plexServers:
                SettingGroup(title: "") {
                    ForEach(Array(s.servers.enumerated()), id: \.element.rowKey) { i, srv in
                        // While a server is tried its spinner stands where the arrow was and the other rows wait.
                        SwiftlyRow(srv.connecting ? .action : .navigation, symbol: "server.rack", title: Text(verbatim: srv.name),
                                   under: srv.unreachable ? srv.rowLine.foregroundStyle(Theme.error) : srv.rowLine,
                                   action: { send(.plexTapServer(index: UInt32(i))) },
                                   custom: { if srv.connecting { SwiftlySpinner(diameter: 20).accessibilityHidden(true) } })
                            .disabled(!srv.connecting && s.servers.contains { $0.connecting })
                    }
                }
                .padding(.top, Gap.block)
            default:
                SwiftlySpinner().padding(.top, Gap.block)
            }
        } dock: {
            if s.step == .plexLink, let l = s.plexLink, let url = URL(string: l.url) {
                LoginDock.primary("Plex öffnen") { openURL(url) }
            }
        }
    }
}

/// The PIN step's input: four cells that stay visible while a hidden number field (number pad, focused on appear) takes the
/// digits. Every digit and delete goes to the core, which checks at the fourth digit and reports `filled` / `shake` back;
/// when the core empties the cells (wrong PIN) the field empties with them.
struct LoginPinEntry: View {
    let pin: SwiftlyCore.ProfilePinPart
    let digit: (String) -> Void
    let delete: () -> Void
    /// Sent when the shake has played, so the core clears the cells.
    let settled: () -> Void
    @State private var text = ""
    @FocusState private var focused: Bool

    var body: some View {
        SwiftlyPinCells(filled: Int(pin.filled), showsActive: !pin.checking, look: .app)
        .swiftlyShake(on: pin.shake)
        .overlay {
            TextField("", text: $text)
                #if os(iOS)
                .keyboardType(.numberPad)
                #endif
                // No content type: the PIN is neither a password to save nor a one-time code to fill.
                .focused($focused).opacity(0.011)
                .accessibilityIdentifier("login-pin-input")
                .accessibilityLabel(Text("PIN"))
                .accessibilityValue(Text("\(Int(pin.filled)) von \(4)"))
        }
        .contentShape(Rectangle())
        .onTapGesture { focused = true }
        .onAppear { focused = true }
        .onChange(of: text) { _, new in
            // The field is never disabled: that would take the keyboard away, and after a wrong PIN it would not come back. While the
            // core checks or the cells shake it takes no key, and the field empties with the cells.
            let digits = String(new.filter(\.isNumber).prefix(4))
            if digits != new { text = digits; return }
            let have = Int(pin.filled)
            if digits.count > have { for c in digits.dropFirst(have) { digit(String(c)) } }
            else if digits.count < have { for _ in digits.count..<have { delete() } }
        }
        .onChange(of: pin.shake) { _, _ in
            Task { try? await Task.sleep(for: .milliseconds(450)); settled() }
        }
        .onChange(of: pin.filled) { _, now in
            if text.count != Int(now) { text = String(text.prefix(Int(now))) }
        }
    }
}

/// "Anmelden" again after the server dropped the sign-in.
struct LoginSignInAgainPage: View {
    let s: SwiftlyCore.LoginFlowState
    let send: LoginSend
    var body: some View {
        Subpage(form: nil, back: { send(.back) }) {
            LoginSlot { if let kind = s.kind { AppParts.kindPill(kind) } }
            LoginTitle(text: s.title, line: s.line, note: s.note, account: s.account).padding(.top, Gap.title)
            // A new account has no name yet: the address stands alone, not under an empty line (F-263).
            SwiftlyStatusPage(card: "person.crop.circle", head: s.user.isEmpty ? s.address : s.user,
                              text: s.user.isEmpty ? nil : s.address).padding(.top, Gap.block)
        } dock: {
            LoginDock.primary("Anmelden") { send(.continue) }
        }
    }
}
#endif

extension AppParts {
    /// The welcome tile's mark against the pill's height: the brands keep their weight against each other, a little larger.
    static let tileMarkScale: CGFloat = 1.4

    /// The small capsule with the brand's own wordmark that tells which server this page is about.
    /// The chosen kind above the step's title: its whole logo as its tile on „Welchen Server hast du?“ shows it, no pill
    /// around a small mark.
    @ViewBuilder static func kindPill(_ kind: SwiftlyCore.ServerKind) -> some View {
        Group {
            if kind == .swiftly {
                Image("EngineTileMark").resizable().scaledToFit().frame(height: 42)
            } else {
                VStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Image(kind.brand).resizable().scaledToFit().frame(height: kind.pillHeight * tileMarkScale)
                    if kind == .emby {
                        Text(verbatim: kind.name).font(.app(size: SwiftlyTokens.TypeScale.headingCategory.size, weight: .semibold)).foregroundStyle(Theme.font)
                    }
                }
            }
        }
        .accessibilityElement(children: .ignore).accessibilityLabel(Text(verbatim: kind.name))
        .modifier(LoginLeadingPill())
    }
}

/// The brand pill sits above the title, so it goes left with it on the settings-like pages.
private struct LoginLeadingPill: ViewModifier {
    @Environment(\.loginFormCentred) private var centred
    func body(content: Content) -> some View {
        content.frame(maxWidth: .infinity, alignment: .center)
    }
}
