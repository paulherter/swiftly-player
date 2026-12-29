import Foundation
import JellyfinKit
import Observation
import SwiftlyCore
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

/// **Keeps the synced settings equal across devices** through the Jellyfin account's
/// display preferences. The rules (keys, encoding, who wins) are in the package
/// (`SettingsSync`); this class only watches the device and talks to the server.
///
/// - Starts on every account change (launch, sign-in, switch), when the app
///   comes to the front, every 20 seconds while it is in front, before a title starts, never in the way: everything runs in a task of its own and
///   a failure (offline, old server, no right) is logged quietly and forgotten.
/// - A local change is noticed in `UserDefaults` itself, so the three settings the views
///   keep with `@AppStorage` are covered like the ones in `AppModel`.
/// - After a change it waits two seconds, then fetches, compares and writes.
@MainActor
@Observable
final class SettingsSyncRun {

    private static let onKey = "einstellungenSync"
    private static let timeKey = "einstellungenSyncZeit"
    private static let accountKey = "einstellungenSyncKonto"
    private static let remoteKey = "einstellungenSyncServer"
    /// The account whose user made the change that waits to be sent (the same key as the core's `keys::SET_BY`).
    private static let changedByKey = "einstellungenSyncVorKonto"
    /// The time of a waiting change while another account is signed in, and the server's time an account last agreed on.
    private static func parkedTimeKey(_ account: String) -> String { timeKey + "Parked|" + account }
    private static func remoteKey(_ account: String) -> String { SignOutTraces.serverTimeKey(account) }

    /// The switch in the settings. **On by default.**
    var on: Bool {
        didSet {
            UserDefaults.standard.set(on, forKey: Self.onKey)
            report(on ? .switchOn(now: Date().timeIntervalSince1970) : .switchOff)
            if on { request(after: nil) }
        }
    }

    @ObservationIgnored private weak var model: AppModel?
    @ObservationIgnored private var client: (any DisplayPreferencesServer)?
    @ObservationIgnored private var session: Session?
    @ObservationIgnored private var lastSnapshot: [String: String] = [:]
    @ObservationIgnored private var applying = false
    @ObservationIgnored private var waiting: Task<Void, Never>?
    @ObservationIgnored private var running = false
    @ObservationIgnored private var again = false
    @ObservationIgnored private var lastRun = Date.distantPast
    /// A run of the current account has ended (see `settled`); false again after an account switch.
    @ObservationIgnored private var finishedOnce = false
    @ObservationIgnored private var observers: [NSObjectProtocol] = []

    init() {
        on = UserDefaults.standard.object(forKey: Self.onKey) as? Bool ?? true
    }

