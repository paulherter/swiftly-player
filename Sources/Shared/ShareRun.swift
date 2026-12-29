// Compiled only with the switch (project.yml, `SWIFTLY_SHARE_FLAG`, Debug builds): a store build does not contain it.
#if SWIFTLY_SHARE
import Foundation
import JellyfinKit
import StoreKit
#if os(iOS)
import UIKit
#endif
#if SWIFTLY_MUSIC
import SwiftlyMusicCore
#else
import SwiftlyCore
#endif

// Connecting a supporter's own devices, for every Apple platform: the purchases that prove it and one holder over the core's
// `ShareModel`. The pages are the platform's (`ShareViews`, `TVShare`). Swiftly Music uses the same files over its own core;
// what its app calls differently stands in `Sources/Music/Shared/MusicShare.swift`.

/// The core's types by one name, whichever of the two cores the app has.
enum ShareCore {
    #if SWIFTLY_MUSIC
    typealias Step = SwiftlyMusicCore.ShareStep
    typealias Device = SwiftlyMusicCore.ShareDevice
    typealias Purchase = SwiftlyMusicCore.SharePurchase
    typealias Text = SwiftlyMusicCore.ShareText
    typealias Connected = SwiftlyMusicCore.SharedDevice
    typealias List = SwiftlyMusicCore.SharedDevices
    #else
    typealias Step = SwiftlyCore.ShareStep
    typealias Device = SwiftlyCore.ShareDevice
    typealias Purchase = SwiftlyCore.SharePurchase
    typealias Text = SwiftlyCore.ShareText
    typealias Connected = SwiftlyCore.SharedDevice
    typealias List = SwiftlyCore.SharedDevices
    #endif
}

struct ConnectedDevicesRoute: Hashable {}

// MARK: - Purchases

enum ShareStoreKit {
    /// The plans count, tips do not.
    private static let plans = [SupportProductID.monthly, SupportProductID.yearly, SupportProductID.lifetime]

    /// All current purchases of a plan, the running ones first; behind them a plan that ended (`Transaction.latest`), so
    /// the service recognises the same supporter after a new purchase. Empty: nothing runs on this account.
    static func purchases() async -> [ShareCore.Purchase] {
        #if DEBUG
        // Proof runs against the local service bring its own test purchase; it knows no purchase of a simulator.
        if let made = ProcessInfo.processInfo.environment["SWIFTLY_TEST_PASS_PROOF"] { return [.apple(transaction: made)] }
        #endif
        var running: [ShareCore.Purchase] = []
        var seen = Set<String>()
        for await entry in Transaction.currentEntitlements {
            guard let own = own(entry) else { continue }
            running.append(.apple(transaction: entry.jwsRepresentation))
            seen.insert(own.productID)
        }
        guard !running.isEmpty else { return [] }
        for id in plans where !seen.contains(id) {
            guard let entry = await Transaction.latest(for: id), own(entry) != nil else { continue }
            running.append(.apple(transaction: entry.jwsRepresentation))
        }
        return running
    }

    /// A verified plan bought by this person (family sharing does not count).
    private static func own(_ entry: VerificationResult<Transaction>) -> Transaction? {
        guard case let .verified(transaction) = entry, plans.contains(transaction.productID),
              transaction.ownershipType == .purchased else { return nil }
        return transaction
    }
}

// MARK: - Words

/// The sentences of these pages. They stand in a table of their own (`Share.xcstrings`), which a build without the switch
/// does not contain; `project.yml` leaves the file out.
enum ShareWords {
    static var devices: String { String(localized: "Verbundene Geräte", table: "Share") }
    static var connect: String { String(localized: "Gerät verbinden", table: "Share") }
    static var none: String { String(localized: "Noch kein Gerät verbunden", table: "Share") }
    static var noneText: String { String(localized: "Hol dir deine Looks und Icons auch auf deinen anderen Geräten.", table: "Share") }
    static var typeCode: String { String(localized: "Tipp den Code ein, den dein anderes Gerät zeigt.", table: "Share") }
    static var removal: String {
        String(localized: "Das Gerät verliert dann seine Looks und Icons. Das kann bis zu 30 Tage dauern. Du kannst es jederzeit neu verbinden.",
               table: "Share")
    }

    #if SWIFTLY_DIRECT
    static var scan: String { String(localized: "Scann den Code mit dem Handy.", table: "Share") }
    #endif

    static func since(_ seconds: Double) -> String {
        String(localized: "Verbunden am \(ShareCore.Text.day(seconds))", table: "Share")
    }

    static func has(_ name: String) -> String {
        String(localized: "\(name) hat jetzt deine Looks und Icons.", table: "Share")
    }

    /// The line under "Dieses Gerät verbinden?": which device, and whether one has to leave for it.
    static func question(_ name: String, replaces: Bool) -> String {
        guard replaces else { return name }
        return String(localized: "\(name). Zwei solche Geräte sind schon verbunden. Welches soll es ersetzen?", table: "Share")
    }
}

// MARK: - Model

