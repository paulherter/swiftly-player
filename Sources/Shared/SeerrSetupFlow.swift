import Foundation
import JellyfinKit
import Observation
import os
import SwiftlyCore

/// The Seerr sign-in page's driver: it forwards fields and taps to the core's `SeerrSetupScreen` and redraws after
/// each await. State, sentences (what failed, why, what to do) and the rules (who is asked for the address, which
/// ways exist) are the core's; this class only keeps the secret store, the per-server setting and the session in the
/// `SeerrModel`, like every other host.
@MainActor
@Observable
final class SeerrSetupFlow {
    typealias Info = SwiftlyCore.SeerrSetupInfo

    private let seerr: SeerrModel
    @ObservationIgnored private let screen: SwiftlyCore.SeerrSetupScreen
    /// What the screen shows now (`info()` of the core, read after every await).
    private(set) var info: Info
    /// A call is on its way; the page shows the loading line instead of the form.
    private(set) var working = false
    /// The first `start` has returned: only then does the page know whether it asks for the address.
    private(set) var opened = false

    /// `screen`: the tests put a scripted server behind it.
    init(seerr: SeerrModel, screen: SwiftlyCore.SeerrSetupScreen = SeerrCore.setup()) {
        self.seerr = seerr
        self.screen = screen
        info = screen.info()
    }

    /// The ways to sign in as rows. "Mit Plex" only where the host has a plex.tv token (a Plex media server account).
    var methods: [SwiftlyCore.SetupMethodRow] {
        info.methods.filter { $0.method != .plex || seerr.plexToken?() != nil }
    }

    /// Opens the screen: the per-server setting and the media server account go in, the core decides what shows
    /// (address field, "Anmelden" only, one sentence) and signs in by itself where Seerr allows it.
    func open() async {
        let admin = await seerr.isAdmin?() ?? true
        working = true
        // This call does not know the media server's address: the password stays here where it may not go by itself.
        let engine = seerr.engine?()?.address.absoluteString
        let config = engine.map { SwiftlyCore.SeerrAutomatic.configAtEngine($0, config: seerr.serverConfig) } ?? seerr.serverConfig
        let may = SwiftlyCore.SeerrAutomatic.mayUsePassword(
            mediaAddress: seerr.mediaAddress?(), config: config, engine: engine != nil) && !seerr.asksFirst
        try? await screen.start(isAdmin: admin, config: config, stored: nil, user: seerr.userName?(),
                           secret: may && !seerr.disconnected ? seerr.passwordSource : nil, plexToken: may && !seerr.disconnected ? seerr.plexToken?() : nil)
        working = false
        opened = true
        refresh()
        adoptIfConnected(password: nil)
    }

    /// One sign-in. `address` and `headers` count only where the core asks for the address (the admin's first one);
    /// `name` is the Jellyfin name or the Seerr e-mail.
    func signIn(_ method: SwiftlyCore.SignInMethod, address: String, headers: [HeaderRow],
                name: String, password: String) async {
        let screen = self.screen
        let own = headers.headers.map { SwiftlyCore.OwnHeader(name: $0.name, value: $0.value) }
        let token = seerr.plexToken?() ?? ""
        let account = seerr.key
        working = true
        let call = Task {
            switch method {
            case .jellyfin: try? await screen.signInJellyfin(typed: address, headers: own, user: name, password: password)
            case .local: try? await screen.signInLocal(typed: address, headers: own, email: name, password: password)
            case .plex: try? await screen.signInPlex(typed: address, headers: own, token: token)
            }
        }
        // The core moved to "signing in" before it asked the network: show its loading line meanwhile.
        await Task.yield()
        refresh()
        await call.value
        working = false
        refresh()
        // Another account is active by now: the answer is not for it.
        guard seerr.key == account else { return }
        // Another name's password would take the place of the account's own one, and its Jellyfin account is not this one's.
        adoptIfConnected(password: method == .jellyfin && seerr.isAccount(name) ? password : nil,
                         own: method == .local || method == .jellyfin && !seerr.isAccount(name))
    }

    /// What the settings page's status row and mode picker show (the core's `link()`, read after every await).
    private(set) var link: SwiftlyCore.SeerrLinkInfo?

    /// The stored session got no answer, and the page offers the address Seerr is at now: its form shows although a session is
    /// still stored.
    var offersMove: Bool {
        guard let link, link.asksPassword, let there = link.address, let stored = seerr.address else { return false }
        return there != stored
    }