    /// Once, at the end of `AppModel.init`.
    func attach(_ model: AppModel) {
        self.model = model
        model.seerr.changed = { [weak self] in self?.seerrChanged() }
        model.seerr.settingsAwaited = { [weak self] in
            guard let self, let session = self.session else { return false }
            return self.awaitsSeerr(session.accountKey)
        }
        lastSnapshot = snapshot()
        let center = NotificationCenter.default
        observers.append(center.addObserver(forName: UserDefaults.didChangeNotification,
                                            object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.defaultsChanged() }
        })
        observers.append(center.addObserver(forName: ProtectedSettings.didChange,
                                            object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.defaultsChanged() }
        })
        #if canImport(UIKit)
        let front = UIApplication.didBecomeActiveNotification
        #else
        let front = NSApplication.didBecomeActiveNotification
        #endif
        observers.append(center.addObserver(forName: front, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, Date().timeIntervalSince(self.lastRun) > Self.frontGap else { return }
                self.request(after: nil)
            }
        })
        // A change made on another device (the subtitle look, the languages) reaches a running app within a
        // minute, not only at launch or when the window comes to the front.
        poll = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(Self.pollEvery))
                guard let self else { return }
                self.pollOnce()
            }
        }
    }

    /// The window coming to the front fetches when the last fetch is older than this (seconds).
    nonisolated static let frontGap: TimeInterval = 10
    /// While the app is in front a fetch runs this often (seconds), and a title that starts fetches when the
    /// last one is older than ``startGap``.
    nonisolated static let pollEvery: Double = 20
    nonisolated static let startGap: TimeInterval = 10
    @ObservationIgnored private var poll: Task<Void, Never>?

    private func pollOnce() {
        #if canImport(UIKit)
        guard UIApplication.shared.applicationState == .active else { return }
        #else
        guard NSApplication.shared.isActive else { return }
        #endif
        guard on, client != nil, !running, waiting == nil,
              Date().timeIntervalSince(lastRun) > Self.pollEvery - 5 else { return }
        request(after: nil)
    }

    /// From `AppModel.session`'s `didSet` when the account changes, **before** anything of the next one is stored: `move` puts
    /// the next profile's values in place of the last one's. Everything that belongs to the account being left is read and put
    /// aside here, while the stored values are still its own; `bind` comes later, when they no longer are (F-405).
    func accountChanges(to next: Session?, move: () -> Void) {
        waiting?.cancel()
        waiting = nil
        // Only a change of the user's goes out for the account being left. A mere run that was due writes nothing for it.
        if on, let old = session, let client, changedBy == old.accountKey, !cannotRead(old) {
            let pending = Pending(values: values(for: old), stamp: UserDefaults.standard.object(forKey: Self.timeKey) as? Double,
                                  remoteSeen: UserDefaults.standard.object(forKey: Self.remoteKey) as? Double,
                                  otherAccount: serverWins(for: old.accountKey))
            Task { await self.inLine(old.accountKey) { await self.runOnce(client: client, session: old, leaving: pending) } }
        }
        if let next { handStamps(to: next.accountKey) }
        quietly(move)
        // Nobody to talk to until `bind` brings the next account's client; should none come, nothing runs under a wrong name.
        client = nil
        session = next
        finishedOnce = false
        lastSnapshot = snapshot()
    }

    /// From `AppModel.client`'s `didSet`: every sign-in, switch, restore and sign-out.
    func bind(client: (any MediaServer)?, session: Session?) {
        if self.session?.accountKey != session?.accountKey { accountChanges(to: session) {} }
        self.client = session == nil || client?.capabilities.contains(.settingsSync) != true ? nil : client as? any DisplayPreferencesServer
        self.session = session
        report(.accountSwitched(storedOn: on, last: lastSyncSeconds))
        // The per-server entry has another device key now; that is no change by the user.
        lastSnapshot = snapshot()
        if self.client != nil { request(after: nil) }
    }

    // MARK: Whose change it is

    /// The account whose change waits to be sent, `nil` when none does.
    private var changedBy: String? { UserDefaults.standard.string(forKey: Self.changedByKey) }

    /// Whether the server's copy wins whatever the times say: the device last agreed with another account, unless the waiting
    /// change is this account's own and it has agreed with its server here before.
    private func serverWins(for account: String) -> Bool {
        let store = UserDefaults.standard
        // Back after a sign-out that took its Seerr settings: they are only in the server's copy. A waiting change goes out all the same.
        if seerrGone(account), changedBy != account { return true }
        guard store.string(forKey: Self.accountKey) != account else { return false }
        return !(changedBy == account && store.object(forKey: Self.remoteKey(account)) != nil)
    }

    /// The server's time `account` last agreed on. Kept below zero since a sign-out took the account's Seerr settings off this
    /// device (`SignOutTraces.clearSeerr`), until a run brought them back.
    private func serverTime(_ account: String) -> Double? {
        (UserDefaults.standard.object(forKey: Self.remoteKey(account)) as? Double).map(abs)
    }
    private func seerrGone(_ account: String) -> Bool { UserDefaults.standard.double(forKey: Self.remoteKey(account)) < 0 }
    /// The account's Seerr settings are still to come from its server: a sign-out took them, or no run has met its copy here yet.
    private func awaitsSeerr(_ account: String) -> Bool { UserDefaults.standard.double(forKey: Self.remoteKey(account)) <= 0 }
    private func keepServerTime(_ time: Double, _ account: String, gone: Bool) {
        UserDefaults.standard.set(gone ? -abs(time) : abs(time), forKey: Self.remoteKey(account))
    }

    /// The change time and the server's last time are one entry each for the device. They go with the account: a waiting change
    /// of the one being left keeps its time under that account's name and goes out when it is signed in again (its server may
    /// be away right now); the next account gets its own back.
    private func handStamps(to account: String) {
        let store = UserDefaults.standard
        Self.stamp {
            if let last = store.string(forKey: Self.accountKey), store.object(forKey: Self.remoteKey(last)) == nil,
               let seen = store.object(forKey: Self.remoteKey) {
                store.set(seen, forKey: Self.remoteKey(last))
                // Without a time of its own that account was last used in 1.1.1, which did not note whose change waits. Newer than
                // the server's (in whole milliseconds, as the core compares) with the account still in front: it is this one's (F-450).
                if last == account, changedBy == nil, let seen = seen as? Double,
                   let time = store.object(forKey: Self.timeKey) as? Double, time.rounded() > seen.rounded() {
                    store.set(account, forKey: Self.changedByKey)
                }
            }
            // What was changed before the very first sign-in goes to the first account; later it belongs to nobody.
            if store.string(forKey: Self.accountKey) == nil, store.object(forKey: Self.timeKey) == nil,
               let time = store.object(forKey: Self.parkedTimeKey("")) { store.set(time, forKey: Self.timeKey) }
            store.removeObject(forKey: Self.parkedTimeKey(""))
            if let by = changedBy, by != account {
                if let time = store.object(forKey: Self.timeKey) { store.set(time, forKey: Self.parkedTimeKey(by)) }
                store.removeObject(forKey: Self.timeKey)
                store.removeObject(forKey: Self.changedByKey)
            }
            if changedBy == nil, let time = store.object(forKey: Self.parkedTimeKey(account)) {
                store.set(time, forKey: Self.timeKey)
                store.set(account, forKey: Self.changedByKey)
            }
            store.removeObject(forKey: Self.parkedTimeKey(account))
            if let seen = serverTime(account) { store.set(seen, forKey: Self.remoteKey) }
        }
    }

    /// The device and this account's server agree. Without `changed` since the run began nothing of the user's waits any more.
    private func agreed(_ account: String, changed: Bool) {
        let store = UserDefaults.standard
        Self.stamp {
            store.set(account, forKey: Self.accountKey)
            // Every run brings the Seerr settings a sign-out took, also one that sends a waiting change (`runOnce`).
            if let seen = store.object(forKey: Self.remoteKey) as? Double { keepServerTime(seen, account, gone: false) }
            if !changed, changedBy == account { store.removeObject(forKey: Self.changedByKey) }
        }
    }

    /// The change of an account that was left has reached its server (or lost against a newer one). Is the account signed in
    /// again by now, its own next run finds that out.
    private func leftSettled(_ account: String, stamp: Double?, remote: Double) {
        guard session?.accountKey != account else { return }
        let store = UserDefaults.standard
        Self.stamp {
            if store.object(forKey: Self.parkedTimeKey(account)) as? Double == stamp { store.removeObject(forKey: Self.parkedTimeKey(account)) }
            if remote > 0 { keepServerTime(remote * 1000, account, gone: awaitsSeerr(account)) }
        }
    }

    /// Writes that come from the app itself: no change of the user's.
    private func quietly(_ write: () -> Void) {
        let outer = applying
        applying = true
        write()
        applying = outer
        if !outer { lastSnapshot = snapshot() }
    }

    /// The last run of each account. Two runs of one account never overlap: the older one would write its values over the newer.
    @ObservationIgnored private var line: [String: Task<Void, Never>] = [:]

    private func inLine(_ account: String, _ run: @escaping @MainActor () async -> Void) async {
        let before = line[account]
        let mine = Task { @MainActor in
            await before?.value
            await run()
        }
        line[account] = mine
        await mine.value
        if line[account] == mine { line[account] = nil }
    }

    /// The one sync state lives in the core (`syncEvent`); the shell only reports what happened.
    private func report(_ event: SyncEventInfo) {
        _ = AppCore.shared.raw.syncEvent(event: event)
    }

    private var lastSyncSeconds: Double? { (UserDefaults.standard.object(forKey: Self.timeKey) as? Double).map { $0 / 1000 } }

    // MARK: Local changes

    /// True while a stamp of this class is written. `UserDefaults` tells its observers inside the write, so the stamp would call
    /// `defaultsChanged` from within itself; with several models each stamp started all the others, one inside the other.
    private static var stamping = false

    /// Writes a stamp of the sync; that is no change of the user's.
    private static func stamp(_ write: () -> Void) {
        let outer = stamping
        stamping = true
        defer { stamping = outer }
        write()
    }

    private func defaultsChanged() {
        guard !Self.stamping, !applying, model != nil, !cannotRead(session) else { return }
        let now = snapshot()
        guard now != lastSnapshot else { return }
        lastSnapshot = now
        let store = UserDefaults.standard
        let remoteSeen = store.object(forKey: Self.remoteKey) as? Double
        let stamp = SettingsSync.changeTime(now: Date(),
                                            lastKnownRemote: remoteSeen.map { Date(timeIntervalSince1970: $0 / 1000) })
        Self.stamp {
            if let session {
                store.set(stamp.timeIntervalSince1970 * 1000, forKey: Self.timeKey)
                store.set(session.accountKey, forKey: Self.changedByKey)
            } else {
                // Nobody is signed in: the time is kept apart, never as that of the account used last (see `handStamps`).
                store.set(stamp.timeIntervalSince1970 * 1000, forKey: Self.parkedTimeKey(""))
            }
        }
        if on { request(after: .seconds(2)) }
    }

    // MARK: Seerr

    /// When the Seerr connection last changed here, per server; see `SettingsSync.seerrStep`.
    private func seerrTimeKey(_ session: Session) -> String {
        SeerrSlots.time(server: session.serverIdentity, user: session.userName)
    }

    private func seerrChanged() {
        guard let session else { return }
        let store = UserDefaults.standard
        let remoteSeen = store.object(forKey: Self.remoteKey) as? Double
        store.set(SeerrSlots.changeTime(server: session.serverIdentity, user: session.userName, now: Date(), remoteSeen: remoteSeen),
                  forKey: seerrTimeKey(session))
        if on { request(after: .seconds(1)) }
    }

    /// The Seerr connection of a session's server on this device. Never written out: it carries the cookie.
    struct SeerrHere: Equatable {
        var access: SeerrAccess?
        /// When it last changed here, in milliseconds as stored (below zero: the app's own doing).
        var time: Double?
        /// Whether the Seerr model is on this server for this person; otherwise a run neither sends nor takes a connection.
        var onServer = false

        var json: String? { access.flatMap { try? JSONEncoder().encode($0) }.map { String(decoding: $0, as: UTF8.self) } }
        var changed: Double? { time.map { $0 / 1000 } }
    }

    /// What this device holds for the session's server. Only while the Seerr model is there; otherwise nothing,
    /// so the run can neither push nor take a connection for the wrong server.
    func seerrHere(_ session: Session) -> SeerrHere {
        guard let seerr = model?.seerr, seerr.server == session.serverIdentity, seerr.profile == session.userName else { return SeerrHere() }
        // The Engine's own session is the account's, not a connection to carry to other devices.
        let kept = seerr.aside ?? seerr.access.flatMap { seerr.isEngineSession($0) ? nil : $0 }
        let time = UserDefaults.standard.object(forKey: seerrTimeKey(session)) as? Double
        // One stored at the Engine itself neither (F-611). Nobody disconnected anything, so nothing is written over the server's.
        if let kept, seerr.isAtOwnEngine(kept) { return SeerrHere(access: nil, time: time.map { -abs($0) }, onServer: true) }
        return SeerrHere(access: kept, time: time, onServer: true)
    }

    /// What the core says about Seerr: take the server's connection over, or remember the time of the push. `before`: what the
    /// run began with.
    private func seerrDone(_ outcome: SeerrSyncOutcome, session: Session, before: SeerrHere, leaving: Bool) {
        guard before.onServer, let seerr = model?.seerr else { return }
        if case .nothing = outcome { return }
        let key = seerrTimeKey(session)
        let store = UserDefaults.standard
        // Connected or disconnected here while the answer was on its way: that stays, and the next run sends it. The model of an
        // account being left is on the next one already, only the time is still its own.
        let same = leaving ? store.object(forKey: key) as? Double == before.time : seerrHere(session) == before
        guard same else {
            if !leaving { again = true }
            AppLog.writeOut("[Abgleich] Seerr hier inzwischen geändert, bleibt")
            return
        }
        switch outcome {
        case .adopt(let json, let changed):
            guard !leaving else { return }
            seerr.adopt(json.isEmpty ? nil : try? JSONDecoder().decode(SeerrAccess.self, from: Data(json.utf8)))
            store.set(changed * 1000, forKey: key)
            AppLog.writeOut("[Abgleich] Seerr vom Server übernommen")
        case .pushed(let changed):
            store.set(changed * 1000, forKey: key)
            AppLog.writeOut("[Abgleich] Seerr zum Server geschrieben")
        case .nothing:
            break
        }
    }

    // MARK: Reading the device

    private func values(for session: Session?) -> [String: SettingsSync.Value] {
        let store = UserDefaults.standard
        let suffix = session?.serverSuffix ?? ""
        return SettingsSync.collect(serverSuffix: suffix) { key, kind in
            switch kind {
            case .bool: return (store.object(forKey: key) as? Bool).map { .bool($0) }
            case .int: return (store.object(forKey: key) as? Int).map { .int($0) }
            case .text: return store.string(forKey: key).map { .text($0) }
            case .list: return store.stringArray(forKey: key).map { .list($0) }
            case .json:
                if ProtectedSettings.holds(key) { return ProtectedSettings.shared.data(key).map { .json($0) } }
                // The per-title track memories are dictionaries in `UserDefaults`; they travel as one JSON object.
                if let d = store.dictionary(forKey: key), JSONSerialization.isValidJSONObject(d),
                   let data = try? JSONSerialization.data(withJSONObject: d, options: [.sortedKeys]) {
                    return .json(data)
                }
                return store.data(forKey: key).map { .json($0) }
            }
        }
    }

    /// A setting of `session` that is there and cannot be read now: it counts neither as a change nor as removed.
    private func cannotRead(_ session: Session?) -> Bool {
        SettingsSync.entries.contains { ProtectedSettings.shared.isUnreadable($0.name + ($0.perServer ? session?.serverSuffix ?? "" : "")) }
    }

    private func snapshot() -> [String: String] { values(for: session).mapValues(\.encoded) }

    // MARK: Talking to the server

    private func request(after delay: Duration?) {
        guard on, client != nil else { return }
        waiting?.cancel()
        waiting = Task { [weak self] in
            if let delay {
                try? await Task.sleep(for: delay)
                guard !Task.isCancelled else { return }
            }
            await self?.drain()
        }
    }

    /// One run at a time; a request that arrives during a run asks for one more.
    private func drain() async {
        waiting = nil
        if running { again = true; return }
        running = true
        repeat {
            again = false
            guard on, let client, let session else { break }
            await inLine(session.accountKey) { await self.runOnce(client: client, session: session) }
        } while again
        running = false
        finishedOnce = true
        let done = idleWaiters.values
        idleWaiters = [:]
        for waiter in done { waiter.resume() }
    }

    @ObservationIgnored private var idleWaiters: [UUID: CheckedContinuation<Void, Never>] = [:]

    /// **Before a title starts:** only the very first run of this account (launch, account switch) is waited for, at
    /// most `timeout`, so the saved subtitle look and languages of the other devices are there for the first title. Every
    /// later start begins at once: a fresh fetch is started alongside (it used to be awaited, up to 2 s on every start,
    /// so a film or series took very long to start); while the app is in
    /// front the poll keeps the values fresh anyway.
    func settled(timeout: Duration = .seconds(2)) async {
        guard on, client != nil else { return }
        if !running, waiting == nil, Date().timeIntervalSince(lastRun) > Self.startGap { request(after: nil) }
        guard Self.startWaits(underWay: running || waiting != nil, finishedOnce: finishedOnce) else { return }
        let id = UUID()
        await withCheckedContinuation { (waiter: CheckedContinuation<Void, Never>) in
            idleWaiters[id] = waiter
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: timeout)
                self?.idleWaiters.removeValue(forKey: id)?.resume()
            }
        }
    }

    /// The whole rule of `settled`, apart so a unit test can call it: a start waits only for the first run of an account.
    nonisolated static func startWaits(underWay: Bool, finishedOnce: Bool) -> Bool { underWay && !finishedOnce }

    /// What the leaving account still had to send, read before the switch (times in milliseconds, as stored).
    private struct Pending { let values: [String: SettingsSync.Value]; let stamp: Double?; let remoteSeen: Double?; let otherAccount: Bool }

    /// `pending`: the account is already being left; then only its pending change goes out,
    /// nothing is taken in and no local stamp is touched (they belong to the new account).
    ///
    /// The run itself (fetch, decide, write, Seerr in the same write) is the core's
    /// `SettingsSyncModel.runWithSeerr`; this only reads the device before and keeps the stamps after.
    private func runOnce(client: any DisplayPreferencesServer, session: Session, leaving pending: Pending? = nil) async {
        let leaving = pending != nil
        let accountKey = session.accountKey
        // It may have waited for a run of the same account; meanwhile another one can be signed in.
        guard leaving || client === self.client, leaving || !cannotRead(session) else { return }
        // The change stamp belongs to the account that left: this account's first run starts without one, so the old
        // account's values are not written into its server copy (the rule is the core's). Its own waiting change keeps it.
        if !leaving, changedBy != accountKey, settingsSyncAccountSwitched(stored: UserDefaults.standard.string(forKey: Self.accountKey),
                                                                         account: accountKey) {
            Self.stamp { UserDefaults.standard.removeObject(forKey: Self.timeKey) }
        }
        if !leaving { quietly { model?.scopeProfileSlots() } }
        lastRun = Date()
        #if DEBUG
        LiveRun.note(["kind": "sync-run", "what": "start", "leaving": leaving])
        #endif
        let store = UserDefaults.standard
        let started = pending.map(\.stamp) ?? store.object(forKey: Self.timeKey) as? Double
        // A run this one waited for may have seen a later state of the server than the one read at the switch.
        let remoteSeen = leaving
            ? [pending?.remoteSeen, serverTime(accountKey)].compactMap { $0 }.max()
            : store.object(forKey: Self.remoteKey) as? Double
        guard let account = AppCore.shared.account(session),
              let core = try? AppCore.shared.raw.settingsSyncModel(account: account, locale: AppCore.language)
        else { return }
        let current = pending?.values ?? values(for: session)
        let seerr = seerrHere(session)
        let other = pending?.otherAccount ?? serverWins(for: accountKey)
        // Below zero (or without a time) the core brings the server's Seerr settings, and sends only what a person entered before,
        // never what the app found or did by itself. For an account that never met its server's copy the time is another account's.
        let agreedOn = awaitsSeerr(accountKey) ? (remoteSeen ?? serverTime(accountKey)).map { -abs($0) } : remoteSeen
        let round: SettingsSyncRound
        do {
            round = try await core.runWithSeerr(state: SettingsSyncState(
                local: current.map { SyncSetting(name: $0.key, value: $0.value.encoded) },
                localChanged: started.map { $0 / 1000 },
                remoteSeen: agreedOn.map { $0 / 1000 },
                otherAccount: other, now: Date().timeIntervalSince1970,
                seerr: seerr.json, seerrChanged: seerr.changed))
        } catch {
            AppLog.writeOut("[Abgleich] übersprungen: \(error.localizedDescription)")
            report(.failed(now: Date().timeIntervalSince1970, fail: .net))
            return
        }
        guard leaving || client === self.client else {
            // The account was left during its own write. That write is not another device's: unknown, its time would let the
            // server's value stand against the change that follows.
            if case .pushed(let changed) = round.settings {
                Self.stamp {
                    keepServerTime(changed * 1000, accountKey, gone: awaitsSeerr(accountKey))
                    if self.session?.accountKey == accountKey { store.set(changed * 1000, forKey: Self.remoteKey) }
                }
            }
            // A write that also brought something of another device's: it carries the change's own time. Without that change's
            // time here the account takes all of it when it is back; is it back already, its own next run does.
            if case .apply(_, let changed) = round.settings, let started, abs(changed * 1000 - started) < 0.5 {
                leftSettled(accountKey, stamp: started, remote: changed)
            }
            return
        }
        if !leaving, round.remoteChanged > 0 { store.set(round.remoteChanged * 1000, forKey: Self.remoteKey) }
        #if DEBUG
        LiveRun.note(["kind": "sync-run", "what": "answer", "result": "\(round.settings)".prefix(24).description])
        #endif
        if leaving {
            seerrDone(round.seerr, session: session, before: seerr, leaving: true)
            switch round.settings {
            case .pushed(let changed):
                leftSettled(accountKey, stamp: started, remote: changed)
                AppLog.writeOut("[Abgleich] Einstellungen des alten Kontos geschrieben")
            case .apply(_, let changed):
                leftSettled(accountKey, stamp: started, remote: changed)
            case .nothing:
                leftSettled(accountKey, stamp: started, remote: round.remoteChanged)
            case .unreachable, .readOnly, .noCapability:
                // The change keeps waiting under its account's name.
                AppLog.writeOut("[Abgleich] Änderung des alten Kontos wartet auf seinen Server")
            }
            return
        }
        take(round, session: session, started: started, before: current, seerr: seerr)
    }

    /// What the answer changes here, for the account in front. `started`: the change stamp the run began with, `before`: the values,
    /// `seerr`: the Seerr connection.
    /// Internal, not private, for `SeerrStartMoveTests`.
    func take(_ round: SettingsSyncRound, session: Session, started: Double?, before: [String: SettingsSync.Value]? = nil, seerr: SeerrHere) {
        let store = UserDefaults.standard
        let accountKey = session.accountKey
        // The server's Seerr session comes after the settings of the same answer: they say where Seerr is and how it is looked for, and
        // only with them the model knows that an http session moves to https before anything asks with it.
        let arrives = if case .adopt = round.seerr { true } else { false }
        if !arrives { seerrDone(round.seerr, session: session, before: seerr, leaving: false) }
        switch round.settings {
        case .unreachable:
            // Offline, an old server or no right: nothing to tell anyone. The next run
            // (account change, front, next change) tries again.
            AppLog.writeOut("[Abgleich] übersprungen: Server antwortet nicht")
            report(.failed(now: Date().timeIntervalSince1970, fail: .net))
        case .readOnly, .noCapability:
            // The core says this server cannot take or give the settings (Emby without the capability, a read-only
            // account): the settings page shows "Kann nicht abgleichen" from the core's sync state.
            AppLog.writeOut("[Abgleich] übersprungen: Server kann nicht abgleichen")
            report(.capability(available: false, storedOn: on, last: lastSyncSeconds))
        case .apply(let remote, let changed):
            // Changed here while the answer was on its way: that change must not be overwritten. The run
            // starts again; the device is newer then and goes out.
            let step = settingsSyncSettle(kind: .applied, changed: changed, started: started,
                                          current: store.object(forKey: Self.timeKey) as? Double)
            if !step.applyValues {
                again = step.again
                // What was not changed here is taken now: the server's time is noted already, so that run would write the old values
                // over the newer ones. The session does not wait for it either and needs these two now; an own choice stays.
                let now = values(for: session)
                let here = Self.values(of: remote).filter { name, _ in
                    if let before, before[name] == now[name] { return true }
                    return arrives && ["seerrServer", "seerrModus"].contains(name) && now[name] == nil
                }
                quietly { model?.applySynced(here) }
                if arrives { seerrDone(round.seerr, session: session, before: seerr, leaving: false) }
                return
            }
            apply(Self.values(of: remote), changed: Date(timeIntervalSince1970: changed))
            if changed > 0 { store.set(changed * 1000, forKey: Self.remoteKey) }
            agreed(accountKey, changed: false)
            AppLog.writeOut("[Abgleich] Einstellungen vom Server übernommen")
            report(.pulled(now: Date().timeIntervalSince1970, firstOnDevice: false))
        case .pushed(let changed):
            // Changed here while the push was on its way: its stamp stays, and the next run sends it.
            let step = settingsSyncSettle(kind: .pushed, changed: changed, started: started,
                                          current: store.object(forKey: Self.timeKey) as? Double)
            if let time = step.writeTime { Self.stamp { store.set(time, forKey: Self.timeKey) } }
            if step.again { again = true }
            store.set(changed * 1000, forKey: Self.remoteKey)
            agreed(accountKey, changed: step.again)
            AppLog.writeOut("[Abgleich] Einstellungen zum Server geschrieben")
            report(.pushed(now: Date().timeIntervalSince1970))
        case .readOnly, .noCapability:
            // The server takes no settings from this user (no right, or no such capability): the sync line of
            // the settings tree says so from the core; this run has nothing to apply or send.
            AppLog.writeOut("[Abgleich] Server nimmt keine Einstellungen an")
        case .nothing:
            agreed(accountKey, changed: store.object(forKey: Self.timeKey) as? Double != started)
            report(.agreed(now: Date().timeIntervalSince1970))
        case .readOnly:
            // The account may not save settings: nothing to send, nothing to apply.
            AppLog.writeOut("[Abgleich] übersprungen: das Konto darf keine Einstellungen speichern")
        case .noCapability:
            // The server cannot hold display preferences: the settings stay on this device.
            AppLog.writeOut("[Abgleich] übersprungen: der Server kann keine Einstellungen speichern")
        }
        if arrives { seerrDone(round.seerr, session: session, before: seerr, leaving: false) }
    }

    /// The core's text values back to typed ones; what does not fit its kind is dropped.
    nonisolated static func values(of settings: [SyncSetting]) -> [String: SettingsSync.Value] {
        var out: [String: SettingsSync.Value] = [:]
        for s in settings {
            guard let entry = SettingsSync.entries.first(where: { $0.name == s.name }),
                  let value = SettingsSync.Value.decode(s.value, as: entry.kind) else { continue }
            out[s.name] = value
        }
        return out
    }

    /// Internal, not private, for `OneModelSettingsTests`.
    func apply(_ values: [String: SettingsSync.Value], changed: Date) {
        applying = true
        model?.applySynced(values)
        applying = false
        let store = UserDefaults.standard
        // Not noticed as a change: the values above are noted only below, so the server's values got the time of now and went back.
        Self.stamp { store.set(changed.timeIntervalSince1970 * 1000, forKey: Self.timeKey) }
        // What the model just wrote is not a change of the user's.
        lastSnapshot = snapshot()
    }
}

