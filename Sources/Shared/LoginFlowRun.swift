import Foundation
import JellyfinKit
import Observation
import SwiftUI
#if canImport(SwiftlyCore)
import SwiftlyCore

/// **The host of the core's sign-in flow** (`LoginFlowModel`): the core owns every step, text and transition; this class
/// only runs the effects the core asks for (network, Keychain through `AccountsHost`) and answers with the matching
/// intent. It keeps no flags of its own: the view draws `state`, nothing else.
@MainActor
@Observable
final class LoginFlowRun {
    private(set) var state: SwiftlyCore.LoginFlowState
    @ObservationIgnored private let flow: SwiftlyCore.LoginFlowModel
    @ObservationIgnored private let app: AppModel
    @ObservationIgnored private var server: URL?
    @ObservationIgnored private var ticker: Task<Void, Never>?
    @ObservationIgnored private var waiting: Task<Void, Never>?
    @ObservationIgnored private var ticket: UInt32 = 0
    /// Quick Connect: the core asks (`pollQuickConnect`) with its own ticket, and only an answer carrying THAT ticket counts;
    /// `quickWait` polls by itself and ends with an outcome. Whichever of the two comes second sends the answer.
    @ObservationIgnored private var askedTicket: UInt32?
    @ObservationIgnored private var quickOutcome: SwiftlyCore.LoginFlowPoll?
    /// The Plex run (plex.tv through the core) and what the core's Plex steps need to refer to.
    @ObservationIgnored private var plex: SwiftlyCore.PlexSignIn?
    @ObservationIgnored private var plexPolling: Task<Void, Never>?
    @ObservationIgnored private var plexServers: [SwiftlyCore.PlexServerOption] = []
    @ObservationIgnored private var plexProfile: String?
    @ObservationIgnored private var plexProfileSwitched = false
    /// Grows with every step that makes an answer still on its way worthless (back, another profile, a new search).
    @ObservationIgnored private var plexTurn = 0
    /// The real session of the stored account, sent back inside the sign-in intent and returned in `done`.
    @ObservationIgnored private var kindAtSignIn: SwiftlyCore.ServerKind = .jellyfin
    /// Called once the account is saved (the flow reached `done`).
    @ObservationIgnored var finished: () -> Void = {}
    /// "Erweitert" on the address page: headers for a service in front of the server. They go down in the app's header
    /// table for the address being checked (the HTTP client reads that table), like the older onboarding page did.
    /// The core owns the rows (it hands them back inside `checkAddress`); this keeps how many it holds so a new list replaces them.
    @ObservationIgnored private var headerCount = 0
    /// Who waited for a new sign-in when the flow opened: this sign-in can end that for somebody else than the person who signs in.
    @ObservationIgnored private let waitedBefore = AccountsHost.shared.signInRows()
    /// Counts up when a check led to an address the typed headers do not belong to: a page that keeps the rows of "Erweitert"
    /// empties them then, as the core does with its own.
    private(set) var headersLeft = 0

    /// Gives the core the rows of "Erweitert" as typed (replaces what it held); send `.connect` after.
    func setHeaders(_ rows: [JellyfinKit.OwnHeader]) {
        for i in (0..<headerCount).reversed() { send(.removeHeader(index: UInt32(i))) }
        for (i, row) in rows.enumerated() {
            send(.addHeader)
            send(.editHeader(index: UInt32(i), name: row.name, value: row.value))
        }
        headerCount = rows.count
    }

    init(app: AppModel, entry: SwiftlyCore.LoginFlowEntry) {
        self.app = app
        flow = SwiftlyCore.LoginFlowModel(entry: entry, locale: AppCore.language)
        state = flow.state()
    }

    @ObservationIgnored private var begun = false
    /// Runs the effects the core queued when the flow opened (an `addAccount` entry checks its server at once).
    /// Without this the first check never left the core and "Server wird geprüft" stayed forever. Called once
    /// the page is on screen, not in `init`: a SwiftUI parent rebuilds the view (and a discarded run) often.
    func begin() {
        guard !begun else { return }
        begun = true
        for effect in flow.takeEffects() { run(effect) }
        syncTicker()
    }

