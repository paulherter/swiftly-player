import Foundation
import JellyfinKit
import Observation
import class SwiftlyCore.ProtectedSettings


/// The Seerr integration, as seen by the UI.
///
/// **An add-on, not a foundation.** Users without it should see nothing of it:
/// no empty section, no greyed-out button, no hint that they are missing
/// something. So this model mainly answers one question that all views ask:
/// ``verbunden``.
///
/// **And it never holds up search.** Search runs the own library and Seerr side
/// by side; if Seerr returns nothing or returns late, what the own server has
/// still shows immediately. An add-on must never block the core.
@MainActor
@Observable
final class SeerrModel {

    /// Where the credentials live. Separate key so signing out of Jellyfin does
    /// not take the Seerr login along; they are two services.
    private static let key = "seerr"

    /// **Seerr is tied to the server.** The identity (`Session.serverIdentity`: address of a
    /// Jellyfin server, machine of a Plex one) of the server the currently loaded account
    /// belongs to; each has its own keychain entry.
    private(set) var server: String?
    /// The media server user the session belongs to. **The session is tied to the profile, not only to the server**:
    /// the core names the slot (`seerrSessionSlot`), so another profile of the same server never reads this cookie.
    private(set) var profile: String?
    /// The Keychain slot of the active profile's session; it changes with the account.
    var key: String {
        guard let server, let profile, !profile.isEmpty else { return Self.key }
        return SeerrSlots.session(server: server, user: profile)
    }
    /// The slot of the earlier version (one session per server, shared by all its profiles).
    private func serverSlot(_ server: String) -> String { Self.key + "|" + server }

    private(set) var access: SeerrAccess?
    /// What the last check (or sign-in) found. `.unreachable` is not an expired session.
    private(set) var sessionState = SeerrSessionState.invalid {
        didSet {
            // The moment the session is valid the discover rails are read once, so the core's stash has them when Search opens.
            if sessionState == .valid, oldValue != .valid { warmDiscover() }
            if sessionState != .invalid { refused = false }
        }
    }
    var carries: Bool { sessionState == .valid }
    private(set) var error: String?

    /// Is a sign-in running? The view disables its button while it is.
    private(set) var reportAn = false

    /// The Engine's admin switch "Anfragen" (core `ServerFacts`); true for every other server. When false the whole
    /// requests side (tab, Start row, search section) reads as not connected.
    private(set) var requestsEnabled = true
    func setRequestsEnabled(_ on: Bool) { if requestsEnabled != on { requestsEnabled = on } }
    /// The last check found the stored session gone and signing in again did not bring it back: the requests side
    /// hides until a sign-in works (a stored address alone is no sign-in).
    private(set) var refused = false
    var connected: Bool { access != nil && requestsEnabled && !refused }
    var address: String? { access?.address.absoluteString }

    /// The core's Seerr for the stored connection (search, detail, request, session check).
    /// The core's Seerr for the person page; `nil` when not connected.
    var coreClient: SeerrCore.Client? { client }

    private var client: SeerrCore.Client? {
        access.map { SeerrCore.model($0) }
    }

    /// Connecting or disconnecting here; the settings sync takes it to the other devices.
    @ObservationIgnored var changed: (() -> Void)?

    /// The media server's signed-in user name (set by the app model); Seerr signs in with the same account.
    @ObservationIgnored var userName: (() -> String?)?
    /// The signed-in media server's client (set by the app model); the Seerr screens ask it which library
    /// item has a TMDB id and for a new scan (``JellyfinSeerrLibrary``).
    /// The media server's address (set by the app model); the automatic mode looks for Seerr next to it.
    @ObservationIgnored var mediaAddress: (() -> String?)?
    @ObservationIgnored var mediaServer: (@MainActor @Sendable () -> (any MediaServer)?)?