extension AppModel {
    /// A per-title track memory arrives as one JSON object and is kept as the dictionary the player reads.
    private func storeTrackMemory(_ data: Data, forKey key: String) {
        guard let map = (try? JSONSerialization.jsonObject(with: data)) as? [String: String] else { return }
        UserDefaults.standard.set(map, forKey: key)
    }

    /// Takes values from the server into the model and the stored settings. Only what
    /// the server sent; everything else stays as it is.
    func applySynced(_ values: [String: SettingsSync.Value]) {
        let store = UserDefaults.standard
        // In the order of the list: the language comes before "automatic", which it
        // would otherwise switch on by itself.
        for entry in SettingsSync.entries {
            guard let value = values[entry.name] else { continue }
            switch (entry.name, value) {
            case ("tonSprache", .text(let s)): audioLanguage = s
            case ("utSprache", .text(let s)): subtitleLanguage = s
            case ("utAuto", .bool(let b)): subtitleAutomatic = b
            case ("utAussehen", .json(let d)): subtitleLook = SubtitleLook.read(d)
            case ("naechsteAuto", .bool(let b)): nextAutomatic = b
            case ("vorSek", .int(let i)): forwardSeconds = i
            case ("zurueckSek", .int(let i)): backSeconds = i
            case ("fortschritt", .bool(let b)): progressOnTiles = b
            case ("sammlungenQuer", .bool(let b)): collectionsLandscape = b
            case ("merklisteAn", .bool(let b)): watchlistShown = b
            case ("alphabetAn", .bool(let b)): alphabetShown = b
            case ("gesehenVonAn", .bool(let b)): watchersShown = b
            case ("neuGetrennt", .bool(let b)): newAccessDisconnected = b
            case ("genreChips", .bool(let b)): genreChips = b
            case ("startReihen", .list(let l)): startRails = StartRailsEpisode.applicable(stored: l)
            case ("startAus", .list(let l)): startOut = Set(l.compactMap(StartRail.init(rawValue:)))
            case ("startGenres", .list(let l)): startGenres = l
            case ("bibliothekenAus", .list(let l)): store.set(l, forKey: "bibliothekenAus" + (session?.serverSuffix ?? "")); refreshLibrariesOff()
            case ("liveVersteckt", .list(let l)):
                store.set(l, forKey: "liveVersteckt" + (session?.serverSuffix ?? ""))
                // Live TV that was opened already holds the list it was made with.
                if let account = session?.accountKey {
                    #if os(tvOS)
                    TVLiveModel.hiddenArrived(l, account: account)
                    #elseif os(iOS)
                    LiveStore.hiddenArrived(l, account: account)
                    #endif
                }
            case ("liveSortierung", .text(let s)): store.set(s, forKey: "liveSortierung" + (session?.serverSuffix ?? ""))
            case ("seitenleisteBibliotheken", .list(let l)): store.set(l, forKey: "seitenleisteBibliotheken" + (session?.serverSuffix ?? ""))
            // Through the model, which stores it: with the stored value alone Home kept its old order until the next start.
            case ("startReihenfolge", .list(let l)): startOrder = l
            case ("seerrArrivalDismissed", .list(let l)): store.set(l, forKey: SeerrArrival.dismissedKey)
            // Live TV switched off (or on) on another device: the stored value alone left this device's tab and Start row
            // as they were until the settings page or a restart read it again.
            case ("liveAktiv", .bool(let b)): store.set(b, forKey: "liveAktiv"); liveTvOn = liveTvOffered && b
            case ("utJeTitel", .json(let d)): storeTrackMemory(d, forKey: "utJeTitel")
            case ("tonJeTitel", .json(let d)): storeTrackMemory(d, forKey: "tonJeTitel")
            case ("startBibliotheken", .json(let d)): startLibraries = StartLibraries.read(d)
            case ("seerrModus", .text(let s)): store.set(s, forKey: "seerrModus" + (session?.serverSuffix ?? ""))
            case ("seerrServer", .json(let d)): ProtectedSettings.shared.set(d, "seerrServer" + (session?.serverSuffix ?? ""))
            case ("droppedneedleServer", .json(let d)): ProtectedSettings.shared.set(d, "droppedneedleServer" + (session?.serverSuffix ?? ""))
            // The ones the views keep with `@AppStorage` (intro skip, remaining time as
            // end time, title as logo): the stored value is the setting.
            case (let name, .bool(let b)): store.set(b, forKey: name)
            case (let name, .int(let i)): store.set(i, forKey: name)
            case (let name, .text(let s)): store.set(s, forKey: name)
            default: break
            }
        }
        // A delete lock switched on at another device counts here at once, not only when the settings page is opened (F-411).
        loadCoreSwitches()
    }
}