    /// Layouts with the Quick Connect panel beside "Wer schaut?" and the password switch it on once.
    func setSideCode(_ on: Bool) {
        state = flow.setSideCode(on: on)
        for effect in flow.takeEffects() { run(effect) }
        syncTicker()
    }

    /// Tells the core how this device types the profile PIN, so it supplies the matching idle hint.
    func setPinInput(_ input: SwiftlyCore.LoginPinInput) {
        flow.setPinInput(input: input)
        state = flow.state()
    }

    deinit { ticker?.cancel(); waiting?.cancel(); plexPolling?.cancel() }

    func send(_ intent: SwiftlyCore.LoginFlowIntent) {
        if case .plexPickProfile(let id) = intent { plexTurn += 1; plexProfile = id; plexProfileSwitched = false }
        // The core of the Plex run drops a connect or profile switch that is still on its way (it would save an account nobody waits for).
        if case .back = intent, let plex { plexTurn += 1; plexPolling?.cancel(); plex.back() }
        if case .plexOtherAccount = intent { plexPolling?.cancel(); plex = nil; plexProfile = nil }
        state = flow.send(intent: intent)
        for effect in flow.takeEffects() { run(effect) }
        syncTicker()
    }

    // MARK: Servers on the network

    /// The Jellyfin servers that answer on the local network become cards of the first page, until the caller is cancelled
    /// (`searchesNetwork(for:)`). "Server hinzufügen" leaves out the ones already there: another account on those is "Konto hinzufügen".
    func searchNetwork() async {
        var taken: [String?] = []
        if case .addServer = state.entry { taken = app.server.map(\.absoluteString) }
        for await list in AccountsHost.watchServers() {
            let new = ServerDiscovery.shown(list, except: taken).filter { server in !state.found.contains { $0.id == server.id } }
            guard !new.isEmpty else { continue }
            send(.discovered(servers: new.map {
                SwiftlyCore.ServerCardInfo(id: $0.id, name: $0.name, address: $0.address, kind: .jellyfin, version: nil,
                                           reachedLocal: true, https: $0.address.lowercased().hasPrefix("https://"), insecureBadge: false)
            }))
        }
    }

    // MARK: Effects

    private func run(_ effect: SwiftlyCore.LoginFlowEffect) {
        #if DEBUG
        if LoginPlexPinFixture.answer(effect, send: { send($0) }) { return }
        #endif
        switch effect {
        case .checkAddress(let mark, let url, let kind, let typed):
            Task { await check(mark: mark, url: url, kind: kind, headers: typed.map { JellyfinKit.OwnHeader(name: $0.name, value: $0.value) }) }
        case .storeInsecure(let host):
            AccountsHost.shared.insecureAnswer(address: host, allow: true)
        case .authenticate(let url, let user, let password, let kind):
            Task { await authenticate(url: url, user: user, password: password, kind: kind) }
        case .startQuickConnect:
            Task { await startQuick() }
        case .signInWithQuickConnect:
            // `quickWait` of the core already signed in and stored the account when the code was approved.
            Task { await quickSignedIn() }
        case .pollQuickConnect(let asked, _, _):
            // `quickWait` polls by itself; the answer goes back under the core's ticket as soon as the wait has ended.
            askedTicket = asked
            answerPoll()
        case .stopQuickConnect: waiting?.cancel(); waiting = nil; askedTicket = nil; quickOutcome = nil
        case .startPlexPin: Task { await plexStart() }
        case .searchPlexServers: Task { await plexSearch() }
        case .checkPlexPin: break  // the digits come with `checkPlexPinDigits`
        case .checkPlexPinDigits(let digits): Task { await plexCheck(digits: digits) }
        case .connectPlexServer(let index): Task { await plexConnect(index: Int(index)) }
        case .watchPlexWait(let ticket, let seconds):
            Task { [weak self] in
                try? await Task.sleep(for: .seconds(Int(seconds)))
                self?.send(.plexOverdue(ticket: ticket))
            }
        case .done:
            Task {  // the session in `done` is the stored account's; the app adopts it from its own store
                let adopted: Bool
                switch state.entry {
                case .firstRun, .signInAgain: adopted = app.adoptSignedIn()
                case .addServer, .addAccount: adopted = await app.signInWithQuickConnectAtNewServer(LoginCode(code: "", confidential: ""))
                }
                // The core decides the next step: a failed read-back shows its "could not save" page, never a Done that hangs.
                guard adopted else { send(.adoptFailed); return }
                // The row this sign-in came from is done, also when the server has another address by now.
                if case .signInAgain(_, let address, let kind) = state.entry { AccountsHost.shared.forgetSignIn(kind: kind, address: address) }
                // Such a row opens the add-account entry too (`AddServerFlow`); a server still signed in has no row to lose.
                if case .addAccount(let address, let kind) = state.entry { AccountsHost.shared.forgetSignIn(kind: kind, address: address) }
                app.signInsEnded(waitedBefore)
                finished()
            }
        }
    }