    /// The Seerr screens' shared connection, one per stored connection: a disconnect, a new sign-in or a
    /// server switch gives the next call a fresh one. Without a connection it is an empty hub
    /// (`available()` is false), so a view may always ask it.
    var hub: SeerrCore.Hub {
        if let made = hubMade, made.access == access { return made.hub }
        let library = JellyfinSeerrLibrary(server: { [weak self] in self?.mediaServer?() })
        let hub = SeerrCore.hub(access: access, library: library)
        hubMade = (access, hub)
        return hub
    }
    @ObservationIgnored private var hubMade: (access: SeerrAccess?, hub: SeerrCore.Hub)?
    /// The media server account's password for the automatic sign-in: one Keychain slot per server and user, read only
    /// when a sign-in is needed. `nil` while the server or the user is not known.
    var passwordSource: KeychainSeerrPassword? {
        guard let server, let user = userName?(), !user.isEmpty else { return nil }
        return KeychainSeerrPassword(server: server, user: user)
    }

    /// Is the signed-in media server account an administrator? Only an admin types the Seerr address (once per server).
    @ObservationIgnored var isAdmin: (@MainActor () async -> Bool)?
    /// The plex.tv token of a Plex media server account (the "Mit Plex" way); `nil` for Jellyfin and Emby.
    @ObservationIgnored var plexToken: (() -> String?)?
    /// The core the silent move runs on (the tests put a scripted server behind it).
    @ObservationIgnored var moveCore: @MainActor () -> SeerrCore.RawCore = { AppCore.shared.raw }
    /// The first Seerr requests of a start wait here while the move is decided.
    @ObservationIgnored let start = SeerrStartGate()
    /// The suffix of this server's settings (`Session.serverSuffix`): the key `seerrServer` + suffix holds where Seerr is.
    @ObservationIgnored var serverSuffix: (() -> String?)?