/// One holder for the app, over the core's model.
@MainActor
@Observable
final class ShareRun {
    static let shared = ShareRun()

    private(set) var step: ShareCore.Step = .idle
    private(set) var devices: ShareCore.List = .loading
    /// This person bought a plan themselves. Support that came through family sharing keeps its looks and icons but connects
    /// nothing, so the profile has no row for it.
    private(set) var gives = false
    @ObservationIgnored private let core = try? AppCore.shared.raw.shareModel(locale: AppCore.language)
    /// Raised when the page closes: a late answer does not come back onto it.
    @ObservationIgnored private var turn = 0
    @ObservationIgnored private var visit = 0
    /// The field's text as last handled: a ninth character, cut off again, does not send the same code once more.
    @ObservationIgnored private var last = ""

    /// The current purchases, asked anew every time. What they say about the row in the profile is kept.
    @discardableResult
    func purchases() async -> [ShareCore.Purchase] {
        let found = await ShareStoreKit.purchases()
        if gives == found.isEmpty { gives = !found.isEmpty }
        return found
    }

    /// At start: a running monthly plan, or a second purchase, reaches the devices connected from here. The core sends
    /// nothing when there are none, and at most once a day.
    func renew() async {
        let purchases = await self.purchases()
        guard !purchases.isEmpty, SupportModel.shared.plan?.renews == true || purchases.count > 1 else { return }
        _ = try? await core?.renew(purchases: purchases)
    }

    /// The field for the code changed. Answers with the text it should show; a full code is looked up. Emptied by the page,
    /// what was wrong with the last code stays on screen.
    func edit(_ text: String) -> String {
        let clean = Self.typed(text)
        guard clean != last else { return clean }
        if case .failed = step, !clean.isEmpty { close() }
        last = clean
        if clean.count == Self.codeLength { Task { await look(clean) } }
        return clean
    }

    /// The device with this code waits while its owner buys. `false`: the service did not take it.
    func hold(_ code: String) async -> Bool {
        guard let core else { return false }
        do { return try await core.hold(code: code) == nil } catch { return false }
    }

    func look(_ code: String) async {
        // A device that is being connected right now is finished first.
        if case .connecting = step { return }
        turn += 1
        let mine = turn
        step = .looking
        let purchases = await self.purchases()
        guard mine == turn else { return }
        let answer = try? await core?.look(code: code, purchases: purchases)
        guard mine == turn else { return }
        step = answer ?? Self.broken
    }

    /// `replace`: the id of the device that leaves for the new one, chosen by the person when both places are taken.
    func confirm(replace: String? = nil) async {
        guard case let .confirm(device, name, _) = step else { return }
        let mine = turn
        step = .connecting(device: device, name: name)
        let answer = try? await core?.confirm(replace: replace)
        // First the answer, then the list: its question to the service may take long.
        if mine == turn { step = answer ?? Self.broken }
        // Connected is connected, also when the page was closed meanwhile: the list shows it.
        if case .done? = answer { await load() }
    }

    func close() {
        turn += 1
        last = ""
        core?.close()
        step = .idle
    }

    /// The page for the code came. A link opened over it brings a new page, and the old one leaves only after that: it must
    /// not end what the new one began (`leave`).
    func enter() -> Int {
        visit += 1
        // Whatever an older page left standing; a device being connected right now is finished.
        if case .connecting = step {} else { close() }
        return visit
    }

    func leave(_ owner: Int) {
        if owner == visit { close() }
    }

    /// Reads the list anew. What is on screen is always the core's list, never one answer: answers overtake each other.
    func load() async {
        guard let core else {
            devices = .failed(why: Self.failure)
            return
        }
        devices = core.loading()
        let purchases = await self.purchases()
        _ = try? await core.load(purchases: purchases)
        devices = core.devices()
    }

    /// Answers with what went wrong, or nothing.
    func remove(_ device: ShareCore.Connected) async -> String? {
        guard let core else { return Self.failure.shown }
        guard core.removing(deviceId: device.id) else { return nil }
        devices = core.devices()
        defer { devices = core.devices() }
        let purchases = await self.purchases()
        do {
            return try await core.remove(deviceId: device.id, purchases: purchases)?.shown
        } catch {
            return Self.failure.shown
        }
    }

    static let codeLength = 8

    /// What a field for the code keeps of the typed text. A pasted link carries the code behind its "#".
    static func typed(_ text: String) -> String {
        let code = text.split(separator: "#").last.map(String.init) ?? text
        return String(code.uppercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.prefix(codeLength))
    }

    private static var failure: ShareCore.Text {
        ShareCore.Text(text: String(localized: "Das hat nicht geklappt."), date: nil)
    }

    private static var broken: ShareCore.Step { .failed(why: failure, again: .sameCode) }
}

#if os(iOS)
// MARK: - The link of a scanned code

/// Opens "Gerät verbinden" with the code of a scanned link. The code is only filled in: the person still says yes.
struct ConnectDeviceRoute: Hashable {
    let code: String
    /// The same code scanned again is a new visit.
    let came = Date.now
}