    /// The last check, when the server answered it from another address: the sign-in after it says so to the core.
    @ObservationIgnored private var cameFrom: SwiftlyCore.SignInFrom?
    /// The check asked for last: only its list of people counts.
    @ObservationIgnored private var checkMark: UInt64 = 0

    private func check(mark: UInt64, url: String, kind: SwiftlyCore.ServerKind, headers: [JellyfinKit.OwnHeader]) async {
        checkMark = mark
        guard let base = URL(string: url), let client = AppModel.makeServer(kind: kind == .emby ? .emby : .jellyfin, baseURL: base) else {
            send(.checkedFailed(mark: mark, error: .invalidServerUrl)); return
        }
        cameFrom = nil
        let typed = CheckHeaders(headers, for: [base])
        do {
            let info = try await client.checkReachability()
            // the Swiftly Engine card said "dein Server nutzt Jellyfin": an Engine answers the public info as
            // "Jellyfin Server" too, so its own question decides. Picked as Jellyfin, an Engine is simply found (it speaks Jellyfin).
            let asked = kind != .plex ? await AccountsHost.shared.check(address: base, kind: kind == .emby ? .emby : .jellyfin) : nil
            let engine = kind != .emby && asked?.kind == .swiftly
            let found: SwiftlyCore.ServerKind = engine ? (kind == .swiftly ? .swiftly : kind)
                : (info.productName ?? "").contains("Jellyfin") ? .jellyfin : (kind == .plex ? .plex : kind)
            AppLog.writeOut("[Login] Prüfung: gewählt \(kind) Engine=\(engine) Produkt=\(info.productName ?? "-") -> \(found)")
            // An Engine's card says its own name and version, never the "Jellyfin Server 10.x" it answers for compatibility.
            let name = (engine ? asked?.name : nil) ?? info.serverName ?? (base.host() ?? "")
            let version = (engine ? asked?.version : nil) ?? info.version
            // Where the server answers from now. Under the same name the sign-in simply goes on there; under another one the core
            // ends the check, and nothing goes there.
            let moved = asked?.moved.map { ServerMoved(from: $0.from, to: $0.to, ask: $0.ask, ownHeaders: $0.ownHeaders) }
            if let moved, moved.ask {
                typed.undo()
                send(.checkedMoved(mark: mark, kind: found, name: name, version: version, to: moved.to))
                return
            }
            let address = moved.flatMap { URL(string: $0.to) } ?? base
            server = address
            cameFrom = typed.signInFrom(moved)
            // Stored only now: for an address where nothing answers, nothing is left in the keychain. The headers
            // are there again after the next start.
            if let keep = typed.settled(at: address, moved: moved) { app.ownHeadersSafe(keep, for: address) }
            if let moved {
                if !moved.ownHeaders, mark == checkMark { headerCount = 0; headersLeft += 1 }
                send(.checkedMoved(mark: mark, kind: found, name: name, version: version, to: moved.to))
            } else {
                send(.checkedOk(mark: mark, kind: found, name: name, version: version))
            }
            // The lists the next steps show: who may sign in here, and whether Quick Connect is offered.
            // Always answered, also with none: the core keeps "Server gefunden" until this is in (its limit is the core's too).
            let (users, images) = await AccountsHost.shared.publicUsers(address: address)
            guard mark == checkMark else { return }  // the list of an older check
            send(.usersLoaded(users: users.map { u in
                SwiftlyCore.WhoUserInfo(id: u.id, name: u.name, image: images[u.id]?.absoluteString, passwordless: false)
            }))
            send(.quickOffered(offered: await AccountsHost.shared.quickConnectOffered(address: address)))
        } catch {
            // An Engine that is starting refuses the old question without a reason. The core asks its own one, notes the start, and then
            // knows this 503 (`login_flow.rs`, `with_start`).
            if case .http(status: 503) = Self.map(error) {
                _ = await AccountsHost.shared.check(address: base, kind: kind == .emby ? .emby : .jellyfin)
            }
            typed.undo()
            send(.checkedFailed(mark: mark, error: Self.map(error)))
        }
    }