    /// Where Seerr is for this server (address and gateway headers as the core's JSON; no session), in the Keychain. Set up once by the
    /// admin; every profile of the server only signs in. Synced per server (`SettingsSync`, key `seerrServer`).
    var serverConfig: String? {
        guard let suffix = serverSuffix?(),
              let data = ProtectedSettings.shared.data("seerrServer" + suffix) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// Deletes the stored address of this server (and so, through the settings sync, the one on the media server).
    /// The sync sees the removed setting itself; ``changed`` would stamp the session as well.
    func forgetServerConfig() {
        guard let suffix = serverSuffix?() else { return }
        ProtectedSettings.shared.set(nil, "seerrServer" + suffix)
    }

    init() { access = loaded() }

    /// **From another device, through the settings sync.** `nil` is a disconnect made
    /// there. Not reported back as a change of this device's.
    func adopt(_ new: SeerrAccess?) {
        guard new != access else { return }
        if let old = access?.address, old != new?.address { Self.cookiesForget(for: old) }
        if let new { secure(new) } else { Keychain.delete(key: key); passwordSource?.forget() }
        access = new
        sessionState = .invalid
        error = nil
        // An http session of a device that has not moved yet: it moves here before anything asks with it.
        let round = needsHTTPS ? start.begin() : nil
        if new != nil { Task { await lookUp(deciding: round) } }
    }

    #if DEBUG
    /// `-SwiftlyFixtureSeerr` (`LiveRun`): the fixture server's Seerr, in memory only (no Keychain, no
    /// settings sync). The session is checked like a stored one. `lookUp: false` only sets the connection, the way the
    /// Keychain does it at launch (the caller checks the session later), so the Start page sees "connected" at once.
    func adoptFixture(_ new: SeerrAccess, lookUp check: Bool = true) {
        access = new
        sessionState = .invalid
        error = nil
        // As at a real launch (`serverSwitched`): closed before anyone can ask, until the caller's `lookUp()` has decided.
        if needsHTTPS { _ = start.begin() }
        if check { Task { await lookUp() } }
    }

    /// `-SwiftlyFixtureSeerrAddress` (`LiveRun`): the stored address of this server, as the search of an earlier version left it.
    func adoptFixtureLeftover(address: String) {
        guard let suffix = serverSuffix?(),
              let config = try? JSONSerialization.data(withJSONObject: ["address": address, "source": "found"]) else { return }
        ProtectedSettings.shared.set(config, "seerrServer" + suffix)
    }
    #endif

    /// **The Engine is its own request server**. It serves Seerr's `/api/v1` itself
    /// and takes the account's own token as the `connect.sid` session, so no Seerr address and no second sign-in. In memory
    /// only: not stored, not synced; a Seerr the person connected by hand keeps the upper hand.
    func useEngine(address: URL, token: String) {
        guard access == nil || access?.address == address else { return }
        let new = SeerrAccess(address: address, cookie: "connect.sid=\(token)")
        guard new != access else { return }
        access = new
        sessionState = .invalid
        error = nil
        Task { await lookUp() }
    }

    /// When switching to an account on another server, that server's credentials
    /// apply.
    ///
    /// On first call, credentials from before the second server was added move
    /// over to the server that is then active, which is the one they belonged to.
    func serverSwitched(_ identity: String?, user: String?) {
        let new = identity
        guard new != server || user != profile else { return }
        server = new
        profile = user
        // Every profile has its own password: one stored for the whole server is dropped, each profile asks once.
        if let new { Keychain.delete(key: KeychainSeerrPassword.legacySlot(server: new)) }
        #if DEBUG
        // `-SwiftlySeerrReset` (the sign-in live tests): every run starts without a session, password or stored address.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlySeerrReset"), let new {
            Keychain.delete(key: serverSlot(new))
            Keychain.delete(key: key)
            Keychain.delete(key: KeychainSeerrPassword.legacySlot(server: new))
            if let suffix = serverSuffix?() { ProtectedSettings.shared.set(nil, "seerrServer" + suffix) }
        }
        #if DEBUG
        // `-SwiftlySeerrPassword <pw>` (proof runs, own bundle id): the media server account's password for the automatic
        // sign-in, as the media server sign-in would have kept it.
        if let at = ProcessInfo.processInfo.arguments.firstIndex(of: "-SwiftlySeerrPassword"),
           at + 1 < ProcessInfo.processInfo.arguments.count {
            keep(password: ProcessInfo.processInfo.arguments[at + 1])
        }
        #endif
        #endif
        // A session from before profiles were told apart goes to the profile signed in at the first start after the
        // update (and only to it): the old key is gone afterwards.
        // Only when there really is none: an unreadable entry would be written over by the old one.
        if let new, user?.isEmpty == false, let none = try? Keychain.find(key: key) == nil, none {
            if let old = Keychain.load(key: serverSlot(new)) ?? Keychain.load(key: Self.key) {
                try? Keychain.save(old, key: key)
                Keychain.delete(key: serverSlot(new))
                Keychain.delete(key: Self.key)
            }
        }
        access = loaded()
        sessionState = .invalid
        refused = false
        error = nil
        // The first requests wait when the session may move to https first; the gate closes before anyone can ask.
        let round = needsHTTPS ? start.begin() : nil
        if round == nil { start.skip() }
        // Checked at once, so a session that is gone hides the requests side instead of showing an empty page.
        if access != nil { Task { await lookUp(deciding: round) } }
    }

    // MARK: Verbinden

    /// Sign in and store the credentials.
    ///
    /// **The username comes from the Jellyfin sign-in**; the user types the
    /// password. We do not have it and that should stay so. It is not stored
    /// either: only the session that Seerr issues is kept.
    ///
    /// `headers` are the custom headers from "Advanced", for a proxy in front of
    /// Seerr. They end up in the credentials, hence in the keychain.
    func linkUp(address typedInput: String, user: String, password: String,
                   headers: [OwnHeader] = []) async {
        error = nil
        // **Two addresses when the scheme was guessed.**
        //
        // There used to be one. If the guess was wrong, sign-in ran into a timeout
        // and the user had to type `https://` themselves. The media server already
        // falls back to the other scheme in that case; Seerr now does too. If the
        // user typed the scheme, there is no second attempt: that is a decision.
        guard TypedAddress.seerrIsReadable(typedInput) else {
            error = String(localized: "Das ist keine gültige Adresse.")
            return
        }
        reportAn = true
        defer { reportAn = false }

        do {
            // The core tries the addresses in turn (the second only after a network error), keeps the
            // first failure when the second only trips over the scheme or a refused redirect, and words it.
            let new = try await SeerrCore.signIn(typed: typedInput, user: user, password: password,
                                                 headers: headers)
            secure(new)
            // The same password signs in again when the session expires (Keychain, this device only).
            if isAccount(user) { keep(password: password) }
            access = new
            sessionState = .valid
            error = nil
            changed?()
        } catch {
            self.error = readableError(error)
        }
    }

