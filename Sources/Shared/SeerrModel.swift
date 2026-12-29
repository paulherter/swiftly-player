import Foundation
import JellyfinKit
import Observation
import class SwiftlyCore.ProtectedSettings
import enum SwiftlyCore.SessionOwner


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

    private(set) var access: SeerrAccess? {
        didSet { if access.map(isEngineSession) != true { aside = nil } }
    }
    /// The stored session of a Seerr of one's own that refused it, while the Swiftly Engine answers in its place
    /// (``useEngine(address:token:)``). It stays in the Keychain and in the settings sync, and the next start asks it anew.
    private(set) var aside: SeerrAccess?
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
    /// The Swiftly Engine whose own word `requestsEnabled` is; `nil` while the Engine in front has not answered.
    private(set) var requestsSaidBy: URL?
    func setRequestsEnabled(_ on: Bool, saidBy engine: URL? = nil) {
        if requestsEnabled != on { requestsEnabled = on }
        if requestsSaidBy != engine { requestsSaidBy = engine }
    }
    /// Whether the settings show the "Anfragen" switch and the Seerr row. A Swiftly Engine has them once it says that requests work
    /// there; until its first answer only a Seerr of one's own does. Every other server has them: Seerr is connected there.
    var requestsOffered: Bool {
        guard requestsEnabled else { return false }
        guard let seat = engine?() else { return true }
        return requestsSaidBy == seat.address || access != nil
    }
    /// The last check found the stored session gone and signing in again did not bring it back: the requests side
    /// hides until a sign-in works (a stored address alone is no sign-in). At a Swiftly Engine that offers requests, the Engine
    /// answers instead.
    private(set) var refused = false
    var connected: Bool { access != nil && requestsEnabled && !refused }
    var address: String? { access?.address.absoluteString }

    /// The core's Seerr for the stored connection (search, detail, request, session check).
    /// The core's Seerr for the person page; `nil` when not connected.
    var coreClient: SeerrCore.Client? { client }

    private var client: SeerrCore.Client? {
        access.map { SeerrCore.model($0, core: moveCore()) }
    }

    /// Connecting or disconnecting here; the settings sync takes it to the other devices.
    @ObservationIgnored var changed: (() -> Void)?
    /// Whether the account still awaits its server's Seerr settings: the settings sync has not met them yet, or a sign-out took them
    /// off this device (set by the sync).
    @ObservationIgnored var settingsAwaited: (() -> Bool)?

    /// ``changed`` for a session the app made by itself. While ``settingsAwaited`` it is noted as the app's own doing: the sync then lets
    /// the server's connection win. `continues`: it signed in again to the Seerr the account had here; a person's stays theirs.
    private func changedByApp(continues: Bool) {
        guard let server, let profile else { changed?(); return }
        let byPerson = continues && UserDefaults.standard.double(forKey: SeerrSlots.time(server: server, user: profile)) > 0
        changed?()
        if !byPerson, settingsAwaited?() == true { SeerrSlots.ownDoing(server: server, user: profile) }
    }

    /// The media server's signed-in user name (set by the app model); Seerr signs in with the same account.
    @ObservationIgnored var userName: (() -> String?)?
    /// The signed-in media server's client (set by the app model); the Seerr screens ask it which library
    /// item has a TMDB id and for a new scan (``JellyfinSeerrLibrary``).
    /// The media server's address (set by the app model); the automatic mode looks for Seerr next to it.
    @ObservationIgnored var mediaAddress: (() -> String?)?
    /// Tells a hub which media server the account is on (set by the app model): the core offers "Vom Server löschen" by it.
    /// On every use of the hub, since a server stored as Jellyfin may be recognised as an Engine later.
    @ObservationIgnored var tellMediaServer: ((SeerrCore.Hub) -> Void)?
    /// The servers this device knows as Swiftly Engines, of every account (set by the app model): a Seerr address typed next to
    /// a Plex server may be one of them.
    @ObservationIgnored var knownEngines: (() -> [String])?
    @ObservationIgnored var mediaServer: (@MainActor @Sendable () -> (any MediaServer)?)?

    /// The Seerr screens' shared connection, one per stored connection: a disconnect, a new sign-in or a
    /// server switch gives the next call a fresh one. Without a connection it is an empty hub
    /// (`available()` is false), so a view may always ask it.
    var hub: SeerrCore.Hub {
        if let made = hubMade, made.access == access {
            tellMediaServer?(made.hub)
            return made.hub
        }
        let library = JellyfinSeerrLibrary(server: { [weak self] in self?.mediaServer?() })
        let hub = SeerrCore.hub(access: access, library: library, engines: knownEngines?() ?? [])
        hubMade = (access, hub)
        tellMediaServer?(hub)
        return hub
    }
    @ObservationIgnored private var hubMade: (access: SeerrAccess?, hub: SeerrCore.Hub)?
    /// The media server account's password for the automatic sign-in: one Keychain slot per server and user, read only
    /// when a sign-in is needed. `nil` while the server or the user is not known.
    var passwordSource: KeychainSeerrPassword? {
        guard let server, let user = userName?(), !user.isEmpty else { return nil }
        return KeychainSeerrPassword(server: server, user: user)
    }

    /// Whether the person uses another Seerr account than the media server account's own (e-mail and password, say). Until another
    /// sign-in by hand or a disconnect the media server account then never takes its place by itself: a session that ends leaves
    /// "not signed in". `nil`: nobody noted it (a session from an earlier version), see ``asksFirst``.
    private(set) var ownAccount: Bool? {
        get { ownAccountSlot.flatMap { UserDefaults.standard.object(forKey: $0) as? Bool } }
        set {
            guard let key = ownAccountSlot else { return }
            if let newValue { UserDefaults.standard.set(newValue, forKey: key) } else { UserDefaults.standard.removeObject(forKey: key) }
        }
    }

    private var ownAccountSlot: String? {
        guard let server, let profile, !profile.isEmpty else { return nil }
        return SeerrSlots.ownAccount(server: server, user: profile)
    }

    /// The user id Seerr would know the media server account by (set by the app model). `nil` where it knows nobody by one: only
    /// Jellyfin, and no Swiftly Engine. There everything goes as ever.
    @ObservationIgnored var mediaUser: (() -> String?)?

    /// Whether nothing may sign in to Seerr by itself: the person uses another Seerr account, or a session is stored of which nobody
    /// knows whose it is. The last answer Seerr gave it may say so, and that is kept then. `false` without a session: a new device
    /// signs in as ever.
    var asksFirst: Bool {
        if let ownAccount { return ownAccount }
        guard let mediaUser = self.mediaUser?(), !mediaUser.isEmpty, let access, !access.cookie.isEmpty else { return false }
        let owner = moveCore().seerrSessionOwner(connection: SeerrCore.connection(access), mediaUser: mediaUser)
        learn(owner)
        return owner != .mediaAccount
    }

    /// Seerr said whose account the stored session is. Kept once: what a sign-in noted stands, and an answer that does not say it
    /// changes nothing.
    private func learn(_ owner: SwiftlyCore.SessionOwner) {
        if owner != .unknown, ownAccount == nil { ownAccount = owner == .another }
    }

    /// The app is about to keep `new` by itself: with another cookie than the stored one the media server account signed in; what is
    /// noted already stands.
    private func signedInByItself(_ new: SeerrAccess) {
        if new.cookie != access?.cookie { learn(.mediaAccount) }
    }

    /// Whether a person disconnected Seerr, here or on another device, and nobody has signed in since: then the password signs
    /// nobody in by itself. A session the app gave up leaves a time below zero instead (``SeerrSlots/ownDoing(server:user:)``).
    var disconnected: Bool {
        guard access == nil, let server, let profile else { return false }
        return UserDefaults.standard.double(forKey: SeerrSlots.time(server: server, user: profile)) > 0
    }

    /// The Swiftly Engine the account is on, with the account's token (set by the app model); `nil` for every other server.
    @ObservationIgnored var engine: (() -> (address: URL, token: String)?)?

    /// Is the signed-in media server account an administrator? Only an admin types the Seerr address (once per server).
    @ObservationIgnored var isAdmin: (@MainActor () async -> Bool)?
    /// The plex.tv token of a Plex media server account (the "Mit Plex" way); `nil` for Jellyfin and Emby.
    @ObservationIgnored var plexToken: (() -> String?)?
    /// The core the stored connection and its silent sign-in run on (the tests put a scripted server behind it).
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
        // Disconnected there, and nothing is connected here: nothing signs in by itself any more either.
        if new == nil, access == nil { passwordSource?.forget(); ownAccount = nil }
        guard new != access else { return }
        // The account's own Engine is nobody's Seerr (F-611): it answers by itself, and a Seerr of one's own stays.
        if let new, isAtOwnEngine(new) { return access == nil ? backToEngine() : () }
        if let aside {
            if new == aside { return }
            // Disconnected there: the stored one goes, the Engine goes on.
            if new == nil {
                Self.cookiesForget(for: aside.address)
                Keychain.delete(key: key); passwordSource?.forget(); ownAccount = nil
                self.aside = nil
                return
            }
        }
        // The Engine's own session is none of the stored ones: what happened to those elsewhere does not end it.
        if let access, isEngineSession(access), new == nil || new?.address == access.address { return }
        if let old = access?.address, old != new?.address { Self.cookiesForget(for: old) }
        if let new { secure(new) } else { Keychain.delete(key: key); passwordSource?.forget(); ownAccount = nil }
        // A device up to 1.1.1 sent its session along: whose the one before was says nothing about that one, and Seerr's next answer
        // notes it anew. Where Seerr cannot say it (Plex) the note stays, or the media server account would sign in by itself again.
        if let new, !new.cookie.isEmpty, new.cookie != access?.cookie, mediaUser?() != nil { ownAccount = nil }
        access = new
        sessionState = .invalid
        error = nil
        if new == nil { return backToEngine() }
        if leftForEngine() { return }
        // An http session of a device that has not moved yet: it moves here before anything asks with it.
        let round = needsHTTPS ? start.begin() : nil
        Task { await lookUp(deciding: round) }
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
    /// only: not stored, not synced; a Seerr the person connected by hand keeps the upper hand as long as it does not refuse the
    /// session (``refused``): then the Engine answers, and what is stored stays (``aside``). One an earlier search found gives way.
    func useEngine(address: URL, token: String) {
        answering = address
        if givesWay(to: address) { dropSession() }
        // Its own session from before: at another address of it, or with the token before the last sign-in.
        let its = access.map { $0.address == address || isEngineSession($0) } ?? true
        guard its || refused else { return }
        let new = SeerrAccess(address: address, cookie: Self.engineCookie(token))
        guard new != access else {
            // Asked while requests were off, or not reached then.
            if sessionState == .unreachable { Task { await lookUp() } }
            return
        }
        let own = its ? nil : access
        engineSession = new
        access = new
        if let own { aside = own }
        refused = false
        sessionState = .invalid
        error = nil
        Task { await lookUp() }
    }

    /// The Engine that said it answers requests itself (``useEngine(address:token:)``), also while a Seerr of one's own does.
    @ObservationIgnored private var answering: URL?

    /// The connection to a Seerr of one's own ended: from now on the Engine answers again.
    private func backToEngine() {
        guard requestsEnabled, let seat = engine?(), seat.address == answering else { return }
        useEngine(address: seat.address, token: seat.token)
        // The account's own token, and no word about the Seerr before it; the check that just started corrects it.
        refused = false
        sessionState = .valid
    }

    private static func engineCookie(_ token: String) -> String { "connect.sid=\(token)" }

    /// The session ``useEngine(address:token:)`` made last. It is the Engine's also when the account has a new token by now (F-611).
    @ObservationIgnored private var engineSession: SeerrAccess?

    /// Whether this is the Engine's own session (``useEngine(address:token:)``): it is never stored.
    func isEngineSession(_ session: SeerrAccess) -> Bool {
        session == engineSession || engine?().map { Self.engineCookie($0.token) == session.cookie } ?? false
    }

    /// Whether this connection names the Engine the account is on: no Seerr of one's own, whatever session it has.
    func isAtOwnEngine(_ connection: SeerrAccess) -> Bool {
        engine?().map { SeerrCore.isEngine($0.address, at: connection.address) } ?? false
    }

    /// The Engine answers the requests itself: there is no connection a person made, so none to end ("Verbindung trennen"). A Seerr
    /// of one's own can take over ("Adresse ändern").
    var answeredByEngine: Bool { access.map(isEngineSession) ?? false }

    private func givesWay(to engine: URL) -> Bool {
        guard let access else { return false }
        // One stored at the Engine itself, with a session or as the settings sync brought it without: no Seerr of one's own (F-611).
        // Dropped as the app's own doing; an empty connection with a person's time on it would sign the other devices out.
        if SeerrCore.isEngine(engine, at: access.address), !isEngineSession(access) { return true }
        return SeerrCore.givesWay(access, toEngine: engine, config: serverConfig, mode: storedMode)
    }

    /// The account is on a Swiftly Engine and the stored session is one of a Seerr an earlier search found next to it: the
    /// session goes before anything asks with it, and requests go to the Engine. `false`: nothing of that.
    private func leftForEngine() -> Bool {
        guard let seat = engine?(), givesWay(to: seat.address) else { return false }
        dropSession()
        start.skip()
        if requestsEnabled { useEngine(address: seat.address, token: seat.token) }
        return true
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
        if leftForEngine() { return }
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
            ownAccount = !isAccount(user)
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
    /// account, so it can sign in again by itself when the session expires. `own`: whether the person just signed in with
    /// another Seerr account than the media server account's own; `nil` when nobody did by hand.
    func signedIn(_ new: SeerrAccess, serverConfig: String?, password: String?, own: Bool? = nil) {
        if let password { keep(password: password) }
        if let own { ownAccount = own } else { signedInByItself(new) }
        let continues = access?.address == new.address
        take(new, serverConfig: serverConfig)
        if own == nil { changedByApp(continues: continues) } else { changed?() }
    }

    /// The app moved an http session to Seerr on https by itself (the start, or the Seerr page when it opens). Every device moves
    /// by itself. Told to the sync, the others would take the address without a cookie and lose their session.
    func moved(_ new: SeerrAccess, serverConfig: String?) {
        signedInByItself(new)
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
    /// deletes the password on the other devices (``adopt(_:)``). When nobody knows whose account it was, that is noted: this
    /// device would look like a new one from now on and sign in by itself.
    func dropSession() {
        if asksFirst { ownAccount = true }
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
        if let aside { Self.cookiesForget(for: aside.address) }
        Keychain.delete(key: key)
        passwordSource?.forget()
        ownAccount = nil
        access = nil
        sessionState = .invalid
        error = nil
        changed?()
        backToEngine()
    }

    /// When opening settings: is the session still valid?
    ///
    /// Sessions expire, and the user should see that on the row rather than only
    /// on the next request.
    func lookUp() async { await lookUp(deciding: needsHTTPS ? start.begin() : nil) }

    /// At a Swiftly Engine that offers requests: asks about a Seerr of one's own again as long as it has not said that its session is
    /// good (no answer at the start, or a page found it refused). `true`: it refused, and the Engine answers now.
    /// `refusedOnPage`: a page just found no connection there, so what the session said earlier is asked again too.
    @discardableResult
    func proveOwn(refusedOnPage: Bool = false) async -> Bool {
        guard requestsEnabled, let seat = engine?(), seat.address == answering, access != nil, !answeredByEngine,
              refusedOnPage || sessionState != .valid else { return false }
        await lookUp()
        return answeredByEngine
    }

    private func lookUp(deciding round: Int?) async {
        // The account's server turned out to be an Engine since the session was read.
        if leftForEngine() { return }
        let moved = await moveToHTTPS()
        if let round { start.end(round) }
        if moved { return }
        guard let client, let asked = access else { return }
        let started = key
        let mediaUser = self.mediaUser?()
        let answer = try? await client.appliesFor(mediaUser: mediaUser ?? "")
        // Another account, another session or a disconnect came in between: the answer is not about it.
        guard started == key, access == asked else { return }
        if mediaUser != nil, let answer { learn(answer.owner) }
        sessionState = answer.map { SeerrCore.session($0.state) } ?? .unreachable
        if sessionState == .invalid { await signInAgain() }
        guard started == key, access != nil else { return }
        refused = sessionState == .invalid
        if refused, requestsEnabled, let seat = engine?(), seat.address == answering, access?.address != seat.address {
            useEngine(address: seat.address, token: seat.token)
        }
    }

    private var needsHTTPS: Bool {
        guard let access, engine?() == nil else { return false }
        return SeerrCore.needsHTTPS(
            instead: access, mediaAddress: mediaAddress?(), config: serverConfig, mode: storedMode)
    }

    private var storedMode: String? { UserDefaults.standard.string(forKey: "seerrModus" + (serverSuffix?() ?? "")) }

    /// A session an earlier search left on http next to a media server on https: when Seerr is on https too, the app moves
    /// there without a word. When Seerr there takes neither the session nor the account, the session is given up and the Seerr
    /// page asks; the stored password stays. No Seerr on https, or no answer: everything stays as it is.
    private func moveToHTTPS() async -> Bool {
        guard needsHTTPS, let stored = access, let server else { return false }
        let started = key
        let asksFirst = self.asksFirst
        let end = await SeerrCore.onHTTPS(
            instead: stored, server: server, mediaAddress: mediaAddress?(), config: serverConfig, user: userName?(),
            secret: asksFirst ? nil : passwordSource, plexToken: asksFirst ? nil : plexToken?(), core: moveCore())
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
        // What would be kept takes the place of the person's own session.
        guard aside == nil else { return }
        // Another account than the person's own one there would take its place.
        guard !asksFirst || isEngineSession(stored) else { return }
        guard let secret = passwordSource else { return }
        // Not over http when the media server is on https, unless the address was typed: then the row asks by hand.
        guard SeerrCore.mayUsePassword(
            mediaAddress: mediaAddress?(), config: serverConfig, address: stored.address,
            engine: engine?() != nil) else { return }
        let started = key
        let result = await SeerrCore.autoSignIn(
            stored: stored, user: user, secret: secret, headers: stored.headers, core: moveCore())
        guard started == key, access == stored else { return }
        switch result {
        case .signedIn(let new):
            signedInByItself(new)
            secure(new)
            access = new
            sessionState = .valid
            error = nil
            changedByApp(continues: stored.address == new.address)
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