    private func authenticate(url: String, user: String, password: String, kind: SwiftlyCore.ServerKind) async {
        guard let base = URL(string: url) else { send(.signedInFailed(error: .invalidServerUrl)); return }
        do {
            let signed = try await AccountsHost.shared.signIn(
                address: base, kind: kind == .emby ? .emby : .jellyfin, user: user, password: password, from: cameFrom)
            sendSignedIn(signed.account, name: user, url: url, kind: kind, key: nil)
        } catch {
            // The core hands the host only a finished sentence (`AccountFailure`); the refusal's HTTP status is what the flow
            // needs to pick its own text (wrong password = 401), so it is read from the transport's memory.
            let status = NetworkMemory.shared.takeStatus()
            AppLog.writeOut("[Login] sign-in failed: \(type(of: error)) status=\(status.map(String.init) ?? "none")")
            if error is AccountFailure, let status { send(.signedInFailed(error: .http(status: UInt16(clamping: status)))); return }
            send(.signedInFailed(error: Self.map(error)))
        }
    }

    private func sendSignedIn(_ account: SwiftlyCore.AccountRef, name: String, url: String, kind: SwiftlyCore.ServerKind, key: String?) {
        send(.signedInOk(accessToken: account.token, userId: account.userId, userName: name,
                         serverUrl: account.baseUrl.isEmpty ? url : account.baseUrl, kind: kind, accountKey: key))
    }

    private func quickSignedIn() async {
        let key = AccountsHost.shared.activeAccountKey
        // Quick Connect signs in without a picked user (state.user is empty): the name comes from the account the server
        // just handed over, else the welcome said only "Hallo,".
        let name = state.user.isEmpty ? (AccountsHost.shared.activeAccountName ?? "") : state.user
        send(.signedInOk(accessToken: "", userId: "", userName: name,
                         serverUrl: AccountsHost.shared.activeAccountAddress ?? server?.absoluteString ?? "",
                         kind: state.kind ?? .jellyfin, accountKey: key))
    }

    private func startQuick() async {
        guard let base = server else { return }
        do {
            let code = try await AccountsHost.shared.quickStart(address: base)
            send(.codeStartedOk(code: code.code, confidential: code.confidential))
            ticket += 1
            let mine = ticket, from = cameFrom
            askedTicket = nil
            quickOutcome = nil
            waiting?.cancel()
            waiting = Task { [weak self] in
                let outcome = try? await AccountsHost.shared.quickWait(address: base, code: code, from: from, rest: { _ in })
                await MainActor.run {
                    guard let self, mine == self.ticket else { return }
                    switch outcome {
                    case .approved?: self.quickOutcome = .approved
                    case .ended?: self.quickOutcome = .gone
                    default: break
                    }
                    self.answerPoll()
                }
            }
        } catch {
            send(.codeStartedFailed(error: Self.map(error)))
        }
    }

    /// Sends the end of the Quick Connect wait once the core has asked for it (its ticket), never under the host's own counter:
    /// an answer with a foreign ticket is dropped by the core and the page would stay on the code for ever (proof run 9g).
    private func answerPoll() {
        guard let asked = askedTicket, let answer = quickOutcome else { return }
        askedTicket = nil
        quickOutcome = nil
        Task { @MainActor [weak self] in self?.send(.codePolled(ticket: asked, answer: answer)) }
    }

    // MARK: Plex