    /// Opens the settings page in a mode: the stored session is checked, Seerr is looked for next to the media server
    /// (automatic, nothing set up yet) and signed in with the media server account; the core's status says how it ended.
    func openLinked(mode: SwiftlyCore.SeerrMode) async {
        seerr.moveRetry()
        let admin = await seerr.isAdmin?() ?? true
        working = true
        refresh()
        var kept = false
        var before: JellyfinKit.SeerrAccess?
        // Once more when the stored session changed while Seerr was answering (the silent move, another device).
        for _ in 0..<2 where !kept {
            let account = seerr.key
            before = seerr.access
            let disconnected = seerr.disconnected
            try? await screen.startLinked(
                start: SwiftlyCore.SeerrLinkStart(
                    mode: mode, mediaAddress: seerr.mediaAddress?(), isAdmin: admin, config: seerr.serverConfig,
                    stored: before.map(SeerrCore.connection), user: seerr.userName?(), plexToken: disconnected ? nil : seerr.plexToken?(),
                    mediaIsEngine: seerr.engine?() != nil, ownAccount: seerr.asksFirst),
                secret: disconnected ? nil : seerr.passwordSource)
            guard seerr.key == account else { break }
            // What the page ended with counts only for the session it was opened with, and not after a disconnect meanwhile.
            kept = seerr.access == before && seerr.disconnected == disconnected
        }
        working = false
        opened = true
        refresh()
        guard kept else { return }
        // The automatic mode did not trust what was stored (no origin, or an address of this device, e.g. left by a test run
        // and carried here by the settings sync): delete it, and the session that belongs to it.
        if info.forgetServerConfig { seerr.forgetServerConfig() }
        // Opened with the Engine's own session: a refusal there says nothing about the stored one.
        let drops = info.forgetSession && before.map(seerr.isEngineSession) != true
        if drops { seerr.dropSession() }
        adoptIfConnected(password: nil, unlessSameAs: before)
        dropped = drops && seerr.access == nil
        // Its Seerr did not take the session: the Engine answers now, and the page opens on that.
        if info.phase != .connected, await seerr.proveOwn(refusedOnPage: true) { await openLinked(mode: mode) }
    }

    /// Opening the page dropped the session; the page's form is this flow's, so the page need not open again for that.
    @ObservationIgnored private var dropped = false
    /// True once after such a drop.
    func takeDropped() -> Bool {
        defer { dropped = false }
        return dropped
    }

    /// "Verbindung trennen": the core's status moves, the stored session goes.
    func disconnect() {
        _ = screen.disconnect()
        seerr.disconnect()
        refresh()
    }

    /// "Adresse ändern": the form asks for the address. A session in use stays until a sign-in elsewhere worked.
    func editAddress() {
        _ = screen.editAddress()
        refresh()
    }

    private func refresh() {
        info = screen.info()
        let next = screen.link()
        // One line per change of the status row, so the cause of a failed automatic sign-in can be read from the device
        // (state, mode and the core's sentence; never an address, password or token).
        if next.state != link?.state || next.asksAddress != link?.asksAddress || next.asksPassword != link?.asksPassword {
            Self.log.info("seerr link state=\(String(describing: next.state), privacy: .public) mode=\(String(describing: next.mode), privacy: .public) asksAddress=\(next.asksAddress, privacy: .public) asksPassword=\(next.asksPassword, privacy: .public) detail=\(next.detail ?? "-", privacy: .public)")
        }
        link = next
    }
    private static let log = Logger(subsystem: "de.paulherter.swiftly", category: "seerr")

    /// `own`: a sign-in by hand, with another Seerr account than the media server account's own or not; `nil` when the page only opened.
    private func adoptIfConnected(password: String?, own: Bool? = nil, unlessSameAs before: JellyfinKit.SeerrAccess? = nil) {
        guard info.phase == .connected, let made = screen.connection(), let access = SeerrCore.access(made) else { return }
        // The Engine's own session is the account's; it is never stored.
        if seerr.isEngineSession(access) { return }
        // The page opened on a session that is still good: nothing new to keep, nothing to sync.
        if let before, before == access, info.serverConfig == nil { return }
        if info.moved {
            seerr.moved(access, serverConfig: info.serverConfig)
            return
        }
        seerr.signedIn(access, serverConfig: info.serverConfig, password: password, own: own)
    }
}
