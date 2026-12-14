import JellyfinKit
import SwiftUI
#if canImport(SwiftlyCore)
import SwiftlyCore

/// **The sign-in screens, drawn from the core's `LoginFlowState`.** This view owns the run and only routes: one `switch`
/// over the core's step enum, every step has its own page in `LoginPages.swift`. State and texts come from the core.
struct LoginFlowView: View {
    @State private var run: LoginFlowRun
    private let close: () -> Void

    /// - `finish`: what happens when the sign-in is done and the session is handed over. Default: the same as `close`.
    /// A page pushed on a stack passes its own (the system's pop slides the "Hallo" page aside, Prüfer #19).
    init(model: AppModel, entry: SwiftlyCore.LoginFlowEntry, close: @escaping () -> Void = {}, finish: (() -> Void)? = nil) {
        let r = LoginFlowRun(app: model, entry: entry)
        let done = finish ?? close
        r.finished = {
            var t = Transaction(); t.disablesAnimations = true
            #if canImport(UIKit)
            UIView.performWithoutAnimation { withTransaction(t) { done() } }
            #else
            withTransaction(t) { done() }
            #endif
        }
        _run = State(initialValue: r)
        self.close = close
    }

    @Environment(\.horizontalSizeClass) private var sizeClass
    /// The greeting as it stood while "Hallo, <Name>" showed: it is drawn unchanged through the hand-over, so the name, the
    /// picture and the rest do not change one after another under the fade (one calm crossfade into Start).
    @State private var hello: (state: SwiftlyCore.LoginFlowState, image: String?)?
    private var s: SwiftlyCore.LoginFlowState { run.state }

    var body: some View {
        page
            .task { run.begin() }
            // Opened from Settings the flow is a subpage like the others: its title, and its first arrow leaves it.
            .environment(\.loginChrome, LoginChrome(title: Self.title(for: s.entry), leave: { close() }))
            .animation(Theme.reveal, value: s.step)
            // iPad keeps the button of the iPhone design (no side panel; the design draws none).
            .onChange(of: s.step) { _, step in
                if step == .found { Task { try? await Task.sleep(for: .milliseconds(700)); run.send(.foundShown) } }
                // "Hallo, <Name>": a short moment, then the core hands the session over (`done`).
                if step == .welcomeIn {
                    hello = (s, helloImage)
                    Task {
                        try? await Task.sleep(for: .milliseconds(1200))
                        #if os(iOS)
                        // The hand-over swaps the account under this page: a still of the whole window (tab bar and sidebar
                        // included) lies over the swap and dissolves after it (Prüfer #19). The first start has its own hand-over.
                        if s.entry != .firstRun { ScreenCrossfade.cover() }
                        #endif
                        run.send(.shown)
                    }
                }
            }
            #if DEBUG
            .task(id: s.step) { await LoginWalk.step(s, run: run) }
            #endif
    }

    /// The picture of the person who just signed in: the one the „Wer schaut?“ page
    /// showed for a picked person, else the account's own picture on its server (Quick Connect, a typed name).
    private var helloImage: String? {
        if let picked = s.publicUsers.first(where: { $0.name == s.user })?.image { return picked }
        return AccountsHost.shared.activeAccountImage?.absoluteString
    }

    private static func title(for entry: SwiftlyCore.LoginFlowEntry) -> String? {
        switch entry {
        case .addServer: String(localized: "Server hinzufügen")
        case .addAccount: String(localized: "Konto hinzufügen")
        case .firstRun, .signInAgain: nil
        }
    }

    @ViewBuilder private var page: some View {
        // The first page of a flow opened from elsewhere has nothing earlier in the core: its arrow leaves the flow.
        let send: LoginSend = { intent in
            let before = run.state.step
            run.send(intent)
            if case .back = intent, run.state.step == before, run.state.entry != .firstRun { close() }
        }
        switch s.step {
        case .welcome:
            LoginWelcomePage(s: s, send: send, showsIcon: s.entry == .firstRun)
        case .address:
            LoginAddressPage(s: s, send: send) { headers in run.setHeaders(headers.headers); run.send(.connect) }
        case .checking, .found, .insecure:
            LoginCheckPage(s: s, send: send)
        case .wrongKind, .unreachable, .certificate, .plexFailed, .saveFailed:
            LoginProblemPage(s: s, send: send)
        case .who:
            LoginWhoPage(s: s, send: send)
        case .password:
            LoginPasswordPage(s: s, send: send)
        case .code:
            LoginCodePage(s: s, send: send)
        case .welcomeIn, .done:
            LoginHelloPage(s: hello?.state ?? s, image: hello != nil ? hello?.image : helloImage)
        case .plexOpening, .plexLink, .plexLoading, .plexProfiles, .plexPin, .plexServers:
            LoginPlexPage(s: s, send: send)
        case .signInAgain:
            LoginSignInAgainPage(s: s, send: send)
        }
    }
}

#if DEBUG
/// **Proof walk of the sign-in** (`-SwiftlyLoginWalk <address>`): welcome -> Jellyfin -> the address -> Verbinden, then the
/// password (person and password only from the environment, `SWIFTLY_PROOF_USER` / `SWIFTLY_PROOF_PASS`, never arguments)
/// or with `-SwiftlyLoginWalkQuick` the Quick Connect code, which the script approves on the server. Every step is shot once
/// (`LiveRun.proofShot`) and written to `events.jsonl`; nothing is typed by a tester's hand.
@MainActor
enum LoginWalk {
    private static var shot: [String] = []
    private static func arg(_ flag: String) -> String? {
        let a = ProcessInfo.processInfo.arguments
        guard let i = a.firstIndex(of: flag), i + 1 < a.count else { return nil }
        return a[i + 1]
    }
    static func step(_ s: SwiftlyCore.LoginFlowState, run: LoginFlowRun) async {
        guard let address = arg("-SwiftlyLoginWalk") else { return }
        let quick = ProcessInfo.processInfo.arguments.contains("-SwiftlyLoginWalkQuick")
        let name = "\(s.step)"
        // The hello page shows for 1.2 s: shoot it at once; the others after they settled.
        try? await Task.sleep(for: .milliseconds(s.step == .welcomeIn ? 250 : 1100))
        guard !Task.isCancelled else { return }
        LiveRun.event(["kind": "login-step", "step": name, "title": s.title, "user": s.user, "error": s.error ?? ""])
        if !shot.contains(name) {
            shot.append(name)
            await LiveRun.proofShot("login-\(shot.count)-\(name)")
        }
        let env = ProcessInfo.processInfo.environment
        switch s.step {
        case .welcome: run.send(.pickKind(kind: .jellyfin))
        case .address: run.send(.editAddress(text: address)); run.send(.connect)
        case .who: run.send(quick ? .useQuickConnect : .otherUser)
        case .password:
            if quick { run.send(.useQuickConnect); return }
            guard s.error == nil, let user = env["SWIFTLY_PROOF_USER"], let pass = env["SWIFTLY_PROOF_PASS"] else { return }
            if s.userEditable { run.send(.editUser(text: user)) }
            run.send(.editPassword(text: pass)); run.send(.signIn)
        case .code:
            // The code arrives a moment after the page: wait for it, then shoot the page with it and hand it to the script.
            for _ in 0..<150 where (run.state.code?.code ?? "").isEmpty && !Task.isCancelled { try? await Task.sleep(for: .milliseconds(100)) }
            try? await Task.sleep(for: .milliseconds(600))
            await LiveRun.proofShot("login-code-shown")
            LiveRun.event(["kind": "login-code", "code": run.state.code?.code ?? ""])
        default: break
        }
    }
}
#endif
#endif