    private func plexStart() async {
        plexPolling?.cancel()
        plexProfileSwitched = false
        plexTurn += 1
        let turn = plexTurn
        do {
            let flow = try AccountsHost.shared.plexSignIn()
            plex = flow
            // The short code and the plex.tv/link page, on every platform: the page shows the code in boxes and
            // "Plex öffnen" opens the link. (With `strong: true` there is no short code and the page had only the
            // long auth address to show.)
            let pin = try await flow.start(strong: false)
            guard turn == plexTurn else { return }
            send(.plexAnswered(answer: .waiting(url: pin.linkUrl ?? pin.plainAuthUrl, code: pin.code, secondsLeft: pin.seconds)))
            plexPolling = Task { [weak self] in await self?.plexWait(flow, turn: turn) }
        } catch {
            if turn == plexTurn { send(.plexAnswered(answer: plexProblem(error))) }
        }
    }

    private func plexWait(_ flow: SwiftlyCore.PlexSignIn, turn: Int) async {
        let rest = PlexRest { [weak self] seconds in
            Task { @MainActor in
                guard let self, turn == self.plexTurn else { return }  // the last beat of a code that was left
                self.send(.plexAnswered(answer: .waiting(url: nil, code: nil, secondsLeft: seconds)))
            }
        }
        do {
            let end = try await flow.waitForToken(listener: rest)
            guard turn == plexTurn else { return }
            switch end {
            case .token:
                let account = try await flow.loadAccount()
                guard turn == plexTurn else { return }
                guard case .ready(let info) = account else { send(.plexAnswered(answer: .expired)); return }
                if info.profiles.count > 1 {
                    send(.plexAnswered(answer: .profiles(account: info.name, profiles: info.profiles.map {
                        SwiftlyCore.LoginPlexProfile(id: $0.id, name: $0.name, image: $0.image, protected: $0.protected)
                    })))
                } else {
                    await plexSearch(account: info.name)
                }
            case .expired: send(.plexAnswered(answer: .expired))
            case .failed: send(.plexAnswered(answer: .unreachable))
            }
        } catch is CancellationError {
        } catch {
            if turn == plexTurn { send(.plexAnswered(answer: plexProblem(error))) }
        }
    }

    /// A failed Plex call as the core's answer: the run already holds the finished sentence and knows whether plex.tv was reached.
    private func plexProblem(_ error: any Error) -> SwiftlyCore.LoginPlexAnswer {
        if plex?.lastFailureUnreachable() == true { return .unreachable }
        if case CoreError.Failed(let message) = error { return .failed(text: message) }
        return .error(error: Self.map(error))
    }

    private func plexSearch(account: String? = nil) async {
        guard let flow = plex else { return }
        plexTurn += 1
        let turn = plexTurn
        do {
            // An unprotected profile is switched to before the servers are asked.
            if let id = plexProfile, !plexProfileSwitched {
                let end = try await flow.pickProfile(id: id, pin: nil)
                guard turn == plexTurn else { return }
                // Refused: without the switch the list would be the account owner's, not this profile's.
                guard end == .accepted else {
                    send(.plexAnswered(answer: .failed(text: app.readable(JellyfinKit.PlexError.profilePinWrong))))
                    return
                }
                plexProfileSwitched = true
            }
            let found = try await flow.servers()
            guard turn == plexTurn else { return }
            plexServers = found
            send(.plexAnswered(answer: .servers(account: account, servers: plexServers.map {
                SwiftlyCore.LoginPlexServer(id: $0.id, name: $0.name, sharedBy: $0.sharedBy, local: $0.local, online: $0.online)
            })))
        } catch {
            if turn == plexTurn { send(.plexAnswered(answer: plexProblem(error))) }
        }
    }

    private func plexCheck(digits: String) async {
        guard let flow = plex, let id = plexProfile else { return }
        let turn = plexTurn
        do {
            let end = try await flow.pickProfile(id: id, pin: digits)
            guard turn == plexTurn else { return }
            switch end {
            case .accepted: plexProfileSwitched = true; send(.plexPinAnswered(answer: .ok))
            case .pinWrong: send(.plexPinAnswered(answer: .wrong))
            }
        } catch {
            // Not checked at all (no network, plex.tv down): that is no wrong PIN.
            if turn == plexTurn { send(.plexAnswered(answer: plexProblem(error))) }
        }
    }