    /// The core's sign-in screen ended in a session: keep it (Keychain), store the per-server configuration it hands
    /// back (the admin's first sign-in) and tell the settings sync. `password` is kept only for the media server
    /// account, so it can sign in again by itself when the session expires.
    func signedIn(_ new: SeerrAccess, serverConfig: String?, password: String?) {
        if let password { keep(password: password) }
        take(new, serverConfig: serverConfig)
        changed?()
    }

    /// The app moved an http session to Seerr on https by itself (the start, or the Seerr page when it opens). Every device moves
    /// by itself. Told to the sync, the others would take the address without a cookie and lose their session.
    func moved(_ new: SeerrAccess, serverConfig: String?) {
        take(new, serverConfig: serverConfig)
        if let server, let profile { SeerrSlots.ownDoing(server: server, user: profile) }
    }

    /// Whether `name` is the media server account's own: only its password is kept, in the account's slot (the core's rule).
    func isAccount(_ name: String) -> Bool {
        SeerrCore.isAccount(name, of: userName?() ?? "")
    }

    private func take(_ new: SeerrAccess, serverConfig: String?) {
        secure(new)
        if let serverConfig, let suffix = serverSuffix?() {
            ProtectedSettings.shared.set(Data(serverConfig.utf8), "seerrServer" + suffix)
        }
        access = new
        sessionState = .valid
        error = nil
    }

    /// The app gives the session up by itself (an address the automatic mode does not use any more). Nobody signed out:
    /// the password stays, and the settings sync never reports it (``SeerrSlots/ownDoing(server:user:)``), because a disconnect
    /// deletes the password on the other devices (``adopt(_:)``).
    func dropSession() {
        if let address = access?.address { Self.cookiesForget(for: address) }
        Keychain.delete(key: key)
        if let server, let profile { SeerrSlots.ownDoing(server: server, user: profile) }
        access = nil
        sessionState = .invalid
        error = nil
    }

    /// Disconnect by hand. Our side only; everything stays as it is at Seerr itself.
    func disconnect() {
        // Also the connection cookie, not just the stored credentials:
        // a still-valid session in memory stops Seerr from issuing a new one on the
        // next sign-in (see `Seerr.cookiesForget`).
        if let address = access?.address { Self.cookiesForget(for: address) }
        Keychain.delete(key: key)
        passwordSource?.forget()
        access = nil
        sessionState = .invalid
        error = nil
        changed?()
    }

    /// When opening settings: is the session still valid?
    ///
    /// Sessions expire, and the user should see that on the row rather than only
    /// on the next request.
    func lookUp() async { await lookUp(deciding: needsHTTPS ? start.begin() : nil) }

    private func lookUp(deciding round: Int?) async {
        let moved = await moveToHTTPS()
        if let round { start.end(round) }
        if moved { return }
        guard let client, let asked = access else { return }
        let started = key
        let found = (try? await client.applies()).map(SeerrCore.session) ?? .unreachable
        // Another account, another session or a disconnect came in between: the answer is not about it.
        guard started == key, access == asked else { return }
        sessionState = found
        if sessionState == .invalid { await signInAgain() }
        guard started == key, access != nil else { return }
        refused = sessionState == .invalid
    }

    private var needsHTTPS: Bool {
        guard let access else { return false }
        return SeerrCore.needsHTTPS(
            instead: access, mediaAddress: mediaAddress?(), config: serverConfig,
            mode: UserDefaults.standard.string(forKey: "seerrModus" + (serverSuffix?() ?? "")))
    }