/// Keeps the code of an opened link until the app can show the page: a film goes on playing, the page comes after it.
@MainActor
@Observable
final class ScannedCode {
    static let shared = ScannedCode()

    /// Asks the service to keep a code while its owner buys.
    @ObservationIgnored private let hold: (String) async -> Bool

    init(hold: @escaping (String) async -> Bool = { await ShareRun.shared.hold($0) }) { self.hold = hold }

    private(set) var waiting: ConnectDeviceRoute?
    /// A code lives ten minutes at the service; one that waited longer than this for the end of a film is dropped.
    private static let life: TimeInterval = 5 * 60

    func came(_ url: URL) {
        guard let code = Self.code(url) else { return }
        waiting = ConnectDeviceRoute(code: code)
    }

    /// The code last handed to our other app, and when.
    @ObservationIgnored private var handed: ConnectDeviceRoute?
    /// A code that is back this soon was sent back by the other app: it stays here.
    private static let back: TimeInterval = 30

    /// Whether the support comes from our other app on this device alone; exchangeable for the tests, like the way there.
    @ObservationIgnored var boughtThere: @MainActor () async -> Bool = {
        await SupportModel.shared.lookAround()
        guard SupportModel.shared.boughtInOtherApp else { return false }
        return await ShareRun.shared.purchases().isEmpty
    }
    @ObservationIgnored var openOther: @MainActor (URL) async -> Bool = { await UIApplication.shared.open($0) }

    /// Bought in our other app: only that one can prove the purchase, so it gets the code. `false`: the code stays here, also
    /// when the system cannot open the other app (deleted since).
    func handOver(_ route: ConnectDeviceRoute) async -> Bool {
        if let handed, handed.code == route.code, route.came.timeIntervalSince(handed.came) < Self.back { return false }
        guard await boughtThere(), let link = URL(string: "\(Self.otherScheme)://t#\(route.code)") else { return false }
        handed = route
        return await openOther(link)
    }

    /// Scanned by someone who has nothing to share yet: the code waits at the service while they buy.
    private var buying: String?

    /// Whether the support page comes first: always for someone without a purchase. The service is only asked to keep the
    /// code meanwhile; when it does not (away, or the code ran out), the page after the purchase says why.
    func buyFirst(_ route: ConnectDeviceRoute) async -> Bool {
        buying = nil
        await SupportModel.shared.lookAround()
        guard SupportModel.sells, !SupportModel.shared.isSupporter, await ShareRun.shared.purchases().isEmpty else { return false }
        buying = route.code
        Task { _ = await hold(route.code) }
        return true
    }

    /// The support page is gone. After a purchase the question about the scanned device comes, without scanning again.
    func supportClosed() {
        guard let code = buying else { return }
        buying = nil
        if SupportModel.shared.isSupporter { waiting = ConnectDeviceRoute(code: code) }
    }

    /// iPad and Mac: the page on its way into the right column of the profile (`PadProfile`), which takes it out.
    var inColumn: ConnectDeviceRoute?

    /// The route to open now, once; nothing when it waited too long.
    func take() -> ConnectDeviceRoute? {
        defer { waiting = nil }
        guard let waiting, Date.now.timeIntervalSince(waiting.came) < Self.life else { return nil }
        return waiting
    }

    /// The app's own scheme: what the page behind the QR code opens the app with (`/t` the Player, `/t/music` Music).
    #if SWIFTLY_MUSIC
    private static let scheme = "swiftlymusic", otherScheme = "swiftly"
    #else
    private static let scheme = "swiftly", otherScheme = "swiftlymusic"
    #endif

    /// The code behind `swiftly://t#…` or `swiftlymusic://t#…` (or the address in the QR code, should the system ever hand it to the app); any other
    /// link is not ours.
    static func code(_ url: URL) -> String? {
        let ours = (url.scheme?.lowercased() == scheme && url.host() == "t")
            || (url.scheme?.lowercased() == "https" && url.host() == "swiftlyplayer.com" && ["/t", "/t/music"].contains(url.path()))
        guard ours, let text = url.fragment() else { return nil }
        let code = ShareRun.typed(text)
        return code.count == ShareRun.codeLength ? code : nil
    }
}
#endif

extension ShareCore.Text {
    /// The sentence with its day written the way the device writes days.
    var shown: String {
        guard let date else { return text }
        return text.replacingOccurrences(of: "%@", with: Self.day(date))
    }

    static func day(_ seconds: Double) -> String {
        Date(timeIntervalSince1970: seconds).formatted(date: .long, time: .omitted)
    }
}

extension ShareCore.Connected {
    /// What a list row is recognised by: a device stands in the list once.
    var rowKey: String { id }
}

extension ShareCore.Device {
    var symbol: String {
        switch self {
        case .iphone, .android: "iphone"
        case .ipad: "ipad"
        case .appleTv, .androidTv: "tv"
        case .mac, .linux, .windows: "laptopcomputer"
        case .engine: "server.rack"
        }
    }
}
#endif