    private func plexConnect(index: Int) async {
        guard let flow = plex, plexServers.indices.contains(index) else { return }
        let turn = plexTurn
        do {
            let end = try await flow.connect(serverId: plexServers[index].id)
            guard turn == plexTurn else { return }
            switch end {
            case .connected(let signed, let route):
                send(.plexConnected(accessToken: signed.account.token, userId: signed.account.userId, userName: state.user,
                                    serverUrl: route.uri, accountKey: AccountsHost.shared.activeAccountKey))
            case .unreachable:
                send(.plexServerProbed(index: UInt32(index), reachable: false))
            }
        } catch {
            if turn == plexTurn { send(.plexServerProbed(index: UInt32(index), reachable: false)) }
        }
    }

    /// The host's steady clock, once a second, only while a code is on screen.
    private func syncTicker() {
        if state.code != nil, ticker == nil {
            ticker = Task { [weak self] in
                while !Task.isCancelled {
                    try? await Task.sleep(for: .seconds(1))
                    await MainActor.run { self?.send(.codeTick(now: ProcessInfo.processInfo.systemUptime)) }
                }
            }
        } else if state.code == nil { ticker?.cancel(); ticker = nil }
    }

    private static func map(_ error: any Error) -> SwiftlyCore.LoginFlowError {
        if error is CancellationError { return .cancelled }
        let ns = error as NSError
        if ns.domain == NSURLErrorDomain {
            switch ns.code {
            case NSURLErrorServerCertificateUntrusted, NSURLErrorSecureConnectionFailed, NSURLErrorClientCertificateRejected:
                return .certificate(cause: .notTrusted)
            case NSURLErrorServerCertificateHasBadDate: return .certificate(cause: .expired)
            case NSURLErrorServerCertificateNotYetValid: return .certificate(cause: .appliesNotYet)
            case NSURLErrorServerCertificateHasUnknownRoot: return .certificate(cause: .notTrusted)
            default: return .network(code: Int32(ns.code))
            }
        }
        switch error as? JellyfinError {
        case .notAuthenticated?: return .notAuthenticated
        case .twoFactor?: return .twoFactor
        case .http(let status, _)?: return .http(status: UInt16(clamping: status))
        // The client wraps a URLError as `.network(code:)`: the core words its cause ("no server at this address").
        case .network(let code)?: return .network(code: Int32(clamping: code))
        // A certificate the client already classified (self-signed, expired, wrong name): its own card, not "unreachable".
        case .certificate(let reason)?:
            switch reason {
            case .notTrusted: return .certificate(cause: .notTrusted)
            case .expired: return .certificate(cause: .expired)
            case .appliesNotYet: return .certificate(cause: .appliesNotYet)
            case .otherAddress: return .certificate(cause: .otherAddress)
            default: return .certificate(cause: .otherwise)
            }
        default: break
        }
        return .other(text: error.localizedDescription)
    }
}

extension View {
    /// Searches the local network while the first page of the sign-in stands on screen; not in the background.
    func searchesNetwork(for run: LoginFlowRun) -> some View { modifier(NetworkSearchWhileChoosing(run: run)) }
}

private struct NetworkSearchWhileChoosing: ViewModifier {
    let run: LoginFlowRun
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        let searching = NetworkSearch.available && run.state.step == .welcome && phase != .background
        content.task(id: searching) { if searching { await run.searchNetwork() } }
    }
}

extension SwiftlyCore.LoginPlexServer {
    /// What a server row of the Plex sign-in says under the name, in order of urgency: running now, did not answer, then the
    /// plain facts (whose, where).
    var rowLine: Text {
        if connecting { return Text("Verbinden…") }
        if unreachable { return Text("Antwortet gerade nicht. Versuch es noch mal.") }
        let owner = sharedBy.map { String(localized: "Von \($0) freigegeben") } ?? String(localized: "Dein Server")
        let place = !online ? String(localized: "laut Plex offline") : local ? String(localized: "im WLAN") : String(localized: "über das Internet")
        return Text(verbatim: "\(owner) · \(place)")
    }
}

extension SwiftlyCore.LoginFlowState {
    /// The Plex account has no server: a problem page instead of an empty list (title and sentence come from the core).
    var noPlexServer: Bool { step == .plexServers && servers.isEmpty }
}
#endif