    /// A session an earlier search left on http next to a media server on https: when Seerr is on https too, the app moves
    /// there without a word. When Seerr there takes neither the session nor the account, the session is given up and the Seerr
    /// page asks; the stored password stays. No Seerr on https, or no answer: everything stays as it is.
    private func moveToHTTPS() async -> Bool {
        guard needsHTTPS, let stored = access, let server else { return false }
        let started = key
        let end = await SeerrCore.onHTTPS(
            instead: stored, server: server, mediaAddress: mediaAddress?(), config: serverConfig, user: userName?(),
            secret: passwordSource, plexToken: plexToken?(), core: moveCore())
        // Another account, or a sign-in by hand, came in between: it has its own check.
        guard started == key, access == stored else { return true }
        switch end {
        case .moved(let new, let config): moved(new, serverConfig: config)
        case .signInAgain: dropSession()
        case .unchanged: return false
        }
        return true
    }

    /// The password was saved again, or the Seerr page opened: the next start tries the move again.
    func moveRetry() {
        guard let server else { return }
        SeerrCore.moveRetry(server: server, user: userName?() ?? "", core: moveCore())
    }

    private func keep(password: String) {
        passwordSource?.remember(password: password)
        moveRetry()
    }

    /// Seerr is set up but its session is gone: sign in again with the media server's account. Without a
    /// stored password nothing happens (the row asks for the manual sign-in); a refusal is shown, not retried.
    private func signInAgain() async {
        guard let stored = access, let user = userName?(), !user.isEmpty else { return }
        guard let secret = passwordSource else { return }
        // Not over http when the media server is on https, unless the address was typed: then the row asks by hand.
        guard SeerrCore.mayUsePassword(
            mediaAddress: mediaAddress?(), config: serverConfig, address: stored.address) else { return }
        let started = key
        let result = await SeerrCore.autoSignIn(
            stored: stored, user: user, secret: secret, headers: stored.headers)
        guard started == key, access == stored else { return }
        switch result {
        case .signedIn(let new):
            secure(new)
            access = new
            sessionState = .valid
            error = nil
            changed?()
        case .rejected(let message): error = message
        case .unreachable: sessionState = .unreachable
        case .noPassword, .notConfigured: break
        }
    }

    // MARK: Using

    /// Search, **without throwing and without blocking.**
    func searching(_ term: String) async -> [SeerrHit] {
        guard let client, DisplayRules.searchTermFits(term) else { return [] }
        return ((try? await client.search(term: term)) ?? []).map(SeerrCore.hit)
    }

    /// What a person has done as far as Seerr knows, for "Can be requested" on
    /// their page. Does not throw, like `searching`.
    func filmography(person tmdb: Int) async -> [SeerrHit] {
        guard let client else { return [] }
        return ((try? await client.filmography(personTmdb: Int64(tmdb))) ?? []).map(SeerrCore.hit)
    }

    /// Description, rating and seasons, for a title's page.
    func detail(_ hit: SeerrHit) async -> SeerrDetail? {
        guard let client else { return nil }
        guard let detail = try? await client.detail(art: hit.art, id: Int64(hit.id)) else { return nil }
        return SeerrCore.detail(detail)
    }

    /// Requests. This one throws: the user pressed the button.
    func askFor(_ hit: SeerrHit, seasons: [Int]? = nil) async throws {
        guard let client else { throw JellyfinError.notAuthenticated }
        try await SeerrCore.askFor(client, art: hit.art, id: hit.id, seasons: seasons)
    }

    /// Removes the platform's cookies of the Seerr address (a valid session in memory would stop Seerr from
    /// issuing a new one on the next sign-in).
    private static func cookiesForget(for address: URL) {
        SeerrCore.cookiesForget(for: address)
    }

    // MARK: Ablage

    private func loaded() -> SeerrAccess? {
        guard let data = Keychain.load(key: key) else { return nil }
        return try? JSONDecoder().decode(SeerrAccess.self, from: data)
    }

    private func secure(_ z: SeerrAccess) {
        guard let data = try? JSONEncoder().encode(z) else { return }
        // **In the keychain, not in settings.** The cookie grants access to a
        // service that can request titles.
        try? Keychain.save(data, key: key)
    }
}
